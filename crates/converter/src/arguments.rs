//! What the user asks on the command line.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use pixodrome_converter_engine::Quality;

use crate::text;

pub const USAGE: &str = "\
Usage: pixodrome-converter before-editing [--lighter] [--folder DIR] VIDEO

before-editing makes, from a video, a file that the free version of DaVinci
Resolve reads. It converts only what has to be. It shows the new file and its
size, then asks. The original video is never changed.

  --lighter      make a smaller file, with a little less quality
  --folder DIR   put the new file there, instead of beside the original
  --help         show this text
";

#[derive(Debug)]
pub enum Command {
    Help,
    BeforeEditing {
        video: PathBuf,
        quality: Quality,
        folder: Option<PathBuf>,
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
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--help") => return Ok(Command::Help),
            Some("--lighter") => quality = Quality::Lighter,
            Some("--folder") => {
                let given = arguments.next().ok_or("Say which folder after --folder.")?;
                folder = Some(given.into());
            }
            // All that follows is a name.
            Some("--") => videos.extend(arguments.by_ref().map(PathBuf::from)),
            // A video can have such a name, as when the shell lists them for "*.mp4".
            Some(option) if option.starts_with('-') && !Path::new(option).exists() => {
                return Err(format!("Unknown option: {}", text::name(option.as_ref())));
            }
            _ => videos.push(argument.into()),
        }
    }
    let mut videos = videos.into_iter();
    match (videos.next(), videos.next()) {
        (Some(video), None) => Ok(Command::BeforeEditing {
            video,
            quality,
            folder,
        }),
        (None, _) => Err("Say which video to convert.".into()),
        (Some(_), Some(_)) => Err("Only one video at a time for now.".into()),
    }
}
