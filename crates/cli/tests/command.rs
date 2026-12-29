//! What the command prints and returns, on simulated machines.

#[path = "../../engine/tests/fake_machine/mod.rs"]
mod fake_machine;

use std::io::ErrorKind;

use fake_machine::{EAC_ENTRY_BLOCKED, FakeMachine, unknown_mok};
use pixodrome_application::SessionExecutor;
use pixodrome_application::session::{Helper, Restarter};
use pixodrome_cli::{Exit, Session, Terminal, run};
use pixodrome_engine::CommandOutput;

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
}

impl Restarter for NoHelper {
    fn opens_firmware(&self, _: bool) {}

    fn run(&self, _: &[&str]) -> std::io::Result<CommandOutput> {
        panic!("the computer must not restart");
    }
}

fn session(terminal: Option<Terminal>, input: &mut std::io::Empty) -> Session<'_> {
    Session {
        errors_in_terminal: terminal.is_some(),
        terminal,
        input,
        helper: &NoHelper,
        executor: &NoHelper,
        restarter: &NoHelper,
    }
}

const INSTALLED: &str = "/usr/share/pixodrome/modifications.toml";
const REAL_CATALOGUE: &str = include_str!("../../../modifications.toml");

/// The exit code, the standard output and the error output.
fn command(arguments: &[&str], machine: &FakeMachine) -> (Exit, String, String) {
    command_in(None, arguments, machine)
}

/// The same in a terminal, if there is one.
fn command_in(
    terminal: Option<Terminal>,
    arguments: &[&str],
    machine: &FakeMachine,
) -> (Exit, String, String) {
    let arguments: Vec<_> = arguments.iter().map(|a| a.to_string()).collect();
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let exit = run(
        &arguments,
        machine,
        session(terminal, &mut std::io::empty()),
        &mut output,
        &mut errors,
    )
    .unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (exit, text(output), text(errors))
}

const RECENT_PROCESSOR: &str = "flags : cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 \
    abm avx avx2 bmi1 bmi2 f16c fma movbe xsave";

const SMALL_CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "key"
mode = "essential"
guided = true
title = "Personal Key"
notice = "Have your recovery keys at hand."
windows = "Driver signature enforcement"
summary = ""
commands = '''
dnf install -y sbctl
sbctl create-keys
'''

[[modification]]
id = "phone"
mode = "auto"
desktops = ["gnome"]
requires = ["key"]
title = "Phone Integration"
windows = "Phone Link"
summary = "Links your phone to the desktop."
commands = '''
dnf install -y gsconnect
'''
user_commands = '''
gnome-extensions enable gsconnect
'''

[[modification]]
id = "snapshots"
mode = "optional"
default = true
when = ["btrfs"]
requires_if_secure_boot = ["key"]
title = "Snapshots"
notice = "Needs free space."
windows = "System Restore"
summary = ""
commands = '''
dnf install -y btrfs-assistant
'''
"#;

#[test]
fn shows_everything_needed_to_understand_the_plan() {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, SMALL_CATALOGUE)
        .file("/proc/cpuinfo", RECENT_PROCESSOR);

    let (exit, output, errors) = command(&["plan"], &machine);

    assert_eq!(exit, Exit::Success);
    assert_eq!(errors, "");
    assert_eq!(
        output,
        "\
Pixodrome plan for Fedora 45 with GNOME
This only shows what would be done: nothing is changed on the system.

Secure Boot: undetermined. Pixodrome could not read it in the firmware, and assumes nothing.
   If it is on:
   - This computer checks what starts.
   - Games that need Easy Anti-Cheat v2, like Fortnite, can start under Linux.
   - Some games for Windows need it too, like Battlefield 6.
   If it is off:
   - This computer does not check what starts: that removes a protection.
   - Games that need Easy Anti-Cheat v2, like Fortnite, do not start under Linux.
   Decide before applying a plan, because it depends on this. Both are possible: Pixodrome recommends neither, and never changes it itself.

Detected on this computer:
   AMD graphics card: undetermined
   Intel graphics card: undetermined
   recent Intel graphics card: undetermined
   Intel graphics card with OpenCL support: undetermined
   NVIDIA graphics card of the current driver series: undetermined
   NVIDIA graphics card of the 580 driver series: undetermined
   NVIDIA graphics card too old for the drivers: undetermined
   x86-64-v3 processor: yes
   x86-64-v2 processor or newer: yes
   x86-64-v2 processor without v3: no
   UEFI firmware: yes
   Secure Boot: undetermined
   firmware in Setup Mode: undetermined
   personal Secure Boot key in the firmware: undetermined
   TPM 2.0: undetermined
   IOMMU: undetermined
   Btrfs root file system: undetermined
   unknown MOK key: undetermined
   startup menu that starts the default kernel: yes
   CachyOS kernel that the key of this computer can sign: no
   key made on this computer, enrolled as a MOK key: undetermined

Would be applied, in this order (2):

1. Personal Key
   key, essential
   On Windows: Driver signature enforcement
   Why: essential, Pixodrome cannot work without it
   State: to do
   Warning: Have your recovery keys at hand.
   Guided step: this one will need an action from you

2. Phone Integration
   phone, automatic
   On Windows: Phone Link
   Why: made for your desktop, GNOME
   State: to do
   After: key

Would not be applied (1):

-  Snapshots
   snapshots, optional
   On Windows: System Restore
   Why not: Pixodrome could not determine: Btrfs root file system, Secure Boot, firmware in Setup Mode, personal Secure Boot key in the firmware
   With Secure Boot or in Setup Mode, after one of: key
   Warning: Needs free space.

Add --commands to see the exact commands.
"
    );
}

#[test]
fn warns_about_an_nvidia_card_too_old_before_the_plan() {
    let with_card = |device| {
        let machine = FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED, SMALL_CATALOGUE)
            .pci(&[("0x10de", device, "0x030000")]);
        command(&["plan"], &machine).1
    };
    // A GTX 780, then a GTX 1070.
    let output = with_card("0x1004");
    let (before, _) = output.split_once("Would be applied").unwrap();
    assert!(
        before.contains("\nWarning: the NVIDIA graphics card of this computer is too old"),
        "{output}"
    );
    assert!(!with_card("0x1b81").contains("Warning: the NVIDIA"));
}

#[test]
fn separates_the_commands_of_root_from_those_of_the_session() {
    let machine = FakeMachine::fedora("45", "GNOME").file(INSTALLED, SMALL_CATALOGUE);

    let (exit, output, _) = command(&["plan", "--commands"], &machine);

    assert_eq!(exit, Exit::Success);
    assert!(
        output.contains(
            "\
   After: key
   What the commands do: Links your phone to the desktop.
   As administrator:
       dnf install -y gsconnect
   In your session:
       gnome-extensions enable gsconnect
"
        ),
        "{output}"
    );
    assert!(
        output.contains(
            "   As administrator:\n       dnf install -y sbctl\n       sbctl create-keys\n"
        )
    );
}

/// A plan of one modification with these commands, in a terminal.
fn commands_in_terminal(commands: &str, columns: usize, no_color: Option<&str>) -> String {
    let catalogue = format!(
        "format = 1\n[[modification]]\nid = \"some\"\nmode = \"auto\"\ntitle = \"\"\nwindows = \"\"\n\
         summary = \"Does several things, one after the other.\"\ncommands = {QUOTES}\n{commands}\n{QUOTES}\n"
    );
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, &catalogue)
        .env("NO_COLOR", no_color);
    let terminal = Some(Terminal { columns });
    let output = command_in(terminal, &["plan", "--commands"], &machine).1;
    let (_, view) = output.split_once("   What the commands do: ").unwrap();
    let (view, _) = view.split_once("Would not be applied").unwrap();
    // The style of this title.
    let view = view.trim_end_matches("\u{1b}[1;4m");
    view.strip_suffix("\n\n").unwrap().to_owned()
}

const QUOTES: &str = "'''";

/// The text without the codes that style it, which all end with `m`.
fn unstyled(text: &str) -> String {
    let mut parts = text.split("\u{1b}[");
    let first = parts.next().unwrap().to_owned();
    parts.fold(first, |text, part| text + part.split_once('m').unwrap().1)
}

