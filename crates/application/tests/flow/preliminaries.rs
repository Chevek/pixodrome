//! The preliminaries, as a window leads them: what comes next, in what order, and what is saved and
//! restarted.

use std::fs;

use pixodrome_application::flow::{
    AfterFailedBuild, Answers, Awaited, BuildBeforeRestart, BuildInProgress, ChoicesOutcome,
    CodeAdvice, CodeBeforeUpdates, During, FailedBuild, LostCode, Preliminaries, PreliminaryInputs,
    PreliminaryStep as Step, RestartReason, RestartRequest, ScheduledUpdate,
    UnfinishedBeforeUpdates, UpdateRestart, plan,
};
use pixodrome_application::session::{Helper, Restart};
use pixodrome_application::update::ARGUMENT;
use pixodrome_application::update::scheduled::Scheduled;
use pixodrome_engine::{
    Choices, DRIVER_MODULE_CHECK, DRIVER_MODULE_KERNELS, INSTALLED_CATALOGUE, Machine, analyse,
    load_catalogue,
};

use crate::authorisation::final_agreement;
use crate::fake_computer::fake_machine::FakeMachine;
use crate::fake_computer::{Build, Execution, FakeComputer, Other};
use crate::remote::by_ssh;
use crate::support::{DESKTOPS, choices, ids, prevent_saving, saved};
use crate::{code, unfinished};

/// What each tool schedules, as the user is told.
const OTHERS: [(Other, Scheduled); 4] = [
    (Other::Discover, Scheduled::PackageKit),
    (Other::Software, Scheduled::Updates),
    (Other::FedoraUpgrade, Scheduled::FedoraUpgrade),
    (Other::Unknown, Scheduled::Other),
];

/// The preliminaries of the plan for these choices.
pub fn lead<T>(
    computer: &FakeComputer,
    choices: &Choices,
    is_attended: bool,
    then: impl FnOnce(&mut Preliminaries) -> T,
) -> T {
    lead_with(computer, choices, is_attended, None, then)
}

/// The same, if the plan prepares the computer for Secure Boot, and this only comes with it.
pub fn lead_with<T>(
    computer: &FakeComputer,
    choices: &Choices,
    is_attended: bool,
    later: Option<&[String]>,
    then: impl FnOnce(&mut Preliminaries) -> T,
) -> T {
    let apply = Apply {
        is_attended,
        later,
        ..Apply::default()
    };
    apply.lead(computer, choices, then)
}

/// How the user chose "Apply".
pub struct Apply<'a> {
    pub is_attended: bool,
    pub later: Option<&'a [String]>,
    pub click: Click<'a>,
    /// Whether the plan comes with the updates of installed software.
    pub offers_updates: bool,
}

/// What the user has already accepted by choosing it.
pub enum Click<'a> {
    /// The list of the plan, that the window shows.
    OnThePlan,
    /// That of an earlier plan.
    On(&'a [&'a str]),
    /// Nothing: a command line has no such button.
    None,
}

impl Default for Apply<'_> {
    fn default() -> Self {
        Self {
            is_attended: true,
            later: None,
            click: Click::OnThePlan,
            offers_updates: false,
        }
    }
}

impl Apply<'_> {
    pub fn lead<T>(
        &self,
        computer: &FakeComputer,
        choices: &Choices,
        then: impl FnOnce(&mut Preliminaries) -> T,
    ) -> T {
        let machine = &computer.machine;
        let catalogue = load_catalogue(&machine.read_file(INSTALLED_CATALOGUE).unwrap()).unwrap();
        let mut analysis = analyse(machine).unwrap();
        analysis.check_states(machine, &catalogue);
        let mut planned = plan(machine, &catalogue, &analysis, choices.clone()).unwrap();
        if self.offers_updates {
            planned = planned.offering_updates(&catalogue, &analysis);
        }
        let shown = planned.plan.ids_to_run();
        let inputs = PreliminaryInputs {
            plan: &planned.plan,
            choices: &planned.choices,
            offered: &planned.offered,
            catalogue: &catalogue,
            analysis: &analysis,
            agreed_on: match self.click {
                Click::OnThePlan => Some(&shown),
                Click::On(list) => Some(list),
                Click::None => None,
            },
            later: self.later.unwrap_or_default(),
            before_secure_boot: self.later.is_some(),
            is_attended: self.is_attended,
        };
        then(&mut Preliminaries::new(machine, inputs))
    }
}

