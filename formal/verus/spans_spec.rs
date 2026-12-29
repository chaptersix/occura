//! Contract for the lower bound of the overlap search. It mirrors `overlaps`
//! and `search_bound` of `formal/Spans.lean`, where `reach` is
//! `longest + spread`. Read by Verus only, like `transition_spec.rs`.
use vstd::prelude::*;

verus! {

/// The value of `calendar::END`, which has an exec body.
pub(super) spec const END: i64 = 315537897600;

/// The bounds of a supported instant, rounded down and up to whole seconds.
pub(super) open spec fn rounded(floor: int, ceil: int) -> bool {
    0 <= floor < END && floor <= ceil <= floor + 1
}

/// An occurrence over `[s, e)` meets the start of the window: it ends after
/// it, or starts at or after it.
pub(super) open spec fn meets(floor: int, ceil: int, s: int, e: int) -> bool {
    floor < e || ceil <= s
}

/// The minimum of the Lean bound, raised to the first second after the cursor.
pub(super) open spec fn search_bound(floor: int, ceil: int, reach: int, from: int) -> int {
    let early = floor - reach + 1;
    let least = if ceil <= early { ceil } else { early };
    if least >= from { least } else { from }
}

} // verus!
