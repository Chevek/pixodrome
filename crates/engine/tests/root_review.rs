//! What the root helper refuses about the kernel, the driver and the key, with the real catalogue. A
//! modified interface can send any list: no plan gives those that are here. One test for each reason,
//! and what stays accepted because nothing is lost. `decision/acceptance.rs` tries the lists of
//! every decision, on every computer.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::{FakeMachine, enrolled_local_key, unknown_mok};
use pixodrome_engine::{
    Catalogue, DRIVER_ELSEWHERE_CHECK, DRIVER_MODULE_CHECK, DRIVER_MODULE_KERNELS,
    DRIVER_SIGNATURE_CHECK, Detection, EXPECTED_RESTART, Machine, Objection, analyse,
    load_catalogue, objections,
};

const KEY: &str = "secure-boot-mok";
const UBLUE: &str = "universal-blue-key";
const FEDORA: &str = "kernel-fedora-default";
const CACHYOS_DEFAULT: &str = "kernel-cachyos-default";
const REMOVAL: &str = "akmods-key-removal";
const SIGNING: &str = "kernel-cachyos-local-signing";
const EAC: &str = "eac-boot-entry";
const LTO: &str = "kernel-cachyos-lto";
const RPM_FUSION: &str = "nvidia-rpmfusion";

const RADEON: (&str, &str) = ("0x1002", "0x744c");
const RTX_5090: (&str, &str) = ("0x10de", "0x2b85");
const GTX_1070: (&str, &str) = ("0x10de", "0x1b81");
const GTX_780: (&str, &str) = ("0x10de", "0x1004");
/// "Protected Games", "Performance", and the CachyOS kernel that goes with it.
const NVIDIA: [((&str, &str), [&str; 3]); 2] = [
    (
        RTX_5090,
        ["nvidia-signed", "nvidia-driver", "kernel-cachyos-gcc"],
    ),
    (
        GTX_1070,
        [
            "nvidia-signed-580xx",
            "nvidia-driver-580xx",
            "kernel-cachyos-lts",
        ],
    ),
];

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

/// With Secure Boot, this card, a TPM 2.0 and an IOMMU. The repository of the drivers is there too.
fn machine(card: (&str, &str), there: &[&str]) -> FakeMachine {
    let flags = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma \
                 movbe xsave";
    let bare = FakeMachine::fedora("45", "KDE")
        .pci(&[(card.0, card.1, "0x030000")])
        .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
        .dir("/sys/class/tpm", &["tpm0"])
        .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
        .dir("/sys/class/iommu", &["ivhd0"])
        .secure_boot(true, None)
        .other_commands(1);
    let catalogue = catalogue();
    let there = there.iter().chain(&["terra"]);
    there.fold(bare, |machine, id| {
        machine.command(&check(&catalogue, id), 0, "")
    })
}

/// The user confirmed the local key.
fn enrolled(machine: FakeMachine) -> FakeMachine {
    machine
        .secure_boot(true, Some(&enrolled_local_key()))
        .local_key()
        .command(&check(&catalogue(), KEY), 0, "")
}

