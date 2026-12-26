//! Calendar files: the text of RFC 5545 as octets, read into the components
//! that belong together. See the repository's docs/icalendar.md, the profile.
//!
//! [`Stream::read`] finds content lines, parameters and components, and groups
//! those of one series to an [`Event`]. [`Event::compile`] evaluates its times
//! and rules. Each step has faults of its own, so an event without a
//! [fault](Event::fault) can still hold a date that does not exist.
//!
#![cfg_attr(feature = "iana", doc = "```")]
#![cfg_attr(not(feature = "iana"), doc = "```ignore")]
//! use occura::recurrence::ical::{Kind, Stream};
//! use occura::recurrence::{IanaZones, Instant, Limits, PRE_TRANSITION};
//!
//! let file = b"BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
//!     BEGIN:VEVENT\r\nUID:a@example.com\r\n\
//!     DTSTART;TZID=America/New_York:20240603T120000\r\nDURATION:PT1H\r\n\
//!     RRULE:FREQ=DAILY;COUNT=2\r\nEND:VEVENT\r\n\
//!     BEGIN:VEVENT\r\nUID:a@example.com\r\n\
//!     RECURRENCE-ID;TZID=America/New_York:20240604T120000\r\n\
//!     DTSTART;TZID=America/New_York:20240604T150000\r\nEND:VEVENT\r\n\
//!     BEGIN:VTODO\r\nUID:b@example.com\r\nRoom 4\r\nEND:VTODO\r\n\
//!     END:VCALENDAR\r\n";
//! let stream = Stream::read(file)?;
//! let events: Vec<_> = stream.events().collect();
//! assert_eq!(events[0].kind(), Kind::Event);
//! assert_eq!(events[0].uid(), Some("a@example.com"));
//!
//! let series = events[0].compile(&IanaZones, None, PRE_TRANSITION)?;
//! let june: (Instant, Instant) = ("20240601T000000Z".parse()?, "20240701T000000Z".parse()?);
//! let page = series.overlapping(june.0..june.1, Limits::default())?;
//! let starts: Vec<_> = page.items().iter().map(|item| item.start().to_string()).collect();
//! // The meeting of June 4 is at 15:00.
//! assert_eq!(starts, ["20240603T160000Z", "20240604T190000Z"]);
//!
//! // One bad line fails its own event and no other.
//! assert_eq!(events[1].fault().map(|fault| fault.line()), Some(16));
//! assert!(events[1].compile(&IanaZones, None, PRE_TRANSITION).is_err());
//! # Ok::<(), Box<dyn std::error::Error>>(())
//! ```
//!
//! No function here opens a file. The caller supplies the octets.
#![deny(
    clippy::arithmetic_side_effects,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]
// Everything outside this directory is named through `super`, and only what is
// public there: design/ical_outside.rs compiles these files as another crate.
use super::{Error, Instant, Policy, Reason, Series, Zone, Zones};
use alloc::{collections::BTreeMap, string::String, vec::Vec};
use core::fmt;

mod component;
mod event;
mod lines;
#[cfg(test)]
mod tests;
mod uids;
mod vtimezone;

/// An error and the content line where it was found.
///
/// The number is that of the physical line where the content line begins,
/// counted from 1.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Fault {
    error: Error,
    line: usize,
}

impl Fault {
    fn new(error: Error, line: usize) -> Self {
        Self { error, line }
    }
    pub fn error(&self) -> &Error {
        &self.error
    }
    pub fn line(&self) -> usize {
        self.line
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "line {}: {}", self.line, self.error)
    }
}

impl core::error::Error for Fault {}

/// The component that an [`Event`] is made of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Kind {
    /// VEVENT
    Event,
    /// VTODO
    Todo,
    /// VJOURNAL
    Journal,
}

/// What a calendar file holds: one [`Event`] for each series.
#[derive(Debug, Clone)]
pub struct Stream<'a> {
    /// The METHOD of each calendar object.
    methods: Vec<Option<String>>,
    rows: Vec<Row<'a>>,
    /// Every VTIMEZONE directly in an object, in order.
    definitions: Vec<vtimezone::Definition<'a>>,
}

