//! Before the restarts that the updates of the system lead to: whether the NVIDIA driver is still
//! being built, after an update made without Pixodrome, the wait for its end, and what comes then.
//! Before the restart of the end of an application: whether a build failed without systemd knowing it.
//! The end of an application and Secure Boot have their own rules: [`crate::background`].

use std::io::ErrorKind;
use std::time::Duration;

use pixodrome_engine::{Answer, Machine, Plan, Warning, default_kernel_followed};

use super::task::Task;
use crate::Report;
use crate::background::{BUILDING_ENDS, is_building};

/// The installed kernels without the module of the NVIDIA driver, the newest first. Nothing
/// without this driver, or if nothing builds its module here. Fails without an answer, also if no
/// kernel is found. Needs no root.
pub const WITHOUT_MODULE: &str = r#"
set -o pipefail
tool=/usr/libexec/pixodrome/pixodrome-driver-module
origin="$("$tool" origin)" || exit 126
[[ $origin == built ]] || exit 0
compgen -G "/boot/vmlinuz-*" > /dev/null || exit 126
for file in /boot/vmlinuz-*; do
    kernel="${file##*/vmlinuz-}" status=0
    [[ $kernel != 0-rescue-* ]] || continue
    "$tool" check "$kernel" || status=$?
    case $status in 0) ;; 1) echo "$kernel" ;; *) exit 126 ;; esac
done | "$tool" order
"#;

/// The kernels whose build failed since this computer started, even if something built their module
/// since. systemd often calls a build that failed a success, as `akmods` does: then only its logs
/// tell, which survive a restart. It also believes that a module cut short is finished.
pub const FAILED_BUILDS: &str = r#"
tool=/usr/libexec/pixodrome/pixodrome-driver-module
{
    systemctl list-units --plain --no-legend --state=failed 'akmods@*' 2> /dev/null |
        sed -n 's/^akmods@\(.*\)\.service .*/\1/p'
    started="$(systemctl show --property=UnitsLoadStartTimestamp --timestamp=unix --value)"
    [[ $started == @* ]] || started=@0
    failures="$("$tool" failures)"
    find /var/cache/akmods -path '*/nvidia*/*-for-*.log' -newermt "$started" 2> /dev/null |
        sed 's/.*-for-//; s/\.log$//; s/\.failed$//' | while read -r kernel; do
            if grep -qxF -- "$kernel" <<< "$failures" || "$tool" cut-short "$kernel"; then echo "$kernel"; fi
        done
} | sort -u
"#;

/// Succeeds if Pixodrome only lets a kernel that has the module start by default, and if there is
/// one. Needs no root.
pub const DEFAULT_HAS_MODULE: &str = r#"
[[ -e /etc/kernel/install.d/98-pixodrome-driver-default.install ]] &&
    [[ -n "$(/usr/libexec/pixodrome/pixodrome-driver-module kernels)" ]]
"#;

const QUESTION: Duration = Duration::from_secs(60);
/// How long [`BuildInProgress::wait`] takes at most, and how many times.
const TURN: Duration = Duration::from_secs(10);
const TURNS: u32 = 30 * 60 / 10;

/// The restart that comes next, if the driver allows it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UpdateRestart {
    /// For the updates that Pixodrome would install. To ask about before it downloads anything.
    ToInstall,
    /// For an update that is already scheduled. It stays so, whatever follows.
    Scheduled,
    /// Only advised: the system is up to date, but packages changed since the computer started.
    ChangedPackages,
}

/// What the user must know of the driver before this restart is proposed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildBeforeRestart {
    /// It is being built, or nothing can tell. To propose to wait for the end. Without a yes, or if
    /// the user gives up later, nothing comes next: to run Pixodrome again later.
    InProgress(BuildInProgress),
    /// An earlier build failed, and its module is still missing.
    Failed(FailedBuild),
}

/// A wait that the interface leads. To abandon it changes nothing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuildInProgress {
    restart: UpdateRestart,
    /// The newest kernel without its module, if there is one. `None` if nothing can tell.
    awaited: Option<Option<String>>,
    /// The plan already says that the driver cannot be built for this one.
    explained: Option<String>,
    turns_left: u32,
    /// What the last [`Self::wait`] told. `None` inside: it goes on.
    pub(super) task: Task<Option<BuildEnd>>,
}

/// How the wait ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuildEnd {
    /// The driver no longer prevents the restart: to go on from where the user was.
    Ready,
    Failed(FailedBuild),
    /// It did not end in 30 minutes, or nothing can tell how. Nothing comes next: to run Pixodrome
    /// again later.
    Unfinished,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FailedBuild {
    /// Those that do not have the module. Never empty.
    pub kernels: Vec<String>,
    pub next: AfterFailedBuild,
}

/// What comes once the user knows that the build failed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AfterFailedBuild {
    /// The updates, or their restart, are proposed all the same: they may build it again.
    Restart,
    /// No restart is proposed. This plan was made after the failure: it goes on, and repairs the
    /// driver if it can.
    WithoutRestart,
    /// No restart is proposed, and this plan is older than the failure: to run Pixodrome again, as
    /// another one may repair the driver.
    RunAgain,
}

