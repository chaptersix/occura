#![cfg(feature = "recurrence")]
use occura::recurrence::*;
use std::ops::Range;

fn t(s: &str) -> Instant {
    s.parse().unwrap()
}
fn bad<T>(reason: Reason) -> Result<T, Error> {
    Err(Error::Invalid(reason))
}
const LIMITS: Limits = Limits {
    work: 100_000,
    items: 3,
};
const RULE: &str = "DTSTART;TZID=Test:20240301T013000\nRRULE:FREQ=DAILY;COUNT=20";
fn window() -> Range<Instant> {
    t("20240301T000000Z")..t("20240401T000000Z")
}
fn zone(name: &'static str, version: &'static str) -> Zone {
    Zone::new(name, version, -18000, &[]).unwrap()
}

/// The fields of a saved cursor with some replaced and a new, valid check.
fn forge(cursor: &Cursor, changes: &[(usize, &str)]) -> String {
    let text = cursor.to_string();
    let mut fields: Vec<_> = text.split('.').collect();
    fields.pop();
    for &(i, value) in changes {
        fields[i] = value;
    }
    let body = fields.join(".");
    let check = body
        .bytes()
        .fold(0x6c62272e07bb014262b821756295c58d, |h, b| {
            (h ^ u128::from(b)).wrapping_mul((1 << 88) + 0x13b)
        });
    format!("{body}.{check:x}")
}

/// Least sufficient work for each page, and the items.
fn costs(plan: &Plan, window: Range<Instant>, items: usize) -> (Vec<usize>, Vec<Instant>) {
    let (mut costs, mut seen, mut cursor) = (vec![], vec![], None::<Cursor>);
    loop {
        let page = |work| {
            let limits = Limits { work, items };
            match &cursor {
                None => plan.first_page(window.clone(), limits),
                Some(c) => plan.next_page(window.clone(), c, limits),
            }
        };
        let (mut low, mut high) = (0, 1 << 20);
        while low < high {
            let middle = (low + high) / 2;
            match page(middle) {
                Ok(_) => high = middle,
                Err(e) => {
                    assert_eq!(e, Error::BudgetExceeded);
                    low = middle + 1
                }
            }
        }
        let result = page(low).unwrap();
        costs.push(low);
        seen.extend(result.items);
        cursor = result.more;
        if cursor.is_none() {
            return (costs, seen);
        }
    }
}

