//! Compare public queries with complete enumeration on small, finite domains.
mod enumeration;
use chrono::{NaiveDate, NaiveDateTime};
use enumeration::{Frequency::*, Rule};
use occura::recurrence::{Instant, Limits, Next, Schedule};
use proptest::{prelude::*, test_runner::FileFailurePersistence};

fn at(y: i32, m: u32, d: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .and_hms_opt(9, 0, 0)
        .unwrap()
}

#[test]
fn positions_precede_seed_and_until_clipping() {
    let mut r = Rule::new(Weekly);
    r.weekdays = vec![(0, 0), (0, 2), (0, 4)];
    r.positions = vec![2];
    assert_eq!(
        r.enumerate(at(2025, 1, 8), at(2025, 1, 16), 3).unwrap(),
        [at(2025, 1, 8), at(2025, 1, 15)]
    );
}

#[test]
fn leap_day_and_missing_month_dates() {
    let r = Rule::new(Yearly);
    assert_eq!(
        r.enumerate(at(2024, 2, 29), at(2028, 2, 29), 5).unwrap(),
        [at(2024, 2, 29), at(2028, 2, 29)]
    );
    let r = Rule::new(Monthly);
    assert_eq!(
        r.enumerate(at(2025, 1, 31), at(2025, 3, 31), 3).unwrap(),
        [at(2025, 1, 31), at(2025, 3, 31)]
    );
    assert!(r.enumerate(at(2025, 1, 31), at(2025, 3, 31), 2).is_err());
}

fn check(r: Rule, seed: NaiveDateTime, end: NaiveDateTime, text: &str) {
    let stamp = |d: NaiveDateTime| d.format("%Y%m%dT%H%M%SZ").to_string();
    let instant = |d: NaiveDateTime| Instant::from_unix(d.and_utc().timestamp()).unwrap();
    let expected: Vec<_> = r
        .enumerate(seed, end, 1000)
        .unwrap()
        .into_iter()
        .map(instant)
        .collect();
    assert_eq!(expected.first(), Some(&instant(seed)), "{text}");
    let source = format!("DTSTART:{}\nRRULE:{text};UNTIL={}", stamp(seed), stamp(end));
    let schedule = Schedule::parse(&source).unwrap();
    let plan = schedule.compile().unwrap();
    let window = instant(seed)..instant(end + chrono::TimeDelta::seconds(1));
    compare(&plan, window, &expected, &source);
}

fn compare(
    plan: &occura::recurrence::Plan<'_>,
    window: std::ops::Range<Instant>,
    expected: &[Instant],
    source: &str,
) {
    let limits = Limits {
        items: 3,
        work: 10000,
    };
    let mut page = plan.between(window.clone(), limits).unwrap();
    let mut remaining = expected;
    loop {
        let (items, tail) = remaining.split_at(remaining.len().min(limits.items));
        assert_eq!(page.items, items, "{source}");
        if tail.is_empty() {
            assert_eq!(page.more, None, "{source}");
            break;
        }
        assert_eq!(page.more, items.last().copied(), "{source}");
        page = plan
            .resume(window.clone(), page.more.unwrap(), limits)
            .unwrap();
        remaining = tail;
    }
    for (i, &x) in expected.iter().enumerate() {
        assert_eq!(plan.matches(x, 10000), Ok(true), "{source}");
        assert_eq!(
            plan.next(x, 10000),
            Ok(expected
                .get(i + 1)
                .copied()
                .map_or(Next::Exhausted, Next::At)),
            "{source}"
        );
    }
}

#[test]
fn complete_periods_all_frequencies() {
    use chrono::TimeDelta;
    let seed = at(2025, 1, 1);
    let mut r = Rule::new(Secondly);
    r.interval = 5;
    r.seconds = vec![0, 10, 35];
    check(
        r,
        seed,
        seed + TimeDelta::minutes(2),
        "FREQ=SECONDLY;INTERVAL=5;BYSECOND=0,10,35",
    );

    let mut r = Rule::new(Minutely);
    r.minutes = vec![0, 3, 7];
    r.seconds = vec![40, 0, 20];
    r.positions = vec![-1, 1];
    check(
        r,
        seed,
        seed + TimeDelta::minutes(7),
        "FREQ=MINUTELY;BYMINUTE=0,3,7;BYSECOND=40,0,20;BYSETPOS=-1,1",
    );

    let mut r = Rule::new(Hourly);
    r.hours = vec![9, 13];
    r.minutes = vec![15, 0];
    r.seconds = vec![0, 59];
    check(
        r,
        seed,
        seed + TimeDelta::days(2),
        "FREQ=HOURLY;BYHOUR=9,13;BYMINUTE=15,0;BYSECOND=0,59",
    );

    let mut r = Rule::new(Daily);
    r.weekdays = vec![(0, 2), (0, 4)];
    r.hours = vec![9, 15];
    check(
        r,
        seed,
        seed + TimeDelta::days(14),
        "FREQ=DAILY;BYDAY=WE,FR;BYHOUR=9,15",
    );

    let mut r = Rule::new(Weekly);
    r.wkst = 6;
    r.weekdays = vec![(0, 0), (0, 2), (0, 4)];
    r.positions = vec![2, -1];
    check(
        r,
        seed,
        seed + TimeDelta::days(28),
        "FREQ=WEEKLY;WKST=SU;BYDAY=MO,WE,FR;BYSETPOS=2,-1",
    );

    let mut r = Rule::new(Monthly);
    r.weekdays = vec![(-1, 4)];
    r.month_days = vec![-1, -2, -3, -4, -5, -6, -7];
    check(
        r,
        at(2025, 1, 31),
        at(2026, 1, 31),
        "FREQ=MONTHLY;BYDAY=-1FR;BYMONTHDAY=-1,-2,-3,-4,-5,-6,-7",
    );

    let mut r = Rule::new(Yearly);
    r.months = vec![1, 12];
    r.year_days = vec![1, -1];
    r.weeks = vec![1, -1];
    check(
        r,
        seed,
        at(2035, 1, 1),
        "FREQ=YEARLY;BYMONTH=1,12;BYYEARDAY=1,-1;BYWEEKNO=1,-1",
    );
}

