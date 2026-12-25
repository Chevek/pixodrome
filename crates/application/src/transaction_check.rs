//! Started by the actions plugin of libdnf5 for each transaction of a `dnf` that
//! Pixodrome runs, and never for another one: see `packaging/pixodrome.actions`.

use std::io::{BufReader, stdin, stdout};
use std::process::ExitCode;

use pixodrome_application::check;

fn main() -> ExitCode {
    let result = match std::env::var_os(check::VARIABLE) {
        Some(directory) => check::check(
            directory.into(),
            BufReader::new(stdin()),
            stdout(),
            check::LIMIT,
        ),
        None => Err(format!("{} is not set", check::VARIABLE)),
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        // The plugin says that the transaction is blocked, but not why.
        Err(error) => {
            eprintln!("pixodrome-transaction-check: {error}");
            ExitCode::FAILURE
        }
    }
}