#[test]
fn every_mismatch_has_its_own_reason() {
    let schedule = Schedule::parse(RULE).unwrap();
    let plan = schedule
        .compile_in(zone("Test", "1"), PRE_TRANSITION)
        .unwrap();
    let cursor = plan.first_page(window(), LIMITS).unwrap().more.unwrap();
    assert_eq!(cursor.last(), t("20240303T063000Z"));
    assert!(plan.next_page(window(), &cursor, LIMITS).is_ok());

    // An equal schedule compiled again is the same binding.
    let same = Schedule::parse(RULE).unwrap();
    let same = same.compile_in(zone("Test", "1"), PRE_TRANSITION).unwrap();
    assert!(same.next_page(window(), &cursor, LIMITS).is_ok());

    for other in [
        RULE.replace("COUNT=20", "COUNT=21"),
        RULE.replace("0301T013000", "0302T013000"),
        format!("{RULE}\nEXDATE;TZID=Test:20240310T013000"),
        // The text is compared, not its meaning.
        format!("{RULE}\n"),
    ] {
        let other = Schedule::parse(&other).unwrap();
        let other = other.compile_in(zone("Test", "1"), PRE_TRANSITION).unwrap();
        assert_eq!(
            other.next_page(window(), &cursor, LIMITS),
            bad(Reason::CursorSchedule)
        );
    }
    let newer = schedule
        .compile_in(zone("Test", "2"), PRE_TRANSITION)
        .unwrap();
    assert_eq!(
        newer.next_page(window(), &cursor, LIMITS),
        bad(Reason::CursorZone)
    );
    let mut codes = vec![];
    for gap in [
        Gap::Skip,
        Gap::ShiftForward,
        Gap::ShiftBackward,
        Gap::Transition,
        Gap::Error,
    ] {
        for overlap in [
            Overlap::Earlier,
            Overlap::Later,
            Overlap::Both,
            Overlap::Skip,
            Overlap::Error,
        ] {
            let policy = Policy {
                gap,
                overlap,
                ..PRE_TRANSITION
            };
            let other = schedule.compile_in(zone("Test", "1"), policy).unwrap();
            let result = other.next_page(window(), &cursor, LIMITS);
            if policy == PRE_TRANSITION {
                assert!(result.is_ok());
            } else {
                assert_eq!(result, bad(Reason::CursorPolicy));
            }
            let own = other.first_page(window(), LIMITS).unwrap().more.unwrap();
            let own = own.to_string();
            codes.push(own.split('.').nth(3).unwrap().to_string());
        }
    }
    // Local-label codes predate the elapsed mode and must not move.
    assert_eq!(codes[..6], ["0", "1", "2", "3", "4", "10"]);
    codes.sort();
    codes.dedup();
    assert_eq!(codes.len(), 25);
    for other in [
        t("20240301T000001Z")..window().end,
        window().start..t("20240401T000001Z"),
        window().start..window().start,
    ] {
        assert_eq!(
            plan.next_page(other, &cursor, LIMITS),
            bad(Reason::CursorWindow)
        );
    }
    assert_eq!(
        plan.next_page(window().end..window().start, &cursor, LIMITS),
        bad(Reason::RangeOrPageSize)
    );
    for (items, error) in [
        (0, Error::Invalid(Reason::RangeOrPageSize)),
        (65537, Error::InputLimit),
    ] {
        let limits = Limits { items, ..LIMITS };
        assert_eq!(plan.first_page(window(), limits), Err(error.clone()));
        assert_eq!(plan.next_page(window(), &cursor, limits), Err(error));
    }
}

#[test]
fn local_and_elapsed_cursors_are_refused_in_the_other_mode() {
    let schedule = Schedule::parse(&RULE.replace("DAILY", "HOURLY")).unwrap();
    let mut codes = std::collections::BTreeSet::new();
    for gap in [Gap::ShiftForward, Gap::Skip, Gap::Error] {
        for overlap in [Overlap::Earlier, Overlap::Both, Overlap::Error] {
            let policy = Policy {
                gap,
                overlap,
                ..PRE_TRANSITION
            };
            let plans = [policy, policy.elapsed()]
                .map(|p| schedule.compile_in(zone("Test", "1"), p).unwrap());
            for (own, other) in [(0, 1), (1, 0)] {
                let page = plans[own].first_page(window(), LIMITS).unwrap();
                let cursor: Cursor = page.more.unwrap().to_string().parse().unwrap();
                codes.insert(cursor.to_string().split('.').nth(3).unwrap().to_string());
                assert!(plans[own].next_page(window(), &cursor, LIMITS).is_ok());
                assert_eq!(
                    plans[other].next_page(window(), &cursor, LIMITS),
                    bad(Reason::CursorPolicy)
                );
            }
        }
    }
    assert_eq!(codes.len(), 18);
}

