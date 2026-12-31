//! The choices saved for after a restart: what an interface learns of them, and the plan that
//! they give once the computer is back.

use std::fs;
use std::io::ErrorKind;
use std::time::{SystemTime, UNIX_EPOCH};

use pixodrome_application::flow::{
    Changes, LeftOut, RestartReason, RestartRequest, Resumed, SavedChoices,
};
use pixodrome_engine::{Analysis, Catalogue, ChoiceError, analyse, load_catalogue};
use serde_json::{Value, json};

use crate::fake_computer::FakeComputer;
use crate::support::{REAL_CATALOGUE, choices, computer, ids, keep_fedora, prevent_saving, saved};

/// `essential` and `fonts` come by themselves. `game` needs `store`, and cannot be with `tool`.
const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "essential"
mode = "essential"
title = "Essential"
windows = "None"
summary = "What the rest needs."
check = "check essential"
commands = "install essential"

[[modification]]
id = "store"
mode = "optional"
default = false
title = "Store"
windows = "None"
summary = "Installs a store."
check = "check store"
commands = "install store"

[[modification]]
id = "tool"
mode = "optional"
default = false
conflicts = ["game"]
title = "Tool"
windows = "None"
summary = "Installs a tool."
check = "check tool"
commands = "install tool"

[[modification]]
id = "game"
mode = "optional"
default = false
requires = ["store"]
conflicts = ["tool"]
title = "Game"
windows = "None"
summary = "Installs a game."
check = "check game"
commands = "install game"

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"
"#;

fn catalogue() -> Catalogue {
    load_catalogue(CATALOGUE).unwrap()
}

/// Only what is essential is there.
fn ready() -> FakeComputer {
    let computer = computer("GNOME");
    for check in ["check store", "check tool", "check game", "check fonts"] {
        computer.machine.change_command(check, 1, "");
    }
    computer.machine.change_command("check essential", 0, "");
    computer
}

fn analysis(computer: &FakeComputer, catalogue: &Catalogue) -> Analysis {
    let mut analysis = analyse(&computer.machine).unwrap();
    analysis.check_states(&computer.machine, catalogue);
    analysis
}

fn resume<'a>(computer: &FakeComputer, catalogue: &'a Catalogue) -> Resumed<'a> {
    let analysis = analysis(computer, catalogue);
    let saved = saved(computer).expect("nothing to resume");
    saved
        .resume(&computer.machine, catalogue, &analysis)
        .unwrap()
}

fn days_ago(days: i64) -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_secs() as i64 - days * 86_400
}

/// The file, as the versions before the flow wrote it.
fn content(saved_at: i64) -> Value {
    json!({
        "format": 1,
        "saved_at": saved_at,
        "boot_id": "an-earlier-start",
        "awaited": "restart",
        "remaining": ["tool"],
        "added": ["tool"],
        "refused": ["fonts"],
    })
}

fn write(computer: &FakeComputer, text: &str) {
    let path = computer.saved_choices();
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
}

/// The updates of the system came first, then the restart: the user has not seen the question yet.
#[test]
fn offers_again_the_update_that_only_the_user_can_give() {
    let editor = r#"
[[modification]]
id = "editor"
mode = "optional"
default = false
title = "Editor"
windows = "None"
summary = "Installs an editor."
guided = "downloaded-file"
file_page = "https://editor.example/"
file_names = ["Editor*.zip"]
check_file = "check file"
check = "check editor"
check_reports_updates = true
user_commands = "install editor"
"#;
    let catalogue = load_catalogue(&format!("{CATALOGUE}{editor}")).unwrap();
    let computer = ready();
    computer.machine.change_command("check editor", 10, "");
    let mut before = content(days_ago(1));
    before["remaining"] = json!(["editor"]);
    before["added"] = json!([]);
    write(&computer, &before.to_string());
    let resumed = resume(&computer, &catalogue);
    assert_eq!(resumed.changes.to_do, ["editor"]);
    assert_eq!(resumed.planned.offered, ["editor"]);
    assert_eq!(resumed.planned.choices, choices(&[], &["fonts"]));
}

