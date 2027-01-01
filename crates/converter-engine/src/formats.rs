//! The table of the formats that the converter writes. To add one: a [`Format`] here, with its
//! name in each interface.

use crate::describe::{Image, Sound};

#[derive(Debug, PartialEq, Eq)]
pub struct Format {
    /// Its name for a program, which never changes.
    pub code: &'static str,
    /// The name of the container for `ffmpeg`.
    pub(crate) container: &'static str,
    pub(crate) extension: &'static str,
    pub(crate) image: ImageFormat,
    pub(crate) sound: SoundFormat,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ImageFormat {
    pub encoder: &'static str,
    /// The other arguments of `ffmpeg`.
    pub options: &'static [&'static str],
    pub size: ImageSize,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SoundFormat {
    pub encoder: &'static str,
    pub size: SoundSize,
}

/// How to know the size of the image before the conversion.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ImageSize {
    /// The same for each image of the video: this many bytes for 255 blocks of 16 × 16
    /// pixels, as `dnxhddata.c` of FFmpeg does.
    Dnxhr { bytes_for_255_blocks: u64 },
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum SoundSize {
    /// Not compressed.
    Pcm { bytes_per_sample: u64 },
}

/// DNxHR HQ: what is made for DaVinci Resolve unless the user chooses otherwise.
pub static DNXHR_HQ: Format = Format {
    code: "dnxhr-hq",
    container: "mov",
    extension: "mov",
    image: ImageFormat {
        encoder: "dnxhd",
        options: &["-profile:v", "dnxhr_hq", "-pix_fmt", "yuv422p"],
        size: ImageSize::Dnxhr {
            bytes_for_255_blocks: 28_672,
        },
    },
    sound: PCM,
};

const PCM: SoundFormat = SoundFormat {
    encoder: "pcm_s16le",
    size: SoundSize::Pcm {
        bytes_per_sample: 2,
    },
};

impl ImageSize {
    pub(crate) fn bytes(&self, image: &Image, seconds: f64) -> u64 {
        match self {
            Self::Dnxhr {
                bytes_for_255_blocks,
            } => {
                let blocks = image.width.div_ceil(16) * image.height.div_ceil(16);
                let one = blocks * bytes_for_255_blocks / 255;
                let one = ((one + 2048) / 4096 * 4096).max(8192);
                one.saturating_mul((seconds * image.per_second).ceil() as u64)
            }
        }
    }
}

impl SoundSize {
    pub(crate) fn bytes(&self, sound: &Sound, seconds: f64) -> u64 {
        match self {
            Self::Pcm { bytes_per_sample } => {
                let rate = bytes_per_sample * sound.channels * sound.samples_per_second;
                (seconds * rate as f64).ceil() as u64
            }
        }
    }
}
