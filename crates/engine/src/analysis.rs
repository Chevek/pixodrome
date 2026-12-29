//! Whether the machine is supported, and what is known of it. The supported versions of
//! Fedora are here.

use std::io::ErrorKind;

use serde::{Deserialize, Serialize};

use crate::detections::{
    Detections, detect, detect_brand, detect_local_key, detect_other_unknown_key, is_made_by_dell,
    lacks_secure_boot,
};
use crate::driver_module::{DriverSignature, MissingModule};
use crate::eac::blocking_options;
use crate::former_key::is_driver_signed_locally;
use crate::kept_kernel::{KeptKernel, accepts_fedora, kept_kernel};
use crate::states::{OlderKernel, Presence, Signer, States, check_states};
use crate::{
    Answer, Brand, Catalogue, ContraryOption, Detection, ExpectedRestart, Leftover, LocalKey,
    Machine, Modification, State,
};

const OS_RELEASE: &str = "/etc/os-release";
/// Present only on Fedora Atomic, whose system files `dnf` cannot change.
const OSTREE_BOOTED: &str = "/run/ostree-booted";

/// The versions of Fedora that Pixodrome supports.
pub const SUPPORTED_FEDORA: [u32; 2] = [44, 45];

/// What the engine knows about a supported machine.
#[derive(Debug, Clone)]
pub struct Analysis {
    /// Version of Fedora.
    pub fedora: u32,
    pub desktop: Desktop,
    brand: Option<Brand>,
    made_by_dell: bool,
    /// This firmware is UEFI, but does not know Secure Boot.
    pub(crate) lacks_secure_boot: bool,
    detections: Detections,
    local_key: LocalKey,
    other_unknown_key: Answer,
    /// By earlier applications.
    pub expected_restart: Option<ExpectedRestart>,
    /// The startup options that prevented the EAC entry. They may have changed since.
    pub(crate) eac_entry_blocked_by: Vec<ContraryOption>,
    states: States,
    /// Without it, the driver of the NVIDIA card does nothing.
    pub(crate) missing_module: Option<MissingModule>,
    pub(crate) kept_kernel: Option<KeptKernel>,
    /// Whether Secure Boot lets another kernel of Fedora come for this driver.
    pub(crate) accepts_fedora: bool,
    /// What Secure Boot does with this driver.
    pub(crate) driver_signature: DriverSignature,
    /// Only known next to the personal key: see [`crate::FormerKeyStep`].
    pub(crate) is_driver_signed_locally: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Desktop {
    Gnome,
    Kde,
}

impl Analysis {
    /// Whose firmware menus this computer has, if they are documented.
    pub fn brand(&self) -> Option<Brand> {
        self.brand
    }

    /// Whether this computer, once its Secure Boot keys are erased to reach the
    /// Setup Mode, may no longer start. True of some models of Dell only, but no
    /// complete list exists. Of no use once the firmware is in Setup Mode.
    pub(crate) fn is_setup_mode_risky(&self) -> bool {
        self.made_by_dell && self.detection(Detection::SetupMode) != Answer::Yes
    }

    pub fn detection(&self, detection: Detection) -> Answer {
        self.detections.get(detection)
    }

    /// Whether the key that signs what is built on this computer is enrolled as a MOK key.
    pub fn local_key(&self) -> LocalKey {
        self.local_key
    }

    /// Whether an unknown MOK key is enrolled that is not the one of this computer.
    pub(crate) fn other_unknown_key(&self) -> Answer {
        self.other_unknown_key
    }

    /// The same machine, if Secure Boot was in this state.
    pub(crate) fn if_secure_boot_was(&self, on: bool) -> Self {
        let mut other = self.clone();
        let answer = if on { Answer::Yes } else { Answer::No };
        other.detections.record(Detection::SecureBoot, answer);
        other
    }

    /// The same machine, if nothing had to be signed.
    pub(crate) fn without_signatures(&self) -> Self {
        let mut other = self.clone();
        for detection in Detection::SIGNATURES {
            other.detections.record(detection, Answer::No);
        }
        other
    }

    /// The same machine in Setup Mode, once its factory keys are back and Secure Boot is on.
    pub(crate) fn with_factory_keys(&self) -> Self {
        let mut other = self.clone();
        other.detections.record(Detection::SetupMode, Answer::No);
        other.if_secure_boot_was(true)
    }

    /// The same machine, once its unknown MOK keys are gone.
    pub(crate) fn without_unknown_mok(&self) -> Self {
        let mut other = self.clone();
        for detection in [
            Detection::UnknownMok,
            Detection::RemovableMok,
            Detection::CachyosWithLocalKey,
        ] {
            other.detections.record(detection, Answer::No);
        }
        other.local_key = LocalKey::Absent;
        other.other_unknown_key = Answer::No;
        other
    }

    /// Whether what depends on Secure Boot applies: it is on, or it is to be
    /// turned back on, as the Setup Mode or an enrolled personal key tells.
    pub(crate) fn needs_signatures(&self) -> Answer {
        let answers = Detection::SIGNATURES.map(|d| self.detection(d));
        if answers.contains(&Answer::Yes) {
            Answer::Yes
        } else if answers.contains(&Answer::Undetermined) {
            Answer::Undetermined
        } else {
            Answer::No
        }
    }

