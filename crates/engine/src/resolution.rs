//! Which modifications are retained together: the choices of the user, what they
//! need, then what comes by itself.

use crate::cachyos;
use crate::driver_module::is_driver;
use crate::eac::EAC_ENTRY;
use crate::local_key_first::{LOCAL_KEY_REQUEST, NextPass};
use crate::secure_boot::{
    KernelRefusal, KernelVerdict, RefusedKernels, kernel_verdict, may_have_nvidia_card,
    signature_verdict, signs_kernels, way_back_to_fedora,
};
use crate::states::{OlderKernel, Presence, Signer};
use crate::suitability::{
    exclude_each_other, lift_of, may_have_its_hardware, same_group, suits, unsuited_reasons,
};
use crate::{
    Analysis, Answer, Catalogue, ChoiceError, Choices, Detection, Disposition, ExcludedReason,
    Leftover, LocalKey, Mode, Modification, NotReady, NotReadyReason, State, Warning,
    default_kernel,
};

/// The group of the drivers for NVIDIA cards in the catalogue.
pub(crate) const NVIDIA_DRIVERS: &str = "nvidia";

/// The modifications retained so far, in the order of their arrival.
#[derive(Debug, Clone, Default)]
pub(crate) struct Selection<'a>(Vec<Selected<'a>>);

#[derive(Debug, Clone, Copy)]
pub(crate) struct Selected<'a> {
    pub(crate) modification: &'a Modification,
    /// The explicit choice that brought it: itself, or one that requires it.
    choice: Option<&'a str>,
}

impl<'a> Selection<'a> {
    pub(crate) fn contains(&self, id: &str) -> bool {
        self.0.iter().any(|selected| selected.modification.id == id)
    }

    pub(crate) fn choice_behind(&self, id: &str) -> Option<&'a str> {
        let mut selected = self.0.iter();
        selected.find(|s| s.modification.id == id)?.choice
    }

    /// Without those that wait for the Setup Mode.
    pub(crate) fn without(&self, awaiting: &[Awaiting]) -> Self {
        let mut rest = self.clone();
        rest.0.retain(|selected| {
            let id = &selected.modification.id;
            !awaiting.iter().any(|awaiting| awaiting.contains(id))
        });
        rest
    }

    pub(crate) fn keeping(&self, is_kept: impl Fn(&Modification) -> bool) -> Self {
        let mut rest = self.clone();
        rest.0.retain(|selected| is_kept(selected.modification));
        rest
    }

    /// With this modification, that nobody asked for, and without what it undoes.
    pub(crate) fn with(mut self, modification: &'a Modification) -> Self {
        let undone = &modification.undoes;
        self.0
            .retain(|selected| !undone.contains(&selected.modification.id));
        self.0.push(Selected {
            modification,
            choice: None,
        });
        self
    }

    pub(crate) fn modifications(&self) -> impl Iterator<Item = &'a Modification> {
        self.0.iter().map(|selected| selected.modification)
    }

    fn has_rival_of(&self, modification: &Modification) -> bool {
        self.rivals(modification).next().is_some()
    }

    /// Those that cannot be with this modification.
    pub(crate) fn rivals<'s>(
        &'s self,
        modification: &'s Modification,
    ) -> impl Iterator<Item = &'s Selected<'a>> {
        let selected = self.0.iter();
        selected.filter(|selected| exclude_each_other(modification, selected.modification))
    }
}

/// A key that waits for the Setup Mode, and what waits for this key.
pub(crate) struct Awaiting<'a> {
    pub(crate) key: &'a Modification,
    pub(crate) dependents: Vec<&'a Modification>,
}

impl Awaiting<'_> {
    pub(crate) fn contains(&self, id: &str) -> bool {
        self.key.id == id || self.dependents.iter().any(|m| m.id == id)
    }
}

