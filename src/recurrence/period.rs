//! Full local periods precede clipping by DTSTART, query bounds and UNTIL.
//! Index the ordered product instead of allocating one entry per second.
use super::{
    calendar::{date, days_before_month, jan, Date, DAY, END},
    rule::Freq::*,
    RRule,
};
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
#[allow(unused_imports)]
use vstd::prelude::*;
// Ghost code for Verus, as in `transition.rs`.
#[cfg(verus_keep_ghost)]
#[path = "../../formal/verus/period_proof.rs"]
mod proof;
#[cfg(verus_keep_ghost)]
#[path = "../../formal/verus/period_spec.rs"]
mod spec;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub(super) struct Period {
    pub start: i64,
    end: i64,
}

// A fixed-size period counts seconds. Monthly and yearly rules count months.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(super) struct Grid {
    base: i64,
    stride: i64,
    width: i64,
    months: bool,
}
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires 0 <= day < spec::DAYS,
    ensures
        r == spec::month_of(day as int),
        spec::in_month(r as int, day as int),
))]
fn month(day: i64) -> i64 {
    let d = date(day);
    #[cfg(verus_keep_ghost)]
    proof! {
        let m = (d.y - 1) * 12 + d.m - 1;
        assert(m / 12 + 1 == d.y && m % 12 + 1 == d.m);
        proof::month_step(m);
        proof::month_unique(m, day as int);
    }
    i64::from((d.y - 1) * 12 + i32::from(d.m) - 1)
}
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires 0 <= m <= spec::MONTHS + 12,
    ensures r == spec::month_day(m as int) * DAY,
))]
fn month_start(m: i64) -> i64 {
    let y = (m / 12 + 1) as i32;
    (jan(y) + days_before_month(y, (m % 12 + 1) as u8)) * DAY
}

// Rank of the first fixed-grid occurrence at or after the query lower bound.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires
        0 < stride,
        lower > seed ==> lower - seed + stride <= i64::MAX,
    ensures
        r == super::transition::spec_index(seed as int, lower as int, stride as int),
))]
pub(super) fn first_index(seed: i64, lower: i64, stride: i64) -> i64 {
    #[cfg(verus_keep_ghost)]
    proof! {
        reveal(super::transition::spec_index);
    }
    if lower <= seed {
        return 0;
    }
    (lower - seed + stride - 1) / stride
}

