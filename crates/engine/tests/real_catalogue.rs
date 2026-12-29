//! The plan of the real catalogue on the delicate machines of the spec.

mod fake_machine;

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use fake_machine::{
    FakeMachine, LOCAL_CERTIFICATE, LOCAL_KEY_CHECK, enrolled_local_key, unknown_mok,
};
use pixodrome_engine::NotReadyReason::{Incompatible, OtherKey, ToDo};
use pixodrome_engine::{
    ActionKind, Analysis, Answer, Catalogue, ChoiceError, Choices, DRIVER_MODULE_CHECK,
    DRIVER_MODULE_KERNELS, DRIVER_SIGNATURE_CHECK, Detection, EXPECTED_RESTART, ExcludedReason,
    FORMER_LOCAL_KEY, FORMER_PERSONAL_KEY, FedoraDefault, KernelRefusal, LOCAL_KEY,
    LeftInPlaceReason, LeftoverOutcome, Machine, NotReady, NotReadyReason, Objection, Obstacle,
    Plan, REBUILD_DRIVER, RefusedKernels, RetainedReason, SecureBootEffect, SecureBootState, State,
    UndeterminedReason, Usage, Warning, WayOut, analyse, compute_plan, load_catalogue, objections,
    precautions,
};

const V2_FLAGS: &str = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3";
const V3_FLAGS: &str = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 \
    abm avx avx2 bmi1 bmi2 f16c fma movbe xsave";

const RADEON_RX_7900: &str = "0x744c";
const RTX_5090: &str = "0x2b85";
const GTX_1070: &str = "0x1b81";
/// In no list: more recent than them.
const UNKNOWN_NVIDIA: &str = "0xffff";

/// A machine with TPM 2.0, IOMMU and no modification applied.
fn machine(card: &str, flags: &str, secure_boot: bool) -> FakeMachine {
    let vendor = if card == RADEON_RX_7900 {
        "0x1002"
    } else {
        "0x10de"
    };
    FakeMachine::fedora("45", "GNOME")
        .pci(&[(vendor, card, "0x030000")])
        .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
        .secure_boot(secure_boot, None)
        .dir("/sys/class/tpm", &["tpm0"])
        .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
        .dir("/sys/class/iommu", &["ivhd0"])
        .other_commands(1)
}

fn catalogue() -> Catalogue {
    load_catalogue(include_str!("../../../modifications.toml")).unwrap()
}

fn analysis(machine: &FakeMachine, catalogue: &Catalogue) -> Analysis {
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, catalogue);
    analysis
}

fn plan_with<'a>(
    catalogue: &'a Catalogue,
    machine: &FakeMachine,
    added: &[&str],
    refused: &[&str],
) -> Plan<'a> {
    let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    let choices = Choices {
        added: owned(added),
        refused: owned(refused),
    };
    let mut plan = compute_plan(catalogue, &analysis(machine, catalogue), &choices).unwrap();
    // It comes with every driver to build: kept_kernel.rs tests it.
    plan.warnings
        .retain(|warning| !matches!(warning, Warning::OlderKernelPossible { .. }));
    plan
}

/// The modifications on which the machines of the spec differ.
const DELICATE: [&str; 15] = [
    "secure-boot-key",
    "secure-boot-mok",
    SIGNED_KEY,
    "nvidia-driver",
    "nvidia-driver-580xx",
    "nvidia-signed",
    "nvidia-signed-580xx",
    REMOVAL,
    "cuda",
    "cuda-580xx",
    "kernel-cachyos-lto",
    "kernel-cachyos-gcc",
    "kernel-cachyos-lts",
    "kernel-cachyos-signing",
    "eac-boot-entry",
];

/// Those that the plan retains.
fn delicate(plan: &Plan) -> Vec<String> {
    let ids = plan.retained.iter().map(|r| r.modification.id.clone());
    ids.filter(|id| DELICATE.contains(&id.as_str())).collect()
}

/// Those that the plan retains, or sets aside until the Setup Mode: what would
/// be done if the firmware were ready. As well as what waits for the local key.
fn decided(plan: &Plan) -> Vec<String> {
    let planned = [delicate(plan), set_aside(plan), after_the_local_key(plan)].concat();
    let ids = DELICATE.iter().map(|id| id.to_string());
    ids.filter(|id| planned.contains(id)).collect()
}

fn set_aside(plan: &Plan) -> Vec<String> {
    let excluded = plan.excluded.iter();
    excluded
        .filter(|e| matches!(e.reason, ExcludedReason::AwaitingSetupMode { .. }))
        .map(|e| e.modification.id.clone())
        .collect()
}

/// As above, with those left out because the Setup Mode is risky on this computer.
fn blocked_by_the_key(plan: &Plan) -> Vec<String> {
    let excluded = plan.excluded.iter();
    excluded
        .filter(|e| {
            matches!(
                e.reason,
                ExcludedReason::AwaitingSetupMode { .. } | ExcludedReason::RiskySetupMode { .. }
            )
        })
        .map(|e| e.modification.id.clone())
        .collect()
}

/// Those that wait until the local key is enrolled.
fn after_the_local_key(plan: &Plan) -> Vec<String> {
    let excluded = plan.excluded.iter();
    excluded
        .filter(|e| matches!(e.reason, ExcludedReason::AwaitingLocalKey { .. }))
        .map(|e| e.modification.id.clone())
        .collect()
}

/// The personal key waits for the Setup Mode, with these modifications.
fn setup_mode_needed(dependents: &[&str]) -> Warning {
    Warning::SetupModeNeeded {
        key: "secure-boot-key".into(),
        dependents: dependents.iter().map(|id| id.to_string()).collect(),
    }
}

fn reason<'p>(plan: &'p Plan, id: &str) -> &'p ExcludedReason {
    let mut excluded = plan.excluded.iter();
    &excluded.find(|e| e.modification.id == id).unwrap().reason
}

fn reasons(plan: &Plan, id: &str) -> Vec<ExcludedReason> {
    let mut excluded = plan.excluded.iter();
    let excluded = excluded.find(|e| e.modification.id == id).unwrap();
    let main = std::iter::once(&excluded.reason);
    main.chain(&excluded.other_reasons).cloned().collect()
}

fn retained_reason<'p>(plan: &'p Plan, id: &str) -> &'p RetainedReason {
    let mut retained = plan.retained.iter();
    &retained.find(|r| r.modification.id == id).unwrap().reason
}

#[test]
fn gives_the_results_that_the_spec_expects() {
    let catalogue = catalogue();
    let amd_signed = ["secure-boot-mok", "kernel-cachyos-lto"];
    for (name, machine, added, expected) in [
        (
            "current NVIDIA",
            machine(RTX_5090, V3_FLAGS, false),
            &[][..],
            &["nvidia-driver", "cuda"][..],
        ),
        (
            "current NVIDIA, CachyOS",
            machine(RTX_5090, V3_FLAGS, false),
            &["kernel-cachyos-gcc"],
            &["nvidia-driver", "cuda", "kernel-cachyos-gcc"],
        ),
        (
            "current NVIDIA, Protected Games",
            machine(RTX_5090, V3_FLAGS, false),
            &["nvidia-signed"],
            &["nvidia-signed", "eac-boot-entry"],
        ),
        (
            "current NVIDIA, Secure Boot",
            machine(RTX_5090, V3_FLAGS, true),
            &[],
            &[SIGNED_KEY, "nvidia-signed", "eac-boot-entry"],
        ),
        (
            "AMD, Secure Boot",
            machine(RADEON_RX_7900, V3_FLAGS, true),
            &[],
            &["eac-boot-entry"],
        ),
        (
            "AMD, Secure Boot, CachyOS",
            machine(RADEON_RX_7900, V3_FLAGS, true),
            &["kernel-cachyos-lto"],
            &amd_signed,
        ),
        (
            "AMD",
            machine(RADEON_RX_7900, V3_FLAGS, false),
            &[],
            &["eac-boot-entry"],
        ),
        (
            "current NVIDIA, Secure Boot, unknown MOK",
            machine(RTX_5090, V3_FLAGS, true).secure_boot(true, Some(&unknown_mok())),
            &[],
            &[],
        ),
        (
            "AMD, Secure Boot, unknown MOK",
            machine(RADEON_RX_7900, V3_FLAGS, true).secure_boot(true, Some(&unknown_mok())),
            &["kernel-cachyos-lto"],
            &amd_signed,
        ),
        // The same rules for the 580 series and for an older processor.
        (
            "NVIDIA 580",
            machine(GTX_1070, V3_FLAGS, false),
            &[],
            &["nvidia-driver-580xx", "cuda-580xx"],
        ),
        (
            "NVIDIA 580, v2",
            machine(GTX_1070, V2_FLAGS, false),
            &["kernel-cachyos-lts"],
            &["nvidia-driver-580xx", "cuda-580xx", "kernel-cachyos-lts"],
        ),
        (
            "NVIDIA 580, older than v2",
            machine(GTX_1070, "pni ssse3", false),
            &[],
            &["nvidia-driver-580xx", "cuda-580xx"],
        ),
        (
            "NVIDIA 580, Secure Boot",
            machine(GTX_1070, V3_FLAGS, true),
            &[],
            &[SIGNED_KEY, "nvidia-signed-580xx", "eac-boot-entry"],
        ),
        (
            "NVIDIA, v2",
            machine(RTX_5090, V2_FLAGS, false),
            &["kernel-cachyos-lts"],
            &["nvidia-driver", "cuda", "kernel-cachyos-lts"],
        ),
        (
            "NVIDIA, v2, Secure Boot",
            machine(RTX_5090, V2_FLAGS, true),
            &[],
            &[SIGNED_KEY, "nvidia-signed", "eac-boot-entry"],
        ),
        (
            "AMD, v2, Secure Boot",
            machine(RADEON_RX_7900, V2_FLAGS, true),
            &["kernel-cachyos-lts"],
            &["secure-boot-mok", "kernel-cachyos-lts"],
        ),
        // The "Performance" driver needs a key with Secure Boot.
        (
            "current NVIDIA, Secure Boot, Performance",
            machine(RTX_5090, V3_FLAGS, true),
            &["nvidia-driver"],
            &["secure-boot-key", "nvidia-driver", "cuda"],
        ),
        (
            "current NVIDIA, Secure Boot, Performance with a MOK",
            machine(RTX_5090, V3_FLAGS, true),
            &["nvidia-driver", "secure-boot-mok"],
            &["secure-boot-mok", "nvidia-driver", "cuda"],
        ),
    ] {
        let plan = plan_with(&catalogue, &machine, added, &[]);
        assert_eq!(decided(&plan), expected, "{name}");
    }
}

/// The kernel of Fedora has the module too: it does not come with those of CachyOS.
#[test]
fn ntsync_comes_with_every_kernel() {
    let catalogue = catalogue();
    let kernels = [
        "kernel-cachyos-lto",
        "kernel-cachyos-gcc",
        "kernel-cachyos-lts",
    ];
    for card in [RADEON_RX_7900, RTX_5090, GTX_1070] {
        let machine = machine(card, V3_FLAGS, false);
        for refused in [&[][..], &kernels[..]] {
            let plan = plan_with(&catalogue, &machine, &[], refused);
            let reason = retained_reason(&plan, "ntsync");
            assert_eq!(*reason, RetainedReason::UsefulToEveryone, "{card}");
        }
    }
}

#[test]
fn says_what_secure_boot_changes_on_this_machine() {
    use SecureBootEffect::*;
    let catalogue = catalogue();
    let eac = |missing| EacV2Possible {
        missing,
        unknown_key: false,
    };
    let part = |machine: &FakeMachine| plan_with(&catalogue, machine, &[], &[]).secure_boot;
    let effects = |kernel, driver: Option<SecureBootEffect>| {
        let missing = Vec::new();
        let first = [StartupChecked, eac(missing), WindowsGamesPossible];
        Vec::from_iter(first.into_iter().chain([kernel]).chain(driver))
    };
    let without = |driver: Option<SecureBootEffect>| {
        let first = [
            StartupNotChecked,
            EacV2Impossible,
            CachyosWithoutFirmwareStep,
        ];
        Vec::from_iter(first.into_iter().chain(driver))
    };
    for (secure_boot, state) in [(true, SecureBootState::On), (false, SecureBootState::Off)] {
        for flags in [V3_FLAGS, V2_FLAGS] {
            let amd = part(&machine(RADEON_RX_7900, flags, secure_boot)).unwrap();
            assert_eq!(amd.state, state);
            assert_eq!(amd.on, effects(CachyosOnRequest, None));
            assert_eq!(amd.off, without(None));
            for card in [RTX_5090, GTX_1070] {
                let nvidia = part(&machine(card, flags, secure_boot)).unwrap();
                assert_eq!(nvidia.state, state);
                assert_eq!(nvidia.on, effects(CachyosOnRequest, Some(ProtectedGames)));
                assert_eq!(nvidia.off, without(Some(PerformanceDriver)));
            }
        }
    }
    let amd = || machine(RADEON_RX_7900, V3_FLAGS, true);
    let in_setup_mode = part(&amd().setup_mode(None)).unwrap();
    assert_eq!(in_setup_mode.state, SecureBootState::SetupMode);
    let with_key = amd().personal_key().command(PERSONAL_KEY_CHECK, 0, "");
    let with_key = part(&with_key).unwrap();
    assert_eq!(with_key.on, effects(CachyosSigned, None));

    let list = unknown_mok();
    let unknown = part(&amd().secure_boot(true, Some(&list))).unwrap();
    let refused = EacV2Possible {
        missing: Vec::new(),
        unknown_key: true,
    };
    assert_eq!(unknown.on[1], refused);

    // Fortnite needs more than Secure Boot, and an old processor has no CachyOS kernel.
    let bare = amd()
        .dir("/sys/class/tpm", &[])
        .file("/proc/cpuinfo", "flags : sse2\n");
    let bare = part(&bare).unwrap();
    let missing = vec![Detection::Tpm2];
    let on = [StartupChecked, eac(missing), WindowsGamesPossible];
    assert_eq!(bare.on, on);
    assert_eq!(bare.off, [StartupNotChecked, EacV2Impossible]);

    // Nothing is assumed, and nothing is said without UEFI.
    let unreadable = amd().unreadable_dir("/sys/firmware/efi/efivars", ErrorKind::PermissionDenied);
    let unreadable = part(&unreadable).unwrap();
    assert_eq!(unreadable.state, SecureBootState::Undetermined);
    assert_eq!(part(&amd().dir("/sys/firmware/efi", &[])), None);
}

/// What is said of the driver and of the kernel is what the plan does, not only what the
/// card allows.
#[test]
fn says_of_the_driver_and_of_the_kernel_what_the_plan_does() {
    use SecureBootEffect::*;
    let catalogue = catalogue();
    // Without what does not depend on the plan.
    let said = |machine: &FakeMachine, added: &[&str], refused: &[&str]| {
        let part = plan_with(&catalogue, machine, added, refused).secure_boot;
        let part = part.unwrap();
        [part.on, part.off].map(|mut effects| {
            effects.retain(|effect| {
                !matches!(
                    effect,
                    StartupChecked
                        | StartupNotChecked
                        | EacV2Possible { .. }
                        | EacV2Impossible
                        | WindowsGamesPossible
                )
            });
            effects
        })
    };
    let nvidia = |secure_boot| machine(RTX_5090, V3_FLAGS, secure_boot);
    let applied = |machine: FakeMachine, id: &str| {
        let check = check_of(&catalogue, id);
        machine
            .command(&check, 0, "")
            .command(DRIVER_KEY_CHECK, 0, "")
    };
    let with_key = |machine: FakeMachine| {
        let machine = machine.personal_key();
        machine.command(PERSONAL_KEY_CHECK, 0, "")
    };
    let kept = |id: &str| DriverKept { id: id.to_owned() };
    let performance = "nvidia-driver";

    // An unknown MOK key rules Protected Games out, and nothing takes its place.
    let list = unknown_mok();
    let unknown = nvidia(true).secure_boot(true, Some(&list));
    let [on, _] = said(&unknown, &[], &[]);
    assert_eq!(on, [CachyosOnRequest, NoDriver]);
    // This choice gives up the key that would sign the CachyOS kernel.
    let [on, _] = said(&unknown, &["nvidia-signed"], &[]);
    assert_eq!(on, [ProtectedGames]);

    // Performance stays with Secure Boot already on, but gives way before it is turned on.
    let [on, _] = said(&applied(nvidia(true), performance), &[], &[]);
    assert_eq!(on, [CachyosOnRequest, kept(performance)]);
    let [on, off] = said(&applied(nvidia(false), performance), &[], &[]);
    assert_eq!(on, [CachyosOnRequest, ProtectedGames]);
    assert_eq!(off, [CachyosWithoutFirmwareStep, PerformanceDriver]);
    // The personal key has signed it.
    let [on, off] = said(&applied(with_key(nvidia(false)), performance), &[], &[]);
    assert_eq!(on, [CachyosOnRequest, PerformanceDriver]);
    // Next to it, only the local key would do, and Secure Boot has to be on for that.
    assert_eq!(off, [CachyosImpossible, PerformanceDriver]);

    // The driver of RPM Fusion stays, unless Secure Boot is turned on.
    let [on, off] = said(&with_rpm_fusion(&catalogue, nvidia(false)), &[], &[]);
    assert_eq!(on[1], ProtectedGames);
    assert_eq!(off.last(), Some(&kept(RPM_FUSION)));
    let [on, _] = said(&with_rpm_fusion(&catalogue, nvidia(true)), &[], &[]);
    assert_eq!(on[1], kept(RPM_FUSION));
    // Protected Games stays without Secure Boot, and the CachyOS kernel out with it.
    let [_, off] = said(&applied(nvidia(false), "nvidia-signed"), &[], &[]);
    assert_eq!(off, [ProtectedGames]);
    // Even if the user asks for this kernel, which only Secure Boot would let come here.
    let protected = applied(with_key(nvidia(false)), "nvidia-signed");
    let [on, off] = said(&protected, &["kernel-cachyos-gcc"], &[]);
    assert_eq!(on, [CachyosOnRequest, ProtectedGames]);
    assert_eq!(off, [CachyosImpossible, ProtectedGames]);

    // The choices of the user.
    let [on, off] = said(&nvidia(false), &[], &["nvidia-signed", performance]);
    assert_eq!(on, [CachyosOnRequest, NoDriver]);
    assert_eq!(off, [CachyosWithoutFirmwareStep, NoDriver]);
    let amd = machine(RADEON_RX_7900, V3_FLAGS, false);
    let [on, off] = said(&amd, &[], &["kernel-cachyos-lto"]);
    assert_eq!(on, [CachyosOnRequest]);
    assert_eq!(off, []);

    // What the personal key would sign waits for the Setup Mode: nothing is signed yet.
    let there = with_kernel_and_local_key(&catalogue, RADEON_RX_7900, true);
    let [on, _] = said(&there, &[], &[]);
    assert_eq!(on[0], CachyosSigned);
    let [on, _] = said(&there, &[SIGNING], &[LOCAL_SIGNING]);
    let refused = RefusedKernelsInstalled(not_signed(&["kernel-cachyos-lto"]));
    assert_eq!(on, [CachyosOnRequest, refused]);

    // In Setup Mode, Secure Boot comes back with the factory keys, unless the user asks for
    // the personal key. Nothing but the Fedora kernel for this card.
    let setup_mode = || nvidia(false).setup_mode(None);
    let [on, off] = said(&setup_mode(), &[], &[]);
    assert_eq!(on, [CachyosOnRequest, ProtectedGames]);
    assert_eq!(off, [CachyosImpossible, NoDriver]);
    let [on, off] = said(&setup_mode(), &[performance], &[]);
    assert_eq!(on, [CachyosOnRequest, PerformanceDriver]);
    assert_eq!(off, [CachyosImpossible, PerformanceDriver]);
    let [on, off] = said(&applied(setup_mode(), performance), &[], &[]);
    assert_eq!(on, [CachyosOnRequest, kept(performance)]);
    assert_eq!(off, [CachyosImpossible, kept(performance)]);
    let amd = machine(RADEON_RX_7900, V3_FLAGS, false).setup_mode(None);
    let [on, off] = said(&amd, &[], &[]);
    assert_eq!(on, [CachyosOnRequest]);
    assert_eq!(off, [CachyosWithoutFirmwareStep]);
    let [on, off] = said(&amd, &["kernel-cachyos-lto"], &[]);
    assert_eq!(on, [CachyosSigned]);
    assert_eq!(off, [CachyosWithoutFirmwareStep]);
}

/// Secure Boot will refuse these kernels, that the plan installs, once it is on.
fn unsigned(kernel: &str) -> Warning {
    let kernels = vec![kernel.to_owned()];
    Warning::UnsignedKernels { kernels }
}

/// Without this one, for the tests about the others.
fn other_warnings(plan: &Plan) -> Vec<Warning> {
    let warnings = plan.warnings.iter();
    let others = warnings.filter(|w| !matches!(w, Warning::UnsignedKernels { .. }));
    others.cloned().collect()
}

#[test]
fn warns_that_the_kernel_to_install_is_not_signed() {
    let catalogue = catalogue();
    for (card, flags, kernel) in [
        (RADEON_RX_7900, V3_FLAGS, "kernel-cachyos-lto"),
        (RADEON_RX_7900, V2_FLAGS, "kernel-cachyos-lts"),
        (RTX_5090, V3_FLAGS, "kernel-cachyos-gcc"),
    ] {
        let warnings = |machine: &FakeMachine, added: &[&str], refused: &[&str]| {
            plan_with(&catalogue, machine, added, refused).warnings
        };
        let machine = |secure_boot| machine(card, flags, secure_boot);
        assert_eq!(
            warnings(&machine(false), &[kernel], &[]),
            [unsigned(kernel)]
        );
        assert_eq!(warnings(&machine(false), &[], &[]), []);
        // Once it is there, only the part about Secure Boot says it.
        let check = check_of(&catalogue, kernel);
        let installed = machine(false).command(&check, 0, "");
        assert_eq!(warnings(&installed, &[], &[]), []);
        // Without UEFI, there is no Secure Boot to turn on.
        let old = machine(false).dir("/sys/firmware/efi", &[]);
        assert_eq!(warnings(&old, &[kernel], &[]), []);
        // It would be signed, or it does not come.
        for signed in [machine(false).setup_mode(None), machine(true)] {
            let warnings = warnings(&signed, &[kernel], &[]);
            assert!(!warnings.contains(&unsigned(kernel)), "{warnings:?}");
        }
    }
}

#[test]
fn says_which_installed_kernel_secure_boot_would_refuse() {
    let catalogue = catalogue();
    let refused = |machine: &FakeMachine| {
        let part = plan_with(&catalogue, machine, &[], &[])
            .secure_boot
            .unwrap();
        part.on.into_iter().find_map(|effect| match effect {
            SecureBootEffect::RefusedKernelsInstalled(refused) => Some(refused.kernels),
            _ => None,
        })
    };
    let kernel = |id: &str| Some(vec![id.to_owned()]);
    let lto = check_of(&catalogue, "kernel-cachyos-lto");
    let amd = |secure_boot| machine(RADEON_RX_7900, V3_FLAGS, secure_boot);
    assert_eq!(refused(&amd(false)), None);
    for secure_boot in [true, false] {
        let installed = amd(secure_boot).command(&lto, 0, "");
        assert_eq!(refused(&installed), kernel("kernel-cachyos-lto"));
    }
    // Also one that no longer suits the machine, as after a change of card.
    let gcc = check_of(&catalogue, "kernel-cachyos-gcc");
    let installed = amd(false).command(&gcc, 0, "");
    assert_eq!(refused(&installed), kernel("kernel-cachyos-gcc"));
    // Signed with a key that the firmware has.
    let signed = amd(true)
        .personal_key()
        .command(&lto, 0, "")
        .command(PERSONAL_KEY_CHECK, 0, "")
        .command(&check_of(&catalogue, "kernel-cachyos-signing"), 0, "");
    assert_eq!(refused(&signed), None);
}

/// What to do before Secure Boot is turned on, and whether a restart comes first. The
/// root helper accepts the list.
fn before_secure_boot(
    catalogue: &Catalogue,
    machine: &FakeMachine,
) -> Result<(Vec<String>, bool), Obstacle> {
    let analysis = analysis(machine, catalogue);
    let choices = Choices::default();
    let plan = compute_plan(catalogue, &analysis, &choices).unwrap();
    let precautions = precautions(catalogue, &analysis, &choices, &plan)?;
    let ids = precautions.plan.ids_to_run();
    let run = |script: &str, limit| machine.run(script, limit);
    assert_eq!(objections(&ids, catalogue, &analysis, &run, &run), []);
    let ids = ids.into_iter().map(str::to_owned).collect();
    Ok((ids, precautions.restart_first))
}

fn first(ids: &[&str], restart_first: bool) -> Result<(Vec<String>, bool), Obstacle> {
    let ids = ids.iter().map(|id| id.to_string()).collect();
    Ok((ids, restart_first))
}

#[test]
fn nothing_comes_before_secure_boot_if_it_refuses_nothing() {
    let catalogue = catalogue();
    for card in [RADEON_RX_7900, RTX_5090, GTX_1070] {
        let machine = machine(card, V3_FLAGS, false);
        assert_eq!(before_secure_boot(&catalogue, &machine), first(&[], false));
    }
}

#[test]
fn the_fedora_kernel_becomes_the_default_before_secure_boot() {
    let catalogue = catalogue();
    let fedora = "kernel-fedora-default";
    for (flags, kernel) in [
        (V3_FLAGS, "kernel-cachyos-lto"),
        (V2_FLAGS, "kernel-cachyos-lts"),
    ] {
        let check = check_of(&catalogue, kernel);
        let installed = machine(RADEON_RX_7900, flags, false).command(&check, 0, "");
        let before = before_secure_boot(&catalogue, &installed);
        assert_eq!(before, first(&[fedora], false));
        let done = installed.command(&check_of(&catalogue, fedora), 0, "");
        assert_eq!(before_secure_boot(&catalogue, &done), first(&[], false));
        // Whether it is there is unknown: nothing is assumed.
        let unknown = machine(RADEON_RX_7900, flags, false).command(&check, 126, "");
        let ids = vec![kernel.to_owned()];
        assert_eq!(
            before_secure_boot(&catalogue, &unknown),
            Err(Obstacle::Undetermined { ids })
        );
    }
}

#[test]
fn protected_games_and_its_key_come_before_secure_boot() {
    let catalogue = catalogue();
    let list = unknown_mok();
    for (card, performance, signed) in [
        (RTX_5090, "nvidia-driver", "nvidia-signed"),
        (GTX_1070, "nvidia-driver-580xx", "nvidia-signed-580xx"),
    ] {
        let check = |id| check_of(&catalogue, id);
        let terra = |machine: FakeMachine| machine.command(&check("terra"), 0, "");
        let off = || terra(machine(card, V3_FLAGS, false));
        let before = |machine: &FakeMachine| before_secure_boot(&catalogue, machine);
        let all = [SIGNED_KEY, signed];
        let installed = off().command(&check(performance), 0, "");
        assert_eq!(before(&installed), first(&all, true));
        let rpm_fusion = with_rpm_fusion(&catalogue, off());
        assert_eq!(before(&rpm_fusion), first(&all, true));
        // The key that keeps protected games out goes away with it.
        let akmods = installed.secure_boot(false, Some(&list));
        let with_removal = [SIGNED_KEY, signed, FEDORA, REMOVAL];
        assert_eq!(before(&akmods), first(&with_removal, true));
        // The kernel comes last, once the one of the driver is there.
        let both =
            off()
                .command(&check(performance), 0, "")
                .command(&check("kernel-cachyos-gcc"), 0, "");
        let with_kernel = [SIGNED_KEY, signed, "kernel-fedora-default"];
        assert_eq!(before(&both), first(&with_kernel, true));

        // The user did not accept the key on the MOK screen: it is asked for again.
        let applied = off().command(&check(signed), 0, "");
        let without_key = with_signed_key(&catalogue, applied, false);
        assert_eq!(before(&without_key), first(&[SIGNED_KEY], true));
        let ready = with_signed_key(&catalogue, without_key, true);
        assert_eq!(before(&ready), first(&[], false));

        // Whether RPM Fusion is there is unknown.
        let unknown = with_rpm_fusion_answer(&catalogue, off(), 126);
        let ids = vec![RPM_FUSION.to_owned()];
        assert_eq!(before(&unknown), Err(Obstacle::Undetermined { ids }));

        // Both answer that they are there: nothing would run to replace the other one.
        let two = ready.command(&check(performance), 0, "");
        let ids = vec![performance.to_owned()];
        assert_eq!(before(&two), Err(Obstacle::NotReady { ids }));
    }
}

#[test]
fn a_refused_precaution_is_an_obstacle_before_secure_boot() {
    let catalogue = catalogue();
    let check = check_of(&catalogue, "nvidia-driver");
    let machine = machine(RTX_5090, V3_FLAGS, false).command(&check, 0, "");
    let analysis = analysis(&machine, &catalogue);
    let choices = Choices {
        refused: vec!["nvidia-signed".into()],
        ..Choices::default()
    };
    let plan = compute_plan(&catalogue, &analysis, &choices).unwrap();
    let id = "nvidia-signed".to_owned();
    assert_eq!(
        precautions(&catalogue, &analysis, &choices, &plan).unwrap_err(),
        Obstacle::Unavailable { id }
    );
}

#[test]
fn what_the_personal_key_has_not_signed_is_an_obstacle_before_secure_boot() {
    let catalogue = catalogue();
    let key = |machine: FakeMachine| machine.personal_key().command(PERSONAL_KEY_CHECK, 0, "");
    // Applied, then signed: nothing is left.
    let lto = check_of(&catalogue, "kernel-cachyos-lto");
    let amd = || key(machine(RADEON_RX_7900, V3_FLAGS, false)).command(&lto, 0, "");
    let signing = check_of(&catalogue, "kernel-cachyos-signing");
    let signed = amd().command(&signing, 0, "");
    assert_eq!(before_secure_boot(&catalogue, &signed), first(&[], false));
    let fedora = "kernel-fedora-default";
    assert_eq!(
        before_secure_boot(&catalogue, &amd()),
        first(&[fedora], false)
    );

    // The driver works with this key: it stays, unless another key signed it.
    let gcc = check_of(&catalogue, "kernel-cachyos-gcc");
    let check = check_of(&catalogue, "nvidia-driver");
    let nvidia = key(machine(RTX_5090, V3_FLAGS, false)).command(&check, 0, "");
    let ids = vec!["nvidia-driver".to_owned()];
    assert_eq!(
        before_secure_boot(&catalogue, &nvidia),
        Err(Obstacle::NotReady { ids })
    );
    let nvidia = nvidia.command(DRIVER_KEY_CHECK, 0, "");
    assert_eq!(before_secure_boot(&catalogue, &nvidia), first(&[], false));
    let with_kernel = nvidia.command(&gcc, 0, "");
    let ids = vec!["kernel-cachyos-gcc".to_owned()];
    assert_eq!(
        before_secure_boot(&catalogue, &with_kernel),
        Err(Obstacle::NotReady { ids })
    );
}

/// The personal key signs neither the driver of Universal Blue, nor one that another
/// source brought: nothing says that Secure Boot would accept them.
#[test]
fn the_personal_key_does_not_make_every_driver_ready_for_secure_boot() {
    let catalogue = catalogue();
    let enrolled = |card| {
        let machine = machine(card, V3_FLAGS, false).personal_key();
        let machine = machine.command(PERSONAL_KEY_CHECK, 0, "");
        machine.command(&check_of(&catalogue, "terra"), 0, "")
    };
    let undetermined = |id: &str| {
        let ids = vec![id.to_owned()];
        Err(Obstacle::Undetermined { ids })
    };
    for (card, performance, signed) in [
        (RTX_5090, "nvidia-driver", "nvidia-signed"),
        (GTX_1070, "nvidia-driver-580xx", "nvidia-signed-580xx"),
    ] {
        let check = |id: &str| check_of(&catalogue, id);
        let before = |machine: &FakeMachine| before_secure_boot(&catalogue, machine);
        // Protected Games is there without its own key.
        let protected = enrolled(card).command(&check(signed), 0, "");
        assert_eq!(before(&protected), first(&[SIGNED_KEY], true));
        let protected = with_signed_key(&catalogue, protected, true);
        assert_eq!(before(&protected), first(&[], false));

        // The key that signed the driver of RPM Fusion is not known.
        let rpm_fusion = with_rpm_fusion(&catalogue, enrolled(card));
        assert_eq!(before(&rpm_fusion), first(&[SIGNED_KEY, signed], true));
        let perhaps = with_rpm_fusion_answer(&catalogue, enrolled(card), 126);
        assert_eq!(before(&perhaps), undetermined(RPM_FUSION));

        // Performance: whether it is there, then which key signed it.
        let perhaps = enrolled(card).command(&check(performance), 126, "");
        assert_eq!(before(&perhaps), undetermined(performance));
        let built = enrolled(card).command(&check(performance), 0, "");
        let unread = built.command(DRIVER_KEY_CHECK, 126, "");
        assert_eq!(before(&unread), undetermined(performance));
    }
}

const OTHER_CACHYOS: &str = "other-cachyos-kernel";

/// Its package was removed, which leaves the kernel, or the catalogue does not have it. It
/// is seen, but no modification looks applied because of it.
#[test]
fn a_cachyos_kernel_that_no_modification_shows_counts_for_secure_boot() {
    let catalogue = catalogue();
    let leftover = catalogue.leftovers.iter().find(|l| l.id == OTHER_CACHYOS);
    let check = leftover.unwrap().check.trim().to_owned();
    let with = |machine: FakeMachine, code| machine.command(&check, code, "");
    let kernels = vec![OTHER_CACHYOS.to_owned()];
    let sign = sign_kernels();

    for card in [RADEON_RX_7900, RTX_5090] {
        // Off: the kernel of Fedora comes first, unless nothing tells.
        let off = with(machine(card, V3_FLAGS, false), 0);
        assert_eq!(
            before_secure_boot(&catalogue, &off),
            first(&[FEDORA], false)
        );
        let perhaps = with(machine(card, V3_FLAGS, false), 126);
        let ids = kernels.clone();
        let undetermined = Err(Obstacle::Undetermined { ids });
        assert_eq!(before_secure_boot(&catalogue, &perhaps), undetermined);

        // On: the plan repairs, and says so.
        let on = with(machine(card, V3_FLAGS, true), 0);
        let plan = plan_with(&catalogue, &on, &[], &[]);
        let mut warnings = plan.warnings.iter();
        let told = warnings.find_map(|warning| match warning {
            Warning::RefusedKernels { refused, ways, .. } => Some((&refused.kernels, ways)),
            _ => None,
        });
        let (told, ways) = told.expect("nothing is said of this kernel");
        assert_eq!(*told, kernels);
        assert_eq!(ways.contains(&sign), card == RADEON_RX_7900);
        let repair = RetainedReason::RefusedKernels(not_signed(&[OTHER_CACHYOS]));
        assert_eq!(*retained_reason(&plan, FEDORA), repair);
        let mut excluded = plan.excluded.iter();
        let kernel = excluded.find(|e| e.modification.unsigned_kernel).unwrap();
        assert_eq!(kernel.state, Some(State::ToDo));
        let perhaps = with(machine(card, V3_FLAGS, true), 126);
        assert_eq!(refusal(&plan_with(&catalogue, &perhaps, &[], &[])), None);
    }

    // What signs the other kernels signs this one: every CachyOS kernel is checked.
    let key = |machine: FakeMachine| machine.personal_key().command(PERSONAL_KEY_CHECK, 0, "");
    let signing = check_of(&catalogue, "kernel-cachyos-signing");
    for secure_boot in [true, false] {
        let signed = with(key(machine(RADEON_RX_7900, V3_FLAGS, secure_boot)), 0);
        let signed = signed.command(&signing, 0, "");
        assert_eq!(refusal(&plan_with(&catalogue, &signed, &[], &[])), None);
        if !secure_boot {
            assert_eq!(before_secure_boot(&catalogue, &signed), first(&[], false));
        }
    }

    // Nothing signs it next to an NVIDIA card: the reminder waits.
    let told = |machine: FakeMachine, added: &[&str]| {
        let plan = plan_with(&catalogue, &machine, added, &[]);
        let is_told = |w: &Warning| matches!(w, Warning::NotReadyForSecureBoot { .. });
        plan.warnings.into_iter().find(is_told)
    };
    let nvidia = |code| with(key(machine(RTX_5090, V3_FLAGS, false)), code);
    let refused = not_ready(OTHER_CACHYOS, Incompatible, false);
    assert_eq!(told(nvidia(0), &[]), Some(refused));
    let unknown = not_ready(OTHER_CACHYOS, NotReadyReason::Undetermined, false);
    assert_eq!(told(nvidia(126), &[]), Some(unknown));
    for code in [0, 126] {
        assert_eq!(told(nvidia(code), &[FEDORA]), None);
    }
}

