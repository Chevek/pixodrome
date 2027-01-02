//! Before the restarts that the updates lead to, while the NVIDIA driver may not be ready.

use std::fs::{self, Permissions};
use std::io::{self, ErrorKind};
use std::os::unix::fs::PermissionsExt;
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};

use pixodrome_application::background::{BUILDING, BUILDING_ENDS};
use pixodrome_application::flow::{
    AfterFailedBuild, BuildBeforeRestart, BuildEnd, BuildInProgress, FAILED_BUILDS, FailedBuild,
    Preliminaries, PreliminaryStep as Step, UpdateRestart, WITHOUT_MODULE,
};
use pixodrome_application::update::scheduled::SCHEDULED;
use pixodrome_application::{CHANGED_SINCE_START, CHECK_UPDATES};
use pixodrome_engine::{CommandOutput, KEPT_KERNEL_CHECK, Machine};

use crate::fake_computer::fake_machine::FakeMachine;
use crate::fake_computer::{Build, FakeComputer, Other, TestDirectory};
use crate::preliminaries::{assert_nothing_changed, lead};
use crate::search::search;
use crate::support::{choices, ids, saved};

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "performance"
mode = "optional"
default = true
choice = "nvidia"
title = "Performance"
windows = "Driver"
summary = "Installs a driver."
takes_effect = "restart"
needed_to_start = true
check = "check performance"
commands = "install performance"

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"
"#;

/// The kernels of this computer: the driver was never built for the oldest one, and another one is
/// in use.
const NEW: &str = "7.4.0-300.fc45.x86_64";
const OLD: &str = "7.1.2-300.fc45.x86_64";

/// What `/system-update` names then.
const OF_DISCOVER: &str = "/var/lib/PackageKit/prepared-update\n";

use UpdateRestart::{ChangedPackages, Scheduled, ToInstall};
const RESTARTS: [UpdateRestart; 3] = [ToInstall, Scheduled, ChangedPackages];

/// An NVIDIA card with its driver. Root has the fonts to install.
fn computer() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .with_roles(CATALOGUE, &[("performance", "performance-driver")])
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(false, None)
        .command("check performance", 0, "")
        .command("check fonts", 1, "");
    FakeComputer::new(machine).without_module_for(&[OLD])
}

/// A new kernel is there, and its module is being built.
fn building(end: Build) -> FakeComputer {
    let computer = computer().building_a_driver(end);
    computer.without_module_for(&[NEW, OLD])
}

/// Something leads to this restart. `then` receives what comes before it is proposed.
fn lead_to<T>(
    computer: &FakeComputer,
    restart: UpdateRestart,
    then: impl FnOnce(&mut Preliminaries, Step) -> T,
) -> T {
    let machine = &computer.machine;
    match restart {
        ToInstall => machine.change_command(CHECK_UPDATES, 100, ""),
        Scheduled => machine.change_output(SCHEDULED, OF_DISCOVER),
        ChangedPackages => machine.change_output(CHANGED_SINCE_START, "glibc\n"),
    }
    lead(computer, &choices(&[], &[]), true, |preliminaries| {
        if restart == Scheduled {
            let step = preliminaries.next_step();
            assert!(matches!(step, Step::ScheduledUpdate(_)), "{step:?}");
        } else {
            search(computer, preliminaries);
        }
        if restart == ToInstall {
            assert_eq!(preliminaries.next_step(), Step::UpdatesFirst);
        }
        let step = preliminaries.next_step();
        then(preliminaries, step)
    })
}

/// What comes before this restart, if the driver prevents it.
fn before(computer: &FakeComputer, restart: UpdateRestart) -> Option<BuildBeforeRestart> {
    let step = lead_to(computer, restart, |_, step| step);
    match (step, restart) {
        (Step::Build { build, restart: of }, _) if of == restart => Some(build),
        (Step::CalculateNeeds { .. }, ToInstall)
        | (Step::ScheduledRestart { .. }, Scheduled)
        | (Step::ChangedPackages { .. }, ChangedPackages) => None,
        (other, _) => panic!("{restart:?}: {other:?}"),
    }
}

fn in_progress(computer: &FakeComputer, restart: UpdateRestart) -> BuildInProgress {
    match before(computer, restart) {
        Some(BuildBeforeRestart::InProgress(build)) => build,
        other => panic!("{other:?}"),
    }
}

