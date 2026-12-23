//! The bundled zone data against an independent reading of it.
//!
//! The proofs trust the zone provider: jiff reading the TZif data in
//! jiff-tzdb. This target checks what the engine takes from it. The
//! reference side is [tzif_model], written from RFC 9636 alone. The
//! contract is listed in docs/verification.md, "Zone provider contract".
//!
//! Four readers are compared with the reference:
//!
//! * jiff itself;
//! * the engine's own `zone.rs`, compiled into this crate so that its
//!   private functions can be called;
//! * `Zone::preview`, the public classification of a local label;
//! * `Plan::next` on daily rules, the public path through the shortcut that
//!   looks for offset changes around a cursor.
//!
//! Times are ticks: seconds since 0001-01-01T00:00:00, in UTC for an
//! instant and on the wall clock for a label.

use occura::recurrence as public;
use std::{collections::BTreeMap, ops::Range};

// The engine's zone source and the modules it uses. The few items it takes
// from calendar.rs and transition.rs are copied.
extern crate alloc;
#[allow(dead_code)]
#[path = "../src/recurrence/reason.rs"]
mod reason;
#[allow(dead_code)]
#[path = "../src/recurrence/resolution.rs"]
mod resolution;
#[allow(dead_code)]
#[path = "../src/recurrence/zone.rs"]
mod zone;
mod calendar {
    pub const DAY: i64 = super::DAY;
    pub const END: i64 = super::END;
    #[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
    pub struct Instant(pub i64);
    impl Instant {
        pub fn from_unix(seconds: i64) -> Result<Self, super::Error> {
            let tick = seconds + super::EPOCH;
            let inside = (0..END).contains(&tick);
            inside.then_some(Self(tick)).ok_or(super::Error::OutOfRange)
        }
        pub fn unix_seconds(self) -> i64 {
            self.0 - super::EPOCH
        }
    }
}
mod transition {
    pub struct Shift {
        pub at: i64,
        pub before: i64,
        pub after: i64,
    }
}
use calendar::Instant;
use reason::Reason;
use resolution::Policy;
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Error {
    Invalid(Reason),
    Unsupported(Reason),
    MissingZone,
    OutOfRange,
    InputLimit,
    MissingTime,
    RepeatedTime,
}

mod tzif_model;

const DAY: i64 = 86_400;
/// 1970-01-01 and 10000-01-01.
const EPOCH: i64 = 719_162 * DAY;
const END: i64 = 3_652_059 * DAY;
/// 400 Gregorian years.
const CYCLE: i64 = 146_097 * DAY;
/// From here on the engine asks about the instant one cycle earlier.
const SHIFTED: i64 = END - 10 * DAY;
/// jiff's last timestamp, 9999-12-30T22:00:00Z.
const JIFF_MAX: i64 = END - 26 * 3600;

/// Tick at which a year begins, for years 1 to 10000.
fn jan(year: i64) -> i64 {
    let n = year - 1;
    (365 * n + n / 4 - n / 100 + n / 400) * DAY
}

// ---------------------------------------------------------------- answers

/// What a local label means, with the offsets on both sides of the change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Label {
    Unique { offset: i64 },
    Gap { at: i64, before: i64, after: i64 },
    Overlap { at: i64, before: i64, after: i64 },
}

/// What surrounds a cursor. See `Zone::neighborhood`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Around {
    Stable(i64),
    Change { at: i64, before: i64, after: i64 },
    Several,
}

/// A reader of zone data. `None` means that the question is outside what
/// the reader supports, and it is not counted as a probe.
trait Reader {
    fn offset(&self, t: i64) -> Option<i64>;
    /// First change strictly after `t`. An inner `None` means no change.
    fn next(&self, t: i64) -> Option<Option<i64>>;
    fn label(&self, l: i64) -> Option<Label>;
    fn around(&self, lo: i64) -> Option<Around>;
}

/// The reference as a table over all years, one year past the end.
#[derive(Clone)]
struct Table {
    /// Every change, also those that keep the offset.
    at: Vec<i64>,
    /// `offset[i]` holds before `at[i]`, and the last one after all.
    offset: Vec<i64>,
    /// Indexes into `at` of the changes that alter the offset.
    real: Vec<usize>,
}

impl Table {
    fn new(zone: &tzif_model::Zone) -> Self {
        let (from, to) = (-3 * DAY - EPOCH, jan(10_000) + 366 * DAY - EPOCH);
        let changes = zone.changes(from, to);
        let mut offset = vec![i64::from(zone.kind(from - 1).offset)];
        offset.extend(changes.iter().map(|c| i64::from(c.kind.offset)));
        let at = changes.iter().map(|c| c.at + EPOCH).collect();
        Self::from_parts(at, offset)
    }
    fn from_parts(at: Vec<i64>, offset: Vec<i64>) -> Self {
        let real = (0..at.len())
            .filter(|&i| offset[i] != offset[i + 1])
            .collect();
        Self { at, offset, real }
    }
    fn after(&self, t: i64) -> usize {
        self.at.partition_point(|&a| a <= t)
    }
}

