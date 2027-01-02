//! The change of Secure Boot, which only the user makes, in the settings of the firmware: a separate
//! action, that an interface offers when it wants to.

use std::sync::{Arc, Mutex};

use pixodrome_engine::{
    Analysis, Answer, Catalogue, Choices, Detection, Machine, Obstacle, Plan, RefusedKernels,
    SecureBootState, StoppedSoftware, Warning, lost_with_secure_boot, precautions, refused_kernels,
};

use super::background_build::may_start_without_driver;
use super::preliminaries::only_repairs_driver;
use super::{
    ChoicesOutcome, CodeAdvice, CodeBeforeUpdates, End, EndInputs, Preliminaries,
    PreliminaryInputs, RestartReason, RestartRequest,
};
use crate::{DriverBuild, Report, background};

/// What the change starts from: the plan that the user sees, which is not applied then.
#[derive(Debug, Clone, Copy)]
pub struct SecureBootInputs<'a> {
    pub plan: &'a Plan<'a>,
    /// Those that the plan follows: [`super::Planned::choices`].
    pub choices: &'a Choices,
    /// Whether the choices are those that were saved before a restart.
    pub is_resumed: bool,
    /// What the plan was computed from.
    pub catalogue: &'a Catalogue,
    pub analysis: &'a Analysis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SecureBootTurn {
    On,
    Off,
}

/// Why Secure Boot cannot be changed now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SecureBootRefusal {
    /// Nothing tells whether it is on.
    UnknownState,
    /// The firmware is in Setup Mode: the plan says when to turn Secure Boot back on.
    SetupMode,
    /// This firmware does not have it.
    Unsupported,
    /// The kernel in use does not have the module of the NVIDIA driver:
    /// [`Warning::DriverModuleMissing`] says what to do first.
    DriverModuleMissing,
    /// Something that was applied waits for a restart: [`Warning::RestartExpected`] says what. Not to
    /// turn it on again after a preparation that failed: only this change tries it again.
    RestartExpected,
    /// A driver is still being built, or its build failed: a restart now could leave no display, and
    /// the settings of the firmware end with one. Only once asked: [`SecureBootChange::new`], then
    /// [`FirmwareSettings::restart`].
    DriverBuild(DriverBuild),
    /// The NVIDIA driver could not be built for these installed kernels, one of which may start next,
    /// although systemd calls it a success. The same.
    DriverNotBuilt { kernels: Vec<String> },
}

impl SecureBootTurn {
    /// The change to offer next to this plan. Runs nothing: [`SecureBootChange::new`] may still
    /// refuse it.
    pub fn new(plan: &Plan, analysis: &Analysis) -> Result<Self, SecureBootRefusal> {
        let turn = match plan.secure_boot.as_ref().map(|part| part.state) {
            Some(SecureBootState::On) => Self::Off,
            Some(SecureBootState::Off) => Self::On,
            Some(SecureBootState::SetupMode) => return Err(SecureBootRefusal::SetupMode),
            Some(SecureBootState::Unsupported) => return Err(SecureBootRefusal::Unsupported),
            None if analysis.detection(Detection::Uefi) == Answer::No => {
                return Err(SecureBootRefusal::Unsupported);
            }
            Some(SecureBootState::Undetermined) | None => {
                return Err(SecureBootRefusal::UnknownState);
            }
        };
        if only_repairs_driver(plan) {
            return Err(SecureBootRefusal::DriverModuleMissing);
        }
        let waits = plan.warnings.iter().any(|warning| match warning {
            Warning::RestartExpected(expected) => {
                expected.is_wanted() && (turn == Self::Off || expected.unfinished.is_empty())
            }
            _ => false,
        });
        if waits {
            return Err(SecureBootRefusal::RestartExpected);
        }
        Ok(turn)
    }
}

