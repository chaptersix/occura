use super::{
    calendar::{date, Date, DAY, END},
    elapsed::Steps,
    length::Ends,
    period::{Grid, Period, Product},
    spans::{Collect, Items, Search},
    zone::hits,
    Error, Instant, Policy, RRule, Reason, Schedule, Zone, PRE_TRANSITION,
};
use super::{rule::Until, Basis};
#[cfg(feature = "iana")]
use super::{transition::Reply, zone::Neighborhood};
use alloc::{collections::BTreeSet, vec::Vec};
#[cfg(all(kani, occura_small_set))]
#[path = "query_set.rs"]
mod query_set;
use core::ops::Range;
#[cfg(all(test, feature = "iana"))]
#[path = "nearby_tests.rs"]
mod nearby_tests;
#[cfg(all(test, feature = "iana"))]
#[path = "transition_tests.rs"]
mod transition_tests;

#[derive(Debug, Copy, Clone)]
pub struct Limits {
    /// The most units of effort one call on a [`Plan`](super::Plan) may use.
    /// Sets, cron plans and Temporal plans have other units, and a set or
    /// Temporal plan can use more in total: see "What work promises" in
    /// `docs/engine.md`.
    ///
    /// For a plan a unit is one explicit date read, one period of the rule
    /// evaluated with its first label, one further label in it, or one step in
    /// elapsed time.
    ///
    /// If the budget is not enough, the call returns
    /// [`Error::BudgetExceeded`]. A larger budget never loses or changes an
    /// answer. The least budget that suffices is not specified and can change
    /// in any version.
    pub work: usize,
    /// The most instants in a page, from 1 through 65,536.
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

/// The work units a query may still spend.
struct Budget(usize);

impl Budget {
    /// Pay for one unit of effort, directly before it is done.
    fn charge(&mut self) -> Result<(), Error> {
        self.0 = self.0.checked_sub(1).ok_or(Error::BudgetExceeded)?;
        Ok(())
    }
}

/// An ordered set of instants. Shipped code uses only [`BTreeSet`]. Kani cannot
/// evaluate that one symbolically within its limits, so some harnesses run the
/// same functions with the two-entry set of query_set.rs.
pub(super) trait Instants: Clone + Default {
    fn insert(&mut self, t: i64);
    fn contains(&self, t: i64) -> bool;
    fn len(&self) -> usize;
    fn is_empty(&self) -> bool;
    fn range(&self, window: Range<i64>) -> impl Iterator<Item = &i64>;
    fn iter(&self) -> impl DoubleEndedIterator<Item = &i64>;
    fn last(&self) -> Option<&i64>;
    fn pop_last(&mut self);
    fn retain(&mut self, keep: impl FnMut(&i64) -> bool);
    /// `into_iter`, which is taken by [`IntoIterator`].
    fn ascending(self) -> impl Iterator<Item = i64>;
}
/// Each method calls the set's own method.
macro_rules! instants {
    ($set:ty) => {
        impl Instants for $set {
            #[inline]
            fn insert(&mut self, t: i64) {
                self.insert(t);
            }
            #[inline]
            fn contains(&self, t: i64) -> bool {
                self.contains(&t)
            }
            #[inline]
            fn len(&self) -> usize {
                self.len()
            }
            #[inline]
            fn is_empty(&self) -> bool {
                self.is_empty()
            }
            #[inline]
            fn range(&self, window: Range<i64>) -> impl Iterator<Item = &i64> {
                self.range(window)
            }
            #[inline]
            fn iter(&self) -> impl DoubleEndedIterator<Item = &i64> {
                self.iter()
            }
            #[inline]
            fn last(&self) -> Option<&i64> {
                self.last()
            }
            #[inline]
            fn pop_last(&mut self) {
                self.pop_last();
            }
            #[inline]
            fn retain(&mut self, keep: impl FnMut(&i64) -> bool) {
                self.retain(keep);
            }
            #[inline]
            fn ascending(self) -> impl Iterator<Item = i64> {
                self.into_iter()
            }
        }
    };
}
instants!(BTreeSet<i64>);
#[cfg(all(kani, occura_small_set))]
instants!(query_set::BTreeSet<i64>);

/// The least `cap` instants found so far, without repetition.
///
/// A point query has a cap of one and retains just the minimum, even if a
/// later local label projects to an earlier instant. A page needs the entire
/// ordered prefix, plus one instant to tell whether more follow. Its cap is
/// at least two. The collector reaches the set only through these methods.
#[derive(PartialEq)]
pub(super) enum Retained<'a, S = BTreeSet<i64>, I = Items> {
    Point(Option<i64>),
    Page(S),
    /// All starts found, in a search for spans, which decides how many of them
    /// it needs. No cap applies. It is borrowed, so that nothing else pays to
    /// drop it.
    Spans(&'a mut Search<I>),
}

impl<S: Instants> Retained<'_, S> {
    /// Nothing found yet, in the form that `cap` calls for.
    fn new(cap: usize) -> Self {
        if cap == 1 {
            Self::Point(None)
        } else {
            Self::Page(S::default())
        }
    }
}
impl<S: Instants, I: Collect> Retained<'_, S, I> {
    /// Add `t`, then drop the greatest instant if more than `cap` remain.
    fn insert(&mut self, t: i64, cap: usize) {
        match self {
            Self::Point(first) => *first = Some(first.map_or(t, |x| x.min(t))),
            Self::Page(set) => {
                set.insert(t);
                if set.len() > cap {
                    set.pop_last();
                }
            }
            Self::Spans(search) => search.insert(t),
        }
    }
    /// Insert `t` unless it is one of the `removed` instants.
    fn offer(&mut self, t: i64, removed: &S, cap: usize) {
        if !removed.contains(t) {
            self.insert(t, cap);
        }
    }
    /// Insert the first `cap` explicit additions in a nonempty window, in
    /// order, for one unit each. No later one can be among the least `cap`.
    fn preload(
        &mut self,
        extra: &S,
        window: Range<i64>,
        cap: usize,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        for &t in extra.range(window).take(cap) {
            budget.charge()?;
            effort::spend();
            self.insert(t, cap);
        }
        Ok(())
    }
    /// The bound from which on an instant cannot change the result: `stop`,
    /// or the greatest retained instant if `cap` are known and it is less.
    /// It never increases as instants are added.
    fn cutoff(&self, cap: usize, stop: i64) -> i64 {
        match self {
            Self::Point(Some(t)) => stop.min(*t),
            Self::Page(set) if set.len() == cap => stop.min(*set.last().unwrap()),
            Self::Spans(search) => stop.min(search.cutoff()),
            _ => stop,
        }
    }
    /// The answer to a point query. Only for a cap of one.
    fn point(self) -> Option<i64> {
        let Self::Point(t) = self else { unreachable!() };
        t
    }
    /// The final page of a query with a cap of `items` plus one: the first
    /// `items` instants in order and, if another was found, the last of them.
    pub(super) fn page(self, items: usize) -> (Vec<Instant>, Option<Instant>) {
        let Self::Page(mut set) = self else {
            unreachable!()
        };
        let more = if set.len() > items {
            set.pop_last();
            set.last().copied().map(Instant)
        } else {
            None
        };
        (set.ascending().map(Instant).collect(), more)
    }
}

impl<S: Instants, I> Retained<'_, S, I> {
    /// The last item of the page, once `cap` minus one instants are known.
    /// The final instant of a full set is the lookahead.
    pub(super) fn last_item(&self, cap: usize) -> Option<i64> {
        match self {
            Self::Page(set) => set.iter().nth_back((set.len() + 1).checked_sub(cap)?),
            Self::Point(_) | Self::Spans(_) => None,
        }
        .copied()
    }
}

/// The state of a [`Plan`](super::Plan), with any set of instants. The methods
/// of the public type that evaluate a query are defined here.
#[derive(Debug, Clone)]
pub struct Plan<S = BTreeSet<i64>> {
    pub(super) schedule: Schedule,
    pub(super) zone: Option<Zone>,
    pub(super) policy: Policy,
    extra: S,
    removed: S,
}

/// An RDATE or EXDATE in UTC on a zoned start, as a [`Schedule`] holds it among
/// labels, or the instant from that. It is the complement. Labels and instants
/// are not negative, so the two are never confused.
pub(super) const fn utc(t: i64) -> i64 {
    !t
}
/// The instants of an RDATE or EXDATE. One in UTC meets no policy.
pub(super) fn instants(
    zone: Option<&Zone>,
    policy: Policy,
    date: i64,
) -> Result<[Option<i64>; 2], Error> {
    if date < 0 {
        return Ok([Some(utc(date)), None]);
    }
    hits(zone, policy, date)
}

impl Schedule {
    pub(super) fn plan<S: Instants>(&self) -> Result<Plan<S>, Error> {
        if self.basis != Basis::Utc {
            return Err(Error::MissingZone);
        }
        Plan::new(self, None, PRE_TRANSITION)
    }
    pub(super) fn plan_in<S: Instants>(
        &self,
        zone: Zone,
        policy: Policy,
    ) -> Result<Plan<S>, Error> {
        if matches!(self.basis, Basis::Utc)
            || matches!(&self.basis,Basis::Zoned(id) if id!=zone.name())
        {
            return Err(Error::MissingZone);
        }
        self.plan_with(Some(zone), policy)
    }
    /// With the zone that the basis needs.
    pub(super) fn plan_with<S: Instants>(
        &self,
        zone: Option<Zone>,
        policy: Policy,
    ) -> Result<Plan<S>, Error> {
        Plan::new(self, zone, policy)
    }
}

