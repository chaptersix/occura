//! Proofs that the table lookup meets `zone_spec.rs`.
//! Read by Verus only, like that file.
use super::super::{
    calendar::DAY,
    resolution::{self, Mapping},
};
use super::{spec::*, Transition};
use vstd::prelude::*;

verus! {

pub(super) proof fn spaced_apart(c: Seq<Transition>, i: int, j: int)
    requires spaced(c), 0 <= i < j < c.len(),
    ensures at(c, j) - at(c, i) >= 2 * DAY,
    decreases j - i
{
    assert(spaced_at(c, j));
    if i < j - 1 { spaced_apart(c, i, j - 1); }
}

pub(super) proof fn spaced_sorted(c: Seq<Transition>)
    requires spaced(c),
    ensures sorted(c),
{
    assert forall|i: int, j: int| 0 <= i < j < c.len() implies #[trigger] at(c, i) < #[trigger] at(c, j) by {
        spaced_apart(c, i, j);
    }
}

/// One step of the scan for the extreme offsets.
pub(super) proof fn widened(initial: i32, c: Seq<Transition>, i: int, was: (i64, i64))
    requires
        0 <= i < c.len(),
        extremes(initial, c.take(i), was.0 as int, was.1 as int),
    ensures
        extremes(initial, c.take(i + 1),
            if c[i].offset < was.0 { c[i].offset as int } else { was.0 as int },
            if c[i].offset > was.1 { c[i].offset as int } else { was.1 as int }),
{
    let now = (
        if c[i].offset < was.0 { c[i].offset as i64 } else { was.0 },
        if c[i].offset > was.1 { c[i].offset as i64 } else { was.1 },
    );
    let a = c.take(i);
    let b = c.take(i + 1);
    assert forall|k: int| 0 <= k < b.len() implies now.0 <= (#[trigger] b[k]).offset <= now.1 by {
        if k < i { assert(a[k] == b[k]); }
    }
    if now.0 != initial {
        if now.0 == was.0 {
            let k = choose|k: int| 0 <= k < a.len() && was.0 == (#[trigger] a[k]).offset;
            assert(b[k] == a[k]);
        } else {
            assert(b[i] == c[i]);
        }
    }
    if now.1 != initial {
        if now.1 == was.1 {
            let k = choose|k: int| 0 <= k < a.len() && was.1 == (#[trigger] a[k]).offset;
            assert(b[k] == a[k]);
        } else {
            assert(b[i] == c[i]);
        }
    }
}

/// `n` splits the table into the changes at or before `x` and those after it.
pub(super) open spec fn splits(c: Seq<Transition>, x: int, n: int) -> bool {
    &&& 0 <= n <= c.len()
    &&& forall|k: int| 0 <= k < n ==> #[trigger] at(c, k) <= x
    &&& forall|k: int| n <= k < c.len() ==> #[trigger] at(c, k) > x
}

/// A sorted table has a split at every point, and `rank` names it.
pub(super) proof fn rank_splits(c: Seq<Transition>, x: int)
    requires sorted(c),
    ensures splits(c, x, rank(c, x)),
    decreases c.len()
{
    if c.len() > 0 {
        let d = c.drop_last();
        let last = c.len() - 1;
        assert forall|k: int| 0 <= k < d.len() implies #[trigger] at(d, k) == at(c, k) by {}
        if c.last().at.0 <= x {
            assert forall|k: int| 0 <= k < c.len() implies #[trigger] at(c, k) <= x by {
                if k < last { assert(at(c, k) < at(c, last)); }
            }
        } else {
            assert forall|i: int, j: int| 0 <= i < j < d.len() implies #[trigger] at(d, i) < #[trigger] at(d, j) by {
                assert(at(c, i) < at(c, j));
            }
            rank_splits(d, x);
            let n = rank(d, x);
            assert forall|k: int| 0 <= k < n implies #[trigger] at(c, k) <= x by {
                assert(at(d, k) <= x);
            }
            assert forall|k: int| n <= k < c.len() implies #[trigger] at(c, k) > x by {
                if k < last { assert(at(d, k) > x); }
            }
        }
    }
}

