#![cfg(all(feature = "ical", feature = "iana"))]
//! Rows of calendar files compiled to series: what a caller gives, the order of
//! the faults, and the limits.
//!
//! Every expected value is derived by hand from docs/icalendar.md and the profile
//! of overrides in docs/rfc5545.md. The files are file A or file B there with
//! changes by line number. design/ical_evaluator.rs runs the examples of the
//! profile and the hand-written files.
#[path = "support/file.rs"]
mod file;

use file::File;
use occura::recurrence::ical::{Event, Fault, FileZones, Mode, Stream};
use occura::recurrence::{
    Error, Gap, IanaZones, Instant, Limits, Next, Overlap, Policy, Reason, Series, Zone, Zones,
    LITERAL_CLOCK, PRE_TRANSITION,
};
use std::cell::RefCell;
use Error::{InputLimit, Invalid, MissingTime, MissingZone, OutOfRange, RepeatedTime, Unsupported};

const A: [&str; 11] = [
    "BEGIN:VCALENDAR",
    "VERSION:2.0",
    "PRODID:-//Example//EN",
    "BEGIN:VEVENT",
    "UID:a@example.com",
    "DTSTAMP:20240601T000000Z",
    "DTSTART;TZID=America/New_York:20240603T120000",
    "DTEND;TZID=America/New_York:20240603T130000",
    "RRULE:FREQ=DAILY;COUNT=5",
    "END:VEVENT",
    "END:VCALENDAR",
];
const OVERRIDE: [&str; 7] = [
    "BEGIN:VEVENT",
    "UID:a@example.com",
    "RECURRENCE-ID;TZID=America/New_York:20240604T120000",
    "DTSTART;TZID=America/New_York:20240604T150000",
    "DTEND;TZID=America/New_York:20240604T163000",
    "END:VEVENT",
    "END:VCALENDAR",
];

fn a() -> File {
    File::new(&A)
}
fn b() -> File {
    File::new(A[..10].iter().chain(&OVERRIDE))
}
/// File B without its master. The override begins on line 4.
fn alone() -> File {
    b().cut(4..=10)
}
/// An override of file A or B with these lines.
fn also<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    [
        &["BEGIN:VEVENT", "UID:a@example.com"],
        lines,
        &["END:VEVENT"],
    ]
    .concat()
}
fn iana(name: &str) -> Zone {
    IanaZones.zone(name).unwrap()
}
fn instant(text: &str) -> Instant {
    text.parse().unwrap()
}
fn pair(fault: Fault) -> (Error, usize) {
    (fault.error().clone(), fault.line())
}

/// What a caller gives beside the file.
struct Caller {
    projection: Option<Zone>,
    policy: Policy,
}
const PLAIN: Caller = Caller {
    projection: None,
    policy: PRE_TRANSITION,
};
fn projected(name: &str) -> Caller {
    Caller {
        projection: Some(iana(name)),
        ..PLAIN
    }
}
fn under(policy: Policy) -> Caller {
    Caller { policy, ..PLAIN }
}

/// The series of an event. No file here has a VTIMEZONE, so each mode has to give
/// the same as the resolver alone.
fn compile(
    event: &Event<'_>,
    zones: &dyn Zones,
    projection: Option<&Zone>,
    policy: Policy,
) -> Result<Series, (Error, usize)> {
    let series = event.compile(zones, projection, policy).map_err(pair);
    let expected = series.as_ref().map(items);
    for mode in [Mode::ResolverOnly, Mode::UnknownNames, Mode::Always] {
        let mut zones = FileZones::new(mode, zones);
        let other = event.compile_with(&mut zones, projection, policy);
        assert_eq!(
            other.map(|series| items(&series)).map_err(pair).as_ref(),
            expected.as_ref().map_err(|e| *e)
        );
    }
    series
}

impl Caller {
    fn compile(&self, event: &Event<'_>) -> Result<Series, (Error, usize)> {
        compile(event, &IanaZones, self.projection.as_ref(), self.policy)
    }
    /// The only row of a file.
    fn series(&self, file: &File) -> Result<Series, (Error, usize)> {
        let octets = file.octets();
        let stream = Stream::read(&octets).unwrap();
        assert_eq!(stream.events().len(), 1);
        let event = stream.events().next().unwrap();
        self.compile(&event)
    }
    #[track_caller]
    fn fails(&self, file: File, error: Error, line: usize) {
        assert_eq!(self.series(&file).map(|_| ()), Err((error, line)));
    }
    /// `key start end` of each item.
    #[track_caller]
    fn gives(&self, file: File, expected: &[&str]) {
        assert_eq!(items(&self.series(&file).unwrap()), expected);
    }
}

fn items(series: &Series) -> Vec<String> {
    let window = instant("00010101T000000Z")..instant("99991231T235959Z");
    let page = series.overlapping(window, Limits::default()).unwrap();
    let items = page.items().iter();
    items
        .map(|item| format!("{} {} {}", item.key(), item.start(), item.end()))
        .collect()
}
/// June 3, 5, 6 and 7 of the June series.
const REST: [&str; 4] = [
    "20240603T160000Z 20240603T160000Z 20240603T170000Z",
    "20240605T160000Z 20240605T160000Z 20240605T170000Z",
    "20240606T160000Z 20240606T160000Z 20240606T170000Z",
    "20240607T160000Z 20240607T160000Z 20240607T170000Z",
];
/// June 4 from 15:00 to 16:30 in New York.
const CHANGED: &str = "20240604T160000Z 20240604T190000Z 20240604T203000Z";
const JUNE: &str = "20240604T160000Z 20240604T160000Z 20240604T170000Z";
fn with(fourth: &str) -> Vec<&str> {
    [&REST[..1], &[fourth], &REST[1..]].concat()
}