#[derive(Debug, Clone)]
struct Row<'a> {
    kind: Kind,
    uid: Option<String>,
    /// Index into the methods.
    object: usize,
    components: Vec<Component<'a>>,
    fault: Option<Fault>,
}

impl<'a> Stream<'a> {
    /// Read a stream of one or more calendar objects.
    ///
    /// The input is octets and not text, since a folded line can break inside
    /// a UTF-8 sequence. Lines end with CRLF or LF.
    ///
    /// Reading takes time and memory linear in the input. The limits are
    /// 16,777,216 octets, 8 open components and 65,536 events. A component has
    /// at most 4,096 properties, a property at most 64 parameters, and the
    /// recurrence properties of a component make at most 65,536 octets.
    ///
    /// # Errors
    ///
    /// A fault of the stream: a limit of the stream, components that do not
    /// nest, or a bad property of a calendar object. A fault inside an event
    /// or beyond a limit of one component is [its own](Event::fault).
    pub fn read(input: &'a [u8]) -> Result<Self, Fault> {
        read_counted(input).0
    }

    /// The events, to-dos and journal entries, in the order in which the first
    /// component of each begins.
    pub fn events(&self) -> impl ExactSizeIterator<Item = Event<'_>> {
        self.rows.iter().map(|row| {
            let from = self.definitions.partition_point(|d| d.object < row.object);
            let to = self.definitions.partition_point(|d| d.object <= row.object);
            Event {
                row,
                method: self.methods.get(row.object).and_then(Option::as_deref),
                definitions: self.definitions.get(from..to).unwrap_or_default(),
            }
        })
    }
}

/// As [`Stream::read`], with the number of octets examined: each time that the
/// value of an octet of the input, or of a copy of one, is read. A failed read
/// has a count too.
pub(super) fn read_counted(input: &[u8]) -> (Result<Stream<'_>, Fault>, usize) {
    component::read(input)
}

/// The components of one calendar object with the same type and UID: an event
/// with its overrides, or a to-do or journal entry with its own.
#[derive(Debug, Clone, Copy)]
pub struct Event<'a> {
    row: &'a Row<'a>,
    method: Option<&'a str>,
    /// Those of its calendar object.
    definitions: &'a [vtimezone::Definition<'a>],
}