/// The reminder to turn Secure Boot back on opens the settings of the firmware too: it
/// waits for the same drivers and kernels, unless the plan settles them.
#[test]
fn the_reminder_waits_for_what_nothing_says_secure_boot_would_accept() {
    let catalogue = catalogue();
    let check = |id: &str| check_of(&catalogue, id);
    let enrolled = || {
        let machine = machine(RTX_5090, V3_FLAGS, false).personal_key();
        machine.command(PERSONAL_KEY_CHECK, 0, "")
    };
    let told = |machine: &FakeMachine, added: &[&str], refused: &[&str]| {
        let plan = plan_with(&catalogue, machine, added, refused);
        plan.warnings.into_iter().find_map(|warning| match warning {
            Warning::NotReadyForSecureBoot { modifications, .. } => Some(
                modifications
                    .into_iter()
                    .map(|one| (one.id, one.reason))
                    .collect::<Vec<_>>(),
            ),
            _ => None,
        })
    };
    let one = |id: &str, reason| Some(vec![(id.to_owned(), reason)]);
    let signed = "nvidia-signed";
    let performance = "nvidia-driver";

    let rpm_fusion = with_rpm_fusion(&catalogue, enrolled());
    let reason = NotReadyReason::UnknownSigner;
    assert_eq!(told(&rpm_fusion, &[], &[]), one(RPM_FUSION, reason));
    assert_eq!(told(&rpm_fusion, &[signed], &[]), None);
    let perhaps = with_rpm_fusion_answer(&catalogue, enrolled(), 126);
    let unknown = NotReadyReason::Undetermined;
    assert_eq!(told(&perhaps, &[], &[]), one(RPM_FUSION, unknown));

    let protected = enrolled().command(&check(signed), 0, "");
    assert_eq!(told(&protected, &[], &[]), None);
    let reason = NotReadyReason::MissingKey;
    assert_eq!(told(&protected, &[], &[SIGNED_KEY]), one(signed, reason));

    let built = enrolled().command(&check(performance), 0, "");
    let unread = built.command(DRIVER_KEY_CHECK, 126, "");
    assert_eq!(told(&unread, &[], &[]), one(performance, unknown));

    let gcc = "kernel-cachyos-gcc";
    let perhaps = enrolled().command(&check(gcc), 126, "");
    assert_eq!(told(&perhaps, &[], &[]), one(gcc, unknown));
    assert_eq!(told(&perhaps, &[FEDORA], &[]), None);

    // In Setup Mode too, where no personal key comes with this driver.
    let in_setup_mode = machine(RTX_5090, V3_FLAGS, false).setup_mode(None);
    let rpm_fusion = with_rpm_fusion(&catalogue, in_setup_mode);
    let reason = NotReadyReason::UnknownSigner;
    assert_eq!(told(&rpm_fusion, &[], &[]), one(RPM_FUSION, reason));

    // The enrolled local key signs the kernel that comes, and says nothing of the one that is
    // perhaps there.
    let mut leftovers = catalogue.leftovers.iter();
    let other = leftovers.find(|l| l.id == OTHER_CACHYOS).unwrap();
    let amd = || machine(RADEON_RX_7900, V3_FLAGS, false);
    let list = enrolled_local_key();
    let still_off = amd().secure_boot(false, Some(&list)).personal_key();
    let still_off = still_off.command(PERSONAL_KEY_CHECK, 0, "");
    for machine in [still_off, amd().setup_mode(Some(&list))] {
        let perhaps = machine.local_key().command(&other.check, 126, "");
        assert_eq!(told(&perhaps, &[], &[]), one(OTHER_CACHYOS, unknown));
        assert_eq!(told(&perhaps, &[FEDORA], &[]), None);
        // The hook of the local key has signed all those of /boot.
        let kernel = "vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64";
        let signed = perhaps.dir("/boot", &[kernel]);
        let signed = signed.command(&check(LOCAL_SIGNING), 0, "");
        assert_eq!(told(&signed, &[], &[]), None);
    }
}

const DRIVER_KEY_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-driver-key check";
const PERSONAL_KEY_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-personal-key";
const CACHYOS: [&str; 6] = [
    "kernel-cachyos-lto",
    "kernel-cachyos-signing",
    "kernel-cachyos-default",
    "cachyos-settings",
    "ananicy-cpp",
    "sched-ext",
];

/// Before anything else, what the user can do in Setup Mode.
fn usages(plan: &Plan) -> Option<Vec<Usage>> {
    plan.warnings.iter().find_map(|warning| match warning {
        Warning::UsageToChoose { usages } => Some(usages.clone()),
        _ => None,
    })
}

fn protected_games(add: &[&str]) -> Usage {
    Usage::ProtectedGames {
        fedora_default: add.contains(&FEDORA),
        add: add.iter().map(|id| id.to_string()).collect(),
        entry: true,
    }
}

/// The key of akmods has to go first: the EAC entry comes with the next plan.
fn protected_games_in_two_passes(driver: &str) -> Usage {
    Usage::ProtectedGames {
        add: vec![driver.to_owned()],
        entry: false,
        fedora_default: false,
    }
}

fn entry_later(driver: &str) -> Warning {
    Warning::EacEntryLater {
        id: EAC.into(),
        after: REMOVAL.into(),
        add: vec![driver.into()],
        setup_mode: true,
    }
}

/// Either driver would do, but the choices must name the one that the user took: with the
/// other one, they would contradict each other.
#[test]
fn with_two_cards_the_second_pass_keeps_the_chosen_driver() {
    let catalogue = catalogue();
    let cards = [RTX_5090, GTX_1070].map(|card| ("0x10de", card, "0x030000"));
    let list = unknown_mok();
    let machine = || machine(RTX_5090, V3_FLAGS, true).pci(&cards);
    for driver in ["nvidia-signed", "nvidia-signed-580xx"] {
        for (machine, setup_mode) in [
            (machine().secure_boot(true, Some(&list)), false),
            (machine().setup_mode(Some(&list)), true),
        ] {
            let mut expected = entry_later(driver);
            if let Warning::EacEntryLater { setup_mode: is, .. } = &mut expected {
                *is = setup_mode;
            }
            let plan = plan_with(&catalogue, &machine, &[driver], &[]);
            assert!(plan.warnings.contains(&expected), "{:?}", plan.warnings);
            assert_eq!(usages(&plan), None);
            // Once it is applied, until the restart.
            let applied = machine.command(&check_of(&catalogue, driver), 0, "").file(
                EXPECTED_RESTART,
                r#"{"modifications":["akmods-key-removal"]}"#,
            );
            let plan = plan_with(&catalogue, &applied, &[], &[]);
            assert!(plan.warnings.contains(&expected), "{:?}", plan.warnings);
        }
    }
}

/// Every driver replaces every other one, of its series or not. The key of the one that leaves
/// no longer counts.
#[test]
fn a_driver_that_is_replaced_no_longer_counts() {
    let catalogue = catalogue();
    let cards = [RTX_5090, GTX_1070].map(|card| ("0x10de", card, "0x030000"));
    for old in ["nvidia-driver", "nvidia-driver-580xx"] {
        let machine = machine(RTX_5090, V3_FLAGS, false)
            .pci(&cards)
            .setup_mode(None)
            .command(&check_of(&catalogue, old), 0, "")
            .command(DRIVER_KEY_CHECK, 1, "");
        for added in NVIDIA.into_iter().filter(|id| *id != old) {
            let warnings = plan_with(&catalogue, &machine, &[added], &[]).warnings;
            let replaced = Warning::AppliedReplaced {
                applied: old.into(),
                by: added.into(),
            };
            assert!(warnings.contains(&replaced), "{warnings:?}");
            let is_told = |w: &Warning| matches!(w, Warning::NotReadyForSecureBoot { modifications, .. } if modifications.iter().any(|m| m.id == old));
            assert!(!warnings.iter().any(is_told), "{warnings:?}");
        }
    }
}

fn cachyos(add: &str, kernel: bool) -> Usage {
    let add = vec![add.to_owned()];
    Usage::Cachyos { add, kernel }
}

const EAC: &str = "eac-boot-entry";

/// The cards of each family, with what each usage adds.
const NVIDIA_IN_SETUP_MODE: [(&str, &str, &str, &str, &str); 3] = [
    (RTX_5090, V3_FLAGS, "nvidia-driver", "cuda", "nvidia-signed"),
    (RTX_5090, V2_FLAGS, "nvidia-driver", "cuda", "nvidia-signed"),
    (
        GTX_1070,
        V3_FLAGS,
        "nvidia-driver-580xx",
        "cuda-580xx",
        "nvidia-signed-580xx",
    ),
];

#[test]
fn the_setup_mode_retains_neither_the_personal_key_nor_a_kernel_by_itself() {
    let catalogue = catalogue();
    let restore_factory_keys = Warning::TurnSecureBootBackOn { key: None };
    for card in [RADEON_RX_7900, ARC_B580] {
        for (flags, kernel) in [
            (V3_FLAGS, "kernel-cachyos-lto"),
            (V2_FLAGS, "kernel-cachyos-lts"),
        ] {
            let machine = match card {
                ARC_B580 => machine(card, flags, false).pci(&[("0x8086", ARC_B580, "0x030000")]),
                _ => machine(card, flags, false),
            };
            let machine = machine.setup_mode(None);
            let plan = plan_with(&catalogue, &machine, &[], &[]);
            assert_eq!(delicate(&plan), [EAC]);
            assert_eq!(set_aside(&plan), [""; 0]);
            assert_eq!(*reason(&plan, kernel), on_request());
            let expected = vec![protected_games(&[EAC]), cachyos(kernel, true)];
            let to_choose = Warning::UsageToChoose { usages: expected };
            assert_eq!(plan.warnings, [to_choose, restore_factory_keys.clone()]);

            // To play, the keys of the factory are enough.
            let plan = plan_with(&catalogue, &machine, &[EAC], &[]);
            assert_eq!(delicate(&plan), [EAC]);
            assert_eq!(plan.warnings, std::slice::from_ref(&restore_factory_keys));

            // The CachyOS kernel comes with its key and all that goes with it.
            let plan = plan_with(&catalogue, &machine, &[kernel], &[]);
            let key = "secure-boot-key";
            let signed = [key, kernel, "kernel-cachyos-signing", EAC];
            assert_eq!(delicate(&plan), signed);
            assert!(plan.ids_to_run().contains(&"kernel-cachyos-default"));
            let check = Warning::CheckSecureBootAfterRestart { key: key.into() };
            assert_eq!(plan.warnings, [check]);
        }
    }
}

/// The CachyOS kernel could not start once Secure Boot is back, but the driver can.
#[test]
fn the_setup_mode_retains_no_nvidia_driver_by_itself() {
    let catalogue = catalogue();
    let key = "secure-boot-key";
    for (card, flags, performance, cuda, protected) in NVIDIA_IN_SETUP_MODE {
        let machine = || machine(card, flags, false).setup_mode(None);
        let plan = plan_with(&catalogue, &machine(), &[], &[]);
        assert_eq!(delicate(&plan), [EAC]);
        assert_eq!(*reason(&plan, performance), on_request());
        assert_eq!(*reason(&plan, protected), ExcludedReason::NotSelected);
        let expected = [
            protected_games(&[EAC, protected]),
            cachyos(performance, false),
        ];
        assert_eq!(usages(&plan).unwrap(), expected);

        let plan = plan_with(&catalogue, &machine(), &[EAC, protected], &[]);
        assert_eq!(delicate(&plan), [SIGNED_KEY, protected, EAC]);
        let restore_factory_keys = Warning::TurnSecureBootBackOn { key: None };
        assert_eq!(plan.warnings, [restore_factory_keys]);

        let plan = plan_with(&catalogue, &machine(), &[performance], &[]);
        assert_eq!(delicate(&plan), [key, performance, cuda]);
        let check = Warning::CheckSecureBootAfterRestart { key: key.into() };
        assert_eq!(plan.warnings, [check]);
    }
}

/// The driver that is there stays until the user chooses, whoever made it.
#[test]
fn the_setup_mode_replaces_no_nvidia_driver_by_itself() {
    let catalogue = catalogue();
    let bare = || machine(RTX_5090, V3_FLAGS, false).setup_mode(None);
    let is_driver = |id: &&str| id.starts_with("nvidia");
    let (performance, protected) = ("nvidia-driver", "nvidia-signed");
    let with = |id: &str| bare().command(&check_of(&catalogue, id), 0, "");
    for (machine, kept) in [
        (
            with(performance),
            Warning::AppliedIncompatible {
                applied: performance.into(),
                with: vec![EAC.into()],
            },
        ),
        (
            with_rpm_fusion(&catalogue, bare()),
            not_ready(RPM_FUSION, NotReadyReason::UnknownSigner, false),
        ),
    ] {
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        assert!(!plan.ids_to_run().iter().any(is_driver));
        assert!(plan.warnings.contains(&kept), "{:?}", plan.warnings);
        let expected = [
            protected_games(&[EAC, protected]),
            cachyos(performance, false),
        ];
        assert_eq!(usages(&plan).unwrap(), expected);
        let plan = plan_with(&catalogue, &machine, &[EAC, protected], &[]);
        assert!(plan.ids_to_run().contains(&protected));
        assert_eq!(delicate(&plan), [SIGNED_KEY, protected, EAC]);
        let plan = plan_with(&catalogue, &machine, &[performance], &[]);
        assert_eq!(delicate(&plan), ["secure-boot-key", performance, "cuda"]);
    }
    let plan = plan_with(&catalogue, &with(protected), &[], &[]);
    assert!(!plan.ids_to_run().iter().any(is_driver));
    let reason = ExcludedReason::OtherChoice {
        retained: protected.into(),
    };
    assert_eq!(*self::reason(&plan, performance), reason);
    assert_eq!(delicate(&plan), [SIGNED_KEY, protected, EAC]);
}

#[test]
fn the_setup_mode_only_shows_the_usages_that_are_possible() {
    let catalogue = catalogue();
    let shown = |machine: &FakeMachine, added: &[&str], refused: &[&str]| {
        usages(&plan_with(&catalogue, machine, added, refused))
    };
    let amd = || machine(RADEON_RX_7900, V3_FLAGS, false).setup_mode(None);
    let nvidia = || machine(RTX_5090, V3_FLAGS, false).setup_mode(None);
    let lto = "kernel-cachyos-lto";
    let to_play = || Some(vec![protected_games(&[EAC])]);
    let with_cachyos = || Some(vec![cachyos(lto, true)]);

    let no_tpm = amd().dir("/sys/class/tpm", &[]);
    assert_eq!(shown(&no_tpm, &[], &[]), with_cachyos());
    let list = unknown_mok();
    let unknown = machine(RADEON_RX_7900, V3_FLAGS, false).setup_mode(Some(&list));
    // Perhaps the one of this computer: the root helper compares them before it removes one.
    let in_two_passes = Usage::ProtectedGames {
        add: vec![REMOVAL.into()],
        entry: false,
        fedora_default: false,
    };
    let expected = Some(vec![in_two_passes, cachyos(lto, true)]);
    assert_eq!(shown(&unknown, &[], &[]), expected);
    assert_eq!(shown(&unknown, &[], &[REMOVAL]), with_cachyos());
    let old = amd().file("/proc/cpuinfo", "flags : sse2\n");
    assert_eq!(shown(&old, &[], &[]), to_play());
    let nothing = no_tpm.file("/proc/cpuinfo", "flags : sse2\n");
    assert_eq!(shown(&nothing, &[], &[]), None);

    // What the user refuses.
    assert_eq!(shown(&amd(), &[], &[EAC]), with_cachyos());
    for refused in ["secure-boot-key", lto, "kernel-cachyos-signing"] {
        assert_eq!(shown(&amd(), &[], &[refused]), to_play());
    }
    let performance = Some(vec![cachyos("nvidia-driver", false)]);
    assert_eq!(shown(&nvidia(), &[], &["nvidia-signed"]), performance);

    // What the user already chose, in whole or in part.
    for added in ["secure-boot-key", lto, EAC, "ksm"] {
        assert_eq!(shown(&amd(), &[added], &[]), None, "{added}");
    }
    for added in ["nvidia-driver", "nvidia-signed"] {
        assert_eq!(shown(&nvidia(), &[added], &[]), None, "{added}");
    }
    let to_complete = Some(vec![protected_games(&[EAC, "nvidia-signed"])]);
    assert_eq!(shown(&nvidia(), &[EAC], &[]), to_complete);
}

/// The key of akmods is there once Fedora or RPM Fusion has installed the driver. The
/// games refuse it, so the EAC entry only comes once it is gone.
#[test]
fn an_unknown_key_makes_the_protected_games_come_in_two_passes_with_an_nvidia_card() {
    let catalogue = catalogue();
    let list = unknown_mok();
    let restore_factory_keys = Warning::TurnSecureBootBackOn { key: None };
    for (card, flags, performance, _, protected) in NVIDIA_IN_SETUP_MODE {
        let in_setup_mode = |list: Option<&[u8]>| machine(card, flags, false).setup_mode(list);
        let bare = || in_setup_mode(Some(&list));
        let to_play = protected_games_in_two_passes(protected);
        for machine in [
            bare(),
            bare()
                .command(&check_of(&catalogue, performance), 0, "")
                .command(DRIVER_KEY_CHECK, 0, ""),
            with_rpm_fusion(&catalogue, bare()),
            // The deletion was not confirmed on the MOK screen.
            bare().command(&check_of(&catalogue, protected), 0, ""),
        ] {
            // Nothing by itself.
            let plan = plan_with(&catalogue, &machine, &[], &[]);
            assert_eq!(delicate(&plan), [""; 0]);
            assert_eq!(usages(&plan).unwrap()[0], to_play);
            assert_eq!(usages(&plan).unwrap()[1], cachyos(performance, false));

            // The key of Universal Blue is asked for although Secure Boot is off.
            let plan = plan_with(&catalogue, &machine, &[protected], &[]);
            assert_eq!(delicate(&plan), [SIGNED_KEY, protected, REMOVAL]);
            let expected = [entry_later(protected), restore_factory_keys.clone()];
            assert_eq!(plan.warnings[..2], expected);

            // Refused, or never possible: the entry would not come.
            let only_cachyos = Some(vec![cachyos(performance, false)]);
            for refused in [REMOVAL, protected, SIGNED_KEY, EAC] {
                let plan = plan_with(&catalogue, &machine, &[], &[refused]);
                assert_eq!(usages(&plan), only_cachyos, "{refused}");
            }
            let plan = plan_with(&catalogue, &machine, &[protected], &[EAC]);
            assert_eq!(plan.warnings[0], restore_factory_keys);
        }
        for impossible in [
            bare().dir("/sys/class/tpm", &[]),
            bare()
                .dir("/sys/class/iommu", &[])
                .dir("/sys/firmware/acpi/tables", &[]),
        ] {
            let plan = plan_with(&catalogue, &impossible, &[], &[]);
            let only_cachyos = Some(vec![cachyos(performance, false)]);
            assert_eq!(usages(&plan), only_cachyos);
        }

        // The next pass: the driver is there, and the unknown key is gone.
        let next = in_setup_mode(None).command(&check_of(&catalogue, protected), 0, "");
        let accepted = next
            .copy()
            .command(&check_of(&catalogue, SIGNED_KEY), 0, "");
        let plan = plan_with(&catalogue, &accepted, &[], &[]);
        assert_eq!(delicate(&plan), [SIGNED_KEY, protected, EAC]);
        assert!(plan.ids_to_run().contains(&EAC));
        assert!(!plan.ids_to_run().contains(&SIGNED_KEY));
        let expected = [
            Warning::UsageToChoose {
                usages: vec![
                    protected_games(&[EAC, protected]),
                    cachyos(performance, false),
                ],
            },
            restore_factory_keys.clone(),
        ];
        assert_eq!(plan.warnings, expected);
        // Only the deletion was confirmed: the key of the driver is asked for again.
        let plan = plan_with(&catalogue, &next, &[], &[]);
        assert!(plan.ids_to_run().contains(&SIGNED_KEY));
        assert!(plan.ids_to_run().contains(&EAC));
        // With the factory keys and Secure Boot, already.
        let on = machine(card, flags, true)
            .command(&check_of(&catalogue, protected), 0, "")
            .command(&check_of(&catalogue, SIGNED_KEY), 0, "");
        let plan = plan_with(&catalogue, &on, &[], &[]);
        assert!(plan.ids_to_run().contains(&EAC));
        assert_eq!(plan.warnings, []);
    }
}

/// It would start by default, and nothing signs it once the factory keys are back.
#[test]
fn the_first_pass_brings_the_kernel_of_fedora_back_too() {
    let catalogue = catalogue();
    let list = unknown_mok();
    let machine = machine(RTX_5090, V3_FLAGS, false)
        .setup_mode(Some(&list))
        .command(&check_of(&catalogue, "kernel-cachyos-lto"), 0, "");
    let plan = plan_with(&catalogue, &machine, &[], &[]);
    let add = ["nvidia-signed", FEDORA];
    let to_play = Usage::ProtectedGames {
        add: add.map(String::from).to_vec(),
        entry: false,
        fedora_default: true,
    };
    assert_eq!(usages(&plan).unwrap()[0], to_play);
    let plan = plan_with(&catalogue, &machine, &add, &[]);
    assert_eq!(usages(&plan), None);
    assert!(plan.ids_to_run().contains(&FEDORA));

    // The driver alone tells enough what this computer is for. The removal of the key brings
    // the kernel of Fedora back.
    let plan = plan_with(&catalogue, &machine, &["nvidia-signed"], &[]);
    assert_eq!(usages(&plan), None);
    assert!(plan.ids_to_run().contains(&FEDORA));
}

#[test]
fn no_usage_is_to_choose_outside_the_setup_mode_or_with_an_enrolled_key() {
    let catalogue = catalogue();
    for card in [RADEON_RX_7900, RTX_5090] {
        let enrolled = |machine: FakeMachine| {
            let machine = machine.personal_key();
            machine.command(PERSONAL_KEY_CHECK, 0, "")
        };
        let in_setup_mode = || machine(card, V3_FLAGS, false).setup_mode(None);
        for machine in [
            machine(card, V3_FLAGS, true),
            machine(card, V3_FLAGS, false),
            enrolled(in_setup_mode()),
        ] {
            assert_eq!(usages(&plan_with(&catalogue, &machine, &[], &[])), None);
        }
        // The key signs what comes, without a question.
        let (added, signed) = match card {
            RTX_5090 => (&[][..], "nvidia-driver"),
            _ => (&["kernel-cachyos-lto"][..], "kernel-cachyos-signing"),
        };
        let plan = plan_with(&catalogue, &enrolled(in_setup_mode()), added, &[]);
        assert!(plan.ids_to_run().contains(&signed));
        assert!(delicate(&plan).contains(&"secure-boot-key".to_owned()));
    }
}

/// It stays, and the plan says that Secure Boot would refuse it. To play, the kernel of
/// Fedora is the default one again first.
#[test]
fn an_unsigned_kernel_stays_in_setup_mode_until_the_user_chooses() {
    let catalogue = catalogue();
    let (lto, signing) = ("kernel-cachyos-lto", "kernel-cachyos-signing");
    let machine = || {
        let machine = machine(RADEON_RX_7900, V3_FLAGS, false).setup_mode(None);
        let machine = machine.command(&check_of(&catalogue, lto), 0, "");
        machine.command(&check_of(&catalogue, "kernel-cachyos-default"), 0, "")
    };
    let plan = plan_with(&catalogue, &machine(), &[], &[]);
    assert_eq!(delicate(&plan), [EAC]);
    let expected = [
        Warning::UsageToChoose {
            usages: vec![protected_games(&[EAC, FEDORA]), cachyos(lto, true)],
        },
        not_ready(signing, ToDo, false),
        Warning::TurnSecureBootBackOn { key: None },
    ];
    assert_eq!(plan.warnings, expected);
    let refused = SecureBootEffect::RefusedKernelsInstalled(not_signed(&[lto]));
    assert!(plan.secure_boot.unwrap().on.contains(&refused));

    let plan = plan_with(&catalogue, &machine(), &[EAC, FEDORA], &[]);
    assert_eq!(delicate(&plan), [EAC]);
    assert!(plan.ids_to_run().contains(&FEDORA));
    assert_eq!(plan.warnings, [Warning::TurnSecureBootBackOn { key: None }]);

    // The entry alone answers too. What is missing is named, and this is not the signature,
    // which would bring the personal key. Refused, the kernel of Fedora is missing all the same.
    for refused in [&[][..], &[FEDORA]] {
        let plan = plan_with(&catalogue, &machine(), &[EAC], refused);
        let expected = [
            not_ready(FEDORA, ToDo, false),
            Warning::TurnSecureBootBackOn { key: None },
        ];
        assert_eq!(plan.warnings, expected);
    }

    let plan = plan_with(&catalogue, &machine(), &[lto], &[]);
    assert!(plan.ids_to_run().contains(&signing));
    assert_eq!(usages(&plan), None);
}

/// The helper computes nothing from the answer: it receives the modifications.
#[test]
fn the_root_helper_accepts_each_usage_and_refuses_what_contradicts_it() {
    let catalogue = catalogue();
    let list = unknown_mok();
    for (card, enrolled) in [
        (RADEON_RX_7900, None),
        (RTX_5090, None),
        (GTX_1070, None),
        (RTX_5090, Some(&list[..])),
        (GTX_1070, Some(&list[..])),
    ] {
        let machine = machine(card, V3_FLAGS, false).setup_mode(enrolled);
        let analysis = analyse(&machine).unwrap();
        let run = |script: &str, limit| machine.run(script, limit);
        let review = |ids: &[&str]| objections(ids, &catalogue, &analysis, &run, &run);
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        assert_eq!(review(&plan.ids_to_run()), []);
        for usage in usages(&plan).unwrap() {
            let add: Vec<_> = usage.add().iter().map(String::as_str).collect();
            let plan = plan_with(&catalogue, &machine, &add, &[]);
            let ids = plan.ids_to_run();
            assert!(add.iter().all(|id| ids.contains(id)), "{ids:?}");
            assert_eq!(review(&ids), [], "{ids:?}");
            // Without the key that this usage needs.
            let is_key = |id: &str| ["secure-boot-key", SIGNED_KEY].contains(&id);
            let without: Vec<_> = ids.iter().copied().filter(|id| !is_key(id)).collect();
            assert_eq!(review(&without).is_empty(), without == ids, "{without:?}");
        }
    }
    let machine = machine(RTX_5090, V3_FLAGS, false).setup_mode(None);
    let analysis = analyse(&machine).unwrap();
    let run = |script: &str, limit| machine.run(script, limit);
    let both = ["terra", "secure-boot-key", "nvidia-driver", EAC];
    let ids = ["nvidia-driver", EAC].map(String::from);
    let expected = [Objection::Incompatible { ids }];
    assert_eq!(
        objections(&both, &catalogue, &analysis, &run, &run),
        expected
    );
}

/// It needs the personal key, which only the user can ask for.
fn on_request() -> ExcludedReason {
    ExcludedReason::KeyOnRequest {
        key: "secure-boot-key".into(),
        setup_mode: true,
    }
}

#[test]
fn with_secure_boot_the_cachyos_kernel_and_its_key_only_come_on_request() {
    let catalogue = catalogue();
    for (flags, kernel) in [
        (V3_FLAGS, "kernel-cachyos-lto"),
        (V2_FLAGS, "kernel-cachyos-lts"),
    ] {
        let machine = || machine(RADEON_RX_7900, flags, true);
        let key = ExcludedReason::KeyOnRequest {
            key: "secure-boot-mok".into(),
            setup_mode: false,
        };
        for machine in [machine(), dell(machine())] {
            let plan = plan_with(&catalogue, &machine, &[], &[]);
            assert_eq!(delicate(&plan), ["eac-boot-entry"]);
            assert_eq!(blocked_by_the_key(&plan), [""; 0]);
            assert_eq!(plan.warnings, []);
            assert_eq!(*reason(&plan, kernel), key);
            let mut excluded = plan.excluded.iter();
            assert!(!excluded.any(|e| e.modification.id == "secure-boot-key"));
            let kept_out = |id: &str| plan.excluded.iter().any(|e| e.modification.id == id);
            assert!(CACHYOS[1..].iter().all(|id| kept_out(id)));
        }
    }
}

const FEDORA: &str = "kernel-fedora-default";
const ARC_B580: &str = "0xe20b";

fn not_signed(kernels: &[&str]) -> RefusedKernels {
    RefusedKernels {
        kernels: kernels.iter().map(|id| id.to_string()).collect(),
        cause: KernelRefusal::NotSigned,
    }
}

/// Secure Boot refuses this kernel, which is installed.
fn refused_kernel(kernel: &str, fedora_default: FedoraDefault, ways: &[WayOut]) -> Warning {
    Warning::RefusedKernels {
        refused: not_signed(&[kernel]),
        fedora_default,
        ways: ways.to_vec(),
    }
}

fn sign_kernels() -> WayOut {
    let add = vec!["secure-boot-mok".to_owned()];
    WayOut::SignKernels { add }
}

/// The user turned Secure Boot on after the CachyOS kernel, without Pixodrome.
fn refusing(catalogue: &Catalogue, machine: FakeMachine, applied: &[&str]) -> FakeMachine {
    let applied = applied.iter().chain(&["kernel-cachyos-default"]);
    applied.fold(machine, |machine, id| {
        machine.command(&check_of(catalogue, id), 0, "")
    })
}

#[test]
fn a_refused_kernel_gives_its_place_back_to_the_fedora_one() {
    let catalogue = catalogue();
    let intel = |flags| {
        let machine = machine(RADEON_RX_7900, flags, true);
        machine.pci(&[("0x8086", ARC_B580, "0x030000")])
    };
    for (machine, kernel) in [
        (
            machine(RADEON_RX_7900, V3_FLAGS, true),
            "kernel-cachyos-lto",
        ),
        (
            machine(RADEON_RX_7900, V2_FLAGS, true),
            "kernel-cachyos-lts",
        ),
        (intel(V3_FLAGS), "kernel-cachyos-lto"),
        (intel(V2_FLAGS), "kernel-cachyos-lts"),
    ] {
        let machine = refusing(&catalogue, machine, &[kernel]);
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        let ways = [
            WayOut::StayOnFedora,
            sign_kernels(),
            WayOut::TurnSecureBootOff,
        ];
        let expected = refused_kernel(kernel, FedoraDefault::ToRun, &ways);
        assert_eq!(plan.warnings, [expected]);
        let RetainedReason::RefusedKernels(RefusedKernels { kernels, .. }) =
            retained_reason(&plan, FEDORA)
        else {
            panic!("{:?}", retained_reason(&plan, FEDORA));
        };
        assert_eq!(kernels, &[kernel]);
        assert!(plan.ids_to_run().contains(&FEDORA));
        let with = vec![FEDORA.to_owned()];
        let incompatible = ExcludedReason::Incompatible { with };
        assert_eq!(*reason(&plan, "kernel-cachyos-default"), incompatible);
        assert_eq!(blocked_by_the_key(&plan), [""; 0]);

        // The user sees it and can refuse it.
        let plan = plan_with(&catalogue, &machine, &[], &[FEDORA]);
        assert_eq!(*reason(&plan, FEDORA), ExcludedReason::Refused);
        let expected = refused_kernel(kernel, FedoraDefault::LeftOut, &ways);
        assert_eq!(plan.warnings, [expected]);

        // Once done, the kernel is still refused.
        let done = machine.command(&check_of(&catalogue, FEDORA), 0, "");
        let done = done.command(&check_of(&catalogue, "kernel-cachyos-default"), 1, "");
        let plan = plan_with(&catalogue, &done, &[], &[]);
        assert!(!plan.ids_to_run().contains(&FEDORA));
        let expected = refused_kernel(kernel, FedoraDefault::Done, &ways);
        assert_eq!(plan.warnings, [expected]);
    }
}

/// What the plan says about a refused kernel, if it does.
fn refusal<'p>(plan: &'p Plan) -> Option<(FedoraDefault, &'p [WayOut])> {
    plan.warnings.iter().find_map(|warning| match warning {
        Warning::RefusedKernels {
            fedora_default,
            ways,
            ..
        } => Some((*fedora_default, &ways[..])),
        _ => None,
    })
}

#[test]
fn the_cachyos_kernel_is_the_default_one_again_only_once_signed() {
    let catalogue = catalogue();
    let (lto, cachyos) = ("kernel-cachyos-lto", "kernel-cachyos-default");
    let check = |id| check_of(&catalogue, id);
    let repaired = |machine: FakeMachine| {
        let machine = machine.command(&check(lto), 0, "");
        machine.command(&check(FEDORA), 0, "")
    };
    let amd = |secure_boot| machine(RADEON_RX_7900, V3_FLAGS, secure_boot);

    // It waits for its signature, even if the user asks for it.
    for added in [&[lto][..], &[cachyos], &[lto, cachyos]] {
        for machine in [
            refusing(&catalogue, amd(true), &[lto]),
            amd(true).command(&check(lto), 0, ""),
        ] {
            let plan = plan_with(&catalogue, &machine, added, &[]);
            let ran = plan.ids_to_run();
            assert!(ran.contains(&FEDORA) && !ran.contains(&cachyos), "{ran:?}");
            let (state, ways) = refusal(&plan).unwrap();
            assert_eq!(state, FedoraDefault::ToRun);
            assert!(!ways.contains(&sign_kernels()), "already asked for");
            // Only the key, if the user asks for what it signs.
            assert!(ran.contains(&MOK));
            assert_eq!(blocked_by_the_key(&plan), [""; 0]);
        }
    }
    // The Setup Mode: signed, then the default one.
    let in_setup_mode = repaired(amd(false).setup_mode(None));
    let plan = plan_with(&catalogue, &in_setup_mode, &[], &[]);
    assert!(!plan.ids_to_run().contains(&cachyos));
    let plan = plan_with(&catalogue, &in_setup_mode, &[lto], &[]);
    let place = |id: &str| plan.ids_to_run().iter().position(|run| *run == id).unwrap();
    assert!(place("secure-boot-key") < place("kernel-cachyos-signing"));
    assert!(place("kernel-cachyos-signing") < place(cachyos));
    assert_eq!(*reason(&plan, FEDORA), ExcludedReason::NotSelected);
    assert_eq!(refusal(&plan), None);

    // The key is in the firmware, and the kernel is not signed yet: this plan does it.
    let with_key = || {
        let machine = repaired(amd(true).personal_key());
        let machine = machine.command(PERSONAL_KEY_CHECK, 0, "");
        machine.command(&check_of(&catalogue, "terra"), 0, "")
    };
    let signing = "kernel-cachyos-signing";
    let plan = plan_with(&catalogue, &with_key(), &[], &[]);
    let ran = plan.ids_to_run();
    assert!(ran.contains(&signing) && ran.contains(&cachyos) && !ran.contains(&FEDORA));
    assert_eq!(refusal(&plan), None);
    let plan = plan_with(&catalogue, &with_key(), &[], &[signing]);
    assert!(!plan.ids_to_run().contains(&cachyos));
    let ways = [WayOut::StayOnFedora, WayOut::TurnSecureBootOff];
    assert_eq!(refusal(&plan), Some((FedoraDefault::Done, &ways[..])));
    let signed = with_key().command(&check(signing), 0, "");
    let plan = plan_with(&catalogue, &signed, &[], &[]);
    assert!(plan.ids_to_run().contains(&cachyos));
    assert_eq!(refusal(&plan), None);

    // Secure Boot is off again: back to what the computer was.
    let plan = plan_with(&catalogue, &repaired(amd(false)), &[], &[]);
    assert!(plan.ids_to_run().contains(&cachyos));
    assert_eq!(refusal(&plan), None);
}

/// The kernel made for an NVIDIA card, once that card is gone: what signs the other CachyOS
/// kernels signs this one too.
#[test]
fn a_kernel_for_a_card_that_is_gone_is_signed_with_the_others() {
    let catalogue = catalogue();
    let (gcc, lto) = ("kernel-cachyos-gcc", "kernel-cachyos-lto");
    let signing = "kernel-cachyos-signing";
    let check = |id| check_of(&catalogue, id);
    let with_gcc = |card, secure_boot| {
        let machine = machine(card, V3_FLAGS, secure_boot);
        machine.command(&check(gcc), 0, "")
    };
    let with_key = |machine: FakeMachine| {
        let machine = machine.personal_key();
        machine.command(PERSONAL_KEY_CHECK, 0, "")
    };
    let not_ready_in = |plan: &Plan| {
        let mut warnings = plan.warnings.iter();
        warnings.any(|w| matches!(w, Warning::NotReadyForSecureBoot { .. }))
    };

    // This plan signs it with the one of this computer, then once it is signed.
    let to_sign = with_key(with_gcc(RADEON_RX_7900, true));
    let plan = plan_with(&catalogue, &to_sign, &[lto], &[FEDORA]);
    for id in [lto, signing, "kernel-cachyos-default"] {
        assert!(plan.ids_to_run().contains(&id), "{id}");
    }
    assert_eq!(refusal(&plan), None);
    assert!(!not_ready_in(&plan), "{:?}", plan.warnings);
    let signed = |secure_boot| {
        let machine = with_key(with_gcc(RADEON_RX_7900, secure_boot));
        machine.command(&check(signing), 0, "")
    };
    let plan = plan_with(&catalogue, &signed(true), &[], &[FEDORA]);
    assert_eq!(refusal(&plan), None);
    assert!(!not_ready_in(&plan), "{:?}", plan.warnings);
    let ready = before_secure_boot(&catalogue, &signed(false));
    assert_eq!(ready, first(&[], false));

    // Without this signature, or without the key, it is still refused.
    let plan = plan_with(&catalogue, &to_sign, &[], &[FEDORA, signing]);
    assert!(refusal(&plan).is_some() && not_ready_in(&plan));
    let without_key = with_gcc(RADEON_RX_7900, true);
    let plan = plan_with(&catalogue, &without_key, &[], &[]);
    let ways = [
        WayOut::StayOnFedora,
        sign_kernels(),
        WayOut::TurnSecureBootOff,
    ];
    assert_eq!(refusal(&plan), Some((FedoraDefault::ToRun, &ways[..])));
}

