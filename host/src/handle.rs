use crate::{Detail, Format, NamedPolicy, Status, Stop};
use alloc::vec::Vec;
use core::ops::Range;
use occura::recurrence::cron::{Cron, CronPlan};
use occura::recurrence::{
    self as engine, Error, IanaZone, Instant, Limits, LocalDateTime, Next, Plan, Policy, RRule,
    Reason, Schedule, PRE_TRANSITION,
};

#[derive(Debug)]
enum Source {
    Rule(Schedule),
    Cron(Cron),
}

/// An open schedule. It owns its text, zone and policy, and never changes.
///
/// Each query compiles a plan from them. The effort limit does not cover
/// that cost, which the input limits bound.
#[derive(Debug)]
pub struct Handle {
    source: Source,
    zone: Option<IanaZone>,
    policy: Option<Policy>,
}

/// Occurrences of a window in ascending order, as Unix seconds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Page {
    /// At most `max_items` instants.
    pub items: Vec<i64>,
    /// When present, there are more. Pass it to [`Handle::resume`].
    pub more: Option<i64>,
}

/// Evaluate `$body` with the plan of either kind of source.
macro_rules! with_plan {
    ($handle:expr, $plan:ident => $body:expr) => {
        match &$handle.source {
            Source::Rule(schedule) => {
                let $plan = $handle.rule_plan(schedule)?;
                $body
            }
            Source::Cron(cron) => {
                let $plan = $handle.cron_plan(cron)?;
                $body
            }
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
///
/// # Errors
///
/// The text is read first, then the zone is loaded, then the two are
/// combined. The first problem is reported.
pub fn open(
    format: Format,
    text: &str,
    start: Option<&str>,
    zone: Option<&str>,
    policy: Option<NamedPolicy>,
) -> Result<Handle, Stop> {
    if start.is_some() && format != Format::RruleValue {
        return Err(Stop::new(Status::Invalid, Detail::UnexpectedStart));
    }
    let source = match format.dialect() {
        Some(dialect) => Source::Cron(Cron::parse(dialect, text)?),
        None if format == Format::RruleValue => Source::Rule(rule_value(text, start, zone)?),
        None => Source::Rule(Schedule::parse(text)?),
    };
    let handle = Handle {
        source,
        zone: zone.map(IanaZone::load).transpose()?,
        policy: policy.map(NamedPolicy::policy),
    };
    with_plan!(handle, plan => { let _ = plan; });
    Ok(handle)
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
        match with_plan!(self, plan => plan.next(after, effort as usize)?) {
            Next::At(t) => Ok(t.unix_seconds()),
            Next::KnownEmpty => Err(Stop::new(Status::KnownEmpty, Detail::None)),
            Next::Exhausted => Err(Stop::new(Status::Exhausted, Detail::None)),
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

    fn rule_plan<'a>(&'a self, schedule: &'a Schedule) -> Result<Plan<'a>, Error> {
        match &self.zone {
            Some(zone) => {
                schedule.compile_in(zone.as_zone(), self.policy.unwrap_or(PRE_TRANSITION))
            }
            None => schedule.compile(),
        }
    }

    fn cron_plan<'a>(&'a self, cron: &'a Cron) -> Result<CronPlan<'a>, Error> {
        match &self.zone {
            Some(zone) => cron.compile_in(zone.as_zone(), self.policy),
            None => cron.compile(),
        }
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
