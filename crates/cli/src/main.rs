use std::io::{self, BufWriter, ErrorKind, IsTerminal, Write};
use std::process::ExitCode;

use pixodrome_application::UserSession;
use pixodrome_application::session::{Pkexec, Systemd};
use pixodrome_cli::{Exit, Session, Terminal, run};
use pixodrome_engine::System;
use rustix::termios::tcgetwinsize;

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let mut output = BufWriter::new(io::stdout().lock());
    let session = Session {
        terminal: terminal(),
        input: &mut io::stdin().lock(),
        helper: &Pkexec,
        executor: &UserSession,
        restarter: &Systemd,
    };
    let result = run(&arguments, &System, session, &mut output, &mut io::stderr());
    if arguments.first().is_some_and(|command| command == "apply") {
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
