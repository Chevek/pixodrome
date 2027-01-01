//! `pixodrome-converter after-editing` with the graphics card: only if its driver has just accepted
//! this very image, and never at the price of a video.

mod harness;

use std::ffi::OsString;

use harness::{AMD, Bench, Card, INTEL, NVIDIA, Run, SMALL_AMD, Video, asks};
use serde_json::{Value, json};

/// What a card of AMD writes with the driver that Pixodrome installs.
const ALL: [&str; 3] = ["h264_vaapi ok", "hevc_vaapi ok", "av1_vaapi ok"];

/// What DaVinci Resolve exports: 1080p at 30 images per second, with a stereo sound.
fn montage() -> Video {
    Video::h264_aac(60)
        .image("dnxhd", "mov")
        .with("/streams/0/pix_fmt", "yuv422p")
        .sounds(&["pcm_s16le"])
}

fn hdr() -> Video {
    montage()
        .with("/streams/0/pix_fmt", "yuv422p10le")
        .with("/streams/0/color_space", "bt2020nc")
        .with("/streams/0/color_primaries", "bt2020")
        .with("/streams/0/color_transfer", "smpte2084")
}

fn bench(name: &str) -> Bench {
    Bench::new(&format!("card-{name}")).video("a.mov", montage())
}

fn convert(bench: &Bench, options: &[&str]) -> Run {
    bench.run(&[&["after-editing"], options, &["a.mov"]].concat(), "y\n")
}

/// What `a.mov` becomes, by these encoders.
fn encoders(bench: &Bench, options: &[&str]) -> Vec<String> {
    let before = bench.conversions().len();
    let run = convert(bench, options);
    assert_eq!((run.exit, run.errors.as_str()), (0, ""), "{}", run.output);
    bench.conversions()[before..]
        .iter()
        .map(|request| encoder(request))
        .collect()
}

fn encoder(request: &[OsString]) -> String {
    value(request, "-c:v").unwrap()
}

fn value(request: &[OsString], option: &str) -> Option<String> {
    let place = request.iter().position(|word| word == option)?;
    request[place + 1].to_str().map(str::to_owned)
}

fn says(text: &str, expected: &[&str]) {
    for expected in expected {
        assert!(text.contains(expected), "no {expected:?} in {text}");
    }
}

