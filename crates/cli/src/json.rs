//! Puts the plan into JSON, for other programs and for bug reports. The format
//! is described in `docs/plan-json.md`. The EAC check has its own, in `docs/eac-json.md`, and
//! an uninstallation too, in `docs/evenements-json.md`.
//!
//! The matches and the patterns name everything on purpose: a new variant or
//! field of the engine does not compile until its place here is decided.

use std::io::{self, ErrorKind, Write};

use crate::Failure;

use pixodrome_application::RefusalReason;
use pixodrome_application::flow::{Kept, Leaving, Uninstallation};
use pixodrome_application::session::Ending;
use pixodrome_engine::{
    ActionKind, Analysis, Answer, CatalogueError, ChoiceError, ContraryOption, DataFound,
    Detection, DownloadedFile, EacCheck, EacCondition, EacState, EacSubject, EndOfLife, Excluded,
    ExcludedReason, ExpectedRestart, FOLLOW_DEFAULT_KERNEL, FaultyModule, FormerFedoraKernel,
    GuidedStep, KeptKernel, KernelReplacement, LIST_ENROLLED_KEYS, LeftInPlaceReason, Leftover,
    LeftoverOutcome, Modification, ModuleSignature, NotReadyReason, OLDER_KERNEL_ROOM,
    OlderKernelPossible, OutOfSpace, Place, Plan, PlannedLeftover, REBUILD_OTHER_MODULES,
    REMOVE_REFUSED_KERNELS, REMOVE_SUPERSEDED_KERNEL, Refusal, RefusedKernels, Retained,
    RetainedReason, Rule, SHOW_DEFAULT_ENTRY, SUPPORTED_FEDORA, SecureBoot, State,
    UndeterminedReason, UnfinishedDriver, Violation, Warning,
};
use serde_json::{Map, Value, json};

/// To increase when a program that reads the JSON would no longer understand it.
pub const PLAN_FORMAT: u32 = 1;
/// The same, for the EAC check.
pub const EAC_FORMAT: u32 = 1;
/// The same, for an uninstallation.
pub const UNINSTALL_FORMAT: u32 = 1;

/// The desktops that `XDG_CURRENT_DESKTOP` may name in the JSON. Anyone can
/// write anything in this variable: other names are left out, for privacy.
const KNOWN_DESKTOPS: [&str; 24] = [
    "Budgie",
    "COSMIC",
    "Cinnamon",
    "DDE",
    "Deepin",
    "Enlightenment",
    "GNOME",
    "GNOME-Classic",
    "GNOME-Flashback",
    "Hyprland",
    "KDE",
    "LXDE",
    "LXQt",
    "MATE",
    "Pantheon",
    "TDE",
    "Unity",
    "X-Cinnamon",
    "XFCE",
    "i3",
    "labwc",
    "niri",
    "river",
    "sway",
];

pub fn write_plan(output: &mut dyn Write, analysis: &Analysis, plan: &Plan) -> io::Result<()> {
    let Plan {
        secure_boot,
        warnings,
        retained,
        excluded,
        leftovers,
    } = plan;
    let detections: Map<_, _> = Detection::ALL
        .into_iter()
        .map(|found| (id(found), answer(analysis.detection(found)).into()))
        .collect();
    let document = json!({
        "format": PLAN_FORMAT,
        "result": "plan",
        "fedora": analysis.fedora,
        "desktop": analysis.desktop,
        "brand": analysis.brand(),
        "detections": detections,
        "secure_boot": secure_boot.as_ref().map(self::secure_boot),
        "warnings": Vec::from_iter(warnings.iter().map(warning)),
        "retained": Vec::from_iter(retained.iter().map(self::retained)),
        "excluded": Vec::from_iter(excluded.iter().map(self::excluded)),
        "leftovers": Vec::from_iter(leftovers.iter().map(leftover)),
    });
    write(output, &document)
}

fn secure_boot(part: &SecureBoot) -> Value {
    let SecureBoot {
        state,
        on,
        off,
        local_key,
    } = part;
    json!({ "state": state, "on": on, "off": off, "local_key": local_key })
}

/// Neither the whole startup line nor what it says of the machine: only the options in
/// question.
pub fn write_eac(output: &mut dyn Write, check: &EacCheck) -> io::Result<()> {
    let overall = match check.overall() {
        Answer::Yes => "met",
        Answer::No => "missing",
        Answer::Undetermined => "undetermined",
    };
    let EacCheck {
        startup,
        entry_installed,
        personal_key,
        conditions,
    } = check;
    let document = json!({
        "format": EAC_FORMAT,
        "result": "eac",
        "overall": overall,
        "startup": startup,
        "entry_installed": answer(*entry_installed),
        "personal_key": answer(*personal_key),
        "conditions": Vec::from_iter(conditions.iter().map(eac_condition)),
    });
    write(output, &document)
}

