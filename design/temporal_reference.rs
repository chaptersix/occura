//! Independent reference model for the `temporal-calendar-v1` profile in
//! `docs/temporal.md`.
//!
//! Written from the specification alone, for clarity rather than speed. It
//! never calls Occura, and zones come straight from `jiff`. Each calendar
//! field is a plain set of allowed values and weekdays come from chrono.
//! The zone table is copied from `cron_reference.rs`.
//!
//! The model covers calendars, intervals, exclusions, bounds and cron
//! strings. A cron string is parsed here into the same plain sets, following
//! the numbered steps of "Cron strings". Parsing goes on past an unsupported
//! part, because an invalid part anywhere takes precedence. A field-form
//! string then counts as one more inclusion calendar and an `@every` string as
//! one more interval.
//!
//! Instants are Unix seconds. A civil label is an `i64` too: the seconds from
//! 1970-01-01T00:00:00 on a proleptic Gregorian wall clock, so that in UTC a
//! label and its instant are the same number.
//!
//! Every function that takes a spec, other than `validate`, expects one that
//! `validate` accepts. The zone is always the caller's: when `spec_zone_name`
//! names one, the profile requires the caller to pass that same zone.
//!
//! With an `Error` policy a label is rejected and counts as no start. `occurrences` and
//! `Member` cannot fail and leave it out. `Queries` answers `matches`, `next`, `between`
//! and the overlap query with the faults of "Queries and work". Its lengths are elapsed
//! seconds: one with days is in `duration_reference.rs`. Work is not counted, so there is
//! no `BudgetExceeded`, and the budget of a step is not modelled.

use chrono::{Datelike, NaiveDate, Timelike};
use jiff::{tz::TimeZone, Timestamp};
use std::collections::BTreeSet;
use std::ops::Range;

