//! Shared by the bounded Rust checks and the Lean proof audit.
//! Work beyond two debits cannot change this single-candidate query.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    Budget,
    Missing,
    Repeated,
    Candidate,
    Addition,
}

pub fn decision(fold: bool, included: bool, mode: u8, work: usize, at_boundary: bool) -> Decision {
    use Decision::*;
    if work < 1 + usize::from(included) {
        Budget
    } else if included && mode == 4 {
        if fold {
            Repeated
        } else {
            Missing
        }
    } else if included && (mode == 2 || (mode == 3 && (fold || at_boundary))) {
        Candidate
    } else {
        Addition
    }
}

pub fn policies(mode: u8) -> (super::Gap, super::Overlap) {
    use super::{Gap, Overlap};
    match mode {
        0 => (Gap::Skip, Overlap::Skip),
        1 => (Gap::ShiftBackward, Overlap::Earlier),
        2 => (Gap::ShiftForward, Overlap::Later),
        3 => (Gap::Transition, Overlap::Both),
        _ => (Gap::Error, Overlap::Error),
    }
}
