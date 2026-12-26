//! Independent reference model of event ends and of the overlap query.
//!
//! Written from the documents alone, chiefly "Event ends and durations" and "UTC
//! values on a zoned start" in `docs/rfc5545.md` and "Occurrences that overlap a
//! window" in `docs/engine.md`. It is simple rather than fast and never calls Occura.
//! Zone data comes from `tzif_model.rs`, which decodes the bundled TZif bytes.
//! The labels of a rule come from `enumeration.rs`, and `projection.rs` turns
//! a label into instants.
//!
//! An instant is a count of Unix seconds. A label is one too: the seconds from
//! 1970-01-01T00:00:00 on a wall clock. Neither is limited to the supported
//! years, so an end beyond them is an ordinary number here and becomes
//! `OutOfRange` only where it is reported.
//!
//! DATE clock selectors, the empty schedule and rejected labels follow the
//! sections that define them: "Supported input" and "When a DST error affects a
//! query" in `docs/engine.md`, "What does the fragment parser accept?" and
//! "RECUR reader audit" in `docs/rfc5545.md`.
//!
//! `read` takes unfolded lines with the parameters TZID and VALUE. It knows
//! the faults that the profile gives for DTEND, DURATION and periods and their
//! order. A fault that other sections define is `NotModelled` unless it is named below.
//! Elapsed sub-daily rules, cron and Temporal are not read. Their starts, from
//! another model, go into `Plan::from_starts`.
//!
//! A set is asked as "When a member of a set fails" says: one step after the other,
//! each with one question for several members. Its answer never depends on the order
//! of the members. For `Answer::FailsWithOneOf`, which only a series in a set can
//! cause, a comparison must accept any of the faults and no page.
//!
//! Work is not counted, so "The budget of a step" is not modelled. A `BudgetExceeded`
//! comes only from a member that a caller supplies.

#[allow(dead_code)]
#[path = "enumeration.rs"]
mod enumeration;
#[allow(dead_code)]
#[path = "projection.rs"]
mod projection;
#[allow(dead_code)]
#[path = "tzif_model.rs"]
mod tzif_model;

use enumeration::{Frequency, Rule};
pub use projection::{Fold, Gap};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::ops::Range;
use std::rc::Rc;

pub const DAY: i64 = 86_400;
/// 0001-01-01T00:00:00 and 9999-12-31T23:59:59, as instants and as labels.
pub const FIRST: i64 = -62_135_596_800;
pub const LAST: i64 = 253_402_300_799;
/// "Limits of a length".
pub const LONGEST: i64 = LAST - FIRST;
pub const MOST_ITEMS: usize = 65_536;
const NANOS: i128 = 1_000_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fault {
    Invalid,
    /// `Unsupported(Reason::MixedTimeBases)`.
    MixedTimeBases,
    /// `Unsupported(Reason::Parameter)`.
    Parameter,
    /// `Unsupported(Reason::ValueType)`.
    ValueType,
    /// `Unsupported(Reason::LeapSecond)`.
    LeapSecond,
    Unsynchronized,
    MissingTime,
    RepeatedTime,
    OutOfRange,
    InputLimit,
    /// `Invalid(Reason::Cursor)`.
    Cursor,
    /// `Invalid(Reason::RangeOrPageSize)`.
    RangeOrPageSize,
    BudgetExceeded,
    /// Any other fault, by the status code and the reason code of `docs/host.md`.
    Coded(u16, u16),
    /// The input is outside this model, whatever its meaning.
    NotModelled,
}

impl Fault {
    /// The status code and the reason code in `docs/host.md`. The reason of `Invalid`
    /// is not known here.
    fn codes(self) -> (u16, u16) {
        match self {
            Fault::Invalid => (3, 0),
            Fault::Cursor => (3, 100),
            Fault::RangeOrPageSize => (3, 106),
            Fault::LeapSecond => (4, 114),
            Fault::Parameter => (4, 124),
            Fault::ValueType => (4, 128),
            Fault::MixedTimeBases => (4, 130),
            Fault::OutOfRange => (6, 0),
            Fault::InputLimit => (7, 0),
            Fault::BudgetExceeded => (8, 0),
            Fault::Unsynchronized => (9, 0),
            Fault::MissingTime => (10, 0),
            Fault::RepeatedTime => (11, 0),
            Fault::Coded(status, reason) => (status, reason),
            Fault::NotModelled => (u16::MAX, 0),
        }
    }

    /// "The fault reported is the first of `BudgetExceeded`, `MissingTime`,
    /// `RepeatedTime`, `OutOfRange`. Any other fault comes after these, by its status
    /// code, and two with one status by the reason code."
    fn rank(self) -> (usize, u16, u16) {
        let (status, reason) = self.codes();
        let first = [8, 10, 11, 6];
        let place = first.iter().position(|&own| own == status);
        (place.unwrap_or(first.len()), status, reason)
    }
}

/// `Error::MissingZone`, by its status code in `docs/host.md`.
pub const MISSING_ZONE: Fault = Fault::Coded(5, 0);

// ---------------------------------------------------------------- zones

#[derive(Clone, Copy, Debug)]
pub struct Policy {
    pub gap: Gap,
    pub fold: Fold,
}

pub const PRE_TRANSITION: Policy = Policy {
    gap: Gap::Forward,
    fold: Fold::Earlier,
};
pub const LITERAL_CLOCK: Policy = Policy {
    gap: Gap::Skip,
    fold: Fold::Both,
};

#[derive(Clone, Debug)]
pub struct Zone {
    pub name: String,
    initial: i64,
    /// Instant and the offset from it on. Only changes inside the domain.
    changes: Vec<(i64, i64)>,
}

impl Zone {
    pub fn utc() -> Zone {
        Zone::table("UTC", 0, &[])
    }

    /// A made-up zone. Changes are in order and at least 48 hours apart.
    pub fn table(name: &str, initial: i64, changes: &[(i64, i64)]) -> Zone {
        Zone {
            name: name.into(),
            initial,
            changes: changes.to_vec(),
        }
    }

    pub fn load(name: &str) -> Zone {
        let (_, bytes) = jiff_tzdb::get(name).expect("bundled zone");
        let data = tzif_model::decode(bytes).expect("bundled data");
        let initial = i64::from(data.kind(FIRST).offset);
        let mut changes = Vec::new();
        let mut offset = initial;
        for change in data.changes(FIRST + 1, LAST + 1) {
            let next = i64::from(change.kind.offset);
            if next != offset {
                changes.push((change.at, next));
                offset = next;
            }
        }
        Zone::table(name, initial, &changes)
    }

    /// Changes of the offset: the instant, the offset before and the one after.
    pub fn changes(&self) -> Vec<(i64, i64, i64)> {
        let mut before = self.initial;
        let mut out = Vec::new();
        for &(at, after) in &self.changes {
            out.push((at, before, after));
            before = after;
        }
        out
    }

    pub fn offset(&self, instant: i64) -> i64 {
        let known = self.changes.partition_point(|c| c.0 <= instant);
        known
            .checked_sub(1)
            .map_or(self.initial, |i| self.changes[i].1)
    }

    /// V when a length has days: the largest minus the smallest offset.
    pub fn spread(&self) -> i64 {
        let all = || self.changes.iter().map(|c| c.1).chain([self.initial]);
        all().max().unwrap() - all().min().unwrap()
    }

    /// The part of the zone that can show a label. Offsets are below a day.
    fn clock(&self, label: i64, policy: Policy) -> projection::Clock {
        let (from, to) = (label - 4 * DAY, label + 4 * DAY);
        let near = |t: i64| self.changes.partition_point(|c| c.0 <= t);
        projection::Clock {
            initial: self.offset(from),
            changes: self.changes[near(from)..near(to)].to_vec(),
            gap: policy.gap,
            fold: policy.fold,
        }
    }