/// A change that is possible. To show before the user does anything, then [`Self::next`].
#[non_exhaustive]
pub struct SecureBootChange<'a> {
    pub turn: SecureBootTurn,
    /// To turn it on: the installed kernels that it would refuse. They stay installed.
    pub refused_kernels: Option<RefusedKernels>,
    /// To turn it on: the installed software that it would stop.
    pub stopped_software: Vec<StoppedSoftware<'a>>,
    /// To turn it on: [`Warning::DefaultKernelIgnored`], as the startup menu may start a kernel that
    /// it would refuse. Not looked for next to an obstacle.
    pub default_kernel_ignored: Option<Warning>,
    pub next: SecureBootNext<'a>,
}

/// What comes before the change. A closed list: an interface that does not know one of them does not
/// compile.
pub enum SecureBootNext<'a> {
    /// Secure Boot must not be turned on: this computer could no longer start, or show anything.
    /// Nothing comes next.
    Prevented(Obstacle),
    /// This must be applied first.
    Prepare(SecureBootPreparation<'a>),
    /// Nothing is to be applied, but a request of an earlier application waits for the MOK screen, and
    /// is lost if the user cannot confirm it there. To restart normally first, without the settings of
    /// the firmware, then to ask for the change again. No restart is given here.
    RestartFirst {
        /// What to do with the code of that application, before or during that restart.
        advice: CodeAdvice,
        /// The session is remote, and the next start waits on that screen for someone in front of the
        /// computer.
        needs_presence: bool,
    },
    /// Nothing: the user can change it now.
    Firmware(FirmwareSettings<'a>),
}

/// What must be applied before Secure Boot is turned on. To show, then to apply as any other plan:
/// [`Self::preliminaries`], then [`Self::after`].
#[non_exhaustive]
pub struct SecureBootPreparation<'a> {
    /// Only what has to come first, in place of the plan that the user saw. Never empty.
    pub plan: Plan<'a>,
    /// Once this is applied, the computer has to restart normally before Secure Boot is turned on.
    pub restart_first: bool,
    /// That restart may bring the MOK screen, which asks to confirm a key.
    pub asks_for_key: bool,
    is_resumed: bool,
    catalogue: &'a Catalogue,
    analysis: &'a Analysis,
    settings: FirmwareSettings<'a>,
    applied: LastReport,
}

/// What comes once the preparation has ended. A closed list too.
pub enum SecureBootPrepared<'a> {
    /// Nothing was applied, or nothing tells what was. Secure Boot must stay off.
    NotDone,
    /// Something failed, or a driver is not built: the report says what. Secure Boot must stay off.
    /// Then [`SecureBootPreparation::end`], as after any application.
    Incomplete,
    /// The NVIDIA driver could not be built for these kernels, one of which may start next. Secure Boot
    /// must stay off, and no restart is proposed: [`SecureBootPreparation::end`] says it again.
    DriverNotBuilt { kernels: Vec<String> },
    /// All is applied, but the computer has to restart normally before Secure Boot is turned on:
    /// [`SecureBootPreparation::end`] proposes it. Then the user has to ask for the change again.
    RestartFirst,
    /// The user can turn Secure Boot on now.
    Firmware(FirmwareSettings<'a>),
}

/// How the last application of the preparation ended, as only [`super::ApplyAuthorisation::send`]
/// tells it: an interface cannot say that the computer is prepared. `None` without a report.
#[derive(Clone, Default)]
pub(super) struct LastReport(Arc<Mutex<Option<Report>>>);

impl LastReport {
    /// `None` as soon as an application starts.
    pub(super) fn set(&self, report: Option<&Report>) {
        *self.0.lock().unwrap() = report.cloned();
    }

    fn get(&self) -> Option<Report> {
        self.0.lock().unwrap().clone()
    }
}

/// What the preliminaries know of the change that their plan prepares.
#[derive(Clone)]
pub(super) struct BeforeSecureBoot<'a> {
    /// What only comes once Secure Boot is on, by identifier: to resume too.
    pub(super) later: &'a [String],
    pub(super) applied: LastReport,
}

