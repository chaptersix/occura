//! Cron expressions as versioned dialect profiles. See docs/cron.md.
//!
//! An expression denotes a set of local civil labels. Labels become
//! instants through the same zone and policy layer as RRULE local times.
//!
//! ```
//! use occura::recurrence::cron::{Cron, Dialect};
//! use occura::recurrence::{Instant, Next};
//!
//! let cron = Cron::parse(Dialect::Vixie, "30 9 * * mon-fri")?;
//! let after: Instant = "20250103T093000Z".parse()?;
//! let next = cron.compile()?.next(after, 1_000)?;
//! assert_eq!(next, Next::At("20250106T093000Z".parse()?));
//! # Ok::<(), occura::recurrence::Error>(())
//! ```
pub(super) mod fields;
mod parse;
mod value;
pub use value::DayRule;
#[cfg(test)]
mod tests;

use super::calendar::{DAY, END};
use super::resolution::Mapping;
use super::zone::relevant_mapped;
#[cfg(feature = "iana")]
use super::zone::Neighborhood;
use super::{
    Error, Gap, Instant, Limits, LocalDateTime, Next, Overlap, Page, Policy, Reason, Zone,
    LITERAL_CLOCK, PRE_TRANSITION,
};
use alloc::collections::BTreeSet;
use alloc::string::{String, ToString};
use core::ops::Range;
use fields::Fields;

/// A pinned cron dialect. Each has its own grammar, defaults and rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Dialect {
    /// IEEE Std 1003.1-2017 `crontab`, day rule as written in the standard.
    Posix2017,
    /// Vixie cron 4.1, Debian cron 3.0pl1 and cronie 1.7 where they agree.
    Vixie,
    /// Quartz `CronExpression` 2.3.2 where Quartz main agrees.
    Quartz,
    /// Amazon EventBridge `cron(...)` as documented.
    EventBridge,
    /// Kubernetes `batch/v1` CronJob `schedule` (robfig/cron v3).
    Kubernetes,
    /// The field form of a Temporal `ScheduleSpec.cron_string` (server
    /// v1.33.0). Day of month and day of week are conjoined, where Vixie
    /// takes their union. See docs/temporal.md.
    Temporal,
}

/// A validated cron expression. The source text is kept verbatim.
///
/// Equality and hashing use the dialect and the normalized fields, not the
/// source text.
#[derive(Debug, Clone)]
pub struct Cron {
    source: String,
    dialect: Dialect,
    fields: Fields,
    /// Vixie: the minute or hour field begins with `*`, or `@hourly`.
    wildcard: bool,
    /// Temporal: where the source names a zone and holds its comment.
    zone: Option<Range<usize>>,
    comment: Range<usize>,
}

/// A Temporal cron string: fields, or the `@every` period and phase.
pub(super) enum TemporalCron {
    Fields(Cron),
    Every {
        every: u64,
        phase: u64,
        comment: Range<usize>,
    },
}