impl Grid {
    pub fn new(rule: &RRule, seed: i64) -> Self {
        let (base, width, months) = match rule.freq {
            Yearly => (month(seed / DAY) / 12 * 12, 12, true),
            Monthly => (month(seed / DAY), 1, true),
            Weekly => (rule.week(seed / DAY) * DAY, 7 * DAY, false),
            freq => {
                let size = match freq {
                    Secondly => 1,
                    Minutely => 60,
                    Hourly => 3600,
                    _ => DAY,
                };
                (seed / size * size, size, false)
            }
        };
        Self {
            base,
            width,
            months,
            stride: width * i64::from(rule.interval),
        }
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires
            self.wf(),
            self.seekable(lower as int),
        ensures
            r == self.seek_of(lower as int),
            0 <= r,
            forall|i: int| 0 <= i < r ==> #[trigger] self.end_of(i) <= lower,
            lower < spec::era_end() ==> forall|i: int| 0 <= i < r ==> #[trigger] self.present(i),
            self.present(r + 1) ==> lower < self.start_of(r + 1),
    ))]
    pub fn seek(&self, lower: i64) -> i64 {
        #[cfg(verus_keep_ghost)]
        proof! {
            proof::seek_rises(*self, lower as int, lower as int);
            assert forall|i: int| 0 <= i < self.seek_of(lower as int) implies
                #[trigger] self.end_of(i) <= lower by
            {
                proof::seek_skips(*self, lower as int, i);
            }
            assert forall|i: int| 0 <= i < self.seek_of(lower as int) && lower < spec::era_end() implies
                #[trigger] self.present(i) by
            {
                proof::seek_skips(*self, lower as int, i);
            }
            if self.present(self.seek_of(lower as int) + 1) {
                proof::seek_reaches(*self, lower as int);
            }
        }
        let x = if self.months {
            month(lower.clamp(0, END - 1) / DAY)
        } else {
            lower
        };
        (x - self.base).max(0) / self.stride
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires
            self.wf(),
            0 <= index,
            index * self.step() <= i64::MAX - spec::era_end(),
        ensures
            r is Some <==> self.present(index as int),
            r matches Some(p) ==> self.is_period(index as int, p),
    ))]
    pub fn period(&self, index: i64) -> Option<Period> {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(0 <= index * self.stride) by (nonlinear_arith)
                requires 0 <= index, 0 <= self.stride;
            if self.present(index as int) {
                proof::period_bounds(*self, index as int);
            }
        }
        let x = self.base + index * self.stride;
        if self.months {
            (x < 9999 * 12).then(
                #[cfg_attr(verus_keep_ghost, verus_spec(r: Period =>
                    requires
                        self.wf(),
                        self.monthly(),
                        x == self.origin(index as int),
                        0 <= x < spec::MONTHS,
                    ensures
                        r.start == self.start_of(index as int),
                        r.end == self.end_of(index as int),
                ))]
                || Period {
                    start: month_start(x),
                    end: month_start(x + self.width),
                },
            )
        } else {
            (x < END).then(
                #[cfg_attr(verus_keep_ghost, verus_spec(r: Period =>
                    requires
                        self.wf(),
                        !self.monthly(),
                        x == self.origin(index as int),
                        x < spec::era_end(),
                    ensures
                        r.start == self.start_of(index as int),
                        r.end == self.end_of(index as int),
                ))]
                || Period {
                    start: x.max(0),
                    end: (x + self.width).min(END),
                },
            )
        }
    }
    pub fn first_grid_hit(&self, seed: i64, lower: i64) -> i64 {
        first_index(seed, lower, self.stride)
    }
    pub fn fixed(&self) -> bool {
        !self.months
    }
    /// Whether periods start less than a day apart.
    #[cfg(feature = "iana")]
    pub fn sub_daily(&self) -> bool {
        !self.months && self.stride < DAY
    }
    /// The least number of fixed periods, but at least one, that take up
    /// `seconds`.
    #[cfg(feature = "iana")]
    pub fn spanning(&self, seconds: i64) -> i64 {
        ((seconds + self.stride - 1) / self.stride).max(1)
    }
    #[cfg(feature = "iana")]
    pub fn lattice(&self, seed: i64) -> Option<super::transition::Lattice> {
        (!self.months).then_some(super::transition::Lattice {
            base: self.base,
            seed,
            stride: self.stride,
        })
    }

    // With no selectors the seed's position in the aligned period
    // repeats, including in weeks whose unclipped origin is negative.
    pub fn plain_tick(&self, seed: i64, index: i64) -> Option<i64> {
        super::query::effort::spend();
        let tick = seed + index * self.stride;
        (tick < END).then_some(tick)
    }
    #[cfg(any(feature = "iana", verus_keep_ghost))]
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires
            self.steps(),
            spec::dense_domain(seed as int, lo as int, offset as int),
        ensures
            r is Some <==> seed >= spec::day_length() && self.dense(seed as int, lo as int),
            r matches Some(hit) ==> ({
                let rank = self.rank_of(seed as int, lo as int, offset as int);
                let tick = self.tick_of(seed as int, rank, offset as int);
                &&& hit == (if rank < limit { Some(tick as i64) } else { None })
                &&& lo <= tick < lo + self.step()
            }),
    ))]
    pub fn counted_next(&self, seed: i64, lo: i64, offset: i64, limit: i64) -> Option<Option<i64>> {
        // Every prefix label must be resolvable and spend exactly one slot.
        // Keep all its possible images inside the supported instant domain.
        if seed < DAY {
            return None;
        }
        let (rank, hit) = self.dense_hit(seed, lo, offset)?;
        Some(if rank < limit { Some(hit) } else { None })
    }
    #[cfg(feature = "iana")]
    pub fn dense_next(&self, seed: i64, lo: i64, offset: i64) -> Option<i64> {
        self.dense_hit(seed, lo, offset).map(|(_, hit)| hit)
    }
    #[cfg(any(feature = "iana", verus_keep_ghost))]
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires
            self.steps(),
            0 <= seed,
            spec::dense_domain(seed as int, lo as int, offset as int),
        ensures
            r is Some <==> self.dense(seed as int, lo as int),
            r matches Some((rank, hit)) ==> {
                &&& rank == self.rank_of(seed as int, lo as int, offset as int)
                &&& 0 <= rank
                &&& hit == self.tick_of(seed as int, rank as int, offset as int)
                &&& lo <= hit < lo + self.step()
                &&& forall|i: int| 0 <= i < rank ==>
                    #[trigger] self.tick_of(seed as int, i, offset as int) < lo
            },
    ))]
    fn dense_hit(&self, seed: i64, lo: i64, offset: i64) -> Option<(i64, i64)> {
        if self.months || self.stride > DAY || seed > lo - DAY {
            return None;
        }
        let rank = first_index(seed, lo + offset, self.stride);
        #[cfg(verus_keep_ghost)]
        proof! {
            proof::rank_fits(*self, seed as int, lo as int, offset as int);
        }
        Some((rank, seed + rank * self.stride - offset))
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
enum Field<'a> {
    One(u8),
    Many(&'a [u8]),
}
impl<'a> Field<'a> {
    fn select(values: &'a [u8], default: u8, current: u8, expand: bool) -> Option<Self> {
        if expand {
            Some(if values.is_empty() {
                Self::One(default)
            } else {
                Self::Many(values)
            })
        } else {
            (values.is_empty() || values.contains(&current)).then_some(Self::One(current))
        }
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures r == self.count(),
    ))]
    fn len(self) -> usize {
        match self {
            Self::One(_) => 1,
            Self::Many(v) => v.len(),
        }
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires 0 < self.count(),
        ensures
            r == self.value(*old(index) as int % self.count()),
            *final(index) == *old(index) as int / self.count(),
    ))]
    fn take(self, index: &mut usize) -> i64 {
        let n = *index % self.len();
        *index /= self.len();
        i64::from(match self {
            Self::One(x) => x,
            Self::Many(v) => v[n],
        })
    }
}

