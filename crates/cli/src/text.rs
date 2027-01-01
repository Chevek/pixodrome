//! Puts the plan and its reason codes into English sentences.

use std::io::{self, Write};

use crate::Failure;
use crate::apply::printable;
use crate::commands::{Display, Steps};
use crate::default_kernel;
use crate::driver_module;
use crate::eac::blocking_option;
use crate::end_of_life;
use crate::former_fedora_kernel;
use crate::kept_kernel;
use crate::other_desktops;
use crate::secure_boot::write_secure_boot;
use crate::style::{Style, Styles};
use crate::unfinished_driver;

use pixodrome_engine::{
    ActionKind, Analysis, Answer, ChoiceError, Desktop, Detection, Excluded, ExcludedReason,
    FedoraDefault, FormerKeyStep, GuidedStep, KernelRefusal, LIST_ENROLLED_KEYS, LOCAL_KEY_REMOVAL,
    LOCAL_KEY_REQUEST, LeftInPlaceReason, LeftoverOutcome, Mode, Modification, NotReady,
    NotReadyReason, Plan, PlannedLeftover, REBUILD_DRIVER, REBUILD_OTHER_MODULES,
    REMOVE_REFUSED_KERNELS, REMOVE_SUPERSEDED_KERNEL, Refusal, RefusedKernels, Retained,
    RetainedReason, SUPPORTED_FEDORA, SoftwareLoss, StartingKernel, State, UndeterminedReason,
    Warning, WayOut,
};

/// What the user reads the plan for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    /// Only to know.
    Read,
    /// To decide whether to apply it.
    Apply,
}

/// Shows the commands only if it is told how to display them.
pub fn write_plan(
    output: &mut dyn Write,
    styles: Styles,
    analysis: &Analysis,
    plan: &Plan,
    purpose: Purpose,
    commands: Option<&Display>,
) -> io::Result<()> {
    let heading = |text: &str| styles.paint(Style::Heading, text);
    let title = format!("Pixodrome plan for {}", system(analysis));
    writeln!(output, "{}", heading(&title))?;
    writeln!(
        output,
        "{}",
        match purpose {
            Purpose::Read =>
                "This only shows what would be done: nothing is changed on the system.",
            Purpose::Apply => "Nothing is changed on the system before you confirm.",
        }
    )?;

    if let Some(part) = &plan.secure_boot {
        write_secure_boot(output, styles, part)?;
    }
    writeln!(output, "\n{}", heading("Detected on this computer:"))?;
    let in_setup_mode = analysis.detection(Detection::SetupMode) == Answer::Yes;
    for found in Detection::ALL {
        let answer = match analysis.detection(found) {
            Answer::Yes if found == Detection::SecureBoot && in_setup_mode => {
                "off for now, counted as on".into()
            }
            found @ Answer::Undetermined => styles.paint(Style::Undetermined, answer(found)),
            found => answer(found).into(),
        };
        writeln!(output, "   {}: {answer}", detection(found))?;
    }
    for warning in &plan.warnings {
        let label = match warning {
            Warning::LocalKeyFirst { .. }
            | Warning::FormerPersonalKey { .. }
            | Warning::EacEntryLater { .. }
            | Warning::ProtectedGamesOnRequest { .. }
            | Warning::OtherUnknownKey { .. }
            | Warning::SupersededKernel { .. }
            | Warning::KernelWithoutDriver { .. }
            | Warning::OlderKernelPossible { .. } => "Information",
            _ => "Warning",
        };
        let warning = format!("{label}: {}.", self::warning(warning, analysis.desktop));
        let warning = styles.paint_label(Style::Warning, &warning);
        writeln!(output, "\n{warning}")?;
    }

    let (to_apply, done): (Vec<_>, Vec<_>) =
        plan.retained.iter().partition(|retained| retained.to_run());
    if !done.is_empty() {
        let count = done.len();
        let title = format!("Already done, nothing to run ({count}):");
        writeln!(output, "\n{}", heading(&title))?;
    }
    for retained in done {
        Entry::retained("- ".into(), retained, commands).write(output, styles)?;
    }

    let count = to_apply.len();
    let title = format!("Would be applied, in this order ({count}):");
    writeln!(output, "\n{}", heading(&title))?;
    for (index, retained) in to_apply.into_iter().enumerate() {
        Entry::retained(format!("{}.", index + 1), retained, commands).write(output, styles)?;
    }

    // The commands to read before confirming are those that would run.
    let not_now = commands.filter(|_| purpose == Purpose::Read);
    let is_later =
        |excluded: &&Excluded| matches!(excluded.reason, ExcludedReason::AwaitingLocalKey { .. });
    let (later, excluded): (Vec<_>, Vec<_>) = plan.excluded.iter().partition(is_later);
    let awaited = later.first().map(|excluded| &excluded.reason);
    if let Some(ExcludedReason::AwaitingLocalKey { key }) = awaited {
        let title = format!(
            "To come later, once Secure Boot accepts {} ({}):",
            key_of(key),
            later.len()
        );
        writeln!(output, "\n{}", heading(&title))?;
    }
    for excluded in later {
        let mut entry = Entry::excluded(excluded, analysis.desktop, not_now);
        let why = excluded_reason(&excluded.reason, analysis.desktop);
        entry.why = format!("Why later: {why}");
        entry.write(output, styles)?;
    }

    // Adding what something else keeps out would not be enough.
    let comes_if_added = |excluded: &&Excluded| {
        excluded.modification.is_software()
            && matches!(
                excluded.reason,
                ExcludedReason::NotSelected | ExcludedReason::Refused
            )
    };
    let (software, excluded): (Vec<_>, Vec<_>) = excluded.into_iter().partition(comes_if_added);
    if !software.is_empty() {
        let count = software.len();
        let title = format!("Software, only applied if you add it ({count}):");
        writeln!(output, "\n{}", heading(&title))?;
    }
    for excluded in software {
        Entry::excluded(excluded, analysis.desktop, not_now).write(output, styles)?;
    }

    let title = format!("Would not be applied ({}):", excluded.len());
    writeln!(output, "\n{}", heading(&title))?;
    for excluded in excluded {
        Entry::excluded(excluded, analysis.desktop, not_now).write(output, styles)?;
    }

    if !plan.leftovers.is_empty() {
        let count = plan.leftovers.len();
        let title = format!("Leftovers, found or undetermined ({count}):");
        writeln!(output, "\n{}", heading(&title))?;
    }
    for planned in &plan.leftovers {
        let commands = commands.filter(|_| purpose == Purpose::Read || planned.to_run());
        write_leftover(output, styles, planned, analysis.desktop, commands)?;
    }

    if commands.is_none() {
        writeln!(output, "\nAdd --commands to see the exact commands.")?;
    }
    Ok(())
}

/// One modification to apply, with its commands, outside the whole plan.
pub fn write_retained(
    output: &mut dyn Write,
    styles: Styles,
    number: usize,
    retained: &Retained,
    commands: &Display,
) -> io::Result<()> {
    Entry {
        why: "Why: Secure Boot needs it on this computer".into(),
        ..Entry::retained(format!("{number}."), retained, Some(commands))
    }
    .write(output, styles)
}

/// How the plan shows a modification, retained or not.
struct Entry<'a> {
    bullet: String,
    modification: &'a Modification,
    why: String,
    /// The other reasons, if it has several.
    also: Vec<String>,
    /// Absent if it was not checked.
    state: Option<&'a State>,
    is_incomplete: bool,
    /// What else to read before choosing it, on this computer.
    notice_here: Option<&'a str>,
    /// It is there, and this prevents it from working.
    notice_once_there: Option<&'a str>,
    /// How to show the commands, if they are to show.
    commands: Option<&'a Display>,
}

