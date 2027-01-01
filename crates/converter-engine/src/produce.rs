//! Makes a file with `ffmpeg`.

use std::io::BufRead;
use std::os::unix::process::ExitStatusExt;
use std::process::Child;
use std::time::Duration;

use rustix::process::Signal;

use crate::files::{Unfinished, UnfinishedFolder};
use crate::follow::{self, End, Reports};
use crate::readings::{Pass, Reading, Readings};
use crate::tools::{Program, Tools, file_argument};
use crate::{Failure, Outcome, Output, Stop, Video, size_limit, tasks};

/// How far a file is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// How much of the video is converted. Two readings count for more than one.
    pub done: Duration,
    /// The whole video, counted in the same way.
    pub total: Duration,
    /// The time left, at the speed so far. Unknown at the start.
    pub left: Option<Duration>,
    /// How far the reading in progress is, if the video is read twice.
    pub reading: Option<Reading>,
}

impl Progress {
    /// From 0 to 1.
    pub fn share(&self) -> f64 {
        (self.done.as_secs_f64() / self.total.as_secs_f64()).min(1.0)
    }
}

/// What happens while a file is made.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Step {
    /// About twice per second.
    Progress(Progress),
    /// This many bytes are over the limit of a service: the file is made again, smaller.
    /// If the video is read twice, the first reading serves again.
    Again { size: u64, limit: u64 },
}

/// Waits for the end. The original is only read.
pub(crate) fn produce(
    video: &Video,
    output: &Output,
    tools: &Tools,
    stop: &Stop,
    watch: &mut dyn FnMut(Step),
) -> Outcome {
    match make(video, output, tools, stop, watch) {
        // Whatever ffmpeg answers to it.
        Err(_) if stop.is_requested() => Outcome::Stopped,
        Ok(done) => done,
        Err(failure) => Outcome::Failed(failure),
    }
}

fn make(
    video: &Video,
    output: &Output,
    tools: &Tools,
    stop: &Stop,
    watch: &mut dyn FnMut(Step),
) -> Result<Outcome, Failure> {
    let file_error = |error: std::io::Error| Failure::File {
        detail: error.to_string(),
    };
    let unfinished = Unfinished::create(&output.name).map_err(file_error)?;
    let notes = output.is_read_twice();
    let notes = notes.then(|| UnfinishedFolder::create(&output.name));
    let notes = notes.transpose().map_err(file_error)?;
    let run = |output: &Output, again: bool, watch: &mut dyn FnMut(Step)| {
        let passes = match &notes {
            None => &[Pass::Only][..],
            Some(notes) if again => &[Pass::Second(notes)],
            Some(notes) => &[Pass::First(notes), Pass::Second(notes)],
        };
        let mut readings = Readings::new(again);
        let mut done = None;
        for pass in passes {
            let mut watch = |reading| watch(Step::Progress(readings.whole(*pass, reading)));
            done = run(video, output, *pass, &unfinished, tools, stop, &mut watch)?;
        }
        let size = unfinished.size().map_err(file_error)?;
        Ok::<_, Failure>((done, size))
    };
    let (mut done, mut size) = run(output, false, watch)?;
    if let Some(limit) = output.smallest_limit().filter(|limit| size > *limit) {
        // Only once: what cannot obey would not obey better.
        if let Some(smaller) = size_limit::smaller(output, size, limit)
            && !stop.is_requested()
        {
            watch(Step::Again { size, limit });
            (done, size) = run(&smaller, true, watch)?;
        }
        if size > limit {
            return Err(Failure::OverLimit { size, limit });
        }
    }
    let (file, size) = unfinished
        .finish(&output.file, &output.name)
        .map_err(file_error)?;
    // The sound and the image of a whole video can end at slightly different times.
    let margin = Duration::from_secs(1) + video.duration / 100;
    let only = done.filter(|done| *done + margin < video.duration);
    Ok(Outcome::Done {
        file,
        size,
        only,
        card_failed: None,
    })
}

