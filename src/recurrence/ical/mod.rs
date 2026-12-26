//! Calendar files: the text of RFC 5545 as octets, read into the components
//! that belong together. See the repository's docs/icalendar.md, the profile.
//!
//! This is the first part of the reader. It finds content lines, parameters,
//! components and the faults of each, and groups the components of one series.
//! The times and rules in them are not evaluated yet: an [`Event`] without a
//! [fault](Event::fault) can still hold a date that does not exist.
//!
//! ```
//! use occura::recurrence::ical::{Kind, Stream};
//!
//! let file = b"BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
//!     BEGIN:VEVENT\r\nUID:a@example.com\r\nDTSTART:20240603T160000Z\r\nEND:VEVENT\r\n\
//!     BEGIN:VTODO\r\nUID:b@example.com\r\nRoom 4\r\nEND:VTODO\r\n\
//!     END:VCALENDAR\r\n";
//! let stream = Stream::read(file)?;
//! let events: Vec<_> = stream.events().collect();
//! assert_eq!(events[0].kind(), Kind::Event);
//! assert_eq!(events[0].uid(), Some("a@example.com"));
//! assert!(events[0].fault().is_none());
//! // One bad line fails its own series and no other.
//! assert_eq!(events[1].fault().map(|fault| fault.line()), Some(9));
//! # Ok::<(), occura::recurrence::ical::Fault>(())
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
use super::{Error, Policy, Reason, Series, Zone, Zones};
use alloc::{string::String, vec::Vec};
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
    /// The decoded UID. `None` if it is missing, empty, repeated or in a line
    /// with a fault. Such a component is an event of its own, with a fault.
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
    /// The series of this event.
    pub fn compile(
        &self,
        zones: &dyn Zones,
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
