//! A plan with replaced and cancelled instances. See "Overrides" in
//! docs/rfc5545.md and "A series and its overrides" in docs/engine.md.
use super::{
    calendar::END,
    content, date,
    length::{self, Ends, Span},
    plan::versions_of,
    query::effort,
    set::Fault,
    spans::{self, Collect, Items, Search, View},
    unfold, Basis, Error, Gap, Instant, IntoQueryTime, Limits, Next, Occurrence, Occurrences,
    Overlap, Page, Parameters, Plan, Policy, QueryTime, Reason, Spans, Zone,
};
use alloc::{
    collections::{BTreeMap, BTreeSet},
    string::String,
    vec::Vec,
};
use core::ops::Range;

#[cfg(feature = "iana")]
use super::transition::Reply;

/// Several SEQUENCE lines that differ: more than any number.
const UNKNOWN: u32 = u32::MAX;
/// The most overrides of one series.
const MOST: usize = 65_536;
/// The most bytes of one override, as of a fragment.
const MOST_BYTES: usize = 65_536;

/// A [`Plan`] with instances replaced or cancelled: an event of a calendar with
/// its overrides, the components that have a RECURRENCE-ID.
///
/// An override names the instance it replaces by its original start, the key. One
/// with `RANGE=THISANDFUTURE` changes the later instances too.
/// Each item of a series has a key, a start and an end. One that is not from an
/// override has its start as the key.
///
/// ```
/// use occura::recurrence::{Instant, Limits, Schedule, Series};
///
/// let plan = Schedule::parse(
///     "DTSTART:20250106T090000Z\nDURATION:PT1H\nRRULE:FREQ=WEEKLY",
/// )?
/// .compile()?;
/// let series = Series::builder(plan)
///     // The meeting of January 13 is at 15:00, for half an hour.
///     .with_override("RECURRENCE-ID:20250113T090000Z\nDTSTART:20250113T150000Z\nDURATION:PT30M")
///     // That of January 20 does not take place.
///     .with_override("RECURRENCE-ID:20250120T090000Z\nSTATUS:CANCELLED")
///     .build()?;
/// let (from, to): (Instant, Instant) = ("20250110T000000Z".parse()?, "20250201T000000Z".parse()?);
/// let page = series.overlapping(from..to, Limits::default())?;
/// let starts: Vec<_> = page.items().iter().map(|item| item.start().to_string()).collect();
/// assert_eq!(starts, ["20250113T150000Z", "20250127T090000Z"]);
/// assert_eq!(page.items()[0].key().to_string(), "20250113T090000Z");
/// # Ok::<(), occura::recurrence::Error>(())
/// ```
///
/// Queries for starts return each start once, also if two items have it.
/// [`overlapping`](Self::overlapping) returns every item. There is no query for
/// the end of one start, because two items can have that start.
///
/// The fields of a series do not change. It is `Send` and `Sync`.
#[derive(Debug, Clone)]
#[non_exhaustive]
pub struct Series {
    master: Option<Plan>,
    cancelled: bool,
    /// That of the overrides without a master, if they need one.
    zone: Option<Zone>,
    /// Those of a DTSTART or DTEND of an override that are not that of the
    /// series. One can be in it more than once.
    others: Vec<Zone>,
    overrides: Overrides,
}

/// An override that is not cancelled, with its place among the keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Live {
    start: i64,
    key: i64,
    /// Past the last supported instant only until a page is made.
    end: i64,
    place: usize,
}

/// One override of each key.
#[derive(Debug, Clone, Default)]
struct Overrides {
    /// Ascending. Those of cancelled overrides are among them.
    keys: Vec<i64>,
    /// In the order of the items, by start and key.
    live: Vec<Live>,
    /// The most seconds from the start to the end of one.
    longest: i64,
    /// The places of the ranges, ascending. Those that are cancelled are among them.
    ranges: Vec<usize>,
    /// What the ranges do to later instances, by the least start that they give.
    segments: Vec<Segment>,
}

/// A range that is not cancelled, over the instances of the master between its key
/// and that of the next range. The instances before the first range are one too.
#[derive(Debug, Clone)]
struct Segment {
    /// The key of the range, or -1.
    after: i64,
    /// The key of the next range, or the end of the supported instants.
    until: i64,
    /// The places of the keys between the two.
    places: Range<usize>,
    /// Seconds from the clock reading of an instance to that of its new start.
    shift: i64,
    /// How far a new start can be from the instance and the shift, on both sides.
    width: i64,
    /// The length of the range and the most seconds that it lasts. `None` for that
    /// of the master, periods included.
    length: Option<(Span, i64)>,
}

/// The parts of a [`Series`], from [`Series::builder`] or
/// [`Series::without_master`]. Nothing is checked before
/// [`build`](Self::build).
#[derive(Debug, Clone)]
pub struct SeriesBuilder {
    master: Option<Plan>,
    cancelled: bool,
    zone: Option<Zone>,
    /// Those that a DTSTART or DTEND can name besides, by their names.
    zones: BTreeMap<String, Zone>,
    policy: Policy,
    /// Not more than [`MOST`] of those that were given.
    overrides: Vec<String>,
    given: usize,
    /// Whether one was over [`MOST_BYTES`].
    long: bool,
}

