//! Software that cannot be with a driver, a kernel or Secure Boot: the virtual camera of OBS Studio,
//! whose module is built here and signed by nothing. What is there keeps it out, and never leaves for
//! it. The other way round, it leaves or stops working, and the plan says so first.

use serde::Serialize;

use crate::resolution::Selection;
use crate::suitability::same_group;
use crate::{Analysis, Answer, Catalogue, Detection, Modification, Warning};

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "kebab-case")]
pub enum SoftwareLoss {
    /// The commands of this driver of the plan remove it: they remove `akmods`, which builds its
    /// module.
    RemovedBy { by: String },
    /// It stays, but does nothing while Secure Boot is on.
    SecureBoot,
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

/// The installed software that Secure Boot stops, whether it is on now or not.
pub fn lost_with_secure_boot<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
) -> impl Iterator<Item = &'a Modification> {
    let modifications = catalogue.modifications.iter();
    modifications.filter(|m| {
        m.is_software() && m.when_none.contains(&Detection::SecureBoot) && analysis.is_applied(m)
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
    let is_on = analysis.detection(Detection::SecureBoot) == Answer::Yes;
    let stopped = lost_with_secure_boot(catalogue, analysis)
        .filter(|m| is_on && !removed.iter().any(|(removed, _)| removed.id == m.id));
    let lost = |id: &String, cause| Warning::SoftwareLost {
        id: id.clone(),
        cause,
    };
    let leaving = removed.iter().map(|(software, by)| {
        let by = by.id.clone();
        lost(&software.id, SoftwareLoss::RemovedBy { by })
    });
    let stopped = stopped.map(|m| lost(&m.id, SoftwareLoss::SecureBoot));
    leaving.chain(stopped).collect()
}
