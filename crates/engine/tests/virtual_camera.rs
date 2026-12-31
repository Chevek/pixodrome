//! The virtual camera of OBS Studio in the plan of the real catalogue: when it comes with OBS
//! Studio, why it does not come yet, and when it is lost.

mod fake_machine;

use fake_machine::{FakeMachine, enrolled_local_key, unknown_mok};
use pixodrome_engine::{
    Analysis, Catalogue, Choices, Detection, EXPECTED_RESTART, ExcludedReason, Machine, Objection,
    Plan, RetainedReason, SoftwareLoss, StartingKernel, State, Warning, analyse, analyse_as_root,
    compute_plan, load_catalogue, lost_with_secure_boot, objections,
};

const CAMERA: &str = "obs-virtual-camera";
const OBS: &str = "obs-studio";
const KEY: &str = "secure-boot-mok";
const KEY_REMOVAL: &str = "akmods-key-removal";
const FEDORA: &str = "kernel-fedora-default";
const LTO: &str = "kernel-cachyos-lto";
const LOCAL_SIGNING: &str = "kernel-cachyos-local-signing";
const CACHYOS_DEFAULT: &str = "kernel-cachyos-default";

const RADEON: (&str, &str) = ("0x1002", "0x744c");
const RTX_5090: (&str, &str) = ("0x10de", "0x2b85");
const GTX_1070: (&str, &str) = ("0x10de", "0x1b81");

fn catalogue() -> Catalogue {
    load_catalogue(include_str!("../../../modifications.toml")).unwrap()
}

/// With Secure Boot off, a recent processor, and nothing applied.
fn machine((vendor, card): (&str, &str)) -> FakeMachine {
    let flags =
        "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma movbe xsave";
    FakeMachine::fedora("45", "GNOME")
        .pci(&[(vendor, card, "0x030000")])
        .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
        .secure_boot(false, None)
        .other_commands(1)
}

fn analysis(machine: &FakeMachine, catalogue: &Catalogue) -> Analysis {
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, catalogue);
    analysis
}

fn choices(added: &[&str], refused: &[&str]) -> Choices {
    let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    Choices {
        added: owned(added),
        refused: owned(refused),
    }
}

fn plan<'a>(catalogue: &'a Catalogue, machine: &FakeMachine, choices: &Choices) -> Plan<'a> {
    compute_plan(catalogue, &analysis(machine, catalogue), choices).unwrap()
}

fn retained<'p>(plan: &'p Plan, id: &str) -> Option<&'p RetainedReason> {
    let mut retained = plan.retained.iter();
    retained
        .find(|r| r.modification.id == id)
        .map(|r| &r.reason)
}

fn reasons(plan: &Plan, id: &str) -> Vec<ExcludedReason> {
    let excluded = plan.excluded.iter().find(|e| e.modification.id == id);
    excluded.map_or_else(Vec::new, |e| {
        let main = std::iter::once(&e.reason);
        main.chain(&e.other_reasons).cloned().collect()
    })
}

/// The same machine, where these are already applied.
fn having(catalogue: &Catalogue, machine: FakeMachine, applied: &[&str]) -> FakeMachine {
    applied.iter().fold(machine, |machine, id| {
        let mut modifications = catalogue.modifications.iter();
        let modification = modifications.find(|m| m.id == *id).unwrap();
        let machine = machine.command(modification.check.as_ref().unwrap(), 0, "");
        match &modification.check_parts {
            Some(parts) => machine.command(parts, 0, ""),
            None => machine,
        }
    })
}

/// Secure Boot accepts the local key.
fn with_local_key(machine: FakeMachine, secure_boot: bool) -> FakeMachine {
    let list = enrolled_local_key();
    let machine = machine.secure_boot(secure_boot, Some(&list)).local_key();
    // Which only root can run.
    let catalogue = catalogue();
    let key = catalogue.modifications.iter().find(|m| m.id == KEY);
    machine.command(key.unwrap().check.as_ref().unwrap(), 0, "")
}

/// A kernel of CachyOS starts by default, which the local key signed if it is there.
fn with_cachyos(catalogue: &Catalogue, machine: FakeMachine, applied: &[&str]) -> FakeMachine {
    let cachyos = [LTO, LOCAL_SIGNING, CACHYOS_DEFAULT];
    having(catalogue, machine, &[&cachyos, applied].concat())
        .dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64"])
}

