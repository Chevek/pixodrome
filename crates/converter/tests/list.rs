//! `pixodrome-converter list`: the formats and the uses, and what each one is for.

mod harness;

use harness::{Bench, Run};
use serde_json::Value;

fn says(text: &str, expected: &[&str]) {
    for expected in expected {
        assert!(text.contains(expected), "no {expected:?} in {text}");
    }
}

/// On one line each, whatever the width.
fn lines(run: &Run) -> String {
    run.output.replace(&format!("\n{:19}", ""), " ")
}

#[test]
fn shows_what_each_format_and_each_use_is_for() {
    let bench = Bench::new("list");
    let run = bench.run(&["list"], "");
    assert_eq!((run.exit, run.errors.as_str()), (0, ""));
    assert!(run.output.lines().all(|line| line.chars().count() <= 80));
    says(
        &lines(&run),
        &[
            "  dnxhr-hq         DNxHR HQ (.mov), without any choice: smooth to edit",
            "  prores-4444      ProRes 4444 (.mov): to keep transparency.\n",
            "  av1              AV1 (.mkv): small files",
            "  share-anywhere   Share Anywhere (.mp4), without any choice: almost everything",
            "  av1              AV1 (.mp4): Samsung and LG",
            "  h266             H.266 (.mp4): almost no device yet: to try it. Very slow to make.\n",
            "  mpeg2            MPEG-2 (.mpg): DVD players",
        ],
    );
    assert!(!run.output.contains("this ffmpeg"), "{}", run.output);
}

#[test]
fn what_this_ffmpeg_cannot_make_is_hidden_and_explained_on_demand() {
    let bench = Bench::new("list-missing").without_codec("hevc");
    let run = bench.run(&["list"], "");
    assert_eq!(run.exit, 0);
    // H.265 is for a television too, above 1080p.
    for code in ["h265 ", "h265-10-bit", "copy ", "tv "] {
        assert!(!run.output.contains(&format!("  {code}")), "{code}");
    }
    says(
        &run.output,
        &["Not shown, as this ffmpeg cannot make them: 4. To see them and why:\n"],
    );
    let run = bench.run(&["list", "--all"], "");
    says(
        &lines(&run),
        &[
            "  h265             H.265 (.mp4): ",
            "Not available: this ffmpeg cannot write H.265.\n",
            "sudo dnf install ffmpeg",
        ],
    );
    // The one of RPM Fusion would not do better than itself.
    let whole = Bench::new("list-whole").without_codec("vvc");
    let run = whole.run(&["list", "--all"], "");
    says(
        &run.output,
        &["Not available: this ffmpeg cannot write H.266.\n"],
    );
    assert!(!run.output.contains("install"), "{}", run.output);
    assert!(!run.output.ends_with("\n\n"), "{}", run.output);
}

#[test]
fn gives_the_same_to_a_program() {
    let bench = Bench::new("list-json").without_codec("vvc");
    let run = bench.run(&["list", "--json"], "");
    assert_eq!((run.exit, run.errors.as_str()), (0, ""));
    let choices: Value = serde_json::from_str(&run.output).unwrap();
    assert_eq!(
        (&choices["event"], &choices["format"]),
        (&"choices".into(), &1.into())
    );
    let list = |name: &str| choices[name].as_array().unwrap();
    assert_eq!(
        [
            list("before_editing").len(),
            list("uses").len(),
            list("other_formats").len()
        ],
        [8, 8, 9]
    );
    let all = ["before_editing", "uses", "other_formats"].map(list);
    for choice in all.into_iter().flatten() {
        let purpose = choice["purpose"].as_str().unwrap();
        assert!(!purpose.is_empty(), "{choice}");
        let missing = choice["code"] == "h266";
        assert_eq!(choice["available"], !missing, "{choice}");
        assert_eq!(choice["very_slow"], missing, "{choice}");
    }
    assert_eq!(
        list("other_formats")[6]["reason"],
        serde_json::json!({ "code": "cannot-write", "encoder": "libvvenc", "rpm_fusion_can": false })
    );
    assert_eq!(list("before_editing")[5]["extension"], "mkv");
}

#[test]
fn says_that_ffmpeg_is_missing() {
    let bench = Bench::new("list-no-ffmpeg").without_tool("ffmpeg");
    let run = bench.run(&["list"], "");
    assert_eq!((run.exit, run.output.as_str()), (1, ""));
    says(&run.errors, &["ffmpeg is not installed.\n", "sudo dnf"]);
    let run = bench.run(&["list", "--json"], "");
    assert_eq!((run.exit, run.errors.as_str()), (1, ""));
    says(&run.output, &["tool-missing"]);
    let run = bench.run(&["list", "a.mp4"], "");
    assert_eq!(run.exit, 2);
}
