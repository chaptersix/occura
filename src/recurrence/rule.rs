use super::{
    calendar::{date, jan, Date, DAY},
    Error, Instant, Reason,
};
use crate::days_in_month;
use alloc::{string::String, vec::Vec};
#[cfg(verus_keep_ghost)]
#[allow(unused_imports)]
use vstd::prelude::*;
// Ghost code for Verus, as in `calendar.rs`.
#[cfg(verus_keep_ghost)]
use crate::gregorian_spec as spec;
#[cfg(verus_keep_ghost)]
#[path = "../../formal/verus/selects_proof.rs"]
mod proof;
#[cfg(verus_keep_ghost)]
#[path = "../../formal/verus/selects_spec.rs"]
mod selects_spec;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Freq {
    Secondly,
    Minutely,
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}
use Freq::*;

#[derive(Debug, Clone)]
enum Part {
    Frequency(Freq),
    Interval(u32),
    Count(u32),
    Until(Until),
    Months(Vec<i8>),
    MonthDays(Vec<i8>),
    Weekdays(Vec<(i8, i8)>),
    Hours(Vec<u8>),
    Minutes(Vec<u8>),
    Seconds(Vec<u8>),
    YearDays(Vec<i16>),
    Weeks(Vec<i8>),
    Positions(Vec<i16>),
    WeekStart(i8),
}

type Selector<T> = alloc::boxed::Box<[T]>;

/// A validated RECUR value. Anchor compatibility is checked by Schedule.
///
/// Equality and hashing use the validated parts, not the source text.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, Clone)]
pub struct RRule {
    pub(super) original: String,
    /// A DATE start has taken away clock parts, or the time of an UNTIL.
    pub(super) date_clocks_ignored: bool,
    pub(super) freq: Freq,
    pub(super) interval: u32,
    pub(super) count: Option<u32>,
    pub(super) until: Option<Until>,
    pub(super) months: Selector<i8>,
    pub(super) days: Selector<i8>,
    pub(super) weekdays: Selector<(i8, i8)>,
    pub(super) hours: Selector<u8>,
    pub(super) minutes: Selector<u8>,
    pub(super) seconds: Selector<u8>,
    pub(super) year_days: Selector<i16>,
    pub(super) weeks: Selector<i8>,
    pub(super) positions: Selector<i16>,
    pub(super) wkst: i8,
}

// The caller supplies a previously accepted prefix and one decimal digit.
// Widen before arithmetic so even the first rejected prefix fits.
fn append_digit(acc: i64, digit: i64) -> Option<i64> {
    let n = 10 * acc + digit;
    if n > 2_147_483_647 {
        None
    } else {
        Some(n)
    }
}

fn positive_step(acc: i64, b: u8) -> Option<i64> {
    match b {
        b'0'..=b'9' => append_digit(acc, (b - b'0') as i64),
        _ => None,
    }
}

fn positive_finish(acc: i64) -> Option<u32> {
    if acc == 0 {
        None
    } else {
        Some(acc as u32)
    }
}

fn positive(raw: &str) -> Result<u32, Error> {
    positive_bytes(raw.as_bytes())
}

fn positive_bytes(raw: &[u8]) -> Result<u32, Error> {
    positive_scan(raw).ok_or(Error::Invalid(Reason::PositiveInteger))
}

fn positive_scan(raw: &[u8]) -> Option<u32> {
    let mut acc = 0;
    let mut i = 0;
    while i < raw.len() {
        acc = positive_step(acc, raw[i])?;
        i += 1;
    }
    positive_finish(acc)
}

