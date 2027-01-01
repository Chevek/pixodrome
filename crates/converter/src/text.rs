//! The sentences of the command, from the facts of the engine.

use std::path::Path;
use std::time::Duration;

use pixodrome_converter_engine::{Decision, Failure, Refusal};

const INSTALL_FFMPEG: &str = "\
Install the ffmpeg of RPM Fusion, a source of software for Fedora: the one of
Fedora leaves out some codecs. Pixodrome does it with \"Audio and Video Codecs\".
Without Pixodrome, run these two commands:

    sudo dnf install \"https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm\"
    sudo dnf install ffmpeg --allowerasing
";

/// A text from outside as the terminal can show it: it can contain codes that would act on
/// the terminal, even in the name of a file.
fn plain(text: &str) -> String {
    text.replace(char::is_control, "\u{fffd}")
}

/// As the user gave it.
pub fn name(path: &Path) -> String {
    plain(&path.to_string_lossy())
}

/// The whole path, to find the file again.
pub fn place(path: &Path) -> String {
    name(&std::path::absolute(path).unwrap_or_else(|_| path.to_owned()))
}

/// In the units of the makers of disks and of most web sites: 1 GB is 10⁹ bytes.
pub fn size(bytes: u64) -> String {
    let (mut value, mut unit) = (bytes as f64 / 1e3, "kB");
    for next in ["MB", "GB", "TB"] {
        if value >= 999.5 {
            (value, unit) = (value / 1e3, next);
        }
    }
    let decimals = usize::from(value < 9.95);
    format!("{value:.decimals$} {unit}")
}

fn duration(duration: Duration) -> String {
    let seconds = duration.as_secs_f64().ceil() as u64;
    match (seconds, seconds.div_ceil(60)) {
        (..60, _) => format!("{seconds} s"),
        (_, minutes @ ..60) => format!("{minutes} min"),
        (_, minutes) => format!("{} h {} min", minutes / 60, minutes % 60),
    }
}

/// A time in a video, as players show it.
fn clock(time: Duration) -> String {
    let seconds = time.as_secs();
    let (hours, minutes, seconds) = (seconds / 3600, seconds / 60 % 60, seconds % 60);
    match hours {
        0 => format!("{minutes}:{seconds:02}"),
        _ => format!("{hours}:{minutes:02}:{seconds:02}"),
    }
}

/// The names that people know, for those of `ffmpeg`.
fn codec(name: &str) -> String {
    match name {
        "aac" => "AAC",
        "dnxhd" => "DNxHR",
        "h264" => "H.264",
        "hevc" => "H.265",
        "pcm_s16le" => "PCM",
        "vvc" => "H.266",
        other => return plain(other),
    }
    .into()
}

/// What will be made, before the question.
pub fn decision(video: &Path, decision: &Decision) -> String {
    let mut text = format!("Video: {}\n", name(video));
    for output in &decision.outputs {
        text += &format!("New file: {}\n", place(&output.file));
        text += &format!("Estimated size: {}\n", size(output.size));
    }
    text += &format!("Free space: {}\n", size(decision.free));
    text + "The original video will not change.\n"
}

/// `share` goes from 0 to 1.
pub fn progress(share: f64, left: Option<Duration>) -> String {
    let done = format!("{:.0}% done", (share * 100.0).floor());
    match left {
        Some(left) if !left.is_zero() => format!("{done}, about {} left", duration(left)),
        _ => done,
    }
}

/// Why nothing starts, and what the user can do.
pub fn refusal(video: &Path, refusal: &Refusal) -> String {
    let video = name(video);
    match refusal {
        Refusal::ToolMissing(program) => {
            format!("{} is not installed.\n{INSTALL_FFMPEG}", program.name())
        }
        Refusal::ToolFailed { program, detail } => {
            let (program, detail) = (program.name(), plain(detail));
            format!("{program} does not work: {detail}\n{INSTALL_FFMPEG}")
        }
        Refusal::FileMissing => format!("There is no file {video}\n"),
        Refusal::NotAFile => format!("{video} is not a file.\n"),
        Refusal::FileUnreadable { detail } => {
            format!("{video} cannot be read: {}\n", plain(detail))
        }
        Refusal::NotAVideo { detail: None } => format!("{video} is not a video.\n"),
        Refusal::NotAVideo {
            detail: Some(detail),
        } => format!(
            "{video} is not a video, or it is damaged: {}\n",
            plain(detail)
        ),
        Refusal::CannotRead { codec: read } => format!(
            "{video} cannot be converted: this ffmpeg cannot read {}.\n{INSTALL_FFMPEG}",
            codec(read)
        ),
        Refusal::CannotWrite { encoder } => format!(
            "{video} cannot be converted: this ffmpeg cannot write {}.\n{INSTALL_FFMPEG}",
            codec(encoder)
        ),
        Refusal::FolderMissing(folder) => format!("There is no folder {}\n", place(folder)),
        Refusal::FolderNotWritable(folder) => format!(
            "You cannot write in {}\nChoose another folder with --folder DIR.\n",
            place(folder)
        ),
        Refusal::NotEnoughSpace {
            folder,
            needed,
            free,
        } => format!(
            "Not enough free space: about {} are needed, and {} are left in {}\n\
             Free some space, or choose a folder on another disk with --folder DIR.\n",
            size(*needed),
            size(*free),
            place(folder)
        ),
    }
}

/// The new file does not contain the whole video.
pub fn only(converted: Duration, whole: Duration) -> String {
    format!(
        "Warning: the new file contains only the first {} of {}.\n\
         The original may be damaged, or not completely downloaded.\n",
        clock(converted),
        clock(whole)
    )
}

pub fn failure(video: &Path, failure: &Failure) -> String {
    let (what, detail) = match failure {
        Failure::Converter { detail } => ("ffmpeg stopped", detail),
        Failure::File { detail } => ("the new file could not be written", detail),
    };
    format!(
        "{} was not converted: {what}: {}\nNothing is left of the new file.\n",
        name(video),
        plain(detail)
    )
}
