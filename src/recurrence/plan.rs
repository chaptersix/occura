//! The compiled plan of the public API. It holds a [`query::Plan`], which
//! evaluates the queries, and passes each call on. Query boundaries are
//! rounded to whole seconds here, so the evaluator sees only those.
use super::{
    length::{End, Ends, Span},
    query,
    spans::{self, Items, Overlap, Search, View},
    Basis, Error, Instant, IntoQueryTime, Length, Limits, Next, Page, Policy, Reason, Schedule,
    Spans, Zone,
};
use alloc::{boxed::Box, vec::Vec};
use core::{fmt, ops::Range};

/// Immutable validated query state. Explicit additions and exceptions are
/// resolved once. Rule candidates are generated on demand.
///
/// Results are a function of the fragment, the zone snapshot and the policy.
/// A cursor or stored occurrence does not record which snapshot produced it,
/// and a different snapshot can map the same local time to another instant.
/// Callers who persist either must store [`Plan::snapshot`] beside it and
/// recompute when the version changes. [`Plan::zone_versions`] adds the zone of a
/// DTEND that has its own. [`Plan::resume`] does not check this.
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
pub struct Plan(
    pub(super) query::Plan,
    /// The zone of a DTEND with a TZID of its own, boxed to keep a plan small.
    Option<Box<Zone>>,
);

// Print the fields of the plan, not the wrapper.
impl fmt::Debug for Plan {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(f)
    }
}