#[test]
fn styles_the_commands_in_a_terminal() {
    let command = |text: &str| format!("\u{1b}[1m{text}\u{1b}[0m");
    let comment = |text: &str| format!("\u{1b}[3m{text}\u{1b}[0m");
    let option = |text: &str| format!("\u{1b}[38;5;32m{text}\u{1b}[0m");
    let string = |text: &str| format!("\u{1b}[38;5;166m{text}\u{1b}[0m");
    for (source, expected) in [
        (
            "dnf install -y 'google-roboto*' # Fonts",
            format!(
                "{} install {} {} {}",
                command("dnf"),
                option("-y"),
                string("'google-roboto*'"),
                comment("# Fonts")
            ),
        ),
        (
            "if ! rpm -q lact; then lact=1 dnf swap a#b lact; fi",
            format!(
                "if ! {} {} lact; then lact=1 {} swap a#b lact; fi",
                command("rpm"),
                option("-q"),
                command("dnf")
            ),
        ),
        (
            "old=\"$(rpm -qa 'nvidia*') #\" && [[ -n $old || a ]] 2>&1 | grep x",
            format!(
                "old={}$({} {} {}){} && [[ {} $old || a ]] 2>&1 | {} x",
                string("\""),
                command("rpm"),
                option("-qa"),
                string("'nvidia*'"),
                string(" #\""),
                option("-n"),
                command("grep")
            ),
        ),
        (
            "case $a in one | two) true ;; *) exit 1 ;; esac; ls",
            format!(
                "case $a in one | two) {} ;; *) {} 1 ;; esac; {}",
                command("true"),
                command("exit"),
                command("ls")
            ),
        ),
        (
            "read a < <(ls)\nlocal b=() c\n{ ls; } 3>&1",
            format!(
                "{} a < <({})\n       {} b=() c\n       {{ {}; }} 3>&1",
                command("read"),
                command("ls"),
                command("local"),
                command("ls")
            ),
        ),
        (
            "cat > file <<'EOF'\n# dnf install\nEOF\nls",
            format!(
                "{} > file <<{}\n       {}\n       EOF\n       {}",
                command("cat"),
                string("'EOF'"),
                string("# dnf install"),
                command("ls")
            ),
        ),
    ] {
        let view = commands_in_terminal(source, 200, None);
        let (_, commands) = view.split_once("As administrator:\n       ").unwrap();
        assert_eq!(commands, expected);
    }
}

#[test]
fn styles_nothing_with_no_color_nor_outside_a_terminal() {
    let source = "dnf install -y 'google-roboto*' # Fonts";
    let plain = commands_in_terminal(source, 200, Some("1"));
    assert!(!plain.contains('\u{1b}'), "{plain}");
    // An empty value does not count: https://no-color.org
    let styled = commands_in_terminal(source, 200, Some(""));
    assert!(styled.contains('\u{1b}'));
    assert_eq!(unstyled(&styled), plain);

    let machine = FakeMachine::fedora("45", "GNOME").file(INSTALLED, SMALL_CATALOGUE);
    let (_, output, _) = command(&["plan", "--commands"], &machine);
    assert!(!output.contains('\u{1b}'), "{output}");
}

#[test]
fn cuts_long_lines_at_the_width_of_the_terminal() {
    let source = "dnf install -y first-font second-font third-font\nif true; then\n    \
                  echo https://example.org/a/very/long/address\nfi";
    let expected = "\
Does several
           things, one after the other.
   As administrator:
       dnf install -y first-font
               second-font third-font
       if true; then
           echo
                   https://example.org/a
                   /very/long/address
       fi";
    assert_eq!(commands_in_terminal(source, 40, Some("1")), expected);
    // The codes take no place.
    assert_eq!(unstyled(&commands_in_terminal(source, 40, None)), expected);
}

#[test]
fn tells_titles_states_and_warnings_apart_at_a_glance() {
    let modification = |id: &str, mode: &str, more: &str| {
        format!(
            "[[modification]]\nid = \"{id}\"\nmode = \"{mode}\"\ntitle = \"The {id}\"\n\
             windows = \"\"\nsummary = \"\"\ncommands = \"install {id}\"\n\
             check = \"check {id}\"\n{more}\n"
        )
    };
    let catalogue = [
        "format = 1\n".to_owned(),
        modification("overlay", "auto", ""),
        modification("fonts", "auto", "guided = true\nnotice = \"Takes: time.\""),
        modification("driver", "auto", "check_reports_updates = true"),
        modification("entry", "auto", "check_needs_root = true"),
    ]
    .concat();
    let machine = |no_color| {
        FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED, &catalogue)
            .command("check overlay", 0, "")
            .command("check fonts", 1, "")
            .command("check driver", 10, "")
            .pci(&[("0x10de", "0x1004", "0x030000")])
            .env("NO_COLOR", no_color)
    };
    let terminal = || Some(Terminal { columns: 10_000 });

    let (_, styled, _) = command_in(terminal(), &["plan"], &machine(None));

    for expected in [
        "\u{1b}[1;4mPixodrome plan for Fedora 45 with GNOME\u{1b}[0m\n",
        "\n\u{1b}[1;4mAlready done, nothing to run (1):\u{1b}[0m\n",
        "\n\u{1b}[1;4mWould be applied, in this order (3):\u{1b}[0m\n",
        "\n\u{1b}[1m1. The fonts\u{1b}[0m\n",
        "   TPM 2.0: \u{1b}[35mundetermined\u{1b}[0m\n",
        "\n\u{1b}[33mWarning\u{1b}[0m: the NVIDIA graphics card of this computer is too old",
        "   \u{1b}[33mWarning\u{1b}[0m: Takes: time.\n",
        "   \u{1b}[7mGuided step\u{1b}[0m: this one",
        "   State: \u{1b}[32malready done\u{1b}[0m\n",
        "   State: \u{1b}[36mto do\u{1b}[0m\n",
        "   State: \u{1b}[36mapplied, an update is available\u{1b}[0m\n",
        "   State: \u{1b}[35mundetermined, only root can check it\u{1b}[0m\n",
    ] {
        assert!(styled.contains(expected), "{expected:?} in {styled}");
    }
    // Without the colours, the words are the same.
    let plain = command(&["plan"], &machine(None)).1;
    assert!(!plain.contains('\u{1b}'));
    assert_eq!(unstyled(&styled), plain);
    let refused = command_in(terminal(), &["plan"], &machine(Some("1"))).1;
    assert_eq!(refused, plain);
}

#[test]
fn styles_an_error_only_in_a_terminal_and_never_the_json() {
    let machine = FakeMachine::fedora("43", "GNOME").env("NO_COLOR", None);
    let terminal = || Some(Terminal { columns: 10_000 });
    let (_, _, plain) = command(&["plan"], &machine);
    let (_, _, styled) = command_in(terminal(), &["plan"], &machine);
    assert!(
        styled.starts_with("\u{1b}[31mNo plan for this computer\u{1b}[0m: "),
        "{styled}"
    );
    assert_eq!(unstyled(&styled), plain);

    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, SMALL_CATALOGUE)
        .env("NO_COLOR", None);
    let json = command(&["plan", "--json"], &machine).1;
    assert_eq!(
        command_in(terminal(), &["plan", "--json"], &machine).1,
        json
    );
}

const SCRIPT: &str = "\
#!/usr/bin/bash
# Installs a signed driver, from an image that is also signed.

dnf install -y driver
";

#[test]
fn names_the_scripts_that_the_commands_call_and_shows_them_whole() {
    const PATH: &str = "/usr/libexec/pixodrome/signed-driver";
    let catalogue = SMALL_CATALOGUE.replace(
        "sbctl create-keys\n",
        &format!("{PATH} install\n{PATH} check || exit 1\n"),
    );
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, &catalogue)
        .file(PATH, SCRIPT)
        .file("system/signed-driver", "# Mine\n")
        .env("NO_COLOR", None);
    let (_, output, _) = command(&["plan", "--commands"], &machine);
    assert!(
        output.contains(
            "check || exit 1
   To read this script of Pixodrome: pixodrome-cli script signed-driver

"
        ),
        "{output}"
    );

    let (exit, output, errors) = command(&["script", "signed-driver"], &machine);
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    assert_eq!(output, SCRIPT);

    let terminal = Some(Terminal { columns: 40 });
    let (_, output, _) = command_in(terminal, &["script", "signed-driver"], &machine);
    assert!(
        output.contains("\n\u{1b}[1mdnf\u{1b}[0m install"),
        "{output}"
    );
    assert_eq!(
        unstyled(&output),
        SCRIPT.replace("an image", "an\n        image")
    );

    let other = ["script", "signed-driver", "--directory", "system"];
    assert_eq!(command(&other, &machine).1, "# Mine\n");
}

