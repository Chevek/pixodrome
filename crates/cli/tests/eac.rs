//! What `pixodrome-cli eac` prints and returns, on simulated machines. The JSON is
//! described in `docs/eac-json.md`: a change of it here is a change of the format.

#[path = "../../engine/tests/fake_machine/mod.rs"]
mod fake_machine;

use std::io::ErrorKind;

use fake_machine::{FakeMachine, unknown_mok};
use pixodrome_application::SessionExecutor;
use pixodrome_application::session::{Helper, Restart, Restarter};
use pixodrome_cli::{Exit, Session, Terminal, run};
use serde_json::{Value, json};

/// The check never starts the root helper, and changes nothing.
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
    fn restart(&self, _: Restart) -> std::io::Result<()> {
        panic!("the computer must not restart");
    }
}

/// The exit code, the standard output and the error output.
fn eac_in(
    terminal: Option<Terminal>,
    arguments: &[&str],
    machine: &FakeMachine,
) -> (Exit, String, String) {
    let arguments = ["eac"].iter().chain(arguments);
    let arguments: Vec<_> = arguments.map(|a| a.to_string()).collect();
    let (mut output, mut errors) = (Vec::new(), Vec::new());
    let session = Session {
        errors_in_terminal: terminal.is_some(),
        terminal,
        input: &mut std::io::empty(),
        helper: &NoHelper,
        executor: &NoHelper,
        restarter: &NoHelper,
    };
    let exit = run(&arguments, machine, session, &mut output, &mut errors).unwrap();
    let text = |bytes| String::from_utf8(bytes).unwrap();
    (exit, text(output), text(errors))
}

fn eac(machine: &FakeMachine) -> (Exit, String) {
    let (exit, output, errors) = eac_in(None, &[], machine);
    assert_eq!(errors, "");
    (exit, output)
}

fn eac_json(machine: &FakeMachine) -> (Exit, Value) {
    let (exit, output, errors) = eac_in(None, &["--json"], machine);
    assert_eq!(errors, "");
    (exit, serde_json::from_str(&output).unwrap())
}

/// The condition with this code, or this startup option.
fn condition(machine: &FakeMachine, code: &str) -> Value {
    let (_, document) = eac_json(machine);
    let conditions = document["conditions"].as_array().unwrap();
    let is_it = |c: &&Value| c["code"] == code || c["argument"] == code;
    conditions.iter().find(is_it).unwrap().clone()
}

const CMDLINE: &str = "/proc/cmdline";
const CPUINFO: &str = "/proc/cpuinfo";
const EFIVARS: &str = "/sys/firmware/efi/efivars";
const IOMMU: &str = "/sys/class/iommu";
const KEXEC: &str = "/proc/sys/kernel/kexec_load_disabled";
const LOCKDOWN: &str = "/sys/kernel/security/lockdown";
const LSM: &str = "/sys/kernel/security/lsm";
const PCR_7: &str = "/sys/class/tpm/tpm0/pcr-sha256/7";
const TPM: &str = "/sys/class/tpm";
const TPM_VERSION: &str = "/sys/class/tpm/tpm0/tpm_version_major";
const WITNESS: &str = "/var/lib/pixodrome/eac-boot-entry";

const ARGUMENTS: &str = "lockdown=integrity iommu.passthrough=0 intel_iommu=on \
    module.sig_enforce=1 sysctl.kernel.kexec_load_disabled=1";
const NOT_ZERO: &str = "65CAF8DD1E0EA7A6347B635D2B379C93B9A1351EDC2AFC3ECDA700E234EB3068\n";
const ZERO: &str = "0000000000000000000000000000000000000000000000000000000000000000\n";

/// A computer with an AMD processor, started on the EAC entry, that has everything.
fn ready() -> FakeMachine {
    FakeMachine::fedora("45", "GNOME")
        .secure_boot(true, None)
        .dir(TPM, &["tpm0"])
        .file(TPM_VERSION, "2\n")
        .dir("/sys/class/tpm/tpm0", &["pcr-sha256", "tpm_version_major"])
        .file(PCR_7, NOT_ZERO)
        .file(CMDLINE, &started_with(ARGUMENTS))
        .file(CPUINFO, "vendor_id\t: AuthenticAMD\nflags\t\t: fpu\n")
        .file(LOCKDOWN, "none [integrity] confidentiality\n")
        .file(KEXEC, "1\n")
        .dir(IOMMU, &["ivhd0"])
        .file(
            LSM,
            "lockdown,capability,yama,selinux,bpf,landlock,ipe,ima,evm",
        )
        .file(WITNESS, "")
}