// ---------------------------------------------------------------- types

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefError {
    Invalid,
    Unsupported,
    InputLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefRange {
    pub start: i32,
    pub end: i32,
    pub step: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefCalendar {
    pub second: Vec<RefRange>,
    pub minute: Vec<RefRange>,
    pub hour: Vec<RefRange>,
    pub day_of_month: Vec<RefRange>,
    pub month: Vec<RefRange>,
    pub year: Vec<RefRange>,
    pub day_of_week: Vec<RefRange>,
    pub comment: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefSpec {
    pub calendars: Vec<RefCalendar>,
    /// `(every, phase)` in seconds.
    pub intervals: Vec<(i64, i64)>,
    /// The text of each cron string.
    pub cron: Vec<String>,
    pub excludes: Vec<RefCalendar>,
    /// Unix seconds.
    pub start: Option<i64>,
    pub end: Option<i64>,
}

/// What a cron string means.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RefCron {
    /// The field form. Each set holds the selected values.
    Fields {
        second: BTreeSet<i32>,
        minute: BTreeSet<i32>,
        hour: BTreeSet<i32>,
        day_of_month: BTreeSet<i32>,
        month: BTreeSet<i32>,
        /// 0 to 6. Sunday written as 7 is already 0.
        day_of_week: BTreeSet<i32>,
        /// None selects every year.
        year: Option<BTreeSet<i32>>,
        /// The name in the `TZ=` or `CRON_TZ=` prefix.
        zone: Option<String>,
        comment: String,
    },
    /// The `@every` form, in whole seconds with `0 <= phase < every`. It
    /// never has a zone, because a prefix on it is unsupported.
    Every {
        every: i64,
        phase: i64,
        comment: String,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefGap {
    Skip,
    ShiftForward,
    ShiftBackward,
    Transition,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefOverlap {
    Earlier,
    Later,
    Both,
    Skip,
    Error,
}

/// The fault of a query, in "the order of a set".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum RefFault {
    MissingTime,
    RepeatedTime,
    OutOfRange,
}

/// The literal clock: what a spec means unless the caller says otherwise.
pub const DEFAULT_POLICY: (RefGap, RefOverlap) = (RefGap::Skip, RefOverlap::Both);

/// 2100-12-31T23:59:59Z.
pub const LAST_INSTANT: i64 = 4_133_980_799;
/// Inclusions match no label in a later local year.
pub const LAST_INCLUSION_YEAR: i32 = 2100;

const MAX_ITEMS: usize = 1024;
const MAX_COMMENT_BYTES: usize = 200;
const MAX_CRON_BYTES: usize = 1024;
/// 2^63 - 1: the largest step, and the largest duration in nanoseconds.
const MAX_I64: u128 = i64::MAX as u128;
const DAY: i64 = 86_400;
/// 0001-01-01T00:00:00Z and 9999-12-31T23:59:59Z.
const FIRST_SECOND: i64 = -62_135_596_800;
const LAST_SECOND: i64 = 253_402_300_799;

// ---------------------------------------------------------------- validation

fn fields(c: &RefCalendar) -> [(&Vec<RefRange>, i32, i32); 7] {
    [
        (&c.second, 0, 59),
        (&c.minute, 0, 59),
        (&c.hour, 0, 23),
        (&c.day_of_month, 1, 31),
        (&c.month, 1, 12),
        (&c.year, 2000, 2100),
        (&c.day_of_week, 0, 6),
    ]
}

/// Limits on counts are reported before faults in the contents. Cron strings
/// are taken in order, as if each were added to those before it.
pub fn validate(spec: &RefSpec) -> Result<(), RefError> {
    if spec.calendars.len() > MAX_ITEMS
        || spec.intervals.len() > MAX_ITEMS
        || spec.cron.len() > MAX_ITEMS
        || spec.excludes.len() > MAX_ITEMS
    {
        return Err(RefError::InputLimit);
    }
    let calendars = || spec.calendars.iter().chain(spec.excludes.iter());
    if calendars().any(|c| fields(c).iter().any(|f| f.0.len() > MAX_ITEMS)) {
        return Err(RefError::InputLimit);
    }
    for c in calendars() {
        if c.comment.len() > MAX_COMMENT_BYTES {
            return Err(RefError::Invalid);
        }
        for (ranges, min, max) in fields(c) {
            for r in ranges {
                let bad_start = r.start < min || r.start > max;
                let bad_end = r.end != 0 && (r.end < r.start || r.end > max);
                if bad_start || bad_end || r.step < 0 {
                    return Err(RefError::Invalid);
                }
            }
        }
    }
    for &(every, phase) in &spec.intervals {
        if every < 1 || phase < 0 || phase >= every {
            return Err(RefError::Invalid);
        }
    }
    // All the strings carry the same zone name, or none carries one.
    let mut agreed: Option<Option<String>> = None;
    for text in &spec.cron {
        let zone = cron_zone(&parse_cron(text)?);
        if agreed.as_ref().is_some_and(|z| *z != zone) {
            return Err(RefError::Invalid);
        }
        agreed = Some(zone);
    }
    Ok(())
}

/// The zone name that the cron strings of a valid spec agree on.
pub fn spec_zone_name(spec: &RefSpec) -> Option<String> {
    let first = spec.cron.first()?;
    cron_zone(&parse_cron(first).expect("valid spec"))
}

fn cron_zone(cron: &RefCron) -> Option<String> {
    match cron {
        RefCron::Fields { zone, .. } => zone.clone(),
        RefCron::Every { .. } => None,
    }
}

// ---------------------------------------------------------------- cron strings

/// Parse a cron string. An invalid part returns at once. An unsupported part
/// is only noted, so that an invalid part after it still decides the result.
pub fn parse_cron(text: &str) -> Result<RefCron, RefError> {
    if text.len() > MAX_CRON_BYTES {
        return Err(RefError::InputLimit);
    }
    let mut unsupported = false;

    // 1. Trim. `str::trim` uses the White_Space property.
    let mut text = text.trim();

    // 2. Zone prefix.
    let mut zone = None;
    if text.starts_with("TZ=") || text.starts_with("CRON_TZ=") {
        let (prefix, rest) = text.split_once(' ').ok_or(RefError::Invalid)?;
        let (_, name) = prefix.split_once('=').expect("prefix has =");
        unsupported |= name.is_empty();
        zone = Some(name.to_string());
        text = rest;
    }

    // 3. Comment.
    let (text, comment) = text.split_once('#').unwrap_or((text, ""));
    let (text, comment) = (text.trim(), comment.trim().to_string());

    // 4. Interval form, or 5 to 7, the field form.
    let cron = if text.starts_with("@every") {
        unsupported |= zone.is_some();
        parse_every(text, comment, &mut unsupported)?
    } else {
        parse_fields(text, zone, comment, &mut unsupported)?
    };
    if unsupported {
        return Err(RefError::Unsupported);
    }
    Ok(cron)
}

fn parse_fields(
    text: &str,
    zone: Option<String>,
    comment: String,
    unsupported: &mut bool,
) -> Result<RefCron, RefError> {
    let text = match text {
        "@yearly" | "@annually" => "0 0 1 1 *",
        "@monthly" => "0 0 1 * *",
        "@weekly" => "0 0 * * 0",
        "@daily" | "@midnight" => "0 0 * * *",
        "@hourly" => "0 * * * *",
        other => other,
    };
    let words: Vec<&str> = text.split_whitespace().collect();
    let [second, minute, hour, day_of_month, month, day_of_week, year] = match words[..] {
        [mi, h, dom, mo, dow] => ["0", mi, h, dom, mo, dow, "*"],
        [mi, h, dom, mo, dow, y] => ["0", mi, h, dom, mo, dow, y],
        [s, mi, h, dom, mo, dow, y] => [s, mi, h, dom, mo, dow, y],
        _ => return Err(RefError::Invalid),
    };
    if comment.len() > MAX_COMMENT_BYTES {
        return Err(RefError::Invalid);
    }
    let mut field = |text: &str, min: i32, max: i32, names: &Names| {
        parse_field(text, min, max, names, unsupported)
    };
    Ok(RefCron::Fields {
        second: field(second, 0, 59, &NO_NAMES)?,
        minute: field(minute, 0, 59, &NO_NAMES)?,
        hour: field(hour, 0, 23, &NO_NAMES)?,
        day_of_month: field(day_of_month, 1, 31, &NO_NAMES)?,
        month: field(month, 1, 12, &MONTHS)?,
        day_of_week: field(day_of_week, 0, 7, &WEEKDAYS)?
            .into_iter()
            .map(|day| if day == 7 { 0 } else { day })
            .collect(),
        year: match year {
            "*" => None,
            _ => Some(field(year, 2000, 2100, &NO_NAMES)?),
        },
        zone,
        comment,
    })
}

/// The names a field accepts.
struct Names {
    names: &'static [&'static str],
    /// The value of the first name. The rest follow in order.
    first: i32,
    /// The fewest letters that a prefix may have.
    shortest: usize,
}

const NO_NAMES: Names = Names {
    names: &[],
    first: 0,
    shortest: 0,
};
const MONTHS: Names = Names {
    names: &[
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ],
    first: 1,
    shortest: 3,
};
const WEEKDAYS: Names = Names {
    names: &[
        "sunday",
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
    ],
    first: 0,
    shortest: 2,
};

impl Names {
    fn find(&self, text: &str) -> Option<i32> {
        let text = text.to_ascii_lowercase();
        let at = self
            .names
            .iter()
            .position(|name| text.len() >= self.shortest && name.starts_with(&text))?;
        Some(self.first + at as i32)
    }
}

/// The union of the values that a field's items select.
fn parse_field(
    text: &str,
    min: i32,
    max: i32,
    names: &Names,
    unsupported: &mut bool,
) -> Result<BTreeSet<i32>, RefError> {
    let mut value = |text: &str| -> Result<i32, RefError> {
        let found = match number(text) {
            Some(n) => i32::try_from(n).map_err(|_| RefError::Invalid)?,
            None => match names.find(text) {
                Some(v) => v,
                None => {
                    // A name only for a reader that takes U+0130 for `i`.
                    let v = names.find(&text.replace('\u{130}', "i"));
                    *unsupported |= v.is_some();
                    v.ok_or(RefError::Invalid)?
                }
            },
        };
        if found < min || found > max {
            return Err(RefError::Invalid);
        }
        Ok(found)
    };

    let mut selected = BTreeSet::new();
    for item in text.split(',') {
        let (body, step) = match item.split('/').collect::<Vec<_>>()[..] {
            [body] => (body, None),
            [body, step] => match number(step) {
                Some(n) if (1..=MAX_I64).contains(&n) => (body, Some(n)),
                _ => return Err(RefError::Invalid),
            },
            _ => return Err(RefError::Invalid),
        };
        let (first, last) = match body.split('-').collect::<Vec<_>>()[..] {
            ["*"] => (min, max),
            [a] => {
                let a = value(a)?;
                (a, if step.is_some() { max } else { a })
            }
            [a, b] => (value(a)?, value(b)?),
            _ => return Err(RefError::Invalid),
        };
        if last < first {
            return Err(RefError::Invalid);
        }
        // The first value is within the field and a step is below 2^63.
        let mut v = first as u128;
        while v <= last as u128 {
            selected.insert(v as i32);
            v += step.unwrap_or(1);
        }
    }
    Ok(selected)
}

/// ASCII digits with an optional leading `+`. A number too large for `u128`
/// saturates, which is above every limit in the profile.
fn number(text: &str) -> Option<u128> {
    digits(text.strip_prefix('+').unwrap_or(text))
}

fn digits(text: &str) -> Option<u128> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    Some(text.bytes().fold(0u128, |n, b| {
        n.saturating_mul(10).saturating_add(u128::from(b - b'0'))
    }))
}

fn parse_every(text: &str, comment: String, unsupported: &mut bool) -> Result<RefCron, RefError> {
    let (word, rest) = text.split_once(' ').ok_or(RefError::Invalid)?;
    *unsupported |= word != "@every";
    let (every, phase) = rest.split_once('/').unwrap_or((rest, ""));
    let every = parse_duration(every)?;
    let phase = if phase.is_empty() {
        RefDuration::Nanoseconds(0)
    } else {
        parse_duration(phase)?
    };
    let (RefDuration::Nanoseconds(every), RefDuration::Nanoseconds(phase)) = (every, phase) else {
        // One value is unknown, so there is nothing to compare.
        return Err(RefError::Unsupported);
    };
    const SECOND: u128 = 1_000_000_000;
    if every < SECOND || phase >= every {
        return Err(RefError::Invalid);
    }
    let (every, phase) = (every / SECOND, phase / SECOND);
    Ok(RefCron::Every {
        every: every as i64,
        phase: (phase % every) as i64,
        comment,
    })
}

enum RefDuration {
    /// At most 2^63 - 1.
    Nanoseconds(u128),
    /// Some component has a decimal point. The value is not examined.
    Fractional,
}

fn parse_duration(text: &str) -> Result<RefDuration, RefError> {
    let negative = text.starts_with('-');
    let mut rest = text.strip_prefix(['+', '-']).unwrap_or(text);
    if rest == "0" {
        return Ok(RefDuration::Nanoseconds(0));
    }
    if rest.is_empty() {
        return Err(RefError::Invalid);
    }
    let starts_component = |c: char| c.is_ascii_digit() || c == '.';
    let mut total = 0u128;
    let mut fractional = false;
    while !rest.is_empty() {
        // The amount runs to the unit, and the unit to the next amount.
        let unit_at = rest.find(|c| !starts_component(c)).unwrap_or(rest.len());
        let (amount, tail) = rest.split_at(unit_at);
        let next_at = tail.find(starts_component).unwrap_or(tail.len());
        let (unit, tail) = tail.split_at(next_at);
        rest = tail;

        let nanoseconds: u128 = match unit {
            "ns" => 1,
            "us" | "\u{b5}s" | "\u{3bc}s" => 1_000,
            "ms" => 1_000_000,
            "s" => 1_000_000_000,
            "m" => 60 * 1_000_000_000,
            "h" => 3_600 * 1_000_000_000,
            "d" => 86_400 * 1_000_000_000,
            _ => return Err(RefError::Invalid),
        };
        match amount.split_once('.') {
            None => {
                let n = digits(amount).ok_or(RefError::Invalid)?;
                total = total.saturating_add(n.saturating_mul(nanoseconds));
            }
            // A digit on at least one side of the only point.
            Some((whole, part)) => {
                digits(&format!("{whole}{part}")).ok_or(RefError::Invalid)?;
                fractional = true;
            }
        }
    }
    if fractional {
        return Ok(RefDuration::Fractional);
    }
    if total > MAX_I64 || (negative && total != 0) {
        return Err(RefError::Invalid);
    }
    Ok(RefDuration::Nanoseconds(total))
}

/// Whether the civil label matches the fields of a cron string. The bounds of
/// a spec, 1970 and 2100, are not applied here. An `@every` string selects
/// instants rather than labels, so asking about one is a caller's mistake.
pub fn cron_matches_local(cron: &RefCron, label: i64) -> bool {
    Sets::of_cron(cron)
        .expect("an @every string has no labels")
        .matches(label)
}

// ---------------------------------------------------------------- calendars

/// The values a list of ranges selects.
fn values(ranges: &[RefRange]) -> BTreeSet<i32> {
    let mut out = BTreeSet::new();
    for r in ranges {
        let end = if r.end < r.start { r.start } else { r.end };
        let step = if r.step == 0 { 1 } else { r.step };
        let mut v = r.start;
        while v <= end {
            out.insert(v);
            match v.checked_add(step) {
                Some(next) => v = next,
                None => break,
            }
        }
    }
    out
}

struct Sets {
    second: BTreeSet<i32>,
    minute: BTreeSet<i32>,
    hour: BTreeSet<i32>,
    day_of_month: BTreeSet<i32>,
    month: BTreeSet<i32>,
    /// None selects every year.
    year: Option<BTreeSet<i32>>,
    day_of_week: BTreeSet<i32>,
}

impl Sets {
    fn new(c: &RefCalendar) -> Sets {
        Sets {
            second: values(&c.second),
            minute: values(&c.minute),
            hour: values(&c.hour),
            day_of_month: values(&c.day_of_month),
            month: values(&c.month),
            year: (!c.year.is_empty()).then(|| values(&c.year)),
            day_of_week: values(&c.day_of_week),
        }
    }

    /// None for an `@every` string.
    fn of_cron(cron: &RefCron) -> Option<Sets> {
        match cron.clone() {
            RefCron::Every { .. } => None,
            RefCron::Fields {
                second,
                minute,
                hour,
                day_of_month,
                month,
                day_of_week,
                year,
                ..
            } => Some(Sets {
                second,
                minute,
                hour,
                day_of_month,
                month,
                year,
                day_of_week,
            }),
        }
    }

    fn date_matches(&self, d: NaiveDate) -> bool {
        self.year.as_ref().is_none_or(|y| y.contains(&d.year()))
            && self.month.contains(&(d.month() as i32))
            && self.day_of_month.contains(&(d.day() as i32))
            && self
                .day_of_week
                .contains(&(d.weekday().num_days_from_sunday() as i32))
    }

    fn matches(&self, label: i64) -> bool {
        let t = civil(label);
        self.date_matches(t.date())
            && self.hour.contains(&(t.hour() as i32))
            && self.minute.contains(&(t.minute() as i32))
            && self.second.contains(&(t.second() as i32))
    }

    /// As `matches`, with the year cap that applies to inclusions.
    fn includes(&self, label: i64) -> bool {
        civil(label).year() <= LAST_INCLUSION_YEAR && self.matches(label)
    }
}

fn civil(label: i64) -> chrono::NaiveDateTime {
    chrono::DateTime::from_timestamp(label, 0)
        .expect("label in chrono's range")
        .naive_utc()
}

/// Whether the civil label matches the calendar's seven fields. This is the
/// calendar as an exclusion reads it: the year cap on inclusions is not
/// applied here.
pub fn calendar_matches_local(cal: &RefCalendar, label: i64) -> bool {
    Sets::new(cal).matches(label)
}

// ---------------------------------------------------------------- zones

#[derive(Clone, Copy, Debug)]
struct Seg {
    start: i64,
    end: i64,
    off: i64,
}

fn jiff_zone(name: &str) -> TimeZone {
    let (canon, data) = jiff_tzdb::get(name).expect("zone");
    TimeZone::tzif(canon, data).expect("tzif")
}

/// Piecewise-constant UTC offsets read from jiff over a bounded window.
pub struct RefZone {
    segs: Vec<Seg>,
}

impl RefZone {
    /// Covers at least `[lo, hi)` plus a margin. None is UTC.
    pub fn load(name: Option<&str>, lo: i64, hi: i64) -> RefZone {
        let Some(name) = name else {
            return RefZone {
                segs: vec![Seg {
                    start: i64::MIN / 4,
                    end: i64::MAX / 4,
                    off: 0,
                }],
            };
        };
        let tz = jiff_zone(name);
        let margin = 10 * DAY;
        let start = lo - margin;
        let stop = hi + margin;
        let ts = |s: i64| Timestamp::from_second(s).unwrap();
        let mut segs: Vec<Seg> = Vec::new();
        let mut cur = i64::from(tz.to_offset(ts(start)).seconds());
        let mut seg_start = i64::MIN / 4;
        for tr in tz.following(ts(start)) {
            let at = tr.timestamp().as_second();
            if at >= stop {
                break;
            }
            let off = i64::from(tr.offset().seconds());
            if off == cur {
                continue;
            }
            segs.push(Seg {
                start: seg_start,
                end: at,
                off: cur,
            });
            seg_start = at;
            cur = off;
        }
        segs.push(Seg {
            start: seg_start,
            end: i64::MAX / 4,
            off: cur,
        });
        RefZone { segs }
    }

    /// Offsets in force somewhere in `[lo, hi)`.
    fn offsets(&self, lo: i64, hi: i64) -> BTreeSet<i64> {
        self.segs
            .iter()
            .filter(|s| s.end > lo && s.start < hi)
            .map(|s| s.off)
            .collect()
    }

    /// `(instant, offset before, offset after)` of each change in `[lo, hi)`.
    pub fn transitions(&self, lo: i64, hi: i64) -> Vec<(i64, i64, i64)> {
        self.segs
            .windows(2)
            .filter(|w| w[0].end >= lo && w[0].end < hi)
            .map(|w| (w[0].end, w[0].off, w[1].off))
            .collect()
    }

    /// The instants that a label stands for under a policy.
    fn instants(&self, label: i64, (gap, overlap): (RefGap, RefOverlap)) -> Vec<i64> {
        // Every instant whose wall clock shows the label.
        let mut shown: Vec<i64> = self
            .segs
            .iter()
            .filter(|s| label - s.off >= s.start && label - s.off < s.end)
            .map(|s| label - s.off)
            .collect();
        shown.sort_unstable();
        match shown[..] {
            [only] => vec![only],
            [first, second] => match overlap {
                RefOverlap::Earlier => vec![first],
                RefOverlap::Later => vec![second],
                RefOverlap::Both => vec![first, second],
                RefOverlap::Skip | RefOverlap::Error => vec![],
            },
            [] => {
                for w in self.segs.windows(2) {
                    let (t, before, after) = (w[0].end, w[0].off, w[1].off);
                    if after > before && label >= t + before && label < t + after {
                        return match gap {
                            RefGap::Skip | RefGap::Error => vec![],
                            RefGap::ShiftForward => vec![label - before],
                            RefGap::ShiftBackward => vec![label - after],
                            RefGap::Transition => vec![t],
                        };
                    }
                }
                panic!("label {label} is in no segment and no gap")
            }
            _ => panic!("label {label} is shown more than twice"),
        }
    }

    /// The two projections of a label that a policy rejects, and its fault.
    fn rejected(&self, label: i64, (gap, overlap): (RefGap, RefOverlap)) -> Option<Rejected> {
        let twice = self.instants(label, (RefGap::Skip, RefOverlap::Both));
        if let ([early, late], RefOverlap::Error) = (&twice[..], overlap) {
            return Some(Rejected {
                early: *early,
                late: *late,
                fault: RefFault::RepeatedTime,
            });
        }
        let shifted = |gap| self.instants(label, (gap, RefOverlap::Both))[0];
        (twice.is_empty() && gap == RefGap::Error).then(|| Rejected {
            early: shifted(RefGap::ShiftBackward),
            late: shifted(RefGap::ShiftForward),
            fault: RefFault::MissingTime,
        })
    }

    /// Whether some label accepted by `accepts` stands for `t` under `policy`.
    fn has_instant(
        &self,
        t: i64,
        policy: (RefGap, RefOverlap),
        accepts: impl Fn(i64) -> bool,
    ) -> bool {
        let stands_for_t = |l: i64| accepts(l) && self.instants(l, policy).contains(&t);
        // A label that is shown, or shifted out of a gap, differs from its
        // instant by one of the nearby offsets.
        if self
            .offsets(t - 3 * DAY, t + 3 * DAY)
            .iter()
            .any(|off| stands_for_t(t + off))
        {
            return true;
        }
        // Under Transition every label of a gap stands for the change itself.
        policy.0 == RefGap::Transition
            && self
                .transitions(t, t + 1)
                .iter()
                .any(|&(_, before, after)| (t + before..t + after).any(stands_for_t))
    }
}

// ---------------------------------------------------------------- membership

fn bounds(spec: &RefSpec) -> (i64, i64) {
    let lower = spec.start.unwrap_or(0);
    let upper = spec.end.map_or(LAST_INSTANT, |e| e.min(LAST_INSTANT));
    (lower, upper)
}

/// Every inclusion of a valid spec: its calendars with its field-form cron
/// strings, and its intervals with its `@every` strings.
fn inclusions(spec: &RefSpec) -> (Vec<Sets>, Vec<(i64, i64)>) {
    let mut calendars: Vec<Sets> = spec.calendars.iter().map(Sets::new).collect();
    let mut intervals = spec.intervals.clone();
    for text in &spec.cron {
        let cron = parse_cron(text).expect("valid spec");
        if let RefCron::Every { every, phase, .. } = cron {
            intervals.push((every, phase));
        } else {
            calendars.extend(Sets::of_cron(&cron));
        }
    }
    (calendars, intervals)
}

fn on_interval(t: i64, (every, phase): (i64, i64)) -> bool {
    (i128::from(t) - i128::from(phase)).rem_euclid(i128::from(every)) == 0
}

/// A spec prepared for many membership tests at instants near `near`.
pub struct Member<'a> {
    spec: &'a RefSpec,
    policy: (RefGap, RefOverlap),
    tz: Option<TimeZone>,
    table: RefZone,
    calendars: Vec<Sets>,
    intervals: Vec<(i64, i64)>,
    excludes: Vec<Sets>,
}

impl<'a> Member<'a> {
    pub fn new(
        spec: &'a RefSpec,
        zone: Option<&str>,
        policy: Option<(RefGap, RefOverlap)>,
        near: Range<i64>,
    ) -> Member<'a> {
        let (calendars, intervals) = inclusions(spec);
        Member {
            spec,
            policy: policy.unwrap_or(DEFAULT_POLICY),
            tz: zone.map(jiff_zone),
            table: RefZone::load(zone, near.start, near.end),
            calendars,
            intervals,
            excludes: spec.excludes.iter().map(Sets::new).collect(),
        }
    }

    pub fn contains(&self, t: i64) -> bool {
        let (lower, upper) = bounds(self.spec);
        if t < lower || t > upper {
            return false;
        }
        let interval = self.intervals.iter().any(|&i| on_interval(t, i));
        if self.policy == DEFAULT_POLICY {
            // Read the wall clock at t and test the fields.
            let offset = self.tz.as_ref().map_or(0, |tz| {
                i64::from(tz.to_offset(Timestamp::from_second(t).unwrap()).seconds())
            });
            let wall = t + offset;
            (interval || self.calendars.iter().any(|c| c.includes(wall)))
                && !self.excludes.iter().any(|c| c.matches(wall))
        } else {
            let calendar = || {
                self.calendars
                    .iter()
                    .any(|c| self.table.has_instant(t, self.policy, |l| c.includes(l)))
            };
            (interval || calendar()) && !self.excluded(t)
        }
    }

    /// Whether `t` is among the instants of some exclusion's labels.
    fn excluded(&self, t: i64) -> bool {
        self.excludes
            .iter()
            .any(|c| self.table.has_instant(t, self.policy, |l| c.matches(l)))
    }
}

