use crate::columns::{array, filled, groups, room, texts, Column, Cursors};
use crate::error::raise;
use crate::instant::read_window;
use crate::schedule::Schedule;
use occura_host::{After, Effort, Handle, Pairs, Status, Stop, ZoneCache, NO_ROW};
use pyo3::exceptions::{PyIndexError, PyMemoryError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyRange, PyString};
use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

/// The most rows of one call to the host. Between two such calls the calling
/// thread looks for signals, so that Ctrl-C works.
const BLOCK: usize = 16_384;

/// How long a call evaluates before it looks for signals again. To look, it
/// takes the interpreter lock, for which it can have to wait.
const SIGNALS: Duration = Duration::from_millis(50);

/// One more than the host accepts for `max_items`. It refuses every greater
/// number in the same way, and would need room for as many pairs.
const MAX_ITEMS: u32 = 65_537;

/// The most pairs or entries that the host writes at a time.
const PAIRS: usize = 4 * MAX_ITEMS as usize;

/// Columns of schedules, one row each. Every call opens them again, in
/// chunks, so that memory does not grow with their number.
#[pyclass(frozen, module = "occura")]
pub struct Rows {
    text: Vec<Py<PyString>>,
    format: Column,
    start: Column,
    zone: Column,
    policy: Column,
    length: Column,
    zones: Zones,
}

/// The zones that earlier calls have loaded. Each call to the host borrows one
/// cache mutably, so there are as many as were ever in use at one time. A cache
/// never changes a result, and only bundled names enter it.
#[derive(Default)]
struct Zones(Mutex<Vec<ZoneCache>>);

impl Zones {
    fn with<T>(&self, call: impl FnOnce(&mut ZoneCache) -> T) -> T {
        let lock = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let mut cache = lock().pop().unwrap_or_default();
        let result = call(&mut cache);
        lock().push(cache);
        result
    }
}

/// A flag that ends the batch calls that were given it, before their next row.
/// Set it from another thread. It stays set.
#[pyclass(frozen, module = "occura")]
#[derive(Default)]
pub struct Cancel(AtomicBool);

#[pymethods]
impl Cancel {
    #[new]
    fn new() -> Self {
        Self::default()
    }

    /// End the calls that have this flag.
    fn cancel(&self) {
        self.0.store(true, Ordering::Relaxed);
    }

    /// Whether `cancel` has been called.
    #[getter]
    fn cancelled(&self) -> bool {
        self.0.load(Ordering::Relaxed)
    }
}

/// The flag of a call.
fn flag<'a>(cancel: Option<&'a Bound<'_, Cancel>>) -> Option<&'a AtomicBool> {
    cancel.map(|cancel| &cancel.get().0)
}

/// Opened schedules, one for each row, for repeated calls.
#[pyclass(frozen, subclass, module = "occura")]
pub struct Batch(Held);

/// What a batch owns. A calendar is kept whole for what it says about its rows.
pub enum Held {
    Rows(occura_host::Batch),
    Calendar(Box<occura_host::Calendar>),
}

impl Batch {
    pub fn new(held: Held) -> Self {
        Self(held)
    }

    fn batch(&self) -> &occura_host::Batch {
        match &self.0 {
            Held::Rows(batch) => batch,
            Held::Calendar(calendar) => calendar.batch(),
        }
    }

    pub fn calendar(&self) -> Option<&occura_host::Calendar> {
        match &self.0 {
            Held::Rows(_) => None,
            Held::Calendar(calendar) => Some(calendar),
        }
    }

    pub fn handle(&self, row: usize) -> Option<Result<&Handle, Stop>> {
        self.batch().get(row)
    }
}

/// The result of `next` for each row of a call. Every column is a
/// `memoryview`.
#[pyclass(frozen, get_all, module = "occura")]
pub struct Answers {
    /// Status codes, uint32.
    status: Py<PyAny>,
    /// Reason codes, uint32.
    reason: Py<PyAny>,
    /// Unix seconds, int64. 0 unless the status is 0.
    unix: Py<PyAny>,
    /// The row to continue from, or None if the call reached its last row.
    resume: Option<usize>,
}

/// `Answers` and the least of them.
#[pyclass(frozen, get_all, module = "occura")]
pub struct Reduced {
    /// As in `Answers`.
    status: Py<PyAny>,
    /// As in `Answers`.
    reason: Py<PyAny>,
    /// As in `Answers`.
    unix: Py<PyAny>,
    /// As in `Answers`.
    resume: Option<usize>,
    /// The least results of this call and of the `best` that it was given.
    best: Py<Best>,
}

/// Rows and their occurrences. Pass it to the next call to add to it.
#[pyclass(frozen, module = "occura")]
pub struct Best {
    entries: Vec<Entry>,
    /// Whether an entry stands for a group, in place of a rank.
    grouped: bool,
    /// The row of each entry, int64. -1 for a group without a result.
    #[pyo3(get)]
    row: Py<PyAny>,
    /// The occurrence of each entry in Unix seconds, int64. 0 for a group
    /// without a result.
    #[pyo3(get)]
    unix: Py<PyAny>,
}

/// An occurrence and its row, in the order of the host: the lesser instant
/// first, and of equal ones the lower row.
type Entry = (i64, u64);

/// A group without a result.
const NONE: Entry = (0, NO_ROW);

