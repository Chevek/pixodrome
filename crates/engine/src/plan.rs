use crate::{Analysis, Answer, Catalogue, Desktop, Detection, Mode, Modification};

/// What would be done, in the order of application.
#[derive(Debug)]
pub struct Plan<'a> {
    pub warnings: Vec<Warning>,
    pub retained: Vec<Retained<'a>>,
    pub excluded: Vec<Excluded<'a>>,
}

/// What the user must know about the machine before reading the plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warning {
    /// No driver of the catalogue suits an NVIDIA card of this machine.
    NvidiaTooOld,
}

#[derive(Debug)]
pub struct Retained<'a> {
    pub modification: &'a Modification,
    pub reason: RetainedReason,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RetainedReason {
    Essential,
    UsefulToEveryone,
    SelectedByDefault,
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
/// system.
pub fn compute_plan<'a>(catalogue: &'a Catalogue, analysis: &Analysis) -> Plan<'a> {
    let modifications = &catalogue.modifications;
    let mut waiting: Vec<_> = modifications
        .iter()
        .filter(|modification| excluded_reason(modification, analysis).is_none())
        .collect();
    let mut retained = Vec::new();
    // Always the first of the file whose prerequisites are already placed.
    while let Some(next) = waiting
        .iter()
        .position(|modification| unmet_prerequisite(modification, analysis, &retained).is_none())
    {
        let modification = waiting.remove(next);
        retained.push(Retained {
            modification,
            reason: retained_reason(modification, analysis),
        });
    }
    let excluded = modifications
        .iter()
        .filter_map(|modification| {
            let reason = excluded_reason(modification, analysis)
                .or_else(|| unmet_prerequisite(modification, analysis, &retained))?;
            Some(Excluded {
                modification,
                reason,
            })
        })
        .collect();
    Plan {
        warnings: warnings(analysis),
        retained,
        excluded,
    }
}

fn warnings(analysis: &Analysis) -> Vec<Warning> {
    let too_old = analysis.detection(Detection::GpuNvidiaTooOld) == Answer::Yes;
    too_old
        .then_some(Warning::NvidiaTooOld)
        .into_iter()
        .collect()
}

/// What prevents the modification from coming after those already retained.
fn unmet_prerequisite(
    modification: &Modification,
    analysis: &Analysis,
    retained: &[Retained<'_>],
) -> Option<ExcludedReason> {
    let is_retained = |id: &String| retained.iter().any(|r| r.modification.id == *id);
    let missing: Vec<_> = modification
        .requires
        .iter()
        .filter(|id| !is_retained(id))
        .cloned()
        .collect();
    if !missing.is_empty() {
        return Some(ExcludedReason::MissingPrerequisites { missing });
    }
    let secure_boot = analysis.detection(Detection::SecureBoot) == Answer::Yes;
    let alternatives = [
        Some(&modification.requires_any),
        secure_boot.then_some(&modification.requires_if_secure_boot),
    ];
    let candidates = alternatives
        .into_iter()
        .flatten()
        .find(|candidates| !candidates.is_empty() && !candidates.iter().any(is_retained))?;
    Some(ExcludedReason::NoAlternativePrerequisite {
        candidates: candidates.clone(),
    })
}

/// Why the modification is excluded whatever the others are, if it is.
fn excluded_reason(modification: &Modification, analysis: &Analysis) -> Option<ExcludedReason> {
    let desktops = &modification.desktops;
    if !desktops.is_empty() && !desktops.contains(&analysis.desktop) {
        return Some(ExcludedReason::OtherDesktop {
            desktops: desktops.clone(),
        });
    }
    if let Some(reason) = unmet_detections(modification, analysis) {
        return Some(reason);
    }
    if modification.mode == Mode::Optional && !modification.default {
        return Some(ExcludedReason::NotSelected);
    }
    None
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

fn retained_reason(modification: &Modification, analysis: &Analysis) -> RetainedReason {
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
