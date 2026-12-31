//! Cuts the long lines between two words, where a terminal cuts anywhere.

use std::io::{self, Write};
use std::ops::Range;

use pixodrome_engine::{
    FOLLOW_DEFAULT_KERNEL, REBUILD_DRIVER, REBUILD_OTHER_MODULES, REMOVE_REFUSED_KERNELS,
    REMOVE_SUPERSEDED_KERNEL, SHOW_DEFAULT_ENTRY,
};

use crate::driver_module::SHOW_MENU;
use crate::eac::{MAKE_ENTRY_AGAIN, REMOVE_OPTIONS};
use crate::firmware_updates::UPDATE_FIRMWARE;
use crate::remote::FORGET_FIRMWARE;
use crate::text::UPDATE_WITH_DNF;
use crate::update::SHOW_UPDATES;

/// The commands that a text tells to run. Pasted in two parts, they would do something
/// else: they stay whole, even if the terminal then cuts them, which a copy ignores. A test
/// finds in the texts those that are missing here.
const WHOLE: &[&str] = &[
    REMOVE_REFUSED_KERNELS,
    REMOVE_SUPERSEDED_KERNEL,
    FOLLOW_DEFAULT_KERNEL,
    SHOW_DEFAULT_ENTRY,
    SHOW_MENU,
    "systemctl reboot",
    "systemctl reboot --firmware-setup",
    FORGET_FIRMWARE,
    "systemctl status 'akmods@*'",
    REBUILD_DRIVER,
    REBUILD_OTHER_MODULES,
    "pixodrome-cli apply --resume",
    "pixodrome-cli apply --forget",
    "mokutil --list-enrolled",
    "sudo mokutil --enable-validation",
    "sudo mokutil --delete",
    MAKE_ENTRY_AGAIN,
    SHOW_UPDATES,
    UPDATE_WITH_DNF,
    UPDATE_FIRMWARE,
    "sudo dnf offline clean",
    "sudo dnf system-upgrade reboot",
    "sudo journalctl --unit=dnf5-offline-transaction.service",
    "dnf history info",
    "flatpak update",
    "tuned-adm active",
    "sudo tuned-adm profile",
];

/// Those that end with a word of the text or of this computer: it stays with them.
const WHOLE_WITH_NEXT_WORD: &[&str] = &[
    "pixodrome-cli ",
    "pixodrome-cli apply --add ",
    REMOVE_OPTIONS,
];

/// Before a line that the user pastes elsewhere, alone on its line: it stays whole too.
pub const TO_COPY: &str = "    ";

/// An output that fits its lines in these columns. What fits goes out as it is.
pub struct Wrapped<'a> {
    output: &'a mut dyn Write,
    columns: usize,
    /// The line in progress.
    line: Vec<u8>,
}

impl<'a> Wrapped<'a> {
    pub fn new(output: &'a mut dyn Write, columns: usize) -> Self {
        Self {
            output,
            columns,
            line: Vec::new(),
        }
    }

    /// Gives what is left, without its end of line. To call at the end.
    pub fn write_rest(&mut self) -> io::Result<()> {
        let line = std::mem::take(&mut self.line);
        self.output
            .write_all(cut(&String::from_utf8_lossy(&line), self.columns).as_bytes())
    }
}

impl Write for Wrapped<'_> {
    fn write(&mut self, text: &[u8]) -> io::Result<usize> {
        for part in text.split_inclusive(|byte| *byte == b'\n') {
            match part.strip_suffix(b"\n") {
                Some(end) => {
                    self.line.extend(end);
                    self.write_rest()?;
                    self.output.write_all(b"\n")?;
                }
                None => self.line.extend(part),
            }
        }
        Ok(text.len())
    }

    /// A question waits for its answer on its line. The user ends this line.
    fn flush(&mut self) -> io::Result<()> {
        self.write_rest()?;
        self.output.flush()
    }
}

/// The characters of a line that show, each with the style codes just before it, then
/// the last codes.
fn shown(line: &str) -> (Vec<(&str, char)>, &str) {
    let mut shown = Vec::new();
    let mut rest = line;
    loop {
        let mut codes = 0;
        while rest[codes..].starts_with("\x1b[") {
            let end = rest[codes..].find('m');
            codes = end.map_or(rest.len(), |end| codes + end + 1);
        }
        let Some(character) = rest[codes..].chars().next() else {
            return (shown, rest);
        };
        shown.push((&rest[..codes], character));
        rest = &rest[codes + character.len_utf8()..];
    }
}