/// The occurrences of a window, as pairs of `row` and `unix` in the order of
/// rows and then instants. Every column is a `memoryview`.
#[pyclass(frozen, get_all, module = "occura")]
pub struct Due {
    /// The status code of each row, uint32.
    status: Py<PyAny>,
    /// The reason code of each row, uint32.
    reason: Py<PyAny>,
    /// Whether the window of each row holds more than its pairs, bool.
    more: Py<PyAny>,
    /// The row of each pair, int64.
    row: Py<PyAny>,
    /// The occurrence of each pair in Unix seconds, int64.
    unix: Py<PyAny>,
    /// The row to continue from, or None if the call reached its last row.
    resume: Option<usize>,
}

/// The occurrences that overlap a window, as entries of `row`, `key`, `start`
/// and `end` in the order of rows and then starts. Every column is a
/// `memoryview`.
#[pyclass(frozen, get_all, module = "occura")]
pub struct Entries {
    /// The status code of each row, uint32.
    status: Py<PyAny>,
    /// The reason code of each row, uint32.
    reason: Py<PyAny>,
    /// Whether the window of each row holds more than its entries, bool.
    more: Py<PyAny>,
    /// The row of each entry, int64.
    row: Py<PyAny>,
    /// The key of each occurrence, int64.
    key: Py<PyAny>,
    /// The start of each occurrence in Unix seconds, int64.
    start: Py<PyAny>,
    /// The exclusive end of each occurrence in Unix seconds, int64.
    end: Py<PyAny>,
    /// The row to continue from, or None if the call reached its last row.
    resume: Option<usize>,
}

/// The columns of [`Rows`] as the host reads them.
struct Borrowed<'a> {
    format: Vec<&'a str>,
    text: Vec<&'a str>,
    start: Vec<Option<&'a str>>,
    zone: Vec<Option<&'a str>>,
    policy: Vec<Option<&'a str>>,
    length: Vec<Option<&'a str>>,
}

impl Borrowed<'_> {
    fn rows(&self) -> occura_host::Rows<'_> {
        let Self {
            format,
            text,
            start,
            zone,
            policy,
            length,
        } = self;
        occura_host::Rows::new(format, text, start, zone, policy, length)
            .expect("columns of one length")
    }
}

/// What a call evaluates.
#[derive(Clone, Copy)]
enum Source<'a> {
    /// Only the rows that the call attempts, and the zones loaded before.
    Rows(occura_host::Rows<'a>, &'a Zones, Option<&'a AtomicBool>),
    /// All rows, and the first one of the call.
    Batch(&'a occura_host::Batch, usize, Option<&'a AtomicBool>),
}

impl Source<'_> {
    /// What the host calls the first row of the call.
    fn base(self) -> usize {
        match self {
            Self::Rows(..) => 0,
            Self::Batch(_, first, _) => first,
        }
    }
}

/// Evaluate a method of either source for a range of the rows of the call. The
/// shapes are correct by construction and `effort` does not limit the call.
macro_rules! call {
    ($source:expr, $method:ident($range:expr, $($arg:expr),*)) => {{
        let (base, range) = ($source.base(), $range);
        let range = base + range.start..base + range.end;
        match $source {
            Source::Rows(rows, zones, cancel) => {
                let rows = match cancel {
                    Some(flag) => rows.until(flag),
                    None => rows,
                };
                zones.with(|cache| rows.with_cache(cache).$method(range, $($arg),*))
            }
            Source::Batch(batch, _, Some(flag)) => batch.until(flag).$method(range, $($arg),*),
            Source::Batch(batch, _, None) => batch.$method(range, $($arg),*),
        }
        .expect("columns that fit")
    }};
}

/// The limit of each query. None for the call, because `Extent` has applied
/// it before the rows are divided.
fn limit(effort: u32) -> Effort {
    Effort {
        row: effort,
        call: u64::MAX,
    }
}

/// The options that every call takes.
struct Options<'py> {
    effort: u32,
    call_effort: Option<u64>,
    rows: Option<Bound<'py, PyAny>>,
    threads: usize,
}

/// The rows of a call and how to divide them.
struct Extent {
    /// The first row.
    first: usize,
    /// How many rows the results have.
    rows: usize,
    /// How many of them the limit of the call allows.
    attempts: usize,
    effort: u32,
    threads: usize,
    block: usize,
}

/// Read a `range` of rows.
fn span(rows: Option<&Bound<'_, PyAny>>, total: usize) -> PyResult<Range<usize>> {
    let Some(rows) = rows else {
        return Ok(0..total);
    };
    let range = rows
        .cast::<PyRange>()
        .map_err(|_| PyTypeError::new_err("rows is not a range"))?;
    // A number beyond i128 is not a row either.
    let read = |name| PyResult::Ok(rows.getattr(name)?.extract::<i128>().unwrap_or(-1));
    let (start, stop) = (read("start")?, read("stop")?);
    if read("step")? != 1 || start < 0 || stop < start || stop > total as i128 {
        return Err(PyValueError::new_err(format!(
            "rows is {range}, which does not count up by one within the {total} rows"
        )));
    }
    Ok(start as usize..stop as usize)
}

