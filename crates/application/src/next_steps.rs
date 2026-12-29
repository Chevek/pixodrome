//! What remains for the user once the application has ended. Every interface
//! shows it after the report.

use pixodrome_engine::{
    ExpectedRestart, Machine, MokScreen, Plan, State, TakesEffect, UndeterminedReason, Warning,
};

use crate::session::Restart;
use crate::{Outcome, Report, StepReport, background};

#[derive(Debug)]
pub struct NextSteps<'a> {
    /// What earlier applications wait for, if the computer has not restarted since:
    /// to recall. The fields below count it too.
    pub expected: Option<&'a ExpectedRestart>,
    /// The modifications that wait for the restart, by identifier.
    pub after_restart: Vec<&'a str>,
    /// Those that wait for the next session. A restart opens one too.
    pub new_session: Vec<&'a str>,
    /// Those that the next start needs, but that did not succeed: a kernel without
    /// its signature or a driver without its key may not start.
    pub unfinished: Vec<&'a str>,
    /// What to say about the settings of the firmware: [`Warning::SetupModeNeeded`],
    /// [`Warning::TurnSecureBootBackOn`], [`Warning::SecureBootStillOff`], or
    /// [`Warning::CheckSecureBootAfterRestart`] and, in Setup Mode,
    /// [`Warning::EacEntryLater`], where nothing is to be done yet. To turn Secure Boot back on, only once nothing is
    /// unfinished and without `not_ready`.
    pub firmware: Option<&'a Warning>,
    /// [`Warning::NotReadyForSecureBoot`], if something is not: what Secure Boot would
    /// refuse, and whether that prevents any restart or only turning it back on. `None` if
    /// the EAC entry waits for this restart in Setup Mode: the next analysis tells it then.
    pub not_ready: Option<&'a Warning>,
    /// [`Warning::EacEntryLater`] with Secure Boot on, if it waits for this restart: to say
    /// that Pixodrome is to run again after it. It changes nothing to the restarts.
    pub eac_entry_later: Option<&'a Warning>,
    /// What waits for the local key, if the plan has [`Warning::LocalKeyFirst`]: to say how the
    /// next pass applies it, with the same choices.
    pub next_pass: Option<NextPass<'a>>,
    /// The kernels that this application installed without a signature: to say that
    /// Secure Boot would refuse them, as [`Warning::UnsignedKernels`] does.
    pub unsigned_kernels: Option<Warning>,
    /// [`Warning::DefaultKernelIgnored`], if this application ran what it is about: the kernel
    /// that starts may not be the one chosen.
    pub default_kernel: Option<&'a Warning>,
    /// [`Warning::KernelKept`], if this application ran the driver and an older kernel of
    /// Fedora is now kept for it.
    pub kept_kernel: Option<Warning>,
    /// The restarts to propose, never to do without an answer. Empty if there is
    /// no reason to restart, or if it is not safe yet.
    pub restarts: Vec<Restart>,
    /// The requests of an earlier application that wait for the MOK screen, with the
    /// code that it gave: Pixodrome does not know it any more. `None` if this
    /// application has its own code, which replaces that one.
    pub earlier_mok_screen: Option<&'a MokScreen>,
    /// If the user loses the code of the MOK screen before the restart: whether
    /// the application that asked would ask again, with a new code. If not, nothing is
    /// left to run, as Secure Boot is off and does not need the key yet: that
    /// screen can be left without the code.
    pub gives_new_mok_code: bool,
}

/// From [`Warning::LocalKeyFirst`].
#[derive(Debug)]
pub struct NextPass<'a> {
    pub key: &'a str,
    pub waiting: &'a [String],
    pub kept: &'a [String],
    pub start: NextPassStart,
}

/// When the next pass can come.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NextPassStart {
    /// The user has to restart, and to confirm the key on the MOK screen.
    AfterMokScreen,
    /// At once: Secure Boot accepts the key.
    Now,
    /// The request did not succeed: only another one can lead to it.
    OnceKeyIsAskedFor,
}

