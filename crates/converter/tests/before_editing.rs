//! `pixodrome-converter before-editing`, from the video to the file that DaVinci Resolve reads.

mod harness;

use std::ffi::OsStr;
use std::fs::{self, Permissions};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::path::PathBuf;

use harness::{Bench, Run, Video, asks};
use serde_json::Value;

const CENTURY: u64 = 100 * 365 * 24 * 3600;

fn nothing_done(bench: &Bench, run: &Run) {
    assert_eq!(run.exit, 1, "{}{}", run.output, run.errors);
    assert_eq!(run.new_files, [] as [PathBuf; 0]);
    assert_eq!(bench.conversions().len(), 0);
}

/// Refused before the question, with these words.
fn refused(bench: &Bench, run: &Run, expected: &[&str]) {
    nothing_done(bench, run);
    assert!(!run.output.contains("[y/N]"), "{}", run.output);
    for expected in expected {
        assert!(run.errors.contains(expected), "{}", run.errors);
    }
}

#[test]
fn converts_a_video_beside_the_original() {
    let bench = Bench::new("beside").video("clip.mp4", Video::h264_aac(60));
    let run = bench.run(&["before-editing", "clip.mp4"], "y\n");

    assert_eq!(run.exit, 0, "{}", run.errors);
    let new = bench.path("clip - DaVinci Resolve.mov");
    assert_eq!(run.new_files, [new]);
    let conversions = bench.conversions();
    assert_eq!(conversions.len(), 1);
    for expected in [
        ["-c:v", "dnxhd"],
        ["-profile:v", "dnxhr_hq"],
        ["-c:a:0", "pcm_s16le"],
        ["-f", "mov"],
    ] {
        assert!(asks(&conversions[0], &expected), "{conversions:?}");
    }
    // What is asked, before the question.
    let (before, after) = run.output.split_once("[y/N]").unwrap();
    for expected in ["clip - DaVinci Resolve.mov", "1.7 GB", "Free space: "] {
        assert!(before.contains(expected), "{before}");
    }
    assert!(after.contains("Done: "), "{after}");
}

#[test]
fn only_a_clear_yes_converts() {
    let bench = Bench::new("only-yes").video("clip.mp4", Video::h264_aac(60));
    for answer in ["\n", "", "n\n", "what\n"] {
        let run = bench.run(&["before-editing", "clip.mp4"], answer);
        nothing_done(&bench, &run);
        assert!(run.output.contains("Nothing was converted."), "{answer:?}");
    }
}

#[test]
fn says_before_starting_that_the_space_is_missing() {
    let bench = Bench::new("space").video("clip.mp4", Video::h264_aac(CENTURY));
    let run = bench.run(&["before-editing", "clip.mp4"], "y\n");
    refused(
        &bench,
        &run,
        &["Not enough free space", "87409 TB", "--folder"],
    );
}

#[test]
fn shows_the_progress_and_the_time_left() {
    let bench = Bench::new("progress").video("clip.mp4", Video::small(600));
    let run = bench.run(&["before-editing", "clip.mp4"], "y\n");
    // Half of 10 minutes is left, twice as fast as the video plays.
    assert!(
        run.output.contains("50% done, about 3 min left\n"),
        "{}",
        run.output
    );
    assert!(run.output.contains("100% done\n"), "{}", run.output);
}

#[test]
fn a_taken_name_gets_a_number() {
    let bench = Bench::new("taken")
        .video("clip.mp4", Video::h264_aac(60))
        .file("clip - DaVinci Resolve.mov", "mine");
    symlink("nowhere", bench.path("clip - DaVinci Resolve (2).mov")).unwrap();
    let run = bench.run(&["before-editing", "clip.mp4"], "y\n");
    let new = "clip - DaVinci Resolve (3).mov";
    assert_eq!(run.new_files, [bench.path(new)]);
    assert!(run.output.split("[y/N]").all(|part| part.contains(new)));
}

#[test]
fn a_name_taken_during_the_conversion_is_not_overwritten() {
    let bench = Bench::new("taken-meanwhile")
        .video("clip.mp4", Video::h264_aac(60))
        .during_conversion("echo mine > 'clip - DaVinci Resolve.mov'");
    let run = bench.run(&["before-editing", "clip.mp4"], "y\n");
    let (first, second) = (
        bench.path("clip - DaVinci Resolve (2).mov"),
        bench.path("clip - DaVinci Resolve.mov"),
    );
    assert_eq!(fs::read_to_string(&second).unwrap(), "mine\n");
    assert_eq!(run.new_files, [first, second]);
    let done = run.output.lines().last().unwrap();
    assert!(done.contains("(2).mov"), "{done}");
}