    /// Every instant that a policy selects for a written label.
    pub fn resolve(&self, label: i64, policy: Policy) -> Result<Vec<i64>, Fault> {
        self.clock(label, policy)
            .resolve(label)
            .map_err(|problem| match problem {
                projection::Problem::Missing => Fault::MissingTime,
                projection::Problem::Repeated => Fault::RepeatedTime,
                projection::Problem::Incomplete => unreachable!("only expand returns it"),
            })
    }

    /// R of the profile: one label, exactly one instant.
    pub fn one(&self, label: i64, policy: Policy) -> i64 {
        // "A label outside them is resolved with the offset at the first or the
        // last supported instant."
        if label < FIRST {
            return label - self.offset(FIRST);
        }
        if label > LAST {
            return label - self.offset(LAST);
        }
        let single = Policy {
            gap: match policy.gap {
                Gap::Skip | Gap::Reject => Gap::Forward,
                shift => shift,
            },
            fold: match policy.fold {
                Fold::Skip | Fold::Both | Fold::Reject => Fold::Earlier,
                branch => branch,
            },
        };
        self.resolve(label, single).expect("no error policy")[0]
    }
}

// ---------------------------------------------------------------- lengths

/// "The length of a plan": days first, then elapsed seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Length {
    pub days: i64,
    pub seconds: i64,
}

impl Length {
    pub const fn new(days: i64, seconds: i64) -> Length {
        Length { days, seconds }
    }

    /// N of the search bound.
    pub fn nominal(self) -> i64 {
        DAY * self.days + self.seconds
    }
}

/// The value of a DURATION line, and whether it has hours, minutes or seconds and is not
/// zero. "A zero duration is accepted in every form", also on a DATE start.
pub fn duration(text: &str) -> Result<(Length, bool), Fault> {
    let text = text.to_ascii_uppercase();
    let negative = text.starts_with('-');
    let body = text.strip_prefix(['+', '-']).unwrap_or(&text);
    let body = body.strip_prefix('P').ok_or(Fault::Invalid)?;
    let (date, time) = match body.split_once('T') {
        // "A `T` after the days with nothing after it is read as if it were not there."
        Some((date, "")) if date.ends_with('D') => (date, None),
        Some((date, time)) => (date, Some(time)),
        None => (body, None),
    };
    // "1*DIGIT" before each unit. Large enough to exceed the limit is enough.
    let parts = |mut text: &str| -> Result<(String, Vec<i64>), Fault> {
        let (mut units, mut amounts) = (String::new(), Vec::new());
        while !text.is_empty() {
            let end = text.find(|c: char| !c.is_ascii_digit());
            let end = end.filter(|&end| end > 0).ok_or(Fault::Invalid)?;
            amounts.push(text[..end].bytes().fold(0i64, |n, digit| {
                (n * 10 + i64::from(digit - b'0')).min(LONGEST + 1)
            }));
            let unit = text[end..].chars().next().unwrap();
            units.push(unit);
            text = &text[end + unit.len_utf8()..];
        }
        Ok((units, amounts))
    };
    let (date_units, date) = parts(date)?;
    let days = match (date_units.as_str(), &date[..], time) {
        ("W", [weeks], None) => 7 * weeks,
        ("D", [days], _) => *days,
        ("", [], Some(_)) => 0,
        _ => return Err(Fault::Invalid),
    };
    let mut seconds = 0;
    if let Some(time) = time {
        let (units, amounts) = parts(time)?;
        // Hours, minutes and seconds in order, without skipping minutes.
        if !["H", "HM", "HMS", "M", "MS", "S"].contains(&units.as_str()) {
            return Err(Fault::Invalid);
        }
        for (unit, amount) in units.chars().zip(amounts) {
            seconds += amount
                * match unit {
                    'H' => 3600,
                    'M' => 60,
                    _ => 1,
                };
        }
    }
    if negative {
        return Err(Fault::Invalid);
    }
    // Neither product overflows, and one past the limit stays past it.
    let length = Length::new(days.min(LONGEST), seconds);
    Ok((length, time.is_some() && length != Length::default()))
}

fn within_limit(length: Length) -> Result<Length, Fault> {
    if length.nominal() > LONGEST {
        return Err(Fault::OutOfRange);
    }
    Ok(length)
}

// ---------------------------------------------------------------- fragments

#[derive(Clone, Debug, PartialEq, Eq)]
enum Basis {
    Utc,
    Zoned(String),
    Floating,
    Date,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
enum End {
    At(i64),
    After(Length),
}

/// One value of RDATE or EXDATE. `utc` is true for a value in UTC, whatever the
/// basis of the start. Only an RDATE has an end, if the value is a period.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
struct Dated {
    label: i64,
    utc: bool,
    end: Option<End>,
}

#[derive(Clone, Copy, Debug)]
enum Bound {
    None,
    Count(usize),
    Until(i64),
}

/// A fragment that passed every check that needs no zone.
#[derive(Debug)]
pub struct Fragment {
    basis: Basis,
    /// None for the empty schedule.
    start: Option<i64>,
    end: Option<End>,
    /// The basis of DTEND. That of the start if there is none.
    end_basis: Basis,
    rule: Option<(Rule, Bound)>,
    additions: Vec<Dated>,
    exclusions: Vec<Dated>,
}

fn civil(label: i64) -> chrono::NaiveDateTime {
    chrono::DateTime::from_timestamp(label, 0)
        .expect("a label near the supported years")
        .naive_utc()
}

/// A label, and whether it ends in Z. DATE values have no time. "After lexical
/// recognition, second 60 yields Unsupported even if another field is out of range."
fn label(text: &str, date: bool) -> Result<(i64, bool), Fault> {
    let utc = !date && text.ends_with(['Z', 'z']);
    let body = if utc { &text[..text.len() - 1] } else { text };
    let whole = if date {
        format!("{body}T000000")
    } else {
        body.to_ascii_uppercase()
    };
    let digits = |s: &[u8]| s.iter().all(|b| b.is_ascii_digit());
    let bytes = whole.as_bytes();
    if bytes.len() != 15 || !digits(&bytes[..8]) || bytes[8] != b'T' || !digits(&bytes[9..]) {
        return Err(Fault::Invalid);
    }
    if whole.ends_with("60") {
        return Err(Fault::LeapSecond);
    }
    let parsed = chrono::NaiveDateTime::parse_from_str(&whole, "%Y%m%dT%H%M%S");
    let value = parsed.map_err(|_| Fault::Invalid)?.and_utc().timestamp();
    if !(FIRST..=LAST).contains(&value) {
        return Err(Fault::Invalid);
    }
    Ok((value, utc))
}

/// The parameters of a line with dates.
struct Parameters {
    zone: Option<String>,
    date: bool,
    period: bool,
}

/// A TZID without the two quotes around it, which "are not part of the zone name".
pub fn unquoted(text: &str) -> &str {
    let inside = text.strip_prefix('"').and_then(|t| t.strip_suffix('"'));
    inside.unwrap_or(text)
}

/// The parts of a head at each `;`, and the text after the first `:`. "A `:` or `;` between
/// quotes separates nothing. A line is malformed, Invalid(Reason::ContentLine), if it has no
/// `:` outside quotes or nothing before the first `:` or `;`". An empty line or a folded one
/// is not modelled.
pub fn split(line: &str) -> Result<(Vec<&str>, &str), Fault> {
    let (mut parts, mut from, mut quoted) = (Vec::new(), 0, false);
    for (at, c) in line.char_indices() {
        quoted ^= c == '"';
        if !quoted && matches!(c, ';' | ':') {
            parts.push(&line[from..at]);
            from = at + 1;
        }
        if !quoted && c == ':' {
            return match parts[0] {
                "" => Err(Fault::Invalid),
                _ => Ok((parts, &line[from..])),
            };
        }
    }
    match line.is_empty() || line.starts_with([' ', '\t']) {
        true => Err(Fault::NotModelled),
        false => Err(Fault::Invalid),
    }
}

/// "The parameters of these four lines are read from left to right, and all of them
/// before the value. Each has its own fault where it is read".
fn parameters(property: &str, list: &[&str]) -> Result<Parameters, Fault> {
    let (mut zone, mut value) = (None, None);
    for parameter in list {
        // "One without = is Invalid(Parameter), a parameter with an empty value, quoted
        // or not, is Invalid(EmptyParameter) before its name is looked at".
        let (name, text) = parameter.split_once('=').ok_or(Fault::Invalid)?;
        if ["", "\"\""].contains(&text) {
            return Err(Fault::Invalid);
        }
        // "The name of a parameter and the value of VALUE compare without regard to case".
        let slot = match &*name.to_ascii_uppercase() {
            "TZID" => &mut zone,
            "VALUE" => &mut value,
            _ => return Err(Fault::Parameter),
        };
        if slot.replace(text).is_some() {
            return Err(Fault::Invalid);
        }
        if !name.eq_ignore_ascii_case("VALUE") {
            // "A TZID with a quote other than the two around it is
            // Invalid(ParameterQuotes)."
            if unquoted(text).contains('"') {
                return Err(Fault::Invalid);
            }
            continue;
        }
        match &*text.to_ascii_uppercase() {
            "DATE" | "DATE-TIME" => {}
            "PERIOD" if property == "RDATE" => {}
            // "A quoted value of VALUE names no value type".
            _ => return Err(Fault::ValueType),
        }
    }
    let is = |own: &str| value.is_some_and(|value: &str| value.eq_ignore_ascii_case(own));
    let (date, period) = (is("DATE"), is("PERIOD"));
    // "TZID together with VALUE=DATE is Invalid(DateParameters)", "after every parameter
    // has been read with its own fault, and before the value".
    if date && zone.is_some() {
        return Err(Fault::Invalid);
    }
    Ok(Parameters {
        zone: zone.map(|text| unquoted(text).to_string()),
        date,
        period,
    })
}

impl Parameters {
    /// One date or time of the line, with its basis.
    fn when(&self, text: &str) -> Result<(i64, Basis), Fault> {
        // "A Z on a line with TZID is Invalid before its seconds are read".
        if self.zone.is_some() && text.ends_with(['Z', 'z']) {
            return Err(Fault::Invalid);
        }
        let (label, utc) = label(text, self.date)?;
        let basis = match &self.zone {
            Some(name) => Basis::Zoned(name.clone()),
            None if self.date => Basis::Date,
            None if utc => Basis::Utc,
            None => Basis::Floating,
        };
        Ok((label, basis))
    }
}

/// Where a date stands.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    Start,
    End,
    /// RDATE or EXDATE.
    List,
}

