//! Several videos in one run of `pixodrome-converter`: what is checked before the first one,
//! and the report after the last.

mod harness;

use std::fs;

use harness::{Bench, Video};
use rustix::fs::statvfs;

const ALL: [&str; 4] = ["before-editing", "a.mp4", "b.mp4", "c.mp4"];

/// Three videos of ten minutes.
fn three(name: &str) -> Bench {
    let names = ["a.mp4", "b.mp4", "c.mp4"];
    let bench = Bench::new(name);
    names
        .into_iter()
        .fold(bench, |bench, name| bench.video(name, Video::small(600)))
}

fn contains_all(text: &str, expected: &[&str]) {
    for expected in expected {
        assert!(text.contains(expected), "no {expected:?} in {text}");
    }
}

#[test]
fn converts_them_one_after_the_other() {
    // Another one in progress at the same time would have its unfinished file.
    let bench = three("several").during_conversion("echo *.unfinished >> ../seen");
    let run = bench.run(&ALL, "y\n");
    assert_eq!(run.exit, 0, "{}", run.errors);
    let file = |name: &str| format!("{name} - DaVinci Resolve.mov");
    let names = ["a", "b", "c"];
    assert_eq!(run.new_files, names.map(|name| bench.path(file(name))));
    assert_eq!(
        fs::read_to_string(bench.path("../seen")).unwrap(),
        names.map(|name| file(name) + ".unfinished\n").concat()
    );
    let (before, after) = run.output.split_once("[y/N]").unwrap();
    contains_all(
        before,
        &[
            "Video: a.mp4",
            "Video: c.mp4",
            "All the new files: 2.1 GB",
            "Convert these 3 videos?",
        ],
    );
    contains_all(after, &["Video 2 of 3: b.mp4\n", "3 of 3 videos converted"]);
}

/// Half of the first one is done, twice as fast as it plays.
#[test]
fn shows_the_progress_of_each_and_of_all() {
    let run = three("several-progress").run(&ALL, "y\n");
    contains_all(
        &run.output,
        &[
            "50% done, about 3 min left. All videos: 16%, about 13 min left\n",
            "100% done. All videos: 100%\n",
        ],
    );
}

/// A video with four times more pixels takes four times longer.
#[test]
fn the_progress_of_all_counts_the_size_of_the_images() {
    let large = Video::small(600)
        .with("/streams/0/width", 640)
        .with("/streams/0/height", 480);
    let bench = Bench::new("several-sizes")
        .video("a.mp4", large)
        .video("b.mp4", Video::small(600));
    let run = bench.run(&["before-editing", "a.mp4", "b.mp4"], "y\n");
    contains_all(&run.output, &["All videos: 40%, about 4 min left\n"]);
}

#[test]
fn the_space_is_checked_for_all_of_them_before_the_first() {
    let bench = Bench::new("several-space");
    let volume = statvfs(bench.path("")).unwrap();
    let free = volume.f_bavail * volume.f_frsize;
    // Each one fits, with room for what other programs write or delete meanwhile. An hour of
    // such a video takes about 100 GB.
    let seconds = (free as f64 * 0.7 / 27.6e6) as u64;
    let bench = bench
        .video("a.mp4", Video::h264_aac(seconds))
        .video("b.mp4", Video::h264_aac(seconds));
    let run = bench.run(&["before-editing", "a.mp4", "b.mp4"], "y\n");
    assert_eq!((run.exit, run.new_files.len()), (1, 0), "{}", run.output);
    assert_eq!(bench.conversions().len(), 0);
    assert!(!run.output.contains("[y/N]"), "{}", run.output);
    contains_all(&run.errors, &["Not enough free space", "fewer videos"]);
}

