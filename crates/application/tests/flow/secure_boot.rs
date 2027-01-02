//! The change of Secure Boot, as a window leads it: whether it is possible, what comes before, and
//! the restart into the settings of the firmware, never given too early.

use std::fs;
use std::io::ErrorKind;
use std::time::{SystemTime, UNIX_EPOCH};

use pixodrome_application::background::{BUILD_FAILED, BUILDING};
use pixodrome_application::flow::{
    Awaited, ChoicesOutcome, CodeAdvice, DEFAULT_HAS_MODULE, During, FAILED_BUILDS,
    FirmwareRestart, FirmwareSettings, LostCode, PreliminaryStep as Step, Question, Remaining,
    RestartReason, RestartRequest, SecureBootChange, SecureBootInputs, SecureBootNext,
    SecureBootPreparation, SecureBootPrepared, SecureBootRefusal, SecureBootTurn, WITHOUT_MODULE,
    plan,
};
use pixodrome_application::session::{Ending, Restart};
use pixodrome_application::{DriverBuild, MokRequest};
use pixodrome_engine::{
    Choices, DRIVER_MODULE_CHECK, DRIVER_MODULE_KERNELS, EXPECTED_RESTART, INSTALLED_CATALOGUE,
    KEPT_KERNEL_CHECK, KernelRefusal, Machine, Obstacle, REMOTE_SESSION_CHECK, RefusedKernels,
    Warning,
};

use crate::authorisation::final_agreement;
use crate::end::{YES, assert_proposes_no_restart};
use crate::fake_computer::fake_machine::{FakeMachine, unknown_mok};
use crate::fake_computer::{Build, Execution, FakeComputer, Other};
use crate::preliminaries::assert_nothing_changed;
use crate::remote::by_ssh;
use crate::search::search;
use crate::support::{choices, ids, saved};

/// The kernels and the drivers of the real catalogue, in short.
const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
commands = "install fonts"

[[modification]]
id = "fast-kernel"
mode = "optional"
default = true
when_none = ["secure-boot"]
title = "Fast Kernel"
windows = "None"
summary = "Installs a kernel."
check = "check fast-kernel"
takes_effect = "restart"
needed_to_start = true
commands = "install fast-kernel"

[[modification]]
id = "driver-key"
mode = "auto"
on_demand = true
title = "Driver Key"
windows = "None"
summary = "Asks for a key."
check = "check driver-key"
check_pending = "check pending driver-key"
mok_request = "asks driver-key"
takes_effect = "restart"
needed_to_start = true
commands = "ask driver-key"

[[modification]]
id = "fast-driver"
mode = "optional"
default = false
choice = "nvidia"
when = ["gpu-nvidia-current"]
title = "Fast Driver"
windows = "Driver"
summary = "Installs a driver."
check = "check fast-driver"
check_in_place = "find fast-driver"
takes_effect = "restart"
needed_to_start = true
commands = "install fast-driver"

[[modification]]
id = "signed-driver"
mode = "optional"
default = false
choice = "nvidia"
when = ["gpu-nvidia-current"]
title = "Signed Driver"
windows = "Driver"
summary = "Installs a signed driver."
check = "check signed-driver"
takes_effect = "restart"
needed_to_start = true
commands = "install signed-driver"

[[modification]]
id = "fedora-default"
mode = "optional"
default = false
title = "Fedora by Default"
windows = "msconfig"
summary = "Starts the kernel of Fedora by default."
check = "check fedora-default"
takes_effect = "restart"
needed_to_start = true
commands = "set fedora-default"

[[modification]]
id = "camera"
mode = "optional"
default = false
category = "software"
needs_module = true
title = "Camera"
windows = "Virtual Camera"
summary = "Installs a virtual camera."
check = "check camera"
commands = "install camera"
uninstall_summary = "Removes the camera."
uninstall_commands = "remove camera"
"#;

const ROLES: [(&str, &str); 5] = [
    ("fast-kernel", "install-cachyos-lto"),
    ("driver-key", "enrol-universal-blue-key"),
    ("fast-driver", "performance-driver"),
    ("signed-driver", "protected-driver"),
    ("fedora-default", "fedora-by-default"),
];

const RECENT_PROCESSOR: &str = "flags : cx16 lahf_lm pni popcnt sse4_1 sse4_2 ssse3 \
    abm avx avx2 bmi1 bmi2 f16c fma movbe xsave";

const NVIDIA: (&str, &str) = ("0x10de", "0x2b85");
const AMD: (&str, &str) = ("0x1002", "0x744c");

/// What changes a machine.
type Change = fn(FakeMachine) -> FakeMachine;

/// With this card, and where these modifications are applied. All that can be run succeeds.
fn computer(
    card: (&str, &str),
    firmware: impl FnOnce(FakeMachine) -> FakeMachine,
    applied: &[&str],
) -> FakeComputer {
    let mut machine = firmware(
        FakeMachine::fedora("45", "GNOME")
            .with_roles(CATALOGUE, &ROLES)
            .pci(&[(card.0, card.1, "0x030000")])
            .file("/proc/cpuinfo", RECENT_PROCESSOR)
            .command("asks driver-key", 0, "")
            .command("check pending driver-key", 1, "")
            .command("find fast-driver", 1, ""),
    );
    for id in [
        "fonts",
        "fast-kernel",
        "driver-key",
        "fast-driver",
        "signed-driver",
        "fedora-default",
        "camera",
    ] {
        let code = i32::from(!applied.contains(&id));
        machine = machine.command(&format!("check {id}"), code, "");
    }
    let done = |check| Execution::succeeds().changing(check, 0);
    FakeComputer::new(machine)
        .when_run("install fonts", done("check fonts"))
        .when_run("install fast-kernel", done("check fast-kernel"))
        .when_run("ask driver-key", done("check pending driver-key"))
        .when_run(
            "install signed-driver",
            done("check signed-driver").changing("check fast-driver", 1),
        )
        .when_run("set fedora-default", done("check fedora-default"))
        .listing_mok_requests("[key 1]", "")
}