impl Reader for Table {
    fn offset(&self, t: i64) -> Option<i64> {
        Some(self.offset[self.after(t)])
    }
    fn next(&self, t: i64) -> Option<Option<i64>> {
        Some(self.at.get(self.after(t)).copied())
    }
    /// Try each stretch of constant offset near the label. A stretch holds
    /// the label if the instant that shows it there lies in the stretch.
    fn label(&self, l: i64) -> Option<Label> {
        // Changes that could matter are within a day. Look at two.
        let lo = self.real.partition_point(|&i| self.at[i] <= l - 2 * DAY);
        let hi = self.real.partition_point(|&i| self.at[i] <= l + 2 * DAY);
        let side = |k: usize| match self.real.get(k) {
            Some(&i) => self.offset[i],
            None => *self.offset.last().unwrap(),
        };
        let mut found = Vec::new();
        for k in lo..=hi {
            let start = k.checked_sub(1).map_or(i64::MIN, |p| self.at[self.real[p]]);
            let stop = self.real.get(k).map_or(i64::MAX, |&i| self.at[i]);
            if (start..stop).contains(&(l - side(k))) {
                found.push(k);
            }
        }
        Some(match found[..] {
            [k] => Label::Unique { offset: side(k) },
            [k, m] if m == k + 1 => Label::Overlap {
                at: self.at[self.real[k]],
                before: side(k),
                after: side(m),
            },
            [] => {
                let skipped: Vec<usize> = (lo..hi)
                    .filter(|&k| {
                        let at = self.at[self.real[k]];
                        l - side(k) >= at && l - side(k + 1) < at
                    })
                    .collect();
                assert_eq!(skipped.len(), 1, "label {l} skipped by {skipped:?}");
                let k = skipped[0];
                Label::Gap {
                    at: self.at[self.real[k]],
                    before: side(k),
                    after: side(k + 1),
                }
            }
            _ => panic!("label {l} occurs in stretches {found:?}"),
        })
    }
    fn around(&self, lo: i64) -> Option<Around> {
        if !(4 * DAY..END - 5 * DAY).contains(&lo) {
            return None;
        }
        let i = self.after(lo - 3 * DAY);
        let near = |i: usize, by: i64| self.at.get(i).is_some_and(|&a| a <= lo + by);
        Some(if !near(i, 4 * DAY) {
            Around::Stable(self.offset[i])
        } else if near(i + 1, 5 * DAY) {
            Around::Several
        } else {
            Around::Change {
                at: self.at[i],
                before: self.offset[i],
                after: self.offset[i + 1],
            }
        })
    }
}

// ---------------------------------------------------------------- readers

/// jiff, called as the engine calls it but without the 400-year shift.
struct Jiff(jiff::tz::TimeZone);

impl Jiff {
    fn new(name: &str, data: &[u8]) -> Result<Self, jiff::Error> {
        jiff::tz::TimeZone::tzif(name, data).map(Self)
    }
    fn stamp(t: i64) -> Option<jiff::Timestamp> {
        (t <= JIFF_MAX).then(|| jiff::Timestamp::from_second(t - EPOCH).unwrap())
    }
}

impl Reader for Jiff {
    fn offset(&self, t: i64) -> Option<i64> {
        Some(self.0.to_offset(Self::stamp(t)?).seconds().into())
    }
    fn next(&self, t: i64) -> Option<Option<i64>> {
        let change = self.0.following(Self::stamp(t)?).next();
        Some(change.map(|c| c.timestamp().as_second() + EPOCH))
    }
    fn label(&self, l: i64) -> Option<Label> {
        use jiff::tz::{AmbiguousOffset::*, TimeZone};
        let wall = TimeZone::UTC.to_datetime(Self::stamp(l)?);
        let pair = |before: jiff::tz::Offset, after: jiff::tz::Offset| {
            let (before, after) = (i64::from(before.seconds()), i64::from(after.seconds()));
            let at = self.next(l - before.max(after))??;
            Some((at, before, after))
        };
        Some(match self.0.to_ambiguous_timestamp(wall).offset() {
            Unambiguous { offset } => Label::Unique {
                offset: offset.seconds().into(),
            },
            Gap { before, after } => {
                let (at, before, after) = pair(before, after)?;
                Label::Gap { at, before, after }
            }
            Fold { before, after } => {
                let (at, before, after) = pair(before, after)?;
                Label::Overlap { at, before, after }
            }
        })
    }
    fn around(&self, _: i64) -> Option<Around> {
        None
    }
}

/// The engine's zone.rs.
struct Engine(zone::Zone);

impl Engine {
    fn load(name: &str) -> Self {
        Self(zone::IanaZone::load(name).unwrap().as_zone())
    }
}

impl Reader for Engine {
    fn offset(&self, t: i64) -> Option<i64> {
        (0..END)
            .contains(&t)
            .then(|| self.0.reading(t).unwrap() - t)
    }
    fn next(&self, t: i64) -> Option<Option<i64>> {
        (0..END).contains(&t).then(|| {
            let change = self.0.overlap_transition(t, i64::MAX);
            change.ok().map(|at| at.unix_seconds() + EPOCH)
        })
    }
    fn label(&self, l: i64) -> Option<Label> {
        use resolution::Mapping::*;
        if !(0..END).contains(&l) {
            return None;
        }
        Some(match self.0.mapping(l).unwrap() {
            Unique(t) => Label::Unique { offset: l - t },
            Gap {
                backward,
                transition,
                forward,
            } => Label::Gap {
                at: transition,
                before: l - forward,
                after: l - backward,
            },
            Overlap { earlier, later } => Label::Overlap {
                at: self.next(earlier)??,
                before: l - earlier,
                after: l - later,
            },
        })
    }
    fn around(&self, lo: i64) -> Option<Around> {
        if !(4 * DAY..END - 5 * DAY).contains(&lo) {
            assert!(self.0.neighborhood(lo).is_none());
            return None;
        }
        Some(match self.0.neighborhood(lo) {
            None => Around::Several,
            Some(zone::Neighborhood::Stable(offset)) => Around::Stable(offset),
            Some(zone::Neighborhood::Change(s)) => Around::Change {
                at: s.at,
                before: s.before,
                after: s.after,
            },
        })
    }
}

