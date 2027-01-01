//! What a finished video becomes for each use. Two uses that need the same share a file.

use crate::before_editing::KeptSound;
use crate::decide::{NewImage, Recipe, RefusedUses};
use crate::describe::Sound;
use crate::formats::Rates;
use crate::other_formats::OTHER_FORMATS;
use crate::quality::Goal;
use crate::size_limit::{Unlimited, reduced};
use crate::tools::Codecs;
use crate::uses::{USES, Use};
use crate::{Container, Refusal, Video, size_limit};

/// What is made of a video.
pub(crate) struct Plan {
    /// Each with all the uses that it suits.
    pub files: Vec<(Vec<&'static Use>, Recipe)>,
    pub refused: Vec<RefusedUses>,
    /// The sounds that `ffmpeg` cannot read.
    pub left_out: Vec<Sound>,
}

/// Refused as a whole only if no use could read the video.
pub(crate) fn plan(
    video: &Video,
    uses: &[&'static Use],
    limits: &[(&'static Use, u64)],
    codecs: &Codecs,
) -> Result<Plan, Refusal> {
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
        let limit = usage.limit(limits).map(|limit| limit.bytes);
        match recipe(video, &sounds, usage, limit, codecs) {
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
    limit: Option<u64>,
    codecs: &Codecs,
) -> Result<Recipe, Refusal> {
    let image = &video.image;
    let size = fit(image.upright(), usage.largest);
    let mut size = fit_screen(size, usage.screen);
    let above_1080p = fit(size, Some((1920, 1080))) != size;
    let wish = match &usage.above_1080p {
        Some(wish) if above_1080p => wish,
        _ => &usage.image,
    };
    let format = wish.format;
    format.check(size)?;
    let encoder = format.image.encoder;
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
            wish: Some(usage.sound),
        });
    }
    let per_second = match usage.most_images_per_second {
        Some(most) => image.per_second.at_most(most),
        None => image.per_second,
    };
    let per_second = match format.image.rates {
        Rates::Any => per_second,
        Rates::Usual => per_second.usual(),
    };
    let mut goal = Goal::level(wish.level, wish.most_megabits, size.0 * size.1);
    let (mut good_up_to, mut limited) = (None, false);
    if let Some(limit) = limit {
        let unlimited = Unlimited {
            duration: video.duration,
            size,
            per_second,
            most_bits_per_second: goal.most().unwrap_or(u64::MAX),
            sound: kept.first().map(|_| &usage.sound),
            original_bits_per_second: image.bits_per_second,
        };
        let fit = unlimited.fit(limit);
        if !matches!(fit, Ok(None))
            && let Some(recipe) = as_it_is(video, &kept, usage, limit)
        {
            return Ok(recipe);
        }
        if let Some(fit) = fit? {
            (size, goal) = (fit.size, goal.with_most(fit.most_bits_per_second));
            (good_up_to, limited) = (fit.good_up_to, true);
            for wish in kept.iter_mut().filter_map(|kept| kept.wish.as_mut()) {
                wish.kilobits = fit.kilobits;
            }
        }
    }
    Ok(Recipe {
        image: Some(NewImage {
            format,
            reason: None,
            width: size.0,
            height: size.1,
            per_second,
            loses_hdr: image.is_hdr() && !format.image.deep,
            loses_transparency: image.transparent && !format.image.transparent,
            encoder,
            card: None,
            goal: Some(goal),
            pixels: None,
            options: wish.options,
        }),
        sounds: kept,
        container: format.container,
        good_up_to,
        limited,
    })
}

/// The image copied, if the service plays it and the file stays under its limit: making it
/// again could only spoil it.
fn as_it_is(
    video: &Video,
    sounds: &[KeptSound],
    usage: &'static Use,
    limit: u64,
) -> Option<Recipe> {
    let image = &video.image;
    let plays = |profile: &str| usage.copied_profiles.contains(&profile);
    let suits = image.codec == "h264"
        && image.profile.as_deref().is_some_and(plays)
        && !image.irregular
        && !image.turned
        && !image.relies_on_messages
        && !image.is_hdr()
        && fit(image.upright(), usage.largest) == image.upright()
        && usage
            .most_images_per_second
            .is_none_or(|most| image.per_second.at_most(most) == image.per_second);
    let sounds = sounds
        .iter()
        .cloned()
        .map(|kept| match kept.sound.codec.as_str() {
            "aac" if kept.channels() == kept.sound.channels => KeptSound {
                encoder: None,
                wish: None,
                ..kept
            },
            _ => kept,
        });
    let recipe = Recipe {
        image: None,
        sounds: sounds.collect(),
        container: Container::Mp4,
        good_up_to: None,
        limited: false,
    };
    (suits && size_limit::is_under(size(video, &recipe), limit)).then_some(recipe)
}

/// Reduced to fit, whichever side is the longer.
fn fit((width, height): (u64, u64), largest: Option<(u64, u64)>) -> (u64, u64) {
    let turn = |(longer, shorter)| match width >= height {
        true => (longer, shorter),
        false => (shorter, longer),
    };
    fit_screen((width, height), largest.map(turn))
}

/// The same for a screen that does not turn: its width, then its height.
fn fit_screen((width, height): (u64, u64), screen: Option<(u64, u64)>) -> (u64, u64) {
    let scale = screen.map_or(1.0, |(widest, highest)| {
        (widest as f64 / width as f64).min(highest as f64 / height as f64)
    });
    reduced((width, height), scale)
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
    // The whole original, if its image is copied: with its sounds, which are small.
    let image = recipe.image.as_ref();
    let image = image.map_or(video.size, |new| new.bytes(video));
    let sounds = recipe.sounds.iter().filter(|kept| kept.encoder.is_some());
    let sounds = sounds.map(|kept| kept.bytes(seconds));
    sounds.fold(image, u64::saturating_add)
}
