//! Recurrence sets across formats. Members are compiled plans of any
//! format, already resolved to UTC instants by their own zone and policy.
//! A set is the union of its inclusions minus the union of its exclusions,
//! compared by instant, as RDATE and EXDATE are within one fragment.
use super::cron::CronPlan;
use super::temporal::SpecPlan;
use super::{
    calendar::END,
    spans::{self, Items, Overlap, View},
    Error, Instant, IntoQueryTime, Limits, Next, Page, Plan, QueryTime, Reason, Spans,
};
use alloc::{boxed::Box, vec::Vec};
use core::ops::Range;

/// Successor and membership queries on a set of UTC instants.
pub trait Occurrences {
    /// The least instant strictly after `after`.
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error>;
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error>;
    /// Least occurrence inside a half-open window. Empty windows have no hit.
    fn first_in(&self, window: Range<Instant>, work: usize) -> Result<Option<Instant>, Error>;
    /// The first occurrence that overlaps `window` and starts after `after`,
    /// as its start and its end. The end is `None` if it is later than the
    /// last supported instant. This is how a [`RecurrenceSet`] searches its
    /// members. An empty window overlaps nothing.
    ///
    /// Without an implementation of its own, every occurrence has length zero.
    /// This one passes [`first_in`](Self::first_in) a window that can end one
    /// second after the last supported instant.
    fn spans(
        &self,
        window: Range<QueryTime>,
        after: Option<Instant>,
        work: usize,
    ) -> Result<Option<(Instant, Option<Instant>)>, Error> {
        let Some(view) = View::new(window, after) else {
            return Ok(None);
        };
        let starts = Instant(view.least(0))..Instant(view.stop());
        Ok(self.first_in(starts, work)?.map(|t| (t, Some(t))))
    }
}

/// Answer [`Occurrences::spans`] by the search of the type itself.
macro_rules! own_spans {
    () => {
        fn spans(
            &self,
            window: Range<QueryTime>,
            after: Option<Instant>,
            work: usize,
        ) -> Result<Option<(Instant, Option<Instant>)>, Error> {
            spans::first(self, window, after, work)
        }
    };
}

impl Occurrences for Plan {
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        Plan::next(self, after, work)
    }
    fn first_in(&self, window: Range<Instant>, work: usize) -> Result<Option<Instant>, Error> {
        self.first_in_window(window, work)
    }
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        Plan::matches(self, t, work)
    }
    own_spans!();
}

impl Occurrences for CronPlan {
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        CronPlan::next(self, after, work)
    }
    fn first_in(&self, window: Range<Instant>, work: usize) -> Result<Option<Instant>, Error> {
        self.first_in_window(window, work)
    }
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        CronPlan::matches(self, t, work)
    }
    own_spans!();
}

impl Occurrences for SpecPlan {
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        SpecPlan::next(self, after, work)
    }
    fn first_in(&self, window: Range<Instant>, work: usize) -> Result<Option<Instant>, Error> {
        self.first_in_window(window, work)
    }
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        SpecPlan::matches(self, t, work)
    }
    own_spans!();
}

/// A member chosen at run time can stay behind a pointer.
impl<T: Occurrences + ?Sized> Occurrences for Box<T> {
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        (**self).next(after, work)
    }
    fn first_in(&self, window: Range<Instant>, work: usize) -> Result<Option<Instant>, Error> {
        (**self).first_in(window, work)
    }
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        (**self).matches(t, work)
    }
    fn spans(
        &self,
        window: Range<QueryTime>,
        after: Option<Instant>,
        work: usize,
    ) -> Result<Option<(Instant, Option<Instant>)>, Error> {
        (**self).spans(window, after, work)
    }
}

/// One plan can be a member of several sets, on targets with atomic pointers.
///
/// With `Occurrences` in scope, `plan.next(t, work)` and
/// `plan.matches(t, work)` on an `Arc<Plan>` or a `Box<Plan>` are the methods
/// of the trait and accept only an [`Instant`]. For any other boundary write
/// `(*plan).next(t, work)` and `(*plan).matches(t, work)`.
#[cfg(target_has_atomic = "ptr")]
impl<T: Occurrences + ?Sized> Occurrences for alloc::sync::Arc<T> {
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        (**self).next(after, work)
    }
    fn first_in(&self, window: Range<Instant>, work: usize) -> Result<Option<Instant>, Error> {
        (**self).first_in(window, work)
    }
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        (**self).matches(t, work)
    }
    fn spans(
        &self,
        window: Range<QueryTime>,
        after: Option<Instant>,
        work: usize,
    ) -> Result<Option<(Instant, Option<Instant>)>, Error> {
        (**self).spans(window, after, work)
    }
}

/// Of the faults of the members that one step asks, the one to report. See "When a member
/// of a set fails" in docs/engine.md.
#[derive(Default)]
pub(super) struct Fault(Option<Error>);

impl Fault {
    pub(super) fn note(&mut self, answer: Result<(), Error>) {
        if let Err(error) = answer {
            if self.0.as_ref().is_none_or(|e| rank(&error) < rank(e)) {
                self.0 = Some(error);
            }
        }
    }
    /// The fault, or `answer` if there is none.
    pub(super) fn or<T>(self, answer: T) -> Result<T, Error> {
        self.0.map_or(Ok(answer), Err)
    }
}

