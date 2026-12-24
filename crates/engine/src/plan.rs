use crate::resolution::{Resolution, is_applied, is_preferred};
use crate::suitability::unsuited_reason;
use crate::{Analysis, Answer, Catalogue, Desktop, Detection, Mode, Modification, State};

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
        .in_order(&selection)
        .map(|modification| Retained {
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
