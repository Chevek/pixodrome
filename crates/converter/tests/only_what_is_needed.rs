//! `pixodrome-converter before-editing` looks at the video, and converts only what DaVinci
//! Resolve does not read. What it reads was measured:
//! documentations/recherche-logiciels.md, "DaVinci Resolve".

mod harness;

use std::ffi::OsString;
use std::path::PathBuf;

use harness::{Bench, Run, Video, asks};

const MOV: &str = "mov,mp4,m4a,3gp,3g2,mj2";
const MKV: &str = "matroska,webm";

fn clip() -> Video {
    Video::h264_aac(60)
}

/// Converts this video, and gives what `ffmpeg` was asked.
fn convert(name: &str, video: Video, options: &[&str]) -> (Run, Vec<OsString>) {
    let bench = Bench::new(name).video("clip.mp4", video);
    let arguments = [&["before-editing", "clip.mp4"], options].concat();
    let run = bench.run(&arguments, "y\n");
    assert_eq!(run.exit, 0, "{name}: {}{}", run.output, run.errors);
    let mut conversions = bench.conversions();
    assert_eq!(conversions.len(), 1, "{name}: {}", run.output);
    (run, conversions.remove(0))
}

/// Nothing to convert: nothing is asked, and nothing is made.
fn already_read(name: &str, video: Video, options: &[&str]) -> Run {
    let bench = Bench::new(name).video("clip.mp4", video);
    let arguments = [&["before-editing", "clip.mp4"], options].concat();
    let run = bench.run(&arguments, "");
    assert_eq!(run.exit, 0, "{name}: {}{}", run.output, run.errors);
    assert_eq!(bench.conversions().len(), 0, "{name}");
    assert_eq!(run.new_files, [] as [PathBuf; 0], "{name}");
    let said = "DaVinci Resolve already reads clip.mp4";
    assert!(run.output.contains(said), "{name}: {}", run.output);
    assert!(!run.output.contains("[y/N]"), "{name}: {}", run.output);
    run
}

fn says(run: &Run, expected: &[&str]) {
    let (before, _) = run.output.split_once("[y/N]").unwrap();
    for expected in expected {
        assert!(before.contains(expected), "no {expected:?} in {before}");
    }
}

#[test]
fn a_10_bit_video_keeps_its_shades() {
    for pixels in ["yuv420p10le", "yuv422p10le", "p010le", "yuv420p12le"] {
        let video = clip().with("/streams/0/pix_fmt", pixels);
        let (run, request) = convert("10-bit", video, &[]);
        assert!(asks(&request, &["-profile:v", "dnxhr_hqx"]), "{request:?}");
        assert!(asks(&request, &["-pix_fmt", "yuv422p10le"]), "{request:?}");
        says(&run, &["DNxHR HQX", "1.7 GB"]);
        assert!(!run.output.contains("--lighter"), "{}", run.output);
    }
    for pixels in ["yuv420p", "yuvj420p", "nv12", "yuv410p", "yuyv422"] {
        let video = clip().with("/streams/0/pix_fmt", pixels);
        let (_, request) = convert("8-bit", video, &[]);
        assert!(asks(&request, &["-profile:v", "dnxhr_hq"]), "{pixels}");
    }
}

#[test]
fn each_choice_shows_its_size() {
    let (run, request) = convert("high", clip(), &[]);
    assert!(asks(&request, &["-profile:v", "dnxhr_hq"]), "{request:?}");
    says(&run, &["Estimated size: 1.7 GB", "1.1 GB with --lighter"]);

    let (run, request) = convert("lighter", clip(), &["--lighter"]);
    assert!(asks(&request, &["-profile:v", "dnxhr_sq"]), "{request:?}");
    says(
        &run,
        &["Estimated size: 1.1 GB", "1.7 GB without --lighter"],
    );
}

#[test]
fn the_lighter_choice_says_when_it_changes_nothing() {
    let ten_bits = clip().with("/streams/0/pix_fmt", "yuv420p10le");
    let (run, request) = convert("lighter-10-bit", ten_bits, &["--lighter"]);
    assert!(asks(&request, &["-profile:v", "dnxhr_hqx"]), "{request:?}");
    says(&run, &["1.7 GB", "--lighter changes nothing", "10-bit"]);

    let copied = clip().image("prores", MOV);
    let (run, _) = convert("lighter-copied", copied, &["--lighter"]);
    says(&run, &["--lighter changes nothing", "copied"]);
}

