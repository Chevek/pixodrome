//! The program `pixodrome-cli`: the terminal, Ctrl+C and the exit code. The rest is in
//! `lib.rs`.

use std::fs::File;
use std::io::{self, BufWriter, ErrorKind, IsTerminal, Write};
use std::process::ExitCode;
use std::thread;
use std::time::Duration;

use pixodrome_application::session::{Pkexec, SessionRestarter};
use pixodrome_application::{Stop, UserSession};
use pixodrome_cli::{Exit, Session, Terminal, interrupted_restart, run};
use pixodrome_engine::System;
use rustix::event::{PollFd, PollFlags, poll};
use rustix::io::Errno;
use rustix::termios::{
    LocalModes, OptionalActions, QueueSelector, Termios, tcflush, tcgetattr, tcgetwinsize,
    tcsetattr,
};
use signal_hook::consts::SIGINT;
use signal_hook::iterator::Signals;
use signal_hook::low_level::emulate_default_handler;

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let stop = Stop::default();
    // Those that change the computer.
    let applies = arguments
        .first()
        .is_some_and(|command| ["apply", "uninstall"].contains(&command.as_str()));
    let restarter = SessionRestarter::default();
    if applies && let Err(error) = stop_on_interrupt(stop.clone(), restarter.clone()) {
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
        // Fails if it is not a terminal: the answers then come from a file or a program.
        forget_typed: &|| {
            let _ = tcflush(io::stdin(), QueueSelector::IFlush);
        },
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
/// it, which also asks for the stop.
fn stop_on_interrupt(stop: Stop, restarter: SessionRestarter) -> io::Result<()> {
    let mut signals = Signals::new([SIGINT])?;
    thread::spawn(move || {
        for signal in signals.forever() {
            if let Some(interrupted) = restarter.give_up() {
                let _ = interrupted_restart(&mut io::stderr(), terminal(), &interrupted);
            }
            // Nothing runs while the user is asked: the end of this command says no.
            if stop.is_asking() || !stop.request() {
                let _ = emulate_default_handler(signal);
            }
        }
    });
    Ok(())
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
    let known = |size: u16, usual| if size == 0 { usual } else { size.into() };
    let (columns, rows) = tcgetwinsize(output).map_or((0, 0), |size| (size.ws_col, size.ws_row));
    Some(Terminal {
        columns: known(columns, 80),
        rows: known(rows, 24),
    })
}
