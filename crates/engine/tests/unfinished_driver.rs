//! What the plan of the real catalogue says of a module of the NVIDIA driver that `akmods` alone left
//! unfinished, and that it repairs it: never a cause that is not proven, and one message.

mod fake_machine;

use fake_machine::{FakeMachine, enrolled_local_key};
use pixodrome_engine::{
    Choices, DRIVER_MODULE_CHECK, KEPT_KERNEL_CHECK, OutOfSpace, Plan, UNFINISHED_DRIVER_CHECK,
    UnfinishedDriver, Warning, analyse, compute_plan, load_catalogue,
};

const DRIVER: &str = "nvidia-driver-580xx";
const SIGNED: &str = "nvidia-signed-580xx";
const OLD: &str = "7.3.9-300.fc45.x86_64";
const NEW: &str = "7.3.11-300.fc45.x86_64";
/// 2,850 and 3,000 MiB.
const SIZES: &str = "2988441600 3145728000 -";

/// "Performance" for the older cards is there, and its check fails, as `pixodrome-driver-kernel` does.
fn machine(found: &str) -> FakeMachine {
    let catalogue = load_catalogue(include_str!("../../../modifications.toml")).unwrap();
    let mut modifications = catalogue.modifications.iter();
    let driver = modifications.find(|m| m.id == DRIVER).unwrap();
    FakeMachine::fedora("45", "GNOME")
        .pci(&[("0x10de", "0x1b81", "0x030000")])
        .secure_boot(false, None)
        .other_commands(1)
        .command(DRIVER_MODULE_CHECK, 0, "")
        .command(driver.check_in_place.as_ref().unwrap(), 0, "")
        .command(driver.check_signer.as_ref().unwrap(), 0, "")
        .printing_command(UNFINISHED_DRIVER_CHECK, found)
}

/// What it runs, and what it says of the kernels and of the driver.
fn plan(machine: &FakeMachine, added: &[&str], refused: &[&str]) -> (Vec<String>, Vec<Warning>) {
    let catalogue = load_catalogue(include_str!("../../../modifications.toml")).unwrap();
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, &catalogue);
    let own = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    let choices = Choices {
        added: own(added),
        refused: own(refused),
    };
    let plan: Plan = compute_plan(&catalogue, &analysis, &choices).unwrap();
    let ids = plan.ids_to_run().into_iter().map(str::to_owned).collect();
    let mut warnings = plan.warnings;
    warnings.retain(|w| {
        matches!(
            w,
            Warning::DriverUnfinished { .. }
                | Warning::DriverModuleMissing { .. }
                | Warning::KernelKept { .. }
                | Warning::OlderKernelPossible(_)
        )
    });
    (ids, warnings)
}

fn too_small(starts: Option<&str>) -> UnfinishedDriver {
    UnfinishedDriver {
        kernel: if starts.is_some() { NEW } else { OLD }.into(),
        starts: starts.map(str::to_owned),
        is_cut_short: true,
        cause: Some(OutOfSpace::TmpTooSmall {
            size: 2_988_441_600,
        }),
        needed: 3_145_728_000,
        free_on_disk: None,
    }
}

fn told(unfinished: UnfinishedDriver) -> Vec<Warning> {
    vec![Warning::DriverUnfinished {
        unfinished,
        repair: Some(DRIVER.into()),
    }]
}

#[test]
fn the_plan_repairs_the_kernel_that_waits_and_says_why_once() {
    let found = format!("{NEW} {OLD} cut-short /tmp {SIZES}\n");
    let (ids, warnings) = plan(&machine(&found), &[], &[]);
    assert!(ids.contains(&DRIVER.into()), "{ids:?}");
    assert_eq!(warnings, told(too_small(Some(OLD))));
    // Even if the script of the kept kernel said the same.
    let kept = format!("{OLD} {NEW} 580.196.11\n");
    let machine = machine(&found).printing_command(KEPT_KERNEL_CHECK, &kept);
    assert_eq!(plan(&machine, &[], &[]).1, told(too_small(Some(OLD))));
}