fn started_with(options: &str) -> String {
    format!("BOOT_IMAGE=(hd0,gpt2)/vmlinuz root=UUID=1234-secret ro rhgb quiet {options}\n")
}

/// The same computer, on its usual entry, which has no option for the check.
fn usual_startup() -> FakeMachine {
    ready().file(CMDLINE, &started_with(""))
}

#[test]
fn the_json_has_every_condition_in_order() {
    let (exit, document) = eac_json(&ready());

    let argument = |argument, without_effect| {
        json!({
            "code": "argument",
            "state": "met",
            "argument": argument,
            "without_effect": without_effect,
        })
    };
    assert_eq!(
        document,
        json!({
            "format": 1,
            "result": "eac",
            // Nothing is said of the signatures yet, so not everything can be met.
            "overall": "undetermined",
            "is_other_startup": false,
            "entry_installed": "yes",
            "conditions": [
                { "code": "secure-boot", "state": "met", "secure_boot": "on" },
                { "code": "mok-keys", "state": "met" },
                { "code": "kernel-signature", "state": "undetermined", "reason": "not-checked" },
                { "code": "tpm2", "state": "met" },
                { "code": "measured-boot", "state": "met" },
                argument("lockdown=integrity", false),
                argument("iommu.passthrough=0", false),
                argument("intel_iommu=on", true),
                argument("sysctl.kernel.kexec_load_disabled=1", false),
                { "code": "contrary-options", "state": "met", "options": [] },
                { "code": "lockdown", "state": "met" },
                { "code": "kexec-disabled", "state": "met" },
                { "code": "iommu", "state": "met", "announced": "yes" },
                { "code": "bpf-lsm", "state": "met" },
                { "code": "module-signatures", "state": "undetermined", "reason": "not-checked" },
            ],
        })
    );
    assert_eq!(exit, Exit::EacNotReady);
}

#[test]
fn says_first_that_this_is_not_the_eac_entry() {
    let (exit, output) = eac(&usual_startup());

    assert_eq!(exit, Exit::EacNotReady);
    assert_eq!(
        output,
        "\
EAC check for Fedora 45 with GNOME
This only reads the startup in progress: nothing is changed on the system.

This startup is not the EAC entry. It is installed: restart, choose \"Fedora (Easy Anti-Cheat)\" in the startup menu, then run this check again.

Known conditions of Easy Anti-Cheat v2:
- Secure Boot on, outside Setup Mode: met
- Only recognised MOK keys: met
- Kernel signed by a recognised key: undetermined
   Pixodrome does not check this yet.
- TPM 2.0: met
- Startup measured in the TPM: met
- Startup option lockdown=integrity: not met
   The EAC entry has it.
- Startup option iommu.passthrough=0: not met
   The EAC entry has it.
- Startup option intel_iommu=on: not met
   It has no effect on this computer, whose processor is from AMD, but the guide of Epic asks for it. The EAC entry has it.
- Startup option sysctl.kernel.kexec_load_disabled=1: not met
   The EAC entry has it.
- No contrary startup option: met
- Kernel lockdown at the integrity level: met
- Kexec disabled: met
- IOMMU active: met
- BPF among the active security modules: met
- Loaded modules signed by a recognised key: undetermined
   Pixodrome does not check this yet.

Result: 4 known conditions are not met, and 2 are undetermined.
"
    );
}

