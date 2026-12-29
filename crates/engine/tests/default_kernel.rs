//! What the plan of the real catalogue says when the startup menu ignores the default
//! kernel, and only then.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Catalogue, Choices, Warning, analyse, compute_plan, load_catalogue, precautions,
};

const SETTINGS: &str = "/etc/default/grub";
const RADEON_RX_7900: (&str, &str, &str) = ("0x1002", "0x744c", "0x030000");
const RTX_5090: (&str, &str, &str) = ("0x10de", "0x2b85", "0x030000");
const GTX_1070: (&str, &str, &str) = ("0x10de", "0x1b81", "0x030000");
const V3_FLAGS: &str = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 \
    abm avx avx2 bmi1 bmi2 f16c fma movbe xsave";
const CACHYOS: &str = "kernel-cachyos-default";
const KERNEL: &str = "kernel-cachyos-lto";
const FEDORA: &str = "kernel-fedora-default";

fn catalogue() -> Catalogue {
    load_catalogue(include_str!("../../../modifications.toml")).unwrap()
}

/// With nothing applied.
fn machine(card: (&str, &str, &str), secure_boot: bool) -> FakeMachine {
    FakeMachine::fedora("45", "GNOME")
        .pci(&[card])
        .file("/proc/cpuinfo", &format!("flags : {V3_FLAGS}\n"))
        .secure_boot(secure_boot, None)
        .other_commands(1)
}

/// Where the menu always starts its first entry.
fn ignoring(card: (&str, &str, &str), secure_boot: bool) -> FakeMachine {
    machine(card, secure_boot).file(SETTINGS, "GRUB_DEFAULT=0\n")
}

fn choices(added: &[&str], refused: &[&str]) -> Choices {
    let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    Choices {
        added: owned(added),
        refused: owned(refused),
    }
}

/// The warnings about the default kernel.
fn told(machine: &FakeMachine, added: &[&str], refused: &[&str]) -> Vec<Warning> {
    let catalogue = catalogue();
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, &catalogue);
    let plan = compute_plan(&catalogue, &analysis, &choices(added, refused)).unwrap();
    about_the_default_kernel(plan.warnings)
}

fn about_the_default_kernel(mut warnings: Vec<Warning>) -> Vec<Warning> {
    warnings.retain(|warning| {
        matches!(
            warning,
            Warning::DefaultKernelIgnored { .. } | Warning::DefaultKernelUnknown { .. }
        )
    });
    warnings
}

fn ignored(driver: Option<&str>, kernel_choice: Option<&str>) -> Vec<Warning> {
    vec![Warning::DefaultKernelIgnored {
        driver: driver.map(str::to_owned),
        kernel_choice: kernel_choice.map(str::to_owned),
    }]
}

#[test]
fn tells_what_needs_a_menu_that_follows_the_default_kernel() {
    let amd = ignoring(RADEON_RX_7900, false);
    assert_eq!(told(&amd, &[KERNEL], &[]), ignored(None, Some(CACHYOS)));
    assert_eq!(told(&amd, &[FEDORA], &[]), ignored(None, Some(FEDORA)));

    // Each driver, even alone.
    let kernels = &[CACHYOS][..];
    for (card, secure_boot, added, driver) in [
        (RTX_5090, false, None, "nvidia-driver"),
        (GTX_1070, false, None, "nvidia-driver-580xx"),
        (RTX_5090, true, None, "nvidia-signed"),
        (GTX_1070, true, None, "nvidia-signed-580xx"),
        (RTX_5090, false, Some("nvidia-signed"), "nvidia-signed"),
    ] {
        let added: Vec<_> = added.into_iter().collect();
        let told = told(&ignoring(card, secure_boot), &added, kernels);
        assert_eq!(told, ignored(Some(driver), None), "{driver}");
    }
    let both = told(&ignoring(RTX_5090, false), &[KERNEL], &[]);
    assert_eq!(both, ignored(Some("nvidia-driver"), Some(CACHYOS)));
}

#[test]
fn says_nothing_without_a_reason() {
    // Nothing in this plan chooses the default kernel.
    let amd = ignoring(RADEON_RX_7900, false);
    assert_eq!(told(&amd, &[], &[]), []);
    assert_eq!(told(&amd, &[KERNEL], &[CACHYOS]), []);
    // The menu follows it.
    assert_eq!(told(&machine(RTX_5090, false), &[], &[]), []);
}

/// The next kernels depend on it too.
#[test]
fn tells_it_again_once_the_choice_is_done() {
    let catalogue = catalogue();
    let checks = catalogue.modifications.iter();
    let checks = checks.filter(|m| [KERNEL, CACHYOS].contains(&m.id.as_str()));
    let done = checks.fold(ignoring(RADEON_RX_7900, false), |machine, m| {
        machine.command(m.check.as_ref().unwrap(), 0, "")
    });
    assert_eq!(told(&done, &[], &[]), ignored(None, Some(CACHYOS)));
}

#[test]
fn an_unreadable_setting_is_neither_a_yes_nor_a_no() {
    let hidden = |card| machine(card, false).unreadable(SETTINGS, ErrorKind::PermissionDenied);
    let unknown = Warning::DefaultKernelUnknown {
        driver: Some("nvidia-driver".into()),
        kernel_choice: Some(CACHYOS.into()),
    };
    assert_eq!(told(&hidden(RTX_5090), &[KERNEL], &[]), [unknown]);
    assert_eq!(told(&hidden(RADEON_RX_7900), &[KERNEL], &[CACHYOS]), []);
}

/// The kernel of Fedora comes back by default before Secure Boot is turned on, which refuses
/// the one of CachyOS. A menu that ignores it could start that one all the same.
#[test]
fn the_precautions_before_secure_boot_tell_it_too() {
    let catalogue = catalogue();
    let check = |id: &str| {
        let mut modifications = catalogue.modifications.iter();
        let modification = modifications.find(|m| m.id == id).unwrap();
        modification.check.clone().unwrap()
    };
    let with_cachyos =
        || ignoring(RADEON_RX_7900, false).command(&check("kernel-cachyos-lto"), 0, "");
    let before = |machine: &FakeMachine| {
        let mut analysis = analyse(machine).unwrap();
        analysis.check_states(machine, &catalogue);
        let plan = compute_plan(&catalogue, &analysis, &Choices::default()).unwrap();
        let before = precautions(&catalogue, &analysis, &Choices::default(), &plan).unwrap();
        (before.plan.ids_to_run().len(), before.plan.warnings)
    };
    let expected = ignored(None, Some(FEDORA));
    assert_eq!(before(&with_cachyos()), (1, expected.clone()));
    // Nothing to run any more, but the menu still ignores it.
    let done = with_cachyos().command(&check(FEDORA), 0, "");
    assert_eq!(before(&done), (0, expected));
    let without_cachyos = ignoring(RADEON_RX_7900, false);
    assert_eq!(before(&without_cachyos), (0, vec![]));
}
