//! Ctrl+C, the closing of the terminal and the usual request to end: each stops the work, and
//! the command goes on to its report.

use std::{fs, io, thread};

use pixodrome_converter_engine::Stop;
use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
use signal_hook::iterator::Signals;

pub fn ask_to_stop(stop: &Stop) -> io::Result<()> {
    let ignored = ignored();
    let asked = [SIGINT, SIGTERM, SIGHUP]
        .into_iter()
        .filter(|signal| ignored >> (signal - 1) & 1 == 0);
    let mut signals = Signals::new(asked)?;
    let stop = stop.clone();
    thread::spawn(move || signals.forever().for_each(|_| stop.request()));
    Ok(())
}

/// The signals that this command was started to ignore, one bit each: `nohup` does so for a
/// work that must survive the closing of the terminal.
fn ignored() -> u64 {
    let status = fs::read_to_string("/proc/self/status").unwrap_or_default();
    let ignored = status.lines().find_map(|line| line.strip_prefix("SigIgn:"));
    ignored
        .and_then(|bits| u64::from_str_radix(bits.trim(), 16).ok())
        .unwrap_or(0)
}