impl Extent {
    fn new(options: &Options<'_>, total: usize) -> PyResult<Self> {
        let &Options {
            effort,
            call_effort,
            threads,
            ..
        } = options;
        let range = span(options.rows.as_ref(), total)?;
        let rows = range.len();
        // As in docs/host.md: every row that is attempted takes `effort`.
        let paid = call_effort.and_then(|call| call.checked_div(effort.into()));
        let attempts = paid.map_or(rows, |paid| {
            usize::try_from(paid).map_or(rows, |n| n.min(rows))
        });
        if threads == 0 {
            return Err(PyValueError::new_err("threads is 0"));
        }
        // More threads than processors only cost memory.
        let most = thread::available_parallelism().map_or(1, |n| n.get());
        let threads = threads.min(most);
        // Rows differ in cost, so a thread takes a small part at a time.
        let part = attempts.div_ceil(threads * 8);
        let block = if threads == 1 { BLOCK } else { part };
        Ok(Self {
            first: range.start,
            rows,
            attempts,
            effort,
            threads,
            block: block.clamp(1, BLOCK),
        })
    }

    /// The row to continue from after `done` rows.
    fn resume(&self, done: usize) -> Option<usize> {
        (done < self.rows).then_some(self.first + done)
    }

    /// The rows that the limit of the call allows.
    fn attempted(&self) -> Range<usize> {
        self.first..self.first + self.attempts
    }

    /// Block `i`, which has `len` rows, counted from the first of the call.
    fn block(&self, i: usize, len: usize) -> Range<usize> {
        let start = i * self.block;
        start..start + len
    }
}

/// Pass every block to `work` without the interpreter lock, on the calling
/// thread and up to `threads - 1` others. All of them end before this returns.
/// After a block for which `work` returns false, no other is taken. A pending
/// signal also ends the blocks in work, whose results are then dropped: `work`
/// gets a function that says whether to go on.
fn divide<T: Send>(
    py: Python<'_>,
    threads: usize,
    blocks: impl Iterator<Item = T> + Send,
    work: impl Fn(T, &dyn Fn() -> bool) -> bool + Sync,
) -> PyResult<()> {
    py.detach(|| {
        let blocks = Mutex::new(blocks);
        let stop = AtomicBool::new(false);
        let signal = AtomicBool::new(false);
        let take = || {
            if stop.load(Ordering::Relaxed) || signal.load(Ordering::Relaxed) {
                return None;
            }
            blocks.lock().unwrap_or_else(PoisonError::into_inner).next()
        };
        let work = |block, go: &dyn Fn() -> bool| {
            if !work(block, go) {
                stop.store(true, Ordering::Relaxed);
            }
        };
        thread::scope(|scope| {
            for _ in 1..threads {
                let run = || {
                    while let Some(block) = take() {
                        work(block, &|| !signal.load(Ordering::Relaxed));
                    }
                };
                // Fewer threads give the same results.
                if thread::Builder::new().spawn_scoped(scope, run).is_err() {
                    break;
                }
            }
            let (looked, error) = (Cell::new(Instant::now()), RefCell::new(None));
            let go = || {
                if looked.get().elapsed() >= SIGNALS {
                    if let Err(raised) = Python::attach(|py| py.check_signals()) {
                        signal.store(true, Ordering::Relaxed);
                        error.replace(Some(raised));
                    }
                    looked.set(Instant::now());
                }
                !signal.load(Ordering::Relaxed)
            };
            while let Some(block) = take() {
                work(block, &go);
                go();
            }
            error.take().map_or(Ok(()), Err)
        })
    })
}

/// The columns of `Answers` before they become arrays.
struct Next {
    status: Vec<u32>,
    reason: Vec<u32>,
    unix: Vec<i64>,
    /// How many rows were attempted, from the first of the call.
    done: usize,
}

fn next(
    py: Python<'_>,
    source: Source<'_>,
    extent: &Extent,
    after: &Bound<'_, PyAny>,
) -> PyResult<Next> {
    let rows = extent.rows;
    let after = Cursors::read(after, rows)?;
    let mut out = Next {
        status: filled(Status::NotAttempted.code(), rows, "status")?,
        reason: filled(0, rows, "reason")?,
        unix: filled(0, rows, "unix")?,
        done: extent.attempts,
    };
    let block = extent.block;
    // The first row that a cancelled block did not answer.
    let stopped = AtomicUsize::new(extent.attempts);
    let blocks = out.status[..extent.attempts]
        .chunks_mut(block)
        .zip(out.reason.chunks_mut(block))
        .zip(out.unix.chunks_mut(block))
        .enumerate();
    divide(
        py,
        extent.threads,
        blocks,
        |(i, ((status, reason), unix)), _| {
            // The last block of `status` can be shorter than that of the others.
            let len = status.len();
            let after = match &after {
                Cursors::All(after) => After::All(*after),
                Cursors::Each(after) => After::Each(&after[i * block..][..len]),
            };
            let mut out = occura_host::Answers {
                status,
                reason: &mut reason[..len],
                unix: &mut unix[..len],
            };
            let effort = limit(extent.effort);
            let rest = call!(source, next(extent.block(i, len), after, effort, &mut out));
            if let Some(rest) = rest {
                stopped.fetch_min(rest - source.base(), Ordering::Relaxed);
            }
            rest.is_none()
        },
    )?;
    // Later blocks can have answered rows. The results are those of the rows
    // before the one to continue from alone.
    out.done = stopped.into_inner();
    out.status[out.done..].fill(Status::NotAttempted.code());
    out.reason[out.done..].fill(0);
    out.unix[out.done..].fill(0);
    Ok(out)
}