/// Every step until the last one, without any answer.
pub fn without_answers(computer: &FakeComputer, choices: &Choices, is_attended: bool) -> Vec<Step> {
    lead(computer, choices, is_attended, |preliminaries| {
        let mut steps = vec![preliminaries.next_step()];
        while !matches!(steps.last(), Some(Step::Ready | Step::Stopped)) {
            steps.push(preliminaries.next_step());
        }
        // The last one stays the last one.
        assert_eq!(steps.last(), Some(&preliminaries.next_step()));
        steps
    })
}

pub fn assert_nothing_changed(computer: &FakeComputer) {
    assert_eq!(computer.executed(), [""; 0]);
    assert_eq!(computer.asked_to_restart(), [""; 0]);
    assert_eq!(saved(computer), None);
}

const DRIVER: &str = r#"
format = 1

[[modification]]
id = "performance"
mode = "optional"
default = true
choice = "nvidia"
when = ["gpu-nvidia-current"]
title = "Performance"
windows = "Driver"
summary = "Installs a driver."
takes_effect = "restart"
needed_to_start = true
check = "check performance"
check_in_place = "find performance"
commands = "install performance"
"#;

/// The NVIDIA driver is there, but not its module. System updates wait too.
pub fn without_its_module() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .with_roles(DRIVER, &[("performance", "performance-driver")])
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(false, None)
        .command(DRIVER_MODULE_CHECK, 1, "")
        .printing_command(DRIVER_MODULE_KERNELS, "")
        .command("check performance", 1, "")
        .command("find performance", 0, "");
    FakeComputer::new(machine).checking_updates(100)
}

#[test]
fn the_repair_of_the_driver_waits_for_nothing() {
    for is_attended in [true, false] {
        let computer = without_its_module();
        let steps = without_answers(&computer, &choices(&[], &[]), is_attended);
        assert_eq!(steps, [Step::Ready]);
    }
}

#[test]
fn the_repair_says_which_update_it_cancels() {
    for (other, scheduled) in OTHERS {
        let computer = without_its_module().with_an_update_of(other);
        let cancels = Step::RepairCancels(ScheduledUpdate::OfOther(scheduled));
        let all = choices(&[], &[]);
        let steps = without_answers(&computer, &all, true);
        // The choice to apply did not say it.
        let asked = final_agreement(&["performance"]);
        assert_eq!(steps, [cancels.clone(), asked, Step::Stopped]);
        // Nobody can accept to lose it.
        let steps = without_answers(&computer, &all, false);
        assert_eq!(steps, [cancels, Step::Stopped]);
        assert!(computer.has_an_update_of(other));
        assert_nothing_changed(&computer);
    }
}

#[test]
fn without_a_repair_nothing_is_allowed() {
    for is_attended in [true, false] {
        // The driver is right for the kernel that starts next.
        let computer = without_its_module().with_an_update_of(Other::Discover);
        computer.machine.change_command("check performance", 0, "");
        let steps = without_answers(&computer, &choices(&[], &[]), is_attended);
        assert_eq!(steps, [Step::NothingAllowed, Step::Stopped]);
    }
}

const SYSTEM: &str = r#"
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
id = "launcher"
mode = "optional"
default = false
category = "software"
title = "Launcher"
windows = "Launcher"
summary = "Puts the launcher in the menu."
check = "check launcher"
user_commands = "install launcher"
uninstall_summary = "Removes the launcher."
uninstall_user_commands = "remove launcher"