fn off(machine: FakeMachine) -> FakeMachine {
    machine.secure_boot(false, None)
}

fn on(machine: FakeMachine) -> FakeMachine {
    machine.secure_boot(true, None)
}

/// What the interface can do if the user wants to change Secure Boot, after the plan for these
/// choices.
fn change<T>(
    computer: &FakeComputer,
    choices: &Choices,
    then: impl FnOnce(Result<SecureBootChange, SecureBootRefusal>) -> T,
) -> T {
    change_from(computer, choices, false, then)
}

/// The same, where these may be the choices that were saved.
fn change_from<T>(
    computer: &FakeComputer,
    choices: &Choices,
    is_resumed: bool,
    then: impl FnOnce(Result<SecureBootChange, SecureBootRefusal>) -> T,
) -> T {
    let machine = &computer.machine;
    let (catalogue, analysis) = computer.read();
    let planned = plan(machine, &catalogue, &analysis, choices.clone()).unwrap();
    let inputs = SecureBootInputs {
        plan: &planned.plan,
        choices: &planned.choices,
        is_resumed,
        catalogue: &catalogue,
        analysis: &analysis,
    };
    let change = SecureBootChange::new(machine, inputs);
    // What the plan alone says, before the interface even offers it.
    let offered = SecureBootTurn::new(&planned.plan, &analysis);
    match &change {
        Ok(change) => assert_eq!(offered, Ok(change.turn)),
        // Only known once asked.
        Err(SecureBootRefusal::DriverBuild(_) | SecureBootRefusal::DriverNotBuilt { .. }) => {
            assert!(offered.is_ok());
        }
        Err(refusal) => assert_eq!(offered.as_ref(), Err(refusal)),
    }
    then(change)
}

/// Why the change is not possible. Nothing is saved nor restarted.
fn refusal(computer: &FakeComputer) -> Option<SecureBootRefusal> {
    let refusal = change(computer, &Choices::default(), |change| change.err());
    assert_nothing_changed(computer);
    refusal
}

const NEW: &str = "7.4.0-300.fc45.x86_64";

#[test]
fn the_state_of_the_firmware_says_which_change_is_possible() {
    for (state, turn) in [(false, SecureBootTurn::On), (true, SecureBootTurn::Off)] {
        let computer = computer(AMD, |machine| machine.secure_boot(state, None), &[]);
        let given = change(&computer, &Choices::default(), |change| {
            change.ok().unwrap().turn
        });
        assert_eq!(given, turn);
        assert_nothing_changed(&computer);
    }
    let nothing_tells = |machine: FakeMachine| {
        machine.unreadable_dir("/sys/firmware/efi", ErrorKind::PermissionDenied)
    };
    for (computer, expected) in [
        (
            computer(AMD, |machine| machine.setup_mode(None), &[]),
            SecureBootRefusal::SetupMode,
        ),
        (
            computer(AMD, FakeMachine::without_secure_boot, &[]),
            SecureBootRefusal::Unsupported,
        ),
        // A BIOS.
        (
            computer(AMD, |machine| machine.dir("/sys/firmware/efi", &[]), &[]),
            SecureBootRefusal::Unsupported,
        ),
        // The firmware cannot be read.
        (
            computer(AMD, |machine| machine, &[]),
            SecureBootRefusal::UnknownState,
        ),
        (
            computer(AMD, nothing_tells, &[]),
            SecureBootRefusal::UnknownState,
        ),
    ] {
        assert_eq!(refusal(&computer), Some(expected));
    }
}

/// An earlier application left this for the next start.
fn expecting(computer: FakeComputer, restart: &str) -> FakeComputer {
    let restart = Ok(restart.as_bytes());
    computer.machine.change_file(EXPECTED_RESTART, restart);
    computer
}

#[test]
fn what_waits_for_a_restart_comes_first_except_to_resume_what_failed() {
    let expected = Some(SecureBootRefusal::RestartExpected);
    let waits = r#"{"modifications":["fonts"]}"#;
    let failed = r#"{"modifications":["fedora-default"],"unfinished":["signed-driver"]}"#;
    let only_failed = r#"{"modifications":[],"unfinished":["signed-driver"]}"#;
    for (firmware, restart, refused) in [
        (off as Change, waits, expected.clone()),
        (on, waits, expected.clone()),
        // To turn it on again is the only way to try again what came before.
        (off, failed, None),
        (on, failed, expected),
        // Nothing that was applied needs this restart.
        (on, only_failed, None),
    ] {
        let computer = expecting(computer(AMD, firmware, &[]), restart);
        assert_eq!(refusal(&computer), refused, "{restart}");
    }
}

#[test]
fn the_repair_of_the_driver_comes_first() {
    for firmware in [off as Change, on] {
        let computer = computer(NVIDIA, firmware, &["fast-driver"]);
        let machine = &computer.machine;
        machine.change_command(DRIVER_MODULE_CHECK, 1, "");
        machine.change_command("check fast-driver", 1, "");
        machine.change_command("find fast-driver", 0, "");
        machine.change_output(DRIVER_MODULE_KERNELS, "");
        let refused = Some(SecureBootRefusal::DriverModuleMissing);
        assert_eq!(refusal(&computer), refused);
    }
}

