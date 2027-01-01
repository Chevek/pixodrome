//! Where the new files go: their name, and the unfinished file, renamed once it is whole.

use std::ffi::{OsStr, OsString};
use std::fs::{self, File};
use std::io::{self, ErrorKind};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::io::Errno;

/// What the system accepts for a name, in bytes.
const LONGEST_NAME: usize = 255;
const UNFINISHED: &str = ".unfinished";

/// The name of a new file, which gets a number if it is taken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Name {
    folder: PathBuf,
    /// Without its number nor its extension.
    start: OsString,
    extension: &'static str,
}

impl Name {
    /// The name of the original, then what the new file is for.
    pub fn new(original: &Path, folder: &Path, purpose: &str, extension: &'static str) -> Self {
        let end = format!(" - {purpose}");
        let longest_end = format!("{end} (999).{extension}{UNFINISHED}");
        let stem = original.file_stem().unwrap_or_default().as_bytes();
        let mut kept = stem.len().min(LONGEST_NAME - longest_end.len());
        // Not in the middle of a character of UTF-8.
        while stem.get(kept).is_some_and(|byte| byte & 0xc0 == 0x80) {
            kept -= 1;
        }
        let mut start = OsStr::from_bytes(&stem[..kept]).to_owned();
        start.push(end);
        Self {
            folder: folder.to_owned(),
            start,
            extension,
        }
    }

    /// The paths to try, in order.
    fn candidates(&self) -> impl Iterator<Item = PathBuf> {
        (1_u32..).map(|number| {
            let mut name = self.start.clone();
            if number > 1 {
                name.push(format!(" ({number})"));
            }
            name.push(format!(".{}", self.extension));
            self.folder.join(name)
        })
    }

    /// The first name that nothing has.
    pub fn available(&self) -> PathBuf {
        self.candidates()
            .find(|path| !is_taken(path))
            .expect("the numbers do not end")
    }
}

/// Even by a link to nothing.
fn is_taken(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// The folder of a file, which can be given by its name alone.
pub(crate) fn folder_of(file: &Path) -> &Path {
    match file.parent() {
        Some(folder) if folder != OsStr::new("") => folder,
        _ => Path::new("."),
    }
}

/// A file in progress, whose name says so. It is deleted unless [`Unfinished::finish`] gives
/// it its final name.
pub(crate) struct Unfinished {
    path: PathBuf,
    finished: bool,
}

impl Unfinished {
    pub fn create(name: &Name) -> io::Result<Self> {
        for path in name.candidates() {
            let mut path = path.into_os_string();
            path.push(UNFINISHED);
            let path = PathBuf::from(path);
            match File::create_new(&path) {
                // Another conversion, or one that a power cut ended: not ours to overwrite.
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
                Ok(_) => {
                    return Ok(Self {
                        path,
                        finished: false,
                    });
                }
            }
        }
        unreachable!("the numbers do not end")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Its final name, and its size.
    pub fn finish(mut self, name: &Name) -> io::Result<(PathBuf, u64)> {
        let whole = File::open(&self.path)?;
        // Before its final name, which would otherwise be a lie after a power cut.
        whole.sync_all()?;
        let size = whole.metadata()?.len();
        loop {
            let file = name.available();
            match rename_to_free(&self.path, &file) {
                // Taken just now: another number.
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
                Ok(()) => {
                    self.finished = true;
                    return Ok((file, size));
                }
            }
        }
    }
}

impl Drop for Unfinished {
    fn drop(&mut self) {
        if !self.finished {
            let _ = fs::remove_file(&self.path);
        }
    }
}

/// Fails if the new name is taken, where the usual renaming would overwrite it.
fn rename_to_free(from: &Path, to: &Path) -> io::Result<()> {
    match renameat_with(CWD, from, CWD, to, RenameFlags::NOREPLACE) {
        // Some file systems cannot promise it, such as those of a network.
        Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) if is_taken(to) => {
            Err(ErrorKind::AlreadyExists.into())
        }
        Err(Errno::INVAL | Errno::NOSYS | Errno::NOTSUP) => fs::rename(from, to),
        result => Ok(result?),
    }
}
