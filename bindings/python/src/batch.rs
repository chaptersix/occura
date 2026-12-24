use crate::columns::{array, texts, Column, Cursors};
use crate::instant::read_window;
use occura_host::{After, Effort, Pairs};
use pyo3::exceptions::{PyMemoryError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::PyString;
use std::collections::TryReserveError;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;

/// The most rows of one call to the host. Between two such calls the thread
/// looks for signals, so that Ctrl-C works.
const BLOCK: usize = 16_384;

/// One more than the host accepts for `max_items`. It refuses every greater
/// number in the same way, and would need room for as many pairs.
const MAX_ITEMS: u32 = 65_537;

/// Columns of schedules, one row each. Every call opens them again, in
/// chunks, so that memory does not grow with their number.
#[pyclass(frozen, module = "occura")]
pub struct Rows {
    text: Vec<Py<PyString>>,
    format: Column,
    start: Column,
    zone: Column,
    policy: Column,
}

/// Opened schedules, one for each row, for repeated calls.
#[pyclass(frozen, module = "occura")]
pub struct Batch(occura_host::Batch);

/// The result of `next` for each row. Every column is a `memoryview`.
#[pyclass(frozen, get_all, module = "occura")]
pub struct Answers {
    /// Status codes, uint32.
    status: Py<PyAny>,
    /// Reason codes, uint32.
    reason: Py<PyAny>,
    /// Unix seconds, int64. 0 unless the status is 0.
    unix: Py<PyAny>,
}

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
}

/// The columns of [`Rows`] as the host reads them.
struct Borrowed<'a> {
    format: Vec<&'a str>,
    text: Vec<&'a str>,
    start: Vec<Option<&'a str>>,
    zone: Vec<Option<&'a str>>,
    policy: Vec<Option<&'a str>>,
}

impl Borrowed<'_> {
    fn rows(&self) -> occura_host::Rows<'_> {
        let Self {
            format,
            text,
            start,
            zone,
            policy,
        } = self;
        occura_host::Rows::new(format, text, start, zone, policy).expect("columns of one length")
    }
}

