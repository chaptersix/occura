#![cfg(feature = "ical")]
//! Zones from the VTIMEZONE components of a calendar file.
//!
//! Every expected value is derived by hand from "Zones from a VTIMEZONE" of
//! docs/icalendar.md. The files are its file C with changes by line number, and
//! most tests are its examples. The modes that choose between a definition and
//! a resolver come with the evaluation of events: here a test asks for the
//! definition and compiles the lines of the one event in it.
#[path = "support/file.rs"]
mod file;

use file::File;
use occura::recurrence::ical::{Fault, Stream};
use occura::recurrence::{
    Error, Instant, Limits, LocalDateTime, LocalMapping, Policy, Reason, Schedule, Zone,
    LITERAL_CLOCK, PRE_TRANSITION,
};
use Error::{InputLimit, Invalid, Unsupported};

const C: [&str; 25] = [
    "BEGIN:VCALENDAR",
    "VERSION:2.0",
    "PRODID:-//Example//EN",
    "BEGIN:VTIMEZONE",
    "TZID:Depot",
    "BEGIN:DAYLIGHT",
    "DTSTART:20230312T020000",
    "RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU",
    "TZOFFSETFROM:-0500",
    "TZOFFSETTO:-0400",
    "END:DAYLIGHT",
    "BEGIN:STANDARD",
    "DTSTART:20231105T020000",
    "RRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU",
    "TZOFFSETFROM:-0400",
    "TZOFFSETTO:-0500",
    "END:STANDARD",
    "END:VTIMEZONE",
    "BEGIN:VEVENT",
    "UID:a@example.com",
    "DTSTART;TZID=Depot:20240309T120000",
    "DURATION:PT1H",
    "RRULE:FREQ=DAILY;COUNT=3",
    "END:VEVENT",
    "END:VCALENDAR",
];

fn c() -> File {
    File::new(&C)
}
/// `text` with a blank between lines.
fn lines(text: &str) -> impl Iterator<Item = &str> {
    text.split(' ')
}
fn pair(fault: Fault) -> (Error, usize) {
    (fault.error().clone(), fault.line())
}
fn instant(text: &str) -> Instant {
    text.parse().unwrap()
}

/// What the calendar object of the last event defines for a name.
fn defined(octets: &[u8], name: &str) -> Result<Option<Zone>, (Error, usize)> {
    let stream = Stream::read(octets).map_err(pair)?;
    let event = stream.events().last().unwrap();
    assert_eq!(event.fault(), None);
    event.defined_zone(name).map_err(pair)
}
fn depot(file: &File) -> Zone {
    defined(&file.octets(), "Depot").unwrap().unwrap()
}

/// The starts of the last event, each an hour before its end, in the zone that
/// the file defines for it.
fn starts(file: &File, name: &str, policy: Policy) -> Vec<String> {
    let octets = file.octets();
    let zone = defined(&octets, name).unwrap().unwrap();
    let stream = Stream::read(&octets).unwrap();
    let event = stream.events().last().unwrap();
    let mut fragment = String::new();
    for line in event.components().next().unwrap().lines().unwrap() {
        if ["DTSTART", "DURATION", "RRULE"]
            .iter()
            .any(|name| line.text().starts_with(name))
        {
            fragment.push_str(line.text());
            fragment.push('\n');
        }
    }
    let plan = Schedule::parse(&fragment).unwrap();
    let plan = plan.compile_in(zone, policy).unwrap();
    let window = instant("20240101T000000Z")..instant("20250101T000000Z");
    let page = plan.overlapping(window, Limits::default()).unwrap();
    let items = page.items().iter();
    items
        .map(|item| {
            assert_eq!(
                item.end().unix_seconds() - item.start().unix_seconds(),
                3600
            );
            item.start().to_string()
        })
        .collect()
}
#[track_caller]
fn gives(file: File, expected: &[&str]) {
    assert_eq!(starts(&file, "Depot", PRE_TRANSITION), expected);
}
const DEPOT: [&str; 3] = ["20240309T170000Z", "20240310T160000Z", "20240311T160000Z"];
/// March 9, 10 and 11 with −05:00.
const WINTER: [&str; 3] = ["20240309T170000Z", "20240310T170000Z", "20240311T170000Z"];
/// The same with −04:00.
const SUMMER: [&str; 3] = ["20240309T160000Z", "20240310T160000Z", "20240311T160000Z"];
/// The same with +00:00.
const NOON: [&str; 3] = ["20240309T120000Z", "20240310T120000Z", "20240311T120000Z"];