fn number(raw: &str, max: i8, signed: bool) -> Result<i8, Error> {
    let digits = if signed {
        raw.strip_prefix(['+', '-']).unwrap_or(raw)
    } else {
        raw
    };
    if digits.len() > 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::Invalid(Reason::SelectorSyntax));
    }
    raw.parse::<i8>()
        .ok()
        .filter(|&n| n != 0 && n >= -max && n <= max)
        .ok_or(Error::Invalid(Reason::SelectorRange))
}
fn weekday(s: &str) -> Result<(i8, i8), Error> {
    if s.len() < 2 {
        return Err(Error::Invalid(Reason::Weekday));
    }
    let (n, w) = s.split_at(s.len() - 2);
    let i = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
        .iter()
        .position(|&d| d == w)
        .ok_or(Error::Invalid(Reason::Weekday))?;
    Ok((
        if n.is_empty() {
            0
        } else {
            number(n, 53, true)?
        },
        i as i8,
    ))
}
fn list<T: Ord>(s: &str, parse: impl Fn(&str) -> Result<T, Error>) -> Result<Vec<T>, Error> {
    let mut items = s.split(',').map(parse).collect::<Result<Vec<_>, _>>()?;
    items.sort_unstable();
    items.dedup();
    Ok(items)
}
fn syntax(text: &str, date: bool) -> Result<Vec<Part>, Error> {
    if text.len() > 65536 {
        return Err(Error::InputLimit);
    }
    if !text.is_ascii() {
        return Err(Error::Invalid(Reason::NonAsciiRule));
    }
    let parts = decode(text, date);
    // No part may contain whitespace. Name it instead of the part it spoils.
    if matches!(parts, Err(Error::Invalid(_))) && text.contains(|c: char| c.is_ascii_whitespace()) {
        return Err(Error::Invalid(Reason::RuleWhitespace));
    }
    parts
}
fn decode(text: &str, date: bool) -> Result<Vec<Part>, Error> {
    let upper = text.to_ascii_uppercase();
    let mut parts = Vec::new();
    // One more at the end adds no part, and programs write it.
    for token in upper.strip_suffix(';').unwrap_or(&upper).split(';') {
        let (name, v) = token
            .split_once('=')
            .ok_or(Error::Invalid(Reason::RulePart))?;
        if v.is_empty() || name.is_empty() {
            return Err(Error::Invalid(Reason::EmptyRulePart));
        }
        let p = match name {
            "FREQ" => Part::Frequency(match v {
                "DAILY" => Daily,
                "WEEKLY" => Weekly,
                "MONTHLY" => Monthly,
                "YEARLY" => Yearly,
                "SECONDLY" => Secondly,
                "MINUTELY" => Minutely,
                "HOURLY" => Hourly,
                _ => return Err(Error::Invalid(Reason::Frequency)),
            }),
            "INTERVAL" => Part::Interval(positive(v)?),
            "COUNT" => Part::Count(positive(v)?),
            "UNTIL" => Part::Until(Until::parse(v)?),
            "BYMONTH" => Part::Months(list(v, |x| number(x, 12, false))?),
            "BYMONTHDAY" => Part::MonthDays(list(v, |x| number(x, 31, true))?),
            "BYDAY" => Part::Weekdays(list(v, weekday)?),
            "BYHOUR" => Part::Hours(list(v, |x| clock(x, 23, false))?),
            "BYMINUTE" => Part::Minutes(list(v, |x| clock(x, 59, false))?),
            "BYSECOND" => Part::Seconds(list(v, |x| clock(x, 60, date))?),
            "BYWEEKNO" => Part::Weeks(list(v, |x| number(x, 53, true))?),
            "BYYEARDAY" => Part::YearDays(list(v, ordinal)?),
            "BYSETPOS" => Part::Positions(list(v, ordinal)?),
            "WKST" if v.len() == 2 => Part::WeekStart(weekday(v)?.1),
            "WKST" => return Err(Error::Invalid(Reason::WeekStart)),
            _ => return Err(Error::Unsupported(Reason::RulePart)),
        };
        if parts
            .iter()
            .any(|prev| core::mem::discriminant(prev) == core::mem::discriminant(&p))
        {
            return Err(Error::Invalid(Reason::DuplicateRulePart));
        }
        parts.push(p);
    }
    Ok(parts)
}
impl RRule {
    pub fn source(&self) -> &str {
        &self.original
    }
    pub fn parse(text: &str) -> Result<Self, Error> {
        Self::parse_for(text, false)
    }
    pub(super) fn parse_for(text: &str, date: bool) -> Result<Self, Error> {
        let parts = syntax(text, date)?;
        let freq = parts
            .iter()
            .find_map(|p| {
                if let Part::Frequency(f) = p {
                    Some(*f)
                } else {
                    None
                }
            })
            .ok_or(Error::Invalid(Reason::MissingFrequency))?;
        let mut r = Self {
            original: text.into(),
            date_clocks_ignored: false,
            freq,
            interval: 1,
            count: None,
            until: None,
            months: Vec::new().into(),
            days: Vec::new().into(),
            weekdays: Vec::new().into(),
            hours: Vec::new().into(),
            minutes: Vec::new().into(),
            seconds: Vec::new().into(),
            weeks: Vec::new().into(),
            year_days: Vec::new().into(),
            positions: Vec::new().into(),
            wkst: 0,
        };
        for p in parts {
            match p {
                Part::Frequency(_) => (),
                Part::Interval(n) => r.interval = n,
                Part::Count(n) => r.count = Some(n),
                Part::Until(t) => r.until = Some(t),
                Part::Months(m) => r.months = m.into(),
                Part::MonthDays(d) => r.days = d.into(),
                Part::Weekdays(w) => r.weekdays = w.into(),
                Part::Hours(v) => r.hours = v.into(),
                Part::Minutes(v) => r.minutes = v.into(),
                Part::Seconds(v) => r.seconds = v.into(),
                Part::YearDays(v) => r.year_days = v.into(),
                Part::Weeks(v) => r.weeks = v.into(),
                Part::Positions(v) => r.positions = v.into(),
                Part::WeekStart(v) => r.wkst = v,
            }
        }
        if r.until.is_some() && r.count.is_some() {
            return Err(Error::Invalid(Reason::CountWithUntil));
        }
        if freq == Weekly && !r.days.is_empty() {
            return Err(Error::Invalid(Reason::WeeklyMonthDay));
        }
        if (!matches!(freq, Monthly | Yearly) || !r.weeks.is_empty())
            && r.weekdays.iter().any(|(n, _)| *n != 0)
        {
            return Err(Error::Invalid(Reason::OrdinalWeekday));
        }
        if freq != Yearly && !r.weeks.is_empty() {
            return Err(Error::Invalid(Reason::WeekNumberFrequency));
        }
        if matches!(freq, Daily | Weekly | Monthly) && !r.year_days.is_empty() {
            return Err(Error::Invalid(Reason::YearDayFrequency));
        }
        if !r.positions.is_empty() && r.plain() {
            return Err(Error::Invalid(Reason::PositionAlone));
        }
        Ok(r)
    }
    pub(super) fn plain(&self) -> bool {
        self.days.is_empty()
            && self.weekdays.is_empty()
            && self.months.is_empty()
            && self.year_days.is_empty()
            && self.weeks.is_empty()
            && self.hours.is_empty()
            && self.minutes.is_empty()
            && self.seconds.is_empty()
    }

