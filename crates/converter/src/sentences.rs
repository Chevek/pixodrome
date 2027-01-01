//! Says to a person what is decided, how far it is, and what became of each video. The words
//! are in `text.rs`.

use std::io::{self, Write};
use std::path::{Path, PathBuf};

use pixodrome_converter_engine::{Batch, Event, Outcome, Refusal, Report};

use crate::convert::View;
use crate::progress::Display;
use crate::text;

pub struct Sentences<'a> {
    pub output: &'a mut dyn Write,
    pub errors: &'a mut dyn Write,
    pub display: Display,
}

impl View for Sentences<'_> {
    fn refused(&mut self, videos: &[PathBuf], refusal: &Refusal) -> io::Result<()> {
        let video = videos.first().map_or(Path::new(""), PathBuf::as_path);
        let advice = text::advice(refusal);
        write!(self.errors, "{}{advice}", text::refusal(video, refusal))
    }

    fn decided(&mut self, batch: &Batch) -> io::Result<()> {
        for planned in &batch.videos {
            if let Ok(plan) = &planned.plan {
                write!(self.output, "{}", text::decision(plan, &batch.wanted))?;
                if batch.videos.len() > 1 {
                    writeln!(self.output)?;
                }
            }
        }
        write!(self.output, "{}", text::whole_decision(batch))?;
        self.output.flush()?;
        // Once each, after all the reasons.
        let mut advices = Vec::new();
        for planned in &batch.videos {
            if let Err(refusal) = &planned.plan {
                write!(self.errors, "{}", text::refusal(&planned.path, refusal))?;
                let advice = text::advice(refusal);
                if !advices.contains(&advice) {
                    advices.push(advice);
                }
            }
        }
        write!(self.errors, "{}", advices.concat())
    }

    fn disk_full(&mut self, batch: &Batch) -> io::Result<()> {
        match batch.full_disk() {
            Some(disk) => write!(self.errors, "{}", text::disk_full(disk, batch.to_convert())),
            None => Ok(()),
        }
    }

    fn ask(&mut self, batch: &Batch) -> io::Result<()> {
        write!(self.output, "\n{} [y/N] ", text::question(batch))?;
        self.output.flush()
    }

    fn declined(&mut self) -> io::Result<()> {
        writeln!(self.output, "\nNothing was converted.")
    }

    fn event(&mut self, batch: &Batch, event: &Event) {
        let several = batch.to_convert() > 1;
        match event {
            Event::Started { number, .. } => {
                if several {
                    let path = &batch.videos[*number].path;
                    let before = batch.videos[..*number].iter();
                    let position = before.filter(|video| !video.outputs().is_empty()).count();
                    let title = text::title(position + 1, batch.to_convert(), path);
                    let _ = write!(self.output, "\n{title}");
                }
            }
            Event::Progress { file, all, .. } => {
                let all = several.then_some(all);
                self.display.show(self.output, file, all);
            }
            Event::Finished { .. } => self.display.end(self.output),
        }
    }

    fn report(&mut self, report: &Report) {
        // All is already said if there was nothing to convert.
        if report
            .videos
            .iter()
            .all(|video| video.planned.outputs().is_empty())
        {
            return;
        }
        let _ = writeln!(self.output);
        for reported in &report.videos {
            let path = &reported.planned.path;
            let plan = match &reported.planned.plan {
                Ok(plan) => plan,
                Err(refusal) => {
                    let _ = write!(self.errors, "{}", text::refusal(path, refusal));
                    continue;
                }
            };
            if plan.is_already_read() {
                let _ = write!(self.output, "{}", text::already_read(path));
            }
            for outcome in &reported.outcomes {
                let _ = match outcome {
                    Outcome::Done { file, size, only } => {
                        let _ = write!(self.output, "{}", text::done(file, *size));
                        let only = only.map(|only| text::only(only, plan.video.duration));
                        write!(self.errors, "{}", only.unwrap_or_default())
                    }
                    Outcome::Failed(failure) => {
                        write!(self.errors, "{}", text::failure(path, failure))
                    }
                    Outcome::Stopped => write!(self.errors, "{}", text::stopped(path)),
                };
            }
        }
        if report.videos.len() > 1 {
            let whole = report.videos.iter().filter(|video| video.is_whole());
            let (converted, already_read): (Vec<_>, Vec<_>) =
                whole.partition(|video| !video.outcomes.is_empty());
            let count = text::count(converted.len(), already_read.len(), report.videos.len());
            let _ = write!(self.output, "{count}");
        }
    }
}
