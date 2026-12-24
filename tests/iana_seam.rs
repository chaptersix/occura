//! The last explicit transition of America/Nuuk, at 2023-10-29T01:00Z,
//! keeps the offset -02 that has applied since 2023-03-26T01:00Z. The TZif
//! footer has its autumn change, -01 to -02, at the same instant. It speaks
//! only for later times, so no local hour repeats that night. jiff 1.1.1
//! reports 23:00 to 24:00 on 2023-10-28 as repeated.
//!
//! Every expected instant is the local label plus two hours.
#![cfg(feature = "iana")]

use occura::recurrence::*;

const WORK: usize = 100_000;
const NAMES: [&str; 2] = ["America/Nuuk", "America/Godthab"];
/// 23:30 the same evening read at -01, which was not in force.
const WRONG: &str = "20231029T003000Z";
/// More than four days before the hour, because cron and Temporal plans
/// classify nearer labels from the offset change and not through the lookup.
const FROM: &str = "20231020T120000Z";
const TO: &str = "20231031T120000Z";

fn at(text: &str) -> Instant {
    text.parse().unwrap()
}
/// 23:30 on the evenings before these days of October 2023.
fn daily(days: std::ops::RangeInclusive<u8>) -> Vec<Instant> {
    days.map(|day| Instant::utc(2023, 10, day, 1, 30, 0).unwrap())
        .collect()
}
fn zone(name: &str) -> Zone {
    IanaZone::load(name).unwrap().as_zone()
}
/// The changes of 2023 and 2024 in the data, by hand.
fn table(name: &str) -> Zone {
    let changes = [
        ("20230326T010000Z", -7200),
        ("20240331T010000Z", -3600),
        ("20241027T010000Z", -7200),
    ];
    let changes = changes.map(|(t, offset)| Transition { at: at(t), offset });
    Zone::new(name, "by hand", -10_800, &changes).unwrap()
}
fn policies() -> Vec<Policy> {
    let overlaps = [
        Overlap::Earlier,
        Overlap::Later,
        Overlap::Both,
        Overlap::Skip,
        Overlap::Error,
    ];
    let with = |overlap| Policy {
        overlap,
        ..PRE_TRANSITION
    };
    overlaps.into_iter().map(with).collect()
}
fn limits(items: usize) -> Limits {
    Limits { items, work: WORK }
}

/// Every kind of query on one plan. `$plan` has the common query methods.
macro_rules! agree {
    ($plan:expr, $what:expr) => {{
        let (plan, what) = (&$plan, $what);
        let window = at(FROM)..at(TO);
        let want = daily(21..=31);

        let mut cursor = window.start;
        for &hit in &want {
            for after in [cursor, Instant::from_unix(hit.unix_seconds() - 1).unwrap()] {
                assert_eq!(plan.next(after, WORK), Ok(Next::At(hit)), "{what}");
            }
            assert_eq!(plan.matches(hit, WORK), Ok(true), "{what}");
            cursor = hit;
        }
        assert_eq!(plan.matches(at(WRONG), WORK), Ok(false), "{what}");

        let page = plan.between(window.clone(), limits(100)).unwrap();
        assert_eq!((page.items, page.more), (want.clone(), None), "{what}");
        for size in 1..=3 {
            let mut page = plan.between(window.clone(), limits(size)).unwrap();
            let mut items = page.items;
            while let Some(last) = page.more {
                page = plan.resume(window.clone(), last, limits(size)).unwrap();
                items.append(&mut page.items);
            }
            assert_eq!(items, want, "{what}, pages of {size}");
        }
        // Resume after each occurrence, and after the wrong instant.
        for i in 0..want.len() {
            let page = plan.resume(window.clone(), want[i], limits(100)).unwrap();
            assert_eq!(page.items, want[i + 1..], "{what}");
        }
        let page = plan.resume(window, at(WRONG), limits(100)).unwrap();
        assert_eq!(page.items, daily(29..=31), "{what}");
    }};
}

