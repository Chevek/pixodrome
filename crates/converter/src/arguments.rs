//! What the user asks on the command line.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use pixodrome_converter_engine::Quality;

use crate::text;

pub const USAGE: &str = "\
Usage: pixodrome-converter before-editing [OPTION]... VIDEO...

before-editing makes, from each video, a file that the free version of DaVinci
Resolve reads. It converts only what has to be. It shows the new files and
their size, then asks. It converts the videos one after the other. An original
video is never changed, and no file is ever overwritten. Ctrl+C stops: the finished files stay.

  --lighter      make smaller files, with a little less quality
  --folder DIR   put the new files there, instead of beside each original
  --yes          do not ask
  --json         write for a program, one JSON object per line
  --help         show this text

The exit code is 0 if all that had to be was converted, 3 if only a part was, 1 if nothing
was, and 2 if the command is not written correctly.
";

#[derive(Debug)]
pub enum Command {
    Help,
    BeforeEditing {
        /// At least one.
        videos: Vec<PathBuf>,
        quality: Quality,
        folder: Option<PathBuf>,
        /// Without the question.
        agreed: bool,
        json: bool,
    },
}

/// The error is a sentence for the user.
pub fn read(mut arguments: impl Iterator<Item = OsString>) -> Result<Command, String> {
    let action = arguments.next().ok_or("Say what to do.")?;
    if action == "--help" {
        return Ok(Command::Help);
    }
    if action != "before-editing" {
        return Err(format!("Unknown action: {}", text::name(action.as_ref())));
    }
    let (mut videos, mut folder, mut quality) = (Vec::new(), None, Quality::High);
    let (mut agreed, mut json) = (false, false);
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--help") => return Ok(Command::Help),
            Some("--folder") => {
                let given = arguments.next().ok_or("Say which folder after --folder.")?;
                folder = Some(given.into());
            }
            Some("--lighter") => quality = Quality::Lighter,
            Some("--yes") => agreed = true,
            Some("--json") => json = true,
            // All that follows is a name.
            Some("--") => videos.extend(arguments.by_ref().map(PathBuf::from)),
            // A video can have such a name, as when the shell lists them for "*.mp4".
            Some(option) if option.starts_with('-') && !Path::new(option).exists() => {
                return Err(format!("Unknown option: {}", text::name(option.as_ref())));
            }
            _ => videos.push(argument.into()),
        }
    }
    if videos.is_empty() {
        return Err("Say which video to convert.".into());
    }
    Ok(Command::BeforeEditing {
        videos,
        quality,
        folder,
        agreed,
        json,
    })
}
