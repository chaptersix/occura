//! Contract of the period kernels: the grid of periods and the decoding of
//! a product of days and clock fields. Read by Verus only.
use super::super::calendar::DAY;
use super::{Field, Grid, Period, Product};
use crate::gregorian_spec as cal;
use vstd::prelude::*;

verus! {

/// `calendar::END` has an exec body. Its own postcondition is this value.
pub(super) spec const END: i64 = 315537897600;

/// `END` and `calendar::DAY`, for the contracts of public methods.
pub open spec fn era_end() -> int {
    315537897600
}

pub open spec fn day_length() -> int {
    86400
}

/// Days and months of years 0001 through 9999.
pub(super) spec const DAYS: int = 3652059;
pub(super) spec const MONTHS: int = 119988;

// ===== SPEC: months =====
/// The day number on which month `m` begins, month 0 being January 0001.
pub(super) open spec fn month_day(m: int) -> int {
    cal::year_start(m / 12 + 1) + cal::month_start(m / 12 + 1, m % 12 + 1)
}

pub(super) open spec fn in_month(m: int, day: int) -> bool {
    0 <= m < MONTHS && month_day(m) <= day < month_day(m + 1)
}

/// The month of a day in `0..DAYS`.
pub(super) open spec fn month_of(day: int) -> int {
    choose|m: int| in_month(m, day)
}

// ===== SPEC: the grid =====
impl Grid {
    /// What `Grid::new` is meant to build. No proof says that it does.
    pub open(super) spec fn wf(&self) -> bool {
        &&& 0 < self.width <= 7 * DAY
        &&& self.width <= self.stride <= 7 * DAY * (u32::MAX as int)
        &&& if self.months {
            &&& 0 <= self.base < MONTHS
            &&& self.width == 1 || self.width == 12
            &&& self.base as int % self.width as int == 0
            &&& self.stride as int % self.width as int == 0
        } else {
            -self.width < self.base < END
        }
    }

    pub open(super) spec fn step(&self) -> int {
        self.stride as int
    }

    pub open(super) spec fn steps(&self) -> bool {
        0 < self.stride
    }

    pub open(super) spec fn monthly(&self) -> bool {
        self.months
    }

    /// The subtraction in `seek` fits.
    pub open(super) spec fn seekable(&self, lower: int) -> bool {
        !self.months ==> i64::MIN <= lower - self.base <= i64::MAX
    }

    /// Where period `i` begins, before clipping: a month or a second.
    pub open(super) spec fn origin(&self, i: int) -> int {
        self.base + i * self.stride
    }

    pub open(super) spec fn present(&self, i: int) -> bool {
        self.origin(i) < if self.months { MONTHS } else { END as int }
    }

    pub open(super) spec fn start_of(&self, i: int) -> int {
        let x = self.origin(i);
        if self.months {
            month_day(x) * DAY
        } else if x < 0 {
            0
        } else {
            x
        }
    }

    pub open(super) spec fn end_of(&self, i: int) -> int {
        let x = self.origin(i) + self.width;
        if self.months {
            month_day(x) * DAY
        } else if x > END {
            END as int
        } else {
            x
        }
    }

    /// The bounds of period `i`, not empty and inside the civil range.
    pub open(super) spec fn is_period(&self, i: int, p: Period) -> bool {
        &&& p.start == self.start_of(i)
        &&& p.end == self.end_of(i)
        &&& 0 <= p.start < p.end <= END
    }

    /// The position of `lower` on the axis of the grid.
    pub open(super) spec fn key(&self, lower: int) -> int {
        if self.months {
            let t = if lower < 0 { 0 } else if lower > END - 1 { END - 1 } else { lower };
            month_of(t / DAY as int)
        } else {
            lower
        }
    }

    pub open(super) spec fn seek_of(&self, lower: int) -> int {
        let x = self.key(lower) - self.base;
        if x < 0 { 0 } else { x / self.stride as int }
    }

    /// Whether `dense_hit` answers.
    pub open(super) spec fn dense(&self, seed: int, lo: int) -> bool {
        !self.months && self.stride <= DAY && seed <= lo - DAY
    }

    /// Index of the first tick `seed + i * stride - offset` at or after `lo`.
    pub open(super) spec fn rank_of(&self, seed: int, lo: int, offset: int) -> int {
        super::super::transition::spec_index(seed, lo + offset, self.stride as int)
    }

    pub open(super) spec fn tick_of(&self, seed: int, i: int, offset: int) -> int {
        seed + i * self.stride - offset
    }
}

/// The arguments for which the dense shortcut does not overflow.
pub open(super) spec fn dense_domain(seed: int, lo: int, offset: int) -> bool {
    &&& seed < END
    &&& -DAY <= offset <= DAY
    &&& i64::MIN + DAY <= lo <= i64::MAX - 3 * DAY
}

// ===== SPEC: the product =====
impl Field<'_> {
    pub(super) open spec fn count(self) -> int {
        match self {
            Field::One(_) => 1,
            Field::Many(v) => v@.len() as int,
        }
    }

    pub(super) open spec fn value(self, k: int) -> int {
        match self {
            Field::One(x) => x as int,
            Field::Many(v) => v@[k] as int,
        }
    }

    /// Strictly increasing values below `radix`.
    pub(super) open spec fn wf(self, radix: int) -> bool {
        &&& 0 < self.count() <= radix
        &&& forall|k: int| 0 <= k < self.count() ==> 0 <= #[trigger] self.value(k) < radix
        &&& forall|a: int, b: int| 0 <= a < b < self.count()
            ==> #[trigger] self.value(a) < #[trigger] self.value(b)
    }
}

