//! The plan of the real catalogue on the delicate machines of the spec.

mod fake_machine;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Analysis, Catalogue, Choices, ExcludedReason, Plan, RetainedReason, State, Warning, analyse,
    compute_plan, load_catalogue,
};

const V2_FLAGS: &str = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3";
const V3_FLAGS: &str = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 \
    abm avx avx2 bmi1 bmi2 f16c fma movbe xsave";

const RADEON_RX_7900: &str = "0x744c";
const RTX_5090: &str = "0x2b85";
const GTX_1070: &str = "0x1b81";

/// The list of enrolled keys with the fingerprint of an unknown program.
fn unknown_mok() -> Vec<u8> {
    const SHA256: [u8; 16] = [
        0x26, 0x16, 0xc4, 0xc1, 0x4c, 0x50, 0x92, 0x40, 0xac, 0xa9, 0x41, 0xf9, 0x36, 0x93, 0x43,
        0x28,
    ];
    let mut list = SHA256.to_vec();
    for size in [76_u32, 0, 48] {
        list.extend(size.to_le_bytes());
    }
    list.extend([0; 16]); // the owner
    list.extend([7; 32]);
    list
}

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
    compute_plan(catalogue, &analysis(machine, catalogue), &choices).unwrap()
}

/// The modifications on which the machines of the spec differ.
const DELICATE: [&str; 13] = [
    "secure-boot-key",
    "secure-boot-mok",
    "nvidia-driver",
    "nvidia-driver-580xx",
    "nvidia-signed",
    "nvidia-signed-580xx",
    "cuda",
    "cuda-580xx",
    "kernel-cachyos-lto",
    "kernel-cachyos-gcc",
    "kernel-cachyos-lts",
    "kernel-cachyos-signing",
    "eac-boot-entry",
];

fn delicate(plan: &Plan) -> Vec<String> {
    let ids = plan.retained.iter().map(|r| r.modification.id.clone());
    ids.filter(|id| DELICATE.contains(&id.as_str())).collect()
}

fn reason<'p>(plan: &'p Plan, id: &str) -> &'p ExcludedReason {
    let mut excluded = plan.excluded.iter();
    &excluded.find(|e| e.modification.id == id).unwrap().reason
}

fn retained_reason<'p>(plan: &'p Plan, id: &str) -> &'p RetainedReason {
    let mut retained = plan.retained.iter();
    &retained.find(|r| r.modification.id == id).unwrap().reason
}

