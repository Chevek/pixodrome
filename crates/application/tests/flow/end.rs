//! The end: what remains, in the order to show it, and what is saved for the user.

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::PathBuf;

use pixodrome_application::flow::{
    Answers, Awaited, ChoicesOutcome, DEFAULT_HAS_MODULE, During, End, EndInputs, NextPass,
    NextPassStart, Preliminaries, PreliminaryInputs, PreliminaryStep, Question, Remaining,
    RestartRefusal, plan,
};
use pixodrome_application::session::{Ending, NotRestarted, Restart};
use pixodrome_application::{DriverBuild, Outcome, Report, StepReport};
use pixodrome_engine::{
    Choices, ExpectedRestart, INSTALLED_CATALOGUE, KeptKernel, Machine, NotReady, NotReadyReason,
    Plan, StartingKernel, Warning, analyse, load_catalogue,
};
use rustix::process::geteuid;

use crate::fake_computer::fake_machine::FakeMachine;
use crate::fake_computer::restarts::DesktopAnswer;
use crate::fake_computer::{Build, Execution, FakeComputer};
use crate::preliminaries::without_its_module;
use crate::support::{DESKTOPS, choices, ids, prevent_saving, saved};
use crate::updates_first::prepared_restart;

const CATALOGUE: &str = r#"
format = 1

[[modification]]
id = "key"
mode = "optional"
default = false
title = "Key"
windows = "None"
summary = "Requests a key."
check = "check key"
check_pending = "check request"
takes_effect = "restart"
commands = "request key"

[[modification]]
id = "tool"
mode = "optional"
default = false
title = "Tool"
windows = "None"
summary = "Installs a tool."
check = "check tool"
commands = "install tool"

[[modification]]
id = "kernel"
mode = "auto"
title = "Kernel"
windows = "None"
summary = "Installs a kernel."
check = "check kernel"
takes_effect = "restart"
needed_to_start = true
commands = "install kernel"

[[modification]]
id = "fonts"
mode = "auto"
title = "Fonts"
windows = "Fonts"
summary = "Installs fonts."
check = "check fonts"
takes_effect = "new-session"
commands = "install fonts"

[[modification]]
id = "fedora"
mode = "optional"
default = false
title = "Fedora kernel"
windows = "None"
summary = "Starts the kernel of Fedora by default."
check = "check fedora"
takes_effect = "restart"
needed_to_start = true
commands = "set fedora"
"#;

/// Everything is to do, and succeeds.
pub fn computer(desktop: &str) -> FakeComputer {
    with_machine(FakeMachine::fedora("45", desktop))
}

fn with_machine(machine: FakeMachine) -> FakeComputer {
    let machine = machine
        .with_roles(CATALOGUE, &[("fedora", "fedora-by-default")])
        .command("check key", 1, "")
        .command("check request", 1, "")
        .command("check tool", 1, "")
        .command("check kernel", 1, "")
        .command("check fonts", 1, "")
        .command("check fedora", 1, "");
    let applied = |check| Execution::succeeds().changing(check, 0);
    FakeComputer::new(machine)
        .when_run("request key", applied("check request"))
        .when_run("install tool", applied("check tool"))
        .when_run("install kernel", applied("check kernel"))
        .when_run("install fonts", applied("check fonts"))
        .when_run("set fedora", applied("check fedora"))
}

/// The user says yes to everything.
pub const YES: Answers = Answers {
    code_is_noted: true,
    is_in_front: true,
    restart: true,
    uninstall: false,
};

/// Applies the plan of these choices, if it has something to run, then builds the end.
pub fn end(computer: &FakeComputer, choices: &Choices) -> End {
    end_of(computer, Some(choices)).unwrap()
}

/// The same, for the choices that were saved.
fn end_of_resumption(computer: &FakeComputer) -> End {
    end_of(computer, None).unwrap()
}

