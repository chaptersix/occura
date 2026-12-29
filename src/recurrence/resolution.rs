//! Independent policy experiment for an isolated transition. All quantities
//! are whole seconds. No parsing, clock, host zone or IANA dependency.
#[cfg(verus_keep_ghost)]
#[allow(unused_imports)]
use vstd::prelude::*;
#[cfg(verus_keep_ghost)]
#[path = "../../formal/verus/resolution_proof.rs"]
mod proof;
#[cfg(verus_keep_ghost)]
#[path = "../../formal/verus/resolution_spec.rs"]
pub(super) mod spec;
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    Skip,
    ShiftForward,
    ShiftBackward,
    Transition,
    Error,
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlap {
    Earlier,
    Later,
    Both,
    Skip,
    Error,
}
/// How a SECONDLY, MINUTELY or HOURLY rule steps in a zone.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SubDaily {
    /// Step through local clock labels, then resolve each label.
    #[default]
    LocalLabels,
    /// Step in real time from the DTSTART instant. BY parts test the local
    /// reading of each instant.
    Elapsed,
}
/// How local times resolve to instants. `sub_daily` only affects RRULEs
/// evaluated in a zone. Previews and cron plans ignore it.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    pub gap: Gap,
    pub overlap: Overlap,
    pub sub_daily: SubDaily,
}
pub const PRE_TRANSITION: Policy = Policy {
    gap: Gap::ShiftForward,
    overlap: Overlap::Earlier,
    sub_daily: SubDaily::LocalLabels,
};
pub const LITERAL_CLOCK: Policy = Policy {
    gap: Gap::Skip,
    overlap: Overlap::Both,
    sub_daily: SubDaily::LocalLabels,
};

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mapping {
    Unique(i64),
    Gap {
        backward: i64,
        transition: i64,
        forward: i64,
    },
    Overlap {
        earlier: i64,
        later: i64,
    },
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, PartialEq, Eq)]
pub enum Error {
    MissingTime,
    RepeatedTime,
    OutOfRange,
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, PartialEq, Eq)]
pub enum Hits {
    Skipped,
    One(i64),
    Two(i64, i64),
}