impl<'a> Entry<'a> {
    fn retained(bullet: String, retained: &'a Retained, commands: Option<&'a Display>) -> Self {
        Self {
            bullet,
            modification: retained.modification,
            why: format!("Why: {}", retained_reason(&retained.reason)),
            also: Vec::new(),
            state: Some(&retained.state),
            is_incomplete: retained.is_incomplete,
            notice_here: retained.notice_here,
            notice_once_there: retained.notice_once_there.as_deref(),
            commands: commands.filter(|_| retained.to_run()),
        }
    }

    fn excluded(
        excluded: &'a Excluded,
        desktop: Option<Desktop>,
        commands: Option<&'a Display>,
    ) -> Self {
        let state = excluded.state.as_ref();
        let reason = |reason| excluded_reason(reason, desktop);
        Self {
            bullet: "- ".into(),
            modification: excluded.modification,
            why: format!("Why not: {}", reason(&excluded.reason)),
            also: excluded.other_reasons.iter().map(reason).collect(),
            state,
            is_incomplete: excluded.is_incomplete,
            notice_here: excluded.notice_here,
            notice_once_there: excluded.notice_once_there.as_deref(),
            commands: commands.filter(|_| state.is_none_or(State::to_run)),
        }
    }

    fn write(&self, output: &mut dyn Write, styles: Styles) -> io::Result<()> {
        let modification = self.modification;
        let title = format!("{} {}", self.bullet, modification.title);
        writeln!(output, "\n{}", styles.paint(Style::Entry, &title))?;
        writeln!(
            output,
            "   {}, {}",
            modification.id,
            mode(modification.mode)
        )?;
        writeln!(output, "   On Windows: {}", modification.windows)?;
        writeln!(output, "   {}", self.why)?;
        for reason in &self.also {
            writeln!(output, "   Also: {reason}")?;
        }
        if let Some(state) = self.state {
            let state = styles.paint(state_style(state), &state_text(state));
            writeln!(output, "   State: {state}")?;
        }
        if !modification.requires.is_empty() {
            writeln!(output, "   After: {}", modification.requires.join(", "))?;
        }
        if !modification.requires_any.is_empty() {
            let candidates = modification.requires_any.join(", ");
            writeln!(output, "   After one of: {candidates}")?;
        }
        if let Some(key) = &modification.signed_by {
            writeln!(
                output,
                "   With Secure Boot or in Setup Mode, after one of: {key}"
            )?;
        }
        if !modification.requires_if_nvidia.is_empty() {
            let candidates = modification.requires_if_nvidia.join(", ");
            writeln!(output, "   With an NVIDIA card, after one of: {candidates}")?;
        }
        let notices = [
            modification.notice.as_deref(),
            self.notice_here,
            self.notice_once_there,
        ];
        for notice in notices.into_iter().flatten() {
            let warning = styles.paint(Style::Warning, "Warning");
            writeln!(output, "   {warning}: {}", printable(notice))?;
        }
        let needs_file = matches!(modification.guided, Some(GuidedStep::DownloadedFile(_)));
        if needs_file && self.is_incomplete {
            let incomplete = styles.paint(Style::Action, "Incomplete");
            writeln!(
                output,
                "   {incomplete}: a part of it is missing. Its commands put it back, and its file \
                 is already there: Pixodrome does not ask for it."
            )?;
        } else if let Some(step) = &modification.guided {
            let guided = styles.paint(Style::Action, "Guided step");
            let action = match step {
                GuidedStep::MokScreen => "this one will need an action from you".into(),
                GuidedStep::DownloadedFile(file) if self.state == Some(&State::UpdateAvailable) => {
                    format!(
                        "a more recent version is in your downloads folder. Pixodrome asks for its \
                         file just before applying{}. Official page: {}",
                        if file.license.is_some() {
                            ", then shows its license if it has changed"
                        } else {
                            ""
                        },
                        file.page
                    )
                }
                GuidedStep::DownloadedFile(file) => format!(
                    "you download its file yourself, and Pixodrome asks for it just before \
                     applying{}. Official page: {}",
                    if file.license.is_some() {
                        ", then shows its license, which you accept or not"
                    } else {
                        ""
                    },
                    file.page
                ),
            };
            writeln!(output, "   {guided}: {action}")?;
        }
        if let Some(display) = self.commands {
            let steps = Steps::from(modification);
            // A repair needs neither the file nor its license.
            let steps = if self.is_incomplete {
                steps.without_preparation()
            } else {
                steps
            };
            steps.write(output, display)?;
        }
        Ok(())
    }
}

fn write_leftover(
    output: &mut dyn Write,
    styles: Styles,
    planned: &PlannedLeftover,
    desktop: Option<Desktop>,
    commands: Option<&Display>,
) -> io::Result<()> {
    let PlannedLeftover { leftover, outcome } = planned;
    let style = match outcome {
        LeftoverOutcome::Replaced { .. }
        | LeftoverOutcome::ReplacedIfPresent { .. }
        | LeftoverOutcome::OwnAction { .. } => Some(Style::ToDo),
        LeftoverOutcome::Uncertain { .. } => Some(Style::Undetermined),
        LeftoverOutcome::LeftInPlace(_) => None,
    };
    let (outcome, why) = match outcome {
        LeftoverOutcome::Replaced { by } => (
            format!("replaced by {by}"),
            format!("{by} would be applied, and its commands replace it"),
        ),
        LeftoverOutcome::ReplacedIfPresent { by, reason } => (
            format!("replaced by {by} if it is on this computer"),
            format!(
                "undetermined, {}; {by} would be applied, and its commands replace it",
                undetermined_reason(reason)
            ),
        ),
        LeftoverOutcome::Uncertain { by, undetermined } => {
            let undetermined = match undetermined {
                Some(reason) => format!("undetermined, {}; ", undetermined_reason(reason)),
                None => String::new(),
            };
            (
                "uncertain".into(),
                format!(
                    "{undetermined}{by} would be applied, but Pixodrome does not support \
                     replacing this leftover with it yet"
                ),
            )
        }
        LeftoverOutcome::OwnAction { kind, absent } => {
            let (outcome, verb) = match kind {
                ActionKind::Replace => ("replaced", "replace"),
                ActionKind::Remove => ("removed", "remove"),
            };
            let absent = match absent.as_slice() {
                [] => String::new(),
                absent => format!("not found on this computer: {}; ", detection_names(absent)),
            };
            (
                outcome.into(),
                format!("{absent}its own commands would {verb} it"),
            )
        }
        LeftoverOutcome::LeftInPlace(reason) => (
            "left in place".into(),
            left_in_place_reason(reason, desktop),
        ),
    };
    let outcome = style.map_or(outcome.clone(), |style| styles.paint(style, &outcome));
    let title = format!("- {}", leftover.title);
    writeln!(output, "\n{}", styles.paint(Style::Entry, &title))?;
    writeln!(output, "   {}", leftover.id)?;
    writeln!(output, "   {}", leftover.explanation)?;
    writeln!(output, "   Outcome: {outcome}")?;
    writeln!(output, "   Why: {why}")?;
    if let (Some(action), Some(display)) = (leftover.own_action(), commands) {
        Steps::from(action).write(output, display)?;
    }
    Ok(())
}

pub fn failure(failure: &Failure) -> String {
    match failure {
        Failure::Machine(refusal) => {
            format!("No plan for this computer: {}.", self::refusal(refusal))
        }
        Failure::UnreadableCatalogue { path, error } => {
            format!("Cannot read the catalogue {path}: {error}")
        }
        Failure::Catalogue { path, error } => {
            format!("The catalogue {path} is invalid: {error}")
        }
        Failure::Choices(error) => {
            format!("No plan for these choices: {}.", choice_error(error))
        }
    }
}

