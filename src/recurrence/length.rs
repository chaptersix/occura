//! Lengths, and the end of an occurrence from its start. See "Event ends and
//! durations" in docs/rfc5545.md.
use super::{
    calendar::{DAY, END},
    query::{effort, instants, utc},
    resolution::Mapping,
    zone::{apply, hits},
    Basis, Error, Gap, Instant, Overlap, Policy, Reason, Zone,
};
use alloc::{collections::BinaryHeap, vec::Vec};
use core::str::FromStr;

/// How long each occurrence of a plan lasts: a number of days on the calendar
/// of the plan's zone, then a number of elapsed seconds.
///
/// A day is nominal. It ends at the same clock reading on the next date, which
/// is 23 or 25 hours later across many daylight saving changes. 86,400 seconds
/// are elapsed time, so `Length::nominal(1, 0)` and `Length::exact(86_400)`
/// differ. A week is seven days.
///
/// Attach one to a compiled plan with [`Plan::lasting`](super::Plan::lasting),
/// which also checks it. This type holds any two numbers.
///
/// Parsing reads the value of a DURATION property (RFC 5545 section 3.3.6),
/// such as `P1DT2H`. A negative one is `Error::Invalid`. Zero can be written in a
/// fragment, but not attached. `P1DT` is read as `P1D`,
/// although the grammar wants a time after the `T`.
///
/// ```
/// use occura::recurrence::Length;
///
/// assert_eq!("P1W".parse(), Ok(Length::nominal(7, 0)));
/// assert_eq!("P1DT2H".parse(), Ok(Length::nominal(1, 7200)));
/// assert_eq!("PT24H".parse(), Ok(Length::exact(86_400)));
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub struct Length {
    days: u64,
    seconds: u64,
}

impl Length {
    /// Elapsed seconds.
    pub const fn exact(seconds: u64) -> Self {
        Self::nominal(0, seconds)
    }
    /// Days, which move the date and keep the clock reading, followed by
    /// elapsed seconds.
    pub const fn nominal(days: u64, seconds: u64) -> Self {
        Self { days, seconds }
    }
    /// The number of days. Not the days in [`seconds`](Self::seconds).
    pub const fn days(&self) -> u64 {
        self.days
    }
    /// The number of elapsed seconds after the days.
    pub const fn seconds(&self) -> u64 {
        self.seconds
    }

    /// The span of this length, if it is no longer than the distance from the
    /// first to the last supported instant.
    pub(super) fn span(self) -> Result<Span, Error> {
        self.days
            .checked_mul(DAY as u64)
            .and_then(|days| days.checked_add(self.seconds))
            .filter(|&total| total < END as u64)
            // Neither part exceeds the total.
            .map(|_| Span {
                days: self.days as i64,
                seconds: self.seconds as i64,
            })
            .ok_or(Error::OutOfRange)
    }
    /// The span of a DURATION. `timed` tells whether it has a time part, and `date`
    /// whether it is that of a DATE, which lasts one day if it is zero.
    pub(super) fn written(self, timed: bool, date: bool) -> Result<Span, Error> {
        if self == Self::exact(0) {
            return Ok(Span::default_for(date));
        }
        if date && timed {
            return Err(Error::Invalid(Reason::DateLength));
        }
        self.span()
    }
    /// The span of a length that a caller attaches. `current` is the one that
    /// the plan has, and `date` whether the plan is of a DATE schedule.
    pub(super) fn attach(self, current: Option<Span>, date: bool) -> Result<Span, Error> {
        if current.is_some() {
            return Err(Error::Invalid(Reason::ExistingLength));
        }
        if date && self.seconds != 0 {
            return Err(Error::Invalid(Reason::DateLength));
        }
        if self == Self::exact(0) {
            return Err(Error::Invalid(Reason::ZeroLength));
        }
        self.span()
    }
}

