use super::{
    calendar::{date, DAY, END},
    period::Grid,
    zone::hits,
    Error, Instant, Policy, Schedule, Zone, PRE_TRANSITION,
};
use super::{rule::Until, Basis};
use alloc::{collections::BTreeSet, vec::Vec};
use core::ops::Range;

#[derive(Debug, Copy, Clone)]
pub struct Limits {
    pub work: usize,
    pub items: usize,
}
impl Default for Limits {
    fn default() -> Self {
        Self {
            work: 100_000,
            items: 100,
        }
    }
}
#[derive(Debug, PartialEq, Eq)]
pub enum Next {
    At(Instant),
    KnownEmpty,
    Exhausted,
}
#[derive(Debug, PartialEq, Eq)]
pub struct Page {
    pub items: Vec<Instant>,
    /// When present, resume strictly after this item with the same window.
    pub more: Option<Instant>,
}

/// Immutable validated query state. Explicit additions and exceptions are
/// resolved once. Rule candidates are generated on demand.
#[derive(Debug)]
pub struct Plan<'a> {
    schedule: &'a Schedule,
    zone: Option<Zone<'a>>,
    policy: Policy,
    extra: BTreeSet<i64>,
    removed: BTreeSet<i64>,
}

impl Schedule {
    /// Compile a UTC fragment. Use compile_in for a TZID fragment.
    pub fn compile(&self) -> Result<Plan<'_>, Error> {
        if self.basis != Basis::Utc {
            return Err(Error::MissingZone);
        }
        Plan::new(self, None, PRE_TRANSITION)
    }
    pub fn compile_in<'a>(&'a self, zone: Zone<'a>, policy: Policy) -> Result<Plan<'a>, Error> {
        if matches!(self.basis, Basis::Utc)
            || matches!(&self.basis,Basis::Zoned(id) if id!=zone.name())
        {
            return Err(Error::MissingZone);
        }
        Plan::new(self, Some(zone), policy)
    }
}

impl<'a> Plan<'a> {
    fn new(s: &'a Schedule, zone: Option<Zone<'a>>, policy: Policy) -> Result<Self, Error> {
        let mut extra = BTreeSet::new();
        let mut removed = BTreeSet::new();
        for &t in &s.exceptions {
            removed.extend(hits(zone, policy, t)?.into_iter().flatten())
        }
        for &t in &s.additions {
            extra.extend(hits(zone, policy, t)?.into_iter().flatten())
        }
        if let Some(start) = s.start {
            let first = hits(zone, policy, start)?;
            if let Some(r) = &s.rule {
                if let (Some(Until::Utc(end)), Some(t)) = (r.until, first[0]) {
                    if end.0 < t {
                        return Err(Error::Invalid("UNTIL before DTSTART"));
                    }
                }
            } else {
                extra.extend(first.into_iter().flatten())
            }
        }
        extra.retain(|t| !removed.contains(t));
        Ok(Self {
            schedule: s,
            zone,
            policy,
            extra,
            removed,
        })
    }
    pub fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        if self.schedule.rule.is_none() && self.extra.is_empty() {
            return Ok(Next::KnownEmpty);
        }
        let items = self.collect(after.0 + 1, END, 1, work)?;
        Ok(items
            .first()
            .map_or(Next::Exhausted, |t| Next::At(Instant(*t))))
    }
    pub fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        Ok(!self.collect(t.0, t.0 + 1, 1, work)?.is_empty())
    }
    pub fn between(&self, window: Range<Instant>, limits: Limits) -> Result<Page, Error> {
        self.page(window.start.0, window.end.0, limits)
    }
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
        let mut charge = || {
            work = work.checked_sub(1).ok_or(Error::BudgetExceeded)?;
            Ok::<(), Error>(())
        };
        for &t in self.extra.range(lo..hi).take(cap) {
            charge()?;
            out.insert(t);
        }
        let (Some(rule), Some(seed)) = (&self.schedule.rule, self.schedule.start) else {
            return Ok(out);
        };
        let (stop, local_stop) = match rule.until {
            Some(Until::Utc(t)) => (hi.min(t.0 + 1), END),
            Some(Until::Date(t) | Until::Floating(t)) => (hi, t + 1),
            None => (hi, END),
        };
        if lo >= stop {
            return Ok(out);
        }
        let (min, max) = self.zone.map_or((0, 0), |z| (z.min, z.max));
        let anchor = date(seed / DAY);
        let grid = Grid::new(rule, seed);
        let ranked = self.zone.is_none() && rule.plain() && grid.fixed();
        let mut index = if ranked {
            grid.first_grid_hit(seed, lo)
        } else if rule.count.is_some() {
            0
        } else {
            grid.seek(lo + min)
        };
        let mut used = if ranked { index } else { 0 };
        let limit = rule.count.map_or(i64::MAX, i64::from);
        let cutoff = |out: &BTreeSet<i64>| {
            if out.len() == cap {
                stop.min(*out.last().unwrap())
            } else {
                stop
            }
        };
        'periods: while let Some(period) = grid.period(index) {
            if period.start >= local_stop || used >= limit || period.start - max >= cutoff(&out) {
                break;
            }
            index += 1;
            charge()?;
            let Some(product) = rule.product(seed, anchor, period) else {
                continue;
            };
            for (i, local) in product.iter().enumerate() {
                let upper = cutoff(&out);
                if local >= local_stop || used >= limit || local - max >= upper {
                    break 'periods;
                }
                if i > 0 {
                    charge()?
                }
                if local < seed {
                    continue;
                }
                let from = if rule.count.is_some() { i64::MIN } else { lo };
                let candidate =
                    super::zone::relevant_hits(self.zone, self.policy, local, from..upper)?;
                if candidate.consumes {
                    used += 1
                }
                for t in candidate.hits.into_iter().flatten() {
                    if t >= lo && t < stop && !self.removed.contains(&t) {
                        out.insert(t);
                        if out.len() > cap {
                            out.pop_last();
                        }
                    }
                }
            }
        }
        Ok(out)
    }
}
