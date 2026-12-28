use std::fs::File;
use std::io::{self, BufWriter, ErrorKind, IsTerminal, Write};
use std::process::ExitCode;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use pixodrome_application::session::{Pkexec, SessionRestarter};
use pixodrome_application::{Stop, UserSession};
use pixodrome_cli::{Exit, Session, Terminal, run};
use pixodrome_engine::System;
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use rustix::termios::{LocalModes, OptionalActions, Termios, tcgetattr, tcgetwinsize, tcsetattr};
use signal_hook::consts::{SIGHUP, SIGINT};
use signal_hook::iterator::Signals;
use signal_hook::low_level::emulate_default_handler;

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let stop = Stop::default();
    let applies = arguments.first().is_some_and(|command| command == "apply");
    let restarter = SessionRestarter::default();
    let must_end = Arc::clone(&restarter.must_end);
    if applies && let Err(error) = stop_on_interrupt(stop.clone(), must_end) {
        eprintln!("pixodrome-cli: cannot listen to Ctrl+C: {error}");
        return ExitCode::FAILURE;
    }
    if applies && io::stdout().is_terminal() {
        stop_on_hangup(stop.clone());
    }
    let echo = applies.then(Echo::save).flatten();
    let mut output = BufWriter::new(io::stdout().lock());
    let session = Session {
        terminal: terminal(),
        errors_in_terminal: io::stderr().is_terminal(),
        input: &mut io::stdin().lock(),
        helper: &Pkexec { stop },
        executor: &UserSession,
        restarter: &restarter,
    };
    let result = run(&arguments, &System, session, &mut output, &mut io::stderr());
    if let Some(echo) = echo {
        echo.restore();
    }
    if applies {
        // An output that nobody reads any more must not change what the exit code
        // says of the application. An error comes before its start.
        let _ = output.flush();
        return ExitCode::from(result.unwrap_or(Exit::NothingApplied) as u8);
    }
    match result.and_then(|exit| output.flush().map(|()| exit)) {
        Ok(exit) => ExitCode::from(exit as u8),
        // The reader closed the pipe, as `head` does.
        Err(error) if error.kind() == ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pixodrome-cli: cannot write the output: {error}");
            ExitCode::FAILURE
        }
    }
}

/// Ctrl+C asks the application in progress to stop, and this command goes on to its
/// report. Without one, it ends the command as usual. The other signals always end
/// it, which also asks for the stop. But none does while `must_end` is true.
fn stop_on_interrupt(stop: Stop, must_end: Arc<AtomicBool>) -> io::Result<()> {
    let mut signals = Signals::new([SIGINT])?;
    // `nohup` has asked to ignore it.
    if !ignores_hangup() {
        signals.add_signal(SIGHUP)?;
    }
    thread::spawn(move || {
        for signal in signals.forever() {
            if must_end.load(Ordering::SeqCst) {
                continue;
            }
            // Nothing runs while the user is asked: the end of this command says no.
            if signal == SIGHUP || stop.is_asking() || !stop.request() {
                let _ = emulate_default_handler(signal);
            }
        }
    });
    Ok(())
}

fn ignores_hangup() -> bool {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let ignored = status.lines().find_map(|line| line.strip_prefix("SigIgn:"));
    let ignored = ignored.and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok());
    // A signal is the bit of its number, from 1.
    ignored.is_some_and(|mask| mask & (1 << (SIGHUP - 1)) != 0)
}

/// A terminal that closes asks for the stop too. Its signal is not enough: under
/// `su`, for example, it never comes, and this command goes on.
fn stop_on_hangup(stop: Stop) {
    thread::spawn(move || {
        let output = io::stdout();
        // Without any event to wait for, only the closing ends it.
        while let Err(Errno::INTR) = poll(&mut [PollFd::new(&output, PollFlags::empty())], None) {}
        // The helper may not be running yet.
        while !stop.request() {
            thread::sleep(Duration::from_millis(100));
        }
    });
}

/// Whether the terminal shows what is typed. `pkexec` turns this off to read the
/// password, and leaves it so when Ctrl+C ends it.
struct Echo {
    terminal: File,
    before: Termios,
}

impl Echo {
    /// `None` without a terminal.
    fn save() -> Option<Self> {
        let terminal = File::open("/dev/tty").ok()?;
        let before = tcgetattr(&terminal).ok()?;
        Some(Self { terminal, before })
    }

    fn restore(&self) {
        let shown = |state: &Termios| state.local_modes.contains(LocalModes::ECHO);
        // Changing it for nothing would suspend a command in the background.
        if shown(&self.before) && tcgetattr(&self.terminal).is_ok_and(|now| !shown(&now)) {
            let _ = tcsetattr(&self.terminal, OptionalActions::Now, &self.before);
        }
    }
}

/// The one behind the standard output, if it is one.
fn terminal() -> Option<Terminal> {
    let output = io::stdout();
    if !output.is_terminal() {
        return None;
    }
    // Some terminals do not know their size, and give 0.
    let columns = tcgetwinsize(output).map_or(0, |size| size.ws_col);
    let columns = if columns == 0 { 80 } else { columns.into() };
    Some(Terminal { columns })
}
