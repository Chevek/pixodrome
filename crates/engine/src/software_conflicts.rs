//! Software that cannot be with a driver, or that Secure Boot stops: the virtual camera of OBS Studio,
//! with its module. What is there keeps it out, and never leaves for it. The other way round, it leaves
//! or stops working, and the plan says so first. What prevents its module: `software_module.rs`.

use serde::Serialize;

use crate::decision::LocalKey;
use crate::resolution::Selection;
use crate::secure_boot::refused_kernels;
use crate::software_module::{local_key, starts_cachyos};
use crate::suitability::same_group;
use crate::{Analysis, Answer, Catalogue, Detection, Modification, Role, State, Warning};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum SoftwareLoss {
    /// The commands of this driver of the plan remove it: they remove `akmods`, which builds its
    /// module.
    RemovedBy { by: String },
    /// It stays, but does nothing while Secure Boot is on.
    SecureBoot,
    /// The same, once the local key has left: this plan removes it, or the next start does.
    KeyRemoved,
}

/// What is there, that this software cannot be with, and that nothing of what comes replaces.
pub(crate) fn in_the_way<'a>(
    software: &Modification,
    catalogue: &'a Catalogue,
    comes: impl Fn(&Modification) -> bool,
    is_there: impl Fn(&'a Modification) -> bool,
) -> Vec<&'a Modification> {
    let modifications = || catalogue.modifications.iter();
    let is_replaced = |m: &Modification| modifications().any(|o| same_group(m, o) && comes(o));
    let in_the_way = modifications().filter(|m| {
        software.is_software()
            && software.conflicts.contains(&m.id)
            && !comes(m)
            && !is_replaced(m)
            && is_there(m)
    });
    in_the_way.collect()
}

/// The installed software that Secure Boot stops once it is on, whether it is on now or not. Not one
/// whose module the local key signed, nor the one of a kernel of CachyOS that starts then.
pub fn lost_with_secure_boot<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
) -> impl Iterator<Item = &'a Modification> {
    let is_own = starts_cachyos(catalogue, analysis, |_| false)
        && refused_kernels(catalogue, analysis).is_none();
    let has_key = local_key(catalogue, analysis) == LocalKey::Enrolled;
    let modifications = catalogue.modifications.iter();
    modifications.filter(move |m| {
        let is_signed = has_key && analysis.state(m) == State::Done;
        m.needs_module && analysis.is_applied(m) && !is_own && !is_signed
    })
}

/// The driver of this selection whose commands are to run, and remove this software.
pub(crate) fn removed_by<'a>(
    software: &Modification,
    selection: &Selection<'a>,
    analysis: &Analysis,
) -> Option<&'a Modification> {
    let mut modifications = selection.modifications();
    modifications.find(|m| {
        software.is_software()
            && m.is_driver_for_secure_boot()
            && m.conflicts.contains(&software.id)
            && analysis.state(m).to_run()
    })
}

pub(crate) fn warnings(
    catalogue: &Catalogue,
    analysis: &Analysis,
    selection: &Selection,
) -> Vec<Warning> {
    let modifications = catalogue.modifications.iter();
    let removed: Vec<_> = modifications
        .filter(|m| analysis.is_applied(m))
        .filter_map(|m| Some((m, removed_by(m, selection, analysis)?)))
        .collect();
    let modifications = catalogue.modifications.iter();
    let staying = modifications
        .filter(|m| m.needs_module && analysis.is_applied(m))
        .filter(|m| !removed.iter().any(|(removed, _)| removed.id == m.id));
    let stopped = staying.filter_map(|m| Some((m, stopped(m, catalogue, analysis, selection)?)));
    let lost = |id: &String, cause| Warning::SoftwareLost {
        id: id.clone(),
        cause,
    };
    let leaving = removed.iter().map(|(software, by)| {
        let by = by.id.clone();
        lost(&software.id, SoftwareLoss::RemovedBy { by })
    });
    let stopped = stopped.map(|(m, cause)| lost(&m.id, cause));
    leaving.chain(stopped).collect()
}

/// Nothing on a guess: another key that is enrolled perhaps signed it.
fn stopped(
    software: &Modification,
    catalogue: &Catalogue,
    analysis: &Analysis,
    selection: &Selection,
) -> Option<SoftwareLoss> {
    let comes = |m: &Modification| selection.contains(&m.id);
    let has = |role| catalogue.with_role(role).is_some_and(comes);
    if starts_cachyos(catalogue, analysis, comes) {
        return None;
    }
    let key = local_key(catalogue, analysis);
    if key == LocalKey::Leaving || has(Role::RemoveLocalKey) {
        return Some(SoftwareLoss::KeyRemoved);
    }
    // In Setup Mode, nothing refuses it before the factory keys come back.
    let is_refused = analysis.state(software) != State::Done
        || analysis.detection(Detection::SetupMode) == Answer::Yes;
    let is_on = analysis.detection(Detection::SecureBoot) == Answer::Yes;
    (is_on && is_refused && key == LocalKey::Absent && !has(Role::EnrolLocalKey))
        .then_some(SoftwareLoss::SecureBoot)
}
