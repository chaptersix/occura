use occura_host::{Status, Stop};
use pyo3::prelude::*;
use pyo3::{create_exception, exceptions::PyException};

create_exception!(
    occura,
    OccuraError,
    PyException,
    "A call without a value. `status` and `reason` are the codes of docs/host.md."
);
create_exception!(
    occura,
    NoOccurrence,
    OccuraError,
    "`next` or `previous` found nothing. This is an answer and not a fault."
);

/// Define one class for each status and the conversion to it.
macro_rules! statuses {
    ($($status:ident: $base:ident = $doc:literal,)*) => {
        $(create_exception!(occura, $status, $base, $doc);)*

        /// The exception for a status. One that this crate does not know is
        /// an `OccuraError` with its number.
        pub fn raise(py: Python<'_>, stop: Stop) -> PyErr {
            let text = stop.to_string();
            let error = match stop.status {
                $(Status::$status => $status::new_err(text),)*
                _ => OccuraError::new_err(text),
            };
            let value = error.value(py);
            let set = value
                .setattr("status", stop.status.code())
                .and_then(|()| value.setattr("reason", stop.detail.code()));
            set.err().unwrap_or(error)
        }

        pub fn add(module: &Bound<'_, PyModule>) -> PyResult<()> {
            let py = module.py();
            let base = py.get_type::<OccuraError>();
            // For an instance that a caller makes. `raise` sets both.
            base.setattr("status", 0)?;
            base.setattr("reason", 0)?;
            module.add("OccuraError", base)?;
            module.add("NoOccurrence", py.get_type::<NoOccurrence>())?;
            $(module.add(stringify!($status), py.get_type::<$status>())?;)*
            Ok(())
        }
    };
}

statuses! {
    KnownEmpty: NoOccurrence = "The schedule has no rule and holds no dates at all.",
    Exhausted: NoOccurrence = "No later occurrence through year 9999, or for `previous` no earlier one.",
    Invalid: OccuraError = "The input breaks the grammar or a range.",
    Unsupported: OccuraError = "The input is outside the supported subset.",
    MissingZone: OccuraError = "The zone is absent, unknown or not the one that the text needs.",
    OutOfRange: OccuraError = "An instant or local time is outside years 1 through 9999.",
    InputLimit: OccuraError = "The text or `max_items` is over its limit.",
    BudgetExceeded: OccuraError = "The effort limit ran out.",
    Unsynchronized: OccuraError = "DTSTART is not an instance of its rule.",
    MissingTime: OccuraError = "A local time falls in a gap and the policy rejects it.",
    RepeatedTime: OccuraError = "A local time falls in an overlap and the policy rejects it.",
}
