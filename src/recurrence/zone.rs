#[cfg(feature = "iana")]
use super::transition::Shift;
use super::{
    calendar::{DAY, END},
    resolution::{self, Hits, Mapping},
    Error, Instant, Policy, Reason,
};
use alloc::boxed::Box;
// Clones of a zone share its table where the target has reference counts that
// are safe to use from several threads. Elsewhere each clone copies it.
#[cfg(not(target_has_atomic = "ptr"))]
use alloc::boxed::Box as Shared;
#[cfg(target_has_atomic = "ptr")]
use alloc::sync::Arc as Shared;
#[cfg(feature = "iana")]
use core::sync::atomic::{AtomicU32, Ordering};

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
/// Every plan compiled in a zone keeps the snapshot. Clones share its data
/// and do not allocate. Only on a target without atomic pointers does the
/// clone of a zone from [`Zone::new`] copy its table.
#[derive(Debug, Clone)]
pub struct Zone {
    source: Source,
    pub(super) min: i64,
    pub(super) max: i64,
}
#[derive(Debug, Clone)]
enum Source {
    Table(Shared<Table>),
    #[cfg(feature = "iana")]
    Iana(IanaZone),
}
#[derive(Debug, Clone)]
struct Table {
    name: Box<str>,
    version: Box<str>,
    initial: i32,
    changes: Box<[Transition]>,
    /// The greatest offset less the least one, over the supported instants.
    width: i64,
}
impl Zone {
    /// Build a snapshot from caller-supplied transitions, for example to use
    /// zone data newer than the bundled release. `initial` is the offset in
    /// seconds east of UTC before the first transition. Choose a `version`
    /// that changes whenever the data does.
    ///
    /// ```
    /// use occura::recurrence::{Instant, Limits, Schedule, Transition, Zone, PRE_TRANSITION};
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
    /// let window = Instant::utc(2024, 3, 9, 0, 0, 0)?..Instant::utc(2024, 3, 12, 0, 0, 0)?;
    /// let page = plan.between(window, Limits::default())?;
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
        // Found once, since a query can ask for it for each range or member.
        let (least, greatest) = match changes.split_first() {
            // No supported instant has the initial offset.
            Some((first, rest)) if first.at.0 == 0 => offset_range(first.offset, rest),
            _ => (min, max),
        };
        Ok(Self {
            source: Source::Table(Shared::new(Table {
                name: name.into(),
                version: version.into(),
                initial,
                changes: changes.into(),
                width: greatest - least,
            })),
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
            return Err(Error::InputLimit);
        }
        if name.is_empty() || version.is_empty() {
            return Err(Error::Invalid(Reason::ZoneIdentity));
        }
        let (min, max) = offset_range(initial, changes);
        if min <= -DAY || max >= DAY {
            return Err(Error::Unsupported(Reason::ZoneOffset));
        }
        match first_close(changes) {
            Some(i) if changes[i].at <= changes[i - 1].at => {
                Err(Error::Invalid(Reason::TransitionOrder))
            }
            Some(_) => Err(Error::Unsupported(Reason::TransitionSpacing)),
            None => Ok((min, max)),
        }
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
    /// The least projection of a label in the gap of a change in
    /// `(t, t + 2d]`, or `i64::MAX` without one. It can precede `t`, as a gap
    /// is up to two days wide. Tables have no [`Neighborhood`] and need none
    /// of this.
    #[cfg(feature = "iana")]
    pub(super) fn first_gap_after(&self, mut t: i64) -> i64 {
        let end = t + 2 * DAY;
        let mut least = i64::MAX;
        while let Some((at, before, after)) = self.change_after(t).filter(|c| c.0 <= end) {
            if after > before {
                least = least.min(at - (after - before));
            }
            t = at;
        }
        least
    }
    /// The first transition strictly after `t`, with the offsets on its two
    /// sides, which can be equal. `None` without one, or if `t` is outside the
    /// supported instants.
    pub(super) fn change_after(&self, t: i64) -> Option<(i64, i64, i64)> {
        let before = self.reading(t).ok()? - t;
        match &self.source {
            Source::Table(table) => {
                let i = table.changes.partition_point(|c| c.at.0 <= t);
                let change = table.changes.get(i)?;
                Some((change.at.0, before, change.offset.into()))
            }
            #[cfg(feature = "iana")]
            Source::Iana(zone) => {
                let at = zone.change_after(t).ok()?;
                Some((at, before, self.reading(at).ok()? - at))
            }
        }
    }
    /// The greatest offset less the least one, over the supported instants.
    pub(super) fn offset_width(&self) -> i64 {
        match &self.source {
            #[cfg(feature = "iana")]
            Source::Iana(zone) => zone.width.get(|| {
                let (min, max) = zone.offset_range();
                max - min
            }),
            Source::Table(table) => table.width,
        }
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

/// The least and greatest offsets of a table.
fn offset_range(initial: i32, changes: &[Transition]) -> (i64, i64) {
    let mut min = i64::from(initial);
    let mut max = min;
    let mut i = 0;
    #[cfg_attr(
        all(kani, occura_loop),
        kani::loop_invariant(validation::bounded(changes, i, initial, min, max))
    )]
    #[cfg_attr(all(kani, occura_loop), kani::loop_modifies(&i, &min, &max, &validation::RANGE))]
    while i < changes.len() {
        (min, max) = widen((min, max), changes[i].offset);
        i += 1;
    }
    (min, max)
}
fn widen((min, max): (i64, i64), offset: i32) -> (i64, i64) {
    (min.min(offset.into()), max.max(offset.into()))
}
/// The first change that is not two days or more after the one before it.
fn first_close(changes: &[Transition]) -> Option<usize> {
    let mut i = 1;
    #[cfg_attr(
        all(kani, occura_loop),
        kani::loop_invariant(validation::spaced(changes, i))
    )]
    #[cfg_attr(all(kani, occura_loop), kani::loop_modifies(&i, &validation::PAIRS))]
    while i < changes.len() {
        if !apart(changes[i - 1].at, changes[i].at) {
            return Some(i);
        }
        i += 1;
    }
    None
}
fn apart(first: Instant, second: Instant) -> bool {
    // Saturation keeps the sign and any distance beyond two days.
    second.0.saturating_sub(first.0) >= 2 * DAY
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
    width: Width,
}

