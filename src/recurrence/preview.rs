use super::{
    calendar::{civil_tick, date, days_before_month, jan, parse_local, DAY, END},
    resolution::{Hits, Mapping},
    zone::apply,
    Error, Instant, Policy, Reason, Zone,
};
use core::{fmt, str::FromStr};

/// A Gregorian wall-clock reading at whole-second precision, without an offset.
/// Valid civil fields can still fall in a zone's gap or overlap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct LocalDateTime(pub(super) i64);

impl LocalDateTime {
    /// Construct a local reading in years 1 through 9999.
    pub fn new(
        year: i32,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
    ) -> Result<Self, Error> {
        if second == 60 {
            return Err(Error::Unsupported(Reason::LeapSecond));
        }
        if !(1..=9999).contains(&year)
            || !crate::is_valid_date(year, month, day)
            || hour >= 24
            || minute >= 60
            || second >= 60
        {
            return Err(Error::Invalid(Reason::DateOrTime));
        }
        Ok(Self(civil_tick(
            jan(year),
            days_before_month(year, month),
            day.into(),
            hour.into(),
            minute.into(),
            second.into(),
        )))
    }

    /// Gregorian year, month and day.
    pub fn date(self) -> (i32, u8, u8) {
        let d = date(self.0 / DAY);
        (d.y, d.m, d.d)
    }

    /// Hour, minute and second.
    pub fn time(self) -> (u8, u8, u8) {
        (
            (self.0 % DAY / 3600) as u8,
            (self.0 % 3600 / 60) as u8,
            (self.0 % 60) as u8,
        )
    }
}

impl Instant {
    /// Construct a UTC instant directly from Gregorian fields.
    pub fn utc(
        year: i32,
        month: u8,
        day: u8,
        hour: u8,
        minute: u8,
        second: u8,
    ) -> Result<Self, Error> {
        LocalDateTime::new(year, month, day, hour, minute, second).map(|t| Self(t.0))
    }
}

impl FromStr for LocalDateTime {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        parse_local(s).map(Self)
    }
}
impl fmt::Display for LocalDateTime {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (y, m, d) = self.date();
        let (h, min, s) = self.time();
        write!(f, "{y:04}{m:02}{d:02}T{h:02}{min:02}{s:02}")
    }
}

/// Offsets in seconds east of UTC on either side of a transition.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OffsetChange {
    /// First instant using the new offset.
    pub at: Instant,
    pub before: i32,
    pub after: i32,
}

/// Classification before applying either policy choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LocalMapping {
    /// One possible offset, in seconds east of UTC.
    Unique {
        offset: i32,
    },
    Gap(OffsetChange),
    Overlap(OffsetChange),
}

/// One resolved instant and its actual wall-clock reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ZonedTime {
    pub instant: Instant,
    pub local: LocalDateTime,
    /// Seconds east of UTC at this instant.
    pub offset: i32,
}

/// Policy result before recurrence limits, set operations or window clipping.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    Skipped,
    One(ZonedTime),
    /// Earlier followed by later.
    Both(ZonedTime, ZonedTime),
}

/// Reusable classification of one reading in an immutable zone snapshot.
#[derive(Debug, Clone, Copy)]
pub struct Preview<'a> {
    zone: Zone<'a>,
    requested: LocalDateTime,
    mapping: LocalMapping,
    raw: Mapping,
}

impl<'a> Zone<'a> {
    /// Inspect a local clock reading without choosing a DST policy.
    ///
    /// With the `iana` feature, preview a missing time before saving a schedule.
    ///
    /// ```
    /// # #[cfg(feature = "iana")]
    /// # {
    /// use occura::recurrence::{IanaZone, LocalDateTime, LocalMapping, Resolution,
    ///                          LITERAL_CLOCK, PRE_TRANSITION};
    ///
    /// let ny = IanaZone::load("America/New_York")?;
    /// let requested = LocalDateTime::new(2025, 3, 9, 2, 30, 0)?;
    /// let preview = ny.as_zone().preview(requested)?;
    /// assert!(matches!(preview.mapping(), LocalMapping::Gap(_)));
    /// assert_eq!(preview.resolve(LITERAL_CLOCK)?, Resolution::Skipped);
    /// let Resolution::One(hit) = preview.resolve(PRE_TRANSITION)? else { panic!() };
    /// assert_eq!(hit.local.time(), (3, 30, 0));
    /// assert_eq!(hit.instant.to_string(), "20250309T073000Z");
    /// # }
    /// # Ok::<(), occura::recurrence::Error>(())
    /// ```
    pub fn preview(self, requested: LocalDateTime) -> Result<Preview<'a>, Error> {
        let raw = self.mapping(requested.0)?;
        let offset = |utc| (requested.0 - utc) as i32;
        let mapping = match raw {
            Mapping::Unique(t) => LocalMapping::Unique { offset: offset(t) },
            Mapping::Gap {
                backward,
                transition,
                forward,
            } => LocalMapping::Gap(OffsetChange {
                at: Instant(transition),
                before: offset(forward),
                after: offset(backward),
            }),
            Mapping::Overlap { earlier, later } => LocalMapping::Overlap(OffsetChange {
                at: self.overlap_transition(earlier, later)?,
                before: offset(earlier),
                after: offset(later),
            }),
        };
        Ok(Preview {
            zone: self,
            requested,
            mapping,
            raw,
        })
    }
}

impl<'a> Preview<'a> {
    pub fn zone(&self) -> Zone<'a> {
        self.zone
    }
    pub fn requested(&self) -> LocalDateTime {
        self.requested
    }
    pub fn mapping(&self) -> LocalMapping {
        self.mapping
    }

    /// Try a policy against the original reading. A shifted label may change date.
    /// Reject any result outside the supported instant or civil range.
    pub fn resolve(&self, policy: Policy) -> Result<Resolution, Error> {
        let project = |tick: i64| {
            let offset = match self.mapping {
                LocalMapping::Unique { offset } => offset,
                LocalMapping::Gap(change) | LocalMapping::Overlap(change) => {
                    if tick < change.at.0 {
                        change.before
                    } else {
                        change.after
                    }
                }
            };
            let local = tick + i64::from(offset);
            if !(0..END).contains(&tick) || !(0..END).contains(&local) {
                return Err(Error::OutOfRange);
            }
            Ok(ZonedTime {
                instant: Instant(tick),
                local: LocalDateTime(local),
                offset,
            })
        };
        Ok(match apply(policy, self.raw)? {
            Hits::Skipped => Resolution::Skipped,
            Hits::One(t) => Resolution::One(project(t)?),
            Hits::Two(a, b) => Resolution::Both(project(a)?, project(b)?),
        })
    }
}