pub fn is_occurrence(
    spec: &RefSpec,
    zone: Option<&str>,
    policy: Option<(RefGap, RefOverlap)>,
    t: i64,
) -> bool {
    let (lower, upper) = bounds(spec);
    // Checked first so that no zone is loaded for a far-off instant.
    t >= lower && t <= upper && Member::new(spec, zone, policy, t..t + 1).contains(t)
}

// ---------------------------------------------------------------- enumeration

/// Every occurrence in the half-open window, ascending, without duplicates.
pub fn occurrences(
    spec: &RefSpec,
    zone: Option<&str>,
    policy: Option<(RefGap, RefOverlap)>,
    window: Range<i64>,
) -> Vec<i64> {
    let (lower, upper) = bounds(spec);
    let lo = window.start.max(lower);
    let hi = window.end.min(upper.saturating_add(1));
    if lo >= hi {
        return Vec::new();
    }
    let mut out = BTreeSet::new();
    let (calendars, intervals) = inclusions(spec);

    for &(every, phase) in &intervals {
        let (every, phase) = (i128::from(every), i128::from(phase));
        let first = (i128::from(lo) - phase + every - 1).div_euclid(every);
        let mut t = first * every + phase;
        while t < i128::from(hi) {
            out.insert(t as i64);
            t += every;
        }
    }

    // A spec of intervals alone needs no zone, and may reach any time.
    if calendars.is_empty() && spec.excludes.is_empty() {
        return out.into_iter().collect();
    }
    let member = Member::new(spec, zone, policy, lo..hi);

    for sets in &member.calendars {
        for label in labels(&member.table, sets, lo..hi, true) {
            let instants = member.table.instants(label, member.policy);
            out.extend(instants.into_iter().filter(|t| (lo..hi).contains(t)));
        }
    }

    out.into_iter().filter(|&t| !member.excluded(t)).collect()
}