fn run(
    video: &Video,
    output: &Output,
    pass: Pass,
    unfinished: &Unfinished,
    tools: &Tools,
    stop: &Stop,
    watch: &mut dyn FnMut(Progress),
) -> Result<Option<Duration>, Failure> {
    let failed = |detail| Failure::Ffmpeg { detail };
    let by_card = output.is_by_card();
    let (tasks, memory) = tasks::choose(video, output, &tools.computer);
    let mut command = tools.command(Program::Ffmpeg);
    // The encoder of AV1 would describe itself where the errors are read.
    command.env("SVT_LOG", "1");
    if let Some(card) = output.image.as_ref().and_then(|new| new.card.as_ref()) {
        card.prepare(&mut command);
    }
    // "-y": the unfinished file is already there, to keep its name.
    command.args(["-v", "error", "-nostdin", "-nostats", "-y"]);
    command.args(["-progress", "pipe:1"]);
    let (arguments, elsewhere) = pass.arguments(video, output, tasks);
    command.args(arguments);
    command.arg(file_argument(elsewhere.unwrap_or(unfinished.path())));

    let sounds = video.sounds.iter().map(|sound| &sound.codec);
    let codecs = sounds.chain([&video.image.codec]).cloned().collect();
    let mut reports = Reports::new(video.duration, watch);
    let (written, patience) = (unfinished.path(), &tools.patience);
    let errors = move |errors| cause(errors, codecs);
    let started = |ffmpeg: &Child| tools.protection.cover(ffmpeg, memory);
    match follow::run(
        &mut command,
        started,
        written,
        patience,
        stop,
        &mut reports,
        errors,
    ) {
        Err(error) => Err(failed(error.to_string())),
        Ok(End::Blocked) => Err(Failure::FfmpegBlocked {
            after: patience.most,
        }),
        Ok(End::Exited { status, .. }) if status.success() => Ok(reports.converted),
        // A stop and a block, which use the same signal, are already known.
        Ok(End::Exited { status, .. }) if status.signal() == Some(Signal::KILL.as_raw()) => {
            Err(Failure::OutOfMemory)
        }
        Ok(End::Exited { status, errors }) => Err(match errors.flatten() {
            // In the words of the system, which ffmpeg never translates.
            Some(cause) if cause.contains("No space left on device") => Failure::DiskFull,
            Some(cause) if cause.contains("File too large") => Failure::TooLargeForDisk,
            // In those of the system, then of libx264. For a graphics card, it is its own memory,
            // or a driver that answers no better.
            Some(cause)
                if !by_card
                    && (cause.contains("Cannot allocate memory")
                        || cause.contains("malloc of size")) =>
            {
                Failure::OutOfMemory
            }
            cause => failed(cause.unwrap_or_else(|| status.to_string())),
        }),
    }
}

/// The message of `ffmpeg` that says why it fails: the first one, as the others follow from
/// it. What it says of the original comes last: it goes on in spite of a damaged image.
fn cause(errors: impl BufRead, codecs_read: Vec<String>) -> Option<String> {
    let (mut cause, mut of_original) = (None, None);
    for line in errors.split(b'\n').map_while(Result::ok) {
        let line = String::from_utf8_lossy(&line);
        // Who speaks, such as "[h264 @ 0x55c5869c7240] ", sometimes twice.
        let (mut text, mut first_speaker) = (line.trim(), None);
        while let Some((speaker, rest)) = text.strip_prefix('[').and_then(|t| t.split_once("] ")) {
            first_speaker.get_or_insert(speaker.split(' ').next().unwrap_or_default());
            text = rest;
        }
        let speaker = first_speaker.unwrap_or_default();
        let reads = speaker.starts_with("in#") || codecs_read.iter().any(|codec| codec == speaker);
        let kept = if reads { &mut of_original } else { &mut cause };
        if kept.is_none() && !text.is_empty() {
            *kept = Some(text.to_owned());
        }
    }
    cause.or(of_original)
}
