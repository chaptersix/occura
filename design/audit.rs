//! Extended checks, separate from shrinking and corpus-guided exploration.
mod model;
use chrono::{Datelike, NaiveDate};
use occura::recurrence::Instant;

#[test]
#[ignore = "full supported Gregorian domain, run in release mode"]
fn every_utc_midnight() {
    let first = NaiveDate::from_ymd_opt(1, 1, 1).unwrap();
    let mut n = 0;
    for d in first.iter_days().take_while(|d| d.year() <= 9999) {
        let text = format!("{:04}{:02}{:02}T000000Z", d.year(), d.month(), d.day());
        let seconds = d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
        let t = Instant::from_unix(seconds).unwrap();
        assert_eq!(t.to_string(), text);
        assert_eq!(
            text.parse::<Instant>().unwrap().unix_seconds(),
            seconds,
            "{d}"
        );
        n += 1;
    }
    assert_eq!(n, 3_652_059);
}

#[test]
#[ignore = "supply a fresh 120000-byte sample or a saved file via OCCURA_SAMPLE"]
fn fixed_size_utc_sample() {
    let bytes =
        std::fs::read(std::env::var_os("OCCURA_SAMPLE").expect("set OCCURA_SAMPLE")).unwrap();
    assert_eq!(bytes.len(), 10_000 * 12);
    for &row in bytes.as_chunks::<12>().0 {
        model::check(row);
    }
}

#[test]
#[ignore = "one million UTC time tokens, run in release mode"]
fn every_epoch_time_token() {
    use occura::recurrence::Error;

    let mut counts = [0; 3];
    for n in 0..1_000_000 {
        let text = format!("19700101T{n:06}Z");
        let (h, m, s) = (n / 10000, n / 100 % 100, n % 100);
        let result = text.parse::<Instant>();
        if s == 60 {
            assert!(matches!(result, Err(Error::Unsupported(_))), "{text}");
            counts[0] += 1;
        } else if h < 24 && m < 60 && s < 60 {
            assert_eq!(
                result.unwrap().unix_seconds(),
                h * 3600 + m * 60 + s,
                "{text}"
            );
            counts[1] += 1;
        } else {
            assert!(matches!(result, Err(Error::Invalid(_))), "{text}");
            counts[2] += 1;
        }
    }
    assert_eq!(counts, [10_000, 86_400, 903_600]);
}

#[test]
#[ignore = "one public query pair per supported civil day, run in release mode"]
fn secondly_across_civil_days() {
    use occura::recurrence::{Next, Schedule};
    let schedule = Schedule::parse("DTSTART:00010101T000000Z\nRRULE:FREQ=SECONDLY").unwrap();
    let plan = schedule.compile().unwrap();
    let first = NaiveDate::from_ymd_opt(1, 1, 1).unwrap();
    let mut days = 0;
    for d in first.iter_days().take_while(|d| d.year() <= 9999) {
        // 7919 is coprime to 86400. Each cycle visits every clock value.
        let second = (days * 7919_i64) % 86400;
        let midnight = d.and_hms_opt(0, 0, 0).unwrap().and_utc().timestamp();
        let t = Instant::from_unix(midnight + second).unwrap();
        assert_eq!(plan.matches(t, 1), Ok(true), "{d}");
        let next = Instant::from_unix(midnight + second + 1).unwrap();
        assert_eq!(plan.next(t, 1), Ok(Next::At(next)), "{d}");
        days += 1;
    }
    assert_eq!(days, 3_652_059);
    let last: Instant = "99991231T235959Z".parse().unwrap();
    assert_eq!(plan.matches(last, 1), Ok(true));
    assert_eq!(plan.next(last, 0), Ok(Next::Exhausted));
}
