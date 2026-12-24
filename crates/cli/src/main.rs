use std::io::{self, BufWriter, ErrorKind, Write};
use std::process::ExitCode;

use pixodrome_cli::run;
use pixodrome_engine::System;

fn main() -> ExitCode {
    let arguments: Vec<_> = std::env::args_os()
        .skip(1)
        .map(|argument| argument.to_string_lossy().into_owned())
        .collect();
    let mut output = BufWriter::new(io::stdout().lock());
    let result = run(&arguments, &System, &mut output, &mut io::stderr())
        .and_then(|exit| output.flush().map(|()| exit));
    match result {
        Ok(exit) => ExitCode::from(exit as u8),
        // The reader closed the pipe, as `head` does.
        Err(error) if error.kind() == ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("pixodrome-cli: cannot write the plan: {error}");
            ExitCode::FAILURE
        }
    }
}