/// This line as [`Wrapped`] writes it: on several ones if it is too long.
pub fn cut(line: &str, columns: usize) -> String {
    let (shown, last_codes) = shown(line);
    let text: Vec<char> = shown.iter().map(|(_, character)| *character).collect();
    if text.len() <= columns {
        return line.to_owned();
    }
    let (first, next) = starts(&text, columns);
    let lines = lines(&text, first, columns, columns - next.chars().count());

    let mut result = String::new();
    let mut style = String::new();
    let mut current = 0;
    for (at, (codes, character)) in shown.into_iter().enumerate() {
        if lines.get(current + 1).is_some_and(|line| line.start == at) {
            current += 1;
            // A style, such as an underline, must not reach the start of the next line.
            let end = if style.is_empty() { "" } else { "\x1b[0m" };
            result += &format!("{end}\n{next}{style}");
        }
        result += codes;
        for code in codes.split_inclusive('m') {
            if code == "\x1b[0m" {
                style.clear();
            } else {
                style += code;
            }
        }
        // Not the spaces where the line is cut.
        if lines[current].contains(&at) {
            result.push(character);
        }
    }
    result + last_codes
}

/// How many characters come before the first word, bullet or number included, and what
/// comes before the following lines, to put them under it. The output of a command keeps
/// its bar.
fn starts(text: &[char], columns: usize) -> (usize, String) {
    let spaces = |from: usize| text[from..].iter().take_while(|c| **c == ' ').count();
    let indent = spaces(0);
    let digits = text[indent..].iter().take_while(|c| c.is_ascii_digit());
    let marker = match (digits.count(), text.get(indent)) {
        (0, Some('-' | '|')) => 1,
        (digits, _) if digits > 0 && text.get(indent + digits) == Some(&'.') => digits + 1,
        _ => 0,
    };
    let after = spaces(indent + marker);
    if marker == 0 || after == 0 {
        return (indent, " ".repeat(indent.min(columns / 2)));
    }
    let first = indent + marker + after;
    let next = if text[indent] == '|' {
        format!("{}| ", " ".repeat(indent))
    } else {
        " ".repeat(first)
    };
    // On a very narrow terminal, half of it stays for the text.
    (first, next.chars().take(columns / 2).collect())
}

/// Where each line starts and ends. A word longer than a line, such as a path, is not cut.
fn lines(text: &[char], first: usize, columns: usize, next_columns: usize) -> Vec<Range<usize>> {
    let whole = whole(text);
    let is_word = |at: &usize| text[*at] != ' ';
    // Between two words, and only there.
    let is_break =
        |at: &usize| !is_word(at) && is_word(&(at - 1)) && !whole.iter().any(|w| w.contains(at));
    let last_word = (0..text.len()).rfind(is_word).unwrap_or(0);

    let mut lines = Vec::new();
    let (mut start, mut from, mut room) = (0, first + 1, columns);
    while text.len() - start > room {
        let fits = (from..=start + room).rfind(|at| *at < last_word && is_break(at));
        let Some(end) = fits.or_else(|| (start + room..last_word).find(is_break)) else {
            break;
        };
        lines.push(start..end);
        start = (end..text.len()).find(is_word).unwrap_or(text.len());
        (from, room) = (start + 1, next_columns);
    }
    lines.push(start..text.len());
    lines
}

/// Where the commands to keep whole are.
fn whole(text: &[char]) -> Vec<Range<usize>> {
    if text.iter().take_while(|c| **c == ' ').count() == TO_COPY.len() {
        return std::iter::once(0..text.len()).collect();
    }
    let mut found: Vec<_> = WHOLE
        .iter()
        .flat_map(|command| places(text, command))
        .collect();
    for place in WHOLE_WITH_NEXT_WORD
        .iter()
        .flat_map(|start| places(text, start))
    {
        let word = &text[place.end..];
        let length = match word.split_first() {
            Some(('\'', quoted)) => quoted.iter().position(|c| *c == '\'').map(|end| end + 2),
            _ => word.iter().position(|c| *c == ' '),
        };
        found.push(place.start..place.end + length.unwrap_or(word.len()));
    }
    found
}