pub fn refusal(refusal: &Refusal) -> String {
    match refusal {
        Refusal::NotFedora { found } => {
            let found = quoted_or(found, "this system");
            format!(
                "{found} is not supported: Pixodrome needs Fedora {}",
                supported_fedora()
            )
        }
        Refusal::FedoraAtomic => {
            "Fedora Atomic is not supported: its system files cannot be changed with DNF".into()
        }
        Refusal::VersionTooOld { found } => format!(
            "Fedora {found} is too old: Pixodrome needs Fedora {}. Upgrade Fedora to one of these \
             versions, then run this command again",
            supported_fedora()
        ),
        Refusal::VersionTooRecent { found } => version_too_recent(found, &SUPPORTED_FEDORA),
        Refusal::UnknownVersion { found: Some(found) } => format!(
            "Fedora {found:?} is not a version that Pixodrome knows: it needs Fedora {}",
            supported_fedora()
        ),
        Refusal::UnknownVersion { found: None } => format!(
            "the version of this Fedora cannot be read: Pixodrome needs Fedora {}",
            supported_fedora()
        ),
        Refusal::PastEndOfLife { fedora, end, today } => end_of_life::past(*fedora, *end, *today),
        Refusal::Unreadable { path } => {
            format!("{path} cannot be read, so the system cannot be identified")
        }
    }
}

/// Also said by the root helper, with the versions that it supports.
pub fn version_too_recent(found: &str, supported: &[u32]) -> String {
    format!(
        "Fedora {found} is too recent for this version of Pixodrome, made for Fedora {}. Update \
         Pixodrome, then run this command again. Even the latest Pixodrome may not support Fedora \
         {found} yet: if so, wait for its next version",
        either(supported)
    )
}

pub fn choice_error(error: &ChoiceError) -> String {
    match error {
        ChoiceError::Unknown { id } => format!("the catalogue has no modification {id:?}"),
        ChoiceError::EssentialRefused { id } => {
            format!("{id} cannot be refused: it is essential, the other modifications depend on it")
        }
        ChoiceError::AddedAndRefused { id } => format!("{id} is both added and refused"),
        ChoiceError::PrerequisiteRefused {
            choice,
            prerequisite,
        } => format!("{choice} needs {prerequisite}, which you refused"),
        ChoiceError::Incompatible { choices, conflict } => {
            let side = |index: usize| {
                let (choice, id) = (&choices[index], &conflict[index]);
                if choice == id {
                    id.clone()
                } else {
                    format!("{id} (needed by {choice})")
                }
            };
            // What the user asked for is a use of the computer, not a key.
            let why = if ["eac-boot-entry", "secure-boot-mok"]
                .iter()
                .all(|id| conflict.iter().any(|conflict| conflict == id))
            {
                ": the games that use Easy Anti-Cheat v2 refuse to start while this key is enrolled"
            } else {
                ""
            };
            format!("{} and {} are incompatible{why}", side(0), side(1))
        }
    }
}

fn supported_fedora() -> String {
    either(&SUPPORTED_FEDORA)
}

fn either(versions: &[u32]) -> String {
    let versions: Vec<_> = versions.iter().map(u32::to_string).collect();
    versions.join(" or ")
}

fn quoted_or(found: &Option<String>, unknown: &str) -> String {
    match found {
        Some(found) => format!("{found:?}"),
        None => unknown.into(),
    }
}

/// Why a restart is not proposed while these modifications are not done.
pub fn not_yet(unfinished: &str) -> String {
    // They may have failed, or not have started after an interruption.
    let are = if unfinished.contains(", ") {
        "are"
    } else {
        "is"
    };
    format!(
        "Better not restart yet: {unfinished} {are} not done, and the next start may depend on \
         it. Run pixodrome-cli apply again first, without refusing it. If it fails each time, only \
         restart if you can choose the kernel of Fedora in the startup menu"
    )
}

/// What cannot be used with Secure Boot, and what to do about it.
fn not_ready(modifications: &[NotReady], refused: Option<&RefusedKernels>) -> String {
    let mut text = String::from(
        "Do not turn Secure Boot back on yet, nor restore the factory keys in the firmware \
         settings: this computer is not ready for it",
    );
    let restart_first = modifications.iter();
    let restart_first =
        restart_first.filter(|not_ready| not_ready.reason == NotReadyReason::RestartFirst);
    let restart_first: Vec<_> = restart_first
        .map(|not_ready| not_ready.id.clone())
        .collect();
    for NotReady { id, reason } in modifications {
        text.push_str(&match reason {
            NotReadyReason::ToDo => format!(
                ". {id} is needed, and this plan leaves it out: apply it too, \
                 with --add {id}, and without refusing it nor what it needs"
            ),
            NotReadyReason::Incompatible => {
                format!(". {id} is installed, and cannot be used with Secure Boot")
            }
            NotReadyReason::OtherKey => format!(
                ". {id} was built on this computer with another key: once nothing is left to \
                 apply, build it again with the key of this computer, which takes a few minutes, with \
                 {REBUILD_DRIVER}"
            ),
            NotReadyReason::MissingKey => format!(
                ". {id} is installed, but the firmware does not have its key, and this plan \
                 leaves this key out: apply it too, with --add {id}, and without refusing it"
            ),
            NotReadyReason::UnknownSigner => format!(
                ". {id} is installed, and Pixodrome does not know which key signed it: choose an \
                 NVIDIA driver of Pixodrome instead, with --add"
            ),
            NotReadyReason::Undetermined => format!(
                ". Pixodrome could not find out whether {id} is installed, or whether Secure Boot \
                 would accept it"
            ),
            // The same for all of them: said once, below.
            NotReadyReason::RestartFirst => String::new(),
            NotReadyReason::KernelInUse => format!(
                ". Secure Boot would refuse the kernel in use, or Pixodrome could not find out: \
                 restart first, and choose the kernel of Fedora in the startup menu. If another \
                 one starts by default, --add {id} changes that"
            ),
            NotReadyReason::OtherKernel => format!(
                ". Secure Boot would refuse a kernel that another program installed, or Pixodrome \
                 could not find out, and this kernel may start by default: apply {id} too, with \
                 --add {id}"
            ),
            NotReadyReason::DefaultKernelIgnored => format!(
                ". Secure Boot would refuse a kernel of this computer, and the startup \
                 menu may start it in spite of {id}: see the warning about this menu"
            ),
        });
    }
    if !restart_first.is_empty() {
        let counts = match restart_first[..] {
            [_] => "counts",
            _ => "count",
        };
        text.push_str(&format!(
            ". {} only {counts} once applied, and after the next normal restart",
            restart_first.join(", ")
        ));
    }
    let is_told = |kernel: &String| modifications.iter().any(|one| one.id == *kernel);
    if let Some(refused) = refused.filter(|refused| !refused.kernels.iter().any(is_told)) {
        text.push_str(&refused_later(refused));
    }
    // The same for all of them: said once.
    let mut reasons = modifications.iter().map(|one| &one.reason);
    if reasons.any(|reason| *reason == NotReadyReason::Incompatible) {
        text.push_str(&format!(
            ". Remove the CachyOS kernels, with {REMOVE_REFUSED_KERNELS}. DNF keeps the kernel in \
             use: if it is one of them, first restart and choose the kernel of Fedora in the \
             startup menu, which Secure Boot accepts. Or keep them, and make the kernel of Fedora \
             the default one again, with --add kernel-fedora-default, and without refusing it. \
             Without a kernel of Fedora to start, this changes nothing, and tells what to do"
        ));
    }
    text.push_str(". Then run pixodrome-cli apply again");
    text
}

