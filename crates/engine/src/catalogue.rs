use std::fmt;

use serde::Deserialize;

use crate::{Desktop, Detection};

/// The modifications Pixodrome knows how to apply, in the order of the file.
#[derive(Debug, Deserialize)]
pub struct Catalogue {
    #[serde(rename = "modification")]
    pub modifications: Vec<Modification>,
}

#[derive(Debug, Deserialize)]
pub struct Modification {
    pub id: String,
    pub mode: Mode,
    /// Whether an optional modification is selected at first.
    #[serde(default)]
    pub default: bool,
    /// The desktops concerned; empty means all of them.
    #[serde(default)]
    pub desktops: Vec<Desktop>,
    /// Detections that are all necessary.
    #[serde(default)]
    pub when: Vec<Detection>,
    /// Detections of which one is enough.
    #[serde(default)]
    pub when_any: Vec<Detection>,
    /// Detections that must all be absent.
    #[serde(default)]
    pub when_none: Vec<Detection>,
    /// Modifications to apply before.
    #[serde(default)]
    pub requires: Vec<String>,
    /// At least one of these must be applied before.
    #[serde(default)]
    pub requires_any: Vec<String>,
    /// With Secure Boot, at least one of these must be applied before.
    #[serde(default)]
    pub requires_if_secure_boot: Vec<String>,
    pub title: String,
    /// What a Windows user knows it as.
    pub windows: String,
    /// Warning to read before choosing.
    pub notice: Option<String>,
    /// Whether a part of it needs an action from the user.
    #[serde(default)]
    pub guided: bool,
    /// Succeeds if the modification is already applied; changes nothing.
    pub check: Option<String>,
    /// The check reads what only root can read.
    #[serde(default)]
    pub check_needs_root: bool,
    /// The check can also report an available update or a missing network.
    #[serde(default)]
    pub check_reports_updates: bool,
    /// Run as root.
    pub commands: String,
    /// Run in the session of the user, without root.
    pub user_commands: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Mode {
    /// Cannot be refused.
    Essential,
    /// Retained unless refused.
    Auto,
    /// Chosen by the user.
    Optional,
}

/// The catalogue cannot be read; the message says where and why.
#[derive(Debug)]
pub struct CatalogueError(toml::de::Error);

impl fmt::Display for CatalogueError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl std::error::Error for CatalogueError {}

pub fn load_catalogue(source: &str) -> Result<Catalogue, CatalogueError> {
    toml::from_str(source).map_err(CatalogueError)
}
