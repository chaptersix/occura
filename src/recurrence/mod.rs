//! RFC 5545 recurrence fragments. See the repository's docs/engine.md for the subset.
use alloc::{boxed::Box, string::String, vec::Vec};
use core::fmt;
#[cfg(verus_keep_ghost)]
#[allow(unused_imports)]
use vstd::prelude::*;
mod calendar;
mod context;
pub mod cron;
pub use context::{Context, Profile, ZoneDiff};
#[cfg(all(kani, occura_small_set))]
mod civil_oracle;
#[cfg(all(kani, occura_small_set))]
mod filtered_oracle;
mod period;
mod plan;
pub use plan::Plan;
mod preview;
pub use preview::{LocalDateTime, LocalMapping, OffsetChange, Preview, Resolution, ZonedTime};
mod rule;
mod rule_api;
pub use rule_api::{ByDay, Frequency, RRuleBuilder, Until};
mod schedule_api;
pub use calendar::Instant;
pub use schedule_api::{Period, PeriodEnd, ScheduleBuilder, Weekday};
mod reason;
pub use reason::Reason;
pub use rule::RRule;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Error {
    /// The input breaks the grammar or a range.
    Invalid(Reason),
    /// The input is outside the supported subset.
    Unsupported(Reason),
    MissingZone,
    OutOfRange,
    InputLimit,
    BudgetExceeded,
    MissingTime,
    RepeatedTime,
    /// DTSTART is not an instance of its RRULE. RFC 5545 section 3.8.5.3
    /// leaves the recurrence set undefined.
    Unsynchronized,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Invalid(reason) => write!(f, "invalid: {reason}"),
            Self::Unsupported(reason) => write!(f, "unsupported: {reason}"),
            Self::Unsynchronized => f.write_str("DTSTART does not match rule"),
            _ => write!(f, "{self:?}"),
        }
    }
}
impl core::error::Error for Error {}

/// Time basis as supplied. Civil inputs require an explicit projection zone.
#[derive(Debug, Clone, Default, PartialEq, Eq, Hash)]
pub enum Basis {
    #[default]
    Utc,
    Zoned(String),
    Floating,
    Date,
}

/// Preserves the source separately from validated selectors. An empty
/// fragment is Occura's explicit empty set.
///
/// Equality and hashing use the validated content, not the source text.
/// RDATE and EXDATE values compare as sets.
#[derive(Debug, Clone, Default)]
pub struct Schedule {
    source: String,
    basis: Basis,
    start: Option<i64>,
    rule: Option<RRule>,
    /// Every RDATE value in the order written, a period by its start. A value
    /// in UTC on a zoned start is [`query::utc`] of its instant.
    additions: Vec<i64>,
    /// Every EXDATE value, like `additions`.
    exceptions: Vec<i64>,
    /// The ends of the periods in `additions`. In a box, as `end` is.
    periods: Option<Box<length::Periods>>,
    /// DTEND or DURATION. The copy in a [`Plan`] holds the length of the
    /// plan: a DTEND after it is resolved, or the length that was attached.
    /// In a box, because few schedules have one.
    end: Option<Box<length::EventEnd>>,
}
/// Read one date of a line, as its parameters and its form say.
fn date(item: &str, is_date: bool, tz: Option<&str>) -> Result<(Basis, i64), Error> {
    Ok(match (is_date, tz, item.ends_with(['Z', 'z'])) {
        // `Until::parse` has another fault for this, since a time can follow.
        (true, None, false) => match calendar::parse_date(item) {
            Err(Error::Invalid(Reason::DateTimeSyntax)) => {
                return Err(Error::Invalid(Reason::DateSyntax))
            }
            day => (Basis::Date, day?),
        },
        (false, Some(id), false) => (Basis::Zoned(id.into()), calendar::parse_local(item)?),
        (false, None, false) => (Basis::Floating, calendar::parse_local(item)?),
        (false, None, true) => (Basis::Utc, item.parse::<Instant>()?.0),
        _ => return Err(Error::Invalid(Reason::DateParameters)),
    })
}
/// Remove each line break that is followed by a space or tab, and that blank.
/// A single pass, so removing one fold cannot create another.
#[inline(always)]
fn unfold(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(i) = rest.find('\n') {
        let (line, next) = rest.split_at(i + 1);
        if let Some(tail) = next.strip_prefix([' ', '\t']) {
            let line = &line[..i];
            out.push_str(line.strip_suffix('\r').unwrap_or(line));
            rest = tail;
        } else {
            out.push_str(line);
            rest = next;
        }
    }
    out + rest
}

