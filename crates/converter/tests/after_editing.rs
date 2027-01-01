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
            // 0.2 bit per pixel, and 192 kb/s of sound.
            "Estimated size: 948 MB\n",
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

#[test]
fn each_use_has_its_file_and_its_name() {
    let bench = bench("after-uses", montage());
    let (run, requests) = convert(&bench, "youtube,whatsapp,website,copy");
    assert_eq!((run.exit, run.errors.as_str()), (0, ""));
    // In the order of the folder.
    let names = ["Copy.mp4", "Website.webm", "WhatsApp.mp4", "YouTube.mp4"];
    assert_eq!(
        run.new_files,
        names.map(|name| bench.path(format!("a - {name}")))
    );
    assert_eq!(requests.len(), 4);
    let (before, after) = run.output.split_once("[y/N]").unwrap();
    says(before, &["All the new files: ", "Make these 4 files?"]);
    says(
        after,
        &[
            "File 1 of 4: a.mov, for YouTube\n",
            "File 4 of 4: a.mov, for Copy\n",
            ". All files: 100%\n",
        ],
    );
    let [youtube, whatsapp, website, copy] = &requests[..] else {
        panic!("four conversions");
    };
    // What each service or device wants (documentations/recherche-convertisseur.md).
    assert!(asks(youtube, &["-b:a:0", "384k"]), "{youtube:?}");
    assert!(asks(youtube, &["-bf", "2"]), "{youtube:?}");
    assert!(asks(whatsapp, &["-profile:v", "main"]), "{whatsapp:?}");
    assert!(asks(whatsapp, &["-bf", "0"]), "{whatsapp:?}");
    assert!(asks(website, &["-c:v", "libvpx-vp9"]), "{website:?}");
    assert!(asks(website, &["-c:a:0", "libopus"]), "{website:?}");
    assert!(asks(website, &["-f", "webm"]), "{website:?}");
    assert!(asks(copy, &["-c:v", "libx265"]), "{copy:?}");
    assert!(asks(copy, &["-pix_fmt", "yuv420p10le"]), "{copy:?}");
}

/// Two uses are also asked with the option twice.
#[test]
fn uses_that_need_the_same_share_a_file() {
    let bench = bench("after-same", montage());
    let uses = ["--for", "tv", "--for", "share-anywhere, tv"];
    let run = bench.run(&[&["after-editing"], &uses[..], &["a.mov"]].concat(), "y\n");
    assert_eq!(run.exit, 0, "{}", run.errors);
    assert_eq!(run.new_files, [bench.path("a - Share Anywhere, TV.mp4")]);
    says(
        &run.output,
        &["One file is enough for Share Anywhere and TV: they need the same.\n"],
    );
}

#[test]
fn a_television_gets_h265_only_above_1080p() {
    let with_size = |name: &str, width, height| {
        let bench = bench(name, sized(montage(), width, height));
        convert(&bench, "tv").1.remove(0)
    };
    let full_hd = with_size("after-tv", 1920, 1080);
    assert!(asks(&full_hd, &["-c:v", "libx264"]), "{full_hd:?}");
    let ultra_hd = with_size("after-tv-4k", 3840, 2160);
    assert!(asks(&ultra_hd, &["-c:v", "libx265"]), "{ultra_hd:?}");
    assert!(asks(&ultra_hd, &["-tag:v", "hvc1"]), "{ultra_hd:?}");
    let filters = option(&ultra_hd, "-vf").unwrap();
    assert!(filters.contains("scale=3840:2160"), "{filters}");
}