impl SeriesBuilder {
    /// Add an override: the property lines of one component with a
    /// RECURRENCE-ID, without its `BEGIN` and `END`. Lines end and fold as in
    /// [`Schedule::parse`](super::Schedule::parse), and can be in any order.
    ///
    /// * RECURRENCE-ID is the key, the original start of the instance. It is
    ///   required, and has the time basis of the plan. If the plan has a TZID,
    ///   it can also be in UTC.
    /// * DTSTART is the new start. Without it the start is the key.
    /// * DTSTART and DTEND are of the kind of the plan: a DATE, a floating time, or
    ///   one in UTC or with any TZID. One that is not that of the series needs
    ///   [`with_zone`](Self::with_zone). The days of a DURATION are those of the zone
    ///   that DTSTART names, and otherwise those of the series.
    /// * DTEND or DURATION give the length. Without them an override with a
    ///   DTSTART has length zero, or one day for a DATE, and one without a
    ///   DTSTART the length that the instance has in the plan.
    /// * `STATUS:CANCELLED` removes the instance. DTSTART, DTEND and DURATION
    ///   are then not read. Another STATUS has no effect.
    /// * SEQUENCE and DTSTAMP choose between overrides with one key: the higher
    ///   SEQUENCE counts, then the later DTSTAMP, then the last one given. Two
    ///   different SEQUENCE lines or an empty DTSTAMP are a fault only if they have
    ///   to decide.
    ///
    /// RRULE, RDATE, EXDATE and EXRULE are refused. Any other property, such as
    /// SUMMARY, is ignored.
    ///
    /// A RECURRENCE-ID with `RANGE=THISANDFUTURE` changes the instance of its key
    /// and every later one, up to the key of the next range. They are cancelled, or
    /// move by the difference of the local times of the new start and the key, and
    /// get the length of the override. Instances with an override of their own keep
    /// that. Its DTSTART is in UTC or in the zone of the series.
    pub fn with_override(mut self, properties: &str) -> Self {
        self.given = self.given.saturating_add(1);
        self.long |= properties.len() > MOST_BYTES;
        // A series that is refused needs no more of them.
        if self.given <= MOST && !self.long {
            self.overrides.push(properties.into());
        }
        self
    }
    /// A zone that a DTSTART or a DTEND of an override can name, besides that of the
    /// series. The last one of a name is used, and one that no override names is not.
    ///
    /// ```
    /// use occura::recurrence::{Instant, Schedule, Series, Zone, PRE_TRANSITION};
    ///
    /// // Their offsets in June.
    /// let new_york = Zone::new("New York", "example", -4 * 3600, &[])?;
    /// let berlin = Zone::new("Berlin", "example", 2 * 3600, &[])?;
    /// let text = "DTSTART;TZID=New York:20240603T120000\nRRULE:FREQ=DAILY;COUNT=5";
    /// let plan = Schedule::parse(text)?.compile_in(new_york, PRE_TRANSITION)?;
    /// let moved = "RECURRENCE-ID;TZID=New York:20240604T120000\n\
    ///     DTSTART;TZID=Berlin:20240604T210000";
    /// let series = Series::builder(plan).with_zone(berlin).with_override(moved).build()?;
    /// assert!(series.matches(Instant::utc(2024, 6, 4, 19, 0, 0)?, 100)?);
    /// # Ok::<(), occura::recurrence::Error>(())
    /// ```
    pub fn with_zone(mut self, zone: Zone) -> Self {
        self.zones.insert(zone.name().into(), zone);
        self
    }
    /// The plan has `STATUS:CANCELLED`. The series then has no items, those of
    /// its overrides included. Without a plan it has no effect.
    pub fn cancelled(mut self) -> Self {
        self.cancelled = self.master.is_some();
        self
    }
    /// Check the overrides and compute their starts and ends. No instance of
    /// the plan is searched. [`Series::unmatched`] finds keys that name none.
    ///
    /// # Errors
    ///
    /// `InputLimit` for more than 65,536 overrides, or one of more than 65,536
    /// bytes. Otherwise the first fault in
    /// the order of "Building a series" in `docs/rfc5545.md`, such as:
    ///
    /// * [`Error::Unsupported`] with
    ///   [`Reason::MixedTimeBases`](super::Reason::MixedTimeBases) for a time
    ///   basis other than that of the plan, and for another TZID in a
    ///   RECURRENCE-ID or in the DTSTART of a range
    /// * [`Error::MissingZone`] for another TZID in a DTSTART or DTEND that no
    ///   [`with_zone`](Self::with_zone) has given
    /// * [`Error::Unsupported`] with
    ///   [`Reason::Parameter`](super::Reason::Parameter) for a RECURRENCE-ID with
    ///   `RANGE=THISANDPRIOR`
    /// * [`Error::MissingTime`] and [`Error::RepeatedTime`] for a date that the
    ///   policy rejects. Any other date has one instant, also if the policy
    ///   skips it or gives it two in a rule.
    pub fn build(self) -> Result<Series, Error> {
        if self.given > MOST || self.long {
            return Err(Error::InputLimit);
        }
        let texts: Vec<_> = self.overrides.iter().map(|text| unfold(text)).collect();
        let mut reader = Reader::new(&self);
        let mut given = Vec::with_capacity(texts.len());
        for text in &texts {
            let lines = Lines::read(text)?;
            given.push((reader.identify(&lines)?, lines));
        }
        // The last one of each key counts.
        let mut order: Vec<_> = (0..given.len()).collect();
        order.sort_unstable_by_key(|&i| (given[i].0.key, given[i].0.revision, i));
        decide(order.iter().map(|&i| &given[i].0))?;
        let mut overrides = Overrides::default();
        let mut places = alloc::vec![None; given.len()];
        for (n, &i) in order.iter().enumerate() {
            let key = given[i].0.key;
            if order
                .get(n + 1)
                .is_none_or(|&next| given[next].0.key != key)
            {
                places[i] = Some(overrides.keys.len());
                if given[i].0.range {
                    overrides.ranges.push(overrides.keys.len());
                }
                overrides.keys.push(key);
            }
        }
        let mut times = Vec::new();
        for ((known, lines), place) in given.iter().zip(places) {
            if let (Some(place), false) = (place, known.cancelled) {
                times.push((place, known, reader.time(known, lines)?));
            }
        }
        // Now the zone of the series is known, which the days of a length need.
        for (place, known, time) in times {
            let end = reader.end(&time)?;
            if known.range && self.master.is_some() {
                let segment = overrides.after(place);
                overrides
                    .segments
                    .push(reader.segment(segment, known, &time)?);
            }
            overrides.longest = overrides.longest.max(end - time.start);
            overrides.live.push(Live {
                start: time.start,
                key: overrides.keys[place],
                end,
                place,
            });
        }
        overrides.live.sort_unstable();
        overrides
            .segments
            .sort_by_key(|segment| segment.after + segment.shift);
        let zoned = reader.found.is_some();
        Ok(Series {
            others: reader.others,
            overrides,
            cancelled: self.cancelled,
            zone: self.zone.filter(|_| zoned),
            master: self.master,
        })
    }
}

/// The properties of an override that a series uses.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Name {
    Key,
    Start,
    End,
    Duration,
    Status,
    Sequence,
    Stamp,
    /// One that would make a recurrence of its own.
    Rule,
}

/// The lines of an override with a [`Name`], in the order given: the name, the
/// parameters and the value.
struct Lines<'a>(Vec<(Name, Option<&'a str>, &'a str)>);

impl<'a> Lines<'a> {
    fn read(text: &'a str) -> Result<Self, Error> {
        let mut lines = Vec::new();
        for line in text.lines().filter(|line| !line.is_empty()) {
            let (name, parameters, value) = content(line)?;
            let name = match name.to_ascii_uppercase().as_str() {
                "RECURRENCE-ID" => Name::Key,
                "DTSTART" => Name::Start,
                "DTEND" => Name::End,
                "DURATION" => Name::Duration,
                "STATUS" => Name::Status,
                "SEQUENCE" => Name::Sequence,
                "DTSTAMP" => Name::Stamp,
                "RRULE" | "RDATE" | "EXDATE" | "EXRULE" => Name::Rule,
                "" => return Err(Error::Invalid(Reason::ContentLine)),
                _ => continue,
            };
            lines.push((name, parameters, value));
        }
        Ok(Self(lines))
    }
    fn of(&self, name: Name) -> impl Iterator<Item = (Option<&'a str>, &'a str)> + '_ {
        let lines = self.0.iter().filter(move |line| line.0 == name);
        lines.map(|&(_, parameters, value)| (parameters, value))
    }
    /// The one value of a property, if it is there. Each line is finished before the
    /// next. A second one is `twice` after its own faults, and a third is not read.
    fn one<T>(
        &self,
        name: Name,
        twice: Reason,
        mut read: impl FnMut(Option<&'a str>, &'a str) -> Result<T, Error>,
    ) -> Result<Option<T>, Error> {
        let mut found = None;
        for (parameters, value) in self.of(name) {
            if found.replace(read(parameters, value)?).is_some() {
                return Err(Error::Invalid(twice));
            }
        }
        Ok(found)
    }
}