/// New York in 2024, elapsed COUNT rules reaching across both changes.
#[test]
fn elapsed_rules_page_without_a_restart() {
    let changes = [("20240310T070000Z", -14400), ("20241103T060000Z", -18000)]
        .map(|(at, offset)| Transition { at: t(at), offset });
    let zone = Zone::new("Test", "1", -18000, &changes).unwrap();
    let window = t("20240309T000000Z")..t("20241110T000000Z");
    for (rule, filtered) in [
        ("FREQ=HOURLY;COUNT=5850", false),
        ("FREQ=MINUTELY;INTERVAL=30;COUNT=11700", false),
        ("FREQ=HOURLY;BYHOUR=0,1,2,3;COUNT=970", true),
        ("FREQ=MINUTELY;INTERVAL=30;BYHOUR=1,2;COUNT=970", true),
        ("FREQ=HOURLY;BYDAY=SU;COUNT=840", true),
        (
            "FREQ=SECONDLY;INTERVAL=900;BYHOUR=1;BYMINUTE=0,45;COUNT=488",
            true,
        ),
    ] {
        // 9 March 2024 is a Saturday, so the BYDAY rule starts a day later.
        let seed = match rule.contains("BYDAY") {
            true => "20240310T010000",
            false => "20240309T010000",
        };
        let s = Schedule::parse(&format!(
            "DTSTART;TZID=Test:{seed}\nRRULE:{rule}\nEXDATE;TZID=Test:20240310T010000\n\
             RDATE;TZID=Test:20240310T033000,20240601T001500"
        ))
        .unwrap();
        for policy in [PRE_TRANSITION, LITERAL_CLOCK] {
            let plan = s.compile_in(zone.clone(), policy.elapsed()).unwrap();
            let limits = |items| Limits {
                work: 1_000_000,
                items,
            };
            let whole = plan.between(window.clone(), limits(65536)).unwrap();
            assert_eq!(whole.more, None);
            // The series passes the November change and ends by COUNT.
            let end = *whole.items.last().unwrap();
            assert!(
                changes[1].at < end && end < t("20241109T120000Z"),
                "{rule} {end}"
            );
            for items in [23, 100] {
                let mut seen = Vec::<Instant>::new();
                let mut page = plan.first_page(window.clone(), limits(items)).unwrap();
                loop {
                    seen.extend(&page.items);
                    let Some(cursor) = page.more else { break };
                    assert_eq!(cursor, cursor.to_string().parse().unwrap());
                    let old = plan
                        .resume(window.clone(), cursor.last(), limits(items))
                        .unwrap();
                    // No restart is stored and none is accepted.
                    assert_eq!(cursor.to_string(), forge(&cursor, &[(7, "0"), (8, "0")]));
                    for (period, used) in [("1", "0"), ("1", "1"), ("0", "1"), ("20", "20")] {
                        let forged = forge(&cursor, &[(7, period), (8, used)]);
                        assert_eq!(
                            plan.next_page(window.clone(), &forged.parse().unwrap(), limits(items)),
                            bad(Reason::Cursor)
                        );
                    }
                    page = plan
                        .next_page(window.clone(), &cursor, limits(items))
                        .unwrap();
                    assert_eq!(page.items, old.items, "{rule}");
                    assert_eq!(page.more.as_ref().map(Cursor::last), old.more);
                }
                assert_eq!(seen, whole.items, "{rule}");
            }
            // As documented, only filtered rules pay for the prefix again.
            let (work, _) = costs(&plan, window.clone(), 100);
            let last = *work.last().unwrap();
            assert_eq!(last > 1000, filtered, "{rule} {work:?}");
        }
    }
}

#[test]
fn a_floating_rule_is_bound_to_its_projection_zone() {
    let floating = Schedule::parse(&RULE.replace(";TZID=Test", "")).unwrap();
    let plan = |zone| floating.compile_in(zone, PRE_TRANSITION).unwrap();
    let cursor = plan(zone("Test", "1"))
        .first_page(window(), LIMITS)
        .unwrap()
        .more
        .unwrap();
    assert!(plan(zone("Test", "1"))
        .next_page(window(), &cursor, LIMITS)
        .is_ok());
    // The name and version are hashed with a separator.
    for (name, version) in [
        ("Other", "1"),
        ("Test1", "1"),
        ("Tes", "t1"),
        ("Test", "11"),
    ] {
        assert_eq!(
            plan(zone(name, version)).next_page(window(), &cursor, LIMITS),
            bad(Reason::CursorZone)
        );
    }
}

