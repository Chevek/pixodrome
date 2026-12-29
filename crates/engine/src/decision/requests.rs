//! What the tests of the plan and of the root helper ask on each simulated computer.

use super::{Card, Facts, Series};
use crate::Choices;

/// What the user adds and refuses. The names of the drivers and of the kernel are those of
/// [`choices`].
pub(super) const REQUESTS: [Request; 17] = [
    Request::adds(&[]),
    Request::adds(&["performance"]),
    Request::adds(&["protected"]),
    Request::adds(&["cachyos"]),
    Request::adds(&["kernel-fedora-default"]),
    Request::adds(&["eac-boot-entry"]),
    Request::adds(&["eac-boot-entry", "protected"]),
    Request::adds(&["akmods-key-removal"]),
    Request::adds(&["secure-boot-mok"]),
    Request::adds(&["cachyos", "performance"]),
    Request::adds(&["performance", "secure-boot-mok"]),
    Request::adds(&["performance", "eac-boot-entry"]),
    Request::adds(&["cachyos", "kernel-fedora-default"]),
    Request::adds(&["cachyos", "eac-boot-entry"]),
    Request::refuses(&["performance", "protected"]),
    Request::refuses(&["cachyos"]),
    Request::refuses(&["eac-boot-entry"]),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Request {
    added: &'static [&'static str],
    refused: &'static [&'static str],
}

impl Request {
    const fn adds(added: &'static [&'static str]) -> Self {
        Self {
            added,
            refused: &[],
        }
    }

    const fn refuses(refused: &'static [&'static str]) -> Self {
        Self {
            added: &[],
            refused,
        }
    }

    pub(super) fn choices(&self, facts: &Facts) -> Choices {
        let is_legacy = facts.card == Card::Nvidia(Series::Legacy580);
        let ids = |names: &[&str]| {
            let id = |name: &&str| match *name {
                "performance" if is_legacy => "nvidia-driver-580xx".to_owned(),
                "performance" => "nvidia-driver".to_owned(),
                "protected" if is_legacy => "nvidia-signed-580xx".to_owned(),
                "protected" => "nvidia-signed".to_owned(),
                // Each one asks for the one of this computer.
                "cachyos" => "kernel-cachyos-lto".to_owned(),
                other => other.to_owned(),
            };
            names.iter().map(id).collect()
        };
        Choices {
            added: ids(self.added),
            refused: ids(self.refused),
        }
    }
}
