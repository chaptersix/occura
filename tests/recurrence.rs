#![cfg(feature = "recurrence")]
#[macro_use]
mod support;
use occura::recurrence::*;
fn t(s: &str) -> Instant {
    s.parse().unwrap()
}

#[test]
fn parsing() {
    let original = "rrule:count=2;freq=month\r\n ly;byday=-1fr\r\nDTSTART:20250131T000000Z\r\n";
    let s = Schedule::parse(original).unwrap();
    assert_eq!(s.source(), original);
    assert_eq!(
        s.rule().unwrap().source(),
        "count=2;freq=monthly;byday=-1fr"
    );
    for bad in [
        "FREQ=MONTHLY;BYDAY=0MO",
        "FREQ=WEEKLY;BYMONTHDAY=1",
        "FREQ=YEARLY;BYMONTH=0",
        "FREQ=DAILY;count=1;COUNT=3",
        "FREQ=DAILY;COUNT=1;UNTIL=20240201T000000Z",
        "FREQ=DAILY;INTERVAL=0",
        "COUNT=4",
        "FREQ=DAILY;BYDAY=Ä",
        "FREQ=YEARLY;BYMONTHDAY=32",
    ] {
        assert!(matches!(RRule::parse(bad), Err(Error::Invalid(_))), "{bad}");
    }
    assert!(matches!(
        RRule::parse("FREQ=DAILY;X-UNKNOWN=9"),
        Err(Error::Unsupported(_))
    ));
    assert!(Schedule::parse("DTSTART:20250101T090000Z\nRRULE:FREQ=WEEKLY;BYDAY=MO").is_err());
    assert!(Schedule::parse("RRULE:FREQ=MONTHLY").is_err());
    assert!(Schedule::parse(&"x".repeat(65537)).is_err());
}
#[test]
fn instants() {
    for s in [
        "00010101T000000Z",
        "19691231T235959Z",
        "20000229T100000Z",
        "99991231T235959Z",
    ] {
        let i = t(s);
        assert_eq!(i.to_string(), s);
        assert_eq!(Instant::from_unix(i.unix_seconds()), Ok(i));
    }
    assert_eq!(t("19700101T000000Z").unix_seconds(), 0);
    assert!(Instant::from_unix(i64::MAX).is_err());
    for s in [
        "20250229T010101Z",
        "20010202T240000Z",
        "00000101T000000Z",
        "20240101T000060Z",
    ] {
        assert!(s.parse::<Instant>().is_err());
    }
}

#[test]
fn utc_adapter_diagnostics() {
    let syntax = Error::Invalid(Reason::DateTimeSyntax);
    let basis = Error::Unsupported(Reason::ExpectedUtc);
    for n in [0, 1, 14, 16, 17, 255, 65_536] {
        let body = "0".repeat(n);
        assert_eq!(body.parse::<Instant>(), Err(basis.clone()));
        for suffix in ['Z', 'z'] {
            assert_eq!(
                format!("{body}{suffix}").parse::<Instant>(),
                Err(syntax.clone())
            );
        }
    }
    for (text, err) in [
        ("20000229t235960Ｚ", basis),
        ("20000229t2359éz", syntax),
        ("19000229T235960z", Error::Unsupported(Reason::LeapSecond)),
        ("19000229T235959Z", Error::Invalid(Reason::DateOrTime)),
    ] {
        assert_eq!(text.parse::<Instant>(), Err(err), "{text}");
    }
}

/// A date that is not eight digits, of any length. An UNTIL can be a date with
/// a time, so it has the fault of that.
#[test]
fn a_date_that_is_not_eight_digits() {
    let start = "DTSTART;VALUE=DATE:20240603";
    let syntax = Error::Invalid(Reason::DateSyntax);
    let error = |text: String| Schedule::parse(&text).unwrap_err();
    for date in [
        "2024060x",
        "x0240604",
        "2024 604",
        "+2024064",
        "202406é",
        "2024060",
        "202406040",
        "20240604T000000",
        "",
    ] {
        assert_eq!(
            error(format!("DTSTART;VALUE=DATE:{date}")),
            syntax,
            "{date}"
        );
        for name in ["DTEND", "RDATE", "EXDATE"] {
            let text = format!("{start}\n{name};VALUE=DATE:{date}");
            assert_eq!(error(text), syntax, "{name} {date}");
        }
        let list = format!("{start}\nEXDATE;VALUE=DATE:20240604,{date}");
        assert_eq!(error(list), syntax, "{date}");
    }
    let no_day = format!("{start}\nRDATE;VALUE=DATE:20240631");
    assert_eq!(error(no_day), Error::Invalid(Reason::DateOrTime));
    for until in ["2024060x", "2024060"] {
        let text = format!("{start}\nRRULE:FREQ=DAILY;UNTIL={until}");
        assert_eq!(error(text), Error::Invalid(Reason::DateTimeSyntax));
    }
}

#[test]
fn utc_lexical_boundaries() {
    // RFC 5545 §3.3.5 positive leap second. The preview profile rejects it.
    assert!(matches!(
        "19970630T235960Z".parse::<Instant>(),
        Err(Error::Unsupported(_))
    ));
    // RFC 5234 §2.3 case folding for the quoted literals in RFC 5545.
    for separator in ['T', 't'] {
        for suffix in ['Z', 'z'] {
            let input = format!("20000229{separator}235959{suffix}");
            assert_eq!(t(&input).to_string(), "20000229T235959Z");
        }
    }
    // Preserve the byte count, including substitutions across field boundaries.
    let token = "20000229T235959Z";
    for replacement in ["é", "３", "🕛"] {
        let width = replacement.len();
        for i in 0..=token.len() - width {
            let mut input = token.to_owned();
            input.replace_range(i..i + width, replacement);
            let result = input.parse::<Instant>();
            if i + width == token.len() {
                assert!(matches!(result, Err(Error::Unsupported(_))), "{input}");
            } else {
                assert!(matches!(result, Err(Error::Invalid(_))), "{input}");
            }
        }
    }
    for input in [
        "Z",
        "20000229T23595Z",
        "20000229T235959ZZ",
        "20000229T2359590Z",
    ] {
        assert!(matches!(input.parse::<Instant>(), Err(Error::Invalid(_))));
    }
    for input in ["", "20000229T235959", "20000229T235959Z\n"] {
        assert!(matches!(
            input.parse::<Instant>(),
            Err(Error::Unsupported(_))
        ));
    }
}

