//! A driver that works is only replaced by one that the local key signs once this key is
//! enrolled, and a CachyOS kernel only comes then: the plan of the real catalogue then takes two
//! passes, and only then.

mod fake_machine;

use fake_machine::{
    FakeMachine, LOCAL_CERTIFICATE, LOCAL_KEY_CHECK, enrolled_local_key, unknown_mok,
};
use pixodrome_engine::{
    Catalogue, ChoiceError, Choices, DRIVER_ELSEWHERE_CHECK, DRIVER_MODULE_CHECK,
    DRIVER_MODULE_KERNELS, DRIVER_SIGNATURE_CHECK, EXPECTED_RESTART, ExcludedReason,
    FORMER_KEY_KERNELS_CHECK, FORMER_LOCAL_KEY, LOCAL_KEY, LeftInPlaceReason, LeftoverOutcome,
    LocalKey, MOK_KERNELS_CHECK, Objection, OlderKernelPossible, Plan, SecureBootEffect,
    StartingKernel, Warning, WayOut, analyse, compute_plan, load_catalogue, objections,
    precautions, with_fedora_kept,
};

const RTX_5090: &str = "0x2b85";
const GTX_1070: &str = "0x1b81";
const KEY: &str = "secure-boot-mok";
const SIGNED_KEY: &str = "universal-blue-key";
const RPM_FUSION: &str = "nvidia-rpmfusion";
const DRIVER_KEY_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-driver-key check";

fn catalogue() -> Catalogue {
    load_catalogue(include_str!("../../../modifications.toml")).unwrap()
}

fn check(catalogue: &Catalogue, id: &str) -> String {
    let mut modifications = catalogue.modifications.iter();
    if let Some(modification) = modifications.find(|m| m.id == id) {
        return modification.check.clone().unwrap();
    }
    let mut leftovers = catalogue.leftovers.iter();
    leftovers.find(|l| l.id == id).unwrap().check.clone()
}

/// With this card, and these already there.
fn machine(catalogue: &Catalogue, card: &str, secure_boot: bool, there: &[&str]) -> FakeMachine {
    let bare = FakeMachine::fedora("45", "KDE")
        .pci(&[("0x10de", card, "0x030000")])
        .file("/proc/cpuinfo", "flags : cx16\n")
        .secure_boot(secure_boot, None)
        .other_commands(1);
    there.iter().fold(bare, |machine, id| {
        machine.command(&check(catalogue, id), 0, "")
    })
}

/// The user confirmed the local key on the MOK screen.
fn confirmed(catalogue: &Catalogue, machine: FakeMachine) -> FakeMachine {
    machine
        .command(&check(catalogue, KEY), 0, "")
        .secure_boot(true, Some(&enrolled_local_key()))
        .local_key()
}

fn plan<'a>(catalogue: &'a Catalogue, machine: &FakeMachine, added: &[&str]) -> Plan<'a> {
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, catalogue);
    let choices = Choices {
        added: added.iter().map(|id| id.to_string()).collect(),
        refused: Vec::new(),
    };
    compute_plan(catalogue, &analysis, &choices).unwrap()
}

/// What the plan runs of the drivers, their keys and what needs them.
fn to_run(plan: &Plan) -> Vec<String> {
    let ids = plan.ids_to_run().into_iter();
    ids.filter(|id| {
        let parts = ["nvidia-", "secure-boot-", "cuda", "-key"];
        parts.iter().any(|part| id.contains(part))
    })
    .map(str::to_owned)
    .collect()
}

/// What the root helper says of this list.
fn refusals(catalogue: &Catalogue, machine: &FakeMachine, ids: &[&str]) -> Vec<Objection> {
    use pixodrome_engine::Machine;
    let run = |script: &str, limit| machine.run(script, limit);
    objections(ids, catalogue, &analyse(machine).unwrap(), &run, &run)
}

fn local_key_first(waiting: &[&str], kept: &str) -> Warning {
    Warning::LocalKeyFirst {
        key: KEY.into(),
        waiting: waiting.iter().map(|id| id.to_string()).collect(),
        kept: vec![kept.into()],
        refused_driver: None,
        starts_on: Some(StartingKernel::Fedora),
    }
}

/// The two series, with their names in the catalogue: "Performance", "Protected Games" and CUDA.
const SERIES: [(&str, [&str; 3]); 2] = [
    (RTX_5090, ["nvidia-driver", "nvidia-signed", "cuda"]),
    (
        GTX_1070,
        ["nvidia-driver-580xx", "nvidia-signed-580xx", "cuda-580xx"],
    ),
];

#[test]
fn a_driver_that_works_waits_for_the_local_key_before_it_is_replaced() {
    let catalogue = catalogue();
    for (card, [driver, signed, cuda]) in SERIES {
        let there: [&[&str]; 2] = [&[signed, SIGNED_KEY], &[RPM_FUSION]];
        for there in there {
            let kept = there[0];
            let before = || machine(&catalogue, card, true, there);
            let choices = [driver, KEY];

            // The first pass only asks for the key. Missing the MOK screen changes nothing.
            let first = plan(&catalogue, &before(), &choices);
            assert_eq!(to_run(&first), [KEY], "{kept}");
            for id in [driver, cuda] {
                let mut excluded = first.excluded.iter();
                let excluded = excluded.find(|e| e.modification.id == id).unwrap();
                let key = KEY.into();
                assert_eq!(excluded.reason, ExcludedReason::AwaitingLocalKey { key });
                assert_eq!(excluded.other_reasons, []);
            }
            // Nothing is built in this pass, so no older kernel may come.
            assert_eq!(first.warnings, [local_key_first(&[driver, cuda], kept)]);
            if kept == RPM_FUSION {
                let left = LeftInPlaceReason::ReplacementExcluded {
                    by: driver.into(),
                    reason: ExcludedReason::AwaitingLocalKey { key: KEY.into() },
                };
                let outcome = &first.leftovers[0].outcome;
                assert_eq!(*outcome, LeftoverOutcome::LeftInPlace(left));
            }

            // The second one replaces the driver.
            let second = plan(&catalogue, &confirmed(&catalogue, before()), &choices);
            assert_eq!(to_run(&second), [driver, cuda], "{kept}");
            // The new one is built in this one.
            let older_kernel = Warning::OlderKernelPossible(OlderKernelPossible {
                driver: driver.into(),
                protected_games: vec![signed.into()],
            });
            assert!(second.warnings.contains(&older_kernel));
            assert!(!second.warnings.contains(&first.warnings[0]));
        }
    }
}

