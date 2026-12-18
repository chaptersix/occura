//! Recurrence sets across formats. Members are compiled plans of any
//! format, already resolved to UTC instants by their own zone and policy.
//! A set is the union of its inclusions minus the union of its exclusions,
//! compared by instant, as RDATE and EXDATE are within one fragment.
use super::cron::CronPlan;
use super::{Error, Instant, Limits, Next, Page, Plan};
use alloc::vec::Vec;
use core::ops::Range;

/// Successor and membership queries on a set of UTC instants.
pub trait Occurrences {
    /// The least instant strictly after `after`.
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error>;
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error>;
}

impl Occurrences for Plan<'_> {
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        Plan::next(self, after, work)
    }
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        Plan::matches(self, t, work)
    }
}

impl Occurrences for CronPlan<'_> {
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        CronPlan::next(self, after, work)
    }
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        CronPlan::matches(self, t, work)
    }
}

/// Inclusions and exclusions drawn from any format.
///
/// ```
/// use occura::recurrence::cron::{Cron, Dialect};
/// use occura::recurrence::{Instant, Next, Occurrences, RecurrenceSet, Schedule};
///
/// let days = Schedule::parse("DTSTART:20250101T090000Z\nRRULE:FREQ=DAILY")?;
/// let days = days.compile()?;
/// let firsts = Cron::parse(Dialect::Kubernetes, "0 9 1 * *")?;
/// let firsts = firsts.compile()?;
/// let set = RecurrenceSet::new().include(&days).exclude(&firsts);
/// let start: Instant = "20250101T000000Z".parse()?;
/// assert_eq!(set.next(start, 1_000)?, Next::At("20250102T090000Z".parse()?));
/// # Ok::<(), occura::recurrence::Error>(())
/// ```
///
/// Each member query receives the set's remaining work budget. The set
/// charges one unit for every member query it makes, so a query with
/// budget `w` makes at most `w` member queries.
#[derive(Default)]
pub struct RecurrenceSet<'a> {
    include: Vec<&'a dyn Occurrences>,
    exclude: Vec<&'a dyn Occurrences>,
}

impl<'a> RecurrenceSet<'a> {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn include(mut self, member: &'a dyn Occurrences) -> Self {
        self.include.push(member);
        self
    }
    pub fn exclude(mut self, member: &'a dyn Occurrences) -> Self {
        self.exclude.push(member);
        self
    }
    fn charge(work: &mut usize) -> Result<(), Error> {
        *work = work.checked_sub(1).ok_or(Error::BudgetExceeded)?;
        Ok(())
    }
    fn excluded(&self, t: Instant, work: &mut usize) -> Result<bool, Error> {
        for member in &self.exclude {
            Self::charge(work)?;
            if member.matches(t, *work)? {
                return Ok(true);
            }
        }
        Ok(false)
    }
    /// The least included instant strictly after `after`, if any.
    fn union_next(&self, after: Instant, work: &mut usize) -> Result<Option<Instant>, Error> {
        let mut best: Option<Instant> = None;
        for member in &self.include {
            Self::charge(work)?;
            if let Next::At(t) = member.next(after, *work)? {
                best = Some(best.map_or(t, |b| b.min(t)));
            }
        }
        Ok(best)
    }
    fn successor(&self, mut after: Instant, work: &mut usize) -> Result<Option<Instant>, Error> {
        while let Some(t) = self.union_next(after, work)? {
            if !self.excluded(t, work)? {
                return Ok(Some(t));
            }
            after = t;
        }
        Ok(None)
    }
}

impl Occurrences for RecurrenceSet<'_> {
    fn next(&self, after: Instant, mut work: usize) -> Result<Next, Error> {
        Ok(self
            .successor(after, &mut work)?
            .map_or(Next::Exhausted, Next::At))
    }
    fn matches(&self, t: Instant, mut work: usize) -> Result<bool, Error> {
        let mut included = false;
        for member in &self.include {
            Self::charge(&mut work)?;
            if member.matches(t, work)? {
                included = true;
                break;
            }
        }
        Ok(included && !self.excluded(t, &mut work)?)
    }
}

