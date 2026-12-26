#![cfg(feature = "recurrence")]
#[macro_use]
mod support;
use occura::recurrence::*;
fn t(s: &str) -> Instant {
    s.parse().unwrap()
}
fn check(seed: &str, rule: &str, expected: &[&str]) {
    let s = Schedule::parse(&format!("DTSTART:{seed}\r\nRRULE:{rule}")).unwrap();
    let p = s.compile().unwrap();
    let result = p
        .between(t(seed)..t("99991231T235959Z"), Limits::default())
        .unwrap();
    let values = expected.iter().map(|v| t(v)).collect::<Vec<_>>();
    assert_eq!(result.items, values, "{rule}");
    for pair in values.windows(2) {
        assert_eq!(p.next(pair[0], 100000), Ok(Next::At(pair[1])));
        assert_eq!(p.matches(pair[1], 100000), Ok(true));
    }
}
// RFC 5545 §3.8.5.3 projected into UTC, preserving the example's nominal dates.
#[test]
fn week_start() {
    check(
        "19970805T090000Z",
        "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=MO",
        &[
            "19970805T090000Z",
            "19970810T090000Z",
            "19970819T090000Z",
            "19970824T090000Z",
        ],
    );
    check(
        "19970805T090000Z",
        "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=SU",
        &[
            "19970805T090000Z",
            "19970817T090000Z",
            "19970819T090000Z",
            "19970831T090000Z",
        ],
    );
}
#[test]
fn positions() {
    check(
        "19970904T090000Z",
        "FREQ=MONTHLY;COUNT=3;BYDAY=TU,WE,TH;BYSETPOS=3",
        &["19970904T090000Z", "19971007T090000Z", "19971106T090000Z"],
    );
    check(
        "19970929T090000Z",
        "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-2;COUNT=4",
        &[
            "19970929T090000Z",
            "19971030T090000Z",
            "19971127T090000Z",
            "19971230T090000Z",
        ],
    );
    let s = Schedule::parse(
        "DTSTART:20250101T090000Z\nRRULE:FREQ=MONTHLY;BYMONTHDAY=1,31;BYSETPOS=1,-1",
    )
    .unwrap();
    let p = s.compile().unwrap();
    assert_eq!(
        p.next(t("20250112T090000Z"), 10),
        Ok(Next::At(t("20250131T090000Z")))
    );
    assert_eq!(
        p.between(
            t("20250201T000000Z")..t("20250301T000000Z"),
            Limits::default()
        )
        .unwrap()
        .items,
        vec![t("20250201T090000Z")]
    );
}
#[test]
fn annual() {
    check(
        "20231231T060000Z",
        "FREQ=YEARLY;BYYEARDAY=-1,366;COUNT=3",
        &["20231231T060000Z", "20241231T060000Z", "20251231T060000Z"],
    );
    check(
        "20191230T090000Z",
        "FREQ=YEARLY;BYWEEKNO=1;BYDAY=MO;COUNT=3",
        &["20191230T090000Z", "20210104T090000Z", "20220103T090000Z"],
    );
    check(
        "20201228T090000Z",
        "FREQ=YEARLY;BYWEEKNO=-1;BYDAY=MO;COUNT=2",
        &["20201228T090000Z", "20211227T090000Z"],
    );
}
#[test]
fn clock() {
    check(
        "19970902T090000Z",
        "FREQ=MINUTELY;INTERVAL=90;COUNT=4",
        &[
            "19970902T090000Z",
            "19970902T103000Z",
            "19970902T120000Z",
            "19970902T133000Z",
        ],
    );
    check(
        "20241231T235959Z",
        "FREQ=SECONDLY;INTERVAL=2;COUNT=2",
        &["20241231T235959Z", "20250101T000001Z"],
    );
    check(
        "20250101T092030Z",
        "FREQ=HOURLY;BYMINUTE=20,40;BYSECOND=30,45;COUNT=5",
        &[
            "20250101T092030Z",
            "20250101T092045Z",
            "20250101T094030Z",
            "20250101T094045Z",
            "20250101T102030Z",
        ],
    );
    check(
        "20250101T092000Z",
        "FREQ=DAILY;BYHOUR=9,16;BYMINUTE=0,20,40;BYSETPOS=2,-1;COUNT=3",
        &["20250101T092000Z", "20250101T164000Z", "20250102T092000Z"],
    );
}
#[test]
fn grammar() {
    for bad in [
        "FREQ=DAILY;BYSETPOS=1",
        "FREQ=YEARLY;BYWEEKNO=1;BYDAY=1MO",
        "FREQ=MONTHLY;BYYEARDAY=3",
        "FREQ=DAILY;BYHOUR=24",
        "FREQ=WEEKLY;BYWEEKNO=1",
        "FREQ=YEARLY;BYWEEKNO=0",
        "FREQ=YEARLY;BYYEARDAY=-367",
        "FREQ=DAILY;BYSECOND=-1",
        "FREQ=HOURLY;BYDAY=1MO",
        "FREQ=WEEKLY;WKST=+1MO",
        "FREQ=YEARLY;BYMONTH=1;BYSETPOS=0",
    ] {
        assert!(matches!(RRule::parse(bad), Err(Error::Invalid(_))), "{bad}");
    }
    assert!(matches!(
        RRule::parse("FREQ=DAILY;BYSECOND=60"),
        Err(Error::Unsupported(_))
    ));
    assert!(Schedule::parse(
        "DTSTART:20250101T090000Z\nRRULE:FREQ=MONTHLY;BYMONTHDAY=1,2;BYSETPOS=2"
    )
    .is_err());
}

