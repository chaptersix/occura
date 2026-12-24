#[cfg(feature = "iana")]
use super::transition::Shift;
use super::{
    calendar::{DAY, END},
    resolution::{self, Hits, Mapping},
    Error, Instant, Policy, Reason,
};
use alloc::boxed::Box;

/// Seconds to subtract from a tick before asking jiff about it, and to add
/// to every tick in the answer. It is zero or one Gregorian cycle.
///
/// jiff's largest timestamp is 9999-12-30T22:00:00Z, 26 hours before END.
/// Ten days before END is early enough for the seven days that
/// `neighborhood` looks ahead. A cycle of 400 years has whole weeks and the
/// same calendar. The last explicit transition of a bundled zone is centuries
/// before year 9599. After it the offset is fixed or follows an annual rule,
/// so offsets and transitions repeat exactly one cycle later. The low end
/// needs no shift, because jiff starts at year -9999.
#[cfg(feature = "iana")]
fn cycle(tick: i64) -> i64 {
    if tick < END - 10 * DAY {
        0
    } else {
        146_097 * DAY
    }
}

#[cfg(feature = "iana")]
fn stamp(tick: i64) -> Result<jiff::Timestamp, Error> {
    jiff::Timestamp::from_second(Instant(tick).unix_seconds()).map_err(|_| Error::OutOfRange)
}

/// The offset around a query cursor: constant, or one isolated change.
#[cfg(feature = "iana")]
pub(super) enum Neighborhood {
    Stable(i64),
    Change(Shift),
}

#[cfg(feature = "iana")]
impl Neighborhood {
    /// How far past the cursor a bound `t` of [`Self::offsets`] can lie.
    pub(super) const REACH: i64 = 2 * DAY;

    /// Bounds on the offset for instants at `t`, from the cursor of this
    /// neighborhood through [`Self::REACH`] past it. With the result
    /// `(min, max)` and under every policy
    ///
    /// * a label before `t + min` has no instant at or after `t`, and
    /// * a label at or after `t + max` has none before `t`.
    ///
    /// Both hold for each side of a gap or fold as well, so the policy error
    /// of such a label is not relevant beyond `t` either.
    ///
    /// Each instant of a label x is x less one of the two offsets, or lies
    /// between those two differences. Farther from the change than the two
    /// offsets differ, the instants on the wrong side of it cannot come near
    /// `t`, and the offset at `t` alone decides. The offsets are less than a
    /// day, so everything compared here is within two days of `t`, where the
    /// neighborhood has no other change.
    pub(super) fn offsets(&self, t: i64) -> (i64, i64) {
        match *self {
            Self::Stable(offset) => (offset, offset),
            Self::Change(Shift { at, before, after }) => {
                let width = (after - before).abs();
                if t < at - width {
                    (before, before)
                } else if t > at + width {
                    (after, after)
                } else {
                    (before.min(after), before.max(after))
                }
            }
        }
    }
}

/// At this UTC instant the offset changes to the new number of seconds east of UTC.
#[derive(Debug, Clone, Copy)]
pub struct Transition {
    pub at: Instant,
    pub offset: i32,
}