#[test]
fn rules_agree_in_every_query() {
    for name in NAMES {
        for rule in [
            "FREQ=DAILY",
            "FREQ=DAILY;COUNT=20",
            "FREQ=DAILY;UNTIL=20231105T000000Z",
            "FREQ=DAILY;BYHOUR=23",
            "FREQ=MONTHLY;BYMONTHDAY=20,21,22,23,24,25,26,27,28,29,30",
        ] {
            let text = format!("DTSTART;TZID={name}:20231020T233000\nRRULE:{rule}");
            let schedule = Schedule::parse(&text).unwrap();
            for policy in policies() {
                let what = format!("{name} {rule} {policy:?}");
                let plan = schedule.compile_in(zone(name), policy).unwrap();
                agree!(plan, &what);
                for size in 1..=3 {
                    let window = at(FROM)..at(TO);
                    let mut page = plan.first_page(window.clone(), limits(size)).unwrap();
                    let mut items = page.items;
                    while let Some(cursor) = page.more {
                        let cursor: Cursor = cursor.to_string().parse().unwrap();
                        page = plan
                            .next_page(window.clone(), &cursor, limits(size))
                            .unwrap();
                        items.append(&mut page.items);
                    }
                    assert_eq!(items, daily(21..=31), "{what}, cursor pages of {size}");
                }
            }
        }
    }
}

/// Labels resolved when the plan is compiled: DTSTART, RDATE and EXDATE.
#[test]
fn explicit_dates_in_the_hour() {
    for name in NAMES {
        for policy in policies() {
            let compile = |lines: &str| {
                let text = lines.replace("ZONE", &format!("TZID={name}"));
                Schedule::parse(&text)
                    .unwrap()
                    .compile_in(zone(name), policy)
                    .unwrap()
            };
            let window = at(FROM)..at("20231030T120000Z");
            let plan = compile("DTSTART;ZONE:20231028T233000\nRRULE:FREQ=DAILY;COUNT=2");
            let page = plan.between(window.clone(), Limits::default()).unwrap();
            assert_eq!(page.items, daily(29..=30), "{name} {policy:?}");

            let plan = compile("DTSTART;ZONE:20231027T233000\nRDATE;ZONE:20231028T233000");
            let page = plan.between(window.clone(), Limits::default()).unwrap();
            assert_eq!(page.items, daily(28..=29), "{name} {policy:?}");

            let plan = compile(
                "DTSTART;ZONE:20231027T233000\nRRULE:FREQ=DAILY;COUNT=3\n\
                 EXDATE;ZONE:20231028T233000",
            );
            let page = plan.between(window, Limits::default()).unwrap();
            assert_eq!(
                page.items,
                [daily(28..=28), daily(30..=30)].concat(),
                "{name} {policy:?}"
            );
        }
    }
}

#[test]
fn cron_and_temporal_agree_in_every_query() {
    let calendar = temporal::Calendar::daily()
        .with(temporal::Field::Hour, &[temporal::Range::value(23)])
        .and_then(|c| c.with(temporal::Field::Minute, &[temporal::Range::value(30)]))
        .unwrap();
    let spec = temporal::Spec::new().calendar(calendar).unwrap();
    let text = temporal::CronString::parse("30 23 * * *").unwrap();
    let text = temporal::Spec::new().cron_string(text).unwrap();
    for name in NAMES {
        let own = policies().into_iter().map(Some).chain([None]);
        for policy in own {
            for (dialect, expression) in [
                (cron::Dialect::Vixie, "30 23 * * *"),
                (cron::Dialect::Posix2017, "30 23 * * *"),
                (cron::Dialect::Kubernetes, "30 23 * * *"),
                (cron::Dialect::Quartz, "0 30 23 * * ?"),
                (cron::Dialect::EventBridge, "30 23 * * ? *"),
            ] {
                let cron = cron::Cron::parse(dialect, expression).unwrap();
                // EventBridge has no default policy.
                if policy.is_none() && dialect == cron::Dialect::EventBridge {
                    continue;
                }
                let plan = cron.compile_in(zone(name), policy).unwrap();
                agree!(plan, format!("{name} {dialect:?} {policy:?}"));
            }
            for spec in [&spec, &text] {
                let plan = spec.compile_in(zone(name), policy).unwrap();
                agree!(plan, format!("{name} Temporal {policy:?}"));
            }
        }
    }
}

