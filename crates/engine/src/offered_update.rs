//! The update of installed software whose file only the user can download. Nobody else updates it, so
//! an application proposes it as soon as a more recent file is there, without being asked. The plan
//! alone only says that it is: the user may not be there to give the file.

use crate::{
    Analysis, Catalogue, ChoiceError, Choices, ExcludedReason, GuidedStep, Plan, RetainedReason,
    State, compute_plan,
};

/// This plan of these choices, with the updates that can come, and the identifiers of this software.
/// What it needs comes too. To call only if the user can answer: they may decline each one, see
/// [`plan_with_updates`].
pub fn offer_updates<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    choices: &Choices,
    mut plan: Plan<'a>,
) -> (Plan<'a>, Vec<String>) {
    let mut offered = Vec::new();
    for id in updates_left_out(&plan) {
        let more = [&offered[..], std::slice::from_ref(&id)].concat();
        // What the user refused, for example, can be what it needs.
        let Ok(with) = plan_with_updates(catalogue, analysis, choices, &more) else {
            continue;
        };
        let mut retained = with.retained.iter();
        if retained.any(|retained| retained.modification.id == id) {
            (plan, offered) = (with, more);
        }
    }
    (plan, offered)
}

/// The plan for these choices, with the updates of this software that [`offer_updates`] gave: once
/// the user has declined the others.
pub fn plan_with_updates<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    choices: &Choices,
    offered: &[String],
) -> Result<Plan<'a>, ChoiceError> {
    let mut with = choices.clone();
    with.added.extend_from_slice(offered);
    let mut plan = compute_plan(catalogue, analysis, &with)?;
    // The user has added none of this.
    for retained in &mut plan.retained {
        let id = &retained.modification.id;
        match &retained.reason {
            RetainedReason::Chosen if offered.contains(id) => {
                retained.reason = RetainedReason::UpdateOffered;
            }
            RetainedReason::RequiredBy { choice } if offered.contains(choice) => {
                let modifications = vec![choice.clone()];
                retained.reason = RetainedReason::NeededBy { modifications };
            }
            _ => {}
        }
    }
    Ok(plan)
}

/// Those that only lack a request.
fn updates_left_out(plan: &Plan) -> Vec<String> {
    let excluded = plan.excluded.iter();
    let updates = excluded.filter(|excluded| {
        excluded.reason == ExcludedReason::NotSelected
            && excluded.other_reasons.is_empty()
            && excluded.state == Some(State::UpdateAvailable)
            && matches!(
                excluded.modification.guided,
                Some(GuidedStep::DownloadedFile(_))
            )
    });
    updates.map(|e| e.modification.id.clone()).collect()
}
