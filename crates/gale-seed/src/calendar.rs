//! The hiring calendar `gale seed feed` walks, loaded from
//! `data/seed/calendar.toml`.
//!
//! As with `dist.toml`, the numbers live in the TOML file: this module gives
//! them types, reads month-day windows, and checks that they make sense.

use std::fmt;
use std::str::FromStr;
use std::sync::OnceLock;

use chrono::{Datelike, NaiveDate, Weekday};
use serde::{Deserialize, Deserializer};

use crate::error::SeedError;
use crate::CALENDAR_TOML;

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

/// The whole of `data/seed/calendar.toml`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Calendar {
    pub version: u32,
    pub certificates: Certificates,
    pub withdrawals: Withdrawals,
    pub postings: Vec<Postings>,
    pub excessing: Excessing,
    pub open_market: OpenMarket,
    pub hiring: Vec<Hiring>,
    pub resignations: Resignations,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Certificates {
    /// New applicants per 100 applicants per day (Poisson).
    pub issued_per_day: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Withdrawals {
    pub pct_per_day: f64,
}

/// A wave of vacancy postings.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Postings {
    pub name: String,
    #[serde(flatten)]
    pub window: Window,
    /// Postings per 100 applicants per day on the first and last day.
    pub per_day: [f64; 2],
    pub open_days: u32,
}

impl Postings {
    /* Getters */

    /// The expected number of postings on `date` per 100 applicants.
    pub fn rate_on(&self, date: NaiveDate) -> f64 {
        if !self.window.contains(date) {
            return 0.0;
        }
        let t = self.window.progress(date);
        self.per_day[0] + (self.per_day[1] - self.per_day[0]) * t
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Excessing {
    #[serde(flatten)]
    pub window: Window,
    pub school_pct_per_day: f64,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OpenMarket {
    pub opens: MonthDay,
    pub closes: MonthDay,
}

impl OpenMarket {
    /* Getters */

    /// The window's dates in `year`.
    pub fn in_year(&self, year: i32) -> (NaiveDate, NaiveDate) {
        (self.opens.in_year(year), self.closes.in_year(year))
    }
}

/// Days the matcher runs: the listed weekdays inside the window.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Hiring {
    #[serde(flatten)]
    pub window: Window,
    pub weekdays: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Resignations {
    #[serde(flatten)]
    pub window: Window,
    pub pct_per_day: f64,
}

impl Calendar {
    /// The calendar vendored in `data/seed/calendar.toml`, parsed and checked once.
    pub fn vendored() -> &'static Calendar {
        static CACHE: OnceLock<Calendar> = OnceLock::new();
        CACHE.get_or_init(|| {
            Calendar::parse(CALENDAR_TOML).expect("data/seed/calendar.toml must be valid")
        })
    }

    /// Parse and check a calendar file.
    pub fn parse(input: &str) -> Result<Self, SeedError> {
        let calendar: Calendar = toml::from_str(input).map_err(SeedError::CalendarParse)?;
        calendar.check()?;
        Ok(calendar)
    }

    /* Getters */

    /// True if the matcher runs on `date`.
    pub fn is_hiring_day(&self, date: NaiveDate) -> bool {
        self.hiring.iter().any(|h| {
            h.window.contains(date)
                && h.weekdays
                    .iter()
                    .any(|w| w.parse::<Weekday>() == Ok(date.weekday()))
        })
    }

    fn check(&self) -> Result<(), SeedError> {
        let bad = |msg: String| Err(SeedError::Calendar(msg));
        if self.version != 1 {
            return bad(format!("unsupported version {}", self.version));
        }
        let mut windows = vec![
            ("excessing".to_string(), self.excessing.window),
            ("resignations".to_string(), self.resignations.window),
            (
                "open_market".to_string(),
                Window {
                    from: self.open_market.opens,
                    to: self.open_market.closes,
                },
            ),
        ];
        windows.extend(
            self.postings
                .iter()
                .map(|p| (format!("postings `{}`", p.name), p.window)),
        );
        windows.extend(self.hiring.iter().map(|h| ("hiring".to_string(), h.window)));
        for (name, w) in windows {
            if w.from > w.to {
                return bad(format!("{name}: {} is after {}", w.from, w.to));
            }
        }
        for h in &self.hiring {
            if let Some(w) = h.weekdays.iter().find(|w| w.parse::<Weekday>().is_err()) {
                return bad(format!("hiring: `{w}` is not a weekday"));
            }
        }
        let rates = [
            self.certificates.issued_per_day,
            self.withdrawals.pct_per_day,
            self.excessing.school_pct_per_day,
            self.resignations.pct_per_day,
        ];
        let postings = self.postings.iter().flat_map(|p| p.per_day);
        if rates
            .into_iter()
            .chain(postings)
            .any(|r| !r.is_finite() || r < 0.0)
        {
            return bad("rates must be non-negative numbers".to_string());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(m: u32, d: u32) -> NaiveDate {
        NaiveDate::from_ymd_opt(2026, m, d).unwrap()
    }

    #[test]
    fn the_vendored_calendar_walks_the_doe_hiring_year() {
        let c = Calendar::vendored();

        // Tuesday 16 June 2026 is a hiring day; Monday the 15th is not.
        assert!(c.is_hiring_day(day(6, 16)));
        assert!(!c.is_hiring_day(day(6, 15)));
        // No hiring in the spring, while postings ramp up.
        assert!(!c.is_hiring_day(day(4, 7)));
        let spring = &c.postings[0];
        assert!(spring.rate_on(day(3, 1)) < spring.rate_on(day(5, 31)));
        assert_eq!(spring.rate_on(day(7, 1)), 0.0);

        assert!(c.excessing.window.contains(day(6, 10)));
        assert!(c.open_market.opens.is(day(6, 1)));
    }

    #[test]
    fn a_window_that_runs_backwards_or_a_bad_weekday_is_rejected() {
        let backwards = CALENDAR_TOML.replacen(
            "from = \"06-01\"\nto = \"06-30\"",
            "from = \"06-30\"\nto = \"06-01\"",
            1,
        );
        assert!(matches!(
            Calendar::parse(&backwards),
            Err(SeedError::Calendar(_))
        ));

        let weekday = CALENDAR_TOML.replacen("\"tue\"", "\"someday\"", 1);
        assert!(matches!(
            Calendar::parse(&weekday),
            Err(SeedError::Calendar(_))
        ));

        let date = CALENDAR_TOML.replacen("opens = \"06-01\"", "opens = \"06-31\"", 1);
        assert!(matches!(
            Calendar::parse(&date),
            Err(SeedError::CalendarParse(_))
        ));
    }
}
