//! Full local periods precede clipping by DTSTART, query bounds and UNTIL.
//! Index the ordered product instead of allocating one entry per second.
use super::{
    calendar::{date, jan, Date, DAY, END},
    rule::Freq::*,
    RRule,
};
use crate::days_in_month;
use alloc::vec::Vec;
#[cfg(verus_keep_ghost)]
#[allow(unused_imports)]
use vstd::prelude::*;

#[derive(Clone, Copy)]
pub(super) struct Period {
    pub start: i64,
    end: i64,
}

// A fixed-size period counts seconds. Monthly and yearly rules count months.
pub(super) struct Grid {
    base: i64,
    stride: i64,
    width: i64,
    months: bool,
}
fn month(day: i64) -> i64 {
    let d = date(day);
    i64::from((d.y - 1) * 12 + i32::from(d.m) - 1)
}
fn month_start(m: i64) -> i64 {
    let y = (m / 12 + 1) as i32;
    let start = jan(y)
        + (1..=(m % 12) as u8)
            .map(|i| i64::from(days_in_month(y, i).unwrap()))
            .sum::<i64>();
    start * DAY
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
    pub fn seek(&self, lower: i64) -> i64 {
        let x = if self.months {
            month(lower.clamp(0, END - 1) / DAY)
        } else {
            lower
        };
        (x - self.base).max(0) / self.stride
    }
    pub fn period(&self, index: i64) -> Option<Period> {
        let x = self.base + index * self.stride;
        if self.months {
            (x < 9999 * 12).then(|| Period {
                start: month_start(x),
                end: month_start(x + self.width),
            })
        } else {
            (x < END).then(|| Period {
                start: x.max(0),
                end: (x + self.width).min(END),
            })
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
    #[cfg(feature = "iana")]
    pub fn counted_next(&self, seed: i64, lo: i64, offset: i64, limit: i64) -> Option<Option<i64>> {
        // Every prefix label must be resolvable and spend exactly one slot.
        // Keep all its possible images inside the supported instant domain.
        if seed < DAY {
            return None;
        }
        let (rank, hit) = self.dense_hit(seed, lo, offset)?;
        Some((rank < limit).then_some(hit))
    }
    #[cfg(feature = "iana")]
    pub fn dense_next(&self, seed: i64, lo: i64, offset: i64) -> Option<i64> {
        self.dense_hit(seed, lo, offset).map(|(_, hit)| hit)
    }
    #[cfg(feature = "iana")]
    fn dense_hit(&self, seed: i64, lo: i64, offset: i64) -> Option<(i64, i64)> {
        if self.months || self.stride > DAY || seed > lo - DAY {
            return None;
        }
        let rank = first_index(seed, lo + offset, self.stride);
        Some((rank, seed + rank * self.stride - offset))
    }
}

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
    fn len(self) -> usize {
        match self {
            Self::One(_) => 1,
            Self::Many(v) => v.len(),
        }
    }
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

pub(super) struct Product<'a> {
    days: Vec<i64>,
    hours: Field<'a>,
    minutes: Field<'a>,
    seconds: Field<'a>,
    positions: Vec<usize>,
    size: usize,
}
impl Product<'_> {
    fn at(&self, mut i: usize) -> i64 {
        let s = self.seconds.take(&mut i);
        let m = self.minutes.take(&mut i);
        let h = self.hours.take(&mut i);
        self.days[i] * DAY + h * 3600 + m * 60 + s
    }
    pub fn len(&self) -> usize {
        self.size
    }
    /// The item that `iter` yields at `i`, which must be less than the length.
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
        #[cfg_attr(
            all(kani, occura_rank),
            kani::loop_invariant(search::narrowed(self, lo, hi))
        )]
        #[cfg_attr(all(kani, occura_rank), kani::loop_modifies(&lo, &hi, &search::PROBES))]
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

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(65)]
fn field_selection() {
    // A validated clock axis has at most 60 distinct values. No assumptions
    // about their order or contents are needed for the selection contract.
    let data: [u8; 60] = kani::any();
    let len: usize = kani::any();
    kani::assume(len <= data.len());
    let input = &data[..len];
    let seed: u8 = kani::any();
    let current: u8 = kani::any();
    let expand: bool = kani::any();
    let output = Field::select(input, seed, current, expand);

    // Independent membership scan for the filter case.
    let mut present = false;
    for &v in input {
        present |= v == current;
    }
    match output {
        None => assert!(!expand && len != 0 && !present),
        Some(Field::One(v)) => {
            if expand {
                assert!(len == 0 && v == seed);
            } else {
                assert!(v == current && (len == 0 || present));
            }
        }
        Some(Field::Many(values)) => {
            assert!(expand && len > 0);
            assert!(core::ptr::eq(values, input));
        }
    }
    kani::cover!(len == 60 && !expand && output.is_none());
    kani::cover!(len == 60 && !expand && output.is_some());
    kani::cover!(matches!(output, Some(Field::Many(_))));
    kani::cover!(len == 0 && expand);
}

#[cfg(kani)]
#[kani::proof]
fn product_field_decode() {
    // A digit of Product.decode. Check both representations, including
    // a one-element slice, independently of the caller's rank arithmetic.
    let data: [u8; 60] = kani::any();
    let n = usize::from(kani::any::<u8>());
    kani::assume((1..=60).contains(&n));
    let rank = kani::any::<u32>() as usize;
    kani::assume(rank < 31_622_400);
    let offset = rank % n;
    let mut remaining = rank;
    let actual = Field::Many(&data[..n]).take(&mut remaining);
    assert!(remaining == rank / n);
    assert!(actual == i64::from(data[offset]));
    let mut single = rank;
    assert!(Field::One(data[0]).take(&mut single) == i64::from(data[0]));
    assert!(single == rank);
    kani::cover!(rank == 31_622_399 && n == 60, "maximum digit");
    kani::cover!(rank == 0 && n == 1, "first digit");
    kani::cover!(rank == 12345678 && n == 37, "interior digit");
}

