//! Which state each modification gets from its check, on simulated machines.

mod fake_machine;

use std::io::ErrorKind;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Choices, State, TakesEffect, UndeterminedReason, analyse, compute_plan, load_catalogue,
};

/// An automatic modification: its identifier and the fields that matter.
fn modification(id: &str, fields: &str) -> String {
    format!(
        "[[modification]]\nid = \"{id}\"\nmode = \"auto\"\ntitle = \"\"\nwindows = \"\"\nsummary = \"\"\ncommands = \"\"\n{fields}\n"
    )
}

/// The state of every modification of the plan, retained ones first.
fn states(source: &str, machine: &FakeMachine) -> Vec<(String, Option<State>)> {
    let catalogue = load_catalogue(&format!("format = 1\n{source}")).unwrap();
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, &catalogue);
    let plan = compute_plan(&catalogue, &analysis, &Choices::default()).unwrap();
    let retained = plan.retained.iter();
    let retained = retained.map(|r| (r.modification.id.clone(), Some(r.state.clone())));
    let excluded = plan.excluded.iter();
    let excluded = excluded.map(|e| (e.modification.id.clone(), e.state.clone()));
    retained.chain(excluded).collect()
}

/// The state of a single modification with these fields.
fn state(fields: &str, machine: &FakeMachine) -> State {
    let states = states(&modification("some", fields), machine);
    states[0].1.clone().unwrap()
}

fn fedora() -> FakeMachine {
    FakeMachine::fedora("45", "GNOME")
}

fn undetermined(reason: UndeterminedReason) -> State {
    State::Undetermined { reason }
}

const CHECK: &str = "check = '''\nrpm -q steam\n'''";

#[test]
fn a_successful_check_means_already_done_and_a_failed_one_to_do() {
    let installed = fedora().command("rpm -q steam", 0, "");
    assert_eq!(state(CHECK, &installed), State::Done);
    let absent = fedora().command("rpm -q steam", 1, "");
    assert_eq!(state(CHECK, &absent), State::ToDo);
}

#[test]
fn a_modification_without_check_is_to_do() {
    assert_eq!(state("", &fedora()), State::ToDo);
}

#[test]
fn a_state_that_was_not_checked_is_undetermined() {
    let catalogue = format!("format = 1\n{}", modification("some", CHECK));
    let catalogue = load_catalogue(&catalogue).unwrap();
    let plan = compute_plan(
        &catalogue,
        &analyse(&fedora()).unwrap(),
        &Choices::default(),
    )
    .unwrap();
    assert_eq!(
        plan.retained[0].state,
        undetermined(UndeterminedReason::NotChecked)
    );
}

#[test]
fn a_check_that_needs_root_is_not_run() {
    // The fake machine would panic if the check were run.
    assert_eq!(
        state(&format!("{CHECK}\ncheck_needs_root = true"), &fedora()),
        undetermined(UndeterminedReason::NeedsRoot)
    );
}

/// It only knows what root left for everyone: without an answer, root is still needed.
#[test]
fn another_check_can_answer_without_root() {
    let fields = format!("{CHECK}\ncheck_needs_root = true\ncheck_without_root = 'is copy there'");
    let needs_root = || undetermined(UndeterminedReason::NeedsRoot);
    for (code, expected) in [
        (0, State::Done),
        (1, State::ToDo),
        (126, needs_root()),
        (127, needs_root()),
    ] {
        let machine = fedora().command("is copy there", code, "");
        assert_eq!(state(&fields, &machine), expected, "{code}");
    }
    let late = fedora().failing_command("is copy there", ErrorKind::TimedOut);
    assert_eq!(state(&fields, &late), needs_root());
}

#[test]
fn a_missing_tool_is_not_a_no() {
    let missing = |tool: Option<&str>| {
        let tool = tool.map(str::to_owned);
        undetermined(UndeterminedReason::MissingTool { tool })
    };
    for (code, stderr, tool) in [
        (
            127,
            "/usr/bin/bash: line 2: rpm: command not found\n",
            Some("rpm"),
        ),
        // In a pipeline, only the exit code of the last command remains.
        (
            1,
            "/usr/bin/bash: line 2: flatpak: command not found\n",
            Some("flatpak"),
        ),
        (
            127,
            "/usr/bin/bash: line 2: /usr/libexec/pixodrome/some: No such file or directory\n",
            None,
        ),
    ] {
        let machine = fedora().command("rpm -q steam", code, stderr);
        assert_eq!(state(CHECK, &machine), missing(tool), "{stderr}");
    }
}

