//! The fake machine: the only test point of the engine and of the command.

mod roles;

use std::collections::HashMap;
use std::io;
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use pixodrome_engine::{
    CommandOutput, DRIVER_ELSEWHERE_CHECK, DRIVER_LOCAL_KEY_CHECK, DRIVER_MODULE_CHECK,
    DRIVER_SIGNATURE_CHECK, EXPECTED_RESTART, FEDORA_SIGNATURE_CHECK, FORMER_KEY_KERNELS_CHECK,
    FORMER_LOCAL_KEY, KEPT_KERNEL_CHECK, KERNEL_IN_USE_CHECK, LOCAL_KEY, MOK_KERNELS_CHECK,
    Machine, NO_LOCAL_KEY, OPEN_DESKTOP_CHECK, OTHER_KERNELS_CHECK, REMOTE_SESSION_CHECK,
    SIGNED_DRIVER_KERNEL, UNFINISHED_DRIVER_CHECK,
};

const DNF_REPOSITORIES: &str = "/etc/yum.repos.d";

/// Where the hook of the EAC entry says which startup options prevent it.
pub const EAC_ENTRY_BLOCKED: &str = "/var/lib/pixodrome/eac-boot-entry-blocked";

/// Whether the local key is enrolled, by the copy of its certificate.
pub const LOCAL_KEY_CHECK: &str =
    "/usr/libexec/pixodrome/pixodrome-signatures enrolled /var/lib/pixodrome/local-key.der";

const SIGNED_DRIVER: &str = "/usr/libexec/pixodrome/pixodrome-nvidia-signed";

/// A simulated machine. Any access that the test did not describe panics, so a
/// forgotten one is noticed at once.
#[derive(Default)]
pub struct FakeMachine {
    /// Behind a lock: an application writes one.
    files: Mutex<HashMap<String, Result<Vec<u8>, io::ErrorKind>>>,
    directories: HashMap<String, Result<Vec<String>, io::ErrorKind>>,
    environment: HashMap<String, Option<String>>,
    /// Behind a lock: applying a modification changes their answers.
    commands: Mutex<HashMap<String, Result<CommandOutput, io::ErrorKind>>>,
    other_commands: Option<i32>,
    now: Option<SystemTime>,
}