/// Every label of a calendar that can have an instant in `lo..hi`, and some others. The
/// year cap applies to an inclusion.
fn labels(
    table: &RefZone,
    sets: &Sets,
    Range { start: lo, end: hi }: Range<i64>,
    included: bool,
) -> Vec<i64> {
    let pad = 3 * DAY;
    let offsets = table.offsets(lo - pad, hi + pad);
    let first_label = lo + offsets.first().unwrap() - pad;
    let end_label = hi + offsets.last().unwrap() + pad;
    let mut out = Vec::new();
    for day in first_label.div_euclid(DAY)..=end_label.div_euclid(DAY) {
        let date = civil(day * DAY).date();
        if included && date.year() > LAST_INCLUSION_YEAR || !sets.date_matches(date) {
            continue;
        }
        for &h in &sets.hour {
            for &m in &sets.minute {
                for &s in &sets.second {
                    let label = day * DAY + i64::from(h * 3600 + m * 60 + s);
                    if label >= first_label && label < end_label {
                        out.push(label);
                    }
                }
            }
        }
    }
    out
}

// ---------------------------------------------------------------- queries that can fail

/// A label that an error policy rejects, and its two projections.
#[derive(Clone, Copy, Debug)]
struct Rejected {
    early: i64,
    late: i64,
    fault: RefFault,
}

