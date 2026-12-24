use crate::instant;
use pyo3::buffer::{PyBuffer, PyUntypedBuffer};
use pyo3::exceptions::{PyMemoryError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::types::{PyBytes, PyIterator, PyMemoryView, PyString};

/// A column of strings. It holds the caller's `str` objects, which cannot
/// change, and not the sequence that they came in, which can.
pub enum Column {
    /// The same value in every row.
    All(Option<Py<PyString>>),
    Each(Vec<Option<Py<PyString>>>),
}

/// Accept a `str` that can be read as UTF-8, so that no later call fails.
fn string(name: &str, value: &Bound<'_, PyAny>, row: Option<usize>) -> PyResult<Py<PyString>> {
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
                "{name} has more rows than text, which has {row}"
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
        "{name} has {len} rows and text has {rows}"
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

    /// One entry per row. The strings are those of the `str` objects.
    pub fn view<'a>(&'a self, py: Python<'a>, rows: usize) -> PyResult<Vec<Option<&'a str>>> {
        let str = |s: &'a Option<Py<PyString>>| s.as_ref().map(|s| s.to_str(py)).transpose();
        match self {
            Self::All(value) => Ok(vec![str(value)?; rows]),
            Self::Each(values) => values.iter().map(str).collect(),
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

impl Cursors {
    /// Read one instant for every row, a buffer of int64, or an iterable of
    /// instants.
    pub fn read(value: &Bound<'_, PyAny>, rows: usize) -> PyResult<Self> {
        // A NumPy scalar is a buffer without dimensions, and one instant.
        let buffer = PyBuffer::<i64>::get(value).ok();
        let buffer = buffer.filter(|b| b.dimensions() > 0 && native(b));
        if let Some(buffer) = buffer {
            if buffer.dimensions() > 1 {
                return Err(PyValueError::new_err("after has more than one dimension"));
            }
            length("after", buffer.item_count(), rows)?;
            return Ok(Self::Each(buffer.to_vec(value.py())?));
        }
        // The items of `bytes` are ints too, but they are parts of the int64
        // values that the caller meant.
        let bytes = PyUntypedBuffer::get(value).ok();
        if bytes.is_some_and(|b| b.dimensions() > 0 && b.item_size() == 1) {
            return Err(PyTypeError::new_err(
                "after is a buffer of single bytes, not of int64",
            ));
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
