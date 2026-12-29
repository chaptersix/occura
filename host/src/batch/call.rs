use super::columns::{same, span, SHAPE};
use super::{After, Answers, Batch, Due, Earliest, Effort, Entries, Groups, Pairs, Rows};
use super::{ZoneCache, NO_ROW};
use crate::{Detail, Handle, Occurrence, Status, Stop};
use alloc::{collections::BinaryHeap, vec::Vec};
use core::ops::Range;

/// A chunk has as many rows as the call has passed, from the first number to
/// the second. A call that stops early then opens few rows in vain. A chunk
/// also ends once its text has `CHUNK_BYTES`.
pub(super) const CHUNK_FIRST: usize = 16;
pub(super) const CHUNK_ROWS: usize = 4096;
pub(super) const CHUNK_BYTES: usize = 1 << 20;

/// Where the schedules of a call come from.
///
/// The batch functions take it as `&dyn Source`, so that each is compiled once
/// for both kinds. It costs one indirect call for each chunk, not for each row.
pub(super) trait Source {
    fn rows(&self) -> usize;
    /// Pass every row of a valid range in order, as opened rows and the range
    /// of them that is meant, until `each` returns false.
    fn chunks(&self, range: Range<usize>, each: &mut dyn FnMut(&Batch, Range<usize>) -> bool);
}

impl Source for Batch {
    fn rows(&self) -> usize {
        self.len()
    }
    fn chunks(&self, range: Range<usize>, each: &mut dyn FnMut(&Batch, Range<usize>) -> bool) {
        each(self, range);
    }
}

impl Source for Rows<'_> {
    fn rows(&self) -> usize {
        self.len()
    }
    fn chunks(&self, range: Range<usize>, each: &mut dyn FnMut(&Batch, Range<usize>) -> bool) {
        chunked(self, range, &mut ZoneCache::new(), each);
    }
}

/// [`Source::chunks`] of rows that are still to be opened.
pub(super) fn chunked(
    rows: &Rows<'_>,
    range: Range<usize>,
    zones: &mut ZoneCache,
    each: &mut dyn FnMut(&Batch, Range<usize>) -> bool,
) {
    let mut from = range.start;
    while from < range.end {
        let most = (from - range.start).clamp(CHUNK_FIRST, CHUNK_ROWS);
        let (mut to, mut bytes) = (from, 0);
        while to < range.end && to - from < most && bytes < CHUNK_BYTES {
            bytes += rows.text[to].len();
            to += 1;
        }
        let chunk = Batch::build(rows, from..to, zones, true);
        if !each(&chunk, 0..to - from) {
            return;
        }
        from = to;
    }
}

/// The codes of a result.
fn codes<T>(result: &Result<T, Stop>) -> (u32, u32) {
    let reason = result.as_ref().map_or_else(|s| s.detail, |_| Detail::None);
    (Status::of(result).code(), reason.code())
}

/// Where to continue after `done` of the `n` rows from `start`.
fn position(start: usize, done: usize, n: usize) -> Option<usize> {
    (done < n).then_some(start + done)
}

pub(super) fn next(
    source: &dyn Source,
    range: Range<usize>,
    after: After<'_>,
    effort: Effort,
    out: &mut Answers<'_>,
) -> Result<Option<usize>, Stop> {
    let n = span(source.rows(), &range)?;
    same(n, [out.status.len(), out.reason.len(), out.unix.len()])?;
    if let After::Each(cursors) = after {
        same(n, [cursors.len()])?;
    }
    out.status.fill(Status::NotAttempted.code());
    out.reason.fill(0);
    out.unix.fill(0);
    let attempts = effort.rows(n);
    let mut done = 0;
    source.chunks(range.start..range.start + attempts, &mut |batch, rows| {
        let first = batch.repeats(rows.clone(), |i| after.at(done + i));
        for (i, row) in rows.clone().enumerate() {
            let at = done + i;
            if let Some(&f) = first.get(i).filter(|&&f| f < i) {
                out.status[at] = out.status[done + f];
                out.reason[at] = out.reason[done + f];
                out.unix[at] = out.unix[done + f];
                continue;
            }
            let answer = batch.handle(row);
            let answer = answer.and_then(|h| h.next(after.at(at), effort.row));
            (out.status[at], out.reason[at]) = codes(&answer);
            out.unix[at] = answer.unwrap_or(0);
        }
        done += rows.len();
        true
    });
    Ok(position(range.start, attempts, n))
}