/// A date of an override: its basis, and its label or its instant in UTC.
type Written = (Basis, i64);

/// VALUE and TZID, and no other parameter.
fn plain(parameters: Option<&str>) -> Result<Parameters<'_>, Error> {
    let refused = |_: &str, _: &str| Err(Error::Unsupported(Reason::Parameter));
    Parameters::read(parameters, false, refused)
}
/// The parameters of a line and then its value.
fn dated(parameters: Option<&str>, value: &str) -> Result<Written, Error> {
    let parameters = plain(parameters)?;
    date(value, parameters.is_date, parameters.tz)
}
/// The parameters of a RECURRENCE-ID, and whether it has a range.
fn key(parameters: Option<&str>) -> Result<(Parameters<'_>, bool), Error> {
    let mut range = None;
    let other = |name: &str, value| match name {
        "RANGE" if range.is_none() => {
            range = Some(value);
            Ok(())
        }
        "RANGE" => Err(Error::Invalid(Reason::DuplicateParameter)),
        _ => Err(Error::Unsupported(Reason::Parameter)),
    };
    let parameters = Parameters::read(parameters, false, other)?;
    match range.map(str::to_ascii_uppercase).as_deref() {
        None => Ok((parameters, false)),
        Some("THISANDFUTURE") => Ok((parameters, true)),
        // Deprecated.
        Some("THISANDPRIOR") => Err(Error::Unsupported(Reason::Parameter)),
        Some(_) => Err(Error::Invalid(Reason::Parameter)),
    }
}

/// What the first pass over the overrides finds of one.
struct Known {
    key: i64,
    /// The date that a DATE key writes.
    date: i64,
    /// SEQUENCE and DTSTAMP, which a missing one precedes. One that is not known is
    /// after all others.
    revision: (u32, Option<i64>),
    cancelled: bool,
    range: bool,
}

/// When an override takes place.
struct Time<'a> {
    start: i64,
    /// The date that a DATE start writes.
    date: i64,
    length: Lasting,
    /// That of the DTSTART, if it is not that of the series.
    zone: Option<&'a Zone>,
}
enum Lasting {
    Span(Span),
    /// That of the instance in the master.
    Master,
}

/// Checks the overrides in the order of "Building a series" in docs/rfc5545.md.
struct Reader<'a> {
    zones: &'a BTreeMap<String, Zone>,
    /// Those of `zones` that a DTSTART or DTEND names.
    others: Vec<Zone>,
    master: Option<&'a Plan>,
    /// The basis of the series, unless every value is in UTC. Without a master
    /// it is that of the first value which is not.
    found: Option<Basis>,
    /// Whether a value in UTC came before the basis was found.
    utc: bool,
    zone: Option<&'a Zone>,
    policy: Policy,
}

