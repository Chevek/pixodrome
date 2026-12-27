//! How commands really run, with harmless ones and without root. What needs root,
//! such as a check with the rights of the user, is tried in
//! `tests/containers/apply.sh`.

use std::fs;
use std::os::unix::fs::symlink;
use std::path::PathBuf;
use std::process::Command;
use std::thread;
use std::time::Duration;

use pixodrome_application::background::BUILDING;
use pixodrome_application::transaction::Removals;
use pixodrome_application::{Commands, Executor, Output, RootSystem, Secret, User, check};

use pixodrome_engine::{Machine, System};

/// What the control writes of a transaction that would remove "old", which is
/// not declared.
const RECORD: &str = r#"{"transaction":{"removed":[],"installed":[],"updated":[],"unexpected":["old"]},"changes":[],"refusal":"no"}"#;

fn root_system() -> RootSystem {
    RootSystem::new(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("control"))
}

fn execute(script: &str) -> (Option<i32>, Vec<String>) {
    execute_with(&root_system(), script, &[], None, &mut || ())
}

/// The exit code, and each line. A transaction is a line too: the packages that
/// block it, and "late" if other commands left it in the background. Calls
/// `on_line` at each of them, while the script runs.
fn execute_with(
    system: &RootSystem,
    script: &str,
    removes: &[String],
    mok_code: Option<&Secret>,
    on_line: &mut dyn FnMut(),
) -> (Option<i32>, Vec<String>) {
    let user = User {
        name: "alice".into(),
        uid: 1000,
        gid: 1000,
        home: "/home/alice".into(),
    };
    let commands = Commands {
        script,
        user: &user,
        removes: Removals::Declared(removes),
        mok_code,
    };
    let mut lines = Vec::new();
    let code = system
        .execute(&commands, &mut |output| {
            lines.push(match output {
                Output::Line(line) => line.to_owned(),
                Output::Transaction(record) => format!("{:?}", record.transaction.unexpected),
                Output::LateTransaction(record) => {
                    format!("late {:?}", record.transaction.unexpected)
                }
            });
            on_line();
        })
        .unwrap();
    (code, lines)
}

#[test]
fn stops_at_the_first_error_and_keeps_the_lines_in_order() {
    assert_eq!(
        execute("echo \"for $TARGET_USER\"\necho problem >&2\necho after\n(exit 4)\necho never"),
        (
            Some(4),
            vec!["for alice".into(), "problem".into(), "after".into()]
        )
    );
}

#[test]
fn takes_nothing_from_the_environment_nor_from_the_input() {
    // cargo sets this variable for the tests.
    assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some());
    let script = "echo \"[$CARGO_MANIFEST_DIR]\"; pwd; read -r line || echo no input";
    let expected = ["[]", "/", "no input"].map(String::from);
    assert_eq!(execute(script), (Some(0), expected.into()));
}

#[test]
fn does_not_wait_for_a_program_left_in_the_background() {
    let start = std::time::Instant::now();
    let (code, lines) = execute("sleep 20 & echo done");
    assert_eq!((code, lines), (Some(0), vec!["done".into()]));
    assert!(start.elapsed().as_secs() < 10);
}

#[test]
fn a_signal_is_not_a_success() {
    assert_eq!(execute("kill -9 $$"), (None, vec![]));
}

#[test]
fn gives_the_control_what_may_be_removed_and_reads_what_it_writes() {
    let script = format!(
        "stat -c %a \"${0}\"; cat \"${0}/removes\"\n\
         echo '{RECORD}' >> \"${0}/transactions.jsonl\"; echo after",
        check::VARIABLE
    );
    let removes = ["old-tool".to_owned(), "lib-*".to_owned()];
    let record = "[\"old\"]";
    // A slow listener, as on a busy computer, still has lines to read when the record
    // is there: it may then come before them.
    for pause in [0, 50].map(Duration::from_millis) {
        let (code, lines) = execute_with(&root_system(), &script, &removes, None, &mut || {
            thread::sleep(pause);
        });
        assert_eq!(code, Some(0));
        let printed: Vec<_> = lines.iter().filter(|line| *line != record).collect();
        assert_eq!(printed, ["700", "old-tool", "lib-*", "after"]);
        // It is shown before what DNF prints next.
        let position = |line: &str| lines.iter().position(|found| found == line).unwrap();
        assert!(position(record) < position("after"), "{lines:?}");
    }
}

