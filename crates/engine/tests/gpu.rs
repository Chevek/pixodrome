//! Which graphics cards are found, on simulated machines.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Answer, Choices, Detection, Warning, analyse, compute_plan, load_catalogue,
};

type Pci = (&'static str, &'static str, &'static str);

const HOST_BRIDGE: Pci = ("0x1022", "0x14d8", "0x060000");
// Read on the PC of the maintainer.
const RADEON_RX_7900: Pci = ("0x1002", "0x744c", "0x030000");
const RADEON_AUDIO: Pci = ("0x1002", "0xab30", "0x040300");
const RADEON_BRIDGE: Pci = ("0x1002", "0x1478", "0x060400");

fn machine(devices: &[Pci]) -> FakeMachine {
    FakeMachine::fedora("45", "GNOME").pci(devices)
}

/// The answers for AMD, recent Intel, current NVIDIA and NVIDIA 580.
fn cards(machine: &FakeMachine) -> [Answer; 4] {
    let analysis = analyse(machine).unwrap();
    [
        Detection::GpuAmd,
        Detection::GpuIntelRecent,
        Detection::GpuNvidiaCurrent,
        Detection::GpuNvidia580xx,
    ]
    .map(|detection| analysis.detection(detection))
}

use Answer::{No, Undetermined, Yes};

#[test]
fn finds_an_amd_card_among_the_other_devices() {
    let machine = machine(&[HOST_BRIDGE, RADEON_BRIDGE, RADEON_RX_7900, RADEON_AUDIO]);
    assert_eq!(cards(&machine), [Yes, No, No, No]);
}

#[test]
fn does_not_take_another_device_of_the_same_vendor_for_a_card() {
    let machine = machine(&[HOST_BRIDGE, RADEON_BRIDGE, RADEON_AUDIO]);
    assert_eq!(cards(&machine), [No; 4]);
}

const NVIDIA_AUDIO: Pci = ("0x10de", "0x10f0", "0x040300");
const RTX_5090: Pci = ("0x10de", "0x2b85", "0x030000");
const GTX_1070: Pci = ("0x10de", "0x1b81", "0x030000");
const UNLISTED_NVIDIA: Pci = ("0x10de", "0xffff", "0x030000");

#[test]
fn sorts_the_nvidia_cards_by_driver_series() {
    for (name, card, expected) in [
        ("RTX 5090", "0x2b85", [No, No, Yes, No]),
        ("GTX 1650", "0x1f82", [No, No, Yes, No]),
        // Listed only with the identifiers of its computer makers.
        ("T1000 8GB", "0x1ff0", [No, No, Yes, No]),
        // Pascal, then Maxwell.
        ("GTX 1070", "0x1b81", [No, No, No, Yes]),
        ("GT 1030", "0x1d01", [No, No, No, Yes]),
        ("GTX 970", "0x13c2", [No, No, No, Yes]),
        ("GTX 750", "0x1381", [No, No, No, Yes]),
        // Kepler, Fermi and Tesla: series 470, 390 and 340.
        ("GTX 780", "0x1004", [No; 4]),
        ("GTX 480", "0x06c0", [No; 4]),
        ("8800 GT", "0x0611", [No; 4]),
    ] {
        let machine = machine(&[HOST_BRIDGE, ("0x10de", card, "0x030000"), NVIDIA_AUDIO]);
        assert_eq!(cards(&machine), expected, "{name}");
    }
}

#[test]
fn finds_a_card_without_display_output() {
    // The second card of a laptop is a "3D controller".
    let machine = machine(&[("0x10de", "0x1c8c", "0x030200")]);
    assert_eq!(cards(&machine), [No, No, No, Yes]);
}

#[test]
fn does_not_guess_the_driver_of_an_unlisted_nvidia_card() {
    let unlisted = machine(&[HOST_BRIDGE, UNLISTED_NVIDIA]);
    assert_eq!(cards(&unlisted), [No, No, Undetermined, Undetermined]);

    // What another card proves remains certain.
    let two = machine(&[GTX_1070, UNLISTED_NVIDIA]);
    assert_eq!(cards(&two), [No, No, Undetermined, Yes]);
}

#[test]
fn finds_all_the_cards_together() {
    let machine = machine(&[RADEON_RX_7900, RTX_5090, GTX_1070]);
    assert_eq!(cards(&machine), [Yes, No, Yes, Yes]);
}

#[test]
fn keeps_only_the_intel_cards_of_the_media_driver() {
    for (name, card, expected) in [
        ("Arc A770", "0x56a0", Yes),
        ("Iris Xe of Tiger Lake", "0x9a49", Yes),
        ("UHD Graphics 630 of Coffee Lake", "0x3e92", Yes),
        ("HD Graphics 5500 of Broadwell", "0x1616", Yes),
        ("HD Graphics 4600 of Haswell", "0x0412", No),
        ("HD Graphics 4000 of Ivy Bridge", "0x0166", No),
    ] {
        let machine = machine(&[("0x8086", card, "0x030000")]);
        assert_eq!(cards(&machine), [No, expected, No, No], "{name}");
    }
}

#[test]
fn finds_every_intel_card_whatever_its_age() {
    const DEVICE: &str = "/sys/bus/pci/devices/0000:00:00.0";
    let intel = |machine: &FakeMachine| {
        let analysis = analyse(machine).unwrap();
        analysis.detection(Detection::GpuIntel)
    };
    for (name, card, expected) in [
        ("Arc A770", ("0x8086", "0x56a0", "0x030000"), Yes),
        (
            "HD Graphics 4600 of Haswell",
            ("0x8086", "0x0412", "0x030000"),
            Yes,
        ),
        ("GMA 950", ("0x8086", "0x27a2", "0x030000"), Yes),
        (
            "a card newer than every list",
            ("0x8086", "0xffff", "0x038000"),
            Yes,
        ),
        (
            "a network card of Intel",
            ("0x8086", "0x15f3", "0x020000"),
            No,
        ),
        ("an AMD card", RADEON_RX_7900, No),
    ] {
        assert_eq!(intel(&machine(&[HOST_BRIDGE, card])), expected, "{name}");
    }
    let hide = |card, file: &str| {
        let path = format!("{DEVICE}/{file}");
        intel(&machine(&[card]).unreadable(&path, ErrorKind::PermissionDenied))
    };
    let haswell = ("0x8086", "0x0412", "0x030000");
    // The vendor is enough.
    assert_eq!(hide(haswell, "device"), Yes);
    assert_eq!(hide(haswell, "vendor"), Undetermined);
    assert_eq!(hide(haswell, "class"), Undetermined);
    let hidden = FakeMachine::fedora("45", "GNOME");
    assert_eq!(intel(&hidden), Undetermined);
}

#[test]
fn offers_opencl_only_to_the_intel_cards_of_its_runtime() {
    let catalogue = load_catalogue(include_str!("../../../modifications.toml")).unwrap();
    // The first two come from the list of supported platforms of Intel, the
    // others from its list of legacy platforms.
    for (name, card, expected) in [
        ("Arc A770", "0x56a0", Yes),
        ("Iris Xe of Tiger Lake", "0x9a49", Yes),
        ("Iris Plus Graphics G7 of Ice Lake", "0x8a52", No),
        ("UHD Graphics 630 of Coffee Lake", "0x3e92", No),
        ("HD Graphics 5500 of Broadwell", "0x1616", No),
    ] {
        let analysis = analyse(&machine(&[("0x8086", card, "0x030000")])).unwrap();
        assert_eq!(
            analysis.detection(Detection::GpuIntelOpencl),
            expected,
            "{name}"
        );
        // The video driver suits them all.
        assert_eq!(analysis.detection(Detection::GpuIntelRecent), Yes, "{name}");
        let plan = compute_plan(&catalogue, &analysis, &Choices::default()).unwrap();
        let retained = |id| plan.retained.iter().any(|r| r.modification.id == id);
        assert!(retained("intel-codecs"), "{name}");
        assert_eq!(retained("intel-opencl"), expected == Yes, "{name}");
    }
}

/// The nodes of this computer, by the version of their chip as the kernel writes it. 0 is the processor.
fn rocm(versions: &[u32]) -> Answer {
    let analysis = analyse(&machine(&[RADEON_RX_7900]).amd_chips(versions)).unwrap();
    analysis.detection(Detection::GpuAmdRocm)
}

/// The versions come from `device.cpp` of ROCm 7.2.2 and from `kfd_device.c` of the kernel 7.3.
#[test]
fn offers_rocm_only_to_the_amd_chips_that_it_accepts() {
    for (name, versions, expected) in [
        (
            "RX 7900 XTX, and the chip of a Ryzen",
            &[0, 110_000, 100_306][..],
            Yes,
        ),
        ("RX 480", &[0, 80_003], Yes),
        ("RX 5700 XT", &[0, 100_100], Yes),
        ("RX 9070 XT", &[0, 120_001], Yes),
        ("R9 290", &[0, 70_001], No),
        (
            "R9 290, next to the chip of a Ryzen",
            &[0, 70_001, 100_306],
            Yes,
        ),
        // The kernel makes no node for the oldest ones.
        ("HD 7850", &[0], No),
        ("a chip newer than the list", &[0, 130_000], Undetermined),
        (
            "a chip that this ROCm does not know yet",
            &[0, 110_504],
            Undetermined,
        ),
        (
            "a new one, next to the chip of a Ryzen",
            &[0, 130_000, 100_306],
            Yes,
        ),
        (
            "a new one, next to an old one",
            &[0, 130_000, 70_001],
            Undetermined,
        ),
    ] {
        assert_eq!(rocm(versions), expected, "{name}");
    }

    let catalogue = load_catalogue(include_str!("../../../modifications.toml")).unwrap();
    for (versions, comes) in [(&[0, 110_000][..], true), (&[0], false)] {
        let machine = machine(&[RADEON_RX_7900]).amd_chips(versions);
        let analysis = analyse(&machine).unwrap();
        let plan = compute_plan(&catalogue, &analysis, &Choices::default()).unwrap();
        let retained = |id| plan.retained.iter().any(|r| r.modification.id == id);
        assert_eq!(retained("rocm"), comes);
        // The rest does not depend on it.
        assert!(retained("amd-codecs") && retained("lact"));
    }
}

#[test]
fn never_says_that_rocm_refuses_a_card_that_it_cannot_judge() {
    const NODES: &str = "/sys/class/kfd/kfd/topology/nodes";
    const DRIVER: &str = "/sys/bus/pci/devices/0000:00:00.0/driver";
    let rocm = |machine: &FakeMachine| {
        let analysis = analyse(machine).unwrap();
        analysis.detection(Detection::GpuAmdRocm)
    };
    let radeon = || machine(&[RADEON_RX_7900]);
    let denied = ErrorKind::PermissionDenied;
    // Started with nomodeset, for example.
    let without_driver = radeon().unreadable_dir(DRIVER, ErrorKind::NotFound);
    assert_eq!(rocm(&without_driver), Undetermined);
    assert_eq!(rocm(&radeon().unreadable_dir(NODES, denied)), Undetermined);
    let hidden = radeon().unreadable(&format!("{NODES}/1/properties"), denied);
    assert_eq!(rocm(&hidden), Undetermined);
    // Its driver works, and makes no such nodes.
    let no_nodes = radeon().unreadable_dir(NODES, ErrorKind::NotFound);
    assert_eq!(rocm(&no_nodes), No);

    assert_eq!(rocm(&machine(&[RTX_5090])), No);
    assert_eq!(rocm(&FakeMachine::fedora("45", "GNOME")), Undetermined);
}

#[test]
fn finds_both_cards_of_a_laptop() {
    let machine = machine(&[
        ("0x8086", "0x9a49", "0x030000"),
        ("0x10de", "0x1f99", "0x030200"),
    ]);
    assert_eq!(cards(&machine), [No, Yes, Yes, No]);
}

#[test]
fn never_answers_no_for_what_it_cannot_read() {
    const DEVICE: &str = "/sys/bus/pci/devices/0000:00:00.0";
    let hide = |card, file: &str| {
        machine(&[card]).unreadable(&format!("{DEVICE}/{file}"), ErrorKind::PermissionDenied)
    };
    let uhd_630 = ("0x8086", "0x3e92", "0x030000");
    let all = [Undetermined; 4];
    assert_eq!(cards(&hide(RADEON_RX_7900, "class")), all);
    assert_eq!(cards(&hide(RADEON_RX_7900, "vendor")), all);
    let nvidia = [No, No, Undetermined, Undetermined];
    assert_eq!(cards(&hide(GTX_1070, "device")), nvidia);
    let intel = [No, Undetermined, No, No];
    assert_eq!(cards(&hide(uhd_630, "device")), intel);
    let analysis = analyse(&hide(uhd_630, "device")).unwrap();
    let opencl = analysis.detection(Detection::GpuIntelOpencl);
    assert_eq!(opencl, Undetermined);

    let hidden = FakeMachine::fedora("45", "GNOME")
        .unreadable_dir("/sys/bus/pci/devices", ErrorKind::PermissionDenied);
    assert_eq!(cards(&hidden), all);
}

#[test]
fn warns_about_an_nvidia_card_too_old_for_every_driver() {
    const GTX_780: Pci = ("0x10de", "0x1004", "0x030000");
    let source = include_str!("../../../modifications.toml");
    let catalogue = load_catalogue(source).unwrap();
    for (cards, expected) in [
        (&[GTX_780, NVIDIA_AUDIO][..], &[Warning::NvidiaTooOld][..]),
        (&[RADEON_RX_7900, GTX_780], &[Warning::NvidiaTooOld]),
        (&[GTX_1070], &[]),
        (&[UNLISTED_NVIDIA], &[]),
        (&[RADEON_RX_7900], &[]),
    ] {
        let analysis = analyse(&machine(cards)).unwrap();
        let plan = compute_plan(&catalogue, &analysis, &Choices::default()).unwrap();
        assert_eq!(plan.warnings, expected, "{cards:?}");
        if cards.contains(&GTX_780) {
            let mut ids = plan.retained.iter().map(|r| r.modification.id.as_str());
            assert!(!ids.any(|id| id.starts_with("nvidia")), "{cards:?}");
        }
    }
}
