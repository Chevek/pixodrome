//! Several videos, one after the other: what is decided for all of them, then the work.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
use std::{fs, mem};

use crate::cards::{Cards, Preference};
use crate::decide::decide;
use crate::describe::describe;
use crate::disks::{self, Disk};
use crate::files::{folder_of, is_left_over, same_path};
use crate::produce::{Step, produce};
use crate::tools::Codecs;
use crate::{
    Decision, Failure, Outcome, Output, Progress, Refusal, RefusedUses, Request, ShortOfMemory,
    Stop, Tools, Video, Wanted, encoder, tasks,
};

/// What is decided for some videos. Nothing is written yet.
#[derive(Debug)]
pub struct Batch {
    pub wanted: Wanted,
    /// As in [`Request::read_twice`].
    pub read_twice: bool,
    /// As in [`Request::preference`].
    pub preference: Preference,
    /// In the order of the user, each once.
    pub videos: Vec<Planned>,
    /// Those that receive the new files.
    pub disks: Vec<Disk>,
    /// Files that an earlier conversion of these videos seems to have left, after a power cut
    /// for example. They are never deleted: nothing proves whose they are.
    pub left_over: Vec<PathBuf>,
    /// Of the file that needs the most memory, if it is more than what is free: the work can
    /// be slow, or fail. It can start all the same.
    pub short_of_memory: Option<ShortOfMemory>,
}

#[derive(Debug)]
pub struct Planned {
    /// As the user gave it.
    pub path: PathBuf,
    /// A refused video does not prevent the others.
    pub plan: Result<Plan, Refusal>,
}

#[derive(Debug)]
pub struct Plan {
    pub video: Video,
    pub decision: Decision,
}

/// What happens during the work. `number` is the position of the video in [`Batch::videos`],
/// from 0.
#[derive(Debug)]
pub enum Event<'a> {
    Started {
        number: usize,
        output: &'a Output,
    },
    Progress {
        number: usize,
        file: Progress,
        all: Overall,
    },
    /// The new file is over the limit of a service, in bytes: it is made again, smaller, and
    /// its progress starts again. It happens once at most for a file.
    Again {
        number: usize,
        output: &'a Output,
        size: u64,
        limit: u64,
    },
    /// The graphics card failed: the processor makes this file again, from its start. If it
    /// succeeds, it makes the next ones too, unless the card only could not stay under a limit.
    CardFailed {
        number: usize,
        output: &'a Output,
        failure: &'a Failure,
    },
    Finished {
        number: usize,
        output: &'a Output,
        outcome: &'a Outcome,
    },
}

/// How far the whole work is. An estimate: a video counts for its duration and the size of
/// its images.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Overall {
    /// From 0 to 1.
    pub share: f64,
    /// At the speed of the last video. Unknown at the start.
    pub left: Option<Duration>,
}

/// What became of each video, in the order of the batch.
#[derive(Debug)]
pub struct Report<'a> {
    pub videos: Vec<Reported<'a>>,
}

#[derive(Debug)]
pub struct Reported<'a> {
    pub planned: &'a Planned,
    /// For each file that was decided, in the same order. Empty for a refused video.
    pub outcomes: Vec<Outcome>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Completion {
    /// All that was asked, which can be nothing if each video was already as wanted.
    Whole,
    /// There is at least a new file, but not all that was asked.
    Partial,
    /// There is no new file, and a video is not as wanted.
    Nothing,
}

/// Refused as a whole only if nothing can be converted, whatever the video.
pub fn prepare(videos: &[PathBuf], request: &Request, tools: &Tools) -> Result<Batch, Refusal> {
    let codecs = tools.codecs()?;
    let mut batch = Batch {
        wanted: request.wanted.clone(),
        read_twice: request.read_twice,
        preference: request.preference,
        videos: Vec::new(),
        disks: Vec::new(),
        left_over: Vec::new(),
        short_of_memory: None,
    };
    let mut cards = Cards::find(tools, &codecs, request.preference);
    let (mut given, mut names) = (BTreeSet::new(), BTreeSet::new());
    for path in videos {
        if !given.insert(same_path(path)) {
            continue;
        }
        let plan = plan(path, request, tools, &codecs, &mut cards, &mut batch.disks);
        let plan = plan.map(|mut plan| {
            for output in &mut plan.decision.outputs {
                output.file = output.name.available(&names);
                names.insert(same_path(&output.file));
            }
            plan
        });
        batch.videos.push(Planned {
            path: path.clone(),
            plan,
        });
    }
    batch.left_over = batch.find_left_over();
    let short = batch.plans().flat_map(|Plan { video, decision }| {
        let outputs = decision.outputs.iter();
        outputs.filter_map(|output| tasks::short(video, output, &tools.computer))
    });
    batch.short_of_memory = short.max_by_key(|short| short.needed);
    Ok(batch)
}

