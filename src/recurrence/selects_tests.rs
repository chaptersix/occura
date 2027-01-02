//! Compares the compiled `RRule::selects` with a transcription of
//! `DateSelection.test` in formal/DateSelection.lean.
//!
//! The calendar is walked a day at a time and uses none of the engine's
//! conversions. Both sides read the selector lists of the parsed rule.

use super::rule::{Freq, RRule};
use alloc::{format, string::String, vec::Vec};

/// The days of the Gregorian cycle, after which dates and weekdays repeat.
const CYCLE: i64 = 146_097;

/// What the model knows about one civil day. Day 0 is Monday 0001-01-01.
struct Day {
    day: i64,
    month: i64,
    number: i64,
    month_length: i64,
    /// Days of the year before this one.
    before: i64,
    year_length: i64,
    /// For each week start, the signed numbers of the week of this day.
    weeks: [(i64, i64); 7],
}

fn leap(year: i64) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

fn days(count: i64) -> Vec<Day> {
    // Year `i + 1` runs from `starts[i]` to `starts[i + 1]`. A week can
    // belong to the year after the last one that is listed.
    let mut starts = Vec::from([0]);
    let mut year = 0;
    while starts[year] <= count + 366 {
        year += 1;
        let length = if leap(year as i64) { 366 } else { 365 };
        starts.push(starts[year - 1] + length);
    }
    let mut out = Vec::new();
    let (mut year, mut month, mut number) = (1i64, 1, 1);
    for day in 0..count {
        let february = if leap(year) { 29 } else { 28 };
        let month_length = [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month - 1];
        let start = starts[year as usize - 1];
        let weeks = core::array::from_fn(|wkst| {
            // The week belongs to the year that holds its fourth day.
            let fourth = day - (day - wkst as i64).rem_euclid(7) + 3;
            let owner = starts.iter().rposition(|&s| s <= fourth);
            // Before year 1 there is only year 0, a leap year.
            let (first, end) = owner.map_or((-366, 0), |i| (starts[i], starts[i + 1]));
            (1 + (fourth - first) / 7, -1 - (end - 1 - fourth) / 7)
        });
        out.push(Day {
            day,
            month: month as i64,
            number,
            month_length,
            before: day - start,
            year_length: starts[year as usize] - start,
            weeks,
        });
        number += 1;
        if number > month_length {
            (month, number) = (month + 1, 1);
        }
        if month > 12 {
            (year, month) = (year + 1, 1);
        }
    }
    out
}

/// An omitted list admits every day. Otherwise one of the two signed
/// positions of the day has to be listed.
fn pair<T: Copy + Into<i64>>(list: &[T], forward: i64, back: i64) -> bool {
    list.is_empty() || list.iter().any(|&n| [forward, back].contains(&n.into()))
}

fn model(r: &RRule, seed: &Day, d: &Day) -> bool {
    let (forward, back) = d.weeks[r.wkst as usize];
    let dated = !r.days.is_empty() || !r.year_days.is_empty();
    let day_test = if r.weekdays.is_empty() {
        if r.freq == Freq::Weekly || (r.freq == Freq::Yearly && !r.weeks.is_empty() && !dated) {
            seed.day % 7 == d.day % 7
        } else if matches!(r.freq, Freq::Monthly | Freq::Yearly) && !dated && r.weeks.is_empty() {
            seed.number == d.number
                && (r.freq == Freq::Monthly || !r.months.is_empty() || seed.month == d.month)
        } else {
            true
        }
    } else {
        let (left, right) = if r.freq == Freq::Yearly && r.months.is_empty() {
            (d.before, d.year_length - 1 - d.before)
        } else {
            (d.number - 1, d.month_length - d.number)
        };
        [0, left / 7 + 1, -(right / 7 + 1)].iter().any(|&n| {
            r.weekdays
                .iter()
                .any(|&(p, w)| i64::from(p) == n && i64::from(w) == d.day % 7)
        })
    };
    (r.months.is_empty() || r.months.iter().any(|&m| i64::from(m) == d.month))
        && pair(&r.year_days, d.before + 1, d.before - d.year_length)
        && pair(&r.weeks, forward, back)
        && pair(&r.days, d.number, d.number - d.month_length - 1)
        && day_test
}

