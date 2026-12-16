use super::{
    calendar::{DAY, END},
    resolution::{self, Hits, Mapping},
    Error, Instant, Policy,
};

/// At this UTC instant the offset changes to the new number of seconds east of UTC.
#[derive(Debug, Clone, Copy)]
pub struct Transition {
    pub at: Instant,
    pub offset: i32,
}

/// A caller-supplied immutable zone snapshot. The caller asserts that all
/// changes in the evaluation domain are supplied, including future changes.
#[derive(Debug, Clone, Copy)]
pub struct Zone<'a> {
    pub(super) name: &'a str,
    version: &'a str,
    initial: i32,
    #[cfg(feature = "iana")]
    iana: Option<&'a IanaZone>,
    changes: &'a [Transition],
    pub(super) min: i64,
    pub(super) max: i64,
}
impl<'a> Zone<'a> {
    pub fn new(
        name: &'a str,
        version: &'a str,
        initial: i32,
        changes: &'a [Transition],
    ) -> Result<Self, Error> {
        if changes.len() > 65536 {
            return Err(Error::InputLimit);
        }
        if name.is_empty() || version.is_empty() {
            return Err(Error::Invalid("zone identity"));
        }
        let mut min = i64::from(initial);
        let mut max = min;
        for t in changes {
            min = min.min(t.offset.into());
            max = max.max(t.offset.into());
        }
        if min <= -DAY || max >= DAY {
            return Err(Error::Unsupported("zone offset"));
        }
        for w in changes.windows(2) {
            if w[1].at <= w[0].at {
                return Err(Error::Invalid("transition order"));
            }
            if w[1].at.0 - w[0].at.0 < 2 * DAY {
                return Err(Error::Unsupported("closely spaced transitions"));
            }
        }
        Ok(Self {
            name,
            version,
            initial,
            #[cfg(feature = "iana")]
            iana: None,
            changes,
            min,
            max,
        })
    }
    pub fn version(&self) -> &str {
        self.version
    }
    pub fn name(&self) -> &str {
        self.name
    }
    fn mapping(self, local: i64) -> Result<Mapping, Error> {
        #[cfg(feature = "iana")]
        if let Some(zone) = self.iana {
            return zone.mapping(local);
        }
        // Every possible UTC image lies within one day of the nominal coordinate.
        let i = self.changes.partition_point(|t| t.at.0 <= local - DAY);
        let old = if i == 0 {
            self.initial
        } else {
            self.changes[i - 1].offset
        };
        let mapping = if let Some(t) = self.changes.get(i) {
            resolution::classify(local, t.at.0, old, t.offset).map_err(|_| Error::OutOfRange)?
        } else {
            Mapping::Unique(local - i64::from(old))
        };
        Ok(mapping)
    }
}
fn apply(policy: Policy, mapping: Mapping) -> Result<Hits, Error> {
    policy.resolve(mapping).map_err(|err| match err {
        resolution::Error::MissingTime => Error::MissingTime,
        resolution::Error::RepeatedTime => Error::RepeatedTime,
        resolution::Error::OutOfRange => Error::OutOfRange,
    })
}

pub(super) fn hits(
    zone: Option<Zone<'_>>,
    policy: Policy,
    local: i64,
) -> Result<[Option<i64>; 2], Error> {
    relevant_hits(zone, policy, local, i64::MIN..i64::MAX).map(|r| r.hits)
}

pub(super) struct Candidate {
    pub hits: [Option<i64>; 2],
    pub consumes: bool,
}

pub(super) fn relevant_hits(
    zone: Option<Zone<'_>>,
    policy: Policy,
    local: i64,
    needed: core::ops::Range<i64>,
) -> Result<Candidate, Error> {
    let mapping = match zone {
        Some(z) => z.mapping(local)?,
        None => Mapping::Unique(local),
    };
    // Conservative seek bounds can bring unrelated gaps and folds into view.
    // A nonempty group consumes COUNT even when the query cannot see it.
    let (first, last) = match mapping {
        Mapping::Unique(t) => (t, t),
        Mapping::Gap {
            backward, forward, ..
        } => (backward, forward),
        Mapping::Overlap { earlier, later } => (earlier, later),
    };
    if last < needed.start || first >= needed.end {
        return Ok(Candidate {
            hits: [None, None],
            consumes: matches!(policy.resolve(mapping), Ok(Hits::One(_) | Hits::Two(_, _))),
        });
    }
    let h = apply(policy, mapping)?;
    let pair = match h {
        Hits::One(a) => [Some(a), None],
        Hits::Two(a, b) => [Some(a), Some(b)],
        Hits::Skipped => [None, None],
    };
    if pair.iter().flatten().any(|v| !(0..END).contains(v)) {
        return Err(Error::OutOfRange);
    }
    Ok(Candidate {
        hits: pair,
        consumes: pair[0].is_some(),
    })
}

/// Optional bundled IANA adapter. No filesystem, host clock or implicit zone.
#[cfg(feature = "iana")]
#[derive(Debug)]
pub struct IanaZone {
    name: &'static str,
    zone: jiff::tz::TimeZone,
}

#[cfg(feature = "iana")]
impl IanaZone {
    pub fn load(name: &str) -> Result<Self, Error> {
        let (canonical, data) = jiff_tzdb::get(name)
            .filter(|(id, _)| *id == name)
            .ok_or(Error::MissingZone)?;
        let zone = jiff::tz::TimeZone::tzif(canonical, data).map_err(|_| Error::Invalid("TZif"))?;
        Ok(Self {
            name: canonical,
            zone,
        })
    }
    pub fn as_zone(&self) -> Zone<'_> {
        Zone {
            name: self.name,
            version: jiff_tzdb::VERSION,
            initial: 0,
            changes: &[],
            iana: Some(self),
            min: -DAY,
            max: DAY,
        }
    }
    fn mapping(&self, local: i64) -> Result<Mapping, Error> {
        use jiff::{
            tz::{AmbiguousOffset, TimeZone},
            Timestamp,
        };
        let stamp =
            |n| Timestamp::from_second(Instant(n).unix_seconds()).map_err(|_| Error::OutOfRange);
        let wall = TimeZone::UTC.to_datetime(stamp(local)?);
        let utc = |off: jiff::tz::Offset| local - i64::from(off.seconds());
        Ok(match self.zone.to_ambiguous_timestamp(wall).offset() {
            AmbiguousOffset::Unambiguous { offset } => Mapping::Unique(utc(offset)),
            AmbiguousOffset::Fold { before, after } => Mapping::Overlap {
                earlier: utc(before),
                later: utc(after),
            },
            AmbiguousOffset::Gap { before, after } => {
                let backward = utc(after);
                let transition = self
                    .zone
                    .following(stamp(backward)?)
                    .next()
                    .ok_or(Error::OutOfRange)?;
                Mapping::Gap {
                    backward,
                    forward: utc(before),
                    transition: Instant::from_unix(transition.timestamp().as_second())?.0,
                }
            }
        })
    }
}
