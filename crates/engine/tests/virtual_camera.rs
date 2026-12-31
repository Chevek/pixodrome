//! The virtual camera of OBS Studio in the plan of the real catalogue: when it comes with OBS
//! Studio, why it does not come yet, and when it is lost.

mod fake_machine;

use fake_machine::{FakeMachine, enrolled_local_key, unknown_mok};
use pixodrome_engine::{
    Analysis, Catalogue, Choices, Detection, ExcludedReason, Machine, Objection, Plan,
    RetainedReason, SoftwareLoss, State, Warning, analyse, analyse_as_root, compute_plan,
    load_catalogue, lost_with_secure_boot, objections,
};

const CAMERA: &str = "obs-virtual-camera";
const OBS: &str = "obs-studio";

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
    let local_key = enrolled_local_key();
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
            "Secure Boot and the local key",
            machine(RADEON)
                .secure_boot(true, Some(&local_key))
                .local_key(),
            &[],
            secure_boot(),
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
        (
            "a CachyOS kernel asked for",
            machine(RADEON),
            &["kernel-cachyos-lto"],
            incompatible("kernel-cachyos-lto"),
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
        (
            "a CachyOS kernel in place",
            having(
                &catalogue,
                machine(RTX_5090),
                &[
                    "kernel-cachyos-gcc",
                    "kernel-cachyos-default",
                    "nvidia-driver",
                ],
            ),
            &[],
            incompatible("kernel-cachyos-gcc"),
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
        warnings(&plan(&catalogue, &machine, &choices(&[], &[])))
    };
    let expected = lost(SoftwareLoss::SecureBoot);
    assert_eq!(warnings(machine(RADEON).secure_boot(true, None)), expected);
    assert_eq!(warnings(machine(RADEON).setup_mode(None)), expected);
    assert_eq!(warnings(machine(RADEON)), []);
    // Nothing is said on a guess.
    let unknown = machine(RADEON).unreadable_dir("/sys/firmware/efi", std::io::ErrorKind::Other);
    assert_eq!(warnings(unknown), []);
}

/// To say before the user turns it on.
#[test]
fn is_among_what_secure_boot_would_stop() {
    let catalogue = catalogue();
    let stopped = |applied: &[&str]| {
        let machine = having(&catalogue, machine(RADEON), applied);
        let analysis = analysis(&machine, &catalogue);
        let stopped = lost_with_secure_boot(&catalogue, &analysis);
        Vec::from_iter(stopped.map(|m| m.id.clone()))
    };
    assert_eq!(stopped(&[OBS, CAMERA]), [CAMERA]);
    assert_eq!(stopped(&[OBS]), [""; 0]);
}

/// Whatever the interface asks for.
#[test]
fn root_refuses_it_where_the_plan_does_not_have_it() {
    let catalogue = catalogue();
    let refusals = |machine: FakeMachine, applied: &[&str], list: &[&str]| {
        let machine = having(&catalogue, machine, &[&["terra", OBS], applied].concat());
        let run = |script: &str, limit| machine.run(script, limit);
        let analysis = analyse_as_root(&machine).unwrap();
        objections(list, &catalogue, &analysis, &run, &run)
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
    let with = "nvidia-signed".to_owned();
    assert_eq!(
        refusals(machine(RTX_5090), &["nvidia-signed"], &[CAMERA]),
        [Objection::IncompatibleWithComputer { id, with }]
    );
    // This driver leaves.
    let list = ["nvidia-driver", CAMERA];
    assert_eq!(refusals(machine(RTX_5090), &["nvidia-signed"], &list), []);
}
