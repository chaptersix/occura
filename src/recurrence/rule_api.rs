//! Reading, building and comparing `RRule` values.
use super::calendar::{date, DAY};
use super::period::Grid;
use super::rule::{self, Freq};
use super::{Error, Instant, LocalDateTime, RRule, Weekday};
use alloc::{string::String, vec::Vec};
use core::fmt::{self, Write};
use core::hash::{Hash, Hasher};

/// The FREQ part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Frequency {
    Secondly,
    Minutely,
    Hourly,
    Daily,
    Weekly,
    Monthly,
    Yearly,
}

impl Frequency {
    fn name(self) -> &'static str {
        match self {
            Self::Secondly => "SECONDLY",
            Self::Minutely => "MINUTELY",
            Self::Hourly => "HOURLY",
            Self::Daily => "DAILY",
            Self::Weekly => "WEEKLY",
            Self::Monthly => "MONTHLY",
            Self::Yearly => "YEARLY",
        }
    }
}

/// One BYDAY value: a weekday, optionally numbered within its month or year.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ByDay {
    /// `-1` is the last such weekday. `None` selects every one.
    pub ordinal: Option<i8>,
    pub weekday: Weekday,
}

impl ByDay {
    /// Every such weekday, as in `MO`.
    pub const fn every(weekday: Weekday) -> Self {
        Self {
            ordinal: None,
            weekday,
        }
    }
    /// A numbered weekday, as in `-1FR`. The builder validates the number.
    pub const fn nth(ordinal: i8, weekday: Weekday) -> Self {
        Self {
            ordinal: Some(ordinal),
            weekday,
        }
    }
}

/// The inclusive UNTIL bound, by value type.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Until {
    /// A DATE-TIME with `Z`.
    Utc(Instant),
    /// A DATE-TIME without `Z`.
    Floating(LocalDateTime),
    /// A DATE. The builder validates the fields.
    Date { year: i32, month: u8, day: u8 },
}

impl RRule {
    /// Start building a rule with this FREQ.
    pub fn builder(frequency: Frequency) -> RRuleBuilder {
        RRuleBuilder {
            frequency,
            interval: None,
            count: None,
            until: None,
            by_month: Vec::new(),
            by_week_no: Vec::new(),
            by_year_day: Vec::new(),
            by_month_day: Vec::new(),
            by_day: Vec::new(),
            by_hour: Vec::new(),
            by_minute: Vec::new(),
            by_second: Vec::new(),
            by_set_pos: Vec::new(),
            week_start: None,
        }
    }
    pub fn frequency(&self) -> Frequency {
        match self.freq {
            Freq::Secondly => Frequency::Secondly,
            Freq::Minutely => Frequency::Minutely,
            Freq::Hourly => Frequency::Hourly,
            Freq::Daily => Frequency::Daily,
            Freq::Weekly => Frequency::Weekly,
            Freq::Monthly => Frequency::Monthly,
            Freq::Yearly => Frequency::Yearly,
        }
    }
    /// INTERVAL, 1 if the rule omits it.
    pub fn interval(&self) -> u32 {
        self.interval
    }
    pub fn count(&self) -> Option<u32> {
        self.count
    }
    pub fn until(&self) -> Option<Until> {
        self.until.map(|bound| match bound {
            rule::Until::Utc(t) => Until::Utc(t),
            rule::Until::Floating(t) => Until::Floating(LocalDateTime(t)),
            rule::Until::Date(t) => {
                let (year, month, day) = LocalDateTime(t).date();
                Until::Date { year, month, day }
            }
        })
    }
    // Each list is sorted and without duplicates. An omitted part is empty.

