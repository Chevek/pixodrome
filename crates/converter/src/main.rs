//! The command `pixodrome-converter`: converts videos for DaVinci Resolve, in English. Every
//! rule belongs to the engine, `crates/converter-engine`.

mod arguments;
mod convert;
mod progress;
mod text;

use std::io::{self, ErrorKind, IsTerminal, Write};
use std::process::ExitCode;

use arguments::{Command, USAGE};

/// What the exit code says.
#[derive(Debug, Clone, Copy)]
pub enum Exit {
    /// There is a new file, or DaVinci Resolve already reads the video.
    Success = 0,
    /// Refused, declined or failed: there is no new file.
    NothingConverted = 1,
    WrongUsage = 2,
    /// There is a new file, but not all that was asked.
    Incomplete = 3,
}

fn main() -> ExitCode {
    let command = match arguments::read(std::env::args_os().skip(1)) {
        Ok(command) => command,
        Err(error) => {
            eprint!("{error}\n\n{USAGE}");
            return ExitCode::from(Exit::WrongUsage as u8);
        }
    };
    match run(&command) {
        Ok(exit) => ExitCode::from(exit as u8),
        // The reader closed the pipe, as `head` does. Nothing was converted yet.
        Err(error) if error.kind() == ErrorKind::BrokenPipe => {
            ExitCode::from(Exit::NothingConverted as u8)
        }
        Err(error) => {
            eprintln!("pixodrome-converter: {error}");
            ExitCode::from(Exit::NothingConverted as u8)
        }
    }
}

fn run(command: &Command) -> io::Result<Exit> {
    let (mut input, mut output) = (io::stdin().lock(), io::stdout().lock());
    match command {
        Command::Help => {
            output.write_all(USAGE.as_bytes())?;
            Ok(Exit::Success)
        }
        Command::BeforeEditing {
            video,
            quality,
            folder,
        } => {
            let in_terminal = output.is_terminal();
            let folder = folder.as_deref();
            convert::before_editing(
                video,
                *quality,
                folder,
                &mut input,
                &mut output,
                in_terminal,
            )
        }
    }
}
