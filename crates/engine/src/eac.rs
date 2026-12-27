//! The EAC check: what the startup in progress has of the known conditions of Easy
//! Anti-Cheat v2. It only reads the machine, and never promises that a game starts.
//! Sources: `documentations/recherche-eac-v2.md`.

use std::io::ErrorKind;

use crate::detections::{active_iommu, names_in};
use crate::secure_boot::state_of_secure_boot;
use crate::{Analysis, Answer, Detection, Machine, SecureBootState};

const CMDLINE: &str = "/proc/cmdline";
const CPUINFO: &str = "/proc/cpuinfo";
const KEXEC_DISABLED: &str = "/proc/sys/kernel/kexec_load_disabled";
const LOCKDOWN: &str = "/sys/kernel/security/lockdown";
const ACTIVE_LSM: &str = "/sys/kernel/security/lsm";
const TPM: &str = "/sys/class/tpm";
/// Only root can list the boot entries: the hook of the EAC entry leaves this file.
const ENTRY_WITNESS: &str = "/var/lib/pixodrome/eac-boot-entry";
/// The hook leaves this one, for everyone too, when startup options prevent the entry.
const ENTRY_BLOCKED: &str = "/var/lib/pixodrome/eac-boot-entry-blocked";
/// The modification that makes the EAC entry.
pub(crate) const EAC_ENTRY: &str = "eac-boot-entry";

/// Has no effect without an Intel processor, but the guide of Epic asks for it on every
/// computer.
const INTEL_IOMMU: &str = "intel_iommu=on";
/// The options of the guide of Epic for Fedora, whose exact text is looked for.
const ARGUMENTS: [&str; 4] = [
    "lockdown=integrity",
    "iommu.passthrough=0",
    INTEL_IOMMU,
    "sysctl.kernel.kexec_load_disabled=1",
];