impl<S: Instants> Plan<S> {
    fn new(s: &Schedule, zone: Option<Zone>, policy: Policy) -> Result<Self, Error> {
        let borrowed = zone.as_ref();
        let mut extra = S::default();
        let mut removed = S::default();
        for &t in &s.exceptions {
            for t in instants(borrowed, policy, t)?.into_iter().flatten() {
                removed.insert(t);
            }
        }
        for &t in &s.additions {
            for t in instants(borrowed, policy, t)?.into_iter().flatten() {
                extra.insert(t);
            }
        }
        if let Some(start) = s.start {
            let first = hits(borrowed, policy, start)?;
            if let Some(r) = &s.rule {
                // Refuse undefined combinations here instead of in queries.
                Steps::new(r, borrowed, policy, start)?;
            } else {
                for t in first.into_iter().flatten() {
                    extra.insert(t);
                }
            }
        }
        extra.retain(|&t| !removed.contains(t));
        Ok(Self {
            schedule: s.clone(),
            zone,
            policy,
            extra,
            removed,
        })
    }
    pub fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        self.successor(after.0 + 1, work)
    }
    pub(crate) fn successor(&self, lo: i64, work: usize) -> Result<Next, Error> {
        if self.known_empty() {
            return Ok(Next::KnownEmpty);
        }
        #[cfg(feature = "iana")]
        if let Some(reply) = self.shortcut(lo) {
            // Computing one period and its label is one unit.
            if work == 0 {
                return Err(Error::BudgetExceeded);
            }
            effort::spend();
            return match reply {
                Reply::At(t) => Ok(Next::At(Instant(t))),
                Reply::Exhausted => Ok(Next::Exhausted),
                Reply::Fail(e) => Err(e),
            };
        }
        let items = self.collect(lo, END, 1, work)?;
        Ok(items
            .point()
            .map_or(Next::Exhausted, |t| Next::At(Instant(t))))
    }
    /// Whether there is neither a rule nor a date.
    pub(super) fn known_empty(&self) -> bool {
        self.schedule.rule.is_none() && self.extra.is_empty()
    }
    /// Whether no label of the rule can fail a query. False is not a proof.
    pub(super) fn unfailing(&self) -> bool {
        match (&self.schedule.rule, self.schedule.start) {
            (Some(_), Some(seed)) => total(self, seed),
            _ => true,
        }
    }
    /// The first occurrence from `lo` on by one computation, where the zone has
    /// at most one change near `lo` and the rule is plain and alone.
    #[cfg(feature = "iana")]
    #[inline(always)]
    pub(super) fn shortcut(&self, lo: i64) -> Option<Reply> {
        let (Some(zone), Some(rule), Some(seed)) =
            (&self.zone, &self.schedule.rule, self.schedule.start)
        else {
            return None;
        };
        if Steps::apply(rule, self.policy)
            || rule.until.is_some()
            || !rule.plain()
            || !self.extra.is_empty()
            || !self.removed.is_empty()
        {
            return None;
        }
        let grid = Grid::new(rule, seed);
        let quota = rule.count.map(i64::from);
        zone.neighborhood(lo).and_then(|n| match n {
            Neighborhood::Stable(offset) => match quota {
                None => grid.dense_next(seed, lo, offset).map(Reply::At),
                // No historical gap or fold can error or skip a slot.
                Some(n) if one_instant(self.policy) => grid
                    .counted_next(seed, lo, offset, n)
                    .map(|t| t.map_or(Reply::Exhausted, Reply::At)),
                _ => None,
            },
            Neighborhood::Change(shift) => {
                grid.lattice(seed)?.successor(lo, shift, self.policy, quota)
            }
        })
    }
    pub(super) fn first_in_window(
        &self,
        window: Range<Instant>,
        work: usize,
    ) -> Result<Option<Instant>, Error> {
        Ok(self
            .collect(window.start.0, window.end.0, 1, work)?
            .point()
            .map(Instant))
    }
    pub fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        Ok(self.collect(t.0, t.0 + 1, 1, work)?.point().is_some())
    }
    /// The same out of a budget that further queries share.
    pub(super) fn holds(&self, t: i64, work: &mut usize) -> Result<bool, Error> {
        let mut out = Retained::new(1);
        let mut budget = Budget(*work);
        out.preload(&self.extra, t..t + 1, 1, &mut budget)?;
        self.generate((0, 0), &mut (), t..t + 1, 1, &mut budget, &mut out)?;
        *work = budget.0;
        Ok(out.point().is_some())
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
            return Err(Error::Invalid(Reason::Cursor));
        }
        self.page(last.0 + 1, window.end.0, limits)
    }
    pub(crate) fn page(&self, lo: i64, hi: i64, l: Limits) -> Result<Page, Error> {
        if lo > hi || l.items == 0 {
            return Err(Error::Invalid(Reason::RangeOrPageSize));
        }
        if l.items > 65536 {
            return Err(Error::InputLimit);
        }
        let (items, more) = self.collect(lo, hi, l.items + 1, l.work)?.page(l.items);
        Ok(Page { items, more })
    }
    fn collect(&self, lo: i64, hi: i64, cap: usize, work: usize) -> Result<Retained<'_, S>, Error> {
        self.collect_from((0, 0), &mut (), lo..hi, cap, work)
    }
    /// Start at a period index with the COUNT used before it, or (0, 0) to
    /// choose as usual. Report every period visited to `reached`. Rules in
    /// elapsed time have no such periods. They ignore the restart and report
    /// nothing.
    pub(super) fn collect_from(
        &self,
        restart: (i64, i64),
        reached: &mut impl Reached,
        Range { start: lo, end: hi }: Range<i64>,
        cap: usize,
        work: usize,
    ) -> Result<Retained<'_, S>, Error> {
        let mut out = Retained::new(cap);
        if lo >= hi {
            return Ok(out);
        }
        let mut budget = Budget(work);
        out.preload(&self.extra, lo..hi, cap, &mut budget)?;
        self.generate(restart, reached, lo..hi, cap, &mut budget, &mut out)?;
        Ok(out)
    }
    /// Add the instants of the rule to `out`.
    fn generate<I: Collect>(
        &self,
        restart: (i64, i64),
        reached: &mut impl Reached,
        Range { start: lo, end: hi }: Range<i64>,
        cap: usize,
        budget: &mut Budget,
        out: &mut Retained<S, I>,
    ) -> Result<(), Error> {
        let (Some(rule), Some(seed)) = (&self.schedule.rule, self.schedule.start) else {
            return Ok(());
        };
        if let Some(steps) = Steps::new(rule, self.zone.as_ref(), self.policy, seed)? {
            return self.step(rule, &steps, lo..hi, cap, budget, out);
        }
        let (stop, local_stop) = match rule.until {
            Some(Until::Utc(t)) => (hi.min(t.0 + 1), END),
            Some(Until::Date(t) | Until::Floating(t)) => (hi, t + 1),
            None => (hi, END),
        };
        // A rule that ends before its start gives nothing.
        if lo < stop && seed < local_stop {
            #[cfg(feature = "iana")]
            if let Some(near) = self.near(rule, seed, lo) {
                let scan = Scan::new(self, rule, seed, lo..stop, local_stop, cap, near);
                return scan.run(restart, budget, out, reached);
            }
            let scan = Scan::new(self, rule, seed, lo..stop, local_stop, cap, ());
            scan.run(restart, budget, out, reached)?;
        }
        Ok(())
    }
    /// What the ends of the occurrences depend on.
    pub(super) fn ends(&self) -> Ends<'_> {
        Ends {
            zone: self.zone.as_ref(),
            policy: self.policy,
            date: self.schedule.basis == Basis::Date,
            periods: self.schedule.ends_of_periods(),
        }
    }
    /// The occurrences that overlap the window of a search. The scan settles
    /// them as it goes, and here once it has found every start.
    pub(super) fn overlaps(&self, mut search: Search, mut work: usize) -> Result<Items, Error> {
        self.gather(&mut search, &mut work)?;
        Ok(search.items)
    }
    /// The same for any collection. What it leaves of `work` is there after it, also
    /// if a rejected label ends it.
    pub(super) fn gather<I: Collect>(
        &self,
        search: &mut Search<I>,
        work: &mut usize,
    ) -> Result<(), Error> {
        let mut budget = Budget(*work);
        let found = self.gather_in(search.least..search.stop(), search, &mut budget);
        *work = budget.0;
        found
    }
    fn gather_in<I: Collect>(
        &self,
        window: Range<i64>,
        search: &mut Search<I>,
        budget: &mut Budget,
    ) -> Result<(), Error> {
        self.settle(i64::MIN, budget, search)?;
        let mut out = Retained::Spans(&mut *search);
        self.generate((0, 0), &mut (), window.clone(), 0, budget, &mut out)?;
        self.settle(window.end, budget, search)?;
        Ok(())
    }
    /// Take the starts of a search for spans up to its cutoff `known`. Read an
    /// explicit date for each item that is wanted and one more for each start
    /// that is not an item, as a query for as many starts does. Returns whether
    /// to continue.
    fn settle<I: Collect>(
        &self,
        known: i64,
        budget: &mut Budget,
        search: &mut Search<I>,
    ) -> Result<bool, Error> {
        while search.items.missing() > 0 {
            while let Some(from) = search.unread() {
                // The end can have come nearer than the last date.
                let window = from..search.stop().max(from);
                let next = self.extra.range(window).next().copied();
                if next.is_some() {
                    budget.charge()?;
                    effort::end();
                }
                search.read(next);
            }
            let Some(start) = search.next(known)? else {
                return Ok(true);
            };
            search.take(start, self.ends(), &mut budget.0)?;
        }
        Ok(false)
    }
    /// The offsets near `lo`, if the rule can gain by them. Slower rules have
    /// at most three periods between the bounds of the zone, which cost less
    /// than the probe.
    #[cfg(feature = "iana")]
    fn near(&self, rule: &RRule, seed: i64, lo: i64) -> Option<Near> {
        let zone = self.zone.as_ref()?;
        let offsets = Grid::new(rule, seed)
            .sub_daily()
            .then(|| zone.neighborhood(lo))??;
        Some(Near { lo, offsets })
    }
    /// The scan of a rule in elapsed time. It stays apart from [`Scan`]: a
    /// step is an instant, not a period of local labels, so there is no
    /// product, offset bound or restart, and the policy was applied to DTSTART.
    fn step<I: Collect>(
        &self,
        rule: &RRule,
        steps: &Steps<'_>,
        Range { start: lo, end: hi }: Range<i64>,
        cap: usize,
        budget: &mut Budget,
        out: &mut Retained<S, I>,
    ) -> Result<(), Error> {
        let limit = quota(rule);
        let stop = hi.min(steps.stop);
        // Every step of a plain rule spends one COUNT, so its index is
        // its rank. Other counted rules inspect each step from DTSTART.
        let plain = rule.plain();
        let mut index = if plain || rule.count.is_none() {
            steps.seek(lo)
        } else {
            0
        };
        let mut used = if plain { index } else { 0 };
        if lo >= stop {
            return Ok(());
        }
        loop {
            let upper = out.cutoff(cap, stop);
            if used >= limit || steps.at(index) >= upper {
                if let Retained::Spans(search) = out {
                    if self.settle(upper, budget, search)? && upper < stop.min(search.stop()) {
                        continue;
                    }
                }
                break;
            }
            budget.charge()?;
            effort::spend();
            let t = steps.at(index);
            index += 1;
            if plain || steps.admits(rule, t)? {
                used += 1;
                if t >= lo {
                    out.offer(t, &self.removed, cap);
                }
            }
        }
        Ok(())
    }
}

