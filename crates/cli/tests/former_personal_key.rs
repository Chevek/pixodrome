//! The personal key of an older Pixodrome: what the text and the JSON say at each step on the way
//! to the local key, with the real catalogue, on a simulated computer.

mod harness;

use harness::fake_computer::FakeComputer;
use harness::fake_computer::fake_machine::{FakeMachine, enrolled_local_key};
use harness::run_command;
use pixodrome_cli::Exit;
use pixodrome_engine::{
    Catalogue, DRIVER_SIGNATURE_CHECK, EXPECTED_RESTART, FORMER_KEY_KERNELS_CHECK,
    INSTALLED_CATALOGUE, load_catalogue,
};
use serde_json::{Value, json};

const REAL_CATALOGUE: &str = include_str!("../../../modifications.toml");
const RADEON: (&str, &str) = ("0x1002", "0x744c");
const RTX_5090: (&str, &str) = ("0x10de", "0x2b85");
const ASK: &[&str] = &["--add", "secure-boot-mok"];
const KERNEL: &[&str] = &["kernel-cachyos-lto", "kernel-cachyos-default"];
/// Without the kernels, akmods only takes the default one and the one in use.
const MODULES: &str =
    r#"for k in /usr/src/kernels/*; do sudo akmods --force --rebuild --kernels "${k##*/}"; done"#;
const DO_NOT_RESTORE: &str = "Do not restore the factory keys in the firmware settings yet";

fn check(catalogue: &Catalogue, id: &str) -> String {
    let mut modifications = catalogue.modifications.iter();
    if let Some(modification) = modifications.find(|m| m.id == id) {
        return modification.check.clone().unwrap();
    }
    let mut leftovers = catalogue.leftovers.iter();
    leftovers.find(|l| l.id == id).unwrap().check.clone()
}

/// The firmware has the personal key, and these are there.
fn with_key(card: (&str, &str), is_on: bool, is_confirmed: bool, there: &[&str]) -> FakeMachine {
    let catalogue = load_catalogue(REAL_CATALOGUE).unwrap();
    let local_key = enrolled_local_key();
    let mut machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, REAL_CATALOGUE)
        .file(
            "/proc/cpuinfo",
            "flags : cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 abm avx avx2 bmi1 bmi2 f16c fma \
             movbe xsave\n",
        )
        .pci(&[(card.0, card.1, "0x030000")])
        .secure_boot(is_on, is_confirmed.then_some(&local_key[..]))
        .personal_key()
        .other_commands(1)
        .command("/usr/libexec/pixodrome/pixodrome-driver-key check", 0, "")
        .command(DRIVER_SIGNATURE_CHECK, 0, "");
    if there.iter().any(|id| id.starts_with("kernel-cachyos")) {
        machine = machine.command(FORMER_KEY_KERNELS_CHECK, 0, "");
    }
    if there.contains(&KERNEL[0]) {
        machine = machine.dir("/boot", &["vmlinuz-7.4.0-1.cachyos1.lto.fc45.x86_64"]);
    }
    let mut there = Vec::from(there);
    there.push("former-personal-key");
    if is_confirmed {
        machine = machine.local_key();
        there.push("secure-boot-mok");
    }
    there.iter().fold(machine, |machine, id| {
        machine.command(&check(&catalogue, id), 0, "")
    })
}

fn text(machine: FakeMachine, options: &[&str]) -> String {
    let arguments = [&["plan"], options].concat();
    let computer = FakeComputer::new(machine);
    let (exit, output, errors) = run_command(None, &computer, &arguments, "");
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    let mut lines = output.lines();
    let told = "Information: the firmware has a personal key";
    let line = lines.find(|line| line.starts_with(told));
    let line = line.unwrap_or_else(|| panic!("{output}")).to_owned();
    assert!(
        output.contains("- Personal Secure Boot Key in the Firmware\n   former-personal-key\n")
    );
    assert!(
        line.contains("Pixodrome converts nothing by itself"),
        "{line}"
    );
    line
}

fn json(machine: FakeMachine, options: &[&str]) -> Value {
    let arguments = [&["plan", "--json"], options].concat();
    let (exit, output, _) = run_command(None, &FakeComputer::new(machine), &arguments, "");
    assert_eq!(exit, Exit::Success);
    let plan: Value = serde_json::from_str(&output).unwrap();
    let leftovers = plan["leftovers"].as_array().unwrap();
    assert!(leftovers.iter().any(|l| l["id"] == "former-personal-key"));
    let mut warnings = plan["warnings"].as_array().unwrap().iter();
    let warning = warnings.find(|w| w["code"] == "former-personal-key");
    warning.unwrap().clone()
}

fn expected(signed: &[&str], next: Value) -> Value {
    json!({
        "code": "former-personal-key",
        "leftover": "former-personal-key",
        "signed": signed,
        "next": next,
        "rebuild_modules_command": MODULES,
    })
}