/// The published crate, through `Zone::preview` alone.
struct Preview(public::Zone);

impl Preview {
    fn load(name: &str) -> Self {
        let zone = public::IanaZone::load(name).unwrap();
        let zone = zone.as_zone();
        assert_eq!(zone.name(), name);
        assert_eq!(zone.version(), jiff_tzdb::VERSION);
        Self(zone)
    }
}

/// The civil label at a tick, through the public UTC conversion.
fn civil(l: i64) -> String {
    let text = public::Instant::from_unix(l - EPOCH).unwrap().to_string();
    text.trim_end_matches('Z').to_string()
}

impl Reader for Preview {
    fn offset(&self, _: i64) -> Option<i64> {
        None
    }
    fn next(&self, _: i64) -> Option<Option<i64>> {
        None
    }
    fn label(&self, l: i64) -> Option<Label> {
        if !(0..END).contains(&l) {
            return None;
        }
        let split = |c: public::OffsetChange| {
            (
                c.at.unix_seconds() + EPOCH,
                i64::from(c.before),
                i64::from(c.after),
            )
        };
        let label = civil(l).parse().unwrap();
        Some(match self.0.preview(label).unwrap().mapping() {
            public::LocalMapping::Unique { offset } => Label::Unique {
                offset: offset.into(),
            },
            public::LocalMapping::Gap(c) => {
                let (at, before, after) = split(c);
                Label::Gap { at, before, after }
            }
            public::LocalMapping::Overlap(c) => {
                let (at, before, after) = split(c);
                Label::Overlap { at, before, after }
            }
        })
    }
    fn around(&self, _: i64) -> Option<Around> {
        None
    }
}

// ---------------------------------------------------------------- probes

/// One wrong answer of one reader.
#[derive(Clone, Debug)]
struct Difference {
    zone: &'static str,
    reader: &'static str,
    kind: &'static str,
    /// The instant, label or cursor asked about.
    t: i64,
    text: String,
}

/// Counts of what ran, and the differences found.
#[derive(Clone, Debug, Default)]
struct Tally {
    transitions: u64,
    instants: u64,
    nexts: u64,
    labels: u64,
    gaps: u64,
    overlaps: u64,
    cursors: u64,
    rules: u64,
    faults: u64,
    /// At most `KEPT` differences for each zone and reader.
    found: Vec<Difference>,
}

const KEPT: usize = 1000;

impl Tally {
    fn add(&mut self, other: &Self) {
        self.transitions += other.transitions;
        self.instants += other.instants;
        self.nexts += other.nexts;
        self.labels += other.labels;
        self.gaps += other.gaps;
        self.overlaps += other.overlaps;
        self.cursors += other.cursors;
        self.rules += other.rules;
        self.faults += other.faults;
        self.found.extend(other.found.iter().cloned());
    }
    /// Name the zone and reader of a tally that covers one of each.
    fn named(mut self, zone: &'static str, reader: &'static str) -> Self {
        for d in &mut self.found {
            (d.zone, d.reader) = (zone, reader);
        }
        self
    }
    /// The first difference of each reader and kind.
    fn first(&self) -> BTreeMap<(&str, &str), &str> {
        let mut first = BTreeMap::new();
        for d in &self.found {
            first.entry((d.reader, d.kind)).or_insert(d.text.as_str());
        }
        first
    }
    fn compare<T: PartialEq + std::fmt::Debug>(
        &mut self,
        kind: &'static str,
        t: i64,
        got: T,
        want: T,
    ) {
        if got != want {
            self.faults += 1;
            if self.found.len() < KEPT {
                self.found.push(Difference {
                    zone: "",
                    reader: "",
                    kind,
                    t,
                    text: format!("{kind} at {}: got {got:?}, want {want:?}", show(t)),
                });
            }
        }
    }
    fn instant(&mut self, reader: &dyn Reader, table: &Table, t: i64) {
        if let Some(got) = reader.offset(t) {
            self.instants += 1;
            self.compare("offset", t, got, table.offset(t).unwrap());
        }
        if let Some(got) = reader.next(t) {
            self.nexts += 1;
            // A reader may stop at the end of the supported range. The
            // engine asks only where a change follows within two days.
            let want = table.next(t).unwrap();
            if got.is_some() || want.is_some_and(|w| w <= JIFF_MAX) {
                self.compare("next change", t, got, want);
            }
        }
    }
    fn label(&mut self, reader: &dyn Reader, table: &Table, l: i64) {
        if let Some(got) = reader.label(l) {
            let want = table.label(l).unwrap();
            self.labels += 1;
            match want {
                Label::Unique { .. } => {}
                Label::Gap { .. } => self.gaps += 1,
                Label::Overlap { .. } => self.overlaps += 1,
            }
            self.compare("label", l, got, want);
        }
    }
    fn cursor(&mut self, reader: &dyn Reader, table: &Table, lo: i64) {
        if let Some(got) = reader.around(lo) {
            self.cursors += 1;
            self.compare("neighborhood", lo, got, table.around(lo).unwrap());
        }
    }
}

fn counts(t: &Tally) -> String {
    format!(
        "{} transitions, {} instants, {} next changes, {} labels ({} in gaps, \
         {} in overlaps), {} neighborhoods, {} rule queries, {} differences",
        t.transitions,
        t.instants,
        t.nexts,
        t.labels,
        t.gaps,
        t.overlaps,
        t.cursors,
        t.rules,
        t.faults
    )
}