#[test]
fn an_unfinished_file_of_before_is_not_overwritten() {
    let bench = Bench::new("unfinished-before")
        .video("clip.mp4", Video::h264_aac(60))
        .file("clip - DaVinci Resolve.mov.unfinished", "from before");
    // The run checks that it did not change.
    let run = bench.run(&["before-editing", "clip.mp4"], "y\n");
    let new = bench.path("clip - DaVinci Resolve.mov");
    assert_eq!(run.new_files, [new], "{}", run.errors);
}

#[test]
fn the_name_says_that_the_file_is_unfinished_until_the_end() {
    let bench = Bench::new("unfinished")
        .video("clip.mp4", Video::h264_aac(60))
        .during_conversion("for file in *; do echo \"$file\"; done > ../seen");
    bench.run(&["before-editing", "clip.mp4"], "y\n");
    assert_eq!(
        fs::read_to_string(bench.path("../seen")).unwrap(),
        "clip - DaVinci Resolve.mov.unfinished\nclip.mp4\n"
    );
}

#[test]
fn a_failure_leaves_nothing_and_says_why() {
    let bench = Bench::new("failure")
        .video("clip.mp4", Video::h264_aac(60))
        .ffmpeg_fails(
            "dnxhd",
            "[h264 @ 0x1] Invalid NAL unit\n\
             [out#0/mov @ 0x2] [x @ 0x3] Input/output error\n\
             [vf#0:0 @ 0x4] Terminating thread",
        );
    let run = bench.run(&["before-editing", "clip.mp4"], "y\n");
    assert_eq!(run.exit, 1);
    assert_eq!(run.new_files, [] as [PathBuf; 0]);
    let why = "ffmpeg stopped: Input/output error\n";
    assert!(run.errors.contains(why), "{}", run.errors);
    assert!(!run.output.contains("Done"), "{}", run.output);
}

/// As `ffmpeg` does with a download that stopped halfway: it reports no failure.
#[test]
fn a_video_converted_in_part_is_not_a_success() {
    let bench = Bench::new("in-part")
        .video("clip.mp4", Video::small(600))
        .during_conversion("seconds=300");
    let run = bench.run(&["before-editing", "clip.mp4"], "y\n");
    assert_eq!((run.exit, run.new_files.len()), (3, 1));
    let warning = "only the first 5:00 of 10:00";
    assert!(run.errors.contains(warning), "{}", run.errors);
}

#[test]
fn a_killed_ffmpeg_is_a_failure() {
    let bench = Bench::new("killed")
        .video("clip.mp4", Video::h264_aac(60))
        .during_conversion("kill -KILL $$");
    let run = bench.run(&["before-editing", "clip.mp4"], "y\n");
    assert_eq!((run.exit, run.new_files.len()), (1, 0));
}

