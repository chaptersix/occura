//! Occura against nominal times recorded from Temporal server v1.33.0.
//!
//! `design/comparisons/temporal` wrote the two result files by calling the
//! server's own `scheduler.CompiledSpec.GetNextTime`. Each line holds a spec,
//! a cursor and up to twelve successive nominal times.
//!
//! Every case that differs must fall under one of the server's departures
//! from literal matching listed in docs/temporal.md, and the independent
//! model must then side with Occura. The counts per zone are pinned.

#[allow(dead_code)]
mod kit;
#[path = "temporal_reference.rs"]
#[allow(dead_code)]
mod reference;

use kit::recorded::{self, Successors};
use occura::recurrence::temporal::{Calendar, Field, Interval, Range, Spec};
use occura::recurrence::{IanaZone, Instant};
use serde::Deserialize;

#[derive(Deserialize)]
struct Cal {
    second: Vec<[i32; 3]>,
    minute: Vec<[i32; 3]>,
    hour: Vec<[i32; 3]>,
    day_of_month: Vec<[i32; 3]>,
    month: Vec<[i32; 3]>,
    year: Vec<[i32; 3]>,
    day_of_week: Vec<[i32; 3]>,
}

#[derive(Deserialize)]
struct Case {
    zone: String,
    calendars: Vec<Cal>,
    intervals: Vec<[u64; 2]>,
    excludes: Vec<Cal>,
    start: Option<i64>,
    end: Option<i64>,
    after: i64,
    times: Vec<i64>,
    exhausted: bool,
}

const WORK: usize = 50_000_000;

fn calendar(c: &Cal) -> Calendar {
    let ranges =
        |v: &[[i32; 3]]| -> Vec<Range> { v.iter().map(|r| Range::new(r[0], r[1], r[2])).collect() };
    Calendar::new()
        .with(Field::Second, &ranges(&c.second))
        .and_then(|x| x.with(Field::Minute, &ranges(&c.minute)))
        .and_then(|x| x.with(Field::Hour, &ranges(&c.hour)))
        .and_then(|x| x.with(Field::DayOfMonth, &ranges(&c.day_of_month)))
        .and_then(|x| x.with(Field::Month, &ranges(&c.month)))
        .and_then(|x| x.with(Field::Year, &ranges(&c.year)))
        .and_then(|x| x.with(Field::DayOfWeek, &ranges(&c.day_of_week)))
        .expect("the server accepted this calendar")
}

fn spec(case: &Case) -> Spec {
    let mut spec = Spec::new();
    for c in &case.calendars {
        spec = spec.calendar(calendar(c)).unwrap();
    }
    for [every, phase] in &case.intervals {
        spec = spec
            .interval(Interval::new(*every, *phase).unwrap())
            .unwrap();
    }
    for c in &case.excludes {
        spec = spec.exclude(calendar(c)).unwrap();
    }
    if let Some(t) = case.start {
        spec = spec.starting(Instant::from_unix(t).unwrap());
    }
    if let Some(t) = case.end {
        spec = spec.ending(Instant::from_unix(t).unwrap());
    }
    spec
}

/// Why a recorded case differs from Occura. See "Differences from the
/// server" in docs/temporal.md.
#[derive(Debug, PartialEq, Eq, Clone, Copy, PartialOrd, Ord)]
enum Kind {
    /// A repeated hour in a zone at or east of Greenwich.
    EasternOverlap,
    /// A gap that is not a whole number of hours, or is a multiple of a
    /// day, or an overlap that is not one hour starting on the hour.
    IrregularChange,
    /// A gap that covers local midnight. The server reads the weekday of
    /// the missing midnight label, which Go moves to the previous day.
    MidnightGap,
    /// An interval queried from before its first period after the epoch,
    /// or from before 1970.
    EarlyInterval,
}

fn model_calendar(c: &Cal) -> reference::RefCalendar {
    let ranges = |v: &[[i32; 3]]| -> Vec<reference::RefRange> {
        v.iter()
            .map(|r| reference::RefRange {
                start: r[0],
                end: r[1],
                step: r[2],
            })
            .collect()
    };
    reference::RefCalendar {
        second: ranges(&c.second),
        minute: ranges(&c.minute),
        hour: ranges(&c.hour),
        day_of_month: ranges(&c.day_of_month),
        month: ranges(&c.month),
        year: ranges(&c.year),
        day_of_week: ranges(&c.day_of_week),
        comment: String::new(),
    }
}

