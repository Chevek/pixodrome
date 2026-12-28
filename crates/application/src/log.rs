//! The log of an application or of a preliminary update, written as it happens.

use std::io::{self, Write};
use std::time::{Instant, SystemTime};

use serde_json::Value;

use crate::Event;
use crate::log_file::utc;

/// Writes a text that a person can read: the seconds since the start, then what
/// happened. An event that it does not know is written whole, so a new one needs
/// nothing here. A secret one cannot be: see [`crate::Secret`].
pub struct Log<W: Write> {
    output: W,
    start: Instant,
    step_start: Instant,
    incomplete: bool,
}

impl<W: Write> Log<W> {
    /// Writes the first line, to know at once whether the log is possible.
    pub fn new(mut output: W) -> io::Result<Self> {
        let version = env!("CARGO_PKG_VERSION");
        let [date, time, _] = utc(SystemTime::now());
        let first = format!("Pixodrome {version}, log started on {date} {time} UTC\n");
        output.write_all(first.as_bytes())?;
        output.flush()?;
        let now = Instant::now();
        Ok(Self {
            output,
            start: now,
            step_start: now,
            incomplete: false,
        })
    }

    pub fn get_ref(&self) -> &W {
        &self.output
    }

    pub(crate) fn into_inner(self) -> W {
        self.output
    }

    /// Adds an event, unless it is secret. Says whether the log has just become
    /// incomplete, only once.
    #[must_use]
    pub fn write(&mut self, event: &Event) -> bool {
        // The serialisation of a secret event is an error.
        let Ok(Value::Object(mut fields)) = serde_json::to_value(event) else {
            return false;
        };
        let name = fields.remove("event").unwrap_or_default();
        let name = name.as_str().unwrap_or_default();
        let text = match event {
            Event::Output { line, .. } => format!("| {line}"),
            Event::StepFinished { .. } => {
                let duration = self.step_start.elapsed().as_secs_f64();
                format!("{name} {} after {duration:.3} s", Value::Object(fields))
            }
            _ => format!("{name} {}", Value::Object(fields)),
        };
        if matches!(event, Event::StepStarted { .. }) {
            self.step_start = Instant::now();
        }
        let elapsed = format!("{:9.3}", self.start.elapsed().as_secs_f64());
        let mut written = self.line(&elapsed, &text);
        if !matches!(event, Event::Output { .. }) {
            // Even a crash of the whole system must leave the steps.
            written = written.and_then(|()| self.output.flush());
        }
        self.failed(written)
    }

    /// Adds the commands of a step, before they run. Same answer as
    /// [`Self::write`].
    #[must_use]
    pub fn write_commands(&mut self, commands: &str) -> bool {
        let mut lines = commands.trim().lines();
        let written = lines.try_for_each(|line| self.line("", &format!("$ {line}")));
        let written = written.and_then(|()| self.output.flush());
        self.failed(written)
    }

    fn line(&mut self, time: &str, text: &str) -> io::Result<()> {
        let mut line = format!("{time:9} ");
        for c in text.chars() {
            // They would command the terminal that shows the log.
            if c.is_control() && c != '\t' {
                line.extend(c.escape_default());
            } else {
                line.push(c);
            }
        }
        line.push('\n');
        self.output.write_all(line.as_bytes())
    }

    fn failed(&mut self, written: io::Result<()>) -> bool {
        written.is_err() && !std::mem::replace(&mut self.incomplete, true)
    }
}
