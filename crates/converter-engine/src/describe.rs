//! First time: what a video contains, as `ffprobe` describes it.

use std::fs::File;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use crate::Refusal;
use crate::tools::{Program, Tools, detail, file_argument};

#[derive(Debug, Clone, PartialEq)]
pub struct Video {
    pub path: PathBuf,
    pub duration: Duration,
    pub image: Image,
    /// In the order of the file. Empty for a silent video.
    pub sounds: Vec<Sound>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// Its number among all that the file contains.
    pub(crate) index: u32,
    /// As `ffprobe` names it, such as `h264`.
    pub codec: String,
    pub width: u64,
    pub height: u64,
    /// On average: those of a phone are not regular.
    pub per_second: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub(crate) index: u32,
    pub codec: String,
    pub channels: u64,
    pub samples_per_second: u64,
}

pub fn describe(path: &Path, tools: &Tools) -> Result<Video, Refusal> {
    check_file(path)?;
    let answer = ask(path, tools, &[])?;
    let not_a_video = Refusal::NotAVideo { detail: None };
    let image = answer.streams.iter().find_map(Stream::image);
    let image = image.ok_or(not_a_video.clone())?;
    let seconds = match answer.format.duration.as_deref().and_then(number) {
        Some(seconds) => seconds,
        None => count_images(path, tools, &image)? / image.per_second,
    };
    // A picture is a video of one image for ffprobe.
    let several_images = seconds * image.per_second >= 1.5;
    let duration = Duration::try_from_secs_f64(seconds).ok();
    let duration = duration.filter(|_| several_images);
    Ok(Video {
        path: path.to_owned(),
        duration: duration.ok_or(not_a_video)?,
        image,
        sounds: answer.streams.iter().filter_map(Stream::sound).collect(),
    })
}

/// Before `ffprobe`, whose messages are less clear.
fn check_file(path: &Path) -> Result<(), Refusal> {
    let unreadable = |error: io::Error| match error.kind() {
        ErrorKind::NotFound => Refusal::FileMissing,
        _ => Refusal::FileUnreadable {
            detail: error.to_string(),
        },
    };
    // Opening something else, such as a pipe, could wait for ever.
    if !path.metadata().map_err(unreadable)?.is_file() {
        return Err(Refusal::NotAFile);
    }
    File::open(path).map(drop).map_err(unreadable)
}

/// For a recording that was interrupted, which does not say how long it is. Reads the whole
/// file, without decoding it. 0 if it cannot be counted.
fn count_images(path: &Path, tools: &Tools, image: &Image) -> Result<f64, Refusal> {
    let answer = ask(path, tools, &["-count_packets"])?;
    let stream = answer.streams.iter().find(|s| s.index == image.index);
    let count = stream.and_then(|stream| stream.nb_read_packets.as_deref());
    Ok(count.and_then(number).unwrap_or(0.0))
}

fn ask(path: &Path, tools: &Tools, options: &[&str]) -> Result<Answer, Refusal> {
    let file = file_argument(path);
    let failed = |detail| Refusal::ToolFailed {
        program: Program::Ffprobe,
        detail,
    };
    let answer = tools
        .command(Program::Ffprobe)
        .args([
            "-v",
            "error",
            "-of",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .args(options)
        .arg(&file)
        .output()
        .map_err(|error| failed(error.to_string()))?;
    match answer.status.code() {
        Some(0) => {
            serde_json::from_slice(&answer.stdout).map_err(|error| failed(error.to_string()))
        }
        Some(_) => {
            let detail = detail(&answer.stderr, &answer.status);
            // The interface already names the file.
            let file = format!("{}: ", file.display());
            let detail = detail.strip_prefix(&file).unwrap_or(&detail).to_owned();
            Err(Refusal::NotAVideo {
                detail: Some(detail),
            })
        }
        None => Err(failed(detail(&answer.stderr, &answer.status))),
    }
}

/// What `ffprobe -of json` gives. Most of its numbers are texts, absent when unknown.
#[derive(Deserialize)]
struct Answer {
    #[serde(default)]
    streams: Vec<Stream>,
    #[serde(default)]
    format: Container,
}

#[derive(Deserialize, Default)]
struct Container {
    duration: Option<String>,
}

#[derive(Deserialize)]
struct Stream {
    index: u32,
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u64>,
    height: Option<u64>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    /// Only when asked to count.
    nb_read_packets: Option<String>,
    channels: Option<u64>,
    sample_rate: Option<String>,
    #[serde(default)]
    disposition: Disposition,
}

#[derive(Deserialize, Default)]
struct Disposition {
    /// 1 for the cover of a song.
    #[serde(default)]
    attached_pic: u8,
}

impl Stream {
    fn is(&self, kind: &str) -> bool {
        self.codec_type.as_deref() == Some(kind)
    }

    fn codec(&self) -> String {
        // ffprobe gives no name to what it does not know at all.
        self.codec_name.clone().unwrap_or("unknown".into())
    }

    fn image(&self) -> Option<Image> {
        if !self.is("video") || self.disposition.attached_pic != 0 {
            return None;
        }
        let rate = [&self.avg_frame_rate, &self.r_frame_rate];
        Some(Image {
            index: self.index,
            codec: self.codec(),
            width: self.width?,
            height: self.height?,
            per_second: rate.into_iter().flatten().find_map(|rate| ratio(rate))?,
        })
    }

    fn sound(&self) -> Option<Sound> {
        self.is("audio").then(|| Sound {
            index: self.index,
            codec: self.codec(),
            channels: self.channels.unwrap_or(2),
            samples_per_second: self
                .sample_rate
                .as_deref()
                .and_then(number)
                .unwrap_or(48_000.0) as u64,
        })
    }
}

fn number(text: &str) -> Option<f64> {
    text.parse().ok().filter(|number: &f64| number.is_finite())
}

/// Such as `30000/1001`. `0/0` when unknown.
fn ratio(text: &str) -> Option<f64> {
    let (above, below) = text.split_once('/')?;
    let ratio = number(above)? / number(below)?;
    (ratio.is_finite() && ratio > 0.0).then_some(ratio)
}