fn rule(start: &str, recur: &str) -> Schedule {
    Schedule::from_rule(t(start), RRule::parse(recur).unwrap()).unwrap()
}
fn dates(start: &str, recur: &str, expected: &[&str]) {
    let s = rule(start, recur);
    let p = s.compile().unwrap();
    let window = t(start)..t("99991231T235959Z");
    let page = p.between(window, Limits::default()).unwrap();
    assert_eq!(
        page.items,
        expected.iter().map(|v| t(v)).collect::<Vec<_>>(),
        "{recur}"
    );
    assert_eq!(page.more, None);
    for item in &page.items {
        assert!(p.matches(*item, 100000).unwrap());
    }
}
#[test]
fn calendar_vectors() {
    dates(
        "19970902T130000Z",
        "FREQ=WEEKLY;INTERVAL=2;BYDAY=TU,TH;COUNT=4",
        &[
            "19970902T130000Z",
            "19970904T130000Z",
            "19970916T130000Z",
            "19970918T130000Z",
        ],
    );
    dates(
        "20250131T090000Z",
        "FREQ=MONTHLY;COUNT=3",
        &["20250131T090000Z", "20250331T090000Z", "20250531T090000Z"],
    );
    dates(
        "20240229T090000Z",
        "FREQ=YEARLY;COUNT=3",
        &["20240229T090000Z", "20280229T090000Z", "20320229T090000Z"],
    );
    dates(
        "20250131T090000Z",
        "FREQ=MONTHLY;BYDAY=-1FR;COUNT=3",
        &["20250131T090000Z", "20250228T090000Z", "20250328T090000Z"],
    );
    dates(
        "20250131T090000Z",
        "FREQ=MONTHLY;BYMONTHDAY=-1;COUNT=3",
        &["20250131T090000Z", "20250228T090000Z", "20250331T090000Z"],
    );
    dates(
        "20250103T090000Z",
        "FREQ=YEARLY;BYDAY=1FR;BYMONTH=1,2;COUNT=3",
        &["20250103T090000Z", "20250207T090000Z", "20260102T090000Z"],
    );
    dates(
        "20250103T090000Z",
        "FREQ=YEARLY;BYDAY=1FR;COUNT=2",
        &["20250103T090000Z", "20260102T090000Z"],
    );
    dates(
        "20250101T090000Z",
        "FREQ=DAILY;INTERVAL=2;UNTIL=20250105T090000Z",
        &["20250101T090000Z", "20250103T090000Z", "20250105T090000Z"],
    );
}
#[test]
fn query_laws() {
    let s=Schedule::parse("DTSTART:20250101T090000Z\nRRULE:FREQ=DAILY;COUNT=3\nRDATE:20250102T090000Z,20250105T090000Z\nEXDATE:20250101T090000Z,20250102T090000Z").unwrap();
    let p = s.compile().unwrap();
    let (a, b, c, d) = (
        t("20250101T090000Z"),
        t("20250103T090000Z"),
        t("20250105T090000Z"),
        t("20250106T090000Z"),
    );
    assert_eq!(p.next(a, 10), Ok(Next::At(b)));
    assert_eq!(p.next(c, 10), Ok(Next::Exhausted));
    assert_eq!(p.matches(a, 10), Ok(false));
    let limits = Limits { items: 1, work: 20 };
    assert_eq!(
        p.between(a..c, limits),
        Ok(Page {
            items: vec![b],
            more: None
        })
    );
    assert_eq!(
        p.between(a..d, limits),
        Ok(Page {
            items: vec![b],
            more: Some(b)
        })
    );
    assert_eq!(
        p.resume(a..d, b, limits),
        Ok(Page {
            items: vec![c],
            more: None
        })
    );
    assert!(p.between(d..a, limits).is_err());
    assert_eq!(p.between(b..b, limits).unwrap().items, vec![]);
    assert_eq!(
        Schedule::default().compile().unwrap().next(a, 0),
        Ok(Next::KnownEmpty)
    );
    assert_eq!(
        Schedule::parse("DTSTART:20250101T090000Z\nEXDATE:20250101T090000Z")
            .unwrap()
            .compile()
            .unwrap()
            .next(a, 0),
        Ok(Next::KnownEmpty)
    );
}
#[test]
fn distant_seek_and_budget() {
    let a = t("80000101T000000Z");
    for freq in ["FREQ=DAILY", "FREQ=DAILY;COUNT=4000000"] {
        let s = rule("00010101T000000Z", freq);
        let p = s.compile().unwrap();
        assert_eq!(p.next(a, 1), Ok(Next::At(t("80000102T000000Z"))));
        assert_eq!(p.next(a, 0), Err(Error::BudgetExceeded));
        assert_eq!(p.next(t("99991231T235959Z"), 1), Ok(Next::Exhausted));
    }
    let s = rule("00010101T000000Z", "FREQ=MONTHLY;COUNT=10000");
    assert_kept!(
        s.compile().unwrap().next(a, 3),
        s.compile().unwrap().next(a, usize::MAX)
    );
}
#[test]
fn zoned_count_and_overlap() {
    let table = [
        Transition {
            at: t("20070311T070000Z"),
            offset: -14400,
        },
        Transition {
            at: t("20071104T060000Z"),
            offset: -18000,
        },
    ];
    let z = Zone::new("Test/NY", "2007", -18000, &table).unwrap();
    let s =
        Schedule::parse("DTSTART;TZID=Test/NY:20070310T023000\nRRULE:FREQ=DAILY;COUNT=3").unwrap();
    assert!(matches!(s.compile(), Err(Error::MissingZone)));
    let a = t("20070310T073000Z");
    let p = s.compile_in(z.clone(), PRE_TRANSITION).unwrap();
    assert_eq!(p.next(a, 10), Ok(Next::At(t("20070311T073000Z"))));
    let p = s.compile_in(z.clone(), LITERAL_CLOCK).unwrap();
    assert_eq!(p.next(a, 10), Ok(Next::At(t("20070312T063000Z"))));
    assert_eq!(
        p.next(t("20070312T063000Z"), 10),
        Ok(Next::At(t("20070313T063000Z")))
    );
    let s =
        Schedule::parse("DTSTART;TZID=Test/NY:20071103T013000\nRRULE:FREQ=DAILY;COUNT=2").unwrap();
    let p = s.compile_in(z.clone(), LITERAL_CLOCK).unwrap();
    let earlier = t("20071104T053000Z");
    let later = t("20071104T063000Z");
    assert_eq!(p.next(earlier, 10), Ok(Next::At(later)));
    assert_eq!(p.next(later, 10), Ok(Next::Exhausted));
    let s = Schedule::parse(
        "DTSTART;TZID=Test/NY:20071103T013000\nRRULE:FREQ=DAILY;UNTIL=20071104T053000Z",
    )
    .unwrap();
    assert_eq!(
        s.compile_in(z, LITERAL_CLOCK).unwrap().next(earlier, 10),
        Ok(Next::Exhausted)
    );
}
#[cfg(feature = "iana")]
#[test]
fn bundled_zones() {
    for (name, local, first, literal) in [
        (
            "America/New_York",
            "20070311T023000",
            "20070311T073000Z",
            None,
        ),
        (
            "Australia/Lord_Howe",
            "20241006T021500",
            "20241005T154500Z",
            None,
        ),
        (
            "America/Los_Angeles",
            "20201101T013000",
            "20201101T083000Z",
            Some("20201101T093000Z"),
        ),
        ("Pacific/Apia", "20111230T120000", "20111230T220000Z", None),
    ] {
        let z = IanaZone::load(name).unwrap();
        assert_eq!(z.as_zone().version(), "2026f");
        let s = Schedule::parse(&format!("DTSTART;TZID={name}:{local}")).unwrap();
        assert!(s
            .compile_in(z.as_zone(), PRE_TRANSITION)
            .unwrap()
            .matches(t(first), 1)
            .unwrap());
        let p = s.compile_in(z.as_zone(), LITERAL_CLOCK).unwrap();
        assert_eq!(
            p.next(t(first), 1),
            Ok(literal.map_or(Next::KnownEmpty, |v| Next::At(t(v))))
        );
    }
}

