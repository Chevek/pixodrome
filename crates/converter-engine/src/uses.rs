//! The table of the uses of a video after editing. To add or to correct one: only here. Where
//! each setting comes from: documentations/recherche-convertisseur.md, "Après le montage, par
//! usage".

use crate::Format;
use crate::formats::{H264, H265_10_BIT, VP9};
use crate::quality::Level;

/// What the user wants to do with a finished video.
#[derive(Debug, PartialEq)]
pub struct Use {
    /// Its name for a program, which never changes.
    pub code: &'static str,
    /// In English, as the name of the new file says it.
    pub name: &'static str,
    /// The largest file that the service accepts, unless the user says another one.
    pub size_limit: Option<Limit>,
    /// The parts of H.264 that it plays, as `ffprobe` names them: an image that the limit would
    /// spoil is then copied, if it is small enough.
    pub(crate) copied_profiles: &'static [&'static str],
    pub(crate) image: Wish,
    /// For an image larger than 1080p, if it needs something else.
    pub(crate) above_1080p: Option<Wish>,
    /// Its longer side, then the other: a larger image is reduced. A smaller one stays as it
    /// is.
    pub(crate) largest: Option<(u64, u64)>,
    /// The width and the height of a screen that does not turn, if it is smaller.
    pub(crate) screen: Option<(u64, u64)>,
    /// A faster video loses one image out of two.
    pub(crate) most_images_per_second: Option<u32>,
    pub(crate) sound: SoundWish,
    /// Whether a graphics card converts it unless the user chooses: often faster, but the processor
    /// gives a better image for the same size.
    pub(crate) by_card: bool,
    /// Whether the file says all that the video says of itself, such as where it was filmed.
    pub(crate) keeps_details: bool,
}

/// The largest file that a service accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limit {
    pub bytes: u64,
    /// The day when the page of the service was read, such as `2027-01-01`. None for a limit
    /// that the user gives.
    pub checked: Option<&'static str>,
}

/// Counted in millions of bytes even if the service may mean MiB, which are larger.
const fn megabytes(number: u64, checked: &'static str) -> Option<Limit> {
    Some(Limit {
        bytes: number * 1_000_000,
        checked: Some(checked),
    })
}

#[derive(Debug, PartialEq)]
pub(crate) struct Wish {
    pub format: &'static Format,
    pub level: Level,
    /// For a second of 1080p: see [`crate::quality::Goal`].
    pub most_megabits: Option<u32>,
    /// Other arguments of `ffmpeg`, which every encoder of this codec understands.
    pub options: &'static [&'static str],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct SoundWish {
    /// In thousands of bits per second.
    pub kilobits: u64,
    pub most_channels: u64,
    /// Only the first sound: most players and services ignore the others.
    pub only_first: bool,
}

impl Use {
    /// That of the user, if there is one among these.
    pub(crate) fn limit(&'static self, chosen: &[(&'static Use, u64)]) -> Option<Limit> {
        let mine = chosen.iter().rfind(|(usage, _)| *usage == self);
        let mine = mine.map(|(_, bytes)| Limit {
            bytes: *bytes,
            checked: None,
        });
        mine.or(self.size_limit)
    }
}

pub(crate) const H264_FOR_ALL: Wish = Wish {
    format: &H264,
    level: Level::Good,
    // What the oldest 1080p televisions read.
    most_megabits: Some(20),
    options: &[],
};

pub(crate) const STEREO: SoundWish = SoundWish {
    kilobits: 192,
    most_channels: 2,
    only_first: true,
};

pub(crate) const ANYWHERE: Use = Use {
    code: "share-anywhere",
    name: "Share Anywhere",
    size_limit: None,
    copied_profiles: &["Constrained Baseline", "Baseline", "Main", "High"],
    image: H264_FOR_ALL,
    above_1080p: None,
    largest: Some((1920, 1080)),
    screen: None,
    most_images_per_second: Some(60),
    sound: STEREO,
    by_card: true,
    keeps_details: false,
};

/// What almost everything plays: for a user who does not choose.
pub static DEFAULT: &Use = &ANYWHERE;

/// In the order in which they are shown.
pub static USES: [&Use; 8] = [
    &ANYWHERE,
    &Use {
        code: "youtube",
        name: "YouTube",
        size_limit: None,
        copied_profiles: &[],
        image: Wish {
            format: &H264,
            level: Level::High,
            // At least twice what YouTube recommends, as it converts the video again.
            most_megabits: Some(30),
            // What it recommends: a whole image each half second, and two images between
            // those that the others depend on.
            options: &["-bf", "2", "-force_key_frames", "expr:gte(t,n_forced*0.5)"],
        },
        above_1080p: None,
        largest: None,
        screen: None,
        most_images_per_second: Some(60),
        sound: SoundWish {
            kilobits: 384,
            ..STEREO
        },
        by_card: true,
        keeps_details: false,
    },
    &Use {
        code: "tiktok-instagram",
        name: "TikTok and Instagram",
        ..ANYWHERE
    },
    &Use {
        code: "whatsapp",
        name: "WhatsApp",
        size_limit: megabytes(64, "2027-01-01"),
        // The only one that never has the images that WhatsApp on Android does not read.
        copied_profiles: &["Constrained Baseline"],
        image: Wish {
            // WhatsApp on Android does not read all of H.264.
            options: &["-profile:v", "main", "-bf", "0"],
            ..H264_FOR_ALL
        },
        largest: Some((1280, 720)),
        by_card: false,
        ..ANYWHERE
    },
    &Use {
        code: "discord",
        name: "Discord",
        size_limit: megabytes(20, "2027-01-01"),
        by_card: false,
        ..ANYWHERE
    },
    &Use {
        code: "tv",
        name: "TV",
        above_1080p: Some(Wish {
            format: &H265_10_BIT,
            level: Level::Good,
            // 50 in 4K.
            most_megabits: Some(12),
            options: &[],
        }),
        largest: Some((3840, 2160)),
        ..ANYWHERE
    },
    &Use {
        code: "website",
        name: "Website",
        image: Wish {
            format: &VP9,
            level: Level::Good,
            most_megabits: Some(10),
            options: &[],
        },
        ..ANYWHERE
    },
    &Use {
        code: "copy",
        name: "Copy",
        size_limit: None,
        copied_profiles: &[],
        image: Wish {
            format: &H265_10_BIT,
            level: Level::High,
            most_megabits: None,
            options: &[],
        },
        above_1080p: None,
        largest: None,
        screen: None,
        most_images_per_second: None,
        sound: SoundWish {
            kilobits: 320,
            most_channels: 6,
            only_first: false,
        },
        by_card: false,
        // Only for the user.
        keeps_details: true,
    },
];
