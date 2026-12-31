//! A computer whose firmware has the personal key of an older Pixodrome: the plan shows this key
//! as a leftover, says how to change to the local key, and converts nothing by itself. What this key
//! signed goes on starting, by default too, at each step.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::{FakeMachine, LOCAL_KEY_CHECK, enrolled_local_key};
use pixodrome_engine::{
    Catalogue, ChoiceError, Choices, DRIVER_LOCAL_KEY_CHECK, DRIVER_SIGNATURE_CHECK,
    EXPECTED_RESTART, FORMER_KEY_KERNELS_CHECK, FORMER_PERSONAL_KEY, FormerKeyStep,
    LeftInPlaceReason, LeftoverOutcome, Objection, Obstacle, Plan, REBUILD_DRIVER_LOCALLY,
    StartingKernel, Warning, analyse, compute_plan, load_catalogue, objections, precautions,
};

const RADEON: (&str, &str) = ("0x1002", "0x744c");
const RTX_5090: (&str, &str) = ("0x10de", "0x2b85");
const LOCAL: &str = "secure-boot-mok";
const LTO: &str = "kernel-cachyos-lto";
const LOCAL_SIGNING: &str = "kernel-cachyos-local-signing";
const GCC: &str = "kernel-cachyos-gcc";
const DEFAULT: &str = "kernel-cachyos-default";
const DRIVER: &str = "nvidia-driver";
const SIGNED_DRIVER: &str = "nvidia-signed";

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

/// The firmware has the personal key, which akmods uses too, and these are there.
fn with_key(
    catalogue: &Catalogue,
    (vendor, device): (&str, &str),
    firmware: impl Fn(FakeMachine) -> FakeMachine,
    there: &[&str],
) -> FakeMachine {
    let machine = FakeMachine::fedora("45", "KDE")
        .pci(&[(vendor, device, "0x030000")])
        .file(
            "/proc/cpuinfo",
            "flags : cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma \
             movbe xsave\n",
        );
    let machine = firmware(machine).personal_key().other_commands(1);
    let machine = machine
        .dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64"])
        .command("/usr/libexec/pixodrome/pixodrome-driver-key check", 0, "")
        .command(DRIVER_SIGNATURE_CHECK, 0, "");
    let has_kernel = there
        .iter()
        .any(|id| id.starts_with("kernel-cachyos-l") || *id == GCC);
    let machine = machine.command(FORMER_KEY_KERNELS_CHECK, (!has_kernel).into(), "");
    let there = [FORMER_PERSONAL_KEY].iter().chain(there);
    there.fold(machine, |machine, id| {
        machine.command(&check(catalogue, id), 0, "")
    })
}

fn on(machine: FakeMachine) -> FakeMachine {
    machine.secure_boot(true, None)
}

/// The user confirmed the local key on the MOK screen.
fn confirmed(catalogue: &Catalogue, machine: FakeMachine) -> FakeMachine {
    machine
        .command(&check(catalogue, LOCAL), 0, "")
        .secure_boot(true, Some(&enrolled_local_key()))
        .personal_key()
        .local_key()
}

fn plan<'a>(catalogue: &'a Catalogue, machine: &FakeMachine, added: &[&str]) -> Plan<'a> {
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, catalogue);
    let choices = Choices {
        added: added.iter().map(|id| id.to_string()).collect(),
        refused: Vec::new(),
    };
    let plan = compute_plan(catalogue, &analysis, &choices).unwrap();
    assert_eq!(refusals(catalogue, machine, &plan.ids_to_run()), []);
    plan
}

/// What the root helper says of this list.
fn refusals(catalogue: &Catalogue, machine: &FakeMachine, ids: &[&str]) -> Vec<Objection> {
    use pixodrome_engine::Machine;
    let run = |script: &str, limit| machine.run(script, limit);
    objections(ids, catalogue, &analyse(machine).unwrap(), &run, &run)
}

fn to_run(plan: &Plan) -> Vec<String> {
    let ids = plan.ids_to_run().into_iter();
    ids.filter(|id| {
        ["kernel-", "secure-boot-", "nvidia-"]
            .iter()
            .any(|part| id.contains(part))
    })
    .map(str::to_owned)
    .collect()
}

