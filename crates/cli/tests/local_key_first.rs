//! A driver that works is only replaced once the local key, which signs the new one, is
//! enrolled, and a CachyOS kernel only comes then: the whole way, in two passes, with the real
//! catalogue and the real root helper, on a simulated computer.

mod harness;

use harness::fake_computer::fake_machine::{
    FakeMachine, LOCAL_CERTIFICATE, LOCAL_KEY_CHECK, enrolled_local_key, unknown_mok,
};
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_application::session::Restart;
use pixodrome_cli::Exit;
use pixodrome_engine::{
    Catalogue, DRIVER_SIGNATURE_CHECK, FORMER_KEY_KERNELS_CHECK, INSTALLED_CATALOGUE, Modification,
    load_catalogue,
};
use serde_json::{Value, json};

const REAL_CATALOGUE: &str = include_str!("../../../modifications.toml");
const KEY: &str = "secure-boot-mok";
const UBLUE: &str = "universal-blue-key";
const RPM_FUSION: &str = "nvidia-rpmfusion";
const LTO: &str = "kernel-cachyos-lto";
const DEFAULT: &str = "kernel-cachyos-default";
const EAC: &str = "eac-boot-entry";
/// Cards that need no driver from elsewhere: AMD and Intel.
const OTHER_CARDS: [(&str, &str); 2] = [("0x1002", "0x744c"), ("0x8086", "0xe20b")];

/// A card of each series, with "Performance", "Protected Games" and CUDA.
const SERIES: [(&str, [&str; 3]); 2] = [
    ("0x2b85", ["nvidia-driver", "nvidia-signed", "cuda"]),
    (
        "0x1b81",
        ["nvidia-driver-580xx", "nvidia-signed-580xx", "cuda-580xx"],
    ),
];
const RTX_5090: &str = SERIES[0].0;

/// The simulated computer, and what is needed to read what it ran.
struct Case {
    catalogue: Catalogue,
    computer: FakeComputer,
}

fn find<'a>(catalogue: &'a Catalogue, id: &str) -> &'a Modification {
    let mut modifications = catalogue.modifications.iter();
    modifications.find(|m| m.id == id).unwrap()
}

fn check_of(catalogue: &Catalogue, id: &str) -> String {
    let mut leftovers = catalogue.leftovers.iter();
    match leftovers.find(|leftover| leftover.id == id) {
        Some(leftover) => leftover.check.clone(),
        None => find(catalogue, id).check.clone().unwrap(),
    }
}

/// With Secure Boot on, this card, this driver and this list of shim. The rest of the real
/// catalogue is done, except what concerns the drivers and the kernels. All succeeds.
fn case(card: &str, there: &str, mok_list: Option<&[u8]>) -> Case {
    case_with(("0x10de", card), Some(there), mok_list)
}

/// The same without any driver to replace, for the CachyOS kernel: with the processor, the TPM and
/// the IOMMU that it and the protected games want.
fn case_without_driver(card: (&str, &str), mok_list: Option<&[u8]>) -> Case {
    let mut case = case_with(card, None, mok_list);
    let flags = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma \
                 movbe xsave";
    let machine = std::mem::take(&mut case.computer.machine);
    case.computer.machine = machine
        .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
        .dir("/sys/class/tpm", &["tpm0"])
        .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
        .dir("/sys/class/iommu", &["ivhd0"]);
    case
}

