use std::io::ErrorKind;

use serde::Deserialize;

use crate::Machine;

const OS_RELEASE: &str = "/etc/os-release";
/// Present only on Fedora Atomic, whose system files `dnf` cannot change.
const OSTREE_BOOTED: &str = "/run/ostree-booted";

/// The versions of Fedora that Pixodrome supports.
pub const SUPPORTED_FEDORA: [u32; 2] = [44, 45];

/// What the engine knows about a supported machine.
#[derive(Debug)]
pub struct Analysis {
    /// Version of Fedora.
    pub fedora: u32,
    pub desktop: Desktop,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Desktop {
    Gnome,
    Kde,
}

/// A finding about the machine that makes a modification relevant.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum Detection {
    #[serde(rename = "gpu-amd")]
    GpuAmd,
    #[serde(rename = "gpu-intel-recent")]
    GpuIntelRecent,
    #[serde(rename = "gpu-nvidia-current")]
    GpuNvidiaCurrent,
    #[serde(rename = "gpu-nvidia-580xx")]
    GpuNvidia580xx,
    #[serde(rename = "cpu-x86-64-v3")]
    CpuV3,
    /// Level v2 of x86-64 without v3.
    #[serde(rename = "cpu-x86-64-v2-only")]
    CpuV2Only,
    #[serde(rename = "uefi")]
    Uefi,
    #[serde(rename = "secure-boot")]
    SecureBoot,
    #[serde(rename = "tpm2")]
    Tpm2,
    #[serde(rename = "iommu")]
    Iommu,
    #[serde(rename = "btrfs")]
    Btrfs,
    /// At least one enrolled MOK is not a recognised key.
    #[serde(rename = "unknown-mok")]
    UnknownMok,
    #[serde(rename = "nvidia-with-secure-boot")]
    NvidiaWithSecureBoot,
}

/// The result of a detection. Yes and no will come with the first detection
/// that is programmed: every `match` is exhaustive, so that the compiler then
/// points at the rules to write.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Answer {
    Undetermined,
}

impl Analysis {
    pub fn detection(&self, _detection: Detection) -> Answer {
        Answer::Undetermined
    }
}

/// Why the machine is not supported: no plan can be computed for it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refusal {
    NotFedora { found: Option<String> },
    FedoraAtomic,
    UnsupportedVersion { found: Option<String> },
    UnsupportedDesktop { found: Option<String> },
    Unreadable { path: String },
}

pub fn analyse(machine: &dyn Machine) -> Result<Analysis, Refusal> {
    let unreadable = |path: &str| Refusal::Unreadable { path: path.into() };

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
    let announced = machine
        .env_var("XDG_CURRENT_DESKTOP")
        .filter(|value| !value.is_empty());
    let Some(desktop) = announced.as_deref().and_then(recognise_desktop) else {
        return Err(Refusal::UnsupportedDesktop { found: announced });
    };
    Ok(Analysis { fedora, desktop })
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
