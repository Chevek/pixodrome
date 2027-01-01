//! `pixodrome-converter after-editing` for a service that refuses a file over some size.

mod harness;

use std::ffi::OsString;

use harness::{Bench, Run, Video, asks};

/// What DaVinci Resolve exports: 1080p at 30 images per second, with a stereo sound.
fn montage(seconds: u64) -> Video {
    Video::h264_aac(seconds)
        .image("dnxhd", "mov")
        .with("/streams/0/pix_fmt", "yuv422p")
        .sounds(&["pcm_s16le"])
}

fn bench(name: &str, video: Video) -> Bench {
    Bench::new(&format!("limit-{name}")).video("a.mov", video)
}

/// Converts `a.mov` with these options, and gives what was said before the question too.
fn convert(bench: &Bench, options: &[&str]) -> (Run, String) {
    let run = bench.run(&[&["after-editing"], options, &["a.mov"]].concat(), "y\n");
    let before = run.output.split("[y/N]").next().unwrap().to_owned();
    (run, before)
}

fn says(text: &str, expected: &[&str]) {
    for expected in expected {
        assert!(text.contains(expected), "no {expected:?} in {text}");
    }
}

/// The number after this option of `ffmpeg`, such as `-maxrate`.
fn number(request: &[OsString], option: &str) -> f64 {
    let place = request.iter().position(|word| word == option).unwrap();
    let value = request[place + 1].to_str().unwrap();
    let (value, thousands) = match value.strip_suffix('k') {
        Some(value) => (value, 1000.0),
        None => (value, 1.0),
    };
    value.parse::<f64>().unwrap() * thousands
}

/// The largest file that these arguments allow, in bytes, without what the container adds: the
/// image cannot have more than its rate, and what its buffer contains at the start.
fn largest(request: &[OsString], seconds: f64) -> f64 {
    let image = number(request, "-maxrate") * seconds + number(request, "-bufsize");
    (image + number(request, "-b:a:0") * seconds) / 8.0
}

#[test]
fn the_quality_follows_from_the_duration_and_the_limit() {
    for (service, limit) in [("discord", 20e6), ("whatsapp", 64e6)] {
        for seconds in [10, 60, 180, 600] {
            let bench = bench(&format!("{service}-{seconds}"), montage(seconds));
            let (run, _) = convert(&bench, &["--for", service]);
            assert_eq!((run.exit, run.new_files.len()), (0, 1), "{}", run.errors);
            let largest = largest(&bench.conversions()[0], seconds as f64);
            assert!(largest < limit, "{service}, {seconds} s: {largest}");
            // A longer one uses all that it can.
            if seconds >= 180 {
                assert!(largest > limit * 0.9, "{service}, {seconds} s: {largest}");
            }
        }
    }
}

/// The height of the new image.
fn height(request: &[OsString]) -> u64 {
    let place = request.iter().position(|word| word == "-vf").unwrap();
    let filters = request[place + 1].to_str().unwrap();
    let size = filters.split("scale=").nth(1).unwrap();
    size.split([':', ',']).nth(1).unwrap().parse().unwrap()
}

#[test]
fn a_long_video_has_a_smaller_image() {
    let heights = [10, 60, 180, 600].map(|seconds| {
        let bench = bench(&format!("height-{seconds}"), montage(seconds));
        convert(&bench, &["--for", "discord"]);
        height(&bench.conversions()[0])
    });
    assert!(heights.is_sorted_by(|a, b| a >= b), "{heights:?}");
    assert_eq!(heights[0], 1080);
    assert!(heights[3] <= 360, "{heights:?}");
    // An upright one is reduced by its width.
    let upright = montage(600)
        .with("/streams/0/width", 1080)
        .with("/streams/0/height", 1920);
    let bench = bench("height-upright", upright);
    let (_, before) = convert(&bench, &["--for", "discord"]);
    assert!(height(&bench.conversions()[0]) >= 426, "{before}");
}

/// As the limit changes nothing for it.
#[test]
fn a_short_video_for_discord_can_also_be_shared_anywhere() {
    let bench = bench("short", montage(5));
    let (run, _) = convert(&bench, &["--for", "share-anywhere,discord"]);
    assert_eq!(
        run.new_files,
        [bench.path("a - Share Anywhere, Discord.mp4")]
    );
}

/// How long a video can be for a good image, as the command says it.
fn good_up_to(text: &str) -> u64 {
    let said = text.split("p to about ").nth(1).expect(text);
    let mut words = said.split([' ', ',']);
    let number: u64 = words.next().unwrap().parse().unwrap();
    match words.next().unwrap() {
        "s" => number,
        "min" => number * 60,
        "h" => number * 3600,
        unit => panic!("{unit} in {text}"),
    }
}