fn places(text: &[char], command: &str) -> Vec<Range<usize>> {
    let command: Vec<char> = command.chars().collect();
    let windows = text.windows(command.len()).enumerate();
    windows
        .filter(|(_, part)| *part == command)
        .map(|(at, part)| at..at + part.len())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::{Path, PathBuf};

    use super::*;

    fn wrapped(text: &str, columns: usize) -> String {
        let mut output = Vec::new();
        let mut wrapped = Wrapped::new(&mut output, columns);
        wrapped.write_all(text.as_bytes()).unwrap();
        wrapped.write_rest().unwrap();
        String::from_utf8(output).unwrap()
    }

    #[test]
    fn never_cuts_a_line_to_paste_elsewhere() {
        let line = "    env STUDIO=1 %command%\n";
        assert_eq!(wrapped(line, 10), line);
    }

    #[test]
    fn cuts_between_two_words_and_puts_the_rest_under_the_first() {
        for (text, expected) in [
            ("one two three\n", "one two\nthree\n"),
            ("one two\n", "one two\n"),
            ("one two  three\n", "one two\nthree\n"),
            ("   one two three\n", "   one\n   two\n   three\n"),
            ("- one two three\n", "- one two\n  three\n"),
            (" - one two three\n", " - one\n   two\n   three\n"),
            (
                "1. one two\n\n12. one two\n",
                "1. one\n   two\n\n12. one\n    two\n",
            ),
            ("| one two three\n", "| one two\n| three\n"),
            // Neither a bullet nor a number.
            ("-one two three\n", "-one two\nthree\n"),
            ("2.0 two three\n", "2.0 two\nthree\n"),
            // The accents and the like count for one.
            ("été… été é\n", "été… été\né\n"),
        ] {
            assert_eq!(wrapped(text, 9), expected, "{text}");
        }
    }

    #[test]
    fn keeps_whole_what_is_to_copy() {
        let path = "/home/test/some.log";
        assert_eq!(
            wrapped(&format!("Log: {path}\n"), 10),
            format!("Log:\n{path}\n")
        );
        assert_eq!(
            wrapped(&format!("{path} is it\n"), 10),
            format!("{path}\nis it\n")
        );
        let with_next_word = [
            "pixodrome-cli eac".to_owned(),
            "pixodrome-cli apply --add nvidia-signed-580xx".to_owned(),
            format!("{REMOVE_OPTIONS}iommu=off"),
            format!("{REMOVE_OPTIONS}'iommu=off iommu=off'"),
        ];
        let with_next_word = with_next_word.iter().map(String::as_str);
        for command in WHOLE.iter().copied().chain(with_next_word) {
            let expected = format!("Run\n{command}\nnow.\n");
            assert_eq!(wrapped(&format!("Run {command} now.\n"), 10), expected);
        }
    }

    /// The code of this directory and of those in it, without comments nor unit tests, each
    /// text on one line.
    fn texts(directory: &Path, found: &mut Vec<(PathBuf, String)>) {
        for entry in fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                texts(&path, found);
            } else {
                let code = fs::read_to_string(&path).unwrap();
                let code = code.split("#[cfg(test)]").next().unwrap();
                let mut text = String::new();
                for line in code.lines().map(str::trim_start) {
                    if line.starts_with("//") {
                        continue;
                    }
                    match line.strip_suffix('\\') {
                        Some(start) => text += start,
                        None => text += &format!("{line}\n"),
                    }
                }
                found.push((path, text));
            }
        }
    }

    #[test]
    fn every_command_of_a_text_stays_whole() {
        // What Pixodrome runs itself has its words apart, or no "sudo".
        let programs = [
            "sudo ",
            "dnf ",
            "flatpak ",
            "fwupdmgr ",
            "journalctl ",
            "mokutil ",
            "pixodrome-cli ",
            "systemctl ",
            "tuned-adm ",
        ];
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
        let mut missing = Vec::new();
        for (name, programs) in [("cli", &programs[..]), ("engine", &programs[..1])] {
            let mut files = Vec::new();
            texts(&crates.join(name).join("src"), &mut files);
            assert!(!files.is_empty());
            for (path, text) in files {
                for line in text.lines() {
                    // As the terminal gets it.
                    let line = line.replace("\\\\", "\\").replace("\\\"", "\"");
                    let line: Vec<char> = line.chars().collect();
                    let whole = whole(&line);
                    // An option that follows would be cut from its command.
                    let stays_whole = |at: usize| {
                        let ends = whole.iter().filter(|range| range.contains(&at));
                        let end = ends.map(|range| range.end).max();
                        end.is_some_and(|end| !line[end..].starts_with(&[' ', '-']))
                    };
                    for place in programs.iter().flat_map(|name| places(&line, name)) {
                        let is_start = place.start == 0
                            || !matches!(line[place.start - 1], '-' | '_' | '/' | '.' | 'a'..='z');
                        let after_sudo = line[..place.start].ends_with(&['s', 'u', 'd', 'o', ' ']);
                        if is_start && !after_sudo && !stays_whole(place.start) {
                            let command: String = line[place.start..].iter().take(70).collect();
                            missing.push(format!("{}: {command}", path.display()));
                        }
                    }
                }
            }
        }
        assert!(
            missing.is_empty(),
            "a narrow terminal would cut these commands, add them to WHOLE:\n{}",
            missing.join("\n")
        );
    }

    #[test]
    fn a_style_does_not_reach_the_start_of_the_next_line() {
        assert_eq!(
            wrapped("- \x1b[1;4mone two\x1b[0m three\n", 7),
            "- \x1b[1;4mone\x1b[0m\n  \x1b[1;4mtwo\x1b[0m\n  three\n"
        );
        // The codes take no room.
        let short = "\x1b[1mone\x1b[0m two\n";
        assert_eq!(wrapped(short, 7), short);
    }

    #[test]
    fn a_question_keeps_the_space_before_its_answer() {
        let mut output = Vec::new();
        let mut wrapped = Wrapped::new(&mut output, 8);
        write!(wrapped, "Do you agree? [y/N] ").unwrap();
        wrapped.flush().unwrap();
        writeln!(wrapped, "Go on").unwrap();
        assert_eq!(output, b"Do you\nagree?\n[y/N] Go on\n");
    }

    #[test]
    fn a_very_narrow_terminal_keeps_all_the_words() {
        for columns in 1..12 {
            let text = wrapped("      - one two three\n", columns);
            let words: Vec<_> = text.split_whitespace().collect();
            assert_eq!(words, ["-", "one", "two", "three"], "{columns}");
        }
    }
}