    // Period alignment is handled before applying any date selectors.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires
            self.searchable(),
            selects_spec::civil(b),
            0 <= a.day,
        ensures r == selects_spec::selected(*self, a, b),
    ))]
    pub(super) fn selects(&self, a: Date, b: Date) -> bool {
        #[cfg(verus_keep_ghost)]
        proof! {
            proof::day_of_year(b.y as int, b.m as int, b.d as int);
        }
        if !self.months.is_empty() && !self.months.contains(&(b.m as i8)) {
            return false;
        }
        if !self.year_days.is_empty() {
            let forward = (b.day - jan(b.y) + 1) as i16;
            let back = (b.day - jan(b.y + 1)) as i16;
            if !sorted_contains(&self.year_days, forward) && !sorted_contains(&self.year_days, back)
            {
                return false;
            }
        }
        if !self.weeks.is_empty() {
            let (forward, back) = week_numbers(self.wkst, b.y, b.day);
            if !self.weeks.contains(&forward) && !self.weeks.contains(&back) {
                return false;
            }
        }
        let len = match days_in_month(b.y, b.m) {
            Ok(n) => n as i8,
            Err(_) => panic!("invalid calendar month"),
        };
        let d = b.d as i8;
        if !self.days.is_empty() && !self.days.contains(&d) && !self.days.contains(&(d - len - 1)) {
            return false;
        }
        if self.weekdays.is_empty() {
            if matches!(self.freq, Weekly)
                || (matches!(self.freq, Yearly)
                    && !self.weeks.is_empty()
                    && self.days.is_empty()
                    && self.year_days.is_empty())
            {
                return a.day % 7 == b.day % 7;
            }
            if matches!(self.freq, Monthly | Yearly)
                && self.days.is_empty()
                && self.year_days.is_empty()
                && self.weeks.is_empty()
            {
                return a.d == b.d
                    && (matches!(self.freq, Monthly) || !self.months.is_empty() || a.m == b.m);
            }
            return true;
        }
        let (left, right) = if matches!(self.freq, Yearly) && self.months.is_empty() {
            (b.day - jan(b.y), jan(b.y + 1) - 1 - b.day)
        } else {
            (i64::from(d - 1), i64::from(len - d))
        };
        let w = (b.day % 7) as i8;
        sorted_contains(&self.weekdays, (0, w))
            || sorted_contains(&self.weekdays, ((left / 7 + 1) as i8, w))
            || sorted_contains(&self.weekdays, (-((right / 7 + 1) as i8), w))
    }
    /// Whether one reading passes every BY part, for a rule whose BY parts
    /// only filter. BYSETPOS is not considered.
    #[inline(always)]
    pub(super) fn admits(&self, day: i64, second: i64) -> bool {
        let date = date(day);
        let clock = |values: &[u8], n: i64| values.is_empty() || values.contains(&(n as u8));
        self.selects(date, date)
            && clock(&self.hours, second / 3600)
            && clock(&self.minutes, second / 60 % 60)
            && clock(&self.seconds, second % 60)
    }
    pub(super) fn week(&self, d: i64) -> i64 {
        week_start(self.wkst, d)
    }

    // True when every complete period after the first holds the same
    // number of candidates. The caller counts them in the second period.
    // BYMONTH, BYYEARDAY and BYWEEKNO make the count depend on the date.
    pub(super) fn uniform(&self, seed: Date) -> bool {
        // One sign keeps ordinals distinct in the shortest month.
        fn bounded(mut v: impl Iterator<Item = i8> + Clone, max: i8) -> bool {
            v.clone().all(|n| (1..=max).contains(&n)) || v.all(|n| (-max..=-1).contains(&n))
        }
        if !self.months.is_empty() || !self.year_days.is_empty() || !self.weeks.is_empty() {
            return false;
        }
        let ordinals = self.weekdays.iter().map(|w| w.0);
        match self.freq {
            Weekly => self.days.is_empty() && ordinals.clone().all(|n| n == 0),
            Daily => self.days.is_empty() && self.weekdays.is_empty(),
            Monthly if !self.weekdays.is_empty() => self.days.is_empty() && bounded(ordinals, 4),
            Monthly if !self.days.is_empty() => bounded(self.days.iter().copied(), 28),
            Monthly => seed.d <= 28,
            Yearly => {
                self.days.is_empty() && self.weekdays.is_empty() && (seed.m, seed.d) != (2, 29)
            }
            _ => self.plain(),
        }
    }

    // Bit i indicates that period i of the repeating seven-period
    // pattern has a candidate. DAILY forbids ordinal weekdays.
    pub(super) fn weekday_cycle(&self, seed_day: i64) -> Option<u8> {
        if self.freq != Daily
            || self.weekdays.is_empty()
            || !self.months.is_empty()
            || !self.days.is_empty()
            || !self.year_days.is_empty()
            || !self.weeks.is_empty()
            || !self.hours.is_empty()
            || !self.minutes.is_empty()
            || !self.seconds.is_empty()
            || !self.positions.is_empty()
        {
            return None;
        }
        let mut mask = 0;
        for i in 0..7 {
            let day = (seed_day + i * i64::from(self.interval)) % 7;
            if self.weekdays.contains(&(0, day as i8)) {
                mask |= 1 << i;
            }
        }
        (mask != 0).then_some(mask)
    }
}

