//! The NVIDIA driver is installed, but the kernel in use does not have its module: `apply`
//! only allows what repairs it. With the real root helper, on a simulated computer.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer, Other};
use harness::{run_apply, run_command};
use pixodrome_application::RefusalReason;
use pixodrome_application::session::{self, Ending};
use pixodrome_cli::Exit;
use pixodrome_engine::{DRIVER_MODULE_CHECK, DRIVER_MODULE_KERNELS, EXPECTED_RESTART, Objection};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "terra"
mode = "essential"
title = "Terra"
windows = "Store"
summary = "Adds a repository."
check = "check terra"
commands = "add terra"

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"

[[modification]]
id = "performance"
mode = "optional"
default = true
choice = "nvidia"
when = ["gpu-nvidia-current"]
requires = ["terra"]
title = "Performance"
windows = "Driver"
summary = "Installs a driver."
takes_effect = "restart"
needed_to_start = true
check = "check performance"
check_in_place = "find performance"
commands = "install performance"

[[modification]]
id = "games"
mode = "optional"
default = false
choice = "nvidia"
when = ["gpu-nvidia-current"]
title = "Games"
windows = "Driver"
summary = "Installs another driver."
takes_effect = "restart"
needed_to_start = true
check = "check games"
commands = "install games"

[[leftover]]
id = "old-tool"
title = "Old Tool"
explanation = "An old tool."
check = "check old-tool"
action = "remove"
summary = "Removes the tool."
commands = "remove old-tool"
"#;

const OLD: &str = "7.3.9-300.fc45.x86_64";
const NOTHING: &str = "\nNothing can be applied until the NVIDIA driver works.";

/// The driver is there without its module. `kernels` have it.
fn machine(kernels: &str) -> FakeMachine {
    let roles = [
        ("performance", "performance-driver"),
        ("games", "protected-driver"),
    ];
    FakeMachine::fedora("45", "GNOME")
        .with_roles(CATALOGUE, &roles)
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(false, None)
        .command(DRIVER_MODULE_CHECK, 1, "")
        .printing_command(DRIVER_MODULE_KERNELS, kernels)
        .command("check terra", 0, "")
        .command("check fonts", 1, "")
        .command("check performance", 1, "")
        .command("find performance", 0, "")
        .command("check games", 1, "")
        .command("check old-tool", 0, "")
}

fn computer(machine: FakeMachine) -> FakeComputer {
    let repaired = Execution::succeeds()
        .changing("check performance", 0)
        .changing(DRIVER_MODULE_CHECK, 0);
    FakeComputer::new(machine)
        .when_run("add terra", Execution::succeeds())
        .when_run("install performance", repaired)
        .when_run(
            "install fonts",
            Execution::succeeds().changing("check fonts", 0),
        )
        .when_run(
            "remove old-tool",
            Execution::succeeds().changing("check old-tool", 1),
        )
}

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, options, answers);
    assert_eq!(errors, "");
    (exit, output)
}

