use std::collections::BTreeSet;
use std::io::ErrorKind;
use std::time::Duration;

use pixodrome_engine::Machine;

use crate::update::held::{HeldBack, held_back};

/// Whether DNF has something to install, without root: it only writes to the cache of dnf
/// in the home directory. Ends with 0 if not, 100 if so, [`ONLY_HELD_BACK`] if the last
/// update left out all of it, or another code if it cannot tell.
/// Prints the repositories that do not answer, which are never a failure here.
///
/// `check-upgrade` alone announces without end a package that needs something held back:
/// only `upgrade` tells it. The first one accepts with -y the keys of the repositories that
/// sign their lists. DNF only names a repository that it skips in its log.
///
/// A user without lists of their own would first get those of root, whatever their age and
/// despite `--refresh`: updates published since would be missed, hence no `system_cachedir`.
pub const CHECK_UPDATES: &str = r#"
logs="$(mktemp -d)" && trap 'rm -rf "$logs"' EXIT || exit 1
options=(--setopt=logdir="$logs" --setopt='*.skip_if_unavailable=1' --setopt=system_cachedir=/nonexistent)
code=0
dnf -q -y check-upgrade --refresh "${options[@]}" > /dev/null || code=$?
unreachable="$(sed -n 's/.* Error loading repo "\([^"]*\)".*/\1/p' "$logs/dnf5.log")" || exit 1
for repository in $(sort -u <<< "$unreachable"); do
    echo "$repository"
    options+=(--disable-repo="$repository")
done
(( code == 100 )) || exit "$code"
answer="$(dnf -q upgrade --assumeno "${options[@]}" 2>&1)" && exit 0
if [[ $answer == *"Operation aborted by the user."* ]]; then
    /usr/libexec/pixodrome/pixodrome-module-build only-held <<< "$answer" 2> /dev/null && exit 101
    exit 100
fi
echo "$answer" >&2
exit 1
"#;

/// How [`CHECK_UPDATES`] ends if only what [`held_back`] gives is left.
pub const ONLY_HELD_BACK: i32 = 101;

/// All the lists may have to be downloaded, on a slow connection.
const LIMIT: Duration = Duration::from_secs(300);

/// The repositories that Fedora itself does not let DNF skip. All the others are only
/// named, even that of Cisco, which comes with them.
const OF_FEDORA: [&str; 3] = ["fedora", "updates", "updates-testing"];

/// What the search for system updates found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpdateSearch {
    pub updates: SystemUpdates,
    /// The other repositories that did not answer: what they have is not known.
    pub unreachable: Vec<String>,
}

/// Whether DNF has updates of the system to install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SystemUpdates {
    None,
    Available,
    /// All that is left waits because the NVIDIA driver does not build: nothing is required.
    HeldBack(HeldBack),
    /// Never to take for [`Self::None`].
    Unknown(UnknownUpdates),
}

/// Why nobody knows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnknownUpdates {
    /// These repositories of Fedora did not answer: no network, for example.
    Unreachable(Vec<String>),
    TimedOut,
    /// With the last message of DNF, perhaps empty and not translated.
    Failed(String),
}

/// Always asks the repositories. It may take a while.
pub fn system_updates(machine: &dyn Machine) -> UpdateSearch {
    let failed = |detail: String| UpdateSearch {
        updates: SystemUpdates::Unknown(UnknownUpdates::Failed(detail)),
        unreachable: Vec::new(),
    };
    let output = match machine.run(CHECK_UPDATES, LIMIT) {
        Ok(output) => output,
        Err(error) if error.kind() == ErrorKind::TimedOut => {
            return UpdateSearch {
                updates: SystemUpdates::Unknown(UnknownUpdates::TimedOut),
                unreachable: Vec::new(),
            };
        }
        Err(error) => return failed(error.to_string()),
    };
    let (of_fedora, unreachable): (Vec<_>, Vec<_>) = output
        .stdout
        .lines()
        .map(str::to_owned)
        .partition(|id| OF_FEDORA.contains(&id.as_str()));
    let updates = match output.code {
        _ if !of_fedora.is_empty() => {
            SystemUpdates::Unknown(UnknownUpdates::Unreachable(of_fedora))
        }
        Some(0) => SystemUpdates::None,
        Some(ONLY_HELD_BACK) => {
            held_back(machine).map_or(SystemUpdates::Available, SystemUpdates::HeldBack)
        }
        Some(100) => SystemUpdates::Available,
        _ => {
            let mut lines = output.stderr.lines().rev();
            let last = lines.find(|line| !line.trim().is_empty());
            return failed(last.unwrap_or_default().trim().to_owned());
        }
    };
    UpdateSearch {
        updates,
        unreachable,
    }
}

/// Prints the packages that only a restart puts into use, and that changed since the start
/// of the computer. The same comparison as `dnf needs-restarting`, without the network nor
/// its plugin.
pub const CHANGED_SINCE_START: &str = r#"
started="$(systemctl show --property=UnitsLoadStartTimestamp --timestamp=unix --value)" || exit 1
[[ $started == @* ]] || exit 1
rpm -qa --queryformat '%{INSTALLTIME} %{NAME}\n' \
    'kernel*-core' glibc systemd dbus-broker linux-firmware microcode_ctl |
    while read -r installed name; do (( installed <= ${started#@} )) || echo "$name"; done
"#;

/// The packages of the system that wait for a restart. Empty if nothing can tell.
pub fn changed_since_start(machine: &dyn Machine) -> Vec<String> {
    let output = machine.run(CHANGED_SINCE_START, Duration::from_secs(60));
    let output = output.ok().filter(|output| output.code == Some(0));
    let names = output.map(|output| output.stdout).unwrap_or_default();
    let names: BTreeSet<_> = names.lines().map(str::to_owned).collect();
    names.into_iter().collect()
}
