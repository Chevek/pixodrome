//! Outside a session of GNOME or KDE Plasma: another desktop, a console or SSH. What the plan
//! has then, what the user reads, which tools are named, and the restart. With the real root
//! helper, on a simulated computer.

mod harness;

use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer, Other};
use harness::{run_apply, run_command};
use pixodrome_application::FIRMWARE_UPDATES;
use pixodrome_application::session::Restart;
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "codecs"
mode = "auto"
title = "Codecs"
windows = "Codecs"
summary = "Installs codecs."
check = "check codecs"
takes_effect = "restart"
commands = "install codecs"

[[modification]]
id = "phone"
mode = "auto"
desktops = ["gnome"]
title = "Phone"
windows = "Phone Link"
summary = "Links the phone with GNOME."
check = "check phone"
commands = "install phone"

[[modification]]
id = "widget"
mode = "auto"
desktops = ["kde"]
title = "Widget"
windows = "Widgets"
summary = "Adds a widget to KDE Plasma."
check = "check widget"
commands = "install widget"
"#;

/// `None`: a console, or SSH.
fn computer(session: Option<&str>, installed: &[&str]) -> FakeComputer {
    let applied = |check| Execution::succeeds().changing(check, 0);
    let machine = FakeMachine::fedora("45", "GNOME")
        .env("XDG_CURRENT_DESKTOP", session)
        .with_desktops(installed)
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check codecs", 1, "")
        .command("check phone", 1, "")
        .command("check widget", 1, "");
    FakeComputer::new(machine)
        .when_run("install codecs", applied("check codecs"))
        .when_run("install phone", applied("check phone"))
        .when_run("install widget", applied("check widget"))
}

fn plan(computer: &FakeComputer) -> String {
    let (exit, output, errors) = run_command(None, computer, &["plan"], "");
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    output
}

fn plan_json(computer: &FakeComputer) -> Value {
    let (exit, output, errors) = run_command(None, computer, &["plan", "--json"], "");
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    serde_json::from_str(&output).unwrap()
}

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String) {
    let (exit, output, errors) = run_apply(None, computer, options, answers);
    assert_eq!(errors, "", "{output}");
    (exit, output)
}

/// A session, what is installed, and what comes of them.
struct Case {
    session: Option<&'static str>,
    installed: &'static [&'static str],
    title: &'static str,
    /// In the JSON.
    desktop: Value,
    /// Besides what suits every desktop.
    own: &'static [&'static str],
    /// In the text, then in the JSON.
    warning: Option<(&'static str, Value)>,
}

/// Each line of the table of docs/adr/0001-moteur-commun-deux-interfaces-natives.md.
fn cases() -> Vec<Case> {
    vec![
        Case {
            session: Some("GNOME"),
            installed: &["gnome", "plasma"],
            title: "Fedora 45 with GNOME",
            desktop: json!("gnome"),
            own: &["phone"],
            warning: None,
        },
        Case {
            session: Some("KDE"),
            installed: &["gnome", "plasma"],
            title: "Fedora 45 with KDE Plasma",
            desktop: json!("kde"),
            own: &["widget"],
            warning: None,
        },
        Case {
            session: Some("XFCE"),
            installed: &["xfce"],
            title: "Fedora 45",
            desktop: Value::Null,
            own: &[],
            warning: Some((
                "Warning: Pixodrome is not tested with your desktop, \"XFCE\", only with GNOME and \
                 KDE Plasma. You can still use Pixodrome here: this plan has nothing made only for \
                 GNOME or KDE Plasma.\n",
                json!({ "code": "untested-desktop", "found": ["XFCE"], "installed": [] }),
            )),
        },
        Case {
            session: Some("COSMIC"),
            installed: &["cosmic", "gnome"],
            title: "Fedora 45",
            desktop: Value::Null,
            own: &[],
            warning: Some((
                "Warning: Pixodrome is not tested with your desktop, \"COSMIC\", only with GNOME \
                 and KDE Plasma. You can still use Pixodrome here: this plan has nothing made only \
                 for GNOME or KDE Plasma. GNOME is installed too: for what is made for it, log in to GNOME, then run \
                 Pixodrome there.\n",
                json!({
                    "code": "untested-desktop",
                    "found": ["COSMIC"],
                    "installed": ["gnome"],
                }),
            )),
        },
        Case {
            session: Some("Budgie:GNOME"),
            installed: &["gnome", "plasma"],
            title: "Fedora 45",
            desktop: Value::Null,
            own: &[],
            warning: Some((
                "GNOME and KDE Plasma are installed too: for what is made for one of them, log in \
                 to it, then run Pixodrome there.\n",
                json!({
                    "code": "untested-desktop",
                    "found": ["Budgie", "GNOME"],
                    "installed": ["gnome", "kde"],
                }),
            )),
        },
        Case {
            session: None,
            installed: &["gnome"],
            title: "Fedora 45 with GNOME",
            desktop: json!("gnome"),
            own: &["phone"],
            warning: None,
        },
        Case {
            session: None,
            installed: &["plasma"],
            title: "Fedora 45 with KDE Plasma",
            desktop: json!("kde"),
            own: &["widget"],
            warning: None,
        },
        Case {
            session: None,
            installed: &["gnome", "plasma"],
            title: "Fedora 45",
            desktop: Value::Null,
            own: &[],
            warning: Some((
                "Warning: GNOME and KDE Plasma are both installed, and this session does not tell \
                 which one you use. You can still use Pixodrome here: this plan has nothing made \
                 only for GNOME or KDE Plasma. For what is made for one of them, log in to it, then run Pixodrome there.\n",
                json!({ "code": "no-desktop", "installed": ["gnome", "kde"] }),
            )),
        },
        // Fedora Server too.
        Case {
            session: None,
            installed: &[],
            title: "Fedora 45",
            desktop: Value::Null,
            own: &[],
            warning: Some((
                "Warning: no desktop was found: this session has none, and neither GNOME nor KDE \
                 Plasma is installed. You can still use Pixodrome here: this plan has nothing made \
                 only for GNOME or KDE Plasma.\n",
                json!({ "code": "no-desktop", "installed": [] }),
            )),
        },
    ]
}

