use crate::batch::Batch;
use crate::error::raise;
use crate::instant::{read, read_window, Form};
use crate::EFFORT;
use occura_host::{Format, Handle, NamedPolicy, Stop};
use pyo3::prelude::*;
use pyo3::types::{PyTuple, PyType};

/// An open schedule. It is immutable and can be shared between threads.
#[pyclass(frozen, module = "occura")]
pub struct Schedule(Opened);

/// Where the handle of a schedule is.
enum Opened {
    Own(Handle),
    /// A row of a batch that opened. The batch is kept alive for it.
    Row(Py<Batch>, usize),
}

impl Schedule {
    pub fn own(handle: Handle) -> Self {
        Self(Opened::Own(handle))
    }

    /// The schedule of a row of a batch, or why it could not be opened. `None`
    /// past the last row.
    pub fn row(batch: &Bound<'_, Batch>, row: usize) -> Option<Result<Self, Stop>> {
        let opened = batch.get().handle(row)?;
        Some(opened.map(|_| Self(Opened::Row(batch.clone().unbind(), row))))
    }

    fn handle(&self) -> &Handle {
        match &self.0 {
            Opened::Own(handle) => handle,
            // `row` has found the handle, and a batch never changes.
            Opened::Row(batch, row) => match batch.get().handle(*row) {
                Some(Ok(handle)) => handle,
                _ => unreachable!("a row that opened"),
            },
        }
    }
}

/// The first occurrences of a window. `more` is the cursor for `resume`, or
/// None if there are no others.
#[pyclass(frozen, get_all, module = "occura")]
pub struct Page {
    items: Py<PyTuple>,
    more: Option<Py<PyAny>>,
}

/// The first occurrences that overlap a window, in the order of their starts.
/// `items` has a tuple of key, start and exclusive end for each. `more` is the
/// pair of start and key for `resume_overlapping`, or None if there are no
/// others.
#[pyclass(frozen, get_all, module = "occura")]
pub struct Spans {
    items: Py<PyTuple>,
    more: Option<Py<PyTuple>>,
}

/// Read a schedule and check that it can be evaluated. `length`, the value of
/// a DURATION such as `P1DT2H`, gives every occurrence that length.
#[pyfunction]
#[pyo3(signature = (format, text, start=None, zone=None, policy=None, length=None))]
pub fn open(
    py: Python<'_>,
    format: &str,
    text: &str,
    start: Option<&str>,
    zone: Option<&str>,
    policy: Option<&str>,
    length: Option<&str>,
) -> PyResult<Schedule> {
    let handle = Format::from_name(format).and_then(|format| {
        let policy = policy.map(NamedPolicy::from_name).transpose()?;
        occura_host::open(format, text, start, zone, policy, length)
    });
    let schedule = handle.map(|handle| Schedule(Opened::Own(handle)));
    schedule.map_err(|stop| raise(py, stop))
}

/// Run a query, without the interpreter lock if its limit allows long work.
/// Releasing the lock costs more than most queries.
fn query<T: Send>(
    py: Python<'_>,
    effort: u32,
    call: impl FnOnce() -> Result<T, Stop> + Send,
) -> PyResult<T> {
    let result = if effort > EFFORT {
        py.detach(call)
    } else {
        call()
    };
    result.map_err(|stop| raise(py, stop))
}

impl Page {
    fn new(py: Python<'_>, page: occura_host::Page, form: Form) -> PyResult<Self> {
        let items = page.items.into_iter().map(|t| form.write(py, t));
        let items = items.collect::<PyResult<Vec<_>>>()?;
        Ok(Self {
            items: PyTuple::new(py, items)?.unbind(),
            more: page.more.map(|t| form.write(py, t)).transpose()?,
        })
    }
}

impl Spans {
    fn new(py: Python<'_>, page: occura_host::Spans, form: Form) -> PyResult<Self> {
        let item = |values: &[i64]| {
            let values = values.iter().map(|&t| form.write(py, t));
            PyTuple::new(py, values.collect::<PyResult<Vec<_>>>()?)
        };
        let items = page.items.iter().map(|o| item(&[o.key, o.start, o.end]));
        let items = items.collect::<PyResult<Vec<_>>>()?;
        let more = page.more.map(|(start, key)| item(&[start, key]));
        Ok(Self {
            items: PyTuple::new(py, items)?.unbind(),
            more: more.transpose()?.map(Bound::unbind),
        })
    }
}

#[pymethods]
impl Spans {
    /// `Spans[int]` and `Spans[datetime]`, for annotations.
    #[classmethod]
    fn __class_getitem__<'py>(
        class: &Bound<'py, PyType>,
        item: Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        generic(class, item)
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let items = self.items.bind(py).repr()?;
        let more = self.more.as_ref().map(|more| more.bind(py).repr());
        let more = more.transpose()?.map_or("None".into(), |r| r.to_string());
        Ok(format!("Spans(items={items}, more={more})"))
    }
}

/// `class[item]`.
fn generic<'py>(
    class: &Bound<'py, PyType>,
    item: Bound<'py, PyAny>,
) -> PyResult<Bound<'py, PyAny>> {
    let types = class.py().import("types")?;
    types.call_method1("GenericAlias", (class, item))
}

