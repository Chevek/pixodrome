//! The table of the formats that the converter writes. To add one: a [`Format`] here. The user
//! chooses it before editing if it is in [`BEFORE_EDITING`], and after editing by a line of
//! [`crate::other_formats`].

use crate::Refusal;
use crate::describe::{Container, Image, Sound};

#[derive(Debug, PartialEq, Eq)]
pub struct Format {
    /// Its name for a program, which never changes.
    pub code: &'static str,
    /// In English, as people know it.
    pub name: &'static str,
    pub(crate) container: Container,
    pub(crate) image: ImageFormat,
    pub(crate) sound: SoundFormat,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ImageFormat {
    /// The one of the processor.
    pub encoder: &'static str,
    /// The other arguments of `ffmpeg` for it.
    pub options: &'static [&'static str],
    /// None if no graphics card is to write it.
    pub card: Option<CardFormat>,
    /// Whether it keeps more than 8 bits per colour, without which HDR is lost.
    pub deep: bool,
    /// Whether it keeps what lets the image behind be seen.
    pub transparent: bool,
    /// The width and the height of the smallest image that it accepts.
    pub smallest: (u64, u64),
    /// The width has to be a multiple of it.
    pub width_step: u64,
    pub rates: Rates,
    pub colours: Colours,
    pub size: ImageSize,
}

/// How the graphics cards write a format.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct CardFormat {
    /// As `ffprobe` names it.
    pub codec: &'static str,
    /// The encoder of those of AMD and of Intel.
    pub vaapi: &'static str,
    /// The one of those of NVIDIA.
    pub nvenc: &'static str,
    /// The other arguments of `ffmpeg` for all of them.
    pub options: &'static [&'static str],
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SoundFormat {
    pub encoder: &'static str,
    /// For a sound of more than 16 bits, if the usual one would lose some.
    pub deep_encoder: Option<&'static str>,
}

/// How many images per second it accepts.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Rates {
    Any,
    /// Only those of films and of televisions.
    Usual,
}

/// How the colours of an ordinary video are coded.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum Colours {
    /// As in HD (BT.709).
    Hd,
    /// As before HD (BT.601): what an old device expects of a small image, whatever the file
    /// says.
    BeforeHd,
    /// As they are: a conversion would lose a little.
    Kept,
}

/// How to know the size of the image before the conversion.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum ImageSize {
    /// The same for each image of the video: this many bytes for 255 blocks of 16 × 16
    /// pixels, as `dnxhddata.c` of FFmpeg does.
    Dnxhr { bytes_for_255_blocks: u64 },
    /// Before editing, the format alone says the quality. In hundredths of a bit for each
    /// pixel, for a video that moves as most do: it depends on what the video shows.
    Around { hundredths_per_pixel: u64 },
    /// Nothing is lost: this part of the size without any compression, in %. It depends on
    /// what the video shows.
    Lossless { percent: u64 },
    /// It depends on what the video shows, and on the quality that is asked
    /// (`crate::quality`).
    Varies,
}

/// Those that the user can choose before editing, in the order in which they are shown. The
/// first one becomes [`DNXHR_HQX`], and the second too, for a video that needs it.
pub static BEFORE_EDITING: [&Format; 8] = [
    &DNXHR_HQ,
    &DNXHR_SQ,
    &PRORES_422_HQ,
    &PRORES_4444,
    &CINEFORM,
    &FFV1,
    &APV,
    &AV1_FOR_EDITING,
];

/// What most of them have in common: to be changed by each one.
const USUAL: ImageFormat = ImageFormat {
    encoder: "",
    options: &[],
    card: None,
    deep: false,
    transparent: false,
    smallest: (2, 2),
    width_step: 1,
    rates: Rates::Any,
    colours: Colours::Hd,
    size: ImageSize::Varies,
};

/// DNxHR HQ: what is made for DaVinci Resolve unless the user chooses otherwise.
pub static DNXHR_HQ: Format = dnxhr(
    "dnxhr-hq",
    "DNxHR HQ",
    &["-profile:v", "dnxhr_hq", "-pix_fmt", "yuv422p"],
    false,
    28_672,
);