fn plan(
    path: &Path,
    request: &Request,
    tools: &Tools,
    codecs: &Codecs,
    cards: &mut Cards,
    disks: &mut Vec<Disk>,
) -> Result<Plan, Refusal> {
    let mut video = describe(path, tools)?;
    let mut decision = decide(&video, request, codecs, cards)?;
    if decision.copies_image() && video.look_closer(tools)? {
        decision = decide(&video, request, codecs, cards)?;
    }
    decision.keep_what_fits(|output| {
        let notes = output.notes(&video);
        let folder = folder_of(&output.file);
        disks::add(disks, &tools.computer, folder, output.size, notes)
    })?;
    Ok(Plan { video, decision })
}

impl Decision {
    /// Or leaves it where it is, as it is already read.
    fn copies_image(&self) -> bool {
        let mut outputs = self.outputs.iter();
        self.is_nothing_to_do() || outputs.any(|output| output.image.is_none())
    }

    fn is_nothing_to_do(&self) -> bool {
        self.outputs.is_empty() && self.refused.is_empty()
    }

    /// A file that its disk does not accept does not prevent the others.
    fn keep_what_fits(
        &mut self,
        mut add: impl FnMut(&Output) -> Result<(), Refusal>,
    ) -> Result<(), Refusal> {
        for output in mem::take(&mut self.outputs) {
            match add(&output) {
                Ok(()) => self.outputs.push(output),
                // Nothing else was asked of this video.
                Err(refusal) if output.uses.is_empty() => return Err(refusal),
                Err(refusal) => RefusedUses::add(&mut self.refused, &output.uses, refusal),
            }
        }
        Ok(())
    }
}

impl Batch {
    /// How many videos have a file to make.
    pub fn to_convert(&self) -> usize {
        let videos = self.videos.iter();
        videos.filter(|video| !video.outputs().is_empty()).count()
    }

    /// How many files there are to make.
    pub fn files(&self) -> usize {
        self.videos.iter().map(|video| video.outputs().len()).sum()
    }

    /// Whether the user wants two readings, but no file needs them.
    pub fn asks_two_readings_for_nothing(&self) -> bool {
        let mut outputs = self.videos.iter().flat_map(Planned::outputs);
        self.read_twice && self.files() > 0 && !outputs.any(Output::is_read_twice)
    }

    /// The first disk where the space is missing. Nothing must start then.
    pub fn full_disk(&self) -> Option<&Disk> {
        self.disks.iter().find(|disk| !disk.is_large_enough())
    }

    fn plans(&self) -> impl Iterator<Item = &Plan> {
        self.videos
            .iter()
            .filter_map(|video| video.plan.as_ref().ok())
    }

    fn find_left_over(&self) -> Vec<PathBuf> {
        let outputs = || self.videos.iter().flat_map(Planned::outputs);
        let folders: BTreeSet<_> = outputs()
            .map(|output| same_path(folder_of(&output.file)))
            .collect();
        let mut found: Vec<_> = folders
            .into_iter()
            .filter_map(|folder| fs::read_dir(folder).ok())
            .flat_map(|entries| entries.flatten().map(|entry| entry.path()))
            .filter(|file| outputs().any(|output| output.name.is_unfinished(file)))
            .filter(|file| is_left_over(file))
            .collect();
        found.sort();
        found
    }

