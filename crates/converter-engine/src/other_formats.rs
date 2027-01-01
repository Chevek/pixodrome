//! The table of the formats that the user can ask for after editing, instead of a use or with
//! some: each one is for some devices. To add or to correct one: only here. Which devices read
//! each one, and since when: documentations/recherche-convertisseur.md, "Formats proposés".

use crate::formats::{AV1, H264_SIMPLE, H265, H265_10_BIT, H266, MPEG2, VP9, XVID};
use crate::quality::Level;
use crate::uses::{ANYWHERE, H264_FOR_ALL, STEREO, SoundWish, Use, Wish};

const LARGE: Use = Use {
    // As much as the screens of today show.
    largest: Some((3840, 2160)),
    ..ANYWHERE
};

const fn good(format: &'static crate::Format, most_megabits: u32) -> Wish {
    Wish {
        format,
        level: Level::Good,
        most_megabits: Some(most_megabits),
        options: &[],
    }
}

/// In the order in which they are shown. Their codes and those of [`crate::uses::USES`] are all
/// different, as both can be asked together.
pub static OTHER_FORMATS: [&Use; 9] = [
    // As to share it anywhere: one file is enough for both.
    &Use {
        code: "h264",
        name: "H.264",
        image: H264_FOR_ALL,
        ..ANYWHERE
    },
    &Use {
        code: "h264-simple",
        name: "Simple H.264",
        // 4 in 720p.
        image: good(&H264_SIMPLE, 9),
        largest: Some((1280, 720)),
        most_images_per_second: Some(30),
        sound: SoundWish {
            kilobits: 160,
            ..STEREO
        },
        ..ANYWHERE
    },
    &Use {
        code: "h265",
        name: "H.265",
        // 50 in 4K, as televisions read.
        image: good(&H265, 12),
        ..LARGE
    },
    &Use {
        code: "h265-10-bit",
        name: "H.265 10-bit",
        image: good(&H265_10_BIT, 12),
        ..LARGE
    },
    &Use {
        code: "vp9",
        name: "VP9",
        image: good(&VP9, 10),
        ..LARGE
    },
    &Use {
        code: "av1",
        name: "AV1",
        image: good(&AV1, 10),
        ..LARGE
    },
    &Use {
        code: "h266",
        name: "H.266",
        image: good(&H266, 10),
        ..LARGE
    },
    &Use {
        code: "mpeg2",
        name: "MPEG-2",
        // 6 on the whole screen of a DVD player.
        image: good(&MPEG2, 32),
        screen: DVD,
        most_images_per_second: Some(30),
        ..ANYWHERE
    },
    &Use {
        code: "xvid",
        name: "Xvid",
        // 3 on the same screen.
        image: good(&XVID, 16),
        screen: DVD,
        most_images_per_second: Some(30),
        ..ANYWHERE
    },
];

/// The largest image that it reads.
const DVD: Option<(u64, u64)> = Some((720, 576));
