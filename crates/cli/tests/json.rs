//! What `plan --json` prints and returns, on simulated machines. The format is
//! described in `docs/plan-json.md`: a change here is a change of the format.

// The whole plan, in one expected document.
#![recursion_limit = "256"]

#[path = "../../engine/tests/fake_machine/mod.rs"]
mod fake_machine;

use std::io::ErrorKind;

use fake_machine::{
    EAC_ENTRY_BLOCKED, FakeMachine, LOCAL_CERTIFICATE, enrolled_local_key, unknown_mok,
};
use pixodrome_application::session::{Asked, Helper, Restarter};
use pixodrome_application::{SessionExecutor, StepFile};
use pixodrome_cli::{Exit, Session, Terminal, run};
use pixodrome_engine::{
    CommandOutput, EXPECTED_RESTART, FORMER_KEY_KERNELS_CHECK, FORMER_LOCAL_KEY, LOCAL_KEY,
    LeftoverRole, Role,
};
use serde_json::{Value, json};

/// `plan` and `script` never start the root helper, and never restart.
struct NoHelper;

impl Helper for NoHelper {
    fn run(&self, _: &[String], _: &mut dyn FnMut(&str)) -> std::io::Result<Option<i32>> {
        panic!("the root helper must not start");
    }
}

impl SessionExecutor for NoHelper {
    fn execute_in_session(&self, _: &str, _: &mut dyn FnMut(&str)) -> std::io::Result<Option<i32>> {
        panic!("nothing must change in the session");
    }

    fn execute_step(
        &self,
        script: &str,
        _: Option<StepFile>,
        on_line: &mut dyn FnMut(&str),
    ) -> std::io::Result<Option<i32>> {
        self.execute_in_session(script, on_line)
    }

    fn prepare(
        &self,
        script: &str,
        _: StepFile,
        on_line: &mut dyn FnMut(&str),
    ) -> std::io::Result<Option<i32>> {
        self.execute_in_session(script, on_line)
    }

    fn open_page(&self, _: &str) -> std::io::Result<()> {
        panic!("no page must open");
    }
}

impl Restarter for NoHelper {
    fn waits_for(&self, _: Option<Asked>) {}

    fn run(&self, _: &[&str]) -> std::io::Result<CommandOutput> {
        panic!("the computer must not restart");
    }
}

fn session(terminal: Option<Terminal>, input: &mut std::io::Empty) -> Session<'_> {
    Session {
        terminal,
        errors_in_terminal: false,
        input,
        forget_typed: &|| (),
        helper: &NoHelper,
        executor: &NoHelper,
        restarter: &NoHelper,
    }
}

const INSTALLED: &str = "/usr/share/pixodrome/modifications.toml";

/// The exit code and the JSON, after checking that nothing else is printed.
fn plan_json(arguments: &[&str], machine: &FakeMachine) -> (Exit, Value) {
    let arguments: Vec<_> = [&["plan", "--json"], arguments]
        .concat()
        .iter()
        .map(|a| a.to_string())
        .collect();
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let exit = run(
        &arguments,
        machine,
        session(None, &mut std::io::empty()),
        &mut output,
        &mut errors,
    )
    .unwrap();
    assert_eq!(String::from_utf8(errors).unwrap(), "");
    (exit, serde_json::from_slice(&output).unwrap())
}

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "key"
mode = "essential"
guided = "mok-screen"
title = "Local Key"
notice = "Have your recovery keys at hand."
windows = "Driver signature enforcement"
check = "check key"
summary = "Creates a key."
commands = "create-key"

[[modification]]
id = "phone"
mode = "auto"
category = "desktop"
desktops = ["gnome"]
requires = ["key"]
conflicts = ["snapshots"]
title = "Phone Integration"
windows = "Phone Link"
source = "https://example.org/phone"
check = "check phone"
summary = ""
commands = "dnf install -y gsconnect"
user_commands = "gnome-extensions enable gsconnect"
takes_effect = "new-session"
afterwards = { explanation = "Paste it on the phone.", line = "pair me" }

[[modification]]
id = "snapshots"
mode = "optional"
default = true
when = ["btrfs", "cpu-x86-64-v3"]
conflicts = ["phone"]
title = "Snapshots"
windows = "System Restore"
summary = ""
commands = "dnf install -y btrfs-assistant"
removes = ["snapper-old"]
"#;

#[test]
fn gives_the_whole_plan() {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, CATALOGUE)
        .command("check key", 0, "")
        .command("check phone", 1, "");

    let (exit, plan) = plan_json(&[], &machine);

    assert_eq!(exit, Exit::Success);
    assert_eq!(
        plan,
        json!({
            "format": 1,
            "result": "plan",
            "fedora": 45,
            "desktop": "gnome",
            "brand": null,
            "detections": {
                "gpu-amd": "undetermined",
                "gpu-amd-rocm": "undetermined",
                "gpu-intel": "undetermined",
                "gpu-intel-recent": "undetermined",
                "gpu-intel-opencl": "undetermined",
                "gpu-nvidia-current": "undetermined",
                "gpu-nvidia-580xx": "undetermined",
                "gpu-nvidia-too-old": "undetermined",
                "cpu-x86-64-v3": "undetermined",
                "cpu-x86-64-v2": "undetermined",
                "cpu-x86-64-v2-only": "undetermined",
                "uefi": "yes",
                "secure-boot-available": "undetermined",
                "secure-boot": "undetermined",
                "setup-mode": "undetermined",
                "personal-key": "undetermined",
                "tpm2": "undetermined",
                "iommu": "undetermined",
                "btrfs": "undetermined",
                "unknown-mok": "undetermined",
                "default-kernel-followed": "yes",
                "cachyos-with-local-key": "no",
                "removable-mok": "undetermined",
                "pixodrome-repository": "no",
            },
            "secure_boot": {
                "state": "undetermined",
                "on": [
                    { "code": "startup-checked" },
                    { "code": "eac-v2-possible", "missing": [], "unknown_key": false },
                    { "code": "windows-games-possible" },
                ],
                "off": [
                    { "code": "startup-not-checked" },
                    { "code": "eac-v2-impossible" },
                ],
                "local_key": "undetermined",
            },
            "warnings": [],
            "retained": [
                {
                    "id": "key",
                    "mode": "essential",
                    "category": null,
                    "choice": null,
                    "on_demand": false,
                    "title": "Local Key",
                    "windows": "Driver signature enforcement",
                    "notice": "Have your recovery keys at hand.",
                    "source": null,
                    "guided": true,
                    "guided_step": { "code": "mok-screen" },
                    "requires": [],
                    "requires_any": [],
                    "selected_with": null,
                    "accompanies": null,
                    "requires_if_secure_boot": [],
                    "requires_if_nvidia": [],
                    "conflicts": [],
                    "summary": "Creates a key.",
                    "commands": "create-key",
                    "removes": [],
                    "user_commands": null,
                    "takes_effect": null,
                    "afterwards": null,
                    "reason": { "code": "essential" },
                    "incomplete": false,
                    "notice_here": null,
                    "notice_once_there": null,
                    "state": { "code": "done" },
                    "to_run": false,
                },
                {
                    "id": "phone",
                    "mode": "auto",
                    "category": "desktop",
                    "choice": null,
                    "on_demand": false,
                    "title": "Phone Integration",
                    "windows": "Phone Link",
                    "notice": null,
                    "source": "https://example.org/phone",
                    "guided": false,
                    "guided_step": null,
                    "requires": ["key"],
                    "requires_any": [],
                    "selected_with": null,
                    "accompanies": null,
                    "requires_if_secure_boot": [],
                    "requires_if_nvidia": [],
                    "conflicts": ["snapshots"],
                    "summary": "",
                    "commands": "dnf install -y gsconnect",
                    "removes": [],
                    "user_commands": "gnome-extensions enable gsconnect",
                    "takes_effect": "new-session",
                    "afterwards": { "explanation": "Paste it on the phone.", "line": "pair me" },
                    "reason": { "code": "made-for-desktop", "desktop": "gnome" },
                    "incomplete": false,
                    "notice_here": null,
                    "notice_once_there": null,
                    "state": { "code": "to-do" },
                    "to_run": true,
                },
            ],
            "excluded": [
                {
                    "id": "snapshots",
                    "mode": "optional",
                    "category": null,
                    "choice": null,
                    "on_demand": false,
                    "title": "Snapshots",
                    "windows": "System Restore",
                    "notice": null,
                    "source": null,
                    "guided": false,
                    "guided_step": null,
                    "requires": [],
                    "requires_any": [],
                    "selected_with": null,
                    "accompanies": null,
                    "requires_if_secure_boot": [],
                    "requires_if_nvidia": [],
                    "conflicts": ["phone"],
                    "summary": "",
                    "commands": "dnf install -y btrfs-assistant",
                    "removes": ["snapper-old"],
                    "user_commands": null,
                    "takes_effect": null,
                    "afterwards": null,
                    "reason": {
                        "code": "undetermined",
                        "detections": ["btrfs", "cpu-x86-64-v3"],
                    },
                    "other_reasons": [{ "code": "incompatible", "with": ["phone"] }],
                    "incomplete": false,
                    "notice_here": null,
                    "notice_once_there": null,
                    "state": { "code": "to-do" },
                    "to_run": false,
                },
            ],
            "leftovers": [],
        })
    );
}

