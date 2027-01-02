//! `pixodrome-cli apply` and Secure Boot: the question before the plan, and what comes
//! before the user changes it in the settings of the firmware.

mod harness;

use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use harness::fake_computer::fake_machine::{
    FakeMachine, LOCAL_CERTIFICATE, enrolled_local_key, unknown_mok,
};
use harness::fake_computer::{Build, Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_application::background::BUILDING;
use pixodrome_application::flow::DEFAULT_HAS_MODULE;
use pixodrome_application::session::Restart;
use pixodrome_cli::Exit;
use pixodrome_engine::{
    Answer, Catalogue, DRIVER_ELSEWHERE_CHECK, DRIVER_SIGNATURE_CHECK, Detection, EXPECTED_RESTART,
    FORMER_KEY_KERNELS_CHECK, FORMER_LOCAL_KEY, INSTALLED_CATALOGUE, LOCAL_KEY, Modification,
    analyse, load_catalogue,
};
use serde_json::{Value, json};

/// The kernels and the drivers of the real catalogue, in short.
const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"

[[modification]]
id = "fast-kernel"
mode = "optional"
default = true
when_none = ["secure-boot"]
title = "Fast Kernel"
windows = "None"
summary = "Installs a kernel."
check = "check fast-kernel"
takes_effect = "restart"
needed_to_start = true
commands = "install fast-kernel"

[[modification]]
id = "driver-key"
mode = "auto"
on_demand = true
title = "Driver Key"
windows = "None"
summary = "Asks for a key."
check = "check driver-key"
check_pending = "check pending driver-key"
mok_request = "asks driver-key"
takes_effect = "restart"
needed_to_start = true
commands = "ask driver-key"

[[modification]]
id = "fast-driver"
mode = "optional"
default = false
choice = "nvidia"
when = ["gpu-nvidia-current"]
title = "Fast Driver"
windows = "Driver"
summary = "Installs a driver."
check = "check fast-driver"
takes_effect = "restart"
needed_to_start = true
commands = "install fast-driver"

[[modification]]
id = "signed-driver"
mode = "optional"
default = false
choice = "nvidia"
when = ["gpu-nvidia-current"]
title = "Signed Driver"
windows = "Driver"
summary = "Installs a signed driver."
check = "check signed-driver"
takes_effect = "restart"
needed_to_start = true
commands = "install signed-driver"

[[modification]]
id = "fedora-default"
mode = "optional"
default = false
title = "Fedora by Default"
windows = "msconfig"
summary = "Starts the kernel of Fedora by default."
check = "check fedora-default"
takes_effect = "restart"
needed_to_start = true
commands = "set fedora-default"
"#;

const ROLES: [(&str, &str); 5] = [
    ("fast-kernel", "install-cachyos-lto"),
    ("driver-key", "enrol-universal-blue-key"),
    ("fast-driver", "performance-driver"),
    ("signed-driver", "protected-driver"),
    ("fedora-default", "fedora-by-default"),
];

const RECENT_PROCESSOR: &str = "flags : cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 \
    abm avx avx2 bmi1 bmi2 f16c fma movbe xsave";

const CHECKS: [&str; 7] = [
    "check fonts",
    "check fast-kernel",
    "check driver-key",
    "check pending driver-key",
    "check fast-driver",
    "check signed-driver",
    "check fedora-default",
];

/// An AMD computer with all of it to do.
fn computer(secure_boot: bool) -> FakeComputer {
    computer_with(|machine| machine.secure_boot(secure_boot, None), &[])
}

/// Where these checks succeed from the start.
fn computer_with(
    firmware: impl FnOnce(FakeMachine) -> FakeMachine,
    applied: &[&str],
) -> FakeComputer {
    let mut machine = firmware(
        FakeMachine::fedora("45", "GNOME")
            .with_roles(CATALOGUE, &ROLES)
            .pci(&[("0x1002", "0x744c", "0x030000")])
            .file("/proc/cpuinfo", RECENT_PROCESSOR)
            .command("asks driver-key", 0, ""),
    );
    for check in CHECKS {
        machine = machine.command(check, i32::from(!applied.contains(&check)), "");
    }
    let done = |check| Execution::succeeds().changing(check, 0);
    FakeComputer::new(machine)
        .when_run("install fonts", done("check fonts"))
        .when_run("install fast-kernel", done("check fast-kernel"))
        .when_run("ask driver-key", done("check pending driver-key"))
        .when_run(
            "install signed-driver",
            done("check signed-driver").changing("check fast-driver", 1),
        )
        .when_run("set fedora-default", done("check fedora-default"))
        // It starts the fast kernel by default.
        .when_run(
            "apply no-cachyos-by-default",
            done("check no-cachyos-by-default"),
        )
        .listing_mok_requests("[key 1]", "")
}

/// The key follows from the role: the readers of the plan still find it by the same name.
#[test]
fn names_the_key_that_the_driver_needs_and_why_it_comes_first() {
    let firmware = |machine| nvidia(machine).secure_boot(true, None);
    let shown = |options: &[&str]| {
        let computer = computer_with(firmware, &[]);
        run_command(None, &computer, &[&["plan"], options].concat(), "").1
    };
    let plan: Value = serde_json::from_str(&shown(&["--json"])).unwrap();
    let mut retained = plan["retained"].as_array().unwrap().iter();
    let driver = retained.find(|m| m["id"] == "signed-driver").unwrap();
    assert_eq!(driver["requires_if_secure_boot"], json!(["driver-key"]));
    let reason = json!({ "code": "preferred-with", "detections": ["secure-boot"] });
    assert_eq!(driver["reason"], reason);
    let text = shown(&[]);
    let line = "\n   With Secure Boot or in Setup Mode, after one of: driver-key\n";
    assert!(text.contains(line), "{text}");
}

#[test]
fn asks_nothing_of_a_firmware_without_secure_boot() {
    let computer = computer_with(FakeMachine::without_secure_boot, &[]);
    let (exit, output) = apply(&computer, &["--add", "fast-kernel"], "y\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert!(computer.executed().contains(&"install fast-kernel".into()));
    assert!(!output.contains("Keep Secure Boot"), "{output}");
    assert!(!output.contains("nothing signs"), "{output}");
}

/// With an NVIDIA card and Secure Boot off.
fn nvidia(machine: FakeMachine) -> FakeMachine {
    let machine = machine.secure_boot(false, None);
    machine.pci(&[("0x10de", "0x2b85", "0x030000")])
}

/// What comes after the plan.
fn after_plan(output: &str) -> &str {
    &output[output.find("\nKeep Secure Boot").unwrap()..]
}

/// The exit code and the output, with these answers.
fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, options, answers);
    assert_eq!(errors, "");
    (exit, output)
}

const UNSIGNED: &str = "nothing signs fast-kernel for Secure Boot, which is off. If you turn Secure Boot on \
     later, it will not start any more. Before that, run pixodrome-cli apply";

#[test]
fn the_plan_and_the_report_say_that_the_kernel_is_not_signed() {
    const KERNEL: &[&str] = &["--yes", "--add", "fast-kernel"];
    let (exit, output) = apply(&computer(false), KERNEL, "");
    assert_eq!(exit, Exit::Success);
    let (plan, report) = output.split_once("Report:\n").unwrap();
    assert!(plan.contains(&format!("\nWarning: {UNSIGNED}")), "{output}");
    assert!(
        report.contains(&format!("\nRemember: {UNSIGNED}")),
        "{output}"
    );

    // Not of a kernel that did not come.
    let failed = computer(false).when_run("install fast-kernel", Execution::fails(1));
    let (_, output) = apply(&failed, KERNEL, "");
    let (_, report) = output.split_once("Report:\n").unwrap();
    assert!(!report.contains(UNSIGNED), "{output}");
    let (_, output) = apply(&computer(true), &["--yes"], "");
    assert!(!output.contains(UNSIGNED), "{output}");
}

/// Before the plan, as it decides whether the MOK screen comes.
#[test]
fn says_what_is_known_of_the_local_key() {
    let with = |change: &dyn Fn(FakeMachine) -> FakeMachine| {
        let mut computer = computer(true);
        let machine = std::mem::take(&mut computer.machine);
        computer.machine = change(machine.secure_boot(true, Some(&enrolled_local_key())));
        apply(&computer, &["--yes"], "").1
    };
    let enrolled = "The key that akmods made on this computer is enrolled as a MOK key";
    let unverified = "An unknown MOK key is enrolled, perhaps the one that akmods made";
    let replaced = "A former key of akmods is enrolled as a MOK key";
    let cases: [(&dyn Fn(FakeMachine) -> FakeMachine, &str); 3] = [
        (&|machine| machine.local_key(), enrolled),
        (&|machine| machine, unverified),
        (
            &|machine| {
                let machine = machine.bytes(LOCAL_KEY, b"another certificate");
                machine.bytes(FORMER_LOCAL_KEY, LOCAL_CERTIFICATE)
            },
            replaced,
        ),
    ];
    for (change, expected) in cases {
        let output = with(change);
        let (before, _) = output.split_once("Decide before applying a plan").unwrap();
        for text in [enrolled, unverified, replaced] {
            assert_eq!(before.contains(text), text == expected, "{output}");
        }
    }
    let (_, output) = apply(&computer(true), &["--yes"], "");
    assert!(!output.contains("akmods"), "{output}");
}

