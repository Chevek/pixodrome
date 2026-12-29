//! Back to the protected games from the local key, with the real catalogue: the kernel of Fedora
//! by default, the signed driver if the card is an NVIDIA one, and only then the request to remove
//! the key. The root helper follows the same order, whatever list it receives.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::{FakeMachine, enrolled_local_key, unknown_mok};
use pixodrome_engine::{
    Catalogue, ChoiceError, Choices, Machine, Objection, Plan, analyse, compute_plan,
    load_catalogue, objections,
};

const REMOVAL: &str = "akmods-key-removal";
const FEDORA: &str = "kernel-fedora-default";
const KEY: &str = "secure-boot-mok";
const UBLUE: &str = "universal-blue-key";
const LTO: &str = "kernel-cachyos-lto";
const LOCAL_SIGNING: &str = "kernel-cachyos-local-signing";
const CACHYOS_DEFAULT: &str = "kernel-cachyos-default";

const RADEON: (&str, &str) = ("0x1002", "0x744c");
const ARC: (&str, &str) = ("0x8086", "0xe20b");
const RTX_5090: (&str, &str) = ("0x10de", "0x2b85");
const GTX_1070: (&str, &str) = ("0x10de", "0x1b81");
/// For which no driver exists any more: nouveau displays.
const GTX_780: (&str, &str) = ("0x10de", "0x1004");
/// "Protected Games", then "Performance".
const NVIDIA: [((&str, &str), [&str; 2]); 2] = [
    (RTX_5090, ["nvidia-signed", "nvidia-driver"]),
    (GTX_1070, ["nvidia-signed-580xx", "nvidia-driver-580xx"]),
];

fn catalogue() -> Catalogue {
    load_catalogue(include_str!("../../../modifications.toml")).unwrap()
}

fn check(catalogue: &Catalogue, id: &str) -> String {
    let mut modifications = catalogue.modifications.iter();
    let modification = modifications.find(|m| m.id == id).unwrap();
    modification.check.clone().unwrap()
}

/// With Secure Boot, this card and the local key enrolled. Nothing else is there.
fn machine(card: (&str, &str)) -> FakeMachine {
    let flags = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma \
                 movbe xsave";
    FakeMachine::fedora("45", "KDE")
        .pci(&[(card.0, card.1, "0x030000")])
        .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
        .dir("/sys/class/tpm", &["tpm0"])
        .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
        .dir("/sys/class/iommu", &["ivhd0"])
        .secure_boot(true, Some(&enrolled_local_key()))
        .local_key()
        .other_commands(1)
}

fn with(catalogue: &Catalogue, machine: FakeMachine, there: &[&str]) -> FakeMachine {
    there.iter().fold(machine, |machine, id| {
        machine.command(&check(catalogue, id), 0, "")
    })
}

/// Next to a CachyOS kernel that the local key signs, and that starts by default.
fn with_kernel(catalogue: &Catalogue, machine: FakeMachine) -> FakeMachine {
    with(catalogue, machine, &[LTO, LOCAL_SIGNING, CACHYOS_DEFAULT])
        .dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64"])
}

fn choices(added: &[&str]) -> Choices {
    Choices {
        added: added.iter().map(|id| id.to_string()).collect(),
        refused: Vec::new(),
    }
}

fn try_plan<'a>(
    catalogue: &'a Catalogue,
    machine: &FakeMachine,
    added: &[&str],
) -> Result<Plan<'a>, ChoiceError> {
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, catalogue);
    compute_plan(catalogue, &analysis, &choices(added))
}

fn plan<'a>(catalogue: &'a Catalogue, machine: &FakeMachine, added: &[&str]) -> Plan<'a> {
    try_plan(catalogue, machine, added).unwrap()
}

/// What the plan runs of the drivers, the keys, the kernels and the EAC entry.
fn to_run(plan: &Plan) -> Vec<String> {
    let ids = plan.ids_to_run().into_iter();
    ids.filter(|id| {
        let parts = ["nvidia-", "secure-boot-", "-key", "kernel", "eac-"];
        parts.iter().any(|part| id.contains(part))
    })
    .map(str::to_owned)
    .collect()
}

/// What the root helper says of this list.
fn refusals(catalogue: &Catalogue, machine: &FakeMachine, ids: &[&str]) -> Vec<Objection> {
    let run = |script: &str, limit| machine.run(script, limit);
    objections(ids, catalogue, &analyse(machine).unwrap(), &run, &run)
}

fn missing(id: &str, candidates: &[&str]) -> Objection {
    Objection::MissingPrerequisite {
        id: id.into(),
        candidates: candidates.iter().map(|id| id.to_string()).collect(),
    }
}

fn too_early(id: &str, after: &[&str]) -> Objection {
    Objection::WrongOrder {
        id: id.into(),
        after: after.iter().map(|id| id.to_string()).collect(),
    }
}