#[test]
fn gives_software_its_own_category() {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, include_str!("../../../modifications.toml"))
        .other_commands(1)
        .command("rpm -q steam", 0, "")
        // DaVinci Resolve needs one that computes.
        .pci(&[("0x1002", "0x744c", "0x030000")]);
    let software = |arguments: &[&str], list: &str| {
        let (exit, plan) = plan_json(arguments, &machine);
        assert_eq!((exit, &plan["format"]), (Exit::Success, &json!(1)));
        let entries = plan[list].as_array().unwrap().iter();
        let software = entries.filter(|entry| entry["category"] == "software");
        let shown = software.map(|entry| json!([entry["id"], entry["state"]["code"]]));
        Value::from_iter(shown)
    };
    let all = json!([
        ["steam", "done"],
        ["epic-games", "to-do"],
        ["davinci-resolve", "to-do"],
        ["obs-studio", "to-do"],
        ["openrgb", "to-do"],
        ["fastfetch", "to-do"]
    ]);
    let added = [
        "steam",
        "epic-games",
        "davinci-resolve",
        "obs-studio",
        "openrgb",
        "fastfetch",
    ]
    .map(|id| ["--add", id]);

    assert_eq!(software(&[], "excluded"), all);
    assert_eq!(software(&[], "retained"), json!([]));
    assert_eq!(software(added.as_flattened(), "retained"), all);
    // One would come with DaVinci Resolve, but no repository has it. The other with OBS Studio, but
    // nothing tells whether Secure Boot is on.
    let others = json!([
        ["pixodrome-converter", "to-do"],
        ["obs-virtual-camera", "to-do"]
    ]);
    assert_eq!(software(added.as_flattened(), "excluded"), others);
}

#[test]
fn gives_the_refusal_of_an_unsupported_machine() {
    let fedora = || FakeMachine::fedora("45", "GNOME");
    for (machine, error) in [
        (
            fedora().file("/etc/os-release", "ID=ubuntu\n"),
            json!({ "code": "not-fedora", "found": "ubuntu", "supported": [44, 45] }),
        ),
        (
            fedora().file("/run/ostree-booted", ""),
            json!({ "code": "fedora-atomic" }),
        ),
        (
            FakeMachine::fedora("43", "GNOME"),
            json!({ "code": "unsupported-version", "found": "43", "supported": [44, 45] }),
        ),
        (
            FakeMachine::fedora("46", "GNOME"),
            json!({ "code": "version-too-recent", "found": "46", "supported": [44, 45] }),
        ),
        (
            FakeMachine::fedora("rawhide", "GNOME"),
            json!({ "code": "unsupported-version", "found": "rawhide", "supported": [44, 45] }),
        ),
        (
            fedora().file("/etc/os-release", "ID=fedora\n"),
            json!({ "code": "unsupported-version", "found": null, "supported": [44, 45] }),
        ),
        (
            fedora().unreadable("/etc/os-release", ErrorKind::PermissionDenied),
            json!({ "code": "unreadable", "path": "/etc/os-release" }),
        ),
    ] {
        let (exit, refusal) = plan_json(&[], &machine);
        assert_eq!(exit, Exit::UnsupportedMachine);
        assert_eq!(
            refusal,
            json!({ "format": 1, "result": "unsupported-machine", "errors": [error] })
        );
    }
}

#[test]
fn gives_the_choices_that_it_cannot_follow() {
    let optional = |id: &str, fields: &str| {
        format!(
            "[[modification]]\nid = \"{id}\"\nmode = \"optional\"\ndefault = false\n\
             title = \"\"\nwindows = \"\"\nsummary = \"\"\ncommands = \"\"\n{fields}\n"
        )
    };
    let catalogue = [
        CATALOGUE.to_owned(),
        optional("driver", "conflicts = [\"entry\"]"),
        optional("cuda", "requires = [\"driver\"]"),
        optional("entry", "conflicts = [\"driver\"]"),
    ]
    .concat();
    for (choices, code, error) in [
        (
            ["--add", "cuda", "--add", "entry"],
            Exit::IncompatibleChoices,
            json!({
                "code": "incompatible",
                "choices": ["entry", "cuda"],
                "conflict": ["entry", "driver"],
            }),
        ),
        (
            ["--add", "cuda", "--refuse", "driver"],
            Exit::IncompatibleChoices,
            json!({ "code": "prerequisite-refused", "choice": "cuda", "prerequisite": "driver" }),
        ),
        (
            ["--add", "cuda", "--refuse", "cuda"],
            Exit::IncompatibleChoices,
            json!({ "code": "added-and-refused", "id": "cuda" }),
        ),
        (
            ["--add", "cuda", "--refuse", "key"],
            Exit::WrongUsage,
            json!({ "code": "essential-refused", "id": "key" }),
        ),
        (
            ["--add", "cuda", "--refuse", "typo"],
            Exit::WrongUsage,
            json!({ "code": "unknown", "id": "typo" }),
        ),
        // What a shell makes of `--refuse ~`.
        (
            ["--add", "cuda", "--refuse", "/home/alice"],
            Exit::WrongUsage,
            json!({ "code": "unknown", "id": null }),
        ),
    ] {
        let machine = FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED, &catalogue)
            .command("check key", 0, "")
            .command("check phone", 1, "");
        let (exit, refusal) = plan_json(&choices, &machine);
        assert_eq!(exit, code, "{choices:?}");
        assert_eq!(
            refusal,
            json!({ "format": 1, "result": "impossible-choices", "errors": [error] }),
            "{choices:?}"
        );
    }
}

#[test]
fn gives_all_the_errors_of_the_catalogue() {
    let with_role = |id: &str| {
        format!(
            "[[modification]]\nid = \"{id}\"\nmode = \"auto\"\ntitle = \"\"\nwindows = \"\"\n\
             summary = \"\"\ncommands = \"\"\nrole = \"add-eac-entry\"\n"
        )
    };
    let same_role = format!("format = 1\n{}{}", with_role("one"), with_role("two"));
    let names = |roles: Value| roles.as_array().unwrap().clone();
    let mut others = names(json!(Role::ALL));
    others.retain(|role| role != "add-eac-entry");
    others.extend(names(json!(LeftoverRole::ALL)));
    let missing = |role| json!({ "modification": null, "code": "missing-role", "role": role });
    let mut role_errors: Vec<_> = others.into_iter().map(missing).collect();
    role_errors.push(json!(
        { "modification": "two", "code": "duplicate-role", "role": "add-eac-entry" }
    ));
    let inconsistent = r#"
format = 2
modification = [
    { id = "low", mode = "auto", title = "", windows = "", summary = "", commands = "", requires = ["high"], conflicts = ["high"] },
    { id = "high", mode = "optional", title = "", windows = "", summary = "", commands = "", requires = ["none"], typo = 1, check_pending = "", needed_to_start = true, check_extensions_off = "" },
    { id = "high", mode = "wrong", windows = "", summary = "", commands = "", default = true },
    { id = "last", mode = "auto", title = "", windows = "", summary = "", commands = "", default = true },
    { id = "game", mode = "optional", category = "software", title = "", windows = "", summary = "", commands = "", default = true, uninstall_summary = "", uninstall_commands = "" },
    { id = "store", mode = "auto", category = "software", title = "", windows = "", summary = "", commands = "" },
    { id = "tool", mode = "auto", title = "", windows = "", summary = "", commands = "", uninstall_commands = "" },
    { id = "base", mode = "essential", title = "", windows = "", summary = "", commands = "", requires = ["last"] },
    { id = "menu", mode = "auto", title = "", windows = "", summary = "", user_commands = "", removes = ["menu"] },
    { id = "theme", mode = "auto", title = "", windows = "", summary = "", commands = "", requires = ["menu"] },
    { id = "disc", mode = "auto", title = "", windows = "", summary = "", commands = "", guided = "downloaded-file", file_page = "https://a.example/", file_names = ["a"], check_file = "" },
    { id = "book", mode = "auto", title = "", windows = "", summary = "", commands = "", check_file = "" },
    { id = "wall", mode = "auto", title = "", windows = "", summary = "", commands = "", selected_with = "game" },
    { id = "sound", mode = "auto", title = "", windows = "", summary = "", commands = "", accompanies = "game" },
]
leftover = [
    { id = "low", title = "", explanation = "", check = "", windows = "" },
    { title = "", explanation = "" },
    { id = "both", title = "", explanation = "", check = "", action = "remove", summary = "", commands = "", replaced_by = "low" },
    { id = "alone", title = "", explanation = "", check = "", replaced_on_request_by = ["low"] },
]
"#;
    let fedora = || FakeMachine::fedora("45", "GNOME");
    for (machine, errors) in [
        (
            fedora().unreadable(INSTALLED, ErrorKind::NotFound),
            json!([{ "code": "unreadable", "cause": "not-found" }]),
        ),
        (
            fedora().unreadable(INSTALLED, ErrorKind::PermissionDenied),
            json!([{ "code": "unreadable", "cause": "permission-denied" }]),
        ),
        (
            fedora().bytes(INSTALLED, &[0xff]),
            json!([{ "code": "unreadable", "cause": "other" }]),
        ),
        (
            fedora().file(INSTALLED, "format = 1\n# é\nnéant = 1"),
            json!([{ "code": "syntax", "line": 3, "column": 2 }]),
        ),
        (
            fedora().file(INSTALLED, inconsistent),
            json!([
                { "modification": null, "code": "unknown-format", "found": 2 },
                { "modification": "high", "code": "missing-default" },
                { "modification": "high", "code": "unknown-field", "field": "typo" },
                { "modification": "high", "code": "check-pending-without-restart" },
                { "modification": "high", "code": "needed-to-start-without-restart" },
                { "modification": "high", "code": "check-extensions-off-without-user-commands" },
                { "modification": "high", "code": "invalid-value", "field": "mode" },
                { "modification": "high", "code": "missing-field", "field": "title" },
                { "modification": "last", "code": "misplaced-default" },
                { "modification": "game", "code": "software-selected-at-first", "field": "default" },
                { "modification": "store", "code": "software-not-optional" },
                { "modification": "store", "code": "software-without-uninstallation" },
                { "modification": "tool", "code": "uninstallation-outside-software", "field": "uninstall_commands" },
                { "modification": "base", "code": "essential-needs-refusable", "field": "requires", "id": "last" },
                { "modification": "menu", "code": "root-field-without-commands", "field": "removes" },
                { "modification": "theme", "code": "root-needs-session", "field": "requires", "id": "menu" },
                { "modification": "disc", "code": "downloaded-file-for-root" },
                { "modification": "book", "code": "file-field-outside-guided-step", "field": "check_file" },
                { "modification": "wall", "code": "selected-without-need", "id": "game" },
                { "modification": "sound", "code": "accompanies-wrongly", "id": "game" },
                { "modification": "low", "code": "prerequisite-below", "field": "requires", "id": "high" },
                { "modification": "low", "code": "one-sided-conflict", "id": "high" },
                { "modification": "high", "code": "unknown-reference", "field": "requires", "id": "none" },
                { "modification": "high", "code": "duplicate-id" },
                { "modification": null, "leftover": "low", "code": "unknown-field", "field": "windows" },
                { "modification": null, "leftover": "low", "code": "duplicate-id" },
                { "modification": null, "leftover": "#2", "code": "missing-field", "field": "id" },
                { "modification": null, "leftover": "#2", "code": "missing-field", "field": "check" },
                { "modification": null, "leftover": "both", "code": "several-outcomes", "fields": ["commands", "replaced_by"] },
                { "modification": null, "leftover": "alone", "code": "outside-group", "field": "replaced_on_request_by", "id": "low" },
            ]),
        ),
        (
            fedora().file(INSTALLED, &same_role),
            Value::Array(role_errors),
        ),
    ] {
        let (exit, mut refusal) = plan_json(&[], &machine);
        assert_eq!(exit, Exit::InvalidCatalogue);
        // The order of the errors is not a promise.
        let sorted = |errors: &Value| {
            let mut errors = errors.as_array().unwrap().clone();
            errors.sort_by_key(Value::to_string);
            errors
        };
        let found = refusal["errors"].take();
        assert_eq!(sorted(&found), sorted(&errors));
        assert_eq!(
            refusal,
            json!({ "format": 1, "result": "invalid-catalogue", "errors": null })
        );
    }
}

