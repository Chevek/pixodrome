//! The plan of every interface: from its choices, with those that the user made for good.

use pixodrome_engine::{
    Analysis, Catalogue, ChoiceError, Choices, Machine, Plan, compute_plan, offer_updates,
    plan_with_updates,
};

use crate::GivenFiles;
use crate::kernel_choice::with_kept;

/// A plan, and the choices that it follows.
#[derive(Debug)]
#[non_exhaustive]
pub struct Planned<'a> {
    pub plan: Plan<'a>,
    /// Those given, and the kernel of Fedora by default if the user chose it before: nothing
    /// to say of it. To give to the rest of the flow, instead of those given.
    pub choices: Choices,
    /// The software that only comes for its update, and that nobody asked for:
    /// [`Self::offering_updates`]. By identifier.
    pub offered: Vec<String>,
}

impl<'a> Planned<'a> {
    /// With the updates of installed software whose more recent file the user has downloaded. To
    /// call before showing the plan of an application, but only if the user is there to answer
    /// [`super::file_questions`]. They are not among the choices: nothing of them is saved.
    pub fn offering_updates(self, catalogue: &'a Catalogue, analysis: &Analysis) -> Self {
        let (plan, offered) = offer_updates(catalogue, analysis, &self.choices, self.plan);
        Self {
            plan,
            offered,
            ..self
        }
    }
}

/// The plan for these choices. Every interface gets it here, or from
/// [`super::SavedChoices::resume`]: [`compute_plan`] alone would forget the default kernel that the
/// user chose. To call again whenever the
/// user changes a choice, with the same analysis. The kernel of Fedora by default, once
/// unticked, must be among the refused ones: it would come back otherwise.
pub fn plan<'a>(
    machine: &dyn Machine,
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    choices: Choices,
) -> Result<Planned<'a>, ChoiceError> {
    let choices = with_kept(machine, catalogue, analysis, choices);
    let plan = compute_plan(catalogue, analysis, &choices)?;
    Ok(Planned {
        plan,
        choices,
        offered: Vec::new(),
    })
}

/// What to apply once every [`super::FileQuestion`] and its license have their answer: the plan
/// without the updates of `offered` that the user has declined, and without what only came for them.
/// Nobody had asked for them, so the report does not speak of them. `None` if the plan stays the same.
pub(super) fn without_declined<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    choices: &Choices,
    offered: &[String],
    files: &GivenFiles,
) -> Option<Plan<'a>> {
    let accepted = offered.iter().filter(|id| !files.is_declined(id));
    let accepted = Vec::from_iter(accepted.cloned());
    if accepted.len() == offered.len() {
        return None;
    }
    plan_with_updates(catalogue, analysis, choices, &accepted).ok()
}
