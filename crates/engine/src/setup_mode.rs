//! The firmware is in Setup Mode: Secure Boot is off, but comes back on with the factory keys. The
//! plan is then the one of a computer where it is on. This module says when these keys can come
//! back: only once the next start is known to be accepted. See docs/adr/0008.

use crate::driver_module::{DriverSignature, is_driver, may_have_card};
use crate::former_key::FORMER_PERSONAL_KEY;
use crate::local_key_first::{LOCAL_KEY_REQUEST, NextPass};
use crate::resolution::{NVIDIA_DRIVERS, Resolution, Selection};
use crate::secure_boot::{
    KernelRefusal, KernelVerdict, LOCAL_SIGNING, installed_kernels, kernel_verdict,
    signature_verdict, way_back_to_fedora,
};
use crate::states::{LIMIT, Presence, RunCheck, Signer};
use crate::suitability::may_have_its_hardware;
use crate::{
    Analysis, Answer, Detection, LocalKey, Modification, NotReady, NotReadyReason, State,
    TakesEffect, UndeterminedReason, Warning,
};

/// Whether Secure Boot would start the kernel in use, without root.
pub const KERNEL_IN_USE_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-signatures kernel";

pub(crate) fn accepts_kernel_in_use(analysis: &Analysis, run: &RunCheck) -> bool {
    analysis.detection(Detection::SetupMode) == Answer::Yes
        && run(KERNEL_IN_USE_CHECK, LIMIT).is_ok_and(|output| output.code == Some(0))
}