#[test]
fn leaves_a_wrong_usage_in_text() {
    let arguments = ["plan", "--json", "--wrong"].map(str::to_owned);
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let exit = run(
        &arguments,
        &FakeMachine::default(),
        session(None, &mut std::io::empty()),
        &mut output,
        &mut errors,
    );
    assert_eq!(exit.unwrap(), Exit::WrongUsage);
    assert!(output.is_empty());
    assert!(String::from_utf8(errors).unwrap().contains("Usage:"));
}

/// A catalogue where each modification has a reason of its own.
#[test]
fn gives_each_reason_and_state_with_its_parameters() {
    let modification = |id: &str, fields: &str| {
        format!(
            "[[modification]]\nid = \"{id}\"\ntitle = \"\"\nwindows = \"\"\n\
             summary = \"\"\ncommands = \"\"\ncheck = \"check {id}\"\n{fields}\n"
        )
    };
    let auto = |id: &str, fields: &str| modification(id, &format!("mode = \"auto\"\n{fields}"));
    let optional = |id: &str, default: bool, fields: &str| {
        modification(
            id,
            &format!("mode = \"optional\"\ndefault = {default}\n{fields}"),
        )
    };
    let catalogue = [
        "format = 1\n".to_owned(),
        auto("key", "on_demand = true"),
        optional("base", false, ""),
        auto("signing", "requires = [\"key\"]"),
        optional("added", false, "requires = [\"base\"]"),
        auto("detected", "when = [\"uefi\"]"),
        optional("selected", true, "conflicts = [\"rival\"]"),
        auto("rival", "conflicts = [\"selected\"]"),
        optional(
            "applied",
            false,
            "choice = \"one\"\ncheck_reports_updates = true",
        ),
        optional("other", false, "choice = \"one\""),
        optional("first", false, "choice = \"three\""),
        auto("old-card", "when = [\"gpu-amd\"]"),
        auto("any-card", "when_any = [\"gpu-amd\", \"gpu-intel-recent\"]"),
        auto("legacy", "when_none = [\"uefi\"]"),
        auto("kde", "desktops = [\"kde\"]"),
        auto("refused", ""),
        optional("unselected", false, ""),
        auto("orphan", "requires = [\"unselected\"]"),
        auto("lonely", "requires_any = [\"unselected\"]"),
    ]
    .concat();
    // A GTX 780.
    let machine = FakeMachine::fedora("45", "GNOME")
        .pci(&[("0x10de", "0x1004", "0x030000")])
        .file(INSTALLED, &catalogue)
        .command("check applied", 10, "")
        .command("check refused", 0, "")
        .command("check rival", 0, "")
        .failing_command("check base", ErrorKind::TimedOut)
        .failing_command("check signing", ErrorKind::PermissionDenied)
        .command("check added", 127, "")
        .command("check key", 127, "bash: line 1: check: command not found")
        .other_commands(1);

    let (exit, plan) = plan_json(&["--add", "added", "--refuse", "refused"], &machine);

    assert_eq!(exit, Exit::Success);
    assert_eq!(
        plan["warnings"],
        json!([
            { "code": "applied-incompatible", "applied": "rival", "with": ["selected"] },
            { "code": "applied-refused", "id": "refused" },
        ])
    );
    let summary = |list: &str| -> Value {
        let of = |m: &Value| json!([m["id"], m["reason"], m["state"]]);
        plan[list].as_array().unwrap().iter().map(of).collect()
    };
    let to_do = json!({ "code": "to-do" });
    let undetermined = |reason: Value| json!({ "code": "undetermined", "reason": reason });
    assert_eq!(
        summary("retained"),
        json!([
            ["key", { "code": "needed-by", "modifications": ["signing"] },
                undetermined(json!({ "code": "missing-tool", "tool": "check" }))],
            ["base", { "code": "required-by", "choice": "added" },
                undetermined(json!({ "code": "timed-out" }))],
            ["signing", { "code": "useful-to-everyone" },
                undetermined(json!({ "code": "check-not-run" }))],
            ["added", { "code": "chosen" },
                undetermined(json!({ "code": "missing-tool", "tool": null }))],
            ["detected", { "code": "detected", "detections": ["uefi"] }, to_do],
            ["selected", { "code": "selected-by-default" }, to_do],
            ["applied", { "code": "already-applied" }, { "code": "update-available" }],
            ["first", { "code": "first-of-group" }, to_do],
        ])
    );
    assert_eq!(
        summary("excluded"),
        json!([
            ["rival", { "code": "incompatible", "with": ["selected"] }, { "code": "done" }],
            ["other", { "code": "other-choice", "retained": "applied" }, to_do],
            ["old-card", { "code": "not-detected", "detections": ["gpu-amd"] }, null],
            ["any-card",
                { "code": "none-detected", "detections": ["gpu-amd", "gpu-intel-recent"] }, null],
            ["legacy", { "code": "ruled-out", "detections": ["uefi"] }, null],
            ["kde", { "code": "other-desktop", "desktops": ["kde"] }, null],
            ["refused", { "code": "refused" }, { "code": "done" }],
            ["unselected", { "code": "not-selected" }, to_do],
            ["orphan", { "code": "missing-prerequisites", "missing": ["unselected"] }, to_do],
            ["lonely",
                { "code": "no-alternative-prerequisite", "candidates": ["unselected"] }, to_do],
        ])
    );
}

#[test]
fn names_what_is_applied_and_every_reason() {
    let modification = |id: &str, fields: &str| {
        format!(
            "[[modification]]\nid = \"{id}\"\nmode = \"optional\"\ndefault = false\ntitle = \"\"\n\
             windows = \"\"\nsummary = \"\"\ncommands = \"\"\ncheck = \"check {id}\"\ncheck_reports_updates = true\n{fields}\n"
        )
    };
    let catalogue = [
        "format = 1\n".to_owned(),
        modification("driver", "choice = \"g\""),
        modification(
            "signed",
            "choice = \"g\"\nwhen = [\"gpu-amd\", \"btrfs\"]\nwhen_none = [\"uefi\"]",
        ),
        modification("other", "choice = \"g\"\nwhen_none = [\"uefi\"]"),
    ]
    .concat();
    let with_card = |vendor, device| {
        let machine = FakeMachine::fedora("45", "GNOME")
            .pci(&[
                (vendor, device, "0x030000"),
                ("0x10de", "0x2b85", "0x030000"),
            ])
            .file(INSTALLED, &catalogue)
            .command("check signed", 12, "")
            .other_commands(1);
        plan_json(&[], &machine).1
    };
    let plan = with_card("0x1002", "0x744c");
    assert_eq!(plan["retained"], json!([]));
    assert_eq!(
        plan["warnings"],
        json!([{ "code": "applied-kept", "id": "signed" }])
    );
    let excluded = &plan["excluded"];
    assert_eq!(
        excluded[0]["reason"],
        json!({ "code": "other-applied", "applied": "signed" })
    );
    assert_eq!(excluded[0]["other_reasons"], json!([]));
    assert_eq!(
        excluded[1]["other_reasons"],
        json!([{ "code": "undetermined", "detections": ["btrfs"] }])
    );
    assert_eq!(
        excluded[1]["state"],
        json!({ "code": "undetermined", "reason": { "code": "update-unknown" } })
    );
}