/// The distance between the offsets of a zone, once it has been asked for. To
/// find it takes longer than to load the zone.
#[cfg(feature = "iana")]
#[derive(Debug)]
struct Width(AtomicU32);

#[cfg(feature = "iana")]
impl Width {
    const UNKNOWN: u32 = u32::MAX;
    const fn new() -> Self {
        Self(AtomicU32::new(Self::UNKNOWN))
    }
    /// Every thread that computes it finds the same number, so no order between
    /// them matters.
    fn get(&self, compute: impl FnOnce() -> i64) -> i64 {
        let known = self.0.load(Ordering::Relaxed);
        if known != Self::UNKNOWN {
            return i64::from(known);
        }
        let width = compute();
        if let Ok(known) = u32::try_from(width) {
            self.0.store(known, Ordering::Relaxed);
        }
        width
    }
}

#[cfg(feature = "iana")]
impl Clone for Width {
    fn clone(&self) -> Self {
        Self(AtomicU32::new(self.0.load(Ordering::Relaxed)))
    }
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
            width: Width::new(),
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
    /// The least and greatest offsets at supported instants.
    ///
    /// `min` and `max` of the zone are bounds that need no search. Here the
    /// changes are read until the annual rule has repeated, which the last
    /// explicit change of every bundled zone precedes by more than a year.
    fn offset_range(&self) -> (i64, i64) {
        const YEAR_2100: i64 = 4_102_444_800;
        let start = jiff::Timestamp::from_second(Instant(0).unix_seconds());
        let Ok(start) = start else {
            return (-DAY, DAY);
        };
        let first = i64::from(self.zone.to_offset(start).seconds());
        self.zone
            .following(start)
            .take_while(|change| change.timestamp().as_second() < YEAR_2100)
            .fold((first, first), |range, change| {
                widen(range, change.offset().seconds())
            })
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

#[cfg(all(test, feature = "iana"))]
impl IanaZone {
    /// A zone that is read as the bundled ones are, from the arguments of
    /// [`Zone::new`]. It can hold changes that no bundled zone has.
    pub(super) fn of_changes(initial: i32, changes: &[Transition]) -> Self {
        use alloc::vec::Vec;
        let offsets = || core::iter::once(initial).chain(changes.iter().map(|c| c.offset));
        let header = |times: u32, types: u32| {
            let mut out = Vec::from(*b"TZif2");
            out.extend([0; 15 + 12]);
            for n in [times, types, 4] {
                out.extend(n.to_be_bytes());
            }
            out
        };
        // The version 1 block is a placeholder that readers skip.
        let mut data = header(0, 1);
        data.extend([0; 6]);
        data.extend(*b"-00\0");
        let count = u32::try_from(changes.len()).unwrap();
        data.extend(header(count, count + 1));
        for change in changes {
            data.extend(change.at.unix_seconds().to_be_bytes());
        }
        data.extend((1..).take(changes.len()));
        for offset in offsets() {
            data.extend(offset.to_be_bytes());
            data.extend([0, 0]);
        }
        // Without a rule in the footer the last offset stays.
        data.extend(*b"-00\0\n\n");
        Self {
            name: "Test",
            zone: jiff::tz::TimeZone::tzif("Test", &data).unwrap(),
            width: Width::new(),
        }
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
                    width: Width::new(),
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
#[cfg_attr(test, mutants::skip)] // exclude_re does not reach struct fields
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

// Observe the loops of Zone::validate through the functions that they call for
// each entry and each pair. The stubs keep witnesses, which nothing in the
// loops reads, and answer as widen_domain and apart_domain specify.
#[cfg(all(kani, occura_loop))]
mod validation {
    use super::*;
    use core::sync::atomic::{AtomicI64, AtomicUsize, Ordering::Relaxed};

    // Written in the loop of offset_range. Zero denotes the initial offset.
    // Each other witness is one past the index of the transition where that
    // bound was attained.
    pub struct Witness {
        seen: AtomicUsize,
        low: AtomicUsize,
        high: AtomicUsize,
    }
    pub static RANGE: Witness = Witness {
        seen: AtomicUsize::new(0),
        low: AtomicUsize::new(0),
        high: AtomicUsize::new(0),
    };
    // Written in the loop of first_close: the pairs seen, and the last one.
    pub struct Pairs {
        seen: AtomicUsize,
        first: AtomicI64,
        second: AtomicI64,
    }
    pub static PAIRS: Pairs = Pairs {
        seen: AtomicUsize::new(0),
        first: AtomicI64::new(0),
        second: AtomicI64::new(0),
    };
    // One arbitrary entry and the pair that it starts. Nothing in Zone
    // depends on it.
    static PROBE: AtomicUsize = AtomicUsize::new(0);

    fn offset(changes: &[Transition], initial: i32, witness: usize) -> i64 {
        i64::from(if witness == 0 {
            initial
        } else {
            changes[witness - 1].offset
        })
    }

    pub fn bounded(changes: &[Transition], i: usize, initial: i32, min: i64, max: i64) -> bool {
        let (low, high) = (RANGE.low.load(Relaxed), RANGE.high.load(Relaxed));
        let probe = PROBE.load(Relaxed);
        i <= changes.len()
            && RANGE.seen.load(Relaxed) == i
            && low <= i
            && high <= i
            && min == offset(changes, initial, low)
            && max == offset(changes, initial, high)
            && (min..=max).contains(&i64::from(initial))
            && (probe >= i || (min..=max).contains(&i64::from(changes[probe].offset)))
    }

    fn observed_widen((min, max): (i64, i64), offset: i32) -> (i64, i64) {
        let seen = RANGE.seen.load(Relaxed) + 1;
        RANGE.seen.store(seen, Relaxed);
        let offset = i64::from(offset);
        if offset < min {
            RANGE.low.store(seen, Relaxed);
        }
        if offset > max {
            RANGE.high.store(seen, Relaxed);
        }
        widened((min, max), offset)
    }

    fn widened((min, max): (i64, i64), offset: i64) -> (i64, i64) {
        (
            if offset < min { offset } else { min },
            if offset > max { offset } else { max },
        )
    }

    fn two_days(first: i64, second: i64) -> bool {
        i128::from(first) + 172800 <= i128::from(second)
    }

    pub fn spaced(changes: &[Transition], i: usize) -> bool {
        let probe = PROBE.load(Relaxed);
        1 <= i
            && (i <= changes.len() || i == 1)
            && PAIRS.seen.load(Relaxed) == i - 1
            && (probe >= i - 1 || two_days(changes[probe].at.0, changes[probe + 1].at.0))
    }

    fn observed_apart(first: Instant, second: Instant) -> bool {
        PAIRS.seen.store(PAIRS.seen.load(Relaxed) + 1, Relaxed);
        PAIRS.first.store(first.0, Relaxed);
        PAIRS.second.store(second.0, Relaxed);
        two_days(first.0, second.0)
    }

    #[kani::proof]
    fn widen_domain() {
        let (range, offset): ((i64, i64), i32) = kani::any();
        assert!(widen(range, offset) == widened(range, i64::from(offset)));
    }

    #[kani::proof]
    fn apart_domain() {
        let (first, second) = (Instant(kani::any()), Instant(kani::any()));
        assert!(apart(first, second) == two_days(first.0, second.0));
        kani::cover!(first == second, "equal");
        kani::cover!(first.0 == 0 && second.0 == 172800, "two days");
    }

    #[kani::proof]
    #[kani::stub(widen, observed_widen)]
    #[kani::stub(apart, observed_apart)]
    #[kani::unwind(32)]
    fn validated_offsets() {
        let changes = kani::arbitrary::any_slice_ref_unbounded::<Transition>();
        let initial: i32 = kani::any();
        let name = if kani::any() { "test" } else { "" };
        let version = if kani::any() { "1" } else { "" };
        // Loop contracts start statics with arbitrary values.
        let probe: usize = kani::any();
        PROBE.store(probe, Relaxed);
        RANGE.seen.store(0, Relaxed);
        RANGE.low.store(0, Relaxed);
        RANGE.high.store(0, Relaxed);
        PAIRS.seen.store(0, Relaxed);
        kani::cover!(changes.len() == 65536, "full constructor input");
        let result = Zone::validate(name, version, initial, changes);

        if changes.len() > 65536 {
            kani::cover!(name.is_empty(), "size precedes identity");
            assert!(result.unwrap_err() == Error::InputLimit);
            return;
        }
        if name.is_empty() || version.is_empty() {
            assert!(result.unwrap_err() == Error::Invalid(Reason::ZoneIdentity));
            return;
        }
        // The first loop has passed every entry, and its bounds are attained.
        let seen = RANGE.seen.load(Relaxed);
        assert!(seen == changes.len());
        let (low, high) = (RANGE.low.load(Relaxed), RANGE.high.load(Relaxed));
        let min = offset(changes, initial, low);
        let max = offset(changes, initial, high);
        assert!(min <= i64::from(initial) && i64::from(initial) <= max);
        if probe < changes.len() {
            let sample = i64::from(changes[probe].offset);
            assert!(min <= sample && sample <= max);
        }
        kani::cover!(low == 65536, "last entry is minimum");
        kani::cover!(high == 65536, "last entry is maximum");
        let bad_offset = min <= -86400 || max >= 86400;
        if bad_offset {
            kani::cover!(low == 65536 && min <= -86400, "invalid final offset");
            assert!(result.unwrap_err() == Error::Unsupported(Reason::ZoneOffset));
            return;
        }
        // The pair that ended the second loop is one of the table.
        let pairs = PAIRS.seen.load(Relaxed);
        let (first, second) = (PAIRS.first.load(Relaxed), PAIRS.second.load(Relaxed));
        let delta = i128::from(second) - i128::from(first);
        match result {
            Err(Error::Invalid(Reason::TransitionOrder)) => {
                assert!(delta <= 0);
                kani::cover!(delta == 0, "duplicate transition");
            }
            Err(Error::Unsupported(Reason::TransitionSpacing)) => {
                assert!(0 < delta && delta < 172800);
                kani::cover!(delta == 172799, "one second short");
            }
            Err(_) => unreachable!(),
            Ok(bounds) => {
                assert!(bounds == (min, max));
                assert!(-86400 < min && max < 86400);
                assert!(pairs == changes.len().saturating_sub(1));
                if probe < pairs {
                    let spaced = two_days(changes[probe].at.0, changes[probe + 1].at.0);
                    assert!(spaced);
                }
                kani::cover!(changes.is_empty(), "accepted empty table");
                kani::cover!(pairs == 65535 && probe == 65534, "accepted last pair");
                return;
            }
        }
        assert!(changes[pairs - 1].at.0 == first && changes[pairs].at.0 == second);
        if probe < pairs - 1 {
            let earlier = two_days(changes[probe].at.0, changes[probe + 1].at.0);
            assert!(earlier);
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
            width,
        } = &**table;
        *min == other.min
            && *max == other.max
            && *initial == theirs.initial
            && *width == theirs.width
            && *name == theirs.name
            && *version == theirs.version
            && changes.len() == theirs.changes.len()
            && changes
                .iter()
                .zip(theirs.changes.iter())
                .all(|(a, b)| a.at == b.at && a.offset == b.offset)
    }
}

/// From the name of a zone, as a TZID writes it, to the zone.
///
/// A closure from `&str` implements it, for example to map the names of
/// Windows zones. A zone is used whatever its own name is. A name that is not
/// known is [`Error::MissingZone`], never UTC or another default.
///
/// ```
/// use occura::recurrence::{Error, Zone, Zones};
///
/// let zones = |name: &str| match name {
///     "Office" => Zone::new("Office", "1", 3600, &[]),
///     _ => Err(Error::MissingZone),
/// };
/// assert_eq!(zones.zone("Office")?.name(), "Office");
/// assert_eq!(zones.zone("Home").err(), Some(Error::MissingZone));
/// # Ok::<(), Error>(())
/// ```
#[cfg(feature = "ical")]
pub trait Zones {
    /// The zone of that name.
    ///
    /// # Errors
    ///
    /// [`Error::MissingZone`] for an unknown name. Any other error is one of
    /// building the zone.
    fn zone(&self, name: &str) -> Result<Zone, Error>;
}

#[cfg(feature = "ical")]
impl<F: Fn(&str) -> Result<Zone, Error>> Zones for F {
    fn zone(&self, name: &str) -> Result<Zone, Error> {
        self(name)
    }
}

/// The names of the bundled IANA data, spelled exactly as there. Each call
/// loads the zone.
#[cfg(all(feature = "ical", feature = "iana"))]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub struct IanaZones;

#[cfg(all(feature = "ical", feature = "iana"))]
impl Zones for IanaZones {
    fn zone(&self, name: &str) -> Result<Zone, Error> {
        IanaZone::load(name).map(|zone| zone.as_zone())
    }
}