/// The next start may leave no display, whatever the user changes.
#[test]
fn a_driver_that_is_not_ready_prevents_the_change_both_ways() {
    for firmware in [off as Change, on] {
        let computer = || computer(AMD, firmware, &[]);
        let unfinished = SecureBootRefusal::DriverBuild(DriverBuild::Unfinished);
        let failed = SecureBootRefusal::DriverBuild(DriverBuild::Failed);
        for end in [Build::Succeeds, Build::NeverEnds] {
            let building = computer().building_a_driver(end);
            assert_eq!(refusal(&building), Some(unfinished.clone()));
        }
        let known = computer().having_failed_to_build_for(&[NEW]);
        assert_eq!(refusal(&known), Some(failed));
        // systemd calls it a success.
        let silent = computer().having_silently_failed_to_build_for(&[NEW]);
        let kernels = ids(&[NEW]);
        let not_built = SecureBootRefusal::DriverNotBuilt { kernels };
        assert_eq!(refusal(&silent), Some(not_built));
        // Another kernel, which has it, starts by default.
        silent.machine.change_command(DEFAULT_HAS_MODULE, 0, "");
        assert_eq!(refusal(&silent), None);
        // Something repaired it since.
        silent.machine.change_command(DEFAULT_HAS_MODULE, 1, "");
        assert_eq!(refusal(&silent.without_module_for(&[])), None);
    }
}

/// What comes next is the settings of the firmware: nothing has to be prepared.
fn settings(change: Result<SecureBootChange, SecureBootRefusal>) -> FirmwareSettings {
    match change.unwrap().next {
        SecureBootNext::Firmware(settings) => settings,
        SecureBootNext::Prevented(obstacle) => panic!("{obstacle:?}"),
        SecureBootNext::Prepare(preparation) => panic!("{:?}", preparation.plan),
        SecureBootNext::RestartFirst { advice, .. } => panic!("{advice:?}"),
    }
}

/// Turns Secure Boot on or off, where nothing has to be prepared.
pub fn firmware_restart(computer: &FakeComputer, choices: &Choices) -> RestartRequest {
    change(computer, choices, |change| proposed(&settings(change)))
}

fn proposed(settings: &FirmwareSettings) -> RestartRequest {
    match settings.restart().unwrap() {
        FirmwareRestart::Proposed(request) => request,
        other => panic!("{other:?}"),
    }
}

/// The user can turn Secure Boot on or off now, and Pixodrome can open the settings for it.
fn assert_opens_the_firmware(computer: &FakeComputer, settings: &FirmwareSettings, left: &[&str]) {
    assert_eq!(saved(computer), None);
    let request = proposed(settings);
    assert!(matches!(
        request.reason,
        Some(RestartReason::SecureBoot { .. })
    ));
    assert_eq!(request.during, During::OpensFirmware);
    let remaining = ids(left);
    assert_eq!(request.choices, ChoicesOutcome::Saved { remaining });
    let kept = saved(computer).unwrap();
    assert_eq!(
        (kept.awaited, kept.remaining),
        (Awaited::Firmware, ids(left))
    );
    // Only once the user says yes.
    assert_eq!(computer.asked_to_restart(), [""; 0]);
    request.send(computer).unwrap();
    assert_eq!(computer.restarts(), [Restart::FirmwareSettings]);
}

#[test]
fn without_anything_to_prepare_the_settings_of_the_firmware_come_next() {
    for (card, firmware, applied, left) in [
        (AMD, off as Change, &[][..], &["fonts"][..]),
        (AMD, on, &[], &["fonts"]),
        (AMD, off, &["fonts"], &[]),
        // What Secure Boot would refuse does not matter to turn it off.
        (
            NVIDIA,
            on,
            &["fonts", "fast-kernel", "fast-driver"],
            &["fedora-default"],
        ),
    ] {
        let computer = computer(card, firmware, applied);
        change(&computer, &Choices::default(), |change| {
            let settings = settings(change);
            assert_nothing_changed(&computer);
            assert_opens_the_firmware(&computer, &settings, left);
        });
        assert_eq!(computer.executed(), [""; 0]);
    }
}

#[test]
fn from_another_computer_the_choices_are_kept_but_no_restart_is_given() {
    let sessions: [Change; 3] = [
        |machine| machine.by_ssh(),
        // A desktop opened from another computer.
        |machine| machine.printing_command(REMOTE_SESSION_CHECK, "yes\n"),
        // A desktop that the user has open on this one could restart it.
        |machine| machine.by_ssh().with_open_desktop("GNOME"),
    ];
    for (session, firmware) in sessions
        .iter()
        .flat_map(|one| [(one, off as Change), (one, on)])
    {
        let computer = computer(AMD, |machine| session(firmware(machine)), &[]);
        let given = choices(&["fedora-default"], &[]);
        change(&computer, &given, |change| {
            let restart = settings(change).restart().unwrap();
            let remaining = ids(&["fonts", "fedora-default"]);
            let choices = ChoicesOutcome::Saved { remaining };
            assert_eq!(restart, FirmwareRestart::OnSite(choices));
        });
        let kept = saved(&computer).unwrap();
        assert_eq!((kept.awaited, kept.choices), (Awaited::Firmware, given));
        assert_eq!(computer.asked_to_restart(), [""; 0]);
        assert!(!computer.next_restart_opens_firmware());
    }
    // Once the computer is prepared too.
    let computer = by_ssh(with_a_refused_kernel());
    prepare(&computer, &Choices::default(), |preparation| {
        apply(&computer, &preparation, FEDORA);
        let SecureBootPrepared::Firmware(settings) = preparation.after() else {
            panic!("not prepared");
        };
        let remaining = ids(LATER);
        let choices = ChoicesOutcome::Saved { remaining };
        let restart = settings.restart().unwrap();
        assert_eq!(restart, FirmwareRestart::OnSite(choices));
    });
    assert_eq!(computer.asked_to_restart(), [""; 0]);
}

