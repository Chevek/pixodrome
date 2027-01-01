//! Which files to make from a video, and what prevents it. Nothing is written.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use rustix::fs::{Access, access};

use crate::before_editing::{self, ImageReason, KeptSound, Plan, Quality};
use crate::describe::{Container, Sound};
use crate::files::{Name, folder_of};
use crate::tools::Codecs;
use crate::{Format, Refusal, Video};

/// What the user wants to do with a video.
#[derive(Debug, Clone, Copy)]
pub enum Wanted {
    /// A file that DaVinci Resolve reads.
    BeforeEditing(Quality),
}

#[derive(Debug, Clone, Copy)]
pub struct Request<'a> {
    pub wanted: Wanted,
    /// Where the new files go: beside the original without one.
    pub folder: Option<&'a Path>,
}

#[derive(Debug)]
pub struct Decision {
    /// None if the video is already as wanted: there is nothing to do.
    pub outputs: Vec<Output>,
    /// The sounds that nothing here can read: no new file has them.
    pub left_out: Vec<Sound>,
}

/// A file to make.
#[derive(Debug)]
pub struct Output {
    /// What the image is converted to, and why. None if it is copied as it is.
    pub image: Option<(&'static Format, ImageReason)>,
    /// In the order of the video.
    pub sounds: Vec<KeptSound>,
    pub file: PathBuf,
    /// Estimated, in bytes.
    pub size: u64,
    /// The size with the other [`Quality`]. None if it would change nothing.
    pub other_size: Option<u64>,
    pub(crate) container: Container,
    pub(crate) name: Name,
}

/// For one video. [`crate::prepare`] decides what depends on the others: whether there is
/// enough space, and another name if one of them already has this one.
pub(crate) fn decide(
    video: &Video,
    request: Request,
    codecs: &Codecs,
) -> Result<Decision, Refusal> {
    let Wanted::BeforeEditing(quality) = request.wanted;
    let plan = before_editing::plan(video, quality, codecs)?;
    if plan.already_read {
        return Ok(Decision {
            outputs: Vec::new(),
            left_out: plan.left_out,
        });
    }
    let folder = request.folder.unwrap_or_else(|| folder_of(&video.path));
    check_folder(folder)?;
    let size = before_editing::size(video, &plan);
    let other_size = before_editing::other_size(video, &plan, quality);
    let Plan {
        image,
        sounds,
        left_out,
        container,
        ..
    } = plan;
    let extension = container.extension();
    let name = Name::new(&video.path, folder, "DaVinci Resolve", extension);
    Ok(Decision {
        outputs: vec![Output {
            image,
            sounds,
            file: name.available(&BTreeSet::new()),
            size,
            other_size,
            container,
            name,
        }],
        left_out,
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