// ---- rows ----

#[test]
fn an_event_and_its_override() {
    PLAIN.gives(a(), &with(JUNE));
    PLAIN.gives(b(), &with(CHANGED));
    PLAIN.gives(alone(), &[CHANGED]);
}

/// The scope of a fault is one row.
#[test]
fn an_unknown_zone_beside_other_events() {
    let other = [
        "BEGIN:VEVENT",
        "UID:b",
        "DTSTART:20240603T160000Z",
        "END:VEVENT",
    ];
    let zone = "DTSTART;TZID=Nowhere/Town:20240603T120000";
    let file = a().set(7, zone).cut([8]).after(10, other);
    let octets = file
        .after(3, other.map(|line| line.replace("UID:b", "UID:c")))
        .octets();
    let stream = Stream::read(&octets).unwrap();
    let found: Vec<_> = stream
        .events()
        .map(|event| PLAIN.compile(&event).map(|series| items(&series)))
        .collect();
    let point = Ok(vec![
        "20240603T160000Z 20240603T160000Z 20240603T160000Z".into()
    ]);
    assert_eq!(found, [point.clone(), Err((MissingZone, 8)), point]);
    // The rows with a fault can be read again without it.
    let nowhere = |name: &str| IanaZones.zone(name.replace("Nowhere/Town", "Asia/Tokyo").as_str());
    let event = stream.events().nth(1).unwrap();
    assert!(event.compile(&nowhere, None, PRE_TRANSITION).is_ok());
}

/// A fault in the lines is the answer of `compile` too.
#[test]
fn a_fault_of_the_lines() {
    let file = a().after(9, ["Room 4"]);
    PLAIN.fails(file, Invalid(Reason::ContentLine), 10);
    PLAIN.fails(alone().set(12, "UID:"), Invalid(Reason::IcalUid), 5);
}

#[test]
fn rows_without_occurrences() {
    let start = instant("00010101T000000Z");
    let empty = |file: &File, unmatched: &[&str]| {
        let series = PLAIN.series(file).unwrap();
        assert_eq!(series.next_at_or_after(start, 1), Ok(Next::KnownEmpty));
        assert!(items(&series).is_empty());
        let keys = series.unmatched(100).unwrap();
        assert_eq!(
            keys.iter().map(Instant::to_string).collect::<Vec<_>>(),
            unmatched
        );
    };
    let todo = a().set(4, "BEGIN:VTODO").set(10, "END:VTODO").cut(7..=9);
    empty(&todo, &[]);
    empty(&a().after(9, ["STATUS:Cancelled"]), &[]);
    empty(&b().after(9, ["STATUS:CANCELLED"]), &[]);
    // An undated component that is cancelled. Its overrides have keys all the same.
    let undated = b().after(3, ["METHOD:CANCEL"]).cut(7..=9);
    empty(
        &undated.after(6, ["STATUS:CANCELLED"]),
        &["20240604T160000Z"],
    );
}

/// A cancelled event has the faults of its overrides.
#[test]
fn a_cancelled_event_with_a_faulty_override() {
    let bad = b().set(14, "DTSTART:2024");
    PLAIN.fails(
        bad.clone().after(9, ["STATUS:CANCELLED"]),
        Invalid(Reason::DateTimeSyntax),
        15,
    );
    let undated = bad
        .after(3, ["METHOD:CANCEL"])
        .cut(7..=8)
        .set(9, "STATUS:CANCELLED");
    PLAIN.fails(undated, Invalid(Reason::DateTimeSyntax), 13);
}

/// An undated to-do has no part in the times, and its end can be anything that
/// its lines allow.
#[test]
fn an_undated_component_is_not_evaluated() {
    let due = format!("DUE:{}", "x".repeat(70_000));
    let todo = a()
        .set(4, "BEGIN:VTODO")
        .set(10, "END:VTODO")
        .cut([7, 9])
        .set(8, due);
    assert!(items(&PLAIN.series(&todo).unwrap()).is_empty());
}

// ---- zones ----

/// Each TZID is asked for once: that of the master, that of its end, and those of
/// its overrides in the order in which they need them.
#[test]
fn several_zones_in_one_row() {
    let names = RefCell::new(Vec::new());
    let zones = |name: &str| {
        names.borrow_mut().push(name.to_string());
        IanaZones.zone(name)
    };
    let second = also(&[
        "RECURRENCE-ID:20240605T160000Z",
        "DTSTART;TZID=Europe/London:20240605T200000",
        "DTEND;TZID=Asia/Tokyo:20240606T043000",
    ]);
    let octets = b()
        .set(8, "DTEND;TZID=Europe/London:20240603T180000")
        .set(14, "DTSTART;TZID=Asia/Tokyo:20240605T040000")
        .after(16, second)
        .octets();
    let stream = Stream::read(&octets).unwrap();
    let event = stream.events().next().unwrap();
    let series = event.compile(&zones, None, PRE_TRANSITION).unwrap();
    // 18:00 in London is 17:00Z. 04:00 and 04:30 in Tokyo are 19:00Z and 19:30Z.
    let fifth = "20240605T160000Z 20240605T190000Z 20240605T193000Z";
    assert_eq!(items(&series), [REST[0], CHANGED, fifth, REST[2], REST[3]]);
    let asked = ["America/New_York", "Europe/London", "Asia/Tokyo"];
    assert_eq!(names.into_inner(), asked);
}