fn driver_signer(catalogue: &Catalogue) -> String {
    let mut modifications = catalogue.modifications.iter();
    let driver = modifications.find(|m| m.id == DRIVER).unwrap();
    driver.check_signer.clone().unwrap()
}

/// What comes before Secure Boot is turned on.
fn before_secure_boot(
    catalogue: &Catalogue,
    machine: &FakeMachine,
) -> Result<Vec<String>, Obstacle> {
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, catalogue);
    let choices = Choices::default();
    let plan = compute_plan(catalogue, &analysis, &choices).unwrap();
    let before = precautions(catalogue, &analysis, &choices, &plan)?;
    let ids = before.plan.ids_to_run().into_iter();
    Ok(ids.map(str::to_owned).collect())
}

fn former_key(signed: &[&str], next: FormerKeyStep) -> Warning {
    Warning::FormerPersonalKey {
        leftover: FORMER_PERSONAL_KEY.into(),
        signed: signed.iter().map(|id| id.to_string()).collect(),
        next,
    }
}

fn ask() -> FormerKeyStep {
    FormerKeyStep::AskForLocalKey {
        add: vec![LOCAL.into()],
    }
}

#[test]
fn the_key_is_a_leftover_and_nothing_changes_by_itself() {
    let catalogue = catalogue();
    let machine = with_key(&catalogue, RADEON, on, &[LTO, DEFAULT]);
    let plan = plan(&catalogue, &machine, &[]);
    assert_eq!(to_run(&plan), [""; 0]);
    let [leftover] = &plan.leftovers[..] else {
        panic!("{:?}", plan.leftovers);
    };
    assert_eq!(leftover.leftover.id, FORMER_PERSONAL_KEY);
    let reported = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::OnlyReported);
    assert_eq!(leftover.outcome, reported);
    assert_eq!(plan.warnings, [former_key(&[LTO], ask())]);
    let retained = plan.retained.iter().map(|r| r.modification.id.as_str());
    assert_eq!(retained.filter(|id| [LTO, DEFAULT].contains(id)).count(), 2);
}

#[test]
fn without_this_key_nothing_is_said() {
    let catalogue = catalogue();
    let machine = with_key(&catalogue, RADEON, on, &[])
        .secure_boot(true, None)
        .command(&check(&catalogue, FORMER_PERSONAL_KEY), 1, "");
    let plan = plan(&catalogue, &machine, &[]);
    assert_eq!(plan.warnings, []);
    assert!(plan.leftovers.is_empty());
}

/// Up to date, or as an older Pixodrome left it: its scripts are then to replace.
#[test]
fn a_kernel_that_it_signs_keeps_its_place_at_each_step() {
    let catalogue = catalogue();
    for up_to_date in [true, false] {
        let machine = || {
            let machine = with_key(&catalogue, RADEON, on, &[LTO, DEFAULT]);
            if up_to_date {
                return machine;
            }
            machine.command(&check(&catalogue, DEFAULT), 1, "")
        };
        // Its place by default does not wait for the key: the kernel already has a signature.
        let first = plan(&catalogue, &machine(), &[LOCAL]);
        let expected: &[&str] = if up_to_date {
            &[LOCAL]
        } else {
            &[LOCAL, DEFAULT]
        };
        assert_eq!(to_run(&first), expected);
        let confirm = former_key(&[LTO], FormerKeyStep::ConfirmLocalKey);
        let later = Warning::LocalKeyFirst {
            key: LOCAL.into(),
            waiting: vec![LOCAL_SIGNING.into()],
            kept: vec![],
            refused_driver: None,
            starts_on: Some(StartingKernel::Cachyos),
        };
        assert_eq!(first.warnings, [later, confirm]);

        // The MOK screen was missed: as before.
        let missed = plan(&catalogue, &machine(), &[]);
        assert_eq!(missed.warnings, [former_key(&[LTO], ask())]);

        let second = plan(&catalogue, &confirmed(&catalogue, machine()), &[LOCAL]);
        assert!(to_run(&second).contains(&LOCAL_SIGNING.into()));
        assert_eq!(
            second.warnings,
            [former_key(&[LTO], FormerKeyStep::SignKernels)]
        );

        let signed = || {
            let signing = check(&catalogue, LOCAL_SIGNING);
            let machine = confirmed(&catalogue, machine()).command(&signing, 0, "");
            machine.command(&check(&catalogue, DEFAULT), 0, "")
        };
        let done = plan(&catalogue, &signed(), &[LOCAL]);
        assert_eq!(to_run(&done), [""; 0]);
        let restore = former_key(&[], FormerKeyStep::RestoreFactoryKeys);
        assert_eq!(done.warnings, [restore]);
    }
}

