//! Occura against nominal times recorded from Temporal server v1.33.0.
//!
//! `design/comparisons/temporal` wrote the two result files by calling the
//! server's own `scheduler.CompiledSpec.GetNextTime`. Each line holds a spec,
//! a cursor and up to twelve successive nominal times.
//!
//! Every case that differs must fall under one of the server's departures
//! from literal matching listed in docs/temporal.md, and the independent
//! model must then side with Occura. The counts per zone are pinned.

#[path = "temporal_reference.rs"]
#[allow(dead_code)]
mod reference;

use occura::recurrence::temporal::{Calendar, Field, Interval, Range, Spec};
use occura::recurrence::{IanaZone, Instant, Next};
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
const STEPS: usize = 12;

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

/// Occura's successive occurrences after the cursor, as Unix seconds, and
/// whether the set ran out within `STEPS`.
fn occura(case: &Case) -> (Vec<i64>, bool) {
    let spec = spec(case);
    let zone = (!case.zone.is_empty()).then(|| IanaZone::load(&case.zone).unwrap());
    let plan = match &zone {
        Some(z) => spec.compile_in(z.as_zone(), None).unwrap(),
        None => spec.compile().unwrap(),
    };
    let mut cursor = Instant::from_unix(case.after).unwrap();
    let mut times = Vec::new();
    while times.len() < STEPS {
        match plan.next(cursor, WORK).unwrap() {
            Next::At(t) => {
                times.push(t.unix_seconds());
                cursor = t;
            }
            Next::Exhausted | Next::KnownEmpty => return (times, true),
        }
    }
    (times, false)
}

