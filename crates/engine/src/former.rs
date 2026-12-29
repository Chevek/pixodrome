//! The rules of before the decision, for `decision/comparison.rs` alone: which plan they gave, and what
//! they said. Nothing else calls them, and they leave with this comparison. See docs/adr/0011.

mod kept_kernel;
mod local_key_first;
mod local_key_removal;
mod needs_driver;
mod personal_key;
mod protected_games;
mod refused_kernels;
mod setup_mode;
mod verdict;
mod warnings;

use crate::driver_module::repair as repair_of_driver;
use crate::local_key_first::NextPass;
use crate::plan::{Settled, check_choices, tell};
use crate::resolution::Resolution;
use crate::{Analysis, Catalogue, ChoiceError, Choices, Modification, Plan, cachyos};
use needs_driver::NeedsDriver;

/// The modification that makes the EAC entry.
const EAC_ENTRY: &str = "eac-boot-entry";

/// The plan before the decision, for `decision/comparison.rs`.
pub(crate) fn former_plan<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    choices: &Choices,
) -> Result<Plan<'a>, ChoiceError> {
    let choices = &cachyos::follow_hardware(choices, catalogue, analysis);
    check_choices(catalogue, choices)?;
    let settled = settle_by_rules(catalogue, analysis, choices)?;
    Ok(tell(catalogue, analysis, settled, None))
}

/// By the rules before the decision, for `decision/comparison.rs`.
fn settle_by_rules<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    choices: &Choices,
) -> Result<Settled<'a>, ChoiceError> {
    let resolution = Resolution::new(catalogue, analysis, choices);
    let needs_driver = NeedsDriver::find(&resolution)?;
    let choices = needs_driver.as_ref().map_or(choices, |needs| &needs.others);
    let resolution = Resolution::new(catalogue, analysis, choices);
    let (without_additions, _) = resolution.preselect(resolution.essentials.clone());
    let (selection, given_up) = resolution.preselect(resolution.follow_choices()?);

    let next_pass = NextPass::new(&resolution, &selection);
    let ready = match &next_pass {
        Some(next) => selection.keeping(|m| !next.has(m)),
        None => selection.clone(),
    };
    let refused_kernels = resolution.kernels_left_refused(&ready);
    let repair = resolution.repair(refused_kernels.as_ref(), &ready);
    let (selection, wanted) = match repair {
        Some(repair) => (selection.with(repair), ready.with(repair)),
        None => (selection, ready),
    };

    // Until the driver works, only what repairs it.
    let to_run = |m: &Modification| wanted.contains(&m.id) && analysis.state(m).to_run();
    let ready = match &analysis.missing_module {
        Some(_) => {
            let repair = repair_of_driver(catalogue, analysis, to_run);
            wanted.keeping(|m| !to_run(m) || repair.contains(m.id.as_str()))
        }
        None => wanted.clone(),
    };
    let order = resolution.in_order(&selection);
    let mut warnings =
        resolution.former_warnings(&ready, next_pass.as_ref(), refused_kernels.clone());
    let has_kernel = ready.modifications().any(|m| m.unsigned_kernel);
    let needs = needs_driver.as_ref().filter(|_| !has_kernel);
    warnings.extend(needs.map(|needs| needs.warning.clone()));
    Ok(Settled {
        postponed: Vec::new(),
        order: order.filter(|m| ready.contains(&m.id)).collect(),
        without_additions,
        next_pass,
        given_up,
        refused_kernels,
        are_kernels_unknown: false,
        repair,
        choices: choices.clone(),
        left_out: needs_driver
            .as_ref()
            .map_or_else(Vec::new, |needs| needs.reasons(catalogue)),
        kernel_needs_driver: needs_driver.is_some(),
        warnings,
        selection,
        wanted,
        ready,
    })
}