#[track_caller]
fn faulty(file: File, error: Error, line: usize) {
    let found = defined(&file.octets(), "Depot").map(|zone| zone.is_some());
    assert_eq!(found, Err((error, line)));
}
#[track_caller]
fn undefined(file: File, name: &str) {
    let found = defined(&file.octets(), name).map(|zone| zone.is_some());
    assert_eq!(found, Ok(false));
}

const CONTENT: Error = Invalid(Reason::ContentLine);
const OFFSET: Error = Invalid(Reason::IcalOffset);
const ONSET: Error = Invalid(Reason::IcalOnset);
const OBSERVANCE: Error = Invalid(Reason::IcalObservance);
const CONFLICT: Error = Invalid(Reason::IcalConflict);
const SPACING: Error = Unsupported(Reason::TransitionSpacing);

// ---- when a definition is used ----

#[test]
fn the_definition_of_a_name() {
    gives(c(), &DEPOT);
    undefined(c(), "Annex");
    undefined(c(), "depot");
    let two = lines("END:VCALENDAR BEGIN:VCALENDAR VERSION:2.0");
    undefined(c().after(18, two), "Depot");
}

#[test]
fn the_name_is_decoded() {
    let slash = c()
        .set(5, "TZID:/example.org/Depot")
        .set(21, "DTSTART;TZID=/example.org/Depot:20240309T120000");
    assert_eq!(starts(&slash, "/example.org/Depot", PRE_TRANSITION), DEPOT);
    gives(c().set(5, "TZID;VALUE=TEXT;X-A=1:Depot"), &DEPOT);
    // As a UID is.
    let zone = defined(&c().set(5, r"TZID:a\,b\;c\\d\x").octets(), r"a,b;c\d\x");
    assert_eq!(zone.unwrap().unwrap().name(), r"a,b;c\d\x");
}

#[test]
fn a_definition_without_a_name() {
    undefined(c().set(5, "TZID;X-A:Depot"), "Depot");
    undefined(c().set(5, "TZID:"), "");
    undefined(c().cut([5]), "Depot");
    undefined(c().after(5, ["TZID:Depot"]), "Depot");
    undefined(c().set(5, "TZID:De\u{1}pot"), "De\u{1}pot");
    // A name in an observance is none of the definition.
    undefined(c().cut([5]).after(6, ["TZID:Depot"]), "Depot");
    // It is never examined, whatever its faults.
    undefined(c().cut([5]).set(9, "TZOFFSETFROM:x"), "Depot");
}

#[test]
fn a_definition_only_directly_in_the_object() {
    let inside = c().after(3, ["BEGIN:X-A"]).after(18, ["END:X-A"]);
    undefined(inside, "Depot");
}

#[test]
fn a_definition_after_its_event() {
    let mut file: Vec<_> = C[..3].to_vec();
    file.extend(&C[18..24]);
    file.extend(&C[3..18]);
    file.push(C[24]);
    gives(File::new(&file), &DEPOT);
}

// ---- reading a definition ----

#[test]
fn spellings_and_skipped_lines() {
    let small = c()
        .set(6, "begin:daylight")
        .set(9, "tzoffsetfrom;x-a=1;value=utc-offset:-050000");
    gives(small, &DEPOT);
    gives(c().after(10, ["BEGIN:X-A", "Room 4", "END:X-A"]), &DEPOT);
    gives(c().after(5, ["DTSTART:x"]), &DEPOT);
    let foreign = c().after(10, ["BEGIN:X-A".as_bytes(), b"X-B:\xE9", b"END:X-A"]);
    let read = Stream::read(&foreign.octets()).map(|_| ()).map_err(pair);
    assert_eq!(read, Err((CONTENT, 12)));
    // An observance in another component is none of the definition.
    let nested = lines("BEGIN:X-A BEGIN:STANDARD DTSTART:x END:STANDARD END:X-A");
    gives(c().after(17, nested), &DEPOT);
    gives(
        c().after(10, lines("BEGIN:STANDARD DTSTART:x END:STANDARD")),
        &DEPOT,
    );
}

