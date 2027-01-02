//! `pixodrome-cli apply` and the state of Secure Boot, which only the user changes, in
//! the settings of the firmware: the question before the plan, what has to come first,
//! then the steps to follow there.

use std::io::{self, BufRead, Write};

use pixodrome_application::flow::{
    FirmwareRestart, FirmwareSettings, SecureBootChange, SecureBootInputs, SecureBootNext,
    SecureBootPreparation, SecureBootPrepared, SecureBootRefusal, SecureBootTurn,
};
use pixodrome_engine::{KernelRefusal, Obstacle, RefusedKernels, StoppedSoftware};

use crate::apply::{
    Applied, Situation, apply_after, finish, propose_restart, read_answer, write_code_advice,
    write_driver_build, write_numbered,
};
use crate::background_build::write_not_built;
use crate::commands::Display;
use crate::firmware::{ChangeSteps, write_change_steps};
use crate::remote;
use crate::resume::write_outcome;
use crate::style::Style;
use crate::text::{warning, write_retained};
use crate::{Exit, Session};

/// Whether the user wants to change the state of Secure Boot rather than to apply the
/// plan. Not asked if the plan already tells that the answer could not be followed.
pub fn ask(
    situation: &Situation,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
) -> io::Result<bool> {
    let (now, other) = match SecureBootTurn::new(situation.plan, situation.analysis) {
        Ok(SecureBootTurn::Off) => ("on", "off"),
        Ok(SecureBootTurn::On) => ("off", "on"),
        Err(_) => return Ok(false),
    };
    let styles = situation.styles;
    let question = format!("Keep Secure Boot {now}, or turn it {other}?");
    let prompt = styles.paint(Style::Question, "Your answer [K/c]:");
    write!(
        output,
        "\n{}\n  k, or Enter: keep it {now}, and go on with this plan\n  c: turn it {other} \
         yourself, in the firmware settings. This plan is not applied: Pixodrome first shows what \
         to prepare\n{prompt} ",
        styles.paint(Style::Question, &question)
    )?;
    output.flush()?;
    let answer = read_answer(input)?;
    Ok(["c", "change"].contains(&answer.as_str()))
}

