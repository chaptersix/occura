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

/// The least `cap` instants found so far, without repetition.
///
/// A point query has a cap of one and retains just the minimum, even if a
/// later local label projects to an earlier instant. A page needs the entire
/// ordered prefix, plus one instant to tell whether more follow. Its cap is
/// at least two. The collector reaches the set only through these methods.
#[derive(PartialEq)]
pub(super) enum Retained<'a, I = Items> {
    Point(Option<i64>),
    Page(BTreeSet<i64>),
    /// All starts found, in a search for spans, which decides how many of them
    /// it needs. No cap applies. It is borrowed, so that nothing else pays to
    /// drop it.
    Spans(&'a mut Search<I>),
}

impl Retained<'_> {
    /// Nothing found yet, in the form that `cap` calls for.
    fn new(cap: usize) -> Self {
        if cap == 1 {
            Self::Point(None)
        } else {
            Self::Page(BTreeSet::new())
        }
    }
}
impl<I: Collect> Retained<'_, I> {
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
    fn offer(&mut self, t: i64, removed: &BTreeSet<i64>, cap: usize) {
        if !removed.contains(&t) {
            self.insert(t, cap);
        }
    }
    /// Insert the first `cap` explicit additions in a nonempty window, in
    /// order, for one unit each. No later one can be among the least `cap`.
    fn preload(
        &mut self,
        extra: &BTreeSet<i64>,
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
        (set.into_iter().map(Instant).collect(), more)
    }
}

impl<I> Retained<'_, I> {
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

/// The state of a [`Plan`](super::Plan). The methods of the public type that
/// evaluate a query are defined here.
#[derive(Debug, Clone)]
pub struct Plan {
    pub(super) schedule: Schedule,
    pub(super) zone: Option<Zone>,
    pub(super) policy: Policy,
    extra: BTreeSet<i64>,
    removed: BTreeSet<i64>,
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
    pub(super) fn plan(&self) -> Result<Plan, Error> {
        if self.basis != Basis::Utc {
            return Err(Error::MissingZone);
        }
        Plan::new(self, None, PRE_TRANSITION)
    }
    pub(super) fn plan_in(&self, zone: Zone, policy: Policy) -> Result<Plan, Error> {
        if matches!(self.basis, Basis::Utc)
            || matches!(&self.basis,Basis::Zoned(id) if id!=zone.name())
        {
            return Err(Error::MissingZone);
        }
        self.plan_with(Some(zone), policy)
    }
    /// With the zone that the basis needs.
    pub(super) fn plan_with(&self, zone: Option<Zone>, policy: Policy) -> Result<Plan, Error> {
        Plan::new(self, zone, policy)
    }
}

impl Plan {
    fn new(s: &Schedule, zone: Option<Zone>, policy: Policy) -> Result<Self, Error> {
        let borrowed = zone.as_ref();
        let mut extra = BTreeSet::new();
        let mut removed = BTreeSet::new();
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
        extra.retain(|&t| !removed.contains(&t));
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
    fn collect(&self, lo: i64, hi: i64, cap: usize, work: usize) -> Result<Retained<'_>, Error> {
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
    ) -> Result<Retained<'_>, Error> {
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
        out: &mut Retained<I>,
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
    /// The offset bounds of a scan of `grid`. Rules with many periods in a
    /// day gain by the offsets that the zone has. Others keep the bounds that
    /// need no search.
    pub(super) fn offset_bounds(
        &self,
        #[cfg_attr(not(feature = "iana"), allow(unused_variables))] grid: &Grid,
    ) -> (i64, i64) {
        self.zone.as_ref().map_or((0, 0), |zone| {
            #[cfg(feature = "iana")]
            if grid.sub_daily() {
                return zone.envelope();
            }
            (zone.min, zone.max)
        })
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
        out: &mut Retained<I>,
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
    fn reached<I>(&mut self, period: i64, used: i64, start: i64, out: &Retained<I>);
}
impl Reached for () {
    fn reached<I>(&mut self, _: i64, _: i64, _: i64, _: &Retained<I>) {}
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
struct Scan<'a, N> {
    plan: &'a Plan,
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

impl<'a, N: Nearby> Scan<'a, N> {
    fn new(
        plan: &'a Plan,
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
        let grid = Grid::new(rule, seed);
        let (min, max) = plan.offset_bounds(&grid);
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
        out: &mut Retained<I>,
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
    fn approach<I>(&self, from: Place, out: &Retained<I>, reached: &mut impl Reached) -> Place {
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
        out: &mut Retained<I>,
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
        out: &mut Retained<I>,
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
        out: &mut Retained<I>,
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
        out: &mut Retained<I>,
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
    fn offer<I: Collect>(&self, hit: Option<i64>, out: &mut Retained<I>) {
        if let Some(t) = hit {
            if t >= self.lo && t < self.stop {
                out.offer(t, &self.plan.removed, self.cap);
            }
        }
    }
}

/// Whether every label from DTSTART on resolves without an error and spends
/// one COUNT.
fn total(plan: &Plan, seed: i64) -> bool {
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
    fn choose(
        plan: &Plan,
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
