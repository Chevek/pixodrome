//! Whether software may be uninstalled now. The interface asks it before its question, then the
//! root helper again, which trusts nobody (docs/adr/0013).

use serde::Deserialize;

use crate::states::{LIMIT, Presence, interpret};
use crate::user_data::erased_data;
use crate::{
    Catalogue, Machine, Modification, Objection, RunCheck, State, Step, UndeterminedReason,
    Uninstall,
};

/// What the user would not guess: what an application or an uninstallation changes elsewhere, or
/// leaves, or what prevents a modification that is there from working.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Notice {
    /// A sentence. For an uninstallation, it is true before it and after it.
    pub says: String,
    /// Succeeds if it concerns this computer. Absent: it always does. Same rules as
    /// [`Modification::check`]. The last line that it prints takes the place of `{}` in `says`: raw,
    /// it can name what belongs to the user.
    pub check: Option<String>,
}

/// Those that concern this computer. Without an answer, a notice could be false: it is left out.
pub fn notices_here(notices: &[Notice], machine: &dyn Machine) -> Vec<String> {
    let said = |notice: &Notice| {
        let Some(check) = &notice.check else {
            return Some(notice.says.clone());
        };
        let mut printed = String::new();
        let result = machine.run(check, LIMIT);
        let result = result.inspect(|output| printed.clone_from(&output.stdout));
        let concerns = interpret(result, false) == State::Done;
        concerns.then(|| {
            let last = last_line(&printed).unwrap_or_default();
            notice.says.replace("{}", last)
        })
    };
    notices.iter().filter_map(said).collect()
}

/// What a script says at the end, if it says something.
pub(crate) fn last_line(printed: &str) -> Option<&str> {
    let mut lines = printed.lines().map(str::trim);
    lines.rfind(|line| !line.is_empty())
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

/// What accompanies this software and is there, installed by Pixodrome or not: it leaves with it. Or
/// all that prevents that, for the same reasons.
pub fn uninstalled_with<'a>(
    id: &str,
    catalogue: &'a Catalogue,
    run: &RunCheck,
) -> Result<Vec<&'a Modification>, Vec<Objection>> {
    let (mut there, mut objections) = (Vec::new(), Vec::new());
    let modifications = catalogue.modifications.iter();
    for other in modifications.filter(|m| m.accompanies.as_deref() == Some(id)) {
        match &uninstall_objections(&[&other.id], catalogue, run)[..] {
            [] => there.push(other),
            [Objection::NotInstalled { .. }] => {}
            others => objections.extend_from_slice(others),
        }
    }
    if objections.is_empty() {
        Ok(there)
    } else {
        Err(objections)
    }
}

impl Uninstall {
    /// [`State::Done`] if the software is open, [`State::ToDo`] if not, or if nothing can tell in the
    /// catalogue.
    fn opened(&self, run: &RunCheck) -> State {
        let script = self.check_open.as_deref();
        script.map_or(State::ToDo, |script| interpret(run(script, LIMIT), false))
    }
}

impl Modification {
    /// Whether it is software that is open now. False without an answer.
    pub fn is_open(&self, machine: &dyn Machine) -> bool {
        let run = |script: &str, limit| machine.run(script, limit);
        let uninstall = self.uninstall.as_ref();
        uninstall.is_some_and(|uninstall| uninstall.opened(&run) == State::Done)
    }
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
    match uninstall.opened(run) {
        State::ToDo => {}
        State::Undetermined { reason } => {
            return Some(Objection::SoftwareOpenUndetermined { id, reason });
        }
        _ => return Some(Objection::SoftwareOpen { id }),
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
