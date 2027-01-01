//! How `pixodrome-converter` uses the memory of the computer: fast where it is free, slower
//! where it is short, and never at the price of something else than `ffmpeg`.

mod harness;

use std::ffi::OsString;
use std::fs;

use harness::{Bench, Run, Video};
use serde_json::{Value, json};

fn video_4k() -> Video {
    Video::h264_aac(4)
        .with("/streams/0/width", 3840)
        .with("/streams/0/height", 2160)
}

fn bench(name: &str) -> Bench {
    Bench::new(&format!("memory-{name}")).video("a.mov", video_4k())
}

/// For YouTube, which keeps the 4K of the video.
const YOUTUBE: [&str; 4] = ["after-editing", "--yes", "--for", "youtube"];

fn convert(bench: &Bench) -> Run {
    let run = bench.run(&[&YOUTUBE[..], &["a.mov"]].concat(), "");
    assert_eq!(run.exit, 0, "{}{}", run.output, run.errors);
    run
}

/// How many tasks each conversion runs at once, to read the video and to write its image.
fn tasks(bench: &Bench) -> Vec<(usize, usize)> {
    let of = |request: &Vec<OsString>| {
        let original = request.iter().position(|word| word == "-i").unwrap();
        let (reads, writes) = request.split_at(original);
        (number(reads), number(writes))
    };
    bench.conversions().iter().map(of).collect()
}

/// After the option or the parameter that gives it to this encoder.
fn number(words: &[OsString]) -> usize {
    let words: Vec<_> = words.iter().map(|word| word.to_str().unwrap()).collect();
    let after = |option: &str| {
        let place = words.iter().position(|word| *word == option)?;
        Some(words[place + 1])
    };
    let among = |option: &str, name: &str| {
        let mut parameters = after(option)?.split(':');
        parameters.find_map(|parameter| parameter.strip_prefix(name))
    };
    let found = among("-x265-params", "frame-threads=")
        .or_else(|| among("-svtav1-params", "lp="))
        .or_else(|| after("-threads"));
    found.expect("a number of tasks").parse().unwrap()
}

#[test]
fn a_conversion_is_as_fast_as_the_free_memory_allows() {
    let run = |name: &str, free| {
        let bench = bench(name).memory(32_000, free);
        convert(&bench);
        tasks(&bench)[0]
    };
    let (fast, slower, slowest) = (
        run("much", 30_000),
        run("less", 5_000),
        run("little", 4_200),
    );
    // With more, libx264 would spoil what its maximal rate leaves.
    assert_eq!(fast.1, 16);
    assert!((2..16).contains(&slower.1), "{slower:?}");
    assert!(slowest.1 < slower.1, "{slowest:?}");
    assert!(slowest.0 <= slower.0 && slower.0 <= fast.0);
}

/// Each encoder has its own way to be told how many tasks it runs.
#[test]
fn each_format_is_slower_when_the_memory_is_short() {
    let (before, after) = ("before-editing", "after-editing");
    let formats = [
        (before, "dnxhr-hq"),
        (before, "prores-422-hq"),
        (before, "prores-4444"),
        (before, "cineform"),
        (before, "ffv1"),
        (before, "apv"),
        (before, "av1"),
        (after, "h265"),
        (after, "h265-10-bit"),
        (after, "vp9"),
        (after, "av1"),
        (after, "h266"),
    ];
    for (action, format) in formats {
        let run = |name: &str, processors, free| {
            let bench = bench(&format!("{action}-{format}-{name}"));
            let bench = bench.memory(32_000, free).processors(processors);
            let run = bench.run(&[action, "--yes", "--format", format, "a.mov"], "");
            assert_eq!(run.exit, 0, "{}", run.errors);
            tasks(&bench)[0]
        };
        let fast = run("fast", 32, 30_000);
        assert!(fast.0 > 1 && fast.1 > 1, "{format}: {fast:?}");
        assert_eq!(run("short", 32, 2_000), (1, 1), "{format}");
        assert_eq!(run("one-processor", 1, 30_000), (1, 1), "{format}");
    }
}

