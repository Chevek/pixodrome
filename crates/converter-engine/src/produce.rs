//! Third time: makes a file with `ffmpeg`, and says how far it is.

use std::io::{BufRead, BufReader};
use std::process::Stdio;
use std::thread;
use std::time::Duration;

use crate::files::Unfinished;
use crate::tools::{Program, Tools, file_argument};
use crate::{Failure, Outcome, Output, Video};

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

/// Waits for the end, and calls `watch` about twice per second. The original is only read.
pub fn produce(
    video: &Video,
    output: &Output,
    tools: &Tools,
    watch: &mut dyn FnMut(Progress),
) -> Outcome {
    match make(video, output, tools, watch) {
        Ok(done) => done,
        Err(failure) => Outcome::Failed(failure),
    }
}

fn make(
    video: &Video,
    output: &Output,
    tools: &Tools,
    watch: &mut dyn FnMut(Progress),
) -> Result<Outcome, Failure> {
    let file_error = |error: std::io::Error| Failure::File {
        detail: error.to_string(),
    };
    let unfinished = Unfinished::create(&output.name).map_err(file_error)?;
    let done = run(video, output, &unfinished, tools, watch)?;
    let (file, size) = unfinished.finish(&output.name).map_err(file_error)?;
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

    let mut ffmpeg = command
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| failed(error.to_string()))?;
    let progress = ffmpeg.stdout.take().expect("asked for just above");
    let errors = ffmpeg.stderr.take().expect("asked for just above");
    let sounds = video.sounds.iter().map(|sound| &sound.codec);
    let codecs = sounds.chain([&video.image.codec]).cloned().collect();
    // Apart: a full pipe would block ffmpeg.
    let cause = thread::spawn(move || cause(BufReader::new(errors), codecs));
    let done = follow(BufReader::new(progress), video.duration, watch);
    let status = ffmpeg.wait().map_err(|error| failed(error.to_string()))?;
    let cause = cause.join().ok().flatten();
    if status.success() {
        Ok(done)
    } else {
        Err(failed(cause.unwrap_or_else(|| status.to_string())))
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

/// Reads what `ffmpeg -progress` writes for programs: lines such as `out_time_us=4000000`,
/// each report ended by `progress=`. Gives how much was converted in the end, if it is known.
fn follow(
    reports: impl BufRead,
    total: Duration,
    watch: &mut dyn FnMut(Progress),
) -> Option<Duration> {
    let (mut done, mut speed) = (None, None);
    for line in reports.lines().map_while(Result::ok) {
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let value = value.trim();
        match key {
            // "N/A" before the first image.
            "out_time_us" => done = value.parse().ok().map(Duration::from_micros),
            // How many times faster than the video plays, since the start: "2.5x".
            "speed" => {
                let number = value.strip_suffix('x').and_then(|v| v.parse::<f64>().ok());
                speed = number.filter(|speed| *speed > 0.0);
            }
            "progress" => {
                if let Some(done) = done {
                    watch(Progress {
                        done,
                        total,
                        left: speed.and_then(|speed| {
                            let left = total.saturating_sub(done).as_secs_f64();
                            Duration::try_from_secs_f64(left / speed).ok()
                        }),
                    });
                }
            }
            _ => {}
        }
    }
    done
}