/// The COUNT of a rule. No scan can use up the bound without one.
fn quota(rule: &RRule) -> i64 {
    rule.count.map_or(i64::MAX, i64::from)
}

/// Told of every period that a [`Scan`] visits, in order, before the period
/// is searched or charged. `used` is the COUNT spent before it, `start` its
/// first local second and `out` what the query retains so far. A period that
/// a seek skips is not reported.
pub(super) trait Reached {
    /// The least distance between the starts of periods that are kept as
    /// possible restarts, or `None` if none are. A cursor restarts by the
    /// bounds that hold for the whole zone, so [`Scan::approach`] reports the
    /// periods it skips after `wide` that far apart.
    #[cfg(feature = "iana")]
    fn spacing(&self) -> Option<i64> {
        None
    }
    fn reached<S: Instants, I>(&mut self, period: i64, used: i64, start: i64, out: &Retained<S, I>);
}
impl Reached for () {
    fn reached<S: Instants, I>(&mut self, _: i64, _: i64, _: i64, _: &Retained<S, I>) {}
}

/// A scan position: the next period and the COUNT used before it.
#[derive(Clone, Copy)]
struct Place {
    index: i64,
    used: i64,
}

/// How a scan finds its first period without a restart.
#[derive(Clone, Copy)]
enum Seek {
    /// [`Scan::seek_ranked`]
    Ranked,
    /// [`Scan::seek_window`]
    Window,
    /// [`Scan::seek_cycle`], with the mask of [`Candidates::Cycle`]
    Cycle(u8),
    /// [`Scan::seek_uniform`], once the first period has been visited.
    Uniform,
    /// None. Start at DTSTART.
    First,
}

/// Which labels the periods of a rule can hold.
#[derive(Clone, Copy)]
enum Candidates {
    /// One, at the seed's position in the period.
    Tick,
    /// The same, but only in period i of every seven if bit i is set.
    Cycle(u8),
    /// A calendar product, which needs the date of DTSTART.
    Product(Date),
}

/// The candidate labels of one period, in order.
enum Labels<'a> {
    None,
    One(i64),
    Many(Product<'a>),
}

/// Closer bounds on the zone offset than those of the whole zone, if a scan
/// has any. A type and not an option, so that the scans without them do not
/// pay for the question at every label.
trait Nearby {
    /// As [`Neighborhood::offsets`] at `t`, or `None` to use the whole zone.
    /// `t` is at least the start of the window.
    fn offsets(&self, t: i64) -> Option<(i64, i64)>;
    /// The first instant after a change from which on [`Self::offsets`] knows
    /// one offset again, if it does.
    fn settled(&self) -> Option<i64> {
        None
    }
}
impl Nearby for () {
    fn offsets(&self, _: i64) -> Option<(i64, i64)> {
        None
    }
}
/// The offsets in force around the start of the window, `lo`, for rules with
/// many periods between the bounds of the zone. An IANA zone bounds the offset
/// by a day on either side, which is 2,880 periods of a minutely rule.
#[cfg(feature = "iana")]
struct Near {
    lo: i64,
    offsets: Neighborhood,
}
#[cfg(feature = "iana")]
impl Nearby for Near {
    fn offsets(&self, t: i64) -> Option<(i64, i64)> {
        (t <= self.lo + Neighborhood::REACH).then(|| self.offsets.offsets(t))
    }
    fn settled(&self) -> Option<i64> {
        match self.offsets {
            Neighborhood::Stable(_) => None,
            Neighborhood::Change(shift) => Some(shift.at + (shift.after - shift.before).abs() + 1),
        }
    }
}

/// One query of a rule by local labels. Nothing here changes while it runs.
/// The window `lo..stop` is nonempty and already ends with a UTC UNTIL.
struct Scan<'a, N, S = BTreeSet<i64>> {
    plan: &'a Plan<S>,
    rule: &'a RRule,
    seed: i64,
    lo: i64,
    stop: i64,
    /// The first label past a floating or DATE UNTIL, or the civil range.
    local_stop: i64,
    cap: usize,
    limit: i64,
    /// Bounds on the zone offset. The instants of a label x lie in
    /// `x - max..=x - min`.
    min: i64,
    max: i64,
    near: N,
    grid: Grid,
    candidates: Candidates,
    seek: Seek,
}

impl<'a, N: Nearby, S: Instants> Scan<'a, N, S> {
    fn new(
        plan: &'a Plan<S>,
        rule: &'a RRule,
        seed: i64,
        Range {
            start: lo,
            end: stop,
        }: Range<i64>,
        local_stop: i64,
        cap: usize,
        near: N,
    ) -> Self {
        let (min, max) = plan.zone.as_ref().map_or((0, 0), |z| (z.min, z.max));
        let grid = Grid::new(rule, seed);
        let plain = rule.plain() && grid.fixed();
        let skippable = rule.count.is_some() && total(plan, seed);
        let candidates = Candidates::of(rule, seed, plain, skippable);
        Self {
            plan,
            rule,
            seed,
            lo,
            stop,
            local_stop,
            cap,
            limit: quota(rule),
            min,
            max,
            near,
            grid,
            candidates,
            seek: Seek::choose(plan, rule, seed, candidates, skippable),
        }
    }

    /// Seek, then visit period after period until one ends the scan.
    fn run<I: Collect>(
        &self,
        restart: (i64, i64),
        budget: &mut Budget,
        out: &mut Retained<S, I>,
        reached: &mut impl Reached,
    ) -> Result<(), Error> {
        let mut at = self.start(restart);
        // DTSTART clips the first period, so its share of COUNT is known only
        // after a visit, which can also end the scan or fail. The uniform seek
        // is therefore a second seek, made once from the first later period: a
        // restart, which can lie well before the window, or period one.
        let mut uniform = matches!(self.seek, Seek::Uniform);
        loop {
            if uniform && at.index > 0 {
                uniform = false;
                at = self.seek_uniform(at, budget)?;
                #[cfg(feature = "iana")]
                {
                    at = self.approach(at, out, reached);
                }
            }
            if !self.visit(&mut at, budget, out, reached)? {
                return Ok(());
            }
        }
    }

    // Seek contracts. Every seek skips only periods whose labels all precede
    // `wide` or `floor`, so their instants precede the window. None of them can
    // be an occurrence, raise an error or meet the cutoff, which is at least
    // `lo`. A skipped period is not searched, so it costs no work.

    /// No label before this one has an instant in the window.
    fn wide(&self) -> i64 {
        self.lo + self.min
    }
    /// The same, but nearer to the window if there are closer bounds.
    fn floor(&self) -> i64 {
        self.lo + self.near.offsets(self.lo).map_or(self.min, |o| o.0)
    }

