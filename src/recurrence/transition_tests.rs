//! Compare the one-change successor with the generic collector. For every
//! accepted case the shortcut's reply must be what the collector returns
//! with exactly the reported work, and one unit less must be insufficient.
use super::super::{
    calendar::{parse_local, DAY},
    resolution::{Gap, Overlap, Policy, PRE_TRANSITION},
    zone::Neighborhood,
    Error, IanaZone, Instant, Schedule,
};
use super::{Grid, Plan, Reply};
use alloc::{format, string::String, vec::Vec};

const GAPS: [Gap; 5] = [
    Gap::Skip,
    Gap::ShiftForward,
    Gap::ShiftBackward,
    Gap::Transition,
    Gap::Error,
];
const OVERLAPS: [Overlap; 5] = [
    Overlap::Earlier,
    Overlap::Later,
    Overlap::Both,
    Overlap::Skip,
    Overlap::Error,
];

/// Changes after `from` in the bundled snapshot: UTC instant and the
/// absolute difference of the offsets.
fn changes(name: &str, from: &str, n: usize) -> Vec<(i64, i64)> {
    let (canonical, data) = jiff_tzdb::get(name).unwrap();
    let zone = jiff::tz::TimeZone::tzif(canonical, data).unwrap();
    let stamp = |t: i64| jiff::Timestamp::from_second(Instant(t).unix_seconds()).unwrap();
    let offset = |t: i64| i64::from(zone.to_offset(stamp(t)).seconds());
    zone.following(stamp(parse_local(from).unwrap()))
        .take(n)
        .map(|c| Instant::from_unix(c.timestamp().as_second()).unwrap().0)
        .map(|at| (at, (offset(at) - offset(at - 1)).abs().max(1)))
        .collect()
}

#[derive(Default)]
struct Tally {
    accepted: usize,
    stable: usize,
    declined: usize,
    faults: usize,
    exhausted: usize,
}

fn compare(plan: &Plan<'_>, lo: i64, tally: &mut Tally, label: &dyn Fn() -> String) {
    let (Some(zone), Some(rule), Some(seed)) =
        (plan.zone, &plan.schedule.rule, plan.schedule.start)
    else {
        unreachable!()
    };
    let Some(Neighborhood::Change(shift)) = zone.neighborhood(lo) else {
        tally.stable += 1;
        return;
    };
    let grid = Grid::new(rule, seed);
    let quota = rule.count.map(i64::from);
    let Some((reply, cost)) = grid
        .lattice(seed)
        .unwrap()
        .successor(lo, shift, plan.policy, quota)
    else {
        tally.declined += 1;
        return;
    };
    tally.accepted += 1;
    let oracle = |work| plan.collect(lo, super::END, 1, work).map(|r| r.point());
    let expected = match reply {
        Reply::At(t) => Ok(Some(t)),
        Reply::Exhausted => {
            tally.exhausted += 1;
            Ok(None)
        }
        Reply::Fail(e) => {
            tally.faults += 1;
            Err(e)
        }
    };
    assert_eq!(oracle(cost), expected, "{} cost {cost}", label());
    if cost > 0 {
        assert_eq!(
            oracle(cost - 1),
            Err(Error::BudgetExceeded),
            "{} cost {cost}",
            label()
        );
    }
    // The public query takes the shortcut with the same accounting.
    let public = plan.successor(lo, cost);
    let mapped = match expected {
        Ok(Some(t)) => Ok(super::Next::At(Instant(t))),
        Ok(None) => Ok(super::Next::Exhausted),
        Err(e) => Err(e),
    };
    assert_eq!(public, mapped, "{} public", label());
    if cost > 0 {
        assert_eq!(plan.successor(lo, cost - 1), Err(Error::BudgetExceeded));
    }
}

/// UTC cursors around a change at `at` whose offsets differ by `width`.
fn cursors(at: i64, width: i64) -> Vec<i64> {
    let mut out = Vec::new();
    for d in [
        -3 * DAY,
        -2 * DAY - 1,
        -DAY - 1,
        -DAY,
        -DAY + 1,
        -6 * 3600,
        -2 * width - 1,
        -width - 1,
        -width,
        -width + 1,
        -61,
        -60,
        -1,
        0,
        1,
        59,
        60,
        width - 61,
        width - 1,
        width,
        width + 1,
        2 * width,
        6 * 3600,
        DAY - 1,
        DAY,
        2 * DAY,
        3 * DAY + 7,
    ] {
        out.push(at + d);
    }
    out.sort_unstable();
    out.dedup();
    out
}

