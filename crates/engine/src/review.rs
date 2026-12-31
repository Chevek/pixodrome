//! Whether a list of identifiers may be applied to this machine. It comes from an
//! interface that nobody trusts: only what would be wrong here matters, not
//! whether [`crate::compute_plan`] would propose exactly this list.

use std::cell::RefCell;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::decision::{self, Driver, Entries, Facts, Found, LocalKey, Unfit, UniversalBlueKey};
use crate::driver_module::{DriverSignature, MissingModule, is_driver, repair};
use crate::former_key::is_signed_by_former_key;
use crate::local_key_first::LOCAL_KEY_REQUEST;
use crate::resolution::{NVIDIA_DRIVERS, alternatives};
use crate::role::LeftoverRole;
use crate::software_conflicts::in_the_way;
use crate::software_module::ModuleObstacle;
use crate::states::{LIMIT, Presence, interpret};
use crate::suitability::{
    exclude_each_other, is_relevant, lift_of, may_have_its_hardware, unsuited_reasons,
};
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
    /// The local key, which this list also asks to enrol, signs it: until the user confirms
    /// this key, it would replace a driver that works, or perhaps.
    AwaitingLocalKey {
        id: String,
    },
    /// The same for this driver, and for the key of Universal Blue that signs it.
    AwaitingUniversalBlueKey {
        id: String,
    },
    /// They cannot be together.
    Incompatible {
        ids: [String; 2],
    },
    /// It cannot go with this modification or this leftover, which is on the computer or which its
    /// next start asks for.
    IncompatibleWithComputer {
        id: String,
        with: String,
    },
    /// The same, but nothing tells whether this one is there.
    PerhapsIncompatibleWithComputer {
        id: String,
        with: String,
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
    /// It only has commands for the session of the user: the interface runs them, never root.
    NothingForRoot {
        id: String,
    },
    /// Only for an uninstallation, like those below: nothing else is ever uninstalled.
    NotSoftware {
        id: String,
    },
    NotInstalled {
        id: String,
    },
    /// Not the one of the catalogue: this leftover is there, that only the user removes, with this
    /// command. `replaceable`: the commands of the software replace it, if the user adds it.
    AnotherForm {
        id: String,
        leftover: String,
        title: String,
        removed_with: String,
        replaceable: bool,
    },
    /// Its check gave no answer: nothing is uninstalled on a guess.
    InstalledUndetermined {
        id: String,
        reason: UndeterminedReason,
    },
    /// Perhaps by another user, or without a window.
    SoftwareOpen {
        id: String,
    },
    SoftwareOpenUndetermined {
        id: String,
        reason: UndeterminedReason,
    },
    /// Its commands would erase these data of the user.
    WouldEraseData {
        id: String,
        path: String,
    },
    /// Nothing tells whether they would erase some.
    ErasedDataUndetermined {
        id: String,
        reason: UndeterminedReason,
    },
}

/// All that is wrong with this list on this machine: empty for every
/// [`crate::Plan::ids_to_run`] of the same machine. The analysis needs no states:
/// the few checks that matter here are run again, with the rights of the user (`run`), or of
/// root (`run_as_root`) for those that need them and for all those about the kernel, the driver
/// and the key. These are judged twice: by the rules of the catalogue, which name everything that is
/// wrong, then by [`decision::check`], which knows what must never be lost.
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
    let judge = Judge::new(ids, catalogue, analysis, run_as_root);
    let review = Review {
        ids,
        catalogue,
        analysis,
        run,
        run_as_root,
        judge: judge.as_ref(),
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
                    Step::Leftover(..) | Step::Uninstall(..) => None,
                }));
            }
            // [`Catalogue::step`] never gives it: a list only applies.
            Step::Uninstall(..) => {}
        }
    }
    let repair = repair(catalogue, analysis, |m| ids.contains(&m.id.as_str()));
    let always_starts = judge.as_ref().map(Judge::fedora_by_default);
    let others = ids
        .iter()
        .filter(|id| !repair.contains(*id) && always_starts != Some(**id));
    let ids: Vec<_> = others.map(|id| id.to_string()).collect();
    let too_early = entries.iter().filter_map(|entry| match entry {
        Step::Modification(m) => review.comes_too_early(m).then(|| m.id.clone()),
        Step::Leftover(..) | Step::Uninstall(..) => None,
    });
    let too_early: Vec<_> = too_early.collect();
    let has_module = || MissingModule::find(catalogue, analysis, run).is_none();
    if (!ids.is_empty() || !too_early.is_empty()) && has_module() {
        let too_early = too_early.into_iter();
        objections.extend(too_early.map(|id| Objection::AwaitingLocalKey { id }));
    } else if !ids.is_empty() {
        objections.push(Objection::DriverModuleMissing { ids });
    }
    // One reason for each of them is enough.
    if let Some((id, objection)) = judge.and_then(|judge| judge.objection())
        && !objections.iter().any(|objection| objection.is_about(id))
    {
        objections.push(objection);
    }
    objections
}