#[test]
fn two_videos_never_get_the_same_name() {
    let bench = Bench::new("several-names")
        .folder("films")
        .video("films/a.mp4", Video::h264_aac(60))
        .video("films/a.mkv", Video::h264_aac(60));
    // The same folder, named in two ways.
    let run = bench.run(&["before-editing", "films/a.mp4", "./films/a.mkv"], "y\n");
    assert_eq!((run.exit, run.new_files.len()), (0, 2), "{}", run.errors);
    let (before, _) = run.output.split_once("[y/N]").unwrap();
    contains_all(
        before,
        &["a - DaVinci Resolve.mov\n", "a - DaVinci Resolve (2).mov\n"],
    );
}

/// The name that was shown stays true, whatever became of the others.
#[test]
fn a_failure_does_not_change_the_name_of_the_next_one() {
    let bench = Bench::new("several-names-failure")
        .video("a.mp4", Video::h264_aac(60))
        .video("a.mkv", Video::h264_aac(60))
        .ffmpeg_fails("file:a.mp4", "Broken");
    let run = bench.run(&["before-editing", "a.mp4", "a.mkv"], "y\n");
    let second = bench.path("a - DaVinci Resolve (2).mov");
    assert_eq!(run.new_files, [second], "{}", run.errors);
}

#[test]
fn a_video_given_twice_is_converted_once() {
    let bench = Bench::new("several-twice").video("a.mp4", Video::h264_aac(60));
    let run = bench.run(&["before-editing", "a.mp4", "./a.mp4"], "y\n");
    assert_eq!((run.exit, run.new_files.len()), (0, 1), "{}", run.errors);
}

#[test]
fn a_failure_or_a_refusal_does_not_stop_the_others() {
    let bench = three("several-failure")
        .file("notes.txt", "Dear diary")
        .ffmpeg_fails("file:b.mp4", "No such luck");
    let arguments = ["before-editing", "a.mp4", "notes.txt", "b.mp4", "c.mp4"];
    let run = bench.run(&arguments, "y\n");
    assert_eq!((run.exit, run.new_files.len()), (3, 2), "{}", run.errors);
    contains_all(
        &run.output,
        &[
            "Convert 3 of these 4 videos?",
            "a - DaVinci Resolve.mov (0.0 kB)\n",
            "c - DaVinci Resolve.mov (0.0 kB)\n",
            "2 of 4 videos converted",
        ],
    );
    let (before, report) = run.errors.split_once("b.mp4").unwrap();
    contains_all(before, &["notes.txt", "Invalid data found"]);
    contains_all(report, &["was not converted: ffmpeg stopped: No such luck"]);
    // Said before the question, and again in the report.
    assert_eq!(run.errors.matches("Invalid data found").count(), 2);
}

#[test]
fn what_to_install_is_said_once() {
    let hevc = || Video::h264_aac(60).with("/streams/0/codec_name", "hevc");
    let bench = Bench::new("several-codec")
        .video("a.mp4", hevc())
        .video("b.mp4", hevc())
        .without_codec("hevc");
    let run = bench.run(&["before-editing", "a.mp4", "b.mp4"], "y\n");
    assert_eq!((run.exit, run.new_files.len()), (1, 0));
    assert!(!run.output.contains("[y/N]"), "{}", run.output);
    assert_eq!(run.errors.matches("cannot read H.265").count(), 2);
    assert_eq!(run.errors.matches("sudo dnf install ffmpeg").count(), 1);
}

#[test]
fn an_option_avoids_the_question() {
    let bench = three("several-yes").file("a - DaVinci Resolve.mov", "mine");
    let mut arguments = ALL.to_vec();
    arguments.push("--yes");
    // The run checks that the file did not change.
    let run = bench.run(&arguments, "");
    assert_eq!((run.exit, run.new_files.len()), (0, 3), "{}", run.errors);
    assert!(!run.output.contains("[y/N]"), "{}", run.output);
}