/// The items that a call writes for its rows, in columns of one length.
trait Table {
    type Item: Copy;
    fn rows(&mut self) -> &mut [u64];
    /// Copy the items at `from` to `to`, without their rows.
    fn copy(&mut self, from: Range<usize>, to: usize);
    /// Write items from `at`, without their rows.
    fn write(&mut self, at: usize, items: &[Self::Item]);
}

impl Table for Pairs<'_> {
    type Item = i64;
    fn rows(&mut self) -> &mut [u64] {
        self.row
    }
    fn copy(&mut self, from: Range<usize>, to: usize) {
        self.unix.copy_within(from, to);
    }
    fn write(&mut self, at: usize, items: &[i64]) {
        self.unix[at..at + items.len()].copy_from_slice(items);
    }
}

impl Table for Entries<'_> {
    type Item = Occurrence;
    fn rows(&mut self) -> &mut [u64] {
        self.row
    }
    fn copy(&mut self, from: Range<usize>, to: usize) {
        self.key.copy_within(from.clone(), to);
        self.start.copy_within(from.clone(), to);
        self.end.copy_within(from, to);
    }
    fn write(&mut self, at: usize, items: &[Occurrence]) {
        for (i, item) in items.iter().enumerate() {
            self.key[at + i] = item.key;
            self.start[at + i] = item.start;
            self.end[at + i] = item.end;
        }
    }
}

/// The page of one row for `write_pages`: its items, and whether there are
/// more.
type Items<T> = Result<(Vec<T>, bool), Stop>;

/// Write the page of each row of `range` into `table`, which has `room` items
/// in every column, after its arguments have been checked.
fn write_pages<T: Table>(
    source: &dyn Source,
    range: Range<usize>,
    effort: Effort,
    out: &mut Due<'_>,
    table: &mut T,
    room: usize,
    query: impl Fn(&Handle) -> Items<T::Item>,
) -> (usize, Option<usize>) {
    let n = range.len();
    out.status.fill(Status::NotAttempted.code());
    out.reason.fill(0);
    out.more.fill(false);
    let attempts = effort.rows(n);
    let (mut done, mut used) = (0, 0);
    source.chunks(range.start..range.start + attempts, &mut |batch, rows| {
        let first = batch.repeats(rows.clone(), |_| 0);
        let base = done;
        for (i, row) in rows.enumerate() {
            let number = (range.start + done) as u64;
            if let Some(&f) = first.get(i).filter(|&&f| f < i) {
                // The items are in row order, so those of a row are together.
                let twin = (range.start + base + f) as u64;
                let written = &table.rows()[..used];
                let from = written.partition_point(|&r| r < twin);
                let to = written.partition_point(|&r| r <= twin);
                if to - from > room - used {
                    return false;
                }
                table.copy(from..to, used);
                table.rows()[used..used + to - from].fill(number);
                used += to - from;
                out.status[done] = out.status[base + f];
                out.reason[done] = out.reason[base + f];
                out.more[done] = out.more[base + f];
            } else {
                let page = batch.handle(row).and_then(&query);
                let codes = codes(&page);
                let (items, more) = page.unwrap_or((Vec::new(), false));
                if items.len() > room - used {
                    return false;
                }
                let to = used + items.len();
                table.write(used, &items);
                table.rows()[used..to].fill(number);
                used = to;
                (out.status[done], out.reason[done]) = codes;
                out.more[done] = more;
            }
            done += 1;
        }
        true
    });
    (used, position(range.start, done, n))
}

/// A row is written whole or not at all, so each must fit on its own.
fn fits(max_items: u32, room: usize) -> Result<(), Stop> {
    match usize::try_from(max_items) {
        Ok(items) if items <= room => Ok(()),
        _ => Err(SHAPE),
    }
}

pub(super) fn due(
    source: &dyn Source,
    range: Range<usize>,
    window: Range<i64>,
    max_items: u32,
    effort: Effort,
    out: &mut Due<'_>,
    pairs: &mut Pairs<'_>,
) -> Result<(usize, Option<usize>), Stop> {
    let n = span(source.rows(), &range)?;
    same(n, [out.status.len(), out.reason.len(), out.more.len()])?;
    let room = pairs.row.len();
    same(room, [pairs.unix.len()])?;
    fits(max_items, room)?;
    let query = |h: &Handle| {
        let page = h.between(window.start, window.end, max_items, effort.row)?;
        Ok((page.items, page.more.is_some()))
    };
    Ok(write_pages(source, range, effort, out, pairs, room, query))
}

