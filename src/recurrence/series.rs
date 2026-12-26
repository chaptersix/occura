//! A plan with replaced and cancelled instances. See "Overrides" in
//! docs/rfc5545.md and "A series and its overrides" in docs/engine.md.
use super::{
    calendar::END,
    content, date,
    length::{self, Ends, Length, Span},
    query::effort,
    spans::{self, Collect, Items, Search, View},
    unfold, Basis, Error, Instant, IntoQueryTime, Limits, Next, Occurrence, Occurrences, Page,
    Parameters, Plan, Policy, QueryTime, Reason, Spans, Zone,
};
use alloc::{collections::BTreeSet, string::String, vec::Vec};
use core::ops::Range;

#[cfg(feature = "iana")]
use super::transition::Reply;

/// The most overrides of one series.
const MOST: usize = 65_536;
/// The most bytes of one override, as of a fragment.
const MOST_BYTES: usize = 65_536;

/// A [`Plan`] with single instances replaced or cancelled: an event of a
/// calendar with its overrides, the components that have a RECURRENCE-ID.
///
/// An override names the instance it replaces by its original start, the key.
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
}

/// The parts of a [`Series`], from [`Series::builder`] or
/// [`Series::without_master`]. Nothing is checked before
/// [`build`](Self::build).
#[derive(Debug, Clone)]
pub struct SeriesBuilder {
    master: Option<Plan>,
    cancelled: bool,
    zone: Option<Zone>,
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
    /// * DTEND or DURATION give the length. Without them an override with a
    ///   DTSTART has length zero, or one day for a DATE, and one without a
    ///   DTSTART the length that the instance has in the plan.
    /// * `STATUS:CANCELLED` removes the instance. DTSTART, DTEND and DURATION
    ///   are then not read. Another STATUS has no effect.
    /// * SEQUENCE and DTSTAMP choose between overrides with one key: the higher
    ///   SEQUENCE counts, then the later DTSTAMP, then the last one given.
    ///
    /// RRULE, RDATE, EXDATE and EXRULE are refused. Any other property, such as
    /// SUMMARY, is ignored.
    pub fn with_override(mut self, properties: &str) -> Self {
        self.given = self.given.saturating_add(1);
        self.long |= properties.len() > MOST_BYTES;
        // A series that is refused needs no more of them.
        if self.given <= MOST && !self.long {
            self.overrides.push(properties.into());
        }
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
    ///   basis or a TZID other than that of the plan
    /// * [`Error::Unsupported`] with
    ///   [`Reason::Parameter`](super::Reason::Parameter) for a RECURRENCE-ID with
    ///   `RANGE=THISANDFUTURE`, which is not implemented, or `THISANDPRIOR`
    /// * [`Error::MissingTime`] and [`Error::RepeatedTime`] for a date that the
    ///   policy rejects. Any other date has one instant, also if the policy
    ///   skips it or gives it two in a rule.
    pub fn build(self) -> Result<Series, Error> {
        if self.given > MOST || self.long {
            return Err(Error::InputLimit);
        }
        let texts: Vec<_> = self.overrides.iter().map(|text| unfold(text)).collect();
        let mut reader = Reader::new(self.master.as_ref(), self.zone.as_ref(), self.policy);
        let mut given = Vec::with_capacity(texts.len());
        for text in &texts {
            let lines = Lines::read(text)?;
            given.push((reader.identify(&lines)?, lines));
        }
        // The last one of each key counts.
        let mut order: Vec<_> = (0..given.len()).collect();
        order.sort_unstable_by_key(|&i| (given[i].0.key, given[i].0.revision, i));
        let mut overrides = Overrides::default();
        let mut places = alloc::vec![None; given.len()];
        for (n, &i) in order.iter().enumerate() {
            let key = given[i].0.key;
            if order
                .get(n + 1)
                .is_none_or(|&next| given[next].0.key != key)
            {
                places[i] = Some(overrides.keys.len());
                overrides.keys.push(key);
            }
        }
        let mut times = Vec::new();
        for ((known, lines), place) in given.iter().zip(places) {
            if let (Some(place), false) = (place, known.cancelled) {
                times.push((place, reader.time(known, lines)?));
            }
        }
        // Now the zone of the series is known, which the days of a length need.
        for (place, time) in times {
            let end = reader.end(&time)?;
            overrides.longest = overrides.longest.max(end - time.start);
            overrides.live.push(Live {
                start: time.start,
                key: overrides.keys[place],
                end,
                place,
            });
        }
        overrides.live.sort_unstable();
        let zoned = reader.found.is_some();
        Ok(Series {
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
    /// The one value of a property, if it is there.
    fn one(&self, name: Name) -> Result<Option<(Option<&'a str>, &'a str)>, Error> {
        let mut lines = self.of(name);
        let first = lines.next();
        match lines.next() {
            None => Ok(first),
            Some(_) => Err(Error::Invalid(Reason::Property)),
        }
    }
}

/// A date of an override: its basis, and its label or its instant in UTC.
type Written = (Basis, i64);

/// The parameters of each line and then its value.
fn dates<'a>(
    lines: impl Iterator<Item = (Option<&'a str>, &'a str)>,
) -> Result<Vec<Written>, Error> {
    let refused = |_: &str, _: &str| Err(Error::Unsupported(Reason::Parameter));
    let read = |(parameters, value)| Ok((Parameters::read(parameters, false, refused)?, value));
    let lines: Vec<_> = lines.map(read).collect::<Result<_, Error>>()?;
    lines.into_iter().map(dated).collect()
}
fn dated((parameters, value): (Parameters<'_>, &str)) -> Result<Written, Error> {
    date(value, parameters.is_date, parameters.tz)
}

/// What the first pass over the overrides finds of one.
struct Known {
    key: i64,
    /// The date that a DATE key writes.
    date: i64,
    /// SEQUENCE and DTSTAMP, which a missing one precedes.
    revision: (u32, Option<i64>),
    cancelled: bool,
}

/// When an override takes place.
struct Time {
    start: i64,
    /// The date that a DATE start writes.
    date: i64,
    length: Lasting,
}
enum Lasting {
    Span(Span),
    /// That of the instance in the master.
    Master,
}

/// Checks the overrides in the order of "Building a series" in docs/rfc5545.md.
struct Reader<'a> {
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
    fn new(master: Option<&'a Plan>, zone: Option<&'a Zone>, policy: Policy) -> Self {
        let basis = master.map(|plan| plan.0.schedule.basis.clone());
        Self {
            master,
            found: basis,
            utc: false,
            zone,
            policy,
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
    /// The one instant of a date.
    fn instant(&self, (basis, t): &Written) -> Result<i64, Error> {
        match basis {
            Basis::Utc => Ok(*t),
            _ => self.ends().written(*t),
        }
    }
    /// Step 3: the key and what else identifies the override.
    fn identify(&mut self, lines: &Lines<'_>) -> Result<Known, Error> {
        let mut range = None;
        let mut keys = Vec::new();
        for (parameters, value) in lines.of(Name::Key) {
            let other = |name: &str, value| match name {
                "RANGE" if range.is_none() => {
                    range = Some(value);
                    Ok(())
                }
                "RANGE" => Err(Error::Invalid(Reason::DuplicateParameter)),
                _ => Err(Error::Unsupported(Reason::Parameter)),
            };
            keys.push((Parameters::read(parameters, false, other)?, value));
        }
        match range.map(str::to_ascii_uppercase).as_deref() {
            None => (),
            // The first is not implemented, and the second is deprecated.
            Some("THISANDFUTURE" | "THISANDPRIOR") => {
                return Err(Error::Unsupported(Reason::Parameter));
            }
            Some(_) => return Err(Error::Invalid(Reason::Parameter)),
        }
        if lines.of(Name::Rule).next().is_some() {
            return Err(Error::Unsupported(Reason::Property));
        }
        let keys = keys.into_iter().map(dated).collect::<Result<Vec<_>, _>>()?;
        for (basis, _) in &keys {
            self.agree(basis)?;
        }
        let [written] = &keys[..] else {
            return Err(Error::Invalid(Reason::Property));
        };
        let key = self.instant(written)?;
        let status = lines.one(Name::Status)?;
        let sequence = sequence(lines)?;
        let stamps = dates(lines.of(Name::Stamp))?;
        if stamps.iter().any(|stamp| stamp.0 != Basis::Utc) {
            return Err(Error::Unsupported(Reason::ExpectedUtc));
        }
        lines.one(Name::Stamp)?;
        Ok(Known {
            key,
            date: written.1,
            revision: (sequence, stamps.first().map(|stamp| stamp.1)),
            cancelled: status.is_some_and(|(_, value)| value.eq_ignore_ascii_case("CANCELLED")),
        })
    }
    /// Step 5: the start and the length of an override that counts.
    fn time(&mut self, known: &Known, lines: &Lines<'_>) -> Result<Time, Error> {
        let starts = dates(lines.of(Name::Start))?;
        for (basis, _) in &starts {
            self.agree(basis)?;
        }
        if starts.len() > 1 {
            return Err(Error::Invalid(Reason::DuplicateStart));
        }
        let start = starts.first();
        let ends = dates(lines.of(Name::End))?;
        for (basis, _) in &ends {
            // Both in UTC or neither, whatever the zone.
            if start.is_some_and(|start| (start.0 == Basis::Utc) != (*basis == Basis::Utc)) {
                return Err(Error::Unsupported(Reason::MixedTimeBases));
            }
            self.agree(basis)?;
        }
        if ends.len() > 1 {
            return Err(Error::Invalid(Reason::DuplicateEnd));
        }
        let end = ends.first();
        let duration = duration(lines)?;
        if end.is_some() && duration.is_some() {
            return Err(Error::Invalid(Reason::EndWithDuration));
        }
        let is_date = self.ends().date;
        if is_date && duration.is_some_and(|(_, timed)| timed) {
            return Err(Error::Invalid(Reason::DateLength));
        }
        let (at, date) = match start {
            Some(start) => (self.instant(start)?, start.1),
            None => (known.key, known.date),
        };
        let length = match (end, duration) {
            (Some(end), _) => {
                // A DATE counts days between the dates written.
                let (from, to) = if is_date {
                    (date, end.1)
                } else {
                    (at, self.instant(end)?)
                };
                if to <= from {
                    return Err(Error::Invalid(Reason::EndNotLater));
                }
                Lasting::Span(Span::between(from, to, is_date))
            }
            (None, Some((length, _))) => Lasting::Span(length.span()?),
            (None, None) if start.is_none() => Lasting::Master,
            (None, None) => Lasting::Span(self.ends().span_or_default(None)),
        };
        Ok(Time {
            start: at,
            date,
            length,
        })
    }
    /// The end, which can be after the last supported instant.
    fn end(&self, time: &Time) -> Result<i64, Error> {
        let (ends, span) = match (&time.length, self.master) {
            (&Lasting::Span(span), _) => (self.ends(), span),
            // An instance can be a period, which has an end of its own.
            (Lasting::Master, Some(plan)) => {
                (plan.ends(), plan.ends().span_or_default(plan.length()))
            }
            (Lasting::Master, None) => (self.ends(), self.ends().span_or_default(None)),
        };
        if ends.date {
            ends.end_of_date(time.start, time.date, span)
        } else {
            ends.end(time.start, span)
        }
    }
}

/// SEQUENCE, or 0 without one.
fn sequence(lines: &Lines<'_>) -> Result<u32, Error> {
    if lines.of(Name::Sequence).any(|line| line.0.is_some()) {
        return Err(Error::Unsupported(Reason::Parameter));
    }
    let values = lines.of(Name::Sequence).map(|(_, value)| number(value));
    let first = values.collect::<Result<Vec<_>, _>>()?.first().copied();
    lines.one(Name::Sequence)?;
    Ok(first.unwrap_or(0))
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

/// The value of DURATION, whose sign and size come after a second one.
fn duration(lines: &Lines<'_>) -> Result<Option<(Length, bool)>, Error> {
    if lines.of(Name::Duration).any(|line| line.0.is_some()) {
        return Err(Error::Unsupported(Reason::Parameter));
    }
    let syntax = Err(Error::Invalid(Reason::DurationSyntax));
    let mut found = None;
    let mut twice = false;
    for (_, value) in lines.of(Name::Duration) {
        let length = length::parse(value);
        if length == syntax {
            return syntax.map(Some);
        }
        twice |= found.replace(length).is_some();
    }
    if twice {
        return Err(Error::Invalid(Reason::DuplicateDuration));
    }
    found.transpose()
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

/// The items of an answer, from the overrides and from the instances of the
/// master that a [`Search`] finds.
struct Merged<'a> {
    overrides: &'a Overrides,
    form: Form,
    items: Items,
    /// Only what overlaps this window, which has no cursor.
    view: View,
    /// The overrides after this start and key are left.
    after: (i64, i64),
    /// The next one of them, once it was looked for.
    next: Option<usize>,
    /// The first key at or after the last instance, once one was looked for.
    key: Option<usize>,
    /// The places of the overrides read so far. A second reading is free.
    read: BTreeSet<usize>,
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

/// Pay for the override at a place, unless this query has read it.
fn examine(read: &mut BTreeSet<usize>, place: usize, work: &mut usize) -> Result<(), Error> {
    if !read.contains(&place) {
        *work = work.checked_sub(1).ok_or(Error::BudgetExceeded)?;
        effort::end();
        read.insert(place);
    }
    Ok(())
}

impl<'a> Merged<'a> {
    fn new(
        overrides: &'a Overrides,
        form: Form,
        window: Range<QueryTime>,
        last: Option<(i64, i64)>,
        want: usize,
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
            items: Items::new(want),
            view,
            after: last.map_or(least, |last| last.max(least)),
            next: None,
            key: None,
            read: BTreeSet::new(),
        }
    }
    /// The next override that is an item.
    fn peek(&mut self, work: &mut usize) -> Result<Option<Live>, Error> {
        let live = &self.overrides.live;
        let mut next = match self.next {
            Some(next) => next,
            None => partition(live.len(), |i| {
                examine(&mut self.read, live[i].place, work)?;
                Ok((live[i].start, live[i].key) <= self.after)
            })?,
        };
        let found = loop {
            let Some(item) = live.get(next) else {
                break None;
            };
            examine(&mut self.read, item.place, work)?;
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
    /// Take the overrides that are items up to this start and key, as far as
    /// more are wanted.
    fn merge(&mut self, last: (i64, i64), work: &mut usize) -> Result<(), Error> {
        // The latest end can be that of a further item.
        while self.items.missing() > 0 || self.form == Form::Latest {
            let Some(item) = self
                .peek(work)?
                .filter(|item| (item.start, item.key) <= last)
            else {
                break;
            };
            // A query for starts reports no end, so none can fail it.
            let end = match self.form {
                Form::Starts => item.start,
                Form::Latest | Form::Items => item.end,
            };
            if !self.push(item.key, item.start, end)? {
                break;
            }
            self.next = self.next.map(|next| next + 1);
        }
        Ok(())
    }
    /// Add an item in order. False if it is not wanted.
    ///
    /// An end that cannot be reported fails here. The master has been searched up
    /// to an instance at or after this item, so its faults came first.
    fn push(&mut self, key: i64, start: i64, end: i64) -> Result<bool, Error> {
        if self.form != Form::Items {
            if let Some(last) = self.items.last_mut().filter(|last| last.is_at(start)) {
                last.extend(end);
                return Ok(true);
            }
        }
        if self.items.missing() == 0 {
            return Ok(false);
        }
        let key = if self.form == Form::Items { key } else { start };
        self.items.push_as(key, start, end)?;
        Ok(true)
    }
    /// Whether the instance at `start` has an override. Later calls have later
    /// starts.
    fn replaced(&mut self, start: i64, work: &mut usize) -> Result<bool, Error> {
        let keys = &self.overrides.keys;
        let mut key = match self.key {
            Some(key) => key,
            None => partition(keys.len(), |i| {
                examine(&mut self.read, i, work)?;
                Ok(keys[i] < start)
            })?,
        };
        while key < keys.len() {
            examine(&mut self.read, key, work)?;
            if keys[key] >= start {
                break;
            }
            key += 1;
        }
        self.key = Some(key);
        Ok(keys.get(key) == Some(&start))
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
        if self.replaced(start, work)? {
            return Ok(false);
        }
        let mut end = start;
        if self.form != Form::Starts {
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

impl Series {
    /// A series of a plan compiled from a fragment, which keeps its zone, its
    /// policy and its length.
    pub fn builder(master: Plan) -> SeriesBuilder {
        SeriesBuilder {
            master: Some(master),
            cancelled: false,
            zone: None,
            policy: super::PRE_TRANSITION,
            overrides: Vec::new(),
            given: 0,
            long: false,
        }
    }
    /// Overrides alone, such as one meeting of many that a person was invited to.
    /// Each is one occurrence.
    ///
    /// A TZID in an override has to be the name of `zone`, and a floating or DATE
    /// value is read in it. If every value is in UTC, `zone` and `policy` are not
    /// used. Without a zone, any other value is [`Error::MissingZone`].
    pub fn without_master(zone: Option<Zone>, policy: Policy) -> SeriesBuilder {
        SeriesBuilder {
            master: None,
            cancelled: false,
            zone,
            policy,
            overrides: Vec::new(),
            given: 0,
            long: false,
        }
    }
    /// The version of the zone snapshot, as [`Plan::snapshot`].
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
    /// instances searched.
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
        let merged = Merged::new(&self.overrides, form, window.clone(), last, want);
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
            let reach = match merged.form {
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
        #[allow(unused_mut)]
        let mut merged = Merged::new(&self.overrides, Form::Starts, window(second), None, 1);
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
                    Reply::At(t) if merged.replaced(t, &mut work)? => {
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
