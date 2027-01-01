//! What a video needs before it is edited: a file that DaVinci Resolve reads, made by
//! converting as little as possible.

use crate::describe::{Container, Image, Sound};
use crate::formats::{DNXHR_HQ, DNXHR_HQX, DNXHR_SQ, PCM};
use crate::tools::Codecs;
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
}

/// A sound that the new file has.
#[derive(Debug, Clone, PartialEq)]
pub struct KeptSound {
    pub sound: Sound,
    /// What converts it. None if it is copied.
    pub encoder: Option<&'static str>,
}

/// What is done with what a video contains.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Plan {
    /// Whether DaVinci Resolve already reads all that can be kept.
    pub already_read: bool,
    /// None if the image is copied.
    pub image: Option<(&'static Format, ImageReason)>,
    pub sounds: Vec<KeptSound>,
    pub left_out: Vec<Sound>,
    pub container: Container,
}

pub(crate) fn plan(video: &Video, quality: Quality, codecs: &Codecs) -> Result<Plan, Refusal> {
    let containers = resolve::containers(&video.image);
    let reason = match &video.image {
        _ if containers.is_empty() => Some(ImageReason::Codec),
        image if image.irregular => Some(ImageReason::Irregular),
        image if image.turned => Some(ImageReason::Turned),
        image if image.codec == "mpeg4" && video.container.is_none() => Some(ImageReason::OldFile),
        _ => None,
    };
    let image = reason.map(|reason| (format(video, quality), reason));
    if let Some((format, _)) = image {
        check_size(&video.image, format)?;
        check(&video.image.codec, format.image.encoder, codecs)?;
    }
    let container = match image {
        Some((format, _)) => format.container,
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
        return Err(Refusal::CannotRead {
            codec: sound.codec.clone(),
        });
    }
    let already_read = image.is_none() && here.is_some() && known.iter().all(read_here);
    let mut sounds = Vec::new();
    for sound in known {
        let copied = already_read || resolve::reads_sound(&sound.codec, container);
        let encoder = (!copied).then(|| PCM.encoder_for(&sound));
        if let Some(encoder) = encoder {
            check(&sound.codec, encoder, codecs)?;
        }
        sounds.push(KeptSound { sound, encoder });
    }
    Ok(Plan {
        already_read,
        image,
        sounds,
        left_out,
        container,
    })
}

/// Only HQX keeps more than 8 bits.
fn format(video: &Video, quality: Quality) -> &'static Format {
    match quality {
        _ if video.image.bits > 8 => &DNXHR_HQX,
        Quality::High => &DNXHR_HQ,
        Quality::Lighter => &DNXHR_SQ,
    }
}

/// Whatever the `ffmpeg`.
fn check_size(image: &Image, format: &'static Format) -> Result<(), Refusal> {
    let (width, height) = image.upright();
    let (least_width, least_height) = format.image.smallest;
    if width < least_width || height < least_height {
        return Err(Refusal::ImageTooSmall {
            format,
            size: (width, height),
            smallest: format.image.smallest,
        });
    }
    Ok(())
}

/// Whether this `ffmpeg` can convert one to the other.
fn check(codec: &str, encoder: &'static str, codecs: &Codecs) -> Result<(), Refusal> {
    if !codecs.can_read(codec) {
        let codec = codec.to_owned();
        return Err(Refusal::CannotRead { codec });
    }
    if !codecs.can_write(encoder) {
        return Err(Refusal::CannotWrite { encoder });
    }
    Ok(())
}

/// Estimated, in bytes.
pub(crate) fn size(video: &Video, plan: &Plan) -> u64 {
    let seconds = video.duration.as_secs_f64();
    let image = match plan.image {
        Some((format, _)) => format.image.size.bytes(&video.image, seconds),
        // With the sounds that are copied too, which are small.
        None => video.size,
    };
    let sounds = plan.sounds.iter();
    sounds
        // A copied sound is at most as big.
        .filter(|kept| plan.image.is_some() || kept.encoder.is_some())
        .map(|kept| PCM.size.bytes(&kept.sound, seconds))
        .fold(image, u64::saturating_add)
}

/// The size with the other quality. None if it would change nothing.
pub(crate) fn other_size(video: &Video, plan: &Plan, quality: Quality) -> Option<u64> {
    let (chosen, reason) = plan.image?;
    let other = format(
        video,
        match quality {
            Quality::High => Quality::Lighter,
            Quality::Lighter => Quality::High,
        },
    );
    let plan = Plan {
        image: Some((other, reason)),
        ..plan.clone()
    };
    (other != chosen).then(|| size(video, &plan))
}
