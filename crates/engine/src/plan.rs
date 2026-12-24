use crate::{Analysis, Answer, Catalogue, Desktop, Detection, Mode, Modification};

/// What would be done, in the order of application.
#[derive(Debug)]
pub struct Plan<'a> {
    pub retained: Vec<Retained<'a>>,
    pub excluded: Vec<Excluded<'a>>,
}

#[derive(Debug)]
pub struct Retained<'a> {
    pub modification: &'a Modification,
    pub reason: RetainedReason,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetainedReason {
    Essential,
    UsefulToEveryone,
    SelectedByDefault,
    MadeForDesktop(Desktop),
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
        .position(|modification| unmet_prerequisite(modification, &retained).is_none())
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
                .or_else(|| unmet_prerequisite(modification, &retained))?;
            Some(Excluded {
                modification,
                reason,
            })
        })
        .collect();
    Plan { retained, excluded }
}

/// What prevents the modification from coming after those already retained.
fn unmet_prerequisite(
    modification: &Modification,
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
    let candidates = &modification.requires_any;
    if !candidates.is_empty() && !candidates.iter().any(is_retained) {
        return Some(ExcludedReason::NoAlternativePrerequisite {
            candidates: candidates.clone(),
        });
    }
    None
}

/// Why the modification is excluded whatever the others are, if it is.
fn excluded_reason(modification: &Modification, analysis: &Analysis) -> Option<ExcludedReason> {
    let desktops = &modification.desktops;
    if !desktops.is_empty() && !desktops.contains(&analysis.desktop) {
        return Some(ExcludedReason::OtherDesktop {
            desktops: desktops.clone(),
        });
    }
    let detections = undetermined(modification, analysis);
    if !detections.is_empty() {
        return Some(ExcludedReason::Undetermined { detections });
    }
    if modification.mode == Mode::Optional && !modification.default {
        return Some(ExcludedReason::NotSelected);
    }
    None
}

fn undetermined(modification: &Modification, analysis: &Analysis) -> Vec<Detection> {
    let secure_boot = !modification.requires_if_secure_boot.is_empty();
    let needed = [
        &modification.when,
        &modification.when_any,
        &modification.when_none,
    ];
    let needed = needed.into_iter().flatten().copied();
    let mut found = Vec::new();
    for detection in needed.chain(secure_boot.then_some(Detection::SecureBoot)) {
        match analysis.detection(detection) {
            Answer::Undetermined if !found.contains(&detection) => found.push(detection),
            Answer::Undetermined => {}
        }
    }
    found
}

fn retained_reason(modification: &Modification, analysis: &Analysis) -> RetainedReason {
    match modification.mode {
        Mode::Essential => RetainedReason::Essential,
        Mode::Optional => RetainedReason::SelectedByDefault,
        Mode::Auto if modification.desktops.is_empty() => RetainedReason::UsefulToEveryone,
        Mode::Auto => RetainedReason::MadeForDesktop(analysis.desktop),
    }
}
