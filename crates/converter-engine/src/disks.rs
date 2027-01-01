//! Where the new files go: what each disk can still take.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use rustix::fs::{statfs, statvfs};

use crate::Refusal;

/// FAT32, which many USB drives and memory cards have: 4 GiB, less one byte.
const FAT: u64 = 0x4d44;
const LARGEST_FILE_OF_FAT: u64 = u32::MAX as u64;

/// A disk that receives new files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Disk {
    /// The first folder that is used on it.
    pub folder: PathBuf,
    /// The estimated size of all that goes there, in bytes.
    pub needed: u64,
    /// What the user can still write, in bytes.
    pub free: u64,
    /// As the system numbers it. Two subvolumes of Btrfs count as two disks.
    device: u64,
    /// The size of the largest file, if it is known to be small.
    largest_file: Option<u64>,
}

impl Disk {
    pub fn is_large_enough(&self) -> bool {
        self.needed <= self.free
    }

    fn read(folder: &Path) -> Option<Self> {
        let volume = statvfs(folder).ok()?;
        Some(Self {
            folder: folder.to_owned(),
            needed: 0,
            free: volume.f_bavail.saturating_mul(volume.f_frsize),
            device: folder.metadata().ok()?.dev(),
            largest_file: largest_file(statfs(folder).ok()?.f_type as u64),
        })
    }

    fn check(&self, sizes: &[u64]) -> Result<(), Refusal> {
        let size = sizes.iter().copied().max().unwrap_or(0);
        match self.largest_file {
            Some(largest) if size > largest => Err(Refusal::TooLargeForDisk {
                folder: self.folder.clone(),
                size,
                largest,
            }),
            _ => Ok(()),
        }
    }
}

fn largest_file(file_system: u64) -> Option<u64> {
    (file_system == FAT).then_some(LARGEST_FILE_OF_FAT)
}

/// Adds the files of a video to what its disk receives, unless one is too large for it.
pub(crate) fn add(disks: &mut Vec<Disk>, folder: &Path, sizes: &[u64]) -> Result<(), Refusal> {
    let missing = || Refusal::FolderMissing(folder.to_owned());
    let mut disk = Disk::read(folder).ok_or_else(missing)?;
    disk.check(sizes)?;
    let needed = sizes.iter().copied().fold(0, u64::saturating_add);
    match disks.iter_mut().find(|known| known.device == disk.device) {
        Some(known) => known.needed = known.needed.saturating_add(needed),
        None => {
            disk.needed = needed;
            disks.push(disk);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only root can mount such a disk, so the whole command cannot be tried on one.
    #[test]
    fn a_file_over_4_gib_is_refused_on_fat32() {
        let disk = |file_system| Disk {
            folder: "/run/media/user/USB".into(),
            needed: 0,
            free: 64_000_000_000,
            device: 1,
            largest_file: largest_file(file_system),
        };
        let (fat, btrfs) = (disk(0x4d44), disk(0x9123_683e));
        assert_eq!(fat.check(&[1, 4_294_967_295]), Ok(()));
        assert_eq!(
            fat.check(&[1, 4_294_967_296]),
            Err(Refusal::TooLargeForDisk {
                folder: "/run/media/user/USB".into(),
                size: 4_294_967_296,
                largest: 4_294_967_295,
            })
        );
        assert_eq!(btrfs.check(&[4_294_967_296]), Ok(()));
    }
}