impl<'a> Reader<'a> {
    fn new(of: &'a SeriesBuilder) -> Self {
        let master = of.master.as_ref();
        Self {
            zones: &of.zones,
            others: Vec::new(),
            master,
            found: master.map(|plan| plan.0.schedule.basis.clone()),
            utc: false,
            zone: of.zone.as_ref(),
            policy: of.policy,
        }
    }
    /// What the ends of the overrides depend on. Periods are those of the master.
    fn ends(&self) -> Ends<'a> {
        match self.master {
            Some(plan) => Ends {
                periods: None,
                ..plan.ends()
            },
            None => Ends {
                zone: self.zone.filter(|_| self.found.is_some()),
                policy: self.policy,
                date: self.found == Some(Basis::Date),
                periods: None,
            },
        }
    }
    /// Check a basis against that of the series, or against the values so far.
    fn agree(&mut self, basis: &Basis) -> Result<(), Error> {
        let agrees = match (&self.found, basis) {
            (Some(Basis::Zoned(_)), Basis::Utc) => true,
            (Some(found), basis) => found == basis,
            (None, Basis::Utc) => {
                self.utc = true;
                true
            }
            (None, Basis::Zoned(name)) => {
                if self.zone.is_none_or(|zone| zone.name() != name) {
                    return Err(Error::MissingZone);
                }
                true
            }
            (None, Basis::Floating | Basis::Date) => {
                if !self.utc && self.zone.is_none() {
                    return Err(Error::MissingZone);
                }
                !self.utc
            }
        };
        if !agrees {
            return Err(Error::Unsupported(Reason::MixedTimeBases));
        }
        if self.found.is_none() && *basis != Basis::Utc {
            self.found = Some(basis.clone());
        }
        Ok(())
    }
    /// Check the basis of a DTSTART or DTEND, and find its zone if it is not that of
    /// the series. `range` for the DTSTART of a range, which cannot have one.
    fn place(&mut self, basis: &Basis, range: bool) -> Result<Option<&'a Zone>, Error> {
        match (&self.found, basis) {
            (Some(Basis::Utc | Basis::Zoned(_)), Basis::Zoned(name))
                if self.found.as_ref() != Some(basis) && !range =>
            {
                let zone = self.zones.get(name).ok_or(Error::MissingZone)?;
                // Only the last few are compared, so that the work stays linear
                // in the overrides. `zone_versions` lists each once all the same.
                let mut last = self.others.iter().rev().take(4);
                if !last.any(|other| other.name() == zone.name()) {
                    self.others.push(zone.clone());
                }
                Ok(Some(zone))
            }
            _ => self.agree(basis).map(|()| None),
        }
    }
    /// The one instant of a date, in the zone of the series if it has no other.
    fn instant(&self, (basis, t): &Written, zone: Option<&Zone>) -> Result<i64, Error> {
        if *basis == Basis::Utc {
            return Ok(*t);
        }
        let ends = self.ends();
        let zone = zone.or(ends.zone);
        Ends { zone, ..ends }.written(*t)
    }
    /// Step 3: the key and what else identifies the override.
    fn identify(&mut self, lines: &Lines<'_>) -> Result<Known, Error> {
        let ruled = lines.of(Name::Rule).next().is_some();
        let property = Error::Unsupported(Reason::Property);
        let read = |parameters, value| {
            let (parameters, range) = key(parameters)?;
            if ruled {
                return Err(property.clone());
            }
            let written = date(value, parameters.is_date, parameters.tz)?;
            self.agree(&written.0)?;
            Ok((written, range))
        };
        let Some((written, range)) = lines.one(Name::Key, Reason::Property, read)? else {
            let missing = Error::Invalid(Reason::Property);
            return Err(if ruled { property } else { missing });
        };
        let key = self.instant(&written, None)?;
        // The parameters of a STATUS are not looked at.
        let mut status = None;
        for (_, value) in lines.of(Name::Status) {
            if !value.eq_ignore_ascii_case(status.get_or_insert(value)) {
                return Err(Error::Invalid(Reason::Property));
            }
        }
        let mut sequence = None;
        for (parameters, value) in lines.of(Name::Sequence) {
            bare(parameters)?;
            let number = number(value)?;
            if *sequence.get_or_insert(number) != number {
                sequence = Some(UNKNOWN);
            }
        }
        let stamp = lines.one(Name::Stamp, Reason::Property, |parameters, value| {
            let parameters = plain(parameters)?;
            if value.is_empty() {
                return Ok(i64::MAX);
            }
            // Before its form is looked at.
            if !value.ends_with(['Z', 'z']) {
                return Err(Error::Unsupported(Reason::ExpectedUtc));
            }
            Ok(date(value, parameters.is_date, parameters.tz)?.1)
        })?;
        Ok(Known {
            key,
            date: written.1,
            revision: (sequence.unwrap_or(0), stamp),
            cancelled: status.is_some_and(|value| value.eq_ignore_ascii_case("CANCELLED")),
            range,
        })
    }
    /// Step 5: the start and the length of an override that counts.
    fn time(&mut self, known: &Known, lines: &Lines<'_>) -> Result<Time<'a>, Error> {
        let start = lines.one(Name::Start, Reason::DuplicateStart, |parameters, value| {
            let start = dated(parameters, value)?;
            let zone = self.place(&start.0, known.range)?;
            Ok((start, zone))
        })?;
        let end = lines.one(Name::End, Reason::DuplicateEnd, |parameters, value| {
            let end = dated(parameters, value)?;
            let zone = self.place(&end.0, false)?;
            Ok((end, zone))
        })?;
        let twice = Reason::DuplicateDuration;
        let duration = lines.one(Name::Duration, twice, |parameters, value| {
            bare(parameters)?;
            length::parse(value)
        })?;
        if end.is_some() && duration.is_some() {
            return Err(Error::Invalid(Reason::EndWithDuration));
        }
        let is_date = self.ends().date;
        // The length over the limit comes after the labels.
        let span = duration.map(|(length, timed)| length.written(timed, is_date));
        if let Some(Err(error @ Error::Invalid(_))) = span {
            return Err(error);
        }
        let (at, date, zone) = match &start {
            Some((start, zone)) => (self.instant(start, *zone)?, start.1, *zone),
            None => (known.key, known.date, None),
        };
        let length = match (&end, span) {
            (Some((end, zone)), _) => {
                // A DATE counts days between the dates written.
                let (from, to) = if is_date {
                    (date, end.1)
                } else {
                    (at, self.instant(end, *zone)?)
                };
                if to < from {
                    return Err(Error::Invalid(Reason::EndNotLater));
                }
                Lasting::Span(Span::between(from, to, is_date))
            }
            (None, Some(span)) => Lasting::Span(span?),
            (None, None) if start.is_none() => Lasting::Master,
            (None, None) => Lasting::Span(self.ends().span_or_default(None)),
        };
        Ok(Time {
            start: at,
            date,
            length,
            zone,
        })
    }
    /// What a range does to the instances of a segment.
    fn segment(&self, segment: Segment, known: &Known, time: &Time<'_>) -> Result<Segment, Error> {
        let ends = self.ends();
        let shift = if time.start == known.key {
            0
        } else {
            ends.label(time.start, time.date)? - ends.label(known.key, known.date)?
        };
        let width = match ends.zone {
            Some(zone) if shift != 0 => zone.offset_width(),
            _ => 0,
        };
        let length = match time.length {
            Lasting::Span(span) => Some((span, ends.reach(span))),
            Lasting::Master => None,
        };
        Ok(Segment {
            shift,
            width,
            length,
            ..segment
        })
    }
    /// The end, which can be after the last supported instant.
    fn end(&self, time: &Time<'_>) -> Result<i64, Error> {
        let (ends, span) = match (&time.length, self.master) {
            (&Lasting::Span(span), _) => (self.ends(), span),
            // An instance can be a period, which has an end of its own.
            (Lasting::Master, Some(plan)) => {
                (plan.ends(), plan.ends().span_or_default(plan.length()))
            }
            (Lasting::Master, None) => (self.ends(), self.ends().span_or_default(None)),
        };
        let zone = time.zone.or(ends.zone);
        let ends = Ends { zone, ..ends };
        if ends.date {
            ends.end_of_date(time.start, time.date, span)
        } else {
            ends.end(time.start, span)
        }
    }
}

/// Step 4: whether a SEQUENCE or a DTSTAMP that is not known has to decide between
/// overrides, which are in the order of their keys and revisions.
fn decide<'a>(order: impl Iterator<Item = &'a Known> + Clone) -> Result<(), Error> {
    let pairs = || order.clone().zip(order.clone().skip(1));
    let same = |(a, b): &(&Known, &Known)| a.key == b.key;
    // Of its key it is the last one.
    if pairs().any(|pair| same(&pair) && pair.1.revision.0 == UNKNOWN) {
        return Err(Error::Invalid(Reason::IcalRepeated));
    }
    let stamped = |known: &Known| known.revision.1 == Some(i64::MAX);
    let highest = |pair: &(&Known, &Known)| same(pair) && pair.0.revision.0 == pair.1.revision.0;
    let mut pairs = pairs().peekable();
    while let Some(pair) = pairs.next() {
        let last = pairs.peek().is_none_or(|next| !same(next));
        if last && highest(&pair) && stamped(pair.1) {
            return Err(Error::Unsupported(Reason::ExpectedUtc));
        }
    }
    Ok(())
}

/// SEQUENCE and DURATION take no parameter.
fn bare(parameters: Option<&str>) -> Result<(), Error> {
    match parameters {
        None => Ok(()),
        Some(_) => Err(Error::Unsupported(Reason::Parameter)),
    }
}
/// An integer of RFC 5545 section 3.3.8 that is not negative.
fn number(value: &str) -> Result<u32, Error> {
    let digits = value.strip_prefix(['+', '-']).unwrap_or(value);
    let number = digits.bytes().try_fold(0u32, |number, b| {
        let digit = b.is_ascii_digit().then(|| u32::from(b - b'0'))?;
        number.checked_mul(10)?.checked_add(digit)
    });
    number
        .filter(|&n| n <= i32::MAX as u32 && !digits.is_empty())
        .filter(|&n| n == 0 || !value.starts_with('-'))
        .ok_or(Error::Invalid(Reason::Property))
}

/// How the items at one start are given.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// Each start once, and no end.
    Starts,
    /// Each start once, with the latest end.
    Latest,
    /// Every item.
    Items,
}