#[test]
fn a_bad_result_is_said_before_the_question_with_a_reasonable_duration() {
    for (service, limit, seconds) in [("discord", "20 MB", 600), ("whatsapp", "64 MB", 1800)] {
        let long = bench(&format!("bad-{service}"), montage(seconds));
        let (run, before) = convert(&long, &["--for", service]);
        says(&before, &["Warning: the image will look bad for ", limit]);
        // The user can go on.
        assert_eq!((run.exit, run.new_files.len()), (0, 1), "{}", run.errors);

        let good = good_up_to(&before);
        assert!((60..seconds).contains(&good), "{good}");
        let warned = |seconds: u64| {
            let bench = bench(&format!("good-{service}-{seconds}"), montage(seconds));
            convert(&bench, &["--for", service]).1.contains("Warning")
        };
        assert!(!warned(good), "{good}");
        // Rounded down to a minute.
        assert!(warned(good + 61), "{good}");
    }
}

/// The film that the maintainer judged, in a wide image: ticket 255.
#[test]
fn the_warning_agrees_with_what_was_seen() {
    for (service, minutes, bad) in [
        ("discord", 1, false),
        ("discord", 6, true),
        ("discord", 10, true),
        ("whatsapp", 1, false),
        ("whatsapp", 3, false),
        ("whatsapp", 6, false),
        ("whatsapp", 10, true),
    ] {
        let film = montage(minutes * 60).with("/streams/0/height", 800);
        let bench = bench(&format!("seen-{service}-{minutes}"), film);
        let (_, before) = convert(&bench, &["--for", service]);
        assert_eq!(before.contains("Warning"), bad, "{minutes} min: {before}");
    }
}

#[test]
fn what_cannot_be_under_the_limit_is_refused_before_the_start() {
    let bench = bench("impossible", montage(4 * 3600));
    let (run, _) = convert(&bench, &["--for", "discord"]);
    assert_eq!((run.exit, run.new_files.len()), (1, 0));
    assert!(!run.output.contains("[y/N]"), "{}", run.output);
    says(
        &run.errors,
        &[
            "a.mov cannot be converted for Discord: it is too long for 20 MB, even with the \
             lowest quality.",
            "--limit discord=",
        ],
    );
    assert!(good_up_to(&run.errors) > 0);
}

#[test]
fn the_limit_is_shown_with_its_date_and_can_be_changed() {
    let bench = bench("changed", montage(300));
    let (_, before) = convert(&bench, &["--for", "discord,whatsapp"]);
    says(
        &before,
        &[
            "Limit of Discord: 20 MB, as its site said on 20",
            "Limit of WhatsApp: 64 MB, as its site said on 20",
            "--limit discord=SIZE\n",
        ],
    );
    let usual = largest(&bench.conversions()[1], 300.0);

    // 1 MB is a million bytes, and 1 MiB is 1024 × 1024 bytes: each means what it says.
    for (given, bytes, said) in [
        ("50MB", 50_000_000.0, "50 MB"),
        ("50 mb", 50_000_000.0, "50 MB"),
        ("50MiB", 52_428_800.0, "52 MB"),
        ("0.5GB", 500_000_000.0, "500 MB"),
    ] {
        let given = format!("discord={given}");
        let bench = self::bench("changed-to", montage(300));
        let (run, before) = convert(&bench, &["--for", "discord", "--limit", &given]);
        says(
            &before,
            &[&format!("Limit of Discord: {said}, as you asked\n")],
        );
        let largest = largest(&bench.conversions()[0], 300.0);
        assert!(
            largest < bytes && largest > usual * 2.0,
            "{given}: {largest}"
        );
        assert!(!before.contains("Warning"), "{}", run.output);
    }
}

#[test]
fn a_wrong_limit_is_explained() {
    let bench = bench("wrong", montage(600));
    for (options, expected) in [
        (
            &["--for", "discord", "--limit", "50MB"][..],
            "Write a limit as discord=50MB, not 50MB.",
        ),
        (
            &["--for", "discord", "--limit", "discord=50"],
            "Write a size as 50MB, 50MiB or 1GB, not 50.",
        ),
        (
            &["--for", "discord", "--limit", "discord=0MB"],
            "A limit under 1.0 MB is too small for a video.",
        ),
        (
            &["--for", "discord", "--limit", "youtube=50MB"],
            "YouTube has no limit here. Those that have one: whatsapp, discord.",
        ),
        (
            &["--for", "whatsapp", "--limit", "discord=50MB"],
            "--limit discord only serves with --for discord.",
        ),
        (
            &["--for", "discord", "--limit", "myspace=50MB"],
            "Unknown use: myspace.",
        ),
    ] {
        let (run, _) = convert(&bench, options);
        assert_eq!((run.exit, run.new_files.len()), (2, 0), "{options:?}");
        says(&run.errors, &[expected]);
    }
    let before = ["before-editing", "--limit", "discord=50MB", "a.mov"];
    let run = bench.run(&before, "y\n");
    assert_eq!(run.exit, 2);
    says(&run.errors, &["--limit is only for after-editing."]);
}

/// `ffmpeg` writes so many bytes the first time, then so many.
fn writing(bench: Bench, first: u64, then: u64) -> Bench {
    bench.during_conversion(&format!(
        "[[ $output == *Discord* ]] || return 0
        bytes={then}; [[ -e ../again ]] || bytes={first}; touch ../again"
    ))
}