#[test]
fn a_check_that_does_not_finish_is_undetermined() {
    for (error, reason) in [
        (ErrorKind::TimedOut, UndeterminedReason::TimedOut),
        (ErrorKind::PermissionDenied, UndeterminedReason::CheckNotRun),
    ] {
        let machine = fedora().failing_command("rpm -q steam", error);
        assert_eq!(state(CHECK, &machine), undetermined(reason));
    }
    // 126: cannot be executed; 139: killed by a segmentation fault.
    for code in [126, 139] {
        let machine = fedora().command("rpm -q steam", code, "");
        assert_eq!(
            state(CHECK, &machine),
            undetermined(UndeterminedReason::CheckNotRun)
        );
    }
}

#[test]
fn only_a_check_that_reports_updates_gives_a_meaning_to_its_codes() {
    let reports_updates = format!("{CHECK}\ncheck_reports_updates = true");
    for (code, state_with_updates) in [
        (0, State::Done),
        (1, State::ToDo),
        (10, State::UpdateAvailable),
        (11, undetermined(UndeterminedReason::NetworkUnavailable)),
        (12, undetermined(UndeterminedReason::UpdateUnknown)),
    ] {
        let machine = fedora().command("rpm -q steam", code, "");
        assert_eq!(state(&reports_updates, &machine), state_with_updates);
    }
    // The tool that compares the versions is missing, not the modification.
    let machine = fedora().command(
        "rpm -q steam",
        12,
        "bash: line 40: skopeo: command not found",
    );
    assert_eq!(
        state(&reports_updates, &machine),
        undetermined(UndeterminedReason::UpdateUnknown)
    );
    // `rpm -q` returns the number of missing packages.
    for code in [10, 11, 12] {
        let machine = fedora().command("rpm -q steam", code, "");
        assert_eq!(state(CHECK, &machine), State::ToDo);
    }
}

#[test]
fn checks_every_relevant_modification_and_no_other() {
    let source = [
        modification("overlay", "check = 'rpm -q overlay'"),
        modification("firmware", "when = [\"uefi\"]\ncheck = 'rpm -q firmware'"),
        // Not retained, but a later choice must not need a new analysis.
        modification("steam", "check = 'rpm -q steam'")
            .replace("\"auto\"", "\"optional\"\ndefault = false"),
        modification("orphan", "requires = [\"steam\"]\ncheck = 'rpm -q orphan'"),
        // The fake machine would panic if one of these were checked.
        modification("kde", "desktops = [\"kde\"]\ncheck = 'rpm -q kde'"),
        modification("legacy", "when_none = [\"uefi\"]\ncheck = 'rpm -q legacy'"),
        modification("unknown", "when = [\"btrfs\"]\ncheck = 'rpm -q unknown'"),
    ]
    .concat();
    let machine = fedora()
        .command("rpm -q overlay", 0, "")
        .command("rpm -q firmware", 1, "")
        .command("rpm -q steam", 0, "")
        .command("rpm -q orphan", 1, "");
    let expected = [
        ("overlay", Some(State::Done)),
        ("firmware", Some(State::ToDo)),
        ("steam", Some(State::Done)),
        ("orphan", Some(State::ToDo)),
        ("kde", None),
        ("legacy", None),
        ("unknown", None),
    ];
    assert_eq!(
        states(&source, &machine),
        expected.map(|(id, state)| (id.to_owned(), state))
    );
}

