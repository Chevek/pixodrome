//! The root helper, started by `pkexec` for one application. Its arguments are
//! the identifiers to apply, in order, or the one of the preliminary update (docs/adr/0002).

use std::io;
use std::process::ExitCode;

use pixodrome_application::{RootSystem, forget_inherited, helper};
use pixodrome_engine::System;

fn main() -> ExitCode {
    if let Err(error) = forget_inherited() {
        eprintln!("pixodrome-helper: cannot start: {error}");
        // That of `pkexec` when it cannot start the helper.
        return ExitCode::from(127);
    }
    // Out of the session of the terminal: neither Ctrl+C nor its closing reaches
    // the helper and its commands. It can only fail for the first process of a
    // group, which `pkexec` is not when an interface starts it.
    let _ = rustix::process::setsid();
    let ids: Vec<_> = std::env::args_os()
        .skip(1)
        .map(|id| id.to_string_lossy().into_owned())
        .collect();
    let executor = RootSystem::new("/run/pixodrome");
    helper::run(&ids, &System, &executor, io::stdin(), &mut io::stdout());
    ExitCode::SUCCESS
}