[[modification]]
id = "libraries"
mode = "auto"
on_demand = true
title = "Libraries"
windows = "None"
summary = "Installs what the editor needs."
check = "check libraries"
commands = "install libraries"

[[modification]]
id = "editor"
mode = "optional"
default = false
requires = ["libraries"]
category = "software"
title = "Editor"
windows = "Editor"
summary = "Installs an editor."
guided = "downloaded-file"
file_page = "https://editor.example/"
file_names = ["Editor*.run"]
check_file = "check file"
check = "check editor"
user_commands = "install editor"
uninstall_summary = "Removes the editor."
uninstall_user_commands = "remove editor"
"#;

/// Root has the fonts to install, and the session a launcher if it is asked for. Nobody has given
/// the file of the editor, whose libraries are for root.
pub fn ordinary() -> FakeComputer {
    let machine = FakeMachine::fedora("45", "GNOME")
        .file(INSTALLED_CATALOGUE, SYSTEM)
        .command("check fonts", 1, "")
        .command("check launcher", 1, "")
        .command("check libraries", 1, "")
        .command("check editor", 1, "");
    FakeComputer::new(machine)
}

#[test]
fn the_system_has_to_be_up_to_date_before_anything_else() {
    for is_attended in [true, false] {
        // Without the search, nothing says that it is.
        let steps = without_answers(&ordinary(), &choices(&[], &[]), is_attended);
        assert_only_searches(&steps);
    }
}

/// Nobody has run the search.
pub fn assert_only_searches(steps: &[Step]) {
    assert!(
        matches!(steps, [Step::Search(_), Step::Stopped]),
        "{steps:?}"
    );
}

#[test]
fn a_plan_without_root_waits_for_no_update() {
    for is_attended in [true, false] {
        for (other, _) in OTHERS {
            let computer = ordinary().with_an_update_of(other);
            let only_session = choices(&["launcher"], &["fonts"]);
            let steps = without_answers(&computer, &only_session, is_attended);
            assert_eq!(steps, [Step::Ready]);
            assert!(computer.has_an_update_of(other));
        }
    }
}

#[test]
fn what_lacks_its_file_waits_for_updates_only_if_someone_can_give_it() {
    let computer = ordinary();
    let editor = choices(&["editor"], &["fonts"]);
    assert_only_searches(&without_answers(&computer, &editor, true));
    let steps = without_answers(&computer, &editor, false);
    assert_eq!(steps, [Step::Files, Step::Ready]);
}

const DISCOVER: ScheduledUpdate = ScheduledUpdate::OfOther(Scheduled::PackageKit);

/// An update of Discover comes first.
pub fn with_discover() -> FakeComputer {
    ordinary().with_an_update_of(Other::Discover)
}

/// Nothing but the restart is missing.
fn restart_for(scheduled: ScheduledUpdate) -> Step {
    Step::ScheduledRestart {
        scheduled,
        code: None,
        is_building: false,
    }
}

fn restart_request(step: Step) -> RestartRequest {
    match step {
        Step::Restart(request) => request,
        other => panic!("{other:?}"),
    }
}

/// An earlier command of Pixodrome prepared the updates, and only the restart is missing.
pub fn with_ours() -> FakeComputer {
    let updates = Execution::succeeds().transaction(&["U app 2-1", "O app 1-1"]);
    let computer = ordinary().with_updates(updates);
    let code = computer.run(&[ARGUMENT.to_owned()], &mut |line| {
        if line.contains("update-ready") {
            assert!(computer.stop.agree());
        }
    });
    assert_eq!(code.unwrap(), Some(0));
    computer
}