/// An immutable zone snapshot that owns its data. For a caller-supplied
/// table, the caller asserts that all changes in the evaluation domain are
/// supplied, including future changes.
///
/// Every plan compiled in a zone keeps its own snapshot. Cloning a zone from
/// [`Zone::new`] copies its table. Cloning one from the bundled adapter does
/// not allocate.
#[derive(Debug, Clone)]
pub struct Zone {
    source: Source,
    pub(super) min: i64,
    pub(super) max: i64,
}
#[derive(Debug, Clone)]
enum Source {
    Table(Table),
    #[cfg(feature = "iana")]
    Iana(IanaZone),
}
#[derive(Debug, Clone)]
struct Table {
    name: Box<str>,
    version: Box<str>,
    initial: i32,
    changes: Box<[Transition]>,
}
impl Zone {
    /// Build a snapshot from caller-supplied transitions, for example to use
    /// zone data newer than the bundled release. `initial` is the offset in
    /// seconds east of UTC before the first transition. Choose a `version`
    /// that changes whenever the data does.
    ///
    /// ```
    /// use occura::recurrence::{Instant, Schedule, Transition, Zone, PRE_TRANSITION};
    ///
    /// // New York in 2024 only. Supply every change your queries can reach.
    /// let changes = [
    ///     Transition { at: Instant::utc(2024, 3, 10, 7, 0, 0)?, offset: -4 * 3600 },
    ///     Transition { at: Instant::utc(2024, 11, 3, 6, 0, 0)?, offset: -5 * 3600 },
    /// ];
    /// let zone = Zone::new("America/New_York", "my-data-1", -5 * 3600, &changes)?;
    /// let schedule = Schedule::parse(
    ///     "DTSTART;TZID=America/New_York:20240309T090000\nRRULE:FREQ=DAILY;COUNT=2",
    /// )?;
    /// let plan = schedule.compile_in(zone, PRE_TRANSITION)?;
    /// let page = plan.window(Instant::utc(2024, 3, 9, 0, 0, 0)?..Instant::utc(2024, 3, 12, 0, 0, 0)?)?;
    /// assert_eq!(
    ///     page.items,
    ///     [Instant::utc(2024, 3, 9, 14, 0, 0)?, Instant::utc(2024, 3, 10, 13, 0, 0)?]
    /// );
    /// assert_eq!(plan.snapshot(), Some("my-data-1"));
    /// # Ok::<(), occura::recurrence::Error>(())
    /// ```
    pub fn new(
        name: &str,
        version: &str,
        initial: i32,
        changes: &[Transition],
    ) -> Result<Self, Error> {
        let (min, max) = Self::validate(name, version, initial, changes)?;
        Ok(Self {
            source: Source::Table(Table {
                name: name.into(),
                version: version.into(),
                initial,
                changes: changes.into(),
            }),
            min,
            max,
        })
    }
    /// The least and greatest offsets of an acceptable table.
    fn validate(
        name: &str,
        version: &str,
        initial: i32,
        changes: &[Transition],
    ) -> Result<(i64, i64), Error> {
        if changes.len() > 65536 {
            #[cfg(all(kani, occura_loop))]
            validation::record(validation::SIZE);
            return Err(Error::InputLimit);
        }
        if name.is_empty() || version.is_empty() {
            #[cfg(all(kani, occura_loop))]
            validation::record(validation::IDENTITY);
            return Err(Error::Invalid(Reason::ZoneIdentity));
        }
        let mut min = i64::from(initial);
        let mut max = min;
        // Kani tracks an arbitrary entry and pair through both passes.
        // The arbitrary probe does not affect validation.
        #[cfg(all(kani, occura_loop))]
        let probe: usize = kani::any();
        // Zero denotes the initial offset. Each other witness is one
        // past the transition index where that bound was attained.
        #[cfg(all(kani, occura_loop))]
        let (mut seen, mut low, mut high) = (0usize, 0usize, 0usize);
        #[cfg(all(kani, occura_loop))]
        let sample = changes.get(probe).map_or(0, |c| i64::from(c.offset));
        #[cfg(all(kani, occura_loop))]
        let spaced = probe >= changes.len().saturating_sub(1)
            || changes[probe].at.0 as i128 + 172800 <= changes[probe + 1].at.0 as i128;
        #[cfg_attr(all(kani, occura_loop), kani::loop_invariant(
            seen == kani::index && low <= seen && high <= seen &&
            min == (if low == 0 { initial } else { changes[low - 1].offset }) as i64 &&
            max == (if high == 0 { initial } else { changes[high - 1].offset }) as i64 &&
            min <= initial as i64 && initial as i64 <= max &&
            (probe >= kani::index || (min <= sample && sample <= max))
        ))]
        for t in changes {
            #[cfg(all(kani, occura_loop))]
            {
                seen += 1;
                if i64::from(t.offset) < min {
                    low = seen;
                }
                if i64::from(t.offset) > max {
                    high = seen;
                }
            }
            min = min.min(t.offset.into());
            max = max.max(t.offset.into());
        }
        #[cfg(all(kani, occura_loop))]
        {
            assert!(seen == changes.len());
            let attained = |i: usize| {
                if i == 0 {
                    i64::from(initial)
                } else {
                    i64::from(changes[i - 1].offset)
                }
            };
            assert!(min == attained(low));
            assert!(max == attained(high));
            if probe < seen {
                assert!(min <= sample && sample <= max);
            }
            kani::cover!(low == 65536, "last entry is minimum");
            kani::cover!(high == 65536, "last entry is maximum");
        }
        if min <= -DAY || max >= DAY {
            #[cfg(all(kani, occura_loop))]
            {
                let bad_offset = min <= -86400 || max >= 86400;
                assert!(bad_offset);
                validation::record(validation::OFFSET);
                kani::cover!(
                    seen == 65536 && low == seen && min <= -86400,
                    "invalid final offset"
                );
            }
            return Err(Error::Unsupported(Reason::ZoneOffset));
        }
        // Kani 0.68 lacks a Windows model. Its indexed range supplies
        // the same adjacent slices and assumes valid Instant values.
        #[cfg(not(all(kani, occura_loop)))]
        let pairs = changes.windows(2);
        #[cfg(all(kani, occura_loop))]
        let pairs = 0..changes.len().saturating_sub(1);
        #[cfg_attr(all(kani, occura_loop), kani::loop_invariant(
            probe >= kani::index || spaced
        ))]
        for w in pairs {
            #[cfg(all(kani, occura_loop))]
            let w = {
                let pair = &changes[w..w + 2];
                assert!(probe >= w || spaced);
                kani::assume((0..END).contains(&pair[0].at.0) && (0..END).contains(&pair[1].at.0));
                pair
            };
            if w[1].at <= w[0].at {
                #[cfg(all(kani, occura_loop))]
                {
                    let unordered = w[1].at.0 <= w[0].at.0;
                    assert!(unordered);
                    validation::record(validation::ORDER);
                    kani::cover!(w[1].at.0 == w[0].at.0, "duplicate transition");
                }
                return Err(Error::Invalid(Reason::TransitionOrder));
            }
            if w[1].at.0 - w[0].at.0 < 2 * DAY {
                #[cfg(all(kani, occura_loop))]
                {
                    let delta = i128::from(w[1].at.0) - i128::from(w[0].at.0);
                    assert!(0 < delta && delta < 172800);
                    validation::record(validation::SPACING);
                    kani::cover!(delta == 172799, "one second short");
                }
                return Err(Error::Unsupported(Reason::TransitionSpacing));
            }
        }
        #[cfg(all(kani, occura_loop))]
        {
            assert!(-86400 < min && max < 86400);
            validation::success(min, max);
            assert!(min <= initial as i64 && initial as i64 <= max);
            kani::cover!(changes.is_empty(), "accepted empty table");
            kani::cover!(
                changes.len() == 65536 && probe == 65534,
                "accepted last pair"
            );
            if probe < changes.len() {
                let offset = sample;
                assert!(min <= offset && offset <= max);
            }
            if probe < changes.len().saturating_sub(1) {
                assert!(spaced);
            }
        }
        Ok((min, max))
    }
    pub(super) fn overlap_transition(&self, earlier: i64, later: i64) -> Result<Instant, Error> {
        match &self.source {
            Source::Table(table) => {
                let i = table.changes.partition_point(|t| t.at.0 <= earlier);
                table
                    .changes
                    .get(i)
                    .filter(|t| t.at.0 <= later)
                    .map(|t| t.at)
                    .ok_or(Error::OutOfRange)
            }
            #[cfg(feature = "iana")]
            Source::Iana(zone) => {
                let at = Instant(zone.change_after(earlier)?);
                (at.0 <= later).then_some(at).ok_or(Error::OutOfRange)
            }
        }
    }
    pub fn version(&self) -> &str {
        match &self.source {
            Source::Table(table) => &table.version,
            #[cfg(feature = "iana")]
            Source::Iana(_) => jiff_tzdb::VERSION,
        }
    }
    pub fn name(&self) -> &str {
        match &self.source {
            Source::Table(table) => &table.name,
            #[cfg(feature = "iana")]
            Source::Iana(zone) => zone.name,
        }
    }
    // Whether every local label from the second civil day on resolves.
    // Caller tables can place changes that the classifier rejects.
    pub(super) fn total(&self) -> bool {
        !matches!(self.source, Source::Table(_))
    }

    /// The offset on the UTC interval (lo-3d, lo+4d], which holds every
    /// possible image of a local label in (lo-2d, lo+3d). Otherwise the
    /// single change in that interval, provided the interval (lo-3d, lo+5d]
    /// has no other change, so that labels in (lo-2d, lo+4d) have images
    /// determined by the two offsets on either side of it.
    #[cfg(feature = "iana")]
    pub(super) fn neighborhood(&self, lo: i64) -> Option<Neighborhood> {
        let Source::Iana(IanaZone { zone, .. }) = &self.source else {
            return None;
        };
        // For strides <= one day and a seed before the seek window,
        // visited local ticks fall strictly between lo-2d and lo+3d.
        // Include another day on both sides for every possible UTC image.
        if !(4 * DAY..END - 5 * DAY).contains(&lo) {
            return None;
        }
        let cycle = cycle(lo - 3 * DAY);
        let start = stamp(lo - 3 * DAY - cycle).ok()?;
        let near = Instant(lo + 4 * DAY - cycle).unix_seconds();
        let far = Instant(lo + 5 * DAY - cycle).unix_seconds();
        let before = i64::from(zone.to_offset(start).seconds());
        let mut changes = zone.following(start);
        let Some(change) = changes.next().filter(|c| c.timestamp().as_second() <= near) else {
            return Some(Neighborhood::Stable(before));
        };
        if changes
            .next()
            .is_some_and(|c| c.timestamp().as_second() <= far)
        {
            return None;
        }
        Some(Neighborhood::Change(Shift {
            at: Instant::from_unix(change.timestamp().as_second()).ok()?.0 + cycle,
            before,
            after: i64::from(change.offset().seconds()),
        }))
    }
    /// The local reading at an instant, which can leave the civil range.
    pub(super) fn reading(&self, t: i64) -> Result<i64, Error> {
        let offset = match &self.source {
            Source::Table(table) => {
                let i = table.changes.partition_point(|c| c.at.0 <= t);
                i.checked_sub(1)
                    .map_or(table.initial, |i| table.changes[i].offset)
            }
            #[cfg(feature = "iana")]
            Source::Iana(zone) => zone.zone.to_offset(stamp(t - cycle(t))?).seconds(),
        };
        Ok(t + i64::from(offset))
    }
    pub(super) fn mapping(&self, local: i64) -> Result<Mapping, Error> {
        match &self.source {
            Source::Table(table) => table_mapping(table.initial, &table.changes, local),
            #[cfg(feature = "iana")]
            Source::Iana(zone) => zone.mapping(local),
        }
    }
}

