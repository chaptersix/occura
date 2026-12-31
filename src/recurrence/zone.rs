#[cfg(feature = "iana")]
use super::transition::Shift;
use super::{
    calendar::{DAY, END},
    resolution::{self, Hits, Mapping},
    Error, Instant, Policy, Reason,
};
use alloc::boxed::Box;
#[cfg(verus_keep_ghost)]
#[allow(unused_imports)]
use vstd::prelude::*;
// Ghost code for Verus. The published package leaves the files out, and an
// ordinary build never looks for them.
#[cfg(verus_keep_ghost)]
#[path = "../../formal/verus/zone_proof.rs"]
mod proof;
#[cfg(verus_keep_ghost)]
#[path = "../../formal/verus/zone_spec.rs"]
mod spec;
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
#[cfg_attr(verus_keep_ghost, verus_verify)]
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
        let (min, max) = validate(name, version, initial, changes)?;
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
    pub(super) fn overlap_transition(&self, earlier: i64, later: i64) -> Result<Instant, Error> {
        match &self.source {
            Source::Table(table) => {
                let i = passed(&table.changes, earlier);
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
                let i = passed(&table.changes, t);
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
            Source::Iana(_) => {
                let (min, max) = self.envelope();
                max - min
            }
            Source::Table(table) => table.width,
        }
    }
    /// The least and greatest offsets of the zone, so that the instants of a
    /// label `x` lie in `x - max..=x - min`. A table gives them with its
    /// initial offset. A bundled zone is read for them when first asked, while
    /// its `min` and `max` are bounds that need no search. It gives them as
    /// [`OffsetRange`] keeps them.
    #[cfg(feature = "iana")]
    pub(super) fn envelope(&self) -> (i64, i64) {
        match &self.source {
            Source::Iana(zone) => zone.range.get(|| zone.offset_range()),
            Source::Table(_) => (self.min, self.max),
        }
    }
    /// The local reading at an instant, which can leave the civil range.
    pub(super) fn reading(&self, t: i64) -> Result<i64, Error> {
        let offset = match &self.source {
            Source::Table(table) => {
                let i = passed(&table.changes, t);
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

/// The least and greatest offsets of an acceptable table.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        spec::validated(name@.len() == 0 || version@.len() == 0, initial, changes@, r),
        r is Ok ==> spec::valid(initial, changes@) && spec::sorted(changes@),
))]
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
    #[cfg(verus_keep_ghost)]
    proof! {
        if spec::spaced(changes@) {
            proof::spaced_sorted(changes@);
        }
    }
    if min <= -DAY || max >= DAY {
        return Err(Error::Unsupported(Reason::ZoneOffset));
    }
    match first_close(changes) {
        Some(i) if changes[i].at.0 <= changes[i - 1].at.0 => {
            Err(Error::Invalid(Reason::TransitionOrder))
        }
        Some(_) => Err(Error::Unsupported(Reason::TransitionSpacing)),
        None => Ok((min, max)),
    }
}