fn show(t: i64) -> String {
    if (0..END).contains(&t) {
        format!("{} (tick {t})", civil(t))
    } else {
        format!("tick {t}")
    }
}

/// Probe one reader over the transitions, years and range ends in `window`.
fn probe(reader: &dyn Reader, table: &Table, window: &Range<i64>, tally: &mut Tally) {
    let inside = |t: &i64| (0..END).contains(t);
    let instant = |tally: &mut Tally, t: i64| {
        if inside(&t) {
            tally.instant(reader, table, t);
        }
    };
    let label = |tally: &mut Tally, l: i64| {
        if inside(&l) {
            tally.label(reader, table, l);
        }
    };
    let range = table.after(window.start - 1)..table.after(window.end - 1);
    for i in range {
        let (at, before, after) = (table.at[i], table.offset[i], table.offset[i + 1]);
        tally.transitions += 1;
        // Halfway to the next change stands for the interior of a stretch.
        let far = table.at.get(i + 1).map_or(at + 200 * DAY, |b| (at + b) / 2);
        for t in [at - DAY, at - 1, at, at + 1, at + DAY, far] {
            instant(tally, t);
        }
        let (low, high) = (at + before.min(after), at + before.max(after));
        for l in [low - 1, low, low + 1, high - 1, high, high + 1] {
            label(tally, l);
        }
        label(tally, (low + high) / 2);
        label(tally, far);
        // The edges at which a change enters and leaves the neighborhood.
        for edge in [at - 5 * DAY, at - 4 * DAY, at + 3 * DAY] {
            for lo in [edge - 1, edge, edge + 1] {
                tally.cursor(reader, table, lo);
            }
        }
        tally.cursor(reader, table, at);
    }
    // jiff evaluates footer rules by calendar year, so probe where the year
    // turns and in both halves, also in years without a transition.
    let first = (1..).find(|y| jan(*y) >= window.start).unwrap();
    for year in (first..=9999).take_while(|y| jan(*y) < window.end) {
        for t in [jan(year) - 1, jan(year), jan(year) + 1] {
            instant(tally, t);
            label(tally, t);
        }
        for t in [jan(year) + 20 * DAY, jan(year) + 200 * DAY] {
            instant(tally, t);
            label(tally, t);
            tally.cursor(reader, table, t);
        }
    }
}

/// Both ends of the range, and the place where the engine starts to ask
/// about the year 400 years earlier.
fn ends(reader: &dyn Reader, table: &Table, tally: &mut Tally) {
    let mut ticks = vec![0, 1, DAY - 1, DAY, DAY + 1, 4 * DAY, END - 1];
    for days in 0..=14 {
        let t = END - days * DAY;
        ticks.extend([t - 3600, t - 1, t, t + 1, t + 3600]);
    }
    ticks.extend([JIFF_MAX - 1, JIFF_MAX, JIFF_MAX + 1]);
    for t in ticks.into_iter().filter(|t| (0..END).contains(t)) {
        tally.instant(reader, table, t);
        tally.label(reader, table, t);
        tally.cursor(reader, table, t);
        tally.cursor(reader, table, t + 3 * DAY);
    }
}

/// The two days on either side of the last explicit transition, where a
/// reader passes from the data block to the footer rule.
fn seam(reader: &dyn Reader, table: &Table, last: Option<i64>, tally: &mut Tally) {
    let Some(last) = last else { return };
    for step in -192..=192 {
        let t = last + step * 900;
        tally.instant(reader, table, t);
        tally.label(reader, table, t);
        tally.cursor(reader, table, t);
    }
}

/// Successors and windows of daily rules through the published crate. One
/// time of day falls in the middle of the change, so one label is skipped or
/// repeated. The other is the first label after the change. PRE_TRANSITION reads a skipped label with the offset before the
/// change and takes the first of two.
fn rules(name: &str, zone: &public::Zone, table: &Table, window: &Range<i64>, tally: &mut Tally) {
    let instant = |t: i64| public::Instant::from_unix(t - EPOCH).unwrap();
    let range = table.after(window.start - 1)..table.after(window.end - 1);
    let labels = range.flat_map(|i| {
        let (at, before, after) = (table.at[i], table.offset[i], table.offset[i + 1]);
        [(before + after).div_euclid(2), before.max(after)].map(|offset| (at, at + offset))
    });
    for (at, label) in labels {
        let start = label - 6 * DAY;
        // The last label must have its image inside the range.
        if start < 2 * DAY || label + 4 * DAY >= END {
            continue;
        }
        let source = format!("DTSTART;TZID={name}:{}\nRRULE:FREQ=DAILY", civil(start));
        let schedule = public::Schedule::parse(&source).unwrap();
        let plan = schedule
            .compile_in(zone.clone(), public::PRE_TRANSITION)
            .unwrap();
        // In increasing order. Two labels can share an instant, as in Apia,
        // which skipped 2011-12-30.
        let mut images: Vec<i64> = (-6..=3)
            .map(|day| {
                let l = label + day * DAY;
                match table.label(l).unwrap() {
                    Label::Unique { offset } => l - offset,
                    Label::Gap { before, .. } | Label::Overlap { before, .. } => l - before,
                }
            })
            .collect();
        images.sort_unstable();
        images.dedup();
        for pair in images.windows(2).skip(1) {
            // From just before this occurrence, and from the one before it.
            for cursor in [pair[1] - 1, pair[0]] {
                tally.rules += 1;
                let got = match plan.next(instant(cursor), 1000) {
                    Ok(public::Next::At(t)) => Some(t.unix_seconds() + EPOCH),
                    _ => None,
                };
                tally.compare("next", cursor, got, Some(pair[1]));
            }
        }
        tally.rules += 1;
        let (first, last) = (images[0], images[images.len() - 1]);
        let got = plan.window(instant(first)..instant(last)).ok().map(|page| {
            let items = page.items.iter();
            items.map(|t| t.unix_seconds() + EPOCH).collect::<Vec<_>>()
        });
        images.pop();
        tally.compare("window", at, got, Some(images));
    }
}

