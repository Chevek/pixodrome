//! The EAC check: what the startup in progress has of the known conditions of Easy
//! Anti-Cheat v2. It only reads the machine, and never promises that a game starts.
//! Sources: `documentations/recherche-eac-v2.md`.

mod signatures;

use std::io::ErrorKind;

use serde::Serialize;

use crate::detections::{active_iommu, names_in};
use crate::secure_boot::state_of_secure_boot;
use crate::{Analysis, Answer, Detection, Machine, SecureBootState};

pub use signatures::{FaultyModule, ModuleSignature};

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
/// Where TuneD keeps the startup options of its profile. The usual entries only name a
/// variable of GRUB, and only root can read those entries.
const TUNED: &str = "/etc/tuned/bootcmdline";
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

/// The modules of the driver of NVIDIA. One of Fedora has a name that starts the same.
const NVIDIA_MODULES: [&str; 5] = [
    "nvidia",
    "nvidia_drm",
    "nvidia_modeset",
    "nvidia_peermem",
    "nvidia_uvm",
];

/// The result for the startup in progress.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EacCheck {
    pub startup: Startup,
    /// Whether Pixodrome has made the EAC entry on this computer.
    pub entry_installed: Answer,
    /// Whether the firmware has the personal key. Only a remark: Epic refuses the keys
    /// that the user creates, but whether having one is enough is not known.
    pub personal_key: Answer,
    /// In the order of display.
    pub conditions: Vec<EacCondition>,
}

/// Whether this startup can be the EAC entry. Nothing names the entry in use: only its
/// options tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Startup {
    /// It has every option that Epic asks for.
    Complete,
    /// It has some of them only: another entry, or the EAC entry once something, such as
    /// grubby, took options out of it.
    Incomplete,
    /// It has none of those of the EAC entry.
    Other,
    Undetermined,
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
    /// It could not be read. Never a no.
    Undetermined,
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
    ModuleSignatures {
        faulty: Vec<FaultyModule>,
        /// The modification that replaces those of the driver of NVIDIA by signed ones.
        modification: Option<&'static str>,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContraryOption {
    /// As this startup has it.
    pub option: String,
    /// The EAC entry is not made while the usual startup has it. It leaves out the others.
    pub blocks_entry: bool,
    /// The TuneD profile gives it: grubby cannot remove it.
    pub from_tuned: bool,
    /// How many times it is there.
    pub times: usize,
}

impl EacCheck {
    /// A single missing condition prevails over the undetermined ones.
    pub fn overall(&self) -> Answer {
        let has = |is: fn(&EacState) -> bool| self.conditions.iter().any(|c| is(&c.state));
        if has(|state| *state == EacState::Missing) {
            Answer::No
        } else if has(|state| *state == EacState::Undetermined) {
            Answer::Undetermined
        } else {
            Answer::Yes
        }
    }
}

impl FaultyModule {
    /// Whether it is a part of the driver of NVIDIA.
    pub fn is_of_nvidia(&self) -> bool {
        NVIDIA_MODULES.contains(&self.name.as_str())
    }
}

