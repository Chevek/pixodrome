//! What an application and an uninstallation show in the same way: each event as it comes, then why
//! there is no report.

use std::io::{self, Write};

use pixodrome_application::Event;
use pixodrome_application::session::Ending;

use crate::style::{Style, Styles};

/// Shows each event of what root and the session do. Once started, it goes on even if nobody reads
/// the output.
pub struct Followed<'a> {
    output: &'a mut dyn Write,
    written: io::Result<()>,
    /// The step whose commands are running.
    in_progress: Option<String>,
}

impl<'a> Followed<'a> {
    pub fn new(output: &'a mut dyn Write) -> Self {
        Self {
            output,
            written: Ok(()),
            in_progress: None,
        }
    }

    /// `write` receives the step whose commands are running.
    pub fn tell(
        &mut self,
        event: &Event,
        write: impl FnOnce(&mut dyn Write, Option<&str>) -> io::Result<()>,
    ) {
        match event {
            Event::StepStarted { id, .. } | Event::SessionStepStarted { id } => {
                self.in_progress = Some(id.clone());
            }
            Event::StepFinished { .. } => self.in_progress = None,
            _ => {}
        }
        if self.written.is_ok() {
            self.written =
                write(self.output, self.in_progress.as_deref()).and_then(|()| self.output.flush());
        }
    }

    /// Whether all of it could be written.
    pub fn written(self) -> io::Result<()> {
        self.written
    }
}

/// Says `why` it ended without a report.
pub fn write_why(
    ending: &Ending,
    why: &str,
    error_styles: Styles,
    errors: &mut dyn Write,
) -> io::Result<()> {
    let style = match ending {
        Ending::Dismissed => Style::Warning,
        _ => Style::Failed,
    };
    writeln!(errors, "{}", error_styles.paint_label(style, why))
}