/// What a modification of the plan does to a leftover that its commands meet.
pub(crate) enum Takeover<'a> {
    /// They replace it.
    Replaced(&'a str),
    /// It is of the same group, but its commands are not known to replace this
    /// leftover.
    Unsupported(&'a str),
}

/// The inputs of the plan, and what they settle before any preference.
pub(crate) struct Resolution<'a, 'i> {
    pub(crate) catalogue: &'a Catalogue,
    pub(crate) analysis: &'i Analysis,
    pub(crate) choices: &'i Choices,
    pub(crate) essentials: Selection<'a>,
    /// All that this machine could receive, one way or another.
    possible: Selection<'a>,
}

impl<'a, 'i> Resolution<'a, 'i> {
    pub(crate) fn new(
        catalogue: &'a Catalogue,
        analysis: &'i Analysis,
        choices: &'i Choices,
    ) -> Self {
        let mut resolution = Self {
            catalogue,
            analysis,
            choices,
            essentials: Selection::default(),
            possible: Selection::default(),
        };
        let suits = |m: &Modification| suits(m, analysis);
        resolution.essentials = resolution.grow(Selection::default(), |m, selection| {
            m.mode == Mode::Essential && suits(m) && !selection.has_rival_of(m)
        });
        let essentials = &resolution.essentials;
        // Next to an NVIDIA card, a CachyOS kernel that the personal key signs refuses the driver.
        let is_of_no_use = |m: &Modification| {
            let mut keys = catalogue
                .modifications
                .iter()
                .filter(|m| m.needs_setup_mode);
            may_have_nvidia_card(analysis)
                && signs_kernels(m, catalogue)
                && keys.any(|key| m.requires.contains(&key.id))
        };
        let mut possible = resolution.grow(essentials.clone(), |m, _| {
            (suits(m) || resolution.lift_of(m).is_some())
                && !essentials.has_rival_of(m)
                && !is_of_no_use(m)
        });
        // Nothing is lifted by a modification that cannot come.
        let all = possible.clone();
        possible.0.retain(|selected| {
            let lift = resolution.lift_of(selected.modification);
            lift.is_none_or(|lift| all.contains(&lift.id))
        });
        resolution.possible = possible;
        resolution
    }

    pub(crate) fn lift_of(&self, modification: &Modification) -> Option<&'a Modification> {
        lift_of(modification, self.catalogue, self.analysis)
    }

    /// Adds, always from the top of the file, the eligible modifications whose
    /// prerequisites are already there, until none is left.
    fn grow(
        &self,
        mut selection: Selection<'a>,
        eligible: impl Fn(&Modification, &Selection<'a>) -> bool,
    ) -> Selection<'a> {
        while let Some(modification) = self.catalogue.modifications.iter().find(|m| {
            !selection.contains(&m.id)
                && eligible(m, &selection)
                && m.requires.iter().all(|id| selection.contains(id))
                && unmet_alternatives(m, self.analysis, &selection).is_none()
        }) {
            selection.0.push(Selected {
                modification,
                choice: None,
            });
        }
        selection
    }

    /// The selected modifications, in the order of application.
    pub(crate) fn in_order(
        &self,
        selection: &Selection<'a>,
    ) -> impl Iterator<Item = &'a Modification> + use<'a> {
        let ordered = self.grow(Selection::default(), |m, _| selection.contains(&m.id));
        ordered.0.into_iter().map(|selected| selected.modification)
    }

    /// The selected modifications that wait for the Setup Mode, in the order of
    /// application: the keys that cannot be enrolled without it, and all that
    /// depends on them. Those that are already done have nothing to wait for.
    pub(crate) fn awaiting_setup_mode(&self, selection: &Selection<'a>) -> Vec<Awaiting<'a>> {
        if self.are_detected(&[Detection::SetupMode]) {
            return Vec::new();
        }
        let is_done = |m: &Modification| self.analysis.state(m) == State::Done;
        let is_blocked = |m: &Modification| m.needs_setup_mode && !is_done(m);
        let mut awaiting = Vec::new();
        for key in self.in_order(selection).filter(|m| is_blocked(m)) {
            let mut dependents = self.held_back_by(selection, |m| m.id == key.id);
            dependents.retain(|m| m.id != key.id);
            awaiting.push(Awaiting { key, dependents });
        }
        awaiting
    }

    /// Those of the selection that are not done, and that cannot come without these: these
    /// ones, then all that depends on them, in the order of application.
    pub(crate) fn held_back_by(
        &self,
        selection: &Selection<'a>,
        is_missing: impl Fn(&Modification) -> bool,
    ) -> Vec<&'a Modification> {
        let ready = self.grow(Selection::default(), |m, _| {
            selection.contains(&m.id) && !is_missing(m)
        });
        self.in_order(selection)
            .filter(|m| !ready.contains(&m.id) && self.analysis.state(m) != State::Done)
            .collect()
    }

    /// Whether this key is left out rather than set aside: it is not enrolled yet, the
    /// user did not add it, and reaching the Setup Mode could keep this computer from starting.
    pub(crate) fn is_risk_avoided(&self, key: &Modification) -> bool {
        key.needs_setup_mode
            && self.analysis.state(key) != State::Done
            && self.analysis.is_setup_mode_risky()
            && !self.choices.added.contains(&key.id)
    }

    /// Whether this key only comes if the user asks for it, or for what needs it: with
    /// Secure Boot on, enrolling it takes the Setup Mode, and in Setup Mode, the factory
    /// keys may be enough (docs/adr/0008).
    pub(crate) fn is_key_on_request(&self, key: &Modification) -> bool {
        key.needs_setup_mode
            && self.analysis.state(key) != State::Done
            && !self.are_detected(&[Detection::PersonalKey])
            && !self.choices.added.contains(&key.id)
    }

    /// What this modification would undo although it was just applied, and waits for a
    /// restart. Nothing for what is not there any more.
    fn undone_before_restart(&self, modification: &Modification) -> Vec<String> {
        let Some(expected) = &self.analysis.expected_restart else {
            return Vec::new();
        };
        let modifications = self.catalogue.modifications.iter();
        modifications
            .filter(|m| modification.undoes.contains(&m.id))
            .filter(|m| expected.modifications.contains(&m.id))
            .filter(|m| self.analysis.state(m) != State::ToDo)
            .map(|m| m.id.clone())
            .collect()
    }

    /// The essentials, the possible additions of the user and all they need.
    /// What is applied on demand only comes with what needs it.
    pub(crate) fn follow_choices(&self) -> Result<Selection<'a>, ChoiceError> {
        let mut selection = self.essentials.clone();
        for id in &self.choices.added {
            if let Some(modification) = self.possible(id).filter(|m| !m.on_demand) {
                self.select_for_choice(&mut selection, modification, &modification.id)?;
            }
        }
        self.complete(selection)
    }

    /// Adds the prerequisites that the selection lacks: first those that leave
    /// no choice, then one of each group of alternatives.
    fn complete(&self, mut selection: Selection<'a>) -> Result<Selection<'a>, ChoiceError> {
        while let Some((modification, choice)) = self.lacking(&selection) {
            self.select_for_choice(&mut selection, modification, choice)?;
        }
        let Some((candidates, choice)) = self.lacking_alternative(&selection) else {
            return Ok(selection);
        };
        let mut first_error = None;
        let mut refused = None;
        for candidate in candidates {
            // Refusing one of a group never brings another, which the user can add.
            let group = candidate.choice.as_ref();
            if group.is_some() && group == refused {
                continue;
            }
            if self.choices.refused.contains(&candidate.id) {
                refused = group;
            }
            let mut attempt = selection.clone();
            let completed = self
                .select_for_choice(&mut attempt, candidate, choice)
                .and_then(|()| self.complete(attempt));
            match completed {
                Ok(completed) => return Ok(completed),
                Err(error) => first_error = first_error.or(Some(error)),
            }
        }
        Err(first_error.expect("what is possible has a possible alternative"))
    }

    /// The possible alternatives of which one is still to add, the best first,
    /// and the choice that needs it.
    fn lacking_alternative(
        &self,
        selection: &Selection<'a>,
    ) -> Option<(Vec<&'a Modification>, &'a str)> {
        let (dependent, candidates, choice) = selection.0.iter().find_map(|selected| {
            let unmet = unmet_alternatives(selected.modification, self.analysis, selection)?;
            Some((selected.modification, unmet, selected.choice?))
        })?;
        let mut candidates = self.possible_among(candidates, dependent);
        // One that would be retained anyway spares the user an addition.
        let (anyway, _) = self.preselect(selection.clone());
        candidates.sort_by_key(|candidate| {
            let added = self.choices.added.contains(&candidate.id);
            let preferred = self.is_preferred_by_a_leftover(candidate);
            let risky = self.is_risk_avoided(candidate);
            // A key that is enrolled is used again, rather than asking for another one.
            let applied = self.analysis.is_applied(candidate);
            let anyway = anyway.contains(&candidate.id);
            (!added, risky, !applied, !preferred, !anyway)
        });
        Some((candidates, choice))
    }

    /// Those of these alternative prerequisites that are possible. A CachyOS kernel only takes the
    /// key that this computer can enrol now, if there is one: the personal key in Setup Mode, or
    /// else the local key. Nobody goes to the settings of the firmware by default, because of a
    /// conflict for example.
    fn possible_among(&self, ids: &[String], dependent: &Modification) -> Vec<&'a Modification> {
        let mut possible: Vec<_> = ids.iter().filter_map(|id| self.possible(id)).collect();
        let in_setup_mode = self.are_detected(&[Detection::SetupMode]);
        let is_out_of_reach = |key: &Modification| {
            let may_be_there = key.needs_setup_mode
                && !self.is_key_on_request(key)
                && self.analysis.state(key) != State::ToDo;
            key.needs_setup_mode != in_setup_mode
                && !may_be_there
                && !self.choices.added.contains(&key.id)
        };
        if dependent.unsigned_kernel && !possible.iter().all(|key| is_out_of_reach(key)) {
            possible.retain(|key| !is_out_of_reach(key));
        }
        possible
    }

    /// A prerequisite still to add, or what lifts an exclusion, and the choice
    /// that needs it.
    fn lacking(&self, selection: &Selection<'a>) -> Option<(&'a Modification, &'a str)> {
        selection.0.iter().find_map(|selected| {
            let lift = self.lift_of(selected.modification).map(|lift| &lift.id);
            let mut needed = selected.modification.requires.iter().chain(lift);
            let lacking = needed.find(|id| !selection.contains(id))?;
            Some((self.possible(lacking)?, selected.choice?))
        })
    }

    /// Adds a modification that an explicit choice names or needs. What it needs
    /// itself is left to [`Self::complete`].
    fn select_for_choice(
        &self,
        selection: &mut Selection<'a>,
        modification: &'a Modification,
        choice: &'a str,
    ) -> Result<(), ChoiceError> {
        if selection.contains(&modification.id) {
            return Ok(());
        }
        if self.choices.refused.contains(&modification.id) {
            return Err(ChoiceError::PrerequisiteRefused {
                choice: choice.into(),
                prerequisite: modification.id.clone(),
            });
        }
        if let Some(rival) = selection.rivals(modification).next() {
            // Never an essential: what conflicts with one is not possible.
            let rival_choice = rival.choice.unwrap_or(&rival.modification.id);
            return Err(ChoiceError::Incompatible {
                choices: [rival_choice.into(), choice.into()],
                conflict: [rival.modification.id.clone(), modification.id.clone()],
            });
        }
        selection.0.push(Selected {
            modification,
            choice: Some(choice),
        });
        Ok(())
    }

    pub(crate) fn possible(&self, id: &str) -> Option<&'a Modification> {
        let mut possible = self.possible.0.iter().map(|selected| selected.modification);
        possible.find(|modification| modification.id == id)
    }

    /// Adds what is retained without being asked for: first one modification of
    /// each group of exclusive choices, then the others in the order of the
    /// file. Those that conflict with what is already there are left out.
    ///
    /// Also returns the first of each group that a refusal leaves empty.
    pub(crate) fn preselect(
        &self,
        mut selection: Selection<'a>,
    ) -> (Selection<'a>, Vec<&'a Modification>) {
        let modifications = &self.catalogue.modifications;
        let on_their_own = || modifications.iter().filter(|m| !m.on_demand);
        let mut settled = Vec::new();
        let mut given_up = Vec::new();
        for group in on_their_own().filter_map(|m| m.choice.as_ref()) {
            if settled.contains(&group) {
                continue;
            }
            settled.push(group);
            let mut members: Vec<_> = on_their_own()
                .filter(|m| m.choice.as_ref() == Some(group))
                .collect();
            // The sort is stable: the order of the file settles the rest.
            members.sort_by_key(|m| {
                let applied = self.analysis.is_applied(m);
                let preferred = is_preferred(m, self.analysis);
                (!applied, !preferred, !m.default)
            });
            // What is applied is never replaced without being asked, even if it
            // cannot be retained: no other member is then considered.
            if members.iter().any(|m| self.is_in_place(m)) {
                members.retain(|m| self.is_in_place(m));
            } else if self.leftover_in(group).is_some() || self.waits_for_a_usage(group) {
                continue;
            }
            // The refusals come second: they never bring another member.
            let first = members
                .into_iter()
                .find(|m| self.select_by_itself(&selection, m, &[]).is_some());
            if let Some(first) = first {
                match self.select_by_itself(&selection, first, &self.choices.refused) {
                    Some(settlement) => selection = settlement,
                    None => given_up.push(first),
                }
            }
        }
        for modification in on_their_own() {
            if modification.choice.is_none()
                && self.is_preselected(modification)
                && let Some(extended) =
                    self.select_by_itself(&selection, modification, &self.choices.refused)
            {
                selection = extended;
            }
        }
        (selection, given_up)
    }

    /// Whether it comes without being asked for, if nothing prevents it.
    pub(crate) fn is_preselected(&self, modification: &Modification) -> bool {
        modification.mode != Mode::Optional
            || modification.default
            || cachyos::is_installed(modification, self.analysis)
    }

    /// Whether the usage that the user has still to choose decides of this group.
    fn waits_for_a_usage(&self, group: &str) -> bool {
        group == NVIDIA_DRIVERS && self.key_to_ask_for().is_some()
    }

    /// The selection with this modification, that nobody asked for, and what it
    /// needs. Nothing if that takes something refused, incompatible, or that
    /// only the user can add.
    fn select_by_itself(
        &self,
        selection: &Selection<'a>,
        modification: &'a Modification,
        refused: &[String],
    ) -> Option<Selection<'a>> {
        if !suits(modification, self.analysis)
            || refused.contains(&modification.id)
            || self.is_key_on_request(modification)
            || !self.undone_before_restart(modification).is_empty()
            || self
                .leftovers_against(modification, selection)
                .next()
                .is_some()
        {
            return None;
        }
        let select_prerequisite = |selection: &Selection<'a>, id: &String| {
            if selection.contains(id) {
                return Some(selection.clone());
            }
            let mut modifications = self.catalogue.modifications.iter();
            let prerequisite = modifications.find(|m| m.id == *id)?;
            let automatic = self.is_preselected(prerequisite) && prerequisite.choice.is_none();
            (automatic || self.is_preferred_by(modification, id))
                .then(|| self.select_by_itself(selection, prerequisite, refused))
                .flatten()
        };
        let mut extended = selection.clone();
        for id in &modification.requires {
            extended = select_prerequisite(&extended, id)?;
        }
        while let Some(candidates) = unmet_alternatives(modification, self.analysis, &extended) {
            let mut candidates = Vec::from_iter(candidates);
            // What is on demand is not selected yet, even if the user added it.
            candidates.sort_by_key(|id| {
                let added = self.choices.added.contains(id);
                (!added, !self.is_preferred_by(modification, id))
            });
            extended = candidates.into_iter().find_map(|id| {
                select_prerequisite(&extended, id).filter(|s| !s.has_rival_of(modification))
            })?;
        }
        if extended.has_rival_of(modification) {
            return None;
        }
        if !extended.contains(&modification.id) {
            extended.0.push(Selected {
                modification,
                choice: None,
            });
        }
        Some(extended)
    }

    /// Whether it is applied, and not for hardware that is gone.
    pub(crate) fn is_in_place(&self, modification: &Modification) -> bool {
        self.analysis.is_applied(modification) && may_have_its_hardware(modification, self.analysis)
    }

    /// The leftover that takes the place of a group of exclusive choices. One
    /// whose presence is undetermined does too: nothing is replaced on a guess.
    pub(crate) fn leftover_in(&self, group: &str) -> Option<&'a Leftover> {
        let mut leftovers = self.catalogue.leftovers.iter();
        leftovers.find(|leftover| {
            leftover.choice.as_deref() == Some(group)
                && !matches!(self.analysis.presence(leftover), Presence::Absent)
        })
    }

    /// The leftovers that cannot be with this modification. As above, one whose
    /// presence is undetermined counts. One that the selection replaces does not.
    fn leftovers_against(
        &self,
        modification: &Modification,
        selection: &Selection<'a>,
    ) -> impl Iterator<Item = &'a Leftover> {
        let leftovers = self.catalogue.leftovers.iter();
        leftovers.filter(|leftover| {
            leftover.conflicts.contains(&modification.id)
                && !matches!(self.analysis.presence(leftover), Presence::Absent)
                && !self.is_replaced_on_request(leftover, selection)
        })
    }

    /// Whether the commands of a selected modification of its group replace this
    /// leftover. Never on a guess: it must have been found.
    fn is_replaced_on_request(&self, leftover: &Leftover, selection: &Selection<'a>) -> bool {
        matches!(leftover.disposition, Disposition::ReplacedOnRequestBy(_))
            && self.is_found(leftover)
            && matches!(
                self.takeover(leftover, selection),
                Some(Takeover::Replaced(_))
            )
    }

    /// What the commands of the selected modifications do to this leftover, if it
    /// is there.
    pub(crate) fn takeover(
        &self,
        leftover: &Leftover,
        selection: &Selection<'a>,
    ) -> Option<Takeover<'a>> {
        let selected = selection.0.iter().map(|selected| selected.modification);
        let to_run = selected.filter(|m| self.analysis.state(m).to_run());
        let to_run = Vec::from_iter(to_run);
        if let Some(by) = to_run
            .iter()
            .find(|m| leftover.replacements().contains(&m.id))
        {
            return Some(Takeover::Replaced(&by.id));
        }
        let same_group = |m: &&&Modification| m.choice.is_some() && m.choice == leftover.choice;
        let by = to_run.iter().find(same_group)?;
        Some(Takeover::Unsupported(&by.id))
    }

    /// Whether a leftover makes it the first of alternative prerequisites. As
    /// above, never on a guess.
    fn is_preferred_by_a_leftover(&self, modification: &Modification) -> bool {
        self.catalogue.leftovers.iter().any(|leftover| {
            leftover.prefers.contains(&modification.id)
                && self.is_found(leftover)
                && self.are_detected(&leftover.prefers_when)
        }) && !self.has_applied_alternative(&modification.id)
    }

    /// Whether a modification that is applied takes this one first among its
    /// alternative prerequisites. Never on a guess either.
    fn is_preferred_by(&self, dependent: &Modification, id: &String) -> bool {
        dependent.prefers.contains(id)
            && self.analysis.is_applied(dependent)
            && self.are_detected(&dependent.prefers_when)
            && !self.has_applied_alternative(id)
    }

    /// Whether another prerequisite that would do as well is already applied: a
    /// preference does not replace it, unless the user refuses it.
    fn has_applied_alternative(&self, id: &String) -> bool {
        let mut modifications = self.catalogue.modifications.iter();
        modifications.any(|other| {
            other.id != *id
                && self.analysis.is_applied(other)
                && !self.choices.refused.contains(&other.id)
                && self.catalogue.modifications.iter().any(|dependent| {
                    alternatives(dependent, self.analysis)
                        .any(|group| group.contains(id) && group.contains(&other.id))
                })
        })
    }

    pub(crate) fn are_detected(&self, detections: &[Detection]) -> bool {
        let mut detections = detections.iter();
        detections.all(|detection| self.analysis.detection(*detection) == Answer::Yes)
    }

    pub(crate) fn is_found(&self, leftover: &Leftover) -> bool {
        matches!(self.analysis.presence(leftover), Presence::Found)
    }

    /// Whether this modification is retained or already done.
    pub(crate) fn is_ensured(&self, id: &str, selection: &Selection<'a>) -> bool {
        let mut modifications = self.catalogue.modifications.iter();
        selection.contains(id)
            || modifications.any(|m| m.id == id && self.analysis.state(m) == State::Done)
    }

    /// The selection is what the plan retains, without what waits.
    pub(crate) fn warnings(
        &self,
        selection: &Selection<'a>,
        awaiting: &[Awaiting],
        next_pass: Option<&NextPass>,
        refused_kernels: Option<RefusedKernels>,
    ) -> Vec<Warning> {
        let detected = |detection| self.analysis.detection(detection) == Answer::Yes;
        let mut warnings = Vec::new();
        let refused_driver = self.refused_driver(refused_kernels.as_ref(), next_pass, selection);
        if let Some(mut expected) = self.analysis.expected_restart.clone() {
            // Done since then, by the user for example, or given up for what undoes it: the
            // plan would not try it again.
            let settled = |id: &String| {
                let mut modifications = self.catalogue.modifications.iter();
                modifications.any(|m| {
                    m.id == *id
                        && (self.analysis.state(m) == State::Done
                            || !self.undone_before_restart(m).is_empty())
                })
            };
            // The driver in place does not need this key: failing to ask for it changes nothing.
            let is_for_later = |id: &String| next_pass.is_some_and(|next| next.key.id == *id);
            let is_left = |id: &String| !settled(id) && !is_for_later(id);
            expected.unfinished.retain(is_left);
            warnings.push(Warning::RestartExpected(expected));
        }
        warnings.extend(default_kernel::warning(
            self.catalogue,
            self.analysis,
            |m| selection.contains(&m.id),
        ));
        warnings.extend(self.refused_kernels_warning(refused_kernels, selection));
        for Awaiting { key, dependents } in awaiting {
            let dependents = dependents.iter().map(|m| m.id.clone()).collect();
            let id = || key.id.clone();
            if self.is_risk_avoided(key) {
                let key = id();
                warnings.push(Warning::RiskySetupModeAvoided { key, dependents });
                continue;
            }
            if self.analysis.is_setup_mode_risky() {
                warnings.push(Warning::RiskySetupMode { key: id() });
            }
            let key = id();
            warnings.push(Warning::SetupModeNeeded { key, dependents });
        }
        warnings.extend(next_pass.map(Warning::from));
        warnings.extend(self.usage_to_choose(selection));
        warnings.extend(self.eac_entry_later(selection));
        warnings.extend(self.protected_games_on_request(selection));
        warnings.extend(self.other_unknown_key(selection));
        let reminder = self.secure_boot_reminder(selection);
        let told = refused_driver.as_ref().map(|(driver, _)| *driver);
        warnings.extend(self.not_ready_for_secure_boot(selection, reminder.as_ref(), told));
        warnings.extend(reminder);
        let former_key = self.former_key(selection);
        let tells_former_key = former_key.is_some();
        warnings.extend(former_key);
        warnings.extend(self.unsigned_kernels(selection));
        warnings.extend(self.superseded_kernels(selection));
        let blocked_by = &self.analysis.eac_entry_blocked_by;
        if !blocked_by.is_empty() && selection.contains(EAC_ENTRY) {
            warnings.push(Warning::EacEntryBlocked {
                id: EAC_ENTRY.into(),
                options: blocked_by.clone(),
            });
        }
        for modification in selection.modifications() {
            let id = modification.id.clone();
            warnings.extend(match self.analysis.older_kernel(modification) {
                Some(OlderKernel::Older { kernel, current }) => Some(Warning::OlderKernel {
                    id,
                    kernel: kernel.clone(),
                    current: current.clone(),
                }),
                Some(OlderKernel::Unknown) => Some(Warning::UnknownKernel { id }),
                None => None,
            });
        }
        warnings.extend(self.older_kernel_warning(selection));
        if detected(Detection::GpuNvidiaTooOld) {
            warnings.push(Warning::NvidiaTooOld);
        }
        if detected(Detection::GpuNvidiaCurrent) && detected(Detection::GpuNvidia580xx) {
            warnings.push(Warning::NvidiaTwoSeries);
        }
        if self.leaves_nvidia_free(selection) {
            warnings.push(Warning::NvidiaFreeDriver);
        }
        warnings.extend(refused_driver.map(|(_, warning)| warning));
        for leftover in &self.catalogue.leftovers {
            let mut with = leftover.conflicts.clone();
            with.retain(|id| selection.contains(id));
            if !with.is_empty()
                && self.is_found(leftover)
                && !self.is_replaced_on_request(leftover, selection)
            {
                let leftover = leftover.id.clone();
                warnings.push(Warning::LeftoverIncompatible { leftover, with });
            }
        }
        let modifications = self.catalogue.modifications.iter();
        for left_out in
            modifications.filter(|m| !selection.contains(&m.id) && self.analysis.is_applied(m))
        {
            let id = &left_out.id;
            let refused = self.choices.refused.contains(id);
            let rivals = selection.rivals(left_out).map(|rival| rival.modification);
            // One of them is enough to undo it, whatever the others do.
            let is_undone = selection.modifications().any(|m| m.undoes.contains(id));
            let staying = rivals.filter(|_| !is_undone);
            let with: Vec<_> = staying.map(|rival| rival.id.clone()).collect();
            if let Some(by) = self.replacement_of(left_out, selection) {
                let (applied, by) = (id.clone(), by.id.clone());
                warnings.push(Warning::AppliedReplaced { applied, by });
            } else if next_pass.is_some_and(|next| next.keeps(id)) {
                // `Warning::LocalKeyFirst` says that it stays for now.
            } else if left_out.needs_setup_mode
                && tells_former_key
                && selection.contains(LOCAL_KEY_REQUEST)
            {
                // `Warning::FormerPersonalKey` says what becomes of it.
            } else if !with.is_empty() {
                let applied = id.clone();
                warnings.push(Warning::AppliedIncompatible { applied, with });
            } else if !refused && left_out.choice.is_some() && self.is_in_place(left_out) {
                warnings.push(Warning::AppliedKept { id: id.clone() });
            }
            let leftovers = self.leftovers_against(left_out, selection);
            let leftovers = leftovers.filter(|leftover| self.is_found(leftover));
            let leftovers: Vec<_> = leftovers.map(|leftover| leftover.id.clone()).collect();
            if !leftovers.is_empty() {
                let applied = id.clone();
                warnings.push(Warning::AppliedIncompatibleLeftover { applied, leftovers });
            }
            if refused {
                warnings.push(Warning::AppliedRefused { id: id.clone() });
            }
        }
        warnings
    }

    /// What this selection replaces this modification with, if that succeeds. If not, no
    /// restart is proposed: see `needed_to_start`.
    fn replacement_of(
        &self,
        modification: &Modification,
        selection: &Selection<'a>,
    ) -> Option<&'a Modification> {
        let mut selected = selection.modifications();
        selected.find(|m| m.replaces.contains(&modification.id) && self.analysis.state(m).to_run())
    }

    /// What to do about Secure Boot, if it is off and has to be on again.
    fn secure_boot_reminder(&self, selection: &Selection<'a>) -> Option<Warning> {
        let is = |detection, answer| self.analysis.detection(detection) == answer;
        let in_setup_mode = is(Detection::SetupMode, Answer::Yes);
        let is_done = |m: &Modification| self.analysis.state(m) == State::Done;
        let mut keys = self.catalogue.modifications.iter();
        let key = keys.find(|m| {
            m.needs_setup_mode && (is_done(m) || in_setup_mode && selection.contains(&m.id))
        });
        if !in_setup_mode
            && !(is(Detection::SecureBoot, Answer::No) && is(Detection::SetupMode, Answer::No))
        {
            return None;
        }
        let expected = self.analysis.expected_restart.as_ref();
        let awaits_restart = |key: &Modification| {
            !is_done(key) || expected.is_some_and(|e| e.modifications.contains(&key.id))
        };
        match key {
            Some(key) if awaits_restart(key) => {
                let key = key.id.clone();
                Some(Warning::CheckSecureBootAfterRestart { key })
            }
            _ if in_setup_mode => Some(Warning::TurnSecureBootBackOn {
                key: key.map(|key| key.id.clone()),
            }),
            Some(key) => Some(Warning::SecureBootStillOff {
                key: key.id.clone(),
            }),
            None => None,
        }
    }

    /// The kernels to install that nothing signs: with the local key enrolled, their own commands
    /// have them signed. Where Secure Boot already matters, they come signed, or
    /// [`Self::not_ready_for_secure_boot`] tells.
    fn unsigned_kernels(&self, selection: &Selection<'a>) -> Option<Warning> {
        if !self.are_detected(&[Detection::Uefi])
            || self.analysis.lacks_secure_boot
            || self.analysis.needs_signatures() != Answer::No
            || self.analysis.local_key() == LocalKey::Enrolled
        {
            return None;
        }
        let selected = selection.modifications();
        let kernels = selected.filter(|m| m.unsigned_kernel && self.analysis.state(m).to_run());
        let kernels: Vec<_> = kernels.map(|kernel| kernel.id.clone()).collect();
        (!kernels.is_empty()).then_some(Warning::UnsignedKernels { kernels })
    }

    /// The installed kernels that a card of the series 580 rules out, if this selection has
    /// another one.
    fn superseded_kernels(&self, selection: &Selection<'a>) -> Vec<Warning> {
        let Some(by) = selection.modifications().find(|m| m.unsigned_kernel) else {
            return Vec::new();
        };
        let series = Detection::GpuNvidia580xx;
        let modifications = self.catalogue.modifications.iter();
        let superseded = modifications.filter(|m| {
            m.unsigned_kernel
                && m.when_none.contains(&series)
                && self.are_detected(&[series])
                && self.analysis.is_applied(m)
        });
        superseded
            .map(|m| Warning::SupersededKernel {
                installed: m.id.clone(),
                by: by.id.clone(),
            })
            .collect()
    }

    /// What cannot be used with Secure Boot, and that this plan leaves so. Only with a
    /// personal key, or in Setup Mode: Secure Boot is then on, or to be turned back on.
    fn not_ready_for_secure_boot(
        &self,
        selection: &Selection<'a>,
        reminder: Option<&Warning>,
        refused_driver: Option<&str>,
    ) -> Option<Warning> {
        let modifications = || self.catalogue.modifications.iter();
        let state = |m: &Modification| self.analysis.state(m);
        let key = modifications().find(|m| m.needs_setup_mode)?;
        let key_can_come = state(key) == State::Done || self.are_detected(&[Detection::SetupMode]);
        // Unreadable, it is perhaps there: only Secure Boot itself then tells that this matters.
        let has_personal_key = match self.analysis.detection(Detection::PersonalKey) {
            Answer::Yes => true,
            Answer::Undetermined => self.are_detected(&[Detection::SecureBoot]),
            Answer::No => false,
        };
        if !key_can_come && !has_personal_key {
            return None;
        }
        // On the machine once the plan is applied.
        let will_be_there = |id: &String| {
            let is_applied = |m: &Modification| m.id == *id && state(m).is_applied();
            selection.contains(id) || modifications().any(is_applied)
        };
        // Even if the user added it, the plan would leave out what is not possible.
        let can_sign =
            |m: &Modification| m.requires.contains(&key.id) && self.possible(&m.id).is_some();
        // To update, it has signed the kernels that are there, but perhaps not the next one.
        let is_kernel_to_come = selection
            .modifications()
            .any(|m| m.unsigned_kernel && !state(m).is_applied());
        let lacks_signature = |m: &Modification| {
            key_can_come
                && can_sign(m)
                && state(m) != State::Done
                && (!state(m).is_applied() || is_kernel_to_come)
                && !selection.contains(&m.id)
                && (m.requires_any.is_empty() || m.requires_any.iter().any(will_be_there))
        };
        // It is for all the CachyOS kernels but the one for Easy Anti-Cheat: once it is advised, none has to go.
        let advises_signing =
            modifications().any(|m| signs_kernels(m, self.catalogue) && lacks_signature(m));
        let verdict = kernel_verdict(self.catalogue, self.analysis, |m| {
            self.is_ensured(&m.id, selection)
        });
        // Nothing says that the key of the firmware is this one, or that it signed the kernels.
        // They perhaps have their signature, and none can come: it would wait for the Setup
        // Mode, for example.
        let perhaps_signed = verdict == KernelVerdict::Undetermined && !advises_signing;
        let refused_once_signed = (verdict == KernelVerdict::Refused(KernelRefusal::RefusesDriver))
            .then_some(NotReadyReason::RefusesDriver);
        let is_usable = verdict == KernelVerdict::Usable;
        let can_start = is_usable || refused_once_signed.is_some();
        let is_refused = |m: &Modification| {
            let refusing = |detection: &Detection| {
                Detection::SIGNATURES.contains(detection)
                    && self.analysis.detection(*detection) == Answer::Yes
            };
            (m.unsigned_kernel || m.when_none.iter().any(refusing)) && state(m).is_applied()
        };
        // A kernel that is not the default one prevents nothing.
        let lacks_fedora = self.fedora_default_to_play(selection);
        let starts_fedora = way_back_to_fedora(self.catalogue).is_some_and(|m| {
            selection.contains(&m.id) || state(m) == State::Done && !selection.has_rival_of(m)
        }) || lacks_fedora.is_some();
        let is_kernel = |id: &String| modifications().any(|m| m.unsigned_kernel && m.id == *id);
        let can_wait = |m: &Modification| {
            starts_fedora && (m.unsigned_kernel || m.requires_any.iter().any(is_kernel))
        };
        let reason = |m: &Modification| {
            if can_wait(m) {
                None
            } else if lacks_signature(m) {
                Some(NotReadyReason::ToDo)
            } else if m.unsigned_kernel && can_start {
                refused_once_signed.filter(|_| state(m).is_applied())
            } else if m.unsigned_kernel && perhaps_signed {
                state(m)
                    .is_applied()
                    .then_some(NotReadyReason::Undetermined)
            } else if is_refused(m) && !(m.unsigned_kernel && advises_signing) {
                Some(NotReadyReason::Incompatible)
            } else if self.analysis.signer(m) == Some(Signer::Another)
                && refused_driver != Some(m.id.as_str())
                && !(selection.contains(&m.id) && state(m).to_run())
                && self.replacement_of(m, selection).is_none()
            {
                Some(NotReadyReason::OtherKey)
            } else {
                None
            }
        };
        let mut not_ready: Vec<_> = modifications()
            .filter(|m| m.needed_to_start)
            .filter_map(|m| {
                Some(NotReady {
                    reason: reason(m)?,
                    id: m.id.clone(),
                })
            })
            .collect();
        // For the protected games, it is all that the kernels lack: signing one would bring
        // the personal key.
        not_ready.extend(lacks_fedora.map(|m| NotReady {
            reason: NotReadyReason::ToDo,
            id: m.id.clone(),
        }));
        let leftovers = self.catalogue.leftovers.iter();
        // One that is perhaps there may have come before the key that signs the next ones.
        let are_signed = KernelVerdict::Usable
            == signature_verdict(self.catalogue, self.analysis, |m| {
                self.is_ensured(&m.id, selection)
            });
        let other_kernels: Vec<_> = leftovers
            .filter(|l| l.unsigned_kernel && !starts_fedora && !are_signed)
            .collect();
        let found = other_kernels
            .iter()
            .filter(|l| self.is_found(l) && !advises_signing);
        not_ready.extend(found.map(|leftover| NotReady {
            reason: if perhaps_signed {
                NotReadyReason::Undetermined
            } else {
                refused_once_signed.unwrap_or(NotReadyReason::Incompatible)
            },
            id: leftover.id.clone(),
        }));
        // Whatever the answer would be, this is enough.
        if perhaps_signed && !not_ready.is_empty() && !starts_fedora {
            let fedora = way_back_to_fedora(self.catalogue);
            let fedora = fedora.filter(|m| self.possible(&m.id).is_some());
            not_ready.extend(fedora.map(|m| NotReady {
                reason: NotReadyReason::ToDo,
                id: m.id.clone(),
            }));
        }
        // The settings of the firmware are proposed next, to turn it on: nothing is left
        // to a guess. A normal restart comes with a new analysis.
        let is_proposed = matches!(
            reminder,
            Some(Warning::SecureBootStillOff { .. } | Warning::TurnSecureBootBackOn { .. })
        );
        if is_proposed {
            let kernels = modifications().filter(|m| m.unsigned_kernel && !starts_fedora);
            let unknown = kernels.filter(|m| self.is_unknown(m) && !selection.contains(&m.id));
            let perhaps = other_kernels.iter().filter(|leftover| {
                matches!(self.analysis.presence(leftover), Presence::Undetermined(_))
            });
            let ids = unknown.map(|m| &m.id).chain(perhaps.map(|l| &l.id));
            not_ready.extend(ids.map(|id| NotReady {
                reason: NotReadyReason::Undetermined,
                id: id.clone(),
            }));
            let driver = self.driver_not_established(selection);
            not_ready.extend(driver.filter(|driver| not_ready.iter().all(|n| n.id != driver.id)));
        }
        (!not_ready.is_empty()).then_some(Warning::NotReadyForSecureBoot {
            modifications: not_ready,
            at_next_start: !is_proposed,
        })
    }

    /// Whether nothing tells if it is on the machine.
    pub(crate) fn is_unknown(&self, modification: &Modification) -> bool {
        let state = self.analysis.state(modification);
        !state.is_applied() && state != State::ToDo
    }

    /// The driver for the NVIDIA card, if this selection leaves the one that is there, or
    /// perhaps there, and nothing says that Secure Boot would accept it.
    fn driver_not_established(&self, selection: &Selection<'a>) -> Option<NotReady> {
        let drivers = || {
            let modifications = self.catalogue.modifications.iter();
            modifications.filter(|m| m.choice.as_deref() == Some(NVIDIA_DRIVERS))
        };
        let not_ready = |id: &String, reason| {
            let id = id.clone();
            Some(NotReady { id, reason })
        };
        if let Some(leftover) = self.leftover_in(NVIDIA_DRIVERS)
            && self.takeover(leftover, selection).is_none()
        {
            let found = self.is_found(leftover);
            return not_ready(
                &leftover.id,
                if found {
                    NotReadyReason::UnknownSigner
                } else {
                    NotReadyReason::Undetermined
                },
            );
        }
        // Its commands install it again, or replace the other one.
        if drivers().any(|m| selection.contains(&m.id) && self.analysis.state(m).to_run()) {
            return None;
        }
        let may_be_there =
            |m: &&Modification| self.is_unknown(m) && may_have_its_hardware(m, self.analysis);
        let Some(driver) = drivers().find(|m| self.is_in_place(m)) else {
            let perhaps = drivers().find(may_be_there)?;
            return not_ready(&perhaps.id, NotReadyReason::Undetermined);
        };
        let mut keys = driver.requires_if_secure_boot.iter();
        if !keys.any(|key| self.is_ensured(key, selection)) {
            return not_ready(&driver.id, NotReadyReason::MissingKey);
        }
        match self.analysis.signer(driver) {
            Some(Signer::Undetermined) => not_ready(&driver.id, NotReadyReason::Undetermined),
            _ => None,
        }
    }

    fn leaves_nvidia_free(&self, selection: &Selection<'a>) -> bool {
        let modifications = self.catalogue.modifications.iter();
        let drivers = modifications.filter(|m| m.choice.as_deref() == Some(NVIDIA_DRIVERS));
        let drivers = Vec::from_iter(drivers);
        let leftover = self.leftover_in(NVIDIA_DRIVERS);
        if leftover.is_some_and(|leftover| self.is_found(leftover)) {
            return false;
        }
        drivers.iter().any(|m| suits(m, self.analysis))
            && !drivers
                .iter()
                .any(|m| selection.contains(&m.id) || self.analysis.is_applied(m))
    }

    /// The selected modifications that need this one.
    pub(crate) fn dependents(
        &self,
        modification: &Modification,
        selection: &Selection<'a>,
    ) -> Vec<String> {
        let selected = selection.0.iter().map(|selected| selected.modification);
        selected
            .filter(|dependent| {
                let alternatives = alternatives(dependent, self.analysis);
                let mut needed = alternatives.chain([dependent.requires.as_slice()]);
                let lift = self.lift_of(dependent);
                needed.any(|ids| ids.contains(&modification.id))
                    || lift.is_some_and(|lift| lift.id == modification.id)
            })
            .map(|dependent| dependent.id.clone())
            .collect()
    }

    /// All that keeps a modification out of the final selection, the main reason
    /// first. Empty for one that is applied on demand, unless the user spoke of
    /// it. What waits for the Setup Mode is in the selection, and keeps others out
    /// like the rest of it, but `retained` is without it.
    pub(crate) fn excluded_reasons(
        &self,
        modification: &Modification,
        selection: &Selection<'a>,
        retained: &Selection<'a>,
        given_up: &[&Modification],
    ) -> Vec<ExcludedReason> {
        let added = self.choices.added.contains(&modification.id);
        let refused = self.choices.refused.contains(&modification.id);
        if modification.on_demand && !added && !refused {
            return Vec::new();
        }
        let mut reasons = unsuited_reasons(modification, self.analysis);
        let lift = self
            .possible(&modification.id)
            .and_then(|m| self.lift_of(m));
        let refused_lift = lift.filter(|lift| self.choices.refused.contains(&lift.id));
        if let [ExcludedReason::RuledOut { lifted_by, .. }] = &mut reasons[..]
            && refused_lift.is_none()
        {
            *lifted_by = lift.map(|lift| lift.id.clone());
        }
        let suited = reasons.is_empty();
        if refused {
            reasons.push(ExcludedReason::Refused);
        }
        let undone = self.undone_before_restart(modification);
        let comes_by_itself = self.is_preselected(modification) || modification.choice.is_some();
        if comes_by_itself && !added && !undone.is_empty() {
            reasons.push(ExcludedReason::UndoesBeforeRestart { undone });
        }
        let rivals = selection.rivals(modification).map(|s| s.modification);
        let (same_group, incompatible): (Vec<_>, Vec<_>) =
            rivals.partition(|rival| same_group(modification, rival));
        if let Some(retained) = same_group.first() {
            reasons.push(ExcludedReason::OtherChoice {
                retained: retained.id.clone(),
            });
        } else if suited {
            reasons.extend(self.vacancy_reason(modification, selection, given_up));
        }
        let on_request = added || !comes_by_itself;
        if !comes_by_itself && !added && !refused {
            reasons.push(ExcludedReason::NotSelected);
        }
        if !incompatible.is_empty() {
            reasons.push(ExcludedReason::Incompatible {
                with: incompatible.iter().map(|m| m.id.clone()).collect(),
            });
        }
        // An addition is not kept out by a leftover.
        let leftovers = self.leftovers_against(modification, retained);
        let leftovers = leftovers.filter(|_| !added);
        let leftovers: Vec<_> = leftovers.map(|leftover| leftover.id.clone()).collect();
        if !leftovers.is_empty() {
            reasons.push(ExcludedReason::LeftoverIncompatible { leftovers });
        }
        if let Some(lift) = refused_lift {
            let missing = vec![lift.id.clone()];
            reasons.push(ExcludedReason::MissingPrerequisites { missing });
        }
        let available = |id: &str| self.is_available(id, selection, on_request);
        let unmet = self.unmet_prerequisites(modification, &available);
        reasons.extend(unmet.into_iter().map(|reason| match on_request {
            true => reason,
            false => self.with_its_key(reason, modification),
        }));
        // To know before asking for it: this key takes a restart, or a step in the firmware. What
        // nobody asked for gives way to it.
        let is_open = selection
            .rivals(modification)
            .all(|rival| rival.choice.is_none());
        let is_not_selected = reasons.first() == Some(&ExcludedReason::NotSelected);
        if modification.unsigned_kernel && is_not_selected && is_open {
            let available = |id: &str| self.is_available(id, selection, false);
            let unmet = self.unmet_prerequisites(modification, &available);
            let key = unmet
                .into_iter()
                .map(|reason| self.with_its_key(reason, modification));
            let key = key.filter(|r| matches!(r, ExcludedReason::KeyOnRequest { .. }));
            reasons.splice(..0, key);
        }
        let group = modification.choice.as_deref();
        if suited
            && same_group.is_empty()
            && group.is_some_and(|group| self.waits_for_a_usage(group))
        {
            if reasons.is_empty() {
                reasons.push(ExcludedReason::NotSelected);
            }
            // The key comes before what the plan retains in the meantime.
            reasons.sort_by_key(|r| !matches!(r, ExcludedReason::KeyOnRequest { .. }));
        }
        if reasons.is_empty() && modification.on_demand {
            reasons.push(ExcludedReason::NotRequired);
        }
        if reasons.is_empty() {
            // Each prerequisite could come, but not all of them together.
            reasons = self.unmet_prerequisites(modification, &|id| selection.contains(id));
        }
        if reasons.is_empty() {
            // What it needs only came afterwards, for something else: the enrolled local key, for
            // example, with a CachyOS kernel that is there. The user may still ask for this one.
            reasons.push(ExcludedReason::NotSelected);
        }
        reasons
    }

    /// Why a group stays empty although this member of it suits the machine.
    fn vacancy_reason(
        &self,
        modification: &Modification,
        selection: &Selection<'a>,
        given_up: &[&Modification],
    ) -> Option<ExcludedReason> {
        // What the user added comes first: it would also keep this one out.
        let mut rivals = selection.rivals(modification);
        if rivals.any(|rival| rival.choice.is_some()) {
            return None;
        }
        if let Some(first) = given_up.iter().find(|m| same_group(m, modification)) {
            return Some(ExcludedReason::NoSubstitute {
                preselected: first.id.clone(),
            });
        }
        let mut others = self.catalogue.modifications.iter();
        let applied = others.find(|m| same_group(m, modification) && self.is_in_place(m));
        // What is applied has its own reasons to be left out.
        if self.is_in_place(modification) {
            return None;
        }
        if let Some(applied) = applied {
            return Some(ExcludedReason::OtherApplied {
                applied: applied.id.clone(),
            });
        }
        let leftover = self.leftover_in(modification.choice.as_ref()?)?;
        let supported = leftover.replacements().contains(&modification.id);
        let leftover = leftover.id.clone();
        Some(if supported {
            ExcludedReason::LeftoverInPlace { leftover }
        } else {
            ExcludedReason::UnsupportedReplacement { leftover }
        })
    }

    /// The prerequisites that are not available.
    fn unmet_prerequisites(
        &self,
        modification: &Modification,
        available: &dyn Fn(&str) -> bool,
    ) -> Vec<ExcludedReason> {
        let unavailable = |id: &&String| !available(id);
        let mut reasons = Vec::new();
        let missing: Vec<_> = modification.requires.iter().filter(unavailable).collect();
        if !missing.is_empty() {
            reasons.push(ExcludedReason::MissingPrerequisites {
                missing: missing.into_iter().cloned().collect(),
            });
        }
        for candidates in alternatives(modification, self.analysis) {
            if !candidates.is_empty() && candidates.iter().all(|id| unavailable(&id)) {
                reasons.push(ExcludedReason::NoAlternativePrerequisite {
                    candidates: candidates.to_vec(),
                });
            }
        }
        reasons
    }

    /// Says so if all that is missing is a key that only comes on request.
    fn with_its_key(&self, unmet: ExcludedReason, dependent: &Modification) -> ExcludedReason {
        let (ExcludedReason::MissingPrerequisites { missing: ids }
        | ExcludedReason::NoAlternativePrerequisite { candidates: ids }) = &unmet
        else {
            return unmet;
        };
        let is_on_request = |key: &Modification| {
            let is_local = dependent.unsigned_kernel
                && key.id == LOCAL_KEY_REQUEST
                && self.analysis.local_key() != LocalKey::Leaving
                && self.analysis.state(key) != State::Done;
            (is_local || self.is_key_on_request(key)) && !self.choices.refused.contains(&key.id)
        };
        match self.possible_among(ids, dependent)[..] {
            [key] if is_on_request(key) => ExcludedReason::KeyOnRequest {
                key: key.id.clone(),
                setup_mode: key.needs_setup_mode,
            },
            _ => unmet,
        }
    }

    /// Whether a prerequisite is selected, or would come with what needs it,
    /// retained by itself or on request.
    fn is_available(&self, id: &str, selection: &Selection<'a>, on_request: bool) -> bool {
        if selection.contains(id) {
            return true;
        }
        self.possible(id).is_some_and(|prerequisite| {
            let automatic = self.is_preselected(prerequisite) && prerequisite.choice.is_none();
            (on_request || automatic && !self.is_key_on_request(prerequisite))
                && !self.choices.refused.contains(&prerequisite.id)
                // On request, it comes before what nobody asked for.
                && selection
                    .rivals(prerequisite)
                    .all(|rival| on_request && rival.choice.is_none())
                && (on_request
                    || self
                        .leftovers_against(prerequisite, selection)
                        .next()
                        .is_none())
                && (on_request || self.undone_before_restart(prerequisite).is_empty())
                && self
                    .unmet_prerequisites(prerequisite, &|id| {
                        self.is_available(id, selection, on_request)
                    })
                    .is_empty()
        })
    }
}

