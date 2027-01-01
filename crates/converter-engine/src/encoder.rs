//! Which encoder writes an image after editing, how each one is asked for a quality, and how
//! much of the computer it takes. Whether a graphics card does it instead of the processor:
//! `cards.rs`.

use crate::quality::{Goal, Level};
use crate::{Card, Format, Maker, NewImage};

/// The encoder of the processor that writes this format.
pub(crate) fn choose(format: &Format) -> &'static str {
    format.image.encoder
}

/// The memory that reading a video or writing an image takes, and how many tasks at once make
/// it faster. To measure for each encoder in 1080p and in 4K, with one task and with many, until
/// the memory does not grow any more: documentations/recherche-convertisseur.md, "Mémoire".
#[derive(Debug, Clone, Copy)]
pub(crate) struct Cost {
    /// In bytes, whatever the image.
    pub always: f64,
    /// In bytes for each pixel of an image, whatever the number of tasks.
    pub fixed: f64,
    /// The same for each task.
    pub per_task: f64,
    /// More of them take memory for nothing, or spoil the image. From the number of processors.
    pub most_tasks: fn(usize) -> usize,
}

/// To read a video of this codec.
pub(crate) fn cost_to_read(codec: &str) -> Cost {
    let (fixed, per_task) = match codec {
        "av1" => (42.0, 2.5),
        _ => (24.0, 5.0),
    };
    Cost {
        always: 0.0,
        fixed,
        per_task,
        most_tasks: |processors| processors.min(8),
    }
}

/// To write this image.
pub(crate) fn cost(new: &NewImage) -> Cost {
    let format = &new.format.image;
    let cost = |megabytes: f64, fixed, per_task, most_tasks| Cost {
        always: megabytes * 1e6,
        fixed,
        per_task,
        most_tasks,
    };
    match new.encoder {
        // With more of them, it wastes a part of what a maximal rate leaves: the worst images
        // are then clearly worse.
        "libx264" => cost(0.0, 175.0, 11.5, |processors| (processors * 3 / 2).min(16)),
        // As many as it takes by itself.
        "libx265" if format.deep => cost(280.0, 255.0, 20.0, |p| (p / 4 + 1).min(6)),
        "libx265" => cost(235.0, 160.0, 16.0, |p| (p / 4 + 1).min(6)),
        "libsvtav1" => cost(60.0, 140.0, 95.0, |processors| processors.min(4)),
        "libvvenc" => cost(130.0, 430.0, 2.0, |processors| processors.min(32)),
        "libvpx-vp9" => cost(40.0, 125.0, 3.0, |processors| processors.min(16)),
        "prores_ks" if format.transparent => cost(0.0, 40.0, 27.0, |p| p.min(16)),
        "prores_ks" => cost(0.0, 20.0, 5.0, |processors| processors.min(32)),
        "cfhd" => cost(0.0, 47.0, 22.0, |processors| processors.min(4)),
        "ffv1" => cost(0.0, 60.0, 0.0, |processors| processors.min(8)),
        "liboapv" => cost(0.0, 25.0, 0.0, |processors| processors.min(16)),
        // The images wait here before the graphics card takes them. Those of NVIDIA are not
        // measured.
        _ if new.card.is_some() => cost(35.0, 24.0, 0.0, |_| 1),
        "mpeg2video" | "libxvid" => cost(0.0, 36.0, 1.0, |processors| processors.min(4)),
        // DNxHR.
        _ if format.deep => cost(0.0, 44.0, 38.0, |processors| processors.min(4)),
        _ => cost(0.0, 44.0, 31.0, |processors| processors.min(4)),
    }
}

/// The arguments of `ffmpeg` that make this encoder run this many tasks at once. Those of an
/// encoder that has its own options, whole: the last ones replace the others. Nothing for a
/// graphics card, which decides by itself.
pub(crate) fn at_once(new: &NewImage, tasks: usize) -> Vec<String> {
    if new.card.is_some() {
        return Vec::new();
    }
    let (option, value) = match new.encoder {
        "libx265" => (
            "-x265-params",
            format!("log-level=error:frame-threads={tasks}"),
        ),
        "libsvtav1" => ("-svtav1-params", format!("lp={tasks}")),
        _ => ("-threads", tasks.to_string()),
    };
    vec![option.to_owned(), value]
}

/// The same quality has another number for each encoder, and another size: in bits for each
/// pixel, measured on real videos (documentations/recherche-convertisseur.md, "Tailles et
/// durées").
fn setting(encoder: &str, level: Level) -> (&'static str, f64) {
    match (encoder, level) {
        ("libx265", Level::Good) => ("21", 0.18),
        ("libx265", Level::High) => ("18", 0.30),
        ("libvpx-vp9", Level::Good) => ("31", 0.14),
        ("libvpx-vp9", Level::High) => ("24", 0.35),
        ("libsvtav1", Level::Good) => ("26", 0.15),
        ("libsvtav1", Level::High) => ("18", 0.24),
        ("libvvenc", _) => ("25", 0.13),
        // The graphics cards: the size of the processor, and what they add on the same videos
        // (the same document, "Carte graphique").
        ("h264_vaapi", Level::Good) => ("20", 0.25),
        ("h264_vaapi", Level::High) => ("18", 0.40),
        ("hevc_vaapi", Level::Good) => ("24", 0.22),
        ("hevc_vaapi", Level::High) => ("22", 0.42),
        // It counts up to 255, but ffmpeg accepts 69 at most.
        ("av1_vaapi", Level::Good) => ("69", 0.18),
        ("av1_vaapi", Level::High) => ("52", 0.28),
        // Not measured yet: documentations/reste-a-verifier.md.
        ("h264_nvenc", Level::Good) => ("22", 0.25),
        ("h264_nvenc", Level::High) => ("19", 0.40),
        ("hevc_nvenc", Level::Good) => ("24", 0.22),
        ("hevc_nvenc", Level::High) => ("21", 0.42),
        ("av1_nvenc", Level::Good) => ("30", 0.18),
        ("av1_nvenc", Level::High) => ("25", 0.28),
        // They aim at a size: always the most that is asked.
        ("mpeg2video" | "libxvid", _) => ("", f64::INFINITY),
        (_, Level::Good) => ("20", 0.20),
        (_, Level::High) => ("18", 0.33),
    }
}

