//! A file that only the user can download: the official page, then the file itself, found or
//! judged with the rights of the user. Root never receives it (docs/adr/0013), and it is never run
//! here. `system/pixodrome-downloaded-file` looks for it.

use crate::states::{LIMIT, interpret};
use crate::user_data::quoted;
use crate::{Machine, State, UndeterminedReason};

/// What part of a modification only the user can do.
#[derive(Debug)]
pub enum GuidedStep {
    /// To confirm a key on the MOK screen, at the next start.
    MokScreen,
    /// To download a file, before anything is applied.
    DownloadedFile(DownloadedFile),
}

/// The file that the commands of the session need.
#[derive(Debug)]
pub struct DownloadedFile {
    /// The official page, where the user finds it.
    pub page: String,
    /// What its name may look like, for bash, whatever the case: `Launcher*.AppImage`.
    pub names: Vec<String>,
    /// Succeeds if `$DOWNLOADED_FILE` is this file; otherwise prints why, for the user. Only reads
    /// it.
    pub check: String,
}

/// Whether a browser can be sent there: nothing else than an address, that nobody can change on
/// the way.
pub(crate) fn is_official_page(page: &str) -> bool {
    let rest = page.strip_prefix("https://");
    rest.is_some_and(|rest| {
        rest.starts_with(|c: char| c.is_ascii_alphanumeric())
            && rest.chars().all(|c| c.is_ascii_graphic())
    })
}

/// Whether it can find a file in a directory.
pub(crate) fn is_file_name(name: &str) -> bool {
    !name.is_empty() && !name.contains(['/', '\0', '\n'])
}

const SCRIPT: &str = "/usr/libexec/pixodrome/pixodrome-downloaded-file";

/// A file of the downloads folder. The same path is another file once it has changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FoundFile {
    pub path: String,
    modified: String,
}

/// Why this file cannot be used. Nothing was changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FileRefusal {
    /// There is nothing at this full path, or the user cannot see it.
    Absent,
    /// It is a directory, for example.
    NotAFile,
    /// The user has no right to read it.
    Unreadable,
    /// It is another file, or a part of it only.
    Wrong {
        /// What the check of the catalogue says, in English: the end of a sentence about this file.
        why: Option<String>,
    },
    /// The check of the catalogue gave no answer.
    NotChecked { reason: UndeterminedReason },
}

impl DownloadedFile {
    /// Those of the downloads folder of the user that have such a name, the most recent first.
    /// Empty too if nothing can tell.
    pub fn find(&self, machine: &dyn Machine) -> Vec<FoundFile> {
        let names: Vec<_> = self.names.iter().map(|name| quoted(name)).collect();
        let script = format!("{SCRIPT} find {}", names.join(" "));
        let Ok(output) = machine.run(&script, LIMIT) else {
            return Vec::new();
        };
        let mut fields = output.stdout.split_terminator('\0').map(str::to_owned);
        let mut found = Vec::new();
        while let (Some(modified), Some(path)) = (fields.next(), fields.next()) {
            found.push(FoundFile { path, modified });
        }
        found
    }

    /// Whether the file at this full path is the right one, without running it.
    pub fn judge(&self, path: &str, machine: &dyn Machine) -> Result<(), FileRefusal> {
        let not_checked = |reason| Err(FileRefusal::NotChecked { reason });
        if !path.starts_with('/') || path.contains('\0') {
            return Err(FileRefusal::Absent);
        }
        let path = quoted(path);
        let result = machine.run(&format!("{SCRIPT} judge {path}"), LIMIT);
        match result.as_ref().map(|output| output.code) {
            Ok(Some(10)) => return Err(FileRefusal::Absent),
            Ok(Some(11)) => return Err(FileRefusal::NotAFile),
            Ok(Some(12)) => return Err(FileRefusal::Unreadable),
            _ => match interpret(result, false) {
                State::Done => {}
                State::Undetermined { reason } => return not_checked(reason),
                _ => return not_checked(UndeterminedReason::CheckNotRun),
            },
        }
        let script = format!("export DOWNLOADED_FILE={path}\n{}", self.check);
        let mut printed = String::new();
        let result = machine.run(&script, LIMIT);
        let result = result.inspect(|output| printed.clone_from(&output.stdout));
        match interpret(result, false) {
            State::Done => Ok(()),
            State::Undetermined { reason } => not_checked(reason),
            _ => {
                let why = printed
                    .lines()
                    .map(str::trim)
                    .rfind(|line| !line.is_empty());
                let why = why.map(str::to_owned);
                Err(FileRefusal::Wrong { why })
            }
        }
    }
}