/// Next to an NVIDIA card, a CachyOS kernel that the personal key signed starts, but refuses the
/// driver. It is announced for that, and not as if nothing signed it.
#[test]
fn a_signed_kernel_next_to_an_nvidia_card_refuses_its_driver() {
    let catalogue = catalogue();
    let other = catalogue.leftovers.iter().find(|l| l.id == OTHER_CACHYOS);
    let other = other.unwrap().check.trim().to_owned();
    let check = |id| check_of(&catalogue, id);
    let signing = check("kernel-cachyos-signing");
    for (kernel, found) in [
        ("kernel-cachyos-gcc", check("kernel-cachyos-gcc")),
        ("kernel-cachyos-lto", check("kernel-cachyos-lto")),
        (OTHER_CACHYOS, other),
    ] {
        let signed = |card, secure_boot| {
            let machine = machine(card, V3_FLAGS, secure_boot).personal_key();
            let machine = machine.command(PERSONAL_KEY_CHECK, 0, "");
            machine.command(&found, 0, "").command(&signing, 0, "")
        };
        let refused = RefusedKernels {
            kernels: vec![kernel.into()],
            cause: KernelRefusal::RefusesDriver,
        };
        for card in [RTX_5090, GTX_1070, UNKNOWN_NVIDIA] {
            let plan = plan_with(&catalogue, &signed(card, true), &[], &[]);
            let repair = RetainedReason::RefusedKernels(refused.clone());
            assert_eq!(*retained_reason(&plan, FEDORA), repair, "{kernel}");

            let plan = plan_with(&catalogue, &signed(card, true), &[], &[FEDORA]);
            let told = plan.warnings.iter().find_map(|warning| match warning {
                Warning::RefusedKernels { refused, .. } => Some(refused),
                _ => None,
            });
            assert_eq!(told, Some(&refused));
            let not_ready = not_ready(kernel, NotReadyReason::RefusesDriver, true);
            assert!(plan.warnings.contains(&not_ready), "{:?}", plan.warnings);
            let installed = SecureBootEffect::RefusedKernelsInstalled(refused.clone());
            assert!(plan.secure_boot.unwrap().on.contains(&installed));

            let ids = vec![kernel.to_owned()];
            assert_eq!(
                before_secure_boot(&catalogue, &signed(card, false)),
                Err(Obstacle::NotReady { ids })
            );
        }
        // Any other card accepts it.
        let plan = plan_with(&catalogue, &signed(RADEON_RX_7900, true), &[], &[FEDORA]);
        assert_eq!(refusal(&plan), None, "{kernel}");
    }
}

/// Nothing can sign a CachyOS kernel next to an NVIDIA card: the plan names this kernel, and
/// not a signature that it would leave out even if the user added it.
#[test]
fn a_signature_that_cannot_come_is_not_advised() {
    let catalogue = catalogue();
    let signing = "kernel-cachyos-signing";
    let not_ready_in = |machine: &FakeMachine, added: &[&str], refused: &[&str]| {
        let plan = plan_with(&catalogue, machine, added, refused);
        assert!(!plan.ids_to_run().contains(&signing));
        let not_ready = plan.warnings.into_iter().find_map(|warning| match warning {
            Warning::NotReadyForSecureBoot { modifications, .. } => Some(modifications),
            _ => None,
        });
        // The driver of an unknown card has no answer: another test.
        let mut not_ready = not_ready.unwrap_or_default();
        not_ready.retain(|one| one.reason != NotReadyReason::Undetermined);
        not_ready
    };
    let one = |id: &str, reason| {
        vec![NotReady {
            id: id.into(),
            reason,
        }]
    };
    for kernel in ["kernel-cachyos-lto", "kernel-cachyos-lts"] {
        let with_kernel = |card, secure_boot| {
            let machine = machine(card, V3_FLAGS, secure_boot);
            machine.command(&check_of(&catalogue, kernel), 0, "")
        };
        let with_key = |card, secure_boot| {
            let machine = with_kernel(card, secure_boot).personal_key();
            machine.command(PERSONAL_KEY_CHECK, 0, "")
        };
        for card in [RTX_5090, GTX_1070, UNKNOWN_NVIDIA] {
            for machine in [
                with_key(card, true),
                with_key(card, false),
                with_kernel(card, false).setup_mode(None),
            ] {
                let named = one(kernel, Incompatible);
                for added in [&[][..], &[signing]] {
                    let told = not_ready_in(&machine, added, &[FEDORA]);
                    assert_eq!(told, named, "{kernel}, {card}");
                }
                // The other way out: the kernel stays, but is not the default one.
                assert_eq!(not_ready_in(&machine, &[FEDORA], &[]), []);
            }
            let ids = vec![kernel.to_owned()];
            assert_eq!(
                before_secure_boot(&catalogue, &with_key(card, false)),
                Err(Obstacle::NotReady { ids })
            );
        }
        // Any other card: the signature can come, so it is still what is advised.
        let machine = with_key(RADEON_RX_7900, true);
        let told = not_ready_in(&machine, &[], &[FEDORA, signing]);
        assert_eq!(told, one(signing, ToDo));
    }
}

/// The firmware has a personal key, but nothing tells whether it is the one of this
/// installation. Signing would wait for the Setup Mode, even if the user added it, and the
/// kernel is perhaps signed already: only the kernel of Fedora is advised.
#[test]
fn a_signature_that_waits_for_the_setup_mode_is_not_advised() {
    let catalogue = catalogue();
    let signing = "kernel-cachyos-signing";
    let key = "secure-boot-key".to_owned();
    let awaiting = ExcludedReason::AwaitingSetupMode { key };
    let other = catalogue.leftovers.iter().find(|l| l.id == OTHER_CACHYOS);
    let other_check = other.unwrap().check.trim().to_owned();
    let check = |id| check_of(&catalogue, id);
    let told = |plan: &Plan| {
        let mut warnings = plan.warnings.iter();
        warnings.find_map(|warning| match warning {
            Warning::NotReadyForSecureBoot { modifications, .. } => Some(modifications.clone()),
            _ => None,
        })
    };
    let one = |id: &str, reason| NotReady {
        id: id.into(),
        reason,
    };
    for (kernel, found) in [
        ("kernel-cachyos-lto", check("kernel-cachyos-lto")),
        ("kernel-cachyos-gcc", check("kernel-cachyos-gcc")),
        (OTHER_CACHYOS, other_check),
    ] {
        let with = |card, secure_boot| {
            let machine = machine(card, V3_FLAGS, secure_boot).personal_key();
            let machine = machine.command(PERSONAL_KEY_CHECK, 126, "");
            machine.command(&found, 0, "")
        };
        for secure_boot in [false, true] {
            let machine = with(RADEON_RX_7900, secure_boot);
            for added in [&["kernel-cachyos-lto"][..], &[signing]] {
                let plan = plan_with(&catalogue, &machine, added, &[FEDORA]);
                assert_eq!(*reason(&plan, signing), awaiting);
                let mut told = told(&plan).unwrap();
                told.sort_by_key(|one| one.reason == ToDo);
                let undetermined = one(kernel, NotReadyReason::Undetermined);
                assert_eq!(told, [undetermined, one(FEDORA, ToDo)]);
            }
            // This advice is enough.
            let plan = plan_with(&catalogue, &machine, &[FEDORA], &[]);
            assert!(plan.ids_to_run().contains(&FEDORA));
            assert_eq!(told(&plan), None);
        }
        // Next to an NVIDIA card, no answer would make this kernel usable.
        let plan = plan_with(&catalogue, &with(RTX_5090, true), &[], &[FEDORA]);
        assert_eq!(told(&plan), Some(vec![one(kernel, Incompatible)]));
    }
}

/// The signature is for every CachyOS kernel installed: once it is advised, no other kernel
/// has to go. If nothing leads to it, the kernel is named.
#[test]
fn no_kernel_has_to_go_if_the_advised_signature_is_for_it() {
    let catalogue = catalogue();
    let lto = "kernel-cachyos-lto";
    let signing = "kernel-cachyos-signing";
    let other = catalogue.leftovers.iter().find(|l| l.id == OTHER_CACHYOS);
    let other_check = other.unwrap().check.trim().to_owned();
    for (kernel, check) in [
        (
            "kernel-cachyos-gcc",
            check_of(&catalogue, "kernel-cachyos-gcc"),
        ),
        (OTHER_CACHYOS, other_check),
    ] {
        for secure_boot in [true, false] {
            let alone = || {
                let machine = machine(RADEON_RX_7900, V3_FLAGS, secure_boot).personal_key();
                let machine = machine.command(PERSONAL_KEY_CHECK, 0, "");
                machine.command(&check, 0, "")
            };
            let both = || alone().command(&check_of(&catalogue, lto), 0, "");
            let told = |machine: FakeMachine, refused: &[&str]| {
                let plan = plan_with(&catalogue, &machine, &[], refused);
                let is_told = |w: &Warning| matches!(w, Warning::NotReadyForSecureBoot { .. });
                plan.warnings.into_iter().find(is_told)
            };
            let to_sign = Some(not_ready(signing, ToDo, secure_boot));
            assert_eq!(told(both(), &[FEDORA, signing]), to_sign, "{kernel}");
            // This advice is enough.
            assert_eq!(told(both(), &[FEDORA]), None, "{kernel}");
            // The signature needs a kernel of the catalogue, which the user refuses.
            let named = Some(not_ready(kernel, Incompatible, secure_boot));
            assert_eq!(told(alone(), &[FEDORA, lto]), named, "{kernel}");
        }
    }
}

/// The installed kernels that the plan says Secure Boot refuses, whether it is on or not.
fn installed(plan: &Plan) -> Option<RefusedKernels> {
    let mut effects = plan.secure_boot.as_ref().unwrap().on.iter();
    effects.find_map(|effect| match effect {
        SecureBootEffect::RefusedKernelsInstalled(refused) => Some(refused.clone()),
        _ => None,
    })
}

/// What the plan says is not ready for Secure Boot.
fn not_ready_in(plan: &Plan) -> Vec<(String, NotReadyReason)> {
    let mut warnings = plan.warnings.iter();
    let told = warnings.find_map(|warning| match warning {
        Warning::NotReadyForSecureBoot { modifications, .. } => Some(modifications),
        _ => None,
    });
    let told = told.into_iter().flatten();
    told.map(|one| (one.id.clone(), one.reason)).collect()
}

/// The firmware has a personal key, but its check does not answer: this key has perhaps signed
/// the kernel. Next to an NVIDIA card, it is refused either way, and only the cause is unknown.
#[test]
fn a_kernel_is_not_said_unsigned_if_the_key_gives_no_answer() {
    let catalogue = catalogue();
    let with = |card, kernel, secure_boot| {
        let machine = machine(card, V3_FLAGS, secure_boot).personal_key();
        let machine = machine.command(PERSONAL_KEY_CHECK, 126, "");
        machine.command(&check_of(&catalogue, kernel), 0, "")
    };
    for secure_boot in [true, false] {
        for kernel in ["kernel-cachyos-lto", "kernel-cachyos-gcc"] {
            let machine = with(RADEON_RX_7900, kernel, secure_boot);
            let plan = plan_with(&catalogue, &machine, &[], &[]);
            assert_eq!(refusal(&plan), None);
            assert_eq!(installed(&plan), None);
            assert_eq!(*reason(&plan, FEDORA), ExcludedReason::NotSelected);
            // Nor does it become the default one on a guess.
            assert!(!plan.ids_to_run().contains(&"kernel-cachyos-default"));
            // The plan says that it does not know, and what is enough.
            let is_told = |w: &&Warning| matches!(w, Warning::NotReadyForSecureBoot { .. });
            let Some(Warning::NotReadyForSecureBoot { modifications, .. }) =
                plan.warnings.iter().find(is_told)
            else {
                panic!("{:?}", plan.warnings);
            };
            let told: Vec<_> = modifications.iter().map(|m| (&*m.id, m.reason)).collect();
            assert!(told.contains(&(kernel, NotReadyReason::Undetermined)));
            assert!(told.contains(&(FEDORA, ToDo)));
        }
    }

    let lto = "kernel-cachyos-lto";
    // Some firmwares keep the other keys in Setup Mode.
    let in_setup_mode = with(RADEON_RX_7900, lto, false)
        .setup_mode(None)
        .personal_key();
    let plan = plan_with(&catalogue, &in_setup_mode, &[], &[]);
    assert_eq!((refusal(&plan), installed(&plan)), (None, None));

    // The keys of the firmware cannot be read: the detection does not answer either.
    let unread = |card, kernel, secure_boot| {
        let db = "/sys/firmware/efi/efivars/db-d719b2cb-3d3a-4596-a3bc-dad00e67656f";
        with(card, kernel, secure_boot).unreadable(db, ErrorKind::PermissionDenied)
    };
    let plan = plan_with(&catalogue, &unread(RADEON_RX_7900, lto, false), &[], &[]);
    assert_eq!((refusal(&plan), installed(&plan)), (None, None));
    let plan = plan_with(&catalogue, &unread(RADEON_RX_7900, lto, true), &[], &[]);
    assert_eq!((refusal(&plan), installed(&plan)), (None, None));
    let one = |id: &str, reason| NotReady {
        id: id.into(),
        reason,
    };
    let not_ready = Warning::NotReadyForSecureBoot {
        modifications: vec![one(lto, NotReadyReason::Undetermined), one(FEDORA, ToDo)],
        at_next_start: true,
    };
    assert!(plan.warnings.contains(&not_ready), "{:?}", plan.warnings);

    let kernel = "kernel-cachyos-gcc";
    let expected = RefusedKernels {
        kernels: vec![kernel.into()],
        cause: KernelRefusal::Undetermined,
    };
    for machine in [
        with(RTX_5090, kernel, true),
        unread(RTX_5090, kernel, true),
        with(UNKNOWN_NVIDIA, kernel, true),
    ] {
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        assert_eq!(installed(&plan).as_ref(), Some(&expected));
        let told = plan.warnings.iter().find_map(|warning| match warning {
            Warning::RefusedKernels { refused, .. } => Some(refused),
            _ => None,
        });
        assert_eq!(told, Some(&expected));
        let because = RetainedReason::RefusedKernels(expected.clone());
        assert_eq!(*retained_reason(&plan, FEDORA), because);
    }
}

/// The personal key is the right one, but whether it signed the kernels is not known.
#[test]
fn a_kernel_is_not_said_unsigned_if_its_signature_gives_no_answer() {
    let catalogue = catalogue();
    let (lto, gcc) = ("kernel-cachyos-lto", "kernel-cachyos-gcc");
    let signing = "kernel-cachyos-signing";
    let with = |card, kernel, secure_boot, code| {
        let machine = machine(card, V3_FLAGS, secure_boot).personal_key();
        let machine = machine.command(PERSONAL_KEY_CHECK, 0, "");
        let machine = machine.command(&check_of(&catalogue, signing), code, "");
        machine.command(&check_of(&catalogue, kernel), 0, "")
    };
    let to_do = |id: &str| (id.to_owned(), ToDo);
    let unknown = |id: &str| (id.to_owned(), NotReadyReason::Undetermined);
    for secure_boot in [true, false] {
        for (kernel, refused, told) in [
            // The plan signs it.
            (lto, &[][..], vec![]),
            (lto, &[signing], vec![to_do(signing)]),
            (gcc, &[lto], vec![unknown(gcc), to_do(FEDORA)]),
        ] {
            let machine = with(RADEON_RX_7900, kernel, secure_boot, 126);
            let plan = plan_with(&catalogue, &machine, &[], refused);
            assert_eq!((refusal(&plan), installed(&plan)), (None, None));
            assert_eq!(not_ready_in(&plan), told, "{kernel} {refused:?}");
            assert!(!plan.ids_to_run().contains(&FEDORA));
        }
        // Signed by the script of another version of Pixodrome: only this script is to replace.
        let outdated = with(RADEON_RX_7900, lto, secure_boot, 10);
        for refused in [&[][..], &[signing]] {
            let plan = plan_with(&catalogue, &outdated, &[], refused);
            assert_eq!((refusal(&plan), installed(&plan)), (None, None));
            assert_eq!(not_ready_in(&plan), []);
            assert_eq!(plan.ids_to_run().contains(&signing), refused.is_empty());
        }
    }
    // But this script perhaps does not sign the kernel to come.
    let outdated = with(RADEON_RX_7900, gcc, true, 10);
    let plan = plan_with(&catalogue, &outdated, &[lto], &[signing]);
    assert!(plan.ids_to_run().contains(&lto));
    assert_eq!(refusal(&plan), None);
    assert_eq!(not_ready_in(&plan), [to_do(signing)]);

    for (code, cause) in [
        (1, KernelRefusal::NotSigned),
        (10, KernelRefusal::RefusesDriver),
        (126, KernelRefusal::Undetermined),
    ] {
        let machine = with(RTX_5090, gcc, true, code);
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        assert_eq!(installed(&plan).unwrap().cause, cause);
        let kernels = vec![gcc.to_owned()];
        let because = RetainedReason::RefusedKernels(RefusedKernels { kernels, cause });
        assert_eq!(*retained_reason(&plan, FEDORA), because);
    }
}

/// A CachyOS kernel that is there is perhaps signed: nothing says that the kernel is the one of
/// Fedora, nor that this one has to go, even if no kernel of the catalogue suits the processor.
#[test]
fn a_doubt_on_the_key_neither_hides_an_installed_kernel_nor_removes_it() {
    let catalogue = catalogue();
    let other = catalogue.leftovers.iter().find(|l| l.id == OTHER_CACHYOS);
    let other_check = other.unwrap().check.trim().to_owned();
    let with = |flags| {
        let machine = machine(RADEON_RX_7900, flags, true).personal_key();
        machine.command(PERSONAL_KEY_CHECK, 126, "")
    };
    let on_request = |plan: &Plan| {
        let on = &plan.secure_boot.as_ref().unwrap().on;
        on.contains(&SecureBootEffect::CachyosOnRequest)
    };
    let plan = plan_with(&catalogue, &with(V3_FLAGS), &[], &[]);
    assert!(on_request(&plan));
    for flags in [V3_FLAGS, V2_FLAGS, "cx16"] {
        let machine = with(flags).command(&other_check, 0, "");
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        assert!(!on_request(&plan), "{flags}");
        let told = [
            (OTHER_CACHYOS.to_owned(), NotReadyReason::Undetermined),
            (FEDORA.to_owned(), ToDo),
        ];
        assert_eq!(not_ready_in(&plan), told, "{flags}");
    }
}

/// Before Secure Boot is turned on, a doubt is enough to want the kernel of Fedora first, once
/// the user has added it as the plan advises.
#[test]
fn the_kernel_of_fedora_still_comes_before_secure_boot_if_the_key_gives_no_answer() {
    let catalogue = catalogue();
    let machine = machine(RADEON_RX_7900, V3_FLAGS, false).personal_key();
    let machine = machine.command(PERSONAL_KEY_CHECK, 126, "");
    let machine = machine.command(&check_of(&catalogue, "kernel-cachyos-lto"), 0, "");
    let analysis = analysis(&machine, &catalogue);
    let choices = Choices {
        added: vec![FEDORA.into()],
        refused: Vec::new(),
    };
    let plan = compute_plan(&catalogue, &analysis, &choices).unwrap();
    let before = precautions(&catalogue, &analysis, &choices, &plan).unwrap();
    assert_eq!(before.plan.ids_to_run(), [FEDORA]);
}

#[test]
fn nothing_is_said_of_a_refused_kernel_on_a_guess() {
    let catalogue = catalogue();
    let lto = "kernel-cachyos-lto";
    let amd = || machine(RADEON_RX_7900, V3_FLAGS, true);
    let unreadable = amd().unreadable_dir("/sys/firmware/efi/efivars", ErrorKind::PermissionDenied);
    let unreadable = refusing(&catalogue, unreadable, &[lto]);
    let unanswered = amd().command(&check_of(&catalogue, lto), 126, "");
    for machine in [amd(), unreadable, unanswered] {
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        assert_eq!(refusal(&plan), None);
        assert_eq!(*reason(&plan, FEDORA), ExcludedReason::NotSelected);
    }
}

#[test]
fn signing_the_kernel_of_a_dell_takes_no_risk() {
    let catalogue = catalogue();
    let (key, lto) = ("secure-boot-mok", "kernel-cachyos-lto");
    let machine = dell(machine(RADEON_RX_7900, V3_FLAGS, true));
    let machine = refusing(&catalogue, machine, &[lto]);
    let plan = plan_with(&catalogue, &machine, &[], &[]);
    let (_, ways) = refusal(&plan).unwrap();
    assert_eq!(ways[1], sign_kernels());
    let plan = plan_with(&catalogue, &machine, &[key], &[]);
    assert_eq!(set_aside(&plan), [""; 0]);
    let ran = plan.ids_to_run();
    assert!(ran.contains(&key) && ran.contains(&FEDORA), "{ran:?}");
}

#[test]
fn protected_games_comes_first_for_a_refused_kernel_with_performance() {
    let catalogue = catalogue();
    let list = unknown_mok();
    for (card, performance, signed) in [
        (RTX_5090, "nvidia-driver", "nvidia-signed"),
        (GTX_1070, "nvidia-driver-580xx", "nvidia-signed-580xx"),
    ] {
        let gcc = "kernel-cachyos-gcc";
        let nvidia = || refusing(&catalogue, machine(card, V3_FLAGS, true), &[gcc]);
        let applied = || nvidia().command(&check_of(&catalogue, performance), 0, "");
        let protected_games = WayOut::ProtectedGames {
            add: vec![signed.into()],
        };
        let sign_driver = WayOut::SignDriver {
            add: vec![performance.into()],
            setup_mode: true,
        };
        let (stay, off) = (WayOut::StayOnFedora, WayOut::TurnSecureBootOff);
        let ways = |machine: &FakeMachine, added: &[&str]| {
            let plan = plan_with(&catalogue, machine, added, &[]);
            assert!(plan.ids_to_run().contains(&FEDORA));
            refusal(&plan).unwrap().1.to_vec()
        };

        // Both only on request: the driver stays, and nothing invites to the Setup Mode.
        let plan = plan_with(&catalogue, &applied(), &[], &[]);
        let first = [protected_games.clone(), sign_kernels(), off.clone()];
        let expected = refused_kernel(gcc, FedoraDefault::ToRun, &first);
        assert_eq!(plan.warnings[0], expected);
        assert!(
            !plan
                .retained
                .iter()
                .any(|r| r.modification.choice.is_some())
        );
        assert_eq!(blocked_by_the_key(&plan), [""; 0]);
        assert!(plan.ids_to_run().contains(&FEDORA));

        // The new driver brings its own kernel, which becomes the default one.
        let plan = plan_with(&catalogue, &applied(), &[signed], &[]);
        let place = |id: &str| plan.ids_to_run().iter().position(|run| *run == id).unwrap();
        assert!(place(signed) < place(FEDORA));
        assert_eq!(refusal(&plan).unwrap().1, [stay.clone(), off.clone()]);
        // Signing the present one with a key of the firmware changes nothing for the kernel.
        let signing = [sign_kernels(), off.clone()];
        assert_eq!(ways(&applied(), &[performance]), signing);
        assert_eq!(ways(&dell(applied()), &[]), first);
        let plan = plan_with(&catalogue, &applied(), &[], &["secure-boot-mok"]);
        let without = [protected_games.clone(), sign_driver, off.clone()];
        assert_eq!(refusal(&plan).unwrap().1, without);
        // A MOK key already lets the driver load.
        let enrolled = applied().secure_boot(true, Some(&list));
        let loaded = [protected_games.clone(), stay.clone(), off.clone()];
        assert_eq!(ways(&enrolled, &[]), loaded);

        let rpm_fusion = with_rpm_fusion(&catalogue, nvidia());
        let first = [protected_games, sign_kernels(), off.clone()];
        assert_eq!(ways(&rpm_fusion, &[]), first);
        // Without a driver to change, there is nothing else to do.
        assert_eq!(ways(&nvidia(), &[]), [stay.clone(), off.clone()]);
        let free = nvidia().command(&check_of(&catalogue, signed), 0, "");
        assert_eq!(ways(&free, &[]), [stay, off]);
    }
}

/// Without Secure Boot, with what this check finds already applied.
fn machine_with(card: &str, check: &str) -> FakeMachine {
    machine(card, V3_FLAGS, false).command(check, 0, "")
}

#[test]
fn the_fedora_kernel_becomes_the_default_again_only_on_request() {
    let catalogue = catalogue();
    let (fedora, cachyos) = ("kernel-fedora-default", "kernel-cachyos-default");
    for (card, kernel) in [
        (RADEON_RX_7900, "kernel-cachyos-lto"),
        (RTX_5090, "kernel-cachyos-gcc"),
    ] {
        let kernel_check = check_of(&catalogue, kernel);
        let machine = machine_with(card, &kernel_check);
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        assert_eq!(*reason(&plan, fedora), ExcludedReason::NotSelected);
        retained_reason(&plan, cachyos);
        // The CachyOS kernel stays, in the startup menu.
        let plan = plan_with(&catalogue, &machine, &[fedora], &[]);
        assert_eq!(*retained_reason(&plan, fedora), RetainedReason::Chosen);
        retained_reason(&plan, kernel);
        let with = vec![fedora.to_owned()];
        let incompatible = ExcludedReason::Incompatible { with };
        assert_eq!(*reason(&plan, cachyos), incompatible);
        // Each undoes the other: none is said to stay on the system.
        let applied =
            |id| machine_with(card, &kernel_check).command(&check_of(&catalogue, id), 0, "");
        let plan = plan_with(&catalogue, &applied(cachyos), &[fedora], &[]);
        assert_eq!(other_warnings(&plan), []);
        let plan = plan_with(&catalogue, &applied(fedora), &[], &[]);
        retained_reason(&plan, cachyos);
        assert_eq!(other_warnings(&plan), []);
    }
    // After the driver that brings its own kernel, which then stays the default one.
    let machine = machine(RTX_5090, V3_FLAGS, false);
    let plan = plan_with(&catalogue, &machine, &["nvidia-signed", fedora], &[]);
    let place = |id: &str| plan.ids_to_run().iter().position(|run| *run == id);
    assert!(place("nvidia-signed").unwrap() < place(fedora).unwrap());
}