/// These kernels are installed, and cannot be used with Secure Boot. What is said of the screen
/// and of the menu was seen: `documentations/noyaux.md`.
fn refused_kernels(refused: &RefusedKernels, fedora: FedoraDefault, ways: &[WayOut]) -> String {
    let kernels = refused.kernels.join(", ");
    let is_unsigned = matches!(
        refused.cause,
        KernelRefusal::NotSigned | KernelRefusal::LosesKey
    );
    let mut text = String::from("Secure Boot is on. ");
    text.push_str(&match refused.cause {
        KernelRefusal::RefusesDriver => format!(
            "{kernels} is installed, and signed with a key of this computer: it can \
             start, but with Secure Boot it refuses the NVIDIA driver, which the graphics card then \
             cannot use. To start another kernel, choose it in the startup menu. Its lines look the \
             same, except for the version: with the arrow keys, choose one without \"cachy\", then \
             press Enter. "
        ),
        KernelRefusal::Undetermined => format!(
            "{kernels} is installed, and cannot be used with it and the NVIDIA \
             driver. Pixodrome could not find out whether the personal key of an older \
             Pixodrome, in the firmware, signs it. If not, Secure Boot refuses to start it: the \
             screen shows \"bad shim signature\", and the startup menu \
            comes once you press a key, or wait. If so, it can start, but it refuses the NVIDIA \
             driver, which the graphics card then cannot use. In both cases, choose another kernel \
             in the startup menu. Its lines look the same, except for the version: with the arrow \
             keys, choose one without \"cachy\", then press Enter. "
        ),
        KernelRefusal::NotSigned => format!(
            "Secure Boot refuses to start {kernels}, which is installed: no key that it accepts \
             signs it. If this kernel is the default one, the computer does not start by \
             itself. The screen shows \"bad shim signature\", then \"you need to load the kernel \
             first\". Press a key, or wait: the startup menu comes. Its lines look the same, except \
             for the version: with the arrow keys, choose one without \"cachy\", then press Enter. "
        ),
        KernelRefusal::LosesKey => format!(
            "{kernels} stays installed, but Secure Boot refuses to start it once the key made on \
             this computer is removed: no other key that it accepts signs it. If you choose this \
             kernel in the startup menu then, the screen shows \"bad shim signature\". Press a key, or \
             wait: the startup menu comes back. Choose a line without \"cachy\", then press Enter. "
        ),
    });
    text.push_str(match fedora {
        FedoraDefault::ToRun if !is_unsigned => {
            "This plan makes the kernel of Fedora the default one again, also after updates: see \
             kernel-fedora-default below. Without a kernel of Fedora to start, it changes nothing, \
             and tells what to do"
        }
        FedoraDefault::ToRun => {
            "This plan makes the kernel of Fedora the default one again, so that the computer \
             starts by itself, also after updates: see kernel-fedora-default below. Without a \
             kernel of Fedora to start, it changes nothing, and tells what to do"
        }
        FedoraDefault::Done if !is_unsigned => {
            "Pixodrome already keeps the kernel of Fedora as the default one"
        }
        FedoraDefault::Done => {
            "Pixodrome already keeps the kernel of Fedora as the default one, so this should not \
             happen any more"
        }
        FedoraDefault::LeftOut => {
            "This plan does not change the default kernel: you may have to choose in this menu at \
             each start"
        }
    });
    text.push_str(". What you can do, as you prefer:");
    for way in ways {
        let way = match way {
            WayOut::StayOnFedora => {
                "stay on the kernel of Fedora: there is nothing else to do".into()
            }
            WayOut::ProtectedGames { add } => protected_games(add),
            WayOut::SignKernels { add } => format!(
                "use the CachyOS kernel with Secure Boot, signed with a key made on this computer, \
                 with {}. It takes {}. After that start, run Pixodrome again: it signs this \
                 kernel, which is then the default one again. Games that use Easy Anti-Cheat v2 \
                 refuse to start while this key is enrolled",
                additions(add),
                SIGNING_STEP
            ),
            WayOut::SignDriver { add } => {
                let still = match refused.cause {
                    KernelRefusal::RefusesDriver => format!("{kernels} still refuses it"),
                    KernelRefusal::NotSigned | KernelRefusal::LosesKey => {
                        format!("Secure Boot still refuses {kernels}")
                    }
                    KernelRefusal::Undetermined => {
                        format!("{kernels} still cannot be used with it and Secure Boot")
                    }
                };
                format!(
                    "keep the NVIDIA driver \"Performance\", and sign it with a key of your \
                     own, with {}. It takes {SIGNING_STEP}. {still}",
                    additions(add)
                )
            }
            WayOut::TurnSecureBootOff => format!(
                "{TURN_SECURE_BOOT_OFF}. Pixodrome then proposes the CachyOS kernel as the default \
                 one again"
            ),
            // For a driver only.
            WayOut::RebuildDriver { .. } => continue,
        };
        text.push_str(&format!("\n   - {way};"));
    }
    text.push_str(&format!(
        "\n   This plan does not uninstall {kernels}. To remove the CachyOS kernels yourself, \
         once the kernel of Fedora is in use: {REMOVE_REFUSED_KERNELS}"
    ));
    text
}

/// The driver of the NVIDIA card is there, and Secure Boot keeps it from loading.
fn refused_driver(
    driver: &str,
    planned_key: Option<&str>,
    replaced_by: Option<&str>,
    ways: &[WayOut],
    rebuild_once_accepted: Option<&str>,
) -> String {
    let rebuilds = |way: &WayOut| matches!(way, WayOut::RebuildDriver { .. });
    let is_built_here = rebuild_once_accepted.is_some() || ways.iter().any(rebuilds);
    let its_key = if is_built_here {
        "the key of this computer, which signs the drivers built here"
    } else {
        "its key"
    };
    let mut text = String::from("Secure Boot is on. ");
    text.push_str(&format!(
        "Secure Boot refuses the NVIDIA driver {driver}, which is installed: no key that it \
         accepts signs it. The graphics card cannot use this driver, and games are slow. "
    ));
    if let Some(by) = replaced_by {
        text.push_str(&format!("This plan replaces it with {by}. "));
    }
    match planned_key {
        // Missing that screen loses nothing: the present driver does not work either.
        Some(key) if replaced_by.is_some() => text.push_str(&format!(
            "It also asks Secure Boot to accept the key of the new driver, with {key}: confirm it \
             on the MOK screen, a blue screen, at the next start. If you miss that screen, \
             games stay slow, as now, and Pixodrome asks for the key again. "
        )),
        Some(key) => text.push_str(&format!(
            "This plan asks Secure Boot to accept {its_key}, with {key}: confirm it on the MOK \
             screen, a blue screen, at the next start. "
        )),
        None => {}
    }
    text.push_str(if planned_key.is_some() || replaced_by.is_some() {
        "What else you can do:"
    } else {
        "What you can do, as you prefer:"
    });
    for way in ways {
        let way = match way {
            // For the kernels only.
            WayOut::StayOnFedora | WayOut::SignKernels { .. } => continue,
            WayOut::ProtectedGames { add } => protected_games(add),
            WayOut::SignDriver { add } => format!(
                "keep this driver, and have Secure Boot accept {its_key}, with {}. It takes \
                 {SIGNING_STEP}",
                additions(add)
            ),
            WayOut::RebuildDriver { command } => format!(
                "build this driver again with the key of this computer, once Secure Boot accepts \
                 this key: {command}. It takes a few minutes, then restart"
            ),
            WayOut::TurnSecureBootOff => TURN_SECURE_BOOT_OFF.into(),
        };
        text.push_str(&format!("\n   - {way};"));
    }
    text.pop();
    if let Some(command) = rebuild_once_accepted {
        text.push_str(&format!(
            ".\n   If Secure Boot accepts the key of this computer and still refuses this driver, \
             another key signed it, or none: build it again with {command}. It takes a few \
             minutes, then restart"
        ));
    }
    text
}

fn protected_games(add: &[String]) -> String {
    format!(
        "change the NVIDIA driver for the one made for Secure Boot and the kernel of Fedora, \
         \"Protected Games\", with {}. Nothing replaces your driver unless you ask",
        additions(add)
    )
}

/// Whether it asks for a driver, which brings the removal of the local key. If not, it asks for
/// this removal by its name.
fn has_driver(add: &[String]) -> bool {
    !add.iter().any(|id| id == LOCAL_KEY_REMOVAL)
}

const SIGNING_STEP: &str = "a code to type at the next start, which Pixodrome gives";

const TURN_SECURE_BOOT_OFF: &str = "turn Secure Boot off again, to find the computer as it was \
    before: answer c when pixodrome-cli apply asks about Secure Boot, which it does once no \
    restart is expected. It shows the steps";

