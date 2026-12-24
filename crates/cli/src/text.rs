//! Puts the plan and its reason codes into English sentences.

use std::io::{self, Write};

use pixodrome_engine::{
    Analysis, Answer, ChoiceError, Desktop, Detection, ExcludedReason, Mode, Modification, Plan,
    Refusal, RetainedReason, SUPPORTED_FEDORA, Warning,
};

pub fn write_plan(
    output: &mut dyn Write,
    analysis: &Analysis,
    plan: &Plan,
    commands: bool,
) -> io::Result<()> {
    writeln!(
        output,
        "Pixodrome plan for Fedora {} with {}",
        analysis.fedora,
        desktop(analysis.desktop)
    )?;
    writeln!(
        output,
        "This only shows what would be done: nothing is changed on the system."
    )?;

    writeln!(output, "\nDetected on this machine:")?;
    for found in Detection::ALL {
        let answer = answer(analysis.detection(found));
        writeln!(output, "   {}: {answer}", detection(found))?;
    }
    for warning in &plan.warnings {
        writeln!(output, "\nWarning: {}.", self::warning(*warning))?;
    }

    let count = plan.retained.len();
    writeln!(output, "\nWould be applied, in this order ({count}):")?;
    for (index, retained) in plan.retained.iter().enumerate() {
        let why = format!("Why: {}", retained_reason(&retained.reason));
        let bullet = format!("{}.", index + 1);
        write_modification(output, &bullet, retained.modification, &why, commands)?;
    }

    writeln!(output, "\nWould not be applied ({}):", plan.excluded.len())?;
    for excluded in &plan.excluded {
        let why = format!("Why not: {}", excluded_reason(&excluded.reason));
        write_modification(output, "- ", excluded.modification, &why, commands)?;
    }

    if !commands {
        writeln!(output, "\nAdd --commands to see the exact commands.")?;
    }
    Ok(())
}

fn write_modification(
    output: &mut dyn Write,
    bullet: &str,
    modification: &Modification,
    why: &str,
    commands: bool,
) -> io::Result<()> {
    writeln!(output, "\n{bullet} {}", modification.title)?;
    writeln!(
        output,
        "   {}, {}",
        modification.id,
        mode(modification.mode)
    )?;
    writeln!(output, "   On Windows: {}", modification.windows)?;
    writeln!(output, "   {why}")?;
    if !modification.requires.is_empty() {
        writeln!(output, "   After: {}", modification.requires.join(", "))?;
    }
    if !modification.requires_any.is_empty() {
        let candidates = modification.requires_any.join(", ");
        writeln!(output, "   After one of: {candidates}")?;
    }
    if !modification.requires_if_secure_boot.is_empty() {
        let candidates = modification.requires_if_secure_boot.join(", ");
        writeln!(output, "   With Secure Boot, after one of: {candidates}")?;
    }
    if let Some(notice) = &modification.notice {
        writeln!(output, "   Warning: {notice}")?;
    }
    if modification.guided {
        writeln!(
            output,
            "   Guided step: this one will need an action from you"
        )?;
    }
    if commands {
        write_commands(output, "as root", &modification.commands)?;
        if let Some(user_commands) = &modification.user_commands {
            write_commands(output, "in your session", user_commands)?;
        }
    }
    Ok(())
}

fn write_commands(output: &mut dyn Write, place: &str, commands: &str) -> io::Result<()> {
    writeln!(output, "   Commands run {place}:")?;
    for line in commands.lines() {
        writeln!(output, "       {line}")?;
    }
    Ok(())
}

pub fn refusal(refusal: &Refusal) -> String {
    match refusal {
        Refusal::NotFedora { found } => {
            let found = quoted_or(found, "this system");
            format!(
                "{found} is not supported: Pixodrome needs Fedora {}",
                supported_fedora()
            )
        }
        Refusal::FedoraAtomic => {
            "Fedora Atomic is not supported: its system files cannot be changed with DNF".into()
        }
        Refusal::UnsupportedVersion { found } => {
            let found = quoted_or(found, "of an unknown version");
            format!(
                "Fedora {found} is not supported: Pixodrome needs Fedora {}",
                supported_fedora()
            )
        }
        Refusal::UnsupportedDesktop { found: Some(found) } => {
            format!("the {found:?} desktop is not supported: Pixodrome needs GNOME or KDE Plasma")
        }
        Refusal::UnsupportedDesktop { found: None } => {
            "no desktop was found: run this command in a GNOME or KDE Plasma session".into()
        }
        Refusal::Unreadable { path } => {
            format!("{path} cannot be read, so the system cannot be identified")
        }
    }
}