// BYSETPOS counts from either end of the complete period. The product
// contains at most 366 * 24 * 60 * 60 slots, so both ends fit in i64.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires size <= i64::MAX,
    ensures
        r is Some <==> spec::rank_in(size as int, position as int) is Some,
        r matches Some(k) ==> k < size
            && spec::rank_in(size as int, position as int) == Some(k as int),
))]
fn position_rank(size: usize, position: i16) -> Option<usize> {
    let n = size as i64;
    let p = position as i64;
    let i = if p > 0 { p - 1 } else { n + p };
    if 0 <= i && i < n {
        Some(i as usize)
    } else {
        None
    }
}

fn collect_positions(size: usize, requested: &[i16]) -> (Vec<usize>, usize) {
    // Only omission falls back to the whole period. An explicit selector
    // whose ranks are all out of range has iteration length zero.
    if requested.is_empty() {
        return (Vec::new(), size);
    }
    let mut ranks: Vec<_> = requested
        .iter()
        .filter_map(|&p| position_rank(size, p))
        .collect();
    ranks.sort_unstable();
    ranks.dedup();
    let count = ranks.len();
    (ranks, count)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(super) struct Product<'a> {
    days: Vec<i64>,
    hours: Field<'a>,
    minutes: Field<'a>,
    seconds: Field<'a>,
    positions: Vec<usize>,
    size: usize,
}
impl Product<'_> {
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires self.wf(), i < self.raw(),
        ensures
            r == self.decode(i as int),
            0 <= r < spec::era_end(),
    ))]
    fn at(&self, mut i: usize) -> i64 {
        #[cfg(verus_keep_ghost)]
        proof! {
            proof::slot_digits(self, i as int);
            proof::decode_selects(self, i as int);
        }
        let s = self.seconds.take(&mut i);
        let m = self.minutes.take(&mut i);
        let h = self.hours.take(&mut i);
        self.days[i] * DAY + h * 3600 + m * 60 + s
    }
    pub fn len(&self) -> usize {
        self.size
    }
    /// The item that `iter` yields at `i`, which must be less than the length.
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        requires self.wf(), i < self.items(),
        ensures
            r == self.decode(self.slot(i as int)),
            0 <= r < spec::era_end(),
    ))]
    pub fn label(&self, i: usize) -> i64 {
        self.at(self.positions.get(i).copied().unwrap_or(i))
    }
    pub fn iter(&self) -> impl Iterator<Item = i64> + '_ {
        (0..self.size).map(|i| self.at(self.positions.get(i).copied().unwrap_or(i)))
    }
    // Binary search avoids enumerating an entire year's seconds at parse time.
    pub fn contains(&self, t: i64) -> bool {
        if !self.positions.is_empty() {
            return self.iter().any(|v| v == t);
        }
        let (mut lo, mut hi) = (0, self.size);
        while lo < hi {
            let mid = (lo + hi) / 2;
            match self.at(mid).cmp(&t) {
                core::cmp::Ordering::Less => lo = mid + 1,
                core::cmp::Ordering::Greater => hi = mid,
                core::cmp::Ordering::Equal => return true,
            }
        }
        false
    }
}
impl RRule {
    pub(super) fn synchronized(&self, seed: i64) -> bool {
        let first = Grid::new(self, seed).period(0).unwrap();
        self.product(seed, date(seed / DAY), first)
            .is_some_and(|p| p.contains(seed))
    }
    pub(super) fn product(&self, seed: i64, anchor: Date, p: Period) -> Option<Product<'_>> {
        self.product_of(seed, p, || self.dates(anchor, p))
    }
    /// The days that the date parts select, by a test of each.
    #[inline]
    pub(super) fn dates(&self, anchor: Date, p: Period) -> Vec<i64> {
        (p.start / DAY..=(p.end - 1) / DAY)
            .filter(|&d| self.selects(anchor, date(d)))
            .collect()
    }
    /// The product of the period with its days, which are asked for only if the
    /// clock parts select something.
    #[inline]
    pub(super) fn product_of(
        &self,
        seed: i64,
        p: Period,
        days: impl FnOnce() -> Vec<i64>,
    ) -> Option<Product<'_>> {
        super::query::effort::spend();
        let part = |unit, radix| ((seed / unit) % radix) as u8;
        let now = |unit, radix| ((p.start / unit) % radix) as u8;
        let hours = Field::select(
            &self.hours,
            part(3600, 24),
            now(3600, 24),
            !matches!(self.freq, Secondly | Minutely | Hourly),
        )?;
        let minutes = Field::select(
            &self.minutes,
            part(60, 60),
            now(60, 60),
            !matches!(self.freq, Secondly | Minutely),
        )?;
        let seconds = Field::select(
            &self.seconds,
            part(1, 60),
            now(1, 60),
            self.freq != Secondly,
        )?;
        let days = days();
        let size = days.len() * hours.len() * minutes.len() * seconds.len();
        if size == 0 {
            return None;
        }
        let (positions, size) = collect_positions(size, &self.positions);
        Some(Product {
            days,
            hours,
            minutes,
            seconds,
            positions,
            size,
        })
    }
}

