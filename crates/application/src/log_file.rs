//! Where the logs are: one file per application, for its owner only.

use std::fs::{DirBuilder, File};
use std::io::{self, ErrorKind, Write};
use std::os::fd::OwnedFd;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rustix::fs::{AtFlags, Dir, Mode, OFlags, fstat, open, openat, unlinkat};
use rustix::process::geteuid;

/// How many are kept in a directory, the current one included.
const KEPT: usize = 10;

/// The file of one application. Flushing it waits for the disk.
pub struct LogFile {
    file: File,
    /// Everything goes through it: its path could lead elsewhere later.
    directory: OwnedFd,
    name: String,
    path: PathBuf,
}

impl LogFile {
    /// Creates a file in this directory, opened as [`open_directory`] says.
    pub fn create(directory: &Path) -> io::Result<Self> {
        let opened = open_directory(directory)?;
        // CLOEXEC: the commands must not inherit it. EXCL: never an existing file.
        let flags = OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC;
        let (file, name) = loop {
            let name = file_name(SystemTime::now());
            match openat(&opened, &name, flags, Mode::RUSR | Mode::WUSR) {
                Ok(file) => break (File::from(file), name),
                // Another application, in the same millisecond.
                Err(rustix::io::Errno::EXIST) => thread::sleep(Duration::from_millis(1)),
                Err(error) => return Err(error.into()),
            }
        };
        Ok(Self {
            file,
            directory: opened,
            path: directory.join(&name),
            name,
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Keeps the last ten logs of the directory. One that cannot be removed is
    /// left there: this one matters more.
    pub fn remove_older(&self) {
        let Ok(entries) = Dir::read_from(&self.directory) else {
            return;
        };
        let mut names: Vec<_> = entries
            .filter_map(|entry| Some(entry.ok()?.file_name().to_str().ok()?.to_owned()))
            .filter(|name| is_file_name(name) && *name != self.name)
            .collect();
        names.sort();
        let extra = (names.len() + 1).saturating_sub(KEPT);
        for name in &names[..extra] {
            let _ = unlinkat(&self.directory, name, AtFlags::empty());
        }
    }

    /// Removes it: nothing was applied.
    pub(crate) fn discard(self) {
        let _ = unlinkat(&self.directory, &self.name, AtFlags::empty());
    }
}

impl Write for LogFile {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.file.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.file.sync_data()
    }
}

/// Opens this directory, itself created if it is missing. Follows no symbolic link
/// there, and refuses a directory that another user owns or can change: a file could
/// be put there to be overwritten.
pub(crate) fn open_directory(directory: &Path) -> io::Result<OwnedFd> {
    let mut builder = DirBuilder::new();
    builder.recursive(true).mode(0o700).create(directory)?;
    let flags = OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC | OFlags::RDONLY;
    let opened = open(directory, flags, Mode::empty())?;
    let status = fstat(&opened)?;
    if status.st_uid != geteuid().as_raw() || status.st_mode & 0o022 != 0 {
        return Err(io::Error::new(
            ErrorKind::PermissionDenied,
            "another user can change its directory",
        ));
    }
    Ok(opened)
}

/// `2026-12-25_013211.042.log`: in UTC, so that their order is that of time.
fn file_name(time: SystemTime) -> String {
    let [date, time, milliseconds] = utc(time);
    format!("{date}_{}.{milliseconds}.log", time.replace(':', ""))
}

fn is_file_name(name: &str) -> bool {
    const SHAPE: &[u8] = b"0000-00-00_000000.000.log";
    name.len() == SHAPE.len()
        && name.bytes().zip(SHAPE).all(|(byte, shape)| match shape {
            b'0' => byte.is_ascii_digit(),
            _ => byte == *shape,
        })
}

/// The date, the time and the milliseconds.
pub(crate) fn utc(time: SystemTime) -> [String; 3] {
    let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
    let (days, seconds) = (since.as_secs() / 86_400, since.as_secs() % 86_400);
    // Years that start in March: the leap day is then their last one. An era is
    // 400 years, and 719 468 days separate 0000-03-01 from 1970-01-01.
    let days = days + 719_468;
    let (era, day) = (days / 146_097, days % 146_097);
    let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let day = day - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    let year = era * 400 + year + next;
    let (hours, minutes) = (seconds / 3_600, seconds / 60 % 60);
    [
        format!("{year:04}-{month:02}-{day:02}"),
        format!("{hours:02}:{minutes:02}:{:02}", seconds % 60),
        format!("{:03}", since.subsec_millis()),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_are_those_of_the_date_command() {
        // From `date -u -d @SECONDS`.
        for (seconds, expected) in [
            (0, "1970-01-01_000000.000.log"),
            (951_782_400, "2000-02-29_000000.000.log"),
            (1_798_161_131, "2026-12-25_011211.000.log"),
            (1_798_761_599, "2026-12-31_235959.000.log"),
            (1_835_395_200, "2028-02-29_000000.000.log"),
        ] {
            let name = file_name(UNIX_EPOCH + Duration::from_secs(seconds));
            assert_eq!(name, expected);
            assert!(is_file_name(&name));
        }
    }
}
