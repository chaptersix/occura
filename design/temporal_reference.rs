//! Independent reference model for the `temporal-calendar-v1` profile in
//! `docs/temporal.md`.
//!
//! Written from the specification alone, for clarity rather than speed. It
//! never calls Occura, and zones come straight from `jiff`. Each calendar
//! field is a plain set of allowed values and weekdays come from chrono.
//! The zone table is copied from `cron_reference.rs`.
//!
//! Instants are Unix seconds. A civil label is an `i64` too: the seconds from
//! 1970-01-01T00:00:00 on a proleptic Gregorian wall clock, so that in UTC a
//! label and its instant are the same number.
//!
//! Every function other than `validate` expects a spec that `validate` accepts.

use chrono::{Datelike, NaiveDate, Timelike};
use jiff::{tz::TimeZone, Timestamp};
use std::collections::BTreeSet;
use std::ops::Range;

// ---------------------------------------------------------------- types

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefError {
    Invalid,
    InputLimit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RefRange {
    pub start: i32,
    pub end: i32,
    pub step: i32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefCalendar {
    pub second: Vec<RefRange>,
    pub minute: Vec<RefRange>,
    pub hour: Vec<RefRange>,
    pub day_of_month: Vec<RefRange>,
    pub month: Vec<RefRange>,
    pub year: Vec<RefRange>,
    pub day_of_week: Vec<RefRange>,
    pub comment: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RefSpec {
    pub calendars: Vec<RefCalendar>,
    /// `(every, phase)` in seconds.
    pub intervals: Vec<(i64, i64)>,
    pub excludes: Vec<RefCalendar>,
    /// Unix seconds.
    pub start: Option<i64>,
    pub end: Option<i64>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefGap {
    Skip,
    ShiftForward,
    ShiftBackward,
    Transition,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefOverlap {
    Earlier,
    Later,
    Both,
    Skip,
}

/// The literal clock: what a spec means unless the caller says otherwise.
pub const DEFAULT_POLICY: (RefGap, RefOverlap) = (RefGap::Skip, RefOverlap::Both);

/// 2100-12-31T23:59:59Z.
pub const LAST_INSTANT: i64 = 4_133_980_799;
/// Inclusions match no label in a later local year.
pub const LAST_INCLUSION_YEAR: i32 = 2100;

const MAX_ITEMS: usize = 1024;
const MAX_COMMENT_BYTES: usize = 200;
const DAY: i64 = 86_400;

// ---------------------------------------------------------------- validation

fn fields(c: &RefCalendar) -> [(&Vec<RefRange>, i32, i32); 7] {
    [
        (&c.second, 0, 59),
        (&c.minute, 0, 59),
        (&c.hour, 0, 23),
        (&c.day_of_month, 1, 31),
        (&c.month, 1, 12),
        (&c.year, 2000, 2100),
        (&c.day_of_week, 0, 6),
    ]
}

/// Limits on counts are reported before faults in the contents.
pub fn validate(spec: &RefSpec) -> Result<(), RefError> {
    if spec.calendars.len() > MAX_ITEMS
        || spec.intervals.len() > MAX_ITEMS
        || spec.excludes.len() > MAX_ITEMS
    {
        return Err(RefError::InputLimit);
    }
    let calendars = || spec.calendars.iter().chain(spec.excludes.iter());
    if calendars().any(|c| fields(c).iter().any(|f| f.0.len() > MAX_ITEMS)) {
        return Err(RefError::InputLimit);
    }
    for c in calendars() {
        if c.comment.len() > MAX_COMMENT_BYTES {
            return Err(RefError::Invalid);
        }
        for (ranges, min, max) in fields(c) {
            for r in ranges {
                let bad_start = r.start < min || r.start > max;
                let bad_end = r.end != 0 && (r.end < r.start || r.end > max);
                if bad_start || bad_end || r.step < 0 {
                    return Err(RefError::Invalid);
                }
            }
        }
    }
    for &(every, phase) in &spec.intervals {
        if every < 1 || phase < 0 || phase >= every {
            return Err(RefError::Invalid);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- calendars

/// The values a list of ranges selects.
fn values(ranges: &[RefRange]) -> BTreeSet<i32> {
    let mut out = BTreeSet::new();
    for r in ranges {
        let end = if r.end < r.start { r.start } else { r.end };
        let step = if r.step == 0 { 1 } else { r.step };
        let mut v = r.start;
        while v <= end {
            out.insert(v);
            match v.checked_add(step) {
                Some(next) => v = next,
                None => break,
            }
        }
    }
    out
}

struct Sets {
    second: BTreeSet<i32>,
    minute: BTreeSet<i32>,
    hour: BTreeSet<i32>,
    day_of_month: BTreeSet<i32>,
    month: BTreeSet<i32>,
    /// None selects every year.
    year: Option<BTreeSet<i32>>,
    day_of_week: BTreeSet<i32>,
}

impl Sets {
    fn new(c: &RefCalendar) -> Sets {
        Sets {
            second: values(&c.second),
            minute: values(&c.minute),
            hour: values(&c.hour),
            day_of_month: values(&c.day_of_month),
            month: values(&c.month),
            year: (!c.year.is_empty()).then(|| values(&c.year)),
            day_of_week: values(&c.day_of_week),
        }
    }

    fn date_matches(&self, d: NaiveDate) -> bool {
        self.year.as_ref().is_none_or(|y| y.contains(&d.year()))
            && self.month.contains(&(d.month() as i32))
            && self.day_of_month.contains(&(d.day() as i32))
            && self
                .day_of_week
                .contains(&(d.weekday().num_days_from_sunday() as i32))
    }

    fn matches(&self, label: i64) -> bool {
        let t = civil(label);
        self.date_matches(t.date())
            && self.hour.contains(&(t.hour() as i32))
            && self.minute.contains(&(t.minute() as i32))
            && self.second.contains(&(t.second() as i32))
    }

    /// As `matches`, with the year cap that applies to inclusions.
    fn includes(&self, label: i64) -> bool {
        civil(label).year() <= LAST_INCLUSION_YEAR && self.matches(label)
    }
}

fn civil(label: i64) -> chrono::NaiveDateTime {
    chrono::DateTime::from_timestamp(label, 0)
        .expect("label in chrono's range")
        .naive_utc()
}

/// Whether the civil label matches the calendar's seven fields. This is the
/// calendar as an exclusion reads it: the year cap on inclusions is not
/// applied here.
pub fn calendar_matches_local(cal: &RefCalendar, label: i64) -> bool {
    Sets::new(cal).matches(label)
}

// ---------------------------------------------------------------- zones

#[derive(Clone, Copy, Debug)]
struct Seg {
    start: i64,
    end: i64,
    off: i64,
}

fn jiff_zone(name: &str) -> TimeZone {
    let (canon, data) = jiff_tzdb::get(name).expect("zone");
    TimeZone::tzif(canon, data).expect("tzif")
}

/// Piecewise-constant UTC offsets read from jiff over a bounded window.
pub struct RefZone {
    segs: Vec<Seg>,
}

impl RefZone {
    /// Covers at least `[lo, hi)` plus a margin. None is UTC.
    pub fn load(name: Option<&str>, lo: i64, hi: i64) -> RefZone {
        let Some(name) = name else {
            return RefZone {
                segs: vec![Seg {
                    start: i64::MIN / 4,
                    end: i64::MAX / 4,
                    off: 0,
                }],
            };
        };
        let tz = jiff_zone(name);
        let margin = 10 * DAY;
        let start = lo - margin;
        let stop = hi + margin;
        let ts = |s: i64| Timestamp::from_second(s).unwrap();
        let mut segs: Vec<Seg> = Vec::new();
        let mut cur = i64::from(tz.to_offset(ts(start)).seconds());
        let mut seg_start = i64::MIN / 4;
        for tr in tz.following(ts(start)) {
            let at = tr.timestamp().as_second();
            if at >= stop {
                break;
            }
            let off = i64::from(tr.offset().seconds());
            if off == cur {
                continue;
            }
            segs.push(Seg {
                start: seg_start,
                end: at,
                off: cur,
            });
            seg_start = at;
            cur = off;
        }
        segs.push(Seg {
            start: seg_start,
            end: i64::MAX / 4,
            off: cur,
        });
        RefZone { segs }
    }

    /// Offsets in force somewhere in `[lo, hi)`.
    fn offsets(&self, lo: i64, hi: i64) -> BTreeSet<i64> {
        self.segs
            .iter()
            .filter(|s| s.end > lo && s.start < hi)
            .map(|s| s.off)
            .collect()
    }

    /// `(instant, offset before, offset after)` of each change in `[lo, hi)`.
    pub fn transitions(&self, lo: i64, hi: i64) -> Vec<(i64, i64, i64)> {
        self.segs
            .windows(2)
            .filter(|w| w[0].end >= lo && w[0].end < hi)
            .map(|w| (w[0].end, w[0].off, w[1].off))
            .collect()
    }

    /// The instants that a label stands for under a policy.
    fn instants(&self, label: i64, (gap, overlap): (RefGap, RefOverlap)) -> Vec<i64> {
        // Every instant whose wall clock shows the label.
        let mut shown: Vec<i64> = self
            .segs
            .iter()
            .filter(|s| label - s.off >= s.start && label - s.off < s.end)
            .map(|s| label - s.off)
            .collect();
        shown.sort_unstable();
        match shown[..] {
            [only] => vec![only],
            [first, second] => match overlap {
                RefOverlap::Earlier => vec![first],
                RefOverlap::Later => vec![second],
                RefOverlap::Both => vec![first, second],
                RefOverlap::Skip => vec![],
            },
            [] => {
                for w in self.segs.windows(2) {
                    let (t, before, after) = (w[0].end, w[0].off, w[1].off);
                    if after > before && label >= t + before && label < t + after {
                        return match gap {
                            RefGap::Skip => vec![],
                            RefGap::ShiftForward => vec![label - before],
                            RefGap::ShiftBackward => vec![label - after],
                            RefGap::Transition => vec![t],
                        };
                    }
                }
                panic!("label {label} is in no segment and no gap")
            }
            _ => panic!("label {label} is shown more than twice"),
        }
    }

    /// Whether some label accepted by `accepts` stands for `t` under `policy`.
    fn has_instant(
        &self,
        t: i64,
        policy: (RefGap, RefOverlap),
        accepts: impl Fn(i64) -> bool,
    ) -> bool {
        let stands_for_t = |l: i64| accepts(l) && self.instants(l, policy).contains(&t);
        // A label that is shown, or shifted out of a gap, differs from its
        // instant by one of the nearby offsets.
        if self
            .offsets(t - 3 * DAY, t + 3 * DAY)
            .iter()
            .any(|off| stands_for_t(t + off))
        {
            return true;
        }
        // Under Transition every label of a gap stands for the change itself.
        policy.0 == RefGap::Transition
            && self
                .transitions(t, t + 1)
                .iter()
                .any(|&(_, before, after)| (t + before..t + after).any(stands_for_t))
    }
}

// ---------------------------------------------------------------- membership

fn bounds(spec: &RefSpec) -> (i64, i64) {
    let lower = spec.start.unwrap_or(0);
    let upper = spec.end.map_or(LAST_INSTANT, |e| e.min(LAST_INSTANT));
    (lower, upper)
}

fn on_interval(t: i64, (every, phase): (i64, i64)) -> bool {
    (i128::from(t) - i128::from(phase)).rem_euclid(i128::from(every)) == 0
}

/// A spec prepared for many membership tests at instants near `near`.
pub struct Member<'a> {
    spec: &'a RefSpec,
    policy: (RefGap, RefOverlap),
    tz: Option<TimeZone>,
    table: RefZone,
    calendars: Vec<Sets>,
    excludes: Vec<Sets>,
}

impl<'a> Member<'a> {
    pub fn new(
        spec: &'a RefSpec,
        zone: Option<&str>,
        policy: Option<(RefGap, RefOverlap)>,
        near: Range<i64>,
    ) -> Member<'a> {
        Member {
            spec,
            policy: policy.unwrap_or(DEFAULT_POLICY),
            tz: zone.map(jiff_zone),
            table: RefZone::load(zone, near.start, near.end),
            calendars: spec.calendars.iter().map(Sets::new).collect(),
            excludes: spec.excludes.iter().map(Sets::new).collect(),
        }
    }

    pub fn contains(&self, t: i64) -> bool {
        let (lower, upper) = bounds(self.spec);
        if t < lower || t > upper {
            return false;
        }
        let interval = self.spec.intervals.iter().any(|&i| on_interval(t, i));
        if self.policy == DEFAULT_POLICY {
            // Read the wall clock at t and test the fields.
            let offset = self.tz.as_ref().map_or(0, |tz| {
                i64::from(tz.to_offset(Timestamp::from_second(t).unwrap()).seconds())
            });
            let wall = t + offset;
            (interval || self.calendars.iter().any(|c| c.includes(wall)))
                && !self.excludes.iter().any(|c| c.matches(wall))
        } else {
            let calendar = || {
                self.calendars
                    .iter()
                    .any(|c| self.table.has_instant(t, self.policy, |l| c.includes(l)))
            };
            (interval || calendar()) && !self.excluded(t)
        }
    }

    /// Whether `t` is among the instants of some exclusion's labels.
    fn excluded(&self, t: i64) -> bool {
        self.excludes
            .iter()
            .any(|c| self.table.has_instant(t, self.policy, |l| c.matches(l)))
    }
}

pub fn is_occurrence(
    spec: &RefSpec,
    zone: Option<&str>,
    policy: Option<(RefGap, RefOverlap)>,
    t: i64,
) -> bool {
    let (lower, upper) = bounds(spec);
    // Checked first so that no zone is loaded for a far-off instant.
    t >= lower && t <= upper && Member::new(spec, zone, policy, t..t + 1).contains(t)
}

// ---------------------------------------------------------------- enumeration

/// Every occurrence in the half-open window, ascending, without duplicates.
pub fn occurrences(
    spec: &RefSpec,
    zone: Option<&str>,
    policy: Option<(RefGap, RefOverlap)>,
    window: Range<i64>,
) -> Vec<i64> {
    let (lower, upper) = bounds(spec);
    let lo = window.start.max(lower);
    let hi = window.end.min(upper.saturating_add(1));
    if lo >= hi {
        return Vec::new();
    }
    let mut out = BTreeSet::new();

    for &(every, phase) in &spec.intervals {
        let (every, phase) = (i128::from(every), i128::from(phase));
        let first = (i128::from(lo) - phase + every - 1).div_euclid(every);
        let mut t = first * every + phase;
        while t < i128::from(hi) {
            out.insert(t as i64);
            t += every;
        }
    }

    // A spec of intervals alone needs no zone, and may reach any time.
    if spec.calendars.is_empty() && spec.excludes.is_empty() {
        return out.into_iter().collect();
    }
    let member = Member::new(spec, zone, policy, lo..hi);

    let pad = 3 * DAY;
    let offsets = member.table.offsets(lo - pad, hi + pad);
    let first_label = lo + offsets.first().unwrap() - pad;
    let end_label = hi + offsets.last().unwrap() + pad;
    for sets in &member.calendars {
        for day in first_label.div_euclid(DAY)..=end_label.div_euclid(DAY) {
            let date = civil(day * DAY).date();
            if date.year() > LAST_INCLUSION_YEAR || !sets.date_matches(date) {
                continue;
            }
            for &h in &sets.hour {
                for &m in &sets.minute {
                    for &s in &sets.second {
                        let label = day * DAY + i64::from(h * 3600 + m * 60 + s);
                        if label < first_label || label >= end_label {
                            continue;
                        }
                        for t in member.table.instants(label, member.policy) {
                            if t >= lo && t < hi {
                                out.insert(t);
                            }
                        }
                    }
                }
            }
        }
    }

    out.into_iter().filter(|&t| !member.excluded(t)).collect()
}