impl recorded::Case for Case {
    type Class = Kind;
    const STEPS: usize = 12;

    fn group(&self) -> &str {
        &self.zone
    }

    fn after(&self) -> i64 {
        self.after
    }

    fn upstream(&self) -> Successors {
        Successors {
            times: self.times.clone(),
            exhausted: self.exhausted,
        }
    }

    fn occura(&self) -> Successors {
        let spec = spec(self);
        let zone = (!self.zone.is_empty()).then(|| IanaZone::load(&self.zone).unwrap());
        let plan = match &zone {
            Some(z) => spec.compile_in(z.as_zone(), None).unwrap(),
            None => spec.compile().unwrap(),
        };
        let (times, stop) = kit::walk(&plan, self.after, i64::MAX, Self::STEPS, WORK);
        Successors {
            times,
            exhausted: stop == kit::Stop::End,
        }
    }

    fn model(&self, last: i64) -> Vec<i64> {
        let spec = reference::RefSpec {
            calendars: self.calendars.iter().map(model_calendar).collect(),
            intervals: self
                .intervals
                .iter()
                .map(|x| (x[0] as i64, x[1] as i64))
                .collect(),
            excludes: self.excludes.iter().map(model_calendar).collect(),
            start: self.start,
            end: self.end,
        };
        reference::validate(&spec).unwrap();
        let zone = (!self.zone.is_empty()).then_some(self.zone.as_str());
        reference::occurrences(&spec, zone, None, self.after + 1..last + 1)
    }

    fn classify(&self, from: i64, to: i64) -> Option<Kind> {
        if self.zone.is_empty() {
            let early = self.start.map_or(from, |s| s.min(from));
            let longest = self.intervals.iter().map(|x| x[0] as i64).max();
            return longest
                .is_some_and(|every| early < every)
                .then_some(Kind::EarlyInterval);
        }
        let hour = 3600;
        let day = 24 * hour;
        let near = kit::changes(
            &self.zone,
            from.min(to) - 26 * hour,
            from.max(to) + 26 * hour,
        );
        let irregular = near.iter().any(|&(at, before, after)| {
            let width = (after - before).abs();
            let local = at + before.max(after);
            if after > before {
                width % hour != 0 || width % day == 0
            } else {
                width != hour || local % hour != 0
            }
        });
        let eastern = near
            .iter()
            .any(|&(_, before, after)| after < before && after >= 0);
        let midnight = near.iter().any(|&(at, before, after)| {
            after > before
                && ((at + before).div_euclid(day) != (at + after - 1).div_euclid(day)
                    || (at + before).rem_euclid(day) == 0)
        });
        if irregular {
            Some(Kind::IrregularChange)
        } else if midnight {
            Some(Kind::MidnightGap)
        } else if eastern {
            Some(Kind::EasternOverlap)
        } else {
            None
        }
    }
}

#[test]
fn regular_cases_differ_only_where_documented() {
    recorded::compare::<Case>(
        "temporal-server-1.33.0.jsonl",
        2500,
        &[
            ("", None, 417),
            ("America/New_York", None, 417),
            ("America/Sao_Paulo", None, 415),
            ("America/Sao_Paulo", Some(Kind::MidnightGap), 1),
            ("Asia/Kolkata", None, 416),
            ("Australia/Sydney", None, 401),
            ("Australia/Sydney", Some(Kind::EasternOverlap), 16),
            ("Europe/London", None, 405),
            ("Europe/London", Some(Kind::EasternOverlap), 12),
        ],
    );
}

#[test]
fn irregular_cases_differ_only_where_documented() {
    recorded::compare::<Case>(
        "temporal-server-1.33.0-irregular.jsonl",
        410,
        &[
            ("", None, 22),
            ("", Some(Kind::EarlyInterval), 68),
            ("Asia/Kathmandu", None, 58),
            ("Asia/Kathmandu", Some(Kind::IrregularChange), 2),
            ("Australia/Lord_Howe", None, 134),
            ("Australia/Lord_Howe", Some(Kind::IrregularChange), 16),
            ("Pacific/Apia", None, 99),
            ("Pacific/Apia", Some(Kind::EasternOverlap), 2),
            ("Pacific/Apia", Some(Kind::IrregularChange), 9),
        ],
    );
}
