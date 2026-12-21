//! Standalone Kani input. The runner supplies the production frequency
//! enum, cross-part checks and plain() method verbatim.
#![allow(dead_code)]
include!("frequency.rs");
use Freq::*;

struct RRule<'a> {
    freq: Freq,
    count: Option<u32>,
    until: Option<i64>,
    months: &'a [i8],
    days: &'a [i8],
    weeks: &'a [i8],
    year_days: &'a [i16],
    weekdays: &'a [(i8, i8)],
    hours: &'a [u8],
    minutes: &'a [u8],
    seconds: &'a [u8],
    positions: &'a [i16],
}
mod reason;
use reason::Reason;
enum Error {
    Invalid(Reason),
}
include!("checks.rs");

#[kani::proof]
#[kani::unwind(12)]
fn rule_shape() {
    let freq = match kani::any::<u8>() {
        0 => Secondly,
        1 => Minutely,
        2 => Hourly,
        3 => Daily,
        4 => Weekly,
        5 => Monthly,
        _ => Yearly,
    };
    let [count, until, months, days, weeks, year_days, hours, minutes, seconds, positions] =
        kani::any::<[bool; 10]>();
    let n: usize = kani::any();
    kani::assume(n <= 2);
    let entries: [(i8, i8); 2] = kani::any();
    let ordinal = (n >= 1 && entries[0].0 != 0) || (n == 2 && entries[1].0 != 0);
    let r = RRule {
        freq,
        count: count.then_some(1),
        until: until.then_some(0),
        months: if months { &[1] } else { &[] },
        days: if days { &[1] } else { &[] },
        weeks: if weeks { &[1] } else { &[] },
        year_days: if year_days { &[1] } else { &[] },
        weekdays: &entries[..n],
        hours: if hours { &[0] } else { &[] },
        minutes: if minutes { &[0] } else { &[] },
        seconds: if seconds { &[0] } else { &[] },
        positions: if positions { &[1] } else { &[] },
    };
    let any_by = months || days || weeks || year_days || n != 0 || hours || minutes || seconds;
    let allowed = !(count && until)
        && (!days || freq != Weekly)
        && (!ordinal || freq == Monthly || (freq == Yearly && !weeks))
        && (!weeks || freq == Yearly)
        && (!year_days || matches!(freq, Secondly | Minutely | Hourly | Yearly))
        && (!positions || any_by);
    assert!(r.plain() == !any_by);
    let accepted = checks(r).is_ok();
    assert!(accepted == allowed);
    kani::cover!(
        accepted && weeks && n > 0 && positions,
        "position in numbered week"
    );
    kani::cover!(
        accepted && year_days && freq == Secondly,
        "subdaily year day"
    );
    kani::cover!(
        !accepted && n == 2 && entries[0].0 == 0 && ordinal && weeks && freq == Yearly && !count,
        "second weekday ordinal"
    );
    kani::cover!(!accepted && !any_by && positions && !until, "lone position");
}