#[test]
fn says_to_add_the_entry_when_it_is_not_installed() {
    let without = usual_startup().unreadable(WITNESS, ErrorKind::NotFound);
    let (_, output) = eac(&without);
    assert!(
        output.contains(
            "This startup is not the EAC entry, which is not installed. To add it, run \
             pixodrome-cli apply --add eac-boot-entry\n\nKnown"
        ),
        "{output}"
    );
    assert_eq!(eac_json(&without).1["entry_installed"], "no");

    let unknown = usual_startup().unreadable(WITNESS, ErrorKind::PermissionDenied);
    let (_, output) = eac(&unknown);
    assert!(
        output.contains("Pixodrome could not find out whether it is installed"),
        "{output}"
    );
    assert_eq!(eac_json(&unknown).1["entry_installed"], "undetermined");

    // Nothing is said of an entry that this may be.
    let (_, output) = eac(&ready());
    assert!(!output.contains("not the EAC entry"), "{output}");
    let unreadable = ready().unreadable(CMDLINE, ErrorKind::PermissionDenied);
    let (_, output) = eac(&unreadable);
    assert!(!output.contains("not the EAC entry"), "{output}");
}

#[test]
fn an_option_that_blocks_the_entry_comes_before_adding_it() {
    let machine = usual_startup()
        .unreadable(WITNESS, ErrorKind::NotFound)
        .file(CMDLINE, &started_with("iommu=off lsm=lockdown,yama"));

    let (_, output) = eac(&machine);

    assert!(
        output.contains(
            "This startup is not the EAC entry, which is not installed. A startup option \
             prevents it: see below. Without that option, to add the entry, run \
             pixodrome-cli apply --add eac-boot-entry\n"
        ),
        "{output}"
    );
    assert!(
        output.contains(
            "- No contrary startup option: not met\n   \
             iommu=off prevents the EAC entry. It often works around a hardware fault: Pixodrome \
             does not remove it. Without it, the entry can be made, but that fault may come back. \
             If you no longer need it, sudo grubby --update-kernel=ALL --remove-args=iommu \
             removes it.\n   \
             lsm=lockdown,yama prevents the EAC entry, because it leaves BPF out. Pixodrome does \
             not remove it. Without it, the entry can be made, but the security modules that it \
             turns off may come back. If you no longer need it, \
             sudo grubby --update-kernel=ALL --remove-args=lsm removes it.\n"
        ),
        "{output}"
    );
}

/// Neither a promise nor a verdict on the games.
#[test]
fn never_says_compatible() {
    for machine in [ready(), usual_startup()] {
        let (_, output) = eac(&machine);
        assert!(!output.to_lowercase().contains("compatib"), "{output}");
    }
    let (_, output) = eac(&ready());
    assert!(
        output.ends_with(
            "\nResult: no known condition is missing, but 2 are undetermined. Epic may change its \
             rules: this does not promise that a game starts.\n"
        ),
        "{output}"
    );
}

#[test]
fn each_condition_can_be_missing_or_unreadable() {
    let denied = ErrorKind::PermissionDenied;
    let secure_boot = "SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
    let secure_boot = format!("{EFIVARS}/{secure_boot}");
    let without = |argument: &str| {
        let others = ARGUMENTS.replace(argument, "");
        ready().file(CMDLINE, &started_with(&others))
    };
    let cases = [
        (
            "secure-boot",
            ready().secure_boot(false, None),
            ready().unreadable(&secure_boot, denied),
        ),
        (
            "mok-keys",
            ready().secure_boot(true, Some(&unknown_mok())),
            // Cut in the middle.
            ready().secure_boot(true, Some(&unknown_mok()[..20])),
        ),
        (
            "tpm2",
            ready().file(TPM_VERSION, "1\n"),
            ready().unreadable(TPM_VERSION, denied),
        ),
        (
            "measured-boot",
            ready().file(PCR_7, ZERO),
            ready().unreadable(PCR_7, denied),
        ),
        (
            "lockdown=integrity",
            without("lockdown=integrity"),
            ready().unreadable(CMDLINE, denied),
        ),
        (
            "iommu.passthrough=0",
            without("iommu.passthrough=0"),
            ready().unreadable(CMDLINE, denied),
        ),
        (
            "intel_iommu=on",
            without("intel_iommu=on"),
            ready().unreadable(CMDLINE, denied),
        ),
        (
            "sysctl.kernel.kexec_load_disabled=1",
            without("sysctl.kernel.kexec_load_disabled=1"),
            ready().unreadable(CMDLINE, denied),
        ),
        (
            "contrary-options",
            ready().file(CMDLINE, &started_with("iommu=pt")),
            ready().unreadable(CMDLINE, denied),
        ),
        (
            "lockdown",
            ready().file(LOCKDOWN, "[none] integrity confidentiality\n"),
            ready().unreadable(LOCKDOWN, ErrorKind::NotFound),
        ),
        (
            "kexec-disabled",
            ready().file(KEXEC, "0\n"),
            ready().unreadable(KEXEC, ErrorKind::NotFound),
        ),
        (
            "iommu",
            ready()
                .dir(IOMMU, &[])
                .dir("/sys/firmware/acpi/tables", &["FACP"]),
            ready().unreadable_dir(IOMMU, denied),
        ),
        (
            "bpf-lsm",
            ready().file(LSM, "lockdown,capability,yama,selinux"),
            ready().unreadable(LSM, ErrorKind::NotFound),
        ),
    ];
    for (code, missing, unreadable) in cases {
        assert_eq!(condition(&ready(), code)["state"], "met", "{code}");

        assert_eq!(condition(&missing, code)["state"], "missing", "{code}");
        let (exit, document) = eac_json(&missing);
        assert_eq!(document["overall"], "missing", "{code}");
        assert_eq!(exit, Exit::EacNotReady);

        let unknown = condition(&unreadable, code);
        assert_eq!(unknown["state"], "undetermined", "{code}");
        assert_eq!(unknown["reason"], "unreadable", "{code}");
        let (exit, document) = eac_json(&unreadable);
        assert_eq!(document["overall"], "undetermined", "{code}");
        assert_eq!(exit, Exit::EacNotReady);
    }
}

