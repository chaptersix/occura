//! The query for occurrences that overlap a window. See "Occurrences that
//! overlap a window" in docs/engine.md.
//!
//! Each format searches its own starts and hands them to a [`Search`], which
//! computes the ends and decides what the answer holds.
use super::{
    calendar::END,
    length::{Ends, Span},
    query::effort,
    resolution::Mapping,
    Error, Instant, IntoQueryTime, Limits, QueryTime, Reason,
};
use alloc::{collections::BTreeSet, vec::Vec};
use core::ops::Range;
#[cfg(verus_keep_ghost)]
#[allow(unused_imports)]
use vstd::prelude::*;
#[cfg(verus_keep_ghost)]
#[path = "../../formal/verus/spans_spec.rs"]
mod spec;

/// One item of a page of [`Spans`]: an occurrence with its start and end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Occurrence {
    key: Instant,
    start: Instant,
    /// Past the last supported instant only until a page is made.
    end: Instant,
}

impl Occurrence {
    pub(super) fn is_at(&self, start: i64) -> bool {
        self.start.0 == start
    }
    /// Keep the later end.
    pub(super) fn extend(&mut self, end: i64) {
        self.end = self.end.max(Instant(end));
    }
    /// What names the occurrence in its plan. It equals the start, except for
    /// an override of a [`Series`](super::Series), which it names by the
    /// original start.
    pub fn key(&self) -> Instant {
        self.key
    }
    pub fn start(&self) -> Instant {
        self.start
    }
    /// The end, which is exclusive. It equals the start for an occurrence of
    /// length zero.
    pub fn end(&self) -> Instant {
        self.end
    }
}

/// A page of the occurrences that overlap a window, in the order of their
/// starts and then of their keys. Ends can be out of order.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Spans {
    items: Vec<Occurrence>,
    more: Option<(Instant, Instant)>,
}

impl Spans {
    /// A page of the items found, whose last one is a lookahead if there are
    /// more than the page can have.
    pub(super) fn new(mut items: Vec<Occurrence>, limits: Limits) -> Self {
        let mut more = None;
        if items.len() > limits.items {
            items.pop();
            more = items.last().map(|item| (item.start, item.key()));
        }
        Self { items, more }
    }
    pub fn items(&self) -> &[Occurrence] {
        &self.items
    }
    /// The start and the key of the last item, if a further occurrence
    /// overlaps the window. Resume with the same window and this pair.
    pub fn more(&self) -> Option<(Instant, Instant)> {
        self.more
    }
}

/// A window and a cursor that leave something to search.
#[derive(Clone, PartialEq)]
pub(super) struct View {
    pub window: Range<QueryTime>,
    pub after: Option<Instant>,
}

impl View {
    /// `None` if no start after `after` can overlap the window.
    pub fn new(window: Range<QueryTime>, after: Option<Instant>) -> Option<Self> {
        let view = Self { window, after };
        (view.window.start < view.window.end && view.from() < view.stop()).then_some(view)
    }
    /// The first second after the cursor.
    fn from(&self) -> i64 {
        self.after.map_or(0, |t| t.0 + 1)
    }
    /// The first whole second at or after the end of the window.
    pub fn stop(&self) -> i64 {
        self.window.end.ceil()
    }
    /// The least start that can overlap the window, if no occurrence is longer
    /// than `reach`.
    pub fn least(&self, reach: i64) -> i64 {
        let start = self.window.start;
        search_bound(start.floor.0, start.ceil(), reach, self.from())
    }
    /// Whether an occurrence that starts before `stop` overlaps the window.
    pub fn meets(&self, start: i64, end: i64) -> bool {
        end > self.window.start.floor.0 || start >= self.window.start.ceil()
    }
}

/// [`View::least`] of a window whose start rounds to `floor` and `ceil`, where
/// `from` is the first second after the cursor. The minimum keeps a zero
/// length that starts at the window.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires
        spec::rounded(floor as int, ceil as int),
        0 <= reach,
    ensures
        r == spec::search_bound(floor as int, ceil as int, reach as int, from as int),
        forall|s: int, e: int|
            from <= s && e - s <= reach && #[trigger] spec::meets(floor as int, ceil as int, s, e)
                ==> r <= s,
))]
fn search_bound(floor: i64, ceil: i64, reach: i64, from: i64) -> i64 {
    ceil.min(floor - reach + 1).max(from)
}

/// The items of an answer, up to a number that is wanted. The last of those is
/// a lookahead, or the only item of a set's member. Its end may be past the
/// last supported instant, and that of any other fails the query.
#[derive(PartialEq)]
pub(super) struct Items {
    found: Vec<Occurrence>,
    want: usize,
}

