//! Reading, building and comparing `Schedule` values, and the types that the
//! format accessors share.
use super::{Basis, Error, LocalDateTime, RRule, Reason, Schedule};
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
    /// The RDATE values, read as [`basis`](Self::basis) says, in the order
    /// written and with any repeats.
    pub fn additions(&self) -> impl ExactSizeIterator<Item = LocalDateTime> + '_ {
        self.additions.iter().copied().map(LocalDateTime)
    }
    /// The EXDATE values, like [`additions`](Self::additions).
    pub fn exceptions(&self) -> impl ExactSizeIterator<Item = LocalDateTime> + '_ {
        self.exceptions.iter().copied().map(LocalDateTime)
    }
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
/// EXDATE values, and DTEND or DURATION. Layout, property order and the order or repetition of dates
/// do not matter. Schedules with the same occurrences but different parts,
/// such as an EXDATE that excludes nothing, or a DTEND in place of a DURATION
/// of the same length, are unequal. TZID names are compared as written.
impl PartialEq for Schedule {
    fn eq(&self, other: &Self) -> bool {
        let Self {
            source: _,
            basis,
            start,
            rule,
            additions,
            exceptions,
            end,
        } = self;
        *basis == other.basis
            && *start == other.start
            && *rule == other.rule
            && set(additions) == set(&other.additions)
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
            end,
        } = self;
        basis.hash(state);
        start.hash(state);
        rule.hash(state);
        set(additions).hash(state);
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
