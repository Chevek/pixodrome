//! `pixodrome-converter --json`, described in `docs/convertisseur-json.md`.

mod harness;

use harness::{Bench, Run, Video};
use serde_json::{Value, json};

fn events(run: &Run) -> Vec<Value> {
    let lines = run.output.lines();
    lines
        .map(|line| serde_json::from_str(line).expect(line))
        .collect()
}

fn named<'a>(events: &'a [Value], name: &str) -> Vec<&'a Value> {
    events.iter().filter(|e| e["event"] == name).collect()
}

fn bench(name: &str) -> Bench {
    Bench::new(name)
        .video("a.mp4", Video::small(600))
        .video("b.mp4", Video::small(600))
        .file("notes.txt", "Dear diary")
}

#[test]
fn gives_the_decision_the_progress_and_the_report() {
    let bench = bench("json")
        .ffmpeg_fails("file:b.mp4", "No such luck")
        .file("a - DaVinci Resolve.mov.unfinished", "from before");
    let videos = ["a.mp4", "notes.txt", "b.mp4", "absent.mp4"];
    let arguments = [&["before-editing", "--json", "--yes"][..], &videos].concat();
    let run = bench.run(&arguments, "");
    assert_eq!((run.exit, run.errors.as_str()), (3, ""));
    let events = events(&run);

    let place = |name: &str| bench.path(name).to_str().unwrap().to_owned();
    let (new_a, new_b) = (
        place("a - DaVinci Resolve.mov"),
        place("b - DaVinci Resolve.mov"),
    );
    let size = 705_024_000_u64;
    let decided = &events[0];
    assert_eq!(decided["event"], "decided");
    assert_eq!(
        (&decided["format"], &decided["lighter"]),
        (&json!(1), &json!(false))
    );
    let file = |file: &str| {
        json!({
            "format": "dnxhr-hq",
            "codec": "h264",
            "image_reason": "codec",
            "made_regular": false,
            "transparency_lost": false,
            "sounds": [{ "number": 1, "codec": "aac", "encoder": "pcm_s16le" }],
            "file": file,
            "size": size,
            "size_varies": false,
            "other_size": 483_840_000_u64,
        })
    };
    let not_a_video = json!({
        "code": "not-a-video",
        "detail": "Invalid data found when processing input",
    });
    let missing = json!({ "code": "file-missing" });
    assert_eq!(
        decided["videos"],
        json!([
            { "video": "a.mp4", "files": [file(&new_a)], "left_out": [] },
            { "video": "notes.txt", "skipped": not_a_video },
            { "video": "b.mp4", "files": [file(&new_b)], "left_out": [] },
            { "video": "absent.mp4", "skipped": missing },
        ])
    );
    let disk = &decided["disks"][0];
    assert_eq!(disk["needed"], 2 * size);
    assert!(disk["free"].as_u64().unwrap() > 2 * size, "{disk}");
    assert_eq!(
        decided["unfinished"],
        json!([place("a - DaVinci Resolve.mov.unfinished")])
    );

    assert_eq!(
        named(&events, "file-started"),
        [
            &json!({ "event": "file-started", "position": 1, "video": "a.mp4", "file": new_a }),
            &json!({ "event": "file-started", "position": 3, "video": "b.mp4", "file": new_b }),
        ]
    );
    assert_eq!(
        named(&events, "progress")[0],
        &json!({
            "event": "progress",
            "position": 1,
            "share": 0.5,
            "seconds_left": 150,
            "all_share": 0.25,
            "all_seconds_left": 450,
        })
    );

    let done = json!({ "format": "dnxhr-hq", "outcome": "done", "file": new_a, "size": 16 });
    let failed = json!({
        "format": "dnxhr-hq",
        "outcome": "failed",
        "reason": { "code": "ffmpeg-failed", "detail": "No such luck" },
    });
    let finished = named(&events, "file-finished");
    assert_eq!(finished[0]["result"], done);
    assert_eq!(finished[1]["result"], failed);
    assert_eq!(
        events.last().unwrap(),
        &json!({
            "event": "report",
            "completion": "partial",
            "videos": [
                { "video": "a.mp4", "files": [done] },
                { "video": "notes.txt", "skipped": not_a_video },
                { "video": "b.mp4", "files": [failed] },
                { "video": "absent.mp4", "skipped": missing },
            ],
        })
    );
}