#[test]
#[ignore = "exhaustive product digit scan, run in release mode"]
fn every_product_rank_and_width() {
    let values: [u8; 60] = core::array::from_fn(|i| (59 - i) as u8);
    for n in 1..=60 {
        let field = Field::Many(&values[..n]);
        let mut rank = 0;
        for group in 0.. {
            for &value in &values[..n] {
                let mut remaining = rank;
                assert_eq!(field.take(&mut remaining), i64::from(value));
                assert_eq!(remaining, group);
                rank += 1;
                if rank == 31_622_400 {
                    break;
                }
            }
            if rank == 31_622_400 {
                break;
            }
        }
    }
}

#[test]
fn signed_position_aliases() {
    for size in 0..=366 {
        for i in 0..size {
            assert_eq!(position_rank(size, i as i16 + 1), Some(i));
            assert_eq!(position_rank(size, i as i16 - size as i16), Some(i));
        }
        if size < 366 {
            assert_eq!(position_rank(size, size as i16 + 1), None);
            assert_eq!(position_rank(size, -(size as i16) - 1), None);
        }
    }
}

#[test]
fn position_collection_boundaries() {
    assert_eq!(collect_positions(31_622_400, &[]), (Vec::new(), 31_622_400));
    assert_eq!(collect_positions(3, &[-366, 4]), (Vec::new(), 0));
    let all: Vec<i16> = (-366..=-1).chain(1..=366).collect();
    // At size 732 the two ends meet. Smaller products have aliases,
    // larger ones have a gap between the two groups of selected ranks.
    for n in 1..=733 {
        let expected: Vec<_> = (0..n).filter(|&i| i < 366 || n - i <= 366).collect();
        let (ranks, count) = collect_positions(n, &all);
        assert_eq!(count, expected.len());
        assert_eq!(ranks, expected);
    }
    let (ranks, count) = collect_positions(31_622_400, &all);
    let expected: Vec<_> = (0..366).chain(31_622_034..31_622_400).collect();
    assert_eq!(count, 732);
    assert_eq!(ranks, expected);
}

