//! What a video contains, as `ffprobe` describes it.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Deserialize;

use crate::Refusal;
use crate::rate::{Rate, Regular};
use crate::tools::{Program, Tools, detail, file_argument};

#[derive(Debug, Clone, PartialEq)]
pub struct Video {
    pub path: PathBuf,
    /// In bytes.
    pub size: u64,
    /// None for one that DaVinci Resolve is not known to read.
    pub container: Option<Container>,
    pub duration: Duration,
    pub image: Image,
    /// In the order of the file. Empty for a silent video.
    pub sounds: Vec<Sound>,
    pub subtitles: bool,
    /// When it was filmed, as the file says it.
    pub(crate) filmed: Option<String>,
    /// Whether it says the rest with the names of Apple, which `ffmpeg` drops unless it is asked.
    pub(crate) names_of_apple: bool,
}

/// What holds the image and the sounds together. `ffprobe` has one name for `.mov` and `.mp4`,
/// and one for `.mkv` and `.webm`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Container {
    Mov,
    Matroska,
    Mxf,
    /// Only written: `ffprobe` does not tell it from `Mov`.
    Mp4,
    /// Only written: `ffprobe` does not tell it from `Matroska`.
    Webm,
    /// Only written.
    Mpeg,
    /// Only written.
    Avi,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    /// Its number among all that the file contains.
    pub(crate) index: u32,
    /// As `ffprobe` names it, such as `h264`.
    pub codec: String,
    /// The part of this codec that it employs, as `ffprobe` names it, such as `High`.
    pub(crate) profile: Option<String>,
    pub width: u64,
    pub height: u64,
    /// For each colour of a pixel: 8 in most videos.
    pub bits: u32,
    /// Whether parts of it let what is behind be seen.
    pub transparent: bool,
    /// As `ffprobe` names the way its pixels are stored, such as `yuv420p`.
    pub(crate) pixels: String,
    /// For a whole pixel, without any compression.
    pub(crate) bits_per_pixel: f64,
    /// How many bits each second has, or those of the whole file, if `ffprobe` knows it.
    pub(crate) bits_per_second: Option<f64>,
    /// The regular rate that suits it.
    pub per_second: Rate,
    /// Whether its images do not follow this rate, as those of a phone.
    pub irregular: bool,
    /// Whether the file only says that the image has to be turned, as a phone does.
    pub turned: bool,
    /// Whether turning it exchanges its width and its height.
    pub(crate) sideways: bool,
    /// Whether only messages beside an H.264 image say where a player can start, as in the files of
    /// many cameras. Such messages can also hold when and where it was filmed. Known once
    /// [`Video::look_closer`] is called.
    pub(crate) relies_on_messages: bool,
    /// As `ffprobe` names the way its colours are coded, such as `bt709`.
    pub(crate) colours: Option<String>,
    /// As `ffprobe` names its purest red, green and blue.
    pub(crate) primaries: Option<String>,
    /// As `ffprobe` names the way its light is coded.
    pub(crate) transfer: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sound {
    pub(crate) index: u32,
    pub codec: String,
    pub channels: u64,
    pub samples_per_second: u64,
    /// For each sample: 16 in most videos.
    pub bits: u32,
}

impl Image {
    /// Whether it is in HDR: lights that are brighter, and more colours, than an ordinary
    /// screen shows.
    pub fn is_hdr(&self) -> bool {
        matches!(self.transfer.as_deref(), Some("smpte2084" | "arib-std-b67"))
    }

    /// The width and the height once it is upright.
    pub fn upright(&self) -> (u64, u64) {
        match self.sideways {
            true => (self.height, self.width),
            false => (self.width, self.height),
        }
    }
}

impl Video {
    /// The place of this sound among all of them, from 1.
    pub fn number_of(&self, sound: &Sound) -> usize {
        let before = self.sounds.iter().take_while(|other| *other != sound);
        before.count() + 1
    }

