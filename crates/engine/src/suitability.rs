//! Whether a modification suits the machine: its desktop and its detections.

use crate::{Analysis, Answer, Catalogue, Detection, ExcludedReason, Modification, Role};

pub(crate) fn suits(modification: &Modification, analysis: &Analysis) -> bool {
    unsuited_reasons(modification, analysis).is_empty()
}

/// The removal of the local key, for a driver "Protected Games" that only this key rules out on this
/// machine: the user can then add this driver, and the removal comes after it. Nothing ends an
/// unknown MOK key that is not the one of this computer.
pub(crate) fn lift_of<'a>(
    modification: &Modification,
    catalogue: &'a Catalogue,
    analysis: &Analysis,
) -> Option<&'a Modification> {
    let lift = (modification.is_driver_for_secure_boot())
        .then(|| catalogue.with_role(Role::RemoveLocalKey))??;
    let reasons = unsuited_reasons(modification, analysis);
    let [ExcludedReason::RuledOut { detections, .. }] = &reasons[..] else {
        return None;
    };
    let stays = |found: &Detection| {
        *found == Detection::UnknownMok && analysis.other_unknown_key() == Answer::Yes
    };
    let ended = (detections.iter()).all(|found| lift.when.contains(found) && !stays(found));
    (ended && suits(lift, analysis)).then_some(lift)
}

/// Whether the state of the modification matters: it suits the machine, at least
/// on request, or it excludes one that does. In that case, what an older plan or
/// another tool has applied must be seen even if it no longer suits the machine. So
/// does a kernel that Secure Boot would refuse, and software, that the user can uninstall.
pub(crate) fn is_relevant(
    modification: &Modification,
    catalogue: &Catalogue,
    analysis: &Analysis,
) -> bool {
    let can_come = |m| suits(m, analysis) || lift_of(m, catalogue, analysis).is_some();
    // What software cannot be with only matters where it can come itself.
    let mut others = catalogue.modifications.iter().filter(|m| !m.is_software());
    can_come(modification)
        || modification.is_cachyos_kernel()
        || modification.is_software()
        || others.any(|other| exclude_each_other(modification, other) && can_come(other))
}

/// Whether they cannot be retained together. A loaded catalogue declares each
/// conflict on both sides.
pub(crate) fn exclude_each_other(one: &Modification, other: &Modification) -> bool {
    one.conflicts.contains(&other.id) || same_group(one, other)
}

/// Whether they are two exclusive choices.
pub(crate) fn same_group(one: &Modification, other: &Modification) -> bool {
    one.choice.is_some() && one.choice == other.choice && one.id != other.id
}

/// Whether nothing says that its desktop or its hardware is absent. It may
/// still be ruled out, or depend on a detection without answer.
pub(crate) fn may_have_its_hardware(modification: &Modification, analysis: &Analysis) -> bool {
    unsuited_reasons(modification, analysis)
        .iter()
        .all(|reason| {
            matches!(
                reason,
                ExcludedReason::RuledOut { .. } | ExcludedReason::Undetermined { .. }
            )
        })
}

/// All that makes the modification unsuited to this machine. What is certain
/// comes first.
pub(crate) fn unsuited_reasons(
    modification: &Modification,
    analysis: &Analysis,
) -> Vec<ExcludedReason> {
    let having = |detections: &[Detection], answer| -> Vec<Detection> {
        let detections = detections.iter().copied();
        detections
            .filter(|detection| analysis.detection(*detection) == answer)
            .collect()
    };
    let mut reasons = Vec::new();
    let desktops = &modification.desktops;
    if !desktops.is_empty() && !desktops.iter().any(|d| analysis.desktops.contains(d)) {
        reasons.push(ExcludedReason::OtherDesktop {
            desktops: desktops.clone(),
        });
    }
    let detections = having(&modification.when, Answer::No);
    if !detections.is_empty() {
        reasons.push(ExcludedReason::NotDetected { detections });
    }
    let detections = having(&modification.when_none, Answer::Yes);
    if !detections.is_empty() {
        reasons.push(ExcludedReason::RuledOut {
            detections,
            lifted_by: None,
        });
    }
    let when_any = &modification.when_any;
    if !when_any.is_empty() && having(when_any, Answer::No).len() == when_any.len() {
        reasons.push(ExcludedReason::NoneDetected {
            detections: when_any.clone(),
        });
    }

    let mut open = having(&modification.when, Answer::Undetermined);
    if having(when_any, Answer::Yes).is_empty() {
        open.extend(having(when_any, Answer::Undetermined));
    }
    open.extend(having(&modification.when_none, Answer::Undetermined));
    if modification.signed_by.is_some() {
        open.extend(having(&[Detection::SecureBoot], Answer::Undetermined));
    }
    // The card decides which CachyOS kernel comes, with which driver: no variant on a guess.
    if modification.is_cachyos_kernel() {
        let cards = [Detection::GpuNvidiaCurrent, Detection::GpuNvidia580xx];
        open.extend(having(&cards, Answer::Undetermined));
    }
    let mut detections = Vec::new();
    for detection in open {
        if !detections.contains(&detection) {
            detections.push(detection);
        }
    }
    if !detections.is_empty() {
        reasons.push(ExcludedReason::Undetermined { detections });
    }
    reasons
}
