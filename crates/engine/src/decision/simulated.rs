//! The simulated computer that these facts describe: what the checks of the catalogue answer there,
//! and what its files hold. The way back from `facts.rs`, for its tests and for those of the plan and of
//! the root helper.

#[path = "../../tests/fake_machine/mod.rs"]
mod fake_machine;

use super::proof;
use super::proof::computers::{Doubts, ORDINARY, SETUP_MODE, awaits_restart, is_setup};
use super::{
    Card, DefaultKernel, Driver, EacEntry, Entries, Facts, Firmware, InstalledCachyos,
    InstalledDriver, Keys, LocalKey, Module, OlderKernel, Processor, Series, Signed, Step,
    UniversalBlueKey,
};
use crate::role::LeftoverRole;
use crate::{
    Analysis, Answer, Catalogue, DRIVER_ELSEWHERE_CHECK, DRIVER_MODULE_CHECK,
    DRIVER_MODULE_KERNELS, DRIVER_SIGNATURE_CHECK, EXPECTED_RESTART, ExpectedRestart,
    FEDORA_SIGNATURE_CHECK, FORMER_KEY_KERNELS_CHECK, FORMER_LOCAL_KEY, FORMER_PERSONAL_KEY,
    KEPT_KERNEL_CHECK, KERNEL_IN_USE_CHECK, LOCAL_KEY, MOK_KERNELS_CHECK, Machine,
    OTHER_KERNELS_CHECK, UNFINISHED_DRIVER_CHECK, analyse, load_catalogue,
};
pub(super) use fake_machine::FakeMachine;
use fake_machine::{LOCAL_CERTIFICATE, LOCAL_KEY_CHECK, enrolled_local_key, unknown_mok};
use std::io::ErrorKind;
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};

/// The one of Pixodrome.
pub(super) static CATALOGUE: LazyLock<Catalogue> =
    LazyLock::new(|| load_catalogue(include_str!("../../../../modifications.toml")).unwrap());

const EFIVARS: &str = "/sys/firmware/efi/efivars";
const DB: &str = "db-d719b2cb-3d3a-4596-a3bc-dad00e67656f";
const MOK_LIST: &str = "MokListRT-605dab50-e046-4300-abb6-3dd810dd8b23";

/// The computers of the proof that an analysis can find exactly so. What it cannot tell is left to the
/// proof.
pub(super) fn every_computer(doubts: Doubts) -> impl Iterator<Item = Facts> {
    let all = proof::every_computer(doubts).into_iter();
    let completed = all.map(|facts| Facts {
        awaits_restart: expects_restart(&facts),
        older_kernel: match facts.firmware {
            Firmware::NoSecureBoot | Firmware::Off => OlderKernel::Possible,
            Firmware::On | Firmware::SetupMode { .. } | Firmware::Unknown => facts.older_kernel,
        },
        ..facts
    });
    completed.filter(can_be_found)
}

/// One computer in so many is enough to see each value of each fact next to those of the others: a
/// prime number. `PIXODROME_COMPUTERS=all` goes through all of them.
const ONE_IN: usize = 211;

/// Nothing is left to do to their driver: each test says what it adds.
pub(super) fn on_each_computer(prove: impl Fn(usize, &Facts) + Sync) {
    let all = every_computer(Doubts::None).chain(every_computer(Doubts::Some));
    let all = all.filter(|facts| facts.driver_to_complete == Answer::No);
    let is_complete = std::env::var("PIXODROME_COMPUTERS").is_ok_and(|asked| asked == "all");
    let one_in = if is_complete { 1 } else { ONE_IN };
    let all: Vec<_> = all.step_by(one_in).collect();
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let next = AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..cores {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(facts) = all.get(index) else {
                        break;
                    };
                    prove(index, facts);
                }
            });
        }
    });
}