// Each test file uses only a part of it.
#[allow(dead_code)]
impl FakeMachine {
    /// Fedora Workstation or Fedora KDE, installed from the regular image on a
    /// UEFI machine. The rest of the hardware is hidden until a test shows it.
    pub fn fedora(version: &str, desktop: &str) -> Self {
        Self::default()
            .file(
                "/etc/os-release",
                &format!("NAME=\"Fedora Linux\"\nID=fedora\nVERSION_ID={version}\n"),
            )
            .unreadable("/run/ostree-booted", io::ErrorKind::NotFound)
            .unreadable(EXPECTED_RESTART, io::ErrorKind::NotFound)
            .unreadable(EAC_ENTRY_BLOCKED, io::ErrorKind::NotFound)
            .unreadable(LOCAL_KEY, io::ErrorKind::NotFound)
            .unreadable(FORMER_LOCAL_KEY, io::ErrorKind::NotFound)
            .unreadable(NO_LOCAL_KEY, io::ErrorKind::NotFound)
            .command(LOCAL_KEY_CHECK, 126, "")
            .file("/etc/default/grub", "GRUB_DEFAULT=saved\n")
            // Without its kernels: only a CachyOS one matters here, for the local key.
            .dir("/boot", &[])
            .dir(DNF_REPOSITORIES, &[])
            .command(DRIVER_MODULE_CHECK, 0, "")
            .command(KEPT_KERNEL_CHECK, 0, "")
            .command(UNFINISHED_DRIVER_CHECK, 0, "")
            // Without the driver "Protected Games".
            .command(SIGNED_DRIVER_KERNEL, 1, "")
            .command(DRIVER_SIGNATURE_CHECK, 126, "")
            .command(DRIVER_LOCAL_KEY_CHECK, 126, "")
            // Asked once the kernel in use refuses it.
            .command(DRIVER_ELSEWHERE_CHECK, 1, "")
            .command(FEDORA_SIGNATURE_CHECK, 0, "")
            // Only asked next to the personal key of an older Pixodrome.
            .command(FORMER_KEY_KERNELS_CHECK, 1, "")
            // Only asked next to an unknown MOK key.
            .command(MOK_KERNELS_CHECK, 1, "")
            // No choice of the user was kept.
            .env("XDG_STATE_HOME", None)
            .env("HOME", None)
            // That of Fedora. Only asked in Setup Mode.
            .command(KERNEL_IN_USE_CHECK, 0, "")
            .command(OTHER_KERNELS_CHECK, 0, "")
            .command(&format!("{SIGNED_DRIVER} older-kernel open"), 0, "")
            .command(&format!("{SIGNED_DRIVER} older-kernel lts"), 0, "")
            .env("XDG_CURRENT_DESKTOP", Some(desktop))
            // The user is in front of it.
            .env("SSH_CONNECTION", None)
            .printing_command(REMOTE_SESSION_CHECK, "no\n")
            // Only asked in a console or by SSH: the user has no other session there.
            .printing_command(OPEN_DESKTOP_CHECK, "Class=user Type=tty State=active\n")
            .with_desktops(match desktop {
                "GNOME" | "GNOME-Classic:GNOME" => &["gnome"],
                "KDE" => &["plasma"],
                _ => &[],
            })
            .dir("/sys/firmware/efi", &["efivars"])
            .unreadable_dir("/sys/firmware/efi/efivars", io::ErrorKind::PermissionDenied)
            .unreadable_dir(
                "/sys/firmware/efi/mok-variables",
                io::ErrorKind::PermissionDenied,
            )
            .unreadable("/proc/cpuinfo", io::ErrorKind::PermissionDenied)
            .unreadable("/proc/self/mounts", io::ErrorKind::PermissionDenied)
            .unreadable_dir("/sys/class/tpm", io::ErrorKind::PermissionDenied)
            .unreadable_dir("/sys/class/iommu", io::ErrorKind::PermissionDenied)
            .unreadable_dir("/sys/firmware/acpi/tables", io::ErrorKind::PermissionDenied)
            // A test about the brand describes the computer with `made_by`.
            .without_brand()
            // A test about graphics cards describes them with `pci`.
            .unreadable_dir("/sys/bus/pci/devices", io::ErrorKind::PermissionDenied)
    }

    /// The same machine, to change something in it.
    pub fn copy(&self) -> Self {
        Self {
            files: Mutex::new(self.files.lock().unwrap().clone()),
            directories: self.directories.clone(),
            environment: self.environment.clone(),
            commands: Mutex::new(self.commands.lock().unwrap().clone()),
            other_commands: self.other_commands,
            now: self.now,
        }
    }

    /// The user is connected from another computer, without a desktop.
    pub fn by_ssh(self) -> Self {
        self.env("XDG_CURRENT_DESKTOP", None)
            .env("SSH_CONNECTION", Some("192.0.2.1 50000 192.0.2.2 22"))
            .printing_command(REMOTE_SESSION_CHECK, "yes\n")
    }

    /// The installed desktops, whatever the session: the names of their Wayland sessions.
    pub fn with_desktops(self, sessions: &[&str]) -> Self {
        let files: Vec<_> = sessions.iter().map(|s| format!("{s}.desktop")).collect();
        let files: Vec<_> = files.iter().map(String::as_str).collect();
        self.dir("/usr/share/wayland-sessions", &files)
    }