/// `None` if the application ends without a report.
fn end_of(computer: &FakeComputer, given: Option<&Choices>) -> Option<End> {
    let machine = &computer.machine;
    let catalogue = machine.read_file(INSTALLED_CATALOGUE).unwrap();
    let catalogue = load_catalogue(&catalogue).unwrap();
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, &catalogue);
    let planned = match given {
        Some(choices) => plan(machine, &catalogue, &analysis, choices.clone()).unwrap(),
        None => {
            let saved = saved(computer).expect("nothing to resume");
            let resumed = saved.resume(machine, &catalogue, &analysis);
            resumed.unwrap().planned
        }
    };
    let inputs = PreliminaryInputs {
        plan: &planned.plan,
        choices: &planned.choices,
        offered: &planned.offered,
        catalogue: &catalogue,
        analysis: &analysis,
        agreed_on: None,
        is_attended: true,
    };
    let mut preliminaries = Preliminaries::new(machine, inputs);
    let report = if planned.plan.ids_to_run().is_empty() {
        assert_eq!(preliminaries.next_step(), PreliminaryStep::NothingToApply);
        None
    } else {
        computer.agree_to_all(&mut preliminaries);
        let authorisation = preliminaries.authorise().ok().unwrap();
        match authorisation.send(computer, computer, None, &mut |_| ()) {
            Ending::Finished(report) => Some(report),
            // An interface builds no end without a report.
            Ending::Interrupted => return None,
            other => panic!("{other:?}"),
        }
    };
    let inputs = EndInputs {
        plan: &planned.plan,
        report: report.as_ref(),
        choices: &planned.choices,
        catalogue: &catalogue,
        is_resumed: given.is_none(),
    };
    Some(End::new(machine, &inputs))
}

/// Nor does it give one to an interface that asks for it all the same.
pub fn assert_proposes_no_restart(end: &End) {
    assert_eq!(end.questions, []);
    let refusal = end.restart_request(YES).unwrap_err();
    assert_eq!(refusal, RestartRefusal::NotProposed);
}