#[test]
fn malformed_lines() {
    faulty(c().after(5, ["X_A:1"]), CONTENT, 6);
    faulty(c().after(8, ["Room 4"]), CONTENT, 9);
    faulty(c().set(9, "TZOFFSETFROM:-05\u{1}00"), CONTENT, 9);
    // A control character counts only in a property that is read.
    gives(c().after(10, ["TZNAME:\u{1}"]), &DEPOT);
    gives(c().after(5, ["TZURL:\u{1}"]), &DEPOT);
}

#[test]
fn offsets() {
    for value in [
        "-05",
        "-05:00",
        "-0000",
        "-000000",
        "-2400",
        "-0460",
        "-050060",
        "0500",
        "+05000",
        "",
        "+",
        "-0a00",
        "\u{2212}0500",
        "+0500 ",
        " +0500",
    ] {
        faulty(c().set(9, format!("TZOFFSETFROM:{value}")), OFFSET, 9);
        faulty(c().set(10, format!("TZOFFSETTO:{value}")), OFFSET, 10);
    }
    let kind = Unsupported(Reason::ValueType);
    faulty(c().set(9, "TZOFFSETFROM;VALUE=TEXT:-0500"), kind, 9);
    let both = c().set(9, "TZOFFSETFROM:x").set(10, "TZOFFSETTO:y");
    faulty(both, OFFSET, 9);
    let alone = |from: &str, to: &str| {
        let file = c().cut(12..=17).cut([8]).set(7, "DTSTART:20240309T120000");
        depot(&file.set(9, from).set(10, to))
    };
    // The largest offsets, and +00:00.
    let zone = alone("TZOFFSETFROM:+235959", "TZOFFSETTO:-235959");
    assert_eq!(offset(&zone, "20240308T120000Z"), 86_399);
    assert_eq!(offset(&zone, "20240308T120001Z"), -86_399);
    let zone = alone("TZOFFSETFROM:+0000", "TZOFFSETTO:+000001");
    assert_eq!(offset(&zone, "20240309T115959Z"), 0);
    assert_eq!(offset(&zone, "20240309T120000Z"), 1);
}

#[test]
fn missing_and_repeated_properties() {
    let twice = Invalid(Reason::IcalRepeated);
    faulty(c().after(10, ["TZOFFSETTO:-0400"]), twice.clone(), 11);
    faulty(c().after(10, ["TZOFFSETFROM:x"]), twice.clone(), 11);
    // The repetition comes before the parameters.
    faulty(c().after(10, ["DTSTART;TZID=:x"]), twice, 11);
    let rules = Unsupported(Reason::MultipleRules);
    faulty(c().after(10, ["RRULE:x"]), rules, 11);
    faulty(c().cut([9]), OFFSET, 6);
    faulty(c().cut([16]), OFFSET, 12);
    faulty(c().cut([7, 9]), Invalid(Reason::MissingStart), 6);
    let early = c().cut([7]).set(8, "RRULE:FREQ=FORTNIGHTLY");
    faulty(early, Invalid(Reason::Frequency), 7);
    faulty(c().cut(6..=17), OBSERVANCE, 4);
}

#[test]
fn starts_and_extra_onsets() {
    let syntax = Invalid(Reason::DateTimeSyntax);
    let kind = Unsupported(Reason::ValueType);
    for (line, error) in [
        ("DTSTART;TZID=Depot:20230312T020000", ONSET),
        (
            "DTSTART;TZID=:20230312T020000",
            Invalid(Reason::EmptyParameter),
        ),
        ("DTSTART:20230312T070000Z", ONSET),
        ("DTSTART:20230312T070000z", ONSET),
        ("DTSTART:20230312", syntax.clone()),
        ("DTSTART:20230312T020000,20240310T020000", syntax.clone()),
        ("DTSTART;VALUE=DATE:20230312", kind.clone()),
        ("DTSTART;TZID=Depot;VALUE=DATE:20230312", kind.clone()),
        ("DTSTART:20230312T020060", Unsupported(Reason::LeapSecond)),
        ("DTSTART:00000312T020000", Invalid(Reason::DateOrTime)),
        ("DTSTART:20230229T020000", Invalid(Reason::DateOrTime)),
    ] {
        faulty(c().set(7, line), error, 7);
    }
    for (line, error) in [
        ("RDATE:20240310T020000,20240310T070000Z", ONSET),
        ("RDATE;TZID=Depot:x", ONSET),
        ("RDATE:20240310T020000,", syntax),
        ("RDATE;VALUE=PERIOD:20240310T020000/PT1H", kind),
    ] {
        faulty(c().set(8, line), error, 8);
    }
}