/// Classify a label by the last offset before it and the first change that
/// can affect it.
fn table_mapping(initial: i32, changes: &[Transition], local: i64) -> Result<Mapping, Error> {
    // Every possible UTC image lies within one day of the nominal coordinate.
    let i = changes.partition_point(|t| t.at.0 <= local - DAY);
    let old = if i == 0 {
        initial
    } else {
        changes[i - 1].offset
    };
    let mapping = if let Some(t) = changes.get(i) {
        resolution::classify(local, t.at.0, old, t.offset).map_err(|_| Error::OutOfRange)?
    } else {
        Mapping::Unique(local - i64::from(old))
    };
    Ok(mapping)
}
pub(super) fn apply(policy: Policy, mapping: Mapping) -> Result<Hits, Error> {
    policy.resolve(mapping).map_err(|err| match err {
        resolution::Error::MissingTime => Error::MissingTime,
        resolution::Error::RepeatedTime => Error::RepeatedTime,
        resolution::Error::OutOfRange => Error::OutOfRange,
    })
}

pub(super) fn hits(
    zone: Option<&Zone>,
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
    zone: Option<&Zone>,
    policy: Policy,
    local: i64,
    needed: core::ops::Range<i64>,
) -> Result<Candidate, Error> {
    let mapping = match zone {
        // Relevance and COUNT both need the mapping, so it comes first. It
        // resolves every label in the civil range, so it cannot raise here.
        Some(z) => z.mapping(local)?,
        None => Mapping::Unique(local),
    };
    relevant_mapped(mapping, policy, needed)
}