#[test]
fn keeps_the_choices_then_proposes_the_restart() {
    for (desktop, name) in DESKTOPS {
        let computer = computer(name);
        let choices = choices(&["key"], &["fonts"]);
        let end = end(&computer, &choices);
        let remaining = ids(&["key"]);
        assert_eq!(
            end.remaining,
            [Remaining::Choices(ChoicesOutcome::Saved { remaining })]
        );
        assert_eq!(saved(&computer).unwrap().choices, choices);
        // A window closed there loses nothing, and restarts nothing.
        assert_eq!(computer.asked_to_restart(), [""; 0]);

        assert_eq!(end.questions, [Question::Restart(During::Nothing)]);
        let unanswered = end.restart_request(Answers::default());
        assert_eq!(unanswered.unwrap_err(), RestartRefusal::NotAgreed);
        let restart = end.restart_request(YES).unwrap();
        assert_eq!(restart.desktop.map(|asked| asked.desktop), Some(desktop));
        restart.send(&computer).unwrap();
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
}

#[test]
fn proposes_no_restart_if_a_step_that_it_needs_failed() {
    for (_, name) in DESKTOPS {
        let computer = computer(name).when_run("install kernel", Execution::fails(1));
        let first = end(&computer, &choices(&["key"], &[]));
        let unfinished = Remaining::Unfinished {
            ids: ids(&["kernel"]),
        };
        assert_eq!(first.remaining, std::slice::from_ref(&unfinished));
        assert_proposes_no_restart(&first);

        // Refusing it changes nothing: the next start still needs it.
        let again = end(&computer, &choices(&["key"], &["kernel"]));
        let expected = Remaining::RestartExpected { ids: ids(&["key"]) };
        assert_eq!(again.remaining, [expected, unfinished]);
        assert_proposes_no_restart(&again);
        assert_eq!(saved(&computer), None);
    }
}

#[test]
fn proposes_no_restart_while_a_driver_may_be_missing() {
    for (build, told) in [
        (Build::NeverEnds, DriverBuild::Unfinished),
        (Build::Fails, DriverBuild::Failed),
    ] {
        let computer = computer("GNOME").building_a_driver(build);
        let after = end(&computer, &choices(&["key"], &["fonts"]));
        assert_eq!(after.remaining, [Remaining::DriverBuild(told)]);
        assert_proposes_no_restart(&after);
        assert_eq!(saved(&computer), None);

        // Nor later, without anything to apply.
        let later = end(&computer, &choices(&["key"], &["fonts"]));
        let ids = ids(&["key", "kernel"]);
        let [expected, Remaining::DriverBuild(_)] = &later.remaining[..] else {
            panic!("{:?}", later.remaining);
        };
        assert_eq!(expected, &Remaining::RestartExpected { ids });
        assert_proposes_no_restart(&later);
    }
}

/// Two kernels: the driver could not be built for the new one, and systemd does not know it.
const NEW: &str = "7.4.0-300.fc45.x86_64";

#[test]
fn proposes_no_restart_if_systemd_calls_a_failed_build_a_success() {
    let computer = computer("GNOME").having_silently_failed_to_build_for(&[NEW]);
    let not_built = Remaining::DriverNotBuilt {
        kernels: ids(&[NEW]),
    };
    let after = end(&computer, &choices(&["key"], &["fonts"]));
    assert_eq!(after.remaining, std::slice::from_ref(&not_built));
    assert_proposes_no_restart(&after);
    assert_eq!(saved(&computer), None);

    // Nor later, without anything to apply.
    let later = end(&computer, &choices(&["key"], &["fonts"]));
    let expected = Remaining::RestartExpected {
        ids: ids(&["key", "kernel"]),
    };
    assert_eq!(later.remaining, [expected, not_built]);
    assert_proposes_no_restart(&later);

    // Something repaired it since.
    let computer = computer.without_module_for(&[]);
    let repaired = end(&computer, &choices(&["key"], &["fonts"]));
    repaired.restart_request(YES).unwrap();
}

/// Nothing to say of it if no restart is proposed: nothing waits for one.
#[test]
fn a_failed_build_is_only_told_about_a_restart() {
    let computer = computer("GNOME").having_silently_failed_to_build_for(&[NEW]);
    let after = end(&computer, &choices(&[], &["kernel"]));
    let ids = ids(&["fonts"]);
    assert_eq!(after.remaining, [Remaining::NewSession { ids }]);
}

/// A kernel that has the driver starts by default: the other one does not prevent the restart.
#[test]
fn a_failed_build_for_a_kernel_that_does_not_start_prevents_nothing() {
    let with_menu = |default: &str, rule: i32| {
        let machine = FakeMachine::fedora("45", "GNOME")
            .file("/etc/default/grub", &format!("GRUB_DEFAULT={default}\n"));
        let computer = with_machine(machine).having_silently_failed_to_build_for(&[NEW]);
        computer
            .machine
            .change_command(DEFAULT_HAS_MODULE, rule, "");
        end(&computer, &choices(&["key"], &["fonts"]))
    };
    with_menu("saved", 0).restart_request(YES).unwrap();
    // No rule of Pixodrome, or a menu that ignores it.
    assert_proposes_no_restart(&with_menu("saved", 1));
    assert_proposes_no_restart(&with_menu("0", 0));
}

/// Pixodrome already says that an older one is kept for the driver.
#[test]
fn a_failed_build_for_which_an_older_kernel_is_kept_prevents_nothing() {
    let computer = computer("GNOME").having_silently_failed_to_build_for(&[NEW]);
    let end = |kept_for: &str| {
        let kept_kernel = KeptKernel {
            kernel: "7.3.1-300.fc45.x86_64".into(),
            newest: kept_for.into(),
            driver_version: "620.1".into(),
        };
        let report = Report {
            kept_kernel: Some(kept_kernel),
            ..Report::default()
        };
        let waiting = Warning::RestartExpected(ExpectedRestart {
            modifications: ids(&["kernel"]),
            unfinished: Vec::new(),
            mok_screen: None,
        });
        let plan = Plan {
            secure_boot: None,
            warnings: vec![waiting],
            retained: Vec::new(),
            excluded: Vec::new(),
            leftovers: Vec::new(),
        };
        let catalogue = computer.machine.read_file(INSTALLED_CATALOGUE).unwrap();
        let inputs = EndInputs {
            plan: &plan,
            report: Some(&report),
            choices: &Choices::default(),
            catalogue: &load_catalogue(&catalogue).unwrap(),
            is_resumed: false,
        };
        End::new(&computer.machine, &inputs)
    };
    end(NEW).restart_request(YES).unwrap();
    assert_proposes_no_restart(&end("7.3.9-300.fc45.x86_64"));
}

#[test]
fn without_anything_to_apply_the_expected_restart_is_proposed_again() {
    for (_, name) in DESKTOPS {
        let computer = computer(name);
        end(&computer, &choices(&[], &[]));
        let again = end(&computer, &choices(&[], &[]));
        let ids = ids(&["kernel"]);
        assert_eq!(again.remaining, [Remaining::RestartExpected { ids }]);
        // Nothing is worth resuming after it.
        assert_eq!(saved(&computer), None);
        again.restart_request(YES).unwrap().send(&computer).unwrap();
        assert_eq!(computer.restarts(), [Restart::Normal]);

        let last = end(&computer, &choices(&[], &[]));
        assert_eq!(last.remaining, []);
        assert_proposes_no_restart(&last);
    }
}

/// Whatever became of the repair. The other choices were left out of its plan.
#[test]
fn after_the_repair_of_the_driver_the_other_choices_come_later() {
    for (execution, outcome) in [
        (Execution::succeeds().changing("check performance", 0), true),
        (Execution::fails(1), false),
    ] {
        let computer = without_its_module().when_run("install performance", execution);
        let end = end(&computer, &choices(&[], &[]));
        assert_eq!(end.remaining.first(), Some(&Remaining::OtherChoicesLater));
        assert_eq!(end.questions.is_empty(), !outcome);
    }
    let end = end(&computer("GNOME"), &choices(&[], &[]));
    assert!(!end.remaining.contains(&Remaining::OtherChoicesLater));
}

#[test]
fn a_new_session_is_only_told_if_no_restart_opens_one() {
    let computer = computer("GNOME");
    let without_restart = end(&computer, &choices(&[], &["kernel"]));
    let ids = ids(&["fonts"]);
    assert_eq!(without_restart.remaining, [Remaining::NewSession { ids }]);
    assert_proposes_no_restart(&without_restart);
}

#[test]
fn a_resumption_that_does_everything_forgets_the_choices() {
    for (_, name) in DESKTOPS {
        let computer = computer(name).when_run(
            "install tool",
            Execution::succeeds()
                .changing("check tool", 0)
                .failing_first(1, "no network"),
        );
        end(&computer, &choices(&["tool"], &["fonts"]));
        assert_eq!(saved(&computer).unwrap().remaining, ["tool"]);
        computer.start_again();

        let last = end_of_resumption(&computer);
        assert_eq!(last.remaining, []);
        assert_eq!(saved(&computer), None);
    }
}

#[test]
fn a_resumption_that_fails_or_is_stopped_keeps_the_choices() {
    let computer = computer("GNOME").when_run("install tool", Execution::fails(1));
    end(&computer, &choices(&["tool"], &["fonts"]));
    computer.start_again();
    let earlier = saved(&computer);

    // Nothing waits for a restart any more, so none is proposed.
    let failed = end_of_resumption(&computer);
    assert_proposes_no_restart(&failed);
    assert_eq!(saved(&computer), earlier);

    let computer = computer.stopped_from_the_start();
    let stopped = end_of_resumption(&computer);
    assert_proposes_no_restart(&stopped);
    assert_eq!(saved(&computer), earlier);
}

#[test]
fn a_resumption_that_ends_without_a_report_keeps_the_choices() {
    let computer = computer("GNOME").when_run("install tool", Execution::fails(1));
    end(&computer, &choices(&["tool"], &["fonts"]));
    computer.start_again();
    computer.machine.change_command("check kernel", 1, "");
    let earlier = saved(&computer);

    // Killed during the first step.
    let computer = computer.killed_after(2);
    assert!(end_of(&computer, None).is_none());
    assert_eq!(computer.asked_to_restart(), [""; 0]);
    assert_eq!(saved(&computer), earlier);
}

#[test]
fn choices_saved_earlier_stay_until_all_that_remained_of_them_is_done() {
    let computer = computer("KDE").when_run("request key", Execution::fails(1));
    end(&computer, &choices(&["key", "tool"], &["fonts"]));
    computer.start_again();
    let earlier = saved(&computer);
    assert_eq!(earlier.as_ref().unwrap().remaining, ["key"]);

    // With other choices, the application succeeds, but not for these.
    end(&computer, &choices(&[], &[]));
    assert_eq!(saved(&computer), earlier);

    computer.machine.change_command("check key", 0, "");
    end(&computer, &choices(&[], &[]));
    assert_eq!(saved(&computer), None);
}

/// Whether the next plans keep the kernel of Fedora by default.
fn fedora_is_saved(computer: &FakeComputer) -> bool {
    fedora_choice(computer).is_file()
}

fn fedora_choice(computer: &FakeComputer) -> PathBuf {
    computer.saved_choices().with_file_name("fedora-kernel")
}

#[test]
fn the_choice_of_the_kernel_is_saved_then_forgotten() {
    for (_, name) in DESKTOPS {
        let computer = computer(name);
        end(&computer, &choices(&["fedora"], &[]));
        assert!(fedora_is_saved(&computer));

        // Without giving it again.
        end(&computer, &choices(&[], &[]));
        assert!(fedora_is_saved(&computer));

        end(&computer, &choices(&[], &["fedora"]));
        assert!(!fedora_is_saved(&computer));
        // Without anything to apply either.
        end(&computer, &choices(&["fedora"], &[]));
        assert!(fedora_is_saved(&computer));
    }
}

#[test]
fn what_cannot_be_written_is_told_and_prevents_nothing() {
    let computer = computer("GNOME");
    prevent_saving(&computer);
    fs::create_dir_all(fedora_choice(&computer)).unwrap();
    let end = end(&computer, &choices(&["fedora", "key"], &["fonts"]));
    let [
        Remaining::KernelChoiceNotSaved { reason },
        Remaining::Choices(ChoicesOutcome::NotSaved { remaining, .. }),
    ] = &end.remaining[..]
    else {
        panic!("{:?}", end.remaining);
    };
    assert!(reason.contains("Is a directory"), "{reason}");
    assert_eq!(remaining, &["key"]);
    end.restart_request(YES).unwrap().send(&computer).unwrap();
    assert_eq!(computer.restarts(), [Restart::Normal]);
}

#[test]
fn choices_that_cannot_be_forgotten_are_told_too() {
    if geteuid().is_root() {
        // Nothing prevents root from removing a file.
        return;
    }
    let computer = computer("GNOME");
    computer.machine.change_command("check key", 0, "");
    end(&computer, &choices(&["key"], &["fonts"]));
    computer.machine.change_command("check key", 1, "");
    prepared_restart(&computer, &choices(&["key"], &["fonts"]));
    computer.machine.change_command("check key", 0, "");
    let directory = computer.saved_choices().parent().unwrap().to_owned();
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o500)).unwrap();
    let end = end_of_resumption(&computer);
    fs::set_permissions(&directory, fs::Permissions::from_mode(0o700)).unwrap();
    let [
        Remaining::ChoicesNotForgotten { reason },
        Remaining::RestartExpected { .. },
    ] = &end.remaining[..]
    else {
        panic!("{:?}", end.remaining);
    };
    assert!(reason.contains("Permission denied"), "{reason}");
    assert_eq!(end.questions, [Question::Restart(During::Nothing)]);
}