    /// The user has a session of GNOME or KDE open on the screen of this computer, whatever
    /// session this one is.
    pub fn with_open_desktop(self, name: &str) -> Self {
        let owner = match name {
            "GNOME" => "org.gnome.SessionManager GNOME",
            "KDE" => "org.kde.ksmserver KDE",
            _ => panic!("unknown desktop: {name}"),
        };
        let sessions = "Class=user Type=tty State=active\nClass=user Type=wayland State=active\n";
        self.printing_command(OPEN_DESKTOP_CHECK, &format!("{sessions}{owner}\n"))
    }

    /// The user has logged out of it since.
    pub fn close_desktop(&self) {
        self.change_output(OPEN_DESKTOP_CHECK, "Class=user Type=tty State=active\n");
    }

    /// The end of life of this Fedora is on 2027-05-19, so many days after today: before today if
    /// this is negative.
    pub fn end_of_life_in(self, days: i64) -> Self {
        // `date -u -d 2027-05-19 +%s`, at noon.
        let now = 1_810_684_800 + 12 * 3600 - days * 86_400;
        let os_release = self.read_file("/etc/os-release").unwrap();
        self.file(
            "/etc/os-release",
            &format!("{os_release}SUPPORT_END=2027-05-19\n"),
        )
        .at(now.try_into().unwrap())
    }

    /// The clock of the computer, in seconds as `date +%s` gives them.
    pub fn at(mut self, seconds: u64) -> Self {
        self.now = Some(UNIX_EPOCH + Duration::from_secs(seconds));
        self
    }

    fn without_brand(self) -> Self {
        [
            "sys_vendor",
            "board_vendor",
            "chassis_type",
            "product_version",
        ]
        .iter()
        .fold(self, |machine, name| {
            let path = format!("/sys/class/dmi/id/{name}");
            machine.unreadable(&path, io::ErrorKind::PermissionDenied)
        })
    }

    /// Who made the computer and its motherboard, the type of its case as SMBIOS
    /// numbers it (3 is a desktop, 10 a notebook), and its version.
    pub fn made_by(self, system: &str, board: &str, chassis: u32, version: &str) -> Self {
        let file = |name| format!("/sys/class/dmi/id/{name}");
        self.file(&file("sys_vendor"), &format!("{system}\n"))
            .file(&file("board_vendor"), &format!("{board}\n"))
            .file(&file("chassis_type"), &format!("{chassis}\n"))
            .file(&file("product_version"), &format!("{version}\n"))
    }

    /// The PCI devices: vendor, device and class, as the kernel writes them.
    /// As on a real machine, not all of them are graphics cards. A card of AMD has its driver, and a
    /// chip that ROCm accepts, but for the R9 290X: see [`Self::amd_chips`].
    pub fn pci(mut self, devices: &[(&str, &str, &str)]) -> Self {
        let mut names = Vec::new();
        let mut chips = vec![0];
        for (index, (vendor, device, class)) in devices.iter().enumerate() {
            let name = format!("0000:{index:02x}:00.0");
            let path = format!("/sys/bus/pci/devices/{name}");
            self = self
                .file(&format!("{path}/vendor"), &format!("{vendor}\n"))
                .file(&format!("{path}/device"), &format!("{device}\n"))
                .file(&format!("{path}/class"), &format!("{class}\n"));
            if *vendor == "0x1002" && class.starts_with("0x03") {
                self = self.dir(&format!("{path}/driver"), &["module", "bind"]);
                chips.push(if *device == "0x67b0" { 70_001 } else { 110_000 });
            }
            names.push(name);
        }
        if chips.len() > 1 {
            self = self.amd_chips(&chips);
        }
        let names: Vec<_> = names.iter().map(String::as_str).collect();
        self.dir("/sys/bus/pci/devices", &names)
    }

