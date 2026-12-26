use crate::{Batch, Handle, NamedPolicy, Stop};
use alloc::{borrow::ToOwned, collections::BTreeMap, string::String, vec::Vec};
use core::cell::RefCell;
use occura::recurrence::ical::{Fault, Kind, Stream};
use occura::recurrence::{Error, IanaZone, Zone, PRE_TRANSITION};

/// The events, to-dos and journal entries of a calendar file, one per row, in
/// the order in which the first component of each begins.
///
/// It owns copies of what it needs, never changes and can be shared between
/// threads.
#[derive(Debug)]
pub struct Calendar {
    batch: Batch,
    rows: Vec<Row>,
    methods: Vec<String>,
}

#[derive(Debug)]
struct Row {
    kind: &'static str,
    uid: Option<String>,
    /// Index into the methods. The rows of an object share its METHOD, which can
    /// be long.
    method: Option<usize>,
    line: usize,
}

/// Read a calendar file, a stream of one or more iCalendar objects.
///
/// * `zone` is an exact IANA name: the zone of times without a TZID and of
///   dates. A row that has them is [`MissingZone`](crate::Status::MissingZone)
///   without it. Unlike in [`open`](crate::open), it can be given for any text.
///   The zone of a TZID is the bundled one with that name. A VTIMEZONE of the
///   file is not used.
/// * `policy` resolves local times at offset changes, in every row. `None` is
///   [`NamedPolicy::PreTransition`].
///
/// ```
/// use occura_host::{open_calendar, Status};
///
/// let text = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\n\
///     BEGIN:VEVENT\r\nUID:a@example.com\r\nDTSTART:20240603T160000Z\r\n\
///     RRULE:FREQ=DAILY\r\nEND:VEVENT\r\n\
///     BEGIN:VEVENT\r\nUID:b@example.com\r\nDTSTART:20240631\r\nEND:VEVENT\r\n\
///     END:VCALENDAR\r\n";
/// let calendar = open_calendar(text, None, None)?;
/// let daily = calendar.batch().get(0).unwrap()?;
/// assert_eq!(daily.next(1_717_430_400, 1_000), Ok(1_717_516_800));
/// // The other row has a fault, and does not affect the first.
/// let stop = calendar.batch().get(1).unwrap().unwrap_err();
/// assert_eq!(stop.status, Status::Invalid);
/// assert_eq!(calendar.uid(1), Some("b@example.com"));
/// assert_eq!(calendar.line(1), Some(8));
/// # Ok::<(), occura_host::Stop>(())
/// ```
///
/// # Errors
///
/// A fault of the stream, which is read first, and then a zone name that the
/// bundled data does not have. A fault inside an event is the status of its row
/// and never an error here.
pub fn open_calendar(
    text: &str,
    zone: Option<&str>,
    policy: Option<NamedPolicy>,
) -> Result<Calendar, Stop> {
    read(text, zone, policy, &IanaZone::load)
}

/// [`open_calendar`], with the zones from `load`, which is asked once for each
/// name that it knows.
fn read(
    text: &str,
    zone: Option<&str>,
    policy: Option<NamedPolicy>,
    load: &dyn Fn(&str) -> Result<IanaZone, Error>,
) -> Result<Calendar, Stop> {
    let stream = Stream::read(text.as_bytes()).map_err(stop)?;
    let policy = policy.map_or(PRE_TRANSITION, NamedPolicy::policy);
    // Only bundled names enter, so the size is bounded.
    let loaded = RefCell::new(BTreeMap::<String, Zone>::new());
    let zones = |name: &str| -> Result<Zone, Error> {
        let known = loaded.borrow().get(name).cloned();
        if let Some(zone) = known {
            return Ok(zone);
        }
        let zone = load(name)?.as_zone();
        loaded.borrow_mut().insert(name.to_owned(), zone.clone());
        Ok(zone)
    };
    let projection = zone.map(zones).transpose()?;

    let events = stream.events();
    let mut handles = Vec::with_capacity(events.len());
    let mut rows = Vec::with_capacity(events.len());
    let mut methods = Vec::new();
    // The METHOD of the last row that has one. Rows of an object borrow the same.
    let mut last: Option<&str> = None;
    for event in events {
        let method = event.method().map(|method| {
            if !last.is_some_and(|last| core::ptr::eq(last, method)) {
                last = Some(method);
                methods.push(method.to_owned());
            }
            methods.len() - 1
        });
        rows.push(Row {
            kind: name(event.kind()),
            uid: event.uid().map(ToOwned::to_owned),
            method,
            line: event.line(),
        });
        let series = event.compile(&zones, projection.as_ref(), policy);
        handles.push(series.map(Handle::series).map_err(stop));
    }
    Ok(Calendar {
        batch: Batch::of(handles),
        rows,
        methods,
    })
}