/// A window keeps the steps on its screen while something else is applied, by another program or by
/// an update. Nothing of it was there before.
fn assert_closes_if_a_driver_is_not_ready(computer: &FakeComputer, settings: &FirmwareSettings) {
    let machine = &computer.machine;
    let refused = |expected: SecureBootRefusal| {
        assert_eq!(settings.restart(), Err(expected));
        assert_eq!(saved(computer), None);
    };
    machine.change_command(BUILDING, 0, "");
    refused(SecureBootRefusal::DriverBuild(DriverBuild::Unfinished));
    machine.change_command(BUILDING, 1, "");
    machine.change_command(BUILD_FAILED, 0, "");
    refused(SecureBootRefusal::DriverBuild(DriverBuild::Failed));
    // systemd calls it a success.
    machine.change_command(BUILD_FAILED, 1, "");
    machine.change_output(FAILED_BUILDS, NEW);
    machine.change_output(WITHOUT_MODULE, NEW);
    machine.change_command(DEFAULT_HAS_MODULE, 1, "");
    let kernels = ids(&[NEW]);
    refused(SecureBootRefusal::DriverNotBuilt { kernels });
    // Something repaired it since.
    machine.change_output(WITHOUT_MODULE, "");
    proposed(settings);
}

#[test]
fn what_was_applied_meanwhile_closes_the_way_to_the_firmware() {
    let sessions: [Change; 2] = [off, on];
    for firmware in sessions {
        let computer = computer(AMD, firmware, &[]);
        change(&computer, &Choices::default(), |change| {
            assert_closes_if_a_driver_is_not_ready(&computer, &settings(change));
        });
        assert_eq!(computer.asked_to_restart(), [""; 0]);
    }
    let computer = with_a_refused_kernel();
    prepare(&computer, &Choices::default(), |preparation| {
        apply(&computer, &preparation, FEDORA);
        let SecureBootPrepared::Firmware(settings) = preparation.after() else {
            panic!("not prepared");
        };
        assert_closes_if_a_driver_is_not_ready(&computer, &settings);
    });
    assert_eq!(computer.asked_to_restart(), [""; 0]);
    // Nobody is told to do it in front of the computer either.
    let computer = by_ssh(self::computer(AMD, off, &[]));
    change(&computer, &Choices::default(), |change| {
        let settings = settings(change);
        computer.machine.change_command(BUILDING, 0, "");
        let refusal = SecureBootRefusal::DriverBuild(DriverBuild::Unfinished);
        assert_eq!(settings.restart(), Err(refusal));
    });
    assert_eq!(saved(&computer), None);
}

/// The plan that the user saw says it: that is not a new failure.
#[test]
fn a_kernel_that_the_plan_explains_does_not_close_the_way_to_the_firmware() {
    let applied = ["fonts", "fast-kernel", "fast-driver"];
    let computer = computer(NVIDIA, on, &applied).having_silently_failed_to_build_for(&[NEW]);
    let kept = format!("7.3.1-300.fc45.x86_64 {NEW} 620.1\n");
    computer.machine.change_output(KEPT_KERNEL_CHECK, &kept);
    change(&computer, &Choices::default(), |change| {
        proposed(&settings(change));
    });
}

/// The factory keys would erase it.
#[test]
fn a_personal_key_in_the_firmware_is_told_with_its_settings() {
    for (personal_key, state) in [(false, true), (true, true), (true, false)] {
        let firmware = |machine: FakeMachine| {
            let machine = machine.secure_boot(state, None);
            if personal_key {
                machine.personal_key()
            } else {
                machine
            }
        };
        let computer = computer(AMD, firmware, &[]);
        change(&computer, &Choices::default(), |change| {
            assert_eq!(settings(change).has_personal_key, personal_key);
        });
    }
}

/// Until the user turns it on, all of this works.
#[test]
fn what_secure_boot_would_stop_is_told_before_it_is_turned_on() {
    let all = ["fonts", "fast-kernel", "fedora-default", "camera"];
    let told = |computer: &FakeComputer| {
        change(computer, &Choices::default(), |change| {
            let change = change.unwrap();
            let stopped = change.stopped_software.iter();
            let stopped = stopped.map(|s| (s.software.id.clone(), s.is_certain));
            (change.refused_kernels, Vec::from_iter(stopped))
        })
    };
    let kernels = RefusedKernels {
        kernels: ids(&["fast-kernel"]),
        cause: KernelRefusal::NotSigned,
    };
    let camera = |is_certain| vec![("camera".to_owned(), is_certain)];
    let (refused, stopped) = told(&computer(AMD, off, &all));
    assert_eq!((refused, stopped), (Some(kernels), camera(true)));
    // Nobody knows which key signed its module.
    let unknown = |machine: FakeMachine| machine.secure_boot(false, Some(&unknown_mok()));
    let (_, stopped) = told(&computer(AMD, unknown, &["fonts", "camera"]));
    assert_eq!(stopped, camera(false));
    assert_eq!(told(&computer(AMD, off, &["fonts"])), (None, vec![]));
    // It is already on.
    assert_eq!(told(&computer(AMD, on, &all)), (None, vec![]));
}

/// The kernel that Secure Boot refuses may be the one that starts.
#[test]
fn a_startup_menu_that_ignores_the_default_kernel_is_told_too() {
    let applied = ["fonts", "fast-kernel", "fedora-default"];
    for (menu, firmware, is_told) in [
        ("0", off as Change, true),
        ("saved", off, false),
        ("0", on, false),
    ] {
        let menu = format!("GRUB_DEFAULT={menu}\n");
        let machine = |machine| firmware(machine).file("/etc/default/grub", &menu);
        let computer = computer(AMD, machine, &applied);
        change(&computer, &Choices::default(), |change| {
            let warning = change.unwrap().default_kernel_ignored;
            let is_given = matches!(warning, Some(Warning::DefaultKernelIgnored { .. }));
            assert_eq!(is_given, is_told, "{menu}: {warning:?}");
            assert_eq!(warning.is_some(), is_told, "{menu}: {warning:?}");
        });
    }
}