    /// What the driver of AMD tells ROCm: the version of each chip, and 0 for the processor. To call
    /// after `pci`.
    pub fn amd_chips(self, versions: &[u32]) -> Self {
        const NODES: &str = "/sys/class/kfd/kfd/topology/nodes";
        let names = Vec::from_iter((0..versions.len()).map(|node| node.to_string()));
        let names = Vec::from_iter(names.iter().map(String::as_str));
        let machine = self.dir(NODES, &names);
        let nodes = names.iter().zip(versions);
        nodes.fold(machine, |machine, (node, version)| {
            machine.file(
                &format!("{NODES}/{node}/properties"),
                &format!("cpu_cores_count 0\nsimd_count 192\ngfx_target_version {version}\n"),
            )
        })
    }

    /// Secure Boot on or off, and the list of the enrolled MOK keys as shim
    /// writes it, if there is one.
    pub fn secure_boot(self, on: bool, mok_list: Option<&[u8]>) -> Self {
        const EFIVARS: &str = "/sys/firmware/efi/efivars";
        const SECURE_BOOT: &str = "SecureBoot-8be4df61-93ca-11d2-aa0d-00e098032b8c";
        const SETUP_MODE: &str = "SetupMode-8be4df61-93ca-11d2-aa0d-00e098032b8c";
        const MOK_LIST: &str = "MokListRT-605dab50-e046-4300-abb6-3dd810dd8b23";
        let mut names = vec![SECURE_BOOT, SETUP_MODE];
        let mut machine = self
            .bytes(
                &format!("{EFIVARS}/{SECURE_BOOT}"),
                &[6, 0, 0, 0, on.into()],
            )
            .bytes(&format!("{EFIVARS}/{SETUP_MODE}"), &[6, 0, 0, 0, 0])
            .unreadable_dir("/sys/firmware/efi/mok-variables", io::ErrorKind::NotFound);
        if let Some(list) = mok_list {
            names.push(MOK_LIST);
            let content = [&[6, 0, 0, 0], list].concat();
            machine = machine.bytes(&format!("{EFIVARS}/{MOK_LIST}"), &content);
        }
        machine.dir(EFIVARS, &names)
    }

    /// The firmware is in Setup Mode, so Secure Boot is off, until the factory keys come back. The enrolled MOK
    /// keys are as in `secure_boot`.
    pub fn setup_mode(self, mok_list: Option<&[u8]>) -> Self {
        self.secure_boot(false, mok_list).bytes(
            "/sys/firmware/efi/efivars/SetupMode-8be4df61-93ca-11d2-aa0d-00e098032b8c",
            &[6, 0, 0, 0, 1],
        )
    }

    /// The firmware is UEFI, but does not know Secure Boot.
    pub fn without_secure_boot(self) -> Self {
        let boot_order = "BootOrder-8be4df61-93ca-11d2-aa0d-00e098032b8c";
        self.dir("/sys/firmware/efi/efivars", &[boot_order])
    }

    /// The firmware has the personal key of this installation, after `secure_boot` or `setup_mode`.
    pub fn personal_key(mut self) -> Self {
        const EFIVARS: &str = "/sys/firmware/efi/efivars";
        const DB: &str = "db-d719b2cb-3d3a-4596-a3bc-dad00e67656f";
        let names = self.directories.get_mut(EFIVARS).unwrap();
        names.as_mut().unwrap().push(DB.into());
        self.bytes(
            &format!("{EFIVARS}/{DB}"),
            b"\x27\0\0\0...Microsoft...Database Key...",
        )
        .dir("/var/lib/sbctl/keys/db", &["db.key", "db.pem"])
        // "Database Key"
        .file("/var/lib/pixodrome/personal-key.pem", "RGF0YWJhc2UgS2V5\n")
    }

    /// The local key is enrolled, and root left the copy of its certificate. After
    /// `secure_boot` or `setup_mode` with [`enrolled_local_key`].
    pub fn local_key(self) -> Self {
        self.bytes(LOCAL_KEY, LOCAL_CERTIFICATE)
            .command(LOCAL_KEY_CHECK, 0, "")
    }