#[test]
fn a_stricter_lockdown_is_not_the_expected_one() {
    let machine = ready().file(LOCKDOWN, "none integrity [confidentiality]\n");
    assert_eq!(condition(&machine, "lockdown")["state"], "missing");
}

#[test]
fn tells_how_to_turn_on_secure_boot_in_each_case() {
    for (machine, state, advice) in [
        (
            ready().secure_boot(false, None),
            json!("off"),
            "Run pixodrome-cli apply and answer c",
        ),
        (
            ready().setup_mode(None),
            json!("setup-mode"),
            "restore the factory keys, then turn Secure Boot on",
        ),
        (
            ready().without_secure_boot(),
            json!("unsupported"),
            "does not have Secure Boot",
        ),
        (
            ready().dir("/sys/firmware/efi", &[]),
            Value::Null,
            "did not start in UEFI mode",
        ),
    ] {
        let found = condition(&machine, "secure-boot");
        assert_eq!(found["state"], "missing");
        assert_eq!(found["secure_boot"], state);
        let (_, output) = eac(&machine);
        assert!(output.contains(advice), "{advice}: {output}");
    }
}

/// The options that contradict those of Epic, in this startup, and whether each one
/// prevents the EAC entry.
fn contrary_options(options: &str) -> Vec<(String, bool)> {
    let options = started_with(&format!("{ARGUMENTS} {options}"));
    let found = condition(&ready().file(CMDLINE, &options), "contrary-options");
    let found = found["options"].as_array().unwrap();
    let option = |o: &Value| {
        let blocks = o["blocks_entry"].as_bool().unwrap();
        (o["option"].as_str().unwrap().to_owned(), blocks)
    };
    found.iter().map(option).collect()
}

#[test]
fn names_the_contrary_options() {
    for (option, blocks_entry) in [
        ("iommu=pt", false),
        ("iommu=soft,pt", false),
        ("iommu.passthrough=1", false),
        ("lockdown=confidentiality", false),
        ("iommu=off", true),
        ("amd_iommu=off", true),
        ("intel_iommu=off", true),
        ("lsm=lockdown,yama,selinux", true),
    ] {
        let found = [(option.to_owned(), blocks_entry)];
        assert_eq!(contrary_options(option), found);
        assert_eq!(
            contrary_options(&format!("mitigations=auto {option} nosmt")),
            found
        );
        let expected = if option.starts_with("lsm=") { 1 } else { 2 };
        let twice = contrary_options(&format!("{option} {option}"));
        assert_eq!(twice.len(), expected, "{option}");
    }
    for option in [
        "iommu=pt2",
        "iommu=soft",
        "iommu.passthrough=10",
        "amd_iommu=pgtbl_v1",
        "intel_iommu=on,sm_on",
        "lsm=lockdown,yama,selinux,bpf",
        // The last one is in force.
        "lsm=lockdown lsm=lockdown,bpf",
        "iommu",
    ] {
        assert_eq!(contrary_options(option), [], "{option}");
    }
}

