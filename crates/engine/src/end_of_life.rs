//! The end of life of this Fedora, as the computer itself gives it: Pixodrome warns for some time,
//! then does nothing more there. Without the network, so that an old copy of Pixodrome does it too.

use crate::{Date, Machine, Refusal};

/// The first day without fixes, in `/etc/os-release`: see os-release(5).
pub(crate) const SUPPORT_END: &str = "SUPPORT_END";

/// How long Pixodrome still acts after that day. It may be a little early: 2027-05-19 for
/// Fedora 44, which Fedora then announced for 2027-06-02.
const DAYS_AFTER: i64 = 30;

/// How long before it the user is warned.
const DAYS_BEFORE: i64 = 30;

/// What the user has to know of it while Pixodrome still acts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndOfLife {
    pub fedora: u32,
    /// The first day without fixes.
    pub end: Date,
    /// Whether this day has come.
    pub has_ended: bool,
    /// The last one when Pixodrome acts on this Fedora.
    pub last_day: Date,
}

/// `support_end` is as the computer gives it. Unreadable or absent, it holds nothing back, and the
/// clock is not even asked.
pub(crate) fn end_of_life(
    fedora: u32,
    support_end: Option<String>,
    machine: &dyn Machine,
) -> Result<Option<EndOfLife>, Refusal> {
    let Some(end) = support_end.and_then(|text| Date::try_from(text).ok()) else {
        return Ok(None);
    };
    let today = Date::of(machine.now());
    let last_day = end.plus_days(DAYS_AFTER);
    if today > last_day {
        return Err(Refusal::PastEndOfLife { fedora, end, today });
    }
    Ok((today >= end.plus_days(-DAYS_BEFORE)).then_some(EndOfLife {
        fedora,
        end,
        has_ended: today >= end,
        last_day,
    }))
}