pub fn additions(ids: &[String]) -> String {
    let ids: Vec<_> = ids.iter().map(|id| format!("--add {id}")).collect();
    ids.join(" ")
}

/// What the firmwares of the brands call them: see `documentations/secure-boot.md`.
pub const FACTORY_KEYS: &str = "This choice may be called \"Restore Factory Keys\", \"Reset All \
     Keys\", \"Install Default Secure Boot Keys\", \"Enroll all Factory Default keys\" or \"Restore \
     Secure Boot to Factory Settings\"";

/// What the computer starts with while a key waits for the MOK screen. Nothing if this is not known.
pub fn starts_with(kernel: Option<StartingKernel>) -> Option<&'static str> {
    Some(match kernel? {
        StartingKernel::Fedora => "the computer starts with the kernel of Fedora",
        StartingKernel::Cachyos => {
            "the computer starts with the CachyOS kernel that is installed and that Secure Boot \
             already accepts"
        }
    })
}

/// `desktop` is that of the plan: the tools that are named depend on it.
pub fn warning(warning: &Warning, desktop: Option<Desktop>) -> String {
    const NO_UNDO: &str = "Pixodrome cannot undo a modification yet: it stays on the system";
    match warning {
        Warning::DriverModuleMissing {
            kernels,
            repair,
            drivers,
            older_kernel,
            unfinished,
        } => driver_module::explanation(
            kernels.as_deref(),
            repair.as_deref(),
            drivers,
            older_kernel.as_ref(),
            unfinished.as_ref(),
            desktop,
        ),
        Warning::RestartExpected(expected) if !expected.is_wanted() => {
            "a blue screen in English may come at the next start, for a request of an application \
             that failed, and nothing says which code it would ask for. Better not restart yet: \
             pixodrome-cli apply says what to do first"
                .to_owned()
        }
        Warning::RestartExpected(expected) => {
            let mut text = format!(
                "a restart is still expected, for: {}",
                expected.modifications.join(", ")
            );
            if expected.unfinished.is_empty() {
                text.push_str(". pixodrome-cli apply proposes it, as soon as it is safe");
            } else {
                text.push_str(&format!(". {}", not_yet(&expected.unfinished.join(", "))));
            }
            if expected.mok_screen.is_some() {
                text.push_str(
                    ". At that start, a blue screen in English will ask for the code that \
                     Pixodrome gave you: pixodrome-cli apply recalls the steps to follow there",
                );
            }
            text
        }
        Warning::EndOfLife(end_of_life) => end_of_life::warning(end_of_life),
        Warning::KernelOfFormerFedora { left, replacement } => {
            former_fedora_kernel::warning(left, *replacement)
        }
        Warning::UntestedDesktop { found, installed } => other_desktops::untested(found, installed),
        Warning::NoDesktop { installed } => other_desktops::none(installed),
        Warning::DefaultKernelIgnored {
            is_known,
            driver,
            kernel_choice,
        } => {
            let say = if *is_known {
                default_kernel::ignored
            } else {
                default_kernel::unknown
            };
            say(driver.as_deref(), kernel_choice.as_deref())
        }
        Warning::LocalKeyFirst {
            key,
            waiting,
            kept,
            refused_driver,
            starts_on,
        } => {
            let until_then = if kept.is_empty() {
                let refused = "Secure Boot would refuse what only this key signs";
                match starts_with(*starts_on) {
                    Some(start) if *starts_on == Some(StartingKernel::Fedora) => {
                        format!("{refused}, so {start}")
                    }
                    Some(start) => start.into(),
                    None => format!("{refused}, so it waits"),
                }
            } else {
                let kept = kept.join(", ");
                format!("Secure Boot would refuse the new driver, so nothing replaces {kept}")
            };
            let refused = refused_driver.as_ref().map_or_else(String::new, |driver| {
                format!(
                    ". Secure Boot also refuses the NVIDIA driver {driver}, which is installed, until \
                     it accepts this key: the graphics card cannot use it, and games are slow"
                )
            });
            format!(
                "{} {} to come later, once Secure Boot accepts {}. \
                 {key} asks for this key, which you confirm on a blue screen at the next start. \
                 Until then, {until_then}, even if you miss that screen. After that start, run \
                 pixodrome-cli apply again with the same options. If Secure Boot already accepts \
                 this key, no blue screen comes: run it again at once{refused}",
                waiting.join(", "),
                are(waiting),
                key_of(key)
            )
        }
        Warning::FormerPersonalKey {
            leftover,
            signed,
            next,
        } => former_personal_key(leftover, signed, next),
        Warning::EacEntryLater { id, after, .. } => format!(
            "{id}, the startup entry for the games that need Easy Anti-Cheat v2, does not come yet: \
             these games refuse the unknown MOK key of this computer. {after} asks to remove the \
             key made on this computer, which only the next start does, once you confirm it on the MOK screen. \
             After that start, run Pixodrome again: if no unknown key is left, it can add this \
             entry"
        ),
        Warning::ProtectedGamesOnRequest { add } => format!(
            "the games that need Easy Anti-Cheat v2, like Fortnite, refuse the key made on this \
             computer, which Secure Boot accepts. You can go back to them, with {}. It asks to \
             remove this key, only once this computer starts without it: with the kernel of \
             Fedora{}. You confirm it with a code at the next start, then run Pixodrome again. \
             Nothing changes unless you ask",
            additions(add),
            if has_driver(add) {
                " and the NVIDIA driver \"Protected Games\""
            } else {
                ""
            }
        ),
        Warning::OtherUnknownKey { id } => format!(
            "{id}, the startup entry for the games that need Easy Anti-Cheat v2, stays out: \
             Secure Boot accepts an unknown MOK key that is not the one made on this computer, and \
             these games refuse it. Pixodrome never removes it: another program or you added it, \
             and may need it. To see the keys: {LIST_ENROLLED_KEYS}"
        ),
        Warning::TurnSecureBootBackOn { erases, refused } => {
            restore_factory_keys(erases.as_deref(), refused.as_ref())
        }
        Warning::NotReadyForSecureBoot {
            modifications,
            refused,
        } => not_ready(modifications, refused.as_ref()),
        Warning::KernelsUnknown {
            kernels,
            fedora_default,
        } => kernels_unknown(kernels, *fedora_default),
        Warning::KernelWithoutDriver { kernels, driver } => without_driver(kernels, driver),
        Warning::UnsignedKernels { kernels } => format!(
            "nothing signs {} for Secure Boot, which is off. If you turn Secure Boot on later, it \
             will not start any more. Before that, run pixodrome-cli apply and answer that you want \
             to change Secure Boot: it first makes the kernel of Fedora the default one again. If \
             Secure Boot is already on, choose the kernel of Fedora in the startup menu, or turn \
             Secure Boot off again in the firmware settings",
            kernels.join(", ")
        ),
        Warning::SupersededKernel { installed, by } => format!(
            "{installed} is installed, but the NVIDIA driver of the 580 series, made for a \
             card of this computer, cannot be built for its recent versions. This plan has {by} instead: with \
             kernel-cachyos-default, the computer starts on it by default, once the driver is \
             built for it. {installed} stays installed, and in the startup menu. To remove it \
             yourself, once the computer has started on {by}: {REMOVE_SUPERSEDED_KERNEL}"
        ),
        Warning::RefusedKernels {
            refused,
            fedora_default,
            ways,
        } => refused_kernels(refused, *fedora_default, ways),
        Warning::EacEntryBlocked { id, options } => {
            let options: Vec<_> = options.iter().map(|o| blocking_option(o, false)).collect();
            format!(
                "a startup option prevented the EAC entry the last time that Pixodrome looked. {} \
                 This may have changed since: applying {id} looks again",
                options.join(" ")
            )
        }
        Warning::OlderKernel {
            id,
            kernel,
            current,
        } => format!(
            "{id} brings the Linux kernel {kernel}, older than {current}, which this computer \
             has now. This computer will start with the older one, without the latest fixes, \
             security fixes included, until this driver has an update. The newer one stays in \
             the startup menu, without the NVIDIA driver"
        ),
        Warning::UnknownKernel { id } => format!(
            "Pixodrome could not find out which Linux kernel {id} brings. It may be older than \
             the one that this computer has now, and lack the latest security fixes"
        ),
        Warning::OlderKernelPossible(possible) => kept_kernel::possible(possible),
        Warning::KernelKept {
            kept,
            protected_games,
        } => kept_kernel::kept(kept, protected_games),
        Warning::DriverUnfinished { unfinished, repair } => {
            unfinished_driver::explanation(unfinished, repair.as_deref())
        }
        Warning::NvidiaTooOld => {
            "the NVIDIA graphics card of this computer is too old for every driver that \
             Pixodrome can install. It keeps its present driver"
                .into()
        }
        Warning::NvidiaTwoSeries => {
            "this computer has NVIDIA graphics cards of two driver series, the current one and \
             580, and only one driver can be installed. The other card gets none from Pixodrome"
                .into()
        }
        Warning::NvidiaFreeDriver => {
            "this plan has no NVIDIA driver. Unless you installed one yourself, the graphics \
             card uses nouveau, the free driver included in Fedora"
                .into()
        }
        Warning::NvidiaKeyMissing {
            driver,
            planned_key,
            replaced_by,
            ways,
            rebuild_once_accepted,
            ..
        } => refused_driver(
            driver,
            planned_key.as_deref(),
            replaced_by.as_deref(),
            ways,
            *rebuild_once_accepted,
        ),
        Warning::KernelNeedsDriver {
            kernel,
            applied,
            add,
            installed,
        } => {
            let installed = match &installed[..] {
                [] => String::new(),
                kernels => format!(". Until then, {}", without_driver(kernels, applied)),
            };
            format!(
                "{kernel} needs the NVIDIA driver \"Performance\", and is left out: {applied}, \
                 \"Protected Games\", only works with the kernel of Fedora, and nothing replaces it \
                 unless you ask. To use CachyOS, add both: {}. Games that need Easy Anti-Cheat v2 then \
                 refuse to start{installed}",
                additions(add)
            )
        }
        Warning::AppliedIncompatible { applied, with } => format!(
            "{applied} is already applied and incompatible with {}, retained below. {NO_UNDO}",
            with.join(", ")
        ),
        Warning::AppliedKept { id } => format!(
            "{id} is already applied, but this plan cannot retain it: see why below. It stays on \
             the system, and nothing replaces it unless you add another one of its group"
        ),
        Warning::LeftoverIncompatible { leftover, with } => format!(
            "the leftover {leftover} is on this computer and incompatible with {}, retained below. \
             Nothing in this plan is known to replace it",
            with.join(", ")
        ),
        Warning::UnsupportedReplacement { leftover, by } => format!(
            "Pixodrome does not support switching from the leftover {leftover}, found or \
             undetermined, to {by} yet. The commands of {by} are not made for it: they may fail, \
             or leave both on the system"
        ),
        Warning::AppliedIncompatibleLeftover { applied, leftovers } => format!(
            "{applied} is already applied and incompatible with these leftovers: {}. {NO_UNDO}",
            leftovers.join(", ")
        ),
        Warning::AppliedRefused { id } => {
            format!("you refused {id}, which is already applied. {NO_UNDO}")
        }
        Warning::InstalledSoftwareRefused { id } => format!(
            "you refused {id}, which is already installed. A plan never removes anything: to \
             uninstall it, run \"pixodrome-cli uninstall {id}\""
        ),
        Warning::SoftwareLost { id, cause } => match cause {
            SoftwareLoss::RemovedBy { by } => format!(
                "{id} leaves with {by}, retained below, unless another package needs it: this driver \
                 removes the tool that builds its module, an addition to the Linux kernel. The rest \
                 works as before"
            ),
            SoftwareLoss::SecureBoot => format!(
                "{id} does not work with Secure Boot, which refuses its module, an addition to the \
                 Linux kernel. The rest works as before. To remove it: pixodrome-cli uninstall {id}"
            ),
            SoftwareLoss::KeyRemoved => format!(
                "{id} no longer works with Secure Boot once the key of this computer is removed: this \
                 key signs its module, an addition to the Linux kernel, or would have to. The rest works as before. To remove it: \
                 pixodrome-cli uninstall {id}"
            ),
        },
    }
}

