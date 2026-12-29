//! `open_temporal_spec` against the engine's `temporal::Spec`, built beside it
//! from the same numbers. Hand-derived instants are from docs/temporal.md.
use occura::recurrence::temporal::{Calendar, CronString, Field, Interval, Range, Spec, SpecPlan};
use occura::recurrence::{
    Error, IanaZone, Instant, Length, Limits, Next, Reason, LITERAL_CLOCK, PRE_TRANSITION,
};
use occura_host::{
    open_temporal_spec, versions, Detail, Handle, NamedPolicy, Page, Status, Stop,
    TemporalCalendar, TemporalSpec,
};

const EFFORT: u32 = 100_000;
const NEW_YORK: &str = "America/New_York";

fn at(text: &str) -> i64 {
    text.parse::<Instant>().unwrap().unix_seconds()
}

/// Weekdays at 09:30.
const WEEKDAYS: TemporalCalendar<'static> = TemporalCalendar {
    second: &[[0, 0, 0]],
    minute: &[[30, 0, 0]],
    hour: &[[9, 0, 0]],
    day_of_month: &[[1, 31, 0]],
    month: &[[1, 12, 0]],
    year: &[],
    day_of_week: &[[1, 5, 0]],
    comment: "work",
};

/// Every minute of 25 December.
const CHRISTMAS: TemporalCalendar<'static> = TemporalCalendar {
    second: &[[0, 0, 0]],
    minute: &[[0, 59, 0]],
    hour: &[[0, 23, 0]],
    day_of_month: &[[25, 0, 0]],
    month: &[[12, 0, 0]],
    year: &[],
    day_of_week: &[[0, 6, 0]],
    comment: "",
};

/// Half past one and half past two every night, which meets every gap and
/// overlap of New York.
const NIGHT: TemporalCalendar<'static> = TemporalCalendar {
    second: &[[0, 0, 0]],
    minute: &[[30, 0, 0]],
    hour: &[[1, 2, 0]],
    day_of_month: &[[1, 31, 0]],
    month: &[[1, 12, 0]],
    year: &[[2025, 2026, 0]],
    day_of_week: &[[0, 6, 0]],
    comment: "",
};

fn calendar(flat: &TemporalCalendar) -> Calendar {
    let fields = [
        (Field::Second, flat.second),
        (Field::Minute, flat.minute),
        (Field::Hour, flat.hour),
        (Field::DayOfMonth, flat.day_of_month),
        (Field::Month, flat.month),
        (Field::Year, flat.year),
        (Field::DayOfWeek, flat.day_of_week),
    ];
    let empty = Calendar::new().with_comment(flat.comment).unwrap();
    fields.into_iter().fold(empty, |calendar, (field, ranges)| {
        let ranges: Vec<_> = ranges
            .iter()
            .map(|&[a, b, c]| Range::new(a, b, c))
            .collect();
        calendar.with(field, &ranges).unwrap()
    })
}

fn engine(flat: &TemporalSpec) -> Spec {
    let mut spec = Spec::new();
    for c in flat.calendars {
        spec = spec.calendar(calendar(c)).unwrap();
    }
    for &[every, phase] in flat.intervals {
        spec = spec.interval(Interval::new(every, phase).unwrap()).unwrap();
    }
    for text in flat.cron_strings {
        spec = spec.cron_string(CronString::parse(text).unwrap()).unwrap();
    }
    for c in flat.exclusions {
        spec = spec.exclude(calendar(c)).unwrap();
    }
    if let Some(t) = flat.start {
        spec = spec.starting(Instant::from_unix(t).unwrap());
    }
    if let Some(t) = flat.end {
        spec = spec.ending(Instant::from_unix(t).unwrap());
    }
    spec
}