fn eac_condition(condition: &EacCondition) -> Value {
    let EacCondition { subject, state } = condition;
    let mut value = match subject {
        EacSubject::SecureBoot { state } => json!({ "code": "secure-boot", "secure_boot": state }),
        EacSubject::MokKeys => json!({ "code": "mok-keys" }),
        EacSubject::KernelSignature => json!({ "code": "kernel-signature" }),
        EacSubject::Tpm2 => json!({ "code": "tpm2" }),
        EacSubject::MeasuredBoot => json!({ "code": "measured-boot" }),
        EacSubject::Argument {
            argument,
            without_effect,
        } => json!({
            "code": "argument",
            "argument": argument,
            "without_effect": without_effect,
        }),
        EacSubject::ContraryOptions { found } => {
            let options = found.iter().map(|contrary| {
                let mut option = startup_option(contrary);
                option["blocks_entry"] = contrary.blocks_entry.into();
                option
            });
            json!({ "code": "contrary-options", "options": Vec::from_iter(options) })
        }
        EacSubject::Lockdown => json!({ "code": "lockdown" }),
        EacSubject::KexecDisabled => json!({ "code": "kexec-disabled" }),
        EacSubject::Iommu { announced } => {
            json!({ "code": "iommu", "announced": answer(*announced) })
        }
        EacSubject::BpfLsm => json!({ "code": "bpf-lsm" }),
        EacSubject::ModuleSignatures {
            faulty,
            modification,
        } => {
            let modules = faulty.iter().map(|module| {
                let FaultyModule { name, signature } = module;
                let signature = match signature {
                    ModuleSignature::None => "none",
                    ModuleSignature::UnknownKey => "unknown-key",
                    ModuleSignature::Unreadable => "unreadable",
                };
                json!({ "name": name, "signature": signature })
            });
            json!({
                "code": "module-signatures",
                "modules": Vec::from_iter(modules),
                "modification": modification,
            })
        }
    };
    value["state"] = match state {
        EacState::Met => "met",
        EacState::Missing => "missing",
        EacState::Undetermined => "undetermined",
    }
    .into();
    value
}

fn startup_option(contrary: &ContraryOption) -> Value {
    let ContraryOption {
        option,
        from_tuned,
        times,
        blocks_entry: _,
    } = contrary;
    json!({ "option": option, "from_tuned": from_tuned, "times": times })
}