    /// The next start is to remove the local key, after [`Self::local_key`]. Only root can read
    /// what this start will ask.
    pub fn local_key_to_delete(mut self, is_root: bool) -> Self {
        const EFIVARS: &str = "/sys/firmware/efi/efivars";
        const DELETIONS: &str = "MokDel-605dab50-e046-4300-abb6-3dd810dd8b23";
        let names = self.directories.get_mut(EFIVARS).unwrap();
        names.as_mut().unwrap().push(DELETIONS.into());
        let path = format!("{EFIVARS}/{DELETIONS}");
        if is_root {
            let content = [&[7, 0, 0, 0], &enrolled_local_key()[..]].concat();
            self.bytes(&path, &content).command(LOCAL_KEY_CHECK, 1, "")
        } else {
            self.unreadable(&path, io::ErrorKind::PermissionDenied)
                .command(LOCAL_KEY_CHECK, 126, "")
        }
    }

    pub fn file(self, path: &str, content: &str) -> Self {
        self.bytes(path, content.as_bytes())
    }

    pub fn bytes(self, path: &str, content: &[u8]) -> Self {
        self.change_file(path, Ok(content));
        self
    }

    pub fn unreadable(self, path: &str, error: io::ErrorKind) -> Self {
        self.change_file(path, Err(error));
        self
    }

    /// The same, on a machine already in use.
    pub fn change_file(&self, path: &str, content: Result<&[u8], io::ErrorKind>) {
        let content = content.map(<[u8]>::to_vec);
        self.files.lock().unwrap().insert(path.into(), content);
    }

    /// One more name in this directory.
    pub fn with_name(mut self, path: &str, name: &str) -> Self {
        let names = self.directories.get_mut(path).unwrap().as_mut().unwrap();
        if !names.iter().any(|known| known == name) {
            names.push(name.into());
        }
        self
    }

    pub fn dir(mut self, path: &str, names: &[&str]) -> Self {
        let mut names: Vec<_> = names.iter().map(|name| name.to_string()).collect();
        names.sort();
        self.directories.insert(path.into(), Ok(names));
        self
    }

    pub fn unreadable_dir(mut self, path: &str, error: io::ErrorKind) -> Self {
        self.directories.insert(path.into(), Err(error));
        self
    }

    /// DNF uses a repository of Pixodrome, which has the package of the converter.
    pub fn pixodrome_repository(self) -> Self {
        let name = "pixodrome.repo";
        self.dir(DNF_REPOSITORIES, &[name])
            .file(&format!("{DNF_REPOSITORIES}/{name}"), "[pixodrome]\n")
    }

    pub fn env(mut self, name: &str, value: Option<&str>) -> Self {
        self.environment
            .insert(name.into(), value.map(str::to_owned));
        self
    }

    /// A command that ends with this exit code and these error messages.
    pub fn command(self, script: &str, code: i32, stderr: &str) -> Self {
        self.change_command(script, code, stderr);
        self
    }

    /// The same, on a machine already in use.
    pub fn change_command(&self, script: &str, code: i32, stderr: &str) {
        let output = CommandOutput {
            code: Some(code),
            stdout: String::new(),
            stderr: stderr.into(),
        };
        self.commands().insert(script.trim().into(), Ok(output));
    }

    /// What this known command prints, whatever its exit code.
    pub fn print_also(&self, script: &str, stdout: &str) {
        let mut commands = self.commands();
        let output = commands.get_mut(script.trim()).unwrap().as_mut().unwrap();
        output.stdout = stdout.into();
    }

    /// A command that succeeds and prints this.
    pub fn printing_command(self, script: &str, stdout: &str) -> Self {
        self.change_output(script, stdout);
        self
    }

    /// The same, on a machine already in use.
    pub fn change_output(&self, script: &str, stdout: &str) {
        let output = CommandOutput {
            code: Some(0),
            stdout: stdout.into(),
            stderr: String::new(),
        };
        self.commands().insert(script.trim().into(), Ok(output));
    }