/// Earlier applications wait for a restart.
fn expecting(machine: FakeMachine, modifications: &[&str], unfinished: &[&str]) -> FakeMachine {
    let expected = format!(r#"{{"modifications":{modifications:?},"unfinished":{unfinished:?}}}"#);
    machine.file(EXPECTED_RESTART, &expected)
}

#[test]
fn what_was_just_applied_is_not_undone_before_its_restart() {
    let catalogue = catalogue();
    let cachyos = "kernel-cachyos-default";
    let lto = check_of(&catalogue, "kernel-cachyos-lto");
    let applied = |id| machine_with(RADEON_RX_7900, &lto).command(&check_of(&catalogue, id), 0, "");
    let waiting = || expecting(applied(FEDORA), &[FEDORA], &[]);
    let plan = plan_with(&catalogue, &waiting(), &[], &[]);
    assert!(!plan.ids_to_run().contains(&cachyos));
    let undone = vec![FEDORA.to_owned()];
    let left_out = ExcludedReason::UndoesBeforeRestart { undone };
    assert_eq!(*reason(&plan, cachyos), left_out);

    // The user can ask for it, and the root helper accepts it.
    let machine = waiting();
    let plan = plan_with(&catalogue, &machine, &[cachyos], &[]);
    assert_eq!(*retained_reason(&plan, cachyos), RetainedReason::Chosen);
    let run = |script: &str, limit| machine.run(script, limit);
    let analysis = analysis(&machine, &catalogue);
    assert_eq!(
        objections(&plan.ids_to_run(), &catalogue, &analysis, &run, &run),
        []
    );

    // Already undone, or without a restart to wait for: nothing to protect.
    let undone = expecting(applied(cachyos), &[FEDORA, cachyos], &[]);
    for machine in [undone, applied(FEDORA)] {
        retained_reason(&plan_with(&catalogue, &machine, &[], &[]), cachyos);
    }

    // What it left unfinished does not count any more: it would never be tried again.
    let machine = expecting(applied(FEDORA), &[FEDORA], &[cachyos, "cachyos-settings"]);
    let plan = plan_with(&catalogue, &machine, &[], &[]);
    let Some(Warning::RestartExpected(expected)) = plan.warnings.first() else {
        panic!("{:?}", plan.warnings);
    };
    assert_eq!(expected.unfinished, ["cachyos-settings"]);
}

#[test]
fn a_resumed_preparation_says_whether_a_restart_comes_first() {
    let catalogue = catalogue();
    let check = |id| check_of(&catalogue, id);
    let kernel = "kernel-cachyos-gcc";
    let signed = "nvidia-signed";
    let nvidia = || {
        let machine = machine_with(RTX_5090, &check(kernel));
        machine.command(&check("terra"), 0, "")
    };
    // The driver was replaced, and its key was already there.
    let replaced = with_signed_key(&catalogue, nvidia().command(&check(signed), 0, ""), true);
    let waiting = expecting(replaced, &[signed], &[FEDORA]);
    let before = before_secure_boot(&catalogue, &waiting);
    assert_eq!(before, first(&[FEDORA], true));

    // The failure removed the other driver: this one is still to install.
    let removed = expecting(nvidia(), &[FEDORA], &[signed]).command(&check(FEDORA), 0, "");
    let before = before_secure_boot(&catalogue, &removed);
    assert_eq!(before, first(&[SIGNED_KEY, signed], true));

    // What it undoes is not to finish first, but the rest is.
    let amd = || machine_with(RADEON_RX_7900, &check("kernel-cachyos-lto"));
    let default = expecting(amd(), &["countme"], &["kernel-cachyos-default"]);
    let before = before_secure_boot(&catalogue, &default);
    assert_eq!(before, first(&[FEDORA], true));
    let other = expecting(amd(), &["countme"], &["kernel-cachyos-lts"]);
    let ids = vec!["kernel-cachyos-lts".to_owned()];
    assert_eq!(
        before_secure_boot(&catalogue, &other),
        Err(Obstacle::Unfinished { ids })
    );
}

#[test]
fn outside_the_setup_mode_the_personal_key_waits_with_what_needs_it() {
    let catalogue = catalogue();
    let amd = || machine(RADEON_RX_7900, V3_FLAGS, true);
    let added = ["kernel-cachyos-lto", "secure-boot-key"];
    let awaiting = || ExcludedReason::AwaitingSetupMode {
        key: "secure-boot-key".into(),
    };
    let plan = plan_with(&catalogue, &amd(), &added, &[]);
    let waiting = Vec::from_iter(["secure-boot-key"].into_iter().chain(CACHYOS));
    assert_eq!(set_aside(&plan), waiting);
    for id in waiting {
        assert_eq!(*reason(&plan, id), awaiting(), "{id}");
    }
    assert_eq!(plan.warnings, [setup_mode_needed(&CACHYOS)]);

    // The rest is as without the kernel.
    let ids = |plan: &Plan| -> Vec<String> {
        let retained = plan.retained.iter();
        retained.map(|r| r.modification.id.clone()).collect()
    };
    let no_kernel = plan_with(&catalogue, &amd(), &[], &["kernel-cachyos-lto"]);
    assert_eq!(ids(&plan), ids(&no_kernel));
    assert_eq!(no_kernel.warnings, []);

    // What is already done has nothing to wait for.
    let machine = amd().command("rpm -q kernel-cachyos-lto", 0, "");
    let plan = plan_with(&catalogue, &machine, &added, &[]);
    assert_eq!(delicate(&plan), ["kernel-cachyos-lto", "eac-boot-entry"]);
    // Its default place waits for its signature, and goes to the kernel of Fedora.
    let ways = [
        WayOut::StayOnFedora,
        sign_kernels(),
        WayOut::TurnSecureBootOff,
    ];
    let refused = refused_kernel("kernel-cachyos-lto", FedoraDefault::ToRun, &ways);
    assert_eq!(plan.warnings, [refused, setup_mode_needed(&CACHYOS[1..])]);

    // Without an answer about the key, its commands would fail all the same.
    let machine = amd().failing_command(PERSONAL_KEY_CHECK, ErrorKind::TimedOut);
    let plan = plan_with(&catalogue, &machine, &added, &[]);
    assert_eq!(plan.warnings, [setup_mode_needed(&CACHYOS)]);
}

/// The personal key and these modifications are left out: reaching the Setup Mode
/// could keep this computer from starting.
fn risk_avoided(dependents: &[&str]) -> Warning {
    Warning::RiskySetupModeAvoided {
        key: "secure-boot-key".into(),
        dependents: dependents.iter().map(|id| id.to_string()).collect(),
    }
}

/// A desktop computer whose name this maker gives.
fn dell(machine: FakeMachine) -> FakeMachine {
    machine.made_by("Dell Inc.", "Dell Inc.", 3, "")
}

#[test]
fn asking_for_the_kernel_takes_the_firmware_of_no_maker() {
    let catalogue = catalogue();
    let waiting = CACHYOS.iter().filter(|id| **id != "kernel-cachyos-signing");
    let first = Warning::LocalKeyFirst {
        key: MOK.into(),
        waiting: waiting.map(|id| id.to_string()).collect(),
        kept: vec![],
    };
    let amd = || machine(RADEON_RX_7900, V3_FLAGS, true);
    let unanswered = amd().failing_command(PERSONAL_KEY_CHECK, ErrorKind::TimedOut);
    for machine in [amd(), dell(amd()), unanswered] {
        let plan = plan_with(&catalogue, &machine, &["kernel-cachyos-lto"], &[]);
        assert_eq!(plan.warnings, std::slice::from_ref(&first));
        assert_eq!(delicate(&plan), [MOK]);
        assert_eq!(set_aside(&plan), [""; 0]);
    }
}

#[test]
fn a_dell_gets_the_personal_key_on_request_with_a_warning() {
    let catalogue = catalogue();
    let machine = dell(machine(RADEON_RX_7900, V3_FLAGS, true));
    let key = "secure-boot-key";
    let plan = plan_with(&catalogue, &machine, &[key, "kernel-cachyos-lto"], &[]);
    let risky = Warning::RiskySetupMode { key: key.into() };
    assert_eq!(plan.warnings, [risky, setup_mode_needed(&CACHYOS)]);
    let waiting = Vec::from_iter([key].into_iter().chain(CACHYOS));
    assert_eq!(set_aside(&plan), waiting);
}

#[test]
fn a_dell_that_erases_no_key_has_the_usual_plan() {
    let catalogue = catalogue();
    let machine = |secure_boot| machine(RADEON_RX_7900, V3_FLAGS, secure_boot);
    let lto = "kernel-cachyos-lto";
    let machines: [(&dyn Fn() -> FakeMachine, &[&str]); 3] = [
        (&|| machine(true).command(PERSONAL_KEY_CHECK, 0, ""), &[lto]),
        (&|| machine(false).setup_mode(None), &[lto]),
        (&|| machine(false), &[lto]),
    ];
    for (usual, added) in machines {
        let ids = |machine: FakeMachine| {
            let plan = plan_with(&catalogue, &machine, added, &[]);
            let retained = plan.retained.iter();
            let ids = retained.map(|r| (r.modification.id.clone(), r.state.clone()));
            (ids.collect::<Vec<_>>(), plan.warnings)
        };
        let (retained, warnings) = ids(dell(usual()));
        assert!(retained.iter().any(|(id, _)| id == lto));
        assert_eq!((retained, warnings), ids(usual()));
    }
}

#[test]
fn a_dell_signs_the_driver_that_the_user_adds_with_the_other_key() {
    let catalogue = catalogue();
    let machine = dell(machine(RTX_5090, V3_FLAGS, true));
    let plan = |added: &[&str], refused: &[&str]| plan_with(&catalogue, &machine, added, refused);
    let driver = "nvidia-driver";
    let machine_with_key = dell(self::machine(RTX_5090, V3_FLAGS, true));
    let machine_with_key = machine_with_key.command(PERSONAL_KEY_CHECK, 0, "");
    let with_key = plan_with(&catalogue, &machine_with_key, &[driver], &[]);
    assert_eq!(delicate(&with_key), ["secure-boot-key", driver, "cuda"]);
    let with_mok = plan(&[driver], &[]);
    assert_eq!(delicate(&with_mok), ["secure-boot-mok", driver, "cuda"]);
    assert_eq!(with_mok.warnings, []);
    // Nothing else can sign it.
    let no_mok = plan(&[driver], &["secure-boot-mok"]);
    let warnings = [risk_avoided(&[driver, "cuda"]), Warning::NvidiaFreeDriver];
    assert_eq!(no_mok.warnings, warnings);
    // The user who accepts the risk gets the key that suits protected games.
    let accepted = plan(&[driver, "secure-boot-key"], &[]);
    assert_eq!(set_aside(&accepted), ["secure-boot-key", driver, "cuda"]);
}

#[test]
fn an_enrolled_personal_key_does_not_ask_for_the_setup_mode_again() {
    let catalogue = catalogue();
    let machine = machine(RADEON_RX_7900, V3_FLAGS, true).command(PERSONAL_KEY_CHECK, 0, "");
    let plan = plan_with(&catalogue, &machine, &["kernel-cachyos-lto"], &[]);
    assert_eq!(
        delicate(&plan),
        [
            "secure-boot-key",
            "kernel-cachyos-lto",
            "kernel-cachyos-signing",
            "eac-boot-entry",
        ]
    );
    assert_eq!(set_aside(&plan), [""; 0]);
    assert_eq!(plan.warnings, []);
}

/// The signatures of the kernels are valid, but for the old key: the firmware lost it,
/// or its files are gone, and the plan creates another one.
#[test]
fn a_new_personal_key_signs_the_kernels_again() {
    let catalogue = catalogue();
    let signing = "kernel-cachyos-signing";
    let signed = || {
        machine(RADEON_RX_7900, V3_FLAGS, false)
            .setup_mode(None)
            .command("rpm -q kernel-cachyos-lto", 0, "")
            .command(&check_of(&catalogue, signing), 0, "")
    };
    let to_run = |machine: FakeMachine| -> Vec<String> {
        let plan = plan_with(&catalogue, &machine, &["kernel-cachyos-lto"], &[]);
        let ids = plan.ids_to_run().into_iter();
        let ids = ids.filter(|id| ["secure-boot-key", signing].contains(id));
        ids.map(str::to_owned).collect()
    };
    assert_eq!(to_run(signed()), ["secure-boot-key", signing]);
    // The same if nothing tells whether the key is there: its commands run.
    let key = check_of(&catalogue, "secure-boot-key");
    let unknown = signed().failing_command(&key, ErrorKind::TimedOut);
    assert_eq!(to_run(unknown), ["secure-boot-key", signing]);
    assert_eq!(to_run(signed().command(&key, 0, "")), [""; 0]);
}

fn not_ready(id: &str, reason: NotReadyReason, at_next_start: bool) -> Warning {
    let id = id.into();
    Warning::NotReadyForSecureBoot {
        modifications: vec![NotReady { id, reason }],
        at_next_start,
    }
}

/// The firmware may turn Secure Boot back on once the key is enrolled, and is not asked.
#[test]
fn tells_before_the_enrolment_what_secure_boot_would_refuse() {
    let catalogue = catalogue();
    let signing = "kernel-cachyos-signing";
    let told_with = |machine: FakeMachine, added: &[&str], refused: &[&str]| {
        let plan = plan_with(&catalogue, &machine, added, refused);
        let is_told = |w: &Warning| matches!(w, Warning::NotReadyForSecureBoot { .. });
        plan.warnings.into_iter().find(is_told)
    };
    let told = |machine, refused: &[&str]| told_with(machine, &[], refused);
    // In Setup Mode, the user has asked for the kernel, or for the driver.
    let asked = |machine, refused: &[&str]| told_with(machine, &["kernel-cachyos-lto"], refused);
    let performance = |machine| told_with(machine, &["nvidia-driver"], &[]);
    let amd = || machine(RADEON_RX_7900, V3_FLAGS, false);
    let setup_mode = || amd().setup_mode(None);
    assert_eq!(told(setup_mode(), &[]), None);
    assert_eq!(asked(setup_mode(), &[]), None);
    // The kernel comes with this plan, or is already there.
    let to_sign = Some(not_ready(signing, ToDo, true));
    assert_eq!(asked(setup_mode(), &[signing]), to_sign);
    let lto = |m: FakeMachine| m.command("rpm -q kernel-cachyos-lto", 0, "");
    assert_eq!(asked(lto(setup_mode()), &[signing]), to_sign);
    let kernels = ["kernel-cachyos-lto", "kernel-cachyos-lts", signing];
    assert_eq!(told(setup_mode(), &kernels), None);

    let gcc = |m: FakeMachine| m.command("rpm -q kernel-cachyos", 0, "");
    let nvidia = || gcc(machine(RTX_5090, V3_FLAGS, false));
    let refused = Some(not_ready("kernel-cachyos-gcc", Incompatible, true));
    assert_eq!(performance(nvidia().setup_mode(None)), refused);

    // Built by akmods with the key of another day, which the firmware will not trust.
    let driver = |answer| {
        machine(RTX_5090, V3_FLAGS, false)
            .setup_mode(None)
            .command("rpm -q akmod-nvidia nvidia-driver && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check", 0, "")
            .command(
                "/usr/libexec/pixodrome/pixodrome-driver-key check",
                answer,
                "",
            )
    };
    let other_key = Some(not_ready("nvidia-driver", OtherKey, true));
    assert_eq!(performance(driver(1)), other_key);
    assert_eq!(performance(driver(0)), None);
    // Without an answer, nothing is claimed.
    assert_eq!(performance(driver(126)), None);

    // Secure Boot is on, and the next start would be the first with this kernel.
    let on = || machine(RADEON_RX_7900, V3_FLAGS, true).personal_key();
    let on = || lto(on().command(PERSONAL_KEY_CHECK, 0, ""));
    assert_eq!(told(on(), &[signing, FEDORA]), to_sign);
    // Unless the kernel of Fedora starts instead: here, then once it is so.
    assert_eq!(told(on(), &[signing]), None);
    let fedora = check_of(&catalogue, FEDORA);
    let repaired = nvidia().setup_mode(None).command(&fedora, 0, "");
    assert_eq!(performance(repaired), None);
    let gcc_on = || gcc(machine(RTX_5090, V3_FLAGS, true)).personal_key();
    let gcc_on = || gcc_on().command(PERSONAL_KEY_CHECK, 0, "");
    assert_eq!(told(gcc_on(), &[]), None);
    assert_eq!(told(gcc_on(), &[FEDORA]), refused);
    // Without a personal key, nothing leads to Secure Boot.
    assert_eq!(told(lto(amd()), &[signing]), None);
    assert_eq!(told(nvidia(), &[]), None);
}

/// After the restart, on a firmware that does not turn Secure Boot back on.
#[test]
fn an_enrolled_personal_key_without_secure_boot_is_an_information() {
    let catalogue = catalogue();
    let key = "secure-boot-key";
    let still_off = || Warning::SecureBootStillOff { key: key.into() };
    let enrolled = |card, secure_boot| {
        machine(card, V3_FLAGS, secure_boot)
            .personal_key()
            .command(PERSONAL_KEY_CHECK, 0, "")
    };
    let amd = || enrolled(RADEON_RX_7900, false).command("rpm -q kernel-cachyos-lto", 0, "");
    let signing = "kernel-cachyos-signing";
    let check = check_of(&catalogue, signing);

    let ready = amd().command(&check, 0, "");
    let plan = plan_with(&catalogue, &ready, &[], &[]);
    assert_eq!(plan.warnings, [still_off()]);

    // The kernel is still to sign: the plan does it, unless the user refuses.
    let plan = plan_with(&catalogue, &amd(), &[], &[]);
    assert_eq!(plan.warnings, [still_off()]);
    assert!(plan.ids_to_run().contains(&signing));
    let plan = plan_with(&catalogue, &amd(), &[], &[signing]);
    assert_eq!(
        plan.warnings,
        [not_ready(signing, ToDo, false), still_off()]
    );

    // This one cannot be used with Secure Boot.
    let nvidia = enrolled(RTX_5090, false).command("rpm -q kernel-cachyos", 0, "");
    let plan = plan_with(&catalogue, &nvidia, &[], &["nvidia-driver"]);
    let refused = not_ready("kernel-cachyos-gcc", Incompatible, false);
    assert!(plan.warnings.contains(&refused));

    // Before the restart, only that is expected.
    let expected = r#"{"modifications":["secure-boot-key"]}"#;
    let machine = ready.file("/run/pixodrome-restart.json", expected);
    let plan = plan_with(&catalogue, &machine, &[], &[]);
    let check = Warning::CheckSecureBootAfterRestart { key: key.into() };
    assert_eq!(plan.warnings[1..], [check]);

    let plan = plan_with(&catalogue, &enrolled(RADEON_RX_7900, true), &[], &[]);
    assert_eq!(plan.warnings, []);
}

#[test]
fn a_driver_that_waits_for_the_setup_mode_replaces_nothing() {
    let catalogue = catalogue();
    let bare = || machine(RTX_5090, V3_FLAGS, true);
    let waiting = setup_mode_needed(&["nvidia-driver", "cuda"]);
    let plan = plan_with(&catalogue, &bare(), &["nvidia-driver"], &[]);
    assert_eq!(delicate(&plan), [""; 0]);
    assert_eq!(plan.warnings, [waiting.clone(), Warning::NvidiaFreeDriver]);

    let machine = with_rpm_fusion(&catalogue, bare());
    let plan = plan_with(&catalogue, &machine, &["nvidia-driver"], &[]);
    assert_eq!(plan.warnings, std::slice::from_ref(&waiting));
    let reason = ExcludedReason::AwaitingSetupMode {
        key: "secure-boot-key".into(),
    };
    let by = "nvidia-driver".into();
    assert_eq!(
        *outcome(&plan, RPM_FUSION),
        LeftoverOutcome::LeftInPlace(LeftInPlaceReason::ReplacementExcluded { by, reason })
    );

    let signed = "/usr/libexec/pixodrome/pixodrome-nvidia-signed check open";
    let machine = bare().command(signed, 0, "");
    let plan = plan_with(&catalogue, &machine, &["nvidia-driver"], &[]);
    let id = "nvidia-signed".into();
    assert_eq!(plan.warnings[0], waiting);
    assert!(plan.warnings.contains(&Warning::AppliedKept { id }));
}

#[test]
fn says_why_protected_games_leaves_out_cuda_and_the_kernel() {
    let catalogue = catalogue();
    let machine = machine(RTX_5090, V3_FLAGS, false);
    let added = ["nvidia-signed"];
    let plan = plan_with(&catalogue, &machine, &added, &[]);
    let signed = || "nvidia-signed".to_owned();
    assert_eq!(
        *reason(&plan, "nvidia-driver"),
        ExcludedReason::OtherChoice { retained: signed() }
    );
    let missing = vec!["nvidia-driver".into()];
    assert_eq!(
        *reason(&plan, "cuda"),
        ExcludedReason::MissingPrerequisites { missing }
    );
    let with = vec![signed()];
    assert_eq!(
        reasons(&plan, "kernel-cachyos-gcc"),
        [
            ExcludedReason::NotSelected,
            ExcludedReason::Incompatible { with }
        ]
    );
}

#[test]
fn the_personal_key_names_what_needs_it() {
    let catalogue = catalogue();
    let amd = machine(RADEON_RX_7900, V3_FLAGS, true).command(PERSONAL_KEY_CHECK, 0, "");
    let modifications = ["kernel-cachyos-lto", "kernel-cachyos-signing"];
    let installed = amd
        .copy()
        .command(&check_of(&catalogue, "kernel-cachyos-lto"), 0, "");
    assert_eq!(
        *retained_reason(
            &plan_with(&catalogue, &installed, &[], &[]),
            "secure-boot-key"
        ),
        RetainedReason::NeededBy {
            modifications: modifications.map(String::from).into()
        }
    );
    // Without the kernel, neither the key nor the signing is of any use.
    let no_kernel = plan_with(&catalogue, &amd, &[], &["kernel-cachyos-lto"]);
    assert_eq!(delicate(&no_kernel), ["eac-boot-entry"]);
    let mut excluded = no_kernel.excluded.iter();
    assert!(!excluded.any(|e| e.modification.id == "secure-boot-key"));
}

#[test]
fn refusing_the_preselected_driver_leaves_the_free_one() {
    let catalogue = catalogue();
    for (card, secure_boot, refused) in [
        (RTX_5090, false, "nvidia-driver"),
        (RTX_5090, true, "nvidia-signed"),
        (GTX_1070, false, "nvidia-driver-580xx"),
        (GTX_1070, true, "nvidia-signed-580xx"),
    ] {
        let machine = machine(card, V3_FLAGS, secure_boot);
        assert_eq!(
            other_warnings(&plan_with(&catalogue, &machine, &[], &[])),
            []
        );
        let plan = plan_with(&catalogue, &machine, &[], &[refused]);
        let mut retained = plan.retained.iter();
        assert!(!retained.any(|r| r.modification.choice.is_some()));
        assert_eq!(
            other_warnings(&plan),
            [Warning::NvidiaFreeDriver],
            "{refused}"
        );
    }
    // Nothing to say about a machine without an NVIDIA card.
    let amd = machine(RADEON_RX_7900, V3_FLAGS, false);
    assert_eq!(other_warnings(&plan_with(&catalogue, &amd, &[], &[])), []);
}

const NVIDIA: [&str; 4] = [
    "nvidia-driver",
    "nvidia-driver-580xx",
    "nvidia-signed",
    "nvidia-signed-580xx",
];

/// The net is there even when the driver does not come after all.
#[test]
fn every_nvidia_driver_first_installs_what_replaces_a_missing_module() {
    let catalogue = catalogue();
    for id in NVIDIA {
        let mut all = catalogue.modifications.iter();
        let commands = &all.find(|m| m.id == id).unwrap().commands;
        let position = |start| commands.lines().position(|line| line.starts_with(start));
        let driver = position("/usr/libexec/pixodrome/pixodrome-nvidia-signed").unwrap();
        let nouveau = position("/usr/libexec/pixodrome/pixodrome-nouveau install");
        assert!(nouveau.unwrap() < driver, "{id}");
        // The signed one does it itself.
        let rule = position("/usr/libexec/pixodrome/pixodrome-default-kernel install");
        assert!(
            id.starts_with("nvidia-signed") || rule.unwrap() < driver,
            "{id}"
        );
    }
}

/// Removing Pixodrome would take the plugin of DNF away, and the kernel that starts by default
/// would no longer follow the updates.
#[test]
fn what_chooses_the_default_kernel_keeps_the_plugin_of_dnf() {
    let catalogue = catalogue();
    for id in NVIDIA.into_iter().chain([FEDORA, "kernel-cachyos-default"]) {
        let mut all = catalogue.modifications.iter();
        let commands = &all.find(|m| m.id == id).unwrap().commands;
        let keeps = |line: &str| {
            line.starts_with("dnf mark user -y ") && line.ends_with("libdnf5-plugin-actions")
        };
        assert!(commands.lines().any(keeps), "{id}");
    }
}

/// The root helper accepts this list, whatever driver repairs the display.
#[test]
fn without_its_module_only_an_nvidia_driver_and_what_it_needs_are_left() {
    let catalogue = catalogue();
    for (card, by_itself, others) in [
        (
            RTX_5090,
            "nvidia-driver",
            ["nvidia-driver", "nvidia-signed"],
        ),
        (
            GTX_1070,
            "nvidia-driver-580xx",
            ["nvidia-driver-580xx", "nvidia-signed-580xx"],
        ),
    ] {
        let machine = || {
            machine(card, V3_FLAGS, false)
                .command(DRIVER_MODULE_CHECK, 1, "")
                .command(DRIVER_MODULE_KERNELS, 0, "")
        };
        let review = |plan: &Plan| {
            let (machine, ids) = (machine(), plan.ids_to_run());
            let run = |script: &str, limit| machine.run(script, limit);
            let analysis = analysis(&machine, &catalogue);
            assert_eq!(objections(&ids, &catalogue, &analysis, &run, &run), []);
        };
        let plan = plan_with(&catalogue, &machine(), &[], &[]);
        assert_eq!(plan.ids_to_run(), ["terra", by_itself]);
        review(&plan);
        for driver in others {
            let plan = plan_with(&catalogue, &machine(), &[driver], &[]);
            let ids = plan.ids_to_run();
            assert!(ids.contains(&driver), "{ids:?}");
            assert!(!ids.contains(&EAC) && !ids.contains(&"multimedia-codecs"));
            let missing = Warning::DriverModuleMissing {
                kernels: Some(vec![]),
                repair: Some(driver.into()),
                drivers: vec![],
            };
            assert_eq!(plan.warnings[0], missing);
            review(&plan);
        }
        let plan = plan_with(&catalogue, &machine(), &[], &others);
        assert_eq!(plan.ids_to_run(), [""; 0]);
    }
}

/// The kernel in use may have lost the module of the old driver, or never had it.
#[test]
fn after_a_change_of_card_the_repair_is_the_driver_of_the_new_one() {
    let catalogue = catalogue();
    let in_place = |id| {
        let mut all = catalogue.modifications.iter();
        let driver = all.find(|m| m.id == id).unwrap();
        driver.check_in_place.clone().unwrap()
    };
    for (card, old, terra, signed) in [
        (
            RTX_5090,
            "nvidia-driver-580xx",
            "nvidia-driver",
            "nvidia-signed",
        ),
        (
            GTX_1070,
            "nvidia-driver",
            "nvidia-driver-580xx",
            "nvidia-signed-580xx",
        ),
    ] {
        for (secure_boot, by, expected) in [
            (false, terra, vec!["terra", terra]),
            (true, signed, vec!["terra", SIGNED_KEY, signed]),
        ] {
            let machine = machine(card, V3_FLAGS, secure_boot)
                .command(in_place(old).trim(), 0, "")
                .command(DRIVER_MODULE_CHECK, 1, "")
                .command(DRIVER_MODULE_KERNELS, 0, "");
            let plan = plan_with(&catalogue, &machine, &[], &[]);
            assert_eq!(plan.ids_to_run(), expected);
            let missing = Warning::DriverModuleMissing {
                kernels: Some(vec![]),
                repair: Some(by.into()),
                drivers: vec![],
            };
            assert_eq!(plan.warnings[0], missing);
            let (applied, by) = (old.into(), by.into());
            let replaced = Warning::AppliedReplaced { applied, by };
            assert!(plan.warnings.contains(&replaced), "{:?}", plan.warnings);
        }
    }
}

#[test]
fn never_changes_an_applied_driver_by_itself() {
    let catalogue = catalogue();
    let with = |script: &str, code, secure_boot, added: &[&str], refused: &[&str]| {
        let machine = machine(RTX_5090, V3_FLAGS, secure_boot).command(script, code, "");
        let plan = plan_with(&catalogue, &machine, added, refused);
        let states = plan.retained.iter().map(|r| r.state.clone());
        let applied = states
            .filter(|state| matches!(state, State::Done | State::UpdateAvailable))
            .count();
        (decided(&plan), applied, other_warnings(&plan))
    };
    let driver = "rpm -q akmod-nvidia nvidia-driver && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check";
    let signed = "/usr/libexec/pixodrome/pixodrome-nvidia-signed check open";

    // Secure Boot is on without a key for it: nothing asks for one by itself.
    let (ids, _, warnings) = with(driver, 0, true, &[], &[]);
    assert_eq!(ids, ["eac-boot-entry"]);
    let kept = Warning::AppliedIncompatible {
        applied: "nvidia-driver".into(),
        with: vec!["eac-boot-entry".into()],
    };
    assert_eq!(warnings, [kept]);
    let performance = ["secure-boot-key", "nvidia-driver", "cuda"];
    let (ids, applied, warnings) = with(driver, 0, true, &["nvidia-driver"], &[]);
    assert_eq!((ids, applied), (performance.map(String::from).into(), 1));
    assert_eq!(warnings, [setup_mode_needed(&["cuda"])]);
    for code in [0, 10] {
        let (ids, applied, _) = with(signed, code, false, &[], &[]);
        let protected = ["nvidia-signed", "eac-boot-entry"];
        assert_eq!((ids, applied), (protected.map(String::from).into(), 1));
    }

    // Changing on request replaces the first one, and the plan says so.
    let applied = || "nvidia-driver".to_owned();
    assert_eq!(
        with(driver, 0, true, &["nvidia-signed"], &[]).2,
        [Warning::AppliedReplaced {
            applied: applied(),
            by: "nvidia-signed".into(),
        }]
    );
    let both = ["nvidia-driver", "nvidia-signed"];
    let (ids, _, warnings) = with(driver, 0, false, &[], &both);
    assert_eq!(ids, ["eac-boot-entry"]);
    assert_eq!(
        warnings,
        [
            Warning::AppliedIncompatible {
                applied: applied(),
                with: vec!["eac-boot-entry".into()],
            },
            Warning::AppliedRefused { id: applied() },
        ]
    );
}

const RPM_FUSION: &str = "nvidia-rpmfusion";

/// The driver of RPM Fusion is on this machine.
fn with_rpm_fusion(catalogue: &Catalogue, machine: FakeMachine) -> FakeMachine {
    with_rpm_fusion_answer(catalogue, machine, 0)
}

/// The check of this driver ends with this code.
fn with_rpm_fusion_answer(catalogue: &Catalogue, machine: FakeMachine, code: i32) -> FakeMachine {
    let mut leftovers = catalogue.leftovers.iter();
    let leftover = leftovers.find(|l| l.id == RPM_FUSION).unwrap();
    machine.command(leftover.check.trim(), code, "")
}

#[test]
fn never_replaces_the_driver_of_rpm_fusion_by_itself() {
    let catalogue = catalogue();
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let [driver, signed, cuda] =
            ["nvidia-driver", "nvidia-signed", "cuda"].map(|id| format!("{id}{suffix}"));
        for (secure_boot, unknown_key) in [(false, false), (true, false), (true, true)] {
            let list = unknown_mok();
            let bare = || {
                machine(card, V3_FLAGS, secure_boot)
                    .secure_boot(secure_boot, unknown_key.then_some(&list[..]))
            };
            let case = format!("{card}, {secure_boot}, {unknown_key}");
            let plan = plan_with(&catalogue, &with_rpm_fusion(&catalogue, bare()), &[], &[]);
            let mut retained = plan.retained.iter();
            assert!(!retained.any(|r| r.modification.choice.is_some()), "{case}");
            // In particular, no word of the free driver.
            assert_eq!(other_warnings(&plan), [], "{case}");
            let leftover = RPM_FUSION.to_owned();
            assert_eq!(
                *reason(&plan, &driver),
                ExcludedReason::LeftoverInPlace { leftover },
                "{case}"
            );
            // Its module, signed on the machine, could not be loaded there.
            let mut excluded = plan.excluded.iter();
            let entry = excluded.find(|e| e.modification.id == "eac-boot-entry");
            let entry = entry.unwrap();
            let leftovers = vec![RPM_FUSION.to_owned()];
            let incompatible = ExcludedReason::LeftoverIncompatible { leftovers };
            if unknown_key {
                assert_eq!(entry.other_reasons, [incompatible], "{case}");
            } else {
                assert_eq!(entry.reason, incompatible, "{case}");
            }
            let missing = vec![driver.clone()];
            assert_eq!(
                *reason(&plan, &cuda),
                ExcludedReason::MissingPrerequisites { missing },
                "{case}"
            );
            let leftover = RPM_FUSION.to_owned();
            let expected = if unknown_key {
                self::unknown_key(Some(REMOVAL))
            } else {
                ExcludedReason::LeftoverInPlace { leftover }
            };
            assert_eq!(*reason(&plan, &signed), expected, "{case}");
            let candidates = vec![driver.clone(), signed.clone()];
            let [planned] = &plan.leftovers[..] else {
                panic!("{case}: {:?}", plan.leftovers);
            };
            assert_eq!(planned.leftover.id, RPM_FUSION);
            assert_eq!(
                planned.outcome,
                LeftoverOutcome::LeftInPlace(LeftInPlaceReason::OnlyOnRequest { candidates }),
                "{case}"
            );
            // Without it, a driver is retained as before, unless it takes the personal key.
            let plan = plan_with(&catalogue, &bare(), &[], &[]);
            let decided = decided(&plan);
            assert!(
                decided.contains(&driver) || decided.contains(&signed) || unknown_key,
                "{case}"
            );
        }
    }
}

#[test]
fn performance_replaces_the_driver_of_rpm_fusion_and_keeps_its_enrolled_key() {
    let catalogue = catalogue();
    let list = unknown_mok();
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let [driver, cuda] = ["nvidia-driver", "cuda"].map(|id| format!("{id}{suffix}"));
        // The answer about the driver, Secure Boot, an unknown key, what the user
        // decides besides the driver, and the key that is retained.
        type Case<'c> = (
            i32,
            bool,
            bool,
            &'c [&'c str],
            &'c [&'c str],
            Option<&'c str>,
        );
        let (key, mok) = ("secure-boot-key", "secure-boot-mok");
        let cases: [Case; 9] = [
            (0, false, false, &[], &[], None),
            (0, false, true, &[], &[], None),
            (0, true, true, &[], &[], Some(mok)),
            // No key is enrolled yet, or the user prefers the other one.
            (0, true, false, &[], &[], Some(key)),
            (0, true, true, &[key], &[], Some(key)),
            (0, true, true, &[], &[mok], Some(key)),
            (0, true, false, &[mok], &[], Some(mok)),
            // The driver is not there, or perhaps not.
            (1, true, true, &[], &[], Some(key)),
            (126, true, true, &[], &[], Some(key)),
        ];
        for (code, secure_boot, enrolled, added, refused, expected) in cases {
            let case = format!("{driver}, {code}, {enrolled}, {added:?}, {refused:?}");
            let bare = machine(card, V3_FLAGS, secure_boot)
                .secure_boot(secure_boot, enrolled.then_some(&list[..]));
            let machine = with_rpm_fusion_answer(&catalogue, bare, code);
            let added = [&[driver.as_str()], added].concat();
            let plan = plan_with(&catalogue, &machine, &added, refused);
            let mut ids = Vec::from_iter(expected);
            ids.extend([driver.as_str(), cuda.as_str()]);
            let ids_of_plan = decided(&plan);
            let without_kernel = ids_of_plan.iter().filter(|id| !id.starts_with("kernel"));
            assert_eq!(Vec::from_iter(without_kernel), ids, "{case}");
            let by = driver.clone();
            // The personal key needs the Setup Mode: nothing is replaced before.
            if expected == Some(key) {
                assert_eq!(set_aside(&plan), ids, "{case}");
                let waiting = setup_mode_needed(&ids[1..]);
                let free = (code != 0).then_some(Warning::NvidiaFreeDriver);
                let warnings = Vec::from_iter([waiting].into_iter().chain(free));
                assert_eq!(other_warnings(&plan), warnings, "{case}");
                let reason = ExcludedReason::AwaitingSetupMode { key: key.into() };
                let left = match code {
                    0 => LeftInPlaceReason::ReplacementExcluded { by, reason },
                    126 => LeftInPlaceReason::Undetermined(UndeterminedReason::CheckNotRun),
                    _ => continue,
                };
                let left = LeftoverOutcome::LeftInPlace(left);
                assert_eq!(*outcome(&plan, RPM_FUSION), left, "{case}");
                continue;
            }
            // Nor before the key that signs the new one is confirmed.
            if secure_boot {
                assert_eq!(after_the_local_key(&plan), ids[1..], "{case}");
                let told = other_warnings(&plan);
                assert!(
                    matches!(told[..], [Warning::LocalKeyFirst { .. }]),
                    "{case}"
                );
                continue;
            }
            assert_eq!(other_warnings(&plan), [], "{case}");
            assert_eq!(
                *outcome(&plan, RPM_FUSION),
                LeftoverOutcome::Replaced { by },
                "{case}"
            );
        }
    }
}

#[test]
fn performance_keeps_the_enrolled_key_once_applied() {
    let catalogue = catalogue();
    let list = unknown_mok();
    let (key, mok) = ("secure-boot-key", "secure-boot-mok");
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let driver = format!("nvidia-driver{suffix}");
        let driver = driver.as_str();
        let check = format!(
            "rpm -q akmod-nvidia{suffix} nvidia-driver{suffix} && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check"
        );
        let enrolled = || {
            let machine = machine(card, V3_FLAGS, true).secure_boot(true, Some(&list));
            with_rpm_fusion_answer(&catalogue, machine, 1)
        };
        let keys = |plan: &Plan| -> Vec<String> {
            let ids = decided(plan).into_iter();
            ids.filter(|id| id.starts_with("secure-boot")).collect()
        };

        // The user switches, then comes back once it is done.
        let before = with_rpm_fusion(&catalogue, enrolled());
        let first = plan_with(&catalogue, &before, &[driver], &[]);
        assert_eq!(keys(&first), [mok]);
        let after = enrolled().command(&check, 0, "");
        let next = plan_with(&catalogue, &after, &[], &[]);
        assert_eq!(keys(&next), [mok]);
        assert_eq!(
            *retained_reason(&next, driver),
            RetainedReason::AlreadyApplied
        );
        // Not a word of RPM Fusion.
        let modifications = vec![driver.to_owned()];
        assert_eq!(
            *retained_reason(&next, mok),
            RetainedReason::NeededBy { modifications }
        );
        assert!(next.leftovers.is_empty());
        assert_eq!(next.warnings, []);
        // These remain impossible with this key, unless the user asks for the driver.
        assert_eq!(*reason(&next, "eac-boot-entry"), unknown_key(None));
        let signed = format!("nvidia-signed{suffix}");
        assert_eq!(*reason(&next, &signed), unknown_key(Some(REMOVAL)));

        for (added, refused, expected) in [
            (&[driver][..], &[][..], mok),
            (&[key], &[], key),
            (&[driver, key], &[], key),
            (&[driver], &[mok], key),
            (&[], &[key], mok),
        ] {
            let plan = plan_with(&catalogue, &after, added, refused);
            assert_eq!(keys(&plan), [expected], "{added:?}, {refused:?}");
            assert!(delicate(&plan).contains(&driver.to_owned()));
        }

        // In every other case, the choice of the key does not change.
        let unanswered = enrolled().failing_command(&check, ErrorKind::TimedOut);
        for machine in [enrolled(), unanswered] {
            assert_eq!(keys(&plan_with(&catalogue, &machine, &[], &[])), [""; 0]);
            assert_eq!(
                keys(&plan_with(&catalogue, &machine, &[driver], &[])),
                [key]
            );
        }
        let without_mok = after.secure_boot(true, None);
        let plan = plan_with(&catalogue, &without_mok, &[], &[]);
        assert_eq!(keys(&plan), [""; 0]);
        let without_secure_boot = without_mok.secure_boot(false, Some(&list));
        let plan = plan_with(&catalogue, &without_secure_boot, &[], &[]);
        assert_eq!(keys(&plan), [""; 0]);
    }
}

/// The one that the documentation of Fedora has the user enrol, or that Pixodrome asked for.
#[test]
fn the_local_key_that_is_enrolled_is_used_again() {
    let catalogue = catalogue();
    let list = enrolled_local_key();
    let (key, mok) = ("secure-boot-key", "secure-boot-mok");
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let driver = format!("nvidia-driver{suffix}");
        let driver = driver.as_str();
        let signed = format!("nvidia-signed{suffix}");
        let enrolled = || {
            machine(card, V3_FLAGS, true)
                .secure_boot(true, Some(&list))
                .local_key()
        };
        // Without a driver, the user chooses it, as with any unknown key.
        let plan = plan_with(&catalogue, &enrolled(), &[], &[]);
        assert_eq!(delicate(&plan), [""; 0]);
        let to_play = Warning::ProtectedGamesOnRequest {
            add: vec![signed.clone()],
        };
        assert_eq!(plan.warnings, [to_play, Warning::NvidiaFreeDriver]);
        assert_eq!(*reason(&plan, &signed), unknown_key(Some(REMOVAL)));

        let plan = plan_with(&catalogue, &enrolled(), &[driver], &[]);
        assert!(delicate(&plan).contains(&mok.to_owned()), "{suffix}");
        assert_eq!(set_aside(&plan), [""; 0]);
        let list = plan.ids_to_run();
        assert!(list.contains(&driver) && !list.contains(&mok), "{list:?}");
        // The root helper finds it too, but not if akmods made another key since.
        const ROOT_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-signatures enrolled /etc/pki/akmods/certs/public_key.der";
        let refused = |machine: &FakeMachine| {
            let run = |script: &str, limit| machine.run(script, limit);
            objections(&list, &catalogue, &analyse(machine).unwrap(), &run, &run)
        };
        assert_eq!(refused(&enrolled().command(ROOT_CHECK, 0, "")), []);
        let missing = Objection::MissingPrerequisite {
            id: driver.into(),
            candidates: vec![key.into(), mok.into()],
        };
        for code in [1, 126] {
            // Whatever the copy says.
            let changed = enrolled().command(ROOT_CHECK, code, "");
            assert_eq!(refused(&changed), std::slice::from_ref(&missing));
        }

        // The user can still ask for the other key, or for the other driver. What is there
        // is then not said to be in the way.
        let in_the_way = |plan: &Plan| {
            let mut warnings = plan.warnings.iter();
            warnings.any(|w| matches!(w, Warning::AppliedIncompatible { .. }))
        };
        let plan = plan_with(&catalogue, &enrolled(), &[driver, key], &[]);
        assert_eq!(set_aside(&plan)[0], key);
        assert!(!in_the_way(&plan));
        let plan = plan_with(&catalogue, &enrolled(), &[&signed], &[]);
        assert_eq!(delicate(&plan), [SIGNED_KEY, &signed, REMOVAL]);
        assert!(!in_the_way(&plan));

        // A personal key that is already in the firmware stays the first.
        let both = enrolled().command(PERSONAL_KEY_CHECK, 0, "");
        let plan = plan_with(&catalogue, &both, &[driver], &[]);
        assert!(delicate(&plan).contains(&key.to_owned()));
        assert!(!in_the_way(&plan));
    }
}

/// The driver that the former key signed still works: only the next one would be refused.
#[test]
fn a_local_key_made_again_is_to_enrol_without_a_false_alarm() {
    let catalogue = catalogue();
    let driver_check = "rpm -q akmod-nvidia nvidia-driver && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check";
    let with_signer = |code| {
        machine(RTX_5090, V3_FLAGS, true)
            .secure_boot(true, Some(&enrolled_local_key()))
            .bytes(LOCAL_KEY, b"another certificate")
            .bytes(FORMER_LOCAL_KEY, LOCAL_CERTIFICATE)
            .command(LOCAL_KEY_CHECK, 1, "")
            .command(driver_check, 0, "")
            .command(DRIVER_KEY_CHECK, code, "")
    };
    let missing = |plan: &Plan| {
        let mut warnings = plan.warnings.iter();
        warnings.any(|w| matches!(w, Warning::NvidiaKeyMissing { .. }))
    };
    let plan = plan_with(&catalogue, &with_signer(0), &[], &[]);
    assert!(!missing(&plan));
    assert!(plan.ids_to_run().contains(&"secure-boot-mok"));
    assert!(missing(&plan_with(&catalogue, &with_signer(1), &[], &[])));

    // What the kernel in use accepts counts more than any list of keys.
    let accepted = with_signer(1).command(DRIVER_SIGNATURE_CHECK, 0, "");
    assert!(!missing(&plan_with(&catalogue, &accepted, &[], &[])));
    // Perhaps the key of today signed this driver: building it again is only for later, if this
    // key is not enough.
    let refused = with_signer(1).command(DRIVER_SIGNATURE_CHECK, 1, "");
    let plan = plan_with(&catalogue, &refused, &[], &[]);
    let expected = Warning::NvidiaKeyMissing {
        driver: "nvidia-driver".into(),
        keys: vec!["secure-boot-key".into(), "secure-boot-mok".into()],
        planned_key: Some("secure-boot-mok".into()),
        replaced_by: None,
        replaced_later: false,
        ways: vec![
            WayOut::ProtectedGames {
                add: vec!["nvidia-signed".into()],
            },
            WayOut::TurnSecureBootOff,
        ],
        rebuild_once_accepted: Some(REBUILD_DRIVER),
    };
    assert!(plan.warnings.contains(&expected), "{:?}", plan.warnings);
}

/// The packages of the driver are there, but not its module: it is repaired, and neither
/// the other driver nor another key takes the place of what is there.
#[test]
fn a_driver_without_its_module_is_repaired_and_not_replaced() {
    let catalogue = catalogue();
    let list = unknown_mok();
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let driver = format!("nvidia-driver{suffix}");
        let packages = format!("rpm -q akmod-nvidia{suffix} nvidia-driver{suffix}");
        let without_module = |secure_boot| {
            machine(card, V3_FLAGS, secure_boot)
                .secure_boot(secure_boot, secure_boot.then_some(&list))
                .command(&packages, 0, "")
        };
        for (secure_boot, keys) in [(false, &[][..]), (true, &["secure-boot-mok"])] {
            let plan = plan_with(&catalogue, &without_module(secure_boot), &[], &[]);
            let state = |id: &str| {
                let mut retained = plan.retained.iter();
                retained
                    .find(|r| r.modification.id == id)
                    .map(|r| r.state.clone())
            };
            assert_eq!(state(&driver), Some(State::ToDo), "{secure_boot}");
            let ids = decided(&plan);
            assert!(!ids.contains(&format!("nvidia-signed{suffix}")), "{ids:?}");
            let retained = ids.iter().filter(|id| id.starts_with("secure-boot"));
            assert_eq!(Vec::from_iter(retained), keys);
        }
        // It stays if the user refuses the repair.
        let plan = plan_with(&catalogue, &without_module(false), &[], &[&driver]);
        let id = driver.clone();
        assert!(plan.warnings.contains(&Warning::AppliedRefused { id }));
    }
}

#[test]
fn performance_keeps_the_personal_key_already_in_the_firmware() {
    let catalogue = catalogue();
    let list = unknown_mok();
    let (key, mok) = ("secure-boot-key", "secure-boot-mok");
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let driver = format!("nvidia-driver{suffix}");
        let driver = driver.as_str();
        let driver_check = format!(
            "rpm -q akmod-nvidia{suffix} nvidia-driver{suffix} && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check"
        );
        let with_key = || {
            machine(card, V3_FLAGS, true)
                .secure_boot(true, Some(&list))
                .command(PERSONAL_KEY_CHECK, 0, "")
        };
        // While switching from RPM Fusion, then once it is done.
        let before = with_rpm_fusion(&catalogue, with_key());
        let after = with_rpm_fusion_answer(&catalogue, with_key(), 1);
        let after = after.command(&driver_check, 0, "");
        for machine in [before, after] {
            for (added, refused, expected) in [
                (&[driver][..], &[][..], key),
                // An explicit choice still wins.
                (&[driver, mok], &[], mok),
                (&[driver], &[key], mok),
            ] {
                let plan = plan_with(&catalogue, &machine, added, refused);
                let mut ids = decided(&plan);
                assert!(ids.contains(&driver.to_owned()));
                ids.retain(|id| id.starts_with("secure-boot"));
                assert_eq!(ids, [expected], "{driver}, {added:?}, {refused:?}");
            }
        }
    }
}