/// Four faults come first. The others follow by the status code in docs/host.md, and two
/// of one status by the reason code, where a reason without one comes last.
fn rank(error: &Error) -> (u8, u16) {
    match error {
        Error::BudgetExceeded => (0, 0),
        Error::MissingTime => (1, 0),
        Error::RepeatedTime => (2, 0),
        Error::OutOfRange => (3, 0),
        Error::Invalid(reason) => (4, *reason as u16),
        Error::Unsupported(reason) => (5, *reason as u16),
        Error::MissingZone => (6, 0),
        Error::InputLimit => (7, 0),
        Error::Unsynchronized => (8, 0),
    }
}

/// Whether a member has the start that a step tests. One that has it settles the step,
/// also if another fails.
pub(super) fn any(answers: &mut dyn Iterator<Item = Result<bool, Error>>) -> Result<bool, Error> {
    let mut fault = Fault::default();
    for answer in answers {
        match answer {
            Ok(true) => return Ok(true),
            answer => fault.note(answer.map(|_| ())),
        }
    }
    fault.or(false)
}

type Member = Box<dyn Occurrences + Send + Sync>;

/// Inclusions and exclusions drawn from any format.
///
/// The set owns its members, so a function can build and return one. Members
/// are `Send + Sync + 'static`, and so is the set. To use one plan in several
/// sets, put it in an `Arc` and include clones of that. On a target without
/// `Arc`, clone the plan.
///
/// A set can be a member of another set. Dropping a set recurses once per
/// level, so do not take the nesting depth from untrusted input.
///
/// ```
/// use occura::recurrence::cron::{Cron, Dialect};
/// use occura::recurrence::{Instant, Next, Occurrences, RecurrenceSet, Schedule};
///
/// let days = Schedule::parse("DTSTART:20250101T090000Z\nRRULE:FREQ=DAILY")?;
/// let firsts = Cron::parse(Dialect::Kubernetes, "0 9 1 * *")?;
/// let set = RecurrenceSet::new()
///     .include(days.compile()?)
///     .exclude(firsts.compile()?);
/// let start: Instant = "20250101T000000Z".parse()?;
/// assert_eq!(set.next(start, 1_000)?, Next::At("20250102T090000Z".parse()?));
/// # Ok::<(), occura::recurrence::Error>(())
/// ```
///
/// No answer, error or least budget depends on the order in which the members were
/// added. If an included member fails, the set fails. An instant that one excluded member
/// has is excluded, even if another fails there.
///
/// The set asks all included members the same question, or all excluded ones. It charges
/// one unit for each of them first, and then each has the remaining work budget. So a
/// query with budget `w` makes at most `w` member queries.
#[derive(Default)]
pub struct RecurrenceSet {
    include: Vec<Member>,
    exclude: Vec<Member>,
}

