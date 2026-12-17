//! Full local periods precede clipping by DTSTART, query bounds and UNTIL.
//! Index the ordered product instead of allocating one entry per second.
use super::{
    calendar::{date, jan, Date, DAY, END},
    rule::Freq::*,
    RRule,
};
use crate::days_in_month;
use alloc::vec::Vec;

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
fn first_index(seed: i64, lower: i64, stride: i64) -> i64 {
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
        let days: Vec<_> = (p.start / DAY..=(p.end - 1) / DAY)
            .filter(|&d| self.selects(anchor, date(d)))
            .collect();
        let mut size = days.len() * hours.len() * minutes.len() * seconds.len();
        if size == 0 {
            return None;
        }
        let mut positions = Vec::new();
        if !self.positions.is_empty() {
            for &n in &self.positions {
                let i = if n > 0 {
                    n as i64 - 1
                } else {
                    size as i64 + i64::from(n)
                };
                if (0..size as i64).contains(&i) {
                    positions.push(i as usize)
                }
            }
            positions.sort_unstable();
            positions.dedup();
            size = positions.len();
        }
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
