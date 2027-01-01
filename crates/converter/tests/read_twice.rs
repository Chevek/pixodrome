//! `pixodrome-converter after-editing --read-twice`: the first reading of the video finds its
//! busiest moments, and the second one gives them more room under the limit of a service.

mod harness;

use std::ffi::OsString;

use harness::{Bench, Run, Video};
use serde_json::Value;

/// What DaVinci Resolve exports: 1080p at 30 images per second, with a stereo sound.
fn montage(seconds: u64) -> Video {
    Video::h264_aac(seconds)
        .image("dnxhd", "mov")
        .sounds(&["pcm_s16le"])
}

fn bench(name: &str, video: Video) -> Bench {
    Bench::new(&format!("twice-{name}")).video("a.mov", video)
}

fn convert(bench: &Bench, options: &[&str]) -> Run {
    bench.run(&[&["after-editing"], options, &["a.mov"]].concat(), "y\n")
}

fn says(text: &str, expected: &[&str]) {
    for expected in expected {
        assert!(text.contains(expected), "no {expected:?} in {text}");
    }
}

/// Which reading each conversion is: `1`, `2`, or nothing if it is the only one.
fn readings(bench: &Bench) -> Vec<String> {
    let reading = |request: &Vec<OsString>| value(request, "-pass").unwrap_or_default();
    bench.conversions().iter().map(reading).collect()
}

fn value(request: &[OsString], option: &str) -> Option<String> {
    let place = request.iter().position(|word| word == option)?;
    request[place + 1].to_str().map(str::to_owned)
}

const TWICE: [&str; 3] = ["--for", "discord", "--read-twice"];

#[test]
fn a_video_under_a_limit_is_read_twice_if_the_user_asks() {
    let bench = bench("asked", montage(180));
    let run = convert(&bench, &TWICE);
    assert_eq!((run.exit, run.errors.as_str()), (0, ""));
    assert_eq!(run.new_files, [bench.path("a - Discord.mp4")]);
    says(
        &run.output,
        &[
            "The video is read twice",
            "Reading 1 of 2: ",
            "Reading 2 of 2: ",
        ],
    );
    assert_eq!(readings(&bench), ["1", "2"]);
    let [first, second] = &bench.conversions()[..] else {
        panic!("two conversions");
    };
    // The same image, or the first would say nothing of the second. Only one needs the sound.
    for option in ["-vf", "-r", "-b:v", "-maxrate", "-qmin", "-passlogfile"] {
        assert_eq!(value(first, option), value(second, option), "{option}");
        assert!(value(first, option).is_some(), "{option}");
    }
    assert!(!first.iter().any(|word| word == "0:1"), "{first:?}");
    assert!(second.iter().any(|word| word == "0:1"), "{second:?}");
    // On the disk of the new file: /tmp is in memory.
    let notes = value(first, "-passlogfile").unwrap();
    let notes = bench.path(notes);
    assert!(notes.starts_with(bench.path("")), "{notes:?}");
}

#[test]
fn a_bad_result_says_that_the_option_exists() {
    let bench = bench("hint", montage(600));
    let hint = "With --read-twice, its busiest moments look better, but it takes longer.\n";
    says(&convert(&bench, &["--for", "discord"]).output, &[hint]);
    assert_eq!(readings(&bench), [""]);
    let run = convert(&bench, &TWICE);
    assert!(!run.output.contains(hint), "{}", run.output);
}

/// It is not an error: the files are made as usual.
#[test]
fn it_is_said_when_no_file_needs_two_readings() {
    let useless = "--read-twice changes nothing here: no new file loses quality to a limit.\n";
    let copied = || Video::h264_aac(600).with("/streams/0/profile", "High");
    for (name, video, uses) in [
        ("no-limit", montage(600), "youtube"),
        ("short", montage(5), "discord"),
        ("copied", copied(), "discord"),
    ] {
        let bench = bench(name, video);
        let run = convert(&bench, &["--for", uses, "--read-twice"]);
        assert_eq!((run.exit, run.new_files.len()), (0, 1), "{}", run.errors);
        says(&run.output, &[useless]);
        assert_eq!(readings(&bench), [""], "{name}");
    }
    // Only the file that needs it.
    let bench = bench("both", montage(600));
    let run = convert(&bench, &["--for", "youtube,discord", "--read-twice"]);
    assert_eq!(readings(&bench), ["", "1", "2"]);
    assert!(!run.output.contains(useless), "{}", run.output);

    let run = bench.run(&["before-editing", "--read-twice", "a.mov"], "y\n");
    assert_eq!(run.exit, 2);
    says(&run.errors, &["--read-twice is only for after-editing."]);
}

/// The size of each finished file, in this order.
fn writing(bench: Bench, sizes: [u64; 2]) -> Bench {
    let [first, then] = sizes;
    bench.during_conversion(&format!(
        "[[ $pass == 2 ]] || return 0
        bytes={then}; [[ -e ../again ]] || bytes={first}; touch ../again"
    ))
}

