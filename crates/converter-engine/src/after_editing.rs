//! What a finished video becomes for each use. Two uses that need the same share a file.

use crate::before_editing::KeptSound;
use crate::decide::{NewImage, Recipe, RefusedUses};
use crate::describe::Sound;
use crate::formats::Rates;
use crate::other_formats::OTHER_FORMATS;
use crate::quality::Goal;
use crate::tools::Codecs;
use crate::uses::{USES, Use};
use crate::{Refusal, Video, encoder};

/// What is made of a video.
pub(crate) struct Plan {
    /// Each with all the uses that it suits.
    pub files: Vec<(Vec<&'static Use>, Recipe)>,
    pub refused: Vec<RefusedUses>,
    /// The sounds that `ffmpeg` cannot read.
    pub left_out: Vec<Sound>,
}

/// Refused as a whole only if no use could read the video.
pub(crate) fn plan(video: &Video, uses: &[&'static Use], codecs: &Codecs) -> Result<Plan, Refusal> {
    let cannot_read = |codec: &str| Refusal::CannotRead {
        codec: codec.to_owned(),
    };
    if !codecs.can_read(&video.image.codec) {
        return Err(cannot_read(&video.image.codec));
    }
    let (sounds, left_out): (Vec<_>, Vec<_>) = video
        .sounds
        .iter()
        .cloned()
        .partition(|sound| codecs.can_read(&sound.codec));
    if let (true, Some(sound)) = (sounds.is_empty(), left_out.first()) {
        return Err(cannot_read(&sound.codec));
    }
    let mut plan = Plan {
        files: Vec::new(),
        refused: Vec::new(),
        left_out,
    };
    // In the order of the tables, each once.
    let all = USES.into_iter().chain(OTHER_FORMATS);
    for usage in all.filter(|usage| uses.contains(usage)) {
        match recipe(video, &sounds, usage, codecs) {
            Ok(recipe) => match plan.files.iter_mut().find(|(_, same)| *same == recipe) {
                Some((uses, _)) => uses.push(usage),
                None => plan.files.push((vec![usage], recipe)),
            },
            Err(refusal) => RefusedUses::add(&mut plan.refused, &[usage], refusal),
        }
    }
    Ok(plan)
}

fn recipe(
    video: &Video,
    sounds: &[Sound],
    usage: &'static Use,
    codecs: &Codecs,
) -> Result<Recipe, Refusal> {
    let image = &video.image;
    let size = fit(image.upright(), usage.largest);
    let size = fit_screen(size, usage.screen);
    let above_1080p = fit(size, Some((1920, 1080))) != size;
    let wish = match &usage.above_1080p {
        Some(wish) if above_1080p => wish,
        _ => &usage.image,
    };
    let format = wish.format;
    format.check(size)?;
    let encoder = encoder::choose(format);
    codecs.check(&image.codec, encoder)?;
    let taken = if usage.sound.only_first {
        1
    } else {
        sounds.len()
    };
    let mut kept = Vec::new();
    for sound in sounds.iter().take(taken) {
        codecs.check(&sound.codec, format.sound.encoder)?;
        kept.push(KeptSound {
            sound: sound.clone(),
            encoder: Some(format.sound.encoder),
            wish: Some(&usage.sound),
        });
    }
    let per_second = match usage.most_images_per_second {
        Some(most) => image.per_second.at_most(most),
        None => image.per_second,
    };
    Ok(Recipe {
        image: Some(NewImage {
            format,
            reason: None,
            width: size.0,
            height: size.1,
            per_second: match format.image.rates {
                Rates::Any => per_second,
                Rates::Usual => per_second.usual(),
            },
            loses_hdr: image.is_hdr() && !format.image.deep,
            loses_transparency: image.transparent && !format.image.transparent,
            encoder,
            goal: Some(Goal::level(wish.level, wish.most_megabits, size.0 * size.1)),
            options: wish.options,
        }),
        sounds: kept,
        container: format.container,
    })
}

/// Reduced to fit, never enlarged, whichever side is the longer. These formats want even
/// numbers.
fn fit((width, height): (u64, u64), largest: Option<(u64, u64)>) -> (u64, u64) {
    let turn = |(longer, shorter)| match width >= height {
        true => (longer, shorter),
        false => (shorter, longer),
    };
    fit_screen((width, height), largest.map(turn))
}

/// The same for a screen that does not turn: its width, then its height.
fn fit_screen((width, height): (u64, u64), screen: Option<(u64, u64)>) -> (u64, u64) {
    let even = |side: u64, scale: f64| ((side as f64 * scale / 2.0).round() as u64 * 2).max(2);
    let scale = screen.map_or(1.0, |(widest, highest)| {
        (widest as f64 / width as f64).min(highest as f64 / height as f64)
    });
    if scale >= 1.0 {
        return (width / 2 * 2, height / 2 * 2);
    }
    (even(width, scale), even(height, scale))
}

/// The sounds of the video that this file does not have, though `ffmpeg` can read them.
pub(crate) fn other_sounds(recipe: &Recipe, video: &Video, left_out: &[Sound]) -> Vec<Sound> {
    let taken = |sound: &&Sound| recipe.sounds.iter().any(|kept| kept.sound == **sound);
    let sounds = video.sounds.iter();
    let sounds = sounds.filter(|sound| !taken(sound) && !left_out.contains(sound));
    sounds.cloned().collect()
}

/// Estimated, in bytes.
pub(crate) fn size(video: &Video, recipe: &Recipe) -> u64 {
    let seconds = video.duration.as_secs_f64();
    let image = recipe.image.as_ref().map_or(0, |new| new.bytes(video));
    let sounds = recipe.sounds.iter().map(|kept| kept.bytes(seconds));
    sounds.fold(image, u64::saturating_add)
}
