//! Query boundaries can be more precise than generated occurrences.
use super::{Error, Instant, Reason};

/// An instant at nanosecond precision within Gregorian years 1 through 9999.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct QueryTime {
    pub(super) floor: Instant,
    nanos: u32,
}
impl QueryTime {
    /// Seconds are rounded down. For example, half a second before the
    /// Unix epoch is represented by (-1, 500_000_000).
    pub fn from_unix(seconds: i64, nanos: u32) -> Result<Self, Error> {
        if nanos >= 1_000_000_000 {
            return Err(Error::Invalid(Reason::Nanosecond));
        }
        Ok(Self {
            floor: Instant::from_unix(seconds)?,
            nanos,
        })
    }
    pub fn unix_seconds(self) -> i64 {
        self.floor.unix_seconds()
    }
    pub fn subsec_nanos(self) -> u32 {
        self.nanos
    }
    pub(super) fn ceil(self) -> i64 {
        self.floor.0 + i64::from(self.nanos != 0)
    }
}
impl From<Instant> for QueryTime {
    fn from(floor: Instant) -> Self {
        Self { floor, nanos: 0 }
    }
}
impl TryFrom<QueryTime> for Instant {
    type Error = Error;
    fn try_from(t: QueryTime) -> Result<Self, Error> {
        if t.nanos != 0 {
            return Err(Error::Unsupported(Reason::FractionalInstant));
        }
        Ok(t.floor)
    }
}

/// A checked query boundary. Implementations must preserve fractional seconds.
pub trait IntoQueryTime {
    fn into_query_time(self) -> Result<QueryTime, Error>;
}
impl IntoQueryTime for QueryTime {
    fn into_query_time(self) -> Result<QueryTime, Error> {
        Ok(self)
    }
}
impl IntoQueryTime for Instant {
    fn into_query_time(self) -> Result<QueryTime, Error> {
        Ok(self.into())
    }
}

#[cfg(feature = "std")]
mod system {
    extern crate std;
    use super::*;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    impl TryFrom<SystemTime> for QueryTime {
        type Error = Error;
        fn try_from(t: SystemTime) -> Result<Self, Error> {
            let ns = match t.duration_since(UNIX_EPOCH) {
                Ok(d) => d.as_nanos() as i128,
                Err(e) => -(e.duration().as_nanos() as i128),
            };
            Self::from_unix(
                ns.div_euclid(1_000_000_000)
                    .try_into()
                    .map_err(|_| Error::OutOfRange)?,
                ns.rem_euclid(1_000_000_000) as u32,
            )
        }
    }
    impl IntoQueryTime for SystemTime {
        fn into_query_time(self) -> Result<QueryTime, Error> {
            self.try_into()
        }
    }
    impl TryFrom<SystemTime> for Instant {
        type Error = Error;
        fn try_from(t: SystemTime) -> Result<Self, Error> {
            QueryTime::try_from(t)?.try_into()
        }
    }
    impl TryFrom<Instant> for SystemTime {
        type Error = Error;
        fn try_from(t: Instant) -> Result<Self, Error> {
            QueryTime::from(t).try_into()
        }
    }
    impl TryFrom<QueryTime> for SystemTime {
        type Error = Error;
        fn try_from(t: QueryTime) -> Result<Self, Error> {
            let ns = i128::from(t.unix_seconds()) * 1_000_000_000 + i128::from(t.nanos);
            let abs = ns.unsigned_abs();
            let d = Duration::new((abs / 1_000_000_000) as u64, (abs % 1_000_000_000) as u32);
            let result = if ns < 0 {
                UNIX_EPOCH.checked_sub(d)
            } else {
                UNIX_EPOCH.checked_add(d)
            }
            .ok_or(Error::OutOfRange)?;
            if QueryTime::try_from(result)? != t {
                return Err(Error::Unsupported(Reason::ClockPrecision));
            }
            Ok(result)
        }
    }
}