#[test]
fn between_the_request_and_the_restart_the_key_is_still_to_confirm() {
    let catalogue = catalogue();
    let restart = r#"{"boot_id": "here", "modifications": ["secure-boot-mok"], "unfinished": []}"#;
    let machine = with_key(&catalogue, RADEON, on, &[LTO, DEFAULT])
        .file("/proc/sys/kernel/random/boot_id", "here\n")
        .file(EXPECTED_RESTART, restart);
    let plan = plan(&catalogue, &machine, &[]);
    let confirm = former_key(&[LTO], FormerKeyStep::ConfirmLocalKey);
    assert!(plan.warnings.contains(&confirm), "{:?}", plan.warnings);
}

/// Restoring the factory keys would leave it without an accepted signature.
#[test]
fn a_driver_that_it_signs_is_built_again_before_this_key_goes() {
    let catalogue = catalogue();
    let machine = || with_key(&catalogue, RTX_5090, on, &[DRIVER]).dir("/boot", &[]);
    let first = plan(&catalogue, &machine(), &[]);
    assert_eq!(first.warnings, [former_key(&[DRIVER], ask())]);
    let asked = plan(&catalogue, &machine(), &[LOCAL]);
    assert_eq!(to_run(&asked), [LOCAL]);
    let confirm = former_key(&[DRIVER], FormerKeyStep::ConfirmLocalKey);
    assert_eq!(asked.warnings, [confirm]);

    let rebuild = former_key(
        &[DRIVER],
        FormerKeyStep::RebuildDriver {
            command: REBUILD_DRIVER_LOCALLY,
        },
    );
    let restore = former_key(&[], FormerKeyStep::RestoreFactoryKeys);
    // Without an answer, it is not said to be safe.
    for (code, expected) in [(1, &rebuild), (126, &rebuild), (0, &restore)] {
        let machine = confirmed(&catalogue, machine()).command(DRIVER_LOCAL_KEY_CHECK, code, "");
        assert_eq!(
            plan(&catalogue, &machine, &[LOCAL]).warnings,
            std::slice::from_ref(expected)
        );
        assert_eq!(
            plan(&catalogue, &machine, &[]).warnings,
            std::slice::from_ref(expected)
        );
    }
}

/// The driver "Protected Games" has another key, and an AMD computer may have nothing at all.
#[test]
fn a_key_that_signs_nothing_can_go_at_once() {
    let catalogue = catalogue();
    let restore = former_key(&[], FormerKeyStep::RestoreFactoryKeys);
    let nothing = with_key(&catalogue, RADEON, on, &[]);
    assert_eq!(
        plan(&catalogue, &nothing, &[]).warnings,
        std::slice::from_ref(&restore)
    );
    let there = ["nvidia-signed", "universal-blue-key"];
    let protected = with_key(&catalogue, RTX_5090, on, &there);
    assert_eq!(plan(&catalogue, &protected, &[]).warnings, [restore]);
}

/// The local key would end the protected games. A CachyOS kernel is of no use with this driver, but
/// it would no longer start: it is named.
#[test]
fn with_protected_games_the_local_key_is_not_proposed() {
    let catalogue = catalogue();
    let there = ["nvidia-signed", "universal-blue-key", GCC];
    let machine = with_key(&catalogue, RTX_5090, on, &there);
    let plan = plan(&catalogue, &machine, &[]);
    let expected = former_key(&[GCC], FormerKeyStep::RestoreFactoryKeys);
    assert!(plan.warnings.contains(&expected), "{:?}", plan.warnings);
}

