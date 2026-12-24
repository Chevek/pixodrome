use std::{env, fs, io};

/// What the engine may ask of the machine. The answers are raw data: their
/// interpretation belongs to the engine.
pub trait Machine {
    fn read_file(&self, path: &str) -> io::Result<String>;
    fn env_var(&self, name: &str) -> Option<String>;
}

/// The real system, read without root.
pub struct System;

impl Machine for System {
    fn read_file(&self, path: &str) -> io::Result<String> {
        fs::read_to_string(path)
    }

    fn env_var(&self, name: &str) -> Option<String> {
        env::var(name).ok()
    }
}
