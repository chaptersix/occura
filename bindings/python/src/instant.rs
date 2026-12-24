use pyo3::exceptions::{PyOverflowError, PyTypeError, PyValueError};
use pyo3::prelude::*;
use pyo3::sync::PyOnceLock;
use pyo3::types::{PyDateTime, PyDelta, PyTzInfo};

const DAY: i64 = 86_400;

/// 1970-01-01T00:00:00Z as a `datetime`.
fn epoch(py: Python<'_>) -> PyResult<&Bound<'_, PyDateTime>> {
    static EPOCH: PyOnceLock<Py<PyDateTime>> = PyOnceLock::new();
    let epoch = EPOCH.get_or_try_init(py, || {
        let utc = PyTzInfo::utc(py)?;
        PyDateTime::new(py, 1970, 1, 1, 0, 0, 0, 0, Some(&*utc)).map(Bound::unbind)
    })?;
    Ok(epoch.bind(py))
}

/// The form in which a caller wrote an instant, and gets results back.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Form {
    Seconds,
    DateTime,
}

impl Form {
    /// An instant for the caller. The host returns only years 1 through 9999,
    /// which `datetime` covers.
    pub fn write(self, py: Python<'_>, unix: i64) -> PyResult<Py<PyAny>> {
        if self == Self::Seconds {
            return Ok(unix.into_pyobject(py)?.into_any().unbind());
        }
        let days = i32::try_from(unix.div_euclid(DAY))?;
        let seconds = i32::try_from(unix.rem_euclid(DAY))?;
        let delta = PyDelta::new(py, days, seconds, 0, false)?;
        Ok(epoch(py)?.add(delta)?.unbind())
    }
}

/// Read an int of Unix seconds or an aware `datetime`.
pub fn read(value: &Bound<'_, PyAny>) -> PyResult<(i64, Form)> {
    if let Ok(datetime) = value.cast::<PyDateTime>() {
        return Ok((seconds(datetime)?, Form::DateTime));
    }
    match value.extract::<i64>() {
        Ok(unix) => Ok((unix, Form::Seconds)),
        // No int beyond 64 bits is an instant. The host refuses this one, as
        // it does every number outside years 1 through 9999.
        Err(error) if error.is_instance_of::<PyOverflowError>(value.py()) => {
            Ok((i64::MAX, Form::Seconds))
        }
        Err(error) if !error.is_instance_of::<PyTypeError>(value.py()) => Err(error),
        Err(_) => Err(PyTypeError::new_err(format!(
            "an instant is an int of Unix seconds or an aware datetime, not {}",
            value.get_type().name()?
        ))),
    }
}

/// Read two instants of one form.
pub fn read_window(start: &Bound<'_, PyAny>, end: &Bound<'_, PyAny>) -> PyResult<(i64, i64, Form)> {
    let ((start, form), (end, other)) = (read(start)?, read(end)?);
    if form != other {
        return Err(PyTypeError::new_err(
            "write the instants of one call all as int or all as datetime",
        ));
    }
    Ok((start, end, form))
}

fn seconds(value: &Bound<'_, PyDateTime>) -> PyResult<i64> {
    let py = value.py();
    // A tzinfo can still answer None, and such a value is naive as well.
    if value.call_method0("utcoffset")?.is_none() {
        return Err(PyValueError::new_err(
            "naive datetime: without a UTC offset it does not name one instant. \
             Give it a tzinfo, for example datetime.now(timezone.utc)",
        ));
    }
    let since = value.sub(epoch(py)?)?;
    // A subclass can be finer than its base. pandas.Timestamp is.
    let finer = match value.cast_exact::<PyDateTime>() {
        Ok(_) => None,
        Err(_) => value.getattr_opt("nanosecond")?,
    };
    let finer = finer.map_or(Ok(0), |n| n.extract::<i64>())?;
    if finer != 0 || since.getattr("microseconds")?.extract::<i64>()? != 0 {
        return Err(PyValueError::new_err(
            "datetime with a fraction of a second: instants are whole seconds. \
             Round it: for next down, with .replace(microsecond=0), and for previous up, in UTC",
        ));
    }
    let days: i64 = since.getattr("days")?.extract()?;
    let seconds: i64 = since.getattr("seconds")?.extract()?;
    Ok(days * DAY + seconds)
}