#[test]
fn only_the_repair_is_applied_and_before_the_system_updates() {
    // They wait, and are not even looked for.
    let computer = computer(machine(&format!("{OLD}\n"))).checking_updates(100);
    let (exit, output) = apply(&computer, &[], "y\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(computer.executed(), ["install performance"]);
    assert!(!output.contains("Looking for system updates"), "{output}");
    assert!(output.contains("Apply 1 change to this computer?"));
    assert!(output.contains("\nThe rest comes later: "), "{output}");

    // The rest is possible then.
    let computer = computer.checking_updates(0);
    let (exit, output) = apply(&computer, &[], "y\n");
    assert_eq!(exit, Exit::Success, "{output}");
    let all = ["install performance", "install fonts", "remove old-tool"];
    assert_eq!(computer.executed(), all);
}

#[test]
fn the_repair_does_not_need_an_up_to_date_system() {
    // Each of them stops any other application.
    let waiting = computer(machine(OLD)).checking_updates(100);
    let unknown = computer(machine(OLD)).with_unreachable_repositories(&["fedora"], 0);
    for computer in [waiting, unknown] {
        let (exit, output) = apply(&computer, &["--yes"], "");
        assert_eq!(exit, Exit::Success, "{output}");
        assert_eq!(computer.executed(), ["install performance"]);

        // Once the driver works, the requirement is back.
        let (exit, output) = apply(&computer, &["--yes"], "");
        assert_eq!(exit, Exit::UpdatesFirst, "{output}");
        assert_eq!(computer.executed(), ["install performance"]);
    }
}

#[test]
fn the_plan_says_it_first_and_names_the_kernel_to_start() {
    let computer = computer(machine(&format!("{OLD}\n7.3.8-300.fc45.x86_64\n")));
    let (exit, output, _) = run_command(None, &computer, &["plan"], "");
    assert_eq!(exit, Exit::Success);
    let (_, warnings) = output.split_once("\nWarning: ").unwrap();
    assert!(
        warnings.starts_with("the NVIDIA driver is installed, but the Linux kernel in use"),
        "{output}"
    );
    let start = format!("choose the line with {OLD} in the startup menu");
    assert!(warnings.contains(&start), "{output}");
    assert!(warnings.contains("so do: 7.3.8-300.fc45.x86_64"));
    assert!(warnings.contains("repairs the driver, with performance below"));
    assert!(output.contains("Would be applied, in this order (1):"));
    let why = "Why not: the NVIDIA driver must work first, see the first warning above";
    assert!(output.contains(why), "{output}");
}

/// The modifications that wait name it as the first one.
#[test]
fn the_restart_then_the_end_of_life_come_after_it() {
    let machine = machine(OLD)
        .file(EXPECTED_RESTART, r#"{"modifications":["fonts"]}"#)
        .end_of_life_in(0);
    let (_, output, _) = run_command(None, &computer(machine), &["plan"], "");
    let place = |text: &str| output.find(text).expect(&output);
    let module = place("\nWarning: the NVIDIA driver is installed, but");
    let restart = place("\nWarning: a restart is still expected");
    let end_of_life = place("\nWarning: Fedora 45 reached its end of life");
    assert!(module < restart && restart < end_of_life, "{output}");
}

#[test]
fn says_that_no_kernel_has_the_module_or_that_it_is_unknown() {
    let (_, output, _) = run_command(None, &computer(machine("")), &["plan"], "");
    assert!(output.contains("No installed kernel has it."), "{output}");
    assert!(output.contains("If that fails, install the system updates"));

    let silent = machine("").command(DRIVER_MODULE_KERNELS, 1, "");
    let (_, output, _) = run_command(None, &computer(silent), &["plan"], "");
    assert!(!output.contains("No installed kernel has it"), "{output}");
    assert!(output.contains("could not find out whether another installed kernel has it"));
}

#[test]
fn names_a_tool_that_is_there_for_the_system_updates() {
    for (session, tool) in [
        ("GNOME", "with the app store of your desktop"),
        ("XFCE", "with sudo dnf upgrade"),
    ] {
        let machine = machine("").env("XDG_CURRENT_DESKTOP", Some(session));
        let (_, output, _) = run_command(None, &computer(machine), &["plan"], "");
        let advice = format!("install the system updates {tool}, restart, then try again");
        assert!(output.contains(&advice), "{output}");
    }
}

#[test]
fn without_a_repair_nothing_is_applied() {
    // The driver is right for the kernel that starts next.
    let done = || machine(OLD).command("check performance", 0, "");
    for options in [&[][..], &["--yes"], &["--add", "fonts"]] {
        let computer = computer(done());
        let (exit, output) = apply(&computer, options, "y\n");
        assert!(output.contains(NOTHING), "{output}");
        assert_eq!(exit, Exit::NothingApplied);
        assert_eq!(computer.executed(), [""; 0]);
    }

    // Another source brought the driver: only the user can choose another one.
    let gone = machine("").command("find performance", 1, "");
    let computer = computer(gone);
    let (exit, output) = apply(&computer, &["--refuse", "performance"], "y\n");
    assert_eq!(exit, Exit::NothingApplied);
    assert!(
        output.contains("--add performance or --add games"),
        "{output}"
    );
}

/// The plan is then only the repair, or nothing: the warning about the desktop must not promise more.
#[test]
fn another_desktop_or_a_console_does_not_say_that_the_rest_can_be_applied() {
    let nothing = || machine(OLD).command("check performance", 0, "");
    for session in [Some("XFCE"), None] {
        for (machine, title) in [
            (machine(OLD), "Would be applied, in this order (1):"),
            (nothing(), "Would be applied, in this order (0):"),
        ] {
            let machine = machine
                .env("XDG_CURRENT_DESKTOP", session)
                .with_desktops(&[]);
            let (_, output, _) = run_command(None, &computer(machine), &["plan"], "");
            assert!(output.contains(title), "{output}");
            let here = "You can still use Pixodrome here: this plan has nothing made only for";
            assert!(output.contains(here), "{output}");
            for false_promise in ["you can apply", "This plan has what suits"] {
                assert!(!output.contains(false_promise), "{output}");
            }
        }
    }
}

#[test]
fn another_driver_is_a_repair_too() {
    let computer = computer(machine("")).when_run(
        "install games",
        Execution::succeeds().changing("check games", 0),
    );
    let (exit, output) = apply(&computer, &["--add", "games"], "y\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(computer.executed(), ["install games"]);
}

/// Whatever the interface asks for.
fn helper(computer: &FakeComputer, ids: &[&str]) -> Ending {
    session::apply(computer, ids, None, &computer.in_session(&[]), &mut |_| {})
}

#[test]
fn the_root_helper_refuses_the_rest_by_itself() {
    let computer = computer(machine(OLD));
    for (ids, others) in [
        (&["fonts"][..], &["fonts"][..]),
        (
            &["fonts", "performance", "old-tool"],
            &["fonts", "old-tool"],
        ),
        // Without a driver that needs it.
        (&["terra"], &["terra"]),
    ] {
        let ids_refused = others.iter().map(|id| id.to_string()).collect();
        let refused = Objection::DriverModuleMissing { ids: ids_refused };
        match helper(&computer, ids) {
            Ending::Refused(reasons) => assert_eq!(reasons, [RefusalReason::List(refused)]),
            other => panic!("{ids:?}: {other:?}"),
        }
        assert_eq!(computer.executed(), [""; 0]);
    }
    let ending = helper(&computer, &["terra", "performance"]);
    assert!(matches!(ending, Ending::Finished(_)), "{ending:?}");
}

#[test]
fn an_unknown_answer_or_a_restart_to_come_blocks_nothing() {
    let unknown = machine("").command(DRIVER_MODULE_CHECK, 126, "");
    // This driver has just been installed, for the kernel that starts next.
    let expected = r#"{"modifications": ["performance"]}"#;
    let waiting = machine("")
        .file(EXPECTED_RESTART, expected)
        .command("check performance", 0, "");
    // Only the first one is asked about Secure Boot.
    for (machine, answers) in [(unknown, "k\ny\n"), (waiting, "y\n")] {
        let computer = computer(machine);
        let (_, output) = apply(&computer, &[], answers);
        assert!(
            computer.executed().contains(&"install fonts".into()),
            "{output}"
        );
    }
}

#[test]
fn the_plan_in_json_has_its_codes() {
    let computer = computer(machine(OLD));
    let (_, output, _) = run_command(None, &computer, &["plan", "--json"], "");
    let plan: serde_json::Value = serde_json::from_str(&output).unwrap();
    let missing = serde_json::json!({
        "code": "driver-module-missing",
        "kernels": [OLD],
        "repair": "performance",
        "drivers": [],
        // Told with the repair, which may bring it.
        "older_kernel": {
            "code": "older-kernel-possible",
            "driver": "performance",
            "download": 500 << 20,
            "needed": { "/": 2_u64 << 30, "/boot": 400 << 20 },
            "protected_games": ["games"],
        },
        "unfinished": null,
    });
    assert_eq!(plan["warnings"][0], missing);
}

#[test]
fn the_repair_keeps_the_saved_choices_for_the_rest() {
    let computer = computer(machine(OLD));
    let saved = computer.saved_choices();
    std::fs::create_dir_all(saved.parent().unwrap()).unwrap();
    let content = serde_json::json!({
        "format": 1,
        "saved_at": std::time::SystemTime::UNIX_EPOCH.elapsed().unwrap().as_secs(),
        "boot_id": "before",
        "awaited": "restart",
        "remaining": ["fonts"],
        "added": [],
        "refused": [],
    });
    std::fs::write(&saved, content.to_string()).unwrap();
    let (exit, output) = apply(&computer, &["--resume"], "y\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(computer.executed(), ["install performance"]);
    assert!(saved.exists());
    let (exit, output) = apply(&computer, &["--resume"], "y\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert_eq!(
        computer.executed(),
        ["install performance", "install fonts", "remove old-tool"]
    );
}

#[test]
fn the_repair_says_that_it_cancels_a_scheduled_update() {
    for (other, by) in [
        (Other::Discover, "by Discover"),
        (Other::Software, "by GNOME Software"),
    ] {
        let computer = computer(machine(OLD)).with_an_update_of(other);
        let told = "The repair of the NVIDIA driver cancels it";
        let (exit, output) = apply(&computer, &["--yes"], "");
        assert!(output.contains(told), "{output}");
        assert_eq!(exit, Exit::UpdatesFirst);
        assert_eq!(computer.executed(), [""; 0]);

        let (exit, output) = apply(&computer, &[], "y\n");
        let (before, _) = output.split_once("Apply 1 change").unwrap();
        assert!(before.contains(by) && before.contains(told), "{before}");
        assert_eq!(exit, Exit::Success);
        assert_eq!(computer.executed(), ["install performance"]);
    }
}

#[test]
fn the_root_helper_cancels_a_scheduled_update_for_nothing_else() {
    // An armed update of Pixodrome is like that of GNOME Software for DNF.
    for other in [Other::Discover, Other::Software] {
        let working = machine(OLD).command(DRIVER_MODULE_CHECK, 0, "");
        let computer = computer(working).with_an_update_of(other);
        match helper(&computer, &["fonts"]) {
            Ending::Refused(reasons) => {
                assert_eq!(reasons, [RefusalReason::OtherUpdateScheduled]);
            }
            other => panic!("{other:?}"),
        }
        assert_eq!(computer.executed(), [""; 0]);
        assert!(computer.has_an_update_of(other));
    }
}

#[test]
fn says_what_to_do_without_any_repair() {
    // No driver of the catalogue is for this card.
    let old = machine("").pci(&[("0x10de", "0x0640", "0x030000")]);
    let (_, output, _) = run_command(None, &computer(old), &["plan"], "");
    let what = "This plan has no repair, and Pixodrome has no other driver to propose. Install the \
                system updates";
    assert!(output.contains(what), "{output}");
}
