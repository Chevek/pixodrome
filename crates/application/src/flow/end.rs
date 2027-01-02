//! The end: what remains once nothing more is to be applied, and what is saved for the user.

use std::borrow::Cow;
use std::io;

use pixodrome_engine::{
    Afterwards, Catalogue, Choices, Machine, Plan, State, Warning, is_remote_session, notices_here,
};

use super::background_build::may_start_without_driver;
use super::preliminaries::only_repairs_driver;
use super::resume::state;
use super::{ChoicesOutcome, CodeAdvice, During, RestartRequest};
use crate::next_steps::{NextPass, NextSteps, without_root};
use crate::saved_choices::{self, SavedChoices};
use crate::{DriverBuild, Outcome, Report, kernel_choice};

/// What the interface knows once nothing more is to be applied.
#[derive(Debug, Clone, Copy)]
pub struct EndInputs<'a> {
    /// Computed before the application.
    pub plan: &'a Plan<'a>,
    /// The final one. `None` only if the plan has nothing to run. After an application that ended
    /// without one, build no [`End`]: it could forget the choices, and propose a restart. Follow
    /// [`CodeAdvice::without_report`] instead.
    pub report: Option<&'a Report>,
    /// Those that the plan follows: [`super::Planned::choices`].
    pub choices: &'a Choices,
    pub catalogue: &'a Catalogue,
    /// Whether the choices are those that were saved before a restart.
    pub is_resumed: bool,
}

/// Something to show at the end. A closed list: an interface that does not know one of them does
/// not compile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Remaining {
    /// This application was only for the NVIDIA driver, whatever became of it: once it works, to run
    /// Pixodrome again with the other choices.
    OtherChoicesLater,
    /// The saved choices have served, but cannot be removed, for this reason: they may be
    /// recalled for nothing.
    ChoicesNotForgotten { reason: String },
    /// The choice of the default kernel cannot be saved, or forgotten, for this reason: the next
    /// plan may change this kernel, and the user has to give the choice again then.
    KernelChoiceNotSaved { reason: String },
    /// An earlier application already waited for a restart. All that waits for it now, by
    /// identifier.
    RestartExpected { ids: Vec<String> },
    /// In Setup Mode: the factory keys must not come back yet, as Secure Boot would refuse what
    /// [`Warning::NotReadyForSecureBoot`] names.
    NotReadyForSecureBoot(Warning),
    /// In Setup Mode: Secure Boot must not be turned back on before what this list also names,
    /// [`Self::DriverBuild`], [`Self::DriverNotBuilt`] or [`Self::Unfinished`], is finished.
    FinishBeforeSecureBoot,
    /// In Setup Mode: to restart normally, then to run Pixodrome again. Only then can it say
    /// whether the factory keys can come back.
    RestartBeforeSecureBoot,
    /// In Setup Mode, once this computer is ready: [`Warning::TurnSecureBootBackOn`]. The restart
    /// that is proposed opens the settings of the firmware for it.
    TurnSecureBootBackOn(Warning),
    /// The session is remote, so that restart is not proposed: once in the settings of the firmware,
    /// nobody could reach the computer any more. To do what comes before in front of it.
    FirmwareOnSite,
    /// [`Warning::EacEntryLater`], which waits for this restart: to run Pixodrome again after it.
    EacEntryLater(Warning),
    /// What waits for a key, and when to run Pixodrome again for it with the same choices.
    NextPass(NextPass),
    /// Of the kernels, to repeat: [`Warning::UnsignedKernels`] with those that are installed now,
    /// [`Warning::DefaultKernelIgnored`], or [`Warning::KernelKept`].
    Kernel(Warning),
    /// The display may not work after a restart: not to restart yet, and how to follow the
    /// build.
    DriverBuild(DriverBuild),
    /// The NVIDIA driver could not be built for these installed kernels, one of which may start
    /// next, although systemd calls it a success: not to restart, unless the user can choose another
    /// kernel in the startup menu. Only if a restart would be proposed otherwise, or once the computer
    /// is prepared for Secure Boot.
    DriverNotBuilt { kernels: Vec<String> },
    /// The next start needs these, and they did not succeed: not to restart, and to apply them
    /// again. Refusing them changes nothing to that.
    Unfinished { ids: Vec<String> },
    /// To log out, then in again, to use these. No restart waits, which would do it too.
    NewSession { ids: Vec<String> },
    /// What the user has to do to use this modification, asked for and there now. Also if this
    /// application did not run it: asking for it again says it again.
    Afterwards { id: String, told: Afterwards },
    /// What the user would not guess about this modification, which this application just applied.
    AppliedNotice { id: String, says: String },
    /// What became of the choices, if they are worth resuming after the restart.
    Choices(ChoicesOutcome),
    /// What to do with the code of the MOK screen. The last one: a question may follow about it.
    MokCode(CodeAdvice),
}

