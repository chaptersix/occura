//! What `selects` and `week_numbers` need of the calendar.
//! Read by Verus only.
use super::super::calendar::proof::{within, year_step as step};
use crate::gregorian_spec::*;
use vstd::prelude::*;

verus! {

pub(super) proof fn year_step(y: int)
    ensures
        year_start(y + 1) == year_start(y) + year_len(y),
{
    step(y);
}

pub(super) proof fn year_bounds(y: int)
    requires 0 <= y <= 10001,
    ensures -366 <= year_start(y) <= year_start(10001),
{
}

/// The years on both sides of `y`, which a week of `y` can belong to.
pub(super) proof fn around(y: int)
    requires 1 <= y <= 9999,
    ensures
        0 <= year_start(y),
        year_start(y + 1) <= year_start(10000),
        year_start(10000) + 366 <= year_start(10002),
        year_start(y) == year_start(y - 1) + year_len(y - 1),
        year_start(y + 1) == year_start(y) + year_len(y),
        year_start(y + 2) == year_start(y + 1) + year_len(y + 1),
{
    step(y - 1);
    step(y);
    step(y + 1);
}

/// A valid date lies in its year.
pub(super) proof fn day_of_year(y: int, m: int, d: int)
    requires 1 <= y <= 9999, valid(y, m, d),
    ensures
        year_start(y) <= ordinal(y, m, d) < year_start(y + 1),
        year_start(y + 1) == year_start(y) + year_len(y),
        0 <= year_start(y),
        year_start(y + 1) <= year_start(10000),
{
    within(y, m, d);
    around(y);
}

} // verus!