/// What became of an uninstallation.
pub enum UninstallResult<'a> {
    /// Nothing was uninstalled: the user has to agree first.
    ToConfirm,
    /// Before the password.
    Refused(&'a [RefusalReason]),
    Ended(&'a Ending),
}

/// `uninstallation` is absent if there is none to propose.
pub fn write_uninstallation(
    output: &mut dyn Write,
    uninstallation: Option<&Uninstallation>,
    result: &UninstallResult,
) -> io::Result<()> {
    let leaving = |one: &Leaving| {
        let (software, uninstall) = (one.software, one.uninstall);
        json!({
            "id": software.id,
            "title": software.title,
            "summary": uninstall.summary,
            "commands": uninstall.commands,
            "removes": uninstall.removes,
            "user_commands": uninstall.user_commands,
        })
    };
    let software = uninstallation.map(|uninstallation| {
        let Uninstallation {
            software,
            kept,
            data,
            notices,
            ..
        } = uninstallation;
        let data = data.iter().map(|DataFound { holds, path, bytes }| {
            json!({ "holds": holds, "path": path, "bytes": bytes })
        });
        let kept: Vec<_> = kept
            .iter()
            .map(|kept| match kept {
                Kept::Data => "data",
                Kept::Libraries => "libraries",
            })
            .collect();
        let mut all = software.iter().map(leaving);
        let mut document = all.next().unwrap_or_default();
        document["with"] = all.collect();
        document["kept"] = json!(kept);
        document["data"] = data.collect();
        document["notices"] = json!(notices);
        document
    });
    let refused = |reasons| ("refused", Some(("reasons", json!(reasons))));
    let (result, detail) = match result {
        UninstallResult::ToConfirm => ("to-confirm", None),
        UninstallResult::Refused(reasons) => refused(*reasons),
        UninstallResult::Ended(ending) => match ending {
            Ending::Finished(report) => ("finished", Some(("report", json!(report)))),
            Ending::Refused(reasons) => refused(reasons.as_slice()),
            Ending::Dismissed => ("dismissed", None),
            Ending::NotAuthorised => ("not-authorised", None),
            Ending::NotLaunched(error) => {
                let detail = error.to_string();
                ("not-launched", Some(("detail", json!(detail))))
            }
            Ending::Interrupted => ("interrupted", None),
        },
    };
    let mut document = json!({
        "format": UNINSTALL_FORMAT,
        "result": result,
        "software": software,
    });
    if let Some((name, detail)) = detail {
        document[name] = detail;
    }
    write(output, &document)
}

/// `format` is the one of the document that could not be made.
pub fn write_failure(output: &mut dyn Write, format: u32, failure: &Failure) -> io::Result<()> {
    let (result, errors) = match failure {
        Failure::Machine(refusal) => ("unsupported-machine", vec![self::refusal(refusal)]),
        // Neither the path nor the message: the file may be in a home directory.
        Failure::UnreadableCatalogue { path: _, error } => {
            let cause = match error.kind() {
                ErrorKind::NotFound => "not-found",
                ErrorKind::PermissionDenied => "permission-denied",
                _ => "other",
            };
            let error = json!({ "code": "unreadable", "cause": cause });
            ("invalid-catalogue", vec![error])
        }
        Failure::Catalogue { path: _, error } => ("invalid-catalogue", catalogue_errors(error)),
        Failure::Choices(error) => ("impossible-choices", vec![choice_error(error)]),
    };
    write(
        output,
        &json!({ "format": format, "result": result, "errors": errors }),
    )
}

fn refusal(refusal: &Refusal) -> Value {
    match refusal {
        Refusal::NotFedora { found } => json!({
            "code": "not-fedora",
            "found": found.as_deref().and_then(plain),
            "supported": SUPPORTED_FEDORA,
        }),
        Refusal::FedoraAtomic => json!({ "code": "fedora-atomic" }),
        Refusal::VersionTooOld { found } => json!({
            "code": "unsupported-version",
            "found": found,
            "supported": SUPPORTED_FEDORA,
        }),
        Refusal::UnknownVersion { found } => json!({
            "code": "unsupported-version",
            "found": found.as_deref().and_then(plain),
            "supported": SUPPORTED_FEDORA,
        }),
        Refusal::VersionTooRecent { found } => json!({
            "code": "version-too-recent",
            "found": found,
            "supported": SUPPORTED_FEDORA,
        }),
        Refusal::PastEndOfLife { fedora, end, today } => json!({
            "code": "past-end-of-life",
            "fedora": fedora,
            "end": end,
            "today": today,
        }),
        Refusal::Unreadable { path } => json!({ "code": "unreadable", "path": path }),
    }
}

fn choice_error(error: &ChoiceError) -> Value {
    match error {
        // The only one that is not in the catalogue: the user typed it.
        ChoiceError::Unknown { id } => json!({ "code": "unknown", "id": plain(id) }),
        ChoiceError::EssentialRefused { id } => json!({ "code": "essential-refused", "id": id }),
        ChoiceError::AddedAndRefused { id } => json!({ "code": "added-and-refused", "id": id }),
        ChoiceError::PrerequisiteRefused {
            choice,
            prerequisite,
        } => json!({
            "code": "prerequisite-refused",
            "choice": choice,
            "prerequisite": prerequisite,
        }),
        ChoiceError::Incompatible { choices, conflict } => {
            json!({ "code": "incompatible", "choices": choices, "conflict": conflict })
        }
    }
}

fn catalogue_errors(error: &CatalogueError) -> Vec<Value> {
    match error {
        // The message is in English and quotes the file.
        CatalogueError::Syntax {
            error: _,
            line,
            column,
        } => vec![json!({ "code": "syntax", "line": line, "column": column })],
        CatalogueError::Invalid(violations) => violations.iter().map(violation).collect(),
    }
}

fn violation(violation: &Violation) -> Value {
    let Violation { place, rule } = violation;
    let mut error = match rule {
        Rule::UnknownFormat { found } => json!({ "code": "unknown-format", "found": found }),
        Rule::UnknownField { field } => json!({ "code": "unknown-field", "field": field }),
        Rule::MissingField { field } => json!({ "code": "missing-field", "field": field }),
        // The message is in English and quotes the value.
        Rule::InvalidValue { field, message: _ } => {
            json!({ "code": "invalid-value", "field": field })
        }
        Rule::DuplicateId => json!({ "code": "duplicate-id" }),
        Rule::UnknownReference { field, id } => {
            json!({ "code": "unknown-reference", "field": field, "id": id })
        }
        Rule::PrerequisiteBelow { field, id } => {
            json!({ "code": "prerequisite-below", "field": field, "id": id })
        }
        Rule::EssentialNeedsRefusable { field, id } => {
            json!({ "code": "essential-needs-refusable", "field": field, "id": id })
        }
        Rule::OneSidedConflict { id } => json!({ "code": "one-sided-conflict", "id": id }),
        Rule::MissingDefault => json!({ "code": "missing-default" }),
        Rule::MisplacedDefault => json!({ "code": "misplaced-default" }),
        Rule::SoftwareNotOptional => json!({ "code": "software-not-optional" }),
        Rule::SoftwareSelectedAtFirst { field } => {
            json!({ "code": "software-selected-at-first", "field": field })
        }
        Rule::SelectedWithoutNeed { id } => {
            json!({ "code": "selected-without-need", "id": id })
        }
        Rule::AccompaniesWrongly { id } => json!({ "code": "accompanies-wrongly", "id": id }),
        Rule::ModuleOutsideSoftware => json!({ "code": "module-outside-software" }),
        Rule::SoftwareWithoutUninstallation => {
            json!({ "code": "software-without-uninstallation" })
        }
        Rule::UninstallationOutsideSoftware { field } => {
            json!({ "code": "uninstallation-outside-software", "field": field })
        }
        Rule::RootFieldWithoutCommands { field } => {
            json!({ "code": "root-field-without-commands", "field": field })
        }
        Rule::RootNeedsSession { field, id } => {
            json!({ "code": "root-needs-session", "field": field, "id": id })
        }
        Rule::DownloadedFileForRoot => json!({ "code": "downloaded-file-for-root" }),
        Rule::FileFieldOutsideGuidedStep { field } => {
            json!({ "code": "file-field-outside-guided-step", "field": field })
        }
        Rule::CheckPendingWithoutRestart => {
            json!({ "code": "check-pending-without-restart" })
        }
        Rule::NeededToStartWithoutRestart => {
            json!({ "code": "needed-to-start-without-restart" })
        }
        Rule::CheckExtensionsOffWithoutUserCommands => {
            json!({ "code": "check-extensions-off-without-user-commands" })
        }
        Rule::SeveralOutcomes { fields } => {
            json!({ "code": "several-outcomes", "fields": fields })
        }
        Rule::InvalidPackageName { name } => {
            json!({ "code": "invalid-package-name", "name": name })
        }
        Rule::OtherFormOutsideSoftware { field } => {
            json!({ "code": "other-form-outside-software", "field": field })
        }
        Rule::OutsideGroup { field, id } => {
            json!({ "code": "outside-group", "field": field, "id": id })
        }
        Rule::MissingRole { role } => json!({ "code": "missing-role", "role": role }),
        Rule::DuplicateRole { role } => json!({ "code": "duplicate-role", "role": role }),
    };
    error["modification"] = match place {
        Place::Modification(id) => json!(id),
        Place::WholeFile | Place::Leftover(_) => Value::Null,
    };
    if let Place::Leftover(id) = place {
        error["leftover"] = json!(id);
    }
    error
}

/// The text if it is written like an identifier, so never a path.
fn plain(text: &str) -> Option<&str> {
    let allowed = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || "-._".contains(c);
    text.chars().all(allowed).then_some(text)
}

fn write(output: &mut dyn Write, document: &Value) -> io::Result<()> {
    serde_json::to_writer_pretty(&mut *output, document)?;
    writeln!(output)
}

/// The name that the catalogue gives to a detection.
fn id(detection: Detection) -> String {
    match json!(detection) {
        Value::String(id) => id,
        other => unreachable!("a detection is a name, not {other}"),
    }
}

fn answer(answer: Answer) -> &'static str {
    match answer {
        Answer::Yes => "yes",
        Answer::No => "no",
        Answer::Undetermined => "undetermined",
    }
}