#[test]
fn explains_why_it_cannot_show_a_script() {
    let path = "/usr/libexec/pixodrome/none";
    let machine = FakeMachine::fedora("45", "GNOME").unreadable(path, ErrorKind::NotFound);
    let (exit, output, errors) = command(&["script", "none"], &machine);
    assert_eq!((exit, output.as_str()), (Exit::UnreadableScript, ""));
    assert!(
        errors.contains(&format!("Cannot read the script {path}")),
        "{errors}"
    );

    for wrong in [
        &["script"][..],
        &["script", "../../../etc/passwd"],
        &["script", "none", "other"],
        &["script", "none", "--directory"],
    ] {
        let (exit, _, errors) = command(wrong, &machine);
        assert_eq!(exit, Exit::WrongUsage, "{wrong:?}");
        assert!(errors.contains("Usage:"), "{errors}");
    }
}

#[test]
fn every_command_and_script_keeps_its_text_once_styled() {
    let system = concat!(env!("CARGO_MANIFEST_DIR"), "/../../system");
    let mut machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, REAL_CATALOGUE)
        .env("NO_COLOR", None)
        .other_commands(1);
    let mut scripts = Vec::new();
    for entry in std::fs::read_dir(system).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_file() {
            let name = entry.file_name().into_string().unwrap();
            let content = std::fs::read_to_string(entry.path()).unwrap();
            machine = machine.file(&format!("/usr/libexec/pixodrome/{name}"), &content);
            scripts.push(name);
        }
    }
    let wide = || Some(Terminal { columns: 10_000 });
    let (_, plan, _) = command(&["plan", "--commands"], &machine);
    for line in plan.lines() {
        if let Some((_, name)) = line.split_once("pixodrome-cli script ") {
            assert!(scripts.iter().any(|script| script == name), "{name}");
        }
    }
    let (_, styled, _) = command_in(wide(), &["plan", "--commands"], &machine);
    assert_ne!(styled, plan);
    assert_eq!(unstyled(&styled), plan);
    for name in &scripts {
        let plain = command(&["script", name], &machine).1;
        let styled = command_in(wide(), &["script", name], &machine).1;
        assert_ne!(styled, plain, "{name}");
        assert_eq!(unstyled(&styled), plain, "{name}");
    }
}

#[test]
fn shows_what_is_already_done_without_commands_to_run() {
    let modification = |id: &str, fields: &str| {
        format!(
            "[[modification]]\nid = \"{id}\"\ntitle = \"The {id}\"\nwindows = \"None\"\nsummary = \"Installs {id}.\"\ncommands = \"install {id}\"\ncheck = \"check {id}\"\n{fields}\n"
        )
    };
    let auto = "mode = \"auto\"";
    let catalogue = [
        "format = 1\n".to_owned(),
        modification("overlay", auto),
        modification("fonts", auto),
        modification("driver", &format!("{auto}\ncheck_reports_updates = true")),
        modification("entry", &format!("{auto}\ncheck_needs_root = true")),
        modification("steam", "mode = \"optional\"\ndefault = false"),
    ]
    .concat();
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, &catalogue)
        .command("check overlay", 0, "")
        .command("check fonts", 1, "")
        .command("check driver", 11, "")
        .command("check steam", 0, "");

    let (exit, output, _) = command(&["plan", "--commands"], &machine);

    assert_eq!(exit, Exit::Success);
    let plan = &output[output.find("Already done").unwrap()..];
    assert_eq!(
        plan,
        "\
Already done, nothing to run (1):

-  The overlay
   overlay, automatic
   On Windows: None
   Why: useful on every computer
   State: already done

Would be applied, in this order (3):

1. The fonts
   fonts, automatic
   On Windows: None
   Why: useful on every computer
   State: to do
   What the commands do: Installs fonts.
   As administrator:
       install fonts

2. The driver
   driver, automatic
   On Windows: None
   Why: useful on every computer
   State: undetermined, applied, but the network or the update server cannot be reached
   What the commands do: Installs driver.
   As administrator:
       install driver

3. The entry
   entry, automatic
   On Windows: None
   Why: useful on every computer
   State: undetermined, only root can check it
   What the commands do: Installs entry.
   As administrator:
       install entry

Would not be applied (1):

-  The steam
   steam, optional
   On Windows: None
   Why not: optional, not selected at first
   State: already done
"
    );
}

#[test]
fn reads_another_catalogue_on_request() {
    let machine = FakeMachine::fedora("44", "KDE").file("mine.toml", SMALL_CATALOGUE);

    let (exit, output, _) = command(&["plan", "--catalogue", "mine.toml"], &machine);

    assert_eq!(exit, Exit::Success);
    assert!(output.contains("Why not: made for another desktop: GNOME\n"));
}

#[test]
fn explains_each_refusal_with_the_exit_code_of_unsupported_machines() {
    let fedora = || FakeMachine::fedora("45", "GNOME");
    for (machine, explanation) in [
        (
            fedora().file("/run/ostree-booted", ""),
            "Fedora Atomic is not supported",
        ),
        (
            FakeMachine::fedora("43", "GNOME"),
            "Fedora \"43\" is not supported: Pixodrome needs Fedora 44 or 45",
        ),
        (
            FakeMachine::fedora("45", "XFCE"),
            "the \"XFCE\" desktop is not supported: Pixodrome needs GNOME or KDE Plasma",
        ),
    ] {
        // The catalogue is not even read: the fake machine would panic.
        let (exit, output, errors) = command(&["plan"], &machine);
        assert_eq!(exit, Exit::UnsupportedMachine);
        assert_eq!(output, "");
        assert!(errors.contains(explanation), "{errors}");
    }
}

#[test]
fn explains_a_missing_or_broken_catalogue() {
    let machine = FakeMachine::fedora("45", "GNOME").unreadable(INSTALLED, ErrorKind::NotFound);
    let (exit, _, errors) = command(&["plan"], &machine);
    assert_eq!(exit, Exit::InvalidCatalogue);
    assert!(errors.contains(INSTALLED), "{errors}");

    let machine = FakeMachine::fedora("45", "GNOME").file(INSTALLED, "format = ");
    let (exit, _, errors) = command(&["plan"], &machine);
    assert_eq!(exit, Exit::InvalidCatalogue);
    assert!(errors.contains("line 1"), "{errors}");
}

/// Modifications that depend on each other or exclude each other.
const CHOICES_CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "update"
mode = "essential"
title = "Updates"
windows = "Windows Update"
summary = ""
commands = ""

[[modification]]
id = "driver"
mode = "optional"
default = false
conflicts = ["entry"]
title = "Driver"
windows = "Driver"
summary = ""
commands = ""

[[modification]]
id = "cuda"
mode = "optional"
default = false
requires = ["driver"]
title = "Compute"
windows = "CUDA"
summary = ""
commands = ""

[[modification]]
id = "entry"
mode = "auto"
conflicts = ["driver"]
title = "Boot Entry"
windows = "Boot menu"
summary = ""
commands = ""

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = ""
commands = ""
"#;

#[test]
fn follows_the_choices_and_explains_their_consequences() {
    let machine = FakeMachine::fedora("45", "GNOME").file(INSTALLED, CHOICES_CATALOGUE);

    let (exit, output, errors) = command(&["plan", "--add", "cuda", "--refuse", "fonts"], &machine);

    assert_eq!(exit, Exit::Success);
    assert_eq!(errors, "");
    let whys: Vec<_> = output.lines().filter(|l| l.contains("Why")).collect();
    assert_eq!(
        whys,
        [
            "   Why: essential, Pixodrome cannot work without it",
            "   Why: needed by cuda, which you added",
            "   Why: you added it",
            "   Why not: incompatible with driver, which this plan takes first",
            "   Why not: you refused it",
        ]
    );
}