impl Objection {
    fn is_about(&self, wanted: &str) -> bool {
        match self {
            Self::Incompatible { ids } => ids.iter().any(|id| id == wanted),
            Self::DriverModuleMissing { ids } => ids.iter().any(|id| id == wanted),
            Self::Unknown { id }
            | Self::Duplicate { id }
            | Self::OtherDesktop { id, .. }
            | Self::NotDetected { id, .. }
            | Self::NoneDetected { id, .. }
            | Self::RuledOut { id, .. }
            | Self::Undetermined { id, .. }
            | Self::AwaitingLocalKey { id }
            | Self::AwaitingUniversalBlueKey { id }
            | Self::IncompatibleWithComputer { id, .. }
            | Self::PerhapsIncompatibleWithComputer { id, .. }
            | Self::MissingPrerequisite { id, .. }
            | Self::WrongOrder { id, .. }
            | Self::LeftoverAbsent { id }
            | Self::LeftoverUndetermined { id, .. }
            | Self::NothingForRoot { id }
            | Self::NotSoftware { id }
            | Self::NotInstalled { id }
            | Self::AnotherForm { id, .. }
            | Self::InstalledUndetermined { id, .. }
            | Self::SoftwareOpen { id }
            | Self::SoftwareOpenUndetermined { id, .. }
            | Self::WouldEraseData { id, .. }
            | Self::ErasedDataUndetermined { id, .. } => id == wanted,
        }
    }
}

/// The part of the list about the kernel, the driver and the key, on the facts that root finds.
struct Judge<'a> {
    entries: Entries<'a>,
    steps: Vec<decision::Step>,
    facts: Facts,
}

impl<'a> Judge<'a> {
    /// `None` if nothing in the list is about them.
    fn new(
        ids: &[&str],
        catalogue: &'a Catalogue,
        analysis: &Analysis,
        run_as_root: &RunCheck,
    ) -> Option<Self> {
        let entries = Entries::new(catalogue)?;
        let steps: Vec<_> = ids.iter().filter_map(|id| entries.step(id)).collect();
        if steps.is_empty() {
            return None;
        }
        let mut analysis = analysis.clone();
        analysis.check_decision_states(catalogue, run_as_root);
        let facts = Facts::new(&entries, &analysis);
        Some(Self {
            entries,
            steps,
            facts,
        })
    }