pub fn in_setup_mode(desktop: &str) -> FakeComputer {
    with_machine(FakeMachine::fedora("45", desktop).setup_mode(None))
}

#[test]
pub fn in_setup_mode_the_firmware_only_comes_after_a_normal_restart() {
    for (_, name) in DESKTOPS {
        let computer = in_setup_mode(name);
        let first = end(&computer, &choices(&[], &["fonts"]));
        let saved_with = |remaining: &[&str]| {
            let remaining = ids(remaining);
            Remaining::Choices(ChoicesOutcome::Saved { remaining })
        };
        let not_ready = Warning::NotReadyForSecureBoot {
            modifications: vec![NotReady {
                id: "kernel".into(),
                reason: NotReadyReason::RestartFirst,
            }],
            refused: None,
        };
        let expected = [Remaining::NotReadyForSecureBoot(not_ready), saved_with(&[])];
        assert_eq!(first.remaining, expected);
        assert_eq!(first.questions, [Question::Restart(During::Nothing)]);
        let restart = first.restart_request(YES).unwrap();
        assert_eq!(restart.during, During::Nothing);
        restart.send(&computer).unwrap();

        let then = end(&computer, &choices(&[], &["fonts"]));
        let [Remaining::TurnSecureBootBackOn(warning), last] = &then.remaining[..] else {
            panic!("{:?}", then.remaining);
        };
        assert!(matches!(warning, Warning::TurnSecureBootBackOn { .. }));
        assert_eq!(last, &saved_with(&[]));
        assert_eq!(then.questions, [Question::Restart(During::OpensFirmware)]);
        let restart = then.restart_request(YES).unwrap();
        assert_eq!(restart.during, During::OpensFirmware);
        restart.send(&computer).unwrap();
        assert_eq!(
            computer.restarts(),
            [Restart::Normal, Restart::FirmwareSettings]
        );
    }
}

