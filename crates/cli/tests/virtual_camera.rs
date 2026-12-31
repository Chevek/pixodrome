//! Software that comes with other software, and that a driver or Secure Boot takes away: the virtual
//! camera of OBS Studio, from end to end on a simulated machine.

mod harness;

use harness::fake_computer::fake_machine::{FakeMachine, unknown_mok};
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_cli::Exit;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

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
conflicts = ["camera"]
title = "Signed Driver"
windows = "Driver"
summary = "Installs a signed driver."
check = "check signed-driver"
takes_effect = "restart"
needed_to_start = true
commands = "install signed-driver"

[[modification]]
id = "studio"
mode = "optional"
default = false
category = "software"
title = "Studio"
windows = "Studio"
summary = "Installs the studio."
check = "check studio"
commands = "install studio"
uninstall_summary = "Removes the studio."
uninstall_commands = "remove studio"

[[modification]]
id = "camera"
mode = "optional"
default = false
category = "software"
selected_with = "studio"
needs_module = true
requires = ["studio"]
conflicts = ["signed-driver"]
title = "Virtual Camera"
notice = "Not available yet with Secure Boot."
windows = "Virtual Camera"
summary = "Installs a camera."
check = "check camera"
check_parts = "missing parts of camera"
takes_effect = "restart"
commands = "install camera"
uninstall_summary = "Removes the camera."
uninstall_commands = "remove camera"

[[modification]]
id = "memory"
mode = "auto"
title = "Memory"
windows = "Memory"
summary = "Changes the memory."
check = "check memory"
takes_effect = "restart"
commands = "change memory"
"#;

const RADEON: (&str, &str) = ("0x1002", "0x744c");
const RTX_5090: (&str, &str) = ("0x10de", "0x2b85");

/// Where these are applied from the start.
fn computer(card: (&str, &str), secure_boot: bool, applied: &[&str]) -> FakeComputer {
    computer_lacking("", card, secure_boot, applied)
}

/// Without this part of the camera.
fn computer_lacking(
    part: &str,
    (vendor, card): (&str, &str),
    secure_boot: bool,
    applied: &[&str],
) -> FakeComputer {
    let roles = [
        ("fast-driver", "performance-driver"),
        ("signed-driver", "protected-driver"),
    ];
    let machine = FakeMachine::fedora("45", "GNOME")
        .with_roles(CATALOGUE, &roles)
        .pci(&[(vendor, card, "0x030000")])
        .secure_boot(secure_boot, None)
        .printing_command("missing parts of camera", part);
    let ids = ["fast-driver", "signed-driver", "studio", "camera", "memory"];
    FakeComputer::new(ids.iter().fold(machine, |machine, id| {
        let check = format!("check {id}");
        machine.command(&check, i32::from(!applied.contains(id)), "")
    }))
}

fn text(computer: &FakeComputer, command: &[&str]) -> String {
    let (_, output, errors) = run_command(None, computer, command, "");
    assert_eq!(errors, "");
    output
}

fn plan(computer: &FakeComputer, options: &[&str]) -> Value {
    serde_json::from_str(&text(computer, &[&["plan", "--json"], options].concat())).unwrap()
}

#[test]
fn a_build_that_fails_prevents_neither_the_studio_nor_the_restart() {
    let camera = Execution::succeeds().making_say("check camera", "");
    let camera = camera.making_say("missing parts of camera", "module for the kernel\n");
    let computer = computer(RADEON, false, &[])
        .when_run(
            "install studio",
            Execution::succeeds().changing("check studio", 0),
        )
        .when_run("install camera", camera)
        .when_run(
            "change memory",
            Execution::succeeds().changing("check memory", 0),
        );
    let (exit, output, errors) = run_apply(None, &computer, &["--add", "studio", "--yes"], "");
    assert_eq!(errors, "");
    let (_, report) = output.split_once("Report:\n").unwrap();
    assert!(report.contains("- Studio (studio): applied\n"), "{report}");
    let camera = "- Virtual Camera (camera): applied, but these parts of it are missing: module for the kernel";
    assert!(report.contains(camera), "{report}");
    assert!(report.contains("Restart now?"), "{report}");
    assert_eq!(exit, Exit::Incomplete);
    let all = ["install studio", "install camera", "change memory"];
    assert_eq!(computer.executed(), all);
}