/// It is installed, but `pixodrome-camera missing` says that this is not there, as another kernel or
/// another key came since.
fn lacking(machine: FakeMachine, missing: &str) -> FakeMachine {
    let camera = "/usr/libexec/pixodrome/pixodrome-camera";
    machine
        .printing_command(&format!("\n{camera} missing\n"), missing)
        .command(&format!("\n{camera} lost\n"), 0, "")
}

fn is_excluded(plan: &Plan, id: &str) -> bool {
    plan.excluded.iter().any(|e| e.modification.id == id)
}

#[test]
fn comes_with_obs_studio_unless_the_user_refuses_it() {
    let catalogue = catalogue();
    let machine = machine(RADEON);

    let with_obs = plan(&catalogue, &machine, &choices(&[OBS], &[]));
    let software = OBS.to_owned();
    assert_eq!(
        retained(&with_obs, CAMERA),
        Some(&RetainedReason::SelectedWith { software })
    );
    let ids = with_obs.ids_to_run();
    let place = |wanted| ids.iter().position(|id| *id == wanted);
    assert!(place(OBS) < place(CAMERA));

    let refused = plan(&catalogue, &machine, &choices(&[OBS], &[CAMERA]));
    assert_eq!(retained(&refused, CAMERA), None);
    assert_eq!(retained(&refused, OBS), Some(&RetainedReason::Chosen));

    // Without OBS Studio, the plan does not even name it.
    let without = plan(&catalogue, &machine, &choices(&[], &[]));
    assert_eq!(retained(&without, CAMERA), None);
    assert!(!is_excluded(&without, CAMERA));
}

/// Whatever the driver, as long as its module is built here.
#[test]
fn comes_next_to_every_driver_but_protected_games_without_secure_boot() {
    let catalogue = catalogue();
    for (card, applied, added) in [
        (RADEON, &[][..], &[][..]),
        (RTX_5090, &[], &[]),
        (RTX_5090, &["nvidia-driver"], &[]),
        (GTX_1070, &[], &["nvidia-driver-580xx"]),
    ] {
        let machine = having(&catalogue, machine(card), applied);
        let plan = plan(
            &catalogue,
            &machine,
            &choices(&[&[OBS], added].concat(), &[]),
        );
        assert!(plan.ids_to_run().contains(&CAMERA), "{card:?} {applied:?}");
    }
}

/// OBS Studio comes all the same.
#[test]
fn says_why_it_does_not_come_yet() {
    let catalogue = catalogue();
    let secure_boot = || {
        vec![ExcludedReason::RuledOut {
            detections: vec![Detection::SecureBoot],
            lifted_by: None,
        }]
    };
    let incompatible = |id: &str| {
        vec![ExcludedReason::Incompatible {
            with: vec![id.into()],
        }]
    };
    for (name, machine, added, expected) in [
        (
            "Secure Boot",
            machine(RADEON).secure_boot(true, None),
            &[][..],
            secure_boot(),
        ),
        (
            "Secure Boot and an unknown key",
            machine(RADEON).secure_boot(true, Some(&unknown_mok())),
            &[],
            secure_boot(),
        ),
        (
            "Setup Mode",
            machine(RADEON).setup_mode(None),
            &[],
            secure_boot(),
        ),
        (
            "the local key, that the next start removes",
            with_local_key(machine(RADEON), true).local_key_to_delete(false),
            &[],
            secure_boot(),
        ),
        (
            "a list of keys that cannot be read",
            machine(RADEON)
                .secure_boot(true, None)
                .unreadable_dir("/sys/firmware/efi/efivars", std::io::ErrorKind::Other),
            &[],
            vec![ExcludedReason::Undetermined {
                detections: vec![Detection::SecureBoot],
            }],
        ),
        (
            "an unknown state of Secure Boot",
            machine(RADEON).unreadable_dir("/sys/firmware/efi", std::io::ErrorKind::Other),
            &[],
            vec![ExcludedReason::Undetermined {
                detections: vec![Detection::SecureBoot],
            }],
        ),
        (
            "Protected Games asked for",
            machine(RTX_5090),
            &["nvidia-signed"],
            incompatible("nvidia-signed"),
        ),
        (
            "Protected Games in place",
            having(
                &catalogue,
                machine(GTX_1070),
                &["nvidia-signed-580xx", "universal-blue-key"],
            ),
            &[],
            incompatible("nvidia-signed-580xx"),
        ),
        // The plan cannot retain this driver, which stays.
        (
            "Protected Games in place, and an unknown key",
            having(
                &catalogue,
                machine(RTX_5090).secure_boot(false, Some(&unknown_mok())),
                &["nvidia-signed"],
            ),
            &[],
            incompatible("nvidia-signed"),
        ),
    ] {
        let plan_of = |added: &[&str]| plan(&catalogue, &machine, &choices(added, &[]));
        let plan = plan_of(&[&[OBS], added].concat());
        assert_eq!(reasons(&plan, CAMERA), expected, "{name}");
        assert_eq!(
            retained(&plan, OBS),
            Some(&RetainedReason::Chosen),
            "{name}"
        );
        // Asked for by its name too: no error.
        let also = plan_of(&[&[OBS, CAMERA], added].concat());
        assert_eq!(reasons(&also, CAMERA), expected, "{name}");
    }
}