#[test]
fn says_what_has_changed_since_the_choices_were_saved() {
    let computer = ready();
    let mut before = content(days_ago(2));
    before["remaining"] = json!(["store", "tool", "essential", "gone"]);
    before["added"] = json!(["store", "tool"]);
    before["refused"] = json!([]);
    write(&computer, &before.to_string());
    computer.machine.change_command("check store", 0, "");
    // Only root could tell, for example.
    computer.machine.change_command("check essential", 126, "");

    let catalogue = catalogue();
    let resumed = resume(&computer, &catalogue);
    assert_eq!(
        resumed.changes,
        Changes {
            done: ids(&["store"]),
            to_do: ids(&["tool"]),
            unknown: ids(&["essential"]),
            awaiting_key: ids(&[]),
            new: ids(&["fonts"]),
            gone: ids(&["gone"]),
        }
    );
    assert_eq!(resumed.left_out, []);
    let planned = resumed.planned;
    assert_eq!(planned.choices, choices(&["store", "tool"], &[]));
    assert_eq!(planned.plan.ids_to_run(), ["essential", "tool", "fonts"]);
    // Resuming is not applying: they can be resumed again.
    assert!(saved(&computer).is_some());
}

#[test]
fn resumes_after_the_restart_what_was_saved_before_it() {
    let computer = ready();
    let catalogue = catalogue();
    let given = choices(&["tool"], &["fonts"]);
    let reason = RestartReason::PreparedUpdates;
    let remaining = ids(&["tool"]);
    let machine = &computer.machine;
    let request = RestartRequest::new(machine, reason, &given, remaining);
    // The session is only opened again, or the user goes on without restarting.
    let found = saved(&computer).unwrap();
    assert_eq!(found.has_restarted, Some(false));
    assert!(!found.reminder_is_due());
    assert_eq!(resume(&computer, &catalogue).changes.to_do, ["tool"]);

    request.send(&computer).unwrap();
    let found = saved(&computer).unwrap();
    assert_eq!(found.has_restarted, Some(true));
    assert!(found.reminder_is_due());
    // What an interface with other choices says of them.
    assert_eq!(found.choices, given);
    let resumed = resume(&computer, &catalogue);
    assert_eq!(resumed.planned.choices, given);
    assert_eq!(resumed.planned.plan.ids_to_run(), ["tool"]);
}

#[test]
fn says_that_choices_are_saved_when_the_user_gives_others() {
    let computer = ready();
    assert_eq!(SavedChoices::left_unused(&computer.machine), None);

    // Even before the restart that they wait for.
    let given = choices(&["tool"], &["fonts"]);
    let reason = RestartReason::PreparedUpdates;
    let machine = &computer.machine;
    RestartRequest::new(machine, reason, &given, ids(&["tool"]));
    let unused = SavedChoices::left_unused(machine).unwrap();
    assert_eq!(unused.choices, given);
    // They can still be resumed instead.
    assert_eq!(saved(&computer), Some(unused));
}

#[test]
fn does_not_recall_the_choices_if_it_does_not_know_whether_the_computer_restarted() {
    let mut computer = ready();
    write(&computer, &content(days_ago(2)).to_string());
    let machine = std::mem::take(&mut computer.machine);
    let boot_id = "/proc/sys/kernel/random/boot_id";
    computer.machine = machine.unreadable(boot_id, ErrorKind::PermissionDenied);
    let found = saved(&computer).unwrap();
    assert_eq!(found.has_restarted, None);
    assert!(!found.reminder_is_due());
}

#[test]
fn leaves_out_each_impossible_choice_with_its_reason_and_follows_the_others() {
    let id = |id: &str| id.to_owned();
    let cases = [
        (
            choices(&["gone", "tool"], &[]),
            "gone",
            ChoiceError::Unknown { id: id("gone") },
            choices(&["tool"], &[]),
        ),
        (
            choices(&["tool"], &["fonts", "gone"]),
            "gone",
            ChoiceError::Unknown { id: id("gone") },
            choices(&["tool"], &["fonts"]),
        ),
        (
            choices(&["tool", "fonts"], &["fonts"]),
            "fonts",
            ChoiceError::AddedAndRefused { id: id("fonts") },
            choices(&["tool"], &[]),
        ),
        (
            choices(&["tool"], &["essential"]),
            "essential",
            ChoiceError::EssentialRefused {
                id: id("essential"),
            },
            choices(&["tool"], &[]),
        ),
        // What was refused stays refused.
        (
            choices(&["game"], &["store"]),
            "game",
            ChoiceError::PrerequisiteRefused {
                choice: id("game"),
                prerequisite: id("store"),
            },
            choices(&[], &["store"]),
        ),
        (
            choices(&["tool", "game"], &["fonts"]),
            "game",
            ChoiceError::Incompatible {
                choices: [id("tool"), id("game")],
                conflict: [id("tool"), id("game")],
            },
            choices(&["tool"], &["fonts"]),
        ),
    ];
    let catalogue = catalogue();
    for (before, dropped, reason, followed) in cases {
        let computer = ready();
        let mut content = content(days_ago(2));
        content["added"] = json!(before.added);
        content["refused"] = json!(before.refused);
        write(&computer, &content.to_string());
        let resumed = resume(&computer, &catalogue);
        let choices = ids(&[dropped]);
        assert_eq!(resumed.left_out, [LeftOut { choices, reason }]);
        assert_eq!(resumed.planned.choices, followed);
    }
}

