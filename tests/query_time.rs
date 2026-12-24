#![cfg(feature = "recurrence")]
use occura::recurrence::*;

#[test]
fn nanosecond_oracle() -> Result<(), Error> {
    let s = Schedule::parse("DTSTART:19691231T235958Z\nRRULE:FREQ=SECONDLY;COUNT=5")?;
    let plan = s.compile()?;
    let ticks: Vec<i64> = (-2..=2).collect();
    let ns = |s: i64| s * 1_000_000_000;
    let query = |n: i64| {
        QueryTime::from_unix(
            n.div_euclid(1_000_000_000),
            n.rem_euclid(1_000_000_000) as u32,
        )
        .unwrap()
    };
    let bounds: Vec<_> = (-3..=3)
        .flat_map(|s| [ns(s) - 1, ns(s), ns(s) + 1])
        .collect();
    for &a in &bounds {
        let t = query(a);
        let next = |inclusive: bool| {
            ticks
                .iter()
                .find(|&&s| ns(s) > a || inclusive && ns(s) == a)
                .map_or(Next::Exhausted, |&s| {
                    Next::At(Instant::from_unix(s).unwrap())
                })
        };
        assert_eq!(plan.next(t, Limits::default().work)?, next(false));
        assert_eq!(
            plan.next_at_or_after(t, Limits::default().work)?,
            next(true)
        );
        assert_eq!(
            plan.matches(t, Limits::default().work)?,
            ticks.iter().any(|&s| ns(s) == a)
        );
        for &b in &bounds {
            let actual = plan.between(t..query(b), Limits::default());
            if b < a {
                assert!(matches!(actual, Err(Error::Invalid(_))));
                continue;
            }
            let expected: Vec<_> = ticks
                .iter()
                .filter(|&&s| (a..b).contains(&ns(s)))
                .map(|&s| Instant::from_unix(s).unwrap())
                .collect();
            assert_eq!(actual?.items, expected);
        }
    }
    Ok(())
}

#[test]
fn edges_and_budgets() -> Result<(), Error> {
    let first = Instant::utc(1, 1, 1, 0, 0, 0)?;
    let last = Instant::utc(9999, 12, 31, 23, 59, 59)?;
    let s = Schedule::parse("DTSTART:00010101T000000Z\nRDATE:99991231T235959Z")?;
    let p = s.compile()?;
    let end = QueryTime::from_unix(last.unix_seconds(), 1)?;
    assert_eq!(
        p.next_at_or_after(first, Limits::default().work)?,
        Next::At(first)
    );
    assert_eq!(p.next(end, Limits::default().work)?, Next::Exhausted);
    assert_eq!(
        p.between(QueryTime::from(first)..end, Limits::default())?
            .items,
        [first, last]
    );
    assert_eq!(p.next_at_or_after(first, 0), Err(Error::BudgetExceeded));
    assert_eq!(
        Schedule::default()
            .compile()?
            .next_at_or_after(first, Limits::default().work)?,
        Next::KnownEmpty
    );
    assert!(QueryTime::from_unix(0, 1_000_000_000).is_err());
    Ok(())
}

#[cfg(feature = "std")]
#[test]
fn system_clock_boundaries() -> Result<(), Error> {
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    let s = Schedule::parse("DTSTART:19700101T000000Z")?;
    let p = s.compile()?;
    for delta in [
        Duration::ZERO,
        Duration::from_millis(1),
        Duration::new(3, 123456700),
    ] {
        for t in [UNIX_EPOCH - delta, UNIX_EPOCH + delta] {
            let q = QueryTime::try_from(t)?;
            assert_eq!(SystemTime::try_from(q)?, t);
            assert_eq!(p.matches(t, Limits::default().work)?, t == UNIX_EPOCH);
            assert_eq!(
                p.next(t, Limits::default().work)?,
                if t < UNIX_EPOCH {
                    Next::At(Instant::from_unix(0)?)
                } else {
                    Next::Exhausted
                }
            );
            assert_eq!(Instant::try_from(t).is_ok(), delta.is_zero());
        }
    }
    Ok(())
}

#[test]
fn fractional_window_preserves_lookahead_and_cursor() -> Result<(), Error> {
    let s = Schedule::parse("DTSTART:19691231T235959Z\nRRULE:FREQ=SECONDLY;COUNT=3")?;
    let plan = s.compile()?;
    let window = QueryTime::from_unix(-1, 1)?..QueryTime::from_unix(1, 1)?;
    let limits = Limits { items: 1, work: 2 };
    let first = plan.between(window.clone(), limits)?;
    assert_eq!(first.items, [Instant::from_unix(0)?]);
    let second = plan.resume(window.clone(), first.more.unwrap(), limits)?;
    assert_eq!(second.items, [Instant::from_unix(1)?]);
    assert_eq!(second.more, None);
    assert_eq!(
        plan.resume(window, Instant::from_unix(-1)?, limits),
        Err(Error::Invalid(Reason::Cursor))
    );
    Ok(())
}
