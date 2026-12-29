//! Whether a list of identifiers may be applied to this machine. It comes from an
//! interface that nobody trusts: only what would be wrong here matters, not
//! whether [`crate::compute_plan`] would propose exactly this list.

use std::cell::RefCell;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::driver_module::{DriverSignature, MissingModule, repair};
use crate::local_key_first::{LOCAL_KEY_REQUEST, OnMachine, kept_instead_of};
use crate::resolution::alternatives;
use crate::secure_boot::signs_kernels;
use crate::states::{LIMIT, Presence, interpret};
use crate::suitability::{exclude_each_other, lift_of, unsuited_reasons};
use crate::{
    Analysis, Answer, Catalogue, Desktop, Detection, ExcludedReason, Leftover, Modification,
    OwnAction, RunCheck, State, Step, UndeterminedReason,
};

/// Why a list cannot be applied, with the codes of the JSON of the events.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum Objection {
    /// The catalogue has no such modification, and no such leftover with its own
    /// commands.
    Unknown {
        id: String,
    },
    Duplicate {
        id: String,
    },
    OtherDesktop {
        id: String,
        desktops: Vec<Desktop>,
    },
    /// These necessary detections are absent.
    NotDetected {
        id: String,
        detections: Vec<Detection>,
    },
    /// One of these detections is needed, and all are absent.
    NoneDetected {
        id: String,
        detections: Vec<Detection>,
    },
    /// These detections are present and rule it out.
    RuledOut {
        id: String,
        detections: Vec<Detection>,
    },
    /// These detections gave no answer: it may not suit the machine.
    Undetermined {
        id: String,
        detections: Vec<Detection>,
    },
    /// Its commands need the firmware to be in Setup Mode.
    AwaitingSetupMode {
        id: String,
    },
    /// The local key, which this list also asks to enrol, signs it: until the user confirms
    /// this key, it would replace a driver that works, or perhaps.
    AwaitingLocalKey {
        id: String,
    },
    /// They cannot be together.
    Incompatible {
        ids: [String; 2],
    },
    /// It needs one of these, neither applied nor in the list.
    MissingPrerequisite {
        id: String,
        candidates: Vec<String>,
    },
    /// It must come after one of these, which the list has later.
    WrongOrder {
        id: String,
        after: Vec<String>,
    },
    /// This leftover is not on the machine.
    LeftoverAbsent {
        id: String,
    },
    /// Its check gave no answer: nothing is removed on a guess.
    LeftoverUndetermined {
        id: String,
        reason: UndeterminedReason,
    },
    /// The kernel in use does not have the module of the installed NVIDIA driver: these are
    /// not for its repair, the only thing to apply until it works.
    DriverModuleMissing {
        ids: Vec<String>,
    },
}

