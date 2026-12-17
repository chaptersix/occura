//! Replace the five lists by the answers at all keys that a single
//! candidate can observe. Any access outside the contract fails.
#[derive(Clone, Copy, PartialEq)]
enum Freq {
    Secondly,
    Minutely,
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}
use Freq::*;
#[derive(Clone, Copy)]
struct Date {
    day: i64,
    y: i32,
    m: u8,
    d: u8,
}

struct Queries<T, const N: usize> {
    empty: bool,
    keys: [T; N],
    hits: [bool; N],
}
impl<T: PartialEq, const N: usize> Queries<T, N> {
    fn new(keys: [T; N]) -> Self {
        Self {
            empty: kani::any(),
            keys,
            hits: kani::any(),
        }
    }
    fn is_empty(&self) -> bool {
        self.empty
    }
    fn contains(&self, key: &T) -> bool {
        for i in 0..N {
            if self.keys[i] == *key {
                return self.hits[i];
            }
        }
        panic!("unexpected date lookup")
    }
    fn binary_search(&self, key: &T) -> Result<(), ()> {
        self.contains(key).then_some(()).ok_or(())
    }
    fn passes(&self) -> bool {
        self.empty || self.hits.iter().any(|&hit| hit)
    }
}
struct Rule {
    freq: Freq,
    wkst: i8,
    months: Queries<i8, 1>,
    days: Queries<i8, 2>,
    weeks: Queries<i8, 2>,
    year_days: Queries<i16, 2>,
    weekdays: Queries<(i8, i8), 3>,
}

// Encode the January weekday and year length in a synthetic year.
// This keeps all possible weekday/offset pairs while avoiding Gregorian
// conversion. The month label carries the month length.
fn jan(y: i32) -> i64 {
    let first = i64::from(y / 4);
    if y % 2 == 0 {
        first
    } else {
        first + 365 + i64::from(y % 4 == 3)
    }
}
fn days_in_month(_: i32, m: u8) -> Option<u8> {
    Some(m)
}
// A negative tag encodes a 52-week year, a positive tag 53 weeks.
fn week_numbers(tag: i8, _: i32, _: i64) -> (i8, i8) {
    if tag < 0 {
        (-tag, -tag - 53)
    } else {
        (tag, tag - 54)
    }
}
include!("selects.rs");

#[kani::proof]
#[kani::unwind(5)]
fn date_probes() {
    let f = usize::from(kani::any::<u8>() & 7);
    kani::assume(f < 7);
    let freq = [Secondly, Minutely, Hourly, Daily, Weekly, Monthly, Yearly][f];
    let leap: bool = kani::any();
    let width = if leap { 366 } else { 365 };
    let offset = i64::from(kani::any::<u16>());
    let first = kani::any::<u8>();
    kani::assume(first < 7);
    let day = i64::from(first) + offset;
    let len: u8 = kani::any();
    let d: u8 = kani::any();
    kani::assume(offset < width && (28..=31).contains(&len) && d >= 1 && d <= len);
    let b = Date {
        day,
        y: 4 * i32::from(first) + 2 * i32::from(leap),
        m: len,
        d,
    };
    let a = Date {
        day: i64::from(kani::any::<u8>()),
        y: 1,
        m: kani::any(),
        d: kani::any(),
    };
    let wk: i8 = kani::any();
    kani::assume((1..=53).contains(&wk));
    let weeks = if kani::any::<bool>() { 53 } else { 52 };
    kani::assume(wk <= weeks);
    let months = Queries::new([len as i8]);
    let annual = f == 6 && months.empty;
    let (left, right) = if annual {
        (offset, width - 1 - offset)
    } else {
        (i64::from(d - 1), i64::from(len - d))
    };
    let w = (day % 7) as i8;
    let r = Rule {
        freq,
        wkst: if weeks == 53 { wk } else { -wk },
        months,
        days: Queries::new([d as i8, -((len - d + 1) as i8)]),
        year_days: Queries::new([(offset + 1) as i16, (offset - width) as i16]),
        weeks: Queries::new([wk, wk - weeks - 1]),
        weekdays: Queries::new([
            (0, w),
            ((left / 7 + 1) as i8, w),
            (-((right / 7 + 1) as i8), w),
        ]),
    };
    let inherited = match freq {
        Weekly => a.day % 7 == day % 7,
        Monthly | Yearly if r.days.empty && r.year_days.empty && r.weeks.empty => {
            a.d == d && (!annual || a.m == b.m)
        }
        Yearly if !r.weeks.empty && r.days.empty && r.year_days.empty => a.day % 7 == day % 7,
        _ => true,
    };
    let expected = r.months.passes()
        && r.days.passes()
        && r.weeks.passes()
        && r.year_days.passes()
        && if r.weekdays.empty {
            inherited
        } else {
            r.weekdays.passes()
        };
    let actual = r.selects(a, b);
    assert!(actual == expected);
    kani::cover!(
        actual && !r.weekdays.empty && annual && !r.weekdays.hits[0] && !r.weekdays.hits[1],
        "last annual probe"
    );
    kani::cover!(
        !actual
            && f == 6
            && !r.weeks.empty
            && r.weeks.passes()
            && r.months.empty
            && r.days.empty
            && r.year_days.empty
            && r.weekdays.empty,
        "inherited weekday veto"
    );
    kani::cover!(
        actual && !r.days.empty && !r.days.hits[0] && !r.months.empty && !r.weekdays.empty,
        "negative day intersection"
    );
}
