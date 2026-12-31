//! Back to the protected games from the local key: the whole way, in two passes, with the real
//! catalogue and the real root helper, on a simulated computer. With each kind of card, whether
//! the user confirms the request on the MOK screen or misses it.

mod harness;

use std::io::ErrorKind;

use harness::fake_computer::fake_machine::{
    FakeMachine, LOCAL_CERTIFICATE, LOCAL_KEY_CHECK, enrolled_local_key, unknown_mok,
};
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_application::session::Restart;
use pixodrome_cli::Exit;
use pixodrome_engine::{
    Catalogue, INSTALLED_CATALOGUE, LOCAL_KEY, Machine, Modification, REMOVE_REFUSED_KERNELS,
    load_catalogue,
};
use serde_json::{Value, json};

const REAL_CATALOGUE: &str = include_str!("../../../modifications.toml");
const REMOVAL: &str = "akmods-key-removal";
const FEDORA: &str = "kernel-fedora-default";
const EAC: &str = "eac-boot-entry";
const UBLUE: &str = "universal-blue-key";
const LTO: &str = "kernel-cachyos-lto";
const LOCAL_SIGNING: &str = "kernel-cachyos-local-signing";
const CACHYOS_DEFAULT: &str = "kernel-cachyos-default";
const KERNEL: [&str; 3] = [LTO, LOCAL_SIGNING, CACHYOS_DEFAULT];

/// AMD, then Intel.
const OTHER_CARDS: [(&str, &str); 2] = [("0x1002", "0x744c"), ("0x8086", "0xe20b")];
/// A card of each series, with "Performance" and "Protected Games".
const NVIDIA: [((&str, &str), [&str; 2]); 2] = [
    (("0x10de", "0x2b85"), ["nvidia-driver", "nvidia-signed"]),
    (
        ("0x10de", "0x1b81"),
        ["nvidia-driver-580xx", "nvidia-signed-580xx"],
    ),
];

struct Case {
    catalogue: Catalogue,
    computer: FakeComputer,
}

fn find<'a>(catalogue: &'a Catalogue, id: &str) -> &'a Modification {
    let mut modifications = catalogue.modifications.iter();
    modifications.find(|m| m.id == id).unwrap()
}

/// What the commands of this one end, or replace.
fn undone_by(modification: &Modification) -> Vec<&'static str> {
    match &modification.id[..] {
        FEDORA => vec![CACHYOS_DEFAULT],
        CACHYOS_DEFAULT => vec![FEDORA],
        REMOVAL => vec!["secure-boot-mok", LOCAL_SIGNING],
        id if modification.choice.is_some() => {
            let drivers = NVIDIA.iter().flat_map(|(_, drivers)| *drivers);
            drivers.filter(|driver| *driver != id).collect()
        }
        _ => Vec::new(),
    }
}

/// With Secure Boot on, all that the protected games need, and the local key enrolled. `there` is
/// what this key signs. The rest of the real catalogue is done. All succeeds.
fn case(card: (&str, &str), there: &[&str], mok_list: &[u8]) -> Case {
    let catalogue = load_catalogue(REAL_CATALOGUE).unwrap();
    let check = |id: &str| find(&catalogue, id).check.clone().unwrap();
    let is_open = |m: &Modification| {
        let parts = ["kernel", "cuda", "-key", "eac-", "mok"];
        m.choice.is_some() || parts.iter().any(|part| m.id.contains(part))
    };
    let flags = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma \
                 movbe xsave";
    let mut machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, REAL_CATALOGUE)
        .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
        .pci(&[(card.0, card.1, "0x030000")])
        .dir("/sys/class/tpm", &["tpm0"])
        .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
        .dir("/sys/class/iommu", &["ivhd0"])
        .secure_boot(true, Some(mok_list))
        .local_key()
        .other_commands(1);
    for m in catalogue.modifications.iter().filter(|m| !is_open(m)) {
        if let Some(check) = &m.check {
            machine = machine.command(check, 0, "");
        }
    }
    for id in there {
        machine = machine.command(&check(id), 0, "");
    }
    if there.contains(&LOCAL_SIGNING) {
        machine = machine.dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64"]);
    }
    for id in [REMOVAL, UBLUE] {
        let request = find(&catalogue, id).mok_request.as_ref().unwrap();
        machine = machine.command(request, 0, "");
    }
    let is_nvidia = card.0 == "0x10de";
    let mut computer = FakeComputer::new(machine)
        .listing_mok_requests(if is_nvidia { "[key 1]" } else { "" }, "[key 1]");
    for m in &catalogue.modifications {
        let Some(own) = m.check_pending.as_ref().or(m.check.as_ref()) else {
            continue;
        };
        let mut done = Execution::succeeds().changing(own, 0);
        for undone in undone_by(m) {
            if there.contains(&undone) {
                done = done.changing(&check(undone), 1);
            }
        }
        computer = computer.when_applied(m, done);
    }
    Case {
        catalogue,
        computer,
    }
}