#[test]
pub fn in_setup_mode_nothing_leads_to_the_firmware_before_all_is_finished() {
    let computer = in_setup_mode("KDE").when_run("install kernel", Execution::fails(1));
    let end = end(&computer, &choices(&[], &[]));
    let ids = ids(&["kernel"]);
    let expected = [
        Remaining::FinishBeforeSecureBoot,
        Remaining::Unfinished { ids },
    ];
    assert_eq!(end.remaining[..2], expected);
    assert_proposes_no_restart(&end);
}

/// Nothing is left to apply, but the restart did not come: this pass prepared nothing, so it says
/// nothing new of the firmware, and takes nothing away from what an earlier one saved.
#[test]
fn in_setup_mode_a_pass_before_the_restart_changes_nothing_to_what_was_saved() {
    let computer = in_setup_mode("KDE").when_run("install tool", Execution::fails(1));
    end(&computer, &choices(&["tool"], &["fonts"]));
    let earlier = saved(&computer);
    assert_eq!(earlier.as_ref().unwrap().remaining, ["tool"]);
    end(&computer, &choices(&[], &["fonts"]));
    assert_eq!(saved(&computer), earlier);

    let computer = in_setup_mode("KDE").when_run("install kernel", Execution::fails(1));
    end(&computer, &choices(&["key"], &["fonts"]));
    let then = end(&computer, &choices(&["key"], &["kernel", "fonts"]));
    let about_firmware = |remaining: &Remaining| *remaining == Remaining::FinishBeforeSecureBoot;
    assert!(
        !then.remaining.iter().any(about_firmware),
        "{:?}",
        then.remaining
    );
}

