//! What an entry of the catalogue does for the kernel, the NVIDIA driver and the key. The decision
//! (`decision.rs`) only knows steps: the field `role` says which entry carries out each one, so that
//! the decision names no identifier. A few other modules still name the entry that they look for. What a role implies for the rest of the engine is here too:
//! the key that signs what it brings, and what it undoes.

use serde::{Deserialize, Serialize};

use crate::catalogue::{Leftover, Modification, Place, Rule, Violation};

/// The step that a modification carries out.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Role {
    EnrolUniversalBlueKey,
    EnrolLocalKey,
    PerformanceDriver,
    #[serde(rename = "performance-driver-580xx")]
    PerformanceDriver580,
    ProtectedDriver,
    #[serde(rename = "protected-driver-580xx")]
    ProtectedDriver580,
    FedoraByDefault,
    InstallCachyosLto,
    InstallCachyosGcc,
    InstallCachyosLts,
    SignCachyos,
    CachyosByDefault,
    RemoveLocalKey,
    AddEacEntry,
}

impl Role {
    /// The size refers to the last variant, so that a forgotten one does not compile.
    pub const ALL: [Self; Self::AddEacEntry as usize + 1] = [
        Self::EnrolUniversalBlueKey,
        Self::EnrolLocalKey,
        Self::PerformanceDriver,
        Self::PerformanceDriver580,
        Self::ProtectedDriver,
        Self::ProtectedDriver580,
        Self::FedoraByDefault,
        Self::InstallCachyosLto,
        Self::InstallCachyosGcc,
        Self::InstallCachyosLts,
        Self::SignCachyos,
        Self::CachyosByDefault,
        Self::RemoveLocalKey,
        Self::AddEacEntry,
    ];

    pub(crate) fn is_cachyos_kernel(self) -> bool {
        match self {
            Self::InstallCachyosLto | Self::InstallCachyosGcc | Self::InstallCachyosLts => true,
            Self::EnrolUniversalBlueKey
            | Self::EnrolLocalKey
            | Self::PerformanceDriver
            | Self::PerformanceDriver580
            | Self::ProtectedDriver
            | Self::ProtectedDriver580
            | Self::FedoraByDefault
            | Self::SignCachyos
            | Self::CachyosByDefault
            | Self::RemoveLocalKey
            | Self::AddEacEntry => false,
        }
    }

    pub(crate) fn is_protected_driver(self) -> bool {
        self.signed_by() == Some(Self::EnrolUniversalBlueKey)
    }

    /// The step that enrols the key of what this one brings, or without which it would have no
    /// effect.
    pub(crate) fn signed_by(self) -> Option<Self> {
        match self {
            Self::ProtectedDriver | Self::ProtectedDriver580 => Some(Self::EnrolUniversalBlueKey),
            Self::PerformanceDriver
            | Self::PerformanceDriver580
            | Self::InstallCachyosLto
            | Self::InstallCachyosGcc
            | Self::InstallCachyosLts
            | Self::CachyosByDefault => Some(Self::EnrolLocalKey),
            Self::EnrolUniversalBlueKey
            | Self::EnrolLocalKey
            | Self::FedoraByDefault
            | Self::SignCachyos
            | Self::RemoveLocalKey
            | Self::AddEacEntry => None,
        }
    }

    /// The steps that the commands of this one undo.
    pub(crate) fn undoes(self) -> &'static [Self] {
        match self {
            Self::FedoraByDefault => &[Self::CachyosByDefault],
            Self::CachyosByDefault => &[Self::FedoraByDefault],
            Self::RemoveLocalKey => &[Self::EnrolLocalKey, Self::SignCachyos],
            Self::EnrolUniversalBlueKey
            | Self::EnrolLocalKey
            | Self::PerformanceDriver
            | Self::PerformanceDriver580
            | Self::ProtectedDriver
            | Self::ProtectedDriver580
            | Self::InstallCachyosLto
            | Self::InstallCachyosGcc
            | Self::InstallCachyosLts
            | Self::SignCachyos
            | Self::AddEacEntry => &[],
        }
    }
}

/// What a leftover of the catalogue is for the decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum LeftoverRole {
    /// A CachyOS kernel that another program installed.
    OtherCachyos,
    /// An NVIDIA driver that another program installed.
    OtherDriver,
}

impl LeftoverRole {
    /// As [`Role::ALL`].
    pub const ALL: [Self; Self::OtherDriver as usize + 1] = [Self::OtherCachyos, Self::OtherDriver];
}

/// Each role has one entry. A catalogue without any role, as the small ones of the tests, says
/// nothing of the kernel, the driver and the key.
pub(crate) fn check_roles(
    modifications: &[Modification],
    leftovers: &[Leftover],
    violations: &mut Vec<Violation>,
) {
    let modifications = modifications.iter().filter_map(|m| {
        let place = || Place::Modification(m.id.clone());
        Some((name(m.role?), place()))
    });
    let leftovers = leftovers.iter().filter_map(|l| {
        let place = || Place::Leftover(l.id.clone());
        Some((name(l.role?), place()))
    });
    let entries: Vec<_> = modifications.chain(leftovers).collect();
    if entries.is_empty() {
        return;
    }
    let all = Role::ALL.map(name).into_iter();
    for role in all.chain(LeftoverRole::ALL.map(name)) {
        let mut places = entries.iter().filter(|(other, _)| *other == role);
        if places.next().is_none() {
            let (place, role) = (Place::WholeFile, role.clone());
            let rule = Rule::MissingRole { role };
            violations.push(Violation { place, rule });
        }
        for (_, place) in places {
            let (place, role) = (place.clone(), role.clone());
            let rule = Rule::DuplicateRole { role };
            violations.push(Violation { place, rule });
        }
    }
}

/// As the catalogue writes it.
fn name(role: impl Serialize) -> String {
    let name = serde_json::to_value(role).ok();
    let name = name.and_then(|name| name.as_str().map(str::to_owned));
    name.unwrap_or_default()
}
