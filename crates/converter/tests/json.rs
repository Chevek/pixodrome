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
    assert_eq!(decided["format"], 1);
    let file = |file: &str| json!({ "format": "dnxhr-hq", "file": file, "size": size });
    let not_a_video = json!({
        "code": "not-a-video",
        "detail": "Invalid data found when processing input",
    });
    let missing = json!({ "code": "file-missing" });
    assert_eq!(
        decided["videos"],
        json!([
            { "video": "a.mp4", "files": [file(&new_a)] },
            { "video": "notes.txt", "skipped": not_a_video },
            { "video": "b.mp4", "files": [file(&new_b)] },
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
        "reason": { "code": "converter-failed", "detail": "No such luck" },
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
