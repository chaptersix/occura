//! The compiled plan of the public API. It holds a [`query::Plan`], which
//! evaluates the queries, and passes each call on.
use super::{
    length::{End, Ends, Span},
    query, Basis, Error, Instant, Length, Limits, Next, Page, Policy, Schedule, Zone,
};
use alloc::boxed::Box;
use core::{fmt, ops::Range};

/// Immutable validated query state. Explicit additions and exceptions are
/// resolved once. Rule candidates are generated on demand.
///
/// Results are a function of the fragment, the zone snapshot and the policy.
/// A cursor or stored occurrence does not record which snapshot produced it,
/// and a different snapshot can map the same local time to another instant.
/// Callers who persist either must store [`Plan::snapshot`] beside it and
/// recompute when the version changes. [`Plan::resume`] does not check this.
/// [`Plan::next_page`] does, with a [`Cursor`](super::Cursor) that names it.
///
/// A plan owns its schedule and zone snapshot, so it can outlive the values
/// it was compiled from. It is immutable, `Send` and `Sync`. Share one plan
/// behind the pointer of your choice, such as `Arc`.
///
/// ```
/// use occura::recurrence::{Error, Plan, Schedule};
///
/// fn load(text: &str) -> Result<Plan, Error> {
///     Schedule::parse(text)?.compile()
/// }
/// let plan = load("DTSTART:20250101T090000Z\nRRULE:FREQ=DAILY")?;
/// assert!(plan.contains(occura::recurrence::Instant::utc(2025, 1, 2, 9, 0, 0)?)?);
/// # Ok::<(), Error>(())
/// ```
#[derive(Clone)]
pub struct Plan(pub(super) query::Plan);

// Print the fields of the plan, not the wrapper.
impl fmt::Debug for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl Schedule {
    /// Compile a UTC fragment. Use compile_in for a TZID fragment.
    /// The plan keeps its own copy of the schedule.
    pub fn compile(&self) -> Result<Plan, Error> {
        self.plan().and_then(Plan::new)
    }
    /// Compile a TZID, floating or DATE fragment in a zone.
    /// The plan takes the zone and keeps its own copy of the schedule.
    ///
    /// # Sub-daily rules at DST changes
    ///
    /// By default, SECONDLY, MINUTELY and HOURLY rules step through local
    /// clock labels, then resolve each label with the policy. They do not
    /// step in elapsed time, so a DST change can merge or omit occurrences
    /// without an error.
    /// Under [`PRE_TRANSITION`] in `America/New_York`:
    ///
    /// * `DTSTART;TZID=America/New_York:20240310T010000` with
    ///   `RRULE:FREQ=MINUTELY;INTERVAL=30;COUNT=6` returns four instants:
    ///   06:00, 06:30, 07:00 and 07:30 UTC. The missing labels 02:00 and
    ///   02:30 resolve to the same instants as 03:00 and 03:30, and each
    ///   still consumes one COUNT.
    /// * `DTSTART;TZID=America/New_York:20241102T230000` with
    ///   `RRULE:FREQ=HOURLY` returns 03:00, 04:00, 05:00 and then 07:00 UTC
    ///   on 3 November. The second 01:00, at 06:00 UTC, is not produced.
    ///
    /// [`LITERAL_CLOCK`](super::LITERAL_CLOCK) returns every instant in both
    /// examples. A repeated label still spends one COUNT and yields two
    /// instants, so the hourly rule with `COUNT=5` returns six. Longer steps
    /// are not evenly spaced across a change.
    ///
    /// # Elapsed time
    ///
    /// For "every 30 minutes" in real time, pass [`Policy::elapsed`], such as
    /// `PRE_TRANSITION.elapsed()`. The examples then return 06:00, 06:30,
    /// 07:00, 07:30, 08:00 and 08:30 UTC, and 03:00 through 07:00 UTC without
    /// a gap. In this mode:
    ///
    /// * The rule steps from the instant that DTSTART resolves to. The BY
    ///   parts test the local reading at each step, so `BYHOUR=1` selects
    ///   both hours of a fold and `BYHOUR=2` nothing on the day of the gap.
    ///   A DTSTART moved by a gap is tested at its new reading.
    /// * COUNT counts the selected instants, and UNTIL includes its instant.
    ///   A floating UNTIL resolves with the policy, as DTSTART does.
    /// * RDATE, EXDATE and DAILY through YEARLY rules are unaffected.
    ///
    /// # Errors
    ///
    /// In elapsed time, [`Error::Unsupported`] with
    /// [`Reason::ElapsedSelector`] for a BY part finer than FREQ, such as
    /// HOURLY with BYMINUTE, and with [`Reason::ElapsedInstant`] if the
    /// policy resolves DTSTART or a floating UNTIL to no instant or to two.
    ///
    /// A DTEND is resolved last. It can return [`Error::MissingTime`] and
    /// [`Error::RepeatedTime`] as DTSTART can, and is [`Error::Invalid`] if
    /// its instant is not later than that of DTSTART.
    ///
    /// [`PRE_TRANSITION`]: super::PRE_TRANSITION
    /// [`Reason::ElapsedSelector`]: super::Reason::ElapsedSelector
    /// [`Reason::ElapsedInstant`]: super::Reason::ElapsedInstant
    pub fn compile_in(&self, zone: Zone, policy: Policy) -> Result<Plan, Error> {
        self.plan_in(zone, policy).and_then(Plan::new)
    }
}

