//! Nominal times of a Temporal `ScheduleSpec`. See docs/temporal.md.
//!
//! A spec is the union of its calendars and intervals, within its inclusive
//! bounds, minus its exclusion calendars. Jitter is not represented.
//!
//! ```
//! use occura::recurrence::temporal::{Calendar, Field, Interval, Range, Spec};
//! use occura::recurrence::{Instant, Next};
//!
//! // 09:30 on weekdays and every six hours, except on 25 December.
//! let weekdays = Calendar::daily()
//!     .with(Field::Hour, &[Range::value(9)])?
//!     .with(Field::Minute, &[Range::value(30)])?
//!     .with(Field::DayOfWeek, &[Range::span(1, 5)])?;
//! let christmas = Calendar::daily()
//!     .with(Field::Hour, &[Range::span(0, 23)])?
//!     .with(Field::Minute, &[Range::span(0, 59)])?
//!     .with(Field::DayOfMonth, &[Range::value(25)])?
//!     .with(Field::Month, &[Range::value(12)])?;
//! let spec = Spec::new()
//!     .calendar(weekdays)?
//!     .interval(Interval::new(6 * 3600, 0)?)?
//!     .exclude(christmas)?;
//! let plan = spec.compile()?;
//! let after: Instant = "20251224T180000Z".parse()?;
//! assert_eq!(plan.next(after, 1_000)?, Next::At("20251226T000000Z".parse()?));
//! # Ok::<(), occura::recurrence::Error>(())
//! ```
#[cfg(test)]
mod tests;

use super::calendar::{jan, DAY, END};
use super::cron::fields::{DayRule, Dom, Dow, Fields, FIRST_YEAR};
use super::cron::Labels;
use super::{
    Error, Instant, Limits, LocalDateTime, Next, Page, Policy, Reason, Zone, LITERAL_CLOCK,
};
use alloc::boxed::Box;
use alloc::collections::binary_heap::{BinaryHeap, PeekMut};
use alloc::string::String;
use alloc::vec::Vec;
use core::cmp::Reverse;
use core::ops;

/// Ranges per field, and calendars, intervals or exclusions per spec.
const MAX_LEN: usize = 1024;
const MAX_COMMENT: usize = 200;
const UNIX_EPOCH: i64 = jan(1970) * DAY;
/// Exclusive bound of the domain, and of the labels an inclusion matches.
const HORIZON: i64 = jan(2101) * DAY;

/// Values `start`, `start + step`, … up to `end`, as in the protobuf
/// message. `Calendar::with` validates the numbers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Range {
    start: i32,
    end: i32,
    step: i32,
}

impl Range {
    /// A range of raw protobuf values. An `end` of zero below `start` means
    /// `start`, and a `step` of zero means one.
    pub const fn new(start: i32, end: i32, step: i32) -> Self {
        Self { start, end, step }
    }
    /// The single value `v`, with `end` and `step` unset.
    pub const fn value(v: i32) -> Self {
        Self::new(v, 0, 0)
    }
    /// Every value from `start` through `end`, with `step` unset.
    pub const fn span(start: i32, end: i32) -> Self {
        Self::new(start, end, 0)
    }
    /// The first value, as supplied.
    pub const fn start(&self) -> i32 {
        self.start
    }
    /// The inclusive end, as supplied.
    pub const fn end(&self) -> i32 {
        self.end
    }
    /// The step, as supplied.
    pub const fn step(&self) -> i32 {
        self.step
    }

    /// The selected values, if the range is valid for a field.
    fn values(self, field: Field) -> Result<impl Iterator<Item = i32>, Error> {
        let allowed = field.values();
        if !allowed.contains(&self.start) {
            return Err(Error::Invalid(Reason::TemporalRangeStart));
        }
        if self.end != 0 && !(self.start..=*allowed.end()).contains(&self.end) {
            return Err(Error::Invalid(Reason::TemporalRangeEnd));
        }
        let step =
            usize::try_from(self.step).map_err(|_| Error::Invalid(Reason::TemporalRangeStep))?;
        Ok((self.start..=self.end.max(self.start)).step_by(step.max(1)))
    }
}

/// A calendar field.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Field {
    /// 0 through 59.
    Second,
    /// 0 through 59.
    Minute,
    /// 0 through 23.
    Hour,
    /// 1 through 31. Days beyond the length of a month never match in it.
    DayOfMonth,
    /// 1 through 12.
    Month,
    /// 2000 through 2100. An empty list selects every year.
    Year,
    /// 0 through 6 with 0 = Sunday.
    DayOfWeek,
}