#[test]
fn civil_bounds() {
    let east = Zone::new("east", "test", 7200, &[]).unwrap();
    let west = Zone::new("west", "test", -18000, &[]).unwrap();
    let s =
        Schedule::parse("DTSTART:20250227T090000\nRRULE:FREQ=DAILY;UNTIL=20250301T090000").unwrap();
    assert!(matches!(s.compile(), Err(Error::MissingZone)));
    for (z, last) in [
        (east.clone(), "20250301T070000Z"),
        (west, "20250301T140000Z"),
    ] {
        let p = s.compile_in(z, PRE_TRANSITION).unwrap();
        assert_eq!(p.matches(t(last), 20), Ok(true));
        assert_eq!(p.next(t(last), 20), Ok(Next::Exhausted));
    }
    let s=Schedule::parse("DTSTART;VALUE=DATE:20240228\nRRULE:FREQ=DAILY;UNTIL=20240301\nEXDATE;VALUE=DATE:20240229\nRDATE;VALUE=DATE:20240302").unwrap();
    assert!(matches!(s.compile(), Err(Error::MissingZone)));
    let p = s.compile_in(east, PRE_TRANSITION).unwrap();
    let first = t("20240227T220000Z");
    assert_eq!(p.next(first, 20), Ok(Next::At(t("20240229T220000Z"))));
    assert_eq!(
        p.next(t("20240229T220000Z"), 20),
        Ok(Next::At(t("20240301T220000Z")))
    );
}
#[test]
fn matching_types() {
    for bad in [
        "DTSTART:20240101T000000\nRRULE:FREQ=DAILY;UNTIL=20240102T000000Z",
        "DTSTART:20240101T000000Z\nRRULE:FREQ=DAILY;UNTIL=20240102",
        "DTSTART;TZID=Test:20240101T000000\nRRULE:FREQ=DAILY;UNTIL=20240102T000000",
        "DTSTART;VALUE=DATE:20240101\nRRULE:FREQ=DAILY;UNTIL=20240102T000000Z",
        "DTSTART;VALUE=DATE;TZID=Test:20240101",
        "DTSTART;TZID=Test:20240101T000000Z",
        "DTSTART:20240101T000000Z\nRDATE;VALUE=DATE:20240102",
    ] {
        assert!(Schedule::parse(bad).is_err(), "{bad}");
    }
    // RFC 5545 §3.3.10 tells readers to ignore clock selectors on DATE.
    let d =
        Schedule::parse("DTSTART;VALUE=DATE:20240101\nRRULE:FREQ=DAILY;COUNT=2;BYHOUR=12").unwrap();
    let z = Zone::new("fixed", "v1", 0, &[]).unwrap();
    assert_eq!(
        d.compile_in(z, PRE_TRANSITION)
            .unwrap()
            .next(t("20240101T000000Z"), 5),
        Ok(Next::At(t("20240102T000000Z")))
    );
}

#[test]
fn dense_product_and_limits() {
    let all = |n| (0..n).map(|i| format!("{i}")).collect::<Vec<_>>().join(",");
    let s=Schedule::parse(&format!("DTSTART:20240101T000000Z\nRRULE:FREQ=YEARLY;BYDAY=MO,TU,WE,TH,FR,SA,SU;BYHOUR={};BYMINUTE={};BYSECOND={};BYSETPOS=-1,1;COUNT=3",all(24),all(60),all(60))).unwrap();
    let p = s.compile().unwrap();
    let jan = t("20240101T000000Z");
    let dec = t("20241231T235959Z");
    assert_eq!(p.next(jan, 2), Ok(Next::At(dec)));
    assert_eq!(p.next(dec, 3), Ok(Next::At(t("20250101T000000Z"))));
    assert_kept!(p.next(jan, 1), p.next(jan, usize::MAX));
}
#[test]
fn hourly_overlap_is_sorted_before_paging() {
    let table = [Transition {
        at: t("20241103T060000Z"),
        offset: -18000,
    }];
    let z = Zone::new("Test", "1", -14400, &table).unwrap();
    let s = Schedule::parse(
        "DTSTART;TZID=Test:20241103T011500\nRRULE:FREQ=HOURLY;BYMINUTE=15,45;COUNT=2",
    )
    .unwrap();
    let p = s.compile_in(z, LITERAL_CLOCK).unwrap();
    let range = t("20241103T050000Z")..t("20241103T070000Z");
    let limits = Limits { items: 2, work: 10 };
    let page = p.between(range.clone(), limits).unwrap();
    assert_eq!(page.items, [t("20241103T051500Z"), t("20241103T054500Z")]);
    let rest = p.resume(range, page.more.unwrap(), limits).unwrap();
    assert_eq!(rest.items, [t("20241103T061500Z"), t("20241103T064500Z")]);
}