fn failed(kernels: &[&str], next: AfterFailedBuild) -> FailedBuild {
    let kernels = ids(kernels);
    FailedBuild { kernels, next }
}

#[test]
fn nothing_is_said_without_a_build() {
    for restart in RESTARTS {
        assert_eq!(before(&computer(), restart), None);
    }
}

#[test]
fn a_build_that_succeeds_no_longer_prevents_the_restart() {
    for restart in RESTARTS {
        let computer = building(Build::Succeeds);
        let mut build = in_progress(&computer, restart);
        // The oldest kernel still does not have it.
        let computer = computer.without_module_for(&[OLD]);
        assert_eq!(build.wait(&computer.machine), Some(BuildEnd::Ready));
    }
}

#[test]
fn only_the_module_says_that_a_build_failed() {
    for (restart, next) in [
        (ToInstall, AfterFailedBuild::Restart),
        (Scheduled, AfterFailedBuild::Restart),
        (ChangedPackages, AfterFailedBuild::RunAgain),
    ] {
        // For systemd, the first one is a success.
        for end in [Build::Succeeds, Build::Fails] {
            let computer = building(end);
            let end = in_progress(&computer, restart).wait(&computer.machine);
            assert_eq!(end, Some(BuildEnd::Failed(failed(&[NEW], next))));
        }
    }
}

/// Without an NVIDIA driver, or when it is there already: another module is being built.
#[test]
fn a_build_that_no_kernel_lacks_only_has_to_end() {
    for restart in RESTARTS {
        let computer = building(Build::Succeeds).without_module_for(&[]);
        let end = in_progress(&computer, restart).wait(&computer.machine);
        assert_eq!(end, Some(BuildEnd::Ready));
    }
}

/// Counts the time that the waits may take.
struct Clock<'a> {
    machine: &'a FakeMachine,
    waited: Mutex<Duration>,
}

impl Machine for Clock<'_> {
    fn read_file(&self, path: &str) -> io::Result<String> {
        self.machine.read_file(path)
    }

    fn read_bytes(&self, path: &str) -> io::Result<Vec<u8>> {
        self.machine.read_bytes(path)
    }

    fn list_dir(&self, path: &str) -> io::Result<Vec<String>> {
        self.machine.list_dir(path)
    }

    fn env_var(&self, name: &str) -> Option<String> {
        self.machine.env_var(name)
    }

    fn now(&self) -> SystemTime {
        self.machine.now()
    }

    fn run(&self, script: &str, limit: Duration) -> io::Result<CommandOutput> {
        if script == BUILDING_ENDS {
            *self.waited.lock().unwrap() += limit;
        }
        self.machine.run(script, limit)
    }
}

#[test]
fn the_wait_ends_by_itself_after_30_minutes() {
    for restart in RESTARTS {
        let computer = building(Build::NeverEnds);
        let clock = Clock {
            machine: &computer.machine,
            waited: Mutex::default(),
        };
        let mut build = in_progress(&computer, restart);
        let end = loop {
            // The interface is never held for long.
            let before = *clock.waited.lock().unwrap();
            let end = build.wait(&clock);
            assert!(*clock.waited.lock().unwrap() - before <= Duration::from_secs(10));
            if let Some(end) = end {
                break end;
            }
        };
        assert_eq!(end, BuildEnd::Unfinished);
        assert_eq!(*clock.waited.lock().unwrap(), Duration::from_secs(30 * 60));
    }
}

/// Refused, or interrupted after a while.
#[test]
fn a_wait_that_is_abandoned_changes_nothing() {
    // The updates to install may take the place of those that DNF keeps, but not yet.
    for (restart, scheduled) in [
        (ToInstall, Some(Other::Software)),
        (Scheduled, Some(Other::Discover)),
        (ChangedPackages, None),
    ] {
        for turns in [0, 3] {
            let computer = building(Build::NeverEnds);
            let computer = match scheduled {
                Some(other) => computer.with_an_update_of(other),
                None => computer,
            };
            let mut build = in_progress(&computer, restart);
            for _ in 0..turns {
                assert_eq!(build.wait(&computer.machine), None);
            }
            drop(build);
            assert!(scheduled.is_none_or(|other| computer.has_an_update_of(other)));
            assert_eq!(computer.executed(), [""; 0]);
            assert_eq!(computer.restarts(), []);
            assert_eq!(saved(&computer), None);
        }
    }
}

