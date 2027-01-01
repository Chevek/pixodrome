//! DaVinci Resolve in the real catalogue: with which graphics card it comes, and what the plan and
//! the uninstallation say of it. `tests/davinci-resolve.sh` tries its script.

mod fake_machine;

use std::io;
use std::process::Command;
use std::time::{Duration, SystemTime};

use fake_machine::{FakeMachine, unknown_mok};
use pixodrome_engine::{
    Catalogue, ChoiceError, Choices, CommandOutput, ExcludedReason, GuidedStep, LeftInPlaceReason,
    Leftover, LeftoverOutcome, Machine, Modification, Objection, Plan, RetainedReason, State, Step,
    System, analyse, compute_plan, load_catalogue, notices_here, offer_updates,
    uninstall_objections, user_data,
};

const RESOLVE: &str = "davinci-resolve";
const PACKAGES: &str = "davinci-resolve-packages";
const SCRIPT: &str = "/usr/libexec/pixodrome/pixodrome-davinci-resolve";

const RADEON: (&str, &str) = ("0x1002", "0x744c");
/// Too old for ROCm.
const R9_290X: (&str, &str) = ("0x1002", "0x67b0");
const RTX_5090: (&str, &str) = ("0x10de", "0x2b85");
const GTX_1070: (&str, &str) = ("0x10de", "0x1b81");
/// Too old for every driver of the catalogue.
const GTX_780: (&str, &str) = ("0x10de", "0x1004");
const ARC: (&str, &str) = ("0x8086", "0xe20b");
/// Too old for the OpenCL of Intel.
const HASWELL: (&str, &str) = ("0x8086", "0x0412");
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
        (&[ARC, R9_290X], None, "intel-opencl"),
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

/// The driver "Protected Games" is there, and the user asks for "Performance", which waits for its key.
#[test]
fn it_waits_with_its_packages_for_the_driver_that_waits_for_its_key() {
    let catalogue = catalogue();
    let applied = |machine: FakeMachine, id: &str| {
        let check = catalogue.step(id).unwrap();
        let Step::Modification(modification) = check else {
            panic!("{id}");
        };
        machine.command(modification.check.as_ref().unwrap(), 0, "")
    };
    let secure_boot = |cards| {
        let machine = machine(cards).secure_boot(true, Some(&unknown_mok()));
        ["nvidia-signed", "universal-blue-key"]
            .into_iter()
            .fold(machine, applied)
    };
    let choices = [RESOLVE, "nvidia-driver", "secure-boot-mok"];
    let first = plan(&catalogue, &secure_boot(&[RTX_5090]), &choices);
    let to_run = first.ids_to_run();
    for id in ["nvidia-driver", "cuda", PACKAGES, RESOLVE] {
        assert!(!to_run.contains(&id), "{id}: {to_run:?}");
        let mut excluded = first.excluded.iter();
        let excluded = excluded.find(|e| e.modification.id == id).expect(id);
        let key = "secure-boot-mok".into();
        assert_eq!(excluded.reason, ExcludedReason::AwaitingLocalKey { key });
    }
    // Another card computes: it does not wait.
    let both = plan(&catalogue, &secure_boot(&[RADEON, RTX_5090]), &choices);
    let to_run = both.ids_to_run();
    assert!(
        to_run.contains(&PACKAGES) && to_run.contains(&RESOLVE),
        "{to_run:?}"
    );
    assert!(!to_run.contains(&"nvidia-driver"), "{to_run:?}");
}

