//! A Temporal `ScheduleSpec` as flat values, without any text format around it.

use crate::handle::positive;
use crate::{Handle, NamedPolicy, Stop};
use alloc::vec::Vec;
use occura::recurrence::temporal::{Calendar, CronString, Field, Interval, Range, Spec};
use occura::recurrence::{IanaZone, Instant};

/// A structured calendar. Each field is a list of ranges `[start, end, step]`,
/// the raw numbers of the protobuf message: an `end` of zero below `start`
/// means `start`, and a `step` of zero means one.
///
/// No default is filled in. An empty `year` selects every year, and any other
/// empty field selects nothing, so the value of `default()` never matches.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TemporalCalendar<'a> {
    /// 0 through 59.
    pub second: &'a [[i32; 3]],
    /// 0 through 59.
    pub minute: &'a [[i32; 3]],
    /// 0 through 23.
    pub hour: &'a [[i32; 3]],
    /// 1 through 31.
    pub day_of_month: &'a [[i32; 3]],
    /// 1 through 12.
    pub month: &'a [[i32; 3]],
    /// 2000 through 2100.
    pub year: &'a [[i32; 3]],
    /// 0 through 6 with 0 = Sunday.
    pub day_of_week: &'a [[i32; 3]],
    /// At most 200 bytes. It changes no answer.
    pub comment: &'a str,
}

/// The time selection of a Temporal `ScheduleSpec`: the union of the
/// calendars, intervals and cron strings, within the bounds, without the
/// exclusions. Jitter is not represented, and `timezone_name` is the zone of
/// [`open_temporal_spec`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TemporalSpec<'a> {
    /// `structured_calendar`.
    pub calendars: &'a [TemporalCalendar<'a>],
    /// `interval`, each `[every, phase]` in seconds.
    pub intervals: &'a [[u64; 2]],
    /// `cron_string`.
    pub cron_strings: &'a [&'a str],
    /// `exclude_structured_calendar`.
    pub exclusions: &'a [TemporalCalendar<'a>],
    /// `start_time`, inclusive, in Unix seconds.
    pub start: Option<i64>,
    /// `end_time`, inclusive, in Unix seconds.
    pub end: Option<i64>,
}

fn calendar(flat: &TemporalCalendar) -> Result<Calendar, Stop> {
    let mut calendar = Calendar::new();
    for (field, ranges) in [
        (Field::Second, flat.second),
        (Field::Minute, flat.minute),
        (Field::Hour, flat.hour),
        (Field::DayOfMonth, flat.day_of_month),
        (Field::Month, flat.month),
        (Field::Year, flat.year),
        (Field::DayOfWeek, flat.day_of_week),
    ] {
        // One more than the engine takes is enough for it to refuse the field.
        let ranges = ranges.iter().take(1025);
        let ranges: Vec<_> = ranges.map(|&[a, b, c]| Range::new(a, b, c)).collect();
        calendar = calendar.with(field, &ranges)?;
    }
    Ok(calendar.with_comment(flat.comment)?)
}

fn read(flat: &TemporalSpec) -> Result<Spec, Stop> {
    let mut spec = Spec::new();
    for c in flat.calendars {
        spec = spec.calendar(calendar(c)?)?;
    }
    for &[every, phase] in flat.intervals {
        spec = spec.interval(Interval::new(every, phase)?)?;
    }
    for text in flat.cron_strings {
        spec = spec.cron_string(CronString::parse(text)?)?;
    }
    for c in flat.exclusions {
        spec = spec.exclude(calendar(c)?)?;
    }
    if let Some(t) = flat.start {
        spec = spec.starting(Instant::from_unix(t)?);
    }
    if let Some(t) = flat.end {
        spec = spec.ending(Instant::from_unix(t)?);
    }
    Ok(spec)
}

/// Compile a Temporal spec, as `occura::recurrence::temporal::Spec` does.
///
/// * `zone` is an exact IANA name. Without one, labels are UTC.
/// * `policy` resolves local times at offset changes. `None` is
///   `literal-clock`. A policy has no effect without a zone, and its elapsed
///   time stepping has none here.
/// * `length` is as for [`open`](crate::open).
///
/// Every query of the [`Handle`] works but [`Handle::previous`], which is
/// `unsupported`.
///
/// # Errors
///
/// The spec is read first, in the order of the fields of [`TemporalSpec`],
/// then the length, then the zone is loaded, then the spec is compiled, then
/// the length attached. The first problem is reported.
pub fn open_temporal_spec(
    spec: &TemporalSpec,
    zone: Option<&str>,
    policy: Option<NamedPolicy>,
    length: Option<&str>,
) -> Result<Handle, Stop> {
    let spec = read(spec)?;
    let length = length.map(positive).transpose()?;
    let mut plan = match zone.map(IanaZone::load).transpose()? {
        Some(zone) => spec.compile_in(zone.as_zone(), policy.map(NamedPolicy::policy)),
        None => spec.compile(),
    }?;
    if let Some(length) = length {
        plan = plan.lasting(length)?;
    }
    Ok(Handle::temporal(plan))
}