#[test]
fn explains_exclusive_choices_and_what_cannot_be_undone() {
    let modification = |id: &str, fields: &str| {
        format!(
            "[[modification]]\nid = \"{id}\"\ntitle = \"\"\nwindows = \"\"\nsummary = \"\"\ncommands = \"\"\n{fields}\n"
        )
    };
    let member = "mode = \"optional\"\ndefault = false\nchoice = \"driver\"";
    let catalogue = [
        "format = 1\n".to_owned(),
        modification("key", "mode = \"auto\"\non_demand = true"),
        modification("fast", &format!("{member}\ncheck = \"check fast\"")),
        modification("signed", &format!("{member}\ndefault_when = [\"uefi\"]")),
        modification("signing", "mode = \"auto\"\nrequires = [\"key\"]"),
        modification("fonts", "mode = \"auto\"\ncheck = \"check fonts\""),
    ]
    .concat();
    let output = |arguments: &[&str]| {
        let machine = FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED, &catalogue)
            .command("check fast", 0, "")
            .command("check fonts", 0, "");
        let (exit, output, _) = command(&[&["plan"], arguments].concat(), &machine);
        assert_eq!(exit, Exit::Success);
        output
    };

    let kept = output(&[]);
    for line in [
        "Why: already applied, so it stays",
        "Why: needed by signing",
        "Why not: only one of its group is possible, and this plan takes fast",
    ] {
        assert!(kept.contains(&format!("   {line}\n")), "{line}\n{kept}");
    }
    assert!(!kept.contains("Warning"), "{kept}");

    let changed = output(&["--add", "signed", "--refuse", "fonts"]);
    let (before, _) = changed
        .split_once("Already done")
        .unwrap_or_else(|| changed.split_once("Would be applied").unwrap());
    for warning in [
        "Warning: fast is already applied and incompatible with signed, retained below. \
         Pixodrome cannot undo a modification yet: it stays on the system.",
        "Warning: you refused fonts, which is already applied. \
         Pixodrome cannot undo a modification yet: it stays on the system.",
    ] {
        assert!(before.contains(warning), "{changed}");
    }
}

#[test]
fn explains_every_reason_and_an_applied_member_that_stays() {
    let modification = |id: &str, fields: &str| {
        format!(
            "[[modification]]\nid = \"{id}\"\ntitle = \"\"\nwindows = \"\"\nsummary = \"\"\ncommands = \"install {id}\"\n{fields}\n"
        )
    };
    let optional = "mode = \"optional\"\ndefault = false";
    let catalogue = [
        "format = 1\n".to_owned(),
        modification("extra", optional),
        modification("fast", &format!("{optional}\nchoice = \"g\"")),
        modification(
            "signed",
            &format!("{optional}\nchoice = \"g\"\nwhen_none = [\"uefi\"]\ncheck = \"check signed\""),
        ),
        modification(
            "entry",
            "mode = \"auto\"\nwhen = [\"gpu-amd\"]\nrequires = [\"extra\"]\nrequires_any = [\"extra\"]",
        ),
    ]
    .concat();
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, &catalogue)
        .pci(&[
            ("0x10de", "0x2b85", "0x030000"),
            ("0x10de", "0x1b81", "0x030000"),
        ])
        .command("check signed", 0, "");

    let (_, output, _) = command(&["plan", "--commands"], &machine);

    for text in [
        "\nWarning: this computer has NVIDIA graphics cards of two driver series, the current one \
         and 580, and only one driver can be installed. The other card gets none from Pixodrome.\n",
        "\nWarning: signed is already applied, but this plan cannot retain it: see why below. It \
         stays on the system, and nothing replaces it unless you add another one of its group.\n",
        "   Why not: it could replace signed, which is already applied, but only if you add it\n",
        "   Why not: not suited to a computer with: UEFI firmware\n   State: already done\n",
        "   Why not: not found on this computer: AMD graphics card\n   \
         Also: it needs extra, not retained\n   \
         Also: it needs one of extra, none retained\n",
        "       install entry\n",
    ] {
        assert!(output.contains(text), "{text}\n{output}");
    }
    // Nothing to run for what is already done, retained or not.
    assert!(!output.contains("install signed"), "{output}");
}

#[test]
fn explains_the_choices_that_it_cannot_follow() {
    for (choices, code, explanation) in [
        (
            &["--add", "driver", "--add", "entry"][..],
            Exit::IncompatibleChoices,
            "driver and entry are incompatible",
        ),
        (
            &["--add", "cuda", "--add", "entry"],
            Exit::IncompatibleChoices,
            "entry and driver (needed by cuda) are incompatible",
        ),
        (
            &["--add", "cuda", "--refuse", "driver"],
            Exit::IncompatibleChoices,
            "cuda needs driver, which you refused",
        ),
        (
            &["--add", "cuda", "--refuse", "cuda"],
            Exit::IncompatibleChoices,
            "cuda is both added and refused",
        ),
        (
            &["--refuse", "update"],
            Exit::WrongUsage,
            "update cannot be refused: it is essential, the other modifications depend on it",
        ),
        (
            &["--add", "typo"],
            Exit::WrongUsage,
            "the catalogue has no modification \"typo\"",
        ),
    ] {
        let machine = FakeMachine::fedora("45", "GNOME").file(INSTALLED, CHOICES_CATALOGUE);
        let (exit, output, errors) = command(&[&["plan"], choices].concat(), &machine);
        assert_eq!(exit, code, "{choices:?}");
        assert_eq!(output, "");
        assert_eq!(
            errors,
            format!("No plan for these choices: {explanation}.\n")
        );
    }
}

#[test]
fn shows_all_the_errors_of_an_inconsistent_catalogue_and_no_plan() {
    let source = SMALL_CATALOGUE
        .replace("default = true\n", "")
        .replace("desktops =", "desktop =");
    let machine = FakeMachine::fedora("45", "GNOME").file(INSTALLED, &source);

    let (exit, output, errors) = command(&["plan"], &machine);

    assert_eq!(exit, Exit::InvalidCatalogue);
    assert_eq!(output, "");
    assert_eq!(
        errors,
        "\
The catalogue /usr/share/pixodrome/modifications.toml is invalid: 2 errors
- phone: unknown field `desktop`
- snapshots: missing `default`: an optional modification must have one
"
    );
}

#[test]
fn explains_its_usage() {
    for arguments in [
        &[][..],
        &["wrong"],
        &["apply", "--json"],
        &["plan", "--yes"],
        &["plan", "--wrong"],
        &["plan", "--catalogue"],
        &["plan", "--add"],
        &["plan", "--refuse"],
    ] {
        let (exit, _, errors) = command(arguments, &FakeMachine::default());
        assert_eq!(exit, Exit::WrongUsage);
        assert!(errors.contains("Usage:"), "{errors}");
    }
    let (exit, output, _) = command(&["--help"], &FakeMachine::default());
    assert_eq!(exit, Exit::Success);
    assert!(output.contains("Usage:"));
}

#[test]
fn exit_codes_are_stable() {
    let codes = [
        Exit::Success,
        Exit::WrongUsage,
        Exit::UnsupportedMachine,
        Exit::IncompatibleChoices,
        Exit::InvalidCatalogue,
        Exit::UnreadableScript,
        Exit::NothingApplied,
        Exit::Incomplete,
    ];
    assert_eq!(codes.map(|exit| exit as u8), [0, 2, 3, 4, 5, 6, 7, 8]);
}

