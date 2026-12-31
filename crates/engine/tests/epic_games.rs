//! The launcher of Epic Games in the real catalogue: what the plan and the uninstallation say of
//! it. `tests/epic-games.sh` tries its script.

mod fake_machine;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Catalogue, Choices, ExcludedReason, FileRefusal, GuidedStep, LeftInPlaceReason,
    LeftoverOutcome, Objection, Plan, State, Warning, analyse, compute_plan, load_catalogue,
    uninstall_notices, uninstall_objections, user_data,
};

const LAUNCHER: &str = "epic-games";
const FLATHUB: &str = "epic-games-flathub";

const INSTALLED: &str = "/usr/libexec/pixodrome/pixodrome-epic-games installed";
const KEPT: &str = "/usr/libexec/pixodrome/pixodrome-epic-games kept";
const OPEN: &str = "/usr/libexec/pixodrome/pixodrome-epic-games open";

/// What the uninstallation erases.
const ERASED: &str = "'~/.local/share/pixodrome/epic-games' \
                      '~/.local/share/applications/pixodrome-epic-games.desktop'";

/// The command that says which of these are there.
fn places(quoted: &str) -> String {
    format!("/usr/libexec/pixodrome/pixodrome-user-data places {quoted}")
}

/// What finds the one of Flathub.
const LISTED: &str = "command -v flatpak || exit 1\n\
                      applications=\"$(flatpak list --app --columns=application)\" || exit 126\n\
                      grep -qxF com.epicgames.launcher <<< \"$applications\"";

fn catalogue() -> Catalogue {
    load_catalogue(include_str!("../../../modifications.toml")).unwrap()
}

/// Nothing of it is there.
fn machine(desktop: &str) -> FakeMachine {
    FakeMachine::fedora("45", desktop).other_commands(1)
}

fn plan<'a>(catalogue: &'a Catalogue, machine: &FakeMachine, added: &[&str]) -> Plan<'a> {
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, catalogue);
    let choices = Choices {
        added: added.iter().map(|id| id.to_string()).collect(),
        refused: Vec::new(),
    };
    compute_plan(catalogue, &analysis, &choices).unwrap()
}

/// Its state if it is retained, and whether it is there without being complete.
fn retained(plan: &Plan) -> Option<(State, bool)> {
    let mut retained = plan.retained.iter();
    let found = retained.find(|r| r.modification.id == LAUNCHER)?;
    Some((found.state.clone(), found.is_incomplete))
}

#[test]
fn it_only_comes_once_the_user_asks_for_it_and_never_needs_root() {
    let catalogue = catalogue();
    for desktop in ["GNOME", "KDE"] {
        let machine = machine(desktop);
        assert_eq!(retained(&plan(&catalogue, &machine, &[])), None);
        let asked = plan(&catalogue, &machine, &[LAUNCHER]);
        assert_eq!(retained(&asked), Some((State::ToDo, false)));
        let step = catalogue.step(LAUNCHER).unwrap();
        assert!(!step.needs_root());
        assert!(!catalogue.uninstall_step(LAUNCHER).unwrap().needs_root());
    }
}

/// The script alone knows it: no version is in the catalogue.
#[test]
fn a_missing_menu_entry_is_repaired_without_the_file() {
    let catalogue = catalogue();
    for (installed, kept, state) in [
        (0, 0, (State::Done, false)),
        (1, 0, (State::ToDo, true)),
        (1, 1, (State::ToDo, false)),
    ] {
        let machine = machine("GNOME")
            .command(INSTALLED, installed, "")
            .command(KEPT, kept, "");
        let plan = plan(&catalogue, &machine, &[LAUNCHER]);
        assert_eq!(retained(&plan), Some(state));
    }
}