/// Signed by the key that Secure Boot already accepts, whether it is on or not.
#[test]
fn comes_with_the_local_key_that_is_enrolled() {
    let catalogue = catalogue();
    for (card, driver) in [(RADEON, &[][..]), (RTX_5090, &["nvidia-driver"])] {
        for secure_boot in [true, false] {
            let machine = with_local_key(machine(card), secure_boot);
            let machine = having(&catalogue, machine, &[&["terra", OBS], driver].concat());
            let plan = plan(&catalogue, &machine, &choices(&[OBS], &[]));
            assert!(plan.ids_to_run().contains(&CAMERA), "{card:?}");
            // Root agrees.
            assert_eq!(refusals(&catalogue, &machine, &[CAMERA]), []);
        }
    }
}

/// Nothing asks for the key for the camera alone, even if the user adds the camera by its name.
#[test]
fn never_asks_for_the_local_key() {
    let catalogue = catalogue();
    for machine in [
        machine(RADEON).secure_boot(true, None),
        machine(RADEON).setup_mode(None),
        machine(RADEON).secure_boot(false, None),
    ] {
        let plan = plan(&catalogue, &machine, &choices(&[OBS, CAMERA], &[]));
        assert!(!plan.ids_to_run().contains(&KEY));
        assert!(!is_excluded(&plan, KEY) || retained(&plan, KEY).is_none());
        let is_about_key = |w: &Warning| matches!(w, Warning::LocalKeyFirst { .. });
        assert!(!plan.warnings.iter().any(is_about_key));
    }
}

fn key_first(plan: &Plan) -> Option<(Vec<String>, Vec<String>)> {
    plan.warnings.iter().find_map(|warning| match warning {
        Warning::LocalKeyFirst {
            key, waiting, kept, ..
        } => {
            assert_eq!(key, KEY);
            Some((waiting.clone(), kept.clone()))
        }
        _ => None,
    })
}

fn owned(ids: &[&str]) -> Vec<String> {
    ids.iter().map(|id| id.to_string()).collect()
}