fn case_with(card: (&str, &str), there: Option<&str>, mok_list: Option<&[u8]>) -> Case {
    let catalogue = load_catalogue(REAL_CATALOGUE).unwrap();
    let is_open = |m: &Modification| {
        m.choice.is_some()
            || ["kernel", "cuda", "-key", "eac-", "mok"]
                .iter()
                .any(|part| m.id.contains(part))
    };
    let mut machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, REAL_CATALOGUE)
        .file("/proc/cpuinfo", "flags : cx16\n")
        .pci(&[(card.0, card.1, "0x030000")])
        .secure_boot(true, mok_list)
        .other_commands(1);
    for m in catalogue.modifications.iter().filter(|m| !is_open(m)) {
        if let Some(check) = &m.check {
            machine = machine.command(check, 0, "");
        }
    }
    let key = find(&catalogue, KEY);
    machine = machine.command(key.mok_request.as_ref().unwrap(), 0, "");
    if let Some(there) = there {
        machine = machine.command(&check_of(&catalogue, there), 0, "");
    }
    if there.is_some_and(|there| there.starts_with("nvidia-signed")) {
        machine = machine.command(&check_of(&catalogue, UBLUE), 0, "");
    }
    // Its commands also leave the certificate for everyone, to compare with the list of shim.
    let asked = Execution::succeeds()
        .changing(key.check_pending.as_ref().unwrap(), 0)
        .changing(LOCAL_KEY_CHECK, 1);
    let mut computer = FakeComputer::new(machine)
        .listing_mok_requests("[key 1]", "")
        .when_applied(key, asked);
    for m in catalogue.modifications.iter().filter(|m| m.id != KEY) {
        let Some(check) = &m.check else { continue };
        let mut done = Execution::succeeds().changing(check, 0);
        if let Some(there) = there.filter(|_| m.choice.as_deref() == Some("nvidia")) {
            done = done.changing(&check_of(&catalogue, there), 1);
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
        use pixodrome_engine::Machine;
        let check = check_of(&self.catalogue, id);
        let limit = std::time::Duration::MAX;
        self.computer.machine.run(check.trim(), limit).unwrap().code == Some(0)
    }

    /// The MOK screen goes away without an answer: the request is lost.
    fn miss_the_mok_screen(&self) {
        self.computer.start_again();
        let pending = find(&self.catalogue, KEY).check_pending.as_ref().unwrap();
        self.computer.machine.change_command(pending, 1, "");
    }

    /// The user types the code there. Root had left the certificate for everyone.
    fn confirm_on_the_mok_screen(&self) {
        const LIST: &str =
            "/sys/firmware/efi/efivars/MokListRT-605dab50-e046-4300-abb6-3dd810dd8b23";
        self.miss_the_mok_screen();
        let machine = &self.computer.machine;
        let list = [&[6, 0, 0, 0][..], &enrolled_local_key()].concat();
        machine.change_file(LIST, Ok(&list));
        machine.change_file(pixodrome_engine::LOCAL_KEY, Ok(LOCAL_CERTIFICATE));
        machine.change_command(LOCAL_KEY_CHECK, 0, "");
        machine.change_command(&check_of(&self.catalogue, KEY), 0, "");
    }
}

