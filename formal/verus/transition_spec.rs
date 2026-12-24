//! Contract for `Lattice::successor`, written without reading its body.
//! Read by Verus only. The module is behind `cfg(verus_keep_ghost)`, so
//! ordinary builds and the published package do not need this file.
use super::super::{
    calendar::DAY,
    resolution::{Gap, Overlap, Policy},
    Error,
};
use super::{Lattice, Reply, Shift};
use vstd::prelude::*;

verus! {

/// `calendar::END` has an exec body. Its own postcondition is this value.
pub(in crate::recurrence) spec const END: i64 = 315537897600;

// ===== SPEC: one label =====
/// What a local label means on a clock that reads `u + before` for u < at
/// and `u + after` for u >= at (resolution.rs `classify`, Resolution.lean).
pub(in crate::recurrence) enum Mapping { Unique(int), Gap, Overlap }

pub(in crate::recurrence) open spec fn mapping(s: Shift, l: int) -> Mapping {
    let old = l - s.before < s.at;    // read before the change
    let new = l - s.after >= s.at;    // read from the change on
    if old && new { Mapping::Overlap }
    else if old { Mapping::Unique(l - s.before) }
    else if new { Mapping::Unique(l - s.after) }
    else { Mapping::Gap }
}

/// OutOfRange is the collector's third failure. `Reply` can never carry it.
pub(in crate::recurrence) enum Fault { Missing, Repeated, OutOfRange }
pub(in crate::recurrence) enum Images { Nil, One(int), Two(int, int), Refused(Fault) }

pub(in crate::recurrence) open spec fn resolve(s: Shift, p: Policy, l: int) -> Images {
    let old = l - s.before;
    let new = l - s.after;
    match mapping(s, l) {
        Mapping::Unique(u) => Images::One(u),
        Mapping::Gap => match p.gap {
            Gap::Skip => Images::Nil,
            Gap::ShiftForward => Images::One(old),
            Gap::ShiftBackward => Images::One(new),
            Gap::Transition => Images::One(s.at as int),
            Gap::Error => Images::Refused(Fault::Missing),
        },
        Mapping::Overlap => match p.overlap {
            Overlap::Earlier => Images::One(old),
            Overlap::Later => Images::One(new),
            Overlap::Both => Images::Two(old, new),
            Overlap::Skip => Images::Nil,
            Overlap::Error => Images::Refused(Fault::Repeated),
        },
    }
}

impl Images {
    pub(in crate::recurrence) open spec fn has(self, u: int) -> bool {
        match self {
            Images::One(a) => u == a,
            Images::Two(a, b) => u == a || u == b,
            _ => false,
        }
    }
    /// A label with an image spends one COUNT slot, visible or not.
    pub(in crate::recurrence) open spec fn consumes(self) -> bool { self is One || self is Two }
}

/// Relevance.needed: the envelope of possible images meets [lo, upper).
/// With COUNT the collector drops the lower bound (query.rs `from`).
pub(in crate::recurrence) open spec fn relevant(s: Shift, l: int, lo: int, quota: Option<int>, upper: int) -> bool {
    let (first, last) = match mapping(s, l) {
        Mapping::Unique(u) => (u, u),
        Mapping::Gap => (l - s.after, l - s.before),
        Mapping::Overlap => (l - s.before, l - s.after),
    };
    (quota is Some || lo <= last) && first < upper
}

// ===== SPEC: the grid =====
impl Lattice {
    pub(in crate::recurrence) open spec fn label(self, i: int) -> int { self.seed + i * self.stride }
    /// Grid::period start, clipped to the era.
    pub(in crate::recurrence) open spec fn start(self, i: int) -> int {
        let x = self.base + i * self.stride;
        if x < 0 { 0 } else { x }
    }
    /// Where the collector begins: 0 with COUNT, else Grid::seek(lo - 1d).
    pub(in crate::recurrence) open spec fn first(self, lo: int, quota: Option<int>) -> int {
        let x = lo - DAY - self.base;
        if quota is Some || x < 0 { 0 } else { x / self.stride as int }
    }
}

pub(in crate::recurrence) open spec fn under(quota: Option<int>, n: int) -> bool {
    quota matches Some(q) ==> n < q
}

// ===== SPEC: the generic loop =====
// `collect_from` for: plain fixed grid, no UNTIL, no additions or exceptions,
// cap == 1, stop == local_stop == END, zone envelope (-1d, +1d).
// Left out because they cannot matter here: the `local < seed` skip (i >= 0),
// and the `uniform` prefix jump, which gives the same verdict. The count of
// steps is the charge of this plain loop. `successor` does not report it.
pub(in crate::recurrence) enum Verdict { At(int), Exhausted, Fail(Fault) }

pub(in crate::recurrence) enum Step {
    Halt(Verdict),                          // stop before charging
    Last(Verdict),                          // charge one, then stop
    Next { used: int, kept: Option<int> },  // charge one, go on
}

pub(in crate::recurrence) open spec fn cutoff(kept: Option<int>) -> int {
    match kept { Some(t) if t < END => t, _ => END as int }
}
pub(in crate::recurrence) open spec fn finish(kept: Option<int>) -> Verdict {
    match kept { Some(t) => Verdict::At(t), None => Verdict::Exhausted }
}
/// Retained::Point insert after the `t >= lo && t < stop` filter.
pub(in crate::recurrence) open spec fn insert(kept: Option<int>, lo: int, t: int) -> Option<int> {
    if t < lo || t >= END { kept }
    else { match kept { Some(k) if k <= t => kept, _ => Some(t) } }
}
pub(in crate::recurrence) open spec fn insert_all(kept: Option<int>, lo: int, m: Images) -> Option<int> {
    match m {
        Images::One(a) => insert(kept, lo, a),
        Images::Two(a, b) => insert(insert(kept, lo, a), lo, b),
        _ => kept,
    }
}
pub(in crate::recurrence) open spec fn in_era(m: Images) -> bool {
    match m {
        Images::One(a) => 0 <= a < END,
        Images::Two(a, b) => 0 <= a < END && 0 <= b < END,
        _ => true,
    }
}

/// Iteration `i`, with `used` COUNT slots spent and `kept` the best hit.
pub(in crate::recurrence) open spec fn step(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>,
    i: int, used: int, kept: Option<int>) -> Step
{
    let upper = cutoff(kept);
    let l = g.label(i);
    let m = resolve(s, p, l);
    let used2 = if m.consumes() { used + 1 } else { used };
    if g.start(i) >= END || !under(quota, used) || g.start(i) - DAY >= upper {
        Step::Halt(finish(kept))
    } else if l >= END {
        Step::Next { used, kept }                       // plain_tick is None
    } else if l - DAY >= upper {
        Step::Last(finish(kept))                        // period already charged
    } else if !relevant(s, l, lo, quota, upper) {
        Step::Next { used: used2, kept }                // no error, no hit
    } else if let Images::Refused(f) = m {
        Step::Last(Verdict::Fail(f))
    } else if !in_era(m) {
        Step::Last(Verdict::Fail(Fault::OutOfRange))
    } else {
        Step::Next { used: used2, kept: insert_all(kept, lo, m) }
    }
}

/// Distance left to END, the termination measure.
pub(in crate::recurrence) open spec fn room(g: Lattice, i: int) -> nat {
    let x = END - (g.base + i * g.stride);
    if x < 0 { 0 } else { x as nat }
}

/// Verdict and total charge of the loop from iteration `i`.
pub(in crate::recurrence) open spec fn run(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>,
    i: int, used: int, kept: Option<int>) -> (Verdict, int)
    decreases room(g, i)
    when g.stride > 0
    via run_decreases
{
    match step(g, lo, s, p, quota, i, used, kept) {
        Step::Halt(v) => (v, 0),
        Step::Last(v) => (v, 1),
        Step::Next { used, kept } => {
            let (v, n) = run(g, lo, s, p, quota, i + 1, used, kept);
            (v, n + 1)
        }
    }
}
#[via_fn]
proof fn run_decreases(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>,
    i: int, used: int, kept: Option<int>)
{
    assert((i + 1) * g.stride == i * g.stride + g.stride) by (nonlinear_arith);
}

pub(in crate::recurrence) open spec fn collector(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>)
    -> (Verdict, int)
{
    run(g, lo, s, p, quota, g.first(lo, quota), 0, None)
}

// ===== SPEC: direct properties =====
// Labels are i >= 0 with i < quota. This indexes slots correctly only when
// every label consumes one, which `premises` ensures. Labels at or past END
// are not generated, but no accepted reply depends on one.
/// `u` is an image of label `i`.
pub(in crate::recurrence) open spec fn image(g: Lattice, s: Shift, p: Policy, i: int, u: int) -> bool {
    resolve(s, p, g.label(i)).has(u)
}
pub(in crate::recurrence) open spec fn some_hit(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>) -> bool {
    exists|i: int, u: int| 0 <= i && under(quota, i) && lo <= u && #[trigger] image(g, s, p, i, u)
}
/// `h` is the least image at or after `lo` over all labels of the rule.
pub(in crate::recurrence) open spec fn least_hit(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>, h: int)
    -> bool
{
    &&& lo <= h
    &&& exists|i: int| 0 <= i && under(quota, i) && #[trigger] image(g, s, p, i, h)
    &&& forall|i: int, u: int| 0 <= i && under(quota, i) && lo <= u
            && #[trigger] image(g, s, p, i, u) ==> h <= u
}
/// `c` is the least image at or after `lo` of the labels before `i`, else END.
pub(in crate::recurrence) open spec fn cutoff_at(g: Lattice, lo: int, s: Shift, p: Policy, i: int, c: int) -> bool {
    &&& c == END || exists|k: int| 0 <= k < i && lo <= c && #[trigger] image(g, s, p, k, c)
    &&& c <= END
    &&& forall|k: int, u: int| 0 <= k < i && lo <= u && #[trigger] image(g, s, p, k, u) ==> c <= u
}
/// Label `i` is refused, and could still improve on the earlier labels.
pub(in crate::recurrence) open spec fn fault_at(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>,
    i: int, f: Fault) -> bool
{
    &&& 0 <= i && under(quota, i)
    &&& resolve(s, p, g.label(i)) == Images::Refused(f)
    &&& exists|c: int| #[trigger] cutoff_at(g, lo, s, p, i, c)
            && relevant(s, g.label(i), lo, quota, c)
}
pub(in crate::recurrence) open spec fn faultless(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>, n: int)
    -> bool
{
    forall|k: int, e: Fault| 0 <= k < n ==> !#[trigger] fault_at(g, lo, s, p, quota, k, e)
}
pub(in crate::recurrence) open spec fn no_fault(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>) -> bool {
    forall|k: int, e: Fault| !#[trigger] fault_at(g, lo, s, p, quota, k, e)
}
/// `cost` counts the periods from the first one searched that start before
/// `h + 1d` and are under COUNT. The hit's own period need not be the last.
pub(in crate::recurrence) open spec fn debit(g: Lattice, lo: int, quota: Option<int>, h: int, cost: int) -> bool {
    &&& 0 <= cost
    &&& forall|i: int| g.first(lo, quota) <= i ==>
            (i < g.first(lo, quota) + cost <==> #[trigger] g.start(i) < h + DAY && under(quota, i))
}

pub(in crate::recurrence) open spec fn readable(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>,
    v: Verdict, cost: int) -> bool
{
    match v {
        Verdict::At(h) => {
            &&& least_hit(g, lo, s, p, quota, h)
            &&& no_fault(g, lo, s, p, quota)
            &&& debit(g, lo, quota, h, cost)
        },
        // Only COUNT can end the rule, and every slot was charged.
        Verdict::Exhausted => {
            &&& !some_hit(g, lo, s, p, quota)
            &&& no_fault(g, lo, s, p, quota)
            &&& quota == Some(cost)
        },
        // Charged up to and including the faulty label.
        Verdict::Fail(f) => exists|i: int| {
            &&& #[trigger] fault_at(g, lo, s, p, quota, i, f)
            &&& faultless(g, lo, s, p, quota, i)
            &&& cost == i - g.first(lo, quota) + 1
        },
    }
}

// ===== SPEC: when None =====
/// The labels searched stay in the era, and no image is a day from its label.
pub(in crate::recurrence) open spec fn searched(lo: int, s: Shift) -> bool {
    &&& 4 * DAY <= lo < END - 5 * DAY
    &&& -DAY < s.before < DAY
    &&& -DAY < s.after < DAY
}
/// Premises the function checks itself (verification.md, "One-change").
pub(in crate::recurrence) open spec fn premises(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>) -> bool {
    &&& searched(lo, s)
    &&& g.stride <= DAY
    &&& g.seed <= lo - DAY
    // With COUNT: each label, in history too, spends one slot and stays in the era.
    &&& quota is Some ==> g.seed >= DAY && counts_every_label(p)
}
pub(in crate::recurrence) open spec fn counts_every_label(p: Policy) -> bool {
    !(p.gap is Skip || p.gap is Error || p.overlap is Skip || p.overlap is Error)
}
/// The next hit exists, is two days or more past the cursor, and no policy
/// error comes first. Labels that far may see another offset change.
pub(in crate::recurrence) open spec fn far(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>) -> bool {
    &&& no_fault(g, lo, s, p, quota)
    &&& some_hit(g, lo, s, p, quota)
    &&& forall|i: int, u: int| 0 <= i && under(quota, i) && lo <= u
            && #[trigger] image(g, s, p, i, u) ==> lo + 2 * DAY <= u
}
pub(in crate::recurrence) open spec fn declines(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>) -> bool {
    !premises(g, lo, s, p, quota) || far(g, lo, s, p, quota)
}

pub(in crate::recurrence) open spec fn says(r: Reply, v: Verdict) -> bool {
    match v {
        Verdict::At(t) => r matches Reply::At(x) && x == t,
        Verdict::Exhausted => r is Exhausted,
        Verdict::Fail(Fault::Missing) => r == Reply::Fail(Error::MissingTime),
        Verdict::Fail(Fault::Repeated) => r == Reply::Fail(Error::RepeatedTime),
        Verdict::Fail(Fault::OutOfRange) => false,
    }
}
pub(in crate::recurrence) open spec fn count(quota: Option<i64>) -> Option<int> {
    match quota { Some(q) => Some(q as int), None => None }
}

/// What the call site query.rs `Plan::successor` is assumed to establish.
/// Verus does not check that call.
pub(in crate::recurrence) open spec fn callable(g: Lattice, lo: int, s: Shift, quota: Option<i64>) -> bool {
    // Grid::new: the period holding the seed, widths and intervals positive.
    // Weekly bases can be negative, so no lower bound on base itself.
    &&& 0 < g.stride
    &&& g.base <= g.seed < g.base + g.stride
    // DTSTART is a parsed civil time (calendar.rs, years 1 to 9999).
    &&& 0 <= g.seed < END
    // Room for `lo - DAY`. Zone::neighborhood returns None below 4 * DAY.
    &&& i64::MIN + DAY <= lo
    // Zone::neighborhood: first change after lo-3d, kept only up to lo+4d.
    &&& lo - 3 * DAY < s.at <= lo + 4 * DAY
    // rule.count is Option<u32>, widened by i64::from.
    &&& quota matches Some(q) ==> 0 <= q <= u32::MAX
}

/// The whole postcondition. The first two clauses fix the result completely.
/// The work of the plain loop appears only inside the model: the function
/// does not return it, since a query pays for what it does and not for that.
/// The third is redundant given them; it is there to be read, and so that
/// trust need not rest on `run` alone.
pub(in crate::recurrence) open spec fn contract(g: Lattice, lo: int, s: Shift, p: Policy, quota: Option<int>,
    r: Option<Reply>) -> bool
{
    &&& r is None <==> declines(g, lo, s, p, quota)
    &&& r matches Some(reply) ==> says(reply, collector(g, lo, s, p, quota).0)
    &&& r matches Some(reply) ==>
            exists|v: Verdict| #[trigger] says(reply, v)
                && readable(g, lo, s, p, quota, v, collector(g, lo, s, p, quota).1)
}

} // verus!
