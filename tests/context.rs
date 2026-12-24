#![cfg(feature = "recurrence")]
use occura::recurrence::*;

#[test]
fn local_authoring_and_policies() -> Result<(), Error> {
    let changes = [Transition {
        at: Instant::from_unix(0)?,
        offset: 3600,
    }];
    let zone = Zone::new("Test", "before", 0, &changes)?;
    let start = LocalDateTime::new(1970, 1, 1, 0, 30, 0)?;
    let s = Schedule::from_local(start, "Test", RRule::parse("FREQ=DAILY;COUNT=2")?)?;
    assert_eq!(Schedule::parse(s.source())?.basis(), s.basis());
    let context = Context::new(zone.clone(), Profile::Rfc5545V1);
    assert_eq!(context.policy(), PRE_TRANSITION);
    assert_eq!(context.zone().version(), "before");
    let after = Instant::from_unix(-1)?;
    let limits = Limits::default();
    assert_eq!(
        context.compile(&s)?.next(after, limits.work)?,
        Next::At(Instant::from_unix(1800)?)
    );
    let custom = context
        .clone()
        .with_gap(Gap::Skip)
        .with_overlap(Overlap::Both);
    assert_eq!(custom.profile(), Profile::Rfc5545V1);
    assert_eq!(custom.overrides(), (Some(Gap::Skip), Some(Overlap::Both)));
    assert_eq!(custom.policy(), LITERAL_CLOCK);
    let plan = custom.compile(&s)?;
    let next = Instant::from_unix(84600)?;
    assert_eq!(plan.next(after, limits.work)?, Next::At(next));
    assert_eq!(plan.next_at_or_after(next, limits.work)?, Next::At(next));
    assert!(plan.matches(next, limits.work)?);
    // The window excludes its end.
    let end = Instant::from_unix(84601)?;
    assert_eq!(plan.between(after..next, limits)?.items, []);
    assert_eq!(plan.between(after..end, limits)?.items, [next]);
    assert_eq!(
        context.with_gap(Gap::Error).compile(&s).unwrap_err(),
        Error::MissingTime
    );
    assert_eq!(
        Context::new(zone, Profile::LiteralClockV1).policy(),
        LITERAL_CLOCK
    );
    for name in ["", "Test\nEXDATE", "A:B", "A;B", "A\"B"] {
        assert!(Schedule::from_local(start, name, RRule::parse("FREQ=DAILY")?).is_err());
    }
    Ok(())
}

#[test]
fn utc_single_occurrence() -> Result<(), Error> {
    let t = Instant::from_unix(0)?;
    let s = Schedule::from_rule(t, RRule::parse("FREQ=DAILY;COUNT=1")?)?;
    let plan = s.compile()?;
    let limits = Limits::default();
    assert_eq!(plan.next(t, limits.work)?, Next::Exhausted);
    assert_eq!(plan.next_at_or_after(t, limits.work)?, Next::At(t));
    assert!(plan.matches(t, limits.work)?);
    let empty = Page {
        items: vec![],
        more: None,
    };
    assert_eq!(plan.between(t..t, limits)?, empty);
    Ok(())
}

#[test]
fn upgrade_diff_is_complete_or_fails() -> Result<(), Error> {
    let a = Zone::new("Test", "v1", 0, &[])?;
    let changes = [Transition {
        at: Instant::from_unix(86400)?,
        offset: 3600,
    }];
    let b = Zone::new("Test", "v2", 0, &changes)?;
    let context = Context::new(a, Profile::Rfc5545V1);
    let s = Schedule::parse("DTSTART;TZID=Test:19700101T090000\nRRULE:FREQ=DAILY;COUNT=3")?;
    let old = context.compile(&s)?;
    let range = Instant::from_unix(0)?..Instant::from_unix(259200)?;
    let diff = context.compare_zone(&s, b.clone(), range.clone(), Limits::default())?;
    assert_eq!(
        diff.added,
        [Instant::from_unix(115200)?, Instant::from_unix(201600)?]
    );
    assert_eq!(
        diff.removed,
        [Instant::from_unix(118800)?, Instant::from_unix(205200)?]
    );
    assert_eq!(
        old.between(range.clone(), Limits::default())?.items,
        [32400, 118800, 205200].map(|t| Instant::from_unix(t).unwrap())
    );
    assert_eq!(
        context.compare_zone(
            &s,
            b.clone(),
            range.clone(),
            Limits {
                work: 100,
                items: 2
            }
        ),
        Err(Error::InputLimit)
    );
    assert_eq!(
        context.compare_zone(&s, b, range.clone(), Limits { work: 1, items: 10 }),
        Err(Error::BudgetExceeded)
    );
    assert_eq!(
        context.compare_zone(
            &s,
            Zone::new("Other", "v2", 0, &[])?,
            range,
            Limits::default()
        ),
        Err(Error::MissingZone)
    );
    Ok(())
}