impl Next {
    fn answers(&self, py: Python<'_>, extent: &Extent) -> PyResult<Answers> {
        Ok(Answers {
            status: array(py, "I", &[&self.status], u32::to_ne_bytes)?,
            reason: array(py, "I", &[&self.reason], u32::to_ne_bytes)?,
            unix: array(py, "q", &[&self.unix], i64::to_ne_bytes)?,
            resume: extent.resume(self.done),
        })
    }

    fn reduced(&self, py: Python<'_>, extent: &Extent, best: Best) -> PyResult<Reduced> {
        let Answers {
            status,
            reason,
            unix,
            resume,
        } = self.answers(py, extent)?;
        Ok(Reduced {
            status,
            reason,
            unix,
            resume,
            best: Py::new(py, best)?,
        })
    }

    /// The position of each answer in the call, and its entry.
    fn found(&self, first: usize) -> impl Iterator<Item = (usize, Entry)> + '_ {
        let rows = self.status.iter().zip(&self.unix).enumerate();
        rows.filter(|(_, (&status, _))| status == Status::Ok.code())
            .map(move |(i, (_, &unix))| (i, (unix, (first + i) as u64)))
    }
}

impl Best {
    fn new(py: Python<'_>, entries: Vec<Entry>, grouped: bool) -> PyResult<Self> {
        Ok(Self {
            // NO_ROW becomes -1.
            row: array(py, "q", &[&entries], |(_, row)| row.to_ne_bytes())?,
            unix: array(py, "q", &[&entries], |(unix, _)| unix.to_ne_bytes())?,
            entries,
            grouped,
        })
    }

    /// The entries of an earlier call of the same kind.
    fn entries(best: Option<&Self>, grouped: bool) -> PyResult<&[Entry]> {
        match best {
            Some(best) if best.grouped != grouped => Err(PyValueError::new_err(
                "best is from the other one of earliest and least",
            )),
            best => Ok(best.map_or(&[], |best| &best.entries)),
        }
    }
}

fn earliest(
    py: Python<'_>,
    source: Source<'_>,
    extent: &Extent,
    after: &Bound<'_, PyAny>,
    most: usize,
    best: Option<&Best>,
) -> PyResult<Reduced> {
    let old = Best::entries(best, false)?;
    if old.len() > most {
        return Err(PyValueError::new_err(format!(
            "best has {} entries and most is {most}",
            old.len()
        )));
    }
    let next = next(py, source, extent, after)?;
    let mut entries = room(old.len() + extent.attempts, "best")?;
    py.detach(|| {
        entries.extend_from_slice(old);
        entries.extend(next.found(extent.first).map(|(_, entry)| entry));
        if entries.len() > most {
            // The least come first, in any order. One pass, before the sort.
            entries.select_nth_unstable(most);
            entries.truncate(most);
        }
        entries.sort_unstable();
        entries.shrink_to_fit();
    });
    next.reduced(py, extent, Best::new(py, entries, false)?)
}

/// The groups of a `least` call.
struct Groups<'a, 'py> {
    /// The group of each row.
    of: &'a Bound<'py, PyAny>,
    count: usize,
}

fn least(
    py: Python<'_>,
    source: Source<'_>,
    extent: &Extent,
    after: &Bound<'_, PyAny>,
    group: &Groups<'_, '_>,
    best: Option<&Best>,
) -> PyResult<Reduced> {
    let old = Best::entries(best, true)?;
    let count = group.count;
    if best.is_some() && old.len() != count {
        return Err(PyValueError::new_err(format!(
            "best has {} groups and groups is {count}",
            old.len()
        )));
    }
    let of = groups(group.of, extent.rows, count)?;
    let mut entries = room(count, "best")?;
    let next = next(py, source, extent, after)?;
    py.detach(|| {
        entries.extend_from_slice(old);
        entries.resize(count, NONE);
        for (i, entry) in next.found(extent.first) {
            let best = &mut entries[of[i]];
            if best.1 == NO_ROW || entry < *best {
                *best = entry;
            }
        }
    });
    next.reduced(py, extent, Best::new(py, entries, true)?)
}

/// The occurrences of a block, as `N` values each beside their row: the
/// instant for `due`, and key, start and end for `spans`. Rows count from the
/// first of the call.
struct Found<const N: usize> {
    row: Vec<u64>,
    values: [Vec<i64>; N],
    /// The first row that does not fit, at which the block ended.
    rest: Option<usize>,
}

impl<const N: usize> Default for Found<N> {
    fn default() -> Self {
        Self {
            row: Vec::new(),
            values: std::array::from_fn(|_| Vec::new()),
            rest: None,
        }
    }
}

/// The columns of a result with its states and occurrences.
struct Listed<const N: usize> {
    status: Py<PyAny>,
    reason: Py<PyAny>,
    more: Py<PyAny>,
    row: Py<PyAny>,
    values: [Py<PyAny>; N],
    resume: Option<usize>,
}

/// The arguments of `due` and `spans` that all rows share.
struct Query {
    window: Range<i64>,
    max_items: u32,
    effort: u32,
    /// The most pairs or entries of the call.
    max_pairs: usize,
}

