//! What `pixodrome-cli eac` prints and returns, on simulated machines. The JSON is
//! described in `docs/eac-json.md`: a change of it here is a change of the format.

#[path = "../../engine/tests/fake_machine/mod.rs"]
mod fake_machine;

use std::io::ErrorKind;

use fake_machine::{FakeMachine, unknown_mok};
use pixodrome_application::session::{Asked, Helper, Restarter};
use pixodrome_application::{SessionExecutor, StepFile};
use pixodrome_cli::{Exit, Session, Terminal, run};
use pixodrome_engine::CommandOutput;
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
        forget_typed: &|| (),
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
const KERNEL: &str = "/boot/vmlinuz-7.3.9-300.fc45.x86_64";
const LOADED: &str = "/proc/modules";
const WITNESS: &str = "/var/lib/pixodrome/eac-boot-entry";
const TUNED: &str = "/etc/tuned/bootcmdline";

const ARGUMENTS: &str = "lockdown=integrity iommu.passthrough=0 intel_iommu=on \
    sysctl.kernel.kexec_load_disabled=1";
const NOT_ZERO: &str = "65CAF8DD1E0EA7A6347B635D2B379C93B9A1351EDC2AFC3ECDA700E234EB3068\n";
const ZERO: &str = "0000000000000000000000000000000000000000000000000000000000000000\n";

/// Prints who signed each loaded module.
const SIGNERS: &str = "cut -d' ' -f1 /proc/modules | xargs -r modinfo 2>/dev/null | \
    grep -E '^(filename|name|sig_id|signer):'";
/// What the certificates of two real kernels say: Fedora signs with a key that its
/// authority certifies, and Universal Blue with the authority itself.
const BY_FEDORA: &[u8] = b"0\x25Fedora Secure Boot CA 202007091\x0ffedoraca...kernel-signer";
const BY_UNIVERSAL_BLUE: &[u8] = b"Universal Blue...kernel signing...ublue kernel";

/// The file of a kernel, a PE32+ program with these signatures at the end.
fn kernel(signatures: &[&[u8]]) -> Vec<u8> {
    let mut table = Vec::new();
    for signature in signatures {
        let size = signature.len() + 8;
        table.extend((size as u32).to_le_bytes());
        table.extend([0, 2, 2, 0]); // revision 2.0, PKCS#7
        table.extend(*signature);
        table.resize(table.len().next_multiple_of(8), 0);
    }
    let mut file = vec![0; 512];
    file[..2].copy_from_slice(b"MZ");
    file[0x3c] = 64;
    file[64..68].copy_from_slice(b"PE\0\0");
    file[88..90].copy_from_slice(&[0x0b, 0x02]);
    if !table.is_empty() {
        file[232..236].copy_from_slice(&512_u32.to_le_bytes());
        file[236..240].copy_from_slice(&(table.len() as u32).to_le_bytes());
    }
    file.extend(table);
    file
}

/// These modules are loaded, each with its signer: "" for one that cannot be read, none
/// for a module without signature.
fn with_modules(machine: FakeMachine, modules: &[(&str, Option<&str>)]) -> FakeMachine {
    let loaded = modules
        .iter()
        .map(|(name, _)| format!("{name} 16384 1 - Live 0x0000000000000000\n"));
    let described = modules.iter().map(|(name, signer)| {
        let file = format!("filename:       /lib/modules/x/{name}.ko.xz\nname:           {name}\n");
        match signer {
            Some(signer) => {
                format!("{file}sig_id:         PKCS#7\nsigner:         {signer}\n")
            }
            None => file,
        }
    });
    machine
        .file(LOADED, &loaded.collect::<String>())
        .printing_command(SIGNERS, &described.collect::<String>())
}

const FEDORA: Option<&str> = Some("Fedora kernel signing key");
const LOCAL: Option<&str> = Some("alice-pc-1735300000");