/// All that is wrong with this list on this machine: empty for every
/// [`crate::Plan::ids_to_run`] of the same machine. The analysis needs no states:
/// the few checks that matter here are run again, with the rights of the user (`run`), or of
/// root for those that need them (`run_as_root`).
pub fn objections(
    ids: &[&str],
    catalogue: &Catalogue,
    analysis: &Analysis,
    run: &RunCheck,
    run_as_root: &RunCheck,
) -> Vec<Objection> {
    let mut objections = Vec::new();
    let mut entries = Vec::new();
    for (index, id) in ids.iter().enumerate() {
        let known = catalogue.step(id);
        if ids[..index].contains(id) {
            objections.push(Objection::Duplicate { id: id.to_string() });
        } else if known.is_none() {
            objections.push(Objection::Unknown { id: id.to_string() });
        }
        entries.extend(known);
    }
    if !objections.is_empty() {
        return objections;
    }
    let review = Review {
        ids,
        catalogue,
        analysis,
        run,
        run_as_root,
        applied: RefCell::default(),
    };
    for (index, entry) in entries.iter().enumerate() {
        let (earlier, later) = (&entries[..index], &entries[index + 1..]);
        match entry {
            Step::Modification(modification) => {
                review.modification(modification, index, &mut objections);
                objections.extend(earlier.iter().filter_map(|other| match other {
                    Step::Modification(other) if exclude_each_other(modification, other) => {
                        let ids = [other.id.clone(), modification.id.clone()];
                        Some(Objection::Incompatible { ids })
                    }
                    _ => None,
                }));
            }
            Step::Leftover(leftover, action) => {
                review.leftover(leftover, action, &mut objections);
                objections.extend(later.iter().filter_map(|other| match other {
                    Step::Modification(other) => Some(Objection::WrongOrder {
                        id: leftover.id.clone(),
                        after: vec![other.id.clone()],
                    }),
                    Step::Leftover(..) => None,
                }));
            }
        }
    }
    let repair = repair(catalogue, analysis, |m| ids.contains(&m.id.as_str()));
    let others = ids.iter().filter(|id| !repair.contains(*id));
    let ids: Vec<_> = others.map(|id| id.to_string()).collect();
    let too_early = entries.iter().filter_map(|entry| match entry {
        Step::Modification(m) => review.comes_too_early(m).then(|| m.id.clone()),
        Step::Leftover(..) => None,
    });
    let too_early: Vec<_> = too_early.collect();
    if ids.is_empty() && too_early.is_empty() {
        return objections;
    }
    if MissingModule::find(catalogue, analysis, run).is_none() {
        let too_early = too_early.into_iter();
        objections.extend(too_early.map(|id| Objection::AwaitingLocalKey { id }));
    } else if !ids.is_empty() {
        objections.push(Objection::DriverModuleMissing { ids });
    }
    objections
}

struct Review<'a> {
    ids: &'a [&'a str],
    catalogue: &'a Catalogue,
    analysis: &'a Analysis,
    run: &'a RunCheck<'a>,
    run_as_root: &'a RunCheck<'a>,
    /// What is already known of the modifications outside the list.
    applied: RefCell<BTreeMap<&'a str, bool>>,
}

impl<'a> Review<'a> {
    fn modification(
        &self,
        modification: &'a Modification,
        index: usize,
        objections: &mut Vec<Objection>,
    ) {
        let lift = lift_of(modification, self.catalogue, self.analysis);
        if lift.is_none() {
            let reasons = unsuited_reasons(modification, self.analysis);
            let reasons = reasons.into_iter();
            objections.extend(reasons.map(|reason| unsuited(&modification.id, reason)));
        }
        if modification.needs_setup_mode
            && self.analysis.detection(Detection::SetupMode) != Answer::Yes
        {
            let id = modification.id.clone();
            objections.push(Objection::AwaitingSetupMode { id });
        }
        // It ends what rules this one out, and comes after it: it needs this one.
        if let Some(lift) = lift
            && !self.ids.contains(&lift.id.as_str())
            && !self.is_applied(&lift.id)
        {
            objections.push(Objection::MissingPrerequisite {
                id: modification.id.clone(),
                candidates: vec![lift.id.clone()],
            });
        }
        let required = modification.requires.iter().map(std::slice::from_ref);
        for candidates in required.chain(alternatives(modification, self.analysis)) {
            objections.extend(self.prerequisite(modification, index, candidates));
        }
    }

    /// Whether it would replace a driver before the local key, which the list asks for, is
    /// enrolled.
    fn comes_too_early(&self, modification: &Modification) -> bool {
        if !self.ids.contains(&LOCAL_KEY_REQUEST) || self.is_applied(LOCAL_KEY_REQUEST) {
            return false;
        }
        let found = OnMachine {
            modification: &|m| {
                let state = self.state(m).unwrap_or(State::ToDo);
                let in_place = m.check_in_place.as_deref().filter(|_| state == State::ToDo);
                match in_place.map(|script| interpret((self.run)(script, LIMIT), false)) {
                    Some(State::Done) => Presence::Found,
                    _ => state.into(),
                }
            },
            leftover: &|leftover| leftover.verify(self.run).into(),
            // Found out here, whatever the interface says.
            refuses_driver: &|| {
                let signature = DriverSignature::find(self.catalogue, self.analysis, self.run);
                signature == DriverSignature::Refused
            },
        };
        kept_instead_of(modification, self.catalogue, self.analysis, &found).is_some()
    }