/// As `relevant_hits`, for a label whose mapping is already known.
pub(super) fn relevant_mapped(
    mapping: Mapping,
    policy: Policy,
    needed: core::ops::Range<i64>,
) -> Result<Candidate, Error> {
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
#[derive(Debug, Clone)]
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
        let zone =
            jiff::tz::TimeZone::tzif(canonical, data).map_err(|_| Error::Invalid(Reason::Tzif))?;
        Ok(Self {
            name: canonical,
            zone,
        })
    }
    /// A snapshot for compilation. It shares the loaded data, so repeated
    /// calls neither parse nor allocate.
    pub fn as_zone(&self) -> Zone {
        Zone {
            source: Source::Iana(self.clone()),
            min: -DAY,
            max: DAY,
        }
    }
    /// The first transition strictly after `t`.
    fn change_after(&self, t: i64) -> Result<i64, Error> {
        let cycle = cycle(t);
        let start = stamp(t - cycle)?;
        let change = self.zone.following(start).next().ok_or(Error::OutOfRange)?;
        Ok(Instant::from_unix(change.timestamp().as_second())?.0 + cycle)
    }
    /// Succeeds for every local label in the civil range.
    fn mapping(&self, local: i64) -> Result<Mapping, Error> {
        use jiff::tz::{AmbiguousOffset, TimeZone};
        let cycle = cycle(local);
        let wall = TimeZone::UTC.to_datetime(stamp(local - cycle)?);
        let utc = |off: jiff::tz::Offset| local - i64::from(off.seconds());
        Ok(match self.zone.to_ambiguous_timestamp(wall).offset() {
            AmbiguousOffset::Unambiguous { offset } => Mapping::Unique(utc(offset)),
            // From the last explicit transition on, jiff classifies labels by
            // the footer rule alone. If the rule has a change at that very
            // instant, jiff takes the offset before it from the rule, although
            // the data can give another. America/Nuuk is at -02 on both sides
            // of 2023-10-29T01:00Z where the rule goes from -01 to -02. The
            // offset at an instant is right, so ask whether the earlier
            // instant shows the label. A gap needs no such check: it lies
            // below the first label that the rule classifies.
            AmbiguousOffset::Fold { before, after } => {
                let earlier = utc(before);
                if self.zone.to_offset(stamp(earlier - cycle)?) == before {
                    Mapping::Overlap {
                        earlier,
                        later: utc(after),
                    }
                } else {
                    Mapping::Unique(utc(after))
                }
            }
            AmbiguousOffset::Gap { before, after } => {
                let backward = utc(after);
                Mapping::Gap {
                    backward,
                    forward: utc(before),
                    transition: self.change_after(backward)?,
                }
            }
        })
    }
}

