//! The sentences of the command, from the facts of the engine.

use std::path::Path;
use std::time::Duration;

use pixodrome_converter_engine::{
    Decision, Failure, Format, ImageReason, Output, Quality, Refusal, Sound, Video,
};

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
        "ac3" => "AC-3",
        "alac" => "ALAC",
        "apple_apac" => "APAC",
        "apv" => "APV",
        "av1" => "AV1",
        "cfhd" => "CineForm",
        "dnxhd" => "DNxHR",
        "dts" => "DTS",
        "eac3" => "E-AC-3",
        "ffv1" => "FFV1",
        "flac" => "FLAC",
        "h264" => "H.264",
        "hevc" => "H.265",
        "mjpeg" => "Motion JPEG",
        "mp2" => "MP2",
        "mp3" => "MP3",
        "mpeg2video" => "MPEG-2",
        "mpeg4" => "MPEG-4",
        "opus" => "Opus",
        "png" => "PNG",
        "prores" => "ProRes",
        "vorbis" => "Vorbis",
        "vp8" => "VP8",
        "vp9" => "VP9",
        "vvc" => "H.266",
        other if other.starts_with("pcm_") => "PCM",
        other => return plain(other),
    }
    .into()
}

fn format_name(format: &Format) -> &'static str {
    match format.code {
        "dnxhr-hq" => "DNxHR HQ",
        "dnxhr-hqx" => "DNxHR HQX",
        "dnxhr-sq" => "DNxHR SQ",
        other => other,
    }
}

/// Instead of the question.
pub fn already_read(video: &Video, decision: &Decision) -> String {
    let name = name(&video.path);
    let text = format!("DaVinci Resolve already reads {name}: there is nothing to convert.\n");
    text + &left_out(video, decision)
}

/// What will be made, before the question.
pub fn decision(video: &Video, quality: Quality, decision: &Decision) -> String {
    let mut text = format!("Video: {}\n", name(&video.path));
    for output in &decision.outputs {
        text += &format!("New file: {}\n", place(&output.file));
        text += &contents(video, output);
        text += &left_out(video, decision);
        text += &sizes(video, quality, output);
    }
    text += &format!("Free space: {}\n", size(decision.free));
    text + "The original video will not change.\n"
}

/// What becomes of the image and of each sound, and why.
fn contents(video: &Video, output: &Output) -> String {
    let codec_of_image = codec(&video.image.codec);
    let mut text = match output.image {
        None => format!("Image: {codec_of_image}, copied as it is\n"),
        Some((format, reason)) => {
            let why = match reason {
                ImageReason::Codec | ImageReason::OldFile => "which DaVinci Resolve reads",
                ImageReason::Irregular => "because its images are irregular",
                ImageReason::Turned => "to be upright",
            };
            let format = format_name(format);
            format!("Image: {codec_of_image} converted to {format}, {why}\n")
        }
    };
    if video.image.irregular {
        text += "Irregular images become regular, to stay in step with the sound.\n";
    }
    for kept in &output.sounds {
        let label = sound_label(video, &kept.sound);
        let codec_of_sound = codec(&kept.sound.codec);
        text += &match kept.encoder {
            None => format!("{label}: {codec_of_sound}, copied as it is\n"),
            Some(encoder) => {
                let another = if codec(encoder) == codec_of_sound {
                    "another "
                } else {
                    ""
                };
                format!(
                    "{label}: {codec_of_sound} converted to {another}{}\n",
                    codec(encoder)
                )
            }
        };
    }
    if output.sounds.iter().any(|kept| kept.encoder.is_some()) {
        text += "Without this, DaVinci Resolve could be silent, and would show no error.\n";
    } else if output.image.is_none() {
        text += "Nothing is converted: DaVinci Resolve reads this in another kind of file.\n";
    }
    text
}

/// With its number if there are several.
fn sound_label(video: &Video, sound: &Sound) -> String {
    match video.sounds.iter().position(|other| other == sound) {
        Some(place) if video.sounds.len() > 1 => format!("Sound {}", place + 1),
        _ => "Sound".into(),
    }
}

fn left_out(video: &Video, decision: &Decision) -> String {
    let sounds = decision.left_out.iter().map(|sound| {
        let (label, codec) = (sound_label(video, sound), codec(&sound.codec));
        format!("{label}: left out, as this ffmpeg cannot read {codec}\n")
    });
    let mut text: String = sounds.collect();
    if video.subtitles && !decision.outputs.is_empty() {
        text += "Subtitles: left out\n";
    }
    text
}

/// The size of each choice.
fn sizes(video: &Video, quality: Quality, output: &Output) -> String {
    let mut text = format!("Estimated size: {}", size(output.size));
    if let Some(other) = output.other_size {
        let option = match quality {
            Quality::High => "with --lighter",
            Quality::Lighter => "without --lighter",
        };
        text += &format!(" ({} {option})", size(other));
    }
    text += "\n";
    if quality == Quality::Lighter && output.other_size.is_none() {
        let why = match output.image {
            None => "the image is copied".to_owned(),
            Some((format, _)) => {
                let (bits, format) = (video.image.bits, format_name(format));
                format!("the colors of a {bits}-bit video need {format}")
            }
        };
        text += &format!("--lighter changes nothing here: {why}.\n");
    }
    text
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
