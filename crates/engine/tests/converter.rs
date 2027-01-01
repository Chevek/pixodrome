//! The converter in the plan of the real catalogue: it comes with DaVinci Resolve, which does not
//! need it, and only where a repository has its package.

mod fake_machine;

use fake_machine::FakeMachine;
use pixodrome_engine::{
    Catalogue, Choices, Detection, ExcludedReason, Plan, RetainedReason, State, analyse,
    compute_plan, load_catalogue, objections, offer_updates,
};

const CONVERTER: &str = "pixodrome-converter";
const RESOLVE: &str = "davinci-resolve";
const CODECS: &str = "multimedia-codecs";
const RESOLVE_CHECK: &str = "/usr/libexec/pixodrome/pixodrome-davinci-resolve installed";
const CONVERTER_CHECK: &str = "rpm -q pixodrome-converter";

fn catalogue() -> Catalogue {
    load_catalogue(include_str!("../../../modifications.toml")).unwrap()
}

/// An AMD card, Secure Boot off, and nothing applied.
fn without_repository() -> FakeMachine {
    FakeMachine::fedora("45", "GNOME")
        .pci(&[("0x1002", "0x744c", "0x030000")])
        .secure_boot(false, None)
        .other_commands(1)
}

fn machine() -> FakeMachine {
    without_repository().pixodrome_repository()
}

fn plan<'a>(
    catalogue: &'a Catalogue,
    machine: &FakeMachine,
    added: &[&str],
    refused: &[&str],
) -> Plan<'a> {
    let mut analysis = analyse(machine).unwrap();
    analysis.check_states(machine, catalogue);
    let owned = |ids: &[&str]| ids.iter().map(|id| id.to_string()).collect();
    let choices = Choices {
        added: owned(added),
        refused: owned(refused),
    };
    let plan = compute_plan(catalogue, &analysis, &choices).unwrap();
    offer_updates(catalogue, &analysis, &choices, plan).0
}

/// Why it comes, or nothing.
fn comes(plan: &Plan) -> Option<RetainedReason> {
    let mut retained = plan.retained.iter();
    let found = retained.find(|r| r.modification.id == CONVERTER);
    found.map(|retained| retained.reason.clone())
}

/// All the reasons why it does not come, or nothing if the plan does not name it.
fn why_not(plan: &Plan) -> Vec<ExcludedReason> {
    assert_eq!(comes(plan), None);
    let mut excluded = plan.excluded.iter();
    let found = excluded.find(|e| e.modification.id == CONVERTER);
    found.map_or(Vec::new(), |found| {
        let others = found.other_reasons.iter();
        others.fold(vec![found.reason.clone()], |mut all, reason| {
            all.push(reason.clone());
            all
        })
    })
}

#[test]
fn it_comes_with_resolve_unless_the_user_refuses_it() {
    let catalogue = catalogue();
    let machine = machine();
    let with = plan(&catalogue, &machine, &[RESOLVE], &[]);
    let software = RESOLVE.into();
    assert_eq!(
        comes(&with),
        Some(RetainedReason::SelectedWith { software })
    );
    // The codecs bring the ffmpeg of RPM Fusion first: it must not leave with the converter.
    let ids = with.ids_to_run();
    let place = |id| ids.iter().position(|other| *other == id).unwrap();
    assert!(place(CODECS) < place(CONVERTER), "{ids:?}");

    let without = plan(&catalogue, &machine, &[RESOLVE], &[CONVERTER]);
    assert_eq!(why_not(&without), [ExcludedReason::Refused]);
    assert!(without.ids_to_run().contains(&RESOLVE));

    let asked = plan(&catalogue, &machine, &[RESOLVE, CONVERTER], &[]);
    assert_eq!(comes(&asked), Some(RetainedReason::Chosen));
}

#[test]
fn without_resolve_nothing_is_said_of_it_unless_it_is_there() {
    let catalogue = catalogue();
    let machine = machine();
    assert_eq!(why_not(&plan(&catalogue, &machine, &[], &[])), []);
    let asked = plan(&catalogue, &machine, &[CONVERTER], &[]);
    assert_eq!(comes(&asked), Some(RetainedReason::Chosen));
    assert!(!asked.ids_to_run().contains(&RESOLVE));

    let not_selected = [ExcludedReason::NotSelected];
    for (check, state) in [(CONVERTER_CHECK, State::Done), (RESOLVE_CHECK, State::ToDo)] {
        let there = self::machine().command(check, 0, "");
        let plan = plan(&catalogue, &there, &[], &[]);
        assert_eq!(why_not(&plan), not_selected, "{check}");
        let mut excluded = plan.excluded.iter();
        let found = excluded.find(|e| e.modification.id == CONVERTER);
        assert_eq!(found.unwrap().state, Some(state));
    }
}

