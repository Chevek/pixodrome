//! Shows how far a conversion is.

use std::io::Write;

use pixodrome_converter_engine::Progress;

use crate::text;

/// In a terminal, one line that changes. Elsewhere, such as in a file, one line for each
/// tenth of the video.
pub struct Display<'a> {
    output: &'a mut dyn Write,
    in_terminal: bool,
    last_tenth: Option<u32>,
}

impl<'a> Display<'a> {
    pub fn new(output: &'a mut dyn Write, in_terminal: bool) -> Self {
        Self {
            output,
            in_terminal,
            last_tenth: None,
        }
    }

    /// The conversion goes on even if nobody reads this any more.
    pub fn show(&mut self, progress: &Progress) {
        let share = progress.done.as_secs_f64() / progress.total.as_secs_f64();
        let share = share.min(1.0);
        let text = text::progress(share, progress.left);
        if self.in_terminal {
            let _ = write!(self.output, "\r\x1b[K{text}");
            let _ = self.output.flush();
            return;
        }
        let tenth = Some((share * 10.0) as u32);
        if tenth > self.last_tenth {
            self.last_tenth = tenth;
            let _ = writeln!(self.output, "{text}");
        }
    }

    /// Before anything else is written.
    pub fn end(self) {
        if self.in_terminal {
            let _ = write!(self.output, "\r\x1b[K");
            let _ = self.output.flush();
        }
    }
}