/// The factory keys would erase it: the local key comes first, and it needs Secure Boot.
#[test]
fn without_secure_boot_it_is_turned_on_first() {
    let catalogue = catalogue();
    let off = |machine: FakeMachine| machine.secure_boot(false, None);
    let machine = with_key(&catalogue, RADEON, off, &[LTO, DEFAULT]);
    let plan = plan(&catalogue, &machine, &[]);
    assert_eq!(to_run(&plan), [""; 0]);
    let expected = former_key(&[LTO], FormerKeyStep::TurnSecureBootOn);
    assert!(plan.warnings.contains(&expected), "{:?}", plan.warnings);
}

/// Without the list of the cards, not every driver is looked for: one that is not may be the one
/// that starts, next to another that Secure Boot accepts. It is not to be turned on.
#[test]
fn a_driver_that_was_not_looked_for_keeps_secure_boot_off() {
    let catalogue = catalogue();
    let off = |machine: FakeMachine| machine.secure_boot(false, None);
    let machine = with_key(&catalogue, RTX_5090, off, &[DRIVER])
        .dir("/boot", &[])
        .dir("/sys/class/tpm", &["tpm0"])
        .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
        .dir("/sys/class/iommu", &["ivhd0"])
        .unreadable_dir("/sys/bus/pci/devices", ErrorKind::PermissionDenied);
    assert_eq!(
        before_secure_boot(&catalogue, &machine),
        Err(Obstacle::Undetermined {
            ids: vec![SIGNED_DRIVER.into(), "nvidia-signed-580xx".into()]
        })
    );
}

/// What this key signed is enough: the local key needs Secure Boot, and comes next.
#[test]
fn what_it_signed_is_ready_for_secure_boot() {
    let catalogue = catalogue();
    let off = |machine: FakeMachine| machine.secure_boot(false, None);
    let ready = Ok(Vec::new());
    let kernel = with_key(&catalogue, RADEON, off, &[LTO, DEFAULT]);
    assert_eq!(before_secure_boot(&catalogue, &kernel), ready);
    let driver = || with_key(&catalogue, RTX_5090, off, &[DRIVER]);
    let signer = driver_signer(&catalogue);
    let signed = driver().command(&signer, 0, "");
    assert_eq!(before_secure_boot(&catalogue, &signed), ready);

    // Another key signed them, or nothing tells: as on any computer.
    for code in [1, 126] {
        let fedora = Ok(vec!["kernel-fedora-default".to_owned()]);
        let kernel = with_key(&catalogue, RADEON, off, &[LTO, DEFAULT]);
        let kernel = kernel.command(FORMER_KEY_KERNELS_CHECK, code, "");
        assert_eq!(before_secure_boot(&catalogue, &kernel), fedora);
        let driver = driver().command(&signer, code, "");
        let first = before_secure_boot(&catalogue, &driver).unwrap();
        assert!(first.contains(&SIGNED_DRIVER.into()), "{first:?}");
    }
}

/// Its module is perhaps not built: nothing is refused then, which is no signature. What repairs it signs
/// with the local key, which Secure Boot does not have yet.
#[test]
fn an_incomplete_driver_is_not_ready_for_secure_boot() {
    let catalogue = catalogue();
    let off = |machine: FakeMachine| machine.secure_boot(false, None);
    let mut modifications = catalogue.modifications.iter();
    let driver = modifications.find(|m| m.id == DRIVER).unwrap();
    let machine = with_key(&catalogue, RTX_5090, off, &[])
        .command(driver.check.as_ref().unwrap(), 1, "")
        .command(driver.check_in_place.as_ref().unwrap(), 0, "")
        .command(driver.check_signer.as_ref().unwrap(), 0, "");
    let first = before_secure_boot(&catalogue, &machine).unwrap();
    assert!(first.contains(&SIGNED_DRIVER.into()), "{first:?}");
}

