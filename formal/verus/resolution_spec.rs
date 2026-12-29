//! Contract for `classify` and `Policy::resolve`, after Resolution.lean.
//! Read by Verus only, like `transition_spec.rs`.
use super::{Error, Gap, Hits, Mapping, Overlap, Policy};
use vstd::prelude::*;

verus! {

/// `local` less `offset` leaves `i64`.
pub open spec fn outside(local: i64, offset: i32) -> bool {
    !(i64::MIN <= local - offset <= i64::MAX)
}

/// The instant `u` reads `local` on a clock that shows `u + old` before `at`
/// and `u + new` from `at` on.
pub open spec fn reads(local: int, at: int, old: int, new: int, u: int) -> bool {
    u + (if u < at { old } else { new }) == local
}

/// The whole result of `classify`.
pub open spec fn classified(local: i64, at: i64, old: i32, new: i32)
    -> Result<Mapping, Error>
{
    let before = local - old;
    let after = local - new;
    if outside(local, old) || outside(local, new) {
        Err(Error::OutOfRange)
    } else if before < at && after < at {
        Ok(Mapping::Unique(before as i64))
    } else if before >= at && after >= at {
        Ok(Mapping::Unique(after as i64))
    } else if before >= at {
        Ok(Mapping::Gap { backward: after as i64, transition: at, forward: before as i64 })
    } else {
        Ok(Mapping::Overlap { earlier: before as i64, later: after as i64 })
    }
}

/// The order of the images that `classify` promises.
pub open spec fn ordered(m: Mapping) -> bool {
    match m {
        Mapping::Unique(_) => true,
        Mapping::Gap { backward, transition, forward } => backward < transition <= forward,
        Mapping::Overlap { earlier, later } => earlier < later,
    }
}

/// All 25 pairs of a gap policy and an overlap policy.
pub open spec fn resolved(p: Policy, m: Mapping) -> Result<Hits, Error> {
    match m {
        Mapping::Unique(t) => Ok(Hits::One(t)),
        Mapping::Gap { backward, transition, forward } => match p.gap {
            Gap::Skip => Ok(Hits::Skipped),
            Gap::ShiftForward => Ok(Hits::One(forward)),
            Gap::ShiftBackward => Ok(Hits::One(backward)),
            Gap::Transition => Ok(Hits::One(transition)),
            Gap::Error => Err(Error::MissingTime),
        },
        Mapping::Overlap { earlier, later } => match p.overlap {
            Overlap::Earlier => Ok(Hits::One(earlier)),
            Overlap::Later => Ok(Hits::One(later)),
            Overlap::Both => Ok(Hits::Two(earlier, later)),
            Overlap::Skip => Ok(Hits::Skipped),
            Overlap::Error => Err(Error::RepeatedTime),
        },
    }
}

/// The instants of a reply, in order.
pub open spec fn instants(h: Hits) -> Seq<i64> {
    match h {
        Hits::Skipped => seq![],
        Hits::One(a) => seq![a],
        Hits::Two(a, b) => seq![a, b],
    }
}

pub open spec fn increasing(s: Seq<i64>) -> bool {
    forall|i: int, j: int| 0 <= i < j < s.len() ==> s[i] < s[j]
}

} // verus!
