//! What the overlap query costs and when it fails, against queries for starts
//! over the same instants. tests/spans.rs has the tests of its answers.
use super::super::{
    cron::{Cron, Dialect},
    query::effort::measure,
    Gap, Length, Limits, Overlap as Fold, Plan, Policy, Schedule, Transition, Zone, LITERAL_CLOCK,
    PRE_TRANSITION,
};
use super::*;
use alloc::{format, vec};

const NAME: &str = "America/New_York";
const HOUR: i64 = 3600;

fn at(text: &str) -> i64 {
    text.parse::<Instant>().unwrap().0
}
pub(in crate::recurrence) fn zones() -> Vec<Zone> {
    let change = |t, offset| Transition {
        at: Instant(at(t)),
        offset,
    };
    let changes = [
        change("20240310T070000Z", -4 * 3600),
        change("20241103T060000Z", -5 * 3600),
    ];
    vec![
        Zone::new(NAME, "hand", -5 * 3600, &changes).unwrap(),
        #[cfg(feature = "iana")]
        super::super::IanaZone::load(NAME).unwrap().as_zone(),
    ]
}
pub(in crate::recurrence) const REJECT: Policy = Policy {
    gap: Gap::Error,
    overlap: Fold::Error,
    ..PRE_TRANSITION
};
const SKIP: Policy = Policy {
    gap: Gap::Skip,
    overlap: Fold::Skip,
    ..PRE_TRANSITION
};
const RULES: [&str; 10] = [
    "FREQ=MINUTELY;INTERVAL=10",
    "FREQ=MINUTELY;INTERVAL=70",
    "FREQ=HOURLY",
    "FREQ=HOURLY;BYMINUTE=30,45",
    "FREQ=DAILY",
    "FREQ=DAILY;BYHOUR=0,1,2,3;BYMINUTE=0,30,45",
    "FREQ=DAILY;BYHOUR=2,3;BYMINUTE=10,50;BYSETPOS=2,3",
    "FREQ=WEEKLY;BYDAY=SU;BYHOUR=1,2;BYMINUTE=30",
    "FREQ=MONTHLY;BYMONTHDAY=3,9,10,11",
    "",
];
const WINDOWS: [(&str, i64); 7] = [
    ("20240310T053000Z", 6 * HOUR),
    ("20240311T053000Z", 30 * HOUR),
    ("20240311T080000Z", 1),
    ("20241103T044500Z", 4 * HOUR),
    ("20241104T053000Z", 3 * HOUR),
    // The second pass of the repeated hour has ended a day later.
    ("20241104T065500Z", HOUR),
    ("20241106T000000Z", 50 * HOUR),
];

/// The first test of a start that the answer needs: its number among the
/// starts from the lower bound on, and the answer.
struct Expected {
    tested: Vec<i64>,
    items: Vec<(i64, i64)>,
    more: bool,
}
/// From the contract: test every start, given in order, by its end.
fn expected(all: &[i64], end: impl Fn(i64) -> i64, a: i64, items: usize) -> Expected {
    let mut out = Expected {
        tested: vec![],
        items: vec![],
        more: false,
    };
    for &s in all {
        out.tested.push(s);
        let e = end(s);
        if e > a || s >= a {
            if out.items.len() == items {
                out.more = true;
                break;
            }
            out.items.push((s, e));
        }
    }
    out
}
fn answer(page: &Spans) -> (Vec<(i64, i64)>, bool) {
    let items = page.items().iter().map(|o| (o.start().0, o.end().0));
    (items.collect(), page.more().is_some())
}

