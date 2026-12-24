//! The fake machine: the only test point of the engine and of the command.

use std::collections::HashMap;
use std::io;

use pixodrome_engine::Machine;

/// A simulated machine. Any access that the test did not describe panics, so a
/// forgotten one is noticed at once.
#[derive(Default)]
pub struct FakeMachine {
    files: HashMap<String, Result<String, io::ErrorKind>>,
    environment: HashMap<String, Option<String>>,
}

impl FakeMachine {
    /// Fedora Workstation or Fedora KDE, installed from the regular image.
    pub fn fedora(version: &str, desktop: &str) -> Self {
        Self::default()
            .file(
                "/etc/os-release",
                &format!("NAME=\"Fedora Linux\"\nID=fedora\nVERSION_ID={version}\n"),
            )
            .unreadable("/run/ostree-booted", io::ErrorKind::NotFound)
            .env("XDG_CURRENT_DESKTOP", Some(desktop))
    }

    pub fn file(mut self, path: &str, content: &str) -> Self {
        self.files.insert(path.into(), Ok(content.into()));
        self
    }

    pub fn unreadable(mut self, path: &str, error: io::ErrorKind) -> Self {
        self.files.insert(path.into(), Err(error));
        self
    }

    pub fn env(mut self, name: &str, value: Option<&str>) -> Self {
        self.environment
            .insert(name.into(), value.map(str::to_owned));
        self
    }
}

impl Machine for FakeMachine {
    fn read_file(&self, path: &str) -> io::Result<String> {
        match self.files.get(path) {
            Some(Ok(content)) => Ok(content.clone()),
            Some(Err(kind)) => Err((*kind).into()),
            None => panic!("unexpected access to the file {path}"),
        }
    }

    fn env_var(&self, name: &str) -> Option<String> {
        match self.environment.get(name) {
            Some(value) => value.clone(),
            None => panic!("unexpected access to the variable {name}"),
        }
    }
}
