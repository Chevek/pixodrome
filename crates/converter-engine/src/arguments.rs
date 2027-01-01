//! What is asked to `ffmpeg` for a file: the original, and all that is done with it.

use std::ffi::OsString;

use crate::tasks::Tasks;
use crate::tools::file_argument;
use crate::{Container, NewImage, Output, Video, encoder, filters};

/// The name of the new file comes after these arguments.
pub(crate) fn of(video: &Video, output: &Output, tasks: Tasks) -> Vec<OsString> {
    let mut arguments = Vec::<OsString>::new();
    arguments.extend(["-threads".into(), tasks.read.to_string().into()]);
    if output.image.is_none() {
        // Some containers, such as .mpg, do not say when each image is shown: a copy would show
        // them out of order.
        arguments.extend(["-fflags", "+genpts"].map(Into::into));
    }
    let image = output.image.as_ref();
    let card = image.and_then(|new| new.card.as_ref());
    if let Some(card) = card {
        arguments.extend(card.arguments().into_iter().map(Into::into));
    }
    let kept = image.is_some_and(|new| video.image.transparent && !new.loses_transparency);
    if let Some(decoder) = encoder::reader_of_transparency(&video.image.codec).filter(|_| kept) {
        arguments.extend(["-c:v", decoder].map(Into::into));
    }
    arguments.extend(["-i".into(), file_argument(&video.path)]);
    let mut add = |words: &[&str]| arguments.extend(words.iter().map(Into::into));

    // Only the image and the sounds: a container can refuse the rest, such as subtitles or
    // what a camera adds.
    let sounds = output.sounds.iter().map(|kept| kept.sound.index);
    for index in std::iter::once(video.image.index).chain(sounds) {
        add(&["-map", &format!("0:{index}")]);
    }
    match &output.image {
        None => {
            add(&["-c:v", "copy"]);
            if video.image.codec == "mpeg4" {
                // It has other names, which DaVinci Resolve is not known to read.
                add(&["-tag:v", "mp4v"]);
            }
            if video.image.codec == "h264" && !output.keeps_details() {
                // The messages beside the image: a camera can write there when and where it filmed.
                add(&["-bsf:v", "filter_units=remove_types=6"]);
            }
        }
        Some(new) => {
            for word in encoder(new, tasks.write) {
                add(&[&word]);
            }
            // ffmpeg repeats an image where one is missing, and turns the image by itself.
            add(&["-fps_mode", "cfr", "-r", &new.per_second.to_string()]);
            let sent = card.map(|card| card.last_filter(new.format.image.deep));
            let filters = filters::of(&video.image, new).into_iter().chain(sent);
            let filters = filters.collect::<Vec<_>>().join(",");
            if !filters.is_empty() {
                add(&["-vf", &filters]);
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
        if let Some(wish) = kept.wish {
            let kilobits = format!("{}k", wish.kilobits);
            add(&[&format!("-b:a:{number}"), &kilobits]);
            // All the services accept it.
            add(&[&format!("-ar:a:{number}"), "48000"]);
            if kept.channels() < kept.sound.channels {
                let channels = kept.channels().to_string();
                add(&[&format!("-ac:a:{number}"), &channels]);
            }
        }
    }
    let mut flags = String::new();
    if output.container == Container::Mp4 {
        // It can be played before the end of its download.
        flags += "+faststart";
    }
    let has_names = matches!(output.container, Container::Mp4 | Container::Mov);
    if has_names && video.names_of_apple && output.keeps_details() {
        // Only then: a title or a place under its usual name would become unknown to most players.
        flags += "+use_metadata_tags";
    }
    if !flags.is_empty() {
        add(&["-movflags", &flags]);
    }
    if !output.sounds.is_empty() && output.uses.is_empty() {
        // All in use, as an editor expects.
        add(&["-disposition:a", "default"]);
    }
    if !output.keeps_details() {
        // ffmpeg would copy where and when it was filmed, which the user may not want to share.
        add(&["-map_metadata", "-1", "-map_chapters", "-1"]);
    } else if let Some(filmed) = &video.filmed {
        // The only one that ffmpeg leaves out unless it is asked.
        add(&["-metadata", &format!("creation_time={filmed}")]);
    }
    add(&["-f", output.container.name()]);
    arguments
}

/// Which encoder writes the image, and how.
pub(crate) fn encoder(new: &NewImage, tasks: usize) -> Vec<String> {
    let mut words = vec!["-c:v".to_owned(), new.encoder.to_owned()];
    let mut add = |more: &[&str]| words.extend(more.iter().map(|word| (*word).to_owned()));
    let format = &new.format.image;
    for word in encoder::at_once(new, tasks) {
        add(&[&word]);
    }
    add(match (&new.card, &format.card) {
        (Some(_), Some(by_card)) => by_card.options,
        _ => format.options,
    });
    if let Some(pixels) = &new.pixels {
        add(&["-pix_fmt", pixels]);
    }
    add(new.options);
    let goal = new.goal.iter();
    for word in goal.flat_map(|goal| encoder::arguments(new, *goal)) {
        add(&[&word]);
    }
    words
}