/// A driver often comes with a key, which only the MOK screen accepts.
fn asks_for_key(plan: &Plan) -> bool {
    let mut retained = plan.retained.iter();
    let mut warnings = plan.warnings.iter();
    retained.any(|one| one.modification.mok_request.is_some())
        || warnings.any(|warning| match warning {
            Warning::RestartExpected(expected) => expected.mok_screen.is_some(),
            _ => false,
        })
}

impl SecureBootPreparation<'_> {
    /// Those of any application, with someone to answer. `agreed_on`:
    /// [`PreliminaryInputs::agreed_on`], for the list of [`Self::plan`]. Can be made again if the user
    /// goes back.
    pub fn preliminaries<'b>(&'b self, agreed_on: Option<&'b [&'b str]>) -> Preliminaries<'b> {
        let inputs = PreliminaryInputs {
            plan: &self.plan,
            choices: self.settings.choices,
            // It only has what Secure Boot needs: a driver, a kernel and their key.
            offered: &[],
            catalogue: self.catalogue,
            analysis: self.analysis,
            agreed_on,
            is_attended: true,
        };
        let before = BeforeSecureBoot {
            later: &self.settings.remaining,
            applied: self.applied.clone(),
        };
        Preliminaries::before_secure_boot(self.settings.machine, inputs, before)
    }

    /// Once [`super::ApplyAuthorisation::send`] has returned, or if nothing was sent.
    pub fn after(&self) -> SecureBootPrepared<'_> {
        let Some(report) = self.applied.get() else {
            return SecureBootPrepared::NotDone;
        };
        if !report.is_complete() {
            return SecureBootPrepared::Incomplete;
        }
        let kernels = may_start_without_driver(self.settings.machine, &self.plan, &report);
        if !kernels.is_empty() {
            return SecureBootPrepared::DriverNotBuilt { kernels };
        }
        if self.restart_first {
            return SecureBootPrepared::RestartFirst;
        }
        SecureBootPrepared::Firmware(FirmwareSettings {
            plan: &self.plan,
            report,
            ..self.settings.clone()
        })
    }

    /// The end of its application, unless [`Self::after`] gives the settings of the firmware. It saves
    /// the choices, as [`End::new`] does. `None` without a report: to follow
    /// [`super::CodeAdvice::without_report`] instead.
    pub fn end(&self) -> Option<End> {
        let report = self.applied.get()?;
        let inputs = EndInputs {
            plan: &self.plan,
            report: Some(&report),
            choices: self.settings.choices,
            catalogue: self.catalogue,
            is_resumed: self.is_resumed,
        };
        let later = &self.settings.remaining;
        Some(End::before_secure_boot(
            self.settings.machine,
            &inputs,
            later,
        ))
    }
}

/// Whether every kernel that may start next has its driver, after this plan and its report. The
/// settings of the firmware end with a restart.
fn check_drivers(
    machine: &dyn Machine,
    plan: &Plan,
    report: &Report,
) -> Result<(), SecureBootRefusal> {
    if let Some(build) = background::now(machine) {
        return Err(SecureBootRefusal::DriverBuild(build));
    }
    let kernels = may_start_without_driver(machine, plan, report);
    if !kernels.is_empty() {
        return Err(SecureBootRefusal::DriverNotBuilt { kernels });
    }
    Ok(())
}

/// The computer is ready for the change, in the settings of its firmware: to show the steps to follow
/// there, with [`Self::restart`]. Once anything else is applied, that only looks at the drivers again:
/// to make another [`SecureBootChange`].
#[derive(Clone)]
pub struct FirmwareSettings<'a> {
    machine: &'a dyn Machine,
    /// The last one that was applied, with its report. Without any, the one that the user saw.
    plan: &'a Plan<'a>,
    report: Report,
    choices: &'a Choices,
    /// What is still to do after the change, by identifier.
    remaining: Vec<String>,
    /// The firmware has the personal key of an older Pixodrome: never to restore the factory keys,
    /// which would erase it.
    pub has_personal_key: bool,
}