#[test]
fn clock_item_grammar() {
    for (part, limit) in [("BYHOUR", 23), ("BYMINUTE", 59), ("BYSECOND", 60)] {
        let parse = |s: &str| RRule::parse(&format!("FREQ=DAILY;{part}={s}")).map(|_| ());
        for n in 0..100 {
            let expected = if n > limit {
                Err(Error::Invalid(Reason::ClockRange))
            } else if n == 60 {
                Err(Error::Unsupported(Reason::LeapSecond))
            } else {
                Ok(())
            };
            for spelling in [n.to_string(), format!("{n:02}")] {
                assert_eq!(parse(&spelling), expected, "{part}={spelling}");
            }
        }
        assert_eq!(parse(""), Err(Error::Invalid(Reason::EmptyRulePart)));
        for bad in ["000", "0060", "+1", "-0", "1x", "0,1x"] {
            assert_eq!(
                parse(bad),
                Err(Error::Invalid(Reason::ClockSyntax)),
                "{part}={bad}"
            );
        }
    }
}

#[test]
fn count_and_interval_numeric_domain() {
    for part in ["COUNT", "INTERVAL"] {
        let prefix = format!("FREQ=DAILY;{part}=");
        for value in ["1", "0001", "2147483647", "000000002147483647"] {
            let text = format!("{prefix}{value}");
            assert_eq!(RRule::parse(&text).unwrap().source(), text);
        }
        for bad in [
            "0",
            "000",
            "+1",
            "-1",
            " 1",
            "1 ",
            "1x",
            "2147483648",
            "4294967295",
            "4294967296",
            "9999999999999999999999999",
        ] {
            let text = format!("{prefix}{bad}");
            assert_eq!(
                RRule::parse(&text).unwrap_err(),
                Error::Invalid(if bad.contains(' ') {
                    Reason::RuleWhitespace
                } else {
                    Reason::PositiveInteger
                }),
                "{text}"
            );
        }
        // Leading zeros count against the rule byte budget, not the numeric limit.
        let text = format!("{prefix}{}1", "0".repeat(65536 - prefix.len() - 1));
        assert_eq!(RRule::parse(&text).unwrap().source(), text);
        assert_eq!(
            RRule::parse(&format!("{text}0")).unwrap_err(),
            Error::InputLimit
        );
    }
    check(
        "20250101T000000Z",
        "FREQ=DAILY;COUNT=0002;INTERVAL=0003",
        &["20250101T000000Z", "20250104T000000Z"],
    );
}

#[test]
fn position_uses_complete_first_week_and_week_number_uses_week_year() {
    // Wednesday is second even though Monday precedes DTSTART.
    check(
        "20250108T090000Z",
        "FREQ=WEEKLY;BYDAY=MO,WE,FR;BYSETPOS=2;COUNT=3",
        &["20250108T090000Z", "20250115T090000Z", "20250122T090000Z"],
    );
    // With WKST=MO the first week of 2011 starts January 3.
    // January 1 belongs to the week starting December 27, week 52 of 2010.
    check(
        "20100102T090000Z",
        "FREQ=YEARLY;BYWEEKNO=53;BYDAY=SA;COUNT=2",
        &["20100102T090000Z", "20160102T090000Z"],
    );
    check(
        "20110101T090000Z",
        "FREQ=YEARLY;BYWEEKNO=52;BYDAY=SA;COUNT=2",
        &["20110101T090000Z", "20111231T090000Z"],
    );
}

#[test]
fn terminal_periods_exhaust_instead_of_crossing_the_civil_domain() {
    let last = t("99991231T235959Z");
    let before = t("99991231T235958Z");
    for freq in [
        "SECONDLY", "MINUTELY", "HOURLY", "DAILY", "WEEKLY", "MONTHLY", "YEARLY",
    ] {
        for interval in [1, 2147483647] {
            let source = format!("DTSTART:{last}\nRRULE:FREQ={freq};INTERVAL={interval}");
            let s = Schedule::parse(&source).unwrap();
            let plan = s.compile().unwrap();
            assert_eq!(plan.next(before, 1), Ok(Next::At(last)), "{source}");
            assert_eq!(plan.matches(last, 1), Ok(true), "{source}");
            assert_eq!(plan.next(last, 0), Ok(Next::Exhausted), "{source}");

            let source = format!("DTSTART:{before}\nRRULE:FREQ={freq};INTERVAL={interval}");
            let s = Schedule::parse(&source).unwrap();
            let plan = s.compile().unwrap();
            let expected = if freq == "SECONDLY" && interval == 1 {
                Next::At(last)
            } else {
                Next::Exhausted
            };
            assert_eq!(plan.next(before, 2), Ok(expected), "{source}");
        }
    }
}