#[test]
fn rules_of_an_observance() {
    let rule = |text: &str| c().set(8, format!("RRULE:{text}"));
    let local = "FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20300310T020000";
    faulty(rule(local), Invalid(Reason::UntilType), 8);
    let date = "FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20300310";
    faulty(rule(date), Invalid(Reason::UntilType), 8);
    // The faults of steps 1 to 4 come before that of UNTIL.
    let both = "UNTIL=20300310;COUNT=2;FREQ=DAILY";
    faulty(rule(both), Invalid(Reason::CountWithUntil), 8);
    faulty(
        rule("BYSECOND=60;FREQ=DAILY"),
        Unsupported(Reason::LeapSecond),
        8,
    );
    let refused = Invalid(Reason::Property);
    faulty(c().after(8, ["EXRULE;X-A:\u{1}"]), refused.clone(), 9);
    faulty(c().after(8, ["EXDATE:20240310T020000"]), refused, 9);
    faulty(c().after(8, ["EXDATE"]), CONTENT, 9);
}

/// File C with a second definition after the first: a copy of its unchanged
/// lines 4 to 18.
fn twice() -> File {
    c().after(18, &C[3..18])
}

#[test]
fn several_definitions_of_one_name() {
    gives(twice(), &DEPOT);
    let order = twice().set(8, "RRULE:FREQ=YEARLY;BYDAY=2SU;BYMONTH=3");
    gives(order, &DEPOT);
    let spelled = twice()
        .set(7, "DTSTART:20230312t020000")
        .set(
            8,
            "rrule:wkst=mo;byday=+2su;bymonth=03;interval=1;freq=yearly",
        )
        .set(9, "TZOFFSETFROM:-050000");
    gives(spelled, &DEPOT);
    // RDATE is a set over all its lines, and the names do not count.
    let dates = |file: File, lines: &[&str]| file.after(8, lines);
    let one = dates(twice(), &["RDATE:20220313T020000,20210314T020000"]);
    faulty(one, CONFLICT, 20);
    let mut all = C[..8].to_vec();
    all.push("RDATE:20220313T020000,20210314T020000");
    all.extend(&C[8..18]);
    all.extend(["BEGIN:VTIMEZONE", "TZID:Depot", "BEGIN:STANDARD"]);
    all.extend([
        "RDATE:20210314T020000",
        "RDATE:20220313T020000,20210314T020000",
    ]);
    all.extend(&C[6..10]);
    all.push("END:STANDARD");
    all.extend(&C[11..]);
    gives(File::new(&all), &DEPOT);
}

#[test]
fn definitions_that_differ() {
    let same = twice().set(8, "RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;BYHOUR=2");
    faulty(same, CONFLICT, 19);
    let empty = lines("BEGIN:VTIMEZONE TZID:Depot END:VTIMEZONE");
    faulty(c().after(18, empty), OBSERVANCE, 19);
    // The first is read before the second, and the faults of the zone come
    // after both.
    faulty(twice().set(9, "TZOFFSETFROM:x"), OFFSET, 9);
    let zone = c()
        .after(17, lines("BEGIN:DAYLIGHT DTSTART:20231105T020000 TZOFFSETFROM:-0400 TZOFFSETTO:-0400 END:DAYLIGHT"));
    faulty(zone.clone(), CONFLICT, 4);
    faulty(zone.after(18, &C[3..18]), CONFLICT, 24);
}

// ---- the zone of a definition ----

/// The offset at an instant, found as the difference to the reading that has it.
fn offset(zone: &Zone, at: &str) -> i32 {
    let at = instant(at).unix_seconds();
    let offsets = (-1..=1).flat_map(|days| {
        let Ok(near) = Instant::from_unix(at + days * 86_400) else {
            return vec![];
        };
        let near = near.to_string();
        let near = near.trim_end_matches('Z').parse::<LocalDateTime>().unwrap();
        match zone.preview(near).unwrap().mapping() {
            LocalMapping::Unique { offset } => vec![offset],
            LocalMapping::Gap(change) | LocalMapping::Overlap(change) => {
                vec![change.before, change.after]
            }
        }
    });
    let zone = zone.clone();
    let mut found: Vec<_> = offsets
        .filter(|&offset| {
            let reading = Instant::from_unix(at + i64::from(offset)).unwrap();
            let start = reading.to_string();
            let start = start.trim_end_matches('Z');
            let name = zone.name();
            let plan = Schedule::parse(&format!("DTSTART;TZID={name}:{start}")).unwrap();
            let both = Policy {
                overlap: occura::recurrence::Overlap::Both,
                ..LITERAL_CLOCK
            };
            let plan = plan.compile_in(zone.clone(), both).unwrap();
            plan.matches(Instant::from_unix(at).unwrap(), 10).unwrap()
        })
        .collect();
    found.dedup();
    assert_eq!(found.len(), 1, "one offset at an instant");
    found[0]
}