/// Whether the detections make it the first choice of its group.
pub(crate) fn is_preferred(modification: &Modification, analysis: &Analysis) -> bool {
    let mut detections = modification.default_when.iter();
    !modification.default_when.is_empty()
        && detections.all(|detection| analysis.detection(*detection) == Answer::Yes)
}

/// The groups of prerequisites of which one is enough on this machine. Next to an NVIDIA card, a
/// CachyOS kernel and what makes it start by default only take the local key: it refuses a driver
/// that a key of the firmware signed (https://github.com/CachyOS/copr-linux-cachyos/issues/101).
pub(crate) fn alternatives<'a>(
    modification: &'a Modification,
    analysis: &Analysis,
) -> impl Iterator<Item = &'a [String]> + use<'a> {
    let signed = analysis.needs_signatures() == Answer::Yes;
    let nvidia = may_have_nvidia_card(analysis);
    let keys = modification.requires_if_secure_boot.as_slice();
    let local_key = keys.iter().find(|key| *key == LOCAL_KEY_REQUEST);
    let keys = match local_key.filter(|_| nvidia && !is_driver(modification)) {
        Some(key) => std::slice::from_ref(key),
        None => keys,
    };
    let alternatives = [
        Some(modification.requires_any.as_slice()),
        signed.then_some(keys),
        nvidia.then_some(modification.requires_if_nvidia.as_slice()),
    ];
    alternatives.into_iter().flatten()
}

/// Alternative prerequisites of which one is needed and none is selected.
fn unmet_alternatives<'a>(
    modification: &'a Modification,
    analysis: &Analysis,
    selection: &Selection<'_>,
) -> Option<&'a [String]> {
    alternatives(modification, analysis).find(|candidates| {
        !candidates.is_empty() && !candidates.iter().any(|id| selection.contains(id))
    })
}