#[test]
fn weekly_periods_clip_to_representable_dates_before_positioning() {
    // Year one begins on Monday. The preceding Sunday cannot occupy a
    // position in the first representable week.
    check(
        "00010101T090000Z",
        "FREQ=WEEKLY;WKST=SU;BYDAY=SU,MO;BYSETPOS=1;COUNT=3",
        &["00010101T090000Z", "00010107T090000Z", "00010114T090000Z"],
    );
    // Year 9999 ends on Friday, so a later Sunday is also unavailable.
    check(
        "99991226T090000Z",
        "FREQ=WEEKLY;WKST=MO;BYDAY=FR,SU;BYSETPOS=-1",
        &["99991226T090000Z", "99991231T090000Z"],
    );
}

#[test]
fn mid_period_cutoff_preserves_negative_positions_and_lookahead() {
    // The complete day has five slots. Its selected slots are 09, 12, 13.
    // Position -2 must still select noon when we stop before visiting 13.
    let schedule = Schedule::parse(
        "DTSTART:20250101T090000Z\nRRULE:FREQ=DAILY;COUNT=3;BYHOUR=9,10,11,12,13;BYSETPOS=1,-2,-1",
    )
    .unwrap();
    let plan = schedule.compile().unwrap();
    let first = t("20250101T090000Z");
    let noon = t("20250101T120000Z");
    let last = t("20250101T130000Z");
    let window = first..t("20250102T000000Z");
    let limits = Limits { items: 1, work: 2 };
    assert_eq!(
        plan.between(window.clone(), limits).unwrap(),
        Page {
            items: vec![first],
            more: Some(first)
        }
    );
    assert_eq!(plan.next(first, 2), Ok(Next::At(noon)));
    let short = plan.resume(window.clone(), first, limits);
    let resumed = plan
        .resume(window.clone(), first, Limits { work: 3, ..limits })
        .unwrap();
    assert_eq!(resumed.items, [noon]);
    assert_eq!(resumed.more, Some(noon));
    assert_kept!(short, Ok(resumed));
    assert_eq!(
        plan.resume(window, noon, Limits { work: 3, ..limits })
            .unwrap(),
        Page {
            items: vec![last],
            more: None
        }
    );
}

#[test]
fn first_and_last_clock_positions_in_partial_weeks() {
    // 0001-01-01 is Monday and 9999-12-31 is Friday. Each retained
    // date contributes two slots, even in a one-day boundary week.
    for (start, wkst) in ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
        .iter()
        .enumerate()
    {
        let rule =
            format!("FREQ=WEEKLY;WKST={wkst};BYDAY=MO,TU,WE,TH,FR,SA,SU;BYHOUR=21,8;BYSETPOS=-1,1");
        let january_last = if start == 0 { 7 } else { start };
        check(
            "00010101T083045Z",
            &format!("{rule};COUNT=3"),
            &[
                "00010101T083045Z",
                &format!("000101{january_last:02}T213045Z"),
                &format!("000101{:02}T083045Z", january_last + 1),
            ],
        );
        let december_first = 31 - (4 + 7 - start) % 7;
        let seed = format!("999912{december_first}T083045Z");
        check(&seed, &rule, &[&seed, "99991231T213045Z"]);
    }
}

#[test]
fn dense_annual_product_at_end_of_era() {
    let all = |n| (0..n).map(|i| format!("{i}")).collect::<Vec<_>>().join(",");
    let rule = format!(
        "DTSTART:99960101T000000Z\nRRULE:FREQ=YEARLY;BYDAY=MO,TU,WE,TH,FR,SA,SU;BYHOUR={};BYMINUTE={};BYSECOND={};BYSETPOS=1,-1",
        all(24), all(60), all(60)
    );
    let schedule = Schedule::parse(&rule).unwrap();
    let plan = schedule.compile().unwrap();
    for year in 9996..=9999 {
        let start = t(&format!("{year}0101T000000Z"));
        let last = t(&format!("{year}1231T235959Z"));
        assert_eq!(plan.next(start, 4), Ok(Next::At(last)));
        assert_eq!(plan.matches(last, 4), Ok(true));
    }
    assert_eq!(plan.next(t("99991231T235959Z"), 4), Ok(Next::Exhausted));
}

#[test]
fn position_aliases_and_periods_without_valid_ranks() {
    // In January and March both signed positions select the middle
    // date. February has only one candidate, so neither applies.
    check(
        "20250130T090000Z",
        "FREQ=MONTHLY;BYMONTHDAY=1,30,31;BYSETPOS=-2,2,2;COUNT=4",
        &[
            "20250130T090000Z",
            "20250330T090000Z",
            "20250401T090000Z",
            "20250430T090000Z",
        ],
    );
    check(
        "20250101T090000Z",
        "FREQ=MONTHLY;BYMONTHDAY=1,30,31;COUNT=4",
        &[
            "20250101T090000Z",
            "20250130T090000Z",
            "20250131T090000Z",
            "20250201T090000Z",
        ],
    );
}

