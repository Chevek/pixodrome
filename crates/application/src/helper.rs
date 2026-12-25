//! The root side: what `pixodrome-helper` does, apart from its access to the
//! real system.

use std::io::Write;

use pixodrome_engine::{INSTALLED_CATALOGUE, Machine, load_catalogue};

use crate::control::Control;
use crate::{Event, Executor, FORMAT, RefusalReason, User, apply, read_list};

/// Applies this list of identifiers and writes the events, one per line. The
/// commands come from the installed catalogue, and the user from `pkexec`: the
/// interface chooses neither.
pub fn run(ids: &[String], machine: &dyn Machine, executor: &dyn Executor, output: &mut dyn Write) {
    let mut send = |event: &Event| {
        if let Ok(mut line) = serde_json::to_vec(event) {
            line.push(b'\n');
            // The interface may be gone: what is in progress must still end well.
            let _ = output.write_all(&line).and_then(|()| output.flush());
        }
    };
    if let Err(reasons) = accept(ids, machine, executor, &mut send) {
        let format = FORMAT;
        send(&Event::Refused { format, reasons });
    }
}

/// Refuses before the first command, or applies the whole list.
fn accept(
    ids: &[String],
    machine: &dyn Machine,
    executor: &dyn Executor,
    send: &mut dyn FnMut(&Event),
) -> Result<(), Vec<RefusalReason>> {
    let user = User::from_pkexec(machine).ok_or(vec![RefusalReason::NoSessionUser])?;
    let catalogue = machine
        .read_file(INSTALLED_CATALOGUE)
        .ok()
        .and_then(|source| load_catalogue(&source).ok())
        .ok_or(vec![RefusalReason::InvalidCatalogue])?;
    let steps = read_list(ids, &catalogue)?;
    if !Control::new(&user, machine, executor).blocks() {
        return Err(vec![RefusalReason::TransactionsNotControlled]);
    }
    apply(&steps, &user, machine, executor, send);
    Ok(())
}