/// Two TZIDs can give one zone. Two zones with one name cannot be told apart, and no
/// answer is made up from one of them.
#[test]
fn zones_with_other_names() {
    let file = b()
        .set(8, "DTEND;TZID=Home:20240603T130000")
        .set(14, "DTSTART;TZID=Home:20240604T150000");
    let octets = file.octets();
    let stream = Stream::read(&octets).unwrap();
    let event = stream.events().next().unwrap();
    let alias = |name: &str| IanaZones.zone(name.replace("Home", "America/New_York").as_str());
    let series = compile(&event, &alias, None, PRE_TRANSITION).unwrap();
    assert_eq!(items(&series), with(CHANGED));
    // Its name is not the TZID, and it is another zone than that of the start.
    let london = |name: &str| IanaZones.zone(name.replace("Home", "Europe/London").as_str());
    let series = compile(&event, &london, None, PRE_TRANSITION);
    assert_eq!(series.map(|_| ()), Err((Invalid(Reason::EndNotLater), 4)));
    let twice = |name: &str| match name {
        "Home" => Zone::new("America/New_York", "other", 0, &[]),
        _ => IanaZones.zone(name),
    };
    let series = compile(&event, &twice, None, PRE_TRANSITION);
    assert_eq!(series.map(|_| ()), Err((Invalid(Reason::Tzid), 4)));
}

/// The closure gives the bundled zone for one TZID, and the file defines the other,
/// whose name is that of the bundled zone.
#[test]
fn a_definition_and_an_alias_with_one_name() {
    let text = "BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VTIMEZONE\nTZID:America/New_York\n\
        BEGIN:STANDARD\nDTSTART:20231105T020000\nTZOFFSETFROM:-0400\nTZOFFSETTO:-0500\n\
        END:STANDARD\nEND:VTIMEZONE\nBEGIN:VEVENT\nUID:a@example.com\n\
        DTSTART;TZID=America/New_York:20240103T120000\n\
        DTEND;TZID=Eastern Standard Time:20240103T130000\nEND:VEVENT\nEND:VCALENDAR\n";
    let alias = |name: &str| {
        IanaZones.zone(match name {
            "Eastern Standard Time" => "America/New_York",
            name => name,
        })
    };
    let stream = Stream::read(text.as_bytes()).unwrap();
    let event = stream.events().next().unwrap();
    let compile = |mode| {
        let series = event.compile_with(&mut FileZones::new(mode, &alias), None, PRE_TRANSITION);
        series.map(|_| ()).map_err(pair)
    };
    assert_eq!(compile(Mode::ResolverOnly), Ok(()));
    assert_eq!(compile(Mode::UnknownNames), Ok(()));
    assert_eq!(compile(Mode::Always), Err((Invalid(Reason::Tzid), 11)));
}

/// A master in UTC gives its overrides the policy of the caller.
#[test]
fn the_policy_of_an_override_of_a_master_in_utc() {
    let file = || {
        b().set(7, "DTSTART:20240603T160000Z")
            .set(8, "DTEND:20240603T170000Z")
            .set(13, "RECURRENCE-ID:20240604T160000Z")
            .set(14, "DTSTART;TZID=America/New_York:20241103T013000")
            .set(15, "DURATION:PT30M")
    };
    // 01:30 is there twice, at 05:30Z and 06:30Z.
    for (overlap, start, end) in [
        (Overlap::Earlier, "20241103T053000Z", "20241103T060000Z"),
        (Overlap::Later, "20241103T063000Z", "20241103T070000Z"),
    ] {
        let caller = under(Policy {
            overlap,
            ..PRE_TRANSITION
        });
        let moved = format!("20240604T160000Z {start} {end}");
        caller.gives(file(), &[&REST[..], &[&moved]].concat());
    }
    let strict = under(Policy {
        overlap: Overlap::Error,
        ..PRE_TRANSITION
    });
    strict.fails(file(), RepeatedTime, 11);
}

/// The zone of the series can come from the key of an override that is dropped.
#[test]
fn a_dropped_key_that_names_the_zone() {
    let winner = also(&[
        "RECURRENCE-ID:20240604T160000Z",
        "SEQUENCE:1",
        "DTSTART;TZID=Europe/Berlin:20240604T210000",
        "DTEND:20240604T203000Z",
    ]);
    PLAIN.gives(alone().after(16, winner), &[CHANGED]);
}

/// "Two overrides with one key": each fault names its line, whichever is first.
#[test]
fn revisions_that_are_not_known() {
    let empty = |file: File| file.after(13, ["DTSTAMP:"]);
    let twice = |file: File| file.after(13, ["SEQUENCE:1", "SEQUENCE:1", "SEQUENCE:2"]);
    PLAIN.gives(empty(b()), &with(CHANGED));
    PLAIN.gives(twice(b()), &with(CHANGED));
    let key = "RECURRENCE-ID:20240604T160000Z";
    let more = |lines: &[&str]| also(&[&[key], lines].concat()).join("\n");
    let utc = Unsupported(Reason::ExpectedUtc);
    let repeated = Invalid(Reason::IcalRepeated);
    PLAIN.fails(empty(b()).after(16, [more(&[])]), utc.clone(), 14);
    PLAIN.fails(b().after(16, [more(&["DTSTAMP:"])]), utc, 20);
    PLAIN.fails(twice(b()).after(16, [more(&[])]), repeated.clone(), 16);
    let both = empty(b()).after(16, [more(&["SEQUENCE:1", "SEQUENCE:0"])]);
    PLAIN.fails(both, repeated, 22);
    // A higher SEQUENCE leaves nothing to decide for a DTSTAMP.
    let higher = b().after(13, ["SEQUENCE:1"]);
    PLAIN.gives(higher.after(16, [more(&["DTSTAMP:"])]), &with(CHANGED));
}