/// Evaluate a block up to the first row that does not fit into `left` pairs or
/// entries. No row is evaluated twice, and none after that one. The result is
/// not complete if `go` returned false. `N` is 1 for `due` and 3 for `spans`.
fn block_of<const N: usize>(
    source: Source<'_>,
    rows: Range<usize>,
    query: &Query,
    left: usize,
    out: occura_host::Due<'_>,
    go: &dyn Fn() -> bool,
) -> PyResult<Found<N>> {
    let mut found = Found::<N>::default();
    let most = query.max_items as usize;
    // The host needs room for one full row.
    let len = most.saturating_mul(rows.len());
    let len = len.min(PAIRS).min(left.max(most));
    let mut row = filled(0, len, "row")?;
    let mut values: [Vec<i64>; N] = std::array::from_fn(|_| Vec::new());
    for column in &mut values {
        *column = filled(0, len, "the occurrences")?;
    }
    let mut from = rows.start;
    while from < rows.end && go() {
        let left = left - found.row.len();
        let rest = rows.end - from;
        let (n, room) = if left < most {
            // Whether the next row fits is known only after it.
            (1, most)
        } else if left <= len {
            // The host stops at the row that does not fit, and so does this.
            (rest, left)
        } else {
            // As many rows as fit in any case.
            let n = len.checked_div(most).map_or(rest, |n| n.min(rest));
            (n, n * most)
        };
        let done = from - rows.start;
        let mut out = occura_host::Due {
            status: &mut out.status[done..done + n],
            reason: &mut out.reason[done..done + n],
            more: &mut out.more[done..done + n],
        };
        let (range, window) = (from..from + n, query.window.clone());
        let effort = limit(query.effort);
        let row_out = &mut row[..room];
        let (used, stop) = match &mut values[..] {
            [unix] => {
                let mut pairs = Pairs {
                    row: row_out,
                    unix: &mut unix[..room],
                };
                call!(
                    source,
                    due(range, window, most as u32, effort, &mut out, &mut pairs)
                )
            }
            [key, start, end] => {
                let mut entries = occura_host::Entries {
                    row: row_out,
                    key: &mut key[..room],
                    start: &mut start[..room],
                    end: &mut end[..room],
                };
                call!(
                    source,
                    spans(range, window, most as u32, effort, &mut out, &mut entries)
                )
            }
            _ => unreachable!("`due` has one value and `spans` three"),
        };
        if used > left {
            found.rest = Some(from);
            break;
        }
        let memory = |_| PyMemoryError::new_err("no memory for the occurrences. Lower max_items");
        found.row.try_reserve(used).map_err(memory)?;
        let base = source.base();
        found
            .row
            .extend(row[..used].iter().map(|&row| row - base as u64));
        for (found, values) in found.values.iter_mut().zip(&values) {
            found.try_reserve(used).map_err(memory)?;
            found.extend_from_slice(&values[..used]);
        }
        if let Some(stop) = stop {
            found.rest = Some(stop - base);
            break;
        }
        from += n;
    }
    Ok(found)
}

fn listed<const N: usize>(
    py: Python<'_>,
    source: Source<'_>,
    extent: &Extent,
    query: &Query,
) -> PyResult<Listed<N>> {
    let (rows, block) = (extent.rows, extent.block);
    let mut status = filled(Status::NotAttempted.code(), rows, "status")?;
    let mut reason = filled(0, rows, "reason")?;
    let mut more = filled(false, rows, "more")?;
    let mut found: Vec<PyResult<Found<N>>> = Vec::new();
    found.resize_with(extent.attempts.div_ceil(block), || Ok(Found::default()));
    // How many occurrences each block has, once it is done.
    let pairs: Vec<AtomicUsize> = found.iter().map(|_| AtomicUsize::new(0)).collect();
    let blocks = status[..extent.attempts]
        .chunks_mut(block)
        .zip(reason.chunks_mut(block))
        .zip(more.chunks_mut(block))
        .zip(&mut found)
        .enumerate();
    divide(
        py,
        extent.threads,
        blocks,
        |(i, (((status, reason), more), found)), go| {
            // Blocks are taken in order. So if those before this one have too
            // many pairs, the row that does not fit is in one of them.
            let before = pairs[..i].iter().map(|n| n.load(Ordering::Relaxed)).sum();
            let Some(left) = query.max_pairs.checked_sub(before) else {
                return false;
            };
            let len = status.len();
            let out = occura_host::Due {
                status,
                reason: &mut reason[..len],
                more: &mut more[..len],
            };
            *found = block_of(source, extent.block(i, len), query, left, out, go);
            // An error ends the call, and leaves memory for the MemoryError.
            found.as_ref().is_ok_and(|found| {
                pairs[i].store(found.row.len(), Ordering::Relaxed);
                found.rest.is_none()
            })
        },
    )?;
    let mut found: Vec<Found<N>> = found.into_iter().collect::<PyResult<_>>()?;
    let done = cut(&mut found, query.max_pairs).unwrap_or(extent.attempts);
    status[done..].fill(Status::NotAttempted.code());
    reason[done..].fill(0);
    more[done..].fill(false);
    let row: Vec<&[u64]> = found.iter().map(|f| &f.row[..]).collect();
    let column = |i: usize| {
        let parts: Vec<&[i64]> = found.iter().map(|f| &f.values[i][..]).collect();
        array(py, "q", &parts, i64::to_ne_bytes)
    };
    let columns = (0..N).map(column).collect::<PyResult<Vec<_>>>()?;
    Ok(Listed {
        status: array(py, "I", &[&status], u32::to_ne_bytes)?,
        reason: array(py, "I", &[&reason], u32::to_ne_bytes)?,
        more: array(py, "?", &[&more], |more| [u8::from(more)])?,
        // Rows are counted in memory, so they are far below 2^63.
        row: array(py, "q", &row, |row| {
            (row + extent.first as u64).to_ne_bytes()
        })?,
        values: columns.try_into().expect("one array for each value"),
        resume: extent.resume(done),
    })
}