impl Cron {
    pub fn parse(dialect: Dialect, text: &str) -> Result<Self, Error> {
        if dialect == Dialect::Temporal {
            return match Self::parse_temporal(text)? {
                TemporalCron::Fields(cron) => Ok(cron),
                TemporalCron::Every { .. } => Err(Error::Unsupported(Reason::CronEvery)),
            };
        }
        let parsed = parse::parse(dialect, text)?;
        Ok(Self {
            source: text.to_string(),
            dialect,
            fields: parsed.fields,
            wildcard: parsed.wildcard,
            zone: None,
            comment: 0..0,
        })
    }
    pub(super) fn parse_temporal(text: &str) -> Result<TemporalCron, Error> {
        Ok(match parse::temporal(text)? {
            parse::Temporal::Fields {
                fields,
                zone,
                comment,
            } => TemporalCron::Fields(Self {
                source: text.to_string(),
                dialect: Dialect::Temporal,
                fields,
                wildcard: false,
                zone,
                comment,
            }),
            parse::Temporal::Every {
                every,
                phase,
                comment,
            } => TemporalCron::Every {
                every,
                phase,
                comment,
            },
        })
    }
    pub(super) fn fields(&self) -> &Fields {
        &self.fields
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    /// The zone that a Temporal `CRON_TZ=` or `TZ=` prefix names. It is
    /// the zone of the whole schedule, and `compile_in` requires it.
    pub fn zone_name(&self) -> Option<&str> {
        self.zone.clone().map(|r| &self.source[r])
    }
    /// The text after `#` in a Temporal cron string, trimmed.
    pub fn comment(&self) -> &str {
        &self.source[self.comment.clone()]
    }
    pub fn dialect(&self) -> Dialect {
        self.dialect
    }
    /// Whether the wall-clock label matches every field.
    pub fn matches_local(&self, label: LocalDateTime) -> bool {
        self.fields.matches(label.0)
    }
    /// The least matching label strictly after `after`, through year 9999.
    pub fn next_local(
        &self,
        after: LocalDateTime,
        mut work: usize,
    ) -> Result<Option<LocalDateTime>, Error> {
        Ok(self
            .fields
            .search(after.0 + 1, END, &mut work)?
            .map(LocalDateTime))
    }
    /// Evaluate labels as UTC instants. The plan keeps its own copy of the
    /// parsed fields, here and in `compile_in`.
    ///
    /// # Errors
    ///
    /// `MissingZone` when a Temporal prefix names a zone.
    pub fn compile(&self) -> Result<CronPlan, Error> {
        if self.zone.is_some() {
            return Err(Error::MissingZone);
        }
        Ok(CronPlan {
            fields: self.fields.clone(),
            zone: None,
            choice: Choice::Fixed(PRE_TRANSITION),
        })
    }
    /// Evaluate labels in a zone. `None` selects the dialect's default
    /// policy. EventBridge has none and requires an explicit policy.
    /// Cron matches labels and has no steps, so `Policy::sub_daily` is
    /// ignored.
    ///
    /// # Errors
    ///
    /// `Invalid` when a Temporal prefix names a zone other than
    /// `zone.name()`.
    pub fn compile_in(&self, zone: Zone, policy: Option<Policy>) -> Result<CronPlan, Error> {
        if self.zone_name().is_some_and(|name| name != zone.name()) {
            return Err(Error::Invalid(Reason::CronZoneConflict));
        }
        let choice = match (policy, self.dialect) {
            (Some(p), _) => Choice::Fixed(p),
            (None, Dialect::Posix2017) => Choice::Fixed(PRE_TRANSITION),
            (None, Dialect::Vixie) => Choice::Vixie {
                wildcard: self.wildcard,
            },
            (None, Dialect::Quartz) => Choice::Fixed(Policy {
                gap: Gap::Skip,
                overlap: Overlap::Later,
                ..PRE_TRANSITION
            }),
            (None, Dialect::Kubernetes | Dialect::Temporal) => Choice::Fixed(LITERAL_CLOCK),
            (None, Dialect::EventBridge) => return Err(Error::Unsupported(Reason::CronPolicy)),
        };
        Ok(CronPlan {
            fields: self.fields.clone(),
            zone: Some(zone),
            choice,
        })
    }
}

/// How a label in a gap or overlap resolves.
#[derive(Debug, Clone, Copy)]
enum Choice {
    Fixed(Policy),
    /// The Vixie daemon rule, which depends on the job and the change.
    Vixie {
        wildcard: bool,
    },
}

const THREE_HOURS: i64 = 3 * 3600;
const FIXED_TIME: Policy = Policy {
    gap: Gap::Transition,
    overlap: Overlap::Earlier,
    ..PRE_TRANSITION
};

/// Immutable query state for one expression, zone and policy. It owns its
/// data and can outlive the expression.
#[derive(Debug, Clone)]
pub struct CronPlan {
    fields: Fields,
    zone: Option<Zone>,
    choice: Choice,
}

impl CronPlan {
    fn labels(&self) -> Labels<'_> {
        Labels {
            fields: &self.fields,
            zone: self.zone.as_ref(),
            choice: self.choice,
            bound: END,
        }
    }
    /// The least occurrence strictly after `after`.
    pub fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        Ok(self
            .first_in_window(Instant(after.0 + 1)..Instant(END), work)?
            .map_or(Next::Exhausted, Next::At))
    }
    pub(super) fn first_in_window(
        &self,
        window: Range<Instant>,
        work: usize,
    ) -> Result<Option<Instant>, Error> {
        self.labels().first_in_window(window, work)
    }
    pub fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        self.labels().matches(t, work)
    }
    /// Occurrences in the half-open window, at most `limits.items`.
    pub fn between(&self, window: Range<Instant>, limits: Limits) -> Result<Page, Error> {
        self.labels().between(window, limits)
    }
    /// Continue a page strictly after its last item.
    pub fn resume(
        &self,
        window: Range<Instant>,
        last: Instant,
        limits: Limits,
    ) -> Result<Page, Error> {
        if !window.contains(&last) {
            return Err(Error::Invalid(Reason::Cursor));
        }
        self.between(Instant(last.0 + 1)..window.end, limits)
    }
}

