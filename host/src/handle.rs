use crate::{Detail, Format, NamedPolicy, Status, Stop};
use alloc::{boxed::Box, vec::Vec};
use core::fmt;
use core::ops::Range;
use occura::recurrence::cron::{Cron, CronPlan};
use occura::recurrence::temporal::SpecPlan;
#[cfg(feature = "ical")]
use occura::recurrence::Series;
use occura::recurrence::{
    self as engine, Error, IanaZone, Instant, Length, Limits, LocalDateTime, Next, Plan, RRule,
    Reason, Schedule, PRE_TRANSITION,
};

#[derive(Debug)]
enum Query {
    Rule(Box<Plan>),
    Cron(CronPlan),
    /// A trait object, so that a build without
    /// [`open_temporal_spec`](crate::open_temporal_spec), as the WebAssembly
    /// modules are, does not link the Temporal engine.
    Temporal(Box<dyn Temporal>),
    /// An event of a calendar file.
    #[cfg(feature = "ical")]
    Series(Box<Series>),
}

/// The queries of [`SpecPlan`] that a handle makes.
trait Temporal:
    fmt::Debug + Send + Sync + core::panic::UnwindSafe + core::panic::RefUnwindSafe
{
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error>;
    fn matches(&self, at: Instant, work: usize) -> Result<bool, Error>;
    fn between(&self, window: Range<Instant>, limits: Limits) -> Result<engine::Page, Error>;
    fn resume(
        &self,
        window: Range<Instant>,
        last: Instant,
        limits: Limits,
    ) -> Result<engine::Page, Error>;
    fn end_of(&self, start: Instant, work: usize) -> Result<Option<Instant>, Error>;
    fn overlapping(&self, window: Range<Instant>, limits: Limits) -> Result<engine::Spans, Error>;
    fn resume_overlapping(
        &self,
        window: Range<Instant>,
        last: (Instant, Instant),
        limits: Limits,
    ) -> Result<engine::Spans, Error>;
}

impl Temporal for SpecPlan {
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        self.next(after, work)
    }
    fn matches(&self, at: Instant, work: usize) -> Result<bool, Error> {
        self.matches(at, work)
    }
    fn between(&self, window: Range<Instant>, limits: Limits) -> Result<engine::Page, Error> {
        self.between(window, limits)
    }
    fn resume(
        &self,
        window: Range<Instant>,
        last: Instant,
        limits: Limits,
    ) -> Result<engine::Page, Error> {
        self.resume(window, last, limits)
    }
    fn end_of(&self, start: Instant, work: usize) -> Result<Option<Instant>, Error> {
        self.end_of(start, work)
    }
    fn overlapping(&self, window: Range<Instant>, limits: Limits) -> Result<engine::Spans, Error> {
        self.overlapping(window, limits)
    }
    fn resume_overlapping(
        &self,
        window: Range<Instant>,
        last: (Instant, Instant),
        limits: Limits,
    ) -> Result<engine::Spans, Error> {
        self.resume_overlapping(window, last, limits)
    }
}

/// An open schedule. It owns its compiled plan and never changes.
#[derive(Debug)]
pub struct Handle(Query);

/// Occurrences of a window in ascending order, as Unix seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// At most `max_items` instants.
    pub items: Vec<i64>,
    /// When present, there are more. Pass it to [`Handle::resume`].
    pub more: Option<i64>,
}

/// An occurrence with its start and end, as Unix seconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Occurrence {
    /// What names the occurrence in its schedule. It equals the start, except in
    /// a row of a calendar file: there it is the start before a change moved it.
    pub key: i64,
    /// The start.
    pub start: i64,
    /// The end, which is exclusive. It equals the start for an occurrence of
    /// length zero.
    pub end: i64,
}

/// A page of the occurrences that overlap a window, in the order of their
/// starts. Ends can be out of order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spans {
    /// At most `max_items` occurrences.
    pub items: Vec<Occurrence>,
    /// The start and the key of the last item, if there are more. Pass both
    /// to [`Handle::resume_overlapping`].
    pub more: Option<(i64, i64)>,
}

