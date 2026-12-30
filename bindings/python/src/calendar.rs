use crate::batch::{Batch, Held};
use crate::columns::{array, string};
use crate::error::{raise, raise_in_file};
use occura_host::{NamedPolicy, ZoneSource};
use pyo3::buffer::PyBuffer;
use pyo3::exceptions::{PyIndexError, PyTypeError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyString, PyTuple};
use std::borrow::Cow;

/// The events, to-dos and journal entries of a calendar file, one for each
/// row, with every call of a `Batch`. A row can be a series with moved and
/// cancelled instances.
#[pyclass(frozen, get_all, extends = Batch, module = "occura")]
pub struct Calendar {
    /// `VEVENT`, `VTODO` or `VJOURNAL` for each row, a tuple of str.
    kind: Py<PyTuple>,
    /// The UID of each row, a tuple of str. None for a row without one that
    /// can be read, which has a fault.
    uid: Py<PyTuple>,
    /// The METHOD of the calendar object of each row, a tuple of str. None
    /// without one.
    method: Py<PyTuple>,
    /// The line where the first component of each row begins, from 1, int64.
    line: Py<PyAny>,
    /// The line that the fault of each row names, int64. 0 for a row that
    /// opened.
    fault_line: Py<PyAny>,
}

/// The octets of a file. Those of `bytes` and `str` are not copied, since
/// neither can change.
fn octets<'a>(text: &'a Bound<'_, PyAny>) -> PyResult<Cow<'a, [u8]>> {
    if let Ok(bytes) = text.cast::<PyBytes>() {
        return Ok(bytes.as_bytes().into());
    }
    if let Ok(text) = text.cast::<PyString>() {
        string("text", text, None)?;
        return Ok(text.to_str()?.as_bytes().into());
    }
    let buffer = PyBuffer::<u8>::get(text).map_err(|_| {
        let kind = text.get_type();
        PyTypeError::new_err(format!("text has type {kind}, not bytes or str"))
    })?;
    Ok(buffer.to_vec(text.py())?.into())
}

/// Read a calendar file, of which each event is one row. `text` is its octets
/// or a `str`, which is read as its UTF-8. `zone` is that of times without a
/// TZID and of dates. `zones` says where the zone of a TZID comes from:
/// `bundled`, `unknown` or `file`. A fault inside an event is the status of its row. Any
/// other is raised, with its line in `line`.
#[pyfunction]
#[pyo3(signature = (text, zone=None, policy=None, zones="bundled"))]
pub fn open_calendar<'py>(
    py: Python<'py>,
    text: &Bound<'py, PyAny>,
    zone: Option<&str>,
    policy: Option<&str>,
    zones: &str,
) -> PyResult<Bound<'py, Calendar>> {
    let text = octets(text)?;
    let policy = policy.map(NamedPolicy::from_name).transpose();
    let policy = policy.map_err(|stop| raise(py, stop))?;
    let zones = ZoneSource::from_name(zones).map_err(|stop| raise(py, stop))?;
    let read = py.detach(|| occura_host::open_calendar(&text, zone, policy, Some(zones)));
    let calendar = read.map_err(|stop| raise_in_file(py, stop))?;

    let rows = 0..calendar.batch().len();
    let kind = rows.clone().filter_map(|row| calendar.kind(row));
    let kind = kind.map(|kind| PyString::intern(py, kind));
    let uid = rows.clone().map(|row| calendar.uid(row));
    // The rows of an object share one METHOD, which can be long.
    let mut last: Option<(&str, Bound<'_, PyString>)> = None;
    let method = rows.clone().map(|row| {
        let method = calendar.method(row)?;
        let shared = last.take().filter(|(text, _)| std::ptr::eq(*text, method));
        let (_, string) =
            last.insert(shared.unwrap_or_else(|| (method, PyString::new(py, method))));
        Some(string.clone())
    });
    let line = rows.clone().map(|row| calendar.line(row));
    let fault_line = rows.map(|row| calendar.fault_line(row));
    let columns = Calendar {
        kind: PyTuple::new(py, kind.collect::<Vec<_>>())?.unbind(),
        uid: PyTuple::new(py, uid.collect::<Vec<_>>())?.unbind(),
        method: PyTuple::new(py, method.collect::<Vec<_>>())?.unbind(),
        line: lines(py, line)?,
        fault_line: lines(py, fault_line)?,
    };
    let batch = Batch::new(Held::Calendar(Box::new(calendar)));
    Bound::new(py, PyClassInitializer::from(batch).add_subclass(columns))
}

#[pymethods]
impl Calendar {
    /// The name and version of every time zone that a row used, or None for a
    /// row that did not open. A number that is not a row is an `IndexError`, or
    /// an `OverflowError` if it does not fit in 64 bits.
    fn zone_versions(slf: PyRef<'_, Self>, row: isize) -> PyResult<Option<Py<PyTuple>>> {
        let py = slf.py();
        let calendar = slf.as_super().calendar().expect("the base of a Calendar");
        let rows = calendar.batch().len();
        let row = usize::try_from(row).ok().filter(|&row| row < rows);
        let row =
            row.ok_or_else(|| PyIndexError::new_err(format!("row is not one of the {rows} rows")))?;
        let versions = calendar.zone_versions(row);
        let versions = versions.map(|versions| PyTuple::new(py, versions));
        Ok(versions.transpose()?.map(Bound::unbind))
    }
}

/// A column of line numbers, with 0 for none.
fn lines(py: Python<'_>, lines: impl Iterator<Item = Option<usize>>) -> PyResult<Py<PyAny>> {
    // A file has at most 2^24 octets, and so fewer lines than an i64 can count.
    let lines: Vec<_> = lines.map(|line| line.unwrap_or(0) as i64).collect();
    array(py, "q", &[&lines], i64::to_ne_bytes)
}