// Verus reads the order and its proofs from `selects_spec.rs`.
#[cfg(verus_keep_ghost)]
use selects_spec::Ordered;
#[cfg(not(verus_keep_ghost))]
trait Ordered {}
#[cfg(not(verus_keep_ghost))]
impl<T> Ordered for T {}

/// The items of the sorted selector lists, in the order of their `Ord`.
#[cfg_attr(verus_keep_ghost, verus_verify)]
trait Key: Ordered + Sized {
    #[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == Self::lt(self, other)))]
    fn before(self, other: Self) -> bool;
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Key for i16 {
    fn before(self, other: i16) -> bool {
        self < other
    }
}
/// A weekday with its ordinal, ordered by ordinal and then by day.
#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Key for (i8, i8) {
    fn before(self, other: (i8, i8)) -> bool {
        self.0 < other.0 || (self.0 == other.0 && self.1 < other.1)
    }
}

/// Membership in a list that the parser has sorted.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        r ==> list@.contains(key),
        T::sorted(list@) ==> r == list@.contains(key),
))]
fn sorted_contains<T: Key + Copy>(list: &[T], key: T) -> bool {
    let (mut lo, mut hi) = (0, list.len());
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            lo <= hi <= list.len(),
            T::sorted(list@) ==> forall|i: int| 0 <= i < list.len() && #[trigger] list@[i] == key
                ==> lo <= i < hi,
        decreases hi - lo,
    ))]
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        let item = list[mid];
        #[cfg(verus_keep_ghost)]
        proof! {
            T::ordered(list@, mid as int, key);
        }
        if item.before(key) {
            lo = mid + 1;
        } else if key.before(item) {
            hi = mid;
        } else {
            return true;
        }
    }
    false
}

#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires
        0 <= wkst < 7,
        -400 <= day <= spec::year_start(10002),
    ensures r == selects_spec::week_start(wkst as int, day as int),
))]
fn week_start(wkst: i8, day: i64) -> i64 {
    let past = (day - wkst as i64) % 7;
    day - if past < 0 { past + 7 } else { past }
}

// The week containing January 4 is the first week of its week-year.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires
        0 <= wkst < 7,
        0 <= year <= 10001,
    ensures r == selects_spec::first_week(wkst as int, year as int),
))]
fn first_week(wkst: i8, year: i32) -> i64 {
    #[cfg(verus_keep_ghost)]
    proof! {
        proof::year_bounds(year as int);
    }
    week_start(wkst, jan(year) + 3)
}

#[cfg_attr(verus_keep_ghost, verifier::spinoff_prover, verifier::rlimit(100))]
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires
        0 <= wkst < 7,
        1 <= civil_year <= 9999,
        spec::year_start(civil_year as int) <= day < spec::year_start(civil_year + 1),
    ensures
        r.0 == selects_spec::week_forward(wkst as int, civil_year as int, day as int),
        r.1 == selects_spec::week_back(wkst as int, civil_year as int, day as int),
        1 <= r.0 <= 53,
        -53 <= r.1 <= -1,
))]
fn week_numbers(wkst: i8, civil_year: i32, day: i64) -> (i8, i8) {
    #[cfg(verus_keep_ghost)]
    proof! {
        proof::around(civil_year as int);
    }
    let week = week_start(wkst, day);
    let year = if week < first_week(wkst, civil_year) {
        civil_year - 1
    } else if week >= first_week(wkst, civil_year + 1) {
        civil_year + 1
    } else {
        civil_year
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        proof::year_step(year as int);
    }
    let forward = ((week - first_week(wkst, year)) / 7 + 1) as i8;
    let back = ((week - first_week(wkst, year + 1)) / 7) as i8;
    (forward, back)
}