/// The same for more than 8 bits per colour, which the others would lose.
pub static DNXHR_HQX: Format = dnxhr(
    "dnxhr-hqx",
    "DNxHR HQX",
    &["-profile:v", "dnxhr_hqx", "-pix_fmt", "yuv422p10le"],
    true,
    28_672,
);

/// Lighter than HQ, with a little less quality.
pub static DNXHR_SQ: Format = dnxhr(
    "dnxhr-sq",
    "DNxHR SQ",
    &["-profile:v", "dnxhr_sq", "-pix_fmt", "yuv422p"],
    false,
    18_944,
);

/// The one of Final Cut Pro, for an exchange with a Mac.
pub static PRORES_422_HQ: Format = Format {
    code: "prores-422-hq",
    name: "ProRes 422 HQ",
    container: Container::Mov,
    image: ImageFormat {
        encoder: "prores_ks",
        options: &["-profile:v", "3", "-pix_fmt", "yuv422p10le"],
        deep: true,
        size: ImageSize::Around {
            hundredths_per_pixel: 370,
        },
        ..USUAL
    },
    sound: PCM,
};

/// It keeps transparency.
pub static PRORES_4444: Format = Format {
    code: "prores-4444",
    name: "ProRes 4444",
    container: Container::Mov,
    image: ImageFormat {
        encoder: "prores_ks",
        options: &["-profile:v", "4", "-pix_fmt", "yuva444p10le"],
        deep: true,
        transparent: true,
        size: ImageSize::Around {
            hundredths_per_pixel: 650,
        },
        ..USUAL
    },
    sound: PCM,
};

/// The one of GoPro.
pub static CINEFORM: Format = Format {
    code: "cineform",
    name: "CineForm",
    container: Container::Mov,
    image: ImageFormat {
        encoder: "cfhd",
        options: &["-pix_fmt", "yuv422p10le"],
        deep: true,
        // As `cfhdenc.c` of FFmpeg checks.
        smallest: (32, 32),
        width_step: 16,
        size: ImageSize::Around {
            hundredths_per_pixel: 600,
        },
        ..USUAL
    },
    sound: PCM,
};

/// Nothing is lost.
pub static FFV1: Format = Format {
    code: "ffv1",
    name: "FFV1",
    container: Container::Matroska,
    image: ImageFormat {
        encoder: "ffv1",
        // In the pixels of the original, if DaVinci Resolve reads them: `NewImage::pixels`.
        // Each image in parts that are read at once.
        options: &["-level", "3", "-slices", "24", "-g", "1"],
        deep: true,
        // It could be kept, but DaVinci Resolve does not read most of these images.
        colours: Colours::Kept,
        size: ImageSize::Lossless { percent: 45 },
        ..USUAL
    },
    sound: PCM,
};

/// The one of Samsung, the most recent.
pub static APV: Format = Format {
    code: "apv",
    name: "APV",
    container: Container::Mov,
    image: ImageFormat {
        encoder: "liboapv",
        options: &["-qp", "22", "-pix_fmt", "yuv422p10le"],
        deep: true,
        size: ImageSize::Around {
            hundredths_per_pixel: 350,
        },
        ..USUAL
    },
    sound: PCM,
};

/// A small file, in high quality.
pub static AV1_FOR_EDITING: Format = Format {
    container: Container::Matroska,
    sound: PCM,
    ..AV1_10_BIT
};

/// What almost everything plays.
pub static H264: Format = Format {
    code: "h264",
    name: "H.264",
    container: Container::Mp4,
    image: ImageFormat {
        encoder: "libx264",
        options: &["-pix_fmt", "yuv420p"],
        card: Some(CardFormat {
            codec: "h264",
            vaapi: "h264_vaapi",
            nvenc: "h264_nvenc",
            options: &[],
        }),
        ..USUAL
    },
    sound: AAC,
};

/// With only what the first phones read of it.
pub static H264_SIMPLE: Format = Format {
    code: "h264-simple",
    name: "Simple H.264",
    container: Container::Mp4,
    image: ImageFormat {
        encoder: "libx264",
        options: &[
            "-pix_fmt",
            "yuv420p",
            "-profile:v",
            "baseline",
            "-level",
            "3.1",
        ],
        ..USUAL
    },
    sound: AAC,
};