    /// Choose the first position. A restart takes precedence.
    fn start(&self, restart: (i64, i64)) -> Place {
        if restart.0 > 0 {
            return self.seek_restart(restart);
        }
        match self.seek {
            Seek::Ranked => self.seek_ranked(),
            Seek::Window => self.seek_window(),
            Seek::Cycle(mask) => self.seek_cycle(mask),
            Seek::Uniform | Seek::First => Place { index: 0, used: 0 },
        }
    }
    /// Continue at the restart of a cursor.
    ///
    /// The caller has checked that the period starts at or before `lo + min`.
    /// The COUNT is what the scans of the earlier pages had used there.
    fn seek_restart(&self, (index, used): (i64, i64)) -> Place {
        Place { index, used }
    }
    /// The first period whose only label is at or after `lo`, without a zone.
    ///
    /// Every period spends one COUNT, so the index is the COUNT a scan would
    /// have used, or at least the limit if that scan would have ended.
    fn seek_ranked(&self) -> Place {
        let index = self.grid.first_grid_hit(self.seed, self.lo);
        Place { index, used: index }
    }
    /// The last period that starts at or before `floor`, or else the first
    /// one, for a rule without COUNT. There is no COUNT to keep.
    fn seek_window(&self) -> Place {
        Place {
            index: self.grid.seek(self.floor()),
            used: 0,
        }
    }
    /// Skip whole cycles of seven daily periods before the one that holds
    /// `wide`.
    ///
    /// Each cycle has one candidate for every bit of `mask`. A scan spends one
    /// COUNT for each candidate, and this uses the same. At least one COUNT is
    /// left, so the scan would not have ended earlier.
    fn seek_cycle(&self, mask: u8) -> Place {
        let hits = i64::from(mask.count_ones());
        let cycles = (self.grid.seek(self.wide()) / 7).min((self.limit - 1) / hits);
        Place {
            index: cycles * 7,
            used: cycles * hits,
        }
    }
    /// Skip periods from `from`, which is not the first one, to the one that
    /// holds `wide`.
    ///
    /// All of them have as many candidates as that period, none before
    /// DTSTART. A scan spends one COUNT for each candidate, and this uses the
    /// same. At least one COUNT is left, so the scan would not have ended
    /// earlier. The period in which COUNT runs out is not skipped.
    ///
    /// Evaluating that period to count its candidates is one unit.
    fn seek_uniform(&self, from: Place, budget: &mut Budget) -> Result<Place, Error> {
        let ahead = self.grid.seek(self.wide()) - from.index;
        if ahead <= 0 || from.used >= self.limit {
            return Ok(from);
        }
        let Some(period) = self.grid.period(from.index) else {
            return Ok(from);
        };
        let each = match self.candidates {
            Candidates::Tick => 1,
            _ => {
                budget.charge()?;
                match self.labels(from.index, period) {
                    Labels::None => 0,
                    Labels::One(_) => 1,
                    Labels::Many(product) => product.len() as i64,
                }
            }
        };
        let skipped = if each == 0 {
            ahead
        } else {
            ahead.min((self.limit - from.used - 1) / each)
        };
        Ok(Place {
            index: from.index + skipped,
            used: from.used + skipped * each,
        })
    }

    /// Skip periods of a sub-daily uniform rule from `from`, where
    /// [`Self::seek_uniform`] ends, to the one that holds `floor`.
    ///
    /// Such a rule is plain, so each period spends one COUNT. Unlike there,
    /// COUNT can run out in a skipped period: none of them holds an occurrence
    /// of the window, and the scan ends at the next one without a search.
    ///
    /// A cursor can need a restart among these periods. A visit of each would
    /// keep `from` and then the first one that starts far enough after the
    /// last one kept. Periods are equally long, so those are a fixed number
    /// apart and no others are reported. `from` holds `wide` or is later,
    /// unless COUNT ends the skip, so their number is bounded.
    #[cfg(feature = "iana")]
    fn approach<I>(&self, from: Place, out: &Retained<S, I>, reached: &mut impl Reached) -> Place {
        if self.near.offsets(self.lo).is_none() {
            return from;
        }
        let ahead = self.grid.seek(self.floor()) - from.index;
        let skipped = ahead.min(self.limit - from.used);
        if skipped <= 0 {
            return from;
        }
        if let Some(spacing) = reached.spacing() {
            let step = self.grid.spanning(spacing);
            let mut i = 0;
            while i < skipped {
                if let Some(period) = self.grid.period(from.index + i) {
                    reached.reached(from.index + i, from.used + i, period.start, out);
                }
                i += step;
            }
        }
        Place {
            index: from.index + skipped,
            used: from.used + skipped,
        }
    }

    /// The candidates of a period, which may precede DTSTART in the first.
    fn labels(&self, index: i64, period: Period) -> Labels<'a> {
        match self.candidates {
            Candidates::Cycle(mask) if mask & (1 << (index % 7)) == 0 => {
                effort::spend();
                Labels::None
            }
            Candidates::Tick | Candidates::Cycle(_) => {
                match self.grid.plain_tick(self.seed, index) {
                    Some(label) => Labels::One(label),
                    None => Labels::None,
                }
            }
            Candidates::Product(anchor) => match self.rule.product(self.seed, anchor, period) {
                Some(product) => Labels::Many(product),
                None => Labels::None,
            },
        }
    }

    /// Search the period at `at` and advance past it. False ends the scan:
    /// there is no such period, or no later label can change the result.
    ///
    /// A period costs one unit, which includes its first candidate. Every
    /// further candidate costs one. A period or further candidate that ends
    /// the scan is free. One before DTSTART is not.
    fn visit<I: Collect>(
        &self,
        at: &mut Place,
        budget: &mut Budget,
        out: &mut Retained<S, I>,
        reached: &mut impl Reached,
    ) -> Result<bool, Error> {
        let Some(period) = self.grid.period(at.index) else {
            return Ok(false);
        };
        reached.reached(at.index, at.used, period.start, out);
        if self.open(period.start, at.used, budget, out)?.is_none() {
            return Ok(false);
        }
        budget.charge()?;
        let labels = self.labels(at.index, period);
        at.index += 1;
        match labels {
            Labels::None => {}
            Labels::One(label) => return self.candidate(label, true, &mut at.used, budget, out),
            Labels::Many(product) => {
                let count = product.len();
                let mut i = 0;
                while i < count {
                    if !self.candidate(product.label(i), i == 0, &mut at.used, budget, out)? {
                        return Ok(false);
                    }
                    i += 1;
                }
            }
        }
        Ok(true)
    }
    /// Examine one candidate. The `first` of a period is paid for with it. Any
    /// other costs one unit unless it ends the scan.
    /// False ends the scan: neither this label nor a later one can change the
    /// result. A label before DTSTART is no occurrence and spends no COUNT.
    // Two callers otherwise keep it out of line, at 13% on a page of 16.
    #[inline(always)]
    fn candidate<I: Collect>(
        &self,
        label: i64,
        first: bool,
        used: &mut i64,
        budget: &mut Budget,
        out: &mut Retained<S, I>,
    ) -> Result<bool, Error> {
        let Some(upper) = self.open(label, *used, budget, out)? else {
            return Ok(false);
        };
        if !first {
            budget.charge()?;
        }
        if label >= self.seed && self.resolve(label, upper, out)? {
            *used += 1;
        }
        Ok(true)
    }
    /// The bound for the instants of `label` that matter, or `None` if neither
    /// it nor a later label can change the result.
    #[inline(always)]
    fn open<I: Collect>(
        &self,
        label: i64,
        used: i64,
        budget: &mut Budget,
        out: &mut Retained<S, I>,
    ) -> Result<Option<i64>, Error> {
        if let Retained::Spans(search) = out {
            return self.open_spans(label, used, budget, search);
        }
        let upper = out.cutoff(self.cap, self.stop);
        Ok((!self.ended(label, used, upper)).then_some(upper))
    }
    /// The same in a search for spans, which can need further starts once those
    /// before the cutoff are settled. So the whole window matters.
    #[inline(never)]
    fn open_spans<I: Collect>(
        &self,
        label: i64,
        used: i64,
        budget: &mut Budget,
        search: &mut Search<I>,
    ) -> Result<Option<i64>, Error> {
        loop {
            let upper = self.stop.min(search.cutoff());
            if !self.ended(label, used, upper) && label < self.past(upper) {
                return Ok(Some(self.stop));
            }
            if !self.plan.settle(upper, budget, search)? || upper >= self.stop.min(search.stop()) {
                return Ok(None);
            }
        }
    }
    /// No label from this one on has an instant before `upper`. After a change
    /// to a lesser offset that can be nearer than [`Self::ahead`] says, and a
    /// search with a later cutoff would use it.
    fn past(&self, upper: i64) -> i64 {
        match self.near.settled() {
            Some(t) if upper <= t => match self.near.offsets(t) {
                Some((_, max)) => t + max,
                None => i64::MAX,
            },
            _ => i64::MAX,
        }
    }
    /// Whether no label from `label` on can change the result, given the COUNT
    /// used and the cutoff.
    fn ended(&self, label: i64, used: i64, upper: i64) -> bool {
        label >= self.local_stop || used >= self.limit || label - self.ahead(upper) >= upper
    }
    /// A bound on the offset such that no label from `upper` plus it on has an
    /// instant before `upper`, which is at least `lo`.
    fn ahead(&self, upper: i64) -> i64 {
        self.near.offsets(upper).map_or(self.max, |o| o.1)
    }
    /// Retain the instants of a label that are in the window. An error of the
    /// policy counts only if an instant from the window up to `upper` is at
    /// stake, or before the window in a counted rule. Returns whether the
    /// label spends one COUNT.
    fn resolve<I: Collect>(
        &self,
        label: i64,
        upper: i64,
        out: &mut Retained<S, I>,
    ) -> Result<bool, Error> {
        let from = if self.rule.count.is_some() {
            i64::MIN
        } else {
            self.lo
        };
        let zone = self.plan.zone.as_ref();
        effort::label();
        let found = super::zone::relevant_hits(zone, self.plan.policy, label, from..upper);
        let candidate = match found {
            Ok(candidate) => candidate,
            Err(error) => {
                if let (Retained::Spans(search), Some(zone)) = (out, zone) {
                    // It counts only if the search needs a later start.
                    search.reject(zone.mapping(label)?, error);
                    return Ok(false);
                }
                return Err(error);
            }
        };
        let [first, second] = candidate.hits;
        self.offer(first, out);
        self.offer(second, out);
        Ok(candidate.consumes)
    }
    /// Retain an instant of a label if it is in the window and not removed.
    fn offer<I: Collect>(&self, hit: Option<i64>, out: &mut Retained<S, I>) {
        if let Some(t) = hit {
            if t >= self.lo && t < self.stop {
                out.offer(t, &self.plan.removed, self.cap);
            }
        }
    }
}

