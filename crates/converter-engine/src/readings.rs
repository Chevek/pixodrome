//! Reading a video twice, when the user asks for it: the first reading finds its busiest
//! moments, and the second one gives them more of what a size limit leaves. What it brings:
//! documentations/recherche-convertisseur.md, "Lire la vidéo deux fois".

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use crate::decide::Recipe;
use crate::files::UnfinishedFolder;
use crate::quality::Goal;
use crate::{Output, Progress, Video, arguments};

/// How long the first reading takes, when the second one takes 1: it writes no image, but
/// decodes the same ones.
const FIRST: f64 = 0.8;

/// What the first reading writes for the second one, in bytes for each pixel of each image.
const NOTES: f64 = 0.005;

/// How much over its limit a file can be for what the first reading found to serve again, with
/// fewer bits for the same image. Beyond, the image itself has to be smaller.
const CLOSE: f64 = 1.1;

/// Which reading an `ffmpeg` does, and where the first one writes what it finds.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Pass<'a> {
    Only,
    First(&'a UnfinishedFolder),
    Second(&'a UnfinishedFolder),
}

/// How far one of the two readings of a file is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reading {
    /// 1 or 2.
    pub number: u32,
    /// From 0 to 1.
    pub share: f64,
}

/// Changes a file whose size is limited so that it is made from two readings. Nothing for
/// another one: it has all the bits that it needs.
pub(crate) fn ask(recipe: &mut Recipe) {
    let image = recipe.image.as_mut().filter(|_| recipe.limited);
    if let Some(goal) = image.and_then(|new| new.goal.as_mut())
        && let Goal::Level {
            level,
            most_bits_per_second: Some(bits_per_second),
        } = *goal
    {
        *goal = Goal::TwoReadings {
            level,
            bits_per_second,
        };
    }
}

impl Output {
    /// Whether the video is read twice to make this file.
    pub fn is_read_twice(&self) -> bool {
        let goal = self.image.as_ref().and_then(|new| new.goal);
        matches!(goal, Some(Goal::TwoReadings { .. }))
    }

    /// How many times longer it takes than with one reading.
    pub(crate) fn readings(&self) -> f64 {
        match self.is_read_twice() {
            true => FIRST + 1.0,
            false => 1.0,
        }
    }

    /// The room that the work itself needs beside the file, in bytes.
    pub(crate) fn notes(&self, video: &Video) -> u64 {
        let image = self.image.as_ref().filter(|_| self.is_read_twice());
        let images = image.map_or(0.0, |new| new.pixels_per_second());
        (images * video.duration.as_secs_f64() * NOTES).ceil() as u64
    }
}

/// Whether the first reading serves again for a file of this size.
pub(crate) fn serves_again(size: u64, limit: u64) -> bool {
    size as f64 <= limit as f64 * CLOSE
}

impl Pass<'_> {
    /// What is asked to `ffmpeg`, up to the file that it writes, which is the second value if
    /// it is not the new file.
    pub fn arguments(
        self,
        video: &Video,
        output: &Output,
    ) -> (Vec<OsString>, Option<&'static Path>) {
        let with_notes = |output: &Output, number: &str, folder: &UnfinishedFolder| {
            let mut arguments = arguments::of(video, output);
            arguments.extend(["-pass", number, "-passlogfile"].map(Into::into));
            arguments.push(folder.path().join("reading").into());
            arguments
        };
        match self {
            Self::Only => (arguments::of(video, output), None),
            Self::First(folder) => {
                let silent = Output {
                    sounds: Vec::new(),
                    ..output.clone()
                };
                let mut arguments = with_notes(&silent, "1", folder);
                arguments.extend(["-f", "null"].map(Into::into));
                (arguments, Some(Path::new("/dev/null")))
            }
            Self::Second(folder) => (with_notes(output, "2", folder), None),
        }
    }
}

/// How far the file is, from how far each reading is.
#[derive(Debug)]
pub(crate) struct Readings {
    /// Whether the second one is done again, without the first.
    only_second: bool,
    /// How long the first reading takes in all, once it is known.
    first: Option<Duration>,
}

impl Readings {
    pub fn new(only_second: bool) -> Self {
        Self {
            only_second,
            first: None,
        }
    }

    pub fn whole(&mut self, pass: Pass, reading: Progress) -> Progress {
        let number = match pass {
            Pass::Only => return reading,
            Pass::First(_) => 1,
            Pass::Second(_) => 2,
        };
        let share = reading.share();
        let before = match self.only_second {
            true => 0.0,
            false => FIRST,
        };
        let (mut done, mut left) = (reading.done.min(reading.total), reading.left);
        if number == 1 {
            done = done.mul_f64(FIRST);
            if let Some(left) = left.filter(|_| share < 1.0) {
                self.first = Some(left.div_f64(1.0 - share));
            }
            left = left
                .zip(self.first)
                .map(|(left, first)| left + first.div_f64(FIRST));
        } else {
            done += reading.total.mul_f64(before);
        }
        Progress {
            done,
            total: reading.total.mul_f64(before + 1.0),
            left,
            reading: Some(Reading { number, share }),
        }
    }
}
