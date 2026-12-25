//! Cron expressions as versioned dialect profiles. See docs/cron.md.
//!
//! An expression denotes a set of local civil labels. Labels become
//! instants through the same zone and policy layer as RRULE local times.
//!
//! ```
//! use occura::recurrence::cron::{Cron, Dialect};
//! use occura::recurrence::{Instant, Next};
//!
//! let cron = Cron::parse(Dialect::Vixie, "30 9 * * mon-fri")?;
//! let after: Instant = "20250103T093000Z".parse()?;
//! let next = cron.compile()?.next(after, 1_000)?;
//! assert_eq!(next, Next::At("20250106T093000Z".parse()?));
//! # Ok::<(), occura::recurrence::Error>(())
//! ```
pub(super) mod fields;
mod parse;
mod value;
pub use value::DayRule;
#[cfg(test)]
mod tests;

use super::calendar::{DAY, END};
use super::length::{Ends, Span};
use super::resolution::{classify, Mapping};
use super::spans::{self, Items, Search, View};
use super::zone::relevant_mapped;
#[cfg(feature = "iana")]
use super::zone::Neighborhood;
use super::{
    Error, Gap, Instant, IntoQueryTime, Length, Limits, LocalDateTime, Next, Overlap, Page, Policy,
    Reason, Spans, Zone, LITERAL_CLOCK, PRE_TRANSITION,
};
use alloc::collections::BTreeSet;
use alloc::string::{String, ToString};
use core::ops::Range;
use fields::Fields;

/// A pinned cron dialect. Each has its own grammar, defaults and rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Dialect {
    /// IEEE Std 1003.1-2017 `crontab`, day rule as written in the standard.
    Posix2017,
    /// Vixie cron 4.1, Debian cron 3.0pl1 and cronie 1.7 where they agree.
    Vixie,
    /// Quartz `CronExpression` 2.3.2 where Quartz main agrees.
    Quartz,
    /// Amazon EventBridge `cron(...)` as documented.
    EventBridge,
    /// Kubernetes `batch/v1` CronJob `schedule` (robfig/cron v3).
    Kubernetes,
    /// The field form of a Temporal `ScheduleSpec.cron_string` (server
    /// v1.33.0). Day of month and day of week are conjoined, where Vixie
    /// takes their union. See docs/temporal.md.
    Temporal,
}

/// A validated cron expression. The source text is kept verbatim.
///
/// Equality and hashing use the dialect and the normalized fields, not the
/// source text.
#[derive(Debug, Clone)]
pub struct Cron {
    source: String,
    dialect: Dialect,
    fields: Fields,
    /// Vixie: the minute or hour field begins with `*`, or `@hourly`.
    wildcard: bool,
    /// Temporal: where the source names a zone and holds its comment.
    zone: Option<Range<usize>>,
    comment: Range<usize>,
}

/// A Temporal cron string: fields, or the `@every` period and phase.
pub(super) enum TemporalCron {
    Fields(Cron),
    Every {
        every: u64,
        phase: u64,
        comment: Range<usize>,
    },
}

