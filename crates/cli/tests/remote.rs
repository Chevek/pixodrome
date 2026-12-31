//! `pixodrome-cli apply` from another computer: what it says of the MOK screen and of the settings
//! of the firmware, which need the user in front of this one, and the restarts that it then does not
//! do. With the real root helper, on a simulated computer.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer, Other};
use harness::{run_apply, run_command};
use pixodrome_application::session::Restart;
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "key"
mode = "auto"
when = ["secure-boot"]
title = "Key"
windows = "Driver signature enforcement"
summary = "Asks to trust a key."
check = "check key"
check_pending = "check request"
takes_effect = "restart"
mok_request = "is key missing"
commands = "request key"

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
takes_effect = "restart"
commands = "install fonts"
"#;

const MAY_ASK: &str = "
Warning: this session is remote, and this plan may ask to confirm a key. If it does, the next start of this \
computer stops on a blue screen, and waits there for someone in front of it: until then, you cannot reach it. \
You can apply this plan from here, but only restart once you can be in front of this computer.
";
const APPLY: &str = "\nApply 2 changes to this computer? [y/N] ";
const HAS_CODE: &str = "\nHave you written down or photographed this code? [y/N] ";
const HAS_EARLIER_CODE: &str = "\nDo you still have this code? [y/N] ";
const WAITS: &str = "
This session is remote: at the next start, this computer may stop on the blue screen, and wait there for someone in \
front of it. Until then, you cannot reach it.
";
const IN_FRONT: &str = "\nWill you be in front of this computer when it restarts? [y/N] ";
const RESTART: &str = "\nRestart now?\n";
const LATER: &str = "
Not restarted. Run this command again once you can be in front of this computer: what waits for the blue screen is \
kept until the next start.
";
const FIRMWARE: &str = "
This session is remote: only someone in front of this computer can use the firmware settings. Pixodrome does not \
restart it into them from here, as you could no longer reach it.
";

/// In front of the computer.
fn computer(firmware: impl FnOnce(FakeMachine) -> FakeMachine) -> FakeComputer {
    let applied = |check| Execution::succeeds().changing(check, 0);
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("is key missing", 0, "")
        .command("check key", 1, "")
        .command("check request", 1, "")
        .command("check fonts", 1, "");
    FakeComputer::new(firmware(machine))
        .when_run("request key", applied("check request"))
        .when_run("install fonts", applied("check fonts"))
        .listing_mok_requests("[key 1]", "")
}

fn by_ssh() -> FakeComputer {
    computer(|machine| machine.secure_boot(true, None).by_ssh())
}

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, options, answers);
    assert_eq!(errors, "", "{output}");
    (exit, output)
}

/// Each of these comes once, in this order.
fn assert_in_order(output: &str, texts: &[&str]) {
    let mut after = output;
    for text in texts {
        assert_eq!(output.matches(text).count(), 1, "{text}\n{output}");
        (_, after) = after
            .split_once(text)
            .unwrap_or_else(|| panic!("{text}\n{output}"));
    }
}