pub(super) fn spans(
    source: &dyn Source,
    range: Range<usize>,
    window: Range<i64>,
    max_items: u32,
    effort: Effort,
    out: &mut Due<'_>,
    entries: &mut Entries<'_>,
) -> Result<(usize, Option<usize>), Stop> {
    let n = span(source.rows(), &range)?;
    same(n, [out.status.len(), out.reason.len(), out.more.len()])?;
    let room = entries.row.len();
    same(
        room,
        [entries.key.len(), entries.start.len(), entries.end.len()],
    )?;
    fits(max_items, room)?;
    let query = |h: &Handle| {
        let page = h.overlapping(window.start, window.end, max_items, effort.row)?;
        Ok((page.items, page.more.is_some()))
    };
    Ok(write_pages(
        source, range, effort, out, entries, room, query,
    ))
}

pub(super) fn earliest(
    source: &dyn Source,
    range: Range<usize>,
    after: After<'_>,
    effort: Effort,
    out: &mut Answers<'_>,
    best: &mut Earliest<'_>,
) -> Result<Option<usize>, Stop> {
    let most = best.row.len();
    same(most, [best.unix.len()])?;
    if best.len > most {
        return Err(SHAPE);
    }
    let start = range.start;
    let resume = next(source, range, after, effort, out)?;
    // The greatest entry is on top, and leaves for a lesser one.
    let old = best.unix.iter().zip(best.row.iter()).take(best.len);
    let mut heap: BinaryHeap<(i64, u64)> = old.map(|(&t, &r)| (t, r)).collect();
    for entry in found(start, out) {
        if heap.len() < most {
            heap.push(entry);
        } else if let Some(mut top) = heap.peek_mut() {
            if entry < *top {
                *top = entry;
            }
        }
    }
    let sorted = heap.into_sorted_vec();
    best.len = sorted.len();
    for (i, (unix, row)) in sorted.into_iter().enumerate() {
        best.unix[i] = unix;
        best.row[i] = row;
    }
    Ok(resume)
}

pub(super) fn least(
    source: &dyn Source,
    range: Range<usize>,
    group: &[u32],
    after: After<'_>,
    effort: Effort,
    out: &mut Answers<'_>,
    best: &mut Groups<'_>,
) -> Result<Option<usize>, Stop> {
    let groups = best.row.len();
    same(groups, [best.unix.len()])?;
    same(span(source.rows(), &range)?, [group.len()])?;
    let index = |g: u32| usize::try_from(g).ok().filter(|&g| g < groups);
    if group.iter().any(|&g| index(g).is_none()) {
        return Err(SHAPE);
    }
    let start = range.start;
    let resume = next(source, range, after, effort, out)?;
    for (unix, row) in found(start, out) {
        let g = group[row as usize - start] as usize;
        if best.row[g] == NO_ROW || (unix, row) < (best.unix[g], best.row[g]) {
            (best.unix[g], best.row[g]) = (unix, row);
        }
    }
    Ok(resume)
}

/// The occurrences among the answers for the rows from `start`.
fn found<'a>(start: usize, out: &'a Answers<'_>) -> impl Iterator<Item = (i64, u64)> + 'a {
    let rows = out.status.iter().zip(out.unix.iter()).enumerate();
    rows.filter(|(_, (&status, _))| status == Status::Ok.code())
        .map(move |(i, (_, &unix))| (unix, (start + i) as u64))
}

impl Batch {
    /// [`Handle::next`](crate::Handle::next) for each row of `range`.
    ///
    /// Returns the row to continue from if `effort.call` ran out. That row
    /// and those after it are [`Status::NotAttempted`].
    ///
    /// # Errors
    ///
    /// [`Detail::BatchShape`] if a column or the range does not fit. Nothing
    /// is written then. No row can fail the call.
    pub fn next(
        &self,
        range: Range<usize>,
        after: After<'_>,
        effort: Effort,
        out: &mut Answers<'_>,
    ) -> Result<Option<usize>, Stop> {
        next(self, range, after, effort, out)
    }

    /// [`Handle::between`](crate::Handle::between) for each row of `range`,
    /// with at most `max_items` items per row.
    ///
    /// Returns the number of `pairs` written, and the row to continue from if
    /// `effort.call` ran out or the items of that row did not fit. That row
    /// and those after it are [`Status::NotAttempted`] and have no items.
    ///
    /// # Errors
    ///
    /// As [`Batch::next`], and if `pairs` is shorter than `max_items`.
    pub fn due(
        &self,
        range: Range<usize>,
        window: Range<i64>,
        max_items: u32,
        effort: Effort,
        out: &mut Due<'_>,
        pairs: &mut Pairs<'_>,
    ) -> Result<(usize, Option<usize>), Stop> {
        due(self, range, window, max_items, effort, out, pairs)
    }

