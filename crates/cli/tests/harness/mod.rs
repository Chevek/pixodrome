//! `pixodrome-cli apply` with the real root helper, on a simulated computer. With the variable
//! PIXODROME_RECORD, a directory, each test also writes there what it shows and does:
//! tools/compare-output.sh compares two versions with that.

#[path = "../../../application/tests/fake_computer/mod.rs"]
pub mod fake_computer;

use std::fs::File;
use std::io::{self, BufRead, Read, Write};
use std::path::Path;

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
    let (exit, output, errors) = (exit.unwrap(), text(output), text(errors));
    if let Some(directory) = std::env::var_os("PIXODROME_RECORD") {
        let heading = format!("=== {arguments:?}, answers {answers:?}");
        let ran = format!(
            "--- {exit:?}, restarts {:?}\n--- by root {:#?}\n--- in the session {:#?}\n--- choices kept {:?}",
            computer.asked_to_restart(),
            computer.executed(),
            computer.executed_in_session(),
            std::fs::read_to_string(computer.saved_choices()).ok(),
        );
        let text = format!("{heading}\n{output}--- errors\n{errors}{ran}\n");
        record(directory.as_ref(), &text);
    }
    (exit, output, errors)
}

/// At the end of the file of this test, which may run several commands.
fn record(directory: &Path, text: &str) {
    let program = std::env::current_exe().unwrap();
    let program = program.file_name().unwrap().to_str().unwrap();
    // Without the number that cargo adds, which changes with the code.
    let program = program.rsplit_once('-').map_or(program, |(name, _)| name);
    let thread = std::thread::current();
    let test = thread.name().unwrap().replace("::", "-");
    let path = directory.join(format!("{program}-{test}.txt"));
    let file = File::options().create(true).append(true).open(path);
    file.unwrap().write_all(text.as_bytes()).unwrap();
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