/// A question of the end, to ask once all of [`End::remaining`] is shown. A closed list too.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Question {
    /// Whether the user has the code that [`Remaining::MokCode`] is about. Without it, no
    /// restart: [`Answers::code_is_noted`].
    CodeIsNoted,
    /// Only from a remote session, if the MOK screen may come: whether the user will be in front of
    /// the computer, which waits there. Without it, no restart: [`Answers::is_in_front`].
    IsInFront,
    /// Whether to restart now, normally or into the settings of the firmware:
    /// [`Answers::restart`]. Before it, what [`super::restarting_desktop`] says.
    Restart(During),
}

/// The answers of the user, by name. Without an answer, it is no.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Answers {
    pub code_is_noted: bool,
    pub is_in_front: bool,
    pub restart: bool,
    /// To the question of [`super::Uninstallation`].
    pub uninstall: bool,
}

/// Why the end gives no restart to ask for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RestartRefusal {
    /// There is no reason to restart, or it is not safe yet, or the code of the MOK screen is
    /// uncertain: [`End::remaining`] says what prevents it.
    NotProposed,
    /// The restart would lose what waits for the MOK screen.
    CodeNotNoted,
    /// The computer would wait on the MOK screen, with nobody in front of it.
    NobodyInFront,
    /// The user did not say yes.
    NotAgreed,
}

/// What an interface shows and asks at the end. Giving it up does nothing more: what is to be
/// saved already is, and nothing restarts.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct End {
    /// In the order to show it.
    pub remaining: Vec<Remaining>,
    /// In the order to ask them one by one, and to stop at the first no. All can be on one
    /// screen too. Empty if no restart is proposed.
    pub questions: Vec<Question>,
    restart: Option<RestartRequest>,
    waits_for_code: bool,
    waits_for_presence: bool,
}

impl End {
    /// Saves the choice of the default kernel, then the choices for after the restart, or
    /// forgets them if they have served. A failure to write is one of [`Self::remaining`], and
    /// prevents nothing.
    ///
    /// After what prepares the computer for Secure Boot, [`super::SecureBootPreparation::end`] instead.
    pub fn new(machine: &dyn Machine, inputs: &EndInputs) -> Self {
        Self::build(machine, inputs, None)
    }

    /// For [`super::SecureBootPreparation`], whose user would turn Secure Boot on next. `later` is what
    /// the choices still give after that, by identifier.
    pub(super) fn before_secure_boot(
        machine: &dyn Machine,
        inputs: &EndInputs,
        later: &[String],
    ) -> Self {
        Self::build(machine, inputs, Some(later))
    }

