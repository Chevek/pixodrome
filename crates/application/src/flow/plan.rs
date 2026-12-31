//! The plan of every interface: from its choices, with those that the user made for good.

use pixodrome_engine::{Analysis, Catalogue, ChoiceError, Choices, Machine, Plan, compute_plan};

use crate::kernel_choice::with_kept;

/// A plan, and the choices that it follows.
#[derive(Debug)]
#[non_exhaustive]
pub struct Planned<'a> {
    pub plan: Plan<'a>,
    /// Those given, and the kernel of Fedora by default if the user chose it before: nothing
    /// to say of it. To give to the rest of the flow, instead of those given.
    pub choices: Choices,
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
    Ok(Planned { plan, choices })
}