impl<'a> NextPass<'a> {
    fn new(plan: &'a Plan, report: &Report) -> Option<Self> {
        plan.warnings.iter().find_map(|warning| {
            let Warning::LocalKeyFirst { key, waiting, kept } = warning else {
                return None;
            };
            let step = report.steps.iter().find(|step| step.id == *key);
            let start = match step.map(|step| &step.outcome) {
                Some(Outcome::AwaitingRestart) => NextPassStart::AfterMokScreen,
                Some(Outcome::Applied | Outcome::AlreadyDone) => NextPassStart::Now,
                _ => NextPassStart::OnceKeyIsAskedFor,
            };
            Some(Self {
                key,
                waiting,
                kept,
                start,
            })
        })
    }
}

impl<'a> NextSteps<'a> {
    /// From the plan computed before the application, and its final report.
    pub fn new(plan: &'a Plan, report: &Report) -> Self {
        let expected = plan.warnings.iter().find_map(|warning| match warning {
            Warning::RestartExpected(expected) => Some(expected),
            _ => None,
        });
        let earlier = |ids: fn(&ExpectedRestart) -> &[String]| -> Vec<&'a str> {
            let ids = expected.map(ids).unwrap_or_default();
            ids.iter().map(String::as_str).collect()
        };
        let mut after_restart = earlier(|expected| &expected.modifications);
        let mut unfinished = earlier(|expected| &expected.unfinished);
        let mut new_session = Vec::new();
        let next_pass = NextPass::new(plan, report);
        // What is there does not need this key.
        let is_for_later = |id| next_pass.as_ref().is_some_and(|next| next.key == id);
        for retained in &plan.retained {
            let id = retained.modification.id.as_str();
            let Some(step) = report.steps.iter().find(|step| step.id == id) else {
                continue;
            };
            let modification = retained.modification;
            let waits = waits(&step.outcome);
            if waits.is_some() {
                unfinished.retain(|unfinished| *unfinished != id);
            }
            let effect = match (modification.takes_effect, waits) {
                (Some(TakesEffect::Restart), Some(true)) => &mut after_restart,
                (Some(TakesEffect::NewSession), Some(true)) => &mut new_session,
                (_, None) if modification.needed_to_start && !is_for_later(id) => &mut unfinished,
                _ => continue,
            };
            if !effect.contains(&id) {
                effect.push(id);
            }
        }
        // The EAC entry comes before the factory keys, and the MOK screen before both.
        let entry_later = plan.warnings.iter().find(|warning| match warning {
            Warning::EacEntryLater { after, .. } => after_restart.contains(&after.as_str()),
            _ => false,
        });
        let firmware = plan.warnings.iter().find(|warning| {
            matches!(
                warning,
                Warning::SetupModeNeeded { .. }
                    | Warning::TurnSecureBootBackOn { .. }
                    | Warning::CheckSecureBootAfterRestart { .. }
                    | Warning::SecureBootStillOff { .. }
            )
        });
        let before_factory_keys = entry_later.filter(|warning| {
            matches!(
                warning,
                Warning::EacEntryLater {
                    setup_mode: true,
                    ..
                }
            )
        });
        let firmware = before_factory_keys.or(firmware);
        let mut warnings = plan.warnings.iter();
        let not_ready = warnings.find(|w| matches!(w, Warning::NotReadyForSecureBoot { .. }));
        // Judged again after this restart: only then is Secure Boot to be turned on.
        let not_ready = not_ready.filter(|_| before_factory_keys.is_none());
        let opens_firmware = !matches!(
            firmware,
            None | Some(
                Warning::CheckSecureBootAfterRestart { .. } | Warning::EacEntryLater { .. }
            )
        );
        let refused_at_next_start = matches!(
            not_ready,
            Some(Warning::NotReadyForSecureBoot {
                at_next_start: true,
                ..
            })
        );
        let mut restarts = Vec::new();
        if unfinished.is_empty() && report.driver_build.is_none() {
            if !after_restart.is_empty() && !refused_at_next_start {
                restarts.push(Restart::Normal);
            }
            if opens_firmware && not_ready.is_none() {
                restarts.push(Restart::FirmwareSettings);
            }
        }
        let is_installed = |kernel: &&String| {
            let mut steps = report.steps.iter();
            steps.any(|step| step.id == **kernel && waits(&step.outcome).is_some())
        };
        let unsigned_kernels = plan.warnings.iter().find_map(|warning| match warning {
            Warning::UnsignedKernels { kernels } => {
                let kernels: Vec<_> = kernels.iter().filter(is_installed).cloned().collect();
                (!kernels.is_empty()).then_some(Warning::UnsignedKernels { kernels })
            }
            _ => None,
        });
        let was_run = |id: &Option<String>| id.as_ref().is_some_and(|id| report.was_run(id));
        let default_kernel = plan.warnings.iter().find(|warning| match warning {
            Warning::DefaultKernelIgnored {
                driver,
                kernel_choice,
                ..
            } => was_run(driver) || was_run(kernel_choice),
            _ => false,
        });
        let protected_games = plan.warnings.iter().find_map(|warning| match warning {
            Warning::OlderKernelPossible {
                protected_games, ..
            }
            | Warning::KernelKept {
                protected_games, ..
            } => Some(protected_games.clone()),
            _ => None,
        });
        let kept_kernel = report.kept_kernel.clone().map(|kept| Warning::KernelKept {
            kept,
            protected_games: protected_games.unwrap_or_default(),
        });
        let screen = expected.and_then(|expected| expected.mok_screen.as_ref());
        let earlier_mok_screen = screen.filter(|_| report.mok_screen.is_none());
        let gives_new_mok_code = plan.retained.iter().any(|retained| {
            let id = &retained.modification.id;
            let mut steps = report.steps.iter();
            let step = steps.find(|step| step.id == *id);
            let ended =
                |step: &StepReport| matches!(step.outcome, Outcome::Applied | Outcome::AlreadyDone);
            retained.modification.mok_request.is_some() && step.is_some_and(|step| !ended(step))
        });
        // Left out of this plan, or already done if Secure Boot does not need it.
        let mut excluded = plan.excluded.iter();
        let asks_again = excluded.any(|excluded| {
            let modification = excluded.modification;
            modification.mok_request.is_some()
                && excluded.state != Some(State::Done)
                && expected.is_some_and(|e| e.modifications.contains(&modification.id))
        });
        // The answer or the options of this other plan are to give again.
        let asks_again = asks_again || entry_later.is_some();
        let gives_new_mok_code = gives_new_mok_code || (earlier_mok_screen.is_some() && asks_again);
        Self {
            expected,
            after_restart,
            new_session,
            unfinished,
            firmware,
            not_ready,
            eac_entry_later: entry_later.filter(|_| before_factory_keys.is_none()),
            next_pass,
            unsigned_kernels,
            default_kernel,
            kept_kernel,
            restarts,
            earlier_mok_screen,
            gives_new_mok_code,
        }
    }
}