impl Overrides {
    /// The instances from the range at a place to the next one, still unchanged.
    fn after(&self, place: usize) -> Segment {
        self.between(self.keys[place], place + 1)
    }
    /// The instances after a key, where the keys after it begin with `first`.
    fn between(&self, after: i64, first: usize) -> Segment {
        let next = self.ranges.partition_point(|&place| place < first);
        let last = self.ranges.get(next).copied();
        Segment {
            after,
            until: last.map_or(END, |place| self.keys[place]),
            places: first..last.unwrap_or(self.keys.len()),
            shift: 0,
            width: 0,
            length: None,
        }
    }
}

/// Reads the overrides in the order of their starts, and the keys at the instances
/// of the master.
struct Reading<'a> {
    overrides: &'a Overrides,
    form: Form,
    /// Only what overlaps this window, which has no cursor.
    view: View,
    /// The overrides after this start and key are left.
    after: (i64, i64),
    /// The next one of them, once it was looked for.
    next: Option<usize>,
    /// The places of the keys among the instances searched.
    keys: Range<usize>,
    /// The first of them at or after the last instance, once one was looked for.
    key: Option<usize>,
    /// The places of the overrides read so far. A second reading is free.
    read: BTreeSet<usize>,
}

/// The items of an answer, from the overrides and from the instances of the
/// master that a [`Search`] finds. For a series without ranges.
struct Merged<'a> {
    reading: Reading<'a>,
    items: Items,
}

/// The number of leading `items` that `before` selects.
fn partition(
    items: usize,
    mut before: impl FnMut(usize) -> Result<bool, Error>,
) -> Result<usize, Error> {
    let (mut low, mut high) = (0, items);
    while low < high {
        let middle = low + (high - low) / 2;
        if before(middle)? {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    Ok(low)
}

/// Pay for the override at a place, unless this query has read it. A query reads
/// every range before anything else.
fn examine(
    ranges: &[usize],
    read: &mut BTreeSet<usize>,
    place: usize,
    work: &mut usize,
) -> Result<(), Error> {
    if !read.contains(&place) && ranges.binary_search(&place).is_err() {
        *work = work.checked_sub(1).ok_or(Error::BudgetExceeded)?;
        effort::end();
        read.insert(place);
    }
    Ok(())
}

impl<'a> Reading<'a> {
    fn new(
        overrides: &'a Overrides,
        form: Form,
        window: Range<QueryTime>,
        last: Option<(i64, i64)>,
    ) -> Self {
        let view = View {
            window,
            after: None,
        };
        let reach = match form {
            Form::Starts => 0,
            Form::Latest | Form::Items => overrides.longest,
        };
        let least = (view.least(reach) - 1, i64::MAX);
        Self {
            overrides,
            form,
            view,
            after: last.map_or(least, |last| last.max(least)),
            next: None,
            keys: 0..overrides.keys.len(),
            key: None,
            read: BTreeSet::new(),
        }
    }
    /// The next override that is an item.
    fn peek(&mut self, work: &mut usize) -> Result<Option<Live>, Error> {
        let Overrides { live, ranges, .. } = self.overrides;
        let mut next = match self.next {
            Some(next) => next,
            None => partition(live.len(), |i| {
                examine(ranges, &mut self.read, live[i].place, work)?;
                Ok((live[i].start, live[i].key) <= self.after)
            })?,
        };
        let found = loop {
            let Some(item) = live.get(next) else {
                break None;
            };
            examine(ranges, &mut self.read, item.place, work)?;
            if item.start >= self.view.stop() {
                break None;
            }
            if self.form == Form::Starts || self.view.meets(item.start, item.end) {
                break Some(*item);
            }
            next += 1;
        };
        self.next = Some(next);
        Ok(found)
    }
    /// Whether the instance at `start` has an override. Later calls have later
    /// starts.
    fn replaced(&mut self, start: i64, work: &mut usize) -> Result<bool, Error> {
        let Overrides { keys, ranges, .. } = self.overrides;
        let Range { start: first, end } = self.keys.clone();
        let mut key = match self.key {
            Some(key) => key,
            None => {
                let found = partition(end - first, |i| {
                    examine(ranges, &mut self.read, first + i, work)?;
                    Ok(keys[first + i] < start)
                })?;
                first + found
            }
        };
        while key < end {
            examine(ranges, &mut self.read, key, work)?;
            if keys[key] >= start {
                break;
            }
            key += 1;
        }
        self.key = Some(key);
        Ok(key < end && keys[key] == start)
    }
}

impl Merged<'_> {
    /// Take the overrides that are items up to this start and key, as far as
    /// more are wanted.
    fn merge(&mut self, last: (i64, i64), work: &mut usize) -> Result<(), Error> {
        // The latest end can be that of a further item.
        while self.items.missing() > 0 || self.reading.form == Form::Latest {
            let Some(item) = self
                .reading
                .peek(work)?
                .filter(|item| (item.start, item.key) <= last)
            else {
                break;
            };
            // A query for starts reports no end, so none can fail it.
            let end = match self.reading.form {
                Form::Starts => item.start,
                Form::Latest | Form::Items => item.end,
            };
            if !self.push(item.key, item.start, end)? {
                break;
            }
            self.reading.next = self.reading.next.map(|next| next + 1);
        }
        Ok(())
    }
    /// Add an item in order. False if it is not wanted.
    ///
    /// An end that cannot be reported fails here. The master has been searched up
    /// to an instance at or after this item, so its faults came first.
    fn push(&mut self, key: i64, start: i64, end: i64) -> Result<bool, Error> {
        if self.reading.form != Form::Items {
            if let Some(last) = self.items.last_mut().filter(|last| last.is_at(start)) {
                last.extend(end);
                return Ok(true);
            }
        }
        if self.items.missing() == 0 {
            return Ok(false);
        }
        let key = if self.reading.form == Form::Items {
            key
        } else {
            start
        };
        self.items.push_as(key, start, end)?;
        Ok(true)
    }
}

impl Collect for Merged<'_> {
    fn missing(&self) -> usize {
        self.items.missing()
    }
    fn take(
        &mut self,
        start: i64,
        view: &View,
        ends: Ends<'_>,
        span: Span,
        work: &mut usize,
    ) -> Result<bool, Error> {
        if self.reading.replaced(start, work)? {
            return Ok(false);
        }
        let mut end = start;
        if self.reading.form != Form::Starts {
            *work = work.checked_sub(1).ok_or(Error::BudgetExceeded)?;
            effort::end();
            end = ends.end(start, span)?;
            if !view.meets(start, end) {
                return Ok(false);
            }
        }
        // The search ends with this instance if an item from here on is the last
        // one wanted, so those that start with it are taken too.
        self.merge((start, start), work)?;
        self.push(start, start, end)?;
        self.merge((start, i64::MAX), work)?;
        Ok(true)
    }
}

/// The first items found so far, as many as are wanted, in a query on a series with
/// ranges. Its last start is the T of "Errors on a series" in docs/engine.md once
/// every source has been searched.
struct Pool {
    form: Form,
    want: usize,
    /// The end by start and key. In a query for starts the key is the start.
    items: BTreeMap<(i64, i64), i64>,
    /// The first item of a page whose end cannot be reported.
    late: Option<(i64, i64)>,
}