#[test]
fn only_what_is_proven_is_the_cause() {
    let size = 9_437_184_000_u64;
    for (state, cause, free) in [
        ("cut-short - 2988441600 3145728000 -", None, None),
        (
            "cut-short /tmp 9437184000 3145728000 -",
            Some(OutOfSpace::TmpFull),
            None,
        ),
        (
            "cut-short /var/tmp 9437184000 3145728000 1000",
            Some(OutOfSpace::DiskFull),
            Some(1000),
        ),
    ] {
        assert!(state.contains("2988441600") || state.contains(&size.to_string()));
        let (_, warnings) = plan(&machine(&format!("{NEW} {OLD} {state}\n")), &[], &[]);
        let expected = UnfinishedDriver {
            cause,
            free_on_disk: free,
            ..too_small(Some(OLD))
        };
        assert_eq!(warnings, told(expected), "{state}");
    }
}

#[test]
fn nothing_is_said_without_an_answer() {
    for found in [
        String::new(),
        format!("{NEW} {OLD} cut-short /tmp 2988441600\n"),
        format!("{NEW} {OLD} cut-short /home {SIZES}\n"),
        format!("{NEW} {OLD} perhaps /tmp {SIZES}\n"),
    ] {
        let (_, warnings) = plan(&machine(&found), &[], &[]);
        let is_about_it = |w: &Warning| matches!(w, Warning::DriverUnfinished { .. });
        assert!(!warnings.iter().any(is_about_it), "{found}");
    }
}

/// The kernel in use: the first warning says why it lacks its module.
#[test]
fn the_kernel_in_use_has_the_reason_in_its_own_warning() {
    let machine = |state: &str| {
        let found = format!("{OLD} - {state} /tmp {SIZES}\n");
        machine(&found).command(DRIVER_MODULE_CHECK, 1, "")
    };
    let (ids, warnings) = plan(&machine("cut-short"), &[], &[]);
    assert!(ids.contains(&DRIVER.into()), "{ids:?}");
    let [
        Warning::DriverModuleMissing {
            repair,
            unfinished,
            older_kernel: None,
            ..
        },
    ] = &warnings[..]
    else {
        panic!("{warnings:?}");
    };
    assert_eq!(repair.as_deref(), Some(DRIVER));
    assert_eq!(*unfinished, Some(too_small(None)));

    // It was never built for this kernel: perhaps it cannot be, even with enough space.
    let (_, warnings) = plan(&machine("not-built"), &[], &[]);
    assert!(
        matches!(
            &warnings[..],
            [Warning::DriverModuleMissing {
                older_kernel: Some(_),
                unfinished: Some(_),
                ..
            }]
        ),
        "{warnings:?}"
    );
}

#[test]
fn the_choices_of_the_user_change_what_repairs_it() {
    let found = format!("{NEW} {OLD} cut-short /tmp {SIZES}\n");
    // Another driver comes in its place.
    assert_eq!(plan(&machine(&found), &[SIGNED], &[]).1, []);
    let (ids, warnings) = plan(&machine(&found), &[], &[DRIVER]);
    assert!(!ids.contains(&DRIVER.into()));
    let expected = vec![Warning::DriverUnfinished {
        unfinished: too_small(Some(OLD)),
        repair: None,
    }];
    assert_eq!(warnings, expected);
}

/// With Secure Boot, the local key that signs it is enrolled: nothing else is needed.
#[test]
fn it_is_repaired_with_secure_boot_too() {
    let found = format!("{NEW} {OLD} cut-short /tmp {SIZES}\n");
    let machine = machine(&found)
        .secure_boot(true, Some(&enrolled_local_key()))
        .local_key();
    let (ids, warnings) = plan(&machine, &[], &[]);
    assert!(ids.contains(&DRIVER.into()), "{ids:?}");
    assert_eq!(warnings, told(too_small(Some(OLD))));
}
