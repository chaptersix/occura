#![no_main]
#[allow(dead_code)]
#[path = "../../design/cron_reference.rs"]
mod model;
#[allow(dead_code)]
#[path = "../../design/temporal_reference.rs"]
mod temporal_model;

use chrono::{Datelike, NaiveDate, TimeDelta, Timelike};
use libfuzzer_sys::fuzz_target;
use model::{Dialect as Model, RefCron, RefError};
use occura::recurrence::cron::{Cron, CronPlan, Dialect};
use occura::recurrence::*;

/// The dialects of `model`. The Temporal dialect has its own.
const DIALECTS: [Dialect; 5] = [
    Dialect::Posix2017,
    Dialect::Vixie,
    Dialect::Quartz,
    Dialect::EventBridge,
    Dialect::Kubernetes,
];

/// How many steps to scan from each end of the space before a successor.
const SCAN: i64 = 128;

/// Accepted, or the class of the refusal.
#[derive(Debug, PartialEq)]
enum Class {
    Ok,
    Invalid,
    Unsupported,
    InputLimit,
    Other,
}

fn class(dialect: Dialect, text: &str) -> (Class, Class) {
    let occura = match Cron::parse(dialect, text) {
        Ok(_) => Class::Ok,
        Err(Error::Invalid(_)) => Class::Invalid,
        Err(Error::Unsupported(_)) => Class::Unsupported,
        Err(Error::InputLimit) => Class::InputLimit,
        Err(_) => Class::Other,
    };
    if dialect == Dialect::Temporal {
        use temporal_model::{parse_cron, RefCron, RefError};
        let model = match parse_cron(text) {
            Ok(RefCron::Fields { .. }) => Class::Ok,
            // An interval has no fields, so this dialect refuses it.
            Ok(RefCron::Every { .. }) | Err(RefError::Unsupported) => Class::Unsupported,
            Err(RefError::Invalid) => Class::Invalid,
            Err(RefError::InputLimit) => Class::InputLimit,
        };
        return (occura, model);
    }
    let model = match dialect {
        Dialect::Posix2017 => Model::Posix,
        Dialect::Vixie => Model::Vixie,
        Dialect::Quartz => Model::Quartz,
        Dialect::EventBridge => Model::EventBridge,
        Dialect::Kubernetes => Model::Kubernetes,
        other => unreachable!("{other:?} is not in DIALECTS"),
    };
    let model = match RefCron::parse(model, text) {
        Ok(_) => Class::Ok,
        Err(RefError::Invalid) => Class::Invalid,
        Err(RefError::Unsupported) => Class::Unsupported,
        Err(RefError::InputLimit) => Class::InputLimit,
        Err(_) => Class::Other,
    };
    (occura, model)
}

/// The offsets to test in `1..gap`, in steps: at most `SCAN` from each end.
fn steps(gap: i64) -> impl Iterator<Item = i64> {
    let head = 1..gap.min(SCAN + 1);
    let tail = (gap - SCAN).max(SCAN + 1)..gap;
    head.chain(tail)
}

/// No instant of the dialect's smallest unit between `after` and `hit` is a
/// member.
fn least(plan: &CronPlan, after: Instant, hit: Instant, unit: i64) {
    let first = after.unix_seconds().div_euclid(unit);
    let gap = (hit.unix_seconds() + unit - 1).div_euclid(unit) - first;
    for k in steps(gap) {
        let t = Instant::from_unix((first + k) * unit).unwrap();
        if let Ok(member) = plan.matches(t, 512) {
            assert!(!member, "next skipped {t} and returned {hit}");
        }
    }
}

/// `previous` returns a member before `t`, skips none, and undoes `next`.
fn before(plan: &CronPlan, t: Instant, unit: i64) {
    let Ok(answer) = plan.previous(t, 512) else {
        return;
    };
    let Next::At(hit) = answer else {
        assert_eq!(answer, Next::Exhausted);
        return;
    };
    assert!(hit < t);
    // Membership can need more work than the query that found the hit.
    assert_eq!(plan.matches(hit, 100_000), Ok(true));
    least(plan, hit, t, unit);
    if let Ok(next) = plan.next(hit, 512) {
        let Next::At(next) = next else {
            // Nothing follows the hit, so `t` is no occurrence.
            assert_ne!(plan.matches(t, 512), Ok(true));
            return;
        };
        // Nothing lies between, so it is `t` or a later occurrence.
        assert!(next >= t);
        assert_eq!(plan.matches(t, 512).unwrap_or(next == t), next == t);
        if let Ok(back) = plan.previous(next, 512) {
            assert_eq!(back, Next::At(hit));
        }
    }
}

