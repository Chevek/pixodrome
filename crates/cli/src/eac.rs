//! Puts the EAC check into English sentences.

use std::io::{self, Write};

use pixodrome_engine::{
    Analysis, Answer, ContraryOption, EacCheck, EacCondition, EacState, EacSubject, FaultyModule,
    ModuleSignature, SecureBootState,
};

use crate::style::{Style, Styles};
use crate::text::desktop;

pub fn write_check(
    output: &mut dyn Write,
    styles: Styles,
    analysis: &Analysis,
    check: &EacCheck,
) -> io::Result<()> {
    let heading = |text: &str| styles.paint(Style::Heading, text);
    let title = format!(
        "EAC check for Fedora {} with {}",
        analysis.fedora,
        desktop(analysis.desktop)
    );
    writeln!(output, "{}", heading(&title))?;
    writeln!(
        output,
        "This only reads the startup in progress: nothing is changed on the system."
    )?;
    if check.is_other_startup() {
        writeln!(output, "\n{}", other_startup(check))?;
    }
    let title = "Known conditions of Easy Anti-Cheat v2:";
    writeln!(output, "\n{}", heading(title))?;
    for condition in &check.conditions {
        let (style, state) = match condition.state {
            EacState::Met => (Style::Done, "met"),
            EacState::Missing => (Style::Failed, "not met"),
            EacState::Undetermined => (Style::Undetermined, "undetermined"),
        };
        let state = styles.paint(style, state);
        writeln!(output, "- {}: {state}", name(&condition.subject))?;
        for line in explanation(check, condition) {
            writeln!(output, "   {line}")?;
        }
    }
    if check.personal_key == Answer::Yes {
        writeln!(
            output,
            "\nRemark: the firmware has your personal key. Epic refuses the keys that you \
             create yourself, but does not say whether having one is enough: if a game does not \
             start, this may be why."
        )?;
    }
    writeln!(output, "\n{}", result(check))
}

fn other_startup(check: &EacCheck) -> String {
    let is_blocked = check.conditions.iter().any(|condition| {
        matches!(&condition.subject, EacSubject::ContraryOptions { found }
            if found.iter().any(|contrary| contrary.blocks_entry))
    });
    let add = "run pixodrome-cli apply --add eac-boot-entry";
    match check.entry_installed {
        Answer::Yes => "This startup is not the EAC entry. It is installed: restart, choose \
                        \"Fedora (Easy Anti-Cheat)\" in the startup menu, then run this check \
                        again."
            .into(),
        Answer::No if is_blocked => format!(
            "This startup is not the EAC entry, which is not installed. A startup option prevents \
             it: see below. Without that option, to add the entry, {add}"
        ),
        Answer::No => {
            format!("This startup is not the EAC entry, which is not installed. To add it, {add}")
        }
        Answer::Undetermined => format!(
            "This startup is not the EAC entry. Pixodrome could not find out whether it is \
             installed: look for \"Fedora (Easy Anti-Cheat)\" in the startup menu. To add it, {add}"
        ),
    }
}

/// What is expected, so that "met" is always good.
fn name(subject: &EacSubject) -> String {
    match subject {
        EacSubject::SecureBoot { .. } => "Secure Boot on, outside Setup Mode".into(),
        EacSubject::MokKeys => "Only recognised MOK keys".into(),
        EacSubject::KernelSignature => "Kernel signed by a recognised key".into(),
        EacSubject::Tpm2 => "TPM 2.0".into(),
        EacSubject::MeasuredBoot => "Startup measured in the TPM".into(),
        EacSubject::Argument { argument, .. } => format!("Startup option {argument}"),
        EacSubject::ContraryOptions { .. } => "No contrary startup option".into(),
        EacSubject::Lockdown => "Kernel lockdown at the integrity level".into(),
        EacSubject::KexecDisabled => "Kexec disabled".into(),
        EacSubject::Iommu { .. } => "IOMMU active".into(),
        EacSubject::BpfLsm => "BPF among the active security modules".into(),
        EacSubject::ModuleSignatures { .. } => "Loaded modules signed by a recognised key".into(),
    }
}

