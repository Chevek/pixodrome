//! A file that a service accepts: what its largest size leaves to the image and to the sound.
//! The measures behind these numbers: documentations/recherche-convertisseur.md, "Tenir sous
//! une limite".

use std::time::Duration;

use crate::uses::SoundWish;
use crate::{Output, Rate, Refusal};

/// The smallest limit that means something, in bytes.
pub(crate) const SMALLEST_LIMIT: u64 = 1_000_000;

/// How many bits each pixel needs in a second, however many images there are. With fewer, a
/// smaller image looks better, even enlarged to fill the screen.
const ENOUGH: f64 = 0.75;

/// What an image can be reduced to: its smaller side, from the best.
const SIDES: [u64; 6] = [1080, 720, 540, 480, 360, 240];

/// With fewer bits in a second, the image is bad once it fills a screen, whatever its shape: what
/// the maintainer saw on real results. An image with few pixels needs fewer, for each of them.
const GOOD: f64 = 750_000.0;
const GOOD_FOR_EACH_PIXEL: f64 = 1.1;

/// How many times the bits of the original suffice, as its codec can be a better one.
const MORE_THAN_ORIGINAL: f64 = 2.0;

/// With fewer bits for each pixel of the smallest image, the encoder cannot obey when much
/// moves, even at its lowest quality.
const LEAST: f64 = 0.4;

/// What the sound takes of the whole, and the least that leaves it pleasant, in thousands of
/// bits per second.
const SHARE_OF_SOUND: f64 = 1.0 / 8.0;
const LEAST_SOUND: u64 = 64;

/// What the container adds for each image and for each of the 47 pieces of a second of sound,
/// in bytes.
const AROUND_IMAGE: f64 = 18.0;
const AROUND_SOUND: f64 = 14.0 * 47.0;

/// The encoders are not exact.
const MARGIN: f64 = 0.99;

/// The same image takes a little more room in some containers.
const MARGIN_OF_COPY: f64 = 0.95;

/// There is no third try.
const AGAIN: f64 = 0.9;

/// How long the image can go beyond its rate at the start, in seconds: see
/// [`crate::encoder::arguments`].
const AHEAD: f64 = 2.0;

/// What is asked of a file so that it stays under the limit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Fit {
    /// The size of the image.
    pub size: (u64, u64),
    /// For the image.
    pub most_bits_per_second: u64,
    /// For the sound.
    pub kilobits: u64,
    /// How long the video could be for a good image, if this one will be bad.
    pub good_up_to: Option<Duration>,
}

/// The video as its use would have it without a limit.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Unlimited<'a> {
    pub duration: Duration,
    pub size: (u64, u64),
    pub per_second: Rate,
    pub most_bits_per_second: u64,
    /// None without a sound.
    pub sound: Option<&'a SoundWish>,
    /// Those of the image of the original, if they are known.
    pub original_bits_per_second: Option<f64>,
}

impl Unlimited<'_> {
    /// None if nothing has to change: the file will be under this limit, in bytes, whatever
    /// the video shows.
    pub fn fit(&self, limit: u64) -> Result<Option<Fit>, Refusal> {
        let room = self.room(limit, self.duration);
        if room.bits_per_second >= self.most_bits_per_second as f64 {
            return Ok(None);
        }
        let good = self.good();
        let good_up_to = || self.longest(limit, good);
        let smallest = self.reduced(SIDES[SIDES.len() - 1]);
        if room.bits_per_second < pixels(smallest) * LEAST {
            return Err(Refusal::TooLongForLimit {
                limit,
                good_up_to: good_up_to(),
            });
        }
        let enough = |side: &u64| self.needed(*side) <= room.bits_per_second;
        let side = SIDES.into_iter().find(enough);
        Ok(Some(Fit {
            size: side.map_or(smallest, |side| self.reduced(side)),
            most_bits_per_second: room.bits_per_second as u64,
            kilobits: room.kilobits,
            good_up_to: (room.bits_per_second < good).then(good_up_to),
        }))
    }

    /// What a file of this size leaves for each second.
    fn room(&self, limit: u64, duration: Duration) -> Room {
        let seconds = duration.as_secs_f64();
        let all = limit as f64 * 8.0 * MARGIN / seconds;
        let mut around = AROUND_IMAGE * self.per_second.per_second();
        let mut kilobits = 0;
        if let Some(wish) = self.sound {
            around += AROUND_SOUND;
            kilobits = ((all * SHARE_OF_SOUND / 1000.0) as u64).max(LEAST_SOUND);
            kilobits = kilobits.min(wish.kilobits);
        }
        let left = all - around * 8.0 - kilobits as f64 * 1000.0;
        Room {
            bits_per_second: left * seconds / (seconds + AHEAD),
            kilobits,
        }
    }

    /// The bits of each second below which the image is bad: only this decides the warning.
    fn good(&self) -> f64 {
        self.at_most_original(GOOD.min(pixels(self.size) * GOOD_FOR_EACH_PIXEL))
    }

    /// The bits of each second without which an image whose smaller side is at most this would
    /// look better with fewer pixels.
    fn needed(&self, side: u64) -> f64 {
        self.at_most_original(pixels(self.reduced(side)) * ENOUGH)
    }

    /// An original that is already small proves that it does not need so many.
    fn at_most_original(&self, usual: f64) -> f64 {
        let original = self.original_bits_per_second.unwrap_or(f64::INFINITY);
        usual.min(original * MORE_THAN_ORIGINAL)
    }

    /// The longest video that leaves this to the image.
    fn longest(&self, limit: u64, bits_per_second: f64) -> Duration {
        let (mut short, mut long) = (0, self.duration.as_secs());
        while short < long {
            let middle = (short + long).div_ceil(2);
            let room = self.room(limit, Duration::from_secs(middle));
            match room.bits_per_second >= bits_per_second {
                true => short = middle,
                false => long = middle - 1,
            }
        }
        Duration::from_secs(short)
    }

    fn reduced(&self, side: u64) -> (u64, u64) {
        reduced(self.size, side as f64 / self.size.0.min(self.size.1) as f64)
    }
}

fn pixels((width, height): (u64, u64)) -> f64 {
    (width * height) as f64
}

/// What to make instead of a file that is over the limit: an image with fewer pixels, and as
/// many bits for each. None if the image is copied.
pub(crate) fn smaller(output: &Output, size: u64, limit: u64) -> Option<Output> {
    let share = limit as f64 / size as f64 * AGAIN;
    let mut smaller = output.clone();
    let image = smaller.image.as_mut()?;
    (image.width, image.height) = reduced((image.width, image.height), share.sqrt());
    if let Some(goal) = image.goal
        && let Some(most) = goal.most()
    {
        image.goal = Some(goal.with_most((most as f64 * share) as u64));
    }
    Some(smaller)
}

/// Whether a copy of this many bytes is under the limit, in another container too.
pub(crate) fn is_under(size: u64, limit: u64) -> bool {
    size as f64 <= limit as f64 * MARGIN_OF_COPY
}

struct Room {
    bits_per_second: f64,
    kilobits: u64,
}

/// Never enlarged. These formats want even numbers.
pub(crate) fn reduced((width, height): (u64, u64), scale: f64) -> (u64, u64) {
    if scale >= 1.0 {
        return (width / 2 * 2, height / 2 * 2);
    }
    let even = |side: u64| ((side as f64 * scale / 2.0).round() as u64 * 2).max(2);
    (even(width), even(height))
}
