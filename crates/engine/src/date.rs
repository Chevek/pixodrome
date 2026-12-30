//! A day of the calendar, in UTC, as `YYYY-MM-DD`: in the files of the system, in the JSON and in
//! the names of the logs.

use std::fmt;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

const DAY: u64 = 86_400;

/// Counted in days since 1970-01-01.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Deserialize, Serialize)]
#[serde(try_from = "String", into = "String")]
pub struct Date(i64);

// Below, years start in March: the leap day is then their last one. An era is 400 years, or
// 146 097 days, and 719 468 days separate 0000-03-01 from 1970-01-01.

impl Date {
    /// Before 1970, that day.
    pub fn of(time: SystemTime) -> Self {
        let since = time.duration_since(UNIX_EPOCH).unwrap_or_default();
        Self((since.as_secs() / DAY).cast_signed())
    }

    pub(crate) fn plus_days(self, days: i64) -> Self {
        Self(self.0 + days)
    }

    /// `None` for anything else than a day that exists.
    fn read(text: &str) -> Option<Self> {
        // Also keeps the numbers small.
        if text.len() != "YYYY-MM-DD".len() {
            return None;
        }
        let numbers: Result<Vec<i64>, _> = text.split('-').map(str::parse).collect();
        let [year, month, day] = numbers.ok()?[..] else {
            return None;
        };
        let (year, month) = match month {
            3.. => (year, month - 3),
            _ => (year - 1, month + 9),
        };
        let (era, year) = (year.div_euclid(400), year.rem_euclid(400));
        let day = 365 * year + year / 4 - year / 100 + (153 * month + 2) / 5 + day - 1;
        let date = Self(era * 146_097 + day - 719_468);
        // Another day, or another text, for the 31st of June or a sign.
        (date.to_string() == text).then_some(date)
    }
}

impl fmt::Display for Date {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let days = self.0 + 719_468;
        let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
        let year = (day - day / 1_460 + day / 36_524 - day / 146_096) / 365;
        let day = day - (365 * year + year / 4 - year / 100);
        let month = (5 * day + 2) / 153;
        let day = day - (153 * month + 2) / 5 + 1;
        let (month, next) = if month < 10 {
            (month + 3, 0)
        } else {
            (month - 9, 1)
        };
        let year = era * 400 + year + next;
        write!(f, "{year:04}-{month:02}-{day:02}")
    }
}

impl TryFrom<String> for Date {
    type Error = String;

    fn try_from(text: String) -> Result<Self, Self::Error> {
        Self::read(&text).ok_or_else(|| format!("{text:?} is not a day as YYYY-MM-DD"))
    }
}

impl From<Date> for String {
    fn from(date: Date) -> Self {
        date.to_string()
    }
}
