//! The compiled plan of the public API. It holds a [`query::Plan`], which
//! evaluates the queries, and passes each call on. Query boundaries are
//! rounded to whole seconds here, so the evaluator sees only those.
use super::{
    query, Error, Instant, IntoQueryTime, Limits, Next, Page, Policy, Reason, Schedule, Zone,
};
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
/// use occura::recurrence::{Error, Instant, Limits, Plan, Schedule};
///
/// fn load(text: &str) -> Result<Plan, Error> {
///     Schedule::parse(text)?.compile()
/// }
/// let plan = load("DTSTART:20250101T090000Z\nRRULE:FREQ=DAILY")?;
/// let morning = Instant::utc(2025, 1, 2, 9, 0, 0)?;
/// assert!(plan.matches(morning, Limits::default().work)?);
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
        self.plan().map(Plan)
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
    /// [`PRE_TRANSITION`]: super::PRE_TRANSITION
    /// [`Reason::ElapsedSelector`]: super::Reason::ElapsedSelector
    /// [`Reason::ElapsedInstant`]: super::Reason::ElapsedInstant
    pub fn compile_in(&self, zone: Zone, policy: Policy) -> Result<Plan, Error> {
        self.plan_in(zone, policy).map(Plan)
    }
}

impl Plan {
    /// The version of the zone snapshot this plan was compiled with, or
    /// `None` without a zone. Store it beside persisted cursors and
    /// occurrences, and recompute them when it changes.
    pub fn snapshot(&self) -> Option<&str> {
        self.0.zone.as_ref().map(Zone::version)
    }
    /// The first occurrence strictly after the boundary.
    pub fn next(&self, after: impl IntoQueryTime, work: usize) -> Result<Next, Error> {
        self.after(after.into_query_time()?.floor, work)
    }
    /// The first occurrence at or after the boundary.
    pub fn next_at_or_after(&self, t: impl IntoQueryTime, work: usize) -> Result<Next, Error> {
        self.from(t.into_query_time()?.ceil(), work)
    }
    pub(super) fn first_in_window(
        &self,
        window: Range<Instant>,
        work: usize,
    ) -> Result<Option<Instant>, Error> {
        self.0.first_in_window(window, work)
    }
    /// Whether the plan has an occurrence at exactly this time. A fractional
    /// second never matches, because occurrences are whole seconds.
    pub fn matches(&self, t: impl IntoQueryTime, work: usize) -> Result<bool, Error> {
        let t = t.into_query_time()?;
        if t.subsec_nanos() != 0 {
            return Ok(false);
        }
        self.at(t.floor, work)
    }
    /// The first page of a half-open window.
    pub fn between<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        limits: Limits,
    ) -> Result<Page, Error> {
        let start = window.start.into_query_time()?;
        let end = window.end.into_query_time()?;
        // Rounding up can hide a reversed window within one second.
        if start > end {
            return Err(Error::Invalid(Reason::RangeOrPageSize));
        }
        // The end may round up to the second after the last instant.
        let window = Instant(start.ceil())..Instant(end.ceil());
        self.page(window, limits)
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
    pub fn resume<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        last: Instant,
        limits: Limits,
    ) -> Result<Page, Error> {
        let start = window.start.into_query_time()?;
        let end = window.end.into_query_time()?;
        // `last` is a whole second, so it is inside the rounded window
        // exactly if it is inside the given one.
        let window = Instant(start.ceil())..Instant(end.ceil());
        self.rest(window, last, limits)
    }
}

// The public methods take any boundary, so the crate that calls them compiles
// them. These do not, which keeps the evaluator compiled and optimized here.
impl Plan {
    fn after(&self, t: Instant, work: usize) -> Result<Next, Error> {
        self.0.next(t, work)
    }
    fn from(&self, second: i64, work: usize) -> Result<Next, Error> {
        self.0.successor(second, work)
    }
    fn at(&self, t: Instant, work: usize) -> Result<bool, Error> {
        self.0.matches(t, work)
    }
    fn page(&self, window: Range<Instant>, limits: Limits) -> Result<Page, Error> {
        self.0.between(window, limits)
    }
    fn rest(&self, window: Range<Instant>, last: Instant, limits: Limits) -> Result<Page, Error> {
        self.0.resume(window, last, limits)
    }
}