impl From<Answer> for EacState {
    fn from(is_met: Answer) -> Self {
        match is_met {
            Answer::Yes => Self::Met,
            Answer::No => Self::Missing,
            Answer::Undetermined => Self::Undetermined,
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

    // The detection counts the Setup Mode as on, for what the plan has to prepare.
    let secure_boot = state_of_secure_boot(analysis);
    let is_secure_boot_on = match secure_boot {
        Some(SecureBootState::SetupMode) => Answer::No,
        _ => analysis.detection(Detection::SecureBoot),
    };
    let mut conditions = vec![
        condition(
            EacSubject::SecureBoot { state: secure_boot },
            is_secure_boot_on,
        ),
        condition(
            EacSubject::MokKeys,
            not(analysis.detection(Detection::UnknownMok)),
        ),
        condition(EacSubject::KernelSignature, signatures::kernel(machine)),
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
    let found = options.map(|options| contrary_options(&with_source(machine, options)));
    let has_none = known(found.as_ref().map(Vec::is_empty));
    let found = found.unwrap_or_default();
    let (state, faulty) = signatures::modules(machine);
    let modules = EacCondition {
        subject: EacSubject::ModuleSignatures {
            modification: signed_driver(analysis, &faulty),
            faulty,
        },
        state,
    };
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
        modules,
    ]);
    EacCheck {
        startup: options.map_or(Startup::Undetermined, startup),
        entry_installed: entry_installed(machine),
        personal_key: analysis.detection(Detection::PersonalKey),
        conditions,
    }
}

fn startup(options: &[&str]) -> Startup {
    let has = |argument: &&str| options.contains(argument);
    if ARGUMENTS.iter().all(has) {
        Startup::Complete
    } else if ARGUMENTS.iter().any(has) {
        Startup::Incomplete
    } else {
        Startup::Other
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

/// "Protected Games" for the card, if the driver of NVIDIA is at fault.
fn signed_driver(analysis: &Analysis, faulty: &[FaultyModule]) -> Option<&'static str> {
    let is_refused = |module: &FaultyModule| {
        module.signature != ModuleSignature::Unreadable && module.is_of_nvidia()
    };
    let has = |card| analysis.detection(card) == Answer::Yes;
    if !faulty.iter().any(is_refused) {
        None
    } else if has(Detection::GpuNvidiaCurrent) {
        Some("nvidia-signed")
    } else if has(Detection::GpuNvidia580xx) {
        Some("nvidia-signed-580xx")
    } else {
        None
    }
}

/// The startup options that prevented the EAC entry the last time that its hook looked.
pub(crate) fn blocking_options(machine: &dyn Machine) -> Vec<ContraryOption> {
    let reason = machine.read_file(ENTRY_BLOCKED).unwrap_or_default();
    let options = reason.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        let option = words.next()?;
        Some((option, words.next() == Some("tuned")))
    });
    let mut contrary = contrary_options(&Vec::from_iter(options));
    contrary.retain(|contrary| contrary.blocks_entry);
    contrary
}

/// Each of these options, and whether the TuneD profile gives it. One that is there more
/// often than TuneD gives it has another source too.
fn with_source<'o>(machine: &dyn Machine, options: &[&'o str]) -> Vec<(&'o str, bool)> {
    let file = machine.read_file(TUNED).unwrap_or_default();
    let value = file
        .lines()
        .rev()
        .find_map(|line| line.strip_prefix("TUNED_BOOT_CMDLINE="));
    let value = value.unwrap_or_default().trim();
    let value = value.strip_prefix('"').unwrap_or(value);
    let value = value.strip_suffix('"').unwrap_or(value);
    let mut given: Vec<_> = value.split_whitespace().collect();
    let source = options.iter().map(|option| {
        let at = given.iter().position(|given| given == option);
        (*option, at.map(|at| given.swap_remove(at)).is_some())
    });
    source.collect()
}

fn is_amd(machine: &dyn Machine) -> bool {
    let cpuinfo = machine.read_file(CPUINFO).unwrap_or_default();
    let mut fields = cpuinfo.lines().filter_map(|line| line.split_once(':'));
    fields.any(|(key, value)| key.trim() == "vendor_id" && value.trim() == "AuthenticAMD")
}

/// The options that contradict those of Epic, in the order of the startup, each once for
/// each source. The hook of the EAC entry has the same lists.
fn contrary_options(options: &[(&str, bool)]) -> Vec<ContraryOption> {
    // The kernel only follows the last list.
    let last_lsm = options.iter().rfind(|(o, _)| o.starts_with("lsm="));
    let mut found: Vec<ContraryOption> = Vec::new();
    for (option, from_tuned) in options {
        let Some((name, value)) = option.split_once('=') else {
            continue;
        };
        // The kernel accepts several values, separated by commas.
        let has = |wanted| value.split(',').any(|value| value == wanted);
        let blocks_entry = match name {
            "iommu" | "amd_iommu" | "intel_iommu" if has("off") => true,
            "lsm" if last_lsm.is_some_and(|(last, _)| last == option) && !has("bpf") => true,
            "iommu" if has("pt") => false,
            "iommu.passthrough" if value == "1" => false,
            "lockdown" if value == "confidentiality" => false,
            _ => continue,
        };
        let same = |c: &&mut ContraryOption| c.option == *option && c.from_tuned == *from_tuned;
        match found.iter_mut().find(same) {
            Some(contrary) => contrary.times += 1,
            None => found.push(ContraryOption {
                option: (*option).into(),
                blocks_entry,
                from_tuned: *from_tuned,
                times: 1,
            }),
        }
    }
    found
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