/// Every case: a plan with its length, the greatest N + V of that and its
/// periods, a window and a page size.
pub(in crate::recurrence) fn cases(
    policy: Policy,
    mut check: impl FnMut(&str, &Plan, i64, Range<i64>, usize),
) {
    for zone in zones() {
        for rule in RULES {
            for start in ["20240301T024500", "20240301T003000"] {
                let rule = if rule.is_empty() {
                    ""
                } else {
                    &format!("\nRRULE:{rule}")
                };
                let dates = format!(
                    "DTSTART;TZID={NAME}:{start}{rule}\n\
                     RDATE;TZID={NAME}:20240309T123456,20240311T010000,20240311T040000,20241103T030000"
                );
                // The longest is excluded, and still counts. Two are at one start,
                // one of them in UTC.
                let periods = format!(
                    "{dates}\nRDATE;TZID={NAME};VALUE=PERIOD:20240301T120000/P3D,\
                     20240311T010000/PT30M,20241102T120000/20241104T030000\n\
                     RDATE;VALUE=PERIOD:20240311T050000Z/P1DT5M\n\
                     EXDATE:20240301T170000Z"
                );
                for (text, longest) in [(dates, 0), (periods, 73 * HOUR)] {
                    let Ok(schedule) = Schedule::parse(&text) else {
                        continue;
                    };
                    let plan = schedule.compile_in(zone.clone(), policy).unwrap();
                    for (length, reach) in [
                        (Length::exact(0), 0),
                        (Length::exact(5 * 3600), 5 * HOUR),
                        (Length::nominal(1, 0), 25 * HOUR),
                        (Length::nominal(1, 3600), 26 * HOUR),
                    ] {
                        let plan = match length.seconds() + length.days() {
                            0 => plan.clone(),
                            _ => plan.clone().lasting(length).unwrap(),
                        };
                        for (a, width) in WINDOWS {
                            let a = at(a);
                            for items in [1, 2, 7] {
                                let case = format!("{text} {length:?} {a} {items}");
                                check(&case, &plan, reach.max(longest), a..a + width, items);
                            }
                        }
                    }
                }
            }
        }
    }
}
fn starts(plan: &Plan, window: Range<i64>, work: usize) -> Result<Vec<i64>, Error> {
    let limits = Limits {
        items: 65_536,
        work,
    };
    let page = plan.between(Instant(window.start)..Instant(window.end), limits)?;
    assert_eq!(page.more, None);
    Ok(page.items.iter().map(|t| t.0).collect())
}
fn query(plan: &Plan, window: &Range<i64>, items: usize, work: usize) -> Result<Spans, Error> {
    let window = Instant(window.start)..Instant(window.end);
    plan.overlapping(window, Limits { items, work })
}

/// The least work with which a query answers.
fn least_budget(answers: impl Fn(usize) -> bool) -> usize {
    let (mut low, mut high) = (0, 1 << 14);
    while low < high {
        let work = (low + high) / 2;
        if answers(work) {
            high = work;
        } else {
            low = work + 1;
        }
    }
    low
}

/// The bound in "Search and work": what a query for starts costs to reach the
/// last start tested, and one unit for each end. Also the two promises.
fn costs(policy: Policy) {
    let mut n = 0;
    cases(policy, |case, plan, reach, window, items| {
        let least = window.start.min(window.start - reach + 1);
        let all = starts(plan, least..window.end, usize::MAX).unwrap();
        let end = |s| plan.end_of(Instant(s), usize::MAX).unwrap().unwrap().0;
        let expected = expected(&all, end, window.start, items);
        let (page, spent) = measure(|| query(plan, &window, items, usize::MAX));
        let page = page.unwrap();
        assert_eq!(answer(&page), (expected.items, expected.more), "{case}");

        // As many starts as a page, whose lookahead is the last one tested.
        let paged = |work| {
            let items = expected.tested.len() - usize::from(expected.more);
            let items = items.max(1);
            let limits = Limits { items, work };
            plan.between(Instant(least)..Instant(window.end), limits)
                .is_ok()
        };
        let paged = least_budget(paged);
        let bound = paged + expected.tested.len();
        assert!(spent <= bound, "{spent} units, not {bound}: {case}");

        for work in (0..4).chain(spent.saturating_sub(2)..spent + 2) {
            let (got, effort) = measure(|| query(plan, &window, items, work));
            assert!(effort <= work, "{effort} units for {work}: {case}");
            if work < spent {
                assert_eq!(got, Err(Error::BudgetExceeded), "{case}");
            } else {
                assert_eq!(got.as_ref(), Ok(&page), "{case}");
            }
        }
        n += 1;
    });
    assert!(n > 1_000, "{n}");
}
#[test]
fn a_page_costs_no_more_than_its_starts_and_ends() {
    costs(PRE_TRANSITION);
}
#[test]
fn a_page_with_both_passes_costs_no_more() {
    costs(LITERAL_CLOCK);
}
#[test]
fn a_page_in_elapsed_time_costs_no_more() {
    // It refuses BY parts finer than the frequency, so not every rule.
    let zone = zones().pop().unwrap();
    let text = format!("DTSTART;TZID={NAME}:20240301T003000\nRRULE:FREQ=MINUTELY;INTERVAL=70");
    let plan = Schedule::parse(&text).unwrap();
    let plan = plan.compile_in(zone, PRE_TRANSITION.elapsed()).unwrap();
    let plan = plan.lasting(Length::nominal(1, 0)).unwrap();
    for (a, width) in WINDOWS {
        let window = at(a)..at(a) + width;
        let (page, spent) = measure(|| query(&plan, &window, 3, usize::MAX));
        let page = page.unwrap();
        let least = window.start - 25 * HOUR + 1;
        let last = page.items().last().map_or(window.end, |o| o.start().0 + 1);
        let tested = starts(&plan, least..last, usize::MAX).unwrap().len();
        // The lookahead costs a step and an end.
        assert!(spent <= 2 * (tested + 1), "{spent} for {tested}: {a}");
        let short = query(&plan, &window, 3, spent - 1);
        assert_eq!(short, Err(Error::BudgetExceeded));
    }
}