/// Nothing tells whether it signed the kernel, and the user refuses the signature that would settle it:
/// the request says so at once, before any key is asked for. Next to the kernel of Fedora, which starts,
/// the kernel stays as it is, even if it is known not to start.
#[test]
fn a_kernel_that_is_asked_for_without_its_signature_is_answered() {
    let catalogue = catalogue();
    let answer = |machine: &FakeMachine, added: &[&str]| {
        let mut analysis = analyse(machine).unwrap();
        analysis.check_states(machine, &catalogue);
        let choices = Choices {
            added: added.iter().map(|id| id.to_string()).collect(),
            refused: vec![LOCAL_SIGNING.into()],
        };
        compute_plan(&catalogue, &analysis, &choices)
    };
    let there = || with_key(&catalogue, RADEON, on, &[LTO]);
    for machine in [there(), confirmed(&catalogue, there())] {
        let unknown = machine.command(FORMER_KEY_KERNELS_CHECK, 126, "");
        for id in [LTO, DEFAULT, "sched-ext"] {
            let refused = ChoiceError::PrerequisiteRefused {
                choice: id.into(),
                prerequisite: LOCAL_SIGNING.into(),
            };
            assert_eq!(answer(&unknown, &[id]).unwrap_err(), refused);
        }
    }
    for code in [1, 126] {
        let machine = confirmed(&catalogue, there()).command(FORMER_KEY_KERNELS_CHECK, code, "");
        let plan = answer(&machine, &[LTO, "kernel-fedora-default"]).unwrap();
        assert!(plan.retained.iter().any(|r| r.modification.id == LTO));
        let is_told = plan.warnings.iter().any(|warning| match warning {
            Warning::RefusedKernels { refused, .. } => code == 1 && refused.kernels == [LTO],
            Warning::KernelsUnknown { kernels, .. } => code == 126 && kernels == &[LTO],
            _ => false,
        });
        assert!(is_told, "{:?}", plan.warnings);
    }
}

/// It signs nothing new: next to a kernel that it signed, another one waits for the local key.
#[test]
fn a_new_kernel_needs_the_local_key() {
    let catalogue = catalogue();
    let machine = with_key(&catalogue, RADEON, on, &["other-cachyos-kernel"]).command(
        FORMER_KEY_KERNELS_CHECK,
        0,
        "",
    );
    let first = plan(&catalogue, &machine, &[LTO]);
    assert_eq!(to_run(&first), [LOCAL]);
    let waits = |w: &Warning| matches!(w, Warning::LocalKeyFirst { waiting, .. } if waiting.contains(&LTO.into()));
    assert!(first.warnings.iter().any(waits), "{:?}", first.warnings);
    assert!(!refusals(&catalogue, &machine, &[LTO]).is_empty());
}

/// The factory keys came back: what signed with this key is still there, and no longer helps. The
/// kernel only starts by default once the local key is confirmed.
#[test]
fn once_it_is_erased_its_signatures_count_for_nothing() {
    let catalogue = catalogue();
    let erased = |machine: FakeMachine| machine.secure_boot(true, None);
    let machine = erased(with_key(&catalogue, RADEON, on, &[LTO])).command(
        &check(&catalogue, FORMER_PERSONAL_KEY),
        1,
        "",
    );
    let first = plan(&catalogue, &machine, &[LOCAL]);
    assert_eq!(to_run(&first), [LOCAL, "kernel-fedora-default"]);
    assert!(!refusals(&catalogue, &machine, &[LOCAL, DEFAULT]).is_empty());
}

/// The local key is enrolled, but its removal is requested: it is of no use for this.
#[test]
fn a_local_key_that_goes_away_is_to_ask_for_again() {
    let catalogue = catalogue();
    let machine = with_key(&catalogue, RADEON, on, &[LTO, DEFAULT]);
    let machine = confirmed(&catalogue, machine).command(LOCAL_KEY_CHECK, 1, "");
    let plan = plan(&catalogue, &machine, &[]);
    let expected = former_key(&[LTO], ask());
    assert!(plan.warnings.contains(&expected), "{:?}", plan.warnings);
}