/// Earlier applications asked for these, and the computer has not restarted.
fn awaiting(machine: FakeMachine, ids: &[&str]) -> FakeMachine {
    let expected = format!(r#"{{ "modifications": {ids:?} }}"#);
    machine.file(EXPECTED_RESTART, &expected)
}

/// Secure Boot refuses the driver that is there, whatever kernel starts.
fn refused_driver(machine: FakeMachine) -> FakeMachine {
    machine
        .command(DRIVER_SIGNATURE_CHECK, 1, "")
        .command(DRIVER_ELSEWHERE_CHECK, 1, "")
}

fn refusals(machine: &FakeMachine, ids: &[&str]) -> Vec<Objection> {
    let run = |script: &str, limit| machine.run(script, limit);
    objections(ids, &catalogue(), &analyse(machine).unwrap(), &run, &run)
}

fn with_computer(id: &str, with: &str) -> Objection {
    Objection::IncompatibleWithComputer {
        id: id.into(),
        with: with.into(),
    }
}

fn missing(id: &str, candidates: &[&str]) -> Objection {
    Objection::MissingPrerequisite {
        id: id.into(),
        candidates: candidates.iter().map(|id| id.to_string()).collect(),
    }
}

fn incompatible(ids: [&str; 2]) -> Objection {
    Objection::Incompatible {
        ids: ids.map(Into::into),
    }
}

fn too_early(id: &str, after: &[&str]) -> Objection {
    Objection::WrongOrder {
        id: id.into(),
        after: after.iter().map(|id| id.to_string()).collect(),
    }
}

fn awaits_local_key(id: &str) -> Objection {
    Objection::AwaitingLocalKey { id: id.into() }
}

fn awaits_universal_blue(id: &str) -> Objection {
    Objection::AwaitingUniversalBlueKey { id: id.into() }
}

fn undetermined(id: &str, detection: Detection) -> Objection {
    Objection::Undetermined {
        id: id.into(),
        detections: vec![detection],
    }
}

/// These games refuse a driver that this computer built, and this entry does not start it.
#[test]
fn the_entry_of_the_protected_games_does_not_come_next_to_a_driver_built_here() {
    for (card, [_, performance, _]) in NVIDIA {
        for driver in [performance, RPM_FUSION] {
            let machine = machine(card, &[driver]);
            assert_eq!(refusals(&machine, &[EAC]), [with_computer(EAC, driver)]);
        }
    }
    let open = machine(RTX_5090, &[]).command(&check(&catalogue(), RPM_FUSION), 126, "");
    let perhaps = Objection::PerhapsIncompatibleWithComputer {
        id: EAC.into(),
        with: RPM_FUSION.into(),
    };
    assert_eq!(refusals(&open, &[EAC]), [perhaps]);
}

/// The next start asks for this key, and the games refuse it once it is there.
#[test]
fn the_entry_of_the_protected_games_does_not_come_with_the_local_key() {
    let there = machine(RADEON, &[]);
    assert_eq!(refusals(&there, &[EAC]), []);
    let both = refusals(&there, &[KEY, EAC]);
    assert_eq!(both, [incompatible([KEY, EAC])]);
    let asked = awaiting(there.copy(), &[KEY]);
    assert_eq!(refusals(&asked, &[EAC]), [with_computer(EAC, KEY)]);
    let ruled_out = Objection::RuledOut {
        id: EAC.into(),
        detections: vec![Detection::UnknownMok],
    };
    assert_eq!(refusals(&enrolled(there), &[EAC]), [ruled_out]);
}

/// Secure Boot refuses a kernel that no enrolled key signs.
#[test]
fn a_cachyos_kernel_does_not_come_before_the_local_key_is_enrolled() {
    let there = machine(RADEON, &[]);
    assert_eq!(refusals(&there, &[LTO]), [missing(LTO, &[KEY])]);
    assert_eq!(refusals(&there, &[KEY, LTO]), [awaits_local_key(LTO)]);
    let asked = awaiting(there.copy(), &[KEY]);
    assert_eq!(refusals(&asked, &[LTO]), [awaits_local_key(LTO)]);
    assert_eq!(refusals(&enrolled(there.copy()), &[LTO]), []);
    let off = there.secure_boot(false, None);
    assert_eq!(refusals(&off, &[LTO]), []);
}

/// It would no longer start, and it is the one that would.
#[test]
fn a_kernel_without_a_signature_does_not_become_the_default_one() {
    let there = machine(RADEON, &[LTO]).dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64"]);
    let asked = awaiting(there.copy(), &[KEY]);
    let refused = refusals(&asked, &[CACHYOS_DEFAULT]);
    assert_eq!(refused, [awaits_local_key(CACHYOS_DEFAULT)]);

    let confirmed = enrolled(there);
    let refused = refusals(&confirmed, &[CACHYOS_DEFAULT]);
    assert_eq!(refused, [missing(CACHYOS_DEFAULT, &[SIGNING])]);
    let refused = refusals(&confirmed, &[CACHYOS_DEFAULT, SIGNING]);
    assert_eq!(refused, [too_early(CACHYOS_DEFAULT, &[SIGNING])]);
    assert_eq!(refusals(&confirmed, &[SIGNING, CACHYOS_DEFAULT]), []);
}

/// "Protected Games" is made for one kernel of Fedora.
#[test]
fn a_cachyos_kernel_does_not_come_next_to_the_driver_of_the_protected_games() {
    for (card, [signed, performance, kernel]) in NVIDIA {
        let there = enrolled(machine(card, &[signed, UBLUE]));
        assert_eq!(refusals(&there, &[kernel]), [with_computer(kernel, signed)]);
        assert_eq!(refusals(&there, &[performance, kernel]), []);
    }
}

#[test]
fn the_two_drivers_do_not_come_together() {
    for (card, [signed, performance, _]) in NVIDIA {
        let there = enrolled(machine(card, &[UBLUE]));
        let ids = [performance, signed];
        assert!(refusals(&there, &ids).contains(&incompatible(ids)));
    }
}

/// The default kernel or the driver would be refused at the next start.
#[test]
fn the_local_key_stays_while_something_needs_it() {
    let there = machine(RADEON, &[LTO, CACHYOS_DEFAULT]);
    let there = enrolled(there).dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64"]);
    assert_eq!(refusals(&there, &[REMOVAL]), [missing(REMOVAL, &[FEDORA])]);
    assert_eq!(refusals(&there, &[FEDORA, REMOVAL]), []);
    // Both rules are there: the last one that was chosen counts.
    let both = there.command(&check(&catalogue(), FEDORA), 0, "");
    assert_eq!(refusals(&both, &[REMOVAL]), [missing(REMOVAL, &[FEDORA])]);

    for (card, [signed, performance, _]) in NVIDIA {
        let there = enrolled(machine(card, &[performance, FEDORA, UBLUE]));
        let signed_drivers = ["nvidia-signed", "nvidia-signed-580xx"];
        let refused = refusals(&there, &[REMOVAL]);
        assert_eq!(refused, [missing(REMOVAL, &signed_drivers)]);
        assert_eq!(refusals(&there, &[signed, REMOVAL]), []);
    }
    // No other driver can take its place.
    let too_old = enrolled(machine(GTX_780, &[RPM_FUSION, FEDORA]));
    let refused = refusals(&too_old, &[REMOVAL]);
    assert_eq!(refused, [with_computer(REMOVAL, RPM_FUSION)]);
}

/// Decided by the maintainer: a driver that works stays until the key of the next one is confirmed.
/// One that root finds refused has nothing to lose.
#[test]
fn a_driver_that_works_waits_for_the_key_of_the_protected_games() {
    for (card, [signed, performance, _]) in NVIDIA {
        for driver in [performance, RPM_FUSION] {
            let there = machine(card, &[driver, FEDORA]);
            assert_eq!(refusals(&there, &[UBLUE]), []);
            let refused = refusals(&there, &[UBLUE, signed]);
            assert_eq!(refused, [awaits_universal_blue(signed)], "{driver}");
            let asked = awaiting(there.copy(), &[UBLUE]);
            assert_eq!(refusals(&asked, &[signed]), [awaits_universal_blue(signed)]);
            let confirmed = there.copy().command(&check(&catalogue(), UBLUE), 0, "");
            assert_eq!(refusals(&confirmed, &[signed]), []);

            let is_refused = refused_driver(there);
            assert_eq!(refusals(&is_refused, &[UBLUE, signed]), []);
        }
        // Nothing to lose either.
        assert_eq!(refusals(&machine(card, &[]), &[UBLUE, signed]), []);
        // Nothing tells whether there is one.
        let open = machine(card, &[]).command(&check(&catalogue(), RPM_FUSION), 126, "");
        let refused = refusals(&open, &[UBLUE, signed]);
        assert_eq!(refused, [awaits_universal_blue(signed)]);
    }
}

/// The update of a driver signs it with the same key as before if Universal Blue does, but with the
/// local key if this computer does: this one has to be confirmed first.
#[test]
fn an_update_only_waits_for_a_key_that_the_driver_does_not_have() {
    for (card, [signed, performance, _]) in NVIDIA {
        let there = machine(card, &[signed, FEDORA]);
        assert_eq!(refusals(&there, &[UBLUE, signed]), []);
        assert_eq!(refusals(&awaiting(there, &[UBLUE]), &[signed]), []);

        let there = machine(card, &[performance]);
        let refused = refusals(&there, &[KEY, performance]);
        assert_eq!(refused, [awaits_local_key(performance)]);
        assert_eq!(refusals(&enrolled(there), &[performance]), []);
    }
    // The other series is another driver.
    let two = [NVIDIA[0].0, NVIDIA[1].0].map(|card| (card.0, card.1, "0x030000"));
    let there = machine(NVIDIA[0].0, &["nvidia-signed"]).pci(&two);
    let other = "nvidia-signed-580xx";
    assert_eq!(
        refusals(&there, &[UBLUE, other]),
        [awaits_universal_blue(other)]
    );
}

/// The same for the driver that this computer builds.
#[test]
fn a_driver_that_works_waits_for_the_local_key() {
    for (card, [signed, performance, _]) in NVIDIA {
        for driver in [signed, RPM_FUSION] {
            let there = machine(card, &[driver]);
            let refused = refusals(&there, &[KEY, performance]);
            assert_eq!(refused, [awaits_local_key(performance)], "{driver}");
            let asked = awaiting(there.copy(), &[KEY]);
            let refused = refusals(&asked, &[performance]);
            assert_eq!(refused, [awaits_local_key(performance)], "{driver}");
            let is_refused = refused_driver(there);
            assert_eq!(refusals(&is_refused, &[KEY, performance]), []);
        }
    }
}

/// What nobody knows does not count as absent.
#[test]
fn what_is_unknown_is_not_taken_for_safe() {
    let secure_boot = "/sys/firmware/efi/efivars/SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
    let hidden = machine(RADEON, &[LTO, FEDORA]).unreadable(secure_boot, ErrorKind::Other);
    for id in [LTO, CACHYOS_DEFAULT, EAC] {
        let refused = refusals(&hidden, &[id]);
        assert_eq!(refused, [undetermined(id, Detection::SecureBoot)]);
    }
    // These harm nothing, whatever the firmware says.
    assert_eq!(refusals(&hidden, &[FEDORA]), []);
    assert_eq!(refusals(&hidden, &[UBLUE]), []);

    // The unknown key is perhaps the local one: root could not compare them.
    let there = machine(RADEON, &[LTO])
        .secure_boot(true, Some(&unknown_mok()))
        .command(&check(&catalogue(), KEY), 126, "");
    let refused = refusals(&there, &[LTO]);
    assert_eq!(refused, [missing(LTO, &[KEY])]);
}

/// Root compares the unknown key itself: this one is not the local one, and nobody here knows what
/// it is for.
#[test]
fn another_unknown_key_is_never_taken_for_the_local_one() {
    let there = machine(RTX_5090, &[UBLUE, FEDORA]).secure_boot(true, Some(&unknown_mok()));
    let refused = refusals(&there, &["nvidia-signed", REMOVAL]);
    let ruled_out = Objection::RuledOut {
        id: "nvidia-signed".into(),
        detections: vec![Detection::UnknownMok],
    };
    assert_eq!(refused, [ruled_out]);
}

/// The interface or the user may leave out what does not matter, and send the rest later.
#[test]
fn a_partial_list_that_harms_nothing_is_accepted() {
    for (card, [signed, performance, kernel]) in NVIDIA {
        let there = machine(card, &[performance]);
        for ids in [&[UBLUE][..], &[KEY], &[FEDORA]] {
            assert_eq!(refusals(&there, ids), [], "{ids:?}");
        }
        // The first application of two: the driver and the entry follow.
        let games = machine(card, &[signed, UBLUE, EAC]);
        assert_eq!(refusals(&games, &[KEY]), []);
        // The kernel is installed, and the one of Fedora still starts.
        let confirmed = enrolled(there);
        assert_eq!(refusals(&confirmed, &[kernel]), []);
        // Its own step also asks for the key of the driver that stays.
        let leaving = enrolled(machine(card, &[signed, FEDORA]));
        assert_eq!(refusals(&leaving, &[REMOVAL]), []);
    }
}

/// An earlier application already asked for the key: it is not asked for again.
#[test]
fn what_the_next_start_asks_for_need_not_be_in_the_list() {
    for (card, [signed, performance, _]) in NVIDIA {
        let asked = |id| awaiting(machine(card, &[]), &[id]);
        assert_eq!(refusals(&asked(UBLUE), &[signed]), []);
        assert_eq!(refusals(&asked(KEY), &[performance]), []);
        assert_eq!(
            refusals(&machine(card, &[]), &[signed]),
            [missing(signed, &[UBLUE])]
        );

        let leaving = enrolled(machine(card, &[UBLUE, FEDORA])).local_key_to_delete(true);
        let leaving = leaving.command(&check(&catalogue(), KEY), 1, "");
        assert_eq!(refusals(&leaving, &[signed]), []);
    }
}

/// The kernel of Fedora starts whatever the driver is, unlike one that Secure Boot may refuse.
#[test]
fn before_the_driver_is_repaired_only_the_kernel_of_fedora_can_change() {
    let (_, [_, performance, kernel]) = NVIDIA[0];
    let broken = enrolled(machine(RTX_5090, &[performance]))
        .dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.fc45.x86_64"])
        .command(DRIVER_MODULE_CHECK, 1, "")
        .command(DRIVER_MODULE_KERNELS, 0, "");
    assert_eq!(refusals(&broken, &[FEDORA]), []);
    let refused = Objection::DriverModuleMissing {
        ids: vec![kernel.into()],
    };
    assert_eq!(refusals(&broken, &[FEDORA, kernel]), [refused]);
}

/// A modified interface runs as the user, and could change what a program of the user answers.
#[test]
fn what_decides_is_asked_with_the_rights_of_root() {
    let (_, [signed, performance, _]) = NVIDIA[0];
    let true_one = machine(RTX_5090, &[performance]);
    let lie = refused_driver(true_one.copy())
        .command(&check(&catalogue(), performance), 1, "")
        .command(&check(&catalogue(), UBLUE), 0, "");
    let as_user = |script: &str, limit| lie.run(script, limit);
    let as_root = |script: &str, limit| true_one.run(script, limit);
    let refused = |ids: &[&str]| {
        let analysis = analyse(&true_one).unwrap();
        objections(ids, &catalogue(), &analysis, &as_user, &as_root)
    };
    assert_eq!(refused(&[EAC]), [with_computer(EAC, performance)]);
    assert_eq!(refused(&[UBLUE, signed]), [awaits_universal_blue(signed)]);
}