/// Only the first graphics card that could compute is not sure.
#[test]
fn warns_about_software_that_only_has_one_card_to_compute() {
    let card = |id, vendor| {
        format!(
            "[[modification]]\nid = \"{id}\"\nmode = \"auto\"\nwhen = [\"{vendor}\"]\n\
             title = \"\"\nwindows = \"\"\nsummary = \"\"\ncommands = \"\"\n"
        )
    };
    let editor = "[[modification]]\nid = \"editor\"\nmode = \"optional\"\ndefault = false\n\
                  category = \"software\"\nrequires_any = [\"sure\", \"unsure\"]\n\
                  notice = \"It is large.\"\n\
                  notice_if_only = { id = \"unsure\", says = \"It may not open here.\" }\n\
                  title = \"\"\nwindows = \"\"\nsummary = \"\"\nuser_commands = \"\"\n\
                  uninstall_summary = \"\"\nuninstall_user_commands = \"\"\n";
    let catalogue = [
        "format = 1\n".to_owned(),
        card("sure", "gpu-amd"),
        card("unsure", "gpu-intel"),
        editor.to_owned(),
    ]
    .concat();
    let (amd, intel) = (
        ("0x1002", "0x744c", "0x030000"),
        ("0x8086", "0xe20b", "0x030000"),
    );
    for (cards, expected) in [
        (&[intel][..], json!("It may not open here.")),
        (&[amd, intel], json!(null)),
        (&[amd], json!(null)),
        (&[], json!(null)),
    ] {
        let machine = FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED, &catalogue)
            .pci(cards)
            .other_commands(1);
        let not_asked = plan_json(&[], &machine).1;
        let asked = plan_json(&["--add", "editor"], &machine).1;
        for plan in [not_asked, asked] {
            let entries = plan["retained"].as_array().unwrap().iter();
            let mut entries = entries.chain(plan["excluded"].as_array().unwrap());
            let editor = entries.find(|entry| entry["id"] == "editor").unwrap();
            assert_eq!(editor["notice"], "It is large.");
            assert_eq!(editor["notice_here"], expected);
        }
    }
}

const LEFTOVERS: &str = r#"
[[leftover]]
id = "font-downloader"
title = "Font Downloader"
explanation = "Downloads fonts from the web."
check = "flatpak info font-downloader"

[[leftover]]
id = "lha"
title = "LHA Archives"
explanation = "Extracts LHA archives."
check = "rpm -q lha"

[[leftover]]
id = "unace"
title = "ACE Archives"
explanation = "Extracts ACE archives."
check = "rpm -q unace"
"#;

#[test]
fn gives_the_leftovers_with_their_outcome_and_its_reason() {
    let plan = |unace, stderr: &str| {
        let machine = FakeMachine::fedora("45", "GNOME")
            .file(
                INSTALLED,
                &format!("format = 1\nmodification = []\n{LEFTOVERS}"),
            )
            .failing_command("flatpak info font-downloader", ErrorKind::TimedOut)
            .command("rpm -q lha", 1, "")
            .command("rpm -q unace", unace, stderr);
        plan_json(&[], &machine).1
    };
    let found = plan(0, "");
    assert_eq!(found["format"], 1);
    assert_eq!(
        found["leftovers"],
        json!([
            {
                "id": "font-downloader",
                "title": "Font Downloader",
                "explanation": "Downloads fonts from the web.",
                "outcome": { "code": "left-in-place" },
                "reason": { "code": "undetermined", "reason": { "code": "timed-out" } },
                "summary": null,
                "commands": null,
                "removes": null,
                "to_run": false,
            },
            {
                "id": "unace",
                "title": "ACE Archives",
                "explanation": "Extracts ACE archives.",
                "outcome": { "code": "left-in-place" },
                "reason": { "code": "only-reported" },
                "summary": null,
                "commands": null,
                "removes": null,
                "to_run": false,
            },
        ])
    );
    // Only a tool that the check names is given.
    for (named, tool) in [("rpm", json!("rpm")), ("alice", Value::Null)] {
        let plan = plan(127, &format!("bash: line 1: {named}: command not found"));
        assert_eq!(
            plan["leftovers"][1]["reason"],
            json!({
                "code": "undetermined",
                "reason": { "code": "missing-tool", "tool": tool },
            })
        );
    }
}

#[test]
fn gives_what_can_replace_a_leftover_driver() {
    let catalogue = r#"
format = 1

[[modification]]
id = "driver"
mode = "optional"
default = true
choice = "nvidia"
title = ""
windows = ""
check = "rpm -q driver"
summary = ""
commands = ""

[[modification]]
id = "signed"
mode = "optional"
default = false
choice = "nvidia"
title = ""
windows = ""
check = "rpm -q signed"
summary = ""
commands = ""

[[leftover]]
id = "foreign"
choice = "nvidia"
title = "Foreign Driver"
explanation = "A driver from elsewhere."
check = "rpm -q foreign"
replaced_on_request_by = ["driver"]
"#;
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, catalogue)
        .command("rpm -q driver", 1, "")
        .command("rpm -q signed", 1, "")
        .command("rpm -q foreign", 0, "");
    let plan = plan_json(&[], &machine).1;
    assert_eq!(plan["warnings"], json!([]));
    assert_eq!(plan["retained"], json!([]));
    assert_eq!(
        plan["excluded"][0]["reason"],
        json!({ "code": "leftover-in-place", "leftover": "foreign" })
    );
    assert_eq!(
        plan["excluded"][1]["reason"],
        json!({ "code": "unsupported-replacement", "leftover": "foreign" })
    );
    assert_eq!(
        plan["leftovers"],
        json!([{
            "id": "foreign",
            "title": "Foreign Driver",
            "explanation": "A driver from elsewhere.",
            "outcome": { "code": "left-in-place" },
            "reason": { "code": "only-on-request", "candidates": ["driver"] },
            "summary": null,
            "commands": null,
            "removes": null,
            "to_run": false,
        }])
    );
    let plan = plan_json(&["--add", "driver"], &machine).1;
    let leftover = &plan["leftovers"][0];
    assert_eq!(
        leftover["outcome"],
        json!({ "code": "replaced", "by": "driver" })
    );
    assert_eq!(leftover["reason"], json!({ "code": "replacement-to-run" }));

    let uncertain = plan_json(&["--add", "signed"], &machine).1;
    assert_eq!(
        uncertain["warnings"][0],
        json!({ "code": "unsupported-replacement", "leftover": "foreign", "by": "signed" })
    );
    let leftover = &uncertain["leftovers"][0];
    assert_eq!(
        leftover["outcome"],
        json!({ "code": "uncertain", "by": "signed" })
    );
    assert_eq!(
        leftover["reason"],
        json!({ "code": "unsupported-replacement" })
    );
    // The leftover is perhaps there.
    let machine = machine.command("rpm -q foreign", 126, "");
    for (id, code) in [("driver", "replaced-if-present"), ("signed", "uncertain")] {
        let plan = plan_json(&["--add", id], &machine).1;
        let leftover = &plan["leftovers"][0];
        assert_eq!(leftover["outcome"], json!({ "code": code, "by": id }));
        assert_eq!(
            leftover["reason"],
            json!({ "code": "undetermined", "reason": { "code": "check-not-run" } })
        );
    }
}

#[test]
fn gives_what_lifts_the_exclusion_of_an_unknown_key() {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, include_str!("../../../modifications.toml"))
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(true, Some(&unknown_mok()))
        .other_commands(1);
    let entry = |plan: &Value, list: &str, id: &str| {
        let mut entries = plan[list].as_array().unwrap().iter();
        entries.find(|entry| entry["id"] == id).unwrap().clone()
    };
    let ruled_out = json!({ "code": "ruled-out", "detections": ["unknown-mok"] });
    let removal = "akmods-key-removal";
    let plan = plan_json(&[], &machine).1;
    let mut lifted = ruled_out.clone();
    lifted["lifted_by"] = json!(removal);
    assert_eq!(entry(&plan, "excluded", "nvidia-signed")["reason"], lifted);

    let plan = plan_json(&["--add", "nvidia-signed"], &machine).1;
    let added = entry(&plan, "retained", removal);
    assert_eq!(
        added["reason"],
        json!({ "code": "required-by", "choice": "nvidia-signed" })
    );
    assert_eq!(added["to_run"], json!(true));
    assert_eq!(added["guided"], json!(true));
    assert_eq!(
        entry(&plan, "excluded", "eac-boot-entry")["reason"],
        ruled_out
    );

    let plan = plan_json(&["--refuse", removal], &machine).1;
    let signed = entry(&plan, "excluded", "nvidia-signed");
    assert_eq!(signed["reason"], ruled_out);
    let missing = json!({ "code": "missing-prerequisites", "missing": [removal] });
    let others = signed["other_reasons"].as_array().unwrap();
    assert!(others.contains(&missing), "{others:?}");

    let arguments = ["--add", "nvidia-signed", "--refuse", removal];
    let (exit, refusal) = plan_json(&arguments, &machine);
    assert_eq!(exit, Exit::IncompatibleChoices);
    let error = json!({
        "code": "prerequisite-refused",
        "choice": "nvidia-signed",
        "prerequisite": removal,
    });
    assert_eq!(refusal["errors"], json!([error]));

    // The driver is there, and neither request was confirmed.
    let signed = "/usr/libexec/pixodrome/pixodrome-nvidia-signed check open";
    let plan = plan_json(&[], &machine.command(signed, 0, "")).1;
    let missing = json!({
        "code": "nvidia-key-missing",
        "driver": "nvidia-signed",
        "keys": ["universal-blue-key"],
        "planned_key": null,
        "replaced_by": null,
        "ways": [
            { "code": "sign-driver", "add": ["nvidia-signed"] },
            { "code": "turn-secure-boot-off" },
        ],
        "rebuild_once_accepted": null,
    });
    assert_eq!(plan["warnings"], json!([missing]));
}