#[test]
fn an_unfinished_file_of_before_is_named_and_kept() {
    let left = "a - DaVinci Resolve (2).mov.unfinished";
    let bench = three("several-left")
        .file(left, "from before")
        .file("other.mov.unfinished", "of another program");
    let run = bench.run(&ALL, "y\n");
    assert_eq!((run.exit, run.new_files.len()), (0, 3), "{}", run.errors);
    let (before, _) = run.output.split_once("[y/N]").unwrap();
    contains_all(before, &[left, "cut short"]);
    assert!(!run.output.contains("other.mov"), "{}", run.output);
}

/// It is not the rest of an old one: another converter writes it.
#[test]
fn the_unfinished_file_of_a_conversion_in_progress_is_not_reported() {
    let converter = env!("CARGO_BIN_EXE_pixodrome-converter");
    let bench = three("several-in-progress").during_conversion(&format!(
        "[[ ! -e ../second ]] || return 0
        echo > ../second
        PATH=\"$FAKE_FFMPEG/../bin\" '{converter}' before-editing --yes a.mp4 > ../said"
    ));
    let run = bench.run(&["before-editing", "a.mp4"], "y\n");
    assert_eq!((run.exit, run.new_files.len()), (0, 2), "{}", run.errors);
    let said = fs::read_to_string(bench.path("../said")).unwrap();
    assert!(said.contains("Done: "), "{said}");
    assert!(!said.contains("cut short"), "{said}");
}

/// Already read by DaVinci Resolve.
fn ready() -> Video {
    Video::small(600)
        .image("prores", "mov")
        .sounds(&["pcm_s16le"])
}

/// Only its sound has to be converted.
fn silent() -> Video {
    Video::small(600).image("prores", "mov")
}

#[test]
fn each_video_gets_only_what_it_needs() {
    let bench = Bench::new("several-needs")
        .video("ready.mov", ready())
        .video("silent.mov", silent())
        .video("broken.mp4", Video::small(600))
        .ffmpeg_fails("file:broken.mp4", "No such luck");
    let videos = ["before-editing", "ready.mov", "silent.mov", "broken.mp4"];
    let run = bench.run(&videos, "y\n");
    assert_eq!(run.exit, 3, "{}", run.errors);
    assert_eq!(
        run.new_files,
        [bench.path("silent - DaVinci Resolve.mov")],
        "{}",
        run.errors
    );
    assert_eq!(bench.conversions().len(), 2);
    let (before, after) = run.output.split_once("[y/N]").unwrap();
    let read = "DaVinci Resolve already reads ready.mov";
    contains_all(
        before,
        &[
            read,
            "Image: ProRes, copied as it is",
            "Sound: AAC converted to PCM",
            "H.264 converted to DNxHR HQ",
            "with --lighter",
            "Convert 2 of these 3 videos?",
        ],
    );
    // The copy counts for little in the whole.
    contains_all(
        after,
        &[
            read,
            "Video 1 of 2: silent.mov",
            "50% done, about 3 min left. All videos: 2%",
            "silent - DaVinci Resolve.mov (",
            "1 of 3 videos converted, 1 already read by DaVinci Resolve.",
        ],
    );
    contains_all(&run.errors, &["broken.mp4 was not converted"]);
}

#[test]
fn nothing_to_convert_is_a_success_only_if_every_video_is_read() {
    let bench = Bench::new("several-ready")
        .video("a.mov", ready())
        .video("b.mov", ready())
        .file("notes.txt", "Dear diary");
    let run = bench.run(&["before-editing", "a.mov", "b.mov"], "");
    assert_eq!((run.exit, run.new_files.len()), (0, 0), "{}", run.errors);
    assert!(!run.output.contains("[y/N]"), "{}", run.output);
    assert_eq!(run.output.matches("already reads").count(), 2);
    assert!(!run.output.contains("converted"), "{}", run.output);

    let run = bench.run(&["before-editing", "a.mov", "notes.txt"], "");
    assert_eq!((run.exit, run.new_files.len()), (1, 0), "{}", run.errors);
}