    /// Waits for the end, or for the stop: to be called outside the thread of a window.
    pub fn convert(&self, tools: &Tools, stop: &Stop, watch: &mut dyn FnMut(Event)) -> Report<'_> {
        let mut pace = Pace {
            all: self.plans().map(Plan::work).sum(),
            finished: 0.0,
            share: 0.0,
            per_second: None,
        };
        let mut report = Report { videos: Vec::new() };
        let mut broken = None;
        for (number, planned) in self.videos.iter().enumerate() {
            let mut outcomes = Vec::new();
            if let Ok(Plan { video, decision }) = &planned.plan {
                for output in &decision.outputs {
                    if stop.is_requested() {
                        outcomes.push(Outcome::Stopped);
                        continue;
                    }
                    watch(Event::Started { number, output });
                    let job = Job {
                        number,
                        video,
                        output,
                        tools,
                        stop,
                    };
                    let outcome = job.run(&mut broken, &mut pace, watch);
                    watch(Event::Finished {
                        number,
                        output,
                        outcome: &outcome,
                    });
                    outcomes.push(outcome);
                }
            }
            report.videos.push(Reported { planned, outcomes });
        }
        report
    }
}

/// A file to make.
struct Job<'a> {
    number: usize,
    video: &'a Video,
    output: &'a Output,
    tools: &'a Tools,
    stop: &'a Stop,
}

impl Job<'_> {
    /// `broken` says why the graphics card is not used any more, during this whole work.
    fn run(
        &self,
        broken: &mut Option<Failure>,
        pace: &mut Pace,
        watch: &mut dyn FnMut(Event),
    ) -> Outcome {
        let (number, output) = (self.number, self.output);
        let Some(by_processor) = output.by_processor() else {
            return self.make(output, pace, watch);
        };
        let failure = match broken {
            Some(failure) => {
                pace.all -= self.video.work(output);
                failure.clone()
            }
            None => {
                let outcome = self.make(output, pace, watch);
                let Outcome::Failed(failure) = &outcome else {
                    return outcome;
                };
                if !matches!(
                    failure,
                    Failure::Ffmpeg { .. }
                        | Failure::FfmpegBlocked { .. }
                        | Failure::OverLimit { .. }
                ) {
                    // The processor would fail as well.
                    return outcome;
                }
                watch(Event::CardFailed {
                    number,
                    output,
                    failure,
                });
                failure.clone()
            }
        };
        pace.all += self.video.work(&by_processor);
        let mut outcome = self.make(&by_processor, pace, watch);
        // If the processor fails too, the video itself is damaged.
        let whole = matches!(outcome, Outcome::Done { only: None, .. });
        if whole && !matches!(failure, Failure::OverLimit { .. }) {
            *broken = Some(failure.clone());
        }
        if let Outcome::Done { card_failed, .. } = &mut outcome {
            *card_failed = Some(failure);
        }
        outcome
    }

    /// `made` is the file as it is made now.
    fn make(&self, made: &Output, pace: &mut Pace, watch: &mut dyn FnMut(Event)) -> Outcome {
        let (number, output) = (self.number, self.output);
        let mut work = self.video.work(made);
        let mut step = |step| match step {
            Step::Progress(file) => {
                let all = pace.overall(work, file);
                watch(Event::Progress { number, file, all });
            }
            Step::Again { size, limit } => {
                pace.finished += work;
                // Without the first reading, if there was one.
                work /= made.readings();
                pace.all += work;
                watch(Event::Again {
                    number,
                    output,
                    size,
                    limit,
                });
            }
        };
        let outcome = produce(self.video, made, self.tools, self.stop, &mut step);
        pace.finished += work;
        outcome
    }
}

impl Planned {
    /// The files to make: none for a refused video.
    pub fn outputs(&self) -> &[Output] {
        let plan = self.plan.as_ref();
        plan.map_or(&[], |plan| &plan.decision.outputs)
    }
}

impl Plan {
    /// The video is already as wanted: it counts as a success, without a new file.
    pub fn is_already_read(&self) -> bool {
        self.decision.is_nothing_to_do()
    }

    /// No new file has them.
    pub fn leaves_subtitles_out(&self) -> bool {
        self.video.subtitles && !self.decision.outputs.is_empty()
    }

    fn work(&self) -> f64 {
        let outputs = self.decision.outputs.iter();
        outputs.map(|output| self.video.work(output)).sum()
    }
}