impl Case {
    fn apply(&self, options: &[&str], answers: &str) -> (Exit, String) {
        let (exit, output, errors) = run_apply(None, &self.computer, options, answers);
        assert_eq!(errors, "");
        (exit, output)
    }

    fn executed(&self) -> Vec<String> {
        let scripts = self.computer.executed().into_iter();
        let id = |script: String| {
            let mut modifications = self.catalogue.modifications.iter();
            let found =
                modifications.find(|m| m.commands.as_deref().map(str::trim) == Some(&*script));
            found.unwrap().id.clone()
        };
        scripts.map(id).collect()
    }

    fn has(&self, id: &str) -> bool {
        let check = find(&self.catalogue, id).check.as_ref().unwrap();
        let limit = std::time::Duration::MAX;
        let answer = self.computer.machine.run(check.trim(), limit);
        answer.unwrap().code == Some(0)
    }

    fn change(&mut self, change: impl FnOnce(FakeMachine) -> FakeMachine) {
        let machine = std::mem::take(&mut self.computer.machine);
        self.computer.machine = change(machine);
    }

    /// The request is made, and the computer has not restarted.
    fn wait_for_the_restart(&mut self) {
        self.change(|machine| machine.local_key_to_delete(false));
    }

    /// The next start, and the keys that shim has after it.
    fn start_with(&mut self, mok_list: Option<&[u8]>, has_local_key: bool) {
        self.computer.start_again();
        for id in [REMOVAL, UBLUE] {
            let pending = find(&self.catalogue, id).check_pending.as_ref();
            if let Some(pending) = pending {
                self.computer.machine.change_command(pending, 1, "");
            }
        }
        self.change(|machine| {
            let machine = machine.secure_boot(true, mok_list);
            machine.command(LOCAL_KEY_CHECK, i32::from(!has_local_key), "")
        });
    }

    /// The MOK screen goes away without an answer: the request is lost.
    fn miss_the_mok_screen(&mut self) {
        self.start_with(Some(&enrolled_local_key()), true);
    }

    fn confirm_on_the_mok_screen(&mut self) {
        self.start_with(None, false);
        let check = find(&self.catalogue, UBLUE).check.as_ref().unwrap();
        self.computer.machine.change_command(check, 0, "");
    }

    /// The codes of the MOK screen, which are all different.
    fn assert_codes(&self, count: usize) {
        let mut codes: Vec<_> = self.computer.mok_codes().into_iter().flatten().collect();
        codes.sort();
        codes.dedup();
        assert_eq!(codes.len(), count, "{codes:?}");
    }
}