    /// [`Handle::overlapping`](crate::Handle::overlapping) for each row of
    /// `range`, with at most `max_items` occurrences per row.
    ///
    /// Returns the number of `entries` written, and the row to continue from
    /// if `effort.call` ran out or the items of that row did not fit. That
    /// row and those after it are [`Status::NotAttempted`] and have no items.
    ///
    /// # Errors
    ///
    /// As [`Batch::next`], and if `entries` is shorter than `max_items`.
    pub fn spans(
        &self,
        range: Range<usize>,
        window: Range<i64>,
        max_items: u32,
        effort: Effort,
        out: &mut Due<'_>,
        entries: &mut Entries<'_>,
    ) -> Result<(usize, Option<usize>), Stop> {
        spans(self, range, window, max_items, effort, out, entries)
    }

    /// [`Batch::next`], also adding its results to the least in `best`.
    ///
    /// # Errors
    ///
    /// As [`Batch::next`], also for the columns of `best`.
    pub fn earliest(
        &self,
        range: Range<usize>,
        after: After<'_>,
        effort: Effort,
        out: &mut Answers<'_>,
        best: &mut Earliest<'_>,
    ) -> Result<Option<usize>, Stop> {
        earliest(self, range, after, effort, out, best)
    }

    /// [`Batch::next`], also adding its results to the least of each group.
    /// `group` has an index into `best` for each row of the range.
    ///
    /// # Errors
    ///
    /// As [`Batch::next`], also for the columns of `best`, and for an index
    /// that is not in them.
    pub fn least(
        &self,
        range: Range<usize>,
        group: &[u32],
        after: After<'_>,
        effort: Effort,
        out: &mut Answers<'_>,
        best: &mut Groups<'_>,
    ) -> Result<Option<usize>, Stop> {
        least(self, range, group, after, effort, out, best)
    }
}

impl Rows<'_> {
    /// [`Batch::next`] without keeping the schedules.
    ///
    /// # Errors
    ///
    /// As [`Batch::next`].
    pub fn next(
        &self,
        range: Range<usize>,
        after: After<'_>,
        effort: Effort,
        out: &mut Answers<'_>,
    ) -> Result<Option<usize>, Stop> {
        next(self, range, after, effort, out)
    }

    /// [`Batch::due`] without keeping the schedules.
    ///
    /// # Errors
    ///
    /// As [`Batch::due`].
    pub fn due(
        &self,
        range: Range<usize>,
        window: Range<i64>,
        max_items: u32,
        effort: Effort,
        out: &mut Due<'_>,
        pairs: &mut Pairs<'_>,
    ) -> Result<(usize, Option<usize>), Stop> {
        due(self, range, window, max_items, effort, out, pairs)
    }

    /// [`Batch::spans`] without keeping the schedules.
    ///
    /// # Errors
    ///
    /// As [`Batch::spans`].
    pub fn spans(
        &self,
        range: Range<usize>,
        window: Range<i64>,
        max_items: u32,
        effort: Effort,
        out: &mut Due<'_>,
        entries: &mut Entries<'_>,
    ) -> Result<(usize, Option<usize>), Stop> {
        spans(self, range, window, max_items, effort, out, entries)
    }

    /// [`Batch::earliest`] without keeping the schedules.
    ///
    /// # Errors
    ///
    /// As [`Batch::earliest`].
    pub fn earliest(
        &self,
        range: Range<usize>,
        after: After<'_>,
        effort: Effort,
        out: &mut Answers<'_>,
        best: &mut Earliest<'_>,
    ) -> Result<Option<usize>, Stop> {
        earliest(self, range, after, effort, out, best)
    }

    /// [`Batch::least`] without keeping the schedules.
    ///
    /// # Errors
    ///
    /// As [`Batch::least`].
    pub fn least(
        &self,
        range: Range<usize>,
        group: &[u32],
        after: After<'_>,
        effort: Effort,
        out: &mut Answers<'_>,
        best: &mut Groups<'_>,
    ) -> Result<Option<usize>, Stop> {
        least(self, range, group, after, effort, out, best)
    }
}
