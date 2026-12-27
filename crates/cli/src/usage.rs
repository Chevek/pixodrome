//! `pixodrome-cli apply` in Setup Mode: what the user wants to do with this computer,
//! asked before the plan, which depends on it. See docs/adr/0008.

use std::io::{self, BufRead, Write};

use pixodrome_engine::{Plan, Usage, Warning};

use crate::apply::read_answer;
use crate::style::{Style, Styles};
use crate::text::usage_effect;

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
        let [key, _] = answers(usage);
        writeln!(output, "  {key}: {}", usage_effect(usage))?;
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
    let chosen = usages.find(|usage| answers(usage).contains(&answer.as_str()));
    Ok(chosen.map(|usage| usage.add().to_vec()))
}

/// The key to type, or the word.
fn answers(usage: &Usage) -> [&'static str; 2] {
    match usage {
        Usage::ProtectedGames { .. } => ["p", "play"],
        Usage::Cachyos { .. } => ["c", "cachyos"],
    }
}