impl<'a> Event<'a> {
    pub fn kind(&self) -> Kind {
        self.row.kind
    }
    /// The decoded UID. `None` if it is missing or empty, if two lines give
    /// different ones, or if a line has a fault. Such a component is an event of
    /// its own: a series like any other if its UID is only missing or empty and it
    /// has no RECURRENCE-ID, and with a fault otherwise.
    pub fn uid(&self) -> Option<&'a str> {
        self.row.uid.as_deref()
    }
    /// The METHOD of the calendar object, as written. An object that has one is
    /// a message about an event and not a stored event. It changes nothing in
    /// how the event is read.
    pub fn method(&self) -> Option<&'a str> {
        self.method
    }
    /// The number of the BEGIN line of the first component.
    pub fn line(&self) -> usize {
        self.row
            .components
            .first()
            .map_or(0, |component| component.line)
    }
    /// The first fault that shows in the lines, before any date, rule or zone is
    /// looked at. A bad parameter of an override is not among them: the
    /// profile reports it after the faults of the event that it changes.
    pub fn fault(&self) -> Option<&'a Fault> {
        self.row.fault.as_ref()
    }
    /// The zone that the calendar object of this event defines for a TZID, by
    /// its VTIMEZONE components. `None` if none of them has that name, which is
    /// compared exactly and decoded.
    ///
    /// The name of the zone is the TZID. Its [version](Zone::version) is a hash
    /// of its offsets, so definitions with the same offsets at all times have
    /// one version. A bundled zone with the same name has no part in it.
    ///
    /// Several definitions of the name are read in the order of the file. Each
    /// after the first is compared with the first, as read: they are equal if
    /// their observances are, one by one in order, by DTSTART, both offsets, the
    /// set of the RDATE values and the parts of the RRULE. Names of observances
    /// and the order of their lines do not count. If all are equal, the first is
    /// used. Definitions that differ are a fault, also if they give one zone.
    ///
    /// Each call reads the definition and expands its rules through the year
    /// 9999, so keep the zone. One definition has at most 1,024 observances and
    /// 65,536 onsets, and its rules at most 1,000,000 periods. With BYSETPOS a
    /// period counts once for each label that it can have. The periods also hold
    /// at most 16,000,000 days: a period of a yearly rule counts 366, of a
    /// monthly one 31, of a weekly one 7 and of any other one.
    ///
    /// ```
    /// use occura::recurrence::ical::Stream;
    ///
    /// let file = b"BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
    ///     BEGIN:VTIMEZONE\r\nTZID:Depot\r\nBEGIN:STANDARD\r\n\
    ///     DTSTART:20240101T000000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0100\r\n\
    ///     END:STANDARD\r\nEND:VTIMEZONE\r\n\
    ///     BEGIN:VEVENT\r\nUID:a@example.com\r\n\
    ///     DTSTART;TZID=Depot:20240603T160000\r\nEND:VEVENT\r\n\
    ///     END:VCALENDAR\r\n";
    /// let stream = Stream::read(file)?;
    /// let event = stream.events().next().unwrap();
    /// let zone = event.defined_zone("Depot")?.unwrap();
    /// assert_eq!(zone.version(), "vtimezone-738d78024b6d673c");
    /// assert!(event.defined_zone("Annex")?.is_none());
    /// # Ok::<(), occura::recurrence::ical::Fault>(())
    /// ```
    ///
    /// # Errors
    ///
    /// The first fault of the definitions of the name, in one of their lines.
    /// `Invalid(IcalConflict)` in the BEGIN line of a definition that differs from
    /// the first.
    pub fn defined_zone(&self, tzid: &str) -> Result<Option<Zone>, Fault> {
        vtimezone::zone(self.definitions, tzid)
    }
    /// The series of this event: its master with the changed and cancelled
    /// instances. The master is the component without a RECURRENCE-ID. Without
    /// one, each override is an occurrence.
    ///
    /// * `zones` gives the zone of a TZID, such as `IanaZones` for the bundled
    ///   data, or a closure. It is asked at most once for each name that
    ///   the event has, by the decoded name. The
    ///   name of the zone can be another one. A VTIMEZONE of the file is not
    ///   used: see [`compile_with`](Self::compile_with).
    /// * `projection` is the zone of times without a TZID and of dates. An event
    ///   that has them is `MissingZone` without it.
    /// * `policy` applies to every local time.
    ///   [`PRE_TRANSITION`](super::PRE_TRANSITION) is the rule of RFC 5545.
    ///
    /// The end of a to-do is its DUE. One without DTSTART has no occurrences, and
    /// neither has a cancelled event. An event of a message, with a
    /// [METHOD](Self::method), is compiled as any other.
    ///
    /// The instances of the rule are not searched here.
    /// [`Series::unmatched`] finds the overrides of no instance. The time is
    /// linear in the lines of the event. For a master with a rule it also
    /// searches the one period that holds DTSTART. A caller bounds the time by
    /// the number of events it compiles, one call for each.
    ///
    /// # Errors
    ///
    /// The first fault of the event, in the order of `docs/icalendar.md`, and
    /// first that of [`fault`](Self::fault). It names the line of the property
    /// or the BEGIN line of its component. No fault of an event affects another
    /// one. Some are:
    ///
    /// * [`Error::MissingZone`] for a TZID that `zones` does not know
    /// * [`Error::Unsupported`] with
    ///   [`Reason::MixedTimeBases`] for a key in another zone than the
    ///   series, a floating time beside another kind, and other
    ///   mixtures that `docs/rfc5545.md` lists.
    ///   The end of an event, and a changed instance, can be in another zone
    /// * [`Error::Unsupported`] with [`Reason::Parameter`] for an override with
    ///   `RANGE=THISANDPRIOR`, which RFC 5545 deprecates
    /// * [`Error::Invalid`] with [`Reason::Tzid`] for a zone from `zones` whose
    ///   name has a quote or a control character other than HTAB, or that has
    ///   the name of another zone of the event but not its version
    /// * [`Error::InputLimit`] for more than 65,536 overrides, or if the
    ///   recurrence properties of the master, or the times of one override, take
    ///   more than 65,536 octets with the name of the zone in the place of the
    ///   TZID
    pub fn compile(
        &self,
        zones: &dyn Zones,
        projection: Option<&Zone>,
        policy: Policy,
    ) -> Result<Series, Fault> {
        self.compile_with(
            &mut FileZones::new(Mode::ResolverOnly, zones),
            projection,
            policy,
        )
    }
    /// As [`compile`](Self::compile), with the zones that the file defines, as the
    /// [`Mode`] of `zones` says. Floating times and dates take none of them.
    ///
    /// An event is linear in its lines here too. The first one that asks for a
    /// definition also pays for it, see [`FileZones`].
    ///
    /// # Errors
    ///
    /// Those of [`compile`](Self::compile), or the fault of the definition that
    /// the event asks for. It names a line of the definition, and every event that
    /// asks for it has the same one.
    pub fn compile_with(
        &self,
        zones: &mut FileZones<'a>,
        projection: Option<&Zone>,
        policy: Policy,
    ) -> Result<Series, Fault> {
        event::compile(self, zones, projection, policy).0
    }
    /// The components in the order of the stream.
    pub fn components(&self) -> impl ExactSizeIterator<Item = &'a Component<'a>> {
        self.row.components.iter()
    }
}