#[cfg(kani)]
#[kani::proof]
fn product_interior_decode() {
    // A non-power-of-two width exercises interior quotients at every rank.
    let data: [u8; 60] = kani::any();
    let n = 37;
    let rank = kani::any::<u32>() as usize;
    kani::assume(rank < 31_622_400);
    let mut remaining = rank;
    let actual = Field::Many(&data[..n]).take(&mut remaining);
    assert!(remaining == rank / n);
    assert!(actual == i64::from(data[rank % n]));
    let mut single = rank;
    assert_eq!(Field::One(data[0]).take(&mut single), i64::from(data[0]));
    assert_eq!(single, rank);
    kani::cover!(rank == 31_622_399, "maximum digit");
    kani::cover!(rank == 0, "first digit");
    kani::cover!(rank == 12345678, "interior digit");
}

#[cfg(kani)]
#[kani::proof]
fn product_annual_rank() {
    // Use the projections in Product.decode on an arbitrary rank.
    // Only the selected entries need to satisfy the civil bounds.
    let rank: usize = kani::any();
    kani::assume(rank < 31_622_400);
    let days = kani::vec::exact_vec::<i64, 366>();
    let hours: [u8; 24] = kani::any();
    let minutes: [u8; 60] = kani::any();
    let seconds: [u8; 60] = kani::any();
    let day = days[rank / 60 / 60 / 24];
    let hour = hours[rank / 60 / 60 % 24];
    let minute = minutes[rank / 60 % 60];
    let second = seconds[rank % 60];
    kani::assume((0..3_652_059).contains(&day));
    kani::assume(hour < 24 && minute < 60 && second < 60);
    let product = Product {
        days,
        hours: Field::Many(&hours),
        minutes: Field::Many(&minutes),
        seconds: Field::Many(&seconds),
        positions: Vec::new(),
        size: 31_622_400,
    };
    let actual = product.at(rank);
    let expected =
        day * 86400 + i64::from(hour) * 3600 + i64::from(minute) * 60 + i64::from(second);
    assert_eq!(actual, expected);
    assert!((0..315_537_897_600).contains(&actual));
    kani::cover!(rank == 31_622_399 && actual == 315_537_897_599);
    kani::cover!(rank == 0 && actual == 0);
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

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(5)]
fn positioned_product_iteration() {
    // The builder supplies sorted distinct ranks. Check the iterator's
    // fallback and length contract separately from that normalization.
    let mut positions = Vec::new();
    let mask: u8 = kani::any();
    kani::assume(mask < 8);
    let specified: bool = kani::any();
    kani::assume(specified || mask == 0);
    for i in 0..3 {
        if mask & (1 << i) != 0 {
            positions.push(i);
        }
    }
    let size = if specified { positions.len() } else { 3 };
    let product = Product {
        days: Vec::from([0]),
        hours: Field::One(0),
        minutes: Field::One(0),
        seconds: Field::Many(&[2, 17, 59]),
        positions,
        size,
    };
    let mut stream = product.iter();
    for (bit, expected) in [(1, 2), (2, 17), (4, 59)] {
        if !specified || mask & bit != 0 {
            assert_eq!(stream.next(), Some(expected));
        }
    }
    assert_eq!(stream.next(), None);
    kani::cover!(specified && mask == 0);
    kani::cover!(!specified);
    kani::cover!(mask == 5);
}