#[test]
fn a_video_that_resolve_reads_is_not_converted() {
    for (image, container, sounds) in [
        ("dnxhd", MOV, &["pcm_s16le"][..]),
        ("dnxhd", "mxf", &["pcm_s16le"]),
        ("prores", MOV, &["pcm_s24le", "alac"]),
        ("cfhd", MOV, &["pcm_f32le"]),
        ("apv", MOV, &["mp3"]),
        ("mpeg2video", MOV, &["pcm_s16le"]),
        ("mpeg4", MOV, &["mp3"]),
        ("mjpeg", MOV, &["pcm_s16le"]),
        ("png", MOV, &[]),
        ("av1", MOV, &["mp3"]),
        ("av1", MKV, &["flac"]),
        ("ffv1", MKV, &["pcm_s16le"]),
        ("vp8", MKV, &[]),
        ("vp9", MKV, &[]),
    ] {
        let video = clip().image(image, container).sounds(sounds);
        already_read(&format!("read-{image}"), video, &["--lighter"]);
    }
}

#[test]
fn only_the_sound_is_converted_when_the_image_is_read() {
    for sound in ["aac", "ac3", "eac3", "opus", "vorbis", "pcm_s24be"] {
        for (image, container, written) in [
            ("prores", MOV, "mov"),
            ("av1", MOV, "matroska"),
            ("av1", MKV, "matroska"),
        ] {
            let video = clip().image(image, container).sounds(&[sound]);
            let (run, request) = convert("silent", video, &[]);
            assert!(asks(&request, &["-c:v", "copy"]), "{request:?}");
            assert!(asks(&request, &["-c:a:0", "pcm_s16le"]), "{request:?}");
            assert!(asks(&request, &["-f", written]), "{request:?}");
            says(&run, &["copied", "PCM", "silent", "no error"]);
        }
    }
    // What ffmpeg does not decode can still be copied.
    let bench = Bench::new("copied-without-decoder")
        .without_codec("prores")
        .video("clip.mov", clip().image("prores", MOV));
    let run = bench.run(&["before-editing", "clip.mov"], "y\n");
    assert_eq!((run.exit, run.new_files.len()), (0, 1), "{}", run.errors);
}

#[test]
fn another_container_is_enough_when_resolve_reads_the_rest() {
    for (image, container, sound, written, extension) in [
        ("dnxhd", MKV, "pcm_s16le", "mov", "mov"),
        ("mjpeg", "avi", "pcm_s16le", "mov", "mov"),
        ("mpeg4", MKV, "mp3", "mov", "mov"),
        ("mpeg2video", "mpegts", "mp3", "mov", "mov"),
        ("vp9", MOV, "flac", "matroska", "mkv"),
    ] {
        let video = clip().image(image, container).sounds(&[sound]);
        let (run, request) = convert("container", video, &[]);
        for expected in [["-c:v", "copy"], ["-c:a:0", "copy"], ["-f", written]] {
            assert!(asks(&request, &expected), "{image}: {request:?}");
        }
        // Some containers do not say when each image is shown: they would be out of order.
        let times = ["-fflags", "+genpts", "-i"];
        assert!(asks(&request, &times), "{image}: {request:?}");
        let new = format!("clip - DaVinci Resolve.{extension}");
        says(
            &run,
            &["Nothing is converted", "another kind of file", &new],
        );
    }
}

/// It can hold two images in one: a copy would show them out of order.
#[test]
fn an_old_avi_is_converted() {
    let video = clip().image("mpeg4", "avi").sounds(&["mp3"]);
    let (run, request) = convert("old-avi", video, &[]);
    assert!(asks(&request, &["-c:v", "dnxhd"]), "{request:?}");
    assert!(asks(&request, &["-c:a:0", "copy"]), "{request:?}");
    says(&run, &["MPEG-4 converted to DNxHR HQ"]);
}

#[test]
fn irregular_images_become_regular() {
    // The rate that the images follow at best, then the one that they have on average.
    for (name, best, average, expected) in [
        ("phone", "30/1", "90000/3749", "30/1"),
        ("nearly-regular", "30/1", "53900/1801", "30/1"),
        ("american-phone", "120/1", "53000/1801", "30000/1001"),
        ("screen", "60/1", "12/1", "24000/1001"),
        ("no-best", "90000/1", "2410/100", "25/1"),
        ("regular", "30000/1001", "30000/1001", "30000/1001"),
        ("rounded", "19001/634", "19001/634", "30000/1001"),
        ("fields", "50/1", "25/1", "25/1"),
        ("webcam", "15/1", "15/1", "15/1"),
        ("slow-motion", "240/1", "240/1", "240/1"),
    ] {
        let video = clip()
            .with("/streams/0/r_frame_rate", best)
            .with("/streams/0/avg_frame_rate", average);
        let (run, request) = convert(name, video, &[]);
        assert!(asks(&request, &["-fps_mode", "cfr"]), "{request:?}");
        assert!(asks(&request, &["-r", expected]), "{name}: {request:?}");
        // The sound follows the clock too, from the first image.
        let sound = ["-filter:a:0", "aresample=async=1:first_pts=0"];
        assert!(asks(&request, &sound), "{name}: {request:?}");
        let irregular = [
            "phone",
            "nearly-regular",
            "american-phone",
            "screen",
            "no-best",
        ];
        assert_eq!(
            run.output.contains("Irregular images"),
            irregular.contains(&name),
            "{name}"
        );
    }
}

