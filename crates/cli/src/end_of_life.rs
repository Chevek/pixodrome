//! What is said of the end of life of this Fedora: in the plan while Pixodrome still acts, then in
//! the refusal, by the plan and by the root helper.

use pixodrome_engine::{Date, EndOfLife};

pub fn warning(end_of_life: &EndOfLife) -> String {
    let EndOfLife {
        fedora,
        end,
        has_ended,
        last_day,
    } = end_of_life;
    // The date may be a little early, hence "may".
    let what_to_do = if *has_ended {
        format!(
            "reached its end of life on {end}: it may get no more fixes, security fixes included. \
             Upgrade to a newer version of Fedora now"
        )
    } else {
        format!(
            "reaches its end of life on {end}: from that day on, it may get no more fixes, \
             security fixes included. Upgrade to a newer version of Fedora before then"
        )
    };
    format!(
        "Fedora {fedora} {what_to_do}. Pixodrome still works on Fedora {fedora} until {last_day}, \
         then changes nothing on it any more"
    )
}

pub fn past(fedora: u32, end: Date, today: Date) -> String {
    format!(
        "Fedora {fedora} reached its end of life on {end}: it gets no more fixes, security fixes \
         included, and Pixodrome changes nothing on it any more. Upgrade to a newer version of \
         Fedora, then run this command again. This computer says that today is {today}: if that \
         is wrong, set its clock first"
    )
}