#[test]
fn only_the_commands_of_the_preliminary_update_let_the_user_confirm_the_removals() {
    let user = User {
        name: "alice".into(),
        uid: 1000,
        gid: 1000,
        home: "/home/alice".into(),
    };
    let marked = |removes| {
        let script = format!("test -e \"${}/removals-to-confirm\"", check::VARIABLE);
        let commands = Commands {
            script: &script,
            user: &user,
            removes,
            mok_code: None,
        };
        root_system().execute(&commands, &mut |_| {}).unwrap()
    };
    assert_eq!(marked(Removals::ToConfirm), Some(0));
    assert_eq!(marked(Removals::Declared(&[])), Some(1));
}

#[test]
fn tells_the_transactions_of_a_program_left_by_earlier_commands() {
    let system = root_system();
    let script = format!(
        "(sleep 2; echo '{RECORD}' >> \"${}/transactions.jsonl\") &",
        check::VARIABLE
    );
    assert_eq!(
        execute_with(&system, &script, &[], None, &mut || ()),
        (Some(0), vec![])
    );
    let (_, lines) = execute_with(&system, "sleep 2", &[], None, &mut || ());
    assert_eq!(lines, ["late [\"old\"]"]);
}

#[test]
fn runs_nothing_without_a_place_for_the_control() {
    let user = User {
        name: "alice".into(),
        uid: 1000,
        gid: 1000,
        home: "/home/alice".into(),
    };
    let marker = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("must-not-exist");
    let commands = Commands {
        script: &format!("touch {}", marker.display()),
        user: &user,
        removes: Removals::Declared(&[]),
        mok_code: None,
    };
    let result = RootSystem::new("/proc/nowhere").execute(&commands, &mut |_| {});
    assert!(result.is_err());
    assert!(!marker.exists());
}

#[test]
fn the_mok_code_is_on_the_input_and_in_no_process() {
    /// Whether the arguments or the environment of a process have this text.
    fn is_in_a_process(text: &str) -> bool {
        let processes = fs::read_dir("/proc").unwrap().flatten();
        let mut files = processes.flat_map(|p| ["cmdline", "environ"].map(|f| p.path().join(f)));
        files.any(|file| {
            let content = fs::read(file).unwrap_or_default();
            String::from_utf8_lossy(&content).contains(text)
        })
    }
    // Drawn, as another program of this machine may show the text of this file.
    let digits = format!("{:x}", std::process::id().wrapping_mul(0x9e37_79b1));
    let code = Secret::from(format!("code{digits}").as_str());
    // Its last program runs until the line is read, and has the code.
    let script = r#"
        read -r code
        printf '%s\n' "$code" | bash -c 'read -r given; echo "${#given}"; sleep 1' pixodrome-witness
        read -r rest || echo nothing else"#;
    let mut found = Vec::new();
    let result = execute_with(&root_system(), script, &[], Some(&code), &mut || {
        found.push((
            is_in_a_process("pixodrome-witness"),
            is_in_a_process(code.reveal()),
        ));
    });
    assert_eq!(
        result,
        (
            Some(0),
            [code.reveal().len().to_string(), "nothing else".into()].into()
        )
    );
    assert_eq!(found[0], (true, false));
}

/// Otherwise any user could hold back the end of the application.
#[test]
fn only_root_builds_drivers() {
    let directory = PathBuf::from(env!("CARGO_TARGET_TMPDIR"));
    let program = directory.join("akmods");
    let _ = fs::remove_file(&program);
    symlink("/usr/bin/sleep", &program).unwrap();
    let mut other = Command::new(&program).arg("20").spawn().unwrap();
    let building = System.run(BUILDING, Duration::from_secs(10)).unwrap();
    other.kill().unwrap();
    other.wait().unwrap();
    assert_eq!(building.code, Some(1), "{}", building.stdout);
}
