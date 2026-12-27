//! In Setup Mode, the firmware can receive a personal key or get its factory keys back:
//! which one depends on what the user does with this computer. Until the user tells it,
//! the plan retains nothing for either. See docs/adr/0008.

use crate::eac::EAC_ENTRY;
use crate::resolution::{NVIDIA_DRIVERS, Resolution, Selection};
use crate::secure_boot::{
    driver_for_secure_boot, refused_kernels, way_back_to_fedora, will_be_signed,
};
use crate::suitability::may_have_its_hardware;
use crate::{Detection, Modification, State, Usage, Warning};

/// What the games that need Easy Anti-Cheat v2 take on this computer.
struct ToPlay<'a> {
    add: Vec<String>,
    /// What has to remove an unknown MOK key before the EAC entry can come. Nothing if
    /// this entry comes at once.
    first: Option<&'a Modification>,
}

impl<'a> Resolution<'a, '_> {
    /// The personal key, if the firmware is ready for it but the user did not add it: what
    /// this computer is for is then to ask, unless another choice tells it.
    pub(crate) fn key_to_ask_for(&self) -> Option<&'a Modification> {
        if !self.are_detected(&[Detection::SetupMode]) {
            return None;
        }
        let mut modifications = self.catalogue.modifications.iter();
        modifications.find(|m| self.is_key_on_request(m))
    }

    /// The usages that are possible here. Nothing once the choices follow one of them.
    pub(crate) fn usage_to_choose(&self, selection: &Selection<'a>) -> Option<Warning> {
        let key = self.key_to_ask_for()?;
        let to_play = self.to_play_protected_games(selection);
        let is_chosen = |id: &String| selection.choice_behind(id).is_some();
        let plays = to_play.as_ref().is_some_and(|ToPlay { add, .. }| {
            add.iter().all(|id| selection.contains(id)) && add.iter().any(is_chosen)
        });
        if plays || selection.contains(&key.id) {
            return None;
        }
        let to_play = to_play.filter(|ToPlay { add, .. }| {
            self.with_additions(add).is_some_and(|with| {
                add.iter().all(|id| with.contains(id)) && !with.contains(&key.id)
            })
        });
        let to_play = to_play.map(|ToPlay { add, first }| Usage::ProtectedGames {
            add,
            entry: first.is_none(),
        });
        let usages: Vec<_> = to_play.into_iter().chain(self.cachyos_usage(key)).collect();
        (!usages.is_empty()).then_some(Warning::UsageToChoose { usages })
    }

    /// The EAC entry, if it can only come once the computer has restarted without the
    /// unknown MOK key that this selection, or an earlier application, asks to remove.
    pub(crate) fn eac_entry_later(&self, selection: &Selection<'a>) -> Option<Warning> {
        let setup_mode = self.key_to_ask_for().is_some();
        if !setup_mode && !self.are_detected(&[Detection::SecureBoot]) {
            return None;
        }
        let ToPlay { add, first } = self.to_play_protected_games(selection)?;
        let after = &first?.id;
        let expected = self.analysis.expected_restart.as_ref();
        let is_asked = expected.is_some_and(|expected| expected.modifications.contains(after));
        (is_asked || selection.contains(after)).then(|| Warning::EacEntryLater {
            id: EAC_ENTRY.into(),
            after: after.clone(),
            add,
            setup_mode,
        })
    }

    /// What to add for the games that need Easy Anti-Cheat v2: the keys of the factory are
    /// enough for them. They refuse an unknown MOK key, which only a driver for an NVIDIA
    /// card brings the removal of. The one that is selected or in place stays: with two
    /// cards, another one would do too.
    fn to_play_protected_games(&self, selection: &Selection<'a>) -> Option<ToPlay<'a>> {
        let mut driver = None;
        if self.may_have_nvidia() {
            let is_possible = |m: &Modification| self.possible(&m.id).is_some();
            let applied = self.nvidia_drivers().find(|m| self.is_in_place(m));
            let settled = selection.modifications().chain(applied);
            let settled = settled
                .filter(|m| m.is_driver_for_secure_boot())
                .find(|m| is_possible(m));
            let any = || driver_for_secure_boot(self.catalogue, applied, is_possible);
            driver = Some(settled.or_else(any)?);
        }
        let mut add = Vec::from_iter(driver.map(|driver| driver.id.clone()));
        let first = if self.possible(EAC_ENTRY).is_some() {
            add.insert(0, EAC_ENTRY.into());
            None
        } else {
            let first = self.lift_of(driver?)?;
            self.has_eac_entry_without_unknown_key(&add)
                .then_some(Some(first))?
        };
        // With the keys of the factory, nothing signs a CachyOS kernel that is there.
        if !refused_kernels(self.catalogue, self.analysis).is_empty() {
            let default = way_back_to_fedora(self.catalogue);
            let default = default.filter(|m| {
                self.possible(&m.id).is_some()
                    && self.analysis.state(m) != State::Done
                    && !self.choices.refused.contains(&m.id)
            });
            add.extend(default.map(|m| m.id.clone()));
        }
        Some(ToPlay { add, first })
    }

    /// Whether the EAC entry can come with these once the unknown MOK key is gone. A missing
    /// TPM, for example, or a refusal still keeps it out.
    fn has_eac_entry_without_unknown_key(&self, with: &[String]) -> bool {
        let analysis = self.analysis.without_unknown_mok();
        let mut choices = self.choices.clone();
        choices.added.push(EAC_ENTRY.into());
        choices.added.extend_from_slice(with);
        let next = Resolution::new(self.catalogue, &analysis, &choices);
        let selection = next.follow_choices();
        selection.is_ok_and(|selection| selection.contains(EAC_ENTRY))
    }

    /// With an NVIDIA card, only its driver can be signed with the personal key.
    fn cachyos_usage(&self, key: &Modification) -> Option<Usage> {
        let is_possible = |m: &&Modification| self.possible(&m.id).is_some();
        let main = if self.may_have_nvidia() {
            let drivers = || {
                let drivers = self.nvidia_drivers().filter(is_possible);
                drivers.filter(|m| !m.is_driver_for_secure_boot())
            };
            let applied = drivers().find(|m| self.is_in_place(m));
            applied.or(drivers().next())?
        } else {
            let mut kernels = self.catalogue.modifications.iter();
            kernels.find(|m| m.unsigned_kernel && is_possible(m))?
        };
        let kernel = main.unsigned_kernel;
        let add = vec![main.id.clone()];
        let with = self.with_additions(&add)?;
        let is_signed =
            |kernel| will_be_signed(kernel, self.catalogue, |m| self.is_ensured(&m.id, &with));
        (with.contains(&main.id) && with.contains(&key.id) && (!kernel || is_signed(&main.id)))
            .then_some(Usage::Cachyos { add, kernel })
    }

    fn nvidia_drivers(&self) -> impl Iterator<Item = &'a Modification> {
        let modifications = self.catalogue.modifications.iter();
        modifications.filter(|m| m.choice.as_deref() == Some(NVIDIA_DRIVERS))
    }

    /// An undetermined card counts: what it needs is then not possible, and no usage is
    /// shown on a guess.
    fn may_have_nvidia(&self) -> bool {
        let mut drivers = self.nvidia_drivers();
        drivers.any(|m| may_have_its_hardware(m, self.analysis))
    }
}