    /// Learns what only matters if the image is copied, as it reads the whole file. Returns whether
    /// it must then be decided again.
    pub(crate) fn look_closer(&mut self, tools: &Tools) -> Result<bool, Refusal> {
        let image = &mut self.image;
        if self.container == Some(Container::Matroska) && !image.irregular {
            let packets = packets(&self.path, tools, image.index, &[])?;
            let regular = Regular {
                rate: image.per_second,
                irregular: false,
            };
            let regular = regular.check(times(&packets).collect());
            (image.per_second, image.irregular) = (regular.rate, regular.irregular);
            if image.irregular {
                return Ok(true);
            }
        }
        if image.codec == "h264" && !image.relies_on_messages {
            image.relies_on_messages = relies_on_messages(&self.path, tools, image.index)?;
            return Ok(image.relies_on_messages);
        }
        Ok(false)
    }
}

impl Container {
    /// From the name that `ffprobe` gives.
    fn read(name: &str) -> Option<Self> {
        match name.split(',').next()? {
            "mov" => Some(Self::Mov),
            "matroska" => Some(Self::Matroska),
            "mxf" => Some(Self::Mxf),
            _ => None,
        }
    }

    /// Its name for `ffmpeg`, to write it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Mov => "mov",
            Self::Matroska => "matroska",
            Self::Mxf => "mxf",
            Self::Mp4 => "mp4",
            Self::Webm => "webm",
            // The MPEG-2 one, as on a DVD: "mpeg" is older.
            Self::Mpeg => "vob",
            Self::Avi => "avi",
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Mov => "mov",
            Self::Matroska => "mkv",
            Self::Mxf => "mxf",
            Self::Mp4 => "mp4",
            Self::Webm => "webm",
            Self::Mpeg => "mpg",
            Self::Avi => "avi",
        }
    }
}

pub fn describe(path: &Path, tools: &Tools) -> Result<Video, Refusal> {
    let size = check_file(path)?;
    let answer = ask(path, tools, &[])?;
    let not_a_video = Refusal::NotAVideo { detail: None };
    let of_image = answer.streams.iter().find(|stream| stream.has_image());
    let stream = of_image.ok_or(not_a_video.clone())?;
    let average = stream.average_rate().ok_or(not_a_video.clone())?;
    let per_second = average.per_second();
    let seconds = match answer.format.duration.as_deref().and_then(number) {
        Some(seconds) => seconds,
        None => measure(path, tools, stream.index, per_second)?,
    };
    // A picture is a video of one image for ffprobe.
    let several_images = seconds * per_second >= 1.5;
    let duration = Duration::try_from_secs_f64(seconds).ok();
    let duration = duration
        .filter(|_| several_images)
        .ok_or(not_a_video.clone())?;
    let container = answer
        .format
        .format_name
        .as_deref()
        .and_then(Container::read);
    let mut regular = Regular::from_rates(stream.best_rate().unwrap_or(average), average, seconds);
    if container == Some(Container::Matroska) {
        // It announces a rate that its images do not always follow. The rest of them only matters to
        // copy the image: see `look_closer`.
        let first_minute = packets(path, tools, stream.index, &["-read_intervals", "%+60"])?;
        regular = regular.check_start(times(&first_minute).collect());
    }
    Ok(Video {
        path: path.to_owned(),
        size,
        container,
        duration,
        image: stream.image(regular, &answer.format).ok_or(not_a_video)?,
        sounds: answer.streams.iter().filter_map(Stream::sound).collect(),
        subtitles: answer.streams.iter().any(|stream| stream.is("subtitle")),
        filmed: answer.format.tag("creation_time").map(str::to_owned),
        names_of_apple: answer.format.has_names_of_apple(),
    })
}

/// The width and the height of an image in AV1 without any container, which could say another size.
pub(crate) fn size_of_av1(path: &Path, tools: &Tools) -> Option<(u64, u64)> {
    let answer = ask(path, tools, &["-f", "obu"]).ok()?;
    let stream = answer.streams.first()?;
    Some((stream.width?, stream.height?))
}

/// Before `ffprobe`, whose messages are less clear. Gives the size.
fn check_file(path: &Path) -> Result<u64, Refusal> {
    let unreadable = |error: io::Error| match error.kind() {
        ErrorKind::NotFound => Refusal::FileMissing,
        _ => Refusal::FileUnreadable {
            detail: error.to_string(),
        },
    };
    // Opening something else, such as a pipe, could wait for ever.
    let about = path.metadata().map_err(unreadable)?;
    if !about.is_file() {
        return Err(Refusal::NotAFile);
    }
    File::open(path).map_err(unreadable)?;
    Ok(about.len())
}