#[test]
fn fixed_seek_period_edges() {
    for width in [1, 60, 3600, DAY, 7 * DAY] {
        for interval in [1, 2, 7, 365, 65536, 2147483647] {
            let stride = width * interval;
            for base in [-6 * DAY, 0, 1, END / 2, END - 1] {
                let grid = Grid {
                    base,
                    width,
                    stride,
                    months: false,
                };
                for edge in [-DAY, 0, base, base + stride, END - 1, END + DAY] {
                    for lower in [edge - 1, edge, edge + 1] {
                        let i = grid.seek(lower);
                        let start = i128::from(base) + i128::from(i) * i128::from(stride);
                        let key = i128::from(lower);
                        assert!(i >= 0 && (i == 0 || start <= key));
                        assert!(start + i128::from(stride) > key);
                        if i > 0 {
                            if let Some(previous) = grid.period(i - 1) {
                                assert!(previous.end <= lower);
                            }
                        }
                        if grid.period(i).is_some() {
                            let _ = grid.period(i + 1);
                        }
                    }
                }
            }
        }
    }
}

#[test]
fn no_period_begins_at_the_end_of_the_era() {
    for (base, width, months) in [(9999 * 12 - 1, 1, true), (END - 1, 1, false)] {
        let grid = Grid {
            base,
            width,
            stride: width,
            months,
        };
        assert!(grid.period(0).is_some());
        assert!(grid.period(1).is_none());
    }
}

#[test]
fn clock_width_rollovers() {
    // Check all clock shapes with real fields. The first tick on the
    // second selected day must follow the last tick on the first day.
    let values: [u8; 60] = core::array::from_fn(|i| i as u8);
    let axis = |n: usize| {
        if n == 1 {
            Field::One(0)
        } else {
            Field::Many(&values[..n])
        }
    };
    for h in 1..=24 {
        for m in 1..=60 {
            for s in 1..=60 {
                let width = h * m * s;
                let product = Product {
                    days: Vec::from([0, 365]),
                    hours: axis(h),
                    minutes: axis(m),
                    seconds: axis(s),
                    positions: Vec::new(),
                    size: width * 2,
                };
                let last = ((h - 1) * 3600 + (m - 1) * 60 + s - 1) as i64;
                assert_eq!(product.at(width - 1), last);
                assert_eq!(product.at(width), 365 * DAY);
                assert_eq!(product.at(2 * width - 1), 365 * DAY + last);
                if m > 1 {
                    assert_eq!(product.at(s), 60);
                }
                if h > 1 {
                    assert_eq!(product.at(m * s), 3600);
                }
            }
        }
    }
}

#[test]
fn mixed_clock_order() {
    // A singleton slice and an inherited value have the same semantics.
    // Enumerate sparse fields independently, including the last civil tick.
    let axis = |values: &'static [u8], mode| match mode {
        0 => Field::One(values[0]),
        1 => Field::Many(&values[..1]),
        _ => Field::Many(values),
    };
    let hours = &[2, 13, 23];
    let minutes = &[7, 59];
    let seconds = &[1, 11, 40, 59];
    for h in 0..3 {
        for m in 0..3 {
            for s in 0..3 {
                let mut expected = Vec::new();
                let days = Vec::from([3_651_694, 3_651_753, 3_652_058]);
                for &day in &days {
                    for &hour in hours.iter().take(if h == 2 { hours.len() } else { 1 }) {
                        for &minute in minutes.iter().take(if m == 2 { minutes.len() } else { 1 }) {
                            for &second in
                                seconds.iter().take(if s == 2 { seconds.len() } else { 1 })
                            {
                                expected.push(
                                    ((day * 24 + i64::from(hour)) * 60 + i64::from(minute)) * 60
                                        + i64::from(second),
                                );
                            }
                        }
                    }
                }
                let product = Product {
                    days,
                    hours: axis(hours, h),
                    minutes: axis(minutes, m),
                    seconds: axis(seconds, s),
                    positions: Vec::new(),
                    size: expected.len(),
                };
                assert!(product.iter().eq(expected.iter().copied()));
                for tick in expected {
                    assert!(product.contains(tick));
                    assert!(!product.contains(tick - 1));
                }
            }
        }
    }
}

