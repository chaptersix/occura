//! Contract of the calendar kernels: the proleptic Gregorian calendar over
//! integers. Month lengths and month starts are stated by rule and by
//! recursion; `year_start` is the same closed formula as the contract of
//! `jan`, tied to the year lengths by `year_step` in `calendar_proof.rs`.
//! Read by Verus only. Spec division and remainder are Euclidean, so both
//! hold for years at and below zero.
use vstd::prelude::*;

verus! {

pub open spec fn leap(y: int) -> bool {
    y % 4 == 0 && (y % 100 != 0 || y % 400 == 0)
}

/// Meaningful for months 1 through 12.
pub open spec fn month_len(y: int, m: int) -> int {
    if m == 2 {
        if leap(y) { 29 } else { 28 }
    } else if m == 4 || m == 6 || m == 9 || m == 11 {
        30
    } else {
        31
    }
}

pub open spec fn year_len(y: int) -> int {
    if leap(y) { 366 } else { 365 }
}

/// Days from 0001-01-01 to 1 January of `y`.
pub open spec fn year_start(y: int) -> int {
    365 * (y - 1) + (y - 1) / 4 - (y - 1) / 100 + (y - 1) / 400
}

/// Days of year `y` before month `m`.
pub open spec fn month_start(y: int, m: int) -> int
    decreases m,
{
    if m <= 1 { 0 } else { month_start(y, m - 1) + month_len(y, m - 1) }
}

pub open spec fn valid(y: int, m: int, d: int) -> bool {
    1 <= m <= 12 && 1 <= d <= month_len(y, m)
}

/// Civil date to day number.
pub open spec fn ordinal(y: int, m: int, d: int) -> int {
    year_start(y) + month_start(y, m) + d - 1
}

} // verus!
