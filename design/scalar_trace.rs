//! Standalone observer compiled by proof_audit. Include the production
//! sources in this crate to call private scalar functions without adding a
//! public API. Each argument is one case. Each output line is the result as
//! a Lean term.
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
#[path = "../src/recurrence/resolution.rs"]
mod resolution;
#[path = "../src/recurrence/rule.rs"]
mod rule;
use rule::RRule;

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
// period.rs counts test effort through this function.
mod query {
    pub mod effort {
        pub fn spend() {}
    }
}

mod period {
    // proof_audit names a copy whose `//!` lines are plain comments, because
    // `include!` rejects inner documentation. Nothing else differs.
    include!(env!("OCCURA_PERIOD"));

    pub fn observe_rank(size: usize, position: i16) -> Option<usize> {
        position_rank(size, position)
    }
}

fn resolve(gap: &str, fold: &str, [t, a, b, l]: [i64; 4]) -> String {
    use resolution::{classify, Error, Gap, Hits, Overlap, Policy, PRE_TRANSITION};
    let policy = Policy {
        gap: match gap {
            "skip" => Gap::Skip,
            "forward" => Gap::ShiftForward,
            "backward" => Gap::ShiftBackward,
            "boundary" => Gap::Transition,
            "reject" => Gap::Error,
            _ => panic!("gap {gap}"),
        },
        overlap: match fold {
            "earlier" => Overlap::Earlier,
            "later" => Overlap::Later,
            "both" => Overlap::Both,
            "skip" => Overlap::Skip,
            "reject" => Overlap::Error,
            _ => panic!("overlap {fold}"),
        },
        ..PRE_TRANSITION
    };
    let offset = |n: i64| i32::try_from(n).unwrap();
    match classify(l, t, offset(a), offset(b)).and_then(|m| policy.resolve(m)) {
        Ok(Hits::Skipped) => ".ok []".into(),
        Ok(Hits::One(x)) => format!(".ok [{x}]"),
        Ok(Hits::Two(x, y)) => format!(".ok [{x}, {y}]"),
        Err(Error::MissingTime) => ".error .missing".into(),
        Err(Error::RepeatedTime) => ".error .repeated".into(),
        // The Lean model has no machine range, so no case may leave it.
        Err(Error::OutOfRange) => panic!("{t} {a} {b} {l} is out of range"),
    }
}

fn observe(case: &str) -> String {
    let words: Vec<_> = case.split(' ').collect();
    let n = |i: usize| words[i].parse::<i64>().unwrap();
    match words[0] {
        "rank" => match period::observe_rank(n(1).try_into().unwrap(), n(2).try_into().unwrap()) {
            None => "none".into(),
            Some(i) => format!("some {i}"),
        },
        "resolve" => resolve(words[1], words[2], [n(3), n(4), n(5), n(6)]),
        "before" => calendar::days_before_month(n(1).try_into().unwrap(), n(2).try_into().unwrap())
            .to_string(),
        "first" => period::first_index(n(1), n(2), n(3)).to_string(),
        "jan" => calendar::jan(n(1).try_into().unwrap()).to_string(),
        name => panic!("unknown function {name}"),
    }
}

fn main() {
    for case in std::env::args().skip(1) {
        println!("{}", observe(&case));
    }
}