/// Its key is needed no more once the driver of Universal Blue is there.
const REMOVAL: &str = "akmods-key-removal";

/// The key that Secure Boot needs for the driver of Universal Blue.
const SIGNED_KEY: &str = "universal-blue-key";

/// The driver "Performance" is there, and only root reads the key that would sign it: the kernel
/// in use tells that Secure Boot refuses it, whatever the lists of keys say.
#[test]
fn a_driver_that_secure_boot_refuses_gives_one_warning_with_the_ways_out() {
    let catalogue = catalogue();
    let list = unknown_mok();
    for (card, driver, signed) in [
        (RTX_5090, "nvidia-driver", "nvidia-signed"),
        (GTX_1070, "nvidia-driver-580xx", "nvidia-signed-580xx"),
    ] {
        let applied = |answer| {
            machine(card, V3_FLAGS, true)
                .command(&check_of(&catalogue, driver), 0, "")
                .command(DRIVER_KEY_CHECK, i32::from(answer != 0), "")
                .command(DRIVER_SIGNATURE_CHECK, answer, "")
        };
        let told = |machine: &FakeMachine, added: &[&str], refused: &[&str]| {
            let plan = plan_with(&catalogue, machine, added, refused);
            let warnings = plan.warnings.into_iter();
            Vec::from_iter(warnings.filter_map(|warning| match warning {
                Warning::NvidiaKeyMissing {
                    driver: named,
                    planned_key,
                    replaced_by,
                    ways,
                    rebuild_once_accepted,
                    ..
                } => {
                    assert_eq!(named, driver);
                    // The plan does not know which key signed it, or whether one did: the key of
                    // today may not be enough. Said once, and only of a driver that stays.
                    let signs = |way: &WayOut| matches!(way, WayOut::SignDriver { .. });
                    let rebuilds = |way: &WayOut| matches!(way, WayOut::RebuildDriver { .. });
                    let asks = planned_key.is_some() || ways.iter().any(signs);
                    let asks = asks && replaced_by.is_none();
                    assert_eq!(
                        rebuild_once_accepted,
                        (asks && !ways.iter().any(rebuilds)).then_some(REBUILD_DRIVER)
                    );
                    Some((planned_key, ways))
                }
                Warning::NotReadyForSecureBoot { modifications, .. } => {
                    assert!(modifications.iter().all(|m| m.id != driver), "told twice");
                    None
                }
                _ => None,
            }))
        };
        let protected_games = WayOut::ProtectedGames {
            add: vec![signed.into()],
        };
        let sign = |setup_mode| WayOut::SignDriver {
            add: vec![driver.into()],
            setup_mode,
        };
        let rebuild = WayOut::RebuildDriver {
            command: REBUILD_DRIVER,
        };
        let off = WayOut::TurnSecureBootOff;

        // Most often, the MOK screen was missed: its code comes before the Setup Mode.
        let mok = "secure-boot-mok";
        let ask_again = WayOut::SignDriver {
            add: vec![mok.into()],
            setup_mode: false,
        };
        let ways = vec![protected_games.clone(), ask_again, sign(true), off.clone()];
        assert_eq!(told(&applied(1), &[], &[]), [(None, ways)]);
        // The firmware settings can be avoided.
        let ways = vec![protected_games.clone(), sign(false), off.clone()];
        assert_eq!(told(&dell(applied(1)), &[], &[]), [(None, ways)]);
        // What the plan already does is not proposed again, nor what cannot be with it.
        let ways = vec![off.clone()];
        let asked = Some(mok.to_owned());
        assert_eq!(told(&applied(1), &[mok], &[]), [(asked, ways)]);
        // Replaced in this pass, it needs no key: the one of the new driver is told.
        let new = Some(SIGNED_KEY.to_owned());
        assert_eq!(
            told(&applied(1), &[signed], &[]),
            [(new, vec![off.clone()])]
        );

        // The personal key is there: only this driver has the one of another day.
        let enrolled = || applied(1).personal_key().command(PERSONAL_KEY_CHECK, 0, "");
        let ways = vec![protected_games.clone(), rebuild.clone(), off.clone()];
        assert_eq!(told(&enrolled(), &[], &[]), [(None, ways)]);
        // A MOK key is, perhaps the one of akmods: the plan asks for it again.
        let unknown = applied(1).secure_boot(true, Some(&list));
        let ways = vec![protected_games.clone(), rebuild.clone(), off.clone()];
        assert_eq!(told(&unknown, &[], &[]), [(Some(mok.to_owned()), ways)]);

        // Accepted, requested, or without an answer: nothing is claimed. Nor without Secure Boot.
        for answer in [0, 10, 126] {
            assert_eq!(told(&applied(answer), &[], &[]), []);
        }
        assert_eq!(told(&applied(1).secure_boot(false, None), &[], &[]), []);
        // Another part of the computer already says that the driver has to come back.
        let missing = applied(1).command(DRIVER_MODULE_CHECK, 1, "");
        let missing = missing.command(DRIVER_MODULE_KERNELS, 0, "");
        assert_eq!(told(&missing, &[], &[]), []);
        // A restart is awaited for this driver: the module in use is perhaps the former one.
        let expected = format!(r#"{{"modifications":["{driver}"]}}"#);
        let waits = applied(1).file("/run/pixodrome-restart.json", &expected);
        assert_eq!(told(&waits, &[], &[]), []);
        // Root left the certificate of this key for everyone: it is known not to be enrolled
        // yet, and it still only waits for the MOK screen.
        let known = |machine: FakeMachine| {
            let machine = machine.bytes(LOCAL_KEY, LOCAL_CERTIFICATE);
            machine.command(LOCAL_KEY_CHECK, 1, "")
        };
        assert_eq!(told(&known(applied(10)), &[], &[]), []);
        let waits = known(applied(126)).file("/run/pixodrome-restart.json", &expected);
        assert_eq!(told(&waits, &[], &[]), []);
        assert_eq!(told(&known(applied(126)), &[], &[]).len(), 1);
    }
}

#[test]
fn a_leftover_driver_that_secure_boot_refuses_is_told_too() {
    let catalogue = catalogue();
    let mok = "secure-boot-mok";
    let told = |machine: FakeMachine, added: &[&str]| {
        let machine = with_rpm_fusion(&catalogue, machine).command(DRIVER_SIGNATURE_CHECK, 1, "");
        let plan = plan_with(&catalogue, &machine, added, &[]);
        let mut warnings = plan.warnings.into_iter();
        warnings.find(|warning| matches!(warning, Warning::NvidiaKeyMissing { .. }))
    };
    let expected = |planned: bool, ways: &[WayOut], rebuild: bool| {
        Some(Warning::NvidiaKeyMissing {
            driver: RPM_FUSION.into(),
            keys: vec!["secure-boot-key".into(), mok.into()],
            planned_key: planned.then(|| mok.into()),
            replaced_by: None,
            replaced_later: false,
            ways: [ways, &[WayOut::TurnSecureBootOff]].concat(),
            rebuild_once_accepted: rebuild.then_some(REBUILD_DRIVER),
        })
    };
    let protected_games = WayOut::ProtectedGames {
        add: vec!["nvidia-signed".into()],
    };
    // The same akmods builds it, and signs it with the same key.
    let accept = WayOut::SignDriver {
        add: vec![mok.into()],
        setup_mode: false,
    };
    let rebuild = WayOut::RebuildDriver {
        command: REBUILD_DRIVER,
    };
    let computer = || machine(RTX_5090, V3_FLAGS, true);
    let ways = [protected_games.clone(), accept.clone()];
    assert_eq!(told(computer(), &[]), expected(false, &ways, true));
    assert_eq!(told(computer(), &[mok]), expected(true, &[], true));
    // Perhaps this key, and then it did not sign this driver.
    let unknown = computer().secure_boot(true, Some(&unknown_mok()));
    let ways = [protected_games, accept, rebuild];
    assert_eq!(told(unknown, &[]), expected(false, &ways, false));
    // The key of today is accepted: another one signed this driver, and this is the repair.
    let enrolled = computer().secure_boot(true, Some(&enrolled_local_key()));
    let [protected_games, _, rebuild] = ways;
    let ways = [protected_games.clone(), rebuild];
    let enrolled = told(enrolled.local_key(), &[]);
    assert_eq!(enrolled, expected(false, &ways, false));
    // The former one is, and not the one of today: building again would do nothing before.
    let replaced = computer()
        .secure_boot(true, Some(&enrolled_local_key()))
        .bytes(LOCAL_KEY, b"another certificate")
        .bytes(FORMER_LOCAL_KEY, LOCAL_CERTIFICATE)
        .command(LOCAL_KEY_CHECK, 1, "");
    let accept = WayOut::SignDriver {
        add: vec![mok.into()],
        setup_mode: false,
    };
    let ways = [protected_games, accept];
    assert_eq!(told(replaced, &[]), expected(false, &ways, true));
}

/// A kernel of CachyOS that the personal key signed refuses the driver, and this is already told.
#[test]
fn a_kernel_that_refuses_the_driver_is_the_only_warning() {
    let catalogue = catalogue();
    let machine = || {
        machine(RTX_5090, V3_FLAGS, true)
            .personal_key()
            .command(&check_of(&catalogue, "kernel-cachyos-gcc"), 0, "")
            .command(PERSONAL_KEY_CHECK, 0, "")
            .command(&check_of(&catalogue, "kernel-cachyos-signing"), 0, "")
            .command(&check_of(&catalogue, "nvidia-driver"), 0, "")
            .command(DRIVER_SIGNATURE_CHECK, 1, "")
    };
    let count = |machine: FakeMachine| {
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        let warnings = plan.warnings.iter();
        let about = warnings.filter(|w| {
            matches!(
                w,
                Warning::NvidiaKeyMissing { .. } | Warning::RefusedKernels { .. }
            )
        });
        about.count()
    };
    assert_eq!(count(machine().command(DRIVER_KEY_CHECK, 0, "")), 1);
    // The driver itself has another key: the kernel of Fedora would refuse it too.
    assert_eq!(count(machine().command(DRIVER_KEY_CHECK, 1, "")), 2);
}

/// Its check, for a key that is enrolled or not.
fn with_signed_key(catalogue: &Catalogue, machine: FakeMachine, enrolled: bool) -> FakeMachine {
    machine.command(&check_of(catalogue, SIGNED_KEY), i32::from(!enrolled), "")
}

fn check_of(catalogue: &Catalogue, id: &str) -> String {
    let mut modifications = catalogue.modifications.iter();
    let modification = modifications.find(|m| m.id == id).unwrap();
    modification.check.as_ref().unwrap().trim().to_owned()
}

#[test]
fn asks_for_the_missing_key_of_the_signed_driver_and_nothing_else() {
    let catalogue = catalogue();
    for (card, signed) in [
        (RTX_5090, "nvidia-signed"),
        (GTX_1070, "nvidia-signed-580xx"),
    ] {
        let key_check = check_of(&catalogue, SIGNED_KEY);
        let missing = |planned: bool, ways: &[WayOut]| Warning::NvidiaKeyMissing {
            driver: signed.into(),
            keys: vec![SIGNED_KEY.into()],
            planned_key: planned.then(|| SIGNED_KEY.into()),
            replaced_by: None,
            replaced_later: false,
            ways: [ways, &[WayOut::TurnSecureBootOff]].concat(),
            // Its key is known: nothing is built here.
            rebuild_once_accepted: None,
        };
        let accept = WayOut::SignDriver {
            add: vec![signed.into()],
            setup_mode: false,
        };
        let installed = |secure_boot, code| {
            machine(card, V3_FLAGS, secure_boot).command(&check_of(&catalogue, signed), code, "")
        };
        let states = |plan: &Plan| {
            let mut states = [signed, SIGNED_KEY].map(|id| {
                let mut retained = plan.retained.iter();
                retained
                    .find(|r| r.modification.id == id)
                    .map(|r| r.state.clone())
            });
            states.each_mut().map(Option::take)
        };

        // Up to date or not, the driver is there: only its key is to ask for.
        for code in [0, 11, 12] {
            let shown = with_signed_key(&catalogue, installed(true, code), false);
            let plan = plan_with(&catalogue, &shown, &[], &[]);
            assert_eq!(delicate(&plan), [SIGNED_KEY, signed, "eac-boot-entry"]);
            assert_eq!(states(&plan)[1], Some(State::ToDo));
            assert_eq!(states(&plan)[0] == Some(State::Done), code == 0);
            assert_eq!(plan.warnings, [missing(true, &[])]);

            // Refusing it brings no other driver, nor any word of the free one.
            let plan = plan_with(&catalogue, &shown, &[], &[SIGNED_KEY]);
            let mut retained = plan.retained.iter();
            assert!(!retained.any(|r| r.modification.choice.is_some()));
            let kept = Warning::AppliedKept { id: signed.into() };
            assert_eq!(plan.warnings, [missing(false, &[]), kept]);
        }

        // The kernel in use tells more than the lists of keys: it was signed again, for example.
        for (answer, expected) in [(0, vec![]), (1, vec![missing(true, &[])])] {
            let shown = with_signed_key(&catalogue, installed(true, 0), false);
            let shown = shown.command(DRIVER_SIGNATURE_CHECK, answer, "");
            assert_eq!(plan_with(&catalogue, &shown, &[], &[]).warnings, expected);
        }

        // Enrolled, or without any answer: no alarm.
        let shown = with_signed_key(&catalogue, installed(true, 0), true);
        let plan = plan_with(&catalogue, &shown, &[], &[]);
        assert_eq!(states(&plan), [Some(State::Done), Some(State::Done)]);
        assert_eq!(plan.warnings, []);
        for silent in [
            installed(true, 0).command(&key_check, 126, ""),
            installed(true, 0).command(&key_check, 126, "bash: mokutil: command not found"),
            installed(true, 0).failing_command(&key_check, ErrorKind::TimedOut),
        ] {
            let plan = plan_with(&catalogue, &silent, &[], &[]);
            assert_eq!(delicate(&plan), [SIGNED_KEY, signed, "eac-boot-entry"]);
            assert_eq!(states(&plan)[0], Some(State::Done));
            assert!(matches!(states(&plan)[1], Some(State::Undetermined { .. })));
            assert_eq!(plan.warnings, []);
        }

        // Without Secure Boot, the driver loads: nothing to say.
        let shown = with_signed_key(&catalogue, installed(false, 0), false);
        let plan = plan_with(&catalogue, &shown, &[], &[]);
        assert_eq!(delicate(&plan), [signed, "eac-boot-entry"]);
        assert_eq!(plan.warnings, []);

        // Not installed yet: the key comes with it, without any alarm.
        let new = machine(card, V3_FLAGS, true);
        let plan = plan_with(&catalogue, &new, &[], &[]);
        assert_eq!(delicate(&plan), [SIGNED_KEY, signed, "eac-boot-entry"]);
        assert_eq!(plan.warnings, []);

        // Neither request was confirmed: the old key keeps the driver out of the
        // plan, which still says that it cannot load, and asks again on request.
        let unknown = installed(true, 0).secure_boot(true, Some(&unknown_mok()));
        let shown = with_signed_key(&catalogue, unknown, false);
        let plan = plan_with(&catalogue, &shown, &[], &[]);
        let kept = Warning::AppliedKept { id: signed.into() };
        assert_eq!(
            plan.warnings,
            [missing(false, std::slice::from_ref(&accept)), kept]
        );
        let again = plan_with(&catalogue, &shown, &[signed], &[]);
        assert_eq!(delicate(&again), [SIGNED_KEY, signed, REMOVAL]);
        assert_eq!(states(&again), [Some(State::Done), Some(State::ToDo)]);
    }
}

/// What keeps a modification out as long as an unknown key is enrolled.
fn unknown_key(lifted_by: Option<&str>) -> ExcludedReason {
    ExcludedReason::RuledOut {
        detections: vec![Detection::UnknownMok],
        lifted_by: lifted_by.map(str::to_owned),
    }
}

#[test]
fn protected_games_replaces_the_driver_of_rpm_fusion() {
    let catalogue = catalogue();
    for (card, signed) in [
        (RTX_5090, "nvidia-signed"),
        (GTX_1070, "nvidia-signed-580xx"),
    ] {
        for (code, secure_boot) in [(0, true), (0, false), (126, true)] {
            let bare = machine(card, V3_FLAGS, secure_boot);
            let machine = with_rpm_fusion_answer(&catalogue, bare, code);
            let plan = plan_with(&catalogue, &machine, &[signed], &[]);
            let by = signed.to_owned();
            // No key has to go, and the entry is possible once the old driver is
            // surely gone.
            let (outcome_expected, expected) = if code == 0 {
                (
                    LeftoverOutcome::Replaced { by },
                    &[signed, "eac-boot-entry"][..],
                )
            } else {
                let reason = UndeterminedReason::CheckNotRun;
                (
                    LeftoverOutcome::ReplacedIfPresent { by, reason },
                    &[signed][..],
                )
            };
            let mut expected = expected.to_vec();
            if secure_boot {
                expected.insert(0, SIGNED_KEY);
            }
            assert_eq!(delicate(&plan), expected);
            assert_eq!(*outcome(&plan, RPM_FUSION), outcome_expected);
            assert_eq!(plan.warnings, []);
        }
    }
}

#[test]
fn protected_games_removes_the_akmods_key_when_an_unknown_one_is_enrolled() {
    let catalogue = catalogue();
    let list = unknown_mok();
    for (card, suffix) in [(RTX_5090, ""), (GTX_1070, "-580xx")] {
        let [signed, driver] = ["nvidia-signed", "nvidia-driver"].map(|id| format!("{id}{suffix}"));
        let (signed, driver) = (signed.as_str(), driver.as_str());
        let driver_check = format!(
            "rpm -q akmod-nvidia{suffix} nvidia-driver{suffix} && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check"
        );
        let enrolled = |secure_boot, code| {
            let machine =
                machine(card, V3_FLAGS, secure_boot).secure_boot(secure_boot, Some(&list));
            with_rpm_fusion_answer(&catalogue, machine, code)
        };
        // The driver of RPM Fusion, then the one of Terra, then none.
        for (case, machine) in [
            ("RPM Fusion", enrolled(true, 0)),
            ("RPM Fusion, no Secure Boot", enrolled(false, 0)),
            ("Terra", enrolled(true, 1).command(&driver_check, 0, "")),
            ("none", enrolled(true, 1)),
        ] {
            // Nothing changes without a choice of the user.
            let by_itself = plan_with(&catalogue, &machine, &[], &[]);
            let mut retained = by_itself.retained.iter();
            assert!(!retained.any(|r| [signed, REMOVAL].contains(&r.modification.id.as_str())));
            assert_eq!(*reason(&by_itself, signed), unknown_key(Some(REMOVAL)));

            // The new key and the driver first, so that the machine always has one
            // that works.
            let expected = match case {
                "RPM Fusion, no Secure Boot" => vec![signed, REMOVAL],
                _ => vec![SIGNED_KEY, signed, REMOVAL],
            };
            let chosen = plan_with(&catalogue, &machine, &[signed], &[]);
            assert_eq!(delicate(&chosen), expected, "{case}");
            assert_eq!(*retained_reason(&chosen, signed), RetainedReason::Chosen);
            let choice = signed.to_owned();
            assert_eq!(
                *retained_reason(&chosen, REMOVAL),
                RetainedReason::RequiredBy { choice }
            );
            // The entry waits for an analysis without any unknown key.
            assert_eq!(*reason(&chosen, "eac-boot-entry"), unknown_key(None));
            let asked = plan_with(&catalogue, &machine, &[signed, "eac-boot-entry"], &[]);
            assert_eq!(delicate(&asked), expected, "{case}");

            // Refusing the removal leaves the driver out, and says why.
            let refused = plan_with(&catalogue, &machine, &[], &[REMOVAL]);
            let mut excluded = refused.excluded.iter();
            let entry = excluded.find(|e| e.modification.id == signed).unwrap();
            assert_eq!(entry.reason, unknown_key(None), "{case}");
            let missing = vec![REMOVAL.to_owned()];
            let missing = ExcludedReason::MissingPrerequisites { missing };
            assert!(entry.other_reasons.contains(&missing), "{case}");

            let error_with = |added: &[&str], refused: &[&str]| {
                let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
                let choices = Choices {
                    added: owned(added),
                    refused: owned(refused),
                };
                compute_plan(&catalogue, &analysis(&machine, &catalogue), &choices).unwrap_err()
            };
            assert_eq!(
                error_with(&[signed], &[REMOVAL]),
                ChoiceError::PrerequisiteRefused {
                    choice: signed.into(),
                    prerequisite: REMOVAL.into(),
                }
            );
            // Never the request to enrol the key that is to be deleted. Without
            // Secure Boot, that one cannot be asked for.
            let mok = "secure-boot-mok";
            if case.ends_with("no Secure Boot") {
                let plan = plan_with(&catalogue, &machine, &[signed, mok], &[]);
                assert_eq!(delicate(&plan), [signed, REMOVAL]);
                continue;
            }
            assert_eq!(
                error_with(&[signed, mok], &[]),
                ChoiceError::Incompatible {
                    choices: [signed.into(), mok.into()],
                    conflict: [signed.into(), mok.into()],
                }
            );
        }

        // After the restart: both requests confirmed, then only the enrolment,
        // which leaves an unknown key.
        let signed_check = format!(
            "/usr/libexec/pixodrome/pixodrome-nvidia-signed check {}",
            if suffix.is_empty() { "open" } else { "lts" }
        );
        let after = || {
            let machine = enrolled(true, 1).command(&signed_check, 0, "");
            with_signed_key(&catalogue, machine, true)
        };
        let confirmed = plan_with(&catalogue, &after().secure_boot(true, None), &[], &[]);
        assert_eq!(delicate(&confirmed), [SIGNED_KEY, signed, "eac-boot-entry"]);
        assert_eq!(confirmed.warnings, []);
        let unconfirmed = plan_with(&catalogue, &after(), &[], &[]);
        assert_eq!(delicate(&unconfirmed), [""; 0]);
        assert_eq!(*reason(&unconfirmed, signed), unknown_key(Some(REMOVAL)));
        assert_eq!(*reason(&unconfirmed, "eac-boot-entry"), unknown_key(None));
        assert_eq!(
            unconfirmed.warnings,
            [Warning::AppliedKept { id: signed.into() }]
        );
        // Asked again, the driver is done and the removal is not.
        let again = plan_with(&catalogue, &after(), &[signed], &[]);
        let to_run = again.retained.iter().filter(|r| r.to_run());
        let to_run = Vec::from_iter(to_run.map(|r| r.modification.id.as_str()));
        assert!(to_run.contains(&REMOVAL) && !to_run.contains(&signed));
        // The other driver no longer brings the removal.
        let performance = plan_with(&catalogue, &enrolled(true, 0), &[driver], &[]);
        assert!(!delicate(&performance).contains(&REMOVAL.to_owned()));
    }
}

#[test]
fn every_request_for_the_mok_screen_uses_the_code_that_pixodrome_gives() {
    const SCRIPTS: &str = "/usr/libexec/pixodrome";
    // The second one looks at the facts first, then gives the code to the first one: see
    // tests/mok.sh.
    let ask = |id: &str| match id {
        REMOVAL => format!("{SCRIPTS}/pixodrome-local-key-removal ask"),
        _ => format!("{SCRIPTS}/pixodrome-mok --enroll "),
    };
    let catalogue = catalogue();
    let mut ids = Vec::new();
    for m in &catalogue.modifications {
        // Only this script knows how to give the code, and what to cancel before.
        for option in ["--import", "--delete", "--revoke", "--timeout"] {
            assert!(
                !m.commands.contains(&format!("mokutil {option}")),
                "{}",
                m.id
            );
        }
        assert_eq!(
            m.commands.contains(&ask(&m.id)),
            m.mok_request.is_some(),
            "{}",
            m.id
        );
        if m.mok_request.is_none() {
            continue;
        }
        // Before a program that could read the input too, and nowhere else than there.
        assert!(
            m.commands.trim().starts_with("read -r code || true #"),
            "{}",
            m.id
        );
        let given = format!("printf '%s\\n' \"$code\" | {}", ask(&m.id));
        assert_eq!(m.commands.matches(&given).count(), 1, "{}", m.id);
        assert_eq!(m.commands.matches("$code").count(), 1, "{}", m.id);
        assert!(!m.commands.contains("export") && !m.commands.contains("set -x"));
        let notice = m.notice.as_deref().unwrap();
        for advice in [
            "Pixodrome creates it",
            "Write it down",
            "its request is cancelled",
        ] {
            assert!(notice.contains(advice), "{}: {notice}", m.id);
        }
        assert!(!notice.contains("password"), "{}: {notice}", m.id);
        assert!(
            m.summary.contains("in place of any earlier request"),
            "{}",
            m.id
        );
        ids.push(m.id.as_str());
    }
    assert_eq!(
        ids,
        [
            "secure-boot-mok",
            SIGNED_KEY,
            "nvidia-signed",
            "nvidia-signed-580xx",
            REMOVAL
        ]
    );
}

#[test]
fn says_what_all_the_commands_do_in_one_plain_sentence() {
    let catalogue = catalogue();
    let modifications = catalogue.modifications.iter().map(|m| (&m.id, &m.summary));
    let actions = catalogue.leftovers.iter().filter_map(|leftover| {
        let action = leftover.own_action()?;
        Some((&leftover.id, &action.summary))
    });
    for (id, summary) in modifications.chain(actions) {
        assert!(summary.ends_with('.'), "{id}: {summary}");
        assert!(!summary.contains('\n'), "{id}: {summary}");
        // Neither the syntax nor the tools that the reader would have to know.
        for word in ["`", "$", " --", "dnf", "bash", "sudo", "COPR"] {
            assert!(!summary.contains(word), "{id}: {summary}");
        }
    }
}

/// Otherwise each application would do again what is already there.
#[test]
fn a_machine_where_everything_is_done_has_nothing_to_run() {
    let catalogue = catalogue();
    let all = || catalogue.modifications.iter();
    // Without a check, a modification is always to do. This one only comes on request, when the
    // local key is enrolled: no longer once it is done.
    let unchecked: Vec<_> = all().filter(|m| m.check.is_none()).collect();
    assert!(unchecked.iter().all(|m| m.id == REMOVAL));
    assert_eq!(unchecked[0].mode, pixodrome_engine::Mode::Optional);
    assert!(!unchecked[0].default);

    for (card, secure_boot) in [
        (RADEON_RX_7900, true),
        (RADEON_RX_7900, false),
        (RTX_5090, true),
        (RTX_5090, false),
        (GTX_1070, true),
        (GTX_1070, false),
    ] {
        for desktop in ["GNOME", "KDE"] {
            let machine =
                machine(card, V3_FLAGS, secure_boot).env("XDG_CURRENT_DESKTOP", Some(desktop));
            let checks = all().filter_map(|m| m.check.as_ref());
            let done = checks.fold(machine, |machine, check| {
                machine.command(check.trim(), 0, "")
            });
            let plan = plan_with(&catalogue, &done, &[], &[]);
            assert!(plan.retained.len() > 20, "{card}");
            // The helper checks these as root, then leaves them alone.
            let mut to_run = plan.ids_to_run();
            to_run.retain(|id| all().any(|m| m.id == *id && !m.check_needs_root));
            assert_eq!(to_run, [""; 0], "{card} {secure_boot} {desktop}");
        }
    }
}

/// Every identifier with its root commands and the removals that it declares.
fn removals(catalogue: &Catalogue) -> Vec<(&str, &str, &[String])> {
    let modifications = catalogue.modifications.iter();
    let modifications = modifications.map(|m| (&*m.id, &*m.commands, &m.removes[..]));
    let leftovers = catalogue.leftovers.iter().filter_map(|leftover| {
        let action = leftover.own_action()?;
        Some((&*leftover.id, &*action.commands, &action.removes[..]))
    });
    modifications.chain(leftovers).collect()
}

/// The containers check that these are the right packages.
#[test]
fn every_replacement_declares_what_it_removes() {
    let catalogue = catalogue();
    for (id, commands, removes) in removals(&catalogue) {
        let replaces = [
            "dnf swap",
            "dnf remove",
            "--action=remove",
            "--allowerasing",
            "rpm -e",
            "pixodrome-nvidia-signed install",
        ];
        let replaces = replaces.iter().any(|command| commands.contains(command));
        assert_eq!(!removes.is_empty(), replaces, "{id}");
    }
}

/// The scripts of Pixodrome that a check compares with their copy: "cmp -s SOURCE COPY",
/// alone or in a loop "for script in NAME...; do".
fn compared_scripts(check: &str) -> BTreeSet<&str> {
    let mut names = BTreeSet::new();
    let mut in_loop = "";
    for line in check.lines() {
        if let Some(list) = line.trim().strip_prefix("for script in ") {
            in_loop = list.trim_end_matches("; do");
        }
        if let Some((_, compared)) = line.split_once("cmp -s /usr/libexec/pixodrome/") {
            match compared.split_whitespace().next() {
                Some("$script") => names.extend(in_loop.split_whitespace()),
                name => names.extend(name),
            }
        }
    }
    names
}

/// A computer prepared by an older version of Pixodrome keeps its copy: if the check only
/// asks whether there is one, the new script never replaces it.
#[test]
fn a_copied_script_is_compared_with_the_one_of_this_version() {
    let catalogue = catalogue();
    let mut copies = 0;
    for m in &catalogue.modifications {
        let compared = compared_scripts(m.check.as_deref().unwrap_or_default());
        for line in m.commands.lines() {
            let line = line.trim();
            if !line.starts_with("install ") && !line.starts_with("cp ") {
                continue;
            }
            for word in line.split_whitespace() {
                if let Some(name) = word.strip_prefix("/usr/libexec/pixodrome/") {
                    copies += 1;
                    assert!(compared.contains(name), "{}: {name} is not compared", m.id);
                }
            }
        }
    }
    assert!(copies >= 8, "only {copies} copies found");
}

/// These would take a transaction out of the control, or let DNF remove what
/// nothing needs any more (docs/adr/0007).
#[test]
fn no_command_escapes_the_control_of_the_transactions() {
    let catalogue = catalogue();
    let commands = removals(&catalogue);
    let commands = commands.iter().map(|(id, commands, _)| (*id, *commands));
    let scripts = [
        include_str!("../../../system/pixodrome-nvidia-signed"),
        include_str!("../../../system/pixodrome-mok"),
        include_str!("../../../system/96-pixodrome-sign.install"),
        include_str!("../../../system/96-pixodrome-nvidia-titles.install"),
        include_str!("../../../system/97-pixodrome-eac.install"),
        include_str!("../../../system/pixodrome-personal-key"),
        include_str!("../../../system/pixodrome-driver-key"),
        include_str!("../../../system/pixodrome-driver-kernel"),
        include_str!("../../../system/pixodrome-fedora-kernel"),
        include_str!("../../../system/pixodrome-driver-module"),
        include_str!("../../../system/pixodrome-nouveau"),
        include_str!("../../../system/pixodrome-default-kernel"),
        include_str!("../../../system/pixodrome-signatures"),
        include_str!("../../../system/98-pixodrome-driver-default.install"),
        include_str!("../../../system/98-pixodrome-fedora-default.install"),
    ];
    for (id, commands) in commands.chain(scripts.map(|script| ("a script", script))) {
        for escape in [
            "--no-plugins",
            "--disable-plugin",
            "pluginconfpath",
            "plugins=",
            "LIBDNF_PLUGINS_CONFIG_DIR",
            "PIXODROME_TRANSACTIONS",
            "env -i",
            "systemd-run",
            "dnf-3",
            "dnf4",
            "yum ",
            "autoremove",
            "--offline",
            "clean_requirements_on_remove=1",
            "clean_requirements_on_remove=True",
        ] {
            assert!(!commands.contains(escape), "{id}: {escape}");
        }
    }
}

/// What the application relies on when a prerequisite fails: it knows neither the
/// detections, nor an alternative that comes after what needs it.
#[test]
fn a_failed_alternative_says_enough_about_what_needs_it() {
    let catalogue = catalogue();
    let place = |id: &str| catalogue.modifications.iter().position(|m| m.id == id);
    let signatures = [
        Detection::SecureBoot,
        Detection::SetupMode,
        Detection::PersonalKey,
    ];
    for (index, modification) in catalogue.modifications.iter().enumerate() {
        let keys = &modification.requires_if_secure_boot;
        for id in modification.requires_any.iter().chain(keys) {
            assert!(place(id).unwrap() < index, "{id}, {}", modification.id);
        }
        // They only suit a machine where one of them is needed, or only come with what
        // needs them: before Secure Boot is turned on, for example.
        for id in keys {
            let key = &catalogue.modifications[place(id).unwrap()];
            let only = |when: &[Detection]| {
                !when.is_empty() && when.iter().all(|detection| signatures.contains(detection))
            };
            assert!(
                key.when.iter().any(|d| signatures.contains(d))
                    || only(&key.when_any)
                    || key.on_demand,
                "{id}"
            );
        }
    }
}

/// A CachyOS kernel that is there, and this key in the list of shim.
fn with_kernel_and_local_key(catalogue: &Catalogue, card: &str, secure_boot: bool) -> FakeMachine {
    machine(card, V3_FLAGS, secure_boot)
        .secure_boot(secure_boot, Some(&enrolled_local_key()))
        .local_key()
        .dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64"])
        .command(&check_of(catalogue, "kernel-cachyos-lto"), 0, "")
}

#[test]
fn the_local_key_signs_the_kernels_even_if_secure_boot_is_off() {
    let catalogue = catalogue();
    for card in [RADEON_RX_7900, RTX_5090] {
        for secure_boot in [false, true] {
            let there = with_kernel_and_local_key(&catalogue, card, secure_boot);
            let plan = plan_with(&catalogue, &there, &[], &[]);
            assert!(
                plan.ids_to_run().contains(&LOCAL_SIGNING),
                "{card} {secure_boot}"
            );
            // Neither a step in the firmware nor a restart for it.
            assert!(!decided(&plan).contains(&"secure-boot-key".to_owned()));
            // The root helper accepts it.
            let run = |script: &str, limit| there.run(script, limit);
            let analysis = analyse(&there).unwrap();
            assert_eq!(
                objections(&[LOCAL_SIGNING], &catalogue, &analysis, &run, &run),
                []
            );
        }
    }
    let there = with_kernel_and_local_key(&catalogue, RADEON_RX_7900, true);
    for other in [
        // Another key, no key, no kernel.
        there.copy().secure_boot(true, Some(&unknown_mok())),
        there.copy().secure_boot(true, None),
        there.copy().dir("/boot", &["vmlinuz-7.4.0-1.fc45.x86_64"]),
    ] {
        let plan = plan_with(&catalogue, &other, &[], &[]);
        assert!(!plan.ids_to_run().contains(&LOCAL_SIGNING));
    }
}

#[test]
fn a_kernel_that_the_local_key_signed_is_not_said_to_be_refused() {
    let catalogue = catalogue();
    let there = with_kernel_and_local_key(&catalogue, RADEON_RX_7900, true);
    let is_refused = |machine: &FakeMachine| {
        let plan = plan_with(&catalogue, machine, &[], &[]);
        let mut warnings = plan.warnings.iter();
        warnings.any(|w| matches!(w, Warning::RefusedKernels { .. }))
    };
    let check = check_of(&catalogue, LOCAL_SIGNING);
    for code in [0, 10] {
        assert!(
            !is_refused(&there.copy().command(&check, code, "")),
            "{code}"
        );
    }
    // Refused by the user, nothing signs it.
    let unsigned = there.copy().command(&check, 1, "");
    let plan = plan_with(&catalogue, &unsigned, &[], &[LOCAL_SIGNING]);
    let mut warnings = plan.warnings.iter();
    assert!(warnings.any(|w| matches!(w, Warning::RefusedKernels { .. })));
}

/// Its commands have it signed as it comes: no warning for the day Secure Boot is on.
#[test]
fn a_kernel_to_install_comes_signed_with_the_enrolled_local_key() {
    let catalogue = catalogue();
    let kernel = "kernel-cachyos-lto";
    let without = machine(RADEON_RX_7900, V3_FLAGS, false);
    let with = without.copy();
    let with = with
        .secure_boot(false, Some(&enrolled_local_key()))
        .local_key();
    let warned = |machine| plan_with(&catalogue, machine, &[kernel], &[]).warnings;
    assert!(warned(&without).contains(&unsigned(kernel)));
    assert!(!warned(&with).contains(&unsigned(kernel)));
}

#[test]
fn the_kernels_are_not_signed_with_a_key_to_remove() {
    let catalogue = catalogue();
    let there = with_kernel_and_local_key(&catalogue, RTX_5090, true);
    let plan = plan_with(&catalogue, &there, &["nvidia-signed"], &[]);
    assert!(plan.ids_to_run().contains(&REMOVAL));
    assert!(!plan.ids_to_run().contains(&LOCAL_SIGNING));
}

#[test]
fn the_akmods_key_is_never_removed_on_a_guess() {
    let catalogue = catalogue();
    let hidden = machine(RTX_5090, V3_FLAGS, true)
        .unreadable_dir("/sys/firmware/efi/efivars", ErrorKind::PermissionDenied);
    for machine in [
        // Whether a key is unknown cannot be read, or none is.
        hidden,
        machine(RTX_5090, V3_FLAGS, true),
        machine(RADEON_RX_7900, V3_FLAGS, true),
    ] {
        for added in [
            &["nvidia-signed"][..],
            &[REMOVAL],
            &["nvidia-signed", REMOVAL],
        ] {
            let plan = plan_with(&catalogue, &machine, added, &[]);
            assert!(!delicate(&plan).contains(&REMOVAL.to_owned()), "{added:?}");
        }
    }
}

#[test]
fn never_says_that_rpm_fusion_is_whole_when_the_filter_may_stay() {
    let catalogue = catalogue();
    let machine = with_leftovers(machine(RADEON_RX_7900, V3_FLAGS, false), &catalogue);
    let packages = "rpmfusion-free-packages";
    let repository = || "RPM Fusion free".to_owned();
    let whole = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::KeepsRepositoryWhole {
        repository: repository(),
    });
    let perhaps_not = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::PerhapsFiltered {
        repository: repository(),
        by: "multimedia-codecs".into(),
    });
    // The commands of the codecs would lift the filter.
    let plan = plan_with(&catalogue, &machine, &[], &[]);
    assert_eq!(*outcome(&plan, packages), whole);
    let plan = plan_with(&catalogue, &machine, &[], &["multimedia-codecs"]);
    assert_eq!(*outcome(&plan, packages), perhaps_not);
    // Their check only succeeds without a filter that blocks something.
    let mut modifications = catalogue.modifications.iter();
    let codecs = modifications.find(|m| m.id == "multimedia-codecs").unwrap();
    let done = machine.command(codecs.check.as_ref().unwrap().trim(), 0, "");
    let plan = plan_with(&catalogue, &done, &[], &["multimedia-codecs"]);
    assert_eq!(*outcome(&plan, packages), whole);
}