/// What the first reading found also serves for a smaller image.
#[test]
fn a_file_over_the_limit_is_made_again_from_the_same_first_reading() {
    for (name, sizes, exit) in [
        ("again", [30_000_000, 19_000_000], 0),
        ("still", [30_000_000, 21_000_000], 1),
    ] {
        let bench = writing(bench(name, montage(180)), sizes);
        let run = convert(&bench, &TWICE);
        assert_eq!(run.exit, exit, "{}", run.errors);
        assert_eq!(run.new_files.len(), 1 - exit as usize);
        assert_eq!(readings(&bench), ["1", "2", "2"]);
        let [_, second, again] = &bench.conversions()[..] else {
            panic!("three conversions");
        };
        assert_ne!(value(second, "-vf"), value(again, "-vf"));
        let bits = |request| value(request, "-b:v").unwrap().parse::<u64>().unwrap();
        assert!(bits(again) < bits(second));
        if exit == 1 {
            let over = "still over the limit of 20 MB\nNothing is left";
            says(&run.errors, &[over]);
        }
    }
}

/// Each run checks that nothing else is there.
#[test]
fn nothing_is_left_of_the_first_reading() {
    for pass in ["1", "2"] {
        let bench = bench(&format!("failure-{pass}"), montage(180))
            .during_conversion(&format!("[[ $pass != {pass} ]] || fail 'No such luck'"));
        let run = convert(&bench, &TWICE);
        assert_eq!((run.exit, run.new_files.len()), (1, 0), "{}", run.output);
        says(
            &run.errors,
            &["for Discord: ffmpeg stopped: No such luck\n"],
        );
        assert_eq!(folders(&bench), 0);

        let bench = self::bench(&format!("stop-{pass}"), montage(180)).during_conversion(&format!(
            "[[ $pass == {pass} ]] || return 0; echo $$ > ../waiting; kill -STOP $$"
        ));
        let options = [&["after-editing", "--yes"], &TWICE[..], &["a.mov"]].concat();
        let mut running = bench.start(&options, "");
        running.wait_for("waiting");
        assert_eq!(folders(&bench), 1);
        running.signal("INT");
        let run = running.end();
        assert_eq!((run.exit, run.new_files.len()), (1, 0), "{}", run.output);
        says(&run.errors, &["for Discord: you stopped.\n"]);
        assert_eq!(folders(&bench), 0);
    }
}

fn folders(bench: &Bench) -> usize {
    let entries = std::fs::read_dir(bench.path("")).unwrap();
    entries
        .filter(|entry| entry.as_ref().unwrap().path().is_dir())
        .count()
}

/// Left by a power cut.
#[test]
fn the_folder_of_an_earlier_first_reading_is_said_and_kept() {
    let left = "a - Discord.mp4.notes.unfinished";
    let bench = bench("left", montage(180)).folder(left);
    let run = convert(&bench, &TWICE);
    assert_eq!((run.exit, run.new_files.len()), (0, 1), "{}", run.errors);
    says(
        &run.output,
        &["An unfinished file is already there: ", left],
    );
    assert_eq!(folders(&bench), 1);
}

#[test]
fn a_program_follows_each_reading_and_the_whole() {
    let bench = bench("json", montage(180)).during_conversion("bytes=20500000");
    let run = convert(&bench, &[&["--json", "--yes"], &TWICE[..]].concat());
    let events = run.output.lines().map(serde_json::from_str);
    let events: Vec<Value> = events.collect::<Result<_, _>>().unwrap();
    assert_eq!(events[0]["read_twice"], true);
    assert_eq!(events[0]["videos"][0]["files"][0]["read_twice"], true);
    let named = |name: &'static str| events.iter().filter(move |event| event["event"] == name);
    let progress: Vec<_> = named("progress")
        .map(|event| (&event["reading"], event["reading_share"].as_f64().unwrap()))
        .collect();
    let (one, two) = (&1.into(), &2.into());
    let each = [(one, 0.5), (one, 1.0), (two, 0.5), (two, 1.0)];
    // The second one again.
    assert_eq!(progress, [&each[..], &each[2..]].concat());
    assert_eq!(named("file-again").count(), 1);

    let shares = |name: &str| -> Vec<_> {
        named("progress")
            .map(|event| event[name].as_f64().unwrap())
            .collect()
    };
    let (file, all) = (shares("share"), shares("all_share"));
    assert!(
        file[..4].is_sorted() && file[1] < 0.6 && file[3] == 1.0,
        "{file:?}"
    );
    assert!(file[4] == 0.5 && file[5] == 1.0, "{file:?}");
    assert!(all.is_sorted() && all[5] == 1.0, "{all:?}");
    // At twice the speed of the video, 90 seconds for the second reading, and about as much
    // for the first.
    let left = named("progress").next().unwrap()["seconds_left"]
        .as_u64()
        .unwrap();
    assert!((120..=180).contains(&left), "{left}");
}
