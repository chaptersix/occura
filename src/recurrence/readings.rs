//! The readings of a rule from any start, for the reader of calendar files.
//!
//! An observance of a VTIMEZONE can have a start that its rule does not generate,
//! which a schedule refuses. No query uses this file.
//!
//! [`RRule::readings`] is public because the reader uses public items only, and
//! hidden because no budget bounds a step of it. Every other entry point has one.
//! The reader bounds the periods of a definition before it asks.
use super::calendar::{date, jan, Date, DAY};
use super::period::{Grid, Period, Product};
use super::rule::Freq::{Monthly, Weekly, Yearly};
use super::{LocalDateTime, RRule};
use crate::days_in_month;
use alloc::vec::Vec;

impl RRule {
    /// The clock readings that the parts of this rule select from `start`
    /// through `end`, both included, in ascending order and each once. There is
    /// none if `end` is before `start`. Needs the feature `ical`.
    ///
    /// The parts that the rule leaves out come from `start`, and INTERVAL counts
    /// from the period that holds it, as for a DTSTART. But `start` need not be
    /// one of the readings, which [`Schedule`](super::Schedule) requires. If it
    /// is not, it is left out. BYSETPOS counts in whole periods, so also the
    /// readings of the first one that are before `start`.
    ///
    /// COUNT and UNTIL have no effect. An HOURLY, MINUTELY or SECONDLY rule steps
    /// through clock readings, never through elapsed time. A reading has no zone, so one that a zone
    /// skips or repeats is here like any other, once.
    ///
    /// ```
    /// use occura::recurrence::{LocalDateTime, RRule};
    ///
    /// let rule = RRule::parse("FREQ=MONTHLY;BYDAY=1SU")?;
    /// let start = LocalDateTime::new(2024, 1, 1, 2, 0, 0)?;
    /// let end = LocalDateTime::new(2024, 3, 1, 0, 0, 0)?;
    /// let readings: Vec<_> = rule.readings(start, end).collect();
    /// assert_eq!(
    ///     readings,
    ///     [
    ///         LocalDateTime::new(2024, 1, 7, 2, 0, 0)?,
    ///         LocalDateTime::new(2024, 2, 4, 2, 0, 0)?,
    ///     ]
    /// );
    /// # Ok::<(), occura::recurrence::Error>(())
    /// ```
    ///
    /// # Cost
    ///
    /// Each step examines the periods up to the next reading and keeps the
    /// days of one period, at most 366, and the positions that BYSETPOS lists. Of a
    /// month or a year it tests only the days that short lists of parts can select. It
    /// does not walk through the readings before `start`. No budget bounds a step: a rule that
    /// selects nothing examines every period through `end`, which for a SECONDLY
    /// rule is every second. Choose `end` with that in mind.
    #[doc(hidden)]
    pub fn readings(
        &self,
        start: LocalDateTime,
        end: LocalDateTime,
    ) -> impl Iterator<Item = LocalDateTime> + '_ {
        self.readings_counted(start, end, |_| true)
    }
    /// [`readings`](Self::readings), with the work of each period handed to
    /// `spend` as soon as it is done, in units of about 10 nanoseconds. There are
    /// no more readings once `spend` returns false. Work on the readings themselves
    /// is not in the units.
    #[doc(hidden)]
    pub fn readings_counted<'r>(
        &'r self,
        start: LocalDateTime,
        end: LocalDateTime,
        mut spend: impl FnMut(i64) -> bool + 'r,
    ) -> impl Iterator<Item = LocalDateTime> + 'r {
        let (LocalDateTime(seed), LocalDateTime(end)) = (start, end);
        let grid = Grid::new(self, seed);
        let anchor = date(seed / DAY);
        let price = Price::of(self);
        (0..)
            .map_while(move |i| {
                let period = grid.period(i).filter(|period| period.start <= end)?;
                // Without a day to search for, the clock parts take nothing here.
                let mut units = 1;
                let product = self.product_of(seed, period, || {
                    let mut tested = 0;
                    let days = self.dates_of(anchor, period, &mut tested);
                    units = price.period + price.day * tested;
                    days
                });
                if product.is_some() {
                    units += price.set;
                }
                spend(units).then_some((period, product))
            })
            .filter_map(move |(period, product)| {
                let product = product?;
                // Only the first year begins before the start. It can have a
                // year of seconds there, so search for the place of the start.
                let first = match period.start < seed {
                    true => at_or_after(&product, seed),
                    false => 0,
                };
                Some((first..product.len()).map(move |i| product.label(i)))
            })
            .flatten()
            .take_while(move |&label| label <= end)
            .map(LocalDateTime)
    }
}