#[test]
fn gaps_and_overlaps() {
    let event = |start: &str| c().set(21, format!("DTSTART;TZID=Depot:{start}"));
    let gap = event("20240309T023000");
    gives(
        gap.clone(),
        &["20240309T073000Z", "20240310T073000Z", "20240311T063000Z"],
    );
    assert_eq!(
        starts(&gap, "Depot", LITERAL_CLOCK),
        ["20240309T073000Z", "20240311T063000Z", "20240312T063000Z"]
    );
    gives(
        event("20241102T013000"),
        &["20241102T053000Z", "20241103T053000Z", "20241104T063000Z"],
    );
    let after = event("20241103T023000").cut([23]);
    gives(after.clone(), &["20241103T073000Z"]);
    gives(after.set(15, "TZOFFSETFROM:-0500"), &["20241103T063000Z"]);
}

#[test]
fn bounds_of_a_rule() {
    gives(c().cut([8, 14]), &WINTER);
    let rule = |bound: &str| {
        let rule = format!("RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;{bound}");
        c().set(8, rule)
    };
    gives(rule("UNTIL=20240310T070000Z"), &DEPOT);
    gives(rule("UNTIL=20240310T065959Z"), &WINTER);
    // January 1, 1601 is not an instance and spends no COUNT.
    let old = |bound: &str| rule(bound).set(7, "DTSTART:16010101T020000");
    gives(old("COUNT=424"), &DEPOT);
    gives(old("COUNT=423"), &WINTER);
}

#[test]
fn positions_in_whole_periods() {
    let sundays = c()
        .set(7, "DTSTART:16010311T020000")
        .set(8, "RRULE:FREQ=YEARLY;BYDAY=SU;BYMONTH=3;BYSETPOS=2")
        .set(13, "DTSTART:16011104T020000")
        .set(14, "RRULE:FREQ=YEARLY;BYDAY=SU;BYMONTH=11;BYSETPOS=1");
    gives(sundays, &DEPOT);
    // Days outside years 1 to 9999 take no position.
    let first = c()
        .set(7, "DTSTART:00010101T000000")
        .set(
            8,
            "RRULE:FREQ=WEEKLY;WKST=SU;BYDAY=SU,MO;BYSETPOS=1;UNTIL=00010102T000000Z",
        )
        .cut(12..=17);
    gives(first, &SUMMER);
    let last = c()
        .set(7, "DTSTART:99991227T000000")
        .set(8, "RRULE:FREQ=WEEKLY;BYDAY=FR,SA;BYSETPOS=-1")
        .cut(12..=17);
    gives(last.clone(), &WINTER);
    assert_eq!(offset(&depot(&last), "99991230T235959Z"), -18_000);
}

#[test]
fn extra_onsets() {
    gives(c().set(8, "RDATE:20240310T020000,20250309T020000"), &DEPOT);
    let before = c()
        .set(7, "DTSTART:20240310T020000")
        .set(8, "RDATE:20230312T020000");
    gives(before, &DEPOT);
}

/// March 10, 2024 is given by the RDATE alone, a year before the start. It is the
/// onset at 07:00Z to −04:00, so noon is 17:00Z on March 9 and 16:00Z after that.
/// Without it −05:00 would hold from November 5, 2023 until March 9, 2025.
#[test]
fn an_extra_onset_before_the_start() {
    let alone = c()
        .set(7, "DTSTART:20250309T020000")
        .set(8, "RDATE:20240310T020000");
    gives(alone, &DEPOT);
    // March 9, 2025 is the second Sunday, so this rule begins with its start.
    let ruled = c()
        .set(7, "DTSTART:20250309T020000")
        .after(8, ["RDATE:20240310T020000"]);
    gives(ruled, &DEPOT);
    let without = c().set(7, "DTSTART:20250309T020000");
    gives(without, &WINTER);
}