#[test]
fn an_obstacle_closes_the_way_to_the_firmware() {
    let prevented = |computer: &FakeComputer, choices: &Choices| {
        let obstacle = change(computer, choices, |change| match change.unwrap().next {
            SecureBootNext::Prevented(obstacle) => obstacle,
            _ => panic!("nothing prevents it"),
        });
        assert_nothing_changed(computer);
        obstacle
    };
    let with_kernel = || computer(AMD, off, &["fonts", "fast-kernel"]);
    let refused = prevented(&with_kernel(), &choices(&[], &["fedora-default"]));
    let id = "fedora-default".to_owned();
    assert_eq!(refused, Obstacle::Unavailable { id });

    let unknown = with_kernel();
    unknown.machine.change_command("check fast-kernel", 126, "");
    let ids = ids(&["fast-kernel"]);
    let expected = Obstacle::Undetermined { ids: ids.clone() };
    assert_eq!(prevented(&unknown, &Choices::default()), expected);

    // An earlier application left it half done, and nothing of what comes first repairs it.
    let restart = r#"{"modifications":["fedora-default"],"unfinished":["fast-kernel"]}"#;
    let unfinished = expecting(computer(AMD, off, &["fonts"]), restart);
    let expected = Obstacle::Unfinished { ids };
    assert_eq!(prevented(&unfinished, &Choices::default()), expected);
}

/// This must be applied before Secure Boot is turned on.
fn prepare<T>(
    computer: &FakeComputer,
    choices: &Choices,
    then: impl FnOnce(SecureBootPreparation) -> T,
) -> T {
    change(computer, choices, |change| match change.unwrap().next {
        SecureBootNext::Prepare(preparation) => then(preparation),
        _ => panic!("nothing to prepare"),
    })
}

/// The user accepts this list, and the application ends.
fn apply(computer: &FakeComputer, preparation: &SecureBootPreparation, changes: &[&str]) -> Ending {
    let mut preliminaries = preparation.preliminaries(None);
    search(computer, &mut preliminaries);
    let mut step = preliminaries.next_step();
    if step == Step::MokScreenOnSite {
        step = preliminaries.next_step();
    }
    assert_eq!(step, final_agreement(changes));
    preliminaries.accept(ids(changes));
    assert_eq!(preliminaries.next_step(), Step::Ready);
    let authorisation = preliminaries.authorise().ok().unwrap();
    authorisation.send(computer, computer, None, &mut |_| ())
}

/// The kernel that Secure Boot refuses starts by default.
fn with_a_refused_kernel() -> FakeComputer {
    computer(AMD, off, &["fast-kernel"])
}

const FEDORA: &[&str] = &["fedora-default"];
/// What the whole plan of this computer has after that. The last one starts the other kernel by
/// default.
const LATER: &[&str] = &["fonts", "no-cachyos-by-default"];

#[test]
fn the_settings_of_the_firmware_only_come_once_the_computer_is_prepared() {
    let computer = with_a_refused_kernel();
    prepare(&computer, &Choices::default(), |preparation| {
        assert_eq!(preparation.plan.ids_to_run(), FEDORA);
        assert!(!preparation.restart_first);
        assert!(matches!(preparation.after(), SecureBootPrepared::NotDone));
        assert_nothing_changed(&computer);

        let ending = apply(&computer, &preparation, FEDORA);
        assert!(matches!(ending, Ending::Finished(_)), "{ending:?}");
        assert_eq!(computer.executed(), ["set fedora-default"]);
        let SecureBootPrepared::Firmware(settings) = preparation.after() else {
            panic!("not prepared");
        };
        // The rest of the plan comes once Secure Boot is on.
        assert_opens_the_firmware(&computer, &settings, LATER);
    });
}

#[test]
fn what_was_prepared_is_not_left_for_later() {
    let computer = with_a_refused_kernel();
    let both = choices(&["fedora-default"], &[]);
    prepare(&computer, &both, |preparation| {
        apply(&computer, &preparation, FEDORA);
        let SecureBootPrepared::Firmware(settings) = preparation.after() else {
            panic!("not prepared");
        };
        assert_opens_the_firmware(&computer, &settings, &["fonts"]);
    });
}

/// Whatever the reason, the settings of the firmware do not come.
#[test]
fn without_a_report_nothing_says_that_the_computer_is_prepared() {
    let computers = [
        with_a_refused_kernel().not_authorised(126),
        with_a_refused_kernel().not_authorised(127),
        with_a_refused_kernel().already_applying(),
        with_a_refused_kernel().killed_after(2),
    ];
    for computer in computers {
        prepare(&computer, &Choices::default(), |preparation| {
            let ending = apply(&computer, &preparation, FEDORA);
            assert!(!matches!(ending, Ending::Finished(_)), "{ending:?}");
            assert!(matches!(preparation.after(), SecureBootPrepared::NotDone));
            assert!(preparation.end().is_none());
        });
        assert_eq!(saved(&computer), None);
        assert_eq!(computer.asked_to_restart(), [""; 0]);
    }
}

#[test]
fn a_preparation_that_failed_closes_the_way_to_the_firmware() {
    let failed = with_a_refused_kernel().when_run("set fedora-default", Execution::fails(1));
    // What it started to build may be missing.
    let building = with_a_refused_kernel().when_run(
        "set fedora-default",
        Execution::succeeds()
            .changing("check fedora-default", 0)
            .changing(BUILD_FAILED, 0),
    );
    for computer in [failed, building] {
        prepare(&computer, &Choices::default(), |preparation| {
            let ending = apply(&computer, &preparation, FEDORA);
            assert!(matches!(ending, Ending::Finished(_)), "{ending:?}");
            let after = preparation.after();
            assert!(matches!(after, SecureBootPrepared::Incomplete));
        });
        assert_eq!(saved(&computer), None);
        assert_eq!(computer.asked_to_restart(), [""; 0]);
    }
}