/// Evaluate `$body` with the plan of either kind.
macro_rules! with_plan {
    ($handle:expr, $plan:ident => $body:expr) => {
        match &$handle.0 {
            Query::Rule($plan) => $body,
            Query::Cron($plan) => $body,
            Query::Temporal($plan) => $body,
            #[cfg(feature = "ical")]
            Query::Series($plan) => $body,
        }
    };
}

/// Read a schedule and check that it can be evaluated.
///
/// * `start` belongs to [`Format::RruleValue`] alone, which requires it. It
///   is `YYYYMMDDTHHMMSSZ` in UTC, without a zone, or `YYYYMMDDTHHMMSS` as
///   local time in `zone`.
/// * `zone` is an exact IANA name. Without one, the schedule is in UTC. A
///   TZID in the text must be equal to it.
/// * `policy` resolves local times at offset changes. `None` is the default
///   of the format. A policy has no effect without a zone.
/// * `length` is the value of a DURATION, such as `P1DT2H`, which gives every
///   occurrence that length. A fragment with DTEND or DURATION takes none.
///
/// # Errors
///
/// The text is read first, then the length, then the zone is loaded, then
/// the text is compiled, then the length attached. The first problem is
/// reported.
pub fn open(
    format: Format,
    text: &str,
    start: Option<&str>,
    zone: Option<&str>,
    policy: Option<NamedPolicy>,
    length: Option<&str>,
) -> Result<Handle, Stop> {
    let mut load = IanaZone::load;
    open_in(format, text, start, zone, policy, length, &mut load)
}

/// [`open`], with the zone from `load`.
pub(crate) fn open_in<'z>(
    format: Format,
    text: &str,
    start: Option<&str>,
    zone: Option<&'z str>,
    policy: Option<NamedPolicy>,
    length: Option<&str>,
    load: &mut dyn FnMut(&'z str) -> Result<IanaZone, Error>,
) -> Result<Handle, Stop> {
    if start.is_some() && format != Format::RruleValue {
        return Err(Stop::new(Status::Invalid, Detail::UnexpectedStart));
    }
    let policy = policy.map(NamedPolicy::policy);
    if let Some(dialect) = format.dialect() {
        let cron = Cron::parse(dialect, text)?;
        let length = length.map(positive).transpose()?;
        let mut plan = match zone.map(load).transpose()? {
            Some(zone) => cron.compile_in(zone.as_zone(), policy),
            None => cron.compile(),
        }?;
        if let Some(length) = length {
            plan = plan.lasting(length)?;
        }
        return Ok(Handle(Query::Cron(plan)));
    }
    let schedule = if format == Format::RruleValue {
        rule_value(text, start, zone)?
    } else {
        Schedule::parse(text)?
    };
    let length = length.map(positive).transpose()?;
    let mut plan = match zone.map(load).transpose()? {
        Some(zone) => schedule.compile_in(zone.as_zone(), policy.unwrap_or(PRE_TRANSITION)),
        None => schedule.compile(),
    }?;
    if let Some(length) = length {
        plan = plan.lasting(length)?;
    }
    Ok(Handle(Query::Rule(Box::new(plan))))
}

/// A length that can be attached: a DURATION line can also write zero.
pub(crate) fn positive(text: &str) -> Result<Length, Error> {
    match text.parse()? {
        zero if zero == Length::exact(0) => Err(Error::Invalid(Reason::ZeroLength)),
        length => Ok(length),
    }
}

fn rule_value(text: &str, start: Option<&str>, zone: Option<&str>) -> Result<Schedule, Error> {
    let start = start.ok_or(Error::Invalid(Reason::MissingStart))?;
    if start.ends_with(['Z', 'z']) {
        let start: Instant = start.parse()?;
        return Schedule::from_rule(start, RRule::parse(text)?);
    }
    let start: LocalDateTime = start.parse()?;
    let rule = RRule::parse(text)?;
    Schedule::from_local(start, zone.ok_or(Error::MissingZone)?, rule)
}

