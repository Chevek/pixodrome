//! The sentences about the uses of a finished video.

use pixodrome_converter_engine::{Output, Plan, Use, Video};

use crate::text::{
    BECOMES_REGULAR, codec, format_name, left_out, name, place, size, sound_label,
};

/// What will be made, before the question.
pub fn decision(plan: &Plan) -> String {
    let Plan { video, decision } = plan;
    let mut text = format!("Video: {}\n", name(&video.path));
    for output in &decision.outputs {
        text += &format!("\nNew file: {}\n", place(&output.file));
        text += &contents(video, output);
        text += &format!("Estimated size: {}\n", size(output.size));
        if output.size_varies() {
            text += "It can be much smaller or larger: it depends on what the video shows.\n";
        }
    }
    text + &left_out(plan)
}

fn contents(video: &Video, output: &Output) -> String {
    let mut text = String::new();
    if let Some(new) = &output.image {
        let (before, after) = (codec(&video.image.codec), format_name(new.format));
        let (width, height) = (new.width, new.height);
        text += &format!("Image: {before} converted to {after}, {width} × {height}\n");
    }
    for kept in &output.sounds {
        let label = sound_label(video, &kept.sound);
        let (before, after) = (&kept.sound.codec, kept.encoder.unwrap_or(&kept.sound.codec));
        text += &format!("{label}: {} converted to {}\n", codec(before), codec(after));
    }
    text
}