#[test]
fn checks_an_unsuited_modification_that_excludes_a_suited_one() {
    // The kernel was applied before `uefi` ruled it out, as after a change of
    // the firmware settings. The machine has no AMD card.
    let source = [
        modification("signed", "choice = \"g\"\nconflicts = [\"kernel\"]"),
        modification(
            "kernel",
            "when_none = [\"uefi\"]\nconflicts = [\"signed\"]\ncheck = 'rpm -q kernel'",
        ),
        modification(
            "other-card",
            "choice = \"g\"\nwhen = [\"gpu-amd\"]\ncheck = 'rpm -q other-card'",
        ),
        // They exclude nothing that suits the machine: not checked.
        modification(
            "far",
            "when_none = [\"uefi\"]\nconflicts = [\"farther\"]\ncheck = 'rpm -q far'",
        ),
        modification(
            "farther",
            "when_none = [\"uefi\"]\nconflicts = [\"far\"]\ncheck = 'rpm -q farther'",
        ),
    ]
    .concat();
    let machine =
        fedora()
            .pci(&[])
            .command("rpm -q kernel", 0, "")
            .command("rpm -q other-card", 1, "");
    let expected = [
        ("signed", Some(State::ToDo)),
        ("kernel", Some(State::Done)),
        ("other-card", Some(State::ToDo)),
        ("far", None),
        ("farther", None),
    ];
    assert_eq!(
        states(&source, &machine),
        expected.map(|(id, state)| (id.to_owned(), state))
    );
}

#[test]
#[should_panic(expected = "unexpected command rpm -q steam")]
fn the_fake_machine_fails_on_an_undescribed_command() {
    state(CHECK, &fedora());
}

#[test]
fn the_real_catalogue_declares_what_its_checks_need() {
    let catalogue = load_catalogue(include_str!("../../../modifications.toml")).unwrap();
    let having = |declared: fn(&pixodrome_engine::Modification) -> bool| -> Vec<&str> {
        let modifications = catalogue.modifications.iter();
        let modifications = modifications.filter(|m| declared(m));
        modifications.map(|m| m.id.as_str()).collect()
    };
    assert_eq!(
        having(|m| m.check_needs_root),
        ["secure-boot-mok", "akmods-key-removal"]
    );
    assert_eq!(
        having(|m| m.check_without_root.is_some()),
        ["secure-boot-mok"]
    );
    assert_eq!(
        having(|m| m.check_reports_updates),
        [
            "nvidia-signed",
            "nvidia-signed-580xx",
            "kernel-cachyos-local-signing",
            "davinci-resolve"
        ]
    );
    assert_eq!(
        having(|m| m.check_in_place.is_some()),
        [
            "nvidia-driver",
            "nvidia-driver-580xx",
            "epic-games",
            "davinci-resolve"
        ]
    );
    assert_eq!(
        having(|m| m.check_older_kernel.is_some()),
        ["nvidia-signed", "nvidia-signed-580xx"]
    );
    // Only the session of the user can turn them on, and check that they are.
    let extensions = ["gsconnect", "appindicator", "caffeine"];
    // The first two are in the home directory.
    let in_session = having(|m| m.user_commands.is_some());
    assert_eq!(
        in_session,
        [&["epic-games", "davinci-resolve"][..], &extensions].concat()
    );
    assert_eq!(having(|m| m.check_extensions_off.is_some()), extensions);
    // Their commands ask for what only the next start does.
    assert_eq!(
        having(|m| m.check_pending.is_some()),
        [
            "secure-boot-mok",
            "universal-blue-key",
            "akmods-key-removal"
        ]
    );
    assert_eq!(
        having(|m| m.takes_effect == Some(TakesEffect::Restart)),
        [
            "secure-boot-mok",
            "universal-blue-key",
            "nvidia-driver",
            "nvidia-driver-580xx",
            "nvidia-signed",
            "nvidia-signed-580xx",
            "kernel-cachyos-lto",
            "kernel-cachyos-gcc",
            "kernel-cachyos-lts",
            "kernel-cachyos-default",
            "kernel-fedora-default",
            "akmods-key-removal",
            "cachyos-settings",
            "ksm",
            "eac-boot-entry",
            "obs-virtual-camera",
        ]
    );
    // The machine starts and shows something without these ones.
    assert_eq!(
        having(|m| m.takes_effect == Some(TakesEffect::Restart) && !m.needed_to_start),
        [
            "cachyos-settings",
            "ksm",
            "eac-boot-entry",
            "obs-virtual-camera"
        ]
    );
    assert_eq!(
        having(|m| m.takes_effect == Some(TakesEffect::NewSession)),
        [
            "amd-codecs",
            "rocm",
            "gsconnect",
            "appindicator",
            "caffeine"
        ]
    );
}
