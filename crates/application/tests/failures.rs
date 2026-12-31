//! What a failure stops and what it does not, on simulated machines, from the
//! list that the interface sends to the report that it receives.

mod fake_computer;

use fake_computer::fake_machine::FakeMachine;
use fake_computer::{Execution, FakeComputer};
use pixodrome_application::session::{self, Ending};
use pixodrome_application::{Outcome, Report};
use pixodrome_engine::INSTALLED_CATALOGUE;

/// A modification with these other fields. Its commands are `apply ID`, and its
/// check `check ID`.
fn modification(id: &str, mode: &str, fields: &str) -> String {
    format!(
        r#"
[[modification]]
id = "{id}"
mode = "{mode}"
title = "Title"
windows = "None"
summary = "Changes something."
check = "check {id}"
commands = "apply {id}"
{fields}
"#
    )
}

/// The commands of each one succeed, unless the test says otherwise.
fn computer(modifications: &[(&str, &str, &str)]) -> FakeComputer {
    computer_with_roles(modifications, &[])
}

fn computer_with_roles(
    modifications: &[(&str, &str, &str)],
    roles: &[(&str, &str)],
) -> FakeComputer {
    let mut catalogue = String::from("format = 1\n");
    for (id, mode, fields) in modifications {
        catalogue += &modification(id, mode, fields);
    }
    catalogue += r#"
[[leftover]]
id = "old-tool"
title = "Old Tool"
explanation = "An old tool."
check = "check old-tool"
action = "remove"
summary = "Removes the old tool."
commands = "apply old-tool"

[[leftover]]
id = "older-tool"
title = "Older Tool"
explanation = "An older tool."
check = "check older-tool"
action = "remove"
summary = "Removes the older tool."
commands = "apply older-tool"
"#;
    let machine = FakeMachine::fedora("45", "GNOME").secure_boot(true, None);
    let machine = match roles {
        [] => machine.file(INSTALLED_CATALOGUE, &catalogue),
        roles => machine.with_roles(&catalogue, roles),
    };
    let machine = machine
        .command("check old-tool", 0, "")
        .command("check older-tool", 0, "")
        .command("check already-there", 0, "");
    let mut computer = FakeComputer::new(machine);
    for id in ["old-tool", "older-tool"] {
        let removed = Execution::succeeds().changing(&format!("check {id}"), 1);
        computer = computer.when_run(&format!("apply {id}"), removed);
    }
    for (id, _, _) in modifications {
        let applied = Execution::succeeds().changing(&format!("check {id}"), 0);
        computer = computer.when_run(&format!("apply {id}"), applied);
    }
    computer
}

fn apply(computer: &FakeComputer, ids: &[&str]) -> Report {
    match session::apply(computer, ids, None, &computer.in_session(&[]), &mut |_| ()) {
        Ending::Finished(report) => report,
        other => panic!("no report: {other:?}"),
    }
}

/// Each step in a few words: its code, then the failures that made it skipped.
fn summary(report: &Report) -> Vec<String> {
    let steps = report.steps.iter().map(|step| {
        let id = &step.id;
        match &step.outcome {
            Outcome::Applied => format!("{id}: applied"),
            Outcome::PartsMissing { .. } => format!("{id}: parts-missing"),
            Outcome::ExtensionsOff => format!("{id}: extensions-off"),
            Outcome::Unconfirmed { .. } => format!("{id}: unconfirmed"),
            Outcome::SessionPending => format!("{id}: session-pending"),
            Outcome::Failed { .. } => format!("{id}: failed"),
            Outcome::Skipped { failed } => format!("{id}: skipped, {}", failed.join(" ")),
            Outcome::FileNotGiven => format!("{id}: file-not-given"),
            Outcome::LicenseNotAccepted => format!("{id}: license-not-accepted"),
            Outcome::LicenseNotShown { .. } => format!("{id}: license-not-shown"),
            Outcome::NotNeeded { left_out } => format!("{id}: not-needed, {}", left_out.join(" ")),
            Outcome::NotStarted => format!("{id}: not-started"),
            Outcome::AlreadyDone => format!("{id}: already-done"),
            Outcome::AwaitingRestart => format!("{id}: awaiting-restart"),
            Outcome::Uninstalled => format!("{id}: uninstalled"),
            Outcome::Other(unknown) => format!("{id}: {}", unknown.code),
        }
    });
    steps.collect()
}