#[test]
fn observances_that_overlap() {
    gives(
        c().set(16, "TZOFFSETTO:-045602"),
        &["20240309T165602Z", "20240310T160000Z", "20240311T160000Z"],
    );
    let third = lines(
        "BEGIN:DAYLIGHT DTSTART:20240201T000000 TZOFFSETFROM:-0500 TZOFFSETTO:-0300 END:DAYLIGHT",
    );
    gives(
        c().after(17, third),
        &["20240309T150000Z", "20240310T160000Z", "20240311T160000Z"],
    );
    let same = lines(
        "BEGIN:STANDARD DTSTART:20231105T010000 TZOFFSETFROM:-0500 TZOFFSETTO:-0500 END:STANDARD",
    );
    gives(c().after(17, same), &DEPOT);
}

#[test]
fn a_rule_goes_on_from_a_start_that_it_does_not_generate() {
    // Every second month from May 2023, on the 2nd at 02:00 like the start. June
    // is not one of them, so the first onset is July 2 at 07:00Z.
    let file = c()
        .set(7, "DTSTART:20230502T020000")
        .set(8, "RRULE:FREQ=MONTHLY;INTERVAL=2;BYMONTH=6,7;COUNT=1")
        .cut(12..=17);
    let zone = depot(&file);
    assert_eq!(offset(&zone, "20230702T065959Z"), -18_000);
    assert_eq!(offset(&zone, "20230702T070000Z"), -14_400);
    // March 11, 2024 is a Monday. The next Sunday is March 17, 07:00Z.
    let later = c()
        .set(7, "DTSTART:20240311T020000")
        .set(8, "RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=SU;COUNT=1")
        .cut(12..=17);
    let zone = depot(&later);
    assert_eq!(offset(&zone, "20240317T065959Z"), -18_000);
    assert_eq!(offset(&zone, "20240317T070000Z"), -14_400);
}

/// One observance, with these lines 7 to 10.
fn single(start: &str, rule: &str, from: &str, to: &str) -> File {
    let file = c().cut(12..=17).set(7, format!("DTSTART:{start}"));
    let file = if rule.is_empty() {
        file.cut([8])
    } else {
        file.set(8, rule)
    };
    file.set(9, format!("TZOFFSETFROM:{from}"))
        .set(10, format!("TZOFFSETTO:{to}"))
}

#[test]
fn the_ends_of_the_supported_years() {
    // 00:30 with +01:00 is before the first instant, and 01:00 is at it.
    for start in ["00010101T003000", "00010101T010000"] {
        let zone = depot(&single(start, "", "+0100", "+0200"));
        assert_eq!(offset(&zone, "00010102T000000Z"), 7200);
        // The text is `7200` alone.
        assert_eq!(zone.version(), "vtimezone-e6991be17c52eb2c");
    }
    // The last second is an onset. A second later there is none at all.
    let last = depot(&single("99991231T225959", "", "-0100", "-0200"));
    assert_eq!(offset(&last, "99991231T225958Z"), -3600);
    faulty(
        single("99991231T230000", "", "-0100", "-0200"),
        OBSERVANCE,
        4,
    );
}

#[test]
fn faults_of_the_zone() {
    // UNTIL is a second before the only label.
    let never = "RRULE:FREQ=DAILY;UNTIL=20240310T065959Z";
    faulty(
        single("20240310T020000", never, "-0500", "-0400"),
        OBSERVANCE,
        4,
    );
    // 48 hours between two changes, and a second less.
    let second = |start: &str| {
        let text = format!(
            "BEGIN:STANDARD DTSTART:{start} TZOFFSETFROM:+0000 TZOFFSETTO:+0000 END:STANDARD"
        );
        let file = single("20240309T000000", "", "+0000", "+0100");
        file.after(11, text.split(' '))
    };
    assert_eq!(
        offset(&depot(&second("20240311T000000")), "20240311T000000Z"),
        0
    );
    faulty(second("20240310T235959"), SPACING, 4);
    // One instant with two offsets comes before the distance.
    faulty(second("20240309T000000"), CONFLICT, 4);
}

#[test]
fn versions() {
    // The two that the document derives.
    let zone = depot(&single("20240309T000000", "", "+0100", "+0100"));
    assert_eq!(zone.version(), "vtimezone-738d78024b6d673c");
    let zone = depot(&c().cut([8, 14]));
    assert_eq!(zone.version(), "vtimezone-7fe0f7086ebc9de3");
    assert_eq!(zone.name(), "Depot");
}

