//! What Pixodrome takes out of a downloaded file before it is installed, to read its license:
//! often gigabytes, in a folder of the user that never outlives this program.
//!
//! A small shell waits beside it, and removes this folder however this program ends: Ctrl+C at a
//! question, a closed terminal, a crash. If the computer itself stops, [`remove_left`] does it the
//! next time.

use std::fs::{self, File};
use std::io;
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use pixodrome_engine::Machine;

/// How the name of such a folder begins, in the store.
const NAME: &str = "prepared-";

/// Waits for the end of its input, then removes the folder `$1`, and the store `$2` if nothing is
/// left in it. A preparation that outlives this program may still add a file at that moment.
const REMOVE: &str = r#"
trap '' HUP INT
read -r _
for _ in {1..60}; do rm -rf -- "$1" && break; sleep 1; done
rmdir --ignore-fail-on-non-empty -- "$2"
"#;

/// The folder of one preparation, which goes with it.
pub(crate) struct Prepared {
    folder: PathBuf,
    /// Tells another Pixodrome that this one still needs it.
    lock: Option<File>,
    /// `None` if it could not start: only the end of this value removes the folder then.
    remover: Option<Child>,
}

impl Prepared {
    /// An empty one, on the disk where software is installed for the user alone.
    pub(crate) fn create(machine: &dyn Machine) -> io::Result<Self> {
        let store = store(machine)?;
        fs::create_dir_all(&store)?;
        let mut number = 0_u32;
        loop {
            let folder = store.join(format!("{NAME}{}-{number}", std::process::id()));
            number += 1;
            match fs::create_dir(&folder) {
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                created => created?,
            }
            let lock = File::open(&folder).ok();
            // Some network disks have no lock: `remove_left` gets none either, and leaves it.
            let _ = lock.as_ref().map(File::lock_shared);
            // Until it was locked, another Pixodrome could take it for a folder left behind.
            if folder.is_dir() {
                let remover = remover(&folder, &store).ok();
                return Ok(Self {
                    folder,
                    lock,
                    remover,
                });
            }
        }
    }

    pub(crate) fn folder(&self) -> &Path {
        &self.folder
    }
}

impl Drop for Prepared {
    fn drop(&mut self) {
        self.lock = None;
        if let Some(remover) = &mut self.remover {
            remover.stdin = None;
            let _ = remover.wait();
        }
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn remover(folder: &Path, store: &Path) -> io::Result<Child> {
    Command::new("/usr/bin/bash")
        .args(["-p", "-c", REMOVE, "pixodrome-prepared"])
        .args([folder, store])
        .env("PATH", "/usr/bin:/usr/sbin")
        .current_dir("/")
        // The terminal sends Ctrl+C to its own group only.
        .process_group(0)
        .stdin(Stdio::piped())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
}

/// Removes what a preparation left when the computer stopped, but not what another Pixodrome is
/// using. To call each time that the user comes to apply something.
pub fn remove_left(machine: &dyn Machine) {
    let entries = store(machine).and_then(fs::read_dir);
    for entry in entries.into_iter().flatten().flatten() {
        let is_one = entry.file_name().to_string_lossy().starts_with(NAME);
        let folder = entry.path();
        if is_one && File::open(&folder).is_ok_and(|folder| folder.try_lock().is_ok()) {
            let _ = fs::remove_dir_all(folder);
        }
    }
}

/// Where Pixodrome keeps the software that belongs to the user. The catalogue names it too, whatever
/// `XDG_DATA_HOME` says.
fn store(machine: &dyn Machine) -> io::Result<PathBuf> {
    let home = machine.env_var("HOME").map(PathBuf::from);
    let home = home.filter(|home| home.is_absolute());
    let home = home.ok_or_else(|| io::Error::other("no home directory"))?;
    Ok(home.join(".local/share/pixodrome"))
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use pixodrome_engine::CommandOutput;

    use super::*;

    /// Only a home directory, a real one.
    struct Home(PathBuf);

    impl Home {
        fn new(name: &str) -> Self {
            let name = format!("pixodrome-prepared-test-{name}-{}", std::process::id());
            let home = std::env::temp_dir().join(name);
            fs::create_dir_all(&home).unwrap();
            Self(home)
        }
    }

    impl Drop for Home {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    impl Machine for Home {
        fn read_file(&self, _: &str) -> io::Result<String> {
            unreachable!()
        }
        fn read_bytes(&self, _: &str) -> io::Result<Vec<u8>> {
            unreachable!()
        }
        fn list_dir(&self, _: &str) -> io::Result<Vec<String>> {
            unreachable!()
        }
        fn env_var(&self, name: &str) -> Option<String> {
            assert_eq!(name, "HOME");
            self.0.to_str().map(str::to_owned)
        }
        fn now(&self) -> SystemTime {
            unreachable!()
        }
        fn run(&self, _: &str, _: std::time::Duration) -> io::Result<CommandOutput> {
            unreachable!()
        }
    }

    /// The end of this program closes the input of the shell, whatever ends it. Nothing else runs
    /// here then.
    #[test]
    fn the_folder_goes_even_if_this_program_is_killed() {
        let home = Home::new("killed");
        let mut prepared = Prepared::create(&home).unwrap();
        fs::write(prepared.folder().join("file"), "gigabytes").unwrap();
        let mut remover = prepared.remover.take().unwrap();
        assert!(prepared.folder().exists());
        drop(remover.stdin.take());
        assert!(remover.wait().unwrap().success());
        assert!(!home.0.join(".local/share/pixodrome").exists());
    }

    #[test]
    fn each_preparation_has_its_folder_that_the_others_leave() {
        let home = Home::new("others");
        let first = Prepared::create(&home).unwrap();
        let second = Prepared::create(&home).unwrap();
        assert_ne!(first.folder(), second.folder());
        remove_left(&home);
        assert!(first.folder().exists() && second.folder().exists());
        drop(first);
        assert!(second.folder().exists());
    }
}