impl RecurrenceSet {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn include(mut self, member: impl Occurrences + Send + Sync + 'static) -> Self {
        self.include.push(Box::new(member));
        self
    }
    pub fn exclude(mut self, member: impl Occurrences + Send + Sync + 'static) -> Self {
        self.exclude.push(Box::new(member));
        self
    }
    /// Charge a step for all of its members before the first is asked. Each of them
    /// then has what is left.
    fn charge(members: &[Member], work: &mut usize) -> Result<(), Error> {
        let left = work.checked_sub(members.len());
        *work = left.ok_or(Error::BudgetExceeded)?;
        Ok(())
    }
    /// Ask every included member. If one fails, the set fails.
    fn ask(
        &self,
        work: &mut usize,
        ask: &mut dyn FnMut(&Member, usize) -> Result<(), Error>,
    ) -> Result<(), Error> {
        Self::charge(&self.include, work)?;
        let mut fault = Fault::default();
        for member in &self.include {
            fault.note(ask(member, *work));
        }
        fault.or(())
    }
    /// Whether an excluded member has a start at `t`. If one has, the others can fail.
    fn excluded(&self, t: Instant, work: &mut usize) -> Result<bool, Error> {
        Self::charge(&self.exclude, work)?;
        any(&mut self.exclude.iter().map(|member| member.matches(t, *work)))
    }
    /// The least included instant strictly after `after`, if any.
    fn union_next(&self, after: Instant, work: &mut usize) -> Result<Option<Instant>, Error> {
        let mut best: Option<Instant> = None;
        self.ask(work, &mut |member, work| {
            if let Next::At(t) = member.next(after, work)? {
                best = Some(best.map_or(t, |b| b.min(t)));
            }
            Ok(())
        })?;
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

impl Occurrences for RecurrenceSet {
    fn first_in(&self, window: Range<Instant>, mut work: usize) -> Result<Option<Instant>, Error> {
        self.bounded(window, &mut work)
    }
    fn next(&self, after: Instant, mut work: usize) -> Result<Next, Error> {
        Ok(self
            .successor(after, &mut work)?
            .map_or(Next::Exhausted, Next::At))
    }
    fn matches(&self, t: Instant, mut work: usize) -> Result<bool, Error> {
        let mut included = false;
        self.ask(&mut work, &mut |member, work| {
            included |= member.matches(t, work)?;
            Ok(())
        })?;
        Ok(included && !self.excluded(t, &mut work)?)
    }
    own_spans!();
}

impl Overlap for RecurrenceSet {
    /// Merge the members by start, each from its own lower bound. A start of
    /// several members has the latest of their ends.
    fn search(&self, view: View, want: usize, mut work: usize) -> Result<Items, Error> {
        let mut items = Items::new(want);
        let mut rest = Some(view);
        while let Some(view) = rest {
            let mut best: Option<(Instant, i64)> = None;
            self.ask(&mut work, &mut |member, work| {
                let found = member.spans(view.window.clone(), view.after, work)?;
                if let Some((start, end)) = found {
                    let end = end.map_or(END, |t| t.0);
                    best = Some(match best {
                        Some((s, e)) if s == start => (s, e.max(end)),
                        Some(least) if least.0 < start => least,
                        _ => (start, end),
                    });
                }
                Ok(())
            })?;
            let Some((start, end)) = best else { break };
            if !self.excluded(start, &mut work)? {
                items.push(start.0, end)?;
                if items.missing() == 0 {
                    break;
                }
            }
            rest = View::new(view.window, Some(start));
        }
        Ok(items)
    }
}

impl RecurrenceSet {
    fn bounded(
        &self,
        mut window: Range<Instant>,
        work: &mut usize,
    ) -> Result<Option<Instant>, Error> {
        while !window.is_empty() {
            let mut best = None;
            self.ask(work, &mut |member, work| {
                if let Some(t) = member.first_in(window.clone(), work)? {
                    best = Some(best.map_or(t, |b: Instant| b.min(t)));
                }
                Ok(())
            })?;
            let Some(t) = best else { break };
            if !self.excluded(t, work)? {
                return Ok(Some(t));
            }
            window.start = Instant(t.0 + 1);
        }
        Ok(None)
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
    /// Instants in the half-open window, at most `limits.items`.
    pub fn between(&self, window: Range<Instant>, limits: Limits) -> Result<Page, Error> {
        if window.start > window.end || limits.items == 0 {
            return Err(Error::Invalid(Reason::RangeOrPageSize));
        }
        if limits.items > 65536 {
            return Err(Error::InputLimit);
        }
        let mut work = limits.work;
        let mut items = Vec::new();
        let mut more = None;
        let mut remaining = window;
        while let Some(t) = self.bounded(remaining.clone(), &mut work)? {
            if items.len() == limits.items {
                more = items.last().copied();
                break;
            }
            items.push(t);
            remaining.start = Instant(t.0 + 1);
        }
        Ok(Page { items, more })
    }
    /// The first page of the occurrences that overlap a window, `start` up to
    /// but not including `end`: every one that starts in it, whatever its
    /// length, and every one in progress at `start`. An empty window overlaps
    /// nothing. Occurrences of several
    /// members at one start are one item with the latest of their ends.
    ///
    /// # Errors
    ///
    /// `Invalid` for a window that ends before it starts or a page of zero
    /// items, `InputLimit` for one of more than 65,536. `OutOfRange` if an item
    /// ends after year 9999. A local time that the policy rejects fails the
    /// query from the earliest start that could overlap the window up to the
    /// last one that the page needs. Each
    /// member query costs one unit of `work`.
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
            .include(weekdays)
            .include(saturday)
            .include(again)
            .exclude(first);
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
        let range = at("20250101T000000Z")..at("20250106T000000Z");
        let tail = set
            .resume(range.clone(), page.more.unwrap(), limits)
            .unwrap();
        assert_eq!(tail.items, [at("20250104T120000Z")]);
        assert_eq!(tail.more, None);
        assert_eq!(
            set.resume(range.clone(), range.end, limits),
            Err(Error::Invalid(Reason::Cursor))
        );
    }

    #[test]
    fn bounded_set_stops_exclusion_retries_at_end() {
        let cron = Cron::parse(Dialect::Vixie, "* * * * *").unwrap();
        let plan = cron.compile().unwrap();
        let set = RecurrenceSet::new().include(plan.clone()).exclude(plan);
        let start = at("20250101T000000Z");
        let end = at("20250101T000100Z");
        let limits = Limits { items: 1, work: 20 };
        assert!(set.between(start..end, limits).unwrap().items.is_empty());
        assert!(set
            .between(start..start, Limits { items: 1, work: 0 })
            .unwrap()
            .items
            .is_empty());
    }

    #[test]
    fn exclusions_are_bounded_by_work() {
        let every = Cron::parse(Dialect::Vixie, "* * * * *").unwrap();
        let every = every.compile().unwrap();
        let set = RecurrenceSet::new().include(every.clone()).exclude(every);
        assert_eq!(
            set.next(at("20250101T000000Z"), 100),
            Err(Error::BudgetExceeded)
        );
        let empty = RecurrenceSet::new();
        assert_eq!(empty.next(at("20250101T000000Z"), 0), Ok(Next::Exhausted));
    }
}