/// Which zone the TZID of an event names, if its file can define one: a mode for
/// [`FileZones`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum Mode {
    /// That of the resolver. The file defines nothing.
    #[default]
    ResolverOnly,
    /// That of the resolver, and if it is [`Error::MissingZone`] there, that of
    /// the file. Any other error of the resolver is final.
    UnknownNames,
    /// That of the file, and if it does not define the name, that of the
    /// resolver.
    Always,
}

/// The zones for the events of a file: those of a resolver, and those that the
/// VTIMEZONE components of the file define, as a [`Mode`] says.
///
/// It keeps the zone, or the fault, of each definition that an event asked for,
/// by its calendar object and its name. Use one for all events, so that no
/// definition is built twice. It can serve the events of several streams.
///
/// An ordinary definition takes milliseconds to build. One of a few lines can take
/// a good part of a second, or a megabyte to keep. A file can hold thousands of
/// them, and each call of [`compile_with`](Event::compile_with) builds at most one for
/// each TZID that its event names.
/// For files that are not trusted, set [an allowance](Self::with_allowance). Or bound
/// the time and the number of calls, and take a new `FileZones` now and then to free
/// the memory.
///
/// ```
/// use occura::recurrence::ical::{FileZones, Mode, Stream};
/// use occura::recurrence::{Error, Instant, Limits, Next, Zone, PRE_TRANSITION};
///
/// let file = b"BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
///     BEGIN:VTIMEZONE\r\nTZID:Depot\r\nBEGIN:STANDARD\r\n\
///     DTSTART:20240101T000000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0100\r\n\
///     END:STANDARD\r\nEND:VTIMEZONE\r\n\
///     BEGIN:VEVENT\r\nUID:a@example.com\r\n\
///     DTSTART;TZID=Depot:20240603T160000\r\nEND:VEVENT\r\n\
///     END:VCALENDAR\r\n";
/// let stream = Stream::read(file)?;
/// // `IanaZones` is a resolver for the names of the IANA data.
/// let resolver = |_: &str| Err::<Zone, _>(Error::MissingZone);
/// let mut zones = FileZones::new(Mode::UnknownNames, &resolver);
/// for event in stream.events() {
///     let series = event.compile_with(&mut zones, None, PRE_TRANSITION)?;
///     let after: Instant = "20240101T000000Z".parse()?;
///     let start = series.next(after, Limits::default().work)?;
///     assert_eq!(start, Next::At("20240603T150000Z".parse()?));
/// }
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub struct FileZones<'a> {
    mode: Mode,
    zones: &'a dyn Zones,
    /// Those of a calendar object, by the address of its definitions. They are
    /// borrowed as long as this is, so no others can take their place.
    objects: BTreeMap<*const vtimezone::Definition<'a>, vtimezone::Defined<'a>>,
    built: vtimezone::Built<'a>,
    work: vtimezone::Work,
}

