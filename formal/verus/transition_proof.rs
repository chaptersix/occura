//! Proof that `Lattice::successor` meets the contract in `transition_spec.rs`.
//! Read by Verus only, like that file.
//!
//! `closed_form` is the entry point. It states what each branch of the code
//! returns. `hit_sound` and `hit_least` give the least image, `readable_fail`,
//! `accepts` and `debits` the direct properties, and `agree_*` follow the loop
//! by induction to the same reply.
use super::super::{
    calendar::DAY,
    resolution::{Gap, Overlap, Policy},
    Error,
};
use super::{spec::*, Lattice, Reply, Shift};
use vstd::prelude::*;

verus! {

// --- First index ---
/// The value of `period::first_index`.
#[verifier::opaque]
pub(in crate::recurrence) open spec fn index(seed: int, x: int, stride: int) -> int {
    if x <= seed { 0 } else { (x - seed + stride - 1) / stride }
}
pub(super) proof fn ordered(d: int, i: int, j: int)
    requires 0 < d, i < j,
    ensures i * d + d <= j * d,
{
    assert(i * d + d <= j * d) by (nonlinear_arith) requires 0 < d, i + 1 <= j;
}
/// `index` is adjoint to the label map.
pub(super) proof fn below(seed: int, x: int, d: int, i: int)
    requires 0 < d, 0 <= i,
    ensures i < index(seed, x, d) <==> seed + i * d < x,
{
    reveal(index);
    assert(0 <= i * d) by (nonlinear_arith) requires 0 < d, 0 <= i;
    if x > seed {
        let k = (x - seed + d - 1) / d;
        assert(k * d <= x - seed + d - 1 < k * d + d) by (nonlinear_arith)
            requires k == (x - seed + d - 1) / d, 0 < d;
        if i < k { ordered(d, i, k); }
        if k < i { ordered(d, k, i); }
    }
}
pub(super) proof fn index_bounds(seed: int, x: int, d: int)
    requires 0 < d,
    ensures
        0 <= index(seed, x, d),
        index(seed, x, d) <= if x <= seed { 0 } else { x - seed },
        seed + index(seed, x, d) * d < if x <= seed { seed + 1 } else { x + d },
{
    reveal(index);
    let k = index(seed, x, d);
    if x > seed {
        assert(k * d <= x - seed + d - 1 < k * d + d) by (nonlinear_arith)
            requires k == (x - seed + d - 1) / d, 0 < d;
        assert(0 <= k) by (nonlinear_arith) requires 0 < k * d + d, 0 < d;
        assert(k <= x - seed) by (nonlinear_arith) requires k * d <= x - seed + d - 1, 0 < d, 0 < x - seed;
    }
}
impl Lattice {
    pub(super) proof fn rises(self, i: int, j: int)
        requires 0 < self.stride, i < j,
        ensures self.label(i) + self.stride <= self.label(j),
    {
        ordered(self.stride as int, i, j);
    }
    pub(super) proof fn below(self, x: int, i: int)
        requires 0 < self.stride, 0 <= i,
        ensures i < index(self.seed as int, x, self.stride as int) <==> self.label(i) < x,
    {
        below(self.seed as int, x, self.stride as int, i);
    }
}

// --- One run ---
/// The value of `Lattice::least`.
#[verifier::opaque]
pub(in crate::recurrence) open spec fn least(g: Lattice, from: int, to: int, c: int, lo: int) -> Option<int> {
    let i = index(g.seed as int, lo + c, g.stride as int);
    let j = if i > from { i } else { from };
    if j < to { Some(g.label(j) - c) } else { None }
}
/// Room for the arithmetic of `Lattice::least`.
pub(in crate::recurrence) open spec fn small(g: Lattice, from: int, c: int, lo: int) -> bool {
    &&& 0 < g.stride <= DAY
    &&& 0 <= g.seed < END
    &&& -DAY < c < DAY
    &&& 0 <= lo < END
    &&& 0 <= from
    &&& g.label(from) < 2 * END
}
pub(in crate::recurrence) open spec fn fits(g: Lattice, j: int, c: int) -> bool {
    &&& 0 <= j * g.stride
    &&& g.label(j) <= 2 * END
    &&& 0 <= g.seed
    &&& -DAY < c < DAY
}
pub(super) proof fn least_fits(g: Lattice, from: int, c: int, lo: int)
    requires small(g, from, c, lo),
    ensures
        fits(g, from, c),
        fits(g, index(g.seed as int, lo + c, g.stride as int), c),
{
    let d = g.stride as int;
    let i = index(g.seed as int, lo + c, d);
    index_bounds(g.seed as int, lo + c, d);
    assert(0 <= i * d) by (nonlinear_arith) requires 0 < d, 0 <= i;
    assert(0 <= from * d) by (nonlinear_arith) requires 0 < d, 0 <= from;
}
/// What `least` finds. With a value, later labels cannot improve on it.
pub(in crate::recurrence) open spec fn least_in(g: Lattice, from: int, to: int, c: int, lo: int, r: Option<int>) -> bool {
    match r {
        Some(v) => {
            &&& lo <= v
            &&& exists|j: int| from <= j < to && v == #[trigger] g.label(j) - c
            &&& forall|i: int| from <= i && lo <= #[trigger] g.label(i) - c ==> v <= g.label(i) - c
        },
        None => forall|i: int| from <= i < to ==> #[trigger] g.label(i) - c < lo,
    }
}
pub(super) proof fn least_found(g: Lattice, from: int, to: int, c: int, lo: int)
    requires 0 < g.stride, 0 <= from,
    ensures least_in(g, from, to, c, lo, least(g, from, to, c, lo)),
{
    reveal(least);
    let k = index(g.seed as int, lo + c, g.stride as int);
    index_bounds(g.seed as int, lo + c, g.stride as int);
    let j = if k > from { k } else { from };
    g.below(lo + c, j);
    assert forall|i: int| from <= i && lo <= #[trigger] g.label(i) - c implies
        j <= i && g.label(j) <= g.label(i) by
    {
        g.below(lo + c, i);
        if j < i { g.rises(j, i); }
    }
}

// --- The closed form ---
pub(in crate::recurrence) open spec fn low(s: Shift) -> int { if s.before <= s.after { s.before as int } else { s.after as int } }
pub(in crate::recurrence) open spec fn high(s: Shift) -> int { if s.before <= s.after { s.after as int } else { s.before as int } }
pub(in crate::recurrence) open spec fn cap(quota: Option<i64>) -> int { match quota { Some(q) => q as int, None => i64::MAX as int } }
pub(in crate::recurrence) open spec fn larger(a: int, b: int) -> int { if a >= b { a } else { b } }
pub(in crate::recurrence) open spec fn smaller(a: int, b: int) -> int { if a <= b { a } else { b } }
/// First label at or past `at + off`, from the first one searched.
pub(in crate::recurrence) open spec fn turn(g: Lattice, lo: int, s: Shift, off: int) -> int {
    larger(index(g.seed as int, s.at + off, g.stride as int), g.first(lo, None))
}
pub(in crate::recurrence) open spec fn early(g: Lattice, lo: int, s: Shift, quota: Option<i64>) -> Option<int> {
    least(g, g.first(lo, None), smaller(turn(g, lo, s, low(s)), cap(quota)), s.before as int, lo)
}
pub(in crate::recurrence) open spec fn late(g: Lattice, lo: int, s: Shift, quota: Option<i64>) -> Option<int> {
    least(g, turn(g, lo, s, high(s)), cap(quota), s.after as int, lo)
}
pub(in crate::recurrence) open spec fn mid(g: Lattice, lo: int, s: Shift, quota: Option<i64>, c: i64) -> Option<int> {
    least(g, turn(g, lo, s, low(s)), smaller(turn(g, lo, s, high(s)), cap(quota)), c as int, lo)
}
#[verifier::opaque]
pub(in crate::recurrence) open spec fn middle(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>)
    -> (Option<int>, Option<int>)
{
    if s.before == s.after { (None, None) }
    else if s.before < s.after {
        match p.gap {
            Gap::ShiftForward => (mid(g, lo, s, quota, s.before), None),
            Gap::ShiftBackward => (mid(g, lo, s, quota, s.after), None),
            Gap::Transition => (
                if turn(g, lo, s, low(s)) < smaller(turn(g, lo, s, high(s)), cap(quota)) && s.at >= lo {
                    Some(s.at as int)
                } else { None }, None),
            _ => (None, None),
        }
    } else {
        match p.overlap {
            Overlap::Earlier => (mid(g, lo, s, quota, s.before), None),
            Overlap::Later => (mid(g, lo, s, quota, s.after), None),
            Overlap::Both => (mid(g, lo, s, quota, s.before), mid(g, lo, s, quota, s.after)),
            _ => (None, None),
        }
    }
}
pub(in crate::recurrence) open spec fn sooner(a: Option<int>, b: Option<int>) -> Option<int> {
    match (a, b) {
        (Some(x), Some(y)) => Some(smaller(x, y)),
        (None, _) => b,
        _ => a,
    }
}
#[verifier::opaque]
pub(in crate::recurrence) open spec fn hit(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>) -> Option<int> {
    let (a, b) = middle(g, lo, s, p, quota);
    sooner(sooner(early(g, lo, s, quota), a), sooner(b, late(g, lo, s, quota)))
}
pub(in crate::recurrence) open spec fn refusal(s: Shift, p: Policy) -> Option<Fault> {
    if s.before < s.after && p.gap is Error { Some(Fault::Missing) }
    else if s.before > s.after && p.overlap is Error { Some(Fault::Repeated) }
    else { None }
}
/// The first middle label the cursor does not already pass.
pub(in crate::recurrence) open spec fn suspect(g: Lattice, lo: int, s: Shift) -> int {
    larger(turn(g, lo, s, low(s)), index(g.seed as int, lo + low(s), g.stride as int))
}
#[verifier::opaque]
pub(in crate::recurrence) open spec fn refused(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>) -> bool {
    &&& refusal(s, p) is Some
    &&& suspect(g, lo, s) < turn(g, lo, s, high(s))
    &&& g.label(suspect(g, lo, s)) - high(s) < cutoff(early(g, lo, s, quota))
}

// --- The least image ---
pub(in crate::recurrence) open spec fn covered(g: Lattice, lo: int, s: Shift, quota: Option<i64>) -> bool {
    callable(g, lo, s, quota) && searched(lo, s)
}
pub(in crate::recurrence) open spec fn env(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>) -> bool {
    callable(g, lo, s, quota) && premises(g, lo, s, p, count(quota))
}
/// The three runs, and the labels before the first one searched.
pub(super) proof fn runs(g: Lattice, lo: int, s: Shift, i: int)
    requires covered(g, lo, s, None), g.stride <= DAY, g.seed <= lo - DAY, 0 <= i,
    ensures
        0 <= g.first(lo, None),
        i < g.first(lo, None) ==> g.label(i) < lo - DAY,
        g.first(lo, None) <= i ==> {
            &&& i < turn(g, lo, s, low(s)) <==> g.label(i) < s.at + low(s)
            &&& i < turn(g, lo, s, high(s)) <==> g.label(i) < s.at + high(s)
            &&& lo - 2 * DAY < g.label(i)
        },
{
    let d = g.stride as int;
    let x = lo - DAY - g.base;
    let k = x / d;
    assert(k * d <= x < k * d + d) by (nonlinear_arith) requires k == x / d, 0 < d;
    assert(0 <= k) by (nonlinear_arith) requires 0 < k * d + d, 0 < d, 0 <= x;
    if i < k { ordered(d, i, k); }
    if k < i { ordered(d, k, i); }
    g.below(s.at + low(s), i);
    g.below(s.at + high(s), i);
}
pub(super) proof fn turns(g: Lattice, lo: int, s: Shift)
    requires covered(g, lo, s, None), g.stride <= DAY, g.seed <= lo - DAY,
    ensures
        0 <= g.first(lo, None) <= turn(g, lo, s, low(s)) <= turn(g, lo, s, high(s)),
        turn(g, lo, s, high(s)) < i64::MAX,
        g.first(lo, None) * g.stride <= lo,
        g.label(turn(g, lo, s, high(s))) < lo + 7 * DAY,
        g.label(turn(g, lo, s, low(s))) < lo + 7 * DAY,
        g.label(g.first(lo, None)) < lo + DAY,
{
    let d = g.stride as int;
    let x = lo - DAY - g.base;
    let k = g.first(lo, None);
    runs(g, lo, s, k);
    assert(k * d <= x && k <= x) by (nonlinear_arith) requires k == x / d, 0 < d, 0 <= x;
    index_bounds(g.seed as int, s.at + low(s), d);
    index_bounds(g.seed as int, s.at + high(s), d);
    let m = turn(g, lo, s, low(s));
    let n = turn(g, lo, s, high(s));
    if n < m { runs(g, lo, s, n); }
}
pub(super) proof fn suspect_fits(g: Lattice, lo: int, s: Shift)
    requires covered(g, lo, s, None), g.stride <= DAY, g.seed <= lo - DAY,
    ensures
        fits(g, suspect(g, lo, s), 0),
        g.first(lo, None) <= suspect(g, lo, s) <= END,
{
    let d = g.stride as int;
    turns(g, lo, s);
    index_bounds(g.seed as int, lo + low(s), d);
    index_bounds(g.seed as int, s.at + low(s), d);
    assert(0 <= suspect(g, lo, s) * d) by (nonlinear_arith)
        requires 0 <= suspect(g, lo, s), 0 < d;
    assert(g.first(lo, None) <= lo) by (nonlinear_arith)
        requires g.first(lo, None) * d <= lo, 0 <= g.first(lo, None), 0 < d;
}
/// Images read before the change precede it, so the cutoff is the image.
pub(super) proof fn early_fits(g: Lattice, lo: int, s: Shift, quota: Option<i64>)
    requires covered(g, lo, s, quota), g.stride <= DAY, g.seed <= lo - DAY,
    ensures early(g, lo, s, quota) matches Some(h) ==> h < END,
{
    let f = g.first(lo, None);
    let to = smaller(turn(g, lo, s, low(s)), cap(quota));
    turns(g, lo, s);
    least_found(g, f, to, s.before as int, lo);
    if let Some(h) = early(g, lo, s, quota) {
        let j = choose|j: int| f <= j < to && h == #[trigger] g.label(j) - s.before;
        runs(g, lo, s, j);
    }
}
pub(super) proof fn hit_sound(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>, h: int)
    requires env(g, lo, s, p, quota), hit(g, lo, s, p, quota) == Some(h),
    ensures
        lo <= h,
        exists|i: int| 0 <= i && under(count(quota), i) && #[trigger] image(g, s, p, i, h),
{
    reveal(hit);
    reveal(middle);
    let f = g.first(lo, None);
    let m = turn(g, lo, s, low(s));
    let n = turn(g, lo, s, high(s));
    let z = smaller(n, cap(quota));
    turns(g, lo, s);
    least_found(g, f, smaller(m, cap(quota)), s.before as int, lo);
    least_found(g, m, z, s.before as int, lo);
    least_found(g, m, z, s.after as int, lo);
    least_found(g, n, cap(quota), s.after as int, lo);
    let (a, b) = middle(g, lo, s, p, quota);
    if early(g, lo, s, quota) == Some(h) {
        let j = choose|j: int| f <= j < smaller(m, cap(quota)) && h == #[trigger] g.label(j) - s.before;
        runs(g, lo, s, j);
        assert(image(g, s, p, j, h));
    } else if late(g, lo, s, quota) == Some(h) {
        let j = choose|j: int| n <= j < cap(quota) && h == #[trigger] g.label(j) - s.after;
        runs(g, lo, s, j);
        assert(image(g, s, p, j, h));
    } else if mid(g, lo, s, quota, s.before) == Some(h) && (a == Some(h) && (p.gap is ShiftForward || s.before > s.after)
        && !(s.before > s.after && p.overlap is Later)) {
        let j = choose|j: int| m <= j < z && h == #[trigger] g.label(j) - s.before;
        runs(g, lo, s, j);
        assert(image(g, s, p, j, h));
    } else if s.before < s.after && p.gap is Transition {
        runs(g, lo, s, m);
        assert(image(g, s, p, m, h));
    } else {
        let j = choose|j: int| m <= j < z && h == #[trigger] g.label(j) - s.after;
        runs(g, lo, s, j);
        assert(image(g, s, p, j, h));
    }
}
pub(super) proof fn hit_least(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>, i: int, u: int)
    requires
        env(g, lo, s, p, quota),
        0 <= i, under(count(quota), i), lo <= u, image(g, s, p, i, u),
    ensures hit(g, lo, s, p, quota) matches Some(h) && h <= u,
{
    reveal(hit);
    reveal(middle);
    let f = g.first(lo, None);
    let m = turn(g, lo, s, low(s));
    let n = turn(g, lo, s, high(s));
    turns(g, lo, s);
    runs(g, lo, s, i);
    always(g, lo, s, quota);
    least_found(g, f, smaller(m, cap(quota)), s.before as int, lo);
    least_found(g, m, smaller(n, cap(quota)), s.before as int, lo);
    least_found(g, m, smaller(n, cap(quota)), s.after as int, lo);
    least_found(g, n, cap(quota), s.after as int, lo);
    assert(f <= i);
}
/// Without COUNT the late run always has a hit.
pub(super) proof fn always(g: Lattice, lo: int, s: Shift, quota: Option<i64>)
    requires covered(g, lo, s, quota), g.stride <= DAY, g.seed <= lo - DAY,
    ensures quota is None ==> late(g, lo, s, quota) is Some,
{
    reveal(least);
    turns(g, lo, s);
    index_bounds(g.seed as int, lo + s.after, g.stride as int);
}

// --- The loop ---
/// `kept` is the least hit of the labels before `i`.
pub(in crate::recurrence) open spec fn kept_at(g: Lattice, lo: int, s: Shift, p: Policy, i: int, kept: Option<int>) -> bool {
    match kept {
        Some(h) => least_hit(g, lo, s, p, Some(i), h),
        None => !some_hit(g, lo, s, p, Some(i)),
    }
}
/// Slots spent are labels passed, since with COUNT every label spends one.
pub(in crate::recurrence) open spec fn spent(quota: Option<i64>, i: int, used: int) -> bool {
    quota is Some ==> used == i
}
pub(super) proof fn keeps(g: Lattice, lo: int, s: Shift, p: Policy, i: int, kept: Option<int>)
    requires
        0 <= i,
        kept_at(g, lo, s, p, i, kept),
        forall|u: int| #[trigger] image(g, s, p, i, u) ==> u < END,
    ensures kept_at(g, lo, s, p, i + 1, insert_all(kept, lo, resolve(s, p, g.label(i)))),
{
    let m = resolve(s, p, g.label(i));
    let next = insert_all(kept, lo, m);
    match m {
        Images::One(a) => { assert(image(g, s, p, i, a)); },
        Images::Two(a, b) => { assert(image(g, s, p, i, a) && image(g, s, p, i, b)); },
        _ => {},
    }
    if let Some(h) = next {
        if kept == Some(h) {
            let k = choose|k: int| 0 <= k && under(Some(i), k) && #[trigger] image(g, s, p, k, h);
            assert(under(Some(i + 1), k) && image(g, s, p, k, h));
        } else {
            assert(under(Some(i + 1), i) && image(g, s, p, i, h));
        }
        assert forall|k: int, u: int| 0 <= k && under(Some(i + 1), k) && lo <= u
            && #[trigger] image(g, s, p, k, u) implies h <= u by
        {
            if k < i {
                assert(under(Some(i), k));
                assert(kept is Some);
            }
        }
    } else {
        assert forall|k: int, u: int| 0 <= k && under(Some(i + 1), k) && lo <= u
            implies !#[trigger] image(g, s, p, k, u) by
        {
            if k < i { assert(under(Some(i), k)); }
        }
    }
}
/// The loop's cutoff is the one in the direct properties, and the only one.
pub(super) proof fn cut(g: Lattice, lo: int, s: Shift, p: Policy, i: int, kept: Option<int>)
    requires 0 <= i, kept_at(g, lo, s, p, i, kept),
    ensures
        cutoff_at(g, lo, s, p, i, cutoff(kept)),
        forall|c: int| #[trigger] cutoff_at(g, lo, s, p, i, c) ==> c == cutoff(kept),
{
    if let Some(h) = kept {
        let k = choose|k: int| 0 <= k && under(Some(i), k) && #[trigger] image(g, s, p, k, h);
        assert(0 <= k < i && lo <= h && image(g, s, p, k, h));
    }
    assert forall|k: int, u: int| 0 <= k < i && lo <= u && #[trigger] image(g, s, p, k, u)
        implies cutoff(kept) <= u by
    {
        assert(under(Some(i), k));
    }
    assert forall|c: int| #[trigger] cutoff_at(g, lo, s, p, i, c) implies c == cutoff(kept) by {
        if c != END {
            let k = choose|k: int| 0 <= k < i && lo <= c && #[trigger] image(g, s, p, k, c);
            assert(cutoff(kept) <= c);
        }
    }
}
/// One uneventful iteration.
pub(super) proof fn passes(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>,
    i: int, used: int, kept: Option<int>) -> (r: (int, Option<int>))
    requires
        env(g, lo, s, p, quota),
        g.first(lo, count(quota)) <= i,
        under(count(quota), i),
        spent(quota, i, used),
        kept_at(g, lo, s, p, i, kept),
        g.label(i) - DAY < cutoff(kept),
        g.label(i) < END,
        forall|u: int| #[trigger] image(g, s, p, i, u) ==> u < END,
        forall|f: Fault| !#[trigger] fault_at(g, lo, s, p, count(quota), i, f),
    ensures
        step(g, lo, s, p, count(quota), i, used, kept) == (Step::Next { used: r.0, kept: r.1 }),
        spent(quota, i + 1, r.0),
        kept_at(g, lo, s, p, i + 1, r.1),
{
    let q = count(quota);
    let l = g.label(i);
    let m = resolve(s, p, l);
    starts(g, lo, s, quota, i);
    keeps(g, lo, s, p, i, kept);
    cut(g, lo, s, p, i, kept);
    match m {
        Images::One(a) => { assert(image(g, s, p, i, a)); },
        Images::Two(a, b) => { assert(image(g, s, p, i, a) && image(g, s, p, i, b)); },
        Images::Refused(f) => { assert(!fault_at(g, lo, s, p, q, i, f)); },
        _ => {},
    }
    if let Some(k) = kept { if k < END { assert(cutoff(kept) == k); } }
    (if m.consumes() { used + 1 } else { used }, insert_all(kept, lo, m))
}
/// Labels searched lie inside their period and well inside the era.
pub(super) proof fn starts(g: Lattice, lo: int, s: Shift, quota: Option<i64>, i: int)
    requires
        covered(g, lo, s, quota), g.stride <= DAY, g.seed <= lo - DAY,
        quota is Some ==> g.seed >= DAY,
        g.first(lo, count(quota)) <= i,
    ensures
        0 <= i,
        DAY <= g.label(i),
        g.start(i) <= g.label(i) < g.start(i + 1),
        g.base + i * g.stride <= g.label(i) < g.base + (i + 1) * g.stride,
{
    runs(g, lo, s, g.first(lo, None));
    runs(g, lo, s, i);
    assert(0 <= i * g.stride) by (nonlinear_arith) requires 0 <= i, 0 < g.stride;
    assert((i + 1) * g.stride == i * g.stride + g.stride) by (nonlinear_arith);
}
pub(super) proof fn climbs(g: Lattice, i: int, j: int)
    requires 0 < g.stride, i <= j,
    ensures
        g.label(i) <= g.label(j),
        g.base + i * g.stride <= g.base + j * g.stride,
        g.start(i) <= g.start(j),
{
    if i < j { ordered(g.stride as int, i, j); }
}
/// An image is within a day of its label.
pub(super) proof fn near(s: Shift, p: Policy, l: int, u: int)
    requires -DAY < s.before < DAY, -DAY < s.after < DAY, resolve(s, p, l).has(u),
    ensures l - DAY < u < l + DAY,
{}
/// From the label of a hit on, no label can be the source of an earlier one.
pub(super) proof fn found(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>, h: int,
    i: int, kept: Option<int>)
    requires
        env(g, lo, s, p, quota),
        least_hit(g, lo, s, p, count(quota), h),
        0 <= i,
        quota matches Some(n) ==> i <= n,
        kept_at(g, lo, s, p, i, kept),
        under(count(quota), i) ==> h + DAY <= g.label(i),
    ensures kept == Some(h),
{
    let q = count(quota);
    let k = choose|k: int| 0 <= k && under(q, k) && #[trigger] image(g, s, p, k, h);
    near(s, p, g.label(k), h);
    if i <= k { climbs(g, i, k); }
    assert(under(Some(i), k) && image(g, s, p, k, h));
    if let Some(v) = kept {
        let j = choose|j: int| 0 <= j && under(Some(i), j) && #[trigger] image(g, s, p, j, v);
        near(s, p, g.label(j), v);
        assert(v <= h);
        assert(under(q, j));
    }
}
/// Before the hit is found the cutoff is no lower.
pub(super) proof fn pending(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>, h: int,
    i: int, kept: Option<int>)
    requires
        least_hit(g, lo, s, p, count(quota), h), h < END,
        under(count(quota), i),
        kept_at(g, lo, s, p, i, kept),
    ensures h <= cutoff(kept),
{
    if let Some(v) = kept {
        let j = choose|j: int| 0 <= j && under(Some(i), j) && #[trigger] image(g, s, p, j, v);
        assert(under(count(quota), j));
    }
}
pub(super) proof fn agree_at(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>, h: int,
    cost: int, i: int, used: int, kept: Option<int>)
    requires
        env(g, lo, s, p, quota),
        readable(g, lo, s, p, count(quota), Verdict::At(h), cost),
        h < lo + 2 * DAY,
        g.first(lo, count(quota)) <= i <= g.first(lo, count(quota)) + cost,
        spent(quota, i, used),
        kept_at(g, lo, s, p, i, kept),
    ensures
        run(g, lo, s, p, count(quota), i, used, kept)
            == (Verdict::At(h), g.first(lo, count(quota)) + cost - i),
    decreases g.first(lo, count(quota)) + cost - i,
{
    let q = count(quota);
    let f = g.first(lo, q);
    let end = f + cost;
    starts(g, lo, s, quota, i);
    if i < end {
        assert(g.start(i) < h + DAY && under(q, i));
        pending(g, lo, s, p, quota, h, i, kept);
        if g.label(i) - DAY >= cutoff(kept) {
            found(g, lo, s, p, quota, h, i, kept);
            assert(!(g.start(i + 1) < h + DAY));
            assert(i + 1 == end);
        } else {
            assert forall|u: int| #[trigger] image(g, s, p, i, u) implies u < END by {
                near(s, p, g.label(i), u);
            }
            let (u2, k2) = passes(g, lo, s, p, quota, i, used, kept);
            agree_at(g, lo, s, p, quota, h, cost, i + 1, u2, k2);
        }
    } else {
        if f < end { assert(g.start(end - 1) < h + DAY && under(q, end - 1)); }
        assert(!(g.start(i) < h + DAY && under(q, i)));
        found(g, lo, s, p, quota, h, i, kept);
    }
}
pub(super) proof fn agree_exhausted(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>,
    cost: int, i: int, used: int, kept: Option<int>)
    requires
        env(g, lo, s, p, quota),
        readable(g, lo, s, p, count(quota), Verdict::Exhausted, cost),
        0 <= i <= cost,
        spent(quota, i, used),
        kept_at(g, lo, s, p, i, kept),
    ensures run(g, lo, s, p, count(quota), i, used, kept) == (Verdict::Exhausted, cost - i),
    decreases cost - i,
{
    let q = count(quota);
    if let Some(v) = kept {
        let j = choose|j: int| 0 <= j && under(Some(i), j) && #[trigger] image(g, s, p, j, v);
        assert(under(q, j) && image(g, s, p, j, v));
    }
    starts(g, lo, s, quota, i);
    if i < cost {
        let m = resolve(s, p, g.label(i));
        assert(m.consumes());
        let v = match m { Images::One(a) => a, Images::Two(a, _) => a, _ => 0 };
        assert(image(g, s, p, i, v));
        near(s, p, g.label(i), v);
        assert forall|u: int| #[trigger] image(g, s, p, i, u) implies u < END by {}
        let (u2, k2) = passes(g, lo, s, p, quota, i, used, kept);
        agree_exhausted(g, lo, s, p, quota, cost, i + 1, u2, k2);
    }
}
pub(super) proof fn agree_fail(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>, f: Fault,
    j: int, i: int, used: int, kept: Option<int>)
    requires
        env(g, lo, s, p, quota),
        fault_at(g, lo, s, p, count(quota), j, f),
        faultless(g, lo, s, p, count(quota), j),
        g.first(lo, count(quota)) <= i <= j,
        spent(quota, i, used),
        kept_at(g, lo, s, p, i, kept),
    ensures run(g, lo, s, p, count(quota), i, used, kept) == (Verdict::Fail(f), j - i + 1),
    decreases j - i,
{
    let q = count(quota);
    let c = choose|c: int| #[trigger] cutoff_at(g, lo, s, p, j, c) && relevant(s, g.label(j), lo, q, c);
    starts(g, lo, s, quota, i);
    climbs(g, i, j);
    cut(g, lo, s, p, i, kept);
    if i < j {
        // The cutoff only falls.
        if cutoff(kept) != END {
            let k = choose|k: int| 0 <= k < i && lo <= cutoff(kept) && #[trigger] image(g, s, p, k, cutoff(kept));
            assert(0 <= k < j && image(g, s, p, k, cutoff(kept)));
        }
        assert forall|e: Fault| !#[trigger] fault_at(g, lo, s, p, q, i, e) by {}
        let (u2, k2) = passes(g, lo, s, p, quota, i, used, kept);
        agree_fail(g, lo, s, p, quota, f, j, i + 1, u2, k2);
    } else {
        assert(c == cutoff(kept));
    }
}
/// Labels before the first one searched have no hit.
pub(super) proof fn empty(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>)
    requires env(g, lo, s, p, quota),
    ensures kept_at(g, lo, s, p, g.first(lo, count(quota)), None),
{
    let f = g.first(lo, count(quota));
    assert forall|k: int, u: int| 0 <= k && under(Some(f), k) && lo <= u
        implies !#[trigger] image(g, s, p, k, u) by
    {
        runs(g, lo, s, k);
        if image(g, s, p, k, u) { near(s, p, g.label(k), u); }
    }
}