    /// BYMONTH.
    pub fn by_month(&self) -> &[i8] {
        &self.months
    }
    /// BYWEEKNO.
    pub fn by_week_no(&self) -> &[i8] {
        &self.weeks
    }
    /// BYYEARDAY.
    pub fn by_year_day(&self) -> &[i16] {
        &self.year_days
    }
    /// BYMONTHDAY.
    pub fn by_month_day(&self) -> &[i8] {
        &self.days
    }
    /// BYDAY, ordered by ordinal and then weekday. Unnumbered values sort as
    /// ordinal zero.
    pub fn by_day(&self) -> impl ExactSizeIterator<Item = ByDay> + '_ {
        self.weekdays.iter().map(|&(n, weekday)| ByDay {
            ordinal: (n != 0).then_some(n),
            weekday: Weekday::from_monday(weekday as u8),
        })
    }
    /// BYHOUR. Empty in a rule of a DATE schedule, which ignores it.
    pub fn by_hour(&self) -> &[u8] {
        &self.hours
    }
    /// BYMINUTE. Empty in a rule of a DATE schedule, which ignores it.
    pub fn by_minute(&self) -> &[u8] {
        &self.minutes
    }
    /// BYSECOND. Empty in a rule of a DATE schedule, which ignores it.
    pub fn by_second(&self) -> &[u8] {
        &self.seconds
    }
    /// BYSETPOS.
    pub fn by_set_pos(&self) -> &[i16] {
        &self.positions
    }
    /// The clock readings that the parts of this rule select from `start`
    /// through `end`, both included, in order. COUNT and UNTIL have no effect.
    ///
    /// The parts that the rule leaves out come from `start`, and INTERVAL counts
    /// from the period that holds it, as for a DTSTART. But `start` need not be
    /// one of the readings, which [`Schedule`](super::Schedule) requires.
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
    /// The iterator examines every period from `start` through `end`, also one
    /// without a reading. Choose `end` with that in mind.
    pub fn readings(
        &self,
        start: LocalDateTime,
        end: LocalDateTime,
    ) -> impl Iterator<Item = LocalDateTime> + '_ {
        let (LocalDateTime(seed), LocalDateTime(end)) = (start, end);
        let grid = Grid::new(self, seed);
        let anchor = date(seed / DAY);
        (0..)
            .map_while(move |i| grid.period(i).filter(|period| period.start <= end))
            .filter_map(move |period| {
                let product = self.product(seed, anchor, period)?;
                // Only the first period begins before the start. It can have a
                // year of seconds there, so search for the place of the start.
                let first = match period.start < seed {
                    true => product.at_or_after(seed),
                    false => 0,
                };
                Some((first..product.len()).map(move |i| product.label(i)))
            })
            .flatten()
            .take_while(move |&label| label <= end)
            .map(LocalDateTime)
    }
    /// WKST, Monday if the rule omits it.
    pub fn week_start(&self) -> Weekday {
        Weekday::from_monday(self.wkst as u8)
    }
}

/// Equal rules have the same FREQ, INTERVAL, COUNT, UNTIL, WKST and BY
/// values. Order, case, repeats, signs and written defaults do not matter.
/// Rules that select the same instants through different parts are unequal.
///
/// A rule taken from a DATE schedule compares without the clock parts that
/// DATE ignores. Binding a clone of it to a date-time start restores them
/// from its source text, so two equal rules can then differ.
impl PartialEq for RRule {
    fn eq(&self, other: &Self) -> bool {
        self.parts() == other.parts()
    }
}
impl Eq for RRule {}
impl Hash for RRule {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.parts().hash(state);
    }
}

type Scalars = (u8, u32, Option<u32>, Option<rule::Until>, i8);
type DateParts<'a> = (
    &'a [i8],
    &'a [i8],
    &'a [(i8, i8)],
    &'a [i16],
    &'a [i8],
    &'a [i16],
);
type ClockParts<'a> = (&'a [u8], &'a [u8], &'a [u8]);

impl RRule {
    // Everything that equality covers. A new field must be named here.
    fn parts(&self) -> (Scalars, DateParts<'_>, ClockParts<'_>) {
        let Self {
            original: _,
            date_clocks_ignored: _,
            freq,
            interval,
            count,
            until,
            months,
            days,
            weekdays,
            hours,
            minutes,
            seconds,
            year_days,
            weeks,
            positions,
            wkst,
        } = self;
        (
            (*freq as u8, *interval, *count, *until, *wkst),
            (months, days, weekdays, year_days, weeks, positions),
            (hours, minutes, seconds),
        )
    }
}

/// Parts for a new [`RRule`]. [`build`](Self::build) writes them as RECUR
/// text and parses it, so the builder accepts exactly what [`RRule::parse`]
/// accepts. A later call for the same part replaces the earlier one, and an
/// empty list omits the part.
///
/// ```
/// use occura::recurrence::{ByDay, Frequency, RRule, Weekday};
///
/// let rule = RRule::builder(Frequency::Monthly)
///     .by_day([ByDay::nth(-1, Weekday::Friday)])
///     .count(3)
///     .build()?;
/// assert_eq!(rule.source(), "FREQ=MONTHLY;COUNT=3;BYDAY=-1FR");
/// assert_eq!(rule, RRule::parse("byday=-1fr;freq=monthly;count=3")?);
/// # Ok::<(), occura::recurrence::Error>(())
/// ```
#[derive(Debug, Clone)]
#[must_use]
pub struct RRuleBuilder {
    frequency: Frequency,
    interval: Option<u32>,
    count: Option<u32>,
    until: Option<Until>,
    by_month: Vec<i8>,
    by_week_no: Vec<i8>,
    by_year_day: Vec<i16>,
    by_month_day: Vec<i8>,
    by_day: Vec<ByDay>,
    by_hour: Vec<u8>,
    by_minute: Vec<u8>,
    by_second: Vec<u8>,
    by_set_pos: Vec<i16>,
    week_start: Option<Weekday>,
}