#[test]
fn explains_intel_iommu_on_an_amd_computer_only() {
    let intel = usual_startup()
        .file(CPUINFO, "vendor_id\t: GenuineIntel\nflags\t\t: fpu\n")
        .dir(IOMMU, &[])
        .dir("/sys/firmware/acpi/tables", &["DMAR"]);

    // The one of AMD needs no option.
    let amd = condition(&usual_startup(), "intel_iommu=on");
    assert_eq!(amd["state"], "missing");
    assert_eq!(amd["without_effect"], true);
    assert_eq!(condition(&usual_startup(), "iommu")["state"], "met");

    // The firmware announces the one of Intel, which Fedora leaves off.
    assert_eq!(condition(&intel, "intel_iommu=on")["without_effect"], false);
    let found = condition(&intel, "iommu");
    assert_eq!(found["state"], "missing");
    assert_eq!(found["announced"], "yes");
    let (_, output) = eac(&intel);
    assert!(!output.contains("AMD, but"), "{output}");
    assert!(
        output.contains("This computer has one, but it is not in use."),
        "{output}"
    );
}

#[test]
fn does_not_ask_for_signed_modules_by_an_option() {
    let options = ARGUMENTS.replace("module.sig_enforce=1", "");
    let (_, document) = eac_json(&ready().file(CMDLINE, &started_with(&options)));
    assert_eq!(document, eac_json(&ready()).1);
    assert!(!document.to_string().contains("sig_enforce"));
}

#[test]
fn the_json_hides_the_rest_of_the_startup_line() {
    let machine = ready().file(CMDLINE, &started_with("iommu=pt user=alice"));
    let text = eac_json(&machine).1.to_string();
    assert!(text.contains("iommu=pt"));
    for private in ["alice", "secret", "UUID", "BOOT_IMAGE", "quiet"] {
        assert!(!text.contains(private), "{private}");
    }
}

#[test]
fn refuses_an_unsupported_machine_like_the_plan() {
    let machine = FakeMachine::fedora("43", "GNOME");

    let (exit, output, errors) = eac_in(None, &[], &machine);
    assert_eq!((exit, output.as_str()), (Exit::UnsupportedMachine, ""));
    assert_eq!(
        errors,
        "No EAC check for this machine: Fedora \"43\" is not supported: Pixodrome needs Fedora 44 \
         or 45.\n"
    );

    let (exit, document) = eac_json(&machine);
    assert_eq!(exit, Exit::UnsupportedMachine);
    assert_eq!(
        document,
        json!({
            "format": 1,
            "result": "unsupported-machine",
            "errors": [{ "code": "unsupported-version", "found": "43", "supported": [44, 45] }],
        })
    );
}

#[test]
fn refuses_an_unknown_option_and_describes_itself() {
    let (exit, output, errors) = eac_in(None, &["--json", "--add"], &ready());
    assert_eq!((exit, output.as_str()), (Exit::WrongUsage, ""));
    assert!(errors.starts_with("pixodrome-cli: unknown option \"--add\" for eac\n"));

    let (exit, help, _) = eac_in(None, &["--help"], &ready());
    assert_eq!(exit, Exit::Success);
    assert!(help.contains("pixodrome-cli eac [--json]"), "{help}");
}

#[test]
fn the_colours_only_repeat_the_words() {
    let terminal = Some(Terminal { columns: 10_000 });
    let machine = |no_color| usual_startup().env("NO_COLOR", no_color);
    let (_, plain) = eac(&usual_startup());

    let (_, without_colours, _) = eac_in(terminal, &[], &machine(Some("1")));
    assert_eq!(without_colours, plain);

    let (_, mut coloured, _) = eac_in(terminal, &[], &machine(None));
    assert!(coloured.contains("intel_iommu=on: \x1b[31mnot met\x1b[0m"));
    for code in ["1;4", "31", "32", "35", "0"] {
        coloured = coloured.replace(&format!("\x1b[{code}m"), "");
    }
    assert_eq!(coloured, plain);
}
