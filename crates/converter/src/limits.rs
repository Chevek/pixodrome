//! Reads the limits that the user gives to services, such as `discord=50MB`.

use std::ffi::OsStr;

use pixodrome_converter_engine::Use;
use pixodrome_converter_engine::uses::USES;

use crate::arguments::read_use;
use crate::text::name;

/// Separated by commas. The error is a sentence for the user.
pub fn read(given: &OsStr) -> Result<Vec<(&'static Use, u64)>, String> {
    let given = given.to_string_lossy();
    given.split(',').map(read_one).collect()
}

/// A limit that would change nothing is a mistake.
pub fn check(limits: &[(&'static Use, u64)], uses: &[&'static Use]) -> Result<(), String> {
    match limits.iter().find(|(usage, _)| !uses.contains(usage)) {
        Some((Use { code, .. }, _)) => {
            Err(format!("--limit {code} only serves with --for {code}."))
        }
        None => Ok(()),
    }
}

fn read_one(given: &str) -> Result<(&'static Use, u64), String> {
    let (code, size) = given.split_once('=').ok_or_else(|| {
        let given = name(given.as_ref());
        format!("Write a limit as discord=50MB, not {given}.")
    })?;
    let usage = read_use(code)?;
    if usage.size_limit.is_none() {
        let limited = USES.iter().filter(|usage| usage.size_limit.is_some());
        let codes: Vec<_> = limited.map(|usage| usage.code).collect();
        let (name, codes) = (usage.name, codes.join(", "));
        return Err(format!(
            "{name} has no limit here. Those that have one: {codes}."
        ));
    }
    let bytes = bytes(size.trim()).ok_or_else(|| {
        let size = name(size.as_ref());
        format!("Write a size as 50MB, 50MiB or 1GB, not {size}.")
    })?;
    if bytes < 1_000_000 {
        return Err("A limit under 1 MB is too small for a video.".into());
    }
    Ok((usage, bytes))
}

/// 1 MB is a million bytes, as `text::size` says it. Someone who means the larger MiB and
/// writes MB only gets a smaller file.
fn bytes(size: &str) -> Option<u64> {
    let unit = size.find(|c: char| c.is_ascii_alphabetic())?;
    let (number, unit) = size.split_at(unit);
    let unit = match unit.to_ascii_lowercase().as_str() {
        "mb" => 1e6,
        "gb" => 1e9,
        "mib" => 1024.0 * 1024.0,
        "gib" => 1024.0 * 1024.0 * 1024.0,
        _ => return None,
    };
    let number: f64 = number.trim().parse().ok()?;
    (number >= 0.0).then_some((number * unit) as u64)
}
