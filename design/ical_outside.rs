//! The reader of calendar files compiled as a crate of its own.
//!
//! These are the files of `src/recurrence/ical`, against the public API of
//! `occura`. They reach the crate through `super`, which here holds public items
//! only. If the reader names a private one, this target does not build, so the
//! public API stays enough for a reader outside the crate, with one exception:
//! `RRule::readings` is public but hidden from the documents, since no budget
//! bounds it. It is the one undocumented item that the reader uses.
extern crate alloc;

#[allow(unused_imports)]
use occura::recurrence::*;

// This is another copy than the one in `occura::recurrence`, which it hides.
#[allow(dead_code)]
#[path = "../src/recurrence/ical/mod.rs"]
mod ical;

const FILE: &[u8] = b"BEGIN:VCALENDAR\r\n\
    VERSION:2.0\r\n\
    BEGIN:VEVENT\r\n\
    UID:a\\,b\r\n\
    DTSTART;TZID=\"America/New_York\":2024\r\n 0603T120000\r\n\
    END:VEVENT\r\n\
    BEGIN:VTODO\r\n\
    UID:c\r\n\
    DTEND:20240603T160000Z\r\n\
    END:VTODO\r\n\
    END:VCALENDAR\r\n";

#[test]
fn the_copy_reads_files() {
    let stream = ical::Stream::read(FILE).unwrap();
    let events: Vec<_> = stream
        .events()
        .map(|event| (event.uid(), event.line(), event.fault()))
        .collect();
    assert_eq!(events[0], (Some("a,b"), 3, None));
    let (uid, line, fault) = events[1];
    assert_eq!((uid, line), (Some("c"), 8));
    // A to-do has DUE and no DTEND.
    let fault = fault.unwrap();
    assert_eq!(fault.line(), 10);
    assert_eq!(fault.error(), &Error::Invalid(Reason::Property));
}

#[test]
fn the_copy_gives_zones() {
    let definition = "BEGIN:VTIMEZONE\r\nTZID:Depot\r\nBEGIN:STANDARD\r\n\
        DTSTART:20240101T000000\r\nRRULE:FREQ=YEARLY;COUNT=2\r\n\
        TZOFFSETFROM:+0100\r\nTZOFFSETTO:+0100\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\n";
    let file = std::str::from_utf8(FILE).unwrap();
    let file = file.replacen("BEGIN:VEVENT", &format!("{definition}BEGIN:VEVENT"), 1);
    let stream = ical::Stream::read(file.as_bytes()).unwrap();
    let event = stream.events().next().unwrap();
    let zone = event.defined_zone("Depot").unwrap().unwrap();
    // The hash of `3600`, from the profile.
    assert_eq!(zone.version(), "vtimezone-738d78024b6d673c");
}
