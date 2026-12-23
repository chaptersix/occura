use super::{
    Basis, Error, Gap, IntoQueryTime, LocalDateTime, Next, Overlap, Page, Plan, Policy, RRule,
    Reason, Schedule, SubDaily, Zone, LITERAL_CLOCK, PRE_TRANSITION,
};
use core::ops::Range;

/// Versioned defaults for local-time resolution in the Gregorian recurrence preview.
/// The RFC profile follows erratum 4271. Other grammar restrictions still apply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum Profile {
    Rfc5545V1,
    LiteralClockV1,
}

impl Profile {
    pub const fn policy(self) -> Policy {
        match self {
            Self::Rfc5545V1 => PRE_TRANSITION,
            Self::LiteralClockV1 => LITERAL_CLOCK,
        }
    }
}

/// An immutable zone snapshot and explicit resolution choices.
/// Keep this value with the original schedule to inspect overrides.
///
/// ```
/// # #[cfg(feature="iana")]
/// # {
/// use occura::recurrence::{Context, Gap, IanaZone, Instant, LocalDateTime,
///                          Next, Profile, RRule, Schedule};
/// let ny = IanaZone::load("America/New_York")?;
/// let context = Context::new(ny.as_zone(), Profile::Rfc5545V1).with_gap(Gap::Skip);
/// let start = LocalDateTime::new(2025, 3, 8, 2, 30, 0)?;
/// let schedule = Schedule::from_local(start, context.zone().name(), RRule::parse("FREQ=DAILY")?)?;
/// let after = Instant::utc(2025, 3, 8, 7, 30, 0)?;
/// assert_eq!(context.next_after(&schedule, after)?, Next::At(Instant::utc(2025, 3, 10, 6, 30, 0)?));
/// # }
/// # Ok::<(), occura::recurrence::Error>(())
/// ```
#[derive(Clone, Debug)]
pub struct Context {
    zone: Zone,
    profile: Profile,
    gap: Option<Gap>,
    overlap: Option<Overlap>,
    sub_daily: SubDaily,
}

impl Context {
    pub fn new(zone: Zone, profile: Profile) -> Self {
        Self {
            zone,
            profile,
            gap: None,
            overlap: None,
            sub_daily: SubDaily::LocalLabels,
        }
    }
    pub fn zone(&self) -> &Zone {
        &self.zone
    }
    pub fn profile(&self) -> Profile {
        self.profile
    }
    /// Explicit gap and overlap choices, even if equal to the profile
    /// defaults. See [`Context::policy`] for the sub-daily mode.
    pub fn overrides(&self) -> (Option<Gap>, Option<Overlap>) {
        (self.gap, self.overlap)
    }
    pub fn policy(&self) -> Policy {
        let defaults = self.profile.policy();
        Policy {
            gap: self.gap.unwrap_or(defaults.gap),
            overlap: self.overlap.unwrap_or(defaults.overlap),
            sub_daily: self.sub_daily,
        }
    }
    #[must_use]
    pub fn with_gap(mut self, gap: Gap) -> Self {
        self.gap = Some(gap);
        self
    }
    #[must_use]
    pub fn with_overlap(mut self, overlap: Overlap) -> Self {
        self.overlap = Some(overlap);
        self
    }
    /// Choose how SECONDLY, MINUTELY and HOURLY rules step. Every profile
    /// starts with [`SubDaily::LocalLabels`].
    #[must_use]
    pub fn with_sub_daily(mut self, sub_daily: SubDaily) -> Self {
        self.sub_daily = sub_daily;
        self
    }
    /// Compile a plan with its own copy of the schedule and zone. The query
    /// methods below compile on every call, so keep the plan to repeat them.
    pub fn compile(&self, schedule: &Schedule) -> Result<Plan, Error> {
        schedule.compile_in(self.zone.clone(), self.policy())
    }
    pub fn next_after(&self, schedule: &Schedule, t: impl IntoQueryTime) -> Result<Next, Error> {
        self.compile(schedule)?.next_after(t)
    }
    pub fn next_at_or_after(
        &self,
        schedule: &Schedule,
        t: impl IntoQueryTime,
    ) -> Result<Next, Error> {
        self.compile(schedule)?.next_at_or_after(t)
    }
    pub fn contains(&self, schedule: &Schedule, t: impl IntoQueryTime) -> Result<bool, Error> {
        self.compile(schedule)?.contains(t)
    }
    pub fn window<T: IntoQueryTime>(
        &self,
        schedule: &Schedule,
        range: Range<T>,
    ) -> Result<Page, Error> {
        self.compile(schedule)?.window(range)
    }
}