/// The occurrences of the labels that some fields select. Plans of other
/// formats search their own fields through this view without copying them.
#[derive(Clone, Copy)]
pub(super) struct Labels<'a> {
    fields: &'a Fields,
    zone: Option<&'a Zone>,
    choice: Choice,
    /// No label at or above this one matches. `END` for cron.
    bound: i64,
}

impl<'a> Labels<'a> {
    /// The labels below `bound`, resolved by one policy.
    pub(super) fn new(
        fields: &'a Fields,
        zone: Option<&'a Zone>,
        policy: Policy,
        bound: i64,
    ) -> Self {
        Self {
            fields,
            zone,
            choice: Choice::Fixed(policy),
            bound,
        }
    }
}

impl Labels<'_> {
    pub(super) fn first_in_window(
        &self,
        window: Range<Instant>,
        work: usize,
    ) -> Result<Option<Instant>, Error> {
        let mut found = Found::Point(None);
        self.collect(window.start.0, window.end.0, &mut found, work)?;
        Ok(found.least().map(Instant))
    }
    pub(super) fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        let mut found = Found::Point(None);
        self.collect(t.0, t.0 + 1, &mut found, work)?;
        Ok(found.least().is_some())
    }
    pub(super) fn between(&self, window: Range<Instant>, l: Limits) -> Result<Page, Error> {
        let (lo, hi) = (window.start.0, window.end.0);
        if lo > hi || l.items == 0 {
            return Err(Error::Invalid(Reason::RangeOrPageSize));
        }
        if l.items > 65536 {
            return Err(Error::InputLimit);
        }
        let mut found = Found::Page(BTreeSet::new(), l.items + 1);
        self.collect(lo, hi, &mut found, l.work)?;
        let Found::Page(mut ts, _) = found else {
            unreachable!()
        };
        let more = if ts.len() > l.items {
            ts.pop_last();
            ts.last().copied().map(Instant)
        } else {
            None
        };
        Ok(Page {
            items: ts.into_iter().map(Instant).collect(),
            more,
        })
    }

    /// The policy for one label, and whether a repeated-time error means
    /// that the profile leaves the label undefined.
    fn policy(&self, mapping: Mapping) -> (Policy, bool) {
        let wildcard = match self.choice {
            Choice::Fixed(p) => return (p, false),
            Choice::Vixie { wildcard } => wildcard,
        };
        match mapping {
            Mapping::Unique(_) => (LITERAL_CLOCK, false),
            Mapping::Gap {
                backward, forward, ..
            } => {
                let reset = forward - backward > THREE_HOURS;
                if wildcard || reset {
                    (LITERAL_CLOCK, false)
                } else {
                    (FIXED_TIME, false)
                }
            }
            Mapping::Overlap { earlier, later } => {
                let width = later - earlier;
                if width == THREE_HOURS {
                    let undefined = Policy {
                        gap: Gap::Skip,
                        overlap: Overlap::Error,
                        ..PRE_TRANSITION
                    };
                    (undefined, true)
                } else if wildcard || width > THREE_HOURS {
                    (LITERAL_CLOCK, false)
                } else {
                    (FIXED_TIME, false)
                }
            }
        }
    }

    /// The zone's classification of a label. Near the cursor `lo`, an IANA
    /// zone with a constant offset or one isolated change is classified by
    /// arithmetic on the offsets `Zone::neighborhood` reports.
    fn mapping(&self, near: &Near, label: i64) -> Result<Mapping, Error> {
        let Some(zone) = self.zone else {
            return Ok(Mapping::Unique(label));
        };
        #[cfg(feature = "iana")]
        if let Some((lo, n)) = near {
            // Labels from `lo - DAY` are searched. The neighborhood covers
            // labels in (lo - 2d, lo + 3d), and in (lo - 2d, lo + 4d) for
            // one change.
            match n {
                Neighborhood::Stable(offset) if label < lo + 3 * DAY => {
                    return Ok(Mapping::Unique(label - offset));
                }
                Neighborhood::Change(s) if label < lo + 4 * DAY => {
                    let (old, new) = (s.before as i32, s.after as i32);
                    return super::resolution::classify(label, s.at, old, new)
                        .map_err(|_| Error::OutOfRange);
                }
                _ => {}
            }
        }
        let _ = near;
        zone.mapping(label)
    }

    /// The least `cap` occurrences in `[lo, hi)`. A label's instants lie in
    /// `[label - max, label - min]`, so labels from `lo + min` are searched
    /// until their instants cannot precede the retained items.
    fn collect(&self, lo: i64, hi: i64, out: &mut Found, mut work: usize) -> Result<(), Error> {
        if lo >= hi {
            return Ok(());
        }
        let (min, max) = self.zone.map_or((0, 0), |z| (z.min, z.max));
        #[cfg(feature = "iana")]
        let near = self.zone.and_then(|z| z.neighborhood(lo)).map(|n| (lo, n));
        #[cfg(not(feature = "iana"))]
        let near = ();
        // Offset bounds for labels below `covered`, whose mappings use the
        // neighborhood's offsets. A skipped label has every instant below
        // `lo`, or at or above the bound, so it can neither answer nor fail.
        let (local_min, local_max, covered) = local_bounds(&near, (min, max));
        let mut from = lo.saturating_add(local_min).max(0);
        loop {
            let upper = out.upper(hi);
            let near_limit = upper.saturating_add(local_max);
            let limit = if near_limit < covered {
                near_limit
            } else {
                upper.saturating_add(max)
            }
            .min(self.bound);
            if from >= limit {
                break;
            }
            let Some(label) = self.fields.search(from, limit, &mut work)? else {
                break;
            };
            let mapping = self.mapping(&near, label)?;
            let (policy, undefined) = self.policy(mapping);
            let candidate = relevant_mapped(mapping, policy, lo..upper).map_err(|e| match e {
                Error::RepeatedTime if undefined => Error::Unsupported(Reason::CronBackwardChange),
                e => e,
            })?;
            for t in candidate.hits.into_iter().flatten() {
                if (lo..hi).contains(&t) {
                    out.insert(t);
                }
            }
            from = label + 1;
        }
        Ok(())
    }
}

