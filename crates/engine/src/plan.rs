use crate::{
    Analysis, Answer, Catalogue, Desktop, Detection, Mode, Modification, State, UndeterminedReason,
};

/// The group of the drivers for NVIDIA cards in the catalogue.
const NVIDIA_DRIVERS: &str = "nvidia";

/// What the user decided, by identifier.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Choices {
    /// Modifications to add; their prerequisites follow.
    pub added: Vec<String>,
    pub refused: Vec<String>,
}

/// The choices cannot be followed: no plan can be computed for them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ChoiceError {
    /// The catalogue has no such modification.
    Unknown {
        id: String,
    },
    EssentialRefused {
        id: String,
    },
    AddedAndRefused {
        id: String,
    },
    /// The user added one and refused the other, which the first needs.
    PrerequisiteRefused {
        choice: String,
        prerequisite: String,
    },
    /// Two added modifications cannot be together.
    Incompatible {
        choices: [String; 2],
        /// The modifications in conflict, in the same order: the choices
        /// themselves, or what they need.
        conflict: [String; 2],
    },
}

/// What would be done, in the order of application.
#[derive(Debug)]
pub struct Plan<'a> {
    pub warnings: Vec<Warning>,
    pub retained: Vec<Retained<'a>>,
    pub excluded: Vec<Excluded<'a>>,
}

/// What the user must know before reading the plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Warning {
    /// No driver of the catalogue suits an NVIDIA card of this machine.
    NvidiaTooOld,
    /// The plan retains none of the drivers that suit an NVIDIA card, and none
    /// is known to be applied: unless another source brought one, the card uses
    /// nouveau, the free driver of Fedora.
    NvidiaFreeDriver,
    /// It is applied and cannot be with these retained modifications. It stays
    /// on the system: nothing can be undone yet.
    AppliedIncompatible { applied: String, with: Vec<String> },
    /// The user refused it, but it is applied. It stays on the system too.
    AppliedRefused { id: String },
}

#[derive(Debug)]
pub struct Retained<'a> {
    pub modification: &'a Modification,
    pub reason: RetainedReason,
    pub state: State,
}