// ---------------------------------------------------------------- data

struct Bundled {
    names: Vec<&'static str>,
    data: &'static [u8],
}

/// The bundled names, grouped by equal data. The first name leads.
fn bundled() -> Vec<Bundled> {
    let mut groups: Vec<Bundled> = Vec::new();
    let mut seen = BTreeMap::new();
    for name in jiff_tzdb::available() {
        let (canonical, data) = jiff_tzdb::get(name).unwrap();
        assert_eq!(canonical, name);
        let i = *seen.entry(data).or_insert_with(|| {
            groups.push(Bundled {
                names: Vec::new(),
                data,
            });
            groups.len() - 1
        });
        groups[i].names.push(name);
    }
    groups
}

fn reference(data: &[u8]) -> tzif_model::Zone {
    tzif_model::decode(data).unwrap()
}

/// Run `work` over the items on every core and add up the tallies.
fn parallel<T: Sync>(items: &[T], work: impl Fn(&T, &mut Tally) + Sync) -> Tally {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let total = std::sync::Mutex::new(Tally::default());
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    std::thread::scope(|scope| {
        for _ in 0..cores {
            scope.spawn(|| {
                let mut tally = Tally::default();
                loop {
                    let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    let Some(item) = items.get(i) else { break };
                    work(item, &mut tally);
                }
                total.lock().unwrap().add(&tally);
            });
        }
    });
    total.into_inner().unwrap()
}

/// All readers of one name over the given windows.
fn check(
    name: &'static str,
    data: &[u8],
    zone: &tzif_model::Zone,
    windows: &[Range<i64>],
) -> Tally {
    let table = Table::new(zone);
    let last = zone.explicit.last().map(|c| c.at + EPOCH);
    let preview = Preview::load(name);
    let readers: [(&str, &dyn Reader); 3] = [
        ("jiff", &Jiff::new(name, data).unwrap()),
        ("engine", &Engine::load(name)),
        ("preview", &preview),
    ];
    let mut tally = Tally::default();
    for (who, reader) in readers {
        let mut part = Tally::default();
        for window in windows {
            probe(reader, &table, window, &mut part);
        }
        ends(reader, &table, &mut part);
        seam(reader, &table, last, &mut part);
        // Count each transition once, not once for each reader.
        if who != "jiff" {
            part.transitions = 0;
        }
        tally.add(&part.named(name, who));
    }
    let mut part = Tally::default();
    for window in windows {
        rules(name, &preview.0, &table, window, &mut part);
    }
    tally.add(&part.named(name, "rules"));
    tally
}

// ---------------------------------------------------------------- findings

/// The one known difference. The last explicit transition of this zone, at
/// 2023-10-29T01:00Z, keeps the offset -02 and only ends "daylight saving".
/// The footer has its autumn change, from -01 to -02, at the same instant.
/// The data gives -02 before it, so no local time repeats. jiff uses the
/// footer rule for every label from 23:00 on that day, because it finds no
/// gap or fold at the last explicit transition, and reports a fold. RFC 9636
/// section 3.3 lets the footer speak only for times after that transition.
const NUUK: [&str; 2] = ["America/Godthab", "America/Nuuk"];

/// 2023-10-28T23:00 on the wall clock, and one hour on.
fn nuuk_hour() -> Range<i64> {
    let start = jan(2023) + 300 * DAY + 23 * 3600;
    start..start + 3600
}

/// The difference in Nuuk, seen as a label or in a window that has the hour.
fn known(d: &Difference) -> bool {
    NUUK.contains(&d.zone)
        && match d.kind {
            "label" => nuuk_hour().contains(&d.t),
            "window" => d.t == nuuk_hour().start + 2 * 3600,
            _ => false,
        }
}

/// Fail on a new difference, and also when the known one is gone.
fn judge(tally: &Tally, zones: &[&str]) {
    let new: Vec<_> = tally.found.iter().filter(|d| !known(d)).collect();
    assert!(new.is_empty(), "{} new: {:#?}", new.len(), new[0]);
    assert_eq!(tally.faults, tally.found.len() as u64);
    for zone in zones {
        for (reader, kind) in [
            ("jiff", "label"),
            ("engine", "label"),
            ("preview", "label"),
            ("rules", "window"),
        ] {
            let seen = |d: &Difference| (d.zone, d.reader, d.kind) == (*zone, reader, kind);
            assert!(
                tally.found.iter().any(seen),
                "{zone} now agrees in {reader}. Remove the finding"
            );
        }
    }
}