impl Cron {
    pub fn parse(dialect: Dialect, text: &str) -> Result<Self, Error> {
        if dialect == Dialect::Temporal {
            return match Self::parse_temporal(text)? {
                TemporalCron::Fields(cron) => Ok(cron),
                TemporalCron::Every { .. } => Err(Error::Unsupported(Reason::CronEvery)),
            };
        }
        let parsed = parse::parse(dialect, text)?;
        Ok(Self {
            source: text.to_string(),
            dialect,
            fields: parsed.fields,
            wildcard: parsed.wildcard,
            zone: None,
            comment: 0..0,
        })
    }
    pub(super) fn parse_temporal(text: &str) -> Result<TemporalCron, Error> {
        Ok(match parse::temporal(text)? {
            parse::Temporal::Fields {
                fields,
                zone,
                comment,
            } => TemporalCron::Fields(Self {
                source: text.to_string(),
                dialect: Dialect::Temporal,
                fields,
                wildcard: false,
                zone,
                comment,
            }),
            parse::Temporal::Every {
                every,
                phase,
                comment,
            } => TemporalCron::Every {
                every,
                phase,
                comment,
            },
        })
    }
    pub(super) fn fields(&self) -> &Fields {
        &self.fields
    }
    pub fn source(&self) -> &str {
        &self.source
    }
    /// The zone that a Temporal `CRON_TZ=` or `TZ=` prefix names. It is
    /// the zone of the whole schedule, and `compile_in` requires it.
    pub fn zone_name(&self) -> Option<&str> {
        self.zone.clone().map(|r| &self.source[r])
    }
    /// The text after `#` in a Temporal cron string, trimmed.
    pub fn comment(&self) -> &str {
        &self.source[self.comment.clone()]
    }
    pub fn dialect(&self) -> Dialect {
        self.dialect
    }
    /// Whether the wall-clock label matches every field.
    pub fn matches_local(&self, label: LocalDateTime) -> bool {
        self.fields.matches(label.0)
    }
    /// The least matching label strictly after `after`, through year 9999.
    pub fn next_local(
        &self,
        after: LocalDateTime,
        mut work: usize,
    ) -> Result<Option<LocalDateTime>, Error> {
        Ok(self
            .fields
            .search(after.0 + 1, END, &mut work)?
            .map(LocalDateTime))
    }
    /// Evaluate labels as UTC instants. The plan keeps its own copy of the
    /// parsed fields, here and in `compile_in`.
    ///
    /// # Errors
    ///
    /// `MissingZone` when a Temporal prefix names a zone.
    pub fn compile(&self) -> Result<CronPlan, Error> {
        if self.zone.is_some() {
            return Err(Error::MissingZone);
        }
        Ok(CronPlan {
            fields: self.fields.clone(),
            zone: None,
            choice: Choice::Fixed(PRE_TRANSITION),
            length: None,
        })
    }
    /// Evaluate labels in a zone. `None` selects the dialect's default
    /// policy. EventBridge has none and requires an explicit policy.
    /// Cron matches labels and has no steps, so `Policy::sub_daily` is
    /// ignored.
    ///
    /// # Errors
    ///
    /// `Invalid` when a Temporal prefix names a zone other than
    /// `zone.name()`.
    pub fn compile_in(&self, zone: Zone, policy: Option<Policy>) -> Result<CronPlan, Error> {
        if self.zone_name().is_some_and(|name| name != zone.name()) {
            return Err(Error::Invalid(Reason::CronZoneConflict));
        }
        let choice = match (policy, self.dialect) {
            (Some(p), _) => Choice::Fixed(p),
            (None, Dialect::Posix2017) => Choice::Fixed(PRE_TRANSITION),
            (None, Dialect::Vixie) => Choice::Vixie {
                wildcard: self.wildcard,
            },
            (None, Dialect::Quartz) => Choice::Fixed(Policy {
                gap: Gap::Skip,
                overlap: Overlap::Later,
                ..PRE_TRANSITION
            }),
            (None, Dialect::Kubernetes | Dialect::Temporal) => Choice::Fixed(LITERAL_CLOCK),
            (None, Dialect::EventBridge) => return Err(Error::Unsupported(Reason::CronPolicy)),
        };
        Ok(CronPlan {
            fields: self.fields.clone(),
            zone: Some(zone),
            choice,
            length: None,
        })
    }
}

/// How a label in a gap or overlap resolves.
#[derive(Debug, Clone, Copy)]
enum Choice {
    Fixed(Policy),
    /// The Vixie daemon rule, which depends on the job and the change.
    Vixie {
        wildcard: bool,
    },
}

const THREE_HOURS: i64 = 3 * 3600;
/// Labels whose instants, and those of the labels within four days of them, are
/// all in years 1 through 9999.
const ERA: Range<i64> = 6 * DAY..END - 6 * DAY;
const FIXED_TIME: Policy = Policy {
    gap: Gap::Transition,
    overlap: Overlap::Earlier,
    ..PRE_TRANSITION
};

/// Immutable query state for one expression, zone and policy. It owns its
/// data and can outlive the expression.
#[derive(Debug, Clone)]
pub struct CronPlan {
    fields: Fields,
    zone: Option<Zone>,
    choice: Choice,
    length: Option<Span>,
}

