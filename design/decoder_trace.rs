//! Standalone observer compiled by proof_audit. Include the production
//! parser in this crate to observe private fields without adding a public API.
#![allow(dead_code)]
extern crate alloc;
#[allow(unused_attributes)]
#[path = "../src/lib.rs"]
mod calendar_api;
use calendar_api::{days_in_month, is_valid_date};
#[path = "../src/recurrence/calendar.rs"]
mod calendar;
use calendar::Instant;
#[path = "../src/recurrence/reason.rs"]
mod reason;
use reason::Reason;

#[derive(Debug)]
pub enum Error {
    Invalid(Reason),
    Unsupported(Reason),
    InputLimit,
    OutOfRange,
}
enum Basis {
    Utc,
    Floating,
    Date,
    Zoned(String),
}

mod observer {
    include!("../src/recurrence/rule.rs");

    pub fn snapshot(text: &str) -> std::string::String {
        let r = RRule::parse(text).unwrap();
        assert_eq!(r.source(), text);
        assert!(!r.date_clocks_ignored);
        let bound = match r.until {
            None => vec![],
            Some(Until::Utc(t)) => vec![0, t.0],
            Some(Until::Floating(t)) => vec![1, t],
            Some(Until::Date(t)) => vec![2, t],
        };
        let freq = match r.freq {
            Secondly => 0,
            Minutely => 1,
            Hourly => 2,
            Daily => 3,
            Weekly => 4,
            Monthly => 5,
            Yearly => 6,
        };
        let count: Vec<_> = r.count.into_iter().collect();
        let weekdays: Vec<_> = r
            .weekdays
            .iter()
            .copied()
            .flat_map(|(n, d)| [n, d])
            .collect();
        format!("[[{freq}],[{}],{count:?},{bound:?},{:?},{:?},{weekdays:?},{:?},{:?},{:?},{:?},{:?},{:?},[{}]]",
            r.interval,r.months,r.days,r.hours,r.minutes,r.seconds,r.year_days,r.weeks,r.positions,r.wkst)
    }
}

fn main() {
    for text in std::env::args().skip(1) {
        println!("{}", observer::snapshot(&text));
    }
}