/// The smallest form of the finding, with the answers of today. A daily rule
/// at 23:30 fires an hour early in a window, and `next` disagrees with it.
#[test]
fn nuuk_repeats_an_hour_that_it_does_not_have() {
    let start = nuuk_hour().start;
    for name in NUUK {
        let (_, data) = jiff_tzdb::get(name).unwrap();
        let table = Table::new(&reference(data));
        let jiff = Jiff::new(name, data).unwrap();
        let wrong = Label::Overlap {
            at: start + 2 * 3600,
            before: -3600,
            after: -7200,
        };
        for l in [start, start + 1800, start + 3599] {
            assert_eq!(table.label(l), Some(Label::Unique { offset: -7200 }));
            assert_eq!(jiff.label(l), Some(wrong));
            assert_eq!(Engine::load(name).label(l), Some(wrong));
        }
        // jiff contradicts itself: this instant reads 22:30, not 23:30.
        let earlier = start + 1800 + 3600;
        assert_eq!(jiff.offset(earlier), Some(-7200));

        let text = format!("DTSTART;TZID={name}:20231020T233000\nRRULE:FREQ=DAILY");
        let schedule = public::Schedule::parse(&text).unwrap();
        let zone = Preview::load(name).0;
        let plan = schedule.compile_in(zone, public::PRE_TRANSITION).unwrap();
        let at = |text: &str| text.parse::<public::Instant>().unwrap();
        let (right, early) = (at("20231029T013000Z"), at("20231029T003000Z"));
        let from = at("20231028T120000Z");
        assert_eq!(plan.next(from, 1000), Ok(public::Next::At(right)));
        assert_eq!(plan.matches(right, 1000), Ok(false));
        assert_eq!(plan.matches(early, 1000), Ok(true));
        let page = plan.window(from..at("20231029T120000Z")).unwrap();
        assert_eq!(page.items, [early]);
    }
}

// ---------------------------------------------------------------- tests

/// Years 1800 to 2100 hold every explicit transition. The other windows are
/// the start, a leap century, a plain one, and the end.
fn short_windows() -> Vec<Range<i64>> {
    vec![
        0..jan(3),
        jan(1800)..jan(2101),
        jan(2399)..jan(2402),
        jan(5000)..jan(5002),
        jan(9598)..jan(9601),
        jan(9997)..END,
    ]
}

#[test]
fn bundled_zones_match_the_reference() {
    let groups = bundled();
    let tally = parallel(&groups, |group, tally| {
        let zone = reference(group.data);
        tally.add(&check(group.names[0], group.data, &zone, &short_windows()));
    });
    println!("{} distinct zones: {}", groups.len(), counts(&tally));
    assert_eq!(tally.transitions, 38_928);
    judge(&tally, &NUUK[..1]);
}

#[test]
#[ignore = "every name through year 9999; run in release"]
fn every_name_and_year_matches_the_reference() {
    let mut names = Vec::new();
    for group in bundled() {
        names.extend(group.names.iter().map(|name| (*name, group.data)));
    }
    let tally = parallel(&names, |(name, data), tally| {
        let all = std::slice::from_ref(&(0..END));
        tally.add(&check(name, data, &reference(data), all));
    });
    println!("{} names: {}", names.len(), counts(&tally));
    assert_eq!((names.len(), tally.transitions), (598, 3_065_951));
    judge(&tally, &NUUK);
}

/// The engine shifts instants near the end of year 9999 by 400 years. That
/// is sound if the earlier instants, and the day before them that a label
/// can reach, already follow the footer rule.
#[test]
fn explicit_transitions_end_before_the_shift() {
    let limit = SHIFTED - CYCLE - 4 * DAY;
    let (mut last, mut closest) = ((0, ""), (i64::MAX, "", 0));
    let (mut west, mut east) = (0, 0);
    let (mut explicit, mut silent, mut seasonal) = (0, 0, 0);
    let groups = bundled();
    for group in &groups {
        let name = group.names[0];
        let zone = reference(group.data);
        // Without a footer, time after the last transition is unspecified.
        let footer = zone.footer.as_ref().expect(name);
        seasonal += usize::from(footer.dst.is_some());
        explicit += zone.explicit.len();
        if let Some(change) = zone.explicit.last() {
            assert!(change.at + EPOCH < limit, "{name}");
            last = last.max((change.at + EPOCH, name));
        }
        // The first explicit change is well inside the range, so the time
        // before it is the initial offset at tick 0 too.
        assert!(zone.explicit.first().is_none_or(|c| c.at + EPOCH > 0));
        let table = Table::new(&zone);
        silent += table.at.len() - table.real.len();
        for pair in table.at.windows(2) {
            closest = closest.min((pair[1] - pair[0], name, pair[0]));
        }
        west = west.min(*table.offset.iter().min().unwrap());
        east = east.max(*table.offset.iter().max().unwrap());

        // One cycle earlier the reference reads the same, so the reduction
        // rests on the data and not only on the calendar.
        // No zone changes its offset in the last days of the year, so no
        // transition has to be moved back by the cycle.
        let shifted = table.after(SHIFTED - 4 * DAY)..table.after(END + 2 * DAY);
        assert!(shifted.is_empty(), "{name} changes near the end");
        let from = table.after(SHIFTED - 60 * DAY);
        let back = table.after(SHIFTED - 60 * DAY - CYCLE);
        assert_eq!(table.offset[from], table.offset[back], "{name}");
        for i in from..table.after(END + 120 * DAY) {
            assert_eq!(table.at[i], table.at[i - from + back] + CYCLE, "{name}");
            assert_eq!(table.offset[i + 1], table.offset[i + 1 - from + back]);
        }
    }
    println!("last explicit transition: {} in {}", show(last.0), last.1);
    println!(
        "closest transitions: {} s, {} after {}",
        closest.0,
        closest.1,
        show(closest.2)
    );
    println!("offsets {west}..={east}, {explicit} explicit, {silent} keep the offset");
    println!("{seasonal} of {} footers have a rule", groups.len());
    // A new data release changes these. Review the output above, then pin it.
    let names: usize = groups.iter().map(|g| g.names.len()).sum();
    assert_eq!(jiff_tzdb::VERSION, "2026f");
    assert_eq!((names, groups.len(), explicit), (598, 345, 17_084));
    assert_eq!((last.1, seasonal, silent), ("Asia/Hebron", 105, 315));
    // Two changes this close would let one label meet both. The engine asks
    // the same of a caller's table.
    assert!(closest.0 >= 2 * DAY);
    // Zone::min and Zone::max.
    assert!(-DAY < west && east < DAY);
}