/// The first driver of this card has nothing to lose: it comes with its key. The camera is only
/// built once this key is confirmed.
#[test]
fn waits_for_the_key_of_the_same_plan() {
    let catalogue = catalogue();
    let machine = having(
        &catalogue,
        machine(RTX_5090).secure_boot(true, None),
        &["terra"],
    );
    let added = choices(&[OBS, "nvidia-driver"], &[]);
    let first = plan(&catalogue, &machine, &added);
    let key = KEY.to_owned();
    assert_eq!(
        reasons(&first, CAMERA),
        [ExcludedReason::AwaitingLocalKey { key }]
    );
    let ids = first.ids_to_run();
    assert!(ids.contains(&KEY) && ids.contains(&"nvidia-driver") && ids.contains(&OBS));
    assert_eq!(key_first(&first), Some((owned(&[CAMERA]), Vec::new())));
    let starts_on = first.warnings.iter().find_map(|warning| match warning {
        Warning::LocalKeyFirst { starts_on, .. } => Some(*starts_on),
        _ => None,
    });
    assert_eq!(starts_on, Some(Some(StartingKernel::Fedora)));

    // Whatever the interface asks for.
    let listed = [&ids[..], &[CAMERA]].concat();
    let id = CAMERA.to_owned();
    assert_eq!(
        refusals(&catalogue, &machine, &listed),
        [Objection::AwaitingLocalKey { id: id.clone() }]
    );
    // The request of an earlier application waits for the MOK screen.
    let expected = format!(r#"{{ "modifications": ["{KEY}"] }}"#);
    let asked = having(&catalogue, machine, &[OBS]).file(EXPECTED_RESTART, &expected);
    assert_eq!(
        refusals(&catalogue, &asked, &[CAMERA]),
        [Objection::AwaitingLocalKey { id }]
    );

    // Once the user confirmed it.
    let confirmed = with_local_key(having(&catalogue, asked, &["nvidia-driver"]), true)
        .file(EXPECTED_RESTART, "");
    let next = plan(&catalogue, &confirmed, &added);
    assert_eq!(
        next.ids_to_run().iter().filter(|id| **id == CAMERA).count(),
        1
    );
    assert_eq!(key_first(&next), None);
}

/// The driver "Protected Games" stays until this key is confirmed, and would take the camera away: root
/// refuses both together, whatever kernel starts.
#[test]
fn waits_for_the_driver_that_it_cannot_be_with_to_leave() {
    let catalogue = catalogue();
    let applied = [
        "terra",
        "nvidia-signed",
        "universal-blue-key",
        CACHYOS_DEFAULT,
    ];
    let machine = having(
        &catalogue,
        machine(RTX_5090).secure_boot(true, None),
        &applied,
    );
    let plan = plan(&catalogue, &machine, &choices(&[OBS, "nvidia-driver"], &[]));
    let (waiting, kept) = key_first(&plan).unwrap();
    assert!(waiting.contains(&"nvidia-driver".into()) && waiting.contains(&CAMERA.into()));
    assert!(kept.contains(&"nvidia-signed".into()));
    assert_eq!(refusals(&catalogue, &machine, &plan.ids_to_run()), []);
}

/// The key that this driver needs did not come: it is still to do, whatever waits for it.
#[test]
fn hides_nothing_of_a_driver_without_its_key() {
    let catalogue = catalogue();
    let expected = format!(r#"{{ "modifications": ["nvidia-driver"], "unfinished": ["{KEY}"] }}"#);
    let machine = having(
        &catalogue,
        machine(RTX_5090).secure_boot(true, None),
        &["terra", "nvidia-driver"],
    );
    let machine = machine.file(EXPECTED_RESTART, &expected);
    let plan = plan(&catalogue, &machine, &choices(&[OBS, "nvidia-driver"], &[]));
    let unfinished = plan.warnings.iter().find_map(|warning| match warning {
        Warning::RestartExpected(expected) => Some(expected.unfinished.clone()),
        _ => None,
    });
    assert_eq!(unfinished, Some(owned(&[KEY])));
}

/// What waits already does with what the kernel brings.
#[test]
fn waits_with_the_kernel_of_cachyos() {
    let catalogue = catalogue();
    let machine = machine(RADEON).secure_boot(true, None);
    let plan = plan(&catalogue, &machine, &choices(&[OBS, LTO], &[]));
    let (waiting, _) = key_first(&plan).unwrap();
    assert!(waiting.contains(&LTO.into()) && waiting.contains(&CAMERA.into()));
    assert!(!plan.ids_to_run().contains(&CAMERA));
}

/// Its own module serves, with Secure Boot or not. How it is brought: `tests/camera.sh`.
#[test]
fn comes_with_the_kernel_of_cachyos() {
    let catalogue = catalogue();
    let asked = plan(&catalogue, &machine(RADEON), &choices(&[OBS, LTO], &[]));
    assert!(asked.ids_to_run().contains(&CAMERA));
    for secure_boot in [true, false] {
        let machine = with_local_key(machine(RADEON), secure_boot);
        let machine = with_cachyos(&catalogue, machine, &["terra", OBS]);
        let plan = plan(&catalogue, &machine, &choices(&[OBS], &[]));
        assert!(plan.ids_to_run().contains(&CAMERA), "{secure_boot}");
        assert_eq!(refusals(&catalogue, &machine, &[CAMERA]), []);
    }
    // Without the local key, but with Secure Boot off.
    let machine = with_cachyos(&catalogue, machine(RADEON), &["terra"]);
    let plan = plan(&catalogue, &machine, &choices(&[OBS], &[]));
    assert!(plan.ids_to_run().contains(&CAMERA));
}

/// Another kernel starts by default, or the local key came since: nobody has to ask for it again.
#[test]
fn comes_back_once_its_module_is_missing() {
    let catalogue = catalogue();
    let applied = ["terra", OBS, CAMERA];
    let from_cachyos = having(
        &catalogue,
        machine(RADEON),
        &[&applied[..], &[FEDORA]].concat(),
    );
    let to_cachyos = with_cachyos(&catalogue, machine(RADEON), &applied);
    let with_key = having(&catalogue, with_local_key(machine(RADEON), true), &applied);
    for (machine, missing) in [
        (
            from_cachyos,
            "module for the kernel 7.3.11-300.fc45.x86_64\n",
        ),
        (to_cachyos, "loading at each startup\n"),
        (
            with_key,
            "signature of its module for the kernel 7.3.11-300.fc45.x86_64\n",
        ),
    ] {
        let there = plan(&catalogue, &machine, &choices(&[], &[]));
        assert_eq!(reasons(&there, CAMERA), [ExcludedReason::NotSelected]);

        let machine = lacking(machine, missing);
        let back = plan(&catalogue, &machine, &choices(&[], &[]));
        assert_eq!(
            retained(&back, CAMERA),
            Some(&RetainedReason::AlreadyApplied),
            "{missing}"
        );
        assert!(back.ids_to_run().contains(&CAMERA));
        assert!(!back.ids_to_run().contains(&OBS));
        assert_eq!(refusals(&catalogue, &machine, &back.ids_to_run()), []);

        let refused = plan(&catalogue, &machine, &choices(&[], &[CAMERA]));
        assert_eq!(retained(&refused, CAMERA), None);

        // Its build failed for this kernel, or Pixodrome never installed it: the user asks for it.
        machine.change_command("\n/usr/libexec/pixodrome/pixodrome-camera lost\n", 1, "");
        let stays = plan(&catalogue, &machine, &choices(&[], &[]));
        assert_eq!(reasons(&stays, CAMERA), [ExcludedReason::NotSelected]);
        let asked = plan(&catalogue, &machine, &choices(&[CAMERA], &[]));
        assert!(asked.ids_to_run().contains(&CAMERA), "{missing}");
    }
    // Not where Secure Boot would refuse it.
    let refused = having(
        &catalogue,
        machine(RADEON).secure_boot(true, None),
        &applied,
    );
    let refused = plan(
        &catalogue,
        &lacking(refused, "signature of its module\n"),
        &choices(&[], &[]),
    );
    assert!(matches!(
        reasons(&refused, CAMERA)[..],
        [ExcludedReason::RuledOut { .. }]
    ));
}

/// The user can then add it, or uninstall it alone.
#[test]
fn is_named_once_obs_studio_or_itself_is_installed() {
    let catalogue = catalogue();
    let with_obs = having(&catalogue, machine(RADEON), &[OBS]);
    let alone = plan(&catalogue, &with_obs, &choices(&[], &[]));
    assert_eq!(reasons(&alone, CAMERA), [ExcludedReason::NotSelected]);
    let added = plan(&catalogue, &with_obs, &choices(&[CAMERA], &[]));
    assert_eq!(retained(&added, CAMERA), Some(&RetainedReason::Chosen));
    assert!(added.ids_to_run().contains(&CAMERA));
    assert!(!added.ids_to_run().contains(&OBS));

    // Even where it could not come any more.
    for secure_boot in [false, true] {
        let machine = machine(RADEON).secure_boot(secure_boot, None);
        let machine = having(&catalogue, machine, &[CAMERA]);
        let plan = plan(&catalogue, &machine, &choices(&[], &[]));
        let excluded = plan.excluded.iter();
        let mut camera = excluded.filter(|e| e.modification.id == CAMERA);
        assert_eq!(camera.next().unwrap().state, Some(State::Done));
    }
}

/// Those about the camera, whatever else the plan has to say.
fn warnings(plan: &Plan) -> Vec<Warning> {
    let about = |w: &&Warning| match w {
        Warning::SoftwareLost { .. } => true,
        Warning::AppliedIncompatible { applied: id, .. } | Warning::AppliedRefused { id } => {
            id == CAMERA
        }
        _ => false,
    };
    plan.warnings.iter().filter(about).cloned().collect()
}

fn lost(cause: SoftwareLoss) -> Vec<Warning> {
    let id = CAMERA.into();
    vec![Warning::SoftwareLost { id, cause }]
}

#[test]
fn says_that_protected_games_takes_it_away() {
    let catalogue = catalogue();
    let applied = [OBS, CAMERA, "nvidia-driver"];
    let there = || having(&catalogue, machine(RTX_5090), &applied);
    let plan_with = |added: &[&str], refused: &[&str]| {
        let plan = plan(&catalogue, &there(), &choices(added, refused));
        warnings(&plan)
    };
    let by = "nvidia-signed".to_owned();
    let expected = lost(SoftwareLoss::RemovedBy { by });
    assert_eq!(plan_with(&["nvidia-signed"], &[]), expected);
    // Refusing it changes nothing: it leaves.
    assert_eq!(plan_with(&["nvidia-signed"], &[CAMERA]), expected);
    assert_eq!(plan_with(&[], &[]), []);
}

#[test]
fn says_that_secure_boot_refuses_it() {
    let catalogue = catalogue();
    let warnings = |machine: FakeMachine| {
        let machine = having(&catalogue, machine, &[OBS, CAMERA]);
        let machine = lacking(machine, "signature of its module\n");
        warnings(&plan(&catalogue, &machine, &choices(&[], &[])))
    };
    let expected = lost(SoftwareLoss::SecureBoot);
    assert_eq!(warnings(machine(RADEON).secure_boot(true, None)), expected);
    assert_eq!(warnings(machine(RADEON).setup_mode(None)), expected);
    assert_eq!(warnings(machine(RADEON)), []);
    // The local key signs it again.
    assert_eq!(warnings(with_local_key(machine(RADEON), true)), []);
    // Nothing is said on a guess.
    let unknown = machine(RADEON).unreadable_dir("/sys/firmware/efi", std::io::ErrorKind::Other);
    assert_eq!(warnings(unknown), []);
}

/// Back to the protected games, on a computer without an NVIDIA card: no driver removes it.
#[test]
fn says_that_it_stops_without_the_local_key() {
    let catalogue = catalogue();
    let expected = lost(SoftwareLoss::KeyRemoved);
    let there = |secure_boot| with_local_key(machine(RADEON), secure_boot);
    for secure_boot in [true, false] {
        let with_fedora = having(&catalogue, there(secure_boot), &[OBS, CAMERA]);
        let with_cachyos = with_cachyos(&catalogue, there(secure_boot), &[OBS, CAMERA]);
        for machine in [with_fedora, with_cachyos] {
            let kept = plan(&catalogue, &machine, &choices(&[], &[]));
            assert_eq!(warnings(&kept), []);
            let removed = plan(&catalogue, &machine, &choices(&[KEY_REMOVAL], &[]));
            assert!(removed.ids_to_run().contains(&KEY_REMOVAL));
            assert_eq!(warnings(&removed), expected, "{secure_boot}");
        }
    }
    // Until the next start removes it.
    let leaving = having(&catalogue, there(true), &[OBS, CAMERA]).local_key_to_delete(false);
    let leaving = plan(&catalogue, &leaving, &choices(&[], &[]));
    assert_eq!(warnings(&leaving), expected);
}

/// To say before the user turns it on.
#[test]
fn is_among_what_secure_boot_would_stop() {
    let catalogue = catalogue();
    let stopped_on = |machine: FakeMachine| {
        let analysis = analysis(&machine, &catalogue);
        let stopped = lost_with_secure_boot(&catalogue, &analysis);
        assert!(stopped.iter().all(|stopped| stopped.is_certain));
        Vec::from_iter(stopped.iter().map(|stopped| stopped.software.id.clone()))
    };
    let stopped = |applied: &[&str]| stopped_on(having(&catalogue, machine(RADEON), applied));
    assert_eq!(stopped(&[OBS, CAMERA]), [CAMERA]);
    assert_eq!(stopped(&[OBS]), [""; 0]);

    // Not once the local key signed it.
    let with_key = || {
        let machine = with_local_key(machine(RADEON), false);
        having(&catalogue, machine, &[OBS, CAMERA])
    };
    assert_eq!(stopped_on(with_key()), [""; 0]);
    let unsigned = lacking(with_key(), "signature of its module\n");
    assert_eq!(stopped_on(unsigned), [CAMERA]);
    // Nor the one of a kernel of CachyOS that Secure Boot lets start.
    let applied = [OBS, CAMERA];
    let with_key = with_local_key(machine(RADEON), false);
    let accepted = with_cachyos(&catalogue, with_key, &applied);
    assert_eq!(stopped_on(accepted), [""; 0]);
    let refused = with_cachyos(&catalogue, machine(RADEON), &applied);
    assert_eq!(stopped_on(refused), [CAMERA]);
}

/// Another key perhaps signed it, or Secure Boot perhaps accepts the local one.
#[test]
fn is_perhaps_stopped_by_secure_boot_as_long_as_a_key_is_unknown() {
    let catalogue = catalogue();
    let unknown = |machine: FakeMachine| machine.secure_boot(false, Some(&unknown_mok()));
    let no_list = std::io::ErrorKind::Other;
    for (name, machine) in [
        ("an unknown key, perhaps this one", unknown(machine(RADEON))),
        (
            "an unknown key, which is another one",
            unknown(machine(RADEON)).local_key(),
        ),
        (
            "a list that cannot be read",
            machine(RADEON).unreadable_dir("/sys/firmware/efi/efivars", no_list),
        ),
    ] {
        let machine = having(&catalogue, machine, &[OBS, CAMERA]);
        let analysis = analysis(&machine, &catalogue);
        let stopped = lost_with_secure_boot(&catalogue, &analysis);
        assert_eq!(stopped.len(), 1, "{name}");
        assert!(!stopped[0].is_certain, "{name}");
    }
}

fn refusals(catalogue: &Catalogue, machine: &FakeMachine, list: &[&str]) -> Vec<Objection> {
    let run = |script: &str, limit| machine.run(script, limit);
    let analysis = analyse_as_root(machine).unwrap();
    objections(list, catalogue, &analysis, &run, &run)
}

/// Whatever the interface asks for.
#[test]
fn root_refuses_it_where_the_plan_does_not_have_it() {
    let catalogue = catalogue();
    let refusals = |machine: FakeMachine, applied: &[&str], list: &[&str]| {
        let machine = having(&catalogue, machine, &[&["terra", OBS], applied].concat());
        refusals(&catalogue, &machine, list)
    };
    let id = CAMERA.to_owned();
    assert_eq!(refusals(machine(RADEON), &[], &[CAMERA]), []);
    let with_secure_boot = machine(RADEON).secure_boot(true, None);
    let detections = vec![Detection::SecureBoot];
    assert_eq!(
        refusals(with_secure_boot, &[], &[CAMERA]),
        [Objection::RuledOut {
            id: id.clone(),
            detections
        }]
    );
    // Root judges what the next start removes, and what the same list does.
    let leaving = || with_local_key(machine(RADEON), true);
    let ruled_out = Objection::RuledOut {
        id: id.clone(),
        detections: vec![Detection::SecureBoot],
    };
    assert_eq!(refusals(leaving(), &[], &[CAMERA]), []);
    let list = [CAMERA, KEY_REMOVAL];
    assert!(refusals(leaving(), &[FEDORA], &list).contains(&ruled_out));
    let key = catalogue.modifications.iter().find(|m| m.id == KEY);
    let check = key.unwrap().check.as_ref().unwrap();
    let to_delete = leaving().local_key_to_delete(true).command(check, 1, "");
    assert_eq!(refusals(to_delete, &[], &[CAMERA]), [ruled_out]);
    let with = "nvidia-signed".to_owned();
    assert_eq!(
        refusals(machine(RTX_5090), &["nvidia-signed"], &[CAMERA]),
        [Objection::IncompatibleWithComputer { id, with }]
    );
    // This driver leaves.
    let list = ["nvidia-driver", CAMERA];
    assert_eq!(refusals(machine(RTX_5090), &["nvidia-signed"], &list), []);
}