/// Why it is undetermined, or how to correct it. Nothing if it is met.
fn explanation(check: &EacCheck, condition: &EacCondition) -> Vec<String> {
    match (condition.state, &condition.subject) {
        (EacState::Met, _) => Vec::new(),
        (
            _,
            EacSubject::ModuleSignatures {
                faulty,
                modification,
            },
        ) if !faulty.is_empty() => faulty_modules(check, faulty, *modification),
        (EacState::Undetermined, _) => vec!["Pixodrome could not read this.".into()],
        (EacState::Missing, EacSubject::ContraryOptions { found }) => {
            let on_entry = !check.is_other_startup();
            found.iter().map(|o| contrary_option(o, on_entry)).collect()
        }
        (EacState::Missing, subject) => vec![correction(subject)],
    }
}

/// The names, by what is wrong, then how to correct it.
fn faulty_modules(
    check: &EacCheck,
    faulty: &[FaultyModule],
    modification: Option<&str>,
) -> Vec<String> {
    let mut lines = Vec::new();
    for (signature, label) in [
        (
            ModuleSignature::UnknownKey,
            "Signed by a key that is not recognised",
        ),
        (ModuleSignature::None, "Not signed"),
        (
            ModuleSignature::Unreadable,
            "Pixodrome could not read who signed",
        ),
    ] {
        let modules = faulty.iter().filter(|m| m.signature == signature);
        let names: Vec<_> = modules.map(|m| m.name.as_str()).collect();
        if !names.is_empty() {
            lines.push(format!("{label}: {}.", some_of(&names)));
        }
    }
    let kernel_is_refused = check.conditions.iter().any(|condition| {
        condition.subject == EacSubject::KernelSignature && condition.state == EacState::Missing
    });
    let mut refused = faulty
        .iter()
        .filter(|m| m.signature != ModuleSignature::Unreadable);
    if kernel_is_refused && refused.clone().next().is_some() {
        lines.push(
            "This kernel is not signed by a recognised key either, and most modules come with \
             it: first restart on the EAC entry, then run this check again."
                .into(),
        );
        return lines;
    }
    if let Some(id) = modification {
        lines.push(format!(
            "For the NVIDIA driver, choose \"Protected Games\", which has a recognised key: run \
             pixodrome-cli apply --add {id}"
        ));
    }
    if refused.any(|module| modification.is_none() || !module.is_of_nvidia()) {
        lines.push(
            "Easy Anti-Cheat v2 refuses the drivers built on this computer, such as those of \
             DisplayLink (evdi) or of some capture cards. To play, remove the program that \
             installed them, then restart."
                .into(),
        );
    }
    lines
}

/// The first names: another kernel can have more than a hundred modules.
fn some_of(names: &[&str]) -> String {
    const SHOWN: usize = 10;
    match names.len().saturating_sub(SHOWN) {
        // As long as its name.
        0 | 1 => names.join(", "),
        others => format!("{} and {others} others", names[..SHOWN].join(", ")),
    }
}