impl CronPlan {
    fn ends(&self) -> Ends<'_> {
        Ends {
            zone: self.zone.as_ref(),
            policy: match self.choice {
                Choice::Fixed(policy) => policy,
                // The job decides about a start. It says nothing about ends.
                Choice::Vixie { .. } => PRE_TRANSITION,
            },
            date: false,
            periods: None,
        }
    }
    fn labels(&self) -> Labels<'_> {
        Labels {
            fields: &self.fields,
            zone: self.zone.as_ref(),
            choice: self.choice,
            bound: END,
        }
    }
    /// The least occurrence strictly after `after`.
    pub fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        Ok(self
            .first_in_window(Instant(after.0 + 1)..Instant(END), work)?
            .map_or(Next::Exhausted, Next::At))
    }
    /// The greatest occurrence strictly before `before`. Here
    /// `Next::Exhausted` means that nothing occurs earlier, from year 1 on.
    /// The result is never `Next::KnownEmpty`.
    ///
    /// ```
    /// use occura::recurrence::cron::{Cron, Dialect};
    /// use occura::recurrence::{Instant, Next};
    ///
    /// let plan = Cron::parse(Dialect::Vixie, "30 9 * * mon-fri")?.compile()?;
    /// let monday: Instant = "20250106T093000Z".parse()?;
    /// assert_eq!(plan.previous(monday, 1_000)?, Next::At("20250103T093000Z".parse()?));
    /// # Ok::<(), occura::recurrence::Error>(())
    /// ```
    ///
    /// # Errors
    ///
    /// `BudgetExceeded` when `work` is insufficient. A label that the policy
    /// rejects fails the query only if it could change the answer. See
    /// docs/cron.md, "Previous occurrence".
    pub fn previous(&self, before: Instant, work: usize) -> Result<Next, Error> {
        Ok(self
            .labels()
            .last_before(before, work)?
            .map_or(Next::Exhausted, Next::At))
    }
    pub(super) fn first_in_window(
        &self,
        window: Range<Instant>,
        work: usize,
    ) -> Result<Option<Instant>, Error> {
        self.labels().first_in_window(window, work)
    }
    pub fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        self.labels().matches(t, work)
    }
    /// Occurrences in the half-open window, at most `limits.items`.
    pub fn between(&self, window: Range<Instant>, limits: Limits) -> Result<Page, Error> {
        self.labels().between(window, limits)
    }
    /// Continue a page strictly after its last item.
    pub fn resume(
        &self,
        window: Range<Instant>,
        last: Instant,
        limits: Limits,
    ) -> Result<Page, Error> {
        if !window.contains(&last) {
            return Err(Error::Invalid(Reason::Cursor));
        }
        self.between(Instant(last.0 + 1)..window.end, limits)
    }
    /// This plan with a length for its occurrences. It changes no start. Read
    /// the end of an occurrence with [`CronPlan::end_of`].
    ///
    /// # Errors
    ///
    /// `Invalid` if the plan has a length already or if the length is zero.
    /// `OutOfRange` for a length of more than 315,537,897,599 seconds, with
    /// 86,400 for each day.
    pub fn lasting(mut self, length: Length) -> Result<Self, Error> {
        self.length = Some(length.attach(self.length, false)?);
        Ok(self)
    }
    /// The end of the occurrence that starts at `start`, or `None` if none
    /// does. It is exclusive, and equals `start` for an occurrence of length
    /// zero. That is every occurrence of a plan without a length.
    ///
    /// # Errors
    ///
    /// Those of [`CronPlan::matches`]. `OutOfRange` if the end is after year
    /// 9999. A local time that the policy rejects never fails as an end: it
    /// is read as RFC 5545 section 3.3.5 says. The end costs one unit of
    /// `work` more than the search for the start.
    pub fn end_of(&self, start: Instant, work: usize) -> Result<Option<Instant>, Error> {
        self.ends()
            .query(self.length, start, work, |work| self.matches(start, work))
    }
    /// The first page of the occurrences that overlap a window, `start` up to
    /// but not including `end`: every one that starts in it, whatever its
    /// length, and every one in progress at `start`. An empty window overlaps
    /// nothing. Without a length every
    /// occurrence has length zero.
    ///
    /// # Errors
    ///
    /// `Invalid` for a window that ends before it starts or a page of zero
    /// items, `InputLimit` for one of more than 65,536. `OutOfRange` if an item
    /// ends after year 9999. A local time that the policy rejects fails the
    /// query from the earliest start that could overlap the window up to the
    /// last one that the page needs. Each end costs one unit of `work`
    /// more than its start.
    pub fn overlapping<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        limits: Limits,
    ) -> Result<Spans, Error> {
        spans::page(self, spans::bounds(window)?, None, limits)
    }
    /// Continue strictly after `last`, the pair from [`Spans::more`], with the
    /// same window. The pair can lie before the window, where an occurrence in
    /// progress can start. It is `Invalid` at or after the end of the window, or
    /// if its two values differ.
    pub fn resume_overlapping<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        last: (Instant, Instant),
        limits: Limits,
    ) -> Result<Spans, Error> {
        spans::page(self, spans::bounds(window)?, Some(last), limits)
    }
}

