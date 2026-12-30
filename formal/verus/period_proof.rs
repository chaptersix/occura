//! Laws of `period_spec.rs`: the order of periods, what `seek` skips, and
//! that decoding is a strictly increasing bijection onto the selected
//! product. Read by Verus only.
use super::super::calendar::{proof as calendar, DAY};
use super::spec::*;
use super::{Grid, Product};
use crate::gregorian_spec as cal;
use vstd::arithmetic::div_mod::{
    lemma_div_is_ordered, lemma_fundamental_div_mod, lemma_fundamental_div_mod_converse,
};
use vstd::prelude::*;

verus! {

// --- Months ---
/// Each month begins where the one before it ends.
pub(super) proof fn month_step(m: int)
    requires 0 <= m,
    ensures
        month_day(m + 1) == month_day(m) + cal::month_len(m / 12 + 1, m % 12 + 1),
        28 <= month_day(m + 1) - month_day(m) <= 31,
{
    let y = m / 12 + 1;
    let k = m % 12 + 1;
    assert(cal::month_start(y, k + 1) == cal::month_start(y, k) + cal::month_len(y, k));
    if k == 12 {
        assert((m + 1) / 12 == y && (m + 1) % 12 == 0);
        calendar::months(y);
        calendar::year_step(y);
        assert(cal::month_start(y + 1, 1) == 0);
    } else {
        assert((m + 1) / 12 == m / 12 && (m + 1) % 12 == k);
    }
}

pub(super) proof fn months_rise(a: int, b: int)
    requires 0 <= a <= b,
    ensures month_day(a) <= month_day(b), a < b ==> month_day(a) < month_day(b),
    decreases b - a,
{
    if a < b {
        month_step(a);
        months_rise(a + 1, b);
    }
}

pub(super) proof fn month_ends()
    ensures month_day(0) == 0, month_day(MONTHS) == DAYS,
{
    assert(cal::month_start(1, 1) == 0);
    assert(cal::month_start(10000, 1) == 0);
}

pub(super) proof fn month_unique(m: int, day: int)
    requires in_month(m, day),
    ensures month_of(day) == m,
{
    let n = month_of(day);
    assert(in_month(n, day));
    if n < m {
        months_rise(n + 1, m);
    }
    if m < n {
        months_rise(m + 1, n);
    }
}

proof fn month_below(day: int, n: int)
    requires 0 <= n <= MONTHS, 0 <= day < month_day(n),
    ensures exists|m: int| m < n && in_month(m, day),
    decreases n,
{
    month_ends();
    if month_day(n - 1) <= day {
        assert(in_month(n - 1, day));
    } else {
        month_below(day, n - 1);
    }
}

pub(super) proof fn month_found(day: int)
    requires 0 <= day < DAYS,
    ensures in_month(month_of(day), day),
{
    month_ends();
    month_below(day, MONTHS);
}

pub(super) proof fn month_of_rises(a: int, b: int)
    requires 0 <= a <= b < DAYS,
    ensures month_of(a) <= month_of(b),
{
    month_found(a);
    month_found(b);
    if month_of(b) < month_of(a) {
        months_rise(month_of(b) + 1, month_of(a));
    }
}

// --- Order of periods ---
/// Index `i` is below index `j` by at least one stride.
proof fn apart(g: Grid, i: int, j: int)
    requires g.wf(), i < j,
    ensures
        g.origin(i) + g.stride <= g.origin(j),
        g.origin(i) + g.width <= g.origin(j),
{
    super::super::transition::spec_ordered(g.stride as int, i, j);
}

/// Every period of a yearly rule, and so every period, ends inside the era.
proof fn month_period_fits(g: Grid, i: int)
    requires g.wf(), g.months, 0 <= i, g.present(i),
    ensures 0 <= g.origin(i), g.origin(i) + g.width <= MONTHS,
{
    let w = g.width as int;
    let qb = g.base as int / w;
    let qs = g.stride as int / w;
    lemma_fundamental_div_mod(g.base as int, w);
    lemma_fundamental_div_mod(g.stride as int, w);
    let q = qb + i * qs;
    assert(g.origin(i) == w * q) by (nonlinear_arith)
        requires g.base == w * qb, g.stride == w * qs, q == qb + i * qs,
            g.origin(i) == g.base + i * g.stride;
    assert(0 <= i * g.stride) by (nonlinear_arith) requires 0 <= i, 0 <= g.stride;
    if w == 12 {
        assert(g.origin(i) == 12 * q);
    } else {
        assert(w == 1);
    }
}

/// A period that exists is not empty and lies inside the civil range.
pub(super) proof fn period_bounds(g: Grid, i: int)
    requires g.wf(), 0 <= i, g.present(i),
    ensures 0 <= g.start_of(i) < g.end_of(i) <= END,
{
    assert(0 <= i * g.stride) by (nonlinear_arith) requires 0 <= i, 0 <= g.stride;
    if g.months {
        month_period_fits(g, i);
        let x = g.origin(i);
        month_ends();
        months_rise(0, x);
        months_rise(x, x + g.width);
        months_rise(x + g.width, MONTHS);
    }
}

/// Periods are disjoint and in the order of their indexes.
pub(super) proof fn periods_ordered(g: Grid, i: int, j: int)
    requires g.wf(), 0 <= i < j, g.present(j),
    ensures g.present(i), g.end_of(i) <= g.start_of(j), g.start_of(i) < g.start_of(j),
{
    apart(g, i, j);
    assert(g.present(i));
    period_bounds(g, i);
    assert(0 <= i * g.stride) by (nonlinear_arith) requires 0 <= i, 0 <= g.stride;
    if g.months {
        months_rise(g.origin(i) + g.width, g.origin(j));
        months_rise(g.origin(i), g.origin(j));
    }
}

// --- Seek ---
/// `seek` rises with its argument.
pub(super) proof fn seek_rises(g: Grid, a: int, b: int)
    requires g.wf(), a <= b,
    ensures 0 <= g.seek_of(a) <= g.seek_of(b),
{
    if g.months {
        let s = if a < 0 { 0 } else if a > END - 1 { END - 1 } else { a };
        let t = if b < 0 { 0 } else if b > END - 1 { END - 1 } else { b };
        month_of_rises(s / DAY as int, t / DAY as int);
    }
    let x = g.key(a) - g.base;
    let y = g.key(b) - g.base;
    if 0 <= x {
        lemma_div_is_ordered(x, y, g.stride as int);
        vstd::arithmetic::div_mod::lemma_div_pos_is_pos(x, g.stride as int);
    } else if 0 <= y {
        vstd::arithmetic::div_mod::lemma_div_pos_is_pos(y, g.stride as int);
    }
}

/// Every period before `seek(lower)` is over by `lower`, and exists if
/// `lower` is inside the era.
pub(super) proof fn seek_skips(g: Grid, lower: int, i: int)
    requires g.wf(), 0 <= i < g.seek_of(lower),
    ensures g.end_of(i) <= lower, lower < END ==> g.present(i),
{
    let x = g.key(lower) - g.base;
    let d = g.stride as int;
    let r = g.seek_of(lower);
    assert(0 <= x);
    lemma_fundamental_div_mod(x, d);
    assert(r * d <= x) by (nonlinear_arith)
        requires x == d * (x / d) + x % d, 0 <= x % d, r == x / d;
    apart(g, i, r);
    assert(g.origin(r) <= g.key(lower));
    assert(0 <= i * g.stride) by (nonlinear_arith) requires 0 <= i, 0 <= g.stride;
    if g.months {
        // Below zero the month is 0, and then nothing is skipped.
        if lower < 0 {
            month_step(0);
            month_ends();
            month_unique(0, 0);
            assert(g.key(lower) == 0);
            assert(false);
        }
        let t = if lower > END - 1 { END - 1 } else { lower };
        month_found(t / DAY as int);
        assert(g.present(i));
        month_period_fits(g, i);
        let next = g.origin(i) + g.width;
        months_rise(next, g.key(lower));
        assert(month_day(next) <= t / DAY as int);
        assert(month_day(next) * 86400 <= t);
    }
}

/// The period after `seek(lower)` begins after `lower`.
pub(super) proof fn seek_reaches(g: Grid, lower: int)
    requires g.wf(), g.present(g.seek_of(lower) + 1),
    ensures lower < g.start_of(g.seek_of(lower) + 1),
{
    let x = g.key(lower) - g.base;
    let d = g.stride as int;
    let r = g.seek_of(lower);
    if 0 <= x {
        lemma_fundamental_div_mod(x, d);
        assert(x < (r + 1) * d) by (nonlinear_arith)
            requires x == d * (x / d) + x % d, x % d < d, r == x / d;
    } else {
        assert((r + 1) * d == d) by (nonlinear_arith) requires r == 0;
    }
    assert(g.key(lower) < g.origin(r + 1));
    if g.months {
        let t = if lower < 0 { 0 } else if lower > END - 1 { END - 1 } else { lower };
        month_found(t / DAY as int);
        month_ends();
        months_rise(g.key(lower) + 1, g.origin(r + 1));
        if lower > END - 1 {
            // The last month is the key, so no later period exists.
            month_step(MONTHS - 1);
            month_unique(MONTHS - 1, DAYS - 1);
        }
    }
}

// --- Dense shortcut ---
/// The rank is the first index at or after `lo`, and its tick is within a
/// stride of `lo`.
pub(super) proof fn rank_fits(g: Grid, seed: int, lo: int, offset: int)
    requires 0 < g.stride <= DAY, seed <= lo - DAY, -DAY <= offset <= DAY,
    ensures ({
        let rank = g.rank_of(seed, lo, offset);
        &&& 0 <= rank
        &&& lo <= g.tick_of(seed, rank, offset) < lo + g.stride
        &&& forall|i: int| 0 <= i < rank ==> #[trigger] g.tick_of(seed, i, offset) < lo
    }),
{
    let d = g.stride as int;
    let rank = g.rank_of(seed, lo, offset);
    super::super::transition::spec_rises(seed, lo + offset, lo + offset, d);
    dense_least(g, seed, lo, offset, rank);
    if 0 < rank {
        dense_least(g, seed, lo, offset, rank - 1);
        assert((rank - 1) * d == rank * d - d) by (nonlinear_arith);
    } else {
        assert(rank * d == 0) by (nonlinear_arith) requires rank == 0;
    }
    assert forall|i: int| 0 <= i < rank implies #[trigger] g.tick_of(seed, i, offset) < lo by {
        dense_least(g, seed, lo, offset, i);
    }
}