#[test]
fn an_image_is_reduced_but_never_enlarged_and_stays_upright() {
    let size = |name: &str, video: Video, uses: &str, expected: &str| {
        let bench = bench(name, video);
        let (run, requests) = convert(&bench, uses);
        says(&run.output, &[expected]);
        let filters = option(&requests[0], "-vf").unwrap();
        let (_, pixels) = expected.split_once(", ").unwrap();
        let pixels = pixels.split(['\n', '(']).next().unwrap();
        let pixels = pixels.trim().replace(" × ", ":");
        assert!(filters.contains(&pixels), "no {pixels} in {filters}");
    };
    let image = |width, height| sized(montage(), width, height);
    size(
        "after-4k",
        image(3840, 2160),
        "tiktok-instagram",
        "H.264, 1920 × 1080 (reduced from 3840 × 2160)\n",
    );
    size(
        "after-upright",
        image(1080, 1920),
        "tiktok-instagram",
        "H.264, 1080 × 1920\n",
    );
    size(
        "after-upright-720",
        // Short enough for its limit.
        image(2160, 3840).with("/format/duration", "30"),
        "whatsapp",
        "H.264, 720 × 1280 (reduced from 2160 × 3840)\n",
    );
    size(
        "after-small",
        image(640, 360),
        "youtube",
        "H.264, 640 × 360\n",
    );
    size(
        "after-wide",
        image(3440, 1440),
        "share-anywhere",
        "H.264, 1920 × 804 (reduced from 3440 × 1440)\n",
    );
    // H.264 wants even numbers.
    size(
        "after-odd",
        image(641, 361),
        "share-anywhere",
        "H.264, 640 × 360\n",
    );
    // ffmpeg has turned it before its filters.
    let phone = image(3840, 2160).with(
        "/streams/0/side_data_list",
        serde_json::json!([{ "rotation": -90 }]),
    );
    size(
        "after-turned",
        phone,
        "share-anywhere",
        "H.264, 1080 × 1920 (reduced from 2160 × 3840)\n",
    );
}

#[test]
fn a_very_fast_video_keeps_an_even_motion() {
    let video = montage()
        .with("/streams/0/r_frame_rate", "120000/1001")
        .with("/streams/0/avg_frame_rate", "120000/1001");
    let bench = bench("after-fast", video);
    let (run, requests) = convert(&bench, "share-anywhere,copy");
    assert!(asks(&requests[0], &["-r", "120000/2002"]), "{requests:?}");
    assert!(asks(&requests[1], &["-r", "120000/1001"]), "{requests:?}");
    // At 20 Mb/s, the most that an old television reads.
    let size = "Estimated size: 1.5 GB\n";
    says(
        &run.output,
        &["60 images per second instead of 120\n", size],
    );
    assert!(
        asks(&requests[0], &["-maxrate", "20000000"]),
        "{requests:?}"
    );
}

#[test]
fn the_loss_of_hdr_is_said_before_the_question_for_each_use_that_has_it() {
    let bench = bench("after-hdr", hdr_4k());
    let (run, requests) = convert(&bench, "youtube,tv,website,copy");
    assert_eq!(run.exit, 0, "{}", run.errors);
    let (before, _) = run.output.split_once("[y/N]").unwrap();
    let warned: Vec<_> = before
        .lines()
        .filter(|line| line.starts_with("Warning: "))
        .collect();
    assert_eq!(
        warned,
        ["YouTube", "Website"].map(|name| format!(
            "Warning: HDR is lost for {name}: bright lights and vivid colors become ordinary."
        ))
    );
    for (request, converted) in requests.iter().zip([true, false, true, false]) {
        let filters = option(request, "-vf").unwrap();
        assert_eq!(filters.contains("tonemap"), converted, "{filters}");
        // The decoder of DNxHR says something else.
        assert!(filters.contains("colorspace=bt2020nc"), "{filters}");
    }
}

#[test]
fn only_a_copy_keeps_every_sound() {
    let video = montage().sounds(&["pcm_s16le", "pcm_s24le"]);
    let surround = video.with("/streams/1/channels", 6);
    let bench = bench("after-sounds", surround);
    let (run, requests) = convert(&bench, "share-anywhere,copy");
    says(
        &run.output,
        &[
            "Sound 1: PCM converted to AAC, in stereo\n",
            "Sound 2: left out, as most players only play the first one\n",
            "Sound 2: PCM converted to AAC\n",
        ],
    );
    let [share, copy] = &requests[..] else {
        panic!("two conversions");
    };
    assert!(asks(share, &["-ac:a:0", "2"]), "{share:?}");
    assert!(!share.iter().any(|word| word == "0:2"), "{share:?}");
    assert!(copy.iter().any(|word| word == "0:2"), "{copy:?}");
}

#[test]
fn a_use_that_fails_does_not_prevent_the_others() {
    let bench = bench("after-failure", montage()).ffmpeg_fails("libvpx-vp9", "No such luck");
    let (run, _) = convert(&bench, "youtube,website,copy");
    assert_eq!((run.exit, run.new_files.len()), (3, 2), "{}", run.output);
    says(
        &run.errors,
        &["a.mov was not converted for Website: ffmpeg stopped: No such luck\n"],
    );
}