/// Zones whose last explicit transition falls on a change of the footer rule
/// but comes from another offset than the rule has before it.
#[cfg(all(test, feature = "iana"))]
mod last_transition {
    use super::*;
    use alloc::vec::Vec;

    /// A version 2 file with one transition, from `old` to the second type.
    fn tzif(at: i64, old: i32, new: i32, dst: bool, footer: &str) -> Vec<u8> {
        let header = |times: u32, types: u32, chars: u32| {
            let mut out = Vec::from(*b"TZif2");
            out.extend([0; 15 + 12]);
            for n in [times, types, chars] {
                out.extend(n.to_be_bytes());
            }
            out
        };
        // The version 1 block is a placeholder that readers skip.
        let mut out = header(0, 1, 4);
        out.extend([0; 6]);
        out.extend(*b"-00\0");
        out.extend(header(1, 2, 8));
        out.extend(at.to_be_bytes());
        out.push(1);
        for (offset, dst, name) in [(old, false, 0), (new, dst, 4)] {
            out.extend(offset.to_be_bytes());
            out.extend([u8::from(dst), name]);
        }
        out.extend(if dst { *b"OLD\0-01\0" } else { *b"OLD\0-02\0" });
        out.extend(alloc::format!("\n{footer}\n").bytes());
        out
    }

    #[test]
    fn labels_follow_the_offset_in_force_before_it() {
        const FOOTER: &str = "<-02>2<-01>,M3.5.0/-1,M10.5.0/0";
        // 2023-10-29T01:00Z ends the rule's summer, 2024-03-31T01:00Z starts it.
        for (at, new, dst) in [(1_698_541_200, -7200, false), (1_711_846_800, -3600, true)] {
            for old in (-6 * 3600..=4 * 3600).step_by(900) {
                let data = tzif(at, old, new, dst, FOOTER);
                let zone = IanaZone {
                    name: "Test",
                    zone: jiff::tz::TimeZone::tzif("Test", &data).unwrap(),
                };
                let at = Instant::from_unix(at).unwrap().0;
                let (old, new) = (i64::from(old), i64::from(new));
                for step in -(12 * 60)..=12 * 60 {
                    let label = at + step * 60;
                    let (x, y) = (label - old, label - new);
                    // Invert the clock: `old` before `at`, `new` from it on.
                    let expected = match (x < at, y >= at) {
                        (true, true) => Mapping::Overlap {
                            earlier: x,
                            later: y,
                        },
                        (true, false) => Mapping::Unique(x),
                        (false, true) => Mapping::Unique(y),
                        (false, false) => Mapping::Gap {
                            backward: y,
                            transition: at,
                            forward: x,
                        },
                    };
                    let actual = zone.mapping(label);
                    assert_eq!(actual, Ok(expected), "{old} to {new}, minute {step}");
                }
            }
        }
    }
}