/// Without a key and a driver to confirm first.
const KEY_AND_DRIVER: &[&str] = &["driver-key", "signed-driver", "fedora-default"];

/// What prepares it succeeds, but leaves the default kernel without its driver.
fn losing_its_driver(computer: FakeComputer) -> FakeComputer {
    let broken = Execution::succeeds()
        .changing("check fedora-default", 0)
        .changing(DEFAULT_HAS_MODULE, 1);
    let computer = FakeComputer::new(computer.machine.copy())
        .when_run("set fedora-default", broken)
        .having_silently_failed_to_build_for(&[NEW]);
    computer.machine.change_command(DEFAULT_HAS_MODULE, 0, "");
    computer
}

/// Before an earlier restart, for the fonts.
fn save_choices(computer: &FakeComputer) {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap();
    let earlier = format!(
        r#"{{"format":1,"saved_at":{},"boot_id":"before","awaited":"restart","remaining":["fonts"],
            "added":[],"refused":[]}}"#,
        now.as_secs()
    );
    let file = computer.saved_choices();
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(file, earlier).unwrap();
}

/// These are not the choices that were saved: the preparation has not served them.
#[test]
fn a_preparation_keeps_the_choices_saved_for_something_else() {
    let computer = losing_its_driver(with_a_refused_kernel());
    save_choices(&computer);
    prepare(&computer, &Choices::default(), |preparation| {
        apply(&computer, &preparation, FEDORA);
        let end = preparation.end().unwrap();
        assert_proposes_no_restart(&end);
    });
    assert_eq!(saved(&computer).unwrap().remaining, ["fonts"]);
}

/// Those that were saved still give what the preparation leaves for later: a user who repairs the
/// driver, or restarts first, resumes them again.
#[test]
fn a_preparation_keeps_the_choices_that_it_only_begins_to_follow() {
    let restart = r#"{"modifications":["driver-key"],"unfinished":["fedora-default"]}"#;
    for (computer, restarts) in [
        (losing_its_driver(with_a_refused_kernel()), false),
        (expecting(with_a_refused_kernel(), restart), true),
    ] {
        save_choices(&computer);
        let before = saved(&computer);
        change_from(&computer, &Choices::default(), true, |change| {
            let SecureBootNext::Prepare(preparation) = change.unwrap().next else {
                panic!("nothing to prepare");
            };
            apply(&computer, &preparation, FEDORA);
            let after = preparation.after();
            assert_eq!(matches!(after, SecureBootPrepared::RestartFirst), restarts);
            assert!(restarts || matches!(after, SecureBootPrepared::DriverNotBuilt { .. }));
            let end = preparation.end().unwrap();
            assert_eq!(!end.questions.is_empty(), restarts);
        });
        assert_eq!(saved(&computer), before);
    }
}

/// The preparation was all that they still gave.
#[test]
fn a_preparation_that_does_everything_forgets_the_choices() {
    let computer = losing_its_driver(computer(AMD, off, &["fonts", "fast-kernel"]));
    let other_default = "check no-cachyos-by-default";
    computer.machine.change_command(other_default, 0, "");
    save_choices(&computer);
    change_from(&computer, &Choices::default(), true, |change| {
        let SecureBootNext::Prepare(preparation) = change.unwrap().next else {
            panic!("nothing to prepare");
        };
        apply(&computer, &preparation, FEDORA);
        preparation.end().unwrap();
    });
    assert_eq!(saved(&computer), None);
}

/// The driver and the kernel that Secure Boot refuses are there.
fn with_a_refused_driver() -> FakeComputer {
    computer(NVIDIA, off, &["fonts", "fast-kernel", "fast-driver"])
}

/// What comes first may be what leaves a kernel without its driver, although systemd calls it a
/// success.
#[test]
fn a_build_that_fails_during_the_preparation_closes_the_way_to_the_firmware() {
    // The second one also waits for a normal restart, which must not take place either.
    for (computer, changes) in [
        (with_a_refused_kernel(), FEDORA),
        (with_a_refused_driver(), KEY_AND_DRIVER),
    ] {
        for (default_has_module, is_safe) in [(1, false), (0, true)] {
            let execution = Execution::succeeds()
                .changing("check fedora-default", 0)
                .changing(DEFAULT_HAS_MODULE, default_has_module);
            let computer = FakeComputer::new(computer.machine.copy())
                .when_run(
                    "ask driver-key",
                    Execution::succeeds().changing("check pending driver-key", 0),
                )
                .when_run(
                    "install signed-driver",
                    Execution::succeeds().changing("check signed-driver", 0),
                )
                .when_run("set fedora-default", execution)
                .listing_mok_requests("[key 1]", "")
                .having_silently_failed_to_build_for(&[NEW]);
            computer.machine.change_command(DEFAULT_HAS_MODULE, 0, "");
            prepare(&computer, &Choices::default(), |preparation| {
                apply(&computer, &preparation, changes);
                let after = preparation.after();
                let kernels = match &after {
                    SecureBootPrepared::DriverNotBuilt { kernels } => kernels.clone(),
                    _ => vec![],
                };
                assert_eq!(kernels.is_empty(), is_safe);
                assert!(is_safe || kernels == [NEW]);
                assert_eq!(saved(&computer), None);
                // Even where nothing else waits for a restart.
                let end = preparation.end().unwrap();
                let told = end
                    .remaining
                    .contains(&Remaining::DriverNotBuilt { kernels });
                assert_eq!(told, !is_safe);
                if !is_safe {
                    assert_proposes_no_restart(&end);
                    assert_eq!(saved(&computer), None);
                }
            });
        }
    }
}