#[test]
fn the_user_knows_of_the_mok_screen_before_the_application_then_before_the_restart() {
    let computer = by_ssh();
    let (exit, output) = apply(&computer, &[], "k\ny\ny\ny\ny\n");
    assert_eq!(exit, Exit::Success);
    let all = [MAY_ASK, APPLY, HAS_CODE, WAITS, IN_FRONT, RESTART];
    assert_in_order(&output, &all);
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn yes_shows_the_warning_and_is_not_blocked_but_accepts_no_restart() {
    for (answers, last) in [("y\n", LATER), ("y\nn\ny\n", LATER), ("", "")] {
        let computer = by_ssh();
        let (exit, output) = apply(&computer, &["--yes"], answers);
        assert_eq!(exit, Exit::Success);
        assert_in_order(&output, &[MAY_ASK, "\nReport:\n", HAS_CODE]);
        assert!(!output.contains(RESTART), "{output}");
        assert!(output.ends_with(last), "{output}");
        assert_eq!(computer.executed(), ["request key", "install fonts"]);
        assert_eq!(computer.restarts(), []);
    }
}

#[test]
fn a_plan_without_a_key_has_no_such_warning() {
    let computer = by_ssh();
    let (_, output) = apply(&computer, &["--yes", "--refuse", "key"], "y\n");
    assert!(!output.contains("remote"), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn in_front_of_the_computer_nothing_changes() {
    let consoles: [fn(FakeMachine) -> FakeMachine; 2] =
        [|m| m, |m| m.env("XDG_CURRENT_DESKTOP", None)];
    for session in consoles {
        let computer = computer(|machine| session(machine).secure_boot(true, None));
        let (_, output) = apply(&computer, &["--yes"], "y\ny\n");
        assert!(!output.contains("remote"), "{output}");
        assert!(!output.contains(IN_FRONT), "{output}");
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

fn updates() -> Execution {
    Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"])
}

/// The key was asked for by an earlier application.
fn with_a_waiting_request() -> FakeComputer {
    let computer = by_ssh();
    apply(&computer, &["--yes"], "");
    computer
}

#[test]
fn an_earlier_request_waits_for_the_user_before_the_updates() {
    let first = "\nInstall the system updates first? [y/N] ";
    let install = "Restart now to install them? [y/N] ";
    let computer = with_a_waiting_request().with_updates(updates());
    let (exit, output) = apply(&computer, &[], "y\nn\ny\ny\n");
    assert_eq!(exit, Exit::NothingApplied);
    assert_in_order(&output, &[HAS_EARLIER_CODE, WAITS, IN_FRONT, LATER]);
    assert!(!output.contains(first), "{output}");
    assert_eq!(computer.restarts(), []);

    let (_, output) = apply(&computer, &[], "y\ny\ny\ny\n");
    let again = "Be in front of this computer then: the blue screen comes first.";
    assert_in_order(&output, &[IN_FRONT, first, again, install]);
    assert_eq!(computer.restarts(), [Restart::Normal]);
    assert!(computer.has_installed_the_updates());
}

#[test]
fn so_does_it_before_an_update_that_is_already_scheduled() {
    let install = "\nRestart now to install it? [y/N] ";
    let computer = with_a_waiting_request().with_an_update_of(Other::Discover);
    let (_, output) = apply(&computer, &[], "y\nn\ny\n");
    assert_in_order(&output, &[HAS_EARLIER_CODE, WAITS, IN_FRONT, LATER]);
    assert_eq!(computer.restarts(), []);
    // The user restarts alone then.
    let (exit, output) = apply(&computer, &["--yes"], "");
    assert_eq!(exit, Exit::UpdatesFirst);
    assert_in_order(&output, &["\nNothing was changed. Restart", WAITS]);

    let (_, output) = apply(&computer, &[], "y\ny\ny\n");
    assert_in_order(&output, &[IN_FRONT, install]);
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

/// With `--yes`, Pixodrome does not restart for the updates: the user does.
#[test]
fn a_user_who_restarts_alone_knows_of_the_blue_screen() {
    let certain = with_a_waiting_request;
    let uncertain = || {
        let computer = with_a_waiting_request().when_run("request key", Execution::fails(1));
        apply(&computer, &["--yes"], "");
        computer
    };
    let available = "\nWarning: system updates are waiting, and must be installed first.";
    let scheduled = "\nNothing was changed. Restart this computer, then run this command again.\n";
    for (computer, told) in [
        (
            certain().with_updates(updates()),
            "install them with Software.\n",
        ),
        (
            uncertain().with_updates(updates()),
            "install them with Software.\n",
        ),
        (certain().with_an_update_of(Other::Discover), scheduled),
        (uncertain().with_an_update_of(Other::Discover), scheduled),
    ] {
        let (exit, output) = apply(&computer, &["--yes"], "");
        assert_eq!(exit, Exit::UpdatesFirst);
        assert_in_order(&output, &[told, WAITS]);
        assert!(!output.contains("[y/N]"), "{output}");
    }
    // Nothing waits for that screen.
    let (_, output) = apply(&by_ssh().with_updates(updates()), &["--yes"], "");
    assert!(output.contains(available), "{output}");
    assert!(!output.contains(WAITS), "{output}");
}

#[test]
fn the_question_about_secure_boot_leads_to_the_steps_but_not_to_the_firmware() {
    for is_on in [true, false] {
        let computer = computer(|machine| machine.secure_boot(is_on, None).by_ssh());
        let (exit, output) = apply(&computer, &[], "c\ny\ny\n");
        assert_eq!(exit, Exit::NothingApplied);
        let open = "\n  1. Once you are in front of this computer, restart it into the firmware \
                    settings, also called BIOS: systemctl reboot --firmware-setup\n";
        assert_in_order(&output, &[open, "\n  5. Back in Fedora", FIRMWARE]);
        assert!(output.ends_with(FIRMWARE), "{output}");
        assert!(output.contains("Your choices are saved"), "{output}");
        assert!(!output.contains("Restart now"), "{output}");
        assert_eq!(computer.asked_to_restart(), [""; 0]);
    }
}

#[test]
fn the_end_of_an_application_does_not_lead_to_the_firmware_either() {
    let computer = computer(|m| m.with_roles(CATALOGUE, &[]).setup_mode(None).by_ssh());
    computer.machine.change_command("check fonts", 0, "");
    computer.machine.change_command("check key", 0, "");
    let (exit, output) = apply(&computer, &[], "y\ny\n");
    assert_eq!(exit, Exit::Success);
    let (plan, end) = output.split_once("\nNothing to apply.\n").unwrap();
    for part in [plan, end] {
        assert_in_order(part, &["first restore the factory keys", FIRMWARE]);
    }
    assert!(!output.contains("Restart now"), "{output}");
    assert_eq!(computer.asked_to_restart(), [""; 0]);

    // The plan alone names the same steps.
    let (_, output, _) = run_command(None, &computer, &["plan"], "");
    assert_in_order(&output, &["first restore the factory keys", FIRMWARE]);
}

#[test]
fn an_earlier_request_for_the_firmware_that_stays_prevents_the_restart() {
    let computer = by_ssh()
        .opening_firmware_next()
        .keeping_the_firmware_request();
    let (_, output) = apply(&computer, &["--yes", "--refuse", "key"], "y\n");
    let kept = "The computer did not restart: its next start would open the firmware settings, as \
                someone asked for earlier, and you could no longer reach it from this remote \
                session. To cancel that: sudo busctl call org.freedesktop.login1 \
                /org/freedesktop/login1 org.freedesktop.login1.Manager SetRebootToFirmwareSetup b \
                false. Then run this command again.\n";
    assert!(output.ends_with(kept), "{output}");
    assert_eq!(computer.asked_to_restart(), [""; 0]);
}