impl Pool {
    fn add(&mut self, key: i64, start: i64, end: i64) {
        let key = if self.form == Form::Items { key } else { start };
        let latest = self.items.entry((start, key)).or_insert(end);
        *latest = end.max(*latest);
        if self.form == Form::Items && end >= END {
            self.late = Some(
                self.late
                    .map_or((start, key), |late| late.min((start, key))),
            );
        }
        if self.items.len() > self.want {
            let dropped = self.items.pop_last().map(|(place, _)| place);
            self.late = self.late.filter(|&late| Some(late) != dropped);
        }
    }
    /// The start after which no item is wanted, if one is known. It never increases.
    fn last(&self) -> Option<i64> {
        let full = self.items.len() == self.want;
        let last = self.items.last_key_value().filter(|_| full);
        self.late.or(last.map(|(&place, _)| place)).map(|(t, _)| t)
    }
    fn into_vec(self) -> Result<Vec<Occurrence>, Error> {
        let mut items = Items::new(self.want);
        for ((start, key), end) in self.items {
            items.push_as(key, start, end)?;
        }
        Ok(items.into_vec())
    }
}

/// The search of the master for the items of one [`Segment`]. It ends with the first
/// one at or after the last start wanted, as that of a member of a set does.
struct Source<'a, 'b> {
    segment: &'b Segment,
    reading: &'b mut Reading<'a>,
    /// Only items after this start and key.
    cursor: (i64, i64),
    pool: &'b mut Pool,
    /// The starts of the items found here.
    starts: BTreeSet<i64>,
    /// Whether nothing can fail the search, so that it need not find an item of its
    /// own.
    unfailing: bool,
    limit: i64,
    done: bool,
    /// The first rejected label, by its first projection.
    fault: Option<(i64, Error)>,
    /// Whether to go on after it. Another source can fail in another way, and an item
    /// behind this label then decides which of them count.
    on: bool,
}

impl Source<'_, '_> {
    /// Keep the instances that can start up to the first item at or after the last
    /// start wanted.
    fn narrow(&mut self) {
        let last = self.pool.last();
        let start = match last {
            // A source that has failed needs no item of its own.
            Some(last) if !self.unfailing && self.fault.is_none() => {
                self.starts.range(last..).next().copied()
            }
            _ => last,
        };
        if let Some(start) = start {
            let last = start - self.segment.shift + self.segment.width;
            self.limit = self.limit.min(last + 1);
        }
    }
}

impl Collect for Source<'_, '_> {
    fn missing(&self) -> usize {
        usize::from(!self.done)
    }
    fn limit(&self) -> i64 {
        self.limit
    }
    fn fail(&mut self, first: i64, error: Error) -> Result<(), Error> {
        if self.fault.is_none() {
            self.fault = Some((first, error.clone()));
            self.narrow();
        }
        if self.on {
            Ok(())
        } else {
            Err(error)
        }
    }
    /// Never an item for the [`Search`], which so looks for one more instance.
    fn take(
        &mut self,
        t: i64,
        _: &View,
        ends: Ends<'_>,
        span: Span,
        work: &mut usize,
    ) -> Result<bool, Error> {
        self.done = t >= self.limit;
        if self.done || self.reading.replaced(t, work)? {
            return Ok(false);
        }
        let mut pay = || {
            *work = work.checked_sub(1).ok_or(Error::BudgetExceeded)?;
            effort::end();
            Ok(())
        };
        let shift = self.segment.shift;
        let (start, label) = if shift == 0 {
            (t, t)
        } else {
            pay()?;
            ends.shifted(t, shift)?
        };
        let view = &self.reading.view;
        if !(0..view.stop()).contains(&start) || (start, t) <= self.cursor {
            return Ok(false);
        }
        let mut end = start;
        if self.pool.form != Form::Starts {
            pay()?;
            // The length of a range replaces the periods of the master.
            let periods = ends.periods.filter(|_| self.segment.length.is_none());
            let ends = Ends { periods, ..ends };
            end = if ends.date && shift != 0 {
                ends.end_of_date(start, label, span)?
            } else {
                ends.end(start, span)?
            };
        }
        if view.meets(start, end) {
            self.pool.add(t, start, end);
            self.starts.insert(start);
            self.narrow();
            // The instances come in their order.
            self.done = t + 1 >= self.limit;
        }
        Ok(false)
    }
}