/// The root helper does not trust the interface: both at once would lose the display if the
/// MOK screen is missed.
#[test]
fn the_root_helper_refuses_to_replace_the_driver_before_the_key() {
    let catalogue = catalogue();
    for (card, [driver, signed, _]) in SERIES {
        let both = [KEY, driver];
        let id = driver.into();
        let too_early = [Objection::AwaitingLocalKey { id }];
        for there in [signed, RPM_FUSION] {
            let before = || machine(&catalogue, card, true, &["terra", there]);
            assert_eq!(refusals(&catalogue, &before(), &both), too_early, "{there}");
            assert_eq!(refusals(&catalogue, &before(), &[KEY]), []);
            // The copy of the certificate, which the plan reads, may be out of date.
            let copy = confirmed(&catalogue, before()).command(&check(&catalogue, KEY), 1, "");
            assert_eq!(refusals(&catalogue, &copy, &both), too_early, "{there}");
            // Confirmed since the plan.
            assert_eq!(
                refusals(&catalogue, &confirmed(&catalogue, before()), &both),
                []
            );
        }
        // Only root can tell: enrolled without Pixodrome, this key has no copy yet.
        let known_to_root = machine(&catalogue, card, true, &["terra", signed, KEY])
            .secure_boot(true, Some(&unknown_mok()));
        assert_eq!(
            to_run(&plan(&catalogue, &known_to_root, &[driver, KEY])),
            [KEY]
        );
        assert_eq!(refusals(&catalogue, &known_to_root, &both), []);
        let without = machine(&catalogue, card, true, &["terra"]);
        assert_eq!(refusals(&catalogue, &without, &both), []);
    }
}

#[test]
fn one_pass_is_enough_when_there_is_nothing_to_lose() {
    let catalogue = catalogue();
    let [(card, [driver, signed, cuda]), (_, [other_series, ..])] = SERIES;
    let one_pass = |machine: FakeMachine, added: &[&str], expected: &[&str], why| {
        let plan = plan(&catalogue, &machine, added);
        assert_eq!(to_run(&plan), expected, "{why}");
        let mut warnings = plan.warnings.iter();
        assert!(!warnings.any(|w| matches!(w, Warning::LocalKeyFirst { .. })));
        let accepted = refusals(&catalogue, &machine, &plan.ids_to_run());
        assert_eq!(accepted, [], "{why}");
    };
    let with = |secure_boot, there: &[&str]| machine(&catalogue, card, secure_boot, there);
    let both = &[driver, KEY][..];
    let all = &[KEY, driver, cuda][..];
    one_pass(with(true, &[]), both, all, "no driver");
    one_pass(
        with(true, &[other_series]),
        both,
        all,
        "one for a card that is gone",
    );
    one_pass(
        with(true, &[driver, cuda]),
        both,
        &[KEY],
        "it is already there",
    );
    one_pass(
        with(false, &[signed]),
        &[driver],
        &all[1..],
        "Secure Boot is off",
    );
    let confirmed = confirmed(&catalogue, with(true, &[signed]));
    one_pass(confirmed, both, &all[1..], "the key is enrolled");
    // The one in place does nothing without its module: this is the repair.
    let without_module = with(true, &[signed])
        .command(DRIVER_MODULE_CHECK, 1, "")
        .printing_command(DRIVER_MODULE_KERNELS, "");
    one_pass(without_module, both, &all[..2], "the driver does not work");
}

/// Whether the unknown key is the local one, or whether a driver is there, may be unknown.
#[test]
fn a_doubt_keeps_what_is_perhaps_there() {
    let catalogue = catalogue();
    let [(card, [driver, signed, cuda]), _] = SERIES;
    // Enrolled without Pixodrome, as RPM Fusion documents it: the root helper will compare it,
    // and ask for nothing if it is this one.
    let unverified =
        machine(&catalogue, card, true, &[RPM_FUSION]).secure_boot(true, Some(&unknown_mok()));
    let plan_of = |machine: &FakeMachine, added: &[&str]| {
        let plan = plan(&catalogue, machine, added);
        (to_run(&plan), plan.warnings)
    };
    let first = |kept| {
        let mut warning = local_key_first(&[driver, cuda], kept);
        // An unknown key may be that of a kernel of another program.
        if let Warning::LocalKeyFirst { starts_on, .. } = &mut warning {
            *starts_on = (kept != RPM_FUSION).then_some(StartingKernel::Fedora);
        }
        (vec![KEY.to_owned()], vec![warning])
    };
    assert_eq!(plan_of(&unverified, &[driver]), first(RPM_FUSION));

    let no_answer =
        machine(&catalogue, card, true, &[]).command(&check(&catalogue, signed), 126, "");
    let (ids, warnings) = plan_of(&no_answer, &[driver, KEY]);
    assert_eq!(ids, [KEY]);
    assert!(warnings.contains(&local_key_first(&[driver, cuda], signed)));
    let list = [KEY, driver];
    assert!(!refusals(&catalogue, &no_answer, &list).is_empty());
}

/// Shim has the key that akmods signed with before, or has to remove the one of today at the next
/// start: what is built now would be refused then.
#[test]
fn an_enrolled_key_that_will_not_do_changes_nothing() {
    let catalogue = catalogue();
    let [(card, [driver, signed, _]), _] = SERIES;
    let with = || machine(&catalogue, card, true, &["terra", signed]);
    let enrolled = || with().secure_boot(true, Some(&enrolled_local_key()));
    let replaced = enrolled()
        .bytes(LOCAL_KEY, b"another certificate")
        .bytes(FORMER_LOCAL_KEY, LOCAL_CERTIFICATE);
    let to_delete = enrolled().local_key().local_key_to_delete(true);
    for (machine, expected) in [
        (replaced, LocalKey::Replaced),
        (to_delete, LocalKey::Leaving),
    ] {
        let machine = machine.command(LOCAL_KEY_CHECK, 1, "");
        assert_eq!(analyse(&machine).unwrap().local_key(), expected);
        let plan = plan(&catalogue, &machine, &[driver, KEY]);
        assert_eq!(to_run(&plan), [KEY], "{expected:?}");
        assert_eq!(refusals(&catalogue, &machine, &plan.ids_to_run()), []);
        assert!(!refusals(&catalogue, &machine, &[KEY, driver]).is_empty());
    }
}

