//! The sentences of the command, from the facts of the engine.

use std::path::Path;
use std::time::Duration;

use crate::after_editing;

use pixodrome_converter_engine::{
    Batch, Card, Disk, Failure, ImageReason, Maker, Output, Overall, Plan, Quality, Reading,
    Refusal, Sound, Use, Video, Wanted, WrongRequest,
};

const INSTALL_FFMPEG: &str = "\
Install the ffmpeg of RPM Fusion, a source of software for Fedora: the one of
Fedora leaves out some codecs. Pixodrome does it with \"Audio and Video Codecs\".
Without Pixodrome, run these two commands:

    sudo dnf install \"https://mirrors.rpmfusion.org/free/fedora/rpmfusion-free-release-$(rpm -E %fedora).noarch.rpm\"
    sudo dnf install ffmpeg --allowerasing
";

pub const BECOMES_REGULAR: &str =
    "Irregular images become regular, to stay in step with the sound.\n";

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

/// A duration that must not be exceeded: never rounded up.
pub fn at_most(duration: Duration) -> String {
    match duration.as_secs() {
        seconds @ ..120 => format!("{seconds} s"),
        seconds @ ..7200 => format!("{} min", seconds / 60),
        seconds => format!("{} h", seconds / 3600),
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
pub fn codec(name: &str) -> String {
    match name {
        "aac" => "AAC",
        "ac3" => "AC-3",
        "alac" => "ALAC",
        "apple_apac" => "APAC",
        "apv" | "liboapv" => "APV",
        "av1" | "libsvtav1" | "av1_vaapi" | "av1_nvenc" => "AV1",
        "cfhd" => "CineForm",
        "dnxhd" => "DNxHR",
        "dts" => "DTS",
        "eac3" => "E-AC-3",
        "ffv1" => "FFV1",
        "flac" => "FLAC",
        "h264" | "libx264" | "h264_vaapi" | "h264_nvenc" => "H.264",
        "hevc" | "libx265" | "hevc_vaapi" | "hevc_nvenc" => "H.265",
        "mjpeg" => "Motion JPEG",
        "mp2" => "MP2",
        "mp3" | "libmp3lame" => "MP3",
        "mpeg2video" => "MPEG-2",
        "mpeg4" => "MPEG-4",
        "opus" | "libopus" => "Opus",
        "png" => "PNG",
        "prores" | "prores_ks" => "ProRes",
        "libxvid" => "Xvid",
        "vorbis" => "Vorbis",
        "vp8" => "VP8",
        "vp9" | "libvpx-vp9" => "VP9",
        "vvc" | "libvvenc" => "H.266",
        other if other.starts_with("pcm_") => "PCM",
        other => return plain(other),
    }
    .into()
}

/// Such as "YouTube, WhatsApp and Discord".
pub fn names(uses: &[&Use]) -> String {
    let names: Vec<_> = uses.iter().map(|usage| usage.name).collect();
    match &names[..] {
        [] => String::new(),
        [name] => (*name).into(),
        [names @ .., last] => format!("{} and {last}", names.join(", ")),
    }
}

/// Who converts the image: this card, or the processor.
pub fn worker(card: Option<&Card>) -> &'static str {
    match card.map(|card| card.maker) {
        None => "the processor",
        Some(Maker::Amd) => "the AMD graphics card",
        Some(Maker::Intel) => "the Intel graphics card",
        Some(Maker::Nvidia) => "the NVIDIA graphics card",
    }
}

/// After what is done to a video. Empty before editing.
fn for_uses(uses: &[&Use]) -> String {
    match uses {
        [] => String::new(),
        _ => format!(" for {}", names(uses)),
    }
}

pub fn already_read(video: &Path) -> String {
    let name = name(video);
    format!("DaVinci Resolve already reads {name}: there is nothing to convert.\n")
}

/// What will be made, before the question.
pub fn decision(plan: &Plan, wanted: &Wanted) -> String {
    let Plan { video, decision } = plan;
    let quality = match wanted {
        Wanted::BeforeEditing(quality) => Some(*quality),
        Wanted::BeforeEditingIn(_) => None,
        Wanted::AfterEditing(_) => return after_editing::decision(plan),
    };
    if decision.outputs.is_empty() {
        let silent = decision.left_out.iter().map(|sound| {
            let (label, codec) = (sound_label(video, sound), codec(&sound.codec));
            format!(
                "{label}: silent in DaVinci Resolve, and this ffmpeg cannot read {codec} either\n"
            )
        });
        return already_read(&video.path) + &silent.collect::<String>();
    }
    let mut text = format!("Video: {}\n", name(&video.path));
    for output in &decision.outputs {
        text += &format!("New file: {}\n", place(&output.file));
        text += &contents(video, output);
        text += &left_out(plan);
        text += &sizes(video, quality, output);
    }
    text
}

/// After the decision of each video: what they need together. Empty if nothing is made.
pub fn whole_decision(batch: &Batch) -> String {
    let count = batch.to_convert();
    let mut text = String::new();
    if batch.asks_two_readings_for_nothing() {
        text += "--read-twice changes nothing here: no new file loses quality to a limit.\n";
    }
    if let [disk] = &batch.disks[..] {
        if batch.files() > 1 {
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
    if let Some(short) = &batch.short_of_memory {
        text += &format!(
            "Warning: the memory is short: about {} are needed, and {} are free, besides what\n\
             the other open software needs. Close some of it first, such as a web browser.\n\
             Otherwise, the conversion can be very slow, or fail.\n",
            size(short.needed),
            size(short.free)
        );
    }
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
    if has_several_files_for_a_video(batch) {
        return format!("Make these {} files?", batch.files());
    }
    match (batch.to_convert(), batch.videos.len()) {
        (_, 1) => "Convert this video?".into(),
        (count, all) if count == all => format!("Convert these {all} videos?"),
        (count, all) => format!("Convert {count} of these {all} videos?"),
    }
}

fn has_several_files_for_a_video(batch: &Batch) -> bool {
    batch.files() > batch.to_convert()
}

/// Before the progress of a file among others.
pub fn title(position: usize, batch: &Batch, video: &Path, output: &Output) -> String {
    let what = match has_several_files_for_a_video(batch) {
        true => "File",
        false => "Video",
    };
    let (count, video, uses) = (batch.files(), name(video), names(&output.uses));
    match uses.as_str() {
        "" => format!("{what} {position} of {count}: {video}\n"),
        uses => format!("{what} {position} of {count}: {video}, for {uses}\n"),
    }
}

/// What becomes of the image and of each sound, and why.
fn contents(video: &Video, output: &Output) -> String {
    let codec_of_image = codec(&video.image.codec);
    let mut text = match &output.image {
        None => format!("Image: {codec_of_image}, copied as it is\n"),
        Some(new) => {
            let why = match new.reason {
                Some(ImageReason::Irregular) => "because its images are irregular",
                Some(ImageReason::Turned) => "to be upright",
                Some(ImageReason::Chosen) => "as you chose",
                _ => "which DaVinci Resolve reads",
            };
            let format = new.format.name;
            format!("Image: {codec_of_image} converted to {format}, {why}\n")
        }
    };
    if video.image.irregular {
        text += BECOMES_REGULAR;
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
    if output.sounds.iter().any(|kept| kept.unread) {
        text += "Without this, DaVinci Resolve could be silent, and would show no error.\n";
    } else if output.image.is_none() {
        text += "Nothing is converted: DaVinci Resolve reads this in another kind of file.\n";
    }
    text
}

/// With its number if there are several.
pub fn sound_label(video: &Video, sound: &Sound) -> String {
    match video.sounds.len() {
        1 => "Sound".into(),
        _ => format!("Sound {}", video.number_of(sound)),
    }
}

/// What no new file has. Empty if there is none.
pub fn left_out(plan: &Plan) -> String {
    if plan.decision.outputs.is_empty() {
        return String::new();
    }
    let sounds = plan.decision.left_out.iter().map(|sound| {
        let (label, codec) = (sound_label(&plan.video, sound), codec(&sound.codec));
        format!("{label}: left out, as this ffmpeg cannot read {codec}\n")
    });
    let mut text: String = sounds.collect();
    if plan.leaves_subtitles_out() {
        text += "Subtitles: left out\n";
    }
    text
}

/// Before the question.
pub const SIZE_VARIES: &str =
    "It can be much smaller or larger: it depends on what the video shows.\n";

/// The size of each choice of quality, if the format is not chosen.
fn sizes(video: &Video, quality: Option<Quality>, output: &Output) -> String {
    let mut text = format!("Estimated size: {}", size(output.size));
    if let Some(other) = output.other_size {
        let option = match quality {
            Some(Quality::Lighter) => "without --lighter",
            _ => "with --lighter",
        };
        text += &format!(" ({} {option})", size(other));
    }
    text += "\n";
    if quality == Some(Quality::Lighter) && output.other_size.is_none() {
        let why = match &output.image {
            None => "the image is copied".to_owned(),
            Some(new) => {
                let (bits, format) = (video.image.bits, new.format.name);
                format!("the colors of a {bits}-bit video need {format}")
            }
        };
        text += &format!("--lighter changes nothing here: {why}.\n");
    }
    if output.size_varies() {
        text += SIZE_VARIES;
    }
    if output
        .image
        .as_ref()
        .is_some_and(|new| new.loses_transparency)
    {
        text += "Warning: what is transparent becomes opaque. To keep it: --format prores-4444.\n";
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

/// Before the progress of a file, which counts both readings.
pub fn reading(reading: &Reading) -> String {
    format!("Reading {} of 2: ", reading.number)
}

/// After the progress of a file among others.
pub fn overall(batch: &Batch, all: &Overall) -> String {
    let text = progress(all.share, all.left).replacen(" done", "", 1);
    match has_several_files_for_a_video(batch) {
        true => format!(". All files: {text}"),
        false => format!(". All videos: {text}"),
    }
}

/// Why the choices of the user cannot go together.
pub fn wrong_request(wrong: WrongRequest) -> String {
    match wrong {
        WrongRequest::TwoReadingsByCard => {
            "Only the processor reads a video twice: choose --read-twice or --with card.".into()
        }
        WrongRequest::LimitTooSmall { least } => {
            format!("A limit under {} is too small for a video.", size(least))
        }
    }
}

/// Why a video is not converted, for these uses if there are some. What the user can do is in
/// [`advice`].
pub fn refusal(video: &Path, uses: &[&Use], refusal: &Refusal) -> String {
    let (video, uses) = (name(video), for_uses(uses));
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
        Refusal::CannotRead { codec: read, .. } => format!(
            "{video} cannot be converted{uses}: this ffmpeg cannot read {}.\n",
            codec(read)
        ),
        Refusal::CannotWrite { encoder, .. } => format!(
            "{video} cannot be converted{uses}: this ffmpeg cannot write {}.\n",
            codec(encoder)
        ),
        Refusal::ImageTooSmall {
            format,
            size: (width, height),
            smallest: (least_width, least_height),
        } => format!(
            "{video} cannot be converted{uses}: its image is {width} × {height} pixels, and {} needs at \
             least {least_width} × {least_height}.\n",
            format.name
        ),
        Refusal::WidthNotAccepted {
            format,
            width,
            step,
        } => format!(
            "{video} cannot be converted{uses}: its image is {width} pixels wide, and {} needs a width \
             that is a multiple of {step}.\n",
            format.name
        ),
        Refusal::FolderMissing(folder) => format!("There is no folder {}\n", place(folder)),
        Refusal::FolderNotWritable(folder) => format!(
            "{video} cannot be converted{uses}: you cannot write in {}\n",
            place(folder)
        ),
        Refusal::TooLargeForDisk {
            folder,
            size: needed,
            largest,
        } => format!(
            "{video} cannot be converted{uses}: the new file would be about {}, and the disk of {} \
             cannot contain a file over {}.\n",
            size(*needed),
            place(folder),
            size(*largest)
        ),
        Refusal::TooLongForLimit { limit, good_up_to } => format!(
            "{video} cannot be converted{uses}: it is too long for {}, even with the lowest quality. \
             Up to about {}, the image stays good.\n",
            size(*limit),
            at_most(*good_up_to)
        ),
    }
}

/// What the user can do. The same text can suit several videos. May be empty.
pub fn advice(refusal: &Refusal) -> &'static str {
    match refusal {
        Refusal::TooLongForLimit { .. } => {
            "Shorten the video. If your subscription accepts larger files, say it, such as with\n\
             --limit discord=50MB.\n"
        }
        Refusal::ToolMissing(_)
        | Refusal::ToolFailed { .. }
        | Refusal::CannotRead {
            rpm_fusion_can: true,
            ..
        }
        | Refusal::CannotWrite {
            rpm_fusion_can: true,
            ..
        } => INSTALL_FFMPEG,
        Refusal::WidthNotAccepted { .. } => "Choose another format with --format FORMAT.\n",
        Refusal::FolderNotWritable(_) => "Choose another folder with --folder DIR.\n",
        Refusal::TooLargeForDisk { .. } => {
            "This disk has a file system, FAT32, that is limited to small files. Choose a\n\
             folder on another disk with --folder DIR.\n"
        }
        _ => "",
    }
}

/// Why nothing starts.
pub fn disk_full(disk: &Disk, batch: &Batch) -> String {
    let fewer = match (batch.to_convert(), has_several_files_for_a_video(batch)) {
        (_, true) => ", or make fewer files at a time",
        (1, _) => "",
        _ => ", or convert fewer videos at a time",
    };
    format!(
        "Not enough free space: about {} are needed, and {} are left in {}\n\
         Free some space, or choose a folder on another disk with --folder DIR{fewer}.\n\
         Nothing was converted.\n",
        size(disk.needed_at_once()),
        size(disk.free),
        place(&disk.folder)
    )
}

/// A file over the limit of a service is made a second time.
pub fn again(limit: u64) -> String {
    format!(
        "The new file is over the limit of {}: it is made again, smaller.\n",
        size(limit)
    )
}

pub fn done(file: &Path, bytes: u64) -> String {
    format!("Done: {} ({})\n", place(file), size(bytes))
}

pub fn stopped(video: &Path, uses: &[&Use]) -> String {
    let (video, uses) = (name(video), for_uses(uses));
    format!("{video} was not converted{uses}: you stopped.\n")
}

/// The end of the report of several videos.
pub fn count(converted: usize, in_part: usize, already_read: usize, all: usize) -> String {
    let converted = match in_part {
        0 => format!("{converted} of {all} videos converted"),
        part => format!("{converted} of {all} videos wholly converted, {part} in part"),
    };
    let already_read = match already_read {
        0 => String::new(),
        count => format!(", {count} already read by DaVinci Resolve"),
    };
    format!("{converted}{already_read}.\n")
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

/// On the way.
pub fn card_replaced(failure: &Failure) -> &'static str {
    match failure {
        Failure::OverLimit { .. } => {
            "The graphics card could not stay under the limit: the processor starts this file again.\n"
        }
        _ => "The graphics card failed: the processor starts this file again.\n",
    }
}

/// After a file that is there all the same.
pub fn card_failed(failure: &Failure) -> String {
    let why = match failure {
        Failure::OverLimit { limit, .. } => {
            return format!(
                "The processor converted it: the graphics card could not stay under the limit of {}.\n",
                size(*limit)
            );
        }
        Failure::Ffmpeg { detail } => plain(detail),
        other => why(other),
    };
    format!("The processor converted it, as the graphics card failed: {why}\n")
}

pub fn failure(video: &Path, uses: &[&Use], failure: &Failure) -> String {
    format!(
        "{} was not converted{}: {}\nNothing is left of the new file.\n",
        name(video),
        for_uses(uses),
        why(failure)
    )
}

fn why(failure: &Failure) -> String {
    match failure {
        Failure::Ffmpeg { detail } => format!("ffmpeg stopped: {}", plain(detail)),
        Failure::FfmpegBlocked { after } => {
            format!(
                "ffmpeg did nothing for {}, and was given up",
                duration(*after)
            )
        }
        Failure::OutOfMemory => "ffmpeg ended, most likely because the memory ran out.\n\
             Close other software, such as a web browser, and try again"
            .into(),
        Failure::File { detail } => {
            format!("the new file could not be written: {}", plain(detail))
        }
        Failure::DiskFull => "the disk is full".into(),
        Failure::TooLargeForDisk => {
            "the new file is over 4 GB, which its disk, in FAT32, does not accept".into()
        }
        Failure::OverLimit { limit, .. } => {
            format!("the new file is still over the limit of {}", size(*limit))
        }
    }
}
