//! RFC 5545 recurrence fragments. See the repository's docs/engine.md for the subset.
use alloc::{string::String, vec::Vec};
use core::fmt;
mod calendar;
mod context;
pub mod cron;
pub use context::{Context, Profile, ZoneDiff};
#[cfg(all(kani, occura_small_set))]
mod civil_oracle;
#[cfg(all(kani, occura_small_set))]
mod filtered_oracle;
mod period;
mod preview;
pub use preview::{LocalDateTime, LocalMapping, OffsetChange, Preview, Resolution, ZonedTime};
mod rule;
pub use calendar::Instant;
pub use rule::RRule;

#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Error {
    Invalid(&'static str),
    Unsupported(&'static str),
    MissingZone,
    OutOfRange,
    InputLimit,
    BudgetExceeded,
    MissingTime,
    RepeatedTime,
}
impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self:?}")
    }
}
impl core::error::Error for Error {}

/// Time basis as supplied. Civil inputs require an explicit projection zone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum Basis {
    #[default]
    Utc,
    Zoned(String),
    Floating,
    Date,
}

/// Preserves the source separately from validated selectors. An empty
/// fragment is Occura's explicit empty set.
#[derive(Debug, Clone, Default)]
#[cfg_attr(all(kani, occura_small_set), derive(PartialEq))]
pub struct Schedule {
    source: String,
    basis: Basis,
    start: Option<i64>,
    rule: Option<RRule>,
    additions: Vec<i64>,
    exceptions: Vec<i64>,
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
        let mut s = Self {
            source: alloc::format!("DTSTART:{start}\r\nRRULE:{}\r\n", rule.source()),
            start: Some(start.0),
            rule: Some(rule),
            ..Self::default()
        };
        s.validate()?;
        Ok(s)
    }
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
        let mut basis = None;
        let mut rule_text = None;
        let unfolded = text.replace("\r\n ", "").replace("\r\n\t", "");
        for line in unfolded.lines() {
            let (name, value) = line.split_once(':').ok_or(Error::Invalid("content line"))?;
            if name.eq_ignore_ascii_case("RRULE") {
                if rule_text.is_some() {
                    return Err(Error::Unsupported("multiple RRULEs"));
                }
                rule_text = Some(value);
                continue;
            }
            let mut fields = name.split(';');
            let kind = fields.next().unwrap().to_ascii_uppercase();
            let mut tz = None;
            let mut is_date = None;
            for field in fields {
                let (key, id) = field.split_once('=').ok_or(Error::Invalid("parameter"))?;
                if id.is_empty() {
                    return Err(Error::Invalid("empty parameter"));
                }
                match key.to_ascii_uppercase().as_str() {
                    "VALUE" if is_date.is_none() => {
                        is_date = Some(match id.to_ascii_uppercase().as_str() {
                            "DATE" => true,
                            "DATE-TIME" => false,
                            _ => return Err(Error::Unsupported("value type")),
                        })
                    }
                    "TZID" if tz.is_none() => {
                        if id.contains('"') {
                            return Err(Error::Unsupported("quoted zone"));
                        }
                        tz = Some(id)
                    }
                    "TZID" | "VALUE" => return Err(Error::Invalid("duplicate parameter")),
                    _ => return Err(Error::Unsupported("parameter")),
                }
            }
            for item in value.split(',') {
                let (ty, t) = match (is_date.unwrap_or(false), tz, item.ends_with(['Z', 'z'])) {
                    (true, None, false) => (Basis::Date, calendar::parse_date(item)?),
                    (false, Some(id), false) => {
                        (Basis::Zoned(id.into()), calendar::parse_local(item)?)
                    }
                    (false, None, false) => (Basis::Floating, calendar::parse_local(item)?),
                    (false, None, true) => (Basis::Utc, item.parse::<Instant>()?.0),
                    _ => return Err(Error::Invalid("date parameters")),
                };
                if basis.as_ref().is_some_and(|old| *old != ty) {
                    return Err(Error::Unsupported("mixed time bases"));
                }
                basis = Some(ty);
                match kind.as_str() {
                    "DTSTART" => {
                        if s.start.replace(t).is_some() {
                            return Err(Error::Invalid("duplicate DTSTART"));
                        }
                    }
                    "RDATE" => s.additions.push(t),
                    "EXDATE" => s.exceptions.push(t),
                    _ => return Err(Error::Unsupported("property")),
                }
            }
        }
        s.basis = basis.unwrap_or_default();
        // The DATE reader rule applies even if RRULE precedes DTSTART.
        if let Some(value) = rule_text {
            s.rule = Some(RRule::parse_for(value, s.basis == Basis::Date)?);
        }
        s.validate()?;
        Ok(s)
    }
    fn validate(&mut self) -> Result<(), Error> {
        let start = self.start.ok_or(Error::Invalid("missing DTSTART"))?;
        if let Some(rule) = &mut self.rule {
            rule.bind(&self.basis, start)?;
            if !rule.synchronized(start) {
                return Err(Error::Invalid("DTSTART does not match rule"));
            }
        }
        Ok(())
    }
}

mod query;
mod query_time;
pub use query_time::{IntoQueryTime, QueryTime};
mod resolution;
mod set;
pub use set::{Occurrences, RecurrenceSet};
pub mod temporal;
#[cfg(feature = "iana")]
mod transition;
mod zone;
pub use query::{Limits, Next, Page, Plan};
pub use resolution::{Gap, Overlap, Policy, LITERAL_CLOCK, PRE_TRANSITION};
#[cfg(feature = "iana")]
pub use zone::IanaZone;
pub use zone::{Transition, Zone};
