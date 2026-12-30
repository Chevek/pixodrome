//! Back to the protected games from the local key, with the real catalogue: the kernel of Fedora
//! by default, the signed driver if the card is an NVIDIA one, and only then the request to remove
//! the key. The root helper follows the same order, whatever list it receives.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::{
    FakeMachine, LOCAL_CERTIFICATE, LOCAL_KEY_CHECK, enrolled_local_key, unknown_mok,
};
use pixodrome_engine::{
    Catalogue, ChoiceError, Choices, EXPECTED_RESTART, Excluded, ExcludedReason, FORMER_LOCAL_KEY,
    FedoraDefault, KernelRefusal, LOCAL_KEY, Machine, Objection, Plan, RefusedKernels,
    SecureBootEffect, StartingKernel, Warning, WayOut, analyse, compute_plan, load_catalogue,
    objections,
};

const REMOVAL: &str = "akmods-key-removal";
const FEDORA: &str = "kernel-fedora-default";
const EAC: &str = "eac-boot-entry";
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
        ("no key", without_key.command(LOCAL_KEY_CHECK, 1, "")),
        ("another key", another_key.command(LOCAL_KEY_CHECK, 1, "")),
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

/// This pass ran, and the computer has not restarted. As the plan sees it, without root.
fn requested(catalogue: &Catalogue, machine: FakeMachine, there: &[&str]) -> FakeMachine {
    let applied: Vec<_> = there.iter().chain(&[FEDORA, REMOVAL]).copied().collect();
    let expected = format!(r#"{{"modifications":{applied:?}}}"#);
    with(catalogue, machine, there)
        .command(&check(catalogue, FEDORA), 0, "")
        .command(&check(catalogue, CACHYOS_DEFAULT), 1, "")
        .local_key_to_delete(false)
        .file(EXPECTED_RESTART, &expected)
}

/// What the plan says of the local key and of the kernels, without the restart.
fn told(plan: &Plan) -> Vec<Warning> {
    let mut warnings = plan.warnings.clone();
    warnings.retain(|warning| {
        matches!(
            warning,
            Warning::EacEntryLater { .. }
                | Warning::ProtectedGamesOnRequest { .. }
                | Warning::OtherUnknownKey { .. }
                | Warning::RefusedKernels { .. }
                | Warning::AppliedIncompatible { .. }
        )
    });
    warnings
}

fn entry_later(add: &[&str]) -> Warning {
    Warning::EacEntryLater {
        id: EAC.into(),
        after: REMOVAL.into(),
        add: add.iter().map(|id| id.to_string()).collect(),
    }
}

fn on_request(add: &[&str]) -> Warning {
    let add = add.iter().map(|id| id.to_string()).collect();
    Warning::ProtectedGamesOnRequest { add }
}

/// LTO stays, and no longer starts once the key is gone.
fn loses_its_key(fedora_default: FedoraDefault) -> Warning {
    Warning::RefusedKernels {
        refused: RefusedKernels {
            kernels: vec![LTO.into()],
            cause: KernelRefusal::LosesKey,
        },
        fedora_default,
        ways: vec![WayOut::StayOnFedora, WayOut::TurnSecureBootOff],
    }
}

/// The key signs the driver and the kernel that starts by default. Turning Secure Boot back on
/// removes neither, so only the user takes this way, in the order that always starts.
#[test]
fn the_way_back_from_performance_and_a_cachyos_kernel_keeps_its_order() {
    let catalogue = catalogue();
    let kernels = ["kernel-cachyos-gcc", "kernel-cachyos-lts"];
    for ((card, [signed, performance]), kernel) in NVIDIA.into_iter().zip(kernels) {
        let there = ["terra", performance, kernel, LOCAL_SIGNING, CACHYOS_DEFAULT];
        let without_key = with(&catalogue, machine(card), &there)
            .dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.fc45.x86_64"]);
        // The driver works: nothing of it goes before the MOK screen has confirmed the next key.
        let first = plan(&catalogue, &without_key, &[signed]);
        assert_eq!(to_run(&first), [UBLUE]);
        let later = Warning::LocalKeyFirst {
            key: UBLUE.into(),
            waiting: [signed, FEDORA, REMOVAL].map(str::to_owned).to_vec(),
            kept: vec![performance.into()],
            refused_driver: None,
            starts_on: Some(StartingKernel::Cachyos),
        };
        assert!(first.warnings.contains(&later), "{:?}", first.warnings);
        assert_eq!(refusals(&catalogue, &without_key, &[UBLUE]), []);

        let on = with(&catalogue, without_key, &[UBLUE]);
        let by_itself = plan(&catalogue, &on, &[]);
        assert_eq!(told(&by_itself), [on_request(&[signed])]);
        let ids = to_run(&by_itself);
        for id in [signed, FEDORA, REMOVAL] {
            assert!(!ids.contains(&id.to_owned()), "{ids:?}");
        }

        let off = on.copy().secure_boot(false, Some(&enrolled_local_key()));
        for machine in [&on, &off] {
            let taken = plan(&catalogue, machine, &[signed]);
            let ids = to_run(&taken);
            let ids = Vec::from_iter(ids.iter().filter(|id| *id != UBLUE));
            assert_eq!(ids, [signed, FEDORA, REMOVAL]);
            assert_eq!(refusals(&catalogue, machine, &taken.ids_to_run()), []);
        }
        let taken = told(&plan(&catalogue, &on, &[signed]));
        assert!(taken.contains(&entry_later(&[signed])), "{taken:?}");
        let loses_its_key = |warning: &Warning| {
            matches!(warning, Warning::RefusedKernels { refused, .. }
                if refused.cause == KernelRefusal::LosesKey && refused.kernels == [kernel])
        };
        assert!(taken.iter().any(loses_its_key), "{taken:?}");

        let refused = |ids: &[&str]| refusals(&catalogue, &on, ids);
        assert!(refused(&[REMOVAL]).contains(&missing(REMOVAL, &[FEDORA])));
        assert!(!refused(&[FEDORA, REMOVAL]).is_empty());
        assert!(!refused(&[UBLUE, signed, REMOVAL]).is_empty());
        let early = refused(&[UBLUE, signed, REMOVAL, FEDORA]);
        assert_eq!(early, [too_early(REMOVAL, &[FEDORA])]);
        let early = refused(&[UBLUE, FEDORA, REMOVAL, signed]);
        assert_eq!(early, [too_early(REMOVAL, &[signed])]);
    }
}

/// With every card, as soon as this key is enrolled: the choice of this key is not definitive.
#[test]
fn the_way_back_to_the_protected_games_is_told_until_the_user_takes_it() {
    let catalogue = catalogue();
    let former = |machine: FakeMachine| {
        machine
            .bytes(LOCAL_KEY, b"another certificate")
            .bytes(FORMER_LOCAL_KEY, LOCAL_CERTIFICATE)
            .command(LOCAL_KEY_CHECK, 1, "")
    };
    for card in [RADEON, ARC, GTX_780] {
        for machine in [
            machine(card),
            with_kernel(&catalogue, machine(card)),
            former(machine(card)),
        ] {
            let told_first = told(&plan(&catalogue, &machine, &[]));
            assert_eq!(told_first[0], on_request(&[REMOVAL]), "{card:?}");
            let taken = told(&plan(&catalogue, &machine, &[REMOVAL]));
            assert!(taken.contains(&entry_later(&[REMOVAL])), "{taken:?}");
            assert!(!taken.contains(&on_request(&[REMOVAL])));
        }
    }
    for (card, [signed, performance]) in NVIDIA {
        let there = &["terra", performance, UBLUE];
        for machine in [machine(card), with(&catalogue, machine(card), there)] {
            for machine in [machine.copy(), former(machine)] {
                let plan = |added: &[&str]| told(&plan(&catalogue, &machine, added));
                assert_eq!(plan(&[]), [on_request(&[signed])]);
                assert_eq!(plan(&[signed]), [entry_later(&[signed])]);
            }
        }
    }
}

#[test]
fn the_way_back_is_not_told_where_it_leads_nowhere() {
    let catalogue = catalogue();
    let amd = || machine(RADEON);
    let list = enrolled_local_key();
    for (case, machine) in [
        ("no TPM", amd().dir("/sys/class/tpm", &[])),
        (
            "no key",
            amd()
                .secure_boot(true, None)
                .command(LOCAL_KEY_CHECK, 1, ""),
        ),
        ("off", amd().secure_boot(false, Some(&list))),
        // Perhaps this one: the next action of root tells.
        (
            "not compared",
            amd().unreadable(LOCAL_KEY, ErrorKind::NotFound),
        ),
    ] {
        assert_eq!(told(&plan(&catalogue, &machine, &[])), [], "{case}");
    }
    // The user has just asked for what needs this key, or does not want what it takes.
    assert_eq!(told(&plan(&catalogue, &amd(), &[LTO])), []);
    for refused in [REMOVAL, FEDORA, EAC] {
        let choices = Choices {
            refused: vec![refused.into()],
            ..Choices::default()
        };
        let mut analysis = analyse(&amd()).unwrap();
        analysis.check_states(&amd(), &catalogue);
        let plan = compute_plan(&catalogue, &analysis, &choices).unwrap();
        assert_eq!(told(&plan), [], "{refused}");
    }
}

/// It is announced before the user confirms the plan, then until the restart.
#[test]
fn a_cachyos_kernel_that_the_key_signed_is_told_as_refused() {
    let catalogue = catalogue();
    for card in [RADEON, ARC] {
        let machine = with_kernel(&catalogue, machine(card));
        let first = told(&plan(&catalogue, &machine, &[REMOVAL]));
        let later = entry_later(&[REMOVAL]);
        let expected = [loses_its_key(FedoraDefault::ToRun), later.clone()];
        assert_eq!(first, expected);

        let machine = requested(&catalogue, machine, &[]);
        let plan = plan(&catalogue, &machine, &[]);
        let expected = [loses_its_key(FedoraDefault::Done), later];
        assert_eq!(told(&plan), expected);
        // Nothing says that this kernel is possible.
        let part = plan.secure_boot.unwrap();
        for effect in [
            SecureBootEffect::CachyosOnRequest,
            SecureBootEffect::CachyosSigned,
        ] {
            assert!(!part.on.contains(&effect), "{:?}", part.on);
        }
    }
}

/// Neither the key again, nor what it would sign: that would cancel the request.
#[test]
fn before_the_restart_nothing_needs_the_key_that_leaves() {
    let catalogue = catalogue();
    for card in [RADEON, ARC] {
        for machine in [machine(card), with_kernel(&catalogue, machine(card))] {
            let machine = requested(&catalogue, machine, &[]);
            let first = plan(&catalogue, &machine, &[]);
            assert_eq!(to_run(&first), [""; 0], "{card:?}");
            let asks_for_a_key = |e: &&Excluded| {
                let is_local = |r: &ExcludedReason| matches!(r, ExcludedReason::KeyOnRequest { key, .. } if key == KEY);
                is_local(&e.reason) || e.other_reasons.iter().any(is_local)
            };
            assert!(first.excluded.iter().find(asks_for_a_key).is_none());

            // The same request gives a new code.
            let again = plan(&catalogue, &machine, &[REMOVAL]);
            assert_eq!(to_run(&again), [REMOVAL]);
            assert_eq!(told(&again).last(), Some(&entry_later(&[REMOVAL])));
            // The user may still change his mind.
            let kept = plan(&catalogue, &machine, &[LTO, KEY]);
            assert!(to_run(&kept).contains(&KEY.to_owned()));
        }
    }
    for (card, [signed, _]) in NVIDIA {
        let machine = requested(&catalogue, machine(card), &["terra", UBLUE, signed]);
        let first = plan(&catalogue, &machine, &[]);
        assert_eq!(to_run(&first), [""; 0], "{card:?}");
        assert_eq!(told(&first), [entry_later(&[signed])]);
        assert_eq!(to_run(&plan(&catalogue, &machine, &[signed])), [REMOVAL]);
    }
}

/// The note of the root helper is lost, or something else asked for this removal.
#[test]
fn the_request_that_waits_is_enough_to_announce_the_entry() {
    let catalogue = catalogue();
    let machine = machine(RADEON).local_key_to_delete(false);
    let plan = plan(&catalogue, &machine, &[]);
    assert_eq!(told(&plan), [entry_later(&[REMOVAL])]);
}

/// The key is gone: the entry comes, and this kernel, which is still there, asks for no key.
#[test]
fn once_the_key_is_gone_the_entry_comes() {
    let catalogue = catalogue();
    let gone = |machine: FakeMachine, there: &[&str]| {
        with(&catalogue, machine, there)
            .secure_boot(true, None)
            .command(LOCAL_KEY_CHECK, 1, "")
            .command(&check(&catalogue, CACHYOS_DEFAULT), 1, "")
    };
    for card in [RADEON, ARC] {
        let bare = gone(machine(card), &[FEDORA]);
        let kernel = gone(with_kernel(&catalogue, machine(card)), &[FEDORA]);
        for machine in [bare, kernel] {
            let plan = plan(&catalogue, &machine, &[]);
            assert_eq!(to_run(&plan), [EAC], "{card:?}");
            assert_eq!(refusals(&catalogue, &machine, &plan.ids_to_run()), []);
        }
    }
    for (card, [signed, _]) in NVIDIA {
        let machine = gone(machine(card), &["terra", UBLUE, signed, FEDORA]);
        assert_eq!(to_run(&plan(&catalogue, &machine, &[])), [EAC]);
    }
}

/// Two cards of different series: only the user replaces the driver of one with that of the other.
#[test]
fn the_removal_never_brings_another_driver_than_the_refused_one() {
    let catalogue = catalogue();
    let two_cards = || {
        let [current, older] = [RTX_5090, GTX_1070].map(|(vendor, id)| (vendor, id, "0x030000"));
        machine(RTX_5090).pci(&[current, older])
    };
    let [current, older] = NVIDIA.map(|(_, [signed, _])| signed);
    for (there, refused, other) in [(None, current, older), (Some(older), older, current)] {
        let machine = with(&catalogue, two_cards(), there.as_slice());
        let machine = with(&catalogue, machine, &[UBLUE]);
        let mut analysis = analyse(&machine).unwrap();
        analysis.check_states(&machine, &catalogue);
        let refusing = |added: &[&str]| Choices {
            refused: vec![refused.into()],
            ..choices(added)
        };
        let error = compute_plan(&catalogue, &analysis, &refusing(&[REMOVAL])).unwrap_err();
        let expected = ChoiceError::PrerequisiteRefused {
            choice: REMOVAL.into(),
            prerequisite: refused.into(),
        };
        assert_eq!(error, expected);
        let choices = refusing(&[REMOVAL, other]);
        let plan = compute_plan(&catalogue, &analysis, &choices).unwrap();
        assert!(to_run(&plan).iter().any(|id| id == other));
    }
}

/// Pixodrome did not make it: it stays, and the protected games stay out.
#[test]
fn another_unknown_key_stays_and_the_plan_tells_it() {
    let catalogue = catalogue();
    let both = [enrolled_local_key(), unknown_mok()].concat();
    let stays = [Warning::OtherUnknownKey { id: EAC.into() }];
    for card in [RADEON, ARC] {
        let machine = machine(card).secure_boot(true, Some(&both)).local_key();
        for added in [&[][..], &[REMOVAL]] {
            let plan = plan(&catalogue, &machine, added);
            assert_eq!(told(&plan), stays, "{added:?}");
            assert!(!to_run(&plan).contains(&EAC.to_owned()));
        }
        // The local key can go all the same, and it alone.
        let first = plan(&catalogue, &machine, &[REMOVAL]);
        assert_eq!(to_run(&first), [FEDORA, REMOVAL]);
        let requested = requested(&catalogue, machine, &[]);
        assert_eq!(told(&plan(&catalogue, &requested, &[])), stays);
    }
    // The signed driver does not come next to a key that stays: see docs/adr/0006.
    for (card, [signed, performance]) in NVIDIA {
        let machine = machine(card).secure_boot(true, Some(&both)).local_key();
        let machine = with(&catalogue, machine, &["terra", performance, UBLUE]);
        for added in [&[][..], &[signed], &[REMOVAL]] {
            let plan = plan(&catalogue, &machine, added);
            assert_eq!(told(&plan), stays, "{added:?}");
            let ids = to_run(&plan);
            assert!(!ids.contains(&signed.to_owned()), "{ids:?}");
            assert!(!ids.contains(&REMOVAL.to_owned()), "{ids:?}");
        }
        let refused = refusals(&catalogue, &machine, &[signed, FEDORA, REMOVAL]);
        assert!(!refused.is_empty());
    }
}

/// In Setup Mode, the way back is the one of Secure Boot, before the factory keys.
#[test]
fn in_setup_mode_the_way_back_is_the_same() {
    let catalogue = catalogue();
    let list = enrolled_local_key();
    let machine = machine(RADEON).setup_mode(Some(&list));
    let first = plan(&catalogue, &machine, &[]);
    assert_eq!(told(&first), [on_request(&[REMOVAL])]);
    let with_kernel = with_kernel(&catalogue, machine);
    let plan = plan(&catalogue, &with_kernel, &[REMOVAL]);
    assert_eq!(to_run(&plan), [FEDORA, REMOVAL]);
}
