//! Normalized cron fields and the civil-label search shared by all dialects.
use super::super::calendar::{date, days_before_month, jan, DAY, END};
use super::super::Error;
use crate::days_in_month;

/// Gregorian years repeat weekdays and month lengths every 146,097 days.
pub(super) const CYCLE: i64 = 146_097 * DAY;

/// Day-of-month selection. `days` uses bits 1..=31.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(in crate::recurrence) struct Dom {
    pub days: u32,
    /// `L-n`: the day `n` days before the last day (0 for `L`).
    pub last: Option<u8>,
    /// `LW`: the last weekday of the month.
    pub last_weekday: bool,
    /// `nW`: the weekday nearest day `n`, within the month.
    pub nearest: Option<u8>,
}

/// Day-of-week selection. `days` uses bits 0..=6 with 0 = Sunday.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(in crate::recurrence) struct Dow {
    pub days: u8,
    /// `nL`: the last such weekday of the month.
    pub last: Option<u8>,
    /// `n#k`: the `k`-th such weekday of the month.
    pub nth: Option<(u8, u8)>,
}

/// How the month, day-of-month and day-of-week predicates combine.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(in crate::recurrence) enum DayRule {
    /// month ∧ dom ∧ dow
    All,
    /// month ∧ (dom ∨ dow)
    Either,
    /// (month ∧ dom) ∨ dow, the literal POSIX reading.
    Posix,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(in crate::recurrence) struct Fields {
    pub seconds: u64,
    pub minutes: u64,
    pub hours: u32,
    /// Bits 1..=12.
    pub months: u16,
    /// Bits for years 1970..=2199, or every year when absent.
    pub years: Option<[u64; 4]>,
    pub dom: Dom,
    pub dow: Dow,
    pub rule: DayRule,
}

pub(in crate::recurrence) const FIRST_YEAR: i32 = 1970;
pub(super) const LAST_YEAR: i32 = 2199;

/// Weekday with 0 = Sunday. Day 0 of the civil axis is Monday 0001-01-01.
pub(super) fn weekday(day: i64) -> u8 {
    ((day + 1).rem_euclid(7)) as u8
}

fn month_length(y: i32, m: u8) -> u8 {
    match days_in_month(y, m) {
        Ok(n) => n,
        Err(_) => unreachable!("validated month"),
    }
}

impl Dom {
    fn matches(&self, y: i32, m: u8, d: u8, wd: u8) -> bool {
        if self.days & (1 << d) != 0 {
            return true;
        }
        let len = month_length(y, m);
        if self.last.is_some_and(|n| n < len && d == len - n) {
            return true;
        }
        // Weekday of day `x` of this month, given the weekday of day `d`.
        let wd_of = |x: u8| ((i32::from(wd) + i32::from(x) - i32::from(d)).rem_euclid(7)) as u8;
        if self.last_weekday {
            let target = match wd_of(len) {
                6 => len - 1,
                0 => len - 2,
                _ => len,
            };
            if d == target {
                return true;
            }
        }
        if let Some(n) = self.nearest.filter(|&n| n <= len) {
            let target = match wd_of(n) {
                6 if n == 1 => 3,
                6 => n - 1,
                0 if n == len => n - 2,
                0 => n + 1,
                _ => n,
            };
            if d == target {
                return true;
            }
        }
        false
    }
}

impl Dow {
    fn matches(&self, y: i32, m: u8, d: u8, wd: u8) -> bool {
        if self.days & (1 << wd) != 0 {
            return true;
        }
        if self
            .last
            .is_some_and(|w| w == wd && d + 7 > month_length(y, m))
        {
            return true;
        }
        self.nth
            .is_some_and(|(w, k)| w == wd && (d - 1) / 7 + 1 == k)
    }
}

