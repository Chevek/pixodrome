//! The command `pixodrome-converter`: converts videos for DaVinci Resolve, in English. Every
//! rule belongs to the engine, `crates/converter-engine`.

mod after_editing;
mod arguments;
mod choices;
mod convert;
mod json;
mod limits;
mod progress;
mod sentences;
mod signals;
mod text;

use std::io::{ErrorKind, IsTerminal, Write};
use std::process::ExitCode;
use std::{env, io};

use arguments::{Command, USAGE};
use convert::View;
use pixodrome_converter_engine::{Computer, Patience, Request};

/// What the exit code says.
#[derive(Debug, Clone, Copy)]
pub enum Exit {
    /// All that had to be converted was: nothing at all if DaVinci Resolve reads every video.
    Success = 0,
    /// Refused, declined, stopped or failed: there is no new file.
    NothingConverted = 1,
    WrongUsage = 2,
    /// There is a new file, but not all that was asked.
    Incomplete = 3,
}

fn main() -> ExitCode {
    let command = match arguments::read(env::args_os().skip(1)) {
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
        Command::List { all, json } => choices::show(*all, *json, &mut output, &mut io::stderr()),
        Command::Convert {
            videos,
            wanted,
            limits,
            read_twice,
            preference,
            folder,
            agreed,
            json,
        } => {
            let request = Request {
                wanted: wanted.clone(),
                limits,
                read_twice: *read_twice,
                preference: *preference,
                folder: folder.as_deref(),
            };
            let in_terminal = output.is_terminal();
            let mut errors = io::stderr();
            let view: &mut dyn View = if *json {
                &mut json::Json {
                    output: &mut output,
                }
            } else {
                &mut sentences::Sentences {
                    output: &mut output,
                    errors: &mut errors,
                    display: progress::Display::new(in_terminal),
                    started: 0,
                }
            };
            convert::convert(videos, &request, *agreed, &mut input, view)
        }
    }
}

/// A computer that the tests describe, so that they give the same result on any other.
fn computer() -> Option<Computer> {
    let root = env::var_os("PIXODROME_CONVERTER_COMPUTER")?;
    let processors = env::var("PIXODROME_CONVERTER_PROCESSORS").ok()?;
    let free_space = env::var("PIXODROME_CONVERTER_FREE_SPACE").ok()?;
    Some(Computer::simulated(
        root.into(),
        processors.parse().ok()?,
        free_space.parse().ok()?,
    ))
}

/// Only for the tests, which cannot wait for a blocked `ffmpeg` as long as the engine does.
fn patience() -> Option<Patience> {
    let blocked = env::var_os("PIXODROME_CONVERTER_BLOCKED")?;
    Some(Patience::simulated(blocked.into()))
}