/// One calendar, interval, cron string or exclusion, near a window.
#[derive(Debug, Default)]
struct Own {
    starts: BTreeSet<i64>,
    rejected: Vec<Rejected>,
}

impl Own {
    /// "A query fails when such a label could resolve inside the queried window", from
    /// `from` up to but not including `stop`.
    fn met(&self, from: i64, stop: i64) -> impl Iterator<Item = &Rejected> {
        let reaches = move |label: &&Rejected| label.early < stop && label.late >= from;
        self.rejected.iter().filter(reaches)
    }

    /// The fault of a member that is asked alone.
    fn fault(&self, from: i64, stop: i64) -> Option<RefFault> {
        earliest(self.met(from, stop))
    }

    fn first(&self, from: i64, to: i64) -> Option<i64> {
        self.starts.range(from..to.max(from)).next().copied()
    }
}

/// "The one with the earliest first projection gives the fault, whatever its kind."
fn earliest<'a>(labels: impl Iterator<Item = &'a Rejected>) -> Option<RefFault> {
    let first = labels.min_by_key(|label| (label.early, label.fault));
    first.map(|label| label.fault)
}

/// Starts, and the cursor of the next page if there is one.
pub type RefPage = (Vec<i64>, Option<i64>);

/// A valid spec, for queries about one stretch of time. "The rules are those of a set,
/// with the calendars, intervals and cron strings as the included members and the
/// exclusion calendars as the excluded ones."
#[derive(Debug)]
pub struct Queries {
    included: Vec<Own>,
    excluded: Vec<Own>,
    /// What was read, within the bounds of the spec. That is a reading: the profile does
    /// not say it for a rejected label. One whose every projection is outside the bounds
    /// cannot become a start of the spec, so it does not count.
    lo: i64,
    hi: i64,
}