fn cases(file: &str) -> Vec<Case> {
    let path = format!("{}/results/{file}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// Offset changes of a zone as (instant, seconds before, seconds after),
/// read from jiff rather than from Occura.
fn changes(zone: &str, lo: i64, hi: i64) -> Vec<(i64, i64, i64)> {
    use jiff::{tz::TimeZone, Timestamp};
    let (canon, data) = jiff_tzdb::get(zone).unwrap();
    let tz = TimeZone::tzif(canon, data).unwrap();
    let ts = |s: i64| Timestamp::from_second(s).unwrap();
    let mut cur = i64::from(tz.to_offset(ts(lo)).seconds());
    let mut out = Vec::new();
    for tr in tz.following(ts(lo)) {
        let at = tr.timestamp().as_second();
        if at >= hi {
            break;
        }
        let off = i64::from(tr.offset().seconds());
        if off != cur {
            out.push((at, cur, off));
            cur = off;
        }
    }
    out
}

/// Why a recorded case differs from Occura. See "Differences from the
/// server" in docs/temporal.md.
#[derive(Debug, PartialEq, Eq, Clone, Copy, PartialOrd, Ord)]
enum Kind {
    Same,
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
    Unexplained,
}

/// The model's occurrences from just after the cursor through the last
/// time that either side reported.
fn model(case: &Case, times: &[i64]) -> Vec<i64> {
    let cal = |c: &Cal| {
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
    };
    let spec = reference::RefSpec {
        calendars: case.calendars.iter().map(cal).collect(),
        intervals: case
            .intervals
            .iter()
            .map(|x| (x[0] as i64, x[1] as i64))
            .collect(),
        cron: Vec::new(),
        excludes: case.excludes.iter().map(cal).collect(),
        start: case.start,
        end: case.end,
    };
    reference::validate(&spec).unwrap();
    let last = times.iter().chain(&case.times).copied().max();
    let Some(last) = last else { return Vec::new() };
    let zone = (!case.zone.is_empty()).then_some(case.zone.as_str());
    reference::occurrences(&spec, zone, None, case.after + 1..last + 1)
}

fn classify(case: &Case) -> Kind {
    let (times, exhausted) = occura(case);
    if times == case.times && exhausted == case.exhausted {
        return Kind::Same;
    }
    // Where the server and Occura differ, the model decides. Occura's
    // list is complete up to its own last time, and the model may know
    // more only when the server ran further.
    let literal = model(case, &times);
    assert_eq!(
        literal[..times.len().min(literal.len())],
        times[..],
        "the model disagrees with Occura"
    );
    if literal.len() > times.len() {
        assert!(!exhausted && times.len() == STEPS);
    }
    // The sequences agree up to the first difference, so its cause lies
    // between the cursor there and the later of the two candidates.
    let k = times
        .iter()
        .zip(&case.times)
        .take_while(|(a, b)| a == b)
        .count();
    let from = if k == 0 { case.after } else { times[k - 1] };
    let to = times
        .get(k)
        .into_iter()
        .chain(case.times.get(k))
        .copied()
        .max()
        .unwrap_or(from);
    if case.zone.is_empty() {
        let early = case.start.map_or(from, |s| s.min(from));
        let longest = case.intervals.iter().map(|x| x[0] as i64).max();
        return match longest {
            Some(every) if early < every => Kind::EarlyInterval,
            _ => Kind::Unexplained,
        };
    }
    let hour = 3600;
    let near = changes(
        &case.zone,
        from.min(to) - 26 * hour,
        from.max(to) + 26 * hour,
    );
    let irregular = near.iter().any(|&(at, before, after)| {
        let width = (after - before).abs();
        let local = at + before.max(after);
        if after > before {
            width % hour != 0 || width % (24 * hour) == 0
        } else {
            width != hour || local % hour != 0
        }
    });
    let eastern = near
        .iter()
        .any(|&(_, before, after)| after < before && after >= 0);
    let midnight = near.iter().any(|&(at, before, after)| {
        let day = 24 * hour;
        after > before && (at + before).div_euclid(day) != (at + after - 1).div_euclid(day)
            || after > before && (at + before).rem_euclid(day) == 0
    });
    if irregular {
        Kind::IrregularChange
    } else if midnight {
        Kind::MidnightGap
    } else if eastern {
        Kind::EasternOverlap
    } else {
        Kind::Unexplained
    }
}

fn tally(file: &str, expected: usize) -> std::collections::BTreeMap<(String, Kind), usize> {
    let cases = cases(file);
    assert_eq!(cases.len(), expected);
    let mut counts = std::collections::BTreeMap::new();
    for (i, case) in cases.iter().enumerate() {
        let kind = classify(case);
        assert_ne!(kind, Kind::Unexplained, "{file} line {}", i + 1);
        *counts.entry((case.zone.clone(), kind)).or_insert(0) += 1;
    }
    counts
}

fn pinned(rows: &[(&str, Kind, usize)]) -> std::collections::BTreeMap<(String, Kind), usize> {
    rows.iter()
        .map(|&(zone, kind, n)| ((zone.to_string(), kind), n))
        .collect()
}

#[test]
fn regular_cases_differ_only_where_documented() {
    let counts = tally("temporal-server-1.33.0.jsonl", 2500);
    let want = pinned(&[
        ("", Kind::Same, 417),
        ("America/New_York", Kind::Same, 417),
        ("America/Sao_Paulo", Kind::Same, 415),
        ("America/Sao_Paulo", Kind::MidnightGap, 1),
        ("Asia/Kolkata", Kind::Same, 416),
        ("Australia/Sydney", Kind::Same, 401),
        ("Australia/Sydney", Kind::EasternOverlap, 16),
        ("Europe/London", Kind::Same, 405),
        ("Europe/London", Kind::EasternOverlap, 12),
    ]);
    assert_eq!(counts, want);
}

#[test]
fn irregular_cases_differ_only_where_documented() {
    let counts = tally("temporal-server-1.33.0-irregular.jsonl", 410);
    let want = pinned(&[
        ("", Kind::Same, 22),
        ("", Kind::EarlyInterval, 68),
        ("Asia/Kathmandu", Kind::Same, 58),
        ("Asia/Kathmandu", Kind::IrregularChange, 2),
        ("Australia/Lord_Howe", Kind::Same, 134),
        ("Australia/Lord_Howe", Kind::IrregularChange, 16),
        ("Pacific/Apia", Kind::Same, 99),
        ("Pacific/Apia", Kind::EasternOverlap, 2),
        ("Pacific/Apia", Kind::IrregularChange, 9),
    ]);
    assert_eq!(counts, want);
}
