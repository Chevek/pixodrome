//! Where software keeps the data of the user: what an uninstallation leaves, and never erases
//! (docs/adr/0013). `system/pixodrome-user-data` looks for them, with the rights of the user.

use std::panic::resume_unwind;
use std::path::Path;
use std::thread;
use std::time::Duration;

use serde::Deserialize;

use crate::states::{LIMIT, printed};
use crate::{Machine, RunCheck, State, UndeterminedReason, Uninstall};

const SCRIPT: &str = "/usr/libexec/pixodrome/pixodrome-user-data";

/// How long the question may wait: for the places, usually found at once, then for their sizes.
/// A disk full of games can take minutes.
const PLACES_LIMIT: Duration = Duration::from_secs(3);
const SIZE_LIMIT: Duration = Duration::from_secs(2);

/// Data of the user that the catalogue declares for software. They may not be there.
#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "Entry")]
pub struct UserData {
    /// What they are, for the user: "games and settings".
    pub holds: String,
    pub whereabouts: Whereabouts,
}

#[derive(Debug, Clone)]
pub enum Whereabouts {
    Path(DataPath),
    /// This script prints their absolute paths, one on each line, or nothing. It only reads, with
    /// the rights of the user.
    Find(String),
}

/// An absolute path, or one that starts with `~/`, the home directory of the user.
#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "String")]
pub struct DataPath(String);

impl DataPath {
    /// The full path, for the user who has this home directory.
    pub fn full(&self, home: &str) -> String {
        match self.0.strip_prefix("~/") {
            Some(rest) => format!("{}/{rest}", home.trim_end_matches('/')),
            None => self.0.clone(),
        }
    }
}

impl TryFrom<String> for DataPath {
    type Error = String;

    fn try_from(path: String) -> Result<Self, String> {
        let names = path.strip_prefix("~/").or_else(|| path.strip_prefix('/'));
        let is_name = |name: &str| !matches!(name, "" | "." | "..") && !name.contains('\n');
        if names.is_some_and(|names| names.split('/').all(is_name)) {
            Ok(Self(path))
        } else {
            Err(format!(
                "{path:?} is not a full path, nor one that starts with `~/`"
            ))
        }
    }
}

/// As the catalogue writes it.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    holds: String,
    path: Option<DataPath>,
    find: Option<String>,
}

impl TryFrom<Entry> for UserData {
    type Error = &'static str;

    fn try_from(entry: Entry) -> Result<Self, Self::Error> {
        let whereabouts = match (entry.path, entry.find) {
            (Some(path), None) => Whereabouts::Path(path),
            (None, Some(script)) => Whereabouts::Find(script),
            _ => return Err("either `path` or `find` is needed, and not both"),
        };
        Ok(Self {
            holds: entry.holds,
            whereabouts,
        })
    }
}

/// Data of the user that are on the computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataFound {
    /// The same as [`UserData::holds`].
    pub holds: String,
    /// `None` if nothing could tell where they are, nor whether there are any.
    pub path: Option<String>,
    /// `None` if they could not all be read, or not soon enough.
    pub bytes: Option<u64>,
}

/// Where a place is said to be, and where it really is once its symbolic links are followed.
#[derive(Debug, PartialEq)]
struct Place {
    path: String,
    real: String,
}

/// The data that this software has on this computer, whoever installed it. A place inside another
/// one is not repeated. Never waits long.
pub fn user_data(uninstall: &Uninstall, machine: &dyn Machine) -> Vec<DataFound> {
    let run = |script: &str, limit| machine.run(script, limit);
    let answers = in_parallel(&uninstall.user_data, |data| {
        (data.holds.clone(), places(data, PLACES_LIMIT, &run))
    });
    let (mut found, mut unknown) = (Vec::new(), Vec::new());
    for (holds, answer) in answers {
        match answer {
            Ok(places) => found.extend(places.into_iter().map(|place| (holds.clone(), place))),
            Err(_) => unknown.push(DataFound {
                holds,
                path: None,
                bytes: None,
            }),
        }
    }
    let is_repeated = |index: usize, place: &Place| {
        let mut others = found.iter().enumerate();
        others.any(|(other, (_, outer))| {
            is_inside(&place.real, &outer.real) && (other < index || place.real != outer.real)
        })
    };
    let places = found.iter().enumerate();
    let places: Vec<_> = places
        .filter(|(index, (_, place))| !is_repeated(*index, place))
        .collect();
    let mut data = in_parallel(&places, |(_, (holds, place))| DataFound {
        holds: holds.clone(),
        path: Some(place.path.clone()),
        bytes: size(&place.path, machine),
    });
    data.append(&mut unknown);
    data
}

