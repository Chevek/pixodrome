//! A firmware in Setup Mode, with the real catalogue: Secure Boot is off, but comes back on with the
//! factory keys. The plan prepares the computer as if it was on, then only says to restore these keys
//! once nothing that starts would be refused, and nothing is unknown.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::{
    EAC_ENTRY_BLOCKED, FakeMachine, LOCAL_KEY_CHECK, enrolled_local_key, unknown_mok,
};
use pixodrome_engine::{
    Answer, Catalogue, Choices, DRIVER_ELSEWHERE_CHECK, DRIVER_MODULE_CHECK, DRIVER_MODULE_KERNELS,
    DRIVER_SIGNATURE_CHECK, Detection, EXPECTED_RESTART, FORMER_KEY_KERNELS_CHECK,
    FORMER_PERSONAL_KEY, KERNEL_IN_USE_CHECK, KernelRefusal, NotReady, NotReadyReason,
    OTHER_KERNELS_CHECK, Objection, Plan, RefusedKernels, SecureBootEffect, SecureBootState,
    Warning, analyse, compute_plan, load_catalogue, objections,
};

const RADEON: (&str, &str) = ("0x1002", "0x744c");
const RTX_5090: (&str, &str) = ("0x10de", "0x2b85");
const GTX_1070: (&str, &str) = ("0x10de", "0x1b81");
const LOCAL: &str = "secure-boot-mok";
const LTO: &str = "kernel-cachyos-lto";
const LOCAL_SIGNING: &str = "kernel-cachyos-local-signing";
const DEFAULT: &str = "kernel-cachyos-default";
const FEDORA: &str = "kernel-fedora-default";
const DRIVER: &str = "nvidia-driver";
const SIGNED: &str = "nvidia-signed";
const UBLUE: &str = "universal-blue-key";
const ENTRY: &str = "eac-boot-entry";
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

/// In Setup Mode, with these on the machine, which starts with a kernel of Fedora.
fn machine(
    catalogue: &Catalogue,
    (vendor, device): (&str, &str),
    mok_list: Option<&[u8]>,
    there: &[&str],
) -> FakeMachine {
    let machine = FakeMachine::fedora("45", "GNOME")
        .pci(&[(vendor, device, "0x030000")])
        .file(
            "/proc/cpuinfo",
            "flags : cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma \
             movbe xsave\n",
        )
        .setup_mode(mok_list)
        .other_commands(1)
        .dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64"]);
    having(catalogue, machine, there)
}

fn having(catalogue: &Catalogue, machine: FakeMachine, there: &[&str]) -> FakeMachine {
    there.iter().fold(machine, |machine, id| {
        machine.command(&check(catalogue, id), 0, "")
    })
}

/// The user confirmed the local key on the MOK screen.
fn confirmed(catalogue: &Catalogue, card: (&str, &str), there: &[&str]) -> FakeMachine {
    let machine = machine(catalogue, card, Some(&enrolled_local_key()), there);
    having(catalogue, machine, &[LOCAL]).local_key()
}

fn plan<'a>(catalogue: &'a Catalogue, machine: &FakeMachine, added: &[&str]) -> Plan<'a> {
    plan_without(catalogue, machine, added, &[])
}