#[test]
fn the_local_key_can_be_removed_with_any_card_and_always_comes_last() {
    let catalogue = catalogue();
    let without_driver = &[FEDORA, REMOVAL][..];
    for (card, expected) in [
        (RADEON, without_driver),
        (ARC, without_driver),
        // It has no driver that this key would sign.
        (GTX_780, without_driver),
        (RTX_5090, &[UBLUE, "nvidia-signed", FEDORA, REMOVAL]),
        (GTX_1070, &[UBLUE, "nvidia-signed-580xx", FEDORA, REMOVAL]),
    ] {
        for machine in [machine(card), with_kernel(&catalogue, machine(card))] {
            let plan = plan(&catalogue, &machine, &[REMOVAL]);
            assert_eq!(to_run(&plan), expected, "{card:?}");
            assert_eq!(refusals(&catalogue, &machine, &plan.ids_to_run()), []);
        }
        // Never by itself.
        let by_itself = to_run(&plan(&catalogue, &machine(card), &[]));
        assert!(!by_itself.contains(&REMOVAL.to_owned()), "{by_itself:?}");
    }
}

#[test]
fn what_is_already_there_is_not_done_again_before_the_removal() {
    let catalogue = catalogue();
    let amd = with(&catalogue, machine(RADEON), &[FEDORA]);
    assert_eq!(to_run(&plan(&catalogue, &amd, &[REMOVAL])), [REMOVAL]);
    assert_eq!(refusals(&catalogue, &amd, &[REMOVAL]), []);
    for (card, [signed, _]) in NVIDIA {
        let nvidia = with(&catalogue, machine(card), &[UBLUE, signed, FEDORA]);
        assert_eq!(to_run(&plan(&catalogue, &nvidia, &[REMOVAL])), [REMOVAL]);
        assert_eq!(refusals(&catalogue, &nvidia, &[REMOVAL]), []);
    }
}

/// Each list that would leave a kernel that no longer starts, or a card without its driver.
#[test]
fn the_root_helper_refuses_every_other_order() {
    let catalogue = catalogue();
    for card in [RADEON, ARC] {
        let bare = with_kernel(&catalogue, machine(card));
        let refused = |ids: &[&str]| refusals(&catalogue, &bare, ids);
        assert_eq!(refused(&[REMOVAL]), [missing(REMOVAL, &[FEDORA])]);
        assert_eq!(refused(&[REMOVAL, FEDORA]), [too_early(REMOVAL, &[FEDORA])]);
        // It would undo what the removal needs, or sign with a key that goes.
        for other in [CACHYOS_DEFAULT, KEY, LOCAL_SIGNING] {
            for ids in [[FEDORA, REMOVAL, other], [other, FEDORA, REMOVAL]] {
                let objections = refused(&ids);
                let is_incompatible = |o: &Objection| matches!(o, Objection::Incompatible { .. });
                assert!(objections.iter().any(is_incompatible), "{objections:?}");
            }
        }
        // Nothing brings the driver that another card would need.
        assert!(!refused(&["nvidia-signed", FEDORA, REMOVAL]).is_empty());
    }
    for (card, [signed, performance]) in NVIDIA {
        let bare = with(&catalogue, machine(card), &["terra", performance, UBLUE]);
        let refused = |ids: &[&str]| refusals(&catalogue, &bare, ids);
        let drivers = ["nvidia-signed", "nvidia-signed-580xx"];
        assert_eq!(refused(&[FEDORA, REMOVAL]), [missing(REMOVAL, &drivers)]);
        assert_eq!(
            refused(&[FEDORA, REMOVAL, signed]),
            [too_early(REMOVAL, &[signed])]
        );
        assert_eq!(
            refused(&[signed, REMOVAL, FEDORA]),
            [too_early(REMOVAL, &[FEDORA])]
        );
        assert_eq!(refused(&[signed, FEDORA, REMOVAL]), []);
        // The driver that the key signs does not go with its removal.
        assert!(!refused(&[performance, FEDORA, REMOVAL]).is_empty());
        assert!(!refused(&[signed, performance, FEDORA, REMOVAL]).is_empty());
    }
}

#[test]
fn an_unknown_card_or_key_is_no_reason_to_remove_one() {
    let catalogue = catalogue();
    let hidden_card =
        machine(RADEON).unreadable_dir("/sys/bus/pci/devices", ErrorKind::PermissionDenied);
    let hidden_keys =
        machine(RADEON).unreadable_dir("/sys/firmware/efi/efivars", ErrorKind::PermissionDenied);
    let without_key = machine(RADEON).secure_boot(true, None);
    // The copy of the local key is there: the enrolled one is another.
    let another_key = machine(RADEON).secure_boot(true, Some(&unknown_mok()));
    for (case, machine) in [
        ("card", hidden_card),
        ("keys", hidden_keys),
        ("no key", without_key),
        ("another key", another_key),
    ] {
        let plan = plan(&catalogue, &machine, &[REMOVAL]);
        assert!(!to_run(&plan).contains(&REMOVAL.to_owned()), "{case}");
        let refused = refusals(&catalogue, &machine, &[FEDORA, REMOVAL]);
        assert!(!refused.is_empty(), "{case}");
    }
}

#[test]
fn the_user_cannot_ask_for_the_removal_and_for_what_needs_the_key() {
    let catalogue = catalogue();
    let machine = with_kernel(&catalogue, machine(RADEON));
    for other in [KEY, CACHYOS_DEFAULT] {
        let error = try_plan(&catalogue, &machine, &[REMOVAL, other]).err();
        let is_told = matches!(error, Some(ChoiceError::Incompatible { .. }));
        assert!(is_told, "{other}: {error:?}");
    }
}