pub(super) open spec fn rank_in(size: int, position: int) -> Option<int> {
    let i = if position > 0 { position - 1 } else { size + position };
    if 0 <= i < size { Some(i) } else { None }
}

impl Product<'_> {
    /// The number of items, BYSETPOS applied.
    pub open(super) spec fn items(&self) -> int {
        self.size as int
    }

    /// The number of slots before BYSETPOS.
    pub open(super) spec fn raw(&self) -> int {
        self.days@.len() * self.hours.count() * self.minutes.count() * self.seconds.count()
    }

    /// Sorted days and fields, and sorted ranks inside the product. No
    /// proof says that the constructor and its sorting give this.
    pub open(super) spec fn wf(&self) -> bool {
        &&& self.hours.wf(24)
        &&& self.minutes.wf(60)
        &&& self.seconds.wf(60)
        &&& forall|k: int| 0 <= k < self.days@.len() ==> 0 <= #[trigger] self.days@[k] < DAYS
        &&& forall|a: int, b: int| 0 <= a < b < self.days@.len()
            ==> #[trigger] self.days@[a] < #[trigger] self.days@[b]
        &&& forall|k: int| 0 <= k < self.positions@.len()
            ==> 0 <= #[trigger] self.positions@[k] < self.raw()
        &&& forall|a: int, b: int| 0 <= a < b < self.positions@.len()
            ==> #[trigger] self.positions@[a] < #[trigger] self.positions@[b]
        &&& if self.positions@.len() > 0 {
            self.size == self.positions@.len()
        } else {
            self.size == 0 || self.size == self.raw()
        }
    }

    /// The label made of day `a`, hour `b`, minute `c` and second `e`,
    /// each given by its index in its field.
    pub open(super) spec fn label_of(&self, a: int, b: int, c: int, e: int) -> int {
        self.days@[a] * DAY + self.hours.value(b) * 3600 + self.minutes.value(c) * 60
            + self.seconds.value(e)
    }

    /// Mixed radix digits of a slot, seconds lowest.
    pub open(super) spec fn decode(&self, i: int) -> int {
        let q = i / self.seconds.count();
        let r = q / self.minutes.count();
        self.label_of(
            r / self.hours.count(),
            r % self.hours.count(),
            q % self.minutes.count(),
            i % self.seconds.count(),
        )
    }

    /// The slot of four field indexes. Ghost only: nothing shipped needs it.
    pub open(super) spec fn encode(&self, a: int, b: int, c: int, e: int) -> int {
        ((a * self.hours.count() + b) * self.minutes.count() + c) * self.seconds.count() + e
    }

    /// The slot behind item `i` of the product.
    pub open(super) spec fn slot(&self, i: int) -> int {
        if i < self.positions@.len() { self.positions@[i] as int } else { i }
    }
}

} // verus!