    pub fn failing_command(self, script: &str, error: io::ErrorKind) -> Self {
        self.commands().insert(script.trim().into(), Err(error));
        self
    }

    fn commands(&self) -> MutexGuard<'_, HashMap<String, Result<CommandOutput, io::ErrorKind>>> {
        self.commands.lock().unwrap()
    }

    /// Accepts any other command, for the tests of the real catalogue that are
    /// not about its checks.
    pub fn other_commands(mut self, code: i32) -> Self {
        self.other_commands = Some(code);
        self
    }
}

/// The list of enrolled keys with the fingerprint of an unknown program.
#[allow(dead_code)]
pub fn unknown_mok() -> Vec<u8> {
    const SHA256: [u8; 16] = [
        0x26, 0x16, 0xc4, 0xc1, 0x4c, 0x50, 0x92, 0x40, 0xac, 0xa9, 0x41, 0xf9, 0x36, 0x93, 0x43,
        0x28,
    ];
    signature_list(SHA256, &[7; 32])
}

/// Stands for the certificate that akmods made.
#[allow(dead_code)]
pub const LOCAL_CERTIFICATE: &[u8] = b"the certificate of the local key";

/// The list of enrolled keys with the local key.
#[allow(dead_code)]
pub fn enrolled_local_key() -> Vec<u8> {
    const X509: [u8; 16] = [
        0xa1, 0x59, 0xc0, 0xa5, 0xe4, 0x94, 0xa7, 0x4a, 0x87, 0xb5, 0xab, 0x15, 0x5c, 0x2b, 0xf0,
        0x72,
    ];
    signature_list(X509, LOCAL_CERTIFICATE)
}

/// An `EFI_SIGNATURE_LIST` with one signature, as shim writes them.
fn signature_list(kind: [u8; 16], signature: &[u8]) -> Vec<u8> {
    let signature_size = 16 + signature.len() as u32;
    let mut list = kind.to_vec();
    for size in [28 + signature_size, 0, signature_size] {
        list.extend(size.to_le_bytes());
    }
    list.extend([0; 16]); // the owner
    list.extend(signature);
    list
}

impl Machine for FakeMachine {
    fn read_file(&self, path: &str) -> io::Result<String> {
        String::from_utf8(self.read_bytes(path)?).map_err(|_| io::ErrorKind::InvalidData.into())
    }

    fn list_dir(&self, path: &str) -> io::Result<Vec<String>> {
        match self.directories.get(path) {
            Some(Ok(names)) => Ok(names.clone()),
            Some(Err(kind)) => Err((*kind).into()),
            None => panic!("unexpected access to the directory {path}"),
        }
    }

    fn read_bytes(&self, path: &str) -> io::Result<Vec<u8>> {
        match self.files.lock().unwrap().get(path) {
            Some(Ok(content)) => Ok(content.clone()),
            Some(Err(kind)) => Err((*kind).into()),
            None => panic!("unexpected access to the file {path}"),
        }
    }

    fn env_var(&self, name: &str) -> Option<String> {
        match self.environment.get(name) {
            Some(value) => value.clone(),
            None => panic!("unexpected access to the variable {name}"),
        }
    }

    fn now(&self) -> SystemTime {
        self.now.expect("unexpected access to the clock")
    }

    fn run(&self, script: &str, _limit: Duration) -> io::Result<CommandOutput> {
        let script = script.trim();
        match (self.commands().get(script), self.other_commands) {
            (Some(Ok(output)), _) => Ok(output.clone()),
            (Some(Err(kind)), _) => Err((*kind).into()),
            (None, Some(code)) => Ok(CommandOutput {
                code: Some(code),
                ..CommandOutput::default()
            }),
            (None, None) => panic!("unexpected command {script}"),
        }
    }
}
