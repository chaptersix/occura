use crate::error::raise;
use crate::instant::{read, read_window, Form};
use crate::EFFORT;
use occura_host::{Format, Handle, NamedPolicy, Stop};
use pyo3::prelude::*;
use pyo3::types::{PyTuple, PyType};

/// An open schedule. It is immutable and can be shared between threads.
#[pyclass(frozen, module = "occura")]
pub struct Schedule(Handle);

/// The first occurrences of a window. `more` is the cursor for `resume`, or
/// None if there are no others.
#[pyclass(frozen, get_all, module = "occura")]
pub struct Page {
    items: Py<PyTuple>,
    more: Option<Py<PyAny>>,
}

/// Read a schedule and check that it can be evaluated.
#[pyfunction]
#[pyo3(signature = (format, text, start=None, zone=None, policy=None))]
pub fn open(
    py: Python<'_>,
    format: &str,
    text: &str,
    start: Option<&str>,
    zone: Option<&str>,
    policy: Option<&str>,
) -> PyResult<Schedule> {
    let handle = Format::from_name(format).and_then(|format| {
        let policy = policy.map(NamedPolicy::from_name).transpose()?;
        occura_host::open(format, text, start, zone, policy, None)
    });
    handle.map(Schedule).map_err(|stop| raise(py, stop))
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

#[pymethods]
impl Page {
    /// `Page[int]` and `Page[datetime]`, for annotations.
    #[classmethod]
    fn __class_getitem__<'py>(
        class: &Bound<'py, PyType>,
        item: Bound<'py, PyAny>,
    ) -> PyResult<Bound<'py, PyAny>> {
        let types = class.py().import("types")?;
        types.call_method1("GenericAlias", (class, item))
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
        let found = query(py, effort, || self.0.next(after, effort))?;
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
        let found = query(py, effort, || self.0.previous(before, effort))?;
        form.write(py, found)
    }

    /// Whether `at` is an occurrence.
    #[pyo3(signature = (at, *, effort=100_000))]
    fn matches(&self, py: Python<'_>, at: &Bound<'_, PyAny>, effort: u32) -> PyResult<bool> {
        let (at, _) = read(at)?;
        query(py, effort, || self.0.matches(at, effort))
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
        let page = query(py, effort, || self.0.between(start, end, max_items, effort))?;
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
            self.0.resume(from, to, last, max_items, effort)
        })?;
        Page::new(py, page, form)
    }
}