/// The verb for these.
/// The firmware is in Setup Mode, and nothing that Pixodrome knows would be refused.
fn restore_factory_keys(erases: Option<&str>, refused: Option<&RefusedKernels>) -> String {
    let mut text = format!(
        "the firmware is in Setup Mode, so Secure Boot is off, and this computer is ready for it. \
         In the firmware settings (systemctl reboot --firmware-setup), first restore the factory \
         keys, then turn Secure Boot on before you leave. {FACTORY_KEYS}. Have your BitLocker and \
         LUKS recovery keys at hand for this. If akmods builds other modules here, such as \
         v4l2loopback or VirtualBox, the key made on this computer has to sign them first: ask for \
         it with --add secure-boot-mok if this is not done, confirm it at the next start, then run, \
         in bash: {REBUILD_OTHER_MODULES}"
    );
    if let Some(key) = erases {
        text.push_str(&format!(
            ". Restoring the factory keys also erases your former personal key ({key}): nothing \
             that Pixodrome knows needs it any more"
        ));
    }
    if let Some(refused) = refused {
        text.push_str(&refused_later(refused));
    }
    text
}

/// In Setup Mode, of kernels that do not keep the computer from starting.
fn refused_later(refused: &RefusedKernels) -> String {
    format!(
        ". {} {} installed, and Secure Boot will refuse to start {}: in the startup menu, choose a \
         line without \"cachy\". Once Secure Boot is on, Pixodrome says how to make {} start",
        refused.kernels.join(", "),
        stay(&refused.kernels),
        them(&refused.kernels),
        them(&refused.kernels)
    )
}

/// These CachyOS kernels, next to the driver "Protected Games".
fn without_driver(kernels: &[String], driver: &str) -> String {
    format!(
        "{} {} installed, but the NVIDIA driver {driver} only works with the kernel of Fedora. In the \
         startup menu, choose a line without \"cachy\": with the other ones, the graphics card cannot \
         use this driver, and games are slow",
        kernels.join(", "),
        stay(kernels)
    )
}

fn stay(ids: &[String]) -> &'static str {
    match ids {
        [_] => "stays",
        _ => "stay",
    }
}

fn them(ids: &[String]) -> &'static str {
    match ids {
        [_] => "it",
        _ => "them",
    }
}

/// Neither refused nor safe.
fn kernels_unknown(kernels: &[String], fedora: FedoraDefault) -> String {
    let fedora = match fedora {
        FedoraDefault::ToRun => "This plan makes the kernel of Fedora the default one again",
        FedoraDefault::Done => "Pixodrome already keeps the kernel of Fedora as the default one",
        FedoraDefault::LeftOut => {
            "To start on the kernel of Fedora by default until this is known: --add \
             kernel-fedora-default"
        }
    };
    format!(
        "Pixodrome could not find out whether Secure Boot accepts {}. If not, the computer does not \
         start on {}: the screen shows \"bad shim signature\". Press a key, or wait: the startup menu \
         comes. Choose a line without \"cachy\", then press Enter. {fedora}",
        kernels.join(", "),
        them(kernels)
    )
}