impl spans::Overlap for CronPlan {
    fn search(&self, view: View, want: usize, mut work: usize) -> Result<Items, Error> {
        let ends = self.ends();
        let mut search = Search::new(view, want, ends, self.length);
        let window = search.least..search.stop();
        let mut found = Found::Spans(&mut search, Some(ends));
        self.labels()
            .collect(window.start, window.end, &mut found, &mut work)?;
        Ok(search.items)
    }
}

/// The occurrences of the labels that some fields select. Plans of other
/// formats search their own fields through this view without copying them.
#[derive(Clone, Copy)]
pub(super) struct Labels<'a> {
    fields: &'a Fields,
    zone: Option<&'a Zone>,
    choice: Choice,
    /// No label at or above this one matches. `END` for cron.
    bound: i64,
}

impl<'a> Labels<'a> {
    /// The labels below `bound`, resolved by one policy.
    pub(super) fn new(
        fields: &'a Fields,
        zone: Option<&'a Zone>,
        policy: Policy,
        bound: i64,
    ) -> Self {
        Self {
            fields,
            zone,
            choice: Choice::Fixed(policy),
            bound,
        }
    }
}

impl Labels<'_> {
    pub(super) fn first_in_window(
        &self,
        window: Range<Instant>,
        work: usize,
    ) -> Result<Option<Instant>, Error> {
        let mut found = Found::Point(None);
        self.collect(window.start.0, window.end.0, &mut found, &mut { work })?;
        Ok(found.least().map(Instant))
    }
    pub(super) fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        let mut found = Found::Point(None);
        self.collect(t.0, t.0 + 1, &mut found, &mut { work })?;
        Ok(found.least().is_some())
    }
    pub(super) fn between(&self, window: Range<Instant>, l: Limits) -> Result<Page, Error> {
        let (lo, hi) = (window.start.0, window.end.0);
        if lo > hi || l.items == 0 {
            return Err(Error::Invalid(Reason::RangeOrPageSize));
        }
        if l.items > 65536 {
            return Err(Error::InputLimit);
        }
        let mut found = Found::Page(BTreeSet::new(), l.items + 1);
        self.collect(lo, hi, &mut found, &mut { l.work })?;
        let Found::Page(mut ts, _) = found else {
            unreachable!()
        };
        let more = if ts.len() > l.items {
            ts.pop_last();
            ts.last().copied().map(Instant)
        } else {
            None
        };
        Ok(Page {
            items: ts.into_iter().map(Instant).collect(),
            more,
        })
    }

    /// Report to `search` its first starts in a window, as many as are
    /// missing, and the rejected labels up to the last of them. All before the
    /// instant returned are then known.
    pub(super) fn report(
        &self,
        window: &Range<Instant>,
        search: &mut Search,
        mut work: usize,
    ) -> Result<i64, Error> {
        let (lo, hi) = (window.start.0, window.end.0);
        let mut found = Found::Spans(search, None);
        self.collect(lo, hi, &mut found, &mut work)?;
        Ok(found.upper(hi))
    }

    /// The policy for one label, and whether a repeated-time error means
    /// that the profile leaves the label undefined.
    fn policy(&self, mapping: Mapping) -> (Policy, bool) {
        let wildcard = match self.choice {
            Choice::Fixed(p) => return (p, false),
            Choice::Vixie { wildcard } => wildcard,
        };
        match mapping {
            Mapping::Unique(_) => (LITERAL_CLOCK, false),
            Mapping::Gap {
                backward, forward, ..
            } => {
                let reset = forward - backward > THREE_HOURS;
                if wildcard || reset {
                    (LITERAL_CLOCK, false)
                } else {
                    (FIXED_TIME, false)
                }
            }
            Mapping::Overlap { earlier, later } => {
                let width = later - earlier;
                if width == THREE_HOURS {
                    let undefined = Policy {
                        gap: Gap::Skip,
                        overlap: Overlap::Error,
                        ..PRE_TRANSITION
                    };
                    (undefined, true)
                } else if wildcard || width > THREE_HOURS {
                    (LITERAL_CLOCK, false)
                } else {
                    (FIXED_TIME, false)
                }
            }
        }
    }

    /// The zone's classification of a label. Near the cursor `lo`, an IANA
    /// zone with a constant offset or one isolated change is classified by
    /// arithmetic on the offsets `Zone::neighborhood` reports.
    fn mapping(&self, near: &Near, label: i64) -> Result<Mapping, Error> {
        let Some(zone) = self.zone else {
            return Ok(Mapping::Unique(label));
        };
        #[cfg(feature = "iana")]
        if let Some((lo, n)) = near.as_ref().filter(|(lo, _)| label > lo - 2 * DAY) {
            // The neighborhood covers labels in (lo - 2d, lo + 3d), and in
            // (lo - 2d, lo + 4d) for one change. `collect` searches from
            // `lo - DAY`, `last_before` can go below `lo - 2d`.
            match n {
                Neighborhood::Stable(offset) if label < lo + 3 * DAY => {
                    return Ok(Mapping::Unique(label - offset));
                }
                Neighborhood::Change(s) if label < lo + 4 * DAY => {
                    let (old, new) = (s.before as i32, s.after as i32);
                    return classify(label, s.at, old, new).map_err(|_| Error::OutOfRange);
                }
                _ => {}
            }
        }
        let _ = near;
        zone.mapping(label)
    }

    /// What `Zone::neighborhood` reports around `lo`.
    #[cfg(feature = "iana")]
    fn near(&self, lo: i64) -> Near {
        self.zone.and_then(|z| z.neighborhood(lo)).map(|n| (lo, n))
    }
    #[cfg(not(feature = "iana"))]
    fn near(&self, _: i64) -> Near {
        None
    }

    /// The least projection of a label in the gap of a change that the
    /// neighborhood does not know. It knows every offset up to a day past
    /// `covered`.
    #[cfg(feature = "iana")]
    fn first_gap_after(&self, covered: i64) -> i64 {
        self.zone
            .map_or(i64::MAX, |z| z.first_gap_after(covered + DAY))
    }
    #[cfg(not(feature = "iana"))]
    fn first_gap_after(&self, _: i64) -> i64 {
        i64::MAX
    }

    /// The instants of a label, or none if its projections miss `needed`.
    fn resolve(
        &self,
        near: &Near,
        label: i64,
        needed: Range<i64>,
    ) -> Result<[Option<i64>; 2], Error> {
        self.instants(self.mapping(near, label)?, needed)
    }
    fn instants(&self, mapping: Mapping, needed: Range<i64>) -> Result<[Option<i64>; 2], Error> {
        let (policy, undefined) = self.policy(mapping);
        match relevant_mapped(mapping, policy, needed) {
            Err(Error::RepeatedTime) if undefined => {
                Err(Error::Unsupported(Reason::CronBackwardChange))
            }
            candidate => candidate.map(|c| c.hits),
        }
    }

    /// The least label in `labels` that `window` needs and one more than the
    /// greatest, or `i64::MAX` and 0. A label is needed if the policy gives it an
    /// instant in the window, or rejects it and the window is between its two
    /// projections or holds one. `None` if an offset is not known.
    fn needed(&self, labels: Range<i64>, window: &Range<i64>) -> Option<(i64, i64)> {
        let zone = self.zone?;
        let mut hull = (i64::MAX, 0);
        // The labels from `start` to `end` that show `window` with an offset from
        // `least` to `greatest`.
        let mut show = |start: i64, end: i64, (least, greatest): (i64, i64)| {
            let start = start.max(window.start + least);
            let end = end.min(labels.end).min(window.end + greatest);
            if start < end {
                hull = (hull.0.min(start), hull.1.max(end));
            }
        };
        // A label is less than a day from its projections, so changes further
        // away say nothing about these labels. See `last_before` for the
        // distance between changes.
        let mut t = labels.start - DAY;
        let mut offset = zone.reading(t).ok()? - t;
        let mut start = labels.start;
        while let Some((at, before, after)) = zone
            .change_after(t)
            .filter(|&(at, _, _)| at <= labels.end + DAY)
        {
            let (min, max) = (before.min(after), before.max(after));
            show(start, at + min, (before, before));
            // Now the labels in the gap or overlap. They share a policy.
            start = start.max(at + min);
            let mapping = classify(at + min, at, before as i32, after as i32).ok()?;
            let policy = self.policy(mapping).0;
            let offsets = match (mapping, policy.gap, policy.overlap) {
                (Mapping::Unique(_), ..)
                | (Mapping::Gap { .. }, Gap::Skip, _)
                | (Mapping::Overlap { .. }, _, Overlap::Skip) => None,
                (Mapping::Gap { .. }, Gap::ShiftForward, _)
                | (Mapping::Overlap { .. }, _, Overlap::Earlier) => Some((before, before)),
                (Mapping::Gap { .. }, Gap::ShiftBackward, _)
                | (Mapping::Overlap { .. }, _, Overlap::Later) => Some((after, after)),
                (Mapping::Gap { .. }, Gap::Transition, _) => {
                    window.contains(&at).then_some((-2 * DAY, 2 * DAY))
                }
                (Mapping::Overlap { .. }, _, Overlap::Both) => {
                    show(start, at + max, (before, before));
                    Some((after, after))
                }
                (Mapping::Gap { .. }, Gap::Error, _)
                | (Mapping::Overlap { .. }, _, Overlap::Error) => Some((min, max)),
            };
            if let Some(offsets) = offsets {
                show(start, at + max, offsets);
            }
            start = start.max(at + max);
            (t, offset) = (at, after);
        }
        show(start, labels.end, (offset, offset));
        Some(hull)
    }
    /// Pass over labels that `window` does not need, from `label` up. The result is
    /// the least one that it needs, `i64::MAX` if there is none, or a label before
    /// which there is none. Backward it is one more than the greatest one below
    /// `label`, 0, or a label from which on there is none.
    fn skip(&self, label: i64, window: &Range<i64>, back: bool) -> i64 {
        // A label is less than a day from its projections.
        let (all, some) = if back {
            (window.start - DAY..label, label - 4 * DAY..label)
        } else {
            (label..window.end + DAY, label..label + 4 * DAY)
        };
        let labels = all.start.max(some.start)..all.end.min(some.end);
        let (none, stop) = if back {
            (0, labels.start)
        } else {
            (i64::MAX, labels.end)
        };
        if labels.is_empty() {
            return none;
        }
        // Nearer to the ends of the era an instant can be outside it.
        if !ERA.contains(&label) {
            return label;
        }
        let whole = labels == all;
        match self.needed(labels, window) {
            None => label,
            Some((least, end)) => {
                let found = if back { end } else { least };
                if found == none && !whole {
                    stop
                } else {
                    found
                }
            }
        }
    }

    /// The greatest occurrence before `before`, from descending labels. Each
    /// projection of a label lies in `[label - max, label - min]`, so labels
    /// from `t + max` on have none before `t`, and labels up to `best + min`
    /// have none after `best`.
    ///
    /// The first rejected label with e < t and l > best fails the query,
    /// where e and l are its least and greatest projections and `best` is
    /// the greatest hit of the labels above it. That is the profile's rule,
    /// which compares l with the final r: r is at least `best`, so a label
    /// that passes here passes there, and no label below a rejected label L
    /// has an instant at or after l, so one that fails here fails there.
    ///
    /// A label with an instant outside the era is rejected in the same way. It
    /// is in a gap or overlap too, since a unique instant has e = l.
    ///
    /// Proof of the last step. L is in the gap or overlap of a change at T
    /// from offset a to b, so T + min(a, b) <= L < T + max(a, b) and
    /// l = L - min(a, b) >= T. Offsets are within a day of UTC and changes
    /// are at least two days apart. `Zone::new` enforces that for tables, and
    /// a test checks it for the bundled zones. Let M < L be a label with an
    /// instant x.
    /// * M reads the offset a or b at x, or is in the gap at T. Then x is at
    ///   most M - min(a, b) < l, or x is T. In the second case M is at least
    ///   T + min(a, b), so L is above that and l > T.
    /// * M reads the offset of an earlier segment. Then x < T <= l.
    /// * M reads the offset of a later segment, or is in the gap of a later
    ///   change. Its least label exceeds T + 2d - 1d, but L < T + 1d.
    /// * M is in the gap of an earlier change at S <= T - 2d, from offset c
    ///   to d. Then x is at most M - c < S + d - c < S + 2d <= T <= l.
    fn last_before(&self, before: Instant, mut work: usize) -> Result<Option<Instant>, Error> {
        let t = before.0;
        if t == 0 {
            // Nothing can change the answer, so no label fails.
            return Ok(None);
        }
        let (min, max) = self.zone.map_or((0, 0), |z| (z.min, z.max));
        // The neighborhood of `t - 2d` covers labels in (t - 4d, t + 1d).
        // Labels from `t + 1d` on have every projection after `t`, so its
        // offsets bound the labels to start from. Labels up to `t - 4d` have
        // every projection before `t - 3d`, so its offsets also bound the
        // labels to stop at once `best` is no earlier than that.
        let near = self.near(t - 2 * DAY);
        let (local_min, local_max, _) = local_bounds(&near, (min, max));
        // One below the first instant until there is a hit, so that l > best
        // reads l >= 0001-01-01T00:00:00Z.
        let mut best = -1;
        let mut below = t.saturating_add(local_max).min(self.bound);
        loop {
            let least = if best >= t - 3 * DAY { local_min } else { min };
            let floor = (best + 1 + least).max(0);
            if below <= floor {
                break;
            }
            let Some(label) = self.fields.search_back(floor, below, &mut work)? else {
                break;
            };
            let (window, last) = (best + 1..t, best);
            for hit in self
                .resolve(&near, label, window.clone())?
                .into_iter()
                .flatten()
            {
                if hit < t {
                    best = best.max(hit);
                }
            }
            below = label;
            if best == last {
                below = self.skip(below, &window, true);
            }
        }
        Ok((best >= 0).then_some(Instant(best)))
    }

    /// The least `cap` occurrences in `[lo, hi)`. A label's instants lie in
    /// `[label - max, label - min]`, so labels from `lo + min` are searched
    /// until their instants cannot precede the retained items.
    fn collect(
        &self,
        lo: i64,
        hi: i64,
        out: &mut Found<'_>,
        work: &mut usize,
    ) -> Result<(), Error> {
        if lo >= hi {
            return Ok(());
        }
        let (min, max) = self.zone.map_or((0, 0), |z| (z.min, z.max));
        let near = self.near(lo);
        // Offset bounds for labels below `covered`, whose mappings use the
        // neighborhood's offsets. A skipped label has every instant below
        // `lo`, or at or above the bound, so it can neither answer nor fail.
        let (local_min, local_max, covered) = local_bounds(&near, (min, max));
        let mut from = lo.saturating_add(local_min).max(0);
        // The least projection of a label in the gap of a later change. That
        // is after `covered - DAY`, since a gap is less than two days wide, so
        // most searches end without asking for it.
        let mut later_gap = None;
        // Whether `from` is a label that a search has found and paid for.
        let mut paid = false;
        // The `upper` of the last skip, and the least label from there on that
        // matters for it.
        let mut idle = (-1, 0);
        loop {
            let upper = out.upper(hi);
            let near_limit = upper.saturating_add(local_max);
            // Labels in that gap follow every label below `covered`, but the
            // new offset can take them to instants before `upper`.
            let limit = if near_limit < covered
                && (upper <= covered - DAY
                    || upper <= *later_gap.get_or_insert_with(|| self.first_gap_after(covered)))
            {
                near_limit
            } else {
                upper.saturating_add(max)
            }
            .min(self.bound);
            if from >= limit || idle == (upper, i64::MAX) {
                if out.resolved(upper, hi, work)? {
                    continue;
                }
                break;
            }
            if !paid {
                (from, paid) = self.fields.seek(from, limit, work)?;
                if from < limit && !paid {
                    // There is no later label.
                    from = i64::MAX;
                }
                if !paid || from >= limit {
                    continue;
                }
            }
            let mapping = self.mapping(&near, from)?;
            let needed = lo..out.needed(upper, hi);
            let mut useful = false;
            match self.instants(mapping, needed.clone()) {
                Ok(hits) => {
                    for t in hits.into_iter().flatten() {
                        if (lo..hi).contains(&t) {
                            out.insert(t);
                            useful |= t < upper;
                        }
                    }
                }
                Err(error) => {
                    out.reject(mapping, error)?;
                    useful = true;
                }
            }
            paid = false;
            from = match mapping {
                // The other labels of the gap give the same instant.
                Mapping::Gap {
                    backward,
                    transition,
                    ..
                } if self.policy(mapping).0.gap == Gap::Transition => from - backward + transition,
                _ => from + 1,
            };
            // Every second can be a label. So after one that says nothing about
            // this window go to the next one that can, not through up to two
            // days of others.
            if !useful && (idle.0 != upper || from >= idle.1) {
                idle = (upper, self.skip(from, &(lo..upper), false));
                from = if out.ends_at(upper, hi) {
                    idle.1
                } else {
                    self.skip(from, &needed, false)
                };
            }
        }
        Ok(())
    }
}