impl Items {
    pub fn new(want: usize) -> Self {
        Self {
            found: Vec::new(),
            want,
        }
    }
    /// How many more are wanted.
    pub fn missing(&self) -> usize {
        self.want - self.found.len()
    }
    pub fn last_mut(&mut self) -> Option<&mut Occurrence> {
        self.found.last_mut()
    }
    pub fn into_vec(self) -> Vec<Occurrence> {
        self.found
    }
    /// An occurrence whose key is its start.
    pub fn push(&mut self, start: i64, end: i64) -> Result<(), Error> {
        self.push_as(start, start, end)
    }
    pub fn push_as(&mut self, key: i64, start: i64, end: i64) -> Result<(), Error> {
        if end >= END && self.missing() > 1 {
            return Err(Error::OutOfRange);
        }
        self.found.push(Occurrence {
            key: Instant(key),
            start: Instant(start),
            end: Instant(end),
        });
        Ok(())
    }
}

/// What a [`Search`] collects.
pub(super) trait Collect {
    /// How many more starts can be wanted. None ends the search.
    fn missing(&self) -> usize;
    /// No start from here on is wanted. It can decrease with each start taken, but
    /// not below the instant after it.
    fn limit(&self) -> i64 {
        i64::MAX
    }
    /// The search has come to the rejected label that has this first projection. It
    /// ends with an error, and goes on as if that label did not exist without one.
    fn fail(&mut self, _first: i64, error: Error) -> Result<(), Error> {
        Err(error)
    }
    /// Look at the next start of the search, for one unit if its end is
    /// computed. False if it is no item.
    fn take(
        &mut self,
        start: i64,
        view: &View,
        ends: Ends<'_>,
        span: Span,
        work: &mut usize,
    ) -> Result<bool, Error>;
}

impl Collect for Items {
    fn missing(&self) -> usize {
        self.missing()
    }
    fn take(
        &mut self,
        start: i64,
        view: &View,
        ends: Ends<'_>,
        span: Span,
        work: &mut usize,
    ) -> Result<bool, Error> {
        *work = work.checked_sub(1).ok_or(Error::BudgetExceeded)?;
        effort::end();
        let end = ends.end(start, span)?;
        let meets = view.meets(start, end);
        if meets {
            self.push(start, end)?;
        }
        Ok(meets)
    }
}

/// The state of a search for the first items of an answer. A format reports
/// starts and rejected labels in any order. It learns from [`Self::cutoff`]
/// how far it has to search, and then calls [`Self::next`] and
/// [`Self::take`].
///
/// An end is computed only for a start that is known to be the next one. So
/// the search does not go further than one for the same number of starts, and
/// it finds the first fault in their order.
#[derive(PartialEq)]
pub(super) struct Search<I = Items> {
    view: View,
    span: Span,
    /// The least start of the search.
    pub least: i64,
    pub items: I,
    /// The least starts that are not yet taken, as many as are missing.
    pending: BTreeSet<i64>,
    /// Greater ones, only if `pending` is full.
    later: BTreeSet<i64>,
    /// The last start from [`Self::next`]. A later label can give it again.
    last: i64,
    /// The rejected label with the least first projection, and that instant.
    fault: Option<(i64, Error)>,
    /// How many explicit dates of a plan to read, and from where.
    unread: usize,
    from: i64,
}

impl Search {
    pub fn new(view: View, want: usize, ends: Ends<'_>, span: Option<Span>) -> Self {
        let span = ends.span_or_default(span);
        let least = view.least(ends.reach(span));
        Self::over(view, least, span, Items::new(want))
    }
}

