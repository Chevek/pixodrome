//! DaVinci Resolve in the real catalogue: with which graphics card it comes, and what the plan and
//! the uninstallation say of it. `tests/davinci-resolve.sh` tries its script.

mod fake_machine;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Catalogue, ChoiceError, Choices, ExcludedReason, GuidedStep, Machine, Modification, Objection,
    Plan, State, analyse, compute_plan, load_catalogue, notices_here, uninstall_objections,
    user_data,
};

const RESOLVE: &str = "davinci-resolve";
const PACKAGES: &str = "davinci-resolve-packages";
const SCRIPT: &str = "/usr/libexec/pixodrome/pixodrome-davinci-resolve";

const RADEON: (&str, &str) = ("0x1002", "0x744c");
const RTX_5090: (&str, &str) = ("0x10de", "0x2b85");
const GTX_1070: (&str, &str) = ("0x10de", "0x1b81");
const ARC: (&str, &str) = ("0x8086", "0xe20b");
/// The card of a virtual machine.
const VIRTIO: (&str, &str) = ("0x1af4", "0x1050");

fn catalogue() -> Catalogue {
    load_catalogue(include_str!("../../../modifications.toml")).unwrap()
}

fn resolve(catalogue: &Catalogue) -> &Modification {
    let mut modifications = catalogue.modifications.iter();
    modifications.find(|m| m.id == RESOLVE).unwrap()
}

/// With Secure Boot off, and nothing applied.
fn machine(cards: &[(&str, &str)]) -> FakeMachine {
    let cards = cards
        .iter()
        .map(|(vendor, card)| (*vendor, *card, "0x030000"));
    FakeMachine::fedora("45", "GNOME")
        .pci(&Vec::from_iter(cards))
        .secure_boot(false, None)
        .other_commands(1)
}

fn try_plan<'a>(
    catalogue: &'a Catalogue,
    machine: &FakeMachine,
    added: &[&str],
    refused: &[&str],
) -> Result<Plan<'a>, ChoiceError> {
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, catalogue);
    let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    let choices = Choices {
        added: owned(added),
        refused: owned(refused),
    };
    compute_plan(catalogue, &analysis, &choices)
}

fn plan<'a>(catalogue: &'a Catalogue, machine: &FakeMachine, added: &[&str]) -> Plan<'a> {
    try_plan(catalogue, machine, added, &[]).unwrap()
}

fn ids<'a>(plan: &Plan<'a>) -> Vec<&'a str> {
    let retained = plan.retained.iter();
    retained.map(|r| r.modification.id.as_str()).collect()
}

/// Why it does not come, the main reason first.
fn reasons(plan: &Plan) -> Vec<ExcludedReason> {
    let excluded = plan.excluded.iter().find(|e| e.modification.id == RESOLVE);
    let excluded = excluded.expect("it comes");
    let main = std::iter::once(&excluded.reason);
    main.chain(&excluded.other_reasons).cloned().collect()
}

fn nothing_computes(catalogue: &Catalogue) -> ExcludedReason {
    let candidates = resolve(catalogue).requires_any.clone();
    ExcludedReason::NoAlternativePrerequisite { candidates }
}

#[test]
fn it_only_comes_once_the_user_asks_for_it_and_only_its_packages_need_root() {
    let catalogue = catalogue();
    let machine = machine(&[RADEON]);
    let not_asked = plan(&catalogue, &machine, &[]);
    assert_eq!(reasons(&not_asked), [ExcludedReason::NotSelected]);
    assert!(!ids(&not_asked).contains(&PACKAGES));

    let asked = ids(&plan(&catalogue, &machine, &[RESOLVE]));
    let place = |id| asked.iter().position(|other| *other == id).unwrap();
    assert!(place("rocm") < place(RESOLVE), "{asked:?}");
    assert!(place(PACKAGES) < place(RESOLVE), "{asked:?}");
    assert!(catalogue.step(PACKAGES).unwrap().needs_root());
    assert!(!catalogue.step(RESOLVE).unwrap().needs_root());
    assert!(!catalogue.uninstall_step(RESOLVE).unwrap().needs_root());
}

/// The driver that comes, or that the user chooses, never changes for it.
#[test]
fn it_takes_what_computes_on_each_graphics_card_and_brings_no_driver() {
    let catalogue = catalogue();
    for (cards, chosen, computes) in [
        (&[RADEON][..], None, "rocm"),
        (&[ARC], None, "intel-opencl"),
        (&[RTX_5090], None, "cuda"),
        (&[RTX_5090], Some("nvidia-driver"), "cuda"),
        (&[RTX_5090], Some("nvidia-signed"), "nvidia-signed"),
        (&[GTX_1070], None, "cuda-580xx"),
        (
            &[GTX_1070],
            Some("nvidia-signed-580xx"),
            "nvidia-signed-580xx",
        ),
        (&[RADEON, RTX_5090], None, "rocm"),
        (&[ARC, RTX_5090], None, "cuda"),
    ] {
        let machine = machine(cards);
        let chosen = Vec::from_iter(chosen);
        let mut without = ids(&plan(&catalogue, &machine, &chosen));
        let mut with = ids(&plan(
            &catalogue,
            &machine,
            &[&chosen[..], &[RESOLVE]].concat(),
        ));
        assert!(with.contains(&computes), "{cards:?} {chosen:?}: {with:?}");
        without.extend([PACKAGES, RESOLVE]);
        without.sort();
        with.sort();
        assert_eq!(with, without, "{cards:?} {chosen:?}");
    }
}