// --- The direct properties of the closed form ---
/// The cutoff on reaching a refused middle label.
pub(super) proof fn cut_mid(g: Lattice, lo: int, s: Shift, p: Policy, i: int)
    requires
        env(g, lo, s, p, None),
        refusal(s, p) is Some,
        turn(g, lo, s, low(s)) <= i <= turn(g, lo, s, high(s)),
    ensures kept_at(g, lo, s, p, i, early(g, lo, s, None)),
{
    let f = g.first(lo, None);
    let m = turn(g, lo, s, low(s));
    turns(g, lo, s);
    least_found(g, f, smaller(m, cap(None)), s.before as int, lo);
    if let Some(h) = early(g, lo, s, None) {
        let j = choose|j: int| f <= j < m && h == #[trigger] g.label(j) - s.before;
        runs(g, lo, s, j);
        assert(under(Some(i), j) && image(g, s, p, j, h));
    }
    assert forall|k: int, u: int| 0 <= k && under(Some(i), k) && lo <= u && #[trigger] image(g, s, p, k, u)
        implies (early(g, lo, s, None) matches Some(h) && h <= u) by
    {
        runs(g, lo, s, k);
        near(s, p, g.label(k), u);
    }
}
pub(super) proof fn readable_fail(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>)
    requires env(g, lo, s, p, quota), refused(g, lo, s, p, quota),
    ensures
        quota is None,
        g.first(lo, None) <= suspect(g, lo, s),
        fault_at(g, lo, s, p, None, suspect(g, lo, s), refusal(s, p).unwrap()),
        faultless(g, lo, s, p, None, suspect(g, lo, s)),
{
    reveal(refused);
    let j = suspect(g, lo, s);
    turns(g, lo, s);
    runs(g, lo, s, j);
    g.below(lo + low(s), j);
    cut_mid(g, lo, s, p, j);
    cut(g, lo, s, p, j, early(g, lo, s, None));
    assert forall|k: int, e: Fault| 0 <= k < j implies !#[trigger] fault_at(g, lo, s, p, None, k, e) by {
        runs(g, lo, s, k);
        g.below(lo + low(s), k);
    }
}
pub(super) proof fn accepts(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>)
    requires env(g, lo, s, p, quota), !refused(g, lo, s, p, quota),
    ensures no_fault(g, lo, s, p, count(quota)),
{
    reveal(refused);
    let j = suspect(g, lo, s);
    turns(g, lo, s);
    assert forall|k: int, e: Fault| !#[trigger] fault_at(g, lo, s, p, count(quota), k, e) by {
        if fault_at(g, lo, s, p, count(quota), k, e) {
            assert(refusal(s, p) is Some && quota is None);
            runs(g, lo, s, k);
            g.below(lo + low(s), k);
            cut_mid(g, lo, s, p, k);
            cut(g, lo, s, p, k, early(g, lo, s, None));
            climbs(g, j, k);
        }
    }
}
/// Periods charged up to a hit, less those before the first one searched.
pub(in crate::recurrence) open spec fn stop(g: Lattice, quota: Option<i64>, h: int) -> int {
    smaller(index(g.base as int, h + DAY, g.stride as int), cap(quota))
}
pub(super) proof fn debits(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>, h: int)
    requires
        env(g, lo, s, p, quota),
        least_hit(g, lo, s, p, count(quota), h),
        h < lo + 2 * DAY,
    ensures
        debit(g, lo, count(quota), h, stop(g, quota, h) - g.first(lo, count(quota))),
        stop(g, quota, h) <= if quota is None { g.first(lo, None) + 5 * DAY } else { cap(quota) },
{
    let q = count(quota);
    let f = g.first(lo, q);
    let d = g.stride as int;
    let e = index(g.base as int, h + DAY, d);
    index_bounds(g.base as int, h + DAY, d);
    runs(g, lo, s, f);
    assert forall|i: int| f <= i implies
        (i < stop(g, quota, h) <==> #[trigger] g.start(i) < h + DAY && under(q, i)) by
    {
        below(g.base as int, h + DAY, d, i);
    }
    let k = choose|k: int| 0 <= k && under(q, k) && #[trigger] image(g, s, p, k, h);
    near(s, p, g.label(k), h);
    runs(g, lo, s, k);
    starts(g, lo, s, quota, k);
    below(g.base as int, h + DAY, d, k);
    if quota is None && f + 5 * DAY < e {
        let i = f + 5 * DAY;
        below(g.base as int, h + DAY, d, i);
        assert(i * d == f * d + 5 * DAY * d) by (nonlinear_arith) requires i == f + 5 * DAY;
        starts(g, lo, s, quota, f);
    }
}

// --- The answer ---
/// The reply of the code for each closed form.
#[verifier::opaque]
pub(in crate::recurrence) open spec fn answer(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>)
    -> Option<(Reply, int)>
{
    let f = g.first(lo, count(quota));
    if refused(g, lo, s, p, quota) {
        let e = if s.before < s.after { Error::MissingTime } else { Error::RepeatedTime };
        Some((Reply::Fail(e), suspect(g, lo, s) - g.first(lo, None) + 1))
    } else {
        match hit(g, lo, s, p, quota) {
            Some(h) if h < lo + 2 * DAY => Some((Reply::At(h as i64), stop(g, quota, h) - f)),
            Some(_) => None,
            None => Some((Reply::Exhausted, cap(quota))),
        }
    }
}
/// `answer` as the code returns it.
pub(in crate::recurrence) open spec fn answered(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>,
    r: Option<(Reply, usize)>) -> bool
{
    if !premises(g, lo, s, p, count(quota)) { r is None }
    else {
        match (answer(g, lo, s, p, quota), r) {
            (Some((x, n)), Some((y, m))) => x == y && n == m,
            (None, None) => true,
            _ => false,
        }
    }
}
/// The closed form meets the contract. The implication keeps the contract
/// out of the solver's sight until the reply is known.
pub(super) proof fn closed_form(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>)
    requires callable(g, lo, s, quota),
    ensures
        forall|r: Option<(Reply, usize)>| answered(g, lo, s, p, quota, r)
            ==> #[trigger] contract(g, lo, s, p, count(quota), r),
        env(g, lo, s, p, quota) ==> bounded(g, lo, s, p, quota),
{
    reveal(answer);
    if premises(g, lo, s, p, count(quota)) { accepted(g, lo, s, p, quota); }
}
/// The cost fits, and only COUNT ends the rule.
pub(in crate::recurrence) open spec fn bounded(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>) -> bool {
    &&& answer(g, lo, s, p, quota) matches Some((_, n)) ==> 0 <= n <= u32::MAX
    &&& answer(g, lo, s, p, quota) matches Some((Reply::Exhausted, _)) ==> quota is Some
}
pub(super) proof fn accepted(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<i64>)
    requires env(g, lo, s, p, quota),
    ensures
        match answer(g, lo, s, p, quota) {
            Some((r, n)) => {
                &&& 0 <= n <= u32::MAX
                &&& contract(g, lo, s, p, count(quota), Some((r, n as usize)))
            },
            None => contract(g, lo, s, p, count(quota), None),
        },
        !refused(g, lo, s, p, quota) && hit(g, lo, s, p, quota) is None ==> quota is Some,
{
    reveal(answer);
    reveal(refused);
    reveal(hit);
    let q = count(quota);
    let f = g.first(lo, q);
    empty(g, lo, s, p, quota);
    if refused(g, lo, s, p, quota) {
        let j = suspect(g, lo, s);
        let e = refusal(s, p).unwrap();
        readable_fail(g, lo, s, p, quota);
        agree_fail(g, lo, s, p, quota, e, j, f, 0, None);
        few(g, lo, s, j);
        let n = j - f + 1;
        assert(readable(g, lo, s, p, q, Verdict::Fail(e), n));
        assert(says(answer(g, lo, s, p, quota).unwrap().0, Verdict::Fail(e)));
        assert(!no_fault(g, lo, s, p, q));
    } else {
        accepts(g, lo, s, p, quota);
        always(g, lo, s, quota);
        assert forall|i: int, u: int| 0 <= i && under(q, i) && lo <= u && #[trigger] image(g, s, p, i, u)
            implies (hit(g, lo, s, p, quota) matches Some(h) && h <= u) by
        {
            hit_least(g, lo, s, p, quota, i, u);
        }
        if let Some(h) = hit(g, lo, s, p, quota) {
            hit_sound(g, lo, s, p, quota, h);
            assert(least_hit(g, lo, s, p, q, h));
            if h < lo + 2 * DAY {
                let n = stop(g, quota, h) - f;
                debits(g, lo, s, p, quota, h);
                agree_at(g, lo, s, p, quota, h, n, f, 0, None);
                assert(says(Reply::At(h as i64), Verdict::At(h)));
                assert(!far(g, lo, s, p, q));
            } else {
                assert(some_hit(g, lo, s, p, q));
            }
        } else {
            agree_exhausted(g, lo, s, p, quota, cap(quota), 0, 0, None);
            assert(says(Reply::Exhausted, Verdict::Exhausted));
        }
    }
}
/// Labels up to a fault are few.
pub(super) proof fn few(g: Lattice, lo: int, s: Shift, j: int)
    requires
        covered(g, lo, s, None), g.stride <= DAY, g.seed <= lo - DAY,
        g.first(lo, None) <= j < turn(g, lo, s, high(s)),
    ensures j - g.first(lo, None) + 1 <= 10 * DAY,
{
    let f = g.first(lo, None);
    turns(g, lo, s);
    runs(g, lo, s, j);
    runs(g, lo, s, f);
    assert(j * g.stride - f * g.stride >= j - f) by (nonlinear_arith) requires f <= j, 1 <= g.stride;
}

/// The label of a reported policy error lies in the window with the one
/// change. The counterpart of `checks::window`, which covers a hit.
proof fn fault_window(g: Lattice, lo: int, s: Shift, p: Policy)
    requires
        env(g, lo, s, p, None),
        refused(g, lo, s, p, None),
    ensures lo - 2 * DAY < g.label(suspect(g, lo, s)) < lo + 4 * DAY,
{
    let f = g.first(lo, None);
    let m = turn(g, lo, s, low(s));
    let i = suspect(g, lo, s);
    reveal(refused);
    turns(g, lo, s);
    suspect_fits(g, lo, s);
    runs(g, lo, s, i);
    index_bounds(g.seed as int, lo + low(s), g.stride as int);
    index_bounds(g.seed as int, lo + s.before, g.stride as int);
    index_bounds(g.seed as int, s.at + low(s), g.stride as int);
    least_found(g, f, m, s.before as int, lo);
    // A label that late would follow an earlier hit that hides the error.
    if g.label(i) >= lo + 4 * DAY {
        runs(g, lo, s, m - 1);
        runs(g, lo, s, m);
        g.rises(m - 1, m);
        assert((m - 1) * g.stride + g.stride == m * g.stride) by (nonlinear_arith);
        reveal(least);
    }
}

} // verus!
