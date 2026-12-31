//! `pixodrome-cli` with software whose file only the user can download, from end to end on a
//! simulated computer. No page is ever opened for real.

mod harness;

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::{run_apply, run_command};
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "fonts"
mode = "optional"
default = false
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"

[[modification]]
id = "launcher"
mode = "optional"
default = false
category = "software"
title = "Game Launcher"
windows = "Game Launcher"
summary = "Puts the launcher in your menu."
guided = "downloaded-file"
file_page = "https://launcher.example/"
file_names = ["Launcher*.AppImage", "launcher*.appimage"]
check_file = "check file"
check = "check launcher"
user_commands = "install launcher"
uninstall_summary = "Removes the launcher from your menu."
uninstall_user_commands = "remove launcher"

[[modification]]
id = "theme"
mode = "optional"
default = false
requires = ["launcher"]
title = "Launcher Theme"
windows = "None"
summary = "Changes the colors of the launcher."
check = "check theme"
user_commands = "install theme"
"#;

/// Nothing is there yet, and all succeeds.
fn computer() -> FakeComputer {
    let ids = ["fonts", "launcher", "theme"];
    let machine = FakeMachine::fedora("45", "GNOME").file(INSTALLED_CATALOGUE, CATALOGUE);
    let to_do = |machine: FakeMachine, id| machine.command(&format!("check {id}"), 1, "");
    let applied = |id| Execution::succeeds().changing(&format!("check {id}"), 0);
    FakeComputer::new(ids.into_iter().fold(machine, to_do))
        .when_run("install fonts", applied("fonts"))
        .when_run_in_session("install launcher", applied("launcher"))
        .when_run_in_session("install theme", applied("theme"))
}

#[test]
fn the_plan_says_that_the_user_downloads_the_file_and_where() {
    let computer = computer();
    let plan = |options: &[&str]| {
        let arguments = [&["plan", "--add", "launcher"], options].concat();
        run_command(None, &computer, &arguments, "").1
    };
    let text = plan(&[]);
    assert!(
        text.contains(
            "   Guided step: you download its file yourself, and Pixodrome asks for it just before \
             applying. Official page: https://launcher.example/\n"
        ),
        "{text}"
    );
    let document: Value = serde_json::from_str(&plan(&["--json"])).unwrap();
    let launcher = &document["retained"][0];
    assert_eq!(launcher["guided"], true);
    assert_eq!(
        launcher["guided_step"],
        json!({
            "code": "downloaded-file",
            "page": "https://launcher.example/",
            "names": ["Launcher*.AppImage", "launcher*.appimage"],
        })
    );
}