    /// Unlike a kernel that Secure Boot may refuse: it can come even before the driver is repaired.
    fn fedora_by_default(&self) -> &'a str {
        self.id(decision::Step::FedoraByDefault)
    }

    /// Whether an earlier application asked for it, for the next start.
    fn is_asked(&self, id: &str) -> bool {
        let keys = &self.facts.keys;
        match self.entries.step(id) {
            Some(decision::Step::EnrolLocalKey) => keys.local == LocalKey::Requested,
            Some(decision::Step::RemoveLocalKey) => keys.local == LocalKey::Leaving,
            Some(decision::Step::EnrolUniversalBlueKey) => {
                keys.universal_blue == UniversalBlueKey::Requested
            }
            _ => false,
        }
    }

    fn id(&self, step: decision::Step) -> &'a str {
        &self.entries.get(step).id
    }

    /// With what it is about.
    fn objection(&self) -> Option<(&'a str, Objection)> {
        use decision::{Refusal, Step};
        let refusal = decision::check(&self.facts, &self.steps).err()?;
        let place = |step: Step| self.steps.iter().position(|other| *other == step);
        let named = |step| self.id(step).to_owned();
        Some(match refusal {
            Refusal::Twice(step) => (self.id(step), Objection::Duplicate { id: named(step) }),
            Refusal::Incompatible(step, other) => {
                let mut both = [step, other];
                both.sort_by_key(|step| place(*step));
                let ids = both.map(named);
                (self.id(step), Objection::Incompatible { ids })
            }
            Refusal::IncompatibleWith(step, found) => {
                (self.id(step), self.incompatible(named(step), found))
            }
            Refusal::NotForThisComputer(step, why) => {
                let id = named(step);
                let objection = match why {
                    Unfit::Without(detection) => Objection::NotDetected {
                        id,
                        detections: vec![detection],
                    },
                    Unfit::With(detection) => Objection::RuledOut {
                        id,
                        detections: vec![detection],
                    },
                    Unfit::Unknown(detection) => Objection::Undetermined {
                        id,
                        detections: vec![detection],
                    },
                };
                (self.id(step), objection)
            }
            Refusal::TooEarly(step, needed) => {
                let id = named(step);
                let listed = needed.iter().filter(|step| place(**step).is_some());
                let after: Vec<_> = listed.map(|step| named(*step)).collect();
                let objection = if after.is_empty() {
                    let candidates = needed.iter().map(|step| named(*step)).collect();
                    Objection::MissingPrerequisite { id, candidates }
                } else {
                    Objection::WrongOrder { id, after }
                };
                (self.id(step), objection)
            }
            Refusal::AwaitingKey(step) => {
                let id = named(step);
                let objection = match step {
                    Step::InstallDriver(Driver::Protected(_)) => {
                        Objection::AwaitingUniversalBlueKey { id }
                    }
                    _ => Objection::AwaitingLocalKey { id },
                };
                (self.id(step), objection)
            }
            Refusal::RepairFirst(step) => {
                let ids = vec![named(step)];
                (self.id(step), Objection::DriverModuleMissing { ids })
            }
        })
    }

    fn incompatible(&self, id: String, found: Found) -> Objection {
        let entry = match found {
            Found::Driver(driver) => self.id(decision::Step::InstallDriver(driver)),
            Found::LocalKeyRequest => self.id(decision::Step::EnrolLocalKey),
            Found::OtherDriver | Found::PerhapsDriver => {
                &self.entries.leftover(LeftoverRole::OtherDriver).id
            }
        };
        let with = entry.to_owned();
        if found == Found::PerhapsDriver {
            Objection::PerhapsIncompatibleWithComputer { id, with }
        } else {
            Objection::IncompatibleWithComputer { id, with }
        }
    }
}

