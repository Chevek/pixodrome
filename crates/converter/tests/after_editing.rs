//! `pixodrome-converter after-editing`: a file for each use of a video that is finished.

mod harness;

use std::ffi::OsString;

use harness::{Bench, Run, Video, asks};

/// What DaVinci Resolve exports: 1080p at 30 images per second, ten minutes.
fn montage() -> Video {
    Video::h264_aac(600)
        .image("dnxhd", "mov")
        .with("/streams/0/pix_fmt", "yuv422p")
        .sounds(&["pcm_s16le"])
}

/// The same in 4K, in HDR.
fn hdr_4k() -> Video {
    sized(montage(), 3840, 2160)
        .with("/streams/0/pix_fmt", "yuv422p10le")
        .with("/streams/0/color_space", "bt2020nc")
        .with("/streams/0/color_primaries", "bt2020")
        .with("/streams/0/color_transfer", "smpte2084")
}

fn sized(video: Video, width: u64, height: u64) -> Video {
    video
        .with("/streams/0/width", width)
        .with("/streams/0/height", height)
}

/// Converts `a.mov` for these uses. Each file, by its use, with what `ffmpeg` was asked.
fn convert(bench: &Bench, uses: &str) -> (Run, Vec<Vec<OsString>>) {
    let run = bench.run(&["after-editing", "--for", uses, "a.mov"], "y\n");
    (run, bench.conversions())
}

fn bench(name: &str, video: Video) -> Bench {
    Bench::new(name).video("a.mov", video)
}

fn says(text: &str, expected: &[&str]) {
    for expected in expected {
        assert!(text.contains(expected), "no {expected:?} in {text}");
    }
}

/// The value of the option of `ffmpeg`, such as the filters after `-vf`.
fn option<'a>(request: &'a [OsString], name: &str) -> Option<&'a str> {
    let place = request.iter().position(|word| word == name)?;
    request.get(place + 1)?.to_str()
}

#[test]
fn without_any_use_the_video_can_be_shared_anywhere() {
    let bench = bench("after", montage());
    let run = bench.run(&["after-editing", "a.mov"], "y\n");
    assert_eq!((run.exit, run.errors.as_str()), (0, ""));
    assert_eq!(run.new_files, [bench.path("a - Share Anywhere.mp4")]);
    let (before, after) = run.output.split_once("[y/N]").unwrap();
    says(
        before,
        &[
            "Video: a.mov\n",
            "a - Share Anywhere.mp4\n",
            "Image: DNxHR converted to H.264, 1920 × 1080\n",
            "Sound: PCM converted to AAC\n",
            "Estimated size: ",
            "much smaller or larger",
        ],
    );
    says(after, &["Done: "]);
    let [request] = &bench.conversions()[..] else {
        panic!("one conversion");
    };
    for words in [
        &["-c:v", "libx264"][..],
        &["-pix_fmt", "yuv420p"],
        &["-c:a:0", "aac"],
        // To play before the end of the download.
        &["-movflags", "+faststart"],
        &["-f", "mp4"],
    ] {
        assert!(asks(request, words), "{words:?} in {request:?}");
    }
}