    /// What its check says now, to root if it needs root.
    fn state(&self, modification: &Modification) -> Option<State> {
        let as_root = modification.check_needs_root;
        modification.verify(if as_root { self.run_as_root } else { self.run })
    }

    /// What is wrong if none of these candidates comes before.
    fn prerequisite(
        &self,
        modification: &Modification,
        index: usize,
        candidates: &'a [String],
    ) -> Option<Objection> {
        let place = |id: &String| self.ids.iter().position(|listed| listed == id);
        let is_met = |id: &'a String| match place(id) {
            Some(place) => place < index,
            None => self.is_applied(id),
        };
        if candidates.is_empty() || candidates.iter().any(is_met) {
            return None;
        }
        let id = modification.id.clone();
        let mut later = candidates.to_vec();
        later.retain(|id| place(id).is_some());
        Some(if later.is_empty() {
            let candidates = candidates.to_vec();
            Objection::MissingPrerequisite { id, candidates }
        } else {
            Objection::WrongOrder { id, after: later }
        })
    }

    /// Whether a modification outside the list is on the machine. One that only root can check
    /// is asked to root, never to what root left for everyone (`check_without_root`): that is
    /// enough for a plan, but it may be out of date. Without an answer, it does not count.
    /// Nor does what a key signed, if this key is to enrol: it is then to sign again. Nor does what signs the
    /// kernels, if it is to update: it perhaps does not sign the next one.
    fn is_applied(&self, id: &'a str) -> bool {
        if let Some(known) = self.applied.borrow().get(id) {
            return *known;
        }
        let mut modifications = self.catalogue.modifications.iter();
        let modification = modifications.find(|m| m.id == id);
        let state = modification.and_then(|m| self.state(m));
        let signs = modification.is_some_and(|m| signs_kernels(m, self.catalogue));
        let mut applied =
            state.is_some_and(|state| state == State::Done || !signs && state.is_applied());
        if applied && let Some(modification) = modification {
            let keys = self.catalogue.modifications.iter();
            applied = keys
                .filter(|key| key.needs_setup_mode && modification.requires.contains(&key.id))
                .all(|key| self.is_applied(&key.id));
        }
        self.applied.borrow_mut().insert(id, applied);
        applied
    }

    fn leftover(&self, leftover: &Leftover, action: &OwnAction, objections: &mut Vec<Objection>) {
        let id = || leftover.id.clone();
        let having = |answer| -> Vec<Detection> {
            let mut detections = action.when_none.clone();
            detections.retain(|detection| self.analysis.detection(*detection) == answer);
            detections
        };
        let (present, open) = (having(Answer::Yes), having(Answer::Undetermined));
        if !present.is_empty() {
            let detections = present;
            objections.push(Objection::RuledOut {
                id: id(),
                detections,
            });
        }
        if !open.is_empty() {
            let detections = open;
            objections.push(Objection::Undetermined {
                id: id(),
                detections,
            });
        }
        match leftover.verify(self.run).into() {
            Presence::Found => {}
            Presence::Absent => objections.push(Objection::LeftoverAbsent { id: id() }),
            Presence::Undetermined(reason) => {
                objections.push(Objection::LeftoverUndetermined { id: id(), reason });
            }
        }
    }
}

fn unsuited(id: &str, reason: ExcludedReason) -> Objection {
    let id = id.to_owned();
    match reason {
        ExcludedReason::OtherDesktop { desktops } => Objection::OtherDesktop { id, desktops },
        ExcludedReason::NotDetected { detections } => Objection::NotDetected { id, detections },
        ExcludedReason::NoneDetected { detections } => Objection::NoneDetected { id, detections },
        ExcludedReason::RuledOut { detections, .. } => Objection::RuledOut { id, detections },
        ExcludedReason::Undetermined { detections } => Objection::Undetermined { id, detections },
        _ => unreachable!("{reason:?} says nothing about the machine"),
    }
}