/// The old offset applies strictly before at. The new offset applies at and
/// after at. Local seconds are measured on the same nominal axis as UTC.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        r == spec::classified(local, at, old, new),
        r is Err <==> spec::outside(local, old) || spec::outside(local, new),
        r matches Ok(m) ==> spec::ordered(m),
))]
pub fn classify(local: i64, at: i64, old: i32, new: i32) -> Result<Mapping, Error> {
    let before = local.checked_sub(i64::from(old)).ok_or(Error::OutOfRange)?;
    let after = local.checked_sub(i64::from(new)).ok_or(Error::OutOfRange)?;
    Ok(match (before < at, after >= at) {
        (true, false) => Mapping::Unique(before),
        (false, true) => Mapping::Unique(after),
        (false, false) => Mapping::Gap {
            backward: after,
            transition: at,
            forward: before,
        },
        (true, true) => Mapping::Overlap {
            earlier: before,
            later: after,
        },
    })
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
impl Policy {
    /// This policy with [`SubDaily::Elapsed`].
    ///
    /// ```
    /// use occura::recurrence::{Instant, Limits, Schedule, Transition, Zone, PRE_TRANSITION};
    ///
    /// // New York, through the change of November 2024.
    /// let changes = [Transition { at: Instant::utc(2024, 11, 3, 6, 0, 0)?, offset: -5 * 3600 }];
    /// let zone = Zone::new("America/New_York", "example", -4 * 3600, &changes)?;
    /// let schedule = Schedule::parse(
    ///     "DTSTART;TZID=America/New_York:20241103T000000\nRRULE:FREQ=HOURLY;COUNT=4",
    /// )?;
    /// let hours = |policy| -> Result<Vec<i64>, occura::recurrence::Error> {
    ///     let plan = schedule.compile_in(zone.clone(), policy)?;
    ///     let day = Instant::utc(2024, 11, 3, 0, 0, 0)?..Instant::utc(2024, 11, 4, 0, 0, 0)?;
    ///     let start = day.start.unix_seconds();
    ///     let page = plan.between(day, Limits::default())?;
    ///     Ok(page.items.iter().map(|t| (t.unix_seconds() - start) / 3600).collect())
    /// };
    /// assert_eq!(hours(PRE_TRANSITION)?, [4, 5, 7, 8]);
    /// assert_eq!(hours(PRE_TRANSITION.elapsed())?, [4, 5, 6, 7]);
    /// # Ok::<(), occura::recurrence::Error>(())
    /// ```
    #[must_use]
    pub const fn elapsed(self) -> Self {
        Self {
            sub_daily: SubDaily::Elapsed,
            ..self
        }
    }
    #[cfg_attr(verus_keep_ghost, verus_spec(r =>
        ensures
            r == spec::resolved(self, m),
            spec::ordered(m) ==> (r matches Ok(h) ==>
                spec::instants(h).len() <= 2 && spec::increasing(spec::instants(h))),
    ))]
    pub fn resolve(self, m: Mapping) -> Result<Hits, Error> {
        use Hits::*;
        Ok(match m {
            Mapping::Unique(t) => One(t),
            Mapping::Gap {
                backward,
                transition,
                forward,
            } => match self.gap {
                Gap::Skip => Skipped,
                Gap::ShiftForward => One(forward),
                Gap::ShiftBackward => One(backward),
                Gap::Transition => One(transition),
                Gap::Error => return Err(Error::MissingTime),
            },
            Mapping::Overlap { earlier, later } => match self.overlap {
                Overlap::Earlier => One(earlier),
                Overlap::Later => One(later),
                Overlap::Both => Two(earlier, later),
                Overlap::Skip => Skipped,
                Overlap::Error => return Err(Error::RepeatedTime),
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Hits::*;
    #[test]
    fn independent_controls_for_half_hour_transitions() {
        let gap = classify(600, 0, 0, 1800).unwrap();
        let overlap = classify(600, 0, 1800, 0).unwrap();
        for (g, expected_gap) in [
            (Gap::Skip, Ok(Skipped)),
            (Gap::ShiftForward, Ok(One(600))),
            (Gap::ShiftBackward, Ok(One(-1200))),
            (Gap::Transition, Ok(One(0))),
            (Gap::Error, Err(Error::MissingTime)),
        ] {
            for (o, expected_overlap) in [
                (Overlap::Earlier, Ok(One(-1200))),
                (Overlap::Later, Ok(One(600))),
                (Overlap::Both, Ok(Two(-1200, 600))),
                (Overlap::Skip, Ok(Skipped)),
                (Overlap::Error, Err(Error::RepeatedTime)),
            ] {
                let policy = Policy {
                    gap: g,
                    overlap: o,
                    ..PRE_TRANSITION
                };
                assert_eq!(policy.resolve(gap), expected_gap);
                assert_eq!(policy.resolve(overlap), expected_overlap);
                assert_eq!(policy.resolve(Mapping::Unique(42)), Ok(One(42)));
            }
        }
    }
    #[test]
    fn rfc5545_new_york_and_literal_clock() {
        // Seconds relative to UTC midnight on each transition date in 2007.
        let h = 3600;
        let gap = classify(2 * h + 1800, 7 * h, -18000, -14400).unwrap();
        let fold = classify(h + 1800, 6 * h, -14400, -18000).unwrap();
        assert_eq!(PRE_TRANSITION.resolve(gap), Ok(One(7 * h + 1800)));
        assert_eq!(PRE_TRANSITION.resolve(fold), Ok(One(5 * h + 1800)));
        assert_eq!(LITERAL_CLOCK.resolve(gap), Ok(Skipped));
        assert_eq!(
            LITERAL_CLOCK.resolve(fold),
            Ok(Two(5 * h + 1800, 6 * h + 1800))
        );
    }
    #[test]
    fn rfc8984_local_datetime_examples() {
        let melbourne = classify(9000, -28800, 36000, 39600).unwrap();
        assert_eq!(PRE_TRANSITION.resolve(melbourne), Ok(One(-27000)));
        let los_angeles = classify(5400, 32400, -25200, -28800).unwrap();
        assert_eq!(PRE_TRANSITION.resolve(los_angeles), Ok(One(30600)));
    }
    #[test]
    fn boundaries() {
        for width in [1, 1800, 3600, 86400] {
            let end = i64::from(width);
            for (old, new) in [(width, 0), (0, width)] {
                assert!(matches!(classify(-1, 0, old, new), Ok(Mapping::Unique(_))));
                assert!(matches!(classify(end, 0, old, new), Ok(Mapping::Unique(_))));
                for t in [0, end - 1] {
                    assert!(matches!(
                        classify(t, 0, old, new),
                        Ok(Mapping::Gap { .. } | Mapping::Overlap { .. })
                    ));
                }
            }
        }
        assert_eq!(classify(i64::MIN, 0, 1, 0), Err(Error::OutOfRange));
        assert_eq!(classify(i64::MAX, 0, 0, -1), Err(Error::OutOfRange));
    }
}
