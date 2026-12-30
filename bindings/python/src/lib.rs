//! The native half of the Python package `occura`. It converts arguments and
//! results and calls `occura-host`. The contract is in README.md beside this
//! crate and in docs/host.md.
//!
//! There is no unsafe code here. PyO3 has the calls into the interpreter.
#![forbid(unsafe_code)]

mod batch;
mod calendar;
mod columns;
mod error;
mod instant;
mod schedule;

use occura_host::Status;
use pyo3::prelude::*;
use pyo3::types::PyDict;

/// The default limit on the work of one query. The signatures repeat the
/// number, so that `help` shows it. The stub check compares it.
const EFFORT: u32 = 100_000;

/// What the answers of this build depend on. Store it beside instants that
/// you keep.
#[pyclass(frozen, get_all, module = "occura")]
struct Versions {
    /// The version of the engine.
    engine: &'static str,
    /// The version of the bundled time zone data, such as `2026f`.
    tzdb: String,
    /// The profile of each format, by its name.
    profiles: Py<PyDict>,
    /// The profile by which `open_calendar` reads a calendar file.
    icalendar: &'static str,
}

#[pymethods]
impl Versions {
    fn __repr__(&self, py: Python<'_>) -> PyResult<String> {
        let profiles = self.profiles.bind(py).repr()?;
        let Self {
            engine,
            tzdb,
            icalendar,
            ..
        } = self;
        Ok(format!(
            "Versions(engine='{engine}', tzdb='{tzdb}', profiles={profiles}, \
             icalendar='{icalendar}')"
        ))
    }
}

/// The versions of the engine, the zone data and each profile.
#[pyfunction]
fn versions(py: Python<'_>) -> PyResult<Versions> {
    let versions = occura_host::versions();
    let profiles = PyDict::new(py);
    for (format, profile) in versions.profiles {
        profiles.set_item(format.name(), profile)?;
    }
    Ok(Versions {
        engine: versions.engine,
        tzdb: versions.tzdb,
        profiles: profiles.unbind(),
        icalendar: versions.icalendar,
    })
}

#[pymodule]
fn _native(module: &Bound<'_, PyModule>) -> PyResult<()> {
    module.add_function(wrap_pyfunction!(versions, module)?)?;
    module.add_function(wrap_pyfunction!(schedule::open, module)?)?;
    module.add_function(wrap_pyfunction!(calendar::open_calendar, module)?)?;
    module.add_class::<Versions>()?;
    module.add_class::<schedule::Schedule>()?;
    module.add_class::<schedule::Page>()?;
    module.add_class::<schedule::Spans>()?;
    module.add_class::<batch::Rows>()?;
    module.add_class::<batch::Batch>()?;
    module.add_class::<calendar::Calendar>()?;
    module.add_class::<batch::Answers>()?;
    module.add_class::<batch::Reduced>()?;
    module.add_class::<batch::Best>()?;
    module.add_class::<batch::Due>()?;
    module.add_class::<batch::Entries>()?;
    let names = PyDict::new(module.py());
    for status in Status::ALL {
        names.set_item(status.code(), status.name())?;
    }
    module.add("STATUS_NAMES", names)?;
    error::add(module)
}
