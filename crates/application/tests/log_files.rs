//! The files of the logs, in a real directory and without root. The real
//! `/var/log/pixodrome` is tried in `tests/containers/apply.sh`.

#[allow(dead_code)]
mod fake_computer;

use std::fs;
use std::io::Write;
use std::os::unix::fs::{PermissionsExt, symlink};

use fake_computer::TestDirectory;
use pixodrome_application::LogFile;

fn mode(path: &std::path::Path) -> u32 {
    fs::symlink_metadata(path).unwrap().permissions().mode() & 0o7777
}

#[test]
fn only_their_owner_can_read_them() {
    let test = TestDirectory::new();
    let logs = test.path().join("parent/logs");
    let mut log = LogFile::create(&logs).unwrap();
    log.write_all(b"text").unwrap();
    assert_eq!(fs::read(log.path()).unwrap(), b"text");
    assert_eq!((mode(&logs), mode(log.path())), (0o700, 0o600));
}

#[test]
fn the_last_ten_are_kept_with_the_files_of_others() {
    let test = TestDirectory::new();
    fs::write(test.path().join("notes.log"), "").unwrap();
    let mut paths = Vec::new();
    for _ in 0..13 {
        let log = LogFile::create(test.path()).unwrap();
        log.remove_older();
        paths.push(log.path().to_owned());
    }
    let kept: Vec<_> = paths.iter().map(|path| path.exists()).collect();
    assert_eq!(kept, [vec![false; 3], vec![true; 10]].concat());
    assert!(test.path().join("notes.log").exists());
}

#[test]
fn a_directory_that_another_user_could_change_is_refused() {
    let test = TestDirectory::new();
    let real = test.path().join("real");
    fs::create_dir(&real).unwrap();

    let link = test.path().join("link");
    symlink(&real, &link).unwrap();
    assert!(LogFile::create(&link).is_err());

    fs::set_permissions(&real, fs::Permissions::from_mode(0o777)).unwrap();
    assert!(LogFile::create(&real).is_err());
    assert_eq!(fs::read_dir(&real).unwrap().count(), 0);

    // Of root: this test does not run as root.
    assert!(LogFile::create("/usr".as_ref()).is_err());

    let file = test.path().join("file");
    fs::write(&file, "kept").unwrap();
    assert!(LogFile::create(&file).is_err());
    assert_eq!(fs::read(&file).unwrap(), b"kept");
}
