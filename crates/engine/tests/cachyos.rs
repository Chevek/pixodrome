//! The CachyOS kernel with the real catalogue: one choice, never made for the user, and which
//! leaves alone the kernel that is already installed.

mod fake_machine;

use std::io::ErrorKind::PermissionDenied;

use fake_machine::{FakeMachine, unknown_mok};
use pixodrome_engine::{
    Answer, Catalogue, ChoiceError, Choices, Detection, ExcludedReason, Obstacle, Plan,
    RetainedReason, State, Warning, analyse, compute_plan, load_catalogue, precautions,
};

const RADEON_RX_7900: &str = "0x744c";
const RTX_5090: &str = "0x2b85";
const GTX_1070: &str = "0x1b81";
const GTX_780: &str = "0x1004";
/// In no list: more recent than them.
const UNLISTED_NVIDIA: &str = "0xffff";

const V1: &str = "pni ssse3";
const V2: &str = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3";
const V3: &str = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 \
    abm avx avx2 bmi1 bmi2 f16c fma movbe xsave";

const LTO: &str = "kernel-cachyos-lto";
const GCC: &str = "kernel-cachyos-gcc";
const LTS: &str = "kernel-cachyos-lts";
const VARIANTS: [&str; 3] = [LTO, GCC, LTS];
const DEFAULT: &str = "kernel-cachyos-default";
const FEDORA: &str = "kernel-fedora-default";
/// All that comes with the kernel, and never without it.
const SETTINGS: [&str; 6] = [
    "kernel-cachyos-signing",
    DEFAULT,
    "cachyos-settings",
    "ananicy-cpp",
    "sched-ext",
    "ksm",
];
const PERSONAL_KEY_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-personal-key";

fn catalogue() -> Catalogue {
    load_catalogue(include_str!("../../../modifications.toml")).unwrap()
}

/// With nothing applied, and Secure Boot off.
fn machine(cards: &[&'static str], flags: &str) -> FakeMachine {
    let vendor = |card| match card {
        RADEON_RX_7900 => "0x1002",
        _ => "0x10de",
    };
    let cards: Vec<_> = cards.iter().map(|c| (vendor(c), *c, "0x030000")).collect();
    FakeMachine::fedora("45", "GNOME")
        .pci(&cards)
        .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
        .secure_boot(false, None)
        .other_commands(1)
}

fn choices(added: &[&str], refused: &[&str]) -> Choices {
    let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    Choices {
        added: owned(added),
        refused: owned(refused),
    }
}

fn try_plan<'a>(
    catalogue: &'a Catalogue,
    machine: &FakeMachine,
    added: &[&str],
    refused: &[&str],
) -> Result<Plan<'a>, ChoiceError> {
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, catalogue);
    compute_plan(catalogue, &analysis, &choices(added, refused))
}

fn plan<'a>(catalogue: &'a Catalogue, machine: &FakeMachine, added: &[&str]) -> Plan<'a> {
    try_plan(catalogue, machine, added, &[]).unwrap()
}

/// With these on the machine.
fn having(catalogue: &Catalogue, machine: FakeMachine, ids: &[&str]) -> FakeMachine {
    ids.iter().fold(machine, |machine, id| {
        let mut modifications = catalogue.modifications.iter();
        let check = modifications.find(|m| m.id == *id).unwrap().check.as_ref();
        machine.command(check.unwrap(), 0, "")
    })
}

fn retained(plan: &Plan) -> Vec<String> {
    let retained = plan.retained.iter();
    retained.map(|r| r.modification.id.clone()).collect()
}