#[test]
fn shows_the_real_catalogue_without_mixing_the_desktops() {
    let gnome_only = ["gsconnect", "gnome-tweaks"];
    let kde_only = ["kde-connect"];
    for (desktop, present, absent) in [
        ("GNOME", &gnome_only[..], &kde_only[..]),
        ("KDE", &kde_only[..], &gnome_only[..]),
    ] {
        let machine = FakeMachine::fedora("45", desktop)
            .file(INSTALLED, REAL_CATALOGUE)
            .other_commands(1);
        let (exit, output, _) = command(&["plan", "--commands"], &machine);
        assert_eq!(exit, Exit::Success);
        let (applied, not_applied) = output.split_once("Would not be applied").unwrap();
        let line = |id: &str| format!("\n   {id}, ");
        for id in present {
            assert!(applied.contains(&line(id)), "{id} with {desktop}");
        }
        for id in absent {
            assert!(!applied.contains(&line(id)), "{id} with {desktop}");
            assert!(not_applied.contains(&line(id)), "{id} with {desktop}");
        }
        // The hardware is hidden: no driver and no kernel.
        for id in ["amd-codecs", "nvidia-driver", "kernel-cachyos-default"] {
            assert!(not_applied.contains(&line(id)), "{id}");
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
fn shows_the_leftovers_and_why_they_stay() {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, &format!("{SMALL_CATALOGUE}{LEFTOVERS}"))
        .command(
            "flatpak info font-downloader",
            127,
            "bash: line 1: flatpak: command not found",
        )
        .command("rpm -q lha", 1, "")
        .command("rpm -q unace", 0, "");

    let (exit, output, _) = command(&["plan"], &machine);

    assert_eq!(exit, Exit::Success);
    let (_, leftovers) = output.split_once("\nLeftovers, ").unwrap();
    assert_eq!(
        leftovers,
        "\
found or undetermined (2):

- Font Downloader
   font-downloader
   Downloads fonts from the web.
   Outcome: left in place
   Why: undetermined, checking it needs flatpak, not installed

- ACE Archives
   unace
   Extracts ACE archives.
   Outcome: left in place
   Why: found, and Pixodrome only reports it

Add --commands to see the exact commands.
"
    );
}

#[test]
fn a_machine_without_leftovers_keeps_the_same_text() {
    let plan = |catalogue: &str| {
        let machine = FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED, catalogue)
            .other_commands(1);
        command(&["plan", "--commands"], &machine)
    };
    let with_leftovers = plan(&format!("{SMALL_CATALOGUE}{LEFTOVERS}"));
    assert_eq!(with_leftovers, plan(SMALL_CATALOGUE));
}

/// An RTX 5090 without Secure Boot, and this answer about the driver of RPM Fusion.
fn with_rpm_fusion_driver(code: i32) -> FakeMachine {
    with_rpm_fusion_driver_and(include_str!("../../../modifications.toml"), code)
}

fn with_rpm_fusion_driver_and(catalogue: &str, code: i32) -> FakeMachine {
    let loaded = pixodrome_engine::load_catalogue(catalogue).unwrap();
    let mut leftovers = loaded.leftovers.iter();
    let leftover = leftovers.find(|l| l.id == "nvidia-rpmfusion").unwrap();
    FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, catalogue)
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(false, None)
        .command(leftover.check.trim(), code, "")
        .other_commands(1)
}

#[test]
fn says_that_the_driver_of_rpm_fusion_stays_and_can_be_changed() {
    let (exit, output, _) = command(&["plan"], &with_rpm_fusion_driver(0));

    assert_eq!(exit, Exit::Success);
    let (plan, leftovers) = output.split_once("\nLeftovers, ").unwrap();
    assert_eq!(
        leftovers,
        "\
found or undetermined (1):

- NVIDIA Driver from RPM Fusion
   nvidia-rpmfusion
   The NVIDIA driver as the RPM Fusion repository packages it. Pixodrome installs other packages.
   Outcome: left in place
   Why: nothing replaces it unless you choose another one yourself, by adding: nvidia-driver or \
nvidia-signed

Add --commands to see the exact commands.
"
    );
    assert!(!output.contains("nouveau"), "{output}");
    let (_, excluded) = plan.split_once("\nWould not be applied").unwrap();
    for line in [
        "Why not: it could replace the leftover nvidia-rpmfusion, left in place, but only if you \
         add it",
        "Why not: it needs nvidia-driver, not retained",
    ] {
        assert!(excluded.contains(&format!("   {line}\n")), "{line}\n{plan}");
    }
    // This machine has neither TPM 2.0 nor IOMMU: the leftover comes second.
    let (_, entry) = excluded.split_once("   eac-boot-entry, ").unwrap();
    let (entry, _) = entry.split_once("\n\n").unwrap();
    let line = "Also: incompatible with these leftovers, found or undetermined: \
                nvidia-rpmfusion";
    assert!(entry.contains(line), "{entry}");
}

#[test]
fn says_what_a_chosen_driver_does_to_a_leftover_that_is_perhaps_there() {
    let outcome = |id: &str, code| {
        let arguments = ["plan", "--add", id];
        // As if the commands of the signed driver were not made for it.
        let real = include_str!("../../../modifications.toml");
        let catalogue = real.replace(
            ", \"nvidia-signed\", \"nvidia-signed-580xx\"]\n# Sa",
            "]\n# Sa",
        );
        assert_ne!(catalogue, real);
        let machine = with_rpm_fusion_driver_and(&catalogue, code);
        let (exit, output, _) = command(&arguments, &machine);
        assert_eq!(exit, Exit::Success);
        assert!(!output.contains("Outcome: left in place"), "{output}");
        output
    };
    let performance = outcome("nvidia-driver", 126);
    let expected = "   Outcome: replaced by nvidia-driver if it is on this computer\n   \
                    Why: undetermined, its check could not run; nvidia-driver would be applied, \
                    and its commands replace it\n";
    assert!(performance.contains(expected), "{performance}");
    for (code, undetermined) in [(0, ""), (126, "undetermined, its check could not run; ")] {
        let signed = outcome("nvidia-signed", code);
        for expected in [
            "\nWarning: Pixodrome does not support switching from the leftover nvidia-rpmfusion, \
             found or undetermined, to nvidia-signed yet. The commands of nvidia-signed are not \
             made for it: they may fail, or leave both on the system.\n"
                .to_owned(),
            format!(
                "   Outcome: uncertain\n   Why: {undetermined}nvidia-signed would be applied, but \
                 Pixodrome does not support replacing this leftover with it yet\n"
            ),
        ] {
            assert!(signed.contains(&expected), "{signed}");
        }
    }
}

#[test]
fn says_that_performance_replaces_the_driver_of_rpm_fusion() {
    let arguments = ["plan", "--add", "nvidia-driver", "--commands"];
    let (exit, output, _) = command(&arguments, &with_rpm_fusion_driver(0));

    assert_eq!(exit, Exit::Success);
    let (plan, leftovers) = output.split_once("\nLeftovers, ").unwrap();
    assert!(
        leftovers.contains(
            "   Outcome: replaced by nvidia-driver\n   \
             Why: nvidia-driver would be applied, and its commands replace it\n"
        ),
        "{leftovers}"
    );
    assert!(plan.contains("--action=remove"), "{plan}");
    // The entry is left out because of the new driver only.
    let (_, entry) = plan.split_once("   eac-boot-entry, ").unwrap();
    let (entry, _) = entry.split_once("\n\n").unwrap();
    assert!(!entry.contains("nvidia-rpmfusion"), "{entry}");
    assert!(entry.contains("incompatible with nvidia-driver"), "{entry}");
}

#[test]
fn says_that_the_signed_driver_lacks_its_key() {
    let signed = "/usr/libexec/pixodrome/pixodrome-nvidia-signed check open";
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, include_str!("../../../modifications.toml"))
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(true, None)
        .other_commands(1)
        .command(signed, 0, "");
    let (exit, output, _) = command(&["plan"], &machine);
    assert_eq!(exit, Exit::Success);
    let warning = "\nWarning: Secure Boot is on, and refuses the NVIDIA driver nvidia-signed, which is \
                   installed: no key that it accepts signs it.";
    assert_eq!(output.matches(warning).count(), 1, "{output}");
    let (_, key) = output.split_once("   universal-blue-key, ").unwrap();
    let (key, _) = key.split_once("\n\n").unwrap();
    assert!(key.contains("needed by nvidia-signed"), "{key}");
    assert!(!output.contains("nouveau"), "{output}");
}

#[test]
fn explains_how_protected_games_removes_the_unknown_key() {
    let machine = with_rpm_fusion_driver(0).secure_boot(true, Some(&unknown_mok()));
    let (_, output, _) = command(&["plan"], &machine);
    let line = "   Why not: not suited to a computer with: unknown MOK key. If you add it, \
                akmods-key-removal comes with it to change that\n";
    assert_eq!(output.matches(line).count(), 1, "{output}");
    // The user can also ask for the removal itself.
    let (_, left_out) = output.split_once("\nWould not be applied").unwrap();
    let removal = "   akmods-key-removal, optional\n";
    assert!(left_out.contains(removal), "{output}");

    let (exit, output, _) = command(&["plan", "--add", "nvidia-signed"], &machine);
    assert_eq!(exit, Exit::Success);
    let (_, to_apply) = output.split_once("\nWould be applied").unwrap();
    let (to_apply, left_out) = to_apply.split_once("\nWould not be applied").unwrap();
    let (_, after_the_driver) = to_apply.split_once("   nvidia-signed, optional\n").unwrap();
    let (_, removal) = after_the_driver
        .split_once("   akmods-key-removal, optional\n")
        .unwrap();
    let (removal, _) = removal.split_once("\n\n").unwrap();
    assert!(removal.contains("   Why: needed by nvidia-signed, which you added\n"));
    // Both requests on one line, in the order that never leaves the machine
    // without a key for its driver.
    let notice = removal.lines().find(|line| line.contains("Warning: "));
    let notice = notice.unwrap();
    let places = [
        "\"Enroll MOK\" first",
        "\"Delete MOK\"",
        "only then \"Reboot\"",
    ]
    .map(|step| {
        notice
            .find(step)
            .unwrap_or_else(|| panic!("{step}: {notice}"))
    });
    assert!(places.is_sorted(), "{notice}");
    assert!(removal.contains("Guided step"), "{removal}");
    let (_, entry) = left_out.split_once("   eac-boot-entry, ").unwrap();
    let (entry, _) = entry.split_once("\n\n").unwrap();
    assert!(entry.contains("unknown MOK key\n"), "{entry}");

    let refusal = [
        "plan",
        "--add",
        "nvidia-signed",
        "--refuse",
        "akmods-key-removal",
    ];
    let (exit, _, error) = command(&refusal, &machine);
    assert_eq!(exit, Exit::IncompatibleChoices);
    let expected = "nvidia-signed needs akmods-key-removal, which you refused";
    assert!(error.contains(expected), "{error}");
}

