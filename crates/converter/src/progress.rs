//! Shows how far a conversion is.

use std::io::Write;

use pixodrome_converter_engine::Progress;

use crate::text;

/// In a terminal, one line that changes. Elsewhere, such as in a file, one line for each
/// tenth of the video.
pub struct Display {
    in_terminal: bool,
    last_tenth: Option<u32>,
}

impl Display {
    pub fn new(in_terminal: bool) -> Self {
        Self {
            in_terminal,
            last_tenth: None,
        }
    }

    /// `all` is what to add on the others, if there are some. The conversion goes on even if nobody reads this
    /// any more.
    pub fn show(&mut self, output: &mut dyn Write, file: &Progress, all: &str) {
        let reading = file.reading.map(|reading| text::reading(&reading));
        let text = reading.unwrap_or_default() + &text::progress(file.share(), file.left) + all;
        if self.in_terminal {
            let _ = write!(output, "\r\x1b[K{text}");
            let _ = output.flush();
            return;
        }
        let tenth = Some((file.share() * 10.0) as u32);
        if tenth > self.last_tenth {
            self.last_tenth = tenth;
            let _ = writeln!(output, "{text}");
        }
    }

    /// Before anything else is written.
    pub fn end(&mut self, output: &mut dyn Write) {
        self.last_tenth = None;
        if self.in_terminal {
            let _ = write!(output, "\r\x1b[K");
            let _ = output.flush();
        }
    }
}
