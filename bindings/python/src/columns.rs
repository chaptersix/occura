use crate::instant;
use pyo3::buffer::{PyBuffer, PyUntypedBuffer};
use pyo3::exceptions::{PyMemoryError, PyOverflowError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyByteArray, PyBytes, PyIterator, PyMemoryView, PyString};
use std::ops::Range;

/// A column of strings. It holds the caller's `str` objects, which cannot
/// change, and not the sequence that they came in, which can.
pub enum Column {
    /// The same value in every row.
    All(Option<Py<PyString>>),
    Each(Vec<Option<Py<PyString>>>),
}

/// Accept a `str` that can be read as UTF-8, so that no later call fails.
pub fn string(name: &str, value: &Bound<'_, PyAny>, row: Option<usize>) -> PyResult<Py<PyString>> {
    let place = || row.map_or(String::new(), |row| format!(" in row {row}"));
    let Ok(string) = value.cast::<PyString>() else {
        let (place, kind) = (place(), value.get_type());
        let text = format!("{name}{place} has type {kind}, not str");
        return Err(PyTypeError::new_err(text));
    };
    if string.to_str().is_err() {
        let text = format!("{name}{} has no UTF-8 form", place());
        return Err(PyValueError::new_err(text));
    }
    Ok(string.clone().unbind())
}

/// An empty vector with room for `n` values.
pub fn room<T>(n: usize, name: &str) -> PyResult<Vec<T>> {
    let mut out = Vec::new();
    out.try_reserve_exact(n)
        .map_err(|_| PyMemoryError::new_err(format!("no memory for {name}")))?;
    Ok(out)
}

/// `n` times the value.
pub fn filled<T: Clone>(value: T, n: usize, name: &str) -> PyResult<Vec<T>> {
    let mut out = room(n, name)?;
    out.resize(n, value);
    Ok(out)
}

/// Read the items of an iterable, which can be endless. It ends with an error
/// after `rows` items if that is known, and otherwise on a signal or without
/// memory.
fn collect<T>(
    name: &str,
    items: Bound<'_, PyIterator>,
    rows: Option<usize>,
    read: impl Fn(usize, &Bound<'_, PyAny>) -> PyResult<T>,
) -> PyResult<Vec<T>> {
    let py = items.py();
    let mut out = Vec::new();
    for (row, item) in items.enumerate() {
        if rows.is_some_and(|rows| row >= rows) {
            return Err(PyValueError::new_err(format!(
                "{name} has more than {row} rows"
            )));
        }
        if row % 4096 == 0 {
            py.check_signals()?;
            out.try_reserve(4096)
                .map_err(|_| PyMemoryError::new_err(format!("no memory for {name}")))?;
        }
        out.push(read(row, &item?)?);
    }
    if let Some(rows) = rows {
        length(name, out.len(), rows)?;
    }
    Ok(out)
}

fn length(name: &str, len: usize, rows: usize) -> PyResult<()> {
    if len == rows {
        return Ok(());
    }
    Err(PyValueError::new_err(format!(
        "{name} has {len} rows, not {rows}"
    )))
}

/// The text of each row, from any iterable of `str`.
pub fn texts(value: &Bound<'_, PyAny>) -> PyResult<Vec<Py<PyString>>> {
    if value.is_instance_of::<PyString>() {
        return Err(PyTypeError::new_err(
            "text is one str. A batch needs a sequence of them",
        ));
    }
    collect("text", value.try_iter()?, None, |row, item| {
        string("text", item, Some(row))
    })
}

impl Column {
    /// Read one `str` for every row, or an iterable with one for each.
    pub fn read(
        name: &str,
        value: &Bound<'_, PyAny>,
        rows: usize,
        optional: bool,
    ) -> PyResult<Self> {
        if optional && value.is_none() {
            return Ok(Self::All(None));
        }
        if value.is_instance_of::<PyString>() || value.is_none() {
            return Ok(Self::All(Some(string(name, value, None)?)));
        }
        let read = |row, item: &Bound<'_, PyAny>| {
            if optional && item.is_none() {
                return Ok(None);
            }
            string(name, item, Some(row)).map(Some)
        };
        collect(name, value.try_iter()?, Some(rows), read).map(Self::Each)
    }

    /// The entries of the given rows. The strings are those of the `str`
    /// objects.
    pub fn view<'a>(
        &'a self,
        py: Python<'a>,
        rows: Range<usize>,
    ) -> PyResult<Vec<Option<&'a str>>> {
        let str = |s: &'a Option<Py<PyString>>| s.as_ref().map(|s| s.to_str(py)).transpose();
        match self {
            Self::All(value) => filled(str(value)?, rows.len(), "the columns"),
            Self::Each(values) => {
                let mut out = room(rows.len(), "the columns")?;
                for value in &values[rows] {
                    out.push(str(value)?);
                }
                Ok(out)
            }
        }
    }
}

