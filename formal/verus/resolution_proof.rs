//! Laws of `classify` followed by `Policy::resolve`, for every policy.
//! Read by Verus only, like `resolution_spec.rs`.
use super::{spec::*, Error, Gap, Hits, Mapping, Overlap, Policy, SubDaily};
use vstd::prelude::*;

verus! {

/// What any policy makes of any classified label: at most two instants in
/// strict order, and an error exactly for the refusing policy of its case.
proof fn replies(p: Policy, local: i64, at: i64, old: i32, new: i32)
    ensures
        classified(local, at, old, new) matches Ok(m) ==> {
            &&& ordered(m)
            &&& resolved(p, m) matches Ok(h) ==> instants(h).len() <= 2 && increasing(instants(h))
            &&& resolved(p, m) == Err::<Hits, Error>(Error::MissingTime)
                    <==> m is Gap && p.gap is Error
            &&& resolved(p, m) == Err::<Hits, Error>(Error::RepeatedTime)
                    <==> m is Overlap && p.overlap is Error
            &&& resolved(p, m) != Err::<Hits, Error>(Error::OutOfRange)
        },
{}

/// Skip with Both gives exactly the instants whose clock reads the label.
proof fn literal_clock(sub_daily: SubDaily, local: i64, at: i64, old: i32, new: i32, u: int)
    ensures
        classified(local, at, old, new) matches Ok(m) ==>
            resolved(Policy { gap: Gap::Skip, overlap: Overlap::Both, sub_daily }, m) matches Ok(h)
            && ((exists|i: int| 0 <= i < instants(h).len() && #[trigger] instants(h)[i] == u)
                <==> reads(local as int, at as int, old as int, new as int, u)),
{
    if let Ok(m) = classified(local, at, old, new) {
        let p = Policy { gap: Gap::Skip, overlap: Overlap::Both, sub_daily };
        let h = resolved(p, m)->Ok_0;
        match h {
            Hits::One(a) => { assert(instants(h)[0] == a); },
            Hits::Two(a, b) => { assert(instants(h)[0] == a && instants(h)[1] == b); },
            Hits::Skipped => {},
        }
    }
}

} // verus!