#[test]
fn a_full_disk_on_the_way_is_said_clearly() {
    let message = "[vost#0:0/libx264 @ 0x55bf] Error submitting a packet to the muxer: \
                   No space left on device\n[out#0/mp4 @ 0x55bf] Error muxing a packet";
    let bench = bench("after-full", montage()).ffmpeg_fails("always", message);
    let (run, _) = convert(&bench, "youtube");
    assert_eq!((run.exit, run.new_files.len()), (1, 0));
    says(
        &run.errors,
        &["a.mov was not converted for YouTube: the disk is full\nNothing is left"],
    );
}

#[test]
fn a_use_that_cannot_be_made_does_not_refuse_the_others() {
    let bench = bench("after-refused", montage())
        .without_codec("vp9")
        .without_codec("hevc");
    let (run, _) = convert(&bench, "youtube,website");
    assert_eq!((run.exit, run.new_files.len()), (3, 1), "{}", run.output);
    let why = "a.mov cannot be converted for Website: this ffmpeg cannot write VP9.\n";
    says(&run.errors, &[why, "sudo dnf install ffmpeg"]);

    let alone = bench.run(&["after-editing", "--for", "website", "a.mov"], "y\n");
    assert_eq!((alone.exit, alone.new_files.len()), (1, 0));
    says(&alone.errors, &[why]);
    assert!(!alone.output.contains("[y/N]"), "{}", alone.output);
}

#[test]
fn several_videos_each_have_their_uses() {
    let bench = bench("after-several", montage()).video("b.mov", montage());
    let run = bench.run(
        &["after-editing", "--for", "tv,website", "a.mov", "b.mov"],
        "y\n",
    );
    assert_eq!((run.exit, run.new_files.len()), (0, 4), "{}", run.errors);
    says(
        &run.output,
        &[
            "Make these 4 files?",
            "File 3 of 4: b.mov, for TV\n",
            "2 of 2 videos converted.\n",
        ],
    );
}

/// A video that has some of its files is not one without any.
#[test]
fn videos_converted_in_part_are_counted_apart() {
    let bench = bench("after-part", montage())
        .video("b.mov", montage())
        .without_codec("vp9");
    let run = bench.run(
        &["after-editing", "--for", "tv,website", "a.mov", "b.mov"],
        "y\n",
    );
    assert_eq!((run.exit, run.new_files.len()), (3, 2), "{}", run.errors);
    let count = "0 of 2 videos wholly converted, 2 in part.\n";
    says(&run.output, &[count]);
}

#[test]
fn a_wrong_use_is_explained() {
    let bench = bench("after-wrong", montage());
    for (arguments, expected) in [
        (
            &["after-editing", "--for", "myspace", "a.mov"][..],
            "Unknown use: myspace. The uses are: share-anywhere, youtube,",
        ),
        (
            &["before-editing", "--for", "tv", "a.mov"],
            "--for is only for after-editing.",
        ),
        (
            &["after-editing", "--lighter", "a.mov"],
            "--lighter is only for before-editing.",
        ),
    ] {
        let run = bench.run(arguments, "y\n");
        assert_eq!(run.exit, 2);
        says(&run.errors, &[expected]);
    }
}

#[test]
fn only_a_copy_says_where_and_when_the_video_was_filmed() {
    let tags = serde_json::json!({ "creation_time": "2026-08-15T09:30:00.000000Z" });
    let bench = bench("where", montage().with("/format/tags", tags));
    let (_, conversions) = convert(&bench, "youtube,share-anywhere,website,copy");
    let leaves_out = |request: &Vec<OsString>| asks(request, &["-map_metadata", "-1"]);
    let kept: Vec<_> = conversions.iter().map(leaves_out).collect();
    assert_eq!(kept, [true, true, true, false]);
    // The names of the chapters can say as much, and their times remain without them.
    let no_chapters = |request: &Vec<OsString>| asks(request, &["-map_chapters", "-1"]);
    let chapters: Vec<_> = conversions.iter().map(no_chapters).collect();
    assert_eq!(chapters, kept);
    let dated = |request: &Vec<OsString>| request.iter().any(|word| word == "-metadata");
    let dated: Vec<_> = conversions.iter().map(dated).collect();
    assert_eq!(dated, [false, false, false, true]);
}

#[test]
fn says_that_a_copy_keeps_when_and_where_the_video_was_filmed() {
    let bench = bench("says-where", montage());
    let (copy, _) = convert(&bench, "copy");
    let (before, _) = copy.output.split_once("[y/N]").unwrap();
    says(
        before,
        &["when and where it was filmed", "choose another use"],
    );
    let (shared, _) = convert(&bench, "youtube");
    assert!(!shared.output.contains("filmed"), "{}", shared.output);
}