#[test]
fn saved_form_is_stable_across_releases() {
    // Changing this text invalidates stored cursors. Use a new version.
    let schedule = Schedule::parse(RULE).unwrap();
    let plan = schedule
        .compile_in(zone("Test", "1"), PRE_TRANSITION)
        .unwrap();
    let cursor = plan.first_page(window(), LIMITS).unwrap().more.unwrap();
    let text = cursor.to_string();
    assert_eq!(
        text,
        "occura1.b56a1be6a11fc297f0662b8276e32615.\
         b68cc37e5c3c64bf6ecf826d8c768195.10.edd731180.edd9bf000.\
         edd760fe8.2.2.c262a951dd4945de603ff3b92228cf7f"
    );
    assert_eq!(text, forge(&cursor, &[]));
    assert_eq!(text.parse(), Ok(cursor));
}

#[test]
fn damaged_text_is_refused() {
    let schedule = Schedule::parse(RULE).unwrap();
    let plan = schedule
        .compile_in(zone("Test", "1"), PRE_TRANSITION)
        .unwrap();
    let cursor = plan.first_page(window(), LIMITS).unwrap().more.unwrap();
    let text = cursor.to_string();
    let parse = |s: &str| s.parse::<Cursor>();
    for i in 0..text.len() {
        assert!(parse(&text[..i]).is_err());
        for replacement in ["0", "7", "f", "F", ".", "+", "-", " ", "z", ""] {
            let changed = format!("{}{replacement}{}", &text[..i], &text[i + 1..]);
            if changed != text {
                assert!(parse(&changed).is_err(), "{changed}");
            }
        }
    }
    for s in [
        "".into(),
        "20240303T063000Z".into(),
        "occura1".into(),
        "occura1.".into(),
        "occura.1".into(),
        "occurax.1".into(),
        format!("{text}.0"),
        format!("{text}\n"),
        text.to_uppercase(),
        "occura1.é".into(),
        format!("occura1.{}", "0".repeat(1 << 20)),
        // A valid check does not excuse another spelling or a wrong range.
        forge(&cursor, &[(8, "01")]),
        forge(&cursor, &[(8, "+1")]),
        forge(&cursor, &[(3, "100")]),
        forge(&cursor, &[(6, "ffffffffffffffff")]),
        forge(&cursor, &[(6, "7fffffffffffffff")]),
        forge(&cursor, &[(1, "1ffffffffffffffffffffffffffffffff")]),
    ] {
        assert_eq!(parse(&s), bad(Reason::Cursor), "{s}");
    }
    for s in [
        "occura0.1",
        "occura2.",
        &text.replace("occura1", "occura12"),
    ] {
        assert_eq!(parse(s), Err(Error::Unsupported(Reason::CursorVersion)));
    }
}