impl Retained<'_> {
    /// Whether its commands are to run.
    pub fn to_run(&self) -> bool {
        self.state != State::Done
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetainedReason {
    Essential,
    UsefulToEveryone,
    SelectedByDefault,
    /// Already applied, it stays the first of its group of exclusive choices.
    AlreadyApplied,
    /// These detections make it the first of its group.
    PreferredWith {
        detections: Vec<Detection>,
    },
    /// Nothing else decides: it is the first of its group that is possible.
    FirstOfGroup,
    /// The user added it.
    Chosen,
    /// The user added a modification that needs it.
    RequiredBy {
        choice: String,
    },
    /// Applied on demand, for these retained modifications.
    NeededBy {
        modifications: Vec<String>,
    },
    MadeForDesktop(Desktop),
    /// These detections make it useful.
    Detected {
        detections: Vec<Detection>,
    },
}

#[derive(Debug)]
pub struct Excluded<'a> {
    pub modification: &'a Modification,
    pub reason: ExcludedReason,
    /// Absent if the modification does not suit the machine: it is not checked.
    pub state: Option<State>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ExcludedReason {
    OtherDesktop {
        desktops: Vec<Desktop>,
    },
    /// These necessary detections are absent.
    NotDetected {
        detections: Vec<Detection>,
    },
    /// One of these detections is needed, and all are absent.
    NoneDetected {
        detections: Vec<Detection>,
    },
    /// These detections are present and rule it out.
    RuledOut {
        detections: Vec<Detection>,
    },
    /// These detections gave no answer.
    Undetermined {
        detections: Vec<Detection>,
    },
    /// Optional, and not selected at first.
    NotSelected,
    /// Applied on demand, and nothing retained needs it.
    NotRequired,
    /// The user refused it.
    Refused,
    /// Only one modification of its group can be retained: this one.
    OtherChoice {
        retained: String,
    },
    /// The first of its group is left out because of a refusal: it, or what it
    /// needs. Refusing one never brings another, which the user can add.
    NoSubstitute {
        preselected: String,
    },
    /// These retained modifications cannot be with it.
    Incompatible {
        with: Vec<String>,
    },
    /// These prerequisites are not retained.
    MissingPrerequisites {
        missing: Vec<String>,
    },
    /// None of these prerequisites is retained, and one is needed.
    NoAlternativePrerequisite {
        candidates: Vec<String>,
    },
}

/// Pure: the same inputs always give the same plan, without any access to the
/// system. The plan can thus follow each choice without a new analysis.
pub fn compute_plan<'a>(
    catalogue: &'a Catalogue,
    analysis: &Analysis,
    choices: &Choices,
) -> Result<Plan<'a>, ChoiceError> {
    check_choices(catalogue, choices)?;
    let resolution = Resolution::new(catalogue, analysis, choices);
    let (without_additions, _) = resolution.preselect(resolution.essentials.clone());
    let (selection, given_up) = resolution.preselect(resolution.follow_choices()?);

    let is_retained = |m: &Modification| selection.contains(&m.id);
    let retained = resolution
        .grow(Selection::default(), |m, _| is_retained(m))
        .0
        .into_iter()
        .map(|Selected { modification, .. }| Retained {
            modification,
            reason: match selection.choice_behind(&modification.id) {
                Some(choice) if choice == modification.id => RetainedReason::Chosen,
                Some(choice) if !without_additions.contains(&modification.id) => {
                    RetainedReason::RequiredBy {
                        choice: choice.into(),
                    }
                }
                _ if modification.on_demand => RetainedReason::NeededBy {
                    modifications: resolution.dependents(modification, &selection),
                },
                _ => preselection_reason(modification, analysis),
            },
            state: analysis.state(modification),
        })
        .collect();
    let excluded = catalogue
        .modifications
        .iter()
        .filter(|modification| !is_retained(modification))
        .filter_map(|modification| {
            Some(Excluded {
                modification,
                reason: resolution.excluded_reason(modification, &selection, &given_up)?,
                state: unsuited_reason(modification, analysis)
                    .is_none()
                    .then(|| analysis.state(modification)),
            })
        })
        .collect();
    Ok(Plan {
        warnings: resolution.warnings(&selection),
        retained,
        excluded,
    })
}

/// What is wrong with the choices on every machine.
fn check_choices(catalogue: &Catalogue, choices: &Choices) -> Result<(), ChoiceError> {
    for id in choices.added.iter().chain(&choices.refused) {
        let mut modifications = catalogue.modifications.iter();
        let Some(modification) = modifications.find(|m| m.id == *id) else {
            return Err(ChoiceError::Unknown { id: id.clone() });
        };
        if !choices.refused.contains(id) {
            continue;
        }
        if modification.mode == Mode::Essential {
            return Err(ChoiceError::EssentialRefused { id: id.clone() });
        }
        if choices.added.contains(id) {
            return Err(ChoiceError::AddedAndRefused { id: id.clone() });
        }
    }
    Ok(())
}

/// The modifications retained so far, in the order of their arrival.
#[derive(Debug, Clone, Default)]
struct Selection<'a>(Vec<Selected<'a>>);

#[derive(Debug, Clone, Copy)]
struct Selected<'a> {
    modification: &'a Modification,
    /// The explicit choice that brought it: itself, or one that requires it.
    choice: Option<&'a str>,
}

impl<'a> Selection<'a> {
    fn contains(&self, id: &str) -> bool {
        self.0.iter().any(|selected| selected.modification.id == id)
    }

