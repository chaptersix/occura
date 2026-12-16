use super::{
    calendar::{jan, Date},
    Error, Instant,
};
use crate::days_in_month;
use alloc::{string::String, vec::Vec};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Freq {
    Daily,
    Weekly,
    Monthly,
    Yearly,
}
use Freq::*;

#[derive(Debug, Clone)]
enum Part {
    Frequency(Freq),
    Interval(u32),
    Count(u32),
    Until(Instant),
    Months(Vec<i8>),
    MonthDays(Vec<i8>),
    Weekdays(Vec<(i8, i8)>),
}

/// A validated RECUR value. Anchor compatibility is checked by Schedule.
#[derive(Debug, Clone)]
pub struct RRule {
    original: String,
    pub(super) freq: Freq,
    pub(super) interval: u32,
    pub(super) count: Option<u32>,
    pub(super) until: Option<Instant>,
    months: Vec<i8>,
    days: Vec<i8>,
    weekdays: Vec<(i8, i8)>,
}

fn positive(raw: &str) -> Result<u32, Error> {
    if !raw.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::Invalid("positive integer"));
    }
    raw.parse()
        .ok()
        .filter(|n| (1..=i32::MAX as u32).contains(n))
        .ok_or(Error::Invalid("positive integer"))
}
fn number(raw: &str, max: i8, signed: bool) -> Result<i8, Error> {
    let digits = if signed {
        raw.strip_prefix(['+', '-']).unwrap_or(raw)
    } else {
        raw
    };
    if digits.len() > 2 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Error::Invalid("selector syntax"));
    }
    raw.parse::<i8>()
        .ok()
        .filter(|&n| n != 0 && n >= -max && n <= max)
        .ok_or(Error::Invalid("selector range"))
}
fn weekday(s: &str) -> Result<(i8, i8), Error> {
    if s.len() < 2 {
        return Err(Error::Invalid("weekday"));
    }
    let (n, w) = s.split_at(s.len() - 2);
    let i = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"]
        .iter()
        .position(|&d| d == w)
        .ok_or(Error::Invalid("weekday"))?;
    Ok((
        if n.is_empty() {
            0
        } else {
            number(n, 53, true)?
        },
        i as i8,
    ))
}
fn list<T: Ord>(s: &str, parse: impl Fn(&str) -> Result<T, Error>) -> Result<Vec<T>, Error> {
    let mut items = s.split(',').map(parse).collect::<Result<Vec<_>, _>>()?;
    items.sort_unstable();
    items.dedup();
    Ok(items)
}
fn syntax(text: &str) -> Result<Vec<Part>, Error> {
    if text.len() > 65536 {
        return Err(Error::InputLimit);
    }
    if !text.is_ascii() {
        return Err(Error::Invalid("non-ASCII RECUR"));
    }
    let upper = text.to_ascii_uppercase();
    let mut parts = Vec::new();
    for token in upper.split(';') {
        let (name, v) = token.split_once('=').ok_or(Error::Invalid("rule part"))?;
        if v.is_empty() || name.is_empty() {
            return Err(Error::Invalid("empty part"));
        }
        let p = match name {
            "FREQ" => Part::Frequency(match v {
                "DAILY" => Daily,
                "WEEKLY" => Weekly,
                "MONTHLY" => Monthly,
                "YEARLY" => Yearly,
                "HOURLY" | "MINUTELY" | "SECONDLY" => return Err(Error::Unsupported("frequency")),
                _ => return Err(Error::Invalid("frequency")),
            }),
            "INTERVAL" => Part::Interval(positive(v)?),
            "COUNT" => Part::Count(positive(v)?),
            "UNTIL" => Part::Until(v.parse()?),
            "BYMONTH" => Part::Months(list(v, |x| number(x, 12, false))?),
            "BYMONTHDAY" => Part::MonthDays(list(v, |x| number(x, 31, true))?),
            "BYDAY" => Part::Weekdays(list(v, weekday)?),
            _ => return Err(Error::Unsupported("rule part")),
        };
        if parts
            .iter()
            .any(|prev| core::mem::discriminant(prev) == core::mem::discriminant(&p))
        {
            return Err(Error::Invalid("duplicate part"));
        }
        parts.push(p);
    }
    Ok(parts)
}
impl RRule {
    pub fn source(&self) -> &str {
        &self.original
    }
    pub fn parse(text: &str) -> Result<Self, Error> {
        let parts = syntax(text)?;
        let freq = parts
            .iter()
            .find_map(|p| {
                if let Part::Frequency(f) = p {
                    Some(*f)
                } else {
                    None
                }
            })
            .ok_or(Error::Invalid("missing FREQ"))?;
        let mut r = Self {
            original: text.into(),
            freq,
            interval: 1,
            count: None,
            until: None,
            months: Vec::new(),
            days: Vec::new(),
            weekdays: Vec::new(),
        };
        for p in parts {
            match p {
                Part::Frequency(_) => (),
                Part::Interval(n) => r.interval = n,
                Part::Count(n) => r.count = Some(n),
                Part::Until(t) => r.until = Some(t),
                Part::Months(m) => r.months = m,
                Part::MonthDays(d) => r.days = d,
                Part::Weekdays(w) => r.weekdays = w,
            }
        }
        if r.until.is_some() && r.count.is_some() {
            return Err(Error::Invalid("COUNT with UNTIL"));
        }
        if freq == Weekly && !r.days.is_empty() {
            return Err(Error::Invalid("weekly BYMONTHDAY"));
        }
        if matches!(freq, Daily | Weekly) && r.weekdays.iter().any(|(n, _)| *n != 0) {
            return Err(Error::Invalid("ordinal BYDAY"));
        }
        Ok(r)
    }
    pub(super) fn weekdays_empty(&self) -> bool {
        self.weekdays.is_empty()
    }
    pub(super) fn plain(&self) -> bool {
        self.days.is_empty() && self.weekdays.is_empty() && self.months.is_empty()
    }
    pub(super) fn selects(&self, a: Date, b: Date) -> bool {
        let distance = match self.freq {
            Daily => b.day - a.day,
            Weekly => b.day / 7 - a.day / 7,
            Monthly => i64::from(12 * (b.y - a.y) + i32::from(b.m) - i32::from(a.m)),
            Yearly => i64::from(b.y - a.y),
        };
        if distance % i64::from(self.interval) != 0 {
            return false;
        }
        if !self.months.is_empty() && !self.months.contains(&(b.m as i8)) {
            return false;
        }
        let len = days_in_month(b.y, b.m).unwrap() as i8;
        let d = b.d as i8;
        if !self.days.is_empty() && !self.days.contains(&d) && !self.days.contains(&(d - len - 1)) {
            return false;
        }
        if self.weekdays.is_empty() {
            if self.freq == Weekly {
                return a.day % 7 == b.day % 7;
            }
            if matches!(self.freq, Monthly | Yearly) && self.days.is_empty() {
                return a.d == b.d
                    && (self.freq == Monthly || !self.months.is_empty() || a.m == b.m);
            }
            return true;
        }
        let (left, right) = if self.freq == Yearly && self.months.is_empty() {
            (b.day - jan(b.y), jan(b.y + 1) - 1 - b.day)
        } else {
            (i64::from(d - 1), i64::from(len - d))
        };
        let w = (b.day % 7) as i8;
        [0, (left / 7 + 1) as i8, -((right / 7 + 1) as i8)]
            .iter()
            .any(|&n| self.weekdays.binary_search(&(n, w)).is_ok())
    }
}
