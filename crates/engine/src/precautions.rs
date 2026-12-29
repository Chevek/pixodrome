//! What must be done before the user turns Secure Boot on, so that this computer still
//! starts and shows something. The changes are ordinary modifications: the root helper
//! receives their identifiers, as for any plan.

use crate::resolution::alternatives;
use crate::secure_boot::{
    driver_for_secure_boot, has_local_key, installed_kernels, kernels_not_accepted,
    way_back_to_fedora,
};
use crate::states::{Presence, Signer};
use crate::suitability::{lift_of, may_have_its_hardware, suits};
use crate::{
    Analysis, Answer, Catalogue, Choices, Detection, Leftover, Modification, NotReady,
    NotReadyReason, Plan, State, Warning, compute_plan, default_kernel,
};

#[derive(Debug)]
pub struct Precautions<'a> {
    /// Only what has to come first, without the rest of the plan. Nothing to run, and no
    /// restart first, if Secure Boot can be turned on now. Its only warnings are
    /// [`Warning::RestartExpected`], for what earlier applications wait for, and those about
    /// a startup menu that may ignore the default kernel, even if nothing is to run.
    pub plan: Plan<'a>,
    /// Whether the computer has to restart normally before Secure Boot is turned on: the
    /// MOK screen asks for the key of a driver, or earlier applications wait for it.
    pub restart_first: bool,
}

/// Secure Boot must not be turned on: this computer may no longer start, or show
/// nothing, and no precaution is known to prevent it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Obstacle {
    /// Secure Boot would refuse these, applied or not signed yet: the plan itself says
    /// what to do.
    NotReady { ids: Vec<String> },
    /// Whether these are on the machine is unknown.
    Undetermined { ids: Vec<String> },
    /// This precaution is needed, but cannot be retained, or was refused.
    Unavailable { id: String },
    /// An earlier application did not finish these, which the next start may need, and
    /// no precaution does it: the plan itself tries again.
    Unfinished { ids: Vec<String> },
}

/// What comes before Secure Boot is turned on. `plan` is the one of these choices.
pub fn precautions<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    choices: &Choices,
    plan: &Plan,
) -> Result<Precautions<'a>, Obstacle> {
    let mut expected = plan.warnings.iter().find_map(|warning| match warning {
        Warning::RestartExpected(expected) => Some(expected.clone()),
        _ => None,
    });
    let has_key = analysis.detection(Detection::PersonalKey) == Answer::Yes;
    let mut wanted = Vec::new();
    if has_key {
        not_ready(catalogue, analysis, plan)?;
    }
    let driver = driver_to_prepare(catalogue, analysis)?;
    wanted.extend(driver);
    wanted.extend(kernel_to_prepare(catalogue, analysis, driver)?);

    // As if Secure Boot was already on: what it needs comes too.
    let analysis = &analysis.if_secure_boot_was(true);
    let choices = Choices {
        added: wanted.iter().map(|m| m.id.clone()).collect(),
        refused: choices.refused.clone(),
    };
    let unavailable = |m: &&Modification| Obstacle::Unavailable { id: m.id.clone() };
    let mut plan = compute_plan(catalogue, analysis, &choices).map_err(|_| {
        let refused = wanted.iter().find(|m| choices.refused.contains(&m.id));
        let first = refused.or(wanted.first()).map(unavailable);
        first.unwrap_or(Obstacle::NotReady { ids: Vec::new() })
    })?;
    let is_retained = |id: &String| plan.retained.iter().any(|r| r.modification.id == *id);
    if let Some(missing) = wanted.iter().find(|m| !is_retained(&m.id)) {
        return Err(unavailable(missing));
    }

    // Only them, and what they need.
    let mut needed: Vec<String> = wanted.iter().map(|m| m.id.clone()).collect();
    let mut index = 0;
    while let Some(id) = needed.get(index).cloned() {
        index += 1;
        let mut retained = plan.retained.iter().map(|r| r.modification);
        let Some(modification) = retained.find(|m| m.id == id) else {
            continue;
        };
        let lift = lift_of(modification, catalogue, analysis).map(|lift| &lift.id);
        let groups = alternatives(modification, analysis).flatten();
        for id in modification.requires.iter().chain(groups).chain(lift) {
            if !needed.contains(id) {
                needed.push(id.clone());
            }
        }
    }
    // An update can wait: it is not what Secure Boot needs.
    plan.retained
        .retain(|r| needed.contains(&r.modification.id) && !r.state.is_applied());
    plan.excluded.clear();
    plan.leftovers.clear();
    plan.warnings.clear();
    let retained = || plan.retained.iter().map(|retained| retained.modification);
    let mut restart_first = retained().any(|m| m.mok_request.is_some());
    if let Some(expected) = &mut expected {
        let is_undone = |id: &String| retained().any(|m| m.undoes.contains(id));
        expected.unfinished.retain(|id| !is_undone(id));
        let mut ids = expected.unfinished.clone();
        ids.retain(|id| !retained().any(|m| m.id == *id));
        if !ids.is_empty() {
            return Err(Obstacle::Unfinished { ids });
        }
        // The default kernel alone can wait for the start with Secure Boot.
        let default = way_back_to_fedora(catalogue).map(|m| &m.id);
        restart_first |= expected.mok_screen.is_some()
            || expected.modifications.iter().any(|id| Some(id) != default);
    }
    plan.warnings.extend(expected.map(Warning::RestartExpected));
    let is_needed = |m: &Modification| needed.contains(&m.id);
    plan.warnings
        .extend(default_kernel::warning(catalogue, analysis, is_needed));
    Ok(Precautions {
        plan,
        restart_first,
    })
}