#[test]
fn omitted_weekday_inherits_only_missing_date_components() {
    check(
        "20240229T090000Z",
        "FREQ=YEARLY;COUNT=3",
        &["20240229T090000Z", "20280229T090000Z", "20320229T090000Z"],
    );
    check(
        "20240229T090000Z",
        "FREQ=YEARLY;BYMONTH=2,3;COUNT=3",
        &["20240229T090000Z", "20240329T090000Z", "20250329T090000Z"],
    );
    check(
        "20240101T090000Z",
        "FREQ=YEARLY;BYWEEKNO=1;COUNT=3",
        &["20240101T090000Z", "20241230T090000Z", "20251229T090000Z"],
    );
    check(
        "20240101T090000Z",
        "FREQ=WEEKLY;BYMONTH=1;COUNT=3",
        &["20240101T090000Z", "20240108T090000Z", "20240115T090000Z"],
    );
}

#[test]
fn week_number_defaults_only_when_the_day_is_missing() {
    check(
        "20240517T090000Z",
        "FREQ=YEARLY;BYWEEKNO=20;COUNT=3",
        &["20240517T090000Z", "20250516T090000Z", "20260515T090000Z"],
    );
    check(
        "20240101T090000Z",
        "FREQ=YEARLY;BYWEEKNO=1;BYMONTHDAY=1,2;COUNT=2",
        &["20240101T090000Z", "20240102T090000Z"],
    );
    check(
        "20240101T090000Z",
        "FREQ=YEARLY;BYWEEKNO=1;BYYEARDAY=1,2;COUNT=2",
        &["20240101T090000Z", "20240102T090000Z"],
    );
    check(
        "20240101T090000Z",
        "FREQ=YEARLY;BYWEEKNO=1;BYDAY=MO,TU;COUNT=2",
        &["20240101T090000Z", "20240102T090000Z"],
    );
}

#[test]
fn date_ignores_second_sixty_in_either_property_order() {
    let start = "DTSTART;VALUE=DATE:20240228";
    let rule = "FREQ=DAILY;BYSECOND=60;COUNT=2";
    let zone = Zone::new("fixed", "1", 0, &[]).unwrap();
    for source in [
        format!("{start}\nRRULE:{rule}"),
        format!("RRULE:{rule}\n{start}"),
    ] {
        let schedule = Schedule::parse(&source).unwrap();
        assert_eq!(schedule.rule().unwrap().source(), rule);
        let plan = schedule.compile_in(zone.clone(), PRE_TRANSITION).unwrap();
        assert_eq!(
            plan.next(t("20240228T000000Z"), 2),
            Ok(Next::At(t("20240229T000000Z")))
        );
        assert_eq!(plan.next(t("20240229T000000Z"), 2), Ok(Next::Exhausted));
        // Rebinding the preserved rule to a timed seed makes seconds relevant.
        assert!(matches!(
            Schedule::from_rule(t("20240228T000000Z"), schedule.rule().unwrap().clone()),
            Err(Error::Unsupported(Reason::LeapSecond))
        ));
    }
    for suffix in ["61", "60,61", "60,", "060", "60;BYSECOND=1"] {
        assert!(
            matches!(
                Schedule::parse(&format!("{start}\nRRULE:FREQ=DAILY;BYSECOND={suffix}")),
                Err(Error::Invalid(_))
            ),
            "{suffix}"
        );
    }
    for timed in ["20240228T000000Z", "20240228T000000"] {
        assert!(matches!(
            Schedule::parse(&format!("RRULE:{rule}\nDTSTART:{timed}")),
            Err(Error::Unsupported(Reason::LeapSecond))
        ));
    }
}

#[test]
fn date_rule_rebound_to_utc_recovers_original_selectors() {
    let s = Schedule::parse("DTSTART;VALUE=DATE:20240101\nRRULE:FREQ=DAILY;BYHOUR=12").unwrap();
    let rule = s.rule().unwrap().clone();
    assert!(matches!(
        Schedule::from_rule(t("20240101T000000Z"), rule.clone()),
        Err(Error::Unsynchronized)
    ));
    let timed = Schedule::from_rule(t("20240101T120000Z"), rule).unwrap();
    assert!(Schedule::parse(timed.source()).is_ok());
}

#[test]
fn recur_frequency_selector_matrix() {
    // RFC 5545 §3.3.10 page 44. Test applicability separately from
    // expansion. BYSETPOS needs a second, universally legal selector.
    let frequencies = [
        "SECONDLY", "MINUTELY", "HOURLY", "DAILY", "WEEKLY", "MONTHLY", "YEARLY",
    ];
    for (part, allowed) in [
        ("BYMONTH=1", "YYYYYYY"),
        ("BYWEEKNO=1", "NNNNNNY"),
        ("BYYEARDAY=1", "YYYNNNY"),
        ("BYMONTHDAY=1", "YYYYNYY"),
        ("BYDAY=MO", "YYYYYYY"),
        ("BYHOUR=0", "YYYYYYY"),
        ("BYMINUTE=0", "YYYYYYY"),
        ("BYSECOND=0", "YYYYYYY"),
        ("BYSETPOS=1;BYMONTH=1", "YYYYYYY"),
        ("BYDAY=-1MO", "NNNNNYY"),
        ("BYDAY=1MO;BYWEEKNO=1", "NNNNNNN"),
        ("BYSETPOS=1", "NNNNNNN"),
    ] {
        assert_eq!(allowed.len(), frequencies.len());
        for (freq, ok) in frequencies.iter().zip(allowed.bytes()) {
            let text = format!("{part};FREQ={freq}");
            let rule = RRule::parse(&text);
            if ok == b'Y' {
                assert!(rule.is_ok(), "{text}: {rule:?}");
            } else {
                assert!(matches!(rule, Err(Error::Invalid(_))), "{text}: {rule:?}");
            }
        }
    }
}