/// A DURATION value. The flag tells whether it has a time part, also one of
/// zero, which a DATE schedule refuses beside days.
pub(super) fn parse(text: &str) -> Result<(Length, bool), Error> {
    let bytes = text.as_bytes();
    let (negative, bytes) = match bytes {
        [b'-', rest @ ..] => (true, rest),
        [b'+', rest @ ..] => (false, rest),
        _ => (false, bytes),
    };
    let (length, timed) = value(bytes).ok_or(Error::Invalid(Reason::DurationSyntax))?;
    if negative {
        return Err(Error::Invalid(Reason::NegativeDuration));
    }
    Ok((length, timed))
}
/// That of a period, which has to have a length.
pub(super) fn parse_period(text: &str) -> Result<Length, Error> {
    let (length, _) = parse(text)?;
    if length == Length::exact(0) {
        return Err(Error::Invalid(Reason::ZeroLength));
    }
    Ok(length)
}

/// `dur-value` without its sign. Numbers have no bound in the grammar, so they
/// saturate. That is far beyond the limit, and [`Length::span`] refuses it.
fn value(bytes: &[u8]) -> Option<(Length, bool)> {
    let mut rest = letter(bytes, b'P')?;
    let mut days = 0;
    if let Some((n, tail)) = quantity(rest, b'W') {
        return tail
            .is_empty()
            .then_some((Length::nominal(n.saturating_mul(7), 0), false));
    }
    if let Some((n, tail)) = quantity(rest, b'D') {
        days = n;
        if tail.is_empty() {
            return Some((Length::nominal(days, 0), false));
        }
        rest = tail;
    }
    let dated = rest.len() + 1 < bytes.len();
    rest = letter(rest, b'T')?;
    if dated && rest.is_empty() {
        return Some((Length::nominal(days, 0), false));
    }
    // A unit is followed by the end or by the next smaller one.
    let mut seconds = 0u64;
    let mut started = false;
    for (unit, size) in [(b'H', 3600), (b'M', 60), (b'S', 1)] {
        match quantity(rest, unit) {
            Some((n, tail)) => {
                seconds = seconds.saturating_add(n.saturating_mul(size));
                started = true;
                rest = tail;
            }
            None if started => break,
            None => (),
        }
    }
    (started && rest.is_empty()).then_some((Length::nominal(days, seconds), true))
}
fn letter(bytes: &[u8], upper: u8) -> Option<&[u8]> {
    let (first, rest) = bytes.split_first()?;
    first.eq_ignore_ascii_case(&upper).then_some(rest)
}
/// One or more digits and the letter of a unit.
fn quantity(bytes: &[u8], unit: u8) -> Option<(u64, &[u8])> {
    let digits = bytes.iter().take_while(|b| b.is_ascii_digit()).count();
    let (number, rest) = bytes.split_at(digits);
    let rest = letter(rest, unit)?;
    let number = number.iter().fold(0u64, |n, b| {
        n.saturating_mul(10).saturating_add(u64::from(b - b'0'))
    });
    (digits > 0).then_some((number, rest))
}

impl FromStr for Length {
    type Err = Error;
    fn from_str(text: &str) -> Result<Self, Error> {
        parse(text).map(|(length, _)| length)
    }
}

/// DTEND or DURATION of a fragment, or the length of a plan.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct EventEnd {
    pub end: End,
    /// That of a DTEND, if it is not the basis of DTSTART: UTC or a TZID.
    pub basis: Option<Basis>,
}

/// The end of the event or of a period as a fragment gives it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) enum End {
    /// DTEND, read as its basis says. In a period, read as its start is.
    At(i64),
    /// DURATION, or the resolved or attached length of a plan.
    After(Span),
}

impl From<End> for EventEnd {
    fn from(end: End) -> Self {
        Self { end, basis: None }
    }
}

