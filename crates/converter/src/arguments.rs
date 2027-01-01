//! What the user asks on the command line.

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};

use pixodrome_converter_engine::formats::BEFORE_EDITING;
use pixodrome_converter_engine::other_formats::OTHER_FORMATS;
use pixodrome_converter_engine::uses::{DEFAULT, USES};
use pixodrome_converter_engine::{Preference, Quality, Request, Use, Wanted};

use crate::{limits, text};

pub const USAGE: &str = "\
Usage: pixodrome-converter before-editing [OPTION]... VIDEO...
       pixodrome-converter after-editing [OPTION]... VIDEO...
       pixodrome-converter list [--all] [--json]

before-editing makes, from each video, a file that the free version of DaVinci
Resolve reads. It converts only what has to be.

after-editing makes, from each finished video, a file for each use that you
ask for, such as YouTube. Uses that need the same share one file.

list shows the formats and the uses, and what each one is for.

The first two show the new files and their size, then ask. They convert the videos one
after the other. An original video is never changed, and no file is ever
overwritten. Ctrl+C stops: the finished files stay.

  --for USE      what to do with the video, after editing. Several uses:
                 separate them with commas. Without it: share-anywhere
                     share-anywhere, youtube, tiktok-instagram, whatsapp,
                     discord, tv, website, copy
  --format FORMAT
                 choose the format yourself: one before editing, even if
                 DaVinci Resolve already reads the video; several after
                 editing, with commas, alone or with --for. See: list
  --limit USE=SIZE
                 the largest file that this use accepts, for whatsapp and
                 discord, such as discord=50MB with a subscription
  --read-twice   for whatsapp and discord, when their limit spoils the image:
                 read the video a first time to find its busiest moments, then
                 give them more room. They look clearly better, the rest about
                 the same, but it can take twice as long
  --with processor | card
                 after editing, who converts the image. Without it: the graphics
                 card if it can, as it is often faster and leaves the processor
                 free, but the processor for whatsapp, discord and copy, as its
                 image is better for the same size
  --lighter      before editing, make smaller files, with a little less quality
  --folder DIR   put the new files there, instead of beside each original
  --yes          do not ask
  --all          also list what this ffmpeg cannot make, and why
  --json         write for a program, one JSON object per line
  --help         show this text

The exit code is 0 if all that had to be was converted, 3 if only a part was, 1 if nothing
was, and 2 if the command is not written correctly.
";

#[derive(Debug)]
pub enum Command {
    Help,
    List {
        /// Also what cannot be made here.
        all: bool,
        json: bool,
    },
    Convert {
        /// At least one.
        videos: Vec<PathBuf>,
        wanted: Wanted,
        /// In bytes, instead of those of the services.
        limits: Vec<(&'static Use, u64)>,
        read_twice: bool,
        preference: Preference,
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
        Some("list") => return read_list(arguments),
        Some("before-editing") => true,
        Some("after-editing") => false,
        _ => return Err(format!("Unknown action: {}", text::name(action.as_ref()))),
    };
    let (mut videos, mut folder, mut lighter, mut format) = (Vec::new(), None, false, None);
    let (mut agreed, mut json, mut uses) = (false, false, Vec::new());
    let (mut limits, mut read_twice) = (Vec::new(), false);
    let mut preference = Preference::Automatic;
    while let Some(argument) = arguments.next() {
        match argument.to_str() {
            Some("--help") => return Ok(Command::Help),
            Some("--folder") => {
                let given = arguments.next().ok_or("Say which folder after --folder.")?;
                folder = Some(given.into());
            }
            Some("--lighter") if before_editing => lighter = true,
            Some("--format") => {
                let given = arguments.next().ok_or("Say which format after --format.")?;
                if !before_editing {
                    uses.extend(read_codes(&given, &OTHER_FORMATS, AFTER, |usage| {
                        usage.code
                    })?);
                    continue;
                }
                let read = read_codes(&given, &BEFORE_EDITING, BEFORE, |format| format.code)?;
                let ([chosen], None) = (&read[..], format) else {
                    return Err("Before editing, choose one format.".into());
                };
                format = Some(*chosen);
            }
            Some("--for") if !before_editing => {
                let given = arguments.next().ok_or("Say which use after --for.")?;
                uses.extend(read_uses(&given)?);
            }
            Some("--limit") if !before_editing => {
                let given = arguments.next().ok_or("Say which limit after --limit.")?;
                limits.extend(limits::read(&given)?);
            }
            Some("--read-twice") if !before_editing => read_twice = true,
            Some("--with") if !before_editing => {
                preference = match arguments.next().as_deref().and_then(OsStr::to_str) {
                    Some("processor") => Preference::Processor,
                    Some("card") => Preference::Card,
                    _ => return Err("Say processor or card after --with.".into()),
                };
            }
            Some("--with") => return Err("--with is only for after-editing.".into()),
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
    if lighter && format.is_some() {
        return Err("Choose --format or --lighter, not both.".into());
    }
    if uses.is_empty() {
        uses.push(DEFAULT);
    }
    limits::check(&limits, &uses)?;
    let request = Request {
        wanted: match (before_editing, format) {
            (true, Some(format)) => Wanted::BeforeEditingIn(format),
            (true, None) if lighter => Wanted::BeforeEditing(Quality::Lighter),
            (true, None) => Wanted::BeforeEditing(Quality::High),
            (false, _) => Wanted::AfterEditing(uses),
        },
        limits: &limits,
        read_twice,
        preference,
        folder: folder.as_deref(),
    };
    request.check().map_err(text::wrong_request)?;
    Ok(Command::Convert {
        videos,
        wanted: request.wanted,
        limits,
        read_twice,
        preference,
        folder,
        agreed,
        json,
    })
}

const BEFORE: &str = "format before editing";
const AFTER: &str = "format after editing";

fn read_list(arguments: impl Iterator<Item = OsString>) -> Result<Command, String> {
    let (mut all, mut json) = (false, false);
    for argument in arguments {
        match argument.to_str() {
            Some("--help") => return Ok(Command::Help),
            Some("--all") => all = true,
            Some("--json") => json = true,
            _ => {
                let name = text::name(argument.as_ref());
                return Err(format!("list does not take this: {name}"));
            }
        }
    }
    Ok(Command::List { all, json })
}

fn read_uses(given: &OsStr) -> Result<Vec<&'static Use>, String> {
    read_codes(given, &USES, "use", |usage| usage.code)
}

pub fn read_use(code: &str) -> Result<&'static Use, String> {
    read_uses(code.as_ref()).map(|uses| uses[0])
}

/// Separated by commas, each one among these. `what` names them in the message.
fn read_codes<T>(
    given: &OsStr,
    known: &[&'static T],
    what: &str,
    code_of: impl Fn(&T) -> &'static str,
) -> Result<Vec<&'static T>, String> {
    let given = given.to_string_lossy();
    let read = |code: &str| {
        let code = code.trim();
        let found = known.iter().copied().find(|one| code_of(one) == code);
        found.ok_or_else(|| {
            let codes: Vec<_> = known.iter().map(|one| code_of(one)).collect();
            let (unknown, codes) = (text::name(code.as_ref()), codes.join(", "));
            let kind = what.split(' ').next().unwrap_or_default();
            format!("Unknown {what}: {unknown}. The {kind}s are: {codes}.")
        })
    };
    given.split(',').map(read).collect()
}