const QUESTION: &str = "
Keep Secure Boot off, or turn it on?
  k, or Enter: keep it off, and go on with this plan
  c: turn it on yourself, in the firmware settings. This plan is not applied: Pixodrome first shows what to prepare
Your answer [K/c]: ";
const APPLY: &str = "Apply 1 change to this computer? [y/N] ";

#[test]
fn keeping_secure_boot_as_it_is_goes_on_with_the_plan() {
    for answer in ["", "\n", "k\n", "y\n", "what?\n"] {
        let computer = computer(false);
        let (exit, output) = apply(&computer, &[], answer);
        assert!(after_plan(&output).starts_with(QUESTION), "{output}");
        assert!(output.contains(APPLY), "{output}");
        assert_eq!(exit, Exit::NothingApplied);
        assert_eq!(computer.executed().len(), 0);
    }
    let on = computer(true);
    let (exit, output) = apply(&on, &[], "\ny\n");
    let question = "\nKeep Secure Boot on, or turn it off?\n  k, or Enter: keep it on, and go on";
    assert!(after_plan(&output).starts_with(question), "{output}");
    assert_eq!(exit, Exit::Success);
    assert_eq!(on.restarts(), []);
}

#[test]
fn the_question_only_comes_if_the_answer_can_be_followed() {
    let silent = |computer: &FakeComputer, options: &[&str]| {
        let (_, output) = apply(computer, options, "c\n");
        assert!(!output.contains("Keep Secure Boot"), "{output}");
    };
    silent(&computer(false), &["--yes"]);
    silent(&computer_with(|m| m.setup_mode(None), &[]), &[]);
    silent(&computer_with(|m| m, &[]), &[]);
    let without_uefi = |m: FakeMachine| m.dir("/sys/firmware/efi", &[]);
    silent(&computer_with(without_uefi, &[]), &[]);
    // A restart is expected.
    let computer = computer(false);
    apply(&computer, &["--yes", "--add", "fast-kernel"], "");
    silent(&computer, &[]);
}

const FIRMWARE_QUESTION: &str = "
Save your work before restarting.
Restart now into the firmware settings?
  y: restart into the firmware settings, for what is above
  n, or Enter: do not restart now
Your answer [y/N]: ";

