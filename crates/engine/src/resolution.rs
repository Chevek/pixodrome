//! Which modifications are retained together: the choices of the user, what they
//! need, then what comes by itself.

use crate::cachyos;
use crate::former_key::is_signed_by_former_key;
use crate::local_key_first::{LOCAL_KEY_REQUEST, NextPass};
use crate::role::LeftoverRole;
use crate::secure_boot::may_have_nvidia_card;
use crate::software_conflicts;
use crate::software_module::ModuleObstacle;
use crate::states::Presence;
use crate::suitability::{
    exclude_each_other, lift_of, may_have_its_hardware, same_group, suits, unsuited_reasons,
};
use crate::{
    Analysis, Answer, Catalogue, ChoiceError, Choices, Detection, Disposition, ExcludedReason,
    Leftover, LocalKey, Mode, Modification, State, Warning,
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

    pub(crate) fn keeping(&self, is_kept: impl Fn(&Modification) -> bool) -> Self {
        let mut rest = self.clone();
        rest.0.retain(|selected| is_kept(selected.modification));
        rest
    }

    /// With these, which the decision about the kernel, the driver and the key brings.
    pub(crate) fn with_entries(mut self, entries: &[&'a Modification]) -> Self {
        self.0.extend(entries.iter().map(|entry| Selected {
            modification: entry,
            choice: None,
        }));
        self
    }

    /// The same, with the choice that brought each of these entries. The others keep theirs.
    pub(crate) fn with_choices(
        mut self,
        choice: impl Fn(&Modification) -> Option<&'a str>,
    ) -> Self {
        for selected in &mut self.0 {
            if selected.modification.role.is_some() {
                selected.choice = choice(selected.modification);
            }
        }
        self
    }

    pub(crate) fn modifications(&self) -> impl Iterator<Item = &'a Modification> {
        self.0.iter().map(|selected| selected.modification)
    }

    pub(crate) fn has_rival_of(&self, modification: &Modification) -> bool {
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
    /// What has a role in the decision about the kernel, the driver and the key is already settled:
    /// these rules neither add any nor replace it.
    follows_decision: bool,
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
            follows_decision: false,
        };
        let suits = |m: &Modification| suits(m, analysis);
        resolution.essentials = resolution.grow(Selection::default(), |m, selection| {
            m.mode == Mode::Essential && suits(m) && !selection.has_rival_of(m)
        });
        let essentials = &resolution.essentials;
        let mut possible = resolution.grow(essentials.clone(), |m, _| {
            (suits(m) || resolution.lift_of(m).is_some()) && !essentials.has_rival_of(m)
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

    /// For the modifications around the decision.
    pub(crate) fn around_decision(
        catalogue: &'a Catalogue,
        analysis: &'i Analysis,
        choices: &'i Choices,
    ) -> Self {
        Self {
            follows_decision: true,
            ..Self::new(catalogue, analysis, choices)
        }
    }

    fn is_settled(&self, modification: &Modification) -> bool {
        self.follows_decision && modification.role.is_some()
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
        // The decision needs less than the catalogue: a key that is there, but refused, for example.
        let others = selection
            .modifications()
            .filter(|m| !ordered.contains(&m.id));
        let others = Vec::from_iter(others);
        let ordered = ordered.0.into_iter().map(|selected| selected.modification);
        ordered.chain(others)
    }

    /// What this modification would undo although it was just applied, and waits for a
    /// restart. Nothing for what is not there any more.
    fn undone_before_restart(&self, modification: &Modification) -> Vec<String> {
        let Some(expected) = &self.analysis.expected_restart else {
            return Vec::new();
        };
        let modifications = self.catalogue.modifications.iter();
        modifications
            .filter(|m| modification.undoes(m))
            .filter(|m| expected.modifications.contains(&m.id))
            .filter(|m| self.analysis.state(m) != State::ToDo)
            .map(|m| m.id.clone())
            .collect()
    }

    /// The essentials, the possible additions of the user and all they need.
    /// What is applied on demand only comes with what needs it.
    pub(crate) fn follow_choices(&self) -> Result<Selection<'a>, ChoiceError> {
        self.follow_choices_from(self.essentials.clone())
    }

    /// The same, with what is already selected.
    pub(crate) fn follow_choices_from(
        &self,
        mut selection: Selection<'a>,
    ) -> Result<Selection<'a>, ChoiceError> {
        for id in &self.choices.added {
            let possible = self.possible(id).filter(|m| !m.on_demand);
            // Software gives way without an error, and its reasons say to what.
            let is_free = |m: &&Modification| {
                !m.is_software()
                    || !selection.has_rival_of(m)
                        && self.in_the_way(m, &selection).is_empty()
                        && self.obstacle(m, &selection).is_none()
                        && self.has_alternatives(m, &selection)
            };
            if let Some(modification) = possible.filter(|m| !self.is_settled(m)).filter(is_free) {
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

    /// Whether this selection could have it. The decision about the driver, the kernel and the key is
    /// already taken: nothing brings what it left out, nor what depends on that.
    fn can_come(&self, modification: &Modification, selection: &Selection<'a>) -> bool {
        let is_left_out = |id: &String| {
            let settled = self.possible(id).filter(|m| self.is_settled(m));
            settled.is_some() && !selection.contains(id)
        };
        !is_left_out(&modification.id) && !modification.requires.iter().any(is_left_out)
    }

    /// Whether one of each group of its alternatives could come, or is there.
    fn has_alternatives(&self, modification: &Modification, selection: &Selection<'a>) -> bool {
        alternatives(modification, self.analysis).all(|candidates| {
            let mut possible = candidates.iter().filter_map(|id| self.possible(id));
            candidates.is_empty() || possible.any(|m| self.can_come(m, selection))
        })
    }

    /// The possible alternatives of which one is still to add, the best first,
    /// and the choice that needs it.
    fn lacking_alternative(
        &self,
        selection: &Selection<'a>,
    ) -> Option<(Vec<&'a Modification>, &'a str)> {
        let (candidates, choice) = selection.0.iter().find_map(|selected| {
            let unmet = unmet_alternatives(selected.modification, self.analysis, selection)?;
            Some((unmet, selected.choice?))
        })?;
        let candidates = candidates.iter().filter_map(|id| self.possible(id));
        let candidates = candidates.filter(|m| self.can_come(m, selection));
        let mut candidates = Vec::from_iter(candidates);
        // One that would be retained anyway spares the user an addition.
        let (anyway, _) = self.preselect(selection.clone());
        candidates.sort_by_key(|candidate| {
            let added = self.choices.added.contains(&candidate.id);
            // A key that is enrolled is used again, rather than asking for another one.
            let applied = self.analysis.is_applied(candidate);
            let anyway = anyway.contains(&candidate.id);
            (!added, !applied, !anyway)
        });
        Some((candidates, choice))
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
        let on_their_own = || {
            let modifications = modifications.iter();
            modifications.filter(|m| !m.on_demand && !self.is_settled(m))
        };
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
                (!applied, !m.default)
            });
            // What is applied is never replaced without being asked, even if it
            // cannot be retained: no other member is then considered.
            if members.iter().any(|m| self.is_in_place(m)) {
                members.retain(|m| self.is_in_place(m));
            } else if self.leftover_in(group).is_some() {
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
                && (self.is_preselected(modification)
                    || self.software_behind(modification, &selection).is_some()
                    || self.comes_back(modification))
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

    /// The software of this selection that brings this one with it. What only accompanies software
    /// comes with its installation, not with its update: the user may have removed it since.
    pub(crate) fn software_behind<'m>(
        &self,
        modification: &'m Modification,
        selection: &Selection<'a>,
    ) -> Option<&'m str> {
        let software = modification.comes_with()?;
        let mut selected = selection.modifications();
        let found = selected.find(|m| m.id == software)?;
        let is_update = modification.accompanies.is_some() && self.analysis.is_applied(found);
        (!is_update).then_some(software)
    }

    /// Whether this installed software lost its module, or the signature of it: another kernel starts
    /// by default, or the local key came since. It is given back without being asked for. Not what is
    /// missing for another reason, such as a build that fails: it would come at each plan, in vain.
    pub(crate) fn comes_back(&self, modification: &Modification) -> bool {
        self.analysis.has_lost_parts(modification)
    }

    /// What prevents its module, unless it only waits for the local key: it is then selected, and
    /// `decided.rs` leaves it for the next pass.
    fn obstacle(
        &self,
        modification: &Modification,
        selection: &Selection<'a>,
    ) -> Option<ExcludedReason> {
        let comes = |m: &Modification| selection.contains(&m.id);
        ModuleObstacle::of(modification, self.catalogue, self.analysis, comes)?.reason()
    }

    /// Whether it only completes software that neither comes nor is there: the plan does not name it.
    fn completes_nothing(&self, modification: &Modification, selection: &Selection<'a>) -> bool {
        let Some(software) = modification.comes_with() else {
            return false;
        };
        let mut modifications = self.catalogue.modifications.iter();
        let is_applied = |m: &Modification| self.analysis.is_applied(m);
        !selection.contains(software)
            && !is_applied(modification)
            && !modifications.any(|m| m.id == software && is_applied(m))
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
        if self.is_settled(modification)
            || !suits(modification, self.analysis)
            || refused.contains(&modification.id)
            || !self.undone_before_restart(modification).is_empty()
            || !self.in_the_way(modification, selection).is_empty()
            || self.obstacle(modification, selection).is_some()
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
            // The software that it completes stays as it is.
            if self.comes_back(modification) && self.analysis.is_applied(prerequisite) {
                return Some(selection.clone());
            }
            let automatic = self.is_preselected(prerequisite) && prerequisite.choice.is_none();
            automatic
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
            candidates.sort_by_key(|id| !self.choices.added.contains(id));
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

    /// The leftover that this software replaces if the user adds it. As above, one whose presence is
    /// undetermined counts.
    fn leftover_replaced_by(&self, software: &Modification) -> Option<&'a Leftover> {
        let mut leftovers = self.catalogue.leftovers.iter();
        leftovers.find(|leftover| {
            let is_on_request = matches!(leftover.disposition, Disposition::ReplacedOnRequestBy(_));
            is_on_request
                && leftover.replacements().contains(&software.id)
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

    /// What is there, that the plan does not retain, and that this software cannot be with.
    fn in_the_way(
        &self,
        modification: &Modification,
        selection: &Selection<'a>,
    ) -> Vec<&'a Modification> {
        let comes = |m: &Modification| selection.contains(&m.id);
        let is_there = |m: &Modification| self.analysis.is_applied(m);
        software_conflicts::in_the_way(modification, self.catalogue, comes, is_there)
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

    /// What the user has to know, with what the decision explains of the kernel, the driver and the
    /// key. The selection is what the plan retains, without what waits.
    pub(crate) fn warnings(
        &self,
        selection: &Selection<'a>,
        next_pass: Option<&NextPass>,
        mut explained: Vec<Warning>,
    ) -> Vec<Warning> {
        // Nothing else may be applied until this driver works.
        let is_module = |w: &Warning| matches!(w, Warning::DriverModuleMissing { .. });
        let place = usize::from(explained.first().is_some_and(is_module));
        let former_kernel = self.analysis.former_fedora_kernel.as_ref();
        let first = [
            self.restart_expected(next_pass),
            self.analysis.end_of_life.map(Warning::EndOfLife),
            former_kernel.and_then(|left| left.warning(self.analysis, selection)),
            self.analysis.desktop_warning.clone(),
        ];
        explained.splice(place..place, first.into_iter().flatten());
        explained.extend(self.what_stays(selection, next_pass, |m| m.role.is_some()));
        explained.extend(software_conflicts::warnings(
            self.catalogue,
            self.analysis,
            selection,
        ));
        explained
    }

    pub(crate) fn restart_expected(&self, next_pass: Option<&NextPass>) -> Option<Warning> {
        let mut expected = self.analysis.expected_restart.clone()?;
        // Done since then, by the user for example, or given up for what undoes it: the plan would
        // not try it again.
        let settled = |id: &String| {
            let mut modifications = self.catalogue.modifications.iter();
            modifications.any(|m| {
                m.id == *id
                    && (self.analysis.state(m) == State::Done
                        || !self.undone_before_restart(m).is_empty())
            })
        };
        // The driver in place does not need this key: failing to ask for it changes nothing.
        let is_for_later = |id: &String| next_pass.is_some_and(|next| next.is_only_for_later(id));
        let is_left = |id: &String| !settled(id) && !is_for_later(id);
        expected.unfinished.retain(is_left);
        Some(Warning::RestartExpected(expected))
    }

    /// What is there and does not go with this selection. `is_explained`: what is between two of
    /// these is already told.
    pub(crate) fn what_stays(
        &self,
        selection: &Selection<'a>,
        next_pass: Option<&NextPass>,
        is_explained: impl Fn(&Modification) -> bool,
    ) -> Vec<Warning> {
        let mut warnings = Vec::new();
        let selected = |ids: &[String], also_explained: bool| -> Vec<String> {
            let retained = selection.modifications().filter(|m| ids.contains(&m.id));
            let retained = retained.filter(|m| also_explained || !is_explained(m));
            retained.map(|m| m.id.clone()).collect()
        };
        for leftover in &self.catalogue.leftovers {
            // What Secure Boot and the driver make of this kernel is explained apart.
            let is_kernel = leftover.role == Some(LeftoverRole::OtherCachyos);
            let with = selected(&leftover.conflicts, !is_kernel);
            if !with.is_empty()
                && self.is_found(leftover)
                && !self.is_replaced_on_request(leftover, selection)
            {
                let leftover = leftover.id.clone();
                warnings.push(Warning::LeftoverIncompatible { leftover, with });
            }
        }
        let modifications = self.catalogue.modifications.iter();
        for left_out in modifications.filter(|m| {
            !selection.contains(&m.id)
                && self.analysis.is_applied(m)
                && software_conflicts::removed_by(m, selection, self.analysis).is_none()
        }) {
            let id = &left_out.id;
            let is_told = is_explained(left_out);
            let refused = self.choices.refused.contains(id);
            let rivals = selection.rivals(left_out).map(|rival| rival.modification);
            // One of them is enough to undo it, whatever the others do.
            let is_undone = selection.modifications().any(|m| m.undoes(left_out));
            let staying = rivals.filter(|rival| !is_undone && !(is_told && is_explained(rival)));
            let with: Vec<_> = staying.map(|rival| rival.id.clone()).collect();
            if next_pass.is_some_and(|next| next.keeps(id)) {
                // `Warning::LocalKeyFirst` says that it stays for now.
            } else if !with.is_empty() {
                let applied = id.clone();
                warnings.push(Warning::AppliedIncompatible { applied, with });
            } else if !refused
                && !is_told
                && left_out.choice.is_some()
                && self.is_in_place(left_out)
            {
                warnings.push(Warning::AppliedKept { id: id.clone() });
            }
            let leftovers = self.leftovers_against(left_out, selection);
            let leftovers =
                leftovers.filter(|l| self.is_found(l) && !(is_told && l.role.is_some()));
            let leftovers: Vec<_> = leftovers.map(|leftover| leftover.id.clone()).collect();
            // The user alone asked for software, and was told then: both stay as long as they want.
            if !leftovers.is_empty() && !left_out.is_software() {
                let applied = id.clone();
                warnings.push(Warning::AppliedIncompatibleLeftover { applied, leftovers });
            }
            if refused {
                let id = id.clone();
                warnings.push(match left_out.is_software() {
                    true => Warning::InstalledSoftwareRefused { id },
                    false => Warning::AppliedRefused { id },
                });
            }
        }
        warnings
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
    /// it. What waits for the local key is in the selection, and keeps others out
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
        let is_silent = modification.on_demand || self.completes_nothing(modification, selection);
        if is_silent && !added && !refused {
            return Vec::new();
        }
        let mut reasons = unsuited_reasons(modification, self.analysis);
        reasons.extend(self.obstacle(modification, selection));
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
        let comes_by_itself = self.is_preselected(modification)
            || modification.choice.is_some()
            || self.software_behind(modification, selection).is_some()
            || self.comes_back(modification);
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
        // Which already says that only the user can add it.
        let is_in_its_place =
            |r: &ExcludedReason| matches!(r, ExcludedReason::LeftoverInPlace { .. });
        if !comes_by_itself && !added && !refused && !reasons.iter().any(is_in_its_place) {
            reasons.push(ExcludedReason::NotSelected);
        }
        let in_the_way = self.in_the_way(modification, selection);
        if !incompatible.is_empty() || !in_the_way.is_empty() {
            let with = incompatible.into_iter().chain(in_the_way);
            reasons.push(ExcludedReason::Incompatible {
                with: with.map(|m| m.id.clone()).collect(),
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
        let stays = |id: &str| {
            let mut modifications = self.catalogue.modifications.iter();
            self.comes_back(modification)
                && modifications.any(|m| m.id == id && self.analysis.is_applied(m))
        };
        let available = |id: &str| self.is_available(id, selection, on_request) || stays(id);
        let unmet = self.unmet_prerequisites(modification, &available);
        let unmet = unmet.into_iter().map(|reason| match on_request {
            true => reason,
            false => self.with_its_key(reason, modification),
        });
        // Asking for this software would not be enough: that comes first, so that nobody offers it.
        let is_offered = |r: &ExcludedReason| *r == ExcludedReason::NotSelected;
        let first = (reasons.iter().position(is_offered)).filter(|_| modification.is_software());
        let place = first.unwrap_or(reasons.len());
        reasons.splice(place..place, unmet);
        // To know before asking for it: this key takes a restart. What nobody asked for gives way to it.
        let is_open = selection
            .rivals(modification)
            .all(|rival| rival.choice.is_none());
        let is_not_selected = reasons.first() == Some(&ExcludedReason::NotSelected);
        if modification.is_cachyos_kernel() && is_not_selected && is_open {
            let available = |id: &str| self.is_available(id, selection, false);
            let unmet = self.unmet_prerequisites(modification, &available);
            let key = unmet
                .into_iter()
                .map(|reason| self.with_its_key(reason, modification));
            let key = key.filter(|r| matches!(r, ExcludedReason::KeyOnRequest { .. }));
            reasons.splice(..0, key);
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

    /// Why a group stays empty although this member of it suits the machine, or what this software
    /// would replace.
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
        let leftover = match &modification.choice {
            Some(group) => self.leftover_in(group)?,
            None => self.leftover_replaced_by(modification)?,
        };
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
            let is_local = dependent.is_cachyos_kernel()
                && key.id == LOCAL_KEY_REQUEST
                && self.analysis.local_key() != LocalKey::Leaving
                && self.analysis.state(key) != State::Done;
            is_local && !self.choices.refused.contains(&key.id)
        };
        let possible = ids.iter().filter_map(|id| self.possible(id));
        match Vec::from_iter(possible)[..] {
            [key] if is_on_request(key) => ExcludedReason::KeyOnRequest {
                key: key.id.clone(),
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
            (on_request || automatic)
                && !self.is_settled(prerequisite)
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

/// The groups of prerequisites of which one is enough on this machine.
pub(crate) fn alternatives<'a>(
    modification: &'a Modification,
    analysis: &Analysis,
) -> impl Iterator<Item = &'a [String]> + use<'a> {
    let needs_key = analysis.detection(Detection::SecureBoot) == Answer::Yes
        && !is_signed_by_former_key(modification, analysis);
    let nvidia = may_have_nvidia_card(analysis);
    let alternatives = [
        Some(modification.requires_any.as_slice()),
        needs_key.then_some(modification.signed_by.as_slice()),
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