impl<'a> Resolution<'a, '_> {
    pub(crate) fn in_setup_mode(&self) -> bool {
        self.are_detected(&[Detection::SetupMode])
    }

    /// To restore the factory keys, or what comes before. Only what this machine already is
    /// counts, not what this plan would do: it may fail, or its restart may show something else.
    pub(crate) fn factory_keys(
        &self,
        selection: &Selection<'a>,
        next_pass: Option<&NextPass>,
    ) -> Warning {
        let not_ready = self.not_ready_for_factory_keys(selection, next_pass);
        if !not_ready.is_empty() {
            return Warning::NotReadyForSecureBoot {
                modifications: not_ready,
            };
        }
        let mut leftovers = self.catalogue.leftovers.iter();
        let key = leftovers.find(|l| l.id == FORMER_PERSONAL_KEY && self.is_found(l));
        Warning::TurnSecureBootBackOn {
            erases: key.map(|key| key.id.clone()),
        }
    }

    fn not_ready_for_factory_keys(
        &self,
        selection: &Selection<'a>,
        next_pass: Option<&NextPass>,
    ) -> Vec<NotReady> {
        let mut not_ready = self.kernels_not_ready(selection);
        let driver = self.driver_not_ready(selection);
        // Another one replaces it at the next pass: the key that this one waits for is told below.
        not_ready.extend(driver.filter(|d| next_pass.is_none_or(|next| !next.keeps(&d.id))));
        for id in self.awaited(selection) {
            if not_ready.iter().all(|other| other.id != id) {
                let reason = NotReadyReason::RestartFirst;
                not_ready.push(NotReady { id, reason });
            }
        }
        // It has just started: with its signature, so would the next start.
        if not_ready.is_empty() && !self.analysis.accepts_kernel_in_use {
            not_ready.extend(way_back_to_fedora(self.catalogue).map(|fedora| NotReady {
                id: fedora.id.clone(),
                reason: NotReadyReason::KernelInUse,
            }));
        }
        not_ready
    }

    /// The kernels that Secure Boot would refuse, or perhaps, unless the kernel of Fedora is
    /// the one that starts.
    fn kernels_not_ready(&self, selection: &Selection<'a>) -> Vec<NotReady> {
        let analysis = self.analysis;
        let is_done = |m: &Modification| analysis.state(m) == State::Done;
        let reason = match kernel_verdict(self.catalogue, analysis, is_done) {
            KernelVerdict::Usable => None,
            KernelVerdict::Refused(
                KernelRefusal::NotSigned | KernelRefusal::LosesKey | KernelRefusal::RefusesDriver,
            ) => Some(NotReadyReason::Incompatible),
            KernelVerdict::Refused(KernelRefusal::Undetermined) | KernelVerdict::Undetermined => {
                Some(NotReadyReason::Undetermined)
            }
        };
        let refused = reason.map_or_else(Vec::new, |_| installed_kernels(self.catalogue, analysis));
        let modifications = self.catalogue.modifications.iter();
        let unknown = modifications.filter(|m| m.unsigned_kernel && self.is_unknown(m));
        let leftovers = self.catalogue.leftovers.iter();
        let perhaps = leftovers.filter(|leftover| {
            let presence = analysis.presence(leftover);
            leftover.unsigned_kernel && matches!(presence, Presence::Undetermined(_))
        });
        let perhaps = unknown.map(|m| &m.id).chain(perhaps.map(|l| &l.id));
        // What has signed all those of this computer has signed these too.
        let is_signed =
            signature_verdict(self.catalogue, analysis, is_done) == KernelVerdict::Usable;
        let perhaps: Vec<_> = perhaps.filter(|_| !is_signed).cloned().collect();
        let fedora = way_back_to_fedora(self.catalogue);
        if refused.is_empty() && perhaps.is_empty() {
            return Vec::new();
        }
        if let Some(fedora) = fedora.filter(|m| selection.contains(&m.id) || is_done(m))
            && !selection.has_rival_of(fedora)
        {
            let is_followed = self.are_detected(&[Detection::DefaultKernelFollowed]);
            return Vec::from_iter((!is_followed).then(|| NotReady {
                id: fedora.id.clone(),
                reason: NotReadyReason::DefaultKernelIgnored,
            }));
        }
        // This plan signs them.
        let once_applied = kernel_verdict(self.catalogue, analysis, |m| {
            self.is_ensured(&m.id, selection)
        });
        if once_applied == KernelVerdict::Usable && perhaps.is_empty() {
            return vec![NotReady {
                id: LOCAL_SIGNING.into(),
                reason: NotReadyReason::RestartFirst,
            }];
        }
        let entry = |reason| move |id| NotReady { id, reason };
        let mut not_ready: Vec<_> = match reason {
            Some(reason) => refused.into_iter().map(entry(reason)).collect(),
            None => Vec::new(),
        };
        // Whatever the answer would be, the kernel of Fedora by default is enough.
        let is_enough = !perhaps.is_empty();
        let undetermined = entry(NotReadyReason::Undetermined);
        not_ready.extend(perhaps.into_iter().map(undetermined));
        let fedora = fedora.filter(|m| is_enough && self.possible(&m.id).is_some());
        not_ready.extend(fedora.map(|m| entry(NotReadyReason::ToDo)(m.id.clone())));
        not_ready
    }

    /// The driver for the NVIDIA card that is there, or perhaps, unless Secure Boot is known to
    /// accept it. One that this plan replaces is told by [`Self::awaited`].
    fn driver_not_ready(&self, selection: &Selection<'a>) -> Option<NotReady> {
        let analysis = self.analysis;
        if !may_have_card(analysis) {
            return None;
        }
        let awaited = self.awaited(selection);
        let mut modifications = self.catalogue.modifications.iter();
        if modifications.any(|m| is_driver(m) && awaited.contains(&m.id)) {
            return None;
        }
        let not_ready = |id: &String, reason| {
            let id = id.clone();
            Some(NotReady { id, reason })
        };
        let drivers = || {
            let modifications = self.catalogue.modifications.iter();
            modifications.filter(|m| is_driver(m))
        };
        let applied = drivers().find(|m| self.is_in_place(m));
        let leftover = self.leftover_in(NVIDIA_DRIVERS);
        if let Some(leftover) = leftover {
            if !self.is_found(leftover) {
                return not_ready(&leftover.id, NotReadyReason::Undetermined);
            }
            if analysis.driver_signature != DriverSignature::Accepted {
                return not_ready(&leftover.id, NotReadyReason::UnknownSigner);
            }
        }
        if let Some(driver) = self.driver_not_looked_for() {
            return not_ready(&driver.id, NotReadyReason::Undetermined);
        }
        // Secure Boot accepts it.
        if leftover.is_some() {
            return None;
        }
        let Some(driver) = applied else {
            let may_be_there =
                |m: &&Modification| self.is_unknown(m) && may_have_its_hardware(m, analysis);
            // Without any, the free driver of Fedora displays, which comes with its kernel.
            let perhaps = drivers().find(may_be_there)?;
            return not_ready(&perhaps.id, NotReadyReason::Undetermined);
        };
        let keys = || {
            let modifications = self.catalogue.modifications.iter();
            modifications.filter(|m| driver.requires_if_secure_boot.contains(&m.id))
        };
        // Without root, its state may be unknown.
        let is_missing = |key: &Modification| {
            let local_key = analysis.local_key();
            analysis.state(key) == State::ToDo
                || key.id == LOCAL_KEY_REQUEST
                    && matches!(local_key, LocalKey::Absent | LocalKey::Leaving)
        };
        let reason = match (analysis.driver_signature, analysis.signer(driver)) {
            (DriverSignature::Accepted, None | Some(Signer::Accepted)) => return None,
            // It is only judged with its new key.
            _ if keys().any(|key| awaited.contains(&key.id)) => return None,
            _ if keys().all(is_missing) => NotReadyReason::MissingKey,
            (_, Some(Signer::Another)) | (DriverSignature::Refused, _) => NotReadyReason::OtherKey,
            _ => NotReadyReason::Undetermined,
        };
        not_ready(&driver.id, reason)
    }

    /// Without the list of the cards, some drivers are not looked for. One of them is perhaps the
    /// one in use, even next to another.
    fn driver_not_looked_for(&self) -> Option<&'a Modification> {
        let not_checked = State::Undetermined {
            reason: UndeterminedReason::NotChecked,
        };
        let mut modifications = self.catalogue.modifications.iter();
        modifications.find(|m| {
            is_driver(m)
                && self.analysis.state(m) == not_checked
                && may_have_its_hardware(m, self.analysis)
        })
    }

    /// What the next start needs, or the MOK screen asks for, and that only counts afterwards: in
    /// this plan, or since an earlier application.
    fn awaited(&self, selection: &Selection<'a>) -> Vec<String> {
        let expected = self.analysis.expected_restart.as_ref();
        let expected =
            expected.map_or_else(Vec::new, |e| [&e.modifications[..], &e.unfinished].concat());
        let selected = self.in_order(selection).filter(|m| self.is_awaited(m));
        let selected = selected.map(|m| m.id.clone());
        expected.into_iter().chain(selected).collect()
    }

    /// One whose update cannot be looked for is there all the same: nothing changes for it.
    fn is_awaited(&self, modification: &Modification) -> bool {
        let state = self.analysis.state(modification);
        let is_only_unsure = state.is_applied() && matches!(state, State::Undetermined { .. });
        let matters = modification.needed_to_start || modification.mok_request.is_some();
        state.to_run()
            && !is_only_unsure
            && matters
            && modification.takes_effect == Some(TakesEffect::Restart)
    }
}