/// Whether every label from DTSTART on resolves without an error and spends
/// one COUNT.
fn total<S>(plan: &Plan<S>, seed: i64) -> bool {
    match &plan.zone {
        Some(zone) => zone.total() && one_instant(plan.policy) && seed >= DAY,
        None => true,
    }
}

impl Candidates {
    /// `plain` rules have fixed periods and no selectors. A weekday cycle is
    /// used only where its seek applies, which needs a `skippable` prefix.
    fn of(rule: &RRule, seed: i64, plain: bool, skippable: bool) -> Self {
        if plain {
            return Self::Tick;
        }
        let cycle = if skippable {
            rule.weekday_cycle(seed / DAY)
        } else {
            None
        };
        match cycle {
            Some(mask) => Self::Cycle(mask),
            None => Self::Product(date(seed / DAY)),
        }
    }
}

impl Seek {
    /// The seek that applies to a rule. The prefix of a counted rule is
    /// `skippable` if its labels are [`total`].
    fn choose<S>(
        plan: &Plan<S>,
        rule: &RRule,
        seed: i64,
        candidates: Candidates,
        skippable: bool,
    ) -> Self {
        match candidates {
            Candidates::Tick if plan.zone.is_none() => Self::Ranked,
            _ if rule.count.is_none() => Self::Window,
            Candidates::Cycle(mask) => Self::Cycle(mask),
            _ if skippable && rule.uniform(date(seed / DAY)) => Self::Uniform,
            _ => Self::First,
        }
    }
}

/// Whether local labels resolve as under `PRE_TRANSITION`, which gives every
/// gap and fold one instant. Rules that step in elapsed time do not get here,
/// so `sub_daily` does not matter.
fn one_instant(policy: Policy) -> bool {
    policy.gap == PRE_TRANSITION.gap && policy.overlap == PRE_TRANSITION.overlap
}

/// Units of work done, counted where the work happens and not where it is
/// charged, so that tests can compare the two.
pub(super) mod effort {
    /// One step other than resolving a label.
    #[cfg(not(test))]
    pub fn spend() {}
    /// One label resolved. The first after a step belongs to that step.
    #[cfg(not(test))]
    pub fn label() {}
    /// One end computed or date read, which no label belongs to.
    #[cfg(not(test))]
    pub fn end() {}
    #[cfg(test)]
    pub use counted::{end, label, measure, spend};
    #[cfg(test)]
    mod counted {
        extern crate std;
        use core::cell::Cell;
        std::thread_local! {
            static SPENT: Cell<usize> = const { Cell::new(0) };
            static FIRST: Cell<bool> = const { Cell::new(false) };
        }
        pub fn spend() {
            SPENT.with(|n| n.set(n.get() + 1));
            FIRST.with(|first| first.set(true));
        }
        pub fn end() {
            SPENT.with(|n| n.set(n.get() + 1));
        }
        pub fn label() {
            if !FIRST.with(|first| first.replace(false)) {
                SPENT.with(|n| n.set(n.get() + 1));
            }
        }
        pub fn measure<T>(call: impl FnOnce() -> T) -> (T, usize) {
            SPENT.with(|n| n.set(0));
            FIRST.with(|first| first.set(false));
            let out = call();
            (out, SPENT.with(Cell::get))
        }
    }
}

#[cfg(test)]
#[path = "work_tests.rs"]
pub(in crate::recurrence) mod work_tests;

#[cfg(test)]
#[path = "mode_tests.rs"]
mod mode_tests;

#[cfg(all(kani, occura_partition, not(feature = "iana")))]
mod contracts {
    use super::*;
    use core::sync::atomic::{AtomicI64, AtomicUsize, Ordering::Relaxed};

    // Record the request at the collector boundary. Always fail to keep
    // allocation and tree iteration outside this contract.
    static LO: AtomicI64 = AtomicI64::new(-1);
    static HI: AtomicI64 = AtomicI64::new(-1);
    static CAP: AtomicUsize = AtomicUsize::new(usize::MAX);
    static WORK: AtomicUsize = AtomicUsize::new(usize::MAX);
    static NONEMPTY: AtomicUsize = AtomicUsize::new(usize::MAX);
    #[allow(dead_code)]
    struct Empty<T, A>(core::marker::PhantomData<(T, A)>);
    #[allow(dead_code)]
    impl<T, A: alloc::alloc::Allocator + Clone> Empty<T, A> {
        fn is_empty(_: &BTreeSet<T, A>) -> bool {
            NONEMPTY.load(Relaxed) == usize::MAX
        }
    }

    impl<S: Instants> Plan<S> {
        fn record(
            &self,
            lo: i64,
            hi: i64,
            cap: usize,
            work: usize,
        ) -> Result<Retained<'_, S>, Error> {
            let previous = LO.load(Relaxed);
            assert!(previous == -1);
            LO.store(lo, Relaxed);
            HI.store(hi, Relaxed);
            CAP.store(cap, Relaxed);
            WORK.store(work, Relaxed);
            Err(Error::BudgetExceeded)
        }
    }

    fn tick() -> Instant {
        let t: i64 = kani::any();
        kani::assume((0..315537897600).contains(&t));
        Instant(t)
    }

    #[kani::proof]
    #[kani::unwind(24)]
    #[kani::stub(Plan::collect, Plan::record)]
    fn query_windows() {
        let ranked: bool = kani::any();
        let s = if ranked {
            Schedule {
                start: Some(0),
                rule: Some(super::super::RRule::plain_grid(
                    super::super::rule::Freq::Secondly,
                    1,
                    0,
                )),
                ..Schedule::default()
            }
        } else {
            Schedule::default()
        };
        let p = Plan {
            schedule: s,
            zone: None,
            policy: PRE_TRANSITION,
            extra: BTreeSet::new(),
            removed: BTreeSet::new(),
        };
        let start = tick();
        let end = tick();
        let last = tick();
        let limits = Limits {
            work: kani::any(),
            items: kani::any(),
        };
        let resume: bool = kani::any();
        let result = if resume {
            p.resume(start..end, last, limits)
        } else {
            p.between(start..end, limits)
        };
        let error = result.unwrap_err();
        if resume && (last < start || last >= end) {
            assert!(error == Error::Invalid(Reason::Cursor));
        } else if start > end || limits.items == 0 {
            assert!(error == Error::Invalid(Reason::RangeOrPageSize));
        } else if limits.items >= 65537 {
            assert!(error == Error::InputLimit);
        } else {
            assert!(error == Error::BudgetExceeded);
            let lower = if resume { last.0 + 1 } else { start.0 };
            assert!(LO.load(Relaxed) == lower);
            assert!(HI.load(Relaxed) == end.0);
            assert!(CAP.load(Relaxed) == limits.items + 1);
            assert!(WORK.load(Relaxed) == limits.work);
            kani::cover!(resume && lower == end.0, "resume at final tick");
            kani::cover!(
                ranked && resume && lower == end.0 && limits.items == 65536,
                "ranked empty suffix"
            );
            kani::cover!(!ranked && !resume && start == end, "rule-free empty range");
            kani::cover!(!resume && limits.items == 65536, "largest page");
            return;
        }
        assert!(LO.load(Relaxed) == -1);
    }

    #[kani::proof]
    #[kani::unwind(5)]
    #[kani::stub(Plan::collect, Plan::record)]
    #[kani::stub(BTreeSet::is_empty, Empty::is_empty)]
    fn query_points() {
        let s = Schedule::default();
        let p = Plan {
            schedule: s,
            zone: None,
            policy: PRE_TRANSITION,
            extra: BTreeSet::new(),
            removed: BTreeSet::new(),
        };
        let t = tick();
        let work = kani::any();
        let next: bool = kani::any();
        if next {
            assert!(p.next(t, work) == Ok(Next::KnownEmpty));
            assert!(LO.load(Relaxed) == -1);
            NONEMPTY.store(1, Relaxed);
            assert!(p.next(t, work) == Err(Error::BudgetExceeded));
            assert!(LO.load(Relaxed) == t.0 + 1);
            assert!(HI.load(Relaxed) == 315537897600);
            kani::cover!(t.0 == 315537897599, "strict next at upper edge");
        } else {
            assert!(p.matches(t, work) == Err(Error::BudgetExceeded));
            assert!(LO.load(Relaxed) == t.0);
            assert!(HI.load(Relaxed) == t.0 + 1);
            kani::cover!(t.0 == 0, "match at lower edge");
        }
        assert!(CAP.load(Relaxed) == 1);
        assert!(WORK.load(Relaxed) == work);
    }
}

