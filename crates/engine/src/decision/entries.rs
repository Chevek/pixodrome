//! The entries of the catalogue that carry out the steps of the decision, found by their role.

use super::{Driver, Series, Step, Variant};
use crate::role::{LeftoverRole, Role};
use crate::{Catalogue, Leftover, Modification};

/// One entry for each role, as the loading of the catalogue makes sure of.
pub(crate) struct Entries<'a> {
    modifications: [&'a Modification; Role::ALL.len()],
    leftovers: [&'a Leftover; LeftoverRole::ALL.len()],
}

impl<'a> Entries<'a> {
    /// `None` if this catalogue says nothing of the kernel, the driver and the key.
    pub(crate) fn new(catalogue: &'a Catalogue) -> Option<Self> {
        let modification = |role| {
            let mut modifications = catalogue.modifications.iter();
            modifications.find(|m| m.role == Some(role))
        };
        let leftover = |role| {
            let mut leftovers = catalogue.leftovers.iter();
            leftovers.find(|l| l.role == Some(role))
        };
        let modifications: Option<Vec<_>> = Role::ALL.into_iter().map(modification).collect();
        let leftovers: Option<Vec<_>> = LeftoverRole::ALL.into_iter().map(leftover).collect();
        Some(Self {
            modifications: modifications?.try_into().ok()?,
            leftovers: leftovers?.try_into().ok()?,
        })
    }

    /// The one whose commands do this.
    pub(crate) fn get(&self, step: Step) -> &'a Modification {
        self.modifications[Role::from(step) as usize]
    }

    /// What this entry does. `None` if the decision does not know it.
    pub(crate) fn step(&self, id: &str) -> Option<Step> {
        Step::ALL.into_iter().find(|step| self.get(*step).id == id)
    }

    pub(crate) fn leftover(&self, role: LeftoverRole) -> &'a Leftover {
        self.leftovers[role as usize]
    }
}

impl Step {
    /// In the order of the roles.
    pub(crate) const ALL: [Self; Role::ALL.len()] = {
        let mut all = [Self::EnrolUniversalBlueKey; Role::ALL.len()];
        let mut index = 0;
        while index < all.len() {
            all[index] = Self::of(Role::ALL[index]);
            index += 1;
        }
        all
    };
}

impl From<Step> for Role {
    fn from(step: Step) -> Self {
        match step {
            Step::EnrolUniversalBlueKey => Self::EnrolUniversalBlueKey,
            Step::EnrolLocalKey => Self::EnrolLocalKey,
            Step::InstallDriver(Driver::Performance(Series::Current)) => Self::PerformanceDriver,
            Step::InstallDriver(Driver::Performance(Series::Legacy580)) => {
                Self::PerformanceDriver580
            }
            Step::InstallDriver(Driver::Protected(Series::Current)) => Self::ProtectedDriver,
            Step::InstallDriver(Driver::Protected(Series::Legacy580)) => Self::ProtectedDriver580,
            Step::FedoraByDefault => Self::FedoraByDefault,
            Step::InstallCachyos(Variant::Lto) => Self::InstallCachyosLto,
            Step::InstallCachyos(Variant::Gcc) => Self::InstallCachyosGcc,
            Step::InstallCachyos(Variant::Lts) => Self::InstallCachyosLts,
            Step::SignCachyos => Self::SignCachyos,
            Step::CachyosByDefault => Self::CachyosByDefault,
            Step::RemoveLocalKey => Self::RemoveLocalKey,
            Step::AddEacEntry => Self::AddEacEntry,
        }
    }
}

impl Step {
    const fn of(role: Role) -> Self {
        match role {
            Role::EnrolUniversalBlueKey => Self::EnrolUniversalBlueKey,
            Role::EnrolLocalKey => Self::EnrolLocalKey,
            Role::PerformanceDriver => Self::InstallDriver(Driver::Performance(Series::Current)),
            Role::PerformanceDriver580 => {
                Self::InstallDriver(Driver::Performance(Series::Legacy580))
            }
            Role::ProtectedDriver => Self::InstallDriver(Driver::Protected(Series::Current)),
            Role::ProtectedDriver580 => Self::InstallDriver(Driver::Protected(Series::Legacy580)),
            Role::FedoraByDefault => Self::FedoraByDefault,
            Role::InstallCachyosLto => Self::InstallCachyos(Variant::Lto),
            Role::InstallCachyosGcc => Self::InstallCachyos(Variant::Gcc),
            Role::InstallCachyosLts => Self::InstallCachyos(Variant::Lts),
            Role::SignCachyos => Self::SignCachyos,
            Role::CachyosByDefault => Self::CachyosByDefault,
            Role::RemoveLocalKey => Self::RemoveLocalKey,
            Role::AddEacEntry => Self::AddEacEntry,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each role is one step, and back.
    #[test]
    fn a_role_is_a_step() {
        assert_eq!(Step::ALL.map(Role::from), Role::ALL);
        for role in Role::ALL {
            assert_eq!(Role::from(Step::of(role)), role);
        }
    }
}