fn stop(fault: Fault) -> Stop {
    fault.error().clone().into()
}

fn name(kind: Kind) -> &'static str {
    match kind {
        Kind::Event => "VEVENT",
        Kind::Todo => "VTODO",
        Kind::Journal => "VJOURNAL",
        // Kind is non-exhaustive. A test finds a variant missing here.
        _ => "",
    }
}

impl Calendar {
    /// The rows, for the calls that a [`Batch`] has.
    pub fn batch(&self) -> &Batch {
        &self.batch
    }

    /// The name of the component: `VEVENT`, `VTODO` or `VJOURNAL`. `None` past
    /// the last row.
    pub fn kind(&self, row: usize) -> Option<&'static str> {
        Some(self.rows.get(row)?.kind)
    }

    /// The decoded UID. `None` past the last row and for a row without a UID that
    /// can be read, which has a fault.
    pub fn uid(&self, row: usize) -> Option<&str> {
        self.rows.get(row)?.uid.as_deref()
    }

    /// The METHOD of the calendar object of a row, as written. A row that has one
    /// is a message about an event and not a stored event. `None` past the last
    /// row too.
    pub fn method(&self, row: usize) -> Option<&str> {
        let method = self.rows.get(row)?.method?;
        self.methods.get(method).map(String::as_str)
    }

    /// The number of the line where the first component of a row begins, from 1.
    /// `None` past the last row.
    pub fn line(&self, row: usize) -> Option<usize> {
        Some(self.rows.get(row)?.line)
    }
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;
    use std::{format, string::ToString, vec};

    /// Objects of single events, each with its METHOD and the names of its zones.
    fn file(objects: &[(&str, &[&str])]) -> String {
        let mut text = String::new();
        for (method, zones) in objects {
            text += &format!("BEGIN:VCALENDAR\nVERSION:2.0\nMETHOD:{method}\n");
            for (i, zone) in zones.iter().enumerate() {
                let start = format!("DTSTART;TZID={zone}:20240603T120000");
                text += &format!("BEGIN:VEVENT\nUID:{i}\n{start}\nEND:VEVENT\n");
            }
            text += "END:VCALENDAR\n";
        }
        text
    }

    #[test]
    fn zones_load_once() {
        let asked = RefCell::new(vec![]);
        let load = |name: &str| {
            asked.borrow_mut().push(name.to_string());
            IanaZone::load(name)
        };
        let names = ["America/New_York", "Asia/Tokyo", "Mars/Olympus"].repeat(50);
        let text = file(&[("PUBLISH", &names), ("PUBLISH", &names)]);
        let calendar = read(&text, Some("Asia/Tokyo"), None, &load).unwrap();
        let opened = (0..300).filter(|&i| calendar.batch().get(i).unwrap().is_ok());
        assert_eq!((calendar.batch().len(), opened.count()), (300, 200));
        // An unknown name is asked for again. Refusing it reads no zone.
        let mut asked = asked.take();
        asked.retain(|name| name != "Mars/Olympus");
        assert_eq!(asked, ["Asia/Tokyo", "America/New_York"]);
    }

    /// 65,536 rows can have a METHOD of 16,000,000 octets.
    #[test]
    fn rows_of_an_object_share_its_method() {
        let zones = ["Asia/Tokyo"; 100];
        let text = file(&[("REQUEST", &zones), ("REPLY", &zones), ("REPLY", &zones)]);
        let calendar = open_calendar(&text, None, None).unwrap();
        assert_eq!(calendar.methods, ["REQUEST", "REPLY", "REPLY"]);
        let of = |row| calendar.method(row);
        assert_eq!((of(0), of(99)), (Some("REQUEST"), Some("REQUEST")));
        assert_eq!((of(100), of(299)), (Some("REPLY"), Some("REPLY")));
    }

    /// The compiler cannot say that a kind has no name. Read the source instead.
    #[test]
    fn every_kind_has_a_name() {
        let source = include_str!("../../src/recurrence/ical/mod.rs");
        let body = source.split_once("pub enum Kind {\n").unwrap().1;
        let body = body.split("\n}").next().unwrap();
        let lines = body.lines().map(str::trim);
        let documented: Vec<_> = lines.filter_map(|l| l.strip_prefix("/// ")).collect();
        let named = [Kind::Event, Kind::Todo, Kind::Journal].map(name);
        assert_eq!(documented, named);
        assert_eq!(body.matches(',').count(), named.len());
    }
}
