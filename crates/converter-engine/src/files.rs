//! Where the new files go: their name, and the unfinished file, renamed once it is whole.

use std::collections::BTreeSet;
use std::ffi::{OsStr, OsString};
use std::fs::{self, File, TryLockError};
use std::io::{self, ErrorKind};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use rustix::fs::{CWD, RenameFlags, renameat_with};
use rustix::io::Errno;

/// What the system accepts for a name, in bytes.
const LONGEST_NAME: usize = 255;
const UNFINISHED: &str = ".unfinished";
/// What is written beside an unfinished file, only to make it.
const NOTES: &str = ".notes";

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
        let longest_end = format!("{end} (999).{extension}{NOTES}{UNFINISHED}");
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

    /// The first name that nothing has, nor will have: `promised` has the [`same_path`] of
    /// each new file of the same batch.
    pub fn available(&self, promised: &BTreeSet<PathBuf>) -> PathBuf {
        self.candidates()
            .find(|path| !is_taken(path) && !promised.contains(&same_path(path)))
            .expect("the numbers do not end")
    }

    /// Whether this is the name of such a file before its end, whatever its number.
    pub fn is_unfinished(&self, path: &Path) -> bool {
        let name = path.file_name().unwrap_or_default().as_bytes();
        name.starts_with(self.start.as_bytes()) && name.ends_with(UNFINISHED.as_bytes())
    }
}

/// Even by a link to nothing.
fn is_taken(path: &Path) -> bool {
    path.symlink_metadata().is_ok()
}

/// The same for all the ways to name a file, which may not exist yet.
pub(crate) fn same_path(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| {
        let folder = folder_of(path);
        let folder = folder.canonicalize().unwrap_or_else(|_| folder.to_owned());
        folder.join(path.file_name().unwrap_or_default())
    })
}

/// Whether no conversion in progress writes this unfinished file. Some file systems cannot
/// tell, such as those of a network: it then seems left over.
pub(crate) fn is_left_over(unfinished: &Path) -> bool {
    let lock = File::open(unfinished).map(|file| file.try_lock_shared());
    !matches!(lock, Ok(Err(TryLockError::WouldBlock)))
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
    /// Locked until the end, for [`is_left_over`].
    file: File,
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
                Ok(file) => {
                    let _ = file.try_lock();
                    return Ok(Self {
                        path,
                        file,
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

    /// In bytes, so far.
    pub fn size(&self) -> io::Result<u64> {
        Ok(self.file.metadata()?.len())
    }

    /// Gives it the name that was decided, or another number if it is taken since. Its final
    /// name, and its size.
    pub fn finish(mut self, decided: &Path, name: &Name) -> io::Result<(PathBuf, u64)> {
        // Before its final name, which would otherwise be a lie after a power cut.
        self.file.sync_all()?;
        let size = self.size()?;
        let mut file = decided.to_owned();
        loop {
            match rename_to_free(&self.path, &file) {
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {
                    file = name.available(&BTreeSet::new());
                }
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

/// A folder for what is written only to make a file, which can be too large for `/tmp`, in
/// memory. It is deleted with all that it contains.
#[derive(Debug)]
pub(crate) struct UnfinishedFolder {
    path: PathBuf,
    /// Locked until the end, for [`is_left_over`].
    _lock: Option<File>,
}

impl UnfinishedFolder {
    pub fn create(name: &Name) -> io::Result<Self> {
        for path in name.candidates() {
            let mut path = path.into_os_string();
            path.push(NOTES);
            path.push(UNFINISHED);
            let path = PathBuf::from(path);
            match fs::create_dir(&path) {
                // Not ours.
                Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
                Err(error) => return Err(error),
                Ok(()) => {
                    let lock = File::open(&path).ok();
                    if let Some(folder) = &lock {
                        let _ = folder.try_lock();
                    }
                    return Ok(Self { path, _lock: lock });
                }
            }
        }
        unreachable!("the numbers do not end")
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for UnfinishedFolder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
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
