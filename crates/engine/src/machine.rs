use std::{env, fs, io};

/// What the engine may ask of the machine. The answers are raw data: their
/// interpretation belongs to the engine.
pub trait Machine {
    fn read_file(&self, path: &str) -> io::Result<String>;
    /// For the files of the kernel and of the firmware that are not text.
    fn read_bytes(&self, path: &str) -> io::Result<Vec<u8>>;
    /// The names found in a directory, sorted.
    fn list_dir(&self, path: &str) -> io::Result<Vec<String>>;
    fn env_var(&self, name: &str) -> Option<String>;
}

/// The real system, read without root.
pub struct System;

impl Machine for System {
    fn read_file(&self, path: &str) -> io::Result<String> {
        fs::read_to_string(path)
    }

    fn read_bytes(&self, path: &str) -> io::Result<Vec<u8>> {
        fs::read(path)
    }

    fn list_dir(&self, path: &str) -> io::Result<Vec<String>> {
        let mut names = fs::read_dir(path)?
            .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
            .collect::<io::Result<Vec<_>>>()?;
        names.sort();
        Ok(names)
    }

    fn env_var(&self, name: &str) -> Option<String> {
        env::var(name).ok()
    }
}