/// Both readings of a video that is read twice.
#[test]
fn each_reading_looks_at_the_free_memory() {
    let less =
        "printf 'MemTotal: 32000000 kB\\nMemAvailable: 2300000 kB\\n' > ../computer/proc/meminfo";
    let bench = Bench::new("memory-readings").during_conversion(less);
    let bench = bench.video("a.mov", Video::h264_aac(180));
    let run = bench.run(
        &[
            "after-editing",
            "--yes",
            "--for",
            "discord",
            "--read-twice",
            "a.mov",
        ],
        "",
    );
    assert_eq!(run.exit, 0, "{}", run.errors);
    let [first, second] = tasks(&bench)[..] else {
        panic!("two readings");
    };
    assert!(
        first.0 > second.0 && first.1 > second.1,
        "{first:?}, then {second:?}"
    );
}

/// Long works share the computer with what is opened meanwhile.
#[test]
fn the_memory_is_read_again_before_each_conversion() {
    let less =
        "printf 'MemTotal: 32000000 kB\\nMemAvailable: 4500000 kB\\n' > ../computer/proc/meminfo";
    let bench = bench("again").during_conversion(less);
    let bench = bench.video("b.mov", video_4k());
    let run = bench.run(&[&YOUTUBE[..], &["a.mov", "b.mov"]].concat(), "");
    assert_eq!(run.exit, 0, "{}", run.errors);
    let [(_, first), (_, second)] = tasks(&bench)[..] else {
        panic!("two conversions");
    };
    assert!(second < first, "{first}, then {second}");
}

/// A container has less than the computer, and so can a group of programs, such as a session.
/// What is only a copy of a file there is free.
#[test]
fn the_limit_of_a_container_counts() {
    let group = |name: &str, limited: &str, copies: u64| {
        let stat = format!("anon 1\ninactive_file {copies}\nactive_file 0\n");
        let bench = bench(name)
            .computer("proc/self/cgroup", "0::/app.slice/terminal.scope\n")
            .computer("sys/fs/cgroup/app.slice/terminal.scope/memory.max", "max\n")
            .computer(&format!("{limited}/memory.max"), "7000000000\n")
            .computer(&format!("{limited}/memory.current"), "6000000000\n")
            .computer(&format!("{limited}/memory.stat"), &stat);
        convert(&bench);
        tasks(&bench)[0].1
    };
    let (slice, root) = ("sys/fs/cgroup/app.slice", "sys/fs/cgroup");
    assert_eq!(group("slice", slice, 0), 1);
    assert_eq!(group("container", root, 0), 1);
    let with_copies = group("copies", root, 2_500_000_000);
    assert!((2..16).contains(&with_copies), "{with_copies}");
}

