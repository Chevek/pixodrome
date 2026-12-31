//! Shows commands and scripts so that they can be read without knowing bash:
//! what they do, who runs them, then their exact text.

use std::io::{self, Write};

use pixodrome_engine::{GuidedStep, Machine, Modification, OwnAction, Uninstall};

use crate::Terminal;
use crate::bash::{Token, tokens};
use crate::style::{Style, Styles};

/// Where the package installs the scripts that the catalogue calls.
pub const SCRIPTS: &str = "/usr/libexec/pixodrome";

/// The indentation of what follows the title of an entry.
const MARGIN: usize = 3;
/// The one of a line cut by the width of the terminal: more than bash scripts
/// use, so that it is not taken for the next command.
const CUT: usize = 8;

/// What the output can show.
pub struct Display {
    /// Absent if nothing limits the lines.
    columns: Option<usize>,
    styles: Styles,
}

impl Display {
    /// Without a terminal, the text goes out as it is.
    pub fn new(terminal: Option<Terminal>, machine: &dyn Machine) -> Self {
        Self {
            styles: Styles::new(terminal.is_some(), machine),
            columns: terminal.map(|terminal| terminal.columns),
        }
    }
}

/// The commands of a modification, those of a leftover itself, or those of an uninstallation.
pub struct Steps<'a> {
    summary: &'a str,
    /// What reads its license, before the application.
    prepare: Option<&'a str>,
    commands: Option<&'a str>,
    user_commands: Option<&'a str>,
}

impl<'a> From<&'a Modification> for Steps<'a> {
    fn from(modification: &'a Modification) -> Self {
        let license = match &modification.guided {
            Some(GuidedStep::DownloadedFile(file)) => file.license.as_ref(),
            _ => None,
        };
        Self {
            summary: &modification.summary,
            prepare: license.map(|license| license.prepare.as_str()),
            commands: modification.commands.as_deref(),
            user_commands: modification.user_commands.as_deref(),
        }
    }
}

impl<'a> From<&'a OwnAction> for Steps<'a> {
    fn from(action: &'a OwnAction) -> Self {
        Self {
            summary: &action.summary,
            prepare: None,
            commands: Some(&action.commands),
            user_commands: None,
        }
    }
}

impl<'a> From<&'a Uninstall> for Steps<'a> {
    fn from(uninstall: &'a Uninstall) -> Self {
        Self {
            summary: &uninstall.summary,
            prepare: None,
            commands: uninstall.commands.as_deref(),
            user_commands: uninstall.user_commands.as_deref(),
        }
    }
}

impl Steps<'_> {
    pub fn without_preparation(self) -> Self {
        Self {
            prepare: None,
            ..self
        }
    }

    /// One block for each step, under the title of an entry.
    pub fn write(&self, output: &mut dyn Write, display: &Display) -> io::Result<()> {
        let summary = format!("What the commands do: {}", self.summary);
        write_text(output, display, &summary)?;
        if let Some(commands) = self.prepare {
            let when = "In your session, to read its license before applying:";
            write_text(output, display, when)?;
            write_script(output, display, MARGIN + 4, commands)?;
        }
        if let Some(commands) = self.commands {
            write_text(output, display, "As administrator:")?;
            write_script(output, display, MARGIN + 4, commands)?;
        }
        if let Some(commands) = self.user_commands {
            write_text(output, display, "In your session:")?;
            write_script(output, display, MARGIN + 4, commands)?;
        }
        for name in self.scripts() {
            let how = format!("To read this script of Pixodrome: pixodrome-cli script {name}");
            write_text(output, display, &how)?;
        }
        Ok(())
    }

    /// The names of the scripts of Pixodrome that the commands use, each once.
    fn scripts(&self) -> Vec<&str> {
        let in_name = |c: char| c.is_ascii_alphanumeric() || "-_.".contains(c);
        let mut names = Vec::new();
        let commands = [self.prepare, self.commands, self.user_commands];
        for commands in commands.into_iter().flatten() {
            for (at, _) in commands.match_indices(SCRIPTS) {
                let Some(rest) = commands[at + SCRIPTS.len()..].strip_prefix('/') else {
                    continue;
                };
                let name = &rest[..rest.find(|c| !in_name(c)).unwrap_or(rest.len())];
                if !name.is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        names
    }
}

/// A bash script, whole, after this many spaces.
pub fn write_script(
    output: &mut dyn Write,
    display: &Display,
    margin: usize,
    script: &str,
) -> io::Result<()> {
    let tokens = tokens(script);
    let mut start = 0;
    for line in script.strip_suffix('\n').unwrap_or(script).split('\n') {
        let line: Vec<_> = line.chars().collect();
        let end = start + line.len();
        write_line(output, display, margin, &line, &tokens[start..end])?;
        start = end + 1;
    }
    Ok(())
}

/// A line under the title of an entry.
pub fn write_text(output: &mut dyn Write, display: &Display, text: &str) -> io::Result<()> {
    let text: Vec<_> = text.chars().collect();
    let tokens = vec![Token::Plain; text.len()];
    write_line(output, display, MARGIN, &text, &tokens)
}

/// Cuts the line between two words if it can, and only then inside a word.
fn write_line(
    output: &mut dyn Write,
    display: &Display,
    margin: usize,
    line: &[char],
    tokens: &[Token],
) -> io::Result<()> {
    let Some(first) = line.iter().position(|c| *c != ' ') else {
        return writeln!(output);
    };
    let mut indent = margin + first;
    let columns = display.columns.unwrap_or(usize::MAX);
    // On a very narrow terminal, half of it stays for the text.
    let next_indent = (indent + CUT).min(columns / 2);
    let (mut line, mut tokens) = (&line[first..], &tokens[first..]);
    loop {
        let room = columns.saturating_sub(indent).max(1);
        let cut = if line.len() <= room {
            line.len()
        } else {
            let space = line[..=room].iter().rposition(|c| *c == ' ');
            space.filter(|at| *at > 0).unwrap_or(room)
        };
        write!(output, "{:indent$}", "")?;
        write_styled(output, display, &line[..cut], &tokens[..cut])?;
        writeln!(output)?;
        let spaces = line[cut..].iter().take_while(|c| **c == ' ').count();
        (line, tokens) = (&line[cut + spaces..], &tokens[cut + spaces..]);
        if line.is_empty() {
            return Ok(());
        }
        indent = next_indent;
    }
}

fn write_styled(
    output: &mut dyn Write,
    display: &Display,
    text: &[char],
    tokens: &[Token],
) -> io::Result<()> {
    let mut start = 0;
    for run in tokens.chunk_by(|one, next| one == next) {
        let part: String = text[start..start + run.len()].iter().collect();
        start += run.len();
        match style(run[0]) {
            Some(style) => write!(output, "{}", display.styles.paint(style, &part))?,
            None => write!(output, "{part}")?,
        }
    }
    Ok(())
}

/// They only repeat what a character already shows: `-`, a quote or `#`.
fn style(token: Token) -> Option<Style> {
    match token {
        Token::Plain => None,
        Token::Command => Some(Style::CommandName),
        Token::Comment => Some(Style::CommandComment),
        Token::Option => Some(Style::CommandOption),
        Token::Quoted => Some(Style::CommandQuoted),
    }
}