impl Plan {
    /// Resolve the end that the schedule gives, after everything else in it.
    fn new(plan: query::Plan) -> Result<Self, Error> {
        let mut plan = Self(plan);
        let schedule = &plan.0.schedule;
        if let (Some(start), Some(end)) = (schedule.start, schedule.end.as_deref()) {
            let span = end.span(start, plan.ends())?;
            plan.set_length(span);
        }
        Ok(plan)
    }
    fn set_length(&mut self, span: Span) {
        self.0.schedule.end = Some(Box::new(End::After(span)));
    }
    /// The written or attached length.
    fn length(&self) -> Option<Span> {
        match self.0.schedule.end.as_deref() {
            Some(&End::After(span)) => Some(span),
            // `new` has resolved a DTEND.
            Some(End::At(_)) | None => None,
        }
    }
    fn ends(&self) -> Ends<'_> {
        Ends {
            zone: self.0.zone.as_ref(),
            policy: self.0.policy,
            date: self.0.schedule.basis == Basis::Date,
        }
    }
    /// The version of the zone snapshot this plan was compiled with, or
    /// `None` without a zone. Store it beside persisted cursors and
    /// occurrences, and recompute them when it changes.
    pub fn snapshot(&self) -> Option<&str> {
        self.0.zone.as_ref().map(Zone::version)
    }
    pub fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        self.0.next(after, work)
    }
    pub(crate) fn successor(&self, lo: i64, work: usize) -> Result<Next, Error> {
        self.0.successor(lo, work)
    }
    pub(super) fn first_in_window(
        &self,
        window: Range<Instant>,
        work: usize,
    ) -> Result<Option<Instant>, Error> {
        self.0.first_in_window(window, work)
    }
    pub fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        self.0.matches(t, work)
    }
    pub fn between(&self, window: Range<Instant>, limits: Limits) -> Result<Page, Error> {
        self.0.between(window, limits)
    }
    /// Continue a window strictly after `last`, the cursor from [`Page::more`].
    /// Use the same window and a plan with the same [`Plan::snapshot`].
    ///
    /// A rule with COUNT is counted from DTSTART again. Where the engine cannot
    /// skip the prefix before the cursor by arithmetic, each call spends
    /// `limits.work` on it, and reading such a series in pages costs roughly
    /// the number of pages times the prefix. To avoid this, page with
    /// [`Plan::first_page`] and [`Plan::next_page`], except for filtered rules
    /// in elapsed time. Otherwise prefer large pages, with a work limit that
    /// covers the history before the last page.
    pub fn resume(
        &self,
        window: Range<Instant>,
        last: Instant,
        limits: Limits,
    ) -> Result<Page, Error> {
        self.0.resume(window, last, limits)
    }
    pub(crate) fn page(&self, lo: i64, hi: i64, limits: Limits) -> Result<Page, Error> {
        self.0.page(lo, hi, limits)
    }
    /// This plan with a length for its occurrences. It changes no start. Read
    /// the end of an occurrence with [`Plan::end_of`].
    ///
    /// ```
    /// use occura::recurrence::{Instant, Length, Schedule};
    ///
    /// let plan = Schedule::parse("DTSTART:20250101T220000Z\nRRULE:FREQ=DAILY")?.compile()?;
    /// let plan = plan.lasting(Length::exact(10 * 3600))?;
    /// let start = Instant::utc(2025, 1, 5, 22, 0, 0)?;
    /// assert_eq!(plan.end_of(start, 1_000)?, Some(Instant::utc(2025, 1, 6, 8, 0, 0)?));
    /// # Ok::<(), occura::recurrence::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// `Invalid` if the plan has a length already, also from DTEND or
    /// DURATION, if a DATE schedule gets seconds, or if the length is zero.
    /// `OutOfRange` for a length of more than 315,537,897,599 seconds, with
    /// 86,400 for each day.
    pub fn lasting(mut self, length: Length) -> Result<Self, Error> {
        let span = length.attach(self.length(), self.ends().date)?;
        self.set_length(span);
        Ok(self)
    }
    /// The end of the occurrence that starts at `start`, or `None` if none
    /// does. It is exclusive, and equals `start` for an occurrence of length
    /// zero. Without a DTEND, a DURATION or an attached length, a DATE
    /// occurrence lasts one day and any other has length zero.
    ///
    /// # Errors
    ///
    /// Those of [`Plan::matches`]. `OutOfRange` if the end is after year
    /// 9999. A local time that the policy rejects never fails as an end: it
    /// is read as RFC 5545 section 3.3.5 says. The end costs one unit of
    /// `work` more than the search for the start.
    pub fn end_of(&self, start: Instant, work: usize) -> Result<Option<Instant>, Error> {
        self.ends()
            .query(self.length(), start, work, |work| self.matches(start, work))
    }
}