impl<'a> FileZones<'a> {
    /// Without a bound on the work of all definitions together.
    pub fn new(mode: Mode, zones: &'a dyn Zones) -> Self {
        Self::with_allowance(mode, zones, u64::MAX)
    }
    /// With a bound on the work of all definitions together, in the units that
    /// `docs/icalendar.md` defines. One takes about 10 nanoseconds. A definition
    /// with two yearly rules that have no end takes some 470,000 units, and one
    /// that makes `n` changes of offset at least 14 `n`, which bounds the memory.
    ///
    /// A definition that needs more than what is left has no zone, and takes what
    /// is left. It is [`Error::InputLimit`] at its BEGIN line for every event that
    /// asks for it, and so is each one that an event asks for later. Zones that
    /// were built before are still given, also for a definition with the same
    /// octets in another object, and events that need none are not affected.
    ///
    /// Work is counted and no clock is read, so the same events in the same order
    /// have the same answers. In another order they can have others.
    pub fn with_allowance(mode: Mode, zones: &'a dyn Zones, units: u64) -> Self {
        Self {
            mode,
            zones,
            objects: BTreeMap::new(),
            built: BTreeMap::new(),
            work: vtimezone::Work::new(units.try_into().unwrap_or(i64::MAX)),
        }
    }
    /// The zone of a name for an event of the object with these definitions. An
    /// error of the resolver, or that there is no zone, is a fault of `line`.
    fn zone(
        &mut self,
        definitions: &'a [vtimezone::Definition<'a>],
        name: &str,
        line: usize,
    ) -> Result<Zone, Fault> {
        let here = |error| Fault::new(error, line);
        match self.mode {
            Mode::ResolverOnly => self.zones.zone(name).map_err(here),
            Mode::UnknownNames => match self.zones.zone(name) {
                Err(Error::MissingZone) => self
                    .defined(definitions, name)?
                    .ok_or_else(|| here(Error::MissingZone)),
                answer => answer.map_err(here),
            },
            Mode::Always => match self.defined(definitions, name)? {
                Some(zone) => Ok(zone),
                None => self.zones.zone(name).map_err(here),
            },
        }
    }
    fn defined(
        &mut self,
        definitions: &'a [vtimezone::Definition<'a>],
        name: &str,
    ) -> Result<Option<Zone>, Fault> {
        if definitions.is_empty() {
            return Ok(None);
        }
        let work = &mut self.work;
        let object = self.objects.entry(definitions.as_ptr());
        object
            .or_insert_with(|| vtimezone::Defined::new(definitions, work))
            .zone(name, &mut self.built, work)
    }
}

impl fmt::Debug for FileZones<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut shown = f.debug_struct("FileZones");
        shown.field("mode", &self.mode).finish_non_exhaustive()
    }
}

/// One VEVENT, VTODO or VJOURNAL.
#[derive(Debug, Clone)]
pub struct Component<'a> {
    line: usize,
    /// From its BEGIN line to its END line, both included.
    octets: &'a [u8],
    /// Every line there is UTF-8.
    text: bool,
    /// It has a line named RECURRENCE-ID.
    overriding: bool,
    /// It has a line named DTSTART, RRULE, RDATE, EXDATE or EXRULE.
    dated: bool,
    /// The octets of its fragment, if it is a master.
    fragment: usize,
    fault: Option<Fault>,
}

impl<'a> Component<'a> {
    /// The number of its BEGIN line.
    pub fn line(&self) -> usize {
        self.line
    }
    /// The content lines from its BEGIN to its END, both included, with those
    /// of the components inside it and without empty ones. They are unfolded
    /// and otherwise as written.
    ///
    /// `None` if one of them is not UTF-8. The event then has a
    /// [fault](Event::fault). Its other components give their lines.
    pub fn lines(&self) -> Option<Lines<'a>> {
        self.text.then(|| Lines {
            lexer: lines::Lexer::new(self.octets, self.line),
        })
    }
}

/// The content lines of a [`Component`].
#[derive(Debug, Clone)]
pub struct Lines<'a> {
    lexer: lines::Lexer<'a>,
}

/// One content line.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct Line {
    number: usize,
    text: String,
}

impl Line {
    /// The number of the physical line where it begins, counted from 1.
    pub fn number(&self) -> usize {
        self.number
    }
    pub fn text(&self) -> &str {
        &self.text
    }
}