/// The bases of the dates so far, and the place of each.
#[derive(Default)]
struct Seen(Vec<(Basis, Place)>);

impl Seen {
    /// "A line has the fault if the basis of one of its values differs from that of
    /// any date before it [...] An RDATE or EXDATE in UTC does not count as different
    /// from a value with a TZID." "A DTEND in UTC or with a TZID differs from no other
    /// value in UTC or with a TZID."
    fn add(&mut self, basis: Basis, place: Place) -> Result<(), Fault> {
        let new = (basis, place);
        let absolute = |date: &(Basis, Place)| matches!(date.0, Basis::Utc | Basis::Zoned(_));
        let exempt = |utc: &(Basis, Place), zoned: &(Basis, Place)| {
            *utc == (Basis::Utc, Place::List) && matches!(zoned.0, Basis::Zoned(_))
        };
        let same = |old: &(Basis, Place)| {
            let of_an_end = [old.1, new.1].contains(&Place::End);
            old.0 == new.0
                || exempt(old, &new)
                || exempt(&new, old)
                || of_an_end && absolute(old) && absolute(&new)
        };
        if !self.0.iter().all(same) {
            return Err(Fault::MixedTimeBases);
        }
        self.0.push(new);
        Ok(())
    }
}

/// The values of an RDATE or EXDATE without periods, "read from left to right, each with its
/// form first and then its basis".
fn dates(line: &Parameters, value: &str, seen: &mut Seen) -> Result<Vec<Dated>, Fault> {
    let one = |item: &str| {
        let (label, basis) = line.when(item)?;
        let utc = basis == Basis::Utc;
        seen.add(basis, Place::List)?;
        Ok(Dated {
            label,
            utc,
            end: None,
        })
    };
    value.split(',').map(one).collect()
}

/// "The values of a line are read from left to right, each with its form first, then
/// its basis, then the comparison of a UTC end."
fn periods(line: &Parameters, value: &str, seen: &mut Seen) -> Result<Vec<Dated>, Fault> {
    let one = |item: &str| {
        // "A value without a / is no period. That is a fault of its form and comes
        // before its start is read". "The start of a period is read before its end."
        let (start, end) = item.split_once('/').ok_or(Fault::Invalid)?;
        let (start, basis) = line.when(start)?;
        let utc = basis == Basis::Utc;
        let (end, end_basis) = match end.starts_with(['P', 'p', '+', '-']) {
            // "The duration of a period is more than zero."
            true => match duration(end)?.0 {
                zero if zero == Length::default() => return Err(Fault::Invalid),
                length => (End::After(length), basis.clone()),
            },
            false => line.when(end).map(|(end, basis)| (End::At(end), basis))?,
        };
        let same = end_basis == basis;
        seen.add(basis, Place::List)?;
        // "Both date-times of a period have one basis."
        if !same {
            return Err(Fault::MixedTimeBases);
        }
        if utc && matches!(end, End::At(end) if end <= start) {
            return Err(Fault::Invalid);
        }
        Ok(Dated {
            label: start,
            utc,
            end: Some(end),
        })
    };
    value.split(',').map(one).collect()
}

/// "Readers validate their grammar and discard all three for DATE": one or two
/// digits for each item, and second 60.
fn ignored_clock(name: &str, value: &str) -> Result<(), Fault> {
    let most = match name {
        "BYHOUR" => 23,
        "BYMINUTE" => 59,
        _ => 60,
    };
    let valid = |item: &str| {
        let digits = item.bytes().all(|b| b.is_ascii_digit());
        digits && item.len() <= 2 && item.parse::<u32>().is_ok_and(|number| number <= most)
    };
    match value.split(',').all(valid) {
        true => Ok(()),
        false => Err(Fault::Invalid),
    }
}