/// The table that every comparison uses, against the decoder's own lookup
/// at one instant, which does not go through `changes`.
#[test]
fn reference_table_matches_its_lookup() {
    for group in bundled() {
        let zone = reference(group.data);
        let table = Table::new(&zone);
        for (i, &at) in table.at.iter().enumerate() {
            // Every explicit change, then a sample.
            if i > zone.explicit.len() + 20 && i % 997 != 0 {
                continue;
            }
            for t in [at - 1, at, at + 1] {
                let kind = i64::from(zone.kind(t - EPOCH).offset);
                assert_eq!(kind, table.offset[table.after(t)], "{} {t}", group.names[0]);
            }
        }
    }
}

// ---------------------------------------------------------------- planted faults

/// Offsets into the 64-bit block of a TZif file.
struct Layout {
    times: usize,
    count: usize,
    types: usize,
    infos: usize,
    footer: usize,
}

fn layout(data: &[u8]) -> Layout {
    let field = |start: usize, i: usize| {
        let at = start + 20 + 4 * i;
        u32::from_be_bytes(data[at..at + 4].try_into().unwrap()) as usize
    };
    let size = |start: usize, width: usize| {
        let [utc, std, leap, time, kind, chars] = [0, 1, 2, 3, 4, 5].map(|i| field(start, i));
        44 + time * (width + 1) + kind * 6 + chars + leap * (width + 4) + std + utc
    };
    let second = size(0, 4);
    let count = field(second, 3);
    Layout {
        times: second + 44,
        count,
        types: second + 44 + 8 * count,
        infos: second + 44 + 9 * count,
        footer: second + size(second, 8),
    }
}

fn shift_time(data: &mut [u8], i: usize, by: i64) {
    let at = layout(data).times + 8 * i;
    let time = i64::from_be_bytes(data[at..at + 8].try_into().unwrap());
    data[at..at + 8].copy_from_slice(&(time + by).to_be_bytes());
}

fn replace_footer(data: &mut Vec<u8>, from: &str, to: &str) {
    let at = layout(data).footer;
    let text = String::from_utf8(data[at..].to_vec()).unwrap();
    assert!(text.contains(from), "{text:?}");
    data.truncate(at);
    data.extend(text.replace(from, to).bytes());
}

/// New York with one fault in the bytes that jiff reads.
#[test]
fn faults_in_the_data_are_caught() {
    type Plant = fn(&mut Vec<u8>);
    let plants: [(&str, Plant); 10] = [
        ("one boundary a second late", |d| {
            let i = layout(d).count / 2;
            shift_time(d, i, 1);
        }),
        ("the first boundary a second early", |d| {
            shift_time(d, 0, -1)
        }),
        ("the last boundary an hour late", |d| {
            let i = layout(d).count - 1;
            shift_time(d, i, 3600);
        }),
        ("two transitions with swapped types", |d| {
            let l = layout(d);
            d.swap(l.types + l.count / 2, l.types + l.count / 2 + 1);
        }),
        ("the first offset one second off", |d| {
            let at = layout(d).infos + 3;
            d[at] = d[at].wrapping_add(1);
        }),
        // jiff compares the footer with the last explicit transition, which
        // starts summer time, and refuses plain EST5.
        ("standard time for ever", |d| {
            replace_footer(d, "EST5EDT,M3.2.0,M11.1.0", "EST5");
        }),
        ("summer time for ever", |d| {
            replace_footer(d, "M3.2.0,M11.1.0", "0/0,J365/25");
        }),
        ("a footer rule one week late", |d| {
            replace_footer(d, "M11.1.0", "M11.2.0");
        }),
        ("a footer rule one hour late", |d| {
            replace_footer(d, "M11.1.0", "M11.1.0/3");
        }),
        ("the last week for the first", |d| {
            replace_footer(d, "M11.1.0", "M11.5.0");
        }),
    ];
    let name = "America/New_York";
    let (_, good) = jiff_tzdb::get(name).unwrap();
    let table = Table::new(&reference(good));
    let run = |data: &[u8]| {
        let jiff = Jiff::new(name, data)?;
        let mut tally = Tally::default();
        for window in short_windows() {
            probe(&jiff, &table, &window, &mut tally);
        }
        Ok::<_, jiff::Error>(tally)
    };
    assert_eq!(run(good).unwrap().faults, 0);
    for (what, plant) in plants {
        let mut data = good.to_vec();
        plant(&mut data);
        assert_ne!(data, good, "{what}");
        let refused = what == "standard time for ever";
        match run(&data) {
            Err(e) => {
                println!("{what}: refused by jiff: {e}");
                assert!(refused, "{what} did not reach the comparison");
            }
            Ok(tally) => {
                println!("{what}: {} differences, {:?}", tally.faults, tally.first());
                assert!(!refused && tally.faults > 0, "{what} was not caught");
            }
        }
    }
}

