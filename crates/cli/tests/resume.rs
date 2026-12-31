//! The choices kept for after a restart: when they are offered, what `apply --resume`
//! does with them, and when they are forgotten. On a simulated computer, whose state
//! directory is a real one.

mod harness;

use std::fs;
use std::os::unix::fs::{PermissionsExt, symlink};
use std::time::{SystemTime, UNIX_EPOCH};

use harness::fake_computer::fake_machine::FakeMachine;
use harness::fake_computer::{Execution, FakeComputer};
use harness::run_command;
use pixodrome_application::session::Restart;
use pixodrome_cli::Exit;
use pixodrome_engine::INSTALLED_CATALOGUE;
use serde_json::{Value, json};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "key"
mode = "optional"
default = false
title = "Key"
windows = "None"
summary = "Requests a key."
check = "check key"
check_pending = "check request"
takes_effect = "restart"
commands = "request key"

[[modification]]
id = "tool"
mode = "optional"
default = false
category = "software"
title = "Tool"
windows = "None"
summary = "Installs a tool."
check = "check tool"
commands = "install tool"
uninstall_summary = "Removes the tool."
uninstall_commands = "remove tool"

[[modification]]
id = "kernel"
mode = "auto"
title = "Kernel"
windows = "None"
summary = "Installs a kernel."
check = "check kernel"
takes_effect = "restart"
commands = "install kernel"

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"
"#;

fn computer() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, CATALOGUE)
        .command("check key", 1, "")
        .command("check request", 1, "")
        .command("check tool", 1, "")
        .command("check kernel", 1, "")
        .command("check fonts", 1, "");
    let applied = |check| Execution::succeeds().changing(check, 0);
    FakeComputer::new(machine)
        .when_run("request key", applied("check request"))
        .when_run("install tool", applied("check tool"))
        .when_run("install kernel", applied("check kernel"))
        .when_run("install fonts", applied("check fonts"))
}

fn apply(computer: &FakeComputer, options: &[&str], answers: &str) -> (Exit, String, String) {
    harness::run_apply(None, computer, options, answers)
}

fn reminder(computer: &FakeComputer) -> String {
    let (exit, output, errors) = run_command(None, computer, &["reminder"], "");
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    output
}

/// What is saved, as in the file.
fn saved(computer: &FakeComputer) -> Option<Value> {
    let text = fs::read_to_string(computer.saved_choices()).ok()?;
    Some(serde_json::from_str(&text).unwrap())
}

fn days_ago(days: i64) -> i64 {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    now.as_secs() as i64 - days * 86_400
}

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

const SAVED: &str = "Your choices are saved for 30 days. To resume them after the restart: \
                     pixodrome-cli apply --resume. To forget them: pixodrome-cli apply --forget.";
const REMINDER: &str =
    "Pixodrome can continue: pixodrome-cli apply --resume (or --forget to give up)\n";
const WITH_KEY: [&str; 5] = ["--add", "key", "--refuse", "fonts", "--yes"];

#[test]
fn keeps_the_choices_before_the_restart_whatever_the_answer() {
    for (answers, restarts) in [
        ("y\n", &[Restart::Normal][..]),
        ("n\n", &[]),
        // Nobody answers, or the terminal is closed.
        ("", &[]),
    ] {
        let computer = computer();
        let (exit, output, _) = apply(&computer, &WITH_KEY, answers);
        assert_eq!(exit, Exit::Success);
        let told = output.find(SAVED).expect("not told");
        assert!(told < output.find("Restart now?").unwrap(), "{output}");
        assert!(output.contains("still to do or to confirm: key.\n"));
        assert!(saved(&computer).is_some(), "{answers:?}");
        assert_eq!(computer.restarts(), restarts, "{answers:?}");
    }
}

