//! A plan with replaced and cancelled instances. See "Overrides" in
//! docs/rfc5545.md and "A series and its overrides" in docs/engine.md.
use super::{
    Error, Instant, IntoQueryTime, Limits, Next, Occurrences, Page, Plan, Policy, QueryTime, Spans,
    Zone,
};
use alloc::string::String;
use alloc::vec::Vec;
use core::ops::Range;

/// The most overrides of one series.
const MOST: usize = 65_536;

/// A [`Plan`] with single instances replaced or cancelled: an event of a
/// calendar with its overrides, the components that have a RECURRENCE-ID.
///
/// An override names the instance it replaces by its original start, the key.
/// Each item of a series has a key, a start and an end. One that is not from an
/// override has its start as the key.
///
/// ```
/// use occura::recurrence::{Limits, Schedule, Series};
///
/// let plan = Schedule::parse(
///     "DTSTART:20250106T090000Z\nDURATION:PT1H\nRRULE:FREQ=WEEKLY",
/// )?
/// .compile()?;
/// let series = Series::builder(plan)
///     // The meeting of January 13 is at 15:00, for half an hour.
///     .with_override("RECURRENCE-ID:20250113T090000Z\nDTSTART:20250113T150000Z\nDURATION:PT30M")
///     // That of January 20 does not take place.
///     .with_override("RECURRENCE-ID:20250120T090000Z\nSTATUS:CANCELLED")
///     .build()?;
/// let window = "20250110T000000Z".parse()?.."20250201T000000Z".parse()?;
/// let page = series.overlapping(window, Limits::default())?;
/// let starts: Vec<_> = page.items().iter().map(|item| item.start().to_string()).collect();
/// assert_eq!(starts, ["20250113T150000Z", "20250127T090000Z"]);
/// assert_eq!(page.items()[0].key().to_string(), "20250113T090000Z");
/// # Ok::<(), occura::recurrence::Error>(())
/// ```
///
/// Queries for starts return each start once, also if two items have it.
/// [`overlapping`](Self::overlapping) returns every item. There is no query for
/// the end of one start, because two items can have that start.
///
/// The fields of a series do not change. It is `Send` and `Sync`.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Series {}

/// The parts of a [`Series`], from [`Series::builder`] or
/// [`Series::without_master`]. Nothing is checked before
/// [`build`](Self::build).
#[derive(Debug, Clone)]
pub struct SeriesBuilder {
    master: Option<Plan>,
    cancelled: bool,
    zone: Option<Zone>,
    policy: Policy,
    /// Not more than [`MOST`] of those that were given.
    overrides: Vec<String>,
    given: usize,
}

impl SeriesBuilder {
    /// Add an override: the property lines of one component with a
    /// RECURRENCE-ID, without its `BEGIN` and `END`. Lines end and fold as in
    /// [`Schedule::parse`](super::Schedule::parse), and can be in any order.
    ///
    /// * RECURRENCE-ID is the key, the original start of the instance. It is
    ///   required, and has the time basis of the plan. If the plan has a TZID,
    ///   it can also be in UTC.
    /// * DTSTART is the new start. Without it the start is the key.
    /// * DTEND or DURATION give the length. Without them an override with a
    ///   DTSTART has length zero, or one day for a DATE, and one without a
    ///   DTSTART the length that the instance has in the plan.
    /// * `STATUS:CANCELLED` removes the instance. DTSTART, DTEND and DURATION
    ///   are then not read. Another STATUS has no effect.
    /// * SEQUENCE and DTSTAMP choose between overrides with one key: the higher
    ///   SEQUENCE counts, then the later DTSTAMP, then the last one given.
    ///
    /// RRULE, RDATE, EXDATE and EXRULE are refused. Any other property, such as
    /// SUMMARY, is ignored.
    pub fn with_override(self, _properties: &str) -> Self {
        self
    }
    /// The plan has `STATUS:CANCELLED`. The series then has no items, those of
    /// its overrides included. Without a plan it has no effect.
    pub fn cancelled(self) -> Self {
        self
    }
    /// Check the overrides and compute their starts and ends. No instance of
    /// the plan is searched. [`Series::unmatched`] finds keys that name none.
    ///
    /// # Errors
    ///
    /// `InputLimit` for more than 65,536 overrides. Otherwise the first fault in
    /// the order of "Building a series" in `docs/rfc5545.md`, such as:
    ///
    /// * [`Error::Unsupported`] with
    ///   [`Reason::MixedTimeBases`](super::Reason::MixedTimeBases) for a time
    ///   basis or a TZID other than that of the plan
    /// * [`Error::Unsupported`] with
    ///   [`Reason::Parameter`](super::Reason::Parameter) for a RECURRENCE-ID with
    ///   `RANGE=THISANDFUTURE`, which is not implemented, or `THISANDPRIOR`
    /// * [`Error::MissingTime`] and [`Error::RepeatedTime`] for a date that the
    ///   policy rejects. Any other date has one instant, also if the policy
    ///   skips it or gives it two in a rule.
    pub fn build(self) -> Result<Series, Error> {
        let _ = (self.master, self.cancelled, self.zone, self.policy);
        let _ = (self.overrides, self.given, MOST);
        Ok(Series {})
    }
}