impl RecurrenceSet<'_> {
    /// Instants in the half-open window, at most `limits.items`.
    pub fn between(&self, window: Range<Instant>, limits: Limits) -> Result<Page, Error> {
        if window.start > window.end || limits.items == 0 {
            return Err(Error::Invalid("range or page size"));
        }
        if limits.items > 65536 {
            return Err(Error::InputLimit);
        }
        let mut work = limits.work;
        let mut items = Vec::new();
        let mut more = None;
        // The successor of the instant before the window is its first item.
        let mut after = match window.start.0.checked_sub(1) {
            Some(t) if t >= 0 => Instant(t),
            _ => {
                if self.matches(window.start, work)? && window.start < window.end {
                    items.push(window.start);
                }
                window.start
            }
        };
        while let Some(t) = self.successor(after, &mut work)? {
            if t >= window.end {
                break;
            }
            if items.len() == limits.items {
                more = items.last().copied();
                break;
            }
            items.push(t);
            after = t;
        }
        Ok(Page { items, more })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::recurrence::cron::{Cron, Dialect};
    use crate::recurrence::Schedule;
    use alloc::string::ToString;

    fn at(s: &str) -> Instant {
        s.parse().unwrap()
    }

    #[test]
    fn rrule_and_cron_combine_by_instant() {
        let weekdays =
            Schedule::parse("DTSTART:20250101T090000Z\nRRULE:FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR")
                .unwrap();
        let weekdays = weekdays.compile().unwrap();
        let saturday = Cron::parse(Dialect::Vixie, "0 12 * * sat").unwrap();
        let saturday = saturday.compile().unwrap();
        let first = Cron::parse(Dialect::Kubernetes, "0 9 1 * *").unwrap();
        let first = first.compile().unwrap();
        // The same instant from two members appears once.
        let again = Cron::parse(Dialect::Quartz, "0 0 9 2 1 ?").unwrap();
        let again = again.compile().unwrap();
        let set = RecurrenceSet::new()
            .include(&weekdays)
            .include(&saturday)
            .include(&again)
            .exclude(&first);
        let page = set
            .between(
                at("20250101T000000Z")..at("20250106T000000Z"),
                Limits::default(),
            )
            .unwrap();
        let items: Vec<_> = page.items.iter().map(|t| t.to_string()).collect();
        assert_eq!(
            items,
            ["20250102T090000Z", "20250103T090000Z", "20250104T120000Z"]
        );
        assert_eq!(page.more, None);
        assert!(!set.matches(at("20250101T090000Z"), 100).unwrap());
        assert!(set.matches(at("20250104T120000Z"), 100).unwrap());
        // 1 February 2025 is a Saturday.
        assert_eq!(
            set.next(at("20250131T090000Z"), 1000).unwrap(),
            Next::At(at("20250201T120000Z"))
        );
        assert_eq!(
            set.next(at("20250201T120000Z"), 1000).unwrap(),
            Next::At(at("20250203T090000Z"))
        );
        let limits = Limits {
            work: 10_000,
            items: 2,
        };
        let page = set
            .between(at("20250101T000000Z")..at("20250106T000000Z"), limits)
            .unwrap();
        assert_eq!(page.items.len(), 2);
        assert_eq!(page.more, Some(at("20250103T090000Z")));
    }

    #[test]
    fn exclusions_are_bounded_by_work() {
        let every = Cron::parse(Dialect::Vixie, "* * * * *").unwrap();
        let every = every.compile().unwrap();
        let set = RecurrenceSet::new().include(&every).exclude(&every);
        assert_eq!(
            set.next(at("20250101T000000Z"), 100),
            Err(Error::BudgetExceeded)
        );
        let empty = RecurrenceSet::new();
        assert_eq!(empty.next(at("20250101T000000Z"), 0), Ok(Next::Exhausted));
    }
}