/// Split at the first separator outside a quoted parameter value.
fn split_unquoted(text: &str, separator: char) -> Option<(&str, &str)> {
    let mut quoted = false;
    let at = text.find(|c| {
        quoted ^= c == '"';
        c == separator && !quoted
    })?;
    Some((&text[..at], &text[at + 1..]))
}

/// The name of a content line, its parameters and its value.
#[inline(always)]
fn content(line: &str) -> Result<(&str, Option<&str>, &str), Error> {
    let (header, value) = split_unquoted(line, ':').ok_or(Error::Invalid(Reason::ContentLine))?;
    Ok(match split_unquoted(header, ';') {
        Some((name, rest)) => (name, Some(rest), value),
        None => (header, None, value),
    })
}

/// What the parameters of a line with dates say.
struct Parameters<'a> {
    tz: Option<&'a str>,
    is_date: bool,
    is_period: bool,
}
impl<'a> Parameters<'a> {
    /// `period` tells whether the property can have periods. Any parameter but
    /// VALUE and TZID goes to `other`, with its name in capitals.
    #[inline(always)]
    fn read(
        mut parameters: Option<&'a str>,
        period: bool,
        mut other: impl FnMut(&str, &'a str) -> Result<(), Error>,
    ) -> Result<Self, Error> {
        let mut tz = None;
        let mut is_date = None;
        let mut is_period = false;
        while let Some(rest) = parameters {
            let field = match split_unquoted(rest, ';') {
                Some((field, rest)) => {
                    parameters = Some(rest);
                    field
                }
                None => {
                    parameters = None;
                    rest
                }
            };
            let (key, id) = field
                .split_once('=')
                .ok_or(Error::Invalid(Reason::Parameter))?;
            if matches!(id, "" | "\"\"") {
                return Err(Error::Invalid(Reason::EmptyParameter));
            }
            match key.to_ascii_uppercase().as_str() {
                "VALUE" if is_date.is_none() => {
                    is_date = Some(match id.to_ascii_uppercase().as_str() {
                        "DATE" => true,
                        "DATE-TIME" => false,
                        "PERIOD" if period => {
                            is_period = true;
                            false
                        }
                        _ => return Err(Error::Unsupported(Reason::ValueType)),
                    })
                }
                "TZID" if tz.is_none() => {
                    // Quotes delimit the value and are not part of it.
                    let id = id
                        .strip_prefix('"')
                        .and_then(|id| id.strip_suffix('"'))
                        .unwrap_or(id);
                    if id.contains('"') {
                        return Err(Error::Invalid(Reason::ParameterQuotes));
                    }
                    tz = Some(id)
                }
                "TZID" | "VALUE" => return Err(Error::Invalid(Reason::DuplicateParameter)),
                key => other(key, id)?,
            }
        }
        Ok(Self {
            tz,
            is_date: is_date.unwrap_or(false),
            is_period,
        })
    }
}

impl Schedule {
    pub fn basis(&self) -> &Basis {
        &self.basis
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn rule(&self) -> Option<&RRule> {
        self.rule.as_ref()
    }
    pub fn from_rule(start: Instant, rule: RRule) -> Result<Self, Error> {
        let source = alloc::format!("DTSTART:{start}\r\nRRULE:{}\r\n", rule.source());
        // Schedule::parse must accept what source() returns.
        if source.len() > 65536 {
            return Err(Error::InputLimit);
        }
        let mut s = Self {
            source,
            start: Some(start.0),
            rule: Some(rule),
            ..Self::default()
        };
        s.validate()?;
        Ok(s)
    }
    /// Parse a strict recurrence fragment. This is not an iCalendar reader.
    ///
    /// The fragment holds DTSTART, at most one RRULE, at most one of DTEND
    /// and DURATION, and any number of RDATE and EXDATE lines, in any order.
    /// Lines end with CRLF or LF. Folded lines and blank lines are accepted,
    /// and so is a quoted TZID. The empty string is the empty schedule. Other
    /// text without a DTSTART is an error.
    ///
    /// DTEND and DURATION give every occurrence a length, which
    /// [`Plan::end_of`] reads. They change no start. An RDATE with
    /// `VALUE=PERIOD` adds a start with a length of its own.
    ///
    /// All dates have the time basis of DTSTART, with two exceptions. RDATE and
    /// EXDATE can be in UTC when DTSTART has a TZID. Such a value is an instant.
    /// And DTSTART and DTEND can each be in UTC or have a TZID of their own, as
    /// [`end_zone`](Self::end_zone) tells.
    ///
    /// Some forms that RFC 5545 forbids are read as other programs mean them:
    /// an end that equals the start, a DURATION of zero or like `P1DT`, one `;`
    /// at the end of the RRULE, and an UNTIL before the start, whose rule gives
    /// nothing. "Reading DTEND and DURATION" and "The faults of a rule" in
    /// `docs/rfc5545.md` have the list.
    ///
    /// For data from a calendar file, the caller must first:
    ///
    /// * extract these six properties from one component and drop the rest,
    ///   including `BEGIN` and `END` lines
    /// * remove parameters other than TZID and VALUE
    /// * supply UNTIL in UTC when DTSTART is in UTC or has a TZID, as a local
    ///   time when it is floating, and as a date or a local time when it is a DATE
    /// * decide what to do with a second RRULE or an EXRULE
    ///
    /// # Errors
    ///
    /// [`Error::Unsynchronized`] if DTSTART is not an instance of the rule.
    /// [`Error::Unsupported`] with [`Reason::Property`] for any other property
    /// name, whatever its value. The first problem found is reported.
    pub fn parse(text: &str) -> Result<Self, Error> {
        if text.len() > 65536 {
            return Err(Error::InputLimit);
        }
        if text.is_empty() {
            return Ok(Self::default());
        }
        let mut s = Self {
            source: text.into(),
            ..Self::default()
        };
        // That of the dates before this one, without an RDATE or EXDATE in
        // UTC, which agrees with a TZID, and without a DTEND in UTC or with a
        // TZID, which agrees with both. `instants` tells whether one came.
        let mut basis = None;
        let mut instants = false;
        let mut periods = length::Periods::default();
        // The first period that is too long is a fault of no line.
        let mut limit = Ok(());
        let mut rule_text = None;
        let mut end = None;
        let mut duration = None;
        let unfolded = unfold(text);
        for line in unfolded.lines().filter(|line| !line.is_empty()) {
            let (name, parameters, value) = content(line)?;
            let kind = name.to_ascii_uppercase();
            match kind.as_str() {
                "DTSTART" | "DTEND" | "RDATE" | "EXDATE" => {}
                "RRULE" | "DURATION" if parameters.is_some() => {
                    return Err(Error::Unsupported(Reason::Parameter));
                }
                "RRULE" => {
                    if rule_text.replace(value).is_some() {
                        return Err(Error::Unsupported(Reason::MultipleRules));
                    }
                    continue;
                }
                "DURATION" => {
                    if duration.replace(length::parse(value)?).is_some() {
                        return Err(Error::Invalid(Reason::DuplicateDuration));
                    }
                    continue;
                }
                "" => return Err(Error::Invalid(Reason::ContentLine)),
                _ => return Err(Error::Unsupported(Reason::Property)),
            }
            let other = |_: &str, _: &str| Err(Error::Unsupported(Reason::Parameter));
            let Parameters {
                tz,
                is_date,
                is_period,
            } = Parameters::read(parameters, kind == "RDATE", other)?;
            for item in value.split(',') {
                let (first, last) = match is_period.then(|| item.split_once('/')) {
                    Some(Some((first, last))) => (first, Some(last)),
                    Some(None) => return Err(Error::Invalid(Reason::ValueType)),
                    None => (item, None),
                };
                let (ty, mut t) = date(first, is_date, tz)?;
                let mut same = true;
                let last = match last {
                    // Only a duration begins with one of these.
                    Some(last)
                        if matches!(last.bytes().next(), Some(b'P' | b'p' | b'+' | b'-')) =>
                    {
                        let span = length::parse_period(last)?.span();
                        Some(length::End::After(span.unwrap_or_else(|e| {
                            limit = Err(e);
                            length::Span::default()
                        })))
                    }
                    Some(last) => {
                        let (other, last) = date(last, is_date, tz)?;
                        same = other == ty;
                        Some(length::End::At(last))
                    }
                    None => None,
                };
                let instant = ty == Basis::Utc && matches!(kind.as_str(), "RDATE" | "EXDATE");
                let timed_end = kind == "DTEND" && matches!(ty, Basis::Utc | Basis::Zoned(_));
                let agrees = match &basis {
                    Some(Basis::Zoned(_)) if instant => true,
                    Some(Basis::Utc | Basis::Zoned(_)) if timed_end => true,
                    Some(old) => *old == ty,
                    None => true,
                };
                if !(same && agrees) || instants && matches!(ty, Basis::Floating | Basis::Date) {
                    return Err(Error::Unsupported(Reason::MixedTimeBases));
                }
                if instant {
                    instants = true;
                    if matches!(last, Some(length::End::At(last)) if last <= t) {
                        return Err(Error::Invalid(Reason::EndNotLater));
                    }
                    t = query::utc(t);
                } else if timed_end {
                    instants = true;
                } else {
                    basis = Some(ty.clone());
                }
                if let Some(last) = last {
                    periods.written.push((s.additions.len(), last));
                }
                match kind.as_str() {
                    "DTSTART" => {
                        if s.start.replace(t).is_some() {
                            return Err(Error::Invalid(Reason::DuplicateStart));
                        }
                    }
                    "DTEND" => {
                        if end.replace((ty, t)).is_some() {
                            return Err(Error::Invalid(Reason::DuplicateEnd));
                        }
                    }
                    "RDATE" => s.additions.push(t),
                    _ => s.exceptions.push(t),
                }
            }
        }
        s.basis = basis.unwrap_or_default();
        if s.basis == Basis::Utc {
            // They are like the other dates here.
            let dates = s.additions.iter_mut().chain(&mut s.exceptions);
            dates.for_each(|t| *t = query::utc(*t));
        }
        // The DATE reader rule applies even if RRULE precedes DTSTART.
        if let Some(value) = rule_text {
            s.rule = Some(RRule::parse_for(value, s.basis == Basis::Date)?);
        }
        let start = s.start.ok_or(Error::Invalid(Reason::MissingStart))?;
        s.end = length::EventEnd::new(&s.basis, start, end, duration)?.map(Box::new);
        limit?;
        s.periods = (!periods.written.is_empty()).then(|| Box::new(periods));
        s.validate()?;
        Ok(s)
    }
    fn validate(&mut self) -> Result<(), Error> {
        let start = self.start.ok_or(Error::Invalid(Reason::MissingStart))?;
        if let Some(rule) = &mut self.rule {
            rule.bind(&self.basis)?;
            if !rule.synchronized(start) {
                return Err(Error::Unsynchronized);
            }
        }
        Ok(())
    }
}

mod cursor;
pub use cursor::{Cursor, CursorPage};
mod elapsed;
mod length;
pub use length::Length;
mod query;
mod query_time;
pub use query_time::{IntoQueryTime, QueryTime};
mod resolution;
mod series;
pub use series::{Series, SeriesBuilder};
mod set;
pub use set::{Occurrences, RecurrenceSet};
mod spans;
pub use spans::{Occurrence, Spans};
pub mod temporal;
#[cfg(any(feature = "iana", verus_keep_ghost))]
mod transition;
mod zone;
pub use query::{Limits, Next, Page};
pub use resolution::{Gap, Overlap, Policy, SubDaily, LITERAL_CLOCK, PRE_TRANSITION};
#[cfg(feature = "iana")]
pub use zone::IanaZone;
pub use zone::{Transition, Zone};
#[cfg(feature = "ical")]
pub mod ical;
#[cfg(all(feature = "ical", feature = "iana"))]
pub use zone::IanaZones;
#[cfg(feature = "ical")]
pub use zone::Zones;
#[cfg(feature = "ical")]
mod readings;