fn events(run: &Run) -> Vec<Value> {
    let lines = run.output.lines();
    lines
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

#[test]
fn a_card_whose_driver_accepts_converts_the_video() {
    let bench = bench("works").card(&AMD, &ALL);
    let run = convert(&bench, &[]);
    assert_eq!((run.exit, run.errors.as_str()), (0, ""));
    assert_eq!(run.new_files, [bench.path("a - Share Anywhere.mp4")]);
    let (before, _) = run.output.split_once("[y/N]").unwrap();
    says(before, &["Converted by the AMD graphics card\n"]);
    let [request] = &bench.conversions()[..] else {
        panic!("one conversion");
    };
    assert_eq!(encoder(request), "h264_vaapi");
    // What an old television reads at most, as with the processor.
    assert!(asks(request, &["-maxrate", "20000000"]), "{request:?}");
    // The real driver writes other headers than those that ffmpeg gives to the file by itself.
    assert!(asks(request, &["-bsf:v", "extract_extradata"]));
    // It was asked with the same settings, for one image of this size, which is not kept.
    let [question] = &bench.questions()[..] else {
        panic!("one question");
    };
    assert_eq!(value(question, "-i").unwrap(), "color=size=1920x1080");
    assert!(asks(question, &["-frames:v", "1"]));
    assert!(asks(question, &["-f", "null", "-"]));
    assert_eq!(value(question, "-vf").unwrap(), "format=nv12,hwupload");
    for option in ["-c:v", "-qmin", "-maxrate"] {
        assert_eq!(value(question, option), value(request, option), "{option}");
    }
}

#[test]
fn the_uses_where_the_image_matters_more_than_the_time_stay_on_the_processor() {
    for (usage, encoder) in [
        ("whatsapp", "libx264"),
        ("discord", "libx264"),
        ("copy", "libx265"),
        // One file for both: the processor suits them all.
        ("tiktok-instagram,discord", "libx264"),
    ] {
        // So short that the limit of a service changes nothing.
        let short = montage().with("/format/duration", "5.000000");
        let bench = Bench::new(&format!("card-kept-{usage}"))
            .video("a.mov", short)
            .card(&AMD, &ALL);
        assert_eq!(encoders(&bench, &["--for", usage]), [encoder]);
        assert!(bench.questions().is_empty());
        // Unless the user chooses: nothing else changes, such as the limit.
        let by_card = encoder
            .replace("libx264", "h264_vaapi")
            .replace("libx265", "hevc_vaapi");
        let asked = ["--for", usage, "--with", "card"];
        assert_eq!(encoders(&bench, &asked), [by_card]);
    }
}

#[test]
fn the_user_can_keep_the_processor() {
    let bench = bench("processor").card(&AMD, &ALL);
    let run = convert(&bench, &["--with", "processor"]);
    says(&run.output, &["Converted by the processor\n"]);
    assert_eq!(encoder(&bench.conversions()[0]), "libx264");
    assert!(bench.questions().is_empty());
}

#[test]
fn a_card_still_obeys_the_limit_of_a_service() {
    let bench = Bench::new("card-limit")
        .video("a.mov", montage().with("/format/duration", "600.000000"))
        .card(&AMD, &ALL);
    let most = |options: &[&str]| {
        encoders(&bench, options);
        let request = bench.conversions().pop().unwrap();
        (value(&request, "-maxrate"), value(&request, "-b:v"))
    };
    let (by_processor, _) = most(&["--for", "discord"]);
    let (by_card, aim) = most(&["--for", "discord", "--with", "card"]);
    assert!(by_processor.is_some());
    assert_eq!(by_card, by_processor);
    assert_eq!(aim, by_processor);
}

#[test]
fn a_driver_that_never_answers_is_not_waited_for() {
    let bench = bench("blocked")
        .patience("0.5")
        .card(&AMD, &["h264_vaapi blocked"]);
    assert_eq!(encoders(&bench, &[]), ["libx264"]);
}

/// The driver of Fedora, without the patented formats: it only writes AV1.
#[test]
fn the_processor_writes_what_the_driver_of_the_card_does_not() {
    let small = montage()
        .with("/streams/0/width", 1280)
        .with("/streams/0/height", 720);
    let bench = Bench::new("card-fedora")
        .video("a.mov", small)
        .card(&AMD, &["av1_vaapi ok"]);
    let formats = ["--format", "h264,h265,av1"];
    let found = encoders(&bench, &formats);
    assert_eq!(found, ["libx264", "libx265", "av1_vaapi"]);
}

#[test]
fn a_card_that_loses_the_colours_of_hdr_is_not_used_for_it() {
    for (how, encoder) in [("ok", "hevc_vaapi"), ("8-bit", "libx265")] {
        let bench = Bench::new(&format!("card-hdr-{how}"))
            .video("a.mov", hdr())
            .card(&AMD, &[&format!("hevc_vaapi {how}")]);
        assert_eq!(encoders(&bench, &["--format", "h265-10-bit"]), [encoder]);
        let request = bench.conversions().pop().unwrap();
        let sent = value(&request, "-vf").unwrap_or_default();
        assert_eq!(
            sent.ends_with("format=p010,hwupload"),
            how == "ok",
            "{sent}"
        );
    }
}

#[test]
fn each_maker_has_its_own_way() {
    let nvenc = ["h264_nvenc ok"];
    for (name, card, writes, encoder, said) in [
        ("amd", &AMD, &ALL[..], "h264_vaapi", "AMD"),
        ("intel", &INTEL, &ALL[..], "h264_vaapi", "Intel"),
        ("nvidia", &NVIDIA, &nvenc[..], "h264_nvenc", "NVIDIA"),
    ] {
        let bench = bench(&format!("maker-{name}")).card(card, writes);
        let run = convert(&bench, &[]);
        says(
            &run.output,
            &[&format!("Converted by the {said} graphics card\n")],
        );
        assert_eq!(encoder, self::encoder(&bench.conversions()[0]));
    }
}

/// The device that did it, or "nvidia".
fn device(bench: &Bench) -> String {
    let request = bench.conversions().pop().unwrap();
    match value(&request, "-init_hw_device") {
        Some(device) => device.replace("vaapi=card:/dev/dri/", ""),
        None => encoder(&request).replace("h264_nvenc", "nvidia"),
    }
}

#[test]
fn the_most_powerful_card_that_works_is_used_whatever_its_number() {
    let numbered = |card: &Card, device| Card { device, ..*card };
    for (name, big, small) in [("one", 128, 129), ("two", 129, 128)] {
        let (big, small) = (numbered(&AMD, big), numbered(&SMALL_AMD, small));
        let both = bench(&format!("both-{name}"))
            .card(&big, &ALL)
            .card(&small, &ALL);
        convert(&both, &[]);
        assert_eq!(device(&both), format!("renderD{}", big.device));

        let second = bench(&format!("second-{name}"))
            .card(&big, &["av1_vaapi ok"])
            .card(&small, &ALL);
        convert(&second, &[]);
        assert_eq!(device(&second), format!("renderD{}", small.device));
    }
    let arc = Card {
        driver: "xe",
        address: "0000:04:00.0",
        ..numbered(&INTEL, 129)
    };
    let intel = bench("intel-both").card(&INTEL, &ALL).card(&arc, &ALL);
    convert(&intel, &[]);
    assert_eq!(device(&intel), "renderD129");
    let laptop = bench("laptop")
        .card(&INTEL, &ALL)
        .card(&NVIDIA, &["h264_nvenc ok"]);
    convert(&laptop, &[]);
    assert_eq!(device(&laptop), "nvidia");
}

/// The same question is asked once, but again at the next launch: the driver can change.
#[test]
fn the_driver_is_asked_at_each_launch_for_each_size() {
    let small = montage()
        .with("/streams/0/width", 1280)
        .with("/streams/0/height", 720);
    let bench = bench("sizes")
        .video("b.mov", small)
        .video("c.mov", montage())
        .card(&AMD, &ALL);
    for questions in [2, 4] {
        let run = bench.run(&["after-editing", "--yes", "a.mov", "b.mov", "c.mov"], "");
        assert_eq!(run.exit, 0, "{}", run.errors);
        assert_eq!(bench.questions().len(), questions);
    }
}

/// Measured on a real one: it adds black lines to the other sizes, and says nothing.
#[test]
fn a_card_of_amd_writes_av1_only_in_whole_blocks() {
    for (width, height, by_card) in [
        (1920, 1080, false),
        (720, 1280, false),
        (1280, 720, true),
        (3840, 2160, true),
    ] {
        let video = montage()
            .with("/streams/0/width", width)
            .with("/streams/0/height", height);
        for (card, writes, encoder) in [
            (&AMD, "av1_vaapi ok", "av1_vaapi"),
            (&NVIDIA, "av1_nvenc ok", "av1_nvenc"),
        ] {
            let bench = Bench::new(&format!("card-av1-{encoder}-{width}"))
                .video("a.mov", video.clone())
                .card(card, &[writes]);
            let expected = match by_card || card.driver == "nvidia" {
                true => encoder,
                false => "libsvtav1",
            };
            assert_eq!(encoders(&bench, &["--format", "av1"]), [expected]);
        }
    }
}

#[test]
fn a_card_that_the_user_wants_in_vain_is_said_before_the_question() {
    for (name, format) in [("none", "h264"), ("vp9", "vp9")] {
        let bench = bench(&format!("vain-{name}"));
        let bench = match name {
            "none" => bench,
            _ => bench.card(&AMD, &ALL),
        };
        let run = convert(&bench, &["--format", format, "--with", "card"]);
        assert_eq!((run.exit, run.errors.as_str()), (0, ""));
        let (before, _) = run.output.split_once("[y/N]").unwrap();
        says(
            before,
            &["Converted by the processor: no graphics card here can write this\n"],
        );
    }
}

#[test]
fn the_choice_must_be_written_correctly() {
    for (arguments, said) in [
        (&["after-editing", "--with"][..], "after --with"),
        (&["after-editing", "--with", "gpu", "a.mov"], "after --with"),
        (
            &["before-editing", "--with", "card", "a.mov"],
            "only for after-editing",
        ),
        (
            &["after-editing", "--with", "card", "--read-twice", "a.mov"],
            "--read-twice or --with card",
        ),
    ] {
        let run = bench("usage").run(arguments, "");
        assert_eq!(run.exit, 2);
        says(&run.errors, &[said]);
    }
}

#[test]
fn a_program_learns_who_converts_each_file() {
    let bench = bench("json").card(&AMD, &["h264_vaapi ok"]);
    let options = ["--json", "--format", "h264,h265", "--with", "card"];
    let run = convert(&bench, &options);
    let events = events(&run);
    let files = events[0]["videos"][0]["files"].as_array().unwrap();
    let about = |file: &Value| json!([file["encoder"], file["card"], file["card_missing"],]);
    assert_eq!(events[0]["with"], "card");
    assert_eq!(
        about(&files[0]),
        json!(["h264_vaapi", { "maker": "amd", "address": "0000:03:00.0" }, false])
    );
    assert_eq!(about(&files[1]), json!(["libx265", null, true]));
}

/// As when its driver stops during a game.
fn broken_on_the_way(name: &str) -> Bench {
    bench(name)
        .video("b.mov", montage())
        .card(&AMD, &ALL)
        .ffmpeg_fails("h264_vaapi", "[h264_vaapi @ 0x55d0] Failed to sync surface")
}

#[test]
fn the_processor_starts_again_when_the_card_fails_on_the_way() {
    let bench = broken_on_the_way("way");
    let run = bench.run(&["after-editing", "--yes", "a.mov", "b.mov"], "");
    // Nothing is missing.
    assert_eq!(run.exit, 0, "{}", run.errors);
    let new = ["a", "b"].map(|name| bench.path(format!("{name} - Share Anywhere.mp4")));
    assert_eq!(run.new_files, new);
    // The card is not asked again for the others.
    let encoders: Vec<_> = bench
        .conversions()
        .iter()
        .map(|request| encoder(request))
        .collect();
    assert_eq!(encoders, ["h264_vaapi", "libx264", "libx264"]);
    says(
        &run.output,
        &["The graphics card failed: the processor starts this file again.\n"],
    );
    let (_, report) = run.output.split_once("Done: ").unwrap();
    says(
        report,
        &["The processor converted it, as the graphics card failed: Failed to sync surface\n"],
    );
}

/// The card is only to blame for what the processor then does.
#[test]
fn a_damaged_video_does_not_take_the_card_from_the_next_ones() {
    let bench = bench("damaged")
        .video("b.mov", montage())
        .card(&AMD, &ALL)
        .ffmpeg_fails("file:a.mov", "No such luck");
    let run = bench.run(&["after-editing", "--yes", "a.mov", "b.mov"], "");
    assert_eq!((run.exit, run.new_files.len()), (3, 1), "{}", run.errors);
    let conversions = bench.conversions();
    let encoders: Vec<_> = conversions.iter().map(|request| encoder(request)).collect();
    assert_eq!(encoders, ["h264_vaapi", "libx264", "h264_vaapi"]);
    let (_, report) = run.output.split_once("Done: ").unwrap();
    assert!(!report.contains("graphics card"), "{report}");
}

#[test]
fn a_program_learns_that_the_card_failed() {
    let bench = broken_on_the_way("way-json");
    let run = bench.run(&["after-editing", "--yes", "--json", "a.mov"], "");
    let events = events(&run);
    let failed = json!({ "code": "ffmpeg-failed", "detail": "Failed to sync surface" });
    let of = |kind: &str| events.iter().find(|event| event["event"] == kind).unwrap();
    assert_eq!(
        *of("card-failed"),
        json!({
            "event": "card-failed",
            "position": 1,
            "uses": ["share-anywhere"],
            "reason": failed,
        })
    );
    // The whole work is longer than announced: it is not finished before its end.
    let shares = events.iter().filter(|event| event["event"] == "progress");
    let shares: Vec<_> = shares
        .map(|event| event["all_share"].as_f64().unwrap())
        .collect();
    assert!(shares.is_sorted(), "{shares:?}");
    let [.., half, end] = shares[..] else {
        panic!("{shares:?}");
    };
    assert!(half < 1.0 && end == 1.0, "{shares:?}");
    let result = &of("report")["videos"][0]["files"][0];
    assert_eq!(result["outcome"], "done");
    assert_eq!(result["card_failed"], failed);
}

#[test]
fn a_card_that_does_nothing_any_more_is_replaced() {
    let bench = bench("frozen")
        .patience("0.5")
        .card(&AMD, &ALL)
        .during_conversion("has h264_vaapi \"$@\" && kill -STOP $$ || true");
    assert_eq!(encoders(&bench, &[]), ["h264_vaapi", "libx264"]);
}

#[test]
fn a_card_that_does_not_obey_a_limit_is_replaced() {
    let bench = bench("disobeys")
        .card(&AMD, &ALL)
        .during_conversion("if has h264_vaapi \"$@\"; then bytes=30000000; else bytes=1000; fi");
    let options = ["--for", "discord", "--with", "card"];
    let found = encoders(&bench, &options);
    // Smaller, then by what has the last word.
    assert_eq!(found, ["h264_vaapi", "h264_vaapi", "libx264"]);
    let run = convert(&bench, &options);
    let said = "the graphics card could not stay under the limit of 20 MB";
    let (during, report) = run.output.split_once("Done: ").unwrap();
    says(
        during,
        &["The graphics card could not stay under the limit"],
    );
    // This file is under it, and the card did not fail.
    says(report, &[&format!("The processor converted it: {said}.\n")]);
    assert!(!run.output.contains("failed"), "{}", run.output);
}

/// Its own memory, which has nothing to do with that of the computer.
#[test]
fn a_card_without_enough_memory_is_replaced() {
    let bench = bench("memory").card(&AMD, &ALL).ffmpeg_fails(
        "h264_vaapi",
        "[h264_vaapi @ 0x55d0] Failed to map: Cannot allocate memory",
    );
    assert_eq!(encoders(&bench, &[]), ["h264_vaapi", "libx264"]);
}

/// The processor would fail as well.
#[test]
fn a_full_disk_is_not_the_fault_of_the_card() {
    let bench = bench("full").card(&AMD, &ALL).ffmpeg_fails(
        "h264_vaapi",
        "[out#0/mp4 @ 0x55d0] Error writing trailer: No space left on device",
    );
    let run = convert(&bench, &[]);
    assert_eq!(run.exit, 1);
    says(&run.errors, &["the disk is full"]);
    assert_eq!(bench.conversions().len(), 1);
}

/// Each card has its own limit. Only a copy to keep is never reduced.
#[test]
fn an_image_too_large_for_the_card_goes_to_the_processor() {
    for (width, encoder) in [(4096, "hevc_vaapi"), (8192, "libx265")] {
        let large = montage()
            .with("/streams/0/width", width)
            .with("/streams/0/height", 2160);
        let bench = Bench::new(&format!("card-large-{width}"))
            .video("a.mov", large)
            .card(&AMD, &["hevc_vaapi small"]);
        let run = convert(&bench, &["--for", "copy", "--with", "card"]);
        assert_eq!((run.exit, run.errors.as_str()), (0, ""));
        assert_eq!(self::encoder(&bench.conversions()[0]), encoder);
        let said = run.output.contains("no graphics card here can write this");
        assert_eq!(said, encoder == "libx265", "{}", run.output);
    }
}