#[test]
fn gives_what_is_incompatible_with_a_leftover() {
    let catalogue = r#"
format = 1

[[modification]]
id = "entry"
mode = "auto"
title = ""
windows = ""
check = "test -e entry"
summary = ""
commands = ""

[[leftover]]
id = "foreign"
title = ""
explanation = ""
conflicts = ["entry"]
check = "rpm -q foreign"
"#;
    let plan = |arguments: &[&str], entry| {
        let machine = FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED, catalogue)
            .command("test -e entry", entry, "")
            .command("rpm -q foreign", 0, "");
        plan_json(arguments, &machine).1
    };
    let applied = plan(&[], 0);
    assert_eq!(
        applied["excluded"][0]["reason"],
        json!({ "code": "leftover-incompatible", "leftovers": ["foreign"] })
    );
    assert_eq!(
        applied["warnings"],
        json!([{
            "code": "applied-incompatible-leftover",
            "applied": "entry",
            "leftovers": ["foreign"],
        }])
    );
    let added = plan(&["--add", "entry"], 1);
    assert_eq!(added["retained"][0]["reason"], json!({ "code": "chosen" }));
    assert_eq!(
        added["warnings"],
        json!([{ "code": "leftover-incompatible", "leftover": "foreign", "with": ["entry"] }])
    );
}

#[test]
fn gives_the_modification_that_replaces_a_leftover_or_why_none_does() {
    let leftover = |id: &str, by: &str| {
        format!(
            "[[leftover]]\nid = \"{id}\"\ntitle = \"\"\nexplanation = \"\"\n\
             check = \"check {id}\"\nreplaced_by = \"{by}\"\n"
        )
    };
    let modification = |id: &str, fields: &str| {
        format!(
            "[[modification]]\nid = \"{id}\"\nmode = \"auto\"\ntitle = \"\"\nwindows = \"\"\n\
             summary = \"\"\ncommands = \"\"\ncheck = \"check {id}\"\n{fields}\n"
        )
    };
    let catalogue = [
        "format = 1\n".into(),
        modification("codecs", "when = [\"gpu-amd\"]"),
        modification("phone", ""),
        modification("tuning", ""),
        modification("fonts", ""),
        leftover("old-codecs", "codecs"),
        leftover("old-phone", "phone"),
        leftover("old-tuning", "tuning"),
        leftover("old-fonts", "fonts"),
    ]
    .concat();
    let old = ["old-codecs", "old-phone", "old-tuning", "old-fonts"];
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, &catalogue)
        .pci(&[("0x8086", "0x9a49", "0x030000")]);
    let machine = [&old[..], &["fonts"]]
        .concat()
        .iter()
        .fold(machine, |machine, id| {
            machine.command(&format!("check {id}"), 0, "")
        })
        .other_commands(1);

    let (exit, plan) = plan_json(&["--refuse", "tuning"], &machine);

    assert_eq!(exit, Exit::Success);
    let shown = plan["leftovers"].as_array().unwrap().iter();
    let shown: Vec<_> = shown
        .map(|l| (l["id"].as_str().unwrap(), &l["outcome"], &l["reason"]))
        .collect();
    let left = json!({ "code": "left-in-place" });
    assert_eq!(
        shown,
        [
            (
                "old-codecs",
                &left,
                &json!({
                    "code": "replacement-excluded",
                    "by": "codecs",
                    "reason": { "code": "not-detected", "detections": ["gpu-amd"] },
                })
            ),
            (
                "old-phone",
                &json!({ "code": "replaced", "by": "phone" }),
                &json!({ "code": "replacement-to-run" })
            ),
            (
                "old-tuning",
                &left,
                &json!({
                    "code": "replacement-excluded",
                    "by": "tuning",
                    "reason": { "code": "refused" },
                })
            ),
            (
                "old-fonts",
                &left,
                &json!({ "code": "replacement-done", "by": "fonts" })
            ),
        ]
    );
}

#[test]
fn never_gives_what_identifies_a_person_or_a_machine() {
    const PERSONAL: [&str; 3] = ["alice", "alice-laptop", "SN-12345"];
    const PATH: &str = "/home/alice/alice-laptop/SN-12345.toml";
    let machine = || {
        FakeMachine::fedora("45", "GNOME")
            .file("/etc/hostname", "alice-laptop\n")
            .file("/sys/class/dmi/id/product_serial", "SN-12345\n")
            .env("USER", Some("alice"))
            .env("HOME", Some("/home/alice"))
            .file(
                "/etc/os-release",
                "ID=fedora\nVERSION_ID=45\nPRETTY_NAME=\"alice-laptop SN-12345\"\n",
            )
            .made_by("alice", "alice-laptop", 10, "SN-12345")
            .file("/proc/cpuinfo", "Serial : SN-12345\nflags : avx2\n")
            .file(
                "/proc/self/mounts",
                "/dev/sda1 / btrfs rw 0 0\n/dev/sdb1 /run/media/alice/SN-12345 ext4 rw 0 0\n",
            )
            .file(PATH, &format!("{CATALOGUE}{LEFTOVERS}"))
            .command(
                "flatpak info font-downloader",
                127,
                "bash: line 1: /home/alice/SN-12345: command not found",
            )
            .command("rpm -q lha", 0, "alice-laptop")
            .command("rpm -q unace", 126, "alice")
            .command(
                "check key",
                127,
                "bash: line 1: /home/alice/SN-12345: command not found",
            )
            .command(
                "check phone",
                1,
                "alice@alice-laptop: alice: command not found",
            )
    };
    for (machine, choices, expected) in [
        (machine(), &[][..], Exit::Success),
        (
            machine().env("XDG_CURRENT_DESKTOP", Some("alice:SN-12345:XFCE")),
            &[],
            Exit::Success,
        ),
        (
            machine().unreadable(PATH, ErrorKind::PermissionDenied),
            &[],
            Exit::InvalidCatalogue,
        ),
        (
            machine().file(PATH, "alice alice-laptop SN-12345"),
            &[],
            Exit::InvalidCatalogue,
        ),
        (
            machine().file(
                PATH,
                &CATALOGUE.replace("\"optional\"", "\"alice SN-12345\""),
            ),
            &[],
            Exit::InvalidCatalogue,
        ),
        (
            machine(),
            &["--add", "/home/alice/SN-12345"],
            Exit::WrongUsage,
        ),
    ] {
        let arguments = [&["--catalogue", PATH], choices].concat();
        let (exit, json) = plan_json(&arguments, &machine);
        assert_eq!(exit, expected);
        for personal in PERSONAL {
            assert!(!json.to_string().contains(personal), "{personal} in {json}");
        }
    }
}

#[test]
fn text_and_json_show_the_same_plan() {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, include_str!("../../../modifications.toml"))
        .pci(&[("0x1002", "0x73bf", "0x030000")])
        .command("rpm -q rpm || exit 126\nrpm -q unace", 0, "")
        .command("rpm -q rpm || exit 126\nrpm -q lha", 0, "")
        .other_commands(1);
    let (_, plan) = plan_json(&[], &machine);
    let mut text = Vec::new();
    run(
        &["plan".to_owned()],
        &machine,
        session(None, &mut std::io::empty()),
        &mut text,
        &mut Vec::new(),
    )
    .unwrap();
    let text = String::from_utf8(text).unwrap();

    let mut position = 0;
    for list in ["retained", "excluded"] {
        // The text shows the software that is left out before the rest.
        let mut modifications = plan[list].as_array().unwrap().clone();
        modifications.sort_by_key(|m| list == "excluded" && m["category"] != "software");
        for modification in modifications {
            let id = modification["id"].as_str().unwrap();
            let line = format!("\n   {id}, ");
            let found = text[position..].find(&line);
            position += found.unwrap_or_else(|| panic!("{id} is not in the same place"));
        }
    }
    let count = |list: &str| plan[list].as_array().unwrap().len();
    assert_eq!(
        text.matches("\n   On Windows: ").count(),
        count("retained") + count("excluded")
    );
    let ids: Vec<_> = plan["leftovers"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| &l["id"])
        .collect();
    assert_eq!(ids, ["unace", "lha"]);
    for id in ["unace", "lha"] {
        let found = text[position..].find(&format!("\n   {id}\n"));
        position += found.unwrap_or_else(|| panic!("{id} is not in the same place"));
    }
    assert_eq!(text.matches("\n   Outcome: ").count(), count("leftovers"));
}