/// The report to give to [`NextSteps::new`] when a plan has nothing to run: a restart
/// may still be proposed, for an earlier application or for the firmware, but not
/// while a driver is being built. Needs no root.
pub fn without_application(plan: &Plan, machine: &dyn Machine) -> Report {
    let mut report = Report::default();
    if !NextSteps::new(plan, &report).restarts.is_empty() {
        report.driver_build = background::now(machine);
    }
    report
}

/// Whether what this step changed waits to take effect: `None` if it did not
/// succeed, `Some(false)` if there is nothing to wait for.
pub(crate) fn waits(outcome: &Outcome) -> Option<bool> {
    match outcome {
        Outcome::Applied | Outcome::AwaitingRestart => Some(true),
        // Applied: only the search for an update had no answer.
        Outcome::Unconfirmed {
            reason: UndeterminedReason::NetworkUnavailable | UndeterminedReason::UpdateUnknown,
        } => Some(true),
        // The next session changes nothing for it.
        Outcome::AlreadyDone | Outcome::ExtensionsOff => Some(false),
        Outcome::Unconfirmed { .. }
        | Outcome::SessionPending
        | Outcome::Failed { .. }
        | Outcome::Skipped { .. }
        | Outcome::NotStarted
        // Nothing says that it succeeded.
        | Outcome::Other(_) => None,
    }
}