// Compare the full candidate path with local interval membership around
// one transition. The oracle never calls classify, resolve or mapping.
#[cfg(all(kani, not(feature = "iana")))]
#[kani::proof]
#[kani::unwind(5)]
fn counted_transition_image() {
    use resolution::{Gap, Overlap};
    let local: i64 = kani::any();
    let at: i64 = kani::any();
    let old: i32 = kani::any();
    let new: i32 = kani::any();
    kani::assume((0..END).contains(&local) && (0..END).contains(&at));
    kani::assume((-86399..=86399).contains(&old) && (-86399..=86399).contains(&new));
    let changes = [Transition {
        at: Instant(at),
        offset: new,
    }];
    let zone = Zone::new("test", "v", old, &changes).unwrap();
    let gap = match kani::any::<u8>() {
        0 => Gap::Skip,
        1 => Gap::ShiftForward,
        2 => Gap::ShiftBackward,
        3 => Gap::Transition,
        _ => Gap::Error,
    };
    let overlap = match kani::any::<u8>() {
        0 => Overlap::Earlier,
        1 => Overlap::Later,
        2 => Overlap::Both,
        3 => Overlap::Skip,
        _ => Overlap::Error,
    };
    let lo: i64 = kani::any();
    let hi: i64 = kani::any();
    kani::assume(lo < hi);
    let actual = relevant_hits(
        Some(&zone),
        Policy {
            gap,
            overlap,
            ..resolution::PRE_TRANSITION
        },
        local,
        lo..hi,
    );
    let a = i64::from(old);
    let b = i64::from(new);
    let start = at + a.min(b);
    let end = at + a.max(b);
    let early = local - a.max(b);
    let late = local - a.min(b);
    let empty = [None, None];
    let one = |t| [Some(t), None];
    let (first, last, expected) = if local < start {
        let t = local - a;
        (t, t, Ok(one(t)))
    } else if local >= end {
        let t = local - b;
        (t, t, Ok(one(t)))
    } else if a < b {
        (
            early,
            late,
            match gap {
                Gap::Skip => Ok(empty),
                Gap::ShiftForward => Ok(one(late)),
                Gap::ShiftBackward => Ok(one(early)),
                Gap::Transition => Ok(one(at)),
                Gap::Error => Err(Error::MissingTime),
            },
        )
    } else {
        (
            early,
            late,
            match overlap {
                Overlap::Earlier => Ok(one(early)),
                Overlap::Later => Ok(one(late)),
                Overlap::Both => Ok([Some(early), Some(late)]),
                Overlap::Skip => Ok(empty),
                Overlap::Error => Err(Error::RepeatedTime),
            },
        )
    };
    let visible = lo <= last && first < hi;
    kani::cover!(!visible && expected.is_err(), "hidden policy error");
    kani::cover!(
        !visible && matches!(expected, Ok([Some(_), Some(_)])),
        "hidden double image"
    );
    kani::cover!(
        visible && matches!(expected, Ok([Some(t), Some(u)]) if t >= 0 && u < END),
        "visible double image"
    );
    kani::cover!(visible && expected == Ok(empty), "skipped local time");
    kani::cover!(
        visible && matches!(expected, Ok([Some(t), _]) if t < 0),
        "underflowing image"
    );
    let result = match expected {
        _ if !visible => Ok((empty, expected.is_ok_and(|hits| hits != empty))),
        Ok([Some(t), u]) if t < 0 || u.unwrap_or(t) >= END => Err(Error::OutOfRange),
        other => other.map(|hits| (hits, hits != empty)),
    };
    assert!(actual.map(|c| (c.hits, c.consumes)) == result);
}

// Invert each UTC segment separately. This exercises both partition
// boundaries without using the engine's one-day search window as an oracle.
#[cfg(all(kani, not(feature = "iana")))]
#[kani::proof]
#[kani::unwind(5)]
fn two_transition_inverse() {
    let local: i64 = kani::any();
    let t: i64 = kani::any();
    let u: i64 = kani::any();
    kani::assume((0..END).contains(&local));
    kani::assume((0..END).contains(&t) && (0..END).contains(&u));
    kani::assume(u - t >= 172800);
    let offsets: [i32; 3] = kani::any();
    let [a, b, c] = offsets;
    kani::assume((-86399..=86399).contains(&a));
    kani::assume((-86399..=86399).contains(&b));
    kani::assume((-86399..=86399).contains(&c));
    let changes = [
        Transition {
            at: Instant(t),
            offset: b,
        },
        Transition {
            at: Instant(u),
            offset: c,
        },
    ];
    let zone = Zone::new("test", "v", a, &changes).unwrap();
    let x = local - i64::from(a);
    let y = local - i64::from(b);
    let z = local - i64::from(c);
    let first = x < t;
    let middle = t <= y && y < u;
    let last = u <= z;
    let expected = match (first, middle, last) {
        (true, false, false) => Mapping::Unique(x),
        (false, true, false) => Mapping::Unique(y),
        (false, false, true) => Mapping::Unique(z),
        (true, true, false) => Mapping::Overlap {
            earlier: x,
            later: y,
        },
        (false, true, true) => Mapping::Overlap {
            earlier: y,
            later: z,
        },
        (false, false, false) if y < t => Mapping::Gap {
            backward: y,
            transition: t,
            forward: x,
        },
        (false, false, false) => Mapping::Gap {
            backward: z,
            transition: u,
            forward: y,
        },
        (true, _, true) => unreachable!("nonadjacent segments cannot share an image"),
    };
    kani::cover!(first && middle, "first fold");
    kani::cover!(middle && last, "second fold");
    kani::cover!(!first && !middle && !last && y < t, "first gap");
    kani::cover!(!first && !middle && !last && y >= u, "second gap");
    kani::cover!(
        u - t == 172800 && local == t + 86400 && middle,
        "tight spacing"
    );
    kani::cover!(local == u + 86400 && last, "search past table");
    assert!(zone.mapping(local) == Ok(expected));
    assert!(local - zone.max <= x && x <= local - zone.min);
    assert!(local - zone.max <= y && y <= local - zone.min);
    assert!(local - zone.max <= z && z <= local - zone.min);
}