pub fn choice_error(error: &ChoiceError) -> String {
    match error {
        ChoiceError::Unknown { id } => format!("the catalogue has no modification {id:?}"),
        ChoiceError::EssentialRefused { id } => {
            format!("{id} cannot be refused: it is essential, the other modifications depend on it")
        }
        ChoiceError::AddedAndRefused { id } => format!("{id} is both added and refused"),
        ChoiceError::PrerequisiteRefused {
            choice,
            prerequisite,
        } => format!("{choice} needs {prerequisite}, which you refused"),
        ChoiceError::Incompatible { choices, conflict } => {
            let side = |index: usize| {
                let (choice, id) = (&choices[index], &conflict[index]);
                if choice == id {
                    id.clone()
                } else {
                    format!("{id} (needed by {choice})")
                }
            };
            format!("{} and {} are incompatible", side(0), side(1))
        }
    }
}

fn supported_fedora() -> String {
    SUPPORTED_FEDORA
        .map(|version| version.to_string())
        .join(" or ")
}

fn quoted_or(found: &Option<String>, unknown: &str) -> String {
    match found {
        Some(found) => format!("{found:?}"),
        None => unknown.into(),
    }
}

fn warning(warning: Warning) -> &'static str {
    match warning {
        Warning::NvidiaTooOld => {
            "the NVIDIA graphics card of this machine is too old for every driver that \
             Pixodrome can install. It keeps its present driver"
        }
    }
}

fn retained_reason(reason: &RetainedReason) -> String {
    match reason {
        RetainedReason::Essential => "essential, Pixodrome cannot work without it".into(),
        RetainedReason::UsefulToEveryone => "useful on every machine".into(),
        RetainedReason::MadeForDesktop(d) => format!("made for your desktop, {}", desktop(*d)),
        RetainedReason::Detected { detections } => {
            format!("found on this machine: {}", detection_names(detections))
        }
        RetainedReason::SelectedByDefault => "optional, selected at first".into(),
        RetainedReason::Chosen => "you added it".into(),
        RetainedReason::RequiredBy { choice } => format!("needed by {choice}, which you added"),
    }
}

fn excluded_reason(reason: &ExcludedReason) -> String {
    match reason {
        ExcludedReason::OtherDesktop { desktops } => {
            let names: Vec<_> = desktops.iter().copied().map(desktop).collect();
            format!("made for another desktop: {}", names.join(", "))
        }
        ExcludedReason::NotDetected { detections } => {
            format!("not found on this machine: {}", detection_names(detections))
        }
        ExcludedReason::NoneDetected { detections } => {
            format!(
                "needs one of these, none found: {}",
                detection_names(detections)
            )
        }
        ExcludedReason::RuledOut { detections } => {
            format!(
                "not suited to a machine with: {}",
                detection_names(detections)
            )
        }
        ExcludedReason::Undetermined { detections } => {
            format!(
                "Pixodrome could not determine: {}",
                detection_names(detections)
            )
        }
        ExcludedReason::NotSelected => "optional, not selected at first".into(),
        ExcludedReason::Refused => "you refused it".into(),
        ExcludedReason::Incompatible { with } => {
            format!("incompatible with {}, retained above", with.join(", "))
        }
        ExcludedReason::MissingPrerequisites { missing } => {
            format!("it needs {}, not applied", missing.join(", "))
        }
        ExcludedReason::NoAlternativePrerequisite { candidates } => {
            format!("it needs one of {}, none applied", candidates.join(", "))
        }
    }
}

fn mode(mode: Mode) -> &'static str {
    match mode {
        Mode::Essential => "essential",
        Mode::Auto => "automatic",
        Mode::Optional => "optional",
    }
}

fn desktop(desktop: Desktop) -> &'static str {
    match desktop {
        Desktop::Gnome => "GNOME",
        Desktop::Kde => "KDE Plasma",
    }
}

fn answer(answer: Answer) -> &'static str {
    match answer {
        Answer::Yes => "yes",
        Answer::No => "no",
        Answer::Undetermined => "undetermined",
    }
}

fn detection_names(detections: &[Detection]) -> String {
    let names: Vec<_> = detections.iter().copied().map(detection).collect();
    names.join(", ")
}

fn detection(detection: Detection) -> &'static str {
    match detection {
        Detection::GpuAmd => "AMD graphics card",
        Detection::GpuIntelRecent => "recent Intel graphics card",
        Detection::GpuNvidiaCurrent => "NVIDIA graphics card of the current driver series",
        Detection::GpuNvidia580xx => "NVIDIA graphics card of the 580 driver series",
        Detection::GpuNvidiaTooOld => "NVIDIA graphics card too old for the drivers",
        Detection::CpuV3 => "x86-64-v3 processor",
        Detection::CpuV2Only => "x86-64-v2 processor without v3",
        Detection::Uefi => "UEFI firmware",
        Detection::SecureBoot => "Secure Boot",
        Detection::Tpm2 => "TPM 2.0",
        Detection::Iommu => "IOMMU",
        Detection::Btrfs => "Btrfs root file system",
        Detection::UnknownMok => "unknown MOK key",
        Detection::NvidiaWithSecureBoot => "NVIDIA graphics card with Secure Boot",
    }
}