#[test]
fn shows_how_to_turn_secure_boot_off_then_opens_the_firmware() {
    let computer = computer(true);
    let (exit, output) = apply(&computer, &[], "c\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    let (_, end) = output.split_once("Your answer [K/c]: ").unwrap();
    let (before, end) = end.split_once(FIRMWARE_QUESTION).unwrap();
    let (steps, _) = before
        .split_once("\nAfter the restart, still to do")
        .unwrap();
    assert_eq!(
        steps,
        "
To turn Secure Boot off: this plan was not applied, and nothing was changed.

Before that, if this computer also has Windows: have your BitLocker recovery key at hand, and suspend BitLocker \
in Windows. Otherwise Windows may ask for that key. Have your LUKS recovery key at hand too, if an encrypted disk \
opens without a password.

Take a photo of the steps below, or write them down: you will not see them in the firmware settings.

  1. Restart into the firmware settings, also called BIOS: answer the question below, or later run systemctl \
reboot --firmware-setup.
  2. Open \"Secure Boot\", often in \"Security\" or \"Boot\". You may first have to show the advanced settings, \
often with F7.
  3. Turn Secure Boot off. Change nothing else, and leave the keys as they are.
  4. Save and exit, often with F10.
  5. Back in Fedora, run Pixodrome again: it reads the new state, and its plan follows it.

If you do not find these choices, leave without saving: nothing changes, and Fedora starts as before.
"
    );
    assert!(end.starts_with("\nRestarting. "), "{end}");
    assert_eq!(computer.restarts(), [Restart::FirmwareSettings]);
    assert_eq!(computer.executed().len(), 0);
}

#[test]
fn system_updates_come_before_what_secure_boot_needs() {
    let updates = Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"]);
    let computer = computer_with(off, KERNEL).with_updates(updates);
    let (exit, output) = apply(&computer, &[], "c\ny\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    let (_, after) = output.split_once("system updates first? [y/N] ").unwrap();
    assert!(
        after.contains("\nRestarting. The updates are installed"),
        "{after}"
    );
    assert!(!after.contains("first? [y/N]"), "{after}");
    assert!(computer.has_installed_the_updates());

    // What comes once Secure Boot is on is not forgotten.
    let updates = Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"]);
    let computer = computer_with(off, &["check fast-kernel"]).with_updates(updates);
    let (_, output) = apply(&computer, &[], "c\ny\ny\n");
    let all = "After the restart, still to do or to confirm: fedora-default, fonts";
    assert!(output.contains(all), "{output}");
}

#[test]
fn shows_how_to_turn_secure_boot_on_if_nothing_comes_before() {
    let computer = computer(false);
    let (exit, output) = apply(&computer, &[], "c\nn\n");
    assert_eq!(exit, Exit::NothingApplied);
    for text in [
        "\nTo turn Secure Boot on: this plan was not applied, and nothing was changed.\n",
        "\n  3. Turn Secure Boot on. Change nothing else, and leave the keys as they are.\n",
        "\nIf Fedora does not start any more, turn Secure Boot off again in the same place.\n",
        "suspend BitLocker in Windows",
        "run Pixodrome again",
    ] {
        assert!(output.contains(text), "{text}\n{output}");
    }
    assert!(!output.contains("Pixodrome has not tried it"), "{output}");
    assert!(output.ends_with("\nNot restarted: do it when you are ready.\n"));
    assert_eq!(computer.restarts(), []);
}

/// The step that changes the setting.
fn step(output: &str) -> String {
    let (_, end) = output.split_once("\n  2. ").unwrap();
    let (steps, _) = end.split_once("\n  4. ").unwrap();
    steps.replace(" Change nothing else, and leave the keys as they are.", "")
}

#[test]
fn names_the_menus_that_a_source_gives() {
    const ASUS: &str = "ASUSTeK COMPUTER INC.";
    const MSI: &str = "Micro-Star International Co., Ltd.";
    const LENOVO: &str = "LENOVO";
    for (maker, chassis, family, on, off) in [
        (
            ASUS,
            3,
            "",
            "Press F7 for \"Advanced Mode\", then open \"Boot\" and \"Secure Boot\".\n  3. Set \"OS Type\" to \
             \"Windows UEFI mode\", even for Fedora.",
            "Press F7 for \"Advanced Mode\", then open \"Boot\" and \"Secure Boot\".\n  3. Set \"OS Type\" to \
             \"Other OS\".",
        ),
        (
            ASUS,
            10,
            "",
            "Press F7 for the advanced settings, then open \"Security\" and \"Secure Boot\".\n  3. Set \"Secure Boot \
             Control\" to \"Enabled\".",
            "Press F7 for the advanced settings, then open \"Security\" and \"Secure Boot\".\n  3. Turn \"Secure Boot \
             Control\" off.",
        ),
        (
            MSI,
            3,
            "",
            "Press F7 for the advanced mode, then open \"Settings\", \"Security\" and \"Secure Boot\".\n  3. Turn \
             \"Secure Boot\" on.",
            "Press F7 for the advanced mode, then open \"Settings\", \"Security\" and \"Secure Boot\".\n  3. Turn \
             \"Secure Boot\" off.",
        ),
        (
            LENOVO,
            10,
            "ThinkPad X1 Carbon",
            "Open \"Security\", then \"Secure Boot\".\n  3. Turn \"Secure Boot\" on.",
            "Open \"Security\", then \"Secure Boot\".\n  3. Turn \"Secure Boot\" off.",
        ),
        (
            "Framework",
            10,
            "",
            "Open \"Administer Secure Boot\".\n  3. Turn \"Enforce Secure Boot\" on.",
            "Open \"Administer Secure Boot\".\n  3. Turn \"Enforce Secure Boot\" off.",
        ),
    ] {
        for (secure_boot, expected) in [(false, on), (true, off)] {
            let firmware = |m: FakeMachine| {
                m.secure_boot(secure_boot, None)
                    .made_by(maker, maker, chassis, family)
            };
            let (_, output) = apply(&computer_with(firmware, &[]), &[], "c\n");
            assert_eq!(step(&output), expected);
            assert!(output.contains("Pixodrome has not tried it"), "{output}");
        }
    }
}

/// Some menus have a choice next to this one that erases the keys of the user.
#[test]
fn the_personal_key_of_an_older_pixodrome_stays_in_the_firmware() {
    const MSI: &str = "Micro-Star International Co., Ltd.";
    let steps = |has_key: bool| {
        let firmware = |m: FakeMachine| {
            let machine = m.secure_boot(false, None).made_by(MSI, MSI, 3, "");
            if has_key {
                machine.personal_key()
            } else {
                machine
            }
        };
        apply(&computer_with(firmware, &[]), &[], "c\n").1
    };
    let custom = "Turn \"Secure Boot\" on. Leave \"Secure Boot Mode\" on \"Custom\": \"Standard\" loads the factory keys.";
    let erases = "\nDo not restore the factory keys, even if the firmware offers it: that would erase your personal key.";
    for has_key in [true, false] {
        let output = steps(has_key);
        assert_eq!(output.contains(custom), has_key, "{output}");
        assert_eq!(output.contains(erases), has_key, "{output}");
    }
}

const KERNEL: &[&str] = &["check fonts", "check fast-kernel"];

fn off(machine: FakeMachine) -> FakeMachine {
    machine.secure_boot(false, None)
}

const FIRST: &str = "\nBefore you turn Secure Boot on, this must change on this computer:\n";
const AGREE: &str = "to this computer first? [y/N] ";
const NOT_ON: &str = "\nDo not turn Secure Boot on";

#[test]
fn makes_the_fedora_kernel_the_default_before_secure_boot() {
    let computer = computer_with(off, KERNEL);
    let (exit, output) = apply(&computer, &[], "c\ny\ny\n");
    assert_eq!(exit, Exit::Success);
    let (_, end) = output.split_once("Your answer [K/c]: ").unwrap();
    let warning = "\nWarning: Secure Boot would not let this start: fast-kernel. No key of this computer signs \
                   it. It stays installed.\n";
    assert!(end.starts_with(warning), "{end}");
    assert!(end.contains(FIRST), "{end}");
    assert!(
        end.contains("Starts the kernel of Fedora by default."),
        "{end}"
    );
    assert!(end.contains("       set fedora-default\n"), "{end}");
    let (_, end) = end.split_once(AGREE).unwrap();
    assert!(
        end.contains("\n- Fedora by Default (fedora-default): applied"),
        "{end}"
    );
    assert!(end.contains("\nTo turn Secure Boot on:"), "{end}");
    assert!(!end.contains("nothing was changed"), "{end}");
    assert!(end.contains(FIRMWARE_QUESTION), "{end}");
    assert_eq!(computer.executed(), ["set fedora-default"]);
    assert_eq!(computer.restarts(), [Restart::FirmwareSettings]);

    // Already done: the steps come at once.
    let applied = [KERNEL, &["check fedora-default"]].concat();
    let (_, output) = apply(&computer_with(off, &applied), &[], "c\n");
    assert!(!output.contains(FIRST), "{output}");
    assert!(output.contains(FIRMWARE_QUESTION), "{output}");
}

#[test]
fn a_refused_or_failed_precaution_closes_the_way_to_the_firmware() {
    let refused = computer_with(off, KERNEL);
    let (exit, output) = apply(&refused, &[], "c\nn\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    let why = "\nDo not turn Secure Boot on: you did not accept what must come before. Nothing was changed.\n";
    assert!(output.ends_with(why), "{output}");

    let failed = computer_with(off, KERNEL).when_run("set fedora-default", Execution::fails(1));
    let (exit, output) = apply(&failed, &[], "c\ny\ny\n");
    assert_eq!(exit, Exit::Incomplete);
    let why =
        "\nDo not turn Secure Boot on: what must come before is not done, as the report says.";
    assert!(output.contains(why), "{output}");

    let ignored = ["--refuse", "fedora-default"];
    let unavailable = computer_with(off, KERNEL);
    let (exit, output) = apply(&unavailable, &ignored, "c\ny\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    let why = "\nDo not turn Secure Boot on: Pixodrome cannot apply fedora-default on this computer, or you \
               refused it, and it must come before. Nothing was changed.\n";
    assert!(output.ends_with(why), "{output}");

    let unknown = computer_with(off, KERNEL);
    unknown.machine.change_command("check fast-kernel", 126, "");
    let (exit, output) = apply(&unknown, &[], "c\ny\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    let why = "\nDo not turn Secure Boot on: Pixodrome could not find out whether this is on this computer: \
               fast-kernel. Nothing was changed.\n";
    assert!(output.ends_with(why), "{output}");

    // The password was not given.
    let dismissed = computer_with(off, KERNEL).not_authorised(126);
    let (exit, output, _) = run_apply(None, &dismissed, &[], "c\ny\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    assert!(output.contains(NOT_ON), "{output}");

    let mut computers = vec![refused, failed, unavailable, unknown, dismissed];
    // A restart now could leave no display, whatever the direction.
    for secure_boot in [false, true] {
        let building = computer(secure_boot).building_a_driver(Build::Succeeds);
        let (exit, output) = apply(&building, &[], "c\ny\ny\n");
        assert_eq!(exit, Exit::NothingApplied);
        assert!(
            output.contains("\nDo not restart yet: the build of a driver"),
            "{output}"
        );
        computers.push(building);
    }
    for computer in computers {
        assert_eq!(computer.restarts(), []);
    }
}

const NEW: &str = "7.4.0-300.fc45.x86_64";
const NOT_BUILT: &str = "\nDo not restart yet: the NVIDIA driver could not be built for this version of the \
                         Linux kernel, the core of the system: 7.4.0-300.fc45.x86_64.";

/// The firmware settings end with a restart too. For systemd, this build is a success.
#[test]
fn a_kernel_left_without_its_driver_closes_the_way_to_the_firmware() {
    for secure_boot in [false, true] {
        let failed = computer(secure_boot).having_silently_failed_to_build_for(&[NEW]);
        let (exit, output) = apply(&failed, &[], "c\ny\ny\n");
        assert_eq!(exit, Exit::NothingApplied);
        assert!(output.contains(NOT_BUILT), "{output}");
        assert!(output.ends_with("\nNothing was changed.\n"), "{output}");
        assert!(!output.contains("firmware settings?"), "{output}");
        assert_eq!(failed.executed(), [""; 0]);
        assert_eq!(failed.restarts(), []);

        // Something repaired it since.
        let repaired = failed.without_module_for(&[]);
        let (_, output) = apply(&repaired, &[], "c\ny\ny\n");
        assert!(output.contains(FIRMWARE_QUESTION), "{output}");
    }
}

/// What came before Secure Boot may be what leaves the default kernel without its driver. This check
/// of it ends with that code then.
fn building_nothing_for_the_default_kernel(default_has_module: i32) -> FakeComputer {
    let followed =
        |machine: FakeMachine| off(machine).file("/etc/default/grub", "GRUB_DEFAULT=saved\n");
    let computer = computer_with(followed, KERNEL)
        .having_silently_failed_to_build_for(&[NEW])
        .when_run(
            "set fedora-default",
            Execution::succeeds()
                .changing("check fedora-default", 0)
                .changing(DEFAULT_HAS_MODULE, default_has_module),
        );
    computer.machine.change_command(DEFAULT_HAS_MODULE, 0, "");
    computer
}

/// The user repairs the driver first, then resumes what these choices still give.
#[test]
fn resumed_choices_stay_saved_if_only_the_preparation_was_applied() {
    let computer = building_nothing_for_the_default_kernel(1);
    computer.machine.change_command("check fonts", 1, "");
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let choices = json!({
        "format": 1, "saved_at": now.as_secs(), "boot_id": "before", "awaited": "restart",
        "remaining": ["fonts"], "added": [], "refused": [],
    });
    let file = computer.saved_choices();
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, choices.to_string()).unwrap();
    let (exit, output) = apply(&computer, &["--resume"], "c\ny\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(computer.executed(), ["set fedora-default"]);
    assert!(output.contains(NOT_BUILT), "{output}");
    let kept: Value = serde_json::from_str(&fs::read_to_string(file).unwrap()).unwrap();
    assert_eq!(kept, choices);
}

#[test]
fn a_build_that_fails_during_the_precautions_closes_the_way_to_the_firmware() {
    let broken = building_nothing_for_the_default_kernel(1);
    let (exit, output) = apply(&broken, &[], "c\ny\ny\n");
    assert_eq!(exit, Exit::Success);
    let (_, end) = output.split_once(AGREE).unwrap();
    assert!(end.contains(NOT_ON), "{end}");
    assert_eq!(end.matches(NOT_BUILT).count(), 1, "{end}");
    assert!(!end.contains("To turn Secure Boot on:"), "{end}");
    assert_eq!(broken.restarts(), []);

    // A kernel that has the driver still starts by default.
    let safe = building_nothing_for_the_default_kernel(0);
    let (_, output) = apply(&safe, &[], "c\ny\ny\n");
    assert!(output.contains(FIRMWARE_QUESTION), "{output}");
    assert_eq!(safe.restarts(), [Restart::FirmwareSettings]);
}

/// Nobody knows how far an interrupted application went. Without the password, it did not even start.
#[test]
fn without_a_report_the_precautions_are_not_said_to_be_undone() {
    for (computer, expected) in [
        (computer_with(off, KERNEL).killed_after(2), Exit::Incomplete),
        (
            computer_with(off, KERNEL).not_authorised(126),
            Exit::NothingApplied,
        ),
    ] {
        let (exit, output, _) = run_apply(None, &computer, &[], "c\ny\ny\n");
        assert_eq!(exit, expected);
        let why =
            "\nDo not turn Secure Boot on: nothing confirms that what must come before was done.\n";
        assert!(output.ends_with(why), "{output}");
        assert_eq!(computer.restarts(), []);
    }
}

/// Something else may start one once the precautions are applied.
#[test]
fn a_build_that_starts_after_the_precautions_closes_the_way_to_the_firmware() {
    let computer = computer_with(off, KERNEL)
        .building_a_driver(Build::Succeeds)
        .when_run(
            "set fedora-default",
            Execution::succeeds()
                .changing("check fedora-default", 0)
                .changing(BUILDING, 0),
        );
    computer.machine.change_command(BUILDING, 1, "");
    let (exit, output) = apply(&computer, &[], "c\ny\ny\n");
    assert_eq!(exit, Exit::Success);
    let (_, end) = output.split_once(AGREE).unwrap();
    assert!(end.contains("(fedora-default): applied"), "{end}");
    let told = "\nDo not restart yet: the build of a driver";
    assert!(end.contains(told), "{end}");
    assert!(!end.contains("othing was changed"), "{end}");
    assert!(!end.contains("To turn Secure Boot on:"), "{end}");
    assert!(!end.contains("Restart"), "{end}");
    assert_eq!(computer.restarts(), []);
}

#[test]
fn protected_games_then_its_key_come_before_secure_boot() {
    let applied = ["check fonts", "check fast-kernel", "check fast-driver"];
    let mut computer = computer_with(nvidia, &applied);
    let (exit, output) = apply(&computer, &[], "c\ny\ny\ny\n");
    assert_eq!(exit, Exit::Success);
    let (_, end) = output.split_once("Your answer [K/c]: ").unwrap();
    let (before, end) = end.split_once(AGREE).unwrap();
    for text in [
        FIRST,
        "Signed Driver",
        "Driver Key",
        "Fedora by Default",
        "\nThen, in this order:\n  1. Restart normally, not into the firmware settings.\n",
        "accept the key on the blue screen",
        "answer c again",
    ] {
        assert!(before.contains(text), "{text}\n{before}");
    }
    let order = [
        "ask driver-key",
        "install signed-driver",
        "set fedora-default",
    ];
    assert_eq!(computer.executed(), order);
    assert!(end.contains("Do not turn Secure Boot on yet"), "{end}");
    assert!(end.contains("\"Enroll MOK\""), "{end}");
    assert!(end.contains("answer c again"), "{end}");
    assert!(!end.contains("Once Secure Boot is on, run"), "{end}");
    assert!(!end.contains("firmware settings?"), "{end}");
    assert_eq!(computer.restarts(), [Restart::Normal]);

    // The key was not accepted: it is asked for again, and nothing else.
    let mut again = computer_with(
        nvidia,
        &[
            "check fonts",
            "check fast-kernel",
            "check signed-driver",
            "check fedora-default",
        ],
    );
    let (_, output) = apply(&again, &[], "c\ny\ny\ny\n");
    assert_eq!(again.executed(), ["ask driver-key"], "{output}");
    assert_eq!(again.restarts(), [Restart::Normal]);

    // It was: Secure Boot can now be turned on.
    for computer in [&mut computer, &mut again] {
        computer.machine.change_command("check driver-key", 0, "");
        computer
            .machine
            .change_command("check pending driver-key", 1, "");
        let earlier = computer.executed().len();
        let (exit, output) = apply(computer, &[], "c\ny\n");
        assert_eq!(exit, Exit::NothingApplied);
        assert!(output.contains("\nTo turn Secure Boot on:"), "{output}");
        assert_eq!(computer.executed().len(), earlier);
        assert_eq!(
            computer.restarts(),
            [Restart::Normal, Restart::FirmwareSettings]
        );
    }
}

/// The plan before the question about Secure Boot asks for no key: only what comes first does.
#[test]
fn from_another_computer_the_key_that_comes_first_is_announced_too() {
    let applied = ["check fonts", "check fast-kernel", "check fast-driver"];
    let computer = computer_with(|machine| nvidia(machine).by_ssh(), &applied);
    let (_, output) = apply(&computer, &[], "c\ny\ny\nn\n");
    let (before, end) = output.split_once(AGREE).unwrap();
    let warning = "Warning: this session is remote, and this plan may ask to confirm a key.";
    assert!(before.contains(warning), "{before}");
    let question = "Will you be in front of this computer when it restarts? [y/N] ";
    assert!(end.contains(question), "{end}");
    assert_eq!(computer.restarts(), []);
}

const REAL_CATALOGUE: &str = include_str!("../../../modifications.toml");

/// Secure Boot was turned on after the CachyOS kernel, on a computer with this card.
fn refusing(card: (&str, &str), applied: &[&str]) -> FakeMachine {
    let flags =
        "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma movbe xsave";
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, REAL_CATALOGUE)
        .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
        .pci(&[(card.0, card.1, "0x030000")])
        .secure_boot(true, None)
        .other_commands(1);
    applied
        .iter()
        .fold(machine, |m, check| m.command(check, 0, ""))
}

/// What the plan says of the refused kernel.
fn about_the_kernel(machine: FakeMachine, options: &[&str]) -> String {
    let (_, output) = apply(&FakeComputer::new(machine), options, "");
    let start = output
        .find("Warning: Secure Boot is on. Secure Boot refuses")
        .expect(&output);
    let text = &output[start..];
    text[..text.find("\n\n").unwrap()].to_owned()
}

const SCREEN: &str = "Warning: Secure Boot is on. Secure Boot refuses to start kernel-cachyos-lto, which is installed: no key \
that it accepts signs it. If this kernel is the default one, the computer does not start by itself. The screen shows \
\"bad shim signature\", then \"you need to load the kernel first\". Press a key, or wait: the startup menu comes. Its \
lines look the same, except for the version: with the arrow keys, choose one without \"cachy\", then press Enter. ";
const OFF: &str = "
   - turn Secure Boot off again, to find the computer as it was before: answer c when pixodrome-cli apply \
asks about Secure Boot, which it does once no restart is expected. It shows the steps. Pixodrome then proposes the CachyOS kernel as the default one again;";
const LTO: &str = "rpm -q kernel-cachyos-lto";

#[test]
fn explains_a_refused_kernel_and_the_two_ways_on_amd_and_intel() {
    for card in [("0x1002", "0x744c"), ("0x8086", "0xe20b")] {
        assert_eq!(
            about_the_kernel(refusing(card, &[LTO]), &[]),
            [
                SCREEN,
                "This plan makes the kernel of Fedora the default one again, so that the computer starts by itself, \
                 also after updates: see kernel-fedora-default below. Without a kernel of Fedora to start, it \
                 changes nothing, and tells what to do. What you can do, as you prefer:
   - stay on the kernel of Fedora: there is nothing else to do;
   - use the CachyOS kernel with Secure Boot, signed with a key made on this computer, with --add \
secure-boot-mok. It takes a code to type at the next start, which Pixodrome gives. After that start, run Pixodrome \
again: it signs this kernel, which is then the default one again. Games that use Easy Anti-Cheat v2 refuse to start \
while this key is enrolled;",
                OFF,
                "
   This plan does not uninstall kernel-cachyos-lto. To remove the CachyOS kernels yourself, once the kernel of \
Fedora is in use: sudo dnf remove 'kernel-cachyos*-core' 'kernel-cachyos*-devel'.",
            ]
            .concat()
        );
    }
    let amd = || refusing(("0x1002", "0x744c"), &[LTO]);
    let refused = about_the_kernel(amd(), &["--refuse", "kernel-fedora-default"]);
    let menu = "This plan does not change the default kernel: you may have to choose in this menu at each start.";
    assert!(refused.contains(menu), "{refused}");
}

#[test]
fn proposes_protected_games_first_with_performance() {
    let applied = [
        "rpm -q kernel-cachyos",
        "rpm -q akmod-nvidia nvidia-driver && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check",
    ];
    let nvidia = || refusing(("0x10de", "0x2b85"), &applied);
    let text = about_the_kernel(nvidia(), &[]);
    let ways = [
        "
   - change the NVIDIA driver for the one made for Secure Boot and the kernel of Fedora, \"Protected Games\", with \
--add nvidia-signed. Nothing replaces your driver unless you ask;
   - use the CachyOS kernel with Secure Boot, signed with a key made on this computer, with --add secure-boot-mok. \
It takes a code to type at the next start, which Pixodrome gives. After that start, run Pixodrome again: it signs this \
kernel, which is then the default one again. Games \
that use Easy Anti-Cheat v2 refuse to start while this key is enrolled;",
        OFF,
    ];
    assert!(text.contains(&ways.concat()), "{text}");
    // The driver stays, and nothing is to do in the firmware.
    let computer = FakeComputer::new(nvidia());
    let (_, output) = apply(&computer, &[], "\n\n");
    assert!(!output.contains("is to come later"), "{output}");
    assert!(!output.contains("firmware settings?"), "{output}");
}

#[test]
fn a_driver_that_secure_boot_refuses_comes_with_the_ways_out() {
    let catalogue = include_str!("../../../modifications.toml");
    let catalogue = load_catalogue(catalogue).unwrap();
    let checks = [check_of(&catalogue, "nvidia-driver")];
    let machine = || {
        refusing(("0x10de", "0x2b85"), &[&checks[0]])
            .command(DRIVER_SIGNATURE_CHECK, 1, "")
            .command("/usr/libexec/pixodrome/pixodrome-driver-key check", 1, "")
    };
    let about = |options: &[&str]| {
        let (_, output) = apply(&FakeComputer::new(machine()), options, "");
        let start = output
            .find("Warning: Secure Boot is on. Secure Boot refuses")
            .unwrap();
        let end = output[start..].find("\n\n").unwrap();
        assert_eq!(output.matches("refuses the NVIDIA driver").count(), 1);
        output[start..start + end].to_owned()
    };
    let refused = "Warning: Secure Boot is on. Secure Boot refuses the NVIDIA driver nvidia-driver, which is \
                   installed: no key that it accepts signs it. The graphics card cannot use this driver, \
                   and games are slow. ";
    let off = "
   - turn Secure Boot off again, to find the computer as it was before: answer c when pixodrome-cli apply asks about \
Secure Boot, which it does once no restart is expected. It shows the steps.";
    let ways = "What you can do, as you prefer:
   - change the NVIDIA driver for the one made for Secure Boot and the kernel of Fedora, \"Protected Games\", with \
--add nvidia-signed. Nothing replaces your driver unless you ask;
   - keep this driver, and have Secure Boot accept the key of this computer, which signs the drivers built here, with \
--add nvidia-driver. It takes a code to type at the next start, which Pixodrome gives;";
    // True too for a driver without a signature, or signed by the key of another day.
    let rebuild = "
   If Secure Boot accepts the key of this computer and still refuses this driver, another key signed it, or none: build \
it again with sudo /usr/libexec/pixodrome/pixodrome-driver-key rebuild. It takes a few minutes, then restart.";
    assert_eq!(about(&[]), [refused, ways, off, rebuild].concat());
    let asked = "This plan asks Secure Boot to accept the key of this computer, which signs the drivers built here, with \
                 secure-boot-mok: confirm it on the MOK screen, a blue screen, at the next start. What else you can do:";
    assert_eq!(
        about(&["--add", "secure-boot-mok"]),
        [refused, asked, off, rebuild].concat()
    );
}

#[test]
fn a_signed_kernel_that_refuses_the_nvidia_driver_is_not_said_unsigned() {
    let ids = ["kernel-cachyos-gcc", "nvidia-driver"];
    let catalogue = include_str!("../../../modifications.toml");
    let catalogue = load_catalogue(catalogue).unwrap();
    let checks = ids.map(|id| check_of(&catalogue, id));
    let checks = checks.each_ref().map(String::as_str);
    let machine = || {
        let machine = refusing(("0x10de", "0x2b85"), &checks).personal_key();
        machine.command(FORMER_KEY_KERNELS_CHECK, 0, "")
    };
    let (_, output) = apply(&FakeComputer::new(machine()), &[], "");
    for text in [
        "Installed on this computer, but it refuses the NVIDIA driver with Secure Boot: kernel-cachyos-gcc",
        "Warning: Secure Boot is on. kernel-cachyos-gcc is installed, and signed with a key of this computer: it can \
         start, but with Secure Boot it refuses the NVIDIA driver, which the graphics card then cannot use.",
        "with Secure Boot, the NVIDIA driver is refused by kernel-cachyos-gcc, which may be the default kernel",
        "This plan makes the kernel of Fedora the default one again, also after updates",
    ] {
        assert!(output.contains(text), "{text}\n{output}");
    }
    let refused = ["--refuse", "kernel-fedora-default"];
    let (_, left_out) = apply(&FakeComputer::new(machine()), &refused, "");
    let turned_off = apply(
        &FakeComputer::new(machine().secure_boot(false, None)),
        &[],
        "",
    )
    .1;
    assert!(output.contains("Pixodrome then proposes the CachyOS kernel as the default one again"));
    let (before, _) = turned_off.split_once("Would not be applied").unwrap();
    assert!(before.contains("kernel-cachyos-default"), "{turned_off}");
    for text in [
        "bad shim signature",
        "refuses to start",
        "No key of this computer",
        "cannot start with",
    ] {
        assert!(
            !output.contains(text) && !left_out.contains(text),
            "{text}\n{output}\n{left_out}"
        );
    }
}

#[test]
fn a_kernel_is_said_neither_signed_nor_unsigned_if_the_key_gives_no_answer() {
    let catalogue = load_catalogue(REAL_CATALOGUE).unwrap();
    let checks = ["kernel-cachyos-gcc", "nvidia-driver"].map(|id| check_of(&catalogue, id));
    let checks = checks.each_ref().map(String::as_str);
    let machine = |card| {
        let machine = refusing(card, &checks).personal_key();
        machine.command(FORMER_KEY_KERNELS_CHECK, 126, "")
    };
    let affirmed = [
        "Secure Boot refuses the NVIDIA driver",
        "no key that it accepts",
        "not signed for Secure Boot",
        "signed with a key of this computer: it can",
        "Secure Boot refuses to start kernel-cachyos-gcc,",
        "Secure Boot still refuses",
        "kernel-cachyos-gcc still refuses",
    ];
    let nvidia = apply(&FakeComputer::new(machine(("0x10de", "0x2b85"))), &[], "").1;
    for text in [
        "Installed on this computer, but it cannot be used with Secure Boot and the NVIDIA driver: kernel-cachyos-gcc",
        "Warning: Secure Boot is on. kernel-cachyos-gcc is installed, and cannot be used with it and the NVIDIA \
         driver. Pixodrome could not find out whether the personal key of an older Pixodrome, in the firmware, signs it.",
        "with Secure Boot, the NVIDIA driver cannot be used with kernel-cachyos-gcc, which may be the default",
        "This plan makes the kernel of Fedora the default one again, also after updates",
    ] {
        assert!(nvidia.contains(text), "{text}\n{nvidia}");
    }
    let amd = apply(&FakeComputer::new(machine(("0x1002", "0x744c"))), &[], "").1;
    for text in affirmed {
        assert!(!nvidia.contains(text), "{text}\n{nvidia}");
        assert!(!amd.contains(text), "{text}\n{amd}");
    }
}

fn on(machine: FakeMachine) -> FakeMachine {
    machine.secure_boot(true, None)
}

#[test]
fn repairs_the_default_kernel_then_proposes_a_normal_restart() {
    let computer = computer_with(on, KERNEL);
    let (exit, output) = apply(&computer, &[], "\ny\ny\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(computer.executed(), ["set fedora-default"]);
    assert_eq!(computer.restarts(), [Restart::Normal]);

    // Without a kernel of Fedora, for example: no restart, and the report says why.
    let failure = "pixodrome: the default kernel stays as it is: no Fedora kernel is installed.";
    let failed = computer_with(on, KERNEL)
        .when_run("set fedora-default", Execution::fails(1).printing(failure));
    let (exit, output) = apply(&failed, &[], "\ny\ny\n");
    assert_eq!(exit, Exit::Incomplete);
    let (_, report) = output.split_once("Report:\n").unwrap();
    assert!(report.contains(failure), "{report}");
    assert_eq!(failed.restarts(), []);

    let refused = computer_with(on, KERNEL);
    let (_, output) = apply(&refused, &["--refuse", "fedora-default"], "\ny\n");
    assert!(output.contains("Nothing to apply."), "{output}");
    assert!(refused.executed().is_empty());
}

/// With what starts the fast kernel by default. It and the way back to Fedora undo each other.
fn with_defaults(machine: FakeMachine) -> FakeMachine {
    let conflicts = |id: &str| format!("conflicts = [\"{id}\"]\n");
    let fedora = "title = \"Fedora by Default\"\n";
    let catalogue = CATALOGUE.replace(fedora, &format!("{}{fedora}", conflicts("fast-default")));
    let fast = format!(
        r#"
[[modification]]
id = "fast-default"
mode = "auto"
requires_any = ["fast-kernel"]
{}title = "Fast by Default"
windows = "msconfig"
summary = "Starts the fast kernel by default."
check = "check fast-default"
takes_effect = "restart"
needed_to_start = true
commands = "set fast-default"
"#,
        conflicts("fedora-default")
    );
    let roles = [&ROLES[..], &[("fast-default", "cachyos-by-default")]].concat();
    machine.with_roles(&(catalogue + &fast), &roles)
}

/// The fast kernel is the default one, and Secure Boot is off.
fn starting_the_fast_kernel(
    firmware: impl FnOnce(FakeMachine) -> FakeMachine,
    applied: &[&str],
) -> FakeComputer {
    let applied = [KERNEL, applied].concat();
    let firmware = |machine| with_defaults(firmware(machine)).command("check fast-default", 0, "");
    let default = |id, other| {
        let done = Execution::succeeds().changing(id, 0);
        done.changing(other, 1)
    };
    computer_with(firmware, &applied)
        .when_run(
            "set fedora-default",
            default("check fedora-default", "check fast-default"),
        )
        .when_run(
            "set fast-default",
            default("check fast-default", "check fedora-default"),
        )
}

const LEFT_OUT: &str =
    "it would undo fedora-default, just applied, before the restart that it waits for";

#[test]
fn answering_c_again_resumes_a_preparation_that_failed() {
    let key = "ask driver-key";
    let computer =
        starting_the_fast_kernel(nvidia, &["check fast-driver"]).when_run(key, Execution::fails(1));
    let (exit, output) = apply(&computer, &[], "c\ny\n");
    assert_eq!(exit, Exit::Incomplete, "{output}");
    assert_eq!(computer.executed(), [key, "set fedora-default"]);
    assert_eq!(computer.restarts(), []);

    // Without a restart: the question comes again, and the ordinary plan undoes nothing.
    let (exit, output) = apply(&computer, &[], "k\ny\n");
    assert!(after_plan(&output).starts_with(QUESTION), "{output}");
    assert!(output.contains(LEFT_OUT), "{output}");
    assert_eq!(exit, Exit::Success);
    assert_eq!(computer.executed(), [key, "set fedora-default"]);

    let done = Execution::succeeds().changing("check pending driver-key", 0);
    let computer = computer.when_run(key, done);
    let (exit, output) = apply(&computer, &[], "c\ny\ny\ny\n");
    assert_eq!(exit, Exit::Success, "{output}");
    let resumed = [key, "set fedora-default", key, "install signed-driver"];
    assert_eq!(computer.executed(), resumed);
    assert!(
        output.contains("Do not turn Secure Boot on yet"),
        "{output}"
    );
    assert!(!output.contains("firmware settings?"), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn resuming_does_not_open_the_firmware_before_the_restart_of_a_new_driver() {
    // The key is already enrolled: only the driver waits for the restart.
    let computer = starting_the_fast_kernel(nvidia, &["check fast-driver", "check driver-key"])
        .when_run("set fedora-default", Execution::fails(1));
    let (exit, output) = apply(&computer, &[], "c\ny\ny\n");
    assert_eq!(exit, Exit::Incomplete, "{output}");
    let first = ["install signed-driver", "set fedora-default"];
    assert_eq!(computer.executed(), first);

    let done = Execution::succeeds()
        .changing("check fedora-default", 0)
        .changing("check fast-default", 1);
    let computer = computer.when_run("set fedora-default", done);
    let (exit, output) = apply(&computer, &[], "c\ny\ny\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(computer.executed()[2..], ["set fedora-default"]);
    let steps = "What remains, in this order:\n  1. Restart normally, not into the firmware settings.\n  \
                 2. Back in Fedora, run pixodrome-cli apply again";
    assert!(output.contains(steps), "{output}");
    assert!(
        output.contains("still needed for signed-driver"),
        "{output}"
    );
    assert!(!output.contains("firmware settings?"), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

/// An earlier application failed after its request: only the blue screen waits.
#[test]
fn what_waits_for_the_blue_screen_comes_before_the_firmware() {
    let asked = |is_certain: bool| {
        let computer = computer_with(off, &["check fonts"]);
        let restart = format!(
            r#"{{"modifications":[],
                "mok_screen":{{"requests":["enroll"],"code_is_certain":{is_certain}}}}}"#
        );
        let restart = Ok(restart.as_bytes());
        computer.machine.change_file(EXPECTED_RESTART, restart);
        let (exit, output) = apply(&computer, &[], "c\n");
        assert_eq!(exit, Exit::NothingApplied, "{output}");
        assert_eq!(computer.executed(), [""; 0]);
        assert_eq!(computer.restarts(), []);
        let (_, end) = output.split_once("Your answer [K/c]: ").unwrap();
        assert!(!end.contains("To turn Secure Boot on:"), "{end}");
        assert!(!end.contains("firmware settings?"), "{end}");
        let not_yet = "\nDo not turn Secure Boot on yet: a request of an earlier application";
        let then = "\nThen restart normally, not into the firmware settings.";
        let (before, advice) = end.split_once(not_yet).unwrap();
        assert!(!before.contains("blue screen"), "{end}");
        advice.split_once(then).unwrap().0.to_owned()
    };
    let steps = asked(true);
    assert!(steps.contains("Choose \"Enroll MOK\""), "{steps}");
    let steps = asked(false);
    assert!(steps.contains("choose \"Continue boot\""), "{steps}");
    assert!(!steps.contains("Enroll MOK"), "{steps}");
}

/// The same order as for any other plan.
#[test]
fn what_failed_before_secure_boot_is_finished_before_the_updates() {
    let updates = Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"]);
    let computer = starting_the_fast_kernel(nvidia, &["check fast-driver", "check driver-key"])
        .when_run("set fedora-default", Execution::fails(1));
    apply(&computer, &[], "c\ny\ny\n");
    let done = Execution::succeeds()
        .changing("check fedora-default", 0)
        .changing("check fast-default", 1);
    let computer = computer
        .when_run("set fedora-default", done)
        .with_updates(updates);
    // Turn it on, apply what comes before, restart.
    let (exit, output) = apply(&computer, &[], "c\ny\ny\n");
    assert_eq!(exit, Exit::Success, "{output}");
    let told = "and the next start may depend on it: fedora-default.\n\nThis time, your changes come first";
    assert!(output.contains(told), "{output}");
    assert!(!output.contains("Install the system updates first?"));
    assert_eq!(computer.executed()[2..], ["set fedora-default"]);
    assert_eq!(computer.restarts(), [Restart::Normal]);
    assert!(!computer.has_installed_the_updates());
}

#[test]
fn what_another_plan_left_unfinished_closes_the_way_to_the_firmware() {
    let computer = computer(false).when_run("install fast-kernel", Execution::fails(1));
    let restart = r#"{"modifications":["fedora-default"],"unfinished":["fast-kernel"]}"#;
    let restart = Ok(restart.as_bytes());
    computer
        .machine
        .change_file(pixodrome_engine::EXPECTED_RESTART, restart);
    let (exit, output) = apply(&computer, &[], "c\ny\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    let why = "\nDo not turn Secure Boot on: an earlier application did not finish this, and the next start may \
               depend on it: fast-kernel. ";
    assert!(output.contains(why), "{output}");
    assert_eq!(computer.restarts(), []);
}

#[test]
fn a_second_application_before_the_restart_does_not_undo_the_first() {
    let set = "set fedora-default";
    let computer = starting_the_fast_kernel(off, &[]);
    let (exit, _) = apply(&computer, &[], "c\ny\n");
    assert_eq!(exit, Exit::Success);
    for options in [&[][..], &["--yes"]] {
        let (_, output) = apply(&computer, options, "\n");
        assert!(!output.contains("Keep Secure Boot"), "{output}");
        assert!(output.contains(LEFT_OUT), "{output}");
        assert_eq!(computer.executed(), [set]);
    }
    // Only if the user asks for it. It then stays.
    let (exit, _) = apply(&computer, &["--yes", "--add", "fast-default"], "");
    assert_eq!(exit, Exit::Success);
    let (_, output) = apply(&computer, &["--yes"], "");
    assert!(!output.contains(LEFT_OUT), "{output}");
    assert_eq!(computer.executed(), [set, "set fast-default"]);

    // After the restart, the plan is the usual one.
    let computer = starting_the_fast_kernel(off, &[]);
    apply(&computer, &[], "c\ny\n");
    computer.start_again();
    apply(&computer, &["--yes"], "");
    assert_eq!(computer.executed(), [set, "set fast-default"]);
}

/// In Setup Mode with the real catalogue, all that the protected games and the CachyOS
/// kernel need, and this card.
fn in_setup_mode(card: (&str, &str)) -> FakeMachine {
    refusing(card, &[])
        .setup_mode(None)
        .dir("/sys/class/tpm", &["tpm0"])
        .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
        .dir("/sys/class/iommu", &["ivhd0"])
}

const AMD: (&str, &str) = ("0x1002", "0x744c");
const NVIDIA: (&str, &str) = ("0x10de", "0x2b85");

/// What the first run has to change comes before the factory keys, which only the next one names.
#[test]
fn in_setup_mode_the_factory_keys_only_come_back_after_a_normal_restart() {
    for with_entry in [false, true] {
        let mut machine = in_setup_mode(AMD).command(LTO, 0, "");
        let catalogue = load_catalogue(REAL_CATALOGUE).unwrap();
        for m in &catalogue.modifications {
            let done = !m.id.contains("kernel") && m.id != EAC;
            if let (Some(check), true) = (&m.check, done && m.id != "secure-boot-mok") {
                machine = machine.command(check.trim(), 0, "");
            }
        }
        let mut computer = FakeComputer::new(machine);
        for id in [FEDORA, EAC] {
            let mut modifications = catalogue.modifications.iter();
            let m = modifications.find(|m| m.id == id).unwrap();
            let check = m.check.as_ref().unwrap();
            computer = computer.when_applied(m, Execution::succeeds().changing(check, 0));
        }
        let refused: &[&str] = if with_entry { &[] } else { &["--refuse", EAC] };
        // The CachyOS kernel, which nothing signs, is no longer the default one.
        let (exit, output) = apply(&computer, refused, "y\nn\nf\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert!(
            executed(&catalogue, &computer).contains(&FEDORA.into()),
            "{output}"
        );
        assert!(!output.contains("What do you want to do"), "{output}");
        assert!(!output.contains(FACTORY_KEYS), "{output}");
        let (_, end) = output.split_once("\nReport:\n").unwrap();
        let first = "nor restore the factory keys in the firmware settings: this computer is not \
                     ready for it. kernel-fedora-default only counts once applied";
        assert!(end.contains(first), "{end}");
        assert_eq!(computer.restarts(), []);
        // Nor before this restart.
        let (_, output) = apply(&computer, refused, "\nn\nf\n");
        assert!(!output.contains(FACTORY_KEYS), "{output}");
        assert_eq!(computer.restarts(), []);

        computer.start_again();
        let (_, output) = apply(&computer, refused, "f\ny\n");
        assert!(output.contains(FACTORY_KEYS), "{output}");
    }
}

const ENTRY_LATER: &str = "eac-boot-entry, the startup entry for the games that need Easy Anti-Cheat v2, does not \
come yet: these games refuse the unknown MOK key of this computer. akmods-key-removal asks to remove the key made \
on this computer, which only the next start does, once you confirm it on the MOK screen. After that start, run Pixodrome again: \
if no unknown key is left, it can add this entry.\n";
const NOT_YET: &str =
    "Do not turn Secure Boot back on yet, nor restore the factory keys in the firmware settings";
const FACTORY_KEYS: &str =
    "first restore the factory keys, then turn Secure Boot on before you leave";
const PROTECTED: &str = "nvidia-signed";
const TERRA: &str = "nvidia-driver";
const RPM_FUSION: &str = "nvidia-rpmfusion";
/// Succeeds if the driver of Terra is signed with a key that the firmware accepts.
const DRIVER_KEY: &str = "/usr/libexec/pixodrome/pixodrome-driver-key check";
const EAC: &str = "eac-boot-entry";
const REMOVAL: &str = "akmods-key-removal";
const FEDORA: &str = "kernel-fedora-default";
const MOK: &str = "secure-boot-mok";
const UBLUE: &str = "universal-blue-key";

/// A computer in Setup Mode whose NVIDIA driver came from RPM Fusion, with the key of
/// akmods.
fn with_the_key_of_akmods(card: (&str, &str)) -> (Catalogue, FakeComputer) {
    let machine = in_setup_mode(card).setup_mode(Some(&unknown_mok()));
    with_the_driver(with_a_refused_driver(machine), RPM_FUSION)
}

/// This machine with this NVIDIA driver, a modification or a leftover. The rest of the real
/// catalogue is done, except the kernels. Each modification succeeds, and each driver
/// replaces the other one.
/// Secure Boot refuses the driver that is there, whatever kernel starts: nothing works that has to
/// wait until the key of the next one is confirmed.
fn with_a_refused_driver(machine: FakeMachine) -> FakeMachine {
    machine
        .command(DRIVER_SIGNATURE_CHECK, 1, "")
        .command(DRIVER_ELSEWHERE_CHECK, 1, "")
}

fn with_the_driver(mut machine: FakeMachine, driver: &str) -> (Catalogue, FakeComputer) {
    let catalogue = load_catalogue(REAL_CATALOGUE).unwrap();
    let ours = |m: &Modification| {
        let id = m.id.as_str();
        [EAC, UBLUE, REMOVAL].contains(&id) || m.choice.is_some() || m.id.contains("kernel")
    };
    for m in &catalogue.modifications {
        if let (Some(check), false) = (&m.check, ours(m)) {
            machine = machine.command(check.trim(), 0, "");
        }
        if let (Some(request), true) = (&m.mok_request, [UBLUE, REMOVAL].contains(&m.id.as_str())) {
            machine = machine.command(request.trim(), 0, "");
        }
    }
    // Root compares the unknown key: it is the local one.
    let has_key = analyse(&machine).unwrap().detection(Detection::UnknownMok) == Answer::Yes;
    machine = machine.command(&check_of(&catalogue, MOK), i32::from(!has_key), "");
    let present = check_of(&catalogue, driver);
    let mut computer = FakeComputer::new(machine.command(&present, 0, ""))
        .listing_mok_requests("[key 1]", "[key 2]");
    for m in catalogue.modifications.iter().filter(|m| ours(m)) {
        let check = m.check_pending.as_ref().or(m.check.as_ref()).unwrap();
        let mut done = Execution::succeeds().changing(check, 0);
        if m.choice.is_some() && m.id != driver {
            done = done.changing(&present, 1);
        }
        computer = computer.when_applied(m, done);
    }
    (catalogue, computer)
}

/// The check of a modification, or of a leftover.
fn check_of(catalogue: &Catalogue, id: &str) -> String {
    let mut modifications = catalogue.modifications.iter();
    let mut leftovers = catalogue.leftovers.iter();
    let check = modifications.find(|m| m.id == id).map(|m| m.check.as_ref());
    let check = check.unwrap_or_else(|| leftovers.find(|l| l.id == id).map(|l| &l.check));
    check.unwrap().trim().into()
}

fn executed(catalogue: &Catalogue, computer: &FakeComputer) -> Vec<String> {
    let id = |script: &String| {
        let mut modifications = catalogue.modifications.iter();
        let found =
            modifications.find(|m| m.commands.as_deref().map(str::trim) == Some(script.trim()));
        found.unwrap().id.clone()
    };
    computer.executed().iter().map(id).collect()
}

/// The next start, where the user confirms everything on the MOK screen.
fn confirm_on_the_mok_screen(catalogue: &Catalogue, computer: &FakeComputer) {
    const LIST: &str = "/sys/firmware/efi/efivars/MokListRT-605dab50-e046-4300-abb6-3dd810dd8b23";
    computer.start_again();
    // The fingerprint that shim writes when no other key is there.
    let mut list = unknown_mok();
    let length = list.len();
    list[length - 32..].fill(0);
    let content = [&[6, 0, 0, 0], &list[..]].concat();
    computer.machine.change_file(LIST, Ok(&content));
    for m in &catalogue.modifications {
        for (id, code) in [(UBLUE, 0), (MOK, 1)] {
            if m.id == id {
                let check = m.check.as_ref().unwrap().trim();
                computer.machine.change_command(check, code, "");
            }
        }
    }
    let accepted = DRIVER_SIGNATURE_CHECK;
    computer.machine.change_command(accepted, 0, "");
}

#[test]
fn with_the_key_of_akmods_the_protected_games_come_in_two_passes() {
    for (card, driver) in [
        (NVIDIA, PROTECTED),
        (("0x10de", "0x1b81"), "nvidia-signed-580xx"),
    ] {
        let (catalogue, computer) = with_the_key_of_akmods(card);
        let (exit, output) = apply(&computer, &["--add", driver], "y\ny\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(
            executed(&catalogue, &computer),
            [UBLUE, driver, FEDORA, REMOVAL]
        );

        // The plan, then the end, tell what comes next. No way to the firmware before.
        let (plan, end) = output.split_once("\nReport:\n").unwrap();
        assert!(
            plan.contains(&format!("\nInformation: {ENTRY_LATER}")),
            "{plan}"
        );
        let step = format!("\nRemaining step: {ENTRY_LATER}");
        assert!(end.contains(&step), "{end}");
        assert!(!end.contains(FACTORY_KEYS), "{end}");
        assert!(
            end.contains("\"Enroll MOK\"") && end.contains("\"Delete MOK\""),
            "{end}"
        );
        let lost =
            format!("run this command again with the same options, including --add {driver}: ");
        assert!(end.contains(&lost), "{end}");
        assert!(!end.contains("into the firmware settings"), "{end}");
        assert_eq!(computer.restarts(), [Restart::Normal]);

        // The entry comes at the next pass, then the firmware.
        confirm_on_the_mok_screen(&catalogue, &computer);
        let accepts = |code| {
            computer
                .machine
                .change_command(DRIVER_SIGNATURE_CHECK, code, "")
        };
        // Without an answer about the new driver, nothing says that this computer is ready.
        accepts(126);
        let (_, output) = apply(&computer, &["--refuse", EAC], "n\n");
        assert!(output.contains(NOT_YET), "{output}");
        assert!(!output.contains(FACTORY_KEYS), "{output}");
        accepts(0);
        let (exit, output) = apply(&computer, &[], "y\ny\n");
        assert_eq!(exit, Exit::Success, "{output}");
        let all = [UBLUE, driver, FEDORA, REMOVAL, EAC];
        assert_eq!(executed(&catalogue, &computer), all);
        assert!(!output.contains("does not come yet"), "{output}");
        let (_, end) = output.split_once("\nReport:\n").unwrap();
        assert!(!end.contains(FACTORY_KEYS), "{end}");
        assert!(
            end.contains("do not restore the factory keys before"),
            "{end}"
        );
        computer.start_again();
        let (_, output) = apply(&computer, &[], "y\n");
        assert!(output.contains(FACTORY_KEYS), "{output}");
        let normal = Restart::Normal;
        assert_eq!(
            computer.restarts(),
            [normal, normal, Restart::FirmwareSettings]
        );
    }
}

#[test]
fn before_the_restart_the_entry_is_still_to_come_and_the_code_can_be_renewed() {
    let (catalogue, computer) = with_the_key_of_akmods(NVIDIA);
    apply(&computer, &["--add", PROTECTED], "y\nn\n");
    assert_eq!(computer.restarts(), []);
    let first = [UBLUE, PROTECTED, FEDORA, REMOVAL];
    assert_eq!(executed(&catalogue, &computer), first);

    // Neither asked again, nor sent to the firmware.
    let (_, output) = apply(&computer, &[], "y\ny\n");
    let step = format!("\nRemaining step: {ENTRY_LATER}");
    assert!(output.contains(&step), "{output}");
    let lost = "run this command again with the options that you used then, including --add nvidia-signed: ";
    assert!(output.contains(lost), "{output}");
    assert_eq!(executed(&catalogue, &computer), first);
    assert_eq!(computer.restarts(), [Restart::Normal]);

    // With these options, both requests are made again.
    let (_, output) = apply(&computer, &["--yes", "--add", PROTECTED], "n\n");
    let again = [UBLUE, PROTECTED, FEDORA, REMOVAL, UBLUE, REMOVAL];
    assert_eq!(executed(&catalogue, &computer), again, "{output}");
}

/// The unknown key is not the one of akmods, or the download failed.
#[test]
fn a_first_pass_that_fails_leads_neither_to_a_restart_nor_to_the_firmware() {
    let (catalogue, mut computer) = with_the_key_of_akmods(NVIDIA);
    let mut modifications = catalogue.modifications.iter();
    let key = modifications.find(|m| m.id == UBLUE).unwrap();
    computer = computer
        .when_applied(key, Execution::fails(1))
        .listing_mok_requests("", "");
    let (exit, output) = apply(&computer, &["--add", PROTECTED], "y\ny\ny\n");
    assert_eq!(exit, Exit::Incomplete);
    // Neither the driver, nor the removal that needs it.
    assert_eq!(executed(&catalogue, &computer), [UBLUE, FEDORA]);
    let (_, end) = output.split_once("\nReport:\n").unwrap();
    assert!(!end.contains(ENTRY_LATER), "{end}");
    assert!(end.contains("Better not restart yet"), "{end}");
    assert!(!output.contains(FACTORY_KEYS), "{output}");
    assert_eq!(computer.restarts(), []);
}

/// With Secure Boot on, all that the protected games need, and this card.
fn with_secure_boot(card: (&str, &str)) -> FakeMachine {
    in_setup_mode(card).secure_boot(true, None)
}

/// The commands of a driver replace the other one: it must not be said to stay.
#[test]
fn a_driver_that_the_plan_replaces_is_not_said_to_stay() {
    const STAYS: &str = "it stays on the system";
    let off = || in_setup_mode(NVIDIA).secure_boot(false, None);
    let old_card = || in_setup_mode(("0x10de", "0x1b81")).secure_boot(false, None);
    for (machine, old, new) in [
        (off(), TERRA, PROTECTED),
        (off(), PROTECTED, TERRA),
        (old_card(), "nvidia-driver-580xx", "nvidia-signed-580xx"),
        (old_card(), "nvidia-signed-580xx", "nvidia-driver-580xx"),
    ] {
        let (_, computer) = with_the_driver(machine, old);
        let (_, output) = apply(&computer, &["--add", new], "\nn\n");
        let replaced =
            format!("   Why not: only one of its group is possible, and this plan takes {new}\n");
        assert!(output.contains(&replaced), "{old} by {new}\n{output}");
        assert!(!output.contains(STAYS), "{old} by {new}\n{output}");
    }
    // With Secure Boot, on or to come back, it stays until the key of the other one is confirmed.
    // It is said once, and nobody asks for its own key.
    for machine in [with_secure_boot(NVIDIA), in_setup_mode(NVIDIA)] {
        let (_, computer) = with_the_driver(machine, TERRA);
        let (_, output) = apply(&computer, &["--add", PROTECTED], "\nn\n");
        assert!(!output.contains(STAYS), "{output}");
        let said = format!("so nothing replaces {TERRA}, even if you miss that screen");
        assert_eq!(output.matches(&said).count(), 1, "{output}");
        assert!(!output.contains(&format!("--add {TERRA}")), "{output}");
    }
    // Neither is the one of RPM Fusion, nor an entry that comes back with the next plan.
    for new in [TERRA, PROTECTED] {
        let (_, computer) = with_the_driver(off(), RPM_FUSION);
        let (_, output) = apply(&computer, &["--add", new], "\nn\n");
        for text in [STAYS, "is known to replace it"] {
            assert!(!output.contains(text), "{new}\n{output}");
        }
    }
    // Without another driver, it does stay.
    let (_, computer) = with_the_driver(with_secure_boot(NVIDIA), TERRA);
    let (_, output) = apply(&computer, &[], "\nn\n");
    let stays = "Nothing replaces your driver unless you ask";
    assert!(output.contains(stays), "{output}");
}

/// Its key matters no more once it is replaced, but still does if that fails.
#[test]
fn a_driver_with_another_key_only_holds_the_firmware_back_while_it_is_there() {
    let computer = || {
        let machine = in_setup_mode(NVIDIA).command(DRIVER_KEY, 1, "");
        with_the_driver(with_a_refused_driver(machine), TERRA)
    };
    let (catalogue, replaced) = computer();
    let choice = ["--add", PROTECTED];
    let (exit, output) = apply(&replaced, &choice, "y\ny\ny\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(executed(&catalogue, &replaced), [UBLUE, PROTECTED, EAC]);
    assert!(!output.contains(FACTORY_KEYS), "{output}");
    assert_eq!(replaced.restarts(), [Restart::Normal]);

    // It fails, or does not start because of its key.
    for failing in [PROTECTED, UBLUE] {
        let (catalogue, computer) = computer();
        let mut modifications = catalogue.modifications.iter();
        let failing = modifications.find(|m| m.id == failing).unwrap();
        let computer = computer.when_applied(failing, Execution::fails(1));
        let (exit, output) = apply(&computer, &choice, "y\ny\nf\n");
        assert_eq!(exit, Exit::Incomplete, "{output}");
        assert_eq!(computer.restarts(), [], "{output}");
        let (_, end) = output.split_once("\nReport:\n").unwrap();
        assert!(end.contains("Better not restart yet"), "{end}");
        assert!(!output.contains(FACTORY_KEYS), "{output}");
        // Nor does the next plan.
        let (_, output) = apply(&computer, &[], "\nn\n");
        assert!(output.contains(NOT_YET), "{output}");
        assert!(!output.contains(FACTORY_KEYS), "{output}");
        assert_eq!(computer.restarts(), []);
    }
}

/// Secure Boot is on, with the key of akmods: the user chooses "Protected Games".
#[test]
fn with_secure_boot_on_too_the_first_of_two_passes_announces_the_second() {
    for (card, driver) in [
        (NVIDIA, PROTECTED),
        (("0x10de", "0x1b81"), "nvidia-signed-580xx"),
    ] {
        for old in [RPM_FUSION, TERRA] {
            let machine = with_secure_boot(card).secure_boot(true, Some(&unknown_mok()));
            let (catalogue, computer) = with_the_driver(with_a_refused_driver(machine), old);
            let (exit, output) = apply(&computer, &["--add", driver], "\ny\ny\n");
            assert_eq!(exit, Exit::Success, "{output}");
            assert_eq!(
                executed(&catalogue, &computer),
                [UBLUE, driver, FEDORA, REMOVAL]
            );
            let (plan, end) = output.split_once("\nReport:\n").unwrap();
            let told = format!("\nInformation: {ENTRY_LATER}");
            assert!(plan.contains(&told), "{plan}");
            let step = format!("\nRemaining step: {ENTRY_LATER}");
            assert!(end.contains(&step), "{end}");
            let lost =
                format!("run this command again with the same options, including --add {driver}: ");
            assert!(end.contains(&lost), "{end}");
            assert!(!end.contains("into the firmware settings"), "{end}");

            // Before the next start, it is recalled. After it, the entry comes.
            let (_, output) = apply(&computer, &[], "y\ny\n");
            assert!(output.contains(&step), "{output}");
            assert_eq!(computer.restarts(), [Restart::Normal]);
            confirm_on_the_mok_screen(&catalogue, &computer);
            let (_, output) = apply(&computer, &[], "\ny\n");
            assert!(!output.contains("does not come yet"), "{output}");
            let all = [UBLUE, driver, FEDORA, REMOVAL, EAC];
            assert_eq!(executed(&catalogue, &computer), all);
        }
    }
}

/// Without a first pass, or if the entry would not come after it, nothing is promised.
#[test]
fn with_secure_boot_on_the_entry_is_only_announced_if_it_would_come() {
    let list = unknown_mok();
    let on = || {
        let machine = with_secure_boot(NVIDIA).secure_boot(true, Some(&list));
        with_a_refused_driver(machine)
    };
    let off = in_setup_mode(NVIDIA).secure_boot(false, Some(&list));
    let add = ["--add", PROTECTED];
    let without_entry = ["--add", PROTECTED, "--refuse", EAC];
    for (machine, options) in [
        (on(), &[][..]),
        (on(), &without_entry),
        (on().dir("/sys/class/tpm", &[]), &add),
        (on().dir("/sys/class/iommu", &[]), &add),
        (with_a_refused_driver(with_secure_boot(NVIDIA)), &add),
        (off, &add),
    ] {
        let (_, computer) = with_the_driver(machine, TERRA);
        let (_, output) = apply(&computer, options, "\ny\nn\n");
        assert!(!output.contains("does not come yet"), "{output}");
    }

    // The removal did not succeed: the plan told it, but the report promises nothing.
    let (catalogue, computer) = with_the_driver(on(), TERRA);
    let mut modifications = catalogue.modifications.iter();
    let driver = modifications.find(|m| m.id == PROTECTED).unwrap();
    let computer = computer.when_applied(driver, Execution::fails(1));
    let (exit, output) = apply(&computer, &add, "\ny\ny\n");
    assert_eq!(exit, Exit::Incomplete);
    let (_, end) = output.split_once("\nReport:\n").unwrap();
    assert!(!end.contains("does not come yet"), "{end}");
    assert_eq!(computer.restarts(), []);
}

/// It would leave a CachyOS kernel start, that nothing would sign once the key is gone.
#[test]
fn the_kernel_of_fedora_cannot_be_refused_next_to_the_removal_of_the_key() {
    let machine = with_secure_boot(NVIDIA).secure_boot(true, Some(&unknown_mok()));
    let machine = machine
        .personal_key()
        .command("rpm -q kernel-cachyos", 0, "");
    let (catalogue, computer) = with_the_driver(machine, RPM_FUSION);
    for add in [PROTECTED, REMOVAL] {
        let options = ["--add", add, "--refuse", FEDORA];
        let (exit, _, errors) = run_apply(None, &computer, &options, "\ny\ny\ny\n");
        assert_eq!(exit, Exit::IncompatibleChoices);
        let refused = format!("{add} needs {FEDORA}, which you refused.");
        assert!(errors.contains(&refused), "{errors}");
    }
    assert_eq!(executed(&catalogue, &computer), [""; 0]);
    assert_eq!(computer.restarts(), []);
}