#[test]
fn recur_part_order_and_cardinality() {
    // A synchronized Monday in week one. COUNT and UNTIL cannot coexist.
    let parts = [
        "FREQ=YEARLY",
        "INTERVAL=1",
        "COUNT=2",
        "WKST=MO",
        "BYMONTH=1",
        "BYWEEKNO=1",
        "BYYEARDAY=1",
        "BYMONTHDAY=1",
        "BYDAY=MO",
        "BYHOUR=0",
        "BYMINUTE=0",
        "BYSECOND=0",
        "BYSETPOS=1",
    ];
    for bound in ["COUNT=2", "UNTIL=20250101T000000Z"] {
        let mut fields = parts;
        fields[2] = bound;
        for _ in 0..fields.len() {
            let rule = fields.join(";");
            let source = format!("DTSTART:20240101T000000Z\nRRULE:{rule}");
            let schedule = Schedule::parse(&source).unwrap();
            assert_eq!(schedule.rule().unwrap().source(), rule);
            let duplicate = format!("{rule};{}", fields[0].to_ascii_lowercase());
            assert!(
                matches!(
                    RRule::parse(&duplicate),
                    Err(Error::Invalid(Reason::DuplicateRulePart))
                ),
                "{duplicate}"
            );
            fields.rotate_left(1);
        }
    }
}

#[test]
fn recur_selector_combinations_preserve_diagnostic_order() {
    // Every presence mask for the ten independent parts below. BYDAY
    // has three states, including a numeric weekday behind a plain one.
    let fields = [
        "COUNT=1",
        "UNTIL=20250101T000000Z",
        "BYMONTH=1",
        "BYMONTHDAY=-1",
        "BYYEARDAY=-1",
        "BYWEEKNO=-1",
        "BYHOUR=0",
        "BYMINUTE=0",
        "BYSECOND=0",
        "BYSETPOS=-1",
    ];
    for freq in [
        "SECONDLY", "MINUTELY", "HOURLY", "DAILY", "WEEKLY", "MONTHLY", "YEARLY",
    ] {
        let frequency = format!("FREQ={freq}");
        for mask in 0..1usize << fields.len() {
            for weekday in [None, Some("BYDAY=MO"), Some("BYDAY=MO,-1TU")] {
                let mut parts = vec![frequency.as_str()];
                for (i, field) in fields.iter().enumerate() {
                    if mask & (1 << i) != 0 {
                        parts.push(*field);
                    }
                }
                parts.extend(weekday);
                let has = |name: &str| {
                    parts
                        .iter()
                        .any(|part| part.split_once('=').unwrap().0 == name)
                };
                let numeric = weekday == Some("BYDAY=MO,-1TU");
                let another = parts
                    .iter()
                    .any(|p| p.starts_with("BY") && !p.starts_with("BYSETPOS="));
                let reason = if has("COUNT") && has("UNTIL") {
                    Some(Reason::CountWithUntil)
                } else if has("BYMONTHDAY") && freq == "WEEKLY" {
                    Some(Reason::WeeklyMonthDay)
                } else if numeric && (has("BYWEEKNO") || !matches!(freq, "MONTHLY" | "YEARLY")) {
                    Some(Reason::OrdinalWeekday)
                } else if has("BYWEEKNO") && freq != "YEARLY" {
                    Some(Reason::WeekNumberFrequency)
                } else if has("BYYEARDAY") && matches!(freq, "DAILY" | "WEEKLY" | "MONTHLY") {
                    Some(Reason::YearDayFrequency)
                } else if has("BYSETPOS") && !another {
                    Some(Reason::PositionAlone)
                } else {
                    None
                };
                for _ in 0..2 {
                    let source = parts.join(";");
                    match (reason, RRule::parse(&source)) {
                        (None, Ok(rule)) => assert_eq!(rule.source(), source),
                        (Some(expected), Err(Error::Invalid(actual))) => {
                            assert_eq!(actual, expected, "{source}")
                        }
                        (_, actual) => panic!("{source}: expected {reason:?}, got {actual:?}"),
                    }
                    parts.reverse();
                }
            }
        }
    }
}

