//! When the plan of the real catalogue says that the kernel of the driver "Protected Games" is
//! still the one of the former version of Fedora, after a release upgrade.

mod fake_machine;

use fake_machine::FakeMachine;
use pixodrome_engine::KernelReplacement::{InThisPlan, LeftOut, NoneYet, Unknown};
use pixodrome_engine::{
    Choices, KernelReplacement, SIGNED_DRIVER_IMAGE_CHECK, SIGNED_DRIVER_KERNEL, Warning, analyse,
    compute_plan, load_catalogue,
};

const RADEON_RX_7900: (&str, &str, &str) = ("0x1002", "0x744c", "0x030000");
const RTX_5090: (&str, &str, &str) = ("0x10de", "0x2b85", "0x030000");
const GTX_1070: (&str, &str, &str) = ("0x10de", "0x1b81", "0x030000");
const OPEN: &str = "/usr/libexec/pixodrome/pixodrome-nvidia-signed check open";
const LTS: &str = "/usr/libexec/pixodrome/pixodrome-nvidia-signed check lts";
const FORMER: &str = "7.3.9-300.fc44.x86_64";

/// What the plan says of this kernel: what replaces it.
fn told(machine: &FakeMachine, added: &[&str], refused: &[&str]) -> Option<KernelReplacement> {
    let catalogue = load_catalogue(include_str!("../../../modifications.toml")).unwrap();
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, &catalogue);
    let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    let choices = Choices {
        added: owned(added),
        refused: owned(refused),
    };
    let plan = compute_plan(&catalogue, &analysis, &choices).unwrap();
    let mut told = plan.warnings.into_iter().filter_map(|warning| {
        let Warning::KernelOfFormerFedora { left, replacement } = warning else {
            return None;
        };
        assert_eq!(
            (left.kernel.as_str(), left.kernel_fedora, left.fedora),
            (FORMER, 44, 45)
        );
        Some(replacement)
    });
    let first = told.next();
    assert_eq!(told.next(), None);
    first
}

/// Fedora 45 with "Protected Games" on this kernel. `check` is the one of its series: what it
/// answers, then what the image alone does.
fn machine(
    card: (&str, &str, &str),
    kernel: &str,
    check: &str,
    [state, image]: [i32; 2],
) -> FakeMachine {
    FakeMachine::fedora("45", "GNOME")
        .pci(&[card])
        .secure_boot(true, None)
        .other_commands(1)
        .printing_command(SIGNED_DRIVER_KERNEL, &format!("{kernel}\n"))
        .command(check, state, "")
        .command(SIGNED_DRIVER_IMAGE_CHECK, image, "")
}

#[test]
fn the_kernel_of_the_former_version_is_always_told() {
    for (card, check) in [(RTX_5090, OPEN), (GTX_1070, LTS)] {
        let machine = |answers| machine(card, FORMER, check, answers);
        assert_eq!(told(&machine([10, 10]), &[], &[]), Some(InThisPlan));
        for (state, replacement, about) in [
            (0, NoneYet, "the kernel of the image is older"),
            (11, Unknown, "without the network"),
            (12, Unknown, "without an image for this version"),
        ] {
            let told = |answers| told(&machine(answers), &[], &[]);
            assert_eq!(told([state, state]), Some(replacement), "{about}");
            // Only what an older version of Pixodrome installed with it is late.
            assert_eq!(told([10, state]), Some(replacement), "{about}");
        }
        // The network answers too late to say whether the driver has an update, or what it is.
        for (slow, answers) in [(check, [0, 0]), (SIGNED_DRIVER_IMAGE_CHECK, [10, 0])] {
            let slow = machine(answers).failing_command(slow, std::io::ErrorKind::TimedOut);
            assert_eq!(told(&slow, &[], &[]), Some(Unknown));
        }
    }
}

#[test]
fn a_plan_without_this_driver_does_not_replace_it() {
    let machine = machine(RTX_5090, FORMER, OPEN, [10, 10]);
    assert_eq!(told(&machine, &[], &["nvidia-signed"]), Some(LeftOut));
}

#[test]
fn nothing_is_told_of_a_kernel_of_this_version() {
    for kernel in [
        "7.3.9-300.fc45.x86_64",
        "7.3.9-300.fc46.x86_64",
        "unknown",
        "",
    ] {
        let machine = machine(RTX_5090, kernel, OPEN, [10, 10]);
        assert_eq!(told(&machine, &[], &[]), None, "{kernel}");
    }
}

#[test]
fn nothing_is_told_without_this_driver() {
    // "Performance", or a new installation.
    let without = machine(RTX_5090, FORMER, OPEN, [1, 1]).command(SIGNED_DRIVER_KERNEL, 1, "");
    assert_eq!(told(&without, &[], &[]), None);
    // This plan puts "Performance" in its place, which leaves the kernel to the updates of Fedora.
    let machine = machine(RTX_5090, FORMER, OPEN, [10, 10]).secure_boot(false, None);
    assert_eq!(told(&machine, &["nvidia-driver"], &[]), None);
}

#[test]
fn nothing_is_told_without_an_nvidia_card() {
    let machine = machine(RADEON_RX_7900, FORMER, OPEN, [10, 10]);
    assert_eq!(told(&machine, &[], &[]), None);
}
