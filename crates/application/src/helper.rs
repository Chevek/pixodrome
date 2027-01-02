//! The root side: what `pixodrome-helper` does, apart from its access to the
//! real system.

use std::io::{self, ErrorKind, Read, Write};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use pixodrome_engine::{
    Catalogue, DRIVER_MODULE_CHECK, INSTALLED_CATALOGUE, Machine, Step, known_local_key,
    load_catalogue,
};

use crate::apply::apply;
use crate::control::{Control, LIMIT};
use crate::update::scheduled::scheduled;
use crate::{
    Event, Executor, FORMAT, Hold, Log, RefusalReason, StopRequest, User, read_list, uninstall,
    update,
};

/// Applies this list of identifiers and writes the events, one per line. The
/// commands come from the installed catalogue, and the user from `pkexec`: the
/// interface chooses neither. The input only serves to ask for the stop: its end
/// does, as would anything written there. [`update::ARGUMENT`] alone asks for the
/// preliminary update instead, and [`uninstall::ARGUMENT`] first, to uninstall this software.
///
/// The application has its own thread. An interface that reads nothing for a
/// while, or that is gone, holds back neither it nor its log.
pub fn run(
    ids: &[String],
    machine: &dyn Machine,
    executor: &dyn Executor,
    input: impl Read + Send + 'static,
    output: &mut dyn Write,
) {
    if ids == [update::ARGUMENT] {
        return update::helper::run(machine, executor, input, output);
    }
    let stop = Arc::new(StopRequest::default());
    serve(
        executor,
        output,
        |channel| listen(input, Arc::clone(&stop), channel),
        |channel| match ids {
            [action, ids @ ..] if action == uninstall::ARGUMENT => {
                uninstall::accept(ids, machine, executor, &stop, channel)
            }
            ids => accept(ids, machine, executor, &stop, channel),
        },
    );
}