impl RRuleBuilder {
    pub fn interval(mut self, interval: u32) -> Self {
        self.interval = Some(interval);
        self
    }
    pub fn count(mut self, count: u32) -> Self {
        self.count = Some(count);
        self
    }
    pub fn until(mut self, until: Until) -> Self {
        self.until = Some(until);
        self
    }
    pub fn by_month(mut self, values: &[i8]) -> Self {
        self.by_month = values.into();
        self
    }
    pub fn by_week_no(mut self, values: &[i8]) -> Self {
        self.by_week_no = values.into();
        self
    }
    pub fn by_year_day(mut self, values: &[i16]) -> Self {
        self.by_year_day = values.into();
        self
    }
    pub fn by_month_day(mut self, values: &[i8]) -> Self {
        self.by_month_day = values.into();
        self
    }
    pub fn by_day(mut self, values: impl IntoIterator<Item = ByDay>) -> Self {
        self.by_day = values.into_iter().collect();
        self
    }
    pub fn by_hour(mut self, values: &[u8]) -> Self {
        self.by_hour = values.into();
        self
    }
    pub fn by_minute(mut self, values: &[u8]) -> Self {
        self.by_minute = values.into();
        self
    }
    pub fn by_second(mut self, values: &[u8]) -> Self {
        self.by_second = values.into();
        self
    }
    pub fn by_set_pos(mut self, values: &[i16]) -> Self {
        self.by_set_pos = values.into();
        self
    }
    pub fn week_start(mut self, weekday: Weekday) -> Self {
        self.week_start = Some(weekday);
        self
    }
    /// Validate the parts.
    ///
    /// # Errors
    ///
    /// The error that [`RRule::parse`] returns for [`source`](RRule::source)
    /// of the rule that would have been built.
    pub fn build(&self) -> Result<RRule, Error> {
        RRule::parse(&self.text())
    }

    // Canonical RECUR text. `source` of a built rule is this text.
    fn text(&self) -> String {
        let mut out = String::from("FREQ=");
        out.push_str(self.frequency.name());
        // Writing to a String cannot fail.
        if let Some(n) = self.interval {
            let _ = write!(out, ";INTERVAL={n}");
        }
        if let Some(n) = self.count {
            let _ = write!(out, ";COUNT={n}");
        }
        match self.until {
            None => (),
            Some(Until::Utc(t)) => {
                let _ = write!(out, ";UNTIL={t}");
            }
            Some(Until::Floating(t)) => {
                let _ = write!(out, ";UNTIL={t}");
            }
            Some(Until::Date { year, month, day }) => {
                let _ = write!(out, ";UNTIL={year:04}{month:02}{day:02}");
            }
        }
        list(&mut out, "BYMONTH", &self.by_month);
        list(&mut out, "BYWEEKNO", &self.by_week_no);
        list(&mut out, "BYYEARDAY", &self.by_year_day);
        list(&mut out, "BYMONTHDAY", &self.by_month_day);
        list(&mut out, "BYDAY", &self.by_day);
        list(&mut out, "BYHOUR", &self.by_hour);
        list(&mut out, "BYMINUTE", &self.by_minute);
        list(&mut out, "BYSECOND", &self.by_second);
        list(&mut out, "BYSETPOS", &self.by_set_pos);
        if let Some(day) = self.week_start {
            let _ = write!(out, ";WKST={}", day.name());
        }
        out
    }
}

impl fmt::Display for ByDay {
    /// The RECUR spelling, such as `-1FR`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if let Some(n) = self.ordinal {
            write!(f, "{n}")?;
        }
        f.write_str(self.weekday.name())
    }
}

fn list<T: fmt::Display>(out: &mut String, name: &str, values: &[T]) {
    let mut separator = '=';
    if !values.is_empty() {
        out.push(';');
        out.push_str(name);
    }
    for value in values {
        let _ = write!(out, "{separator}{value}");
        separator = ',';
    }
}