#[test]
fn the_one_of_flathub_stays_and_is_told_before_a_second_one_comes() {
    let catalogue = catalogue();
    let with_flathub = || machine("KDE").command(LISTED, 0, "");
    let outcome = |plan: &Plan| {
        let mut leftovers = plan.leftovers.iter();
        let planned = leftovers.find(|planned| planned.leftover.id == FLATHUB);
        planned.map(|planned| planned.outcome.clone())
    };
    let stays = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::OnlyReported);

    let not_asked = plan(&catalogue, &with_flathub(), &[]);
    assert_eq!(outcome(&not_asked), Some(stays.clone()));
    let mut excluded = not_asked.excluded.iter();
    let launcher = excluded.find(|e| e.modification.id == LAUNCHER).unwrap();
    assert_eq!(launcher.reason, ExcludedReason::NotSelected);
    let leftovers = vec![FLATHUB.to_owned()];
    assert_eq!(
        launcher.other_reasons,
        [ExcludedReason::LeftoverIncompatible { leftovers }]
    );

    let asked = plan(&catalogue, &with_flathub(), &[LAUNCHER]);
    assert_eq!(outcome(&asked), Some(stays.clone()));
    assert_eq!(retained(&asked), Some((State::ToDo, false)));
    let told = Warning::LeftoverIncompatible {
        leftover: FLATHUB.into(),
        with: vec![LAUNCHER.into()],
    };
    assert!(asked.warnings.contains(&told), "{:?}", asked.warnings);

    // The user has both, and knows it: nothing more is said each time.
    let both = with_flathub().command(INSTALLED, 0, "");
    let both = plan(&catalogue, &both, &[]);
    assert_eq!(outcome(&both), Some(stays));
    let is_about_it = |warning: &&Warning| format!("{warning:?}").contains(LAUNCHER);
    assert_eq!(both.warnings.iter().find(is_about_it), None);
    assert_eq!(outcome(&plan(&catalogue, &machine("KDE"), &[])), None);
}

/// The user sees it in the menu.
#[test]
fn an_uninstallation_says_how_the_one_of_flathub_leaves() {
    let catalogue = catalogue();
    let machine = machine("GNOME")
        .command(&places(ERASED), 0, "")
        .command(LISTED, 0, "");
    let run = |script: &str, limit| pixodrome_engine::Machine::run(&machine, script, limit);
    let another = Objection::AnotherForm {
        id: LAUNCHER.into(),
        leftover: FLATHUB.into(),
        title: "Epic Games Launcher from Flathub".into(),
        removed_with: "flatpak uninstall com.epicgames.launcher".into(),
        replaceable: false,
    };
    let objections = uninstall_objections(&[LAUNCHER], &catalogue, &run);
    assert_eq!(objections, [another]);
}

/// The path of the file is given to the script as it is, whatever it holds.
#[test]
fn a_wrong_file_is_refused_with_its_reason() {
    let catalogue = catalogue();
    let mut modifications = catalogue.modifications.iter();
    let launcher = modifications.find(|m| m.id == LAUNCHER).unwrap();
    let Some(GuidedStep::DownloadedFile(file)) = &launcher.guided else {
        panic!("{:?}", launcher.guided);
    };
    assert_eq!(file.page, "https://launcher.epicgames.com/");
    let judge = "/usr/libexec/pixodrome/pixodrome-downloaded-file judge '/home/alice/a file'";
    let check = "export DOWNLOADED_FILE='/home/alice/a file'\n\
                 /usr/libexec/pixodrome/pixodrome-epic-games judge \"$DOWNLOADED_FILE\"";
    let machine = machine("GNOME").command(judge, 0, "").command(check, 1, "");
    machine.print_also(check, "it is not an AppImage\n");
    assert_eq!(
        file.judge("/home/alice/a file", &machine),
        Err(FileRefusal::Wrong {
            why: Some("it is not an AppImage".into())
        })
    );
}

