//! The programs that do the work, `ffmpeg` and `ffprobe`: where they are, and which codecs
//! this `ffmpeg` has.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;
use std::{env, fs};

use rustix::fs::{Access, access};

use crate::protection::Protection;
use crate::{Computer, Refusal};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Program {
    Ffmpeg,
    Ffprobe,
}

impl Program {
    pub fn name(self) -> &'static str {
        match self {
            Self::Ffmpeg => "ffmpeg",
            Self::Ffprobe => "ffprobe",
        }
    }
}

#[derive(Debug, Clone)]
pub struct Tools {
    ffmpeg: PathBuf,
    ffprobe: PathBuf,
    pub patience: Patience,
    /// Its memory and its processors decide how fast a conversion goes.
    pub computer: Computer,
    pub(crate) protection: Protection,
}

/// How long an `ffmpeg` can do nothing before it is taken for blocked. Long: a slow computer can
/// take minutes for the first images of some formats.
#[derive(Debug, Clone)]
pub struct Patience {
    pub(crate) most: Duration,
    /// The file that names the only one that can be blocked.
    only: Option<PathBuf>,
}

impl Patience {
    /// Half a second, for the tests, but only for the `ffmpeg` that writes its number in this file:
    /// the others can be as slow as the computer is.
    pub fn simulated(blocked: PathBuf) -> Self {
        Self {
            most: Duration::from_millis(500),
            only: Some(blocked),
        }
    }

    pub(crate) fn at_most(&self, most: Duration) -> Self {
        Self {
            most: self.most.min(most),
            only: self.only.clone(),
        }
    }

    pub(crate) fn concerns(&self, ffmpeg: &Child) -> bool {
        let named = |file: &PathBuf| {
            let number = fs::read_to_string(file).unwrap_or_default();
            number.trim() == ffmpeg.id().to_string()
        };
        self.only.as_ref().is_none_or(named)
    }
}

impl Tools {
    /// Those of the `PATH`.
    pub fn find() -> Result<Self, Refusal> {
        let find = |program: Program| in_path(program.name()).ok_or(Refusal::ToolMissing(program));
        Ok(Self {
            ffmpeg: find(Program::Ffmpeg)?,
            ffprobe: find(Program::Ffprobe)?,
            patience: Patience {
                most: Duration::from_secs(5 * 60),
                only: None,
            },
            computer: Computer::this(),
            protection: Protection::find(),
        })
    }

    /// Which codecs this `ffmpeg` has: the one of Fedora leaves out some of them.
    pub fn codecs(&self) -> Result<Codecs, Refusal> {
        let failed = |detail: String| Refusal::ToolFailed {
            program: Program::Ffmpeg,
            detail,
        };
        let answer = self
            .command(Program::Ffmpeg)
            .args(["-v", "error", "-codecs"])
            .output()
            .map_err(|error| failed(error.to_string()))?;
        if !answer.status.success() {
            return Err(failed(detail(&answer.stderr, &answer.status)));
        }
        Ok(Codecs::read(&String::from_utf8_lossy(&answer.stdout)))
    }

    /// Without the keyboard, which `ffmpeg` would read instead of the interface.
    pub(crate) fn command(&self, program: Program) -> Command {
        let mut command = self.protection.of_command(match program {
            Program::Ffmpeg => &self.ffmpeg,
            Program::Ffprobe => &self.ffprobe,
        });
        command.stdin(Stdio::null());
        command
    }
}

pub(crate) fn in_path(program: &str) -> Option<PathBuf> {
    let path = env::var_os("PATH").unwrap_or_default();
    env::split_paths(&path)
        .map(|folder| folder.join(program))
        .find(|file| file.is_file() && access(file, Access::EXEC_OK).is_ok())
}

/// How to name a file to these programs: without this, they take `-a.mp4` for an option and
/// `a:b.mp4` for an address.
pub(crate) fn file_argument(path: &Path) -> OsString {
    let mut argument = OsString::from("file:");
    argument.push(path);
    argument
}

/// Why a program failed, in its own words: its last line, or how it ended if it said nothing.
pub(crate) fn detail(errors: &[u8], status: &impl ToString) -> String {
    String::from_utf8_lossy(errors)
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())
        .map_or_else(|| status.to_string(), str::to_owned)
}

/// What `ffmpeg -codecs` names, but that even the one of RPM Fusion does not read (9.0.3). Only
/// what a video can contain.
const READ_BY_NO_FFMPEG: [&str; 9] = [
    "ac4",
    "apple_apac",
    "avs2",
    "avs3",
    "dnxuc",
    "jpegxs",
    "lcevc",
    "mpegh_3d_audio",
    // What `ffprobe` has no name for.
    "unknown",
];

/// What an `ffmpeg` can read and write.
#[derive(Debug, Clone, Default)]
pub struct Codecs {
    /// The names of codecs that `ffprobe` gives, such as `hevc`.
    read: BTreeSet<String>,
    /// The names of encoders, such as `libx265`: a codec can have several.
    encoders: BTreeSet<String>,
}

impl Codecs {
    /// From `ffmpeg -codecs`. After a line of dashes, one line for each codec, such as
    /// ` DEV.LS hevc   H.265 (decoders: hevc hevc_qsv) (encoders: libx265 hevc_vaapi)`. An
    /// encoder that has the name of its codec is not listed.
    fn read(answer: &str) -> Self {
        let mut codecs = Self::default();
        let lines = answer.lines().skip_while(|line| !line.contains("----"));
        for line in lines.skip(1) {
            let mut words = line.split_whitespace();
            let (Some(abilities), Some(name)) = (words.next(), words.next()) else {
                continue;
            };
            if abilities.starts_with('D') {
                codecs.read.insert(name.to_owned());
            }
            if abilities.chars().nth(1) == Some('E') {
                let listed = line.split_once("(encoders: ").map(|(_, names)| names);
                let names = listed.and_then(|names| names.split(')').next());
                let names = names.unwrap_or(name).split_whitespace();
                codecs.encoders.extend(names.map(str::to_owned));
            }
        }
        codecs
    }

    pub fn can_read(&self, codec: &str) -> bool {
        self.read.contains(codec)
    }

    pub fn can_write(&self, encoder: &str) -> bool {
        self.encoders.contains(encoder)
    }

    /// Whether this `ffmpeg` can convert one to the other.
    pub fn check(&self, codec: &str, encoder: &'static str) -> Result<(), Refusal> {
        if !self.can_read(codec) {
            return Err(self.cannot_read(codec));
        }
        if !self.can_write(encoder) {
            return Err(self.cannot_write(encoder));
        }
        Ok(())
    }

    pub fn cannot_read(&self, codec: &str) -> Refusal {
        Refusal::CannotRead {
            codec: codec.to_owned(),
            rpm_fusion_can: self.are_reduced() && !READ_BY_NO_FFMPEG.contains(&codec),
        }
    }

    pub fn cannot_write(&self, encoder: &'static str) -> Refusal {
        Refusal::CannotWrite {
            encoder,
            rpm_fusion_can: self.are_reduced(),
        }
    }

    /// As those of Fedora, which the ones of RPM Fusion complete.
    fn are_reduced(&self) -> bool {
        !self.can_read("hevc") || !self.can_write("libx264")
    }
}
