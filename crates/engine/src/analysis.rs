//! Whether the machine is supported, and what is known of it. The supported versions of
//! Fedora are here.

use std::io::ErrorKind;

use serde::{Deserialize, Serialize};

use crate::detections::{
    Detections, detect, detect_brand, detect_local_key, detect_other_unknown_key, lacks_secure_boot,
};
use crate::driver_module::{DriverSignature, MissingModule};
use crate::eac::blocking_options;
use crate::former_key::{former_key_signs_kernels, is_driver_signed_locally};
use crate::kept_kernel::{KeptKernel, accepts_fedora, kept_kernel};
use crate::setup_mode::accepts_kernel_in_use;
use crate::states::{
    OlderKernel, Presence, RunCheck, Signer, States, check_states, check_states_as_root,
};
use crate::suitability::is_relevant;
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
    /// Whether the personal key of an older Pixodrome signed all the CachyOS kernels that are there.
    /// Found out on the spot, never from what the interface says: root follows it too.
    pub(crate) former_key_signs_kernels: Answer,
    /// Without it, the driver of the NVIDIA card does nothing.
    pub(crate) missing_module: Option<MissingModule>,
    pub(crate) kept_kernel: Option<KeptKernel>,
    /// Whether Secure Boot lets another kernel of Fedora come for this driver.
    pub(crate) accepts_fedora: bool,
    /// What Secure Boot does with this driver.
    pub(crate) driver_signature: DriverSignature,
    /// Only known next to the personal key: see [`crate::FormerKeyStep`].
    pub(crate) is_driver_signed_locally: bool,
    /// Only asked in Setup Mode: whether the kernel in use would start with the factory keys.
    /// Never on a guess.
    pub(crate) accepts_kernel_in_use: bool,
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

    /// The same machine, if Secure Boot was in this state, with its factory keys.
    pub(crate) fn if_secure_boot_was(&self, on: bool) -> Self {
        let mut other = self.clone();
        let answer = if on { Answer::Yes } else { Answer::No };
        other.detections.record(Detection::SecureBoot, answer);
        other.detections.record(Detection::SetupMode, Answer::No);
        other
    }

    /// The same machine, if nothing had to be signed.
    pub(crate) fn without_signatures(&self) -> Self {
        let mut other = self.clone();
        other.detections.record(Detection::SecureBoot, Answer::No);
        other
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

    /// Checks the state of the modifications that suit this machine, and looks
    /// for the leftovers. Comes after [`analyse`], so that an unsupported
    /// machine is refused before the catalogue is read.
    pub fn check_states(&mut self, machine: &dyn Machine, catalogue: &Catalogue) {
        self.states = check_states(machine, catalogue, self);
        self.kept_kernel = kept_kernel(machine);
        self.check_kernels(catalogue, &|script, limit| machine.run(script, limit));
    }

    /// The same, for the root helper and for the decision about the kernel, the driver and the key
    /// only: the checks run with the rights of the user (`run`), or of root for those that need
    /// them. It comes after [`analyse_for`], and only looks at what the plan looks at.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the root helper is to judge a list on these facts"
        )
    )]
    pub(crate) fn check_decision_states(
        &mut self,
        catalogue: &Catalogue,
        run: &RunCheck,
        run_as_root: &RunCheck,
    ) {
        let modifications = catalogue.modifications.iter();
        let modifications =
            modifications.filter(|m| m.role.is_some() && is_relevant(m, catalogue, self));
        let leftovers = catalogue.leftovers.iter().filter(|l| l.role.is_some());
        self.states = check_states_as_root(modifications, leftovers, run, run_as_root);
        self.check_kernels(catalogue, run);
    }

    /// What is asked besides the states, of the driver and of the kernels.
    fn check_kernels(&mut self, catalogue: &Catalogue, run: &RunCheck) {
        self.missing_module = MissingModule::find(catalogue, self, run);
        self.accepts_fedora = accepts_fedora(self, run);
        self.driver_signature = DriverSignature::find(catalogue, self, run);
        self.is_driver_signed_locally = is_driver_signed_locally(self, run);
        self.accepts_kernel_in_use = accepts_kernel_in_use(self, run);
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
    let detections = detect(machine);
    let former_key_signs_kernels = former_key_signs_kernels(machine, &detections);
    Ok(Analysis {
        fedora,
        desktop,
        brand: detect_brand(machine),
        lacks_secure_boot: lacks_secure_boot(machine),
        detections,
        former_key_signs_kernels,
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
        accepts_kernel_in_use: false,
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