#[test]
fn it_does_not_come_without_anything_that_computes() {
    let catalogue = catalogue();
    let not_selected = || ExcludedReason::NotSelected;
    for cards in [
        &[VIRTIO][..],
        &[R9_290X],
        &[HASWELL],
        &[GTX_780],
        &[HASWELL, GTX_780],
        &[],
    ] {
        let machine = machine(cards);
        // It is not offered: asking for it would not be enough.
        let not_asked = plan(&catalogue, &machine, &[]);
        let expected = [nothing_computes(&catalogue), not_selected()];
        assert_eq!(reasons(&not_asked), expected, "{cards:?}");
        let asked = plan(&catalogue, &machine, &[RESOLVE]);
        assert_eq!(reasons(&asked), [nothing_computes(&catalogue)], "{cards:?}");
        assert!(!ids(&asked).contains(&PACKAGES), "{cards:?}");
    }

    // The user wants no NVIDIA driver: this is not a reason to bring one, nor an error.
    let nvidia = machine(&[RTX_5090]);
    let refused = &["nvidia-driver", "nvidia-signed"];
    let not_asked = try_plan(&catalogue, &nvidia, &[], refused).unwrap();
    let expected = [nothing_computes(&catalogue), not_selected()];
    assert_eq!(reasons(&not_asked), expected);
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

/// The user can try it all the same.
#[test]
fn the_plan_says_before_the_choice_that_an_intel_card_alone_is_not_sure() {
    let catalogue = catalogue();
    let drivers = &["nvidia-driver", "nvidia-signed"][..];
    for (cards, refused, is_told) in [
        (&[ARC][..], &[][..], true),
        // What is there next to it does not compute.
        (&[ARC, R9_290X], &[], true),
        (&[ARC, GTX_780], &[], true),
        (&[ARC, RTX_5090], drivers, true),
        (&[ARC, RADEON], &[], false),
        (&[ARC, RTX_5090], &[], false),
        (&[ARC, GTX_1070], &[], false),
        (&[RADEON], &[], false),
        (&[RTX_5090], &[], false),
        // It cannot come: its reasons say it.
        (&[HASWELL], &[], false),
    ] {
        let machine = machine(cards);
        for added in [&[][..], &[RESOLVE]] {
            let plan = try_plan(&catalogue, &machine, added, refused).unwrap();
            let retained = plan
                .retained
                .iter()
                .map(|r| (r.modification, r.notice_here));
            let excluded = plan
                .excluded
                .iter()
                .map(|e| (e.modification, e.notice_here));
            let mut all = retained.chain(excluded);
            let (_, notice) = all.find(|(m, _)| m.id == RESOLVE).unwrap();
            assert_eq!(
                notice.is_some_and(|notice| notice.contains("Intel")),
                is_told,
                "{cards:?} {refused:?} {added:?}: {notice:?}"
            );
        }
    }
}

const OFFICIAL: &str = "davinci-resolve-official";

fn official(catalogue: &Catalogue) -> &Leftover {
    let mut leftovers = catalogue.leftovers.iter();
    leftovers.find(|leftover| leftover.id == OFFICIAL).unwrap()
}

/// The installer of its publisher put it there. The user may have asked for it, or for nothing.
#[test]
fn the_one_of_its_installer_counts_as_installed_and_stays() {
    let catalogue = catalogue();
    let form = official(&catalogue);
    for cards in [&[RADEON][..], &[RTX_5090], &[ARC], &[VIRTIO]] {
        let there = machine(cards).command(&form.check, 0, "");
        for added in [&[][..], &[RESOLVE]] {
            let plan = plan(&catalogue, &there, added);
            assert!(!plan.ids_to_run().contains(&RESOLVE), "{cards:?} {added:?}");
            let retained = plan
                .retained
                .iter()
                .map(|r| (r.modification, Some(&r.state)));
            let excluded = plan
                .excluded
                .iter()
                .map(|e| (e.modification, e.state.as_ref()));
            let mut all = retained.chain(excluded);
            let (_, state) = all.find(|(m, _)| m.id == RESOLVE).unwrap();
            assert_eq!(state, Some(&State::Done), "{cards:?} {added:?}");
            let mut leftovers = plan.leftovers.iter();
            let planned = leftovers.find(|l| l.leftover.id == OFFICIAL).unwrap();
            let stays = LeftoverOutcome::LeftInPlace(LeftInPlaceReason::OnlyReported);
            assert_eq!(planned.outcome, stays);
        }
    }
    let removed_with = form.removed_with.as_deref().unwrap();
    assert!(
        form.explanation.contains(removed_with),
        "{}",
        form.explanation
    );
}

#[test]
fn an_uninstallation_says_how_the_one_of_its_installer_leaves() {
    let catalogue = catalogue();
    let form = official(&catalogue);
    let erased = "/usr/libexec/pixodrome/pixodrome-user-data places \
                  '~/.local/share/pixodrome/davinci-resolve' \
                  '~/.local/share/applications/pixodrome-davinci-resolve.desktop'";
    let there = machine(&[RADEON])
        .command(&form.check, 0, "")
        .command(erased, 0, "");
    let run = |script: &str, limit| there.run(script, limit);
    let another = Objection::AnotherForm {
        id: RESOLVE.into(),
        leftover: OFFICIAL.into(),
        title: form.title.clone(),
        removed_with: "sudo /opt/resolve/installer -u".into(),
    };
    let objections = uninstall_objections(&[RESOLVE], &catalogue, &run);
    assert_eq!(objections, [another]);
}

/// Whatever the card: its driver and all that it needs are there.
#[test]
fn an_application_offers_the_update_of_the_one_that_pixodrome_installed_and_no_other() {
    let catalogue = catalogue();
    let offered = |machine: &FakeMachine, refused: &[&str]| {
        let mut analysis = analyse(machine).unwrap();
        analysis.check_states(machine, &catalogue);
        let choices = Choices {
            added: Vec::new(),
            refused: refused.iter().map(|id| id.to_string()).collect(),
        };
        let plan = compute_plan(&catalogue, &analysis, &choices).unwrap();
        let before = format!("{plan:?}");
        let (plan, offered) = offer_updates(&catalogue, &analysis, &choices, plan);
        assert_eq!(offered.is_empty(), before == format!("{plan:?}"));
        for id in &offered {
            let mut retained = plan.retained.iter();
            let found = retained.find(|r| r.modification.id == *id).unwrap();
            assert_eq!(found.reason, RetainedReason::UpdateOffered);
            assert!(plan.ids_to_run().contains(&RESOLVE));
        }
        offered
    };
    let form = &official(&catalogue).check;
    for cards in [[RADEON], [RTX_5090], [ARC]] {
        let there = |installed| {
            machine(&cards)
                .other_commands(0)
                .command(&format!("{SCRIPT} installed"), installed, "")
                .command(form, 1, "")
        };
        assert_eq!(offered(&there(10), &[]), [RESOLVE], "{cards:?}");
        assert_eq!(offered(&there(10), &[RESOLVE]), [""; 0], "{cards:?}");
        for installed in [0, 1] {
            assert_eq!(offered(&there(installed), &[]), [""; 0], "{cards:?}");
        }
        let official = machine(&cards).command(form, 0, "");
        assert_eq!(offered(&official, &[]), [""; 0], "{cards:?}");
    }
}

#[test]
fn only_a_missing_menu_entry_is_repaired_without_the_file() {
    let catalogue = catalogue();
    for (installed, kept, state) in [
        (0, 0, (State::Done, false)),
        (1, 0, (State::ToDo, true)),
        (1, 1, (State::ToDo, false)),
        // Its file is then asked for: nothing else is missing.
        (10, 0, (State::UpdateAvailable, false)),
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

/// The user alone deletes their file. The rest is for some languages: the real checks answer here.
#[test]
fn it_says_once_installed_what_to_do_with_the_file_and_which_font_to_choose() {
    let catalogue = catalogue();
    let said = |variables: &[(&str, &str)]| {
        let machine = InLanguage(variables);
        notices_here(&resolve(&catalogue).applied_notices, &machine)
    };
    for (variables, font) in [
        (&[("LANG", "ja_JP.UTF-8")][..], Some("Noto Sans CJK JP")),
        (&[("LANG", "ko_KR.UTF-8")], Some("Noto Sans CJK KR")),
        (&[("LANG", "zh_CN.UTF-8")], Some("Noto Sans CJK SC")),
        (&[("LANG", "zh_SG.UTF-8")], Some("Noto Sans CJK SC")),
        (&[("LANG", "zh_TW.UTF-8")], Some("Noto Sans CJK TC")),
        (&[("LANG", "zh_HK.UTF-8")], Some("Noto Sans CJK HK")),
        // The user reads in another language than that of the dates and the numbers.
        (
            &[("LANG", "en_US.UTF-8"), ("LC_MESSAGES", "ja_JP.UTF-8")],
            Some("Noto Sans CJK JP"),
        ),
        (
            &[("LANG", "ja_JP.UTF-8"), ("LC_MESSAGES", "fr_FR.UTF-8")],
            None,
        ),
        // As KDE writes it: the language, then the one to use in its place.
        (
            &[("LANG", "fr_FR.UTF-8"), ("LANGUAGE", "zh_TW:en_US")],
            Some("Noto Sans CJK TC"),
        ),
        (&[("LANG", "ja_JP.UTF-8"), ("LANGUAGE", "en_US:ja")], None),
        (&[("LANG", "fr_FR.UTF-8")], None),
        (&[("LANG", "pl_PL.UTF-8")], None),
        (&[("LANG", "C.UTF-8")], None),
        (&[], None),
    ] {
        let notices = said(variables);
        assert!(notices[0].contains("delete"), "{notices:?}");
        let fonts = Vec::from_iter(notices[1..].iter());
        match font {
            Some(font) => {
                assert_eq!(fonts.len(), 1, "{variables:?}: {notices:?}");
                assert!(fonts[0].contains(&format!("\"{font}\"")), "{notices:?}");
                assert!(fonts[0].contains("empty squares"), "{notices:?}");
            }
            None => assert!(fonts.is_empty(), "{variables:?}: {notices:?}"),
        }
    }
}

#[test]
fn it_says_where_the_copy_of_the_projects_is() {
    let catalogue = catalogue();
    for (copied, count) in [(0, 1), (1, 0)] {
        let machine = machine(&[RADEON]).command(&format!("{SCRIPT} copied"), copied, "");
        let notices = notices_here(&resolve(&catalogue).applied_notices, &machine);
        let place = "~/.local/share/pixodrome/davinci-resolve-projects";
        let told = notices.iter().filter(|says| says.contains(place));
        let told = Vec::from_iter(told);
        assert_eq!(told.len(), count, "{notices:?}");
        // One that the last version has saved was opened by the one before (31/12/2026).
        assert!(told.iter().all(|says| says.contains("may no longer open")));
    }
}

#[test]
fn it_names_the_libraries_of_projects_that_are_not_copied() {
    let catalogue = catalogue();
    let left_out = "\"Big disk\" (not found)";
    let machine = machine(&[RADEON]).printing_command(
        &format!("{SCRIPT} not-copied"),
        &format!("an earlier line\n{left_out}\n"),
    );
    let notices = notices_here(&resolve(&catalogue).applied_notices, &machine);
    let said = format!("were not copied: {left_out}. Copy them yourself");
    assert!(
        notices.iter().any(|says| says.contains(&said)),
        "{notices:?}"
    );
    assert!(!notices.iter().any(|says| says.contains("earlier line")));
}

/// An export never ends without one, and Resolve says nothing (01/01/2027, on a real computer too).
#[test]
fn it_says_that_an_export_needs_a_sound_input_once_it_is_there() {
    let catalogue = catalogue();
    let lacks_input = format!("{SCRIPT} no-sound-input");
    for (installed, kept, official_one, lacks, is_told) in [
        (0, 0, 1, 0, true),
        // A more recent file was downloaded, or a part of it is missing.
        (10, 0, 1, 0, true),
        (1, 0, 1, 0, true),
        // Its own installer put it there.
        (1, 1, 0, 0, true),
        // There is an input, or nothing tells.
        (0, 0, 1, 1, false),
        (0, 0, 1, 126, false),
        // It is not there.
        (1, 1, 1, 0, false),
    ] {
        let machine = machine(&[RADEON])
            .command(&format!("{SCRIPT} installed"), installed, "")
            .command(&format!("{SCRIPT} kept"), kept, "")
            .command(&official(&catalogue).check, official_one, "")
            .command(&lacks_input, lacks, "");
        let plan = plan(&catalogue, &machine, &[]);
        let mut excluded = plan.excluded.iter();
        let found = excluded.find(|e| e.modification.id == RESOLVE).unwrap();
        let told = found.notice_once_there.as_deref();
        let case = format!("{installed} {kept} {official_one} {lacks}: {told:?}");
        assert_eq!(told.is_some(), is_told, "{case}");
        // What happens, then what to do in the settings of the desktop, and for an export that began.
        let words = ["never finishes an export", "Sound page", "export again"];
        assert!(
            words
                .iter()
                .all(|words| told.is_none_or(|told| told.contains(words))),
            "{case}"
        );
    }
}

/// A session with only these variables about the language, whose checks really run.
struct InLanguage<'a>(&'a [(&'a str, &'a str)]);

impl Machine for InLanguage<'_> {
    fn read_file(&self, path: &str) -> io::Result<String> {
        panic!("{path}")
    }
    fn read_bytes(&self, path: &str) -> io::Result<Vec<u8>> {
        panic!("{path}")
    }
    fn list_dir(&self, path: &str) -> io::Result<Vec<String>> {
        panic!("{path}")
    }
    fn env_var(&self, name: &str) -> Option<String> {
        panic!("{name}")
    }
    fn now(&self) -> SystemTime {
        panic!("no clock")
    }
    fn run(&self, script: &str, limit: Duration) -> io::Result<CommandOutput> {
        let mut launcher = Command::new("/usr/bin/env");
        launcher.args([
            "-u",
            "HOME",
            "-u",
            "LANGUAGE",
            "-u",
            "LANG",
            "-u",
            "LC_MESSAGES",
        ]);
        launcher.args(self.0.iter().map(|(name, value)| format!("{name}={value}")));
        System::run_through(Some(launcher), script, limit)
    }
}

#[test]
fn it_leaves_once_closed_and_says_where_the_color_tables_go() {
    let catalogue = catalogue();
    let there = |kept, open| {
        let machine = machine(&[RADEON])
            .other_commands(0)
            .command(&format!("{SCRIPT} installed"), kept, "")
            .command(&format!("{SCRIPT} kept"), kept, "")
            .command(&format!("{SCRIPT} open"), open, "")
            .command(&official(&catalogue).check, 1, "");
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
    let copy = "~/.local/share/pixodrome/davinci-resolve-projects";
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
    let machine = machine
        .printing_command(
            &format!("{tool} places '{copy}'"),
            &format!("{copy}\0{copy}\0"),
        )
        .printing_command(&format!("{tool} size '{copy}'"), "1024\n");
    let data = user_data(uninstall, &machine);
    let shown = data.iter().map(|d| (d.path.as_deref().unwrap(), d.bytes));
    let expected = [
        (projects, Some(2048)),
        (copy, Some(1024)),
        (backups, Some(2048)),
    ];
    assert_eq!(Vec::from_iter(shown), expected);
}