#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::stub(date, first_day)]
#[kani::unwind(5)]
fn collector_filtered() {
    filtered_case::<false, false, false, false>();
}

#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::stub(date, first_day)]
#[kani::unwind(3)]
fn compile_filtered() {
    filtered_case::<true, false, false, false>();
}

#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::stub(date, first_day)]
#[kani::unwind(3)]
fn compile_minute() {
    filtered_case::<true, true, false, false>();
}

#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::stub(date, first_day)]
#[kani::unwind(3)]
fn collector_minute() {
    filtered_case::<false, true, false, false>();
}

#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::stub(date, first_day)]
#[kani::unwind(3)]
fn matches_minute() {
    filtered_case::<false, true, true, false>();
}

#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::stub(date, first_day)]
#[kani::unwind(5)]
fn matches_filtered() {
    filtered_case::<false, false, true, false>();
}

#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::stub(date, first_day)]
#[kani::unwind(3)]
fn page_minute() {
    filtered_case::<false, true, false, true>();
}

/// One part of the check that `page_minute` does whole. SECONDLY does not fit
/// in memory unless the query, COUNT, EXDATE and RDATE are fixed. The work
/// budget stays symbolic. A test in design/formats.rs checks that the parts
/// cover every combination.
#[cfg(all(kani, occura_small_set))]
macro_rules! page_part {
    ($name:ident, $past:literal, $count:literal, $exclude:literal, $add:literal) => {
        #[kani::proof]
        #[kani::stub(date, first_day)]
        #[kani::unwind(5)]
        fn $name() {
            filtered_values::<false, false, false, true>($past, $count, $exclude, $add);
        }
    };
}

#[cfg(all(kani, occura_small_set))]
page_part!(page_between_1_plain, false, 1, false, false);
#[cfg(all(kani, occura_small_set))]
page_part!(page_between_1_add, false, 1, false, true);
#[cfg(all(kani, occura_small_set))]
page_part!(page_between_1_exclude, false, 1, true, false);
#[cfg(all(kani, occura_small_set))]
page_part!(page_between_1_both, false, 1, true, true);
#[cfg(all(kani, occura_small_set))]
page_part!(page_between_2_plain, false, 2, false, false);
#[cfg(all(kani, occura_small_set))]
page_part!(page_between_2_add, false, 2, false, true);
#[cfg(all(kani, occura_small_set))]
page_part!(page_between_2_exclude, false, 2, true, false);
#[cfg(all(kani, occura_small_set))]
page_part!(page_between_2_both, false, 2, true, true);
#[cfg(all(kani, occura_small_set))]
page_part!(page_resume_1_plain, true, 1, false, false);
#[cfg(all(kani, occura_small_set))]
page_part!(page_resume_1_add, true, 1, false, true);
#[cfg(all(kani, occura_small_set))]
page_part!(page_resume_1_exclude, true, 1, true, false);
#[cfg(all(kani, occura_small_set))]
page_part!(page_resume_1_both, true, 1, true, true);
#[cfg(all(kani, occura_small_set))]
page_part!(page_resume_2_plain, true, 2, false, false);
#[cfg(all(kani, occura_small_set))]
page_part!(page_resume_2_add, true, 2, false, true);
#[cfg(all(kani, occura_small_set))]
page_part!(page_resume_2_exclude, true, 2, true, false);
#[cfg(all(kani, occura_small_set))]
page_part!(page_resume_2_both, true, 2, true, true);

/// Whether two schedules have the same parts, with the dates as written. `==`
/// sorts the dates, and Kani unrolls that sort until it runs out of memory.
#[cfg(all(kani, occura_small_set))]
fn same(a: &Schedule, b: &Schedule) -> bool {
    let Schedule {
        source: _,
        basis,
        start,
        end,
        rule,
        additions,
        exceptions,
        periods,
    } = a;
    *basis == b.basis
        && *start == b.start
        && *end == b.end
        && *rule == b.rule
        && *additions == b.additions
        && *exceptions == b.exceptions
        && periods.is_none()
        && b.periods.is_none()
}

#[cfg(all(kani, occura_small_set))]
fn filtered_case<const COMPILE: bool, const MINUTE: bool, const POINT: bool, const PAGE: bool>() {
    let count = if kani::any() { 1 } else { 2 };
    filtered_values::<COMPILE, MINUTE, POINT, PAGE>(kani::any(), count, kani::any(), kani::any());
}

/// `past` selects `resume` and only matters for a page.
#[cfg(all(kani, occura_small_set))]
fn filtered_values<const COMPILE: bool, const MINUTE: bool, const POINT: bool, const PAGE: bool>(
    past: bool,
    count: u32,
    exclude: bool,
    add: bool,
) {
    use super::{rule::Freq, RRule};
    use query_set::BTreeSet;
    let work: usize = kani::any();
    let freq = if MINUTE {
        Freq::Minutely
    } else {
        Freq::Secondly
    };
    let mut r = RRule::plain_grid(freq, 1, 0);
    r.seconds = [0, 2].into();
    r.count = Some(count);
    let s = Schedule {
        start: Some(0),
        rule: Some(r),
        additions: if add { alloc::vec![3] } else { Vec::new() },
        exceptions: if exclude { alloc::vec![2] } else { Vec::new() },
        ..Schedule::default()
    };
    if COMPILE {
        let mut checked = s.clone();
        let invalid: bool = kani::any();
        if invalid {
            checked.start = Some(1);
            let rejected = checked.validate() == Err(Error::Unsynchronized);
            assert!(rejected);
            kani::cover!(rejected && add && exclude, "unsynchronized start");
            return;
        }
        let valid = checked.validate().is_ok();
        assert!(valid);
        assert!(same(&checked, &s));
    }
    let mut removed = BTreeSet::new();
    let mut extra = BTreeSet::new();
    if exclude {
        removed.insert(2);
    }
    if add {
        extra.insert(3);
    }
    let plan = Plan {
        schedule: s,
        zone: None,
        policy: PRE_TRANSITION,
        extra,
        removed,
    };
    if COMPILE {
        let Plan::<BTreeSet<i64>> {
            schedule,
            zone,
            policy,
            extra,
            removed,
        } = plan.schedule.plan().unwrap();
        assert!(same(&schedule, &plan.schedule));
        assert!(zone.is_none() && plan.zone.is_none());
        assert!(policy == plan.policy);
        assert!(extra == plan.extra);
        assert!(removed == plan.removed);
        kani::cover!(add && exclude && count == 2, "filtered both sets");
        kani::cover!(!add && !exclude && count == 1, "filtered empty sets");
        return;
    }
    use super::filtered_oracle::{decision, Decision};
    if PAGE {
        let limits = Limits { items: 1, work };
        let window = Instant(1)..Instant(4);
        let result = if past {
            plan.resume(window, Instant(2), limits)
        } else {
            plan.between(window, limits)
        };
        let expected = decision(MINUTE, count, exclude || past, add, work.min(4));
        match expected {
            Decision::Budget => assert!(matches!(result, Err(Error::BudgetExceeded))),
            _ => {
                let page = result.unwrap();
                let first = match expected {
                    Decision::Second => Some(Instant(2)),
                    Decision::Addition => Some(Instant(3)),
                    Decision::Exhausted => None,
                    Decision::Budget => unreachable!(),
                };
                assert!(page.items.len() == usize::from(first.is_some()));
                assert!(page.items.first().copied() == first);
                let cursor = if add && first == Some(Instant(2)) {
                    first
                } else {
                    None
                };
                assert!(page.more == cursor);
                kani::cover!(page.more.is_some(), "lookahead cursor");
                kani::cover!(past && !exclude && count == 2 && add, "resumed addition");
                kani::cover!(!past && exclude && count == 2 && !add, "empty page");
            }
        }
        kani::cover!(
            past && add && count == 2 && work == if MINUTE { 2 } else { 3 },
            "resume short"
        );
        return;
    }
    if POINT {
        let expected = match decision(MINUTE, count, exclude, false, work.min(4)) {
            Decision::Budget => Err(Error::BudgetExceeded),
            Decision::Second => Ok(true),
            Decision::Exhausted => Ok(false),
            Decision::Addition => unreachable!(),
        };
        let answer = plan.matches(Instant(2), work);
        assert!(answer == expected);
        let cost = if MINUTE { 2 } else { 3 };
        kani::cover!(
            count == 2 && !exclude && add && work == cost,
            "outside addition"
        );
        kani::cover!(
            count == 2 && exclude && add && work == cost,
            "removed point"
        );
        kani::cover!(
            count == 2 && !exclude && !add && work == cost - 1,
            "point short"
        );
        kani::cover!(count == 1 && !exclude && !add && work == 1, "past count");
        return;
    }
    let expected = match decision(MINUTE, count, exclude, add, work.min(4)) {
        Decision::Budget => Err(Error::BudgetExceeded),
        Decision::Second => Ok(Next::At(Instant(2))),
        Decision::Addition => Ok(Next::At(Instant(3))),
        Decision::Exhausted => Ok(Next::Exhausted),
    };
    let answer = plan.next(Instant(0), work);
    assert!(answer == expected);
    let cost = if MINUTE { 2 } else { 3 };
    kani::cover!(
        count == 2 && !exclude && !add && work == cost,
        "filtered hit"
    );
    kani::cover!(
        count == 2 && exclude && add && work == cost + 1,
        "excluded fallback"
    );
    kani::cover!(
        count == 2 && exclude && !add && work == cost,
        "excluded exhaustion"
    );
    kani::cover!(count == 2 && !exclude && add && work == cost, "one short");
    kani::cover!(count == 1 && !add && work == 1, "seed exhausts");
}

