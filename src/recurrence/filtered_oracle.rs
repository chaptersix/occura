//! Finite oracle for the filtered UTC collector test in `tests/audit.rs`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Budget,
    Second,
    Addition,
    Exhausted,
}

pub fn decision(minutely: bool, count: u32, exclude: bool, add: bool, work: usize) -> Decision {
    // SECONDLY visits an empty period between hits. MINUTELY expands both
    // in one period, charging the second candidate only if COUNT permits.
    let cost = usize::from(add)
        + if count == 1 {
            1
        } else if minutely {
            2
        } else {
            3
        };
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