#[test]
fn it_does_not_come_without_anything_that_computes() {
    let catalogue = catalogue();
    let virtual_machine = machine(&[VIRTIO]);
    let not_asked = plan(&catalogue, &virtual_machine, &[]);
    assert_eq!(reasons(&not_asked)[0], ExcludedReason::NotSelected);
    let asked = plan(&catalogue, &virtual_machine, &[RESOLVE]);
    assert_eq!(reasons(&asked), [nothing_computes(&catalogue)]);
    assert!(!ids(&asked).contains(&PACKAGES));

    // The user wants no NVIDIA driver: this is not a reason to bring one, nor an error.
    let nvidia = machine(&[RTX_5090]);
    let refused = &["nvidia-driver", "nvidia-signed"];
    let asked = try_plan(&catalogue, &nvidia, &[RESOLVE], refused).unwrap();
    assert_eq!(reasons(&asked), [nothing_computes(&catalogue)]);

    // But what the user refuses here is all that it lacks.
    let radeon = machine(&[RADEON]);
    let error = try_plan(&catalogue, &radeon, &[RESOLVE], &["rocm"]).err();
    let expected = ChoiceError::PrerequisiteRefused {
        choice: RESOLVE.into(),
        prerequisite: "rocm".into(),
    };
    assert_eq!(error, Some(expected));
}

#[test]
fn the_plan_says_before_the_choice_what_the_free_version_does_not_read() {
    let catalogue = catalogue();
    let notice = resolve(&catalogue).notice.as_ref().unwrap();
    for format in ["free version", "H.264", "H.265", "AAC"] {
        assert!(notice.contains(format), "{format}: {notice}");
    }
}

#[test]
fn a_missing_menu_entry_is_repaired_without_the_file() {
    let catalogue = catalogue();
    for (installed, kept, state) in [
        (0, 0, (State::Done, false)),
        (1, 0, (State::ToDo, true)),
        (1, 1, (State::ToDo, false)),
    ] {
        let machine = machine(&[RADEON])
            .command(&format!("{SCRIPT} installed"), installed, "")
            .command(&format!("{SCRIPT} kept"), kept, "");
        let plan = plan(&catalogue, &machine, &[RESOLVE]);
        let mut retained = plan.retained.iter();
        let found = retained.find(|r| r.modification.id == RESOLVE).unwrap();
        assert_eq!((found.state.clone(), found.is_incomplete), state);
    }
}

#[test]
fn its_file_comes_from_its_publisher_and_its_license_is_shown() {
    let catalogue = catalogue();
    let Some(GuidedStep::DownloadedFile(file)) = &resolve(&catalogue).guided else {
        panic!("{:?}", resolve(&catalogue).guided);
    };
    assert!(file.page.starts_with("https://www.blackmagicdesign.com/"));
    assert!(file.license.is_some());
}

/// The user alone deletes their file.
#[test]
fn it_says_once_installed_that_the_file_is_no_longer_needed() {
    let catalogue = catalogue();
    let notices = notices_here(&resolve(&catalogue).applied_notices, &machine(&[RADEON]));
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].contains("delete"), "{notices:?}");
}

#[test]
fn it_leaves_once_closed_and_says_where_the_color_tables_go() {
    let catalogue = catalogue();
    let there = |kept, open| {
        let machine = machine(&[RADEON])
            .other_commands(0)
            .command(&format!("{SCRIPT} installed"), kept, "")
            .command(&format!("{SCRIPT} kept"), kept, "")
            .command(&format!("{SCRIPT} open"), open, "");
        let run = |script: &str, limit| machine.run(script, limit);
        uninstall_objections(&[RESOLVE], &catalogue, &run)
    };
    let id = || RESOLVE.to_owned();
    assert_eq!(there(0, 1), []);
    assert_eq!(there(0, 0), [Objection::SoftwareOpen { id: id() }]);
    assert_eq!(there(1, 1), [Objection::NotInstalled { id: id() }]);

    let uninstall = resolve(&catalogue).uninstall.as_ref().unwrap();
    for (added, count) in [(0, 1), (1, 0)] {
        let machine = machine(&[RADEON]).command(&format!("{SCRIPT} added-tables"), added, "");
        let notices = notices_here(&uninstall.notices, &machine);
        assert_eq!(notices.len(), count, "{notices:?}");
    }
}

/// Its script says where they are, whatever the language of the folders of the user.
#[test]
fn the_uninstallation_shows_the_projects_and_the_media_with_their_size() {
    let catalogue = catalogue();
    let uninstall = resolve(&catalogue).uninstall.as_ref().unwrap();
    let projects = "/home/alice/.local/share/DaVinciResolve/Resolve Project Library";
    let backups = "/home/alice/Vidéos/Resolve Project Backups";
    let tool = "/usr/libexec/pixodrome/pixodrome-user-data";
    let found = [("libraries", projects), ("media", backups)];
    let machine = found.iter().fold(
        machine(&[RADEON]).other_commands(0),
        |machine, (what, place)| {
            machine
                .printing_command(&format!("{SCRIPT} {what}"), &format!("{place}\n"))
                .printing_command(
                    &format!("{tool} places '{place}'"),
                    &format!("{place}\0{place}\0"),
                )
                .printing_command(&format!("{tool} size '{place}'"), "2048\n")
        },
    );
    let data = user_data(uninstall, &machine);
    let shown = data.iter().map(|d| (d.path.as_deref().unwrap(), d.bytes));
    let expected = [(projects, Some(2048)), (backups, Some(2048))];
    assert_eq!(Vec::from_iter(shown), expected);
}