impl Handle {
    /// The least occurrence strictly after `after`.
    ///
    /// # Errors
    ///
    /// Besides faults, [`Status::KnownEmpty`] and [`Status::Exhausted`]
    /// report that there is none.
    pub fn next(&self, after: i64, effort: u32) -> Result<i64, Stop> {
        let after = Instant::from_unix(after)?;
        found(with_plan!(self, plan => plan.next(after, effort as usize)?))
    }

    /// The greatest occurrence strictly before `before`. The cron formats
    /// alone define it.
    ///
    /// # Errors
    ///
    /// Besides faults, [`Status::Exhausted`] reports that there is none, and
    /// [`Status::Unsupported`] with [`Detail::PreviousQuery`] an RRULE format,
    /// a Temporal spec or a row of a calendar file.
    pub fn previous(&self, before: i64, effort: u32) -> Result<i64, Stop> {
        let before = Instant::from_unix(before)?;
        match &self.0 {
            Query::Rule(_) | Query::Temporal(_) => {
                Err(Stop::new(Status::Unsupported, Detail::PreviousQuery))
            }
            Query::Cron(plan) => found(plan.previous(before, effort as usize)?),
            #[cfg(feature = "ical")]
            Query::Series(_) => Err(Stop::new(Status::Unsupported, Detail::PreviousQuery)),
        }
    }

    /// The keys of the changed instances that no rule contains, in ascending
    /// order, as Unix seconds. Each stands as an occurrence at its own time.
    /// Only a row of a calendar file has changed instances, so every other
    /// handle gives none.
    ///
    /// `effort` bounds the work of all keys together, as
    /// [`Series::unmatched`](occura::recurrence::Series::unmatched) counts it.
    ///
    /// # Errors
    ///
    /// Faults only. No key is an answer.
    pub fn unmatched(&self, effort: u32) -> Result<Vec<i64>, Stop> {
        match &self.0 {
            #[cfg(feature = "ical")]
            Query::Series(series) => {
                let keys = series.unmatched(effort as usize)?;
                Ok(keys.into_iter().map(Instant::unix_seconds).collect())
            }
            _ => {
                // Without the feature no kind of handle has keys.
                let _ = effort;
                Ok(Vec::new())
            }
        }
    }

    /// Whether `at` is an occurrence.
    ///
    /// # Errors
    ///
    /// Faults only. `false` is an answer.
    pub fn matches(&self, at: i64, effort: u32) -> Result<bool, Stop> {
        let at = Instant::from_unix(at)?;
        Ok(with_plan!(self, plan => plan.matches(at, effort as usize)?))
    }

    /// The first occurrences in `[start, end)`, at most `max_items`, which
    /// is 1 through 65,536. No occurrences is an answer.
    ///
    /// # Errors
    ///
    /// Faults only.
    pub fn between(&self, start: i64, end: i64, max_items: u32, effort: u32) -> Result<Page, Stop> {
        let window = window(start, end)?;
        let limits = limits(max_items, effort);
        Ok(with_plan!(self, plan => plan.between(window, limits)?).into())
    }

    /// Continue [`Handle::between`] strictly after `last`, the cursor from
    /// [`Page::more`], with the same window.
    ///
    /// # Errors
    ///
    /// Faults only. A cursor outside the window is [`Status::Invalid`].
    pub fn resume(
        &self,
        start: i64,
        end: i64,
        last: i64,
        max_items: u32,
        effort: u32,
    ) -> Result<Page, Stop> {
        let window = window(start, end)?;
        let last = Instant::from_unix(last)?;
        let limits = limits(max_items, effort);
        Ok(with_plan!(self, plan => plan.resume(window, last, limits)?).into())
    }

