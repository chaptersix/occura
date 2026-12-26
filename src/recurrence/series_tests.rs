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
    with_ranges(plan, overrides, |_| false)
}
/// The same, where some of the overrides are ranges, by their place in the list.
fn with_ranges(plan: &Plan, overrides: &[Drawn], range: impl Fn(usize) -> bool) -> Series {
    let builder = Series::builder(plan.clone());
    let builder = overrides.iter().enumerate().fold(builder, |b, (i, item)| {
        let text = text(item);
        if range(i) {
            let key = "RECURRENCE-ID;RANGE=THISANDFUTURE:";
            b.with_override(&text.replace("RECURRENCE-ID:", key))
        } else {
            b.with_override(&text)
        }
    });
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

/// Whether the override at a place of a list is a range.
type IsRange<'a> = &'a dyn Fn(usize) -> bool;

/// The bound of "Work on a series" for ranges: one unit for each range, for each other
/// override in reach, ⌈log₂ n⌉ + 1 for the overrides by start and for the keys of each
/// interval that is searched, and there what `between` costs on the plan, a start for
/// each instance under a shift and an end. `width` is W under a shift.
fn bound(
    plan: &Plan,
    overrides: &[Drawn],
    range: IsRange,
    width: i64,
    window: Range<i64>,
    ends: bool,
) -> usize {
    let log = overrides.len().next_power_of_two().ilog2() as usize;
    let stop = window.end;
    let least = |seconds: i64| {
        let reach = if ends { seconds } else { 0 };
        window.start.min(window.start - reach + 1)
    };
    let last = |new: Option<(i64, i64)>| new.map_or(0, |new| new.1);
    let longest = overrides.iter().map(|item| last(item.1)).max().unwrap();
    // Each range and the instances of the plan before the first one.
    let ranges: Vec<_> = (0..overrides.len()).filter(|&i| range(i)).collect();
    let key = |n: usize| ranges.get(n).map_or(END, |&i| overrides[i].0);
    let mut intervals = vec![(least(600), stop.min(key(0)), false)];
    for (n, &i) in ranges.iter().enumerate() {
        if let (from, Some((start, seconds))) = overrides[i] {
            let shift = start - from;
            let width = if shift == 0 { 0 } else { width };
            let low = (least(seconds) - shift - width).max(from + 1);
            let high = (stop - shift + width).min(key(n + 1));
            intervals.push((low, high, shift != 0));
        }
    }
    intervals.retain(|&(low, high, _)| low < high);
    let reach = overrides.iter().enumerate().filter(|&(i, &(key, new))| {
        let starts = least(0) - longest..stop;
        let near = new.is_some_and(|(start, _)| starts.contains(&start));
        let within = |&(low, high, _): &(i64, i64, bool)| low <= key && key < high;
        !range(i) && (near || intervals.iter().any(within))
    });
    let mut units = ranges.len() + reach.count() + (intervals.len() + 1) * (log + 1);
    for (low, high, shifted) in intervals {
        let limits = Limits {
            items: 65_536,
            work: usize::MAX,
        };
        let (page, spent) = measure(|| plan.between(span(low.max(0), high), limits));
        units += spent + page.unwrap().items.len() * (usize::from(shifted) + usize::from(ends));
    }
    units
}

/// With 65,536 overrides: every one a range, one of 16, and three. In UTC, and in a
/// zone in a summer of -04:00, where W is an hour.
#[test]
fn a_query_with_ranges_keeps_the_bound() {
    const N: usize = 65_536;
    let half_hourly = "RRULE:FREQ=MINUTELY;INTERVAL=30";
    let plan = utc(&format!(
        "DTSTART:20240101T000000Z\nDURATION:PT10M\n{half_hourly}"
    ));
    let windows = ["20231201T000000Z", "20240410T113000Z", "20310622T160000Z"];
    keeps_the_bound::<N>(&plan, "20240101T000000Z", 3600, 0, windows);
    let change = |at: &str, offset| super::super::Transition {
        at: at.parse().unwrap(),
        offset: offset * 3600,
    };
    let changes = [
        change("20240310T070000Z", -4),
        change("20241103T060000Z", -5),
    ];
    let zone = Zone::new("Z", "v", -5 * 3600, &changes).unwrap();
    let text = "DTSTART;TZID=Z:20240601T000000\nDURATION:PT10M\nRRULE:FREQ=MINUTELY;BYSECOND=0,30";
    let schedule = Schedule::parse(text).unwrap();
    let plan = schedule.compile_in(zone, REJECT).unwrap();
    let windows = ["20240601T040000Z", "20240612T113000Z", "20240713T080010Z"];
    keeps_the_bound::<N>(&plan, "20240601T040000Z", 60, 3600, windows);
}

/// A query that goes on behind a rejected label costs no more than under Skip, which
/// has no such label. Instances of November move to the days around March 10.
#[test]
fn a_search_behind_a_rejected_label_costs_no_more_than_under_skip() {
    let change = |at: &str, offset| super::super::Transition {
        at: at.parse().unwrap(),
        offset: offset * 3600,
    };
    let changes = [
        change("20240310T070000Z", -4),
        change("20241103T060000Z", -5),
    ];
    let zone = Zone::new("Z", "v", -5 * 3600, &changes).unwrap();
    let text = "DTSTART;TZID=Z:20240309T003000\nDURATION:PT10M\n\
                RRULE:FREQ=DAILY;BYHOUR=0,1,2;BYMINUTE=30";
    let schedule = Schedule::parse(text).unwrap();
    let skip = Policy {
        gap: Gap::Skip,
        overlap: Overlap::Skip,
        ..REJECT
    };
    let range = [(at("20241102T063000Z"), Some((at("20240309T061500Z"), 60)))];
    let [reject, skip] = [REJECT, skip].map(|policy| {
        let plan = schedule.compile_in(zone.clone(), policy).unwrap();
        with_ranges(&plan, &range, |_| true)
    });
    let mut kinds = [0; 2];
    for hour in 0..48 {
        let a = at("20240309T060000Z") + hour * 3600;
        for items in [1, 2, 9] {
            let query = |series: &Series, work| {
                let limits = Limits { items, work };
                measure(|| series.overlapping(span(a, a + 64_800), limits))
            };
            let (page, most) = query(&skip, usize::MAX);
            assert!(page.is_ok());
            let (answer, spent) = query(&reject, usize::MAX);
            assert!(spent <= most, "{hour} {items}: {spent}, not {most}");
            kinds[0] += usize::from(answer == Err(Error::MissingTime));
            kinds[1] += usize::from(answer == Err(Error::RepeatedTime));
            // A smaller budget gives no other fault.
            for work in 0..spent {
                assert_eq!(query(&reject, work).0, Err(Error::BudgetExceeded));
            }
            assert_eq!(query(&reject, spent).0, answer);
        }
    }
    assert!(kinds.iter().all(|&n| n > 9), "{kinds:?}");
}

fn keeps_the_bound<const N: usize>(
    plan: &Plan,
    first: &str,
    step: i64,
    width: i64,
    windows: [&str; 3],
) {
    let first = at(first);
    // As in `a_query_reads_only_the_overrides_in_reach`, for 16 keys each.
    let overrides: Vec<Drawn> = (0..N as i64)
        .map(|i| {
            let key = first + i * step;
            let new = match i / 16 % 4 {
                0 => None,
                1 => Some((key + 60, 300)),
                2 => Some((key + 2400 * step, 0)),
                _ => Some((first + i / 32 * 32 * step + 7, step)),
            };
            (key, new)
        })
        .collect();
    let kinds: [(&str, usize, IsRange); 3] = [
        ("all", N, &|_| true),
        ("some", N / 16, &|i| i % 16 == 3),
        ("three", 3, &|i| [20, 40_000, 50_000].contains(&i)),
    ];
    for (name, ranges, range) in kinds {
        let series = with_ranges(plan, &overrides, range);
        for from in windows {
            for length in [1, 2 * step, 200 * step] {
                let a = at(from);
                let window = span(a, a + length);
                let limits = |work| Limits { items: 9_999, work };
                let case = format!("{name} {from} {length}");
                let check = |ends, query: &dyn Fn(usize) -> bool| {
                    let bound = bound(plan, &overrides, range, width, a..a + length, ends);
                    let (ok, spent) = measure(|| query(usize::MAX));
                    assert!(ok, "{case}");
                    assert!(spent <= bound, "{case}: {spent}, not {bound}");
                    // Every range is examined.
                    assert!(spent >= ranges, "{case}: {spent}");
                    for work in [0, ranges - 1, spent / 2, spent - 1, spent, bound] {
                        let (ok, effort) = measure(|| query(work));
                        assert!(effort <= work, "{case}: {effort} for {work}");
                        assert_eq!(ok, work >= spent, "{case}: {work} of {spent}");
                    }
                };
                check(true, &|w| {
                    series.overlapping(window.clone(), limits(w)).is_ok()
                });
                check(false, &|w| {
                    series.between(window.clone(), limits(w)).is_ok()
                });
                if length == 1 {
                    check(false, &|w| series.matches(Instant(a), w).is_ok());
                }
            }
        }
    }
}

/// A plan whose labels cannot fail is not searched under a range that only gives later
/// starts. So `next` does not pay for all the ranges behind its answer.
#[test]
fn next_searches_no_range_behind_its_answer() {
    const N: i64 = 65_536;
    let plan = utc("DTSTART:20240101T000000Z\nRRULE:FREQ=MINUTELY;INTERVAL=30");
    let first = at("20240101T000000Z");
    let key = |i| first + i * 3600;
    let overrides: Vec<Drawn> = (0..N).map(|i| (key(i), Some((key(i) + 60, 0)))).collect();
    let series = with_ranges(&plan, &overrides, |_| true);
    for i in [0, 9, 40_000] {
        // From 00:01 on, the item of the key itself, and then the instance 00:30.
        for (from, expected) in [(0, 60), (61, 1860)] {
            let from = Instant(key(i) + from);
            let (next, spent) = measure(|| series.next_at_or_after(from, usize::MAX));
            assert_eq!(next, Ok(Next::At(Instant(key(i) + expected))));
            // The ranges, and a few units for one instance of the plan.
            assert!(spent <= N as usize + 4, "{spent}");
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
                let kinds = [None, Some(3), Some(1)]
                    .map(|n| with_ranges(&plan, &overrides, |i| n.is_some_and(|n| i % n == 0)));
                let cursors = ["20240105T073000Z", "20240309T000000Z", "20240310T070000Z"];
                for (series, cursor) in kinds.iter().flat_map(|s| cursors.map(|c| (s, c))) {
                    let t = Instant(at(cursor));
                    let window = span(t.0, t.0 + 4 * DAY);
                    let case = format!("{text} {policy:?} at {cursor}");
                    promises(&case, |w| series.next(t, w));
                    promises(&case, |w| series.matches(t, w));
                    promises(&case, |w| Occurrences::first_in(series, window.clone(), w));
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
                        Occurrences::spans(series, times.clone(), None, w)
                    });
                }
                promises(&text, |w| kinds[0].unmatched(w));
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