/// A copy would leave them irregular.
#[test]
fn irregular_images_are_converted_even_if_resolve_reads_their_codec() {
    let phone = clip()
        .image("av1", MOV)
        .sounds(&["mp3"])
        .with("/streams/0/avg_frame_rate", "90000/3749");
    let (run, request) = convert("irregular-read", phone, &[]);
    assert!(asks(&request, &["-c:v", "dnxhd"]), "{request:?}");
    says(&run, &["AV1 converted to DNxHR HQ", "irregular", "in step"]);

    // A .mkv or a .webm announces a rate that its images do not always follow.
    let webm = || clip().image("vp9", MKV).sounds(&[]);
    let regular = (0..1800).map(|image| (f64::from(image) / 0.03).round() / 1000.0);
    already_read("regular-webm", webm().shown_at(regular), &[]);
    let browser = (0..1500).map(|image| f64::from(image) / 30.0 + f64::from(image / 50) / 3.0);
    for declared in ["30/1", "1000/1", "24/1"] {
        let video = webm()
            .shown_at(browser.clone())
            .with("/streams/0/r_frame_rate", declared)
            .with("/streams/0/avg_frame_rate", declared);
        let (_, request) = convert("irregular-webm", video, &[]);
        assert!(asks(&request, &["-c:v", "dnxhd"]), "{request:?}");
        assert!(asks(&request, &["-r", "30/1"]), "{declared}: {request:?}");
    }
}

/// As a recording of the screen that stays still after a while.
#[test]
fn an_image_is_only_copied_after_it_was_checked_to_its_end() {
    let late = |codec| {
        let times = (0..3600).map(|image| f64::from(image) / 30.0 + f64::from(image / 2700) * 2.0);
        let video = Video::h264_aac(122).image(codec, MKV).sounds(&[]);
        Bench::new(&format!("late-{codec}")).video("clip.mkv", video.shown_at(times))
    };
    for (codec, whole_readings) in [("vp9", 1), ("h264", 0)] {
        let bench = late(codec);
        let run = bench.run(&["before-editing", "--yes", "clip.mkv"], "");
        assert_eq!(run.exit, 0, "{}", run.errors);
        let request = &bench.conversions()[0];
        assert!(asks(request, &["-c:v", "dnxhd"]), "{request:?}");
        assert!(asks(request, &["-r", "30/1"]), "{request:?}");
        // It takes time for a large file: never for an image that is converted anyway.
        assert_eq!(bench.whole_readings(), whole_readings, "{codec}");
    }
}

/// `ffmpeg` turns the image by itself, but only if it converts it.
#[test]
fn a_video_that_is_only_marked_as_turned_is_converted() {
    let turned = serde_json::json!([{ "side_data_type": "Display Matrix", "rotation": -90 }]);
    let video = clip().image("av1", MOV).sounds(&["mp3"]);
    let video = video.with("/streams/0/side_data_list", turned);
    let (run, request) = convert("turned", video, &[]);
    assert!(asks(&request, &["-c:v", "dnxhd"]), "{request:?}");
    assert!(!request.iter().any(|word| word == "-noautorotate"));
    says(&run, &["AV1 converted to DNxHR HQ", "upright"]);
}

/// DNxHR always says that its colours follow BT.709, or BT.2020 for HDR.
#[test]
fn the_colours_stay_the_same() {
    let to_bt709 = ["-vf", "scale=out_color_matrix=bt709"];
    for (colours, converted) in [
        ("smpte170m", true),
        ("bt470bg", true),
        ("gbr", true),
        ("bt709", false),
        ("bt2020nc", false),
        ("unknown", false),
    ] {
        let video = clip().with("/streams/0/color_space", colours);
        let (_, request) = convert("colours", video, &[]);
        assert_eq!(asks(&request, &to_bt709), converted, "{colours}");
    }
}