fn retained(retained: &Retained) -> Value {
    let Retained {
        modification,
        reason,
        state,
        is_incomplete,
        notice_here,
        notice_once_there,
    } = retained;
    let state = self::state(state, modification.check.as_deref());
    let reason = retained_reason(reason);
    let mut document = self::modification(modification, reason, state, retained.to_run());
    document["incomplete"] = json!(is_incomplete);
    document["notice_here"] = json!(notice_here);
    document["notice_once_there"] = json!(notice_once_there);
    document
}

fn excluded(excluded: &Excluded) -> Value {
    let Excluded {
        modification,
        reason,
        other_reasons,
        state,
        is_incomplete,
        notice_here,
        notice_once_there,
    } = excluded;
    let state = state
        .as_ref()
        .map(|s| self::state(s, modification.check.as_deref()));
    let reason = excluded_reason(reason);
    let mut document = self::modification(modification, reason, state.into(), false);
    document["incomplete"] = json!(is_incomplete);
    document["notice_here"] = json!(notice_here);
    document["notice_once_there"] = json!(notice_once_there);
    document["other_reasons"] = other_reasons.iter().map(excluded_reason).collect();
    document
}

fn modification(modification: &Modification, reason: Value, state: Value, to_run: bool) -> Value {
    let Modification {
        id,
        mode,
        category,
        choice,
        on_demand,
        requires,
        requires_any,
        selected_with,
        accompanies,
        signed_by,
        requires_if_nvidia,
        conflicts,
        title,
        windows,
        notice,
        source,
        guided,
        summary,
        commands,
        removes,
        user_commands,
        takes_effect,
        afterwards,
        // Said by `notice_here`, on the computers that it concerns.
        notice_if_only: _,
        // The same, once it is there.
        notice_once_there: _,
        // What the engine alone needs: the reason and the state tell the result.
        default: _,
        desktops: _,
        when: _,
        when_any: _,
        when_none: _,
        needs_module: _,
        role: _,
        needed_to_start: _,
        check: _,
        check_needs_root: _,
        check_without_root: _,
        check_reports_updates: _,
        check_parts: _,
        check_lost: _,
        check_pending: _,
        check_signer: _,
        check_in_place: _,
        check_older_kernel: _,
        mok_request: _,
        check_extensions_off: _,
        // It is up to the end of an application: `Remaining::AppliedNotice`.
        applied_notices: _,
        // Apart from the plan.
        uninstall: _,
    } = modification;
    json!({
        "id": id,
        "mode": mode,
        "category": category,
        "choice": choice,
        "on_demand": on_demand,
        "title": title,
        "windows": windows,
        "notice": notice,
        "source": source,
        "guided": guided.is_some(),
        "guided_step": guided.as_ref().map(guided_step),
        "requires": requires,
        "requires_any": requires_any,
        "selected_with": selected_with,
        "accompanies": accompanies,
        "requires_if_secure_boot": signed_by.as_slice(),
        "requires_if_nvidia": requires_if_nvidia,
        "conflicts": conflicts,
        "summary": summary,
        "commands": commands,
        "removes": removes,
        "user_commands": user_commands,
        "takes_effect": takes_effect,
        "afterwards": afterwards,
        "reason": reason,
        "state": state,
        "to_run": to_run,
    })
}