#[test]
fn without_an_nvidia_card_the_protected_games_come_back_in_two_passes() {
    for card in OTHER_CARDS {
        for there in [&KERNEL[..], &[]] {
            let mut case = case(card, there, &enrolled_local_key());

            // It is only told as long as the user does not ask for it.
            let (_, output) = case.apply(&[], "\nn\nn\n");
            let way = format!("You can go back to them, with --add {REMOVAL}. It asks to remove");
            assert!(output.contains(&way), "{output}");
            assert!(!case.executed().contains(&REMOVAL.to_owned()));

            let options = ["--add", REMOVAL];
            let (exit, output) = case.apply(&options, "\ny\ny\ny\n");
            assert_eq!(exit, Exit::Success, "{output}");
            assert_eq!(case.executed(), [FEDORA, REMOVAL], "{output}");
            assert_eq!(case.computer.restarts(), [Restart::Normal]);
            let later = format!("{EAC}, the startup entry for the games that need Easy");
            let (plan, end) = output.split_once("\nReport:\n").unwrap();
            assert!(plan.contains(&later) && end.contains(&later), "{output}");
            let lost = format!("with the same options, including --add {REMOVAL}: ");
            assert!(end.contains(&lost), "{end}");
            // Before the agreement: the kernel stays, does not start any more, and can be removed.
            let refused =
                format!("{LTO} stays installed, but Secure Boot refuses to start it once");
            assert_eq!(plan.contains(&refused), !there.is_empty(), "{plan}");
            assert_eq!(plan.contains(REMOVE_REFUSED_KERNELS), !there.is_empty());

            // Before the restart: neither the key again, nor a kernel to sign.
            case.wait_for_the_restart();
            let (_, output) = case.apply(&[], "\nn\nn\n");
            assert_eq!(case.executed(), [FEDORA, REMOVAL], "{output}");
            assert!(output.contains("The next start asks to remove the key"));
            assert!(!output.contains("--add secure-boot-mok"), "{output}");

            // The screen is missed: the computer starts, and the request is made again.
            case.miss_the_mok_screen();
            assert!(case.has(FEDORA) && (there.is_empty() || case.has(LTO)));
            let (exit, output) = case.apply(&["--resume"], "\ny\ny\ny\n");
            assert_eq!(exit, Exit::Success, "{output}");
            assert_eq!(case.executed(), [FEDORA, REMOVAL, REMOVAL], "{output}");
            case.assert_codes(2);

            // The key is gone: the entry comes, and the kernel is still there, and refused.
            case.confirm_on_the_mok_screen();
            let (exit, output) = case.apply(&[], "\ny\ny\n\nn\n");
            assert_eq!(exit, Exit::Success, "{output}");
            let all = [FEDORA, REMOVAL, REMOVAL, EAC];
            assert_eq!(case.executed(), all, "{output}");
            assert_eq!(case.has(LTO), !there.is_empty());
            assert_eq!(output.contains(REMOVE_REFUSED_KERNELS), !there.is_empty());
            assert!(!output.contains("does not come yet"), "{output}");
        }
    }
}

