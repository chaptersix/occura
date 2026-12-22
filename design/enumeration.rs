//! Slow civil oracle for generated, validated, small rules. No Occura calls.
use chrono::{Datelike, Days, Months, NaiveDate, NaiveDateTime, TimeDelta, Timelike};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Frequency {
    Secondly,
    Minutely,
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}
use Frequency::*;

#[derive(Debug)]
pub struct Rule {
    pub freq: Frequency,
    pub interval: u32,
    pub wkst: u32,
    pub months: Vec<u32>,
    pub weeks: Vec<i32>,
    pub year_days: Vec<i32>,
    pub month_days: Vec<i32>,
    pub weekdays: Vec<(i32, u32)>,
    pub hours: Vec<u32>,
    pub minutes: Vec<u32>,
    pub seconds: Vec<u32>,
    pub positions: Vec<i32>,
}

fn signed(values: &[i32], ordinal: i32, size: i32) -> bool {
    values.is_empty() || values.contains(&ordinal) || values.contains(&(ordinal - size - 1))
}

fn weekday(d: NaiveDate) -> u32 {
    d.weekday().num_days_from_monday()
}

fn first(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap()
}
fn january(d: NaiveDate) -> NaiveDate {
    d.with_ordinal(1).unwrap()
}

impl Rule {
    pub fn new(freq: Frequency) -> Self {
        Self {
            freq,
            interval: 1,
            wkst: 0,
            months: vec![],
            weeks: vec![],
            year_days: vec![],
            month_days: vec![],
            weekdays: vec![],
            hours: vec![],
            minutes: vec![],
            seconds: vec![],
            positions: vec![],
        }
    }

    fn day(&self, seed: NaiveDate, d: NaiveDate) -> bool {
        let month_end = first(d) + Months::new(1) - Days::new(1);
        let year_end = january(d) + Months::new(12) - Days::new(1);
        if !(self.months.is_empty() || self.months.contains(&d.month()))
            || !signed(&self.month_days, d.day() as i32, month_end.day() as i32)
            || !signed(
                &self.year_days,
                d.ordinal() as i32,
                year_end.ordinal() as i32,
            )
        {
            return false;
        }
        if !self.weeks.is_empty() {
            let fourth = d - Days::new(((weekday(d) + 7 - self.wkst) % 7).into()) + Days::new(3);
            let last = january(fourth) + Months::new(12) - Days::new(1);
            let forward = 1 + fourth.ordinal0() as i32 / 7;
            let backward = -1 - (last - fourth).num_days() as i32 / 7;
            if !self.weeks.contains(&forward) && !self.weeks.contains(&backward) {
                return false;
            }
        }
        if self.weekdays.is_empty() {
            return match self.freq {
                Weekly => weekday(d) == weekday(seed),
                Yearly
                    if !self.weeks.is_empty()
                        && self.month_days.is_empty()
                        && self.year_days.is_empty() =>
                {
                    weekday(d) == weekday(seed)
                }
                Monthly | Yearly
                    if self.month_days.is_empty()
                        && self.year_days.is_empty()
                        && self.weeks.is_empty() =>
                {
                    d.day() == seed.day()
                        && (self.freq == Monthly
                            || !self.months.is_empty()
                            || d.month() == seed.month())
                }
                _ => true,
            };
        }
        self.weekdays.iter().any(|&(n, w)| {
            if weekday(d) != w {
                return false;
            }
            if n == 0 {
                return true;
            }
            let (lo, hi) = if self.freq == Yearly && self.months.is_empty() {
                (january(d), year_end)
            } else {
                (first(d), month_end)
            };
            let matches: Vec<_> = lo
                .iter_days()
                .take_while(|x| *x <= hi)
                .filter(|x| weekday(*x) == w)
                .collect();
            let rank = matches.iter().position(|x| *x == d).unwrap() + 1;
            signed(&[n], rank as i32, matches.len() as i32)
        })
    }

    /// Whether one clock reading passes every BY part. For a sub-daily
    /// rule without finer parts, whose period holds this reading alone.
    pub fn admits(&self, x: NaiveDateTime) -> bool {
        let clock = |values: &[u32], v| values.is_empty() || values.contains(&v);
        self.day(x.date(), x.date())
            && clock(&self.hours, x.hour())
            && clock(&self.minutes, x.minute())
            && clock(&self.seconds, x.second())
            && signed(&self.positions, 1, 1)
    }

    fn start(&self, seed: NaiveDateTime) -> NaiveDateTime {
        let d = seed.date();
        let date = match self.freq {
            Secondly => return seed,
            Minutely => return seed.with_second(0).unwrap(),
            Hourly => return d.and_hms_opt(seed.hour(), 0, 0).unwrap(),
            Daily => d,
            Weekly => d - Days::new(((weekday(d) + 7 - self.wkst) % 7).into()),
            Monthly => first(d),
            Yearly => january(d),
        };
        date.and_hms_opt(0, 0, 0).unwrap()
    }

    fn advance(&self, start: NaiveDateTime, n: u32) -> NaiveDateTime {
        let k = i64::from(n);
        match self.freq {
            Secondly => start + TimeDelta::seconds(k),
            Minutely => start + TimeDelta::minutes(k),
            Hourly => start + TimeDelta::hours(k),
            Daily => start + TimeDelta::days(k),
            Weekly => start + TimeDelta::weeks(k),
            Monthly => start + Months::new(n),
            Yearly => start + Months::new(12 * n),
        }
    }

    pub fn enumerate(
        &self,
        seed: NaiveDateTime,
        through: NaiveDateTime,
        max_periods: usize,
    ) -> Result<Vec<NaiveDateTime>, &'static str> {
        let mut result = Vec::new();
        let mut start = self.start(seed);
        for _ in 0..max_periods {
            if start > through {
                break;
            }
            let end = self.advance(start, 1);
            let field = |width, values: &[u32], inherited, current, expand| {
                (0..width)
                    .filter(|&v| {
                        (expand || v == current)
                            && if values.is_empty() {
                                !expand || v == inherited
                            } else {
                                values.contains(&v)
                            }
                    })
                    .collect::<Vec<_>>()
            };
            let hours = field(
                24,
                &self.hours,
                seed.hour(),
                start.hour(),
                !matches!(self.freq, Secondly | Minutely | Hourly),
            );
            let minutes = field(
                60,
                &self.minutes,
                seed.minute(),
                start.minute(),
                !matches!(self.freq, Secondly | Minutely),
            );
            let seconds = field(
                60,
                &self.seconds,
                seed.second(),
                start.second(),
                self.freq != Secondly,
            );
            let mut all = Vec::new();
            let last = (end - TimeDelta::seconds(1)).date();
            for date in start.date().iter_days().take_while(|d| *d <= last) {
                if !self.day(seed.date(), date) {
                    continue;
                }
                for &h in &hours {
                    for &m in &minutes {
                        for &s in &seconds {
                            all.push(date.and_hms_opt(h, m, s).unwrap());
                        }
                    }
                }
            }
            for (i, &x) in all.iter().enumerate() {
                if signed(&self.positions, i as i32 + 1, all.len() as i32)
                    && seed <= x
                    && x <= through
                {
                    result.push(x);
                }
            }
            start = self.advance(start, self.interval);
        }
        if start <= through {
            return Err("reference period limit");
        }
        Ok(result)
    }
}
