//! The local key first: what works is only replaced by what this key signs once Secure Boot has it,
//! and a CachyOS kernel only comes then, already signed. The user may miss the MOK screen, and would
//! then have neither. The first pass asks for the key, the next one does what waited. The plan and
//! the root helper follow the same rule, but each asks in its own way whether the key is still to
//! enrol: root never trusts the copy of its certificate that the plan reads.

use crate::driver_module::{DriverSignature, is_driver};
use crate::resolution::{NVIDIA_DRIVERS, Resolution, Selection, alternatives};
use crate::secure_boot::signs_kernels;
use crate::states::Presence;
use crate::suitability::may_have_its_hardware;
use crate::{Analysis, Answer, Catalogue, Detection, Leftover, Modification, Warning};

/// What asks to enrol the local key. Where this has nothing to do, Secure Boot accepts this key.
pub(crate) const LOCAL_KEY_REQUEST: &str = "secure-boot-mok";

/// What a plan leaves for the pass that comes after the MOK screen.
pub(crate) struct NextPass<'a> {
    pub(crate) key: &'a Modification,
    /// In the order of application, with what needs them.
    pub(crate) waiting: Vec<&'a Modification>,
    /// What stays until then, or perhaps: modifications and leftovers. Empty for a kernel.
    pub(crate) kept: Vec<&'a str>,
}

impl<'a> NextPass<'a> {
    /// Nothing if all that is selected can come in this pass.
    pub(crate) fn new(resolution: &Resolution<'a, '_>, selection: &Selection<'a>) -> Option<Self> {
        let analysis = resolution.analysis;
        // The driver in use does not work: replacing it is the repair.
        if analysis.missing_module.is_some() {
            return None;
        }
        let to_run = |m: &Modification| analysis.state(m).to_run();
        let mut selected = selection.modifications();
        let key = selected.find(|m| m.id == LOCAL_KEY_REQUEST && to_run(m))?;
        let found = OnMachine {
            modification: &|m| match analysis.state(m).into() {
                Presence::Absent if analysis.is_applied(m) => Presence::Found,
                presence => presence,
            },
            leftover: &|leftover| analysis.presence(leftover),
            refuses_driver: &|| analysis.driver_signature == DriverSignature::Refused,
        };
        let mut kept = Vec::new();
        let mut waits = |m: &Modification| {
            let instead = to_run(m)
                .then(|| kept_instead_of(m, resolution.catalogue, analysis, &found))
                .flatten();
            let waits = instead.is_some();
            kept.extend(instead.into_iter().flatten());
            waits
        };
        let first: Vec<_> = selection.modifications().filter(|m| waits(m)).collect();
        if first.is_empty() {
            return None;
        }
        let waiting = resolution.held_back_by(selection, |m| first.iter().any(|f| f.id == m.id));
        Some(Self { key, waiting, kept })
    }

    pub(crate) fn has(&self, modification: &Modification) -> bool {
        self.waiting.iter().any(|m| m.id == modification.id)
    }

    pub(crate) fn keeps(&self, id: &str) -> bool {
        self.kept.contains(&id)
    }
}

impl From<&NextPass<'_>> for Warning {
    fn from(next: &NextPass) -> Self {
        Self::LocalKeyFirst {
            key: next.key.id.clone(),
            waiting: next.waiting.iter().map(|m| m.id.clone()).collect(),
            kept: next.kept.iter().map(|id| id.to_string()).collect(),
        }
    }
}

/// Whether a modification or a leftover is on the machine, by the states of the plan or by
/// the checks that the root helper runs again.
pub(crate) struct OnMachine<'f> {
    pub(crate) modification: &'f dyn Fn(&Modification) -> Presence,
    pub(crate) leftover: &'f dyn Fn(&Leftover) -> Presence,
    /// Whether Secure Boot refuses the driver in use, for certain and whatever kernel starts. Not
    /// if its key only waits for the MOK screen, nor without an answer.
    pub(crate) refuses_driver: &'f dyn Fn() -> bool,
}

/// The rule: what this computer keeps instead of this modification as long as the local key is
/// to enrol. `None` if it does not have to wait. A doubt keeps what is perhaps there. Nothing for a
/// kernel and what makes it start by default, which wait all the same: the kernel of Fedora starts.
/// Unless the personal key signs the one that is there, which goes on starting.
pub(crate) fn kept_instead_of<'a>(
    modification: &Modification,
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    found: &OnMachine,
) -> Option<Vec<&'a str>> {
    let is_signed_by_it = modification
        .requires_if_secure_boot
        .iter()
        .any(|key| key == LOCAL_KEY_REQUEST);
    if !is_signed_by_it {
        return None;
    }
    let may_be_there = |presence| !matches!(presence, Presence::Absent);
    // It replaces nothing: it is already there, or no other one is.
    if matches!((found.modification)(modification), Presence::Found) {
        return None;
    }
    if !is_driver(modification) {
        // The factory keys leave its signatures behind, which then count for nothing.
        let has_personal_key = !modification.unsigned_kernel
            && analysis.detection(Detection::PersonalKey) == Answer::Yes;
        let is_signed_otherwise = has_personal_key
            && catalogue.modifications.iter().any(|m| {
                alternatives(modification, analysis).any(|ids| ids.contains(&m.id))
                    && signs_kernels(m, catalogue)
                    && matches!((found.modification)(m), Presence::Found)
            });
        return (!is_signed_otherwise).then(Vec::new);
    }
    let drivers = catalogue.modifications.iter().filter(|m| {
        is_driver(m)
            && m.id != modification.id
            && may_have_its_hardware(m, analysis)
            && may_be_there((found.modification)(m))
    });
    let leftovers = catalogue.leftovers.iter().filter(|l| {
        l.choice.as_deref() == Some(NVIDIA_DRIVERS) && may_be_there((found.leftover)(l))
    });
    let ids = drivers.map(|m| &m.id).chain(leftovers.map(|l| &l.id));
    let kept: Vec<_> = ids.map(String::as_str).collect();
    // One that Secure Boot refuses does nothing already: missing the MOK screen loses nothing.
    (!kept.is_empty() && !(found.refuses_driver)()).then_some(kept)
}