fn events(output: &str) -> Vec<Value> {
    let lines = output.lines();
    lines
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn too_little_memory_is_said_before_the_question_and_the_user_can_go_on() {
    let bench = bench("short").memory(8_000, 1_500);
    let run = bench.run(&["after-editing", "--for", "youtube", "a.mov"], "y\n");
    assert_eq!(run.exit, 0, "{}", run.errors);
    let (before, _) = run.output.split_once("Convert this video?").unwrap();
    // What is left to the other software, 1 GB of the 8, is not free.
    let said = ["Warning: the memory is short", "500 MB are free", "Close"];
    for said in said {
        assert!(before.contains(said), "no {said:?} in {before}");
    }
    // As little as possible.
    assert_eq!(tasks(&bench), [(1, 1)]);

    let arguments = [&YOUTUBE[..], &["--json", "a.mov"]].concat();
    let events = events(&bench.run(&arguments, "").output);
    let warning = &events[0]["warnings"][0];
    assert_eq!(warning["code"], "memory-short");
    assert!(warning["needed"].as_u64() > warning["free"].as_u64());
    assert_eq!(events.last().unwrap()["completion"], "whole");
}

#[test]
fn enough_memory_needs_no_warning() {
    let bench = bench("enough").memory(8_000, 6_000);
    let run = convert(&bench);
    assert!(!run.output.contains("Warning"), "{}", run.output);
    let run = bench.run(&[&YOUTUBE[..], &["--json", "a.mov"]].concat(), "");
    assert_eq!(events(&run.output)[0]["warnings"], Value::Array(vec![]));
}

/// The system ends a program with this signal when the memory runs out.
#[test]
fn a_video_that_the_memory_stops_is_said_and_the_next_ones_go_on() {
    let killed = "[[ $input != *a.mov ]] || kill -KILL $$";
    let bench = bench("out").during_conversion(killed);
    let bench = bench.video("b.mov", video_4k());
    let arguments = [&YOUTUBE[..], &["a.mov", "b.mov"]].concat();
    let run = bench.run(&arguments, "");
    assert_eq!(run.exit, 3);
    assert_eq!(run.new_files, [bench.path("b - YouTube.mp4")]);
    let said = [
        "a.mov was not converted for YouTube: ffmpeg ended, most likely because the memory ran out",
        "Close",
    ];
    for said in said {
        assert!(run.errors.contains(said), "no {said:?} in {}", run.errors);
    }

    let run = bench.run(&[&arguments[..], &["--json"]].concat(), "");
    let report = events(&run.output).pop().unwrap();
    let result = &report["videos"][0]["files"][0];
    assert_eq!(result["reason"], json!({ "code": "out-of-memory" }));
}

/// Some limits make ffmpeg fail by itself.
#[test]
fn an_ffmpeg_that_is_refused_memory_is_the_same_failure() {
    let message = "[libx264 @ 0x1] Error: Cannot allocate memory";
    let bench = bench("refused").ffmpeg_fails("always", message);
    let run = bench.run(&[&YOUTUBE[..], &["a.mov"]].concat(), "");
    assert_eq!(run.exit, 1);
    let said = "ffmpeg ended, most likely because the memory ran out";
    assert!(run.errors.contains(said), "{}", run.errors);
}

/// The manager of the session puts `ffmpeg` in a group of its own: if the memory runs out, it
/// ends neither the terminal nor the session. In a container, there is no such manager.
#[test]
fn ffmpeg_runs_apart_from_the_terminal() {
    let record =
        "printf '%s\\n' \"$*\" > \"$root/asked.new\"; mv \"$root/asked.new\" \"$root/asked\"";
    let wait = "echo $$ > ../process; until [[ -e ../asked ]]; do sleep 0.01; done
        cp /proc/$$/oom_score_adj ../first";
    let bench = bench("apart")
        .with_tool("setpriv")
        .with_false_tool("busctl", record)
        .during_conversion(wait);
    convert(&bench);
    let read = |name: &str| fs::read_to_string(bench.path("..").join(name)).unwrap();
    let (asked, ffmpeg) = (read("asked"), read("process"));
    let process = format!(" PIDs au 1 {} ", ffmpeg.trim());
    assert!(
        asked.contains("StartTransientUnit") && asked.contains(&process),
        "{asked}"
    );
    // Never more than what is free: 64 GB, without 2 for the other software.
    let words: Vec<_> = asked.split_whitespace().collect();
    let place = words.iter().position(|word| *word == "MemoryMax").unwrap();
    let most: u64 = words[place + 2].parse().unwrap();
    assert!((61_990_000_000..=62_000_000_000).contains(&most), "{most}");
    // The first to end if the memory of the whole computer runs out.
    assert_eq!(read("first").trim(), "1000");
}

#[test]
fn a_session_without_manager_converts_all_the_same() {
    let bench = bench("alone")
        .with_tool("setpriv")
        .with_false_tool("busctl", "echo 'No medium found' >&2; exit 1");
    let run = convert(&bench);
    assert_eq!(run.errors, "");
}