#[cfg(all(kani, occura_partition, not(feature = "iana")))]
mod partition_check {
    use super::*;
    use core::sync::atomic::{AtomicUsize, Ordering::Relaxed};

    // Ghost state for this single-threaded harness.
    static INDEX: AtomicUsize = AtomicUsize::new(usize::MAX);
    static PROBE: AtomicUsize = AtomicUsize::new(usize::MAX);
    static ANSWER: AtomicUsize = AtomicUsize::new(usize::MAX);

    // Overapproximate the library: return any in-bounds partition,
    // and evaluate the actual search predicate at an independent index.
    #[allow(dead_code)]
    struct Boundary<T>(core::marker::PhantomData<T>);
    #[allow(dead_code)]
    impl<T> Boundary<T> {
        fn boundary<P: FnMut(&T) -> bool>(xs: &[T], mut before: P) -> usize {
            let i: usize = kani::any();
            INDEX.store(i, Relaxed);
            if !xs.is_empty() {
                let j: usize = kani::any();
                kani::assume(j < xs.len());
                PROBE.store(j, Relaxed);
                ANSWER.store(before(&xs[j]) as usize, Relaxed);
            }
            kani::assume(i <= xs.len());
            i
        }
    }

    #[kani::proof]
    #[kani::unwind(3)]
    #[kani::stub(<[Transition]>::partition_point, Boundary::boundary)]
    fn indexed_mapping() {
        let changes = kani::arbitrary::any_slice_ref_unbounded::<Transition>();
        kani::assume(changes.len() <= 65536);
        let local: i64 = kani::any();
        kani::assume((0..END).contains(&local));
        let initial: i32 = kani::any();
        let actual = table_mapping(initial, changes, local);
        let i = INDEX.load(Relaxed);
        assert!(i <= changes.len());
        if !changes.is_empty() {
            let j = PROBE.load(Relaxed);
            let key_matches = ANSWER.load(Relaxed) == usize::from(changes[j].at.0 <= local - 86400);
            assert!(key_matches);
        }
        let previous = changes[..i].last().map_or(initial, |c| c.offset);
        let expected = match changes[i..].first() {
            Some(c) => resolution::classify(local, c.at.0, previous, c.offset).unwrap(),
            None => Mapping::Unique(local - i64::from(previous)),
        };
        assert!(actual.unwrap() == expected);
        kani::cover!(changes.is_empty(), "empty table");
        kani::cover!(changes.len() == 65536 && i == 0, "first transition");
        kani::cover!(changes.len() == 65536 && i == 32768, "interior");
        kani::cover!(i == 65536, "past last transition");
    }
}

// Three changes allow conflicting diagnoses in the two adjacent pairs.
// Use widened endpoint comparisons and inspect the extrema independently.
#[cfg(all(kani, not(feature = "iana")))]
#[kani::proof]
#[kani::unwind(5)]
fn zone_constructor() {
    let times: [i64; 3] = kani::any();
    let offsets: [i32; 4] = kani::any();
    let mut table = [Transition {
        at: Instant(0),
        offset: 0,
    }; 3];
    for j in 0..3 {
        kani::assume((0..END).contains(&times[j]));
        table[j] = Transition {
            at: Instant(times[j]),
            offset: offsets[j + 1],
        };
    }
    let n: usize = kani::any();
    kani::assume(n <= 3);
    let name = if kani::any() { "Test" } else { "" };
    let version = if kani::any() { "1" } else { "" };
    let result = Zone::new(name, version, offsets[0], &table[..n]);
    let mut invalid = false;
    for j in 0..=n {
        invalid |= !(-86399..=86399).contains(&offsets[j]);
    }
    let bad_pair = |j: usize| i128::from(times[j + 1]) < i128::from(times[j]) + 172800;
    let bad = if n >= 2 && bad_pair(0) {
        Some(0)
    } else if n == 3 && bad_pair(1) {
        Some(1)
    } else {
        None
    };
    if name.is_empty() || version.is_empty() {
        assert!(matches!(result, Err(Error::Invalid(_))));
    } else if invalid {
        assert!(matches!(result, Err(Error::Unsupported(_))));
    } else if let Some(j) = bad {
        kani::cover!(j == 1, "late rejection");
        if times[j] >= times[j + 1] {
            assert!(matches!(result, Err(Error::Invalid(_))));
        } else {
            assert!(matches!(result, Err(Error::Unsupported(_))));
        }
    } else {
        let z = result.unwrap();
        let Source::Table(owned) = &z.source;
        assert!(owned.changes.len() == n && owned.initial == offsets[0]);
        assert!(z.name() == name && z.version() == version);
        for j in 0..n {
            let kept = owned.changes[j];
            assert!(kept.at == table[j].at && kept.offset == table[j].offset);
        }
        let mut minimum = false;
        let mut maximum = false;
        for j in 0..=n {
            let value = i64::from(offsets[j]);
            assert!(z.min <= value && value <= z.max);
            minimum |= z.min == value;
            maximum |= z.max == value;
        }
        assert!(minimum && maximum);
        kani::cover!(n == 0, "constant offset");
        kani::cover!(
            n == 3 && z.min == -86399 && z.max == 86399,
            "offset extremes"
        );
    }
}