fn sweep(zones: &[(&str, &str, usize)], rules: &[&str], seeds: &[&str], counts: bool) -> Tally {
    let mut tally = Tally::default();
    for &(name, from, n) in zones {
        let zone = IanaZone::load(name).unwrap();
        for (at, width) in changes(name, from, n) {
            for seed in seeds {
                for rule in rules {
                    let source = format!("DTSTART;TZID={name}:{seed}\nRRULE:{rule}");
                    let base = Schedule::parse(&source).unwrap();
                    let mut variants = alloc::vec![(None, base.clone())];
                    if counts {
                        // Quotas ending just before, inside and after the change.
                        let start = parse_local(seed).unwrap();
                        let grid = Grid::new(base.rule.as_ref().unwrap(), start);
                        let rank = grid.seek(at) - grid.seek(start);
                        for q in [rank - 2, rank, rank + 1, rank + 3, rank + 40] {
                            if q > 0 && q < i64::from(u32::MAX) {
                                let counted = format!("{source};COUNT={q}");
                                variants.push((Some(q), Schedule::parse(&counted).unwrap()));
                            }
                        }
                    }
                    for (q, schedule) in &variants {
                        for gap in GAPS {
                            for overlap in OVERLAPS {
                                let policy = Policy {
                                    gap,
                                    overlap,
                                    ..PRE_TRANSITION
                                };
                                let plan = schedule.compile_in(zone.as_zone(), policy).unwrap();
                                for lo in cursors(at, width) {
                                    compare(&plan, lo, &mut tally, &|| {
                                        format!("{source} q={q:?} {policy:?} lo={}", Instant(lo))
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    tally
}

const ZONES: [(&str, &str, usize); 6] = [
    ("America/New_York", "20240101T000000", 2),
    ("Australia/Lord_Howe", "20240101T000000", 2),
    ("Pacific/Apia", "20110901T000000", 3),
    ("Asia/Kathmandu", "19850101T000000", 1),
    ("Europe/Dublin", "20240101T000000", 2),
    ("Antarctica/Troll", "20240101T000000", 2),
];
const RULES: [&str; 7] = [
    "FREQ=MINUTELY",
    "FREQ=MINUTELY;INTERVAL=7",
    "FREQ=MINUTELY;INTERVAL=45",
    "FREQ=HOURLY",
    "FREQ=HOURLY;INTERVAL=5",
    "FREQ=DAILY",
    "FREQ=SECONDLY;INTERVAL=97",
];
// Second 01 puts h + 1d - 1 on a period boundary for minute strides.
const SEEDS: [&str; 3] = ["19800101T013017", "19800101T020000", "19800101T000001"];

#[test]
fn one_change_successor_matches_collector() {
    let tally = sweep(&ZONES[..2], &RULES[3..6], &SEEDS[1..], false);
    // Without COUNT every change neighborhood is accepted.
    assert_eq!(tally.declined, 0);
    assert!(tally.stable > 0);
    assert!(
        tally.faults > 0 && tally.accepted > 10_000,
        "{}",
        tally.accepted
    );
}

/// Run with `cargo test --release --all-features --lib one_change -- --ignored`.
#[test]
#[ignore = "about 160,000 cases; run in release"]
fn one_change_successor_full_sweep() {
    let tally = sweep(&ZONES, &RULES, &SEEDS, false);
    extern crate std;
    std::eprintln!(
        "accepted {} declined {} faults {}",
        tally.accepted,
        tally.declined,
        tally.faults
    );
    // DAILY with Overlap::Skip can drop the day of the fold, putting the
    // successor two days out. Those few calls use the generic collector.
    assert!(tally.declined * 1000 < tally.accepted, "{}", tally.declined);
    assert!(tally.faults > 5000 && tally.accepted > 150_000);
}

const COUNTED: [(&str, &str, usize); 3] = [
    ("America/New_York", "20240101T000000", 2),
    ("Australia/Lord_Howe", "20240101T000000", 1),
    ("Pacific/Apia", "20111201T000000", 1),
];
const COUNTED_RULES: [&str; 4] = [
    "FREQ=HOURLY;INTERVAL=5",
    "FREQ=DAILY",
    "FREQ=HOURLY",
    "FREQ=MINUTELY;INTERVAL=30",
];

#[test]
fn one_change_counted_successor_matches_collector() {
    let tally = sweep(
        &COUNTED[..1],
        &COUNTED_RULES[..2],
        &["20231231T013017"],
        true,
    );
    assert!(
        tally.accepted > 1000 && tally.exhausted > 0,
        "{}",
        tally.accepted
    );
}

#[test]
#[ignore = "run in release"]
fn one_change_counted_full_sweep() {
    // Apia skipped 2011-12-30. A 2023 seed would leave every cursor before DTSTART.
    let apia = sweep(&COUNTED[2..], &COUNTED_RULES, &["20111201T013017"], true);
    extern crate std;
    assert!(apia.accepted > 5_000 && apia.exhausted > 1_000);
    let tally = sweep(&COUNTED[..2], &COUNTED_RULES, &["20231231T013017"], true);
    std::eprintln!(
        "accepted {} exhausted {}",
        tally.accepted + apia.accepted,
        tally.exhausted + apia.exhausted
    );
    assert!(
        tally.accepted > 20_000 && tally.exhausted > 5000,
        "{}",
        tally.accepted
    );
}