/// Offset bounds near the cursor and the first label they do not cover.
#[cfg(feature = "iana")]
fn local_bounds(near: &Near, (min, max): (i64, i64)) -> (i64, i64, i64) {
    match near {
        Some((lo, Neighborhood::Stable(offset))) => (*offset, *offset, lo + 3 * DAY),
        Some((lo, Neighborhood::Change(s))) => {
            (s.before.min(s.after), s.before.max(s.after), lo + 4 * DAY)
        }
        None => (min, max, i64::MIN),
    }
}
#[cfg(not(feature = "iana"))]
fn local_bounds(_: &Near, (min, max): (i64, i64)) -> (i64, i64, i64) {
    (min, max, i64::MIN)
}

#[cfg(feature = "iana")]
type Near = Option<(i64, Neighborhood)>;
#[cfg(not(feature = "iana"))]
type Near = ();

/// Retained occurrences: the least one for point queries, which then need
/// no allocation, or the least `cap` for pages.
enum Found {
    Point(Option<i64>),
    Page(BTreeSet<i64>, usize),
}

impl Found {
    fn insert(&mut self, t: i64) {
        match self {
            Self::Point(best) => *best = Some(best.map_or(t, |b| b.min(t))),
            Self::Page(set, cap) => {
                set.insert(t);
                if set.len() > *cap {
                    set.pop_last();
                }
            }
        }
    }
    /// Instants at or above this bound cannot change the answer.
    fn upper(&self, hi: i64) -> i64 {
        match self {
            Self::Point(Some(t)) => hi.min(*t),
            Self::Page(set, cap) if set.len() == *cap => hi.min(*set.last().unwrap()),
            _ => hi,
        }
    }
    fn least(&self) -> Option<i64> {
        match self {
            Self::Point(best) => *best,
            Self::Page(set, _) => set.first().copied(),
        }
    }
}

const _: () = assert!(THREE_HOURS < DAY);
