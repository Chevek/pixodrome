//! `pixodrome-cli apply` in Setup Mode: what the user wants to do with this computer,
//! asked before the plan, which depends on it. See docs/adr/0008.

use std::io::{self, BufRead, Write};

use pixodrome_engine::{Plan, Usage, Warning};

use crate::apply::read_answer;
use crate::style::{Style, Styles};

/// What the answer adds to the choices, if this is still to ask: the plan has then to be
/// computed again. Without an answer, the plan stays as it is. Not asked if a restart is
/// expected: the state of the firmware may change with it.
pub fn ask(
    plan: &Plan,
    styles: Styles,
    input: &mut dyn BufRead,
    output: &mut dyn Write,
) -> io::Result<Option<Vec<String>>> {
    let mut warnings = plan.warnings.iter();
    if warnings.any(|warning| matches!(warning, Warning::RestartExpected(_))) {
        return Ok(None);
    }
    let mut warnings = plan.warnings.iter();
    let Some(usages) = warnings.find_map(|warning| match warning {
        Warning::UsageToChoose { usages } => Some(usages),
        _ => None,
    }) else {
        return Ok(None);
    };
    let question = "The firmware is in Setup Mode. What do you want to do with this computer?";
    writeln!(output, "{}", styles.paint(Style::Question, question))?;
    let mut keys = String::new();
    for usage in usages {
        let ([key, _], effect) = answers_and_effect(usage);
        writeln!(output, "  {key}: {effect}")?;
        keys.push_str(&format!("{key}/"));
    }
    let prompt = styles.paint(Style::Question, &format!("Your answer [{keys}N]:"));
    write!(
        output,
        "  n, or Enter: choose nothing for now. This plan creates no key, and brings neither the \
         CachyOS kernel nor another NVIDIA driver\n{prompt} "
    )?;
    output.flush()?;
    let answer = read_answer(input)?;
    writeln!(output)?;
    let mut usages = usages.iter();
    let chosen = usages.find(|usage| answers_and_effect(usage).0.contains(&answer.as_str()));
    Ok(chosen.map(|usage| match usage {
        Usage::ProtectedGames { add, .. } | Usage::Cachyos { add, .. } => add.clone(),
    }))
}

/// The key to type, or the word, and where it leads.
fn answers_and_effect(usage: &Usage) -> ([&'static str; 2], &'static str) {
    match usage {
        Usage::ProtectedGames { entry: false, .. } => (
            ["p", "play"],
            "play protected games, those that need Easy Anti-Cheat v2, like Fortnite. It takes two \
             passes, because they refuse the unknown MOK key of this computer. No key of your own \
             is created. This plan has the NVIDIA driver \"Protected Games\", and asks to remove \
             the key of akmods. If the unknown key is another one, this driver is not downloaded, \
             and the present one stays. After this plan, you restart, confirm the requests on the \
             MOK screen, then run Pixodrome again: it can then add the startup entry for these \
             games, if no unknown key is left. Only after that, you restore the factory keys in \
             the firmware settings, then turn Secure Boot on",
        ),
        Usage::ProtectedGames { entry: true, .. } => (
            ["p", "play"],
            "play protected games, those that need Easy Anti-Cheat v2, like Fortnite. No key of \
             your own is created: after this plan, you restore the factory keys in the firmware \
             settings, then turn Secure Boot on",
        ),
        Usage::Cachyos { kernel: true, .. } => (
            ["c", "cachyos"],
            "use CachyOS. This plan creates a key of your own, and installs the CachyOS kernel, \
             signed with it",
        ),
        Usage::Cachyos { kernel: false, .. } => (
            ["c", "cachyos"],
            "use CachyOS. With your NVIDIA card, this only brings the driver \"Performance\", \
             signed with a key of your own, without the CachyOS kernel: with this card, it is not \
             possible once Secure Boot is on",
        ),
    }
}