fn rule(value: &str, basis: &Basis) -> Result<(Rule, Bound), Fault> {
    let mut parts = BTreeMap::new();
    // "One `;` at the end of the value is ignored."
    let value = value.strip_suffix(';').unwrap_or(value);
    for part in value.split(';') {
        let (name, value) = part.split_once('=').ok_or(Fault::Invalid)?;
        if parts.insert(name, value).is_some() {
            return Err(Fault::Invalid);
        }
    }
    let freq = match parts.remove("FREQ").ok_or(Fault::Invalid)? {
        "SECONDLY" => Frequency::Secondly,
        "MINUTELY" => Frequency::Minutely,
        "HOURLY" => Frequency::Hourly,
        "DAILY" => Frequency::Daily,
        "WEEKLY" => Frequency::Weekly,
        "MONTHLY" => Frequency::Monthly,
        "YEARLY" => Frequency::Yearly,
        _ => return Err(Fault::Invalid),
    };
    fn list<T: std::str::FromStr>(text: &str) -> Result<Vec<T>, Fault> {
        let numbers = text.split(',').map(|item| item.parse());
        numbers
            .collect::<Result<_, _>>()
            .map_err(|_| Fault::Invalid)
    }
    let mut rule = Rule::new(freq);
    let mut bound = Bound::None;
    for (name, value) in parts {
        match name {
            "INTERVAL" => rule.interval = value.parse().map_err(|_| Fault::Invalid)?,
            "COUNT" => bound = Bound::Count(value.parse().map_err(|_| Fault::Invalid)?),
            "UNTIL" => {
                // "On a DATE start a local time gives its date."
                let on_date = *basis == Basis::Date;
                let timed = value.contains(['T', 't']);
                let (until, utc) = label(value, on_date && !timed)?;
                let until = match on_date {
                    true => until.div_euclid(DAY) * DAY,
                    false => until,
                };
                if utc != matches!(basis, Basis::Utc | Basis::Zoned(_)) {
                    return Err(Fault::NotModelled);
                }
                bound = Bound::Until(until);
            }
            "BYDAY" => {
                for item in value.split(',') {
                    let days = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
                    let day = days.iter().position(|day| item.ends_with(day));
                    let day = day.ok_or(Fault::Invalid)?;
                    let ordinal = &item[..item.len() - 2];
                    let ordinal = if ordinal.is_empty() { "0" } else { ordinal };
                    let ordinal = ordinal.parse().map_err(|_| Fault::Invalid)?;
                    rule.weekdays.push((ordinal, day as u32));
                }
            }
            "BYMONTH" => rule.months = list(value)?,
            "BYMONTHDAY" => rule.month_days = list(value)?,
            "BYHOUR" | "BYMINUTE" | "BYSECOND" if *basis == Basis::Date => {
                ignored_clock(name, value)?;
            }
            "BYHOUR" => rule.hours = list(value)?,
            "BYMINUTE" => rule.minutes = list(value)?,
            "BYSECOND" => rule.seconds = list(value)?,
            "BYSETPOS" => rule.positions = list(value)?,
            _ => return Err(Fault::NotModelled),
        }
    }
    if rule.interval == 0 || matches!(bound, Bound::Count(0)) {
        return Err(Fault::Invalid);
    }
    // "Subdaily DATE rules, BYSETPOS left without a selector after discarding
    // DATE clocks [...] remain outside the accepted domain."
    let subdaily = matches!(
        rule.freq,
        Frequency::Secondly | Frequency::Minutely | Frequency::Hourly
    );
    let selects =
        !(rule.months.is_empty() && rule.month_days.is_empty()) || !rule.weekdays.is_empty();
    if *basis == Basis::Date && (subdaily || !rule.positions.is_empty() && !selects) {
        return Err(Fault::NotModelled);
    }
    Ok((rule, bound))
}

/// "Reading DTEND and DURATION".
pub fn read(text: &str) -> Result<Fragment, Fault> {
    // "Only the empty string is the empty schedule."
    if text.is_empty() {
        return Ok(Fragment {
            basis: Basis::Floating,
            start: None,
            end: None,
            end_basis: Basis::Floating,
            rule: None,
            additions: vec![],
            exclusions: vec![],
        });
    }
    let mut seen = Seen::default();
    let mut basis: Option<Basis> = None;
    let mut end_basis: Option<Basis> = None;
    let (mut start, mut dtend, mut length, mut rule_text) = (None, None, None, None);
    let (mut additions, mut exclusions) = (Vec::new(), Vec::new());
    // Faults of one line, a repeated property and a different basis come first,
    // in line order.
    for line in text.lines() {
        let (mut list, value) = split(line)?;
        let name = list.remove(0);
        match name {
            "DURATION" => {
                if !list.is_empty() {
                    return Err(Fault::Parameter);
                }
                if length.replace(duration(value)?).is_some() {
                    return Err(Fault::Invalid);
                }
            }
            "RRULE" => {
                if !list.is_empty() {
                    return Err(Fault::Parameter);
                }
                if rule_text.replace(value).is_some() {
                    return Err(Fault::NotModelled);
                }
            }
            "RDATE" | "EXDATE" => {
                let line = parameters(name, &list)?;
                let values = match line.period {
                    true => periods(&line, value, &mut seen)?,
                    false => dates(&line, value, &mut seen)?,
                };
                match name {
                    "RDATE" => additions.extend(values),
                    _ => exclusions.extend(values),
                }
            }
            "DTSTART" | "DTEND" => {
                let line = parameters(name, &list)?;
                let (slot, own_basis, place) = match name {
                    "DTSTART" => (&mut start, &mut basis, Place::Start),
                    _ => (&mut dtend, &mut end_basis, Place::End),
                };
                // "Each finished before the next: its form, its basis, and then whether it is
                // a repetition."
                for item in value.split(',') {
                    let (label, own) = line.when(item)?;
                    seen.add(own.clone(), place)?;
                    if slot.replace(label).is_some() {
                        return Err(Fault::Invalid);
                    }
                    // An RDATE in UTC says nothing about the basis of the start.
                    *own_basis = Some(own);
                }
            }
            _ => return Err(Fault::NotModelled),
        }
    }
    // Without a DTSTART only the faults of the rule are left to find.
    let other = || seen.0.last().map(|date| date.0.clone());
    let basis = basis.or_else(other).unwrap_or(Basis::Utc);
    let rule = match rule_text {
        Some(value) => Some(rule(value, &basis)?),
        None => None,
    };
    let start = start.ok_or(Fault::Invalid)?;
    if dtend.is_some() && length.is_some() {
        return Err(Fault::Invalid);
    }
    if basis == Basis::Date && length.is_some_and(|(_, timed)| timed) {
        return Err(Fault::Invalid);
    }
    // "UTC and DATE values are compared when parsed." The others need a zone.
    let end_basis = end_basis.unwrap_or_else(|| basis.clone());
    let as_written = end_basis == basis && matches!(basis, Basis::Utc | Basis::Date);
    if as_written && dtend.is_some_and(|end| end < start) {
        return Err(Fault::Invalid);
    }
    let end = match (dtend, length) {
        (Some(label), _) => Some(End::At(label)),
        (None, Some((length, _))) => Some(End::After(within_limit(length)?)),
        (None, None) => None,
    };
    // "After the length of the event is checked against it, before the rule is bound
    // to its start".
    for period in &additions {
        if let Some(End::After(length)) = period.end {
            within_limit(length)?;
        }
    }
    // "An UNTIL before the start is no fault." The check of the start remains.
    if let Some((rule, _)) = &rule {
        let first = rule.enumerate(civil(start), civil(start), 1);
        if first != Ok(vec![civil(start)]) {
            return Err(Fault::Unsynchronized);
        }
    }
    Ok(Fragment {
        basis,
        start: Some(start),
        end,
        end_basis,
        rule,
        additions,
        exclusions,
    })
}

// ---------------------------------------------------------------- plans

/// A label of a rule that fails a query, and its two projections: one that an error
/// policy rejects, or one for which the policy selects an instant outside the supported
/// years. "Such a label counts as rejected as a whole, so with Both its other instant"
/// is no start (`docs/cron.md`, "Errors").
#[derive(Clone, Copy, Debug)]
struct Rejected {
    early: i64,
    late: i64,
    fault: Fault,
}

#[derive(Debug)]
#[allow(clippy::large_enum_variant)]
enum Starts {
    /// Every start of the plan, or enough of them for the windows asked about.
    Listed(BTreeSet<i64>),
    Ruled {
        first: i64,
        rule: Option<(Rule, Bound)>,
        civil_until: bool,
        additions: BTreeSet<i64>,
        exclusions: BTreeSet<i64>,
    },
}

#[derive(Debug)]
pub struct Plan {
    zone: Zone,
    policy: Policy,
    date: bool,
    length: Length,
    /// A length that was written or attached, not the default.
    given: bool,
    periods: Periods,
    starts: Starts,
    /// The last `walk`, up to that instant. The steps of a set ask again and again.
    walked: RefCell<Option<(i64, Rc<Walked>)>>,
}