fn former_personal_key(leftover: &str, signed: &[String], next: &FormerKeyStep) -> String {
    let mut text = format!(
        "the firmware has a personal key, made on this computer ({leftover}). A \
         single key, confirmed on the MOK screen, now replaces it. Nothing is urgent, and \
         Pixodrome converts nothing by itself"
    );
    let signed = signed.join(", ");
    let can_go = *next == FormerKeyStep::RestoreFactoryKeys;
    if !signed.is_empty() && !can_go {
        text.push_str(&format!(
            ". What this personal key signed goes on starting as long as it is there. Do not \
             restore the factory keys in the firmware settings yet: that would erase it, and \
             Secure Boot would then refuse {signed}"
        ));
    }
    let step = match next {
        FormerKeyStep::TurnSecureBootOn => {
            "To do without this personal key, Secure Boot has to be on first. Run pixodrome-cli \
             apply and answer that you want to change Secure Boot: it checks that this computer is \
             ready, then shows how to turn it on without losing this key. Once it is on, run \
             pixodrome-cli apply again: it shows what comes next"
                .into()
        }
        FormerKeyStep::AskForLocalKey { add } => format!(
            "To do without it, run pixodrome-cli apply again with these options added: {}. You \
             confirm the new key on a blue screen at the next start. Until then, nothing changes. \
             After that start, run it again: it shows what comes next. The games that need Easy \
             Anti-Cheat v2, like Fortnite, refuse the new key",
            add.iter()
                .map(|id| format!("--add {id}"))
                .collect::<Vec<_>>()
                .join(" ")
        ),
        FormerKeyStep::ConfirmLocalKey => {
            "The new key is asked for: confirm it on the blue screen at the next start, then run \
             pixodrome-cli apply again, which shows what comes next. If you miss that screen, \
             nothing is lost: ask for the key again"
                .into()
        }
        FormerKeyStep::SignKernels => {
            "Secure Boot accepts the new key, and kernel-cachyos-local-signing signs the CachyOS \
             kernels with it, unless you refuse it. Then run pixodrome-cli again: it shows what \
             comes next"
                .into()
        }
        FormerKeyStep::RebuildDriver { command } => format!(
            "Secure Boot accepts the new key. To build the NVIDIA driver again and sign it with \
             this key: {command}. Then run pixodrome-cli again: it shows what comes next"
        ),
        FormerKeyStep::KeepIt => {
            "Leave this personal key there: once the key confirmed on the MOK screen is removed, for \
             the games that need Easy Anti-Cheat v2, no other key signs the CachyOS kernels"
                .into()
        }
        FormerKeyStep::RestoreFactoryKeys => format!(
            "Nothing that Pixodrome knows needs this personal key any more. You can leave it, or \
             restore the factory keys in the firmware settings (systemctl reboot \
             --firmware-setup), which erases it. Have your BitLocker and LUKS recovery keys at hand \
             for this. If akmods builds other modules here, such as v4l2loopback or VirtualBox, the \
             new key has to sign them first: ask for it with --add secure-boot-mok if this is not \
             done, confirm it at the next start, then run, in bash: {REBUILD_OTHER_MODULES}"
        ),
    };
    text.push_str(&format!(". {step}"));
    if !signed.is_empty() && can_go {
        text.push_str(&format!(
            ". Without this personal key, Secure Boot refuses {signed}, which already cannot be used \
             with the NVIDIA driver"
        ));
    }
    text
}

pub fn are(ids: &[String]) -> &'static str {
    match ids {
        [_] => "is",
        _ => "are",
    }
}

fn retained_reason(reason: &RetainedReason) -> String {
    match reason {
        RetainedReason::Essential => "essential, Pixodrome cannot work without it".into(),
        RetainedReason::UsefulToEveryone => "useful on every computer".into(),
        RetainedReason::MadeForDesktop(d) => format!("made for your desktop, {}", desktop(*d)),
        RetainedReason::Detected { detections } => {
            format!("found on this computer: {}", detection_names(detections))
        }
        RetainedReason::SelectedByDefault => "optional, selected at first".into(),
        RetainedReason::AlreadyApplied => "already applied, so it stays".into(),
        RetainedReason::PreferredWith { detections } => {
            format!(
                "the preferred choice on a computer with: {}",
                detection_names(detections)
            )
        }
        RetainedReason::FirstOfGroup => "the first possible one of its group".into(),
        RetainedReason::RefusedKernels(RefusedKernels { kernels, cause }) => {
            let kernels = kernels.join(", ");
            match cause {
                KernelRefusal::NotSigned => {
                    format!(
                        "Secure Boot refuses to start {kernels}, which may be the default kernel"
                    )
                }
                KernelRefusal::LosesKey => format!(
                    "without the key of this computer, Secure Boot refuses to start {kernels}, which \
                     may be the default kernel"
                ),
                KernelRefusal::RefusesDriver => format!(
                    "with Secure Boot, the NVIDIA driver is refused by {kernels}, which may be the \
                     default kernel"
                ),
                KernelRefusal::Undetermined => format!(
                    "with Secure Boot, the NVIDIA driver cannot be used with {kernels}, which may be \
                     the default kernel"
                ),
            }
        }
        RetainedReason::Chosen => "you added it".into(),
        RetainedReason::UpdateOffered => {
            "already installed, and you have downloaded a more recent version".into()
        }
        RetainedReason::NeededBy { modifications } => {
            format!("needed by {}", modifications.join(", "))
        }
        RetainedReason::RequiredBy { choice } => format!("needed by {choice}, which you added"),
        RetainedReason::SelectedWith { software } => {
            format!("comes with {software}, unless you refuse it")
        }
    }
}

/// The key that a modification asks Secure Boot to accept, in words.
pub fn key_of(modification: &str) -> &'static str {
    if modification == LOCAL_KEY_REQUEST {
        "the key made on this computer"
    } else {
        "the key of Universal Blue"
    }
}

/// `plan_desktop`: the one that the plan is for, if there is one.
fn excluded_reason(reason: &ExcludedReason, plan_desktop: Option<Desktop>) -> String {
    match reason {
        ExcludedReason::OtherDesktop { desktops } => {
            let names: Vec<_> = desktops.iter().copied().map(desktop).collect();
            match plan_desktop {
                Some(_) => format!("made for another desktop: {}", names.join(", ")),
                None => format!("made only for {}", names.join(" and ")),
            }
        }
        ExcludedReason::NotDetected { detections } => {
            format!(
                "not found on this computer: {}",
                detection_names(detections)
            )
        }
        ExcludedReason::NoneDetected { detections } => {
            format!(
                "needs one of these, none found: {}",
                detection_names(detections)
            )
        }
        ExcludedReason::RuledOut {
            detections,
            lifted_by,
        } => {
            let names = detection_names(detections);
            match lifted_by {
                Some(id) => format!(
                    "not suited to a computer with: {names}. If you add it, {id} comes with it to \
                     change that"
                ),
                None => format!("not suited to a computer with: {names}"),
            }
        }
        ExcludedReason::Undetermined { detections } => {
            format!(
                "Pixodrome could not determine: {}",
                detection_names(detections)
            )
        }
        ExcludedReason::NotSelected => "optional, not selected at first".into(),
        ExcludedReason::NotRequired => "nothing in this plan needs it".into(),
        ExcludedReason::AwaitingLocalKey { key } => {
            format!("Secure Boot has to accept the key of {key} first, see the information above")
        }
        ExcludedReason::AwaitingKeyRemoval { removal } => {
            format!("it comes after the restart that follows {removal}: run Pixodrome again then")
        }
        ExcludedReason::KeyOnRequest { key } => format!(
            "with Secure Boot, it needs {key}, which you confirm on a blue screen at the next \
             start. It only comes if you add it, in two passes: the key, then this"
        ),
        ExcludedReason::UndoesBeforeRestart { undone } => format!(
            "it would undo {}, just applied, before the restart that it waits for. Until then, it \
             only comes if you add it",
            undone.join(", ")
        ),
        ExcludedReason::DriverModuleMissing => {
            "the NVIDIA driver must work first, see the first warning above".into()
        }
        ExcludedReason::Refused => "you refused it".into(),
        ExcludedReason::OtherChoice { retained } => {
            format!("only one of its group is possible, and this plan takes {retained}")
        }
        ExcludedReason::NoSubstitute { preselected } => format!(
            "it could replace {preselected}, which your refusal leaves out, but only if you add it"
        ),
        ExcludedReason::OtherApplied { applied } => {
            format!("it could replace {applied}, which is already applied, but only if you add it")
        }
        ExcludedReason::LeftoverInPlace { leftover } => format!(
            "it could replace the leftover {leftover}, left in place, but only if you add it"
        ),
        ExcludedReason::UnsupportedReplacement { leftover } => format!(
            "the leftover {leftover} takes its place, and Pixodrome does not support switching \
             from it to this one yet"
        ),
        ExcludedReason::Incompatible { with } => {
            format!(
                "incompatible with {}, which this plan takes first",
                with.join(", ")
            )
        }
        ExcludedReason::LeftoverIncompatible { leftovers } => format!(
            "incompatible with these leftovers, found or undetermined: {}",
            leftovers.join(", ")
        ),
        ExcludedReason::MissingPrerequisites { missing } => {
            format!("it needs {}, not retained", missing.join(", "))
        }
        ExcludedReason::NoAlternativePrerequisite { candidates } => {
            format!("it needs one of {}, none retained", candidates.join(", "))
        }
    }
}