#[test]
fn a_new_driver_and_its_key_wait_for_a_normal_restart() {
    let computer = with_a_refused_driver();
    prepare(&computer, &Choices::default(), |preparation| {
        // Told before the user accepts it.
        assert!(preparation.restart_first);
        assert!(preparation.asks_for_key);
        let ending = apply(&computer, &preparation, KEY_AND_DRIVER);
        assert!(matches!(ending, Ending::Finished(_)), "{ending:?}");
        let after = preparation.after();
        assert!(matches!(after, SecureBootPrepared::RestartFirst));
        assert_eq!(saved(&computer), None);

        // The user turns Secure Boot on next: a lost code is to be asked for before that.
        let end = preparation.end().unwrap();
        let code = CodeAdvice::WriteDown {
            requests: vec![MokRequest::Enroll],
            if_lost: LostCode::KeyBeforeSecureBoot,
        };
        assert_eq!(end.remaining.last(), Some(&Remaining::MokCode(code)));
        let restart = Question::Restart(During::Nothing);
        assert_eq!(end.questions, [Question::CodeIsNoted, restart]);
    });
    assert_eq!(computer.asked_to_restart(), [""; 0]);

    // The key is already accepted: only the driver waits.
    let applied = ["fonts", "fast-kernel", "fast-driver", "driver-key"];
    let computer = self::computer(NVIDIA, off, &applied);
    prepare(&computer, &Choices::default(), |preparation| {
        assert!(!preparation.asks_for_key);
    });
    // An earlier application asked for it, and that screen still waits.
    let restart = r#"{"modifications":["driver-key"],"unfinished":["fedora-default"],
        "mok_screen":{"requests":["enroll"],"code_is_certain":true}}"#;
    let computer = expecting(with_a_refused_kernel(), restart);
    prepare(&computer, &Choices::default(), |preparation| {
        assert!(preparation.restart_first);
        assert!(preparation.asks_for_key);
        apply(&computer, &preparation, FEDORA);
        let after = preparation.after();
        assert!(matches!(after, SecureBootPrepared::RestartFirst));
    });
}