#[cfg(kani)]
#[kani::proof]
fn signed_position_domain() {
    let size = kani::any::<u32>() as usize;
    kani::assume(size <= 31_622_400);
    let position: i16 = kani::any();
    kani::assume((-366..=366).contains(&position) && position != 0);
    let rank = position_rank(size, position);
    let p = i64::from(position);
    let n = size as i64;
    match rank {
        Some(i) => {
            assert!(i < size);
            let before = i as i64;
            let after = n - 1 - before;
            assert!(p == before + 1 || p == -(after + 1));
        }
        None => assert!(p < -n || p > n),
    }
    let candidate = kani::any::<u32>() as usize;
    if candidate < size {
        let before = candidate as i64;
        let after = n - 1 - before;
        assert_eq!(
            rank == Some(candidate),
            p == before + 1 || p == -(after + 1)
        );
    }
    kani::cover!(size == 31_622_400 && rank == Some(31_622_399));
    kani::cover!(size == 366 && position == 366 && rank == Some(365));
    kani::cover!(size == 366 && position == -366 && rank == Some(0));
    kani::cover!(size == 365 && position == -366 && rank.is_none());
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

// Exercise the actual subtraction and division with overflow checks.
// The mathematical quotient law is checked separately in Seek.lean.
#[cfg(kani)]
#[kani::proof]
fn fixed_seek_safety() {
    let base: i64 = kani::any();
    let lower: i64 = kani::any();
    let stride: i64 = kani::any();
    kani::assume((-518400..END).contains(&base));
    kani::assume((-DAY..=END + DAY).contains(&lower));
    kani::assume((1..=604800 * 2147483647).contains(&stride));
    let grid = Grid {
        base,
        width: 1,
        stride,
        months: false,
    };
    let index = grid.seek(lower);
    assert!(index >= 0);
    kani::cover!(base < 0 && lower >= 0, "negative weekly base");
    kani::cover!(lower < base, "before first period");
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

// Check period construction for any fixed grid meeting the constructor
// contract. Ranked.probe_domain and CalendarTraversal.fixed_probes cover
// the ranked and general paths, including a positive offset beyond END.
#[cfg(all(kani, occura_partition))]
#[kani::proof]
#[kani::unwind(5)]
fn fixed_period_edges() {
    let base: i64 = kani::any();
    let width: i64 = kani::any();
    let stride: i64 = kani::any();
    kani::assume((1..=604800).contains(&width));
    kani::assume((-518400..315537897600).contains(&base));
    kani::assume(base + width > 0);
    kani::assume((width..=604800 * 2147483647).contains(&stride));
    let index: i64 = kani::any();
    kani::assume((0..=315537984001).contains(&index));
    let offset = i128::from(index) * i128::from(stride);
    kani::assume(offset <= 315537984000 + 2 * i128::from(stride));
    let start = i128::from(base) + offset;
    let grid = Grid {
        base,
        width,
        stride,
        months: false,
    };
    let result = grid.period(index);
    assert!(result.is_some() == (start < 315537897600));
    if let Some(p) = result {
        assert!(i128::from(p.start) == start.max(0));
        assert!(i128::from(p.end) == (start + i128::from(width)).min(315537897600));
        assert!(p.start < p.end);
        kani::cover!(start < 0 && p.start == 0, "clipped start");
        kani::cover!(start + i128::from(width) > 315537897600, "clipped end");
        kani::cover!(index > 2147483647, "distant rank");
    } else {
        kani::cover!(
            base == 0 && stride == 1 && index == END + 3600,
            "offset beyond era"
        );
    }
}

// Compare each constructor arm with the formula in Ranked.constructor_domain.
// The bit masks span all valid seeds (less than 2^39), intervals and WKST.
#[cfg(all(kani, occura_partition))]
mod ranked {
    use super::super::rule::Freq;
    use super::*;
    fn check(freq: Freq, width: i64) {
        let seed = (kani::any::<u64>() & ((1 << 39) - 1)) as i64;
        let interval = kani::any::<u32>() & 0x7fff_ffff;
        let wkst = kani::any::<i8>() & 7;
        kani::assume(seed < 315537897600 && interval > 0 && wkst < 7);
        let rule = RRule::plain_grid(freq, interval, wkst);
        let grid = Grid::new(&rule, seed);
        assert!(grid.fixed() && rule.plain());
        assert!(grid.width == width);
        let stride = width * i64::from(interval);
        assert!(grid.stride == stride);
        let day = seed / 86400;
        let expected = if freq == Weekly {
            (day - (day - i64::from(wkst)).rem_euclid(7)) * 86400
        } else {
            seed / width * width
        };
        assert!(grid.base == expected);
        kani::cover!(
            seed == 315537897599 && interval == 2147483647,
            "maximum inputs"
        );
        kani::cover!(seed == 0 && wkst == 1, "first day Tuesday start");
    }
    #[kani::proof]
    fn grid_secondly() {
        check(Secondly, 1)
    }
    #[kani::proof]
    fn grid_minutely() {
        check(Minutely, 60)
    }
    #[kani::proof]
    fn grid_hourly() {
        check(Hourly, 3600)
    }
    #[kani::proof]
    fn grid_daily() {
        check(Daily, 86400)
    }
    #[kani::proof]
    fn grid_weekly() {
        check(Weekly, 604800)
    }
}

// For a plain SECONDLY rule date fields cannot restrict a candidate.
// Supply any valid month and keep the exact day number.
#[cfg(all(kani, occura_partition))]
fn valid_day(day: i64) -> Date {
    assert!((0..3652059).contains(&day));
    let m: u8 = kani::any();
    kani::assume((1..=12).contains(&m));
    Date {
        day,
        y: kani::any(),
        m,
        d: kani::any(),
    }
}

/// Check one part of the product that a plain SECONDLY rule builds for any seed
/// and any civil second, which `check` gets with it. One harness for every
/// field does not finish. Together the harnesses show that the product is the
/// one in `singleton_iteration`, with the fields of the second.
#[cfg(all(kani, occura_partition))]
fn secondly_built(check: impl Fn(&Product<'_>, i64)) {
    // Ranked.secondly_domain proves the masks and projection bounds
    // below retain every civil seed and every one-second period.
    let end = (kani::any::<u64>() & ((1 << 39) - 1)) as i64;
    kani::assume((1..=END).contains(&end));
    let tick = end - 1;
    let seed = (kani::any::<u64>() & ((1 << 39) - 1)) as i64;
    kani::assume(seed < END);
    let r = RRule::plain_grid(Secondly, 1, 0);
    let p = Period { start: tick, end };
    let product = r.product(seed, date(seed / DAY), p).unwrap();
    check(&product, tick);
    kani::cover!(tick == 0 && seed == END - 1, "earliest tick");
    kani::cover!(tick == END - 1 && seed == 0, "latest tick");
}

#[cfg(all(kani, occura_partition))]
#[kani::proof]
#[kani::stub(date, valid_day)]
#[kani::unwind(5)]
fn secondly_built_shape() {
    secondly_built(|product, _| {
        assert!(product.days.len() == 1);
        assert!(product.positions.is_empty());
        assert!(product.size == 1);
    });
}

#[cfg(all(kani, occura_partition))]
#[kani::proof]
#[kani::stub(date, valid_day)]
#[kani::unwind(5)]
fn secondly_built_day() {
    secondly_built(|product, t| assert!(product.days[0] == t / DAY));
}

#[cfg(all(kani, occura_partition))]
#[kani::proof]
#[kani::stub(date, valid_day)]
#[kani::unwind(5)]
fn secondly_built_hour() {
    secondly_built(|product, t| {
        assert!(matches!(product.hours, Field::One(v) if i64::from(v) == t / 3600 % 24));
    });
}

#[cfg(all(kani, occura_partition))]
#[kani::proof]
#[kani::stub(date, valid_day)]
#[kani::unwind(5)]
fn secondly_built_minute() {
    secondly_built(|product, t| {
        assert!(matches!(product.minutes, Field::One(v) if i64::from(v) == t / 60 % 60));
    });
}

#[cfg(all(kani, occura_partition))]
#[kani::proof]
#[kani::stub(date, valid_day)]
#[kani::unwind(5)]
fn secondly_built_second() {
    secondly_built(|product, t| {
        assert!(matches!(product.seconds, Field::One(v) if i64::from(v) == t % 60));
    });
}

// Contract at the product/collector boundary, independent of how the
// builder obtained the four singleton axes.
#[cfg(all(kani, occura_partition))]
#[kani::proof]
#[kani::unwind(4)]
fn singleton_iteration() {
    let day: u32 = kani::any();
    let (h, m, s): (u8, u8, u8) = kani::any();
    kani::assume(day < 3652059 && h < 24 && m < 60 && s < 60);
    let product = Product {
        days: Vec::from([i64::from(day)]),
        hours: Field::One(h),
        minutes: Field::One(m),
        seconds: Field::One(s),
        positions: Vec::new(),
        size: 1,
    };
    let expected = i64::from(day) * 86400 + i64::from(h) * 3600 + i64::from(m) * 60 + i64::from(s);
    let mut hits = product.iter();
    assert!(hits.next() == Some(expected));
    assert!(hits.next().is_none());
    assert!((0..END).contains(&expected));
    kani::cover!(expected == 0, "first civil second");
    kani::cover!(expected == END - 1, "last civil second");
}

// Isolate the filtering and inheritance of clock axes from date selection.
// A single day spans every clock label, including both endpoint seconds.
#[cfg(all(kani, occura_partition))]
#[kani::proof]
#[kani::stub(date, valid_day)]
#[kani::unwind(4)]
fn subday_product() {
    let t = i64::from(kani::any::<u32>() & 0x1ffff);
    let seed = i64::from(kani::any::<u32>() & 0x1ffff);
    kani::assume(t < DAY && seed < DAY);
    let index = kani::any::<u8>() & 3;
    let (freq, width) =
        [(Secondly, 1), (Minutely, 60), (Hourly, 3600), (Daily, DAY)][usize::from(index)];
    let start = (t / width) * width;
    let rule = RRule::plain_grid(freq, 1, 0);
    let p = Period {
        start,
        end: start + width,
    };
    let product = rule.product(seed, date(0), p).unwrap();
    let mut hits = product.iter();
    let expected = start + seed % width;
    assert!(hits.next() == Some(expected));
    assert!(hits.next().is_none());
    kani::cover!(
        freq == Secondly && t == 86399 && seed == 0,
        "current second"
    );
    kani::cover!(freq == Minutely && t == 86340 && seed == 59, "seed second");
    kani::cover!(freq == Hourly && t == 82800 && seed == 3599, "seed minute");
    kani::cover!(freq == Daily && t == 0 && seed == 86399, "seed hour");
}

// Supply the ordered slot contract independently of mixed-radix indexing.
#[cfg(all(kani, occura_small_set))]
impl Product<'_> {
    fn three_slots(&self, i: usize) -> i64 {
        [2, 17, 59][i]
    }
}

#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::stub(Product::at, Product::three_slots)]
#[kani::unwind(5)]
fn position_membership() {
    let mask: u8 = kani::any();
    kani::assume(mask < 8);
    let specified: bool = kani::any();
    kani::assume(specified || mask == 0);
    let mut positions = alloc::vec![0usize; 3];
    let mut used = 0;
    for i in 0..3 {
        if mask & (1 << i) != 0 {
            positions[used] = i;
            used += 1;
        }
    }
    positions.truncate(used);
    let product = Product {
        days: Vec::from([0]),
        hours: Field::One(0),
        minutes: Field::One(0),
        seconds: Field::Many(&[2, 17, 59]),
        positions,
        size: if specified { used } else { 3 },
    };
    // DTSTART may also fall between candidates. Check both membership
    // paths against full-period ranks, including an empty explicit selection.
    let seed: i64 = kani::any();
    let expected = match seed {
        2 => !specified || mask & 1 != 0,
        17 => !specified || mask & 2 != 0,
        59 => !specified || mask & 4 != 0,
        _ => false,
    };
    let synchronized = product.contains(seed);
    assert!(synchronized == expected);
    kani::cover!(synchronized && mask == 2, "middle rank accepted");
    kani::cover!(
        !synchronized && seed == 17 && mask == 5,
        "middle rank excluded"
    );
}

// Only the ordering relative to DTSTART is observable by the search.
// Encode the insertion rank and presence bit in the harness's day vector.
#[cfg(all(kani, occura_rank))]
mod search {
    use super::*;
    use core::sync::atomic::{AtomicU32, Ordering::Relaxed};

    // The slots compared so far. Each comparison halves the width.
    pub static PROBES: AtomicU32 = AtomicU32::new(0);

    fn code(product: &Product<'_>) -> (usize, bool) {
        (product.days[0] as usize, product.days[1] != 0)
    }

    pub fn narrowed(product: &Product<'_>, lo: usize, hi: usize) -> bool {
        let (cut, present) = code(product);
        let probes = PROBES.load(Relaxed);
        lo <= cut
            && cut <= hi
            && hi <= product.size
            && (!present || cut < hi)
            && probes <= 25
            && hi - lo <= product.size >> probes
    }

    impl Product<'_> {
        fn compare_slot(&self, i: usize) -> i64 {
            assert!(i < self.size);
            PROBES.store(PROBES.load(Relaxed) + 1, Relaxed);
            let (cut, present) = code(self);
            if i < cut {
                -1
            } else if i == cut && present {
                0
            } else {
                1
            }
        }
    }

    #[kani::proof]
    #[kani::stub(Product::at, Product::compare_slot)]
    fn rank_search() {
        let size = kani::any::<u32>() as usize;
        let cut = kani::any::<u32>() as usize;
        let present: bool = kani::any();
        kani::assume(size <= 31_622_400 && cut <= size && (!present || cut < size));
        let product = Product {
            days: Vec::from([cut as i64, i64::from(present)]),
            hours: Field::One(0),
            minutes: Field::One(0),
            seconds: Field::One(0),
            positions: Vec::new(),
            size,
        };
        // Loop contracts start statics with arbitrary values.
        PROBES.store(0, Relaxed);
        let found = product.contains(0);
        assert!(found == present);
        let probes = PROBES.load(Relaxed);
        assert!(probes <= 25);
        kani::cover!(
            size == 31_622_400 && cut == size - 1 && found,
            "last annual slot"
        );
        kani::cover!(cut > 0 && cut < size && !found, "internal gap");
        kani::cover!(size == 0 && !found, "empty product");
    }
}

// A symbolic transcript of one digit read: input rank, remaining rank,
// and selected value. Product::at must feed each output into the next read.
#[cfg(all(kani, occura_small_set))]
impl Field<'_> {
    fn recorded_take(self, index: &mut usize) -> i64 {
        let Self::Many(bytes) = self else {
            unreachable!()
        };
        let input = u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        let output = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
        assert!(*index == input as usize);
        *index = output as usize;
        i64::from(bytes[8])
    }
}