/// The zone of a row is asked for once, by its decoded name, and not for a row
/// that needs none.
#[test]
fn what_the_resolver_is_asked() {
    let asked = |file: File, projection: Option<Zone>| {
        let names = RefCell::new(Vec::new());
        let zones = |name: &str| {
            names.borrow_mut().push(name.to_string());
            IanaZones.zone(name.trim_end_matches('^'))
        };
        let octets = file.octets();
        let stream = Stream::read(&octets).unwrap();
        for event in stream.events() {
            event
                .compile(&zones, projection.as_ref(), PRE_TRANSITION)
                .unwrap();
        }
        names.into_inner()
    };
    assert_eq!(asked(b(), None), ["America/New_York"]);
    assert_eq!(asked(alone(), None), ["America/New_York"]);
    let escaped = a().set(7, "DTSTART;TZID=UTC^^:20240603T120000").cut([8]);
    assert_eq!(asked(escaped, None), ["UTC^"]);
    let utc = || a().set(7, "DTSTART:20240603T160000Z").cut([8]);
    assert!(asked(utc(), None).is_empty());
    assert!(asked(
        a().set(7, "DTSTART:20240603T160000").cut([8]),
        Some(iana("UTC"))
    )
    .is_empty());
    // A fault before the zone is needed. With one after it, it was asked for.
    let names = RefCell::new(0);
    let zones = |name: &str| {
        *names.borrow_mut() += 1;
        IanaZones.zone(name)
    };
    let ask = |file: File| {
        let octets = file.octets();
        let stream = Stream::read(&octets).unwrap();
        let event = stream.events().next().unwrap();
        assert!(event.compile(&zones, None, PRE_TRANSITION).is_err());
        names.replace(0)
    };
    assert_eq!(ask(a().set(9, "RRULE:FREQ=DAILY;COUNT=x")), 0);
    assert_eq!(ask(alone().after(13, ["RRULE:FREQ=DAILY"])), 0);
    assert_eq!(ask(alone().after(13, ["SEQUENCE:x"])), 1);
}

/// Without a master the first date with a TZID names the zone. A later key with
/// another name has another basis, and a DTSTART or DTEND its own zone.
#[test]
fn the_zone_without_a_master() {
    let berlin = "RECURRENCE-ID;TZID=Europe/Berlin:20240605T120000";
    let mixed = Unsupported(Reason::MixedTimeBases);
    PLAIN.fails(alone().after(16, also(&[berlin])), mixed.clone(), 10);
    // Every key comes before a DTSTART: with the key in UTC the zone is that of
    // the second override, and the DTSTART of the first has another one.
    let utc = "RECURRENCE-ID:20240604T160000Z";
    let file = alone().set(13, utc).after(16, also(&[berlin]));
    // 12:00 in Berlin is 10:00Z.
    let fifth = "20240605T100000Z 20240605T100000Z 20240605T100000Z";
    PLAIN.gives(file, &[CHANGED, fifth]);
    // An override that is dropped names no zone by its DTSTART.
    let dropped = also(&[
        utc,
        "SEQUENCE:1",
        "DTSTART;TZID=Europe/Berlin:20240604T210000",
    ]);
    let file = alone().set(13, utc).after(16, dropped);
    PLAIN.gives(
        file,
        &["20240604T160000Z 20240604T190000Z 20240604T190000Z"],
    );
    // Floating times need the projection, unless a time in UTC came before.
    let floating = "RECURRENCE-ID:20240605T120000";
    let one = |key: &str| alone().set(13, key).cut([14, 15]);
    PLAIN.fails(one(floating), MissingZone, 4);
    projected("America/New_York").gives(
        one(floating),
        &[REST[1]].map(|_| "20240605T160000Z 20240605T160000Z 20240605T160000Z"),
    );
    PLAIN.fails(one(utc).after(16, also(&[floating])), mixed, 8);
}

/// An override without a master has the calendar days of its zone.
#[test]
fn a_nominal_length_without_a_master() {
    let key = "RECURRENCE-ID;TZID=America/New_York:20240309T130000";
    let file = alone().set(13, key).cut([14]).set(15, "DURATION:P1D");
    PLAIN.gives(
        file,
        &["20240309T180000Z 20240309T180000Z 20240310T170000Z"],
    );
    let file = alone().set(13, key).cut([14]).set(15, "DURATION:PT24H");
    PLAIN.gives(
        file,
        &["20240309T180000Z 20240309T180000Z 20240310T180000Z"],
    );
    // A day to 13:00 at -04:00 and two hours, not 26 hours.
    let file = alone().set(13, key).cut([14]).set(15, "DURATION:P1DT2H");
    PLAIN.gives(
        file,
        &["20240309T180000Z 20240309T180000Z 20240310T190000Z"],
    );
}

/// The zone of the resolver has another name than the TZID, in every line.
#[test]
fn a_zone_of_another_name() {
    let zones = |name: &str| match name {
        "Office" => IanaZones.zone("America/New_York"),
        _ => Err(MissingZone),
    };
    for (file, expected) in [(b(), with(CHANGED)), (alone(), vec![CHANGED])] {
        let text = String::from_utf8(file.octets()).unwrap();
        let text = text.replace("America/New_York", "Office");
        let stream = Stream::read(text.as_bytes()).unwrap();
        let event = stream.events().next().unwrap();
        let series = event.compile(&zones, None, PRE_TRANSITION).unwrap();
        assert_eq!(items(&series), expected);
    }
}

