//! What the plan of the real catalogue says of an older kernel of Fedora, that the NVIDIA
//! driver "Performance" may need: before, that it may come, and after, that it is kept.

mod fake_machine;

use fake_machine::{FakeMachine, enrolled_local_key, unknown_mok};
use pixodrome_engine::{
    Catalogue, Choices, DRIVER_SIGNATURE_CHECK, FEDORA_SIGNATURE_CHECK, KEPT_KERNEL_CHECK,
    KeptKernel, OlderKernelPossible, Warning, analyse, compute_plan, load_catalogue,
};

const RADEON_RX_7900: (&str, &str, &str) = ("0x1002", "0x744c", "0x030000");
const RTX_5090: (&str, &str, &str) = ("0x10de", "0x2b85", "0x030000");
const GTX_1070: (&str, &str, &str) = ("0x10de", "0x1b81", "0x030000");
const DRIVER: &str = "nvidia-driver-580xx";
const SIGNED: &str = "nvidia-signed-580xx";
const FOUND: &str = "7.2.15-300.fc45.x86_64 7.4.0-300.fc45.x86_64 580.196.11\n";

fn catalogue() -> Catalogue {
    load_catalogue(include_str!("../../../modifications.toml")).unwrap()
}

/// With nothing applied.
fn machine(card: (&str, &str, &str)) -> FakeMachine {
    FakeMachine::fedora("45", "GNOME")
        .pci(&[card])
        .secure_boot(false, None)
        .other_commands(1)
}

/// With "Performance" for the older cards, and what the script says of the kept kernel.
fn with_driver(found: &str) -> FakeMachine {
    done(machine(GTX_1070), DRIVER).printing_command(KEPT_KERNEL_CHECK, found)
}

fn done(machine: FakeMachine, id: &str) -> FakeMachine {
    let catalogue = catalogue();
    let mut modifications = catalogue.modifications.iter();
    let modification = modifications.find(|m| m.id == id).unwrap();
    let machine = machine.command(modification.check.as_ref().unwrap(), 0, "");
    match &modification.check_in_place {
        Some(check) => machine.command(check, 0, ""),
        None => machine,
    }
}

/// The warnings about an older kernel.
fn told(machine: &FakeMachine, added: &[&str], refused: &[&str]) -> Vec<Warning> {
    let catalogue = catalogue();
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, &catalogue);
    let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    let choices = Choices {
        added: owned(added),
        refused: owned(refused),
    };
    let mut warnings = compute_plan(&catalogue, &analysis, &choices)
        .unwrap()
        .warnings;
    warnings.retain(|w| {
        matches!(
            w,
            Warning::OlderKernelPossible { .. } | Warning::KernelKept { .. }
        )
    });
    warnings
}

fn possible(driver: &str, protected_games: &[&str]) -> Vec<Warning> {
    vec![Warning::OlderKernelPossible(OlderKernelPossible {
        driver: driver.into(),
        protected_games: protected_games.iter().map(|id| id.to_string()).collect(),
    })]
}

fn kept(protected_games: &[&str]) -> Vec<Warning> {
    vec![Warning::KernelKept {
        kept: KeptKernel {
            kernel: "7.2.15-300.fc45.x86_64".into(),
            newest: "7.4.0-300.fc45.x86_64".into(),
            driver_version: "580.196.11".into(),
        },
        protected_games: protected_games.iter().map(|id| id.to_string()).collect(),
    }]
}

#[test]
fn an_older_kernel_is_announced_only_with_performance() {
    assert_eq!(
        told(&machine(GTX_1070), &[], &[]),
        possible(DRIVER, &[SIGNED])
    );
    assert_eq!(
        told(&machine(RTX_5090), &[], &[]),
        possible("nvidia-driver", &["nvidia-signed"])
    );
    // "Protected Games" brings its own kernel.
    assert_eq!(told(&machine(GTX_1070), &[SIGNED], &[]), []);
    assert_eq!(told(&machine(GTX_1070), &[], &[DRIVER]), []);
    assert_eq!(told(&machine(RADEON_RX_7900), &[], &[]), []);
}

#[test]
fn a_kept_kernel_is_explained_in_one_message() {
    assert_eq!(told(&with_driver(FOUND), &[], &[]), kept(&[SIGNED]));
    // It is there whatever the user refuses.
    assert_eq!(told(&with_driver(FOUND), &[], &[DRIVER]), kept(&[SIGNED]));
}