#[test]
fn newer_choices_take_the_place_of_the_earlier_ones() {
    let computer = computer();
    write(&computer, &content(days_ago(2)).to_string());
    apply(&computer, &WITH_KEY, "");
    let found = saved(&computer).unwrap();
    assert_eq!(found["added"], json!(["key"]));
    assert_eq!(found["refused"], json!(["fonts"]));
}

#[test]
fn keeps_only_identifiers_for_the_user_alone() {
    let computer = computer();
    apply(&computer, &WITH_KEY, "n\n");
    let mut found = saved(&computer).unwrap();
    let saved_at = found.as_object_mut().unwrap().remove("saved_at").unwrap();
    assert!((days_ago(0) - saved_at.as_i64().unwrap()).abs() < 60);
    assert_eq!(
        found,
        json!({
            "format": 1,
            "boot_id": "the-first-start",
            "awaited": "restart",
            "remaining": ["key"],
            "added": ["key"],
            "refused": ["fonts"],
        })
    );
    let mode = fs::metadata(computer.saved_choices()).unwrap();
    assert_eq!(mode.permissions().mode() & 0o777, 0o600);
}

#[test]
fn keeps_nothing_after_a_success_that_only_needs_the_restart() {
    let computer = computer();
    let (_, output, _) = apply(&computer, &["--yes"], "y\n");
    assert!(!output.contains(SAVED), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
    assert_eq!(saved(&computer), None);
}

#[test]
fn a_failure_is_worth_resuming() {
    let computer = computer().when_run("install tool", Execution::fails(1));
    let (exit, output, _) = apply(&computer, &["--add", "tool", "--yes"], "y\n");
    assert_eq!(exit, Exit::Incomplete);
    assert!(output.contains("still to do or to confirm: tool.\n"));
    assert_eq!(saved(&computer).unwrap()["added"], json!(["tool"]));
}

#[test]
fn says_when_the_choices_cannot_be_kept_and_still_restarts() {
    let computer = computer();
    fs::create_dir_all(computer.saved_choices()).unwrap();
    let (_, output, _) = apply(&computer, &WITH_KEY, "y\n");
    assert!(output.contains("Your choices cannot be saved"), "{output}");
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn resumes_from_the_reminder_to_the_end() {
    let failing = Execution::succeeds()
        .changing("check tool", 0)
        .failing_first(1, "no network");
    let computer = computer().when_run("install tool", failing);
    let options = [
        "--add", "key", "--add", "tool", "--refuse", "fonts", "--yes",
    ];
    apply(&computer, &options, "n\n");
    // Only once the computer has restarted.
    assert_eq!(reminder(&computer), "");
    computer.start_again();
    assert_eq!(reminder(&computer), REMINDER);

    // Meanwhile, the key was accepted, and something undid the kernel.
    computer.machine.change_command("check key", 0, "");
    computer.machine.change_command("check kernel", 1, "");
    let before = computer.executed().len();
    let (exit, output, _) = apply(&computer, &["--resume"], "n\n");
    assert_eq!(exit, Exit::NothingApplied);
    let (changes, plan) = output.split_once("Pixodrome plan for Fedora").unwrap();
    let date = "Resuming your choices of ";
    assert!(changes.starts_with(date), "{changes}");
    assert_eq!(
        changes.split_once('\n').unwrap().1,
        "Added: key, tool. Refused: fonts.\n\
         They stay saved until they are applied. To forget them: pixodrome-cli apply --forget\n\n\
         What has changed since:\n\
         - The computer has restarted.\n\
         - Done now: key.\n\
         - Still to do: tool.\n\
         - Also in this plan now: kernel.\n\n"
    );
    assert!(plan.contains("Apply 2 changes to this computer? [y/N]"));
    assert_eq!(computer.executed().len(), before);
    // The user declined: nothing is lost.
    assert_eq!(reminder(&computer), REMINDER);

    let (exit, output, _) = apply(&computer, &["--resume"], "y\ny\n");
    assert_eq!(exit, Exit::Success);
    assert_eq!(
        computer.executed()[before..],
        ["install tool", "install kernel"]
    );
    assert!(!output.contains(SAVED));
    assert_eq!(computer.restarts(), [Restart::Normal]);
    assert_eq!(reminder(&computer), "");
    assert_eq!(saved(&computer), None);
}

#[test]
fn does_not_say_that_the_unknown_is_still_to_do() {
    let computer = computer();
    write(&computer, &content(days_ago(2)).to_string());
    computer.machine.change_command("check tool", 126, "");
    let (_, output, _) = apply(&computer, &["--resume"], "n\n");
    assert!(output.contains("- Not known to be done: tool.\n"));
    assert!(!output.contains("Still to do"), "{output}");
}

#[test]
fn a_resumed_application_that_fails_can_be_resumed_again() {
    let computer = computer().when_run("install tool", Execution::fails(1));
    write(&computer, &content(days_ago(2)).to_string());
    computer.machine.change_command("check kernel", 0, "");
    // No restart is proposed, so nothing is offered.
    let (exit, output, _) = apply(&computer, &["--resume"], "y\n");
    assert_eq!(exit, Exit::Incomplete);
    assert!(!output.contains(SAVED));
    assert_eq!(reminder(&computer), REMINDER);
}

#[test]
fn forgets_what_has_nothing_left_to_do() {
    let computer = computer();
    write(&computer, &content(days_ago(2)).to_string());
    for check in ["check tool", "check kernel"] {
        computer.machine.change_command(check, 0, "");
    }
    let (exit, output, _) = apply(&computer, &["--resume"], "");
    assert_eq!(exit, Exit::Success);
    assert!(output.contains("- Done now: tool.\n"), "{output}");
    assert!(output.contains("Nothing to apply."));
    assert_eq!(saved(&computer), None);
}

#[test]
fn leaves_out_the_choices_that_are_no_longer_valid() {
    let computer = computer();
    let mut choices = content(days_ago(2));
    choices["added"] = json!(["gone", "tool", "fonts"]);
    choices["refused"] = json!(["fonts", "gone-too"]);
    choices["remaining"] = json!(["gone", "tool"]);
    write(&computer, &choices.to_string());
    let (exit, output, _) = apply(&computer, &["--resume"], "y\nn\n");
    assert_eq!(exit, Exit::Success);
    for expected in [
        "- Left out: the catalogue has no modification \"gone\".\n",
        "- Left out: the catalogue has no modification \"gone-too\".\n",
        "- Left out: fonts is both added and refused.\n",
        "- No longer in this plan: gone.\n",
    ] {
        assert!(output.contains(expected), "{expected} in {output}");
    }
    let done = ["install tool", "install kernel", "install fonts"];
    assert_eq!(computer.executed(), done);
}

#[test]
fn says_that_nothing_has_changed_before_the_restart() {
    let computer = computer().when_run("install tool", Execution::fails(1));
    apply(&computer, &["--add", "tool", "--yes"], "n\n");
    let (_, output, _) = apply(&computer, &["--resume"], "n\n");
    let expected = "What has changed since:\n\
                    - The computer has not restarted yet.\n\
                    - Still to do: tool.\n\n";
    assert!(output.contains(expected), "{output}");
}

#[test]
fn ignores_a_file_that_it_did_not_write() {
    let valid = content(days_ago(29));
    let with = |name: &str, value: Value| {
        let mut content = valid.clone();
        content[name] = value;
        content.to_string()
    };
    let files = [
        String::new(),
        "{".into(),
        "[]".into(),
        valid.to_string().replace("\"tool\"", "\"tool"),
        with("format", json!(2)),
        with("commands", json!("rm -rf /")),
        with("awaited", json!("something")),
        with("added", json!(["\u{1b}[2J"])),
        with("added", json!(["tool; reboot"])),
        with("remaining", json!([""])),
        with("saved_at", json!(-1)),
        with("saved_at", json!(days_ago(-3))),
        with("saved_at", json!(u64::MAX)),
        " ".repeat(70_000) + &valid.to_string(),
    ];
    let computer = computer();
    let ignored = |what: &str| {
        assert_eq!(reminder(&computer), "", "{what}");
        let (exit, output, errors) = apply(&computer, &["--resume"], "y\ny\n");
        assert_eq!(
            (exit, output.as_str()),
            (Exit::NothingApplied, ""),
            "{what}"
        );
        assert!(errors.starts_with("There is nothing to resume"), "{errors}");
        assert_eq!(computer.executed(), [""; 0]);
    };
    ignored("no file");
    for text in &files {
        write(&computer, text);
        ignored(text);
        assert_eq!(&fs::read_to_string(computer.saved_choices()).unwrap(), text);
    }
    let path = computer.saved_choices();
    let elsewhere = path.with_file_name("elsewhere.json");
    fs::write(&elsewhere, valid.to_string()).unwrap();
    fs::remove_file(&path).unwrap();
    symlink(&elsewhere, &path).unwrap();
    ignored("a link");
    fs::remove_file(&path).unwrap();
    fs::create_dir(&path).unwrap();
    ignored("a directory");
    fs::remove_dir(&path).unwrap();
    write(&computer, &valid.to_string());
    assert_eq!(reminder(&computer), REMINDER);
}

#[test]
fn forgets_the_choices_after_thirty_days() {
    let computer = computer();
    write(&computer, &content(days_ago(31)).to_string());
    assert_eq!(reminder(&computer), "");
    assert!(!computer.saved_choices().exists());
}

#[test]
fn gives_up_on_request() {
    let computer = computer();
    write(&computer, &content(days_ago(2)).to_string());
    let (exit, output, _) = apply(&computer, &["--forget"], "");
    assert_eq!(exit, Exit::Success);
    assert_eq!(
        output,
        "Your saved choices are forgotten. Nothing else was changed.\n"
    );
    assert_eq!(reminder(&computer), "");
    let (exit, output, _) = apply(&computer, &["--forget"], "");
    assert_eq!(exit, Exit::Success);
    assert_eq!(
        output,
        "There were no saved choices. Nothing was changed.\n"
    );
}

#[test]
fn another_application_says_that_choices_are_saved() {
    let computer = computer();
    write(&computer, &content(days_ago(2)).to_string());
    let note = "This command does not use them: pixodrome-cli apply --resume does.";
    let (_, output, _) = apply(&computer, &[], "n\n");
    assert!(output.contains(note), "{output}");
    assert_eq!(reminder(&computer), REMINDER);
    // It leaves what they wait for.
    apply(&computer, &["--yes"], "n\n");
    assert_eq!(reminder(&computer), REMINDER);
    // Then it does it: they have served.
    let (_, output, _) = apply(&computer, &["--add", "tool", "--yes"], "n\n");
    assert!(output.contains(note), "{output}");
    assert_eq!(reminder(&computer), "");
    let (_, output, _) = apply(&computer, &[], "n\n");
    assert!(!output.contains(note), "{output}");
}

#[test]
fn refuses_options_that_contradict_each_other() {
    for options in [
        &["--resume", "--yes"][..],
        &["--yes", "--resume"],
        &["--resume", "--add", "tool"],
        &["--refuse", "tool", "--resume"],
        &["--resume", "--forget"],
        &["--forget", "--yes"],
        &["--forget", "--add", "tool"],
    ] {
        let computer = computer();
        write(&computer, &content(days_ago(2)).to_string());
        let (exit, _, errors) = apply(&computer, options, "y\n");
        assert_eq!(exit, Exit::WrongUsage, "{options:?}");
        assert!(errors.contains("goes alone"), "{errors}");
        assert_eq!(computer.executed(), [""; 0]);
        assert_eq!(reminder(&computer), REMINDER);
    }
}