impl EventEnd {
    /// Check what a fragment can hold, in the order of the profile. Zoned and
    /// floating values of DTEND are compared when compiled.
    pub(super) fn new(
        basis: &Basis,
        start: i64,
        end: Option<(Basis, i64)>,
        duration: Option<(Length, bool)>,
    ) -> Result<Option<Self>, Error> {
        Ok(match (end, duration) {
            (None, None) => None,
            (Some(_), Some(_)) => return Err(Error::Invalid(Reason::EndWithDuration)),
            (Some((own, end)), None) => {
                let other = own != *basis;
                if !other && matches!(basis, Basis::Utc | Basis::Date) && end < start {
                    return Err(Error::Invalid(Reason::EndNotLater));
                }
                Some(Self {
                    end: End::At(end),
                    basis: other.then_some(own),
                })
            }
            (None, Some((length, timed))) => {
                Some(End::After(length.written(timed, *basis == Basis::Date)?).into())
            }
        })
    }
    /// The span from DTSTART to this end. `zone` is that of a TZID of its own.
    pub(super) fn span(
        &self,
        start: i64,
        ends: Ends<'_>,
        zone: Option<&Zone>,
    ) -> Result<Span, Error> {
        let own = match &self.basis {
            None => ends,
            Some(_) => Ends { zone, ..ends },
        };
        self.end.span(start, ends, own, false)
    }
}

impl End {
    /// The span from DTSTART, or the start of a period, to this end. A written
    /// end is a label that the policy can reject. It is resolved with `own`.
    fn span(self, start: i64, ends: Ends<'_>, own: Ends<'_>, later: bool) -> Result<Span, Error> {
        let end = match self {
            Self::After(span) => return Ok(span),
            Self::At(end) => end,
        };
        if ends.date {
            return Ok(Span::between(start, end, true));
        }
        let end = own.written(end)?;
        let start = supported(ends.resolve(start)?)?;
        if end < start.0 + i64::from(later) {
            return Err(Error::Invalid(Reason::EndNotLater));
        }
        Ok(Span::between(start.0, end, false))
    }
}

/// A length within the limit. Zero for a timed start without an end.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(super) struct Span {
    days: i64,
    seconds: i64,
}

impl Span {
    /// The distance of two dates or instants, of which `end` is not the earlier.
    /// A date that ends at itself lasts one day.
    pub(super) fn between(start: i64, end: i64, date: bool) -> Self {
        let elapsed = end - start;
        if date {
            Self {
                days: (elapsed / DAY).max(1),
                seconds: 0,
            }
        } else {
            Self {
                days: 0,
                seconds: elapsed,
            }
        }
    }
    pub(super) fn length(self) -> Length {
        // Neither part is negative.
        Length::nominal(self.days as u64, self.seconds as u64)
    }
    /// The length of an event without DTEND and DURATION.
    fn default_for(date: bool) -> Self {
        Self {
            days: i64::from(date),
            seconds: 0,
        }
    }
}

fn supported(t: i64) -> Result<Instant, Error> {
    (0..END)
        .contains(&t)
        .then_some(Instant(t))
        .ok_or(Error::OutOfRange)
}

/// The periods of a fragment and, in a plan, the ends that they give. See "RDATE
/// with periods" in docs/rfc5545.md.
#[derive(Debug, Clone, Default)]
pub(super) struct Periods {
    /// The place of each period in the additions, ascending, and its end.
    pub written: Vec<(usize, End)>,
    /// Each start that a period has in a plan and its end there, ascending. So
    /// the latest end of a start is the last one. An excluded start is among
    /// them, and nothing asks for its end.
    ends: Vec<(i64, i64)>,
    /// The most seconds that one of the periods can last, also one without a
    /// start.
    reach: i64,
}

impl Periods {
    /// Resolve the ends, in the order written. `dates` are the additions.
    pub(super) fn resolve(&mut self, dates: &[i64], ends: Ends<'_>) -> Result<(), Error> {
        let mut found = BinaryHeap::new();
        for &(place, end) in &self.written {
            let date = dates[place];
            let span = match end {
                // Two instants. A fragment holds them in order.
                End::At(end) if date < 0 => Span {
                    days: 0,
                    seconds: end - utc(date),
                },
                _ => end.span(date, ends, ends, true)?,
            };
            self.reach = self.reach.max(ends.reach(span));
            let starts = instants(ends.zone, ends.policy, date)?;
            for start in starts.into_iter().flatten() {
                found.push((start, ends.end(start, span)?));
            }
        }
        self.ends = found.into_sorted_vec();
        Ok(())
    }
}