impl<I: Collect> Search<I> {
    pub fn over(view: View, least: i64, span: Span, items: I) -> Self {
        Self {
            least,
            view,
            span,
            unread: items.missing(),
            items,
            pending: BTreeSet::new(),
            later: BTreeSet::new(),
            last: -1,
            fault: None,
            from: least,
        }
    }
    /// The end of the search, as far as it is known.
    pub fn stop(&self) -> i64 {
        self.view.stop().min(self.items.limit())
    }
    /// Report a start in the window of the search, more than once if need be.
    pub fn insert(&mut self, start: i64) {
        if start <= self.last {
            return;
        }
        self.pending.insert(start);
        if self.pending.len() > self.items.missing() {
            self.later.extend(self.pending.pop_last());
        }
    }
    /// Report a label that the policy rejects.
    pub fn reject(&mut self, mapping: Mapping, error: Error) {
        let (Mapping::Unique(first)
        | Mapping::Gap {
            backward: first, ..
        }
        | Mapping::Overlap { earlier: first, .. }) = mapping;
        if self.fault.as_ref().is_none_or(|&(t, _)| first < t) {
            self.fault = Some((first, error));
        }
    }
    /// The bound from which on nothing can change the answer, unless a pending
    /// start turns out not to overlap the window. A rejected label does not count
    /// if the search ends at a start that is its first projection. So it leaves
    /// that instant to be searched.
    pub fn cutoff(&self) -> i64 {
        let last = match self.pending.last() {
            // More than are missing, if a collection had items of its own.
            Some(&t) if self.pending.len() >= self.items.missing() => t.min(self.stop()),
            _ => self.stop(),
        };
        let fault = self.fault.as_ref().map_or(last, |&(t, _)| t + 1);
        last.min(fault)
    }
    /// The next start up to the cutoff `known`, where all starts and rejected
    /// labels before `known` have been reported.
    pub fn next(&mut self, known: i64) -> Result<Option<i64>, Error> {
        loop {
            let next = self.pending.first().copied().unwrap_or(i64::MAX);
            let fault = self.fault.as_ref().map_or(i64::MAX, |&(t, _)| t);
            if next <= fault.min(known) {
                self.last = next;
                return Ok(self.pending.pop_first());
            }
            match self.fault.take_if(|&mut (t, _)| t < known) {
                Some((first, error)) => self.items.fail(first, error)?,
                None => return Ok(None),
            }
        }
    }
    /// Look at the next start and compute its end, for one unit. False if no
    /// further item is wanted.
    pub fn take(&mut self, start: i64, ends: Ends<'_>, work: &mut usize) -> Result<bool, Error> {
        if !self.items.take(start, &self.view, ends, self.span, work)? {
            self.unread += 1;
            self.skip();
        }
        Ok(self.items.missing() > 0)
    }
    /// Where to look for the next explicit date, if another one is needed.
    pub fn unread(&self) -> Option<i64> {
        (self.unread > 0).then_some(self.from)
    }
    /// Report that date, or `None` if there is no other.
    pub fn read(&mut self, date: Option<i64>) {
        match date {
            Some(t) => {
                self.unread -= 1;
                self.from = t + 1;
                self.insert(t);
            }
            None => (self.unread, self.from) = (0, self.stop()),
        }
    }
    /// The start from [`Self::next`] is not an item.
    pub fn skip(&mut self) {
        self.pending.extend(self.later.pop_first());
    }
    /// Take every start up to the cutoff `known`. False if no further item is wanted.
    pub fn settle(&mut self, known: i64, ends: Ends<'_>, work: &mut usize) -> Result<bool, Error> {
        while let Some(start) = self.next(known)? {
            if !self.take(start, ends, work)? {
                return Ok(false);
            }
        }
        Ok(true)
    }
}

/// What the queries of each type need.
pub(super) trait Overlap {
    /// The first `want` occurrences that overlap the window, or all of them.
    fn search(&self, view: View, want: usize, work: usize) -> Result<Items, Error>;
}

/// The check of a window, before the types of its bounds are forgotten.
pub(super) fn bounds<T: IntoQueryTime>(window: Range<T>) -> Result<Range<QueryTime>, Error> {
    Ok(window.start.into_query_time()?..window.end.into_query_time()?)
}

/// `overlapping`, or `resume_overlapping` with a cursor.
pub(super) fn page(
    plan: &dyn Overlap,
    window: Range<QueryTime>,
    last: Option<(Instant, Instant)>,
    limits: Limits,
) -> Result<Spans, Error> {
    if last.is_some_and(|(start, key)| start != key) {
        return Err(Error::Invalid(Reason::Cursor));
    }
    check(&window, last, limits)?;
    let items = match View::new(window, last.map(|(start, _)| start)) {
        Some(view) => plan.search(view, limits.items + 1, limits.work)?.found,
        None => Vec::new(),
    };
    Ok(Spans::new(items, limits))
}

/// The arguments of `overlapping` in the order that they are checked.
pub(super) fn check(
    window: &Range<QueryTime>,
    last: Option<(Instant, Instant)>,
    limits: Limits,
) -> Result<(), Error> {
    if last.is_some_and(|(start, _)| start.0 >= window.end.ceil()) {
        return Err(Error::Invalid(Reason::Cursor));
    }
    if window.start > window.end || limits.items == 0 {
        return Err(Error::Invalid(Reason::RangeOrPageSize));
    }
    if limits.items > 65536 {
        return Err(Error::InputLimit);
    }
    Ok(())
}

/// [`Occurrences::spans`](super::Occurrences::spans).
pub(super) fn first(
    plan: &dyn Overlap,
    window: Range<QueryTime>,
    after: Option<Instant>,
    work: usize,
) -> Result<Option<(Instant, Option<Instant>)>, Error> {
    let Some(view) = View::new(window, after) else {
        return Ok(None);
    };
    let items = plan.search(view, 1, work)?.found;
    Ok(items.first().map(answer))
}
/// An item for a set, without an end that cannot be reported.
pub(super) fn answer(item: &Occurrence) -> (Instant, Option<Instant>) {
    (item.start, (item.end.0 < END).then_some(item.end))
}

#[cfg(test)]
#[path = "spans_tests.rs"]
pub(in crate::recurrence) mod tests;