#[test]
fn reports_an_applied_kernel_that_secure_boot_rules_out() {
    let catalogue = catalogue();
    let machine = machine(RTX_5090, V3_FLAGS, true).command("rpm -q kernel-cachyos", 0, "");
    let plan = plan_with(&catalogue, &machine, &[], &[]);
    assert_eq!(
        delicate(&plan),
        [SIGNED_KEY, "nvidia-signed", "eac-boot-entry"]
    );
    let warning = Warning::AppliedIncompatible {
        applied: "kernel-cachyos-gcc".into(),
        with: vec!["nvidia-signed".into()],
    };
    let ways = [WayOut::StayOnFedora, WayOut::TurnSecureBootOff];
    let refused = refused_kernel("kernel-cachyos-gcc", FedoraDefault::ToRun, &ways);
    assert_eq!(plan.warnings, [refused, warning]);
}

#[test]
fn keeps_the_signed_driver_when_an_unknown_key_appears() {
    let catalogue = catalogue();
    let signed = "/usr/libexec/pixodrome/pixodrome-nvidia-signed check open";
    for code in [0, 10, 11, 12] {
        let machine = machine(RTX_5090, V3_FLAGS, true)
            .secure_boot(true, Some(&unknown_mok()))
            .command(signed, code, "");
        let machine = with_signed_key(&catalogue, machine, true);
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        assert!(delicate(&plan).is_empty(), "{:?}", delicate(&plan));
        // In particular, no word of the free driver.
        let id = "nvidia-signed".into();
        assert_eq!(plan.warnings, [Warning::AppliedKept { id }]);
        let applied = "nvidia-signed".into();
        assert_eq!(
            *reason(&plan, "nvidia-driver"),
            ExcludedReason::OtherApplied { applied }
        );
    }
}

#[test]
fn replaces_the_driver_of_a_card_that_is_gone() {
    let catalogue = catalogue();
    let machine = machine(RTX_5090, V3_FLAGS, false).command(
        "rpm -q akmod-nvidia-580xx nvidia-driver-580xx && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check",
        0,
        "",
    );
    let first = plan_with(&catalogue, &machine, &[], &[]);
    assert_eq!(delicate(&first), ["nvidia-driver", "cuda"]);
    assert_eq!(
        other_warnings(&first),
        [Warning::AppliedReplaced {
            applied: "nvidia-driver-580xx".into(),
            by: "nvidia-driver".into(),
        }]
    );
    // The card does not use the free driver as long as this one is there.
    let none = plan_with(&catalogue, &machine, &[], &["nvidia-driver"]);
    assert!(!none.warnings.contains(&Warning::NvidiaFreeDriver));
}

/// The 580 driver is not built for the recent kernels of CachyOS: only the LTS one is offered.
#[test]
fn moves_the_series_580_to_the_lts_kernel() {
    const GCC: &str = "kernel-cachyos-gcc";
    const LTS: &str = "kernel-cachyos-lts";
    let catalogue = catalogue();
    let both = [RTX_5090, GTX_1070].map(|card| ("0x10de", card, "0x030000"));
    let with = |card, installed: &[&str]| {
        let machine = machine(card, V3_FLAGS, false);
        installed.iter().fold(machine, |machine, id| {
            machine.command(&check_of(&catalogue, id), 0, "")
        })
    };
    // The name of any variant asks for the one of this computer.
    let moves = |machine: &FakeMachine, added: &[&str]| {
        let plan = plan_with(&catalogue, machine, added, &[]);
        let retained = |id: &str| plan.retained.iter().any(|r| r.modification.id == id);
        let told = Warning::SupersededKernel {
            installed: GCC.into(),
            by: LTS.into(),
        };
        (
            [GCC, LTS].map(retained),
            plan.warnings.contains(&told),
            retained("sched-ext"),
        )
    };
    let only_lts = [false, true];
    let none = ([false; 2], false, false);
    for asked in [GCC, LTS] {
        let machine = with(GTX_1070, &[]);
        assert_eq!(moves(&machine, &[asked]), (only_lts, false, true));
        // Until the user removes the other one, which nothing else does.
        let machine = with(GTX_1070, &[GCC]);
        assert_eq!(moves(&machine, &[asked]), (only_lts, true, true));
    }
    assert_eq!(moves(&with(GTX_1070, &[]), &[]), none);
    assert_eq!(moves(&with(GTX_1070, &[GCC]), &[]), none);
    let machine = with(GTX_1070, &[GCC, LTS]);
    assert_eq!(moves(&machine, &[]), (only_lts, true, true));
    let two_cards = with(RTX_5090, &[GCC]).pci(&both);
    assert_eq!(moves(&two_cards, &[]), none);
    assert_eq!(moves(&two_cards, &[LTS]), (only_lts, true, true));
    // Nothing changes for the current series.
    let current = with(RTX_5090, &[GCC]);
    assert_eq!(moves(&current, &[]), ([true, false], false, true));
}

#[test]
fn warns_that_one_of_two_nvidia_series_gets_no_driver() {
    let catalogue = catalogue();
    let cards = |cards: &[&'static str]| {
        let devices: Vec<_> = cards.iter().map(|c| ("0x10de", *c, "0x030000")).collect();
        let machine = machine(RTX_5090, V3_FLAGS, false).pci(&devices);
        other_warnings(&plan_with(&catalogue, &machine, &[], &[]))
    };
    assert_eq!(cards(&[RTX_5090, GTX_1070]), [Warning::NvidiaTwoSeries]);
    assert_eq!(cards(&[RTX_5090, RTX_5090]), []);
    assert_eq!(cards(&[GTX_1070]), []);
}

#[test]
fn names_everything_that_keeps_the_eac_entry_out() {
    let catalogue = catalogue();
    let machine = machine(RTX_5090, V3_FLAGS, false)
        .secure_boot(false, Some(&unknown_mok()))
        .dir("/sys/class/tpm", &[])
        .dir("/sys/class/iommu", &[])
        .dir("/sys/firmware/acpi/tables", &["FACP"]);
    let plan = plan_with(&catalogue, &machine, &[], &[]);
    let mut excluded = plan.excluded.iter();
    let entry = excluded.find(|e| e.modification.id == "eac-boot-entry");
    let entry = entry.unwrap();
    let detections = vec![Detection::Tpm2, Detection::Iommu];
    assert_eq!(entry.reason, ExcludedReason::NotDetected { detections });
    let with = vec!["nvidia-driver".into()];
    assert_eq!(
        entry.other_reasons,
        [unknown_key(None), ExcludedReason::Incompatible { with },]
    );
}

// ─────────────────────── On many simulated machines ───────────────────────
//
// The rules are written again here from the comments of the catalogue, on its
// raw text: nothing comes from the reading or from the helpers of the engine.

/// Repeatable: the same machines and the same choices at every run.
struct Random(u64);

impl Random {
    /// The usual draws, or those of this seed: near numbers give draws that have nothing in common.
    fn new(usual: u64, seed: Option<u64>) -> Self {
        let Some(seed) = seed else {
            return Self(usual);
        };
        let mut mixed = usual ^ seed.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        // Zero would only give zeros.
        Self((mixed ^ (mixed >> 31)).max(1))
    }

    fn below(&mut self, limit: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 32) as usize % limit
    }

    fn pick<'t, T>(&mut self, from: &'t [T]) -> &'t T {
        &from[self.below(from.len())]
    }

    fn one_in(&mut self, times: usize) -> bool {
        self.below(times) == 0
    }
}

struct Entry {
    fields: toml::Table,
    id: String,
}

impl Entry {
    fn text(&self, field: &str) -> Option<&str> {
        self.fields.get(field)?.as_str()
    }

    fn list(&self, field: &str) -> Vec<&str> {
        let values = self.fields.get(field).and_then(|value| value.as_array());
        let values = values.into_iter().flatten();
        values.map(|value| value.as_str().unwrap()).collect()
    }

    fn flag(&self, field: &str) -> bool {
        let value = self.fields.get(field).and_then(|value| value.as_bool());
        value.unwrap_or(false)
    }

    /// Optional, and not to retain unless the user asks for it.
    fn only_on_request(&self) -> bool {
        self.text("mode") == Some("optional")
            && !self.flag("default")
            && self.text("choice").is_none()
    }
}

/// The entries of a kind: `modification` or `leftover`.
fn raw_catalogue(kind: &str) -> Vec<Entry> {
    let mut document: toml::Table = include_str!("../../../modifications.toml").parse().unwrap();
    let Some(toml::Value::Array(entries)) = document.remove(kind) else {
        panic!("no {kind}");
    };
    let entry = |value| match value {
        toml::Value::Table(fields) => Entry {
            id: fields["id"].as_str().unwrap().to_owned(),
            fields,
        },
        _ => panic!("not a table"),
    };
    entries.into_iter().map(entry).collect()
}

/// What is true of a simulated machine: `None` is undetermined.
type Facts = BTreeMap<&'static str, Option<bool>>;

struct Simulated {
    /// Made by Dell, whose firmware may not start without its keys.
    dell: bool,
    machine: FakeMachine,
    desktop: &'static str,
    facts: Facts,
    /// The modifications whose check succeeds.
    done: BTreeSet<String>,
    /// Those, and the ones that are there in a version perhaps outdated, or incomplete.
    applied: BTreeSet<String>,
    /// Those that only root knows to be there.
    known_to_root: BTreeSet<String>,
    /// The incomplete ones: still to do, so nothing can count on them.
    incomplete: BTreeSet<String>,
    /// Those whose check gives no answer.
    unknown: BTreeSet<String>,
    /// Whether the firmware has the key that signed "Performance".
    signature_accepted: Option<bool>,
    /// Whether the kernel in use accepts the module of the driver.
    driver_accepted: Option<bool>,
    /// The leftovers that are there, and those whose check gives no answer.
    leftovers: Vec<(String, Option<UndeterminedReason>)>,
    /// What each of those cannot be with.
    leftover_conflicts: Vec<(String, Vec<String>)>,
    /// The modifications that replace each of those if the user adds them.
    replaced_on_request_by: BTreeMap<String, Vec<String>>,
}

impl Simulated {
    /// Whether this leftover is there, or perhaps there.
    fn shows(&self, leftover: &str) -> bool {
        self.leftovers.iter().any(|(id, _)| id == leftover)
    }

    /// The retained modification that replaces this leftover on request, whether
    /// its commands are to run or not.
    fn replacement_on_request<'p>(&self, plan: &'p Plan, leftover: &str) -> Option<&'p str> {
        let mut retained = plan.retained.iter().map(|r| r.modification.id.as_str());
        let replacements = &self.replaced_on_request_by[leftover];
        retained.find(|id| replacements.iter().any(|replacement| replacement == id))
    }

    /// Whether the plan takes this leftover away, on the request of the user.
    fn is_replaced_on_request(&self, plan: &Plan, leftover: &str) -> bool {
        let replacement = self.replacement_on_request(plan, leftover);
        self.is_certain(leftover) && replacement.is_some_and(|id| !self.done.contains(id))
    }

    /// The leftovers, there or perhaps there, that cannot be with it. What the
    /// plan replaces does not count.
    fn leftovers_against(&self, plan: &Plan, id: &str) -> Vec<String> {
        let conflicts = self.leftover_conflicts.iter();
        conflicts
            .filter(|(_, with)| with.iter().any(|with| with == id))
            .filter(|(leftover, _)| !self.is_replaced_on_request(plan, leftover))
            .map(|(leftover, _)| leftover.clone())
            .collect()
    }

    /// Whether the plan retains a driver for which the unknown key already signs, or a CachyOS
    /// kernel and the local key, which is enrolled.
    fn keeps_the_enrolled_key(&self, plan: &Plan) -> bool {
        let mut kernels = plan.retained.iter().map(|r| r.modification);
        if self.facts["cachyos-with-local-key"] == Some(true)
            && self.facts["secure-boot"] == Some(true)
            && kernels.any(|m| m.unsigned_kernel && self.applied.contains(&m.id))
        {
            return true;
        }
        let mut retained = plan.retained.iter().map(|r| r.modification.id.as_str());
        self.facts["unknown-mok"] == Some(true)
            && self.facts["secure-boot"] == Some(true)
            && retained.any(|id| {
                ["nvidia-driver", "nvidia-driver-580xx"].contains(&id) && self.applied.contains(id)
            })
    }

    /// Whether what the local key signs has to wait until this key is enrolled, and then the
    /// drivers that are there, or perhaps, and that it would replace. None for a kernel.
    fn kept_until_the_local_key(&self, one: &Entry, catalogue: &[Entry]) -> Option<Vec<String>> {
        if !one.list("requires_if_secure_boot").contains(&MOK)
            || self.applied.contains(&one.id)
            || self.done.contains(MOK)
        {
            return None;
        }
        if one.text("choice") != Some("nvidia") {
            // The personal key signs the kernel that is there, but this one then refuses the
            // driver of an NVIDIA card.
            let is_signed = !one.flag("unsigned_kernel")
                && !may_have_nvidia(self)
                && one
                    .list("requires_if_secure_boot")
                    .contains(&"kernel-cachyos-signing")
                && self.applied.contains("kernel-cachyos-signing")
                && self.facts["personal-key"] == Some(true);
            return (!is_signed).then(Vec::new);
        }
        let drivers = catalogue.iter().filter(|other| {
            other.text("choice") == Some("nvidia")
                && other.id != one.id
                && may_have_its_hardware(other, self)
                && (self.applied.contains(&other.id) || self.unknown.contains(&other.id))
        });
        let mut kept: Vec<_> = drivers.map(|driver| driver.id.clone()).collect();
        kept.extend(self.shows(RPM_FUSION).then(|| RPM_FUSION.into()));
        // One that Secure Boot refuses does not work.
        (!kept.is_empty() && self.driver_accepted != Some(false)).then_some(kept)
    }

    fn is_certain(&self, leftover: &str) -> bool {
        let mut leftovers = self.leftovers.iter();
        leftovers.any(|(id, undetermined)| id == leftover && undetermined.is_none())
    }
}

const CARDS: [&str; 7] = [
    "gpu-amd",
    "gpu-intel",
    "gpu-intel-recent",
    "gpu-intel-opencl",
    "gpu-nvidia-current",
    "gpu-nvidia-580xx",
    "gpu-nvidia-too-old",
];

type Card = (&'static str, &'static str, &'static [&'static str]);

const SOME_CARDS: [Card; 7] = [
    ("0x1002", RADEON_RX_7900, &["gpu-amd"]),
    // Tiger Lake, Coffee Lake, Haswell.
    (
        "0x8086",
        "0x9a49",
        &["gpu-intel", "gpu-intel-recent", "gpu-intel-opencl"],
    ),
    ("0x8086", "0x3e92", &["gpu-intel", "gpu-intel-recent"]),
    ("0x8086", "0x0412", &["gpu-intel"]),
    ("0x10de", RTX_5090, &["gpu-nvidia-current"]),
    ("0x10de", GTX_1070, &["gpu-nvidia-580xx"]),
    // GTX 780
    ("0x10de", "0x1004", &["gpu-nvidia-too-old"]),
];

fn simulate(random: &mut Random, catalogue: &[Entry], leftovers: &[Entry]) -> Simulated {
    let mut facts = Facts::new();
    let desktop = *random.pick(&["gnome", "kde"]);
    let mut machine = FakeMachine::fedora(random.pick(&["44", "45"]), &desktop.to_uppercase());

    // Up to three cards; sometimes the kernel does not let them be read.
    if random.one_in(12) {
        facts.extend(CARDS.map(|name| (name, None)));
    } else {
        let cards: Vec<_> = (0..random.below(4))
            .map(|_| *random.pick(&SOME_CARDS))
            .collect();
        let devices: Vec<_> = cards
            .iter()
            .map(|(vendor, device, _)| (*vendor, *device, "0x030000"))
            .collect();
        machine = machine.pci(&devices);
        let shown = |name| cards.iter().any(|(_, _, names)| names.contains(&name));
        facts.extend(CARDS.map(|name| (name, Some(shown(name)))));
    }

    let (flags, v3, v2_only) = *random.pick(&[
        (Some(V3_FLAGS), Some(true), Some(false)),
        (Some(V2_FLAGS), Some(false), Some(true)),
        (Some("pni ssse3"), Some(false), Some(false)),
        (None, None, None),
    ]);
    if let Some(flags) = flags {
        machine = machine.file("/proc/cpuinfo", &format!("flags : {flags}\n"));
    }
    let v2 = v3.zip(v2_only).map(|(v3, v2_only)| v3 || v2_only);
    facts.extend([("cpu-x86-64-v3", v3), ("cpu-x86-64-v2-only", v2_only)]);
    facts.extend([("cpu-x86-64-v2", v2)]);

    let (uefi, secure_boot, setup_mode, unknown) = match random.below(11) {
        // A BIOS machine, then one whose firmware variables are hidden.
        0 => (false, Some(false), Some(false), Some(false)),
        1 => (true, None, None, None),
        // The Setup Mode, then a firmware that does not tell it.
        number @ (2 | 3) => (true, Some(false), Some(true), Some(number == 3)),
        4 => (true, Some(false), None, Some(false)),
        number => (true, Some(number % 2 == 0), Some(false), Some(number > 8)),
    };
    if !uefi {
        machine = machine.unreadable_dir("/sys/firmware/efi", ErrorKind::NotFound);
    } else if let Some(on) = secure_boot {
        let list = unknown_mok();
        let enrolled = (unknown == Some(true)).then_some(&list[..]);
        machine = match setup_mode {
            Some(true) => machine.setup_mode(enrolled),
            Some(false) => machine.secure_boot(on, enrolled),
            None => machine.secure_boot(on, enrolled).unreadable(
                "/sys/firmware/efi/efivars/SetupMode-8be4df61-93ca-11d2-aa0d-00e098032b8c",
                ErrorKind::PermissionDenied,
            ),
        };
    }
    // Rare, except where only this key says that Secure Boot is to be turned back on.
    let personal_key = secure_boot.map(|on| uefi && random.one_in(if on { 8 } else { 2 }));
    if personal_key == Some(true) {
        machine = machine.personal_key();
    }
    facts.extend([
        ("personal-key", personal_key),
        ("uefi", Some(uefi)),
        ("secure-boot", secure_boot),
        ("setup-mode", setup_mode),
        ("unknown-mok", unknown),
        // No machine has the copy of the local key and another key.
        ("removable-mok", unknown),
    ]);
    let dell = random.one_in(4);
    if dell {
        machine = self::dell(machine);
    }
    let tpm2 = *random.pick(&[Some(true), Some(true), Some(false), None]);
    if let Some(present) = tpm2 {
        let version = if present { "2\n" } else { "1\n" };
        machine = machine
            .dir("/sys/class/tpm", &["tpm0"])
            .file("/sys/class/tpm/tpm0/tpm_version_major", version);
    }
    let iommu = *random.pick(&[Some(true), Some(true), Some(false), None]);
    if let Some(present) = iommu {
        let units: &[&str] = if present { &["ivhd0"] } else { &[] };
        machine = machine
            .dir("/sys/class/iommu", units)
            .dir("/sys/firmware/acpi/tables", &["FACP"]);
    }
    let btrfs = *random.pick(&[Some(true), Some(false), None]);
    if let Some(present) = btrfs {
        let kind = if present { "btrfs" } else { "ext4" };
        machine = machine.file("/proc/self/mounts", &format!("/dev/sda3 / {kind} rw 0 0\n"));
    }
    facts.extend([("tpm2", tpm2), ("iommu", iommu), ("btrfs", btrfs)]);
    // It changes no choice, only a warning: see `default_kernel.rs`.
    facts.insert("default-kernel-followed", Some(true));

    let mut done = BTreeSet::new();
    let mut known_to_root = BTreeSet::new();
    let mut outdated = BTreeSet::new();
    let mut unknown = BTreeSet::new();
    let mut perhaps_incomplete = Vec::new();
    let mostly_done = random.one_in(4);
    let (signer, signature_accepted) = *random.pick(&[
        (0, Some(true)),
        (0, Some(true)),
        (1, Some(false)),
        (126, None),
    ]);
    machine = machine.command(DRIVER_KEY_CHECK, signer, "");
    // Apart, so that the other answers stay the same.
    let (answer, driver_accepted) =
        *Random(random.0).pick(&[(0, Some(true)), (1, Some(false)), (10, None), (126, None)]);
    machine = machine.command(DRIVER_SIGNATURE_CHECK, answer, "");
    for entry in catalogue {
        let Some(check) = entry.text("check") else {
            continue;
        };
        let succeeds = random.one_in(if mostly_done { 2 } else { 8 })
            || entry.id == "secure-boot-key" && personal_key == Some(true);
        if let Some(without_root) = entry.text("check_without_root") {
            // Only a key that this list has can be the local key.
            let known = succeeds && facts["unknown-mok"] == Some(true);
            let code = if known { 0 } else { 126 };
            machine = machine.command(without_root.trim(), code, "");
            if known {
                const LIST: &str =
                    "/sys/firmware/efi/efivars/MokListRT-605dab50-e046-4300-abb6-3dd810dd8b23";
                let list = [&[6, 0, 0, 0][..], &enrolled_local_key()].concat();
                machine = machine.bytes(LIST, &list).local_key();
                done.insert(entry.id.clone());
            }
        }
        if succeeds && entry.flag("check_needs_root") {
            known_to_root.insert(entry.id.clone());
        } else if succeeds {
            done.insert(entry.id.clone());
        }
        let code = random.below(8);
        if !succeeds && [1, 2, 4].contains(&code) && entry.flag("check_reports_updates") {
            outdated.insert(entry.id.clone());
        }
        if !succeeds && [0, 3].contains(&code) {
            unknown.insert(entry.id.clone());
        }
        machine = match code {
            _ if succeeds => machine.command(check.trim(), 0, ""),
            0 => machine.failing_command(check.trim(), ErrorKind::TimedOut),
            1 => machine.command(check.trim(), 10, ""),
            2 => machine.command(check.trim(), 11, ""),
            3 => machine.command(check.trim(), 127, ""),
            4 => machine.command(check.trim(), 12, ""),
            _ => machine.command(check.trim(), 1, ""),
        };
        if let Some(in_place) = entry.text("check_in_place") {
            machine = machine.command(in_place.trim(), 1, "");
            if !succeeds && code == 5 {
                perhaps_incomplete.push(entry);
            }
        }
    }
    let mut incomplete = BTreeSet::new();
    // Its packages take the place of those of another driver.
    for entry in perhaps_incomplete {
        let mut group = catalogue
            .iter()
            .filter(|e| e.text("choice") == entry.text("choice"));
        if !group.any(|e| done.contains(&e.id) || outdated.contains(&e.id)) {
            let in_place = entry.text("check_in_place").unwrap();
            machine = machine.command(in_place.trim(), 0, "");
            outdated.insert(entry.id.clone());
            incomplete.insert(entry.id.clone());
        }
    }
    // What a key signed is to sign again if this key is to enrol.
    for key in catalogue.iter().filter(|e| e.flag("needs_setup_mode")) {
        if !done.contains(&key.id) {
            let signed = catalogue
                .iter()
                .filter(|e| e.list("requires").contains(&&*key.id));
            signed.for_each(|entry| {
                done.remove(&entry.id);
                outdated.remove(&entry.id);
                unknown.remove(&entry.id);
            });
        }
    }
    let mut shown_leftovers = Vec::new();
    let mut leftover_conflicts = Vec::new();
    let mut replaced_on_request_by = BTreeMap::new();
    for leftover in leftovers {
        let check = leftover.text("check").unwrap().trim();
        // It is there with the personal key, not by chance.
        let drawn = match leftover.id == FORMER_PERSONAL_KEY {
            true => match facts["personal-key"] {
                Some(true) => 0,
                Some(false) => 2,
                None => 1,
            },
            false => random.below(6),
        };
        let reason = match drawn {
            0 => {
                machine = machine.command(check.trim(), 0, "");
                None
            }
            1 => {
                machine = machine.failing_command(check, ErrorKind::TimedOut);
                Some(UndeterminedReason::TimedOut)
            }
            _ => {
                machine = machine.command(check, 1, "");
                continue;
            }
        };
        let owned = |field| {
            leftover
                .list(field)
                .into_iter()
                .map(str::to_owned)
                .collect()
        };
        leftover_conflicts.push((leftover.id.clone(), owned("conflicts")));
        let replacements = owned("replaced_on_request_by");
        replaced_on_request_by.insert(leftover.id.clone(), replacements);
        shown_leftovers.push((leftover.id.clone(), reason));
    }
    // The files of the kernels that are there: only the local key looks for them.
    let applied = &done | &outdated;
    let mut kernels = catalogue.iter().filter(|e| e.flag("unsigned_kernel"));
    let other_kernel = ("other-cachyos-kernel".to_owned(), None);
    let has_cachyos =
        kernels.any(|e| applied.contains(&e.id)) || shown_leftovers.contains(&other_kernel);
    if has_cachyos {
        machine = machine.dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.fc45.x86_64"]);
    }
    let to_sign = match facts["unknown-mok"] {
        Some(false) => Some(false),
        _ if !has_cachyos => Some(false),
        // Without a copy to compare, the unknown key is perhaps this one.
        Some(true) => done.contains(MOK).then_some(true),
        None => None,
    };
    facts.insert("cachyos-with-local-key", to_sign);
    Simulated {
        dell,
        machine,
        desktop,
        facts,
        applied,
        known_to_root,
        incomplete,
        unknown,
        signature_accepted,
        driver_accepted,
        leftovers: shown_leftovers,
        leftover_conflicts,
        replaced_on_request_by,
        done,
    }
}

/// Mostly the modifications that have rules, which are the interesting ones, and
/// sometimes the action of a leftover to refuse.
fn choose(random: &mut Random, catalogue: &[Entry], leftovers: &[Entry]) -> Choices {
    let mut some = |limit| -> Vec<String> {
        let number = random.below(limit);
        let one = |random: &mut Random| {
            if random.one_in(2) {
                random.pick(&DELICATE).to_string()
            } else {
                random.pick(catalogue).id.clone()
            }
        };
        (0..number).map(|_| one(random)).collect()
    };
    let (mut added, mut refused) = (some(4), some(4));
    // Few machines have an unknown key: these choices are too rare otherwise.
    if random.one_in(8) {
        let signed = ["nvidia-signed", "nvidia-signed-580xx"];
        added.push(random.pick(&signed).to_string());
        if random.one_in(3) {
            refused.push(REMOVAL.into());
        }
    }
    for leftover in leftovers.iter().filter(|l| l.text("commands").is_some()) {
        if random.one_in(6) {
            refused.push(leftover.id.clone());
        }
    }
    Choices { added, refused }
}

/// Whether Secure Boot is on, or to be turned back on.
fn needs_signatures(simulated: &Simulated) -> Option<bool> {
    let facts = ["secure-boot", "setup-mode", "personal-key"].map(|name| simulated.facts[name]);
    if facts.contains(&Some(true)) {
        Some(true)
    } else if facts.contains(&None) {
        None
    } else {
        Some(false)
    }
}

/// The CachyOS kernel of this computer, whatever Secure Boot allows.
fn variant(simulated: &Simulated) -> String {
    let is = |name: &str| simulated.facts[name] == Some(true);
    let is_too_old = simulated.facts["cpu-x86-64-v2"] == Some(false);
    let id = if is("gpu-nvidia-580xx") || is("cpu-x86-64-v2-only") || is_too_old {
        "lts"
    } else if is("gpu-nvidia-current") {
        "gcc"
    } else {
        "lto"
    };
    format!("kernel-cachyos-{id}")
}

/// What these choices ask for here: each variant stands for the CachyOS kernel.
fn about_this_computer(
    mut choices: Choices,
    catalogue: &[Entry],
    simulated: &Simulated,
) -> Choices {
    let kernels = catalogue.iter().filter(|e| e.flag("unsigned_kernel"));
    let kernels: Vec<_> = kernels.map(|e| e.id.clone()).collect();
    for id in choices.added.iter_mut().filter(|id| kernels.contains(id)) {
        *id = variant(simulated);
    }
    if choices.refused.iter().any(|id| kernels.contains(id)) {
        choices.refused.extend(kernels);
    }
    choices
}

/// Whether the desktop and the facts allow it.
fn suits(entry: &Entry, simulated: &Simulated) -> bool {
    let desktops = entry.list("desktops");
    let is = |name: &&str, value| simulated.facts[name] == Some(value);
    let when_any = entry.list("when_any");
    let depends_on_secure_boot = !entry.list("requires_if_secure_boot").is_empty();
    (desktops.is_empty() || desktops.contains(&simulated.desktop))
        && entry.list("when").iter().all(|name| is(name, true))
        && entry.list("when_none").iter().all(|name| is(name, false))
        && (when_any.is_empty() || when_any.iter().any(|name| is(name, true)))
        && !(depends_on_secure_boot && needs_signatures(simulated).is_none())
        && !(entry.flag("unsigned_kernel") && !knows_the_nvidia_cards(simulated))
}

const SIGNING: &str = "kernel-cachyos-signing";
const LOCAL_SIGNING: &str = "kernel-cachyos-local-signing";
const MOK: &str = "secure-boot-mok";

/// Whether the local key signs those that are there once these are applied, or the first one,
/// which comes signed if this key is enrolled.
fn are_signed_locally(will_be_done: impl Fn(&str) -> bool, simulated: &Simulated) -> bool {
    let comes_signed = simulated.done.contains(MOK) && shows_no_kernel(simulated);
    has_local_signature(&will_be_done, simulated) || comes_signed && !will_be_done(REMOVAL)
}

/// As above, without the one that is still to come.
fn has_local_signature(will_be_done: impl Fn(&str) -> bool, simulated: &Simulated) -> bool {
    simulated.facts["cachyos-with-local-key"] == Some(true)
        && (will_be_done(LOCAL_SIGNING) || simulated.applied.contains(LOCAL_SIGNING))
        && !will_be_done(REMOVAL)
}

/// One may be there all the same, if a check gave no answer.
fn shows_no_kernel(simulated: &Simulated) -> bool {
    let mut kernels = ["lto", "gcc", "lts"].iter();
    !simulated.is_certain(OTHER_CACHYOS)
        && !kernels.any(|name| {
            let kernel = format!("kernel-cachyos-{name}");
            simulated.applied.contains(&kernel)
        })
}

/// Whether the CachyOS kernels are signed once these are applied: nothing if this is not
/// known. The script of another version has perhaps not signed one that these bring.
fn are_signed(
    will_be_done: impl Fn(&str) -> bool,
    catalogue: &[Entry],
    simulated: &Simulated,
) -> Option<bool> {
    if are_signed_locally(&will_be_done, simulated) {
        return Some(true);
    }
    are_signed_by_the_personal_key(will_be_done, catalogue, simulated)
}

fn are_signed_by_the_personal_key(
    will_be_done: impl Fn(&str) -> bool,
    catalogue: &[Entry],
    simulated: &Simulated,
) -> Option<bool> {
    if !will_be_done("secure-boot-key") {
        return Some(false);
    }
    let mut kernels = catalogue.iter().filter(|e| e.flag("unsigned_kernel"));
    let brings_one = kernels.any(|e| will_be_done(&e.id) && !simulated.applied.contains(&e.id));
    let is_there = simulated.applied.contains(SIGNING);
    if will_be_done(SIGNING) || is_there && !brings_one {
        return Some(true);
    }
    (!is_there && !simulated.unknown.contains(SIGNING)).then_some(false)
}

/// The prerequisites: one of each of these lists is needed.
fn prerequisites<'e>(entry: &'e Entry, simulated: &Simulated) -> Vec<Vec<&'e str>> {
    let mut lists: Vec<_> = entry
        .list("requires")
        .into_iter()
        .map(|id| vec![id])
        .collect();
    lists.push(entry.list("requires_any"));
    if needs_signatures(simulated) == Some(true) {
        let mut keys = entry.list("requires_if_secure_boot");
        // Next to an NVIDIA card, a CachyOS kernel refuses the driver that a key of the firmware signed.
        if entry.text("choice").is_none() && may_have_nvidia(simulated) && keys.contains(&MOK) {
            keys = vec![MOK];
        }
        lists.push(keys);
    }
    if may_have_nvidia(simulated) {
        lists.push(entry.list("requires_if_nvidia"));
    }
    lists.retain(|list| !list.is_empty());
    lists
}

/// Among these modifications, those that cannot come before the Setup Mode.
fn blocked<'e>(planned: &[&'e Entry], simulated: &Simulated) -> BTreeSet<&'e str> {
    if simulated.facts["setup-mode"] == Some(true) {
        return BTreeSet::new();
    }
    held_back(planned, simulated, |one| {
        one.flag("needs_setup_mode") && !simulated.done.contains(&one.id)
    })
}

/// Among these modifications, these ones and those that cannot come without them.
fn held_back<'e>(
    planned: &[&'e Entry],
    simulated: &Simulated,
    is_first: impl Fn(&Entry) -> bool,
) -> BTreeSet<&'e str> {
    let mut blocked = BTreeSet::new();
    loop {
        let more: Vec<_> = planned
            .iter()
            .filter(|one| !blocked.contains(one.id.as_str()))
            .filter(|one| {
                let is_free = |id: &&str| {
                    planned.iter().any(|other| other.id == **id) && !blocked.contains(*id)
                };
                let lists = prerequisites(one, simulated);
                is_first(one) || lists.iter().any(|list| !list.iter().any(is_free))
            })
            .map(|one| one.id.as_str())
            .collect();
        if more.is_empty() {
            return blocked;
        }
        blocked.extend(more);
    }
}

/// The detections in the way that the modification which lifts them ends. Empty
/// if anything else is in the way, or if nothing lifts them.
fn lifted(entry: &Entry, catalogue: &[Entry], simulated: &Simulated) -> Vec<String> {
    let lift = entry.text("ruled_out_unless");
    let Some(lift) = lift.and_then(|id| catalogue.iter().find(|entry| entry.id == id)) else {
        return Vec::new();
    };
    let mut free = Entry {
        fields: entry.fields.clone(),
        id: entry.id.clone(),
    };
    free.fields.remove("when_none");
    let mut in_the_way = entry.list("when_none");
    in_the_way.retain(|name| simulated.facts[name] != Some(false));
    let ended =
        |name: &&str| simulated.facts[name] == Some(true) && lift.list("when").contains(name);
    if suits(&free, simulated) && suits(lift, simulated) && in_the_way.iter().all(ended) {
        in_the_way.into_iter().map(str::to_owned).collect()
    } else {
        Vec::new()
    }
}

/// Whether nothing says that its desktop or its hardware is absent.
fn may_have_its_hardware(entry: &Entry, simulated: &Simulated) -> bool {
    let desktops = entry.list("desktops");
    let absent = |name: &&str| simulated.facts[name] == Some(false);
    let when_any = entry.list("when_any");
    (desktops.is_empty() || desktops.contains(&simulated.desktop))
        && !entry.list("when").iter().any(absent)
        && (when_any.is_empty() || !when_any.iter().all(absent))
}

fn in_conflict(one: &Entry, other: &Entry) -> bool {
    let declares = |a: &Entry, b: &Entry| a.list("conflicts").contains(&b.id.as_str());
    let same_choice = one.text("choice").is_some() && one.text("choice") == other.text("choice");
    declares(one, other) || declares(other, one) || same_choice
}

/// The name of a detection in the catalogue.
fn name_of(detection: Detection) -> String {
    let name = toml::Value::try_from(detection).unwrap();
    name.as_str().unwrap().to_owned()
}

/// A list that a bugged interface could send instead of this one.
fn tamper(random: &mut Random, list: &mut Vec<String>, others: &[&Entry]) {
    match random.below(4) {
        0 | 1 => {
            let place = random.below(list.len() + 1);
            // A driver that comes before the local key is too rare otherwise.
            let drivers = others.iter().filter(|e| e.text("choice") == Some("nvidia"));
            let drivers: Vec<_> = drivers.copied().collect();
            let from = if random.one_in(4) { &drivers } else { others };
            list.insert(place, random.pick(from).id.clone());
        }
        2 if !list.is_empty() => {
            list.remove(random.below(list.len()));
        }
        _ if !list.is_empty() => {
            let (one, other) = (random.below(list.len()), random.below(list.len()));
            list.swap(one, other);
        }
        _ => {}
    }
}