/// As a person does: only a clear yes converts.
#[test]
fn without_the_option_a_program_answers_the_question() {
    let bench = bench("json-question");
    let arguments = ["before-editing", "--json", "a.mp4"];
    let run = bench.run(&arguments, "");
    assert_eq!((run.exit, run.new_files.len()), (1, 0));
    assert_eq!(
        events(&run).last().unwrap(),
        &json!({ "event": "declined" })
    );

    let run = bench.run(&arguments, "y\n");
    assert_eq!((run.exit, run.new_files.len()), (0, 1));
    assert_eq!(events(&run).last().unwrap()["completion"], "whole");
}

#[test]
fn says_with_a_code_what_prevents_everything() {
    let arguments = ["before-editing", "--json", "--yes", "a.mp4"];
    let run = bench("json-tool")
        .without_tool("ffmpeg")
        .run(&arguments, "");
    assert_eq!(run.exit, 1);
    let reason = json!({ "code": "tool-missing", "program": "ffmpeg" });
    assert_eq!(
        events(&run),
        [json!({ "event": "refused", "format": 1, "reason": reason })]
    );

    let century = 100 * 365 * 24 * 3600;
    let bench = bench("json-space").video("long.mp4", Video::h264_aac(century));
    let run = bench.run(&["before-editing", "--json", "--yes", "long.mp4"], "");
    assert_eq!((run.exit, run.new_files.len()), (1, 0));
    let events = events(&run);
    assert_eq!(events[0]["event"], "decided");
    let reason = &events.last().unwrap()["reason"];
    assert_eq!(reason["code"], "not-enough-space");
    assert_eq!(reason["needed"], events[0]["disks"][0]["needed"]);
}

#[test]
fn nothing_to_convert_is_a_report() {
    let run = bench("json-nothing").run(&["before-editing", "--json", "notes.txt"], "");
    assert_eq!(run.exit, 1);
    let events = events(&run);
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[1]["event"], "report");
    assert_eq!(events[1]["completion"], "nothing");
}

#[test]
fn a_stopped_video_is_reported_so() {
    let bench = bench("json-stop")
        .during_conversion("[[ $input == *a.mp4 ]] || { echo > ../waiting; kill -STOP $$; }");
    let mut running = bench.start(&["before-editing", "--json", "--yes", "a.mp4", "b.mp4"], "");
    running.wait_for("waiting");
    running.signal("TERM");
    let run = running.end();
    let events = events(&run);
    let videos = &events.last().unwrap()["videos"];
    assert_eq!(videos[0]["files"][0]["outcome"], "done");
    assert_eq!(
        videos[1]["files"][0],
        json!({ "format": "dnxhr-hq", "outcome": "stopped" })
    );
}

#[test]
fn a_video_converted_in_part_says_how_much() {
    let bench = bench("json-part").during_conversion("seconds=300");
    let run = bench.run(&["before-editing", "--json", "--yes", "a.mp4"], "");
    assert_eq!(run.exit, 3);
    let events = events(&run);
    let file = &events.last().unwrap()["videos"][0]["files"][0];
    assert_eq!(
        (&file["outcome"], &file["only_seconds"]),
        (&json!("in-part"), &json!(300))
    );
    assert_eq!(events.last().unwrap()["completion"], "partial");
}

