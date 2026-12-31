//! Software whose module Secure Boot may refuse: the virtual camera of OBS Studio. A kernel of CachyOS
//! has its own module, that it trusts. For a kernel of Fedora, it is built here: the local key signs
//! it if this computer has one, and it never asks for this key.

use crate::decision::{Entries, Facts, LocalKey};
use crate::{
    Analysis, Answer, Catalogue, Detection, ExcludedReason, Modification, Objection, Role,
};

/// Why this module cannot come in this pass.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ModuleObstacle {
    /// The local key, that is asked for but not confirmed yet, is to sign it: it comes afterwards.
    AwaitsKey,
    /// Secure Boot would refuse it: nothing signs it.
    SecureBoot,
    Unknown(Detection),
}

impl ModuleObstacle {
    /// The one of this software, next to what `comes`. Nothing for the others.
    pub(crate) fn of(
        software: &Modification,
        catalogue: &Catalogue,
        analysis: &Analysis,
        comes: impl Fn(&Modification) -> bool,
    ) -> Option<Self> {
        if !software.needs_module || starts_cachyos(catalogue, analysis, &comes) {
            return None;
        }
        let secure_boot = analysis.detection(Detection::SecureBoot);
        if secure_boot == Answer::No {
            return None;
        }
        if loses_local_key(catalogue, analysis, &comes) {
            return Some(Self::SecureBoot);
        }
        let has = |role| catalogue.with_role(role).is_some_and(&comes);
        match (local_key(catalogue, analysis), secure_boot) {
            (LocalKey::Enrolled, _) => None,
            (LocalKey::Requested, _) => Some(Self::AwaitsKey),
            _ if has(Role::EnrolLocalKey) => Some(Self::AwaitsKey),
            (_, Answer::Undetermined) => Some(Self::Unknown(Detection::SecureBoot)),
            (LocalKey::Unknown, _) => Some(Self::Unknown(Detection::UnknownMok)),
            _ => Some(Self::SecureBoot),
        }
    }

    /// Nothing for what only waits: it is told apart.
    pub(crate) fn reason(self) -> Option<ExcludedReason> {
        match self {
            Self::AwaitsKey => None,
            Self::SecureBoot => Some(ExcludedReason::RuledOut {
                detections: vec![Detection::SecureBoot],
                lifted_by: None,
            }),
            Self::Unknown(detection) => Some(ExcludedReason::Undetermined {
                detections: vec![detection],
            }),
        }
    }

    pub(crate) fn objection(self, id: String) -> Objection {
        match self {
            Self::AwaitsKey => Objection::AwaitingLocalKey { id },
            Self::SecureBoot => Objection::RuledOut {
                id,
                detections: vec![Detection::SecureBoot],
            },
            Self::Unknown(detection) => Objection::Undetermined {
                id,
                detections: vec![detection],
            },
        }
    }
}

/// Whether a kernel of CachyOS starts by default once what `comes` is applied. One that takes this
/// place by itself, without a choice of Pixodrome, does not count.
pub(crate) fn starts_cachyos(
    catalogue: &Catalogue,
    analysis: &Analysis,
    comes: impl Fn(&Modification) -> bool,
) -> bool {
    let has = |role| catalogue.with_role(role).is_some_and(&comes);
    let cachyos = catalogue.with_role(Role::CachyosByDefault);
    !has(Role::FedoraByDefault)
        && cachyos.is_some_and(|cachyos| comes(cachyos) || analysis.is_applied(cachyos))
}

/// Whether the local key goes: what `comes` removes it, or the next start does.
pub(crate) fn loses_local_key(
    catalogue: &Catalogue,
    analysis: &Analysis,
    comes: impl Fn(&Modification) -> bool,
) -> bool {
    local_key(catalogue, analysis) == LocalKey::Leaving
        || catalogue.with_role(Role::RemoveLocalKey).is_some_and(comes)
}

pub(crate) fn local_key(catalogue: &Catalogue, analysis: &Analysis) -> LocalKey {
    Entries::new(catalogue).map_or(LocalKey::Absent, |entries| {
        Facts::new(&entries, analysis).keys.local
    })
}