/// The least and greatest offsets of a table.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures spec::extremes(initial, changes@, r.0 as int, r.1 as int),
))]
fn offset_range(initial: i32, changes: &[Transition]) -> (i64, i64) {
    let mut min = i64::from(initial);
    let mut max = min;
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            i <= changes.len(),
            spec::extremes(initial, changes@.take(i as int), min as int, max as int),
        decreases changes.len() - i,
    ))]
    while i < changes.len() {
        #[cfg(verus_keep_ghost)]
        proof! {
            proof::widened(initial, changes@, i as int, (min, max));
        }
        (min, max) = widen((min, max), changes[i].offset);
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(changes@.take(i as int) == changes@);
    }
    (min, max)
}
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        r.0 == if offset < min { offset as i64 } else { min },
        r.1 == if offset > max { offset as i64 } else { max },
))]
fn widen((min, max): (i64, i64), offset: i32) -> (i64, i64) {
    (min.min(offset.into()), max.max(offset.into()))
}
/// The first change that is not two days or more after the one before it.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures
        r is None <==> spec::spaced(changes@),
        r matches Some(i) ==> spec::first_unspaced(changes@, i as int),
))]
fn first_close(changes: &[Transition]) -> Option<usize> {
    let mut i = 1;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            1 <= i,
            forall|k: int| 1 <= k < i && k < changes.len() ==> #[trigger] spec::spaced_at(changes@, k),
        decreases changes.len() - i,
    ))]
    while i < changes.len() {
        if !apart(changes[i - 1].at, changes[i].at) {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(!spec::spaced_at(changes@, i as int));
            }
            return Some(i);
        }
        i += 1;
    }
    None
}
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures r == (second.0 - first.0 >= 2 * DAY),
))]
fn apart(first: Instant, second: Instant) -> bool {
    // Wide enough for the distance between any two ticks.
    i128::from(second.0) - i128::from(first.0) >= i128::from(2 * DAY)
}
/// The number of changes at or before `t`, by binary search.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires spec::sorted(changes@),
    ensures
        r == spec::rank(changes@, t as int),
        r <= changes.len(),
))]
fn passed(changes: &[Transition], t: i64) -> usize {
    let (mut low, mut high) = (0, changes.len());
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            spec::sorted(changes@),
            low <= high <= changes.len(),
            forall|k: int| 0 <= k < low ==> #[trigger] spec::at(changes@, k) <= t,
            forall|k: int| high <= k < changes.len() ==> #[trigger] spec::at(changes@, k) > t,
        decreases high - low,
    ))]
    while low < high {
        let mid = low + (high - low) / 2;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|k: int| 0 <= k < mid implies
                #[trigger] spec::at(changes@, k) < spec::at(changes@, mid as int) by {}
            assert forall|k: int| mid < k < changes.len() implies
                spec::at(changes@, mid as int) < #[trigger] spec::at(changes@, k) by {}
        }
        if changes[mid].at.0 <= t {
            low = mid + 1;
        } else {
            high = mid;
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        proof::split_is_rank(changes@, t as int, low as int);
    }
    low
}
/// Classify a label by the last offset before it and the first change that
/// can affect it.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires
        spec::valid(initial, changes@),
        i64::MIN + DAY <= local <= i64::MAX - DAY,
    ensures
        r matches Ok(m)
            && spec::looked_up(initial, changes@, local) == Ok::<Mapping, resolution::Error>(m)
            && resolution::spec::ordered(m)
            && spec::agrees(initial, changes@, local as int, m),
))]
fn table_mapping(initial: i32, changes: &[Transition], local: i64) -> Result<Mapping, Error> {
    // Every possible UTC image lies within one day of the nominal coordinate.
    #[cfg(verus_keep_ghost)]
    proof! {
        proof::spaced_sorted(changes@);
        proof::rank_splits(changes@, local - DAY);
        proof::lookup_agrees(initial, changes@, local);
    }
    let i = passed(changes, local - DAY);
    let old = if i == 0 {
        initial
    } else {
        changes[i - 1].offset
    };
    let mapping = if let Some(t) = changes.get(i) {
        resolution::classify(local, t.at.0, old, t.offset).map_err(
            #[cfg_attr(verus_keep_ghost, verus_spec(e: Error =>
                ensures e == Error::OutOfRange,
            ))]
            |_e| Error::OutOfRange,
        )?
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
    range: OffsetRange,
}

/// Bounds on the offsets of a zone, once they have been asked for. To find
/// them takes longer than to load the zone. Both share one word, because every
/// plan and override holds a zone and code for a larger one is larger. So they
/// are whole steps of four seconds: the least offset rounded down and the
/// greatest one up, at most three seconds wider than the offsets themselves.
#[cfg(feature = "iana")]
#[derive(Debug)]
struct OffsetRange(AtomicU32);

#[cfg(feature = "iana")]
impl OffsetRange {
    /// It would be an offset of -4 seconds alone, which no zone has. One that
    /// did would be read again each time.
    const UNKNOWN: u32 = u32::MAX;
    const STEP: i64 = 4;
    const fn new() -> Self {
        Self(AtomicU32::new(Self::UNKNOWN))
    }
    /// Every thread that computes it finds the same numbers, so no order between
    /// them matters.
    fn get(&self, compute: impl FnOnce() -> (i64, i64)) -> (i64, i64) {
        let mut known = self.0.load(Ordering::Relaxed);
        if known == Self::UNKNOWN {
            // Offsets are less than two days, so each count of steps fits.
            let (min, max) = compute();
            let low = min.div_euclid(Self::STEP) as u16;
            let high = (max + Self::STEP - 1).div_euclid(Self::STEP) as u16;
            known = u32::from(low) << 16 | u32::from(high);
            self.0.store(known, Ordering::Relaxed);
        }
        let seconds = |steps: u32| i64::from(steps as u16 as i16) * Self::STEP;
        (seconds(known >> 16), seconds(known))
    }
}

#[cfg(feature = "iana")]
impl Clone for OffsetRange {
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
            range: OffsetRange::new(),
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
            range: OffsetRange::new(),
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
                    range: OffsetRange::new(),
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

#[cfg(all(test, feature = "iana"))]
mod offset_range_cache {
    use super::*;

    #[test]
    fn the_offsets_are_read_once_and_rounded_outward() {
        for (read, kept) in [
            ((-18000, -14400), (-18000, -14400)),
            ((-17762, 45185), (-17764, 45188)),
            ((-93599, 93599), (-93600, 93600)),
            ((0, 0), (0, 0)),
        ] {
            let range = OffsetRange::new();
            assert_eq!(range.get(|| read), kept);
            assert_eq!(range.clone().get(|| unreachable!()), kept);
        }
    }
}