#[test]
fn a_file_over_the_limit_is_made_again_once_smaller() {
    let bench = writing(bench("again", montage(180)), 21_000_000, 19_000_000);
    let (run, _) = convert(&bench, &["--for", "discord,youtube"]);
    assert_eq!((run.exit, run.new_files.len()), (0, 2), "{}", run.errors);
    says(
        &run.output,
        &[
            "File 2 of 2: a.mov, for Discord\n",
            "The new file is over the limit of 20 MB: it is made again, smaller.\n",
            "a - Discord.mp4 (19 MB)\n",
        ],
    );
    let [_, first, second] = &bench.conversions()[..] else {
        panic!("three conversions");
    };
    let (first, second) = (
        [number(first, "-maxrate"), height(first) as f64],
        [number(second, "-maxrate"), height(second) as f64],
    );
    assert!(second[0] < first[0] && second[1] < first[1], "{second:?}");
}

#[test]
fn a_file_still_over_the_limit_is_a_clear_failure() {
    let bench = writing(bench("twice", montage(180)), 30_000_000, 21_000_000);
    let (run, _) = convert(&bench, &["--for", "discord"]);
    assert_eq!((run.exit, run.new_files.len()), (1, 0));
    assert_eq!(bench.conversions().len(), 2);
    says(
        &run.errors,
        &[
            "a.mov was not converted for Discord: the new file is still over the limit of \
             20 MB\nNothing is left",
        ],
    );
}

#[test]
fn a_stop_during_the_second_try_leaves_nothing() {
    let bench = bench("stop", montage(180)).during_conversion(
        "bytes=21000000; [[ -e ../again ]] || { touch ../again; return 0; }
        echo $$ > ../waiting
        kill -STOP $$",
    );
    let mut running = bench.start(&["after-editing", "--yes", "--for", "discord", "a.mov"], "");
    running.wait_for("waiting");
    running.signal("INT");
    let run = running.end();
    assert_eq!((run.exit, run.new_files.len()), (1, 0));
    says(
        &run.errors,
        &["a.mov was not converted for Discord: you stopped.\n"],
    );
}

/// Converting it again would only lose quality.
#[test]
fn a_video_that_already_suits_is_copied() {
    let ready = |profile: &str| Video::h264_aac(600).with("/streams/0/profile", profile);
    let bench = bench("copied", ready("High"));
    let (run, before) = convert(&bench, &["--for", "discord"]);
    assert_eq!((run.exit, run.new_files.len()), (0, 1), "{}", run.errors);
    says(
        &before,
        &[
            "Image: H.264, copied as it is\n",
            "Sound: AAC, copied as it is\n",
        ],
    );
    assert!(!before.contains("Warning"), "{before}");
    let request = &bench.conversions()[0];
    assert!(asks(request, &["-c:v", "copy"]), "{request:?}");
    assert!(asks(request, &["-c:a:0", "copy"]), "{request:?}");

    let image = |name: &str, video: Video, service: &str| {
        let bench = self::bench(&format!("copied-{name}"), video);
        convert(&bench, &["--for", service]);
        let request = bench.conversions().remove(0);
        let place = request.iter().position(|word| word == "-c:v").unwrap();
        request[place + 1].to_str().unwrap().to_owned()
    };
    let small = |profile| {
        let video = ready(profile).with("/streams/0/width", 1280);
        video.with("/streams/0/height", 720)
    };
    assert_eq!(
        image("other-sound", ready("Main").sounds(&["opus"]), "discord"),
        "copy"
    );
    // WhatsApp on Android does not read all of H.264.
    assert_eq!(
        image("simple", small("Constrained Baseline"), "whatsapp"),
        "copy"
    );
    assert_eq!(image("high", small("High"), "whatsapp"), "libx264");
    assert_eq!(
        image("large", ready("Constrained Baseline"), "whatsapp"),
        "libx264"
    );
    // 10 bits.
    assert_eq!(image("deep", ready("High 10"), "discord"), "libx264");
}

/// A camera can write in the image itself when and where it was filmed.
#[test]
fn a_copied_image_says_nothing_of_itself_or_is_converted() {
    let ready = || Video::h264_aac(600).with("/streams/0/profile", "High");
    for (name, video, encoder) in [
        ("plain", ready(), "copy"),
        // Without these messages, nobody could start this one from its middle.
        ("messages", ready().relies_on_messages(), "libx264"),
    ] {
        let bench = bench(&format!("hidden-{name}"), video);
        convert(&bench, &["--for", "discord"]);
        let request = &bench.conversions()[0];
        assert!(asks(request, &["-c:v", encoder]), "{request:?}");
        let removed = ["-bsf:v", "filter_units=remove_types=6"];
        assert_eq!(asks(request, &removed), encoder == "copy", "{request:?}");
    }
}

#[test]
fn a_video_that_is_already_small_is_not_reduced() {
    let calm = Video::h264_aac(600)
        .image("hevc", "mov")
        .with("/streams/0/bit_rate", "90000");
    let bench = bench("calm", calm);
    let (_, before) = convert(&bench, &["--for", "discord"]);
    assert_eq!(height(&bench.conversions()[0]), 1080);
    assert!(!before.contains("Warning"), "{before}");
}
