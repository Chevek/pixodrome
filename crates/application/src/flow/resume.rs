//! The choices saved for after a restart: whether to recall them, and the plan that they give
//! once the computer is back, with what has changed since.

use pixodrome_engine::{
    Analysis, Catalogue, ChoiceError, Choices, Machine, Plan, State, Warning, compute_plan,
};

use super::plan::{Planned, plan};
use crate::saved_choices::SavedChoices;

/// What the saved choices give now. They stay saved until they are applied, or forgotten on
/// request with [`SavedChoices::forget`].
#[derive(Debug)]
#[non_exhaustive]
pub struct Resumed<'a> {
    pub planned: Planned<'a>,
    pub changes: Changes,
    /// The choices that cannot be followed any more. The plan follows the others.
    pub left_out: Vec<LeftOut>,
}

/// Choices that the plan does not follow.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftOut {
    /// By identifier. Almost always one: several only if nothing says which one is in the way.
    pub choices: Vec<String>,
    pub reason: ChoiceError,
}

/// What became of what remained to do or to confirm, by identifier. Each one is in a single
/// list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Changes {
    pub done: Vec<String>,
    pub to_do: Vec<String>,
    /// The plan runs them again, but they may be done: only root can tell, for example.
    pub unknown: Vec<String>,
    /// They only come once Secure Boot accepts a key: [`Warning::LocalKeyFirst`].
    pub awaiting_key: Vec<String>,
    /// What this plan runs too, and that did not remain then.
    pub new: Vec<String>,
    /// No longer in this plan, nor in the catalogue perhaps.
    pub gone: Vec<String>,
}

impl SavedChoices {
    /// The saved choices, if there are any, for a user who gives others to apply instead of
    /// resuming them: to say, before the plan, that they exist, that this application does not
    /// use them, and how to resume them. They stay saved: [`super::End`] says until when.
    pub fn left_unused(machine: &dyn Machine) -> Option<Self> {
        Self::read(machine)
    }

    /// Whether to recall these choices to the user, who has not asked for them: only once the
    /// computer has restarted.
    pub fn reminder_is_due(&self) -> bool {
        self.has_restarted == Some(true)
    }

    /// The plan for these choices, on the computer as it is now. Changes nothing.
    ///
    /// It offers the updates that only the user can give: see [`Planned::offering_updates`].
    ///
    /// Fails as [`plan`] does, if what cannot be followed is not one of these choices.
    pub fn resume<'a>(
        &self,
        machine: &dyn Machine,
        catalogue: &'a Catalogue,
        analysis: &Analysis,
    ) -> Result<Resumed<'a>, ChoiceError> {
        let (choices, left_out) = still_valid(&self.choices, catalogue, analysis);
        let planned = plan(machine, catalogue, analysis, choices)?;
        let planned = planned.offering_updates(catalogue, analysis);
        Ok(Resumed {
            changes: Changes::new(&self.remaining, &planned.plan),
            planned,
            left_out,
        })
    }
}

impl Changes {
    fn new(remaining: &[String], plan: &Plan) -> Self {
        let to_run = plan.ids_to_run();
        let mut changes = Self::default();
        for id in remaining {
            let list = match (state(plan, id), to_run.contains(&id.as_str())) {
                (Some(State::Done), _) => &mut changes.done,
                (Some(State::Undetermined { .. }), true) => &mut changes.unknown,
                (_, true) => &mut changes.to_do,
                _ if awaits_key(plan, id) => &mut changes.awaiting_key,
                (_, false) => &mut changes.gone,
            };
            list.push(id.clone());
        }
        let is_new = |id: &&str| !remaining.iter().any(|known| known == id);
        let new = to_run.into_iter().filter(is_new);
        changes.new = new.map(str::to_owned).collect();
        changes
    }
}

/// `None` for a leftover, or for what the catalogue no longer has.
pub(super) fn state<'a>(plan: &'a Plan, id: &str) -> Option<&'a State> {
    let mut retained = plan.retained.iter();
    if let Some(retained) = retained.find(|retained| retained.modification.id == id) {
        return Some(&retained.state);
    }
    let mut excluded = plan.excluded.iter();
    let excluded = excluded.find(|excluded| excluded.modification.id == id)?;
    excluded.state.as_ref()
}

fn awaits_key(plan: &Plan, id: &str) -> bool {
    plan.warnings.iter().any(|warning| match warning {
        Warning::LocalKeyFirst { waiting, .. } => waiting.iter().any(|waiting| waiting == id),
        _ => false,
    })
}

/// The choices that can still be followed, and the others.
fn still_valid(
    saved: &Choices,
    catalogue: &Catalogue,
    analysis: &Analysis,
) -> (Choices, Vec<LeftOut>) {
    let mut choices = saved.clone();
    let mut left_out = Vec::new();
    while let Err(reason) = compute_plan(catalogue, analysis, &choices) {
        let Choices { added, refused } = &mut choices;
        let before = added.len() + refused.len();
        let dropped = match &reason {
            ChoiceError::Unknown { id } | ChoiceError::AddedAndRefused { id } => {
                added.retain(|added| added != id);
                refused.retain(|refused| refused != id);
                id
            }
            ChoiceError::EssentialRefused { id } => {
                refused.retain(|refused| refused != id);
                id
            }
            // What the user refused stays refused.
            ChoiceError::PrerequisiteRefused { choice, .. } => {
                added.retain(|added| added != choice);
                choice
            }
            ChoiceError::Incompatible {
                choices: [one, other],
                ..
            } => {
                let dropped = if added.contains(other) { other } else { one };
                added.retain(|added| added != dropped);
                dropped
            }
        };
        let dropped = if added.len() + refused.len() < before {
            vec![dropped.clone()]
        } else {
            // Nothing says which one to leave out.
            let Choices { added, refused } = std::mem::take(&mut choices);
            [added, refused].concat()
        };
        left_out.push(LeftOut {
            choices: dropped,
            reason,
        });
    }
    (choices, left_out)
}
