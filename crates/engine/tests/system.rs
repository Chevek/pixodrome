//! The real system, with harmless scripts: the time limit holds whatever a script
//! does, as the root helper waits for it.

use std::io::ErrorKind;
use std::time::{Duration, Instant};

use pixodrome_engine::{Machine, System};

const LIMIT: Duration = Duration::from_secs(1);

#[test]
fn gives_the_code_and_both_outputs() {
    let output = System.run("echo out; echo err >&2; exit 3", LIMIT).unwrap();
    assert_eq!(output.code, Some(3));
    assert_eq!(
        (output.stdout, output.stderr),
        ("out\n".into(), "err\n".into())
    );
}

#[test]
fn a_program_that_keeps_the_output_open_holds_nobody() {
    let start = Instant::now();
    let output = System.run("setsid sleep 20 & echo done", LIMIT).unwrap();
    assert_eq!((output.code, output.stdout), (Some(0), "done\n".into()));
    assert!(start.elapsed().as_secs() < 10);
}

#[test]
fn nor_does_a_script_that_stops_its_own_time_limit() {
    let start = Instant::now();
    // The parent of the script is `timeout`, with the same rights.
    for script in [
        "sleep 20",
        "kill -STOP $PPID; sleep 20",
        "kill -STOP $PPID; exec > /dev/null 2>&1; sleep 20",
    ] {
        let error = System.run(script, LIMIT).unwrap_err();
        assert_eq!(error.kind(), ErrorKind::TimedOut, "{script}");
    }
    assert!(start.elapsed().as_secs() < 15);
}