pub(super) fn can_be_found(facts: &Facts) -> bool {
    let keys = &facts.keys;
    let is_checked = facts.firmware == Firmware::On || is_setup(facts);
    let has_shim = is_checked || facts.firmware == Firmware::Off;
    let is_other_known = keys.other != Answer::Undetermined;
    let are_keys_readable = match facts.firmware {
        // Nothing lists these keys there.
        Firmware::NoSecureBoot => {
            keys.local == LocalKey::Absent
                && keys.other == Answer::No
                && keys.personal == Answer::No
        }
        Firmware::Unknown => {
            keys.local == LocalKey::Unknown
                && !is_other_known
                && keys.personal == Answer::Undetermined
        }
        Firmware::Off | Firmware::On | Firmware::SetupMode { .. } => {
            let is_doubtful = matches!(keys.local, LocalKey::Unverified | LocalKey::Unknown);
            is_doubtful != is_other_known
        }
    };
    let module = match facts.driver {
        InstalledDriver::Ours { module, .. } | InstalledDriver::RpmFusion { module } => module,
        InstalledDriver::None | InstalledDriver::Unknown => Module::Missing,
    };
    let is_protected = matches!(
        facts.driver,
        InstalledDriver::Ours {
            driver: Driver::Protected(_),
            ..
        }
    );
    let signed = match facts.cachyos {
        InstalledCachyos::Ours { signed, .. } | InstalledCachyos::Other { signed } => Some(signed),
        InstalledCachyos::None | InstalledCachyos::Unknown => None,
    };
    are_keys_readable
        && match facts.driver_to_complete {
            Answer::No => true,
            // Its entry is for a card and a firmware that are known, and a module that lacks is another
            // fact. Only "Protected Games" looks for updates, and for who can read the keys.
            Answer::Yes | Answer::Undetermined => {
                module != Module::Missing
                    && facts.firmware != Firmware::Unknown
                    && !matches!(facts.card, Card::Unlisted | Card::Unknown)
                    && if is_protected {
                        keys.local != LocalKey::Unknown
                    } else {
                        facts.driver_to_complete == Answer::Yes
                    }
            }
        }
        // The factory keys come back, and erase it.
        && !(is_setup(facts) && keys.personal != Answer::No)
        // Only asked where Secure Boot checks what starts.
        && (is_checked || matches!(module, Module::Missing | Module::Unknown))
        && !(facts.firmware == Firmware::NoSecureBoot && is_protected)
        && (has_shim || keys.local != LocalKey::Enrolled)
        && match signed {
            None => true,
            Some(Signed::LocalKey) => {
                matches!(keys.local, LocalKey::Enrolled | LocalKey::Leaving)
            }
            Some(Signed::No) => keys.local != LocalKey::Leaving,
            // The one of before, or another one.
            Some(Signed::OtherMokKey) => match keys.local {
                LocalKey::Enrolled | LocalKey::Replaced | LocalKey::Unverified => true,
                LocalKey::Absent | LocalKey::Requested => keys.other == Answer::Yes,
                LocalKey::Leaving | LocalKey::Unknown => false,
            },
            Some(Signed::PersonalKey) => keys.personal != Answer::No,
            Some(Signed::Unknown) => {
                keys.personal != Answer::No || keys.local == LocalKey::Unknown
            }
        }
}

fn expects_restart(facts: &Facts) -> bool {
    awaits_restart(facts) || facts.default_kernel == DefaultKernel::FedoraSinceThisStart
}

/// With what else the analysis would find there.
pub(super) fn analysis(facts: &Facts) -> Analysis {
    let machine = machine(facts);
    let mut analysis = analyse(&machine).unwrap();
    analysis.check_states(&machine, &CATALOGUE);
    analysis
}

