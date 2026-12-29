//! The CachyOS kernel is one choice for the user. Which of its variants the catalogue has for
//! this computer follows from the processor and the NVIDIA card, never from what was asked: the
//! name of any variant asks for the one of this computer. See docs/adr/0008.

use crate::suitability::{suits, unsuited_reasons};
use crate::{Analysis, Catalogue, Choices, ExcludedReason, Modification};

fn variants(catalogue: &Catalogue) -> impl Iterator<Item = &Modification> {
    catalogue
        .modifications
        .iter()
        .filter(|m| m.is_cachyos_kernel())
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
    modification.is_cachyos_kernel() && analysis.is_applied(modification)
}

/// Whether it is a variant for other computers, that this one does not have: the plan does not
/// name it.
pub(crate) fn is_for_others(
    modification: &Modification,
    catalogue: &Catalogue,
    analysis: &Analysis,
) -> bool {
    modification.is_cachyos_kernel()
        && !analysis.is_applied(modification)
        && variant(catalogue, analysis).is_some_and(|variant| variant.id != modification.id)
}
