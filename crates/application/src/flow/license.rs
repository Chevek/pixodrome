//! The license that comes in a file that the user has downloaded: shown and accepted before
//! anything is installed. Right after [`super::FileQuestion`], for software that declares one.
//!
//! Each step gives the next one, so that none can be forgotten: the space that it takes, the
//! preparation of the file, then the question. Without an agreement, [`super::left_out`] leaves this
//! software out.

use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

use pixodrome_engine::{LICENSE_TEXT, License, Machine, Modification, Space};

use super::FileQuestion;
use crate::in_session::Agreement;
use crate::prepared::Prepared;
use crate::{GivenFiles, LicenseProblem, SessionExecutor, StepFile};

/// Much longer than any license.
const LONGEST: u64 = 4 * 1024 * 1024;

/// What comes before the question: taking the license out of the file, which can take minutes.
pub struct Preparation<'a> {
    pub modification: &'a Modification,
    /// To tell before [`Self::run`]. There is enough.
    pub space: Space,
    license: &'a License,
    file: String,
}

/// Whether the license is still to accept, once [`Preparation::run`] has read it.
pub enum LicenseStatus<'a> {
    /// This text was not accepted yet, or it has changed since.
    ToAccept(LicenseQuestion<'a>),
    /// The user has already accepted this very text: there is nothing to ask.
    AlreadyAccepted,
}

/// "Do you accept this license?"
pub struct LicenseQuestion<'a> {
    pub modification: &'a Modification,
    /// The whole text, as it is in the file: remove its control characters before showing it.
    pub text: String,
    prepared: Prepared,
}

/// The answer to a [`LicenseQuestion`]. Enter, a closed window or no answer is the default one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum LicenseAnswer {
    Accepted,
    /// Goes on without this software, what needs it and what only it needs: see
    /// [`super::left_out`].
    #[default]
    Refused,
}

impl<'a> FileQuestion<'a> {
    /// Once the file is given: `None` if this software declares no license, or if there is no file.
    /// An error tells why the license will not be shown: this software is then left out.
    pub fn license(
        &self,
        machine: &dyn Machine,
        files: &mut GivenFiles,
    ) -> Option<Result<Preparation<'a>, LicenseProblem>> {
        let license = self.file.license.as_ref()?;
        let file = files.path(&self.modification.id)?.to_owned();
        let space = match license.space(&file, machine) {
            Some(space) if space.needed <= space.free => Ok(space),
            Some(Space { needed, free }) => Err(LicenseProblem::NoSpace { needed, free }),
            None => Err(LicenseProblem::NotPrepared),
        };
        let preparation = space.map(|space| Preparation {
            modification: self.modification,
            space,
            license,
            file,
        });
        Some(preparation.map_err(|problem| not_shown(problem, self.modification, files)))
    }
}

impl<'a> Preparation<'a> {
    /// Prepares the file, however long it takes, with the rights of the user. Nothing remains of it
    /// once it is refused, once it is installed, or if this program ends. `on_line` receives what
    /// the commands print, which may name the file: only for the screen.
    pub fn run(
        self,
        machine: &dyn Machine,
        executor: &dyn SessionExecutor,
        files: &mut GivenFiles,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<LicenseStatus<'a>, LicenseProblem> {
        let (prepared, text) = match self.read(machine, executor, on_line) {
            Ok(read) => read,
            Err(problem) => return Err(not_shown(problem, self.modification, files)),
        };
        let home = machine.env_var("HOME").unwrap_or_default();
        let accepted = read_text(Path::new(&self.license.accepted.full(&home)));
        if accepted.is_ok_and(|accepted| accepted == text) {
            files.agree(&self.modification.id, Agreement::Accepted(prepared));
            return Ok(LicenseStatus::AlreadyAccepted);
        }
        Ok(LicenseStatus::ToAccept(LicenseQuestion {
            modification: self.modification,
            text,
            prepared,
        }))
    }

    fn read(
        &self,
        machine: &dyn Machine,
        executor: &dyn SessionExecutor,
        on_line: &mut dyn FnMut(&str),
    ) -> Result<(Prepared, String), LicenseProblem> {
        let prepared = Prepared::create(machine).map_err(|_| LicenseProblem::NotPrepared)?;
        let file = StepFile {
            path: &self.file,
            prepared: Some(prepared.folder()),
        };
        let code = executor.prepare(&self.license.prepare, file, on_line);
        if !matches!(code, Ok(Some(0))) {
            return Err(LicenseProblem::NotPrepared);
        }
        let text = read_text(&prepared.folder().join(LICENSE_TEXT));
        let text = text.ok().filter(|text| !text.trim().is_empty());
        let text = text.ok_or(LicenseProblem::Unreadable)?;
        Ok((prepared, text))
    }
}

impl LicenseQuestion<'_> {
    /// Notes the answer. What was prepared for a refused license is removed at once.
    pub fn answer(self, answer: LicenseAnswer, files: &mut GivenFiles) {
        if answer == LicenseAnswer::Accepted {
            files.agree(&self.modification.id, Agreement::Accepted(self.prepared));
        }
    }
}

fn not_shown(
    problem: LicenseProblem,
    modification: &Modification,
    files: &mut GivenFiles,
) -> LicenseProblem {
    files.agree(&modification.id, Agreement::NotShown(problem));
    problem
}

/// Fails if it is not a text, or if it is too long to be a license.
fn read_text(path: &Path) -> io::Result<String> {
    let mut text = String::new();
    let read = File::open(path)?
        .take(LONGEST + 1)
        .read_to_string(&mut text)?;
    if read as u64 > LONGEST {
        return Err(io::ErrorKind::FileTooLarge.into());
    }
    Ok(text)
}
