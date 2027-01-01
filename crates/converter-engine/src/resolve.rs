//! What the free version of DaVinci Resolve reads on Linux. Only what was measured
//! (documentations/recherche-logiciels.md, "DaVinci Resolve"): a sound that it does not read is
//! silent without any error, so a doubt is settled by converting.

use crate::describe::{Container, Image};

/// The containers in which it reads this image, the one to write first. None if it reads it
/// nowhere.
pub(crate) fn containers(image: &Image) -> &'static [Container] {
    match image.codec.as_str() {
        "dnxhd" => &[Container::Mov, Container::Mxf],
        "apv" | "cfhd" | "mjpeg" | "mpeg2video" | "mpeg4" | "png" | "prores" => &[Container::Mov],
        "av1" => &[Container::Matroska, Container::Mov],
        "ffv1" if reads_ffv1(&image.pixels) => &[Container::Matroska],
        "vp8" => &[Container::Matroska],
        "vp9" if image.bits == 8 => &[Container::Matroska],
        _ => &[],
    }
}

/// Of an FFV1 image, it shows nothing if the pixels are stored in some ways: with transparency,
/// except a few, or in 16 bits.
fn reads_ffv1(pixels: &str) -> bool {
    let sixteen_bits = pixels.starts_with("yuv") && pixels.contains("p16");
    let transparent = pixels.starts_with("yuva") || pixels.starts_with("gbrap");
    !sixteen_bits && (!transparent || pixels.starts_with("gbrap16"))
}

/// How to store the pixels of an FFV1 image so that it reads them, with no other loss than
/// transparency. None to keep them as they are.
pub(crate) fn ffv1_pixels(pixels: &str) -> Option<String> {
    let starts = |names: &[&str]| names.iter().any(|name| pixels.starts_with(name));
    if pixels.starts_with("yuv") && pixels.contains("p16")
        || starts(&["rgba64", "bgra64", "gbrap16"])
    {
        // For the first ones, almost the same: no other one has as many bits.
        return Some("gbrp16le".into());
    }
    if starts(&["rgba", "bgra", "argb", "abgr"]) {
        return Some("bgr0".into());
    }
    let opaque = |name: &str, other: &str| {
        let rest = pixels.strip_prefix(name)?;
        Some(format!("{other}{rest}"))
    };
    opaque("yuva", "yuv").or_else(|| opaque("gbrap", "gbrp"))
}

pub(crate) fn reads_sound(codec: &str, container: Container) -> bool {
    match container {
        Container::Mov => matches!(
            codec,
            "alac" | "mp3" | "pcm_f32le" | "pcm_s16le" | "pcm_s24le"
        ),
        Container::Matroska => matches!(codec, "flac" | "pcm_s16le" | "pcm_s24le"),
        Container::Mxf => codec == "pcm_s16le",
        Container::Mp4 | Container::Webm | Container::Mpeg | Container::Avi => false,
    }
}