/// The result for the startup in progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EacCheck {
    /// Whether Pixodrome has made the EAC entry on this computer.
    pub entry_installed: Answer,
    /// In the order of display.
    pub conditions: Vec<EacCondition>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EacCondition {
    pub subject: EacSubject,
    pub state: EacState,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EacState {
    Met,
    Missing,
    /// Never a no.
    Undetermined(EacUnknown),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EacUnknown {
    Unreadable,
    /// Pixodrome does not look at it yet.
    NotChecked,
}

/// What a condition is about, with what helps to correct it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EacSubject {
    /// On, outside Setup Mode. Without UEFI, there is no state.
    SecureBoot {
        state: Option<SecureBootState>,
    },
    /// Every MOK key is a recognised key.
    MokKeys,
    /// A recognised key signed the kernel in progress.
    KernelSignature,
    Tpm2,
    /// The firmware wrote in the TPM what it started.
    MeasuredBoot,
    /// This startup has this option.
    Argument {
        argument: &'static str,
        /// On this machine. Epic asks for it all the same.
        without_effect: bool,
    },
    /// This startup has none of the options that contradict the others.
    ContraryOptions {
        found: Vec<ContraryOption>,
    },
    /// In force at the level *integrity*.
    Lockdown,
    KexecDisabled,
    /// One is in use, whatever the mode of its groups: the driver of AMD chooses the mode
    /// `identity` itself for some graphics cards.
    Iommu {
        /// By the firmware, even if it is not in use.
        announced: Answer,
    },
    BpfLsm,
    /// A recognised key signed every loaded module.
    ModuleSignatures,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContraryOption {
    /// As this startup has it.
    pub option: String,
    /// The EAC entry is not made while the usual startup has it. It leaves out the others.
    pub blocks_entry: bool,
}

impl EacCheck {
    /// A single missing condition prevails over the undetermined ones.
    pub fn overall(&self) -> Answer {
        let has = |is: fn(&EacState) -> bool| self.conditions.iter().any(|c| is(&c.state));
        if has(|state| *state == EacState::Missing) {
            Answer::No
        } else if has(|state| matches!(state, EacState::Undetermined(_))) {
            Answer::Undetermined
        } else {
            Answer::Yes
        }
    }

    /// Whether this startup is not the EAC entry, as an option of Epic is missing.
    pub fn is_other_startup(&self) -> bool {
        self.conditions.iter().any(|condition| {
            matches!(condition.subject, EacSubject::Argument { .. })
                && condition.state == EacState::Missing
        })
    }
}

impl From<Answer> for EacState {
    fn from(is_met: Answer) -> Self {
        match is_met {
            Answer::Yes => Self::Met,
            Answer::No => Self::Missing,
            Answer::Undetermined => Self::Undetermined(EacUnknown::Unreadable),
        }
    }
}

/// Runs the EAC check, on the machine of this analysis.
pub fn check_eac(machine: &dyn Machine, analysis: &Analysis) -> EacCheck {
    let cmdline = machine.read_file(CMDLINE).ok();
    let options: Option<Vec<_>> = cmdline.as_deref().map(|c| c.split_whitespace().collect());
    let options = options.as_deref();
    let condition = |subject, is_met: Answer| EacCondition {
        subject,
        state: is_met.into(),
    };
    let not_checked = |subject| EacCondition {
        subject,
        state: EacState::Undetermined(EacUnknown::NotChecked),
    };

    let mut conditions = vec![
        condition(
            EacSubject::SecureBoot {
                state: state_of_secure_boot(analysis),
            },
            analysis.detection(Detection::SecureBoot),
        ),
        condition(
            EacSubject::MokKeys,
            not(analysis.detection(Detection::UnknownMok)),
        ),
        not_checked(EacSubject::KernelSignature),
        condition(EacSubject::Tpm2, analysis.detection(Detection::Tpm2)),
        condition(EacSubject::MeasuredBoot, measured_boot(machine)),
    ];
    let is_amd = is_amd(machine);
    conditions.extend(ARGUMENTS.map(|argument| {
        let subject = EacSubject::Argument {
            argument,
            without_effect: argument == INTEL_IOMMU && is_amd,
        };
        condition(subject, known(options.map(|o| o.contains(&argument))))
    }));
    let found = options.map(contrary_options);
    let has_none = known(found.as_ref().map(Vec::is_empty));
    let found = found.unwrap_or_default();
    conditions.extend([
        condition(EacSubject::ContraryOptions { found }, has_none),
        condition(EacSubject::Lockdown, lockdown(machine)),
        condition(EacSubject::KexecDisabled, kexec_disabled(machine)),
        condition(
            EacSubject::Iommu {
                announced: analysis.detection(Detection::Iommu),
            },
            active_iommu(machine),
        ),
        condition(EacSubject::BpfLsm, bpf_lsm(machine)),
        not_checked(EacSubject::ModuleSignatures),
    ]);
    EacCheck {
        entry_installed: entry_installed(machine),
        conditions,
    }
}

fn known(answer: Option<bool>) -> Answer {
    answer.map_or(Answer::Undetermined, Answer::from)
}

fn not(answer: Answer) -> Answer {
    match answer {
        Answer::Yes => Answer::No,
        Answer::No => Answer::Yes,
        Answer::Undetermined => Answer::Undetermined,
    }
}

fn entry_installed(machine: &dyn Machine) -> Answer {
    match machine.read_file(ENTRY_WITNESS) {
        Ok(_) => Answer::Yes,
        Err(error) if error.kind() == ErrorKind::NotFound => Answer::No,
        Err(_) => Answer::Undetermined,
    }
}

/// The startup options that prevented the EAC entry the last time that its hook looked.
pub(crate) fn blocking_options(machine: &dyn Machine) -> Vec<String> {
    let reason = machine.read_file(ENTRY_BLOCKED).unwrap_or_default();
    let options: Vec<_> = reason.split_whitespace().collect();
    let contrary = contrary_options(&options).into_iter();
    let blocking = contrary.filter(|contrary| contrary.blocks_entry);
    blocking.map(|contrary| contrary.option).collect()
}

fn is_amd(machine: &dyn Machine) -> bool {
    let cpuinfo = machine.read_file(CPUINFO).unwrap_or_default();
    let mut fields = cpuinfo.lines().filter_map(|line| line.split_once(':'));
    fields.any(|(key, value)| key.trim() == "vendor_id" && value.trim() == "AuthenticAMD")
}

/// The options that contradict those of Epic, in the order of the startup. The hook of the
/// EAC entry has the same lists.
fn contrary_options(options: &[&str]) -> Vec<ContraryOption> {
    // The kernel only follows the last list.
    let last_lsm = options.iter().rposition(|o| o.starts_with("lsm="));
    let contrary = options.iter().enumerate().filter_map(|(at, option)| {
        let (name, value) = option.split_once('=')?;
        // The kernel accepts several values, separated by commas.
        let has = |wanted| value.split(',').any(|value| value == wanted);
        let blocks_entry = match name {
            "iommu" | "amd_iommu" | "intel_iommu" if has("off") => true,
            "lsm" if Some(at) == last_lsm && !has("bpf") => true,
            "iommu" if has("pt") => false,
            "iommu.passthrough" if value == "1" => false,
            "lockdown" if value == "confidentiality" => false,
            _ => return None,
        };
        Some(ContraryOption {
            option: (*option).into(),
            blocks_entry,
        })
    });
    contrary.collect()
}

/// Whether the PCR 7 of a TPM, which receives the state of Secure Boot, is not zero.
fn measured_boot(machine: &dyn Machine) -> Answer {
    let Some(chips) = names_in(machine, TPM) else {
        return Answer::Undetermined;
    };
    let mut answer = Answer::No;
    for chip in chips {
        // One directory for each algorithm that the TPM uses.
        let names = names_in(machine, &format!("{TPM}/{chip}")).unwrap_or_default();
        let banks: Vec<_> = names.iter().filter(|n| n.starts_with("pcr-")).collect();
        if banks.is_empty() {
            answer = Answer::Undetermined;
        }
        for bank in banks {
            let register = machine.read_file(&format!("{TPM}/{chip}/{bank}/7"));
            match register.as_deref().map(str::trim) {
                Ok("") | Err(_) => answer = Answer::Undetermined,
                Ok(value) if value.bytes().all(|digit| digit == b'0') => {}
                Ok(_) => return Answer::Yes,
            }
        }
    }
    answer
}

/// The kernel puts the level in force between brackets.
fn lockdown(machine: &dyn Machine) -> Answer {
    let levels = machine.read_file(LOCKDOWN).ok();
    let levels = levels.filter(|levels| levels.contains('['));
    known(levels.map(|levels| levels.contains("[integrity]")))
}

fn kexec_disabled(machine: &dyn Machine) -> Answer {
    match machine.read_file(KEXEC_DISABLED).as_deref().map(str::trim) {
        Ok("1") => Answer::Yes,
        Ok("0") => Answer::No,
        _ => Answer::Undetermined,
    }
}

fn bpf_lsm(machine: &dyn Machine) -> Answer {
    let active = machine.read_file(ACTIVE_LSM).ok();
    let active = active.filter(|active| !active.trim().is_empty());
    known(active.map(|active| active.trim().split(',').any(|name| name == "bpf")))
}
