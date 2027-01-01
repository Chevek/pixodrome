//! What the user asks on the command line.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use pixodrome_converter_engine::uses::{DEFAULT, USES};
use pixodrome_converter_engine::{Quality, Use, Wanted};

use crate::{limits, text};

pub const USAGE: &str = "\
Usage: pixodrome-converter before-editing [OPTION]... VIDEO...
       pixodrome-converter after-editing [OPTION]... VIDEO...

before-editing makes, from each video, a file that the free version of DaVinci
Resolve reads. It converts only what has to be.

after-editing makes, from each finished video, a file for each use that you
ask for, such as YouTube. Uses that need the same share one file.

Both show the new files and their size, then ask. They convert the videos one
after the other. An original video is never changed, and no file is ever
overwritten. Ctrl+C stops: the finished files stay.

  --for USE      what to do with the video, after editing. Several uses:
                 separate them with commas. Without it: share-anywhere
                     share-anywhere, youtube, tiktok-instagram, whatsapp,
                     discord, tv, website, copy
  --limit USE=SIZE
                 the largest file that this use accepts, for whatsapp and
                 discord, such as discord=50MB with a subscription
  --read-twice   for whatsapp and discord, when their limit spoils the image:
                 read the video a first time to find its busiest moments, then
                 give them more room. They look clearly better, the rest about
                 the same, but it takes almost twice as long
  --lighter      before editing, make smaller files, with a little less quality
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
    Convert {
        /// At least one.
        videos: Vec<PathBuf>,
        wanted: Wanted,
        /// In bytes, instead of those of the services.
        limits: Vec<(&'static Use, u64)>,
        read_twice: bool,
        folder: Option<PathBuf>,
        /// Without the question.
        agreed: bool,
        json: bool,
    },
}

/// The error is a sentence for the user.
pub fn read(mut arguments: impl Iterator<Item = OsString>) -> Result<Command, String> {
    let action = arguments.next().ok_or("Say what to do.")?;
    let before_editing = match action.to_str() {
        Some("--help") => return Ok(Command::Help),
        Some("before-editing") => true,
        Some("after-editing") => false,
        _ => return Err(format!("Unknown action: {}", text::name(action.as_ref()))),
    };
    let (mut videos, mut folder, mut quality) = (Vec::new(), None, Quality::High);
    let (mut agreed, mut json, mut uses) = (false, false, Vec::new());
    let (mut limits, mut read_twice) = (Vec::new(), false);
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--help") => return Ok(Command::Help),
            Some("--folder") => {
                let given = arguments.next().ok_or("Say which folder after --folder.")?;
                folder = Some(given.into());
            }
            Some("--lighter") if before_editing => quality = Quality::Lighter,
            Some("--for") if !before_editing => {
                let given = arguments.next().ok_or("Say which use after --for.")?;
                uses.extend(read_uses(&given)?);
            }
            Some("--limit") if !before_editing => {
                let given = arguments.next().ok_or("Say which limit after --limit.")?;
                limits.extend(limits::read(&given)?);
            }
            Some("--read-twice") if !before_editing => read_twice = true,
            Some("--read-twice") => return Err("--read-twice is only for after-editing.".into()),
            Some("--limit") => return Err("--limit is only for after-editing.".into()),
            Some("--lighter") => return Err("--lighter is only for before-editing.".into()),
            Some("--for") => return Err("--for is only for after-editing.".into()),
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
    if uses.is_empty() {
        uses.push(DEFAULT);
    }
    limits::check(&limits, &uses)?;
    Ok(Command::Convert {
        videos,
        wanted: match before_editing {
            true => Wanted::BeforeEditing(quality),
            false => Wanted::AfterEditing(uses),
        },
        limits,
        read_twice,
        folder,
        agreed,
        json,
    })
}

/// Separated by commas.
fn read_uses(given: &OsStr) -> Result<Vec<&'static Use>, String> {
    let given = given.to_string_lossy();
    given.split(',').map(read_use).collect()
}

pub fn read_use(code: &str) -> Result<&'static Use, String> {
    let code = code.trim();
    let found = USES.into_iter().find(|usage| usage.code == code);
    found.ok_or_else(|| {
        let codes: Vec<_> = USES.iter().map(|usage| usage.code).collect();
        let (unknown, codes) = (text::name(code.as_ref()), codes.join(", "));
        format!("Unknown use: {unknown}. The uses are: {codes}.")
    })
}
