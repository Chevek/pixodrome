//! `pixodrome-cli apply` and the state of Secure Boot, which only the user changes, in
//! the settings of the firmware: the question before the plan, what has to come first,
//! then the steps to follow there.

use std::io::{self, BufRead, Write};

use pixodrome_application::flow::{RestartReason, is_remote_session, may_start_without_driver};
use pixodrome_application::{GivenFiles, Report, background};
use pixodrome_engine::{
    Analysis, Answer, Catalogue, Choices, Detection, KernelRefusal, Obstacle, Precautions,
    SecureBootState, Warning, lost_with_secure_boot, precautions, refused_kernels,
};

use crate::apply::{
    Situation, counted, finish, is_yes, propose_restart, read_answer, run_application,
    write_driver_build, write_numbered,
};
use crate::background_build::write_not_built;
use crate::commands::Display;
use crate::firmware::{ChangeSteps, Turn, write_change_steps};
use crate::remote;
use crate::restart;
use crate::scheduled::is_unchanged;
use crate::style::Style;
use crate::text::{warning, write_retained};
use crate::update::{Before, come_first};
use crate::{Exit, Session};

/// What the plan was computed from.
pub struct Inputs<'a> {
    pub catalogue: &'a Catalogue,
    pub analysis: &'a Analysis,
    pub choices: &'a Choices,
}

/// Whether the user wants to change the state of Secure Boot rather than to apply the
/// plan. Not asked if the answer could not be followed: the state is not known, the firmware is in
/// Setup Mode or has no Secure Boot, or a restart is expected. Except to resume what failed before
/// Secure Boot is turned on: only this answer tries it again.
pub fn ask(
    situation: &Situation,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
) -> io::Result<Option<Turn>> {
    let plan = situation.plan;
    let state = plan.secure_boot.as_ref().map(|part| part.state);
    let (now, other, turn) = match state {
        Some(SecureBootState::On) => ("on", "off", Turn::Off),
        Some(SecureBootState::Off) => ("off", "on", Turn::On),
        Some(
            SecureBootState::SetupMode
            | SecureBootState::Undetermined
            | SecureBootState::Unsupported,
        )
        | None => return Ok(None),
    };
    let mut warnings = plan.warnings.iter();
    if warnings.any(|warning| match warning {
        Warning::RestartExpected(expected) => {
            expected.is_wanted() && (turn == Turn::Off || expected.unfinished.is_empty())
        }
        _ => false,
    }) {
        return Ok(None);
    }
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
    Ok(["c", "change"].contains(&answer.as_str()).then_some(turn))
}

/// Prepares the change, then shows how to do it and proposes to open the settings of
/// the firmware, unless this computer could then no longer start or show anything.
pub fn prepare(
    situation: &Situation,
    inputs: &Inputs,
    turn: Turn,
    display: &Display,
    mut session: Session,
    output: &mut dyn Write,
    errors: &mut dyn Write,
) -> io::Result<Exit> {
    if let Some(build) = background::now(situation.machine) {
        write_driver_build(output, situation.styles, &build)?;
        writeln!(output, "Nothing was changed.")?;
        return Ok(Exit::NothingApplied);
    }
    let not_built = may_start_without_driver(situation.machine, situation.plan, &Report::default());
    if !not_built.is_empty() {
        write_not_built(situation.styles, &not_built, output)?;
        writeln!(output, "Nothing was changed.")?;
        return Ok(Exit::NothingApplied);
    }
    if turn == Turn::Off {
        show_steps(situation, inputs, Turn::Off, None, session, output)?;
        return Ok(Exit::NothingApplied);
    }
    write_refused_kernels(situation, inputs, output)?;
    write_stopped_software(situation, inputs, output)?;
    let before = precautions(
        inputs.catalogue,
        inputs.analysis,
        inputs.choices,
        situation.plan,
    );
    let before = match before {
        Ok(before) => before,
        Err(obstacle) => {
            let why = format!("{}. Nothing was changed.", self::obstacle(&obstacle));
            write_not_on(situation, output, &why)?;
            return Ok(Exit::NothingApplied);
        }
    };
    let mut warnings = before.plan.warnings.iter();
    if let Some(default_kernel) =
        warnings.find(|w| matches!(w, Warning::DefaultKernelIgnored { .. }))
    {
        let warning = format!(
            "Warning: {}.",
            self::warning(default_kernel, situation.desktop)
        );
        let warning = situation.styles.paint_label(Style::Warning, &warning);
        writeln!(output, "\n{warning}")?;
    }
    if before.plan.ids_to_run().is_empty() {
        show_steps(situation, inputs, Turn::On, None, session, output)?;
        return Ok(Exit::NothingApplied);
    }

    // What only comes once Secure Boot is on.
    let mut later = situation.ids_to_run();
    later.retain(|id| !before.plan.ids_to_run().contains(&id.as_str()));
    let situation = &Situation {
        plan: &before.plan,
        before_secure_boot: true,
        later: &later,
        ..*situation
    };
    let styles = situation.styles;
    let after_restart = after_restart(&before);
    let first = "Before you turn Secure Boot on, this must change on this computer:";
    writeln!(output, "\n{}", styles.paint(Style::Heading, first))?;
    for (index, retained) in before.plan.retained.iter().enumerate() {
        write_retained(output, styles, index + 1, retained, display)?;
    }
    if before.restart_first {
        writeln!(output, "\nThen, in this order:")?;
        write_numbered(output, styles, &after_restart)?;
    }
    let flatpaks = match come_first(situation, false, &mut session, output, errors)? {
        Before::GoesOn { flatpaks, .. } => flatpaks,
        Before::Ends(exit) => return Ok(exit),
    };
    let unchanged = flatpaks.nothing_was("changed");
    remote::warn_of_mok_screen(situation, output)?;
    let count = counted(before.plan.ids_to_run().len());
    let question = format!("Apply {count} to this computer first? [y/N]");
    write!(output, "\n{} ", styles.paint(Style::Question, &question))?;
    output.flush()?;
    if !is_yes(&read_answer(session.input)?) {
        let why = format!("you did not accept what must come before. {unchanged}");
        write_not_on(situation, output, &why)?;
        return Ok(Exit::NothingApplied);
    }
    if !is_unchanged(situation, None, &unchanged, output)? {
        return Ok(Exit::NothingApplied);
    }

    let mut told = false;
    let exit = run_application(
        situation,
        // It only has what Secure Boot needs: a driver, a kernel and their key.
        GivenFiles::default(),
        &unchanged,
        session,
        output,
        errors,
        |report, code, session, output| {
            told = true;
            if !report.is_complete() {
                let why = "what must come before is not done, as the report says. Once it is \
                           solved, run pixodrome-cli apply again and answer c again.";
                write_not_on(situation, output, why)?;
                return finish(situation, Some(report), code, session, output);
            }
            // The end then says which one, and proposes no restart.
            if !may_start_without_driver(situation.machine, situation.plan, report).is_empty() {
                let why = "the next start may be on a kernel without the NVIDIA driver. Once it is \
                           solved, run pixodrome-cli apply again and answer c again.";
                write_not_on(situation, output, why)?;
                return finish(situation, Some(report), code, session, output);
            }
            if before.restart_first {
                let not_yet = "Do not turn Secure Boot on yet";
                let not_yet = styles.paint(Style::Warning, not_yet);
                writeln!(output, "\n{not_yet}. What remains, in this order:")?;
                write_numbered(output, styles, &after_restart)?;
                return finish(situation, Some(report), code, session, output);
            }
            show_steps(
                situation,
                inputs,
                Turn::On,
                Some(later.clone()),
                session,
                output,
            )
        },
    )?;
    if !told {
        write_not_on(situation, output, "what must come before was not done.")?;
    }
    Ok(exit)
}