#[test]
fn what_waits_for_a_key_is_neither_to_do_nor_gone() {
    let catalogue = load_catalogue(REAL_CATALOGUE).unwrap();
    let mut computer = computer("GNOME");
    let machine = std::mem::take(&mut computer.machine);
    let mut leftovers = catalogue.leftovers.iter();
    let working = leftovers.find(|l| l.id == "nvidia-rpmfusion").unwrap();
    let mut modifications = catalogue.modifications.iter();
    let key = modifications.find(|m| m.id == "secure-boot-mok").unwrap();
    // The driver that works stays until Secure Boot accepts what signs the new one.
    computer.machine = machine
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .file("/proc/cpuinfo", "flags : cx16\n")
        .secure_boot(true, None)
        .other_commands(1)
        .command(&working.check, 0, "")
        .command(key.mok_request.as_ref().unwrap(), 0, "");
    let mut before = content(days_ago(2));
    before["remaining"] = json!(["secure-boot-mok", "nvidia-driver"]);
    before["added"] = json!(["nvidia-driver", "secure-boot-mok"]);
    before["refused"] = json!([]);
    write(&computer, &before.to_string());

    let changes = resume(&computer, &catalogue).changes;
    // The list of shim cannot be read: only root can tell whether it has the key.
    assert_eq!(changes.unknown, ["secure-boot-mok"]);
    assert_eq!(changes.to_do, [""; 0]);
    assert_eq!(changes.awaiting_key, ["nvidia-driver"]);
    assert_eq!(changes.gone, [""; 0]);
}

#[test]
fn a_resumed_plan_has_the_default_kernel_that_the_user_chose() {
    const FEDORA: &str = "kernel-fedora-default";
    const CACHYOS: &str = "kernel-cachyos-default";
    let catalogue = load_catalogue(REAL_CATALOGUE).unwrap();
    for (added, followed) in [
        (&[][..], &[FEDORA][..]),
        (&[FEDORA], &[FEDORA]),
        (&[CACHYOS], &[CACHYOS]),
    ] {
        let mut computer = computer("KDE");
        let machine = std::mem::take(&mut computer.machine);
        computer.machine = machine.secure_boot(false, None).other_commands(1);
        keep_fedora(&computer);
        let mut before = content(days_ago(2));
        before["added"] = json!(added);
        before["refused"] = json!([]);
        write(&computer, &before.to_string());
        let resumed = resume(&computer, &catalogue);
        assert_eq!(resumed.planned.choices, choices(followed, &[]));
        assert_eq!(resumed.left_out, []);
    }
}

#[test]
fn forgets_the_choices_after_thirty_days() {
    let computer = ready();
    write(&computer, &content(days_ago(29)).to_string());
    assert!(saved(&computer).is_some());
    write(&computer, &content(days_ago(31)).to_string());
    assert_eq!(saved(&computer), None);
    assert!(!computer.saved_choices().exists());
}

#[test]
fn ignores_an_unreadable_file_without_removing_it() {
    let computer = ready();
    assert_eq!(saved(&computer), None);
    let mut newer = content(days_ago(2));
    newer["format"] = json!(2);
    for text in ["", "{", &newer.to_string()] {
        write(&computer, text);
        assert_eq!(saved(&computer), None, "{text}");
        assert_eq!(fs::read_to_string(computer.saved_choices()).unwrap(), text);
    }
}

#[test]
fn forgets_the_choices_on_request() {
    let forget = |computer: &FakeComputer| SavedChoices::forget(&computer.machine);
    let computer = ready();
    assert!(!forget(&computer).unwrap());
    write(&computer, &content(days_ago(2)).to_string());
    assert!(forget(&computer).unwrap());
    assert_eq!(saved(&computer), None);
    // Even unusable, they were there.
    write(&computer, "{");
    assert!(forget(&computer).unwrap());
    assert!(!computer.saved_choices().exists());

    prevent_saving(&computer);
    assert!(forget(&computer).is_err());
}