/// A computer with an AMD processor, started on the EAC entry, that has everything.
fn ready() -> FakeMachine {
    let modules = [("tun", FEDORA), ("nvidia", Some("ublue kernel"))];
    with_modules(FakeMachine::fedora("45", "GNOME"), &modules)
        .file("/proc/sys/kernel/osrelease", "7.3.9-300.fc45.x86_64\n")
        .bytes(KERNEL, &kernel(&[BY_FEDORA]))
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
        .file(
            TUNED,
            "# TuneD\nTUNED_BOOT_CMDLINE=\nTUNED_BOOT_INITRD_ADD=\n",
        )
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
            "overall": "met",
            "startup": "complete",
            "entry_installed": "yes",
            "personal_key": "no",
            "conditions": [
                { "code": "secure-boot", "state": "met", "secure_boot": "on" },
                { "code": "mok-keys", "state": "met" },
                { "code": "kernel-signature", "state": "met" },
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
                {
                    "code": "module-signatures",
                    "state": "met",
                    "modules": [],
                    "modification": null,
                },
            ],
        })
    );
    assert_eq!(exit, Exit::Success);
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
- Kernel signed by a recognised key: met
- TPM 2.0: met
- Startup measured in the TPM: met
- Startup option lockdown=integrity: not met
   The EAC entry is made with it.
- Startup option iommu.passthrough=0: not met
   The EAC entry is made with it.
- Startup option intel_iommu=on: not met
   It has no effect on this computer, whose processor is from AMD, but the guide of Epic asks for it. The EAC entry is made with it.
- Startup option sysctl.kernel.kexec_load_disabled=1: not met
   The EAC entry is made with it.
- No contrary startup option: met
- Kernel lockdown at the integrity level: met
- Kexec disabled: met
- IOMMU active: met
- BPF among the active security modules: met
- Loaded modules signed by a recognised key: met

