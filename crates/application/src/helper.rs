//! The root side: what `pixodrome-helper` does, apart from its access to the
//! real system.

use std::io::{ErrorKind, Read, Write};
use std::sync::Arc;
use std::sync::mpsc::{self, Sender};
use std::thread;

use pixodrome_engine::{INSTALLED_CATALOGUE, Machine, load_catalogue};

use crate::{Event, Executor, FORMAT, RefusalReason, StopRequest, User, apply, read_list};

enum Message {
    Event(Event),
    StopRequested,
    /// Nothing more to apply.
    Ended,
}

/// Applies this list of identifiers and writes the events, one per line. The
/// commands come from the installed catalogue, and the user from `pkexec`: the
/// interface chooses neither. The input only serves to ask for the stop: its end
/// does, as would anything written there.
///
/// The application has its own thread. An interface that reads nothing for a
/// while, or that is gone, does not hold it back.
pub fn run(
    ids: &[String],
    machine: &dyn Machine,
    executor: &dyn Executor,
    input: impl Read + Send + 'static,
    output: &mut dyn Write,
) {
    let (sender, messages) = mpsc::channel();
    let stop = Arc::new(StopRequest::default());
    listen(input, Arc::clone(&stop), sender.clone());
    let mut write = |event: &Event| {
        if let Ok(mut line) = serde_json::to_vec(event) {
            line.push(b'\n');
            // The interface may be gone: what is in progress must still end well.
            let _ = output.write_all(&line).and_then(|()| output.flush());
        }
    };
    thread::scope(|scope| {
        let stop = &*stop;
        scope.spawn(move || {
            let events = EndsWhenDropped(sender);
            let mut send = |event: &Event| {
                let _ = events.0.send(Message::Event(event.clone()));
            };
            if let Err(reasons) = accept(ids, machine, executor, stop, &mut send) {
                let format = FORMAT;
                send(&Event::Refused { format, reasons });
            }
        });
        // The first event and the last one keep their places.
        let (mut applying, mut requested) = (false, false);
        for message in &messages {
            match message {
                Message::Event(event) => {
                    write(&event);
                    match event {
                        Event::Started { .. } => {
                            applying = true;
                            if requested {
                                write(&Event::StopRequested);
                            }
                        }
                        Event::Report(_) => applying = false,
                        _ => {}
                    }
                }
                Message::StopRequested => {
                    requested = true;
                    if applying {
                        write(&Event::StopRequested);
                    }
                }
                Message::Ended => break,
            }
        }
    });
}

/// Waits for the request, in a thread that ends with the process.
fn listen(mut input: impl Read + Send + 'static, stop: Arc<StopRequest>, sender: Sender<Message>) {
    thread::spawn(move || {
        while matches!(input.read(&mut [0]), Err(error) if error.kind() == ErrorKind::Interrupted) {
        }
        stop.receive(|| {
            let _ = sender.send(Message::StopRequested);
        });
    });
}

/// Says that the application has ended, even if it panics.
struct EndsWhenDropped(Sender<Message>);

impl Drop for EndsWhenDropped {
    fn drop(&mut self) {
        let _ = self.0.send(Message::Ended);
    }
}

/// Refuses before the first command, or applies the whole list.
fn accept(
    ids: &[String],
    machine: &dyn Machine,
    executor: &dyn Executor,
    stop: &StopRequest,
    send: &mut dyn FnMut(&Event),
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
    let steps = read_list(ids, &catalogue)?;
    apply(&steps, &user, machine, executor, stop, send);
    Ok(())
}
