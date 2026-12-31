//! Laws of `gregorian_spec.rs` and what `date` needs of them.
//! Read by Verus only.
use super::super::super::gregorian_spec::*;
use super::{civil_tick, date, days_before_month, jan, DAY};
use vstd::prelude::*;

verus! {

/// Year lengths add up to the year starts, from 0001-01-01 as day zero.
pub(in crate::recurrence) proof fn year_step(y: int)
    ensures
        year_start(1) == 0,
        year_start(y + 1) == year_start(y) + year_len(y),
{
}

pub(super) proof fn years_rise(a: int, b: int)
    requires a < b,
    ensures year_start(a) + year_len(a) <= year_start(b),
    decreases b - a,
{
    year_step(a);
    if a + 1 < b {
        years_rise(a + 1, b);
    }
}

/// The twelve months fill the year and each begins where the last ends.
pub(in crate::recurrence) proof fn months(y: int)
    ensures
        month_start(y, 1) == 0,
        month_start(y, 13) == year_len(y),
        forall|m: int| 1 <= m <= 12 ==>
            0 <= #[trigger] month_start(y, m)
            && month_start(y, m) + month_len(y, m) <= year_len(y),
        forall|m: int, n: int| 1 <= m < n <= 13 ==>
            #[trigger] month_start(y, m) + month_len(y, m) <= #[trigger] month_start(y, n),
{
    reveal_with_fuel(month_start, 13);
}

/// A valid date lies inside its year.
pub(in crate::recurrence) proof fn within(y: int, m: int, d: int)
    requires valid(y, m, d),
    ensures year_start(y) <= ordinal(y, m, d) < year_start(y + 1),
{
    months(y);
    year_step(y);
}

/// Every date of years 0001 through 9999 has a day number in `0..jan(10000)`.
proof fn range(y: int, m: int, d: int)
    requires valid(y, m, d), 1 <= y <= 9999,
    ensures 0 <= ordinal(y, m, d) < year_start(10000),
{
    within(y, m, d);
    year_step(y);
    if 1 < y {
        years_rise(1, y);
    }
    if y + 1 < 10000 {
        years_rise(y + 1, 10000);
    }
}

/// No two valid dates share a day number.
proof fn injective(y: int, m: int, d: int, z: int, n: int, e: int)
    requires valid(y, m, d), valid(z, n, e), ordinal(y, m, d) == ordinal(z, n, e),
    ensures y == z, m == n, d == e,
{
    within(y, m, d);
    within(z, n, e);
    if y < z {
        years_rise(y, z);
        year_step(y);
    }
    if z < y {
        years_rise(z, y);
        year_step(z);
    }
    months(y);
    if m < n {
        assert(month_start(y, m) + month_len(y, m) <= month_start(y, n));
    }
    if n < m {
        assert(month_start(y, n) + month_len(y, n) <= month_start(y, m));
    }
}

// The two round trips through the shipped functions. These are theorems
// written as functions, since a `proof fn` cannot call them. Nothing runs them.

/// The midnight of the date of a day number is that day.
fn day_round_trip(day: i64) -> (tick: i64)
    requires 0 <= day < year_start(10000),
    ensures tick == day * DAY,
{
    let r = date(day);
    proof {
        within(r.y as int, r.m as int, r.d as int);
    }
    civil_tick(jan(r.y), days_before_month(r.y, r.m), r.d as i64, 0, 0, 0)
}

/// The day of the midnight of a date is that date.
fn date_round_trip(y: i32, m: u8, d: u8) -> (r: (i32, u8, u8))
    requires valid(y as int, m as int, d as int), 1 <= y <= 9999,
    ensures r == (y, m, d),
{
    proof {
        range(y as int, m as int, d as int);
        within(y as int, m as int, d as int);
    }
    let tick = civil_tick(jan(y), days_before_month(y, m), d as i64, 0, 0, 0);
    let r = date(tick / DAY);
    proof {
        injective(r.y as int, r.m as int, r.d as int, y as int, m as int, d as int);
    }
    (r.y, r.m, r.d)
}

} // verus!