#[cfg(all(kani, occura_small_set))]
fn first_day(day: i64) -> super::calendar::Date {
    assert!(day == 0);
    super::calendar::Date {
        y: 1,
        m: 1,
        d: 1,
        day,
    }
}

// Both checks share the same symbolic schedules and exact plan boundary.
#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::stub(date, first_day)]
#[kani::unwind(3)]
fn civil_product() {
    civil_case::<false>();
}

// The bound covers a byte comparison of one i64 in the copied schedule.
#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::unwind(10)]
fn civil_compile() {
    civil_case::<true>();
}

#[cfg(all(kani, occura_small_set))]
fn civil_case<const COMPILE: bool>() {
    use super::{
        civil_oracle::{decision, policies, Decision},
        rule::Freq,
        RRule, Transition,
    };
    use query_set::BTreeSet;
    let at = 3600;
    let width = 1800;
    let seed = 1800;
    let local: i64 = kani::any();
    let included: bool = kani::any();
    let fold: bool = kani::any();
    let mode: u8 = kani::any();
    let work: usize = kani::any();
    kani::assume(at <= local && local < at + width && mode <= 4);
    let (old, new) = if fold { (width, 0) } else { (0, width) };
    let changes = [Transition {
        at: Instant(at),
        offset: new as i32,
    }];
    let zone = || Zone::new("Z", "1", old as i32, &changes).unwrap();
    let (gap, overlap) = policies(mode);
    let mut rule = RRule::plain_grid(Freq::Secondly, 1, 0);
    rule.until = Some(Until::Floating(if included { local } else { local - 1 }));
    let extra = at + width;
    let schedule = Schedule {
        basis: Basis::Floating,
        start: Some(seed),
        rule: Some(rule),
        additions: alloc::vec![extra + new],
        ..Schedule::default()
    };
    let policy = Policy {
        gap,
        overlap,
        ..PRE_TRANSITION
    };
    let mut dates = BTreeSet::new();
    dates.insert(extra);
    let plan = Plan {
        schedule,
        zone: Some(zone()),
        policy,
        extra: dates,
        removed: BTreeSet::new(),
    };
    if COMPILE {
        // Compare every field against the very plan consumed below. The
        // exhaustive pattern also forces new fields to be accounted for.
        let Plan::<BTreeSet<i64>> {
            schedule,
            zone,
            policy,
            extra,
            removed,
        } = plan.schedule.plan_in(zone(), policy).unwrap();
        assert!(same(&schedule, &plan.schedule));
        assert!(zone.unwrap().same_snapshot(plan.zone.as_ref().unwrap()));
        assert!(policy == plan.policy);
        assert!(extra == plan.extra);
        assert!(removed == plan.removed);
        kani::cover!(fold && mode == 4, "fold plan");
        kani::cover!(!fold && mode == 4, "gap plan");
        return;
    }
    let expected = match decision(fold, included, mode, work.min(2), local == at) {
        Decision::Budget => Err(Error::BudgetExceeded),
        Decision::Missing => Err(Error::MissingTime),
        Decision::Repeated => Err(Error::RepeatedTime),
        Decision::Candidate => Ok(Next::At(Instant(local))),
        Decision::Addition => Ok(Next::At(Instant(extra))),
    };
    let answer = plan.next(Instant(local - 1), work);
    assert!(answer == expected);
    kani::cover!(included && fold && mode == 3 && work == 2, "compiled fold");
    kani::cover!(
        included && !fold && mode == 3 && local == at && work == 2,
        "compiled boundary"
    );
    kani::cover!(
        matches!(answer, Err(Error::RepeatedTime)),
        "compiled fold error"
    );
    kani::cover!(
        matches!(answer, Err(Error::MissingTime)),
        "compiled gap error"
    );
    kani::cover!(!included && mode == 4 && work == 1, "compiled addition");
    kani::cover!(included && mode == 4 && work == 1, "compiled shortfall");
}

#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::stub(date, first_day)]
#[kani::unwind(3)]
fn matches_offset_seed_all() {
    offset_case::<false>();
}

#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::stub(date, first_day)]
#[kani::unwind(3)]
#[kani::stub(<[usize]>::sort_unstable, singleton_sort)]
fn matches_offset_seed_last() {
    offset_case::<true>();
}

#[cfg(all(kani, occura_small_set))]
fn offset_case<const LAST: bool>() {
    use super::{rule::Freq, RRule};
    use query_set::BTreeSet;
    let t: i64 = kani::any();
    kani::assume((0..60).contains(&t));
    let work: usize = kani::any();
    let mut r = RRule::plain_grid(Freq::Minutely, 1, 0);
    r.seconds = [0, 2].into();
    r.count = Some(1);
    if LAST {
        r.positions = [-1].into();
    }
    let s = Schedule {
        start: Some(2),
        rule: Some(r),
        ..Schedule::default()
    };
    let plan = Plan {
        schedule: s,
        zone: None,
        policy: PRE_TRANSITION,
        extra: BTreeSet::new(),
        removed: BTreeSet::new(),
    };
    let cost = if LAST || t < 2 { 1 } else { 2 };
    let expected = if work < cost {
        Err(Error::BudgetExceeded)
    } else {
        Ok(t == 2)
    };
    let actual = plan.matches(Instant(t), work);
    assert!(actual == expected);
    if LAST {
        kani::cover!(t < 2 && work == 0, "late first charged");
        kani::cover!(t == 2 && work == 1, "position saves debit");
    } else {
        kani::cover!(t < 2 && work == 1, "late second free");
        kani::cover!(t == 2 && work == 1, "preseed debit");
        kani::cover!(t == 2 && work == 2, "quota preserved");
        kani::cover!(t == 59 && work == 2, "no later hit");
    }
}

#[cfg(all(kani, occura_small_set))]
fn singleton_sort<T: Ord>(values: &mut [T]) {
    assert!(values.len() <= 1);
}

#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::stub(date, first_day)]
#[kani::stub(Grid::period, Grid::record_probe)]
#[kani::stub(super::RRule::product, super::RRule::unfunded_product)]
#[kani::unwind(8)]
fn collector_dispatch() {
    use super::{period::FIRST_PROBE, rule::Freq::*, RRule};
    use query_set::BTreeSet;
    let (kind, mask, zoned, counted, count): (u8, u8, bool, bool, u32) = kani::any();
    kani::assume(kind < 5 && count > 0 && count <= 2147483647);
    let (freq, width) = [
        (Secondly, 1),
        (Minutely, 60),
        (Hourly, 3600),
        (Daily, 86400),
        (Weekly, 604800),
    ][kind as usize];
    let mut rule = RRule::plain_grid(freq, 3, 0);
    rule.dispatch_filters(mask);
    rule.count = counted.then_some(count);
    let schedule = Schedule {
        start: Some(17),
        rule: Some(rule),
        ..Schedule::default()
    };
    let plan = Plan {
        schedule,
        zone: zoned.then(|| Zone::new("Z", "v", -17, &[]).unwrap()),
        policy: PRE_TRANSITION,
        extra: BTreeSet::new(),
        removed: BTreeSet::new(),
    };
    // For SECONDLY the origin is the seed itself. Wider periods start
    // at midnight. Probe both sides of the fourth period start for
    // those wider grids, always before the fourth nominal hit.
    let earlier: bool = kani::any();
    let lo = if earlier && kind != 0 {
        9 * width - 1
    } else {
        9 * width + 16
    };
    let result = plan.collect(lo, END, 1, 0);
    let probe = FIRST_PROBE.load(core::sync::atomic::Ordering::Relaxed);
    let rank = !zoned && mask == 0;
    let expected = if rank {
        3
    } else if counted || (kind == 0 && zoned) {
        0
    } else if zoned || kind == 0 || earlier {
        2
    } else {
        3
    };
    assert!(probe == expected);
    let exhausted = rank && counted && count <= 3;
    assert!(result.is_ok() == exhausted);
    if !exhausted {
        assert!(result == Err(Error::BudgetExceeded));
    }
    kani::cover!(exhausted && count == 3 && kind == 4, "weekly quota met");
    kani::cover!(
        earlier && kind == 4 && mask == 4 && !counted && !zoned && probe == 2,
        "weekly filter seeks"
    );
    kani::cover!(rank && counted && count == 4, "one remaining");
    kani::cover!(zoned && !counted && mask == 0, "offset seek");
    kani::cover!(zoned && counted && mask == 0, "zone replays");
    kani::cover!(!zoned && mask == 1 && counted, "month filter replays");
    kani::cover!(
        !zoned && mask == 128 && !counted && probe == 2,
        "second filter seeks"
    );
}

