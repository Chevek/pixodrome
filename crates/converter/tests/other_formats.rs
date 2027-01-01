//! `pixodrome-converter … --format`: the user chooses the format, before or after editing.

mod harness;

use std::ffi::OsString;

use harness::{Bench, Run, Video, asks};

/// A video that DaVinci Resolve already reads, of one minute: nothing would be made of it
/// without a format.
fn read_by_resolve() -> Video {
    Video::h264_aac(60)
        .image("prores", "mov")
        .with("/streams/0/pix_fmt", "yuv422p10le")
        .sounds(&["pcm_s16le"])
}

/// Parts of it let what is behind be seen.
fn transparent() -> Video {
    read_by_resolve().with("/streams/0/pix_fmt", "yuva444p10le")
}

fn hdr(video: Video) -> Video {
    video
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

/// Converts `a.mov`, and gives what `ffmpeg` was asked.
fn convert(bench: &Bench, action: &str, format: &str) -> (Run, Vec<Vec<OsString>>) {
    let run = bench.run(&[action, "--format", format, "a.mov"], "y\n");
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

/// The value of the option of `ffmpeg` after the original, such as the filters after `-vf`.
fn option<'a>(request: &'a [OsString], name: &str) -> Option<&'a str> {
    let original = request.iter().position(|word| word == "-i")?;
    let place = request[original..].iter().position(|word| word == name)?;
    request.get(original + place + 1)?.to_str()
}

/// What an encoder is asked, the name that the user sees, and the end of the new file.
type Expected = (
    &'static str,
    &'static str,
    &'static str,
    &'static [&'static str],
);

#[test]
fn each_format_before_editing_is_made_even_if_the_video_is_already_read() {
    let all: [Expected; 8] = [
        ("dnxhr-hq", "DNxHR HQX", "mov", &["-c:v", "dnxhd"]),
        ("dnxhr-sq", "DNxHR HQX", "mov", &["-c:v", "dnxhd"]),
        (
            "prores-422-hq",
            "ProRes 422 HQ",
            "mov",
            &["-c:v", "prores_ks"],
        ),
        ("prores-4444", "ProRes 4444", "mov", &["-c:v", "prores_ks"]),
        ("cineform", "CineForm", "mov", &["-c:v", "cfhd"]),
        ("ffv1", "FFV1", "mkv", &["-c:v", "ffv1"]),
        ("apv", "APV", "mov", &["-c:v", "liboapv"]),
        ("av1", "AV1", "mkv", &["-c:v", "libsvtav1"]),
    ];
    for (code, name, extension, words) in all {
        // CineForm wants a width that 16 divides.
        let video = read_by_resolve().sounds(&["pcm_s16le", "mp3"]);
        let bench = bench(&format!("format-{code}"), video);
        let (run, requests) = convert(&bench, "before-editing", code);
        assert_eq!((run.exit, run.errors.as_str()), (0, ""), "{code}");
        let file = format!("a - DaVinci Resolve.{extension}");
        assert_eq!(run.new_files, [bench.path(file)]);
        let image = format!("Image: ProRes converted to {name}, as you chose\n");
        says(&run.output, &[&image, "Sound 2: MP3 converted to PCM\n"]);
        // DaVinci Resolve reads an MP3 in a .mov, but not in a .mkv.
        let silent = run.output.contains("could be silent");
        assert_eq!(silent, extension == "mkv", "{code}: {}", run.output);
        assert!(asks(&requests[0], words), "{words:?} in {requests:?}");
        assert!(asks(&requests[0], &["-c:a:1", "pcm_s16le"]), "{requests:?}");
    }
}

#[test]
fn the_size_of_a_format_before_editing_is_announced_as_it_can_be_known() {
    let announced = |code: &str, pixels: &str| {
        let video = Video::h264_aac(60).with("/streams/0/pix_fmt", pixels);
        let bench = bench(&format!("format-size-{code}-{pixels}"), video);
        let run = bench.run(&["before-editing", "--format", code, "a.mov"], "n\n");
        let (_, size) = run.output.split_once("Estimated size: ").unwrap();
        let size = size.lines().next().unwrap().to_owned();
        (size, run.output.contains("much smaller or larger"))
    };
    // The same for each image.
    assert_eq!(announced("dnxhr-hq", "yuv420p"), ("1.7 GB".into(), false));
    // More colours need more, and it depends on what the video shows.
    let gigabytes = |(size, varies): (String, bool)| {
        assert!(varies);
        let number = size.strip_suffix(" GB").expect("a large size");
        number.parse::<f64>().unwrap()
    };
    let eight_bits = gigabytes(announced("ffv1", "yuv420p"));
    let ten_bits = gigabytes(announced("ffv1", "yuv422p10le"));
    assert!(ten_bits > 1.5 * eight_bits, "{ten_bits} {eight_bits}");
    assert!(gigabytes(announced("prores-422-hq", "yuv420p")) > 1.0);
}