/// The computers and the choices whose end proposes each restart, with what the choices wait for.
fn with_a_restart(name: &str) -> [(FakeComputer, Choices, Awaited); 2] {
    let ready = in_setup_mode(name);
    ready.machine.change_command("check kernel", 0, "");
    [
        (computer(name), choices(&["key"], &[]), Awaited::Restart),
        (ready, choices(&[], &["fonts"]), Awaited::Firmware),
    ]
}

#[test]
fn a_restart_that_the_desktop_does_not_do_loses_nothing() {
    for (_, name) in DESKTOPS {
        for (computer, choices, awaited) in with_a_restart(name) {
            let computer = computer.desktop_answering(DesktopAnswer::Cancelled);
            let end = end(&computer, &choices);
            let result = end.restart_request(YES).unwrap().send(&computer);
            assert!(matches!(result, Err(NotRestarted::Cancelled)), "{result:?}");
            // Nobody else is asked.
            assert_eq!(computer.asked_to_restart(), [name]);
            assert_nothing_is_lost(&computer, awaited);
        }
        for (computer, choices, awaited) in with_a_restart(name) {
            let computer = computer.refusing_to_restart();
            let end = end(&computer, &choices);
            let result = end.restart_request(YES).unwrap().send(&computer);
            let Err(NotRestarted::Failed(why)) = result else {
                panic!("{result:?}");
            };
            assert_eq!(why, "Operation inhibited by \"alice\"");
            assert_nothing_is_lost(&computer, awaited);
        }
    }
}