/// The engine's reader with one fault in its answers.
struct Faulty {
    inner: Engine,
    fault: Fault,
}
#[derive(Clone, Copy, Debug, PartialEq)]
enum Fault {
    None,
    /// The shift near the end is half a year short.
    ShortCycle,
    /// One year in the middle of the footer's range reads as standard time.
    LostSummer,
    NextNotStrict,
    SwappedOverlap,
    SwappedGap,
    GapInstant,
    GapAsUnique,
    OverlapAsUnique,
    ShortNear,
    ShortFar,
    LateStart,
}

impl Reader for Faulty {
    fn offset(&self, t: i64) -> Option<i64> {
        let t = match self.fault {
            Fault::ShortCycle if t >= SHIFTED => t - (CYCLE - 183 * DAY),
            Fault::LostSummer if (jan(5000)..jan(5001)).contains(&t) => jan(5000),
            _ => t,
        };
        self.inner.offset(t)
    }
    fn next(&self, t: i64) -> Option<Option<i64>> {
        let strict = self.fault != Fault::NextNotStrict;
        self.inner.next(if strict { t } else { (t - 1).max(0) })
    }
    fn label(&self, l: i64) -> Option<Label> {
        let label = self.inner.label(l)?;
        Some(match (self.fault, label) {
            (Fault::SwappedOverlap, Label::Overlap { at, before, after }) => Label::Overlap {
                at,
                before: after,
                after: before,
            },
            (Fault::SwappedGap, Label::Gap { at, before, after }) => Label::Gap {
                at,
                before: after,
                after: before,
            },
            (Fault::GapInstant, Label::Gap { before, after, .. }) => Label::Gap {
                at: l - before,
                before,
                after,
            },
            (Fault::GapAsUnique, Label::Gap { before, .. }) => Label::Unique { offset: before },
            (Fault::OverlapAsUnique, Label::Overlap { before, .. }) => {
                Label::Unique { offset: before }
            }
            _ => label,
        })
    }
    fn around(&self, lo: i64) -> Option<Around> {
        let around = self.inner.around(lo)?;
        Some(match (self.fault, around) {
            // The change exactly at the near edge is overlooked.
            (Fault::ShortNear, Around::Change { at, before, .. }) if at == lo + 4 * DAY => {
                Around::Stable(before)
            }
            // The interval starts a second late and so misses a change.
            (Fault::LateStart, Around::Change { at, after, .. }) if at == lo - 3 * DAY + 1 => {
                Around::Stable(after)
            }
            // A second change is overlooked.
            (Fault::ShortFar, Around::Several) => {
                let at = self.inner.next(lo - 3 * DAY)??;
                Around::Change {
                    at,
                    before: self.inner.offset(at - 1)?,
                    after: self.inner.offset(at)?,
                }
            }
            _ => around,
        })
    }
}

#[test]
fn faults_in_the_engine_are_caught() {
    use Fault::*;
    // Two changes in one neighborhood are rare, so take the zone that has
    // the closest pair as well.
    let closest = bundled()
        .iter()
        .map(|g| {
            let table = Table::new(&reference(g.data));
            let gap = table.at.windows(2).map(|p| p[1] - p[0]).min();
            (gap.unwrap_or(i64::MAX), g.names[0])
        })
        .min()
        .unwrap()
        .1;
    for fault in [
        None,
        ShortCycle,
        LostSummer,
        NextNotStrict,
        SwappedOverlap,
        SwappedGap,
        GapInstant,
        GapAsUnique,
        OverlapAsUnique,
        ShortNear,
        ShortFar,
        LateStart,
    ] {
        let mut tally = Tally::default();
        for name in ["America/New_York", "Australia/Lord_Howe", closest] {
            let (_, data) = jiff_tzdb::get(name).unwrap();
            let table = Table::new(&reference(data));
            let inner = Engine::load(name);
            let reader = Faulty { inner, fault };
            for window in short_windows() {
                probe(&reader, &table, &window, &mut tally);
            }
            ends(&reader, &table, &mut tally);
        }
        println!(
            "{fault:?}: {} differences, {:?}",
            tally.faults,
            tally.first()
        );
        assert_eq!(tally.faults > 0, fault != None, "{fault:?}");
    }
}

/// The reference with one fault. Every reader has to show each of them, so
/// none of the four comparisons is idle. The one exception is explained below.
#[test]
fn faults_in_the_reference_are_caught() {
    type Plant = fn(&mut tzif_model::Zone);
    let plants: [(&str, Plant); 5] = [
        ("an ignored footer rule", |z| {
            z.footer.as_mut().unwrap().dst = None;
        }),
        ("a dropped explicit transition", |z| {
            let i = z.explicit.len() / 2;
            z.explicit.remove(i);
        }),
        ("a boundary one second early", |z| {
            let i = z.explicit.len() / 2;
            z.explicit[i].at -= 1;
        }),
        ("another initial offset", |z| z.initial.offset += 1),
        ("swapped start and end rules", |z| {
            let (_, start, end) = z.footer.as_mut().unwrap().dst.as_mut().unwrap();
            std::mem::swap(start, end);
        }),
    ];
    let name = "Europe/London";
    let (_, data) = jiff_tzdb::get(name).unwrap();
    for (what, plant) in plants {
        let mut zone = reference(data);
        plant(&mut zone);
        let tally = check(name, data, &zone, &short_windows());
        println!("{what}: {} differences", tally.faults);
        for reader in ["jiff", "engine", "preview", "rules"] {
            // The rules start from the changes in the reference, so they
            // cannot show that some are missing at the end.
            if (what, reader) == ("an ignored footer rule", "rules") {
                continue;
            }
            let seen = tally.found.iter().any(|d| d.reader == reader);
            assert!(seen, "{reader} did not show {what}");
        }
    }
}