#[test]
fn labels_by_index_agree_with_iteration() {
    let seed = 60 * DAY;
    for (positions, expected) in [("", 8), (";BYSETPOS=1,3,-2,-1", 4), (";BYSETPOS=-1", 1)] {
        let text =
            alloc::format!("FREQ=MONTHLY;BYMONTHDAY=1,-1;BYHOUR=9,17;BYSECOND=0,30{positions}");
        let rule = RRule::parse(&text).unwrap();
        let period = Grid::new(&rule, seed).period(1).unwrap();
        let product = rule.product(seed, date(seed / DAY), period).unwrap();
        let labels: Vec<_> = (0..product.len()).map(|i| product.label(i)).collect();
        assert!(product.iter().eq(labels.iter().copied()));
        assert_eq!(labels.len(), expected);
        assert!(labels.windows(2).all(|w| w[0] < w[1]));
    }
}

#[test]
fn positioned_iteration_at_capacity() {
    let clock: [u8; 60] = core::array::from_fn(|i| i as u8);
    let all: Vec<i16> = (-366..=-1).chain(1..=366).collect();
    let (positions, size) = collect_positions(31_622_400, &all);
    let product = Product {
        days: (0..366).collect(),
        hours: Field::Many(&clock[..24]),
        minutes: Field::Many(&clock),
        seconds: Field::Many(&clock),
        positions,
        size,
    };
    let expected = (0..366).chain(31_622_034..31_622_400);
    assert!(product.iter().eq(expected.clone()));
    for (i, tick) in expected.enumerate() {
        assert_eq!(product.iter().nth(i), Some(tick));
    }
    assert_eq!(product.iter().nth(732), None);
    assert!(!product.contains(366));
    assert!(product.contains(31_622_399));
}

#[test]
fn first_period_membership_across_signed_boundaries() {
    // Enumerate independently of the product decoder. Each date contributes
    // three slots, so the two groups of 366 meet at exactly 244 days.
    let all: Vec<i16> = (-366..=-1).chain(1..=366).collect();
    for days in [1, 121, 122, 123, 243, 244, 245, 366] {
        let slots: Vec<i64> = (0..days)
            .flat_map(|d| [2, 17, 59].map(|s| d * DAY + s))
            .collect();
        for ps in [&[][..], &[-366, 366], &[1, -1, 2, -2], &all] {
            let (positions, size) = collect_positions(slots.len(), ps);
            let product = Product {
                days: (0..days).collect(),
                hours: Field::One(0),
                minutes: Field::One(0),
                seconds: Field::Many(&[2, 17, 59]),
                positions,
                size,
            };
            for (i, &seed) in slots.iter().enumerate() {
                let expected = ps.is_empty()
                    || ps.contains(&(i as i16 + 1))
                    || ps.contains(&(i as i16 - slots.len() as i16));
                assert_eq!(product.contains(seed), expected, "{days} days, {i}, {ps:?}");
                assert!(!product.contains(seed + 1));
            }
        }
    }
}

