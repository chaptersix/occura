//! Sanity lemmas about the contract. Nothing here is part of it.
//! Read by Verus only, like `transition_spec.rs`.
use super::super::{
    calendar::DAY,
    resolution::{Gap, Overlap, Policy, SubDaily},
};
use super::{spec::*, Lattice, Shift};
use vstd::prelude::*;

verus! {

// ===== CHECKS =====
// --- The model against independent statements ---

/// Skip/Both images are exactly the instants whose clock reads the label.
proof fn literal_clock(s: Shift, p: Policy, l: int, u: int)
    requires p.gap is Skip, p.overlap is Both,
    ensures resolve(s, p, l).has(u) <==> u + (if u < s.at { s.before } else { s.after }) == l,
{}

/// The COUNT premise is exactly "no label is ever dropped or refused".
proof fn every_label_counts(p: Policy)
    ensures counts_every_label(p) <==>
        forall|s: Shift, l: int| (#[trigger] resolve(s, p, l)).consumes(),
{
    let up = Shift { at: 0, before: 0, after: 9 };
    let down = Shift { at: 0, before: 9, after: 0 };
    assert(mapping(up, 5) is Gap && mapping(down, 5) is Overlap);
    if !counts_every_label(p) {
        assert(!resolve(up, p, 5).consumes() || !resolve(down, p, 5).consumes());
    }
}

/// The caller's budget test: the loop with a budget runs out iff work < cost.
pub(in crate::recurrence) enum Outcome { BudgetExceeded, Done(Verdict) }
spec fn run_within(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>,
    i: int, used: int, kept: Option<int>, work: nat) -> Outcome
    decreases work
{
    match step(g, lo, s, p, quota, i, used, kept) {
        Step::Halt(v) => Outcome::Done(v),
        Step::Last(v) => if work == 0 { Outcome::BudgetExceeded } else { Outcome::Done(v) },
        Step::Next { used, kept } => if work == 0 { Outcome::BudgetExceeded } else {
            run_within(g, lo, s, p, quota, i + 1, used, kept, (work - 1) as nat)
        },
    }
}
proof fn budget(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>,
    i: int, used: int, kept: Option<int>, work: nat)
    requires g.stride > 0,
    ensures ({
        let (v, cost) = run(g, lo, s, p, quota, i, used, kept);
        &&& cost >= 0
        &&& run_within(g, lo, s, p, quota, i, used, kept, work)
                == if work < cost { Outcome::BudgetExceeded } else { Outcome::Done(v) }
    }),
    decreases room(g, i)
{
    if let Step::Next { used: u2, kept: k2 } = step(g, lo, s, p, quota, i, used, kept) {
        assert((i + 1) * g.stride == i * g.stride + g.stride) by (nonlinear_arith);
        budget(g, lo, s, p, quota, i + 1, u2, k2, if work == 0 { 0 } else { (work - 1) as nat });
    }
}

// --- Outside the searched window ---
/// For ANY change `z` with offsets under a day, so also for history and
/// future the given shift does not describe: a label up to lo-1d has no hit
/// and, without COUNT, no relevant error. One from lo+4d maps past lo+3d and
/// is irrelevant to any cutoff up to there. The accepted replies stay below.
proof fn outside(z: Shift, p: Policy, l: int, lo: int, upper: int, u: int)
    requires -DAY < z.before < DAY, -DAY < z.after < DAY,
    ensures
        resolve(z, p, l).has(u) ==> l - DAY < u < l + DAY,
        l <= lo - DAY ==> !relevant(z, l, lo, None, upper)
            && (resolve(z, p, l).has(u) ==> u < lo),
        l >= lo + 4 * DAY && upper <= lo + 3 * DAY ==> !relevant(z, l, lo, None, upper)
            && (resolve(z, p, l).has(u) ==> u > lo + 3 * DAY),
{}

/// Every label charged for a hit within two days lies in (lo-2d, lo+4d),
/// where `neighborhood` guarantees the two offsets (TransitionSeek.window).
/// Labels before the first searched one are at or below lo-1d: see `outside`.
proof fn window(g: Lattice, lo: int, h: int, i: int)
    requires 0 < g.stride <= DAY, g.base <= g.seed < g.base + g.stride,
        g.seed <= lo - DAY, h < lo + 2 * DAY, 0 <= i,
    ensures
        g.first(lo, None) <= i && g.start(i) < h + DAY ==>
            lo - 2 * DAY < g.label(i) < lo + 4 * DAY,
        i < g.first(lo, None) ==> g.label(i) < lo - DAY,
{
    let d = g.stride as int;
    let x = lo - DAY - g.base;
    let k = x / d;
    assert(k * d <= x < k * d + d) by (nonlinear_arith) requires k == x / d, 0 < d;
    if k <= i { assert(k * d <= i * d) by (nonlinear_arith) requires k <= i, 0 < d; }
    else { assert(i * d + d <= k * d) by (nonlinear_arith) requires i + 1 <= k, 0 < d; }
}

// --- Hand-derived examples. D10 is midnight of day 10, labels daily. ---
spec const D10: int = 864000;
spec fn daily(base: int, clock: int) -> Lattice {
    Lattice { base: base as i64, seed: (base + clock) as i64, stride: 86400 }
}
spec fn pol(gap: Gap, overlap: Overlap) -> Policy {
    Policy { gap, overlap, sub_daily: SubDaily::LocalLabels }
}
/// New York style: spring change 07:00Z, -5h to -4h. Autumn 06:00Z, back.
spec const SPRING: Shift = Shift { at: 889200, before: -18000i64, after: -14400i64 };
spec const AUTUMN: Shift = Shift { at: 885600, before: -14400i64, after: -18000i64 };

/// Label 02:30 on day 10 is missing. Search starts at period 9. A hit on
/// day 10 charges periods 9, 10, 11; a skip moves to day 11 and adds one.
proof fn gap_examples() {
    assert(collector(daily(0, 9000), D10, SPRING, pol(Gap::ShiftForward, Overlap::Both), None)
        == (Verdict::At(D10 + 27000), 3int)) by (compute);
    assert(collector(daily(0, 9000), D10, SPRING, pol(Gap::ShiftBackward, Overlap::Both), None)
        == (Verdict::At(D10 + 23400), 3int)) by (compute);
    // The snap: the change itself, 07:00Z.
    assert(collector(daily(0, 9000), D10, SPRING, pol(Gap::Transition, Overlap::Both), None)
        == (Verdict::At(D10 + 25200), 3int)) by (compute);
    assert(collector(daily(0, 9000), D10, SPRING, pol(Gap::Skip, Overlap::Both), None)
        == (Verdict::At(D10 + 86400 + 23400), 4int)) by (compute);
    assert(collector(daily(0, 9000), D10, SPRING, pol(Gap::Error, Overlap::Both), None)
        == (Verdict::Fail(Fault::Missing), 2int)) by (compute);
}
/// Label 01:30 on day 10 occurs at 05:30Z and 06:30Z.
proof fn overlap_examples() {
    assert(collector(daily(0, 5400), D10, AUTUMN, pol(Gap::Skip, Overlap::Both), None)
        == (Verdict::At(D10 + 19800), 3int)) by (compute);
    // Cursor between the two images.
    assert(collector(daily(0, 5400), D10 + 20000, AUTUMN, pol(Gap::Skip, Overlap::Both), None)
        == (Verdict::At(D10 + 23400), 3int)) by (compute);
    assert(collector(daily(0, 5400), D10 + 20000, AUTUMN, pol(Gap::Skip, Overlap::Error), None)
        == (Verdict::Fail(Fault::Repeated), 2int)) by (compute);
    // Cursor past both: the error is no longer relevant.
    assert(collector(daily(0, 5400), D10 + 23401, AUTUMN, pol(Gap::Skip, Overlap::Error), None)
        == (Verdict::At(D10 + 86400 + 23400), 4int)) by (compute);
}
/// First label on day 1. COUNT 5 ends on day 5. COUNT 10 ends on day 10,
/// with the hit; period 10 would be charged but for COUNT.
proof fn count_examples() {
    assert(collector(daily(86400, 9000), D10, SPRING, pol(Gap::ShiftForward, Overlap::Earlier), Some(5int))
        == (Verdict::Exhausted, 5int)) by (compute);
    assert(collector(daily(86400, 9000), D10, SPRING, pol(Gap::ShiftForward, Overlap::Earlier), Some(10int))
        == (Verdict::At(D10 + 27000), 10int)) by (compute);
    assert(collector(daily(86400, 9000), D10, SPRING, pol(Gap::ShiftForward, Overlap::Earlier), None)
        == (Verdict::At(D10 + 27000), 3int)) by (compute);
}

/// The direct properties hold of the snap and of the rejecting gap, and the
/// precondition is satisfiable there without the None clause applying.
proof fn readable_examples() {
    let g = daily(0, 9000);
    let lo = D10;
    let snap = pol(Gap::Transition, Overlap::Both);
    let deny = pol(Gap::Error, Overlap::Both);
    let h = D10 + 25200;
    assert(callable(g, lo, SPRING, None));
    assert(g.first(lo, None) == 9);
    assert(image(g, SPRING, snap, 10, h));
    assert(least_hit(g, lo, SPRING, snap, None, h));
    assert(readable(g, lo, SPRING, snap, None, Verdict::At(h), 3));
    assert(!declines(g, lo, SPRING, snap, None));
    assert(cutoff_at(g, lo, SPRING, deny, 10, END as int));
    assert(fault_at(g, lo, SPRING, deny, None, 10, Fault::Missing));
    assert(readable(g, lo, SPRING, deny, None, Verdict::Fail(Fault::Missing), 2));
    assert(!declines(g, lo, SPRING, deny, None));
    // COUNT 5 from day 1: every image is before the cursor.
    let c = daily(86400, 9000);
    assert(readable(c, lo, SPRING, snap, Some(5), Verdict::Exhausted, 5));
    assert(callable(c, lo, SPRING, Some(5)) && !declines(c, lo, SPRING, snap, Some(5)));
}

/// None is reachable by distance: just after day 10's hit, day 11 is
/// skipped, and day 12 maps to 06:30Z, two days and one hour past the last.
proof fn far_example() {
    let g = daily(0, 5400);
    let lo = D10 + 19801;
    let s = Shift { at: 972000, before: -14400i64, after: -18000i64 };
    let p = pol(Gap::Skip, Overlap::Skip);
    assert(callable(g, lo, s, None) && premises(g, lo, s, p, None));
    assert(image(g, s, p, 12, D10 + 2 * 86400 + 23400));
    assert(far(g, lo, s, p, None));
}

/// The direct properties alone fix the reply and the cost, so either they or
/// the loop could serve as the contract.
proof fn readable_unique(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>,
    v: Verdict, m: int, w: Verdict, n: int)
    requires readable(g, lo, s, p, quota, v, m), readable(g, lo, s, p, quota, w, n),
    ensures v == w, m == n,
{
    match (v, w) {
        (Verdict::At(a), Verdict::At(b)) => {
            let f = g.first(lo, quota);
            assert(a == b);
            if m < n { let _ = g.start(f + m); assert(f + m < f + n); }
            if n < m { let _ = g.start(f + n); assert(f + n < f + m); }
        }
        (Verdict::Fail(a), Verdict::Fail(b)) => {
            let i = choose|i: int| #[trigger] fault_at(g, lo, s, p, quota, i, a)
                && faultless(g, lo, s, p, quota, i) && m == i - g.first(lo, quota) + 1;
            let j = choose|j: int| #[trigger] fault_at(g, lo, s, p, quota, j, b)
                && faultless(g, lo, s, p, quota, j) && n == j - g.first(lo, quota) + 1;
            assert(i == j);
        }
        _ => {}
    }
}

} // verus!
