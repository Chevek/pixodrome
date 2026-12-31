//! The plan: from the choices that an interface gives, with the default kernel that the user
//! chose before.

use pixodrome_application::flow::plan;
use pixodrome_engine::{Catalogue, ChoiceError, Choices, analyse, load_catalogue};

use crate::fake_computer::FakeComputer;
use crate::support::{REAL_CATALOGUE, choices, computer, ids, keep_fedora};

const FEDORA: &str = "kernel-fedora-default";
const CACHYOS: &str = "kernel-cachyos-default";

/// The choices of the plan that an interface gets for these.
fn followed(
    computer: &FakeComputer,
    catalogue: &Catalogue,
    given: Choices,
) -> Result<Choices, ChoiceError> {
    let mut analysis = analyse(&computer.machine).unwrap();
    analysis.check_states(&computer.machine, catalogue);
    let planned = plan(&computer.machine, catalogue, &analysis, given)?;
    // The plan is the one of these choices.
    for id in &planned.choices.added {
        let mut retained = planned.plan.retained.iter();
        let mut excluded = planned.plan.excluded.iter();
        let is_there = retained.any(|entry| entry.modification.id == *id)
            || excluded.any(|entry| entry.modification.id == *id);
        assert!(is_there, "{id}");
    }
    Ok(planned.choices)
}

#[test]
fn the_kernel_of_fedora_stays_chosen_until_the_user_says_otherwise() {
    let catalogue = load_catalogue(REAL_CATALOGUE).unwrap();
    let mut computer = computer("GNOME");
    let machine = std::mem::take(&mut computer.machine);
    computer.machine = machine.secure_boot(false, None).other_commands(1);
    let followed = |given: Choices| followed(&computer, &catalogue, given).unwrap();
    assert_eq!(followed(choices(&[], &[])), choices(&[], &[]));

    keep_fedora(&computer);
    assert_eq!(followed(choices(&[], &[])), choices(&[FEDORA], &[]));
    // Asked for again: once is enough.
    assert_eq!(followed(choices(&[FEDORA], &[])).added, ids(&[FEDORA]));
    // The other choices win over the earlier one.
    for given in [choices(&[CACHYOS], &[]), choices(&[], &[FEDORA])] {
        assert_eq!(followed(given.clone()), given);
    }
}

#[test]
fn choices_that_cannot_be_followed_give_their_reason() {
    let catalogue = load_catalogue(REAL_CATALOGUE).unwrap();
    let mut computer = computer("KDE");
    let machine = std::mem::take(&mut computer.machine);
    computer.machine = machine.other_commands(1);
    let id = "gone".to_owned();
    assert_eq!(
        followed(&computer, &catalogue, choices(&["gone"], &[])),
        Err(ChoiceError::Unknown { id })
    );
}