fn due(py: Python<'_>, source: Source<'_>, extent: &Extent, query: &Query) -> PyResult<Due> {
    let listed = listed::<1>(py, source, extent, query)?;
    let [unix] = listed.values;
    Ok(Due {
        status: listed.status,
        reason: listed.reason,
        more: listed.more,
        row: listed.row,
        unix,
        resume: listed.resume,
    })
}

fn spans(py: Python<'_>, source: Source<'_>, extent: &Extent, query: &Query) -> PyResult<Entries> {
    let listed = listed::<3>(py, source, extent, query)?;
    let [key, start, end] = listed.values;
    Ok(Entries {
        status: listed.status,
        reason: listed.reason,
        more: listed.more,
        row: listed.row,
        key,
        start,
        end,
        resume: listed.resume,
    })
}

/// Drop the first row whose occurrences do not fit, and all after it. Returns
/// that row. A block did not know of those in earlier blocks that were still in
/// work, so it can have too many.
fn cut<const N: usize>(found: &mut [Found<N>], max_pairs: usize) -> Option<usize> {
    let mut room = max_pairs;
    for i in 0..found.len() {
        // The occurrence that is one too many belongs to the row that does not fit.
        let row = found[i].row.get(room).map(|&row| row as usize);
        if let Some(row) = row.or(found[i].rest) {
            let keep = found[i].row.partition_point(|&r| r < row as u64);
            found[i].row.truncate(keep);
            for column in &mut found[i].values {
                column.truncate(keep);
            }
            found[i + 1..].fill_with(Found::default);
            return Some(row);
        }
        room -= found[i].row.len();
    }
    None
}

fn query(
    start: &Bound<'_, PyAny>,
    end: &Bound<'_, PyAny>,
    max_items: u32,
    max_pairs: Option<usize>,
    effort: u32,
    name: &str,
) -> PyResult<Query> {
    let (start, end, _) = read_window(start, end)?;
    // Otherwise a row could never fit, and no call would get past it.
    if max_pairs.is_some_and(|most| most < max_items as usize) {
        let text = format!("{name} is less than max_items");
        return Err(PyValueError::new_err(text));
    }
    Ok(Query {
        window: start..end,
        max_items: max_items.min(MAX_ITEMS),
        effort,
        max_pairs: max_pairs.unwrap_or(usize::MAX),
    })
}

impl Rows {
    /// The given rows as the host reads them.
    fn borrow<'a>(&'a self, py: Python<'a>, rows: Range<usize>) -> PyResult<Borrowed<'a>> {
        let mut text = room(rows.len(), "text")?;
        for s in &self.text[rows.clone()] {
            text.push(s.to_str(py)?);
        }
        let formats = self.format.view(py, rows.clone())?;
        let mut format = room(rows.len(), "format")?;
        // Column::read refuses None for this one.
        format.extend(formats.into_iter().flatten());
        Ok(Borrowed {
            length: self.length.view(py, rows.clone())?,
            text,
            format,
            start: self.start.view(py, rows.clone())?,
            zone: self.zone.view(py, rows.clone())?,
            policy: self.policy.view(py, rows)?,
        })
    }
}

