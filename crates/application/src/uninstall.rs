//! The action of the root helper that uninstalls software: apart from any plan, and only what the
//! user named (docs/adr/0013). It receives identifiers, and the catalogue gives the commands.

use std::sync::Mutex;

use pixodrome_engine::{Machine, uninstall_objections};

use crate::helper::{Channel, authorise, installed_catalogue, start};
use crate::request::analyse_machine;
use crate::update::scheduled::scheduled;
use crate::{Executor, RefusalReason, StopRequest};

/// What the helper receives before the identifiers.
pub const ARGUMENT: &str = "--uninstall";

/// Refuses before the first command, whatever the interface believes, or goes to the report.
pub(crate) fn accept(
    ids: &[String],
    machine: &dyn Machine,
    executor: &dyn Executor,
    stop: &StopRequest,
    channel: &Mutex<Channel>,
) -> Result<(), Vec<RefusalReason>> {
    let (user, _alone) = authorise(machine, executor)?;
    let catalogue = installed_catalogue(machine)?;
    analyse_machine(machine)?;
    let ids: Vec<_> = ids.iter().map(String::as_str).collect();
    if ids.is_empty() {
        return Err(vec![RefusalReason::EmptyList]);
    }
    let as_user = |script: &str, limit| executor.run_as_user(&user, script, limit);
    let objections = uninstall_objections(&ids, &catalogue, &as_user);
    if !objections.is_empty() {
        return Err(objections.into_iter().map(RefusalReason::List).collect());
    }
    // The transaction would cancel it.
    if scheduled(machine).is_some() {
        return Err(vec![RefusalReason::OtherUpdateScheduled]);
    }
    let steps = ids.iter().filter_map(|id| catalogue.uninstall_step(id));
    let steps: Vec<_> = steps.collect();
    start(&steps, &catalogue, &user, machine, executor, stop, channel)
}