mod projection;
use projection::{Bound, Clock, Fold, Gap, Problem};

#[test]
fn oracle_counts_nominal_groups_and_clips_utc_branches() {
    let clock = Clock {
        initial: 0,
        changes: vec![(0, 1800), (200000, 0)],
        gap: Gap::Skip,
        fold: Fold::Both,
    };
    let times = [-1, 900, 200900, 202000];
    assert_eq!(
        clock.expand(&times, Bound::Count(2), &[202000], &[200900]),
        Ok(vec![-1, 202000])
    );
    assert_eq!(
        clock.expand(&times, Bound::Utc(199100), &[], &[]),
        Ok(vec![-1, 199100])
    );
    assert_eq!(
        clock.expand(&times, Bound::Civil(200900), &[], &[]),
        Ok(vec![-1, 199100, 200900])
    );
    assert_eq!(
        clock.expand(&times, Bound::Count(4), &[], &[]),
        Err(Problem::Incomplete)
    );
    let strict = Clock {
        gap: Gap::Reject,
        fold: Fold::Reject,
        ..clock
    };
    assert_eq!(
        strict.expand(&times, Bound::Count(1), &[], &[]),
        Ok(vec![-1])
    );
    assert_eq!(strict.resolve(900), Err(Problem::Missing));
    assert_eq!(strict.resolve(200900), Err(Problem::Repeated));
}

