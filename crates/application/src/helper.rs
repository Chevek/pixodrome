//! The root side: what `pixodrome-helper` does, apart from its access to the
//! real system.

use std::io::{self, ErrorKind, Read, Write};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread;

use pixodrome_engine::{INSTALLED_CATALOGUE, Machine, load_catalogue};

use crate::control::Control;
use crate::{
    Event, Executor, FORMAT, Log, RefusalReason, Step, StopRequest, User, apply, read_list,
};

/// Applies this list of identifiers and writes the events, one per line. The
/// commands come from the installed catalogue, and the user from `pkexec`: the
/// interface chooses neither. The input only serves to ask for the stop: its end
/// does, as would anything written there.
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
    let (sender, lines) = mpsc::channel();
    let end = SaysTheEnd(sender.clone());
    let channel = Arc::new(Mutex::new(Channel::new(Lines(sender))));
    let stop = Arc::new(StopRequest::default());
    listen(input, Arc::clone(&stop), Arc::clone(&channel));
    thread::scope(|scope| {
        let (stop, channel) = (&*stop, &*channel);
        scope.spawn(move || {
            let _end = end;
            if let Err(reasons) = accept(ids, machine, executor, stop, channel) {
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

/// Even if the application panics.
struct SaysTheEnd(Sender<Option<Vec<u8>>>);

impl Drop for SaysTheEnd {
    fn drop(&mut self) {
        let _ = self.0.send(None);
    }
}

fn lock<'a, 'b>(channel: &'a Mutex<Channel<'b>>) -> MutexGuard<'a, Channel<'b>> {
    channel.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where every event goes: to the interface, and to the log unless it is secret.
pub struct Channel<'a> {
    interface: Box<dyn Write + Send + 'a>,
    log: Option<Log<Box<dyn Write + Send + 'a>>>,
    /// Between the first event, which gives the format, and the report, last.
    applying: bool,
    stop_requested: bool,
}

impl<'a> Channel<'a> {
    pub fn new(interface: impl Write + Send + 'a) -> Self {
        Self {
            interface: Box::new(interface),
            log: None,
            applying: false,
            stop_requested: false,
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
        let first = matches!(event, Event::Started { .. });
        if failed && !first {
            self.tell(&Event::LogIncomplete);
        }
        self.tell(event);
        if failed && first {
            self.tell(&Event::LogIncomplete);
        }
        match event {
            Event::Started { .. } => {
                self.applying = true;
                if self.stop_requested {
                    self.send(&Event::StopRequested);
                }
            }
            Event::Report(_) => self.applying = false,
            _ => {}
        }
    }

    /// Tells it in its place, or never if the application is over or refused.
    fn request_stop(&mut self) {
        self.stop_requested = true;
        if self.applying {
            self.send(&Event::StopRequested);
        }
    }

    fn log_commands(&mut self, step: &Step) {
        if self
            .log
            .as_mut()
            .is_some_and(|log| log.write_commands(step.commands()))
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

/// Refuses before the first command, or applies the whole list.
fn accept(
    ids: &[String],
    machine: &dyn Machine,
    executor: &dyn Executor,
    stop: &StopRequest,
    channel: &Mutex<Channel>,
) -> Result<(), Vec<RefusalReason>> {
    let user = User::from_pkexec(machine).ok_or(vec![RefusalReason::NoSessionUser])?;
    // Before reading a machine that another application is changing.
    let _alone = match executor.be_alone() {
        Ok(Some(alone)) => alone,
        Ok(None) => return Err(vec![RefusalReason::AlreadyRunning]),
        Err(_) => return Err(vec![RefusalReason::LockUnavailable]),
    };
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
    let log = executor.create_log();
    let log = log.and_then(|log| lock(channel).open_log(log));
    log.map_err(|_| vec![RefusalReason::LogNotWritable])?;
    apply(
        &steps,
        &catalogue,
        &user,
        machine,
        executor,
        stop,
        &mut |event| {
            let mut channel = lock(channel);
            channel.send(event);
            if let Event::StepStarted { id, .. } = event
                && let Some(step) = steps.iter().find(|step| step.id() == id)
            {
                channel.log_commands(step);
            }
        },
    );
    Ok(())
}