/// A name that a fragment cannot hold.
#[test]
fn a_zone_with_a_quote_in_its_name() {
    for name in ["a\"b", "a\nb"] {
        let zones = |_: &str| Zone::new(name, "1", 0, &[]);
        for (file, line) in [(b(), 4), (alone(), 4)] {
            let octets = file.octets();
            let stream = Stream::read(&octets).unwrap();
            let event = stream.events().next().unwrap();
            let fault = event.compile(&zones, None, PRE_TRANSITION).unwrap_err();
            assert_eq!(pair(fault), (Invalid(Reason::Tzid), line));
        }
    }
}

/// HTAB can be written, and the name of the projection zone never is.
#[test]
fn names_of_zones_that_are_no_fault() {
    let noon = "20240603T120000Z 20240603T120000Z 20240603T120000Z";
    let zones = |_: &str| Zone::new("a\tb", "1", 0, &[]);
    let file = a().set(7, "DTSTART;TZID=Z:20240603T120000").cut([8, 9]);
    let octets = file.octets();
    let stream = Stream::read(&octets).unwrap();
    let event = stream.events().next().unwrap();
    let series = event.compile(&zones, None, PRE_TRANSITION).unwrap();
    assert_eq!(items(&series), [noon]);
    let quoted = Caller {
        projection: Some(Zone::new("a\"b\n", "1", 0, &[]).unwrap()),
        ..PLAIN
    };
    quoted.gives(a().set(7, "DTSTART:20240603T120000").cut([8, 9]), &[noon]);
}

#[test]
fn an_error_of_the_resolver() {
    let zones = |_: &str| Err(OutOfRange);
    let octets = b().octets();
    let stream = Stream::read(&octets).unwrap();
    let event = stream.events().next().unwrap();
    let fault = event.compile(&zones, None, PRE_TRANSITION).unwrap_err();
    assert_eq!(pair(fault), (OutOfRange, 4));
}

/// March 10, 2024 has no 02:30 in New York, and November 3 has 01:30 twice.
#[test]
fn the_policy_applies_to_every_date() {
    let strict = under(Policy {
        gap: Gap::Error,
        overlap: Overlap::Error,
        ..PRE_TRANSITION
    });
    let gap = "DTSTART;TZID=America/New_York:20240310T023000";
    let twice = "TZID=America/New_York:20241103T013000";
    strict.fails(a().set(7, gap).cut([8]), MissingTime, 4);
    strict.fails(b().set(14, gap).cut([15]), MissingTime, 11);
    strict.fails(
        b().set(13, format!("RECURRENCE-ID;{twice}")),
        RepeatedTime,
        11,
    );
    // The label of the key comes before SEQUENCE.
    let file = b().set(13, format!("RECURRENCE-ID;{twice}"));
    strict.fails(file.after(13, ["SEQUENCE:x"]), RepeatedTime, 11);
    // A written date has its first instant, also if a rule would have two.
    let file = b().set(14, format!("DTSTART;{twice}")).cut([15]);
    let expected = "20240604T160000Z 20241103T053000Z 20241103T053000Z";
    under(LITERAL_CLOCK).gives(file, &[&REST[..], &[expected]].concat());
}

// ---- overrides ----

#[test]
fn values_of_a_date() {
    let date = "RECURRENCE-ID;VALUE=DATE:";
    let day = a().set(7, "DTSTART;VALUE=DATE:20240603").cut([8]);
    let caller = projected("America/New_York");
    let one = |value: &str| day.clone().after(10, also(&[&format!("{date}{value}")]));
    for (value, error) in [
        ("2024060", Invalid(Reason::DateSyntax)),
        ("202406040", Invalid(Reason::DateSyntax)),
        ("20240604T000000", Invalid(Reason::DateSyntax)),
        ("2024060x", Invalid(Reason::DateSyntax)),
        ("20240604,20240605", Invalid(Reason::DateSyntax)),
        ("", Invalid(Reason::DateSyntax)),
        ("20240631", Invalid(Reason::DateOrTime)),
        ("00000604", Invalid(Reason::DateOrTime)),
        ("Z", Invalid(Reason::DateParameters)),
    ] {
        caller.fails(one(value), error, 12);
    }
    // A master has the same fault, at its first line.
    for line in [7, 9] {
        let name = if line == 7 { "DTSTART" } else { "EXDATE" };
        let bad = format!("{name};VALUE=DATE:2024060x");
        caller.fails(day.clone().set(line, bad), Invalid(Reason::DateSyntax), 4);
    }
    // The last of five days. The override lasts as long as any other day.
    let series = caller.series(&one("20240607")).unwrap();
    assert_eq!(items(&series).len(), 5);
    let june_7 = "20240607T040000Z 20240607T040000Z 20240608T040000Z";
    assert_eq!(items(&series)[4], june_7);
    // The end of a day is a date, or a duration of days.
    let ends = |line: &str| {
        let lines = ["RECURRENCE-ID;VALUE=DATE:20240607", line];
        day.clone().after(10, also(&lines))
    };
    let two = "20240607T040000Z 20240607T040000Z 20240609T040000Z";
    for line in ["DTEND;VALUE=DATE:20240609", "DURATION:P2D", "DURATION:+p2d"] {
        assert_eq!(items(&caller.series(&ends(line)).unwrap())[4], two);
    }
    for line in ["DURATION:PT48H", "DURATION:P2DT0S"] {
        caller.fails(ends(line), Invalid(Reason::DateLength), 10);
    }
}