/// Leaves the session of the user, then does this work in its own thread, after `listen`, and
/// writes its events as they come.
pub(crate) fn serve(
    executor: &dyn Executor,
    output: &mut dyn Write,
    listen: impl FnOnce(Arc<Mutex<Channel<'static>>>),
    work: impl FnOnce(&Mutex<Channel<'static>>) -> Result<(), Vec<RefusalReason>> + Send,
) {
    let (sender, lines) = mpsc::channel();
    let end = SaysTheEnd(sender.clone());
    let mut channel = Channel::new(Lines(sender));
    channel.not_left = executor.leave_session().err();
    let channel = Arc::new(Mutex::new(channel));
    listen(Arc::clone(&channel));
    thread::scope(|scope| {
        let channel = &*channel;
        scope.spawn(move || {
            let _end = end;
            if let Err(reasons) = work(channel) {
                let format = FORMAT;
                lock(channel).send(&Event::Refused { format, reasons });
            }
        });
        for line in lines.iter().map_while(|line| line) {
            // The interface may be gone: what is in progress must still end well.
            let _ = output.write_all(&line).and_then(|()| output.flush());
        }
    });
}

/// Waits for the request, in a thread that ends with the process.
fn listen(
    mut input: impl Read + Send + 'static,
    stop: Arc<StopRequest>,
    channel: Arc<Mutex<Channel<'static>>>,
) {
    thread::spawn(move || {
        while matches!(input.read(&mut [0]), Err(error) if error.kind() == ErrorKind::Interrupted) {
        }
        stop.receive(|| lock(&channel).request_stop());
    });
}

/// Gives each line to the thread that writes to the interface. `None` is the end.
struct Lines(Sender<Option<Vec<u8>>>);

impl Write for Lines {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let _ = self.0.send(Some(bytes.to_vec()));
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Sends `None` once it is dropped, even if the application panics.
pub(crate) struct SaysTheEnd<T>(pub(crate) Sender<Option<T>>);

impl<T> Drop for SaysTheEnd<T> {
    fn drop(&mut self) {
        let _ = self.0.send(None);
    }
}

pub(crate) fn lock<'a, 'b>(channel: &'a Mutex<Channel<'b>>) -> MutexGuard<'a, Channel<'b>> {
    channel.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where every event goes: to the interface, and to the log unless it is secret.
pub struct Channel<'a> {
    interface: Box<dyn Write + Send + 'a>,
    log: Option<Log<Box<dyn Write + Send + 'a>>>,
    /// Between the first event, which gives the format, and the report, last.
    applying: bool,
    stop_requested: bool,
    /// Why the helper is still in the session of the user, until it is told.
    not_left: Option<io::Error>,
}

impl<'a> Channel<'a> {
    pub fn new(interface: impl Write + Send + 'a) -> Self {
        Self {
            interface: Box::new(interface),
            log: None,
            applying: false,
            stop_requested: false,
            not_left: None,
        }
    }

    /// Keeps the next events in this log, if it can be written.
    pub fn open_log(&mut self, output: Box<dyn Write + Send + 'a>) -> io::Result<()> {
        self.log = Some(Log::new(output)?);
        Ok(())
    }

    pub fn send(&mut self, event: &Event) {
        let failed = self.log.as_mut().is_some_and(|log| log.write(event));
        // It has its place between the first event and the report too.
        let first = matches!(event, Event::Started { .. } | Event::UpdateStarted { .. });
        if failed && !first {
            self.tell(&Event::LogIncomplete);
        }
        self.tell(event);
        if failed && first {
            self.tell(&Event::LogIncomplete);
        }
        match event {
            Event::Started { .. } | Event::UpdateStarted { .. } => {
                self.applying = true;
                if let Some(error) = self.not_left.take() {
                    let detail = error.to_string();
                    self.send(&Event::SessionNotLeft { detail });
                }
                if self.stop_requested {
                    self.send(&Event::StopRequested);
                }
            }
            Event::Report(_) | Event::UpdateReport(_) => self.applying = false,
            _ => {}
        }
    }

    /// Tells it in its place, or never if the application is over or refused.
    pub(crate) fn request_stop(&mut self) {
        self.stop_requested = true;
        if self.applying {
            self.send(&Event::StopRequested);
        }
    }

    pub(crate) fn log_commands(&mut self, commands: &str) {
        if self
            .log
            .as_mut()
            .is_some_and(|log| log.write_commands(commands))
        {
            self.tell(&Event::LogIncomplete);
        }
    }

    fn tell(&mut self, event: &Event) {
        if let Ok(mut line) = event.to_interface() {
            line.push(b'\n');
            let _ = self
                .interface
                .write_all(&line)
                .and_then(|()| self.interface.flush());
        }
    }
}

/// Who asks, and what keeps any other action of the helper away: to call before reading a
/// machine that another one may be changing.
pub(crate) fn authorise(
    machine: &dyn Machine,
    executor: &dyn Executor,
) -> Result<(User, Hold), Vec<RefusalReason>> {
    let user = User::from_pkexec(machine).ok_or(vec![RefusalReason::NoSessionUser])?;
    match executor.be_alone() {
        Ok(Some(alone)) => Ok((user, alone)),
        Ok(None) => Err(vec![RefusalReason::AlreadyRunning]),
        Err(_) => Err(vec![RefusalReason::LockUnavailable]),
    }
}

pub(crate) fn open_log(
    executor: &dyn Executor,
    channel: &Mutex<Channel>,
) -> Result<(), Vec<RefusalReason>> {
    let log = executor.create_log();
    let log = log.and_then(|log| lock(channel).open_log(log));
    log.map_err(|_| vec![RefusalReason::LogNotWritable])
}

/// The only source of the commands.
pub(crate) fn installed_catalogue(machine: &dyn Machine) -> Result<Catalogue, Vec<RefusalReason>> {
    let source = machine.read_file(INSTALLED_CATALOGUE).ok();
    let catalogue = source.and_then(|source| load_catalogue(&source).ok());
    catalogue.ok_or(vec![RefusalReason::InvalidCatalogue])
}

/// Refuses before the first command, or applies the whole list.
fn accept(
    ids: &[String],
    machine: &dyn Machine,
    executor: &dyn Executor,
    stop: &StopRequest,
    channel: &Mutex<Channel>,
) -> Result<(), Vec<RefusalReason>> {
    let (user, _alone) = authorise(machine, executor)?;
    let catalogue = installed_catalogue(machine)?;
    // For the next plan, if this list is refused because akmods made another key, or because the
    // unknown key is not the one of akmods.
    let known = known_local_key(machine);
    executor.publish_local_key();
    let steps = read_list(ids, &catalogue, &user, machine, executor);
    let steps = steps.map_err(|mut reasons| {
        let is_about_list = reasons.iter().any(|r| matches!(r, RefusalReason::List(_)));
        if is_about_list && known_local_key(machine) != known {
            reasons.push(RefusalReason::RunAgain);
        }
        reasons
    })?;
    // A transaction would cancel it, even one of Pixodrome: the interface proposes to restart
    // for it first, so an application that comes here all the same is a mistake. The list can
    // then only be the repair of the NVIDIA driver, if its module is missing: the user was told.
    let repairs = || {
        let module = machine.run(DRIVER_MODULE_CHECK, LIMIT);
        module.is_ok_and(|output| output.code == Some(1))
    };
    if scheduled(machine).is_some() && !repairs() {
        return Err(vec![RefusalReason::OtherUpdateScheduled]);
    }
    start(&steps, &catalogue, &user, machine, executor, stop, channel)
}

/// Runs these steps, which are accepted, if their transactions are controlled and can be logged.
pub(crate) fn start(
    steps: &[Step],
    catalogue: &Catalogue,
    user: &User,
    machine: &dyn Machine,
    executor: &dyn Executor,
    stop: &StopRequest,
    channel: &Mutex<Channel>,
) -> Result<(), Vec<RefusalReason>> {
    if !Control::new(user, machine, executor).blocks() {
        return Err(vec![RefusalReason::TransactionsNotControlled]);
    }
    // Last: a refused list has no log.
    open_log(executor, channel)?;
    apply(
        steps,
        catalogue,
        user,
        machine,
        executor,
        stop,
        &mut |event| {
            let mut channel = lock(channel);
            channel.send(event);
            if let Event::StepStarted { id, .. } = event
                && let Some(step) = steps.iter().find(|step| step.id() == id)
                && let Some(commands) = step.commands()
            {
                channel.log_commands(commands);
            }
        },
    );
    Ok(())
}
