//! What the helper accepts to apply.

use pixodrome_engine::{
    Analysis, Catalogue, Machine, Objection, Refusal, SUPPORTED_FEDORA, Step, analyse_as_root,
    objections,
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
    let analysis = analyse_machine(machine)?;
    let ids: Vec<_> = ids.iter().map(String::as_str).collect();
    let as_user = |script: &str, limit| executor.run_as_user(user, script, limit);
    let as_root = |script: &str, limit| machine.run(script, limit);
    let objections = objections(&ids, catalogue, &analysis, &as_user, &as_root);
    accepted(ids.iter().map(|id| catalogue.step(id)), objections)
}

/// The steps of the list, unless something is wrong with it. Root never takes one where it has
/// nothing to do: the interface runs it itself.
pub(crate) fn accepted<'a>(
    steps: impl Iterator<Item = Option<Step<'a>>>,
    mut objections: Vec<Objection>,
) -> Result<Vec<Step<'a>>, Vec<RefusalReason>> {
    let steps: Vec<_> = steps.flatten().collect();
    let for_the_user = steps.iter().filter(|step| !step.needs_root());
    objections.extend(for_the_user.map(|step| Objection::NothingForRoot {
        id: step.id().to_owned(),
    }));
    if objections.is_empty() {
        Ok(steps)
    } else {
        Err(objections.into_iter().map(RefusalReason::List).collect())
    }
}

/// The machine and its installed desktops, whatever the interface believes.
pub(crate) fn analyse_machine(machine: &dyn Machine) -> Result<Analysis, Vec<RefusalReason>> {
    analyse_as_root(machine).map_err(|refusal| {
        vec![match refusal {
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