impl Video {
    /// In pixels.
    fn work(&self, output: &Output) -> f64 {
        let per_second = match &output.image {
            Some(new) => new.pixels_per_second() * encoder::slowness(new.encoder),
            None => {
                let image = &self.image;
                let pixels = image.width as f64 * image.height as f64;
                pixels * image.per_second.per_second() / COPY_IS_FASTER
            }
        };
        per_second * self.duration.as_secs_f64() * output.readings()
    }
}

/// How many times faster an image is copied than converted, roughly: only for the progress of
/// several videos.
const COPY_IS_FASTER: f64 = 20.0;

/// Measures the whole work.
struct Pace {
    all: f64,
    /// Whatever became of it.
    finished: f64,
    per_second: Option<f64>,
    /// The last one that was said: it never goes back.
    share: f64,
}

impl Pace {
    fn overall(&mut self, work: f64, file: Progress) -> Overall {
        let share = file.share();
        if let Some(left) = file.left.filter(|left| !left.is_zero()) {
            self.per_second = Some(work * (1.0 - share) / left.as_secs_f64());
        }
        let done = self.finished + work * share;
        let left = self.per_second.filter(|pace| *pace > 0.0);
        let left = left.map(|pace| (self.all - done).max(0.0) / pace);
        self.share = (done / self.all).min(1.0).max(self.share);
        Overall {
            share: self.share,
            left: left.and_then(|left| Duration::try_from_secs_f64(left).ok()),
        }
    }
}

impl Report<'_> {
    pub fn completion(&self) -> Completion {
        let mut outcomes = self.videos.iter().flat_map(|video| &video.outcomes);
        if self.videos.iter().all(Reported::is_whole) {
            Completion::Whole
        } else if outcomes.any(|outcome| matches!(outcome, Outcome::Done { .. })) {
            Completion::Partial
        } else {
            Completion::Nothing
        }
    }
}

impl Reported<'_> {
    /// Whether all that was asked for this video is there.
    pub fn is_whole(&self) -> bool {
        let whole = |outcome: &Outcome| matches!(outcome, Outcome::Done { only: None, .. });
        let plan = self.planned.plan.as_ref();
        plan.is_ok_and(|plan| plan.decision.refused.is_empty()) && self.outcomes.iter().all(whole)
    }

    /// Whether only some of it is.
    pub fn is_in_part(&self) -> bool {
        let done = |outcome: &Outcome| matches!(outcome, Outcome::Done { .. });
        !self.is_whole() && self.outcomes.iter().any(done)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::Name;
    use crate::{Container, Use, uses::USES};

    fn output(uses: &[&'static Use], size: u64) -> Output {
        Output {
            uses: uses.to_vec(),
            image: None,
            sounds: Vec::new(),
            other_sounds: Vec::new(),
            file: "a.mp4".into(),
            size,
            lacks_card: false,
            other_size: None,
            good_up_to: None,
            limits: Vec::new(),
            container: Container::Mp4,
            name: Name::new(Path::new("a.mov"), Path::new("."), "Copy", "mp4"),
        }
    }

    /// Only root can mount a disk in FAT32, so the whole command cannot be tried on one.
    #[test]
    fn a_file_too_large_for_its_disk_does_not_refuse_the_other_uses() {
        let refusal = || Refusal::TooLargeForDisk {
            folder: "/run/media/user/USB".into(),
            size: 5_000_000_000,
            largest: 4_294_967_295,
        };
        let add = |output: &Output| match output.size {
            ..5_000_000_000 => Ok(()),
            _ => Err(refusal()),
        };
        let [share, youtube, .., copy] = USES;
        let decision = |outputs| Decision {
            outputs,
            refused: Vec::new(),
            left_out: Vec::new(),
        };
        let mut after = decision(vec![
            output(&[copy], 5_000_000_000),
            output(&[share], 1),
            output(&[youtube], 5_000_000_000),
        ]);
        assert_eq!(after.keep_what_fits(add), Ok(()));
        let [kept] = &after.outputs[..] else {
            panic!("{after:?}");
        };
        assert_eq!(kept.uses, [share]);
        let [refused] = &after.refused[..] else {
            panic!("{after:?}");
        };
        assert_eq!(refused.uses, [copy, youtube]);

        // Before editing, it is the whole video.
        let mut before = decision(vec![output(&[], 5_000_000_000)]);
        assert_eq!(before.keep_what_fits(add), Err(refusal()));
    }
}