#[test]
fn values_of_a_time() {
    let key = |value: &str| b().set(13, format!("RECURRENCE-ID:{value}"));
    for (value, error) in [
        ("", Invalid(Reason::DateTimeSyntax)),
        ("Z", Invalid(Reason::DateTimeSyntax)),
        ("20240604", Invalid(Reason::DateTimeSyntax)),
        ("20240604T1600Z", Invalid(Reason::DateTimeSyntax)),
        ("20240604T160060Z", Unsupported(Reason::LeapSecond)),
        (
            "20240604T160060Z,20240605T160000Z",
            Invalid(Reason::DateTimeSyntax),
        ),
        ("20240604T240000Z", Invalid(Reason::DateOrTime)),
        ("00000604T160000Z", Invalid(Reason::DateOrTime)),
    ] {
        PLAIN.fails(key(value), error, 13);
    }
    PLAIN.gives(key("20240604t160000z"), &with(CHANGED));
}

#[test]
fn values_of_sequence() {
    let line = |value: &str| b().after(13, [format!("SEQUENCE:{value}")]);
    for value in [
        "",
        "+",
        "-",
        "1.0",
        " 1",
        "--1",
        "2147483648",
        "-1",
        "99999999999",
    ] {
        PLAIN.fails(line(value), Invalid(Reason::IcalSequence), 14);
    }
    for value in ["0", "+0", "-00", "0000000000000000000001", "+2147483647"] {
        PLAIN.gives(line(value), &with(CHANGED));
    }
    // The first fault of its lines, and its parameters before its value.
    let file = |lines: &[&str]| b().after(13, lines);
    PLAIN.fails(
        file(&["SEQUENCE:1", "SEQUENCE:x"]),
        Invalid(Reason::IcalSequence),
        15,
    );
    PLAIN.fails(
        file(&["SEQUENCE:x", "SEQUENCE:1"]),
        Invalid(Reason::IcalSequence),
        14,
    );
    PLAIN.fails(
        file(&["SEQUENCE;VALUE=TEXT:x"]),
        Unsupported(Reason::ValueType),
        14,
    );
    PLAIN.fails(
        file(&["DTSTAMP:x", "SEQUENCE:x"]),
        Invalid(Reason::IcalSequence),
        15,
    );
}

/// Which of two overrides with one key counts: the higher SEQUENCE, then the
/// later DTSTAMP, then the last one.
#[test]
fn two_overrides_with_one_key() {
    fn second<'a>(lines: &[&'a str]) -> Vec<&'a str> {
        let key = "RECURRENCE-ID:20240604T160000Z";
        also(&[&[key, "DTSTART:20240604T200000Z"], lines].concat())
    }
    let later = "20240604T160000Z 20240604T200000Z 20240604T200000Z";
    let old = "DTSTAMP:20230101T000000Z";
    let new = "DTSTAMP:20240101T000000Z";
    for (first, lines, expected) in [
        ("X-A:1", &[][..], later),
        ("SEQUENCE:1", &[], CHANGED),
        ("SEQUENCE:1", &["SEQUENCE:1"], later),
        ("SEQUENCE:1", &["SEQUENCE:2"], later),
        (new, &[old], CHANGED),
        (old, &[new], later),
        (old, &[old], later),
        // A missing DTSTAMP comes before any other.
        (old, &[], CHANGED),
        ("X-A:1", &[old], later),
        (old, &["SEQUENCE:1"], later),
    ] {
        let file = b().after(13, [first]).after(16, second(lines));
        PLAIN.gives(file, &with(expected));
    }
}

#[test]
fn the_order_of_the_faults_of_an_override() {
    let after_13 = |lines: &[&str]| b().after(13, lines);
    // DTEND and DUE are one property in the order of the lines.
    let refused = Invalid(Reason::Property);
    let end = "DTEND:20240604T200000Z";
    let zoned = "DTEND;TZID=America/New_York:20240604T160000";
    PLAIN.fails(
        b().after(14, [zoned, "DUE:x"]).cut([15]),
        refused.clone(),
        16,
    );
    let repeated = Invalid(Reason::IcalRepeated);
    PLAIN.fails(b().after(15, [end, "DUE:x"]), repeated.clone(), 16);
    // DTSTART is in the zone and DTEND is floating, which is found at DTEND.
    let bases = Unsupported(Reason::MixedTimeBases);
    let floating = "DTEND:20240604T200000";
    let file = b().after(14, [floating, floating]).cut([15]);
    PLAIN.fails(file, bases, 11);
    PLAIN.fails(
        b().after(14, ["DTEND:20240604"]).cut([15]),
        Invalid(Reason::DateTimeSyntax),
        15,
    );
    // The length: its line, then the comparisons on the BEGIN line.
    let length = |text: &str| b().set(15, format!("DURATION:{text}"));
    PLAIN.fails(length("1H"), Invalid(Reason::DurationSyntax), 15);
    PLAIN.fails(length("-PT1H"), Invalid(Reason::NegativeDuration), 15);
    let nothing = "20240604T160000Z 20240604T190000Z 20240604T190000Z";
    PLAIN.gives(length("PT0S"), &with(nothing));
    PLAIN.fails(
        length("PT1H").after(15, ["DURATION:x"]),
        repeated.clone(),
        16,
    );
    PLAIN.fails(length("P99999999999W"), OutOfRange, 11);
    PLAIN.fails(
        b().after(15, ["DURATION:PT1H"]),
        Invalid(Reason::EndWithDuration),
        11,
    );
    PLAIN.fails(
        b().after(15, ["DURATION:-PT0S"]),
        Invalid(Reason::NegativeDuration),
        16,
    );
    let early = "DTEND;TZID=America/New_York:20240604T145959";
    PLAIN.fails(b().set(15, early), Invalid(Reason::EndNotLater), 11);
    // Every key and its revision comes before any DTSTART.
    let second = also(&["RECURRENCE-ID:20240605T160000Z", "SEQUENCE:x"]);
    let file = b().set(14, "DTSTART:x").after(16, second);
    PLAIN.fails(file, Invalid(Reason::IcalSequence), 20);
    // They count in the order of the file, not in that of their keys.
    let earlier = also(&["RECURRENCE-ID:20240603T160000Z", "DTSTART:x"]);
    let file = b().set(14, "DTSTART:x").after(16, earlier);
    PLAIN.fails(file, Invalid(Reason::DateTimeSyntax), 14);
    // The basis of the first line comes before the second one.
    let file = b().set(14, "DTSTART:20240604T150000");
    PLAIN.fails(
        file.after(14, ["DTSTART:x"]),
        Unsupported(Reason::MixedTimeBases),
        11,
    );
    // Controls in a line that waits are found where the line is read.
    let content = Invalid(Reason::ContentLine);
    PLAIN.fails(
        after_13(&["SEQUENCE:\x011", "SEQUENCE:x"]),
        content.clone(),
        14,
    );
    PLAIN.fails(
        after_13(&["DTSTAMP;X-A=\x01:20240601T000000Z"]),
        content.clone(),
        14,
    );
    PLAIN.fails(
        b().set(14, "DTSTART:\x01").after(13, ["SEQUENCE:x"]),
        Invalid(Reason::IcalSequence),
        14,
    );
    PLAIN.fails(b().set(13, "RECURRENCE-ID;RANGE=ALL:\x01"), content, 13);
}