impl Schedule {
    /// Compile a UTC fragment. Use compile_in for a TZID fragment, and
    /// [`compile_zones`](Self::compile_zones) for one whose DTEND has a TZID.
    /// The plan keeps its own copy of the schedule.
    pub fn compile(&self) -> Result<Plan, Error> {
        self.one_zone()?;
        Plan::new(self.plan()?, None)
    }
    /// Compile a fragment whose DTSTART and DTEND are in UTC or have a TZID, each
    /// by its own zone, such as a flight. The zone of a TZID is the first one of
    /// `zones` with that name. The others are not used.
    ///
    /// The plan is one in the zone of DTSTART, or in UTC. Only the DTEND is
    /// resolved in its zone, with the same policy. The time between the two
    /// instants is the length of every occurrence.
    ///
    /// ```
    /// use occura::recurrence::{Instant, Schedule, Transition, Zone, PRE_TRANSITION};
    ///
    /// let text = "DTSTART;TZID=New York:20240603T180000\nDTEND;TZID=Berlin:20240604T080000";
    /// let schedule = Schedule::parse(text)?;
    /// assert_eq!(schedule.end_zone(), Some("Berlin"));
    /// // Their offsets in June.
    /// let new_york = Zone::new("New York", "example", -4 * 3600, &[])?;
    /// let berlin = Zone::new("Berlin", "example", 2 * 3600, &[])?;
    /// let plan = schedule.compile_zones(&[new_york, berlin], PRE_TRANSITION)?;
    /// let start = Instant::utc(2024, 6, 3, 22, 0, 0)?;
    /// assert_eq!(plan.end_of(start, 10)?, Some(Instant::utc(2024, 6, 4, 6, 0, 0)?));
    /// # Ok::<(), occura::recurrence::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// [`Error::MissingZone`] if a TZID has no zone, that of DTSTART first, and
    /// for a floating or DATE fragment, which needs
    /// [`compile_in`](Self::compile_in). Otherwise those of `compile_in`.
    pub fn compile_zones(&self, zones: &[Zone], policy: Policy) -> Result<Plan, Error> {
        let find = |name: &str| {
            let zone = zones.iter().find(|zone| zone.name() == name);
            zone.ok_or(Error::MissingZone)
        };
        let zone = match &self.basis {
            Basis::Utc => None,
            Basis::Zoned(name) => Some(find(name)?.clone()),
            Basis::Floating | Basis::Date => return Err(Error::MissingZone),
        };
        let end = self.end_zone().map(find).transpose()?;
        Plan::new(self.plan_with(zone, policy)?, end)
    }
    /// Refuse a DTEND that needs a zone of its own.
    fn one_zone(&self) -> Result<(), Error> {
        self.end_zone().map_or(Ok(()), |_| Err(Error::MissingZone))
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
    /// A DTEND is resolved after all starts. It can return
    /// [`Error::MissingTime`] and [`Error::RepeatedTime`] as DTSTART can, and is
    /// [`Error::Invalid`] if its instant is before that of DTSTART. The
    /// written ends of periods follow, with the same errors.
    ///
    /// [`Error::MissingZone`] if a TZID is not the name of `zone`, that of a DTEND
    /// included. [`compile_zones`](Self::compile_zones) takes several.
    ///
    /// [`PRE_TRANSITION`]: super::PRE_TRANSITION
    /// [`Reason::ElapsedSelector`]: super::Reason::ElapsedSelector
    /// [`Reason::ElapsedInstant`]: super::Reason::ElapsedInstant
    pub fn compile_in(&self, zone: Zone, policy: Policy) -> Result<Plan, Error> {
        self.one_zone()?;
        Plan::new(self.plan_in(zone, policy)?, None)
    }
}

impl Plan {
    /// Resolve the end that the schedule gives, after everything else in it,
    /// and then those of its periods. `end_zone` is that of a DTEND with a TZID of
    /// its own.
    fn new(plan: query::Plan, end_zone: Option<&Zone>) -> Result<Self, Error> {
        let mut plan = Self(plan, None);
        let schedule = &plan.0.schedule;
        if let (Some(start), Some(end)) = (schedule.start, schedule.end.as_deref()) {
            let span = end.span(start, plan.ends(), end_zone)?;
            plan.set_length(span);
            plan.1 = end_zone.cloned().map(Box::new);
        }
        if let Some(mut periods) = plan.0.schedule.periods.take() {
            periods.resolve(&plan.0.schedule.additions, plan.ends())?;
            plan.0.schedule.periods = Some(periods);
        }
        Ok(plan)
    }
    fn set_length(&mut self, span: Span) {
        self.0.schedule.end = Some(Box::new(End::After(span).into()));
    }
    /// The written or attached length.
    pub(super) fn length(&self) -> Option<Span> {
        match self.0.schedule.end.as_deref()?.end {
            End::After(span) => Some(span),
            // `new` has resolved a DTEND.
            End::At(_) => None,
        }
    }
    pub(super) fn ends(&self) -> Ends<'_> {
        self.0.ends()
    }
    /// The name and version of every zone snapshot that the plan was compiled
    /// with: that of DTSTART and that of a DTEND with a TZID of its own. They
    /// are in the order of the names, each once, and there are none for a plan in
    /// UTC. Store them beside persisted occurrences, and recompute those when one
    /// changes.
    ///
    /// ```
    /// use occura::recurrence::{Schedule, Zone, PRE_TRANSITION};
    ///
    /// let text = "DTSTART;TZID=New York:20240603T180000\nDTEND;TZID=Berlin:20240604T080000";
    /// // Their offsets in June.
    /// let new_york = Zone::new("New York", "v1", -4 * 3600, &[])?;
    /// let berlin = Zone::new("Berlin", "v2", 2 * 3600, &[])?;
    /// let plan = Schedule::parse(text)?.compile_zones(&[new_york, berlin], PRE_TRANSITION)?;
    /// assert_eq!(plan.zone_versions(), [("Berlin", "v2"), ("New York", "v1")]);
    /// # Ok::<(), occura::recurrence::Error>(())
    /// ```
    pub fn zone_versions(&self) -> Vec<(&str, &str)> {
        versions_of(self.zones())
    }
    pub(super) fn zones(&self) -> impl Iterator<Item = &Zone> {
        self.0.zone.iter().chain(self.1.as_deref())
    }
    /// The version of the zone snapshot this plan was compiled with, or
    /// `None` without a zone. Store it beside persisted cursors and
    /// occurrences, and recompute them when it changes. It does not name the zone
    /// of a DTEND that has its own, which changes only the length. A stored page
    /// or cursor of `overlapping` depends on that too:
    /// [`zone_versions`](Self::zone_versions) has both.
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
    /// DURATION but not from a period, which keeps its own, if a DATE schedule gets seconds, or if the length is zero.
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
            .query(self.length(), start, work, |work| self.at(start, work))
    }
    /// The first page of the occurrences that overlap a window, `start` up to
    /// but not including `end`: every one that starts in it, whatever its
    /// length, and every one in progress at `start`. An empty window overlaps
    /// nothing. Items are in the order
    /// of their starts.
    ///
    /// ```
    /// use occura::recurrence::{Instant, Limits, Schedule};
    ///
    /// let text = "DTSTART:20250101T220000Z\nDURATION:PT10H\nRRULE:FREQ=DAILY";
    /// let plan = Schedule::parse(text)?.compile()?;
    /// let night = Instant::utc(2025, 1, 6, 3, 0, 0)?..Instant::utc(2025, 1, 6, 4, 0, 0)?;
    /// let page = plan.overlapping(night, Limits::default())?;
    /// assert_eq!(page.items().len(), 1);
    /// assert_eq!(page.items()[0].start(), Instant::utc(2025, 1, 5, 22, 0, 0)?);
    /// assert_eq!(page.items()[0].end(), Instant::utc(2025, 1, 6, 8, 0, 0)?);
    /// # Ok::<(), occura::recurrence::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// `Invalid` for a window that ends before it starts or a page of zero
    /// items, `InputLimit` for one of more than 65,536. `OutOfRange` if an item
    /// ends after year 9999. A local time that the policy rejects fails the
    /// query from the earliest start that could overlap the window up to the
    /// last one that the page needs. Each end costs one unit of `work`
    /// more than its start.
    pub fn overlapping<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        limits: Limits,
    ) -> Result<Spans, Error> {
        spans::page(self, spans::bounds(window)?, None, limits)
    }
    /// Continue strictly after `last`, the pair from [`Spans::more`], with the
    /// same window. The pair can lie before the window, where an occurrence in
    /// progress can start. It is `Invalid` at or after the end of the window, or
    /// if its two values differ.
    pub fn resume_overlapping<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        last: (Instant, Instant),
        limits: Limits,
    ) -> Result<Spans, Error> {
        spans::page(self, spans::bounds(window)?, Some(last), limits)
    }
}

impl Overlap for Plan {
    fn search(&self, view: View, want: usize, work: usize) -> Result<Items, Error> {
        self.0
            .overlaps(Search::new(view, want, self.ends(), self.length()), work)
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

/// The name and version of each zone, in the order of the names, each once.
pub(super) fn versions_of<'a>(zones: impl Iterator<Item = &'a Zone>) -> Vec<(&'a str, &'a str)> {
    let mut versions: Vec<_> = zones.map(|zone| (zone.name(), zone.version())).collect();
    versions.sort_unstable();
    versions.dedup();
    versions
}