/// The kernel that starts by default has to be signed, if another one is installed. Next to the
/// driver "Protected Games", which is only for the kernel of Fedora, a signature is not enough.
fn kernel_to_prepare<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    driver: Option<&Modification>,
) -> Result<Option<&'a Modification>, Obstacle> {
    let kernels = catalogue.modifications.iter().filter(|m| m.unsigned_kernel);
    undetermined(kernels, analysis)?;
    let leftovers = catalogue.leftovers.iter().filter(|l| l.unsigned_kernel);
    first_present(leftovers, analysis)?;
    let ids = match driver.is_some_and(Modification::is_driver_for_secure_boot) {
        true => installed_kernels(catalogue, analysis),
        false => kernels_not_accepted(catalogue, analysis),
    };
    if ids.is_empty() {
        return Ok(None);
    }
    let default = way_back_to_fedora(catalogue);
    default.map(Some).ok_or(Obstacle::NotReady { ids })
}

/// The driver that Secure Boot accepts, if another one is there, or if its key may be
/// missing. Nothing for a driver that the personal key or the enrolled local key has signed, nor
/// for the free one, which comes with the kernel.
pub(crate) fn driver_to_prepare<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
) -> Result<Option<&'a Modification>, Obstacle> {
    let modifications = || catalogue.modifications.iter();
    let mut signed = modifications().filter(|m| m.is_driver_for_secure_boot());
    let Some(group) = signed.next().and_then(|m| m.choice.as_ref()) else {
        return Ok(None);
    };
    let drivers = || {
        let drivers = modifications().filter(|m| m.choice.as_ref() == Some(group));
        drivers.filter(|m| may_have_its_hardware(m, analysis))
    };
    undetermined(drivers(), analysis)?;
    let is_in_place = |m: &&Modification| analysis.is_applied(m);
    let leftovers = catalogue.leftovers.iter();
    let found = first_present(
        leftovers.filter(|l| l.choice.as_ref() == Some(group)),
        analysis,
    )?;
    let applied = drivers().find(is_in_place);
    if applied.is_none() && found.is_none() {
        // A preparation that failed may have removed the other one.
        let expected = analysis.expected_restart.as_ref();
        let is_unfinished = |m: &&Modification| {
            m.is_driver_for_secure_boot() && expected.is_some_and(|e| e.unfinished.contains(&m.id))
        };
        return Ok(drivers().find(is_unfinished));
    }
    if let Some(applied) = applied.filter(|_| found.is_none()) {
        if applied.is_driver_for_secure_boot() {
            return Ok(Some(applied));
        }
        if analysis.detection(Detection::PersonalKey) == Answer::Yes {
            let ids = vec![applied.id.clone()];
            return match analysis.signer(applied) {
                Some(Signer::Accepted) => Ok(None),
                Some(Signer::Another) => Err(Obstacle::NotReady { ids }),
                Some(Signer::Undetermined) | None => Err(Obstacle::Undetermined { ids }),
            };
        }
        let is_accepted = analysis.signer(applied) == Some(Signer::Accepted);
        if is_accepted && has_local_key(catalogue, analysis) {
            return Ok(None);
        }
    }
    let first = driver_for_secure_boot(catalogue, applied, |m| {
        suits(m, analysis) || lift_of(m, catalogue, analysis).is_some()
    });
    // Already applied, its commands would not run: the other driver would stay.
    let replaced = applied.map(|m| &m.id);
    if let Some(other) = found.map(|leftover| &leftover.id).or(replaced)
        && first.is_some_and(|m| analysis.state(m).is_applied())
    {
        let ids = vec![other.clone()];
        return Err(Obstacle::NotReady { ids });
    }
    first.map(Some).ok_or_else(|| Obstacle::NotReady {
        ids: replaced.into_iter().cloned().collect(),
    })
}