    /// `later`: [`Self::before_secure_boot`]. `None` for any other application.
    fn build(machine: &dyn Machine, inputs: &EndInputs, later: Option<&[String]>) -> Self {
        let before_secure_boot = later.is_some();
        let EndInputs {
            plan,
            report,
            choices,
            catalogue,
            is_resumed: _,
        } = *inputs;
        let only_repaired_driver = report.is_some() && only_repairs_driver(plan);
        let report = match report {
            Some(report) if was_for_root(plan, report) => Cow::Borrowed(report),
            report => {
                let report = report.cloned().unwrap_or_default();
                Cow::Owned(without_root(plan, machine, report))
            }
        };
        let report = report.as_ref();
        let mut steps = NextSteps::new(plan, report);
        // The user would turn Secure Boot on next, which restarts too.
        let goes_to_firmware = before_secure_boot && report.is_complete();
        let not_built = if steps.restart.is_some() || goes_to_firmware {
            may_start_without_driver(machine, plan, report)
        } else {
            Vec::new()
        };
        if !not_built.is_empty() {
            steps.restart = None;
        }
        let to_resume = saved_choices::remaining(&steps, report);
        let kernel = kernel_choice::keep(machine, catalogue, choices);
        let forgotten = match to_resume {
            None => forget_if_served(machine, inputs, report, later.unwrap_or_default()),
            Some(_) => Ok(()),
        };
        let code = CodeAdvice::new(
            plan,
            &steps,
            report,
            steps.gives_new_mok_code,
            before_secure_boot,
        );
        let is_allowed = code.as_ref().is_none_or(CodeAdvice::allows_restart);
        let restart = steps
            .restart
            .filter(|_| is_allowed)
            .map(|restart| RestartRequest::after_application(machine, restart, choices, to_resume));
        let mut remaining = Vec::new();
        if only_repaired_driver {
            remaining.push(Remaining::OtherChoicesLater);
        }
        if let Err(error) = forgotten {
            let reason = error.to_string();
            remaining.push(Remaining::ChoicesNotForgotten { reason });
        }
        if let Err(error) = kernel {
            let reason = error.to_string();
            remaining.push(Remaining::KernelChoiceNotSaved { reason });
        }
        remaining.extend(what_remains(machine, &steps, report, not_built));
        remaining.extend(afterwards(plan, report));
        remaining.extend(applied_notices(machine, plan, report));
        let outcome = restart.as_ref().map(|restart| restart.choices.clone());
        let outcome = outcome.filter(|outcome| *outcome != ChoicesOutcome::NotNeeded);
        remaining.extend(outcome.map(Remaining::Choices));
        // The steps and the choices stay for the day when the user is in front of it.
        let restart = restart.filter(|restart| !restart.is_out_of_reach());
        let waits_for_code = code.as_ref().is_some_and(CodeAdvice::holds_restart);
        let waits_for_presence = restart.is_some()
            && code.as_ref().is_some_and(CodeAdvice::may_bring_screen)
            && is_remote_session(machine);
        let mut questions = Vec::new();
        if let Some(restart) = &restart {
            if waits_for_code {
                questions.push(Question::CodeIsNoted);
            }
            if waits_for_presence {
                questions.push(Question::IsInFront);
            }
            questions.push(Question::Restart(restart.during));
        }
        remaining.extend(code.map(Remaining::MokCode));
        Self {
            remaining,
            questions,
            restart,
            waits_for_code,
            waits_for_presence,
        }
    }

    /// The restart to ask for, with [`RestartRequest::send`], if these answers allow it. What became
    /// of the choices is already in [`Self::remaining`].
    pub fn restart_request(&self, answers: Answers) -> Result<&RestartRequest, RestartRefusal> {
        let request = self.restart.as_ref().ok_or(RestartRefusal::NotProposed)?;
        if self.waits_for_code && !answers.code_is_noted {
            return Err(RestartRefusal::CodeNotNoted);
        }
        if self.waits_for_presence && !answers.is_in_front {
            return Err(RestartRefusal::NobodyInFront);
        }
        if !answers.restart {
            return Err(RestartRefusal::NotAgreed);
        }
        Ok(request)
    }
}

/// Whether root received a part of this plan, and knows whether a driver is being built.
fn was_for_root(plan: &Plan, report: &Report) -> bool {
    let is_left_out = |id: &str| {
        let mut steps = report.steps.iter();
        steps.any(|step| step.id == id && matches!(step.outcome, Outcome::NotNeeded { .. }))
    };
    let mut steps = plan.steps_to_run().into_iter();
    steps.any(|step| step.needs_root() && !is_left_out(step.id()))
}

/// Forgets the saved choices once nothing is left to resume. Those that this plan does not follow
/// stay, unless all that remained of them is done. Those that it follows stay too if they still give
/// something for `later`.
fn forget_if_served(
    machine: &dyn Machine,
    inputs: &EndInputs,
    report: &Report,
    later: &[String],
) -> io::Result<()> {
    let plan = inputs.plan;
    let mut warnings = plan.warnings.iter();
    // The repair of the NVIDIA driver leaves the rest for later.
    if warnings.any(|warning| matches!(warning, Warning::DriverModuleMissing { .. })) {
        return Ok(());
    }
    let Some(saved) = SavedChoices::read(machine) else {
        return Ok(());
    };
    let is_applied = |id: &String| {
        // All that this application ran succeeded: otherwise, something would be left to resume.
        report.steps.iter().any(|step| step.id == *id) || state(plan, id) == Some(&State::Done)
    };
    let have_served = if inputs.is_resumed {
        later.is_empty()
    } else {
        saved.remaining.iter().all(is_applied)
    };
    if have_served {
        SavedChoices::forget(machine)?;
    }
    Ok(())
}

