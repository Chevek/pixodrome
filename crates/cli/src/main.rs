use std::io::{self, BufWriter, ErrorKind, IsTerminal, Write};
use std::process::ExitCode;

use pixodrome_cli::{Terminal, run};
use pixodrome_engine::System;
use rustix::termios::tcgetwinsize;

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let mut output = BufWriter::new(io::stdout().lock());
    let result = run(
        &arguments,
        &System,
        terminal(),
        &mut output,
        &mut io::stderr(),
    )
    .and_then(|exit| output.flush().map(|()| exit));
    match result {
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
