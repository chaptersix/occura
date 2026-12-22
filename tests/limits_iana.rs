//! IANA zones at both ends of the documented range, years 0001 to 9999.
//! Expected instants come from the offsets below by hand. New York is on
//! standard time in the last days of December. Before the first transition
//! each zone keeps its local mean time.
#![cfg(feature = "iana")]
use occura::recurrence::*;

struct Case {
    name: &'static str,
    /// Offset in the first days of year 1, seconds east of UTC.
    first: i32,
    /// Offset in the last days of year 9999.
    last: i32,
}
const CASES: [Case; 3] = [
    Case {
        name: "America/New_York",
        first: -(4 * 3600 + 56 * 60 + 2),
        last: -5 * 3600,
    },
    Case {
        name: "Asia/Tokyo",
        first: 9 * 3600 + 18 * 60 + 59,
        last: 9 * 3600,
    },
    Case {
        name: "UTC",
        first: 0,
        last: 0,
    },
];
const WORK: usize = 1_000_000;
const DAY: i64 = 86_400;

fn t(s: &str) -> Instant {
    s.parse().unwrap()
}
fn local(s: &str) -> LocalDateTime {
    s.parse().unwrap()
}
/// Run once with the bundled zone and once with a constant-offset table.
fn both(name: &str, offset: i32, check: impl Fn(Zone, &str)) {
    check(Zone::new(name, "table", offset, &[]).unwrap(), "table");
    check(IanaZone::load(name).unwrap().as_zone(), "iana");
}

#[test]
fn previews_of_three_zones_match_hand_offsets() {
    for case in &CASES {
        for (label, offset) in [
            ("00010101T000000", case.first),
            ("00010103T235959", case.first),
            ("99991229T000000", case.last),
            // Around the largest second that jiff can represent.
            ("99991230T220000", case.last),
            ("99991230T220001", case.last),
            ("99991231T235959", case.last),
        ] {
            both(case.name, offset, |zone, kind| {
                let preview = zone.preview(local(label)).unwrap();
                assert_eq!(
                    preview.mapping(),
                    LocalMapping::Unique { offset },
                    "{} {label} {kind}",
                    case.name
                );
            });
        }
    }
    let resolve = |name: &str, label: &str| {
        let zone = IanaZone::load(name).unwrap();
        let resolved = zone
            .as_zone()
            .preview(local(label))
            .unwrap()
            .resolve(PRE_TRANSITION);
        resolved.map(|r| match r {
            Resolution::One(hit) => hit.instant,
            other => panic!("{other:?}"),
        })
    };
    let ny = "America/New_York";
    assert_eq!(
        resolve(ny, "99991231T185959"),
        Ok(t("99991231T235959Z")),
        "last instant"
    );
    // The label is valid but its instant is in year 10000.
    assert_eq!(resolve(ny, "99991231T190000"), Err(Error::OutOfRange));
    assert_eq!(resolve(ny, "00010101T000000"), Ok(t("00010101T045602Z")));
    let tokyo = "Asia/Tokyo";
    assert_eq!(resolve(tokyo, "99991231T235959"), Ok(t("99991231T145959Z")));
    assert_eq!(resolve(tokyo, "00010101T091859"), Ok(t("00010101T000000Z")));
    // One second earlier is in year 0.
    assert_eq!(resolve(tokyo, "00010101T091858"), Err(Error::OutOfRange));
}