#[test]
fn each_step_of_a_cachyos_kernel_says_what_comes_next() {
    let on = || with_key(RADEON, true, false, KERNEL);
    let lto = &["kernel-cachyos-lto"];
    let says = |line: &str, texts: &[&str]| {
        for text in texts {
            assert!(line.contains(text), "{text}\n{line}");
        }
    };

    let refused = "Secure Boot would then refuse kernel-cachyos-lto";
    let add = "with these options added: --add secure-boot-mok";
    let games = "Easy Anti-Cheat v2, like Fortnite, refuse the new key";
    says(&text(on(), &[]), &[DO_NOT_RESTORE, refused, add, games]);
    let ask = json!({ "code": "ask-for-local-key", "add": ["secure-boot-mok"] });
    assert_eq!(json(on(), &[]), expected(lto, ask));

    let confirm = "confirm it on the blue screen at the next start";
    says(&text(on(), ASK), &[DO_NOT_RESTORE, refused, confirm]);
    let confirm = json!({ "code": "confirm-local-key" });
    assert_eq!(json(on(), ASK), expected(lto, confirm));

    let confirmed = || with_key(RADEON, true, true, KERNEL);
    let signs = "kernel-cachyos-local-signing signs the CachyOS kernels with it";
    says(&text(confirmed(), &[]), &[DO_NOT_RESTORE, refused, signs]);
    let sign = json!({ "code": "sign-kernels" });
    assert_eq!(json(confirmed(), &[]), expected(lto, sign));

    let there = [KERNEL, &["kernel-cachyos-local-signing"]].concat();
    let signed = || with_key(RADEON, true, true, &there);
    let line = text(signed(), &[]);
    let modules = &format!("then run, in bash: {MODULES}.");
    says(
        &line,
        &[
            "You can leave it, or restore the factory keys",
            "BitLocker",
            modules,
        ],
    );
    assert!(!line.contains("Do not restore"), "{line}");
    let restore = json!({ "code": "restore-factory-keys" });
    assert_eq!(json(signed(), &[]), expected(&[], restore));

    // The user goes back to the protected games: the other key leaves.
    let back = &["--add", "akmods-key-removal"];
    let leave = "Leave this personal key there";
    says(&text(signed(), back), &[DO_NOT_RESTORE, refused, leave]);
    let keep = json!({ "code": "keep-it" });
    assert_eq!(json(signed(), back), expected(lto, keep));
}

#[test]
fn without_secure_boot_the_factory_keys_stay_away() {
    let off = || with_key(RADEON, false, false, KERNEL);
    let line = text(off(), &[]);
    assert!(line.contains(DO_NOT_RESTORE), "{line}");
    let first = "Run pixodrome-cli apply and answer that you want to change Secure Boot";
    assert!(line.contains(first), "{line}");
    let turn_on = json!({ "code": "turn-secure-boot-on" });
    assert_eq!(json(off(), &[]), expected(&["kernel-cachyos-lto"], turn_on));
}

#[test]
fn with_protected_games_the_kernel_that_would_stop_is_named() {
    let there = &["nvidia-signed", "universal-blue-key", "kernel-cachyos-gcc"];
    let line = text(with_key(RTX_5090, true, false, there), &[]);
    let stops = "Without this personal key, Secure Boot refuses kernel-cachyos-gcc";
    assert!(line.contains(stops), "{line}");
    assert!(!line.contains("Do not restore"), "{line}");
}

#[test]
fn a_driver_is_built_again_by_the_user() {
    let machine = || with_key(RTX_5090, true, true, &["nvidia-driver"]);
    let command = "sudo /usr/libexec/pixodrome/pixodrome-driver-key rebuild-local";
    let line = text(machine(), &[]);
    assert!(
        line.contains(&format!("sign it with this key: {command}.")),
        "{line}"
    );
    let rebuild = json!({ "code": "rebuild-driver", "command": command });
    assert_eq!(json(machine(), &[]), expected(&["nvidia-driver"], rebuild));
}

/// Pixodrome was updated between the application of an older version and its restart.
#[test]
fn what_an_older_pixodrome_left_to_a_restart_is_still_told() {
    let expected = r#"{ "modifications": ["secure-boot-key", "kernel-cachyos-signing"] }"#;
    let there = with_key(RADEON, false, false, &["kernel-cachyos-lto"]);
    let computer = FakeComputer::new(there.file(EXPECTED_RESTART, expected));
    let (exit, output, errors) = run_command(None, &computer, &["plan"], "");
    assert_eq!((exit, errors.as_str()), (Exit::Success, ""));
    let told = "secure-boot-key, kernel-cachyos-signing";
    assert!(output.contains(told), "{output}");

    // An interface or a script may still ask for them.
    let options = ["plan", "--add", "secure-boot-key"];
    let (exit, _, errors) = run_command(None, &computer, &options, "");
    assert_eq!(exit, Exit::WrongUsage);
    let unknown = "the catalogue has no modification \"secure-boot-key\"";
    assert!(errors.contains(unknown), "{errors}");
}