struct Review<'a> {
    ids: &'a [&'a str],
    catalogue: &'a Catalogue,
    analysis: &'a Analysis,
    run: &'a RunCheck<'a>,
    run_as_root: &'a RunCheck<'a>,
    judge: Option<&'a Judge<'a>>,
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
        // It ends what rules this one out, and comes after it: it needs this one.
        if let Some(lift) = lift
            && !self.ids.contains(&lift.id.as_str())
            && !self.is_there(&lift.id)
        {
            objections.push(Objection::MissingPrerequisite {
                id: modification.id.clone(),
                candidates: vec![lift.id.clone()],
            });
        }
        let comes = |m: &Modification| self.ids.contains(&m.id.as_str());
        // As the plan does, nothing is said of what cannot be for this computer.
        let is_there = |m: &'a Modification| {
            is_relevant(m, self.catalogue, self.analysis) && self.is_applied(&m.id)
        };
        let others = in_the_way(modification, self.catalogue, comes, is_there);
        objections.extend(
            others
                .iter()
                .map(|other| Objection::IncompatibleWithComputer {
                    id: modification.id.clone(),
                    with: other.id.clone(),
                }),
        );
        if modification.needs_module {
            // As the decision, on what root finds itself.
            let mut analysis = self.analysis.clone();
            analysis.check_decision_states(self.catalogue, self.run_as_root);
            let obstacle = ModuleObstacle::of(modification, self.catalogue, &analysis, comes);
            objections.extend(obstacle.map(|o| o.objection(modification.id.clone())));
        }
        let required = modification.requires.iter().map(std::slice::from_ref);
        for candidates in required.chain(alternatives(modification, self.analysis)) {
            objections.extend(self.prerequisite(modification, index, candidates));
        }
    }

    /// Whether what this key signs would come before the local key, which the list asks for, is
    /// enrolled: a kernel, unless the personal key of an older Pixodrome signed the one that is there,
    /// or a driver in place of another one. A doubt keeps what is perhaps there. Judged by the decision
    /// too (`decision/check.rs`): neither relies on the other, nor on the copy of the certificate.
    fn comes_too_early(&self, modification: &Modification) -> bool {
        if modification.signed_by.as_deref() != Some(LOCAL_KEY_REQUEST)
            || !self.ids.contains(&LOCAL_KEY_REQUEST)
            || self.is_applied(LOCAL_KEY_REQUEST)
            // It replaces nothing: it is already there.
            || self.presence(modification) == Presence::Found
        {
            return false;
        }
        if !is_driver(modification) {
            return !is_signed_by_former_key(modification, self.analysis);
        }
        let has_another = self.catalogue.modifications.iter().any(|m| {
            is_driver(m)
                && m.id != modification.id
                && may_have_its_hardware(m, self.analysis)
                && self.presence(m) != Presence::Absent
        });
        let has_leftover = || {
            let mut leftovers = self.catalogue.leftovers.iter();
            leftovers.any(|l| {
                l.choice.as_deref() == Some(NVIDIA_DRIVERS)
                    && Presence::from(l.verify(self.run)) != Presence::Absent
            })
        };
        // One that Secure Boot refuses does nothing already: missing the MOK screen loses nothing.
        // Found out here, whatever the interface says.
        let is_refused = || {
            let signature = DriverSignature::find(self.catalogue, self.analysis, self.run);
            signature == DriverSignature::Refused
        };
        (has_another || has_leftover()) && !is_refused()
    }

    fn presence(&self, modification: &Modification) -> Presence {
        let state = self.state(modification).unwrap_or(State::ToDo);
        let in_place = modification.check_in_place.as_deref();
        let in_place = in_place.filter(|_| state == State::ToDo);
        match in_place.map(|script| interpret((self.run)(script, LIMIT), false)) {
            Some(State::Done) => Presence::Found,
            _ => state.into(),
        }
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
            None => self.is_there(id),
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

    /// Applied, or asked for by an earlier application if it waits for the MOK screen: the decision
    /// then tells what this is enough for.
    fn is_there(&self, id: &'a str) -> bool {
        self.is_applied(id) || self.judge.is_some_and(|judge| judge.is_asked(id))
    }

    /// Whether a modification outside the list is on the machine. One that only root can check
    /// is asked to root, never to what root left for everyone (`check_without_root`): that is
    /// enough for a plan, but it may be out of date. Without an answer, it does not count. The other
    /// form of software that counts as installed is looked for with the rights of the user, who
    /// may be the only one to see it.
    fn is_applied(&self, id: &'a str) -> bool {
        if let Some(known) = self.applied.borrow().get(id) {
            return *known;
        }
        let mut modifications = self.catalogue.modifications.iter();
        let modification = modifications.find(|m| m.id == id);
        let state = modification.and_then(|m| self.state(m));
        let mut forms = self.catalogue.leftovers.iter();
        let applied = state.as_ref().is_some_and(State::is_applied)
            || state == Some(State::ToDo)
                && forms.any(|form| {
                    form.counts_as() == Some(id)
                        && matches!(form.verify(self.run).into(), Presence::Found)
                });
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
