//! Puts the EAC check into English sentences.

use std::io::{self, Write};

use pixodrome_engine::{
    Analysis, Answer, ContraryOption, EacCheck, EacCondition, EacState, EacSubject, FaultyModule,
    Machine, ModuleSignature, SecureBootState, Startup,
};

use crate::remote::write_firmware_of_eac;
use crate::style::{Style, Styles};
use crate::text::system;

/// Makes the EAC entry again. The commands of the modification have installed this hook. They
/// do not run again while the entry is there, even if grubby has changed it since.
pub const MAKE_ENTRY_AGAIN: &str = "sudo /etc/kernel/install.d/97-pixodrome-eac.install refresh";
/// Followed by the options to remove, between quotes if there are several.
pub const REMOVE_OPTIONS: &str = "sudo grubby --update-kernel=ALL --remove-args=";

pub fn write_check(
    output: &mut dyn Write,
    styles: Styles,
    machine: &dyn Machine,
    analysis: &Analysis,
    check: &EacCheck,
) -> io::Result<()> {
    let heading = |text: &str| styles.paint(Style::Heading, text);
    let title = format!("EAC check for {}", system(analysis));
    writeln!(output, "{}", heading(&title))?;
    writeln!(
        output,
        "This only reads the startup in progress: nothing is changed on the system."
    )?;
    if let Some(text) = not_the_entry(check) {
        writeln!(output, "\n{text}")?;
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
        for line in explanation(analysis, check, condition) {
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
    write_firmware_of_eac(output, styles, machine, check)?;
    writeln!(output, "\n{}", result(check))
}

/// What to do first, if this startup lacks options that the EAC entry is made with. Nothing
/// names the entry in use: with some of the options, this may be the EAC entry all the same.
fn not_the_entry(check: &EacCheck) -> Option<String> {
    let is_blocked = check.conditions.iter().any(|condition| {
        matches!(&condition.subject, EacSubject::ContraryOptions { found }
            if found.iter().any(|contrary| contrary.blocks_entry))
    });
    let add = "run pixodrome-cli apply --add eac-boot-entry";
    let choose = "choose \"Fedora (Easy Anti-Cheat)\" in the startup menu";
    let not_it = match check.startup {
        Startup::Complete | Startup::Undetermined => return None,
        Startup::Other => "This startup is not the EAC entry",
        Startup::Incomplete => "This startup lacks startup options that the EAC entry is made with",
    };
    Some(match (check.entry_installed, check.startup) {
        (Answer::No, startup) => {
            let missing = match startup {
                Startup::Other => ", which is not installed",
                _ => ", and this entry is not installed",
            };
            let add = if is_blocked {
                format!(
                    "A startup option prevents it: see below. Without that option, to add the \
                     entry, {add}"
                )
            } else {
                format!("To add it, {add}")
            };
            format!("{not_it}{missing}. {add}")
        }
        (installed, Startup::Incomplete) => {
            let first = if is_blocked {
                " A startup option prevents that: first see below."
            } else {
                ""
            };
            let add = match installed {
                Answer::Undetermined => format!(" If the menu does not have it, {add}"),
                _ => String::new(),
            };
            format!(
                "{not_it}. If you did not {choose}, restart and choose it. If you did, it has lost \
                 these options since, as grubby changes every entry: make it again with \
                 {MAKE_ENTRY_AGAIN} then restart on it.{first}{add}"
            )
        }
        (Answer::Undetermined, _) => format!(
            "{not_it}. Pixodrome could not find out whether it is installed: look for \"Fedora \
             (Easy Anti-Cheat)\" in the startup menu. To add it, {add}"
        ),
        (Answer::Yes, _) if is_blocked => format!(
            "{not_it}. It is installed, but this startup has an option that prevents making it \
             again: first see below. Then restart, {choose}, and run this check again."
        ),
        (Answer::Yes, _) => {
            format!("{not_it}. It is installed: restart, {choose}, then run this check again.")
        }
    })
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
fn explanation(analysis: &Analysis, check: &EacCheck, condition: &EacCondition) -> Vec<String> {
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
            found.iter().map(|o| contrary_option(o, check)).collect()
        }
        (EacState::Missing, subject) => vec![correction(analysis, check, subject)],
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
             it: first correct that, as said above, then run this check again."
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

fn correction(analysis: &Analysis, check: &EacCheck, subject: &EacSubject) -> String {
    match subject {
        EacSubject::SecureBoot { state } => match state {
            None => "This system did not start in UEFI mode, which Secure Boot needs.",
            Some(SecureBootState::Unsupported) => {
                "The firmware of this computer does not have Secure Boot."
            }
            Some(SecureBootState::SetupMode) => {
                "The firmware is in Setup Mode. Run pixodrome-cli apply: it prepares this computer, \
                 then says when to restore the factory keys in the firmware settings and to turn \
                 Secure Boot on. Not before: this computer could no longer start."
            }
            // Pixodrome does not ask about it until the computer has restarted, except to resume
            // what failed before Secure Boot is turned on.
            Some(SecureBootState::On | SecureBootState::Off)
                if analysis
                    .expected_restart
                    .as_ref()
                    .is_some_and(|expected| expected.is_wanted()) =>
            {
                "A restart is still expected: run pixodrome-cli apply, which proposes it as soon as \
                 it is safe. If it first asks about Secure Boot, answer c: it shows what must come \
                 before. After the restart, run this check again."
            }
            Some(SecureBootState::On | SecureBootState::Off) => {
                "Run pixodrome-cli apply and answer c when it asks about Secure Boot: Pixodrome \
                 shows what to prepare, then how to turn it on. If it is already on in the \
                 firmware, its checks are turned off after it: sudo mokutil --enable-validation \
                 turns them back on."
            }
            // Nor does it ask then.
            Some(SecureBootState::Undetermined) => {
                "Pixodrome could not read whether the firmware is in Setup Mode, so it cannot \
                 prepare this. Before you turn Secure Boot on in the firmware settings, start on \
                 the kernel of Fedora: Secure Boot refuses a kernel or a driver that no enrolled \
                 key signs."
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
            format!("{without_effect}The EAC entry is made with it.")
        }
        EacSubject::Lockdown => {
            "The EAC entry sets it, unless another startup option prevents it.".into()
        }
        EacSubject::KexecDisabled => {
            "The EAC entry is made with the startup option that disables it.".into()
        }
        EacSubject::Iommu {
            announced: Answer::Yes,
        } if check.startup == Startup::Complete => {
            "This computer has one, but it is not in use, even with the startup options of the EAC \
             entry. Look above for a contrary startup option, then in the firmware settings for \
             IOMMU, AMD-Vi or Intel VT-d."
                .into()
        }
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
        // This entry takes a kernel by its name.
        EacSubject::KernelSignature if check.startup == Startup::Complete => {
            "This startup has the options of the EAC entry, which starts the newest kernel whose \
             name is like those of Fedora. If you installed one from elsewhere, remove it."
                .into()
        }
        EacSubject::KernelSignature => {
            "The EAC entry starts the kernel of Fedora, which is.".into()
        }
        // They name what they found.
        EacSubject::ContraryOptions { .. } | EacSubject::ModuleSignatures { .. } => String::new(),
    }
}

fn contrary_option(contrary: &ContraryOption, check: &EacCheck) -> String {
    let option = &contrary.option;
    if contrary.blocks_entry {
        return blocking_option(contrary, check.entry_installed != Answer::No);
    }
    let without =
        format!("{option} contradicts what Epic asks for. The EAC entry is made without it");
    // Without root, what this entry has become cannot be read.
    match (check.entry_installed, check.startup) {
        (Answer::No, _) => format!("{without}."),
        (_, Startup::Other | Startup::Undetermined) => format!(
            "{without}. It can have received it since, for example from grubby, which changes \
             every entry: once on it, run this check again."
        ),
        (_, Startup::Complete | Startup::Incomplete) => {
            let (source, rest) = if contrary.from_tuned {
                ("the TuneD profile gives it", "take it out of this profile")
            } else {
                (
                    "it was added since, for example by grubby, which changes every entry, or by a \
                     TuneD profile",
                    "it comes from another setting of GRUB, which Pixodrome does not read",
                )
            };
            format!(
                "{without}. If this startup is that entry, {source}: {MAKE_ENTRY_AGAIN} makes the \
                 entry again without it, then restart on it. If {option} is still there, {rest}."
            )
        }
    }
}

/// What this option prevents, and what removing it allows and risks: the user decides. With
/// `is_made`, the EAC entry is there, or perhaps there: what removes the option can leave it
/// wrong, as grubby changes every entry, and only its hook puts it right.
pub fn blocking_option(contrary: &ContraryOption, is_made: bool) -> String {
    let ContraryOption {
        option,
        from_tuned,
        times,
        ..
    } = contrary;
    let (why, risk) = if option.starts_with("lsm=") {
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
    let remove = if *from_tuned {
        "A TuneD profile gives it. If you no longer need it, take it out of the profile that \
         \"tuned-adm active\" names, then apply this profile again with \"sudo tuned-adm profile\" \
         and its name."
            .into()
    } else {
        // This text only: another value can be right, such as intel_iommu=on. grubby removes
        // it once each time that it is named.
        let options = vec![option.as_str(); *times].join(" ");
        let quote = if *times > 1 { "'" } else { "" };
        format!(
            "If you no longer need it, {REMOVE_OPTIONS}{quote}{options}{quote} removes it from every \
             entry."
        )
    };
    if is_made {
        format!(
            "{option} contradicts what Epic asks for, and the EAC entry cannot be made again with \
             it{why} Pixodrome does not remove it. Without it, {risk}. {remove} After that, \
             {MAKE_ENTRY_AGAIN} makes the entry again: restart on it."
        )
    } else {
        format!(
            "{option} prevents the EAC entry{why} Pixodrome does not remove it. Without it, the \
             entry can be made, but {risk}. {remove}"
        )
    }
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