#[pymethods]
impl Rows {
    #[new]
    #[pyo3(signature = (format, text, start=None, zone=None, policy=None, length=None))]
    fn new(
        format: &Bound<'_, PyAny>,
        text: &Bound<'_, PyAny>,
        start: Option<&Bound<'_, PyAny>>,
        zone: Option<&Bound<'_, PyAny>>,
        policy: Option<&Bound<'_, PyAny>>,
        length: Option<&Bound<'_, PyAny>>,
    ) -> PyResult<Self> {
        let text = texts(text)?;
        let rows = text.len();
        let optional = |name, value: Option<&Bound<'_, PyAny>>| match value {
            Some(value) => Column::read(name, value, rows, true),
            None => Ok(Column::All(None)),
        };
        Ok(Self {
            text,
            format: Column::read("format", format, rows, false)?,
            start: optional("start", start)?,
            zone: optional("zone", zone)?,
            policy: optional("policy", policy)?,
            length: optional("length", length)?,
            zones: Zones::default(),
        })
    }

    fn __len__(&self) -> usize {
        self.text.len()
    }

    /// Open every row and keep the schedules. A row that does not open keeps
    /// its status.
    fn open(&self, py: Python<'_>) -> PyResult<Batch> {
        let columns = self.borrow(py, 0..self.text.len())?;
        let open = || {
            let rows = columns.rows();
            self.zones.with(|cache| rows.with_cache(cache).open())
        };
        Ok(Batch(Held::Rows(py.detach(open))))
    }

    /// The least occurrence of each row strictly after `after`.
    #[pyo3(signature = (after, *, effort=100_000, call_effort=None, rows=None, threads=1, cancel=None))]
    #[allow(clippy::too_many_arguments)]
    fn next(
        &self,
        py: Python<'_>,
        after: &Bound<'_, PyAny>,
        effort: u32,
        call_effort: Option<u64>,
        rows: Option<Bound<'_, PyAny>>,
        threads: usize,
        cancel: Option<&Bound<'_, Cancel>>,
    ) -> PyResult<Answers> {
        let options = Options {
            effort,
            call_effort,
            rows,
            threads,
        };
        let extent = Extent::new(&options, self.text.len())?;
        let columns = self.borrow(py, extent.attempted())?;
        let source = Source::Rows(columns.rows(), &self.zones, flag(cancel));
        next(py, source, &extent, after)?.answers(py, &extent)
    }

    /// `next`, and the `most` least results in ascending order.
    #[pyo3(signature = (after, most, *, best=None, effort=100_000, call_effort=None, rows=None, threads=1, cancel=None))]
    #[allow(clippy::too_many_arguments)]
    fn earliest(
        &self,
        py: Python<'_>,
        after: &Bound<'_, PyAny>,
        most: usize,
        best: Option<&Bound<'_, Best>>,
        effort: u32,
        call_effort: Option<u64>,
        rows: Option<Bound<'_, PyAny>>,
        threads: usize,
        cancel: Option<&Bound<'_, Cancel>>,
    ) -> PyResult<Reduced> {
        let options = Options {
            effort,
            call_effort,
            rows,
            threads,
        };
        let extent = Extent::new(&options, self.text.len())?;
        let columns = self.borrow(py, extent.attempted())?;
        let source = Source::Rows(columns.rows(), &self.zones, flag(cancel));
        let best = best.map(Bound::get);
        earliest(py, source, &extent, after, most, best)
    }

    /// `next`, and the least result of each group. `group` has a number below
    /// `groups` for each row of the call.
    #[pyo3(signature = (after, group, groups, *, best=None, effort=100_000, call_effort=None, rows=None, threads=1, cancel=None))]
    #[allow(clippy::too_many_arguments)]
    fn least(
        &self,
        py: Python<'_>,
        after: &Bound<'_, PyAny>,
        group: &Bound<'_, PyAny>,
        groups: usize,
        best: Option<&Bound<'_, Best>>,
        effort: u32,
        call_effort: Option<u64>,
        rows: Option<Bound<'_, PyAny>>,
        threads: usize,
        cancel: Option<&Bound<'_, Cancel>>,
    ) -> PyResult<Reduced> {
        let options = Options {
            effort,
            call_effort,
            rows,
            threads,
        };
        let extent = Extent::new(&options, self.text.len())?;
        let columns = self.borrow(py, extent.attempted())?;
        let source = Source::Rows(columns.rows(), &self.zones, flag(cancel));
        let group = Groups {
            of: group,
            count: groups,
        };
        let best = best.map(Bound::get);
        least(py, source, &extent, after, &group, best)
    }

    /// The first `max_items` occurrences of each row in `[start, end)`.
    #[pyo3(signature = (start, end, max_items, *, max_pairs=None, effort=100_000, call_effort=None, rows=None, threads=1, cancel=None))]
    #[allow(clippy::too_many_arguments)]
    fn due(
        &self,
        py: Python<'_>,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        max_items: u32,
        max_pairs: Option<usize>,
        effort: u32,
        call_effort: Option<u64>,
        rows: Option<Bound<'_, PyAny>>,
        threads: usize,
        cancel: Option<&Bound<'_, Cancel>>,
    ) -> PyResult<Due> {
        let query = query(start, end, max_items, max_pairs, effort, "max_pairs")?;
        let options = Options {
            effort,
            call_effort,
            rows,
            threads,
        };
        let extent = Extent::new(&options, self.text.len())?;
        let columns = self.borrow(py, extent.attempted())?;
        let source = Source::Rows(columns.rows(), &self.zones, flag(cancel));
        due(py, source, &extent, &query)
    }

    /// The first `max_items` occurrences of each row that overlap
    /// `[start, end)`, with their ends.
    #[pyo3(signature = (start, end, max_items, *, max_entries=None, effort=100_000, call_effort=None, rows=None, threads=1, cancel=None))]
    #[allow(clippy::too_many_arguments)]
    fn spans(
        &self,
        py: Python<'_>,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        max_items: u32,
        max_entries: Option<usize>,
        effort: u32,
        call_effort: Option<u64>,
        rows: Option<Bound<'_, PyAny>>,
        threads: usize,
        cancel: Option<&Bound<'_, Cancel>>,
    ) -> PyResult<Entries> {
        let query = query(start, end, max_items, max_entries, effort, "max_entries")?;
        let options = Options {
            effort,
            call_effort,
            rows,
            threads,
        };
        let extent = Extent::new(&options, self.text.len())?;
        let columns = self.borrow(py, extent.attempted())?;
        let source = Source::Rows(columns.rows(), &self.zones, flag(cancel));
        spans(py, source, &extent, &query)
    }
}

#[pymethods]
impl Batch {
    fn __len__(&self) -> usize {
        self.batch().len()
    }

    /// The schedule of a row, which stays valid without the batch. A row that
    /// did not open raises its error, and a number that is not a row is an
    /// `IndexError`, or an `OverflowError` if it does not fit in 64 bits. The
    /// schedule keeps the whole batch in memory.
    fn row(slf: &Bound<'_, Self>, row: isize) -> PyResult<Schedule> {
        let opened = usize::try_from(row)
            .ok()
            .and_then(|row| Schedule::row(slf, row));
        match opened {
            Some(opened) => opened.map_err(|stop| raise(slf.py(), stop)),
            None => {
                let rows = slf.get().batch().len();
                let text = format!("row {row} is not one of the {rows} rows");
                Err(PyIndexError::new_err(text))
            }
        }
    }