#[test]
fn it_leaves_once_closed_and_its_games_stay() {
    let catalogue = catalogue();
    let there = |installed, kept, open| {
        let machine = machine("GNOME")
            .command(INSTALLED, installed, "")
            .command(KEPT, kept, "")
            .command(OPEN, open, "")
            .other_commands(0)
            .command(LISTED, 1, "");
        let run = |script: &str, limit| pixodrome_engine::Machine::run(&machine, script, limit);
        uninstall_objections(&[LAUNCHER], &catalogue, &run)
    };
    let id = || LAUNCHER.to_owned();
    assert_eq!(there(0, 0, 1), []);
    assert_eq!(there(1, 0, 1), []);
    assert_eq!(there(0, 0, 0), [Objection::SoftwareOpen { id: id() }]);
    assert_eq!(there(1, 1, 1), [Objection::NotInstalled { id: id() }]);
    // The file was cut or deleted, and its entry in the menu is still there.
    let entry = "/home/alice/.local/share/applications/pixodrome-epic-games.desktop";
    let cut = machine("GNOME")
        .command(OPEN, 1, "")
        .other_commands(0)
        .command(INSTALLED, 1, "")
        .command(KEPT, 1, "")
        .command(LISTED, 0, "")
        .printing_command(&places(ERASED), &format!("{entry}\0{entry}\0"));
    let run = |script: &str, limit| pixodrome_engine::Machine::run(&cut, script, limit);
    assert_eq!(uninstall_objections(&[LAUNCHER], &catalogue, &run), []);

    // The folder of the launcher would be erased, and a game was put in it.
    let folder = "/home/alice/.local/share/pixodrome/epic-games";
    let game = format!("{folder}/game");
    let machine = machine("GNOME")
        .command(INSTALLED, 0, "")
        .other_commands(0)
        .command(OPEN, 1, "")
        .printing_command(&places(ERASED), &format!("{folder}\0{folder}\0"))
        .printing_command(&places("'~/Games'"), &format!("{game}\0{game}\0"));
    let run = |script: &str, limit| pixodrome_engine::Machine::run(&machine, script, limit);
    assert_eq!(
        uninstall_objections(&[LAUNCHER], &catalogue, &run),
        [Objection::WouldEraseData {
            id: id(),
            path: game
        }]
    );
}

#[test]
fn the_uninstallation_says_what_becomes_of_the_shortcuts_and_of_easy_anti_cheat() {
    let catalogue = catalogue();
    let mut modifications = catalogue.modifications.iter();
    let launcher = modifications.find(|m| m.id == LAUNCHER).unwrap();
    let uninstall = launcher.uninstall.as_ref().unwrap();
    let services = "systemctl list-unit-files --no-legend '[Ee]asy[Aa]nti[Cc]heat*' | grep -q .";
    for (found, count) in [(0, 2), (1, 1)] {
        let machine = machine("GNOME").command(services, found, "");
        let notices = uninstall_notices(uninstall, &machine);
        assert_eq!(notices.len(), count, "{notices:?}");
        assert!(notices[0].contains("shortcuts"), "{notices:?}");
        let anti_cheat = notices.iter().any(|n| n.contains("Easy Anti-Cheat"));
        assert_eq!(anti_cheat, found == 0, "{notices:?}");
    }

    // The settings of the launcher, with what its Windows games keep.
    let place = "/home/alice/.local/share/com.epicgames.eglv2";
    let script = "/usr/libexec/pixodrome/pixodrome-user-data";
    let machine = machine("GNOME")
        .other_commands(0)
        .printing_command(
            &format!("{script} places '~/.local/share/com.epicgames.eglv2'"),
            &format!("{place}\0{place}\0"),
        )
        .printing_command(&format!("{script} size '{place}'"), "1024\n");
    let data = user_data(uninstall, &machine);
    assert_eq!(data.len(), 1, "{data:?}");
    assert!(data[0].holds.contains("saves"), "{data:?}");
    assert_eq!(data[0].bytes, Some(1024));
}
