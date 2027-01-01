//! What a video needs before it is edited: a file that DaVinci Resolve reads, made by
//! converting as little as possible.

use crate::decide::NewImage;
use crate::describe::{Container, Sound};
use crate::formats::{DNXHR_HQ, DNXHR_HQX, DNXHR_SQ, PCM, pcm_bytes};
use crate::tools::Codecs;
use crate::uses::SoundWish;
use crate::{Format, Refusal, Video, resolve};

/// How good the image is when it has to be converted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Quality {
    High,
    /// A smaller file, with a little less quality.
    Lighter,
}

/// Why the image cannot be copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageReason {
    /// DaVinci Resolve is not known to read its codec.
    Codec,
    /// Its images are irregular.
    Irregular,
    /// The file only says that it has to be turned.
    Turned,
    /// An old file, such as an `.avi`, which can hold two images in one: a copy would show
    /// them out of order.
    OldFile,
    /// The user chose this format, whether DaVinci Resolve reads the video or not.
    Chosen,
}

/// A sound that the new file has.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptSound {
    pub sound: Sound,
    /// What converts it. None if it is copied.
    pub encoder: Option<&'static str>,
    /// Before editing, whether DaVinci Resolve would not read a copy of it in the new file: it would
    /// be silent, without any error.
    pub unread: bool,
    /// What a use asks for. None before editing.
    pub(crate) wish: Option<SoundWish>,
}

impl KeptSound {
    /// How many channels it has in the new file.
    pub fn channels(&self) -> u64 {
        let most = self.wish.map_or(u64::MAX, |wish| wish.most_channels);
        self.sound.channels.min(most)
    }

    /// Its size in bytes if it is converted.
    pub(crate) fn bytes(&self, seconds: f64) -> u64 {
        match self.wish {
            Some(wish) => (wish.kilobits as f64 * 125.0 * seconds).ceil() as u64,
            None => pcm_bytes(&self.sound, seconds),
        }
    }
}

/// What is done with what a video contains.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Plan {
    /// Whether DaVinci Resolve already reads all that can be kept.
    pub already_read: bool,
    /// None if the image is copied.
    pub image: Option<NewImage>,
    pub sounds: Vec<KeptSound>,
    pub left_out: Vec<Sound>,
    pub container: Container,
}

/// In this format if the user chose one: all is then converted. Otherwise, only what has to be.
pub(crate) fn plan(
    video: &Video,
    quality: Quality,
    chosen: Option<&'static Format>,
    codecs: &Codecs,
) -> Result<Plan, Refusal> {
    let containers = resolve::containers(&video.image);
    let reason = match &video.image {
        _ if chosen.is_some() => Some(ImageReason::Chosen),
        _ if containers.is_empty() => Some(ImageReason::Codec),
        image if image.irregular => Some(ImageReason::Irregular),
        image if image.turned => Some(ImageReason::Turned),
        image if image.codec == "mpeg4" && video.container.is_none() => Some(ImageReason::OldFile),
        _ => None,
    };
    let format = match chosen {
        Some(format) => for_colours(video, format),
        None => format(video, quality),
    };
    let image = reason.map(|reason| NewImage::before_editing(video, format, reason));
    if let Some(NewImage { format, .. }) = &image {
        format.check(video.image.upright())?;
        codecs.check(&video.image.codec, format.image.encoder)?;
    }
    let container = match &image {
        Some(new) => new.format.container,
        None => containers[0],
    };

    // Nothing can be done for a sound that neither ffmpeg nor DaVinci Resolve reads.
    let here = video.container.filter(|here| containers.contains(here));
    let read_here =
        |sound: &Sound| here.is_some_and(|here| resolve::reads_sound(&sound.codec, here));
    let (known, left_out): (Vec<_>, Vec<_>) = video.sounds.iter().cloned().partition(|sound| {
        read_here(sound)
            || resolve::reads_sound(&sound.codec, container)
            || codecs.can_read(&sound.codec)
    });
    if let (true, Some(sound)) = (known.is_empty(), left_out.first()) {
        return Err(codecs.cannot_read(&sound.codec));
    }
    let already_read = image.is_none() && here.is_some() && known.iter().all(read_here);
    let mut sounds = Vec::new();
    for sound in known {
        // A format that is chosen goes with PCM.
        let read = already_read || resolve::reads_sound(&sound.codec, container);
        let as_wanted = chosen.is_none() || sound.codec.starts_with("pcm_");
        let copied = already_read || as_wanted && read;
        let encoder = (!copied).then(|| PCM.encoder_for(&sound));
        if let Some(encoder) = encoder {
            codecs.check(&sound.codec, encoder)?;
        }
        sounds.push(KeptSound {
            sound,
            encoder,
            unread: !read,
            wish: None,
        });
    }
    Ok(Plan {
        already_read,
        image,
        sounds,
        left_out,
        container,
    })
}

fn format(video: &Video, quality: Quality) -> &'static Format {
    let format = match quality {
        Quality::High => &DNXHR_HQ,
        Quality::Lighter => &DNXHR_SQ,
    };
    for_colours(video, format)
}

/// Of the DNxHR ones, only HQX keeps more than 8 bits.
fn for_colours(video: &Video, format: &'static Format) -> &'static Format {
    match video.image.bits > 8 && !format.image.deep {
        true => &DNXHR_HQX,
        false => format,
    }
}

/// Estimated, in bytes.
pub(crate) fn size(video: &Video, plan: &Plan) -> u64 {
    let seconds = video.duration.as_secs_f64();
    let image = match &plan.image {
        Some(new) => new.bytes(video),
        // With the sounds that are copied too, which are small.
        None => video.size,
    };
    let sounds = plan.sounds.iter();
    sounds
        // A copied sound is at most as big.
        .filter(|kept| plan.image.is_some() || kept.encoder.is_some())
        .map(|kept| kept.bytes(seconds))
        .fold(image, u64::saturating_add)
}

/// The size with the other quality. None if it would change nothing.
pub(crate) fn other_size(video: &Video, plan: &Plan, quality: Quality) -> Option<u64> {
    let chosen = plan.image.as_ref()?;
    let other = format(
        video,
        match quality {
            Quality::High => Quality::Lighter,
            Quality::Lighter => Quality::High,
        },
    );
    let plan = Plan {
        image: Some(NewImage {
            format: other,
            ..chosen.clone()
        }),
        ..plan.clone()
    };
    (other != chosen.format).then(|| size(video, &plan))
}