fn guided_step(step: &GuidedStep) -> Value {
    match step {
        GuidedStep::MokScreen => json!({ "code": "mok-screen" }),
        // Its check only serves the flow.
        GuidedStep::DownloadedFile(DownloadedFile {
            page,
            names,
            check: _,
            license,
        }) => json!({
            "code": "downloaded-file",
            "page": page,
            "names": names,
            "license": license.as_ref().map(|license| json!({ "prepare_file": license.prepare })),
        }),
    }
}

pub fn leftover(planned: &PlannedLeftover) -> Value {
    let PlannedLeftover { leftover, outcome } = planned;
    let Leftover {
        id,
        title,
        explanation,
        check,
        // The outcome and its reason tell what matters.
        disposition: _,
        role: _,
        // The reasons and the warnings name the modifications concerned.
        choice: _,
        conflicts: _,
        // The refusal of an uninstallation gives it.
        removed_with: _,
        uninstalled_as: _,
    } = leftover;
    let (outcome, reason) = match outcome {
        LeftoverOutcome::Replaced { by } => (
            json!({ "code": "replaced", "by": by }),
            json!({ "code": "replacement-to-run" }),
        ),
        LeftoverOutcome::ReplacedIfPresent { by, reason } => (
            json!({ "code": "replaced-if-present", "by": by }),
            left_undetermined(reason, check),
        ),
        LeftoverOutcome::Uncertain { by, undetermined } => (
            json!({ "code": "uncertain", "by": by }),
            match undetermined {
                Some(reason) => left_undetermined(reason, check),
                None => json!({ "code": "unsupported-replacement" }),
            },
        ),
        LeftoverOutcome::OwnAction { kind, absent } => (
            match kind {
                ActionKind::Replace => json!({ "code": "replaced", "by": null }),
                ActionKind::Remove => json!({ "code": "removed" }),
            },
            json!({ "code": "own-commands-to-run", "absent": absent }),
        ),
        LeftoverOutcome::LeftInPlace(reason) => (
            json!({ "code": "left-in-place" }),
            left_in_place_reason(reason, check),
        ),
    };
    json!({
        "id": id,
        "title": title,
        "explanation": explanation,
        "outcome": outcome,
        "reason": reason,
        "summary": leftover.own_action().map(|action| &action.summary),
        "commands": leftover.own_action().map(|action| &action.commands),
        "removes": leftover.own_action().map(|action| &action.removes),
        "to_run": planned.to_run(),
    })
}

fn left_undetermined(reason: &UndeterminedReason, check: &str) -> Value {
    json!({
        "code": "undetermined",
        "reason": undetermined_reason(reason, Some(check)),
    })
}

fn left_in_place_reason(reason: &LeftInPlaceReason, check: &str) -> Value {
    match reason {
        LeftInPlaceReason::OnlyReported => json!({ "code": "only-reported" }),
        LeftInPlaceReason::ReplacementExcluded { by, reason } => json!({
            "code": "replacement-excluded",
            "by": by,
            "reason": excluded_reason(reason),
        }),
        LeftInPlaceReason::ReplacementDone { by } => {
            json!({ "code": "replacement-done", "by": by })
        }
        LeftInPlaceReason::OnlyOnRequest { candidates } => {
            json!({ "code": "only-on-request", "candidates": candidates })
        }
        LeftInPlaceReason::KeepsRepositoryWhole { repository } => {
            json!({ "code": "repository-kept-whole", "repository": repository })
        }
        LeftInPlaceReason::PerhapsFiltered { repository, by } => {
            json!({ "code": "repository-perhaps-filtered", "repository": repository, "by": by })
        }
        LeftInPlaceReason::Undetermined(reason) => left_undetermined(reason, check),
        LeftInPlaceReason::DriverModuleMissing => json!({ "code": "driver-module-missing" }),
        LeftInPlaceReason::Refused => json!({ "code": "refused" }),
        LeftInPlaceReason::RuledOut { detections } => {
            json!({ "code": "ruled-out", "detections": detections })
        }
        LeftInPlaceReason::UndeterminedDetections { detections } => {
            json!({ "code": "undetermined-detections", "detections": detections })
        }
    }
}

/// The module that `akmods` alone left unfinished, in the two warnings that speak of it.
fn unfinished(unfinished: &UnfinishedDriver) -> Value {
    json!({
        "kernel": unfinished.kernel,
        "state": if unfinished.is_cut_short { "cut-short" } else { "not-built" },
        "cause": unfinished.cause.map(|cause| match cause {
            OutOfSpace::TmpTooSmall { size } => json!({ "code": "tmp-too-small", "size": size }),
            OutOfSpace::TmpFull => json!({ "code": "tmp-full" }),
            OutOfSpace::DiskFull => json!({ "code": "disk-full" }),
        }),
        "needed": unfinished.needed,
        "free_on_disk": unfinished.free_on_disk,
    })
}

