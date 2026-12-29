//! A DNF transaction, and which packages it may remove (docs/adr/0007).

use std::cmp::Ordering;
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
    /// Only for the preliminary update: the names of the packages that leave if the user
    /// confirms it, sorted.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub to_confirm: Vec<String>,
}

impl Transaction {
    /// Nothing to install, update or remove.
    pub fn is_empty(&self) -> bool {
        self.removed.is_empty() && self.installed.is_empty() && self.updated.is_empty()
    }

    /// The packages that leave only if the user confirms it.
    pub fn removals_to_confirm(&self) -> Vec<Removed> {
        let removed = self.removed.iter().filter(|removed| {
            removed.cause != RemovalCause::OldKernel
                && self.to_confirm.contains(&removed.package.name)
        });
        removed.cloned().collect()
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

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum RemovalCause {
    /// Asked for, or in the way of another package.
    Removed,
    /// A package with another name takes its place.
    Replaced,
    /// A kernel that DNF removes when a newer one comes, or a module for it.
    OldKernel,
    /// That of a newer helper.
    #[serde(untagged)]
    Other(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct Updated {
    #[serde(flatten)]
    pub package: Package,
    /// The version that it replaces.
    pub from: Option<String>,
    pub change: UpdateChange,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum UpdateChange {
    Upgrade,
    Downgrade,
    Reinstall,
    /// That of a newer helper.
    #[serde(untagged)]
    Other(String),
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

impl Action {
    fn brings_a_package(self) -> bool {
        use Action::{Downgrade, Install, Reinstall, Upgrade};
        matches!(self, Install | Upgrade | Downgrade | Reinstall)
    }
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
        self.action.brings_a_package()
    }

    /// Whether this one, which leaves, is another version of that one.
    fn is_other_version_of(&self, coming: &Self) -> bool {
        is_other_version((&self.name, &self.arch), (&coming.name, &coming.arch))
    }
}

/// Whether these names and architectures are those of one package, that may have
/// become `noarch` or no longer be.
fn is_other_version(one: (&str, &str), other: (&str, &str)) -> bool {
    one.0 == other.0 && (one.1 == other.1 || one.1 == "noarch" || other.1 == "noarch")
}

/// An installed package of which DNF keeps several versions, as the kernel.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InstallOnly {
    pub name: String,
    pub arch: String,
    pub full_nevra: String,
}

impl InstallOnly {
    fn evr(&self) -> Option<&str> {
        let evr = self.full_nevra.strip_prefix(&self.name)?;
        evr.strip_prefix('-')?
            .strip_suffix(&self.arch)?
            .strip_suffix('.')
    }
}

/// Which packages a transaction may remove, or replace by one of another name, apart from
/// the old kernels. Never the running kernel, nor the default one.
#[derive(Debug, Clone, Copy)]
pub enum Removals<'a> {
    /// Those that the catalogue declares: any other is blocked.
    Declared(&'a [String]),
    /// Any, as the user confirms them before they are done. Only for the preliminary update.
    ToConfirm,
}

/// The kernels of the machine, for the exception about the old ones.
pub struct Kernels<'a> {
    pub installed: &'a [InstallOnly],
    /// As `uname -r` gives it.
    pub running: &'a str,
    /// The one that the next start takes, in the same form. `None` if nothing tells it.
    pub default: Option<&'a str>,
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

impl Change {
    /// Its name and its architecture. Neither the version nor the release has a `-`.
    fn package(&self) -> Option<(&str, &str)> {
        let (rest, arch) = self.nevra.rsplit_once('.')?;
        Some((rest.rsplitn(3, '-').nth(2)?, arch))
    }
}

/// Whether a transaction done removed a package, or replaced it by one of another
/// name.
pub fn removes_a_package(changes: &BTreeSet<Change>) -> bool {
    changes.iter().any(|change| match change.action {
        Action::Remove => true,
        Action::Replaced => !changes.iter().any(|other| {
            other.action.brings_a_package()
                && change
                    .package()
                    .zip(other.package())
                    .is_some_and(|(old, new)| is_other_version(old, new))
        }),
        _ => false,
    })
}

impl Record {
    /// Judges a transaction. Only these removals are accepted, apart from the
    /// exceptions of docs/adr/0007. `token` makes the refusal recognisable.
    pub fn judge(
        packages: &[PlannedPackage],
        kernels: &Kernels,
        removals: Removals,
        token: &str,
    ) -> Self {
        let mut transaction = Transaction::default();
        let (mut unexpected, mut to_confirm) = (BTreeSet::new(), BTreeSet::new());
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
            match removals {
                _ if is_needed_kernel(package, kernels) => {
                    unexpected.insert(package.name.clone());
                }
                _ if cause == RemovalCause::OldKernel => {}
                Removals::Declared(declared) if is_declared(&package.name, declared) => {}
                Removals::Declared(_) if are_useless_headers(package, packages, kernels) => {}
                Removals::ToConfirm => {
                    to_confirm.insert(package.name.clone());
                }
                Removals::Declared(_) => {
                    unexpected.insert(package.name.clone());
                }
            }
            let package = package.package();
            transaction.removed.push(Removed { package, cause });
        }
        transaction.unexpected = unexpected.into_iter().collect();
        transaction.to_confirm = to_confirm.into_iter().collect();
        let names = transaction.unexpected.join(", ");
        let refusal = (!names.is_empty()).then(|| {
            format!(
                "Pixodrome [{token}] blocks these removals, not declared or of a kernel that must \
                 stay: {names}"
            )
        });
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
/// comes in its place, and if as many stay as DNF keeps. Never the newest one
/// installed, nor the running one, nor the default one: any other removal of a kernel must be
/// declared, and those two never leave.
fn is_old_kernel(package: &PlannedPackage, all: &[PlannedPackage], kernels: &Kernels) -> bool {
    if package.action != Action::Remove || kernels.limit == 0 || !is_install_only(package, kernels)
    {
        return false;
    }
    let same = |name: &str, arch: &str| name == package.name && arch == package.arch;
    let is_newer = |k: &InstallOnly| {
        same(&k.name, &k.arch)
            && k.evr()
                .is_some_and(|evr| compare_evr(evr, &package.evr).is_gt())
    };
    if is_needed_kernel(package, kernels) || !kernels.installed.iter().any(is_newer) {
        return false;
    }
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

fn is_install_only(package: &PlannedPackage, kernels: &Kernels) -> bool {
    let mut installed = kernels.installed.iter();
    installed.any(|installed| installed.full_nevra == package.full_nevra)
}

/// Whether this is a package of the kernel in use, or of the one of the next start.
fn is_needed_kernel(package: &PlannedPackage, kernels: &Kernels) -> bool {
    let (_, version) = split_epoch(&package.evr);
    let version = format!("{version}.{}", package.arch);
    is_install_only(package, kernels)
        && (kernels.running == version || kernels.default == Some(&version))
}

/// Whether this is one of these old kernels, its headers, or a module built for one of them.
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
        .any(|kernel| kernel.full_nevra == package.full_nevra || is_headers_of(package, kernel))
    {
        return true;
    }
    let requires = (kernels.requires)(&package.full_nevra);
    old_kernels.iter().any(|kernel| {
        let (_, version) = split_epoch(&kernel.evr);
        let needed = format!("kernel-uname-r = {version}.{}", kernel.arch);
        requires.contains(&needed)
    })
}

/// DNF counts the headers apart from the kernels: they can leave without any others that come.
fn is_headers_of(package: &PlannedPackage, kernel: &PlannedPackage) -> bool {
    let flavour = package.name.strip_suffix("-devel");
    flavour.is_some_and(|name| kernel.name.strip_suffix("-core") == Some(name))
        && (&package.evr, &package.arch) == (&kernel.evr, &kernel.arch)
}

/// Whether these are the headers of a kernel that is not there and does not come. They came
/// alone, to build the NVIDIA driver for it, and it could not be built.
fn are_useless_headers(
    package: &PlannedPackage,
    all: &[PlannedPackage],
    kernels: &Kernels,
) -> bool {
    let Some(flavour) = package.name.strip_suffix("-devel") else {
        return false;
    };
    let core = format!("{flavour}-core");
    let version = split_epoch(&package.evr);
    let is_there = kernels.installed.iter().any(|kernel| {
        (&kernel.name, &kernel.arch) == (&core, &package.arch)
            && kernel.evr().is_none_or(|evr| split_epoch(evr) == version)
    });
    let comes = all.iter().any(|other| {
        other.is_coming()
            && (&other.name, &other.arch) == (&core, &package.arch)
            && split_epoch(&other.evr) == version
    });
    package.action == Action::Remove
        && is_install_only(package, kernels)
        && !is_needed_kernel(package, kernels)
        && !is_there
        && !comes
}

/// Without an epoch, it is 0.
fn split_epoch(evr: &str) -> (&str, &str) {
    evr.split_once(':').unwrap_or(("0", evr))
}

/// Which one is newer, as RPM orders them.
fn compare_evr(one: &str, other: &str) -> Ordering {
    let ((epoch, one), (other_epoch, other)) = (split_epoch(one), split_epoch(other));
    let (version, release) = one.split_once('-').unwrap_or((one, ""));
    let (other_version, other_release) = other.split_once('-').unwrap_or((other, ""));
    compare_versions(epoch, other_epoch)
        .then_with(|| compare_versions(version, other_version))
        .then_with(|| compare_versions(release, other_release))
}

/// The algorithm of `rpmvercmp`: number by number and word by word. `~` comes
/// before the end, `^` after it but before anything else.
fn compare_versions(mut one: &str, mut other: &str) -> Ordering {
    let ignored = |c: char| !c.is_ascii_alphanumeric() && c != '~' && c != '^';
    loop {
        one = one.trim_start_matches(ignored);
        other = other.trim_start_matches(ignored);
        let (first, second) = (part(one), part(other));
        let order = rank(first).cmp(&rank(second)).then_with(|| {
            let is_number = first.starts_with(|c: char| c.is_ascii_digit());
            if !is_number {
                return first.cmp(second);
            }
            let [first, second] = [first, second].map(|part| part.trim_start_matches('0'));
            first.len().cmp(&second.len()).then(first.cmp(second))
        });
        if order.is_ne() || first.is_empty() {
            return order;
        }
        one = &one[first.len()..];
        other = &other[second.len()..];
    }
}

/// The first number, word or sign of a version.
fn part(version: &str) -> &str {
    let length = |same: fn(&char) -> bool| version.chars().take_while(same).count();
    let end = match version.chars().next() {
        Some('~' | '^') => 1,
        Some(c) if c.is_ascii_digit() => length(char::is_ascii_digit),
        _ => length(char::is_ascii_alphabetic),
    };
    &version[..end]
}

fn rank(part: &str) -> u8 {
    match part.chars().next() {
        Some('~') => 0,
        None => 1,
        Some('^') => 2,
        Some(c) if c.is_ascii_alphabetic() => 3,
        Some(_) => 4,
    }
}
