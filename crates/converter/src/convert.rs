//! Converts a video: shows what will be made, asks, then follows the work.

use std::io::{self, BufRead, Write};
use std::path::Path;

use pixodrome_converter_engine::{
    Outcome, Request, Tools, Wanted, decide, describe, formats, produce,
};

use crate::progress::Display;
use crate::{Exit, text};

pub fn before_editing(
    video: &Path,
    folder: Option<&Path>,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
    in_terminal: bool,
) -> io::Result<Exit> {
    let prepared = Tools::find().and_then(|tools| {
        let described = describe(video, &tools)?;
        let request = Request {
            wanted: Wanted::BeforeEditing(&formats::DNXHR_HQ),
            folder,
        };
        let decision = decide(&described, request, &tools.codecs()?)?;
        Ok((tools, described, decision))
    });
    let (tools, described, decision) = match prepared {
        Ok(prepared) => prepared,
        Err(refusal) => {
            eprint!("{}", text::refusal(video, &refusal));
            return Ok(Exit::NothingConverted);
        }
    };

    write!(output, "{}", text::decision(video, &decision))?;
    if !agrees(input, output)? {
        writeln!(output, "Nothing was converted.")?;
        return Ok(Exit::NothingConverted);
    }
    let mut exit = Exit::Success;
    for file in &decision.outputs {
        let mut display = Display::new(output, in_terminal);
        let outcome = produce(&described, file, &tools, &mut |p| display.show(&p));
        display.end();
        match outcome {
            Outcome::Done { file, size, only } => {
                let (file, size) = (text::place(&file), text::size(size));
                let _ = writeln!(output, "Done: {file} ({size})");
                if let Some(only) = only {
                    eprint!("{}", text::only(only, described.duration));
                    exit = Exit::Incomplete;
                }
            }
            Outcome::Failed(failure) => {
                eprint!("{}", text::failure(video, &failure));
                exit = Exit::NothingConverted;
            }
        }
    }
    Ok(exit)
}

/// Only a clear yes agrees.
fn agrees(input: &mut dyn BufRead, output: &mut dyn Write) -> io::Result<bool> {
    write!(output, "\nConvert this video? [y/N] ")?;
    output.flush()?;
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    writeln!(output)?;
    Ok(["y", "yes"].contains(&answer.trim().to_lowercase().as_str()))
}
