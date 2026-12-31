//! Reading, building and comparing `Schedule` values, and the types that the
//! format accessors share.
use super::{
    length::{End, Periods},
    query::utc,
    Basis, Error, Instant, Length, LocalDateTime, RRule, Reason, Schedule,
};
use alloc::{borrow::Cow, string::String, vec::Vec};
use core::fmt::Write;
use core::hash::{Hash, Hasher};

/// A day of the week.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Weekday {
    Monday,
    Tuesday,
    Wednesday,
    Thursday,
    Friday,
    Saturday,
    Sunday,
}

impl Weekday {
    pub(super) const ALL: [Self; 7] = [
        Self::Monday,
        Self::Tuesday,
        Self::Wednesday,
        Self::Thursday,
        Self::Friday,
        Self::Saturday,
        Self::Sunday,
    ];
    /// `day` counts from Monday and is below 7.
    pub(super) fn from_monday(day: u8) -> Self {
        Self::ALL[usize::from(day)]
    }
    /// The two-letter RECUR name.
    pub(super) fn name(self) -> &'static str {
        ["MO", "TU", "WE", "TH", "FR", "SA", "SU"][self as usize]
    }
}

impl Schedule {
    /// Start building a schedule. `start` is DTSTART as written: the UTC
    /// reading for [`Basis::Utc`], the local reading for a zoned or floating
    /// basis, and midnight of the day for [`Basis::Date`].
    pub fn builder(basis: Basis, start: LocalDateTime) -> ScheduleBuilder {
        ScheduleBuilder {
            basis,
            start,
            rule: None,
            additions: Vec::new(),
            exceptions: Vec::new(),
        }
    }
    /// DTSTART, read as [`basis`](Self::basis) says. `None` only for the
    /// empty schedule.
    pub fn start(&self) -> Option<LocalDateTime> {
        self.start.map(LocalDateTime)
    }
    /// The RDATE values that are read as [`basis`](Self::basis) says, in the
    /// order written and with any repeats. The others are in
    /// [`utc_additions`](Self::utc_additions) and [`periods`](Self::periods).
    /// Each call copies the values.
    pub fn additions(&self) -> impl ExactSizeIterator<Item = LocalDateTime> + '_ {
        let plain = self.plain().filter(|&t| t >= 0).map(LocalDateTime);
        plain.collect::<Vec<_>>().into_iter()
    }
    /// The EXDATE values, like [`additions`](Self::additions). The others are in
    /// [`utc_exceptions`](Self::utc_exceptions). Each call copies the values.
    pub fn exceptions(&self) -> impl ExactSizeIterator<Item = LocalDateTime> + '_ {
        let dates = self.exceptions.iter().copied().filter(|&t| t >= 0);
        dates.map(LocalDateTime).collect::<Vec<_>>().into_iter()
    }
    /// The RDATE values in UTC of a schedule whose DTSTART has a TZID, in the
    /// order written and with any repeats. In a schedule with a UTC start every
    /// value is one of [`additions`](Self::additions).
    pub fn utc_additions(&self) -> impl Iterator<Item = Instant> + '_ {
        self.plain().filter(|&t| t < 0).map(|t| Instant(utc(t)))
    }
    /// The EXDATE values in UTC of a schedule whose DTSTART has a TZID, like
    /// [`utc_additions`](Self::utc_additions).
    pub fn utc_exceptions(&self) -> impl Iterator<Item = Instant> + '_ {
        let dates = self.exceptions.iter().copied().filter(|&t| t < 0);
        dates.map(|t| Instant(utc(t)))
    }
    /// The values of each RDATE with `VALUE=PERIOD`, in the order written and
    /// with any repeats.
    pub fn periods(&self) -> impl ExactSizeIterator<Item = Period> + '_ {
        self.written().iter().map(|&(place, end)| {
            let start = self.additions[place];
            Period {
                start: LocalDateTime(if start < 0 { utc(start) } else { start }),
                end: match end {
                    End::At(t) => PeriodEnd::At(LocalDateTime(t)),
                    End::After(span) => PeriodEnd::After(span.length()),
                },
                utc: start < 0 || self.basis == Basis::Utc,
            }
        })
    }

    /// The TZID of a DTEND that is not that of DTSTART. Compile such a schedule
    /// with [`compile_zones`](Self::compile_zones), which takes both zones. `None`
    /// also for a DTEND in UTC, which needs no zone.
    pub fn end_zone(&self) -> Option<&str> {
        match self.end.as_deref()?.basis.as_ref()? {
            Basis::Zoned(name) => Some(name),
            _ => None,
        }
    }

    pub(super) fn ends_of_periods(&self) -> Option<&Periods> {
        self.periods.as_deref()
    }
    /// The place of each period in the additions, and its end.
    fn written(&self) -> &[(usize, End)] {
        self.ends_of_periods()
            .map_or(&[], |periods| &periods.written)
    }
    /// The additions that are no periods.
    fn plain(&self) -> impl Iterator<Item = i64> + '_ {
        let mut periods = self.written().iter().map(|&(place, _)| place).peekable();
        let dates = self.additions.iter().enumerate();
        dates.filter_map(move |(i, &t)| periods.next_if_eq(&i).is_none().then_some(t))
    }
    /// The periods as a set of starts with their ends.
    fn period_set(&self) -> Vec<(i64, End)> {
        let dates = self.written().iter();
        let mut set: Vec<_> = dates.map(|&(i, end)| (self.additions[i], end)).collect();
        set.sort_unstable();
        set.dedup();
        set
    }
}

