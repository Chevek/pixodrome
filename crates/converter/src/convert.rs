//! Converts videos: shows what will be made, asks, then follows the work until the report.

use std::io::{self, BufRead};
use std::path::PathBuf;

use pixodrome_converter_engine::{
    Batch, Completion, Event, Refusal, Report, Request, Stop, Tools, prepare,
};

use crate::{Exit, signals};

/// How the command says all this: [`crate::sentences`] or [`crate::json`]. Before the work,
/// an error ends the command. After its start, it goes on even if nobody reads any more.
pub trait View {
    /// Nothing can be converted, whatever the video.
    fn refused(&mut self, videos: &[PathBuf], refusal: &Refusal) -> io::Result<()>;
    fn decided(&mut self, batch: &Batch) -> io::Result<()>;
    /// The space is missing on a disk, so nothing starts.
    fn disk_full(&mut self, batch: &Batch) -> io::Result<()>;
    fn ask(&mut self, batch: &Batch) -> io::Result<()>;
    fn declined(&mut self) -> io::Result<()>;
    fn event(&mut self, batch: &Batch, event: &Event);
    fn report(&mut self, report: &Report);
}

pub fn convert(
    videos: &[PathBuf],
    request: &Request,
    agreed: bool,
    input: &mut dyn BufRead,
    view: &mut dyn View,
) -> io::Result<Exit> {
    let prepared = Tools::find().and_then(|mut tools| {
        if let Some(patience) = crate::patience() {
            tools.patience = patience;
        }
        if let Some(computer) = crate::computer() {
            tools.computer = computer;
        }
        let batch = prepare(videos, request, &tools)?;
        Ok((tools, batch))
    });
    let (tools, batch) = match prepared {
        Ok(prepared) => prepared,
        Err(refusal) => {
            view.refused(videos, &refusal)?;
            return Ok(Exit::NothingConverted);
        }
    };
    view.decided(&batch)?;
    if batch.full_disk().is_some() {
        view.disk_full(&batch)?;
        return Ok(Exit::NothingConverted);
    }
    if !agreed && batch.to_convert() > 0 {
        view.ask(&batch)?;
        if !agrees(input)? {
            view.declined()?;
            return Ok(Exit::NothingConverted);
        }
    }

    let stop = Stop::default();
    // Not before: during the question, a signal ends the command as usual.
    signals::ask_to_stop(&stop)?;
    let report = batch.convert(&tools, &stop, &mut |event| view.event(&batch, &event));
    view.report(&report);
    Ok(match report.completion() {
        Completion::Whole => Exit::Success,
        Completion::Partial => Exit::Incomplete,
        Completion::Nothing => Exit::NothingConverted,
    })
}

/// Only a clear yes agrees.
fn agrees(input: &mut dyn BufRead) -> io::Result<bool> {
    let mut answer = String::new();
    input.read_line(&mut answer)?;
    Ok(["y", "yes"].contains(&answer.trim().to_lowercase().as_str()))
}