#[test]
fn only_some_formats_keep_transparency_and_the_others_say_it() {
    let loses = |name: &str, arguments: &[&str]| {
        let bench = bench(name, transparent());
        let run = bench.run(&[arguments, &["a.mov"]].concat(), "y\n");
        assert_eq!(run.exit, 0, "{}", run.errors);
        let (before, _) = run.output.split_once("[y/N]").unwrap();
        let warning = before.lines().find(|line| line.contains("transparen"));
        (warning.map(str::to_owned), bench.conversions().remove(0))
    };
    let (warning, request) = loses("alpha-4444", &["before-editing", "--format", "prores-4444"]);
    assert_eq!(warning, None);
    assert_eq!(option(&request, "-pix_fmt"), Some("yuva444p10le"));
    let opaque = "Warning: what is transparent becomes opaque. To keep it: --format prores-4444.";
    let (warning, _) = loses(
        "alpha-422",
        &["before-editing", "--format", "prores-422-hq"],
    );
    assert_eq!(warning.as_deref(), Some(opaque));
    // DaVinci Resolve would show nothing of it with its transparency.
    let (warning, request) = loses("alpha-ffv1", &["before-editing", "--format", "ffv1"]);
    assert_eq!(warning.as_deref(), Some(opaque));
    assert_eq!(option(&request, "-pix_fmt"), Some("yuv444p10le"));
    let (warning, _) = loses("alpha-use", &["after-editing", "--for", "youtube"]);
    assert_eq!(
        warning.as_deref(),
        Some("Warning: what is transparent becomes opaque for YouTube.")
    );
}

/// Without a format, a video that only the web shows as transparent.
#[test]
fn the_transparency_of_a_web_video_is_seen_and_kept() {
    let sticker = || {
        Video::h264_aac(60)
            .image("vp9", "matroska,webm")
            .with("/streams/0/codec_type", "video")
            .with("/streams/0/tags", serde_json::json!({ "alpha_mode": "1" }))
            .with("/streams/0/pix_fmt", "yuv420p")
    };
    let times = || (0..1800).map(|number| f64::from(number) / 30.0);
    let bench = bench("alpha-web", sticker().shown_at(times()));
    let (run, requests) = convert(&bench, "before-editing", "prores-4444");
    assert_eq!(run.exit, 0, "{}", run.errors);
    // The usual decoder of ffmpeg ignores it.
    let original = requests[0].iter().position(|word| word == "-i").unwrap();
    assert!(
        asks(&requests[0][..original], &["-c:v", "libvpx-vp9"]),
        "{requests:?}"
    );
    let (run, _) = convert(&bench, "before-editing", "cineform");
    says(&run.output, &["what is transparent becomes opaque"]);
}

#[test]
fn a_format_that_refuses_this_width_says_it_before_the_question() {
    let bench = bench("format-width", sized(read_by_resolve(), 1080, 1920));
    let (run, requests) = convert(&bench, "before-editing", "cineform");
    assert_eq!((run.exit, requests.len()), (1, 0));
    assert!(!run.output.contains("[y/N]"), "{}", run.output);
    says(
        &run.errors,
        &[
            "a.mov cannot be converted: its image is 1080 pixels wide, and CineForm needs a width \
           that is a multiple of 16.\n",
        ],
    );
}

#[test]
fn hdr_stays_before_editing_whatever_the_format() {
    let video = || hdr(Video::h264_aac(60).image("dnxhd", "mov"));
    for code in ["prores-422-hq", "ffv1", "av1", "apv"] {
        let bench = bench(&format!("format-hdr-{code}"), video());
        let (run, requests) = convert(&bench, "before-editing", code);
        assert!(!run.output.contains("HDR"), "{}", run.output);
        // The decoder of DNxHR says that it is an ordinary video.
        let filters = option(&requests[0], "-vf").unwrap();
        says(filters, &["color_trc=smpte2084"]);
    }
}