#[test]
fn recur_binding_matrix() {
    for (anchor, expected_type) in [
        ("DTSTART:20240101T000000Z", "utc"),
        ("DTSTART;TZID=Test:20240101T000000", "utc"),
        ("DTSTART:20240101T000000", "floating"),
        ("DTSTART;VALUE=DATE:20240101", "date"),
    ] {
        // "UNTIL before the start" is no fault, and a local time on a DATE is its date.
        let zoned = anchor.contains("TZID");
        let date = expected_type == "date";
        for (kind, values) in [
            (
                "utc",
                ["20231231T235959Z", "20240101T000000Z", "20240101T000001Z"],
            ),
            (
                "floating",
                ["20231231T235959", "20240101T000000", "20240101T000001"],
            ),
            ("date", ["20231231", "20240101", "20240102"]),
        ] {
            for end in values {
                for freq in [
                    "SECONDLY", "MINUTELY", "HOURLY", "DAILY", "WEEKLY", "MONTHLY", "YEARLY",
                ] {
                    for selector in ["", ";BYMONTH=1"] {
                        let source = format!(
                            "RRULE:FREQ={freq};UNTIL={end};BYHOUR=0;BYSETPOS=1{selector}\n{anchor}"
                        );
                        let expected = if kind != expected_type && !(date && kind == "floating") {
                            Some(Error::Invalid(Reason::UntilType))
                        } else if date && matches!(freq, "SECONDLY" | "MINUTELY" | "HOURLY") {
                            Some(Error::Unsupported(Reason::SubdailyDate))
                        } else if date && selector.is_empty() {
                            Some(Error::Invalid(Reason::PositionWithoutDate))
                        } else {
                            None
                        };
                        let result = Schedule::parse(&source);
                        assert_eq!(result.as_ref().err(), expected.as_ref(), "{source}");
                        if zoned && kind == "utc" {
                            let s = result.unwrap();
                            // All three endpoints lie between the two possible UTC starts.
                            for offset in [3600, -3600] {
                                let z = Zone::new("Test", "fixed", offset, &[]).unwrap();
                                let plan = s.compile_in(z, PRE_TRANSITION).unwrap();
                                // At UTC-1 the start is an hour after midnight.
                                let start =
                                    t("20240101T000000Z").unix_seconds() - i64::from(offset);
                                let start = Instant::from_unix(start).unwrap();
                                let what = format!("{source}, offset {offset}");
                                assert_eq!(plan.matches(start, 100), Ok(offset > 0), "{what}");
                            }
                        }
                    }
                }
            }
        }
    }
}

/// "UNTIL before the start": the rule gives nothing, not even DTSTART, and RDATE stands.
#[test]
fn a_rule_that_ends_before_its_start() {
    let zone = || Zone::new("Test", "fixed", 0, &[]).unwrap();
    let last = "20240105T000000Z";
    for (start, until, rdate) in [
        (":20240101T000000Z", "20231231T235959Z", ":20240105T000000Z"),
        (
            ";TZID=Test:20240101T000000",
            "20231231T235959Z",
            ":20240105T000000Z",
        ),
        (":20240101T000000", "20231231T235959", ":20240105T000000"),
        (";VALUE=DATE:20240101", "20231231", ";VALUE=DATE:20240105"),
        (
            ";VALUE=DATE:20240101",
            "20231231T235959",
            ";VALUE=DATE:20240105",
        ),
    ] {
        for freq in ["HOURLY", "DAILY", "WEEKLY", "MONTHLY", "YEARLY"] {
            if freq == "HOURLY" && start.contains("DATE") {
                continue;
            }
            // The elapsed steps of a zone are another loop.
            for policy in [PRE_TRANSITION, PRE_TRANSITION.elapsed()] {
                let rule = format!("DTSTART{start}\nRRULE:FREQ={freq};UNTIL={until}");
                let compile = |text: &str| {
                    let schedule = Schedule::parse(text).unwrap();
                    schedule
                        .compile()
                        .or_else(|_| schedule.compile_in(zone(), policy))
                        .unwrap()
                };
                let before = t("20230101T000000Z");
                let plan = compile(&rule);
                assert_eq!(plan.next(before, 100), Ok(Next::Exhausted), "{rule}");
                assert_eq!(
                    plan.matches(t("20240101T000000Z"), 100),
                    Ok(false),
                    "{rule}"
                );
                let plan = compile(&format!("{rule}\nRDATE{rdate}"));
                assert_eq!(plan.next(before, 100), Ok(Next::At(t(last))), "{rule}");
                assert_eq!(plan.next(t(last), 100), Ok(Next::Exhausted), "{rule}");
            }
        }
    }
}

/// One `;` at the end of a rule adds nothing. Two do, and so does one alone.
#[test]
fn a_semicolon_at_the_end_of_a_rule() {
    let rule = RRule::parse("FREQ=DAILY;COUNT=2;").unwrap();
    assert_eq!(rule, RRule::parse("FREQ=DAILY;COUNT=2").unwrap());
    for bad in [
        "FREQ=DAILY;;",
        ";FREQ=DAILY",
        ";",
        "",
        "FREQ=DAILY;;COUNT=2",
    ] {
        let refused = RRule::parse(bad).map(|_| ());
        assert_eq!(refused, Err(Error::Invalid(Reason::RulePart)), "{bad}");
    }
}

/// A date has no time of an UNTIL, so the rule of a DATE start keeps only the day, and
/// its source still has the time for a floating start.
#[test]
fn the_local_time_of_until_on_a_date() {
    let text = "DTSTART;VALUE=DATE:20240101\nRRULE:FREQ=DAILY;UNTIL=";
    let schedule = Schedule::parse(&format!("{text}20240102T120000")).unwrap();
    assert_eq!(
        schedule,
        Schedule::parse(&format!("{text}20240102")).unwrap()
    );
}