/// Whether the root helper may apply this list, by the rules of the ticket.
fn is_acceptable(
    list: &[String],
    catalogue: &[Entry],
    leftovers: &[Entry],
    simulated: &Simulated,
) -> bool {
    let listed = |id: &str| list.iter().position(|listed| listed == id);
    let modification = |id: &String| catalogue.iter().find(|entry| entry.id == *id);
    list.iter().enumerate().all(|(index, id)| {
        let earlier = &list[..index];
        let Some(one) = modification(id) else {
            let leftover = leftovers.iter().find(|entry| entry.id == *id).unwrap();
            let conditions = leftover.list("when_none");
            return leftover.text("commands").is_some()
                && simulated.is_certain(id)
                && conditions
                    .iter()
                    .all(|name| simulated.facts[name] == Some(false))
                && !earlier.contains(id)
                && list[index..]
                    .iter()
                    .all(|later| modification(later).is_none());
        };
        // The modification that lifts an exclusion comes after this one.
        let lift = one
            .text("ruled_out_unless")
            .filter(|_| !lifted(one, catalogue, simulated).is_empty());
        let lift_comes = |lift| listed(lift).is_some() || simulated.applied.contains(lift);
        let needed = prerequisites(one, simulated);
        let ready = |id: &&str| match listed(id) {
            Some(place) => place < index,
            // The script of another version perhaps does not sign the next kernel.
            None if *id == SIGNING => simulated.done.contains(*id),
            None if simulated.known_to_root.contains(*id) => true,
            None => simulated.applied.contains(*id) && !simulated.incomplete.contains(*id),
        };
        lift.map_or(suits(one, simulated), lift_comes)
            && !(one.flag("needs_setup_mode") && simulated.facts["setup-mode"] != Some(true))
            && needed.iter().all(|candidates| candidates.iter().any(ready))
            && !earlier.contains(id)
            && (listed(MOK).is_none()
                // Root compares the key itself, where the plan may not know it.
                || simulated.known_to_root.contains(MOK)
                || simulated.kept_until_the_local_key(one, catalogue).is_none())
            && !earlier
                .iter()
                .any(|other| in_conflict(one, modification(other).unwrap_or(one)))
    })
}

const NEEDS: [&str; 4] = [
    "requires",
    "requires_any",
    "requires_if_secure_boot",
    "requires_if_nvidia",
];

/// Whether the user added it, or something retained that needs it.
fn is_asked(one: &Entry, retained: &[&Entry], choices: &Choices) -> bool {
    let needs = |other: &Entry| {
        NEEDS
            .iter()
            .any(|field| other.list(field).contains(&one.id.as_str()))
    };
    choices.added.contains(&one.id)
        || retained
            .iter()
            .any(|other| needs(other) && is_asked(other, retained, choices))
}

/// What is wrong with a plan. An empty list is the only good answer.
fn violations(
    plan: &Plan,
    catalogue: &[Entry],
    simulated: &Simulated,
    choices: &Choices,
) -> Vec<String> {
    let entry = |id: &str| catalogue.iter().find(|entry| entry.id == id).unwrap();
    let retained: Vec<_> = plan
        .retained
        .iter()
        .map(|r| entry(&r.modification.id))
        .collect();
    let place = |id: &str| retained.iter().position(|entry| entry.id == id);
    let is_retained = |id: &str| place(id).is_some();
    let added = |id: &str| choices.added.iter().any(|added| added == id);
    let refused = |id: &str| choices.refused.iter().any(|refused| refused == id);
    let waiting: Vec<_> = blocked_by_the_key(plan)
        .iter()
        .map(|id| entry(id))
        .collect();
    let after_key = after_the_local_key(plan);
    let after_key: Vec<_> = after_key.iter().map(|id| entry(id)).collect();
    let planned = [&retained[..], &waiting[..], &after_key[..]].concat();
    let is_planned = |id: &str| planned.iter().any(|entry| entry.id == id);
    let blocked = blocked(&planned, simulated);
    let mut wrong = Vec::new();
    let mut check = |right: bool, id: &str, rule: &str| {
        if !right {
            wrong.push(format!("{id}: {rule}"));
        }
    };

    // What waits for the Setup Mode is told, and only that.
    let expected: BTreeSet<_> = blocked
        .iter()
        .filter(|id| !simulated.done.contains(**id))
        .copied()
        .collect();
    let told: BTreeSet<_> = waiting.iter().map(|one| one.id.as_str()).collect();
    check(told == expected, "setup mode", "wrongly set aside");
    let warned: Vec<_> = plan
        .warnings
        .iter()
        .filter_map(|warning| match warning {
            Warning::SetupModeNeeded { key, dependents }
            | Warning::RiskySetupModeAvoided { key, dependents } => {
                Some(std::iter::once(key).chain(dependents))
            }
            _ => None,
        })
        .flatten()
        .map(String::as_str)
        .collect();
    let once = warned.len() == waiting.len();
    let same = warned.into_iter().collect::<BTreeSet<_>>() == expected;
    check(once && same, "setup mode", "wrongly announced");
    // What the local key signs only comes once this key is enrolled, if it would replace a driver
    // that is there, or if it is a kernel.
    let asks_for_it = is_retained(MOK) && !simulated.done.contains(MOK);
    let ready = planned.iter().filter(|one| !blocked.contains(&*one.id));
    let ready: Vec<_> = ready.copied().collect();
    let kept_by = |one: &Entry| {
        let kept = simulated.kept_until_the_local_key(one, catalogue);
        kept.filter(|_| asks_for_it)
    };
    let kept: Vec<_> = ready
        .iter()
        .filter_map(|one| kept_by(one))
        .flatten()
        .collect();
    let held = if ready.iter().any(|one| kept_by(one).is_some()) {
        held_back(&ready, simulated, |one| kept_by(one).is_some())
    } else {
        BTreeSet::new()
    };
    let held = held.into_iter().filter(|id| !simulated.done.contains(*id));
    let expected: BTreeSet<_> = held.map(str::to_owned).collect();
    let told: BTreeSet<_> = after_key.iter().map(|one| one.id.clone()).collect();
    check(told == expected, MOK, "does not come first");
    let warned: Vec<_> = plan
        .warnings
        .iter()
        .filter_map(|warning| match warning {
            Warning::LocalKeyFirst { key, waiting, kept } => Some((key, waiting, kept)),
            _ => None,
        })
        .collect();
    let is_warned = match warned[..] {
        [] => expected.is_empty(),
        [(key, waiting, stays)] => {
            key == MOK && BTreeSet::from_iter(waiting.iter().cloned()) == expected && *stays == kept
        }
        _ => false,
    };
    check(is_warned, MOK, "wrongly announced");
    // Nobody has to go through the Setup Mode without having asked for it.
    let fact_is_yes = |name: &str| simulated.facts[name] == Some(true);
    let missing = |name: &str| !fact_is_yes(name);
    let key_on_request = missing("personal-key") && !simulated.done.contains("secure-boot-key");
    // What the user added may be done already, and still need what is not.
    let added_too = choices.added.iter().map(|id| entry(id));
    let asking: Vec<_> = planned.iter().copied().chain(added_too).collect();
    let key_is_asked = is_asked(entry("secure-boot-key"), &asking, choices);
    check(
        !key_on_request || !is_planned("secure-boot-key") || key_is_asked,
        "setup mode",
        "proposed although nobody asked for it",
    );
    // In Setup Mode, neither a driver, before the user chooses.
    let usage_is_open = fact_is_yes("setup-mode") && key_on_request && !added("secure-boot-key");
    for one in retained.iter().filter(|_| usage_is_open) {
        let driver = one.text("choice") == Some("nvidia");
        let free = simulated.applied.contains(&one.id) || is_asked(one, &retained, choices);
        check(!driver || free, &one.id, "chosen before the usage");
    }
    let to_choose = usages(plan);
    check(
        usage_is_open || to_choose.is_none(),
        "setup mode",
        "no usage to choose",
    );
    // On a Dell, the way to the Setup Mode is only shown on request, with its risk.
    let tells = |kind: fn(&Warning) -> bool| plan.warnings.iter().any(kind);
    let accepted = added("secure-boot-key");
    for (told, expected) in [
        (
            tells(|w| matches!(w, Warning::RiskySetupModeAvoided { .. })),
            simulated.dell && !accepted,
        ),
        (
            tells(|w| matches!(w, Warning::RiskySetupMode { .. })),
            simulated.dell && accepted,
        ),
        (
            tells(|w| matches!(w, Warning::SetupModeNeeded { .. })),
            !simulated.dell || accepted,
        ),
    ] {
        let expected = expected && !waiting.is_empty();
        check(told == expected, "setup mode", "wrong risk");
    }
    let reminders: Vec<_> = plan
        .warnings
        .iter()
        .filter_map(|warning| match warning {
            Warning::TurnSecureBootBackOn { key } => Some(("turn on", key.as_deref())),
            Warning::CheckSecureBootAfterRestart { key } => Some(("check", Some(key.as_str()))),
            Warning::SecureBootStillOff { key, .. } => Some(("still off", Some(key.as_str()))),
            _ => None,
        })
        .collect();
    let key = "secure-boot-key";
    let done = simulated.done.contains(key);
    let fact = |name| simulated.facts[name];
    let expected = if fact("setup-mode") == Some(true) {
        vec![match (done, is_retained(key)) {
            (true, _) => ("turn on", Some(key)),
            (false, true) => ("check", Some(key)),
            (false, false) => ("turn on", None),
        }]
    } else if fact("personal-key") == Some(true)
        && [fact("secure-boot"), fact("setup-mode")] == [Some(false); 2]
    {
        vec![("still off", Some(key))]
    } else {
        Vec::new()
    };
    check(reminders == expected, "setup mode", "wrong reminder");

    // A kernel only comes next to a driver that it can have, and the plan says why.
    for warning in &plan.warnings {
        if let Warning::KernelNeedsDriver {
            kernel, applied, ..
        } = warning
        {
            let is_right = in_conflict(entry(kernel), entry(applied))
                && simulated.applied.contains(applied)
                && !is_retained(kernel)
                && !is_retained("nvidia-driver")
                && !is_retained("nvidia-driver-580xx");
            check(is_right, kernel, "wrongly left out");
        }
    }
    // A kernel that Secure Boot refuses, and still will, is never the default one.
    let will_be_done = |id: &str| is_retained(id) || simulated.done.contains(id);
    let signed = are_signed(will_be_done, catalogue, simulated);
    let mut refused_kernels: Vec<_> = catalogue
        .iter()
        .filter(|one| one.flag("unsigned_kernel") && simulated.applied.contains(&one.id))
        .map(|one| one.id.clone())
        .collect();
    if simulated.is_certain(OTHER_CACHYOS) {
        refused_kernels.push(OTHER_CACHYOS.into());
    }
    let is_refused = signed == Some(false) || !accept_the_driver(will_be_done, simulated);
    refused_kernels.retain(|_| fact("secure-boot") == Some(true) && is_refused);
    let told = plan.warnings.iter().find_map(|warning| match warning {
        Warning::RefusedKernels {
            refused,
            fedora_default,
            ways,
        } => Some((refused, *fedora_default, ways)),
        _ => None,
    });
    let expected = match signed {
        Some(true) => KernelRefusal::RefusesDriver,
        None => KernelRefusal::Undetermined,
        // No machine of this test has another key that would sign them.
        Some(false) if is_retained(REMOVAL) => KernelRefusal::LosesKey,
        Some(false) => KernelRefusal::NotSigned,
    };
    check(
        told.is_none_or(|(refused, ..)| refused.cause == expected),
        FEDORA,
        "wrong cause",
    );
    let named = told.map(|(refused, ..)| refused.kernels.clone());
    check(
        named.unwrap_or_default() == refused_kernels,
        FEDORA,
        "wrong refused kernels",
    );
    if let Some((_, state, ways)) = told {
        let expected = match (simulated.done.contains(FEDORA), is_retained(FEDORA)) {
            (true, _) => FedoraDefault::Done,
            (false, true) => FedoraDefault::ToRun,
            (false, false) => FedoraDefault::LeftOut,
        };
        check(state == expected, FEDORA, "wrong state");
        let left_out = !is_retained(FEDORA);
        let rival = added("kernel-cachyos-default") && is_retained("kernel-cachyos-default");
        check(!left_out || refused(FEDORA) || rival, FEDORA, "left out");
        check(
            !is_retained("kernel-cachyos-default")
                || refused_kernels.is_empty()
                || rival
                || refused(FEDORA),
            FEDORA,
            "undone",
        );
        check(
            ways.last() == Some(&WayOut::TurnSecureBootOff),
            FEDORA,
            "no way back",
        );
    }

    for (index, one) in retained.iter().enumerate() {
        let id = one.id.as_str();
        for other in &retained[index + 1..] {
            check(id != other.id, id, "retained twice");
            let names = format!("{id} and {}", other.id);
            check(!in_conflict(one, other), &names, "incompatible");
        }
        let before = |id: &&str| place(id).is_some_and(|place| place < index);
        // One that is already done stays there without what waits.
        for candidates in prerequisites(one, simulated) {
            let waits = |id: &&str| after_key.iter().any(|one| one.id == **id);
            let satisfied = candidates.iter().any(|id| before(id) || waits(id));
            let satisfied = satisfied || blocked.contains(id);
            check(satisfied, id, "no prerequisite before it");
        }
        // What rules it out is only lifted on request, and by what comes with it.
        let lifts = !lifted(one, catalogue, simulated).is_empty();
        let lift = one.text("ruled_out_unless");
        let follows = lift.is_some_and(|lift| place(lift).is_some_and(|place| place > index));
        check(
            suits(one, simulated) || lifts && is_asked(one, &retained, choices) && follows,
            id,
            "does not suit the machine",
        );
        check(!refused(id), id, "retained although refused");

        // What the user must ask for, directly or not, never comes by itself.
        let needs = |other: &Entry| {
            NEEDS.iter().any(|field| other.list(field).contains(&id))
                || other.text("ruled_out_unless") == Some(id)
                    && !lifted(other, catalogue, simulated).is_empty()
        };
        if one.only_on_request() && !(one.flag("unsigned_kernel") && simulated.applied.contains(id))
        {
            let kept = id == "secure-boot-mok" && simulated.keeps_the_enrolled_key(plan)
                || id == FEDORA && !refused_kernels.is_empty();
            let asked =
                kept || added(id) || !choices.added.is_empty() && planned.iter().any(|o| needs(o));
            check(asked, id, "retained although nobody asked for it");
        }
        if one.flag("on_demand") {
            check(retained.iter().any(|o| needs(o)), id, "useless on demand");
        }
        let to_run = plan.retained[index].to_run();
        check(to_run != simulated.done.contains(id), id, "wrong state");
    }

    for one in catalogue {
        let id = one.id.as_str();
        if one.text("mode") == Some("essential") {
            check(is_retained(id), id, "essential but not retained");
        }
        let shown = plan.excluded.iter().filter(|e| e.modification.id == id);
        let shown = shown.count() + usize::from(is_retained(id));
        let silent = one.flag("on_demand") && !added(id) && !refused(id)
            || one.flag("unsigned_kernel")
                && !simulated.applied.contains(id)
                && variant(simulated) != id;
        check(shown == 1 || silent && shown == 0, id, "not shown once");
    }

    // An empty plan would break none of the rules above: every exclusion must
    // be justified.
    for excluded in &plan.excluded {
        let one = entry(&excluded.modification.id);
        let id = one.id.as_str();
        let rival = |other: &String| is_planned(other) && in_conflict(one, entry(other));
        // These detections, named by one of these fields, all have this answer.
        let answered = |detections: &[Detection], fields: &[&str], answer| {
            let listed: Vec<_> = fields.iter().flat_map(|field| one.list(field)).collect();
            !detections.is_empty()
                && detections.iter().all(|detection| {
                    let name = name_of(*detection);
                    listed.contains(&name.as_str()) && simulated.facts[name.as_str()] == answer
                })
        };
        let reasons = || std::iter::once(&excluded.reason).chain(&excluded.other_reasons);
        let is_justified = |reason: &ExcludedReason| match reason {
            ExcludedReason::OtherDesktop { .. } => {
                !one.list("desktops").contains(&simulated.desktop)
            }
            ExcludedReason::NotDetected { detections } => {
                answered(detections, &["when"], Some(false))
            }
            ExcludedReason::NoneDetected { detections } => {
                answered(detections, &["when_any"], Some(false))
                    && detections.len() == one.list("when_any").len()
            }
            ExcludedReason::RuledOut {
                detections,
                lifted_by,
            } => {
                let lift = one
                    .text("ruled_out_unless")
                    .filter(|lift| !refused(lift) && !lifted(one, catalogue, simulated).is_empty());
                answered(detections, &["when_none"], Some(true)) && lifted_by.as_deref() == lift
            }
            ExcludedReason::Undetermined { detections } => {
                let on_secure_boot = !one.list("requires_if_secure_boot").is_empty();
                detections.iter().all(|detection| {
                    let cards = [Detection::GpuNvidiaCurrent, Detection::GpuNvidia580xx];
                    answered(&[*detection], &["when", "when_any", "when_none"], None)
                        || one.flag("unsigned_kernel")
                            && cards.contains(detection)
                            && simulated.facts[name_of(*detection).as_str()].is_none()
                        || on_secure_boot
                            && [
                                Detection::SecureBoot,
                                Detection::SetupMode,
                                Detection::PersonalKey,
                            ]
                            .contains(detection)
                            && simulated.facts[name_of(*detection).as_str()].is_none()
                })
            }
            // Which ones wait is checked above.
            ExcludedReason::AwaitingSetupMode { key } | ExcludedReason::RiskySetupMode { key } => {
                let avoided = matches!(reason, ExcludedReason::RiskySetupMode { .. });
                avoided == (simulated.dell && !added("secure-boot-key"))
                    && key == "secure-boot-key"
                    && suits(one, simulated)
                    && !refused(id)
                    && excluded.other_reasons.is_empty()
                    && simulated.facts["secure-boot"] == Some(true)
            }
            // As above.
            ExcludedReason::AwaitingLocalKey { key } => {
                key == MOK
                    && suits(one, simulated)
                    && !refused(id)
                    && excluded.other_reasons.is_empty()
            }
            ExcludedReason::KeyOnRequest { key, setup_mode } => {
                let is_kernel = one.flag("unsigned_kernel");
                // The other key for the driver is of no use without Secure Boot, and a kernel only
                // takes the key that can be enrolled now.
                let only_this = |list: &Vec<&str>| {
                    let mut possible = list.iter().filter(|id| suits(entry(id), simulated));
                    possible.next() == Some(&key.as_str())
                        && (possible.next().is_none() || is_kernel)
                };
                let is_missing = if *setup_mode {
                    key == "secure-boot-key" && key_on_request
                } else {
                    key == MOK && is_kernel && !simulated.done.contains(MOK)
                };
                is_missing
                    && !is_planned(key)
                    && !added(id)
                    && prerequisites(one, simulated).iter().any(only_this)
            }
            // The driver has its module here.
            ExcludedReason::DriverModuleMissing => false,
            // No restart is expected here.
            ExcludedReason::UndoesBeforeRestart { .. } => false,
            ExcludedReason::Refused => refused(id),
            ExcludedReason::NotSelected => {
                let waits = usage_is_open && one.flag("before_secure_boot");
                // The enrolled key only came with the kernel that is there: the user chooses the driver.
                let has_kernel = retained.iter().any(|one| one.flag("unsigned_kernel"));
                let has_its_key = one.list("requires_if_secure_boot").contains(&MOK)
                    && is_retained(MOK)
                    && has_kernel;
                (one.only_on_request() || waits || has_its_key) && !added(id) && !refused(id)
            }
            ExcludedReason::OtherApplied { applied } => {
                let other = entry(applied);
                simulated.applied.contains(applied)
                    && other.text("choice") == one.text("choice")
                    && other.id != one.id
                    && !is_retained(applied)
            }
            ExcludedReason::LeftoverInPlace { leftover }
            | ExcludedReason::UnsupportedReplacement { leftover } => {
                let supported = matches!(reason, ExcludedReason::LeftoverInPlace { .. });
                leftover == RPM_FUSION
                    && simulated.shows(leftover)
                    && one.text("choice") == Some("nvidia")
                    && simulated.replaced_on_request_by[leftover].contains(&one.id) == supported
            }
            ExcludedReason::LeftoverIncompatible { leftovers } => {
                !added(id) && *leftovers == simulated.leftovers_against(plan, id)
            }
            ExcludedReason::NotRequired => one.flag("on_demand"),
            ExcludedReason::OtherChoice { retained } => {
                rival(retained) && one.text("choice") == entry(retained).text("choice")
            }
            ExcludedReason::NoSubstitute { preselected } => {
                let first = entry(preselected);
                let empty = !retained
                    .iter()
                    .any(|other| other.text("choice") == one.text("choice"));
                empty && first.id != one.id && first.text("choice") == one.text("choice")
            }
            ExcludedReason::Incompatible { with } => {
                let is_in_place = |other: &String| {
                    plan.warnings.iter().any(|w| {
                        matches!(w, Warning::KernelNeedsDriver { kernel, applied, .. }
                            if kernel == id && applied == other)
                    })
                };
                !with.is_empty() && with.iter().all(|other| rival(other) || is_in_place(other))
            }
            ExcludedReason::MissingPrerequisites { missing } => {
                let mut requires = one.list("requires");
                let lift = one.text("ruled_out_unless").filter(|lift| refused(lift));
                requires.extend(lift.filter(|_| !lifted(one, catalogue, simulated).is_empty()));
                let absent = |id: &String| requires.contains(&id.as_str()) && !is_retained(id);
                !missing.is_empty() && missing.iter().all(absent)
            }
            ExcludedReason::NoAlternativePrerequisite { candidates } => {
                !candidates.is_empty() && !candidates.iter().any(|id| is_retained(id))
            }
        };
        check(
            reasons().all(is_justified),
            id,
            "excluded for a wrong reason",
        );
        // No cause may be left out, nor told twice.
        let mut named = BTreeSet::new();
        for reason in reasons() {
            let of = |ids: &[String]| ids.to_vec();
            let names = match reason {
                ExcludedReason::NotDetected { detections }
                | ExcludedReason::RuledOut { detections, .. }
                | ExcludedReason::NoneDetected { detections }
                | ExcludedReason::Undetermined { detections } => {
                    detections.iter().map(|d| name_of(*d)).collect()
                }
                ExcludedReason::OtherChoice { retained } => vec![retained.clone()],
                ExcludedReason::Incompatible { with } => of(with),
                ExcludedReason::LeftoverIncompatible { leftovers } => of(leftovers),
                ExcludedReason::Refused => vec!["refused".into()],
                _ => Vec::new(),
            };
            for name in names {
                check(named.insert(name.clone()), id, "a cause named twice");
            }
        }
        let fact = |name: &str| simulated.facts[name];
        let when = one.list("when").into_iter();
        let when = when.filter(|name| fact(name) != Some(true));
        let when_none = one.list("when_none").into_iter();
        let when_none = when_none.filter(|name| fact(name) != Some(false));
        let rivals = retained.iter().filter(|other| in_conflict(one, other));
        // What waits for a key has no other reason.
        let waits = blocked.contains(id) || after_key.iter().any(|one| one.id == id);
        // Nor has the default place of a kernel that gives way to a driver. The kernel of Fedora
        // only repairs what this leaves: nobody asked for it, and leaving it out would change nothing.
        let gives_way = plan.warnings.iter().any(|w| match w {
            Warning::KernelNeedsDriver { kernel, .. } => {
                one.list("requires_any").contains(&&**kernel)
            }
            _ => false,
        });
        let mut repaired = plan.retained.iter();
        let is_repair = repaired.any(|r| {
            r.modification.id == FEDORA && matches!(r.reason, RetainedReason::RefusedKernels(_))
        });
        let lacks_kernel = gives_way && is_repair;
        let rivals = rivals.filter(|other| other.id != FEDORA || !waits && !lacks_kernel);
        let causes = when.chain(when_none).chain(rivals.map(|r| r.id.as_str()));
        let leftovers = simulated.leftovers_against(plan, id).into_iter();
        for leftover in leftovers.filter(|_| !added(id)) {
            let rule = format!("{leftover} is not named");
            check(named.contains(&leftover), id, &rule);
        }
        for cause in causes.chain(refused(id).then_some("refused")) {
            check(named.contains(cause), id, &format!("{cause} is not named"));
        }
        // What excludes a modification that suits the machine is checked too.
        let can_come =
            |one: &Entry| suits(one, simulated) || !lifted(one, catalogue, simulated).is_empty();
        // So is a kernel that Secure Boot would refuse.
        let relevant = can_come(one)
            || one.flag("unsigned_kernel")
            || catalogue
                .iter()
                .any(|other| other.id != one.id && in_conflict(one, other) && can_come(other));
        check(
            excluded.state.is_some() == relevant,
            id,
            "wrongly checked or not",
        );
        // Not following a choice without an error needs a reason of the machine.
        if added(id) && can_come(one) {
            let needs_the_unsuited = [
                one.list("requires"),
                one.list("requires_any"),
                one.list("requires_if_secure_boot"),
                one.list("requires_if_nvidia"),
            ]
            .concat()
            .iter()
            .any(|id| !suits(entry(id), simulated));
            let waits = waiting.iter().chain(&after_key).any(|one| one.id == id);
            let undone = id == "kernel-cachyos-default" && !refused_kernels.is_empty();
            // The kernel of CachyOS and what needs it, next to a driver that is not for it.
            let kernel_waits = plan.warnings.iter().any(|w| match w {
                Warning::KernelNeedsDriver { kernel, .. } => {
                    kernel == id || prerequisites(one, simulated).concat().contains(&&**kernel)
                }
                _ => false,
            });
            let excused =
                one.flag("on_demand") || needs_the_unsuited || waits || undone || kernel_waits;
            check(excused, id, "added by the user, but left out");
        }
    }

    // What is applied is never replaced without being asked, even if it no
    // longer suits the machine, unless its hardware is gone.
    let is_applied = |one: &Entry| simulated.applied.contains(&one.id);
    for one in catalogue.iter().filter(|one| is_applied(one)) {
        let id = one.id.as_str();
        let mut rivals: Vec<_> = retained
            .iter()
            .filter(|other| !is_retained(id) && in_conflict(one, other))
            .collect();
        for other in &rivals {
            let same_choice =
                one.text("choice").is_some() && one.text("choice") == other.text("choice");
            let free = !same_choice || is_applied(other) || !may_have_its_hardware(one, simulated);
            let names = format!("{id} by {}", other.id);
            let asked = is_asked(other, &retained, choices);
            check(free || asked, &names, "replaced without being asked");
        }
        // Whatever suits the machine or not, the conflict is reported.
        let reported: Vec<_> = plan
            .warnings
            .iter()
            .filter_map(|warning| match warning {
                Warning::AppliedIncompatible { applied, with } if applied == id => Some(with),
                _ => None,
            })
            .flatten()
            .collect();
        // Except if the commands of one of them end what is applied, or replace it.
        if rivals.iter().any(|r| r.list("undoes").contains(&id)) {
            rivals.clear();
        }
        let to_run = plan.ids_to_run();
        let mut replacing = rivals.iter().filter(|rival| {
            rival.list("replaces").contains(&id) && to_run.contains(&rival.id.as_str())
        });
        let replaced: Vec<_> = plan
            .warnings
            .iter()
            .filter_map(|warning| match warning {
                Warning::AppliedReplaced { applied, by } if applied == id => Some(by),
                _ => None,
            })
            .collect();
        let expected = replacing.next().map(|rival| &rival.id);
        check(
            replaced == Vec::from_iter(expected),
            id,
            "replacement not reported",
        );
        // The leftover that stands for the personal key says what becomes of it.
        let is_former_key = id == "secure-boot-key"
            && simulated.is_certain(FORMER_PERSONAL_KEY)
            && is_retained(MOK);
        if expected.is_some()
            || !after_key.is_empty() && kept.iter().any(|kept| kept == id)
            || is_former_key
        {
            rivals.clear();
        }
        let as_expected =
            reported.len() == rivals.len() && rivals.iter().all(|r| reported.contains(&&r.id));
        check(as_expected, id, "conflict of what is applied not reported");
    }
    for warning in &plan.warnings {
        match warning {
            Warning::AppliedIncompatible { applied, .. } => {
                check(is_applied(entry(applied)), applied, "not applied");
            }
            Warning::AppliedKept { id } => {
                let kept = is_applied(entry(id)) && !is_retained(id) && !refused(id);
                check(kept, id, "wrongly said to be kept");
            }
            Warning::NvidiaFreeDriver => {
                let mut drivers = catalogue
                    .iter()
                    .filter(|one| one.text("choice") == Some("nvidia"));
                let free = !drivers.any(|one| is_applied(one) || is_retained(&one.id));
                check(free, "nvidia", "a driver is there");
            }
            Warning::NvidiaKeyMissing {
                driver,
                keys,
                planned_key,
                replaced_by,
                replaced_later,
                ways,
                rebuild_once_accepted,
            } => {
                let built_here = !driver.starts_with("nvidia-signed");
                let rebuilt = rebuild_once_accepted.is_some()
                    || (ways.iter()).any(|way| matches!(way, WayOut::RebuildDriver { .. }));
                check(built_here || !rebuilt, driver, "built nowhere here");
                let is_replaced = replaced_by.is_some() || *replaced_later;
                check(!is_replaced || !rebuilt, driver, "built again for nothing");
                let is_right = *replaced_later == kept.contains(driver);
                check(is_right, driver, "wrong driver for the next pass");
                let no_key = keys.iter().all(|key| !simulated.applied.contains(key));
                let certain = match simulated.driver_accepted {
                    Some(accepted) => !accepted,
                    None => no_key,
                };
                let on = simulated.facts["secure-boot"] == Some(true);
                let there = driver == RPM_FUSION || is_applied(entry(driver));
                let planned = planned_key.as_ref();
                let signs = |key: &String| {
                    let new = replaced_by.iter().map(|by| entry(by));
                    let mut keys = new.flat_map(|by| by.list("requires_if_secure_boot"));
                    keys.any(|signs| signs == key)
                };
                let is_to_replace =
                    |key: &String| key == MOK && kept.contains(driver) || signs(key);
                let planned = planned.is_none_or(|key| {
                    is_retained(key) && (keys.contains(key) || is_to_replace(key))
                });
                check(planned, driver, "wrong key of the plan");
                let mut others = retained
                    .iter()
                    .filter(|one| one.text("choice") == Some("nvidia") && one.id != *driver);
                let other = others.find(|one| plan.ids_to_run().contains(&one.id.as_str()));
                let is_right = replaced_by.as_ref() == other.map(|one| &one.id);
                check(is_right, driver, "wrong driver in its place");
                check(
                    ways.last() == Some(&WayOut::TurnSecureBootOff),
                    driver,
                    "no way out",
                );
                check(there && on && certain, driver, "has its key");
            }
            Warning::UnsupportedReplacement { by, .. } => {
                check(false, by, "wrongly said to be unsupported");
            }
            _ => {}
        }
    }

    // Nothing comes by itself next to a leftover that it cannot be with, and
    // the plan tells the conflicts of those that are there.
    for one in &retained {
        let free = simulated.leftovers_against(plan, &one.id).is_empty();
        let asked = is_asked(one, &retained, choices);
        check(free || asked, &one.id, "retained despite a leftover");
    }
    for (leftover, conflicts) in &simulated.leftover_conflicts {
        let certain =
            simulated.is_certain(leftover) && !simulated.is_replaced_on_request(plan, leftover);
        for id in conflicts {
            let told = plan.warnings.iter().any(|warning| match warning {
                Warning::LeftoverIncompatible { leftover: l, with } => {
                    l == leftover && with.contains(id)
                }
                _ => false,
            });
            let expected = certain && is_retained(id);
            check(
                told == expected,
                id,
                "conflict with a leftover not reported",
            );
        }
    }

    // The driver of RPM Fusion is not either, nor what is perhaps this driver.
    let found = (RPM_FUSION.to_owned(), None);
    if simulated.shows(RPM_FUSION) {
        for one in &retained {
            let driver = one.text("choice") == Some("nvidia");
            let free = !driver || is_applied(one) || is_asked(one, &retained, choices);
            check(free, &one.id, "replaces the driver of RPM Fusion");
        }
        let free_driver = plan.warnings.contains(&Warning::NvidiaFreeDriver);
        let told = free_driver && simulated.leftovers.contains(&found);
        check(!told, RPM_FUSION, "the free driver is announced");
    }

    // The enrolled key is kept for a driver that replaces this one or that is
    // already applied, and only then, unless the user decides otherwise or the
    // other key is already in the firmware.
    let [key, mok] = ["secure-boot-key", "secure-boot-mok"];
    let applied = simulated.keeps_the_enrolled_key(plan);
    let replaced = simulated.is_certain(RPM_FUSION) && simulated.facts["unknown-mok"] == Some(true);
    let has_other_key = simulated.applied.contains(key) && !refused(key);
    // In Setup Mode, the personal key can be enrolled at once.
    let secure_boot = simulated.facts["secure-boot"] == Some(true);
    let is_kept = secure_boot && (applied || replaced) && !has_other_key;
    if is_retained(mok) && !added(mok) {
        // Known to be enrolled, it is used again.
        let is_enrolled = simulated.done.contains(mok);
        // It is the one of a CachyOS kernel.
        let has_kernel = planned.iter().any(|one| one.flag("unsigned_kernel"));
        let is_first = simulated.dell || is_enrolled || has_kernel;
        // Next to an NVIDIA card, this kernel takes no other one.
        let is_only = has_kernel && may_have_nvidia(simulated);
        // Nor does this one, once the user refuses what the other key would sign it with. If both
        // keys are enrolled, this one asks for nothing.
        let is_left = has_kernel && (is_enrolled || refused(SIGNING));
        check(
            is_kept || refused(key) || is_only || is_left || is_first && !has_other_key,
            mok,
            "takes the place of the other key",
        );
    }
    if is_kept && is_retained(key) && !added(key) {
        let takes = |one: &Entry, id| one.list("requires_if_secure_boot").contains(&id);
        let only_this_key = |one: &Entry| {
            one.list("requires").contains(&key) || takes(one, key) && !takes(one, mok)
        };
        let needed = refused(mok) || retained.iter().any(|one| only_this_key(one));
        let driver = retained
            .iter()
            .any(|one| takes(one, mok) && (applied || !is_applied(one)));
        check(
            needed || !driver,
            key,
            "takes the place of the enrolled key",
        );
    }

    // One that still suits the machine is even retained.
    if choices.added.is_empty() && choices.refused.is_empty() {
        let mut drivers = catalogue
            .iter()
            .filter(|one| one.text("choice").is_some() && suits(one, simulated))
            .filter(|one| simulated.applied.contains(&one.id))
            .peekable();
        // It stays on the system without its key, which nobody asked for.
        let lacks_its_key = |one: &Entry| {
            key_on_request && one.list("requires_if_secure_boot").contains(&key) && !applied
        };
        let replaced = retained
            .iter()
            .any(|one| one.text("choice").is_some() && !is_applied(one));
        let kept = drivers.peek().is_none()
            || drivers.any(|one| is_retained(&one.id) || lacks_its_key(one) && !replaced);
        check(kept, "choice", "an applied modification was replaced");
    }
    wrong
}

/// Whether the CachyOS kernels can be used with Secure Boot, once signed: they refuse the
/// driver of an NVIDIA card, unless the local key signs both.
fn accept_the_driver(will_be_done: impl Fn(&str) -> bool, simulated: &Simulated) -> bool {
    !may_have_nvidia(simulated) || are_signed_locally(will_be_done, simulated)
}

fn knows_the_nvidia_cards(simulated: &Simulated) -> bool {
    let mut cards = ["gpu-nvidia-current", "gpu-nvidia-580xx"].iter();
    cards.all(|card| simulated.facts[card].is_some())
}

fn may_have_nvidia(simulated: &Simulated) -> bool {
    let mut cards = ["gpu-nvidia-current", "gpu-nvidia-580xx"].iter();
    cards.any(|card| simulated.facts[card] != Some(false))
}

/// What Secure Boot would refuse, or what nothing says it would accept, once these are
/// applied: the kernel that starts by default, or the driver of the NVIDIA card.
fn not_accepted(ids: &[&str], catalogue: &[Entry], simulated: &Simulated) -> Option<String> {
    let will_be = |id: &str| ids.contains(&id) || simulated.done.contains(id);
    let signs = are_signed(will_be, catalogue, simulated) == Some(true)
        && accept_the_driver(will_be, simulated);
    // The key that signs the next kernel has perhaps not signed one that no check could see.
    let signs_all = has_local_signature(will_be, simulated)
        || are_signed_by_the_personal_key(will_be, catalogue, simulated) == Some(true)
            && !may_have_nvidia(simulated);
    let starts_fedora = will_be(FEDORA) && !ids.contains(&"kernel-cachyos-default");
    if !starts_fedora {
        let mut kernels = catalogue.iter().filter(|e| e.flag("unsigned_kernel"));
        let refused = kernels.find(|kernel| {
            let id = kernel.id.as_str();
            let is_there = ids.contains(&id) || simulated.applied.contains(id);
            is_there && !signs || simulated.unknown.contains(id) && !signs_all
        });
        if let Some(kernel) = refused {
            return Some(kernel.id.clone());
        }
        if simulated.shows(OTHER_CACHYOS) && !signs_all {
            return Some(OTHER_CACHYOS.into());
        }
    }

    let has_its_key = |driver: &Entry| {
        let keys = driver.list("requires_if_secure_boot");
        keys.into_iter().any(will_be)
    };
    let mut drivers = catalogue
        .iter()
        .filter(|e| e.text("choice") == Some("nvidia") && may_have_its_hardware(e, simulated));
    let is_new = |e: &&Entry| ids.contains(&e.id.as_str()) && !simulated.done.contains(&e.id);
    if let Some(new) = drivers.clone().find(is_new) {
        return (!has_its_key(new)).then(|| new.id.clone());
    }
    if simulated.shows(RPM_FUSION) {
        return Some(RPM_FUSION.into());
    }
    if let Some(there) = drivers.clone().find(|e| simulated.applied.contains(&e.id)) {
        let is_signed =
            there.text("check_signer").is_none() || simulated.signature_accepted == Some(true);
        return (!has_its_key(there) || !is_signed).then(|| there.id.clone());
    }
    let perhaps = drivers.find(|e| simulated.unknown.contains(&e.id));
    perhaps.map(|e| e.id.clone())
}