/// Those of these that the plan retains.
fn among(plan: &Plan, ids: &[&'static str]) -> Vec<&'static str> {
    let retained = retained(plan);
    let ids = ids.iter().copied();
    ids.filter(|id| retained.iter().any(|r| r == id)).collect()
}

/// The CachyOS kernels that the user sees, retained or not.
fn shown(plan: &Plan) -> Vec<String> {
    let retained = plan.retained.iter().map(|r| r.modification);
    let all = retained.chain(plan.excluded.iter().map(|e| e.modification));
    let kernels = all.filter(|m| VARIANTS.contains(&m.id.as_str()));
    kernels.map(|m| m.id.clone()).collect()
}

/// Every card, processor and state of Secure Boot, with nothing applied.
fn new_machines() -> Vec<(String, FakeMachine)> {
    let cards: [&[&str]; 7] = [
        &[],
        &[RADEON_RX_7900],
        &[RTX_5090],
        &[GTX_1070],
        &[RTX_5090, GTX_1070],
        &[GTX_780],
        &[UNLISTED_NVIDIA],
    ];
    let mut machines = Vec::new();
    for cards in cards {
        for (level, flags) in [("v1", V1), ("v2", V2), ("v3", V3)] {
            let new = || machine(cards, flags);
            for (firmware, machine) in [
                ("off", new()),
                ("on", new().secure_boot(true, None)),
                ("Setup Mode", new().setup_mode(None)),
                (
                    "personal key",
                    new().personal_key().command(PERSONAL_KEY_CHECK, 0, ""),
                ),
                (
                    "unreadable",
                    new().unreadable_dir("/sys/firmware/efi/efivars", PermissionDenied),
                ),
                ("BIOS", new().dir("/sys/firmware/efi", &[])),
            ] {
                machines.push((format!("{cards:?}, {level}, {firmware}"), machine));
            }
        }
    }
    machines
}

#[test]
fn no_new_computer_receives_it_nor_its_settings_by_itself() {
    let catalogue = catalogue();
    for (name, machine) in new_machines() {
        let plan = plan(&catalogue, &machine, &[]);
        assert_eq!(among(&plan, &VARIANTS), [""; 0], "{name}");
        assert_eq!(among(&plan, &SETTINGS), [""; 0], "{name}");
    }
}

#[test]
fn every_computer_shows_one_choice() {
    let catalogue = catalogue();
    let titles: Vec<_> = catalogue
        .modifications
        .iter()
        .filter(|m| m.unsigned_kernel)
        .map(|m| (m.id.as_str(), m.title.as_str()))
        .collect();
    assert_eq!(titles, VARIANTS.map(|id| (id, "CachyOS Kernel")));
    for (name, machine) in new_machines() {
        let before = shown(&plan(&catalogue, &machine, &[]));
        assert_eq!(before.len(), 1, "{name}");
        // Asked for by the name of any variant, it is the same one.
        for asked in VARIANTS {
            let after = shown(&plan(&catalogue, &machine, &[asked]));
            assert_eq!(after, before, "{name}, {asked}");
        }
    }
}

#[test]
fn the_variant_follows_the_processor_and_the_nvidia_card() {
    let catalogue = catalogue();
    for (cards, flags, variant) in [
        (&[RADEON_RX_7900][..], V3, LTO),
        (&[], V3, LTO),
        (&[GTX_780], V3, LTO),
        (&[RTX_5090], V3, GCC),
        (&[GTX_1070], V3, LTS),
        (&[RTX_5090, GTX_1070], V3, LTS),
        (&[RADEON_RX_7900], V2, LTS),
        (&[RTX_5090], V2, LTS),
        (&[GTX_1070], V2, LTS),
    ] {
        let machine = machine(cards, flags);
        for asked in VARIANTS {
            let plan = plan(&catalogue, &machine, &[asked]);
            assert_eq!(among(&plan, &VARIANTS), [variant], "{cards:?}, {asked}");
            // With its settings, but the one that is not selected at first.
            let mut settings = vec![DEFAULT, "cachyos-settings", "ananicy-cpp"];
            settings.extend((flags == V3).then_some("sched-ext"));
            assert_eq!(among(&plan, &SETTINGS), settings, "{cards:?}, {asked}");
            let mut reasons = plan.retained.iter();
            let kernel = reasons.find(|r| r.modification.id == variant).unwrap();
            assert_eq!(kernel.reason, RetainedReason::Chosen);
        }
    }
}

/// The choices saved before a restart hold a name: it stays right if the card changes.
#[test]
fn refusing_any_variant_refuses_the_kernel() {
    let catalogue = catalogue();
    let installed = having(&catalogue, machine(&[RADEON_RX_7900], V3), &[LTO]);
    for refused in VARIANTS {
        let plan = try_plan(&catalogue, &installed, &[], &[refused]).unwrap();
        assert_eq!(among(&plan, &VARIANTS), [""; 0], "{refused}");
        let id = LTO.to_owned();
        assert_eq!(plan.warnings, [Warning::AppliedRefused { id }]);
        let id = LTO.to_owned();
        assert_eq!(
            try_plan(&catalogue, &installed, &[LTS], &[refused]).unwrap_err(),
            ChoiceError::AddedAndRefused { id }
        );
    }
}

#[test]
fn an_installed_kernel_stays_with_its_settings_and_its_default_place() {
    let catalogue = catalogue();
    for (cards, flags, kernel) in [
        (&[RADEON_RX_7900][..], V3, LTO),
        (&[GTX_780], V3, LTO),
        (&[RTX_5090], V3, GCC),
        (&[GTX_1070], V3, LTS),
        (&[RADEON_RX_7900], V2, LTS),
    ] {
        let mut settings = vec![DEFAULT, "cachyos-settings", "ananicy-cpp"];
        settings.extend((flags == V3).then_some("sched-ext"));
        let all: Vec<_> = [kernel].iter().chain(&settings).copied().collect();
        let machine = || having(&catalogue, machine(cards, flags), &all);
        let plan = plan(&catalogue, &machine(), &[]);
        assert_eq!(among(&plan, &VARIANTS), [kernel]);
        assert_eq!(among(&plan, &SETTINGS), settings, "{kernel}");
        for id in &all {
            assert!(!plan.ids_to_run().contains(id), "{id}");
        }
        let mut retained = plan.retained.iter();
        let found = retained.find(|r| r.modification.id == kernel).unwrap();
        assert_eq!(found.reason, RetainedReason::AlreadyApplied);
        assert_eq!(found.state, State::Done);

        // The rule of the default kernel, from another version of Pixodrome, is laid again.
        let outdated = having(&catalogue, self::machine(cards, flags), &[kernel]);
        let plan = self::plan(&catalogue, &outdated, &[]);
        assert!(plan.ids_to_run().contains(&DEFAULT), "{kernel}");
    }
}

/// With a personal key, the kernels that come later are signed too.
#[test]
fn an_installed_kernel_keeps_its_signature() {
    let catalogue = catalogue();
    let key = |machine: FakeMachine| {
        let machine = machine.secure_boot(true, None).personal_key();
        machine.command(PERSONAL_KEY_CHECK, 0, "")
    };
    let installed = key(having(
        &catalogue,
        machine(&[RADEON_RX_7900], V3),
        &[LTO, DEFAULT],
    ));
    let plan = plan(&catalogue, &installed, &[]);
    assert_eq!(among(&plan, &SETTINGS[..2]), SETTINGS[..2]);
    assert!(plan.ids_to_run().contains(&"kernel-cachyos-signing"));
    assert!(!plan.ids_to_run().contains(&FEDORA));
}

/// Nothing is known of what this card needs.
#[test]
fn an_unlisted_nvidia_card_receives_nothing_and_loses_nothing() {
    let catalogue = catalogue();
    let decided = |id: &String| id.contains("nvidia") || id.contains("cachy");
    let unlisted = machine(&[UNLISTED_NVIDIA], V3);
    for added in [&[][..], &[LTO], &[GCC]] {
        let plan = plan(&catalogue, &unlisted, added);
        assert!(!retained(&plan).iter().any(decided), "{added:?}");
        let mut excluded = plan.excluded.iter();
        let kernel = excluded.find(|e| e.modification.id == LTO).unwrap();
        let expected = matches!(kernel.reason, ExcludedReason::Undetermined { .. });
        assert!(expected, "{:?}", kernel.reason);
    }
    for kernel in VARIANTS {
        let machine = machine(&[UNLISTED_NVIDIA], V3);
        let machine = having(&catalogue, machine, &[kernel, DEFAULT, "cachyos-settings"]);
        let plan = plan(&catalogue, &machine, &[]);
        assert!(!retained(&plan).iter().any(decided), "{kernel}");
        assert!(!plan.ids_to_run().contains(&FEDORA), "{kernel}");
        assert!(shown(&plan).contains(&kernel.to_owned()));
    }
}

/// Unless Secure Boot refuses it: it then loses its default place.
#[test]
fn an_unlisted_nvidia_card_does_not_start_on_a_refused_kernel() {
    let catalogue = catalogue();
    let machine = machine(&[UNLISTED_NVIDIA], V3).secure_boot(true, None);
    let machine = having(&catalogue, machine, &[GCC, DEFAULT]);
    let plan = plan(&catalogue, &machine, &[]);
    assert!(plan.ids_to_run().contains(&FEDORA));
}

#[test]
fn a_too_old_nvidia_card_changes_nothing() {
    let catalogue = catalogue();
    let with = |cards: &[&'static str], installed: &[&str], added: &[&str], secure_boot| {
        let machine = machine(cards, V3).secure_boot(secure_boot, None);
        let plan = plan(&catalogue, &having(&catalogue, machine, installed), added);
        (retained(&plan), plan.ids_to_run().len())
    };
    for secure_boot in [false, true] {
        for (installed, added) in [(&[][..], &[][..]), (&[], &[LTO]), (&[LTO, DEFAULT], &[])] {
            let [old, none] =
                [&[GTX_780][..], &[]].map(|cards| with(cards, installed, added, secure_boot));
            assert_eq!(old, none, "{installed:?}, {added:?}, {secure_boot}");
            assert!(!old.0.iter().any(|id| id.contains("nvidia")));
        }
    }
}

/// The doubt is not a no: nothing comes, even next to a kernel that is perhaps there.
#[test]
fn a_kernel_without_an_answer_is_neither_kept_nor_installed() {
    let catalogue = catalogue();
    let mut modifications = catalogue.modifications.iter();
    let check = modifications.find(|m| m.id == LTO).unwrap().check.as_ref();
    let machine = machine(&[RADEON_RX_7900], V3).command(check.unwrap(), 126, "");
    let plan = plan(&catalogue, &machine, &[]);
    assert_eq!(among(&plan, &VARIANTS), [""; 0]);
    assert_eq!(among(&plan, &SETTINGS), [""; 0]);
}

/// What the user asked for is prepared before Secure Boot is turned on.
#[test]
fn the_kernel_that_was_asked_for_gives_its_place_back_before_secure_boot() {
    let catalogue = catalogue();
    let before = |machine: &FakeMachine, added: &[&str]| {
        let mut analysis = analyse(machine).unwrap();
        analysis.check_states(machine, &catalogue);
        assert_eq!(analysis.detection(Detection::SecureBoot), Answer::No);
        let choices = choices(added, &[]);
        let plan = compute_plan(&catalogue, &analysis, &choices).unwrap();
        let precautions = precautions(&catalogue, &analysis, &choices, &plan)?;
        let ids = precautions.plan.ids_to_run().into_iter();
        Ok::<_, Obstacle>(ids.map(str::to_owned).collect::<Vec<_>>())
    };
    let new = |card, flags| machine(&[card], flags);
    for (card, flags, kernel, first) in [
        (RADEON_RX_7900, V3, LTO, &[FEDORA][..]),
        (RADEON_RX_7900, V2, LTS, &[FEDORA]),
        (RTX_5090, V3, GCC, &[FEDORA]),
        (GTX_1070, V3, LTS, &[FEDORA]),
    ] {
        assert_eq!(before(&new(card, flags), &[]), Ok(vec![]));
        let installed = having(&catalogue, new(card, flags), &[kernel, DEFAULT]);
        for added in [&[][..], &[kernel]] {
            let first = first.iter().map(|id| id.to_string()).collect();
            assert_eq!(before(&installed, added), Ok(first), "{kernel}");
        }
    }
}

/// The user knows it before asking for the kernel, whatever this computer has.
#[test]
fn says_before_the_choice_what_turning_secure_boot_on_would_do() {
    for modification in catalogue().modifications {
        if modification.unsigned_kernel {
            let notice = modification.notice.unwrap();
            assert!(notice.contains("open Pixodrome before you turn it on"));
            assert!(notice.contains("this kernel no longer starts"));
            assert!(notice.contains("No gain in frames per second is demonstrated"));
        }
    }
}

/// This driver is only for the kernel of Fedora: replacing it is another choice.
#[test]
fn next_to_protected_games_the_kernel_asks_for_performance() {
    let catalogue = catalogue();
    for (cards, kernel, protected, performance) in [
        (&[RTX_5090][..], GCC, "nvidia-signed", "nvidia-driver"),
        (
            &[GTX_1070],
            LTS,
            "nvidia-signed-580xx",
            "nvidia-driver-580xx",
        ),
        (
            &[RTX_5090, GTX_1070],
            LTS,
            "nvidia-signed-580xx",
            "nvidia-driver-580xx",
        ),
    ] {
        let machine = having(&catalogue, machine(cards, V3), &[protected]);
        let told = |added: &[&str]| {
            let mut warnings = plan(&catalogue, &machine, added).warnings;
            warnings.retain(|w| {
                matches!(
                    w,
                    Warning::KernelNeedsDriver { .. }
                        | Warning::AppliedIncompatible { .. }
                        | Warning::AppliedReplaced { .. }
                )
            });
            warnings
        };
        assert_eq!(told(&[]), []);
        let add = vec![kernel.to_owned(), performance.to_owned()];
        let (applied, by) = (protected.to_owned(), performance.to_owned());
        let needs = Warning::KernelNeedsDriver {
            kernel: kernel.into(),
            applied: protected.into(),
            add,
        };
        for added in [&[kernel][..], &["cachyos-settings"]] {
            assert_eq!(told(added), std::slice::from_ref(&needs));
            // It would never start: nothing of it comes, and the driver stays.
            let plan = plan(&catalogue, &machine, added);
            assert_eq!(among(&plan, &VARIANTS), [""; 0]);
            assert_eq!(among(&plan, &SETTINGS), [""; 0]);
            assert!(retained(&plan).contains(&protected.to_owned()));
        }
        let replaced = Warning::AppliedReplaced { applied, by };
        assert_eq!(told(&[kernel, performance]), [replaced]);
    }
}

/// The key that rules this driver out leaves the installed kernel in the plan: what needs this
/// kernel can come, and asking for it changes nothing else.
#[test]
fn an_installed_kernel_that_stays_brings_what_needs_it() {
    let catalogue = catalogue();
    let there = [GCC, "nvidia-signed"];
    let machine = having(&catalogue, machine(&[RTX_5090], V3), &there)
        .secure_boot(false, Some(&unknown_mok()));
    let without = plan(&catalogue, &machine, &[]);
    assert_eq!(among(&without, &[GCC, "ksm"]), [GCC]);
    let with = plan(&catalogue, &machine, &["ksm"]);
    assert_eq!(among(&with, &[GCC, "ksm"]), [GCC, "ksm"]);
    assert_eq!(with.warnings, without.warnings);
}

/// The personal key is only for what it signs: asked for alone, it brings nothing.
#[test]
fn the_key_only_comes_with_the_kernel_that_needs_it() {
    const KEY: &str = "secure-boot-key";
    let catalogue = catalogue();
    let machine = machine(&[RADEON_RX_7900], V3).personal_key();
    let machine = having(&catalogue, machine, &[KEY]);
    let key_and_kernel = [KEY, LTO];
    for (added, expected) in [
        (&[KEY][..], &[][..]),
        (&[LTO], &key_and_kernel),
        (&key_and_kernel, &key_and_kernel),
    ] {
        let plan = plan(&catalogue, &machine, added);
        assert_eq!(among(&plan, &key_and_kernel), expected, "{added:?}");
    }
}
