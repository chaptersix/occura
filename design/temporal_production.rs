//! The model's specs through Occura's builders, for the vectors and
//! properties that compare the two. Shared by `temporal.rs` and
//! `temporal_cron.rs`.
#![allow(dead_code)]

use super::reference::{RefCalendar, RefError, RefGap, RefOverlap, RefSpec};
use occura::recurrence::temporal::{
    Calendar, CronString, Field, Interval, Range as OccuraRange, Spec, SpecPlan,
};
use occura::recurrence::{
    Error, Gap, IanaZone, Instant, Limits, Overlap, Policy as OccuraPolicy, SubDaily,
};
use std::ops::Range;

pub type Policy = Option<(RefGap, RefOverlap)>;

/// Far more than any query here needs. `BudgetExceeded` is a failure.
pub const WORK: usize = 50_000_000;

/// Set TEMPORAL_MODEL_ONLY=1 to run against the model alone.
pub fn model_only() -> bool {
    std::env::var_os("TEMPORAL_MODEL_ONLY").is_some()
}

/// The model's name for one of Occura's rejections.
pub fn class(e: Error) -> RefError {
    match e {
        Error::Invalid(_) => RefError::Invalid,
        Error::Unsupported(_) => RefError::Unsupported,
        Error::InputLimit => RefError::InputLimit,
        other => panic!("occura: {other:?}"),
    }
}

pub fn inst(t: i64) -> Instant {
    Instant::from_unix(t).unwrap()
}

pub fn production_policy(policy: Policy) -> Option<OccuraPolicy> {
    policy.map(|(gap, overlap)| OccuraPolicy {
        gap: match gap {
            RefGap::Skip => Gap::Skip,
            RefGap::ShiftForward => Gap::ShiftForward,
            RefGap::ShiftBackward => Gap::ShiftBackward,
            RefGap::Transition => Gap::Transition,
            RefGap::Error => Gap::Error,
        },
        overlap: match overlap {
            RefOverlap::Earlier => Overlap::Earlier,
            RefOverlap::Later => Overlap::Later,
            RefOverlap::Both => Overlap::Both,
            RefOverlap::Skip => Overlap::Skip,
            RefOverlap::Error => Overlap::Error,
        },
        sub_daily: SubDaily::LocalLabels,
    })
}

/// Fields are set in the order second, minute, hour, day of month, month,
/// year, day of week, then the comment.
pub fn production_calendar(c: &RefCalendar) -> Result<Calendar, Error> {
    let mut out = Calendar::new();
    for (field, ranges) in [
        (Field::Second, &c.second),
        (Field::Minute, &c.minute),
        (Field::Hour, &c.hour),
        (Field::DayOfMonth, &c.day_of_month),
        (Field::Month, &c.month),
        (Field::Year, &c.year),
        (Field::DayOfWeek, &c.day_of_week),
    ] {
        let ranges: Vec<OccuraRange> = ranges
            .iter()
            .map(|r| OccuraRange::new(r.start, r.end, r.step))
            .collect();
        out = out.with(field, &ranges)?;
    }
    out.with_comment(&c.comment)
}

/// The same spec through Occura's builders. Intervals must be non-negative
/// and bounds within years 1 to 9999: Occura's types hold nothing else.
pub fn production_spec(spec: &RefSpec) -> Result<Spec, Error> {
    let unsigned = |v: i64| u64::try_from(v).expect("unrepresentable interval");
    let mut out = Spec::new();
    for c in &spec.calendars {
        out = out.calendar(production_calendar(c)?)?;
    }
    for &(every, phase) in &spec.intervals {
        out = out.interval(Interval::new(unsigned(every), unsigned(phase))?)?;
    }
    for text in &spec.cron {
        out = out.cron_string(CronString::parse(text)?)?;
    }
    for c in &spec.excludes {
        out = out.exclude(production_calendar(c)?)?;
    }
    if let Some(t) = spec.start {
        out = out.starting(Instant::from_unix(t)?);
    }
    if let Some(t) = spec.end {
        out = out.ending(Instant::from_unix(t)?);
    }
    Ok(out)
}

/// Run `f` on Occura's plan. Without a zone or a policy the plan is UTC.
pub fn with_plan<T>(
    spec: &RefSpec,
    zone: Option<&str>,
    policy: Policy,
    f: impl FnOnce(&SpecPlan) -> T,
) -> T {
    let spec = production_spec(spec).expect("production rejects the spec");
    if zone.is_none() && policy.is_none() {
        f(&spec.compile().unwrap())
    } else {
        let zone = IanaZone::load(zone.unwrap_or("UTC")).unwrap();
        f(&spec
            .compile_in(zone.as_zone(), production_policy(policy))
            .unwrap())
    }
}

/// The window through `between` and `resume`, `items` at a time.
pub fn pages(plan: &SpecPlan, window: &Range<i64>, items: usize) -> Vec<i64> {
    let limits = Limits { work: WORK, items };
    let window = inst(window.start)..inst(window.end);
    let mut page = plan.between(window.clone(), limits).expect("between");
    let mut out = Vec::new();
    loop {
        assert!(page.items.len() <= items);
        out.extend(page.items.iter().map(|i| i.unix_seconds()));
        let Some(last) = page.more else { return out };
        assert_eq!(page.items.len(), items);
        assert_eq!(page.items.last(), Some(&last));
        page = plan.resume(window.clone(), last, limits).expect("resume");
    }
}
