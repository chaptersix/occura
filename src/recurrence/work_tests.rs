//! The two promises about `work` in docs/engine.md: a query never does more
//! than `work` units, and an outcome other than `BudgetExceeded` stays the
//! same under every larger budget. [`effort`] counts units where the search
//! performs them, so a missing or misplaced charge fails the first check.
use super::{effort::measure, *};
use crate::recurrence::{Plan, LITERAL_CLOCK, PRE_TRANSITION};
use alloc::{format, string::String, vec};
use core::fmt::Debug;

/// Check both promises. Return the units used by an unlimited query.
pub(in crate::recurrence) fn promises<T: PartialEq + Debug>(
    case: &str,
    query: impl Fn(usize) -> Result<T, Error>,
) -> usize {
    let (full, spent) = measure(|| query(usize::MAX));
    assert_ne!(full, Err(Error::BudgetExceeded), "{case}");
    let mut budgets: Vec<_> = (0..=12)
        .chain(spent.saturating_sub(3)..=spent + 3)
        .chain([2 * spent + 7, usize::MAX])
        .collect();
    budgets.sort_unstable();
    let mut answered = false;
    for work in budgets {
        let (got, effort) = measure(|| query(work));
        assert!(effort <= work, "{case}: {effort} units for work={work}");
        if got == Err(Error::BudgetExceeded) {
            assert!(!answered, "{case}: lost at work={work}");
        } else {
            assert_eq!(got, full, "{case}: work={work}");
            answered = true;
        }
    }
    assert!(answered, "{case}");
    spent
}

fn at(text: &str) -> i64 {
    text.parse::<Instant>().unwrap().0
}

/// Every query form, each through its own entry point.
fn queries(case: &str, plan: &Plan, lo: i64) {
    let window = Instant(lo)..Instant(lo + 9 * DAY);
    promises(&format!("next {case}"), |w| plan.next(Instant(lo), w));
    promises(&format!("matches {case}"), |w| plan.matches(Instant(lo), w));
    promises(&format!("first {case}"), |w| {
        plan.first_in_window(window.clone(), w)
    });
    for items in [1, 3] {
        promises(&format!("between {items} {case}"), |work| {
            plan.between(window.clone(), Limits { work, items })
        });
        let last = Instant(lo + DAY);
        promises(&format!("resume {items} {case}"), |work| {
            plan.resume(window.clone(), last, Limits { work, items })
        });
        let pages = |work| {
            let limits = Limits { work, items };
            let mut page = plan.first_page(window.clone(), limits)?;
            if let Some(cursor) = &page.more {
                page = plan.next_page(window.clone(), cursor, limits)?;
            }
            Ok(page)
        };
        // Two calls, so only the second promise applies to the pair.
        let full = pages(usize::MAX);
        for work in [0, 1, 2, 5, 13, 34, 1000] {
            let got = pages(work);
            assert!(
                got == full || got == Err(Error::BudgetExceeded),
                "{case}: work={work}"
            );
        }
        if let Ok(first) = plan.first_page(
            window.clone(),
            Limits {
                items,
                work: usize::MAX,
            },
        ) {
            if let Some(cursor) = first.more {
                promises(&format!("next_page {items} {case}"), |work| {
                    plan.next_page(window.clone(), &cursor, Limits { work, items })
                });
            }
        }
    }
}

const RULES: [&str; 22] = [
    "FREQ=SECONDLY;INTERVAL=4000",
    "FREQ=SECONDLY;INTERVAL=20000;BYMONTH=1,3",
    "FREQ=MINUTELY;INTERVAL=50",
    "FREQ=MINUTELY;INTERVAL=600;BYSECOND=0,30",
    "FREQ=HOURLY;INTERVAL=5",
    "FREQ=HOURLY;INTERVAL=6;BYMINUTE=0,30",
    "FREQ=DAILY",
    "FREQ=DAILY;INTERVAL=2;BYDAY=MO,WE,FR",
    "FREQ=DAILY;BYHOUR=2,9;BYSETPOS=-1,1",
    "FREQ=DAILY;BYMONTH=1,3,11",
    "FREQ=DAILY;BYDAY=MO;BYHOUR=2",
    "FREQ=WEEKLY",
    "FREQ=WEEKLY;BYDAY=MO,TU;WKST=WE",
    "FREQ=WEEKLY;BYMONTH=1,2,3,4,5,6,7,8,9,10,11,12",
    "FREQ=MONTHLY",
    "FREQ=MONTHLY;BYDAY=1MO,-1FR",
    "FREQ=MONTHLY;BYDAY=1MO,2MO",
    "FREQ=MONTHLY;BYMONTHDAY=1,31",
    "FREQ=MONTHLY;BYMONTHDAY=1,2,3;BYHOUR=2,3",
    "FREQ=YEARLY",
    "FREQ=YEARLY;BYWEEKNO=1,10,20",
    "FREQ=YEARLY;BYYEARDAY=1,70,-60",
];

