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

/// The terminal sends Ctrl+C to the whole group of the interface.
#[test]
fn a_step_is_out_of_reach_of_the_ctrl_c_of_the_terminal() {
    let interface = std::fs::read_to_string("/proc/self/stat").unwrap();
    let group = |stat: &str| {
        let (_, fields) = stat.rsplit_once(") ").unwrap();
        fields.split(' ').nth(2).unwrap().to_owned()
    };
    let mut lines = Vec::new();
    let mut on_line = |line: &str| lines.push(line.to_owned());
    let code = UserSession.execute_step("cat /proc/$$/stat; exit 4", None, &mut on_line);
    assert_eq!(code.unwrap(), Some(4));
    assert_ne!(group(&lines[0]), group(&interface));
}

#[test]
fn a_step_finds_the_downloaded_file_in_its_environment() {
    let mut lines = Vec::new();
    let mut on_line = |line: &str| lines.push(line.to_owned());
    let path = "/home/alice/T\u{e9}l\u{e9}chargements/it's $(this) one";
    let code = UserSession.execute_step("echo \"$DOWNLOADED_FILE\"", Some(path), &mut on_line);
    assert_eq!((code.unwrap(), lines), (Some(0), vec![path.to_owned()]));
}