/// The user goes back to the choices, then chooses "Apply" again while another build runs.
#[test]
fn the_wait_of_an_earlier_attempt_leads_nowhere() {
    for restart in RESTARTS {
        let computer = building(Build::Succeeds);
        let mut earlier = in_progress(&computer, restart);
        let computer = computer.without_module_for(&[OLD]);
        assert_eq!(earlier.wait(&computer.machine), Some(BuildEnd::Ready));

        let computer = computer.without_module_for(&[NEW, OLD]);
        lead_to(&computer, restart, |preliminaries, step| {
            let Step::Build {
                build: BuildBeforeRestart::InProgress(build),
                ..
            } = step
            else {
                panic!("{step:?}");
            };
            // Neither that one, nor this one if it has not ended.
            preliminaries.waited(earlier);
            preliminaries.waited(build);
            assert_eq!(preliminaries.next_step(), Step::Stopped, "{restart:?}");
        });
        assert_nothing_changed(&computer);
    }
}

/// The updates to install could have built it again. A restart alone would not.
#[test]
fn the_failure_of_an_earlier_attempt_does_not_advise_another_restart() {
    let computer = building(Build::Fails);
    let mut earlier = in_progress(&computer, ToInstall);
    let told = Some(BuildEnd::Failed(failed(&[NEW], AfterFailedBuild::Restart)));
    assert_eq!(earlier.wait(&computer.machine), told);

    // Something else installed them.
    computer.machine.change_command(CHECK_UPDATES, 0, "");
    lead_to(&computer, ChangedPackages, |preliminaries, step| {
        assert!(matches!(step, Step::Build { .. }), "{step:?}");
        preliminaries.waited(earlier);
        assert_eq!(preliminaries.next_step(), Step::Stopped);
    });
    assert_nothing_changed(&computer);
}

/// A build can start after the end of another.
#[test]
fn a_wait_that_goes_on_again_has_not_ended() {
    let computer = building(Build::Succeeds);
    lead_to(&computer, ToInstall, |preliminaries, step| {
        let Step::Build {
            build: BuildBeforeRestart::InProgress(mut build),
            ..
        } = step
        else {
            panic!("{step:?}");
        };
        assert!(build.wait(&computer.machine).is_some());
        let endless = self::building(Build::NeverEnds);
        assert_eq!(build.wait(&endless.machine), None);
        preliminaries.waited(build);
        assert_eq!(preliminaries.next_step(), Step::Stopped);
    });
}

#[test]
fn not_to_know_is_never_taken_for_a_success() {
    let unknown = |mut computer: FakeComputer, script, error| {
        let machine = std::mem::take(&mut computer.machine);
        computer.machine = machine.failing_command(script, error);
        computer
    };
    // Whether something is being built.
    let computer = unknown(building(Build::Succeeds), BUILDING, ErrorKind::TimedOut);
    in_progress(&computer, ToInstall);
    // When it ends.
    let computer = unknown(
        building(Build::Succeeds),
        BUILDING_ENDS,
        ErrorKind::NotFound,
    );
    let end = in_progress(&computer, ToInstall).wait(&computer.machine);
    assert_eq!(end, Some(BuildEnd::Unfinished));

    // Which kernels have the module, before the wait.
    let computer = building(Build::Succeeds);
    computer.machine.change_command(WITHOUT_MODULE, 126, "");
    let mut build = in_progress(&computer, ToInstall);
    let computer = computer.without_module_for(&[OLD]);
    let end = build.wait(&computer.machine);
    assert_eq!(end, Some(BuildEnd::Unfinished));
    let computer = computer.without_module_for(&[]);
    assert_eq!(build.wait(&computer.machine), Some(BuildEnd::Ready));
    // Or after it.
    let computer = building(Build::Succeeds);
    let mut build = in_progress(&computer, ToInstall);
    computer.machine.change_command(WITHOUT_MODULE, 126, "");
    let end = build.wait(&computer.machine);
    assert_eq!(end, Some(BuildEnd::Unfinished));
}