/// The driver is there, and nothing or nobody says that a kernel is kept.
#[test]
fn nothing_is_said_without_a_kept_kernel_nor_on_a_guess() {
    assert_eq!(told(&with_driver(""), &[], &[]), []);
    assert_eq!(told(&with_driver("7.2.15-300.fc45.x86_64\n"), &[], &[]), []);
    let no_answer = with_driver(FOUND).command(KEPT_KERNEL_CHECK, 1, "");
    no_answer.print_also(KEPT_KERNEL_CHECK, FOUND);
    assert_eq!(told(&no_answer, &[], &[]), []);
}

/// Without UEFI, "Protected Games" is not possible.
#[test]
fn the_other_way_is_shown_only_if_it_is_possible_here() {
    let without_uefi = |machine: FakeMachine| {
        machine.unreadable_dir("/sys/firmware/efi", std::io::ErrorKind::NotFound)
    };
    assert_eq!(told(&without_uefi(with_driver(FOUND)), &[], &[]), kept(&[]));
    assert_eq!(
        told(&without_uefi(machine(GTX_1070)), &[], &[]),
        possible(DRIVER, &[])
    );
}

/// The plan replaces the driver for which it is kept: this is over once applied.
#[test]
fn nothing_is_said_once_the_user_chose_the_other_way() {
    assert_eq!(told(&with_driver(FOUND), &[SIGNED], &[]), []);
}

/// The plan runs "Performance" again, for its rule of the default kernel for example: only
/// what is known is said.
#[test]
fn a_kept_kernel_is_not_announced_as_only_possible() {
    let catalogue = catalogue();
    let mut modifications = catalogue.modifications.iter();
    let driver = modifications.find(|m| m.id == DRIVER).unwrap();
    let again = with_driver(FOUND).command(driver.check.as_ref().unwrap(), 1, "");
    assert_eq!(told(&again, &[], &[]), kept(&[SIGNED]));
}

/// The unknown key prevents "Protected Games", unless it is removed first.
#[test]
fn the_other_way_follows_the_keys() {
    let list = unknown_mok();
    let unknown = with_driver(FOUND).secure_boot(true, Some(&list));
    let local = with_driver(FOUND).secure_boot(true, Some(&enrolled_local_key()));
    for machine in [unknown, local.local_key()] {
        assert_eq!(told(&machine, &[], &[]), kept(&[SIGNED]));
    }
}

/// With Secure Boot, "Performance" only comes if the user adds it. The other way is not to
/// add both.
#[test]
fn the_other_way_is_shown_to_who_added_performance() {
    let secure = |machine: FakeMachine| machine.secure_boot(true, None);
    assert_eq!(
        told(
            &secure(machine(GTX_1070)),
            &[DRIVER, "secure-boot-mok"],
            &[]
        ),
        possible(DRIVER, &[SIGNED])
    );
    assert_eq!(
        told(&secure(with_driver(FOUND)), &[DRIVER], &[]),
        kept(&[SIGNED])
    );
    // Not to who refused it.
    assert_eq!(
        told(&machine(GTX_1070), &[DRIVER], &[SIGNED]),
        possible(DRIVER, &[])
    );
}

/// `pixodrome-driver-kernel` then downloads no kernel of Fedora, and "Protected Games" has one
/// too.
#[test]
fn nothing_is_promised_that_secure_boot_would_refuse() {
    for (secure_boot, code, is_told) in [
        (true, 0, true),
        (true, 1, false),
        (true, 126, false),
        (false, 1, true),
    ] {
        let machine = machine(GTX_1070).secure_boot(secure_boot, None).command(
            FEDORA_SIGNATURE_CHECK,
            code,
            "",
        );
        let told = told(&machine, &[DRIVER, "secure-boot-mok"], &[]);
        assert_eq!(!told.is_empty(), is_told, "{secure_boot} {code}: {told:?}");
    }
}

/// `pixodrome-kept-kernel` says nothing of a kernel whose driver is refused.
#[test]
fn a_refused_driver_is_explained_once() {
    let machine = with_driver("")
        .secure_boot(true, None)
        .command(DRIVER_SIGNATURE_CHECK, 1, "");
    let catalogue = catalogue();
    let mut analysis = analyse(&machine).unwrap();
    analysis.check_states(&machine, &catalogue);
    let plan = compute_plan(&catalogue, &analysis, &Choices::default()).unwrap();
    let about_driver = plan.warnings.iter().filter(|w| {
        matches!(
            w,
            Warning::NvidiaKeyMissing { .. }
                | Warning::KernelKept { .. }
                | Warning::OlderKernelPossible { .. }
        )
    });
    let told: Vec<_> = about_driver.collect();
    assert!(
        matches!(told[..], [Warning::NvidiaKeyMissing { .. }]),
        "{told:?}"
    );
}