pub(crate) fn bits_per_pixel(encoder: &str, level: Level) -> f64 {
    setting(encoder, level).1
}

/// How many times longer than H.264, roughly: only for the progress of several files.
pub(crate) fn slowness(encoder: &str) -> f64 {
    match encoder {
        _ if encoder.ends_with("_vaapi") || encoder.ends_with("_nvenc") => 0.5,
        "libx265" | "libvpx-vp9" => 3.0,
        "libvvenc" => 6.0,
        _ => 1.0,
    }
}

/// Whether a usual computer needs many times longer to make the image than to play it
/// (documentations/recherche-convertisseur.md, "Tailles et durées").
pub(crate) fn is_very_slow(encoder: &str) -> bool {
    encoder == "libvvenc"
}

/// The decoder of `ffmpeg` that sees the transparency of this codec, if its usual one does not.
pub(crate) fn reader_of_transparency(codec: &str) -> Option<&'static str> {
    match codec {
        "vp8" => Some("libvpx"),
        "vp9" => Some("libvpx-vp9"),
        _ => None,
    }
}

/// The arguments of `ffmpeg` that ask it for this quality.
pub(crate) fn arguments(new: &NewImage, goal: Goal) -> Vec<String> {
    let encoder = new.encoder;
    let (level, most) = match goal {
        Goal::Level {
            level,
            most_bits_per_second,
        } => (level, most_bits_per_second),
        Goal::TwoReadings {
            bits_per_second, ..
        } => return two_readings(bits_per_second),
    };
    if let Some(card) = &new.card {
        return of_card(card, setting(encoder, level).0, most);
    }
    let quality = match encoder {
        "libvvenc" => "-qp",
        _ => "-crf",
    };
    let mut words = vec![quality, setting(encoder, level).0];
    let (most, twice) = (
        most.unwrap_or(0).to_string(),
        (most.unwrap_or(0) * 2).to_string(),
    );
    match (encoder, most.as_str()) {
        // Without it, this one aims at a size. 0 is no limit.
        ("libvpx-vp9", _) => words.extend(["-b:v", &most]),
        (_, "0") => {}
        // What a DVD player accepts at most, over what it can wait for.
        ("mpeg2video", _) => {
            let at_once = (most.parse::<u64>().unwrap_or(0) * 5 / 4).to_string();
            return ["-b:v", &most, "-maxrate", &at_once, "-bufsize", "1835008"]
                .map(str::to_owned)
                .to_vec();
        }
        ("libxvid", _) => return ["-b:v", &most].map(str::to_owned).to_vec(),
        // Over two seconds.
        _ => words.extend(["-maxrate", &most, "-bufsize", &twice]),
    }
    words.into_iter().map(str::to_owned).collect()
}

/// The same for a graphics card: this quality, and never more than these bits per second.
fn of_card(card: &Card, quality: &str, most: Option<u64>) -> Vec<String> {
    let most = most.map(|most| (most.to_string(), (most * 2).to_string()));
    let mut words = match (card.maker, &most) {
        (Maker::Nvidia, _) => vec!["-preset", "p5", "-rc", "vbr", "-cq", quality, "-b:v", "0"],
        // Its constant quality ignores any maximum. So it aims at the maximum, without ever a better
        // quality than this one: a calm video stays small.
        (_, Some((most, _))) => vec!["-rc_mode", "VBR", "-b:v", most, "-qmin", quality],
        (_, None) => vec!["-rc_mode", "CQP", "-global_quality", quality],
    };
    if let Some((most, twice)) = &most {
        words.extend(["-maxrate", most, "-bufsize", twice]);
    }
    match card.maker {
        // Otherwise, a video could not start at the whole images that a use asks for.
        Maker::Nvidia => words.extend(["-forced-idr", "1"]),
        // For its driver, the slower of two ways, which looks better. It means something else for
        // another one.
        Maker::Amd => words.extend(["-compression_level", "5"]),
        Maker::Intel => {}
    }
    if card.maker != Maker::Nvidia {
        // ffmpeg writes the headers of the file before the driver does those of the images, and
        // they can differ: the image is then unreadable, and nobody says it. So the file takes
        // those of the driver.
        words.extend(["-bsf:v", "extract_extradata"]);
    }
    words.into_iter().map(str::to_owned).collect()
}

/// The same for both readings of a video by libx264. A moment can have four times the average,
/// and a calm one never more than it needs: without `-qmin`, it would fill the limit for
/// nothing.
fn two_readings(bits_per_second: u64) -> Vec<String> {
    let most = bits_per_second * 4;
    let words = [
        ("-b:v", bits_per_second),
        ("-maxrate", most),
        ("-bufsize", most * 2),
        ("-qmin", 16),
    ];
    let words = words.into_iter();
    words
        .flat_map(|(option, value)| [option.to_owned(), value.to_string()])
        .collect()
}