#[test]
fn each_format_after_editing_has_its_codecs_and_its_file() {
    let all: [Expected; 9] = [
        ("h264", "H.264", "mp4", &["-c:v", "libx264"]),
        (
            "h264-simple",
            "Simple H.264",
            "mp4",
            &["-profile:v", "baseline"],
        ),
        ("h265", "H.265", "mp4", &["-pix_fmt", "yuv420p"]),
        (
            "h265-10-bit",
            "H.265 10-bit",
            "mp4",
            &["-pix_fmt", "yuv420p10le"],
        ),
        ("vp9", "VP9", "webm", &["-c:v", "libvpx-vp9"]),
        ("av1", "AV1", "mp4", &["-c:v", "libsvtav1"]),
        ("h266", "H.266", "mp4", &["-c:v", "libvvenc"]),
        ("mpeg2", "MPEG-2", "mpg", &["-c:v", "mpeg2video"]),
        ("xvid", "Xvid", "avi", &["-c:v", "libxvid"]),
    ];
    for (code, name, extension, words) in all {
        let bench = bench(&format!("format-after-{code}"), read_by_resolve());
        let (run, requests) = convert(&bench, "after-editing", code);
        assert_eq!((run.exit, run.errors.as_str()), (0, ""), "{code}");
        let file = bench.path(format!("a - {name}.{extension}"));
        assert_eq!(run.new_files, [file]);
        says(&run.output, &[&format!("converted to {name}, ")]);
        assert!(asks(&requests[0], words), "{words:?} in {requests:?}");
        let sound = match code {
            "vp9" => "libopus",
            "mpeg2" => "mp2",
            "xvid" => "libmp3lame",
            _ => "aac",
        };
        assert!(asks(&requests[0], &["-c:a:0", sound]), "{requests:?}");
    }
}

/// What a DVD player of its time accepts: documentations/recherche-convertisseur.md.
#[test]
fn old_devices_get_a_small_image_at_a_rate_that_they_know() {
    let fast = |video: Video, rate: &str| {
        video
            .with("/streams/0/r_frame_rate", rate)
            .with("/streams/0/avg_frame_rate", rate)
    };
    let image = |width, height| sized(read_by_resolve(), width, height);
    for (name, video, format, size, rate) in [
        ("wide", image(1920, 1080), "mpeg2", "720:406", "30/1"),
        // Never higher than the screen, even for a phone.
        ("upright", image(1080, 1920), "mpeg2", "324:576", "30/1"),
        ("upright", image(1080, 1920), "xvid", "324:576", "30/1"),
        (
            "upright",
            image(1080, 1920),
            "h264-simple",
            "720:1280",
            "30/1",
        ),
        (
            "fast",
            fast(image(720, 576), "50/1"),
            "mpeg2",
            "720:576",
            "25/1",
        ),
        // MPEG-2 only knows some rates.
        (
            "slow",
            fast(image(720, 576), "15/1"),
            "mpeg2",
            "720:576",
            "30/1",
        ),
        (
            "slow",
            fast(image(720, 576), "10/1"),
            "mpeg2",
            "720:576",
            "30/1",
        ),
        (
            "film",
            fast(image(720, 576), "24000/1001"),
            "mpeg2",
            "720:576",
            "24000/1001",
        ),
        (
            "slow",
            fast(image(720, 576), "15/1"),
            "xvid",
            "720:576",
            "15/1",
        ),
    ] {
        let bench = bench(&format!("format-old-{name}-{format}"), video);
        let (run, requests) = convert(&bench, "after-editing", format);
        assert_eq!(run.exit, 0, "{}", run.errors);
        let filters = option(&requests[0], "-vf").unwrap();
        assert!(filters.contains(size), "{name} {format}: {filters}");
        assert_eq!(option(&requests[0], "-r"), Some(rate), "{name} {format}");
    }
}

#[test]
fn formats_and_uses_are_asked_together() {
    let bench = bench("format-and-use", read_by_resolve());
    let arguments = ["--for", "youtube,share-anywhere", "--format", "h265,h264"];
    let run = bench.run(
        &[&["after-editing"], &arguments[..], &["a.mov"]].concat(),
        "y\n",
    );
    assert_eq!(run.exit, 0, "{}", run.errors);
    let names = ["H.265.mp4", "Share Anywhere, H.264.mp4", "YouTube.mp4"];
    assert_eq!(
        run.new_files,
        names.map(|name| bench.path(format!("a - {name}")))
    );
    says(
        &run.output,
        &["One file is enough for Share Anywhere and H.264: they need the same.\n"],
    );
}