/// The hit is the least tick at or after `lo`.
pub(super) proof fn dense_least(g: Grid, seed: int, lo: int, offset: int, i: int)
    requires 0 < g.stride, 0 <= i,
    ensures
        g.tick_of(seed, i, offset) >= lo <==> i >= g.rank_of(seed, lo, offset),
{
    super::super::transition::spec_below(seed, lo + offset, g.stride as int, i);
}

/// The rank rises with `lo`, so COUNT cuts off a suffix of the cursors.
pub(super) proof fn rank_rises(g: Grid, seed: int, a: int, b: int, offset: int)
    requires 0 < g.stride, a <= b,
    ensures 0 <= g.rank_of(seed, a, offset) <= g.rank_of(seed, b, offset),
{
    super::super::transition::spec_rises(seed, a + offset, b + offset, g.stride as int);
}

// --- Product ---
/// Quotient and remainder order pairs as their dividend does.
proof fn digits(i: int, j: int, n: int)
    requires 0 <= i < j, 0 < n,
    ensures
        0 <= i / n <= j / n,
        0 <= i % n < n,
        0 <= j % n < n,
        i / n == j / n ==> i % n < j % n,
{
    lemma_div_is_ordered(i, j, n);
    vstd::arithmetic::div_mod::lemma_div_pos_is_pos(i, n);
    lemma_fundamental_div_mod(i, n);
    lemma_fundamental_div_mod(j, n);
}