pub(super) fn machine(facts: &Facts) -> FakeMachine {
    let entries = Entries::new(&CATALOGUE).unwrap();
    let check = |step| entries.get(step).check.as_deref().unwrap();
    let leftover = |role| entries.leftover(role).check.as_str();
    let mut machine = FakeMachine::fedora("45", "GNOME")
        .dir("/sys/firmware/acpi/tables", &[])
        .other_commands(1);
    machine = with_hardware(machine, facts);
    machine = with_firmware(machine, facts);

    let keys = &facts.keys;
    let key = check(Step::EnrolUniversalBlueKey);
    machine = match keys.universal_blue {
        UniversalBlueKey::Absent | UniversalBlueKey::Requested => machine.command(key, 1, ""),
        UniversalBlueKey::Enrolled => machine.command(key, 0, ""),
        UniversalBlueKey::Unknown => machine.command(key, 126, ""),
    };

    let module = match facts.driver {
        InstalledDriver::None => None,
        InstalledDriver::Unknown => {
            machine = machine.command(leftover(LeftoverRole::OtherDriver), 126, "");
            None
        }
        InstalledDriver::RpmFusion { module } => {
            machine = machine.command(leftover(LeftoverRole::OtherDriver), 0, "");
            Some(module)
        }
        InstalledDriver::Ours { driver, module } => {
            let entry = entries.get(Step::InstallDriver(driver));
            // Its check also looks at the module, except for the driver that comes with its kernel.
            let is_to_do = module == Module::Missing || facts.driver_to_complete == Answer::Yes;
            let code = match facts.driver_to_complete {
                Answer::No => 0,
                Answer::Yes => 10,
                Answer::Undetermined => 11,
            };
            machine = match &entry.check_in_place {
                Some(in_place) if is_to_do => machine.command(in_place, 0, ""),
                Some(_) | None => machine.command(check(Step::InstallDriver(driver)), code, ""),
            };
            // The firmware also takes the former key, that a CachyOS kernel does not.
            let code = match module {
                Module::Accepted | Module::RefusedByThisKernel => 0,
                Module::Refused | Module::NotYetUsed | Module::Missing => 1,
                Module::Unknown => 126,
            };
            if let Some(signer) = &entry.check_signer {
                machine = machine.command(signer, code, "");
            }
            Some(module)
        }
    };
    machine = match module {
        None | Some(Module::Unknown) => machine,
        Some(Module::Accepted) => machine.command(DRIVER_SIGNATURE_CHECK, 0, ""),
        Some(Module::Refused) => machine.command(DRIVER_SIGNATURE_CHECK, 1, ""),
        Some(Module::RefusedByThisKernel) => machine
            .command(DRIVER_SIGNATURE_CHECK, 1, "")
            .command(DRIVER_ELSEWHERE_CHECK, 0, ""),
        Some(Module::NotYetUsed) => machine.command(DRIVER_SIGNATURE_CHECK, 10, ""),
        Some(Module::Missing) => {
            machine
                .command(DRIVER_MODULE_CHECK, 1, "")
                .command(DRIVER_MODULE_KERNELS, 0, "")
        }
    };

    let signed = match facts.cachyos {
        InstalledCachyos::None => None,
        InstalledCachyos::Unknown => {
            machine = machine.command(leftover(LeftoverRole::OtherCachyos), 126, "");
            None
        }
        InstalledCachyos::Other { signed } => {
            machine = machine.command(leftover(LeftoverRole::OtherCachyos), 0, "");
            Some(signed)
        }
        InstalledCachyos::Ours { variant, signed } => {
            machine = machine.command(check(Step::InstallCachyos(variant)), 0, "");
            Some(signed)
        }
    };
    if let Some(signed) = signed {
        if !facts.has_no_kernel_to_sign {
            machine = machine.dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.fc45.x86_64"]);
        }
        machine = match signed {
            Signed::No => machine,
            Signed::LocalKey => machine.command(check(Step::SignCachyos), 0, ""),
            Signed::OtherMokKey => machine.command(MOK_KERNELS_CHECK, 0, ""),
            Signed::PersonalKey => machine.command(FORMER_KEY_KERNELS_CHECK, 0, ""),
            Signed::Unknown => machine.command(FORMER_KEY_KERNELS_CHECK, 126, "").command(
                MOK_KERNELS_CHECK,
                126,
                "",
            ),
        };
    }

    machine = match facts.default_kernel {
        DefaultKernel::Fedora | DefaultKernel::FedoraSinceThisStart => {
            machine.command(check(Step::FedoraByDefault), 0, "")
        }
        DefaultKernel::Cachyos => machine.command(check(Step::CachyosByDefault), 0, ""),
        DefaultKernel::Unknown => machine,
    };
    machine = match facts.older_kernel {
        OlderKernel::Kept => {
            machine.printing_command(KEPT_KERNEL_CHECK, "7.3.8-300 7.4.1-300 580.196.11")
        }
        OlderKernel::Possible => machine,
        OlderKernel::NotPossible => machine.command(FEDORA_SIGNATURE_CHECK, 1, ""),
        OlderKernel::LastUnfinished => machine.printing_command(
            UNFINISHED_DRIVER_CHECK,
            "7.4.1-300 7.3.8-300 cut-short /tmp 2988441600 3145728000 -",
        ),
    };
    if facts.eac_entry == EacEntry::Installed {
        machine = machine.command(check(Step::AddEacEntry), 0, "");
    }
    machine = match facts.menu_follows_default {
        Answer::Yes => machine,
        Answer::No => machine.file("/etc/default/grub", "GRUB_DEFAULT=0\n"),
        Answer::Undetermined => {
            machine.unreadable("/etc/default/grub", ErrorKind::PermissionDenied)
        }
    };
    with_expected_restart(machine, facts, &entries)
}

