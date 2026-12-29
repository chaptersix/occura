#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#![no_std]
#![forbid(unsafe_code)]
#![doc = include_str!("../README.md")]

use core::fmt;
#[cfg(verus_keep_ghost)]
#[allow(unused_imports)]
use vstd::prelude::*;
// Ghost code for Verus, as under `recurrence`.
#[cfg(verus_keep_ghost)]
#[path = "../formal/verus/gregorian_spec.rs"]
mod gregorian_spec;

/// An invalid calendar input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum CalendarError {
    /// The supplied month is outside 1 through 12.
    InvalidMonth(u8),
}

impl fmt::Display for CalendarError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidMonth(month) => write!(f, "invalid month {month}, expected 1 through 12"),
        }
    }
}

impl core::error::Error for CalendarError {}

/// Returns whether the astronomical year is a Gregorian leap year.
///
/// Century years must be divisible by 400. Year zero is a leap year.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures r == gregorian_spec::leap(year as int),
))]
pub const fn is_leap_year(year: i32) -> bool {
    year % 4 == 0 && (year % 100 != 0 || year % 400 == 0)
}

/// Returns the length of a Gregorian month, with January numbered 1.
///
/// # Errors
///
/// Returns [`CalendarError::InvalidMonth`] for months outside 1 through 12.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        1 <= month <= 12 ==> (r matches Ok(n)
            && n == gregorian_spec::month_len(year as int, month as int) && 28 <= n <= 31),
        !(1 <= month <= 12) ==> r == Err::<u8, CalendarError>(CalendarError::InvalidMonth(month)),
))]
pub const fn days_in_month(year: i32, month: u8) -> Result<u8, CalendarError> {
    match month {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => Ok(31),
        4 | 6 | 9 | 11 => Ok(30),
        2 if is_leap_year(year) => Ok(29),
        2 => Ok(28),
        _ => Err(CalendarError::InvalidMonth(month)),
    }
}

/// Returns whether the one-based month and day form a valid Gregorian date.
///
/// An invalid month or day returns `false`. Every `i32` year is supported.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures r == gregorian_spec::valid(year as int, month as int, day as int),
))]
pub const fn is_valid_date(year: i32, month: u8, day: u8) -> bool {
    match days_in_month(year, month) {
        Ok(last) => day >= 1 && day <= last,
        Err(_) => false,
    }
}

#[cfg(feature = "recurrence")]
extern crate alloc;
/// Experimental, allocation-backed recurrence API.
#[cfg(feature = "recurrence")]
pub mod recurrence;