#[test]
fn another_folder_can_be_given_when_this_one_is_protected() {
    let bench = Bench::new("protected").folder("card").folder("other");
    let bench = bench.video("card/clip.mp4", Video::h264_aac(60));
    let card = bench.path("card");
    fs::set_permissions(&card, Permissions::from_mode(0o555)).unwrap();

    let run = bench.run(&["before-editing", "card/clip.mp4"], "y\n");
    refused(&bench, &run, &["cannot write in ", "--folder"]);

    for folder in ["nowhere", "card/clip.mp4"] {
        let arguments = ["before-editing", "--folder", folder, "card/clip.mp4"];
        let run = bench.run(&arguments, "y\n");
        refused(&bench, &run, &["no folder ", folder]);
    }
    for arguments in [
        ["before-editing", "--folder", "other", "card/clip.mp4"],
        ["before-editing", "card/clip.mp4", "--folder", "other"],
    ] {
        let run = bench.run(&arguments, "y\n");
        assert_eq!(run.exit, 0, "{}", run.errors);
        assert_eq!(run.new_files.len(), 1);
        assert!(run.new_files[0].starts_with(bench.path("other")));
    }
    fs::set_permissions(&card, Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn says_what_to_install_when_a_tool_or_a_codec_is_missing() {
    let clip = || Video::h264_aac(60);
    let hevc = || clip().with("/streams/0/codec_name", "hevc");
    for (name, bench, video, expected) in [
        (
            "no-ffmpeg",
            (|bench| Bench::without_tool(bench, "ffmpeg")) as fn(Bench) -> Bench,
            clip(),
            "ffmpeg is not installed",
        ),
        (
            "no-ffprobe",
            |bench| bench.without_tool("ffprobe"),
            clip(),
            "ffprobe is not installed",
        ),
        // The ffmpeg of Fedora.
        (
            "no-h265",
            |bench| bench.without_codec("hevc"),
            hevc(),
            "cannot read H.265",
        ),
        (
            "no-aac",
            |bench| bench.without_codec("hevc").without_codec("aac"),
            clip(),
            "cannot read AAC",
        ),
        (
            "no-dnxhd",
            |bench| bench.without_codec("hevc").without_codec("dnxhd"),
            clip(),
            "cannot write DNxHR",
        ),
        (
            "no-pcm",
            |bench| bench.without_codec("hevc").without_codec("pcm_s16le"),
            clip(),
            "cannot write PCM",
        ),
    ] {
        let bench = bench(Bench::new(name)).video("clip.mp4", video);
        let run = bench.run(&["before-editing", "clip.mp4"], "y\n");
        let install = "sudo dnf install ffmpeg --allowerasing";
        refused(&bench, &run, &[expected, "RPM Fusion", install]);
    }
}

/// The one of RPM Fusion is already there, or would not do better.
#[test]
fn another_ffmpeg_is_not_advised_in_vain() {
    let clip = |codec: &str| Video::h264_aac(60).sounds(&[codec]);
    for (name, bench, video, expected) in [
        (
            "whole",
            Bench::new("whole-ffmpeg"),
            clip("ac4"),
            "cannot read ac4",
        ),
        (
            "fedora",
            Bench::new("fedora-apac").without_codec("hevc"),
            clip("apple_apac"),
            "cannot read APAC",
        ),
        (
            "odd",
            Bench::new("whole-without-dnxhd").without_codec("dnxhd"),
            clip("aac"),
            "cannot write DNxHR",
        ),
    ] {
        let run = bench
            .video("clip.mp4", video)
            .run(&["before-editing", "clip.mp4"], "");
        assert_eq!(run.exit, 1);
        assert!(run.errors.contains(expected), "{name}: {}", run.errors);
        assert!(!run.errors.contains("install"), "{name}: {}", run.errors);
    }
}

#[test]
fn a_file_that_is_not_a_video_is_refused_with_its_reason() {
    let clip = || Video::h264_aac(60);
    let cover = clip()
        .with("/streams/0/codec_name", "mjpeg")
        .with("/streams/0/disposition/attached_pic", 1);
    let picture = clip()
        .with("/format/duration", Value::Null)
        .shown_at([0.0].into_iter());
    let sound = clip().with("/streams/0/codec_type", "data");
    let bench = Bench::new("not-a-video")
        .folder("folder.mp4")
        .file("text.mp4", "Dear diary")
        .file("empty.mp4", "")
        .video("cover.mp3", cover)
        .video("picture.png", picture)
        .video("sound.mp4", sound)
        .video("secret.mp4", clip());
    let secret = bench.path("secret.mp4");
    fs::set_permissions(&secret, Permissions::from_mode(0o000)).unwrap();
    for (name, expected) in [
        ("absent.mp4", "There is no file"),
        ("folder.mp4", "not a file"),
        ("text.mp4", "Invalid data found"),
        ("empty.mp4", "not a video"),
        ("cover.mp3", "not a video"),
        ("picture.png", "not a video"),
        ("sound.mp4", "not a video"),
        ("secret.mp4", "Permission denied"),
    ] {
        let run = bench.run(&["before-editing", name], "y\n");
        refused(&bench, &run, &[name, expected]);
    }
}

#[test]
fn any_name_is_accepted() {
    let long = "é".repeat(125);
    let names = [
        "two words.mp4".as_bytes(),
        b"it's \"mine\".mp4",
        b"-clip.mp4",
        b"12:30.mp4",
        b"100%d.mp4",
        b"$(touch gone) `touch gone`.mp4",
        b"no extension",
        b"\xff not text.mp4",
        b"two\nlines \x1b[31m.mp4",
        long.as_bytes(),
    ];
    for (number, name) in names.into_iter().enumerate() {
        let name = OsStr::from_bytes(name);
        let bench = Bench::new(&format!("name-{number}")).video(name, Video::h264_aac(60));
        let run = bench.run(&[OsStr::new("before-editing"), name], "y\n");
        assert_eq!(run.exit, 0, "{name:?}: {}", run.errors);
        assert_eq!(run.new_files.len(), 1, "{name:?}");
        // A name must not act on the terminal.
        assert!(!run.output.contains('\x1b'), "{}", run.output);
    }
    let name = "--folder";
    let bench = Bench::new("name-option").video(name, Video::h264_aac(60));
    let run = bench.run(&["before-editing", "--", name], "y\n");
    assert_eq!(run.exit, 0, "{}", run.errors);
}

/// What OBS Studio leaves when the computer stops during a recording, or what a browser
/// records, without the rate of its images.
#[test]
fn a_video_that_does_not_give_its_duration_is_measured() {
    for rate in ["30/1", "1000/1"] {
        let video = Video::h264_aac(60)
            .image("h264", "matroska,webm")
            .with("/format/duration", Value::Null)
            .with("/streams/0/r_frame_rate", rate)
            .with("/streams/0/avg_frame_rate", rate)
            .shown_at((0..1800).map(|image| f64::from(image) / 30.0));
        let bench = Bench::new("no-duration").video("clip.mkv", video);
        let run = bench.run(&["before-editing", "clip.mkv"], "y\n");
        assert_eq!(run.exit, 0, "{}", run.errors);
        assert!(run.output.contains("1.7 GB"), "{}", run.output);
    }
}

#[test]
fn a_wrong_command_shows_how_to_use_it() {
    let bench = Bench::new("usage").video("clip.mp4", Video::h264_aac(60));
    for arguments in [
        &[][..],
        &["convert", "clip.mp4"],
        &["before-editing"],
        &["before-editing", "--folder"],
        &["before-editing", "--fast", "clip.mp4"],
    ] {
        let run = bench.run(arguments, "y\n");
        assert_eq!(run.exit, 2, "{arguments:?}");
        assert!(run.errors.contains("Usage: "), "{arguments:?}");
    }
    for arguments in [&["--help"][..], &["before-editing", "--help"]] {
        let run = bench.run(arguments, "");
        assert_eq!((run.exit, run.errors.as_str()), (0, ""));
        assert!(run.output.contains("Usage: "));
    }
}

/// `ffmpeg` only keeps the names that an iPhone gives if it is asked to. A file that it wrote so says
/// its date twice.
#[test]
fn keeps_the_place_and_the_model_that_an_iphone_writes() {
    let tags = serde_json::json!({
        "creation_time": "2026-08-15T09:30:00.000000Z;2026-08-15T09:30:00.000000Z",
        "com.apple.quicktime.location.ISO6709": "+48.8584+002.2945/",
        "com.apple.quicktime.model": "iPhone 17",
    });
    let bench = Bench::new("iphone").video("a.mov", Video::h264_aac(60).with("/format/tags", tags));
    bench.run(&["before-editing", "--yes", "a.mov"], "");
    bench.run(
        &["after-editing", "--yes", "--for", "copy,youtube", "a.mov"],
        "",
    );
    let conversions = bench.conversions();
    let [edited, shared, copy] = &conversions[..] else {
        panic!("{conversions:?}");
    };
    assert!(asks(edited, &["-movflags", "+use_metadata_tags"]));
    assert!(asks(copy, &["-movflags", "+faststart+use_metadata_tags"]));
    assert!(asks(shared, &["-movflags", "+faststart"]), "{shared:?}");
    for kept in [edited, copy] {
        let date = ["-metadata", "creation_time=2026-08-15T09:30:00.000000Z"];
        assert!(asks(kept, &date), "{kept:?}");
    }
}

#[test]
fn keeps_what_the_video_says_of_itself() {
    let filmed = "2026-08-15T09:30:00.000000Z";
    let tags = serde_json::json!({ "creation_time": filmed, "location": "+48.8584+002.2945/" });
    let bench = Bench::new("filmed")
        .video("clip.mp4", Video::h264_aac(60).with("/format/tags", tags))
        .video("undated.mp4", Video::h264_aac(60));
    bench.run(&["before-editing", "--yes", "clip.mp4", "undated.mp4"], "");

    let conversions = bench.conversions();
    let date = ["-metadata", &format!("creation_time={filmed}")];
    assert!(asks(&conversions[0], &date), "{conversions:?}");
    assert!(!conversions[1].iter().any(|word| word == "-metadata"));
    for conversion in &conversions {
        assert!(!conversion.iter().any(|word| word == "-map_metadata"));
        // Only for an iPhone: the other names would leave the place where players look for them.
        assert!(!conversion.iter().any(|word| word == "-movflags"));
    }
}