/// Until the restart is given.
pub fn assert_comes_first(
    computer: &FakeComputer,
    preliminaries: &mut Preliminaries,
    scheduled: ScheduledUpdate,
) -> RestartRequest {
    let step = preliminaries.next_step();
    assert_eq!(step, Step::ScheduledUpdate(scheduled));
    assert_eq!(preliminaries.next_step(), restart_for(scheduled));
    assert_eq!(saved(computer), None);

    // Saved before the question: whatever the answer is, this update comes first.
    let request = restart_request(preliminaries.next_step());
    let is_ours = scheduled == ScheduledUpdate::Ours;
    assert!(
        matches!(request.reason, Some(RestartReason::ScheduledUpdate { is_ours: told, .. }) if told == is_ours)
    );
    let can_be_cancelled = is_ours;
    assert_eq!(request.during, During::InstallsUpdates { can_be_cancelled });
    let remaining = ids(&["fonts"]);
    assert_eq!(request.choices, ChoicesOutcome::Saved { remaining });
    assert_eq!(saved(computer).unwrap().awaited, Awaited::OfflineUpdate);

    // Without the restart, nothing is applied.
    assert_eq!(preliminaries.next_step(), Step::Stopped);
    assert_eq!(computer.asked_to_restart(), [""; 0]);
    request
}

#[test]
fn an_update_that_is_already_scheduled_comes_before_the_search() {
    let all = choices(&[], &[]);
    for (other, scheduled) in OTHERS {
        // The preliminary update replaces that one.
        if other == Other::Software {
            continue;
        }
        let computer = ordinary().with_an_update_of(other);
        let scheduled = ScheduledUpdate::OfOther(scheduled);
        let request = lead(&computer, &all, true, |preliminaries| {
            assert_comes_first(&computer, preliminaries, scheduled)
        });
        request.send(&computer).unwrap();
        assert_eq!(computer.restarts(), [Restart::Normal]);
    }
    let computer = with_ours();
    lead(&computer, &all, true, |preliminaries| {
        assert_comes_first(&computer, preliminaries, ScheduledUpdate::Ours)
    });
}

#[test]
fn without_anyone_to_answer_no_restart_is_given() {
    for (computer, scheduled) in [
        (with_discover(), DISCOVER),
        (with_ours(), ScheduledUpdate::Ours),
    ] {
        let steps = without_answers(&computer, &choices(&[], &[]), false);
        let told = [
            Step::ScheduledUpdate(scheduled),
            restart_for(scheduled),
            Step::Stopped,
        ];
        assert_eq!(steps, told);
        assert_eq!(saved(&computer), None);
        assert_eq!(computer.asked_to_restart(), [""; 0]);
    }
}

#[test]
fn choices_that_cannot_be_saved_prevent_nothing() {
    let computer = with_discover();
    prevent_saving(&computer);
    lead(&computer, &choices(&[], &[]), true, |preliminaries| {
        preliminaries.next_step();
        preliminaries.next_step();
        let request = restart_request(preliminaries.next_step());
        assert!(matches!(request.choices, ChoicesOutcome::NotSaved { .. }));
        request.send(&computer).unwrap();
    });
}

/// A kernel whose module is missing.
pub const KERNEL: &str = "7.4.0-300.fc45.x86_64";

fn building(end: Build) -> FakeComputer {
    let computer = with_discover().building_a_driver(end);
    computer.without_module_for(&[KERNEL])
}

