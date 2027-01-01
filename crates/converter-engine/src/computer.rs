//! What this computer gives to a conversion: its processors, and the memory that is free now.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;

use rustix::fs::statvfs;

/// Of the memory of the computer, what is left to the other software that is open: it needs
/// more as soon as it is used. An eighth, within these limits, in bytes.
const LEFT_TO_OTHERS: std::ops::RangeInclusive<u64> = 500_000_000..=2_000_000_000;

#[derive(Debug, Clone)]
pub struct Computer {
    /// Where the files of the system are.
    root: PathBuf,
    pub(crate) processors: usize,
    /// In bytes, on any disk. None to ask the system.
    free_space: Option<u64>,
}

impl Computer {
    pub(crate) fn this() -> Self {
        // Those that this program can use, if a container has fewer.
        let processors = thread::available_parallelism().map_or(4, usize::from);
        Self {
            root: "/".into(),
            processors,
            free_space: None,
        }
    }

    /// Another one, for the tests: `root` has the files that the system would show. Each of its
    /// disks has this free space, in bytes.
    pub fn simulated(root: PathBuf, processors: usize, free_space: u64) -> Self {
        Self {
            root,
            processors,
            free_space: Some(free_space),
        }
    }

    /// What the user can still write in this folder, in bytes.
    pub(crate) fn free_space(&self, folder: &Path) -> Option<u64> {
        self.free_space.or_else(|| {
            let volume = statvfs(folder).ok()?;
            Some(volume.f_bavail.saturating_mul(volume.f_frsize))
        })
    }

    /// A file of the system, such as `proc/meminfo`.
    pub(crate) fn path(&self, file: &str) -> PathBuf {
        self.root.join(file)
    }

    /// The memory that a conversion can take now, in bytes. A container, or a group of programs
    /// such as the session, can have less than the computer.
    pub(crate) fn free_memory(&self) -> u64 {
        let of_computer = self.memory_of_computer().map(|(all, free)| {
            let (least, most) = LEFT_TO_OTHERS.into_inner();
            free.saturating_sub((all / 8).clamp(least, most))
        });
        let free = [of_computer, self.memory_of_groups()];
        // A system that says nothing of it is not known to be short.
        free.into_iter().flatten().min().unwrap_or(u64::MAX)
    }

    /// All of it, then what is free, or would be if the copies of files were let go.
    fn memory_of_computer(&self) -> Option<(u64, u64)> {
        let text = fs::read_to_string(self.root.join("proc/meminfo")).ok()?;
        let value = |name| {
            let line = text.lines().find_map(|line| line.strip_prefix(name))?;
            let kibibytes = line.trim().strip_suffix("kB")?.trim();
            Some(kibibytes.parse::<u64>().ok()? * 1024)
        };
        Some((value("MemTotal:")?, value("MemAvailable:")?))
    }

    /// The least that is left in the groups of processes that contain this one. None if none of
    /// them has a limit.
    fn memory_of_groups(&self) -> Option<u64> {
        let text = fs::read_to_string(self.root.join("proc/self/cgroup")).ok()?;
        let group = text.lines().find_map(|line| line.strip_prefix("0::/"))?;
        let group = self.root.join("sys/fs/cgroup").join(group);
        let groups = group.ancestors();
        let groups = groups.take_while(|group| *group != self.root.join("sys/fs"));
        groups.filter_map(memory_of_group).min()
    }
}

fn memory_of_group(group: &Path) -> Option<u64> {
    let read = |name| fs::read_to_string(group.join(name)).ok();
    // "max" without a limit. Over the second one, everything in the group slows down.
    let limits = ["memory.max", "memory.high"].into_iter().filter_map(read);
    let limit = limits.filter_map(|limit| limit.trim().parse::<u64>().ok());
    let limit = limit.min()?;
    let used: u64 = read("memory.current")?.trim().parse().ok()?;
    // Copies of files, which are let go when the memory is short.
    let text = read("memory.stat").unwrap_or_default();
    let copies = text.lines().filter_map(|line| line.split_once(' '));
    let copies = copies.filter(|(name, _)| matches!(*name, "inactive_file" | "active_file"));
    let copies: u64 = copies
        .filter_map(|(_, bytes)| bytes.parse::<u64>().ok())
        .sum();
    Some(limit.saturating_sub(used.saturating_sub(copies)))
}
