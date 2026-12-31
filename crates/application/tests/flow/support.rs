//! What the tests of every part of the flow share, on top of [`FakeComputer`].

use std::fs;

use pixodrome_application::flow::SavedChoices;
use pixodrome_engine::{Choices, Desktop};

use crate::fake_computer::FakeComputer;
use crate::fake_computer::fake_machine::FakeMachine;

/// Those that an interface knows, as the session names them.
pub const DESKTOPS: [(Desktop, &str); 2] = [(Desktop::Gnome, "GNOME"), (Desktop::Kde, "KDE")];

/// Its kernels and its drivers have their roles.
pub const REAL_CATALOGUE: &str = include_str!("../../../../modifications.toml");

/// A computer on this desktop, without anything of Pixodrome.
pub fn computer(desktop: &str) -> FakeComputer {
    FakeComputer::new(FakeMachine::fedora("45", desktop))
}

pub fn choices(added: &[&str], refused: &[&str]) -> Choices {
    Choices {
        added: ids(added),
        refused: ids(refused),
    }
}

pub fn ids(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

/// What the user finds after this.
pub fn saved(computer: &FakeComputer) -> Option<SavedChoices> {
    SavedChoices::read(&computer.machine)
}

/// The choices cannot be saved from now on.
pub fn prevent_saving(computer: &FakeComputer) {
    fs::create_dir_all(computer.saved_choices()).unwrap();
}

/// The user chose the kernel of Fedora during an earlier application.
pub fn keep_fedora(computer: &FakeComputer) {
    let path = computer.saved_choices().with_file_name("fedora-kernel");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, "").unwrap();
}
