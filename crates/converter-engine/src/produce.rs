//! Third time: makes a file with `ffmpeg`, and says how far it is.

use std::io::BufRead;
use std::time::Duration;

use crate::files::Unfinished;
use crate::follow::{self, End, Reports};
use crate::tools::{Program, Tools, file_argument};
use crate::{Failure, Outcome, Output, Stop, Video};

/// How far a file is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// How much of the video is converted.
    pub done: Duration,
    /// The whole video.
    pub total: Duration,
    /// The time left, at the speed so far. Unknown at the start.
    pub left: Option<Duration>,
}

impl Progress {
    /// From 0 to 1.
    pub fn share(&self) -> f64 {
        (self.done.as_secs_f64() / self.total.as_secs_f64()).min(1.0)
    }
}

/// Waits for the end, and calls `watch` about twice per second. The original is only read.
pub(crate) fn produce(
    video: &Video,
    output: &Output,
    tools: &Tools,
    stop: &Stop,
    watch: &mut dyn FnMut(Progress),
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
    watch: &mut dyn FnMut(Progress),
) -> Result<Outcome, Failure> {
    let file_error = |error: std::io::Error| Failure::File {
        detail: error.to_string(),
    };
    let unfinished = Unfinished::create(&output.name).map_err(file_error)?;
    let done = run(video, output, &unfinished, tools, stop, watch)?;
    let (file, size) = unfinished
        .finish(&output.file, &output.name)
        .map_err(file_error)?;
    // The sound and the image of a whole video can end at slightly different times.
    let margin = Duration::from_secs(1) + video.duration / 100;
    let only = done.filter(|done| *done + margin < video.duration);
    Ok(Outcome::Done { file, size, only })
}

fn run(
    video: &Video,
    output: &Output,
    unfinished: &Unfinished,
    tools: &Tools,
    stop: &Stop,
    watch: &mut dyn FnMut(Progress),
) -> Result<Option<Duration>, Failure> {
    let failed = |detail| Failure::Converter { detail };
    let mut command = tools.command(Program::Ffmpeg);
    // "-y": the unfinished file is already there, to keep its name.
    command.args(["-v", "error", "-nostdin", "-nostats", "-y"]);
    command.args(["-progress", "pipe:1"]);
    command.arg("-i").arg(file_argument(&video.path));
    let sounds = video.sounds.iter().map(|sound| sound.index);
    for index in std::iter::once(video.image.index).chain(sounds) {
        command.args(["-map", &format!("0:{index}")]);
    }
    let format = output.format;
    command.args(["-c:v", format.image.encoder]);
    command.args(format.image.options);
    command.args(["-c:a", format.sound.encoder]);
    command.args(["-f", format.container]);
    command.arg(file_argument(unfinished.path()));

    let sounds = video.sounds.iter().map(|sound| &sound.codec);
    let codecs = sounds.chain([&video.image.codec]).cloned().collect();
    let mut reports = Reports::new(video.duration, watch);
    let (written, patience) = (unfinished.path(), tools.patience);
    let errors = move |errors| cause(errors, codecs);
    match follow::run(&mut command, written, patience, stop, &mut reports, errors) {
        Err(error) => Err(failed(error.to_string())),
        Ok(End::Blocked) => Err(Failure::ConverterBlocked { after: patience }),
        Ok(End::Exited { status, .. }) if status.success() => Ok(reports.converted),
        Ok(End::Exited { status, errors }) => {
            let cause = errors.flatten();
            Err(failed(cause.unwrap_or_else(|| status.to_string())))
        }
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