#[test]
fn gives_the_own_commands_of_a_leftover_and_whether_they_would_run() {
    let catalogue = r#"
format = 1
modification = []

[[leftover]]
id = "old-headers"
title = "Old Headers"
explanation = "Headers of an older version."
check = "rpm -q old-headers"
action = "replace"
summary = "Installs the current headers."
commands = "dnf swap -y old-headers headers"
removes = ["old-headers"]

[[leftover]]
id = "intel-driver"
title = "Intel Driver"
explanation = "A driver for Intel cards."
check = "rpm -q intel-driver"
action = "remove"
when_none = ["gpu-intel"]
summary = ""
commands = "rpm -e intel-driver"
"#;
    let machine = |vendor| {
        FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED, catalogue)
            .pci(&[(vendor, "0x0412", "0x030000")])
            .command("rpm -q old-headers", 0, "")
            .command("rpm -q intel-driver", 0, "")
    };
    let plan = plan_json(&[], &machine("0x1002")).1;
    assert_eq!(plan["format"], 1);
    assert_eq!(
        plan["leftovers"],
        json!([
            {
                "id": "old-headers",
                "title": "Old Headers",
                "explanation": "Headers of an older version.",
                "outcome": { "code": "replaced", "by": null },
                "reason": { "code": "own-commands-to-run", "absent": [] },
                "summary": "Installs the current headers.",
                "commands": "dnf swap -y old-headers headers",
                "removes": ["old-headers"],
                "to_run": true,
            },
            {
                "id": "intel-driver",
                "title": "Intel Driver",
                "explanation": "A driver for Intel cards.",
                "outcome": { "code": "removed" },
                "reason": { "code": "own-commands-to-run", "absent": ["gpu-intel"] },
                "summary": "",
                "commands": "rpm -e intel-driver",
                "removes": [],
                "to_run": true,
            },
        ])
    );

    let unread =
        machine("0x1002").unreadable_dir("/sys/bus/pci/devices", ErrorKind::PermissionDenied);
    for (arguments, machine, reason) in [
        (
            &[][..],
            machine("0x8086"),
            json!({ "code": "ruled-out", "detections": ["gpu-intel"] }),
        ),
        (
            &[],
            unread,
            json!({ "code": "undetermined-detections", "detections": ["gpu-intel"] }),
        ),
        (
            &["--refuse", "intel-driver"],
            machine("0x1002"),
            json!({ "code": "refused" }),
        ),
    ] {
        let leftover = &plan_json(arguments, &machine).1["leftovers"][1];
        assert_eq!(leftover["outcome"], json!({ "code": "left-in-place" }));
        assert_eq!(leftover["reason"], reason);
        assert_eq!(leftover["commands"], "rpm -e intel-driver");
        assert_eq!(leftover["to_run"], false);
    }
}

#[test]
fn gives_the_repository_that_stays_whole_for_a_leftover() {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, FOREIGN_PACKAGES)
        .command("check codecs", 1, "")
        .command("check foreign-packages", 0, "");
    assert_eq!(
        plan_json(&["--refuse", "codecs"], &machine).1["leftovers"][0]["reason"],
        json!({ "code": "repository-perhaps-filtered", "repository": "Elsewhere", "by": "codecs" })
    );
    assert_eq!(
        plan_json(&[], &machine).1["leftovers"],
        json!([{
            "id": "foreign-packages",
            "title": "Packages from Elsewhere",
            "explanation": "Packages of another repository.",
            "outcome": { "code": "left-in-place" },
            "reason": { "code": "repository-kept-whole", "repository": "Elsewhere" },
            "summary": null,
            "commands": null,
            "removes": null,
            "to_run": false,
        }])
    );
}

const FOREIGN_PACKAGES: &str = r#"
format = 1

[[modification]]
id = "codecs"
mode = "auto"
title = "Codecs"
windows = "Codecs"
check = "check codecs"
summary = ""
commands = "install codecs"

[[leftover]]
id = "foreign-packages"
title = "Packages from Elsewhere"
explanation = "Packages of another repository."
check = "check foreign-packages"
keeps_whole = "Elsewhere"
filtered_by = "codecs"
"#;

/// An AMD card and a recent processor, with the real catalogue.
fn machine_for_the_cachyos_kernel() -> FakeMachine {
    let flags = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma \
                 movbe xsave";
    FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, include_str!("../../../modifications.toml"))
        .pci(&[("0x1002", "0x744c", "0x030000")])
        .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
        .other_commands(1)
}

#[test]
fn gives_what_comes_before_the_factory_keys_in_setup_mode() {
    let entry = |plan: &Value, list: &str, id: &str| {
        let mut entries = plan[list].as_array().unwrap().iter();
        entries.find(|entry| entry["id"] == id).unwrap().clone()
    };
    let on = machine_for_the_cachyos_kernel().secure_boot(true, None);
    let plan = plan_json(&[], &on).1;
    assert_eq!(plan["warnings"], json!([]));
    let kernel = entry(&plan, "excluded", "kernel-cachyos-lto");
    let reason = json!({ "code": "key-on-request", "key": "secure-boot-mok" });
    assert_eq!(kernel["reason"], reason);

    let machine = machine_for_the_cachyos_kernel().setup_mode(None);
    let plan = plan_json(&[], &machine).1;
    assert_eq!(plan["detections"]["setup-mode"], "yes");
    assert_eq!(plan["detections"]["secure-boot"], "yes");
    assert_eq!(plan["secure_boot"]["state"], "setup-mode");
    let restore = |erases| {
        json!({
            "code": "turn-secure-boot-back-on",
            "erases": erases,
            "refused": null,
            "rebuild_modules_command": pixodrome_engine::REBUILD_OTHER_MODULES,
        })
    };
    assert_eq!(plan["warnings"], json!([restore(Value::Null)]));
    let kernel = entry(&plan, "excluded", "kernel-cachyos-lto");
    assert_eq!(kernel["reason"], reason);

    // A personal key that the firmware kept.
    let mut leftovers = include_str!("../../../modifications.toml").split("[[leftover]]");
    let former = leftovers
        .find(|l| l.contains("id = \"former-personal-key\""))
        .unwrap();
    let (_, check) = former.split_once("check = '''\n").unwrap();
    let (check, _) = check.split_once("\n'''").unwrap();
    let with_key = machine.personal_key().command(check, 0, "");
    let plan = plan_json(&[], &with_key).1;
    assert_eq!(
        plan["warnings"],
        json!([restore(json!("former-personal-key"))])
    );

    // Its driver, or its kernel, comes first.
    let nvidia = machine_for_the_cachyos_kernel()
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .setup_mode(None);
    let plan = plan_json(&[], &nvidia).1;
    let one = |id: &str| json!({ "id": id, "reason": "restart-first" });
    let not_ready = json!({
        "code": "not-ready-for-secure-boot",
        "modifications": [one("universal-blue-key"), one("nvidia-signed")],
        "refused": null,
        "remove_command": null,
    });
    assert_eq!(plan["warnings"], json!([not_ready]));

    // The kernel itself has to go if the menu starts it in spite of the default one.
    let kernel = machine_for_the_cachyos_kernel().setup_mode(None).command(
        "rpm -q kernel-cachyos-lto",
        0,
        "",
    );
    let refused = ["--refuse", "kernel-fedora-default"];
    let plan = plan_json(&refused, &kernel).1;
    let mut warnings = plan["warnings"].as_array().unwrap().iter();
    let not_ready = warnings.find(|w| w["code"] == "not-ready-for-secure-boot");
    let not_ready = not_ready.unwrap();
    let kernel = json!({ "id": "kernel-cachyos-lto", "reason": "incompatible" });
    let modifications = not_ready["modifications"].as_array().unwrap();
    assert!(modifications.contains(&kernel), "{modifications:?}");
    assert_eq!(not_ready["remove_command"], REMOVE_CACHYOS);
}

const UNIVERSAL_BLUE_KEY_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-mok --trusted /usr/share/pixodrome/keys/ublue-secure-boot.der";

#[test]
fn gives_what_the_entry_for_the_protected_games_waits_for() {
    let list = fake_machine::unknown_mok();
    for (card, performance, protected) in [
        ("0x2b85", "nvidia-driver", "nvidia-signed"),
        ("0x1b81", "nvidia-driver-580xx", "nvidia-signed-580xx"),
    ] {
        // This driver replaces the one of Terra.
        let check = format!(
            "rpm -q akmod-{} {performance}",
            performance.replace("-driver", "")
        );
        let nvidia = machine_for_the_cachyos_kernel()
            .pci(&[("0x10de", card, "0x030000")])
            .dir("/sys/class/tpm", &["tpm0"])
            .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
            .dir("/sys/class/iommu", &["ivhd0"])
            .secure_boot(true, Some(&list))
            .command(&check, 0, "");
        // The driver that is there works: the key of the signed one comes first.
        let first = plan_json(&["--add", protected], &nvidia).1;
        let key_first = json!({
            "code": "local-key-first",
            "key": "universal-blue-key",
            "waiting": [protected, "kernel-fedora-default", "akmods-key-removal"],
            "kept": [performance],
            "refused_driver": null,
            "starts_on": null,
        });
        assert_eq!(first["warnings"], json!([key_first]));
        let nvidia = nvidia.command(UNIVERSAL_BLUE_KEY_CHECK, 0, "");
        let plan = plan_json(&["--add", protected], &nvidia).1;
        let later = json!({
            "code": "eac-entry-later",
            "id": "eac-boot-entry",
            "after": "akmods-key-removal",
            "add": [protected],
        });
        assert_eq!(plan["warnings"], json!([later]));
    }
}

/// The package that has the name of the kernel is empty: removing it leaves the kernel.
const REMOVE_CACHYOS: &str = "sudo dnf remove 'kernel-cachyos*-core' 'kernel-cachyos*-devel'";