impl Schedule {
    /// Bind a local start to an unquoted TZID. Resolution happens at compilation.
    pub fn from_local(start: LocalDateTime, tzid: &str, rule: RRule) -> Result<Self, Error> {
        if tzid.len() > 65536 {
            return Err(Error::InputLimit);
        }
        if tzid.is_empty()
            || tzid
                .chars()
                .any(|c| c.is_control() || matches!(c, ':' | ';' | ',' | '"'))
        {
            return Err(Error::Invalid(Reason::Tzid));
        }
        let source = alloc::format!("DTSTART;TZID={tzid}:{start}\r\nRRULE:{}\r\n", rule.source());
        if source.len() > 65536 {
            return Err(Error::InputLimit);
        }
        let mut schedule = Self {
            source,
            basis: Basis::Zoned(tzid.into()),
            start: Some(start.0),
            rule: Some(rule),
            ..Self::default()
        };
        schedule.validate()?;
        Ok(schedule)
    }
    /// One-shot UTC query. For local schedules use a Context.
    pub fn next_after(&self, t: impl IntoQueryTime) -> Result<Next, Error> {
        self.compile()?.next_after(t)
    }
    pub fn next_at_or_after(&self, t: impl IntoQueryTime) -> Result<Next, Error> {
        self.compile()?.next_at_or_after(t)
    }
    pub fn contains(&self, t: impl IntoQueryTime) -> Result<bool, Error> {
        self.compile()?.contains(t)
    }
    pub fn window<T: IntoQueryTime>(&self, range: Range<T>) -> Result<Page, Error> {
        self.compile()?.window(range)
    }
}

/// Complete differences in eligible instants inside a requested window.
/// Each list is sorted. A moved occurrence contributes a removal and an addition.
#[derive(Debug, PartialEq, Eq)]
pub struct ZoneDiff {
    pub added: alloc::vec::Vec<super::Instant>,
    pub removed: alloc::vec::Vec<super::Instant>,
}

impl Context {
    /// Compare two snapshots of the same named zone with identical policies.
    /// Limits apply separately to each evaluation. If either page would be
    /// truncated, return InputLimit instead of comparing incomplete prefixes.
    pub fn compare_zone(
        &self,
        schedule: &Schedule,
        replacement: Zone,
        window: Range<super::Instant>,
        limits: super::Limits,
    ) -> Result<ZoneDiff, Error> {
        if self.zone.name() != replacement.name() {
            return Err(Error::MissingZone);
        }
        let evaluate = |zone| {
            let page = schedule
                .compile_in(zone, self.policy())?
                .between(window.clone(), limits)?;
            if page.more.is_some() {
                return Err(Error::InputLimit);
            }
            Ok(page.items)
        };
        let old = evaluate(self.zone.clone())?;
        let new = evaluate(replacement)?;
        let mut diff = ZoneDiff {
            added: alloc::vec::Vec::new(),
            removed: alloc::vec::Vec::new(),
        };
        let mut a = old.into_iter().peekable();
        let mut b = new.into_iter().peekable();
        while let (Some(x), Some(y)) = (a.peek(), b.peek()) {
            match x.cmp(y) {
                core::cmp::Ordering::Less => diff.removed.extend(a.next()),
                core::cmp::Ordering::Greater => diff.added.extend(b.next()),
                core::cmp::Ordering::Equal => {
                    a.next();
                    b.next();
                }
            }
        }
        diff.removed.extend(a);
        diff.added.extend(b);
        Ok(diff)
    }
}