/// One value of an RDATE with `VALUE=PERIOD`: a start with a length of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Period {
    /// The start as written: the UTC reading if [`utc`](Self::utc) is set, and
    /// otherwise the reading that [`Schedule::basis`] names.
    pub start: LocalDateTime,
    pub end: PeriodEnd,
    /// Whether the period is in UTC. It can be when DTSTART has a TZID.
    pub utc: bool,
}
/// The end of a [`Period`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum PeriodEnd {
    /// A date-time, read as the start is.
    At(LocalDateTime),
    /// A duration.
    After(Length),
}

// RDATE and EXDATE are sets. Borrow when they were written in order.
fn set(values: &[i64]) -> Cow<'_, [i64]> {
    if values.windows(2).all(|pair| pair[0] < pair[1]) {
        return Cow::Borrowed(values);
    }
    let mut sorted = values.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    Cow::Owned(sorted)
}

/// Equal schedules have the same basis, DTSTART, rule, sets of RDATE and
/// EXDATE values, and DTEND or DURATION. Layout, property order and the order or
/// repetition of dates do not matter. Periods are equal if their starts are
/// written alike and their ends are equal date-times or equal lengths. A value in
/// UTC and one with a TZID are unequal. Schedules with the same occurrences but different parts,
/// such as an EXDATE that excludes nothing, or a DTEND in place of a DURATION
/// of the same length, are unequal. TZID names are compared as written. Use
/// equality to see whether a schedule changed, not to find schedules that
/// behave alike.
impl PartialEq for Schedule {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            source: _,
            basis,
            start,
            rule,
            additions,
            exceptions,
            periods,
            end,
        } = self;
        *basis == other.basis
            && *start == other.start
            && *rule == other.rule
            && match (periods, &other.periods) {
                (None, None) => set(additions) == set(&other.additions),
                _ => {
                    let plain = |s: &Self| set(&s.plain().collect::<Vec<_>>()).into_owned();
                    plain(self) == plain(other) && self.period_set() == other.period_set()
                }
            }
            && set(exceptions) == set(&other.exceptions)
            && *end == other.end
    }
}
impl Eq for Schedule {}
impl Hash for Schedule {
    fn hash<H: Hasher>(&self, state: &mut H) {
        let Self {
            source: _,
            basis,
            start,
            rule,
            additions,
            exceptions,
            periods,
            end,
        } = self;
        basis.hash(state);
        start.hash(state);
        rule.hash(state);
        // An equal schedule has the same starts, also as periods.
        set(additions).hash(state);
        periods.is_some().hash(state);
        set(exceptions).hash(state);
        end.hash(state);
    }
}