impl Series {
    /// A series of a plan compiled from a fragment, which keeps its zone, its
    /// policy and its length.
    pub fn builder(master: Plan) -> SeriesBuilder {
        SeriesBuilder {
            master: Some(master),
            cancelled: false,
            zone: None,
            zones: BTreeMap::new(),
            policy: super::PRE_TRANSITION,
            overrides: Vec::new(),
            given: 0,
            long: false,
        }
    }
    /// Overrides alone, such as one meeting of many that a person was invited to.
    /// Each is one occurrence.
    ///
    /// The first TZID has to be the name of `zone`: that of the first key with one, or
    /// else that of the first DTSTART or DTEND. Others are of
    /// [`with_zone`](SeriesBuilder::with_zone), as with a plan. A floating or DATE
    /// value is read in `zone`. If every value is in UTC, `zone` and `policy` are not
    /// used. Without a zone, any other value is [`Error::MissingZone`].
    pub fn without_master(zone: Option<Zone>, policy: Policy) -> SeriesBuilder {
        SeriesBuilder {
            master: None,
            cancelled: false,
            zone,
            zones: BTreeMap::new(),
            policy,
            overrides: Vec::new(),
            given: 0,
            long: false,
        }
    }
    /// The name and version of every zone snapshot that the series used: those
    /// of [`Plan::zone_versions`], or without a plan the zone of the series, and
    /// those that a DTSTART or DTEND of an override that counts names besides.
    /// A zone of [`with_zone`](SeriesBuilder::with_zone) that no such override
    /// names is not among them. They are in the order of the names, each once,
    /// and there are none for a series that is all in UTC. Store them beside
    /// persisted occurrences, pages and cursors, and recompute those when one
    /// changes.
    pub fn zone_versions(&self) -> Vec<(&str, &str)> {
        let master = self.master.iter().flat_map(Plan::zones);
        versions_of(master.chain(&self.zone).chain(&self.others))
    }
    /// The version of the zone snapshot, as [`Plan::snapshot`]. It names only the
    /// zone of the series, and is `None` for a series in UTC.
    /// [`zone_versions`](Self::zone_versions) has every zone that the answers
    /// depend on.
    pub fn snapshot(&self) -> Option<&str> {
        match &self.master {
            Some(plan) => plan.snapshot(),
            None => self.zone.as_ref().map(Zone::version),
        }
    }
    /// The first start strictly after the boundary.
    ///
    /// [`Next::KnownEmpty`] if no override is left and the plan has no rule and
    /// no date, or is cancelled. Otherwise [`Next::Exhausted`] after the last
    /// start.
    pub fn next(&self, after: impl IntoQueryTime, work: usize) -> Result<Next, Error> {
        self.from(after.into_query_time()?.floor.0 + 1, work)
    }
    /// The first start at or after the boundary.
    pub fn next_at_or_after(&self, t: impl IntoQueryTime, work: usize) -> Result<Next, Error> {
        self.from(t.into_query_time()?.ceil(), work)
    }
    /// Whether an item starts at exactly this time.
    pub fn matches(&self, t: impl IntoQueryTime, work: usize) -> Result<bool, Error> {
        let t = t.into_query_time()?;
        if t.subsec_nanos() != 0 {
            return Ok(false);
        }
        self.at(t.floor, work)
    }
    /// The first page of the starts in a half-open window, each once.
    pub fn between<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        limits: Limits,
    ) -> Result<Page, Error> {
        self.starts(spans::bounds(window)?, None, limits)
    }
    /// Continue a window strictly after `last`, as [`Plan::resume`].
    pub fn resume<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        last: Instant,
        limits: Limits,
    ) -> Result<Page, Error> {
        self.starts(spans::bounds(window)?, Some(last), limits)
    }
    /// The first page of the items that overlap a window, in the order of their
    /// starts and then of their keys. The meaning is that of
    /// [`Plan::overlapping`], by the start and the end of the item. Its key does
    /// not count.
    ///
    /// # Errors
    ///
    /// Those of [`Plan::overlapping`]. A local time that the policy rejects can
    /// only be one of the plan, which is searched up to its first instance at or
    /// after the last item that the page needs.
    ///
    /// The query costs what the plan spends and one unit for each override that
    /// it reads. Those that start in the window or before it, by no more than the
    /// longest override lasts, are read, and those whose key is among the
    /// instances searched. So is every override with a range. For each of them the
    /// plan is searched where its instances can start in the window, for one unit
    /// more for each instance that moves.
    pub fn overlapping<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        limits: Limits,
    ) -> Result<Spans, Error> {
        self.items(spans::bounds(window)?, None, limits)
    }
    /// Continue strictly after `last`, the start and the key from
    /// [`Spans::more`], with the same window. The pair can be any two instants,
    /// but is `Invalid` if the start is at or after the end of the window.
    pub fn resume_overlapping<T: IntoQueryTime>(
        &self,
        window: Range<T>,
        last: (Instant, Instant),
        limits: Limits,
    ) -> Result<Spans, Error> {
        self.items(spans::bounds(window)?, Some(last), limits)
    }
    /// The keys that are not the start of an instance of the plan, in ascending
    /// order. An override with such a key stands at its own time. An instance
    /// that an EXDATE removes is not one. Cancelled overrides count, and a
    /// cancelled plan is searched as any other. Without a plan every key is
    /// returned.
    ///
    /// Each key costs one unit of `work` and what [`Plan::matches`] costs there.
    ///
    /// # Errors
    ///
    /// Those of [`Plan::matches`] for the least key where it fails.
    pub fn unmatched(&self, mut work: usize) -> Result<Vec<Instant>, Error> {
        let mut found = Vec::new();
        for &key in &self.overrides.keys {
            work = work.checked_sub(1).ok_or(Error::BudgetExceeded)?;
            effort::end();
            let matched = match &self.master {
                Some(plan) => plan.0.holds(key, &mut work)?,
                None => false,
            };
            if !matched {
                found.push(Instant(key));
            }
        }
        Ok(found)
    }
}

// The public methods take any boundary, so the crate that calls them compiles
// them. These do not.
fn next(found: &[Occurrence]) -> Next {
    found
        .first()
        .map_or(Next::Exhausted, |item| Next::At(item.start()))
}