#[test]
fn an_expected_restart_is_a_warning_with_its_details() {
    let with_file = |text: &str| {
        let machine = FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED, CATALOGUE)
            .file("/run/pixodrome-restart.json", text)
            .command("check key", 0, "")
            .command("check phone", 1, "");
        let (exit, plan) = plan_json(&[], &machine);
        assert_eq!(exit, Exit::Success);
        let warnings = plan["warnings"].as_array().unwrap();
        let mut warnings = warnings.iter();
        warnings.find(|w| w["code"] == "restart-expected").cloned()
    };
    let recorded = r#"{"modifications":["kernel","driver"],"unfinished":["signature"],
        "mok_screen":{"requests":["enroll","delete"],"code_is_certain":true}}"#;
    assert_eq!(
        with_file(recorded),
        Some(json!({
            "code": "restart-expected",
            "modifications": ["kernel", "driver"],
            "unfinished": ["signature"],
            "mok_screen": { "requests": ["enroll", "delete"], "code_is_certain": true },
        }))
    );
    assert_eq!(
        with_file(r#"{"modifications":["kernel"]}"#),
        Some(json!({
            "code": "restart-expected",
            "modifications": ["kernel"],
            "unfinished": [],
            "mok_screen": null,
        }))
    );
    // Nothing waits, or nothing can tell.
    for nothing in [
        r#"{"modifications":[],"unfinished":["signature"]}"#,
        "",
        "{",
    ] {
        assert_eq!(with_file(nothing), None);
    }
}

#[test]
fn names_what_a_modification_would_undo_before_the_restart() {
    let catalogue = include_str!("../../../modifications.toml");
    let catalogue = pixodrome_engine::load_catalogue(catalogue).unwrap();
    let mut modifications = catalogue.modifications.iter();
    let default = modifications.find(|m| m.id == "kernel-fedora-default");
    let default = default.unwrap().check.as_deref().unwrap().trim();
    let machine = machine_for_the_cachyos_kernel()
        .secure_boot(false, None)
        .command(default, 0, "")
        .file(
            "/run/pixodrome-restart.json",
            r#"{"modifications":["kernel-fedora-default"]}"#,
        );
    let plan = plan_json(&[], &machine).1;
    let mut excluded = plan["excluded"].as_array().unwrap().iter();
    let cachyos = excluded.find(|e| e["id"] == "kernel-cachyos-default");
    let undone = json!(["kernel-fedora-default"]);
    let reason = json!({ "code": "undoes-before-restart", "undone": undone });
    assert_eq!(cachyos.unwrap()["reason"], reason);
}

#[test]
fn gives_the_brand_as_a_code() {
    const ASUS: &str = "ASUSTeK COMPUTER INC.";
    const MSI: &str = "Micro-Star International Co., Ltd.";
    const GIGABYTE: &str = "Gigabyte Technology Co., Ltd.";
    for (vendor, chassis, version, code) in [
        (ASUS, 3, "", json!("asus-desktop")),
        (ASUS, 10, "", json!("asus-laptop")),
        (MSI, 3, "", json!("msi-desktop")),
        (GIGABYTE, 3, "", json!("gigabyte-desktop")),
        ("LENOVO", 10, "ThinkPad T14 Gen 5", json!("thinkpad")),
        ("Framework", 10, "", json!("framework-laptop")),
        ("ASRock", 3, "", Value::Null),
    ] {
        let machine = FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED, CATALOGUE)
            .other_commands(1)
            .made_by(vendor, vendor, chassis, version);
        assert_eq!(plan_json(&[], &machine).1["brand"], code, "{vendor}");
    }
}

#[test]
fn gives_what_secure_boot_changes_as_codes() {
    let kernel = "rpm -q kernel-cachyos-lto";
    let machine = machine_for_the_cachyos_kernel()
        .secure_boot(false, None)
        .command(kernel, 0, "");
    let plan = plan_json(&[], &machine).1;
    let part = &plan["secure_boot"];
    assert_eq!(part["state"], "off");
    let codes = |list: &str| -> Vec<Value> {
        let effects = part[list].as_array().unwrap().iter();
        effects.map(|effect| effect["code"].clone()).collect()
    };
    assert_eq!(
        codes("on"),
        [
            "startup-checked",
            "eac-v2-possible",
            "windows-games-possible",
            "cachyos-on-request",
            "refused-kernels-installed",
        ]
    );
    assert_eq!(part["on"][4]["kernels"], json!(["kernel-cachyos-lto"]));
    assert_eq!(part["on"][4]["cause"], "not-signed");
    let off = [
        "startup-not-checked",
        "eac-v2-impossible",
        "cachyos-without-firmware-step",
    ];
    assert_eq!(codes("off"), off);

    let nvidia = machine_for_the_cachyos_kernel()
        .secure_boot(true, None)
        .pci(&[("0x10de", "0x2b85", "0x030000")]);
    let part = &plan_json(&[], &nvidia).1["secure_boot"];
    assert_eq!(part["state"], "on");
    assert_eq!(part["on"][3]["code"], "cachyos-on-request");
    assert_eq!(part["on"][4]["code"], "protected-games");
    assert_eq!(part["off"][3]["code"], "performance-driver");

    let without_uefi = machine_for_the_cachyos_kernel().dir("/sys/firmware/efi", &[]);
    assert_eq!(plan_json(&[], &without_uefi).1["secure_boot"], Value::Null);

    let plan = plan_json(&[], &machine_for_the_cachyos_kernel().without_secure_boot()).1;
    let part = &plan["secure_boot"];
    assert_eq!(
        (&part["state"], &part["on"]),
        (&json!("unsupported"), &json!([]))
    );
    assert_eq!(part["off"].as_array().unwrap().len(), 3);
    let warnings = plan["warnings"].as_array().unwrap();
    assert!(
        warnings.iter().all(|w| w["code"] != "unsigned-kernels"),
        "{warnings:?}"
    );
}

#[test]
fn gives_what_is_known_of_the_local_key() {
    let key = |machine: FakeMachine| plan_json(&[], &machine).1["secure_boot"]["local_key"].clone();
    let with = |list: &[u8]| machine_for_the_cachyos_kernel().secure_boot(true, Some(list));
    let made_again = |machine: FakeMachine| {
        let machine = machine.bytes(LOCAL_KEY, b"another certificate");
        machine.bytes(FORMER_LOCAL_KEY, LOCAL_CERTIFICATE)
    };
    let enrolled = enrolled_local_key();
    assert_eq!(
        key(machine_for_the_cachyos_kernel().secure_boot(true, None)),
        "absent"
    );
    assert_eq!(key(with(&enrolled).local_key()), "enrolled");
    assert_eq!(key(with(&enrolled)), "unverified");
    assert_eq!(key(made_again(with(&enrolled))), "replaced");
    assert_eq!(key(with(b"not a list")), "undetermined");
}

#[test]
fn gives_the_kernels_that_nothing_signs() {
    let machine = machine_for_the_cachyos_kernel().secure_boot(false, None);
    let plan = plan_json(&["--add", "kernel-cachyos-lto"], &machine).1;
    let warning = json!({ "code": "unsigned-kernels", "kernels": ["kernel-cachyos-lto"] });
    let warnings = plan["warnings"].as_array().unwrap();
    assert!(warnings.contains(&warning), "{warnings:?}");
}

/// An interface receives the CachyOS kernel as one choice, the variant already chosen.
#[test]
fn gives_one_cachyos_kernel_that_is_not_selected() {
    for (card, kernel) in [
        (("0x1002", "0x744c", "0x030000"), "kernel-cachyos-lto"),
        (("0x10de", "0x2b85", "0x030000"), "kernel-cachyos-gcc"),
        (("0x10de", "0x1b81", "0x030000"), "kernel-cachyos-lts"),
    ] {
        let machine = machine_for_the_cachyos_kernel()
            .secure_boot(false, None)
            .pci(&[card]);
        let plan = plan_json(&[], &machine).1;
        let excluded = plan["excluded"].as_array().unwrap().iter();
        let kernels: Vec<_> = excluded
            .filter(|e| e["title"] == "CachyOS Kernel")
            .collect();
        assert_eq!(kernels.len(), 1);
        assert_eq!(kernels[0]["id"], kernel);
        assert_eq!(kernels[0]["reason"], json!({ "code": "not-selected" }));
        assert_eq!(kernels[0]["other_reasons"], json!([]));
        let mut retained = plan["retained"].as_array().unwrap().iter();
        assert!(!retained.any(|r| r["id"].as_str().unwrap().contains("cachyos")));
    }
}

#[test]
fn gives_the_driver_that_the_cachyos_kernel_needs() {
    let catalogue = include_str!("../../../modifications.toml");
    let catalogue = pixodrome_engine::load_catalogue(catalogue).unwrap();
    let mut modifications = catalogue.modifications.iter();
    let signed = modifications.find(|m| m.id == "nvidia-signed").unwrap();
    let machine = machine_for_the_cachyos_kernel()
        .secure_boot(false, None)
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .command(signed.check.as_ref().unwrap(), 0, "");
    let plan = plan_json(&["--add", "kernel-cachyos-gcc"], &machine).1;
    let warning = json!({
        "code": "kernel-needs-driver",
        "kernel": "kernel-cachyos-gcc",
        "applied": "nvidia-signed",
        "add": ["kernel-cachyos-gcc", "nvidia-driver"],
        "installed": [],
    });
    let warnings = plan["warnings"].as_array().unwrap();
    assert!(warnings.contains(&warning), "{warnings:?}");
}

