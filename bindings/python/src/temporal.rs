use crate::error::raise;
use crate::instant::read;
use crate::schedule::Schedule;
use occura_host::{NamedPolicy, TemporalCalendar as Flat, TemporalSpec};
use pyo3::prelude::*;

/// A structured calendar of a Temporal `ScheduleSpec`. Each field is a list of
/// ranges `(start, end, step)`. No default is filled in: an empty `year` is
/// every year and any other empty field selects nothing.
#[pyclass(frozen, module = "occura")]
pub struct TemporalCalendar {
    second: Vec<[i32; 3]>,
    minute: Vec<[i32; 3]>,
    hour: Vec<[i32; 3]>,
    day_of_month: Vec<[i32; 3]>,
    month: Vec<[i32; 3]>,
    year: Vec<[i32; 3]>,
    day_of_week: Vec<[i32; 3]>,
    comment: String,
}

#[pymethods]
impl TemporalCalendar {
    #[new]
    #[pyo3(signature = (*, second=Vec::new(), minute=Vec::new(), hour=Vec::new(), day_of_month=Vec::new(), month=Vec::new(), year=Vec::new(), day_of_week=Vec::new(), comment=String::new()))]
    #[allow(clippy::too_many_arguments)]
    fn new(
        second: Vec<[i32; 3]>,
        minute: Vec<[i32; 3]>,
        hour: Vec<[i32; 3]>,
        day_of_month: Vec<[i32; 3]>,
        month: Vec<[i32; 3]>,
        year: Vec<[i32; 3]>,
        day_of_week: Vec<[i32; 3]>,
        comment: String,
    ) -> Self {
        Self {
            second,
            minute,
            hour,
            day_of_month,
            month,
            year,
            day_of_week,
            comment,
        }
    }
}

impl TemporalCalendar {
    fn flat(&self) -> Flat<'_> {
        Flat {
            second: &self.second,
            minute: &self.minute,
            hour: &self.hour,
            day_of_month: &self.day_of_month,
            month: &self.month,
            year: &self.year,
            day_of_week: &self.day_of_week,
            comment: &self.comment,
        }
    }
}

/// Open the time selection of a Temporal `ScheduleSpec`: the union of the
/// calendars, intervals and cron strings, within `start` and `end`, which are
/// inclusive, without the exclusions. `intervals` has `(every, phase)` in
/// seconds. No policy is `literal-clock`.
#[pyfunction]
#[pyo3(signature = (*, calendars=Vec::new(), intervals=Vec::new(), cron_strings=Vec::new(), exclusions=Vec::new(), start=None, end=None, zone=None, policy=None, length=None))]
#[allow(clippy::too_many_arguments)]
pub fn open_temporal_spec(
    py: Python<'_>,
    calendars: Vec<Py<TemporalCalendar>>,
    intervals: Vec<[u64; 2]>,
    cron_strings: Vec<String>,
    exclusions: Vec<Py<TemporalCalendar>>,
    start: Option<&Bound<'_, PyAny>>,
    end: Option<&Bound<'_, PyAny>>,
    zone: Option<&str>,
    policy: Option<&str>,
    length: Option<&str>,
) -> PyResult<Schedule> {
    let instant = |value: Option<&Bound<'_, PyAny>>| {
        value
            .map(|value| Ok::<_, PyErr>(read(value)?.0))
            .transpose()
    };
    let (start, end) = (instant(start)?, instant(end)?);
    let calendars: Vec<_> = calendars.iter().map(|c| c.get().flat()).collect();
    let exclusions: Vec<_> = exclusions.iter().map(|c| c.get().flat()).collect();
    let cron_strings: Vec<_> = cron_strings.iter().map(String::as_str).collect();
    let spec = TemporalSpec {
        calendars: &calendars,
        intervals: &intervals,
        cron_strings: &cron_strings,
        exclusions: &exclusions,
        start,
        end,
    };
    let handle = policy
        .map(NamedPolicy::from_name)
        .transpose()
        .and_then(|policy| occura_host::open_temporal_spec(&spec, zone, policy, length));
    handle.map(Schedule::own).map_err(|stop| raise(py, stop))
}