    /// Checks the state of the modifications that suit this machine, and looks
    /// for the leftovers. Comes after [`analyse`], so that an unsupported
    /// machine is refused before the catalogue is read.
    pub fn check_states(&mut self, machine: &dyn Machine, catalogue: &Catalogue) {
        self.states = check_states(machine, catalogue, self);
        let run = |script: &str, limit| machine.run(script, limit);
        self.missing_module = MissingModule::find(catalogue, self, &run);
        self.kept_kernel = kept_kernel(machine);
        self.accepts_fedora = accepts_fedora(self, &run);
        self.driver_signature = DriverSignature::find(catalogue, self, &run);
        self.is_driver_signed_locally = is_driver_signed_locally(self, &run);
    }

    /// The same machine, once its NVIDIA driver works.
    pub(crate) fn with_its_driver(&self) -> Self {
        let mut other = self.clone();
        other.missing_module = None;
        other
    }

    pub(crate) fn state(&self, modification: &Modification) -> State {
        self.states.get(&modification.id)
    }

    /// Whether the machine has it. Incomplete, it is still to do, but nothing takes its
    /// place without being asked.
    pub(crate) fn is_applied(&self, modification: &Modification) -> bool {
        self.states.is_applied(&modification.id)
    }

    /// What the kernel that it would bring is, if it is not at least as new as the others.
    pub(crate) fn older_kernel(&self, modification: &Modification) -> Option<&OlderKernel> {
        self.states.older_kernel(&modification.id)
    }

    pub(crate) fn presence(&self, leftover: &Leftover) -> Presence {
        self.states.get(&leftover.id).into()
    }

    /// The key that signed it, if it is applied and this matters.
    pub(crate) fn signer(&self, modification: &Modification) -> Option<Signer> {
        self.states.signer(&modification.id)
    }
}

/// Why the machine is not supported: no plan can be computed for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    NotFedora {
        found: Option<String>,
    },
    FedoraAtomic,
    UnsupportedVersion {
        found: Option<String>,
    },
    UnsupportedDesktop {
        found: Option<String>,
    },
    /// Always one of the files that identify the system.
    Unreadable {
        path: &'static str,
    },
}

/// Analyses the machine for the session where this program runs.
pub fn analyse(machine: &dyn Machine) -> Result<Analysis, Refusal> {
    analyse_for(machine, || machine.env_var("XDG_CURRENT_DESKTOP"))
}

/// The same, for the session where this gives `XDG_CURRENT_DESKTOP`: `pkexec`
/// clears the environment of the root helper.
pub fn analyse_for(
    machine: &dyn Machine,
    desktop: impl FnOnce() -> Option<String>,
) -> Result<Analysis, Refusal> {
    let unreadable = |path| Refusal::Unreadable { path };

    let os_release = machine
        .read_file(OS_RELEASE)
        .map_err(|_| unreadable(OS_RELEASE))?;
    let id = os_release_field(&os_release, "ID");
    if id.as_deref() != Some("fedora") {
        return Err(Refusal::NotFedora { found: id });
    }
    match machine.read_file(OSTREE_BOOTED) {
        Ok(_) => return Err(Refusal::FedoraAtomic),
        Err(error) if error.kind() == ErrorKind::NotFound => {}
        Err(_) => return Err(unreadable(OSTREE_BOOTED)),
    }
    let version = os_release_field(&os_release, "VERSION_ID");
    let supported = |number: &u32| version.as_deref() == Some(number.to_string().as_str());
    let Some(fedora) = SUPPORTED_FEDORA.into_iter().find(supported) else {
        return Err(Refusal::UnsupportedVersion { found: version });
    };
    let announced = desktop().filter(|value| !value.is_empty());
    let Some(desktop) = announced.as_deref().and_then(recognise_desktop) else {
        return Err(Refusal::UnsupportedDesktop { found: announced });
    };
    Ok(Analysis {
        fedora,
        desktop,
        brand: detect_brand(machine),
        made_by_dell: is_made_by_dell(machine),
        lacks_secure_boot: lacks_secure_boot(machine),
        detections: detect(machine),
        local_key: detect_local_key(machine),
        other_unknown_key: detect_other_unknown_key(machine),
        expected_restart: ExpectedRestart::read(machine),
        eac_entry_blocked_by: blocking_options(machine),
        states: States::default(),
        missing_module: None,
        kept_kernel: None,
        accepts_fedora: false,
        driver_signature: DriverSignature::Unknown,
        is_driver_signed_locally: false,
    })
}

fn os_release_field(os_release: &str, name: &str) -> Option<String> {
    os_release.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key == name).then(|| value.trim_matches(['"', '\'']).to_owned())
    })
}

/// Every name must be known: Budgie announces `Budgie:GNOME`.
fn recognise_desktop(announced: &str) -> Option<Desktop> {
    let all_in = |known: &[&str]| announced.split(':').all(|name| known.contains(&name));
    if all_in(&["GNOME", "GNOME-Classic"]) {
        Some(Desktop::Gnome)
    } else if all_in(&["KDE"]) {
        Some(Desktop::Kde)
    } else {
        None
    }
}