fn plan(
    flat: &TemporalSpec,
    zone: Option<&str>,
    policy: Option<NamedPolicy>,
    length: Option<&str>,
) -> Result<SpecPlan, Error> {
    let spec = engine(flat);
    let policy = policy.map(|p| match p {
        NamedPolicy::PreTransition => PRE_TRANSITION,
        NamedPolicy::LiteralClock => LITERAL_CLOCK,
        NamedPolicy::Reject => occura::recurrence::Policy {
            gap: occura::recurrence::Gap::Error,
            overlap: occura::recurrence::Overlap::Error,
            ..PRE_TRANSITION
        },
        other => panic!("{other:?}"),
    });
    let mut plan = match zone {
        Some(name) => spec.compile_in(IanaZone::load(name)?.as_zone(), policy)?,
        None => spec.compile()?,
    };
    if let Some(length) = length {
        plan = plan.lasting(length.parse::<Length>()?)?;
    }
    Ok(plan)
}

fn found(next: Result<Next, Error>) -> Result<i64, Stop> {
    match next {
        Ok(Next::At(t)) => Ok(t.unix_seconds()),
        Ok(Next::KnownEmpty) => Err(stop(Status::KnownEmpty)),
        Ok(Next::Exhausted) => Err(stop(Status::Exhausted)),
        Err(error) => Err(error.into()),
    }
}

/// A `Stop` of a status without a reason, which only the crate can build.
fn stop(status: Status) -> Stop {
    let zone = match status {
        Status::KnownEmpty => open_temporal_spec(&TemporalSpec::default(), None, None, None)
            .and_then(|h| h.next(0, 1)),
        Status::Exhausted => {
            let spec = TemporalSpec {
                calendars: &[WEEKDAYS],
                ..TemporalSpec::default()
            };
            open_temporal_spec(&spec, None, None, None)
                .and_then(|h| h.next(at("99991231T000000Z"), EFFORT))
        }
        other => panic!("{other:?}"),
    };
    zone.unwrap_err()
}

fn window(start: i64, end: i64) -> core::ops::Range<Instant> {
    Instant::from_unix(start).unwrap()..Instant::from_unix(end).unwrap()
}

/// Every query of the handle answers as the plan of the engine does.
fn compare(handle: &Handle, plan: &SpecPlan, from: i64, to: i64) {
    let instants = |page: occura::recurrence::Page| Page {
        items: page.items.into_iter().map(Instant::unix_seconds).collect(),
        more: page.more.map(Instant::unix_seconds),
    };
    let spans = |page: occura::recurrence::Spans| {
        let items: Vec<_> = page
            .items()
            .iter()
            .map(|i| [i.key(), i.start(), i.end()].map(Instant::unix_seconds))
            .collect();
        let more = page
            .more()
            .map(|(a, b)| (a.unix_seconds(), b.unix_seconds()));
        (items, more)
    };
    let flat = |page: occura_host::Spans| {
        let items: Vec<_> = page.items.iter().map(|i| [i.key, i.start, i.end]).collect();
        (items, page.more)
    };
    // Little effort as well, so that the two run out alike.
    for effort in [0, 3, EFFORT] {
        let limits = Limits {
            work: effort as usize,
            items: 4,
        };
        let mut after = from;
        for _ in 0..12 {
            let t = Instant::from_unix(after).unwrap();
            let next = handle.next(after, effort);
            assert_eq!(next, found(plan.next(t, effort as usize)));
            let Ok(next) = next else { break };
            let t = Instant::from_unix(next).unwrap();
            for probe in [next, next + 1] {
                let p = Instant::from_unix(probe).unwrap();
                let expected = plan.matches(p, effort as usize).map_err(Stop::from);
                assert_eq!(handle.matches(probe, effort), expected);
            }
            let expected = plan
                .end_of(t, effort as usize)
                .map(|end| end.map(Instant::unix_seconds))
                .map_err(Stop::from);
            assert_eq!(handle.end_of(next, effort), expected);
            after = next;
        }

        let page = handle.between(from, to, 4, effort);
        let expected = plan.between(window(from, to), limits);
        assert_eq!(page, expected.map(instants).map_err(Stop::from));
        if let Ok(Page {
            more: Some(last), ..
        }) = page
        {
            let cursor = Instant::from_unix(last).unwrap();
            let expected = plan.resume(window(from, to), cursor, limits);
            assert_eq!(
                handle.resume(from, to, last, 4, effort),
                expected.map(instants).map_err(Stop::from)
            );
        }

        let page = handle.overlapping(from, to, 4, effort).map(flat);
        let expected = plan.overlapping(window(from, to), limits);
        assert_eq!(page, expected.map(spans).map_err(Stop::from));
        if let Ok((_, Some((start, key)))) = page {
            let cursor = (
                Instant::from_unix(start).unwrap(),
                Instant::from_unix(key).unwrap(),
            );
            let expected = plan.resume_overlapping(window(from, to), cursor, limits);
            assert_eq!(
                handle
                    .resume_overlapping(from, to, start, key, 4, effort)
                    .map(flat),
                expected.map(spans).map_err(Stop::from)
            );
        }
    }
}

