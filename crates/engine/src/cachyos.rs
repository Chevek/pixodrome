//! The CachyOS kernel is one choice for the user. Which of its variants the catalogue has for
//! this computer follows from the processor and the NVIDIA card, never from what was asked: the
//! name of any variant asks for the one of this computer. See docs/adr/0008.

use crate::decided::LeftOut;
use crate::resolution::{Resolution, Selection};
use crate::suitability::{exclude_each_other, same_group, suits, unsuited_reasons};
use crate::{Analysis, Catalogue, ChoiceError, Choices, ExcludedReason, Modification, Warning};

fn variants(catalogue: &Catalogue) -> impl Iterator<Item = &Modification> {
    catalogue.modifications.iter().filter(|m| m.unsigned_kernel)
}

/// The variant of this computer. Secure Boot may rule it out, but never brings another one.
/// If none is for this computer, one that perhaps is, or else the last one, which asks the
/// least of the processor.
pub(crate) fn variant<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
) -> Option<&'a Modification> {
    let hardware = analysis.without_signatures();
    let may_suit = |m: &Modification| {
        let mut reasons = unsuited_reasons(m, &hardware).into_iter();
        reasons.all(|reason| matches!(reason, ExcludedReason::Undetermined { .. }))
    };
    variants(catalogue)
        .find(|m| suits(m, &hardware))
        .or_else(|| variants(catalogue).find(|m| may_suit(m)))
        .or_else(|| variants(catalogue).last())
}

/// The same choices, about the variant of this computer. Refusing one refuses them all: another
/// one may be installed.
pub(crate) fn follow_hardware(
    choices: &Choices,
    catalogue: &Catalogue,
    analysis: &Analysis,
) -> Choices {
    let is_variant = |id: &String| variants(catalogue).any(|m| m.id == *id);
    let mut followed = choices.clone();
    if let Some(variant) = variant(catalogue, analysis) {
        let added = followed.added.iter_mut();
        added
            .filter(|id| is_variant(id))
            .for_each(|id| id.clone_from(&variant.id));
    }
    if followed.refused.iter().any(is_variant) {
        followed.refused.retain(|id| !is_variant(id));
        let all = variants(catalogue).map(|m| m.id.clone());
        followed.refused.extend(all);
    }
    followed
}

/// Whether it is an installed kernel: it stays, with its settings, without being asked for.
pub(crate) fn is_installed(modification: &Modification, analysis: &Analysis) -> bool {
    modification.unsigned_kernel && analysis.is_applied(modification)
}

/// Whether it is a variant for other computers, that this one does not have: the plan does not
/// name it.
pub(crate) fn is_for_others(
    modification: &Modification,
    catalogue: &Catalogue,
    analysis: &Analysis,
) -> bool {
    modification.unsigned_kernel
        && !analysis.is_applied(modification)
        && variant(catalogue, analysis).is_some_and(|variant| variant.id != modification.id)
}

/// The CachyOS kernel that the user asks for next to the driver "Protected Games", which is only
/// for the kernel of Fedora, and that nothing asked for replaces.
pub(crate) struct NeedsDriver {
    pub(crate) warning: Warning,
    /// The same choices without this kernel, nor what needs it: it would never be the default
    /// one.
    pub(crate) others: Choices,
    left_out: Vec<String>,
}

impl NeedsDriver {
    pub(crate) fn find(resolution: &Resolution) -> Result<Option<Self>, ChoiceError> {
        let (selection, _) = resolution.preselect(resolution.follow_choices()?);
        let is_asked = |m: &&Modification| selection.choice_behind(&m.id).is_some();
        let mut kernels = selection.modifications().filter(|m| m.unsigned_kernel);
        let Some(kernel) = kernels.find(is_asked) else {
            return Ok(None);
        };
        let Some(applied) = driver_in_the_way(kernel, resolution, &selection) else {
            return Ok(None);
        };
        // The one for the same card first.
        let others = resolution.catalogue.modifications.iter();
        let others = others.filter(|m| {
            same_group(m, applied)
                && !exclude_each_other(m, kernel)
                && resolution.possible(&m.id).is_some()
        });
        let is_for_another_card =
            |m: &&Modification| !m.when.iter().any(|d| applied.when.contains(d));
        let Some(driver) = others.min_by_key(is_for_another_card) else {
            return Ok(None);
        };
        let needs_kernel = resolution.dependents(kernel, &selection);
        let is_left_out = |id: &String| *id == kernel.id || needs_kernel.contains(id);
        let mut others = resolution.choices.clone();
        let (left_out, added) = others.added.into_iter().partition(is_left_out);
        others.added = added;
        // Installed, it perhaps stays next to this driver without being asked for: what needs
        // it can then come.
        let unasked = Resolution::new(resolution.catalogue, resolution.analysis, &others);
        let (stays, _) = unasked.preselect(unasked.follow_choices()?);
        if stays.contains(&kernel.id) {
            return Ok(None);
        }
        Ok(Some(Self {
            warning: Warning::KernelNeedsDriver {
                kernel: kernel.id.clone(),
                applied: applied.id.clone(),
                add: vec![kernel.id.clone(), driver.id.clone()],
            },
            others,
            left_out,
        }))
    }

    /// Why the plan does not follow these choices.
    pub(crate) fn reasons(&self, catalogue: &Catalogue) -> Vec<LeftOut> {
        let modifications = catalogue.modifications.iter();
        modifications
            .filter_map(|m| Some((m.id.clone(), vec![self.reason(m)?])))
            .collect()
    }

    fn reason(&self, modification: &Modification) -> Option<ExcludedReason> {
        let Warning::KernelNeedsDriver { applied, .. } = &self.warning else {
            return None;
        };
        self.left_out
            .contains(&modification.id)
            .then(|| match modification.unsigned_kernel {
                true => ExcludedReason::Incompatible {
                    with: vec![applied.clone()],
                },
                false => ExcludedReason::NoAlternativePrerequisite {
                    candidates: modification.requires_any.clone(),
                },
            })
    }
}

/// The driver in place that this kernel cannot have, unless this selection has one for it.
pub(crate) fn driver_in_the_way<'a>(
    kernel: &Modification,
    resolution: &Resolution<'a, '_>,
    selection: &Selection<'a>,
) -> Option<&'a Modification> {
    let mut modifications = resolution.catalogue.modifications.iter();
    modifications.find(|m| {
        m.is_driver_for_secure_boot()
            && exclude_each_other(m, kernel)
            && resolution.is_in_place(m)
            && !selection
                .modifications()
                .any(|other| same_group(other, m) && !exclude_each_other(other, kernel))
    })
}
