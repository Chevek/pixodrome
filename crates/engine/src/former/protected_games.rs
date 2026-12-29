//! The games that need Easy Anti-Cheat v2: what they take on this computer, and the way back to
//! them from a MOK key that they refuse. See docs/adr/0008 and docs/adr/0011.

use super::EAC_ENTRY;
use super::verdict::kernels_not_accepted;
use crate::local_key_removal::LOCAL_KEY_REMOVAL;
use crate::resolution::{NVIDIA_DRIVERS, Resolution, Selection};
use crate::secure_boot::{driver_for_secure_boot, way_back_to_fedora};
use crate::suitability::may_have_its_hardware;
use crate::{Answer, Detection, LocalKey, Modification, State, Warning};

/// What the games that need Easy Anti-Cheat v2 take on this computer.
pub(crate) struct ToPlay<'a> {
    /// What tells, once it is chosen, that this is what the computer is for.
    add: Vec<String>,
    /// To add too, as Secure Boot would refuse a kernel that is there: the way back to the
    /// kernel of Fedora by default.
    fedora_default: Option<&'a Modification>,
    /// What has to remove an unknown MOK key before the EAC entry can come. Nothing if
    /// this entry comes at once.
    pub(crate) first: Option<&'a Modification>,
}

impl ToPlay<'_> {
    pub(crate) fn whole_answer(&self) -> Vec<String> {
        let default = self.fedora_default.map(|m| m.id.clone());
        self.add.iter().cloned().chain(default).collect()
    }
}

impl<'a> Resolution<'a, '_> {
    /// Nothing if every kernel that is there would be accepted, or if this is done.
    fn missing_fedora_default(&self) -> Option<&'a Modification> {
        let default = way_back_to_fedora(self.catalogue)?;
        (!kernels_not_accepted(self.catalogue, self.analysis).is_empty()
            && self.possible(&default.id).is_some()
            && self.analysis.state(default) != State::Done)
            .then_some(default)
    }

    /// The EAC entry, if it can only come once the computer has restarted without the
    /// unknown MOK key that this selection, or an earlier application, asks to remove.
    pub(crate) fn eac_entry_later(&self, selection: &Selection<'a>) -> Option<Warning> {
        if !self.are_detected(&[Detection::SecureBoot]) {
            return None;
        }
        let to_play = self.to_play_protected_games(selection)?;
        let after = &to_play.first?.id;
        let expected = self.analysis.expected_restart.as_ref();
        let is_asked = expected.is_some_and(|expected| expected.modifications.contains(after))
            || self.analysis.local_key() == LocalKey::Leaving;
        (is_asked || selection.contains(after)).then(|| Warning::EacEntryLater {
            id: EAC_ENTRY.into(),
            after: after.clone(),
            add: to_play.whole_answer(),
        })
    }

    /// What to add for the games that need Easy Anti-Cheat v2: the keys of the factory are
    /// enough for them. They refuse an unknown MOK key: the driver for an NVIDIA card brings its
    /// removal, and the user asks for it with another card. The driver that is selected or in place
    /// stays: with two cards, another one would do too.
    pub(crate) fn to_play_protected_games(&self, selection: &Selection<'a>) -> Option<ToPlay<'a>> {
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
            if self.analysis.other_unknown_key() == Answer::Yes {
                return None;
            }
            let first = match driver {
                Some(driver) => self.lift_of(driver)?,
                None => {
                    let removal = self.possible(LOCAL_KEY_REMOVAL)?;
                    add.push(removal.id.clone());
                    removal
                }
            };
            self.has_eac_entry_without_unknown_key(&add)
                .then_some(Some(first))?
        };
        // With the keys of the factory, nothing signs a CachyOS kernel that is there.
        let fedora_default = self.missing_fedora_default();
        Some(ToPlay {
            add,
            fedora_default: fedora_default.filter(|m| !self.choices.refused.contains(&m.id)),
            first,
        })
    }

    /// Whether the EAC entry can come with these once the unknown MOK key is gone. A missing
    /// TPM, for example, or a refusal still keeps it out.
    pub(crate) fn has_eac_entry_without_unknown_key(&self, with: &[String]) -> bool {
        let analysis = self.analysis.without_unknown_mok();
        let mut choices = self.choices.clone();
        choices.added.push(EAC_ENTRY.into());
        choices.added.extend_from_slice(with);
        let next = Resolution::new(self.catalogue, &analysis, &choices);
        let selection = next.follow_choices();
        selection.is_ok_and(|selection| selection.contains(EAC_ENTRY))
    }

    fn nvidia_drivers(&self) -> impl Iterator<Item = &'a Modification> {
        let modifications = self.catalogue.modifications.iter();
        modifications.filter(|m| m.choice.as_deref() == Some(NVIDIA_DRIVERS))
    }

    /// An undetermined card counts: what it needs is then not possible, and nothing is proposed on
    /// a guess.
    fn may_have_nvidia(&self) -> bool {
        let mut drivers = self.nvidia_drivers();
        drivers.any(|m| may_have_its_hardware(m, self.analysis))
    }
}
