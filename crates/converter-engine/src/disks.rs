//! Where the new files go: what each disk can still take.

use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};

use rustix::fs::statfs;

use crate::{Computer, Refusal};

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
    /// What the work also needs there, in bytes: deleted after each file, so only the most
    /// counts.
    notes: u64,
    /// What the user can still write, in bytes.
    pub free: u64,
    /// As the system numbers it. Two subvolumes of Btrfs count as two disks.
    device: u64,
    /// The size of the largest file, if it is known to be small.
    largest_file: Option<u64>,
}

impl Disk {
    pub fn is_large_enough(&self) -> bool {
        self.needed_at_once() <= self.free
    }

    /// The new files, and what is only there during the work.
    pub fn needed_at_once(&self) -> u64 {
        self.needed.saturating_add(self.notes)
    }

    fn read(folder: &Path, computer: &Computer) -> Option<Self> {
        Some(Self {
            folder: folder.to_owned(),
            needed: 0,
            notes: 0,
            free: computer.free_space(folder)?,
            device: folder.metadata().ok()?.dev(),
            largest_file: largest_file(statfs(folder).ok()?.f_type as u64),
        })
    }

    fn check(&self, size: u64) -> Result<(), Refusal> {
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

/// Adds a file to what its disk receives, unless it is too large for it. `notes` is what its
/// making needs beside it.
pub(crate) fn add(
    disks: &mut Vec<Disk>,
    computer: &Computer,
    folder: &Path,
    size: u64,
    notes: u64,
) -> Result<(), Refusal> {
    let missing = || Refusal::FolderMissing(folder.to_owned());
    let mut disk = Disk::read(folder, computer).ok_or_else(missing)?;
    disk.check(size)?;
    match disks.iter_mut().find(|known| known.device == disk.device) {
        Some(known) => {
            known.needed = known.needed.saturating_add(size);
            known.notes = known.notes.max(notes);
        }
        None => {
            (disk.needed, disk.notes) = (size, notes);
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
            notes: 0,
            free: 64_000_000_000,
            device: 1,
            largest_file: largest_file(file_system),
        };
        let (fat, btrfs) = (disk(0x4d44), disk(0x9123_683e));
        assert_eq!(fat.check(4_294_967_295), Ok(()));
        assert_eq!(
            fat.check(4_294_967_296),
            Err(Refusal::TooLargeForDisk {
                folder: "/run/media/user/USB".into(),
                size: 4_294_967_296,
                largest: 4_294_967_295,
            })
        );
        assert_eq!(btrfs.check(4_294_967_296), Ok(()));
    }

    /// What two readings of a video write is deleted after each file.
    #[test]
    fn the_largest_notes_need_room_beside_all_the_files() {
        let mut disks = Vec::new();
        let (here, computer) = (Path::new("."), Computer::simulated("/".into(), 1, 100));
        for (size, notes) in [(10, 5), (20, 7), (30, 0)] {
            add(&mut disks, &computer, here, size, notes).unwrap();
        }
        let [disk] = &mut disks[..] else {
            panic!("{disks:?}");
        };
        assert_eq!((disk.needed, disk.needed_at_once()), (60, 67));
        disk.free = 66;
        assert!(!disk.is_large_enough());
        disk.free = 67;
        assert!(disk.is_large_enough());
    }
}