fn correction(subject: &EacSubject) -> String {
    match subject {
        EacSubject::SecureBoot { state } => match state {
            None => "This system did not start in UEFI mode, which Secure Boot needs.",
            Some(SecureBootState::Unsupported) => {
                "The firmware of this computer does not have Secure Boot."
            }
            Some(SecureBootState::SetupMode) => {
                "In the firmware settings, restore the factory keys, then turn Secure Boot on. \
                 Restoring them erases your personal key, if you have one."
            }
            Some(SecureBootState::On | SecureBootState::Off | SecureBootState::Undetermined) => {
                "Run pixodrome-cli apply and answer c: Pixodrome shows what to prepare, then how \
                 to turn Secure Boot on. If it is already on in the firmware, its checks are \
                 turned off after it: sudo mokutil --enable-validation turns them back on."
            }
        }
        .into(),
        EacSubject::MokKeys => {
            "Easy Anti-Cheat v2 refuses an unknown MOK key, even one that is not used. To see \
             the keys, run mokutil --list-enrolled. What an unknown key signed, such as a driver, \
             no longer loads without it: replace that first, then remove the key with \
             sudo mokutil --delete and its file."
        }
        .into(),
        EacSubject::Tpm2 => {
            "Turn on the TPM 2.0 in the firmware settings, if this computer has one. It is often \
             named fTPM, PTT or Security Device."
        }
        .into(),
        EacSubject::MeasuredBoot => {
            "The firmware wrote nothing about this startup in a TPM. Check that the TPM is on in \
             the firmware settings, and that the system starts in UEFI mode."
        }
        .into(),
        EacSubject::Argument { without_effect, .. } => {
            let without_effect = if *without_effect {
                "It has no effect on this computer, whose processor is from AMD, but the guide of \
                 Epic asks for it. "
            } else {
                ""
            };
            format!("{without_effect}The EAC entry has it.")
        }
        EacSubject::Lockdown => {
            "The EAC entry sets it, unless another startup option prevents it.".into()
        }
        EacSubject::KexecDisabled => "The EAC entry disables it.".into(),
        EacSubject::Iommu {
            announced: Answer::Yes,
        } => "This computer has one, but it is not in use. The EAC entry turns it on, unless \
              another startup option prevents it."
            .into(),
        EacSubject::Iommu { .. } => {
            "Turn it on in the firmware settings, where it is often named IOMMU, AMD-Vi or Intel \
             VT-d, and check that no startup option turns it off."
        }
        .into(),
        EacSubject::BpfLsm => {
            "Fedora has it by default: check that the startup option lsm= does not leave it out."
        }
        .into(),
        EacSubject::KernelSignature => {
            "The EAC entry starts the kernel of Fedora, which is.".into()
        }
        // They name what they found.
        EacSubject::ContraryOptions { .. } | EacSubject::ModuleSignatures { .. } => String::new(),
    }
}

fn contrary_option(contrary: &ContraryOption, on_entry: bool) -> String {
    let ContraryOption {
        option,
        blocks_entry,
    } = contrary;
    if *blocks_entry {
        return blocking_option(option);
    }
    let entry = if on_entry {
        "is made without it: it was added since, as grubby does in every entry. To make the entry \
         again, run sudo /etc/kernel/install.d/97-pixodrome-eac.install refresh, then restart on it."
    } else {
        "leaves it out."
    };
    format!("{option} contradicts what Epic asks for. The EAC entry {entry}")
}

/// What this option prevents, and what removing it allows and risks: the user decides.
pub fn blocking_option(option: &str) -> String {
    // By its name only, this removes every value of the option.
    let name = option.split('=').next().unwrap_or_default();
    let (why, risk) = if name == "lsm" {
        (
            ", because it leaves BPF out.",
            "the security modules that it turns off may come back",
        )
    } else {
        (
            ". It often works around a hardware fault:",
            "that fault may come back",
        )
    };
    format!(
        "{option} prevents the EAC entry{why} Pixodrome does not remove it. Without it, the entry \
         can be made, but {risk}. If you no longer need it, \
         sudo grubby --update-kernel=ALL --remove-args={name} removes it."
    )
}

fn result(check: &EacCheck) -> String {
    let count = |is: fn(&EacState) -> bool| {
        let states = check.conditions.iter().map(|condition| &condition.state);
        states.filter(|state| is(state)).count()
    };
    let missing = count(|state| *state == EacState::Missing);
    let undetermined = count(|state| *state == EacState::Undetermined);
    let are = |count| if count == 1 { "is" } else { "are" };
    let no_promise = "Epic may change its rules: this does not promise that a game starts.";
    match (missing, undetermined) {
        (0, 0) => format!("Result: the known conditions are met. {no_promise}"),
        (0, _) => format!(
            "Result: no known condition is missing, but {undetermined} {} undetermined. \
             {no_promise}",
            are(undetermined)
        ),
        _ => {
            let conditions = if missing == 1 {
                "condition"
            } else {
                "conditions"
            };
            let rest = match undetermined {
                0 => String::new(),
                _ => format!(", and {undetermined} {} undetermined", are(undetermined)),
            };
            let are = are(missing);
            format!("Result: {missing} known {conditions} {are} not met{rest}.")
        }
    }
}
