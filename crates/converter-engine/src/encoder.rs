//! Which encoder writes an image after editing, how each one is asked for a quality, and how
//! much of the computer it takes. Only those of the processor for now.

use crate::quality::{Goal, Level};
use crate::{Format, NewImage};

/// The encoder that writes this format.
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
        "mpeg2video" | "libxvid" => cost(0.0, 36.0, 1.0, |processors| processors.min(4)),
        // DNxHR.
        _ if format.deep => cost(0.0, 44.0, 38.0, |processors| processors.min(4)),
        _ => cost(0.0, 44.0, 31.0, |processors| processors.min(4)),
    }
}

/// The arguments of `ffmpeg` that make this encoder run this many tasks at once. Those of an
/// encoder that has its own options, whole: the last ones replace the others.
pub(crate) fn at_once(encoder: &str, tasks: usize) -> [String; 2] {
    let (option, value) = match encoder {
        "libx265" => (
            "-x265-params",
            format!("log-level=error:frame-threads={tasks}"),
        ),
        "libsvtav1" => ("-svtav1-params", format!("lp={tasks}")),
        _ => ("-threads", tasks.to_string()),
    };
    [option.to_owned(), value]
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
pub(crate) fn arguments(encoder: &str, goal: Goal) -> Vec<String> {
    let (level, most) = match goal {
        Goal::Level {
            level,
            most_bits_per_second,
        } => (level, most_bits_per_second),
        Goal::TwoReadings {
            bits_per_second, ..
        } => return two_readings(bits_per_second),
    };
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