impl Field {
    const COUNT: usize = 7;

    fn values(self) -> ops::RangeInclusive<i32> {
        match self {
            Self::Second | Self::Minute => 0..=59,
            Self::Hour => 0..=23,
            Self::DayOfMonth => 1..=31,
            Self::Month => 1..=12,
            Self::Year => 2000..=2100,
            Self::DayOfWeek => 0..=6,
        }
    }
}

/// A set of local civil labels: those for which every field matches. Day of
/// month and day of week are conjoined.
///
/// Equality and hashing use the ranges and comment as supplied.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Calendar {
    /// Ranges as supplied, indexed by `Field`.
    ranges: [Vec<Range>; Field::COUNT],
    comment: String,
    /// Determined by `ranges`.
    fields: Fields,
}

impl Calendar {
    /// Every field empty. An empty year list selects every year, and any
    /// other empty field selects nothing, so this calendar never matches.
    pub fn new() -> Self {
        Self {
            ranges: Default::default(),
            comment: String::new(),
            fields: Fields {
                seconds: 0,
                minutes: 0,
                hours: 0,
                months: 0,
                years: None,
                dom: Dom::default(),
                dow: Dow::default(),
                rule: DayRule::All,
            },
        }
    }
    /// Midnight every day: the defaults that Temporal SDKs apply to unset
    /// fields.
    pub fn daily() -> Self {
        let mut calendar = Self::new();
        for (field, range) in [
            (Field::Second, Range::value(0)),
            (Field::Minute, Range::value(0)),
            (Field::Hour, Range::value(0)),
            (Field::DayOfMonth, Range::span(1, 31)),
            (Field::Month, Range::span(1, 12)),
            (Field::DayOfWeek, Range::span(0, 6)),
        ] {
            calendar = calendar.with(field, &[range]).expect("valid defaults");
        }
        calendar
    }
    /// Replace the ranges of one field.
    ///
    /// # Errors
    ///
    /// `Invalid` when a range's `start` is outside the field's values, when
    /// its `end` is not zero and is below `start` or above the field's
    /// maximum, or when its `step` is negative. `InputLimit` for more than
    /// 1,024 ranges.
    pub fn with(mut self, field: Field, ranges: &[Range]) -> Result<Self, Error> {
        if ranges.len() > MAX_LEN {
            return Err(Error::InputLimit);
        }
        // Years count from the first year of the shared field set.
        let base = if field == Field::Year { FIRST_YEAR } else { 0 };
        let mut bits = [0u64; 4];
        for range in ranges {
            for v in range.values(field)? {
                let i = (v - base) as usize;
                bits[i / 64] |= 1 << (i % 64);
            }
        }
        let f = &mut self.fields;
        match field {
            Field::Second => f.seconds = bits[0],
            Field::Minute => f.minutes = bits[0],
            Field::Hour => f.hours = bits[0] as u32,
            Field::DayOfMonth => f.dom.days = bits[0] as u32,
            Field::Month => f.months = bits[0] as u16,
            Field::Year => f.years = (!ranges.is_empty()).then_some(bits),
            Field::DayOfWeek => f.dow.days = bits[0] as u8,
        }
        self.ranges[field as usize] = ranges.to_vec();
        Ok(self)
    }
    /// Replace the comment.
    ///
    /// # Errors
    ///
    /// `Invalid` for a comment longer than 200 bytes.
    pub fn with_comment(mut self, comment: &str) -> Result<Self, Error> {
        if comment.len() > MAX_COMMENT {
            return Err(Error::Invalid(Reason::TemporalComment));
        }
        self.comment = comment.into();
        Ok(self)
    }
    /// The ranges of a field as supplied, not normalized.
    pub fn ranges(&self, field: Field) -> &[Range] {
        &self.ranges[field as usize]
    }
    /// The comment, empty unless supplied.
    pub fn comment(&self) -> &str {
        &self.comment
    }
    /// Whether the wall-clock label matches every field. The bound that a
    /// spec puts on its inclusions does not apply here.
    pub fn matches_local(&self, label: LocalDateTime) -> bool {
        self.fields.matches(label.0)
    }

    /// Whether some field other than the year is empty.
    fn never(&self) -> bool {
        let f = &self.fields;
        f.seconds == 0
            || f.minutes == 0
            || f.hours == 0
            || f.dom.days == 0
            || f.months == 0
            || f.dow.days == 0
    }
}

impl Default for Calendar {
    fn default() -> Self {
        Self::new()
    }
}