/// An independent chronological walk checks the date conversion pair
/// against conventional month lengths for an entire Gregorian cycle.
#[test]
fn cycle_roundtrip() {
    let mut seconds = t("18000101T000000Z").unix_seconds();
    for year in 1800..2200 {
        for month in 1..=12 {
            for day in 1..=occura::days_in_month(year, month).unwrap() {
                let value = format!("{year:04}{month:02}{day:02}T000000Z");
                assert_eq!(Instant::from_unix(seconds).unwrap().to_string(), value);
                assert_eq!(t(&value).unix_seconds(), seconds);
                seconds += 86400;
            }
        }
    }
    assert_eq!(seconds, t("22000101T000000Z").unix_seconds());
}

#[test]
fn generated_set_laws() {
    let start = t("20240101T080000Z");
    for frequency in ["DAILY", "WEEKLY", "MONTHLY", "YEARLY"] {
        for interval in [1, 2, 5] {
            for by in ["", ";BYDAY=MO,FR", ";BYMONTH=1,2,3"] {
                let text=format!("DTSTART:{start}\nRRULE:FREQ={frequency};INTERVAL={interval};COUNT=12{by}\nEXDATE:{start}\nRDATE:20240103T080000Z");
                let s = Schedule::parse(&text).unwrap();
                let p = s.compile().unwrap();
                let end = t("20260101T080000Z");
                let all = p.between(start..end, Limits::default()).unwrap();
                assert!(all.more.is_none());
                let mut a = start;
                for &hit in &all.items {
                    assert!(hit > a && hit < end);
                    assert_eq!(p.next(a, 10000), Ok(Next::At(hit)));
                    assert_eq!(p.matches(hit, 10000), Ok(true));
                    a = hit;
                }
                for n in [1, 2, 5] {
                    let limits = Limits {
                        items: n,
                        work: 10000,
                    };
                    let mut page = p.between(start..end, limits).unwrap();
                    let mut found = page.items;
                    while let Some(cursor) = page.more {
                        assert!(found.len() < all.items.len());
                        page = p.resume(start..end, cursor, limits).unwrap();
                        found.extend(page.items);
                    }
                    assert_eq!(all.items, found);
                }
            }
        }
    }
}
#[test]
fn sparse_and_adversarial() {
    let p = rule("20240101T000000Z", "FREQ=DAILY;INTERVAL=2147483647");
    assert_eq!(
        p.compile().unwrap().next(t("20240101T000000Z"), 1),
        Ok(Next::Exhausted)
    );
    let s = rule("20240101T000000Z", "FREQ=DAILY");
    let plan = s.compile().unwrap();
    let range = t("20240101T000000Z")..t("20240104T000000Z");
    assert_kept!(
        plan.between(range.clone(), Limits { items: 1, work: 1 }),
        plan.between(
            range.clone(),
            Limits {
                items: 1,
                work: usize::MAX
            }
        )
    );
    assert_eq!(
        plan.between(
            range,
            Limits {
                items: usize::MAX,
                work: 1
            }
        ),
        Err(Error::InputLimit)
    );
    assert!(matches!(
        Zone::new(
            "X",
            "v1",
            0,
            &[Transition {
                at: t("20240101T000000Z"),
                offset: 0
            }; 2]
        ),
        Err(Error::Invalid(_))
    ));
}

#[cfg(feature = "iana")]
#[test]
fn a_future_gap_must_not_hide_an_earlier_hit() {
    let schedule =
        Schedule::parse("DTSTART;TZID=America/New_York:20240309T023000\nRRULE:FREQ=DAILY").unwrap();
    let ny = IanaZone::load("America/New_York").unwrap();
    let policy = Policy {
        gap: Gap::Error,
        overlap: Overlap::Earlier,
        ..PRE_TRANSITION
    };
    let plan = schedule.compile_in(ny.as_zone(), policy).unwrap();
    let before = t("20240309T070000Z");
    let first = t("20240309T073000Z");
    assert_eq!(plan.next(before, 10), Ok(Next::At(first)));
    assert_eq!(plan.matches(first, 10), Ok(true));
    assert_eq!(plan.next(first, 10), Err(Error::MissingTime));
    assert_eq!(
        plan.next(t("20240310T090000Z"), 10),
        Ok(Next::At(t("20240311T063000Z")))
    );
}

