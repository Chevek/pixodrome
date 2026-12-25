//! What the terminal can add to the text. A text names its [`Style`] by what it
//! means, and never chooses a colour: only this file does.
//!
//! A style only repeats what a word or a symbol already says, as it disappears
//! with `NO_COLOR` or outside a terminal, and as not everyone sees the colours.

use pixodrome_engine::Machine;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// The title of a whole part, such as the report.
    Heading,
    /// The title of a modification or a leftover.
    Entry,
    /// A question to answer now.
    Question,
    /// What the user has to do, or its number in a list of steps.
    Action,
    /// What the user has to note, such as the MOK code.
    Code,
    /// Nothing is left to do.
    Done,
    /// Something is left to do, by Pixodrome or at the next start.
    ToDo,
    /// Pixodrome does not know.
    Undetermined,
    /// To read before going on, but nothing failed.
    Warning,
    Failed,
    /// In a script, the name of a command.
    CommandName,
    CommandOption,
    CommandQuoted,
    CommandComment,
}

impl Style {
    /// The states take the colours of the terminal, which its theme chooses for its
    /// background. Its blue is left out, too dark on black in several themes, and
    /// so are bold colours, which some terminals replace by others.
    ///
    /// The options and the quotes of a script have a fixed blue and orange, which
    /// themes do not change: their contrast is at least 3.8 with white, black and
    /// the dark backgrounds of GNOME and KDE, and most colour-blind people tell
    /// them apart.
    fn code(self) -> &'static str {
        match self {
            Self::Heading => "1;4",
            Self::Entry | Self::Question | Self::Code | Self::CommandName => "1",
            Self::Action => "7",
            Self::Done => "32",
            Self::ToDo => "36",
            Self::Undetermined => "35",
            Self::Warning => "33",
            Self::Failed => "31",
            Self::CommandOption => "38;5;32",
            Self::CommandQuoted => "38;5;166",
            Self::CommandComment => "3",
        }
    }
}

/// Whether an output shows the styles.
#[derive(Debug, Clone, Copy)]
pub struct Styles {
    shown: bool,
}

impl Styles {
    pub fn new(in_terminal: bool, machine: &dyn Machine) -> Self {
        // https://no-color.org: any value but an empty one.
        let refused = || machine.env_var("NO_COLOR").is_some_and(|v| !v.is_empty());
        Self {
            shown: in_terminal && !refused(),
        }
    }

    /// The whole text in this style. Its line breaks stay outside: put them around.
    pub fn paint(self, style: Style, text: &str) -> String {
        if self.shown {
            format!("\x1b[{}m{text}\x1b[0m", style.code())
        } else {
            text.into()
        }
    }

    /// Only what comes before the first colon, as in `Warning: ...`: what explains
    /// it, often long, stays easy to read. The whole text if it has no colon.
    pub fn paint_label(self, style: Style, text: &str) -> String {
        match text.split_once(':') {
            Some((label, rest)) => format!("{}:{rest}", self.paint(style, label)),
            None => self.paint(style, text),
        }
    }
}
