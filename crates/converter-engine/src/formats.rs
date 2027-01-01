//! The table of the formats that the converter writes. To add one: a [`Format`] here, with its
//! name in each interface.

use crate::Refusal;
use crate::describe::{Container, Image, Sound};

#[derive(Debug, PartialEq, Eq)]
pub struct Format {
    /// Its name for a program, which never changes.
    pub code: &'static str,
    pub(crate) container: Container,
    pub(crate) image: ImageFormat,
    pub(crate) sound: SoundFormat,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ImageFormat {
    /// The one of the processor.
    pub encoder: &'static str,
    /// The other arguments of `ffmpeg`.
    pub options: &'static [&'static str],
    /// Whether it keeps more than 8 bits per colour, without which HDR is lost.
    pub deep: bool,
    /// The width and the height of the smallest image that it accepts.
    pub smallest: (u64, u64),
    pub size: ImageSize,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SoundFormat {
    pub encoder: &'static str,
    /// For a sound of more than 16 bits, if the usual one would lose some.
    pub deep_encoder: Option<&'static str>,
}

/// How to know the size of the image before the conversion.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ImageSize {
    /// The same for each image of the video: this many bytes for 255 blocks of 16 × 16
    /// pixels, as `dnxhddata.c` of FFmpeg does.
    Dnxhr { bytes_for_255_blocks: u64 },
    /// It depends on what the video shows, and on the quality that is asked
    /// (`crate::quality`).
    Varies,
}

/// DNxHR HQ: what is made for DaVinci Resolve unless the user chooses otherwise.
pub static DNXHR_HQ: Format = dnxhr(
    "dnxhr-hq",
    &["-profile:v", "dnxhr_hq", "-pix_fmt", "yuv422p"],
    false,
    28_672,
);

/// The same for more than 8 bits per colour, which the others would lose.
pub static DNXHR_HQX: Format = dnxhr(
    "dnxhr-hqx",
    &["-profile:v", "dnxhr_hqx", "-pix_fmt", "yuv422p10le"],
    true,
    28_672,
);

/// Lighter than HQ, with a little less quality.
pub static DNXHR_SQ: Format = dnxhr(
    "dnxhr-sq",
    &["-profile:v", "dnxhr_sq", "-pix_fmt", "yuv422p"],
    false,
    18_944,
);

/// What almost everything plays.
pub static H264: Format = Format {
    code: "h264",
    container: Container::Mp4,
    image: ImageFormat {
        encoder: "libx264",
        options: &["-pix_fmt", "yuv420p"],
        deep: false,
        smallest: (2, 2),
        size: ImageSize::Varies,
    },
    sound: AAC,
};

/// With 10 bits per colour: it keeps HDR.
pub static H265_10_BIT: Format = Format {
    code: "h265-10-bit",
    container: Container::Mp4,
    image: ImageFormat {
        encoder: "libx265",
        // The devices of Apple want this tag. libx265 has its own messages.
        options: &[
            "-pix_fmt",
            "yuv420p10le",
            "-tag:v",
            "hvc1",
            "-x265-params",
            // Not more images at once: see `crate::encoder::threads`.
            "log-level=error:frame-threads=3",
        ],
        deep: true,
        smallest: (16, 16),
        size: ImageSize::Varies,
    },
    sound: AAC,
};

/// For a web page.
pub static VP9: Format = Format {
    code: "vp9",
    container: Container::Webm,
    image: ImageFormat {
        encoder: "libvpx-vp9",
        // On several processors at once: it is slow.
        options: &[
            "-pix_fmt",
            "yuv420p",
            "-row-mt",
            "1",
            "-tile-columns",
            "2",
            "-cpu-used",
            "3",
        ],
        deep: false,
        smallest: (2, 2),
        size: ImageSize::Varies,
    },
    sound: SoundFormat {
        encoder: "libopus",
        deep_encoder: None,
    },
};

pub(crate) const PCM: SoundFormat = SoundFormat {
    encoder: "pcm_s16le",
    deep_encoder: Some("pcm_s24le"),
};

const AAC: SoundFormat = SoundFormat {
    encoder: "aac",
    deep_encoder: None,
};

const fn dnxhr(
    code: &'static str,
    options: &'static [&'static str],
    deep: bool,
    size: u64,
) -> Format {
    Format {
        code,
        container: Container::Mov,
        image: ImageFormat {
            encoder: "dnxhd",
            options,
            deep,
            // As `dnxhdenc.c` of FFmpeg checks.
            smallest: (256, 120),
            size: ImageSize::Dnxhr {
                bytes_for_255_blocks: size,
            },
        },
        sound: PCM,
    }
}

impl Format {
    /// Whether it accepts an image of this size, whatever the `ffmpeg`.
    pub(crate) fn check(&'static self, size: (u64, u64)) -> Result<(), Refusal> {
        let smallest = self.image.smallest;
        if size.0 < smallest.0 || size.1 < smallest.1 {
            return Err(Refusal::ImageTooSmall {
                format: self,
                size,
                smallest,
            });
        }
        Ok(())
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

/// In bytes, for a whole video whose images all have the same size.
pub(crate) fn dnxhr_bytes(bytes_for_255_blocks: u64, image: &Image, seconds: f64) -> u64 {
    let blocks = image.width.div_ceil(16) * image.height.div_ceil(16);
    let one = blocks * bytes_for_255_blocks / 255;
    let one = ((one + 2048) / 4096 * 4096).max(8192);
    one.saturating_mul((seconds * image.per_second.per_second()).ceil() as u64)
}

/// In bytes: it is not compressed.
pub(crate) fn pcm_bytes(sound: &Sound, seconds: f64) -> u64 {
    let bytes_per_sample = u64::from(sound.bits.div_ceil(8).max(2));
    let rate = bytes_per_sample * sound.channels * sound.samples_per_second;
    (seconds * rate as f64).ceil() as u64
}