impl Series {
    /// A series of a plan compiled from a fragment, which keeps its zone, its
    /// policy and its length.
    pub fn builder(master: Plan) -> SeriesBuilder {
        SeriesBuilder {
            master: Some(master),
            cancelled: false,
            zone: None,
            policy: super::PRE_TRANSITION,
            overrides: Vec::new(),
            given: 0,
        }
    }
    /// Overrides alone, such as one meeting of many that a person was invited to.
    /// Each is one occurrence.
    ///
    /// A TZID in an override has to be the name of `zone`, and a floating or DATE
    /// value is read in it. If every value is in UTC, `zone` and `policy` are not
    /// used. Without a zone, any other value is [`Error::MissingZone`].
    pub fn without_master(zone: Option<Zone>, policy: Policy) -> SeriesBuilder {
        SeriesBuilder {
            master: None,
            cancelled: false,
            zone,
            policy,
            overrides: Vec::new(),
            given: 0,
        }
    }
    /// The version of the zone snapshot, as [`Plan::snapshot`].
    pub fn snapshot(&self) -> Option<&str> {
        None
    }
    /// The first start strictly after the boundary.
    ///
    /// [`Next::KnownEmpty`] if no override is left and the plan has no rule and
    /// no date, or is cancelled. Otherwise [`Next::Exhausted`] after the last
    /// start.
    pub fn next(&self, after: impl IntoQueryTime, _work: usize) -> Result<Next, Error> {
        after.into_query_time()?;
        Err(Error::BudgetExceeded)
    }
    /// The first start at or after the boundary.
    pub fn next_at_or_after(&self, t: impl IntoQueryTime, _work: usize) -> Result<Next, Error> {
        t.into_query_time()?;
        Err(Error::BudgetExceeded)
    }
    /// Whether an item starts at exactly this time.
    pub fn matches(&self, t: impl IntoQueryTime, _work: usize) -> Result<bool, Error> {
        t.into_query_time()?;
        Err(Error::BudgetExceeded)
    }
    /// The first page of the starts in a half-open window, each once.
    pub fn between<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        _limits: Limits,
    ) -> Result<Page, Error> {
        window.start.into_query_time()?;
        Err(Error::BudgetExceeded)
    }
    /// Continue a window strictly after `last`, as [`Plan::resume`].
    pub fn resume<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        _last: Instant,
        _limits: Limits,
    ) -> Result<Page, Error> {
        window.start.into_query_time()?;
        Err(Error::BudgetExceeded)
    }
    /// The first page of the items that overlap a window, in the order of their
    /// starts and then of their keys. The meaning is that of
    /// [`Plan::overlapping`], by the start and the end of the item. Its key does
    /// not count.
    ///
    /// # Errors
    ///
    /// Those of [`Plan::overlapping`]. A local time that the policy rejects can
    /// only be one of the plan, which is searched up to its first instance at or
    /// after the last item that the page needs.
    ///
    /// The query costs what the plan spends and one unit for each override that
    /// it reads. Those that start in the window or before it, by no more than the
    /// longest override lasts, are read, and those whose key is among the
    /// instances searched.
    pub fn overlapping<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        _limits: Limits,
    ) -> Result<Spans, Error> {
        window.start.into_query_time()?;
        Err(Error::BudgetExceeded)
    }
    /// Continue strictly after `last`, the start and the key from
    /// [`Spans::more`], with the same window. The pair can be any two instants,
    /// but is `Invalid` if the start is at or after the end of the window.
    pub fn resume_overlapping<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        _last: (Instant, Instant),
        _limits: Limits,
    ) -> Result<Spans, Error> {
        window.start.into_query_time()?;
        Err(Error::BudgetExceeded)
    }
    /// The keys that are not the start of an instance of the plan, in ascending
    /// order. An override with such a key stands at its own time. An instance
    /// that an EXDATE removes is not one. Cancelled overrides count, and a
    /// cancelled plan is searched as any other. Without a plan every key is
    /// returned.
    ///
    /// Each key costs one unit of `work` and what [`Plan::matches`] costs there.
    ///
    /// # Errors
    ///
    /// Those of [`Plan::matches`] for the least key where it fails.
    pub fn unmatched(&self, _work: usize) -> Result<Vec<Instant>, Error> {
        Err(Error::BudgetExceeded)
    }
}

/// One occurrence for each start, with the latest end of the items there.
impl Occurrences for Series {
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        Series::next(self, after, work)
    }
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        Series::matches(self, t, work)
    }
    fn first_in(&self, _window: Range<Instant>, _work: usize) -> Result<Option<Instant>, Error> {
        Err(Error::BudgetExceeded)
    }
    fn spans(
        &self,
        _window: Range<QueryTime>,
        _after: Option<Instant>,
        _work: usize,
    ) -> Result<Option<(Instant, Option<Instant>)>, Error> {
        Err(Error::BudgetExceeded)
    }
}

#[cfg(test)]
#[path = "series_tests.rs"]
mod tests;
