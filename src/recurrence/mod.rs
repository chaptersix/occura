//! RFC 5545 recurrence fragments. See the repository's docs/engine.md for the subset.
use alloc::{string::String, vec::Vec};
use core::fmt;
mod calendar;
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

/// Preserves the source separately from validated selectors. An empty
/// fragment is Occura's explicit empty set.
#[derive(Debug, Clone, Default)]
pub struct Schedule {
    source: String,
    zone: Option<String>,
    start: Option<i64>,
    rule: Option<RRule>,
    additions: Vec<i64>,
    exceptions: Vec<i64>,
}
impl Schedule {
    pub fn source(&self) -> &str {
        &self.source
    }
    pub fn rule(&self) -> Option<&RRule> {
        self.rule.as_ref()
    }
    pub fn from_rule(start: Instant, rule: RRule) -> Result<Self, Error> {
        let s = Self {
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
        let unfolded = text.replace("\r\n ", "").replace("\r\n\t", "");
        for line in unfolded.lines() {
            let (name, value) = line.split_once(':').ok_or(Error::Invalid("content line"))?;
            if name.eq_ignore_ascii_case("RRULE") {
                if s.rule.is_some() {
                    return Err(Error::Unsupported("multiple RRULEs"));
                }
                s.rule = Some(RRule::parse(value)?);
                continue;
            }
            let (kind, tz) = if let Some((k, p)) = name.split_once(';') {
                let (key, id) = p.split_once('=').ok_or(Error::Invalid("parameter"))?;
                if !key.eq_ignore_ascii_case("TZID") || id.contains([';', '"']) {
                    return Err(Error::Unsupported("parameter"));
                }
                if id.is_empty() {
                    return Err(Error::Invalid("empty TZID"));
                }
                (k, Some(id))
            } else {
                (name, None)
            };
            if basis.is_some_and(|prev| prev != tz) {
                return Err(Error::Unsupported("mixed time bases"));
            }
            basis = Some(tz);
            let kind = kind.to_ascii_uppercase();
            for item in value.split(',') {
                let t = if tz.is_some() {
                    calendar::parse_local(item)?
                } else {
                    item.parse::<Instant>()?.0
                };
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
        s.zone = basis.flatten().map(String::from);
        s.validate()?;
        Ok(s)
    }
    fn validate(&self) -> Result<(), Error> {
        let start = self.start.ok_or(Error::Invalid("missing DTSTART"))?;
        if let Some(rule) = &self.rule {
            let seed = calendar::date(start / calendar::DAY);
            if !rule.selects(seed, seed) {
                return Err(Error::Invalid("DTSTART does not match rule"));
            }
            if self.zone.is_none() && rule.until.is_some_and(|end| end.0 < start) {
                return Err(Error::Invalid("UNTIL before DTSTART"));
            }
        }
        Ok(())
    }
}

mod query;
mod resolution;
mod zone;
pub use query::{Limits, Next, Page, Plan};
pub use resolution::{Gap, Overlap, Policy, LITERAL_CLOCK, PRE_TRANSITION};
#[cfg(feature = "iana")]
pub use zone::IanaZone;
pub use zone::{Transition, Zone};