#[test]
fn every_sound_is_kept() {
    let video = clip().sounds(&["aac", "pcm_s24le", "flac"]);
    let (run, request) = convert("several-sounds", video, &[]);
    for expected in [
        ["-map", "0:1"],
        ["-map", "0:2"],
        ["-map", "0:3"],
        ["-c:a:0", "pcm_s16le"],
        ["-c:a:1", "copy"],
        ["-c:a:2", "pcm_s16le"],
        // All of them play: a track can otherwise be marked as not in use.
        ["-disposition:a", "default"],
    ] {
        assert!(asks(&request, &expected), "no {expected:?} in {request:?}");
    }
    says(
        &run,
        &["Sound 1: AAC", "Sound 2: PCM, copied", "Sound 3: FLAC"],
    );

    let (_, request) = convert("no-sound", clip().sounds(&[]), &[]);
    assert!(!asks(&request, &["-map", "0:1"]), "{request:?}");
}

#[test]
fn a_sound_of_more_than_16_bits_keeps_them() {
    let flac = clip()
        .sounds(&["flac"])
        .with("/streams/1/bits_per_sample", 0)
        .with("/streams/1/bits_per_raw_sample", "24");
    let pcm = clip()
        .sounds(&["pcm_s24be"])
        .with("/streams/1/bits_per_sample", 24);
    for video in [flac, pcm] {
        let (_, request) = convert("24-bit", video, &[]);
        assert!(asks(&request, &["-c:a:0", "pcm_s24le"]), "{request:?}");
    }
}

/// The second sound of the recent iPhones.
#[test]
fn a_sound_that_ffmpeg_cannot_read_is_left_out_and_named() {
    let video = clip().sounds(&["aac", "apple_apac"]);
    let (run, request) = convert("unknown-sound", video, &[]);
    assert!(asks(&request, &["-map", "0:1"]), "{request:?}");
    assert!(!asks(&request, &["-map", "0:2"]), "{request:?}");
    says(&run, &["Sound 2: left out", "APAC"]);

    let read = clip().image("prores", MOV).sounds(&["mp3", "apple_apac"]);
    let run = already_read("unknown-sound-read", read, &[]);
    // Nothing is made, so nothing is left out of it.
    let silent = "Sound 2: silent in DaVinci Resolve, and this ffmpeg cannot read APAC either\n";
    assert!(run.output.contains(silent), "{}", run.output);
    assert!(!run.output.contains("left out"), "{}", run.output);

    // Without any sound left, the new file would be silent.
    let bench = Bench::new("only-unknown-sound").video("clip.mp4", clip().sounds(&["apple_apac"]));
    let run = bench.run(&["before-editing", "clip.mp4"], "y\n");
    assert_eq!((run.exit, run.new_files.len()), (1, 0), "{}", run.output);
    assert!(run.errors.contains("cannot read APAC"), "{}", run.errors);
}

#[test]
fn subtitles_and_data_of_a_camera_are_left_out() {
    let video = clip().other("data").other("subtitle").other("attachment");
    let (run, request) = convert("others", video, &[]);
    let maps = request.iter().filter(|word| *word == "-map").count();
    assert_eq!(maps, 2, "{request:?}");
    says(&run, &["Subtitles: left out"]);
    let (run, _) = convert("camera-data", clip().other("data"), &[]);
    assert!(!run.output.contains("Subtitles"), "{}", run.output);
}

/// `ffmpeg` would refuse it after the question. It accepts 256 × 120 at least.
#[test]
fn an_image_too_small_for_the_format_is_refused_before_the_question() {
    let sized = |video: Video, width, height| {
        video
            .with("/streams/0/width", width)
            .with("/streams/0/height", height)
    };
    let turned = |video: Video| {
        let turned = serde_json::json!([{ "rotation": -90 }]);
        video.with("/streams/0/side_data_list", turned)
    };
    for (video, said) in [
        (sized(clip(), 240, 426), "240 × 426"),
        (sized(clip(), 254, 120), "254 × 120"),
        (sized(clip(), 256, 118), "256 × 118"),
        // As it is once upright.
        (turned(sized(clip(), 426, 240)), "240 × 426"),
    ] {
        let bench = Bench::new("too-small").video("clip.mp4", video);
        let run = bench.run(&["before-editing", "clip.mp4"], "y\n");
        assert_eq!((run.exit, run.new_files.len()), (1, 0), "{}", run.output);
        assert!(!run.output.contains("[y/N]"), "{}", run.output);
        assert_eq!(bench.conversions().len(), 0);
        for expected in [said, "DNxHR HQ needs at least 256 × 120"] {
            assert!(run.errors.contains(expected), "{}", run.errors);
        }
    }
    convert("small-enough", sized(clip(), 256, 120), &[]);
    convert("small-upright", turned(sized(clip(), 240, 426)), &[]);
    // A copy has no such limit.
    let copied = sized(clip().image("prores", MOV), 160, 90);
    convert("small-copied", copied, &[]);
}
