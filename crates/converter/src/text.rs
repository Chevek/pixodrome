//! The sentences of the command, from the facts of the engine.

use std::path::Path;
use std::time::Duration;

use pixodrome_converter_engine::{Batch, Decision, Disk, Failure, Overall, Refusal};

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
    text
}

/// After the decision of each video: what they need together. Empty if nothing is made.
pub fn whole_decision(batch: &Batch) -> String {
    let count = batch.to_convert();
    let mut text = String::new();
    if let [disk] = &batch.disks[..] {
        if count > 1 {
            text += &format!("All the new files: {}\n", size(disk.needed));
        }
        text += &format!("Free space: {}\n", size(disk.free));
    } else {
        for disk in &batch.disks {
            let (needed, free) = (size(disk.needed), size(disk.free));
            let folder = place(&disk.folder);
            text += &format!("New files on the disk of {folder}: {needed}, free space: {free}\n");
        }
    }
    text += match count {
        0 => "",
        1 => "The original video will not change.\n",
        _ => "The original videos will not change.\n",
    };
    for file in &batch.left_over {
        text += &format!(
            "An unfinished file is already there: {}\n\
             It seems to come from a conversion that was cut short, as by a power cut.\n\
             It is never deleted for you: delete it yourself if you do not need it.\n",
            place(file)
        );
    }
    text
}

pub fn question(batch: &Batch) -> String {
    match (batch.to_convert(), batch.videos.len()) {
        (_, 1) => "Convert this video?".into(),
        (count, all) if count == all => format!("Convert these {all} videos?"),
        (count, all) => format!("Convert {count} of these {all} videos?"),
    }
}

/// Before the progress of a video among others.
pub fn title(position: usize, count: usize, video: &Path) -> String {
    format!("Video {position} of {count}: {}\n", name(video))
}

/// `share` goes from 0 to 1.
pub fn progress(share: f64, left: Option<Duration>) -> String {
    let done = format!("{:.0}% done", (share * 100.0).floor());
    match left {
        Some(left) if !left.is_zero() => format!("{done}, about {} left", duration(left)),
        _ => done,
    }
}

/// After the progress of a video among others.
pub fn overall(all: &Overall) -> String {
    let text = progress(all.share, all.left);
    format!(". All videos: {}", text.replacen(" done", "", 1))
}

/// Why a video is not converted. What the user can do is in [`advice`].
pub fn refusal(video: &Path, refusal: &Refusal) -> String {
    let video = name(video);
    match refusal {
        Refusal::ToolMissing(program) => {
            format!("{} is not installed.\n", program.name())
        }
        Refusal::ToolFailed { program, detail } => {
            let (program, detail) = (program.name(), plain(detail));
            format!("{program} does not work: {detail}\n")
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
            "{video} cannot be converted: this ffmpeg cannot read {}.\n",
            codec(read)
        ),
        Refusal::CannotWrite { encoder } => format!(
            "{video} cannot be converted: this ffmpeg cannot write {}.\n",
            codec(encoder)
        ),
        Refusal::FolderMissing(folder) => format!("There is no folder {}\n", place(folder)),
        Refusal::FolderNotWritable(folder) => format!(
            "{video} cannot be converted: you cannot write in {}\n",
            place(folder)
        ),
        Refusal::TooLargeForDisk {
            folder,
            size: needed,
            largest,
        } => format!(
            "{video} cannot be converted: the new file would be about {}, and the disk of {} \
             cannot contain a file over {}.\n",
            size(*needed),
            place(folder),
            size(*largest)
        ),
    }
}

/// What the user can do. The same text can suit several videos. May be empty.
pub fn advice(refusal: &Refusal) -> &'static str {
    match refusal {
        Refusal::ToolMissing(_)
        | Refusal::ToolFailed { .. }
        | Refusal::CannotRead { .. }
        | Refusal::CannotWrite { .. } => INSTALL_FFMPEG,
        Refusal::FolderNotWritable(_) => "Choose another folder with --folder DIR.\n",
        Refusal::TooLargeForDisk { .. } => {
            "This disk has a file system, FAT32, that is limited to small files. Choose a\n\
             folder on another disk with --folder DIR.\n"
        }
        _ => "",
    }
}

/// Why nothing starts.
pub fn disk_full(disk: &Disk, videos: usize) -> String {
    let fewer = match videos {
        1 => "",
        _ => ", or convert fewer videos at a time",
    };
    format!(
        "Not enough free space: about {} are needed, and {} are left in {}\n\
         Free some space, or choose a folder on another disk with --folder DIR{fewer}.\n\
         Nothing was converted.\n",
        size(disk.needed),
        size(disk.free),
        place(&disk.folder)
    )
}

pub fn done(file: &Path, bytes: u64) -> String {
    format!("Done: {} ({})\n", place(file), size(bytes))
}

pub fn stopped(video: &Path) -> String {
    format!("{} was not converted: you stopped.\n", name(video))
}

/// The end of the report of several videos.
pub fn count(converted: usize, all: usize) -> String {
    format!("{converted} of {all} videos converted.\n")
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
    let why = match failure {
        Failure::Converter { detail } => format!("ffmpeg stopped: {}", plain(detail)),
        Failure::ConverterBlocked { after } => {
            format!(
                "ffmpeg did nothing for {}, and was stopped",
                duration(*after)
            )
        }
        Failure::File { detail } => {
            format!("the new file could not be written: {}", plain(detail))
        }
    };
    format!(
        "{} was not converted: {why}\nNothing is left of the new file.\n",
        name(video)
    )
}
