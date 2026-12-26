//! What is not a unit of work takes "a bounded number of operations per call or
//! per unit" (docs/engine.md, "What work promises"). So the spread of the offsets
//! of a zone is found once, also if its first change is at the first supported
//! instant. Each range and each step of a set read all 65,536 changes again.
#![cfg(feature = "recurrence")]
use occura::recurrence::{
    Error, Instant, Limits, RecurrenceSet, Schedule, Series, Transition, Zone, PRE_TRANSITION,
};
use std::time::{Duration, Instant as Clock};

fn day(n: i64) -> Instant {
    Instant::from_unix(-62_135_596_800 + n * 86_400).unwrap()
}

/// The time to build a series with ranges, of a query on it and of one on a set,
/// in a zone whose first change is `second` seconds after the first instant.
fn times(second: i64) -> Result<[Duration; 3], Error> {
    let changes: Vec<_> = (0..65_536)
        .map(|i| Transition {
            at: match i {
                0 => Instant::from_unix(-62_135_596_800 + second).unwrap(),
                _ => day(2 * i + 2),
            },
            offset: if i % 2 == 0 { 3600 } else { 0 },
        })
        .collect();
    let zone = Zone::new("Z", "1", 0, &changes)?;
    let plan = Schedule::parse("DTSTART;TZID=Z:00010110T120000\nDURATION:P1D\nRRULE:FREQ=DAILY")?
        .compile_in(zone, PRE_TRANSITION)?;
    let ranges = |lines: &str| {
        (0..2000).fold(Series::builder(plan.clone()), |series, i| {
            let date = day(20 + i).to_string()[..8].to_string();
            series.with_override(&format!(
                "RECURRENCE-ID;TZID=Z;RANGE=THISANDFUTURE:{date}T120000\n{}",
                lines.replace("DATE", &date),
            ))
        })
    };
    let clock = Clock::now();
    ranges("DTSTART;TZID=Z:DATET130000\nDURATION:P1D").build()?;
    let build = clock.elapsed();
    // These keep the length of the plan.
    let series = ranges("").build()?;
    let window = day(1000)..day(1010);
    let clock = Clock::now();
    assert_eq!(
        series.overlapping(window, Limits::default())?.items().len(),
        11
    );
    let query = clock.elapsed();
    let set = RecurrenceSet::new().include(plan);
    let limits = Limits {
        items: 2000,
        ..Limits::default()
    };
    let clock = Clock::now();
    assert_eq!(
        set.overlapping(day(1000)..day(9000), limits)?.items().len(),
        2000
    );
    Ok([build, query, clock.elapsed()])
}

/// It took from 0.8 to 1.8 seconds longer for each of the three in a debug build.
#[test]
fn the_spread_of_a_zone_is_found_once() {
    let (first, later) = (times(0).unwrap(), times(1).unwrap());

    for (first, later) in first.into_iter().zip(later) {
        assert!(
            first < later * 8 + Duration::from_millis(200),
            "{first:?}, {later:?}"
        );
    }
}