pub fn warning(warning: &Warning) -> Value {
    match warning {
        Warning::DriverModuleMissing {
            kernels,
            repair,
            drivers,
            older_kernel,
            unfinished,
        } => json!({
            "code": "driver-module-missing",
            "kernels": kernels,
            "repair": repair,
            "drivers": drivers,
            "older_kernel": older_kernel.as_ref().map(self::older_kernel),
            "unfinished": unfinished.as_ref().map(self::unfinished),
        }),
        Warning::RestartExpected(ExpectedRestart {
            modifications,
            unfinished,
            mok_screen,
        }) => json!({
            "code": "restart-expected",
            "modifications": modifications,
            "unfinished": unfinished,
            "mok_screen": mok_screen,
        }),
        Warning::EndOfLife(EndOfLife {
            fedora,
            end,
            has_ended,
            last_day,
        }) => json!({
            "code": "end-of-life",
            "fedora": fedora,
            "end": end,
            "ended": has_ended,
            "last_day": last_day,
        }),
        Warning::UntestedDesktop { found, installed } => {
            let names = found.split(':');
            let known: Vec<_> = names.filter(|name| KNOWN_DESKTOPS.contains(name)).collect();
            json!({ "code": "untested-desktop", "found": known, "installed": installed })
        }
        Warning::NoDesktop { installed } => {
            json!({ "code": "no-desktop", "installed": installed })
        }
        Warning::KernelOfFormerFedora {
            left:
                FormerFedoraKernel {
                    kernel,
                    kernel_fedora,
                    fedora,
                    ..
                },
            replacement,
        } => json!({
            "code": "kernel-of-former-fedora",
            "kernel": kernel,
            "kernel_fedora": kernel_fedora,
            "fedora": fedora,
            "replacement": match replacement {
                KernelReplacement::InThisPlan => "in-this-plan",
                KernelReplacement::LeftOut => "left-out",
                KernelReplacement::NoneYet => "none-yet",
                KernelReplacement::Unknown => "unknown",
            },
        }),
        Warning::DefaultKernelIgnored {
            is_known: true,
            driver,
            kernel_choice,
        } => json!({
            "code": "default-kernel-ignored",
            "driver": driver,
            "kernel_choice": kernel_choice,
            "command": FOLLOW_DEFAULT_KERNEL,
        }),
        Warning::DefaultKernelIgnored {
            is_known: false,
            driver,
            kernel_choice,
        } => json!({
            "code": "default-kernel-unknown",
            "driver": driver,
            "kernel_choice": kernel_choice,
            "check_command": SHOW_DEFAULT_ENTRY,
            "command": FOLLOW_DEFAULT_KERNEL,
        }),
        Warning::LocalKeyFirst {
            key,
            waiting,
            kept,
            refused_driver,
            starts_on,
        } => json!({
            "code": "local-key-first",
            "key": key,
            "waiting": waiting,
            "kept": kept,
            "refused_driver": refused_driver,
            "starts_on": starts_on,
        }),
        Warning::FormerPersonalKey {
            leftover,
            signed,
            next,
        } => json!({
            "code": "former-personal-key",
            "leftover": leftover,
            "signed": signed,
            "next": next,
            "rebuild_modules_command": REBUILD_OTHER_MODULES,
        }),
        Warning::EacEntryLater { id, after, add } => json!({
            "code": "eac-entry-later",
            "id": id,
            "after": after,
            "add": add,
        }),
        Warning::ProtectedGamesOnRequest { add } => {
            json!({ "code": "protected-games-on-request", "add": add })
        }
        Warning::OtherUnknownKey { id } => json!({
            "code": "other-unknown-key",
            "id": id,
            "check_command": LIST_ENROLLED_KEYS,
        }),
        Warning::TurnSecureBootBackOn { erases, refused } => json!({
            "code": "turn-secure-boot-back-on",
            "erases": erases,
            "refused": refused,
            "rebuild_modules_command": REBUILD_OTHER_MODULES,
        }),
        Warning::UnsignedKernels { kernels } => {
            json!({ "code": "unsigned-kernels", "kernels": kernels })
        }
        Warning::SupersededKernel { installed, by } => json!({
            "code": "superseded-kernel",
            "installed": installed,
            "by": by,
            "remove_command": REMOVE_SUPERSEDED_KERNEL,
        }),
        Warning::RefusedKernels {
            refused: RefusedKernels { kernels, cause },
            fedora_default,
            ways,
        } => json!({
            "code": "refused-kernels",
            "kernels": kernels,
            "cause": cause,
            "fedora_default": fedora_default,
            "ways": ways,
            "remove_command": REMOVE_REFUSED_KERNELS,
        }),
        Warning::KernelsUnknown {
            kernels,
            fedora_default,
        } => json!({
            "code": "kernels-unknown",
            "kernels": kernels,
            "fedora_default": fedora_default,
        }),
        Warning::KernelWithoutDriver { kernels, driver } => json!({
            "code": "kernel-without-driver",
            "kernels": kernels,
            "driver": driver,
        }),
        Warning::NotReadyForSecureBoot {
            modifications,
            refused,
        } => json!({
            "code": "not-ready-for-secure-boot",
            "modifications": modifications,
            "refused": refused,
            "remove_command": modifications
                .iter()
                .any(|one| one.reason == NotReadyReason::Incompatible)
                .then_some(REMOVE_REFUSED_KERNELS),
        }),
        Warning::EacEntryBlocked { id, options } => {
            let options = Vec::from_iter(options.iter().map(startup_option));
            json!({ "code": "eac-entry-blocked", "id": id, "options": options })
        }
        Warning::OlderKernel {
            id,
            kernel,
            current,
        } => json!({ "code": "older-kernel", "id": id, "kernel": kernel, "current": current }),
        Warning::UnknownKernel { id } => json!({ "code": "unknown-kernel", "id": id }),
        Warning::OlderKernelPossible(possible) => older_kernel(possible),
        Warning::KernelKept {
            kept:
                KeptKernel {
                    kernel,
                    newest,
                    driver_version,
                },
            protected_games,
        } => json!({
            "code": "kernel-kept",
            "kernel": kernel,
            "newest": newest,
            "driver_version": driver_version,
            "protected_games": protected_games,
        }),
        Warning::DriverUnfinished { unfinished, repair } => {
            let mut warning = json!({
                "code": "driver-unfinished",
                "starts": unfinished.starts,
                "repair": repair,
            });
            if let (Some(all), Value::Object(more)) =
                (warning.as_object_mut(), self::unfinished(unfinished))
            {
                all.extend(more);
            }
            warning
        }
        Warning::NvidiaTooOld => json!({ "code": "nvidia-too-old" }),
        Warning::NvidiaTwoSeries => json!({ "code": "nvidia-two-series" }),
        Warning::NvidiaFreeDriver => json!({ "code": "nvidia-free-driver" }),
        Warning::NvidiaKeyMissing {
            driver,
            keys,
            planned_key,
            replaced_by,
            ways,
            rebuild_once_accepted,
        } => json!({
            "code": "nvidia-key-missing",
            "driver": driver,
            "keys": keys,
            "planned_key": planned_key,
            "replaced_by": replaced_by,
            "ways": ways,
            "rebuild_once_accepted": rebuild_once_accepted,
        }),
        Warning::KernelNeedsDriver {
            kernel,
            applied,
            add,
            installed,
        } => json!({
            "code": "kernel-needs-driver",
            "kernel": kernel,
            "applied": applied,
            "add": add,
            "installed": installed,
        }),
        Warning::AppliedIncompatible { applied, with } => {
            json!({ "code": "applied-incompatible", "applied": applied, "with": with })
        }
        Warning::AppliedKept { id } => json!({ "code": "applied-kept", "id": id }),
        Warning::LeftoverIncompatible { leftover, with } => {
            json!({ "code": "leftover-incompatible", "leftover": leftover, "with": with })
        }
        Warning::UnsupportedReplacement { leftover, by } => {
            json!({ "code": "unsupported-replacement", "leftover": leftover, "by": by })
        }
        Warning::AppliedIncompatibleLeftover { applied, leftovers } => json!({
            "code": "applied-incompatible-leftover",
            "applied": applied,
            "leftovers": leftovers,
        }),
        Warning::AppliedRefused { id } => json!({ "code": "applied-refused", "id": id }),
        Warning::InstalledSoftwareRefused { id } => {
            json!({ "code": "installed-software-refused", "id": id })
        }
        Warning::SoftwareLost { id, cause } => {
            json!({ "code": "software-lost", "id": id, "cause": cause })
        }
    }
}