/// An entry that cannot be with a leftover, and the answers of their checks.
fn entry_next_to_a_leftover(entry: i32) -> FakeMachine {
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
    FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, catalogue)
        .command("test -e entry", entry, "")
        .command("rpm -q foreign", 0, "")
}

#[test]
fn warns_of_what_is_incompatible_with_a_leftover() {
    for (arguments, entry, warning) in [
        (
            &["plan", "--add", "entry"][..],
            1,
            "Warning: the leftover foreign is on this computer and incompatible with entry, \
             retained below. Nothing in this plan is known to replace it.",
        ),
        (
            &["plan"],
            0,
            "Warning: entry is already applied and incompatible with these leftovers: \
             foreign. Pixodrome cannot undo a modification yet: it stays on the system.",
        ),
    ] {
        let (exit, output, _) = command(arguments, &entry_next_to_a_leftover(entry));
        assert_eq!(exit, Exit::Success);
        assert!(output.contains(warning), "{output}");
        assert_eq!(output.matches("Warning").count(), 1, "{output}");
    }
}

#[test]
fn says_which_modification_replaces_a_leftover_or_why_none_does() {
    const REPLACED: &str = r#"
[[leftover]]
id = "old-phone"
title = "Old Phone Integration"
explanation = "An older package."
check = "rpm -q old-phone"
replaced_by = "phone"

[[leftover]]
id = "old-snapshots"
title = "Old Snapshots"
explanation = "Another tool."
check = "rpm -q old-snapshots"
replaced_by = "snapshots"
"#;
    let catalogue = SMALL_CATALOGUE.replace(
        "title = \"Phone Integration\"",
        "title = \"Phone Integration\"\ncheck = \"rpm -q phone\"",
    );
    let leftovers = |arguments: &[&str], phone| {
        let machine = FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED, &format!("{catalogue}{REPLACED}"))
            .file("/proc/self/mounts", "/dev/sda3 / ext4 rw 0 0\n")
            .secure_boot(false, None)
            .command("rpm -q phone", phone, "")
            .command("rpm -q old-phone", 0, "")
            .command("rpm -q old-snapshots", 0, "");
        let (exit, output, _) = command(&[&["plan"], arguments].concat(), &machine);
        assert_eq!(exit, Exit::Success);
        output.split_once("\nLeftovers, ").unwrap().1.to_owned()
    };
    assert_eq!(
        leftovers(&[], 1),
        "\
found or undetermined (2):

- Old Phone Integration
   old-phone
   An older package.
   Outcome: replaced by phone
   Why: phone would be applied, and its commands replace it

- Old Snapshots
   old-snapshots
   Another tool.
   Outcome: left in place
   Why: only snapshots replaces it, which is left out: not found on this computer: Btrfs root file system

Add --commands to see the exact commands.
"
    );
    let refused = "Why: only phone replaces it, which is left out: you refused it\n";
    assert!(leftovers(&["--refuse", "phone"], 1).contains(refused));
    let done = "Why: only phone replaces it, which is already done: its commands would not run\n";
    assert!(leftovers(&[], 0).contains(done));
}

/// Old headers and a driver for Intel cards, both present, next to this card.
fn with_own_commands(vendor: &str) -> FakeMachine {
    const OWN_COMMANDS: &str = r#"
[[leftover]]
id = "old-headers"
title = "Old Headers"
explanation = "Headers of an older version."
check = "rpm -q old-headers"
action = "replace"
summary = "Installs the current headers."
commands = "dnf swap -y old-headers headers"

[[leftover]]
id = "intel-driver"
title = "Intel Driver"
explanation = "A driver for Intel cards."
check = "rpm -q intel-driver"
action = "remove"
when_none = ["gpu-intel"]
summary = "Removes the driver and its tools."
commands = """
rpm -e intel-driver
rpm -e intel-tools"""
"#;
    FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, &format!("{SMALL_CATALOGUE}{OWN_COMMANDS}"))
        .pci(&[(vendor, "0x0412", "0x030000")])
        .command("rpm -q old-headers", 0, "")
        .command("rpm -q intel-driver", 0, "")
}

#[test]
fn shows_the_commands_of_a_leftover_like_those_of_a_modification() {
    let leftovers = |arguments: &[&str], vendor| {
        let machine = with_own_commands(vendor);
        let (exit, output, _) = command(&[&["plan"], arguments].concat(), &machine);
        assert_eq!(exit, Exit::Success);
        output.split_once("\nLeftovers, ").unwrap().1.to_owned()
    };
    assert_eq!(
        leftovers(&["--commands"], "0x1002"),
        "\
found or undetermined (2):

- Old Headers
   old-headers
   Headers of an older version.
   Outcome: replaced
   Why: its own commands would replace it
   What the commands do: Installs the current headers.
   As administrator:
       dnf swap -y old-headers headers

- Intel Driver
   intel-driver
   A driver for Intel cards.
   Outcome: removed
   Why: not found on this computer: Intel graphics card; its own commands would remove it
   What the commands do: Removes the driver and its tools.
   As administrator:
       rpm -e intel-driver
       rpm -e intel-tools
"
    );
    assert!(!leftovers(&[], "0x1002").contains("rpm -e"));

    let stays =
        "Outcome: left in place\n   Why: this computer may use it, with: Intel graphics card";
    assert!(leftovers(&[], "0x8086").contains(stays));
    let refused = "Outcome: left in place\n   Why: you refused its own commands\n";
    let text = leftovers(&["--refuse", "intel-driver"], "0x1002");
    assert!(text.contains(refused), "{text}");
    assert!(text.contains("Outcome: replaced\n"), "{text}");
}

#[test]
fn says_that_an_unread_card_keeps_a_leftover_in_place() {
    let machine = with_own_commands("0x1002")
        .unreadable_dir("/sys/bus/pci/devices", ErrorKind::PermissionDenied);
    let (_, output, _) = command(&["plan"], &machine);
    let why = "Why: this computer may use it, Pixodrome could not determine: Intel graphics card\n";
    assert!(output.contains(why), "{output}");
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

#[test]
fn shows_that_a_repository_stays_whole_for_a_leftover() {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, FOREIGN_PACKAGES)
        .command("check codecs", 1, "")
        .command("check foreign-packages", 0, "");
    let refused = command(&["plan", "--refuse", "codecs"], &machine).1;
    let perhaps_not = "   Why: found, but Pixodrome may already limit the Elsewhere repository, \
                       which blocks their updates: only codecs lifts this limit, and it is left \
                       out\n";
    assert!(refused.contains(perhaps_not), "{refused}");
    let output = command(&["plan"], &machine).1;
    let (_, leftovers) = output.split_once("\nLeftovers, ").unwrap();
    assert_eq!(
        leftovers,
        "\
found or undetermined (1):

- Packages from Elsewhere
   foreign-packages
   Packages of another repository.
   Outcome: left in place
   Why: found, so Pixodrome does not limit the Elsewhere repository: a filter would block their updates

Add --commands to see the exact commands.
"
    );
}