#[test]
fn weekly_start_rank_in_full_period() {
    // 2024-01-01 was Monday. Count selected weekdays before and after
    // the start, independently of which civil week contains January 1.
    let names = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
    for (wkst, name) in names.iter().enumerate() {
        for mask in 1..128u8 {
            let selected = |day: usize| mask & (1 << day) != 0;
            let days = (0..7)
                .filter(|&d| selected(d))
                .map(|d| names[d])
                .collect::<Vec<_>>()
                .join(",");
            for start in 0..7 {
                let order = |d: usize| (d + 7 - wkst) % 7;
                let count = |before: bool| {
                    (0..7)
                        .filter(|&d| {
                            selected(d) && d != start && (order(d) < order(start)) == before
                        })
                        .count() as i32
                };
                let positive = count(true) + 1;
                let negative = -count(false) - 1;
                for p in -8..=8 {
                    let suffix = if p == 0 {
                        String::new()
                    } else {
                        format!(";BYSETPOS={p}")
                    };
                    let source = format!("DTSTART:2024010{}T120000Z\nRRULE:FREQ=WEEKLY;WKST={name};BYDAY={days}{suffix}", start+1);
                    let accepted = selected(start) && (p == 0 || p == positive || p == negative);
                    assert_eq!(
                        Schedule::parse(&source).err(),
                        (!accepted).then_some(Error::Unsynchronized),
                        "{source}"
                    );
                }
            }
        }
    }
}

#[test]
fn dense_annual_start_membership() {
    let axis = |n, omit| {
        (0..n)
            .rev()
            .filter(|&v| Some(v) != omit)
            .map(|v| v.to_string())
            .collect::<Vec<_>>()
            .join(",")
    };
    for seed in ["20240101T000000Z", "20240229T121730Z", "20241231T235959Z"] {
        let second = seed[13..15].parse::<i32>().unwrap();
        for omit in [None, Some(second)] {
            let source = format!(
                "DTSTART:{seed}\nRRULE:FREQ=YEARLY;BYDAY=MO,TU,WE,TH,FR,SA,SU;BYHOUR={};BYMINUTE={};BYSECOND={}",
                axis(24,None),axis(60,None),axis(60,omit)
            );
            assert_eq!(
                Schedule::parse(&source).err(),
                omit.map(|_| Error::Unsynchronized),
                "{seed}"
            );
        }
    }
}

#[test]
fn selector_numeric_grammar() {
    for (part, max, width) in [
        ("BYMONTH", 12, 2),
        ("BYMONTHDAY", 31, 2),
        ("BYDAY", 53, 2),
        ("BYWEEKNO", 53, 2),
        ("BYYEARDAY", 366, 3),
        ("BYSETPOS", 366, 3),
    ] {
        let check_token = |token: &str, valid: bool| {
            let suffix = if part == "BYDAY" { "mo" } else { "" };
            let source = format!("FREQ=YEARLY;BYHOUR=0;{part}={token}{suffix}");
            let parsed = RRule::parse(&source);
            if valid {
                assert_eq!(parsed.unwrap().source(), source);
            } else {
                assert!(matches!(parsed, Err(Error::Invalid(_))), "{source}");
            }
        };
        for sign in ["", "+", "-"] {
            for magnitude in 0..=max + 1 {
                let valid =
                    magnitude > 0 && magnitude <= max && (part != "BYMONTH" || sign.is_empty());
                check_token(&format!("{sign}{magnitude}"), valid);
                check_token(&format!("{sign}{magnitude:0width$}"), valid);
            }
            check_token(&format!("{sign}{}", "0".repeat(width) + "1"), false);
        }
        check_token("", part == "BYDAY");
        for malformed in [
            "+", "-", "--1", "+-1", "++1", " 1", "1 ", "1.0", "1,", ",1", "1,,2",
        ] {
            check_token(malformed, false);
        }
    }
}

#[test]
fn position_guard_after_duplicate_selector_normalization() {
    // January 1, 2024 is Monday of week one. Each surviving selector
    // keeps the start as the first candidate of the year.
    for (selector, clock) in [
        ("BYMONTH=1,1", false),
        ("BYMONTHDAY=1,1", false),
        ("BYYEARDAY=1,1", false),
        ("BYWEEKNO=1,1", false),
        ("BYDAY=MO,MO", false),
        ("BYHOUR=0,0", true),
        ("BYMINUTE=0,0", true),
        ("BYSECOND=0,0", true),
    ] {
        for anchor in [
            "DTSTART:20240101T000000Z",
            "DTSTART:20240101T000000",
            "DTSTART;TZID=Test:20240101T000000",
            "DTSTART;VALUE=DATE:20240101",
        ] {
            let source = format!("{anchor}\nRRULE:FREQ=YEARLY;BYSETPOS=1,1;{selector}");
            let expected = (clock && anchor.contains("VALUE=DATE"))
                .then_some(Error::Invalid(Reason::PositionWithoutDate));
            assert_eq!(Schedule::parse(&source).err(), expected, "{source}");
        }
    }
}