fn with_hardware(machine: FakeMachine, facts: &Facts) -> FakeMachine {
    const V2: &str = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3";
    const V3: &str = "abm avx avx2 bmi1 bmi2 f16c fma movbe xsave";
    let machine = match facts.processor {
        Processor::BelowV2 => machine.file("/proc/cpuinfo", "flags : pni\n"),
        Processor::V2 => machine.file("/proc/cpuinfo", &format!("flags : {V2}\n")),
        Processor::V3 => machine.file("/proc/cpuinfo", &format!("flags : {V2} {V3}\n")),
        Processor::Unknown => machine,
    };
    let card = |vendor, device| (vendor, device, "0x030000");
    let (current, legacy) = (card("0x10de", "0x2b85"), card("0x10de", "0x1b81"));
    let machine = match facts.card {
        Card::NotNvidia => machine.pci(&[card("0x1002", "0x744c")]),
        Card::TooOld => machine.pci(&[card("0x10de", "0x1184")]),
        Card::Nvidia(Series::Current) => machine.pci(&[current]),
        Card::Nvidia(Series::Legacy580) => machine.pci(&[legacy]),
        Card::TwoSeries => machine.pci(&[current, legacy]),
        Card::Unlisted => machine.pci(&[card("0x10de", "0xffff")]),
        Card::Unknown => machine,
    };
    let machine = machine
        .dir("/sys/class/tpm", &["tpm0"])
        .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n");
    match facts.eac_entry {
        EacEntry::Installed | EacEntry::Possible => machine.dir("/sys/class/iommu", &["ivhd0"]),
        EacEntry::NotPossible => machine
            .dir("/sys/class/iommu", &[])
            .dir("/sys/class/tpm", &[]),
        EacEntry::Unknown => machine
            .unreadable_dir("/sys/class/iommu", ErrorKind::PermissionDenied)
            .unreadable_dir("/sys/firmware/acpi/tables", ErrorKind::PermissionDenied),
    }
}

fn with_firmware(machine: FakeMachine, facts: &Facts) -> FakeMachine {
    let keys = &facts.keys;
    let mut list = Vec::new();
    let is_enrolled = matches!(
        keys.local,
        LocalKey::Enrolled | LocalKey::Replaced | LocalKey::Leaving
    );
    if is_enrolled {
        list.extend(enrolled_local_key());
    }
    if keys.other == Answer::Yes || keys.local == LocalKey::Unverified {
        list.extend(unknown_mok());
    }
    let list = (!list.is_empty()).then_some(&list[..]);
    let mut machine = match facts.firmware {
        Firmware::NoSecureBoot => {
            return machine
                .without_secure_boot()
                .unreadable_dir("/sys/firmware/efi/mok-variables", ErrorKind::NotFound);
        }
        Firmware::Unknown => return machine,
        Firmware::Off => machine.secure_boot(false, list),
        Firmware::On => machine.secure_boot(true, list),
        Firmware::SetupMode {
            accepts_kernel_in_use,
        } => {
            let code = i32::from(accepts_kernel_in_use != Answer::Yes);
            let others = match facts.accepts_other_kernels {
                Answer::Yes => 0,
                Answer::No => 1,
                Answer::Undetermined => 126,
            };
            machine
                .setup_mode(list)
                .command(KERNEL_IN_USE_CHECK, code, "")
                .command(OTHER_KERNELS_CHECK, others, "")
        }
    };
    machine = match keys.local {
        // Its certificate is known, and the keys that are enrolled are not this one.
        LocalKey::Absent | LocalKey::Requested => machine
            .bytes(LOCAL_KEY, LOCAL_CERTIFICATE)
            .command(LOCAL_KEY_CHECK, 1, ""),
        LocalKey::Enrolled => machine.local_key(),
        LocalKey::Replaced => machine
            .bytes(LOCAL_KEY, b"the one that akmods made since then")
            .bytes(FORMER_LOCAL_KEY, LOCAL_CERTIFICATE)
            .command(LOCAL_KEY_CHECK, 1, ""),
        LocalKey::Leaving => machine.local_key().local_key_to_delete(false),
        LocalKey::Unverified => machine,
        LocalKey::Unknown => {
            let list = format!("{EFIVARS}/{MOK_LIST}");
            machine
                .with_name(EFIVARS, MOK_LIST)
                .unreadable(&list, ErrorKind::PermissionDenied)
        }
    };
    match keys.personal {
        Answer::No => machine,
        Answer::Yes => {
            let leftovers = &CATALOGUE.leftovers;
            let leftover = leftovers.iter().find(|l| l.id == FORMER_PERSONAL_KEY);
            let check = &leftover.unwrap().check;
            machine.personal_key().command(check, 0, "")
        }
        Answer::Undetermined => machine
            .with_name(EFIVARS, DB)
            .unreadable(&format!("{EFIVARS}/{DB}"), ErrorKind::PermissionDenied),
    }
}