fn older_kernel(possible: &OlderKernelPossible) -> Value {
    json!({
        "code": "older-kernel-possible",
        "driver": possible.driver,
        "download": OLDER_KERNEL_ROOM.download,
        "needed": { "/": OLDER_KERNEL_ROOM.root, "/boot": OLDER_KERNEL_ROOM.boot },
        "protected_games": possible.protected_games,
    })
}

pub fn retained_reason(reason: &RetainedReason) -> Value {
    match reason {
        RetainedReason::Essential => json!({ "code": "essential" }),
        RetainedReason::UsefulToEveryone => json!({ "code": "useful-to-everyone" }),
        RetainedReason::SelectedByDefault => json!({ "code": "selected-by-default" }),
        RetainedReason::AlreadyApplied => json!({ "code": "already-applied" }),
        RetainedReason::PreferredWith { detections } => {
            json!({ "code": "preferred-with", "detections": detections })
        }
        RetainedReason::FirstOfGroup => json!({ "code": "first-of-group" }),
        RetainedReason::RefusedKernels(RefusedKernels { kernels, cause }) => {
            json!({ "code": "refused-kernels", "kernels": kernels, "cause": cause })
        }
        RetainedReason::Chosen => json!({ "code": "chosen" }),
        RetainedReason::UpdateOffered => json!({ "code": "update-offered" }),
        RetainedReason::RequiredBy { choice } => {
            json!({ "code": "required-by", "choice": choice })
        }
        RetainedReason::NeededBy { modifications } => {
            json!({ "code": "needed-by", "modifications": modifications })
        }
        RetainedReason::SelectedWith { software } => {
            json!({ "code": "selected-with", "software": software })
        }
        RetainedReason::MadeForDesktop(desktop) => {
            json!({ "code": "made-for-desktop", "desktop": desktop })
        }
        RetainedReason::Detected { detections } => {
            json!({ "code": "detected", "detections": detections })
        }
    }
}