impl BuildBeforeRestart {
    /// To ask for before each of these restarts is proposed. `None` if the driver does not prevent
    /// it. Needs no root.
    pub(super) fn new(machine: &dyn Machine, plan: &Plan, restart: UpdateRestart) -> Option<Self> {
        let explained = plan.warnings.iter().find_map(|warning| match warning {
            Warning::KernelKept { kept, .. } => Some(kept.newest.clone()),
            _ => None,
        });
        if is_building(machine) {
            let awaited = without_module(machine).map(|kernels| kernels.into_iter().next());
            return Some(Self::InProgress(BuildInProgress {
                restart,
                awaited,
                explained,
                turns_left: TURNS,
                task: Task::new(),
            }));
        }
        let kernels = not_built(machine, explained.as_slice());
        let next = match restart {
            UpdateRestart::ToInstall | UpdateRestart::Scheduled => AfterFailedBuild::Restart,
            UpdateRestart::ChangedPackages => AfterFailedBuild::WithoutRestart,
        };
        (!kernels.is_empty()).then_some(Self::Failed(FailedBuild { kernels, next }))
    }
}

impl BuildInProgress {
    /// Waits for ten seconds at most. `None` if it goes on: to call again, unless the user gives
    /// up. It ends by itself after 30 minutes. A window calls it from a thread of its own.
    pub fn wait(&mut self, machine: &dyn Machine) -> Option<BuildEnd> {
        self.turns_left = self.turns_left.saturating_sub(1);
        let ended = match machine.run(BUILDING_ENDS, TURN) {
            Ok(output) if output.code == Some(0) => Some(self.end(machine)),
            Err(error) if error.kind() == ErrorKind::TimedOut && self.turns_left > 0 => None,
            _ => Some(BuildEnd::Unfinished),
        };
        self.task.end(ended.clone());
        ended
    }

    /// Only the module counts: `akmods` also succeeds without it.
    fn end(&self, machine: &dyn Machine) -> BuildEnd {
        let failed = |kernel: &String| {
            let next = match self.restart {
                UpdateRestart::ToInstall | UpdateRestart::Scheduled => AfterFailedBuild::Restart,
                UpdateRestart::ChangedPackages => AfterFailedBuild::RunAgain,
            };
            BuildEnd::Failed(FailedBuild {
                kernels: vec![kernel.clone()],
                next,
            })
        };
        match &self.awaited {
            Some(None) => BuildEnd::Ready,
            Some(awaited) if *awaited == self.explained => BuildEnd::Ready,
            Some(Some(kernel)) => match without_module(machine) {
                Some(missing) if missing.contains(kernel) => failed(kernel),
                Some(_) => BuildEnd::Ready,
                None => BuildEnd::Unfinished,
            },
            // An older kernel may never have had it: nothing says which one was being built.
            None => match without_module(machine) {
                Some(missing) if missing.is_empty() => BuildEnd::Ready,
                _ => BuildEnd::Unfinished,
            },
        }
    }
}

/// The kernels whose build failed and that still do not have the module, except those that
/// [`Warning::KernelKept`] explains.
fn not_built(machine: &dyn Machine, explained: &[String]) -> Vec<String> {
    let mut kernels = lines(machine, FAILED_BUILDS).unwrap_or_default();
    kernels.retain(|kernel| !explained.contains(kernel));
    if kernels.is_empty() {
        return kernels;
    }
    // Without an answer, nothing says that it was repaired.
    if let Some(missing) = without_module(machine) {
        kernels.retain(|kernel| missing.contains(kernel));
    }
    kernels
}

/// The same, if the next start may be on one of them: no restart is then to be proposed, at the end
/// of an application or to change Secure Boot. Without an application, its report is empty. Needs no
/// root.
pub(super) fn may_start_without_driver(
    machine: &dyn Machine,
    plan: &Plan,
    report: &Report,
) -> Vec<String> {
    let told = plan.warnings.iter().filter_map(|warning| match warning {
        Warning::KernelKept { kept, .. } => Some(kept),
        _ => None,
    });
    let kept = told.chain(&report.kept_kernel);
    let explained: Vec<_> = kept.map(|kept| kept.newest.clone()).collect();
    let kernels = not_built(machine, &explained);
    let is_safe = || {
        let output = machine.run(DEFAULT_HAS_MODULE, QUESTION).ok();
        default_kernel_followed(machine) == Answer::Yes
            && output.and_then(|output| output.code) == Some(0)
    };
    if kernels.is_empty() || is_safe() {
        return Vec::new();
    }
    kernels
}

fn without_module(machine: &dyn Machine) -> Option<Vec<String>> {
    lines(machine, WITHOUT_MODULE)
}

fn lines(machine: &dyn Machine, script: &str) -> Option<Vec<String>> {
    let output = machine.run(script, QUESTION).ok()?;
    let lines = output.stdout.lines().map(str::to_owned);
    (output.code == Some(0)).then(|| lines.collect())
}