/// RANGE=THISANDPRIOR is refused and another value is none.
#[test]
fn values_of_range() {
    let key = |range: &str| b().set(13, format!("RECURRENCE-ID;{range}:20240604T160000Z"));
    PLAIN.fails(
        key("RANGE=thisandprior"),
        Unsupported(Reason::Parameter),
        11,
    );
    PLAIN.fails(
        key("RANGE=\"THISANDPRIOR\""),
        Unsupported(Reason::Parameter),
        11,
    );
    PLAIN.fails(key("RANGE=\"THIS,AND\""), Invalid(Reason::Parameter), 11);
    PLAIN.fails(key("RANGE=THIS,AND"), Invalid(Reason::Parameter), 13);
    PLAIN.fails(key("RANGE="), Invalid(Reason::EmptyParameter), 13);
    PLAIN.fails(key("RANGE"), Invalid(Reason::Parameter), 13);
    // Before the value of the key.
    let file = b().set(13, "RECURRENCE-ID;RANGE=ALL:x");
    PLAIN.fails(file, Invalid(Reason::Parameter), 11);
    // DTSTART does not read it.
    let file = b().set(
        14,
        "DTSTART;RANGE=ALL;RANGE=ALL;TZID=America/New_York:20240604T150000",
    );
    PLAIN.gives(file, &with(CHANGED));
}

/// An override with RANGE=THISANDFUTURE has the faults of any other.
#[test]
fn a_range_with_another_fault() {
    let key = |value: &str| b().set(13, format!("RECURRENCE-ID;RANGE=THISANDFUTURE{value}"));
    let good = || key(":20240604T160000Z");
    PLAIN.fails(
        good().after(13, ["SEQUENCE:x"]),
        Invalid(Reason::IcalSequence),
        14,
    );
    PLAIN.fails(
        good().after(13, ["RRULE:x"]),
        Unsupported(Reason::Property),
        11,
    );
    PLAIN.fails(key(":2024"), Invalid(Reason::DateTimeSyntax), 13);
    let floating = key(":20240604T120000");
    PLAIN.fails(floating, Unsupported(Reason::MixedTimeBases), 11);
    let twice = good().after(13, ["RECURRENCE-ID:20240604T160000Z"]);
    PLAIN.fails(twice, Invalid(Reason::IcalRepeated), 14);
}

/// A master without a start is a fault whatever else it has, and an earlier one
/// of its fragment comes first.
#[test]
fn a_master_without_a_start() {
    PLAIN.fails(a().cut([7]), Invalid(Reason::MissingStart), 4);
    PLAIN.fails(
        a().cut([7]).set(9, "RRULE:FREQ=X"),
        Invalid(Reason::Frequency),
        4,
    );
    PLAIN.fails(b().cut(7..=9), Invalid(Reason::MissingStart), 4);
}

// ---- limits ----

/// File B with so many cancelled overrides in the place of its own.
fn overrides(n: usize) -> Vec<u8> {
    let lines = also(&["RECURRENCE-ID:20240604T160000Z", "STATUS:CANCELLED"]);
    let all = lines.iter().cycle().take(n * lines.len());
    File::new(A[..10].iter().chain(all).chain(&A[10..])).octets()
}
fn first(octets: &[u8]) -> Result<Vec<String>, (Error, usize)> {
    let stream = Stream::read(octets).unwrap();
    assert_eq!(stream.events().len(), 1);
    let event = stream.events().next().unwrap();
    PLAIN.compile(&event).map(|series| items(&series))
}

#[test]
fn overrides_at() {
    assert_eq!(
        first(&overrides(65_536)),
        Ok(REST.map(String::from).to_vec())
    );
}