#[test]
fn daily_transitions_all_local_bases() {
    use occura::recurrence::{Gap as G, Overlap as F, Policy, Transition, Zone, PRE_TRANSITION};
    const DAY: i64 = 86400;
    let instant = |s| Instant::from_unix(s).unwrap();
    let civil = |s| chrono::DateTime::from_timestamp(s, 0).unwrap().naive_utc();
    let locals: Vec<_> = Rule::new(Daily)
        .enumerate(civil(-DAY), civil(8 * DAY), 10)
        .unwrap()
        .into_iter()
        .map(|x| x.and_utc().timestamp())
        .collect();
    for width in [1800, 3600, 7200] {
        let changes = [
            Transition {
                at: instant(0),
                offset: width,
            },
            Transition {
                at: instant(3 * DAY),
                offset: 0,
            },
        ];
        let zone = Zone::new("Test", "1", 0, &changes).unwrap();
        for (gap, g) in [
            (Gap::Skip, G::Skip),
            (Gap::Forward, G::ShiftForward),
            (Gap::Backward, G::ShiftBackward),
            (Gap::Boundary, G::Transition),
        ] {
            for (fold, f) in [
                (Fold::Earlier, F::Earlier),
                (Fold::Later, F::Later),
                (Fold::Both, F::Both),
                (Fold::Skip, F::Skip),
            ] {
                let clock = Clock {
                    initial: 0,
                    changes: vec![(0, width.into()), (3 * DAY, 0)],
                    gap,
                    fold,
                };
                for basis in [";TZID=Test", "", ";VALUE=DATE"] {
                    let stamp = |s| {
                        civil(s)
                            .format(if basis == ";VALUE=DATE" {
                                "%Y%m%d"
                            } else {
                                "%Y%m%dT%H%M%S"
                            })
                            .to_string()
                    };
                    let until = if basis == ";TZID=Test" {
                        (
                            Bound::Utc(3 * DAY - 1),
                            "UNTIL=19700103T235959Z".to_string(),
                        )
                    } else {
                        (Bound::Civil(3 * DAY), format!("UNTIL={}", stamp(3 * DAY)))
                    };
                    for (bound, text) in [(Bound::Count(5), "COUNT=5".to_string()), until] {
                        let source=format!(
                            "DTSTART{basis}:{}\nRRULE:FREQ=DAILY;{text}\nRDATE{basis}:{},{}\nEXDATE{basis}:{}",
                            stamp(-DAY),stamp(7*DAY),stamp(7*DAY),stamp(DAY));
                        let expected: Vec<_> = clock
                            .expand(&locals, bound, &[7 * DAY, 7 * DAY], &[DAY])
                            .unwrap()
                            .into_iter()
                            .map(instant)
                            .collect();
                        let schedule = Schedule::parse(&source).unwrap();
                        let plan = schedule
                            .compile_in(
                                zone,
                                Policy {
                                    gap: g,
                                    overlap: f,
                                    ..PRE_TRANSITION
                                },
                            )
                            .unwrap();
                        compare(
                            &plan,
                            instant(-2 * DAY)..instant(9 * DAY),
                            &expected,
                            &source,
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn explicit_dates_reject_missing_and_repeated_times() {
    use occura::recurrence::{Error, Gap as G, Overlap, Policy, Transition, Zone, PRE_TRANSITION};
    let instant = |s| Instant::from_unix(s).unwrap();
    let clock = Clock {
        initial: 0,
        changes: vec![(0, 1800), (259200, 0)],
        gap: Gap::Reject,
        fold: Fold::Reject,
    };
    let changes = [
        Transition {
            at: instant(0),
            offset: 1800,
        },
        Transition {
            at: instant(259200),
            offset: 0,
        },
    ];
    let zone = Zone::new("Test", "1", 0, &changes).unwrap();
    for (local, stamp) in [(900, "19700101T001500"), (260100, "19700104T001500")] {
        let expected = match clock.resolve(local).unwrap_err() {
            Problem::Missing => Error::MissingTime,
            Problem::Repeated => Error::RepeatedTime,
            Problem::Incomplete => unreachable!(),
        };
        for key in ["RDATE", "EXDATE"] {
            let source = format!("DTSTART;TZID=Test:19691231T000000\n{key};TZID=Test:{stamp}");
            let schedule = Schedule::parse(&source).unwrap();
            let err = schedule
                .compile_in(
                    zone,
                    Policy {
                        gap: G::Error,
                        overlap: Overlap::Error,
                        ..PRE_TRANSITION
                    },
                )
                .unwrap_err();
            assert_eq!(err, expected, "{source}");
        }
    }
}

/// Fixed UTC transitions and offsets (seconds east of UTC). The reference
/// clock never consults Jiff, TZif or the machine's zone database.
#[test]
fn iana_transition_series() {
    use occura::recurrence::{Gap as G, IanaZone, Overlap as F, Policy, PRE_TRANSITION};
    let instant = |s| Instant::from_unix(s).unwrap();
    let civil = |s| chrono::DateTime::from_timestamp(s, 0).unwrap().naive_utc();
    let label = |s| civil(s).format("%Y%m%dT%H%M%S").to_string();
    for (name, utc, old, new) in [
        ("America/New_York", "20240310T070000", -18000, -14400),
        ("America/New_York", "20241103T060000", -14400, -18000),
        ("Europe/London", "20240331T010000", 0, 3600),
        ("Europe/London", "20241027T010000", 3600, 0),
        ("Australia/Lord_Howe", "20240406T150000", 39600, 37800),
        ("Australia/Lord_Howe", "20241005T153000", 37800, 39600),
        ("Pacific/Apia", "20111230T100000", -36000, 50400),
    ] {
        let at = NaiveDateTime::parse_from_str(utc, "%Y%m%dT%H%M%S")
            .unwrap()
            .and_utc()
            .timestamp();
        let zone = IanaZone::load(name).unwrap();
        assert_eq!(zone.as_zone().version(), "2026f");
        let first = at + old.min(new);
        let last = at + old.max(new);
        // Visit both edges of the exceptional interval and walk beyond
        // it even when the skip policy drops an entire civil day.
        let step = (last - first) / 2;
        let seed = first - step;
        let mut rule = Rule::new(Secondly);
        rule.interval = step as u32;
        let locals: Vec<_> = rule
            .enumerate(civil(seed), civil(seed + 10 * step), 11)
            .unwrap()
            .into_iter()
            .map(|x| x.and_utc().timestamp())
            .collect();
        let extra = first + step;
        let excluded = last + step;
        let source = format!(
            "DTSTART;TZID={name}:{}\nRRULE:FREQ=SECONDLY;INTERVAL={step};COUNT=7\nRDATE;TZID={name}:{}\nEXDATE;TZID={name}:{}",
            label(seed),label(extra),label(excluded));
        let schedule = Schedule::parse(&source).unwrap();
        for (gap, g) in [
            (Gap::Skip, G::Skip),
            (Gap::Forward, G::ShiftForward),
            (Gap::Backward, G::ShiftBackward),
            (Gap::Boundary, G::Transition),
        ] {
            for (fold, f) in [
                (Fold::Earlier, F::Earlier),
                (Fold::Later, F::Later),
                (Fold::Both, F::Both),
                (Fold::Skip, F::Skip),
            ] {
                let clock = Clock {
                    initial: old,
                    changes: vec![(at, new)],
                    gap,
                    fold,
                };
                let expected: Vec<_> = clock
                    .expand(&locals, Bound::Count(7), &[extra], &[excluded])
                    .unwrap()
                    .into_iter()
                    .map(instant)
                    .collect();
                let plan = schedule
                    .compile_in(
                        zone.as_zone(),
                        Policy {
                            gap: g,
                            overlap: f,
                            ..PRE_TRANSITION
                        },
                    )
                    .unwrap();
                let context = format!("{source} {gap:?} {fold:?}");
                compare(
                    &plan,
                    instant(at - 2 * 86400)..instant(at + 6 * 86400),
                    &expected,
                    &context,
                );
                for t in [at - 1, at, at + 1] {
                    assert_eq!(
                        plan.matches(instant(t), 10000),
                        Ok(expected.contains(&instant(t))),
                        "{context}"
                    );
                }
            }
        }
    }
}

#[test]
fn clock_defaults_expansion_and_rejection() {
    use chrono::TimeDelta;
    let seed = at(2024, 2, 28).date().and_hms_opt(23, 58, 57).unwrap();
    for (freq, name, duration) in [
        (Secondly, "SECONDLY", TimeDelta::seconds(67)),
        (Minutely, "MINUTELY", TimeDelta::minutes(65)),
        (Hourly, "HOURLY", TimeDelta::hours(25)),
        (Daily, "DAILY", TimeDelta::days(3)),
        (Weekly, "WEEKLY", TimeDelta::weeks(3)),
        (Monthly, "MONTHLY", TimeDelta::days(95)),
        (Yearly, "YEARLY", TimeDelta::days(1100)),
    ] {
        for mask in 0..8 {
            let mut r = Rule::new(freq);
            let mut text = format!("FREQ={name}");
            if mask & 1 != 0 {
                r.hours = vec![23, 1];
                text.push_str(";BYHOUR=23,1");
            }
            if mask & 2 != 0 {
                r.minutes = vec![58, 2];
                text.push_str(";BYMINUTE=58,2");
            }
            if mask & 4 != 0 {
                r.seconds = vec![57, 3];
                text.push_str(";BYSECOND=57,3");
            }
            check(r, seed, seed + duration, &text);
        }
    }
}

#[test]
fn ordinal_scope_and_intersecting_date_selectors() {
    let seed = at(2024, 1, 1);
    let end = at(2026, 12, 31);
    let mut r = Rule::new(Yearly);
    r.weekdays = vec![(1, 0), (-1, 0)];
    check(r, seed, end, "FREQ=YEARLY;BYDAY=1MO,-1MO");
    let mut r = Rule::new(Yearly);
    r.weekdays = vec![(1, 0), (-1, 0)];
    r.months = vec![1, 2, 12];
    check(r, seed, end, "FREQ=YEARLY;BYDAY=1MO,-1MO;BYMONTH=1,2,12");

    let mut r = Rule::new(Yearly);
    r.weekdays = vec![(1, 0), (53, 0), (-1, 0)];
    check(r, seed, end, "FREQ=YEARLY;BYDAY=1MO,53MO,-1MO");

    let mut r = Rule::new(Yearly);
    r.weekdays = vec![(1, 0), (0, 2)];
    r.year_days = (1..=7).collect();
    r.month_days = (1..=7).collect();
    check(
        r,
        seed,
        end,
        "FREQ=YEARLY;BYDAY=1MO,WE;BYYEARDAY=1,2,3,4,5,6,7;BYMONTHDAY=1,2,3,4,5,6,7",
    );
}

#[test]
fn implicit_weekday_precedes_position_and_ignores_month_as_a_day_selector() {
    let mut r = Rule::new(Yearly);
    r.weeks = vec![20];
    r.months = vec![5];
    check(
        r,
        at(2024, 5, 17),
        at(2032, 12, 31),
        "FREQ=YEARLY;BYWEEKNO=20;BYMONTH=5",
    );
    let mut r = Rule::new(Yearly);
    r.weeks = vec![-1];
    r.wkst = 6;
    r.positions = vec![1];
    check(
        r,
        at(2024, 12, 27),
        at(2032, 12, 31),
        "FREQ=YEARLY;WKST=SU;BYWEEKNO=-1;BYSETPOS=1",
    );
}

#[test]
fn date_projects_only_calendar_fields() {
    use occura::recurrence::{Zone, PRE_TRANSITION};
    // RFC 5545 §3.3.10. For DATE the independent rule has no clock axes,
    // even when the sender includes a syntactically valid second 60.
    let zone = Zone::new("fixed", "1", 0, &[]).unwrap();
    let start = NaiveDate::from_ymd_opt(2024, 2, 26)
        .unwrap()
        .and_hms_opt(0, 0, 0)
        .unwrap();
    let end = start + chrono::Duration::days(7);
    let utc = |d: NaiveDateTime| Instant::from_unix(d.and_utc().timestamp()).unwrap();
    let expected = Rule::new(Daily)
        .enumerate(start, end - chrono::Duration::seconds(1), 10)
        .unwrap()
        .into_iter()
        .map(utc)
        .collect::<Vec<_>>();
    for clocks in [
        "BYSECOND=60",
        "BYHOUR=23;BYMINUTE=55;BYSECOND=59,60,0",
        "BYSECOND=60,60",
    ] {
        let fragment = format!("RRULE:{clocks};COUNT=7;FREQ=DAILY\nDTSTART;VALUE=DATE:20240226");
        let s = Schedule::parse(&fragment).unwrap();
        compare(
            &s.compile_in(zone, PRE_TRANSITION).unwrap(),
            utc(start)..utc(end),
            &expected,
            &fragment,
        );
    }
}

#[test]
fn monthly_intersection_over_gregorian_cycle() {
    use chrono::{Datelike, Weekday};
    let source = "DTSTART:20000101T090000Z\nRRULE:FREQ=MONTHLY;BYMONTH=12,4,2,1;BYMONTHDAY=-1,1,-2,2,29,30,31,-31;BYDAY=-1FR,MO,1SA";
    let schedule = Schedule::parse(source).unwrap();
    let plan = schedule.compile().unwrap();
    let instant = |d: NaiveDateTime| Instant::from_unix(d.and_utc().timestamp()).unwrap();
    let mut expected = Vec::new();
    for year in 2000..2400 {
        for month in [1, 2, 4, 12] {
            let days: Vec<_> = (1..=31)
                .filter_map(|d| NaiveDate::from_ymd_opt(year, month, d))
                .collect();
            // Select weekdays from the whole month before intersecting
            // with the signed day list. Keep aliases only once.
            let first_sat = days.iter().find(|d| d.weekday() == Weekday::Sat);
            let last_fri = days.iter().rfind(|d| d.weekday() == Weekday::Fri);
            for day in &days {
                let weekday = day.weekday() == Weekday::Mon
                    || first_sat == Some(day)
                    || last_fri == Some(day);
                let numbered = matches!(day.day(), 1 | 2 | 29..=31)
                    || days.iter().rev().take(2).any(|d| d == day)
                    || days.iter().rev().nth(30) == Some(day);
                if numbered && weekday {
                    expected.push(instant(day.and_hms_opt(9, 0, 0).unwrap()));
                }
            }
        }
    }
    let page = plan
        .between(
            instant(at(2000, 1, 1))..instant(at(2400, 1, 1)),
            Limits {
                items: expected.len() + 1,
                work: 500_000,
            },
        )
        .unwrap();
    assert_eq!(page.more, None);
    assert_eq!(page.items.len(), expected.len());
    for (actual, wanted) in page.items.iter().zip(expected) {
        assert_eq!(*actual, wanted);
    }
}

#[test]
fn yearly_weekday_scope_over_gregorian_cycle() {
    use chrono::{Datelike, Weekday};
    let instant = |d: NaiveDateTime| Instant::from_unix(d.and_utc().timestamp()).unwrap();
    for suffix in ["", ";BYMONTH=12,2,1"] {
        let source = format!(
            "DTSTART:20000101T090000Z\nRRULE:FREQ=YEARLY;BYDAY=1SA,-1FR,53SU,-53MO{suffix}"
        );
        let schedule = Schedule::parse(&source).unwrap();
        let plan = schedule.compile().unwrap();
        let mut expected = Vec::new();
        for year in 2000..2400 {
            let year_days: Vec<_> = (1..=366)
                .filter_map(|i| NaiveDate::from_yo_opt(year, i))
                .collect();
            let scopes: &[u32] = if suffix.is_empty() { &[0] } else { &[1, 2, 12] };
            for &month in scopes {
                let occurrences = |weekday| {
                    year_days.iter().filter(move |d| {
                        (month == 0 || d.month() == month) && d.weekday() == weekday
                    })
                };
                for day in [
                    occurrences(Weekday::Sat).next(),
                    occurrences(Weekday::Fri).next_back(),
                    occurrences(Weekday::Sun).nth(52),
                    occurrences(Weekday::Mon).nth_back(52),
                ]
                .into_iter()
                .flatten()
                {
                    expected.push(instant(day.and_hms_opt(9, 0, 0).unwrap()));
                }
            }
        }
        expected.sort_unstable();
        let page = plan
            .between(
                instant(at(2000, 1, 1))..instant(at(2400, 1, 1)),
                Limits {
                    items: expected.len() + 1,
                    work: 500_000,
                },
            )
            .unwrap();
        assert_eq!(page.more, None);
        assert_eq!(page.items.len(), expected.len(), "{source}");
        for (actual, wanted) in page.items.iter().zip(expected) {
            assert_eq!(*actual, wanted, "{source}");
        }
    }
}

#[test]
fn preview_matches_segment_inversion_and_explicit_dates() {
    use occura::recurrence::{
        Error, Gap as G, IanaZone, LocalMapping, OffsetChange, Overlap as F, Policy, Resolution,
        Transition, Zone, ZonedTime, PRE_TRANSITION,
    };
    let instant = |s| Instant::from_unix(s).unwrap();
    let label = |s| {
        chrono::DateTime::from_timestamp(s, 0)
            .unwrap()
            .format("%Y%m%dT%H%M%S")
            .to_string()
    };
    for (name, utc, old, new) in [
        (
            "America/New_York",
            "20240310T070000",
            -18000_i64,
            -14400_i64,
        ),
        ("America/New_York", "20241103T060000", -14400, -18000),
        ("Australia/Lord_Howe", "20240406T150000", 39600, 37800),
        ("Australia/Lord_Howe", "20241005T153000", 37800, 39600),
        ("Pacific/Apia", "20111230T100000", -36000, 50400),
    ] {
        let at = NaiveDateTime::parse_from_str(utc, "%Y%m%dT%H%M%S")
            .unwrap()
            .and_utc()
            .timestamp();
        let iana = IanaZone::load(name).unwrap();
        let changes = [Transition {
            at: instant(at),
            offset: new as i32,
        }];
        let table = Zone::new(name, "fixture", old as i32, &changes).unwrap();
        let start = at + old.min(new);
        let end = at + old.max(new);
        for local in [start - 1, start, (start + end) / 2, end - 1, end] {
            let text = label(local);
            let schedule = Schedule::parse(&format!("DTSTART;TZID={name}:{text}")).unwrap();
            let change = OffsetChange {
                at: instant(at),
                before: old as i32,
                after: new as i32,
            };
            let mapping = if local < start {
                LocalMapping::Unique { offset: old as i32 }
            } else if local >= end {
                LocalMapping::Unique { offset: new as i32 }
            } else if new > old {
                LocalMapping::Gap(change)
            } else {
                LocalMapping::Overlap(change)
            };
            for zone in [table, iana.as_zone()] {
                let p = zone.preview(text.parse().unwrap()).unwrap();
                assert_eq!(p.mapping(), mapping, "{name} {text}");
                assert_eq!(p.zone().version(), zone.version());
                for (gap, g) in [
                    (Gap::Skip, G::Skip),
                    (Gap::Forward, G::ShiftForward),
                    (Gap::Backward, G::ShiftBackward),
                    (Gap::Boundary, G::Transition),
                    (Gap::Reject, G::Error),
                ] {
                    for (fold, f) in [
                        (Fold::Earlier, F::Earlier),
                        (Fold::Later, F::Later),
                        (Fold::Both, F::Both),
                        (Fold::Skip, F::Skip),
                        (Fold::Reject, F::Error),
                    ] {
                        let policy = Policy {
                            gap: g,
                            overlap: f,
                            ..PRE_TRANSITION
                        };
                        let clock = Clock {
                            initial: old,
                            changes: vec![(at, new)],
                            gap,
                            fold,
                        };
                        let want = clock.resolve(local).map_err(|e| match e {
                            Problem::Missing => Error::MissingTime,
                            Problem::Repeated => Error::RepeatedTime,
                            Problem::Incomplete => unreachable!(),
                        });
                        let actual = p.resolve(policy).map(|r| match r {
                            Resolution::Skipped => vec![],
                            Resolution::One(a) => vec![a],
                            Resolution::Both(a, b) => vec![a, b],
                        });
                        let expected = want
                            .as_ref()
                            .map(|ts| {
                                ts.iter()
                                    .map(|&t| {
                                        let offset = if t < at { old } else { new };
                                        ZonedTime {
                                            instant: instant(t),
                                            offset: offset as i32,
                                            local: label(t + offset).parse().unwrap(),
                                        }
                                    })
                                    .collect::<Vec<_>>()
                            })
                            .map_err(Clone::clone);
                        assert_eq!(actual, expected, "{name} {text} {policy:?}");
                        let queried = schedule
                            .compile_in(zone, policy)
                            .and_then(|plan| {
                                plan.between(
                                    instant(at - 172800)..instant(at + 172800),
                                    Limits::default(),
                                )
                            })
                            .map(|page| page.items);
                        assert_eq!(
                            queried,
                            want.map(|ts| ts.into_iter().map(instant).collect())
                        );
                    }
                }
            }
        }
    }
}

/// Real clocks with a gap and a fold, as fixed fixtures. Each offset
/// applies from its instant on.
type Fixture = (&'static str, i64, [(&'static str, i64); 2]);
const CLOCKS: [Fixture; 3] = [
    (
        "America/New_York",
        -18000,
        [("20240310T070000", -14400), ("20241103T060000", -18000)],
    ),
    (
        "Europe/London",
        0,
        [("20240331T010000", 3600), ("20241027T010000", 0)],
    ),
    (
        "Australia/Lord_Howe",
        39600,
        [("20240406T150000", 37800), ("20241005T153000", 39600)],
    ),
];

proptest! {
    #![proptest_config(ProptestConfig {
        failure_persistence: Some(Box::new(FileFailurePersistence::WithSource(
            "proptest-regressions",
        ))),
        ..ProptestConfig::default()
    })]

    // Walk real time in the model and compare every public query, on a
    // caller table and on the bundled zone. Selectors always keep the
    // DTSTART label, which a gap can still move to an unselected reading.
    #[test]
    fn elapsed_sub_daily_rules(
        (clock, change, freq, stride) in (0usize..3, 0usize..2, 0usize..3, 0usize..6),
        lead in -3 * 86400i64..7200,
        aligned in any::<bool>(),
        (gap, fold) in (0usize..4, 0usize..4),
        parts in 0u32..128,
        (extra, position) in (0u32..60, any::<bool>()),
        bound in prop_oneof![
            Just(None),
            (1usize..40).prop_map(|n| Some(Bound::Count(n))),
            (0i64..4 * 86400).prop_map(|n| Some(Bound::Utc(n))),
            (0i64..4 * 86400).prop_map(|n| Some(Bound::Civil(n))),
        ],
        (explicit, addition, exclusion) in (any::<bool>(), 0i64..200, 0i64..60),
        (skip, items) in (-20i64..60, 1usize..9),
    ) {
        use chrono::{Datelike, Timelike};
        use occura::recurrence::{
            Error, Gap as G, IanaZone, Occurrences, Overlap as F, Policy, Reason, Transition, Zone,
            PRE_TRANSITION,
        };
        let instant = |s| Instant::from_unix(s).unwrap();
        let civil = |s| chrono::DateTime::from_timestamp(s, 0).unwrap().naive_utc();
        let label = |s| civil(s).format("%Y%m%dT%H%M%S").to_string();

        let (name, initial, changes) = CLOCKS[clock];
        let changes = changes.map(|(utc, offset)| {
            let at = NaiveDateTime::parse_from_str(utc, "%Y%m%dT%H%M%S").unwrap();
            (at.and_utc().timestamp(), offset)
        });
        let (gap, g) = [
            (Gap::Forward, G::ShiftForward),
            (Gap::Backward, G::ShiftBackward),
            (Gap::Boundary, G::Transition),
            (Gap::Skip, G::Skip),
        ][gap];
        let (fold, f) = [
            (Fold::Earlier, F::Earlier),
            (Fold::Later, F::Later),
            (Fold::Both, F::Both),
            (Fold::Skip, F::Skip),
        ][fold];
        let clock = Clock { initial, changes: changes.to_vec(), gap, fold };
        let (freq, unit, word, intervals) = [
            (Secondly, 1, "SECONDLY", [1, 7, 600, 1800, 5400, 86400]),
            (Minutely, 60, "MINUTELY", [1, 15, 30, 45, 90, 1440]),
            (Hourly, 3600, "HOURLY", [1, 2, 3, 5, 24, 25]),
        ][freq];
        let interval = intervals[stride];
        let step = unit * interval;

        // Short steps start near the change, so that a few hundred reach it.
        let at = changes[change].0;
        let old = if change == 0 { initial } else { changes[0].1 };
        let mut seed = at + old + lead.max(-100 * step);
        if aligned {
            seed = seed.div_euclid(1800) * 1800;
        }
        let first = civil(seed);
        let mut rule = Rule::new(freq);
        rule.interval = interval as u32;
        let mut text = format!("FREQ={word};INTERVAL={interval}");
        let mut part = |bit: u32, key: &str, target: &mut Vec<u32>, values: Vec<u32>| {
            if parts & (1 << bit) != 0 {
                let list: Vec<_> = values.iter().map(u32::to_string).collect();
                text += &format!(";{key}={}", list.join(","));
                *target = values;
            }
        };
        part(0, "BYHOUR", &mut rule.hours, vec![first.hour(), extra % 24]);
        part(1, "BYMONTH", &mut rule.months, vec![first.month()]);
        if freq != Hourly {
            part(2, "BYMINUTE", &mut rule.minutes, vec![first.minute(), extra]);
        }
        if freq == Secondly {
            part(3, "BYSECOND", &mut rule.seconds, vec![first.second(), extra]);
        }
        let mut days = Vec::new();
        part(4, "BYMONTHDAY", &mut days, vec![first.day(), 1 + extra % 28]);
        rule.month_days = days.into_iter().map(|d| d as i32).collect();
        if parts & 32 != 0 {
            let day = first.weekday().num_days_from_monday();
            rule.weekdays = vec![(0, day), (0, extra % 7)];
            let names = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
            text += &format!(";BYDAY={},{}", names[day as usize], names[extra as usize % 7]);
        }
        if position && text.contains(";BY") {
            rule.positions = vec![1, -1];
            text += ";BYSETPOS=1,-1";
        }

        let start = clock.resolve(seed).unwrap();
        let mut basis = format!(";TZID={name}");
        let mut count = None;
        let mut until = None;
        match bound {
            None => {}
            Some(Bound::Count(n)) => {
                count = Some(n);
                text += &format!(";COUNT={n}");
            }
            Some(Bound::Utc(n)) => {
                // Often the bound is a step, which it includes.
                let end = match start.first() {
                    Some(s) if aligned => s + n / step * step,
                    _ => at - 7200 + n,
                };
                until = Some(vec![end]);
                text += &format!(";UNTIL={}Z", label(end));
            }
            Some(Bound::Civil(n)) => {
                let n = if aligned { n / step * step } else { n };
                basis = String::new();
                until = Some(clock.resolve(seed + n).unwrap());
                text += &format!(";UNTIL={}", label(seed + n));
            }
        }
        let (add, omit) = (seed + addition * 600, seed + exclusion * step);
        let mut source = format!("DTSTART{basis}:{}\nRRULE:{text}", label(seed));
        // Without explicit dates, successor queries can use shortcuts.
        let (mut added, mut removed) = (vec![], vec![]);
        if explicit {
            source += &format!("\nRDATE{basis}:{}\nEXDATE{basis}:{}", label(add), label(omit));
            added = clock.resolve(add).unwrap();
            removed = clock.resolve(omit).unwrap();
        }
        let schedule = Schedule::parse(&source).unwrap();
        let policy = Policy { gap: g, overlap: f, ..PRE_TRANSITION }.elapsed();
        let table = changes.map(|(at, offset)| Transition {
            at: instant(at),
            offset: offset as i32,
        });
        let iana = IanaZone::load(name).unwrap();
        for zone in [Zone::new(name, "table", initial as i32, &table).unwrap(), iana.as_zone()] {
            let plan = schedule.compile_in(zone, policy);
            // A UTC bound before the start is reported first.
            let late = |end: &[i64]| start.first().is_some_and(|s| end[0] < *s);
            let utc = matches!(bound, Some(Bound::Utc(_)));
            let expected_error = match &until {
                Some(end) if utc && late(end) => Some(Error::Invalid(Reason::UntilBeforeStart)),
                _ if start.len() != 1 => Some(Error::Unsupported(Reason::ElapsedInstant)),
                Some(end) if end.len() != 1 => Some(Error::Unsupported(Reason::ElapsedInstant)),
                Some(end) if late(end) => Some(Error::Invalid(Reason::UntilBeforeStart)),
                _ => None,
            };
            if let Some(error) = expected_error {
                prop_assert_eq!(plan.unwrap_err(), error, "{}", source);
                continue;
            }
            let plan = plan.unwrap();
            // Results are complete through the horizon.
            // The fixtures hold until the first change of 2025.
            let horizon = start[0] + (400 * step).max(86400);
            let horizon = horizon.min(1_735_689_600);
            let last = until.as_ref().map_or(horizon, |end| end[0].min(horizon));
            let walked = clock.elapsed(start[0], step, last, count, |s| rule.admits(civil(s)));
            let complete = until.as_ref().is_some_and(|end| end[0] <= horizon)
                || count == Some(walked.len());
            let mut all: Vec<_> = walked.into_iter().chain(added.iter().copied())
                .filter(|x| *x <= horizon && !removed.contains(x))
                .collect();
            all.sort_unstable();
            all.dedup();
            let far = added.iter().any(|&x| x > horizon);

            let work = 100_000;
            let lo = (start[0] + skip * step).min(horizon);
            let window = instant(lo)..instant(horizon + 1);
            let visible: Vec<_> = all.iter().copied().filter(|&x| x >= lo).map(instant).collect();
            let limits = Limits { items, work };
            let mut found = Vec::new();
            let mut page = plan.between(window.clone(), limits).unwrap();
            loop {
                found.extend_from_slice(&page.items);
                prop_assert!(page.items.len() <= items);
                let Some(cursor) = page.more else { break };
                prop_assert_eq!((page.items.len(), Some(&cursor)), (items, page.items.last()));
                page = plan.resume(window.clone(), cursor, limits).unwrap();
                prop_assert!(!page.items.is_empty());
            }
            prop_assert_eq!(&found, &visible, "{}", source);
            prop_assert_eq!(plan.first_in(window, work).unwrap(), visible.first().copied());
            let edges = [lo - 1, at - 1, at, at + 1, start[0] - 1, start[0]];
            for x in all.iter().copied().take(60).chain(edges) {
                if x > horizon {
                    continue;
                }
                prop_assert_eq!(plan.matches(instant(x), work), Ok(all.contains(&x)));
                let next = all.iter().copied().find(|&y| y > x).map(|y| Next::At(instant(y)));
                match next {
                    Some(next) => prop_assert_eq!(plan.next(instant(x), work), Ok(next), "{}", source),
                    None if complete && !far => {
                        prop_assert_eq!(plan.next(instant(x), work), Ok(Next::Exhausted))
                    }
                    None => {}
                }
            }
        }
    }
}