/// [`State::Done`] if something of what these commands erase is there, [`State::ToDo`] if not.
pub(crate) fn remains(uninstall: &Uninstall, run: &RunCheck) -> State {
    match erased(uninstall, run) {
        Ok(places) if places.is_empty() => State::ToDo,
        Ok(_) => State::Done,
        Err(reason) => State::Undetermined { reason },
    }
}

/// What these commands erase, and that is there.
fn erased(uninstall: &Uninstall, run: &RunCheck) -> Result<Vec<Place>, UndeterminedReason> {
    let erases: Vec<_> = uninstall.erases.iter().map(|path| &*path.0).collect();
    look_for(&erases, LIMIT, run)
}

/// Where these commands would erase data of the user, or `None` if they would not.
pub(crate) fn erased_data(
    uninstall: &Uninstall,
    run: &RunCheck,
) -> Result<Option<String>, UndeterminedReason> {
    let erases = erased(uninstall, run)?;
    if erases.is_empty() {
        return Ok(None);
    }
    for data in &uninstall.user_data {
        for place in places(data, LIMIT, run)? {
            // A link inside goes too, even if the data that it leads to stay.
            let is_erased = |erased: &Place| {
                is_inside(&place.real, &erased.real) || is_inside(&place.path, &erased.path)
            };
            if erases.iter().any(is_erased) {
                return Ok(Some(place.path));
            }
        }
    }
    Ok(None)
}

/// Whether it is this directory, or in it.
fn is_inside(path: &str, directory: &str) -> bool {
    Path::new(path).starts_with(directory)
}

fn size(path: &str, machine: &dyn Machine) -> Option<u64> {
    let script = format!("{SCRIPT} size {}", quoted(path));
    let output = machine.run(&script, SIZE_LIMIT).ok()?;
    let answered = output.code == Some(0);
    answered.then(|| output.stdout.trim().parse().ok())?
}

/// Those of these data that are there. An empty directory holds none.
fn places(
    data: &UserData,
    limit: Duration,
    run: &RunCheck,
) -> Result<Vec<Place>, UndeterminedReason> {
    let paths = match &data.whereabouts {
        Whereabouts::Path(DataPath(path)) => path.clone(),
        Whereabouts::Find(script) => printed(script, limit, run)?,
    };
    let paths: Vec<_> = paths.lines().filter(|path| !path.is_empty()).collect();
    look_for(&paths, limit, run)
}

fn look_for(
    paths: &[&str],
    limit: Duration,
    run: &RunCheck,
) -> Result<Vec<Place>, UndeterminedReason> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    let quoted: Vec<_> = paths.iter().map(|path| quoted(path)).collect();
    let script = format!("{SCRIPT} places {}", quoted.join(" "));
    let answer = printed(&script, limit, run)?;
    let mut fields = answer.split_terminator('\0').map(str::to_owned);
    let mut places = Vec::new();
    while let (Some(path), Some(real)) = (fields.next(), fields.next()) {
        places.push(Place { path, real });
    }
    Ok(places)
}

/// One word for bash, whatever it holds.
pub(crate) fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}

/// The answers, in the same order.
fn in_parallel<T: Sync, A: Send>(items: &[T], ask: impl Fn(&T) -> A + Sync) -> Vec<A> {
    thread::scope(|scope| {
        let ask = &ask;
        let asked: Vec<_> = items.iter().map(|i| scope.spawn(move || ask(i))).collect();
        asked
            .into_iter()
            .map(|one| one.join().unwrap_or_else(|panic| resume_unwind(panic)))
            .collect()
    })
}