/// The instants `n × every + phase` in Unix seconds, for every integer `n`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Interval {
    every: u64,
    phase: u64,
}

impl Interval {
    /// A period and a phase in whole seconds.
    ///
    /// # Errors
    ///
    /// `Invalid` unless `every ≥ 1` and `phase < every`. `OutOfRange` for a
    /// period longer than the time axis, years 0001 through 9999.
    pub fn new(every: u64, phase: u64) -> Result<Self, Error> {
        if every == 0 {
            return Err(Error::Invalid(Reason::TemporalZeroInterval));
        }
        if phase >= every {
            return Err(Error::Invalid(Reason::TemporalIntervalPhase));
        }
        if every > END as u64 {
            return Err(Error::OutOfRange);
        }
        Ok(Self { every, phase })
    }
    /// The period in seconds.
    pub const fn every(&self) -> u64 {
        self.every
    }
    /// The phase in seconds, below the period.
    pub const fn phase(&self) -> u64 {
        self.phase
    }

    /// Seconds from `t` to the next member at or after it. All terms are at
    /// most the length of the time axis.
    fn wait(self, t: Instant) -> i64 {
        (self.phase as i64 - t.unix_seconds()).rem_euclid(self.every as i64)
    }
    fn matches(self, t: Instant) -> bool {
        self.wait(t) == 0
    }
    fn first_in(self, window: &ops::Range<Instant>) -> Option<Instant> {
        let t = window.start.0.checked_add(self.wait(window.start))?;
        (t < window.end.0).then_some(Instant(t))
    }
}

/// The next hit and the period of each interval in a merge, least first.
type Hits = BinaryHeap<Reverse<(Instant, u64)>>;

/// Move the intervals whose next hit is `t` past it. If two of them meet at
/// `t` and one period divides the other, the longer one has no hits of its
/// own from there on and leaves the merge. That covers repeated intervals.
fn advance(hits: &mut Hits, t: Instant) {
    let mut shortest = None;
    while let Some(mut top) = hits.peek_mut() {
        let Reverse((hit, every)) = *top;
        if hit != t {
            break;
        }
        if shortest.is_some_and(|s| every % s == 0) {
            PeekMut::pop(top);
        } else {
            shortest = shortest.or(Some(every));
            top.0 .0 = Instant(t.0 + every as i64);
        }
    }
}

/// The time-selection part of a `ScheduleSpec`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub struct Spec {
    calendars: Vec<Calendar>,
    intervals: Vec<Interval>,
    exclusions: Vec<Calendar>,
    start: Option<Instant>,
    end: Option<Instant>,
}

fn push<T>(list: &mut Vec<T>, item: T) -> Result<(), Error> {
    if list.len() >= MAX_LEN {
        return Err(Error::InputLimit);
    }
    list.push(item);
    Ok(())
}

impl Spec {
    /// A spec without members or bounds. It is empty.
    pub fn new() -> Self {
        Self::default()
    }
    /// Add a calendar. More than 1,024 is `InputLimit`.
    pub fn calendar(mut self, c: Calendar) -> Result<Self, Error> {
        push(&mut self.calendars, c)?;
        Ok(self)
    }
    /// Add an interval. More than 1,024 is `InputLimit`.
    pub fn interval(mut self, i: Interval) -> Result<Self, Error> {
        push(&mut self.intervals, i)?;
        Ok(self)
    }
    /// Remove the instants that a calendar matches. More than 1,024
    /// exclusions is `InputLimit`.
    pub fn exclude(mut self, c: Calendar) -> Result<Self, Error> {
        push(&mut self.exclusions, c)?;
        Ok(self)
    }
    /// Set the inclusive start. Without one it is 1970-01-01T00:00:00Z.
    pub fn starting(mut self, t: Instant) -> Self {
        self.start = Some(t);
        self
    }
    /// Set the inclusive end. Nothing occurs after 2100-12-31T23:59:59Z
    /// even if the end is later.
    pub fn ending(mut self, t: Instant) -> Self {
        self.end = Some(t);
        self
    }
    /// The included calendars, in the order supplied.
    pub fn calendars(&self) -> &[Calendar] {
        &self.calendars
    }
    /// The included intervals, in the order supplied.
    pub fn intervals(&self) -> &[Interval] {
        &self.intervals
    }
    /// The excluded calendars, in the order supplied.
    pub fn exclusions(&self) -> &[Calendar] {
        &self.exclusions
    }
    /// The start as supplied.
    pub fn start(&self) -> Option<Instant> {
        self.start
    }
    /// The end as supplied.
    pub fn end(&self) -> Option<Instant> {
        self.end
    }
    /// Evaluate calendar labels as UTC instants. The plan keeps its own copy
    /// of what it evaluates, here and in `compile_in`.
    pub fn compile(&self) -> Result<SpecPlan, Error> {
        Ok(self.plan(None, LITERAL_CLOCK))
    }
    /// Evaluate calendar labels in a zone. `None` selects `LITERAL_CLOCK`.
    /// The policy applies to inclusions and exclusions alike. Intervals and
    /// bounds do not depend on the zone.
    /// Calendars match labels and intervals count seconds, so
    /// `Policy::sub_daily` is ignored.
    pub fn compile_in(&self, zone: Zone, policy: Option<Policy>) -> Result<SpecPlan, Error> {
        Ok(self.plan(Some(zone), policy.unwrap_or(LITERAL_CLOCK)))
    }
    fn plan(&self, zone: Option<Zone>, policy: Policy) -> SpecPlan {
        let end = self.end.map_or(HORIZON, |t| HORIZON.min(t.0 + 1));
        // A calendar that never matches would otherwise be searched day by
        // day up to the bound.
        let fields = |calendars: &[Calendar]| {
            calendars
                .iter()
                .map(|c| (!c.never()).then(|| c.fields.clone()))
                .collect()
        };
        SpecPlan {
            calendars: fields(&self.calendars),
            intervals: self.intervals.as_slice().into(),
            exclusions: fields(&self.exclusions),
            zone,
            policy,
            domain: self.start.unwrap_or(Instant(UNIX_EPOCH))..Instant(end),
        }
    }
}

