//! `pixodrome-cli apply` with the real root helper, on a simulated computer.

#[path = "../../../application/tests/fake_computer/mod.rs"]
pub mod fake_computer;

use fake_computer::FakeComputer;
use pixodrome_cli::{Exit, Session, Terminal, run};

/// The exit code, the standard output and the error output, with these answers to the
/// questions, in a terminal if there is one.
pub fn run_apply(
    terminal: Option<Terminal>,
    computer: &FakeComputer,
    options: &[&str],
    answers: &str,
) -> (Exit, String, String) {
    let arguments = [&["apply"], options].concat();
    run_command(terminal, computer, &arguments, answers)
}

/// The same for any command.
pub fn run_command(
    terminal: Option<Terminal>,
    computer: &FakeComputer,
    arguments: &[&str],
    answers: &str,
) -> (Exit, String, String) {
    let arguments: Vec<_> = arguments.iter().map(|a| a.to_string()).collect();
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let session = Session {
        errors_in_terminal: terminal.is_some(),
        terminal,
        input: &mut answers.as_bytes(),
        helper: computer,
        executor: computer,
        restarter: computer,
    };
    let exit = run(
        &arguments,
        &computer.machine,
        session,
        &mut output,
        &mut errors,
    );
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (exit.unwrap(), text(output), text(errors))
}