/// The same for the labels of `next_local`.
fn least_label(cron: &Cron, start: LocalDateTime, hit: LocalDateTime, unit: i64) {
    let naive = |label: LocalDateTime| {
        let ((y, mo, d), (h, mi, s)) = (label.date(), label.time());
        NaiveDate::from_ymd_opt(y, mo.into(), d.into())
            .and_then(|date| date.and_hms_opt(h.into(), mi.into(), s.into()))
            .unwrap()
    };
    let start = naive(start);
    let gap = (naive(hit) - start).num_seconds() / unit;
    // `start` is a whole minute, so these are all the labels.
    for k in steps(gap) {
        let t = start + TimeDelta::seconds(k * unit);
        let label = LocalDateTime::new(
            t.year(),
            t.month() as u8,
            t.day() as u8,
            t.hour() as u8,
            t.minute() as u8,
            t.second() as u8,
        )
        .unwrap();
        assert!(
            !cron.matches_local(label),
            "next_local skipped {t} and returned {hit:?}"
        );
    }
}

fuzz_target!(|bytes: &[u8]| {
    let Some((&first, rest)) = bytes.split_first() else {
        return;
    };
    let Ok(text) = core::str::from_utf8(rest) else {
        return;
    };
    let dialect = match first {
        // ASCII, so a seed is text like the others.
        0x40..=0x7f => Dialect::Temporal,
        _ => DIALECTS[usize::from(first) % DIALECTS.len()],
    };
    let (occura, model) = class(dialect, text);
    assert_eq!(occura, model, "(occura, model) {dialect:?} {text:?}");
    let Ok(cron) = Cron::parse(dialect, text) else {
        return;
    };
    assert_eq!(cron.source(), text);
    assert_eq!(cron.dialect(), dialect);
    let seconds = matches!(dialect, Dialect::Quartz | Dialect::Temporal);
    let unit = if seconds { 1 } else { 60 };
    let start = LocalDateTime::new(2025, 3, 9, 1, 0, 0).unwrap();
    if let Ok(Some(label)) = cron.next_local(start, 512) {
        assert!(label > start);
        assert!(cron.matches_local(label));
        least_label(&cron, start, label, unit);
    }
    let a = Instant::from_unix(1_741_482_000).unwrap();
    match cron.compile() {
        Ok(plan) => {
            if let Ok(Next::At(hit)) = plan.next(a, 512) {
                assert!(hit > a);
                assert_eq!(plan.matches(hit, 512), Ok(true));
                least(&plan, a, hit, unit);
            }
            before(&plan, a, unit);
        }
        // Only a Temporal prefix names a zone.
        Err(e) => {
            assert_eq!(e, Error::MissingZone);
            assert!(cron.zone_name().is_some());
        }
    }
    // One hour forward and, two days later, one hour back.
    let changes = [
        Transition {
            at: Instant::from_unix(1_741_485_600).unwrap(),
            offset: 3600,
        },
        Transition {
            at: Instant::from_unix(1_741_665_600).unwrap(),
            offset: 0,
        },
    ];
    let name = cron.zone_name().unwrap_or("Fuzz/Zone");
    let Ok(zone) = Zone::new(name, "1", 0, &changes) else {
        assert!(cron.zone_name().is_some());
        return;
    };
    let policy = (first / 5 % 2 == 1).then_some(LITERAL_CLOCK);
    if let Ok(plan) = cron.compile_in(zone, policy) {
        if let Ok(Next::At(hit)) = plan.next(a, 512) {
            assert!(hit > a);
            assert_eq!(plan.matches(hit, 512), Ok(true));
            least(&plan, a, hit, unit);
        }
        // Within a day after each change, and before the first.
        for t in [1_741_482_000, 1_741_500_000, 1_741_680_000] {
            before(&plan, Instant::from_unix(t).unwrap(), unit);
        }
    }
});