/// Starts, and rejected labels.
type Walked = (BTreeSet<i64>, Vec<Rejected>);

/// The lengths that periods bring.
#[derive(Debug, Default)]
struct Periods {
    /// "That of each period as written, excluded, skipped or merged ones included."
    written: Vec<Length>,
    /// P(s): the lengths of the periods that produce a start, excluded or not.
    at: BTreeMap<i64, Vec<Length>>,
}

impl Fragment {
    /// Whether the RDATE and the EXDATE values of two fragments are equal as
    /// parsed values, "as sets".
    pub fn same_dates(&self, other: &Fragment) -> bool {
        let sets = |fragment: &Fragment| {
            [&fragment.additions, &fragment.exclusions]
                .map(|dates| BTreeSet::from_iter(dates.clone()))
        };
        self.basis == other.basis && sets(self) == sets(other)
    }

    /// Compiles in `zone`, which is UTC for a UTC fragment and the projection
    /// zone for a floating or DATE one.
    pub fn compile(self, zone: &Zone, policy: Policy) -> Result<Plan, Fault> {
        self.compile_with(zone, &[], policy)
    }

    /// The same with the zones that a DTEND in another zone can name. A name that is not
    /// among them is `MissingZone`.
    pub fn compile_with(self, zone: &Zone, others: &[Zone], policy: Policy) -> Result<Plan, Fault> {
        let Some(first) = self.start else {
            return Ok(Plan::from_starts([], zone, policy));
        };
        let named = match &self.basis {
            Basis::Utc => "UTC",
            Basis::Zoned(name) => name,
            Basis::Floating | Basis::Date => &zone.name,
        };
        if named != zone.name {
            return Err(Fault::NotModelled);
        }
        // "The zone of DTEND is asked for after that of DTSTART and before any label is
        // resolved."
        let utc = Zone::utc();
        let zone_of_end = match &self.end_basis {
            own if *own == self.basis => zone,
            Basis::Utc => &utc,
            Basis::Zoned(name) => {
                let known = others.iter().find(|other| other.name == *name);
                known.ok_or(MISSING_ZONE)?
            }
            Basis::Floating | Basis::Date => unreachable!("refused when read"),
        };
        let supported = |t: &i64| (FIRST..=LAST).contains(t);
        let written = |label: i64| {
            let instants = zone.resolve(label, policy)?;
            if !instants.iter().all(supported) {
                return Err(Fault::OutOfRange);
            }
            Ok(instants)
        };
        // "A UTC value never meets the gap or the overlap policy". It is in the
        // supported years, "also if its reading in the zone is not in them".
        let starts = |date: &Dated| match date.utc {
            true => Ok(vec![date.label]),
            false => written(date.label),
        };
        let all = |dates: &[Dated]| -> Result<BTreeSet<i64>, Fault> {
            let instants: Result<Vec<_>, _> = dates.iter().map(starts).collect();
            Ok(instants?.into_iter().flatten().collect())
        };
        // "t = R(end) - R(start)" for two labels, each in its own zone.
        let between = |start: i64, end: i64, zone_of_end: &Zone| {
            // Raises the error of an error policy. Otherwise R decides.
            zone_of_end.resolve(end, policy)?;
            let end = zone_of_end.one(end, policy);
            if !supported(&end) {
                return Err(Fault::OutOfRange);
            }
            let start = zone.one(start, policy);
            if end < start {
                return Err(Fault::Invalid);
            }
            Ok(Length::new(0, end - start))
        };
        // "All present checks come first: the zone, then EXDATE, RDATE and
        // DTSTART, then the rule. DTEND is resolved after them."
        let exclusions = all(&self.exclusions)?;
        let additions = all(&self.additions)?;
        written(first)?;
        let date = self.basis == Basis::Date;
        let length = match self.end {
            None if date => Length::new(1, 0),
            None => Length::default(),
            // "A DATE event whose end equals its start, or whose DURATION is zero, lasts one
            // day."
            Some(End::After(length)) if date => Length::new(length.days.max(1), 0),
            Some(End::After(length)) => length,
            // "A DATE DTEND is only a count of days and is never resolved."
            Some(End::At(end)) if date => Length::new(((end - first) / DAY).max(1), 0),
            Some(End::At(end)) => between(first, end, zone_of_end)?,
        };
        // "The periods are taken in the order written, each with its end label first
        // and then the comparison", "whether or not an EXDATE removes its start or a
        // policy skips it".
        let mut periods = Periods::default();
        for date in &self.additions {
            let length = match date.end {
                None => continue,
                Some(End::After(length)) => length,
                Some(End::At(end)) if date.utc => Length::new(0, end - date.label),
                Some(End::At(end)) => match between(date.label, end, zone)? {
                    zero if zero == Length::default() => return Err(Fault::Invalid),
                    length => length,
                },
            };
            periods.written.push(length);
            for s in starts(date)? {
                periods.at.entry(s).or_default().push(length);
            }
        }
        Ok(Plan {
            zone: zone.clone(),
            policy,
            date,
            length,
            given: self.end.is_some(),
            periods,
            starts: Starts::Ruled {
                first,
                rule: self.rule,
                civil_until: matches!(self.basis, Basis::Floating | Basis::Date),
                additions,
                exclusions,
            },
            walked: RefCell::default(),
        })
    }
}

impl Plan {
    /// A plan of any other format, without a length. `starts` holds every start
    /// up to the last window asked about. `zone` is UTC for a plan without one.
    /// `policy` applies to ends alone: PRE_TRANSITION, which is the §3.3.5 rule,
    /// for a Vixie plan without a caller policy.
    pub fn from_starts(starts: impl IntoIterator<Item = i64>, zone: &Zone, policy: Policy) -> Plan {
        Plan {
            zone: zone.clone(),
            policy,
            date: false,
            length: Length::default(),
            given: false,
            periods: Periods::default(),
            starts: Starts::Listed(starts.into_iter().collect()),
            walked: RefCell::default(),
        }
    }

    /// "Lengths for cron, Temporal and rules without an end".
    pub fn attach(mut self, length: Length) -> Result<Plan, Fault> {
        if self.given || length == Length::default() || (self.date && length.seconds != 0) {
            return Err(Fault::Invalid);
        }
        self.length = within_limit(length)?;
        self.given = true;
        Ok(self)
    }

    /// The length of the event. A period has its own.
    pub fn length(&self) -> Length {
        self.length
    }

    /// The largest N + V of the lengths of the plan. V is 0 without days.
    fn reach(&self) -> i64 {
        let of = |length: &Length| match length.days {
            0 => length.nominal(),
            _ => length.nominal() + self.zone.spread(),
        };
        let periods = self.periods.written.iter().map(of);
        periods.fold(of(&self.length), i64::max)
    }

    /// The end of the occurrence that starts at `s`, reportable or not. "P(s) empty:
    /// the end of s with the length of the event, otherwise: the latest of the ends
    /// of s with the lengths of P(s)".
    pub fn end(&self, s: i64) -> i64 {
        let periods = self.periods.at.get(&s).into_iter().flatten();
        let ends = periods.map(|&length| self.end_after(s, length));
        ends.max().unwrap_or_else(|| self.end_after(s, self.length))
    }

    fn end_after(&self, s: i64, Length { days, seconds }: Length) -> i64 {
        if self.date {
            let midnight = self.date_of(s) + days * DAY;
            return s.max(self.zone.one(midnight, self.policy));
        }
        if days == 0 {
            return s + seconds;
        }
        let shown = s + self.zone.offset(s);
        s.max(self.zone.one(shown + days * DAY, self.policy)) + seconds
    }