/// Its key comes first, in an application of its own: the driver that is there works.
#[test]
fn with_an_nvidia_card_the_signed_driver_comes_before_the_removal() {
    for (card, [performance, signed]) in NVIDIA {
        let mut case = case(card, &[performance, UBLUE], &enrolled_local_key());
        let (_, output) = case.apply(&[], "\nn\nn\n");
        let way = format!("You can go back to them, with --add {signed}. It asks to remove");
        assert!(output.contains(&way), "{output}");
        assert_eq!(case.executed(), [""; 0]);

        let (exit, output) = case.apply(&["--add", signed], "\ny\ny\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        let first = [signed, FEDORA, REMOVAL];
        assert_eq!(case.executed(), first, "{output}");
        assert!(!case.has(performance) && case.has(signed));

        case.wait_for_the_restart();
        let (_, output) = case.apply(&[], "\nn\nn\n");
        assert_eq!(case.executed(), first, "{output}");

        // The request is lost, and made again.
        case.miss_the_mok_screen();
        let (exit, output) = case.apply(&["--add", signed], "\ny\ny\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        let again = [&first[..], &[REMOVAL]].concat();
        assert_eq!(case.executed(), again, "{output}");
        case.assert_codes(2);

        case.confirm_on_the_mok_screen();
        let (exit, output) = case.apply(&[], "\ny\ny\n\nn\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(case.executed(), [&again[..], &[EAC]].concat(), "{output}");
    }
}

/// The key of the signed driver is not there yet: it comes first, alone, and the driver that works
/// only goes once it is accepted. With the choices that Pixodrome keeps, whatever screen is missed.
#[test]
fn from_performance_the_key_of_the_signed_driver_comes_first() {
    for (card, [performance, signed]) in NVIDIA {
        let mut case = case(card, &[performance], &enrolled_local_key());
        let options = ["--add", signed];
        let (exit, output) = case.apply(&options, "\ny\ny\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(case.executed(), [UBLUE], "{output}");
        assert!(case.has(performance));
        let (_, end) = output.split_once("\nReport:\n").unwrap();
        let next = format!(
            "\nRemaining step: restart, and confirm the key on the blue screen. Then run this \
             command again with the same options: only then does Pixodrome apply {signed}, \
             {FEDORA}, {REMOVAL}. Until then, nothing replaces {performance}, even if you miss \
             that screen.\n"
        );
        assert!(end.contains(&next), "{end}");
        assert_eq!(case.computer.restarts(), [Restart::Normal]);

        // The screen is missed.
        case.miss_the_mok_screen();
        let resumed = |case: &Case, answers| {
            let (exit, output) = case.apply(&["--resume"], answers);
            assert_eq!(exit, Exit::Success, "{output}");
            output
        };
        let output = resumed(&case, "\ny\ny\ny\n");
        let changes = format!(
            "- Still to do: {UBLUE}.\n- To come later, see below: {signed}, {FEDORA}, {REMOVAL}.\n"
        );
        assert!(output.contains(&changes), "{output}");
        assert_eq!(case.executed(), [UBLUE, UBLUE], "{output}");
        assert!(case.has(performance));

        // The key is accepted: the driver, then the request to remove the local key.
        case.start_with(Some(&enrolled_local_key()), true);
        let check = find(&case.catalogue, UBLUE).check.as_ref().unwrap();
        case.computer.machine.change_command(check, 0, "");
        let output = resumed(&case, "\ny\ny\ny\n");
        let changes =
            format!("- Done now: {UBLUE}.\n- Still to do: {signed}, {FEDORA}, {REMOVAL}.\n");
        assert!(output.contains(&changes), "{output}");
        let second = [UBLUE, UBLUE, signed, FEDORA, REMOVAL];
        assert_eq!(case.executed(), second, "{output}");
        assert!(!case.has(performance) && case.has(signed));

        // That screen is missed too: only the request is made again.
        case.miss_the_mok_screen();
        let output = resumed(&case, "\ny\ny\ny\n");
        assert_eq!(case.executed(), [&second[..], &[REMOVAL]].concat());
        assert!(!output.contains("to come later"), "{output}");

        case.confirm_on_the_mok_screen();
        let (exit, output) = case.apply(&[], "\ny\ny\n\nn\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(
            case.executed(),
            [&second[..], &[REMOVAL, EAC]].concat(),
            "{output}"
        );
    }
}

/// The key signs both the driver and the kernel that starts by default.
#[test]
fn from_performance_and_a_cachyos_kernel_the_protected_games_come_back_too() {
    let kernels = ["kernel-cachyos-gcc", "kernel-cachyos-lts"];
    for ((card, [performance, signed]), kernel) in NVIDIA.into_iter().zip(kernels) {
        let there = [performance, UBLUE, kernel, LOCAL_SIGNING, CACHYOS_DEFAULT];
        let mut case = case(card, &there, &enrolled_local_key());
        let (_, output) = case.apply(&[], "\nn\nn\n");
        let way = format!("You can go back to them, with --add {signed}. It asks to remove");
        assert!(output.contains(&way), "{output}");
        assert_eq!(case.executed(), [""; 0]);

        let (exit, output) = case.apply(&["--add", signed], "\ny\ny\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        let first = [signed, FEDORA, REMOVAL];
        assert_eq!(case.executed(), first, "{output}");
        let refused = format!("{kernel} stays installed, but Secure Boot refuses to start it once");
        assert!(output.contains(&refused), "{output}");
        assert!(output.contains(REMOVE_REFUSED_KERNELS), "{output}");

        case.confirm_on_the_mok_screen();
        let (exit, output) = case.apply(&[], "\ny\ny\n\nn\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(case.executed(), [&first[..], &[EAC]].concat(), "{output}");
        assert!(case.has(kernel) && case.has(FEDORA) && case.has(signed));
    }
}

/// What comes first fails: the key stays, and the computer still starts as before.
#[test]
fn the_key_is_not_removed_if_what_comes_first_fails() {
    let fails = |case: Case, id: &str| {
        let modification = find(&case.catalogue, id);
        let computer = case
            .computer
            .when_applied(modification, Execution::fails(1));
        let catalogue = case.catalogue;
        Case {
            catalogue,
            computer,
        }
    };
    let amd = fails(case(OTHER_CARDS[0], &KERNEL, &enrolled_local_key()), FEDORA);
    let (exit, output) = amd.apply(&["--add", REMOVAL], "\ny\ny\n\ny\n");
    assert_eq!(exit, Exit::Incomplete, "{output}");
    assert_eq!(amd.executed(), [FEDORA], "{output}");
    for (card, [performance, signed]) in NVIDIA {
        for failing in [signed, FEDORA] {
            let case = case(card, &[performance, UBLUE], &enrolled_local_key());
            let case = fails(case, failing);
            let (exit, output) = case.apply(&["--add", signed], "\ny\ny\n\ny\n");
            assert_eq!(exit, Exit::Incomplete, "{output}");
            let executed = case.executed();
            assert!(executed.contains(&failing.to_owned()));
            assert!(!executed.contains(&REMOVAL.to_owned()), "{executed:?}");
        }
    }
}

#[test]
fn another_unknown_key_is_named_and_stays() {
    let both = [enrolled_local_key(), unknown_mok()].concat();
    let mut case = case(OTHER_CARDS[0], &[], &both);
    let told = format!(
        "\nInformation: {EAC}, the startup entry for the games that need Easy Anti-Cheat v2, stays \
         out: Secure Boot accepts an unknown MOK key that is not the one made on this computer"
    );
    let (_, output) = case.apply(&[], "\nn\nn\n");
    assert!(output.contains(&told), "{output}");
    assert!(!output.contains("You can go back to them"), "{output}");

    let (_, output) = case.apply(&["--add", REMOVAL], "\ny\ny\ny\n");
    assert_eq!(case.executed(), [FEDORA, REMOVAL], "{output}");
    assert!(output.contains(&told), "{output}");
    assert!(!output.contains("does not come yet"), "{output}");

    case.start_with(Some(&unknown_mok()), false);
    let (_, output) = case.apply(&[], "\ny\ny\n\nn\n");
    assert_eq!(case.executed(), [FEDORA, REMOVAL], "{output}");
}

#[test]
fn the_json_tells_the_way_back_and_what_it_leaves() {
    let plan = |case: &Case, options: &[&str]| -> Value {
        let arguments = [&["plan", "--json"][..], options].concat();
        let (_, output, _) = run_command(None, &case.computer, &arguments, "");
        serde_json::from_str(&output).unwrap()
    };
    let warning = |plan: &Value, code: &str| {
        let mut warnings = plan["warnings"].as_array().unwrap().iter();
        warnings.find(|w| w["code"] == code).cloned()
    };
    let mut case = case(OTHER_CARDS[0], &KERNEL, &enrolled_local_key());
    let first = plan(&case, &[]);
    assert_eq!(first["secure_boot"]["local_key"], "enrolled");
    assert_eq!(
        warning(&first, "protected-games-on-request"),
        Some(json!({ "code": "protected-games-on-request", "add": [REMOVAL] }))
    );
    let asked = plan(&case, &["--add", REMOVAL]);
    let refused = warning(&asked, "refused-kernels").unwrap();
    assert_eq!(refused["cause"], "loses-key");
    assert_eq!(refused["remove_command"], REMOVE_REFUSED_KERNELS);
    case.wait_for_the_restart();
    let waiting = plan(&case, &[]);
    assert_eq!(waiting["secure_boot"]["local_key"], "leaving");

    let both = [enrolled_local_key(), unknown_mok()].concat();
    let case = self::case(OTHER_CARDS[0], &[], &both);
    let expected = json!({
        "code": "other-unknown-key",
        "id": EAC,
        "check_command": "mokutil --list-enrolled",
    });
    let told = warning(&plan(&case, &[]), "other-unknown-key");
    assert_eq!(told, Some(expected));
}

/// Only root can tell that the unknown key is not the one of akmods: nothing has started when it
/// finds out, and the next plan knows it, with the same choices or without any.
#[test]
fn an_unknown_key_of_another_program_is_announced_by_the_next_plan() {
    let [_, (old_card, [performance, signed])] = NVIDIA;
    let cards = [
        (OTHER_CARDS[0], &[][..], REMOVAL),
        (old_card, &[performance][..], signed),
    ];
    let agree = "\ny\ny\n\ny\n";
    for (card, there, asked) in cards {
        for has_local_key in [false, true] {
            let mut case = case(card, there, &unknown_mok());
            // There is no copy to compare yet.
            case.change(|machine| {
                let machine = machine.unreadable(LOCAL_KEY, ErrorKind::NotFound);
                machine.command(LOCAL_KEY_CHECK, 126, "")
            });
            let key = find(&case.catalogue, "secure-boot-mok");
            let copy = key.check_without_root.clone().unwrap();
            case.computer = if has_local_key {
                let computer = case.computer;
                computer.with_local_key(LOCAL_CERTIFICATE, None, copy.trim(), 1)
            } else {
                case.computer.without_local_key(copy.trim())
            };

            let options = ["--add", asked];
            let (exit, output, errors) = run_apply(None, &case.computer, &options, agree);
            assert_eq!(exit, Exit::NothingApplied, "{output}");
            let refused = "The administrator program refused this list: ";
            assert!(errors.starts_with(refused), "{errors}");
            let again =
                "run the same command again, and its new plan takes the answer into account";
            assert!(errors.contains("Nothing was changed."), "{errors}");
            assert!(errors.contains(again), "{errors}");
            assert_eq!(case.executed(), [""; 0]);
            assert_eq!(case.computer.restarts(), []);

            let told = format!(
                "\nInformation: {EAC}, the startup entry for the games that need Easy Anti-Cheat \
                 v2, stays out: Secure Boot accepts an unknown MOK key that is not the one made on \
                 this computer, and these games refuse it. Pixodrome never removes it"
            );
            // Something else to do, that this key does not prevent.
            let flatpaks = find(&case.catalogue, "mangohud").check.clone().unwrap();
            case.computer.machine.change_command(&flatpaks, 1, "");
            let (exit, output) = case.apply(&[], agree);
            assert_eq!(exit, Exit::Success, "{output}");
            assert_eq!(case.executed(), ["mangohud"], "{output}");
            assert!(output.contains(&told), "{output}");
            let (exit, output) = case.apply(&options, agree);
            assert_eq!(exit, Exit::Success, "{output}");
            assert_eq!(case.executed(), ["mangohud"], "{output}");
            assert!(output.contains(&told), "{output}");
        }
    }
}