/// Parts for a new [`Schedule`]. [`build`](Self::build) writes them as a
/// fragment and parses it, so the builder accepts exactly what
/// [`Schedule::parse`] accepts. Dates are read as the basis says.
///
/// ```
/// use occura::recurrence::{Basis, Frequency, LocalDateTime, RRule, Schedule};
///
/// let start = LocalDateTime::new(2025, 1, 6, 9, 0, 0)?;
/// let schedule = Schedule::builder(Basis::Utc, start)
///     .rule(RRule::builder(Frequency::Daily).count(3).build()?)
///     .exceptions([LocalDateTime::new(2025, 1, 7, 9, 0, 0)?])
///     .build()?;
/// assert_eq!(
///     schedule.source(),
///     "DTSTART:20250106T090000Z\r\nRRULE:FREQ=DAILY;COUNT=3\r\nEXDATE:20250107T090000Z\r\n"
/// );
/// # Ok::<(), occura::recurrence::Error>(())
/// ```
#[derive(Debug, Clone)]
#[must_use]
pub struct ScheduleBuilder {
    basis: Basis,
    start: LocalDateTime,
    rule: Option<RRule>,
    additions: Vec<LocalDateTime>,
    exceptions: Vec<LocalDateTime>,
}

impl ScheduleBuilder {
    /// The RRULE. Its source text is written into the fragment.
    pub fn rule(mut self, rule: RRule) -> Self {
        self.rule = Some(rule);
        self
    }
    /// Replace the RDATE values.
    pub fn additions(mut self, values: impl IntoIterator<Item = LocalDateTime>) -> Self {
        self.additions = values.into_iter().collect();
        self
    }
    /// Replace the EXDATE values.
    pub fn exceptions(mut self, values: impl IntoIterator<Item = LocalDateTime>) -> Self {
        self.exceptions = values.into_iter().collect();
        self
    }
    /// Validate the parts.
    ///
    /// # Errors
    ///
    /// The error that [`Schedule::parse`] returns for the fragment. A TZID
    /// that holds a double quote or a line feed cannot be written, and is
    /// `Error::Invalid` with [`Reason::Tzid`].
    pub fn build(&self) -> Result<Schedule, Error> {
        if matches!(&self.basis, Basis::Zoned(id) if id.contains(['"', '\n'])) {
            return Err(Error::Invalid(Reason::Tzid));
        }
        Schedule::parse(&self.text())
    }

    fn text(&self) -> String {
        let mut out = String::new();
        self.line(&mut out, "DTSTART", &[self.start]);
        if let Some(rule) = &self.rule {
            // Writing to a String cannot fail.
            let _ = write!(out, "RRULE:{}\r\n", rule.source());
        }
        self.line(&mut out, "RDATE", &self.additions);
        self.line(&mut out, "EXDATE", &self.exceptions);
        out
    }

    fn line(&self, out: &mut String, name: &str, values: &[LocalDateTime]) {
        if values.is_empty() {
            return;
        }
        out.push_str(name);
        match &self.basis {
            Basis::Zoned(id) if id.contains([':', ';']) => {
                let _ = write!(out, ";TZID=\"{id}\"");
            }
            Basis::Zoned(id) => {
                let _ = write!(out, ";TZID={id}");
            }
            Basis::Date => out.push_str(";VALUE=DATE"),
            Basis::Utc | Basis::Floating => (),
        }
        let mut separator = ':';
        for &value in values {
            out.push(separator);
            separator = ',';
            // A time of day stays in a DATE, so that parsing refuses it.
            if self.basis == Basis::Date && value.time() == (0, 0, 0) {
                let (year, month, day) = value.date();
                let _ = write!(out, "{year:04}{month:02}{day:02}");
            } else {
                let _ = write!(out, "{value}");
            }
            if self.basis == Basis::Utc {
                out.push('Z');
            }
        }
        out.push_str("\r\n");
    }
}