/// Immutable query state for one spec, zone and policy. It owns its data and
/// can outlive the spec.
///
/// A query charges one work unit for every calendar, interval or exclusion
/// that it queries, and passes its remaining budget to that query. It
/// returns `BudgetExceeded` when the budget runs out.
#[derive(Debug, Clone)]
pub struct SpecPlan {
    /// The fields of each calendar, or `None` for one that never matches.
    calendars: Box<[Option<Fields>]>,
    intervals: Box<[Interval]>,
    /// As `calendars`.
    exclusions: Box<[Option<Fields>]>,
    zone: Option<Zone>,
    policy: Policy,
    /// Half-open, and empty if the spec ends before it starts.
    domain: ops::Range<Instant>,
}

impl SpecPlan {
    /// The occurrences of one calendar for labels below `bound`.
    fn member<'a>(&'a self, calendar: &'a Option<Fields>, bound: i64) -> Option<Labels<'a>> {
        let fields = calendar.as_ref()?;
        Some(Labels::new(fields, self.zone.as_ref(), self.policy, bound))
    }
    /// The least occurrence strictly after `after`. A spec with no calendar
    /// and no interval is `KnownEmpty`.
    pub fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        if self.calendars.is_empty() && self.intervals.is_empty() {
            return Ok(Next::KnownEmpty);
        }
        Ok(self
            .first_in_window(Instant(after.0 + 1)..self.domain.end, work)?
            .map_or(Next::Exhausted, Next::At))
    }
    /// Whether `t` is an occurrence.
    pub fn matches(&self, t: Instant, mut work: usize) -> Result<bool, Error> {
        Ok(self.domain.contains(&t)
            && self.included(t, &mut work)?
            && !self.excluded(t, &mut work)?)
    }
    /// Occurrences in the half-open window, at most `limits.items`.
    pub fn between(&self, window: ops::Range<Instant>, limits: Limits) -> Result<Page, Error> {
        if window.start > window.end || limits.items == 0 {
            return Err(Error::Invalid(Reason::RangeOrPageSize));
        }
        if limits.items > 65536 {
            return Err(Error::InputLimit);
        }
        let mut work = limits.work;
        // One more than the page holds, to learn whether more follow.
        let want = limits.items + 1;
        let mut items: Vec<Instant> = Vec::new();
        let mut window = window.start.max(self.domain.start)..window.end.min(self.domain.end);
        // Hits of the calendars, and the next hit of each interval.
        let mut batch: Vec<Instant> = Vec::new();
        let mut hits = Hits::new();
        while items.len() < want && !window.is_empty() {
            // Every inclusion reports its first hits in the window. Below
            // `known`, the batch and the intervals then hold all of them.
            let need = (want - items.len()).min(65536);
            let mut known = window.end;
            batch.clear();
            let mut full = 2 * need;
            for calendar in &self.calendars {
                Self::charge(&mut work)?;
                let Some(plan) = self.member(calendar, HORIZON) else {
                    continue;
                };
                let limits = Limits { work, items: need };
                let page = plan.between(window.clone(), limits)?;
                if let Some(last) = page.more {
                    known = known.min(Instant(last.0 + 1));
                }
                batch.extend(page.items);
                if batch.len() > full {
                    batch.sort_unstable();
                    batch.dedup();
                    // The most candidates that this round can consume. Each
                    // one costs at least a unit if there are exclusions.
                    batch.truncate(if self.exclusions.is_empty() {
                        want - items.len()
                    } else {
                        work.saturating_add(1)
                    });
                    full = 2 * batch.len().max(need);
                }
            }
            batch.sort_unstable();
            batch.dedup();
            hits.clear();
            for interval in &self.intervals {
                Self::charge(&mut work)?;
                if let Some(t) = interval.first_in(&window) {
                    // The hit that follows the first `need` of them.
                    known = known.min(Instant(t.0 + need as i64 * interval.every as i64));
                    hits.push(Reverse((t, interval.every)));
                }
            }
            let mut batch = batch.iter().copied().peekable();
            while items.len() < want {
                let interval = hits.peek().map(|&Reverse((t, _))| t);
                let Some(t) = batch.peek().copied().into_iter().chain(interval).min() else {
                    break;
                };
                if t >= known {
                    break;
                }
                batch.next_if_eq(&t);
                advance(&mut hits, t);
                if !self.excluded(t, &mut work)? {
                    items.push(t);
                }
            }
            window.start = known;
        }
        let more = if items.len() > limits.items {
            items.pop();
            items.last().copied()
        } else {
            None
        };
        Ok(Page { items, more })
    }
    /// Continue a page strictly after its last item.
    pub fn resume(
        &self,
        window: ops::Range<Instant>,
        last: Instant,
        limits: Limits,
    ) -> Result<Page, Error> {
        if !window.contains(&last) {
            return Err(Error::Invalid(Reason::Cursor));
        }
        self.between(Instant(last.0 + 1)..window.end, limits)
    }
    pub(super) fn first_in_window(
        &self,
        window: ops::Range<Instant>,
        mut work: usize,
    ) -> Result<Option<Instant>, Error> {
        self.first(window, &mut work)
    }

    fn charge(work: &mut usize) -> Result<(), Error> {
        *work = work.checked_sub(1).ok_or(Error::BudgetExceeded)?;
        Ok(())
    }
    /// The least occurrence in the window, clipped to the domain.
    fn first(
        &self,
        window: ops::Range<Instant>,
        work: &mut usize,
    ) -> Result<Option<Instant>, Error> {
        let mut window = window.start.max(self.domain.start)..window.end.min(self.domain.end);
        while !window.is_empty() {
            let Some(t) = self.first_included(&window, work)? else {
                break;
            };
            if !self.excluded(t, work)? {
                return Ok(Some(t));
            }
            window.start = Instant(t.0 + 1);
        }
        Ok(None)
    }
    /// The least instant in the window that an inclusion yields.
    fn first_included(
        &self,
        window: &ops::Range<Instant>,
        work: &mut usize,
    ) -> Result<Option<Instant>, Error> {
        let mut best: Option<Instant> = None;
        let mut offer = |hit: Option<Instant>| {
            if let Some(t) = hit {
                best = Some(best.map_or(t, |b| b.min(t)));
            }
        };
        for calendar in &self.calendars {
            Self::charge(work)?;
            if let Some(plan) = self.member(calendar, HORIZON) {
                offer(plan.first_in_window(window.clone(), *work)?);
            }
        }
        for interval in &self.intervals {
            Self::charge(work)?;
            offer(interval.first_in(window));
        }
        Ok(best)
    }
    fn included(&self, t: Instant, work: &mut usize) -> Result<bool, Error> {
        if self.any(&self.calendars, HORIZON, t, work)? {
            return Ok(true);
        }
        for interval in &self.intervals {
            Self::charge(work)?;
            if interval.matches(t) {
                return Ok(true);
            }
        }
        Ok(false)
    }
    fn excluded(&self, t: Instant, work: &mut usize) -> Result<bool, Error> {
        self.any(&self.exclusions, END, t, work)
    }
    /// Whether some calendar has a label below `bound` that resolves to `t`.
    fn any(
        &self,
        calendars: &[Option<Fields>],
        bound: i64,
        t: Instant,
        work: &mut usize,
    ) -> Result<bool, Error> {
        for calendar in calendars {
            Self::charge(work)?;
            if let Some(plan) = self.member(calendar, bound) {
                if plan.matches(t, *work)? {
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }
}
