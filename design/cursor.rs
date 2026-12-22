//! Paging through [`Cursor`] against an independent clock model, one large
//! page and paging by instant.
#[allow(dead_code)]
mod projection;
use occura::recurrence::{
    Cursor, Error, Gap as G, IanaZone, Instant, Limits, Overlap as F, Plan, Policy, Schedule,
    Transition, Zone, PRE_TRANSITION,
};
use projection::{Bound, Clock, Fold, Gap};
use proptest::prelude::*;
use std::ops::Range;

fn instant(s: i64) -> Instant {
    Instant::from_unix(s).unwrap()
}
fn label(s: i64) -> String {
    chrono::DateTime::from_timestamp(s, 0)
        .unwrap()
        .format("%Y%m%dT%H%M%S")
        .to_string()
}
fn config(cases: u32) -> ProptestConfig {
    let mut config = ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::default()
    };
    // PROPTEST_CASES still raises the number of cases.
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = cases;
    }
    config
}
/// The restart period and the COUNT used before it, from the documented text.
fn restart(cursor: &Cursor) -> (usize, usize) {
    let text = cursor.to_string();
    let field = |i| usize::from_str_radix(text.split('.').nth(i).unwrap(), 16).unwrap();
    (field(7), field(8))
}
const GAPS: [(Gap, G); 4] = [
    (Gap::Skip, G::Skip),
    (Gap::Forward, G::ShiftForward),
    (Gap::Backward, G::ShiftBackward),
    (Gap::Boundary, G::Transition),
];
const FOLDS: [(Fold, F); 4] = [
    (Fold::Earlier, F::Earlier),
    (Fold::Later, F::Later),
    (Fold::Both, F::Both),
    (Fold::Skip, F::Skip),
];

proptest! {
    #![proptest_config(config(400))]

    // Days with several clock times next to a change of up to 23 hours. Later
    // labels can have earlier images, merge, split or vanish at page edges.
    #[test]
    fn restart_matches_the_clock_model(
        old in -43200i64..43200,
        delta in prop_oneof![Just(1800i64), Just(3600), Just(7200), 1i64..82800],
        forward in any::<bool>(),
        policy in 0usize..16,
        clocks in prop::collection::btree_set(0i64..48, 1..7),
        lead in 0i64..4,
        step in 1i64..4,
        count in 1usize..40,
        explicit in prop::collection::vec((0i64..12, 0usize..7, any::<bool>()), 0..5),
        items in 1usize..6,
    ) {
        let new = if forward { old + delta } else { old - delta };
        prop_assume!(new.abs() < 86400);
        let (gap, g) = GAPS[policy / 4];
        let (fold, f) = FOLDS[policy % 4];
        let clock = Clock { initial: old, changes: vec![(0, new)], gap, fold };
        // BYHOUR and BYMINUTE form a product. Take the labels from it.
        let mut hours: Vec<_> = clocks.iter().map(|c| c / 2).collect();
        hours.dedup();
        let mut minutes: Vec<_> = clocks.iter().map(|c| c % 2 * 30).collect();
        minutes.sort_unstable();
        minutes.dedup();
        let day: Vec<i64> = hours.iter()
            .flat_map(|h| minutes.iter().map(move |m| h * 3600 + m * 60))
            .collect();
        let origin = -lead * step * 86400;
        let periods: Vec<Vec<i64>> = (0..60)
            .map(|i| day.iter().map(|c| origin + i * step * 86400 + c).collect())
            .collect();
        let labels: Vec<i64> = periods.concat();
        let pick = |remove| -> Vec<i64> {
            explicit.iter().filter(|e| e.2 == remove)
                .map(|e| origin + e.0 * 86400 + day[e.1 % day.len()])
                .collect()
        };
        let (added, removed) = (pick(false), pick(true));
        let expected: Vec<_> = clock
            .expand(&labels, Bound::Count(count), &added, &removed)
            .unwrap();
        let list = |v: &[i64]| v.iter().map(|&t| t.to_string()).collect::<Vec<_>>().join(",");
        let mut source = format!(
            "DTSTART;TZID=Test:{}\nRRULE:FREQ=DAILY;INTERVAL={step};BYHOUR={};BYMINUTE={};COUNT={count}",
            label(labels[0]), list(&hours), list(&minutes));
        for (name, values) in [("RDATE", &added), ("EXDATE", &removed)] {
            for &v in values {
                source.push_str(&format!("\n{name};TZID=Test:{}", label(v)));
            }
        }
        let changes = [Transition { at: instant(0), offset: new as i32 }];
        let zone = Zone::new("Test", "1", old as i32, &changes).unwrap();
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile_in(zone, Policy { gap: g, overlap: f, ..PRE_TRANSITION }).unwrap();
        let window = instant(origin - 3 * 86400)..instant(origin + 200 * 86400);
        let limits = Limits { work: 100_000, items };
        let mut rest = expected.as_slice();
        let mut page = plan.first_page(window.clone(), limits).unwrap();
        loop {
            let (now, later) = rest.split_at(items.min(rest.len()));
            prop_assert_eq!(&page.items, &now.iter().map(|&t| instant(t)).collect::<Vec<_>>());
            prop_assert_eq!(page.more.is_some(), !later.is_empty());
            let Some(cursor) = page.more else { break };
            rest = later;
            let sound = clock.restarts(&periods, count, *now.last().unwrap()).unwrap();
            let (index, used) = restart(&cursor);
            prop_assert_eq!(sound.get(index), Some(&used), "{} {}", source, cursor);
            page = plan.next_page(window.clone(), &cursor, limits).unwrap();
        }
    }
}