#[test]
fn an_earlier_failure_only_counts_while_the_module_is_missing() {
    for (restart, next) in [
        (ToInstall, AfterFailedBuild::Restart),
        (Scheduled, AfterFailedBuild::Restart),
        (ChangedPackages, AfterFailedBuild::WithoutRestart),
    ] {
        let computer = computer().having_failed_to_build_for(&[NEW]);
        // It was repaired since.
        assert_eq!(before(&computer, restart), None);

        let counts = Some(BuildBeforeRestart::Failed(failed(&[NEW], next)));
        let computer = computer.without_module_for(&[NEW, OLD]);
        assert_eq!(before(&computer, restart), counts);
        // Nothing says that it was repaired.
        computer.machine.change_command(WITHOUT_MODULE, 126, "");
        assert_eq!(before(&computer, restart), counts);
    }
}

#[test]
fn a_kernel_that_the_plan_already_explains_is_not_a_new_failure() {
    let kept = format!("7.3.1-300.fc45.x86_64 {NEW} 620.1\n");
    for restart in RESTARTS {
        let failed = computer().having_failed_to_build_for(&[NEW]);
        let failed = failed.without_module_for(&[NEW, OLD]);
        failed.machine.change_output(KEPT_KERNEL_CHECK, &kept);
        assert_eq!(before(&failed, restart), None);

        let building = building(Build::Fails);
        building.machine.change_output(KEPT_KERNEL_CHECK, &kept);
        let end = in_progress(&building, restart).wait(&building.machine);
        assert_eq!(end, Some(BuildEnd::Ready));
    }
}

/// `akmods` calls a build that failed a success: systemd then remembers nothing. The real script,
/// with fake tools.
#[test]
fn a_failure_that_systemd_does_not_remember_is_found_in_the_logs_of_akmods() {
    const FORGOTTEN: &str = "7.4.1-300.fc45.x86_64";
    const CUT_SHORT: &str = "7.4.2-300.fc45.x86_64";
    let directory = TestDirectory::new();
    let path = |name: &str| directory.path().join(name);
    let tool = path("driver-module");
    let answers = format!(
        "#!/usr/bin/bash\ncase $1 in\n\
         failures) printf '%s\\n' {FORGOTTEN} {OLD} ;;\n\
         cut-short) [[ $2 == {CUT_SHORT} ]] ;;\nesac\n"
    );
    fs::write(&tool, answers).unwrap();
    fs::set_permissions(&tool, Permissions::from_mode(0o755)).unwrap();
    let failed = |started: &str| {
        let systemctl = format!(
            "systemctl() {{ case $1 in show) {started} ;; *) echo 'akmods@{NEW}.service loaded failed' ;; esac; }}\n"
        );
        let script = FAILED_BUILDS
            .replace(
                "/usr/libexec/pixodrome/pixodrome-driver-module",
                tool.to_str().unwrap(),
            )
            .replace("/var/cache/akmods", directory.path().to_str().unwrap());
        let mut bash = Command::new("/usr/bin/bash");
        let output = bash.arg("-c").arg(systemctl + &script).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap()
    };
    let started = "echo @1800000000";
    assert_eq!(failed(started), format!("{NEW}\n"));

    fs::create_dir(path("nvidia")).unwrap();
    let log = |kernel: &str, end: &str, seconds: u64| {
        let name = format!("nvidia/620.1-1-for-{kernel}.{end}");
        let time = SystemTime::UNIX_EPOCH + Duration::from_secs(seconds);
        let file = fs::File::create(path(&name)).unwrap();
        file.set_modified(time).unwrap();
    };
    // Before this start: systemd would have forgotten it too.
    log(OLD, "failed.log", 1_799_999_999);
    // Since then. The last one succeeded.
    log(FORGOTTEN, "failed.log", 1_800_000_001);
    log(CUT_SHORT, "log", 1_800_000_001);
    log("7.4.3-300.fc45.x86_64", "log", 1_800_000_001);
    let since = format!("{NEW}\n{FORGOTTEN}\n{CUT_SHORT}\n");
    assert_eq!(failed(started), since);
    // Without an answer, all of them: only those without their module count afterwards.
    assert_eq!(failed("false"), format!("{OLD}\n{since}"));
}