impl Queries {
    /// For queries whose window, with the length before it, lies in `near`.
    pub fn new(
        spec: &RefSpec,
        zone: Option<&str>,
        policy: Option<(RefGap, RefOverlap)>,
        near: Range<i64>,
    ) -> Queries {
        let (lower, upper) = bounds(spec);
        let lo = near.start.max(lower);
        let hi = near.end.min(upper + 1).max(lo);
        let policy = policy.unwrap_or(DEFAULT_POLICY);
        let table = RefZone::load(zone, lo, hi);
        let (calendars, intervals) = inclusions(spec);
        let calendar = |sets: &Sets, included| {
            let mut own = Own::default();
            for label in labels(&table, sets, lo..hi, included) {
                let instants = table.instants(label, policy);
                own.starts
                    .extend(instants.iter().filter(|t| (lo..hi).contains(t)));
                own.rejected.extend(table.rejected(label, policy));
            }
            own
        };
        let mut included: Vec<Own> = calendars.iter().map(|c| calendar(c, true)).collect();
        for (every, phase) in intervals {
            let alone = RefSpec {
                intervals: vec![(every, phase)],
                start: spec.start,
                ..RefSpec::default()
            };
            included.push(Own {
                starts: occurrences(&alone, None, None, lo..hi)
                    .into_iter()
                    .collect(),
                rejected: vec![],
            });
        }
        let excludes = spec.excludes.iter().map(Sets::new);
        Queries {
            included,
            excluded: excludes.map(|c| calendar(&c, false)).collect(),
            lo,
            hi,
        }
    }

