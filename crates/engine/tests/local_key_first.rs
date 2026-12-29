//! A driver that works is only replaced by one that the local key signs once this key is
//! enrolled: the plan of the real catalogue then takes two passes, and only then.

mod fake_machine;

use fake_machine::{
    FakeMachine, LOCAL_CERTIFICATE, LOCAL_KEY_CHECK, enrolled_local_key, unknown_mok,
};
use pixodrome_engine::{
    Catalogue, Choices, DRIVER_MODULE_CHECK, DRIVER_MODULE_KERNELS, DRIVER_SIGNATURE_CHECK,
    EXPECTED_RESTART, ExcludedReason, FORMER_LOCAL_KEY, LOCAL_KEY, LeftInPlaceReason,
    LeftoverOutcome, LocalKey, Objection, Plan, Warning, WayOut, analyse, compute_plan,
    load_catalogue, objections,
};

const RTX_5090: &str = "0x2b85";
const GTX_1070: &str = "0x1b81";
const KEY: &str = "secure-boot-mok";
const SIGNED_KEY: &str = "universal-blue-key";
const RPM_FUSION: &str = "nvidia-rpmfusion";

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
        (
            vec![KEY.to_owned()],
            vec![local_key_first(&[driver, cuda], kept)],
        )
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
    let to_delete = enrolled().local_key();
    for (machine, expected) in [
        (replaced, LocalKey::Replaced),
        (to_delete, LocalKey::Enrolled),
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
            let keys = if refused == signed {
                &[SIGNED_KEY][..]
            } else {
                &[]
            };
            let told = Warning::NvidiaKeyMissing {
                driver: refused.into(),
                keys: keys.iter().map(|id| id.to_string()).collect(),
                planned_key: Some(KEY.into()),
                replaced_by: Some(driver.into()),
                ways: vec![WayOut::TurnSecureBootOff],
            };
            assert!(plan.warnings.contains(&told), "{:?}", plan.warnings);
            let mut warnings = plan.warnings.iter();
            assert!(!warnings.any(|w| matches!(w, Warning::LocalKeyFirst { .. })));
        }
    }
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
