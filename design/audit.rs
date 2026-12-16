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