/// Offset bounds near the cursor and the first label they do not cover.
#[cfg(feature = "iana")]
fn local_bounds(near: &Near, (min, max): (i64, i64)) -> (i64, i64, i64) {
    match near {
        Some((lo, Neighborhood::Stable(offset))) => (*offset, *offset, lo + 3 * DAY),
        Some((lo, Neighborhood::Change(s))) => {
            (s.before.min(s.after), s.before.max(s.after), lo + 4 * DAY)
        }
        None => (min, max, i64::MIN),
    }
}
#[cfg(not(feature = "iana"))]
fn local_bounds(_: &Near, (min, max): (i64, i64)) -> (i64, i64, i64) {
    (min, max, i64::MIN)
}

#[cfg(feature = "iana")]
type Near = Option<(i64, Neighborhood)>;
#[cfg(not(feature = "iana"))]
type Near = Option<core::convert::Infallible>;

/// Retained occurrences: the least one for point queries, which then need
/// no allocation, or the least `cap` for pages.
enum Found<'a> {
    Point(Option<i64>),
    Page(BTreeSet<i64>, usize),
    /// A search for spans. Without [`Ends`] it only collects starts.
    Spans(&'a mut Search, Option<Ends<'a>>),
}

impl Found<'_> {
    fn insert(&mut self, t: i64) {
        match self {
            Self::Point(best) => *best = Some(best.map_or(t, |b| b.min(t))),
            Self::Page(set, cap) => {
                set.insert(t);
                if set.len() > *cap {
                    set.pop_last();
                }
            }
            Self::Spans(search, _) => search.insert(t),
        }
    }
    /// The bound for the instants of a label that can matter. A search for
    /// spans can turn out to need one from `upper` on.
    fn needed(&self, upper: i64, hi: i64) -> i64 {
        match self {
            Self::Spans(..) => hi,
            _ => upper,
        }
    }
    /// Whether this search never looks for an instant from `upper` on. One that
    /// computes ends can turn out to. Without them the caller searches again from
    /// there.
    fn ends_at(&self, upper: i64, hi: i64) -> bool {
        upper == hi || !matches!(self, Self::Spans(_, Some(_)))
    }
    /// Fail with the error of a label, or keep it until it is known to count.
    fn reject(&mut self, mapping: Mapping, error: Error) -> Result<(), Error> {
        match self {
            Self::Spans(search, _) => search.reject(mapping, error),
            _ => return Err(error),
        }
        Ok(())
    }
    /// Told that every instant below `upper` is known. Whether to continue.
    fn resolved(&mut self, upper: i64, hi: i64, work: &mut usize) -> Result<bool, Error> {
        match self {
            Self::Spans(search, Some(ends)) => Ok(search.settle(upper, *ends, work)? && upper < hi),
            _ => Ok(false),
        }
    }
    /// Instants at or above this bound cannot change the answer.
    fn upper(&self, hi: i64) -> i64 {
        match self {
            Self::Point(Some(t)) => hi.min(*t),
            Self::Page(set, cap) if set.len() == *cap => hi.min(*set.last().unwrap()),
            Self::Spans(search, _) => hi.min(search.cutoff()),
            _ => hi,
        }
    }
    fn least(&self) -> Option<i64> {
        match self {
            Self::Point(best) => *best,
            Self::Page(set, _) => set.first().copied(),
            Self::Spans(..) => None,
        }
    }
}

const _: () = assert!(THREE_HOURS < DAY);
