//! What the queries on a series cost, against the plan of the same series and
//! the bound of "Work on a series" in docs/engine.md. tests/series.rs has the
//! tests of their answers.
use super::super::{
    query::{
        effort::measure,
        work_tests::{promises, schedules, CURSORS, ERROR_AT_GAP},
    },
    spans::tests::{cases, zones, REJECT},
    Schedule, LITERAL_CLOCK, PRE_TRANSITION,
};
use super::*;
use alloc::{format, string::ToString, vec};
use core::fmt::Debug;

const DAY: i64 = 86_400;

fn at(text: &str) -> i64 {
    text.parse::<Instant>().unwrap().0
}
fn span(from: i64, to: i64) -> Range<Instant> {
    Instant(from)..Instant(to)
}
fn plain(plan: &Plan) -> Series {
    Series::builder(plan.clone()).build().unwrap()
}
fn utc(text: &str) -> Plan {
    Schedule::parse(text).unwrap().compile().unwrap()
}

/// The two queries give one answer for the same units, with an ample budget and
/// around the least one.
fn same<T: PartialEq + Debug>(
    case: &str,
    plan: impl Fn(usize) -> Result<T, Error>,
    series: impl Fn(usize) -> Result<T, Error>,
) {
    let full = measure(|| plan(usize::MAX));
    assert_eq!(measure(|| series(usize::MAX)), full, "{case}");
    for work in [0, 1, full.1.saturating_sub(1), full.1] {
        assert_eq!(series(work), plan(work), "{case}: work={work}");
    }
}

/// Every query for starts of the tests of a plan's work.
#[test]
fn a_series_without_overrides_costs_what_its_plan_costs() {
    let mut plans = vec![];
    for (source, schedule) in schedules("", "Z") {
        plans.push((source, schedule.compile().unwrap()));
    }
    for zone in zones() {
        for policy in [PRE_TRANSITION, LITERAL_CLOCK, ERROR_AT_GAP, REJECT] {
            for (source, schedule) in schedules(&format!(";TZID={}", zone.name()), "") {
                if let Ok(plan) = schedule.compile_in(zone.clone(), policy) {
                    plans.push((source, plan));
                }
            }
        }
    }
    assert!(plans.len() > 500, "{}", plans.len());
    // A series without overrides asks its plan, whatever the rule. So take the first
    // plan of each rule, with explicit dates and without, and every seventh.
    let mut seen = BTreeSet::new();
    let mut n = 0;
    plans.retain(|(source, _)| {
        let rule = source.lines().find(|line| line.starts_with("RRULE"));
        n += 1;
        seen.insert((rule.map(ToString::to_string), source.contains("RDATE"))) || n % 7 == 0
    });
    for (case, plan) in plans {
        let series = plain(&plan);
        assert_eq!(series.snapshot(), plan.snapshot());
        for cursor in CURSORS {
            let t = Instant(at(cursor));
            let window = span(t.0, t.0 + 9 * DAY);
            let last = Instant(t.0 + DAY);
            let case = format!("{case} at {cursor}");
            same(&case, |w| plan.next(t, w), |w| series.next(t, w));
            same(
                &case,
                |w| plan.next_at_or_after(t, w),
                |w| series.next_at_or_after(t, w),
            );
            same(&case, |w| plan.matches(t, w), |w| series.matches(t, w));
            same(
                &case,
                |w| Occurrences::first_in(&plan, window.clone(), w),
                |w| Occurrences::first_in(&series, window.clone(), w),
            );
            for items in [1, 3] {
                let limits = |work| Limits { work, items };
                same(
                    &case,
                    |w| plan.between(window.clone(), limits(w)),
                    |w| series.between(window.clone(), limits(w)),
                );
                same(
                    &case,
                    |w| plan.resume(window.clone(), last, limits(w)),
                    |w| series.resume(window.clone(), last, limits(w)),
                );
            }
        }
    }
}

