//! The root helper, started by `pkexec` for one application. Its arguments are
//! the identifiers to apply, in order, and nothing else (docs/adr/0002).

use std::io;

use pixodrome_application::{RootSystem, helper};
use pixodrome_engine::System;

fn main() {
    let ids: Vec<_> = std::env::args_os()
        .skip(1)
        .map(|id| id.to_string_lossy().into_owned())
        .collect();
    let executor = RootSystem::new("/run/pixodrome");
    helper::run(&ids, &System, &executor, &mut io::stdout());
}
