//! How commands really run, with harmless ones and without root. What needs root,
//! such as a check with the rights of the user, is tried in
//! `tests/containers/apply.sh`.

use std::fs;

use pixodrome_application::{Commands, Executor, RootSystem, Secret, User};

fn execute(script: &str) -> (Option<i32>, Vec<String>) {
    execute_with(script, None, &mut || ())
}

/// Calls this at each line, while the script runs.
fn execute_with(
    script: &str,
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
        mok_code,
    };
    let mut lines = Vec::new();
    let code = RootSystem
        .execute(&commands, &mut |line| {
            lines.push(line.to_owned());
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
    let result = execute_with(script, Some(&code), &mut || {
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
