//! The sentences about the uses of a finished video.

use pixodrome_converter_engine::{Output, Plan, Video};

use crate::text::{
    BECOMES_REGULAR, codec, format_name, left_out, name, names, place, size, sound_label,
};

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
        if output.size_varies() {
            text += "It can be much smaller or larger: it depends on what the video shows.\n";
        }
        text += &warnings(output);
    }
    text
}

fn contents(video: &Video, output: &Output) -> String {
    let mut text = String::new();
    if let Some(new) = &output.image {
        let (before, after) = (codec(&video.image.codec), format_name(new.format));
        let pixels = |(width, height)| format!("{width} × {height}");
        text += &format!(
            "Image: {before} converted to {after}, {}",
            pixels((new.width, new.height))
        );
        if output.is_reduced(video) {
            text += &format!(" (reduced from {})", pixels(video.image.upright()));
        }
        text += "\n";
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

fn warnings(output: &Output) -> String {
    let mut text = String::new();
    if output.image.as_ref().is_some_and(|new| new.loses_hdr) {
        text += &format!(
            "Warning: HDR is lost for {}: bright lights and vivid colors become ordinary.\n",
            names(&output.uses)
        );
    }
    for usage in &output.uses {
        if let Some(limit) = usage.size_limit {
            text += &format!(
                "Warning: {} accepts {} at most, and this version does not see to it yet: check \
                 the size of the new file.\n",
                usage.name,
                size(limit)
            );
        }
    }
    text
}