/// A search that reaches the hour from three weeks away.
#[test]
fn sparse_schedules_find_the_right_instant() {
    let monthly = "30 23 28 * *";
    let cron = cron::Cron::parse(cron::Dialect::Vixie, monthly).unwrap();
    let text = temporal::CronString::parse(monthly).unwrap();
    let spec = temporal::Spec::new().cron_string(text).unwrap();
    let from = at("20231005T000000Z");
    let hit = daily(29..=29)[0];
    for name in NAMES {
        for policy in policies() {
            let plan = cron.compile_in(zone(name), Some(policy)).unwrap();
            assert_eq!(plan.next(from, WORK), Ok(Next::At(hit)), "{policy:?}");
            let plan = spec.compile_in(zone(name), Some(policy)).unwrap();
            assert_eq!(plan.next(from, WORK), Ok(Next::At(hit)), "{policy:?}");
            let text = format!("DTSTART;TZID={name}:20230828T233000\nRRULE:FREQ=MONTHLY");
            let plan = Schedule::parse(&text)
                .unwrap()
                .compile_in(zone(name), policy)
                .unwrap();
            assert_eq!(plan.next(from, WORK), Ok(Next::At(hit)), "{policy:?}");
        }
    }
}

#[test]
fn preview_reads_the_hour_once() {
    for name in NAMES {
        let (bundled, by_hand) = (zone(name), table(name));
        for label in [
            "20231028T225959",
            "20231028T230000",
            "20231028T233000",
            "20231028T235959",
            "20231029T000000",
        ] {
            let label: LocalDateTime = label.parse().unwrap();
            let preview = bundled.preview(label).unwrap();
            let want = LocalMapping::Unique { offset: -7200 };
            assert_eq!(preview.mapping(), want, "{name} {label}");
            for policy in policies() {
                let Ok(Resolution::One(hit)) = preview.resolve(policy) else {
                    panic!("{name} {label} {policy:?}");
                };
                assert_eq!((hit.local, hit.offset), (label, -7200));
            }
        }
        // The autumn change of the next year does repeat the hour, and the
        // spring change skips one.
        let label = "20241026T233000".parse().unwrap();
        let LocalMapping::Overlap(change) = bundled.preview(label).unwrap().mapping() else {
            panic!("{name} {label}");
        };
        assert_eq!(change.at, at("20241027T010000Z"));
        assert_eq!((change.before, change.after), (-3600, -7200));
        for label in ["20241026T233000", "20240330T233000", "20231028T233000"] {
            let label = label.parse().unwrap();
            let [a, b] = [&bundled, &by_hand].map(|z| z.preview(label).unwrap().mapping());
            assert_eq!(a, b, "{name} {label}");
        }
    }
}

#[test]
fn comparison_with_a_correct_table_is_empty() {
    for name in NAMES {
        let text = format!("DTSTART;TZID={name}:20231020T233000\nRRULE:FREQ=DAILY");
        let schedule = Schedule::parse(&text).unwrap();
        for overlap in [Overlap::Earlier, Overlap::Error] {
            let context = Context::new(zone(name), Profile::Rfc5545V1).with_overlap(overlap);
            let diff = context
                .compare_zone(&schedule, table(name), at(FROM)..at(TO), limits(100))
                .unwrap();
            assert!(diff.added.is_empty() && diff.removed.is_empty(), "{diff:?}");
        }
    }
}