#[cfg(all(kani, occura_small_set))]
#[kani::proof]
#[kani::stub(Field::take, Field::recorded_take)]
#[kani::unwind(4)]
fn product_projection() {
    fn record(input: u32, output: u32, value: u8) -> [u8; 9] {
        let [a, b, c, d] = input.to_le_bytes();
        let [e, f, g, h] = output.to_le_bytes();
        [a, b, c, d, e, f, g, h, value]
    }
    let (rank, j, k, d): (u32, u32, u32, u32) = kani::any();
    let (s, m, h): (u8, u8, u8) = kani::any();
    let len = kani::any::<u16>() as usize;
    kani::assume(rank < 31_622_400 && j <= rank && k <= j && d <= k);
    kani::assume((d as usize) < len && len <= 366);
    kani::assume(s < 60 && m < 60 && h < 24);
    let mut days = kani::vec::exact_vec::<i64, 366>();
    days.truncate(len);
    let day = days[d as usize];
    kani::assume((0..3_652_059).contains(&day));
    let product = Product {
        days,
        seconds: Field::Many(&record(rank, j, s)),
        minutes: Field::Many(&record(j, k, m)),
        hours: Field::Many(&record(k, d, h)),
        positions: Vec::new(),
        size: rank as usize + 1,
    };
    let actual = product.at(rank as usize);
    // Axes.decoder_trace proves this expansion equals the nested civil formula.
    let expected = day * 86400 + i64::from(h) * 3600 + i64::from(m) * 60 + i64::from(s);
    assert!(actual == expected);
    assert!(actual >= 0 && actual < END);
    kani::cover!(
        actual == END - 1 && d == 365 && rank == 31_622_399,
        "last projection"
    );
    kani::cover!(actual == 0 && len == 1 && rank == 0, "first projection");
    kani::cover!(
        rank > j && j > k && k > d && d > 0 && len < 366,
        "distinct quotients"
    );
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

#[cfg(kani)]
fn clock_reads<const H: bool, const M: bool, const S: bool>() {
    fn read<const SINGLE: bool>(values: &[u8], n: usize, index: &mut usize) -> i64 {
        let field = if SINGLE {
            Field::One(values[0])
        } else {
            Field::Many(&values[..n])
        };
        field.take(index)
    }
    let h = if H { 1 } else { kani::any::<u8>() as usize };
    let m = if M { 1 } else { kani::any::<u8>() as usize };
    let s = if S { 1 } else { kani::any::<u8>() as usize };
    let len = kani::any::<u16>() as usize;
    kani::assume(h > 0 && h <= 24 && m > 0 && m <= 60 && s > 0 && s <= 60);
    kani::assume(len > 0 && len <= 366);
    let rank = kani::any::<u32>() as usize;
    kani::assume(rank < 31_622_400);
    let d = rank / s / m / h;
    kani::assume(d < len);
    let hours: [u8; 24] = kani::any();
    let minutes: [u8; 60] = kani::any();
    let seconds: [u8; 60] = kani::any();
    let hour = hours[rank / s / m % h];
    let minute = minutes[rank / s % m];
    let second = seconds[rank % s];
    let mut index = rank;
    let s_actual = read::<S>(&seconds, s, &mut index);
    assert!(index == rank / s);
    let m_actual = read::<M>(&minutes, m, &mut index);
    assert!(rank / s / m == index);
    let h_actual = read::<H>(&hours, h, &mut index);
    assert!(index == d);
    assert!(h_actual == i64::from(hour));
    assert!(m_actual == i64::from(minute));
    assert!(s_actual == i64::from(second));
    kani::cover!(
        len == 1 && h == 1 && m == 1 && s == 1 && rank == 0,
        "singleton origin"
    );
    // Constants keep checked multiplication out of the SMT encoding.
    let last = match (H, M, S) {
        (false, false, false) => 31_622_399,
        (true, false, false) => 1_317_599,
        (false, true, false) | (false, false, true) => 527_039,
        (true, true, false) | (true, false, true) => 21_959,
        (false, true, true) => 8_783,
        (true, true, true) => 365,
    };
    kani::cover!(
        len == 366 && (H || h == 24) && (M || m == 60) && (S || s == 60) && rank == last,
        "annual endpoint"
    );
    if !H && !M && !S {
        kani::cover!(
            rank == 11234 && h == 7 && m == 13 && s == 37,
            "unequal widths"
        );
    }
}

#[cfg(kani)]
macro_rules! clock_layout {
    ($name:ident,$h:literal,$m:literal,$s:literal) => {
        #[kani::proof]
        #[kani::unwind(4)]
        fn $name() {
            clock_reads::<$h, $m, $s>();
        }
    };
}

#[cfg(kani)]
mod layouts {
    use super::clock_reads;
    clock_layout!(product_clock_indices, false, false, false);
    clock_layout!(product_clock_h_only, true, false, false);
    clock_layout!(product_clock_m_only, false, true, false);
    clock_layout!(product_clock_s_only, false, false, true);
    clock_layout!(product_clock_hm_only, true, true, false);
    clock_layout!(product_clock_hs, true, false, true);
    clock_layout!(product_clock_ms, false, true, true);
    clock_layout!(product_clock_hms, true, true, true);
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

#[cfg(kani)]
#[kani::proof]
#[kani::unwind(5)]
#[kani::stub(<[usize]>::sort_unstable, sort_pair)]
fn position_collection_pair() {
    let size = kani::any::<u32>() as usize;
    kani::assume(size <= 31_622_400);
    let ps: [i16; 2] = kani::any();
    let len = kani::any::<u8>() as usize;
    kani::assume(len <= 2);
    for p in ps {
        kani::assume((-366..=366).contains(&p) && p != 0);
    }
    let (ranks, count) = collect_positions(size, &ps[..len]);
    assert!(ranks.len() <= len);
    assert_eq!(count, if len == 0 { size } else { ranks.len() });
    if ranks.len() == 2 {
        assert!(ranks[0] < ranks[1]);
    }
    for &rank in &ranks {
        assert!(rank < size);
    }
    let i = kani::any::<u32>() as usize;
    if i < size {
        let selects =
            |p: i16| i64::from(p) == i as i64 + 1 || i64::from(p) == i as i64 - size as i64;
        let a = len >= 1 && selects(ps[0]);
        let b = len == 2 && selects(ps[1]);
        assert_eq!(ranks.contains(&i), a || b);
        kani::cover!(a && b && ps[0] != ps[1], "signed alias");
        kani::cover!(len == 2 && count == 0, "empty pair");
        kani::cover!(count == 2 && len == 2 && ps[0] > ps[1], "sorted pair");
    }
}

#[cfg(kani)]
fn sort_pair<T: Ord>(xs: &mut [T]) {
    assert!(xs.len() <= 2);
    if xs.len() == 2 && xs[0] > xs[1] {
        xs.swap(0, 1);
    }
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

// Isolate the decision to construct a product from date selection and
// rank collection. A single scanned day either passes or fails the filter.
#[cfg(all(kani, occura_partition))]
impl RRule {
    fn day_passes(&self, _: Date, candidate: Date) -> bool {
        assert_eq!(candidate.day, 0);
        self.wkst == 1
    }
}

#[cfg(all(kani, occura_partition))]
fn missed_position(size: usize, requested: &[i16]) -> (Vec<usize>, usize) {
    assert_eq!(size, 1);
    assert_eq!(requested.len(), 1);
    assert_eq!(requested[0], 2);
    (Vec::new(), 0)
}

#[cfg(all(kani, occura_partition))]
#[kani::proof]
#[kani::stub(date, valid_day)]
#[kani::stub(RRule::selects, RRule::day_passes)]
#[kani::stub(collect_positions, missed_position)]
#[kani::unwind(5)]
fn product_presence() {
    let day_ok: bool = kani::any();
    let f = usize::from(kani::any::<u8>() & 7);
    kani::assume(f < 7);
    let freq = [Secondly, Minutely, Hourly, Daily, Weekly, Monthly, Yearly][f];
    let mut r = RRule::plain_grid(freq, 1, i8::from(day_ok));
    let t = i64::from(kani::any::<u32>() & 0x1ffff);
    kani::assume(t < DAY);
    let h: u8 = kani::any();
    let m: u8 = kani::any();
    let s: u8 = kani::any();
    kani::assume(h < 24 && m < 60 && s < 60);
    r.hours = [h].into();
    r.minutes = [m].into();
    r.seconds = [s].into();
    r.positions = [2].into();
    let period = Period {
        start: t,
        end: t + 1,
    };
    let product = r.product(t, date(0), period);
    let hour_ok = f >= 3 || i64::from(h) == t / 3600;
    let minute_ok = f >= 2 || i64::from(m) == t / 60 % 60;
    let second_ok = f >= 1 || i64::from(s) == t % 60;
    let expected = day_ok && hour_ok && minute_ok && second_ok;
    assert!(product.is_some() == expected);
    if let Some(p) = product {
        assert_eq!(p.size, 0);
        assert_eq!(p.days.len(), 1);
        assert_eq!(p.days[0], 0);
        kani::cover!(f == 0, "position miss retains product");
        kani::cover!(f == 6, "all clock axes expand");
    }
    kani::cover!(!day_ok && f == 3, "day rejected");
    kani::cover!(day_ok && !hour_ok, "hour rejected");
    kani::cover!(day_ok && hour_ok && !minute_ok, "minute rejected");
    kani::cover!(
        day_ok && hour_ok && minute_ok && !second_ok,
        "second rejected"
    );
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

#[cfg(all(kani, occura_partition))]
impl RRule {
    fn mask_day(&self, _: Date, candidate: Date) -> bool {
        assert!((0..3).contains(&candidate.day));
        self.wkst & (1 << candidate.day) != 0
    }
}

#[cfg(all(kani, occura_partition))]
fn no_positions(size: usize, requested: &[i16]) -> (Vec<usize>, usize) {
    assert!(requested.is_empty());
    (Vec::new(), size)
}

// The day predicate is independent of the clock axes. Check all subsets
// of three scanned days, including a hole between two selected days.
#[cfg(all(kani, occura_partition))]
#[kani::proof]
#[kani::stub(date, valid_day)]
#[kani::stub(RRule::selects, RRule::mask_day)]
#[kani::stub(collect_positions, no_positions)]
#[kani::unwind(6)]
fn product_block() {
    let mask = (kani::any::<u8>() & 7) as i8;
    let mut rule = RRule::plain_grid(Weekly, 1, mask);
    rule.hours = [0, 23].into();
    rule.minutes = [1, 30, 59].into();
    rule.seconds = [0, 7, 28, 59].into();
    let p = Period {
        start: 0,
        end: 3 * DAY,
    };
    let result = rule.product(0, date(0), p);
    assert!(result.is_none() == (mask == 0));
    kani::cover!(mask == 0, "all days rejected");
    if let Some(product) = result {
        let mut selected = 0;
        for day in 0..3 {
            if mask & (1 << day) != 0 {
                assert_eq!(product.days[selected], day);
                selected += 1;
            }
        }
        assert_eq!(product.days.len(), selected);
        assert!(product.size == selected * 24);
        let probe = usize::from(kani::any::<u8>());
        kani::assume(probe < product.size);
        let expected = product.days[probe / 24] * DAY
            + [0, 23][probe / 12 % 2] * 3600
            + [1, 30, 59][probe / 4 % 3] * 60
            + [0, 7, 28, 59][probe % 4];
        assert!(product.at(probe) == expected);
        kani::cover!(mask == 5 && probe == 24, "skip middle day");
        kani::cover!(probe == 71, "last clock slot");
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

// The month converter is a separate boundary. Record each day passed
// to it and allow every civil month as its answer.
#[cfg(all(kani, occura_partition))]
mod calendar_seek {
    use super::*;
    use core::sync::atomic::{AtomicI64, Ordering::Relaxed};

    static DAY_ARG: AtomicI64 = AtomicI64::new(-1);
    static KEY: AtomicI64 = AtomicI64::new(-1);

    fn observe_month(day: i64) -> i64 {
        DAY_ARG.store(day, Relaxed);
        KEY.load(Relaxed)
    }

    #[kani::proof]
    #[kani::stub(month, observe_month)]
    #[kani::unwind(3)]
    fn calendar_grid_seek_month() {
        check::<false>();
    }

    #[kani::proof]
    #[kani::stub(month, observe_month)]
    #[kani::unwind(3)]
    fn calendar_grid_seek_year() {
        check::<true>();
    }

    fn check<const ANNUAL: bool>() {
        let seed: i64 = kani::any();
        kani::assume((0..END).contains(&seed));
        let lower: i64 = kani::any();
        kani::assume((-DAY..=END + DAY).contains(&lower));
        let origin = i64::from(kani::any::<u32>() & 0x1ffff);
        let key = i64::from(kani::any::<u32>() & 0x1ffff);
        let interval = kani::any::<u32>() & 0x7fff_ffff;
        kani::assume(interval > 0);
        kani::assume((0..119988).contains(&origin) && (0..119988).contains(&key));
        let annual = ANNUAL;
        let rule = RRule::plain_grid(if annual { Yearly } else { Monthly }, interval, 0);
        KEY.store(origin, Relaxed);
        let grid = Grid::new(&rule, seed);
        let seed_day = DAY_ARG.swap(-1, Relaxed);
        assert!(seed_day >= 0);
        let base = if annual { origin / 12 * 12 } else { origin };
        let width = if annual { 12 } else { 1 };
        let stride = i64::from(interval) * width;
        assert!(!grid.fixed() && grid.base == base);
        assert!(grid.width == width && grid.stride == stride);
        KEY.store(key, Relaxed);
        let index = grid.seek(lower);
        assert!(index >= 0);
        let day = DAY_ARG.load(Relaxed);
        assert!(lower >= 0 || day == 0);
        assert!(lower < END || day == 3652058);
        kani::cover!(lower < 0 && key == 0, "negative local key");
        kani::cover!(
            lower >= END && origin == 0 && interval == 1 && key == 119987,
            "last period"
        );
        kani::cover!(interval == 2147483647, "maximum stride");
    }
}

// Constrain only the civil decoder's output domain. The association
// between day and date is checked separately over the entire era.
#[cfg(all(kani, occura_partition))]
mod month_conversion {
    use super::*;
    use core::sync::atomic::{AtomicI64, Ordering::Relaxed};

    static DAY_READ: AtomicI64 = AtomicI64::new(-1);
    static KEY: AtomicI64 = AtomicI64::new(-1);

    fn civil_day(day: i64) -> Date {
        let y: i32 = kani::any();
        let m: u8 = kani::any();
        kani::assume((1..=9999).contains(&y) && (1..=12).contains(&m));
        DAY_READ.store(day, Relaxed);
        KEY.store(12 * (i64::from(y) - 1) + (i64::from(m) - 1), Relaxed);
        Date {
            y,
            m,
            d: kani::any(),
            day,
        }
    }

    #[kani::proof]
    #[kani::stub(date, civil_day)]
    fn calendar_month_key() {
        let day: i64 = kani::any();
        kani::assume((0..3652059).contains(&day));
        let key = month(day);
        assert!(DAY_READ.load(Relaxed) == day);
        assert!(key == KEY.load(Relaxed));
        assert!((0..119988).contains(&key));
        kani::cover!(key == 0, "first calendar month");
        kani::cover!(key == 119987, "last calendar month");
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

// Expose the month indices supplied to conversion. Reject even a
// speculative conversion beyond the exclusive end of year 9999.
#[cfg(all(kani, occura_partition))]
static MONTH_CALLS: core::sync::atomic::AtomicUsize =
    core::sync::atomic::AtomicUsize::new(usize::MAX);

#[cfg(all(kani, occura_partition))]
fn month_argument(m: i64) -> i64 {
    MONTH_CALLS.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    assert!((0..=119988).contains(&m));
    m
}

#[cfg(all(kani, occura_partition))]
#[kani::proof]
#[kani::stub(month_start, month_argument)]
#[kani::unwind(3)]
fn calendar_period_probe() {
    let unset = MONTH_CALLS.swap(0, core::sync::atomic::Ordering::Relaxed);
    assert!(unset == usize::MAX);
    let base = i64::from(kani::any::<u32>() & 0x1ffff);
    let index = i64::from(kani::any::<u32>() & 0x1ffff);
    let stride = (kani::any::<u64>() & ((1 << 35) - 1)) as i64;
    let width = if kani::any() { 12 } else { 1 };
    kani::assume(base < 119988 && index <= 119988);
    kani::assume((width..=25769803764).contains(&stride));
    let start = base + index * stride;
    // CalendarProbe.live_end proves this for aligned yearly and monthly grids.
    kani::assume(start >= 119988 || start + width <= 119988);
    let grid = Grid {
        base,
        stride,
        width,
        months: true,
    };
    let result = grid.period(index);
    let calls = MONTH_CALLS.load(core::sync::atomic::Ordering::Relaxed);
    assert!(calls == if start < 119988 { 2 } else { 0 });
    assert!(result.is_some() == (start < 119988));
    if let Some(p) = result {
        assert!(p.start == start && p.end == start + width);
        kani::cover!(p.end == 119988 && width == 12, "last year");
        kani::cover!(p.end == 119988 && width == 1, "last month");
    } else {
        kani::cover!(start == 119988, "exclusive end");
        kani::cover!(index == 1 && stride == 25769803764, "maximum jump");
    }
}

#[cfg(all(kani, occura_small_set))]
impl Grid {
    // Isolate the collector's initial probe and quota guard. A live period
    // before the cutoff forces a debit unless COUNT is already exhausted.
    pub(super) fn record_probe(&self, index: i64) -> Option<Period> {
        let old = FIRST_PROBE.swap(index, core::sync::atomic::Ordering::Relaxed);
        assert!(old == -1);
        Some(Period { start: 0, end: 1 })
    }
}

#[cfg(all(kani, occura_small_set))]
pub(super) static FIRST_PROBE: core::sync::atomic::AtomicI64 =
    core::sync::atomic::AtomicI64::new(-1);

#[cfg(all(kani, occura_small_set))]
impl RRule {
    pub(super) fn unfunded_product(&self, _: i64, _: Date, _: Period) -> Option<Product<'_>> {
        unreachable!("product before debit")
    }
}

// Return the day argument itself. Unit stride and base zero make seek
// expose that value without an independent month or quotient oracle.
#[cfg(all(kani, occura_partition))]
fn day_identity(day: i64) -> i64 {
    assert!((0..3652059).contains(&day));
    day
}

#[cfg(all(kani, occura_partition))]
#[kani::proof]
#[kani::stub(month, day_identity)]
#[kani::unwind(3)]
fn calendar_day_arguments() {
    let seed: i64 = kani::any();
    kani::assume((0..END).contains(&seed));
    let rule = RRule::plain_grid(Monthly, 1, 0);
    let origin = Grid::new(&rule, seed);
    assert!(origin.base == seed / DAY);
    let grid = Grid {
        base: 0,
        stride: 1,
        width: 1,
        months: true,
    };
    let lower: i64 = kani::any();
    let day = grid.seek(lower);
    assert!(day == lower.clamp(0, END - 1) / DAY);
    kani::cover!(lower == i64::MIN && day == 0, "minimum lower");
    kani::cover!(lower == i64::MAX && day == 3652058, "maximum lower");
    kani::cover!(lower == DAY && day == 1, "interior midnight");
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
