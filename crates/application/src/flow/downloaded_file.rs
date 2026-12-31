//! The file that only the user can download: one question for each, just before the one about the
//! application, once the system is up to date. Nothing is asked after them.
//!
//! The answer is not saved: after a restart, the question comes again.

use pixodrome_engine::{
    DownloadedFile, FileRefusal, FoundFile, GuidedStep, Machine, Modification, Plan, State, Step,
    is_remote_session,
};

use super::resume::state;
use crate::rules::outcome_without_running;
use crate::{GivenFiles, Outcome, SessionExecutor, StepReport};

/// "Which file is it?", for a modification that this plan runs.
#[derive(Debug)]
pub struct FileQuestion<'a> {
    pub modification: &'a Modification,
    /// With its official page, to show in any case: nothing proves where a file comes from, and
    /// only the user can check the address.
    pub file: &'a DownloadedFile,
    /// Those that are not the right one, as they were then.
    refused: Vec<FoundFile>,
    proposed: Option<FoundFile>,
}

/// The answer to a [`FileQuestion`]. Enter, a closed window or no answer is the default one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum FileAnswer {
    /// Its full path: the one that [`FileQuestion::look`] proposes, or another one.
    File(String),
    /// Goes on without this modification, and without what needs it: see [`left_out`].
    #[default]
    Without,
}

/// The questions of this plan, in its order: none for a file that is already in place. To ask only once nothing else comes before the
/// application, and never if the user is not there to answer.
pub fn file_questions<'a>(plan: &Plan<'a>) -> Vec<FileQuestion<'a>> {
    let files = GivenFiles::for_plan(plan);
    let steps = plan.steps_to_run().into_iter();
    steps
        .filter(|step| files.lacks(step))
        .filter_map(|step| {
            let Step::Modification(modification) = step else {
                return None;
            };
            let Some(GuidedStep::DownloadedFile(file)) = &modification.guided else {
                return None;
            };
            Some(FileQuestion {
                modification,
                file,
                refused: Vec::new(),
                proposed: None,
            })
        })
        .collect()
}

impl FileQuestion<'_> {
    /// Looks in the downloads folder of the user, and gives the full path of the file to propose:
    /// the most recent one with such a name. Not one that was refused, unless it has changed.
    /// To call again each time that the question is shown.
    pub fn look(&mut self, machine: &dyn Machine) -> Option<&str> {
        let mut found = self.file.find(machine).into_iter();
        self.proposed = found.find(|found| !self.refused.contains(found));
        self.proposed.as_ref().map(|found| found.path.as_str())
    }

    /// Whether the user has a browser in front of them, for [`Self::open_page`]. Without a desktop,
    /// or from another computer, the address is all that there is to show.
    pub fn can_open_page(machine: &dyn Machine) -> bool {
        let desktop = machine.env_var("XDG_CURRENT_DESKTOP");
        desktop.is_some_and(|desktop| !desktop.is_empty()) && !is_remote_session(machine)
    }

    /// Opens the official page in the browser of the user, and says whether it could.
    pub fn open_page(&self, executor: &dyn SessionExecutor) -> bool {
        executor.open_page(&self.file.page).is_ok()
    }

    /// Notes the answer. A wrong file changes nothing: say why, then ask again.
    pub fn answer(
        &mut self,
        machine: &dyn Machine,
        answer: FileAnswer,
        files: &mut GivenFiles,
    ) -> Result<(), FileRefusal> {
        let FileAnswer::File(path) = answer else {
            return Ok(());
        };
        if let Err(refusal) = self.file.judge(&path, machine) {
            let proposed = self.proposed.take_if(|proposed| proposed.path == path);
            self.refused.extend(proposed);
            return Err(refusal);
        }
        files.give(&self.modification.id, path);
        Ok(())
    }
}

/// What this plan would run, but not without the files that are missing, by identifier: the
/// modifications that need one, and those that need them.
pub fn left_out<'a>(plan: &Plan<'a>, files: &GivenFiles) -> Vec<&'a str> {
    let steps = plan.steps_to_run();
    let is_applied = |id: &str| state(plan, id).is_some_and(State::is_applied);
    let mut reports: Vec<StepReport> = Vec::new();
    for step in &steps {
        let without = outcome_without_running(&steps, &reports, &is_applied);
        let without = without.or_else(|| files.lacks(step).then_some(Outcome::FileNotGiven));
        reports.push(StepReport {
            id: step.id().to_owned(),
            outcome: without.unwrap_or(Outcome::Applied),
        });
    }
    let steps = steps.iter().zip(&reports);
    let left_out = steps.filter(|(_, report)| report.outcome != Outcome::Applied);
    left_out.map(|(step, _)| step.id()).collect()
}