#[test]
fn gives_the_results_that_the_spec_expects() {
    let catalogue = catalogue();
    let amd_signed = [
        "secure-boot-key",
        "kernel-cachyos-lto",
        "kernel-cachyos-signing",
        "eac-boot-entry",
    ];
    for (name, machine, added, expected) in [
        (
            "current NVIDIA",
            machine(RTX_5090, V3_FLAGS, false),
            &[][..],
            &["nvidia-driver", "cuda", "kernel-cachyos-gcc"][..],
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
            &["nvidia-signed", "eac-boot-entry"],
        ),
        (
            "AMD, Secure Boot",
            machine(RADEON_RX_7900, V3_FLAGS, true),
            &[],
            &amd_signed,
        ),
        (
            "AMD",
            machine(RADEON_RX_7900, V3_FLAGS, false),
            &[],
            &["kernel-cachyos-lto", "eac-boot-entry"],
        ),
        (
            "current NVIDIA, Secure Boot, unknown MOK",
            machine(RTX_5090, V3_FLAGS, true).secure_boot(true, Some(&unknown_mok())),
            &[],
            &["secure-boot-key", "nvidia-driver", "cuda"],
        ),
        (
            "AMD, Secure Boot, unknown MOK",
            machine(RADEON_RX_7900, V3_FLAGS, true).secure_boot(true, Some(&unknown_mok())),
            &[],
            &amd_signed[..3],
        ),
        // The same rules for the 580 series and for an older processor.
        (
            "NVIDIA 580",
            machine(GTX_1070, V3_FLAGS, false),
            &[],
            &["nvidia-driver-580xx", "cuda-580xx", "kernel-cachyos-gcc"],
        ),
        (
            "NVIDIA 580, Secure Boot",
            machine(GTX_1070, V3_FLAGS, true),
            &[],
            &["nvidia-signed-580xx", "eac-boot-entry"],
        ),
        (
            "NVIDIA, v2",
            machine(RTX_5090, V2_FLAGS, false),
            &[],
            &["nvidia-driver", "cuda", "kernel-cachyos-lts"],
        ),
        (
            "NVIDIA, v2, Secure Boot",
            machine(RTX_5090, V2_FLAGS, true),
            &[],
            &["nvidia-signed", "eac-boot-entry"],
        ),
        (
            "AMD, v2, Secure Boot",
            machine(RADEON_RX_7900, V2_FLAGS, true),
            &[],
            &[
                "secure-boot-key",
                "kernel-cachyos-lts",
                "kernel-cachyos-signing",
                "eac-boot-entry",
            ],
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
        assert_eq!(delicate(&plan), expected, "{name}");
    }
}

#[test]
fn says_why_protected_games_leaves_out_cuda_and_the_kernel() {
    let catalogue = catalogue();
    let machine = machine(RTX_5090, V3_FLAGS, false);
    let plan = plan_with(&catalogue, &machine, &["nvidia-signed"], &[]);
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
        *reason(&plan, "kernel-cachyos-gcc"),
        ExcludedReason::Incompatible { with }
    );
}

#[test]
fn the_personal_key_names_what_needs_it() {
    let catalogue = catalogue();
    let amd = machine(RADEON_RX_7900, V3_FLAGS, true);
    let modifications = ["kernel-cachyos-lto", "kernel-cachyos-signing"];
    assert_eq!(
        *retained_reason(&plan_with(&catalogue, &amd, &[], &[]), "secure-boot-key"),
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
fn never_changes_an_applied_driver_by_itself() {
    let catalogue = catalogue();
    let with = |script: &str, code, secure_boot, added: &[&str], refused: &[&str]| {
        let machine = machine(RTX_5090, V3_FLAGS, secure_boot).command(script, code, "");
        let plan = plan_with(&catalogue, &machine, added, refused);
        let states = plan.retained.iter().map(|r| r.state.clone());
        let applied = states
            .filter(|state| matches!(state, State::Done | State::UpdateAvailable))
            .count();
        (delicate(&plan), applied, plan.warnings)
    };
    let driver = "rpm -q akmod-nvidia nvidia-driver";
    let signed = "/usr/libexec/pixodrome/pixodrome-nvidia-signed check";

    let performance = ["secure-boot-key", "nvidia-driver", "cuda"];
    let (ids, applied, warnings) = with(driver, 0, true, &[], &[]);
    assert_eq!((ids, applied), (performance.map(String::from).into(), 1));
    assert_eq!(warnings, []);
    for code in [0, 10] {
        let (ids, applied, _) = with(signed, code, false, &[], &[]);
        let protected = ["nvidia-signed", "eac-boot-entry"];
        assert_eq!((ids, applied), (protected.map(String::from).into(), 1));
    }

    // Changing on request leaves the first one in place, and the plan says so.
    let applied = || "nvidia-driver".to_owned();
    assert_eq!(
        with(driver, 0, true, &["nvidia-signed"], &[]).2,
        [Warning::AppliedIncompatible {
            applied: applied(),
            with: vec!["nvidia-signed".into(), "eac-boot-entry".into()],
        }]
    );
    let both = ["nvidia-driver", "nvidia-signed"];
    let (ids, _, warnings) = with(driver, 0, false, &[], &both);
    assert_eq!(ids, ["kernel-cachyos-gcc", "eac-boot-entry"]);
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
