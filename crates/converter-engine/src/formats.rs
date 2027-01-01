//! The table of the formats that the converter writes. To add one: a [`Format`] here, with its
//! name in each interface.

use crate::describe::{Container, Image, Sound};

#[derive(Debug, PartialEq, Eq)]
pub struct Format {
    /// Its name for a program, which never changes.
    pub code: &'static str,
    pub(crate) container: Container,
    pub(crate) image: ImageFormat,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ImageFormat {
    pub encoder: &'static str,
    /// The other arguments of `ffmpeg`.
    pub options: &'static [&'static str],
    /// The width and the height of the smallest image that it accepts.
    pub smallest: (u64, u64),
    pub size: ImageSize,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SoundFormat {
    pub encoder: &'static str,
    /// For a sound of more than 16 bits, if the usual one would lose some.
    pub deep_encoder: Option<&'static str>,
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
    Pcm,
}

/// DNxHR HQ: what is made for DaVinci Resolve unless the user chooses otherwise.
pub static DNXHR_HQ: Format = dnxhr(
    "dnxhr-hq",
    &["-profile:v", "dnxhr_hq", "-pix_fmt", "yuv422p"],
    28_672,
);

/// The same for more than 8 bits per colour, which the others would lose.
pub static DNXHR_HQX: Format = dnxhr(
    "dnxhr-hqx",
    &["-profile:v", "dnxhr_hqx", "-pix_fmt", "yuv422p10le"],
    28_672,
);

/// Lighter than HQ, with a little less quality.
pub static DNXHR_SQ: Format = dnxhr(
    "dnxhr-sq",
    &["-profile:v", "dnxhr_sq", "-pix_fmt", "yuv422p"],
    18_944,
);

pub(crate) static PCM: SoundFormat = SoundFormat {
    encoder: "pcm_s16le",
    deep_encoder: Some("pcm_s24le"),
    size: SoundSize::Pcm,
};

const fn dnxhr(code: &'static str, options: &'static [&'static str], size: u64) -> Format {
    Format {
        code,
        container: Container::Mov,
        image: ImageFormat {
            encoder: "dnxhd",
            options,
            // As `dnxhdenc.c` of FFmpeg checks.
            smallest: (256, 120),
            size: ImageSize::Dnxhr {
                bytes_for_255_blocks: size,
            },
        },
    }
}

impl SoundFormat {
    pub(crate) fn encoder_for(&self, sound: &Sound) -> &'static str {
        match self.deep_encoder {
            Some(deep) if sound.bits > 16 => deep,
            _ => self.encoder,
        }
    }
}

impl ImageSize {
    pub(crate) fn bytes(&self, image: &Image, seconds: f64) -> u64 {
        match self {
            Self::Dnxhr {
                bytes_for_255_blocks,
            } => {
                let blocks = image.width.div_ceil(16) * image.height.div_ceil(16);
                let one = blocks * bytes_for_255_blocks / 255;
                let one = ((one + 2048) / 4096 * 4096).max(8192);
                one.saturating_mul((seconds * image.per_second.per_second()).ceil() as u64)
            }
        }
    }
}

impl SoundSize {
    pub(crate) fn bytes(&self, sound: &Sound, seconds: f64) -> u64 {
        match self {
            Self::Pcm => {
                let bytes_per_sample = u64::from(sound.bits.div_ceil(8).max(2));
                let rate = bytes_per_sample * sound.channels * sound.samples_per_second;
                (seconds * rate as f64).ceil() as u64
            }
        }
    }
}