/// A limit is that of a service: it changes nothing for the format.
#[test]
fn a_format_goes_with_a_use_that_has_a_limit() {
    let long = Video::h264_aac(600).image("prores", "mov");
    let bench = bench("format-and-discord", long);
    let arguments = ["--for", "discord", "--limit", "discord=50MB", "--format"];
    let run = bench.run(
        &[&["after-editing"], &arguments[..], &["h264,av1", "a.mov"]].concat(),
        "y\n",
    );
    assert_eq!(run.exit, 0, "{}", run.errors);
    let names = ["AV1.mp4", "Discord.mp4", "H.264.mp4"];
    assert_eq!(
        run.new_files,
        names.map(|name| bench.path(format!("a - {name}")))
    );
    let parts: Vec<_> = run.output.split("New file: ").collect();
    let part = |name: &str| *parts.iter().find(|part| part.contains(name)).unwrap();
    says(
        part("a - Discord.mp4"),
        &["Limit of Discord: 50 MB, as you asked\n"],
    );
    for name in ["a - H.264.mp4", "a - AV1.mp4"] {
        assert!(!part(name).contains("imit"), "{}", part(name));
        says(part(name), &["much smaller or larger"]);
    }
    // The size of the image too is its own.
    let size = |name: &str| part(name).contains("1920 × 1080\n");
    assert!(size("a - H.264.mp4") && !size("a - Discord.mp4"));
}

/// Measured with the 21.0.4: it says that the media is offline.
#[test]
fn an_ffv1_video_that_davinci_resolve_cannot_show_is_converted() {
    let run = |name: &str, pixels: &str| {
        let video = read_by_resolve()
            .image("ffv1", "matroska,webm")
            .with("/streams/0/pix_fmt", pixels)
            .shown_at((0..1800).map(|number| f64::from(number) / 30.0));
        let bench = bench(name, video);
        bench
            .run(&["before-editing", "a.mov"], "y\n")
            .new_files
            .len()
    };
    assert_eq!(run("ffv1-read", "yuv422p10le"), 0);
    assert_eq!(run("ffv1-screen", "bgra"), 0);
    assert_eq!(run("ffv1-transparent", "yuva444p10le"), 1);
}

#[test]
fn a_very_slow_format_says_it_before_the_question() {
    let bench = bench("format-long", read_by_resolve());
    let (run, _) = convert(&bench, "after-editing", "h266,h265");
    let (before, _) = run.output.split_once("[y/N]").unwrap();
    let slow: Vec<_> = before
        .lines()
        .filter(|line| line.contains("slow"))
        .collect();
    assert_eq!(slow.len(), 1, "{before}");
    assert!(
        slow[0].starts_with("Warning: H.266 is very slow to make"),
        "{slow:?}"
    );
}

#[test]
fn a_format_that_loses_hdr_says_it() {
    let bench = bench("format-hdr-lost", hdr(read_by_resolve()));
    let (run, requests) = convert(&bench, "after-editing", "h265,h265-10-bit,av1,h266,mpeg2");
    let warned: Vec<_> = run
        .output
        .lines()
        .filter_map(|line| line.strip_prefix("Warning: HDR is lost for "))
        .map(|line| line.split(':').next().unwrap())
        .collect();
    assert_eq!(warned, ["H.265", "MPEG-2"]);
    assert_eq!(requests.len(), 5);
}

#[test]
fn a_format_that_this_ffmpeg_cannot_write_is_refused_without_the_others() {
    let bench = bench("format-missing", read_by_resolve()).without_codec("vvc");
    let (run, _) = convert(&bench, "after-editing", "h264,h266");
    assert_eq!((run.exit, run.new_files.len()), (3, 1), "{}", run.output);
    says(
        &run.errors,
        &["a.mov cannot be converted for H.266: this ffmpeg cannot write H.266.\n"],
    );
}

#[test]
fn a_wrong_format_is_explained() {
    let bench = bench("format-wrong", read_by_resolve());
    for (arguments, expected) in [
        (
            &["before-editing", "--format", "h264"][..],
            "Unknown format before editing: h264. The formats are: dnxhr-hq, dnxhr-sq,",
        ),
        (
            &["after-editing", "--format", "prores-4444"],
            "Unknown format after editing: prores-4444. The formats are: h264,",
        ),
        (
            &["before-editing", "--format", "av1,apv"],
            "Before editing, choose one format.",
        ),
        (
            &["before-editing", "--format", "av1", "--lighter"],
            "Choose --format or --lighter, not both.",
        ),
    ] {
        let run = bench.run(&[arguments, &["a.mov"]].concat(), "y\n");
        assert_eq!(run.exit, 2);
        says(&run.errors, &[expected]);
    }
}