fn left_in_place_reason(reason: &LeftInPlaceReason, plan_desktop: Option<Desktop>) -> String {
    match reason {
        LeftInPlaceReason::OnlyReported => "found, and Pixodrome only reports it".into(),
        LeftInPlaceReason::ReplacementExcluded { by, reason } => format!(
            "only {by} replaces it, which is left out: {}",
            excluded_reason(reason, plan_desktop)
        ),
        LeftInPlaceReason::ReplacementDone { by } => {
            format!("only {by} replaces it, which is already done: its commands would not run")
        }
        LeftInPlaceReason::OnlyOnRequest { candidates } => format!(
            "nothing replaces it unless you choose another one yourself, by adding: {}",
            candidates.join(" or ")
        ),
        LeftInPlaceReason::KeepsRepositoryWhole { repository } => format!(
            "found, so Pixodrome does not limit the {repository} repository: a filter would \
             block their updates"
        ),
        LeftInPlaceReason::PerhapsFiltered { repository, by } => format!(
            "found, but Pixodrome may already limit the {repository} repository, which blocks \
             their updates: only {by} lifts this limit, and it is left out"
        ),
        LeftInPlaceReason::Undetermined(reason) => {
            format!("undetermined, {}", undetermined_reason(reason))
        }
        LeftInPlaceReason::DriverModuleMissing => {
            "the NVIDIA driver must work first, see the first warning above".into()
        }
        LeftInPlaceReason::Refused => "you refused its own commands".into(),
        LeftInPlaceReason::RuledOut { detections } => format!(
            "this computer may use it, with: {}",
            detection_names(detections)
        ),
        LeftInPlaceReason::UndeterminedDetections { detections } => format!(
            "this computer may use it, Pixodrome could not determine: {}",
            detection_names(detections)
        ),
    }
}

fn state_style(state: &State) -> Style {
    match state {
        State::ToDo | State::UpdateAvailable | State::PartsMissing { .. } => Style::ToDo,
        State::Done => Style::Done,
        State::Undetermined { .. } => Style::Undetermined,
    }
}

fn state_text(state: &State) -> String {
    match state {
        State::ToDo => "to do".into(),
        State::Done => "already done".into(),
        State::UpdateAvailable => "applied, an update is available".into(),
        State::PartsMissing { parts } => parts_missing(parts),
        State::Undetermined { reason } => {
            format!("undetermined, {}", undetermined_reason(reason))
        }
    }
}

/// Of a modification that is there without them.
pub fn parts_missing(parts: &[String]) -> String {
    let parts = printable(&parts.join(", "));
    format!("applied, but these parts of it are missing: {parts}")
}

pub fn undetermined_reason(reason: &UndeterminedReason) -> String {
    match reason {
        UndeterminedReason::NotChecked => "it was not checked".into(),
        UndeterminedReason::NeedsRoot => "only root can check it".into(),
        UndeterminedReason::MissingTool { tool: Some(tool) } => {
            format!("checking it needs {tool}, not installed")
        }
        UndeterminedReason::MissingTool { tool: None } => {
            "checking it needs a tool that is not installed".into()
        }
        UndeterminedReason::TimedOut => "its check took too long".into(),
        UndeterminedReason::NetworkUnavailable => {
            "applied, but the network or the update server cannot be reached".into()
        }
        UndeterminedReason::UpdateUnknown => {
            "applied, but whether an update exists could not be checked".into()
        }
        UndeterminedReason::CheckNotRun => "its check could not run".into(),
        UndeterminedReason::Other(unknown) => not_known("for a reason", &unknown.code),
    }
}

/// `what` has a code of a newer Pixodrome: see [`pixodrome_engine::UnknownCode`].
pub fn not_known(what: &str, code: &str) -> String {
    let code = printable(code);
    format!("{what} that this version of Pixodrome does not know ({code})")
}

fn mode(mode: Mode) -> &'static str {
    match mode {
        Mode::Essential => "essential",
        Mode::Auto => "automatic",
        Mode::Optional => "optional",
    }
}

/// The application of this desktop that installs the updates.
pub fn app_store(desktop: Desktop) -> &'static str {
    match desktop {
        Desktop::Gnome => "Software",
        Desktop::Kde => "Discover",
    }
}

/// What installs the updates without GNOME nor KDE Plasma.
pub const UPDATE_WITH_DNF: &str = "sudo dnf upgrade";

/// The version of Fedora, and the desktop of the plan if there is one.
pub fn system(analysis: &Analysis) -> String {
    let fedora = format!("Fedora {}", analysis.fedora);
    match analysis.desktop {
        Some(found) => format!("{fedora} with {}", desktop(found)),
        None => fedora,
    }
}

pub fn desktop(desktop: Desktop) -> &'static str {
    match desktop {
        Desktop::Gnome => "GNOME",
        Desktop::Kde => "KDE Plasma",
    }
}

fn answer(answer: Answer) -> &'static str {
    match answer {
        Answer::Yes => "yes",
        Answer::No => "no",
        Answer::Undetermined => "undetermined",
    }
}

pub fn detection_names(detections: &[Detection]) -> String {
    let names: Vec<_> = detections.iter().copied().map(detection).collect();
    names.join(", ")
}

fn detection(detection: Detection) -> &'static str {
    match detection {
        Detection::GpuAmd => "AMD graphics card",
        Detection::GpuAmdRocm => "AMD graphics card that ROCm can use",
        Detection::GpuIntel => "Intel graphics card",
        Detection::GpuIntelRecent => "recent Intel graphics card",
        Detection::GpuIntelOpencl => "Intel graphics card with OpenCL support",
        Detection::GpuNvidiaCurrent => "NVIDIA graphics card of the current driver series",
        Detection::GpuNvidia580xx => "NVIDIA graphics card of the 580 driver series",
        Detection::GpuNvidiaTooOld => "NVIDIA graphics card too old for the drivers",
        Detection::CpuV3 => "x86-64-v3 processor",
        Detection::CpuV2 => "x86-64-v2 processor or newer",
        Detection::CpuV2Only => "x86-64-v2 processor without v3",
        Detection::Uefi => "UEFI firmware",
        Detection::SecureBootAvailable => "firmware that has Secure Boot",
        Detection::SecureBoot => "Secure Boot",
        Detection::SetupMode => "firmware in Setup Mode",
        Detection::PersonalKey => "personal Secure Boot key in the firmware",
        Detection::Tpm2 => "TPM 2.0",
        Detection::Iommu => "IOMMU",
        Detection::Btrfs => "Btrfs root file system",
        Detection::UnknownMok => "unknown MOK key",
        Detection::DefaultKernelFollowed => "startup menu that starts the default kernel",
        Detection::CachyosWithLocalKey => "CachyOS kernel that the key of this computer can sign",
        Detection::RemovableMok => "key made on this computer, enrolled as a MOK key",
        Detection::PixodromeRepository => "software source of Pixodrome",
    }
}