/// An older Pixodrome signed the CachyOS kernel that is there with a personal key, which Secure Boot
/// accepts: this kernel goes on starting. Unless another one may start by default: nothing is said.
#[test]
fn a_kernel_that_the_former_key_signs_goes_on_starting() {
    const CACHYOS: &str = "the computer starts with the CachyOS kernel that is installed and that \
                           Secure Boot already accepts";
    const FEDORA: &str = "the computer starts with the kernel of Fedora";
    const REFUSED: &str = "Secure Boot would refuse what only this key signs";
    for (default, plan_says, report_says) in [
        (0, CACHYOS.into(), CACHYOS),
        (1, format!("{REFUSED}, so it waits"), "nothing else changes"),
    ] {
        let mut case = case_without_driver(OTHER_CARDS[0], None);
        let machine = std::mem::take(&mut case.computer.machine);
        let check = |id| check_of(&case.catalogue, id);
        case.computer.machine = machine
            .personal_key()
            .dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64"])
            .command(&check("former-personal-key"), 0, "")
            .command(&check(LTO), 0, "")
            .command(&check(DEFAULT), default, "")
            .command(FORMER_KEY_KERNELS_CHECK, 0, "");
        let (exit, output) = case.apply(&["--add", KEY, "--refuse", DEFAULT], "\ny\ny\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        let (plan, end) = output.split_once("Apply 1 change").expect(&output);
        let told = format!("Until then, {plan_says}, even if you miss that screen.");
        assert!(plan.contains(&told), "{plan}");
        let told = format!("Until then, {report_says}, even if you miss that screen.");
        assert!(end.contains(&told), "{end}");
        assert!(!output.contains(FEDORA), "{output}");
    }
}

/// Another key is there already: shim has a list to replace.
const OTHER_KEY: fn() -> Vec<u8> = || {
    let mut list = unknown_mok();
    let length = list.len();
    // The fingerprint that shim writes when no other key is there.
    list[length - 32..].fill(0);
    list
};

#[test]
fn the_driver_that_works_stays_until_the_local_key_is_confirmed() {
    for (card, [driver, signed, cuda]) in SERIES {
        for there in [signed, RPM_FUSION] {
            let case = case(card, there, Some(&OTHER_KEY()));
            let options = ["--add", driver, "--add", KEY];

            // The first pass explains both, before the agreement, and only asks for the key.
            let (exit, output) = case.apply(&options, "\ny\ny\ny\n");
            assert_eq!(exit, Exit::Success, "{output}");
            assert_eq!(case.executed(), [KEY], "{output}");
            let (plan, end) = output.split_once("Apply 1 change").expect(&output);
            let told = format!(
                "\nInformation: {driver}, {cuda} are to come later, once Secure Boot accepts the \
                 key made on this computer. {KEY} asks for this key, which you confirm on a blue \
                 screen at the next start. Until then, Secure Boot would refuse the new driver, \
                 so nothing replaces {there}, even if you miss that screen. After that start, run \
                 pixodrome-cli apply again with the same options. If Secure Boot already accepts \
                 this key, no blue screen comes: run it again at once.\n"
            );
            assert!(plan.contains(&told), "{plan}");
            let later =
                "\nTo come later, once Secure Boot accepts the key made on this computer (2):\n";
            assert!(plan.contains(later), "{plan}");
            let next = format!(
                "\nRemaining step: restart, and confirm the key on the blue screen. Then run \
                 this command again with the same options: only then does Pixodrome apply {driver}, \
                 {cuda}. Until then, nothing replaces {there}, even if you miss that screen.\n"
            );
            assert!(end.contains(&next), "{end}");
            let kept =
                format!("After the restart, still to do or to confirm: {KEY}, {driver}, {cuda}.\n");
            assert!(end.contains(&kept), "{end}");
            assert_eq!(case.computer.restarts(), [Restart::Normal]);

            // Without the code, the driver is still there, and the choice too.
            case.miss_the_mok_screen();
            assert!(case.has(there));
            let (exit, output) = case.apply(&["--resume"], "\ny\ny\ny\n");
            assert_eq!(exit, Exit::Success, "{output}");
            let changes =
                format!("- Still to do: {KEY}.\n- To come later, see below: {driver}, {cuda}.\n\n");
            assert!(output.contains(&changes), "{output}");
            assert_eq!(case.executed(), [KEY, KEY], "{output}");
            assert!(case.has(there));

            // Once it is confirmed, the second pass replaces the driver.
            case.confirm_on_the_mok_screen();
            assert!(case.has(there));
            let (exit, output) = case.apply(&["--resume"], "\ny\nn\n");
            assert_eq!(exit, Exit::Success, "{output}");
            let changes = format!("- Done now: {KEY}.\n- Still to do: {driver}, {cuda}.\n");
            assert!(output.contains(&changes), "{output}");
            assert_eq!(case.executed(), [KEY, KEY, driver, cuda], "{output}");
            assert!(case.has(driver) && !case.has(there));
            assert!(!output.contains("to come later"), "{output}");
        }
    }
}

/// RPM Fusion documents how to enrol the key of akmods: only root can tell that it is this one.
#[test]
fn a_key_that_was_already_there_needs_no_restart() {
    let mut case = case(RTX_5090, RPM_FUSION, Some(&enrolled_local_key()));
    let check = check_of(&case.catalogue, KEY);
    let machine = std::mem::take(&mut case.computer.machine);
    case.computer.machine = machine.command(&check, 0, "");
    case.computer = std::mem::replace(
        &mut case.computer,
        FakeComputer::new(FakeMachine::fedora("45", "GNOME")),
    )
    .with_local_key(LOCAL_CERTIFICATE, None, LOCAL_KEY_CHECK, 0);
    let options = ["--add", "nvidia-driver"];
    let (exit, output) = case.apply(&options, "\ny\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(case.executed(), [""; 0], "{output}");
    let next = "\nRemaining step: Secure Boot accepts the key made on this computer. Run this \
                command again now, with the same options, to apply nvidia-driver, cuda. No restart \
                is needed for that.\n";
    assert!(output.contains(next), "{output}");
    assert_eq!(case.computer.restarts(), []);

    let (exit, output) = case.apply(&options, "\ny\n\nn\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(case.executed(), ["nvidia-driver", "cuda"], "{output}");
}

/// "Performance" is there, but not whole, and only root knows that its key is enrolled: without any
/// option, one run has root look, and the next one completes the driver.
#[test]
fn performance_is_completed_without_asking_for_its_key_again() {
    let mut case = case(RTX_5090, RPM_FUSION, Some(&enrolled_local_key()));
    let driver = find(&case.catalogue, "nvidia-driver");
    let in_place = driver.check_in_place.clone().unwrap();
    let (key, leftover) = (
        check_of(&case.catalogue, KEY),
        check_of(&case.catalogue, RPM_FUSION),
    );
    let machine = std::mem::take(&mut case.computer.machine);
    case.computer.machine = machine
        .command(&leftover, 1, "")
        .command(&in_place, 0, "")
        .command(DRIVER_SIGNATURE_CHECK, 0, "")
        .command(&key, 0, "");
    case.computer = std::mem::replace(
        &mut case.computer,
        FakeComputer::new(FakeMachine::fedora("45", "GNOME")),
    )
    .with_local_key(LOCAL_CERTIFICATE, None, LOCAL_KEY_CHECK, 0);

    let (exit, output) = case.apply(&[], "\ny\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(case.executed(), [""; 0], "{output}");
    assert!(!output.contains("Write down this code"), "{output}");
    let next = "\nRemaining step: Secure Boot accepts the key made on this computer. Run this \
                command again now, with the same options, to apply nvidia-driver, cuda. No restart \
                is needed for that.\n";
    assert!(output.contains(next), "{output}");
    assert_eq!(case.computer.restarts(), []);

    let (exit, output) = case.apply(&[], "\ny\n\nn\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(case.executed(), ["nvidia-driver", "cuda"], "{output}");
}

/// The present driver does not need this key.
#[test]
fn a_request_that_fails_leaves_the_driver_and_does_not_forbid_to_restart() {
    let mut case = case(RTX_5090, "nvidia-signed", None);
    let key = find(&case.catalogue, KEY);
    let computer = std::mem::replace(
        &mut case.computer,
        FakeComputer::new(FakeMachine::fedora("45", "GNOME")),
    );
    case.computer = computer.when_applied(key, Execution::fails(1));
    let (exit, output) = case.apply(&["--add", "nvidia-driver", "--add", KEY], "\ny\n");
    assert_eq!(exit, Exit::Incomplete);
    assert_eq!(case.executed(), [KEY]);
    assert!(case.has("nvidia-signed"));
    let next = format!(
        "\nRemaining step: nvidia-driver, cuda are still to come: {KEY} has to be done first. \
         Until then, nothing replaces nvidia-signed. Run this command again with the same options.\n"
    );
    assert!(output.contains(&next), "{output}");
    assert!(!output.contains("Better not restart yet"), "{output}");
    assert_eq!(case.computer.restarts(), []);
}

/// Its own key was never confirmed, so it displays nothing: one pass replaces it and asks for the
/// key, and missing the MOK screen only leaves the key to ask for again.
#[test]
fn a_driver_that_secure_boot_refuses_is_replaced_at_once() {
    for (card, [driver, signed, cuda]) in SERIES {
        for refused in [signed, RPM_FUSION] {
            let mut case = case(card, refused, None);
            let machine = std::mem::take(&mut case.computer.machine);
            case.computer.machine = machine.command(DRIVER_SIGNATURE_CHECK, 1, "");
            let options = ["--add", driver, "--add", KEY];
            let (_, json, _) = run_command(
                None,
                &case.computer,
                &[&["plan", "--json"], &options[..]].concat(),
                "",
            );
            let plan: Value = serde_json::from_str(&json).unwrap();
            let mut warnings = plan["warnings"].as_array().unwrap().iter();
            let told = warnings
                .find(|w| w["code"] == "nvidia-key-missing")
                .unwrap();
            assert_eq!(told["driver"], refused);
            assert_eq!(told["planned_key"], KEY);
            assert_eq!(told["replaced_by"], driver);

            let (exit, output) = case.apply(&options, "\ny\ny\ny\n");
            assert_eq!(exit, Exit::Success, "{output}");
            let (plan, _) = output.split_once("Apply 3 changes").expect(&output);
            let told = format!(
                "games are slow. This plan replaces it with {driver}. It also asks Secure Boot to \
                 accept the key of the new driver, with {KEY}: confirm it on the MOK screen, a \
                 blue screen, at the next start. If you miss that screen, games stay slow, as now, \
                 and Pixodrome asks for the key again. What else you can do:\n   - turn Secure \
                 Boot off again"
            );
            assert!(plan.contains(&told), "{plan}");
            // This one leaves: nothing builds it again.
            assert!(!plan.contains("pixodrome-driver-key rebuild"), "{plan}");
            assert!(!output.contains("to come later"), "{output}");
            assert_eq!(case.executed(), [KEY, driver, cuda], "{output}");

            // The key is still to confirm: the next pass only asks for it.
            case.miss_the_mok_screen();
            let (exit, output) = case.apply(&["--resume"], "\ny\ny\ny\n");
            assert_eq!(exit, Exit::Success, "{output}");
            assert_eq!(case.executed(), [KEY, driver, cuda, KEY], "{output}");
        }
    }
}

#[test]
fn the_json_tells_what_waits_for_the_local_key_and_what_stays() {
    let case = case(RTX_5090, "nvidia-signed", None);
    let arguments = ["plan", "--json", "--add", "nvidia-driver", "--add", KEY];
    let (_, output, _) = run_command(None, &case.computer, &arguments, "");
    let plan: Value = serde_json::from_str(&output).unwrap();
    let warning = json!({
        "code": "local-key-first",
        "key": KEY,
        "waiting": ["nvidia-driver", "cuda"],
        "kept": ["nvidia-signed"],
        "refused_driver": null,
        "starts_on": "fedora",
    });
    let warnings = plan["warnings"].as_array().unwrap();
    assert!(warnings.contains(&warning), "{warnings:?}");
    let mut excluded = plan["excluded"].as_array().unwrap().iter();
    let driver = excluded.find(|e| e["id"] == "nvidia-driver").unwrap();
    let reason = json!({ "code": "awaiting-local-key", "key": KEY });
    assert_eq!(driver["reason"], reason);
}

/// Neither the kernel nor what makes it start by default comes before its key, so whatever happens
/// at the MOK screen, the computer starts with the kernel of Fedora.
#[test]
fn the_cachyos_kernel_only_comes_once_the_local_key_is_confirmed() {
    for card in OTHER_CARDS {
        let case = case_without_driver(card, Some(&OTHER_KEY()));
        let options = ["--add", LTO];

        // The first pass explains both, before the agreement, and only asks for the key.
        let (exit, output) = case.apply(&options, "\ny\ny\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(case.executed(), [KEY], "{output}");
        let (plan, end) = output.split_once("Apply 1 change").expect(&output);
        let told = format!(
            "\nInformation: {LTO}, {DEFAULT} are to come later, once Secure Boot accepts the key \
             made on this computer. {KEY} asks for this key, which you confirm on a blue screen at \
             the next start. Until then, Secure Boot would refuse what only this key signs, so the computer starts with the kernel of Fedora, even if you miss that \
             screen. After that start, run pixodrome-cli apply again with the same options. If \
             Secure Boot already accepts this key, no blue screen comes: run it again at once.\n"
        );
        assert!(plan.contains(&told), "{plan}");
        for text in [
            "Games that use Easy Anti-Cheat v2 refuse to start while this key is enrolled",
            "With Secure Boot, this kernel protects itself less than the one of Fedora",
        ] {
            assert!(plan.contains(text), "{text}\n{plan}");
        }
        let next = format!(
            "\nRemaining step: restart, and confirm the key on the blue screen. Then run this \
             command again with the same options: only then does Pixodrome apply {LTO}, {DEFAULT}. \
             Until then, the computer starts with the kernel of Fedora, even if you miss that \
             screen.\n"
        );
        assert!(end.contains(&next), "{end}");
        assert_eq!(case.computer.restarts(), [Restart::Normal]);

        // The screen is missed: the key is asked for again, with another code.
        case.miss_the_mok_screen();
        let (exit, output) = case.apply(&["--resume"], "\ny\ny\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        let changes =
            format!("- Still to do: {KEY}.\n- To come later, see below: {LTO}, {DEFAULT}.\n\n");
        assert!(output.contains(&changes), "{output}");
        assert_eq!(case.executed(), [KEY, KEY], "{output}");
        let codes = case.computer.mok_codes();
        let [first, second] = &codes[..] else {
            panic!("{codes:?}");
        };
        assert_ne!(first, second);
        assert!(output.contains(second.as_ref().unwrap()), "{output}");
        assert!(!case.has(LTO));

        // Once it is confirmed, the kernel comes, and the entry for the protected games does not.
        case.confirm_on_the_mok_screen();
        let (exit, output) = case.apply(&["--resume"], "\ny\n\nn\n");
        assert_eq!(exit, Exit::Success, "{output}");
        let changes = format!("- Done now: {KEY}.\n- Still to do: {LTO}, {DEFAULT}.\n");
        assert!(output.contains(&changes), "{output}");
        assert_eq!(case.executed(), [KEY, KEY, LTO, DEFAULT], "{output}");
        assert!(!output.contains("to come later"), "{output}");
    }
}

#[test]
fn an_enrolled_key_brings_the_kernel_in_one_pass() {
    for card in OTHER_CARDS {
        let case = case_without_driver(card, None);
        case.confirm_on_the_mok_screen();
        let (exit, output) = case.apply(&["--add", LTO], "\ny\n\nn\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(case.executed(), [LTO, DEFAULT], "{output}");
        assert!(!output.contains("to come later"), "{output}");
    }
}

/// `akmods` made another key, which only root can see before the first action: nothing has started
/// when it finds out, and the next plan, with the same choices, asks for the new key first.
#[test]
fn a_key_made_again_is_known_from_the_next_plan() {
    for card in OTHER_CARDS {
        let mut case = case_without_driver(card, Some(&OTHER_KEY()));
        case.confirm_on_the_mok_screen();
        let machine = &case.computer.machine;
        machine.change_command(&check_of(&case.catalogue, KEY), 1, "");
        let mut newer = LOCAL_CERTIFICATE.to_vec();
        newer[0] ^= 1;
        let former = Some(LOCAL_CERTIFICATE);
        case.computer = case
            .computer
            .with_local_key(&newer, former, LOCAL_KEY_CHECK, 1);

        let options = ["--add", LTO];
        let (exit, plan, errors) = run_apply(None, &case.computer, &options, "\ny\n\nn\n");
        assert_eq!(exit, Exit::NothingApplied, "{plan}");
        assert!(!plan.contains("to come later"), "{plan}");
        assert_eq!(case.executed(), [""; 0]);
        let again = "Nothing was changed. Pixodrome has just checked whether the unknown key that \
                     Secure Boot accepts is the one made on this computer, which only the \
                     administrator can do: run the same command again, and its new plan takes the \
                     answer into account.\n";
        assert!(errors.ends_with(again), "{errors}");

        let (exit, output) = case.apply(&options, "\ny\ny\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(case.executed(), [KEY], "{output}");
        let later = format!("Information: {LTO}, {DEFAULT} are to come later");
        assert!(output.contains(&later), "{output}");
    }
}

#[test]
fn the_json_tells_the_two_passes_of_the_kernel() {
    let case = case_without_driver(OTHER_CARDS[0], None);
    let plan = |options: &[&str]| {
        let arguments = [&["plan", "--json"], options].concat();
        let (exit, output, _) = run_command(None, &case.computer, &arguments, "");
        (exit, serde_json::from_str::<Value>(&output).unwrap())
    };
    let reason = |plan: &Value, id: &str| {
        let mut excluded = plan["excluded"].as_array().unwrap().iter();
        excluded.find(|e| e["id"] == id).unwrap()["reason"].clone()
    };
    let (_, before) = plan(&[]);
    let on_request = json!({ "code": "key-on-request", "key": KEY });
    assert_eq!(reason(&before, LTO), on_request);

    let (_, first) = plan(&["--add", LTO]);
    let warning = json!({
        "code": "local-key-first",
        "key": KEY,
        "waiting": [LTO, DEFAULT],
        "kept": [],
        "refused_driver": null,
        "starts_on": "fedora",
    });
    assert_eq!(first["warnings"], json!([warning]));
    let awaiting = json!({ "code": "awaiting-local-key", "key": KEY });
    assert_eq!(reason(&first, LTO), awaiting);
    assert_eq!(reason(&first, DEFAULT), awaiting);
    let incompatible = json!({ "code": "incompatible", "with": [KEY] });
    assert_eq!(reason(&first, EAC), incompatible);

    // The protected games and this kernel cannot be together.
    let (exit, refused) = plan(&["--add", LTO, "--add", EAC]);
    assert_eq!(exit, Exit::IncompatibleChoices);
    let error = json!({ "code": "incompatible", "choices": [EAC, LTO], "conflict": [EAC, KEY] });
    assert_eq!(refused["errors"], json!([error]));
    let arguments = ["plan", "--add", LTO, "--add", EAC];
    let (_, output, errors) = run_command(None, &case.computer, &arguments, "");
    let told = format!(
        "{EAC} and {KEY} (needed by {LTO}) are incompatible: the games that use Easy Anti-Cheat \
         v2 refuse to start while this key is enrolled"
    );
    assert!([output, errors].concat().contains(&told));
    // Nor may the settings of the firmware get round that.
    let (exit, _) = plan(&["--add", LTO, "--refuse", KEY]);
    assert_eq!(exit, Exit::IncompatibleChoices);
}

/// The CachyOS kernel of each series, with its drivers.
const NVIDIA_KERNELS: [(&str, &str, [&str; 3]); 2] = [
    (SERIES[0].0, "kernel-cachyos-gcc", SERIES[0].1),
    (SERIES[1].0, "kernel-cachyos-lts", SERIES[1].1),
];

/// The key signs the driver and the kernel. Without a driver to lose, "Performance" comes with the
/// request; the kernel waits for the key. Two passes, then nothing is left to do.
#[test]
fn the_cachyos_kernel_brings_performance_and_comes_after_the_local_key() {
    for (card, kernel, [driver, _, cuda]) in NVIDIA_KERNELS {
        let mut case = case_without_driver(("0x10de", card), Some(&OTHER_KEY()));
        let (exit, output) = case.apply(&["--add", kernel], "\ny\ny\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(case.executed(), [KEY, driver, cuda], "{output}");
        for told in [
            &format!("{kernel}, {DEFAULT} are to come later"),
            "the computer starts with the kernel of Fedora, even if you miss that screen",
        ] {
            assert!(output.contains(told), "{told}\n{output}");
        }
        assert_eq!(case.computer.restarts(), [Restart::Normal]);

        case.miss_the_mok_screen();
        let (exit, output) = case.apply(&["--resume"], "\ny\ny\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(case.executed()[3..], [KEY], "{output}");

        case.confirm_on_the_mok_screen();
        let (exit, output) = case.apply(&["--resume"], "\ny\n\nn\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(case.executed()[4..], [kernel, DEFAULT], "{output}");
        assert!(!output.contains("to come later"), "{output}");

        // This kernel came signed.
        case.computer.start_again();
        let machine = std::mem::take(&mut case.computer.machine);
        let signing = check_of(&case.catalogue, "kernel-cachyos-local-signing");
        let boot = ["vmlinuz-7.4.0-1.cachyos1.fc45.x86_64"];
        case.computer.machine = machine.dir("/boot", &boot).command(&signing, 0, "");
        let (exit, output) = case.apply(&["--add", kernel], "\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(case.executed().len(), 6, "{output}");
        assert!(!output.contains("\nWarning: "), "{output}");
    }
}

/// This driver is only for the kernel of Fedora: only the user replaces it.
#[test]
fn next_to_protected_games_the_cachyos_kernel_asks_for_performance() {
    for (card, kernel, [driver, signed, cuda]) in NVIDIA_KERNELS {
        let mut case = case(card, signed, Some(&OTHER_KEY()));
        let machine = std::mem::take(&mut case.computer.machine);
        let flags = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma \
                     movbe xsave";
        case.computer.machine = machine.file("/proc/cpuinfo", &format!("flags : {flags}\n"));

        let (_, output) = case.apply(&["--add", kernel], "\ny\n");
        assert_eq!(case.executed(), [""; 0], "{output}");
        let both = format!("--add {kernel} --add {driver}");
        assert!(output.contains(&both), "{output}");

        let options = ["--add", kernel, "--add", driver];
        let (exit, output) = case.apply(&options, "\ny\ny\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(case.executed(), [KEY], "{output}");
        assert!(case.has(signed), "{output}");

        case.confirm_on_the_mok_screen();
        let (exit, output) = case.apply(&["--resume"], "\ny\n\nn\n");
        assert_eq!(exit, Exit::Success, "{output}");
        for id in [driver, cuda, kernel, DEFAULT] {
            assert!(case.has(id), "{id}\n{output}");
        }
        assert!(!case.has(signed));

        // Both at once are refused, with the reason.
        let arguments = ["plan", "--add", kernel, "--add", signed];
        let (exit, output, errors) = run_command(None, &case.computer, &arguments, "");
        assert_eq!(exit, Exit::IncompatibleChoices);
        let said = [output, errors].concat();
        assert!(
            said.contains("incompatible") && said.contains(signed),
            "{said}"
        );
    }
}

/// The user chooses the kernel of Fedora, and keeps that of CachyOS: the next plans leave both where
/// they are, until the user asks for CachyOS.
#[test]
fn the_kernel_of_fedora_that_the_user_chose_stays_by_default() {
    const FEDORA: &str = "kernel-fedora-default";
    for card in OTHER_CARDS {
        let mut case = case_without_driver(card, None);
        let checks = [LTO, DEFAULT, FEDORA].map(|id| check_of(&case.catalogue, id));
        let [lto, cachyos, fedora] = &checks;
        let machine = std::mem::take(&mut case.computer.machine);
        case.computer.machine = machine
            .secure_boot(false, None)
            .dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.fc45.x86_64"])
            .command(lto, 0, "")
            .command(cachyos, 0, "");
        for (id, other) in [(FEDORA, cachyos), (DEFAULT, fedora)] {
            let check = check_of(&case.catalogue, id);
            let chosen = Execution::succeeds().changing(&check, 0).changing(other, 1);
            let modification = find(&case.catalogue, id);
            case.computer = case.computer.when_applied(modification, chosen);
        }
        let planned = |case: &Case, options: &[&str]| {
            let arguments = [&["plan", "--json"], options].concat();
            let (_, output, errors) = run_command(None, &case.computer, &arguments, "");
            assert_eq!(errors, "");
            let plan: Value = serde_json::from_str(&output).unwrap();
            let mut retained = plan["retained"].as_array().unwrap().iter();
            retained.any(|m| m["id"] == DEFAULT && m["to_run"] == true)
        };

        // Pixodrome had put it there, for a kernel that could not start: that one comes back.
        case.computer.machine.change_command(cachyos, 1, "");
        case.computer.machine.change_command(fedora, 0, "");
        assert!(planned(&case, &[]));

        // The user asks for what is already there, then for what is not.
        for is_there in [true, false] {
            if !is_there {
                case.computer.machine.change_command(cachyos, 0, "");
                case.computer.machine.change_command(fedora, 1, "");
            }
            let (exit, output) = case.apply(&["--add", FEDORA], "\ny\ny\nn\n");
            assert_eq!(exit, Exit::Success, "{output}");
            for _ in 0..2 {
                case.computer.start_again();
                assert!(!planned(&case, &[]));
                let (exit, output) = case.apply(&[], "\ny\ny\nn\n");
                assert_eq!(exit, Exit::Success, "{output}");
                assert!(case.has(FEDORA) && !case.has(DEFAULT), "{output}");
            }

            // Either choice of CachyOS undoes it, for good.
            assert!(planned(&case, &["--add", LTO]));
            let (exit, output) = case.apply(&["--add", DEFAULT], "\ny\ny\nn\n");
            assert_eq!(exit, Exit::Success, "{output}");
            assert!(case.has(DEFAULT) && !case.has(FEDORA), "{output}");
            case.computer.machine.change_command(cachyos, 1, "");
            case.computer.machine.change_command(fedora, 0, "");
            case.computer.start_again();
            assert!(planned(&case, &[]));
        }
    }
}

const OBS: &str = "obs-studio";
const CAMERA: &str = "obs-virtual-camera";

/// The first driver of this card, which has nothing to lose, with OBS Studio.
fn case_with_obs_studio() -> Case {
    let case = case_with(("0x10de", RTX_5090), None, None);
    for id in [OBS, CAMERA] {
        let check = check_of(&case.catalogue, id);
        case.computer.machine.change_command(&check, 1, "");
        if let Some(parts) = &find(&case.catalogue, id).check_parts {
            case.computer.machine.change_command(parts, 0, "");
        }
    }
    case
}

/// Its module would be built before Secure Boot accepts the key that signs it.
#[test]
fn the_virtual_camera_only_comes_once_the_local_key_is_confirmed() {
    let case = case_with_obs_studio();
    let options = ["--add", "nvidia-driver", "--add", OBS];
    let (exit, output) = case.apply(&options, "\ny\ny\ny\n");
    assert_eq!(exit, Exit::Success, "{output}");
    let first = case.executed();
    assert!(first.contains(&KEY.into()) && first.contains(&"nvidia-driver".into()));
    assert!(first.contains(&OBS.into()) && !first.contains(&CAMERA.into()));
    let told = format!(
        "\nInformation: {CAMERA} is to come later, once Secure Boot accepts the key made on this \
         computer. {KEY} asks for this key, which you confirm on a blue screen at the next start. \
         Until then, Secure Boot would refuse what only this key signs, so the computer starts with \
         the kernel of Fedora, even if you miss that screen."
    );
    assert!(output.contains(&told), "{output}");
    let next = format!("only then does Pixodrome apply {CAMERA}.");
    assert!(output.contains(&next), "{output}");

    case.confirm_on_the_mok_screen();
    let (exit, output) = case.apply(&["--resume"], "\ny\ny\ny\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(case.executed()[first.len()..], [CAMERA], "{output}");
}

/// The camera that waits says nothing of the driver, which needs this key at the next start.
#[test]
fn a_driver_without_its_key_is_unfinished_whatever_waits() {
    let Case {
        catalogue,
        computer,
    } = case_with_obs_studio();
    let computer = computer.when_applied(find(&catalogue, KEY), Execution::fails(1));
    let case = Case {
        catalogue,
        computer,
    };
    // An earlier application waits for the restart, which is not safe yet.
    let expected = br#"{ "modifications": ["kernel-fedora-default"] }"#;
    let machine = &case.computer.machine;
    machine.change_file(pixodrome_engine::EXPECTED_RESTART, Ok(expected));
    let options = ["--add", "nvidia-driver", "--add", OBS];
    let (exit, output) = case.apply(&options, "y\ny\ny\n");
    assert_eq!(exit, Exit::Incomplete, "{output}");
    assert_eq!(case.computer.restarts(), [], "{output}");
    let (_, end) = output.split_once("\nReport:").unwrap();
    assert!(
        end.contains("Better not restart yet: secure-boot-mok, nvidia-driver are"),
        "{end}"
    );
}
