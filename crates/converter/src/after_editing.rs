//! The sentences about the uses of a finished video.

use pixodrome_converter_engine::{Limit, Output, Plan, Use, Video};

use crate::text::{
    BECOMES_REGULAR, SIZE_VARIES, at_most, codec, left_out, name, names, place, size, sound_label,
    worker,
};

/// Measured: documentations/recherche-convertisseur.md, "Tailles et durées".
const SLOW: &str = "on an ordinary computer, much longer than the video lasts.";

const KEEPS_DETAILS: &str = "This copy keeps what the video says of itself, such as when and where it was filmed. \
                             To share it, choose another use: they leave this out.\n";

/// What will be made, before the question.
pub fn decision(plan: &Plan) -> String {
    let Plan { video, decision } = plan;
    let mut text = format!("Video: {}\n", name(&video.path)) + &left_out(plan);
    for output in &decision.outputs {
        text += &format!("\nNew file: {}\n", place(&output.file));
        if output.uses.len() > 1 {
            let uses = names(&output.uses);
            text += &format!("One file is enough for {uses}: they need the same.\n");
        }
        text += &contents(video, output);
        text += &format!("Estimated size: {}\n", size(output.size));
        text += match (output.size_varies(), output.limits.is_empty()) {
            (false, _) => "",
            (true, true) => SIZE_VARIES,
            (true, false) => "It depends on what the video shows, but stays under the limit.\n",
        };
        for (usage, limit) in &output.limits {
            text += &limit_of(usage, limit);
        }
        if output.is_read_twice() {
            text += "The video is read twice, to give more room to its busiest moments.\n";
        }
        if output.keeps_details() {
            text += KEEPS_DETAILS;
        }
        text += &warnings(output);
    }
    text
}

fn contents(video: &Video, output: &Output) -> String {
    let mut text = String::new();
    if output.image.is_none() {
        let image = codec(&video.image.codec);
        text += &format!("Image: {image}, copied as it is\n");
    }
    if let Some(new) = &output.image {
        let (before, after) = (codec(&video.image.codec), new.format.name);
        let pixels = |(width, height)| format!("{width} × {height}");
        text += &format!(
            "Image: {before} converted to {after}, {}",
            pixels((new.width, new.height))
        );
        if output.is_reduced(video) {
            text += &format!(" (reduced from {})", pixels(video.image.upright()));
        }
        text += "\n";
        let why = match output.lacks_card {
            true => ": no graphics card here can write this",
            false => "",
        };
        text += &format!("Converted by {}{why}\n", worker(new.card.as_ref()));
        let (before, after) = (video.image.per_second, new.per_second);
        if before != after {
            let (before, after) = (before.per_second(), after.per_second());
            text += &format!("{after:.0} images per second instead of {before:.0}\n");
        }
    }
    if video.image.irregular {
        text += BECOMES_REGULAR;
    }
    for kept in &output.sounds {
        let label = sound_label(video, &kept.sound);
        let before = codec(&kept.sound.codec);
        text += &match kept.encoder {
            None => format!("{label}: {before}, copied as it is"),
            Some(encoder) => format!("{label}: {before} converted to {}", codec(encoder)),
        };
        if kept.channels() < kept.sound.channels {
            text += match kept.channels() {
                2 => ", in stereo",
                _ => ", with fewer channels",
            };
        }
        text += "\n";
    }
    for sound in &output.other_sounds {
        let label = sound_label(video, sound);
        text += &format!("{label}: left out, as most players only play the first one\n");
    }
    text
}

fn limit_of(usage: &Use, limit: &Limit) -> String {
    let (name, bytes) = (usage.name, size(limit.bytes));
    match limit.checked {
        Some(day) => format!(
            "Limit of {name}: {bytes}, as its site said on {day}. Another one, as with a \
             subscription: --limit {}=SIZE\n",
            usage.code
        ),
        None => format!("Limit of {name}: {bytes}, as you asked\n"),
    }
}

fn warnings(output: &Output) -> String {
    let mut text = String::new();
    if let (Some(good_up_to), Some(limit)) = (output.good_up_to, output.smallest_limit()) {
        text += &format!(
            "Warning: the image will look bad for {}: this video is too long for {}. Up to about {}, it \
             stays good.\n",
            names(&output.uses),
            size(limit),
            at_most(good_up_to)
        );
        if !output.is_read_twice() {
            text += "With --read-twice, its busiest moments look better, but it takes longer.\n";
        }
    }
    if let Some(new) = &output.image {
        let uses = names(&output.uses);
        if new.loses_hdr {
            text += &format!(
                "Warning: HDR is lost for {uses}: bright lights and vivid colors become ordinary.\n"
            );
        }
        if new.loses_transparency {
            text += &format!("Warning: what is transparent becomes opaque for {uses}.\n");
        }
        if new.is_very_slow() {
            text += &format!(
                "Warning: {} is very slow to make: {SLOW}\n",
                new.format.name
            );
        }
    }
    text
}