/// Whether the numbers have the byte order of this machine. PyO3 0.30.1
/// accepts big-endian buffers on a little-endian machine without a swap.
fn native(buffer: &PyBuffer<i64>) -> bool {
    let big = matches!(buffer.format().to_bytes(), [b'>' | b'!', ..]);
    !big || cfg!(target_endian = "big")
}

/// The cursors of a call.
pub enum Cursors {
    All(i64),
    Each(Vec<i64>),
}

/// The numbers of a buffer of int64.
fn int64(name: &str, value: &Bound<'_, PyAny>, rows: usize) -> PyResult<Option<Vec<i64>>> {
    // A NumPy scalar is a buffer without dimensions, and one number.
    let buffer = PyBuffer::<i64>::get(value).ok();
    let Some(buffer) = buffer.filter(|b| b.dimensions() > 0 && native(b)) else {
        return Ok(None);
    };
    if buffer.dimensions() > 1 {
        let text = format!("{name} has more than one dimension");
        return Err(PyValueError::new_err(text));
    }
    length(name, buffer.item_count(), rows)?;
    let mut out = filled(0, rows, name)?;
    buffer.copy_to_slice(value.py(), &mut out)?;
    Ok(Some(out))
}

/// Whether the value is raw memory. Its items are ints, but they are parts of
/// the int64 values that the caller meant.
fn raw(value: &Bound<'_, PyAny>) -> bool {
    value.is_instance_of::<PyBytes>()
        || value.is_instance_of::<PyByteArray>()
        || value.is_instance_of::<PyMemoryView>() && single_bytes(value)
}

fn single_bytes(value: &Bound<'_, PyAny>) -> bool {
    let buffer = PyUntypedBuffer::get(value).ok();
    buffer.is_some_and(|b| b.dimensions() > 0 && b.item_size() == 1)
}

fn not_int64(name: &str) -> PyErr {
    PyTypeError::new_err(format!("{name} is a buffer of single bytes, not of int64"))
}

/// Read the group of each row, from a buffer of int64 or an iterable of int.
pub fn groups(value: &Bound<'_, PyAny>, rows: usize, count: usize) -> PyResult<Vec<usize>> {
    let wrong = |row: usize, group: &dyn std::fmt::Display| {
        let text = format!("group in row {row} is {group}, not one of the {count} groups");
        PyValueError::new_err(text)
    };
    let check = |row, group: i64| {
        let index = usize::try_from(group).ok().filter(|&g| g < count);
        index.ok_or_else(|| wrong(row, &group))
    };
    if let Some(groups) = int64("group", value, rows)? {
        let mut out = room(rows, "group")?;
        for (row, group) in groups.into_iter().enumerate() {
            out.push(check(row, group)?);
        }
        return Ok(out);
    }
    // Arrays of int8 are common for few groups.
    if raw(value) {
        return Err(not_int64("group"));
    }
    let read = |row, item: &Bound<'_, PyAny>| match item.extract() {
        Ok(group) => check(row, group),
        Err(error) if error.is_instance_of::<PyOverflowError>(item.py()) => Err(wrong(row, item)),
        Err(error) => Err(error),
    };
    collect("group", value.try_iter()?, Some(rows), read)
}

impl Cursors {
    /// Read one instant for every row, a buffer of int64, or an iterable of
    /// instants.
    pub fn read(value: &Bound<'_, PyAny>, rows: usize) -> PyResult<Self> {
        if let Some(cursors) = int64("after", value, rows)? {
            return Ok(Self::Each(cursors));
        }
        if single_bytes(value) {
            return Err(not_int64("after"));
        }
        let items = match value.try_iter() {
            Ok(items) => items,
            Err(error) if error.is_instance_of::<PyTypeError>(value.py()) => {
                return Ok(Self::All(instant::read(value)?.0));
            }
            Err(error) => return Err(error),
        };
        let read = |_, item: &Bound<'_, PyAny>| Ok(instant::read(item)?.0);
        collect("after", items, Some(rows), read).map(Self::Each)
    }
}

/// A read-only `memoryview` over a copy of the parts, one after the other.
/// `format` is the `struct` code of a value with `N` bytes.
pub fn array<T: Copy, const N: usize>(
    py: Python<'_>,
    format: &str,
    parts: &[&[T]],
    bytes: impl Fn(T) -> [u8; N],
) -> PyResult<Py<PyAny>> {
    let len: usize = parts.iter().map(|part| part.len()).sum();
    let data = PyBytes::new_with(py, len * N, |out| {
        let values = parts.iter().flat_map(|part| part.iter());
        for (out, &value) in out.as_chunks_mut::<N>().0.iter_mut().zip(values) {
            *out = bytes(value);
        }
        Ok(())
    })?;
    let view = PyMemoryView::from(&data)?;
    Ok(view.call_method1("cast", (format,))?.unbind())
}
