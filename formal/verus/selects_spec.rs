//! Contract of `RRule::selects` and its week numbers: the BY parts that
//! restrict a date, with what a rule inherits from DTSTART, as
//! `DateSelection.test` in `formal/DateSelection.lean` states them.
//! Read by Verus only.
use super::{Date, Freq, RRule};
use crate::gregorian_spec::*;
use vstd::prelude::*;

verus! {

pub open spec fn ascending(s: Seq<i16>) -> bool {
    forall|i: int, j: int| 0 <= i <= j < s.len() ==> #[trigger] s[i] <= #[trigger] s[j]
}

pub open spec fn pair_lt(a: (i8, i8), b: (i8, i8)) -> bool {
    a.0 < b.0 || (a.0 == b.0 && a.1 < b.1)
}

pub open spec fn pairs_ascending(s: Seq<(i8, i8)>) -> bool {
    forall|i: int, j: int| 0 <= i <= j < s.len() ==> !pair_lt(#[trigger] s[j], #[trigger] s[i])
}

/// The order of the items of a sorted list, and what a comparison with one
/// item of such a list says about the others.
pub trait Ordered: Sized {
    spec fn lt(a: Self, b: Self) -> bool;

    spec fn sorted(s: Seq<Self>) -> bool;

    proof fn ordered(s: Seq<Self>, i: int, key: Self)
        requires 0 <= i < s.len(),
        ensures
            !Self::lt(s[i], key) && !Self::lt(key, s[i]) ==> s[i] == key,
            Self::sorted(s) && Self::lt(s[i], key)
                ==> forall|j: int| 0 <= j <= i ==> #[trigger] s[j] != key,
            Self::sorted(s) && Self::lt(key, s[i])
                ==> forall|j: int| i <= j < s.len() ==> #[trigger] s[j] != key;
}

impl Ordered for i16 {
    open spec fn lt(a: i16, b: i16) -> bool {
        a < b
    }

    open spec fn sorted(s: Seq<i16>) -> bool {
        ascending(s)
    }

    proof fn ordered(s: Seq<i16>, i: int, key: i16) {}
}

/// A weekday with its ordinal, ordered by ordinal and then by day.
impl Ordered for (i8, i8) {
    open spec fn lt(a: (i8, i8), b: (i8, i8)) -> bool {
        pair_lt(a, b)
    }

    open spec fn sorted(s: Seq<(i8, i8)>) -> bool {
        pairs_ascending(s)
    }

    proof fn ordered(s: Seq<(i8, i8)>, i: int, key: (i8, i8)) {}
}

/// What the parser gives and `selects` relies on.
impl RRule {
    pub(in crate::recurrence) open spec fn searchable(self) -> bool {
        &&& 0 <= self.wkst < 7
        &&& ascending(self.year_days@)
        &&& pairs_ascending(self.weekdays@)
    }
}

/// A date of years 0001 through 9999 with its day number, as `date` returns.
pub(in crate::recurrence) open spec fn civil(d: Date) -> bool {
    &&& 1 <= d.y <= 9999
    &&& valid(d.y as int, d.m as int, d.d as int)
    &&& ordinal(d.y as int, d.m as int, d.d as int) == d.day
}

/// Day 0 is a Monday, and weekdays count from it.
pub open spec fn week_start(wkst: int, day: int) -> int {
    day - (day - wkst) % 7
}

/// The first week of a week-year is the one that holds January 4.
pub open spec fn first_week(wkst: int, y: int) -> int {
    week_start(wkst, year_start(y) + 3)
}

/// The year that owns the week of a day of year `y`: the one that holds
/// the fourth day of the week.
pub open spec fn owner(wkst: int, y: int, day: int) -> int {
    let fourth = week_start(wkst, day) + 3;
    if fourth < year_start(y) {
        y - 1
    } else if fourth >= year_start(y + 1) {
        y + 1
    } else {
        y
    }
}

/// The week of the day, counted from 1 from the start of its week-year.
pub open spec fn week_forward(wkst: int, y: int, day: int) -> int {
    (week_start(wkst, day) - first_week(wkst, owner(wkst, y, day))) / 7 + 1
}

/// The same counted from -1 from the end.
pub open spec fn week_back(wkst: int, y: int, day: int) -> int {
    (week_start(wkst, day) - first_week(wkst, owner(wkst, y, day) + 1)) / 7
}

/// An omitted part admits every day. Otherwise one of the two signed
/// positions of the day has to be listed.
pub open spec fn pair<T>(list: Seq<T>, forward: T, back: T) -> bool {
    list.len() == 0 || list.contains(forward) || list.contains(back)
}

/// Without BYDAY, what a rule takes from DTSTART `a`.
pub(in crate::recurrence) open spec fn inherited(r: RRule, a: Date, b: Date) -> bool {
    let dated = r.days@.len() > 0 || r.year_days@.len() > 0;
    if r.freq == Freq::Weekly || (r.freq == Freq::Yearly && r.weeks@.len() > 0 && !dated) {
        a.day % 7 == b.day % 7
    } else if (r.freq == Freq::Monthly || r.freq == Freq::Yearly) && !dated && r.weeks@.len() == 0 {
        a.d == b.d && (r.freq == Freq::Monthly || r.months@.len() > 0 || a.m == b.m)
    } else {
        true
    }
}

/// BYDAY: the weekday is listed alone, or with its ordinal from either end
/// of the year for YEARLY without BYMONTH, and of the month otherwise.
pub(in crate::recurrence) open spec fn weekday_listed(r: RRule, b: Date) -> bool {
    let (y, m) = (b.y as int, b.m as int);
    let whole = r.freq == Freq::Yearly && r.months@.len() == 0;
    let left = if whole { b.day - year_start(y) } else { b.d - 1 };
    let right = if whole { year_start(y + 1) - 1 - b.day } else { month_len(y, m) - b.d };
    let w = (b.day % 7) as i8;
    r.weekdays@.contains((0i8, w))
        || r.weekdays@.contains(((left / 7 + 1) as i8, w))
        || r.weekdays@.contains(((-(right / 7 + 1)) as i8, w))
}

pub(in crate::recurrence) open spec fn selected(r: RRule, a: Date, b: Date) -> bool {
    let (y, m, day) = (b.y as int, b.m as int, b.day as int);
    let wkst = r.wkst as int;
    &&& r.months@.len() == 0 || r.months@.contains(b.m as i8)
    &&& pair(
        r.year_days@,
        (day - year_start(y) + 1) as i16,
        (day - year_start(y + 1)) as i16,
    )
    &&& pair(
        r.weeks@,
        week_forward(wkst, y, day) as i8,
        week_back(wkst, y, day) as i8,
    )
    &&& pair(r.days@, b.d as i8, (b.d - month_len(y, m) - 1) as i8)
    &&& if r.weekdays@.len() == 0 { inherited(r, a, b) } else { weekday_listed(r, b) }
}

} // verus!