/// How the user gets to the settings of the firmware.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FirmwareRestart {
    /// To propose, then to send after a yes: [`RestartRequest::send`].
    Proposed(RestartRequest),
    /// The session is remote: nobody could reach the computer once it is in these settings. To do in
    /// front of it, without Pixodrome, whose choices are kept for that day.
    OnSite(ChoicesOutcome),
}

impl FirmwareSettings<'_> {
    /// **To call only to show it**: this saves the choices, so that no answer loses them. Something
    /// else may have been applied since: refused, and nothing is saved, if a driver is not ready any
    /// more. To ask for the change again then. It asks systemd and `akmods`: a window calls it from a
    /// thread of its own.
    pub fn restart(&self) -> Result<FirmwareRestart, SecureBootRefusal> {
        check_drivers(self.machine, self.plan, &self.report)?;
        let reason = RestartReason::SecureBoot;
        let remaining = self.remaining.clone();
        let request = RestartRequest::new(self.machine, reason, self.choices, remaining);
        Ok(if request.is_out_of_reach() {
            FirmwareRestart::OnSite(request.choices)
        } else {
            FirmwareRestart::Proposed(request)
        })
    }
}

impl<'a> SecureBootChange<'a> {
    /// Once the user wants it.
    pub fn new(
        machine: &'a dyn Machine,
        inputs: SecureBootInputs<'a>,
    ) -> Result<Self, SecureBootRefusal> {
        let turn = SecureBootTurn::new(inputs.plan, inputs.analysis)?;
        let report = Report::default();
        check_drivers(machine, inputs.plan, &report)?;
        let remaining = inputs.plan.ids_to_run();
        let settings = FirmwareSettings {
            machine,
            plan: inputs.plan,
            report,
            choices: inputs.choices,
            remaining: remaining.into_iter().map(str::to_owned).collect(),
            has_personal_key: inputs.analysis.detection(Detection::PersonalKey) == Answer::Yes,
        };
        Ok(match turn {
            SecureBootTurn::On => Self::on(inputs, settings),
            SecureBootTurn::Off => Self {
                turn,
                refused_kernels: None,
                stopped_software: Vec::new(),
                default_kernel_ignored: None,
                next: SecureBootNext::Firmware(settings),
            },
        })
    }

    fn on(inputs: SecureBootInputs<'a>, mut settings: FirmwareSettings<'a>) -> Self {
        let SecureBootInputs {
            plan,
            choices,
            is_resumed,
            catalogue,
            analysis,
        } = inputs;
        let (default_kernel_ignored, next) = match precautions(catalogue, analysis, choices, plan) {
            Err(obstacle) => (None, SecureBootNext::Prevented(obstacle)),
            Ok(before) => {
                let mut warnings = before.plan.warnings.iter();
                let ignored = warnings.find(|w| matches!(w, Warning::DefaultKernelIgnored { .. }));
                let ignored = ignored.cloned();
                let first = before.plan.ids_to_run();
                let next = if first.is_empty() {
                    // What Secure Boot needs does not wait there: it would be to prepare.
                    match CodeBeforeUpdates::new(settings.machine, plan, false) {
                        Some(code) => SecureBootNext::RestartFirst {
                            advice: code.advice,
                            needs_presence: code.needs_presence,
                        },
                        None => SecureBootNext::Firmware(settings),
                    }
                } else {
                    let is_later = |id: &String| !first.contains(&id.as_str());
                    settings.remaining.retain(is_later);
                    SecureBootNext::Prepare(SecureBootPreparation {
                        asks_for_key: asks_for_key(&before.plan),
                        plan: before.plan,
                        restart_first: before.restart_first,
                        is_resumed,
                        catalogue,
                        analysis,
                        settings,
                        applied: LastReport::default(),
                    })
                };
                (ignored, next)
            }
        };
        Self {
            turn: SecureBootTurn::On,
            refused_kernels: refused_kernels(catalogue, analysis),
            stopped_software: lost_with_secure_boot(catalogue, analysis),
            default_kernel_ignored,
            next,
        }
    }
}
