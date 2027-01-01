//! What is asked to `ffmpeg` for a file: the original, and all that is done with it.

use std::ffi::OsString;

use crate::tools::file_argument;
use crate::{Output, Video};

/// The name of the new file comes after these arguments.
pub(crate) fn of(video: &Video, output: &Output) -> Vec<OsString> {
    let mut arguments = Vec::<OsString>::new();
    if output.image.is_none() {
        // Some containers, such as .mpg, do not say when each image is shown: a copy would show
        // them out of order.
        arguments.extend(["-fflags", "+genpts"].map(Into::into));
    }
    arguments.extend(["-i".into(), file_argument(&video.path)]);
    let mut add = |words: &[&str]| arguments.extend(words.iter().map(Into::into));

    // Only the image and the sounds: a container can refuse the rest, such as subtitles or
    // what a camera adds.
    let sounds = output.sounds.iter().map(|kept| kept.sound.index);
    for index in std::iter::once(video.image.index).chain(sounds) {
        add(&["-map", &format!("0:{index}")]);
    }
    match output.image {
        None => {
            add(&["-c:v", "copy"]);
            if video.image.codec == "mpeg4" {
                // It has other names, which DaVinci Resolve is not known to read.
                add(&["-tag:v", "mp4v"]);
            }
        }
        Some((format, _)) => {
            add(&["-c:v", format.image.encoder]);
            add(format.image.options);
            // ffmpeg repeats an image where one is missing, and turns the image by itself.
            add(&[
                "-fps_mode",
                "cfr",
                "-r",
                &video.image.per_second.to_string(),
            ]);
            if let Some("smpte170m" | "bt470bg" | "fcc" | "smpte240m" | "gbr") =
                video.image.colours.as_deref()
            {
                // DNxHR always announces BT.709 for what is not HDR: without this, a red would
                // become orange.
                add(&["-vf", "scale=out_color_matrix=bt709"]);
            }
        }
    }
    for (number, kept) in output.sounds.iter().enumerate() {
        add(&[&format!("-c:a:{number}"), kept.encoder.unwrap_or("copy")]);
        if kept.encoder.is_some() {
            // Silence where the sound is missing, such as when it starts after the image.
            let filter = "aresample=async=1:first_pts=0";
            add(&[&format!("-filter:a:{number}"), filter]);
        }
    }
    if !output.sounds.is_empty() {
        // All in use, as an editor expects.
        add(&["-disposition:a", "default"]);
    }
    add(&["-f", output.container.name()]);
    arguments
}