/// DTSTART on Monday 1 January 2024 where the rule allows it.
pub(in crate::recurrence) fn schedules(
    prefix: &str,
    suffix: &str,
) -> impl Iterator<Item = (String, Schedule)> {
    let mut all = vec![];
    for rule in RULES {
        let start = "20240101T020000";
        for bound in ["", ";COUNT=9", ";COUNT=400", ";UNTIL"] {
            let bound = match bound {
                ";UNTIL" if suffix == "Z" || !prefix.is_empty() => ";UNTIL=20240315T000000Z",
                b => b,
            };
            for dates in [
                "",
                "\nRDATE{P}:20240102T012317{S},20240310T120000{S}\nEXDATE{P}:20240311T020000{S},20240101T020000{S}",
            ] {
                let dates = dates.replace("{P}", prefix).replace("{S}", suffix);
                let source = format!("DTSTART{prefix}:{start}{suffix}\nRRULE:{rule}{bound}{dates}");
                match Schedule::parse(&source) {
                    Ok(s) => all.push((source, s)),
                    Err(Error::Unsynchronized) => (),
                    Err(e) => panic!("{source}: {e}"),
                }
            }
        }
    }
    all.into_iter()
}

pub(in crate::recurrence) const CURSORS: [&str; 5] = [
    "20231225T000000Z",
    "20240101T020000Z",
    "20240309T235959Z",
    "20240310T070000Z",
    "20270601T000000Z",
];

#[test]
fn utc_queries_keep_both_promises() {
    let mut n = 0;
    for (source, schedule) in schedules("", "Z") {
        let plan = schedule.compile().unwrap();
        for cursor in CURSORS {
            queries(&format!("{source} at {cursor}"), &plan, at(cursor));
            n += 1;
        }
    }
    assert!(n > 800, "{n}");
}

pub(in crate::recurrence) const ERROR_AT_GAP: Policy = Policy {
    gap: crate::recurrence::Gap::Error,
    ..PRE_TRANSITION
};

fn zoned(zone: &Zone, policy: Policy) {
    let mut n = 0;
    for (source, schedule) in schedules(&format!(";TZID={}", zone.name()), "") {
        // Elapsed time refuses finer BY parts, and the error policy
        // refuses explicit dates in the gap.
        let Ok(plan) = schedule.compile_in(zone.clone(), policy) else {
            continue;
        };
        for cursor in &CURSORS[2..4] {
            let case = format!("{source} {policy:?} at {cursor}");
            queries(&case, &plan, at(cursor));
            n += 1;
        }
    }
    assert!(n > 150, "{n}");
}

macro_rules! zoned_queries_keep_both_promises {
    ($($name:ident: $policy:expr;)+) => {$(
        mod $name {
            use super::*;
            #[test]
            fn table() {
                let changes = [crate::recurrence::Transition {
                    at: Instant(at("20240310T070000Z")),
                    offset: -4 * 3600,
                }];
                zoned(&Zone::new("Test", "1", -5 * 3600, &changes).unwrap(), $policy);
            }
            #[cfg(feature = "iana")]
            #[test]
            fn iana() {
                let zone = crate::recurrence::IanaZone::load("America/New_York").unwrap();
                zoned(&zone.as_zone(), $policy);
            }
        }
    )+};
}
zoned_queries_keep_both_promises! {
    pre_transition: PRE_TRANSITION;
    literal_clock: LITERAL_CLOCK;
    elapsed: PRE_TRANSITION.elapsed();
    error_at_gap: ERROR_AT_GAP;
}

/// Issue #9. Both rules denote the same set. Their costs can differ, but
/// neither may give a different answer.
#[test]
fn equal_rules_agree_wherever_both_answer() {
    let dates = "\nRDATE:20240102T012317Z,20240122T012317Z\nEXDATE:20240101T012317Z";
    let seed = Instant(at("20240101T012317Z"));
    let expected = Ok(Next::At(Instant(at("20240102T012317Z"))));
    for filter in ["", ";BYMONTH=1,2,3,4,5,6,7,8,9,10,11,12"] {
        let source =
            format!("DTSTART:20240101T012317Z\nRRULE:FREQ=WEEKLY;WKST=WE;COUNT=1{filter}{dates}");
        let plan = Schedule::parse(&source).unwrap().compile().unwrap();
        promises(&source, |w| plan.next(seed, w));
        assert_eq!(plan.next(seed, 10), expected);
    }
}

