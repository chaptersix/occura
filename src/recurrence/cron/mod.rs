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
mod fields;
mod parse;
#[cfg(test)]
mod tests;

use super::calendar::{DAY, END};
use super::resolution::Mapping;
use super::zone::relevant_hits;
use super::{
    Error, Gap, Instant, Limits, LocalDateTime, Next, Overlap, Page, Policy, Zone, LITERAL_CLOCK,
    PRE_TRANSITION,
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
}

/// A validated cron expression. The source text is kept verbatim.
#[derive(Debug, Clone)]
pub struct Cron {
    source: String,
    dialect: Dialect,
    fields: Fields,
    /// Vixie: the minute or hour field begins with `*`, or `@hourly`.
    wildcard: bool,
}

impl Cron {
    pub fn parse(dialect: Dialect, text: &str) -> Result<Self, Error> {
        let parsed = parse::parse(dialect, text)?;
        Ok(Self {
            source: text.to_string(),
            dialect,
            fields: parsed.fields,
            wildcard: parsed.wildcard,
        })
    }
    pub fn source(&self) -> &str {
        &self.source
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
    /// Evaluate labels as UTC instants.
    pub fn compile(&self) -> Result<CronPlan<'_>, Error> {
        Ok(CronPlan {
            cron: self,
            zone: None,
            choice: Choice::Fixed(PRE_TRANSITION),
        })
    }
    /// Evaluate labels in a zone. `None` selects the dialect's default
    /// policy. EventBridge has none and requires an explicit policy.
    pub fn compile_in<'a>(
        &'a self,
        zone: Zone<'a>,
        policy: Option<Policy>,
    ) -> Result<CronPlan<'a>, Error> {
        let choice = match (policy, self.dialect) {
            (Some(p), _) => Choice::Fixed(p),
            (None, Dialect::Posix2017) => Choice::Fixed(PRE_TRANSITION),
            (None, Dialect::Vixie) => Choice::Vixie {
                wildcard: self.wildcard,
            },
            (None, Dialect::Quartz) => Choice::Fixed(Policy {
                gap: Gap::Skip,
                overlap: Overlap::Later,
            }),
            (None, Dialect::Kubernetes) => Choice::Fixed(LITERAL_CLOCK),
            (None, Dialect::EventBridge) => {
                return Err(Error::Unsupported("EventBridge needs an explicit policy"))
            }
        };
        Ok(CronPlan {
            cron: self,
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
};

/// Immutable query state for one expression, zone and policy.
#[derive(Debug, Clone, Copy)]
pub struct CronPlan<'a> {
    cron: &'a Cron,
    zone: Option<Zone<'a>>,
    choice: Choice,
}

impl CronPlan<'_> {
    /// The least occurrence strictly after `after`.
    pub fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        let found = self.collect(after.0 + 1, END, 1, work)?;
        Ok(found
            .first()
            .map_or(Next::Exhausted, |&t| Next::At(Instant(t))))
    }
    pub fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        Ok(!self.collect(t.0, t.0 + 1, 1, work)?.is_empty())
    }
    /// Occurrences in the half-open window, at most `limits.items`.
    pub fn between(&self, window: Range<Instant>, limits: Limits) -> Result<Page, Error> {
        self.page(window.start.0, window.end.0, limits)
    }
    /// Continue a page strictly after its last item.
    pub fn resume(
        &self,
        window: Range<Instant>,
        last: Instant,
        limits: Limits,
    ) -> Result<Page, Error> {
        if !window.contains(&last) {
            return Err(Error::Invalid("cursor"));
        }
        self.page(last.0 + 1, window.end.0, limits)
    }
    fn page(&self, lo: i64, hi: i64, l: Limits) -> Result<Page, Error> {
        if lo > hi || l.items == 0 {
            return Err(Error::Invalid("range or page size"));
        }
        if l.items > 65536 {
            return Err(Error::InputLimit);
        }
        let mut ts = self.collect(lo, hi, l.items + 1, l.work)?;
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
    fn policy(&self, label: i64) -> Result<(Policy, bool), Error> {
        let (Choice::Vixie { wildcard }, Some(zone)) = (self.choice, self.zone) else {
            let Choice::Fixed(p) = self.choice else {
                return Ok((LITERAL_CLOCK, false));
            };
            return Ok((p, false));
        };
        Ok(match zone.mapping(label)? {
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
                    };
                    (undefined, true)
                } else if wildcard || width > THREE_HOURS {
                    (LITERAL_CLOCK, false)
                } else {
                    (FIXED_TIME, false)
                }
            }
        })
    }

    /// The least `cap` occurrences in `[lo, hi)`. A label's instants lie in
    /// `[label - max, label - min]`, so labels from `lo + min` are searched
    /// until their instants cannot precede the retained items.
    fn collect(
        &self,
        lo: i64,
        hi: i64,
        cap: usize,
        mut work: usize,
    ) -> Result<BTreeSet<i64>, Error> {
        let mut out = BTreeSet::new();
        if lo >= hi {
            return Ok(out);
        }
        let (min, max) = self.zone.map_or((0, 0), |z| (z.min, z.max));
        let mut from = lo.saturating_add(min).max(0);
        loop {
            let upper = match out.last() {
                Some(&t) if out.len() == cap => hi.min(t),
                _ => hi,
            };
            let limit = upper.saturating_add(max).min(END);
            if from >= limit {
                break;
            }
            let Some(label) = self.cron.fields.search(from, limit, &mut work)? else {
                break;
            };
            let (policy, undefined) = self.policy(label)?;
            let candidate =
                relevant_hits(self.zone, policy, label, lo..upper).map_err(|e| match e {
                    Error::RepeatedTime if undefined => {
                        Error::Unsupported("three-hour backward change")
                    }
                    e => e,
                })?;
            for t in candidate.hits.into_iter().flatten() {
                if (lo..hi).contains(&t) {
                    out.insert(t);
                    if out.len() > cap {
                        out.pop_last();
                    }
                }
            }
            from = label + 1;
        }
        Ok(out)
    }
}

const _: () = assert!(THREE_HOURS < DAY);