#[test]
fn says_what_is_copied_converted_or_left_out() {
    let prores = || Video::small(600).image("prores", "mov");
    let bench = Bench::new("json-needs")
        .video("ready.mov", prores().sounds(&["pcm_s16le", "apple_apac"]))
        .video(
            "silent.mov",
            prores()
                .sounds(&["aac", "pcm_s16le", "apple_apac"])
                .other("subtitle"),
        )
        .video(
            "phone.mp4",
            Video::small(600).with("/streams/0/avg_frame_rate", "90000/3749"),
        )
        .video("tiny.mp4", Video::small(600).with("/streams/0/width", 240));
    let options = ["before-editing", "--json", "--yes", "--lighter"];
    let videos = ["ready.mov", "silent.mov", "phone.mp4", "tiny.mp4"];
    let run = bench.run(&[&options[..], &videos].concat(), "");
    assert_eq!((run.exit, run.new_files.len()), (3, 2), "{}", run.output);
    let events = events(&run);
    let decided = &events[0];
    assert_eq!(decided["lighter"], true);
    let videos = &decided["videos"];
    assert_eq!(
        videos[0],
        json!({
            "video": "ready.mov",
            "already_read": true,
            "left_out": [{ "code": "sound", "number": 2, "codec": "apple_apac" }],
        })
    );
    let silent = &videos[1]["files"][0];
    assert_eq!(
        (&silent["format"], &silent["codec"], &silent["other_size"]),
        (&json!("copied"), &json!("prores"), &Value::Null)
    );
    assert_eq!(silent.get("image_reason"), None);
    assert_eq!(
        silent["sounds"],
        json!([
            { "number": 1, "codec": "aac", "encoder": "pcm_s16le" },
            { "number": 2, "codec": "pcm_s16le", "encoder": "copied" },
        ])
    );
    assert_eq!(
        videos[1]["left_out"],
        json!([
            { "code": "sound", "number": 3, "codec": "apple_apac" },
            { "code": "subtitles" },
        ])
    );
    let phone = &videos[2]["files"][0];
    assert_eq!(
        (&phone["format"], &phone["made_regular"]),
        (&json!("dnxhr-sq"), &json!(true))
    );
    assert!(
        phone["other_size"].as_u64() > phone["size"].as_u64(),
        "{phone}"
    );
    assert_eq!(
        videos[3]["skipped"],
        json!({
            "code": "image-too-small",
            "format": "dnxhr-sq",
            "width": 240,
            "height": 240,
            "least_width": 256,
            "least_height": 120,
        })
    );
    let report = &events.last().unwrap()["videos"];
    assert_eq!(
        report[0],
        json!({ "video": "ready.mov", "already_read": true })
    );
    assert_eq!(report[1]["files"][0]["format"], "copied");
}

#[test]
fn a_video_already_read_is_a_whole_report() {
    let ready = Video::small(600).image("prores", "mov").sounds(&[]);
    let bench = Bench::new("json-ready").video("a.mov", ready);
    let run = bench.run(&["before-editing", "--json", "a.mov"], "");
    assert_eq!((run.exit, run.new_files.len()), (0, 0));
    let events = events(&run);
    assert_eq!(events.len(), 2, "{events:?}");
    assert_eq!(events[1]["completion"], "whole");
}