    /// "The latest date whose midnight resolves to s", as that midnight.
    fn date_of(&self, s: i64) -> i64 {
        let today = s.div_euclid(DAY);
        let midnights = (today - 3..=today + 3).rev().map(|day| day * DAY);
        midnights
            .into_iter()
            .find(|&midnight| {
                let instants = self.zone.resolve(midnight, self.policy);
                instants.is_ok_and(|instants| instants.contains(&s))
            })
            .expect("a DATE start is a resolved midnight")
    }

    /// `walk` through `until` or further. It holds later starts and labels if it was
    /// walked before, so a caller has to cut it.
    fn walked(&self, until: i64) -> Rc<Walked> {
        let mut last = self.walked.borrow_mut();
        match &*last {
            Some((to, walked)) if *to >= until => walked.clone(),
            _ => {
                let walked = Rc::new(self.walk(until));
                *last = Some((until, walked.clone()));
                walked
            }
        }
    }

    /// Every start before `until`, and every rejected label that begins before
    /// it, walking from DTSTART. A label away from a change whose only instant is
    /// outside the supported years is among them, and no query reaches it.
    fn walk(&self, until: i64) -> Walked {
        let (first, rule, civil_until, additions, exclusions) = match &self.starts {
            Starts::Listed(starts) => return (starts.range(..until).copied().collect(), vec![]),
            Starts::Ruled {
                first,
                rule,
                civil_until,
                additions,
                exclusions,
            } => (*first, rule, *civil_until, additions, exclusions),
        };
        let mut starts = additions.clone();
        let mut rejected = Vec::new();
        let mut take = |label: i64, last: i64| {
            // "The engine checks every instant selected by the policy against years 1
            // through 9999, before filtering by query bounds."
            let fault = match self.zone.resolve(label, self.policy) {
                Ok(instants) if instants.iter().all(|t| (FIRST..=LAST).contains(t)) => {
                    starts.extend(instants.iter().filter(|&&t| t <= last));
                    return !instants.is_empty();
                }
                Ok(_) => Fault::OutOfRange,
                Err(fault) => fault,
            };
            let mut ends = [Gap::Backward, Gap::Forward].map(|gap| {
                let fold = match gap {
                    Gap::Backward => Fold::Earlier,
                    _ => Fold::Later,
                };
                self.zone.one(label, Policy { gap, fold })
            });
            ends.sort_unstable();
            // A UTC UNTIL is `last`: "its span then ends at UNTIL".
            if ends[0] <= last {
                rejected.push(Rejected {
                    early: ends[0],
                    late: ends[1].min(last),
                    fault,
                });
            }
            true
        };
        match rule {
            None => {
                take(first, i64::MAX);
            }
            Some((rule, bound)) => {
                // No label after this one has an instant before `until`.
                let through = until.saturating_add(2 * DAY).min(LAST).max(first);
                let mut used = 0;
                for label in self.labels(first, rule, *bound, through) {
                    let last = match *bound {
                        Bound::Count(count) if used == count => break,
                        Bound::Until(until) if civil_until && label > until => break,
                        Bound::Until(until) if !civil_until => until,
                        _ => i64::MAX,
                    };
                    used += usize::from(take(label, last));
                }
            }
        }
        starts.retain(|s| *s < until && !exclusions.contains(s));
        rejected.retain(|r| r.early < until);
        (starts, rejected)
    }

    /// The labels of a rule through a civil bound. With COUNT the list may end
    /// earlier, once it holds that many labels that are not skipped.
    fn labels(&self, first: i64, rule: &Rule, bound: Bound, through: i64) -> Vec<i64> {
        let mut span = 64 * DAY;
        loop {
            let last = match bound {
                Bound::Count(_) => through.min(first.saturating_add(span)),
                Bound::Until(until) => through.min(until + 2 * DAY).max(first),
                Bound::None => through,
            };
            let labels = rule.enumerate(civil(first), civil(last), usize::MAX);
            let labels = labels.expect("no period limit").into_iter();
            let labels: Vec<i64> = labels.map(|label| label.and_utc().timestamp()).collect();
            let kept = |label: &&i64| self.resolve(**label) != Ok(vec![]);
            match bound {
                Bound::Count(n) if last < through && labels.iter().filter(kept).count() < n => {
                    span *= 4;
                }
                _ => return labels,
            }
        }
    }

    fn resolve(&self, label: i64) -> Result<Vec<i64>, Fault> {
        self.zone.resolve(label, self.policy)
    }

    fn counted(&self) -> bool {
        matches!(
            self.starts,
            Starts::Ruled {
                rule: Some((_, Bound::Count(_))),
                ..
            }
        )
    }
}

// ---------------------------------------------------------------- sets

/// A plan, or a `RecurrenceSet` of members that each include or exclude.
#[derive(Debug)]
pub enum Source {
    Plan(Box<Plan>),
    Set(Vec<(Side, Source)>),
    /// "A type of the caller that implements `Occurrences`", or a member that another
    /// model answers for.
    Own(Box<dyn Member>),
}

/// What a query on a member may report: one fault, or each of those that it may choose
/// from. Only a series has a choice, since "Errors on a series" leaves open which of
/// its intervals gives the fault.
pub type Faults = BTreeSet<Fault>;

/// The two questions that a step asks a member.
pub trait Member: Debug {
    /// A test: `matches` at an instant.
    fn matches(&self, t: i64) -> Result<bool, Faults>;

    /// A search: the first occurrence that `ask` wants, with its end, reportable or
    /// not. For a query on starts the end is the start.
    fn first(&self, ask: Ask) -> Result<Option<(i64, i64)>, Faults>;

    /// Each start before `until` with its end. Nothing fails here.
    fn occurrences(&self, until: i64) -> BTreeMap<i64, i64>;
}

/// The instants that a query wants: those in the window and after the cursor. With
/// `lengths` it is an overlap query, and otherwise one on starts.
#[derive(Clone, Copy, Debug)]
pub struct Ask {
    pub window: Window,
    pub after: Option<i64>,
    pub lengths: bool,
}

/// A member with given starts, of length zero, that fails at given instants. "A member
/// of a set that does not override `Occurrences::spans` has only occurrences of length
/// zero." A search fails if it meets such an instant before a start, or at one.
#[derive(Clone, Debug, Default)]
pub struct Given {
    pub starts: BTreeSet<i64>,
    pub fails: BTreeMap<i64, Fault>,
}

impl Member for Given {
    fn matches(&self, t: i64) -> Result<bool, Faults> {
        match self.fails.get(&t) {
            Some(&fault) => Err([fault].into()),
            None => Ok(self.starts.contains(&t)),
        }
    }

    fn first(&self, ask: Ask) -> Result<Option<(i64, i64)>, Faults> {
        let from = ask.window.from.ceil();
        let from = from.max(ask.after.map_or(FIRST, |after| after + 1));
        let asked = from..ask.window.to.ceil().max(from);
        let start = self.starts.range(asked.clone()).next().copied();
        let fails = self.fails.range(asked).next();
        match fails.filter(|(&t, _)| start.is_none_or(|start| t <= start)) {
            Some((_, &fault)) => Err([fault].into()),
            None => Ok(start.map(|start| (start, start))),
        }
    }

    fn occurrences(&self, until: i64) -> BTreeMap<i64, i64> {
        let starts = self.starts.range(..until).copied();
        let starts = starts.filter(|start| !self.fails.contains_key(start));
        starts.map(|start| (start, start)).collect()
    }
}