/// How long the image lasts, in seconds, for a recording that was interrupted or made by a
/// browser, which does not say it. Reads the whole file, without decoding it.
fn measure(path: &Path, tools: &Tools, index: u32, per_second: f64) -> Result<f64, Refusal> {
    let packets = packets(path, tools, index, &[])?;
    let last = times(&packets).max_by(f64::total_cmp);
    let images = packets.len() as f64;
    Ok(last.map_or(images / per_second, |last| last + 1.0 / per_second))
}

/// The images, without decoding them.
fn packets(
    path: &Path,
    tools: &Tools,
    index: u32,
    options: &[&str],
) -> Result<Vec<Packet>, Refusal> {
    let index = index.to_string();
    let wanted = [
        "-select_streams",
        &index,
        "-show_entries",
        "packet=pts_time",
    ];
    Ok(ask(path, tools, &[&wanted, options].concat())?.packets)
}

/// When each image is shown, in seconds.
fn times(packets: &[Packet]) -> impl Iterator<Item = f64> {
    let times = packets
        .iter()
        .filter_map(|packet| packet.pts_time.as_deref());
    times.filter_map(number)
}

/// Looks for an H.264 image where a player can start, though it is not of the kind that says it by
/// itself. Nothing is decoded.
fn relies_on_messages(path: &Path, tools: &Tools, index: u32) -> Result<bool, Refusal> {
    let answer = tools
        .command(Program::Ffmpeg)
        .args(["-v", "error", "-nostdin", "-i"])
        .arg(file_argument(path))
        .args(["-map", &format!("0:{index}"), "-c", "copy", "-bsf:v"])
        .arg("filter_units=pass_types=1-4,noise=drop=not(key)")
        .args(["-frames:v", "1", "-f", "data", "-"])
        .output()
        .map_err(|error| Refusal::ToolFailed {
            program: Program::Ffmpeg,
            detail: error.to_string(),
        })?;
    // Without an answer, the image is converted: nothing can then be hidden in it.
    Ok(!answer.status.success() || !answer.stdout.is_empty())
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
    format: About,
    /// Only when asked for.
    #[serde(default)]
    packets: Vec<Packet>,
}

#[derive(Deserialize)]
struct Packet {
    pts_time: Option<String>,
}

#[derive(Deserialize, Default)]
struct About {
    format_name: Option<String>,
    duration: Option<String>,
    bit_rate: Option<String>,
    #[serde(default)]
    tags: BTreeMap<String, String>,
}

impl About {
    /// Some containers write its name in capitals.
    fn tag(&self, name: &str) -> Option<&str> {
        let mut tags = self.tags.iter();
        let (_, value) = tags.find(|(known, _)| known.eq_ignore_ascii_case(name))?;
        // ffprobe joins those that the file says in two places.
        value.split(';').next()
    }

    fn has_names_of_apple(&self) -> bool {
        let mut names = self.tags.keys().map(|name| name.to_ascii_lowercase());
        names.any(|name| name.starts_with("com.apple.quicktime."))
    }
}

#[derive(Deserialize)]
struct Stream {
    index: u32,
    codec_type: Option<String>,
    codec_name: Option<String>,
    profile: Option<String>,
    width: Option<u64>,
    height: Option<u64>,
    pix_fmt: Option<String>,
    color_space: Option<String>,
    color_primaries: Option<String>,
    color_transfer: Option<String>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
    bit_rate: Option<String>,
    channels: Option<u64>,
    sample_rate: Option<String>,
    /// 0 for a compressed sound, which gives the other if it knows it.
    bits_per_sample: Option<u32>,
    bits_per_raw_sample: Option<String>,
    #[serde(default)]
    disposition: Disposition,
    #[serde(default)]
    side_data_list: Vec<SideData>,
    #[serde(default)]
    tags: Tags,
}

#[derive(Deserialize, Default)]
struct Tags {
    /// `1` for a VP8 or VP9 image that has its transparency beside it, which its pixels do not
    /// say.
    #[serde(alias = "ALPHA_MODE")]
    alpha_mode: Option<String>,
}

