//! Second time: which files to make from a video, and what prevents it. Nothing is written.

use std::path::{Path, PathBuf};

use rustix::fs::{Access, access, statvfs};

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
    /// The bytes left where they go.
    pub free: u64,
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

pub fn decide(video: &Video, request: Request, codecs: &Codecs) -> Result<Decision, Refusal> {
    let Wanted::BeforeEditing(quality) = request.wanted;
    let plan = before_editing::plan(video, quality, codecs)?;
    let folder = request.folder.unwrap_or_else(|| folder_of(&video.path));
    if plan.already_read {
        return Ok(Decision {
            outputs: Vec::new(),
            left_out: plan.left_out,
            free: free_space(folder)?,
        });
    }
    check_folder(folder)?;
    let size = before_editing::size(video, &plan);
    let other_size = before_editing::other_size(video, &plan, quality);
    let free = free_space(folder)?;
    if size > free {
        return Err(Refusal::NotEnoughSpace {
            folder: folder.to_owned(),
            needed: size,
            free,
        });
    }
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
            file: name.available(),
            size,
            other_size,
            container,
            name,
        }],
        left_out,
        free,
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

/// What the user can still write in this folder, in bytes.
fn free_space(folder: &Path) -> Result<u64, Refusal> {
    let volume = statvfs(folder).map_err(|_| Refusal::FolderMissing(folder.to_owned()))?;
    Ok(volume.f_bavail.saturating_mul(volume.f_frsize))
}
