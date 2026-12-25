//! How commands really run, with harmless ones and without root. What needs root,
//! such as a check with the rights of the user, is tried in
//! `tests/containers/apply.sh`.

use pixodrome_application::{Commands, Executor, RootSystem, User};

fn execute(script: &str) -> (Option<i32>, Vec<String>) {
    let user = User {
        name: "alice".into(),
        uid: 1000,
        gid: 1000,
        home: "/home/alice".into(),
    };
    let commands = Commands {
        script,
        user: &user,
    };
    let mut lines = Vec::new();
    let code = RootSystem
        .execute(&commands, &mut |line| lines.push(line.to_owned()))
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