#[test]
fn product_presence_at_civil_limits() {
    for seed in [0, END - 1] {
        let anchor = date(seed / DAY);
        let second = seed % 60;
        for freq in [
            "SECONDLY", "MINUTELY", "HOURLY", "DAILY", "WEEKLY", "MONTHLY", "YEARLY",
        ] {
            for position in [1, 2] {
                let source = alloc::format!("FREQ={freq};BYSECOND={second};BYSETPOS={position}");
                let rule = RRule::parse(&source).unwrap();
                let first = Grid::new(&rule, seed).period(0).unwrap();
                let product = rule.product(seed, anchor, first).unwrap();
                assert_eq!(product.size, usize::from(position == 1));
                assert_eq!(rule.synchronized(seed), position == 1);
            }
        }
        for (freq, field, value) in [
            ("SECONDLY", "BYSECOND", second),
            ("MINUTELY", "BYMINUTE", seed / 60 % 60),
            ("HOURLY", "BYHOUR", seed / 3600 % 24),
            ("DAILY", "BYMONTH", i64::from(anchor.m)),
        ] {
            let other = if value == 1 { 2 } else { 1 };
            let source = alloc::format!("FREQ={freq};{field}={other};BYSETPOS=1");
            let rule = RRule::parse(&source).unwrap();
            let first = Grid::new(&rule, seed).period(0).unwrap();
            assert!(rule.product(seed, anchor, first).is_none());
            assert!(!rule.synchronized(seed));
        }
    }
}

#[test]
fn annual_product_size_over_gregorian_cycle() {
    use alloc::string::ToString;
    let axis = |n| {
        (0..n)
            .rev()
            .map(|v: i32| v.to_string())
            .collect::<Vec<_>>()
            .join(",")
    };
    let source = alloc::format!(
        "FREQ=YEARLY;BYDAY=MO,TU,WE,TH,FR,SA,SU;BYHOUR={};BYMINUTE={};BYSECOND={}",
        axis(24),
        axis(60),
        axis(60)
    );
    let full = RRule::parse(&source).unwrap();
    let ends = RRule::parse(&alloc::format!("{source};BYSETPOS=-1,1,-366,366")).unwrap();
    let mut start = 0;
    for year in 1..=400 {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let width = if leap { 31_622_400 } else { 31_536_000 };
        let end = start + width;
        let anchor = date(start / DAY);
        let period = Grid::new(&full, start).period(0).unwrap();
        let product = full.product(start, anchor, period).unwrap();
        assert_eq!(product.size, width as usize);
        let selected = ends.product(start, anchor, period).unwrap();
        assert!(selected.iter().eq([start, start + 365, end - 366, end - 1]));
        start = end;
    }
}

#[test]
fn calendar_month_partition() {
    // Independent running day count. Do not use date(), month_start()
    // or days_in_month() to construct the expected intervals.
    let mut day = 0i64;
    for year in 1..=9999 {
        let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
        let feb = if leap { 29 } else { 28 };
        for (index, len) in [31, feb, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31]
            .into_iter()
            .enumerate()
        {
            let key = (year - 1) * 12 + index as i64;
            assert_eq!(month_start(key), day * 86400);
            for _ in 0..len {
                assert_eq!(month(day), key, "civil day {day}");
                day += 1;
            }
        }
    }
    assert_eq!(day, 3652059);
    assert_eq!(month_start(119988), day * 86400);
}

#[cfg(all(test, feature = "iana"))]
#[test]
fn dense_grid_matches_a_scan_of_the_offset_envelope() {
    let rule = RRule::parse("FREQ=MINUTELY;INTERVAL=17").unwrap();
    let seed = 17;
    let grid = Grid::new(&rule, seed);
    for offset in [-18000, 20700, 39600] {
        for delta in 0..1020 {
            let lo = 10 * DAY + delta;
            let hit = grid.dense_next(seed, lo, offset).unwrap();
            let mut expected = None;
            let mut i = grid.seek(lo - DAY);
            loop {
                let period = grid.period(i).unwrap();
                let upper = expected.unwrap_or(END);
                if period.start - DAY >= upper {
                    break;
                }
                let tick = grid.plain_tick(seed, i).unwrap();
                if tick - DAY >= upper {
                    break;
                }
                if tick - offset >= lo && expected.is_none() {
                    expected = Some(tick - offset);
                }
                i += 1;
            }
            assert_eq!(Some(hit), expected);
        }
    }
}

#[cfg(all(test, feature = "iana"))]
#[test]
fn dense_count_clips_the_answer() {
    let rule = RRule::parse("FREQ=SECONDLY;COUNT=99999999").unwrap();
    let grid = Grid::new(&rule, DAY);
    let lo = 10 * DAY;
    for limit in [1, 9 * DAY, 9 * DAY + 1, 11 * DAY] {
        let expected = (limit > 9 * DAY).then_some(lo);
        assert_eq!(grid.counted_next(DAY, lo, 0, limit), Some(expected));
    }
}
