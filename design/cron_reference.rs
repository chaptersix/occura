//! Independent reference model for the cron profiles in `docs/cron.md`.
//!
//! Written from the specification alone, for clarity rather than speed. It
//! never calls the production cron code, and zones come straight from `jiff`
//! rather than from Occura's zone or preview APIs. Each field is a plain set
//! of allowed values. Days are explicit predicates. Weekdays come from
//! chrono.

use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime};
use std::collections::BTreeSet;

// ---------------------------------------------------------------- errors

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefError {
    Invalid,
    Unsupported,
    InputLimit,
    MissingTime,
    RepeatedTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Dialect {
    Posix,
    Vixie,
    Quartz,
    EventBridge,
    Kubernetes,
}

pub const ALL_DIALECTS: [Dialect; 5] = [
    Dialect::Posix,
    Dialect::Vixie,
    Dialect::Quartz,
    Dialect::EventBridge,
    Dialect::Kubernetes,
];

/// Accumulates the two failure classes. Invalid outranks Unsupported.
#[derive(Default)]
struct Diag {
    invalid: bool,
    unsupported: bool,
}
impl Diag {
    fn inv(&mut self) {
        self.invalid = true;
    }
    fn uns(&mut self) {
        self.unsupported = true;
    }
    fn finish(&self) -> Result<(), RefError> {
        if self.invalid {
            Err(RefError::Invalid)
        } else if self.unsupported {
            Err(RefError::Unsupported)
        } else {
            Ok(())
        }
    }
}

// ---------------------------------------------------------------- policy

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RGap {
    Skip,
    ShiftForward,
    ShiftBackward,
    Transition,
    Error,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ROverlap {
    Earlier,
    Later,
    Both,
    Skip,
    Error,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RPolicy {
    pub gap: RGap,
    pub overlap: ROverlap,
}
pub const R_PRE_TRANSITION: RPolicy = RPolicy {
    gap: RGap::ShiftForward,
    overlap: ROverlap::Earlier,
};
pub const R_LITERAL_CLOCK: RPolicy = RPolicy {
    gap: RGap::Skip,
    overlap: ROverlap::Both,
};

// ---------------------------------------------------------------- model

type Set = BTreeSet<u32>;

#[derive(Clone, Debug)]
pub enum DomSpec {
    Set(Set),
    Last,
    LastOffset(u32),
    LastWeekday,
    NearestWeekday(u32),
}

#[derive(Clone, Debug)]
pub enum DowSpec {
    /// Weekdays, 0 = Sunday.
    Set(Set),
    /// Last such weekday of the month.
    LastOf(u32),
    /// k-th such weekday of the month.
    Nth(u32, u32),
}

#[derive(Clone, Debug)]
pub enum DayRule {
    /// POSIX literal rule. Flags are textual: restricted means not exactly `*`.
    Posix {
        dom: Set,
        dow: Set,
        month_restricted: bool,
        dom_restricted: bool,
        dow_restricted: bool,
    },
    /// Vixie and Kubernetes: AND when either day field is starred, else OR.
    Starred {
        dom: Set,
        dow: Set,
        starred: bool,
    },
    /// Quartz and EventBridge: only the field that is not `?`.
    Dom(DomSpec),
    Dow(DowSpec),
}

#[derive(Clone, Debug)]
pub struct RefCron {
    pub dialect: Dialect,
    pub secs: Set,
    pub mins: Set,
    pub hours: Set,
    pub months: Set,
    /// None means every year.
    pub years: Option<BTreeSet<i32>>,
    pub day: DayRule,
    /// Vixie wildcard job (minute or hour text starts with `*`, or `@hourly`).
    pub wildcard_job: bool,
}

fn last_day(y: i32, m: u32) -> u32 {
    (28..=31)
        .rev()
        .find(|&d| NaiveDate::from_ymd_opt(y, m, d).is_some())
        .unwrap()
}
fn weekday(y: i32, m: u32, d: u32) -> u32 {
    NaiveDate::from_ymd_opt(y, m, d)
        .unwrap()
        .weekday()
        .num_days_from_sunday()
}

impl DomSpec {
    fn ok(&self, y: i32, m: u32, d: u32) -> bool {
        let last = last_day(y, m);
        match self {
            DomSpec::Set(s) => s.contains(&d),
            DomSpec::Last => d == last,
            DomSpec::LastOffset(n) => d + n == last,
            DomSpec::LastWeekday => d == nearest_to(y, m, last, last),
            DomSpec::NearestWeekday(n) => *n <= last && d == nearest_to(y, m, *n, last),
        }
    }
}
/// The weekday nearest day n without leaving the month.
fn nearest_to(y: i32, m: u32, n: u32, last: u32) -> u32 {
    match weekday(y, m, n) {
        6 => {
            if n == 1 {
                3
            } else {
                n - 1
            }
        }
        0 => {
            if n == last {
                n - 2
            } else {
                n + 1
            }
        }
        _ => n,
    }
}
impl DowSpec {
    fn ok(&self, y: i32, m: u32, d: u32) -> bool {
        let wd = weekday(y, m, d);
        match self {
            DowSpec::Set(s) => s.contains(&wd),
            DowSpec::LastOf(w) => wd == *w && d + 7 > last_day(y, m),
            DowSpec::Nth(w, k) => wd == *w && (d - 1) / 7 + 1 == *k,
        }
    }
}

impl RefCron {
    fn year_ok(&self, y: i32) -> bool {
        self.years.as_ref().is_none_or(|s| s.contains(&y))
    }

    /// Does the calendar day satisfy the month, year and day rules?
    pub fn day_matches(&self, y: i32, m: u32, d: u32) -> bool {
        if !self.year_ok(y) {
            return false;
        }
        let wd = weekday(y, m, d);
        match &self.day {
            DayRule::Posix {
                dom,
                dow,
                month_restricted,
                dom_restricted,
                dow_restricted,
            } => {
                let md = self.months.contains(&m) && dom.contains(&d);
                if !dow_restricted {
                    md
                } else if !month_restricted && !dom_restricted {
                    dow.contains(&wd)
                } else {
                    md || dow.contains(&wd)
                }
            }
            DayRule::Starred { dom, dow, starred } => {
                self.months.contains(&m)
                    && if *starred {
                        dom.contains(&d) && dow.contains(&wd)
                    } else {
                        dom.contains(&d) || dow.contains(&wd)
                    }
            }
            DayRule::Dom(s) => self.months.contains(&m) && s.ok(y, m, d),
            DayRule::Dow(s) => self.months.contains(&m) && s.ok(y, m, d),
        }
    }

    pub fn matches(&self, y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> bool {
        self.secs.contains(&s)
            && self.mins.contains(&mi)
            && self.hours.contains(&h)
            && self.day_matches(y, mo, d)
    }

    pub fn time_count(&self) -> usize {
        self.hours.len() * self.mins.len() * self.secs.len()
    }

    /// Sorted seconds-of-day that satisfy the time fields.
    fn times(&self) -> Vec<u32> {
        let mut v = Vec::new();
        for h in &self.hours {
            for m in &self.mins {
                for s in &self.secs {
                    v.push(h * 3600 + m * 60 + s);
                }
            }
        }
        v
    }

    /// Strict successor label after `after`, searching through `horizon`
    /// inclusive. Walks civil days and then the sorted time list.
    pub fn next_local(
        &self,
        after: NaiveDateTime,
        horizon: NaiveDateTime,
    ) -> Option<NaiveDateTime> {
        let times = self.times();
        let mut day = after.date();
        while day <= horizon.date() {
            if self.day_matches(day.year(), day.month(), day.day()) {
                let floor = if day == after.date() {
                    Some(secs_of_day(after))
                } else {
                    None
                };
                for &t in &times {
                    if floor.is_some_and(|f| t <= f) {
                        continue;
                    }
                    let cand = day.and_hms_opt(t / 3600, t / 60 % 60, t % 60).unwrap();
                    return if cand <= horizon { Some(cand) } else { None };
                }
            }
            day = day.succ_opt()?;
        }
        None
    }

    /// All labels (wall-clock seconds since 1970-01-01T00:00:00) in `[lo, hi)`.
    pub fn labels(&self, lo: i64, hi: i64) -> Vec<i64> {
        let mut out = Vec::new();
        if lo >= hi {
            return out;
        }
        let min_label = ndt_to_label(
            NaiveDate::from_ymd_opt(1, 1, 1)
                .unwrap()
                .and_hms_opt(0, 0, 0)
                .unwrap(),
        );
        let max_label = ndt_to_label(
            NaiveDate::from_ymd_opt(9999, 12, 31)
                .unwrap()
                .and_hms_opt(23, 59, 59)
                .unwrap(),
        );
        let lo = lo.max(min_label);
        let hi = hi.min(max_label + 1);
        if lo >= hi {
            return out;
        }
        let times = self.times();
        let mut day = label_to_ndt(lo).date();
        let last = label_to_ndt(hi - 1).date();
        while day <= last {
            if self.day_matches(day.year(), day.month(), day.day()) {
                let base = ndt_to_label(day.and_hms_opt(0, 0, 0).unwrap());
                for &t in &times {
                    let l = base + i64::from(t);
                    if l >= lo && l < hi {
                        out.push(l);
                    }
                }
            }
            match day.succ_opt() {
                Some(d) => day = d,
                None => break,
            }
        }
        out
    }

    /// The default policy for a zone, given the transition kind and width.
    /// `gap` is true for a clock that jumps forward.
    pub fn default_policy(&self, gap: bool, width: i64) -> Result<RPolicy, RefError> {
        match self.dialect {
            Dialect::Posix => Ok(R_PRE_TRANSITION),
            Dialect::Quartz => Ok(RPolicy {
                gap: RGap::Skip,
                overlap: ROverlap::Later,
            }),
            Dialect::Kubernetes => Ok(R_LITERAL_CLOCK),
            Dialect::EventBridge => Err(RefError::Unsupported),
            Dialect::Vixie => {
                let three = 3 * 3600;
                let reset = RPolicy {
                    gap: RGap::Skip,
                    overlap: ROverlap::Both,
                };
                if width > three {
                    Ok(reset)
                } else if width == three && !gap {
                    Err(RefError::Unsupported)
                } else if self.wildcard_job {
                    Ok(reset)
                } else {
                    Ok(RPolicy {
                        gap: RGap::Transition,
                        overlap: ROverlap::Earlier,
                    })
                }
            }
        }
    }

    /// Sorted, deduplicated UTC instants in `[lo, hi)` for a profile with
    /// labels read as UTC.
    pub fn utc_instants(&self, lo: i64, hi: i64) -> Vec<i64> {
        self.labels(lo, hi)
    }

    /// Sorted, deduplicated UTC instants in `[lo, hi)` for a zone. `policy`
    /// of None uses the dialect default.
    pub fn zoned_instants(
        &self,
        zone: &RefZone,
        policy: Option<RPolicy>,
        lo: i64,
        hi: i64,
    ) -> Result<Vec<i64>, RefError> {
        if lo >= hi {
            return Ok(Vec::new());
        }
        let pad = 3 * 86400;
        let (min_off, max_off) = zone.offset_range(lo - pad, hi + pad);
        let labels = self.labels(lo + min_off - pad, hi + max_off + pad);
        let mut out = BTreeSet::new();
        for l in labels {
            match zone.resolve(l) {
                Resolution::Unique(u) => {
                    out.insert(u);
                }
                Resolution::Gap { t, before, after } => {
                    let p = match policy {
                        Some(p) => p,
                        None => self.default_policy(true, after - before)?,
                    };
                    match p.gap {
                        RGap::Skip => {}
                        RGap::ShiftForward => {
                            out.insert(l - before);
                        }
                        RGap::ShiftBackward => {
                            out.insert(l - after);
                        }
                        RGap::Transition => {
                            out.insert(t);
                        }
                        RGap::Error => return Err(RefError::MissingTime),
                    }
                }
                Resolution::Overlap {
                    first,
                    second,
                    before,
                    after,
                } => {
                    let p = match policy {
                        Some(p) => p,
                        None => self.default_policy(false, before - after)?,
                    };
                    match p.overlap {
                        ROverlap::Earlier => {
                            out.insert(first);
                        }
                        ROverlap::Later => {
                            out.insert(second);
                        }
                        ROverlap::Both => {
                            out.insert(first);
                            out.insert(second);
                        }
                        ROverlap::Skip => {}
                        ROverlap::Error => return Err(RefError::RepeatedTime),
                    }
                }
                Resolution::Unknown => {}
            }
        }
        Ok(out.into_iter().filter(|&u| u >= lo && u < hi).collect())
    }

    /// Strict successor of `after` among UTC-label instants, searching
    /// through `after + span`. Windows double so dense schedules stay cheap.
    pub fn next_utc(&self, after: i64, span: i64) -> Option<i64> {
        let mut from = after + 1;
        let end = after.saturating_add(span).saturating_add(1);
        let mut w = 2 * 86400;
        while from < end {
            let to = (from + w).min(end);
            if let Some(&x) = self.utc_instants(from, to).first() {
                return Some(x);
            }
            from = to;
            w = w.saturating_mul(4);
        }
        None
    }

    pub fn next_zoned(
        &self,
        zone: &RefZone,
        policy: Option<RPolicy>,
        after: i64,
        span: i64,
    ) -> Result<Option<i64>, RefError> {
        let mut from = after + 1;
        let end = after.saturating_add(span).saturating_add(1);
        let mut w = 2 * 86400;
        while from < end {
            let to = (from + w).min(end);
            if let Some(&x) = self.zoned_instants(zone, policy, from, to)?.first() {
                return Ok(Some(x));
            }
            from = to;
            w = w.saturating_mul(4);
        }
        Ok(None)
    }
}

pub fn secs_of_day(t: NaiveDateTime) -> u32 {
    use chrono::Timelike;
    t.num_seconds_from_midnight()
}
pub fn ndt_to_label(t: NaiveDateTime) -> i64 {
    t.and_utc().timestamp()
}
pub fn label_to_ndt(l: i64) -> NaiveDateTime {
    chrono::DateTime::from_timestamp(l, 0).unwrap().naive_utc()
}
pub fn ymdhms(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> NaiveDateTime {
    NaiveDate::from_ymd_opt(y, mo, d)
        .unwrap()
        .and_hms_opt(h, mi, s)
        .unwrap()
}
pub fn utc_secs(y: i32, mo: u32, d: u32, h: u32, mi: u32, s: u32) -> i64 {
    ndt_to_label(ymdhms(y, mo, d, h, mi, s))
}
pub fn add_days(t: NaiveDateTime, n: i64) -> NaiveDateTime {
    t + Duration::days(n)
}

// ---------------------------------------------------------------- zones

#[derive(Clone, Copy, Debug)]
pub struct Seg {
    pub start: i64,
    pub end: i64,
    pub off: i64,
}

pub enum Resolution {
    Unique(i64),
    Overlap {
        first: i64,
        second: i64,
        before: i64,
        after: i64,
    },
    Gap {
        t: i64,
        before: i64,
        after: i64,
    },
    Unknown,
}

/// Piecewise-constant UTC offsets read from jiff over a bounded window.
pub struct RefZone {
    pub name: String,
    pub segs: Vec<Seg>,
}

impl RefZone {
    /// Covers at least `[lo, hi)` plus a margin.
    pub fn load(name: &str, lo: i64, hi: i64) -> RefZone {
        use jiff::{tz::TimeZone, Timestamp};
        let (canon, data) = jiff_tzdb::get(name).expect("zone");
        let tz = TimeZone::tzif(canon, data).expect("tzif");
        let margin = 10 * 86400;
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
        RefZone {
            name: name.to_string(),
            segs,
        }
    }

    pub fn offset_range(&self, lo: i64, hi: i64) -> (i64, i64) {
        let mut mn = i64::MAX;
        let mut mx = i64::MIN;
        for s in &self.segs {
            if s.end > lo && s.start < hi {
                mn = mn.min(s.off);
                mx = mx.max(s.off);
            }
        }
        (mn, mx)
    }

    /// Transition instants (offset changes) in `[lo, hi)`.
    pub fn transitions(&self, lo: i64, hi: i64) -> Vec<(i64, i64, i64)> {
        self.segs
            .windows(2)
            .filter(|w| w[0].end >= lo && w[0].end < hi)
            .map(|w| (w[0].end, w[0].off, w[1].off))
            .collect()
    }

    /// All instants u with wall(u) = label, then gap detection.
    pub fn resolve(&self, label: i64) -> Resolution {
        let mut found: Vec<(i64, i64)> = Vec::new();
        for s in &self.segs {
            let u = label - s.off;
            if u >= s.start && u < s.end {
                found.push((u, s.off));
            }
        }
        found.sort();
        match found.len() {
            1 => Resolution::Unique(found[0].0),
            2 => Resolution::Overlap {
                first: found[0].0,
                second: found[1].0,
                before: found[0].1,
                after: found[1].1,
            },
            0 => {
                for w in self.segs.windows(2) {
                    let t = w[0].end;
                    let (b, a) = (w[0].off, w[1].off);
                    if a > b && label >= t + b && label < t + a {
                        return Resolution::Gap {
                            t,
                            before: b,
                            after: a,
                        };
                    }
                }
                Resolution::Unknown
            }
            _ => Resolution::Unknown,
        }
    }
}

// ---------------------------------------------------------------- previous

/// First and last instant of the domain, 0001-01-01T00:00:00Z and
/// 9999-12-31T23:59:59Z. As labels they are the first and last label.
pub const ERA_FIRST: i64 = -62_135_596_800;
pub const ERA_LAST: i64 = 253_402_300_799;

/// Days after which the Gregorian calendar repeats, weekdays included.
const CYCLE_DAYS: i64 = 146_097;

/// The answer of a `previous` query over a bounded lookback.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RefPrevious {
    /// The greatest occurrence before the cursor.
    At(i64),
    /// Nothing precedes the cursor. This is proved: the walk reached the
    /// first day of year 1 or of the first selectable year, or it covered a
    /// whole Gregorian cycle without a matching day.
    Exhausted,
    /// The lookback held neither an occurrence nor a label that fails the
    /// query, and it ended before that proof. Something may lie before it.
    NothingInSpan,
    /// A label resolves to an instant outside years 1 through 9999.
    OutOfRange,
    /// `MissingTime`, `RepeatedTime` or `Unsupported`.
    Error(RefError),
}

/// What a zone and a policy make of one matching label.
enum Settled {
    /// The instants of the label. None if the policy skips it.
    Fires(Vec<i64>),
    /// The label is rejected.
    Rejected(Rejected),
}

#[derive(Clone, Copy)]
struct Rejected {
    /// The two UTC projections, `e <= l`.
    e: i64,
    l: i64,
    why: RefPrevious,
}

impl RefCron {
    /// Applies the policy (None is the dialect default) to one label.
    fn settle(&self, zone: &RefZone, policy: Option<RPolicy>, label: i64) -> Settled {
        let (e, l, chosen) = match zone.resolve(label) {
            Resolution::Unique(u) => (u, u, Ok(vec![u])),
            Resolution::Gap { t, before, after } => {
                let (e, l) = (label - after, label - before);
                let chosen = policy
                    .map_or_else(|| self.default_policy(true, after - before), Ok)
                    .and_then(|p| match p.gap {
                        RGap::Skip => Ok(vec![]),
                        RGap::ShiftForward => Ok(vec![l]),
                        RGap::ShiftBackward => Ok(vec![e]),
                        RGap::Transition => Ok(vec![t]),
                        RGap::Error => Err(RefError::MissingTime),
                    });
                (e, l, chosen)
            }
            Resolution::Overlap {
                first,
                second,
                before,
                after,
            } => {
                let chosen = policy
                    .map_or_else(|| self.default_policy(false, before - after), Ok)
                    .and_then(|p| match p.overlap {
                        ROverlap::Earlier => Ok(vec![first]),
                        ROverlap::Later => Ok(vec![second]),
                        ROverlap::Both => Ok(vec![first, second]),
                        ROverlap::Skip => Ok(vec![]),
                        ROverlap::Error => Err(RefError::RepeatedTime),
                    });
                (first, second, chosen)
            }
            // Needs three readings of one label, so changes closer together
            // than the 48 hours that docs/engine.md requires.
            Resolution::Unknown => panic!("{}: label {label} has no reading", zone.name),
        };
        let in_era = |u: &i64| (ERA_FIRST..=ERA_LAST).contains(u);
        match chosen {
            Err(error) => Settled::Rejected(Rejected {
                e,
                l,
                why: RefPrevious::Error(error),
            }),
            Ok(v) if v.iter().all(in_era) => Settled::Fires(v),
            Ok(_) => Settled::Rejected(Rejected {
                e,
                l,
                why: RefPrevious::OutOfRange,
            }),
        }
    }

    /// The greatest occurrence before `t` with labels read as UTC, looking
    /// back over at least `span` seconds.
    pub fn previous_utc(&self, t: i64, span: i64) -> RefPrevious {
        let utc = RefZone {
            name: "UTC".to_string(),
            segs: vec![Seg {
                start: i64::MIN / 4,
                end: i64::MAX / 4,
                off: 0,
            }],
        };
        // Every label is unique, so the policy is never consulted.
        self.previous_zoned(&utc, Some(R_LITERAL_CLOCK), t, span)
    }

    /// The greatest occurrence before `t` in a zone, looking back over at
    /// least `span` seconds. `policy` of None uses the dialect default. An
    /// answer slightly before the span is returned if the last days hold it.
    ///
    /// `zone` must be loaded from `t - span` or earlier: a `RefZone` extends
    /// its first and last offsets without end.
    ///
    /// Walks civil days downwards, settles every label of a matching day and
    /// stops when no label of an earlier day can matter.
    pub fn previous_zoned(
        &self,
        zone: &RefZone,
        policy: Option<RPolicy>,
        t: i64,
        span: i64,
    ) -> RefPrevious {
        assert!((ERA_FIRST..=ERA_LAST).contains(&t), "cursor {t}");
        if policy.is_none() && self.dialect == Dialect::EventBridge {
            return RefPrevious::Error(RefError::Unsupported);
        }
        // Nothing precedes the first instant, so no label can change the answer.
        if t == ERA_FIRST {
            return RefPrevious::Exhausted;
        }
        let from = t.saturating_sub(span);
        // Both projections of a label use offsets of the zone, so
        // label - max_off <= e <= l <= label - min_off.
        let (min_off, max_off) = zone.offset_range(i64::MIN / 4, i64::MAX / 4);
        let first_year = match &self.years {
            None => 1,
            Some(ys) => ys.first().map_or(1, |&y| y.max(1)),
        };
        let first_day = NaiveDate::from_ymd_opt(first_year, 1, 1).unwrap();
        let times = self.times();

        // e < t needs label < t + max_off.
        let mut day = label_to_ndt((t - 1 + max_off).min(ERA_LAST)).date();
        let mut r: Option<i64> = None;
        let mut rejected: Vec<(i64, Rejected)> = Vec::new();
        let mut walked = 0;
        let mut matching_days = 0;
        // Set when the walk ends without proving that nothing came earlier.
        let mut cut = false;
        while day >= first_day {
            let midnight = ndt_to_label(day.and_hms_opt(0, 0, 0).unwrap());
            // The labels left are before `end`, so their l is before this.
            let end = midnight + 86_400;
            let latest = end - min_off;
            if r.is_some_and(|r| latest <= r) {
                break;
            }
            if r.is_none() {
                if self.years.is_none() && walked >= CYCLE_DAYS && matching_days == 0 {
                    return RefPrevious::Exhausted;
                }
                if latest <= from {
                    cut = true;
                    break;
                }
            }
            if self.day_matches(day.year(), day.month(), day.day()) {
                matching_days += 1;
                for &s in &times {
                    let label = midnight + i64::from(s);
                    match self.settle(zone, policy, label) {
                        Settled::Fires(v) => {
                            r = v.into_iter().filter(|&u| u < t).chain(r).max();
                        }
                        Settled::Rejected(x) => rejected.push((label, x)),
                    }
                }
            }
            walked += 1;
            day = day.pred_opt().unwrap();
        }

        // Without r the bound is the start of the era. If the walk was cut,
        // an r may exist, but before `from`: a label with l >= from exceeds
        // it. Changes are 48 hours apart, so a greater label never has a
        // smaller l and the greatest label is among those listed.
        let relevant = |x: &Rejected| {
            x.e < t
                && match r {
                    Some(r) => x.l > r,
                    None if cut => x.l >= from.max(ERA_FIRST),
                    None => x.l >= ERA_FIRST,
                }
        };
        let greatest = rejected
            .iter()
            .filter(|(_, x)| relevant(x))
            .max_by_key(|(label, _)| *label);
        match (greatest, r) {
            (Some((_, x)), _) => x.why,
            (None, Some(r)) => RefPrevious::At(r),
            (None, None) if cut && from > ERA_FIRST => RefPrevious::NothingInSpan,
            (None, None) => RefPrevious::Exhausted,
        }
    }
}

// ---------------------------------------------------------------- parsing

const MACROS_VIXIE: [(&str, &str); 7] = [
    ("@yearly", "0 0 1 1 *"),
    ("@annually", "0 0 1 1 *"),
    ("@monthly", "0 0 1 * *"),
    ("@weekly", "0 0 * * 0"),
    ("@daily", "0 0 * * *"),
    ("@midnight", "0 0 * * *"),
    ("@hourly", "0 * * * *"),
];

const MONTHS: [&str; 12] = [
    "JAN", "FEB", "MAR", "APR", "MAY", "JUN", "JUL", "AUG", "SEP", "OCT", "NOV", "DEC",
];
const DAYS: [&str; 7] = ["SUN", "MON", "TUE", "WED", "THU", "FRI", "SAT"];

#[derive(Clone, Copy, PartialEq, Eq)]
enum Names {
    None,
    Month,
    Dow,
}

#[derive(Clone, Copy)]
struct Fld {
    min: u32,
    max: u32,
    names: Names,
    /// Value of the name SUN for weekday fields (0 or 1).
    dow_base: u32,
}

impl Fld {
    fn new(min: u32, max: u32, names: Names) -> Fld {
        Fld {
            min,
            max,
            names,
            dow_base: 0,
        }
    }
    /// Value of a three-letter name in this field, case-insensitively.
    fn name(&self, tok: &str) -> Option<u32> {
        let up = tok.to_ascii_uppercase();
        match self.names {
            Names::None => None,
            Names::Month => MONTHS.iter().position(|m| *m == up).map(|i| i as u32 + 1),
            Names::Dow => DAYS
                .iter()
                .position(|m| *m == up)
                .map(|i| i as u32 + self.dow_base),
        }
    }
}

fn split_blank(text: &str) -> Vec<&str> {
    text.split([' ', '\t']).filter(|s| !s.is_empty()).collect()
}

fn all_digits(s: &str) -> bool {
    !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit())
}
/// Saturating decimal value of an all-digit string.
fn dec(s: &str) -> u64 {
    let mut v: u64 = 0;
    for b in s.bytes() {
        v = v.saturating_mul(10).saturating_add(u64::from(b - b'0'));
        if v > 1 << 40 {
            return 1 << 40;
        }
    }
    v
}
fn stepped(from: u32, to: u32, n: u32) -> impl Iterator<Item = u32> {
    (from..=to).step_by(n.max(1) as usize)
}

impl RefCron {
    pub fn parse(d: Dialect, text: &str) -> Result<RefCron, RefError> {
        if text.len() > 1024 {
            return Err(RefError::InputLimit);
        }
        match d {
            Dialect::Posix => parse_posix(text),
            Dialect::Vixie => parse_vixie(text),
            Dialect::Quartz => parse_quartz(text, false),
            Dialect::EventBridge => parse_eventbridge(text),
            Dialect::Kubernetes => parse_k8s(text),
        }
    }
}

fn five_fields() -> [Fld; 5] {
    [
        Fld::new(0, 59, Names::None),
        Fld::new(0, 23, Names::None),
        Fld::new(1, 31, Names::None),
        Fld::new(1, 12, Names::Month),
        Fld::new(0, 7, Names::Dow),
    ]
}

fn full(f: &Fld) -> Set {
    (f.min..=f.max).collect()
}

/// Fold weekday 7 onto Sunday.
fn fold_sunday(mut s: Set) -> Set {
    if s.remove(&7) {
        s.insert(0);
    }
    s
}

// ---- POSIX

fn parse_posix(text: &str) -> Result<RefCron, RefError> {
    let toks = split_blank(text);
    if toks.len() != 5 {
        return Err(RefError::Invalid);
    }
    let flds = [
        Fld::new(0, 59, Names::None),
        Fld::new(0, 23, Names::None),
        Fld::new(1, 31, Names::None),
        Fld::new(1, 12, Names::None),
        Fld::new(0, 6, Names::None),
    ];
    let mut diag = Diag::default();
    let mut sets = Vec::new();
    for (t, f) in toks.iter().zip(flds.iter()) {
        sets.push(posix_field(t, f, &mut diag));
    }
    diag.finish()?;
    let [mins, hours, dom, months, dow]: [Set; 5] = sets.try_into().unwrap();
    Ok(RefCron {
        dialect: Dialect::Posix,
        secs: [0].into(),
        mins,
        hours,
        months,
        years: None,
        day: DayRule::Posix {
            dom,
            dow,
            dom_restricted: toks[2] != "*",
            month_restricted: toks[3] != "*",
            dow_restricted: toks[4] != "*",
        },
        wildcard_job: false,
    })
}

fn posix_field(text: &str, f: &Fld, diag: &mut Diag) -> Set {
    if text == "*" {
        return full(f);
    }
    let mut set = Set::new();
    for item in text.split(',') {
        let parts: Vec<&str> = item.split('-').collect();
        if parts.len() > 2 || parts.iter().any(|p| !all_digits(p)) {
            diag.inv();
            continue;
        }
        let vals: Vec<u64> = parts.iter().map(|p| dec(p)).collect();
        if vals
            .iter()
            .any(|&v| v < u64::from(f.min) || v > u64::from(f.max))
        {
            diag.inv();
            continue;
        }
        if vals.len() == 2 && vals[0] > vals[1] {
            diag.uns();
            continue;
        }
        let (a, b) = (vals[0] as u32, *vals.last().unwrap() as u32);
        set.extend(a..=b);
    }
    set
}

// ---- Vixie

fn parse_vixie(text: &str) -> Result<RefCron, RefError> {
    let toks = split_blank(text);
    if text.trim_matches([' ', '\t']).starts_with('@') {
        if toks.len() == 1 {
            if toks[0] == "@reboot" {
                return Err(RefError::Unsupported);
            }
            if let Some((_, exp)) = MACROS_VIXIE.iter().find(|(m, _)| *m == toks[0]) {
                let mut c = parse_vixie(exp)?;
                // Macro star flags: @weekly stars day of month; all others
                // star both day fields. Their sets are full where starred.
                if let DayRule::Starred { starred, .. } = &mut c.day {
                    *starred = true;
                }
                c.wildcard_job = toks[0] == "@hourly";
                return Ok(c);
            }
        }
        return Err(RefError::Invalid);
    }
    if toks.len() != 5 {
        return Err(RefError::Invalid);
    }
    let flds = five_fields();
    let mut diag = Diag::default();
    let mut sets = Vec::new();
    for (t, f) in toks.iter().zip(flds.iter()) {
        sets.push(vixie_field(t, f, &mut diag));
    }
    diag.finish()?;
    let [mins, hours, dom, months, dow]: [Set; 5] = sets.try_into().unwrap();
    let star = |s: &str| s.starts_with('*');
    Ok(RefCron {
        dialect: Dialect::Vixie,
        secs: [0].into(),
        mins,
        hours,
        months,
        years: None,
        day: DayRule::Starred {
            dom,
            dow: fold_sunday(dow),
            starred: star(toks[2]) || star(toks[4]),
        },
        wildcard_job: star(toks[0]) || star(toks[1]),
    })
}

fn vixie_field(text: &str, f: &Fld, diag: &mut Diag) -> Set {
    let mut set = Set::new();
    let chars: Vec<char> = text.chars().collect();
    let is_dom = f.min == 1 && f.max == 31 && f.names == Names::None;
    if is_dom && text == "$" {
        diag.uns();
        return set;
    }
    let mut pos = 0;
    // Reads a maximal run of ASCII letters and digits.
    let run = |pos: &mut usize| -> String {
        let st = *pos;
        while *pos < chars.len() && chars[*pos].is_ascii_alphanumeric() {
            *pos += 1;
        }
        chars[st..*pos].iter().collect()
    };
    // A token: a number or a name of the field. None when flagged.
    let atom = |t: &str, diag: &mut Diag| -> Option<u32> {
        if t.len() > 10 || (all_digits(t) && dec(t) > i32::MAX as u64) {
            diag.uns();
            return None;
        }
        let v = if all_digits(t) {
            dec(t)
        } else if t.len() == 3 {
            match f.name(t) {
                Some(v) => u64::from(v),
                None => {
                    diag.inv();
                    return None;
                }
            }
        } else {
            diag.inv();
            return None;
        };
        if v < u64::from(f.min) || v > u64::from(f.max) {
            diag.inv();
            return None;
        }
        Some(v as u32)
    };
    loop {
        // Item start.
        let Some(&c) = chars.get(pos) else {
            diag.inv(); // empty item
            return set;
        };
        if c == '~' {
            diag.uns();
            return set;
        }
        if !(c.is_ascii_alphanumeric() || c == '*') {
            diag.inv();
            return set;
        }
        let star = c == '*';
        let mut ends: Vec<Option<u32>> = Vec::new();
        let mut broken = false;
        if star {
            pos += 1;
        } else {
            let t = run(&mut pos);
            ends.push(atom(&t, diag));
            if chars.get(pos) == Some(&'-') {
                pos += 1;
                let t = run(&mut pos);
                if t.is_empty() {
                    diag.inv(); // missing range end
                    return set;
                }
                ends.push(atom(&t, diag));
            }
        }
        // `a/n` is Invalid whatever the value and the step are.
        if ends.len() == 1 && chars.get(pos) == Some(&'/') {
            diag.inv();
        }
        let mut step: Option<u32> = None;
        if chars.get(pos) == Some(&'/') {
            pos += 1;
            let t = run(&mut pos);
            if t.is_empty() {
                diag.inv(); // missing step
                return set;
            }
            if t.len() > 10 || (all_digits(&t) && dec(&t) > i32::MAX as u64) {
                diag.uns();
                broken = true;
            } else if !all_digits(&t) || dec(&t) == 0 {
                diag.inv();
                broken = true;
            } else {
                step = Some(dec(&t) as u32);
            }
        }
        // Semantics of the item read so far.
        if !broken && ends.iter().all(|e| e.is_some()) {
            let v: Vec<u32> = ends.iter().map(|e| e.unwrap()).collect();
            if star {
                if let Some(n) = step {
                    if n > f.max - f.min {
                        diag.uns();
                    } else {
                        set.extend(stepped(f.min, f.max, n));
                    }
                } else {
                    set.extend(full(f));
                }
            } else if v.len() == 1 {
                set.insert(v[0]);
            } else if v[0] > v[1] {
                diag.uns();
            } else {
                match step {
                    None => set.extend(v[0]..=v[1]),
                    Some(n) if v[0] < v[1] && n > v[1] - f.min => diag.uns(),
                    Some(n) => set.extend(stepped(v[0], v[1], n)),
                }
            }
        }
        // What follows the item.
        match chars.get(pos) {
            None => return set,
            Some(',') => pos += 1,
            Some(_) => {
                // Debian skips the rest of the field; it is not validated.
                diag.uns();
                return set;
            }
        }
    }
}

// ---- Kubernetes

const K8S_DESCRIPTORS: [(&str, &str); 7] = MACROS_VIXIE;

fn parse_k8s(text: &str) -> Result<RefCron, RefError> {
    if text.contains("TZ") {
        return Err(RefError::Invalid);
    }
    if text.starts_with('@') {
        if let Some((_, exp)) = K8S_DESCRIPTORS.iter().find(|(m, _)| *m == text) {
            let mut c = parse_k8s(exp)?;
            if let DayRule::Starred { starred, .. } = &mut c.day {
                *starred = true;
            }
            return Ok(c);
        }
        return if text.starts_with("@every ") {
            Err(RefError::Unsupported)
        } else {
            Err(RefError::Invalid)
        };
    }
    let toks: Vec<&str> = text.split_whitespace().collect();
    if toks.len() != 5 {
        return Err(RefError::Invalid);
    }
    let flds = [
        Fld::new(0, 59, Names::None),
        Fld::new(0, 23, Names::None),
        Fld::new(1, 31, Names::None),
        Fld::new(1, 12, Names::Month),
        Fld::new(0, 6, Names::Dow),
    ];
    let mut diag = Diag::default();
    let mut sets = Vec::new();
    let mut stars = Vec::new();
    for (t, f) in toks.iter().zip(flds.iter()) {
        let (s, st) = k8s_field(t, f, &mut diag);
        sets.push(s);
        stars.push(st);
    }
    diag.finish()?;
    let [mins, hours, dom, months, dow]: [Set; 5] = sets.try_into().unwrap();
    Ok(RefCron {
        dialect: Dialect::Kubernetes,
        secs: [0].into(),
        mins,
        hours,
        months,
        years: None,
        day: DayRule::Starred {
            dom,
            dow,
            starred: stars[2] || stars[4],
        },
        wildcard_job: false,
    })
}

/// Returns the set and whether any item is starred.
fn k8s_field(text: &str, f: &Fld, diag: &mut Diag) -> (Set, bool) {
    let mut set = Set::new();
    let mut starred = false;
    let items: Vec<&str> = text.split(',').filter(|s| !s.is_empty()).collect();
    if items.is_empty() {
        diag.uns();
    }
    let num = |tok: &str| -> Option<u64> {
        // Go's Atoi: optional '+', digits, at most 2^63 - 1.
        let d = tok.strip_prefix('+').unwrap_or(tok);
        if !all_digits(d) {
            return None;
        }
        let t = d.trim_start_matches('0');
        if t.len() > 19 {
            return None;
        }
        let v: u128 = if t.is_empty() { 0 } else { t.parse().ok()? };
        if v > i64::MAX as u128 {
            None
        } else {
            Some(v as u64)
        }
    };
    let atom = |tok: &str| -> Option<u32> {
        let v = match num(tok) {
            Some(v) => v,
            None => u64::from(f.name(tok).filter(|_| tok.len() == 3)?),
        };
        if v < u64::from(f.min) || v > u64::from(f.max) {
            None
        } else {
            Some(v as u32)
        }
    };
    for item in items {
        let halves: Vec<&str> = item.split('/').collect();
        if halves.len() > 2 {
            diag.inv();
            continue;
        }
        let range = halves[0];
        let step = if halves.len() == 2 {
            match num(halves[1]) {
                Some(n) if n >= 1 => Some(n.min(1 << 20) as u32),
                _ => {
                    diag.inv();
                    continue;
                }
            }
        } else {
            None
        };
        // Only the rest of the range is ignored; the step is checked above.
        if range.starts_with("*-") || range.starts_with("?-") {
            diag.uns();
            continue;
        }
        let (a, b, star) = if range == "*" || range == "?" {
            (f.min, f.max, true)
        } else {
            let atoms: Vec<&str> = range.split('-').collect();
            if atoms.len() > 2 {
                diag.inv();
                continue;
            }
            let vals: Vec<Option<u32>> = atoms.iter().map(|a| atom(a)).collect();
            if vals.iter().any(|v| v.is_none()) {
                diag.inv();
                continue;
            }
            let a = vals[0].unwrap();
            let b = if atoms.len() == 2 {
                vals[1].unwrap()
            } else if step.is_some() {
                f.max
            } else {
                a
            };
            if a > b {
                diag.inv();
                continue;
            }
            (a, b, false)
        };
        if star && step.is_none_or(|n| n == 1) {
            starred = true;
        }
        set.extend(stepped(a, b, step.unwrap_or(1)));
    }
    (set, starred)
}

// ---- Quartz and EventBridge

#[derive(Clone, Copy, PartialEq, Eq)]
enum K {
    Sec,
    Min,
    Hour,
    Dom,
    Month,
    Dow,
    Year,
}

impl K {
    fn fld(self) -> Fld {
        match self {
            K::Sec | K::Min => Fld::new(0, 59, Names::None),
            K::Hour => Fld::new(0, 23, Names::None),
            K::Dom => Fld::new(1, 31, Names::None),
            K::Month => Fld::new(1, 12, Names::Month),
            K::Dow => Fld {
                min: 1,
                max: 7,
                names: Names::Dow,
                dow_base: 1,
            },
            K::Year => Fld::new(1970, 2199, Names::None),
        }
    }
    fn modulus(self) -> u32 {
        match self {
            K::Sec | K::Min => 60,
            K::Hour => 24,
            K::Dom => 31,
            K::Month => 12,
            K::Dow => 7,
            K::Year => 0,
        }
    }
    /// Largest accepted step for `*/n` and `a/n`.
    fn step_max(self) -> u32 {
        match self {
            K::Sec | K::Min => 59,
            K::Hour => 23,
            K::Dom => 31,
            K::Month => 12,
            K::Dow => 7,
            K::Year => 2199,
        }
    }
}

enum QRes {
    Set(Set),
    Question,
    Dom(DomSpec),
    Dow(DowSpec),
}

fn quartz_chars_ok(text: &str) -> bool {
    text.chars()
        .all(|c| c.is_ascii_alphanumeric() || "*?,-/# \t".contains(c))
}

fn parse_eventbridge(text: &str) -> Result<RefCron, RefError> {
    let t = text.trim_matches([' ', '\t']);
    let inner = if t.starts_with("cron(") {
        match t.strip_suffix(')') {
            Some(s) => &s["cron(".len()..],
            None => return Err(RefError::Invalid),
        }
    } else {
        t
    };
    if inner.bytes().any(|b| b.is_ascii_lowercase()) {
        // Lowercase is Unsupported unless uppercasing makes it Invalid.
        return match parse_quartz(&inner.to_ascii_uppercase(), true) {
            Err(RefError::Invalid) => Err(RefError::Invalid),
            _ => Err(RefError::Unsupported),
        };
    }
    parse_quartz(inner, true)
}

fn parse_quartz(text: &str, eb: bool) -> Result<RefCron, RefError> {
    if !quartz_chars_ok(text) {
        return Err(RefError::Invalid);
    }
    let toks = split_blank(text);
    let mut diag = Diag::default();
    let kinds: Vec<K> = if eb {
        if toks.len() != 6 {
            return Err(RefError::Invalid);
        }
        vec![K::Min, K::Hour, K::Dom, K::Month, K::Dow, K::Year]
    } else {
        if toks.len() < 6 {
            return Err(RefError::Invalid);
        }
        if toks.len() > 7 {
            diag.uns();
        }
        let mut k = vec![K::Sec, K::Min, K::Hour, K::Dom, K::Month, K::Dow];
        if toks.len() >= 7 {
            k.push(K::Year);
        }
        k
    };
    let mut secs: Set = [0].into();
    let (mut mins, mut hours, mut months) = (Set::new(), Set::new(), Set::new());
    let mut years: Option<BTreeSet<i32>> = None;
    let mut dom = QRes::Question;
    let mut dow = QRes::Question;
    for (t, k) in toks.iter().zip(kinds.iter()) {
        let r = q_field(t, *k, eb, &mut diag);
        match (k, r) {
            (K::Sec, QRes::Set(s)) => secs = s,
            (K::Min, QRes::Set(s)) => mins = s,
            (K::Hour, QRes::Set(s)) => hours = s,
            (K::Month, QRes::Set(s)) => months = s,
            (K::Year, QRes::Set(s)) => years = Some(s.into_iter().map(|v| v as i32).collect()),
            (K::Dom, r) => dom = r,
            (K::Dow, r) => dow = r,
            _ => {}
        }
    }
    let day = match (dom, dow) {
        (QRes::Question, QRes::Question) => {
            if eb {
                diag.uns();
            } else {
                diag.inv();
            }
            DayRule::Dom(DomSpec::Set(Set::new()))
        }
        (QRes::Question, QRes::Set(s)) => {
            DayRule::Dow(DowSpec::Set(s.into_iter().map(|v| v - 1).collect()))
        }
        (QRes::Question, QRes::Dow(s)) => DayRule::Dow(s),
        (QRes::Set(s), QRes::Question) => DayRule::Dom(DomSpec::Set(s)),
        (QRes::Dom(s), QRes::Question) => DayRule::Dom(s),
        _ => {
            diag.inv();
            DayRule::Dom(DomSpec::Set(Set::new()))
        }
    };
    diag.finish()?;
    let years = years.unwrap_or_else(|| (1970..=2199).collect());
    Ok(RefCron {
        dialect: if eb {
            Dialect::EventBridge
        } else {
            Dialect::Quartz
        },
        secs,
        mins,
        hours,
        months,
        years: Some(years),
        day,
        wildcard_job: false,
    })
}

/// What one operand of an item is, in the words of the profile. An operand
/// is the text between `,`, `/` and `-`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Operand {
    /// Nothing between the separators.
    Missing,
    /// Contains `#`. Nothing else in it is checked.
    Hash,
    /// Digits, not yet checked against the field.
    Number(u64),
    /// A three-letter name of the field.
    Name(u32),
    /// `L`, `W`, `LW`, `nL` or `nW` with `n` digits or a weekday name.
    Special,
    /// Four or more letters that start with a name of the field.
    LongName,
    /// Anything else, including an operand with `*` or `?`.
    Other,
}

fn special_token(run: &str) -> bool {
    let up = run.to_ascii_uppercase();
    if ["L", "W", "LW"].contains(&up.as_str()) {
        return true;
    }
    match up.strip_suffix(['L', 'W']) {
        Some(n) => all_digits(n) || DAYS.contains(&n),
        None => false,
    }
}

fn operand(text: &str, f: &Fld) -> Operand {
    let letters = text.bytes().all(|b| b.is_ascii_alphabetic());
    if text.is_empty() {
        Operand::Missing
    } else if text.contains('#') {
        Operand::Hash
    } else if all_digits(text) {
        Operand::Number(dec(text))
    } else if let Some(v) = f.name(text) {
        Operand::Name(v)
    } else if special_token(text) {
        Operand::Special
    } else if letters && text.len() >= 4 && f.name(&text[..3]).is_some() {
        Operand::LongName
    } else {
        Operand::Other
    }
}

/// Classifies an operand used as a value or range end. The value is returned
/// only when it is valid.
fn q_value(op: Operand, kind: K, eb: bool, diag: &mut Diag) -> Option<u32> {
    let f = kind.fld();
    match op {
        Operand::Number(v) if v >= u64::from(f.min) && v <= u64::from(f.max) => Some(v as u32),
        // Quartz accepts other years, but not with one meaning.
        Operand::Number(_) if kind == K::Year && !eb => {
            diag.uns();
            None
        }
        Operand::Name(v) => Some(v),
        Operand::Special | Operand::Hash | Operand::LongName => {
            diag.uns();
            None
        }
        Operand::Number(_) | Operand::Missing | Operand::Other => {
            diag.inv();
            None
        }
    }
}

fn q_field(text: &str, kind: K, eb: bool, diag: &mut Diag) -> QRes {
    if text == "?" && matches!(kind, K::Dom | K::Dow) {
        return QRes::Question;
    }
    let special = match kind {
        K::Dom => dom_special(text, eb, diag),
        K::Dow => dow_special(text, eb, diag),
        _ => None,
    };
    if let Some(r) = special {
        return r;
    }
    let mut set = Set::new();
    for item in text.split(',') {
        q_item(item, kind, eb, diag, &mut set);
    }
    QRes::Set(set)
}

/// One list item that is not a whole-field special form. Every rule is
/// checked on its own, so an Invalid part is found beside an Unsupported one.
fn q_item(item: &str, kind: K, eb: bool, diag: &mut Diag, out: &mut Set) {
    let f = kind.fld();
    let year = kind == K::Year;
    let parts: Vec<&str> = item.split('/').collect();
    if parts.len() > 2 {
        diag.inv();
        return;
    }

    // The range part: `*`, or operands separated by `-`.
    let star = parts[0] == "*";
    let ends: Vec<Operand> = if star {
        vec![]
    } else {
        parts[0].split('-').map(|t| operand(t, &f)).collect()
    };
    let vals: Vec<Option<u32>> = ends.iter().map(|&e| q_value(e, kind, eb, diag)).collect();
    if ends.len() > 2 {
        if ends
            .iter()
            .any(|e| matches!(e, Operand::Special | Operand::Hash))
        {
            diag.uns();
        } else {
            diag.inv();
        }
    }

    // The step part. A range is not a step, whatever its ends are.
    let mut step: Option<u64> = None;
    if let Some(text) = parts.get(1) {
        match operand(text, &f) {
            _ if text.contains('-') => diag.inv(),
            Operand::Number(n) => step = Some(n),
            Operand::Special | Operand::Hash => diag.uns(),
            Operand::Missing | Operand::Name(_) | Operand::LongName | Operand::Other => diag.inv(),
        }
        if eb && kind == K::Dow {
            diag.inv();
        }
    }

    // Rules about two ends together. They need the kinds of the ends and
    // their order, not that both are inside the field.
    let named = ends.iter().any(|e| matches!(e, Operand::Name(_)));
    match ends[..] {
        [Operand::Number(_), Operand::Name(_)] | [Operand::Name(_), Operand::Number(_)] if !eb => {
            diag.inv();
        }
        [Operand::Number(a), Operand::Number(b)] if year && !eb && a > b => diag.inv(),
        _ => {}
    }

    // Rules about the size of a step.
    if let Some(n) = step {
        let above = n > u64::from(kind.step_max());
        let single = ends.len() == 1 && vals[0].is_some();
        if eb {
            if n == 0 || above {
                diag.uns();
            }
        } else {
            if (star || single) && !year && above {
                diag.inv();
            }
            // `a-b/0`, and any year step of 0.
            if n == 0 && (year || ends.len() == 2) {
                diag.uns();
            }
            if named {
                diag.uns();
            }
        }
    }

    // The meaning, for items whose parts are all valid. A step of 0 is left
    // only after `*` and a single value, where it changes nothing.
    if vals.iter().any(|v| v.is_none()) || vals.len() > 2 {
        return;
    }
    let n = step.map(|n| n.min(1 << 20) as u32);
    let (from, to) = match vals[..] {
        [] => (f.min, f.max),
        [Some(a)] => match n {
            None | Some(0) => (a, a),
            Some(_) => (a, f.max),
        },
        [Some(a), Some(b)] => (a, b),
        _ => unreachable!(),
    };
    if from <= to {
        out.extend(stepped(from, to, n.unwrap_or(1)));
        return;
    }
    // A wrapping range.
    if year || step.is_some() || (eb && kind != K::Hour) {
        diag.uns();
        return;
    }
    let m = kind.modulus();
    for v in from..=to + m {
        let x = v % m;
        out.insert(if x == 0 && f.min == 1 { m } else { x });
    }
}

/// The whole-field forms of day of month: `L`, `L-n`, `LW` and `nW`.
fn dom_special(text: &str, eb: bool, diag: &mut Diag) -> Option<QRes> {
    let up = text.to_ascii_uppercase();
    let none = || Some(QRes::Set(Set::new()));
    if up == "L" {
        return Some(QRes::Dom(DomSpec::Last));
    }
    if let Some(n) = up.strip_prefix("L-") {
        if all_digits(n) {
            let n = dec(n);
            if eb {
                diag.uns();
            } else if n >= 31 {
                diag.inv();
            } else if n == 0 || n >= 28 {
                diag.uns();
            } else {
                return Some(QRes::Dom(DomSpec::LastOffset(n as u32)));
            }
            return none();
        }
    }
    if up == "LW" {
        if eb {
            diag.uns();
            return none();
        }
        return Some(QRes::Dom(DomSpec::LastWeekday));
    }
    if let Some(n) = up.strip_suffix('W') {
        if all_digits(n) {
            let n = dec(n);
            if n == 0 || (!eb && n >= 32) {
                diag.inv();
            } else if n >= 29 {
                diag.uns();
            } else {
                return Some(QRes::Dom(DomSpec::NearestWeekday(n as u32)));
            }
            return none();
        }
    }
    None
}

/// The whole-field forms of day of week: `L`, `nL` and `n#k`.
fn dow_special(text: &str, eb: bool, diag: &mut Diag) -> Option<QRes> {
    let f = K::Dow.fld();
    let none = || Some(QRes::Set(Set::new()));
    let up = text.to_ascii_uppercase();
    if up == "L" {
        return Some(QRes::Dow(DowSpec::Set([6].into())));
    }
    if let Some(n) = up.strip_suffix('L') {
        if all_digits(n) || DAYS.contains(&n) {
            return match q_value(operand(n, &f), K::Dow, eb, diag) {
                Some(w) => Some(QRes::Dow(DowSpec::LastOf(w - 1))),
                None => none(),
            };
        }
    }
    if let Some((n, k)) = up.split_once('#') {
        let one_run = !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric());
        if all_digits(k) && one_run && !special_token(n) {
            let day = q_value(operand(n, &f), K::Dow, eb, diag);
            let k = dec(k);
            if !(1..=5).contains(&k) {
                diag.inv();
                return none();
            }
            return match day {
                Some(w) => Some(QRes::Dow(DowSpec::Nth(w - 1, k as u32))),
                None => none(),
            };
        }
    }
    None
}

// ---------------------------------------------------------------- self checks

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn classification_basics() {
        use Dialect::*;
        assert!(RefCron::parse(Posix, "0 0 1 6 5").is_ok());
        assert_eq!(
            RefCron::parse(Posix, "5-1 * * * *").err(),
            Some(RefError::Unsupported)
        );
        assert_eq!(
            RefCron::parse(Vixie, "*/60 * * * *").err(),
            Some(RefError::Unsupported)
        );
        assert_eq!(
            RefCron::parse(Vixie, "5/15 * * * *").err(),
            Some(RefError::Invalid)
        );
        assert_eq!(
            RefCron::parse(Quartz, "0 0 12 * * *").err(),
            Some(RefError::Invalid)
        );
        assert_eq!(
            RefCron::parse(Kubernetes, "@every 1h").err(),
            Some(RefError::Unsupported)
        );
        assert!(RefCron::parse(EventBridge, "cron(0/30 20-2 ? * MON-FRI *)").is_ok());
    }

    #[track_caller]
    fn class(d: Dialect, text: &str, want: RefError) {
        assert_eq!(RefCron::parse(d, text).err(), Some(want), "{d:?} `{text}`");
    }

    /// Vixie `a/n` is Invalid whatever else is wrong with the value or the
    /// step, because Invalid outranks Unsupported.
    #[test]
    fn vixie_step_on_single_value_is_invalid() {
        use RefError::{Invalid, Unsupported};
        // A step above 2^31 - 1 or longer than ten characters, in each field.
        for step in ["2147483648", "00000000001", "abcdefghijk"] {
            for e in [
                format!("9/{step} * * * *"),
                format!("* 9/{step} * * *"),
                format!("* * 9/{step} * *"),
                format!("* * * 9/{step} *"),
                format!("* * * JAN/{step} *"),
                format!("* * * * 5/{step}"),
                format!("* * * * MON/{step}"),
                format!("1,9/{step} * * * *"),
            ] {
                class(Dialect::Vixie, &e, Invalid);
            }
        }
        // The value is the Unsupported part.
        for e in [
            "2147483648/5 * * * *",
            "* 00000000009/5 * * *",
            "* * 2147483648/2147483648 * *",
        ] {
            class(Dialect::Vixie, e, Invalid);
        }
        // Without the step on a single value these stay Unsupported.
        for e in [
            "* 2147483648 * * *",
            "*/2147483648 * * * *",
            "1-9/2147483648 * * * *",
            "9-2147483648/2 * * * *",
        ] {
            class(Dialect::Vixie, e, Unsupported);
        }
    }

    /// robfig ignores the rest of a range after `*-`, not the step.
    #[test]
    fn kubernetes_step_after_open_range_is_checked() {
        use RefError::{Invalid, Unsupported};
        for item in [
            "*-/0",
            "?-/0",
            "*-5/0",
            "?-x/+0",
            "*-/",
            "*-/x",
            "?-1/-1",
            "*-/9223372036854775808",
            "1,*-/0",
        ] {
            for i in 0..5 {
                let mut f = ["*"; 5];
                f[i] = item;
                class(Dialect::Kubernetes, &f.join(" "), Invalid);
            }
        }
        for item in ["*-", "?-", "*-/1", "?-9/5", "*-x/9223372036854775807"] {
            for i in 0..5 {
                let mut f = ["*"; 5];
                f[i] = item;
                class(Dialect::Kubernetes, &f.join(" "), Unsupported);
            }
        }
    }

    #[track_caller]
    fn class_is(d: Dialect, text: &str, want: Option<RefError>) {
        assert_eq!(RefCron::parse(d, text).err(), want, "{d:?} `{text}`");
    }

    /// Classes derived by hand from the profile, one reason per group.
    #[test]
    fn quartz_and_eventbridge_hand_classes() {
        use Dialect::{EventBridge as E, Quartz as Q};
        use RefError::{Invalid, Unsupported};
        for (d, e) in [
            // Neither a number, a name of the field, a long name nor a
            // special token.
            (Q, "0 0 XL ? * 2"),
            (Q, "0 0 LON ? * 2"),
            (Q, "0 0 0 ? * JULL"),
            (Q, "0 0 0 ? WL 2"),
            (Q, "0 0 0 ? WW 2"),
            (Q, "0 0 0 ? LL 2"),
            (Q, "0 0 0 ? * 0LL"),
            (Q, "0 0 0 1LW * ?"),
            (Q, "0 30 L1 W * ?"),
            (Q, "0 30 1 HW * ?"),
            (Q, "0 30 1 aW * ?"),
            (Q, "L L L L0 4 ?"),
            (Q, "0 0 0 ? * CAL-#"),
            (E, "0 0 ? * MONL2 *"),
            // A step that is a name, a long name, a range, `*` or such a run.
            (Q, "0 0 0 ? * */XL"),
            (Q, "0 0 0 ? * */JUL"),
            (Q, "0 0 0 ? */JANL 2"),
            (Q, "0 0 0 ? */L-1 2"),
            (Q, "0 0 0 ? */2#1-3 2"),
            (Q, "0 0 0 ? L/* 2"),
            (Q, "0 0 0 ? L/JAN 2"),
            (Q, "0 0 0 ? * #/WL"),
            (Q, "0 0 0 ? * 1/-L"),
            (Q, "00   */7JUL #  ? * 1 71UU0#3"),
            // A missing value, range end or step.
            (Q, "0 0 -# ? * 2"),
            (Q, "0 0 -L ? * 2"),
            (Q, "0 0 L/ ? * 2"),
            (Q, "0 0 /# ? * 2"),
            // The operand beside a `#` or a special token is checked.
            (Q, "0 0 FOO/2#2 ? * 2"),
            (Q, "0 0 0 ? * WW/#"),
            (Q, "0 0 2-L-99 ? * 2"),
            (E, "0 0 ? * 2 1/1#1"),
            // Mixed ends and a descending year range, beside such a step.
            (Q, "0 0 0 ? 2-JAN/L 2"),
            (Q, "0 0 12 ? * 1 2030-2020/L"),
            (Q, "0 0 12 ? * 1 2300-2250"),
            // Whole-field `n#k`.
            (Q, "0 0 0 ? * MONDAYL#0"),
            (Q, "0 0 0 ? * MONDAY#6"),
            (Q, "0 0 0 ? * S#2"),
            (Q, "0 0 0 ? * A#2"),
            (Q, "0 0 0 ? * W6#3"),
            (Q, "0 0 0 ? * XL#2"),
            (Q, "0 0 0 ? * 0#2"),
            (Q, "5 0 12 ? * 3THU#3"),
            // `*` that is not the whole range part.
            (Q, "0 0 0 ? W* 2"),
            (Q, "0 0 0 ? *XL 2"),
            (Q, "0 0 0 ? *L 2"),
            (Q, "0 0 0 ? *-W 2"),
            (Q, "0 0 0 ? *-2#1 2"),
            (Q, "0 30 1 LW*- * ?"),
            // Too many ends or steps.
            (Q, "0 0 2-2-2 ? * 2"),
            (Q, "0 0 2-2-2/L ? * 2"),
            (Q, "0 0 2/2/L ? * 2"),
            // Steps in EventBridge's day of week.
            (E, "0 0 ? * L/2 *"),
            (E, "0 0 ? * MONDAY/2 *"),
            (E, "0 0 ? * 2#1/2 *"),
            (E, "0 0 ? * 1,l/2 *"),
        ] {
            class(d, e, Invalid);
        }
        for (d, e) in [
            // A numeric step beside an Unsupported operand is not checked.
            (Q, "0 0 0 ? L/0 2"),
            (Q, "0 0 0 ? L/99 2"),
            (Q, "0 0 0 ? * MONDAY/99"),
            (E, "0 0 ? L/99 2 *"),
            (E, "0 0 ? * 2 L/1"),
            // More than two ends, one of them special.
            (Q, "0 0 2-L-2 ? * 2"),
            (E, "0 0 3-L-8/15 * ? *"),
            // The text of an operand with `#` is not checked.
            (Q, "0 0 0 ? #0 2"),
            (Q, "0 0 0 ? #99 2"),
            (Q, "0 0 0 ? 2#99 2"),
            (Q, "0 0 0 ? *#XL 2"),
            (Q, "0 0 0 ? * A#2,1"),
            (Q, "0 0 0 ? * 99#X"),
            // The left side is a special token, so this is not `n#k`.
            (Q, "0 0 0 ? * W#0"),
            (Q, "0 0 0 ? * 6L#9"),
            (Q, "0 0 0 ? * MONDAY#2"),
            (Q, "0 0 0 ? * */MONL"),
            (E, "0 0 ? * mon#2 *"),
        ] {
            class(d, e, Unsupported);
        }
    }

    /// The class of an item found a second way: each operand has a class
    /// written down by hand, and the item takes the worst class of its
    /// operands and of the rules about them together.
    #[test]
    fn quartz_and_eventbridge_item_compositions() {
        #[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
        enum C {
            Ok,
            Uns,
            Inv,
        }
        use C::{Inv, Ok as Fine, Uns};
        // Operands that mean the same in every field.
        let common = [
            ("", Inv),
            ("XL", Inv),
            ("LL", Inv),
            ("1LW", Inv),
            ("L1", Inv),
            ("LON", Inv),
            ("7A", Inv),
            ("*L", Inv),
            ("L*", Inv),
            ("**", Inv),
            ("L", Uns),
            ("W", Uns),
            ("LW", Uns),
            ("99L", Uns),
            ("0W", Uns),
            ("FRIL", Uns),
            ("SUNW", Uns),
            ("#", Uns),
            ("#99", Uns),
            ("*#", Uns),
            ("XL#X", Uns),
        ];
        let tokens = ["L", "W", "LW", "99L", "0W", "FRIL", "SUNW"];
        // Field, two valid numbers in order, one number outside the field,
        // two names, a long name, a name of another field and the largest
        // step after `*` or one value.
        let fields = [
            (K::Sec, ["3", "09"], "60", None, 59),
            (K::Min, ["3", "09"], "60", None, 59),
            (K::Hour, ["3", "09"], "24", None, 23),
            (K::Dom, ["3", "09"], "0", None, 31),
            (
                K::Month,
                ["3", "09"],
                "13",
                Some(["JAN", "DEC", "JANL", "MON"]),
                12,
            ),
            (
                K::Dow,
                ["3", "07"],
                "8",
                Some(["MON", "FRI", "MONDAY", "JAN"]),
                7,
            ),
            (K::Year, ["1970", "2199"], "2200", None, 2199),
        ];
        let mut count = 0;
        for eb in [false, true] {
            for (kind, [lo, hi], outside, names, max) in fields {
                if eb && kind == K::Sec {
                    continue;
                }
                let year = kind == K::Year;
                let mut ops: Vec<(&str, C)> = common.to_vec();
                ops.extend([(lo, Fine), (hi, Fine)]);
                ops.push((outside, if year && !eb { Uns } else { Inv }));
                if let Some([a, b, long, foreign]) = names {
                    ops.extend([(a, Fine), (b, Fine), (long, Uns), (foreign, Inv)]);
                } else {
                    ops.extend([("JAN", Inv), ("MONDAY", Inv)]);
                }
                let is_name = |s: &str| names.is_some_and(|n| n[..2].contains(&s));
                let special = |s: &str| s.contains('#') || tokens.contains(&s);

                // Range parts with their class.
                let mut ranges: Vec<(String, C)> = vec![("*".into(), Fine)];
                for &(a, ca) in &ops {
                    ranges.push((a.into(), ca));
                    for &(b, cb) in &ops {
                        let mut c = ca.max(cb);
                        let numbers = all_digits(a) && all_digits(b);
                        let mixed = (is_name(a) && all_digits(b)) || (all_digits(a) && is_name(b));
                        if mixed && !eb {
                            c = Inv;
                        }
                        let value = |s: &str| match names {
                            Some([x, y, ..]) if s == x => [1, 2][usize::from(y == "FRI")],
                            Some([_, y, ..]) if s == y => [12, 6][usize::from(y == "FRI")],
                            _ => dec(s),
                        };
                        if year && !eb && numbers && dec(a) > dec(b) {
                            c = Inv;
                        } else if c == Fine && value(a) > value(b) && eb && kind != K::Hour {
                            c = Uns;
                        }
                        ranges.push((format!("{a}-{b}"), c));
                        // Three ends: every middle, between a few outer ends.
                        let outer = ["", "XL", "L", "#99", lo, outside];
                        if !outer.contains(&a) || !outer.contains(&b) {
                            continue;
                        }
                        for &(m, cm) in &ops {
                            let any = [a, m, b].iter().any(|s| special(s));
                            let c = ca.max(cm).max(cb).max(if any { Uns } else { Inv });
                            ranges.push((format!("{a}-{m}-{b}"), c));
                        }
                    }
                }

                let mut check = |item: &str, want: C| {
                    // In a list, so that no item is a whole-field form.
                    let field = if count % 2 == 0 {
                        format!("{lo},{item}")
                    } else {
                        format!("{item},{lo},{hi}")
                    };
                    let err = match want {
                        Fine => None,
                        Uns => Some(RefError::Unsupported),
                        Inv => Some(RefError::Invalid),
                    };
                    let mut diag = Diag::default();
                    q_field(&field, kind, eb, &mut diag);
                    assert_eq!(diag.finish().err(), err, "eb {eb} `{field}`");
                    count += 1;
                    if count % 101 != 0 {
                        return;
                    }
                    // Some of them as whole expressions, in both cases.
                    let mut f = ["0", "0", "0", "?", "*", "2", "*"];
                    if kind == K::Dom {
                        f[5] = "?";
                    }
                    f[kind as usize] = &field;
                    let text = f[usize::from(eb)..].join(" ");
                    let d = [Dialect::Quartz, Dialect::EventBridge][usize::from(eb)];
                    class_is(d, &text, err);
                    // Lowercase text in EventBridge is at best Unsupported.
                    let low = text.to_ascii_lowercase();
                    if eb && low != text && want != Inv {
                        class_is(d, &low, Some(RefError::Unsupported));
                    } else {
                        class_is(d, &low, err);
                    }
                };
                for (range, cr) in &ranges {
                    check(range, *cr);
                    let three = range.matches('-').count() == 2;
                    // Steps that are not numbers. Three ends take only a few.
                    for (s, cs) in [("L", Uns), ("#0", Uns), ("*", Inv), ("L-1", Inv), ("", Inv)] {
                        let mut c = (*cr).max(cs);
                        if eb && kind == K::Dow {
                            c = Inv;
                        }
                        check(&format!("{range}/{s}"), c);
                    }
                    if three {
                        check(
                            &format!("{range}/2"),
                            if eb && kind == K::Dow { Inv } else { *cr },
                        );
                        continue;
                    }
                    for (s, cs) in ops.iter().filter(|o| !all_digits(o.0)) {
                        // Names and long names are valid operands but no steps.
                        let is_step = *cs == Uns && special(s);
                        let mut c = (*cr).max(if is_step { Uns } else { Inv });
                        if eb && kind == K::Dow {
                            c = Inv;
                        }
                        check(&format!("{range}/{s}"), c);
                    }
                    let pair = range.contains('-');
                    let ends: Vec<&str> = range.split('-').collect();
                    let named = ends.iter().any(|e| is_name(e));
                    // Whether the ends run backwards, in a range that is
                    // accepted without a step.
                    let wraps = pair && ends == [hi, lo]
                        || names.is_some_and(|[a, b, ..]| ends == [b, a])
                        || (eb
                            && kind == K::Month
                            && [["09", "JAN"], ["DEC", "3"], ["DEC", "09"]]
                                .iter()
                                .any(|e| ends == *e));
                    for n in [0, 1, max, max + 1, 99_999] {
                        let mut c = *cr;
                        if eb && kind == K::Dow {
                            c = Inv;
                        } else if *cr == Fine {
                            let above = n > max;
                            if eb && (n == 0 || above || wraps) {
                                c = Uns;
                            } else if !eb && !pair && above && !year {
                                c = Inv;
                            } else if !eb && (named || wraps || (n == 0 && (pair || year))) {
                                c = Uns;
                            }
                        }
                        check(&format!("{range}/{n}"), c);
                        check(&format!("{range}/{n}/{n}"), Inv);
                    }
                }
            }
        }
        assert_eq!(count, 467_277);
    }

    #[test]
    fn next_agrees_with_labels() {
        for (d, e) in [
            (Dialect::Vixie, "0 0 */2 * sun"),
            (Dialect::Kubernetes, "*/17 3-5 */10 * Sun"),
            (Dialect::Quartz, "15 30 4 ? * 6L"),
            (Dialect::Quartz, "0 0 0 15W * ?"),
            (Dialect::Posix, "0 0 1 6 5"),
        ] {
            let c = RefCron::parse(d, e).unwrap();
            let lo = utc_secs(2013, 1, 1, 0, 0, 0);
            let hi = utc_secs(2014, 12, 31, 0, 0, 0);
            let labels = c.labels(lo, hi);
            let mut cur = label_to_ndt(lo - 1);
            let mut walked = Vec::new();
            while let Some(n) = c.next_local(cur, label_to_ndt(hi - 1)) {
                walked.push(ndt_to_label(n));
                cur = n;
            }
            assert_eq!(labels, walked, "{e}");
            // Brute force by whole-minute steps, for minute-resolution rules.
            if c.secs != [0].into() {
                continue;
            }
            let mut brute = Vec::new();
            let mut l = lo;
            while l < hi {
                let t = label_to_ndt(l);
                use chrono::Timelike;
                if c.matches(
                    t.year(),
                    t.month(),
                    t.day(),
                    t.hour(),
                    t.minute(),
                    t.second(),
                ) {
                    brute.push(l);
                }
                l += 60;
            }
            assert_eq!(labels, brute, "{e}");
        }
    }

    // ------------------------------------------------------------ previous

    use RefPrevious::{At, Exhausted, NothingInSpan, OutOfRange};
    const DAY: i64 = 86_400;
    const YEAR: i64 = 366 * DAY;
    const MISSING: RefPrevious = RefPrevious::Error(RefError::MissingTime);
    const REPEATED: RefPrevious = RefPrevious::Error(RefError::RepeatedTime);
    const UNSUPPORTED: RefPrevious = RefPrevious::Error(RefError::Unsupported);

    const GAPS: [RGap; 5] = [
        RGap::Skip,
        RGap::ShiftForward,
        RGap::ShiftBackward,
        RGap::Transition,
        RGap::Error,
    ];
    const OVERLAPS: [ROverlap; 5] = [
        ROverlap::Earlier,
        ROverlap::Later,
        ROverlap::Both,
        ROverlap::Skip,
        ROverlap::Error,
    ];

    /// `2025-01-06T09:30:00Z` as Unix seconds.
    fn z(text: &str) -> i64 {
        let n: Vec<u32> = text
            .trim_end_matches('Z')
            .split(['-', 'T', ':'])
            .map(|p| p.parse().unwrap())
            .collect();
        assert_eq!(n.len(), 6, "{text}");
        utc_secs(n[0] as i32, n[1], n[2], n[3], n[4], n[5])
    }
    fn at(text: &str) -> RefPrevious {
        At(z(text))
    }
    fn gap(gap: RGap) -> Option<RPolicy> {
        let overlap = ROverlap::Error;
        Some(RPolicy { gap, overlap })
    }
    fn overlap(overlap: ROverlap) -> Option<RPolicy> {
        let gap = RGap::Error;
        Some(RPolicy { gap, overlap })
    }
    /// Previous with a year of lookback in a zone of the database.
    fn prev(d: Dialect, e: &str, zone: &str, p: Option<RPolicy>, t: &str) -> RefPrevious {
        let (c, t) = (RefCron::parse(d, e).unwrap(), z(t));
        let zone = RefZone::load(zone, t - YEAR, t);
        c.previous_zoned(&zone, p, t, YEAR)
    }
    /// A zone with the given first offset and changes `(instant, offset)`.
    fn made_up(first: i64, changes: &[(i64, i64)]) -> RefZone {
        let (mut start, mut off, mut segs) = (i64::MIN / 4, first, Vec::new());
        for &(end, next) in changes {
            segs.push(Seg { start, end, off });
            (start, off) = (end, next);
        }
        let end = i64::MAX / 4;
        segs.push(Seg { start, end, off });
        let name = "made up".to_string();
        RefZone { name, segs }
    }

    #[test]
    fn previous_era_constants() {
        assert_eq!(ERA_FIRST, z("0001-01-01T00:00:00Z"));
        assert_eq!(ERA_LAST, z("9999-12-31T23:59:59Z"));
    }

    /// Every row of the examples table of the section, in its order.
    #[test]
    fn previous_examples_table() {
        const NY: &str = "America/New_York";
        const LH: &str = "Australia/Lord_Howe";
        // A leap day is at most eight years before the cursor.
        for (e, t, want) in [
            (
                "30 9 * * 1-5",
                "2025-01-06T09:30:00Z",
                at("2025-01-03T09:30:00Z"),
            ),
            (
                "0 0 29 2 *",
                "2104-02-29T00:00:00Z",
                at("2096-02-29T00:00:00Z"),
            ),
            (
                "0 0 1 1 *",
                "0001-01-01T00:00:01Z",
                at("0001-01-01T00:00:00Z"),
            ),
            ("0 0 1 1 *", "0001-01-01T00:00:00Z", Exhausted),
        ] {
            for d in [Dialect::Posix, Dialect::Vixie, Dialect::Kubernetes] {
                let c = RefCron::parse(d, e).unwrap();
                assert_eq!(c.previous_utc(z(t), 9 * YEAR), want, "{d:?} {e} {t}");
            }
        }
        let noon = "2025-03-09T12:00:00Z";
        for (e, zone, p, t, want) in [
            // Standard time is five hours behind UTC: 02:30 is 07:30Z.
            (
                "30 2 * * *",
                NY,
                gap(RGap::Skip),
                noon,
                at("2025-03-08T07:30:00Z"),
            ),
            (
                "30 2 * * *",
                NY,
                gap(RGap::ShiftForward),
                noon,
                at("2025-03-09T07:30:00Z"),
            ),
            (
                "30 2 * * *",
                NY,
                gap(RGap::ShiftBackward),
                noon,
                at("2025-03-09T06:30:00Z"),
            ),
            (
                "30 2 * * *",
                NY,
                gap(RGap::Transition),
                noon,
                at("2025-03-09T07:00:00Z"),
            ),
            ("30 2 * * *", NY, gap(RGap::Error), noon, MISSING),
            (
                "30 2 * * *",
                NY,
                gap(RGap::Error),
                "2025-03-09T06:30:00Z",
                at("2025-03-08T07:30:00Z"),
            ),
            // 03:30 EDT is 07:30Z, which is l of the missing 02:30.
            (
                "30 2,3 * * *",
                NY,
                gap(RGap::Error),
                "2025-03-09T07:30:01Z",
                at("2025-03-09T07:30:00Z"),
            ),
            (
                "30 2,3 * * *",
                NY,
                gap(RGap::Error),
                "2025-03-09T07:30:00Z",
                MISSING,
            ),
            (
                "30 1 * * *",
                NY,
                overlap(ROverlap::Both),
                "2025-11-02T12:00:00Z",
                at("2025-11-02T06:30:00Z"),
            ),
            (
                "30 1 * * *",
                NY,
                overlap(ROverlap::Both),
                "2025-11-02T06:30:00Z",
                at("2025-11-02T05:30:00Z"),
            ),
            (
                "30 1 * * *",
                NY,
                overlap(ROverlap::Earlier),
                "2025-11-02T12:00:00Z",
                at("2025-11-02T05:30:00Z"),
            ),
            (
                "30 1 * * *",
                NY,
                overlap(ROverlap::Later),
                "2025-11-02T06:30:00Z",
                at("2025-11-01T05:30:00Z"),
            ),
            (
                "15,30 2 * * *",
                LH,
                gap(RGap::ShiftForward),
                "2025-10-04T16:00:00Z",
                at("2025-10-04T15:45:00Z"),
            ),
            (
                "15,30 2 * * *",
                LH,
                gap(RGap::ShiftForward),
                "2025-10-04T15:45:00Z",
                at("2025-10-04T15:30:00Z"),
            ),
        ] {
            for d in [Dialect::Posix, Dialect::Vixie, Dialect::Kubernetes] {
                assert_eq!(prev(d, e, zone, p, t), want, "{d:?} {e} {p:?} {t}");
            }
        }
    }

    /// The error rule at its edges, by hand.
    #[test]
    fn previous_error_rule() {
        const NY: &str = "America/New_York";
        let k = Dialect::Kubernetes;
        let p = gap(RGap::Error);
        // Gap label 02:30: e = 06:30Z, l = 07:30Z. One second after e it
        // counts, though the clock has not changed yet.
        assert_eq!(
            prev(k, "30 2 * * *", NY, p, "2025-03-09T06:30:01Z"),
            MISSING
        );
        // 03:30 EDT is 07:30Z too, so l is not after r. Shifting the missing
        // label could not change this answer.
        let e = "30 2,3 * * *";
        assert_eq!(
            prev(k, e, NY, p, "2025-03-09T07:30:01Z"),
            at("2025-03-09T07:30:00Z")
        );
        assert_eq!(prev(k, e, NY, p, "2025-03-09T07:30:00Z"), MISSING);
        // 03:15 EDT is 07:15Z, before l.
        let e = "15 2,3 * * *";
        assert_eq!(
            prev(k, e, NY, p, "2025-03-09T07:15:01Z"),
            at("2025-03-09T07:15:00Z")
        );
        let e = "15,30 2,3 * * *";
        assert_eq!(prev(k, e, NY, p, "2025-03-09T07:20:00Z"), MISSING);

        // Overlap label 01:30: e = 05:30Z, l = 06:30Z.
        let p = overlap(ROverlap::Error);
        let e = "30 1 * * *";
        assert_eq!(
            prev(k, e, NY, p, "2025-11-02T05:30:00Z"),
            at("2025-11-01T05:30:00Z")
        );
        assert_eq!(prev(k, e, NY, p, "2025-11-02T05:30:01Z"), REPEATED);
        // Still the greatest candidate just before the next day's 01:30 EST.
        assert_eq!(prev(k, e, NY, p, "2025-11-03T06:30:00Z"), REPEATED);
        assert_eq!(
            prev(k, e, NY, p, "2025-11-03T06:30:01Z"),
            at("2025-11-03T06:30:00Z")
        );
    }

    /// Of several failing labels the greatest one gives the error. The made-up
    /// zone is UTC, then +1 from the 2nd, then UTC from the 5th, both at
    /// 00:00Z. `30 0 2 1 *` is missing on the 2nd. On the 5th, 00:30 is
    /// repeated: at 23:30Z on the 4th and at 00:30Z on the 5th.
    #[test]
    fn previous_greatest_label_gives_the_error() {
        let changes = [
            (z("2025-01-02T00:00:00Z"), 3600),
            (z("2025-01-05T00:00:00Z"), 0),
        ];
        let zone = made_up(0, &changes);
        let p = Some(RPolicy {
            gap: RGap::Error,
            overlap: ROverlap::Error,
        });
        let c = RefCron::parse(Dialect::Posix, "30 0 2,5 1 *").unwrap();
        let ask = |t: &str, span| c.previous_zoned(&zone, p, z(t), span);
        assert_eq!(ask("2025-01-06T00:00:00Z", 2 * YEAR), REPEATED);
        assert_eq!(ask("2025-01-04T23:30:00Z", 2 * YEAR), MISSING);
        // The same without an occurrence in the span.
        assert_eq!(ask("2025-01-06T00:00:00Z", 10 * DAY), REPEATED);
        assert_eq!(ask("2025-01-04T23:30:00Z", 10 * DAY), MISSING);
        // e of the missing label is 23:30Z on the 1st, so it does not count.
        assert_eq!(
            ask("2025-01-01T23:30:00Z", 2 * YEAR),
            at("2024-01-05T00:30:00Z")
        );
    }

    /// The Vixie table for changes of less than, more than and exactly three
    /// hours. Fixed is `30 h * * *` and wildcard is `30 */n * * *`.
    #[test]
    fn previous_vixie_default() {
        const NY: &str = "America/New_York";
        let v = |e: &str, zone: &str, t: &str| prev(Dialect::Vixie, e, zone, None, t);
        // Gap, fixed: runs at the change. Before that, the day before.
        let e = "30 2 * * *";
        assert_eq!(v(e, NY, "2025-03-09T12:00:00Z"), at("2025-03-09T07:00:00Z"));
        assert_eq!(v(e, NY, "2025-03-09T07:00:00Z"), at("2025-03-08T07:30:00Z"));
        // Gap, wildcard: 02:30 is skipped and 00:30 EST is 05:30Z.
        let e = "30 */2 * * *";
        assert_eq!(v(e, NY, "2025-03-09T08:00:00Z"), at("2025-03-09T05:30:00Z"));
        // A wildcard minute: 01:59 EST is the last minute before the change.
        let e = "* 1,2 * * *";
        assert_eq!(v(e, NY, "2025-03-09T12:00:00Z"), at("2025-03-09T06:59:00Z"));
        // Overlap, fixed: 01:30 runs in the first pass only.
        let e = "30 1 * * *";
        assert_eq!(v(e, NY, "2025-11-02T12:00:00Z"), at("2025-11-02T05:30:00Z"));
        assert_eq!(v(e, NY, "2025-11-02T05:30:00Z"), at("2025-11-01T05:30:00Z"));
        // Overlap, wildcard: both passes. 01:59 EST is 06:59Z.
        let e = "* 1 * * *";
        assert_eq!(v(e, NY, "2025-11-02T12:00:00Z"), at("2025-11-02T06:59:00Z"));
        assert_eq!(v(e, NY, "2025-11-02T06:00:00Z"), at("2025-11-02T05:59:00Z"));
        let e = "@hourly";
        assert_eq!(v(e, NY, "2025-11-02T06:00:01Z"), at("2025-11-02T06:00:00Z"));
        assert_eq!(v(e, NY, "2025-11-02T06:00:00Z"), at("2025-11-02T05:00:00Z"));

        // Apia left out 2011-12-30, from -10 to +14 at 10:00Z. More than three
        // hours, so a fixed job skips it: 02:30 on the 29th is 12:30Z. On the
        // 31st, 02:30 is 12:30Z on the 30th.
        let e = "30 2 * * *";
        let apia = "Pacific/Apia";
        assert_eq!(
            v(e, apia, "2011-12-30T12:30:00Z"),
            at("2011-12-29T12:30:00Z")
        );
        assert_eq!(
            v(e, apia, "2011-12-30T12:30:01Z"),
            at("2011-12-30T12:30:00Z")
        );

        // Casey went from +8 to +11 at 2009-10-17T18:00Z, 02:00 to 05:00:
        // exactly three hours forward follows the first table.
        let casey = "Antarctica/Casey";
        let t = "2009-10-17T20:00:00Z";
        assert_eq!(v("30 3 * * *", casey, t), at("2009-10-17T18:00:00Z"));
        // Wildcard: 02:00 to 04:30 are skipped, and 01:30 at +8 is 17:30Z.
        let e = "*/30 1-4 * * *";
        assert_eq!(v(e, casey, t), at("2009-10-17T17:30:00Z"));

        // Back to +8 at 2010-03-04T15:00Z, 02:00 on the 5th to 23:00 on the
        // 4th. 23:30 on the 4th has e = 12:30Z and l = 15:30Z.
        let e = "30 23 * * *";
        assert_eq!(
            v(e, casey, "2010-03-04T12:30:00Z"),
            at("2010-03-03T12:30:00Z")
        );
        assert_eq!(v(e, casey, "2010-03-04T12:30:01Z"), UNSUPPORTED);
        assert_eq!(v(e, casey, "2010-03-05T15:30:00Z"), UNSUPPORTED);
        assert_eq!(
            v(e, casey, "2010-03-05T15:30:01Z"),
            at("2010-03-05T15:30:00Z")
        );
        // The same for a wildcard job.
        assert_eq!(v("* 23 * * *", casey, "2010-03-04T16:00:00Z"), UNSUPPORTED);
        // A policy of the caller replaces the rule.
        assert_eq!(
            prev(
                Dialect::Vixie,
                "30 23 * * *",
                casey,
                overlap(ROverlap::Both),
                "2010-03-04T16:00:00Z"
            ),
            at("2010-03-04T15:30:00Z")
        );

        // Four hours backward, +4 to UTC at 2025-06-10T00:00Z: 04:00 to 00:00.
        // Every job runs in both passes. 02:30 is at 22:30Z and at 02:30Z.
        let zone = made_up(4 * 3600, &[(z("2025-06-10T00:00:00Z"), 0)]);
        let c = RefCron::parse(Dialect::Vixie, "30 2 * * *").unwrap();
        let ask = |t: &str| c.previous_zoned(&zone, None, z(t), YEAR);
        assert_eq!(ask("2025-06-10T12:00:00Z"), at("2025-06-10T02:30:00Z"));
        assert_eq!(ask("2025-06-10T02:30:00Z"), at("2025-06-09T22:30:00Z"));
        assert_eq!(ask("2025-06-09T22:30:00Z"), at("2025-06-08T22:30:00Z"));
    }

    /// The defaults of the other dialects at the New York changes.
    #[test]
    fn previous_other_defaults() {
        const NY: &str = "America/New_York";
        let (spring, autumn) = ("2025-03-09T12:00:00Z", "2025-11-02T12:00:00Z");
        for (d, gap_job, overlap_job, in_gap, in_overlap) in [
            // Shift forward, first pass.
            (
                Dialect::Posix,
                "30 2 * * *",
                "30 1 * * *",
                "2025-03-09T07:30:00Z",
                "2025-11-02T05:30:00Z",
            ),
            // Skip, second pass.
            (
                Dialect::Quartz,
                "0 30 2 * * ?",
                "0 30 1 * * ?",
                "2025-03-08T07:30:00Z",
                "2025-11-02T06:30:00Z",
            ),
            // Skip, both passes.
            (
                Dialect::Kubernetes,
                "30 2 * * *",
                "30 1 * * *",
                "2025-03-08T07:30:00Z",
                "2025-11-02T06:30:00Z",
            ),
        ] {
            assert_eq!(prev(d, gap_job, NY, None, spring), at(in_gap), "{d:?}");
            assert_eq!(
                prev(d, overlap_job, NY, None, autumn),
                at(in_overlap),
                "{d:?}"
            );
        }
        // EventBridge has no default, wherever the cursor is.
        let (d, e) = (Dialect::EventBridge, "30 2 * * ? *");
        assert_eq!(prev(d, e, NY, None, "2025-06-01T00:00:00Z"), UNSUPPORTED);
        assert_eq!(
            prev(d, e, NY, gap(RGap::Skip), spring),
            at("2025-03-08T07:30:00Z")
        );
    }

    /// A span that held nothing is told apart from a proof of `Exhausted`.
    #[test]
    fn previous_span_and_exhaustion() {
        let c = RefCron::parse(Dialect::Posix, "0 0 29 2 *").unwrap();
        // 1900 is not a leap year.
        let t = z("1904-02-29T00:00:00Z");
        assert_eq!(c.previous_utc(t, 7 * YEAR), NothingInSpan);
        assert_eq!(c.previous_utc(t, 9 * YEAR), at("1896-02-29T00:00:00Z"));
        // Year 4 is the first leap year.
        let t = z("0004-02-29T00:00:00Z");
        assert_eq!(c.previous_utc(t, YEAR), NothingInSpan);
        assert_eq!(c.previous_utc(t, 4 * YEAR), Exhausted);
        assert_eq!(c.previous_utc(t + 1, YEAR), At(t));
        // No date at all: 400 years prove it.
        let c = RefCron::parse(Dialect::Posix, "0 0 31 2 *").unwrap();
        let t = z("2025-01-01T00:00:00Z");
        assert_eq!(c.previous_utc(t, 399 * 365 * DAY), NothingInSpan);
        assert_eq!(c.previous_utc(t, 401 * YEAR), Exhausted);
        assert_eq!(c.previous_utc(ERA_FIRST, 0), Exhausted);

        // Quartz and EventBridge start in 1970.
        for (d, e) in [
            (Dialect::Quartz, "0 0 0 1 1 ?"),
            (Dialect::EventBridge, "0 0 1 1 ? *"),
        ] {
            let c = RefCron::parse(d, e).unwrap();
            assert_eq!(c.previous_utc(1, DAY), At(0));
            assert_eq!(c.previous_utc(0, DAY), Exhausted);
            assert_eq!(c.previous_utc(z("1500-01-01T00:00:00Z"), DAY), Exhausted);
            let last = "2199-01-01T00:00:00Z";
            let t = z("2300-01-01T00:00:00Z");
            assert_eq!(c.previous_utc(t, 100 * 365 * DAY), NothingInSpan);
            assert_eq!(c.previous_utc(t, 103 * YEAR), at(last));
        }
        // The bound is on the label. 1970 begins in Tokyo at 15:00Z.
        let tokyo = "Asia/Tokyo";
        let (d, e) = (Dialect::Quartz, "0 0 0 1 1 ?");
        assert_eq!(
            prev(d, e, tokyo, None, "1969-12-31T15:00:01Z"),
            at("1969-12-31T15:00:00Z")
        );
        assert_eq!(prev(d, e, tokyo, None, "1969-12-31T15:00:00Z"), Exhausted);

        // The last second of the era is a cursor and never an answer.
        let c = RefCron::parse(Dialect::Quartz, "* * * * * ?").unwrap();
        let t = z("2025-01-01T00:00:00Z");
        assert_eq!(c.previous_utc(t, 1), At(t - 1));
        // An empty span holds nothing.
        assert_eq!(c.previous_utc(t, 0), NothingInSpan);
        let c = RefCron::parse(Dialect::Posix, "59 23 * * *").unwrap();
        assert_eq!(c.previous_utc(ERA_LAST, DAY), at("9999-12-31T23:59:00Z"));
        // Local mean time in New York is -4:56:02, in Tokyo +9:18:59. The
        // first label is an instant of the era only in New York.
        let first = "0001-01-01T00:00:00Z";
        let e = "0 0 1 1 *";
        let late = "0001-01-01T04:56:03Z";
        let ny = "America/New_York";
        assert_eq!(
            prev(Dialect::Posix, e, ny, None, late),
            at("0001-01-01T04:56:02Z")
        );
        assert_eq!(
            prev(Dialect::Posix, e, ny, None, "0001-01-01T04:56:02Z"),
            Exhausted
        );
        assert_eq!(prev(Dialect::Posix, e, tokyo, None, late), Exhausted);
        assert_eq!(prev(Dialect::Posix, e, tokyo, None, first), Exhausted);
    }

    /// Labels that a policy sends outside the era. Only made-up zones change
    /// their offset there.
    #[test]
    fn previous_out_of_range() {
        let both = |g, o| Some(RPolicy { gap: g, overlap: o });
        // +1 to UTC at the first instant: 00:30 is at -30 and +30 minutes.
        let zone = made_up(3600, &[(ERA_FIRST, 0)]);
        let c = RefCron::parse(Dialect::Posix, "30 0 1 1 *").unwrap();
        let l = ERA_FIRST + 1800;
        for (o, want) in [
            (ROverlap::Earlier, OutOfRange),
            (ROverlap::Later, At(l)),
            // The later instant is in the era, but the label is rejected.
            (ROverlap::Both, OutOfRange),
            (ROverlap::Skip, Exhausted),
            (ROverlap::Error, REPEATED),
        ] {
            let p = both(RGap::Skip, o);
            assert_eq!(c.previous_zoned(&zone, p, l + 1, DAY), want, "{o:?}");
        }
        // No label fails at the first instant. One second later it can.
        for o in OVERLAPS {
            let p = both(RGap::Error, o);
            assert_eq!(c.previous_zoned(&zone, p, ERA_FIRST, DAY), Exhausted);
        }
        let p = both(RGap::Skip, ROverlap::Error);
        assert_eq!(c.previous_zoned(&zone, p, ERA_FIRST + 1, DAY), REPEATED);
        let p = both(RGap::Skip, ROverlap::Earlier);
        assert_eq!(c.previous_zoned(&zone, p, ERA_FIRST + 1, DAY), OutOfRange);
        // An occurrence at or after l hides the label: 01:30 on the first day
        // is not repeated.
        let c = RefCron::parse(Dialect::Posix, "30 0,1 1 1 *").unwrap();
        let t = ERA_FIRST + 5400;
        assert_eq!(c.previous_zoned(&zone, p, t + 1, DAY), At(t));

        // UTC to -1 at 23:30Z on the last day: 23:15 is at 23:15Z and at
        // 00:15Z on the day after the era.
        let zone = made_up(0, &[(z("9999-12-31T23:30:00Z"), -3600)]);
        let c = RefCron::parse(Dialect::Posix, "15 23 * * *").unwrap();
        let first = z("9999-12-31T23:15:00Z");
        for (o, want) in [
            (ROverlap::Earlier, At(first)),
            (ROverlap::Later, OutOfRange),
            (ROverlap::Both, OutOfRange),
            (ROverlap::Skip, At(first - DAY)),
            (ROverlap::Error, REPEATED),
        ] {
            let p = both(RGap::Skip, o);
            assert_eq!(c.previous_zoned(&zone, p, first + 1, DAY), want, "{o:?}");
            let before = c.previous_zoned(&zone, p, first, DAY);
            assert_eq!(before, At(first - DAY), "{o:?}");
        }
    }

    /// The second way for UTC: the last step of a forward walk of `next`.
    #[test]
    fn previous_utc_is_the_last_forward_step() {
        for (d, e) in [
            (Dialect::Posix, "7 4 1 6 5"),
            (Dialect::Vixie, "0 */9 */5 * mon-fri"),
            (Dialect::Kubernetes, "30 12 13 * 5"),
            (Dialect::Quartz, "5 0 6 LW * ?"),
            (Dialect::Quartz, "0 30 6 ? * 6#5 2023-2024"),
            (Dialect::EventBridge, "cron(15 20-2 ? * MON-WED *)"),
        ] {
            let c = RefCron::parse(d, e).unwrap();
            let (lo, hi) = (z("2022-11-20T03:00:00Z"), z("2025-02-01T00:00:00Z"));
            let (mut cur, mut last) = (lo - 1, None);
            while let Some(n) = c.next_utc(cur, hi - cur) {
                // Every cursor in (cur, n] has the previous step as answer.
                for t in [cur + 1, (cur + n) / 2 + 1, n] {
                    let got = c.previous_utc(t, t - lo);
                    match last {
                        Some(x) => assert_eq!(got, At(x), "{e} {t}"),
                        // The model may look a little further than the span.
                        None => assert!(!matches!(got, At(x) if x >= lo), "{e} {t}"),
                    }
                }
                (cur, last) = (n, Some(n));
            }
            assert!(last.is_some());
        }
    }

    /// The second way for zones. It goes from instants to labels: read the
    /// clock at every second or minute of a region, and keep the readings
    /// that match. It resolves no label.
    struct Scan {
        lo: i64,
        /// Matching instants, with the width of the overlap and the pass
        /// (0 or 1) if the reading is repeated.
        read: Vec<(i64, Option<(i64, usize)>)>,
        /// Matching labels that no clock shows: change, offsets, label.
        missing: Vec<(i64, i64, i64, i64)>,
    }
    impl Scan {
        fn new(c: &RefCron, zone: &RefZone, lo: i64, hi: i64, step: i64) -> Scan {
            let hit = |label: i64| {
                use chrono::Timelike;
                let n = label_to_ndt(label);
                let (h, m, s) = (n.hour(), n.minute(), n.second());
                c.matches(n.year(), n.month(), n.day(), h, m, s)
            };
            let changes = zone.transitions(lo, hi);
            let mut read = Vec::new();
            for s in &zone.segs {
                let mut u = s.start.max(lo);
                while u < s.end.min(hi) {
                    if hit(u + s.off) {
                        let pass = changes.iter().find_map(|&(t, b, a)| {
                            let w = b - a;
                            if (t - w..t).contains(&u) {
                                Some((w, 0))
                            } else if (t..t + w).contains(&u) {
                                Some((w, 1))
                            } else {
                                None
                            }
                        });
                        read.push((u, pass));
                    }
                    u += step;
                }
            }
            let mut missing = Vec::new();
            for &(t, b, a) in &changes {
                let mut label = t + b;
                while label < t + a {
                    if hit(label) {
                        missing.push((t, b, a, label));
                    }
                    label += step;
                }
            }
            Scan { lo, read, missing }
        }

        /// The occurrences, and the rejected labels as (label, e, l, error).
        #[allow(clippy::type_complexity)]
        fn apply(
            &self,
            c: &RefCron,
            policy: Option<RPolicy>,
        ) -> (BTreeSet<i64>, Vec<(i64, i64, i64, RefError)>) {
            let rule = |gap, width| match policy {
                Some(p) => Ok(p),
                None => c.default_policy(gap, width),
            };
            let (mut fires, mut fails) = (BTreeSet::new(), Vec::new());
            for &(u, pass) in &self.read {
                let Some((w, pass)) = pass else {
                    fires.insert(u);
                    continue;
                };
                let (e, l) = if pass == 0 { (u, u + w) } else { (u - w, u) };
                // Any increasing key of the label orders the changes.
                let keep = match rule(false, w) {
                    Err(x) => Err(x),
                    Ok(p) => match p.overlap {
                        ROverlap::Error => Err(RefError::RepeatedTime),
                        ROverlap::Earlier => Ok(pass == 0),
                        ROverlap::Later => Ok(pass == 1),
                        ROverlap::Both => Ok(true),
                        ROverlap::Skip => Ok(false),
                    },
                };
                match keep {
                    Err(x) => fails.push((l, e, l, x)),
                    Ok(true) => {
                        fires.insert(u);
                    }
                    Ok(false) => {}
                }
            }
            for &(t, b, a, label) in &self.missing {
                let (e, l) = (label - a, label - b);
                match rule(true, a - b) {
                    Err(x) => fails.push((l, e, l, x)),
                    Ok(p) => match p.gap {
                        RGap::Error => fails.push((l, e, l, RefError::MissingTime)),
                        RGap::Skip => {}
                        RGap::ShiftForward => {
                            fires.insert(l);
                        }
                        RGap::ShiftBackward => {
                            fires.insert(e);
                        }
                        RGap::Transition => {
                            fires.insert(t);
                        }
                    },
                }
            }
            (fires, fails)
        }
    }

    #[test]
    fn previous_zoned_agrees_with_a_clock_scan() {
        use Dialect::*;
        let sparse = [
            (Posix, "30 2 * * *"),
            (Posix, "0,30 0-3,23 * * *"),
            (Vixie, "15,30 1-4 * * *"),
            (Vixie, "*/20 1,2,23 * * *"),
            (Vixie, "30 23 * * sun,thu"),
            (Vixie, "@hourly"),
            (Kubernetes, "*/7 * * * *"),
            (Quartz, "0 0/45 0-5 * * ?"),
            (EventBridge, "cron(30 20-3 * * ? *)"),
            // Matches nothing in most regions.
            (Kubernetes, "30 2 9 3 *"),
        ];
        let seconds = [
            (Quartz, "7/20 */3 * * * ?"),
            (Vixie, "* * * * *"),
            (Posix, "57-59 11,12 * * *"),
        ];
        let mut policies = vec![None];
        for gap in GAPS {
            policies.extend(OVERLAPS.map(|overlap| Some(RPolicy { gap, overlap })));
        }
        // (at, exhausted or nothing, errors)
        let mut seen = [0; 3];
        for (name, change, step) in [
            ("America/New_York", "2025-03-09T07:00:00Z", 60),
            ("America/New_York", "2025-11-02T06:00:00Z", 60),
            ("Australia/Lord_Howe", "2025-10-04T15:30:00Z", 60),
            ("Australia/Lord_Howe", "2025-04-05T15:00:00Z", 60),
            ("Pacific/Apia", "2011-12-30T10:00:00Z", 60),
            ("Antarctica/Casey", "2009-10-17T18:00:00Z", 60),
            ("Antarctica/Casey", "2010-03-04T15:00:00Z", 60),
            // From -4:56:02 to -5 at noon: 11:56:02 to 11:59:59 is not
            // repeated, 12:00:00 to 12:03:57 is.
            ("America/New_York", "1883-11-18T17:00:00Z", 1),
            ("Europe/London", "2025-03-30T01:00:00Z", 1),
        ] {
            let change = z(change);
            let around = if step == 60 { 4 * DAY } else { DAY / 2 };
            let (lo, hi) = (change - around, change + around);
            let zone = RefZone::load(name, lo, hi);
            assert!(zone.transitions(lo, hi).iter().any(|x| x.0 == change));
            let jobs = if step == 60 {
                &sparse[..]
            } else {
                &seconds[..]
            };
            for &(d, e) in jobs {
                // Quartz has no occurrence before 1970.
                if d == Quartz && change < 0 {
                    continue;
                }
                let c = RefCron::parse(d, e).unwrap();
                let scan = Scan::new(&c, &zone, lo, hi, step);
                for &p in &policies {
                    if d == EventBridge && p.is_none() {
                        continue;
                    }
                    let (fires, fails) = scan.apply(&c, p);
                    // Cursors at and beside whatever matters near the change,
                    // and a coarse grid.
                    let mut cursors = BTreeSet::from([change - 1, change, change + 1]);
                    let near = change - DAY - 7200..change + DAY + 7200;
                    let n = fires.len() / 12 + 1;
                    for &u in fires.iter().filter(|u| near.contains(u)).step_by(n) {
                        cursors.extend([u, u + 1]);
                    }
                    let n = fails.len() / 4 + 1;
                    for &(_, e, l, _) in fails.iter().step_by(n) {
                        cursors.extend([e, e + 1, l, l + 1]);
                    }
                    cursors.extend((0..8).map(|i| change - around / 2 + i * around / 8 + 13));
                    for t in cursors {
                        // The labels of e < t have l < t + 25 h in these
                        // zones, so the scan must hold them.
                        if t <= lo + 7200 || t + 90_000 >= hi && step == 60 {
                            continue;
                        }
                        let got = c.previous_zoned(&zone, p, t, t - scan.lo);
                        let r = fires.range(..t).next_back().copied();
                        let fail = fails
                            .iter()
                            .filter(|&&(_, e, l, _)| e < t && l > r.unwrap_or(lo - 1))
                            .max_by_key(|x| x.0);
                        let note = || format!("{name} {d:?} `{e}` {p:?} {t}");
                        match (fail, r) {
                            (Some(x), _) => {
                                seen[2] += 1;
                                assert_eq!(got, RefPrevious::Error(x.3), "{}", note());
                            }
                            (None, Some(r)) => {
                                seen[0] += 1;
                                assert_eq!(got, At(r), "{}", note());
                            }
                            (None, None) => {
                                seen[1] += 1;
                                let early = matches!(got, At(x) if x < lo);
                                assert!(early || got == NothingInSpan, "{} {got:?}", note());
                            }
                        }
                    }
                }
            }
        }
        assert!(seen.iter().all(|&n| n > 100), "{seen:?}");
    }

    /// The round trips and the page rule of the section against `next_zoned`
    /// and `zoned_instants`, for policies that reject nothing.
    #[test]
    fn previous_round_trips() {
        use Dialect::*;
        for (name, change) in [
            ("America/New_York", "2025-03-09T07:00:00Z"),
            ("America/New_York", "2025-11-02T06:00:00Z"),
            ("Australia/Lord_Howe", "2025-10-04T15:30:00Z"),
            ("Pacific/Apia", "2011-12-30T10:00:00Z"),
        ] {
            let change = z(change);
            let zone = RefZone::load(name, change - 60 * DAY, change + 60 * DAY);
            for (d, e) in [
                (Posix, "15,30 2 * * *"),
                (Vixie, "30 1,2 * * *"),
                (Vixie, "30 */2 * * *"),
                (Kubernetes, "0,45 1-3 * * *"),
                (Quartz, "0 30 2 ? * SUN"),
            ] {
                let c = RefCron::parse(d, e).unwrap();
                let mut policies = vec![None];
                for gap in GAPS.into_iter().filter(|&g| g != RGap::Error) {
                    for overlap in OVERLAPS.into_iter().filter(|&o| o != ROverlap::Error) {
                        policies.push(Some(RPolicy { gap, overlap }));
                    }
                }
                for p in policies {
                    let next = |t| c.next_zoned(&zone, p, t, 20 * DAY).unwrap().unwrap();
                    let previous = |t| match c.previous_zoned(&zone, p, t, 20 * DAY) {
                        At(x) => x,
                        other => panic!("{name} {e} {p:?} {t}: {other:?}"),
                    };
                    for i in -12..12 {
                        let t = change + i * 1800;
                        let note = format!("{name} {d:?} `{e}` {p:?} {t}");
                        let is = c.zoned_instants(&zone, p, t, t + 1).unwrap() == [t];
                        let (before, after) = (previous(t), next(t));
                        assert!(before < t && t < after, "{note}");
                        assert_eq!(next(before), if is { t } else { after }, "{note}");
                        assert_eq!(previous(after), if is { t } else { before }, "{note}");
                        let page = c.zoned_instants(&zone, p, t - 20 * DAY, t).unwrap();
                        assert_eq!(page.last(), Some(&before), "{note}");
                    }
                }
            }
        }
    }
}
