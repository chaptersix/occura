#![cfg(feature = "recurrence")]
use occura::recurrence::*;

#[test]
fn checked_civil_and_utc() {
    let leap = LocalDateTime::new(2024, 2, 29, 23, 59, 59).unwrap();
    assert_eq!(leap.to_string(), "20240229T235959");
    assert_eq!(leap.to_string().parse(), Ok(leap));
    assert_eq!(
        Instant::utc(2024, 2, 29, 23, 59, 59),
        "20240229T235959Z".parse()
    );
    for y in [-1, 0, 2025, 10000, i32::MAX] {
        assert!(LocalDateTime::new(y, 2, 29, 0, 0, 0).is_err());
    }
    assert!(Instant::utc(2025, 1, 1, 24, 0, 0).is_err());
    assert_eq!(
        Instant::utc(2025, 1, 1, 0, 0, 60),
        Err(Error::Unsupported(Reason::LeapSecond))
    );
}

#[test]
fn preview_survives_unrepresentable_projection() {
    let zone = Zone::new("East", "v1", 3600, &[]).unwrap();
    let p = zone.preview("00010101T000000".parse().unwrap()).unwrap();
    assert_eq!(p.mapping(), LocalMapping::Unique { offset: 3600 });
    assert_eq!(p.resolve(PRE_TRANSITION), Err(Error::OutOfRange));
}

#[cfg(feature = "iana")]
#[test]
fn new_york() -> Result<(), Error> {
    let ny = IanaZone::load("America/New_York")?;
    let zone = ny.as_zone();
    let requested = LocalDateTime::new(2025, 3, 9, 2, 30, 0)?;
    let spring = zone.preview(requested)?;
    assert_eq!(spring.requested(), requested);
    assert_eq!(
        spring.mapping(),
        LocalMapping::Gap(OffsetChange {
            at: Instant::utc(2025, 3, 9, 7, 0, 0)?,
            before: -18000,
            after: -14400,
        })
    );
    assert_eq!(spring.resolve(LITERAL_CLOCK)?, Resolution::Skipped);
    for (gap, local, utc, offset) in [
        (
            Gap::ShiftForward,
            "20250309T033000",
            "20250309T073000Z",
            -14400,
        ),
        (
            Gap::ShiftBackward,
            "20250309T013000",
            "20250309T063000Z",
            -18000,
        ),
        (
            Gap::Transition,
            "20250309T030000",
            "20250309T070000Z",
            -14400,
        ),
    ] {
        let policy = Policy {
            gap,
            ..PRE_TRANSITION
        };
        assert_eq!(
            spring.resolve(policy)?,
            Resolution::One(ZonedTime {
                local: local.parse()?,
                instant: utc.parse()?,
                offset,
            })
        );
    }
    let fall = zone.preview("20251102T013000".parse()?)?;
    assert_eq!(
        fall.mapping(),
        LocalMapping::Overlap(OffsetChange {
            at: Instant::utc(2025, 11, 2, 6, 0, 0)?,
            before: -14400,
            after: -18000,
        })
    );
    let Resolution::Both(a, b) = fall.resolve(LITERAL_CLOCK)? else {
        panic!()
    };
    assert_eq!(
        (a.instant, b.instant),
        ("20251102T053000Z".parse()?, "20251102T063000Z".parse()?)
    );
    assert_eq!((a.local, b.local), (fall.requested(), fall.requested()));
    Ok(())
}

#[test]
fn midnight_gap_projects_dates_and_resumes_fold_branches() -> Result<(), Error> {
    let epoch = Instant::from_unix(0)?;
    let fold = Instant::from_unix(3 * 86400)?;
    let changes = [
        Transition {
            at: epoch,
            offset: 3600,
        },
        Transition {
            at: fold,
            offset: 0,
        },
    ];
    let zone = Zone::new("Test", "v1", 0, &changes)?;
    let midnight = LocalDateTime::new(1970, 1, 1, 0, 0, 0)?;
    let p = zone.preview(midnight)?;
    let back = Policy {
        gap: Gap::ShiftBackward,
        ..PRE_TRANSITION
    };
    let Resolution::One(hit) = p.resolve(back)? else {
        panic!()
    };
    assert_eq!(hit.local.date(), (1969, 12, 31));
    assert_eq!(hit.local.time(), (23, 0, 0));
    let dates = Schedule::parse("DTSTART;VALUE=DATE:19700101\nRRULE:FREQ=DAILY;COUNT=4")?;
    let plan = dates.compile_in(zone, LITERAL_CLOCK)?;
    let first = Instant::from_unix(3 * 86400 - 3600)?;
    let range = first..Instant::from_unix(3 * 86400 + 1)?;
    let limits = Limits { items: 1, work: 8 };
    let page = plan.between(range.clone(), limits)?;
    assert_eq!(page.items, [first]);
    assert_eq!(plan.next(first, Limits::default().work)?, Next::At(fold));
    assert_eq!(
        plan.resume(range, page.more.unwrap(), limits)?.items,
        [fold]
    );
    Ok(())
}

#[test]
fn end_of_era_rejects_out_of_range_images() -> Result<(), Error> {
    let zone = Zone::new("West", "v1", -3600, &[])?;
    let end = LocalDateTime::new(9999, 12, 31, 23, 59, 59)?;
    assert_eq!(
        zone.preview(end)?.resolve(PRE_TRANSITION),
        Err(Error::OutOfRange)
    );
    Ok(())
}
