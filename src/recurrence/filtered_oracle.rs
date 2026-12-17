//! Finite oracle shared by Kani and the core proof audit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Budget,
    Second,
    Addition,
    Exhausted,
}

pub fn decision(count: u32, exclude: bool, add: bool, work: usize) -> Decision {
    // The seed consumes a count before the lower bound. Second one
    // costs a visit but fails BYSECOND. Second two completes COUNT.
    let cost = usize::from(add) + if count == 1 { 1 } else { 3 };
    if work < cost {
        Decision::Budget
    } else if count == 2 && !exclude {
        Decision::Second
    } else if add {
        Decision::Addition
    } else {
        Decision::Exhausted
    }
}