/// Shows what comes before the change, and applies it if the user accepts it, then shows how to do
/// the change and proposes to open the settings of the firmware. The flow decides all of it.
pub fn prepare(
    situation: &Situation,
    display: &Display,
    session: Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Exit> {
    let inputs = SecureBootInputs {
        plan: situation.plan,
        choices: situation.choices,
        is_resumed: situation.is_resumed,
        catalogue: situation.catalogue,
        analysis: situation.analysis,
    };
    let change = match SecureBootChange::new(situation.machine, inputs) {
        Ok(change) => change,
        Err(refusal) => {
            write_refusal(situation, &refusal, false, output)?;
            return Ok(Exit::NothingApplied);
        }
    };
    if let Some(refused) = &change.refused_kernels {
        write_refused_kernels(situation, refused, output)?;
    }
    write_stopped_software(situation, &change.stopped_software, output)?;
    if let Some(default_kernel) = &change.default_kernel_ignored {
        let warning = format!("Warning: {}.", warning(default_kernel, situation.desktop));
        let warning = situation.styles.paint_label(Style::Warning, &warning);
        writeln!(output, "\n{warning}")?;
    }
    match change.next {
        SecureBootNext::Prevented(obstacle) => {
            let why = format!("{}. Nothing was changed.", self::obstacle(&obstacle));
            write_not_on(situation, output, &why)?;
            Ok(Exit::NothingApplied)
        }
        SecureBootNext::RestartFirst {
            advice,
            needs_presence,
        } => {
            let styles = situation.styles;
            let not_yet = styles.paint(Style::Warning, "Do not turn Secure Boot on yet");
            writeln!(
                output,
                "\n{not_yet}: a request of an earlier application still waits for a blue screen, \
                 called the MOK screen, and could be lost. Nothing was changed."
            )?;
            write_code_advice(output, styles, situation.plan, None, &advice)?;
            if needs_presence {
                remote::write_screen_waits(output, styles)?;
            }
            writeln!(
                output,
                "\n{}. Back in Fedora, run pixodrome-cli apply again and answer c again.",
                styles.paint(
                    Style::Action,
                    "Then restart normally, not into the firmware settings"
                )
            )?;
            Ok(Exit::NothingApplied)
        }
        SecureBootNext::Firmware(settings) => {
            show_steps(situation, change.turn, false, &settings, session, output)?;
            Ok(Exit::NothingApplied)
        }
        SecureBootNext::Prepare(preparation) => {
            apply_first(situation, &preparation, display, session, output, errors)
        }
    }
}

/// `is_prepared`: what comes first has just been applied.
fn write_refusal(
    situation: &Situation,
    refusal: &SecureBootRefusal,
    is_prepared: bool,
    output: &mut dyn Write,
) -> io::Result<()> {
    match refusal {
        SecureBootRefusal::DriverBuild(build) => {
            write_driver_build(output, situation.styles, build)?;
        }
        SecureBootRefusal::DriverNotBuilt { kernels } => {
            write_not_built(situation.styles, kernels, output)?;
        }
        // The question does not come then, and the plan says why.
        SecureBootRefusal::UnknownState
        | SecureBootRefusal::SetupMode
        | SecureBootRefusal::Unsupported
        | SecureBootRefusal::DriverModuleMissing
        | SecureBootRefusal::RestartExpected => {}
    }
    if is_prepared {
        return Ok(());
    }
    writeln!(output, "Nothing was changed.")
}

/// Applies what must come before Secure Boot is turned on, as any other plan.
fn apply_first(
    situation: &Situation,
    preparation: &SecureBootPreparation,
    display: &Display,
    session: Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Exit> {
    let plan = &preparation.plan;
    let situation = &Situation {
        plan,
        before_secure_boot: true,
        ..*situation
    };
    let styles = situation.styles;
    let first = "Before you turn Secure Boot on, this must change on this computer:";
    writeln!(output, "\n{}", styles.paint(Style::Heading, first))?;
    for (index, retained) in plan.retained.iter().enumerate() {
        write_retained(output, styles, index + 1, retained, display)?;
    }
    if preparation.restart_first {
        writeln!(output, "\nThen, in this order:")?;
        write_numbered(output, styles, &after_restart(preparation))?;
    }
    const AGAIN: &str = "Once it is solved, run pixodrome-cli apply again and answer c again.";
    // After an interruption, a part of it may be done, or all of it.
    const NOT_KNOWN: &str = "nothing confirms that what must come before was done.";
    let mut told = false;
    let applied = apply_after(
        &mut preparation.preliminaries(None),
        situation,
        false,
        session,
        output,
        errors,
        |situation, _, code, session, output| {
            told = true;
            match preparation.after() {
                SecureBootPrepared::Firmware(settings) => {
                    let turn = SecureBootTurn::On;
                    return show_steps(situation, turn, true, &settings, session, output);
                }
                SecureBootPrepared::NotDone => write_not_on(situation, output, NOT_KNOWN)?,
                SecureBootPrepared::Incomplete => {
                    let why = "what must come before is not done, as the report says";
                    write_not_on(situation, output, &format!("{why}. {AGAIN}"))?;
                }
                // The end then says which one, and proposes no restart.
                SecureBootPrepared::DriverNotBuilt { .. } => {
                    let why = "the next start may be on a kernel without the NVIDIA driver";
                    write_not_on(situation, output, &format!("{why}. {AGAIN}"))?;
                }
                SecureBootPrepared::RestartFirst => {
                    let not_yet = styles.paint(Style::Warning, "Do not turn Secure Boot on yet");
                    writeln!(output, "\n{not_yet}. What remains, in this order:")?;
                    write_numbered(output, styles, &after_restart(preparation))?;
                }
            }
            match preparation.end() {
                Some(end) => finish(situation, &end, code, session, output),
                None => Ok(()),
            }
        },
    )?;
    match applied {
        Applied::NotSent(exit) => Ok(exit),
        Applied::Sent(exit) => {
            if !told {
                write_not_on(situation, output, NOT_KNOWN)?;
            }
            Ok(exit)
        }
    }
}

/// What remains if a normal restart comes first.
fn after_restart(preparation: &SecureBootPreparation) -> Vec<String> {
    let key = "At this start, accept the key on the blue screen, called the MOK screen, with the \
               code that Pixodrome gives.";
    let mut steps = vec!["Restart normally, not into the firmware settings.".to_owned()];
    steps.extend(preparation.asks_for_key.then(|| key.to_owned()));
    steps.push(
        "Back in Fedora, run pixodrome-cli apply again and answer c again: it checks that all is \
         ready, then shows how to turn Secure Boot on."
            .to_owned(),
    );
    steps
}

/// `is_prepared`: what comes first has just been applied.
fn show_steps(
    situation: &Situation,
    turn: SecureBootTurn,
    is_prepared: bool,
    settings: &FirmwareSettings,
    session: Session,
    output: &mut dyn Write,
) -> io::Result<()> {
    let styles = situation.styles;
    let restart = match settings.restart() {
        Ok(restart) => restart,
        Err(refusal) => return write_refusal(situation, &refusal, is_prepared, output),
    };
    let change = ChangeSteps {
        turn,
        is_prepared,
        has_personal_key: settings.has_personal_key,
        is_remote: matches!(restart, FirmwareRestart::OnSite(_)),
    };
    write_change_steps(output, styles, situation.brand, &change)?;
    match restart {
        FirmwareRestart::Proposed(request) => {
            write_outcome(&request.choices, styles, output)?;
            propose_restart(situation, &request, session, output)
        }
        FirmwareRestart::OnSite(choices) => {
            write_outcome(&choices, styles, output)?;
            remote::write_firmware(output, styles)
        }
    }
}

/// As they are now: this plan, which could sign them, is not applied.
fn write_refused_kernels(
    situation: &Situation,
    refused: &RefusedKernels,
    output: &mut dyn Write,
) -> io::Result<()> {
    let kernels = refused.kernels.join(", ");
    let warning = match refused.cause {
        KernelRefusal::NotSigned => format!(
            "Warning: Secure Boot would not let this start: {kernels}. No key of this \
             computer signs it. It stays installed."
        ),
        KernelRefusal::LosesKey => format!(
            "Warning: Secure Boot would not let this start, once the key of this computer is \
             removed: {kernels}. It stays installed."
        ),
        KernelRefusal::RefusesDriver => format!(
            "Warning: with Secure Boot, this refuses the NVIDIA driver: {kernels}. It stays \
             installed."
        ),
        KernelRefusal::Undetermined => format!(
            "Warning: this cannot be used with Secure Boot and the NVIDIA driver: {kernels}. \
             It stays installed."
        ),
    };
    let warning = situation.styles.paint_label(Style::Warning, &warning);
    writeln!(output, "\n{warning}")
}

/// The plan before Secure Boot says nothing of what comes after.
fn write_stopped_software(
    situation: &Situation,
    stopped: &[StoppedSoftware],
    output: &mut dyn Write,
) -> io::Result<()> {
    for stopped in stopped {
        let id = &stopped.software.id;
        let warning = if stopped.is_certain {
            format!("would stop this: {id}. It refuses its module, an addition to the Linux kernel")
        } else {
            format!(
                "may stop this: {id}. Pixodrome could not tell whether it accepts the key that signed \
                 its module, an addition to the Linux kernel"
            )
        };
        let warning = format!("Warning: Secure Boot {warning}. The rest works as before.");
        let warning = situation.styles.paint_label(Style::Warning, &warning);
        writeln!(output, "\n{warning}")?;
    }
    Ok(())
}

pub fn write_not_on(situation: &Situation, output: &mut dyn Write, why: &str) -> io::Result<()> {
    let styles = situation.styles;
    let not_on = styles.paint(Style::Warning, "Do not turn Secure Boot on");
    writeln!(output, "\n{not_on}: {why}")
}

fn obstacle(obstacle: &Obstacle) -> String {
    match obstacle {
        Obstacle::NotReady { ids } if ids.is_empty() => {
            "Pixodrome does not know how to prepare this computer for it".into()
        }
        Obstacle::NotReady { ids } => format!(
            "this is not ready for it, and could prevent this computer from starting or showing \
             anything: {}. Run pixodrome-cli apply again, keep Secure Boot off and read what the \
             plan says about it",
            ids.join(", ")
        ),
        Obstacle::Undetermined { ids } => format!(
            "Pixodrome could not find out whether this is on this computer: {}",
            ids.join(", ")
        ),
        Obstacle::Unavailable { id } => format!(
            "Pixodrome cannot apply {id} on this computer, or you refused it, and it must come \
             before"
        ),
        Obstacle::Unfinished { ids } => format!(
            "an earlier application did not finish this, and the next start may depend on it: {}. \
             Run pixodrome-cli apply again, keep Secure Boot off and apply the plan",
            ids.join(", ")
        ),
    }
}