    /// "An exclusion calendar is asked alone, so it fails at a start of the spec that is
    /// the first projection of its rejected label. [...] If another exclusion calendar has
    /// the start, it is excluded all the same."
    fn excludes(&self, t: i64) -> Result<bool, RefFault> {
        let mut faults = BTreeSet::new();
        let mut has = false;
        for own in &self.excluded {
            let start = own.starts.contains(&t);
            match own.fault(t, if start { t } else { t + 1 }) {
                Some(fault) => _ = faults.insert(fault),
                None => has |= start,
            }
        }
        match faults.first() {
            Some(&fault) if !has => Err(fault),
            _ => Ok(has),
        }
    }

    /// "`matches` at a start of one calendar does not fail for a rejected label of another
    /// included calendar whose first projection is that start."
    pub fn matches(&self, t: i64) -> Result<bool, RefFault> {
        if !(self.lo..self.hi).contains(&t) {
            return Ok(false);
        }
        let start = self.included.iter().any(|own| own.starts.contains(&t));
        let stop = if start { t } else { t + 1 };
        // "The order of a set decides between faults at one instant."
        let faults = self.included.iter().filter_map(|own| own.fault(t, stop));
        match faults.min() {
            Some(fault) => Err(fault),
            None => Ok(start && !self.excludes(t)?),
        }
    }

