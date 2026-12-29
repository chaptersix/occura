//! Contract for caller-supplied transition tables: what `Zone::new` accepts,
//! what the binary search finds and what a local label means on the table.
//! Read by Verus only, like `transition_spec.rs`.
use super::super::{
    calendar::DAY,
    resolution::{self, Mapping},
    Error, Reason,
};
use super::Transition;
use vstd::prelude::*;

verus! {

// ===== SPEC: the table =====
pub(in crate::recurrence) open spec fn at(c: Seq<Transition>, i: int) -> int { c[i].at.0 as int }

/// An offset of less than a day, either way.
pub(in crate::recurrence) open spec fn short(offset: i32) -> bool { -DAY < offset < DAY }

pub(in crate::recurrence) open spec fn all_short(initial: i32, c: Seq<Transition>) -> bool {
    &&& short(initial)
    &&& forall|i: int| 0 <= i < c.len() ==> short(#[trigger] c[i].offset)
}

/// Change `i` is two days or more after the one before it.
pub(in crate::recurrence) open spec fn spaced_at(c: Seq<Transition>, i: int) -> bool {
    at(c, i) - at(c, i - 1) >= 2 * DAY
}
pub(in crate::recurrence) open spec fn spaced(c: Seq<Transition>) -> bool {
    forall|i: int| 1 <= i < c.len() ==> #[trigger] spaced_at(c, i)
}
pub(in crate::recurrence) open spec fn sorted(c: Seq<Transition>) -> bool {
    forall|i: int, j: int| 0 <= i < j < c.len() ==> #[trigger] at(c, i) < #[trigger] at(c, j)
}
/// What an accepted table satisfies.
pub(in crate::recurrence) open spec fn valid(initial: i32, c: Seq<Transition>) -> bool {
    all_short(initial, c) && spaced(c)
}

/// The number of changes at or before `x` in a sorted table.
pub(in crate::recurrence) open spec fn rank(c: Seq<Transition>, x: int) -> int
    decreases c.len()
{
    if c.len() == 0 { 0 }
    else if c.last().at.0 <= x { c.len() as int }
    else { rank(c.drop_last(), x) }
}

/// The offset in force after the first `n` changes.
pub(in crate::recurrence) open spec fn offset_after(initial: i32, c: Seq<Transition>, n: int) -> int {
    if n == 0 { initial as int } else { c[n - 1].offset as int }
}

/// The local reading of the table's clock at the instant `u`.
pub(in crate::recurrence) open spec fn clock(initial: i32, c: Seq<Transition>, u: int) -> int {
    u + offset_after(initial, c, rank(c, u))
}

// ===== SPEC: validation =====
/// `(lo, hi)` are the least and greatest offsets of the table.
pub(in crate::recurrence) open spec fn extremes(initial: i32, c: Seq<Transition>, lo: int, hi: int) -> bool {
    &&& lo <= initial <= hi
    &&& forall|i: int| 0 <= i < c.len() ==> lo <= (#[trigger] c[i]).offset <= hi
    &&& lo == initial || exists|i: int| 0 <= i < c.len() && lo == (#[trigger] c[i]).offset
    &&& hi == initial || exists|i: int| 0 <= i < c.len() && hi == (#[trigger] c[i]).offset
}

/// `i` is the first change that is not spaced.
pub(in crate::recurrence) open spec fn first_unspaced(c: Seq<Transition>, i: int) -> bool {
    &&& 1 <= i < c.len()
    &&& !spaced_at(c, i)
    &&& forall|k: int| 1 <= k < i ==> #[trigger] spaced_at(c, k)
}

/// The whole result of `Zone::validate`, with the precedence of its errors.
pub(in crate::recurrence) open spec fn validated(unnamed: bool, initial: i32, c: Seq<Transition>,
    r: Result<(i64, i64), Error>) -> bool
{
    if c.len() > 65536 {
        r == Err::<(i64, i64), Error>(Error::InputLimit)
    } else if unnamed {
        r == Err::<(i64, i64), Error>(Error::Invalid(Reason::ZoneIdentity))
    } else if !all_short(initial, c) {
        r == Err::<(i64, i64), Error>(Error::Unsupported(Reason::ZoneOffset))
    } else if !spaced(c) {
        exists|i: int| #[trigger] first_unspaced(c, i) && r == Err::<(i64, i64), Error>(
            if at(c, i) <= at(c, i - 1) { Error::Invalid(Reason::TransitionOrder) }
            else { Error::Unsupported(Reason::TransitionSpacing) })
    } else {
        r matches Ok((lo, hi)) && extremes(initial, c, lo as int, hi as int)
    }
}

// ===== SPEC: one label =====
/// The mapping of a label by the first change after `local - 1d`.
pub(in crate::recurrence) open spec fn looked_up(initial: i32, c: Seq<Transition>, local: i64)
    -> Result<Mapping, resolution::Error>
{
    let n = rank(c, local - DAY);
    let old = offset_after(initial, c, n) as i32;
    if n < c.len() {
        resolution::spec::classified(local, c[n].at.0, old, c[n].offset)
    } else {
        Ok(Mapping::Unique((local - old) as i64))
    }
}

/// `m` lists exactly the instants at which the table's clock reads `local`.
/// A gap has none. Its projections are the label under the two offsets, and
/// its transition is the change that skips it.
pub(in crate::recurrence) open spec fn agrees(initial: i32, c: Seq<Transition>, local: int, m: Mapping) -> bool {
    match m {
        Mapping::Unique(t) => forall|u: int| #[trigger] clock(initial, c, u) == local <==> u == t,
        Mapping::Overlap { earlier, later } =>
            forall|u: int| #[trigger] clock(initial, c, u) == local <==> u == earlier || u == later,
        Mapping::Gap { backward, transition, forward } => {
            &&& forall|u: int| #[trigger] clock(initial, c, u) != local
            &&& exists|k: int| 0 <= k < c.len() && transition == #[trigger] at(c, k)
                    && forward == local - offset_after(initial, c, k)
                    && backward == local - offset_after(initial, c, k + 1)
        },
    }
}

} // verus!
