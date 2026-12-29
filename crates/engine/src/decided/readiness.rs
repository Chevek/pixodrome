//! In Setup Mode, what the factory keys wait for. The decision says whether they can come back: only
//! what this computer already is counts, never what the plan does, as it may fail, or its restart may
//! show something else. This names what is not ready. See docs/adr/0008.

use super::explained::{DRIVERS, Explained, is_built_here, key_of};
use crate::decision::{
    Card, Firmware, InstalledCachyos, InstalledDriver, KernelRefusal, LocalKey, Module, Note,
    Signed, Step, UniversalBlueKey,
};
use crate::driver_module::is_driver;
use crate::suitability::may_have_its_hardware;
use crate::{
    Answer, Modification, NotReady, NotReadyReason, State, TakesEffect, UndeterminedReason,
};

impl Explained<'_, '_, '_> {
    /// Never empty: `decision/told.rs` checks it on every simulated computer.
    pub(super) fn not_ready(&self) -> Vec<NotReady> {
        let mut not_ready = self.kernels_not_ready();
        not_ready.extend(self.driver_not_ready());
        for id in self.awaited() {
            if not_ready.iter().all(|other| other.id != id) {
                let reason = NotReadyReason::RestartFirst;
                not_ready.push(NotReady { id, reason });
            }
        }
        let accepts_kernel_in_use = match self.follower.facts.firmware {
            Firmware::SetupMode {
                accepts_kernel_in_use,
            } => accepts_kernel_in_use,
            Firmware::Bios
            | Firmware::NoSecureBoot
            | Firmware::Off
            | Firmware::On
            | Firmware::Unknown => Answer::Yes,
        };
        // Next to a card that is unknown, nothing tells whether the driver that is there is the right one.
        let is_card_unknown = match self.follower.facts.card {
            Card::Unlisted | Card::Unknown => true,
            Card::NotNvidia | Card::TooOld | Card::Nvidia(_) | Card::TwoSeries => false,
        };
        if not_ready.is_empty()
            && is_card_unknown
            && let Some((id, _)) = self.installed_driver()
        {
            let reason = NotReadyReason::Undetermined;
            not_ready.push(NotReady { id, reason });
        }
        // It has just started: with its signature, so would the next start.
        if not_ready.is_empty() && accepts_kernel_in_use != Answer::Yes {
            not_ready.push(self.entry(Step::FedoraByDefault, NotReadyReason::KernelInUse));
        }
        not_ready
    }

    fn entry(&self, step: Step, reason: NotReadyReason) -> NotReady {
        NotReady {
            id: self.follower.id(step),
            reason,
        }
    }

    /// The kernels that Secure Boot would refuse, or perhaps, unless the kernel of Fedora is the one
    /// that starts.
    fn kernels_not_ready(&self) -> Vec<NotReady> {
        let facts = &self.follower.facts;
        let is_accepted = match facts.cachyos {
            InstalledCachyos::None => true,
            InstalledCachyos::Ours { signed, .. } | InstalledCachyos::Other { signed } => {
                match signed {
                    Signed::LocalKey => facts.keys.local == LocalKey::Enrolled,
                    Signed::OtherMokKey => match facts.keys.local {
                        LocalKey::Enrolled | LocalKey::Replaced => true,
                        LocalKey::Absent | LocalKey::Requested => facts.keys.other == Answer::Yes,
                        LocalKey::Leaving | LocalKey::Unverified | LocalKey::Unknown => false,
                    },
                    Signed::No | Signed::PersonalKey | Signed::Unknown => false,
                }
            }
            InstalledCachyos::Unknown => false,
        };
        // Only root knows which kernel starts by default.
        let may_start_another = facts.accepts_other_kernels != Answer::Yes;
        if is_accepted && !may_start_another {
            return Vec::new();
        }
        let has_fedora =
            self.has(Step::FedoraByDefault) || self.state(Step::FedoraByDefault) == State::Done;
        if has_fedora && !self.has(Step::CachyosByDefault) {
            let is_followed = facts.menu_follows_default == Answer::Yes;
            let ignored = NotReadyReason::DefaultKernelIgnored;
            return Vec::from_iter(
                (!is_followed).then(|| self.entry(Step::FedoraByDefault, ignored)),
            );
        }
        if is_accepted {
            return vec![self.entry(Step::FedoraByDefault, NotReadyReason::OtherKernel)];
        }
        if self.runs(Step::SignCachyos) {
            return vec![self.entry(Step::SignCachyos, NotReadyReason::RestartFirst)];
        }
        let mut notes = self.decision.notes.iter();
        let is_refused = notes.any(|note| match note {
            Note::KernelRefused(refusal) => *refusal != KernelRefusal::Unknown,
            _ => false,
        });
        let reason = if is_refused {
            NotReadyReason::Incompatible
        } else {
            NotReadyReason::Undetermined
        };
        let kernels = self.possible_kernels().into_iter();
        let mut not_ready: Vec<_> = kernels.map(|id| NotReady { id, reason }).collect();
        // Whatever the answer would be, the kernel of Fedora by default is enough.
        if !is_refused {
            not_ready.push(self.entry(Step::FedoraByDefault, NotReadyReason::ToDo));
        }
        not_ready
    }

    /// The driver that is there, or perhaps, unless Secure Boot is known to accept it. One that this
    /// plan replaces is told by [`Self::awaited`], and one that the next pass replaces with its key.
    fn driver_not_ready(&self) -> Option<NotReady> {
        let follower = self.follower;
        let facts = &follower.facts;
        let awaited = self.awaited();
        let mut entries = follower.catalogue.modifications.iter();
        if entries.any(|m| is_driver(m) && awaited.contains(&m.id)) {
            return None;
        }
        // Without a known card, the plan leaves the answer of some drivers out: one of them is perhaps
        // the one in use, even next to another.
        let left_out = || {
            let not_checked = State::Undetermined {
                reason: UndeterminedReason::NotChecked,
            };
            let steps = DRIVERS.map(Step::InstallDriver).into_iter();
            let mut entries = steps.map(|step| follower.entries.get(step));
            let entry = entries.find(|m| {
                follower.analysis.state(m) == not_checked
                    && may_have_its_hardware(m, follower.analysis)
            })?;
            Some(entry.id.clone())
        };
        let not_looked_for = || {
            let id = follower.unknown_driver(|_| true).or_else(left_out)?;
            let reason = NotReadyReason::Undetermined;
            Some(NotReady { id, reason })
        };
        let (driver, module) = match facts.driver {
            InstalledDriver::None => return None,
            InstalledDriver::Unknown => return not_looked_for(),
            InstalledDriver::RpmFusion { module } => (None, module),
            InstalledDriver::Ours { driver, module } => (Some(driver), module),
        };
        if module == Module::Accepted {
            return not_looked_for();
        }
        let (id, _) = self.installed_driver()?;
        if self.next.is_some_and(|next| next.keeps(&id)) {
            return None;
        }
        let Some(driver) = driver else {
            let reason = NotReadyReason::UnknownSigner;
            return Some(NotReady { id, reason });
        };
        let key = key_of(driver);
        // It is only judged with its new key.
        if awaited.contains(&follower.id(key)) {
            return None;
        }
        let lacks_key = if is_built_here(driver) {
            match facts.keys.local {
                LocalKey::Absent | LocalKey::Requested | LocalKey::Replaced | LocalKey::Leaving => {
                    true
                }
                LocalKey::Enrolled | LocalKey::Unverified | LocalKey::Unknown => false,
            }
        } else {
            match facts.keys.universal_blue {
                UniversalBlueKey::Absent | UniversalBlueKey::Requested => true,
                UniversalBlueKey::Enrolled | UniversalBlueKey::Unknown => false,
            }
        };
        let is_refused = [Module::Refused, Module::RefusedByThisKernel].contains(&module);
        let reason = if lacks_key {
            NotReadyReason::MissingKey
        } else if is_refused || self.has_other_key(driver) {
            NotReadyReason::OtherKey
        } else {
            NotReadyReason::Undetermined
        };
        Some(NotReady { id, reason })
    }

    /// What the next start needs, or the MOK screen asks for, and that only counts afterwards: in this
    /// plan, or since an earlier application.
    fn awaited(&self) -> Vec<String> {
        let follower = self.follower;
        let expected = follower.analysis.expected_restart.as_ref();
        let expected =
            expected.map_or_else(Vec::new, |e| [&e.modifications[..], &e.unfinished].concat());
        let on_screen = match follower.facts.keys.local {
            LocalKey::Requested => Some(Step::EnrolLocalKey),
            LocalKey::Leaving => Some(Step::RemoveLocalKey),
            LocalKey::Absent
            | LocalKey::Enrolled
            | LocalKey::Replaced
            | LocalKey::Unverified
            | LocalKey::Unknown => None,
        };
        let on_screen = on_screen.map(|step| follower.id(step));
        let planned = self.ready.modifications().filter(|m| self.is_awaited(m));
        let mut planned: Vec<_> = planned.map(|m| m.id.clone()).collect();
        let order = |id: &String| self.order.iter().position(|m| m.id == *id);
        planned.sort_by_key(order);
        let mut all = expected;
        for id in on_screen.into_iter().chain(planned) {
            if !all.contains(&id) {
                all.push(id);
            }
        }
        all
    }

    /// One whose update cannot be looked for is there all the same: nothing changes for it.
    fn is_awaited(&self, modification: &Modification) -> bool {
        let state = self.follower.analysis.state(modification);
        let is_only_unsure = state.is_applied() && matches!(state, State::Undetermined { .. });
        let matters = modification.needed_to_start || modification.mok_request.is_some();
        state.to_run()
            && !is_only_unsure
            && matters
            && modification.takes_effect == Some(TakesEffect::Restart)
    }
}