/// A daily 09:00 rule and an elapsed six-hourly rule, checked with every query.
fn check_queries(schedule: &str, policy: Policy, name: &str, offset: i32, hits: &[Instant]) {
    let schedule = Schedule::parse(schedule).unwrap();
    both(name, offset, |zone, kind| {
        let at = format!("{name} {} {kind}", schedule.source());
        let plan = schedule.compile_in(zone, policy).unwrap();
        for pair in hits.windows(2) {
            assert_eq!(plan.next(pair[0], WORK), Ok(Next::At(pair[1])), "{at}");
            let before = Instant::from_unix(pair[1].unix_seconds() - 1).unwrap();
            assert_eq!(plan.next(before, WORK), Ok(Next::At(pair[1])), "{at}");
            assert_eq!(plan.matches(before, WORK), Ok(false), "{at}");
        }
        for &hit in hits {
            assert_eq!(plan.matches(hit, WORK), Ok(true), "{at} {hit}");
        }
        // Two items a page, so that a page also resumes near the limit.
        let (first, last) = (hits[0], hits[hits.len() - 1]);
        let end = Instant::from_unix(last.unix_seconds() + 1).unwrap();
        let limits = Limits {
            work: WORK,
            items: 2,
        };
        let mut found = Vec::new();
        let mut page = plan.between(first..end, limits).unwrap();
        loop {
            found.extend(page.items);
            let Some(more) = page.more else { break };
            page = plan.resume(first..end, more, limits).unwrap();
        }
        assert_eq!(found, hits, "{at}");
    });
}

/// `n` instants at a fixed step from a local label read at `offset`.
fn series(label: &str, offset: i32, step: i64, n: i64) -> Vec<Instant> {
    let start = t(&format!("{label}Z")).unix_seconds() - i64::from(offset);
    (0..n)
        .map(|i| Instant::from_unix(start + i * step).unwrap())
        .collect()
}

#[test]
fn queries_reach_the_last_three_days() {
    for case in &CASES {
        let name = case.name;
        let daily = format!("DTSTART;TZID={name}:99991201T090000\nRRULE:FREQ=DAILY");
        // From 22 December, before the stable-window shortcut stops.
        let hits = series("99991222T090000", case.last, DAY, 10);
        check_queries(&daily, PRE_TRANSITION, name, case.last, &hits);
        // 00:00, 06:00, 12:00 and 18:00 on each of the last three days. The
        // final 18:00 in New York is 23:00 UTC.
        let six = format!("DTSTART;TZID={name}:99991201T000000\nRRULE:FREQ=HOURLY;INTERVAL=6");
        let hits = series("99991229T000000", case.last, DAY / 4, 12);
        for rule in [six.clone(), format!("{six};BYMONTH=12")] {
            check_queries(&rule, PRE_TRANSITION, name, case.last, &hits);
            check_queries(&rule, PRE_TRANSITION.elapsed(), name, case.last, &hits);
        }
    }
    let schedule =
        Schedule::parse("DTSTART;TZID=America/New_York:99900101T090000\nRRULE:FREQ=DAILY").unwrap();
    let ny = IanaZone::load("America/New_York").unwrap();
    let plan = schedule.compile_in(ny.as_zone(), PRE_TRANSITION).unwrap();
    assert_eq!(plan.matches(t("99991230T140000Z"), WORK), Ok(true));
    assert_eq!(
        plan.next(t("99991230T140000Z"), WORK),
        Ok(Next::At(t("99991231T140000Z")))
    );
}

#[test]
fn queries_start_in_the_first_days() {
    for case in &CASES {
        let name = case.name;
        let daily = format!("DTSTART;TZID={name}:00010102T090000\nRRULE:FREQ=DAILY");
        let hits = series("00010102T090000", case.first, DAY, 4);
        check_queries(&daily, PRE_TRANSITION, name, case.first, &hits);
        let six = format!("DTSTART;TZID={name}:00010101T120000\nRRULE:FREQ=HOURLY;INTERVAL=6");
        let hits = series("00010101T120000", case.first, DAY / 4, 12);
        for rule in [six.clone(), format!("{six};BYMONTH=1")] {
            check_queries(&rule, PRE_TRANSITION, name, case.first, &hits);
            check_queries(&rule, PRE_TRANSITION.elapsed(), name, case.first, &hits);
        }
    }
}