/// The 65,537th begins on line 10 + 5 × 65,536 + 1. A fault of the master comes
/// before it, and one of the first override after it.
#[test]
fn overrides_past() {
    let file = overrides(65_537);
    assert_eq!(first(&file), Err((InputLimit, 327_691)));
    let file = String::from_utf8(file).unwrap();
    let master = file.replacen("FREQ=DAILY", "FREQ=X", 1);
    assert_eq!(
        first(master.as_bytes()),
        Err((Invalid(Reason::Frequency), 4))
    );
    let key = file.replacen("20240604T160000Z", "2024", 1);
    assert_eq!(first(key.as_bytes()), Err((InputLimit, 327_691)));
}

/// The fragment is `DTSTART;TZID="<name>":20240603T120000` and a line end, 32
/// octets and the name.
fn named(octets: usize) -> Result<Vec<String>, (Error, usize)> {
    let file = a().set(7, "DTSTART;TZID=Z:20240603T120000").cut([8, 9]);
    let name = "z".repeat(octets - 32);
    let zones = |_: &str| Zone::new(&name, "1", 0, &[]);
    let octets = file.octets();
    let stream = Stream::read(&octets).unwrap();
    let event = stream.events().next().unwrap();
    let series = compile(&event, &zones, None, PRE_TRANSITION);
    series.map(|series| items(&series))
}

#[test]
fn fragment_with_the_name_of_the_zone_at() {
    let noon = "20240603T120000Z 20240603T120000Z 20240603T120000Z";
    assert_eq!(named(65_536), Ok(vec![noon.to_string()]));
}

#[test]
fn fragment_with_the_name_of_the_zone_past() {
    assert_eq!(named(65_537), Err((InputLimit, 4)));
}

/// A file whose TZID is a zone in UTC with a name of so many octets.
fn long(file: &File, name: usize) -> Result<Vec<String>, (Error, usize)> {
    let name = "z".repeat(name);
    let zones = |_: &str| Zone::new(&name, "1", 0, &[]);
    let octets = file.octets();
    let stream = Stream::read(&octets).unwrap();
    let event = stream.events().next().unwrap();
    let series = compile(&event, &zones, None, PRE_TRANSITION);
    series.map(|series| items(&series))
}

/// The text of the override of file B has three dates with the name of the zone:
///
/// * `RECURRENCE-ID;TZID="<name>":20240604T120000` and a line end, 38 octets
/// * the same with `DTSTART`, 32
/// * the same with `DTEND`, 30
///
/// So 65,536 octets leave 65,436 for three names of 21,812.
#[test]
fn override_with_the_name_of_the_zone_at() {
    let changed = "20240604T120000Z 20240604T150000Z 20240604T163000Z";
    let series = long(&b(), 21_812).unwrap();
    assert_eq!((series.len(), &*series[1]), (5, changed));
    assert_eq!(long(&alone(), 21_812), Ok(vec![changed.to_string()]));
}

#[test]
fn override_with_the_name_of_the_zone_past() {
    assert_eq!(long(&b(), 21_813), Err((InputLimit, 11)));
    assert_eq!(long(&alone(), 21_813), Err((InputLimit, 4)));
    // A fault of its lines comes first.
    let early = "DTEND;TZID=America/New_York:20240604T145959";
    let file = b().set(15, early);
    assert_eq!(long(&file, 21_812), Err((Invalid(Reason::EndNotLater), 11)));
    let file = b().set(15, "DTEND:x");
    assert_eq!(
        long(&file, 21_813),
        Err((Invalid(Reason::DateTimeSyntax), 15))
    );
}

/// A cancelled one is written as its key, 38 octets and the name, and
/// `STATUS:CANCELLED` with its line end, 17. Without two lines of the master the
/// override begins on line 9.
#[test]
fn a_cancelled_override_with_the_name_of_the_zone() {
    let file = b().cut([8, 9]).set(14, "STATUS:CANCELLED").cut([15]);
    let noon = "20240603T120000Z 20240603T120000Z 20240603T120000Z";
    assert_eq!(long(&file, 65_481), Ok(vec![noon.to_string()]));
    // With 65,499 the key alone is over the limit.
    for name in [65_482, 65_490, 65_498, 65_499] {
        assert_eq!(long(&file, name), Err((InputLimit, 9)), "{name}");
        let bad = file.clone().after(14, ["SEQUENCE:x"]);
        let expected = Err((Invalid(Reason::IcalSequence), 13));
        assert_eq!(long(&bad, name), expected, "{name}");
    }
    // A cancelled master without times cancels an override that is not.
    let undated = b()
        .after(3, ["METHOD:CANCEL"])
        .cut(7..=8)
        .set(9, "STATUS:CANCELLED")
        .cut([14, 15]);
    assert_eq!(long(&undated, 65_481), Ok(vec![]));
    for name in [65_482, 65_498, 65_499] {
        assert_eq!(long(&undated, name), Err((InputLimit, 10)), "{name}");
    }
}

/// Without a master the name can be longer than the text of any key. The faults
/// of the lines still come first.
#[test]
fn a_key_with_the_name_of_the_zone() {
    let bad = alone().set(14, "DTSTART:x");
    let expected = Err((Invalid(Reason::DateTimeSyntax), 7));
    assert_eq!(long(&bad, 65_498), expected);
    assert_eq!(long(&bad, 65_499), expected);
    // A cancelled one has no faults of its times.
    let cancelled = bad.after(14, ["STATUS:CANCELLED"]);
    assert_eq!(long(&cancelled, 65_481), Ok(vec![]));
    assert_eq!(long(&cancelled, 65_499), Err((InputLimit, 4)));
}
