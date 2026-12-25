//! A DNF transaction, and which packages it may remove (docs/adr/0007).

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// What a transaction would change, as shown to the user: the removals first.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize, Serialize)]
pub struct Transaction {
    pub removed: Vec<Removed>,
    pub installed: Vec<Package>,
    pub updated: Vec<Updated>,
    /// The names of the packages whose removal is not declared, sorted. If there
    /// is one, the transaction is blocked.
    pub unexpected: Vec<String>,
}

impl Transaction {
    /// Nothing to install, update or remove.
    pub fn is_empty(&self) -> bool {
        self.removed.is_empty() && self.installed.is_empty() && self.updated.is_empty()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Package {
    pub name: String,
    pub arch: String,
    /// With its release, and its epoch if it has one.
    pub version: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Removed {
    #[serde(flatten)]
    pub package: Package,
    pub cause: RemovalCause,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemovalCause {
    /// Asked for, or in the way of another package.
    Removed,
    /// A package with another name takes its place.
    Replaced,
    /// A kernel that DNF removes when a newer one comes, or a module for it.
    OldKernel,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Updated {
    #[serde(flatten)]
    pub package: Package,
    /// The version that it replaces.
    pub from: Option<String>,
    pub change: UpdateChange,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateChange {
    Upgrade,
    Downgrade,
    Reinstall,
}

/// What DNF does of a package. The names are those of the plugin when it lists a
/// transaction, and those of the history of DNF once it is done.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
pub enum Action {
    #[serde(alias = "I")]
    Install,
    #[serde(alias = "U")]
    Upgrade,
    #[serde(alias = "D")]
    Downgrade,
    #[serde(alias = "R")]
    Reinstall,
    #[serde(alias = "E")]
    Remove,
    /// Its place is taken: by another version, or by another package.
    #[serde(alias = "O")]
    Replaced,
    #[serde(rename = "Reason Change", alias = "C")]
    ReasonChange,
}

/// A package of a transaction, as the plugin gives it.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlannedPackage {
    pub action: Action,
    pub name: String,
    pub arch: String,
    pub evr: String,
    /// Always with the epoch.
    pub full_nevra: String,
}

impl PlannedPackage {
    fn package(&self) -> Package {
        Package {
            name: self.name.clone(),
            arch: self.arch.clone(),
            version: self.evr.clone(),
        }
    }

    fn is_coming(&self) -> bool {
        use Action::{Downgrade, Install, Reinstall, Upgrade};
        matches!(self.action, Install | Upgrade | Downgrade | Reinstall)
    }

    /// Whether this one, which leaves, is another version of that one.
    fn is_other_version_of(&self, coming: &Self) -> bool {
        let same_arch =
            self.arch == coming.arch || self.arch == "noarch" || coming.arch == "noarch";
        self.name == coming.name && same_arch
    }
}

/// An installed package of which DNF keeps several versions, as the kernel.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallOnly {
    pub name: String,
    pub arch: String,
    pub full_nevra: String,
}

/// The kernels of the machine, for the exception about the old ones.
pub struct Kernels<'a> {
    pub installed: &'a [InstallOnly],
    /// How many versions DNF keeps, 0 for all.
    pub limit: usize,
    /// What an installed package requires, one line each.
    pub requires: &'a dyn Fn(&str) -> Vec<String>,
}

/// What the control wrote about a transaction, before it could start.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Record {
    pub transaction: Transaction,
    /// Everything that DNF will write in its history if it runs it.
    pub changes: BTreeSet<Change>,
    /// The message that blocks it, which DNF must then print.
    pub refusal: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
pub struct Change {
    pub action: Action,
    /// With the epoch.
    pub nevra: String,
}

impl Record {
    /// Judges a transaction. Only the removals that `declared` names are accepted,
    /// apart from the two exceptions of docs/adr/0007. `token` makes the refusal
    /// recognisable.
    pub fn judge(
        packages: &[PlannedPackage],
        kernels: &Kernels,
        declared: &[String],
        token: &str,
    ) -> Self {
        let mut transaction = Transaction::default();
        let mut unexpected = BTreeSet::new();
        let old_kernels: Vec<_> = packages
            .iter()
            .filter(|package| is_old_kernel(package, packages, kernels))
            .collect();
        for package in packages {
            let mut update = |change| {
                transaction.updated.push(Updated {
                    package: package.package(),
                    from: replaced_version(package, packages),
                    change,
                });
            };
            let cause = match package.action {
                Action::ReasonChange => continue,
                Action::Install => {
                    transaction.installed.push(package.package());
                    continue;
                }
                Action::Upgrade => {
                    update(UpdateChange::Upgrade);
                    continue;
                }
                Action::Downgrade => {
                    update(UpdateChange::Downgrade);
                    continue;
                }
                Action::Reinstall => {
                    update(UpdateChange::Reinstall);
                    continue;
                }
                Action::Replaced if has_other_version(package, packages) => continue,
                Action::Replaced => RemovalCause::Replaced,
                Action::Remove if leaves_with(package, &old_kernels, kernels) => {
                    RemovalCause::OldKernel
                }
                Action::Remove => RemovalCause::Removed,
            };
            if cause != RemovalCause::OldKernel && !is_declared(&package.name, declared) {
                unexpected.insert(package.name.clone());
            }
            let package = package.package();
            transaction.removed.push(Removed { package, cause });
        }
        transaction.unexpected = unexpected.into_iter().collect();
        let names = transaction.unexpected.join(", ");
        let refusal = (!names.is_empty())
            .then(|| format!("Pixodrome [{token}] blocks removals that are not declared: {names}"));
        let changes = packages.iter().map(|package| Change {
            action: package.action,
            nevra: package.full_nevra.clone(),
        });
        Self {
            transaction,
            changes: changes.collect(),
            refusal,
        }
    }
}

/// Whether the catalogue names it, whole or by its beginning.
fn is_declared(name: &str, declared: &[String]) -> bool {
    declared.iter().any(|entry| match entry.strip_suffix('*') {
        Some(start) => name.starts_with(start),
        None => entry == name,
    })
}

/// Whether another version of this package comes.
fn has_other_version(package: &PlannedPackage, all: &[PlannedPackage]) -> bool {
    let mut coming = all.iter().filter(|other| other.is_coming());
    coming.any(|other| package.is_other_version_of(other))
}

/// The version whose place an update takes, on the same architecture if possible.
fn replaced_version(update: &PlannedPackage, packages: &[PlannedPackage]) -> Option<String> {
    let old = |package: &&PlannedPackage| {
        package.action == Action::Replaced && package.is_other_version_of(update)
    };
    let mut candidates: Vec<_> = packages.iter().filter(old).collect();
    candidates.sort_by_key(|package| package.arch != update.arch);
    candidates.first().map(|package| package.evr.clone())
}

/// DNF does not say why it removes a kernel. It is an old one if a newer version
/// comes in its place, and if as many stay as DNF keeps: any other removal of a
/// kernel must be declared.
fn is_old_kernel(package: &PlannedPackage, all: &[PlannedPackage], kernels: &Kernels) -> bool {
    let is_install_only = |installed: &InstallOnly| installed.full_nevra == package.full_nevra;
    if package.action != Action::Remove
        || kernels.limit == 0
        || !kernels.installed.iter().any(is_install_only)
    {
        return false;
    }
    let same = |name: &str, arch: &str| name == package.name && arch == package.arch;
    let count = |matches: fn(&PlannedPackage) -> bool| {
        let same = all.iter().filter(|other| same(&other.name, &other.arch));
        same.filter(|other| matches(other)).count()
    };
    let installed = kernels.installed.iter();
    let installed = installed.filter(|k| same(&k.name, &k.arch)).count();
    let coming = count(|other| other.action == Action::Install);
    let leaving = count(|other| matches!(other.action, Action::Remove | Action::Replaced));
    coming > 0 && installed + coming >= kernels.limit + leaving
}

/// Whether this is one of these old kernels, or a module built for one of them.
fn leaves_with(
    package: &PlannedPackage,
    old_kernels: &[&PlannedPackage],
    kernels: &Kernels,
) -> bool {
    if old_kernels.is_empty() {
        return false;
    }
    if old_kernels
        .iter()
        .any(|kernel| kernel.full_nevra == package.full_nevra)
    {
        return true;
    }
    let requires = (kernels.requires)(&package.full_nevra);
    old_kernels.iter().any(|kernel| {
        let version = kernel.evr.rsplit(':').next().unwrap_or(&kernel.evr);
        let needed = format!("kernel-uname-r = {version}.{}", kernel.arch);
        requires.contains(&needed)
    })
}