/// A label whose instant is in year 10000 lies outside every window. It
/// must end the series, not raise.
#[test]
fn labels_outside_the_window_do_not_raise() {
    for case in &CASES {
        let name = case.name;
        let rule = format!("DTSTART;TZID={name}:99991201T200000\nRRULE:FREQ=DAILY");
        let schedule = Schedule::parse(&rule).unwrap();
        // 20:00 in New York is 01:00 UTC on the next day.
        let last = if name == "America/New_York" {
            "99991231T010000Z"
        } else if name == "Asia/Tokyo" {
            "99991231T110000Z"
        } else {
            "99991231T200000Z"
        };
        both(name, case.last, |zone, kind| {
            for policy in [PRE_TRANSITION, LITERAL_CLOCK] {
                let plan = schedule.compile_in(zone.clone(), policy).unwrap();
                let before = Instant::from_unix(t(last).unix_seconds() - 1).unwrap();
                assert_eq!(plan.next(before, WORK), Ok(Next::At(t(last))), "{kind}");
                assert_eq!(plan.next(t(last), WORK), Ok(Next::Exhausted), "{kind}");
                assert_eq!(plan.matches(t("99991231T235959Z"), WORK), Ok(false));
            }
        });
    }
}

#[test]
fn sentinel_dates_do_not_block_ordinary_queries() {
    // 09:00 on 2 January 2025, hand-converted with the 2025 offsets.
    for (name, last, hit) in [
        ("America/New_York", -5 * 3600, "20250102T140000Z"),
        ("Asia/Tokyo", 9 * 3600, "20250102T000000Z"),
        ("UTC", 0, "20250102T090000Z"),
    ] {
        let zone = IanaZone::load(name).unwrap();
        for property in ["RDATE", "EXDATE"] {
            let source = format!(
                "DTSTART;TZID={name}:20250101T090000\nRRULE:FREQ=DAILY;COUNT=5\n\
                 {property};TZID={name}:99991231T000000"
            );
            let schedule = Schedule::parse(&source).unwrap();
            for policy in [PRE_TRANSITION, PRE_TRANSITION.elapsed()] {
                let plan = schedule.compile_in(zone.as_zone(), policy).unwrap();
                assert_eq!(plan.matches(t(hit), WORK), Ok(true), "{source}");
                let before = Instant::from_unix(t(hit).unix_seconds() - 1).unwrap();
                assert_eq!(plan.next(before, WORK), Ok(Next::At(t(hit))));
                // Only RDATE adds the sentinel itself.
                let sentinel = series("99991231T000000", last, DAY, 1)[0];
                assert_eq!(
                    plan.next(t("20260101T000000Z"), WORK),
                    Ok(if property == "RDATE" {
                        Next::At(sentinel)
                    } else {
                        Next::Exhausted
                    }),
                    "{source}"
                );
            }
        }
    }
}

/// The expected offsets come from jiff at instants it can represent. No
/// bundled zone changes offset in the first or last week of the range.
#[test]
fn every_bundled_zone_previews_both_range_ends() {
    let mut zones = 0;
    for name in jiff_tzdb::available() {
        let (_, data) = jiff_tzdb::get(name).unwrap();
        let reference = jiff::tz::TimeZone::tzif(name, data).unwrap();
        let zone = IanaZone::load(name).unwrap();
        for (known, labels) in [
            (
                "00010104T000000Z",
                ["00010101T000000", "00010102T120000", "00010103T235959"],
            ),
            (
                "99991228T000000Z",
                ["99991229T000000", "99991230T220001", "99991231T235959"],
            ),
        ] {
            let stamp = jiff::Timestamp::from_second(t(known).unix_seconds()).unwrap();
            let offset = reference.to_offset(stamp).seconds();
            for label in labels {
                let preview = zone.as_zone().preview(local(label));
                assert_eq!(
                    preview.map(|p| p.mapping()),
                    Ok(LocalMapping::Unique { offset }),
                    "{name} {label}"
                );
            }
        }
        zones += 1;
    }
    assert!(zones > 400, "{zones}");
}