// ---- limits ----

fn many_observances(n: usize) -> File {
    let one =
        "BEGIN:STANDARD DTSTART:20231105T020000 TZOFFSETFROM:-0400 TZOFFSETTO:-0500 END:STANDARD";
    c().after(17, (0..n).flat_map(|_| one.split(' ')))
}
#[test]
fn observances_at() {
    gives(many_observances(1022), &DEPOT);
}
#[test]
fn observances_past() {
    faulty(many_observances(1023), InputLimit, 5128);
}

fn many_properties(n: usize) -> File {
    c().after(10, std::iter::repeat_n("COMMENT:x", n))
}
#[test]
fn properties_at() {
    gives(many_properties(4092), &DEPOT);
}
#[test]
fn properties_past() {
    faulty(many_properties(4093), InputLimit, 4103);
}

fn many_parameters(n: usize) -> File {
    c().set(9, format!("TZOFFSETFROM{}:-0500", ";X-A=1".repeat(n)))
}
#[test]
fn parameters_at() {
    gives(many_parameters(64), &DEPOT);
}
#[test]
fn parameters_past() {
    faulty(many_parameters(65), InputLimit, 9);
}

fn long_rule(zeros: usize) -> File {
    // 23 octets, the zeros and a digit.
    let rule = format!("FREQ=YEARLY;WKST=MO;COUNT={}2", "0".repeat(zeros));
    assert_eq!(rule.len(), 27 + zeros);
    c().set(8, format!("RRULE:{rule}"))
}
#[test]
fn rule_text_at() {
    // Onsets on March 12 of 2023 and 2024, so March 9 to 11 are in winter.
    gives(long_rule(65_509), &WINTER);
}
#[test]
fn rule_text_past() {
    faulty(long_rule(65_510), InputLimit, 8);
}

fn from_1970(rule: &str) -> File {
    single("19700101T000000", rule, "+0000", "+0000")
}
fn many_periods(day: u32) -> File {
    from_1970(&format!(
        "RRULE:FREQ=DAILY;BYMONTH=1;BYMONTHDAY=1;UNTIL={day}T000000Z"
    ))
}
fn weighted_periods(day: u32) -> File {
    from_1970(&format!(
        "RRULE:FREQ=DAILY;BYMONTH=1;BYMONTHDAY=1;BYHOUR=0,12;BYSETPOS=1;UNTIL={day}T000000Z"
    ))
}
#[test]
fn periods_at() {
    gives(many_periods(47_071_128), &NOON);
    gives(weighted_periods(33_381_214), &NOON);
}
#[test]
fn periods_past() {
    faulty(many_periods(47_071_129), InputLimit, 4);
    faulty(weighted_periods(33_381_215), InputLimit, 4);
    let positions = "RRULE:FREQ=YEARLY;BYHOUR=0,6,12,18;BYSETPOS=-1";
    faulty(c().set(8, positions), InputLimit, 4);
}

fn many_onsets(day: u32) -> File {
    from_1970(&format!("RRULE:FREQ=DAILY;UNTIL={day}T000000Z"))
}
#[test]
fn onsets_at() {
    gives(many_onsets(21_490_606), &NOON);
}
#[test]
fn onsets_past() {
    faulty(many_onsets(21_490_607), InputLimit, 4);
}

/// Each rule would take hours or years to expand, and its periods are found by
/// the formula. A rule that is expanded first does not end in this test.
#[test]
fn periods_are_counted_before_a_rule_is_expanded() {
    for rule in [
        // 253,402,300,800 seconds without a label.
        "RRULE:FREQ=SECONDLY;BYMONTH=2;BYMONTHDAY=30",
        "RRULE:FREQ=MINUTELY;BYMONTH=2;BYMONTHDAY=30",
        // The first label ends it, but COUNT has no effect on the periods.
        "RRULE:FREQ=SECONDLY;COUNT=1",
    ] {
        faulty(from_1970(rule), InputLimit, 4);
    }
}