#[test]
fn forged_restarts_cannot_panic_or_escape_the_budget() {
    let big = "7fffffffffffffff";
    for (source, zoned) in [
        (RULE.to_string(), true),
        (RULE.replace("DAILY", "HOURLY;INTERVAL=2147483647"), true),
        (RULE.replace("DAILY", "MONTHLY"), true),
        (RULE.replace("DAILY", "YEARLY;INTERVAL=2147483647"), true),
        // Uncounted, ranked and rule-free plans accept no restart.
        (RULE.replace(";COUNT=20", ""), true),
        (
            "DTSTART:20240301T013000Z\nRRULE:FREQ=DAILY;COUNT=20".into(),
            false,
        ),
        ("DTSTART:20240301T013000Z".into(), false),
    ] {
        let mut source = source;
        // Make every schedule fill the first page.
        let suffix = if zoned { ";TZID=Test:" } else { ":" };
        let z = if zoned { "" } else { "Z" };
        source.push_str(&format!(
            "\nRDATE{suffix}20240302T000000{z},20240303T000000{z},20240304T000000{z},20240305T000000{z}"
        ));
        let schedule = Schedule::parse(&source).unwrap();
        let plan = if zoned {
            schedule.compile_in(zone("Test", "1"), PRE_TRANSITION)
        } else {
            schedule.compile()
        }
        .unwrap();
        let end = t("99991231T235959Z");
        let window = window().start..end;
        let cursor = plan
            .first_page(window.clone(), LIMITS)
            .unwrap()
            .more
            .unwrap();
        let last = format!(
            "{:x}",
            end.unix_seconds() - t("00010101T000000Z").unix_seconds() - 1
        );
        for period in ["0", "1", "2", "ff", "7fffffff", "4977863ffff", big] {
            for used in ["0", "1", "13", "14", "15", big] {
                for last in [None, Some((6, last.as_str()))] {
                    let mut changes = vec![(7, period), (8, used)];
                    changes.extend(last);
                    let forged: Cursor = forge(&cursor, &changes).parse().unwrap();
                    for work in [0, 1, 50, 5000] {
                        let limits = Limits { work, items: 3 };
                        let result = plan.next_page(window.clone(), &forged, limits);
                        let used = usize::from_str_radix(used, 16).unwrap();
                        if used > 20 || (period == "0" && used > 0) || period == big {
                            assert_eq!(result, bad(Reason::Cursor), "{source} {forged}");
                        }
                        match result {
                            Ok(page) => assert!(page.items.len() <= work.min(3)),
                            Err(Error::BudgetExceeded | Error::Invalid(Reason::Cursor)) => {}
                            Err(e) => panic!("{source} {forged} {e}"),
                        }
                    }
                }
            }
        }
        // A last instant outside the window.
        for outside in ["0", "1"] {
            let forged: Cursor = forge(&cursor, &[(6, outside)]).parse().unwrap();
            assert_eq!(
                plan.next_page(window.clone(), &forged, LIMITS),
                bad(Reason::Cursor)
            );
        }
    }
    // A restart before the true one is accepted and pays for its scan.
    let schedule = Schedule::parse(&RULE.replace("COUNT=20", "COUNT=9999")).unwrap();
    let plan = schedule
        .compile_in(zone("Test", "1"), PRE_TRANSITION)
        .unwrap();
    let window = t("20440301T000000Z")..t("20450301T000000Z");
    let cursor = plan
        .first_page(window.clone(), LIMITS)
        .unwrap()
        .more
        .unwrap();
    let early: Cursor = forge(&cursor, &[(7, "2"), (8, "2")]).parse().unwrap();
    let short = Limits {
        work: 100,
        items: 3,
    };
    assert!(plan.next_page(window.clone(), &cursor, short).is_ok());
    assert_eq!(
        plan.next_page(window, &early, short),
        Err(Error::BudgetExceeded)
    );
}

#[test]
fn boundary_items_removed_duplicated_and_excluded() {
    let s = Schedule::parse(
        "DTSTART:20240101T090000Z\nRRULE:FREQ=MONTHLY;COUNT=6\n\
         RDATE:20240201T090000Z,20240201T090000Z,20240201T090001Z,20240315T000000Z,20250101T000000Z\n\
         EXDATE:20240301T090000Z,20240401T090000Z",
    )
    .unwrap();
    let plan = s.compile().unwrap();
    let window = t("20240101T000000Z")..t("20260101T000000Z");
    let expected = [
        "20240101T090000Z",
        "20240201T090000Z",
        "20240201T090001Z",
        "20240315T000000Z",
        "20240501T090000Z",
        "20240601T090000Z",
        "20250101T000000Z",
    ]
    .map(t);
    for items in 1..=8 {
        assert_eq!(costs(&plan, window.clone(), items).1, expected);
    }
    // Fractional boundaries are bound as whole seconds.
    let at = |s: Instant, n| QueryTime::from_unix(s.unix_seconds(), n).unwrap();
    let fraction = at(window.start, 1)..at(window.end, 5);
    let cursor = plan
        .first_page(fraction.clone(), LIMITS)
        .unwrap()
        .more
        .unwrap();
    let whole = t("20240101T000001Z")..t("20260101T000001Z");
    assert_eq!(
        plan.next_page(fraction, &cursor, LIMITS),
        plan.next_page(whole, &cursor, LIMITS)
    );
    assert_eq!(
        plan.next_page(window, &cursor, LIMITS),
        bad(Reason::CursorWindow)
    );
}