    /// The least occurrence of each row strictly after `after`.
    #[pyo3(signature = (after, *, effort=100_000, call_effort=None, rows=None, threads=1, cancel=None))]
    #[allow(clippy::too_many_arguments)]
    fn next(
        &self,
        py: Python<'_>,
        after: &Bound<'_, PyAny>,
        effort: u32,
        call_effort: Option<u64>,
        rows: Option<Bound<'_, PyAny>>,
        threads: usize,
        cancel: Option<&Bound<'_, Cancel>>,
    ) -> PyResult<Answers> {
        let options = Options {
            effort,
            call_effort,
            rows,
            threads,
        };
        let extent = Extent::new(&options, self.batch().len())?;
        let source = Source::Batch(self.batch(), extent.first, flag(cancel));
        next(py, source, &extent, after)?.answers(py, &extent)
    }

    /// `next`, and the `most` least results in ascending order.
    #[pyo3(signature = (after, most, *, best=None, effort=100_000, call_effort=None, rows=None, threads=1, cancel=None))]
    #[allow(clippy::too_many_arguments)]
    fn earliest(
        &self,
        py: Python<'_>,
        after: &Bound<'_, PyAny>,
        most: usize,
        best: Option<&Bound<'_, Best>>,
        effort: u32,
        call_effort: Option<u64>,
        rows: Option<Bound<'_, PyAny>>,
        threads: usize,
        cancel: Option<&Bound<'_, Cancel>>,
    ) -> PyResult<Reduced> {
        let options = Options {
            effort,
            call_effort,
            rows,
            threads,
        };
        let extent = Extent::new(&options, self.batch().len())?;
        let source = Source::Batch(self.batch(), extent.first, flag(cancel));
        let best = best.map(Bound::get);
        earliest(py, source, &extent, after, most, best)
    }

    /// `next`, and the least result of each group. `group` has a number below
    /// `groups` for each row of the call.
    #[pyo3(signature = (after, group, groups, *, best=None, effort=100_000, call_effort=None, rows=None, threads=1, cancel=None))]
    #[allow(clippy::too_many_arguments)]
    fn least(
        &self,
        py: Python<'_>,
        after: &Bound<'_, PyAny>,
        group: &Bound<'_, PyAny>,
        groups: usize,
        best: Option<&Bound<'_, Best>>,
        effort: u32,
        call_effort: Option<u64>,
        rows: Option<Bound<'_, PyAny>>,
        threads: usize,
        cancel: Option<&Bound<'_, Cancel>>,
    ) -> PyResult<Reduced> {
        let options = Options {
            effort,
            call_effort,
            rows,
            threads,
        };
        let extent = Extent::new(&options, self.batch().len())?;
        let source = Source::Batch(self.batch(), extent.first, flag(cancel));
        let group = Groups {
            of: group,
            count: groups,
        };
        let best = best.map(Bound::get);
        least(py, source, &extent, after, &group, best)
    }

    /// The first `max_items` occurrences of each row in `[start, end)`.
    #[pyo3(signature = (start, end, max_items, *, max_pairs=None, effort=100_000, call_effort=None, rows=None, threads=1, cancel=None))]
    #[allow(clippy::too_many_arguments)]
    fn due(
        &self,
        py: Python<'_>,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        max_items: u32,
        max_pairs: Option<usize>,
        effort: u32,
        call_effort: Option<u64>,
        rows: Option<Bound<'_, PyAny>>,
        threads: usize,
        cancel: Option<&Bound<'_, Cancel>>,
    ) -> PyResult<Due> {
        let query = query(start, end, max_items, max_pairs, effort, "max_pairs")?;
        let options = Options {
            effort,
            call_effort,
            rows,
            threads,
        };
        let extent = Extent::new(&options, self.batch().len())?;
        let source = Source::Batch(self.batch(), extent.first, flag(cancel));
        due(py, source, &extent, &query)
    }

    /// The first `max_items` occurrences of each row that overlap
    /// `[start, end)`, with their ends.
    #[pyo3(signature = (start, end, max_items, *, max_entries=None, effort=100_000, call_effort=None, rows=None, threads=1, cancel=None))]
    #[allow(clippy::too_many_arguments)]
    fn spans(
        &self,
        py: Python<'_>,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        max_items: u32,
        max_entries: Option<usize>,
        effort: u32,
        call_effort: Option<u64>,
        rows: Option<Bound<'_, PyAny>>,
        threads: usize,
        cancel: Option<&Bound<'_, Cancel>>,
    ) -> PyResult<Entries> {
        let query = query(start, end, max_items, max_entries, effort, "max_entries")?;
        let options = Options {
            effort,
            call_effort,
            rows,
            threads,
        };
        let extent = Extent::new(&options, self.batch().len())?;
        let source = Source::Batch(self.batch(), extent.first, flag(cancel));
        spans(py, source, &extent, &query)
    }
}

#[pymethods]
impl Answers {
    fn __len__(&self, py: Python<'_>) -> PyResult<usize> {
        self.status.bind(py).len()
    }
}

#[pymethods]
impl Reduced {
    fn __len__(&self, py: Python<'_>) -> PyResult<usize> {
        self.status.bind(py).len()
    }
}

#[pymethods]
impl Best {
    fn __len__(&self) -> usize {
        self.entries.len()
    }
}