#[test]
fn explains_the_risk_of_the_setup_mode_on_a_dell() {
    let flags = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma \
                 movbe xsave";
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, include_str!("../../../modifications.toml"))
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
        .other_commands(1)
        .secure_boot(true, None)
        .made_by("Dell Inc.", "Dell Inc.", 3, "");
    let (_, output, _) = command(
        &[
            "plan",
            "--add",
            "nvidia-driver",
            "--refuse",
            "secure-boot-mok",
        ],
        &machine,
    );
    let (before, left_out) = output.split_once("\nWould not be applied").unwrap();
    for text in [
        "\nWarning: secure-boot-key is left out, with what needs it: nvidia-driver, ",
        "black screen",
        "--add secure-boot-key",
    ] {
        assert!(before.contains(text), "{text}\n{output}");
    }
    assert!(!before.contains("--firmware-setup"), "{output}");
    let (_, driver) = left_out.split_once("nvidia-driver, optional").unwrap();
    let why = "   Why not: enrolling secure-boot-key could keep this Dell computer from starting";
    assert!(
        driver.split_once("\n\n").unwrap().0.contains(why),
        "{driver}"
    );

    let (_, output, _) = command(
        &["plan", "--add", "secure-boot-key", "--add", "nvidia-driver"],
        &machine,
    );
    let (_, risk) = output
        .split_once("\nWarning: you added secure-boot-key")
        .unwrap();
    let (risk, _) = risk
        .split_once("\nWarning: secure-boot-key is to come later")
        .unwrap();
    assert!(risk.contains("black screen"), "{output}");
}

#[test]
fn explains_the_steps_of_the_setup_mode() {
    let flags = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma \
                 movbe xsave";
    let machine = || {
        FakeMachine::fedora("45", "GNOME")
            .file(INSTALLED, include_str!("../../../modifications.toml"))
            .pci(&[("0x1002", "0x744c", "0x030000")])
            .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
            .other_commands(1)
    };
    // Nothing invites to these steps before a request.
    let (_, output, _) = command(&["plan"], &machine().secure_boot(true, None));
    assert!(!output.contains("erasing its platform key"), "{output}");
    let why = "Why not: with Secure Boot, it needs secure-boot-mok, which you confirm on a blue screen \
               at the next start. It only comes if you add it, in two passes: the key, then this";
    assert!(output.contains(why), "{output}");

    let key = ["--add", "secure-boot-key"];
    let added = [&["plan", "--add", "kernel-cachyos-lto"], &key[..]].concat();
    let (exit, output, _) = command(&added, &machine().secure_boot(true, None));
    assert_eq!(exit, Exit::Success);
    // What the user asked for is not among what is left out.
    let title = "\nTo come later, once the firmware is in Setup Mode (";
    let (before, later) = output.split_once(title).unwrap();
    let (later, left_out) = later.split_once("\nWould not be applied").unwrap();
    let warning = "\nWarning: secure-boot-key is to come later, with what needs it: \
                   kernel-cachyos-lto, kernel-cachyos-signing, ";
    assert!(before.contains(warning), "{output}");
    for step in [
        "BitLocker",
        "systemctl reboot --firmware-setup",
        "with the same options, or choose \"CachyOS\" when it asks what you want to do",
    ] {
        assert!(before.contains(step), "{step}\n{output}");
    }
    for id in ["secure-boot-key, automatic", "kernel-cachyos-lto, optional"] {
        assert!(!before.contains(id), "{output}");
        assert!(!left_out.contains(id), "{output}");
        let (_, entry) = later.split_once(id).unwrap();
        let (entry, _) = entry.split_once("\n\n").unwrap_or((entry, ""));
        let why = "   Why later: secure-boot-key can only be enrolled while the firmware is in \
                   Setup Mode, see the warning above";
        assert!(entry.contains(why), "{entry}");
    }

    let (exit, output, _) = command(&added, &machine().setup_mode(None));
    assert_eq!(exit, Exit::Success);
    assert!(!output.contains(title), "{output}");
    assert!(!output.contains("depends on what you want"), "{output}");
    let (before, _) = output.split_once("\nWould not be applied").unwrap();
    assert!(before.contains("secure-boot-key, automatic"), "{output}");
    let nothing = "\nInformation: Secure Boot stays off at least until the computer restarts with your \
                   personal key, secure-boot-key. There is nothing to do in the firmware settings";
    assert!(before.contains(nothing), "{output}");
    assert!(before.contains("run Pixodrome again"), "{output}");
    assert!(!before.contains("--firmware-setup"), "{output}");
}

#[test]
fn shows_both_usages_in_setup_mode() {
    let setup_mode = || modern_machine().setup_mode(None);
    let (exit, output, _) = command(&["plan"], &setup_mode());
    assert_eq!(exit, Exit::Success);
    let start = "\nInformation: the firmware is in Setup Mode, and what comes next depends on what you \
                 want to do. Until you choose, Pixodrome does not create a key of your own, and brings \
                 neither the CachyOS kernel nor another NVIDIA driver. What you can do, as you prefer:\n   ";
    let play = "- play the games that need Easy Anti-Cheat v2, like Fortnite. No key of your own is \
                created. Once this plan is applied, restore the factory keys in the firmware \
                settings, then turn Secure Boot on. To choose this: --add eac-boot-entry;\n   ";
    let cachyos = "- use CachyOS. This plan creates a key of your own, and installs the CachyOS \
                   kernel, signed with it. Do not restore the factory keys: that would leave the \
                   Setup Mode. To choose this: --add kernel-cachyos-lto;\n   ";
    let end = "Pixodrome recommends neither.\n";
    let expected = format!("{start}{play}{cachyos}{end}");
    assert!(output.contains(&expected), "{output}");
    let (before, left_out) = output.split_once("\nWould not be applied").unwrap();
    assert!(before.contains("eac-boot-entry, optional"), "{output}");
    assert!(
        before.contains("first restore the factory keys"),
        "{output}"
    );
    let (_, kernel) = left_out.split_once("kernel-cachyos-lto, optional").unwrap();
    let why =
        "Why not: with Secure Boot, it needs secure-boot-key, which the firmware only accepts";
    assert!(
        kernel.split_once("\n\n").unwrap().0.contains(why),
        "{kernel}"
    );
    // Once chosen, the usual steps are left alone.
    let (_, output, _) = command(&["plan", "--add", "eac-boot-entry"], &setup_mode());
    assert!(!output.contains("depends on what you want"), "{output}");
    assert!(
        output.contains("first restore the factory keys"),
        "{output}"
    );

    // A usage that is not possible is not proposed.
    let without_tpm = setup_mode().dir("/sys/class/tpm", &[]);
    let (_, output, _) = command(&["plan"], &without_tpm);
    assert!(output.contains(&format!("{start}{cachyos}")), "{output}");
}

#[test]
fn says_in_setup_mode_that_no_cachyos_kernel_comes_with_an_nvidia_card() {
    let machine = modern_machine()
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .setup_mode(None);
    let (_, output, _) = command(&["plan"], &machine);
    for text in [
        "To choose this: --add eac-boot-entry --add nvidia-signed;",
        "- use CachyOS. With your NVIDIA card, this only brings the driver \"Performance\", signed \
         with a key of your own, without the CachyOS kernel: with this card, it is not possible \
         once Secure Boot is on. Games that need Easy Anti-Cheat v2 refuse to start with this \
         driver. To choose this: --add nvidia-driver;",
        "this plan has no NVIDIA driver",
    ] {
        assert!(output.contains(text), "{text}\n{output}");
    }
    assert!(!output.contains("installs the CachyOS kernel"), "{output}");
    let (before, _) = output.split_once("\nWould not be applied").unwrap();
    for id in ["secure-boot-key, ", "nvidia-driver, ", "nvidia-signed, "] {
        assert!(!before.contains(id), "{id}\n{output}");
    }
}

#[test]
fn says_in_setup_mode_that_an_unknown_key_puts_the_protected_games_in_two_passes() {
    let list = fake_machine::unknown_mok();
    let nvidia = modern_machine().pci(&[("0x10de", "0x2b85", "0x030000")]);
    let machine = nvidia.setup_mode(Some(&list));
    let (_, output, _) = command(&["plan"], &machine);
    for play in [
        "- play the games that need Easy Anti-Cheat v2, like Fortnite. No key of your own is \
         created. It takes two passes, because these games refuse the unknown MOK key of this \
         computer. ",
        "turn Secure Boot on. To choose this: --add nvidia-signed;\n",
    ] {
        assert!(output.contains(play), "{output}");
    }
    assert!(!output.contains("does not come yet"), "{output}");

    let (_, output, _) = command(&["plan", "--add", "nvidia-signed"], &machine);
    assert!(!output.contains("depends on what you want"), "{output}");
    let later = "\nInformation: eac-boot-entry, the startup entry for the games that need Easy Anti-Cheat v2, does \
                 not come yet: ";
    assert!(output.contains(later), "{output}");

    // Without an NVIDIA card, only the removal is to choose.
    let (_, output, _) = command(&["plan"], &modern_machine().setup_mode(Some(&list)));
    for play in [
        "computer. This plan asks to remove the key of akmods, and no other one. After it, restart, ",
        "turn Secure Boot on. To choose this: --add akmods-key-removal;\n",
    ] {
        assert!(output.contains(play), "{output}");
    }
    assert!(!output.contains("This plan has the NVIDIA"), "{output}");
}

