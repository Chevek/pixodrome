//! Which encoder writes an image after editing, how each one is asked for a quality, and how
//! much of the computer it takes. Only those of the processor for now.

use std::thread;

use crate::Format;
use crate::quality::{Goal, Level};

/// The encoder that writes this format.
pub(crate) fn choose(format: &Format) -> &'static str {
    format.image.encoder
}

/// Each thread keeps whole images in memory: without a limit, a 4K video asks for more than a
/// computer with 8 GB has, if its processor has many cores
/// (documentations/recherche-convertisseur.md, "Mémoire"). Reading is never what takes time.
pub(crate) const THREADS_TO_READ: &str = "4";

/// For the same reason, how many threads write the image. None if this encoder is reasonable
/// by itself.
pub(crate) fn threads(encoder: &str) -> Option<usize> {
    match encoder {
        // More of them are not faster.
        "dnxhd" | "cfhd" => Some(4),
        "prores_ks" => Some(8),
        "libx264" => {
            let cores = thread::available_parallelism().map_or(4, usize::from);
            // What it takes by itself, until it would be too much.
            Some((cores * 3 / 2).clamp(1, 16))
        }
        _ => None,
    }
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
