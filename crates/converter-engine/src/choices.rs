//! What the user can choose, and what this computer cannot make of it.

use crate::formats::BEFORE_EDITING;
use crate::other_formats::OTHER_FORMATS;
use crate::uses::USES;
use crate::{Container, Format, Refusal, Tools, Use, encoder};

/// In the order in which they are shown.
#[derive(Debug)]
pub struct Choices {
    /// The formats that DaVinci Resolve reads. The first one is made without any choice.
    pub before_editing: Vec<Choice>,
    /// What to do with a finished video. The first one is for who does not choose.
    pub uses: Vec<Choice>,
    /// The formats of a finished video, each for some devices.
    pub other_formats: Vec<Choice>,
}

#[derive(Debug)]
pub struct Choice {
    /// What the user types, which never changes.
    pub code: &'static str,
    /// In English.
    pub name: &'static str,
    /// What holds the image and the sounds.
    pub container: Container,
    /// A usual computer needs many times longer to make it than to play it.
    pub very_slow: bool,
    /// Why this `ffmpeg` cannot make it: it is then not to be offered.
    pub refusal: Option<Refusal>,
}

/// Refused as a whole without a working `ffmpeg`.
pub fn choices(tools: &Tools) -> Result<Choices, Refusal> {
    let codecs = tools.codecs()?;
    let choice = |code, name, formats: &[&'static Format]| {
        let encoders = || formats.iter().map(|format| encoder::choose(format));
        let sounds = formats.iter().map(|format| format.sound.encoder);
        let missing = encoders()
            .chain(sounds)
            .find(|encoder| !codecs.can_write(encoder));
        Choice {
            code,
            name,
            container: formats[0].container,
            very_slow: encoders().any(encoder::is_very_slow),
            refusal: missing.map(|encoder| Refusal::CannotWrite { encoder }),
        }
    };
    let of_use = |usage: &'static Use| {
        let wishes = [Some(&usage.image), usage.above_1080p.as_ref()];
        let formats: Vec<_> = wishes
            .into_iter()
            .flatten()
            .map(|wish| wish.format)
            .collect();
        choice(usage.code, usage.name, &formats)
    };
    let of_format = |format: &'static Format| choice(format.code, format.name, &[format]);
    Ok(Choices {
        before_editing: BEFORE_EDITING.into_iter().map(of_format).collect(),
        uses: USES.into_iter().map(of_use).collect(),
        other_formats: OTHER_FORMATS.into_iter().map(of_use).collect(),
    })
}