/// Whether what is said of the driver and of the kernel is what this plan does. The plan
/// is the one of a machine where Secure Boot is in the state that is told, and `asked` is what
/// it would be if the user asked for the CachyOS kernel.
fn is_told(
    effects: &[SecureBootEffect],
    is_on: bool,
    plan: &Plan,
    asked: Option<&Plan>,
    catalogue: &[Entry],
    simulated: &Simulated,
) -> bool {
    use SecureBootEffect::*;
    let entry = |id: &str| catalogue.iter().find(|entry| entry.id == id).unwrap();
    let retained = plan.retained.iter().map(|r| r.modification.id.clone());
    let retained = Vec::from_iter(retained);
    // What waits for the Setup Mode is in the plan, unless its risk keeps it out.
    let risky = |id: &String| matches!(reason(plan, id), ExcludedReason::RiskySetupMode { .. });
    let mut planned = blocked_by_the_key(plan);
    planned.retain(|id| !risky(id));
    planned.extend(after_the_local_key(plan));
    planned.extend(retained.clone());
    let told: Vec<_> = effects.iter().map(|effect| format!("{effect:?}")).collect();
    let tells = |effect: SecureBootEffect| told.contains(&format!("{effect:?}"));
    let is_nvidia = ["gpu-nvidia-current", "gpu-nvidia-580xx"]
        .iter()
        .any(|name| simulated.facts[name] == Some(true));

    let mut drivers = planned.iter().map(|id| entry(id));
    let driver = drivers.find(|e| e.text("choice") == Some("nvidia"));
    let there = catalogue.iter().find(|e| {
        e.text("choice") == Some("nvidia")
            && simulated.applied.contains(&e.id)
            && may_have_its_hardware(e, simulated)
            // Not checked if nothing of its group suits the machine.
            && plan.excluded.iter().all(|x| x.modification.id != e.id || x.state.is_some())
    });
    let kept = there.map(|e| e.id.clone());
    let kept = kept.or(simulated.shows(RPM_FUSION).then(|| RPM_FUSION.into()));
    let expected = match (driver, kept) {
        (Some(driver), _) if driver.flag("before_secure_boot") => ProtectedGames,
        (Some(_), _) => PerformanceDriver,
        (None, Some(id)) => DriverKept { id },
        (None, None) => NoDriver,
    };
    let is_driver = |effect: &&SecureBootEffect| {
        matches!(
            effect,
            ProtectedGames | PerformanceDriver | DriverKept { .. } | NoDriver
        )
    };
    let about_driver: Vec<_> = effects.iter().filter(is_driver).collect();
    let expected = is_nvidia.then_some(expected);
    let is_right = about_driver == Vec::from_iter(&expected);

    let has_kernel = |ids: &[String]| ids.iter().any(|id| entry(id).flag("unsigned_kernel"));
    let signs = |plan: &Plan| {
        let is_retained = |id: &str| plan.retained.iter().any(|r| r.modification.id == id);
        let will_be = |id: &str| is_retained(id) || simulated.done.contains(id);
        are_signed(will_be, catalogue, simulated) == Some(true)
            && accept_the_driver(will_be, simulated)
    };
    let would_sign = signs(plan) || asked.is_some_and(signs);
    // A driver that is there may be in its way: the plan then promises nothing.
    let would_come = asked.is_some_and(|asked| {
        let mut retained = asked.retained.iter().map(|r| entry(&r.modification.id));
        let kernel = retained.find(|one| one.flag("unsigned_kernel"));
        kernel.is_some()
    });
    let is_there = catalogue
        .iter()
        .any(|e| e.flag("unsigned_kernel") && simulated.applied.contains(&e.id));
    is_right
        && if is_on {
            (!tells(CachyosSigned) || would_sign)
                && !(tells(CachyosOnRequest) && has_kernel(&retained) && signs(plan))
                && !(tells(CachyosImpossible) && has_kernel(&planned))
        } else {
            tells(CachyosWithoutFirmwareStep) == (has_kernel(&planned) || would_come)
                && !(tells(CachyosImpossible) && is_there)
        }
}

/// Whether the choices really contradict each other as the error says.
fn is_justified(error: &ChoiceError, choices: &Choices, catalogue: &[Entry]) -> bool {
    let entry = |id: &str| catalogue.iter().find(|entry| entry.id == id).unwrap();
    let (added, refused) = (&choices.added, &choices.refused);
    match error {
        ChoiceError::Unknown { .. } => false,
        ChoiceError::EssentialRefused { id } => {
            refused.contains(id) && entry(id).text("mode") == Some("essential")
        }
        ChoiceError::AddedAndRefused { id } => added.contains(id) && refused.contains(id),
        ChoiceError::PrerequisiteRefused {
            choice,
            prerequisite,
        } => added.contains(choice) && refused.contains(prerequisite),
        ChoiceError::Incompatible {
            choices: [one, other],
            conflict: [left, right],
        } => added.contains(one) && added.contains(other) && in_conflict(entry(left), entry(right)),
    }
}

/// Which machines and choices are drawn: another number, or several, like `1-200`.
const SEEDS: &str = "PIXODROME_SEEDS";

/// Always the same machines, unless [`SEEDS`] asks for others. The command that tries many is in
/// docs/architecture.md.
#[test]
fn respects_every_rule_on_many_machines() {
    let Ok(asked) = std::env::var(SEEDS) else {
        return respects_every_rule(None);
    };
    let (first, last) = asked.split_once('-').unwrap_or((&asked, &asked));
    let number = |text: &str| -> u64 { text.parse().expect("a number, or two like 1-200") };
    let (first, last) = (number(first), number(last));
    let next = AtomicU64::new(first);
    let failed = Mutex::new(BTreeSet::new());
    std::thread::scope(|scope| {
        for _ in 0..std::thread::available_parallelism().map_or(1, |n| n.get()) {
            scope.spawn(|| {
                loop {
                    let seed = next.fetch_add(1, Ordering::Relaxed);
                    if seed > last {
                        break;
                    }
                    if std::panic::catch_unwind(|| respects_every_rule(Some(seed))).is_err() {
                        eprintln!("This was the seed {seed}\n");
                        failed.lock().unwrap().insert(seed);
                    }
                }
            });
        }
    });
    let failed = failed.into_inner().unwrap();
    let tried = last + 1 - first;
    assert!(
        failed.is_empty(),
        "{} of {tried} seeds fail: {failed:?}",
        failed.len()
    );
}

fn respects_every_rule(seed: Option<u64>) {
    const MACHINES: usize = 1_500;
    const CHOICES: usize = 12;
    let (catalogue, raw) = (catalogue(), raw_catalogue("modification"));
    let raw_leftovers = raw_catalogue("leftover");
    let mut random = Random::new(0x5049_4286_4dfb_4f4d, seed);
    let mut retained = BTreeSet::new();
    let mut excluded = BTreeSet::new();
    let mut replaced = BTreeSet::new();
    let mut perhaps_replaced = BTreeSet::new();
    let mut lifting = BTreeSet::new();
    let mut waiting = BTreeSet::new();
    let mut after_key = BTreeSet::new();
    let mut own_outcomes = BTreeSet::new();
    let (mut plans, mut errors) = (0, BTreeMap::new());
    // Apart, so that the machines and the choices stay the same.
    let mut tampering = Random::new(0x4845_4c50_4552, seed);
    let others: Vec<_> = raw.iter().chain(&raw_leftovers).collect();
    let mut precautions_seen = BTreeMap::new();
    let mut tampered = BTreeMap::new();
    let mut usages_seen = BTreeSet::new();
    let mut later_seen = BTreeSet::new();

    for number in 0..MACHINES {
        let simulated = simulate(&mut random, &raw, &raw_leftovers);
        let analysis = analysis(&simulated.machine, &catalogue);
        for detection in Detection::ALL {
            let name = name_of(detection);
            let expected = match simulated.facts[name.as_str()] {
                Some(true) => Answer::Yes,
                Some(false) => Answer::No,
                None => Answer::Undetermined,
            };
            assert_eq!(analysis.detection(detection), expected, "{name:?}");
        }
        // The same machine, if the user had changed Secure Boot in the firmware.
        let facts = |name| simulated.facts[name];
        // Without a key that would be enrolled in no firmware.
        let is_coherent = facts("personal-key") == Some(true)
            || !simulated.applied.contains("secure-boot-key")
                && !simulated.unknown.contains("secure-boot-key");
        let can_change = facts("setup-mode") == Some(false) && facts("uefi") == Some(true);
        let toggled = (can_change && is_coherent)
            .then(|| facts("secure-boot"))
            .flatten()
            .map(|on| {
                let list = match simulated.done.contains(MOK) {
                    true => enrolled_local_key(),
                    false => unknown_mok(),
                };
                let enrolled = (facts("unknown-mok") == Some(true)).then_some(&list[..]);
                let machine = simulated.machine.copy().secure_boot(!on, enrolled);
                let machine = match facts("personal-key") {
                    Some(true) => machine.personal_key(),
                    _ => machine,
                };
                self::analysis(&machine, &catalogue)
            });
        for turn in 0..CHOICES {
            let choices = match turn {
                0 => Choices::default(),
                _ => choose(&mut random, &raw, &raw_leftovers),
            };
            let case = || format!("machine {number}: {:?}\n{choices:?}", simulated.facts);
            let plan = compute_plan(&catalogue, &analysis, &choices);
            let choices = about_this_computer(choices.clone(), &raw, &simulated);
            let plan = match plan {
                Ok(plan) => plan,
                Err(error) => {
                    assert!(
                        is_justified(&error, &choices, &raw),
                        "{error:?}\n{}",
                        case()
                    );
                    if let ChoiceError::PrerequisiteRefused {
                        choice,
                        prerequisite,
                    } = &error
                        && prerequisite == REMOVAL
                    {
                        let choice = raw.iter().find(|entry| entry.id == *choice).unwrap();
                        assert!(!lifted(choice, &raw, &simulated).is_empty(), "{}", case());
                        lifting.insert((choice.id.as_str(), "refused"));
                    }
                    let kind = format!("{error:?}");
                    let kind = kind.split(' ').next().unwrap().to_owned();
                    *errors.entry(kind).or_insert(0) += 1;
                    continue;
                }
            };
            // Refusals alone never bring a member of a group. One that is there may stay.
            let without_refusals = Choices {
                added: choices.added.clone(),
                refused: Vec::new(),
            };
            if let Ok(before) = compute_plan(&catalogue, &analysis, &without_refusals) {
                let exclusive = |plan: &Plan| -> Vec<_> {
                    let retained = plan.retained.iter().map(|r| r.modification.id.clone());
                    let mut planned = Vec::from_iter(retained.chain(blocked_by_the_key(plan)));
                    planned.extend(after_the_local_key(plan));
                    planned.retain(|id| {
                        let mut raw = raw.iter();
                        raw.any(|e| e.id == *id && e.text("choice").is_some())
                    });
                    planned
                };
                let (before, after) = (exclusive(&before), exclusive(&plan));
                let is_new = |id: &String| !simulated.applied.contains(id);
                let brought = after.iter().any(|id| !before.contains(id) && is_new(id));
                assert!(!brought, "{before:?} then {after:?}\n{}", case());
            }
            let wrong = violations(&plan, &raw, &simulated, &choices);
            assert!(wrong.is_empty(), "{wrong:#?}\n{}", case());
            // The EAC entry is only promised if nothing else than the unknown key keeps it out.
            let mut warnings = plan.warnings.iter();
            let is_later = |w: &&Warning| matches!(w, Warning::EacEntryLater { .. });
            if let Some(Warning::EacEntryLater { setup_mode, .. }) = warnings.find(is_later) {
                let fact = if *setup_mode {
                    "setup-mode"
                } else {
                    "secure-boot"
                };
                let mut needed = vec![fact, "unknown-mok"];
                let entry = raw.iter().find(|entry| entry.id == EAC).unwrap();
                needed.extend(entry.list("when"));
                let is_true = |name: &&str| simulated.facts[*name] == Some(true);
                assert!(needed.iter().all(is_true), "{}", case());
                assert!(plan.retained.iter().any(|r| r.modification.id == REMOVAL));
                assert!(!choices.refused.iter().any(|id| id == EAC), "{}", case());
                later_seen.insert(*setup_mode);
            }
            // Each usage gives its plan once added, and only the possible ones are shown.
            let shown = usages(&plan);
            for usage in shown.iter().flatten() {
                let add = usage.add();
                let mut chosen = choices.clone();
                chosen.added.extend(add.iter().cloned());
                let plan = compute_plan(&catalogue, &analysis, &chosen).unwrap();
                let has = |id: &str| plan.retained.iter().any(|r| r.modification.id == id);
                let tells_later = |plan: &Plan| {
                    let mut warnings = plan.warnings.iter();
                    warnings.any(|w| matches!(w, Warning::EacEntryLater { .. }))
                };
                let right = match usage {
                    Usage::ProtectedGames { entry, .. } => {
                        has(EAC) == *entry
                            && has(REMOVAL) != *entry
                            && tells_later(&plan) != *entry
                            && !has("secure-boot-key")
                    }
                    Usage::Cachyos { kernel, .. } => {
                        let done = |id: &str| has(id) || simulated.done.contains(id);
                        let signs = has(SIGNING) || are_signed_locally(done, &simulated);
                        has("secure-boot-key") && (if *kernel { signs } else { !has(SIGNING) })
                    }
                };
                let all = add.iter().all(|id| has(id));
                let settled = usages(&plan).is_none();
                assert!(right && all && settled, "{usage:?}\n{}", case());
                let list: Vec<_> = plan.ids_to_run();
                let run = |script: &str, limit| simulated.machine.run(script, limit);
                let refused = objections(&list, &catalogue, &analysis, &run, &run);
                assert_eq!(refused, [], "{list:?}\n{}", case());
                usages_seen.insert(format!("{usage:?}"));
            }
            let open = simulated.facts["setup-mode"] == Some(true)
                && simulated.facts["personal-key"] != Some(true)
                && !simulated.done.contains("secure-boot-key");
            if open && turn == 0 {
                let find = |id: &str| raw.iter().find(|entry| entry.id == id).unwrap();
                let is = |id: &str| suits(find(id), &simulated);
                let may_be = |id: &str| may_have_its_hardware(find(id), &simulated);
                let nvidia = may_be("nvidia-driver") || may_be("nvidia-driver-580xx");
                let signed = is("nvidia-signed") || is("nvidia-signed-580xx");
                // Once the unknown key is gone: a driver brings its removal, or the user asks for it.
                let is_lifted = |id: &str| !lifted(find(id), &raw, &simulated).is_empty();
                let removable = is_lifted("nvidia-signed")
                    || is_lifted("nvidia-signed-580xx")
                    || !nvidia && is(REMOVAL);
                let needs_entry = find(EAC).list("when");
                let mut needed = needs_entry.iter();
                let later = removable && needed.all(|name| simulated.facts[name] == Some(true));
                let performance = is("nvidia-driver") || is("nvidia-driver-580xx");
                let kernel = is("kernel-cachyos-lto") || is("kernel-cachyos-lts");
                let expected = [
                    is(EAC) && (!nvidia || signed) || later,
                    if nvidia { performance } else { kernel },
                ];
                let has = |kind: fn(&Usage) -> bool| shown.iter().flatten().any(kind);
                let found = [
                    has(|usage| matches!(usage, Usage::ProtectedGames { .. })),
                    has(|usage| matches!(usage, Usage::Cachyos { .. })),
                ];
                assert_eq!(found, expected, "{}", case());
            }
            // The root helper accepts every plan, and nothing that breaks a rule.
            let review = |list: &[String]| {
                let list: Vec<_> = list.iter().map(String::as_str).collect();
                let run = |script: &str, limit| simulated.machine.run(script, limit);
                objections(&list, &catalogue, &analysis, &run, &run)
            };
            // So does it accept what comes before Secure Boot, where the user is asked.
            let is = |detection| analysis.detection(detection);
            let is_off = is(Detection::Uefi) == Answer::Yes
                && is(Detection::SecureBoot) == Answer::No
                && is(Detection::SetupMode) == Answer::No;
            if is_off && let Ok(first) = precautions(&catalogue, &analysis, &choices, &plan) {
                let ids = first.plan.ids_to_run();
                let list: Vec<_> = ids.iter().map(|id| id.to_string()).collect();
                assert_eq!(review(&list), [], "{list:?}\n{}", case());
                let refused = not_accepted(&ids, &raw, &simulated);
                assert_eq!(refused, None, "after {ids:?}\n{}", case());
                let protected = ids.iter().any(|id| id.starts_with("nvidia-signed"));
                if protected {
                    *precautions_seen.entry("driver").or_insert(0) += 1;
                }
                if is(Detection::PersonalKey) == Answer::Yes {
                    let performance = simulated.applied.contains("nvidia-driver");
                    let stays = performance && !protected;
                    let seen = if stays {
                        "signed driver"
                    } else {
                        "personal key"
                    };
                    *precautions_seen.entry(seen).or_insert(0) += 1;
                }
                let key = if ids.is_empty() { "ready" } else { "first" };
                *precautions_seen.entry(key).or_insert(0) += 1;
            }
            // What is said before the plan is what it does, and what it would do if the
            // user had changed Secure Boot.
            if let Some(part) = &plan.secure_boot
                && let Some(is_on) = simulated.facts["secure-boot"]
            {
                let side = |is_on| if is_on { &part.on } else { &part.off };
                let mut asking = choices.clone();
                asking.added.push(variant(&simulated));
                let told = |is_on, plan, analysis| {
                    let asked = compute_plan(&catalogue, analysis, &asking).ok();
                    let (side, asked) = (side(is_on), asked.as_ref());
                    is_told(side, is_on, plan, asked, &raw, &simulated)
                };
                assert!(
                    told(is_on, &plan, &analysis),
                    "{:?}\n{}",
                    side(is_on),
                    case()
                );
                // Turning it on through Pixodrome may change the driver first, or be
                // refused: only what stays is compared.
                let stays = is_on
                    || precautions(&catalogue, &analysis, &Choices::default(), &plan).is_ok_and(
                        |first| {
                            let ids = first.plan.ids_to_run();
                            !ids.iter().any(|id| id.starts_with("nvidia-signed"))
                        },
                    );
                if let Some(other) = &toggled
                    && stays
                    && let Ok(plan) = compute_plan(&catalogue, other, &choices)
                {
                    assert!(told(!is_on, &plan, other), "{:?}\n{}", side(!is_on), case());
                    *precautions_seen.entry("other state").or_insert(0) += 1;
                }
            }
            // Nor does the plan lead to the firmware by its own reminder.
            let has = |kind: fn(&Warning) -> bool| plan.warnings.iter().any(kind);
            let reminds = has(|w| {
                matches!(
                    w,
                    Warning::TurnSecureBootBackOn { .. } | Warning::SecureBootStillOff { .. }
                )
            });
            if reminds {
                let refused = not_accepted(&plan.ids_to_run(), &raw, &simulated);
                let waits = has(|w| matches!(w, Warning::NotReadyForSecureBoot { .. }));
                assert!(waits || refused.is_none(), "{refused:?}\n{}", case());
                let seen = if waits { "waits" } else { "goes on" };
                *precautions_seen.entry(seen).or_insert(0) += 1;
            }
            let mut list: Vec<_> = plan.ids_to_run().iter().map(|id| id.to_string()).collect();
            assert_eq!(review(&list), [], "{list:?}\n{}", case());
            let mut lists = Vec::new();
            // Too rare by chance: the local key, then each driver.
            if list.iter().any(|id| id == MOK) {
                let drivers = raw.iter().filter(|e| e.text("choice") == Some("nvidia"));
                lists.extend(drivers.map(|e| [&list[..], std::slice::from_ref(&e.id)].concat()));
            }
            tamper(&mut tampering, &mut list, &others);
            lists.push(list);
            for list in lists {
                let (found, right) = (
                    review(&list),
                    is_acceptable(&list, &raw, &raw_leftovers, &simulated),
                );
                assert_eq!(found.is_empty(), right, "{found:?}\n{list:?}\n{}", case());
                if right {
                    *tampered.entry("accepted".to_owned()).or_insert(0) += 1;
                }
                for objection in found {
                    let code = format!("{objection:?}");
                    let code = code.split(' ').next().unwrap().to_owned();
                    *tampered.entry(code).or_insert(0) += 1;
                }
            }
            assert_eq!(plan.leftovers.len(), simulated.leftovers.len());
            for (planned, (id, undetermined)) in plan.leftovers.iter().zip(&simulated.leftovers) {
                assert_eq!(planned.leftover.id, *id, "{}", case());
                let drivers = raw.iter().filter(|e| e.text("choice") == Some("nvidia"));
                let suited = drivers.filter(|driver| {
                    suits(driver, &simulated) || !lifted(driver, &raw, &simulated).is_empty()
                });
                let suited: Vec<_> = suited.map(|driver| driver.id.clone()).collect();
                let entry = raw_leftovers.iter().find(|entry| entry.id == *id).unwrap();
                let replacement = entry.text("replaced_by");
                let on_request = simulated.replacement_on_request(&plan, id);
                let is_retained = |by: &str| plan.retained.iter().any(|r| r.modification.id == by);
                // The commands that would meet it, made to replace it or not.
                let to_run = |by: &str| is_retained(by) && !simulated.done.contains(by);
                let replacing = replacement.or(on_request).filter(|by| to_run(by));
                let right = match &planned.outcome {
                    // Every driver of the catalogue can replace the one of RPM Fusion.
                    LeftoverOutcome::Uncertain { .. } => false,
                    LeftoverOutcome::ReplacedIfPresent { by, reason } => {
                        perhaps_replaced.insert(id.clone());
                        replacing == Some(by.as_str()) && Some(reason) == undetermined.as_ref()
                    }
                    LeftoverOutcome::LeftInPlace(LeftInPlaceReason::Undetermined(reason)) => {
                        replacing.is_none() && Some(reason) == undetermined.as_ref()
                    }
                    _ if undetermined.is_some() => false,
                    LeftoverOutcome::Replaced { by } => {
                        replaced.insert(id.clone());
                        replacing == Some(by.as_str())
                    }
                    LeftoverOutcome::LeftInPlace(_) if replacing.is_some() => false,
                    outcome if entry.text("commands").is_some() => {
                        let having = |answer| -> Vec<&str> {
                            let mut names = entry.list("when_none");
                            names.retain(|name| simulated.facts[name] == answer);
                            names
                        };
                        let (present, open) = (having(Some(true)), having(None));
                        let names = |detections: &[Detection]| -> Vec<_> {
                            detections.iter().map(|d| name_of(*d)).collect()
                        };
                        let refused = choices.refused.contains(id);
                        let free = !refused && present.is_empty() && open.is_empty();
                        assert_eq!(planned.to_run(), free, "{id}\n{}", case());
                        let (kind, right) = match outcome {
                            LeftoverOutcome::OwnAction { kind, absent } => {
                                let expected = match kind {
                                    ActionKind::Replace => "replace",
                                    ActionKind::Remove => "remove",
                                };
                                let same = entry.text("action") == Some(expected);
                                let all = names(absent) == entry.list("when_none");
                                ("run", free && same && all)
                            }
                            LeftoverOutcome::LeftInPlace(reason) => match reason {
                                LeftInPlaceReason::Refused => ("refused", refused),
                                LeftInPlaceReason::RuledOut { detections } => (
                                    "ruled out",
                                    !present.is_empty() && names(detections) == present,
                                ),
                                LeftInPlaceReason::UndeterminedDetections { detections } => (
                                    "undetermined",
                                    present.is_empty()
                                        && !open.is_empty()
                                        && names(detections) == open,
                                ),
                                _ => ("other", false),
                            },
                            LeftoverOutcome::Replaced { .. }
                            | LeftoverOutcome::ReplacedIfPresent { .. }
                            | LeftoverOutcome::Uncertain { .. } => ("other", false),
                        };
                        own_outcomes.insert((id.clone(), kind));
                        right
                    }
                    LeftoverOutcome::OwnAction { .. } => false,
                    LeftoverOutcome::LeftInPlace(reason) => match reason {
                        LeftInPlaceReason::Refused
                        | LeftInPlaceReason::DriverModuleMissing
                        | LeftInPlaceReason::RuledOut { .. }
                        | LeftInPlaceReason::UndeterminedDetections { .. } => false,
                        LeftInPlaceReason::Undetermined(_) => false,
                        LeftInPlaceReason::ReplacementDone { by } => {
                            (replacement == Some(by.as_str()) || on_request == Some(by.as_str()))
                                && is_retained(by)
                                && simulated.done.contains(by)
                        }
                        LeftInPlaceReason::ReplacementExcluded { by, reason } => {
                            let mut excluded = plan.excluded.iter();
                            let excluded = excluded.find(|e| e.modification.id == *by);
                            let waits = matches!(
                                reason,
                                ExcludedReason::AwaitingSetupMode { .. }
                                    | ExcludedReason::RiskySetupMode { .. }
                                    | ExcludedReason::AwaitingLocalKey { .. }
                            );
                            (replacement == Some(by.as_str())
                                || waits
                                    && entry.list("replaced_on_request_by").contains(&by.as_str()))
                                && excluded.is_some_and(|e| e.reason == *reason)
                        }
                        LeftInPlaceReason::OnlyReported => {
                            replacement.is_none()
                                && on_request.is_none()
                                && entry.text("keeps_whole").is_none()
                                && (id != RPM_FUSION || suited.is_empty())
                        }
                        LeftInPlaceReason::KeepsRepositoryWhole { repository } => {
                            entry.text("keeps_whole") == Some(repository.as_str())
                                && (is_retained("multimedia-codecs")
                                    || simulated.done.contains("multimedia-codecs"))
                        }
                        LeftInPlaceReason::PerhapsFiltered { repository, by } => {
                            entry.text("keeps_whole") == Some(repository.as_str())
                                && by == "multimedia-codecs"
                                && !is_retained(by)
                                && !simulated.done.contains(by)
                        }
                        LeftInPlaceReason::OnlyOnRequest { candidates } => {
                            id == RPM_FUSION
                                && !candidates.is_empty()
                                && *candidates == suited
                                && on_request.is_none()
                        }
                    },
                };
                assert!(right, "{id}: {:?}\n{}", planned.outcome, case());
            }
            if plan.retained.iter().any(|r| r.modification.id == REMOVAL) {
                let retained = plan.retained.iter().map(|r| r.modification);
                let mut drivers = retained.filter(|m| m.choice.as_deref() == Some("nvidia"));
                // With another card, the removal comes without a driver.
                let driver = drivers.next().map_or("none", |driver| &driver.id);
                lifting.insert((driver, "retained"));
                assert_eq!(simulated.facts["unknown-mok"], Some(true), "{}", case());
            }
            plans += 1;
            waiting.extend(blocked_by_the_key(&plan));
            after_key.extend(after_the_local_key(&plan));
            retained.extend(plan.retained.iter().map(|r| r.modification.id.clone()));
            excluded.extend(plan.excluded.iter().map(|e| e.modification.id.clone()));
        }
    }

    // Other draws may miss a rare case, without breaking any rule.
    if seed.is_some() {
        return;
    }
    // The machines and the choices are varied enough to mean something.
    let all: BTreeSet<_> = raw.iter().map(|entry| entry.id.clone()).collect();
    assert_eq!(retained, all, "never retained");
    let refusable = raw.iter().filter(|e| e.text("mode") != Some("essential"));
    let refusable: BTreeSet<_> = refusable.map(|entry| entry.id.clone()).collect();
    assert_eq!(excluded, refusable, "never excluded");
    let replaceable = raw_leftovers.iter().filter(|l| {
        l.text("replaced_by").is_some() || !l.list("replaced_on_request_by").is_empty()
    });
    let replaceable: BTreeSet<_> = replaceable.map(|entry| entry.id.clone()).collect();
    assert_eq!(replaced, replaceable, "never replaced");
    assert_eq!(perhaps_replaced, replaceable, "never perhaps replaced");
    let expected = [
        "secure-boot-key",
        "kernel-cachyos-lts",
        "nvidia-driver",
        "nvidia-driver-580xx",
    ];
    let expected = expected.iter().chain(&CACHYOS);
    let missing: Vec<_> = expected.filter(|id| !waiting.contains(**id)).collect();
    assert!(missing.is_empty(), "never set aside: {missing:?}");
    // The driver "Performance" of each series, and the kernels with what goes with them.
    let drivers = ["nvidia-driver", "nvidia-driver-580xx", "cuda", "cuda-580xx"];
    let kernels = CACHYOS.iter().filter(|id| **id != SIGNING);
    let kernels = kernels.chain(&["kernel-cachyos-gcc", "kernel-cachyos-lts", "ksm"]);
    let expected = drivers.iter().chain(kernels).map(|id| id.to_string());
    assert_eq!(after_key, expected.collect(), "never after the local key");
    // The removal with each signed driver, and the refusals that forbid both.
    let signed = ["nvidia-signed", "nvidia-signed-580xx"];
    let expected = signed
        .iter()
        .flat_map(|id| ["retained", "refused"].map(|end| (*id, end)));
    let expected = expected.chain([("none", "retained")]);
    assert_eq!(lifting, expected.collect(), "never lifted or never refused");
    for leftover in raw_leftovers
        .iter()
        .filter(|l| l.text("commands").is_some())
    {
        let depends = !leftover.list("when_none").is_empty();
        let kinds = ["run", "refused", "ruled out", "undetermined"];
        for kind in &kinds[..if depends { 4 } else { 2 }] {
            let seen = own_outcomes.contains(&(leftover.id.clone(), *kind));
            assert!(seen, "{} never {kind}", leftover.id);
        }
    }
    assert!(plans > MACHINES * CHOICES / 2, "only {plans} plans");
    // Each usage, with each driver, kernel and default kernel.
    assert!(usages_seen.len() >= 8, "{usages_seen:?}");
    assert_eq!(later_seen.len(), 2);
    // Every objection and lists still right.
    assert_eq!(precautions_seen.len(), 8, "{precautions_seen:?}");
    println!("{precautions_seen:?}");
    assert_eq!(tampered.len(), 15, "{tampered:?}");
    assert_eq!(errors.len(), 4, "{errors:?}");
}

#[test]
fn reports_the_leftovers_and_nothing_on_a_new_machine() {
    let catalogue = catalogue();
    let new = machine(RADEON_RX_7900, V3_FLAGS, false);
    assert!(plan_with(&catalogue, &new, &[], &[]).leftovers.is_empty());

    let prepared = with_leftovers(new, &catalogue);
    let plan = plan_with(&catalogue, &prepared, &[], &[]);
    let found: Vec<_> = plan
        .leftovers
        .iter()
        .map(|planned| (planned.leftover.id.as_str(), &planned.outcome))
        .collect();
    let replaced = |by: &str| LeftoverOutcome::Replaced { by: by.into() };
    let reported = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::OnlyReported);
    let repository = "RPM Fusion free".into();
    let whole = LeftInPlaceReason::KeepsRepositoryWhole { repository };
    let whole = LeftoverOutcome::LeftInPlace(whole);
    let own = |kind, absent: &[Detection]| {
        let absent = absent.to_vec();
        LeftoverOutcome::OwnAction { kind, absent }
    };
    let without_intel = own(ActionKind::Remove, &[Detection::GpuIntel]);
    assert_eq!(
        found,
        [
            ("lact-libadwaita", &replaced("lact")),
            ("mesa-freeworld", &replaced("amd-codecs")),
            (OTHER_CACHYOS, &reported),
            (FORMER_PERSONAL_KEY, &reported),
            ("kernel-cachyos-headers", &own(ActionKind::Replace, &[])),
            ("intel-media-driver", &without_intel),
            ("libva-intel-driver", &without_intel),
            (RPM_FUSION, &reported),
            ("rpmfusion-free-packages", &whole),
            ("system-wide-extensions", &reported),
            ("font-downloader", &reported),
            ("davinci-helper", &reported),
            ("unace", &reported),
            ("lha", &reported),
            ("extra-firmware", &reported),
        ]
    );
    // The leftovers change nothing else, except the driver of RPM Fusion.
    let without_driver = with_rpm_fusion_answer(&catalogue, prepared, 1);
    let plan = plan_with(&catalogue, &without_driver, &[], &[]);
    assert_eq!(plan.leftovers.len(), found.len() - 1);
    let ids = |plan: &Plan| -> Vec<String> {
        let retained = plan.retained.iter().map(|r| r.modification.id.clone());
        let excluded = plan.excluded.iter().map(|e| e.modification.id.clone());
        retained.chain(excluded).collect()
    };
    let new = machine(RADEON_RX_7900, V3_FLAGS, false);
    assert_eq!(ids(&plan), ids(&plan_with(&catalogue, &new, &[], &[])));
}

/// This machine with every leftover of the catalogue.
fn with_leftovers(machine: FakeMachine, catalogue: &Catalogue) -> FakeMachine {
    let leftovers = catalogue.leftovers.iter();
    leftovers.fold(machine, |machine, leftover| {
        machine.command(leftover.check.trim(), 0, "")
    })
}

fn outcome<'p>(plan: &'p Plan, id: &str) -> &'p LeftoverOutcome {
    let mut leftovers = plan.leftovers.iter();
    &leftovers.find(|l| l.leftover.id == id).unwrap().outcome
}

#[test]
fn replaces_lact_and_mesa_unless_their_replacement_is_left_out() {
    let catalogue = catalogue();
    let left = |by: &str, reason| {
        let by = by.into();
        LeftoverOutcome::LeftInPlace(LeftInPlaceReason::ReplacementExcluded { by, reason })
    };

    let amd = with_leftovers(machine(RADEON_RX_7900, V3_FLAGS, false), &catalogue);
    let plan = plan_with(&catalogue, &amd, &[], &["lact"]);
    assert_eq!(
        *outcome(&plan, "lact-libadwaita"),
        left("lact", ExcludedReason::Refused)
    );
    let replaced = LeftoverOutcome::Replaced {
        by: "amd-codecs".into(),
    };
    assert_eq!(*outcome(&plan, "mesa-freeworld"), replaced);

    let nvidia = with_leftovers(machine(RTX_5090, V3_FLAGS, false), &catalogue);
    let plan = plan_with(&catalogue, &nvidia, &[], &[]);
    let detections = vec![Detection::GpuAmd];
    assert_eq!(
        *outcome(&plan, "mesa-freeworld"),
        left("amd-codecs", ExcludedReason::NotDetected { detections })
    );
    let replaced = LeftoverOutcome::Replaced { by: "lact".into() };
    assert_eq!(*outcome(&plan, "lact-libadwaita"), replaced);
}

#[test]
fn removes_the_intel_drivers_only_without_any_intel_card() {
    let catalogue = catalogue();
    let drivers = ["intel-media-driver", "libva-intel-driver"];
    let cards = |devices: &[(&str, &str, &str)]| {
        let machine = machine(RADEON_RX_7900, V3_FLAGS, false).pci(devices);
        with_leftovers(machine, &catalogue)
    };
    let amd = ("0x1002", RADEON_RX_7900, "0x030000");
    let removed = LeftoverOutcome::OwnAction {
        kind: ActionKind::Remove,
        absent: vec![Detection::GpuIntel],
    };
    let detections = vec![Detection::GpuIntel];
    let used = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::RuledOut {
        detections: detections.clone(),
    });
    let unknown =
        LeftoverOutcome::LeftInPlace(LeftInPlaceReason::UndeterminedDetections { detections });
    let hidden = cards(&[amd]).unreadable_dir("/sys/bus/pci/devices", ErrorKind::PermissionDenied);
    for (name, machine, expected) in [
        ("AMD", cards(&[amd]), &removed),
        // Haswell, that the recent driver does not support.
        (
            "old Intel",
            cards(&[("0x8086", "0x0412", "0x030000")]),
            &used,
        ),
        (
            "Intel and AMD",
            cards(&[("0x8086", "0x9a49", "0x030000"), amd]),
            &used,
        ),
        ("hidden cards", hidden, &unknown),
    ] {
        let plan = plan_with(&catalogue, &machine, &[], &[]);
        for driver in drivers {
            assert_eq!(outcome(&plan, driver), expected, "{driver}, {name}");
        }
    }
    let plan = plan_with(&catalogue, &cards(&[amd]), &[], &["intel-media-driver"]);
    let refused = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::Refused);
    assert_eq!(*outcome(&plan, "intel-media-driver"), refused);
    assert_eq!(*outcome(&plan, "libva-intel-driver"), removed);
}
