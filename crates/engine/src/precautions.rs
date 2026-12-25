//! What must be done before the user turns Secure Boot on, so that this computer still
//! starts and shows something. The changes are ordinary modifications: the root helper
//! receives their identifiers, as for any plan.

use crate::resolution::alternatives;
use crate::secure_boot::refused_kernels;
use crate::states::Presence;
use crate::suitability::{lift_of, may_have_its_hardware, suits};
use crate::{
    Analysis, Answer, Catalogue, Choices, Detection, Modification, Plan, State, Warning,
    compute_plan,
};

#[derive(Debug)]
pub struct Precautions<'a> {
    /// Only what has to come first, without the rest of the plan. Nothing to run if
    /// Secure Boot can be turned on now.
    pub plan: Plan<'a>,
    /// Whether the computer has to restart before Secure Boot is turned on: the MOK
    /// screen asks for the key of a driver.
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
}

/// What comes before Secure Boot is turned on. `plan` is the one of these choices.
pub fn precautions<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    choices: &Choices,
    plan: &Plan,
) -> Result<Precautions<'a>, Obstacle> {
    let has_key = analysis.detection(Detection::PersonalKey) == Answer::Yes;
    let mut wanted = Vec::new();
    if has_key {
        not_ready(catalogue, analysis, plan)?;
    } else {
        wanted.extend(signed_driver(catalogue, analysis)?);
    }
    wanted.extend(signed_kernel(catalogue, analysis)?);

    // As if Secure Boot was already on: what it needs comes too.
    let mut with_secure_boot = analysis.clone();
    with_secure_boot.record(Detection::SecureBoot, Answer::Yes);
    let analysis = &with_secure_boot;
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
    let mut retained = plan.retained.iter();
    let restart_first = retained.any(|retained| retained.modification.mok_request.is_some());
    Ok(Precautions {
        plan,
        restart_first,
    })
}

/// The kernel that starts by default has to be signed, if another one is installed.
fn signed_kernel<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
) -> Result<Option<&'a Modification>, Obstacle> {
    let kernels = catalogue.modifications.iter().filter(|m| m.unsigned_kernel);
    undetermined(kernels, analysis)?;
    let ids = refused_kernels(catalogue, analysis);
    if ids.is_empty() {
        return Ok(None);
    }
    let mut modifications = catalogue.modifications.iter();
    let default = modifications.find(|m| m.before_secure_boot && m.choice.is_none());
    default.map(Some).ok_or(Obstacle::NotReady { ids })
}

/// The driver that Secure Boot accepts, if another one is there. The one of the kernel,
/// which is always free, needs nothing.
fn signed_driver<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
) -> Result<Option<&'a Modification>, Obstacle> {
    let modifications = || catalogue.modifications.iter();
    let signed = || modifications().filter(|m| m.before_secure_boot && m.choice.is_some());
    let Some(group) = signed().next().and_then(|m| m.choice.as_ref()) else {
        return Ok(None);
    };
    let drivers = || {
        let drivers = modifications().filter(|m| m.choice.as_ref() == Some(group));
        drivers.filter(|m| may_have_its_hardware(m, analysis))
    };
    undetermined(drivers(), analysis)?;
    let is_in_place = |m: &&Modification| analysis.state(m).is_applied();
    let leftovers = catalogue.leftovers.iter();
    let mut found = false;
    for leftover in leftovers.filter(|l| l.choice.as_ref() == Some(group)) {
        match analysis.presence(leftover) {
            Presence::Absent => {}
            Presence::Found => found = true,
            Presence::Undetermined(_) => {
                let ids = vec![leftover.id.clone()];
                return Err(Obstacle::Undetermined { ids });
            }
        }
    }
    let applied = drivers().find(is_in_place);
    if applied.is_none() && !found {
        return Ok(None);
    }
    if let Some(applied) = applied.filter(|m| m.before_secure_boot && !found) {
        return Ok(Some(applied));
    }
    // One for the same card, if there are two.
    let mut candidates: Vec<_> = signed()
        .filter(|m| suits(m, analysis) || lift_of(m, catalogue, analysis).is_some())
        .collect();
    candidates.sort_by_key(|m| {
        !applied.is_some_and(|applied| applied.when.iter().any(|d| m.when.contains(d)))
    });
    let replaced = applied.map(|m| &m.id);
    let first = candidates.first().copied();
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
            ids.extend(modifications.iter().map(|m| m.id.clone()));
        }
    }
    let modifications = catalogue.modifications.iter();
    ids.extend(
        modifications
            .filter(|m| m.needed_to_start && analysis.is_signed_by_another_key(m))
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