fn assert_nothing_is_lost(computer: &FakeComputer, awaited: Awaited) {
    assert_eq!(computer.restarts(), []);
    assert!(!computer.next_restart_opens_firmware());
    let found = saved(computer).unwrap();
    assert_eq!(found.awaited, awaited);
    assert_eq!(found.has_restarted, Some(false));
}

/// Every warning that the end repeats, which no computer has all at once.
#[test]
fn what_remains_is_always_in_the_same_order() {
    let computer = computer("GNOME");
    let warnings = vec![
        Warning::DefaultKernelIgnored {
            is_known: true,
            driver: Some("driver".into()),
            kernel_choice: None,
        },
        Warning::EacEntryLater {
            id: "entry".into(),
            after: "removal".into(),
            add: ids(&["removal"]),
        },
        Warning::LocalKeyFirst {
            key: "key".into(),
            waiting: ids(&["next-driver"]),
            kept: ids(&["driver"]),
            refused_driver: None,
            starts_on: Some(StartingKernel::Fedora),
        },
        Warning::UnsignedKernels {
            kernels: ids(&["fast-kernel", "not-installed"]),
        },
        Warning::TurnSecureBootBackOn {
            erases: None,
            refused: None,
        },
        Warning::RestartExpected(ExpectedRestart {
            modifications: ids(&["removal"]),
            unfinished: ids(&["module"]),
            mok_screen: None,
        }),
    ];
    let plan = Plan {
        secure_boot: None,
        warnings: warnings.clone(),
        retained: Vec::new(),
        excluded: Vec::new(),
        leftovers: Vec::new(),
    };
    let applied = |id: &str| StepReport {
        id: id.into(),
        outcome: Outcome::Applied,
    };
    let kept_kernel = KeptKernel {
        kernel: "6.1".into(),
        newest: "6.2".into(),
        driver_version: "580".into(),
    };
    let report = Report {
        steps: vec![applied("driver"), applied("fast-kernel"), applied("key")],
        driver_build: Some(DriverBuild::Unfinished),
        kept_kernel: Some(kept_kernel.clone()),
        mok_screen: None,
    };
    let catalogue = computer.machine.read_file(INSTALLED_CATALOGUE).unwrap();
    let inputs = EndInputs {
        plan: &plan,
        report: Some(&report),
        choices: &Choices::default(),
        catalogue: &load_catalogue(&catalogue).unwrap(),
        is_resumed: false,
    };
    let end = End::new(&computer.machine, &inputs);
    let next_pass = NextPass {
        key: "key".into(),
        waiting: ids(&["next-driver"]),
        kept: ids(&["driver"]),
        starts_on: Some(StartingKernel::Fedora),
        start: NextPassStart::Now,
    };
    let expected = [
        Remaining::RestartExpected {
            ids: ids(&["removal"]),
        },
        Remaining::FinishBeforeSecureBoot,
        Remaining::EacEntryLater(warnings[1].clone()),
        Remaining::NextPass(next_pass),
        Remaining::Kernel(Warning::UnsignedKernels {
            kernels: ids(&["fast-kernel"]),
        }),
        Remaining::Kernel(warnings[0].clone()),
        Remaining::Kernel(Warning::KernelKept {
            kept: kept_kernel,
            protected_games: Vec::new(),
        }),
        Remaining::DriverBuild(DriverBuild::Unfinished),
        Remaining::Unfinished {
            ids: ids(&["module"]),
        },
    ];
    assert_eq!(end.remaining, expected);
}