#[test]
fn every_session_has_its_plan() {
    for case in cases() {
        let computer = computer(case.session, case.installed);
        let named = format!("{:?}, {:?}", case.session, case.installed);
        let text = plan(&computer);
        let title = format!("Pixodrome plan for {}\n", case.title);
        assert!(text.starts_with(&title), "{named}: {text}");
        match &case.warning {
            Some((warning, _)) => assert!(text.contains(warning), "{named}: {text}"),
            None => assert!(!text.contains("\nWarning: "), "{named}: {text}"),
        }

        // "Another" desktop would mean that the plan is for one.
        for (id, name) in [("phone", "GNOME"), ("widget", "KDE Plasma")] {
            let why = match (case.own.contains(&id), case.desktop.is_null()) {
                (true, _) => continue,
                (false, true) => format!("Why not: made only for {name}\n"),
                (false, false) => format!("Why not: made for another desktop: {name}\n"),
            };
            assert_eq!(text.matches(&why).count(), 1, "{named}: {text}");
        }

        let plan = plan_json(&computer);
        assert_eq!(plan["format"], 1);
        assert_eq!(plan["desktop"], case.desktop, "{named}");
        let warnings = Vec::from_iter(case.warning.map(|(_, warning)| warning));
        assert_eq!(plan["warnings"], json!(warnings), "{named}");
        let retained = plan["retained"].as_array().unwrap().iter();
        let retained: Vec<_> = retained.map(|m| m["id"].as_str().unwrap()).collect();
        assert_eq!(retained, [&["codecs"], case.own].concat(), "{named}");
        for (id, desktop) in [("phone", "gnome"), ("widget", "kde")] {
            let excluded = plan["excluded"].as_array().unwrap();
            let excluded = excluded.iter().find(|m| m["id"] == id);
            let reason = json!({ "code": "other-desktop", "desktops": [desktop] });
            match excluded {
                Some(excluded) => assert_eq!(excluded["reason"], reason, "{named}"),
                None => assert_eq!(case.own, [id], "{named}"),
            }
        }
    }
}

/// The root helper looks at the computer by itself, and accepts the same list.
#[test]
fn every_plan_is_applied_without_a_question() {
    for case in cases() {
        let computer = computer(case.session, case.installed);
        let named = format!("{:?}, {:?}", case.session, case.installed);
        let (exit, output) = apply(&computer, &["--yes"], "");
        assert_eq!(exit, Exit::Success, "{named}: {output}");
        let ids = [&["codecs"], case.own].concat();
        let installed: Vec<_> = ids.iter().map(|id| format!("install {id}")).collect();
        assert_eq!(computer.executed(), installed, "{named}");
        if let Some((warning, _)) = case.warning {
            assert!(output.contains(warning), "{named}: {output}");
        }
    }
}

#[test]
fn an_unknown_name_of_a_desktop_is_never_in_the_json() {
    let computer = computer(Some("alice-secret:sway"), &[]);
    let plan = plan_json(&computer);
    let warning = json!({ "code": "untested-desktop", "found": ["sway"], "installed": [] });
    assert_eq!(plan["warnings"], json!([warning]));
    assert!(!plan.to_string().contains("alice"));
}