#[cfg(all(kani, occura_loop))]
mod validation {
    use core::sync::atomic::{AtomicI64, AtomicUsize, Ordering::Relaxed};

    // Observe the reached branch and running extrema independently of
    // the public return expression, in this single-threaded harness.
    pub const OFFSET: usize = 1;
    pub const ORDER: usize = 2;
    pub const SPACING: usize = 3;
    pub const SUCCESS: usize = 4;
    pub const SIZE: usize = 5;
    pub const IDENTITY: usize = 6;
    pub static BRANCH: AtomicUsize = AtomicUsize::new(usize::MAX);
    pub static LOW: AtomicI64 = AtomicI64::new(i64::MIN);
    pub static HIGH: AtomicI64 = AtomicI64::new(i64::MIN);

    pub fn record(code: usize) {
        BRANCH.store(code, Relaxed);
    }

    pub fn success(low: i64, high: i64) {
        LOW.store(low, Relaxed);
        HIGH.store(high, Relaxed);
        record(SUCCESS);
    }
}

#[cfg(all(kani, occura_loop))]
#[kani::proof]
#[kani::unwind(32)]
fn validated_offsets() {
    use core::sync::atomic::Ordering::Relaxed;
    use validation::*;

    let changes = kani::arbitrary::any_slice_ref_unbounded::<Transition>();
    let initial: i32 = kani::any();
    let name = if kani::any() { "test" } else { "" };
    let version = if kani::any() { "1" } else { "" };
    kani::cover!(changes.len() == 65536, "full constructor input");
    let result = Zone::validate(name, version, initial, changes);
    let branch = BRANCH.load(Relaxed);
    if changes.len() > 65536 {
        assert!(branch == SIZE);
        kani::cover!(name.is_empty(), "size precedes identity");
        assert!(result.unwrap_err() == Error::InputLimit);
    } else if name.is_empty() || version.is_empty() {
        assert!(branch == IDENTITY);
        assert!(result.unwrap_err() == Error::Invalid(Reason::ZoneIdentity));
    } else {
        match branch {
            OFFSET => assert!(result.unwrap_err() == Error::Unsupported(Reason::ZoneOffset)),
            ORDER => assert!(result.unwrap_err() == Error::Invalid(Reason::TransitionOrder)),
            SPACING => {
                assert!(result.unwrap_err() == Error::Unsupported(Reason::TransitionSpacing))
            }
            SUCCESS => {
                let (min, max) = result.unwrap();
                assert!(min == LOW.load(Relaxed));
                assert!(max == HIGH.load(Relaxed));
            }
            _ => unreachable!(),
        }
    }
}

#[cfg(all(kani, occura_small_set))]
impl Zone {
    /// Whether both own equal tables. Exhaustive patterns force new fields
    /// to be accounted for.
    pub(super) fn same_snapshot(&self, other: &Self) -> bool {
        let Self { source, min, max } = self;
        #[allow(irrefutable_let_patterns)]
        let (Source::Table(table), Source::Table(theirs)) = (source, &other.source) else {
            return false;
        };
        let Table {
            name,
            version,
            initial,
            changes,
        } = table;
        *min == other.min
            && *max == other.max
            && *initial == theirs.initial
            && *name == theirs.name
            && *version == theirs.version
            && changes.len() == theirs.changes.len()
            && changes
                .iter()
                .zip(theirs.changes.iter())
                .all(|(a, b)| a.at == b.at && a.offset == b.offset)
    }
}