#[pymethods]
impl Page {
    /// `Page[int]` and `Page[datetime]`, for annotations.
    #[classmethod]
    fn __class_getitem__<'py>(
        class: &Bound<'py, PyType>,
        item: Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        generic(class, item)
    }

    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let items = self.items.bind(py).repr()?;
        let more = self.more.as_ref().map(|more| more.bind(py).repr());
        let more = more.transpose()?.map_or("None".into(), |r| r.to_string());
        Ok(format!("Page(items={items}, more={more})"))
    }
}

#[pymethods]
impl Schedule {
    /// The least occurrence strictly after `after`, in the form of `after`.
    #[pyo3(signature = (after, *, effort=100_000))]
    fn next(&self, py: Python<'_>, after: &Bound<'_, PyAny>, effort: u32) -> PyResult<Py<PyAny>> {
        let (after, form) = read(after)?;
        let found = query(py, effort, || self.handle().next(after, effort))?;
        form.write(py, found)
    }

    /// The greatest occurrence strictly before `before`, in the form of
    /// `before`. The cron formats alone have it.
    #[pyo3(signature = (before, *, effort=100_000))]
    fn previous(
        &self,
        py: Python<'_>,
        before: &Bound<'_, PyAny>,
        effort: u32,
    ) -> PyResult<Py<PyAny>> {
        let (before, form) = read(before)?;
        let found = query(py, effort, || self.handle().previous(before, effort))?;
        form.write(py, found)
    }

    /// Whether `at` is an occurrence.
    #[pyo3(signature = (at, *, effort=100_000))]
    fn matches(&self, py: Python<'_>, at: &Bound<'_, PyAny>, effort: u32) -> PyResult<bool> {
        let (at, _) = read(at)?;
        query(py, effort, || self.handle().matches(at, effort))
    }

    /// The first `max_items` occurrences in `[start, end)`.
    #[pyo3(signature = (start, end, max_items, *, effort=100_000))]
    fn between(
        &self,
        py: Python<'_>,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        max_items: u32,
        effort: u32,
    ) -> PyResult<Page> {
        let (start, end, form) = read_window(start, end)?;
        let page = query(py, effort, || {
            self.handle().between(start, end, max_items, effort)
        })?;
        Page::new(py, page, form)
    }

    /// The page after the cursor `last` of the same window.
    #[pyo3(signature = (start, end, last, max_items, *, effort=100_000))]
    fn resume(
        &self,
        py: Python<'_>,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        last: &Bound<'_, PyAny>,
        max_items: u32,
        effort: u32,
    ) -> PyResult<Page> {
        let (from, to, form) = read_window(start, end)?;
        let (last, _, _) = read_window(last, start)?;
        let page = query(py, effort, || {
            self.handle().resume(from, to, last, max_items, effort)
        })?;
        Page::new(py, page, form)
    }

    /// The end of the occurrence that starts at `start`, in the form of
    /// `start`, or None if none does.
    #[pyo3(signature = (start, *, effort=100_000))]
    fn end_of(
        &self,
        py: Python<'_>,
        start: &Bound<'_, PyAny>,
        effort: u32,
    ) -> PyResult<Option<Py<PyAny>>> {
        let (start, form) = read(start)?;
        let end = query(py, effort, || self.handle().end_of(start, effort))?;
        end.map(|end| form.write(py, end)).transpose()
    }

    /// The keys of the changed instances that no rule contains, in ascending
    /// order, as ints of Unix seconds. Only a row of a calendar file has any.
    #[pyo3(signature = (*, effort=100_000))]
    fn unmatched(&self, py: Python<'_>, effort: u32) -> PyResult<Py<PyTuple>> {
        let keys = query(py, effort, || self.handle().unmatched(effort))?;
        Ok(PyTuple::new(py, keys)?.unbind())
    }

    /// The first `max_items` occurrences that overlap `[start, end)`: every
    /// one that starts in it and every one in progress at `start`.
    #[pyo3(signature = (start, end, max_items, *, effort=100_000))]
    fn overlapping(
        &self,
        py: Python<'_>,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        max_items: u32,
        effort: u32,
    ) -> PyResult<Spans> {
        let (start, end, form) = read_window(start, end)?;
        let page = query(py, effort, || {
            self.handle().overlapping(start, end, max_items, effort)
        })?;
        Spans::new(py, page, form)
    }

    /// The page after the cursor `(last_start, last_key)` of the same window.
    #[pyo3(signature = (start, end, last_start, last_key, max_items, *, effort=100_000))]
    #[allow(clippy::too_many_arguments)]
    fn resume_overlapping(
        &self,
        py: Python<'_>,
        start: &Bound<'_, PyAny>,
        end: &Bound<'_, PyAny>,
        last_start: &Bound<'_, PyAny>,
        last_key: &Bound<'_, PyAny>,
        max_items: u32,
        effort: u32,
    ) -> PyResult<Spans> {
        let (from, to, form) = read_window(start, end)?;
        let (last_start, _, _) = read_window(last_start, start)?;
        let (last_key, _, _) = read_window(last_key, start)?;
        let page = query(py, effort, || {
            self.handle()
                .resume_overlapping(from, to, last_start, last_key, max_items, effort)
        })?;
        Spans::new(py, page, form)
    }
}