/// The answers of one step, or its fault: "the first" in the order of `rank`. If a
/// member may choose, that is each fault that comes first for one of the choices.
fn step<T>(answers: Vec<Result<T, Faults>>) -> Result<Vec<T>, Faults> {
    let (mut given, mut failed) = (Vec::new(), Vec::new());
    for answer in answers {
        match answer {
            Ok(answer) => given.push(answer),
            Err(faults) => failed.push(faults),
        }
    }
    let last = |faults: &Faults| faults.iter().map(|fault| fault.rank()).max();
    match failed.iter().filter_map(last).min() {
        None => Ok(given),
        Some(most) => {
            let faults = failed.into_iter().flatten();
            Err(faults.filter(|fault| fault.rank() <= most).collect())
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Include,
    Exclude,
}

impl From<Plan> for Source {
    fn from(plan: Plan) -> Source {
        Source::Plan(Box::new(plan))
    }
}

impl Source {
    /// "Attaching one to a set is Invalid."
    pub fn attach(self, length: Length) -> Result<Source, Fault> {
        match self {
            Source::Plan(plan) => Ok(plan.attach(length)?.into()),
            Source::Set(_) => Err(Fault::Invalid),
            Source::Own(_) => Err(Fault::NotModelled),
        }
    }

    fn side(&self, side: Side) -> impl Iterator<Item = &Source> {
        let members: &[(Side, Source)] = match self {
            Source::Set(members) => members,
            _ => &[],
        };
        members.iter().filter(move |m| m.0 == side).map(|m| &m.1)
    }

    /// Each start before `until` with its end, reportable or not. Labels that
    /// an error policy rejects are left out.
    pub fn occurrences(&self, until: i64) -> BTreeMap<i64, i64> {
        match self {
            Source::Plan(plan) => {
                let walked = plan.walked(until);
                let starts = walked.0.range(..until);
                starts.map(|&s| (s, plan.end(s))).collect()
            }
            Source::Own(member) => member.occurrences(until),
            Source::Set(_) => {
                let mut merged = BTreeMap::new();
                for member in self.side(Side::Include) {
                    for (s, e) in member.occurrences(until) {
                        let latest = merged.entry(s).or_insert(e);
                        *latest = e.max(*latest);
                    }
                }
                for member in self.side(Side::Exclude) {
                    for s in member.occurrences(until).keys() {
                        merged.remove(s);
                    }
                }
                merged
            }
        }
    }
}

// ---------------------------------------------------------------- queries

/// A window bound, in nanoseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Bounded(i128);

impl Bounded {
    pub fn at(seconds: i64, nanos: u32) -> Bounded {
        Bounded(i128::from(seconds) * NANOS + i128::from(nanos))
    }

    pub fn floor(self) -> i64 {
        self.0.div_euclid(NANOS) as i64
    }

    pub fn ceil(self) -> i64 {
        -((-self.0).div_euclid(NANOS)) as i64
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Window {
    pub from: Bounded,
    pub to: Bounded,
}

impl Window {
    pub fn whole(from: i64, to: i64) -> Window {
        Window {
            from: Bounded::at(from, 0),
            to: Bounded::at(to, 0),
        }
    }

    /// "Meaning", on the exact bounds.
    pub fn meets(self, s: i64, e: i64) -> bool {
        let (s, e) = (Bounded::at(s, 0), Bounded::at(e, 0));
        self.from < self.to && s < self.to && (e > self.from || s >= self.from)
    }

    /// The same test as the profile writes it for whole seconds.
    pub fn meets_rounded(self, s: i64, e: i64) -> bool {
        self.from < self.to
            && s < self.to.ceil()
            && (e > self.from.floor() || s >= self.from.ceil())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// Start and end, ascending by start.
    pub items: Vec<(i64, i64)>,
    pub more: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Page(Page),
    Fails(Fault),
    /// The intervals of a series in a set fail in different ways, and the profile does
    /// not settle which fault the series reports.
    FailsWithOneOf(Vec<Fault>),
}

impl From<Faults> for Answer {
    fn from(faults: Faults) -> Answer {
        match faults.into_iter().collect::<Vec<_>>()[..] {
            [only] => Answer::Fails(only),
            ref several => Answer::FailsWithOneOf(several.to_vec()),
        }
    }
}

/// What `query` read, for the bound on work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Search {
    /// Where step 1 begins.
    pub lower: i64,
    /// Starts whose end was computed.
    pub tested: usize,
    /// Those of them that do not meet the window, r of the profile.
    pub rejected: usize,
}

/// The checks before any search, in the order of "Result". None goes on.
fn refused(window: Window, after: Option<i64>, items: usize) -> Option<Answer> {
    if after.is_some_and(|after| Bounded::at(after, 0) >= window.to) {
        return Some(Answer::Fails(Fault::Cursor));
    }
    if window.from > window.to || items == 0 {
        return Some(Answer::Fails(Fault::RangeOrPageSize));
    }
    if items > MOST_ITEMS {
        return Some(Answer::Fails(Fault::InputLimit));
    }
    (window.from == window.to).then_some(Answer::Page(Page {
        items: vec![],
        more: None,
    }))
}

fn page(mut hits: Vec<(i64, i64)>, items: usize) -> Answer {
    let further = hits.len() > items;
    hits.truncate(items);
    // The lookahead needs no reportable end.
    if hits.iter().any(|&(_, e)| e > LAST) {
        return Answer::Fails(Fault::OutOfRange);
    }
    let more = hits.last().map(|hit| hit.0).filter(|_| further);
    Answer::Page(Page { items: hits, more })
}

impl Source {
    /// The definition: every occurrence before the end of the window, filtered.
    /// It ignores error policies, which `query` covers.
    pub fn filtered(&self, window: Window, after: Option<i64>, items: usize) -> Answer {
        if let Some(answer) = refused(window, after, items) {
            return answer;
        }
        page(self.hits(window, after), items)
    }

    /// The answer of an overlap query with enough work. A plan is searched as
    /// "Search and work" describes, and a set by the steps of "When a member of a set
    /// fails".
    pub fn query(&self, window: Window, after: Option<i64>, items: usize) -> Answer {
        if let Source::Plan(plan) = self {
            return plan.query(window, after, items).0;
        }
        self.pages(window, after, items, true)
    }

    /// `between`, and `resume` after the start `after`: the starts in the window, each
    /// as its own end. It "refuses a cursor before the window".
    pub fn between(&self, window: Window, after: Option<i64>, items: usize) -> Answer {
        if after.is_some_and(|after| Bounded::at(after, 0) < window.from) {
            return Answer::Fails(Fault::Cursor);
        }
        if let Source::Plan(plan) = self {
            return plan.search(window, after, items, false).0;
        }
        self.pages(window, after, items, false)
    }

    /// `next`: the first start after `t`. None stands for `Exhausted` and for
    /// `KnownEmpty`, which this model does not tell apart.
    pub fn next(&self, t: i64) -> Result<Option<i64>, Answer> {
        let found = self.first(Ask {
            window: Window::whole((t + 1).min(LAST + 1), LAST + 1),
            after: None,
            lengths: false,
        });
        Ok(found?.map(|(start, _)| start))
    }

    /// "Each start that is found is tested, the lookahead too. The query ends at the
    /// lookahead, or when a search finds nothing."
    fn pages(&self, window: Window, mut after: Option<i64>, items: usize, lengths: bool) -> Answer {
        if let Some(answer) = refused(window, after, items) {
            return answer;
        }
        let mut hits = Vec::new();
        loop {
            let ask = Ask {
                window,
                after,
                lengths,
            };
            match self.first(ask) {
                Err(faults) => return faults.into(),
                Ok(None) => return page(hits, items),
                Ok(Some(hit)) => {
                    hits.push(hit);
                    // "The page fails with `OutOfRange` after the test of its start and
                    // before the next search."
                    if hits.len() > items || hit.1 > LAST {
                        return page(hits, items);
                    }
                    after = Some(hit.0);
                }
            }
        }
    }

    /// Every occurrence after the cursor that meets the window.
    fn hits(&self, window: Window, after: Option<i64>) -> Vec<(i64, i64)> {
        let hits = self.occurrences(window.to.ceil()).into_iter();
        hits.filter(|&(s, e)| after.is_none_or(|after| s > after) && window.meets(s, e))
            .collect()
    }

    /// A test of the excluded members. "If an excluded member has the start, the start is
    /// excluded, even if another excluded member fails there. If none has it and one
    /// fails, the set fails."
    fn excludes(&self, t: i64) -> Result<bool, Faults> {
        let answers: Vec<_> = self.side(Side::Exclude).map(|m| m.matches(t)).collect();
        if answers.contains(&Ok(true)) {
            return Ok(true);
        }
        step(answers).map(|_| false)
    }

    /// Whether an occurrence starts at `t`.
    pub fn matches(&self, t: i64) -> Result<bool, Faults> {
        match self {
            Source::Plan(plan) => plan.matches(t).map_err(|fault| [fault].into()),
            Source::Own(member) => member.matches(t),
            Source::Set(_) => {
                // "If an included member fails, the set fails, even if another included
                // member has a start there."
                let included = step(self.side(Side::Include).map(|m| m.matches(t)).collect())?;
                // "If none of them has a start at t the answer is false, and no excluded
                // member is asked."
                Ok(included.contains(&true) && !self.excludes(t)?)
            }
        }
    }

    /// The first occurrence that `ask` wants. In a set that is "a search from the
    /// instant after t, then a test of the excluded members at the start it finds. If
    /// that start is excluded, both again from the instant after it".
    pub fn first(&self, mut ask: Ask) -> Result<Option<(i64, i64)>, Faults> {
        match self {
            Source::Plan(plan) => return plan.first(ask).map_err(|fault| [fault].into()),
            Source::Own(member) => return member.first(ask),
            Source::Set(_) => {}
        }
        loop {
            // "A search that would begin at the end of the window asks nobody and fails
            // on nothing."
            let end = ask.window.to.ceil();
            if ask.after.is_some_and(|after| after + 1 >= end) {
                return Ok(None);
            }
            let found = step(self.side(Side::Include).map(|m| m.first(ask)).collect())?;
            // "The least of these starts is the next start of the set", and it has "the
            // latest end of the included members that have its start".
            let found: Vec<(i64, i64)> = found.into_iter().flatten().collect();
            let Some(start) = found.iter().map(|hit| hit.0).min() else {
                return Ok(None);
            };
            let ends = found.iter().filter(|hit| hit.0 == start).map(|hit| hit.1);
            if !self.excludes(start)? {
                return Ok(Some((start, ends.max().unwrap())));
            }
            ask.after = Some(start);
        }
    }

    /// The smaller query: the end of the occurrence that starts at `s`, or None if `s`
    /// is not a start. For a set, which has no such query, "the end of one occurrence
    /// would follow the rules for `matches`".
    pub fn end_of(&self, s: i64) -> Result<Option<i64>, Answer> {
        if !self.matches(s)? {
            return Ok(None);
        }
        match self.occurrences(s + 1)[&s] {
            end if end > LAST => Err(Answer::Fails(Fault::OutOfRange)),
            end => Ok(Some(end)),
        }
    }
}

impl Plan {
    /// "For `matches` at t on a plan the cutoff is t if t is a start of that plan."
    fn matches(&self, t: i64) -> Result<bool, Fault> {
        let walked = self.walked(t + 1);
        let (starts, labels) = &*walked;
        let has = starts.contains(&t);
        let stop = if has { t } else { t + 1 };
        match self.rejects(labels, t..t + 1, stop) {
            Some(fault) => Err(fault),
            None => Ok(has),
        }
    }

    /// "That search goes up to the member's first occurrence there that meets the
    /// window, excluded or not, or up to b if it has no such occurrence." It reads
    /// further and further until it knows.
    fn first(&self, ask: Ask) -> Result<Option<(i64, i64)>, Fault> {
        let lower = self.begins(ask);
        let end = ask.window.to.ceil();
        if lower >= end {
            return Ok(None);
        }
        let mut span = 64 * DAY;
        loop {
            let until = lower.saturating_add(span).min(end);
            let walked = self.walked(until);
            let (starts, labels) = &*walked;
            let mut hits = starts
                .range(lower..until)
                .map(|&s| (s, self.reach_of(s, ask)));
            let hit = hits.find(|&(s, e)| ask.window.meets(s, e));
            let stop = hit.map_or(until, |hit| hit.0);
            if let Some(fault) = self.rejects(labels, lower..end, stop) {
                return Err(fault);
            }
            if hit.is_some() || until == end {
                return Ok(hit);
            }
            span *= 4;
        }
    }

    fn reach_of(&self, s: i64, ask: Ask) -> i64 {
        match ask.lengths {
            true => self.end(s),
            false => s,
        }
    }

    /// Where step 1 begins, or the search for starts.
    fn begins(&self, ask: Ask) -> i64 {
        let Ask { window, after, .. } = ask;
        match ask.lengths {
            true => self.lower(window, after),
            false => {
                let first = after.map_or(FIRST, |after| after + 1);
                window.from.ceil().max(first)
            }
        }
    }

    /// Where step 1 begins: "the least of the bounds [...] of these lengths".
    fn lower(&self, window: Window, after: Option<i64>) -> i64 {
        let before = window.from.floor() - self.reach() + 1;
        let lower = window.from.ceil().min(before);
        lower.max(FIRST).max(after.map_or(FIRST, |after| after + 1))
    }

    /// "When a DST error affects a query": the fault of the rejected label with
    /// the earliest first projection, of those that begin before `stop` and
    /// reach the first of the instants `asked`. `stop` is the last start that is
    /// tested, itself not included, or the end of `asked`: "a candidate whose
    /// earliest projection is at or beyond that cutoff cannot change the page".
    /// For a counted rule they begin at DTSTART, "when anything is searched".
    fn rejects(&self, labels: &[Rejected], asked: Range<i64>, stop: i64) -> Option<Fault> {
        if asked.is_empty() {
            return None;
        }
        let lower = if self.counted() { FIRST } else { asked.start };
        let met = labels
            .iter()
            .filter(|label| label.early < stop && label.late >= lower);
        met.min_by_key(|label| label.early).map(|label| label.fault)
    }

    /// The search of the profile, with what it read. None if it read nothing.
    pub fn query(
        &self,
        window: Window,
        after: Option<i64>,
        items: usize,
    ) -> (Answer, Option<Search>) {
        self.search(window, after, items, true)
    }

    /// The same for starts alone if `lengths` is false.
    fn search(
        &self,
        window: Window,
        after: Option<i64>,
        items: usize,
        lengths: bool,
    ) -> (Answer, Option<Search>) {
        let ask = Ask {
            window,
            after,
            lengths,
        };
        if let Some(answer) = refused(window, after, items) {
            return (answer, None);
        }
        let lower = self.begins(ask);
        let end = window.to.ceil();
        let walked = self.walked(end);
        let (starts, labels) = &*walked;

        let mut hits = Vec::new();
        let mut tested = 0;
        // Where step 2 stops: at the lookahead, at the first item whose end
        // cannot be reported, or at b.
        let mut stop = end;
        for &s in starts.range(lower.min(end)..end) {
            tested += 1;
            let e = self.reach_of(s, ask);
            if window.meets(s, e) {
                hits.push((s, e));
                if hits.len() > items || e > LAST {
                    stop = s;
                    break;
                }
            }
        }
        let search = Search {
            lower,
            tested,
            rejected: tested - hits.len(),
        };
        let answer = match self.rejects(labels, lower..end, stop) {
            Some(fault) => Answer::Fails(fault),
            None => page(hits, items),
        };
        (answer, Some(search))
    }
}