#[test]
fn a_union_with_an_exclusion() {
    let spec = TemporalSpec {
        calendars: &[WEEKDAYS],
        intervals: &[[6 * 3600, 0]],
        exclusions: &[CHRISTMAS],
        ..TemporalSpec::default()
    };
    let handle = open_temporal_spec(&spec, None, None, None).unwrap();
    // All of 25 December is out, and the 26th begins with the interval.
    let after = at("20251224T180000Z");
    assert_eq!(handle.next(after, EFFORT), Ok(at("20251226T000000Z")));
    assert_eq!(
        handle.between(at("20251226T060000Z"), at("20251226T120001Z"), 10, EFFORT),
        Ok(Page {
            items: vec![
                at("20251226T060000Z"),
                at("20251226T093000Z"),
                at("20251226T120000Z")
            ],
            more: None
        })
    );
    let previous = handle.previous(after, EFFORT).unwrap_err();
    assert_eq!(
        (previous.status, previous.detail),
        (Status::Unsupported, Detail::PreviousQuery)
    );
}

#[test]
fn parity_with_the_engine() {
    let cron_zone = &["30 1 * * *", "@every 6h/1h"][..];
    let named = &[
        "CRON_TZ=America/New_York 30 9 13 * fri",
        "CRON_TZ=America/New_York 0 2 * * sun",
    ][..];
    let all = TemporalSpec {
        calendars: &[WEEKDAYS, NIGHT],
        intervals: &[[86_400 * 3, 3600]],
        cron_strings: cron_zone,
        exclusions: &[CHRISTMAS],
        start: Some(at("20250101T000000Z")),
        end: Some(at("20261231T000000Z")),
    };
    let specs = [
        all,
        TemporalSpec {
            calendars: &[NIGHT],
            ..TemporalSpec::default()
        },
        TemporalSpec::default(),
        // A calendar with no field set matches nothing.
        TemporalSpec {
            calendars: &[TemporalCalendar::default()],
            ..TemporalSpec::default()
        },
    ];
    let policies = [
        None,
        Some(NamedPolicy::PreTransition),
        Some(NamedPolicy::LiteralClock),
        Some(NamedPolicy::Reject),
    ];
    // Around the gap and the overlap of 2025 in New York, and the end.
    let windows = [
        ("20250308T000000Z", "20250311T000000Z"),
        ("20251101T000000Z", "20251104T000000Z"),
        ("20261224T000000Z", "20270105T000000Z"),
    ];
    for spec in &specs {
        for zone in [None, Some(NEW_YORK)] {
            for policy in policies {
                for length in [None, Some("P1DT2H")] {
                    let handle = open_temporal_spec(spec, zone, policy, length).unwrap();
                    let plan = plan(spec, zone, policy, length).unwrap();
                    for (from, to) in windows {
                        compare(&handle, &plan, at(from), at(to));
                    }
                }
            }
        }
    }
    let spec = TemporalSpec {
        cron_strings: named,
        ..TemporalSpec::default()
    };
    let handle = open_temporal_spec(&spec, Some(NEW_YORK), None, Some("PT1H")).unwrap();
    let plan = plan(&spec, Some(NEW_YORK), None, Some("PT1H")).unwrap();
    compare(
        &handle,
        &plan,
        at("20250301T000000Z"),
        at("20250701T000000Z"),
    );
}

