//! Whether software may be uninstalled now. The interface asks it before its question, then the
//! root helper again, which trusts nobody (docs/adr/0013).

use serde::Deserialize;

use crate::states::{LIMIT, Presence, interpret};
use crate::user_data::erased_data;
use crate::{
    Catalogue, Machine, Modification, Objection, RunCheck, State, Step, UndeterminedReason,
    Uninstall,
};

/// What an uninstallation changes elsewhere, or leaves, and that the user would not guess.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct UninstallNotice {
    /// A sentence that is true before the uninstallation and after it.
    pub says: String,
    /// Succeeds if it concerns this computer. Absent: it always does. Same rules as
    /// [`Modification::check`].
    pub check: Option<String>,
}

/// Those that concern this computer. Without an answer, a notice could be false: it is left out.
pub fn uninstall_notices(uninstall: &Uninstall, machine: &dyn Machine) -> Vec<String> {
    let concerns = |notice: &&UninstallNotice| {
        let check = notice.check.as_deref();
        check.is_none_or(|script| interpret(machine.run(script, LIMIT), false) == State::Done)
    };
    let notices = uninstall.notices.iter().filter(concerns);
    notices.map(|notice| notice.says.clone()).collect()
}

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
            Some(Step::Uninstall(software, _)) => objection(software, catalogue, run),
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

fn objection(software: &Modification, catalogue: &Catalogue, run: &RunCheck) -> Option<Objection> {
    let id = software.id.clone();
    let not_checked = State::Undetermined {
        reason: UndeterminedReason::NotChecked,
    };
    match software.verify_presence(run).unwrap_or(not_checked) {
        state if state.is_applied() => {}
        State::Undetermined { reason } => {
            return Some(Objection::InstalledUndetermined { id, reason });
        }
        _ => return Some(another_form(id, catalogue, run)),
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

/// Why this software, which the computer does not have as the catalogue installs it, cannot be
/// uninstalled: the user may have it all the same.
fn another_form(id: String, catalogue: &Catalogue, run: &RunCheck) -> Objection {
    let mut unknown = None;
    for form in catalogue.leftovers.iter().filter(|l| l.is_form_of(&id)) {
        match Presence::from(form.verify(run)) {
            Presence::Absent => {}
            Presence::Undetermined(reason) => unknown = unknown.or(Some(reason)),
            Presence::Found => {
                return Objection::AnotherForm {
                    leftover: form.id.clone(),
                    title: form.title.clone(),
                    removed_with: form.removed_with.clone().unwrap_or_default(),
                    replaceable: form.replacements().contains(&id),
                    id,
                };
            }
        }
    }
    match unknown {
        Some(reason) => Objection::InstalledUndetermined { id, reason },
        None => Objection::NotInstalled { id },
    }
}