/// The same for the overlap query, on its own tests.
#[test]
fn an_overlap_query_without_overrides_costs_what_that_of_the_plan_costs() {
    for policy in [PRE_TRANSITION, REJECT] {
        let mut n = 0;
        cases(policy, |case, plan, _, window, items| {
            n += 1;
            // Every seventh, so that each rule and window is among them.
            if n % 7 != 0 {
                return;
            }
            let series = plain(plan);
            let limits = |work| Limits { work, items };
            let last = (Instant(window.start), Instant(window.start));
            let window = span(window.start, window.end);
            same(
                case,
                |w| plan.overlapping(window.clone(), limits(w)),
                |w| series.overlapping(window.clone(), limits(w)),
            );
            same(
                case,
                |w| plan.resume_overlapping(window.clone(), last, limits(w)),
                |w| series.resume_overlapping(window.clone(), last, limits(w)),
            );
            let times = window.start.into()..window.end.into();
            same(
                case,
                |w| Occurrences::spans(plan, times.clone(), None, w),
                |w| Occurrences::spans(&series, times.clone(), None, w),
            );
        });
        assert!(n > 1_000, "{n}");
    }
}

/// An override of a test: its key, its start, its seconds, if not cancelled.
type Drawn = (i64, Option<(i64, i64)>);
fn text(&(key, new): &Drawn) -> String {
    let key = Instant(key);
    match new {
        None => format!("RECURRENCE-ID:{key}\nSTATUS:CANCELLED"),
        Some((start, 0)) => format!("RECURRENCE-ID:{key}\nDTSTART:{}", Instant(start)),
        Some((start, seconds)) => {
            let start = Instant(start);
            format!("RECURRENCE-ID:{key}\nDTSTART:{start}\nDURATION:PT{seconds}S")
        }
    }
}
fn with(plan: &Plan, overrides: &[Drawn]) -> Series {
    let builder = Series::builder(plan.clone());
    let builder = overrides
        .iter()
        .fold(builder, |b, item| b.with_override(&text(item)));
    // Building spends no work on the rule.
    let (series, spent) = measure(|| builder.build().unwrap());
    assert_eq!(spent, 0);
    series
}

/// "With n overrides, k of them in reach, a query examines at most
/// k + 2 ⌈log₂ n⌉ + 2." With the most overrides that a series can have, for
/// every query.
#[test]
fn a_query_reads_only_the_overrides_in_reach() {
    const N: i64 = 65_536;
    let log = 16;
    let first = at("20240101T000000Z");
    let plan = utc("DTSTART:20240101T000000Z\nDURATION:PT10M\nRRULE:FREQ=MINUTELY;INTERVAL=30");
    // Every second instance. Of each four, one is cancelled, one moved by a
    // minute, one by 100 days and one to a time shared by eight.
    let overrides: Vec<Drawn> = (0..N)
        .map(|i| {
            let key = first + i * 3600;
            let new = match i % 4 {
                0 => None,
                1 => Some((key + 60, 300)),
                2 => Some((key + 100 * DAY, 0)),
                _ => Some((first + i / 32 * 32 * 3600 + 7, 3600)),
            };
            (key, new)
        })
        .collect();
    let series = with(&plan, &overrides);
    let longest = 3600;
    let check =
        |case: &str, least: i64, stop: i64, master: usize, query: &dyn Fn(usize) -> bool| {
            let (ok, spent) = measure(|| query(usize::MAX));
            assert!(ok, "{case}");
            // By the start of an override, or by its key.
            let reach = |&&(key, new): &&Drawn| {
                let starts = least.min(stop)..stop;
                starts.contains(&key)
                    || new.is_some_and(|(start, _)| (least - longest..stop).contains(&start))
            };
            let k = overrides.iter().filter(reach).count();
            let bound = master + k + 2 * log + 2;
            assert!(spent <= bound, "{case}: {spent}, not {bound} with {k}");
            assert!(query(bound), "{case}");
            for work in [0, 1, spent / 2, spent - 1, spent] {
                let (ok, effort) = measure(|| query(work));
                assert!(effort <= work, "{case}: {effort} for {work}");
                assert_eq!(ok, work >= spent, "{case}: {work} of {spent}");
            }
        };
    for from in [
        "20231201T000000Z",
        "20240101T000000Z",
        "20240410T113000Z",
        "20270302T004500Z",
        "20310622T160000Z",
        "20310901T000000Z",
        "20311001T000000Z",
    ] {
        for width in [1, 1800, 7200, DAY, 40 * DAY] {
            let a = at(from);
            let b = a + width;
            let window = span(a, b);
            let limits = |work| Limits { items: 9_999, work };
            let case = format!("{from} {width}");
            // The whole window, so that the plan searches the same interval.
            let cost = measure(|| plan.overlapping(window.clone(), limits(usize::MAX))).1;
            check(&format!("overlap {case}"), a - 600 + 1, b, cost, &|w| {
                series.overlapping(window.clone(), limits(w)).is_ok()
            });
            let cost = measure(|| plan.between(window.clone(), limits(usize::MAX))).1;
            check(&format!("starts {case}"), a, b, cost, &|w| {
                series.between(window.clone(), limits(w)).is_ok()
            });
            if width == 1 {
                let cost = measure(|| plan.matches(Instant(a), usize::MAX)).1;
                check(&format!("matches {case}"), a, b, cost, &|w| {
                    series.matches(Instant(a), w).is_ok()
                });
                // Up to the next instance that no key removes, 30 minutes on
                // at the latest, or after two steps.
                let b = a + 3600;
                let found = |w| series.next_at_or_after(Instant(a), w).is_ok();
                check(&format!("next {case}"), a, b, 3, &found);
            }
        }
    }
}