/// The driver of this card only changes once its key is confirmed, and DaVinci Resolve waits for it:
/// the converter would be of no use before.
#[test]
fn it_waits_with_resolve_unless_the_user_asks_for_it() {
    let catalogue = catalogue();
    let mut modifications = catalogue.modifications.iter();
    let driver = modifications.find(|m| m.id == "nvidia-signed").unwrap();
    let machine = FakeMachine::fedora("45", "GNOME")
        .pci(&[("0x10de", "0x2b85", "0x030000")])
        .secure_boot(true, None)
        .other_commands(1)
        .command(driver.check.as_ref().unwrap(), 0, "")
        .pixodrome_repository();
    let waits = [ExcludedReason::AwaitingLocalKey {
        key: "secure-boot-mok".into(),
    }];

    let first = plan(&catalogue, &machine, &[RESOLVE, "nvidia-driver"], &[]);
    let resolve = first.excluded.iter().find(|e| e.modification.id == RESOLVE);
    assert_eq!(resolve.unwrap().reason, waits[0]);
    assert_eq!(why_not(&first), waits);

    let added = [RESOLVE, "nvidia-driver", CONVERTER];
    let asked = plan(&catalogue, &machine, &added, &[]);
    assert_eq!(comes(&asked), Some(RetainedReason::Chosen));
}

/// The user may have removed it: an update would bring it back each time.
#[test]
fn an_update_of_resolve_does_not_bring_it() {
    let catalogue = catalogue();
    let machine =
        machine()
            .command(RESOLVE_CHECK, 10, "")
            .command("test -e /opt/resolve/bin/resolve", 1, "");
    for added in [&[][..], &[RESOLVE]] {
        let plan = plan(&catalogue, &machine, added, &[]);
        assert!(plan.ids_to_run().contains(&RESOLVE));
        assert_eq!(why_not(&plan), [ExcludedReason::NotSelected]);
    }
}

/// Before its package is published, nobody must see DaVinci Resolve fail for it.
#[test]
fn without_a_repository_that_has_it_resolve_comes_alone_and_the_plan_says_why() {
    let catalogue = catalogue();
    let detections = vec![Detection::PixodromeRepository];
    let missing = [ExcludedReason::NotDetected { detections }];
    for added in [&[RESOLVE][..], &[RESOLVE, CONVERTER]] {
        let plan = plan(&catalogue, &without_repository(), added, &[]);
        assert!(plan.ids_to_run().contains(&RESOLVE));
        assert_eq!(why_not(&plan), missing);
    }
    let silent = plan(&catalogue, &without_repository(), &[], &[]);
    assert_eq!(why_not(&silent), []);
}

#[test]
fn it_needs_the_codecs() {
    let catalogue = catalogue();
    let plan = plan(&catalogue, &machine(), &[RESOLVE], &[CODECS]);
    assert!(plan.ids_to_run().contains(&RESOLVE));
    let missing = vec![CODECS.into()];
    let expected = [ExcludedReason::MissingPrerequisites { missing }];
    assert_eq!(why_not(&plan), expected);
}

/// Root receives it without DaVinci Resolve, which the session installs.
#[test]
fn root_accepts_it_alone_but_not_without_what_it_needs() {
    let catalogue = catalogue();
    let machine = machine();
    let judged = |machine: &FakeMachine, ids: &[&str]| {
        let analysis = analyse(machine).unwrap();
        let run = |script: &str, limit| {
            use pixodrome_engine::Machine;
            machine.run(script, limit)
        };
        objections(ids, &catalogue, &analysis, &run, &run).len()
    };
    assert_eq!(judged(&machine, &["terra", CODECS, CONVERTER]), 0);
    assert_eq!(judged(&machine, &[CONVERTER]), 1);
    let nowhere = without_repository();
    assert_eq!(judged(&nowhere, &["terra", CODECS, CONVERTER]), 1);
}

#[test]
fn the_notice_of_resolve_about_the_formats_leads_to_it() {
    let catalogue = catalogue();
    let mut modifications = catalogue.modifications.iter();
    let resolve = modifications.find(|m| m.id == RESOLVE).unwrap();
    let notice = resolve.notice.as_ref().unwrap();
    assert!(notice.contains("Pixodrome Converter"), "{notice}");
}
