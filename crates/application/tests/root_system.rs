//! How commands really run, with harmless ones and without root. What needs root,
//! such as a check with the rights of the user, is tried in
//! `tests/containers/apply.sh`.

use std::path::PathBuf;

use pixodrome_application::{Commands, Executor, Output, RootSystem, User, check};

/// What the control writes of a transaction that would remove "old", which is
/// not declared.
const RECORD: &str = r#"{"transaction":{"removed":[],"installed":[],"updated":[],"unexpected":["old"]},"changes":[],"refusal":"no"}"#;

fn root_system() -> RootSystem {
    RootSystem::new(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("control"))
}

fn execute(script: &str) -> (Option<i32>, Vec<String>) {
    execute_with(&root_system(), script, &[])
}

/// The exit code, and each line. A transaction is a line too: the packages that
/// block it, and "late" if other commands left it in the background.
fn execute_with(
    system: &RootSystem,
    script: &str,
    removes: &[String],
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
        removes,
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
    let (code, lines) = execute_with(&root_system(), &script, &removes);
    assert_eq!(code, Some(0));
    let position = |line: &str| lines.iter().position(|found| found == line).unwrap();
    assert_eq!(lines[..3], ["700", "old-tool", "lib-*"]);
    // It is shown before what DNF prints next.
    assert!(position("[\"old\"]") < position("after"));
}

#[test]
fn tells_the_transactions_of_a_program_left_by_earlier_commands() {
    let system = root_system();
    let script = format!(
        "(sleep 2; echo '{RECORD}' >> \"${}/transactions.jsonl\") &",
        check::VARIABLE
    );
    assert_eq!(execute_with(&system, &script, &[]), (Some(0), vec![]));
    let (_, lines) = execute_with(&system, "sleep 2", &[]);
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
        removes: &[],
    };
    let result = RootSystem::new("/proc/nowhere").execute(&commands, &mut |_| {});
    assert!(result.is_err());
    assert!(!marker.exists());
}
