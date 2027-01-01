//! Whether the machine is supported, and what is known of it. The supported versions of
//! Fedora are here.

use std::collections::BTreeMap;
use std::io::ErrorKind;

use serde::{Deserialize, Serialize};

use crate::detections::{
    Detections, detect, detect_brand, detect_local_key, detect_other_unknown_key,
};
use crate::driver_module::{DriverSignature, MissingModule};
use crate::eac::blocking_options;
use crate::end_of_life::{EndOfLife, SUPPORT_END, end_of_life};
use crate::former_fedora_kernel::FormerFedoraKernel;
use crate::former_key::{
    former_key_signs_kernels, is_driver_signed_locally, mok_keys_sign_kernels,
};
use crate::installed_desktops::installed_desktops;
use crate::kept_kernel::{KeptKernel, accepts_fedora, kept_kernel};
use crate::session_desktop::PlanDesktop;
use crate::setup_mode::{accepts_kernel_in_use, accepts_other_kernels};
use crate::states::{
    OlderKernel, Presence, RunCheck, Signer, States, check_states, check_states_as_root,
};
use crate::unfinished_driver::{UnfinishedDriver, unfinished_driver};
use crate::{
    Answer, Brand, Catalogue, ContraryOption, Date, Detection, ExpectedRestart, Leftover, LocalKey,
    Machine, Modification, State, Warning, notices_here,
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
    /// That of the session, or the only one that is installed if the session has none, as in a
    /// console or by SSH. `None` otherwise, and for root, which only looks at what is installed.
    pub desktop: Option<Desktop>,
    /// Why there is none: [`Warning::UntestedDesktop`] or [`Warning::NoDesktop`].
    pub(crate) desktop_warning: Option<Warning>,
    /// Those whose modifications suit this machine.
    pub(crate) desktops: Vec<Desktop>,
    brand: Option<Brand>,
    detections: Detections,
    local_key: LocalKey,
    other_unknown_key: Answer,
    /// By earlier applications.
    pub expected_restart: Option<ExpectedRestart>,
    /// Only from the day when the user has to know it.
    pub(crate) end_of_life: Option<EndOfLife>,
    /// The startup options that prevented the EAC entry. They may have changed since.
    pub(crate) eac_entry_blocked_by: Vec<ContraryOption>,
    states: States,
    /// What [`Modification::notice_once_there`] says here, by identifier.
    notices_once_there: BTreeMap<String, String>,
    /// Whether the personal key of an older Pixodrome signed all the CachyOS kernels that are there.
    /// Found out on the spot, never from what the interface says: root follows it too.
    pub(crate) former_key_signs_kernels: Answer,
    /// Whether MOK keys that stay signed every CachyOS kernel that is there.
    pub(crate) mok_keys_sign_kernels: Answer,
    /// Without it, the driver of the NVIDIA card does nothing.
    pub(crate) missing_module: Option<MissingModule>,
    pub(crate) kept_kernel: Option<KeptKernel>,
    pub(crate) unfinished_driver: Option<UnfinishedDriver>,
    pub(crate) former_fedora_kernel: Option<FormerFedoraKernel>,
    /// Whether Secure Boot lets another kernel of Fedora come for this driver.
    pub(crate) accepts_fedora: bool,
    /// What Secure Boot does with this driver.
    pub(crate) driver_signature: DriverSignature,
    /// Only known next to the personal key: see [`crate::FormerKeyStep`].
    pub(crate) is_driver_signed_locally: bool,
    /// Only asked in Setup Mode: whether the kernel in use would start with the factory keys.
    /// Never on a guess.
    pub(crate) accepts_kernel_in_use: bool,
    /// The same for the kernels of other programs. Yes where nobody asked.
    pub(crate) accepts_other_kernels: Answer,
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

    /// Checks the state of the modifications that suit this machine, and looks
    /// for the leftovers. Comes after [`analyse`], so that an unsupported
    /// machine is refused before the catalogue is read.
    pub fn check_states(&mut self, machine: &dyn Machine, catalogue: &Catalogue) {
        self.states = check_states(machine, catalogue, self);
        self.notices_once_there = self.find_notices_once_there(machine, catalogue);
        self.kept_kernel = kept_kernel(machine);
        self.unfinished_driver = unfinished_driver(machine);
        let run = |script: &str, limit| machine.run(script, limit);
        self.former_fedora_kernel = FormerFedoraKernel::find(catalogue, self, &run);
        self.check_kernels(catalogue, &run);
    }

    /// The same, for the root helper and for the decision about the kernel, the driver and the key
    /// only. All the checks run as root: the user could change what a program of the user answers.
    /// It comes after [`analyse_as_root`], and only looks at what the plan looks at.
    pub(crate) fn check_decision_states(&mut self, catalogue: &Catalogue, run_as_root: &RunCheck) {
        self.states = check_states_as_root(catalogue, self, run_as_root);
        self.check_kernels(catalogue, run_as_root);
    }

    /// Only for what is there, whoever installed it.
    fn find_notices_once_there(
        &self,
        machine: &dyn Machine,
        catalogue: &Catalogue,
    ) -> BTreeMap<String, String> {
        let there = catalogue.modifications.iter();
        let there = there.filter(|modification| self.is_applied(modification));
        there
            .filter_map(|modification| {
                let notice = modification.notice_once_there.as_slice();
                let says = notices_here(notice, machine).pop()?;
                Some((modification.id.clone(), says))
            })
            .collect()
    }

    /// What is asked besides the states, of the driver and of the kernels.
    fn check_kernels(&mut self, catalogue: &Catalogue, run: &RunCheck) {
        self.missing_module = MissingModule::find(catalogue, self, run);
        self.accepts_fedora = accepts_fedora(self, run);
        self.driver_signature = DriverSignature::find(catalogue, self, run);
        self.is_driver_signed_locally = is_driver_signed_locally(self, run);
        self.accepts_kernel_in_use = accepts_kernel_in_use(self, run);
        self.accepts_other_kernels = accepts_other_kernels(self, run);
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

    /// The same, as the decision knows it, with whether the machine has it.
    pub(crate) fn state_for_decision(&self, modification: &Modification) -> (State, bool) {
        self.states.for_decision(&modification.id)
    }

    /// Whether the machine has it. Incomplete, it is still to do, but nothing takes its
    /// place without being asked.
    pub(crate) fn is_applied(&self, modification: &Modification) -> bool {
        self.states.is_applied(&modification.id)
    }

    /// Whether it is to do, but there all the same.
    pub(crate) fn is_incomplete(&self, modification: &Modification) -> bool {
        self.states.is_incomplete(&modification.id)
    }

    pub(crate) fn notice_once_there(&self, modification: &Modification) -> Option<String> {
        self.notices_once_there.get(&modification.id).cloned()
    }

    /// Whether some of its parts are missing since something changed: see
    /// [`Modification::check_lost`].
    pub(crate) fn has_lost_parts(&self, modification: &Modification) -> bool {
        self.states.has_lost_parts(&modification.id)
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
    /// Older than the supported versions: Fedora is what the user has to update.
    VersionTooOld {
        found: String,
    },
    /// More recent than all of them: Pixodrome is, and the latest one may not support it yet.
    VersionTooRecent {
        found: String,
    },
    /// Not a number, or none.
    UnknownVersion {
        found: Option<String>,
    },
    /// Its end of life is long past: only a release upgrade answers this.
    PastEndOfLife {
        fedora: u32,
        end: Date,
        /// By the clock of this computer, which may be wrong.
        today: Date,
    },
    /// Always one of the files that identify the system.
    Unreadable {
        path: &'static str,
    },
}

/// Analyses the machine for the session where this program runs.
pub fn analyse(machine: &dyn Machine) -> Result<Analysis, Refusal> {
    analyse_with(machine, || {
        let found = PlanDesktop::find(machine);
        let desktops = found.desktop.into_iter().collect();
        (found, desktops)
    })
}

/// The same for the root helper, which does not trust the session: the modifications of every
/// installed desktop suit the machine, and those of the others never do.
pub fn analyse_as_root(machine: &dyn Machine) -> Result<Analysis, Refusal> {
    analyse_with(machine, || {
        let none = PlanDesktop {
            desktop: None,
            warning: None,
        };
        (none, installed_desktops(machine))
    })
}

/// `desktops` gives that of the plan, then those whose modifications suit the machine.
fn analyse_with(
    machine: &dyn Machine,
    desktops: impl FnOnce() -> (PlanDesktop, Vec<Desktop>),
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
    let fedora = supported_version(os_release_field(&os_release, "VERSION_ID"))?;
    let end_of_life = end_of_life(fedora, os_release_field(&os_release, SUPPORT_END), machine)?;
    let (of_plan, desktops) = desktops();
    let detections = detect(machine);
    let former_key_signs_kernels = former_key_signs_kernels(machine, &detections);
    let mok_keys_sign_kernels = mok_keys_sign_kernels(machine, &detections);
    Ok(Analysis {
        fedora,
        desktop: of_plan.desktop,
        desktop_warning: of_plan.warning,
        desktops,
        brand: detect_brand(machine),
        detections,
        former_key_signs_kernels,
        mok_keys_sign_kernels,
        local_key: detect_local_key(machine),
        other_unknown_key: detect_other_unknown_key(machine),
        expected_restart: ExpectedRestart::read(machine),
        end_of_life,
        eac_entry_blocked_by: blocking_options(machine),
        states: States::default(),
        notices_once_there: BTreeMap::new(),
        missing_module: None,
        kept_kernel: None,
        unfinished_driver: None,
        former_fedora_kernel: None,
        accepts_fedora: false,
        driver_signature: DriverSignature::Unknown,
        is_driver_signed_locally: false,
        accepts_kernel_in_use: false,
        accepts_other_kernels: Answer::Yes,
    })
}

fn supported_version(found: Option<String>) -> Result<u32, Refusal> {
    // `parse` alone accepts a sign.
    let is_number = |text: &&str| text.bytes().all(|byte| byte.is_ascii_digit());
    let number = found.as_deref().filter(is_number);
    let Some(number) = number.and_then(|text| text.parse().ok()) else {
        return Err(Refusal::UnknownVersion { found });
    };
    if SUPPORTED_FEDORA.contains(&number) {
        return Ok(number);
    }
    let found = number.to_string();
    Err(if SUPPORTED_FEDORA.iter().all(|known| number > *known) {
        Refusal::VersionTooRecent { found }
    } else {
        Refusal::VersionTooOld { found }
    })
}

fn os_release_field(os_release: &str, name: &str) -> Option<String> {
    os_release.lines().find_map(|line| {
        let (key, value) = line.split_once('=')?;
        (key == name).then(|| value.trim_matches(['"', '\'']).to_owned())
    })
}