pub fn excluded_reason(reason: &ExcludedReason) -> Value {
    match reason {
        ExcludedReason::OtherDesktop { desktops } => {
            json!({ "code": "other-desktop", "desktops": desktops })
        }
        ExcludedReason::NotDetected { detections } => {
            json!({ "code": "not-detected", "detections": detections })
        }
        ExcludedReason::NoneDetected { detections } => {
            json!({ "code": "none-detected", "detections": detections })
        }
        ExcludedReason::RuledOut {
            detections,
            lifted_by,
        } => {
            let mut reason = json!({ "code": "ruled-out", "detections": detections });
            if let Some(id) = lifted_by {
                reason["lifted_by"] = json!(id);
            }
            reason
        }
        ExcludedReason::Undetermined { detections } => {
            json!({ "code": "undetermined", "detections": detections })
        }
        ExcludedReason::NotSelected => json!({ "code": "not-selected" }),
        ExcludedReason::NotRequired => json!({ "code": "not-required" }),
        ExcludedReason::AwaitingLocalKey { key } => {
            json!({ "code": "awaiting-local-key", "key": key })
        }
        ExcludedReason::AwaitingKeyRemoval { removal } => {
            json!({ "code": "awaiting-key-removal", "removal": removal })
        }
        ExcludedReason::KeyOnRequest { key } => json!({ "code": "key-on-request", "key": key }),
        ExcludedReason::UndoesBeforeRestart { undone } => {
            json!({ "code": "undoes-before-restart", "undone": undone })
        }
        ExcludedReason::DriverModuleMissing => json!({ "code": "driver-module-missing" }),
        ExcludedReason::Refused => json!({ "code": "refused" }),
        ExcludedReason::OtherChoice { retained } => {
            json!({ "code": "other-choice", "retained": retained })
        }
        ExcludedReason::NoSubstitute { preselected } => {
            json!({ "code": "no-substitute", "preselected": preselected })
        }
        ExcludedReason::OtherApplied { applied } => {
            json!({ "code": "other-applied", "applied": applied })
        }
        ExcludedReason::LeftoverInPlace { leftover } => {
            json!({ "code": "leftover-in-place", "leftover": leftover })
        }
        ExcludedReason::UnsupportedReplacement { leftover } => {
            json!({ "code": "unsupported-replacement", "leftover": leftover })
        }
        ExcludedReason::Incompatible { with } => json!({ "code": "incompatible", "with": with }),
        ExcludedReason::LeftoverIncompatible { leftovers } => {
            json!({ "code": "leftover-incompatible", "leftovers": leftovers })
        }
        ExcludedReason::MissingPrerequisites { missing } => {
            json!({ "code": "missing-prerequisites", "missing": missing })
        }
        ExcludedReason::NoAlternativePrerequisite { candidates } => {
            json!({ "code": "no-alternative-prerequisite", "candidates": candidates })
        }
    }
}

pub fn state(state: &State, check: Option<&str>) -> Value {
    match state {
        State::ToDo => json!({ "code": "to-do" }),
        State::Done => json!({ "code": "done" }),
        State::UpdateAvailable => json!({ "code": "update-available" }),
        State::PartsMissing { parts } => json!({ "code": "parts-missing", "parts": parts }),
        State::Undetermined { reason } => {
            json!({ "code": "undetermined", "reason": undetermined_reason(reason, check) })
        }
    }
}

fn undetermined_reason(reason: &UndeterminedReason, check: Option<&str>) -> Value {
    match reason {
        UndeterminedReason::NotChecked => json!({ "code": "not-checked" }),
        UndeterminedReason::NeedsRoot => json!({ "code": "needs-root" }),
        // The name comes from an error message, which can hold anything: it is
        // given only if the check of the catalogue names this tool.
        UndeterminedReason::MissingTool { tool } => {
            let check = check.unwrap_or_default();
            let in_name = |c: char| c.is_alphanumeric() || "-_.+".contains(c);
            let tool = tool
                .as_deref()
                .filter(|tool| check.split(|c| !in_name(c)).any(|word| word == *tool));
            json!({ "code": "missing-tool", "tool": tool })
        }
        UndeterminedReason::TimedOut => json!({ "code": "timed-out" }),
        UndeterminedReason::NetworkUnavailable => json!({ "code": "network-unavailable" }),
        UndeterminedReason::UpdateUnknown => json!({ "code": "update-unknown" }),
        UndeterminedReason::CheckNotRun => json!({ "code": "check-not-run" }),
        UndeterminedReason::Other(unknown) => json!(unknown),
    }
}