/// Two files of the same format, made from one video.
#[test]
fn says_what_each_file_is_for() {
    let montage = Video::small(600)
        .image("dnxhd", "mov")
        .with("/streams/0/color_transfer", "arib-std-b67")
        .sounds(&["pcm_s16le", "pcm_s16le"]);
    let bench = Bench::new("json-uses")
        .video("a.mov", montage)
        .without_codec("vp9");
    let uses = "share-anywhere,tv,whatsapp,website";
    let options = ["after-editing", "--json", "--yes", "--for", uses, "a.mov"];
    let run = bench.run(&options, "");
    assert_eq!((run.exit, run.new_files.len()), (3, 2), "{}", run.output);
    let events = events(&run);
    let video = &events[0]["videos"][0];
    let place = |name: &str| bench.path(name).to_str().unwrap().to_owned();
    let shared = &video["files"][0];
    assert_eq!(
        shared,
        &json!({
            "uses": ["share-anywhere", "tv"],
            "format": "h264",
            "codec": "dnxhd",
            "width": 320,
            "height": 240,
            "images_per_second": 30.0,
            "made_regular": false,
            "transparency_lost": false,
            "hdr_lost": true,
            "very_slow": false,
            "encoder": "libx264",
            "card": null,
            "card_missing": false,
            "sounds": [{ "number": 1, "codec": "pcm_s16le", "encoder": "aac", "channels": 2 }],
            "sounds_not_taken": [2],
            "size_limits": [],
            "details_kept": false,
            "read_twice": false,
            "good_up_to_seconds": null,
            "file": place("a - Share Anywhere, TV.mp4"),
            "size": shared["size"],
            "size_varies": true,
            "other_size": null,
        })
    );
    let whatsapp = &video["files"][1];
    assert_eq!(
        (
            &whatsapp["uses"],
            &whatsapp["format"],
            &whatsapp["size_limits"]
        ),
        (
            &json!(["whatsapp"]),
            &json!("h264"),
            &json!([{ "use": "whatsapp", "size": 64_000_000, "checked": "2027-01-01" }])
        )
    );
    let refused = json!([{
        "uses": ["website"],
        "reason": { "code": "cannot-write", "encoder": "libvpx-vp9", "rpm_fusion_can": false },
    }]);
    assert_eq!(video["refused_uses"], refused);

    let uses = |events: Vec<&Value>, pointer: &str| {
        let uses = events.iter().map(|event| event.pointer(pointer).cloned());
        uses.collect::<Option<Vec<_>>>().unwrap()
    };
    let each = [json!(["share-anywhere", "tv"]), json!(["whatsapp"])];
    assert_eq!(uses(named(&events, "file-started"), "/uses"), each);
    assert_eq!(uses(named(&events, "file-finished"), "/result/uses"), each);
    let report = &events.last().unwrap()["videos"][0];
    assert_eq!(report["files"][1]["uses"], each[1]);
    assert_eq!(report["refused_uses"], refused);
}

#[test]
fn says_what_a_limit_changes() {
    let montage = Video::h264_aac(1500).image("dnxhd", "mov");
    let bench = Bench::new("json-limit")
        .video("a.mov", montage)
        .during_conversion("bytes=51000000");
    let limited = |limit: &str| {
        let uses = ["--for", "discord", "--limit", limit, "a.mov"];
        let options = [&["after-editing", "--json", "--yes"], &uses[..]].concat();
        let run = bench.run(&options, "");
        assert_eq!((run.exit, run.new_files.len()), (1, 0), "{}", run.output);
        events(&run)
    };
    let twice = limited("discord=50MB");
    let file = &twice[0]["videos"][0]["files"][0];
    let limit = json!([{ "use": "discord", "size": 50_000_000, "checked": null }]);
    assert_eq!(file["size_limits"], limit);
    let good = file["good_up_to_seconds"].as_u64().unwrap();
    assert!((60..1500).contains(&good), "{file}");
    let again = json!({
        "event": "file-again",
        "position": 1,
        "uses": ["discord"],
        "size": 51_000_000,
        "limit": 50_000_000,
    });
    assert_eq!(named(&twice, "file-again"), [&again]);
    // What is done in all never goes back.
    let shares = named(&twice, "progress").into_iter();
    let shares: Vec<_> = shares.map(|event| event["all_share"].as_f64()).collect();
    assert!(shares.is_sorted() && shares.len() == 4, "{shares:?}");
    let reason = json!({ "code": "over-limit", "size": 51_000_000, "limit": 50_000_000 });
    let report = &twice.last().unwrap()["videos"][0]["files"];
    assert_eq!(report.as_array().unwrap().len(), 1);
    assert_eq!(report[0]["reason"], reason);

    let refused = &limited("discord=2MB")[0]["videos"][0]["refused_uses"][0]["reason"];
    assert_eq!(refused["code"], "too-long-for-limit");
    assert_eq!(refused["limit"], 2_000_000);
    assert!(refused["good_up_to_seconds"].as_u64().unwrap() > 0);
}
