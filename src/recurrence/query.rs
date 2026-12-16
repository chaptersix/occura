use super::{
    calendar::{date, DAY, END},
    rule::Freq,
    zone::hits,
    Error, Instant, Policy, Schedule, Zone, PRE_TRANSITION,
};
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
        if self.zone.is_some() {
            return Err(Error::MissingZone);
        }
        Plan::new(self, None, PRE_TRANSITION)
    }
    pub fn compile_in<'a>(&'a self, zone: Zone<'a>, policy: Policy) -> Result<Plan<'a>, Error> {
        if self.zone.as_deref() != Some(zone.name()) {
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
                if let (Some(end), Some(t)) = (r.until, first[0]) {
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
        let stop = rule.until.map_or(hi, |t| hi.min(t.0 + 1));
        if lo >= stop {
            return Ok(out);
        }
        let (min, max) = self.zone.map_or((0, 0), |z| (z.min, z.max));
        let anchor = date(seed / DAY);
        let stride = match rule.freq {
            Freq::Daily => DAY * i64::from(rule.interval),
            Freq::Weekly if rule.weekdays_empty() => 7 * DAY * i64::from(rule.interval),
            _ => DAY,
        };
        // A grid without filtering has a closed-form rank. With no COUNT
        // we need only membership, so any rule can start at the query window.
        let ranked =
            self.zone.is_none() && rule.plain() && matches!(rule.freq, Freq::Daily | Freq::Weekly);
        let skip = if rule.count.is_none() || ranked {
            (lo + min - seed).max(0).div_euclid(stride)
                + i64::from((lo + min - seed).max(0) % stride != 0)
        } else {
            0
        };
        let mut local = seed + skip * stride;
        let mut used = if ranked { skip } else { 0 };
        while local < END && local - max < stop && used < i64::from(rule.count.unwrap_or(u32::MAX))
        {
            // Even an earlier overlap branch cannot precede this lower bound.
            if out.len() == cap && out.last().is_some_and(|&last| local - max >= last) {
                break;
            }
            charge()?;
            if rule.selects(anchor, date(local / DAY)) {
                let lower = if rule.count.is_some() { i64::MIN } else { lo };
                let upper = if out.len() == cap {
                    stop.min(*out.last().unwrap())
                } else {
                    stop
                };
                let pair = super::zone::relevant_hits(self.zone, self.policy, local, lower..upper)?;
                if pair[0].is_some() {
                    used += 1
                }
                for t in pair.into_iter().flatten() {
                    if t >= lo && t < stop && !self.removed.contains(&t) {
                        out.insert(t);
                        if out.len() > cap {
                            out.pop_last();
                        }
                    }
                }
            }
            local += stride;
        }
        Ok(out)
    }
}
