//! The root side: what `pixodrome-helper` does, apart from its access to the
//! real system.

use std::io::{self, Write};

use pixodrome_engine::{INSTALLED_CATALOGUE, Machine, load_catalogue};

use crate::control::Control;
use crate::{Event, Executor, FORMAT, Log, RefusalReason, Step, User, apply, read_list};

/// Applies this list of identifiers and writes the events, one per line. The
/// commands come from the installed catalogue, and the user from `pkexec`: the
/// interface chooses neither.
pub fn run(ids: &[String], machine: &dyn Machine, executor: &dyn Executor, output: &mut dyn Write) {
    let mut channel = Channel::new(output);
    if let Err(reasons) = accept(ids, machine, executor, &mut channel) {
        let format = FORMAT;
        channel.send(&Event::Refused { format, reasons });
    }
}

/// Where every event goes: to the interface, and to the log unless it is secret.
pub struct Channel<'a> {
    interface: &'a mut dyn Write,
    log: Option<Log<Box<dyn Write + 'a>>>,
}

impl<'a> Channel<'a> {
    pub fn new(interface: &'a mut dyn Write) -> Self {
        Self {
            interface,
            log: None,
        }
    }

    /// Keeps the next events in this log, if it can be written.
    pub fn open_log(&mut self, output: Box<dyn Write + 'a>) -> io::Result<()> {
        self.log = Some(Log::new(output)?);
        Ok(())
    }

    pub fn send(&mut self, event: &Event) {
        let failed = self.log.as_mut().is_some_and(|log| log.write(event));
        // Between the first event, which gives the format, and the report, last.
        let first = matches!(event, Event::Started { .. });
        if failed && !first {
            self.tell(&Event::LogIncomplete);
        }
        self.tell(event);
        if failed && first {
            self.tell(&Event::LogIncomplete);
        }
    }

    fn log_commands(&mut self, step: &Step) {
        if self
            .log
            .as_mut()
            .is_some_and(|log| log.write_commands(step))
        {
            self.tell(&Event::LogIncomplete);
        }
    }

    fn tell(&mut self, event: &Event) {
        if let Ok(mut line) = event.to_interface() {
            line.push(b'\n');
            // The interface may be gone: what is in progress must still end well.
            let _ = self
                .interface
                .write_all(&line)
                .and_then(|()| self.interface.flush());
        }
    }
}

/// Refuses before the first command, or applies the whole list.
fn accept(
    ids: &[String],
    machine: &dyn Machine,
    executor: &dyn Executor,
    channel: &mut Channel,
) -> Result<(), Vec<RefusalReason>> {
    let user = User::from_pkexec(machine).ok_or(vec![RefusalReason::NoSessionUser])?;
    let catalogue = machine
        .read_file(INSTALLED_CATALOGUE)
        .ok()
        .and_then(|source| load_catalogue(&source).ok())
        .ok_or(vec![RefusalReason::InvalidCatalogue])?;
    let steps = read_list(ids, &catalogue, &user, machine, executor)?;
    if !Control::new(&user, machine, executor).blocks() {
        return Err(vec![RefusalReason::TransactionsNotControlled]);
    }
    // Last: a refused list has no log.
    let log = executor.create_log().and_then(|log| channel.open_log(log));
    log.map_err(|_| vec![RefusalReason::LogNotWritable])?;
    apply(&steps, &catalogue, &user, machine, executor, &mut |event| {
        channel.send(event);
        if let Event::StepStarted { id, .. } = event
            && let Some(step) = steps.iter().find(|step| step.id() == id)
        {
            channel.log_commands(step);
        }
    });
    Ok(())
}