#[test]
fn a_failure_only_skips_what_depends_on_it() {
    let computer = computer(&[
        ("driver", "auto", ""),
        ("fonts", "auto", ""),
        ("compute", "auto", r#"requires = ["fonts", "driver"]"#),
        ("compute-tool", "auto", r#"requires = ["compute"]"#),
        ("game", "auto", r#"requires = ["fonts"]"#),
    ])
    .when_run("apply driver", Execution::fails(1));

    let report = apply(
        &computer,
        &[
            "driver",
            "fonts",
            "compute",
            "compute-tool",
            "game",
            "old-tool",
        ],
    );

    // The one to blame is the failure itself, even through another one.
    assert_eq!(
        summary(&report),
        [
            "driver: failed",
            "fonts: applied",
            "compute: skipped, driver",
            "compute-tool: skipped, driver",
            "game: applied",
            "old-tool: applied",
        ]
    );
    assert_eq!(
        computer.executed(),
        [
            "apply driver",
            "apply fonts",
            "apply game",
            "apply old-tool"
        ]
    );
    assert!(!report.is_complete());
}

#[test]
fn a_failed_essential_modification_ends_the_application() {
    let computer = computer(&[
        ("repository", "essential", ""),
        ("driver", "auto", r#"requires = ["repository"]"#),
        ("fonts", "auto", ""),
    ])
    .when_run("apply repository", Execution::fails(1));

    let report = apply(&computer, &["repository", "driver", "fonts", "old-tool"]);

    assert_eq!(
        summary(&report),
        [
            "repository: failed",
            "driver: not-started",
            "fonts: not-started",
            "old-tool: not-started",
        ]
    );
    assert_eq!(computer.executed(), ["apply repository"]);
}

const KERNELS: &str = r#"requires_any = ["fast", "compatible", "long-term"]"#;

/// Three alternatives, and what needs one of them.
fn kernels() -> FakeComputer {
    computer(&[
        ("fast", "auto", ""),
        ("compatible", "auto", ""),
        ("long-term", "auto", "check_reports_updates = true"),
        ("kernel-settings", "auto", KERNELS),
    ])
}

#[test]
fn one_of_the_alternatives_is_enough() {
    let computer = kernels().when_run("apply fast", Execution::fails(1));

    let report = apply(&computer, &["fast", "compatible", "kernel-settings"]);

    let expected = [
        "fast: failed",
        "compatible: applied",
        "kernel-settings: applied",
    ];
    assert_eq!(summary(&report), expected);
}

#[test]
fn an_alternative_already_on_the_machine_is_enough() {
    // The code of the check of the one that is not in the list: applied, with an
    // update, and applied without knowing whether there is one.
    for code in [0, 10, 11] {
        let mut computer = kernels().when_run("apply fast", Execution::fails(1));
        computer.machine = std::mem::take(&mut computer.machine)
            .command("check compatible", 1, "")
            .command("check long-term", code, "");

        let report = apply(&computer, &["fast", "kernel-settings"]);

        let expected = ["fast: failed", "kernel-settings: applied"];
        assert_eq!(summary(&report), expected, "{code}");
    }
}

#[test]
fn without_any_alternative_what_needs_one_is_skipped() {
    // An alternative without an answer does not count: 126, the check did not run.
    for code in [1, 126] {
        let mut computer = kernels()
            .when_run("apply fast", Execution::fails(1))
            .when_run("apply compatible", Execution::is_killed());
        computer.machine =
            std::mem::take(&mut computer.machine).command("check long-term", code, "");

        let report = apply(&computer, &["fast", "compatible", "kernel-settings"]);

        let expected = [
            "fast: failed",
            "compatible: failed",
            "kernel-settings: skipped, fast compatible",
        ];
        assert_eq!(summary(&report), expected, "{code}");
    }
}

#[test]
fn a_failed_key_for_secure_boot_skips_the_driver_that_needs_it() {
    let entries = [("key", "auto", ""), ("driver", "auto", "")];
    let roles = [
        ("key", "enrol-universal-blue-key"),
        ("driver", "protected-driver"),
    ];
    let mut computer =
        computer_with_roles(&entries, &roles).when_run("apply key", Execution::fails(1));
    computer.machine = std::mem::take(&mut computer.machine)
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .command("check key", 1, "")
        .command("check driver", 1, "");

    let report = apply(&computer, &["key", "driver"]);
    let expected = ["key: failed", "driver: skipped, key"];
    assert_eq!(summary(&report), expected);

    // Without a key in the list, the machine already has one.
    computer.machine = std::mem::take(&mut computer.machine).command("check key", 0, "");
    let report = apply(&computer, &["driver"]);
    assert_eq!(summary(&report), ["driver: applied"]);
}

/// The key that signs the driver in place would go, without the driver that does not need it.
#[test]
fn a_failed_nvidia_driver_skips_what_needs_it_with_such_a_card() {
    let removal = "requires = [\"fedora\"]\nrequires_if_nvidia = [\"signed\", \"signed-580xx\"]";
    let mut computer = computer(&[
        ("signed", "auto", ""),
        ("signed-580xx", "auto", ""),
        ("fedora", "auto", ""),
        ("removal", "auto", removal),
    ])
    .when_run("apply signed", Execution::fails(1));
    computer.machine = std::mem::take(&mut computer.machine).command("check signed-580xx", 1, "");
    let report = apply(&computer, &["signed", "fedora", "removal"]);
    let expected = [
        "signed: failed",
        "fedora: applied",
        "removal: skipped, signed",
    ];
    assert_eq!(summary(&report), expected);
}

#[test]
fn what_did_not_fail_never_stops_what_depends_on_it() {
    let computer = computer(&[
        ("silent", "essential", ""),
        ("needs-silent", "auto", r#"requires = ["silent"]"#),
        ("session", "auto", r#"user_commands = "enable session""#),
        ("needs-session", "auto", r#"requires_any = ["session"]"#),
        ("already-there", "auto", ""),
        ("needs-it", "auto", r#"requires = ["already-there"]"#),
    ])
    .when_run(
        "apply silent",
        Execution::succeeds().changing("check silent", 126),
    );

    let report = apply(
        &computer,
        &[
            "silent",
            "needs-silent",
            "session",
            "needs-session",
            "needs-it",
        ],
    );

    assert_eq!(
        summary(&report),
        [
            "silent: unconfirmed",
            "needs-silent: applied",
            "session: session-pending",
            "needs-session: applied",
            "needs-it: applied",
        ]
    );
}

#[test]
fn a_failed_leftover_stops_nothing() {
    let computer =
        computer(&[("fonts", "auto", "")]).when_run("apply old-tool", Execution::fails(1));
    let report = apply(&computer, &["old-tool", "older-tool"]);
    let expected = ["old-tool: failed", "older-tool: applied"];
    assert_eq!(summary(&report), expected);
}

#[test]
fn a_failure_keeps_the_last_useful_lines_of_its_output() {
    let messages = |execution: Execution| {
        let computer = computer(&[("fonts", "auto", "")]).when_run("apply fonts", execution);
        let report = apply(&computer, &["fonts"]);
        match report.steps[0].outcome.clone() {
            Outcome::Failed { messages, .. } => messages,
            other => panic!("{other:?}"),
        }
    };

    let long = (1..=30).fold(Execution::fails(1), |execution, number| {
        execution.printing(&format!("line {number}")).printing(" ")
    });
    let last: Vec<_> = (21..=30).map(|number| format!("line {number}")).collect();
    assert_eq!(messages(long), last);

    // The commands succeeded, but may say why the check does not agree.
    let ineffective = Execution::succeeds()
        .printing("Nothing to do.")
        .printing("\u{1b}")
        .changing("check fonts", 1);
    assert_eq!(messages(ineffective), ["Nothing to do."]);
    assert_eq!(messages(Execution::is_killed()), [""; 0]);
}

/// What DNF writes when another program reads the keys of RPM at the same moment.
const KEYS_IN_USE: &str = "An error occurred importing key \"https://example.org/pubkey.gpg\": Failed \
     to import public key to rpmdb: can't create keyring lock on \
     /usr/lib/sysimage/rpm/.keyring.lock (Resource temporarily unavailable)";

#[test]
fn tries_again_when_another_program_uses_the_keys_of_rpm() {
    let computer = computer(&[("settings", "auto", ""), ("fonts", "auto", "")]).when_run(
        "apply settings",
        Execution::succeeds()
            .changing("check settings", 0)
            .failing_first(2, KEYS_IN_USE),
    );

    let report = apply(&computer, &["settings", "fonts"]);

    assert_eq!(summary(&report), ["settings: applied", "fonts: applied"]);
    let three = ["apply settings"; 3];
    assert_eq!(computer.executed(), [&three[..], &["apply fonts"]].concat());
}

#[test]
fn does_not_try_for_ever_nor_after_another_error() {
    for (line, tries) in [(KEYS_IN_USE, 4), ("No match for argument: settings", 1)] {
        let computer = computer(&[("settings", "auto", "")]).when_run(
            "apply settings",
            Execution::succeeds().failing_first(9, line),
        );

        let report = apply(&computer, &["settings"]);

        assert_eq!(summary(&report), ["settings: failed"]);
        assert_eq!(computer.executed(), vec!["apply settings"; tries]);
    }
}
