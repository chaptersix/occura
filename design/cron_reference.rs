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
fn alnum_runs(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = None;
    for (i, c) in s.char_indices() {
        if c.is_ascii_alphanumeric() {
            if start.is_none() {
                start = Some(i);
            }
        } else if let Some(st) = start.take() {
            out.push(&s[st..i]);
        }
    }
    if let Some(st) = start {
        out.push(&s[st..]);
    }
    out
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

/// A run such as `L`, `W`, `LW`, `15W`, `6L` or `FRIL`: syntax that belongs
/// to the day fields' special forms.
fn special_run(run: &str) -> bool {
    let up = run.to_ascii_uppercase();
    if up == "L" || up == "W" || up == "LW" {
        return true;
    }
    if let Some(p) = up.strip_suffix('L').or_else(|| up.strip_suffix('W')) {
        return all_digits(p) || DAYS.contains(&p);
    }
    false
}

fn q_field(text: &str, kind: K, eb: bool, diag: &mut Diag) -> QRes {
    let day_kind = matches!(kind, K::Dom | K::Dow);
    if text == "?" {
        if day_kind {
            return QRes::Question;
        }
        diag.inv();
        return QRes::Set(Set::new());
    }
    if kind == K::Dom {
        if let Some(r) = dom_special(text, eb, diag) {
            return r;
        }
    }
    if kind == K::Dow {
        if let Some(r) = dow_special(text, eb, diag) {
            return r;
        }
    }
    let f = kind.fld();
    let mut set = Set::new();
    for item in text.split(',') {
        if item.is_empty() || item.contains('?') {
            diag.inv();
            continue;
        }
        if item.contains('#') || alnum_runs(item).iter().any(|r| special_run(r)) {
            diag.uns();
            // Other tokens are still validated, except after a `#`.
            if !item.contains('#') {
                for run in alnum_runs(item) {
                    if special_run(run) {
                        continue;
                    }
                    if all_digits(run) {
                        let v = dec(run);
                        if v < u64::from(f.min) || v > u64::from(f.max) {
                            if kind == K::Year && !eb {
                                diag.uns();
                            } else {
                                diag.inv();
                            }
                        }
                    } else if run.len() == 3 && f.name(run).is_some() {
                    } else if run.len() >= 4
                        && run.bytes().all(|b| b.is_ascii_alphabetic())
                        && f.name(&run[..3]).is_some()
                    {
                        diag.uns();
                    } else {
                        diag.inv();
                    }
                }
            } else {
                for run in alnum_runs(item) {
                    if kind != K::Year && all_digits(run) {
                        let v = dec(run);
                        if v < u64::from(f.min) || v > u64::from(f.max) {
                            diag.inv();
                        }
                    }
                }
            }
            continue;
        }
        q_item(item, kind, &f, eb, diag, &mut set);
    }
    QRes::Set(set)
}

enum Atom {
    Val(u64),
    Bad,
}

fn q_item(item: &str, kind: K, f: &Fld, eb: bool, diag: &mut Diag, out: &mut Set) {
    let year = kind == K::Year;
    let mut flagged = false;
    let halves: Vec<&str> = item.split('/').collect();
    if halves.len() > 2 {
        diag.inv();
        return;
    }
    let range = halves[0];
    let star = range == "*";
    let atoms: Vec<&str> = if star {
        vec![]
    } else {
        range.split('-').collect()
    };
    if !star && (atoms.len() > 2 || atoms.iter().any(|a| a.is_empty() || a.contains('*'))) {
        diag.inv();
        return;
    }
    // Atoms.
    let mut vals: Vec<u64> = Vec::new();
    for a in &atoms {
        let r = if all_digits(a) {
            Atom::Val(dec(a))
        } else if !a.bytes().all(|b| b.is_ascii_alphabetic()) {
            Atom::Bad
        } else if a.len() == 3 && f.name(a).is_some() {
            if eb && **a != a.to_ascii_uppercase() {
                diag.uns();
                flagged = true;
                continue;
            }
            Atom::Val(u64::from(f.name(a).unwrap()))
        } else if a.len() >= 4 && f.name(&a[..3]).is_some() {
            diag.uns();
            flagged = true;
            continue;
        } else {
            Atom::Bad
        };
        match r {
            Atom::Val(v) => vals.push(v),
            Atom::Bad => {
                diag.inv();
                flagged = true;
            }
        }
    }
    // Step token.
    let step: Option<u64> = if halves.len() == 2 {
        if all_digits(halves[1]) {
            Some(dec(halves[1]))
        } else {
            diag.inv();
            flagged = true;
            None
        }
    } else {
        None
    };
    // Range checks.
    for &v in &vals {
        if v < u64::from(f.min) || v > u64::from(f.max) {
            if year && !eb {
                diag.uns();
            } else {
                diag.inv();
            }
            flagged = true;
        }
    }
    if flagged {
        return;
    }
    if !eb && !star {
        let named = atoms.iter().filter(|a| f.name(a).is_some()).count();
        if named > 0 && named != atoms.len() {
            diag.inv();
            return;
        }
        if named > 0 && step.is_some() {
            diag.uns();
        }
    }
    if eb && kind == K::Dow && step.is_some() {
        diag.inv();
        return;
    }
    let (min, max) = (f.min, f.max);
    let step_bad_eb = |n: u64| n == 0 || n > u64::from(kind.step_max());
    if star {
        match step {
            None => out.extend(min..=max),
            Some(n) => {
                if eb {
                    if step_bad_eb(n) {
                        diag.uns();
                        return;
                    }
                } else if year && n == 0 {
                    diag.uns();
                    return;
                } else if !year && n > u64::from(kind.step_max()) {
                    diag.inv();
                    return;
                }
                if n == 0 {
                    out.extend(min..=max);
                } else {
                    out.extend(stepped(min, max, n.min(1 << 20) as u32));
                }
            }
        }
        return;
    }
    if vals.len() == 1 {
        let a = vals[0] as u32;
        match step {
            None => {
                out.insert(a);
            }
            Some(n) => {
                if eb {
                    if step_bad_eb(n) {
                        diag.uns();
                        return;
                    }
                } else if year && n == 0 {
                    diag.uns();
                    return;
                } else if !year && n > u64::from(kind.step_max()) {
                    diag.inv();
                    return;
                }
                if n == 0 {
                    out.insert(a);
                } else {
                    out.extend(stepped(a, max, n.min(1 << 20) as u32));
                }
            }
        }
        return;
    }
    let (a, b) = (vals[0] as u32, vals[1] as u32);
    if eb {
        if let Some(n) = step {
            if step_bad_eb(n) {
                diag.uns();
                return;
            }
        }
    }
    if a <= b {
        match step {
            None => out.extend(a..=b),
            Some(0) => diag.uns(),
            Some(n) => out.extend(stepped(a, b, n.min(1 << 20) as u32)),
        }
        return;
    }
    // a > b: wrap.
    if year {
        if eb {
            diag.uns();
        } else {
            diag.inv();
        }
        return;
    }
    if eb && (kind != K::Hour || step.is_some()) {
        diag.uns();
        return;
    }
    if step.is_some() {
        diag.uns();
        return;
    }
    let m = kind.modulus();
    let one_based = f.min == 1;
    for v in a..=b + m {
        let mut x = v % m;
        if x == 0 && one_based {
            x = m;
        }
        out.insert(x);
    }
}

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

fn dow_special(text: &str, eb: bool, diag: &mut Diag) -> Option<QRes> {
    let f = K::Dow.fld();
    let none = || Some(QRes::Set(Set::new()));
    // n as digits or a three-letter name. EventBridge wants uppercase names.
    // Anything else is not a special form and falls through to the generic
    // item parser, which classifies it as an unsupported use of `L` or `#`.
    enum W {
        Day(u32),
        Flagged,
        NotSpecial,
    }
    let weekday_of = |tok: &str, diag: &mut Diag| -> W {
        if all_digits(tok) {
            let v = dec(tok);
            if (1..=7).contains(&v) {
                W::Day(v as u32 - 1)
            } else {
                diag.inv();
                W::Flagged
            }
        } else if tok.len() == 3 && tok.bytes().all(|b| b.is_ascii_alphabetic()) {
            match f.name(tok) {
                None => {
                    diag.inv();
                    W::Flagged
                }
                Some(_) if eb && tok != tok.to_ascii_uppercase() => {
                    diag.uns();
                    W::Flagged
                }
                Some(v) => W::Day(v - 1),
            }
        } else {
            W::NotSpecial
        }
    };
    if text.eq_ignore_ascii_case("L") {
        return Some(QRes::Dow(DowSpec::Set([6].into())));
    }
    if let Some(p) = text.strip_suffix(['L', 'l']) {
        match weekday_of(p, diag) {
            W::Day(w) => return Some(QRes::Dow(DowSpec::LastOf(w))),
            W::Flagged => return none(),
            W::NotSpecial => {}
        }
    }
    if let Some((n, k)) = text.split_once('#') {
        if all_digits(k) {
            match weekday_of(n, diag) {
                W::Day(w) => {
                    let kv = dec(k);
                    if (1..=5).contains(&kv) {
                        return Some(QRes::Dow(DowSpec::Nth(w, kv as u32)));
                    }
                    diag.inv();
                    return none();
                }
                W::Flagged => {
                    if !(1..=5).contains(&dec(k)) {
                        diag.inv();
                    }
                    return none();
                }
                W::NotSpecial => {}
            }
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
}