/// What the search for the days of a rule costs, in units of about 10
/// nanoseconds. Fitted to the times of random rules.
struct Price {
    /// A period, without the days that are tested one by one in a month or a year.
    period: i64,
    /// A tested day.
    day: i64,
    /// The positions of a period with a day.
    set: i64,
}

impl Price {
    fn of(rule: &RRule) -> Self {
        let size = |len: usize| len as i64;
        let short = |len: usize| if len > SHORT { 0 } else { size(len) };
        // What `candidates` walks through for each month.
        let lists =
            size(rule.days.len()) + short(rule.year_days.len()) + short(rule.weekdays.len());
        let months = |n: i64| n * (1 + lists / 8);
        let period = match rule.freq {
            Yearly if rule.months.is_empty() => 6 + months(12),
            Yearly => 6 + months(size(rule.months.len())),
            Monthly => 8 + months(1),
            Weekly => 32,
            _ => 6,
        };
        Self {
            period,
            // The number of its week takes the longest.
            day: if rule.weeks.is_empty() { 2 } else { 4 },
            set: size(rule.positions.len()) / 10,
        }
    }
}

/// A longer list is not searched for days. Its rule tests each day instead, so a
/// month never costs more than its days and a few short lists.
const SHORT: usize = 31;

/// A month and the days where it and its year begin and end.
struct Month {
    month: u8,
    first: i64,
    len: u8,
    january: i64,
    next: i64,
}

impl Month {
    /// The bit of a day, the lowest for the first of the month. 0 for a day of
    /// another month.
    fn bit(&self, day: i64) -> u32 {
        let at = day - self.first;
        match (0..i64::from(self.len)).contains(&at) {
            true => 1 << at,
            false => 0,
        }
    }
    /// The bits of all days on a weekday. Day 0 is a Monday.
    fn weekday(&self, weekday: i64) -> u32 {
        const WEEKLY: u32 = 1 | 1 << 7 | 1 << 14 | 1 << 21 | 1 << 28;
        WEEKLY << (weekday - self.first).rem_euclid(7)
    }
    /// The nth weekday from the start or the end of the month, or of the year.
    fn nth(&self, of_year: bool, n: i64, weekday: i64) -> u32 {
        let (first, end) = match of_year {
            true => (self.january, self.next),
            false => (self.first, self.first + i64::from(self.len)),
        };
        self.bit(match n > 0 {
            true => first + (weekday - first).rem_euclid(7) + 7 * (n - 1),
            false => end - 1 - (end - 1 - weekday).rem_euclid(7) + 7 * (n + 1),
        })
    }
}