#[test]
fn counted_grid_seek_respects_exact_edges_and_exclusions() {
    let start = t("20250201T090000Z");
    let second = t("20250201T090007Z");
    let last = t("20250201T090014Z");
    let s = Schedule::parse(
        "DTSTART:20250201T090000Z\nRRULE:FREQ=SECONDLY;INTERVAL=7;COUNT=3\nEXDATE:20250201T090007Z",
    )
    .unwrap();
    let p = s.compile().unwrap();
    assert_eq!(p.next(t("20250131T235959Z"), 1), Ok(Next::At(start)));
    assert_eq!(p.matches(start, 1), Ok(true));
    assert_eq!(p.matches(second, 1), Ok(false));
    assert_eq!(p.next(second, 1), Ok(Next::At(last)));
    assert_eq!(p.next(t("20250201T090013Z"), 1), Ok(Next::At(last)));
    assert_eq!(p.next(last, 0), Ok(Next::Exhausted));
    assert_eq!(p.matches(t("20250201T090021Z"), 0), Ok(false));
}

#[cfg(feature = "iana")]
#[test]
fn plain_grid_matches_explicit_clock_through_zone_transitions() {
    for (name, local, start) in [
        ("America/New_York", "20240309T023000", "20240310T065900Z"),
        ("America/New_York", "20241102T013000", "20241103T052900Z"),
        ("Australia/Lord_Howe", "20241005T021500", "20241005T152900Z"),
        ("Pacific/Apia", "20111229T120000", "20111230T095900Z"),
    ] {
        let zone = IanaZone::load(name).unwrap();
        let at = t(start);
        let end = Instant::from_unix(at.unix_seconds() + 10 * 86400).unwrap();
        for freq in ["MINUTELY", "HOURLY", "DAILY", "WEEKLY"] {
            let source =
                format!("DTSTART;TZID={name}:{local}\nRRULE:FREQ={freq};COUNT=5000;WKST=SU");
            let direct = Schedule::parse(&source).unwrap();
            // Explicit second zero reproduces the inherited clock using
            // the generic product, including for skipped or repeated labels.
            let generic = Schedule::parse(&format!("{source};BYSECOND=0")).unwrap();
            for policy in [
                PRE_TRANSITION,
                LITERAL_CLOCK,
                Policy {
                    gap: Gap::Error,
                    overlap: Overlap::Error,
                    ..PRE_TRANSITION
                },
            ] {
                let a = direct.compile_in(zone.as_zone(), policy).unwrap();
                let b = generic.compile_in(zone.as_zone(), policy).unwrap();
                let page = |plan: &Plan, work| plan.between(at..end, Limits { items: 2, work });
                let budgets = [0, 1, 2, 3, 25, 5000];
                support::assert_agree(budgets, &source, |w| a.next(at, w), |w| b.next(at, w));
                support::assert_agree(budgets, &source, |w| page(&a, w), |w| page(&b, w));
            }
        }
    }
}

#[cfg(feature = "iana")]
#[test]
fn zoned_dense_seek_answers_for_one_unit() {
    // The unfiltered plan and the explicit clock produce the same local
    // labels. Only the second scans the conservative envelope.
    for name in ["America/New_York", "Asia/Kathmandu", "Australia/Lord_Howe"] {
        let zone = IanaZone::load(name).unwrap();
        for (freq, interval, field) in [
            ("MINUTELY", 1, "BYSECOND=17"),
            ("MINUTELY", 17, "BYSECOND=17"),
            ("HOURLY", 3, "BYMINUTE=23"),
        ] {
            let source = format!(
                "DTSTART;TZID={name}:19900101T012317\nRRULE:FREQ={freq};INTERVAL={interval}"
            );
            let direct = Schedule::parse(&source).unwrap();
            let generic = Schedule::parse(&format!("{source};{field}")).unwrap();
            let a = direct.compile_in(zone.as_zone(), LITERAL_CLOCK).unwrap();
            let b = generic.compile_in(zone.as_zone(), LITERAL_CLOCK).unwrap();
            for start in [
                "20500101T090000Z",
                "20240310T065959Z",
                "20241103T055959Z",
                "20241005T152959Z",
            ] {
                let at = t(start);
                let case = format!("{source} {start}");
                let budgets = (0..=8).chain([100, 1000, 3000]);
                support::assert_agree(budgets, &case, |w| a.next(at, w), |w| b.next(at, w));
                // The shortcut computes the answer without a scan.
                assert_eq!(a.next(at, 1), b.next(at, 3000), "{case}");
            }
        }
    }
}

#[cfg(feature = "iana")]
#[test]
fn secondly_zone_skip_costs_one_unit() {
    let zone = IanaZone::load("America/New_York").unwrap();
    let s = Schedule::parse("DTSTART;TZID=America/New_York:19900101T090000\nRRULE:FREQ=SECONDLY")
        .unwrap();
    let p = s.compile_in(zone.as_zone(), PRE_TRANSITION).unwrap();
    let after = t("20500101T090000Z");
    assert_eq!(p.next(after, 1), Ok(Next::At(t("20500101T090001Z"))));
}

#[cfg(feature = "iana")]
#[test]
fn counted_zone_stops_at_quota() {
    let zone = IanaZone::load("America/New_York").unwrap();
    let at = t("20240315T130000Z");
    // Seven nominal daily labels through March 15, crossing spring DST.
    // The eighth is the first after the cursor.
    for (count, result) in [
        (3, Next::Exhausted),
        (7, Next::Exhausted),
        (8, Next::At(t("20240316T130000Z"))),
        (9, Next::At(t("20240316T130000Z"))),
        (99, Next::At(t("20240316T130000Z"))),
    ] {
        let source = format!(
            "DTSTART;TZID=America/New_York:20240309T090000\nRRULE:FREQ=DAILY;COUNT={count}"
        );
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile_in(zone.as_zone(), PRE_TRANSITION).unwrap();
        let result = Ok(result);
        for work in 0..=10 {
            assert_outcome!(plan.next(at, work), result, enough: work >= 9);
        }
    }
}

