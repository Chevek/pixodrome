//! `pixodrome-cli apply` with the real root helper, on a simulated computer.

#[path = "../../../application/tests/fake_computer/mod.rs"]
pub mod fake_computer;

use std::io::{self, BufRead, Read};

use fake_computer::FakeComputer;
use pixodrome_cli::{Exit, Session, Terminal, run};

/// The exit code, the standard output and the error output, with these answers to the
/// questions, in a terminal if there is one. Some tests only read the plan.
#[allow(dead_code)]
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
        input: &mut Answers {
            computer,
            left: answers.as_bytes(),
        },
        forget_typed: &|| (),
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

/// Time passes before each answer.
struct Answers<'a> {
    computer: &'a FakeComputer,
    left: &'a [u8],
}

impl BufRead for Answers<'_> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        self.computer.wait_for_an_answer();
        let end = self.left.iter().position(|byte| *byte == b'\n');
        Ok(&self.left[..end.map_or(self.left.len(), |end| end + 1)])
    }

    fn consume(&mut self, read: usize) {
        self.left = &self.left[read..];
    }
}

impl Read for Answers<'_> {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.left.read(bytes)
    }
}