/// An error policy fails the query exactly when it fails a query for starts
/// from the lower bound up to the last start tested. Under a skipping policy
/// the same plan has the same starts and never fails.
#[test]
fn a_rejected_label_fails_as_in_a_query_for_starts() {
    let mut skipping = vec![];
    cases(SKIP, |_, plan, _, _, _| skipping.push(plan.clone()));
    let (mut n, mut failed) = (0, 0);
    let mut i = 0;
    cases(REJECT, |case, plan, reach, window, items| {
        let least = window.start.min(window.start - reach + 1);
        let skipping = &skipping[i];
        i += 1;
        let all = starts(skipping, least..window.end, usize::MAX).unwrap();
        let end = |s| skipping.end_of(Instant(s), usize::MAX).unwrap().unwrap().0;
        let expected = expected(&all, end, window.start, items);
        let last = match expected.tested.last() {
            Some(&t) if expected.more => t,
            _ => window.end,
        };
        let got = query(plan, &window, items, usize::MAX);
        match starts(plan, least..last, usize::MAX) {
            Ok(_) => assert_eq!(
                got.as_ref().map(answer),
                Ok((expected.items, expected.more)),
                "{case}"
            ),
            Err(error) => {
                failed += 1;
                assert_eq!(got, Err(error), "{case}");
            }
        }
        n += 1;
    });
    assert!(
        n > 1_000 && failed > 100 && n - failed > 100,
        "{failed} of {n}"
    );
}

/// The same bound for a cron plan in its own unit.
#[test]
fn a_cron_page_costs_no_more_than_its_starts_and_ends() {
    for zone in zones() {
        for text in [
            "*/20 * * * *",
            "0,30 1-3 * * *",
            "30 2 3,10,11 * *",
            "15 12 * * sun",
        ] {
            let cron = Cron::parse(Dialect::Kubernetes, text).unwrap();
            let plan = cron.compile_in(zone.clone(), Some(PRE_TRANSITION)).unwrap();
            let plan = plan.lasting(Length::nominal(1, 0)).unwrap();
            for (a, width) in WINDOWS {
                for items in [1, 3] {
                    let (a, stop) = (at(a), at(a) + width);
                    let least = a - 25 * HOUR + 1;
                    let page = |to, limits| plan.between(Instant(least)..Instant(to), limits);
                    let limits = |items, work| Limits { items, work };
                    let all = page(stop, limits(9_999, 100_000)).unwrap().items;
                    let all: Vec<_> = all.iter().map(|t| t.0).collect();
                    let end = |s| plan.end_of(Instant(s), 100_000).unwrap().unwrap().0;
                    let expected = expected(&all, end, a, items);
                    let last = match expected.tested.last() {
                        Some(&t) if expected.more => t + 1,
                        _ => stop,
                    };
                    let window = Instant(a)..Instant(stop);
                    let spans = |work| plan.overlapping(window.clone(), limits(items, work));
                    let got = spans(100_000).unwrap();
                    assert_eq!(answer(&got), (expected.items, expected.more), "{text}");
                    let spent = least_budget(|work| spans(work).is_ok());
                    let search = least_budget(|work| page(last, limits(9_999, work)).is_ok());
                    let bound = search + expected.tested.len();
                    assert!(
                        spent <= bound,
                        "{spent} units, not {bound}: {text} {a} {items}"
                    );
                }
            }
        }
    }
}