impl Series {
    /// The master, if its answers are those of the series.
    fn alone(&self) -> Option<&Plan> {
        self.master
            .as_ref()
            .filter(|_| self.overrides.keys.is_empty() && !self.cancelled)
    }
    /// The first `want` items of a window after a start and a key.
    fn search(
        &self,
        form: Form,
        window: Range<QueryTime>,
        last: Option<(i64, i64)>,
        want: usize,
        mut work: usize,
    ) -> Result<Vec<Occurrence>, Error> {
        if self.cancelled || window.start >= window.end {
            return Ok(Vec::new());
        }
        let reading = Reading::new(&self.overrides, form, window.clone(), last);
        if !self.overrides.ranges.is_empty() {
            return self.gather_ranges(reading, window, last, want, &mut work);
        }
        let merged = Merged {
            reading,
            items: Items::new(want),
        };
        // The one instance at the start of a cursor has that start as its key.
        let after = last.map(|(start, key)| Instant(start - i64::from(key < start)));
        self.gather(merged, View::new(window, after), &mut work)
    }
    /// Search what `view` leaves of the master, then take the overrides left.
    fn gather(
        &self,
        mut merged: Merged<'_>,
        view: Option<View>,
        work: &mut usize,
    ) -> Result<Vec<Occurrence>, Error> {
        if let (Some(plan), Some(view)) = (&self.master, view) {
            let ends = plan.ends();
            let span = ends.span_or_default(plan.length());
            let reach = match merged.reading.form {
                Form::Starts => 0,
                Form::Latest | Form::Items => ends.reach(span),
            };
            let least = view.least(reach);
            let mut search = Search::over(view, least, span, merged);
            plan.0.gather(&mut search, work)?;
            merged = search.items;
        }
        merged.merge((i64::MAX, i64::MAX), work)?;
        Ok(merged.items.into_vec())
    }
    /// The same for a series with ranges: the overrides first, and then each segment
    /// up to where it cannot change the answer.
    fn gather_ranges(
        &self,
        mut reading: Reading<'_>,
        window: Range<QueryTime>,
        last: Option<(i64, i64)>,
        want: usize,
        work: &mut usize,
    ) -> Result<Vec<Occurrence>, Error> {
        let form = reading.form;
        let stop = reading.view.stop();
        // A shift can send any range to the window, so all of them are read.
        for _ in &self.overrides.ranges {
            *work = work.checked_sub(1).ok_or(Error::BudgetExceeded)?;
            effort::end();
        }
        let mut pool = Pool {
            form,
            want,
            items: BTreeMap::new(),
            late: None,
        };
        while let Some(item) = reading.peek(work)? {
            if pool.last().is_some_and(|last| last < item.start) {
                break;
            }
            let end = match form {
                Form::Starts => item.start,
                Form::Latest | Form::Items => item.end,
            };
            pool.add(item.key, item.start, end);
            reading.next = reading.next.map(|next| next + 1);
        }
        let Some(plan) = &self.master else {
            return pool.into_vec();
        };
        let ends = plan.ends();
        let own = ends.span_or_default(plan.length());
        let unfailing = plan.0.unfailing();
        // With one kind of fault it does not matter which source has it.
        let policy = plan.0.policy;
        let on = policy.gap == Gap::Error && policy.overlap == Overlap::Error;
        // Each fault with the starts of its source, and the last start whose interval
        // ends before the rejected label.
        let mut faults = Vec::new();
        let first = self.overrides.between(-1, 0);
        for segment in core::iter::once(&first).chain(&self.overrides.segments) {
            let &Segment { shift, width, .. } = segment;
            let (span, reach) = segment.length.unwrap_or_else(|| (own, ends.reach(own)));
            let reach = if form == Form::Starts { 0 } else { reach };
            // Under a range, an instance of any key can start at the cursor.
            let passed = last.map(|(start, key)| match key {
                i64::MAX => start,
                _ if segment.after < 0 => start - i64::from(key < start),
                _ => start - 1,
            });
            let view = View {
                window: window.clone(),
                after: passed.map(Instant),
            };
            let least = (view.least(reach) - shift - width).max(0);
            let from = least.max(segment.after + 1);
            let to = segment.until.min(stop - shift + width);
            let mut source = Source {
                segment,
                reading: &mut reading,
                cursor: last.unwrap_or((-1, i64::MAX)),
                pool: &mut pool,
                starts: BTreeSet::new(),
                unfailing,
                limit: i64::MAX,
                done: false,
                fault: None,
                on,
            };
            source.narrow();
            if from >= to.min(source.limit) {
                continue;
            }
            source.reading.keys = segment.places.clone();
            // Without a search if every key here is after the first instance.
            source.reading.key = (from == segment.after + 1).then_some(segment.places.start);
            let view = View {
                window: Instant(from).into()..Instant(to).into(),
                after: None,
            };
            let mut search = Search::over(view, from, span, source);
            let found = plan.0.gather(&mut search, work);
            let Source { fault, starts, .. } = search.items;
            match (found, fault) {
                // A budget can run out behind a rejected label.
                (Err(Error::BudgetExceeded), _) => return Err(Error::BudgetExceeded),
                (_, Some((first, error))) => faults.push((first + shift - width, error, starts)),
                (found, None) => found?,
            }
        }
        let mut fault = Fault::default();
        for (label, error, starts) in faults {
            // The interval ends at the first item at or after the last start wanted.
            let last = pool.last().and_then(|last| starts.range(last..).next());
            if last.is_none_or(|&start| label < start) {
                fault.note(Err(error));
            }
        }
        fault.or(())?;
        pool.into_vec()
    }
    /// The first start at or after a second.
    fn from(&self, second: i64, mut work: usize) -> Result<Next, Error> {
        if let Some(plan) = self.alone() {
            return plan.0.successor(second, work);
        }
        let empty = self.master.as_ref().is_none_or(|plan| plan.0.known_empty());
        if self.cancelled || empty && self.overrides.live.is_empty() {
            return Ok(Next::KnownEmpty);
        }
        if second >= END {
            return Ok(Next::Exhausted);
        }
        let window = |from| Instant(from).into()..Instant(END).into();
        if !self.overrides.ranges.is_empty() {
            let found = self.search(Form::Starts, window(second), None, 1, work)?;
            return Ok(next(&found));
        }
        #[allow(unused_mut)]
        let mut merged = Merged {
            reading: Reading::new(&self.overrides, Form::Starts, window(second), None),
            items: Items::new(1),
        };
        #[allow(unused_mut)]
        let mut from = second;
        #[cfg(feature = "iana")]
        if let Some(plan) = &self.master {
            // One computation gives an instance. An override of it asks for the
            // instance after it.
            while let Some(reply) = plan.0.shortcut(from) {
                work = work.checked_sub(1).ok_or(Error::BudgetExceeded)?;
                effort::spend();
                let last = match reply {
                    Reply::At(t) if merged.reading.replaced(t, &mut work)? => {
                        from = t + 1;
                        continue;
                    }
                    Reply::At(t) => t,
                    Reply::Exhausted => END,
                    Reply::Fail(error) => return Err(error),
                };
                merged.merge((last, i64::MAX), &mut work)?;
                if last < END {
                    merged.push(last, last, last)?;
                }
                return Ok(next(&merged.items.into_vec()));
            }
        }
        let view = View::new(window(from), None);
        self.gather(merged, view, &mut work)
            .map(|found| next(&found))
    }
    fn at(&self, t: Instant, work: usize) -> Result<bool, Error> {
        match self.alone() {
            Some(plan) => plan.0.matches(t, work),
            None => Ok(self.first(t..Instant(t.0 + 1), work)?.is_some()),
        }
    }
    fn first(&self, window: Range<Instant>, work: usize) -> Result<Option<Instant>, Error> {
        let window = window.start.into()..window.end.into();
        let first = self.search(Form::Starts, window, None, 1, work)?;
        Ok(first.first().map(Occurrence::start))
    }
    fn starts(
        &self,
        window: Range<QueryTime>,
        last: Option<Instant>,
        limits: Limits,
    ) -> Result<Page, Error> {
        if let Some(plan) = self.alone() {
            return match last {
                None => plan.between(window, limits),
                Some(last) => plan.resume(window, last, limits),
            };
        }
        // Unlike in a query for items, a cursor is in the window.
        if last.is_some_and(|last| last.0 < window.start.ceil()) {
            return Err(Error::Invalid(Reason::Cursor));
        }
        spans::check(&window, last.map(|last| (last, last)), limits)?;
        let last = last.map(|last| (last.0, i64::MAX));
        let found = self.search(Form::Starts, window, last, limits.items + 1, limits.work)?;
        let page = Spans::new(found, limits);
        Ok(Page {
            items: page.items().iter().map(Occurrence::start).collect(),
            more: page.more().map(|(start, _)| start),
        })
    }
    fn items(
        &self,
        window: Range<QueryTime>,
        last: Option<(Instant, Instant)>,
        limits: Limits,
    ) -> Result<Spans, Error> {
        // A plan refuses a key that is not the start, and a series does not.
        let plain = last.is_none_or(|(start, key)| start == key);
        if let Some(plan) = self.alone().filter(|_| plain) {
            return spans::page(plan, window, last, limits);
        }
        spans::check(&window, last, limits)?;
        let last = last.map(|(start, key)| (start.0, key.0));
        let found = self.search(Form::Items, window, last, limits.items + 1, limits.work)?;
        Ok(Spans::new(found, limits))
    }
}

/// One occurrence for each start, with the latest end of the items there.
impl Occurrences for Series {
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        Series::next(self, after, work)
    }
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        Series::matches(self, t, work)
    }
    fn first_in(&self, window: Range<Instant>, work: usize) -> Result<Option<Instant>, Error> {
        match self.alone() {
            Some(plan) => plan.first_in_window(window, work),
            None => self.first(window, work),
        }
    }
    fn spans(
        &self,
        window: Range<QueryTime>,
        after: Option<Instant>,
        work: usize,
    ) -> Result<Option<(Instant, Option<Instant>)>, Error> {
        let last = after.map(|after| (after.0, i64::MAX));
        let found = self.search(Form::Latest, window, last, 1, work)?;
        Ok(found.first().map(spans::answer))
    }
}

#[cfg(test)]
#[path = "series_tests.rs"]
mod tests;