/// As for any application: what is already scheduled, then the updates, come before.
#[test]
fn what_secure_boot_waits_for_is_saved_with_what_comes_with_it() {
    // An earlier application already asked for the key, and its code is not confirmed yet.
    let restart =
        r#"{"modifications":[],"mok_screen":{"requests":["enroll"],"code_is_certain":true}}"#;
    let computer = expecting(with_a_refused_kernel(), restart).with_an_update_of(Other::Discover);
    prepare(&computer, &Choices::default(), |preparation| {
        let mut preliminaries = preparation.preliminaries(None);
        assert!(matches!(
            preliminaries.next_step(),
            Step::ScheduledUpdate(_)
        ));
        let Step::ScheduledRestart {
            code: Some(code), ..
        } = preliminaries.next_step()
        else {
            panic!("no code");
        };
        let CodeAdvice::Find { if_lost, .. } = code.advice else {
            panic!("{code:?}");
        };
        assert_eq!(if_lost, LostCode::KeyBeforeSecureBoot);
        preliminaries.answer(YES);
        let Step::Restart(request) = preliminaries.next_step() else {
            panic!("no restart");
        };
        // Never that of the firmware.
        assert!(matches!(request.during, During::InstallsUpdates { .. }));
        assert_eq!(preliminaries.next_step(), Step::Stopped);
        assert!(preliminaries.authorise().is_err());
        assert!(matches!(preparation.after(), SecureBootPrepared::NotDone));
    });
    let remaining = [FEDORA, LATER].concat();
    assert_eq!(saved(&computer).unwrap().remaining, remaining);

    let waiting = with_a_refused_kernel()
        .with_updates(Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"]));
    prepare(&waiting, &Choices::default(), |preparation| {
        let mut preliminaries = preparation.preliminaries(None);
        search(&waiting, &mut preliminaries);
        assert_eq!(preliminaries.next_step(), Step::UpdatesFirst);
    });
}

#[test]
fn without_an_agreement_on_this_list_nothing_is_prepared() {
    for answer in [None, Some(&["fonts"][..])] {
        let computer = with_a_refused_kernel();
        prepare(&computer, &Choices::default(), |preparation| {
            // The list of the plan that the user saw does not count.
            let mut preliminaries = preparation.preliminaries(Some(&["fonts", "fedora-default"]));
            search(&computer, &mut preliminaries);
            assert_eq!(preliminaries.next_step(), final_agreement(FEDORA));
            if let Some(list) = answer {
                preliminaries.accept(ids(list));
            }
            assert_eq!(preliminaries.next_step(), Step::Stopped);
            assert!(preliminaries.authorise().is_err());
            assert!(matches!(preparation.after(), SecureBootPrepared::NotDone));
        });
        assert_nothing_changed(&computer);
    }
}

/// The user who tries again knows nothing of the first time, and neither does the flow.
#[test]
fn only_the_last_application_counts() {
    let computer = with_a_refused_kernel();
    prepare(&computer, &Choices::default(), |preparation| {
        apply(&computer, &preparation, FEDORA);
        let after = preparation.after();
        assert!(matches!(after, SecureBootPrepared::Firmware(_)));
        let ending = {
            let mut preliminaries = preparation.preliminaries(Some(FEDORA));
            search(&computer, &mut preliminaries);
            preliminaries.next_step();
            let authorisation = preliminaries.authorise().ok().unwrap();
            let dismissed = with_a_refused_kernel().not_authorised(126);
            authorisation.send(&dismissed, &dismissed, None, &mut |_| ())
        };
        assert!(!matches!(ending, Ending::Finished(_)), "{ending:?}");
        assert!(matches!(preparation.after(), SecureBootPrepared::NotDone));
    });
}

/// A failure, or the restart that had to come first: the same answer goes on from there.
#[test]
fn a_change_that_stopped_halfway_is_taken_up_again() {
    let restart = r#"{"modifications":["driver-key"],"unfinished":["fedora-default"]}"#;
    let computer = expecting(with_a_refused_kernel(), restart);
    prepare(&computer, &Choices::default(), |preparation| {
        assert_eq!(preparation.plan.ids_to_run(), FEDORA);
        // The restart that this key waits for still comes first, but not the MOK screen.
        assert!(preparation.restart_first);
        assert!(!preparation.asks_for_key);
    });
    // Once restarted, nothing is left to prepare.
    let applied = [
        "fonts",
        "fast-kernel",
        "driver-key",
        "signed-driver",
        "fedora-default",
    ];
    let computer = self::computer(NVIDIA, off, &applied);
    change(&computer, &Choices::default(), |change| {
        assert_opens_the_firmware(&computer, &settings(change), &[]);
    });
}

/// The plan that the user saw says which kernel was kept, but not that of the preparation, which may
/// have changed the one that starts. In doubt, the settings of the firmware do not come.
#[test]
fn a_kernel_kept_earlier_is_not_enough_once_something_was_applied() {
    let computer = with_a_refused_driver().having_silently_failed_to_build_for(&[NEW]);
    let kept = format!("7.3.1-300.fc45.x86_64 {NEW} 620.1\n");
    computer.machine.change_output(KEPT_KERNEL_CHECK, &kept);
    prepare(&computer, &Choices::default(), |preparation| {
        apply(&computer, &preparation, KEY_AND_DRIVER);
        let after = preparation.after();
        assert!(matches!(after, SecureBootPrepared::DriverNotBuilt { .. }));
    });
}

/// A step of an earlier application failed after its request: that screen waits, but no restart is
/// expected. The settings of the firmware would come first, and the request could be lost.
#[test]
fn a_request_that_waits_for_the_mok_screen_comes_before_the_firmware() {
    let waiting = |requests: &str, is_certain: bool| {
        let screen = format!(r#"{{"requests":[{requests}],"code_is_certain":{is_certain}}}"#);
        format!(r#"{{"modifications":[],"mok_screen":{screen}}}"#)
    };
    let find = |requests| CodeAdvice::Find {
        requests,
        if_lost: LostCode::KeyLater,
    };
    let enroll = r#""enroll""#;
    for (restart, expected) in [
        (waiting(enroll, true), find(vec![MokRequest::Enroll])),
        (waiting(r#""delete""#, true), find(vec![MokRequest::Delete])),
        (waiting(enroll, false), CodeAdvice::LeaveScreen),
    ] {
        for is_remote in [false, true] {
            let session = |machine: FakeMachine| match is_remote {
                true => off(machine).by_ssh(),
                false => off(machine),
            };
            let computer = expecting(computer(AMD, session, &["fonts"]), &restart);
            change(&computer, &Choices::default(), |change| {
                let SecureBootNext::RestartFirst {
                    advice,
                    needs_presence,
                } = change.ok().unwrap().next
                else {
                    panic!("{restart}: not first");
                };
                assert_eq!(advice, expected);
                assert_eq!(needs_presence, is_remote);
            });
            assert_nothing_changed(&computer);

            // That screen has come: nothing waits any more, whatever the user did there.
            computer.start_again();
            change(&computer, &Choices::default(), |change| {
                assert!(matches!(
                    change.ok().unwrap().next,
                    SecureBootNext::Firmware(_)
                ));
            });
        }
    }
    // Nothing was recorded: that screen does not come.
    let computer = expecting(computer(AMD, off, &["fonts"]), &waiting("", false));
    change(&computer, &Choices::default(), |change| {
        settings(change);
    });
}

/// The ordinary plan asks for a key too, with a new code: it is to be applied before the restart.
#[test]
fn an_uncertain_code_is_replaced_before_the_restart_if_this_plan_can() {
    let restart =
        r#"{"modifications":[],"mok_screen":{"requests":["enroll"],"code_is_certain":false}}"#;
    let computer = expecting(computer(AMD, off, &[]), restart);
    let machine = &computer.machine;
    let catalogue = machine.read_file(INSTALLED_CATALOGUE).unwrap();
    let commands = "commands = \"install fonts\"";
    let asks = format!("takes_effect = \"restart\"\nmok_request = \"asks driver-key\"\n{commands}");
    let catalogue = catalogue.replace(commands, &asks);
    machine.change_file(INSTALLED_CATALOGUE, Ok(catalogue.as_bytes()));
    change(&computer, &Choices::default(), |change| {
        let SecureBootNext::RestartFirst { advice, .. } = change.ok().unwrap().next else {
            panic!("not first");
        };
        assert_eq!(advice, CodeAdvice::AskAgain { is_earlier: true });
    });
    assert_nothing_changed(&computer);
}

/// A driver that waits for its key is still prepared first. To turn Secure Boot off needs no key.
#[test]
fn a_request_that_waits_changes_nothing_else() {
    let restart =
        r#"{"modifications":[],"mok_screen":{"requests":["enroll"],"code_is_certain":false}}"#;
    let applied = ["fonts", "signed-driver", "fedora-default"];
    let driver = expecting(computer(NVIDIA, off, &applied), restart);
    prepare(&driver, &Choices::default(), |preparation| {
        assert_eq!(preparation.plan.ids_to_run(), ["driver-key"]);
        assert!(preparation.restart_first);
    });
    let active = expecting(computer(AMD, on, &["fonts"]), restart);
    change(&active, &Choices::default(), |change| {
        settings(change);
    });
}