/// Both promises about `work`, for overrides and keys of every kind.
#[test]
fn queries_with_overrides_keep_both_promises() {
    let plans = [
        "FREQ=DAILY",
        "FREQ=DAILY;COUNT=40",
        "FREQ=HOURLY;INTERVAL=5;BYMINUTE=0,30",
        "FREQ=WEEKLY;BYDAY=MO,TU",
    ];
    let first = at("20240101T090000Z");
    for zone in zones() {
        for policy in [PRE_TRANSITION, REJECT] {
            for rule in plans {
                let text = format!(
                    "DTSTART;TZID={}:20240101T023000\nRRULE:{rule}\nRDATE;TZID={}:20240309T120000",
                    zone.name(),
                    zone.name()
                );
                let schedule = Schedule::parse(&text).unwrap();
                let plan = schedule.compile_in(zone.clone(), policy).unwrap();
                let starts = plan.between(
                    span(first, first + 60 * DAY),
                    Limits {
                        items: 9_999,
                        work: 1_000_000,
                    },
                );
                let mut overrides: Vec<Drawn> = vec![];
                for (i, t) in starts.unwrap().items.iter().enumerate() {
                    match i % 5 {
                        0 => overrides.push((t.0, None)),
                        1 => overrides.push((t.0, Some((t.0 + 9 * DAY, 90_000)))),
                        2 => overrides.push((t.0 + 1, Some((t.0, 0)))),
                        _ => (),
                    }
                }
                let series = with(&plan, &overrides);
                for cursor in ["20240105T073000Z", "20240309T000000Z", "20240310T070000Z"] {
                    let t = Instant(at(cursor));
                    let window = span(t.0, t.0 + 4 * DAY);
                    let case = format!("{text} {policy:?} at {cursor}");
                    promises(&case, |w| series.next(t, w));
                    promises(&case, |w| series.matches(t, w));
                    promises(&case, |w| Occurrences::first_in(&series, window.clone(), w));
                    for items in [1, 3, 50] {
                        let limits = |work| Limits { work, items };
                        promises(&case, |w| series.between(window.clone(), limits(w)));
                        promises(&case, |w| series.overlapping(window.clone(), limits(w)));
                        let last = Instant(t.0 + DAY);
                        promises(&case, |w| series.resume(window.clone(), last, limits(w)));
                        let last = (last, Instant(0));
                        promises(&case, |w| {
                            series.resume_overlapping(window.clone(), last, limits(w))
                        });
                    }
                    let times = window.start.into()..window.end.into();
                    promises(&case, |w| {
                        Occurrences::spans(&series, times.clone(), None, w)
                    });
                }
                promises(&text, |w| series.unmatched(w));
            }
        }
    }
}

/// One unit for each key and what `matches` costs there.
#[test]
fn unmatched_costs_a_unit_and_a_match_for_each_key() {
    let plan = utc("DTSTART:20240101T090000Z\nRRULE:FREQ=DAILY;BYDAY=MO,TU,WE;COUNT=90");
    let first = at("20240101T090000Z");
    let overrides: Vec<Drawn> = (0..50).map(|i| (first + i * DAY, None)).collect();
    let series = with(&plan, &overrides);
    let (keys, spent) = measure(|| series.unmatched(usize::MAX));
    // January 1 is a Monday, so three of each seven are instances.
    assert_eq!(keys.unwrap().len(), 50 - 22);
    let mut cost = 0;
    for &(key, _) in &overrides {
        cost += 1 + measure(|| plan.matches(Instant(key), usize::MAX)).1;
    }
    assert_eq!(spent, cost);
    promises("unmatched", |w| series.unmatched(w));
}