Result: 4 known conditions are not met.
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
             If you no longer need it, sudo grubby --update-kernel=ALL --remove-args=iommu=off \
             removes it from every entry.\n   \
             lsm=lockdown,yama prevents the EAC entry, because it leaves BPF out. Pixodrome does \
             not remove it. Without it, the entry can be made, but the security modules that it \
             turns off may come back. If you no longer need it, \
             sudo grubby --update-kernel=ALL --remove-args=lsm=lockdown,yama removes it from every entry.\n"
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
    let (exit, output) = eac(&ready());
    assert_eq!(exit, Exit::Success);
    assert!(
        output.ends_with(
            "\nResult: the known conditions are met. Epic may change its rules: this does not \
             promise that a game starts.\n"
        ),
        "{output}"
    );
    let (exit, output) = eac(&ready().unreadable(KERNEL, ErrorKind::NotFound));
    assert_eq!(exit, Exit::EacNotReady);
    assert!(
        output.ends_with(
            "\nResult: no known condition is missing, but 1 is undetermined. Epic may change its \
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
            "kernel-signature",
            ready().bytes(KERNEL, &kernel(&[])),
            ready().unreadable(KERNEL, denied),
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
        (
            "module-signatures",
            with_modules(ready(), &[("evdi", None)]),
            ready().unreadable(LOADED, denied),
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
            "Run pixodrome-cli apply and answer c when it asks",
        ),
        (
            ready().setup_mode(None),
            json!("setup-mode"),
            "says when to restore the factory keys",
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

#[test]
fn a_recognised_key_must_have_signed_the_kernel() {
    let personal: &[u8] = b"0\x0cDatabase Key";
    let whole = kernel(&[BY_FEDORA]);
    for (file, state) in [
        (kernel(&[BY_UNIVERSAL_BLUE]), "met"),
        // Signed again on this computer: the first signature is still there.
        (kernel(&[BY_FEDORA, personal]), "met"),
        (kernel(&[personal]), "missing"),
        (whole[..whole.len() - 20].to_vec(), "undetermined"),
        (whole[..80].to_vec(), "undetermined"),
        (b"not a program".to_vec(), "undetermined"),
        (Vec::new(), "undetermined"),
    ] {
        let machine = ready().bytes(KERNEL, &file);
        assert_eq!(condition(&machine, "kernel-signature")["state"], state);
    }

    let (_, output) = eac(&usual_startup().bytes(KERNEL, &kernel(&[personal])));
    assert!(
        output.contains(
            "- Kernel signed by a recognised key: not met\n   \
             The EAC entry starts the kernel of Fedora, which is.\n"
        ),
        "{output}"
    );
    // A restart on the entry in use would change nothing.
    let (_, output) = eac(&ready().bytes(KERNEL, &kernel(&[personal])));
    assert!(
        output.contains(
            "- Kernel signed by a recognised key: not met\n   \
             This startup has the options of the EAC entry, which starts the newest kernel whose \
             name is like those of Fedora. If you installed one from elsewhere, remove it.\n"
        ),
        "{output}"
    );
}

#[test]
fn names_the_modules_without_a_recognised_key() {
    let modules = [
        ("tun", FEDORA),
        ("evdi", LOCAL),
        ("capture", None),
        ("unclear", Some("")),
    ];
    let machine = with_modules(ready(), &modules);

    assert_eq!(
        condition(&machine, "module-signatures"),
        json!({
            "code": "module-signatures",
            "state": "missing",
            "modules": [
                { "name": "evdi", "signature": "unknown-key" },
                { "name": "capture", "signature": "none" },
                { "name": "unclear", "signature": "unreadable" },
            ],
            "modification": null,
        })
    );
    let (exit, output) = eac(&machine);
    assert_eq!(exit, Exit::EacNotReady);
    assert!(
        output.contains(
            "- Loaded modules signed by a recognised key: not met\n   \
             Signed by a key that is not recognised: evdi.\n   \
             Not signed: capture.\n   \
             Pixodrome could not read who signed: unclear.\n   \
             Easy Anti-Cheat v2 refuses the drivers built on this computer, such as those of \
             DisplayLink (evdi) or of some capture cards. To play, remove the program that \
             installed them, then restart.\n"
        ),
        "{output}"
    );
    // The name of a local key often has the name of the computer.
    let text = eac_json(&machine).1.to_string();
    assert!(!text.contains("alice") && !output.contains("alice"));
}

#[test]
fn a_module_that_cannot_be_read_is_undetermined() {
    let unclear = json!([{ "name": "unclear", "signature": "unreadable" }]);
    let signed = with_modules(ready(), &[("tun", FEDORA), ("unclear", Some(""))]);
    // It is loaded, but its file is no longer there.
    let without_file = ready().file(LOADED, "tun 1 0 - Live 0x0\nunclear 1 0 - Live 0x0\n");
    for machine in [signed, without_file] {
        let found = condition(&machine, "module-signatures");
        assert_eq!(found["state"], "undetermined");
        assert_eq!(found["modules"], unclear);
        let (_, output) = eac(&machine);
        assert!(
            output.contains(
                "undetermined\n   Pixodrome could not read who signed: unclear.\n\nResult"
            ),
            "{output}"
        );
    }

    // Without modinfo, nothing is known: naming every module would not help.
    for machine in [
        ready().command(SIGNERS, 1, ""),
        ready().failing_command(SIGNERS, ErrorKind::TimedOut),
    ] {
        let found = condition(&machine, "module-signatures");
        assert_eq!(found["state"], "undetermined");
        assert_eq!(found["modules"], json!([]));
        let (_, output) = eac(&machine);
        assert!(
            output.contains("undetermined\n   Pixodrome could not read this.\n\nResult"),
            "{output}"
        );
    }
}

#[test]
fn proposes_protected_games_for_the_driver_of_nvidia() {
    let catalogue = include_str!("../../../modifications.toml");
    for (card, id) in [
        ("0x2684", "nvidia-signed"),
        ("0x1b80", "nvidia-signed-580xx"),
    ] {
        assert!(catalogue.contains(&format!("id = \"{id}\"")));
        let machine = ready().pci(&[("0x10de", card, "0x030000")]);
        let local = with_modules(machine, &[("nvidia", LOCAL), ("nvidia_drm", LOCAL)]);
        assert_eq!(condition(&local, "module-signatures")["modification"], id);
        let (_, output) = eac(&local);
        assert!(
            output.contains(&format!(
                "Signed by a key that is not recognised: nvidia, nvidia_drm.\n   \
                 For the NVIDIA driver, choose \"Protected Games\", which has a recognised key: \
                 run pixodrome-cli apply --add {id}\n\nResult"
            )),
            "{output}"
        );

        // The driver of NVIDIA is not the cause of this one.
        let machine = ready().pci(&[("0x10de", card, "0x030000")]);
        let other = with_modules(machine, &[("nvidia", Some("ublue kernel")), ("evdi", None)]);
        let found = condition(&other, "module-signatures");
        assert_eq!(found["modification"], Value::Null);
    }
}

/// All its modules have the key of its build: the drivers are not to blame.
#[test]
fn an_unrecognised_kernel_explains_its_modules() {
    let names: Vec<_> = (0..12).map(|number| format!("module{number}")).collect();
    let key = Some("Build time autogenerated kernel key");
    let modules: Vec<_> = names.iter().map(|name| (name.as_str(), key)).collect();
    let machine = with_modules(ready(), &modules).bytes(KERNEL, &kernel(&[]));

    let (_, output) = eac(&machine);

    assert!(
        output.contains(
            "Signed by a key that is not recognised: module0, module1, module2, module3, \
             module4, module5, module6, module7, module8, module9 and 2 others.\n   \
             This kernel is not signed by a recognised key either, and most modules come with \
             it: first correct that, as said above, then run this check again.\n\nResult"
        ),
        "{output}"
    );
    let found = condition(&machine, "module-signatures");
    assert_eq!(found["modules"].as_array().unwrap().len(), 12);
}

#[test]
fn a_personal_key_is_only_a_remark() {
    let machine = ready().personal_key();

    let (exit, document) = eac_json(&machine);
    assert_eq!(exit, Exit::Success);
    assert_eq!(document["overall"], "met");
    assert_eq!(document["personal_key"], "yes");
    let (_, output) = eac(&machine);
    assert!(
        output.contains(
            "\n\nRemark: the firmware has your personal key. Epic refuses the keys that you \
             create yourself, but does not say whether having one is enough: if a game does not \
             start, this may be why.\n\nResult: the known conditions are met."
        ),
        "{output}"
    );
    let (_, output) = eac(&ready());
    assert!(!output.contains("Remark"), "{output}");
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
        assert_eq!(contrary_options(&format!("{option} {option}")), found);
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

/// The TPM, the IOMMU and Secure Boot are turned on there, before Fedora starts.
#[test]
fn from_another_computer_the_corrections_in_the_firmware_are_for_later() {
    const ON_SITE: &str = "\n\nThis session is remote: only someone in front of this computer can use \
        the firmware settings. Pixodrome does not restart it into them from here, as you could no \
        longer reach it.\n\nResult: ";
    let iommu_not_in_use = |machine: FakeMachine, table: &str| {
        let machine = machine.dir(IOMMU, &[]);
        machine.dir("/sys/firmware/acpi/tables", &[table])
    };
    let off = || ready().secure_boot(false, None);
    let setup_mode = format!("{EFIVARS}/SetupMode-8be4df61-93ca-11d2-aa0d-00e098032b8c");
    let cases = [
        (ready().file(TPM_VERSION, "1\n"), true),
        (ready().file(PCR_7, ZERO), true),
        (iommu_not_in_use(ready(), "FACP"), true),
        // Even with the startup options of the EAC entry.
        (iommu_not_in_use(ready(), "IVRS"), true),
        (
            off().unreadable(&setup_mode, ErrorKind::PermissionDenied),
            true,
        ),
        (ready(), false),
        (usual_startup(), false),
        // This entry turns it on.
        (iommu_not_in_use(usual_startup(), "IVRS"), false),
        // Another command shows the steps, with the same advice.
        (off(), false),
        (ready().setup_mode(None), false),
    ];
    for (machine, is_told) in cases {
        let (_, output) = eac(&machine);
        assert!(!output.contains("remote"), "{output}");
        let (_, output) = eac(&machine.by_ssh().with_desktops(&["gnome"]));
        assert_eq!(output.contains(ON_SITE), is_told, "{output}");
        assert_eq!(output.contains("remote"), is_told, "{output}");
    }
}

const AGAIN: &str = "sudo /etc/kernel/install.d/97-pixodrome-eac.install refresh";

/// The lines about the contrary options.
fn about_options(machine: &FakeMachine) -> String {
    let (_, output) = eac(machine);
    let (_, rest) = output
        .split_once("- No contrary startup option: not met\n")
        .expect(&output);
    rest.split_once("\n- ").unwrap().0.into()
}

/// grubby adds an option to every entry, ours included, and only root can read the entries.
#[test]
fn a_contrary_option_says_only_what_is_known_of_the_eac_entry() {
    let without = "   iommu=pt contradicts what Epic asks for. The EAC entry is made without it";
    let usual = usual_startup().file(CMDLINE, &started_with("iommu=pt"));
    assert_eq!(
        about_options(&usual),
        format!(
            "{without}. It can have received it since, for example from grubby, which changes \
             every entry: once on it, run this check again."
        )
    );
    let options = format!("{ARGUMENTS} iommu=pt");
    let entry = ready().file(CMDLINE, &started_with(&options));
    assert_eq!(
        about_options(&entry),
        format!(
            "{without}. If this startup is that entry, it was added since, for example by grubby, \
             which changes every entry, or by a TuneD profile: {AGAIN} makes the entry again without it, then restart on it. If iommu=pt is \
             still there, it comes from another setting of GRUB, which Pixodrome does not read."
        )
    );
    // Its hook may not be there either.
    for machine in [usual, entry] {
        let machine = machine.unreadable(WITNESS, ErrorKind::NotFound);
        assert_eq!(about_options(&machine), format!("{without}."));
    }
}

/// These options reach the startup through a variable of GRUB: grubby neither adds nor
/// removes them.
#[test]
fn an_option_of_tuned_is_not_said_to_come_from_grubby() {
    let tuned = |options: &str| {
        format!(
            "# TUNED_BOOT_CMDLINE=\"iommu=off\"\nTUNED_BOOT_CMDLINE=\"{options}\"\nTUNED_BOOT_INITRD_ADD=\"\"\n"
        )
    };
    let entry = |options: &str, given: &str| {
        let options = started_with(&format!("{options} {ARGUMENTS}"));
        ready().file(CMDLINE, &options).file(TUNED, &tuned(given))
    };

    let machine = entry("skew_tick=1 iommu=pt", "skew_tick=1 iommu=pt");
    assert_eq!(
        about_options(&machine),
        format!(
            "   iommu=pt contradicts what Epic asks for. The EAC entry is made without it. If this \
             startup is that entry, the TuneD profile gives it: {AGAIN} makes the entry again \
             without it, then restart on it. If iommu=pt is still there, take it out of this \
             profile."
        )
    );

    let blocked = entry("amd_iommu=off", "amd_iommu=off");
    let remove = "A TuneD profile gives it. If you no longer need it, take it out of the profile \
                  that \"tuned-adm active\" names, then apply this profile again with \"sudo \
                  tuned-adm profile\" and its name.";
    let text = about_options(&blocked);
    assert!(text.contains(remove), "{text}");
    assert!(!text.contains("grubby"), "{text}");
    let not_made = blocked.unreadable(WITNESS, ErrorKind::NotFound);
    let text = about_options(&not_made);
    assert!(text.ends_with(remove), "{text}");

    // The entries have it too: each source has its own correction.
    let options = |machine: &FakeMachine| condition(machine, "contrary-options")["options"].clone();
    let option = |from_tuned, times| {
        json!({
            "option": "amd_iommu=off",
            "blocks_entry": true,
            "from_tuned": from_tuned,
            "times": times,
        })
    };
    let both = entry("amd_iommu=off amd_iommu=off amd_iommu=off", "amd_iommu=off");
    assert_eq!(options(&both), json!([option(true, 1), option(false, 2)]));
    let text = about_options(&both);
    assert!(text.contains(remove), "{text}");
    let twice = "--remove-args='amd_iommu=off amd_iommu=off' removes it from every entry";
    assert!(text.contains(twice), "{text}");

    // Without TuneD, or once its profile has changed.
    let gone = entry("amd_iommu=off", "").unreadable(TUNED, ErrorKind::NotFound);
    for machine in [gone, entry("amd_iommu=off", "amd_iommu=off2")] {
        assert_eq!(options(&machine), json!([option(false, 1)]));
    }
}

/// grubby changes every entry: this can take intel_iommu=on out of the EAC entry, when it
/// adds intel_iommu=off. The option named alone would take every value out of it.
#[test]
fn removing_a_blocking_option_leaves_a_right_entry() {
    for (option, why, risk) in [
        (
            "intel_iommu=off",
            ". It often works around a hardware fault: Pixodrome does not remove it",
            "that fault may come back",
        ),
        (
            "iommu=soft,off",
            ". It often works around a hardware fault: Pixodrome does not remove it",
            "that fault may come back",
        ),
        (
            "lsm=lockdown,yama",
            ", because it leaves BPF out. Pixodrome does not remove it",
            "the security modules that it turns off may come back",
        ),
    ] {
        let usual = usual_startup().file(CMDLINE, &started_with(option));
        // The same words on the EAC entry itself, which is there all the same.
        let entry = ready().file(CMDLINE, &started_with(&format!("{ARGUMENTS} {option}")));
        for machine in [usual, entry] {
            assert_eq!(
                about_options(&machine),
                format!(
                    "   {option} contradicts what Epic asks for, and the EAC entry cannot be made \
                     again with it{why}. Without it, {risk}. If you no longer need it, \
                     sudo grubby --update-kernel=ALL --remove-args={option} removes it from every entry. After \
                     that, {AGAIN} makes the entry again: restart on it."
                )
            );
        }
    }
    let usual = usual_startup().file(CMDLINE, &started_with("iommu=off"));
    let (_, output) = eac(&usual);
    assert!(
        output.contains(
            "\n\nThis startup is not the EAC entry. It is installed, but this startup has an option \
             that prevents making it again: first see below. Then restart, choose \"Fedora (Easy \
             Anti-Cheat)\" in the startup menu, and run this check again.\n\n"
        ),
        "{output}"
    );
}

/// The EAC entry itself can lose one of its options: a restart on it would change nothing.
#[test]
fn a_startup_with_some_of_the_options_can_be_the_eac_entry() {
    for lost in ARGUMENTS.split(' ').filter(|a| !a.starts_with("module.")) {
        let options = ARGUMENTS.replace(lost, "");
        let machine = ready().file(CMDLINE, &started_with(&options));
        assert_eq!(eac_json(&machine).1["startup"], "incomplete");
        let (_, output) = eac(&machine);
        let first = format!(
            "\n\nThis startup lacks startup options that the EAC entry is made with. If you did not \
             choose \"Fedora (Easy Anti-Cheat)\" in the startup menu, restart and choose it. If \
             you did, it has lost these options since, as grubby changes every entry: make it \
             again with {AGAIN} then restart on it.\n\n"
        );
        assert!(output.contains(&first), "{output}");
        assert!(!output.contains("is not the EAC entry"), "{output}");
        assert!(
            output.contains("The EAC entry is made with it."),
            "{output}"
        );
    }
    // Not an option of the EAC entry: only the user can have added it.
    let signed_modules = usual_startup().file(CMDLINE, &started_with("module.sig_enforce=1"));
    assert_eq!(eac_json(&signed_modules).1["startup"], "other");
    assert_eq!(eac_json(&usual_startup()).1["startup"], "other");
    let unreadable = ready().unreadable(CMDLINE, ErrorKind::PermissionDenied);
    assert_eq!(eac_json(&unreadable).1["startup"], "undetermined");

    let some = ready().file(CMDLINE, &started_with("intel_iommu=on"));
    let blocked = some.file(CMDLINE, &started_with("intel_iommu=on amd_iommu=off"));
    let (_, output) = eac(&blocked);
    let see = "then restart on it. A startup option prevents that: first see below.\n\n";
    assert!(output.contains(see), "{output}");
    let (_, output) = eac(&blocked.unreadable(WITNESS, ErrorKind::NotFound));
    let add = "\n\nThis startup lacks startup options that the EAC entry is made with, and this entry \
               is not installed. A startup option prevents it: see below. Without that option, to \
               add the entry, run pixodrome-cli apply --add eac-boot-entry\n\n";
    assert!(output.contains(add), "{output}");
}

/// `apply` never asks about Secure Boot on a guess, and before an expected restart only to resume
/// what failed before it is turned on.
#[test]
fn only_says_to_answer_a_question_that_apply_asks() {
    for unfinished in ["", r#""kernel-fedora-default""#] {
        let restart = format!(r#"{{"modifications":["codecs"],"unfinished":[{unfinished}]}}"#);
        let machine = ready().secure_boot(false, None);
        let (_, output) = eac(&machine.file(pixodrome_engine::EXPECTED_RESTART, &restart));
        assert!(
            output.contains(
                "outside Setup Mode: not met\n   A restart is still expected: run pixodrome-cli \
                 apply, which proposes it as soon as it is safe. If it first asks about Secure \
                 Boot, answer c: it shows what must come before. After the restart, run this check \
                 again.\n"
            ),
            "{output}"
        );
    }

    let setup_mode = format!("{EFIVARS}/SetupMode-8be4df61-93ca-11d2-aa0d-00e098032b8c");
    let machine = ready().secure_boot(false, None);
    let machine = machine.unreadable(&setup_mode, ErrorKind::PermissionDenied);
    let found = condition(&machine, "secure-boot");
    assert_eq!(found["state"], "missing");
    assert_eq!(found["secure_boot"], "undetermined");
    let (_, output) = eac(&machine);
    assert!(
        output.contains("could not read whether the firmware is in Setup Mode"),
        "{output}"
    );
    assert!(!output.contains("answer c"), "{output}");
}

#[test]
fn does_not_ask_for_signed_modules_by_an_option() {
    let options = format!("{ARGUMENTS} module.sig_enforce=1");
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
    for (version, code, explanation) in [
        (
            "43",
            "unsupported-version",
            "Fedora 43 is too old: Pixodrome needs Fedora 44 or 45. Upgrade Fedora to one of these \
             versions, then run this command again.",
        ),
        (
            "46",
            "version-too-recent",
            "Fedora 46 is too recent for this version of Pixodrome, made for Fedora 44 or 45. \
             Update Pixodrome, then run this command again. Even the latest Pixodrome may not \
             support Fedora 46 yet: if so, wait for its next version.",
        ),
    ] {
        let machine = FakeMachine::fedora(version, "GNOME");

        let (exit, output, errors) = eac_in(None, &[], &machine);
        assert_eq!((exit, output.as_str()), (Exit::UnsupportedMachine, ""));
        let expected = format!("No EAC check for this computer: {explanation}\n");
        assert_eq!(errors, expected);

        let (exit, document) = eac_json(&machine);
        assert_eq!(exit, Exit::UnsupportedMachine);
        assert_eq!(
            document,
            json!({
                "format": 1,
                "result": "unsupported-machine",
                "errors": [{ "code": code, "found": version, "supported": [44, 45] }],
            })
        );
    }
}

/// It depends on no desktop, and says nothing of its absence.
#[test]
fn the_check_is_the_same_in_every_session() {
    let (exit, in_gnome) = eac(&ready());
    let (_, json) = eac_json(&ready());
    for (session, installed, title) in [
        (Some("XFCE"), &["gnome"][..], "for Fedora 45\n"),
        (None, &["gnome"], "for Fedora 45 with GNOME\n"),
        (None, &["gnome", "plasma"], "for Fedora 45\n"),
        (None, &[], "for Fedora 45\n"),
    ] {
        let machine = ready()
            .env("XDG_CURRENT_DESKTOP", session)
            .with_desktops(installed);
        let expected = in_gnome.replacen("for Fedora 45 with GNOME\n", title, 1);
        assert_eq!(eac(&machine), (exit, expected));
        assert_eq!(eac_json(&machine), (exit, json.clone()));
    }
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
    let terminal = Some(Terminal {
        columns: 10_000,
        rows: 24,
    });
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
