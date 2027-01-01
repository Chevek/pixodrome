//! How good an image is asked to be after editing, and the size that follows.

use crate::encoder;

/// Before editing, the format alone says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Level {
    /// No difference is seen while the video plays.
    Good,
    /// For a video that is converted again later, as a service does.
    High,
}

/// What is asked for an image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Goal {
    /// The same quality from the start to the end: only what the video shows decides the size.
    Level {
        level: Level,
        /// Never more, even where it shows too much for this quality: a device or a service
        /// could refuse it.
        most_bits_per_second: Option<u64>,
    },
    /// So many bits in all, given to each moment as the first reading of the video found that
    /// it needs them.
    TwoReadings { level: Level, bits_per_second: u64 },
}

impl Goal {
    /// `most_megabits` is for a second of 1080p: a larger image has more of them.
    pub fn level(level: Level, most_megabits: Option<u32>, pixels: u64) -> Self {
        let most = |megabits: u32| u64::from(megabits) * 1_000_000 * pixels / (1920 * 1080);
        Self::Level {
            level,
            most_bits_per_second: most_megabits.map(most),
        }
    }

    /// In bits per second.
    pub fn most(self) -> Option<u64> {
        match self {
            Self::Level {
                most_bits_per_second,
                ..
            } => most_bits_per_second,
            Self::TwoReadings {
                bits_per_second, ..
            } => Some(bits_per_second),
        }
    }

    pub fn with_most(self, bits_per_second: u64) -> Self {
        match self {
            Self::Level { level, .. } => Self::Level {
                level,
                most_bits_per_second: Some(bits_per_second),
            },
            Self::TwoReadings { level, .. } => Self::TwoReadings {
                level,
                bits_per_second,
            },
        }
    }

    /// The size of the image that this encoder writes, in bytes. An estimate, for a video that
    /// moves as most do: a calm one is several times smaller, and a busy one can be three times
    /// larger (documentations/recherche-convertisseur.md, "Tailles et durées").
    pub fn bytes(self, encoder: &str, pixels_per_second: f64, seconds: f64) -> u64 {
        let (Self::Level { level, .. } | Self::TwoReadings { level, .. }) = self;
        let usual = encoder::bits_per_pixel(encoder, level) * pixels_per_second;
        let most = self.most().map_or(f64::INFINITY, |most| most as f64);
        (usual.min(most) * seconds / 8.0).ceil() as u64
    }
}