/// A prefix that is skipped by arithmetic is not searched, so it costs
/// nothing. Each query below answers sixty years after DTSTART.
#[cfg(feature = "iana")]
#[test]
fn a_policy_a_rule_ignores_costs_nothing() {
    // DAILY and slower rules ignore the elapsed field, so it must not switch
    // off a shortcut and make them count from DTSTART.
    let name = "America/New_York";
    let zone = crate::recurrence::IanaZone::load(name).unwrap().as_zone();
    for rule in [
        "FREQ=DAILY;COUNT=30000;BYDAY=MO,TU",
        "FREQ=MONTHLY;COUNT=5000",
    ] {
        let source = format!("DTSTART;TZID={name}:19900101T090000\nRRULE:{rule}");
        let schedule = Schedule::parse(&source).unwrap();
        let window = Instant(at("20500101T000000Z"))..Instant(at("20500301T000000Z"));
        let cost = |policy| {
            let plan = schedule.compile_in(zone.clone(), policy).unwrap();
            promises(rule, |work| {
                plan.between(window.clone(), Limits { work, items: 1 })
            })
        };
        assert_eq!(
            cost(PRE_TRANSITION.elapsed()),
            cost(PRE_TRANSITION),
            "{rule}"
        );
    }
}

#[test]
fn skipped_prefixes_are_not_charged() {
    for (rule, next) in [
        ("FREQ=DAILY;COUNT=30000", "20500102T090000Z"),
        (
            "FREQ=DAILY;COUNT=30000;BYDAY=MO,TU,WE,TH,FR",
            "20500103T090000Z",
        ),
        (
            "FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR;COUNT=20000",
            "20500103T090000Z",
        ),
        ("FREQ=MONTHLY;COUNT=5000", "20500201T090000Z"),
        ("FREQ=MONTHLY;BYDAY=1MO;COUNT=5000", "20500103T090000Z"),
        ("FREQ=YEARLY;COUNT=5000", "20510101T090000Z"),
    ] {
        let source = format!("DTSTART:19900101T090000Z\nRRULE:{rule}");
        let plan = Schedule::parse(&source).unwrap().compile().unwrap();
        let after = Instant(at("20500101T090000Z"));
        let expected = Ok(Next::At(Instant(at(next))));
        assert_eq!(plan.next(after, 12), expected, "{rule}");
        promises(rule, |w| plan.next(after, w));
    }
}

/// Issue #9. A cursor from a page restarts shortly before its window. A uniform
/// rule must skip from there as `resume` does from DTSTART, or the page needs
/// more work. A weekday cycle skips only from DTSTART. Its own cursors restart
/// close enough, but one written by hand can cost more than `resume`.
#[cfg(feature = "iana")]
#[test]
fn a_cursor_never_needs_more_work_than_resume() {
    let name = "America/New_York";
    let zone = crate::recurrence::IanaZone::load(name).unwrap().as_zone();
    for rule in [
        "FREQ=MINUTELY;INTERVAL=30;COUNT=102",
        "FREQ=SECONDLY;INTERVAL=600;COUNT=300",
        "FREQ=HOURLY;BYMINUTE=0,30;COUNT=300",
        "FREQ=DAILY;BYDAY=SA,SU,MO;COUNT=50",
    ] {
        let source = format!("DTSTART;TZID={name}:20240309T000000\nRRULE:{rule}");
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile_in(zone.clone(), PRE_TRANSITION).unwrap();
        let window = Instant(at("20240305T000000Z"))..Instant(at("20250101T000000Z"));
        let limits = |work| Limits { work, items: 1 };
        let mut page = plan.first_page(window.clone(), limits(usize::MAX)).unwrap();
        while let Some(cursor) = page.more {
            let last = cursor.last();
            let resume = |w| plan.resume(window.clone(), last, limits(w));
            let next = |w| plan.next_page(window.clone(), &cursor, limits(w));
            let (resumed, paged) = (promises(rule, resume), promises(rule, next));
            assert!(paged <= resumed, "{rule} {last:?}: {paged} {resumed}");
            let whole = resume(usize::MAX).unwrap();
            page = next(usize::MAX).unwrap();
            assert_eq!(page.items, whole.items, "{rule} {last:?}");
            let more = page.more.as_ref().map(|cursor| cursor.last());
            assert_eq!(more, whole.more, "{rule} {last:?}");
        }
    }
}