#[derive(Deserialize)]
struct SideData {
    /// In degrees.
    rotation: Option<f64>,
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

    fn has_image(&self) -> bool {
        self.is("video") && self.disposition.attached_pic == 0 && self.average_rate().is_some()
    }

    /// The one of `ffprobe` is `0/0` if it does not know.
    fn average_rate(&self) -> Option<Rate> {
        let average = self.avg_frame_rate.as_deref().and_then(Rate::read);
        average.or_else(|| self.best_rate())
    }

    fn best_rate(&self) -> Option<Rate> {
        self.r_frame_rate.as_deref().and_then(Rate::read)
    }

    fn image(&self, regular: Regular, file: &About) -> Option<Image> {
        let turned = |data: &SideData| data.rotation.is_some_and(|degrees| degrees != 0.0);
        let sideways = |data: &SideData| {
            let quarter = |degrees: f64| (degrees.rem_euclid(180.0) - 90.0).abs() < 1.0;
            data.rotation.is_some_and(quarter)
        };
        let pixels = self.pix_fmt.as_deref().unwrap_or("yuv420p");
        // Some containers only say it for all that they contain.
        let rate = self.bit_rate.as_deref().or(file.bit_rate.as_deref());
        Some(Image {
            index: self.index,
            codec: self.codec(),
            profile: self.profile.clone(),
            width: self.width?,
            height: self.height?,
            bits: bits(pixels),
            transparent: has_transparency(pixels) || self.tags.alpha_mode.as_deref() == Some("1"),
            pixels: pixels.to_owned(),
            bits_per_pixel: f64::from(bits(pixels)) * samples(pixels),
            bits_per_second: rate.and_then(number),
            per_second: regular.rate,
            irregular: regular.irregular,
            turned: self.side_data_list.iter().any(turned),
            sideways: self.side_data_list.iter().any(sideways),
            relies_on_messages: false,
            colours: known(&self.color_space),
            primaries: known(&self.color_primaries),
            transfer: known(&self.color_transfer),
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
            bits: {
                let compressed = self.bits_per_raw_sample.as_deref().and_then(number);
                let bits = self.bits_per_sample.filter(|bits| *bits > 0);
                bits.or(compressed.map(|bits| bits as u32)).unwrap_or(16)
            },
        })
    }
}

/// How many bits a colour has, from the name of the format of the pixels: `yuv420p` has 8,
/// `yuv420p10le` and `p010le` have 10, `rgb48le` has 16.
fn bits(pixels: &str) -> u32 {
    let name = pixels.trim_end_matches("le").trim_end_matches("be");
    let start = name.trim_end_matches(|c: char| c.is_ascii_digit());
    let number: u32 = name[start.len()..].parse().unwrap_or(8);
    match number % 100 {
        // "nv12" and "nv16" say how many bits a whole pixel has.
        bits @ 9..=16 if !start.ends_with('v') => bits,
        // For three or four colours, or a number with a decimal part.
        48 | 64 | 32 => 16,
        _ => 8,
    }
}

/// How many numbers a pixel has on average, from the name of the format of the pixels: some
/// share those of their colours.
fn samples(pixels: &str) -> f64 {
    let has = |names: &[&str]| names.iter().any(|name| pixels.contains(name));
    let colours = if has(&["420", "nv12", "nv21", "p010", "p012", "p016", "411", "410"]) {
        1.5
    } else if has(&["422", "nv16", "p210", "p212", "p216"]) {
        2.0
    } else if has(&["gray"]) {
        1.0
    } else {
        3.0
    };
    colours + f64::from(u8::from(has_transparency(pixels)))
}

fn has_transparency(pixels: &str) -> bool {
    let names = [
        "yuva", "rgba", "bgra", "argb", "abgr", "gbrap", "ya8", "ya16",
    ];
    names.iter().any(|name| pixels.starts_with(name))
}

/// `ffprobe` can also say that it does not know.
fn known(name: &Option<String>) -> Option<String> {
    name.clone()
        .filter(|name| !matches!(name.as_str(), "unknown" | "reserved"))
}

fn number(text: &str) -> Option<f64> {
    text.parse().ok().filter(|number: &f64| number.is_finite())
}