fn plan_without<'a>(
    catalogue: &'a Catalogue,
    machine: &FakeMachine,
    added: &[&str],
    refused: &[&str],
) -> Plan<'a> {
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, catalogue);
    let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    let choices = Choices {
        added: owned(added),
        refused: owned(refused),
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

/// Of the kernels, their keys and the driver.
fn to_run(plan: &Plan) -> Vec<String> {
    let parts = [
        "kernel-",
        "secure-boot-",
        "nvidia-",
        "universal-",
        "akmods-",
    ];
    let ids = plan.ids_to_run().into_iter();
    ids.filter(|id| parts.iter().any(|part| id.starts_with(part)))
        .map(str::to_owned)
        .collect()
}

fn restore() -> Warning {
    Warning::TurnSecureBootBackOn {
        erases: None,
        refused: None,
    }
}

/// Why it is too early to restore the factory keys. Fails if the plan says to do it.
fn too_early(plan: &Plan) -> Vec<(String, NotReadyReason)> {
    let mut found = Vec::new();
    for warning in &plan.warnings {
        assert!(
            !matches!(warning, Warning::TurnSecureBootBackOn { .. }),
            "{:?}",
            plan.warnings
        );
        if let Warning::NotReadyForSecureBoot { modifications, .. } = warning {
            let modifications = modifications.iter();
            found.extend(modifications.map(|NotReady { id, reason }| (id.clone(), *reason)));
        }
    }
    found
}

fn says_to_restore(plan: &Plan) {
    assert!(plan.warnings.contains(&restore()), "{:?}", plan.warnings);
    let is_not_ready = |w: &&Warning| matches!(w, Warning::NotReadyForSecureBoot { .. });
    assert_eq!(plan.warnings.iter().find(is_not_ready), None);
}

fn because(ids: &[(&str, NotReadyReason)]) -> Vec<(String, NotReadyReason)> {
    let ids = ids.iter();
    ids.map(|(id, reason)| (id.to_string(), *reason)).collect()
}

/// On a computer where nothing needs a signature, no question and no other step.
#[test]
fn a_computer_that_is_ready_only_has_the_factory_keys_to_restore() {
    let catalogue = catalogue();
    let plan = plan(&catalogue, &machine(&catalogue, RADEON, None, &[]), &[]);
    assert_eq!(plan.warnings, [restore()]);
    let state = plan.secure_boot.as_ref().unwrap().state;
    assert_eq!(state, SecureBootState::SetupMode);
}

/// The whole way of a CachyOS kernel that nothing signed, and that starts by default: each step
/// alone is safe, and the factory keys come last.
#[test]
fn an_unsigned_kernel_loses_its_place_before_the_factory_keys() {
    use NotReadyReason::{KernelInUse, RestartFirst};
    let catalogue = catalogue();
    let there = [LTO, DEFAULT];
    let started_cachyos = |machine: FakeMachine| machine.command(KERNEL_IN_USE_CHECK, 1, "");
    let first = plan(
        &catalogue,
        &started_cachyos(machine(&catalogue, RADEON, None, &there)),
        &[],
    );
    assert_eq!(to_run(&first), [FEDORA]);
    assert_eq!(too_early(&first), because(&[(FEDORA, RestartFirst)]));
    // Said with the rest: Secure Boot will refuse the kernel that stays.
    let [
        Warning::NotReadyForSecureBoot {
            refused: Some(refused),
            ..
        },
    ] = &first.warnings[..]
    else {
        panic!("{:?}", first.warnings);
    };
    assert_eq!(refused.kernels, [LTO]);
    assert_eq!(refused.cause, KernelRefusal::NotSigned);

    // Applied, but the computer still runs the other kernel.
    let there = [LTO, FEDORA];
    let still_there = started_cachyos(machine(&catalogue, RADEON, None, &there));
    let second = plan(&catalogue, &still_there, &[]);
    assert_eq!(to_run(&second), [""; 0]);
    assert_eq!(too_early(&second), because(&[(FEDORA, KernelInUse)]));

    // The kernel of CachyOS is still there, and Secure Boot will refuse it.
    let restarted = machine(&catalogue, RADEON, None, &there);
    let ready = Warning::TurnSecureBootBackOn {
        erases: None,
        refused: Some(refused.clone()),
    };
    assert_eq!(plan(&catalogue, &restarted, &[]).warnings, [ready]);

    // The factory keys are back: nothing has changed for what starts.
    let after = restarted.secure_boot(true, None);
    let last = plan(&catalogue, &after, &[]);
    assert_eq!(to_run(&last), [""; 0]);
    assert!(!last.warnings.contains(&restore()));
}

/// The local key is asked for and confirmed in Setup Mode, as with Secure Boot on: the kernel then
/// keeps its place, or comes, already signed. The factory keys come last, and change nothing.
#[test]
fn the_local_key_is_asked_for_and_confirmed_before_the_factory_keys() {
    use NotReadyReason::RestartFirst;
    let catalogue = catalogue();
    // A kernel that is already there: in the same pass, the one of Fedora starts by default.
    let there = machine(&catalogue, RADEON, None, &[LTO, DEFAULT]);
    let asked = plan(&catalogue, &there, &[LOCAL]);
    assert_eq!(to_run(&asked), [LOCAL, FEDORA]);
    let pending = because(&[(LOCAL, RestartFirst), (FEDORA, RestartFirst)]);
    assert_eq!(too_early(&asked), pending);

    // One that is still to come waits for the key.
    let nothing = machine(&catalogue, RADEON, None, &[]);
    let asked = plan(&catalogue, &nothing, &[LTO]);
    assert_eq!(to_run(&asked), [LOCAL]);
    assert_eq!(too_early(&asked), because(&[(LOCAL, RestartFirst)]));
    let waits = |w: &Warning| matches!(w, Warning::LocalKeyFirst { key, .. } if key == LOCAL);
    assert!(asked.warnings.iter().any(waits));

    // Applied, and the computer has not restarted.
    let expected = r#"{"boot_id": "here", "modifications": ["secure-boot-mok"], "unfinished": []}"#;
    let waiting = nothing.copy().file(EXPECTED_RESTART, expected);
    let waiting = plan(&catalogue, &waiting, &[]);
    assert_eq!(too_early(&waiting), because(&[(LOCAL, RestartFirst)]));

    // The MOK screen was missed: nothing came that needs this key, so nothing is at risk.
    says_to_restore(&plan(&catalogue, &nothing, &[]));

    // Confirmed: the next pass signs the kernel that was there.
    let second = confirmed(&catalogue, RADEON, &[LTO, FEDORA]);
    let second = plan(&catalogue, &second, &[DEFAULT]);
    assert_eq!(to_run(&second), [LOCAL_SIGNING, DEFAULT]);
    let pending = [(LOCAL_SIGNING, RestartFirst), (DEFAULT, RestartFirst)];
    assert_eq!(too_early(&second), because(&pending));

    let last = confirmed(&catalogue, RADEON, &[LTO, LOCAL_SIGNING, DEFAULT]);
    says_to_restore(&plan(&catalogue, &last, &[]));

    // The factory keys are back: the list of shim did not move.
    let after = having(
        &catalogue,
        last.secure_boot(true, Some(&enrolled_local_key())),
        &[LOCAL],
    );
    let after = plan(&catalogue, &after.local_key(), &[]);
    assert_eq!(to_run(&after), [""; 0]);
    let about_kernels = |w: &&Warning| matches!(w, Warning::RefusedKernels { .. });
    assert_eq!(after.warnings.iter().find(about_kernels), None);
}

/// The key is confirmed, and this plan signs the kernel that is there: what is said of Secure Boot
/// is what it comes to, once. Without this signature, the kernel is refused, and only that is said.
#[test]
fn a_kernel_that_this_plan_signs_is_not_also_told_as_refused() {
    let catalogue = catalogue();
    let on = |plan: &Plan| {
        let effects = plan.secure_boot.iter().flat_map(|part| &part.on);
        let about_kernels = effects.filter(|effect| {
            matches!(
                effect,
                SecureBootEffect::CachyosSigned | SecureBootEffect::RefusedKernelsInstalled(_)
            )
        });
        about_kernels.cloned().collect::<Vec<_>>()
    };
    let refused = SecureBootEffect::RefusedKernelsInstalled(RefusedKernels {
        kernels: vec![LTO.into()],
        cause: KernelRefusal::NotSigned,
    });
    let in_setup_mode = || confirmed(&catalogue, RADEON, &[LTO, FEDORA]);
    let key = enrolled_local_key();
    for machine in [
        in_setup_mode(),
        in_setup_mode().secure_boot(true, Some(&key)).local_key(),
        in_setup_mode().secure_boot(false, Some(&key)).local_key(),
    ] {
        let signs = plan(&catalogue, &machine, &[]);
        assert!(to_run(&signs).contains(&LOCAL_SIGNING.into()));
        assert_eq!(on(&signs), [SecureBootEffect::CachyosSigned]);
        let leaves = plan_without(&catalogue, &machine, &[], &[LOCAL_SIGNING]);
        assert_eq!(on(&leaves), std::slice::from_ref(&refused));
    }
}

/// What signs the kernels does not say so to the plan if it fails: until the kernels have their
/// signature, nothing says to restore the factory keys.
#[test]
fn a_signature_to_come_does_not_count() {
    let catalogue = catalogue();
    let machine = confirmed(&catalogue, RADEON, &[LTO, DEFAULT]);
    let plan = plan(&catalogue, &machine, &[]);
    let signing = because(&[(LOCAL_SIGNING, NotReadyReason::RestartFirst)]);
    assert_eq!(too_early(&plan), signing);
}

/// What the user refuses leaves an unsigned kernel start, or perhaps.
#[test]
fn without_the_kernel_of_fedora_by_default_the_factory_keys_wait() {
    use NotReadyReason::{DefaultKernelIgnored, Incompatible};
    let catalogue = catalogue();
    let there = machine(&catalogue, RADEON, None, &[LTO]);
    let refused = plan_without(&catalogue, &there, &[], &[FEDORA]);
    assert_eq!(too_early(&refused), because(&[(LTO, Incompatible)]));

    // The startup menu ignores this choice, or perhaps.
    let there = || machine(&catalogue, RADEON, None, &[LTO, FEDORA]);
    let hidden = std::io::ErrorKind::PermissionDenied;
    for machine in [
        there().file("/etc/default/grub", "GRUB_DEFAULT=0\n"),
        there().unreadable("/etc/default/grub", hidden),
    ] {
        let plan = plan(&catalogue, &machine, &[]);
        let expected = because(&[(FEDORA, DefaultKernelIgnored)]);
        assert_eq!(too_early(&plan), expected);
    }
}

/// Nothing is left to a guess.
#[test]
fn what_is_unknown_makes_the_factory_keys_wait() {
    use NotReadyReason::{KernelInUse, OtherKernel, RestartFirst, ToDo, Undetermined};
    let catalogue = catalogue();
    let new = |card| machine(&catalogue, card, None, &[]);
    let unknown = |machine: FakeMachine, id| machine.command(&check(&catalogue, id), 126, "");
    // Any other kernel, that Pixodrome does not know.
    for code in [1, 126] {
        let machine = new(RADEON).command(KERNEL_IN_USE_CHECK, code, "");
        let expected = because(&[(FEDORA, KernelInUse)]);
        assert_eq!(too_early(&plan(&catalogue, &machine, &[])), expected);
    }
    for kernel in [LTO, "other-cachyos-kernel"] {
        let machine = unknown(new(RADEON), kernel);
        let expected = because(&[(kernel, Undetermined), (FEDORA, ToDo)]);
        assert_eq!(too_early(&plan(&catalogue, &machine, &[])), expected);
        let machine = having(&catalogue, machine, &[FEDORA]);
        says_to_restore(&plan(&catalogue, &machine, &[]));
    }
    // The computer runs the kernel of Fedora, but one of another program perhaps starts by default.
    for code in [1, 126] {
        let machine = || new(RADEON).command(OTHER_KERNELS_CHECK, code, "");
        let expected = because(&[(FEDORA, OtherKernel)]);
        assert_eq!(too_early(&plan(&catalogue, &machine(), &[])), expected);
        let asked = plan(&catalogue, &machine(), &[FEDORA]);
        assert_eq!(too_early(&asked), because(&[(FEDORA, RestartFirst)]));
        let machine = having(&catalogue, machine(), &[FEDORA]);
        says_to_restore(&plan(&catalogue, &machine, &[]));
    }
    let leftover = "nvidia-rpmfusion";
    let machine = unknown(new(RTX_5090), leftover);
    let expected = because(&[(leftover, Undetermined)]);
    assert_eq!(too_early(&plan(&catalogue, &machine, &[])), expected);
}

/// Without the list of the cards, not every driver is looked for: one that is not may be the one
/// that starts, next to another that Secure Boot accepts.
#[test]
fn a_driver_that_was_not_looked_for_makes_the_factory_keys_wait() {
    let catalogue = catalogue();
    for there in [SIGNED, "nvidia-rpmfusion"] {
        let machine = machine(&catalogue, RTX_5090, Some(&unknown_mok()), &[there])
            .unreadable_dir("/sys/bus/pci/devices", ErrorKind::PermissionDenied)
            .command(DRIVER_SIGNATURE_CHECK, 0, "");
        let expected = because(&[(DRIVER, NotReadyReason::Undetermined)]);
        let plan = plan(&catalogue, &machine, &[]);
        assert_eq!(too_early(&plan), expected, "{there}");
    }
}

/// Both kernels cannot start by default: if both checks say so, the one of Fedora proves nothing.
#[test]
fn the_kernel_of_fedora_does_not_count_next_to_its_rival() {
    let catalogue = catalogue();
    let machine = confirmed(&catalogue, RADEON, &[LTO, DEFAULT, FEDORA]);
    let plan = plan(&catalogue, &machine, &[]);
    assert_eq!(to_run(&plan), [LOCAL_SIGNING]);
    let expected = because(&[(LOCAL_SIGNING, NotReadyReason::RestartFirst)]);
    assert_eq!(too_early(&plan), expected);
}

/// An NVIDIA card gets the driver that Secure Boot accepts, by default: its key and the driver are
/// judged once the computer has restarted.
#[test]
fn a_new_nvidia_card_gets_the_driver_for_secure_boot() {
    use NotReadyReason::{MissingKey, RestartFirst};
    let catalogue = catalogue();
    for (card, signed) in [(RTX_5090, SIGNED), (GTX_1070, "nvidia-signed-580xx")] {
        let first = plan(&catalogue, &machine(&catalogue, card, None, &[]), &[]);
        assert_eq!(to_run(&first), [UBLUE, signed]);
        let pending = because(&[(UBLUE, RestartFirst), (signed, RestartFirst)]);
        assert_eq!(too_early(&first), pending);
        let signed_by = |id| {
            let mut effects = first.secure_boot.iter().flat_map(|part| &part.on);
            effects.any(|effect| *effect == id)
        };
        assert!(signed_by(SecureBootEffect::ProtectedGames));

        // The MOK screen was missed: the key is asked for again.
        let missed =
            machine(&catalogue, card, None, &[signed]).command(DRIVER_SIGNATURE_CHECK, 1, "");
        let missed = plan(&catalogue, &missed, &[]);
        assert_eq!(to_run(&missed), [UBLUE]);
        let pending = because(&[(UBLUE, RestartFirst)]);
        assert_eq!(too_early(&missed), pending);
        let missed = machine(&catalogue, card, None, &[signed]);
        let missed = missed.command(DRIVER_SIGNATURE_CHECK, 1, "");
        let refused = plan_without(&catalogue, &missed, &[], &[UBLUE]);
        assert_eq!(too_early(&refused), because(&[(signed, MissingKey)]));

        let ready = machine(&catalogue, card, None, &[signed, UBLUE]);
        let ready = ready.command(DRIVER_SIGNATURE_CHECK, 0, "");
        says_to_restore(&plan(&catalogue, &ready, &[]));
    }
}

/// The driver "Performance", that this computer built: nothing replaces it without being asked, and
/// the factory keys wait for its key.
#[test]
fn a_driver_built_here_needs_the_local_key_first() {
    use NotReadyReason::{MissingKey, OtherKey, RestartFirst, Undetermined};
    let catalogue = catalogue();
    for (card, driver) in [(RTX_5090, DRIVER), (GTX_1070, "nvidia-driver-580xx")] {
        let refused = |machine: FakeMachine| {
            machine
                .command(DRIVER_SIGNATURE_CHECK, 1, "")
                .command(DRIVER_ELSEWHERE_CHECK, 1, "")
        };
        let unsigned = refused(machine(&catalogue, card, None, &[driver]));
        let first = plan(&catalogue, &unsigned, &[]);
        assert_eq!(too_early(&first), because(&[(driver, MissingKey)]));
        // Said once, with what has to be added.
        let is_told = |w: &Warning| matches!(w, Warning::NvidiaKeyMissing { .. });
        assert!(!first.warnings.iter().any(is_told));

        let asked = plan(&catalogue, &unsigned, &[LOCAL]);
        assert_eq!(to_run(&asked), [LOCAL]);
        assert_eq!(too_early(&asked), because(&[(LOCAL, RestartFirst)]));

        // Another key had signed it, or perhaps.
        let there = || confirmed(&catalogue, card, &[driver]);
        let signed_by = |machine: FakeMachine, code| machine.command(DRIVER_KEY_CHECK, code, "");
        let other = plan(&catalogue, &signed_by(refused(there()), 1), &[]);
        assert_eq!(too_early(&other), because(&[(driver, OtherKey)]));
        for (module, signer) in [(126, 0), (0, 126)] {
            let machine = signed_by(there(), signer).command(DRIVER_SIGNATURE_CHECK, module, "");
            let plan = plan(&catalogue, &machine, &[]);
            assert_eq!(too_early(&plan), because(&[(driver, Undetermined)]));
        }
        let ready = signed_by(there(), 0).command(DRIVER_SIGNATURE_CHECK, 0, "");
        says_to_restore(&plan(&catalogue, &ready, &[]));
    }
}

/// The kernel in use does not have the module of the driver: only what repairs it may come.
#[test]
fn a_driver_that_does_not_work_makes_the_factory_keys_wait() {
    let catalogue = catalogue();
    let machine = confirmed(&catalogue, RTX_5090, &[DRIVER])
        .command(DRIVER_KEY_CHECK, 0, "")
        .command(DRIVER_MODULE_CHECK, 1, "")
        .command(DRIVER_MODULE_KERNELS, 1, "");
    let plan = plan(&catalogue, &machine, &[]);
    let expected = because(&[(DRIVER, NotReadyReason::Undetermined)]);
    assert_eq!(too_early(&plan), expected);
}

/// Secure Boot accepts the driver that is there, but this plan changes it: the factory keys wait for
/// what comes, which is judged once the computer has restarted. Not if the user refuses that change.
#[test]
fn a_driver_that_this_plan_changes_makes_the_factory_keys_wait() {
    let catalogue = catalogue();
    let accepted = |machine: FakeMachine| machine.command(DRIVER_SIGNATURE_CHECK, 0, "");
    for (card, driver) in [(RTX_5090, SIGNED), (GTX_1070, "nvidia-signed-580xx")] {
        let old = accepted(machine(&catalogue, card, None, &[UBLUE]));
        let old = old.command(&check(&catalogue, driver), 10, "");
        let updated = plan(&catalogue, &old, &[]);
        assert_eq!(to_run(&updated), [driver]);
        let pending = because(&[(driver, NotReadyReason::RestartFirst)]);
        assert_eq!(too_early(&updated), pending);
        says_to_restore(&plan_without(&catalogue, &old, &[], &[driver]));
    }
    for (card, driver) in [(RTX_5090, DRIVER), (GTX_1070, "nvidia-driver-580xx")] {
        let mut modifications = catalogue.modifications.iter();
        let in_place = modifications.find(|m| m.id == driver).unwrap();
        let incomplete = accepted(confirmed(&catalogue, card, &[]))
            .command(DRIVER_KEY_CHECK, 0, "")
            .command(&check(&catalogue, driver), 1, "")
            .command(in_place.check_in_place.as_ref().unwrap(), 0, "");
        let repaired = plan(&catalogue, &incomplete, &[]);
        assert_eq!(to_run(&repaired), [driver]);
        let pending = because(&[(driver, NotReadyReason::RestartFirst)]);
        assert_eq!(too_early(&repaired), pending);
    }
}

/// Two CachyOS kernels are there, both signed by the local key, and the user asks for the one that this
/// computer would not get by itself: nothing is left to do, so nothing keeps the factory keys away.
#[test]
fn a_second_kernel_that_is_there_already_does_not_keep_the_factory_keys_away() {
    let catalogue = catalogue();
    let gcc = "kernel-cachyos-gcc";
    let there = [LTO, gcc, LOCAL_SIGNING, DEFAULT, DRIVER];
    let machine = confirmed(&catalogue, RTX_5090, &there)
        .command(DRIVER_KEY_CHECK, 0, "")
        .command(DRIVER_SIGNATURE_CHECK, 0, "");
    let plan = plan(&catalogue, &machine, &[gcc]);
    assert_eq!(to_run(&plan), [""; 0]);
    says_to_restore(&plan);
}

/// A driver of RPM Fusion: only the kernel tells whether Secure Boot accepts it.
#[test]
fn a_leftover_driver_is_judged_by_its_signature() {
    let catalogue = catalogue();
    let leftover = "nvidia-rpmfusion";
    let there = || machine(&catalogue, RTX_5090, None, &[leftover]);
    let refused = there().command(DRIVER_SIGNATURE_CHECK, 1, "");
    let expected = because(&[(leftover, NotReadyReason::UnknownSigner)]);
    assert_eq!(too_early(&plan(&catalogue, &refused, &[])), expected);
    let accepted = there().command(DRIVER_SIGNATURE_CHECK, 0, "");
    says_to_restore(&plan(&catalogue, &accepted, &[]));
}

/// The personal key of an older Pixodrome is still there, but the factory keys erase it: what it
/// signed does not count, not even if the firmware still has it.
#[test]
fn a_former_personal_key_counts_for_nothing() {
    let catalogue = catalogue();
    let with_key = |machine: FakeMachine| {
        let machine = machine.personal_key();
        let machine = machine.command(FORMER_KEY_KERNELS_CHECK, 0, "");
        having(&catalogue, machine, &[FORMER_PERSONAL_KEY])
    };
    let there = [LTO, DEFAULT];
    let first = with_key(machine(&catalogue, RADEON, None, &there));
    let analysis = analyse(&first).unwrap();
    assert_eq!(analysis.detection(Detection::PersonalKey), Answer::No);
    let first = plan(&catalogue, &first, &[]);
    assert_eq!(to_run(&first), [FEDORA]);
    too_early(&first);
    let leftovers = first.leftovers.iter().map(|l| l.leftover.id.as_str());
    assert_eq!(Vec::from_iter(leftovers), [FORMER_PERSONAL_KEY]);
    let is_former = |w: &&Warning| matches!(w, Warning::FormerPersonalKey { .. });
    assert_eq!(first.warnings.iter().find(is_former), None);

    // Nor does the root helper take this signature for a good one.
    let machine_with_key = with_key(machine(&catalogue, RADEON, None, &[LTO]));
    assert!(!refusals(&catalogue, &machine_with_key, &[DEFAULT]).is_empty());

    // With the local key, nothing needs it any more.
    let there = [LTO, LOCAL_SIGNING, DEFAULT];
    let ready = plan(
        &catalogue,
        &with_key(confirmed(&catalogue, RADEON, &there)),
        &[],
    );
    let restore = Warning::TurnSecureBootBackOn {
        erases: Some(FORMER_PERSONAL_KEY.into()),
        refused: None,
    };
    assert!(ready.warnings.contains(&restore), "{:?}", ready.warnings);
}

/// The protected games, from a computer whose MOK list they refuse: the local key goes first, then
/// the entry comes, and the factory keys are last.
#[test]
fn the_way_back_to_the_protected_games_comes_before_the_factory_keys() {
    let catalogue = catalogue();
    let removal = "akmods-key-removal";
    let with_tpm = |machine: FakeMachine| {
        machine
            .dir("/sys/class/tpm", &["tpm0"])
            .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
            .dir("/sys/class/iommu", &["ivhd0"])
    };
    let first = with_tpm(confirmed(&catalogue, RADEON, &[]));
    let first = plan(&catalogue, &first, &[removal]);
    assert_eq!(to_run(&first), [FEDORA, removal]);
    let pending = [
        (FEDORA, NotReadyReason::RestartFirst),
        (removal, NotReadyReason::RestartFirst),
    ];
    assert_eq!(too_early(&first), because(&pending));
    let later = |w: &Warning| matches!(w, Warning::EacEntryLater { .. });
    assert!(first.warnings.iter().any(later));

    let second = with_tpm(machine(&catalogue, RADEON, None, &[FEDORA]));
    let second = plan(&catalogue, &second, &[]);
    assert!(second.ids_to_run().contains(&ENTRY));
    says_to_restore(&second);
}

/// Another unknown key, or a list that nobody can read here, changes nothing to what starts.
#[test]
fn an_unknown_key_prevents_nothing() {
    let catalogue = catalogue();
    let machine = machine(&catalogue, RADEON, Some(&unknown_mok()), &[])
        .unreadable(EAC_ENTRY_BLOCKED, std::io::ErrorKind::NotFound)
        .command(LOCAL_KEY_CHECK, 126, "");
    says_to_restore(&plan(&catalogue, &machine, &[]));
}