    /// The end of the occurrence that starts at `start`, or `None` if none
    /// does. It is exclusive, and equals `start` for a schedule without a
    /// length.
    ///
    /// # Errors
    ///
    /// Faults only. A row of a calendar file does not have this call: the
    /// status is [`Status::Unsupported`]. Its occurrences can have one start and
    /// several ends, which [`Handle::overlapping`] gives.
    pub fn end_of(&self, start: i64, effort: u32) -> Result<Option<i64>, Stop> {
        let start = Instant::from_unix(start)?;
        let end = match &self.0 {
            Query::Rule(plan) => plan.end_of(start, effort as usize)?,
            Query::Cron(plan) => plan.end_of(start, effort as usize)?,
            Query::Temporal(plan) => plan.end_of(start, effort as usize)?,
            #[cfg(feature = "ical")]
            Query::Series(_) => return Err(Stop::new(Status::Unsupported, Detail::EndQuery)),
        };
        Ok(end.map(Instant::unix_seconds))
    }

    /// The first occurrences that overlap the window from `start` up to but
    /// not including `end`, at most `max_items`, which is 1 through 65,536:
    /// every one that starts in it and every one in progress at `start`. No
    /// occurrences is an answer.
    ///
    /// # Errors
    ///
    /// Faults only.
    pub fn overlapping(
        &self,
        start: i64,
        end: i64,
        max_items: u32,
        effort: u32,
    ) -> Result<Spans, Stop> {
        let window = window(start, end)?;
        let limits = limits(max_items, effort);
        Ok(with_plan!(self, plan => plan.overlapping(window, limits)?).into())
    }

    /// Continue [`Handle::overlapping`] strictly after the pair from
    /// [`Spans::more`], with the same window.
    ///
    /// # Errors
    ///
    /// Faults only. A cursor at or after the end of the window, or whose two
    /// values differ, is [`Status::Invalid`]. They can differ in a row of a
    /// calendar file.
    pub fn resume_overlapping(
        &self,
        start: i64,
        end: i64,
        last_start: i64,
        last_key: i64,
        max_items: u32,
        effort: u32,
    ) -> Result<Spans, Stop> {
        let window = window(start, end)?;
        let last = (
            Instant::from_unix(last_start)?,
            Instant::from_unix(last_key)?,
        );
        let limits = limits(max_items, effort);
        Ok(with_plan!(self, plan => plan.resume_overlapping(window, last, limits)?).into())
    }
}

fn found(next: Next) -> Result<i64, Stop> {
    match next {
        Next::At(t) => Ok(t.unix_seconds()),
        Next::KnownEmpty => Err(Stop::new(Status::KnownEmpty, Detail::None)),
        Next::Exhausted => Err(Stop::new(Status::Exhausted, Detail::None)),
    }
}

fn window(start: i64, end: i64) -> Result<Range<Instant>, Error> {
    Ok(Instant::from_unix(start)?..Instant::from_unix(end)?)
}

fn limits(max_items: u32, effort: u32) -> Limits {
    Limits {
        work: effort as usize,
        items: max_items as usize,
    }
}

impl From<engine::Page> for Page {
    fn from(page: engine::Page) -> Self {
        Self {
            items: page.items.into_iter().map(Instant::unix_seconds).collect(),
            more: page.more.map(Instant::unix_seconds),
        }
    }
}

impl From<engine::Spans> for Spans {
    fn from(page: engine::Spans) -> Self {
        let items = page.items().iter().map(|item| Occurrence {
            key: item.key().unix_seconds(),
            start: item.start().unix_seconds(),
            end: item.end().unix_seconds(),
        });
        Self {
            items: items.collect(),
            more: page
                .more()
                .map(|(start, key)| (start.unix_seconds(), key.unix_seconds())),
        }
    }
}

impl Handle {
    pub(crate) fn temporal(plan: SpecPlan) -> Self {
        Self(Query::Temporal(Box::new(plan)))
    }
}

#[cfg(feature = "ical")]
impl Handle {
    /// The zones of a row of a calendar file, and nothing for another handle.
    pub(crate) fn zone_versions(&self) -> Option<Vec<(&str, &str)>> {
        match &self.0 {
            Query::Series(series) => Some(series.zone_versions()),
            _ => None,
        }
    }
    pub(crate) fn series(series: Series) -> Self {
        Self(Query::Series(Box::new(series)))
    }
}