fn build_in_progress(preliminaries: &mut Preliminaries) -> BuildInProgress {
    assert_eq!(preliminaries.next_step(), Step::ScheduledUpdate(DISCOVER));
    match preliminaries.next_step() {
        Step::Build {
            build: BuildBeforeRestart::InProgress(build),
            restart: UpdateRestart::Scheduled,
        } => build,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_restart_waits_for_the_end_of_a_build() {
    // Once it has failed, the update may build it again.
    for end in [Build::Succeeds, Build::Fails] {
        let computer = building(end);
        lead(&computer, &choices(&[], &[]), true, |preliminaries| {
            let mut build = build_in_progress(preliminaries);
            assert!(build.wait(&computer.machine).is_some());
            preliminaries.waited(build);
            assert_eq!(preliminaries.next_step(), restart_for(DISCOVER));
            restart_request(preliminaries.next_step());
        });
    }
}

#[test]
fn without_the_end_of_the_build_nothing_comes_next() {
    let computer = building(Build::NeverEnds);
    let all = choices(&[], &[]);
    // Not waited for at all, given back at once or after a while, then until the limit.
    for turns in [None, Some(0), Some(3), Some(usize::MAX)] {
        lead(&computer, &all, true, |preliminaries| {
            let mut build = build_in_progress(preliminaries);
            if let Some(turns) = turns {
                let ended = (0..turns).find_map(|_| build.wait(&computer.machine));
                assert_eq!(ended.is_some(), turns == usize::MAX);
                preliminaries.waited(build);
            }
            assert_eq!(preliminaries.next_step(), Step::Stopped);
        });
        assert!(computer.has_an_update_of(Other::Discover));
        assert_nothing_changed(&computer);
    }
}

#[test]
fn a_build_is_only_told_without_anyone_to_wait() {
    let computer = building(Build::Succeeds);
    lead(&computer, &choices(&[], &[]), false, |preliminaries| {
        let build = build_in_progress(preliminaries);
        // Given back as it is, which an interface can do each time.
        preliminaries.waited(build);
        let told = Step::ScheduledRestart {
            scheduled: DISCOVER,
            code: None,
            is_building: true,
        };
        assert_eq!(preliminaries.next_step(), told);
        assert_eq!(preliminaries.next_step(), Step::Stopped);
    });
}

#[test]
fn an_earlier_failed_build_is_told_before_the_restart() {
    let computer = with_discover().having_failed_to_build_for(&[KERNEL]);
    let computer = computer.without_module_for(&[KERNEL]);
    let failed = FailedBuild {
        kernels: ids(&[KERNEL]),
        next: AfterFailedBuild::Restart,
    };
    lead(&computer, &choices(&[], &[]), true, |preliminaries| {
        assert_eq!(preliminaries.next_step(), Step::ScheduledUpdate(DISCOVER));
        let told = Step::Build {
            build: BuildBeforeRestart::Failed(failed),
            restart: UpdateRestart::Scheduled,
        };
        assert_eq!(preliminaries.next_step(), told);
        assert_eq!(preliminaries.next_step(), restart_for(DISCOVER));
        restart_request(preliminaries.next_step());
    });
}

/// Neither the build nor the code is asked about before.
#[test]
fn what_the_next_start_needs_comes_before_the_restart() {
    for (_, name) in DESKTOPS {
        let machine = FakeMachine::fedora("45", name).secure_boot(true, None);
        let computer = unfinished::computer(machine);
        let all = choices(&[], &[]);
        crate::end::end(&computer, &all);
        let computer = computer
            .with_an_update_of(Other::Discover)
            .building_a_driver(Build::NeverEnds);
        let earlier = saved(&computer);
        for is_attended in [true, false] {
            for (refused, unfinished) in [
                (
                    &[][..],
                    UnfinishedBeforeUpdates::CancelScheduled {
                        ids: ids(&["kernel", "driver"]),
                        scheduled: Scheduled::PackageKit,
                    },
                ),
                (
                    &["driver"],
                    UnfinishedBeforeUpdates::NotAppliedAgain {
                        ids: ids(&["driver"]),
                    },
                ),
            ] {
                let steps = without_answers(&computer, &choices(&[], refused), is_attended);
                let scheduled = Some(DISCOVER);
                let told = Step::Unfinished {
                    unfinished,
                    scheduled,
                };
                assert_eq!(steps, [told, Step::Stopped]);
            }
        }
        assert_eq!(saved(&computer), earlier);
        assert_eq!(computer.asked_to_restart(), [""; 0]);
    }
}

/// A request of an earlier application waits for the MOK screen.
fn with_a_code(computer: FakeComputer, added: &[&str]) -> FakeComputer {
    crate::end::end(&computer, &choices(added, &[]));
    if saved(&computer).is_some() {
        fs::remove_file(computer.saved_choices()).unwrap();
    }
    computer.with_an_update_of(Other::Discover)
}

fn code_to_have(preliminaries: &mut Preliminaries) -> CodeBeforeUpdates {
    assert_eq!(preliminaries.next_step(), Step::ScheduledUpdate(DISCOVER));
    match preliminaries.next_step() {
        Step::ScheduledRestart {
            code: Some(code), ..
        } => code,
        other => panic!("{other:?}"),
    }
}

#[test]
fn the_restart_waits_for_the_code_and_for_the_user() {
    let here = with_a_code(code::computer("GNOME"), &[]);
    let remote = with_a_code(by_ssh(code::computer("GNOME")), &[]);
    let all = choices(&["driver"], &[]);
    for (computer, is_remote) in [(&here, false), (&remote, true)] {
        for (code_is_noted, is_in_front) in
            [(false, false), (false, true), (true, false), (true, true)]
        {
            let answers = Answers {
                code_is_noted,
                is_in_front,
                ..Answers::default()
            };
            lead(computer, &all, true, |preliminaries| {
                let code = code_to_have(preliminaries);
                assert!(matches!(code.advice, CodeAdvice::Find { .. }));
                assert_eq!(code.needs_presence, is_remote);
                preliminaries.answer(answers);
                if code_is_noted && (is_in_front || !is_remote) {
                    restart_request(preliminaries.next_step());
                    fs::remove_file(computer.saved_choices()).unwrap();
                } else {
                    assert_eq!(preliminaries.next_step(), Step::Stopped);
                }
                assert_eq!(saved(computer), None);
            });
        }
        // No answer is a no.
        lead(computer, &all, true, |preliminaries| {
            code_to_have(preliminaries);
            assert_eq!(preliminaries.next_step(), Step::Stopped);
        });
        // To answer changes nothing without anyone, who only has to know.
        lead(computer, &all, false, |preliminaries| {
            assert_eq!(code_to_have(preliminaries).needs_presence, is_remote);
            preliminaries.answer(crate::end::YES);
            assert_eq!(preliminaries.next_step(), Step::Stopped);
        });
        assert_eq!(saved(computer), None);
        assert_eq!(computer.asked_to_restart(), [""; 0]);
    }
}

#[test]
fn what_secure_boot_waits_for_is_saved_with_what_comes_with_it() {
    let computer = with_a_code(code::with_secure_boot(false, "GNOME"), &["driver"]);
    let (driver, later) = (choices(&["driver"], &[]), ids(&["key"]));
    computer.machine.change_command("check driver", 1, "");
    lead_with(&computer, &driver, true, Some(&later), |preliminaries| {
        let code = code_to_have(preliminaries);
        let CodeAdvice::Find { if_lost, .. } = code.advice else {
            panic!("{code:?}");
        };
        assert_eq!(if_lost, LostCode::KeyBeforeSecureBoot);
        preliminaries.answer(crate::end::YES);
        restart_request(preliminaries.next_step());
    });
    assert_eq!(saved(&computer).unwrap().remaining, ["driver", "key"]);
}

/// The user goes back to the choices, or closes the window.
#[test]
fn to_abandon_them_changes_nothing_and_the_next_ones_start_again() {
    let all = choices(&[], &[]);
    let computer = with_discover();
    for steps in 0..=2 {
        lead(&computer, &all, true, |preliminaries| {
            for _ in 0..steps {
                preliminaries.next_step();
            }
        });
        assert!(computer.has_an_update_of(Other::Discover));
        assert_nothing_changed(&computer);
    }
    lead(&computer, &all, true, |preliminaries| {
        assert_comes_first(&computer, preliminaries, DISCOVER);
    });
}