impl RRule {
    /// What [`dates`](Self::dates) gives, for less work in a month or a year.
    /// Adds the days that it tests to `tested`.
    fn dates_of(&self, anchor: Date, period: Period, tested: &mut i64) -> Vec<i64> {
        if !matches!(self.freq, Monthly | Yearly) {
            return self.dates(anchor, period);
        }
        let from = date(period.start / DAY);
        let (january, next) = (jan(from.y), jan(from.y + 1));
        let mut first = from.day;
        let mut out = Vec::new();
        for month in match self.freq {
            Monthly => from.m..=from.m,
            _ => 1..=12,
        } {
            // The month is one of the twelve.
            let len = days_in_month(from.y, month).unwrap_or(0);
            let year = from.y;
            let part = Month {
                month,
                first,
                len,
                january,
                next,
            };
            first += i64::from(len);
            if !self.months.is_empty() && !self.months.contains(&(month as i8)) {
                continue;
            }
            let mut left = self.candidates(anchor, &part);
            *tested += i64::from(left.count_ones());
            while left != 0 {
                let at = left.trailing_zeros();
                left &= left - 1;
                super::query::effort::end();
                let day = part.first + i64::from(at);
                let d = at as u8 + 1;
                if self.selects(
                    anchor,
                    Date {
                        y: year,
                        m: month,
                        d,
                        day,
                    },
                ) {
                    out.push(day);
                }
            }
        }
        out
    }
    /// Bits of days, among them all that [`selects`](Self::selects) takes.
    fn candidates(&self, anchor: Date, month: &Month) -> u32 {
        let mut all = u32::MAX >> (32 - u32::from(month.len));
        let end = month.first + i64::from(month.len);
        if !self.days.is_empty() {
            all &= self.days.iter().fold(0, |bits, &n| {
                let n = i64::from(n);
                bits | month.bit(if n > 0 { month.first + n - 1 } else { end + n })
            });
        }
        if (1..=SHORT).contains(&self.year_days.len()) {
            all &= self.year_days.iter().fold(0, |bits, &n| {
                let n = i64::from(n);
                bits | month.bit(if n > 0 {
                    month.january + n - 1
                } else {
                    month.next + n
                })
            });
        }
        let of_year = self.freq == Yearly && self.months.is_empty();
        if (1..=SHORT).contains(&self.weekdays.len()) {
            all &= self.weekdays.iter().fold(0, |bits, &(n, weekday)| {
                bits | match n {
                    0 => month.weekday(weekday.into()),
                    n => month.nth(of_year, n.into(), weekday.into()),
                }
            });
        }
        if self.days.is_empty() && self.year_days.is_empty() && self.weekdays.is_empty() {
            // The start gives what the rule leaves out.
            all &= match self.weeks.is_empty() {
                false => month.weekday(anchor.day % 7),
                true if of_year && anchor.m != month.month => 0,
                true => month.bit(month.first + i64::from(anchor.d) - 1),
            };
        }
        all
    }
}