/// In the order to show it.
fn what_remains(
    machine: &dyn Machine,
    steps: &NextSteps,
    report: &Report,
    not_built: Vec<String>,
) -> Vec<Remaining> {
    let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    let mut remaining = Vec::new();
    if steps.expected.is_some_and(|expected| expected.is_wanted()) {
        let ids = owned(&steps.after_restart);
        remaining.push(Remaining::RestartExpected { ids });
    }
    let is_driver_ready = report.driver_build.is_none() && not_built.is_empty();
    let secure_boot = secure_boot(steps, is_driver_ready);
    let opens_firmware = matches!(secure_boot, Some(Remaining::TurnSecureBootBackOn(_)));
    remaining.extend(secure_boot);
    if opens_firmware && is_remote_session(machine) {
        remaining.push(Remaining::FirmwareOnSite);
    }
    let entry_later = steps.eac_entry_later.cloned();
    remaining.extend(entry_later.map(Remaining::EacEntryLater));
    remaining.extend(steps.next_pass.clone().map(Remaining::NextPass));
    let about_kernels = [
        steps.unsigned_kernels.as_ref(),
        steps.default_kernel,
        steps.kept_kernel.as_ref(),
    ];
    let about_kernels = about_kernels.into_iter().flatten().cloned();
    remaining.extend(about_kernels.map(Remaining::Kernel));
    remaining.extend(report.driver_build.clone().map(Remaining::DriverBuild));
    if !not_built.is_empty() {
        remaining.push(Remaining::DriverNotBuilt { kernels: not_built });
    }
    let awaits_restart = !steps.after_restart.is_empty() || steps.leads_to_secure_boot();
    if !steps.unfinished.is_empty() && awaits_restart {
        let ids = owned(&steps.unfinished);
        remaining.push(Remaining::Unfinished { ids });
    }
    if steps.after_restart.is_empty() && !steps.new_session.is_empty() {
        let ids = owned(&steps.new_session);
        remaining.push(Remaining::NewSession { ids });
    }
    remaining
}

/// In the order of the plan.
fn afterwards(plan: &Plan, report: &Report) -> impl Iterator<Item = Remaining> {
    let is_there = |id: &str, state: &State| {
        let step = report.steps.iter().find(|step| step.id == id);
        step.map_or(state.is_applied(), |step| {
            matches!(
                step.outcome,
                Outcome::Applied | Outcome::PartsMissing { .. } | Outcome::AlreadyDone
            )
        })
    };
    // That of the user may lack what this needs.
    let is_another_form = |id: &str| {
        let mut leftovers = plan.leftovers.iter();
        leftovers.any(|planned| planned.leftover.counts_as() == Some(id))
    };
    let retained = plan.retained.iter();
    let retained = retained.filter(move |r| !is_another_form(&r.modification.id));
    retained.filter_map(move |retained| {
        let modification = retained.modification;
        let told = modification.afterwards.clone()?;
        is_there(&modification.id, &retained.state).then(|| Remaining::Afterwards {
            id: modification.id.clone(),
            told,
        })
    })
}

/// In the order of the plan, for what this application ran.
fn applied_notices(machine: &dyn Machine, plan: &Plan, report: &Report) -> Vec<Remaining> {
    let was_applied = |id: &str| {
        let mut steps = report.steps.iter();
        steps.any(|step| {
            let is_there = matches!(
                step.outcome,
                Outcome::Applied | Outcome::PartsMissing { .. }
            );
            step.id == id && is_there
        })
    };
    let modifications = plan.retained.iter().map(|retained| retained.modification);
    let applied = modifications.filter(|modification| was_applied(&modification.id));
    applied
        .flat_map(|modification| {
            let problem = notices_here(modification.notice_once_there.as_slice(), machine);
            let others = notices_here(&modification.applied_notices, machine);
            let says = problem.into_iter().chain(others);
            says.map(|says| Remaining::AppliedNotice {
                id: modification.id.clone(),
                says,
            })
        })
        .collect()
}

fn secure_boot(steps: &NextSteps, is_driver_ready: bool) -> Option<Remaining> {
    let is_unsafe = !steps.unfinished.is_empty() || !is_driver_ready;
    if is_unsafe && steps.leads_to_secure_boot() {
        return Some(Remaining::FinishBeforeSecureBoot);
    }
    if let (Some(not_ready), false) = (steps.not_ready, is_unsafe) {
        return Some(Remaining::NotReadyForSecureBoot(not_ready.clone()));
    }
    let firmware = steps.firmware?;
    Some(if !steps.after_restart.is_empty() {
        Remaining::RestartBeforeSecureBoot
    } else {
        Remaining::TurnSecureBootBackOn(firmware.clone())
    })
}