    /// One search: the least of the first starts of the included members, each read up to
    /// its own.
    fn search(&self, from: i64, to: i64) -> Result<Option<i64>, RefFault> {
        let own = || self.included.iter().map(|own| (own, own.first(from, to)));
        let faults = own().filter_map(|(own, start)| own.fault(from, start.unwrap_or(to)));
        match faults.min() {
            Some(fault) => Err(fault),
            None => Ok(own().filter_map(|(_, start)| start).min()),
        }
    }

    /// The starts of `from..to` in pages, as `between` and, after the start `after`,
    /// `resume` give them. Each search "asks every included member for its first start",
    /// and so "can read a calendar beyond the start that they return or their lookahead".
    /// "A spec is still one plan with one length, not a set", so without a lookahead the
    /// labels count up to the end of the window, as in `overlapping`: after a start in the
    /// last second, "a rejected label whose first projection is that start then fails a
    /// plan".
    pub fn between(
        &self,
        window: Range<i64>,
        after: Option<i64>,
        items: usize,
    ) -> Result<RefPage, RefFault> {
        let to = window.end.min(self.hi);
        let mut from = after.map_or(window.start, |after| after + 1).max(self.lo);
        let mut found = Vec::new();
        // "A query from a lower bound at or after the end of its window searches nothing and
        // fails on nothing."
        if from >= to {
            return Ok((found, None));
        }
        // After a start in the last second this is `search(to, to)`. It finds no start, and
        // fails for a label that projects first before `to` and last at or after it.
        while let Some(start) = self.search(from, to)? {
            if !self.excludes(start)? {
                if found.len() == items {
                    let more = found.last().copied();
                    return Ok((found, more));
                }
                found.push(start);
            }
            from = start + 1;
        }
        Ok((found, None))
    }

    /// The overlap query, for a length of `length` seconds. "A spec is still one plan with
    /// one length, not a set", so a label counts by the starts of the whole spec.
    pub fn overlapping(
        &self,
        window: Range<i64>,
        length: i64,
        after: Option<i64>,
        items: usize,
    ) -> Result<RefPage, RefFault> {
        let to = window.end.min(self.hi);
        // min(ceil(a), floor(a) - N + 1), without days.
        let from = window.start.min(window.start - length + 1);
        let from = from.max(after.map_or(FIRST_SECOND, |after| after + 1));
        let from = from.max(self.lo);
        let mut found = Vec::new();
        if from >= to {
            return Ok((found, None));
        }
        let fails = |stop: i64| {
            let labels = self.included.iter().flat_map(|own| own.met(from, stop));
            earliest(labels).map_or(Ok(()), Err)
        };
        let starts = self
            .included
            .iter()
            .flat_map(|own| own.starts.range(from..to));
        for start in starts.copied().collect::<BTreeSet<i64>>() {
            fails(start)?;
            if self.excludes(start)? {
                continue;
            }
            if found.len() == items {
                let more = found.last().copied();
                return Ok((found, more));
            }
            if start + length > LAST_SECOND {
                return Err(RefFault::OutOfRange);
            }
            found.push(start);
        }
        // Without a lookahead the search goes to the end of the window.
        fails(to)?;
        Ok((found, None))
    }
}

/// `next`: the first start after `t`, or None. It reads further until each included
/// member has a start. "If `next` returns no start, its cutoff is the end of the bounds,
/// also after an excluded start in their last second."
pub fn next(
    spec: &RefSpec,
    zone: Option<&str>,
    policy: Option<(RefGap, RefOverlap)>,
    t: i64,
) -> Result<Option<i64>, RefFault> {
    let (lower, upper) = bounds(spec);
    let mut from = (t + 1).max(lower);
    let mut span = 40 * DAY;
    // "A query from a lower bound at or after the end of its window searches nothing and
    // fails on nothing."
    if from > upper {
        return Ok(None);
    }
    loop {
        // After an excluded start in the last second `from` and `to` are both the end of the
        // bounds. The search finds no start, and fails for a label that projects first
        // before that end and last at or after it.
        let to = from.saturating_add(span).min(upper + 1);
        let queries = Queries::new(spec, zone, policy, from..to);
        let known = |own: &Own| own.first(from, to).is_some() || own.fault(from, to).is_some();
        if to <= upper && !queries.included.iter().all(known) {
            span *= 4;
            continue;
        }
        match queries.search(from, to)? {
            Some(start) if queries.excludes(start)? => from = start + 1,
            found => return Ok(found),
        }
    }
}