/// Every frequency with every choice of date parts that the parser
/// accepts. The two values of each part differ in sign and include the
/// positions that only some months, years or weeks have.
fn rules() -> Vec<RRule> {
    let parts: [(&str, &[&str]); 5] = [
        ("BYMONTH", &["2", "1,4,12"]),
        ("BYMONTHDAY", &["29,31", "1,-1,-29,-31"]),
        ("BYYEARDAY", &["1,60,366", "-1,-306,-366"]),
        ("BYWEEKNO", &["1,53", "-1,-53,20"]),
        ("BYDAY", &["MO,TH,SU", "TU"]),
    ];
    let ordinal = ["1MO,-1FR,5SA,TU", "53TH,-53WE,20SU,-5MO"];
    let mut out = Vec::new();
    for freq in [
        "SECONDLY", "MINUTELY", "HOURLY", "DAILY", "WEEKLY", "MONTHLY", "YEARLY",
    ] {
        // Each part is absent, or takes one of its values. BYDAY can
        // also take a list with ordinals.
        for choice in 0..3 * 3 * 3 * 3 * 5 {
            let mut rest = choice;
            let mut text = format!("FREQ={freq}");
            for (i, (name, values)) in parts.iter().enumerate() {
                let options = if i == 4 { 5 } else { 3 };
                let pick = rest % options;
                rest /= options;
                let value = match pick {
                    0 => continue,
                    1 | 2 => values[pick - 1],
                    _ => ordinal[pick - 3],
                };
                text += &format!(";{name}={value}");
            }
            // Only the week numbers depend on the week start.
            let starts: &[&str] = if text.contains("BYWEEKNO") {
                &["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
            } else {
                &["MO"]
            };
            for start in starts {
                if let Ok(rule) = RRule::parse(&format!("{text};WKST={start}")) {
                    out.push(rule);
                }
            }
        }
    }
    out
}

/// Check each rule on each of the first `count` days. A rule takes one
/// anchor after another, so each one that inherits from its anchor meets
/// all of them.
fn compare(count: i64) {
    use super::calendar::date;

    let calendar = days(count);
    let dates: Vec<_> = (0..count).map(date).collect();
    // A leap day, the last day of a month and of a year, a day that every
    // month has, and the days of one week.
    let anchors: Vec<usize> = [0, 30, 364, 1154, 1155, 1156, 1157, 1158, 1159, 1160].into();
    let rules = rules();
    let (mut frequencies, mut inherited) = (Vec::new(), 0);
    for rule in &rules {
        if !frequencies.contains(&rule.freq) {
            frequencies.push(rule.freq);
        }
        let inherits =
            rule.weekdays.is_empty() && rule.days.is_empty() && rule.year_days.is_empty();
        inherited += usize::from(inherits);
        let seeds = if inherits {
            &anchors[..]
        } else {
            &anchors[..1]
        };
        for &seed in seeds {
            for (day, &b) in calendar.iter().zip(&dates) {
                assert_eq!(
                    rule.selects(dates[seed], b),
                    model(rule, &calendar[seed], day),
                    "{} anchor {seed} day {}",
                    String::from(rule.source()),
                    day.day
                );
            }
        }
    }
    assert_eq!(frequencies.len(), 7);
    assert!(inherited > 0 && rules.len() > 1000, "{}", rules.len());
}

#[test]
fn date_selection_matches_model() {
    // Every January 1 weekday, with and without a leap day.
    compare(10_227);
}

#[test]
#[ignore = "the whole Gregorian cycle, run in release mode"]
fn date_selection_matches_model_over_gregorian_cycle() {
    compare(CYCLE);
}