// Exercise the actual fixed grid, product, collector and next together.
// With a Monday origin, even the fourth WEEKLY period fits in January.
#[cfg(all(kani, occura_small_set))]
mod ranked_next {
    use super::{query_set::BTreeSet, *};
    use crate::recurrence::{calendar::Date, rule::Freq, RRule};

    fn january(day: i64) -> Date {
        assert!((0..31).contains(&day));
        Date {
            y: 1,
            m: 1,
            d: day as u8 + 1,
            day,
        }
    }

    fn check(freq: Freq, width: i64) {
        let (count, exclude, work): (u32, bool, usize) = kani::any();
        kani::assume((1..=2147483647).contains(&count));
        let mut rule = RRule::plain_grid(freq, 1, 0);
        rule.count = Some(count);
        let schedule = Schedule {
            start: Some(17),
            rule: Some(rule),
            ..Schedule::default()
        };
        let third = 17 + 2 * width;
        let fourth = third + width;
        let mut removed = BTreeSet::new();
        if exclude {
            removed.insert(third);
        }
        let plan = Plan {
            schedule,
            zone: None,
            policy: PRE_TRANSITION,
            extra: BTreeSet::new(),
            removed,
        };
        let answer = plan.next(Instant(third - 1), work);
        let expected = if count <= 2 {
            Ok(Next::Exhausted)
        } else if work == 0 {
            Err(Error::BudgetExceeded)
        } else if !exclude {
            Ok(Next::At(Instant(third)))
        } else if count == 3 {
            Ok(Next::Exhausted)
        } else if work == 1 {
            Err(Error::BudgetExceeded)
        } else {
            Ok(Next::At(Instant(fourth)))
        };
        assert!(answer == expected);
        kani::cover!(count == 2 && work == 0, "rank exhausted");
        kani::cover!(count == 3 && !exclude && work == 1, "last eligible hit");
        kani::cover!(count == 3 && exclude && work == 1, "excluded last hit");
        kani::cover!(count == 4 && exclude && work == 1, "second debit missing");
        kani::cover!(count == 2147483647 && exclude && work == 2, "fourth hit");
    }

    #[kani::proof]
    #[kani::stub(date, january)]
    #[kani::unwind(3)]
    fn ranked_next_through_daily() {
        let kind: u8 = kani::any();
        kani::assume(kind < 4);
        let (freq, width) = [
            (Freq::Secondly, 1),
            (Freq::Minutely, 60),
            (Freq::Hourly, 3600),
            (Freq::Daily, 86400),
        ][kind as usize];
        check(freq, width);
    }

    #[kani::proof]
    #[kani::stub(date, january)]
    #[kani::unwind(3)]
    fn ranked_next_weekly() {
        check(Freq::Weekly, 604800);
    }
}

// Model a successful collector independently of recurrence evaluation.
// Any ordered result up to two entries fits every positive page's cap.
#[cfg(all(kani, occura_small_set))]
mod page_conversion {
    use super::{query_set::BTreeSet, *};

    impl<S: Instants> Plan<S> {
        fn supplied_hits(
            &self,
            lo: i64,
            hi: i64,
            cap: usize,
            _: usize,
        ) -> Result<Retained<'_, S>, Error> {
            assert!(cap >= 2 && self.extra.len() <= cap);
            if let Some(first) = self.extra.iter().next() {
                assert!(lo <= *first && *self.extra.last().unwrap() < hi);
            }
            Ok(Retained::Page(self.extra.clone()))
        }
    }

    #[kani::proof]
    #[kani::stub(Plan::collect, Plan::supplied_hits)]
    #[kani::unwind(5)]
    fn page_conversion_success() {
        let (a, b, len, items, resume): (i64, i64, u8, usize, bool) = kani::any();
        kani::assume(0 <= a && a < b && b < END - 1);
        kani::assume(!resume || a > 0);
        kani::assume(len <= 2 && (1..=65536).contains(&items));
        let mut extra = BTreeSet::new();
        if len == 2 {
            extra.insert(b);
        }
        if len > 0 {
            extra.insert(a);
        }
        let schedule = Schedule::default();
        let plan = Plan {
            schedule,
            zone: None,
            policy: PRE_TRANSITION,
            extra,
            removed: BTreeSet::new(),
        };
        let limits = Limits {
            items,
            work: kani::any(),
        };
        let window = Instant(0)..Instant(b + 1);
        let page = if resume {
            plan.resume(window, Instant(a - 1), limits)
        } else {
            plan.between(window, limits)
        }
        .unwrap();
        let trim = len == 2 && items == 1;
        assert!(page.more == trim.then_some(Instant(a)));
        assert!(page.items.len() == items.min(usize::from(len)));
        if len > 0 {
            assert!(page.items[0] == Instant(a));
        }
        if len == 2 && !trim {
            assert!(page.items[1] == Instant(b));
        }
        kani::cover!(resume && trim && b == END - 2, "resume trims lookahead");
        kani::cover!(!resume && len == 2 && items == 2, "exact fit");
        kani::cover!(len == 0 && items == 65536, "empty largest page");
    }
}

// The point collector can return only zero or one hit. Supply its
// response independently of whether a plan has explicit additions.
#[cfg(all(kani, occura_small_set))]
mod point_conversion {
    use super::{query_set::BTreeSet, *};
    use crate::recurrence::{rule::Freq, RRule};
    use core::sync::atomic::{AtomicI64, AtomicUsize, Ordering::Relaxed};

    static LOWER: AtomicI64 = AtomicI64::new(-1);
    static UPPER: AtomicI64 = AtomicI64::new(-1);
    static WORK: AtomicUsize = AtomicUsize::new(usize::MAX);
    // Outside the response encoding. A zero-initialized reply static
    // interferes with empty vector construction under Kani 0.68.0.
    static REPLY: AtomicI64 = AtomicI64::new(i64::MIN);

    impl<S: Instants> Plan<S> {
        fn point_reply(
            &self,
            lo: i64,
            hi: i64,
            cap: usize,
            work: usize,
        ) -> Result<Retained<'_, S>, Error> {
            let previous = LOWER.swap(lo, Relaxed);
            assert!(previous == -1 && cap == 1);
            UPPER.store(hi, Relaxed);
            WORK.store(work, Relaxed);
            let mut hits = S::default();
            match REPLY.load(Relaxed) {
                -4 => return Err(Error::RepeatedTime),
                -3 => return Err(Error::MissingTime),
                -2 => return Err(Error::OutOfRange),
                -1 => return Err(Error::BudgetExceeded),
                0 => (),
                n => {
                    assert!(lo <= n - 1 && n - 1 < hi);
                    hits.insert(n - 1);
                }
            }
            Ok(Retained::Point(hits.last().copied()))
        }
    }

    #[kani::proof]
    #[kani::stub(Plan::collect, Plan::point_reply)]
    #[kani::unwind(5)]
    fn point_outcomes() {
        let rule: bool = kani::any();
        let (x, reply, work): (i64, i64, usize) = kani::any();
        let (next, add): (bool, bool) = kani::any();
        kani::assume(0 <= x && x < END);
        kani::assume(-4 <= reply && reply <= END);
        kani::assume(reply <= 0 || if next { reply - 1 > x } else { reply - 1 == x });
        let unset = REPLY.swap(reply, Relaxed);
        assert!(unset == i64::MIN);
        let schedule = if rule {
            Schedule {
                start: Some(0),
                rule: Some(RRule::plain_grid(Freq::Secondly, 1, 0)),
                ..Schedule::default()
            }
        } else {
            Schedule::default()
        };
        assert!(schedule.additions.capacity() == 0);
        assert!(REPLY.load(Relaxed) == reply);
        let mut extra = BTreeSet::new();
        if add {
            extra.insert(0);
        }
        let p = Plan {
            schedule,
            zone: None,
            policy: PRE_TRANSITION,
            extra,
            removed: BTreeSet::new(),
        };
        let response = match reply {
            -4 => Err(Error::RepeatedTime),
            -3 => Err(Error::MissingTime),
            -2 => Err(Error::OutOfRange),
            -1 => Err(Error::BudgetExceeded),
            0 => Ok(None),
            n => Ok(Some(Instant(n - 1))),
        };
        if next {
            let answer = p.next(Instant(x), work);
            if !rule && !add {
                assert!(answer == Ok(Next::KnownEmpty));
                assert!(LOWER.load(Relaxed) == -1);
                kani::cover!(reply == -1, "empty bypasses budget");
            } else {
                let expected = response.map(|hit| hit.map_or(Next::Exhausted, Next::At));
                assert!(answer == expected);
                kani::cover!(
                    rule && !add && x == END - 1 && reply == 0,
                    "rule exhausted at end"
                );
                kani::cover!(!rule && add && reply == 0, "explicit exhausted");
                kani::cover!(rule && reply == END, "last hit");
                kani::cover!(rule && reply == -4, "forward overlap");
            }
        } else {
            let found = p.matches(Instant(x), work);
            assert!(found == response.map(|hit| hit.is_some()));
            kani::cover!(rule && reply == 1, "match first tick");
            kani::cover!(rule && reply == -3, "forward gap");
            kani::cover!(rule && reply == -2, "forward range error");
            kani::cover!(rule && reply == -1, "forward budget");
        }
        if !next || rule || add {
            assert!(LOWER.load(Relaxed) == x + i64::from(next));
            assert!(UPPER.load(Relaxed) == if next { END } else { x + 1 });
            assert!(WORK.load(Relaxed) == work);
        }
    }
}