/// With the personal key in the firmware, the plan signs what needs it, and says what
/// it cannot sign.
fn not_ready(catalogue: &Catalogue, analysis: &Analysis, plan: &Plan) -> Result<(), Obstacle> {
    let mut ids = Vec::new();
    for warning in &plan.warnings {
        if let Warning::NotReadyForSecureBoot { modifications, .. } = warning {
            // The others are for `driver_to_prepare` and `kernel_to_prepare`.
            let is_final = |m: &&NotReady| {
                use NotReadyReason::{Incompatible, OtherKey, RefusesDriver, ToDo};
                matches!(m.reason, ToDo | Incompatible | RefusesDriver | OtherKey)
            };
            let modifications = modifications.iter().filter(is_final);
            ids.extend(modifications.map(|m| m.id.clone()));
        }
    }
    let modifications = catalogue.modifications.iter();
    ids.extend(
        modifications
            .filter(|m| m.needed_to_start && analysis.signer(m) == Some(Signer::Another))
            .filter(|m| !ids.contains(&m.id))
            .map(|m| m.id.clone())
            .collect::<Vec<_>>(),
    );
    if ids.is_empty() {
        Ok(())
    } else {
        Err(Obstacle::NotReady { ids })
    }
}

/// Fails if it is unknown whether one of these is on the machine.
fn undetermined<'a>(
    modifications: impl Iterator<Item = &'a Modification>,
    analysis: &Analysis,
) -> Result<(), Obstacle> {
    let is_unknown = |m: &&Modification| {
        let state = analysis.state(m);
        !state.is_applied() && state != State::ToDo
    };
    let ids: Vec<_> = modifications
        .filter(is_unknown)
        .map(|m| m.id.clone())
        .collect();
    if ids.is_empty() {
        Ok(())
    } else {
        Err(Obstacle::Undetermined { ids })
    }
}

/// The first of these on the machine. Fails if this is unknown.
fn first_present<'a>(
    leftovers: impl Iterator<Item = &'a Leftover>,
    analysis: &Analysis,
) -> Result<Option<&'a Leftover>, Obstacle> {
    let mut found = None;
    for leftover in leftovers {
        match analysis.presence(leftover) {
            Presence::Absent => {}
            Presence::Found => found = found.or(Some(leftover)),
            Presence::Undetermined(_) => {
                let ids = vec![leftover.id.clone()];
                return Err(Obstacle::Undetermined { ids });
            }
        }
    }
    Ok(found)
}
