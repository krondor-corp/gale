//! Month-day dates and windows: calendar entries that repeat every year.

use std::fmt;
use std::str::FromStr;

use chrono::{Datelike, NaiveDate};
use serde::{Deserialize, Deserializer};

/// A day of the year, `MM-DD`, without a year.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MonthDay {
    pub month: u32,
    pub day: u32,
}

impl MonthDay {
    /* Getters */

    /// This day in `year` (29 February falls back to the 28th).
    pub fn in_year(self, year: i32) -> NaiveDate {
        NaiveDate::from_ymd_opt(year, self.month, self.day)
            .or_else(|| NaiveDate::from_ymd_opt(year, self.month, self.day - 1))
            .expect("checked when parsed")
    }

    /// True if `date` falls on this day of the year.
    pub fn is(self, date: NaiveDate) -> bool {
        self.in_year(date.year()) == date
    }
}

impl FromStr for MonthDay {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let bad = || format!("`{s}` is not a month-day like \"06-15\"");
        let (m, d) = s.split_once('-').ok_or_else(bad)?;
        let (month, day) = (m.parse().map_err(|_| bad())?, d.parse().map_err(|_| bad())?);
        NaiveDate::from_ymd_opt(2024, month, day).ok_or_else(bad)?;
        Ok(Self { month, day })
    }
}

impl fmt::Display for MonthDay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:02}-{:02}", self.month, self.day)
    }
}

impl<'de> Deserialize<'de> for MonthDay {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d)?
            .parse()
            .map_err(serde::de::Error::custom)
    }
}

/// An inclusive month-day range, `from` no later than `to` in the year.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Window {
    pub from: MonthDay,
    pub to: MonthDay,
}

impl Window {
    /* Getters */

    /// True if `date` falls inside the window in its year.
    pub fn contains(&self, date: NaiveDate) -> bool {
        (self.from.in_year(date.year())..=self.to.in_year(date.year())).contains(&date)
    }

    /// How far `date` is through the window: 0 on `from`, 1 on `to`.
    pub fn progress(&self, date: NaiveDate) -> f64 {
        let from = self.from.in_year(date.year());
        let span = (self.to.in_year(date.year()) - from).num_days();
        if span == 0 {
            return 1.0;
        }
        ((date - from).num_days() as f64 / span as f64).clamp(0.0, 1.0)
    }
}