impl Fields {
    fn year_ok(&self, y: i32) -> bool {
        match &self.years {
            None => true,
            Some(bits) => {
                (FIRST_YEAR..=LAST_YEAR).contains(&y) && {
                    let i = (y - FIRST_YEAR) as usize;
                    bits[i / 64] & (1 << (i % 64)) != 0
                }
            }
        }
    }
    fn month_ok(&self, m: u8) -> bool {
        self.months & (1 << m) != 0
    }
    /// The day predicate for a valid civil date.
    pub(super) fn day_ok(&self, y: i32, m: u8, d: u8, wd: u8) -> bool {
        let month = self.month_ok(m);
        let dom = || self.dom.matches(y, m, d, wd);
        let dow = || self.dow.matches(y, m, d, wd);
        match self.rule {
            DayRule::All => month && dom() && dow(),
            DayRule::Either => month && (dom() || dow()),
            DayRule::Posix => (month && dom()) || dow(),
        }
    }
    /// Least second of day at or after `sod` in the clock fields.
    fn time_at_or_after(&self, sod: i64) -> Option<i64> {
        let (h0, m0, s0) = (
            (sod / 3600) as u32,
            (sod / 60 % 60) as u32,
            (sod % 60) as u32,
        );
        let mut h = next_bit(u64::from(self.hours), h0)?;
        loop {
            let mut minute = next_bit(self.minutes, if h == h0 { m0 } else { 0 });
            while let Some(m) = minute {
                let s_from = if h == h0 && m == m0 { s0 } else { 0 };
                if let Some(s) = next_bit(self.seconds, s_from) {
                    return Some(i64::from(h * 3600 + m * 60 + s));
                }
                minute = next_bit(self.minutes, m + 1);
            }
            h = next_bit(u64::from(self.hours), h + 1)?;
        }
    }
    /// Greatest second of day at or before `sod` in the clock fields.
    fn time_at_or_before(&self, sod: i64) -> Option<i64> {
        let (h0, m0, s0) = (
            (sod / 3600) as u32,
            (sod / 60 % 60) as u32,
            (sod % 60) as u32,
        );
        let mut h = previous_bit(u64::from(self.hours), h0)?;
        loop {
            let mut minute = previous_bit(self.minutes, if h == h0 { m0 } else { 59 });
            while let Some(m) = minute {
                let s_from = if h == h0 && m == m0 { s0 } else { 59 };
                if let Some(s) = previous_bit(self.seconds, s_from) {
                    return Some(i64::from(h * 3600 + m * 60 + s));
                }
                minute = m.checked_sub(1).and_then(|m| previous_bit(self.minutes, m));
            }
            h = previous_bit(u64::from(self.hours), h.checked_sub(1)?)?;
        }
    }
    pub(in crate::recurrence) fn matches(&self, label: i64) -> bool {
        let d = date(label.div_euclid(DAY));
        let sod = label.rem_euclid(DAY);
        self.year_ok(d.y)
            && self.day_ok(d.y, d.m, d.d, weekday(d.day))
            && self.time_at_or_after(sod) == Some(sod)
    }

