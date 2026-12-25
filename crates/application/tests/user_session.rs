//! The commands of the session, with real processes that change nothing.

use pixodrome_application::{SessionExecutor, UserSession};

fn execute(script: &str) -> (Option<i32>, Vec<String>) {
    let mut lines = Vec::new();
    let code = UserSession
        .execute_in_session(script, &mut |line| lines.push(line.to_owned()))
        .unwrap();
    (code, lines)
}

#[test]
fn stops_at_the_first_error_and_keeps_the_lines_in_order() {
    let (code, lines) = execute("echo one; echo two >&2; (exit 3); echo three");
    assert_eq!((code, lines), (Some(3), vec!["one".into(), "two".into()]));
}

#[test]
fn keeps_the_environment_of_the_session_but_not_its_input() {
    let expected = format!("{} {}", env!("CARGO_PKG_NAME"), "/usr/bin:/usr/sbin");
    let (code, lines) = execute("cat; echo \"$CARGO_PKG_NAME $PATH\"");
    assert_eq!((code, lines), (Some(0), vec![expected]));
}