/// Walk one window with both cursors. Every step must agree, errors included.
fn walk(plan: &Plan<'_>, window: Range<Instant>, limits: Limits, context: &str) -> Vec<Instant> {
    let mut seen = Vec::new();
    let mut old = plan.between(window.clone(), limits);
    let mut new = plan.first_page(window.clone(), limits);
    loop {
        let (a, b) = match (old, new) {
            (Ok(a), Ok(b)) => (a, b),
            (Err(a), Err(b)) => {
                assert_eq!(a, b, "{context}");
                assert_ne!(a, Error::BudgetExceeded, "{context}");
                return seen;
            }
            (a, b) => panic!("{context}: {a:?} {b:?}"),
        };
        assert_eq!(a.items, b.items, "{context}");
        assert_eq!(a.more, b.more.as_ref().map(Cursor::last), "{context}");
        seen.extend(a.items);
        let (Some(last), Some(cursor)) = (a.more, b.more) else {
            return seen;
        };
        let cursor: Cursor = cursor.to_string().parse().unwrap();
        // A budget that suffices for the instant suffices for the cursor.
        for work in [1, 10, 100, 1000] {
            let short = Limits { work, ..limits };
            if let Ok(page) = plan.resume(window.clone(), last, short) {
                let same = plan.next_page(window.clone(), &cursor, short);
                assert_eq!(same.unwrap().items, page.items, "{context}");
            }
        }
        old = plan.resume(window.clone(), last, limits);
        new = plan.next_page(window.clone(), &cursor, limits);
    }
}

// Both changes of 2024 in each zone fall inside the generated windows.
const ZONES: [&str; 6] = [
    "America/New_York",
    "Europe/London",
    "Australia/Lord_Howe",
    "America/Sao_Paulo",
    "Pacific/Apia",
    "Africa/Casablanca",
];
// Rules matching any seed. Each entry chooses its own seed day and clock.
const RULES: [(&str, &str); 20] = [
    ("FREQ=DAILY", "20240105T023000"),
    ("FREQ=DAILY;INTERVAL=3", "20240105T013000"),
    ("FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR", "20240105T013000"),
    ("FREQ=DAILY;INTERVAL=2;BYDAY=FR,SU", "20240105T023000"),
    (
        "FREQ=DAILY;BYHOUR=0,1,2,3,23;BYMINUTE=0,30",
        "20240105T003000",
    ),
    (
        "FREQ=DAILY;BYHOUR=1,2,3;BYMINUTE=0,20,40;BYSETPOS=2,-1",
        "20240105T012000",
    ),
    ("FREQ=HOURLY", "20240226T003000"),
    ("FREQ=HOURLY;INTERVAL=5", "20240105T003000"),
    ("FREQ=HOURLY;BYHOUR=1,2,3;BYMINUTE=15,45", "20240105T011500"),
    ("FREQ=MINUTELY;INTERVAL=30", "20240309T000000"),
    ("FREQ=MINUTELY;INTERVAL=30", "20241102T000000"),
    (
        "FREQ=SECONDLY;INTERVAL=900;BYMINUTE=0,45",
        "20240330T000000",
    ),
    ("FREQ=WEEKLY", "20240107T013000"),
    (
        "FREQ=WEEKLY;INTERVAL=2;BYDAY=SA,SU;BYHOUR=1,2;WKST=SU",
        "20240106T013000",
    ),
    ("FREQ=MONTHLY", "20240131T013000"),
    ("FREQ=MONTHLY;BYDAY=2SU,1SU,-1SU", "20240107T020000"),
    (
        "FREQ=MONTHLY;BYMONTHDAY=10,31,-1;BYHOUR=1,2",
        "20240110T023000",
    ),
    (
        "FREQ=YEARLY;BYMONTH=3,4,9,10,11;BYDAY=SU",
        "20240303T023000",
    ),
    ("FREQ=YEARLY;BYYEARDAY=1,70,-1,308", "20240101T023000"),
    ("FREQ=YEARLY", "20240229T013000"),
];

