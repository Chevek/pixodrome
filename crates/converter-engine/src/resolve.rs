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
        "ffv1" if ffv1_pixels(&image.pixels).is_none() => &[Container::Matroska],
        "vp8" => &[Container::Matroska],
        "vp9" if image.bits == 8 => &[Container::Matroska],
        _ => &[],
    }
}

/// It shows nothing of an FFV1 image whose pixels are stored in some ways: those to write
/// instead, with no other loss than transparency. None if it reads these ones.
pub(crate) fn ffv1_pixels(pixels: &str) -> Option<String> {
    let others = match pixels {
        "gbrap10le" | "gbrap12le" | "gbrap14le" => pixels.replacen("gbrap", "gbrp", 1),
        "ya8" => "gray".into(),
        // Almost the same: no other one has as many bits.
        "yuv420p16le" | "yuv422p16le" | "yuv444p16le" => "gbrp16le".into(),
        _ if pixels.starts_with("yuva") && pixels.ends_with("p16le") => "gbrp16le".into(),
        _ => pixels
            .strip_prefix("yuva")
            .map(|rest| format!("yuv{rest}"))?,
    };
    Some(others)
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
