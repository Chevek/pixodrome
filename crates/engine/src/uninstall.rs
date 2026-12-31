//! Whether software may be uninstalled now. The interface asks it before its question, then the
//! root helper again, which trusts nobody (docs/adr/0013).

use crate::states::{LIMIT, interpret};
use crate::user_data::erased_data;
use crate::{Catalogue, Modification, Objection, RunCheck, State, Step, UndeterminedReason};

impl Catalogue {
    /// What uninstalls this software, or `None` if it is no software.
    pub fn uninstall_step(&self, id: &str) -> Option<Step<'_>> {
        let mut modifications = self.modifications.iter();
        let software = modifications.find(|modification| modification.id == id)?;
        Some(Step::Uninstall(software, software.uninstall.as_ref()?))
    }
}

/// All that prevents the uninstallation of this software, installed by Pixodrome or not. What has
/// no answer prevents it too. `run` has the rights of the user.
pub fn uninstall_objections(ids: &[&str], catalogue: &Catalogue, run: &RunCheck) -> Vec<Objection> {
    let of_one = |(index, id): (usize, &&str)| {
        if ids[..index].contains(id) {
            return Some(Objection::Duplicate { id: id.to_string() });
        }
        match catalogue.uninstall_step(id) {
            Some(Step::Uninstall(software, _)) => objection(software, run),
            _ if is_known(catalogue, id) => Some(Objection::NotSoftware { id: id.to_string() }),
            _ => Some(Objection::Unknown { id: id.to_string() }),
        }
    };
    ids.iter().enumerate().filter_map(of_one).collect()
}

fn is_known(catalogue: &Catalogue, id: &str) -> bool {
    let mut modifications = catalogue.modifications.iter();
    let mut leftovers = catalogue.leftovers.iter();
    modifications.any(|m| m.id == id) || leftovers.any(|leftover| leftover.id == id)
}

fn objection(software: &Modification, run: &RunCheck) -> Option<Objection> {
    let id = software.id.clone();
    let not_checked = State::Undetermined {
        reason: UndeterminedReason::NotChecked,
    };
    match software.verify_presence(run).unwrap_or(not_checked) {
        state if state.is_applied() => {}
        State::Undetermined { reason } => {
            return Some(Objection::InstalledUndetermined { id, reason });
        }
        _ => return Some(Objection::NotInstalled { id }),
    }
    let uninstall = software.uninstall.as_ref()?;
    if let Some(is_open) = &uninstall.check_open {
        match interpret(run(is_open, LIMIT), false) {
            State::ToDo => {}
            State::Undetermined { reason } => {
                return Some(Objection::SoftwareOpenUndetermined { id, reason });
            }
            _ => return Some(Objection::SoftwareOpen { id }),
        }
    }
    match erased_data(uninstall, run) {
        Ok(path) => path.map(|path| Objection::WouldEraseData { id, path }),
        Err(reason) => Some(Objection::ErasedDataUndetermined { id, reason }),
    }
}