/// What remains if a normal restart comes first. A driver often comes with a key, which
/// only the MOK screen accepts.
fn after_restart(before: &Precautions) -> Vec<String> {
    let mut retained = before.plan.retained.iter();
    let mut warnings = before.plan.warnings.iter();
    let asks_for_a_key = retained.any(|r| r.modification.mok_request.is_some())
        || warnings.any(
            |w| matches!(w, Warning::RestartExpected(expected) if expected.mok_screen.is_some()),
        );
    let key = "At this start, accept the key on the blue screen, called the MOK screen, with the \
               code that Pixodrome gives.";
    let mut steps = vec!["Restart normally, not into the firmware settings.".to_owned()];
    steps.extend(asks_for_a_key.then(|| key.to_owned()));
    steps.push(
        "Back in Fedora, run pixodrome-cli apply again and answer c again: it checks that all is \
         ready, then shows how to turn Secure Boot on."
            .to_owned(),
    );
    steps
}

/// `prepared` is what remains of the plan, once what comes first is applied. `None` if
/// nothing was applied.
fn show_steps(
    situation: &Situation,
    inputs: &Inputs,
    turn: Turn,
    prepared: Option<Vec<String>>,
    session: Session,
    output: &mut dyn Write,
) -> io::Result<()> {
    let styles = situation.styles;
    let has_key = inputs.analysis.detection(Detection::PersonalKey) == Answer::Yes;
    let change = ChangeSteps {
        turn,
        is_prepared: prepared.is_some(),
        has_personal_key: has_key,
        is_remote: is_remote_session(situation.machine),
    };
    write_change_steps(output, styles, situation.brand, &change)?;
    let remaining = prepared.unwrap_or_else(|| situation.ids_to_run());
    let reason = RestartReason::SecureBoot;
    let request = restart::prepare(situation, reason, remaining, output)?;
    if request.is_out_of_reach() {
        return remote::write_firmware(output, styles);
    }
    propose_restart(situation, &request, session, output)
}

/// As they are now: this plan, which could sign them, is not applied.
fn write_refused_kernels(
    situation: &Situation,
    inputs: &Inputs,
    output: &mut dyn Write,
) -> io::Result<()> {
    let Some(refused) = refused_kernels(inputs.catalogue, inputs.analysis) else {
        return Ok(());
    };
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
    inputs: &Inputs,
    output: &mut dyn Write,
) -> io::Result<()> {
    for stopped in lost_with_secure_boot(inputs.catalogue, inputs.analysis) {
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

fn write_not_on(situation: &Situation, output: &mut dyn Write, why: &str) -> io::Result<()> {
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