/// What a call evaluates.
#[derive(Clone, Copy)]
enum Source<'a> {
    Rows(occura_host::Rows<'a>),
    Batch(&'a occura_host::Batch),
}

/// Evaluate a method of either source. The shapes are correct by construction
/// and `effort` does not limit the call.
macro_rules! call {
    ($source:expr, $method:ident($($arg:expr),*)) => {
        match $source {
            Source::Rows(rows) => rows.$method($($arg),*),
            Source::Batch(batch) => batch.$method($($arg),*),
        }
        .expect("columns that fit")
    };
}

/// The limit of each query. None for the call: it is at most this times the
/// number of rows.
fn limit(effort: u32) -> Effort {
    Effort {
        row: effort,
        call: u64::MAX,
    }
}

/// How to divide a call.
struct Division {
    threads: usize,
    block: usize,
}

impl Division {
    fn new(threads: usize, rows: usize) -> PyResult<Self> {
        if threads == 0 {
            return Err(PyValueError::new_err("threads is 0"));
        }
        // More threads than processors only cost memory.
        let most = thread::available_parallelism().map_or(1, |n| n.get());
        let threads = threads.min(most);
        // Rows differ in cost, so a thread takes a small part at a time.
        let part = rows.div_ceil(threads * 8);
        let block = if threads == 1 { BLOCK } else { part };
        Ok(Self {
            threads,
            block: block.clamp(1, BLOCK),
        })
    }
}

/// Pass every block to `work` without the interpreter lock, on the calling
/// thread and up to `threads - 1` others. All of them end before this returns.
/// A pending signal ends the call after the blocks that are in work, and so
/// does a block for which `work` returns false.
fn divide<T: Send>(
    py: Python<'_>,
    threads: usize,
    blocks: impl Iterator<Item = T> + Send,
    work: impl Fn(T) -> bool + Sync,
) -> PyResult<()> {
    py.detach(|| {
        let blocks = Mutex::new(blocks);
        let stop = AtomicBool::new(false);
        let take = || {
            if stop.load(Ordering::Relaxed) {
                return None;
            }
            blocks.lock().unwrap_or_else(PoisonError::into_inner).next()
        };
        let work = |block| {
            if !work(block) {
                stop.store(true, Ordering::Relaxed);
            }
        };
        thread::scope(|scope| {
            for _ in 1..threads {
                let run = || {
                    while let Some(block) = take() {
                        work(block);
                    }
                };
                // Fewer threads give the same results.
                if thread::Builder::new().spawn_scoped(scope, run).is_err() {
                    break;
                }
            }
            while let Some(block) = take() {
                work(block);
                let signals = Python::attach(|py| py.check_signals());
                if signals.is_err() {
                    stop.store(true, Ordering::Relaxed);
                    return signals;
                }
            }
            Ok(())
        })
    })
}

fn next(
    py: Python<'_>,
    source: Source<'_>,
    rows: usize,
    after: &Bound<'_, PyAny>,
    effort: u32,
    threads: usize,
) -> PyResult<Answers> {
    let after = Cursors::read(after, rows)?;
    let Division { threads, block } = Division::new(threads, rows)?;
    let (mut status, mut reason) = (vec![0; rows], vec![0; rows]);
    let mut unix = vec![0; rows];
    let blocks = status
        .chunks_mut(block)
        .zip(reason.chunks_mut(block))
        .zip(unix.chunks_mut(block))
        .enumerate();
    divide(py, threads, blocks, |(i, ((status, reason), unix))| {
        let range = i * block..i * block + status.len();
        let after = match &after {
            Cursors::All(after) => After::All(*after),
            Cursors::Each(after) => After::Each(&after[range.clone()]),
        };
        let mut out = occura_host::Answers {
            status,
            reason,
            unix,
        };
        let rest = call!(source, next(range, after, limit(effort), &mut out));
        debug_assert_eq!(rest, None);
        true
    })?;
    Ok(Answers {
        status: array(py, "I", &[&status], u32::to_ne_bytes)?,
        reason: array(py, "I", &[&reason], u32::to_ne_bytes)?,
        unix: array(py, "q", &[&unix], i64::to_ne_bytes)?,
    })
}

/// The pairs of a block.
#[derive(Default)]
struct Found {
    row: Vec<u64>,
    unix: Vec<i64>,
}

/// The arguments of `due` that all rows share.
struct Query {
    window: Range<i64>,
    max_items: u32,
    effort: u32,
}

/// Evaluate a block, however many pairs it has.
fn due_block(
    source: Source<'_>,
    rows: Range<usize>,
    query: &Query,
    out: occura_host::Due<'_>,
) -> Result<Found, TryReserveError> {
    let mut found = Found::default();
    let most = query.max_items as usize;
    // The host needs room for one full row.
    let room = most.saturating_mul(rows.len()).min(MAX_ITEMS as usize);
    let (mut row, mut unix) = (vec![0; room], vec![0; room]);
    let mut from = rows.start;
    loop {
        let done = from - rows.start;
        let mut out = occura_host::Due {
            status: &mut out.status[done..],
            reason: &mut out.reason[done..],
            more: &mut out.more[done..],
        };
        let mut pairs = Pairs {
            row: &mut row,
            unix: &mut unix,
        };
        let (range, window) = (from..rows.end, query.window.clone());
        let effort = limit(query.effort);
        let (used, rest) = call!(
            source,
            due(range, window, most as u32, effort, &mut out, &mut pairs)
        );
        found.row.try_reserve(used)?;
        found.row.extend_from_slice(&row[..used]);
        found.unix.try_reserve(used)?;
        found.unix.extend_from_slice(&unix[..used]);
        match rest {
            // The room held at least this row before the next call.
            Some(row) => from = row,
            None => return Ok(found),
        }
    }
}

fn due(
    py: Python<'_>,
    source: Source<'_>,
    rows: usize,
    query: &Query,
    threads: usize,
) -> PyResult<Due> {
    let Division { threads, block } = Division::new(threads, rows)?;
    let (mut status, mut reason) = (vec![0; rows], vec![0; rows]);
    let mut more = vec![false; rows];
    let mut found: Vec<Result<Found, TryReserveError>> = Vec::new();
    found.resize_with(rows.div_ceil(block), || Ok(Found::default()));
    let blocks = status
        .chunks_mut(block)
        .zip(reason.chunks_mut(block))
        .zip(more.chunks_mut(block))
        .zip(&mut found)
        .enumerate();
    divide(
        py,
        threads,
        blocks,
        |(i, (((status, reason), more), found))| {
            let range = i * block..i * block + status.len();
            let out = occura_host::Due {
                status,
                reason,
                more,
            };
            *found = due_block(source, range, query, out);
            // Leave memory for the MemoryError.
            found.is_ok()
        },
    )?;
    let found: Vec<Found> = found
        .into_iter()
        .collect::<Result<_, _>>()
        .map_err(|_| PyMemoryError::new_err("no memory for the pairs. Lower max_items"))?;
    let row: Vec<&[u64]> = found.iter().map(|f| &f.row[..]).collect();
    let unix: Vec<&[i64]> = found.iter().map(|f| &f.unix[..]).collect();
    Ok(Due {
        status: array(py, "I", &[&status], u32::to_ne_bytes)?,
        reason: array(py, "I", &[&reason], u32::to_ne_bytes)?,
        more: array(py, "?", &[&more], |more| [u8::from(more)])?,
        // Rows are counted in memory, so they are far below 2^63.
        row: array(py, "q", &row, u64::to_ne_bytes)?,
        unix: array(py, "q", &unix, i64::to_ne_bytes)?,
    })
}

fn query(
    start: &Bound<'_, PyAny>,
    end: &Bound<'_, PyAny>,
    max_items: u32,
    effort: u32,
) -> PyResult<Query> {
    let (start, end, _) = read_window(start, end)?;
    Ok(Query {
        window: start..end,
        max_items: max_items.min(MAX_ITEMS),
        effort,
    })
}

impl Rows {
    fn borrow<'a>(&'a self, py: Python<'a>) -> PyResult<Borrowed<'a>> {
        let rows = self.text.len();
        let text = self.text.iter().map(|s| s.to_str(py));
        let format = self.format.view(py, rows)?.into_iter();
        Ok(Borrowed {
            text: text.collect::<PyResult<_>>()?,
            // Column::read refuses None for this one.
            format: format.flatten().collect(),
            start: self.start.view(py, rows)?,
            zone: self.zone.view(py, rows)?,
            policy: self.policy.view(py, rows)?,
        })
    }
}

#[pymethods]
impl Rows {
    #[new]
    #[pyo3(signature = (format, text, start=None, zone=None, policy=None))]
    fn new(
        format: &Bound<'_, PyAny>,
        text: &Bound<'_, PyAny>,
        start: Option<&Bound<'_, PyAny>>,
        zone: Option<&Bound<'_, PyAny>>,
        policy: Option<&Bound<'_, PyAny>>,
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
        })
    }

    fn __len__(&self) -> usize {
        self.text.len()
    }

    /// Open every row and keep the schedules. A row that does not open keeps
    /// its status.
    fn open(&self, py: Python<'_>) -> PyResult<Batch> {
        let columns = self.borrow(py)?;
        Ok(Batch(py.detach(|| columns.rows().open())))
    }

    /// The least occurrence of each row strictly after `after`.
    #[pyo3(signature = (after, *, effort=100_000, threads=1))]
    fn next(
        &self,
        py: Python<'_>,
        after: &Bound<'_, PyAny>,
        effort: u32,
        threads: usize,
    ) -> PyResult<Answers> {
        let columns = self.borrow(py)?;
        let source = Source::Rows(columns.rows());
        next(py, source, self.text.len(), after, effort, threads)
    }

    /// The first `max_items` occurrences of each row in `[start, end)`.
    #[pyo3(signature = (start, end, max_items, *, effort=100_000, threads=1))]
    fn due(
        &self,
        py: Python<'_>,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        max_items: u32,
        effort: u32,
        threads: usize,
    ) -> PyResult<Due> {
        let query = query(start, end, max_items, effort)?;
        let columns = self.borrow(py)?;
        let source = Source::Rows(columns.rows());
        due(py, source, self.text.len(), &query, threads)
    }
}

#[pymethods]
impl Batch {
    fn __len__(&self) -> usize {
        self.0.len()
    }

    /// The least occurrence of each row strictly after `after`.
    #[pyo3(signature = (after, *, effort=100_000, threads=1))]
    fn next(
        &self,
        py: Python<'_>,
        after: &Bound<'_, PyAny>,
        effort: u32,
        threads: usize,
    ) -> PyResult<Answers> {
        let source = Source::Batch(&self.0);
        next(py, source, self.0.len(), after, effort, threads)
    }

    /// The first `max_items` occurrences of each row in `[start, end)`.
    #[pyo3(signature = (start, end, max_items, *, effort=100_000, threads=1))]
    fn due(
        &self,
        py: Python<'_>,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        max_items: u32,
        effort: u32,
        threads: usize,
    ) -> PyResult<Due> {
        let query = query(start, end, max_items, effort)?;
        let source = Source::Batch(&self.0);
        due(py, source, self.0.len(), &query, threads)
    }
}

#[pymethods]
impl Answers {
    fn __len__(&self, py: Python<'_>) -> PyResult<usize> {
        self.status.bind(py).len()
    }
}