/// What the end of an occurrence depends on besides its start and length.
#[derive(Clone, Copy)]
pub(super) struct Ends<'a> {
    pub zone: Option<&'a Zone>,
    pub policy: Policy,
    /// Whether the starts are the midnights of dates.
    pub date: bool,
    /// Those of the plan, which replace the length at their starts.
    pub periods: Option<&'a Periods>,
}

impl Ends<'_> {
    /// The end of the occurrence at `start`, or `None` if `matches` finds none
    /// there. `matches` gets the budget less the unit that the end costs. It
    /// finds no start without a unit of its own, so that unit was there.
    pub(super) fn query(
        self,
        span: Option<Span>,
        start: Instant,
        work: usize,
        matches: impl FnOnce(usize) -> Result<bool, Error>,
    ) -> Result<Option<Instant>, Error> {
        if !matches(work.saturating_sub(1))? {
            return Ok(None);
        }
        effort::spend();
        supported(self.end(start.0, self.span_or_default(span))?).map(Some)
    }
    pub(super) fn span_or_default(self, span: Option<Span>) -> Span {
        span.unwrap_or(Span::default_for(self.date))
    }
    /// The most seconds that an occurrence can last, of this length or of a
    /// period. A zone moves the end of some days by up to the distance between
    /// its offsets.
    pub(super) fn reach(self, span: Span) -> i64 {
        let shift = match self.zone {
            Some(zone) if span.days > 0 => zone.offset_width(),
            _ => 0,
        };
        let periods = self.periods.map_or(0, |periods| periods.reach);
        periods.max(span.days * DAY + span.seconds + shift)
    }
    /// The end of the occurrence at `start`, which can be after the last
    /// supported instant.
    pub(super) fn end(self, start: i64, span: Span) -> Result<i64, Error> {
        if let Some(periods) = self.periods {
            let after = periods.ends.partition_point(|&(s, _)| s <= start);
            if let Some(&(s, end)) = periods.ends[..after].last() {
                if s == start {
                    return Ok(end);
                }
            }
        }
        let label = if self.date {
            self.midnight(start)
        } else if span.days == 0 {
            return Ok(start + span.seconds);
        } else {
            self.reading(start)?
        };
        let moved = self.resolve(label + span.days * DAY)?;
        Ok(start.max(moved) + span.seconds)
    }
    /// The same for a date that an override writes or a range shifts.
    pub(super) fn end_of_date(self, start: i64, date: i64, span: Span) -> Result<i64, Error> {
        let label = self.date_of(start, date)?;
        let moved = self.resolve(label + span.days * DAY)?;
        Ok(start.max(moved) + span.seconds)
    }
    /// The label of a start that an override writes, and of its key: the clock reading
    /// or the midnight of its date. `date` is the one written, as in
    /// [`Self::end_of_date`].
    pub(super) fn label(self, start: i64, date: i64) -> Result<i64, Error> {
        if self.date {
            self.date_of(start, date)
        } else {
            self.reading(start)
        }
    }
    /// The latest midnight that resolves to `start`, under the policy or with
    /// [`Self::resolve`], where `date` is one of them or before all. The policy of a rule
    /// can skip a midnight, and [`Self::midnight`] does not find such a one.
    fn date_of(self, start: i64, date: i64) -> Result<i64, Error> {
        let later = (start + DAY - 1) / DAY * DAY;
        if later < END && self.resolve(later)? == start {
            return Ok(later);
        }
        Ok(self.midnight(start).max(date))
    }
    /// The start of the instance `t` of a plan under a range with this shift of the
    /// label, and the label. Both can be outside the supported range.
    pub(super) fn shifted(self, t: i64, shift: i64) -> Result<(i64, i64), Error> {
        let label = self.label(t, 0)? + shift;
        Ok((self.resolve(label)?, label))
    }
    /// The instant of a label that is written as one date. Only an error policy
    /// rejects it. One that is skipped or has two instants still has the one of
    /// `resolve`, whose range is checked.
    pub(super) fn written(self, label: i64) -> Result<i64, Error> {
        if let Some(zone) = self.zone {
            apply(self.policy, zone.mapping(label)?)?;
        }
        supported(self.resolve(label)?).map(|t| t.0)
    }
    /// The latest midnight that resolves to `start`, which is an occurrence of
    /// a DATE schedule.
    ///
    /// Offsets are within a day of UTC, so the label is less than a day from
    /// `start`. At most two midnights are that near, and one of them resolves
    /// to `start`. A label that the policy rejects does not, and the midnight
    /// after year 9999 is of no date.
    #[inline(always)]
    fn midnight(self, start: i64) -> i64 {
        let later = (start + DAY - 1) / DAY * DAY;
        let found = later < END
            && hits(self.zone, self.policy, later).is_ok_and(|hits| hits.contains(&Some(start)));
        if found {
            later
        } else {
            later - DAY
        }
    }
    /// The one instant of a label: R in the profile. It can be outside the
    /// supported range, and so can the label.
    fn resolve(self, label: i64) -> Result<i64, Error> {
        let Some(zone) = self.zone else {
            return Ok(label);
        };
        if !(0..END).contains(&label) {
            // The offset at the nearest supported instant.
            let edge = label.clamp(0, END - 1);
            return Ok(label - (zone.reading(edge)? - edge));
        }
        Ok(match zone.mapping(label)? {
            Mapping::Unique(t) => t,
            Mapping::Gap {
                backward,
                transition,
                forward,
            } => match self.policy.gap {
                Gap::ShiftBackward => backward,
                Gap::Transition => transition,
                Gap::ShiftForward | Gap::Skip | Gap::Error => forward,
            },
            Mapping::Overlap { earlier, later } => match self.policy.overlap {
                Overlap::Later => later,
                Overlap::Earlier | Overlap::Both | Overlap::Skip | Overlap::Error => earlier,
            },
        })
    }
    fn reading(self, t: i64) -> Result<i64, Error> {
        self.zone.map_or(Ok(t), |zone| zone.reading(t))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{cron, temporal, Next, Schedule, Transition, PRE_TRANSITION};
    use super::*;
    use effort::measure;

    /// The promises about `work` in docs/engine.md. The end costs one unit
    /// more than the start, so the answer comes where `matches` gives one with
    /// a unit less.
    #[test]
    fn an_end_costs_one_unit() {
        let changes = [Transition {
            at: Instant::utc(2024, 3, 10, 7, 0, 0).unwrap(),
            offset: -4 * 3600,
        }];
        let zone = Zone::new("Z", "v", -5 * 3600, &changes).unwrap();
        for rule in ["", "RRULE:FREQ=DAILY;BYHOUR=9,12;COUNT=9"] {
            let text = "DTSTART;TZID=Z:20240308T120000\nDURATION:P1DT1H\n";
            let schedule = Schedule::parse(&alloc::format!("{text}{rule}")).unwrap();
            let plan = schedule.compile_in(zone.clone(), PRE_TRANSITION).unwrap();
            let start = Instant::utc(2024, 3, 8, 17, 0, 0).unwrap();
            for t in [start, Instant(start.0 + 1)] {
                let (_, search) = measure(|| plan.matches(t, usize::MAX));
                let (full, spent) = measure(|| plan.end_of(t, usize::MAX));
                let full = full.unwrap();
                assert_eq!(spent, search + usize::from(full.is_some()));
                assert_eq!(full.is_some(), t == start);
                for work in 0..=spent + 9 {
                    let (got, effort) = measure(|| plan.end_of(t, work));
                    assert!(effort <= work, "{effort} units for work={work}");
                    let start = plan.matches(t, work.saturating_sub(1));
                    assert_eq!(got, start.map(|_| full), "work={work}");
                }
            }
        }
        assert_eq!(
            Schedule::default().compile().unwrap().end_of(Instant(0), 0),
            Ok(None)
        );
    }

    /// Larger budgets keep the answer in the units of the other formats too.
    #[test]
    fn an_end_keeps_its_answer_under_larger_budgets() {
        let cron = cron::Cron::parse(cron::Dialect::Posix2017, "0 9 * * *").unwrap();
        let cron = cron.compile().unwrap().lasting(Length::exact(60)).unwrap();
        let every = temporal::Interval::new(86_400, 32_400).unwrap();
        let spec = temporal::Spec::new().interval(every).unwrap();
        let spec = spec.compile().unwrap().lasting(Length::exact(60)).unwrap();
        let start = Instant::utc(2024, 3, 8, 9, 0, 0).unwrap();
        assert_eq!(cron.next(Instant(start.0 - 1), 9), Ok(Next::At(start)));
        let end = Ok(Some(Instant(start.0 + 60)));
        let mut answered = [false; 2];
        for work in 0..100 {
            let got = [cron.end_of(start, work), spec.end_of(start, work)];
            for (got, answered) in got.into_iter().zip(&mut answered) {
                if *answered || got != Err(Error::BudgetExceeded) {
                    assert_eq!(got, end, "work={work}");
                    *answered = true;
                }
            }
            if work == 0 {
                assert_eq!(answered, [false; 2]);
            }
        }
        assert_eq!(answered, [true; 2]);
    }

    /// `Ends::query` relies on this: no plan finds a start for nothing.
    #[test]
    fn no_start_is_found_without_work() {
        let start = Instant::utc(2024, 3, 8, 9, 0, 0).unwrap();
        let none = Err(Error::BudgetExceeded);
        let zone = Zone::new("Z", "v", 0, &[]).unwrap();
        for (dates, policy) in [
            ("DTSTART;TZID=Z:20240308T090000", PRE_TRANSITION),
            (
                "DTSTART;TZID=Z:20240307T000000\nRDATE;TZID=Z:20240308T090000",
                PRE_TRANSITION,
            ),
            (
                "DTSTART;TZID=Z:20240308T090000\nRRULE:FREQ=DAILY",
                PRE_TRANSITION,
            ),
            (
                "DTSTART;TZID=Z:20240308T090000\nRRULE:FREQ=HOURLY",
                PRE_TRANSITION.elapsed(),
            ),
        ] {
            let schedule = Schedule::parse(dates).unwrap();
            let plan = schedule.compile_in(zone.clone(), policy).unwrap();
            assert_eq!(plan.end_of(start, 9), Ok(Some(start)), "{dates}");
            assert_eq!(plan.matches(start, 0), Err(Error::BudgetExceeded));
            assert_eq!(plan.end_of(start, 0), none, "{dates}");
        }
        let cron = cron::Cron::parse(cron::Dialect::Posix2017, "0 9 * * *").unwrap();
        let cron = cron.compile().unwrap();
        assert_eq!(cron.end_of(start, 9), Ok(Some(start)));
        assert_eq!(cron.matches(start, 0), Err(Error::BudgetExceeded));
        assert_eq!(cron.end_of(start, 0), none);
        let every = temporal::Interval::new(86_400, 32_400).unwrap();
        for spec in [
            temporal::Spec::new().interval(every),
            temporal::Spec::new().cron_string(temporal::CronString::parse("0 9 * * *").unwrap()),
        ] {
            let spec = spec.unwrap().compile().unwrap();
            assert_eq!(spec.end_of(start, 9), Ok(Some(start)));
            assert_eq!(spec.matches(start, 0), Err(Error::BudgetExceeded));
            assert_eq!(spec.end_of(start, 0), none);
        }
    }
}