/// The first place of a label at or after `t`, or the length.
fn at_or_after(product: &Product<'_>, t: i64) -> usize {
    let (mut lo, mut hi) = (0, product.len());
    while lo < hi {
        let mid = (lo + hi) / 2;
        if product.label(mid) < t {
            lo = mid + 1;
        } else {
            hi = mid;
        }
    }
    lo
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::query::effort::measure;
    use super::super::RRule;
    use super::*;
    use alloc::{format, string::String};

    /// Numbers of a fixed sequence, below `n`.
    struct Draw(u64);
    impl Draw {
        fn below(&mut self, n: u64) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0 % n
        }
        /// From 1 to `most`, and as often from the end.
        fn signed(&mut self, most: u64) -> i64 {
            let n = self.below(most) as i64 + 1;
            if self.below(2) == 0 {
                n
            } else {
                -n
            }
        }
        /// A part of a rule in one of three cases, seldom with a long list.
        fn part(&mut self, name: &str, mut value: impl FnMut(&mut Self) -> String) -> String {
            if self.below(3) != 0 {
                return String::new();
            }
            let most = if self.below(8) == 0 { 60 } else { 4 };
            let values: Vec<_> = (0..=self.below(most)).map(|_| value(self)).collect();
            format!(";{name}={}", values.join(","))
        }
        fn rule(&mut self) -> String {
            let yearly = self.below(3) != 0;
            let mut rule = String::from(if yearly {
                "FREQ=YEARLY"
            } else {
                "FREQ=MONTHLY"
            });
            rule += &self.part("BYMONTH", |draw| format!("{}", draw.below(12) + 1));
            rule += &self.part("BYMONTHDAY", |draw| format!("{}", draw.signed(31)));
            let mut ordinal = true;
            if yearly {
                rule += &self.part("BYYEARDAY", |draw| format!("{}", draw.signed(366)));
                let weeks = self.part("BYWEEKNO", |draw| format!("{}", draw.signed(53)));
                ordinal = weeks.is_empty();
                rule += &weeks;
            }
            let most = if yearly { 53 } else { 5 };
            rule += &self.part("BYDAY", |draw| {
                let day = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"][draw.below(7) as usize];
                match ordinal && draw.below(3) != 0 {
                    true => format!("{}{day}", draw.signed(most)),
                    false => day.into(),
                }
            });
            rule
        }
    }

    /// The search that leaves days out against the one that tests each, in the
    /// year or month of the start and in later ones.
    #[test]
    fn no_day_is_lost() {
        let mut draw = Draw(0x9e37_79b9_7f4a_7c15);
        let (mut some, mut none) = (0, 0);
        for round in 0..5_000 {
            let text = draw.rule();
            let rule = RRule::parse(&text).unwrap();
            let start = draw.below(9_990 * 365) as i64;
            // Often the last days of a month or a leap day.
            let start = match round % 8 {
                0 => jan(date(start).y / 4 * 4 + 4) + 59,
                1 => jan(date(start).y + 1) - 1,
                _ => start,
            };
            let anchor = date(start);
            let grid = Grid::new(&rule, start * DAY);
            for i in [0, 1, 2, 3, 4, 5, 6, 7, 11, 28] {
                let Some(period) = grid.period(i) else {
                    continue;
                };
                let expected = rule.dates(anchor, period);
                assert_eq!(
                    rule.dates_of(anchor, period, &mut 0),
                    expected,
                    "{text} from {start}"
                );
                match expected.is_empty() {
                    true => none += 1,
                    false => some += 1,
                }
            }
        }
        assert!(some > 10_000 && none > 10_000, "{some} and {none}");
    }

    /// A unit for each period and each day tested. The rule of a real zone tests
    /// the days that it gives and no other.
    #[test]
    fn work_of_a_rule() {
        let work = |rule: &str| {
            let rule = RRule::parse(rule).unwrap();
            let [start, end] = ["20010101T020000", "24001231T235959"].map(|t| t.parse().unwrap());
            measure(|| rule.readings(start, end).count())
        };
        // 400 years.
        assert_eq!(work("FREQ=YEARLY;BYMONTH=3;BYDAY=2SU"), (400, 400 + 400));
        assert_eq!(work("FREQ=YEARLY;BYMONTH=10;BYDAY=-1SU"), (400, 400 + 400));
        assert_eq!(work("FREQ=YEARLY;BYDAY=20MO"), (400, 400 + 400));
        assert_eq!(work("FREQ=YEARLY"), (400, 400 + 400));
        assert_eq!(work("FREQ=MONTHLY;BYMONTHDAY=1"), (4_800, 4_800 + 4_800));
        // One of the seven is a Sunday.
        let sunday = "FREQ=YEARLY;BYMONTH=3;BYMONTHDAY=8,9,10,11,12,13,14;BYDAY=SU";
        assert_eq!(work(sunday), (400, 400 + 400));
        // February 30 is never a day.
        assert_eq!(work("FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30"), (0, 400));
        // A list of more than 31 is no help: every day is tested. 400 years have
        // 146,097 days.
        let days: Vec<_> = (1..=32).map(|n| format!("{n}")).collect();
        let long = format!("FREQ=YEARLY;BYYEARDAY={}", days.join(","));
        assert_eq!(work(&long), (400 * 32, 400 + 146_097));
    }

    /// By the prices: 6 for a year, 1 for a month that is looked at, 2 for a day
    /// that is tested, and 1 for a period that the clock parts leave out.
    #[test]
    fn units_of_a_rule() {
        let [start, end] = ["20010101T020000", "20041231T235959"].map(|t| t.parse().unwrap());
        let units = |rule: &str| {
            let rule = RRule::parse(rule).unwrap();
            let mut all = 0;
            let spend = |units| {
                all += units;
                true
            };
            let n = rule.readings_counted(start, end, spend).count();
            (n, all)
        };
        // Four years, of which 2004 has a leap day.
        assert_eq!(
            units("FREQ=YEARLY;BYMONTH=3;BYDAY=2SU"),
            (4, 4 * (6 + 1 + 2))
        );
        assert_eq!(units("FREQ=YEARLY"), (4, 4 * (6 + 12 + 2)));
        assert_eq!(units("FREQ=MONTHLY"), (48, 48 * (9 + 2)));
        assert_eq!(units("FREQ=DAILY"), (1461, 1461 * 6));
        // One hour of each day, from 02:00 on the first.
        let hourly = (1461, 1461 * 6 + 1460 * 23 + 21);
        assert_eq!(units("FREQ=HOURLY;BYHOUR=2"), hourly);
        // The third year was one too many.
        let rule = RRule::parse("FREQ=YEARLY").unwrap();
        let mut left = 2;
        let spend = |_| {
            left -= 1;
            left >= 0
        };
        assert_eq!(rule.readings_counted(start, end, spend).count(), 2);
    }
}