    /// Least matching label in `[from, limit)`. Charges one unit for each
    /// rejected year, rejected month, inspected day and inspected time of
    /// day. Without a year field the search ends one Gregorian cycle after
    /// `from`, since nothing can match later if nothing matched by then.
    pub(super) fn search(
        &self,
        from: i64,
        limit: i64,
        work: &mut usize,
    ) -> Result<Option<i64>, Error> {
        let (at, found) = self.seek(from, limit, work)?;
        Ok((found && at < limit).then_some(at))
    }
    /// Where [`Self::search`] stops, and whether that is a label. There is none
    /// between `from` and it. It can lie past `limit`: a later search from there
    /// does not charge for the same day again. If it is before `limit` and no
    /// label, none follows.
    pub(super) fn seek(
        &self,
        from: i64,
        limit: i64,
        work: &mut usize,
    ) -> Result<(i64, bool), Error> {
        let mut charge = |units| {
            *work = work.checked_sub(units).ok_or(Error::BudgetExceeded)?;
            Ok::<(), Error>(())
        };
        let mut limit = limit.min(END);
        if self.years.is_none() {
            limit = limit.min(from.saturating_add(CYCLE));
        }
        let mut t = from.max(0);
        while t < limit {
            let day = t / DAY;
            let d = date(day);
            if !self.year_ok(d.y) {
                let next = self.next_year_start(d.y).unwrap_or(END).min(limit);
                // Bill every rejected year touched, including partial years,
                // without walking the intervening civil dates.
                let last = date((next - 1) / DAY).y;
                charge((last - d.y + 1) as usize)?;
                t = next;
                continue;
            }
            if self.rule != DayRule::Posix && !self.month_ok(d.m) {
                charge(1)?;
                t = if d.m == 12 {
                    jan(d.y + 1) * DAY
                } else {
                    (jan(d.y) + days_before_month(d.y, d.m + 1)) * DAY
                };
                continue;
            }
            charge(1)?;
            if !self.day_ok(d.y, d.m, d.d, weekday(day)) {
                t = (day + 1) * DAY;
                continue;
            }
            charge(1)?;
            match self.time_at_or_after(t - day * DAY) {
                Some(sod) => return Ok((day * DAY + sod, true)),
                None => t = (day + 1) * DAY,
            }
        }
        Ok((t, false))
    }
    /// Greatest matching label in `[floor, below)`, the mirror of `search`
    /// with the same charges. Without a year field the search ends one
    /// Gregorian cycle before `below`.
    pub(super) fn search_back(
        &self,
        floor: i64,
        below: i64,
        work: &mut usize,
    ) -> Result<Option<i64>, Error> {
        let mut charge = |units| {
            *work = work.checked_sub(units).ok_or(Error::BudgetExceeded)?;
            Ok::<(), Error>(())
        };
        let mut below = below.min(END);
        let mut floor = floor.max(0);
        if self.years.is_none() {
            floor = floor.max(below.saturating_sub(CYCLE));
        }
        while below > floor {
            let last = below - 1;
            let day = last / DAY;
            let d = date(day);
            if !self.year_ok(d.y) {
                let end = self.previous_year_end(d.y).unwrap_or(0).max(floor);
                // Bill every rejected year touched, as `search` does.
                let first = date(end / DAY).y;
                charge((d.y - first + 1) as usize)?;
                below = end;
                continue;
            }
            if self.rule != DayRule::Posix && !self.month_ok(d.m) {
                charge(1)?;
                below = (day - i64::from(d.d) + 1) * DAY;
                continue;
            }
            charge(1)?;
            if self.day_ok(d.y, d.m, d.d, weekday(day)) {
                charge(1)?;
                if let Some(sod) = self.time_at_or_before(last - day * DAY) {
                    let label = day * DAY + sod;
                    return Ok((label >= floor).then_some(label));
                }
            }
            below = day * DAY;
        }
        Ok(None)
    }
    fn next_year_start(&self, y: i32) -> Option<i64> {
        let first = (y + 1).max(FIRST_YEAR);
        (first..=LAST_YEAR)
            .find(|&n| self.year_ok(n))
            .map(|n| jan(n) * DAY)
    }
    /// The first label after the last selected year before `y`.
    fn previous_year_end(&self, y: i32) -> Option<i64> {
        let last = (y - 1).min(LAST_YEAR);
        (FIRST_YEAR..=last)
            .rev()
            .find(|&n| self.year_ok(n))
            .map(|n| jan(n + 1) * DAY)
    }
}

/// Least set bit at or above `from`.
fn next_bit(mask: u64, from: u32) -> Option<u32> {
    if from >= 64 {
        return None;
    }
    let rest = mask >> from;
    (rest != 0).then(|| from + rest.trailing_zeros())
}

/// Greatest set bit at or below `from`, which is at most 63.
fn previous_bit(mask: u64, from: u32) -> Option<u32> {
    (mask & (u64::MAX >> (63 - from))).checked_ilog2()
}
