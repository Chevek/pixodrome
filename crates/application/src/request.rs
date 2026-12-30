//! What the helper accepts to apply.

use pixodrome_engine::{
    Analysis, Catalogue, Machine, Refusal, SUPPORTED_FEDORA, Step, analyse_for, objections,
};

use crate::{Executor, RefusalReason, User};

/// Finds the whole list in the catalogue, or refuses it with every reason. The
/// interface is not trusted: the machine is analysed again. `machine` reads with
/// the rights of root, but the checks run with those of the user, as for the plan, unless they
/// need root, or decide about the kernel, the driver and the keys.
pub fn read_list<'a>(
    ids: &[String],
    catalogue: &'a Catalogue,
    user: &User,
    machine: &dyn Machine,
    executor: &dyn Executor,
) -> Result<Vec<Step<'a>>, Vec<RefusalReason>> {
    if ids.is_empty() {
        return Err(vec![RefusalReason::EmptyList]);
    }
    let analysis = analyse_session(user, machine)?;
    let ids: Vec<_> = ids.iter().map(String::as_str).collect();
    let as_user = |script: &str, limit| executor.run_as_user(user, script, limit);
    let as_root = |script: &str, limit| machine.run(script, limit);
    let objections = objections(&ids, catalogue, &analysis, &as_user, &as_root);
    if !objections.is_empty() {
        return Err(objections.into_iter().map(RefusalReason::List).collect());
    }
    let steps = ids.iter().filter_map(|id| catalogue.step(id));
    Ok(steps.collect())
}

/// The machine and the desktop of this user, whatever the interface believes.
pub(crate) fn analyse_session(
    user: &User,
    machine: &dyn Machine,
) -> Result<Analysis, Vec<RefusalReason>> {
    analyse_for(machine, || user.desktop(machine)).map_err(|refusal| {
        vec![match refusal {
            Refusal::UnsupportedDesktop { .. } => RefusalReason::UnsupportedDesktop,
            Refusal::VersionTooRecent { found } => RefusalReason::VersionTooRecent {
                found,
                supported: SUPPORTED_FEDORA.to_vec(),
            },
            Refusal::PastEndOfLife { fedora, end, today } => {
                RefusalReason::PastEndOfLife { fedora, end, today }
            }
            Refusal::NotFedora { .. }
            | Refusal::FedoraAtomic
            | Refusal::VersionTooOld { .. }
            | Refusal::UnknownVersion { .. }
            | Refusal::Unreadable { .. } => RefusalReason::UnsupportedMachine,
        }]
    })
}
