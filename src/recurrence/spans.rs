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

/// One item of a page of [`Spans`]: an occurrence with its start and end.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Occurrence {
    start: Instant,
    /// Past the last supported instant only until a page is made.
    end: Instant,
}

impl Occurrence {
    /// What names the occurrence in its plan. It equals the start.
    pub fn key(&self) -> Instant {
        self.start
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
/// starts. Ends can be out of order.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Spans {
    items: Vec<Occurrence>,
    more: Option<(Instant, Instant)>,
}

impl Spans {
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
        start.ceil().min(start.floor.0 - reach + 1).max(self.from())
    }
    /// Whether an occurrence that starts before `stop` overlaps the window.
    fn meets(&self, start: i64, end: i64) -> bool {
        end > self.window.start.floor.0 || start >= self.window.start.ceil()
    }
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
    pub fn push(&mut self, start: i64, end: i64) -> Result<(), Error> {
        if end >= END && self.missing() > 1 {
            return Err(Error::OutOfRange);
        }
        self.found.push(Occurrence {
            start: Instant(start),
            end: Instant(end),
        });
        Ok(())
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
pub(super) struct Search {
    view: View,
    span: Span,
    /// The least start of the search.
    pub least: i64,
    pub items: Items,
    /// The least starts that are not yet taken, as many as are missing.
    pending: BTreeSet<i64>,
    /// Greater ones, only if `pending` is full.
    later: BTreeSet<i64>,
    /// The last start from [`Self::next`]. A later label can give it again.
    last: i64,
    /// The rejected label with the least first projection, and that instant.
    fault: Option<(i64, Error)>,
    /// Whether a label can be rejected. If so, one with its first projection at
    /// the last start fails the query, and the search has to look for it.
    pub strict: bool,
    /// How many explicit dates of a plan to read, and from where.
    unread: usize,
    from: i64,
}

impl Search {
    pub fn new(view: View, want: usize, ends: Ends<'_>, span: Option<Span>) -> Self {
        let span = ends.span_or_default(span);
        let least = view.least(ends.reach(span));
        Self {
            least,
            view,
            span,
            items: Items::new(want),
            pending: BTreeSet::new(),
            later: BTreeSet::new(),
            last: -1,
            fault: None,
            strict: true,
            unread: want,
            from: least,
        }
    }
    pub fn stop(&self) -> i64 {
        self.view.stop()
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
    /// start turns out not to overlap the window.
    pub fn cutoff(&self) -> i64 {
        let last = match self.pending.last() {
            Some(&t) if self.pending.len() == self.items.missing() => t + i64::from(self.strict),
            _ => self.stop(),
        };
        let fault = self.fault.as_ref().map_or(last, |&(t, _)| t);
        last.min(fault)
    }
    /// The next start up to the cutoff `known`, where all starts and rejected
    /// labels before `known` have been reported.
    pub fn next(&mut self, known: i64) -> Result<Option<i64>, Error> {
        let next = self.pending.first().copied().unwrap_or(i64::MAX);
        let fault = self.fault.as_ref().map_or(i64::MAX, |&(t, _)| t);
        if next < fault && (next < known || next == known && !self.strict) {
            self.last = next;
            return Ok(self.pending.pop_first());
        }
        match self.fault.take_if(|&mut (t, _)| t <= known) {
            Some((_, error)) => Err(error),
            None => Ok(None),
        }
    }
    /// Compute the end of the next start, for one unit. False if no further
    /// item is wanted.
    pub fn take(&mut self, start: i64, ends: Ends<'_>, work: &mut usize) -> Result<bool, Error> {
        *work = work.checked_sub(1).ok_or(Error::BudgetExceeded)?;
        effort::end();
        let end = ends.end(start, self.span)?;
        if self.view.meets(start, end) {
            self.items.push(start, end)?;
        } else {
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
    if last.is_some_and(|(start, key)| start != key || start.0 >= window.end.ceil()) {
        return Err(Error::Invalid(Reason::Cursor));
    }
    if window.start > window.end || limits.items == 0 {
        return Err(Error::Invalid(Reason::RangeOrPageSize));
    }
    if limits.items > 65536 {
        return Err(Error::InputLimit);
    }
    let mut items = match View::new(window, last.map(|(start, _)| start)) {
        Some(view) => plan.search(view, limits.items + 1, limits.work)?.found,
        None => Vec::new(),
    };
    let mut more = None;
    if items.len() > limits.items {
        items.pop();
        more = items.last().map(|item| (item.start, item.key()));
    }
    Ok(Spans { items, more })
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
    let end = |t: Instant| (t.0 < END).then_some(t);
    Ok(items.first().map(|item| (item.start, end(item.end))))
}

#[cfg(test)]
#[path = "spans_tests.rs"]
mod tests;
