//! Whether DNF still keeps for the next start what the user was shown.

use std::collections::BTreeSet;

use pixodrome_engine::Machine;
use serde::Deserialize;

use super::PREPARED;
use crate::transaction::{Action, Change, Record};

/// What was shown, and when.
pub(super) struct Prepared {
    changes: BTreeSet<Change>,
    /// The last transaction in the history of DNF before the preparation. After another
    /// one, the next start would refuse what is prepared.
    last_done: Option<u64>,
}

impl Prepared {
    pub(super) fn new(record: &Record, last_done: Option<u64>) -> Self {
        Self {
            changes: comparable(record.changes.iter().cloned()),
            last_done,
        }
    }

    /// Whether DNF keeps exactly these changes. Without an answer, no.
    pub(super) fn is_kept(&self, machine: &dyn Machine) -> bool {
        let file = machine.read_file(PREPARED).ok();
        let kept = file.and_then(|file| serde_json::from_str::<Kept>(&file).ok());
        kept.is_some_and(|kept| comparable(kept.rpms) == self.changes)
    }

    /// Whether the next start would still accept it.
    pub(super) fn is_current(&self, last_done: Option<u64>) -> bool {
        last_done.is_some() && last_done == self.last_done
    }
}

#[derive(Deserialize)]
struct Kept {
    rpms: Vec<Change>,
}

/// The control writes the epoch 0, the file does not. Why a package is installed does not
/// matter here.
fn comparable(changes: impl IntoIterator<Item = Change>) -> BTreeSet<Change> {
    let changes = changes.into_iter();
    let changes = changes.filter(|change| change.action != Action::ReasonChange);
    let changes = changes.map(|change| Change {
        nevra: change.nevra.replacen("-0:", "-", 1),
        ..change
    });
    changes.collect()
}