#[test]
fn one_second_periods_restart_exactly_at_the_next_label() {
    let at = t("20241103T060000Z");
    for changes in [
        vec![],
        vec![Transition { at, offset: -18003 }],
        vec![Transition { at, offset: -17997 }],
    ] {
        let zone = Zone::new("Test", "1", -18000, &changes).unwrap();
        let s = Schedule::parse("DTSTART;TZID=Test:20241103T005950\nRRULE:FREQ=SECONDLY;COUNT=25")
            .unwrap();
        for policy in [PRE_TRANSITION, LITERAL_CLOCK] {
            let plan = s.compile_in(zone.clone(), policy).unwrap();
            let window = t("20241103T000000Z")..t("20241104T000000Z");
            let whole = plan
                .between(window.clone(), Limits::default())
                .unwrap()
                .items;
            for items in 1..10 {
                let (work, seen) = costs(&plan, window.clone(), items);
                assert_eq!(seen, whole);
                assert!(work.iter().all(|&w| w <= items + 10), "{work:?}");
            }
        }
    }
}

#[test]
fn plans_without_a_restart_cost_the_same_as_resume() {
    for source in [
        "DTSTART:20240101T090000Z\nRRULE:FREQ=MONTHLY",
        "DTSTART:20240101T090000Z\nRRULE:FREQ=DAILY;COUNT=300",
        "DTSTART:20240101T090000Z\nRRULE:FREQ=DAILY;BYDAY=MO,WE;UNTIL=20250101T000000Z",
        "DTSTART:20240101T090000Z\nRDATE:20240102T000000Z,20240103T000000Z,20240104T000000Z",
    ] {
        let s = Schedule::parse(source).unwrap();
        let plan = s.compile().unwrap();
        let window = t("20240101T000000Z")..t("20250601T000000Z");
        let mut page = plan.first_page(window.clone(), LIMITS).unwrap();
        while let Some(cursor) = page.more {
            for work in 0..60 {
                let limits = Limits { work, ..LIMITS };
                let old = plan.resume(window.clone(), cursor.last(), limits);
                let new = plan.next_page(window.clone(), &cursor, limits);
                assert_eq!(old.map(|p| p.items), new.map(|p| p.items), "{source}");
            }
            page = plan.next_page(window.clone(), &cursor, LIMITS).unwrap();
        }
    }
}

#[test]
fn counted_pages_do_not_recharge_the_prefix() {
    let s = Schedule::parse(
        "DTSTART:20000103T090000Z\nRRULE:FREQ=DAILY;BYDAY=MO,TU,WE,TH,FR;COUNT=7000",
    )
    .unwrap();
    let plan = s.compile().unwrap();
    let window = t("20000101T000000Z")..t("20600101T000000Z");
    let (work, items) = costs(&plan, window, 100);
    assert_eq!((work.len(), items.len()), (70, 7000));
    // One hundred weekdays span 140 days. The old total was 347,967.
    assert!(work.iter().all(|&w| w <= 145), "{work:?}");
}

#[cfg(feature = "iana")]
#[test]
fn counted_zoned_pages_do_not_recharge_the_prefix() {
    let zone = IanaZone::load("America/New_York").unwrap();
    let s = Schedule::parse(
        "DTSTART;TZID=America/New_York:20000101T090000\nRRULE:FREQ=DAILY;COUNT=10000",
    )
    .unwrap();
    let plan = s.compile_in(zone.as_zone(), PRE_TRANSITION).unwrap();
    let window = t("20000101T000000Z")..t("20600101T000000Z");
    let (work, items) = costs(&plan, window, 100);
    assert_eq!((work.len(), items.len()), (100, 10000));
    // The old total was 505,198, with 10,000 for the last page.
    assert!(work.iter().all(|&w| w <= 105), "{work:?}");
}
