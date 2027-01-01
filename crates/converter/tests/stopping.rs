//! Stopping `pixodrome-converter`, and an `ffmpeg` that does nothing any more.
//!
//! These tests wait for a fact, such as a file that the false `ffmpeg` writes, never for a
//! time: they give the same result on a slow computer.

mod harness;

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};
use std::{fs, thread};

use harness::{Bench, Run, Video};

const ARGUMENTS: [&str; 5] = ["before-editing", "--yes", "a.mp4", "b.mp4", "c.mp4"];

/// The conversion of `b.mp4` never ends: `ffmpeg` says its number, then suspends itself.
const B_NEVER_ENDS: &str = "[[ $input == *b.mp4 ]] || return 0
    echo $$ > ../waiting
    kill -STOP $$";

fn bench(name: &str) -> Bench {
    let names = ["a.mp4", "b.mp4", "c.mp4"];
    let bench = Bench::new(name).during_conversion(B_NEVER_ENDS);
    names
        .into_iter()
        .fold(bench, |bench, name| bench.video(name, Video::small(60)))
}

/// `a.mp4` was finished before, and nothing else is left. The harness already checks that
/// there is no unfinished file.
fn stopped_during_the_second(bench: &Bench, run: &Run, ffmpeg: &str) {
    assert_eq!(run.exit, 3, "{}{}", run.output, run.errors);
    assert_eq!(run.new_files, [bench.path("a - DaVinci Resolve.mov")]);
    assert_eq!(bench.conversions().len(), 2);
    assert!(!Path::new("/proc").join(ffmpeg.trim()).exists());
}

#[test]
fn a_stop_ends_ffmpeg_keeps_what_is_finished_and_gives_the_report() {
    for signal in ["INT", "TERM", "HUP"] {
        let bench = bench(&format!("stop-{signal}"));
        let mut running = bench.start(&ARGUMENTS, "");
        let ffmpeg = running.wait_for("waiting");
        running.signal(signal);
        let run = running.end();
        stopped_during_the_second(&bench, &run, &ffmpeg);
        let done = ["Done: ", "1 of 3 videos converted"];
        assert!(done.iter().all(|said| run.output.contains(said)));
        for name in ["b.mp4", "c.mp4"] {
            let said = format!("{name} was not converted: you stopped");
            assert!(run.errors.contains(&said), "{}", run.errors);
        }
    }
}

#[test]
fn closing_the_terminal_leaves_no_unfinished_file() {
    let bench = bench("stop-closed");
    let mut running = bench.start(&ARGUMENTS, "");
    let ffmpeg = running.wait_for("waiting");
    running.stop_listening();
    running.signal("HUP");
    let run = running.end();
    stopped_during_the_second(&bench, &run, &ffmpeg);
}

#[test]
fn a_stop_before_anything_is_finished_converts_nothing() {
    let bench = bench("stop-first");
    let mut running = bench.start(&["before-editing", "--yes", "b.mp4"], "");
    running.wait_for("waiting");
    running.signal("INT");
    let run = running.end();
    assert_eq!((run.exit, run.new_files.len()), (1, 0), "{}", run.errors);
}

/// The end of the terminal can kill the command, which then says nothing to `ffmpeg`.
#[test]
fn ffmpeg_ends_with_a_command_that_is_killed() {
    let bench = bench("stop-killed").with_tool("setpriv");
    let mut running = bench.start(&["before-editing", "--yes", "b.mp4"], "");
    let ffmpeg = running.wait_for("waiting");
    running.signal("KILL");
    running.killed();
    ended(&ffmpeg);
}

/// `nohup` asks for it, for who starts a long work then leaves.
#[test]
fn a_command_started_with_nohup_survives_the_closing_of_the_terminal() {
    let bench = Bench::new("stop-nohup")
        .video("a.mp4", Video::small(60))
        .during_conversion("echo > ../waiting; until [[ -e ../go ]]; do sleep 0.01; done")
        .ignoring_hangup();
    let mut running = bench.start(&ARGUMENTS[..3], "");
    running.wait_for("waiting");
    running.signal("HUP");
    fs::write(bench.path("../go"), "").unwrap();
    let run = running.end();
    assert_eq!((run.exit, run.new_files.len()), (0, 1), "{}", run.errors);
}

/// What it started itself ends too: it would keep its output open, and go on.
#[test]
fn a_blocked_ffmpeg_is_a_failure() {
    let bench = Bench::new("blocked")
        .video("a.mp4", Video::small(60))
        .during_conversion("sleep 1000 & echo $! > ../child; wait")
        .patience("1");
    let run = bench.run(&["before-editing", "--yes", "a.mp4"], "");
    assert_eq!(run.exit, 1);
    assert_eq!(run.new_files, [] as [PathBuf; 0]);
    let why = "a.mp4 was not converted: ffmpeg did nothing for 1 s, and was given up\n";
    assert!(run.errors.contains(why), "{}", run.errors);
    let child = fs::read_to_string(bench.path("../child")).unwrap();
    ended(&child);
}

/// The system removes it a little after its end.
fn ended(process: &str) {
    let process = Path::new("/proc").join(process.trim());
    let limit = Instant::now() + Duration::from_secs(60);
    while process.exists() {
        assert!(Instant::now() < limit, "{} goes on", process.display());
        thread::sleep(Duration::from_millis(5));
    }
}
