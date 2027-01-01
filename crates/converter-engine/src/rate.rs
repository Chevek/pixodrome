//! How many images per second a video has. Those of a phone or of a browser are irregular:
//! an editor shows them too early or too late for the sound, as it expects them regular.

use std::fmt;

/// An exact number, such as 30000/1001 for what is called 29.97.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rate {
    above: u32,
    below: u32,
}

/// Those of cameras and of editors.
const USUAL: [Rate; 12] = [
    Rate::new(24_000, 1001),
    Rate::new(24, 1),
    Rate::new(25, 1),
    Rate::new(30_000, 1001),
    Rate::new(30, 1),
    Rate::new(48, 1),
    Rate::new(50, 1),
    Rate::new(60_000, 1001),
    Rate::new(60, 1),
    Rate::new(100, 1),
    Rate::new(120_000, 1001),
    Rate::new(120, 1),
];

/// How early or late an image can be, in seconds: three images of most videos.
const TOLERANCE: f64 = 0.1;

/// The images that can be missing at the end of a part of a video: they are not stored in the
/// order in which they are shown.
const NOT_YET_THERE: usize = 32;

/// The rate to give to the images.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Regular {
    pub rate: Rate,
    /// Whether the images follow another one now, or none.
    pub irregular: bool,
}

impl Regular {
    /// From what the container says: the rate that the images follow at best, and the one that
    /// they have on average for so many seconds.
    pub fn from_rates(best: Rate, average: Rate, seconds: f64) -> Self {
        let rate = regular(best, average);
        let drift = (average.per_second() / rate.per_second() - 1.0).abs() * seconds;
        Self {
            rate,
            irregular: drift > TOLERANCE,
        }
    }

    /// From the times when the images of its first part are shown, for a container whose word is
    /// not enough.
    pub fn check_start(self, mut times: Vec<f64>) -> Self {
        times.sort_by(f64::total_cmp);
        if times.len() > 2 * NOT_YET_THERE {
            times.truncate(times.len() - NOT_YET_THERE);
        }
        self.check(times)
    }

    /// The same from those of all its images.
    pub fn check(self, mut times: Vec<f64>) -> Self {
        times.sort_by(f64::total_cmp);
        let Some(first) = times.first() else {
            return self;
        };
        let length = 1.0 / self.rate.per_second();
        let late = |(number, time): (usize, &f64)| time - first - number as f64 * length;
        if times
            .iter()
            .enumerate()
            .all(|image| late(image).abs() <= TOLERANCE)
        {
            return self;
        }
        // The most common: a pause does not change it.
        let mut gaps: Vec<_> = times.windows(2).map(|pair| pair[1] - pair[0]).collect();
        gaps.sort_by(f64::total_cmp);
        let usual = 1.0 / gaps[gaps.len() / 2];
        let distance = |rate: &Rate| (rate.per_second() - usual).abs();
        let nearest = USUAL
            .into_iter()
            .min_by(|a, b| distance(a).total_cmp(&distance(b)));
        Self {
            rate: nearest.unwrap_or(self.rate),
            irregular: true,
        }
    }
}

fn regular(best: Rate, average: Rate) -> Rate {
    let (at_best, on_average) = (best.per_second(), average.per_second());
    let usual = |rate: f64, tolerance: f64| {
        let same = |usual: &Rate| (usual.per_second() / rate - 1.0).abs() < tolerance;
        USUAL.into_iter().find(same)
    };
    if (at_best / on_average - 1.0).abs() < 1e-6 {
        // Regular, but maybe rounded by the container.
        return usual(at_best, 2e-4).unwrap_or(best);
    }
    // At best, twice as many can mean the two halves of each image of a television, and many
    // times as many, that no usual rate fits.
    usual(on_average, 1e-5)
        .or_else(|| usual(at_best, 1e-5).filter(|_| (0.99..2.5).contains(&(at_best / on_average))))
        // None is lost.
        .or_else(|| {
            USUAL
                .into_iter()
                .find(|u| u.per_second() > on_average * 0.9995)
        })
        .unwrap_or(average)
}

impl Rate {
    const fn new(above: u32, below: u32) -> Self {
        Self { above, below }
    }

    /// Such as `30000/1001`. `0/0` when unknown.
    pub(crate) fn read(text: &str) -> Option<Self> {
        let (above, below) = text.split_once('/')?;
        let rate = Self::new(above.parse().ok()?, below.parse().ok()?);
        (rate.above > 0 && rate.below > 0).then_some(rate)
    }

    /// One image out of two, or of three, and so on, until there are at most so many: the
    /// motion stays even.
    pub(crate) fn at_most(self, most: u32) -> Self {
        let divisor = self.above.div_ceil(self.below.saturating_mul(most));
        Self::new(self.above, self.below.saturating_mul(divisor))
    }

    /// The nearest of those of films and of televisions, for a format that only knows them: no
    /// image is lost. At most 30 per second, which `self` must not exceed.
    pub(crate) fn usual(self) -> Self {
        let wanted = self.per_second() * 0.9995;
        let usual = || USUAL.into_iter().filter(|rate| rate.per_second() <= 30.0);
        // Each image is then shown as often as the others.
        let even = |rate: &Self| {
            let times = rate.per_second() / self.per_second();
            (times - times.round()).abs() < 5e-4 * times
        };
        let enough = || usual().filter(|rate| rate.per_second() >= wanted);
        enough()
            .find(even)
            .or_else(|| enough().next())
            .unwrap_or(USUAL[4])
    }

    pub fn per_second(self) -> f64 {
        f64::from(self.above) / f64::from(self.below)
    }
}

/// As `ffmpeg` reads it.
impl fmt::Display for Rate {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "{}/{}", self.above, self.below)
    }
}
