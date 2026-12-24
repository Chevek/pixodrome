//! Whether a modification suits the machine: its desktop and its detections.

use crate::{Analysis, Answer, Detection, ExcludedReason, Modification};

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