/// What an earlier application left to the next start.
fn with_expected_restart(machine: FakeMachine, facts: &Facts, entries: &Entries) -> FakeMachine {
    let mut steps = Vec::new();
    if facts.keys.universal_blue == UniversalBlueKey::Requested {
        steps.push(Step::EnrolUniversalBlueKey);
    }
    if facts.keys.local == LocalKey::Requested {
        steps.push(Step::EnrolLocalKey);
    }
    if facts.default_kernel == DefaultKernel::FedoraSinceThisStart {
        steps.push(Step::FedoraByDefault);
    }
    if facts.keys.local == LocalKey::Leaving {
        steps.push(Step::RemoveLocalKey);
    }
    let mut modifications: Vec<_> = steps
        .into_iter()
        .map(|step| entries.get(step).id.clone())
        .collect();
    if facts.awaits_restart && modifications.is_empty() {
        modifications.push("something else".into());
    }
    if modifications.is_empty() {
        return machine;
    }
    let expected = ExpectedRestart {
        modifications,
        ..ExpectedRestart::default()
    };
    machine.file(EXPECTED_RESTART, &serde_json::to_string(&expected).unwrap())
}

/// One computer in so many is enough to see each value of each fact next to those of the others.
#[test]
fn the_conversion_finds_every_computer() {
    let entries = Entries::new(&CATALOGUE).unwrap();
    for facts in every_computer(Doubts::Some).step_by(199) {
        let found = Facts::new(&entries, &analysis(&facts));
        assert_eq!(found, facts);
    }
}

/// Everyone can change the copy of the certificate that root left: root reads its own.
#[test]
fn root_finds_out_by_itself_which_key_is_enrolled() {
    let entries = Entries::new(&CATALOGUE).unwrap();
    let facts = Facts {
        keys: Keys {
            local: LocalKey::Enrolled,
            ..ORDINARY.keys
        },
        ..ORDINARY
    };
    let machine = machine(&facts);
    let key_check = entries.get(Step::EnrolLocalKey).check.as_deref().unwrap();
    let as_root = |code| {
        machine.change_command(key_check, code, "");
        let mut analysis = analyse(&machine).unwrap();
        let run = |script: &str, limit| machine.run(script, limit);
        analysis.check_decision_states(&CATALOGUE, &run);
        Facts::new(&entries, &analysis)
    };
    assert_eq!(as_root(0), facts);
    assert_eq!(as_root(1).keys.local, LocalKey::Replaced);
    assert_eq!(as_root(126).keys.local, LocalKey::Unknown);
}

/// The facts that the proof does not make vary.
#[test]
fn the_conversion_finds_the_other_facts() {
    let entries = Entries::new(&CATALOGUE).unwrap();
    let found = |facts: Facts| assert_eq!(Facts::new(&entries, &analysis(&facts)), facts);
    for processor in [
        Processor::BelowV2,
        Processor::V2,
        Processor::V3,
        Processor::Unknown,
    ] {
        found(Facts {
            processor,
            ..ORDINARY
        });
    }
    for older_kernel in [
        OlderKernel::Kept,
        OlderKernel::Possible,
        OlderKernel::LastUnfinished,
    ] {
        found(Facts {
            older_kernel,
            ..ORDINARY
        });
    }
    for eac_entry in [
        EacEntry::Installed,
        EacEntry::NotPossible,
        EacEntry::Unknown,
    ] {
        found(Facts {
            eac_entry,
            ..ORDINARY
        });
    }
    for menu_follows_default in [Answer::No, Answer::Undetermined] {
        found(Facts {
            menu_follows_default,
            ..ORDINARY
        });
    }
    for accepts_kernel_in_use in [Answer::Yes, Answer::No] {
        found(Facts {
            firmware: Firmware::SetupMode {
                accepts_kernel_in_use,
            },
            ..ORDINARY
        });
    }
    for accepts_other_kernels in [Answer::No, Answer::Undetermined] {
        found(Facts {
            firmware: SETUP_MODE,
            accepts_other_kernels,
            ..ORDINARY
        });
    }
    found(Facts {
        awaits_restart: true,
        ..ORDINARY
    });
}