/// An observance without a change of offset, from `start` with `rule`.
fn unchanged(start: &str, rule: &str) -> [String; 6] {
    [
        "BEGIN:STANDARD".into(),
        format!("DTSTART:{start}"),
        format!("RRULE:{rule}"),
        "TZOFFSETFROM:+0000".into(),
        "TZOFFSETTO:+0000".into(),
        "END:STANDARD".into(),
    ]
}
/// File C with these observances in place of its own.
fn observances(all: &[[String; 6]]) -> File {
    c().cut(6..=17).after(5, all.iter().flatten())
}
/// Yearly rules from 1601. Each has one onset and 9,999 − 1,601 + 1 = 8,399
/// periods of 366 days, 3,074,034 days, whatever COUNT says.
fn yearly(rules: usize) -> Vec<[String; 6]> {
    vec![unchanged("16010101T000000", "FREQ=YEARLY;COUNT=1"); rules]
}
/// Five yearly rules, 15,370,170 days, and rules without a label for the 629,830
/// days that are left.
fn many_days(rest: &[(&str, &str)]) -> File {
    let mut all = yearly(5);
    all.extend(rest.iter().map(|&(start, rule)| unchanged(start, rule)));
    observances(&all)
}
/// 629,830 seconds are 7 days, 6 hours, 57 minutes and 10 seconds. A period of a
/// second is one day here, also the eighth day has 25,030 of them.
fn days_of_seconds(until: &str) -> File {
    let rule = format!("FREQ=SECONDLY;BYMONTH=2;UNTIL={until}Z");
    many_days(&[("20250101T000000", &rule)])
}
/// 89,975 weeks are 629,825 days and leave five. From Monday, January 6, 2025
/// are four cycles of 20,871 weeks to January 6, 3625, and 6,490 weeks more to
/// Monday, May 26, 3749: 89,974 weeks after the first.
fn days_of_weeks(days: &str) -> File {
    let days = format!("FREQ=DAILY;BYMONTH=2;UNTIL={days}T000000Z");
    let weeks = "FREQ=WEEKLY;BYDAY=MO;BYSETPOS=2;UNTIL=37490526T000000Z";
    many_days(&[("20250106T000000", weeks), ("20250101T000000", &days)])
}
/// 20,317 months are 629,827 days and leave three. From January 2025 to January
/// 3718 are 1,693 years, 20,316 months after the first.
fn days_of_months(days: &str) -> File {
    let days = format!("FREQ=DAILY;BYMONTH=2;UNTIL={days}T000000Z");
    let months = "FREQ=MONTHLY;BYMONTH=2;BYMONTHDAY=30;UNTIL=37180101T000000Z";
    many_days(&[("20250101T000000", months), ("20250101T000000", &days)])
}
#[test]
fn period_days_at() {
    gives(days_of_seconds("20250108T065709"), &NOON);
    gives(days_of_weeks("20250105"), &NOON);
    gives(days_of_months("20250103"), &NOON);
}
#[test]
fn period_days_past() {
    faulty(days_of_seconds("20250108T065710"), InputLimit, 4);
    faulty(days_of_weeks("20250106"), InputLimit, 4);
    faulty(days_of_months("20250104"), InputLimit, 4);
    // 6 × 3,074,034 = 18,444,204 days.
    faulty(observances(&yearly(6)), InputLimit, 4);
}

/// The rules would search 366 million days, which takes many seconds, and their
/// 999,900 periods are within the other limit. The days are found by the formula,
/// so the refusal is immediate. An expansion that came first would not answer in
/// the time that this test waits.
#[test]
fn days_are_counted_before_a_rule_is_expanded() {
    let never = "FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30";
    let file = observances(&vec![unchanged("00010101T000000", never); 100]);
    let (answer, found) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let found = defined(&file.octets(), "Depot").map(|zone| zone.is_some());
        answer.send(found)
    });
    let found = found.recv_timeout(std::time::Duration::from_secs(10));
    assert_eq!(found, Ok(Err((InputLimit, 4))));
}

/// A year of seconds in front of the start is no work either.
#[test]
fn labels_before_the_start_are_skipped() {
    let all = |n: usize| (0..n).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    let rule = format!(
        "RRULE:FREQ=YEARLY;BYMONTHDAY={};BYHOUR={};BYMINUTE={};BYSECOND={};COUNT=1",
        all(32).trim_start_matches("0,"),
        all(24),
        all(60),
        all(60)
    );
    let one = format!(
        "BEGIN:STANDARD DTSTART:99991231T000000 {rule} \
         TZOFFSETFROM:+0000 TZOFFSETTO:+0000 END:STANDARD"
    );
    let file = c().after(17, (0..1022).flat_map(|_| one.split_whitespace()));
    // The last day of the last year is far from the event.
    gives(file, &DEPOT);
}