/// Smaller than H.264 for the same quality.
pub static H265: Format = Format {
    code: "h265",
    name: "H.265",
    container: Container::Mp4,
    image: ImageFormat {
        encoder: "libx265",
        options: &["-pix_fmt", "yuv420p", "-tag:v", "hvc1"],
        card: Some(H265_BY_CARD),
        smallest: (16, 16),
        ..USUAL
    },
    sound: AAC,
};

/// With 10 bits per colour: it keeps HDR.
pub static H265_10_BIT: Format = Format {
    code: "h265-10-bit",
    name: "H.265 10-bit",
    container: Container::Mp4,
    image: ImageFormat {
        encoder: "libx265",
        // The devices of Apple want this tag.
        options: &["-pix_fmt", "yuv420p10le", "-tag:v", "hvc1"],
        card: Some(H265_BY_CARD),
        deep: true,
        smallest: (16, 16),
        ..USUAL
    },
    sound: AAC,
};

const H265_BY_CARD: CardFormat = CardFormat {
    codec: "hevc",
    vaapi: "hevc_vaapi",
    nvenc: "hevc_nvenc",
    options: &["-tag:v", "hvc1"],
};

/// Smaller than H.265, with 10 bits per colour.
pub static AV1: Format = AV1_10_BIT;

const AV1_10_BIT: Format = Format {
    code: "av1",
    name: "AV1",
    container: Container::Mp4,
    image: ImageFormat {
        encoder: "libsvtav1",
        options: &["-preset", "8", "-pix_fmt", "yuv420p10le"],
        card: Some(CardFormat {
            codec: "av1",
            vaapi: "av1_vaapi",
            nvenc: "av1_nvenc",
            options: &[],
        }),
        deep: true,
        smallest: (64, 64),
        ..USUAL
    },
    sound: AAC,
};

/// The smallest files, and the slowest to make.
pub static H266: Format = Format {
    code: "h266",
    name: "H.266",
    container: Container::Mp4,
    image: ImageFormat {
        encoder: "libvvenc",
        options: &[
            "-preset",
            "faster",
            "-pix_fmt",
            "yuv420p10le",
            // Without it, ffmpeg can forget the last images, or all of them, and say nothing.
            "-vvenc-params",
            "maxparallelframes=0",
        ],
        deep: true,
        smallest: (64, 64),
        ..USUAL
    },
    sound: AAC,
};

/// The one of DVD, in a mere file.
pub static MPEG2: Format = Format {
    code: "mpeg2",
    name: "MPEG-2",
    container: Container::Mpeg,
    image: ImageFormat {
        encoder: "mpeg2video",
        options: &["-pix_fmt", "yuv420p", "-bf", "2", "-g", "15"],
        smallest: (16, 16),
        rates: Rates::Usual,
        colours: Colours::BeforeHd,
        ..USUAL
    },
    sound: SoundFormat {
        encoder: "mp2",
        deep_encoder: None,
    },
};

/// What "DivX" players read.
pub static XVID: Format = Format {
    code: "xvid",
    name: "Xvid",
    container: Container::Avi,
    image: ImageFormat {
        encoder: "libxvid",
        options: &["-pix_fmt", "yuv420p"],
        smallest: (16, 16),
        colours: Colours::BeforeHd,
        ..USUAL
    },
    sound: SoundFormat {
        encoder: "libmp3lame",
        deep_encoder: None,
    },
};

/// For a web page.
pub static VP9: Format = Format {
    code: "vp9",
    name: "VP9",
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
        ..USUAL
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
    name: &'static str,
    options: &'static [&'static str],
    deep: bool,
    size: u64,
) -> Format {
    Format {
        code,
        name,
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
            ..USUAL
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
        let step = self.image.width_step;
        if !size.0.is_multiple_of(step) {
            return Err(Refusal::WidthNotAccepted {
                format: self,
                width: size.0,
                step,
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