/// What the user reads about the updates of the system and of the firmware, by session and
/// installed desktops.
#[test]
fn names_tools_that_are_there() {
    let webcam = r#"{ "Devices": [ { "Name": "Webcam", "Releases": [ {} ] } ] }"#;
    for (session, installed, system, firmware) in [
        (
            Some("XFCE"),
            &["gnome"][..],
            "sudo dnf upgrade",
            "run fwupdmgr update",
        ),
        (None, &[], "sudo dnf upgrade", "run fwupdmgr update"),
        (
            None,
            &["gnome", "plasma"],
            "sudo dnf upgrade",
            "run fwupdmgr update",
        ),
        (None, &["gnome"], "Software", "open Software"),
        (None, &["plasma"], "Discover", "open Discover"),
    ] {
        let computer = computer(session, installed).checking_updates(100);
        computer.machine.change_output(FIRMWARE_UPDATES, webcam);
        let (exit, output) = apply(&computer, &["--yes"], "");
        assert_eq!(exit, Exit::UpdatesFirst);
        let system = format!("Or install them with {system}.\n");
        assert!(output.contains(&system), "{output}");
        let firmware = format!("to do it yourself, {firmware}.\n");
        assert!(output.contains(&firmware), "{output}");
    }
}

const CLOSES: &str = "\nSave your work before restarting: all your applications will be closed at \
                      once, without asking you anything.\n";
const RESTART: &str = "\nRestart now?\n";

#[test]
fn restarts_through_systemd_once_the_user_knows_that_the_applications_are_closed() {
    for (session, installed) in [
        (Some("XFCE"), &["gnome"][..]),
        (None, &["gnome", "plasma"]),
        (None, &[]),
        // Installed, but nobody has opened it here.
        (None, &["gnome"]),
        (None, &["plasma"]),
    ] {
        for (answer, restarts) in [
            ("y\n", &[Restart::Normal][..]),
            ("n\n", &[]),
            ("\n", &[]),
            ("", &[]),
        ] {
            let computer = computer(session, installed);
            let (exit, output) = apply(&computer, &["--yes"], answer);
            assert_eq!(exit, Exit::Success);
            let told = output.find(CLOSES).expect(&output);
            assert!(told < output.find(RESTART).unwrap(), "{output}");
            assert_eq!(computer.restarts(), restarts, "{session:?} {answer:?}");
            let asked = vec!["systemd"; restarts.len()];
            assert_eq!(computer.asked_to_restart(), asked);
            let restarting = output.contains("\nRestarting. All your applications are closed.\n");
            assert_eq!(restarting, !restarts.is_empty(), "{output}");
        }
    }
    // A desktop lets them save.
    let computer = computer(Some("GNOME"), &["gnome"]);
    let (_, output) = apply(&computer, &["--yes"], "y\n");
    assert!(output.contains("\nSave your work before restarting.\n"));
    assert_eq!(computer.asked_to_restart(), ["GNOME"]);
}

#[test]
fn says_how_to_restart_if_systemd_refuses() {
    let computer = computer(Some("XFCE"), &[]).refusing_to_restart();
    let (exit, output) = apply(&computer, &["--yes"], "y\n");
    assert_eq!(exit, Exit::Success);
    let refused = "The computer did not restart (Operation inhibited by \"alice\"). Close your \
                   applications, then restart it with systemctl reboot.\n";
    assert!(output.ends_with(refused), "{output}");
}

/// The other restarts say it too, each before the answer.
#[test]
fn every_restart_says_that_the_applications_are_closed() {
    let updates = Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"]);
    let others = [
        (
            computer(Some("XFCE"), &[]).with_updates(updates),
            "y\ny\n",
            "Restart now to install them? [y/N]",
        ),
        (
            computer(None, &[]).with_an_update_of(Other::Unknown),
            "y\n",
            "Restart now to install it? [y/N]",
        ),
        (
            computer(None, &[]).having_changed_since_the_start(&["systemd"]),
            "y\n",
            "asking you anything. [y/N]",
        ),
    ];
    for (computer, answers, question) in others {
        let (exit, output) = apply(&computer, &[], answers);
        assert_eq!(exit, Exit::NothingApplied);
        let (before, after) = output.split_once(question).expect(&output);
        let before = format!("{before}{question}");
        let closed = "Save your work before";
        let warning = ": all your applications will be closed at once, without asking you anything";
        assert!(before.contains(closed), "{output}");
        assert!(before.contains(warning), "{output}");
        assert!(after.contains("Restarting."), "{output}");
        assert_eq!(computer.asked_to_restart(), ["systemd"]);
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

#[test]
fn a_choice_of_gnome_resumed_in_another_desktop_is_no_longer_in_the_plan() {
    let computer = computer(Some("XFCE"), &["gnome"]);
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let choices = json!({
        "format": 1,
        "saved_at": now.as_secs(),
        "boot_id": "an-earlier-start",
        "awaited": "restart",
        "remaining": ["phone", "codecs"],
        "added": ["phone"],
        "refused": [],
    });
    let path = computer.saved_choices();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, choices.to_string()).unwrap();

    let (exit, output) = apply(&computer, &["--resume"], "y\nn\n");
    assert_eq!(exit, Exit::Success, "{output}");
    assert!(
        output.contains("- No longer in this plan: phone.\n"),
        "{output}"
    );
    assert!(output.contains("- Still to do: codecs.\n"), "{output}");
    assert_eq!(computer.executed(), ["install codecs"]);
}