proptest! {
    #![proptest_config(config(300))]
    #[test]
    fn pages_agree_for_bundled_zones(
        zone in 0usize..=ZONES.len(),
        rule in 0usize..RULES.len(),
        policy in 0usize..6,
        elapsed in prop::bool::weighted(0.3),
        count in prop::option::weighted(0.9, 1u32..400),
        explicit in prop::collection::vec((0usize..60, any::<bool>(), 0i64..3), 0..8),
        from in -5i64..200,
        width in prop_oneof![2 => Just(20_000i64), 1 => 0i64..60],
        trim in 0i64..100_000,
        items in prop_oneof![1usize..8, 1usize..80],
    ) {
        let (text, seed) = RULES[rule];
        let iana = ZONES.get(zone).map(|name| IanaZone::load(name).unwrap());
        let (start, suffix) = match ZONES.get(zone) {
            Some(name) => (format!(";TZID={name}:"), ""),
            None => (":".into(), "Z"),
        };
        let count = count.map_or(String::new(), |n| format!(";COUNT={n}"));
        let base = format!("DTSTART{start}{seed}{suffix}\nRRULE:{text}{count}");
        let choice = Policy {
            gap: [G::ShiftForward, G::Skip, G::ShiftBackward, G::Transition, G::Error, G::ShiftForward][policy],
            overlap: [F::Earlier, F::Both, F::Later, F::Skip, F::Earlier, F::Error][policy],
            ..PRE_TRANSITION
        };
        // Only sub-daily rules change. Some are refused at compilation.
        let choice = if elapsed { choice.elapsed() } else { choice };
        let compile = |s: &'static Schedule| match &iana {
            Some(z) => s.compile_in(Box::leak(Box::new(IanaZone::load(z.as_zone().name()).unwrap())).as_zone(), choice),
            None => s.compile(),
        };
        // Place explicit dates on or beside labels, including at page edges.
        let origin = chrono::NaiveDateTime::parse_from_str(seed, "%Y%m%dT%H%M%S")
            .unwrap().and_utc().timestamp();
        let utc = Schedule::parse(&format!("DTSTART:{seed}Z\nRRULE:{text}{count}")).unwrap();
        let labels = utc.compile().unwrap()
            .between(instant(origin)..instant(origin + 30_000 * 86400),
                Limits { work: 200_000, items: 60 }).unwrap().items;
        let mut source = base;
        for (i, remove, shift) in explicit {
            let name = if remove { "EXDATE" } else { "RDATE" };
            let at = labels[i % labels.len()].unix_seconds() + shift * 1800;
            source.push_str(&format!("\n{name}{start}{}{suffix}", label(at)));
        }
        let schedule: &'static Schedule = Box::leak(Box::new(Schedule::parse(&source).unwrap()));
        // Explicit dates in a gap fail compilation under an error policy.
        let Ok(plan) = compile(schedule) else { return Ok(()) };
        let lo = origin + from * 86400 - trim;
        let window = instant(lo)..instant(lo + width * 86400 + trim % 7);
        // Uncounted rules would fill the whole window.
        let window = if count.is_empty() { window.start..window.end.min(instant(lo + 90 * 86400)) } else { window };
        let context = format!("{source}\n{choice:?} {window:?} {items}");
        let paged = walk(&plan, window.clone(), Limits { work: 2_000_000, items }, &context);
        match plan.between(window.clone(), Limits { work: 2_000_000, items: 65536 }) {
            Ok(whole) => {
                prop_assert_eq!(whole.more, None);
                prop_assert_eq!(paged, whole.items, "{}", context);
            }
            Err(e) => prop_assert_ne!(e, Error::BudgetExceeded),
        }
    }
}