/// What is said of a kernel that stays, by itself or with the state of the firmware.
#[test]
fn gives_what_becomes_of_an_installed_cachyos_kernel() {
    let gcc = "kernel-cachyos-gcc";
    let there = |machine: FakeMachine| machine.command("rpm -q kernel-cachyos", 0, "");
    let nvidia = || machine_for_the_cachyos_kernel().pci(&[("0x10de", "0x2b85", "0x030000")]);
    let signed = "/usr/libexec/pixodrome/pixodrome-nvidia-signed check open";

    let without = there(nvidia()).secure_boot(false, None);
    let without = without.command(signed, 0, "");
    let warning = json!({
        "code": "kernel-without-driver",
        "kernels": [gcc],
        "driver": "nvidia-signed",
    });
    assert_eq!(plan_json(&[], &without).1["warnings"], json!([warning]));

    // The answer about the signature of the kernels, with a former personal key.
    let former = machine_for_the_cachyos_kernel().command("rpm -q kernel-cachyos-lto", 0, "");
    let former = former.secure_boot(true, None).personal_key();
    let former = former.command(FORMER_KEY_KERNELS_CHECK, 126, "");
    let unknown = json!({
        "code": "kernels-unknown",
        "kernels": ["kernel-cachyos-lto"],
        "fedora_default": "left-out",
    });
    let plan = plan_json(&[], &former).1;
    assert_eq!(plan["warnings"][0], unknown, "{plan}");
    // Nor does the part about Secure Boot say that this kernel starts with it, or that it does not.
    let codes = plan["secure_boot"]["on"].as_array().unwrap().iter();
    let codes: Vec<_> = codes.map(|one| one["code"].as_str().unwrap()).collect();
    assert!(!codes.is_empty());
    for code in ["cachyos-signed", "refused-kernels-installed"] {
        assert!(!codes.contains(&code), "{codes:?}");
    }

    let ready = there(machine_for_the_cachyos_kernel())
        .setup_mode(None)
        .command(
            "/usr/libexec/pixodrome/pixodrome-default-kernel check-fedora",
            0,
            "",
        );
    let warnings = plan_json(&[], &ready).1["warnings"].take();
    let refused = json!({ "kernels": [gcc], "cause": "not-signed" });
    assert_eq!(warnings.as_array().unwrap().len(), 1);
    assert_eq!(warnings[0]["refused"], refused, "{warnings}");
}

#[test]
fn gives_what_the_nvidia_cards_cannot_have() {
    let with = |devices: &[&str]| {
        let cards: Vec<_> = devices
            .iter()
            .map(|device| ("0x10de", *device, "0x030000"))
            .collect();
        let machine = machine_for_the_cachyos_kernel().secure_boot(false, None);
        plan_json(&[], &machine.pci(&cards)).1["warnings"].take()
    };
    // A GTX 780.
    assert_eq!(with(&["0x1004"]), json!([{ "code": "nvidia-too-old" }]));
    // A GTX 1070 next to an RTX 5090.
    let two = with(&["0x1b81", "0x2b85"]);
    let codes: Vec<_> = two.as_array().unwrap().iter().map(|w| &w["code"]).collect();
    assert!(codes.contains(&&json!("nvidia-two-series")), "{two}");
}

#[test]
fn gives_the_kernel_that_the_lts_one_supersedes() {
    let machine = machine_for_the_cachyos_kernel()
        .secure_boot(false, None)
        .pci(&[("0x10de", "0x1b81", "0x030000")])
        .command("rpm -q kernel-cachyos", 0, "");
    let plan = plan_json(&["--add", "kernel-cachyos-gcc"], &machine).1;
    let warning = json!({
        "code": "superseded-kernel",
        "installed": "kernel-cachyos-gcc",
        "by": "kernel-cachyos-lts",
        "remove_command": "sudo dnf remove kernel-cachyos-core kernel-cachyos-devel",
    });
    let warnings = plan["warnings"].as_array().unwrap();
    assert!(warnings.contains(&warning), "{warnings:?}");
}

#[test]
fn gives_the_ways_out_of_a_refused_kernel_as_codes() {
    let amd = machine_for_the_cachyos_kernel()
        .secure_boot(true, None)
        .command("rpm -q kernel-cachyos-lto", 0, "");
    let plan = plan_json(&[], &amd).1;
    let kernels = json!(["kernel-cachyos-lto"]);
    let ways = json!([
        { "code": "stay-on-fedora" },
        { "code": "sign-kernels", "add": ["secure-boot-mok"] },
        { "code": "turn-secure-boot-off" },
    ]);
    let warning = json!({
        "code": "refused-kernels",
        "kernels": kernels,
        "cause": "not-signed",
        "fedora_default": "to-run",
        "ways": ways,
        "remove_command": REMOVE_CACHYOS,
    });
    assert_eq!(plan["warnings"], json!([warning]));
    let mut retained = plan["retained"].as_array().unwrap().iter();
    let fedora = retained
        .find(|r| r["id"] == "kernel-fedora-default")
        .unwrap();
    let reason = json!({ "code": "refused-kernels", "kernels": kernels, "cause": "not-signed" });
    assert_eq!(fedora["reason"], reason);
    assert_eq!(fedora["to_run"], true);
    let plan = plan_json(&["--refuse", "kernel-fedora-default"], &amd).1;
    assert_eq!(plan["warnings"][0]["fedora_default"], "left-out");

    let nvidia = machine_for_the_cachyos_kernel()
        .secure_boot(true, None)
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .command("rpm -q kernel-cachyos", 0, "")
        .command("rpm -q akmod-nvidia nvidia-driver && /usr/libexec/pixodrome/pixodrome-driver-kernel check && /usr/libexec/pixodrome/pixodrome-nouveau check && /usr/libexec/pixodrome/pixodrome-default-kernel check", 0, "");
    let plan = plan_json(&[], &nvidia).1;
    let ways = json!([
        { "code": "protected-games", "add": ["nvidia-signed"] },
        { "code": "sign-kernels", "add": ["secure-boot-mok"] },
        { "code": "turn-secure-boot-off" },
    ]);
    assert_eq!(plan["warnings"][0]["ways"], ways);
}

/// An AMD computer without an IOMMU in use, and what the hook of the EAC entry has found.
fn blocked_by(options: &str) -> FakeMachine {
    FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, include_str!("../../../modifications.toml"))
        .pci(&[("0x1002", "0x744c", "0x030000")])
        .secure_boot(true, None)
        .dir("/sys/class/tpm", &["tpm0"])
        .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
        .dir("/sys/class/iommu", &[])
        .dir("/sys/firmware/acpi/tables", &["DSDT", "IVRS"])
        .file(EAC_ENTRY_BLOCKED, options)
        .other_commands(1)
}

fn entry_blocked(plan: &Value) -> Option<&Value> {
    let mut warnings = plan["warnings"].as_array().unwrap().iter();
    warnings.find(|w| w["code"] == "eac-entry-blocked")
}

#[test]
fn names_the_options_that_prevent_the_eac_entry_and_still_retains_it() {
    // One line for each time that it is there, and "tuned" if TuneD gives it.
    let reason = "amd_iommu=off\namd_iommu=off\namd_iommu=off tuned\nlsm=lockdown,yama\n";
    let (_, plan) = plan_json(&[], &blocked_by(reason));
    assert_eq!(
        entry_blocked(&plan),
        Some(&json!({
            "code": "eac-entry-blocked",
            "id": "eac-boot-entry",
            "options": [
                { "option": "amd_iommu=off", "from_tuned": false, "times": 2 },
                { "option": "amd_iommu=off", "from_tuned": true, "times": 1 },
                { "option": "lsm=lockdown,yama", "from_tuned": false, "times": 1 },
            ],
        }))
    );
    // What was found may be old: applying it looks again.
    let retained = plan["retained"].as_array().unwrap();
    let entry = retained.iter().find(|m| m["id"] == "eac-boot-entry");
    assert_eq!(entry.unwrap()["to_run"], true);
}

#[test]
fn does_not_speak_of_the_eac_entry_without_a_reason() {
    for machine in [
        blocked_by(""),
        // Never something else than the options that prevent it.
        blocked_by("root=UUID=x iommu=pt quiet\n"),
        blocked_by("").unreadable(EAC_ENTRY_BLOCKED, ErrorKind::PermissionDenied),
        blocked_by("").unreadable(EAC_ENTRY_BLOCKED, ErrorKind::NotFound),
    ] {
        assert_eq!(entry_blocked(&plan_json(&[], &machine).1), None);
    }
    let refused = ["--refuse", "eac-boot-entry"];
    let (_, plan) = plan_json(&refused, &blocked_by("iommu=off\n"));
    assert_eq!(entry_blocked(&plan), None);
}

/// What the user asked for is never "not selected": this says what it waits for.
#[test]
fn gives_what_a_requested_modification_waits_for() {
    let nvidia = || {
        FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED, include_str!("../../../modifications.toml"))
            .pci(&[("0x10de", "0x2b85", "0x030000")])
            .secure_boot(true, None)
            .dir("/sys/class/tpm", &["tpm0"])
            .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
            .dir("/sys/class/iommu", &["ivhd0"])
            .other_commands(1)
    };
    let reason = |machine: &FakeMachine, options: &[&str], id: &str| {
        let plan = plan_json(options, machine).1;
        let excluded = plan["excluded"].as_array().unwrap().clone();
        let mut excluded = excluded.into_iter().filter(|one| one["id"] == id);
        excluded.next().map(|one| one["reason"].clone())
    };
    // The local key was asked for: it leaves once the MOK screen has confirmed it.
    let restart = r#"{"modifications":["secure-boot-mok"]}"#;
    let games = nvidia()
        .file(EXPECTED_RESTART, restart)
        .command(UNIVERSAL_BLUE_KEY_CHECK, 0, "");
    let asks = ["--add", "nvidia-signed", "--add", "eac-boot-entry"];
    assert_eq!(
        reason(&games, &asks, "eac-boot-entry"),
        Some(json!({ "code": "awaiting-key-removal", "removal": "akmods-key-removal" }))
    );
}