proof fn quotient_below(i: int, k: int, n: int)
    requires 0 <= i < k * n, 0 < n,
    ensures 0 <= i / n < k,
{
    vstd::arithmetic::div_mod::lemma_div_pos_is_pos(i, n);
    lemma_fundamental_div_mod(i, n);
    let q = i / n;
    assert(q < k) by (nonlinear_arith)
        requires n * q <= i, i < k * n, 0 < n;
}

/// The four field indexes of a slot are in range.
pub(super) proof fn slot_digits(p: &Product<'_>, i: int)
    requires p.wf(), 0 <= i < p.raw(),
    ensures ({
        let q = i / p.seconds.count();
        let r = q / p.minutes.count();
        &&& 0 <= r / p.hours.count() < p.days@.len()
        &&& 0 <= r % p.hours.count() < p.hours.count()
        &&& 0 <= q % p.minutes.count() < p.minutes.count()
        &&& 0 <= i % p.seconds.count() < p.seconds.count()
    }),
{
    let d = p.days@.len() as int;
    let h = p.hours.count();
    let m = p.minutes.count();
    let s = p.seconds.count();
    quotient_below(i, d * h * m, s);
    quotient_below(i / s, d * h, m);
    quotient_below(i / s / m, d, h);
}

/// A decoded slot is a label of the selected product, inside the civil range.
pub(super) proof fn decode_selects(p: &Product<'_>, i: int)
    requires p.wf(), 0 <= i < p.raw(),
    ensures
        0 <= p.decode(i) < END,
        exists|a: int, b: int, c: int, e: int|
            0 <= a < p.days@.len() && 0 <= b < p.hours.count() && 0 <= c < p.minutes.count()
                && 0 <= e < p.seconds.count() && p.decode(i) == #[trigger] p.label_of(a, b, c, e),
{
    slot_digits(p, i);
    let q = i / p.seconds.count();
    let r = q / p.minutes.count();
    let a = r / p.hours.count();
    let b = r % p.hours.count();
    let c = q % p.minutes.count();
    let e = i % p.seconds.count();
    assert(p.decode(i) == p.label_of(a, b, c, e));
    assert(0 <= p.days@[a] < DAYS);
    assert(0 <= p.hours.value(b) < 24);
    assert(0 <= p.minutes.value(c) < 60);
    assert(0 <= p.seconds.value(e) < 60);
}

/// Later slots decode to later labels, so decoding is injective.
pub(super) proof fn decode_rises(p: &Product<'_>, i: int, j: int)
    requires p.wf(), 0 <= i < j < p.raw(),
    ensures p.decode(i) < p.decode(j),
{
    slot_digits(p, i);
    slot_digits(p, j);
    let h = p.hours.count();
    let m = p.minutes.count();
    let s = p.seconds.count();
    digits(i, j, s);
    let (qi, qj) = (i / s, j / s);
    if qi < qj {
        digits(qi, qj, m);
        let (ri, rj) = (qi / m, qj / m);
        if ri < rj {
            digits(ri, rj, h);
        }
    }
    let (ai, bi, ci, ei) = (qi / m / h, qi / m % h, qi % m, i % s);
    let (aj, bj, cj, ej) = (qj / m / h, qj / m % h, qj % m, j % s);
    assert(0 <= p.hours.value(bi) < 24 && 0 <= p.hours.value(bj) < 24);
    assert(0 <= p.minutes.value(ci) < 60 && 0 <= p.minutes.value(cj) < 60);
    assert(0 <= p.seconds.value(ei) < 60 && 0 <= p.seconds.value(ej) < 60);
    if ai < aj {
        assert(p.days@[ai] < p.days@[aj]);
    } else if bi < bj {
        assert(p.hours.value(bi) < p.hours.value(bj));
    } else if ci < cj {
        assert(p.minutes.value(ci) < p.minutes.value(cj));
    } else {
        assert(p.seconds.value(ei) < p.seconds.value(ej));
    }
}

/// Every label of the selected product is the decoding of a slot, so
/// decoding covers the product.
pub(super) proof fn decode_covers(p: &Product<'_>, a: int, b: int, c: int, e: int)
    requires
        p.wf(),
        0 <= a < p.days@.len(), 0 <= b < p.hours.count(),
        0 <= c < p.minutes.count(), 0 <= e < p.seconds.count(),
    ensures
        0 <= p.encode(a, b, c, e) < p.raw(),
        p.decode(p.encode(a, b, c, e)) == p.label_of(a, b, c, e),
{
    let d = p.days@.len() as int;
    let h = p.hours.count();
    let m = p.minutes.count();
    let s = p.seconds.count();
    let r = a * h + b;
    let q = r * m + c;
    let i = q * s + e;
    assert(0 <= r < d * h) by (nonlinear_arith)
        requires r == a * h + b, 0 <= a < d, 0 <= b < h;
    assert(0 <= q < d * h * m) by (nonlinear_arith)
        requires q == r * m + c, 0 <= r < d * h, 0 <= c < m;
    assert(0 <= i < d * h * m * s) by (nonlinear_arith)
        requires i == q * s + e, 0 <= q < d * h * m, 0 <= e < s;
    lemma_fundamental_div_mod_converse(i, s, q, e);
    lemma_fundamental_div_mod_converse(q, m, r, c);
    lemma_fundamental_div_mod_converse(r, h, a, b);
}

/// The items of a product, BYSETPOS applied, strictly increase.
pub(super) proof fn items_rise(p: &Product<'_>, i: int, j: int)
    requires p.wf(), 0 <= i < j < p.size,
    ensures p.decode(p.slot(i)) < p.decode(p.slot(j)),
{
    if p.positions@.len() > 0 {
        assert(p.positions@[i] < p.positions@[j]);
        assert(0 <= p.positions@[i] && p.positions@[j] < p.raw());
    }
    decode_rises(p, p.slot(i), p.slot(j));
}

} // verus!