/// Back to the protected games: only the local key goes. The personal one stays in the firmware, and
/// then is the only one that signs the kernel, so nothing says to erase it, nor to ask for the
/// other one again.
#[test]
fn without_the_local_key_the_personal_one_stays_and_is_needed_again() {
    const REMOVAL: &str = "akmods-key-removal";
    const FEDORA: &str = "kernel-fedora-default";
    let catalogue = catalogue();
    let both = |card, there: &[&str]| {
        confirmed(&catalogue, with_key(&catalogue, card, on, there))
            .dir("/sys/class/tpm", &["tpm0"])
            .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
            .dir("/sys/class/iommu", &["ivhd0"])
            .command(DRIVER_LOCAL_KEY_CHECK, 0, "")
    };
    let has_entry = |plan: &Plan| {
        let mut retained = plan.retained.iter();
        retained.any(|r| r.modification.id == "eac-boot-entry")
    };
    let nvidia_kernel = "kernel-cachyos-gcc";
    let amd = &[LTO, LOCAL_SIGNING, DEFAULT][..];
    let signed_key = "universal-blue-key";
    let nvidia = &[
        "terra",
        signed_key,
        nvidia_kernel,
        DRIVER,
        LOCAL_SIGNING,
        DEFAULT,
    ];
    for (card, there, asked, kernel) in [
        (RADEON, amd, REMOVAL, LTO),
        (RTX_5090, nvidia, "nvidia-signed", nvidia_kernel),
    ] {
        let machine = both(card, there);
        let before = plan(&catalogue, &machine, &[]);
        let way = Warning::ProtectedGamesOnRequest {
            add: vec![asked.into()],
        };
        assert!(before.warnings.contains(&way), "{:?}", before.warnings);

        let taken = plan(&catalogue, &machine, &[asked]);
        let ids = taken.ids_to_run();
        let ids = Vec::from_iter(
            ids.iter()
                .filter(|id| id.contains("kernel") || **id == REMOVAL),
        );
        assert_eq!(ids, [&FEDORA, &REMOVAL]);
        let stays = former_key(&[kernel], FormerKeyStep::KeepIt);
        assert!(taken.warnings.contains(&stays), "{:?}", taken.warnings);
        assert!(!has_entry(&taken));
        let mut leftovers = taken.leftovers.iter();
        let key = leftovers.find(|l| l.leftover.id == FORMER_PERSONAL_KEY);
        let only_reported = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::OnlyReported);
        assert_eq!(key.unwrap().outcome, only_reported);
    }

    // The local key only signs this kernel in addition, and nothing proposes the way back. Who asks
    // for it has it all the same.
    let by_the_former_key = both(RADEON, amd)
        .command(&check(&catalogue, LOCAL_SIGNING), 1, "")
        .command(FORMER_KEY_KERNELS_CHECK, 0, "");
    let taken = plan(&catalogue, &by_the_former_key, &[REMOVAL]);
    let mut ids = taken.ids_to_run();
    ids.retain(|id| [FEDORA, REMOVAL].contains(id) || id.starts_with("kernel-cachyos"));
    assert_eq!(ids, [FEDORA, REMOVAL]);
    assert_eq!(
        refusals(&catalogue, &by_the_former_key, &[FEDORA, REMOVAL]),
        []
    );

    // The request waits for the restart: the same.
    let requested = both(RADEON, amd)
        .command(&check(&catalogue, LOCAL), 1, "")
        .local_key_to_delete(false);
    let waiting = plan(&catalogue, &requested, &[]);
    let stays = former_key(&[LTO], FormerKeyStep::KeepIt);
    assert!(waiting.warnings.contains(&stays), "{:?}", waiting.warnings);
    assert!(!has_entry(&waiting));

    // Without a kernel that it signs, it is of no use.
    let bare = both(RADEON, &[]).dir("/boot", &[]);
    let taken = plan(&catalogue, &bare, &[REMOVAL]);
    let none = former_key(&[], FormerKeyStep::RestoreFactoryKeys);
    assert!(taken.warnings.contains(&none), "{:?}", taken.warnings);
}

/// An older interface, or a list that was saved, may still name what made this key and signed with
/// it.
#[test]
fn what_made_this_key_is_no_longer_known() {
    let catalogue = catalogue();
    let machine = with_key(&catalogue, RADEON, on, &[LTO, DEFAULT]);
    let mut analysis = analyse(&machine).unwrap();
    analysis.check_states(&machine, &catalogue);
    for id in ["secure-boot-key", "kernel-cachyos-signing"] {
        let unknown = Objection::Unknown { id: id.into() };
        assert_eq!(refusals(&catalogue, &machine, &[id]), [unknown]);
        let choices = Choices {
            added: vec![id.into()],
            refused: Vec::new(),
        };
        let unknown = ChoiceError::Unknown { id: id.into() };
        let error = compute_plan(&catalogue, &analysis, &choices).unwrap_err();
        assert_eq!(error, unknown);
    }
}