/// An AMD card, a recent processor and all that Easy Anti-Cheat v2 needs.
fn modern_machine() -> FakeMachine {
    let flags = "cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma \
                 movbe xsave";
    FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED, include_str!("../../../modifications.toml"))
        .pci(&[("0x1002", "0x744c", "0x030000")])
        .file("/proc/cpuinfo", &format!("flags : {flags}\n"))
        .dir("/sys/class/tpm", &["tpm0"])
        .file("/sys/class/tpm/tpm0/tpm_version_major", "2\n")
        .dir("/sys/class/iommu", &["ivhd0"])
        .other_commands(1)
}

/// What the plan says of Secure Boot, before anything else.
fn secure_boot_part(machine: &FakeMachine) -> String {
    let (exit, output, _) = command(&["plan"], machine);
    assert_eq!(exit, Exit::Success);
    let (part, _) = output.split_once("\nDetected on this computer:").unwrap();
    let (_, part) = part
        .split_once("nothing is changed on the system.\n")
        .unwrap();
    part.into()
}

#[test]
fn starts_with_what_secure_boot_changes() {
    assert_eq!(
        secure_boot_part(&modern_machine().secure_boot(true, None)),
        "
Secure Boot is on.
   Now that it is on:
   - This computer checks what starts.
   - Games that need Easy Anti-Cheat v2, like Fortnite, can start under Linux.
   - Some games for Windows need it too, like Battlefield 6.
   - The kernel is the one of Fedora. The CachyOS kernel only comes in addition, if you ask for it, once you \
have confirmed a key made on this computer, on a blue screen at the next start.
   If you turn it off:
   - This computer no longer checks what starts: that removes a protection.
   - Games that need Easy Anti-Cheat v2, like Fortnite, do not start under Linux.
   - The CachyOS kernel only comes in addition, if you ask for it, without a step in the firmware settings.
   About the CachyOS kernel: it may improve responsiveness when the processor is very busy. No gain in frames \
per second is demonstrated.
   Decide before applying a plan, because it depends on this. Both are possible: Pixodrome recommends neither, \
and never changes it itself.
"
    );
    let nvidia = modern_machine()
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(false, None);
    assert_eq!(
        secure_boot_part(&nvidia),
        "
Secure Boot is off.
   Now that it is off:
   - This computer does not check what starts: that removes a protection.
   - Games that need Easy Anti-Cheat v2, like Fortnite, do not start under Linux.
   - The CachyOS kernel only comes in addition, if you ask for it, without a step in the firmware settings.
   - Pixodrome chooses the NVIDIA driver \"Performance\".
   If you turn it on:
   - This computer checks what starts.
   - Games that need Easy Anti-Cheat v2, like Fortnite, can start under Linux.
   - Some games for Windows need it too, like Battlefield 6.
   - The kernel is the one of Fedora. The CachyOS kernel only comes in addition, if you ask for it, once you \
have confirmed a key made on this computer, on a blue screen at the next start.
   - Pixodrome chooses the NVIDIA driver \"Protected Games\".
   About the CachyOS kernel: it may improve responsiveness when the processor is very busy. No gain in frames \
per second is demonstrated.
   Decide before applying a plan, because it depends on this. Both are possible: Pixodrome recommends neither, \
and never changes it itself.
"
    );
}

#[test]
fn says_what_secure_boot_would_change_without_assuming_its_state() {
    let kernel = "rpm -q kernel-cachyos-lto";
    let unreadable = modern_machine()
        .dir("/sys/class/tpm", &[])
        .command(kernel, 0, "");
    let part = secure_boot_part(&unreadable);
    let start = "\nSecure Boot: undetermined. Pixodrome could not read it in the firmware, and assumes nothing.\n   \
                 If it is on:\n   - ";
    assert!(part.starts_with(start), "{part}");
    assert!(part.contains("\n   If it is off:\n   - "), "{part}");
    let missing =
        "can start under Linux. But they also need this, not found on this computer: TPM 2.0.\n";
    assert!(part.contains(missing), "{part}");
    // The personal key could not be read either: it has perhaps signed this kernel.
    assert!(!part.contains("not signed for Secure Boot"), "{part}");
    let list = unknown_mok();
    let unknown = secure_boot_part(&modern_machine().secure_boot(true, Some(&list)));
    let refused = "But they refuse the unknown MOK key of this computer.\n";
    assert!(unknown.contains(refused), "{unknown}");
    let setup = secure_boot_part(&modern_machine().setup_mode(None));
    let start = "\nSecure Boot is off: the firmware is in Setup Mode.\n   Now that it is off:\n";
    assert!(setup.starts_with(start), "{setup}");
    let without_uefi = modern_machine().dir("/sys/firmware/efi", &[]);
    assert_eq!(secure_boot_part(&without_uefi), "");
}

#[test]
fn does_not_say_what_secure_boot_would_change_if_the_firmware_does_not_have_it() {
    let machine = modern_machine().without_secure_boot();
    assert_eq!(
        secure_boot_part(&machine),
        "
The firmware of this computer does not have Secure Boot.
   Without it:
   - This computer does not check what starts: that removes a protection.
   - Games that need Easy Anti-Cheat v2, like Fortnite, do not start under Linux.
   - The CachyOS kernel only comes in addition, if you ask for it, without a step in the firmware settings.
   About the CachyOS kernel: it may improve responsiveness when the processor is very busy. No gain in frames \
per second is demonstrated.
"
    );
    let (_, output, _) = command(&["plan"], &machine);
    assert!(!output.contains("turn Secure Boot on"), "{output}");
}

#[test]
fn a_terminal_gets_the_same_words_on_lines_that_fit() {
    let machine = modern_machine()
        .secure_boot(false, None)
        .env("NO_COLOR", Some("1"));
    let (_, whole, _) = command(&["plan"], &machine);
    let terminal = Some(Terminal { columns: 60 });
    let (_, output, _) = command_in(terminal, &["plan"], &machine);
    let words = |text: &str| -> Vec<String> { text.split_whitespace().map(Into::into).collect() };
    assert_eq!(words(&output), words(&whole));
    for line in output.lines() {
        // An address is not cut.
        let is_one_word = line.trim_start().split(' ').count() == 1;
        assert!(is_one_word || line.chars().count() <= 60, "{line}");
    }
    let cut = "\n   - This computer does not check what starts: that removes\n     a protection.\n";
    assert!(output.contains(cut), "{output}");
}

#[test]
fn says_which_option_prevents_the_eac_entry_and_what_is_at_stake() {
    let machine = modern_machine()
        .secure_boot(true, None)
        .file(EAC_ENTRY_BLOCKED, "iommu=off\nlsm=yama\n");

    let (exit, output, _) = command(&["plan"], &machine);

    assert_eq!(exit, Exit::Success);
    assert!(
        output.contains(
            "\nWarning: a startup option prevented the EAC entry the last time that Pixodrome \
             looked. iommu=off prevents the EAC entry. It often works around a hardware fault: \
             Pixodrome does not remove it. Without it, the entry can be made, but that fault may \
             come back. If you no longer need it, \
             sudo grubby --update-kernel=ALL --remove-args=iommu=off removes it from every entry. \
             lsm=yama prevents the EAC entry, because it leaves BPF out. Pixodrome does not \
             remove it. Without it, the entry can be made, but the security modules that it turns \
             off may come back. If you no longer need it, \
             sudo grubby --update-kernel=ALL --remove-args=lsm=yama removes it from every entry. This may have changed \
             since: applying eac-boot-entry looks again.\n"
        ),
        "{output}"
    );
    let (_, commands) = output.split_once("Would be applied").unwrap();
    assert!(commands.contains("eac-boot-entry"), "{output}");
}