/// Asked for again to get a new code, the request may fail. The present driver does not need
/// this key: nothing keeps the computer from restarting.
#[test]
fn a_key_that_nothing_uses_yet_is_not_needed_to_start() {
    let catalogue = catalogue();
    let [(card, [driver, signed, _]), _] = SERIES;
    let expected = format!(r#"{{"modifications":["terra"],"unfinished":["{KEY}"]}}"#);
    let unfinished = |there: &[&str]| {
        let machine = machine(&catalogue, card, true, there).file(EXPECTED_RESTART, &expected);
        let plan = plan(&catalogue, &machine, &[driver, KEY]);
        let Warning::RestartExpected(expected) = &plan.warnings[0] else {
            panic!("{:?}", plan.warnings);
        };
        expected.unfinished.clone()
    };
    assert_eq!(unfinished(&[signed]), [""; 0]);
    assert_eq!(unfinished(&[]), [KEY]);
}

/// Secure Boot refuses the driver in place, as its own key was never confirmed: it displays nothing,
/// so missing the MOK screen loses nothing. The root helper finds this out itself.
#[test]
fn a_driver_that_secure_boot_refuses_is_replaced_in_one_pass() {
    let catalogue = catalogue();
    for (card, [driver, signed, cuda]) in SERIES {
        for refused in [signed, RPM_FUSION] {
            let machine = machine(&catalogue, card, true, &[refused]);
            let machine = machine.command(DRIVER_SIGNATURE_CHECK, 1, "");
            let plan = plan(&catalogue, &machine, &[driver, KEY]);
            assert_eq!(to_run(&plan), [KEY, driver, cuda], "{refused}");
            assert_eq!(refusals(&catalogue, &machine, &plan.ids_to_run()), []);
            // What signs a leftover signs the new driver too.
            let key = if refused == signed { SIGNED_KEY } else { KEY };
            let told = Warning::NvidiaKeyMissing {
                driver: refused.into(),
                keys: vec![key.into()],
                planned_key: Some(KEY.into()),
                replaced_by: Some(driver.into()),
                ways: vec![WayOut::TurnSecureBootOff],
                // It leaves: nothing builds it again.
                rebuild_once_accepted: None,
            };
            assert!(plan.warnings.contains(&told), "{:?}", plan.warnings);
            let mut warnings = plan.warnings.iter();
            assert!(!warnings.any(|w| matches!(w, Warning::LocalKeyFirst { .. })));
        }
    }
}

/// The kernel in use does not answer, but no key that would do is there: the driver is kept until
/// the next pass all the same. The local key would sign both: it is not for the one that leaves.
#[test]
fn a_refused_driver_that_is_kept_is_not_to_repair() {
    let catalogue = catalogue();
    let [(card, [there, ..]), (other_card, [driver, ..])] = SERIES;
    let two_cards = [card, other_card].map(|card| ("0x10de", card, "0x030000"));
    let machine = machine(&catalogue, card, true, &["terra", there])
        .pci(&two_cards)
        .bytes(LOCAL_KEY, LOCAL_CERTIFICATE)
        .command(LOCAL_KEY_CHECK, 1, "");
    let plan = plan(&catalogue, &machine, &[driver, KEY]);
    assert_eq!(to_run(&plan), [KEY]);
    let mut warnings = plan.warnings.iter();
    let told = warnings.find_map(|warning| match warning {
        Warning::LocalKeyFirst { refused_driver, .. } => refused_driver.as_deref(),
        _ => None,
    });
    assert_eq!(told, Some(there));
    // Said once.
    let is_missing = |w: &Warning| matches!(w, Warning::NvidiaKeyMissing { .. });
    assert!(!plan.warnings.iter().any(is_missing));
}

/// It works, its key waits for the MOK screen of the next start, or nothing tells.
#[test]
fn only_a_certain_refusal_spares_the_second_pass() {
    let catalogue = catalogue();
    for (card, [driver, signed, _]) in SERIES {
        for kept in [signed, RPM_FUSION] {
            for answer in [0, 10, 126, 127] {
                let machine = machine(&catalogue, card, true, &["terra", kept]);
                let machine = machine.command(DRIVER_SIGNATURE_CHECK, answer, "");
                let plan = plan(&catalogue, &machine, &[driver, KEY]);
                assert_eq!(to_run(&plan), [KEY], "{kept}, {answer}");
                let id = driver.into();
                let too_early = [Objection::AwaitingLocalKey { id }];
                let found = refusals(&catalogue, &machine, &[KEY, driver]);
                assert_eq!(found, too_early, "{kept}, {answer}");
            }
        }
    }
}

/// The kernel in use does not say it if the driver came since its start.
#[test]
fn a_driver_that_waits_for_the_restart_is_not_refused_yet() {
    let catalogue = catalogue();
    let [(card, [driver, signed, _]), _] = SERIES;
    let expected = format!(r#"{{"modifications":["{signed}"],"unfinished":[]}}"#);
    let machine = machine(&catalogue, card, true, &["terra", signed])
        .command(DRIVER_SIGNATURE_CHECK, 1, "")
        .file(EXPECTED_RESTART, &expected);
    assert_eq!(to_run(&plan(&catalogue, &machine, &[driver, KEY])), [KEY]);
    assert!(!refusals(&catalogue, &machine, &[KEY, driver]).is_empty());
}

// ─────────────────────────── The CachyOS kernel ───────────────────────────

const V2_FLAGS: &str = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3";
const V3_FLAGS: &str = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c \
                        fma movbe xsave";
const LTO: &str = "kernel-cachyos-lto";
const DEFAULT: &str = "kernel-cachyos-default";
const FEDORA: &str = "kernel-fedora-default";
const LOCAL_SIGNING: &str = "kernel-cachyos-local-signing";
const EAC: &str = "eac-boot-entry";

/// AMD, then Intel, each with a recent processor, then an older one: the card, the processor and
/// its kernel.
const WITHOUT_NVIDIA: [((&str, &str), &str, &str); 4] = [
    (("0x1002", "0x744c"), V3_FLAGS, LTO),
    (("0x1002", "0x744c"), V2_FLAGS, "kernel-cachyos-lts"),
    (("0x8086", "0xe20b"), V3_FLAGS, LTO),
    (("0x8086", "0xe20b"), V2_FLAGS, "kernel-cachyos-lts"),
];

/// Secure Boot is on, and the protected games are possible.
fn without_nvidia((vendor, device): (&str, &str), flags: &str) -> FakeMachine {
    FakeMachine::fedora("45", "KDE")
        .pci(&[(vendor, device, "0x030000")])
        .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
        .dir("/sys/class/tpm", &["tpm0"])
        .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
        .dir("/sys/class/iommu", &["ivhd0"])
        .secure_boot(true, None)
        .other_commands(1)
}

fn amd() -> FakeMachine {
    without_nvidia(WITHOUT_NVIDIA[0].0, V3_FLAGS)
}

/// What the plan runs of the kernels, their keys and the entry for the protected games.
fn kernels_to_run(plan: &Plan) -> Vec<String> {
    let ids = plan.ids_to_run().into_iter();
    ids.filter(|id| {
        let parts = ["kernel-", "secure-boot-", EAC];
        parts.iter().any(|part| id.contains(part))
    })
    .map(str::to_owned)
    .collect()
}

#[test]
fn a_cachyos_kernel_waits_for_the_local_key() {
    let catalogue = catalogue();
    for (card, flags, kernel) in WITHOUT_NVIDIA {
        let before = || without_nvidia(card, flags);
        // The first pass only asks for the key, which the protected games refuse.
        let first = plan(&catalogue, &before(), &[kernel]);
        assert_eq!(kernels_to_run(&first), [KEY]);
        let [
            Warning::LocalKeyFirst {
                key, waiting, kept, ..
            },
        ] = &first.warnings[..]
        else {
            panic!("{:?}", first.warnings);
        };
        assert_eq!((key.as_str(), kept.len()), (KEY, 0));
        assert!(waiting.contains(&kernel.into()) && waiting.contains(&DEFAULT.into()));
        for id in waiting {
            let mut excluded = first.excluded.iter();
            let excluded = excluded.find(|e| e.modification.id == *id).unwrap();
            let key = KEY.into();
            assert_eq!(excluded.reason, ExcludedReason::AwaitingLocalKey { key });
            assert_eq!(excluded.other_reasons, []);
        }
        let on = |plan: &Plan| plan.secure_boot.as_ref().unwrap().on.clone();
        assert!(on(&first).contains(&SecureBootEffect::CachyosOnRequest));

        // Then the kernel comes, already signed, and nothing else is to confirm.
        let after = confirmed(&catalogue, before());
        let second = plan(&catalogue, &after, &[kernel]);
        assert_eq!(kernels_to_run(&second), [kernel, DEFAULT]);
        assert_eq!(second.warnings, []);
        assert!(on(&second).contains(&SecureBootEffect::CachyosSigned));
        assert_eq!(refusals(&catalogue, &after, &second.ids_to_run()), []);
        assert!(on(&plan(&catalogue, &after, &[])).contains(&SecureBootEffect::CachyosSigned));
    }
}

#[test]
fn the_root_helper_refuses_a_kernel_before_its_key() {
    let catalogue = catalogue();
    for (card, flags, kernel) in WITHOUT_NVIDIA {
        let machine = without_nvidia(card, flags);
        let too_early = |ids: &[&str]| {
            let ids = ids.iter().map(|id| id.to_string());
            Vec::from_iter(ids.map(|id| Objection::AwaitingLocalKey { id }))
        };
        let found = refusals(&catalogue, &machine, &[KEY, kernel, DEFAULT]);
        assert_eq!(found, too_early(&[kernel, DEFAULT]));
        assert_eq!(
            refusals(&catalogue, &machine, &[kernel]),
            [Objection::MissingPrerequisite {
                id: kernel.into(),
                candidates: vec![KEY.into()],
            }]
        );
        // It is there without a signature: only the kernel of Fedora may start by default.
        let there = machine.command(&check(&catalogue, kernel), 0, "");
        let found = refusals(&catalogue, &there, &[KEY, DEFAULT]);
        assert_eq!(found, too_early(&[DEFAULT]));
        assert_eq!(refusals(&catalogue, &there, &[KEY, FEDORA]), []);
    }
}

/// Neither a key that only the firmware has, nor one that the next start removes, would sign it.
#[test]
fn a_key_that_shim_does_not_keep_is_asked_for_again() {
    let catalogue = catalogue();
    let only_in_the_firmware = amd().local_key().command(LOCAL_KEY_CHECK, 1, "");
    let to_remove = amd()
        .secure_boot(true, Some(&enrolled_local_key()))
        .local_key()
        .command(LOCAL_KEY_CHECK, 1, "");
    for machine in [only_in_the_firmware, to_remove] {
        let first = plan(&catalogue, &machine, &[LTO]);
        assert_eq!(kernels_to_run(&first), [KEY]);
        assert!(!refusals(&catalogue, &machine, &[KEY, LTO]).is_empty());
    }
}

/// Secure Boot was turned on after this kernel: the key signs it at the next pass, and it then
/// starts by default again.
#[test]
fn a_kernel_that_is_there_is_signed_once_the_key_is_confirmed() {
    let catalogue = catalogue();
    let there = |others: &[&str]| {
        [LTO].iter().chain(others).fold(amd(), |machine, id| {
            machine.command(&check(&catalogue, id), 0, "")
        })
    };
    let first = plan(&catalogue, &there(&[DEFAULT]), &[KEY]);
    assert_eq!(kernels_to_run(&first), [KEY, FEDORA]);
    let refused = refusals(&catalogue, &there(&[DEFAULT]), &first.ids_to_run());
    assert_eq!(refused, []);

    let boot = ["vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64"];
    let after = confirmed(&catalogue, there(&[FEDORA])).dir("/boot", &boot);
    let second = plan(&catalogue, &after, &[]);
    assert_eq!(kernels_to_run(&second), [LOCAL_SIGNING, DEFAULT]);
    // The way back only informs.
    let to_play = Warning::ProtectedGamesOnRequest {
        add: vec!["akmods-key-removal".into()],
    };
    assert_eq!(second.warnings, [to_play]);
    let mut retained = second.retained.iter();
    assert!(retained.any(|r| r.modification.id == LTO));
}

/// `akmods` made another key: the one before is still enrolled, and signed the kernels that are there.
/// They go on starting, by default, and nothing says that Secure Boot refuses them.
#[test]
fn a_kernel_that_the_key_of_before_signed_keeps_its_place() {
    let catalogue = catalogue();
    let refuses = |plan: &Plan| {
        let mut warnings = plan.warnings.iter();
        warnings.any(|warning| matches!(warning, Warning::RefusedKernels { .. }))
    };
    let computer = |signs: i32| {
        let machine = without_nvidia(("0x1002", "0x744c"), V3_FLAGS)
            .dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64"])
            .secure_boot(true, Some(&enrolled_local_key()))
            .bytes(LOCAL_KEY, b"the one that akmods made since then")
            .bytes(FORMER_LOCAL_KEY, LOCAL_CERTIFICATE)
            .command(MOK_KERNELS_CHECK, signs, "");
        [LTO, DEFAULT].iter().fold(machine, |machine, id| {
            machine.command(&check(&catalogue, id), 0, "")
        })
    };
    let kept = plan(&catalogue, &computer(0), &[]);
    assert_eq!(kernels_to_run(&kept), [""; 0]);
    assert!(!refuses(&kept), "{:#?}", kept.warnings);

    let refused = plan(&catalogue, &computer(1), &[]);
    assert_eq!(kernels_to_run(&refused), [FEDORA]);
    assert!(refuses(&refused));
}

/// Nothing tells whether Secure Boot accepts this driver, and a key that could have signed it is there,
/// or perhaps: it is not said to be refused.
#[test]
fn a_driver_that_nothing_tells_about_is_not_said_to_be_refused() {
    let catalogue = catalogue();
    let refuses = |machine: &FakeMachine| {
        let plan = plan(&catalogue, machine, &[]);
        let mut warnings = plan.warnings.iter();
        warnings.any(|warning| matches!(warning, Warning::NvidiaKeyMissing { .. }))
    };
    for (card, [driver, _, _]) in SERIES {
        let there = || {
            let machine = machine(&catalogue, card, true, &[driver]);
            let machine =
                machine
                    .command(DRIVER_SIGNATURE_CHECK, 126, "")
                    .command(DRIVER_KEY_CHECK, 126, "");
            machine.bytes(LOCAL_KEY, b"the one that akmods made since then")
        };
        let replaced = there()
            .secure_boot(true, Some(&enrolled_local_key()))
            .bytes(FORMER_LOCAL_KEY, LOCAL_CERTIFICATE);
        assert!(!refuses(&replaced), "{driver}, with the key of before");
        let by_another = replaced.command(DRIVER_KEY_CHECK, 1, "");
        assert!(refuses(&by_another), "{driver}, that neither signed");
        let db = "db-d719b2cb-3d3a-4596-a3bc-dad00e67656f";
        let efivars = "/sys/firmware/efi/efivars";
        let hidden = there().with_name(efivars, db).unreadable(
            &format!("{efivars}/{db}"),
            std::io::ErrorKind::PermissionDenied,
        );
        assert!(!refuses(&hidden), "{driver}, perhaps with a personal key");
        assert!(refuses(&there()), "{driver}, without any key");
    }
}

// ─────────────────── The CachyOS kernel with an NVIDIA card ───────────────────

/// A card of each series, with its kernel, "Performance", "Protected Games" and CUDA.
const NVIDIA: [(&str, &str, [&str; 3]); 2] = [
    (RTX_5090, "kernel-cachyos-gcc", SERIES[0].1),
    (GTX_1070, "kernel-cachyos-lts", SERIES[1].1),
];

/// Secure Boot is on, the protected games are possible, and these are already there.
fn nvidia(catalogue: &Catalogue, card: &str, there: &[&str]) -> FakeMachine {
    let bare = without_nvidia(("0x10de", card), V3_FLAGS);
    there.iter().fold(bare, |machine, id| {
        machine.command(&check(catalogue, id), 0, "")
    })
}

/// The firmware has the personal key of an older Pixodrome, which signed the kernels, or not.
fn with_former_key(machine: FakeMachine, code: i32) -> FakeMachine {
    let machine = machine.personal_key();
    machine
        .command(FORMER_KEY_KERNELS_CHECK, code, "")
        .command(DRIVER_KEY_CHECK, 0, "")
}

/// The local key is not a definitive choice.
fn way_back(card: &str) -> Warning {
    let (_, [_, signed, _]) = SERIES.iter().find(|(known, _)| *known == card).unwrap();
    Warning::ProtectedGamesOnRequest {
        add: vec![signed.to_string()],
    }
}

/// What the plan runs of the kernels, the drivers and their keys.
fn all_to_run(plan: &Plan) -> Vec<String> {
    let (drivers, kernels) = (to_run(plan), kernels_to_run(plan));
    let ids = plan.ids_to_run().into_iter().map(str::to_owned);
    ids.filter(|id| drivers.contains(id) || kernels.contains(id))
        .collect()
}

fn waiting(plan: &Plan) -> Option<(Vec<String>, Vec<String>)> {
    plan.warnings.iter().find_map(|warning| match warning {
        Warning::LocalKeyFirst { waiting, kept, .. } => Some((waiting.clone(), kept.clone())),
        _ => None,
    })
}

/// Nothing is lost on a computer without a driver, so "Performance" comes with the key. The kernel
/// waits for it, then all is done: two restarts.
#[test]
fn a_cachyos_kernel_brings_performance_and_waits_for_the_key_that_signs_both() {
    let catalogue = catalogue();
    for (card, kernel, [driver, _, cuda]) in NVIDIA {
        let before = nvidia(&catalogue, card, &[]);
        let first = plan(&catalogue, &before, &[kernel]);
        assert_eq!(all_to_run(&first), [KEY, driver, cuda]);
        let (later, kept) = waiting(&first).unwrap();
        assert!(later.contains(&kernel.into()) && later.contains(&DEFAULT.into()));
        assert_eq!(kept, [""; 0]);
        assert_eq!(refusals(&catalogue, &before, &first.ids_to_run()), []);

        let with_driver = || confirmed(&catalogue, nvidia(&catalogue, card, &[driver, cuda]));
        let second = plan(&catalogue, &with_driver(), &[kernel]);
        assert_eq!(all_to_run(&second), [kernel, DEFAULT]);
        assert_eq!(second.warnings, []);
        let effects = &second.secure_boot.as_ref().unwrap().on;
        assert!(effects.contains(&SecureBootEffect::CachyosSigned));
        let found = refusals(&catalogue, &with_driver(), &second.ids_to_run());
        assert_eq!(found, []);

        let boot = ["vmlinuz-7.4.0-1.cachyos1.fc45.x86_64"];
        let there = [driver, cuda, kernel, DEFAULT, LOCAL_SIGNING];
        let after = confirmed(&catalogue, nvidia(&catalogue, card, &there)).dir("/boot", &boot);
        for asked in [&[kernel][..], &[]] {
            let last = plan(&catalogue, &after, asked);
            assert_eq!(all_to_run(&last), [""; 0]);
            // Not to the user who asks for this kernel.
            let told = asked.is_empty().then(|| way_back(card));
            assert_eq!(last.warnings, Vec::from_iter(told));
            let mut retained = last.retained.iter();
            assert!(retained.any(|r| r.modification.id == kernel));
        }
    }
}

/// Only on request, and the plan says what it takes.
#[test]
fn without_the_local_key_the_kernel_is_left_out_with_the_reason() {
    let catalogue = catalogue();
    for (card, kernel, [driver, signed, _]) in NVIDIA {
        let new = plan(&catalogue, &nvidia(&catalogue, card, &[]), &[]);
        assert!(all_to_run(&new).contains(&signed.into()));
        // Neither the kernel nor what makes it start by default, even in the list of the interface.
        let machine = nvidia(&catalogue, card, &["terra", driver]);
        let left_out = plan(&catalogue, &machine, &[]);
        let mut excluded = left_out.excluded.iter();
        let excluded = excluded.find(|e| e.modification.id == kernel).unwrap();
        let on_request = ExcludedReason::KeyOnRequest { key: KEY.into() };
        assert_eq!(excluded.reason, on_request);
        assert_eq!(excluded.other_reasons, [ExcludedReason::NotSelected]);
        let missing = Objection::MissingPrerequisite {
            id: kernel.into(),
            candidates: vec![KEY.into()],
        };
        assert_eq!(refusals(&catalogue, &machine, &[kernel]), [missing]);
        let too_early = refusals(&catalogue, &machine, &[KEY, kernel]);
        let id = kernel.into();
        assert_eq!(too_early, [Objection::AwaitingLocalKey { id }]);
    }
}

/// "Protected Games" is only for the kernel of Fedora. Nothing replaces it unless both are asked
/// for, and then only once the key is there.
#[test]
fn protected_games_stays_until_performance_is_asked_for_too() {
    let catalogue = catalogue();
    for (card, kernel, [driver, signed, cuda]) in NVIDIA {
        let before = || nvidia(&catalogue, card, &[signed, SIGNED_KEY]);
        let alone = plan(&catalogue, &before(), &[kernel]);
        let ids = all_to_run(&alone);
        assert!(!ids.iter().any(|id| [KEY, driver, kernel].contains(&&**id)));
        let both = [kernel, driver];
        let told = Warning::KernelNeedsDriver {
            kernel: kernel.into(),
            applied: signed.into(),
            add: both.map(String::from).to_vec(),
            installed: vec![],
        };
        assert!(alone.warnings.contains(&told), "{:?}", alone.warnings);

        let first = plan(&catalogue, &before(), &both);
        assert_eq!(all_to_run(&first), [KEY]);
        let (later, kept) = waiting(&first).unwrap();
        for id in [driver, cuda, kernel, DEFAULT] {
            assert!(later.contains(&id.into()), "{id}");
        }
        assert_eq!(kept, [signed]);
        let after = confirmed(&catalogue, before());
        let second = plan(&catalogue, &after, &both);
        assert_eq!(all_to_run(&second), [driver, cuda, kernel, DEFAULT]);
        assert_eq!(refusals(&catalogue, &after, &second.ids_to_run()), []);
    }
}

#[test]
fn protected_games_and_the_cachyos_kernel_cannot_be_asked_for_together() {
    let catalogue = catalogue();
    for (card, kernel, [_, signed, _]) in NVIDIA {
        for machine in [
            nvidia(&catalogue, card, &[]),
            confirmed(&catalogue, nvidia(&catalogue, card, &[])),
        ] {
            let mut analysis = analyse(&machine).unwrap();
            analysis.check_states(&machine, &catalogue);
            let choices = Choices {
                added: vec![signed.into(), kernel.into()],
                refused: Vec::new(),
            };
            let error = compute_plan(&catalogue, &analysis, &choices).unwrap_err();
            let ChoiceError::Incompatible { choices, .. } = error else {
                panic!("{error:?}");
            };
            assert_eq!(choices, [signed, kernel]);
        }
    }
}

/// The firmware has the personal key of an older Pixodrome, and the driver has its signature, but the
/// CachyOS kernels only take the keys of shim for this module
/// (https://github.com/CachyOS/copr-linux-cachyos/issues/101).
#[test]
fn a_former_personal_key_is_not_enough_next_to_an_nvidia_card() {
    let catalogue = catalogue();
    for (card, kernel, [driver, ..]) in NVIDIA {
        let there = ["terra", driver];
        let machine = || with_former_key(nvidia(&catalogue, card, &there), 0);
        assert!(!all_to_run(&plan(&catalogue, &machine(), &[])).contains(&KEY.into()));
        let first = plan(&catalogue, &machine(), &[kernel]);
        assert_eq!(kernels_to_run(&first), [KEY]);
        let missing = |id: &str| Objection::MissingPrerequisite {
            id: id.into(),
            candidates: vec![KEY.into()],
        };
        assert_eq!(
            refusals(&catalogue, &machine(), &[kernel]),
            [missing(kernel)]
        );
        // Even once this key has signed it.
        let signed = machine().command(&check(&catalogue, kernel), 0, "");
        assert_eq!(
            refusals(&catalogue, &signed, &[DEFAULT]),
            [missing(DEFAULT)]
        );
    }
}

/// The former personal key signed this kernel, which starts but refuses the driver: it only becomes the
/// default one once the local key has signed both.
#[test]
fn next_to_an_nvidia_card_a_signed_kernel_waits_for_the_local_key_to_start_by_default() {
    let catalogue = catalogue();
    for (card, kernel, [driver, ..]) in NVIDIA {
        let machine = nvidia(&catalogue, card, &["terra", driver, kernel]);
        let machine = with_former_key(machine, 0);
        let plan = plan(&catalogue, &machine, &[KEY]);
        let later = vec![LOCAL_SIGNING.into(), DEFAULT.into()];
        assert_eq!(waiting(&plan), Some((later, vec![])));
        assert_eq!(kernels_to_run(&plan), [KEY, FEDORA]);
        assert_eq!(refusals(&catalogue, &machine, &plan.ids_to_run()), []);
        let id = DEFAULT.into();
        assert_eq!(
            refusals(&catalogue, &machine, &[KEY, DEFAULT]),
            [Objection::AwaitingLocalKey { id }]
        );
    }
}

/// Without an NVIDIA card, this signature is enough. If it is missing, or if nothing tells, the
/// kernel waits for the local key, and that of Fedora only takes its place if it is refused.
#[test]
fn a_kernel_that_the_former_key_signed_does_not_wait_for_the_local_key() {
    let catalogue = catalogue();
    let later = |ids: &[&str]| Some((ids.iter().map(|id| id.to_string()).collect(), vec![]));
    let after_key = later(&[LOCAL_SIGNING, DEFAULT]);
    for (code, waits, expected) in [
        (0, later(&[LOCAL_SIGNING]), &[KEY, DEFAULT][..]),
        (1, after_key.clone(), &[KEY, FEDORA]),
        (126, after_key, &[KEY]),
    ] {
        let machine = amd().command(&check(&catalogue, LTO), 0, "");
        let machine = with_former_key(machine, code);
        let plan = plan(&catalogue, &machine, &[KEY]);
        assert_eq!(waiting(&plan), waits, "{code}");
        assert_eq!(kernels_to_run(&plan), expected, "{code}");
        assert_eq!(refusals(&catalogue, &machine, &plan.ids_to_run()), []);
        // Root finds it out by itself.
        let refused = refusals(&catalogue, &machine, &[KEY, DEFAULT]);
        assert_eq!(refused.is_empty(), code == 0, "{refused:?}");
    }
}

/// The kernel gives way to "Protected Games": that is why it does not start by default. The kernel
/// of Fedora only takes its place then, and leaving that one out would change nothing.
#[test]
fn the_default_place_says_that_it_lacks_the_kernel_and_not_that_fedora_has_it() {
    let catalogue = catalogue();
    for (card, kernel, [_, signed, _]) in NVIDIA {
        let machine = nvidia(&catalogue, card, &[kernel, signed, SIGNED_KEY]);
        let plan = plan(&catalogue, &machine, &[DEFAULT]);
        assert_eq!(kernels_to_run(&plan), [FEDORA, EAC]);
        let mut excluded = plan.excluded.iter();
        let default = excluded.find(|e| e.modification.id == DEFAULT).unwrap();
        let ExcludedReason::NoAlternativePrerequisite { candidates } = &default.reason else {
            panic!("{:?}", default.reason);
        };
        assert!(candidates.contains(&kernel.into()));
        assert_eq!(default.other_reasons, []);
    }
}

/// Without "Performance", the kernel cannot come, so the driver in place has no reason to go.
#[test]
fn refusing_performance_leaves_the_driver_in_place() {
    let catalogue = catalogue();
    for (card, kernel, [driver, signed, _]) in NVIDIA {
        for there in [&[signed, SIGNED_KEY][..], &[signed, SIGNED_KEY, driver]] {
            let machine = nvidia(&catalogue, card, there);
            let mut analysis = analyse(&machine).unwrap();
            analysis.check_states(&machine, &catalogue);
            let choices = Choices {
                added: vec![kernel.into()],
                refused: vec![driver.into()],
            };
            let plan = compute_plan(&catalogue, &analysis, &choices).unwrap();
            assert!(plan.retained.iter().any(|r| r.modification.id == signed));
            assert_eq!(all_to_run(&plan), [EAC]);
        }
    }
}

/// The choice of the kernel of Fedora, kept from before, never makes another choice impossible.
#[test]
fn the_kept_kernel_of_fedora_goes_with_every_other_choice() {
    let catalogue = catalogue();
    let mut machines = vec![without_nvidia(WITHOUT_NVIDIA[0].0, V3_FLAGS)];
    for (card, kernel, [driver, signed, _]) in NVIDIA {
        machines.push(nvidia(&catalogue, card, &[driver, kernel, FEDORA]));
        machines.push(nvidia(&catalogue, card, &[signed, SIGNED_KEY, FEDORA]));
    }
    for machine in &machines {
        let mut analysis = analyse(machine).unwrap();
        analysis.check_states(machine, &catalogue);
        for m in &catalogue.modifications {
            for is_added in [true, false] {
                let (mut added, mut refused) = (Vec::new(), Vec::new());
                let ids = if is_added { &mut added } else { &mut refused };
                ids.push(m.id.clone());
                let choices = Choices { added, refused };
                let is_possible = compute_plan(&catalogue, &analysis, &choices).is_ok();
                let kept = with_fedora_kept(&catalogue, &analysis, choices);
                let with_it = compute_plan(&catalogue, &analysis, &kept);
                assert_eq!(with_it.is_ok(), is_possible, "{kept:?}: {with_it:?}");
            }
        }
    }
}

/// Secure Boot was turned on after "Performance" and this kernel: one key signs both.
#[test]
fn a_kernel_next_to_performance_is_signed_once_the_key_is_confirmed() {
    let catalogue = catalogue();
    for (card, kernel, [driver, _, cuda]) in NVIDIA {
        let with = |other| nvidia(&catalogue, card, &[driver, cuda, kernel, other]);
        let machine = with(DEFAULT).command(DRIVER_SIGNATURE_CHECK, 1, "");
        let told = plan(&catalogue, &machine, &[]);
        // The protected games refuse this driver.
        assert_eq!(all_to_run(&told), [FEDORA]);
        let sign = WayOut::SignKernels {
            add: vec![KEY.into()],
        };
        let mut warnings = told.warnings.iter();
        assert!(
            warnings
                .any(|w| matches!(w, Warning::RefusedKernels { ways, .. } if ways.contains(&sign))),
            "{:?}",
            told.warnings
        );
        let first = plan(&catalogue, &machine, &[KEY]);
        assert_eq!(all_to_run(&first), [KEY, FEDORA]);
        assert_eq!(refusals(&catalogue, &machine, &first.ids_to_run()), []);

        let boot = ["vmlinuz-7.4.0-1.cachyos1.fc45.x86_64"];
        let after = confirmed(&catalogue, with(FEDORA)).dir("/boot", &boot);
        let second = plan(&catalogue, &after, &[]);
        assert_eq!(all_to_run(&second), [LOCAL_SIGNING, DEFAULT]);
        assert_eq!(second.warnings, [way_back(card)]);
        assert_eq!(refusals(&catalogue, &after, &second.ids_to_run()), []);
    }
}

/// Under a CachyOS kernel, a driver signed by a key that only the firmware has is refused, but the
/// kernel of Fedora takes it: if this one may start next, missing the MOK screen would lose it.
#[test]
fn a_driver_that_another_kernel_accepts_waits_for_the_key() {
    let catalogue = catalogue();
    for (card, _, [driver, ..]) in NVIDIA {
        for (elsewhere, first) in [
            (0, &[KEY][..]),
            (10, &[KEY]),
            (126, &[KEY]),
            (1, &[KEY, driver]),
        ] {
            let machine = nvidia(&catalogue, card, &["terra", RPM_FUSION])
                .command(DRIVER_SIGNATURE_CHECK, 1, "")
                .command(DRIVER_ELSEWHERE_CHECK, elsewhere, "");
            let plan = plan(&catalogue, &machine, &[driver, KEY]);
            let mut ids = to_run(&plan);
            ids.retain(|id| !id.starts_with("cuda"));
            assert_eq!(ids, first, "{elsewhere}");
            let is_accepted = refusals(&catalogue, &machine, &[KEY, driver]).is_empty();
            assert_eq!(is_accepted, elsewhere == 1, "{elsewhere}");
        }
    }
}

/// Secure Boot is turned back on: what the enrolled local key signed stays. Another driver makes
/// way for "Protected Games", which is only for the kernel of Fedora.
#[test]
fn turning_secure_boot_on_keeps_what_the_local_key_signed() {
    let catalogue = catalogue();
    let boot = ["vmlinuz-7.4.0-1.cachyos1.fc45.x86_64"];
    for (card, kernel, [driver, signed, cuda]) in NVIDIA {
        let signer = &catalogue.modifications.iter().find(|m| m.id == driver);
        let signer = signer.unwrap().check_signer.clone().unwrap();
        let prepared = |code: i32| {
            let there = [driver, cuda, kernel, DEFAULT, LOCAL_SIGNING];
            let machine = confirmed(&catalogue, nvidia(&catalogue, card, &there))
                .dir("/boot", &boot)
                .command(&signer, code, "")
                .secure_boot(false, Some(&enrolled_local_key()));
            let mut analysis = analyse(&machine).unwrap();
            analysis.check_states(&machine, &catalogue);
            let choices = Choices::default();
            let plan = compute_plan(&catalogue, &analysis, &choices).unwrap();
            let first = precautions(&catalogue, &analysis, &choices, &plan).unwrap();
            let ids = first.plan.ids_to_run().into_iter().map(str::to_owned);
            let on = plan.secure_boot.as_ref().unwrap().on.clone();
            (ids.collect::<Vec<_>>(), on)
        };
        let (ids, on) = prepared(0);
        assert_eq!(ids, [""; 0]);
        assert!(on.contains(&SecureBootEffect::CachyosSigned));
        assert!(on.contains(&SecureBootEffect::PerformanceDriver));
        let (ids, _) = prepared(1);
        for id in [signed, FEDORA] {
            assert!(ids.contains(&id.into()), "{id}: {ids:?}");
        }
    }
}

// ─────────────────────────── To the protected games ───────────────────────────

/// A driver that works is not replaced before the key of the next one is confirmed: the MOK screen
/// can be missed. One that Secure Boot refuses for certain has nothing to lose.
#[test]
fn a_driver_that_works_waits_for_the_key_of_the_protected_games() {
    let catalogue = catalogue();
    for (card, [driver, signed, _]) in SERIES {
        for kept in [driver, RPM_FUSION] {
            let there = || nvidia(&catalogue, card, &["terra", kept]);
            let first = plan(&catalogue, &there(), &[signed]);
            assert_eq!(to_run(&first), [SIGNED_KEY], "{kept}");
            let told = Warning::LocalKeyFirst {
                key: SIGNED_KEY.into(),
                waiting: vec![signed.into(), EAC.into()],
                kept: vec![kept.into()],
                // No key that could have signed it is there. Of the other one, nothing tells.
                refused_driver: (kept == driver).then(|| kept.into()),
                starts_on: Some(StartingKernel::Fedora),
            };
            assert!(first.warnings.contains(&told), "{:?}", first.warnings);
            let mut excluded = first.excluded.iter();
            let excluded = excluded.find(|e| e.modification.id == signed).unwrap();
            let key = SIGNED_KEY.into();
            assert_eq!(excluded.reason, ExcludedReason::AwaitingLocalKey { key });

            let confirmed = there().command(&check(&catalogue, SIGNED_KEY), 0, "");
            let second = plan(&catalogue, &confirmed, &[signed]);
            assert_eq!(all_to_run(&second), [signed, EAC], "{kept}");
            assert_eq!(waiting(&second), None);

            let refused = there().command(DRIVER_SIGNATURE_CHECK, 1, "");
            let only = plan(&catalogue, &refused, &[signed]);
            assert_eq!(all_to_run(&only), [SIGNED_KEY, signed, EAC], "{kept}");
            assert_eq!(waiting(&only), None);
        }
    }
}

/// Whether it was signed or not: its new module is, by the local key alone, once it is accepted. So
/// its update comes with the next pass, and nothing asks for the key by itself.
#[test]
fn the_update_of_performance_waits_for_the_local_key() {
    let catalogue = catalogue();
    for (card, [driver, _, _]) in SERIES {
        let modification = catalogue.modifications.iter().find(|m| m.id == driver);
        let in_place = modification.unwrap().check_in_place.clone().unwrap();
        let machine = nvidia(&catalogue, card, &["terra", driver])
            .command(&check(&catalogue, driver), 1, "")
            .command(&in_place, 0, "")
            .command(DRIVER_SIGNATURE_CHECK, 126, "");
        let alone = plan(&catalogue, &machine, &[]);
        assert!(!to_run(&alone).contains(&KEY.into()));
        assert!(!to_run(&alone).contains(&driver.into()));

        let with_key = plan(&catalogue, &machine, &[KEY]);
        let ids = to_run(&with_key);
        assert!(ids.contains(&KEY.into()) && !ids.contains(&driver.into()));
        let (later, kept) = waiting(&with_key).unwrap();
        assert!(later.contains(&driver.into()), "{later:?}");
        assert_eq!(kept, [driver]);
        let found = refusals(&catalogue, &machine, &with_key.ids_to_run());
        assert_eq!(found, []);

        let confirmed = confirmed(&catalogue, machine);
        let second = plan(&catalogue, &confirmed, &[]);
        assert!(to_run(&second).contains(&driver.into()));
        let found = refusals(&catalogue, &confirmed, &second.ids_to_run());
        assert_eq!(found, []);
    }
}

/// "Performance" is there and works, but is not whole, and an unknown key is enrolled: the user already
/// chose this driver, so the plan completes it without being asked again. Only root knows this key, and
/// the first pass has it look: if it is the one of this computer, no screen asks for anything.
#[test]
fn performance_is_completed_with_the_key_that_only_root_knows() {
    let catalogue = catalogue();
    for (card, [driver, _, cuda]) in SERIES {
        let modification = catalogue.modifications.iter().find(|m| m.id == driver);
        let in_place = modification.unwrap().check_in_place.clone().unwrap();
        let there = |machine: FakeMachine| {
            machine
                .command(&check(&catalogue, driver), 1, "")
                .command(&in_place, 0, "")
                .command(DRIVER_SIGNATURE_CHECK, 0, "")
                .secure_boot(true, Some(&enrolled_local_key()))
        };
        let unverified = there(nvidia(&catalogue, card, &["terra", driver]));
        // `akmods` has made another key since then.
        let replaced = there(nvidia(&catalogue, card, &["terra", driver]))
            .bytes(LOCAL_KEY, b"the one that akmods made since then")
            .bytes(FORMER_LOCAL_KEY, LOCAL_CERTIFICATE)
            .command(LOCAL_KEY_CHECK, 1, "");
        for machine in [&unverified, &replaced] {
            let first = plan(&catalogue, machine, &[]);
            assert_eq!(to_run(&first), [KEY]);
            // CUDA only comes once its driver is whole.
            let (later, kept) = waiting(&first).unwrap();
            assert_eq!(
                (later, kept),
                (vec![driver.into(), cuda.into()], vec![driver.into()])
            );
            assert_eq!(refusals(&catalogue, machine, &first.ids_to_run()), []);
        }
        let confirmed = confirmed(&catalogue, unverified);
        let second = plan(&catalogue, &confirmed, &[]);
        assert_eq!(to_run(&second), [driver, cuda]);
        assert_eq!(refusals(&catalogue, &confirmed, &second.ids_to_run()), []);
    }
}

/// The user can keep this key out: the driver then stays as it is.
#[test]
fn refusing_the_local_key_leaves_performance_as_it_is() {
    let catalogue = catalogue();
    let driver = "nvidia-driver";
    let modification = catalogue.modifications.iter().find(|m| m.id == driver);
    let in_place = modification.unwrap().check_in_place.clone().unwrap();
    let machine = nvidia(&catalogue, RTX_5090, &["terra"])
        .command(&in_place, 0, "")
        .command(DRIVER_SIGNATURE_CHECK, 0, "")
        .secure_boot(true, Some(&enrolled_local_key()));
    let mut analysis = analyse(&machine).unwrap();
    analysis.check_states(&machine, &catalogue);
    let choices = Choices {
        added: Vec::new(),
        refused: vec![KEY.into()],
    };
    let plan = compute_plan(&catalogue, &analysis, &choices).unwrap();
    assert_eq!(to_run(&plan), [""; 0]);
}

/// It only needs the driver that is there, which works, and which the plan leaves as it is.
#[test]
fn cuda_next_to_performance_does_not_ask_for_a_key() {
    let catalogue = catalogue();
    for (card, [driver, _, cuda]) in SERIES {
        // The personal key signs it.
        let machine = with_former_key(nvidia(&catalogue, card, &["terra", driver]), 1);
        let machine = machine.command(DRIVER_SIGNATURE_CHECK, 0, "");
        let plan = plan(&catalogue, &machine, &[cuda]);
        let ids = to_run(&plan);
        assert!(!ids.contains(&KEY.into()), "{ids:?}");
        assert!(ids.contains(&cuda.into()), "{ids:?}");
    }
}

/// The error names what the user typed, not the drivers that it brings.
#[test]
fn two_choices_that_bring_two_drivers_are_named_as_the_user_typed_them() {
    let catalogue = catalogue();
    let cards = [RTX_5090, GTX_1070].map(|card| ("0x10de", card, "0x030000"));
    let machine = nvidia(&catalogue, RTX_5090, &["terra"]).pci(&cards);
    let mut analysis = analyse(&machine).unwrap();
    analysis.check_states(&machine, &catalogue);
    let choices = Choices {
        added: vec!["cuda".into(), "cuda-580xx".into()],
        refused: Vec::new(),
    };
    let error = compute_plan(&catalogue, &analysis, &choices).unwrap_err();
    let ChoiceError::Incompatible { choices, .. } = &error else {
        panic!("{error:?}");
    };
    assert_eq!(choices, &["cuda", "cuda-580xx"]);
}