fn ordinal(s: &str) -> Result<i16, Error> {
    let digits = s.strip_prefix(['-', '+']).unwrap_or(s);
    if digits.len() > 3 || !digits.bytes().all(|c| c.is_ascii_digit()) {
        return Err(Error::Invalid(Reason::OrdinalSyntax));
    }
    s.parse()
        .ok()
        .filter(|n| *n != 0 && (-366..=366).contains(n))
        .ok_or(Error::Invalid(Reason::OrdinalRange))
}

#[derive(Debug, PartialEq, Eq)]
enum ClockStatus {
    Valid,
    OutOfRange,
    LeapSecond,
}

fn clock_status(n: u8, max: u8) -> ClockStatus {
    if n > max {
        ClockStatus::OutOfRange
    } else if n == 60 {
        ClockStatus::LeapSecond
    } else {
        ClockStatus::Valid
    }
}

fn clock(s: &str, max: u8, date: bool) -> Result<u8, Error> {
    let (a, b) = match *s.as_bytes() {
        [] => return Err(Error::Invalid(Reason::ClockRange)),
        [b] => (b'0', b),
        [a, b] => (a, b),
        _ => return Err(Error::Invalid(Reason::ClockSyntax)),
    };
    let n = super::calendar::decimal_pair(a, b).ok_or(Error::Invalid(Reason::ClockSyntax))?;
    match clock_status(n, max) {
        ClockStatus::Valid => Ok(n),
        ClockStatus::OutOfRange => Err(Error::Invalid(Reason::ClockRange)),
        ClockStatus::LeapSecond if date => Ok(n),
        ClockStatus::LeapSecond => Err(Error::Unsupported(Reason::LeapSecond)),
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Until {
    Utc(Instant),
    Floating(i64),
    Date(i64),
}
impl Until {
    fn parse(s: &str) -> Result<Self, Error> {
        if s.ends_with('Z') {
            Ok(Self::Utc(s.parse()?))
        } else if s.len() == 8 {
            Ok(Self::Date(super::calendar::parse_date(s)?))
        } else {
            Ok(Self::Floating(super::calendar::parse_local(s)?))
        }
    }
}
impl RRule {
    pub(super) fn bind(&mut self, basis: &super::Basis) -> Result<(), Error> {
        use super::Basis;
        // A rule cloned from a DATE schedule may be rebound to a UTC start.
        if self.date_clocks_ignored && !matches!(basis, Basis::Date) {
            *self = Self::parse(self.source())?;
        }
        match (basis, self.until) {
            (_, None)
            | (Basis::Utc | Basis::Zoned(_), Some(Until::Utc(_)))
            | (Basis::Floating, Some(Until::Floating(_)))
            | (Basis::Date, Some(Until::Date(_))) => (),
            // A date has no time that the rest of the value could change.
            (Basis::Date, Some(Until::Floating(t))) => {
                self.until = Some(Until::Date(t - t.rem_euclid(DAY)));
                self.date_clocks_ignored = true;
            }
            _ => return Err(Error::Invalid(Reason::UntilType)),
        }
        if matches!(basis, Basis::Date) {
            if matches!(self.freq, Secondly | Minutely | Hourly) {
                return Err(Error::Unsupported(Reason::SubdailyDate));
            }
            // RFC 5545 section 3.3.10 requires readers to ignore these.
            self.date_clocks_ignored |=
                !self.hours.is_empty() || !self.minutes.is_empty() || !self.seconds.is_empty();
            self.hours = Default::default();
            self.minutes = Default::default();
            self.seconds = Default::default();
            if !self.positions.is_empty() && self.plain() {
                return Err(Error::Invalid(Reason::PositionWithoutDate));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
#[test]
fn clock_status_domain() {
    for max in [23, 59, 60] {
        for n in 0..=u8::MAX {
            let expected = match (max, n) {
                (23, 0..=23) | (59 | 60, 0..=59) => ClockStatus::Valid,
                (60, 60) => ClockStatus::LeapSecond,
                _ => ClockStatus::OutOfRange,
            };
            assert_eq!(clock_status(n, max), expected);
        }
    }
}

#[cfg(test)]
#[test]
fn append_digit_boundary() {
    for acc in [0, 1, 214748363, 214748364, 214748365, 2147483647] {
        for digit in 0..=9 {
            let n = 10 * acc + digit;
            assert_eq!(append_digit(acc, digit), (n <= 2147483647).then_some(n));
        }
    }
}

#[test]
fn signed_week_boundaries() {
    // 2011-01-01 is Saturday of 2010's final (52nd) ISO week.
    assert_eq!(week_numbers(0, 2011, jan(2011)), (52, -1));
    assert_eq!(week_numbers(0, 2011, jan(2011) + 2), (1, -52));
    // Changing WKST to Saturday makes that same January 1 week one.
    assert_eq!(week_numbers(5, 2011, jan(2011)), (1, -52));
    assert_eq!(week_numbers(0, 2021, jan(2021)), (53, -1));
}

#[test]
#[ignore = "full civil domain, run in release mode"]
fn all_signed_week_numbers() {
    // Walk civil days from Monday 0001-01-01. Do not use jan, date or
    // the engine's week boundaries to compute the expected pair.
    let length = |year| {
        if crate::is_leap_year(year) {
            366i64
        } else {
            365
        }
    };
    let mut start = 0;
    for y in 1..=9999 {
        let end = start + length(y);
        for day in start..end {
            for wkst in 0..7i8 {
                let mut fourth = day - 3;
                while (fourth + 7) % 7 != i64::from((wkst + 3) % 7) {
                    fourth += 1;
                }
                let (lo, hi) = if fourth < start {
                    (start - length(y - 1), start)
                } else if fourth >= end {
                    (end, end + length(y + 1))
                } else {
                    (start, end)
                };
                let forward = 1 + (fourth - lo) / 7;
                let back = -1 - (hi - 1 - fourth) / 7;
                assert_eq!(
                    week_numbers(wkst, y, day),
                    (forward as i8, back as i8),
                    "year={y} day={day} wkst={wkst}"
                );
            }
        }
        start = end;
    }
    assert_eq!(start, 3_652_059);
}

// Monday through Sunday for common years, then for leap years.
#[cfg(test)]
const YEAR_SAMPLES: [i32; 14] = [1, 2, 3, 9, 10, 11, 6, 24, 8, 20, 4, 16, 28, 12];

#[test]
fn yearly_representative_dates() {
    use super::calendar::date;

    // Compare the labels and counts used by selects, then exercise two
    // multi-value predicates with different anchors and ordinal scopes.
    let rules = [
        RRule::parse("FREQ=YEARLY;BYDAY=1MO,-1FR,53SU,-53TU,WE").unwrap(),
        RRule::parse("FREQ=YEARLY;BYMONTH=1,2,6,12;BYMONTHDAY=1,29,-1,-2;BYDAY=1MO,-1FR,5SU,TU;BYYEARDAY=1,60,-1,-2").unwrap(),
    ];
    let anchor = date(0);
    let mut count = 0;
    for y in 1..=9999 {
        let first = jan(y);
        let end = jan(y + 1);
        let index = (first % 7) as usize + 7 * usize::from(end - first == 366);
        let z = YEAR_SAMPLES[index];
        let start = jan(z);
        assert_eq!(first % 7, start % 7);
        assert_eq!(end - first, jan(z + 1) - start);
        for day in first..end {
            let b = date(day);
            let sample = date(start + (day - first));
            assert_eq!((b.y, sample.y), (y, z));
            assert_eq!((b.m, b.d), (sample.m, sample.d));
            assert_eq!(days_in_month(y, b.m), days_in_month(z, sample.m));
            assert_eq!(day % 7, sample.day % 7);
            assert_eq!(end - day, jan(z + 1) - sample.day);
            for rule in &rules {
                assert_eq!(
                    rule.selects(anchor, b),
                    rule.selects(sample, sample),
                    "day {day}"
                );
            }
            count += 1;
        }
    }
    assert_eq!(count, 3_652_059);
}

#[test]
fn numbered_week_selection_over_representatives() {
    // Both common years start on Monday, but only 2001 follows a leap
    // year. With Wednesday as WKST, January 1 belongs to the prior year.
    assert_eq!(week_numbers(2, 2001, jan(2001)), (53, -1));
    assert_eq!(week_numbers(2, 2018, jan(2018)), (52, -1));
    use super::calendar::date;

    // A shifted year boundary can affect either sign. Enumerate the fourth
    // weekday of each week independently of the January 4 computation.
    let mut rule = RRule::parse("FREQ=YEARLY;BYWEEKNO=1").unwrap();
    let anchor = date(0);
    for wkst in 0..7 {
        rule.wkst = wkst;
        for day in 0..jan(29) {
            let b = date(day);
            let fourth = (day - 3..=day + 3)
                .find(|x| (x - i64::from(wkst) - 3).rem_euclid(7) == 0)
                .unwrap();
            let owner = if fourth < jan(b.y) {
                b.y - 1
            } else if fourth >= jan(b.y + 1) {
                b.y + 1
            } else {
                b.y
            };
            let forward = 1 + (fourth - jan(owner)) / 7;
            let backward = -1 - (jan(owner + 1) - 1 - fourth) / 7;
            for p in (-53..=-1).chain(1..=53) {
                rule.weeks[0] = p;
                let hit = i64::from(p) == forward || i64::from(p) == backward;
                assert_eq!(rule.selects(anchor, b), hit && day % 7 == 0);
                assert_eq!(rule.selects(b, b), hit);
            }
            // Month-day selection suppresses the inherited weekday.
            rule.days = [b.d as i8].into();
            rule.weeks[0] = backward as i8;
            assert!(rule.selects(anchor, b));
            rule.days = Default::default();
            rule.weekdays = [(0, (day % 7) as i8)].into();
            assert!(rule.selects(anchor, b));
            rule.weekdays = Default::default();
        }
    }
}

#[test]
fn date_probe_equivalence() {
    use super::calendar::date;

    // Preserve one nonmatching entry on a miss. Clearing the list would
    // change an explicit restriction into an omitted selector.
    fn reduce<T: Copy + PartialEq>(list: &mut Selector<T>, keys: &[T]) {
        if let Some(&first) = list.first() {
            let mut kept = core::mem::take(list).into_vec();
            kept.retain(|item| keys.contains(item));
            if kept.is_empty() {
                kept.push(first);
            }
            *list = kept.into();
        }
    }

    let anchor = date(jan(1999) + 31);
    for source in [
        "FREQ=YEARLY;BYDAY=MO,1SA,-1SU,53MO,-53FR;BYYEARDAY=1,2,3,60,365,-1,-2,-3,-366",
        "FREQ=YEARLY;BYMONTH=1,2,3,12;BYDAY=2TH,-5SU,5MO,FR,-1SA;BYMONTHDAY=-31,-3,-2,-1,1,2,3,29,30,31",
        "FREQ=YEARLY;BYWEEKNO=1,2,52,53,-1,-2,-52,-53;WKST=WE",
        "FREQ=YEARLY;BYWEEKNO=1,2,52,53,-1,-2,-52,-53;BYDAY=TU,TH,SU",
        "FREQ=MONTHLY;BYMONTH=1,2,3;BYDAY=1FR,5SA,-1SU",
        "FREQ=WEEKLY;BYDAY=MO,FR,SA",
    ] {
        let rule = RRule::parse(source).unwrap();
        let mut seen = [false; 2];
        for day in jan(1)..jan(29) {
            let b = date(day);
            let mut reduced = rule.clone();
            let d = b.d as i8;
            let len = days_in_month(b.y, b.m).unwrap() as i8;
            let first = day - jan(b.y);
            let last = jan(b.y + 1) - 1 - day;
            let (week, back) = week_numbers(rule.wkst, b.y, day);
            let (l, u) = if rule.freq == Yearly && rule.months.is_empty() {
                (first, last)
            } else {
                (i64::from(d - 1), i64::from(len - d))
            };
            let w = (day % 7) as i8;
            reduce(&mut reduced.months, &[b.m as i8]);
            reduce(&mut reduced.days, &[d, d - len - 1]);
            reduce(&mut reduced.year_days, &[(first + 1) as i16, -(last as i16 + 1)]);
            reduce(&mut reduced.weeks, &[week, back]);
            reduce(&mut reduced.weekdays, &[(0, w), ((l / 7 + 1) as i8, w), (-((u / 7 + 1) as i8), w)]);
            let hit = rule.selects(anchor, b);
            seen[usize::from(hit)] = true;
            assert_eq!(hit, reduced.selects(anchor, b), "{source} day {day}");
        }
        assert_eq!(seen, [true, true], "{source}");
    }
}

#[test]
fn selector_tables_at_capacity() {
    use alloc::string::ToString;

    // Submit every value twice, in descending order, and check both
    // the evaluator's tables and the untouched input.
    let signed = |n: i16| (-n..=-1).chain(1..=n);
    let list = |values: Vec<i16>| {
        let descending = values
            .iter()
            .rev()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(",");
        alloc::format!("{descending},{descending}")
    };
    let text = alloc::format!(
        "bysetpos={};bysecond={};byminute={};byhour={};bymonthday={};bymonth={};byyearday={};byweekno={};byday=su,sa,fr,th,we,tu,mo,su;freq=yearly",
        list(signed(366).collect()), list((0..60).collect()), list((0..60).collect()),
        list((0..24).collect()), list(signed(31).collect()), list((1..=12).collect()),
        list(signed(366).collect()), list(signed(53).collect())
    );
    let r = RRule::parse(&text).unwrap();
    assert_eq!(r.source(), text);
    assert!(r.months.iter().copied().eq(1..=12));
    assert!(r.days.iter().copied().map(i16::from).eq(signed(31)));
    assert!(r.year_days.iter().copied().eq(signed(366)));
    assert!(r.weeks.iter().copied().map(i16::from).eq(signed(53)));
    assert!(r.weekdays.iter().copied().eq((0..7).map(|w| (0, w))));
    assert!(r.hours.iter().copied().eq(0..24));
    assert!(r.minutes.iter().copied().eq(0..60));
    assert!(r.seconds.iter().copied().eq(0..60));
    assert!(r.positions.iter().copied().eq(signed(366)));

    // Ordinal weekdays cannot accompany BYWEEKNO.
    let mut weekdays = Vec::new();
    for n in (-53..=53).rev() {
        for name in ["SU", "SA", "FR", "TH", "WE", "TU", "MO"] {
            let prefix = if n == 0 { String::new() } else { n.to_string() };
            weekdays.push(alloc::format!("{prefix}{name}"));
        }
    }
    let values = weekdays.join(",");
    let text = alloc::format!("FREQ=YEARLY;BYDAY={values},{values},+01MO,-01SU");
    let r = RRule::parse(&text).unwrap();
    assert_eq!(r.source(), text);
    assert!(r
        .weekdays
        .iter()
        .copied()
        .eq((-53..=53).flat_map(|n| (0..7).map(move |w| (n, w)))));
}

#[test]
fn weekday_name_dispatch() {
    // Include all four ASCII case combinations and every other letter pair.
    for a in b'A'..=b'Z' {
        for b in b'A'..=b'Z' {
            let names = [*b"MO", *b"TU", *b"WE", *b"TH", *b"FR", *b"SA", *b"SU"];
            let expected = names.iter().position(|&name| name == [a, b]);
            for first in [a, a.to_ascii_lowercase()] {
                for second in [b, b.to_ascii_lowercase()] {
                    let name = alloc::format!("{}{}", char::from(first), char::from(second));
                    let text = alloc::format!("freq=yearly;byday={name};wkst={name}");
                    let parsed = RRule::parse(&text);
                    if let Some(day) = expected {
                        let rule = parsed.unwrap();
                        assert_eq!(rule.source(), text);
                        assert_eq!(rule.wkst, day as i8);
                        assert_eq!(*rule.weekdays, [(0, day as i8)]);
                        for (prefix, rank) in [("+01", 1), ("-53", -53)] {
                            let value = alloc::format!("{prefix}{name}");
                            let rule =
                                RRule::parse(&alloc::format!("FREQ=YEARLY;BYDAY={value}")).unwrap();
                            assert_eq!(*rule.weekdays, [(rank, day as i8)]);
                            assert!(matches!(
                                RRule::parse(&alloc::format!("FREQ=YEARLY;WKST={value}")),
                                Err(Error::Invalid(_))
                            ));
                        }
                        for prefix in ["0", "+00", "-0", "54", "-54", "001"] {
                            let text = alloc::format!("FREQ=YEARLY;BYDAY={prefix}{name}");
                            assert!(matches!(RRule::parse(&text), Err(Error::Invalid(_))));
                        }
                    } else {
                        assert!(matches!(parsed, Err(Error::Invalid(_))));
                        let text = alloc::format!("FREQ=YEARLY;WKST={name}");
                        assert!(matches!(RRule::parse(&text), Err(Error::Invalid(_))));
                    }
                }
            }
        }
    }
}

#[test]
fn yearly_field_assembly() {
    // All subsets of the eleven optional non-bound fields, rotating
    // FREQ through every slot. Compare real collections and source bytes.
    let options = [
        "interval=17",
        "wkst=su",
        "bymonth=12,1,12",
        "bymonthday=31,-2",
        "byday=we,mo",
        "byhour=23,4",
        "byminute=59,5",
        "bysecond=58,6",
        "byyearday=366,-3",
        "byweekno=53,-4",
        "bysetpos=8,-5",
    ];
    for mask in 0..(1 << options.len()) {
        let has = |i: usize| mask & (1usize << i) != 0;
        for bound in [None, Some("count=42"), Some("until=19700101t000000z")] {
            let mut fields: Vec<_> = options
                .iter()
                .copied()
                .enumerate()
                .filter_map(|(i, v)| has(i).then_some(v))
                .chain(bound)
                .collect();
            for slot in 0..=fields.len() {
                fields.insert(slot, "freq=yearly");
                let text = fields.join(";");
                fields.remove(slot);
                let parsed = RRule::parse(&text);
                if has(10) && !(2..10).any(has) {
                    assert_eq!(parsed.unwrap_err(), Error::Invalid(Reason::PositionAlone));
                    continue;
                }
                let r = parsed.unwrap();
                assert_eq!(r.source(), text);
                assert_eq!(r.freq, Yearly);
                assert!(!r.date_clocks_ignored);
                assert_eq!(r.interval, if has(0) { 17 } else { 1 });
                assert_eq!(r.wkst, if has(1) { 6 } else { 0 });
                assert_eq!(r.count, (bound == Some("count=42")).then_some(42));
                match (bound, r.until) {
                    (Some("until=19700101t000000z"), Some(Until::Utc(t))) => {
                        assert_eq!(t.unix_seconds(), 0)
                    }
                    (None | Some("count=42"), None) => (),
                    _ => panic!("wrong bound for {text}"),
                }
                macro_rules! check_list {
                    ($i:literal,$field:ident,$items:expr) => {
                        if has($i) {
                            assert_eq!(*r.$field, $items);
                        } else {
                            assert!(r.$field.is_empty());
                        }
                    };
                }
                check_list!(2, months, [1, 12]);
                check_list!(3, days, [-2, 31]);
                check_list!(4, weekdays, [(0, 0), (0, 2)]);
                check_list!(5, hours, [4, 23]);
                check_list!(6, minutes, [5, 59]);
                check_list!(7, seconds, [6, 58]);
                check_list!(8, year_days, [-3, 366]);
                check_list!(9, weeks, [-4, 53]);
                check_list!(10, positions, [-5, 8]);
            }
        }
    }
}