#[test]
fn faults_of_open() {
    let status = |spec: TemporalSpec, zone, length| {
        let stop = open_temporal_spec(&spec, zone, None, length).unwrap_err();
        (stop.status, stop.detail)
    };
    let invalid = |reason| (Status::Invalid, Detail::Engine(reason));
    let bad_hour = TemporalCalendar {
        hour: &[[24, 0, 0]],
        ..WEEKDAYS
    };
    let long = "x".repeat(201);
    let commented = TemporalCalendar {
        comment: &long,
        ..WEEKDAYS
    };
    let spec = TemporalSpec::default;
    let many = vec![[0, 0, 0]; 1025];
    let many = TemporalCalendar {
        second: &many,
        ..WEEKDAYS
    };
    let crowd = vec![[60, 0]; 1025];
    for (spec, expected) in [
        (
            TemporalSpec {
                calendars: &[bad_hour],
                ..spec()
            },
            invalid(Reason::TemporalRangeStart),
        ),
        (
            TemporalSpec {
                exclusions: &[commented],
                ..spec()
            },
            invalid(Reason::TemporalComment),
        ),
        (
            TemporalSpec {
                intervals: &[[0, 0]],
                ..spec()
            },
            invalid(Reason::TemporalZeroInterval),
        ),
        (
            TemporalSpec {
                cron_strings: &["@every 1h", "CRON_TZ=UTC 0 * * * *"],
                ..spec()
            },
            invalid(Reason::TemporalZoneConflict),
        ),
        (
            TemporalSpec {
                calendars: &[many],
                ..spec()
            },
            (Status::InputLimit, Detail::None),
        ),
        (
            TemporalSpec {
                intervals: &crowd,
                ..spec()
            },
            (Status::InputLimit, Detail::None),
        ),
        (
            TemporalSpec {
                start: Some(i64::MAX),
                ..spec()
            },
            (Status::OutOfRange, Detail::None),
        ),
        (
            TemporalSpec {
                end: Some(i64::MIN),
                ..spec()
            },
            (Status::OutOfRange, Detail::None),
        ),
    ] {
        // The spec is read first, so a bad length and zone come after it.
        assert_eq!(status(spec, Some("No/Zone"), Some("x")), expected);
    }
    // Then the length, the zone and the compiling.
    let named = TemporalSpec {
        cron_strings: &["CRON_TZ=Europe/Paris 0 * * * *"],
        ..spec()
    };
    assert_eq!(
        status(named, Some("No/Zone"), Some("x")),
        invalid(Reason::DurationSyntax)
    );
    assert_eq!(
        status(named, Some("No/Zone"), Some("PT0S")),
        invalid(Reason::ZeroLength)
    );
    let missing = (Status::MissingZone, Detail::None);
    assert_eq!(status(named, Some("No/Zone"), None), missing);
    assert_eq!(status(named, None, None), missing);
    assert_eq!(
        status(named, Some(NEW_YORK), None),
        invalid(Reason::TemporalZoneConflict)
    );
}

#[test]
fn the_profile_is_reported() {
    let profile = versions().temporal_spec;
    let contract = include_str!("../../docs/temporal.md");
    assert!(contract.contains(&format!("The profile is `{profile}`.")));
}

/// A binding can call a handle inside `catch_unwind`.
#[test]
fn handles_are_unwind_safe() {
    fn unwind_safe<T: std::panic::UnwindSafe + std::panic::RefUnwindSafe>() {}
    unwind_safe::<occura_host::Handle>();
    unwind_safe::<occura_host::Batch>();
}