#[test]
fn the_plan_says_why_it_comes_and_why_it_does_not_come_yet() {
    let with_studio = plan(&computer(RADEON, false, &[]), &["--add", "studio"]);
    let retained = with_studio["retained"].as_array().unwrap();
    let camera = retained.iter().find(|r| r["id"] == "camera").unwrap();
    assert_eq!(
        camera["reason"],
        json!({ "code": "selected-with", "software": "studio" })
    );
    let output = text(&computer(RADEON, false, &[]), &["plan", "--add", "studio"]);
    assert!(output.contains("comes with studio"), "{output}");

    let output = text(&computer(RADEON, true, &[]), &["plan", "--add", "studio"]);
    // Adding it would not be enough.
    assert!(!output.contains("only applied if you add it"), "{output}");
    let (_, excluded) = output.split_once("\nWould not be applied").unwrap();
    let (_, excluded) = excluded.split_once("Virtual Camera").unwrap();
    assert!(
        excluded.contains("Not available yet with Secure Boot."),
        "{output}"
    );
}

#[test]
fn the_plan_says_that_it_is_lost() {
    let applied = ["fast-driver", "studio", "camera"];
    let there = computer(RTX_5090, false, &applied);
    let asked = ["--add", "signed-driver"];
    let expected = json!({
        "code": "software-lost", "id": "camera",
        "cause": { "code": "removed-by", "by": "signed-driver" },
    });
    let warnings = plan(&there, &asked)["warnings"].clone();
    assert!(
        warnings.as_array().unwrap().contains(&expected),
        "{warnings}"
    );
    let output = text(&there, &[&["plan"], &asked[..]].concat());
    assert!(
        output.contains(
            "camera leaves with signed-driver, retained below, unless another package needs it: this \
             driver removes the tool that builds its module, an addition to the Linux kernel."
        ),
        "{output}"
    );

    let there = computer_lacking("signature\n", RADEON, true, &applied[1..]);
    let expected = json!({
        "code": "software-lost", "id": "camera", "cause": { "code": "secure-boot" },
    });
    let warnings = plan(&there, &[])["warnings"].clone();
    assert!(
        warnings.as_array().unwrap().contains(&expected),
        "{warnings}"
    );
    let output = text(&there, &["plan"]);
    assert!(
        output.contains("camera does not work with Secure Boot"),
        "{output}"
    );
}

/// The plan itself is the one of a computer without Secure Boot.
#[test]
fn turning_secure_boot_on_says_first_that_it_is_lost() {
    let warning = "Warning: Secure Boot would stop this: camera.";
    for (applied, said) in [(&["studio", "camera"][..], true), (&["studio"], false)] {
        let computer = computer(RADEON, false, applied);
        let (_, output, errors) = run_apply(None, &computer, &[], "c\nn\n");
        assert_eq!(errors, "");
        assert!(output.contains("To turn Secure Boot on"), "{output}");
        assert_eq!(output.contains(warning), said, "{output}");
        let why = "It refuses its module, an addition to the Linux kernel.";
        assert_eq!(output.contains(why), said, "{output}");
    }
    // Nothing is claimed without a proof.
    let mut computer = computer(RADEON, false, &["studio", "camera"]);
    computer.machine = computer.machine.secure_boot(false, Some(&unknown_mok()));
    let (_, output, _) = run_apply(None, &computer, &[], "c\nn\n");
    assert!(!output.contains(warning), "{output}");
    let perhaps = "Warning: Secure Boot may stop this: camera. Pixodrome could not tell whether it \
                   accepts the key that signed its module, an addition to the Linux kernel.";
    assert!(output.contains(perhaps), "{output}");
}