pub(super) proof fn split_is_rank(c: Seq<Transition>, x: int, n: int)
    requires sorted(c), splits(c, x, n),
    ensures n == rank(c, x),
{
    rank_splits(c, x);
    let m = rank(c, x);
    if n < m { assert(at(c, n) <= x); }
    if m < n { assert(at(c, m) <= x); }
}

/// Only the offsets on the two sides of the first change after `local - 1d`
/// can show the label.
pub(super) proof fn readers(initial: i32, c: Seq<Transition>, local: int, u: int)
    requires valid(initial, c),
    ensures ({
        let n = rank(c, local - DAY);
        clock(initial, c, u) == local <==> {
            ||| u == local - offset_after(initial, c, n) && (n < c.len() ==> u < at(c, n))
            ||| n < c.len() && u == local - offset_after(initial, c, n + 1) && u >= at(c, n)
        }
    }),
{
    spaced_sorted(c);
    let n = rank(c, local - DAY);
    let m = rank(c, u);
    rank_splits(c, local - DAY);
    rank_splits(c, u);
    assert forall|k: int| 0 <= k <= c.len() implies -DAY < #[trigger] offset_after(initial, c, k) < DAY by {
        if k > 0 { assert(short(c[k - 1].offset)); }
    }
    if n + 1 < c.len() { spaced_apart(c, n, n + 1); }
    if clock(initial, c, u) == local {
        assert(local - DAY < u < local + DAY);
        if m < n { assert(at(c, m) <= local - DAY); assert(at(c, m) > u); }
        if m >= n + 2 {
            assert(at(c, n + 1) <= u);
            assert(at(c, n) > local - DAY);
        }
        assert(m == n || m == n + 1);
        if m == n + 1 { assert(at(c, n) <= u); }
    }
    let early = local - offset_after(initial, c, n);
    if u == early && (n < c.len() ==> u < at(c, n)) {
        assert(splits(c, u, n)) by {
            assert forall|k: int| 0 <= k < n implies #[trigger] at(c, k) <= u by {
                assert(at(c, k) <= local - DAY);
            }
            assert forall|k: int| n <= k < c.len() implies #[trigger] at(c, k) > u by {
                if k > n { spaced_apart(c, n, k); }
            }
        }
        split_is_rank(c, u, n);
    }
    if n < c.len() && u == local - offset_after(initial, c, n + 1) && u >= at(c, n) {
        assert(at(c, n) > local - DAY);
        assert(splits(c, u, n + 1)) by {
            assert forall|k: int| 0 <= k < n + 1 implies #[trigger] at(c, k) <= u by {
                if k < n { spaced_apart(c, k, n); }
            }
            assert forall|k: int| n + 1 <= k < c.len() implies #[trigger] at(c, k) > u by {
                spaced_apart(c, n, k);
            }
        }
        split_is_rank(c, u, n + 1);
    }
}

/// The lookup gives the mapping that the table's clock defines.
pub(super) proof fn lookup_agrees(initial: i32, c: Seq<Transition>, local: i64)
    requires valid(initial, c), i64::MIN + DAY <= local <= i64::MAX - DAY,
    ensures
        looked_up(initial, c, local) matches Ok(m)
            && resolution::spec::ordered(m) && agrees(initial, c, local as int, m),
{
    spaced_sorted(c);
    let n = rank(c, local - DAY);
    rank_splits(c, local - DAY);
    let old = offset_after(initial, c, n);
    if n > 0 { assert(short(c[n - 1].offset)); }
    assert(-DAY < old < DAY);
    if n < c.len() { assert(short(c[n].offset)); }
    let m = looked_up(initial, c, local)->Ok_0;
    assert forall|u: int| true implies (#[trigger] clock(initial, c, u) == local <==> {
        ||| u == local - old && (n < c.len() ==> u < at(c, n))
        ||| n < c.len() && u == local - offset_after(initial, c, n + 1) && u >= at(c, n)
    }) by {
        readers(initial, c, local as int, u);
    }
    if let Mapping::Gap { backward, transition, forward } = m {
        assert(transition == at(c, n));
    }
}

} // verus!