    fn choice_behind(&self, id: &str) -> Option<&'a str> {
        let mut selected = self.0.iter();
        selected.find(|s| s.modification.id == id)?.choice
    }

    fn has_rival_of(&self, modification: &Modification) -> bool {
        self.rivals(modification).next().is_some()
    }

    fn rival_ids(&self, modification: &Modification) -> Vec<String> {
        let rivals = self.rivals(modification);
        rivals.map(|rival| rival.modification.id.clone()).collect()
    }

    /// Those that cannot be with this modification.
    fn rivals<'s>(
        &'s self,
        modification: &'s Modification,
    ) -> impl Iterator<Item = &'s Selected<'a>> {
        // A loaded catalogue declares each conflict on both sides.
        let selected = self.0.iter();
        selected.filter(|s| {
            modification.conflicts.contains(&s.modification.id)
                || same_group(modification, s.modification)
        })
    }
}

/// The inputs of the plan, and what they settle before any preference.
struct Resolution<'a, 'i> {
    catalogue: &'a Catalogue,
    analysis: &'i Analysis,
    choices: &'i Choices,
    essentials: Selection<'a>,
    /// All that this machine could receive, one way or another.
    possible: Selection<'a>,
}

impl<'a, 'i> Resolution<'a, 'i> {
    fn new(catalogue: &'a Catalogue, analysis: &'i Analysis, choices: &'i Choices) -> Self {
        let mut resolution = Self {
            catalogue,
            analysis,
            choices,
            essentials: Selection::default(),
            possible: Selection::default(),
        };
        let suits = |m: &Modification| unsuited_reason(m, analysis).is_none();
        resolution.essentials = resolution.grow(Selection::default(), |m, selection| {
            m.mode == Mode::Essential && suits(m) && !selection.has_rival_of(m)
        });
        let essentials = &resolution.essentials;
        resolution.possible = resolution.grow(essentials.clone(), |m, _| {
            suits(m) && !essentials.has_rival_of(m)
        });
        resolution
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
                && unmet_prerequisite(m, self.analysis, &selection).is_none()
        }) {
            selection.0.push(Selected {
                modification,
                choice: None,
            });
        }
        selection
    }

    /// The essentials, the possible additions of the user and all they need.
    /// What is applied on demand only comes with what needs it.
    fn follow_choices(&self) -> Result<Selection<'a>, ChoiceError> {
        let mut selection = self.essentials.clone();
        for id in &self.choices.added {
            if let Some(modification) = self.possible(id).filter(|m| !m.on_demand) {
                self.pull(&mut selection, modification, &modification.id)?;
            }
        }
        self.complete(selection)
    }

    /// Adds the prerequisites that the selection lacks: first those that leave
    /// no choice, then one of each group of alternatives.
    fn complete(&self, mut selection: Selection<'a>) -> Result<Selection<'a>, ChoiceError> {
        while let Some((modification, choice)) = self.lacking(&selection) {
            self.pull(&mut selection, modification, choice)?;
        }
        let Some((candidates, choice)) = self.lacking_alternative(&selection) else {
            return Ok(selection);
        };
        let mut first_error = None;
        for candidate in candidates {
            let mut attempt = selection.clone();
            let completed = self
                .pull(&mut attempt, candidate, choice)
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
        let (candidates, choice) = selection.0.iter().find_map(|selected| {
            let unmet = unmet_alternatives(selected.modification, self.analysis, selection)?;
            Some((unmet, selected.choice?))
        })?;
        let mut candidates: Vec<_> = candidates
            .iter()
            .filter_map(|id| self.possible(id))
            .collect();
        // One that would be retained anyway spares the user an addition.
        let (anyway, _) = self.preselect(selection.clone());
        candidates.sort_by_key(|candidate| !anyway.contains(&candidate.id));
        Some((candidates, choice))
    }

    /// A prerequisite still to add, and the choice that needs it.
    fn lacking(&self, selection: &Selection<'a>) -> Option<(&'a Modification, &'a str)> {
        selection.0.iter().find_map(|selected| {
            let mut requires = selected.modification.requires.iter();
            let lacking = requires.find(|id| !selection.contains(id))?;
            Some((self.possible(lacking)?, selected.choice?))
        })
    }

    /// Adds a modification on behalf of a choice.
    fn pull(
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

    fn possible(&self, id: &str) -> Option<&'a Modification> {
        let mut possible = self.possible.0.iter().map(|selected| selected.modification);
        possible.find(|modification| modification.id == id)
    }

    /// Adds what is retained without being asked for: first one modification of
    /// each group of exclusive choices, then the others in the order of the
    /// file. Those that conflict with what is already there are left out.
    ///
    /// Also returns the first of each group that a refusal leaves empty.
    fn preselect(&self, mut selection: Selection<'a>) -> (Selection<'a>, Vec<&'a Modification>) {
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
                let applied = is_applied(&self.analysis.state(m));
                let preferred = is_preferred(m, self.analysis);
                (!applied, !preferred, !m.default)
            });
            // The refusals come second: they never bring another member.
            let first = members
                .into_iter()
                .find(|m| self.bring(&selection, m, &[]).is_some());
            if let Some(first) = first {
                match self.bring(&selection, first, &self.choices.refused) {
                    Some(settlement) => selection = settlement,
                    None => given_up.push(first),
                }
            }
        }
        for modification in on_their_own() {
            if modification.choice.is_none()
                && is_preselected(modification)
                && let Some(extended) = self.bring(&selection, modification, &self.choices.refused)
            {
                selection = extended;
            }
        }
        (selection, given_up)
    }

    /// The selection with this modification and what it needs, unless that
    /// takes something refused, incompatible, or that only the user can add.
    fn bring(
        &self,
        selection: &Selection<'a>,
        modification: &'a Modification,
        refused: &[String],
    ) -> Option<Selection<'a>> {
        if unsuited_reason(modification, self.analysis).is_some()
            || refused.contains(&modification.id)
        {
            return None;
        }
        let bring_prerequisite = |selection: &Selection<'a>, id: &String| {
            if selection.contains(id) {
                return Some(selection.clone());
            }
            let mut modifications = self.catalogue.modifications.iter();
            let prerequisite = modifications.find(|m| m.id == *id)?;
            let automatic = is_preselected(prerequisite) && prerequisite.choice.is_none();
            automatic
                .then(|| self.bring(selection, prerequisite, refused))
                .flatten()
        };
        let mut extended = selection.clone();
        for id in &modification.requires {
            extended = bring_prerequisite(&extended, id)?;
        }
        while let Some(candidates) = unmet_alternatives(modification, self.analysis, &extended) {
            extended = candidates.iter().find_map(|id| {
                bring_prerequisite(&extended, id).filter(|s| !s.has_rival_of(modification))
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

    fn warnings(&self, selection: &Selection<'a>) -> Vec<Warning> {
        let too_old = self.analysis.detection(Detection::GpuNvidiaTooOld) == Answer::Yes;
        let mut warnings = Vec::from_iter(too_old.then_some(Warning::NvidiaTooOld));
        if self.leaves_nvidia_free(selection) {
            warnings.push(Warning::NvidiaFreeDriver);
        }
        let modifications = self.catalogue.modifications.iter();
        for left_out in modifications
            .filter(|m| !selection.contains(&m.id) && is_applied(&self.analysis.state(m)))
        {
            let id = &left_out.id;
            let with = selection.rival_ids(left_out);
            if !with.is_empty() {
                let applied = id.clone();
                warnings.push(Warning::AppliedIncompatible { applied, with });
            }
            if self.choices.refused.contains(id) {
                warnings.push(Warning::AppliedRefused { id: id.clone() });
            }
        }
        warnings
    }

    fn leaves_nvidia_free(&self, selection: &Selection<'a>) -> bool {
        let modifications = self.catalogue.modifications.iter();
        let mut drivers = modifications
            .filter(|m| m.choice.as_deref() == Some(NVIDIA_DRIVERS))
            .filter(|m| unsuited_reason(m, self.analysis).is_none())
            .peekable();
        drivers.peek().is_some()
            && drivers.all(|m| !selection.contains(&m.id) && !is_applied(&self.analysis.state(m)))
    }

    /// The selected modifications that need this one.
    fn dependents(&self, modification: &Modification, selection: &Selection<'a>) -> Vec<String> {
        let selected = selection.0.iter().map(|selected| selected.modification);
        selected
            .filter(|dependent| {
                let alternatives = alternatives(dependent, self.analysis);
                let mut needed = alternatives.chain([dependent.requires.as_slice()]);
                needed.any(|ids| ids.contains(&modification.id))
            })
            .map(|dependent| dependent.id.clone())
            .collect()
    }

    /// Why a modification is not in the final selection. Nothing for one that
    /// is applied on demand, unless the user spoke of it.
    fn excluded_reason(
        &self,
        modification: &Modification,
        selection: &Selection<'a>,
        given_up: &[&Modification],
    ) -> Option<ExcludedReason> {
        let id = &modification.id;
        let mentioned = self.choices.added.contains(id) || self.choices.refused.contains(id);
        if modification.on_demand && !mentioned {
            return None;
        }
        if let Some(reason) = unsuited_reason(modification, self.analysis) {
            return Some(reason);
        }
        if self.choices.refused.contains(&modification.id) {
            return Some(ExcludedReason::Refused);
        }
        let mut rivals = selection.rivals(modification).map(|s| s.modification);
        if let Some(retained) = rivals.find(|rival| same_group(modification, rival)) {
            return Some(ExcludedReason::OtherChoice {
                retained: retained.id.clone(),
            });
        }
        // What the user added comes first: it would also keep this one out.
        let blocked = |rival: &Selected| rival.choice.is_some();
        if let Some(first) = given_up.iter().find(|m| same_group(m, modification))
            && !selection.rivals(modification).any(blocked)
        {
            return Some(ExcludedReason::NoSubstitute {
                preselected: first.id.clone(),
            });
        }
        if !is_preselected(modification)
            && modification.choice.is_none()
            && !self.choices.added.contains(&modification.id)
        {
            return Some(ExcludedReason::NotSelected);
        }
        let with = selection.rival_ids(modification);
        if !with.is_empty() {
            return Some(ExcludedReason::Incompatible { with });
        }
        unmet_prerequisite(modification, self.analysis, selection).or(modification
            .on_demand
            .then_some(ExcludedReason::NotRequired))
    }
}

fn is_preselected(modification: &Modification) -> bool {
    modification.mode != Mode::Optional || modification.default
}

/// Whether the machine has it, even in an older version. A check only needs the
/// network to compare versions, once it has found the modification: offline,
/// the driver that is installed must stay the one retained.
fn is_applied(state: &State) -> bool {
    matches!(
        state,
        State::Done
            | State::UpdateAvailable
            | State::Undetermined {
                reason: UndeterminedReason::NetworkUnavailable
            }
    )
}

/// Whether the detections make it the first choice of its group.
fn is_preferred(modification: &Modification, analysis: &Analysis) -> bool {
    let mut detections = modification.default_when.iter();
    !modification.default_when.is_empty()
        && detections.all(|detection| analysis.detection(*detection) == Answer::Yes)
}

/// Whether they are two exclusive choices.
fn same_group(one: &Modification, other: &Modification) -> bool {
    one.choice.is_some() && one.choice == other.choice && one.id != other.id
}

/// What prevents the modification from coming after those already retained.
fn unmet_prerequisite(
    modification: &Modification,
    analysis: &Analysis,
    selection: &Selection<'_>,
) -> Option<ExcludedReason> {
    let is_retained = |id: &String| selection.contains(id);
    let missing: Vec<_> = modification
        .requires
        .iter()
        .filter(|id| !is_retained(id))
        .cloned()
        .collect();
    if !missing.is_empty() {
        return Some(ExcludedReason::MissingPrerequisites { missing });
    }
    let candidates = unmet_alternatives(modification, analysis, selection)?;
    Some(ExcludedReason::NoAlternativePrerequisite {
        candidates: candidates.to_vec(),
    })
}

/// The groups of prerequisites of which one is enough on this machine.
fn alternatives<'a>(
    modification: &'a Modification,
    analysis: &Analysis,
) -> impl Iterator<Item = &'a [String]> + use<'a> {
    let secure_boot = analysis.detection(Detection::SecureBoot) == Answer::Yes;
    let alternatives = [
        Some(&modification.requires_any),
        secure_boot.then_some(&modification.requires_if_secure_boot),
    ];
    alternatives.into_iter().flatten().map(Vec::as_slice)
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

/// Why the modification does not suit this machine, if it does not.
pub(crate) fn unsuited_reason(
    modification: &Modification,
    analysis: &Analysis,
) -> Option<ExcludedReason> {
    let desktops = &modification.desktops;
    if !desktops.is_empty() && !desktops.contains(&analysis.desktop) {
        return Some(ExcludedReason::OtherDesktop {
            desktops: desktops.clone(),
        });
    }
    unmet_detections(modification, analysis)
}

/// What is certain comes first: an undetermined detection only matters when
/// the others leave the question open.
fn unmet_detections(modification: &Modification, analysis: &Analysis) -> Option<ExcludedReason> {
    let having = |detections: &[Detection], answer| -> Vec<Detection> {
        let detections = detections.iter().copied();
        detections
            .filter(|detection| analysis.detection(*detection) == answer)
            .collect()
    };
    let detections = having(&modification.when, Answer::No);
    if !detections.is_empty() {
        return Some(ExcludedReason::NotDetected { detections });
    }
    let detections = having(&modification.when_none, Answer::Yes);
    if !detections.is_empty() {
        return Some(ExcludedReason::RuledOut { detections });
    }
    let when_any = &modification.when_any;
    if !when_any.is_empty() && having(when_any, Answer::No).len() == when_any.len() {
        return Some(ExcludedReason::NoneDetected {
            detections: when_any.clone(),
        });
    }

    let mut open = having(&modification.when, Answer::Undetermined);
    if having(when_any, Answer::Yes).is_empty() {
        open.extend(having(when_any, Answer::Undetermined));
    }
    open.extend(having(&modification.when_none, Answer::Undetermined));
    if !modification.requires_if_secure_boot.is_empty() {
        open.extend(having(&[Detection::SecureBoot], Answer::Undetermined));
    }
    let mut detections = Vec::new();
    for detection in open {
        if !detections.contains(&detection) {
            detections.push(detection);
        }
    }
    (!detections.is_empty()).then_some(ExcludedReason::Undetermined { detections })
}

/// Why it is retained without being asked for.
fn preselection_reason(modification: &Modification, analysis: &Analysis) -> RetainedReason {
    if modification.choice.is_some() {
        if is_applied(&analysis.state(modification)) {
            return RetainedReason::AlreadyApplied;
        }
        if is_preferred(modification, analysis) {
            return RetainedReason::PreferredWith {
                detections: modification.default_when.clone(),
            };
        }
        if modification.mode == Mode::Optional && !modification.default {
            return RetainedReason::FirstOfGroup;
        }
    }
    let detections: Vec<_> = [&modification.when, &modification.when_any]
        .into_iter()
        .flatten()
        .copied()
        .filter(|detection| analysis.detection(*detection) == Answer::Yes)
        .collect();
    match modification.mode {
        Mode::Essential => RetainedReason::Essential,
        Mode::Optional => RetainedReason::SelectedByDefault,
        Mode::Auto if !detections.is_empty() => RetainedReason::Detected { detections },
        Mode::Auto if modification.desktops.is_empty() => RetainedReason::UsefulToEveryone,
        Mode::Auto => RetainedReason::MadeForDesktop(analysis.desktop),
    }
}
