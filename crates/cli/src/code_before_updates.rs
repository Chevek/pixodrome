//! The sentences about the code of the MOK screen before the updates, whose restart brings that
//! screen. The flow decides what comes next.

use std::io::{self, Write};

use pixodrome_application::flow::{Answers, CodeAdvice, CodeBeforeUpdates, UpdatesNext};
use pixodrome_application::update::scheduled::{Scheduled, scheduled};

use crate::Session;
use crate::apply::{Situation, confirm_code, write_code_advice, write_code_not_noted};
use crate::remote;
use crate::style::Style;

/// `None` if nothing waits for that screen. The rest of this file and `remote.rs` take it.
pub fn code_before_updates(situation: &Situation) -> Option<CodeBeforeUpdates> {
    CodeBeforeUpdates::new(
        situation.machine,
        situation.plan,
        situation.before_secure_boot,
    )
}

/// Shows the steps of that screen and asks for the code, if a request waits for it. Says why if
/// the updates do not come next.
pub fn check(
    situation: &Situation,
    code: Option<&CodeBeforeUpdates>,
    session: &mut Session,
    output: &mut dyn Write,
) -> io::Result<UpdatesNext> {
    let (machine, plan) = (situation.machine, situation.plan);
    let Some(code) = code else {
        return Ok(UpdatesNext::Updates);
    };
    let styles = situation.styles;
    let code_is_noted = match &code.advice {
        CodeAdvice::AskAgain { .. } => {
            writeln!(
                output,
                "\n{}: system updates are waiting, but the restart that installs them may show a \
                 blue screen, and nothing says which code it would ask for.",
                styles.paint(Style::Warning, "Warning")
            )?;
            false
        }
        advice => {
            writeln!(
                output,
                "\nSystem updates are waiting, and this computer restarts to install them."
            )?;
            write_code_advice(output, styles, plan, None, advice)?;
            matches!(advice, CodeAdvice::Find { .. })
                && confirm_code(None, session.input, output, styles)?
        }
    };
    let is_in_front = code.asks_presence(code_is_noted)
        && remote::confirm_presence(session.input, output, styles)?;
    let next = code.next(Answers {
        code_is_noted,
        is_in_front,
        ..Answers::default()
    });
    match next {
        UpdatesNext::Updates => {}
        UpdatesNext::OnceInFront => remote::write_nobody_in_front(output)?,
        UpdatesNext::ApplyFirst => writeln!(
            output,
            "\n{}, without the updates: they cancel what waits for the blue screen, and give a new \
             code. Run this command again after the restart to install the updates.",
            styles.paint(Style::Action, "This time, your changes come first")
        )?,
        UpdatesNext::CancelScheduled => {
            let how = match scheduled(machine) {
                Some(Scheduled::Updates | Scheduled::FedoraUpgrade) => {
                    "To cancel it: sudo dnf offline clean"
                }
                _ => "To cancel it, use the tool that scheduled it.",
            };
            writeln!(
                output,
                "\nNot restarted. {}: cancel the scheduled update, then run this command again \
                 with the options that you used then. {how}\nIf you restart before that, choose \
                 \"Continue boot\" on the blue screen: the requests are then lost.",
                styles.paint(Style::Action, "To get a new code")
            )?;
        }
        UpdatesNext::FollowAdvice if matches!(code.advice, CodeAdvice::AskAgain { .. }) => {
            write_code_advice(output, styles, plan, None, &code.advice)?;
        }
        UpdatesNext::FollowAdvice => write_code_not_noted(output, styles, None)?,
    }
    Ok(next)
}
