//! Second time: which files to make from a video, and what prevents it. Nothing is written.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rustix::fs::{Access, access};

use crate::files::{Name, folder_of};
use crate::tools::Codecs;
use crate::{Format, Refusal, Video};

/// What the user wants to do with a video.
#[derive(Debug, Clone, Copy)]
pub enum Wanted {
    /// A file that DaVinci Resolve reads.
    BeforeEditing(&'static Format),
}

#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub wanted: Wanted,
    /// Where the new files go: beside the original without one.
    pub folder: Option<&'a Path>,
}

#[derive(Debug)]
pub struct Decision {
    pub outputs: Vec<Output>,
}

/// A file to make.
#[derive(Debug)]
pub struct Output {
    pub format: &'static Format,
    pub file: PathBuf,
    /// Estimated, in bytes.
    pub size: u64,
    pub(crate) name: Name,
}

/// For one video. What depends on the others of the batch is decided there: the free space,
/// and another name if one of them already has this one.
pub(crate) fn decide(
    video: &Video,
    request: Request,
    codecs: &Codecs,
) -> Result<Decision, Refusal> {
    let Wanted::BeforeEditing(format) = request.wanted;
    let folder = request.folder.unwrap_or_else(|| folder_of(&video.path));
    check_folder(folder)?;
    check_codecs(video, format, codecs)?;
    let name = Name::new(&video.path, folder, "DaVinci Resolve", format.extension);
    Ok(Decision {
        outputs: vec![Output {
            format,
            file: name.available(&BTreeSet::new()),
            size: size(video, format),
            name,
        }],
    })
}

fn check_folder(folder: &Path) -> Result<(), Refusal> {
    if !folder.is_dir() {
        return Err(Refusal::FolderMissing(folder.to_owned()));
    }
    // Also refused on a card that is locked against writing.
    access(folder, Access::WRITE_OK | Access::EXEC_OK)
        .map_err(|_| Refusal::FolderNotWritable(folder.to_owned()))
}

fn check_codecs(video: &Video, format: &Format, codecs: &Codecs) -> Result<(), Refusal> {
    let sounds = video.sounds.iter().map(|sound| &sound.codec);
    let mut read = std::iter::once(&video.image.codec).chain(sounds);
    if let Some(codec) = read.find(|codec| !codecs.can_read(codec)) {
        return Err(Refusal::CannotRead {
            codec: codec.clone(),
        });
    }
    let written = [format.image.encoder, format.sound.encoder];
    match written.into_iter().find(|name| !codecs.can_write(name)) {
        Some(encoder) => Err(Refusal::CannotWrite { encoder }),
        None => Ok(()),
    }
}

fn size(video: &Video, format: &Format) -> u64 {
    let seconds = video.duration.as_secs_f64();
    let image = format.image.size.bytes(&video.image, seconds);
    let sounds = video.sounds.iter();
    sounds
        .map(|sound| format.sound.size.bytes(sound, seconds))
        .fold(image, u64::saturating_add)
}