#[cfg(feature = "iana")]
#[test]
fn counted_dense_matches_explicit_clock_across_offset_changes() {
    for (name, seed, after) in [
        ("America/New_York", "20240308T023000", "20240320T100000Z"),
        ("Australia/Lord_Howe", "20240405T014500", "20240420T000000Z"),
        ("Pacific/Apia", "20111226T090000", "20120110T000000Z"),
    ] {
        let zone = IanaZone::load(name).unwrap();
        for count in 1..=24 {
            let source = format!("DTSTART;TZID={name}:{seed}\nRRULE:FREQ=DAILY;COUNT={count}");
            let direct = Schedule::parse(&source).unwrap();
            let explicit = Schedule::parse(&format!("{source};BYSECOND=0")).unwrap();
            for policy in [PRE_TRANSITION, LITERAL_CLOCK] {
                let a = direct.compile_in(zone.as_zone(), policy).unwrap();
                let b = explicit.compile_in(zone.as_zone(), policy).unwrap();
                let cursor = t(after);
                let case = format!("{source} {policy:?}");
                support::assert_agree(0..=25, &case, |w| a.next(cursor, w), |w| b.next(cursor, w));
            }
        }
    }
}

#[cfg(feature = "iana")]
#[test]
fn counted_zone_skip_matches_generic_at_any_budget() {
    // Listing every month keeps the same candidates but disables the skip.
    // Starts sit in the spring gap, the autumn fold and an ordinary day.
    let all = ";BYMONTH=1,2,3,4,5,6,7,8,9,10,11,12";
    for (name, local, start) in [
        ("America/New_York", "20240303T023000", "20240303T073000Z"),
        ("America/New_York", "20241027T013000", "20241027T053000Z"),
        ("Australia/Lord_Howe", "20240401T014500", "20240331T144500Z"),
        ("Pacific/Apia", "20111226T120000", "20111226T220000Z"),
    ] {
        let zone = IanaZone::load(name).unwrap();
        let first = t(start);
        let at = |days: i64| Instant::from_unix(first.unix_seconds() + days * 86400).unwrap();
        for (rule, step) in [
            ("FREQ=DAILY", 1),
            ("FREQ=HOURLY;INTERVAL=7", 1),
            ("FREQ=DAILY;BYDAY=MO,TU,SU", 1),
            ("FREQ=DAILY;BYMINUTE=0,30,45", 1),
            ("FREQ=WEEKLY;BYDAY=MO,TU,WE,TH,FR,SA,SU", 7),
            ("FREQ=WEEKLY;INTERVAL=2", 14),
            ("FREQ=MONTHLY", 31),
        ] {
            for count in [1, 2, 7, 8, 9, 15, 60] {
                for periods in [0, 1, 2, 3, 9] {
                    let lo = at(periods * step);
                    let dates =
                        format!("\nEXDATE;TZID={name}:{local}\nRDATE;TZID={name}:20240601T120000");
                    let a = format!("DTSTART;TZID={name}:{local}\nRRULE:{rule};COUNT={count}");
                    let fast = Schedule::parse(&format!("{a}{dates}")).unwrap();
                    let slow = Schedule::parse(&format!("{a}{all}{dates}")).unwrap();
                    for policy in [PRE_TRANSITION, LITERAL_CLOCK] {
                        let fast = fast.compile_in(zone.as_zone(), policy);
                        let slow = slow.compile_in(zone.as_zone(), policy);
                        // A literal start inside the gap is rejected by both.
                        let (Ok(fast), Ok(slow)) = (&fast, &slow) else {
                            assert_eq!(fast.as_ref().err(), slow.as_ref().err());
                            continue;
                        };
                        let window = lo..at((periods + 2) * step);
                        let case = format!("{a} {periods}");
                        let budgets = || (0..=10).chain([15, 20, 30, 40, 64, 100, 400]);
                        let page = |plan: &Plan, work| {
                            plan.between(window.clone(), Limits { items: 2, work })
                        };
                        support::assert_agree(
                            budgets(),
                            &case,
                            |w| fast.next(lo, w),
                            |w| slow.next(lo, w),
                        );
                        support::assert_agree(
                            budgets(),
                            &case,
                            |w| fast.matches(lo, w),
                            |w| slow.matches(lo, w),
                        );
                        support::assert_agree(
                            budgets(),
                            &case,
                            |w| page(fast, w),
                            |w| page(slow, w),
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn fragment_reasons_name_the_problem() {
    let start = "DTSTART:20240105T090000Z\n";
    // The property name decides before its value or parameters are read.
    for line in [
        "SUMMARY:x",
        "EXRULE:FREQ=DAILY;COUNT=3",
        "BEGIN:VEVENT",
        "FOO:20240105T090000Z",
        "FOO;X=\"a:b\":20240105T090000Z",
    ] {
        for text in [line.to_string(), format!("{start}{line}")] {
            assert_eq!(
                Schedule::parse(&text).unwrap_err(),
                Error::Unsupported(Reason::Property),
                "{text}"
            );
        }
    }
    for (line, error) in [
        (":x", Error::Invalid(Reason::ContentLine)),
        ("RRULE", Error::Invalid(Reason::ContentLine)),
        (
            "RRULE;X=1:FREQ=DAILY",
            Error::Unsupported(Reason::Parameter),
        ),
        (
            "RRULE:FREQ=DAILY;COUNT=2 ",
            Error::Invalid(Reason::RuleWhitespace),
        ),
        (
            "RRULE:FREQ=DAILY; COUNT=2",
            Error::Unsupported(Reason::RulePart),
        ),
        ("RRULE:FREQ=DAILY;BYDAY=TU", Error::Unsynchronized),
        (
            "EXDATE;VALUE=PERIOD:20240105T090000Z/PT1H",
            Error::Unsupported(Reason::ValueType),
        ),
        (
            "RDATE;VALUE=PERIOD:20240105T090000Z",
            Error::Invalid(Reason::ValueType),
        ),
        (
            "RRULE:FREQ=DAILY\nRRULE:FREQ=DAILY",
            Error::Unsupported(Reason::MultipleRules),
        ),
    ] {
        assert_eq!(
            Schedule::parse(&format!("{start}{line}")).unwrap_err(),
            error,
            "{line}"
        );
    }
    let rule = RRule::parse("FREQ=DAILY;BYDAY=TU").unwrap();
    assert_eq!(
        Schedule::from_rule(t("20240105T090000Z"), rule).unwrap_err(),
        Error::Unsynchronized
    );
    assert_eq!(
        Error::Invalid(Reason::RuleWhitespace).to_string(),
        "invalid: whitespace in RECUR"
    );
}

// docs/engine.md caps a fragment at 65,536 bytes. A constructor must not
// return a schedule whose source() the parser then refuses.
#[test]
fn from_rule_source_limit() {
    let start = t("20250101T090000Z");
    // "DTSTART:20250101T090000Z\r\n" is 26 bytes, "RRULE:" 6 and the final
    // CRLF 2, so the largest rule that fits has 65,536 - 34 = 65,502 bytes.
    let rule = |len: usize| {
        let head = "FREQ=DAILY;COUNT=";
        let text = format!("{head}{}3", "0".repeat(len - head.len() - 1));
        assert_eq!(text.len(), len);
        RRule::parse(&text).unwrap()
    };
    let fits = Schedule::from_rule(start, rule(65_502)).unwrap();
    assert_eq!(fits.source().len(), 65_536);
    assert!(Schedule::parse(fits.source()).is_ok());
    assert_eq!(
        Schedule::from_rule(start, rule(65_503)).unwrap_err(),
        Error::InputLimit
    );
}

#[test]
fn fragment_layout() {
    // Only the empty string is the empty set.
    assert_eq!(Schedule::parse("").unwrap().source(), "");
    for blank in ["\n", "\r\n\r\n"] {
        assert_eq!(
            Schedule::parse(blank).unwrap_err(),
            Error::Invalid(Reason::MissingStart)
        );
    }
    let zoned = |name: &str| Basis::Zoned(name.into());
    for (text, basis) in [
        ("DTSTART:20240105T0900\n 00Z", Basis::Utc),
        ("DTSTART:20240105T0900\n\t00Z\n\n", Basis::Utc),
        ("\r\n\nDTSTART:20240105T0900\r\n\t00Z", Basis::Utc),
        (
            "DTSTART;TZID=\"America/New_York\":20240105T090000",
            zoned("America/New_York"),
        ),
        (
            "DTSTART;TZID=\"a:b;c,d e\";VALUE=DATE-TIME:20240105T090000\nRDATE;TZID=\"a:b;c,d e\":20240106T090000",
            zoned("a:b;c,d e"),
        ),
        // Quoting does not change the identity.
        (
            "DTSTART;TZID=\"Test\":20240105T090000\nEXDATE;TZID=Test:20240105T090000",
            zoned("Test"),
        ),
    ] {
        let s = Schedule::parse(text).unwrap();
        assert_eq!((s.basis(), s.source()), (&basis, text));
    }
    for (header, error) in [
        ("TZID=\"\"", Error::Invalid(Reason::EmptyParameter)),
        ("TZID=\"Test", Error::Invalid(Reason::ContentLine)),
        ("TZID=Te\"st\"", Error::Invalid(Reason::ParameterQuotes)),
        ("TZID=\"Te\"s\"t\"", Error::Invalid(Reason::ParameterQuotes)),
        ("VALUE=\"DATE\"", Error::Unsupported(Reason::ValueType)),
    ] {
        let text = format!("DTSTART;{header}:20240105T090000");
        assert_eq!(Schedule::parse(&text).unwrap_err(), error, "{text}");
    }
    // One fold removes one line break and one blank. Removing it must not
    // create another fold.
    assert!(Schedule::parse("DTSTART:20240105T0900\r\n\r\n \t00Z").is_err());
}

#[test]
fn sub_daily_labels_merge_or_vanish_at_dst_changes() {
    let changes = [
        Transition {
            at: t("20240310T070000Z"),
            offset: -4 * 3600,
        },
        Transition {
            at: t("20241103T060000Z"),
            offset: -5 * 3600,
        },
    ];
    #[cfg_attr(not(feature = "iana"), allow(unused_mut))]
    let mut zones = vec![Zone::new("America/New_York", "table", -5 * 3600, &changes).unwrap()];
    #[cfg(feature = "iana")]
    let iana = IanaZone::load("America/New_York").unwrap();
    #[cfg(feature = "iana")]
    zones.push(iana.as_zone());
    for (source, end, expected) in [
        (
            "DTSTART;TZID=America/New_York:20240310T010000\nRRULE:FREQ=MINUTELY;INTERVAL=30;COUNT=6",
            "20240311T000000Z",
            ["20240310T060000Z", "20240310T063000Z", "20240310T070000Z", "20240310T073000Z"],
        ),
        (
            "DTSTART;TZID=America/New_York:20241102T230000\nRRULE:FREQ=HOURLY",
            "20241103T080000Z",
            ["20241103T030000Z", "20241103T040000Z", "20241103T050000Z", "20241103T070000Z"],
        ),
    ] {
        let schedule = Schedule::parse(source).unwrap();
        for zone in &zones {
            let plan = schedule.compile_in(zone.clone(), PRE_TRANSITION).unwrap();
            let page = plan
                .between(t("20240310T000000Z")..t(end), Limits::default())
                .unwrap();
            assert_eq!(page.items, expected.map(t), "{source}");
            assert_eq!(page.more, None);
        }
    }
}

fn new_york_2024() -> [Transition; 2] {
    [("20240310T070000Z", -4), ("20241103T060000Z", -5)].map(|(at, hours)| Transition {
        at: t(at),
        offset: hours * 3600,
    })
}

fn new_york(rule: &str) -> Schedule {
    Schedule::parse(&format!("DTSTART;TZID=America/New_York:{rule}")).unwrap()
}

/// Run a check against the caller table and, if enabled, the IANA zone.
fn in_new_york(check: impl Fn(Zone)) {
    let changes = new_york_2024();
    check(Zone::new("America/New_York", "table", -5 * 3600, &changes).unwrap());
    #[cfg(feature = "iana")]
    check(IanaZone::load("America/New_York").unwrap().as_zone());
}

#[test]
fn elapsed_sub_daily_rules_keep_every_instant() {
    for (source, expected) in [
        (
            "20240310T010000\nRRULE:FREQ=MINUTELY;INTERVAL=30;COUNT=6",
            "0310T06 0310T0630 0310T07 0310T0730 0310T08 0310T0830",
        ),
        (
            "20241102T230000\nRRULE:FREQ=HOURLY;COUNT=5",
            "1103T03 1103T04 1103T05 1103T06 1103T07",
        ),
        (
            "20241102T230000\nRRULE:FREQ=HOURLY;UNTIL=20241103T070000Z",
            "1103T03 1103T04 1103T05 1103T06 1103T07",
        ),
        // The start may be a label the change skips or repeats.
        ("20240310T023000\nRRULE:FREQ=HOURLY;COUNT=2", "0310T0730 0310T0830"),
        ("20241103T013000\nRRULE:FREQ=HOURLY;COUNT=2", "1103T0530 1103T0630"),
        // BY parts test the reading at each instant.
        ("20241103T010000\nRRULE:FREQ=HOURLY;BYHOUR=1;COUNT=3", "1103T05 1103T06 1104T06"),
        (
            "20240309T020000\nRRULE:FREQ=HOURLY;BYHOUR=2,3;BYSETPOS=-1;COUNT=4",
            "0309T07 0309T08 0310T07 0311T06",
        ),
        // The reading at the start is 03:30, so the start is not selected.
        ("20240310T023000\nRRULE:FREQ=HOURLY;BYHOUR=2;COUNT=1", "0311T0630"),
        // Explicit dates resolve as before.
        (
            "20241103T000000\nRRULE:FREQ=HOURLY;COUNT=4\nRDATE;TZID=America/New_York:20241103T013000\nEXDATE;TZID=America/New_York:20241103T010000",
            "1103T04 1103T0530 1103T06 1103T07",
        ),
    ] {
        let expected: Vec<_> = expected
            .split(' ')
            .map(|s| t(&format!("2024{s:0<11}Z")))
            .collect();
        let schedule = new_york(source);
        in_new_york(|zone| {
            let plan = schedule.compile_in(zone.clone(), PRE_TRANSITION.elapsed()).unwrap();
            let window = t("20240101T000000Z")..t("20250101T000000Z");
            let page = plan.between(window.clone(), Limits::default()).unwrap();
            assert_eq!((page.items, page.more), (expected.clone(), None), "{source}");
            let mut cursor = window.start;
            for (i, &x) in expected.iter().enumerate() {
                assert_eq!(plan.next(cursor, 1000), Ok(Next::At(x)), "{source}");
                assert_eq!(plan.matches(x, 1000), Ok(true), "{source}");
                let one = Limits { items: 1, work: 1000 };
                let page = plan.resume(window.clone(), cursor, one).unwrap();
                let more = (i + 1 < expected.len()).then_some(x);
                assert_eq!((page.items, page.more), (vec![x], more), "{source}");
                cursor = x;
            }
            assert_eq!(plan.next(cursor, 1000), Ok(Next::Exhausted), "{source}");
            assert_eq!(plan.matches(t("20241103T064500Z"), 1000), Ok(false));
            let context = Context::new(zone, Profile::Rfc5545V1).with_sub_daily(SubDaily::Elapsed);
            assert_eq!(context.policy(), PRE_TRANSITION.elapsed());
            assert_eq!(context.compile(&schedule).unwrap().between(window.clone(), Limits::default()).unwrap().items, expected);
            let set = RecurrenceSet::new().include(plan);
            assert_eq!(set.between(window, Limits::default()).unwrap().items, expected);
        });
    }
}

#[test]
fn elapsed_steps_stay_even_across_both_changes() {
    let schedule = new_york("20240101T000000\nRRULE:FREQ=HOURLY;INTERVAL=2");
    in_new_york(|zone| {
        let plan = schedule.compile_in(zone, PRE_TRANSITION.elapsed()).unwrap();
        let limits = Limits {
            items: 5000,
            work: 5000,
        };
        let page = plan
            .between(t("20240101T000000Z")..t("20250101T000000Z"), limits)
            .unwrap();
        assert_eq!(page.items.len(), (366 * 24 - 5usize).div_ceil(2));
        assert!(page
            .items
            .windows(2)
            .all(|w| w[1].unix_seconds() - w[0].unix_seconds() == 7200));
    });
}

#[test]
fn literal_clock_keeps_every_instant_but_counts_labels() {
    for (source, count, end) in [
        (
            "20240310T010000\nRRULE:FREQ=MINUTELY;INTERVAL=30;COUNT=6",
            6,
            "20240310T083000Z",
        ),
        (
            "20241102T230000\nRRULE:FREQ=HOURLY;COUNT=5",
            6,
            "20241103T080000Z",
        ),
    ] {
        let schedule = new_york(source);
        in_new_york(|zone| {
            let plan = schedule.compile_in(zone, LITERAL_CLOCK).unwrap();
            let page = plan
                .between(
                    t("20240101T000000Z")..t("20250101T000000Z"),
                    Limits::default(),
                )
                .unwrap();
            assert_eq!(page.items.len(), count);
            assert_eq!(page.items.last(), Some(&t(end)));
        });
    }
}

#[test]
fn elapsed_mode_refuses_undefined_combinations() {
    let finer = Error::Unsupported(Reason::ElapsedSelector);
    let instant = Error::Unsupported(Reason::ElapsedInstant);
    let elapsed = PRE_TRANSITION.elapsed();
    let literal = LITERAL_CLOCK.elapsed();
    in_new_york(|zone| {
        for (source, policy, error) in [
            (
                "20240309T010000\nRRULE:FREQ=HOURLY;BYMINUTE=0,30",
                elapsed,
                &finer,
            ),
            (
                "20240309T010000\nRRULE:FREQ=HOURLY;BYSECOND=0",
                elapsed,
                &finer,
            ),
            (
                "20240309T010000\nRRULE:FREQ=MINUTELY;BYSECOND=0,30",
                elapsed,
                &finer,
            ),
            // LITERAL_CLOCK gives these starts no instant and two instants.
            ("20240310T023000\nRRULE:FREQ=HOURLY", literal, &instant),
            ("20241103T013000\nRRULE:FREQ=HOURLY", literal, &instant),
        ] {
            let schedule = new_york(source);
            assert_eq!(
                schedule.compile_in(zone.clone(), policy).unwrap_err(),
                *error,
                "{source}"
            );
        }
        for source in [
            "20240309T010000\nRRULE:FREQ=SECONDLY;INTERVAL=1800;BYMINUTE=0,30;BYSECOND=0",
            "20240309T010000\nRRULE:FREQ=MINUTELY;INTERVAL=30;BYMINUTE=0,30",
            "20240309T010000\nRRULE:FREQ=HOURLY",
        ] {
            assert!(
                new_york(source).compile_in(zone.clone(), literal).is_ok(),
                "{source}"
            );
        }
        // Slower rules keep their labels, including finer BY parts.
        let daily = new_york("20240309T023000\nRRULE:FREQ=DAILY;BYMINUTE=0,30;COUNT=6");
        let all = |policy| {
            let plan = daily.compile_in(zone.clone(), policy).unwrap();
            plan.between(
                t("20240101T000000Z")..t("20250101T000000Z"),
                Limits::default(),
            )
        };
        assert_eq!(all(elapsed), all(PRE_TRANSITION));
        assert_eq!(all(literal), all(LITERAL_CLOCK));
    });
}

#[test]
fn elapsed_floating_until_is_an_instant() {
    // 01:30 names 05:30 UTC here, so the repeated hour is past the bound.
    let schedule = |until| {
        let text =
            format!("DTSTART:20241103T000000\nRRULE:FREQ=MINUTELY;INTERVAL=30;UNTIL={until}");
        Schedule::parse(&text).unwrap()
    };
    let bounded = schedule("20241103T013000");
    let gap = Schedule::parse("DTSTART:20240310T010000\nRRULE:FREQ=HOURLY;UNTIL=20240310T023000");
    let gap = gap.unwrap();
    in_new_york(|zone| {
        let plan = bounded
            .compile_in(zone.clone(), PRE_TRANSITION.elapsed())
            .unwrap();
        let last = t("20241103T053000Z");
        assert_eq!(plan.matches(last, 10), Ok(true));
        assert_eq!(plan.next(last, 10), Ok(Next::Exhausted));
        let plan = gap
            .compile_in(zone.clone(), PRE_TRANSITION.elapsed())
            .unwrap();
        assert_eq!(
            plan.next(t("20240310T060000Z"), 10),
            Ok(Next::At(t("20240310T070000Z")))
        );
        assert_eq!(plan.next(t("20240310T070000Z"), 10), Ok(Next::Exhausted));
        for schedule in [&bounded, &gap] {
            assert_eq!(
                schedule
                    .compile_in(zone.clone(), LITERAL_CLOCK.elapsed())
                    .unwrap_err(),
                Error::Unsupported(Reason::ElapsedInstant)
            );
        }
    });
}

#[test]
fn elapsed_queries_stay_within_the_work_budget() {
    let after = t("20340101T000000Z");
    let far = t("90000101T000000Z");
    let elapsed = PRE_TRANSITION.elapsed();
    in_new_york(|zone| {
        // A plain rule computes its rank, also with COUNT and a late page.
        for rule in [
            "SECONDLY",
            "SECONDLY;COUNT=2147483647",
            "HOURLY;COUNT=99999999",
        ] {
            let schedule = new_york(&format!("20240310T010000\nRRULE:FREQ={rule}"));
            let plan = schedule.compile_in(zone.clone(), elapsed).unwrap();
            assert_eq!(plan.next(after, 0), Err(Error::BudgetExceeded));
            assert!(matches!(plan.next(after, 1), Ok(Next::At(_))));
            let page = plan
                .between(after..far, Limits { items: 3, work: 4 })
                .unwrap();
            assert_eq!(page.items.len(), 3);
            assert!(page.more.is_some());
        }
        // Filtered rules charge every step they inspect.
        let schedule = new_york("20240310T010000\nRRULE:FREQ=SECONDLY;BYMONTH=3");
        let plan = schedule.compile_in(zone.clone(), elapsed).unwrap();
        // The next March is 26 million steps away.
        assert_outcome!(
            plan.next(t("20240501T000000Z"), 100_000),
            Ok(Next::At(t("20250301T050000Z"))),
            enough: false
        );
        assert_eq!(plan.matches(t("20250301T120000Z"), 1), Ok(true));
        // The ninth 01:00 is 191 hours after the first.
        let schedule = new_york("20240310T010000\nRRULE:FREQ=HOURLY;BYHOUR=1;COUNT=9");
        let plan = schedule.compile_in(zone, elapsed).unwrap();
        assert_eq!(plan.next(far, 192), Ok(Next::Exhausted));
        assert_kept!(plan.next(far, 191), plan.next(far, usize::MAX));
    });
}

#[test]
fn cron_ignores_the_sub_daily_mode() {
    use occura::recurrence::cron::{Cron, Dialect};
    let cron = Cron::parse(Dialect::Vixie, "*/30 * * * *").unwrap();
    in_new_york(|zone| {
        let window = t("20241103T040000Z")..t("20241103T080000Z");
        let all = |policy| {
            let plan = cron.compile_in(zone.clone(), Some(policy)).unwrap();
            plan.between(window.clone(), Limits::default()).unwrap()
        };
        assert_eq!(all(PRE_TRANSITION.elapsed()), all(PRE_TRANSITION));
        assert_eq!(all(LITERAL_CLOCK.elapsed()), all(LITERAL_CLOCK));
    });
}

#[test]
fn a_plan_reports_its_zone_snapshot() {
    let utc = Schedule::parse("DTSTART:20250101T000000Z").unwrap();
    assert_eq!(utc.compile().unwrap().snapshot(), None);
    let local = Schedule::parse("DTSTART;TZID=Test:20250101T000000").unwrap();
    for version in ["v1", "v2"] {
        let zone = Zone::new("Test", version, 0, &[]).unwrap();
        let plan = local.compile_in(zone, PRE_TRANSITION).unwrap();
        assert_eq!(plan.snapshot(), Some(version));
    }
}