/// V is exact, since it decides which rejected labels fail a query.
#[test]
fn the_width_of_a_table_counts_supported_instants() {
    let change = |t, offset| Transition {
        at: Instant(t),
        offset,
    };
    let width = |initial, changes: &[Transition]| {
        let zone = Zone::new("Test", "1", initial, changes).unwrap();
        zone.offset_width()
    };
    assert_eq!(width(7200, &[]), 0);
    assert_eq!(
        width(7200, &[change(1, -3600), change(9_999_999, 0)]),
        10_800
    );
    // Nothing is before the first supported second.
    assert_eq!(width(7200, &[change(0, -3600), change(9_999_999, 0)]), 3600);
    assert_eq!(width(-7200, &[change(END - 1, 3600)]), 10_800);
}
#[cfg(feature = "iana")]
#[test]
fn the_offsets_of_a_bundled_zone_cover_every_change() {
    use super::super::IanaZone;
    let width = |name| IanaZone::load(name).unwrap().as_zone().offset_width();
    assert_eq!(width("America/New_York"), HOUR);
    // From -11:30 to +14:00, as docs/engine.md states.
    assert_eq!(width("Pacific/Apia"), 25 * HOUR + HOUR / 2);
    assert_eq!(width("Etc/UTC"), 0);
    let mut n = 0;
    for name in jiff_tzdb::available() {
        let zone = IanaZone::load(name).unwrap().as_zone();
        // The offset every four days until 2110, and now and then in all years.
        let (mut min, mut max) = (i64::MAX, i64::MIN);
        let from = at("18000101T000000Z");
        let near = (from..at("21100101T000000Z")).step_by(4 * 86_400);
        let far = (0..END).step_by(997 * 86_400);
        for t in near.chain(far) {
            let offset = zone.reading(t).unwrap() - t;
            (min, max) = (min.min(offset), max.max(offset));
        }
        // The scans are bounded by these, and the width follows from them.
        // Each bound is kept to four seconds, rounded outward.
        let (low, high) = zone.envelope();
        assert!((0..4).contains(&(min - low)), "{name}: {low} {min}");
        assert!((0..4).contains(&(high - max)), "{name}: {high} {max}");
        assert_eq!(zone.offset_width(), high - low, "{name}");
        n += 1;
    }
    assert!(n > 500, "{n}");
}

/// Every second is a start, and a period of four hours is days before the window.
/// V is zero in UTC, and 14,399 starts are rejected all the same. They cost what
/// the contract says.
#[test]
fn a_long_period_rejects_many_starts_within_work() {
    let text = "DTSTART:20240301T000000Z\nRRULE:FREQ=SECONDLY\n\
                RDATE;VALUE=PERIOD:20240302T000000Z/PT4H";
    let plan = Schedule::parse(text).unwrap().compile().unwrap();
    let window = at("20240311T080000Z")..at("20240311T080001Z");
    let (page, spent) = measure(|| query(&plan, &window, 9, usize::MAX));
    let page = page.unwrap();
    assert_eq!(answer(&page), (vec![(window.start, window.start)], false));
    // The rejected ones and the one in the window, each with its end.
    assert!(spent <= 2 * 14_400, "{spent}");
    assert!(spent >= 14_400, "{spent}");
    assert_eq!(query(&plan, &window, 9, spent), Ok(page));
    let short = query(&plan, &window, 9, spent - 1);
    assert_eq!(short, Err(Error::BudgetExceeded));
}
