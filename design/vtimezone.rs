//! The tests of the model of the zones that a calendar file defines. Nothing here uses
//! Occura. `vtimezone_compared.rs` compares the model with the evaluator.
//!
//! `examples!` holds every example of file C in `docs/icalendar.md` with the outcome
//! that the document states and a sentence of the document that decides it.
//! `the_examples_are_those_of_the_profile` compares the inputs and the outcomes with the
//! tables, and the sentences with the text. The other examples are in `ical.rs`.
//!
//! The instants, and every expected value of the other tests, were derived by hand from
//! that document and from a calendar. Never paste what the model printed.
#[allow(dead_code)]
#[path = "vtimezone_reference.rs"]
mod vtimezone_reference;

use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use std::collections::{BTreeMap, BTreeSet};
use vtimezone_reference::ical_reference::duration_reference::LITERAL_CLOCK;
use vtimezone_reference::ical_reference::enumeration::{Frequency, Rule};
use vtimezone_reference::ical_reference::*;
use vtimezone_reference::*;

const PROFILE: &str = include_str!("../docs/icalendar.md");

/// "Notation of the examples".
const FILE_C: [&str; 25] = [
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

/// Items are written `MMDD HHMM-HHMM`, in UTC and 2024. Another year stands in front, and
/// seconds stand behind if there are any.
type Items = &'static [&'static str];
/// "The depot series".
const DEPOT: Items = &["0309 1700-1800", "0310 1600-1700", "0311 1600-1700"];
/// The same without the change of March 10, 2024.
const STANDARD_TIME: Items = &["0309 1700-1800", "0310 1700-1800", "0311 1700-1800"];

/// The BEGIN line of a row, and its items or its fault.
type Answer = (usize, Result<Items, &'static str>);

enum Want {
    /// What the text of the outcome says.
    Stated,
    /// One row.
    Items(Items),
    Rows(&'static [Answer]),
}
use Want::*;

// ---------------------------------------------------------------- running the model

fn instant(text: &str) -> i64 {
    let time = chrono::NaiveDateTime::parse_from_str(text, "%Y%m%dT%H%M%SZ");
    time.unwrap().and_utc().timestamp()
}

/// A clock reading.
fn label(text: &str) -> i64 {
    instant(&format!("{text}Z"))
}

fn shown(from: i64, to: i64) -> String {
    let time = |t: i64| chrono::DateTime::from_timestamp(t, 0).unwrap();
    let year = match time(from).format("%Y").to_string().as_str() {
        "2024" => "",
        _ => "%Y",
    };
    let clock = match (from % 60, to % 60) {
        (0, 0) => "%H%M",
        _ => "%H%M%S",
    };
    let begin = time(from)
        .format(&format!("{year}%m%d {clock}"))
        .to_string();
    format!("{begin}-{}", time(to).format(clock))
}

fn name_of(fault: Fault) -> String {
    match fault {
        Fault::Invalid(Some(reason)) => format!("Invalid({reason})"),
        Fault::Unsupported(Some(reason)) => format!("Unsupported({reason})"),
        other => format!("{other:?}"),
    }
}

fn said(error: Error) -> String {
    format!("{} at {}", name_of(error.fault), error.line)
}

type Built = Result<Vec<String>, String>;

fn context(zones: Zones) -> Context {
    Context {
        zones,
        projection: None,
        policy: PRE_TRANSITION,
    }
}

/// Every row with its BEGIN line, or the fault of the stream.
fn rows(stream: &[u8], mode: Mode, context: Context) -> Result<Vec<(usize, Built)>, String> {
    let file = File::read(stream).map_err(said)?;
    let built = |row: &Row| {
        let series = file.compile(row, mode, context).map_err(said)?;
        let items = series.items(instant("20241231T000000Z")).map_err(name_of)?;
        Ok(items.iter().map(|i| shown(i.start, i.end)).collect())
    };
    Ok(file.rows.iter().map(|r| (r.line, built(r))).collect())
}

/// The items or the fault of the only row, in the mode *unknown names*.
fn row(stream: &[u8]) -> Built {
    let mut rows = rows(stream, Mode::UnknownNames, context(&iana)).expect("no stream fault");
    assert_eq!(rows.len(), 1);
    rows.remove(0).1
}

fn items(items: Items) -> Built {
    Ok(items.iter().map(|item| item.to_string()).collect())
}

fn fault(text: &str) -> Built {
    Err(text.to_string())
}

/// `<0D>` is one octet.
fn octets(text: &str) -> Vec<u8> {
    let mut parts = text.split('<');
    let mut out = parts.next().unwrap().as_bytes().to_vec();
    for part in parts {
        let (octet, rest) = part.split_once('>').expect("an octet");
        out.push(u8::from_str_radix(octet, 16).expect("two digits"));
        out.extend(rest.bytes());
    }
    out
}

fn stream<T: AsRef<str>>(lines: &[T]) -> Vec<u8> {
    let line = |line: &T| [octets(line.as_ref()), b"\r\n".to_vec()].concat();
    lines.iter().flat_map(line).collect()
}

/// Reads "C: 7 = `X` and 9 + `X`, `Y` and 3 −", and returns the text after it.
fn changed(input: &str) -> (Vec<u8>, &str) {
    let mut rest = input.strip_prefix('C').expect("file C");
    // What stands in the place of each line, with what follows it.
    let mut lines: Vec<Vec<String>> = FILE_C.iter().map(|l| vec![l.to_string()]).collect();
    let mut before = ": ";
    while let Some(change) = rest.strip_prefix(before) {
        before = " and ";
        let (number, after) = change.split_once(' ').expect("a line number");
        let line = &mut lines[number.parse::<usize>().expect("a line number") - 1];
        if let Some(after) = after.strip_prefix('−') {
            line.clear();
            rest = after;
            continue;
        }
        let copies = [
            "+ a copy of lines 4 to 18",
            "+ a copy of the unchanged lines 4 to 18",
        ];
        if let Some(after) = copies.iter().find_map(|copy| after.strip_prefix(copy)) {
            line.extend(FILE_C[3..18].iter().map(|l| l.to_string()));
            rest = after;
            continue;
        }
        let (sign, mut after) = after.split_at(1);
        let mut given = Vec::new();
        let mut mark = " `";
        while let Some(text) = after.strip_prefix(mark) {
            let (text, next) = text.split_once('`').expect("a closing mark");
            given.push(text.to_string());
            (after, mark) = (next, ", `");
        }
        match (sign, &given[..]) {
            ("=", [_]) => *line = given,
            ("+", [_, ..]) => line.extend(given),
            _ => panic!("{input}"),
        }
        rest = after;
    }
    (stream(&lines.concat()), rest)
}

fn change(input: &str) -> Vec<u8> {
    let (stream, rest) = changed(input);
    assert_eq!(rest, "", "{input}");
    stream
}

/// Runs one example of the document.
fn example(input: &str, outcome: &str, want: Want) {
    let (stream, rest) = changed(input);
    let broken = |name: &str| match name {
        "Depot" => Err(Fault::OutOfRange),
        name => iana(name),
    };
    let mut mode = Mode::UnknownNames;
    let mut context = context(&iana);
    match rest {
        "" | ", unchanged" => {}
        ", in the mode *always*" => mode = Mode::Always,
        ", in the mode *resolver only*" => mode = Mode::ResolverOnly,
        ", with the policy LITERAL_CLOCK" => context.policy = LITERAL_CLOCK,
        ", with a resolver that answers `Depot` with `OutOfRange`" => context.zones = &broken,
        rest => panic!("{rest}"),
    }
    let found = rows(&stream, mode, context);
    let one = |answer: Built| {
        let found = found.as_ref().unwrap_or_else(|e| panic!("{input}: {e}"));
        let found: Vec<&Built> = found.iter().map(|row| &row.1).collect();
        assert_eq!(found, [&answer], "{input}");
    };
    match want {
        Items(want) => one(items(want)),
        Rows(want) => {
            let answer = |a: &Answer| (a.0, a.1.map_or_else(fault, items));
            let want: Vec<_> = want.iter().map(answer).collect();
            assert_eq!(found, Ok(want), "{input}");
        }
        Stated if outcome.starts_with("The depot series") => {
            one(items(DEPOT));
            if outcome.ends_with("the zone has the version of file C") {
                let version = |file: &[u8]| defined(file).unwrap().version;
                assert_eq!(version(&stream), version(&change("C")));
            }
        }
        Stated => {
            let (place, rest) = outcome.split_once(" `").expect("Row or Stream");
            let (error, rest) = rest.split_once("`, line ").expect("an error and a line");
            let line: String = rest.chars().take_while(char::is_ascii_digit).collect();
            let error = format!("{error} at {line}");
            match place {
                "Row" => one(Err(error)),
                "Stream" => assert_eq!(found, Err(error), "{input}"),
                _ => panic!("{outcome}"),
            }
        }
    }
}

/// The zone that the first object defines for Depot.
fn defined(stream: &[u8]) -> Result<Defined, String> {
    let file = File::read(stream).map_err(said)?;
    let zone = file.definition(&file.rows[0], "Depot");
    zone.expect("a definition").map_err(said)
}

// ---------------------------------------------------------------- the examples

/// One test for each row of a table, in the order of the document: the input, the
/// outcome, and a sentence that decides it.
macro_rules! examples {
    ($($name:ident($input:expr, $outcome:expr, $sentence:expr, $want:expr);)*) => {
        const TEXTS: &[(&str, &str, &str)] = &[$(($input, $outcome, $sentence)),*];

        mod examples {
            use super::*;

            $(#[test]
            fn $name() {
                example($input, $outcome, $want);
            })*
        }
    };
}

examples! {
    // New York changes at 2024-03-10T07:00Z too, so its instants are those of the depot.
    choice_44_a_known_name_is_the_resolvers(
        r#"C: 5 = `TZID:America/New_York` and 10 = `TZOFFSETTO:-0300` and 21 = `DTSTART;TZID=America/New_York:20240309T120000`"#,
        r#"The depot series"#,
        r#"| *unknown names* | That of the resolver."#,
        Stated
    );
    choice_45_another_error_of_the_resolver(
        r#"C, with a resolver that answers `Depot` with `OutOfRange`"#,
        r#"Row `OutOfRange`, line 19"#,
        r#"Any other error of the resolver is the error of the row, in the mode *unknown names* too."#,
        Stated
    );
    choice_46_an_unused_definition_is_not_examined(
        r#"C: 9 = `TZOFFSETFROM:0500` and 21 = `DTSTART;TZID=America/New_York:20240309T120000`"#,
        r#"The depot series"#,
        r#"A definition that no row asks for is not examined, and a fault in it has no effect."#,
        Stated
    );
    choice_47_a_fault_names_a_line_of_the_definition(
        r#"C: 9 = `TZOFFSETFROM:0500`"#,
        r#"Row `Invalid(IcalOffset)`, line 9"#,
        r#"**The line of a fault** of a definition is a line of the definition"#,
        Stated
    );
    choice_48_two_tzids_define_nothing(
        r#"C: 5 + `TZID:Annex`"#,
        r#"Row `MissingZone`, line 20"#,
        r#"A VTIMEZONE has a name if exactly one well-formed line directly in it has the name TZID"#,
        Stated
    );
    choice_49_the_name_is_decoded(
        r#"C: 5 = `TZID:Depot\, North` and 21 = `DTSTART;TZID="Depot, North":20240309T120000`"#,
        r#"The depot series"#,
        r#"It equals the TZID of a date if the two decoded texts have the same octets."#,
        Stated
    );
    choice_50_definitions_that_differ(
        r#"C: 18 + `BEGIN:VTIMEZONE`, `TZID:Depot`, `BEGIN:STANDARD`, `DTSTART:19700101T000000`, `TZOFFSETFROM:+0900`, `TZOFFSETTO:+0900`, `END:STANDARD`, `END:VTIMEZONE`"#,
        r#"Row `Invalid(IcalConflict)`, line 19"#,
        r#"If the two are not **equal as read**, the fault is `Invalid(IcalConflict)` and names the BEGIN line of the later one."#,
        Stated
    );
    // The first onset is that of March 12, 2023, from -05:00. Noon is 17:00Z.
    choice_51_before_the_first_onset(
        r#"C: 21 = `DTSTART;TZID=Depot:20230102T120000`"#,
        r#"January 2, 3 and 4, 2023, from 17:00Z to 18:00Z"#,
        r#"Before the first onset the TZOFFSETFROM of that onset holds."#,
        Items(&["20230102 1700-1800", "20230103 1700-1800", "20230104 1700-1800"])
    );
    choice_52_a_start_that_is_no_onset(
        r#"C: 7 = `DTSTART:16010101T020000` and 13 = `DTSTART:16010101T020000`"#,
        r#"The depot series"#,
        r#"A start that its rule does not generate is no onset and does not spend COUNT."#,
        Stated
    );
    // The onset of November is an hour later, and March is as it was.
    choice_53_an_offset_from_that_is_not_in_force(
        r#"C: 15 = `TZOFFSETFROM:-0500`"#,
        r#"The depot series"#,
        r#"TZOFFSETFROM has no other use. It need not equal the offset in force before the onset."#,
        Stated
    );
    choice_54_two_offsets_at_one_onset(
        r#"C: 17 + `BEGIN:STANDARD`, `DTSTART:20231105T020000`, `TZOFFSETFROM:-0400`, `TZOFFSETTO:-0600`, `END:STANDARD`"#,
        r#"Row `Invalid(IcalConflict)`, line 4"#,
        r#"two observances have an onset at one instant, with different TZOFFSETTO: `Invalid(IcalConflict)`"#,
        Stated
    );
    // November 6, 05:00Z is 23 hours after the change, and is none itself.
    choice_55_an_onset_without_a_change(
        r#"C: 17 + `BEGIN:STANDARD`, `DTSTART:20231106T000000`, `TZOFFSETFROM:-0500`, `TZOFFSETTO:-0500`, `END:STANDARD`"#,
        r#"The depot series"#,
        r#"An onset that does not change the offset is not in it."#,
        Stated
    );
    choice_56_changes_too_close(
        r#"C: 17 + `BEGIN:STANDARD`, `DTSTART:20231106T000000`, `TZOFFSETFROM:-0500`, `TZOFFSETTO:-0600`, `END:STANDARD`"#,
        r#"Row `Unsupported(TransitionSpacing)`, line 4"#,
        r#"two neighbouring changes of the table are less than 172,800 seconds, 48 hours, apart: `Unsupported(TransitionSpacing)`"#,
        Stated
    );
    choice_57_exdate_in_an_observance(
        r#"C: 14 + `EXDATE:20241103T020000`"#,
        r#"Row `Invalid(Property)`, line 15"#,
        r#"it is an EXDATE or EXRULE in an observance: `Invalid(Property)`."#,
        Stated
    );
    choice_58_names_have_no_effect(
        r#"C: 6 = `BEGIN:STANDARD` and 10 + `TZNAME:Summer` and 11 = `END:STANDARD`"#,
        r#"The depot series"#,
        r#"STANDARD, DAYLIGHT and TZNAME have no effect on any answer."#,
        Stated
    );
    choice_59_a_second_rule(
        r#"C: 8 + `RRULE:FREQ=YEARLY;BYMONTH=9;BYDAY=1SU`"#,
        r#"Row `Unsupported(MultipleRules)`, line 9"#,
        r#"A second RRULE is `Unsupported(MultipleRules)`"#,
        Stated
    );
    // An hourly rule has 8,766 periods a year, so the limit is passed in 115 years.
    choice_60_periods_without_a_label(
        r#"C: 8 = `RRULE:FREQ=HOURLY;BYMONTH=2;BYMONTHDAY=30`"#,
        r#"Row `InputLimit`, line 4"#,
        r#"[the weighted periods](#periods-of-a-definition) are more than 1,000,000: `InputLimit`"#,
        Stated
    );
    // The onset is one hour before the first second. Noon with +01:00 is 11:00Z.
    choice_61_an_onset_before_the_first_second(
        r#"C: 7 = `DTSTART:00010101T000000` and 8 = `TZNAME:X` and 9 = `TZOFFSETFROM:+0100` and 10 = `TZOFFSETTO:+0100` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        r#"March 9, 10 and 11 from 11:00Z to 12:00Z"#,
        r#"An onset at or before *first* counts for the offset at *first*."#,
        Items(&["0309 1100-1200", "0310 1100-1200", "0311 1100-1200"])
    );
    // UNTIL is before March 2023, where the rule has its first label.
    choice_62_no_onset(
        r#"C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20230101T000000Z` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        r#"Row `Invalid(IcalObservance)`, line 4"#,
        r#"there is no onset at all: `Invalid(IcalObservance)`"#,
        Stated
    );
    choice_63_a_name_does_not_change_the_version(
        r#"C: 10 + `TZNAME:EDT`"#,
        r#"The depot series, and the zone has the version of file C"#,
        r#"Two definitions with the same offsets at all times so have one version."#,
        Stated
    );
    // The onset is 07:00Z. With -04:00 from then on 03:00 is 07:00Z.
    choice_64_the_offset_at_an_onset(
        r#"C: 21 = `DTSTART;TZID=Depot:20240310T030000` and 23 −"#,
        r#"One item, March 10 from 07:00Z to 08:00Z"#,
        r#"The offset changes at the onset itself."#,
        Items(&["0310 0700-0800"])
    );
    file_c(
        r#"C, unchanged"#,
        r#"The depot series"#,
        r#"March 9, 2024 from 17:00Z to 18:00Z, and March 10 and 11 from 16:00Z to 17:00Z"#,
        Stated
    );
    resolver_only(
        r#"C, in the mode *resolver only*"#,
        r#"Row `MissingZone`, line 19"#,
        r#"That of the resolver. No definition is examined"#,
        Stated
    );
    always(
        r#"C, in the mode *always*"#,
        r#"The depot series"#,
        r#"| *always* | That of the definition of N in O."#,
        Stated
    );
    another_name(
        r#"C: 21 = `DTSTART;TZID=Annex:20240309T120000`"#,
        r#"Row `MissingZone`, line 19"#,
        r#"If O has none, the error stays `MissingZone`"#,
        Stated
    );
    names_have_their_case(
        r#"C: 21 = `DTSTART;TZID=depot:20240309T120000`"#,
        r#"Row `MissingZone`, line 19"#,
        r#"It equals the TZID of a date if the two decoded texts have the same octets."#,
        Stated
    );
    floating_start(
        r#"C: 21 = `DTSTART:20240309T120000`"#,
        r#"Row `MissingZone`, line 19. No projection zone is given"#,
        r#"A floating or DATE value uses the projection zone, never a definition."#,
        Stated
    );
    definition_in_another_object(
        r#"C: 18 + `END:VCALENDAR`, `BEGIN:VCALENDAR`, `VERSION:2.0`"#,
        r#"Row `MissingZone`, line 22. The definition is in the first object"#,
        r#"Definitions serve only the TZIDs of their own object."#,
        Stated
    );
    name_with_a_slash(
        r#"C: 5 = `TZID:/example.org/Depot` and 21 = `DTSTART;TZID=/example.org/Depot:20240309T120000`"#,
        r#"The depot series"#,
        r#"A `/` in front is part of both."#,
        Stated
    );
    parameters_of_the_name(
        r#"C: 5 = `TZID;VALUE=TEXT;X-A=1:Depot`"#,
        r#"The depot series"#,
        r#"The allowed VALUE is TEXT."#,
        Stated
    );
    faulty_parameter_of_the_name(
        r#"C: 5 = `TZID;X-A:Depot`"#,
        r#"Row `MissingZone`, line 19"#,
        r#"that line has no control character and no fault in [its parameters](#parameters)"#,
        Stated
    );
    empty_name(
        r#"C: 5 = `TZID:`"#,
        r#"Row `MissingZone`, line 19"#,
        r#"and the value is not empty. Otherwise it defines nothing and is never examined."#,
        Stated
    );
    no_name(
        r#"C: 5 −"#,
        r#"Row `MissingZone`, line 18"#,
        r#"Otherwise it defines nothing and is never examined."#,
        Stated
    );
    always_with_a_fault(
        r#"C: 5 = `TZID:America/New_York` and 9 = `TZOFFSETFROM:x` and 21 = `DTSTART;TZID=America/New_York:20240309T120000`, in the mode *always*"#,
        r#"Row `Invalid(IcalOffset)`, line 9"#,
        r#"A definition with a fault is still the definition of N. Its fault is the fault of the row, and the resolver is not asked in its place."#,
        Stated
    );
    names_in_any_case(
        r#"C: 6 = `begin:daylight` and 9 = `tzoffsetfrom;x-a=1;value=utc-offset:-050000`"#,
        r#"The depot series"#,
        r#"the components STANDARD and DAYLIGHT directly in it, in any case."#,
        Stated
    );
    component_in_an_observance(
        r#"C: 10 + `BEGIN:X-A`, `Room 4`, `END:X-A`"#,
        r#"The depot series"#,
        r#"any component in an observance, is skipped as [everywhere](#components-and-nesting)"#,
        Stated
    );
    not_utf_8_in_a_definition(
        r#"C: 10 + `BEGIN:X-A`, `X-B:<E9>`, `END:X-A`"#,
        r#"Stream `Invalid(ContentLine)`, line 12"#,
        r#"[The nesting and the encoding](#content-lines) of every VTIMEZONE are checked in all modes, as faults of the stream."#,
        Stated
    );
    dtstart_outside_an_observance(
        r#"C: 5 + `DTSTART:x`"#,
        r#"The depot series. The line is not in an observance"#,
        r#"also a name of this table in another place | Both | | Skipped"#,
        Stated
    );
    malformed_line_in_a_definition(
        r#"C: 5 + `X_A:1`"#,
        r#"Row `Invalid(ContentLine)`, line 6"#,
        r#"A malformed line fails the definition for the reason of Choice 8: it may be a broken RRULE."#,
        Stated
    );
    malformed_line_in_an_observance(
        r#"C: 8 + `Room 4`"#,
        r#"Row `Invalid(ContentLine)`, line 9"#,
        r#"A malformed line fails the definition for the reason of Choice 8: it may be a broken RRULE."#,
        Stated
    );
    control_character(
        r#"C: 9 = `TZOFFSETFROM:-05<01>00`"#,
        r#"Row `Invalid(ContentLine)`, line 9"#,
        r#"it is malformed, or has a control character and is a property that is read: `Invalid(ContentLine)`"#,
        Stated
    );
    offset_without_minutes(
        r#"C: 9 = `TZOFFSETFROM:-05`"#,
        r#"Row `Invalid(IcalOffset)`, line 9"#,
        r#"**An offset** is `+` or `-`, two digits of hours from 00 to 23, two of minutes from 00 to 59"#,
        Stated
    );
    offset_with_a_colon(
        r#"C: 9 = `TZOFFSETFROM:-05:00`"#,
        r#"Row `Invalid(IcalOffset)`, line 9"#,
        r#"Anything else is `Invalid(IcalOffset)`."#,
        Stated
    );
    offset_minus_zero(
        r#"C: 9 = `TZOFFSETFROM:-0000`"#,
        r#"Row `Invalid(IcalOffset)`, line 9"#,
        r#"`-0000` and `-000000` are not allowed."#,
        Stated
    );
    offset_of_24_hours(
        r#"C: 9 = `TZOFFSETFROM:-2400`"#,
        r#"Row `Invalid(IcalOffset)`, line 9"#,
        r#"two digits of hours from 00 to 23"#,
        Stated
    );
    offset_with_second_60(
        r#"C: 9 = `TZOFFSETFROM:-050060`"#,
        r#"Row `Invalid(IcalOffset)`, line 9"#,
        r#"Seconds of 60 fit the grammar, which borrows `time-second` from §3.3.12, but the text of §3.3.14 says that they "MUST NOT be 60"."#,
        Stated
    );
    offset_of_another_type(
        r#"C: 9 = `TZOFFSETFROM;VALUE=TEXT:-0500`"#,
        r#"Row `Unsupported(ValueType)`, line 9"#,
        r#"| TZOFFSETFROM, TZOFFSETTO | Observance | UTC-OFFSET |"#,
        Stated
    );
    first_of_two_faults(
        r#"C: 9 = `TZOFFSETFROM:x` and 10 = `TZOFFSETTO:y`"#,
        r#"Row `Invalid(IcalOffset)`, line 9"#,
        r#"The faults of a definition** are found line by line, and the first one ends the reading."#,
        Stated
    );
    second_offset(
        r#"C: 10 + `TZOFFSETTO:-0400`"#,
        r#"Row `Invalid(IcalRepeated)`, line 11"#,
        r#"it is a second DTSTART, TZOFFSETFROM or TZOFFSETTO in its observance: `Invalid(IcalRepeated)`."#,
        Stated
    );
    no_offset(
        r#"C: 9 −"#,
        r#"Row `Invalid(IcalOffset)`, line 6"#,
        r#"| END of an observance, after that | It has no TZOFFSETFROM or no TZOFFSETTO | `Invalid(IcalOffset)` | The BEGIN line of the observance |"#,
        Stated
    );
    no_start_and_no_offset(
        r#"C: 7 − and 9 −"#,
        r#"Row `Invalid(MissingStart)`, line 6"#,
        r#"| END of an observance | It has no DTSTART | `Invalid(MissingStart)` | The BEGIN line of the observance |"#,
        Stated
    );
    faulty_rule_without_a_start(
        r#"C: 7 − and 8 = `RRULE:FREQ=FORTNIGHTLY`"#,
        r#"Row `Invalid(Frequency)`, line 7. The rule is read before the observance ends"#,
        r#"Four faults come from a BEGIN or END line, at its place among the other lines"#,
        Stated
    );
    onset_with_a_tzid(
        r#"C: 7 = `DTSTART;TZID=Depot:20230312T020000`"#,
        r#"Row `Invalid(IcalOnset)`, line 7"#,
        r#"A line with a TZID is `Invalid(IcalOnset)`."#,
        Stated
    );
    onset_with_an_empty_tzid(
        r#"C: 7 = `DTSTART;TZID=:20230312T020000`"#,
        r#"Row `Invalid(EmptyParameter)`, line 7"#,
        r#"so a fault of any parameter comes before it, that of VALUE included."#,
        Stated
    );
    onset_in_utc(
        r#"C: 7 = `DTSTART:20230312T070000Z`"#,
        r#"Row `Invalid(IcalOnset)`, line 7"#,
        r#"it ends in `Z` or `z`: `Invalid(IcalOnset)`"#,
        Stated
    );
    onset_without_a_time(
        r#"C: 7 = `DTSTART:20230312`"#,
        r#"Row `Invalid(DateTimeSyntax)`, line 7"#,
        r#"it is not eight digits, `T` or `t` and six digits: `Invalid(DateTimeSyntax)`"#,
        Stated
    );
    onset_as_a_date(
        r#"C: 7 = `DTSTART;VALUE=DATE:20230312`"#,
        r#"Row `Unsupported(ValueType)`, line 7"#,
        r#"| DTSTART | Observance | DATE-TIME |"#,
        Stated
    );
    onset_with_a_tzid_as_a_date(
        r#"C: 7 = `DTSTART;TZID=Depot;VALUE=DATE:20230312`"#,
        r#"Row `Unsupported(ValueType)`, line 7. The parameters come before the value"#,
        r#"so a fault of any parameter comes before it, that of VALUE included."#,
        Stated
    );
    onset_with_a_leap_second(
        r#"C: 7 = `DTSTART:20230312T020060`"#,
        r#"Row `Unsupported(LeapSecond)`, line 7"#,
        r#"its seconds are 60: `Unsupported(LeapSecond)`"#,
        Stated
    );
    onset_in_year_zero(
        r#"C: 7 = `DTSTART:00000312T020000`"#,
        r#"Row `Invalid(DateOrTime)`, line 7"#,
        r#"there is no such date or time, or its year is 0000: `Invalid(DateOrTime)`"#,
        Stated
    );
    second_of_two_dates_in_utc(
        r#"C: 8 = `RDATE:20240310T020000,20240310T070000Z`"#,
        r#"Row `Invalid(IcalOnset)`, line 8"#,
        r#"Then each value is read from left to right, with the first of these faults"#,
        Stated
    );
    empty_date_at_the_end(
        r#"C: 8 = `RDATE:20240310T020000,`"#,
        r#"Row `Invalid(DateTimeSyntax)`, line 8"#,
        r#"RDATE holds one or more, separated by commas."#,
        Stated
    );
    period_as_an_onset(
        r#"C: 8 = `RDATE;VALUE=PERIOD:20240310T020000/PT1H`"#,
        r#"Row `Unsupported(ValueType)`, line 8"#,
        r#"| RDATE | Observance | DATE-TIME |"#,
        Stated
    );
    floating_until(
        r#"C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20300310T020000`"#,
        r#"Row `Invalid(UntilType)`, line 8"#,
        r#"After them an UNTIL that is not in UTC is `Invalid(UntilType)`."#,
        Stated
    );
    until_as_a_date(
        r#"C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20300310`"#,
        r#"Row `Invalid(UntilType)`, line 8"#,
        r#"After them an UNTIL that is not in UTC is `Invalid(UntilType)`."#,
        Stated
    );
    exrule_is_not_examined(
        r#"C: 8 + `EXRULE;X-A:<01>`"#,
        r#"Row `Invalid(Property)`, line 9"#,
        r#"Its parameters are not examined, and a control character in it is no fault"#,
        Stated
    );
    no_observance(
        r#"C: 6 − and 7 − and 8 − and 9 − and 10 − and 11 − and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        r#"Row `Invalid(IcalObservance)`, line 4"#,
        r#"| END of the VTIMEZONE | It has no observance | `Invalid(IcalObservance)` | The BEGIN line of the VTIMEZONE |"#,
        Stated
    );
    fragment_before_its_zone(
        r#"C: 9 = `TZOFFSETFROM:x` and 23 = `RRULE:FREQ=FORTNIGHTLY`"#,
        r#"Row `Invalid(Frequency)`, line 19. The fragment comes before its zone"#,
        r#"It has the place of a `MissingZone` in [the order of the faults of a row](#faults-of-a-row)."#,
        Stated
    );
    another_row_is_not_affected(
        r#"C: 9 = `TZOFFSETFROM:x` and 24 + `BEGIN:VEVENT`, `UID:b`, `DTSTART:20240603T160000Z`, `END:VEVENT`"#,
        r#"Two rows. `Invalid(IcalOffset)`, line 9, and one item, June 3 at 16:00Z with zero length, line 25"#,
        r#"Every row that asks for the name has the fault."#,
        Rows(&[(19, Err("Invalid(IcalOffset) at 9")), (25, Ok(&["0603 1600-1600"]))])
    );
    definition_twice(
        r#"C: 18 + a copy of lines 4 to 18"#,
        r#"The depot series"#,
        r#"If all are equal, the first is used."#,
        Stated
    );
    order_of_the_parts(
        r#"C: 18 + a copy of the unchanged lines 4 to 18 and 8 = `RRULE:FREQ=YEARLY;BYDAY=2SU;BYMONTH=3`"#,
        r#"The depot series. The order of the parts does not count"#,
        r#"Case and the order of the parts do not count."#,
        Stated
    );
    equal_values_written_differently(
        r#"C: 18 + a copy of the unchanged lines 4 to 18 and 7 = `DTSTART:20230312t020000` and 8 = `rrule:wkst=mo;byday=+2su;bymonth=03;interval=1;freq=yearly` and 9 = `TZOFFSETFROM:-050000`"#,
        r#"The depot series"#,
        r#"A number is compared by its value, UNTIL as an instant, and a list as a set."#,
        Stated
    );
    implied_part_makes_a_difference(
        r#"C: 18 + a copy of the unchanged lines 4 to 18 and 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;BYHOUR=2`"#,
        r#"Row `Invalid(IcalConflict)`, line 19. The two rules mean the same, and only one has BYHOUR"#,
        r#"No other missing part is filled in, so a part that repeats what DTSTART implies makes a difference."#,
        Stated
    );
    second_definition_is_read_to_its_end(
        r#"C: 18 + `BEGIN:VTIMEZONE`, `TZID:Depot`, `END:VTIMEZONE`"#,
        r#"Row `Invalid(IcalObservance)`, line 19. The second is read to its end before it is compared"#,
        r#"are read in the order of the file, each to its end."#,
        Stated
    );
    // 02:30 on March 10 does not occur. With the offset before the gap, -05:00, it is 07:30Z.
    start_in_the_gap(
        r#"C: 21 = `DTSTART;TZID=Depot:20240309T023000`"#,
        r#"March 9 and 10 from 07:30Z to 08:30Z, and March 11 from 06:30Z to 07:30Z. The reading of March 10 is in the gap"#,
        r#"the readings from x + a up to but without x + b do not occur if b > a"#,
        Items(&["0309 0730-0830", "0310 0730-0830", "0311 0630-0730"])
    );
    // LITERAL_CLOCK has no instant for March 10, and COUNT=3 needs a third.
    start_in_the_gap_is_skipped(
        r#"C: 21 = `DTSTART;TZID=Depot:20240309T023000`, with the policy LITERAL_CLOCK"#,
        r#"March 9 from 07:30Z to 08:30Z, and March 11 and 12 from 06:30Z to 07:30Z. The skipped reading spends no COUNT"#,
        r#"[The policies](engine.md#resolution-and-sets) treat them as in any other zone."#,
        Items(&["0309 0730-0830", "0311 0630-0730", "0312 0630-0730"])
    );
    // x is 06:00Z on November 3. 01:30 is 05:30Z with -04:00 and 06:30Z with -05:00.
    start_in_the_overlap(
        r#"C: 21 = `DTSTART;TZID=Depot:20241102T013000`"#,
        r#"November 2 and 3 from 05:30Z to 06:30Z, and November 4 from 06:30Z to 07:30Z. The first of the two readings of November 3 counts"#,
        r#"those from x + b up to but without x + a occur twice if b < a."#,
        Items(&["1102 0530-0630", "1103 0530-0630", "1104 0630-0730"])
    );
    // x + a is 02:00, so 02:30 occurs once, with -05:00.
    start_after_the_overlap(
        r#"C: 21 = `DTSTART;TZID=Depot:20241103T023000` and 23 −"#,
        r#"One item, November 3 from 07:30Z to 08:30Z"#,
        r#"those from x + b up to but without x + a occur twice if b < a."#,
        Items(&["1103 0730-0830"])
    );
    // x is 02:00 + 5 hours, 07:00Z. The readings from 02:00 to 03:00 occur twice, and 02:30 is first 06:30Z.
    overlap_of_an_offset_that_disagrees(
        r#"C: 15 = `TZOFFSETFROM:-0500` and 21 = `DTSTART;TZID=Depot:20241103T023000` and 23 −"#,
        r#"One item, November 3 from 06:30Z to 07:30Z. The onset is at 07:00Z, and 02:30 occurs twice"#,
        r#"At a change from a to b seconds at the instant x, the readings from x + a up to but without x + b do not occur if b > a, and those from x + b up to but without x + a occur twice if b < a."#,
        Items(&["1103 0630-0730"])
    );
    // The last onset is November 5, 2023, to -05:00.
    onsets_without_rules(
        r#"C: 8 − and 14 −"#,
        r#"March 9, 10 and 11 from 17:00Z to 18:00Z. The last onset is that of November 5, 2023"#,
        r#"After the last onset its TZOFFSETTO holds without end."#,
        Items(STANDARD_TIME)
    );
    until_at_an_onset(
        r#"C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20240310T070000Z`"#,
        r#"The depot series"#,
        r#"With UNTIL they are those with l − *from(o)* ≤ UNTIL, inclusive."#,
        Stated
    );
    // Without the onset of March 2024 the offset stays that of November 2023.
    until_before_an_onset(
        r#"C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20240310T065959Z`"#,
        r#"March 9, 10 and 11 from 17:00Z to 18:00Z"#,
        r#"With UNTIL they are those with l − *from(o)* ≤ UNTIL, inclusive."#,
        Items(STANDARD_TIME)
    );
    count_of_424(
        r#"C: 7 = `DTSTART:16010101T020000` and 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;COUNT=424`"#,
        r#"The depot series. The 424th instance is that of 2024"#,
        r#"With COUNT they are the first COUNT of these."#,
        Stated
    );
    // The 423rd label is in 2023, and November 2023 follows it.
    count_of_423(
        r#"C: 7 = `DTSTART:16010101T020000` and 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;COUNT=423`"#,
        r#"March 9, 10 and 11 from 17:00Z to 18:00Z"#,
        r#"A start that its rule does not generate is no onset and does not spend COUNT."#,
        Items(STANDARD_TIME)
    );
    positions_from_1601(
        r#"C: 7 = `DTSTART:16010311T020000` and 8 = `RRULE:FREQ=YEARLY;BYDAY=SU;BYMONTH=3;BYSETPOS=2` and 13 = `DTSTART:16011104T020000` and 14 = `RRULE:FREQ=YEARLY;BYDAY=SU;BYMONTH=11;BYSETPOS=1`"#,
        r#"The depot series. The two rules have 520,738 weighted periods"#,
        r#"A definition with two such rules has 520,738."#,
        Stated
    );
    // 366 days with 4 hours are 1,464, times 7,977 periods.
    weight_over_the_limit(
        r#"C: 8 = `RRULE:FREQ=YEARLY;BYHOUR=0,6,12,18;BYSETPOS=-1`"#,
        r#"Row `InputLimit`, line 4. Its 7,977 periods have the weight 1,464"#,
        r#"With BYSETPOS the whole set of a period has to be known for a single onset, so each period counts as often as its set can have labels."#,
        Stated
    );
    // January 1 of year 1 is a Monday, and the Sunday before it is in year 0. The label
    // 00:00 has the offset -05:00 before it and -04:00 after it, which never ends.
    positions_in_the_first_week(
        r#"C: 7 = `DTSTART:00010101T000000` and 8 = `RRULE:FREQ=WEEKLY;WKST=SU;BYDAY=SU,MO;BYSETPOS=1;UNTIL=00010102T000000Z` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        r#"March 9, 10 and 11 from 16:00Z to 17:00Z. The only onset is that of January 1 of year 1, a Monday"#,
        r#"Days outside years 1 to 9999 take no position in a BYSETPOS, as [the engine contract](engine.md) says of every rule."#,
        Items(&["0309 1600-1700", "0310 1600-1700", "0311 1600-1700"])
    );
    // December 31, 9999 is a Friday, and the Saturday after it is in year 10000. Before
    // the only onset its TZOFFSETFROM -05:00 holds.
    positions_in_the_last_week(
        r#"C: 7 = `DTSTART:99991227T000000` and 8 = `RRULE:FREQ=WEEKLY;BYDAY=FR,SA;BYSETPOS=-1` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        r#"March 9, 10 and 11 from 17:00Z to 18:00Z. The only onset is that of December 31, 9999, a Friday"#,
        r#"Days outside years 1 to 9999 take no position in a BYSETPOS, as [the engine contract](engine.md) says of every rule."#,
        Items(STANDARD_TIME)
    );
    onsets_from_dates(
        r#"C: 8 = `RDATE:20240310T020000,20250309T020000`"#,
        r#"The depot series"#,
        r#"labels(o) = {start(o)} ∪ dates(o) if o has no RRULE"#,
        Stated
    );
    date_before_the_start(
        r#"C: 7 = `DTSTART:20240310T020000` and 8 = `RDATE:20230312T020000`"#,
        r#"The depot series"#,
        r#"*dates(o)* are the values of its RDATE lines, also those before *start(o)*."#,
        Stated
    );
    // 12:00:00 + 4:56:02.
    offset_with_seconds(
        r#"C: 16 = `TZOFFSETTO:-045602`"#,
        r#"March 9 from 16:56:02Z to 17:56:02Z, and March 10 and 11 from 16:00Z to 17:00Z"#,
        r#"and optionally two of seconds from 00 to 59."#,
        Items(&["0309 165602-175602", "0310 1600-1700", "0311 1600-1700"])
    );
    // From February 1 the offset is -03:00, and from March 10 at 07:00Z it is -04:00.
    overlapping_observance(
        r#"C: 17 + `BEGIN:DAYLIGHT`, `DTSTART:20240201T000000`, `TZOFFSETFROM:-0500`, `TZOFFSETTO:-0300`, `END:DAYLIGHT`"#,
        r#"March 9 from 15:00Z to 16:00Z, and March 10 and 11 from 16:00Z to 17:00Z"#,
        r#"Observances overlap freely. Each onset ends the observance before it, whichever component that came from."#,
        Items(&["0309 1500-1600", "0310 1600-1700", "0311 1600-1700"])
    );
    one_onset_of_two_observances(
        r#"C: 17 + `BEGIN:STANDARD`, `DTSTART:20231105T010000`, `TZOFFSETFROM:-0500`, `TZOFFSETTO:-0500`, `END:STANDARD`"#,
        r#"The depot series. Two observances have the onset 2023-11-05T06:00Z, with one offset"#,
        r#"two observances have an onset at one instant, with different TZOFFSETTO"#,
        Stated
    );
}

const BY_HAND: &[(&str, &str, &str)] = &[
    (
        r#"C: 17 + *n* times `BEGIN:STANDARD`, `DTSTART:20231105T020000`, `TZOFFSETFROM:-0400`, `TZOFFSETTO:-0500`, `END:STANDARD`"#,
        r#"1,022: the depot series | 1,023: Row `InputLimit`, line 5,128"#,
        r#"| BEGIN of an observance | It is the 1,025th of the VTIMEZONE | `InputLimit` | That line |"#,
    ),
    (
        r#"C: 10 + *n* lines `COMMENT:x`"#,
        r#"4,092: the depot series | 4,093: Row `InputLimit`, line 4,103"#,
        r#"it comes after the 4,096th property directly in its VTIMEZONE or observance: `InputLimit`"#,
    ),
    (
        r#"C: 7 = `DTSTART:19700101T000000` and 8 = `RRULE:FREQ=DAILY;BYMONTH=1;BYMONTHDAY=1;UNTIL=`*d*`T000000Z` and 9 = `TZOFFSETFROM:+0000` and 10 = `TZOFFSETTO:+0000` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        r#"*d* = 47071128: March 9, 10 and 11 from 12:00Z to 13:00Z | *d* = 47071129: Row `InputLimit`, line 4"#,
        r#"The sum is at most 1,000,000."#,
    ),
    (
        r#"C: 7 = `DTSTART:19700101T000000` and 8 = `RRULE:FREQ=DAILY;BYMONTH=1;BYMONTHDAY=1;BYHOUR=0,12;BYSETPOS=1;UNTIL=`*d*`T000000Z` and 9 = `TZOFFSETFROM:+0000` and 10 = `TZOFFSETTO:+0000` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        r#"*d* = 33381214: March 9, 10 and 11 from 12:00Z to 13:00Z | *d* = 33381215: Row `InputLimit`, line 4"#,
        r#"The **weighted periods** of a definition are the sum of *periods(o)* × *weight(o)* over its observances with an RRULE."#,
    ),
    (
        r#"C: 7 = `DTSTART:19700101T000000` and 8 = `RRULE:FREQ=DAILY;UNTIL=`*d*`T000000Z` and 9 = `TZOFFSETFROM:+0000` and 10 = `TZOFFSETTO:+0000` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        r#"*d* = 21490606: March 9, 10 and 11 from 12:00Z to 13:00Z | *d* = 21490607: Row `InputLimit`, line 4"#,
        r#"the sum over all o of the size of *onsets(o)* is more than 65,536: `InputLimit`."#,
    ),
];

/// The examples of file C in the tables of the document: the input and the cells of the
/// outcome.
fn stated() -> Vec<(String, String)> {
    let mut out = Vec::new();
    // The place of the input, and the number of cells after it.
    let mut table = None;
    for line in PROFILE.lines() {
        let Some(inner) = line.strip_prefix("| ") else {
            if !line.starts_with("|---") {
                table = None;
            }
            continue;
        };
        let cells = inner.split(" | ").map(|cell| cell.trim_matches([' ', '|']));
        let cells: Vec<&str> = cells.collect();
        match (&cells[..], table) {
            (["Input", rest @ ..], _) => table = Some((0, rest.len())),
            (["#", "File and change", ..], _) => table = Some((1, 1)),
            (cells, Some((at, outcomes))) if cells[at].starts_with('C') => {
                let outcome = cells[at + 1..].iter().take(outcomes).copied();
                let outcome = outcome.collect::<Vec<_>>().join(" | ");
                out.push((cells[at].to_string(), outcome));
            }
            _ => {}
        }
    }
    out
}

#[test]
fn the_examples_are_those_of_the_profile() {
    let texts = TEXTS.iter().chain(BY_HAND);
    let listed = texts
        .clone()
        .map(|(a, b, _)| (a.to_string(), b.to_string()));
    assert_eq!(listed.collect::<Vec<_>>(), stated());
    assert_eq!(texts.clone().count(), 98);
    let words = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let profile = words(PROFILE);
    for (input, _, sentence) in texts {
        assert!(profile.contains(sentence), "{input}: {sentence}");
    }
}

#[test]
fn limit_on_observances() {
    // The last one begins on line 18 + 5 × 1,022, and lines 6 and 12 begin two more.
    let more = "`BEGIN:STANDARD`, `DTSTART:20231105T020000`, `TZOFFSETFROM:-0400`, \
                `TZOFFSETTO:-0500`, `END:STANDARD`";
    let file = |n: usize| change(&format!("C: 17 + {}", vec![more; n].join(", ")));
    assert_eq!(row(&file(1_022)), items(DEPOT));
    assert_eq!(row(&file(1_023)), fault("InputLimit at 5128"));
}

#[test]
fn limit_on_properties() {
    // Four properties stand before them.
    let file = |n: usize| change(&format!("C: 10 + {}", vec!["`COMMENT:x`"; n].join(", ")));
    assert_eq!(row(&file(4_092)), items(DEPOT));
    assert_eq!(row(&file(4_093)), fault("InputLimit at 4103"));
}

/// File C with one observance from 1970 at +0000 and this rule.
fn from_1970(rule: &str) -> Vec<u8> {
    let removed: Vec<_> = (12..=17).map(|n| format!("{n} −")).collect();
    change(&format!(
        "C: 7 = `DTSTART:19700101T000000` and 8 = `RRULE:{rule}` and 9 = `TZOFFSETFROM:+0000` \
         and 10 = `TZOFFSETTO:+0000` and {}",
        removed.join(" and ")
    ))
}

/// Noon at +00:00.
const NOON: Items = &["0309 1200-1300", "0310 1200-1300", "0311 1200-1300"];

#[test]
fn limit_on_periods() {
    // "In the third row the rule has a period for each day."
    let rule = |day| {
        from_1970(&format!(
            "FREQ=DAILY;BYMONTH=1;BYMONTHDAY=1;UNTIL={day}T000000Z"
        ))
    };
    assert_eq!(row(&rule("47071128")), items(NOON));
    assert_eq!(row(&rule("47071129")), fault("InputLimit at 4"));
}

#[test]
fn limit_on_weighted_periods() {
    // "In the fourth each day has the weight 2, for two hours."
    let rule = |day| {
        let days = "FREQ=DAILY;BYMONTH=1;BYMONTHDAY=1;BYHOUR=0,12;BYSETPOS=1";
        from_1970(&format!("{days};UNTIL={day}T000000Z"))
    };
    assert_eq!(row(&rule("33381214")), items(NOON));
    assert_eq!(row(&rule("33381215")), fault("InputLimit at 4"));
}

#[test]
fn limit_on_onsets() {
    // "65,535 days and 65,536 onsets, one a day."
    let rule = |day| from_1970(&format!("FREQ=DAILY;UNTIL={day}T000000Z"));
    assert_eq!(row(&rule("21490606")), items(NOON));
    assert_eq!(row(&rule("21490607")), fault("InputLimit at 4"));
}

// ---------------------------------------------------------------- definitions of one's own

/// A definition of Depot with these lines, separated by `|`. The first is line 5. An event
/// at noon on March 9, 2024 follows.
fn file(body: &str) -> Vec<u8> {
    let head = "BEGIN:VCALENDAR|VERSION:2.0|BEGIN:VTIMEZONE|TZID:Depot";
    let event = "BEGIN:VEVENT|UID:a|DTSTART;TZID=Depot:20240309T120000|END:VEVENT";
    let body = match body {
        "" => String::new(),
        body => format!("{body}|"),
    };
    let text = format!("{head}|{body}END:VTIMEZONE|{event}|END:VCALENDAR");
    stream(&text.split('|').collect::<Vec<_>>())
}

fn zone(body: &str) -> Result<Defined, String> {
    defined(&file(body))
}

/// The fault of a definition.
fn refused(body: &str) -> String {
    zone(body).expect_err("a fault")
}

/// An observance. DTSTART is its second line, and `more` begins with the fifth.
fn observance(start: &str, from: &str, to: &str, more: &str) -> String {
    let more = match more {
        "" => String::new(),
        more => format!("|{more}"),
    };
    format!("BEGIN:STANDARD|DTSTART:{start}|TZOFFSETFROM:{from}|TZOFFSETTO:{to}{more}|END:STANDARD")
}

/// The offset at the first second, and the changes.
fn table(body: &str) -> (i64, Vec<(String, i64)>) {
    let zone = zone(body).expect("a zone");
    let shown = |t: i64| {
        let time = chrono::DateTime::from_timestamp(t, 0).unwrap();
        time.format("%Y%m%dT%H%M%SZ").to_string()
    };
    let changes = zone.changes.iter().map(|&(at, to)| (shown(at), to));
    (zone.initial, changes.collect())
}

fn changes(list: &[(&str, i64)]) -> Vec<(String, i64)> {
    list.iter().map(|&(at, to)| (at.to_string(), to)).collect()
}

const HOUR: i64 = 3_600;
const PLAIN: (&str, &str, &str) = ("20230312T020000", "-0500", "-0400");

/// An observance of March 12, 2023 with more lines, from line 9 on.
fn plain(more: &str) -> String {
    observance(PLAIN.0, PLAIN.1, PLAIN.2, more)
}

// ---------------------------------------------------------------- when a definition is used

/// "exactly one well-formed line directly in it has the name TZID, that line has no
/// control character and no fault in its parameters, and the value is not empty".
#[test]
fn what_gives_a_definition_its_name() {
    let named = |change_to: &str| row(&change(&format!("C: 5 = {change_to}")));
    let nothing = fault("MissingZone at 19");
    // A control character, two types, and another type.
    for bad in [
        "TZID:Depot<01>",
        "TZID;X-A=<01>:Depot",
        "TZID;VALUE=TEXT;VALUE=TEXT:Depot",
    ] {
        assert_eq!(named(&format!("`{bad}`")), nothing, "{bad}");
    }
    assert_eq!(named("`TZID;VALUE=URI:Depot`"), nothing);
    assert_eq!(named("`TZID;TZID=x;X-B=\"a:b\":Depot`"), items(DEPOT));
    assert_eq!(named("`tzid:Depot`"), items(DEPOT));
    assert_eq!(named("`TZID:depot`"), nothing);
    // Nothing is trimmed.
    assert_eq!(named("`TZID:Depot `"), nothing);
    // Without a colon the line is no TZID, so the other one gives the name. Then it is
    // malformed.
    let two = change("C: 5 + `TZID`");
    assert_eq!(row(&two), fault("Invalid(ContentLine) at 6"));
    // Of two that are well formed neither counts, whatever is wrong with one.
    let two = change("C: 5 + `TZID;X-A:Depot`");
    assert_eq!(row(&two), fault("MissingZone at 20"));
    // Neither does one in an observance.
    let inside = change("C: 5 − and 7 + `TZID:Depot`");
    assert_eq!(row(&inside), fault("MissingZone at 19"));
    // After 4,096 properties it is still the name. The first fault is then on line 4,101.
    let comments = vec!["`COMMENT:x`"; 4_096].join(", ");
    let late = change(&format!("C: 4 + {comments}"));
    assert_eq!(row(&late), fault("InputLimit at 4101"));
}

/// "The value is TEXT, decoded like a UID".
#[test]
fn the_name_is_text() {
    let named = |name: &str, tzid: &str| {
        let start = format!("DTSTART;TZID={tzid}:20240309T120000");
        row(&change(&format!("C: 5 = `TZID:{name}` and 21 = `{start}`")))
    };
    assert_eq!(named(r"a\;b\\c", r#""a;b\c""#), items(DEPOT));
    assert_eq!(named("a;b,c", r#""a;b,c""#), items(DEPOT));
    assert_eq!(named(r"a\b", r"a\b"), items(DEPOT));
    // A line feed, from `\n`, `\N` and `^n`. The resolver never sees a control character.
    assert_eq!(named(r"a\nb", "a^nb"), fault("Invalid(Tzid) at 21"));
    // The parameter is decoded by RFC 6868 and the value is not.
    assert_eq!(named("a^b", "a^^b"), items(DEPOT));
    assert_eq!(named("a^^b", "a^^b"), fault("MissingZone at 19"));
}

/// The table of the three modes, with a resolver that knows Depot at +09:00.
#[test]
fn the_three_modes() {
    let tokyo = |name: &str| match name {
        "Depot" => iana("Asia/Tokyo"),
        name => iana(name),
    };
    // Noon in Tokyo is 03:00Z.
    let nine: Items = &["0309 0300-0400", "0310 0300-0400", "0311 0300-0400"];
    let bad = change("C: 9 = `x:y`");
    let good = change("C");
    let run = |file: &[u8], mode, zones: Zones| {
        let rows = rows(file, mode, context(zones)).unwrap();
        rows.into_iter().next().unwrap().1
    };
    use Mode::*;
    for (mode, known, unknown) in [
        (ResolverOnly, items(nine), fault("MissingZone at 19")),
        (UnknownNames, items(nine), items(DEPOT)),
        (Always, items(DEPOT), items(DEPOT)),
    ] {
        assert_eq!(run(&good, mode, &tokyo), known, "{mode:?}");
        assert_eq!(run(&good, mode, &iana), unknown, "{mode:?}");
    }
    // Without TZOFFSETFROM the definition has a fault, which counts where it is used.
    let broken = fault("Invalid(IcalOffset) at 6");
    assert_eq!(run(&bad, ResolverOnly, &tokyo), items(nine));
    assert_eq!(run(&bad, UnknownNames, &tokyo), items(nine));
    assert_eq!(run(&bad, Always, &tokyo), broken);
    assert_eq!(run(&bad, UnknownNames, &iana), broken);
    // "that of the resolver" also if it is an error, where the file has no definition.
    let none = |_: &str| Err(Fault::OutOfRange);
    let other = change("C: 5 = `TZID:Annex`");
    assert_eq!(run(&other, Always, &none), fault("OutOfRange at 19"));
    assert_eq!(run(&other, Always, &iana), fault("MissingZone at 19"));
}

/// "Two TZIDs of one row whose zones have the same own name but different versions are
/// `Invalid(Tzid)`", at the place of a `MissingZone`.
#[test]
fn two_zones_with_one_name() {
    use Mode::*;
    let run = |file: &[u8], mode, zones: Zones| {
        let rows = rows(file, mode, context(zones)).unwrap();
        rows.into_iter().next().unwrap().1
    };
    let at = |name: &str, hours: i64| Ok(Zone::table(name, hours * 3_600, &[]));
    let both = change(
        "C: 21 = `DTSTART;TZID=Annex:20240309T120000` and \
         22 = `DTEND;TZID=Depot:20240309T130000`",
    );
    // Noon at +09:00 is 03:00Z, and 13:00 is 04:00Z.
    let nine: Items = &["0309 0300-0400", "0310 0300-0400", "0311 0300-0400"];
    let knows_both = |_: &str| at("Depot", 9);
    let knows_annex = |name: &str| match name {
        "Annex" => at("Depot", 9),
        _ => Err(Fault::MissingZone),
    };
    let twice = || fault("Invalid(Tzid) at 19");
    for (mode, known, unknown) in [
        (ResolverOnly, items(nine), fault("MissingZone at 19")),
        (UnknownNames, items(nine), twice()),
        (Always, twice(), twice()),
    ] {
        assert_eq!(run(&both, mode, &knows_both), known, "{mode:?}");
        assert_eq!(run(&both, mode, &knows_annex), unknown, "{mode:?}");
    }
    // Two zones of the resolver.
    let differ = |name: &str| at("Depot", if name == "Annex" { 9 } else { 8 });
    assert_eq!(run(&both, ResolverOnly, &differ), twice());
    // With another own name both are used. 13:00 at -05:00 is 18:00Z.
    let apart = |_: &str| at("Annex", 9);
    let long: Items = &["0309 0300-1800", "0310 0300-1800", "0311 0300-1800"];
    assert_eq!(run(&both, Always, &apart), items(long));
    // An override that asks for the second zone has the fault. It begins on line 25.
    let moved = change(
        "C: 21 = `DTSTART;TZID=Annex:20240309T120000` and 24 + `BEGIN:VEVENT`, \
         `UID:a@example.com`, `RECURRENCE-ID;TZID=Annex:20240310T120000`, \
         `DTSTART;TZID=Depot:20240310T150000`, `END:VEVENT`",
    );
    let later = fault("Invalid(Tzid) at 25");
    assert_eq!(run(&moved, Always, &knows_both), later);
}

/// "A definition is a VTIMEZONE directly in a calendar object", before or after the event.
#[test]
fn where_a_definition_stands() {
    let zone: Vec<String> = FILE_C[3..18].iter().map(|l| format!("`{l}`")).collect();
    let removed: Vec<_> = (4..=18).map(|n| format!("{n} −")).collect();
    let (zone, removed) = (zone.join(", "), removed.join(" and "));
    let after = change(&format!("C: {removed} and 24 + {zone}"));
    assert_eq!(row(&after), items(DEPOT));
    let nested = change(&format!(
        "C: {removed} and 3 + `BEGIN:X-A`, {zone}, `END:X-A`"
    ));
    assert_eq!(row(&nested), fault("MissingZone at 21"));
}

/// Every place that asks the resolver asks the definitions, by "Which zone a row uses".
#[test]
fn an_override_asks_for_the_zone() {
    // 15:00 on March 10 is 19:00Z with -04:00.
    let own = "`BEGIN:VEVENT`, `UID:a@example.com`, \
               `RECURRENCE-ID;TZID=Depot:20240310T120000`, \
               `DTSTART;TZID=Depot:20240310T150000`, `DURATION:PT1H`, `END:VEVENT`";
    let moved: Items = &["0309 1700-1800", "0310 1900-2000", "0311 1600-1700"];
    assert_eq!(row(&change(&format!("C: 24 + {own}"))), items(moved));
    // Without the master the override names the zone. It begins on line 19.
    let removed: Vec<_> = (19..=24).map(|n| format!("{n} −")).collect();
    let alone = |line_9: &str| {
        let removed = removed.join(" and ");
        change(&format!("C: 9 = `{line_9}` and 18 + {own} and {removed}"))
    };
    assert_eq!(
        row(&alone("TZOFFSETFROM:-0500")),
        items(&["0310 1900-2000"])
    );
    assert_eq!(
        row(&alone("TZOFFSETFROM:x")),
        fault("Invalid(IcalOffset) at 9")
    );
}

// ---------------------------------------------------------------- reading

/// "An offset is `+` or `-`, two digits of hours [...], two of minutes [...], and
/// optionally two of seconds".
#[test]
fn offsets() {
    let from = |text: &str| zone(&observance(PLAIN.0, text, "+0100", "")).map(|z| z.initial);
    for (text, seconds) in [
        ("+0000", 0),
        ("+000000", 0),
        ("-0001", -60),
        ("-000001", -1),
        ("+0530", 19_800),
        ("+2359", 86_340),
        ("+235959", 86_399),
        ("-235959", -86_399),
    ] {
        assert_eq!(from(text), Ok(seconds), "{text}");
    }
    for text in [
        "",
        "+",
        "-",
        "0500",
        "+05",
        "+050",
        "+05000",
        "+0500000",
        "+0560",
        "+2400",
        "+050060",
        "-000000",
        "+05:00",
        " +0500",
        "+0500 ",
        "+05 0",
        "++500",
        "+05a0",
        "Z",
        "−0500",
        "+0500,+0500",
    ] {
        assert_eq!(from(text), Err("Invalid(IcalOffset) at 7".into()), "{text}");
    }
}

/// "each value is read from left to right, with the first of these faults".
#[test]
fn clock_readings() {
    for (value, wanted) in [
        ("20230312T020000", "ok"),
        ("20230312t020000", "ok"),
        // Fault 1 before 2, 3 and 4.
        ("Z", "Invalid(IcalOnset)"),
        ("xz", "Invalid(IcalOnset)"),
        ("20230230T000060Z", "Invalid(IcalOnset)"),
        // Fault 2.
        ("", "Invalid(DateTimeSyntax)"),
        ("20230312T0200", "Invalid(DateTimeSyntax)"),
        ("20230312 020000", "Invalid(DateTimeSyntax)"),
        ("20230312T020060 ", "Invalid(DateTimeSyntax)"),
        ("+0230312T020000", "Invalid(DateTimeSyntax)"),
        // Fault 3 before 4.
        ("20230230T990060", "Unsupported(LeapSecond)"),
        ("00000101T000060", "Unsupported(LeapSecond)"),
        // Fault 4.
        ("20230230T020000", "Invalid(DateOrTime)"),
        ("20230312T240000", "Invalid(DateOrTime)"),
        ("20230312T020061", "Invalid(DateOrTime)"),
        ("00000312T020000", "Invalid(DateOrTime)"),
    ] {
        let wanted = |line: usize| match wanted {
            "ok" => Ok(()),
            fault => Err(format!("{fault} at {line}")),
        };
        let start = zone(&observance(value, "-0500", "-0400", ""));
        assert_eq!(start.map(drop), wanted(6), "{value}");
        let date = zone(&plain(&format!("RDATE:{value}")));
        assert_eq!(date.map(drop), wanted(9), "{value}");
        // After a good value, and before a bad one of another kind.
        let other = match value.ends_with(['Z', 'z']) {
            true => "x",
            false => "Z",
        };
        let list = format!("RDATE:20240312T020000,{value}");
        assert_eq!(zone(&plain(&list)).map(drop), wanted(9), "{value}");
        if wanted(9).is_err() {
            let list = format!("RDATE:{value},{other}");
            assert_eq!(zone(&plain(&list)).map(drop), wanted(9), "{value}");
        }
    }
    // "DTSTART holds one value."
    let two = observance("20230312T020000,20240312T020000", "-0500", "-0400", "");
    assert_eq!(refused(&two), "Invalid(DateTimeSyntax) at 6");
}

/// "One line has them in this order".
#[test]
fn faults_of_one_line_in_their_order() {
    let many = "COMMENT:x|".repeat(4_093);
    for (more, wanted) in [
        // 1 before 2: the 4,097th property of the observance is on line 4,102.
        (format!("{many}x"), "InputLimit at 4102"),
        (format!("{many}TZNAME:x"), "InputLimit at 4102"),
        // 2 before 3, 4 and 5. The line is malformed.
        ("EXDATE".into(), "Invalid(ContentLine) at 9"),
        ("DTSTART".into(), "Invalid(ContentLine) at 9"),
        // A control character before 4 and 5.
        ("DTSTART:<01>".into(), "Invalid(ContentLine) at 9"),
        ("RDATE;X-A:<7F>".into(), "Invalid(ContentLine) at 9"),
        // HTAB is none.
        ("RDATE;X-A=<09>:20240312T020000".into(), "ok"),
        // 3. A second one has the same fault.
        ("EXDATE<01>:x".into(), "Invalid(ContentLine) at 9"),
        ("EXDATE:<01>".into(), "Invalid(Property) at 9"),
        ("exrule:|EXRULE:".into(), "Invalid(Property) at 9"),
        // 4 before 5 and 6.
        ("DTSTART;TZID=:x".into(), "Invalid(IcalRepeated) at 9"),
        ("TZOFFSETFROM;X:y".into(), "Invalid(IcalRepeated) at 9"),
        (
            "RRULE:FREQ=YEARLY|RRULE;X:y".into(),
            "Unsupported(MultipleRules) at 10",
        ),
        // 5 before 6.
        ("RDATE;X:y".into(), "Invalid(Parameter) at 9"),
        ("RDATE;VALUE=DATE:y".into(), "Unsupported(ValueType) at 9"),
        (
            "RDATE;TZID=x;TZID=x:y".into(),
            "Invalid(DuplicateParameter) at 9",
        ),
        (
            "RDATE;TZID=x;X-A=\"b\"c:y".into(),
            "Invalid(ParameterQuotes) at 9",
        ),
        ("RRULE;VALUE=TEXT:y".into(), "Unsupported(ValueType) at 9"),
        // "That is the first fault of the value".
        ("RDATE;TZID=x:yZ".into(), "Invalid(IcalOnset) at 9"),
        // TZID is read on DTSTART and RDATE alone.
        ("RRULE;TZID=x:FREQ=YEARLY;COUNT=1".into(), "ok"),
        // Names that are not read here have no fault.
        (
            "TZNAME;X:<01>|TZID:<01>|COMMENT;X:|LAST-MODIFIED:x|DTEND:x".into(),
            "ok",
        ),
    ] {
        let found = zone(&plain(&more)).map_or_else(|e| e, |_| "ok".into());
        assert_eq!(found, wanted, "{}", &more[more.len().saturating_sub(60)..]);
    }
    // "also a name of this table in another place".
    let outside = "DTSTART:x|TZOFFSETFROM;X:|RRULE:|RDATE:|EXDATE:<01>|EXRULE:|BEGIN:STANDARD";
    let outside = plain("").replace("BEGIN:STANDARD", outside);
    assert!(zone(&outside).is_ok());
}

/// "the first one ends the reading", with the four that come from a BEGIN or END line.
#[test]
fn faults_are_found_line_by_line() {
    let missing = "BEGIN:STANDARD|TZOFFSETFROM:+0000|TZOFFSETTO:+0000|END:STANDARD";
    // The END of the first observance comes before the lines of the second.
    let two = format!("{missing}|BEGIN:DAYLIGHT|x|END:DAYLIGHT");
    assert_eq!(refused(&two), "Invalid(MissingStart) at 5");
    // A line of the definition stands between them or in front.
    assert_eq!(
        refused(&format!("{missing}|x")),
        "Invalid(MissingStart) at 5"
    );
    assert_eq!(
        refused(&format!("x|{missing}")),
        "Invalid(ContentLine) at 5"
    );
    // A malformed line in the definition, before its END.
    assert_eq!(refused("x"), "Invalid(ContentLine) at 5");
    assert_eq!(refused(""), "Invalid(IcalObservance) at 3");
    // An observance in a component that is skipped is none.
    assert_eq!(
        refused(&format!("BEGIN:X-A|{}|END:X-A", plain(""))),
        "Invalid(IcalObservance) at 3"
    );
    // Nor is a line in a component inside the observance.
    let inner = plain("").replace("DTSTART:20230312T020000", "BEGIN:X-A|DTSTART:x|END:X-A");
    assert_eq!(refused(&inner), "Invalid(MissingStart) at 5");
    // A missing TZOFFSETTO is the same fault as a missing TZOFFSETFROM.
    let no_to = plain("").replace("|TZOFFSETTO:-0400", "");
    assert_eq!(refused(&no_to), "Invalid(IcalOffset) at 5");

    // The BEGIN of the 1,025th observance is on line 5 + 5 × 1,024. The faults of the
    // observances before it come first, and its own do not.
    let same = |n: usize| vec![plain(""); n].join("|");
    assert!(zone(&same(1_024)).is_ok());
    let bad = "BEGIN:DAYLIGHT|x|END:DAYLIGHT";
    let beyond = format!("{}|{bad}", same(1_024));
    assert_eq!(refused(&beyond), "InputLimit at 5125");
    let before = format!("{}|{bad}|{}", same(1_023), plain(""));
    assert_eq!(refused(&before), "Invalid(ContentLine) at 5121");
    // "4,096" is that of each observance, and of the definition for itself.
    let comments = "|COMMENT:x".repeat(4_095);
    let full = format!("{}{comments}", plain(""));
    assert!(zone(&full).is_ok());
    // The TZID and 4,095 lines are 4,096. The observance has the lines 5 to 9.
    assert_eq!(refused(&format!("{full}|COMMENT:x")), "InputLimit at 4105");
}

/// "The RRULE has the faults of a rule in steps 1 to 4 there, for a start that is not a
/// DATE. After them an UNTIL that is not in UTC".
#[test]
fn faults_of_a_rule() {
    let longest = |n: usize| format!("FREQ=YEARLY;COUNT={}1", "0".repeat(n - 19));
    for (rule, wanted) in [
        (longest(65_536), "ok"),
        // Step 1, in its order.
        (longest(65_537), "InputLimit"),
        (format!("{}é", longest(65_535)), "InputLimit"),
        ("FREQ=é;X".into(), "Invalid(NonAsciiRule)"),
        ("".into(), "Invalid(RulePart)"),
        // One `;` at the end is ignored.
        ("FREQ=YEARLY;".into(), "ok"),
        ("FREQ=YEARLY;;".into(), "Invalid(RulePart)"),
        ("FREQ=YEARLY;X-A=1;COUNT=0".into(), "Unsupported(RulePart)"),
        ("FREQ=YEARLY;COUNT= 2".into(), "Invalid(RuleWhitespace)"),
        (
            "COUNT=2;UNTIL=20240604T000000".into(),
            "Invalid(MissingFrequency)",
        ),
        (
            "FREQ=YEARLY;COUNT=2;UNTIL=20240604".into(),
            "Invalid(CountWithUntil)",
        ),
        // The start is no DATE.
        ("FREQ=YEARLY;BYSECOND=60".into(), "Unsupported(LeapSecond)"),
        // Step 4 before the type of UNTIL, and its form before both.
        (
            "FREQ=YEARLY;BYSETPOS=1;UNTIL=20240604".into(),
            "Invalid(PositionAlone)",
        ),
        (
            "FREQ=YEARLY;BYSETPOS=1;UNTIL=2024".into(),
            "Invalid(DateTimeSyntax)",
        ),
        (
            "FREQ=YEARLY;UNTIL=20240604T000000".into(),
            "Invalid(UntilType)",
        ),
        // "The other faults of step 5 there do not exist here."
        ("FREQ=YEARLY;UNTIL=20240604t000000z".into(), "ok"),
        ("FREQ=SECONDLY;COUNT=1;BYMONTH=3".into(), "InputLimit at 3"),
        ("FREQ=SECONDLY;UNTIL=20230312T070001Z".into(), "ok"),
    ] {
        let wanted = match wanted {
            "ok" => Ok(()),
            fault if fault.contains(" at ") => Err(fault.to_string()),
            fault => Err(format!("{fault} at 9")),
        };
        let found = zone(&plain(&format!("RRULE:{rule}"))).map(drop);
        assert_eq!(found, wanted, "{}", &rule[..rule.len().min(60)]);
    }
    // An UNTIL before the start gives no onset, which is a fault of the zone.
    let early = plain("RRULE:FREQ=YEARLY;UNTIL=20230312T065959Z");
    assert_eq!(refused(&early), "Invalid(IcalObservance) at 3");
}

// ---------------------------------------------------------------- several definitions

/// Two definitions with these bodies. The first begins on line 3.
fn both(first: &str, second: &str) -> Result<(), String> {
    let second = format!("END:VTIMEZONE|BEGIN:VTIMEZONE|TZID:Depot|{second}");
    zone(&format!("{first}|{second}")).map(drop)
}

/// "Two definitions are equal as read if".
#[test]
fn equal_as_read() {
    let march = |more: &str| plain(more);
    // The first has the lines 5 to 9 and `more`, so the second begins on line 11 + the number
    // of those of `more`.
    let equal = |a: &str, b: &str| {
        let line = 11 + a.split('|').filter(|line| !line.is_empty()).count();
        let (one, other) = (both(&march(a), &march(b)), both(&march(b), &march(a)));
        assert_eq!(one.is_ok(), other.is_ok(), "{a} and {b}");
        match one {
            Ok(()) => true,
            Err(fault) => {
                assert_eq!(
                    fault,
                    format!("Invalid(IcalConflict) at {line}"),
                    "{a} and {b}"
                );
                false
            }
        }
    };
    // "RDATE, as the set of the clock readings of all its lines".
    let (a, b) = ("20240312T020000", "20250312T020000");
    assert!(equal(
        &format!("RDATE:{a},{b}"),
        &format!("RDATE:{b}|RDATE:{a},{a}")
    ));
    assert!(!equal(&format!("RDATE:{a},{b}"), &format!("RDATE:{a}")));
    // The start is an onset as well, but no date.
    assert!(!equal("RDATE:20230312T020000", ""));
    assert!(equal("TZNAME:EST|COMMENT:x", "TZNAME:EDT"));
    for (a, b, wanted) in [
        ("COUNT=2", "count=02", true),
        ("COUNT=2", "COUNT=3", false),
        ("COUNT=1", "", false),
        ("INTERVAL=1", "", true),
        ("INTERVAL=2", "", false),
        (
            "INTERVAL=2000000000;COUNT=1",
            "INTERVAL=2000000001;COUNT=1",
            false,
        ),
        ("WKST=MO", "", true),
        ("WKST=SU", "", false),
        ("UNTIL=20300101T000000Z", "until=20300101t000000z", true),
        ("UNTIL=20300101T000000Z", "UNTIL=20300101T000001Z", false),
        ("UNTIL=20300101T000000Z", "", false),
        ("BYMONTH=3,4", "BYMONTH=04,3,3", true),
        ("BYMONTH=3", "", false),
        ("BYDAY=1MO,-1SU", "BYDAY=-01SU,+1MO,1MO", true),
        ("BYDAY=MO;BYMONTH=3", "BYDAY=+1MO;BYMONTH=3", false),
        ("BYMONTHDAY=-1;BYMONTH=3", "BYMONTHDAY=31;BYMONTH=3", false),
        ("BYMONTHDAY=+12;BYMONTH=3", "BYMONTHDAY=12;BYMONTH=3", true),
        ("BYYEARDAY=71", "BYYEARDAY=+071", true),
        ("BYWEEKNO=10", "BYWEEKNO=10,11", false),
        (
            "BYHOUR=2;BYMINUTE=0;BYSECOND=0",
            "BYSECOND=00;BYMINUTE=00;BYHOUR=02",
            true,
        ),
        ("BYHOUR=2", "", false),
        ("BYMINUTE=0", "", false),
        ("BYSECOND=0", "", false),
        ("BYMONTH=3;BYSETPOS=1", "BYMONTH=3;BYSETPOS=1,1", true),
        ("BYMONTH=3;BYSETPOS=1", "BYMONTH=3;BYSETPOS=-1", false),
    ] {
        let rule = |parts: &str| match parts {
            "" => "RRULE:FREQ=YEARLY".to_string(),
            parts => format!("RRULE:FREQ=YEARLY;{parts}"),
        };
        assert_eq!(equal(&rule(a), &rule(b)), wanted, "{a} and {b}");
    }
    assert!(!equal(
        "RRULE:FREQ=YEARLY",
        "RRULE:FREQ=YEARLY;BYMONTH=3;BYMONTHDAY=12"
    ));
    assert!(!equal("RRULE:FREQ=YEARLY", ""));

    // DTSTART and the two offsets, by their values, whatever the name of the component.
    let same = observance("20230312t020000", "-050000", "-040000", "");
    let same = same.replace("STANDARD", "daylight");
    assert_eq!(both(&march(""), &same), Ok(()));
    let conflict = Err("Invalid(IcalConflict) at 11".to_string());
    for (start, from, to) in [
        ("20230312T020001", "-0500", "-0400"),
        ("20230312T020000", "-0501", "-0400"),
        ("20230312T020000", "-0500", "-040001"),
    ] {
        assert_eq!(both(&march(""), &observance(start, from, to, "")), conflict);
    }
    // "the first of one equals the first of the other", so their order counts.
    let other = observance("20231105T020000", "-0400", "-0500", "");
    let (one, two) = (
        format!("{}|{other}", march("")),
        format!("{other}|{}", march("")),
    );
    assert_eq!(both(&one, &one), Ok(()));
    assert_eq!(both(&one, &two), Err("Invalid(IcalConflict) at 16".into()));
    // "the same number of observances".
    assert_eq!(both(&march(""), &one), conflict);
    assert_eq!(both(&march(""), &format!("{0}|{0}", march(""))), conflict);
}

/// "read in the order of the file, each to its end. Each after the first is compared with
/// the first as soon as it is read." "The faults of the zone come after all of these."
#[test]
fn several_definitions_in_their_order() {
    let next = "END:VTIMEZONE|BEGIN:VTIMEZONE|TZID:Depot";
    let other = observance("20240312T020000", "-0500", "-0400", "");
    let bad = "BEGIN:STANDARD|x|END:STANDARD";
    let (one, two) = (plain(""), plain("RRULE:FREQ=DAILY"));
    let found = |bodies: [&str; 3]| refused(&bodies.join(&format!("|{next}|")));
    // Each `next` has three lines and an observance five, so the second begins on line 11
    // and the third on line 19. With a rule they begin on the lines 12 and 21.
    assert_eq!(found([&one, &other, bad]), "Invalid(IcalConflict) at 11");
    assert_eq!(found([&one, &one, bad]), "Invalid(ContentLine) at 22");
    assert_eq!(found([&one, &one, &other]), "Invalid(IcalConflict) at 19");
    assert_eq!(found([bad, &one, &other]), "Invalid(ContentLine) at 6");
    // The second is compared with the first, and not the third with the second.
    assert_eq!(found([&other, &one, &one]), "Invalid(IcalConflict) at 11");
    // A daily rule without an end has too many periods. That is found last, and names the
    // first definition.
    assert_eq!(found([&two, &two, &two]), "InputLimit at 3");
    assert_eq!(found([&two, &two, &one]), "Invalid(IcalConflict) at 21");
}

// ---------------------------------------------------------------- the labels of a rule

fn pattern(rule: &str) -> Pattern {
    Pattern::new(rule_of(rule).expect("a rule"))
}

fn rule_of(text: &str) -> Result<Recur, Fault> {
    vtimezone_reference::ical_reference::rule(text, false)
}

/// "the labels that the rule generates from start(o) as a floating start", and "With
/// COUNT they are the first COUNT of these". The rules marked RFC are examples of §3.8.5.3.
#[test]
fn labels_of_a_rule() {
    for (start, rule, wanted) in [
        // A start that the rule does not generate. The Sundays of March 2024 are the 3rd to
        // the 31st, and those of March 2025 the 2nd to the 30th.
        (
            "20240101T020000",
            "FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU;COUNT=2",
            &["20240331T020000", "20250330T020000"][..],
        ),
        // "its INTERVAL counts from the period that holds it": 2023, 2025 and 2027. March 1
        // is a Saturday in 2025 and a Monday in 2027.
        (
            "20230601T020000",
            "FREQ=YEARLY;INTERVAL=2;BYMONTH=3;BYDAY=2SU;COUNT=2",
            &["20250309T020000", "20270314T020000"],
        ),
        // "The rule still takes from it what its parts leave out".
        (
            "20230312T021503",
            "FREQ=YEARLY;COUNT=2",
            &["20230312T021503", "20240312T021503"],
        ),
        (
            "20240131T000000",
            "FREQ=MONTHLY;COUNT=3",
            &["20240131T000000", "20240331T000000", "20240531T000000"],
        ),
        (
            "20240229T000000",
            "FREQ=YEARLY;COUNT=2",
            &["20240229T000000", "20280229T000000"],
        ),
        (
            "20240315T000000",
            "FREQ=YEARLY;BYMONTH=1,4;COUNT=2",
            &["20240415T000000", "20250115T000000"],
        ),
        (
            "20240131T000000",
            "FREQ=MONTHLY;BYMONTHDAY=-1;COUNT=3",
            &["20240131T000000", "20240229T000000", "20240331T000000"],
        ),
        (
            "20240101T000000",
            "FREQ=YEARLY;BYYEARDAY=1,-1;COUNT=3",
            &["20240101T000000", "20241231T000000", "20250101T000000"],
        ),
        // RFC: the week starts matter.
        (
            "19970805T090000",
            "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=MO",
            &[
                "19970805T090000",
                "19970810T090000",
                "19970819T090000",
                "19970824T090000",
            ],
        ),
        (
            "19970805T090000",
            "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=SU",
            &[
                "19970805T090000",
                "19970817T090000",
                "19970819T090000",
                "19970831T090000",
            ],
        ),
        (
            "19970805T090000",
            "FREQ=WEEKLY;COUNT=2",
            &["19970805T090000", "19970812T090000"],
        ),
        // RFC: Monday of week 20. The next one has the weekday of its start, a Tuesday.
        (
            "19970512T090000",
            "FREQ=YEARLY;BYWEEKNO=20;BYDAY=MO;COUNT=3",
            &["19970512T090000", "19980511T090000", "19990517T090000"],
        ),
        (
            "19970513T090000",
            "FREQ=YEARLY;BYWEEKNO=20;COUNT=2",
            &["19970513T090000", "19980512T090000"],
        ),
        // 2020 has 53 weeks, so its last begins on December 28, and 2021 has 52.
        (
            "20200101T000000",
            "FREQ=YEARLY;BYWEEKNO=-1;BYDAY=MO;COUNT=2",
            &["20201228T000000", "20211227T000000"],
        ),
        // RFC: the 20th Monday of the year, and the next to last weekday of the month.
        (
            "19970519T090000",
            "FREQ=YEARLY;BYDAY=20MO;COUNT=3",
            &["19970519T090000", "19980518T090000", "19990517T090000"],
        ),
        (
            "19970929T090000",
            "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-2;COUNT=3",
            &["19970929T090000", "19971030T090000", "19971127T090000"],
        ),
        // RFC: the whole period is known before the start cuts it.
        (
            "19970904T090000",
            "FREQ=MONTHLY;BYDAY=TU,WE,TH;BYSETPOS=3;COUNT=3",
            &["19970904T090000", "19971007T090000", "19971106T090000"],
        ),
        // Two hours a day, and the second of them.
        (
            "20240101T060000",
            "FREQ=DAILY;BYHOUR=12,0;COUNT=2",
            &["20240101T120000", "20240102T000000"],
        ),
        (
            "20240101T130000",
            "FREQ=DAILY;BYHOUR=12,0;BYSETPOS=2;COUNT=1",
            &["20240102T120000"],
        ),
        (
            "20240101T231500",
            "FREQ=HOURLY;BYMINUTE=15,45;COUNT=3",
            &["20240101T231500", "20240101T234500", "20240102T001500"],
        ),
        (
            "20240101T233000",
            "FREQ=MINUTELY;INTERVAL=90;COUNT=3",
            &["20240101T233000", "20240102T010000", "20240102T023000"],
        ),
        (
            "20240101T235959",
            "FREQ=SECONDLY;INTERVAL=2;COUNT=2",
            &["20240101T235959", "20240102T000001"],
        ),
        (
            "20240131T235959",
            "FREQ=SECONDLY;BYMONTH=3;COUNT=1",
            &["20240301T000000"],
        ),
    ] {
        let found = pattern(rule).labels(label(start), LAST, usize::MAX);
        let wanted: Vec<i64> = wanted.iter().map(|text| label(text)).collect();
        assert_eq!(found, wanted, "{start} {rule}");
    }
}

/// `docs/engine.md`: "Only representable dates participate in BYSETPOS, including partial
/// weeks at years 0001 and 9999."
#[test]
fn positions_in_the_first_and_the_last_week() {
    // January 1 of year 1 is a Monday. Its week from Sunday begins in year 0.
    let first = pattern("FREQ=WEEKLY;WKST=SU;BYDAY=SU,MO;BYSETPOS=1;COUNT=2");
    let found = first.labels(FIRST, LAST, usize::MAX);
    assert_eq!(found, [label("00010101T000000"), label("00010107T000000")]);
    // December 31, 9999 is a Friday.
    let last = pattern("FREQ=WEEKLY;BYDAY=FR,SA;BYSETPOS=-1");
    let found = last.labels(label("99991220T000000"), LAST, usize::MAX);
    assert_eq!(found, [label("99991225T000000"), label("99991231T000000")]);
}

// ---------------------------------------------------------------- the zone

/// "labels(o)" and "onsets(o)".
#[test]
fn onsets_of_an_observance() {
    let observance = |start: &str, from: i64, dates: &[&str], rule: Option<&str>| Observance {
        start: label(start),
        dates: dates.iter().map(|date| label(date)).collect(),
        from,
        to: 0,
        rule: rule.map(pattern),
    };
    let check = |found: Observance, wanted: &[&str]| {
        let wanted: BTreeSet<i64> = wanted.iter().map(|text| instant(text)).collect();
        assert_eq!(found.onsets(), wanted, "{found:?}");
    };
    let (start, before, after) = ("20230312T020000", "20220101T000000", "20240101T000000");
    // "{start(o)} ∪ dates(o)", with the dates before the start.
    let dates = [before, after, start];
    let three = ["20220101T050000Z", "20230312T070000Z", "20240101T050000Z"];
    check(observance(start, -5 * HOUR, &dates, None), &three);
    // "rule(o) ∪ dates(o)": the start is no onset of its own, and the dates spend no COUNT.
    let rule = Some("FREQ=YEARLY;BYMONTH=7;BYMONTHDAY=1;COUNT=2");
    let wanted = [
        "20211231T220000Z",
        "20230701T000000Z",
        "20231231T220000Z",
        "20240701T000000Z",
    ];
    check(observance(start, 2 * HOUR, &[before, after], rule), &wanted);
    let rule = Some("FREQ=YEARLY;BYMONTH=7;BYMONTHDAY=1;COUNT=1");
    let again = observance(start, 2 * HOUR, &["20230701T020000"], rule);
    check(again, &["20230701T000000Z"]);
    // "l − from(o) ≤ UNTIL, inclusive", with an offset of its own.
    for (until, wanted) in [
        (
            "20240312T000000Z",
            &["20230312T000000Z", "20240312T000000Z"][..],
        ),
        ("20240311T235959Z", &["20230312T000000Z"]),
        ("20230311T235959Z", &[]),
    ] {
        let rule = format!("FREQ=YEARLY;UNTIL={until}");
        check(observance(start, 2 * HOUR, &[], Some(&rule)), wanted);
    }
    // "l − from(o) ≤ last". An onset before *first* is one.
    let end = "99991231T235959";
    check(observance(end, 0, &[], None), &["99991231T235959Z"]);
    check(observance(end, -1, &[], None), &[]);
    check(observance(end, -1, &[], Some("FREQ=YEARLY")), &[]);
    let early = observance("00010101T000000", 1, &[], None);
    assert_eq!(early.onsets(), BTreeSet::from([FIRST - 1]));
}

/// "offset(t)" and "The zone is a table".
#[test]
fn the_table() {
    // One observance: from, then to.
    assert_eq!(
        table(&plain("")),
        (-5 * HOUR, changes(&[("20230312T070000Z", -4 * HOUR)]))
    );
    // "An onset at or before first counts for the offset at first", also with others after.
    let at = |start: &str, from: &str, to: &str| observance(start, from, to, "");
    let later = at("20230101T000000", "+0500", "+0300");
    let onset = instant("20221231T190000Z");
    for from in ["+0000", "+0001"] {
        let zone = zone(&format!("{}|{later}", at("00010101T000000", from, "+0200"))).unwrap();
        assert_eq!(
            (zone.initial, &zone.changes[..]),
            (2 * HOUR, &[(onset, 3 * HOUR)][..])
        );
    }
    // One second after it there is a change.
    let zone_of = zone(&at("00010101T000001", "+0000", "+0200")).unwrap();
    assert_eq!(
        (zone_of.initial, zone_of.changes),
        (0, vec![(FIRST + 1, 7_200)])
    );
    // The last of two before *first*, whatever their order in the file.
    let (one, two) = ("00010101T000000", "00010101T010000");
    let two_early = format!(
        "{}|{}",
        at(two, "+0100", "+0200"),
        at(one, "+0300", "+0400")
    );
    assert_eq!(zone(&two_early).unwrap().initial, 2 * HOUR);
    // "If several observances have the earliest onset, the first of them in the file gives
    // it." Both onsets are 2023-01-01T00:00Z.
    let (a, b) = (
        at("20230101T010000", "+0100", "+0500"),
        at("20230101T020000", "+0200", "+0500"),
    );
    assert_eq!(table(&format!("{a}|{b}")).0, HOUR);
    assert_eq!(table(&format!("{b}|{a}")).0, 2 * HOUR);
    // An onset to the offset before the first one is no change, and the earliest onset still
    // gives that offset.
    let none = at("20230101T000000", "+0100", "+0100");
    assert_eq!(table(&none), (HOUR, vec![]));
    let next = at("20240101T000000", "+0700", "+0300");
    let wanted = changes(&[("20231231T170000Z", 3 * HOUR)]);
    assert_eq!(table(&format!("{next}|{none}")), (HOUR, wanted));
    // The name.
    assert_eq!(zone(&none).unwrap().zone.name, "Depot");
}

/// "The offset changes at the onset itself."
#[test]
fn the_offset_at_each_side_of_an_onset() {
    let zone = zone(&plain("")).unwrap().zone;
    let onset = instant("20230312T070000Z");
    assert_eq!(
        [onset - 1, onset].map(|t| zone.offset(t)),
        [-5 * HOUR, -4 * HOUR]
    );
    assert_eq!(
        [FIRST, LAST].map(|t| zone.offset(t)),
        [-5 * HOUR, -4 * HOUR]
    );
}

/// "The faults of the zone are looked for in this order", two at a time.
#[test]
fn faults_of_the_zone_in_their_order() {
    // Weighted periods, without any onset: 1,000,001 days, which UNTIL ends before the
    // month of the rule. 47071129 is the day after the last one of the limit.
    let empty = |until: &str| {
        let rule = "RRULE:FREQ=DAILY;BYMONTH=2;BYMONTHDAY=30;UNTIL=";
        observance(
            "19700101T000000",
            "+0000",
            "+0000",
            &format!("{rule}{until}T000000Z"),
        )
    };
    assert_eq!(refused(&empty("47071129")), "InputLimit at 3");
    assert_eq!(refused(&empty("47071128")), "Invalid(IcalObservance) at 3");

    // Days of the periods, before no onset and before a conflict. Six of these yearly
    // rules have 18,444,204 days and five 15,370,170.
    let never = |n: usize| vec![never_from_1601(); n].join("|");
    assert_eq!(refused(&never(6)), "InputLimit at 3");
    assert_eq!(refused(&never(5)), "Invalid(IcalObservance) at 3");
    let at = |to: &str| observance("20240101T000000", "+0000", to, "");
    let conflict = |n: usize| format!("{}|{}|{}", never(n), at("+0100"), at("+0200"));
    assert_eq!(refused(&conflict(6)), "InputLimit at 3");
    assert_eq!(refused(&conflict(5)), "Invalid(IcalConflict) at 3");

    // Too many onsets, with a conflict: one observance has 65,536 days, and the other
    // has the first of them with another offset.
    let days = |until: &str, to: &str| {
        let rule = format!("RRULE:FREQ=DAILY;UNTIL={until}T000000Z");
        observance("19700101T000000", "+0000", to, &rule)
    };
    let conflict = observance("19700101T000000", "+0000", "+0100", "");
    let two = |until: &str| format!("{}|{conflict}", days(until, "+0000"));
    assert_eq!(refused(&two("21490606")), "InputLimit at 3");
    assert_eq!(refused(&two("21490605")), "Invalid(IcalConflict) at 3");

    // A conflict after two changes that are too close.
    let at = |start: &str, to: &str| observance(start, "+0000", to, "");
    let close = format!(
        "{}|{}",
        at("20230101T000000", "+0100"),
        at("20230102T000000", "+0200")
    );
    assert_eq!(refused(&close), "Unsupported(TransitionSpacing) at 3");
    let third = at("20240101T000000", "+0100");
    let fourth = at("20240101T000000", "+0200");
    let all = format!("{close}|{third}|{fourth}");
    assert_eq!(refused(&all), "Invalid(IcalConflict) at 3");
    // Two onsets before *first* conflict as well.
    let early = |to: &str| observance("00010101T000000", "+0100", to, "");
    let two = format!("{}|{}", early("+0100"), early("+0200"));
    assert_eq!(refused(&two), "Invalid(IcalConflict) at 3");
}

/// An observance from 1601 with a yearly rule that gives no onset: 8,399 periods of 366
/// days, 3,074,034.
fn never_from_1601() -> String {
    let rule = "RRULE:FREQ=YEARLY;BYMONTH=2;BYMONTHDAY=30";
    observance("16010101T000000", "+0000", "+0000", rule)
}

/// "The sum over all o of the size of onsets(o)": the same onset of two observances counts
/// twice, one at or before *first* counts, and one after *last* does not.
#[test]
fn how_onsets_are_counted() {
    let days = |more: &str| {
        // 65,535 days.
        let rule = format!("RRULE:FREQ=DAILY;UNTIL=21490605T000000Z{more}");
        observance("19700101T000000", "+0000", "+0000", &rule)
    };
    let one = |start: &str, from: &str| observance(start, from, "+0000", "");
    let with = |other: String| zone(&format!("{}|{other}", days(""))).map(drop);
    let refused = Err("InputLimit at 3".to_string());
    assert_eq!(with(one("19700101T000000", "+0000")), Ok(()));
    let twice = observance("19700101T000000", "+0000", "+0000", "RDATE:19700102T000000");
    assert_eq!(with(twice.clone()), refused);
    let early = "RDATE:00010101T000000";
    let early = observance(
        "00010101T000000",
        "+0001",
        "+0000",
        &early.replace("01T", "02T"),
    );
    assert_eq!(with(early), refused);
    let late = observance("99991231T235959", "-0001", "+0000", "RDATE:19700102T000000");
    assert_eq!(with(late), Ok(()));
    // A set: a date that repeats a label of the rule counts once.
    assert!(zone(&days("|RDATE:19700102T000000,20230101T000000")).is_ok());
    assert!(zone(&days("|RDATE:19700102T000000,19690101T000000")).is_ok());
    let two = days("|RDATE:19680101T000000,19690101T000000");
    assert_eq!(zone(&two).map(drop), refused);
}

/// "two neighbouring changes of the table are less than 172,800 seconds, 48 hours, apart".
#[test]
fn changes_need_48_hours() {
    let at = |start: &str, to: &str| observance(start, "+0000", to, "");
    let two = |second: &str| {
        let first = at("20230101T000000", "+0100");
        zone(&format!("{first}|{}", at(second, "+0200"))).map(drop)
    };
    assert_eq!(two("20230103T000000"), Ok(()));
    let close = Err("Unsupported(TransitionSpacing) at 3".to_string());
    assert_eq!(two("20230102T235959"), close);
    // An onset between two changes that repeats the offset is no change.
    let three = |middle: &str| {
        let ends = format!(
            "{}|{}",
            at("20230101T000000", "+0100"),
            at("20230103T000000", "+0200")
        );
        zone(&format!("{ends}|{}", at("20230102T000000", middle))).map(drop)
    };
    assert_eq!(three("+0100"), Ok(()));
    assert_eq!(three("+0300"), close);
    // The offset at *first* is no change, so one right after it is accepted.
    let early = format!(
        "{}|{}",
        at("00010101T000000", "+0100"),
        at("00010101T000001", "+0200")
    );
    assert!(zone(&early).is_ok());
}

/// "At a change from a to b seconds at the instant x, the readings [...] do not occur [...]
/// occur twice". Each reading is looked for at every instant near the change.
#[test]
fn gaps_and_overlaps() {
    // a and b are 0 and 90 seconds, at x = 2023-01-10T00:00Z, and then back again.
    let up = observance("20230110T000000", "+0000", "+000130", "");
    let down = observance("20230120T000130", "+000130", "+0000", "");
    let zone = zone(&format!("{up}|{down}")).unwrap().zone;
    for (x, wanted) in [("20230110T000000Z", 0), ("20230120T000000Z", 2)] {
        let x = instant(x);
        for reading in x - 100..x + 200 {
            let near = x - 400..x + 400;
            let hits: Vec<i64> = near.filter(|t| t + zone.offset(*t) == reading).collect();
            let count = match (0..90).contains(&(reading - x)) {
                true => wanted,
                false => 1,
            };
            assert_eq!(hits.len(), count, "{}", reading - x);
            assert_eq!(zone.resolve(reading, LITERAL_CLOCK).unwrap(), hits);
        }
    }
}

// ---------------------------------------------------------------- versions

/// "A version" of "Derivations", and what the version leaves out.
#[test]
fn versions() {
    let version_of = |body: &str| zone(body).unwrap().version;
    let hour = observance("20230101T000000", "+0100", "+0100", "");
    assert_eq!(version_of(&hour), "vtimezone-738d78024b6d673c");
    let november = observance("20231105T020000", "-0400", "-0500", "");
    let both = version_of(&format!("{}|{november}", plain("")));
    assert_eq!(both, "vtimezone-7fe0f7086ebc9de3");
    // "Two definitions with the same offsets at all times": one with dates in the place of
    // the order, a name, and an onset that changes nothing.
    let same = format!(
        "{november}|{}|{november}",
        plain("TZNAME:x|RDATE:20230401T000000")
    );
    assert_eq!(version_of(&same), both);
    let other = observance("20231105T020001", "-0400", "-0500", "");
    assert_ne!(version_of(&format!("{}|{other}", plain(""))), both);
    // The empty text has the offset basis of FNV-1a, and one octet is one step: `0` is 30
    // hexadecimal, and (cbf29ce484222325 ^ 30) × 100000001b3 is af63ad4c86019caf.
    assert_eq!(version(0, &[]), "vtimezone-af63ad4c86019caf");
}

// ---------------------------------------------------------------- periods

fn ruled(start: &str, from: i64, rule: &str) -> Observance {
    Observance {
        start: label(start),
        dates: BTreeSet::new(),
        from,
        to: 0,
        rule: Some(pattern(rule)),
    }
}

/// "periods(o)" and the table of p.
#[test]
fn periods_of_each_frequency() {
    for (start, rule, periods) in [
        // "7,977 periods of the weight 1".
        ("20230312T020000", "FREQ=YEARLY;BYMONTH=3;BYDAY=2SU", 7_977),
        // "COUNT has no effect on it".
        ("20230312T020000", "FREQ=YEARLY;COUNT=1", 7_977),
        // "from 1601, has 8,399 periods".
        (
            "16011028T020000",
            "FREQ=YEARLY;BYDAY=SU;BYMONTH=10;BYSETPOS=-1",
            8_399,
        ),
        // "A daily rule from January 1, 1970 without an end has 2,932,897 periods".
        ("19700101T000000", "FREQ=DAILY", 2_932_897),
        ("19700101T000000", "FREQ=DAILY;INTERVAL=2932896", 2),
        ("19700101T000000", "FREQ=DAILY;INTERVAL=2932897", 1),
        // Both ends count, whatever their place in the period.
        ("20231231T235959", "FREQ=YEARLY;UNTIL=20240101T000000Z", 2),
        ("20240101T000000", "FREQ=YEARLY;UNTIL=20241231T235959Z", 1),
        ("20231231T000000", "FREQ=MONTHLY;UNTIL=20250101T000000Z", 14),
        (
            "20231231T000000",
            "FREQ=MONTHLY;INTERVAL=2;UNTIL=20250101T000000Z",
            7,
        ),
        // March 9, 2024 is a Saturday.
        ("20240309T000000", "FREQ=WEEKLY;UNTIL=20240310T235959Z", 1),
        ("20240309T000000", "FREQ=WEEKLY;UNTIL=20240311T000000Z", 2),
        (
            "20240309T000000",
            "FREQ=WEEKLY;WKST=SU;UNTIL=20240310T000000Z",
            2,
        ),
        (
            "20240309T000000",
            "FREQ=WEEKLY;WKST=SA;UNTIL=20240315T235959Z",
            1,
        ),
        (
            "20240309T000000",
            "FREQ=WEEKLY;WKST=SA;UNTIL=20240316T000000Z",
            2,
        ),
        ("20240309T235959", "FREQ=DAILY;UNTIL=20240310T000000Z", 2),
        ("20240309T235959", "FREQ=HOURLY;UNTIL=20240310T010000Z", 3),
        ("20240309T235959", "FREQ=MINUTELY;UNTIL=20240310T000100Z", 3),
        (
            "20240309T235959",
            "FREQ=MINUTELY;INTERVAL=2;UNTIL=20240310T000059Z",
            1,
        ),
        ("20240309T235959", "FREQ=SECONDLY;UNTIL=20240310T000001Z", 3),
        // "0 if end(o) < start(o)".
        ("20240309T000000", "FREQ=DAILY;UNTIL=20240309T000000Z", 1),
        ("20240309T000000", "FREQ=DAILY;UNTIL=20240308T235959Z", 0),
    ] {
        assert_eq!(ruled(start, 0, rule).periods(), periods, "{start} {rule}");
    }
    // The week of January 1, year 1 with WKST=SU is the period before 0.
    let sunday = ruled(
        "00010101T000000",
        0,
        "FREQ=WEEKLY;WKST=SU;UNTIL=00010107T000000Z",
    );
    assert_eq!(sunday.periods(), 2);
    // "min(UNTIL + from(o), 9999-12-31T23:59:59)".
    let until = |from| ruled("20240309T000000", from, "FREQ=DAILY;UNTIL=20240309T230000Z");
    assert_eq!(
        [0, HOUR, -HOUR].map(|from| until(from).periods()),
        [1, 2, 1]
    );
    let last = ruled("99991231T000000", HOUR, "FREQ=DAILY;UNTIL=99991231T235959Z");
    assert_eq!(last.periods(), 1);
}

/// "weight(o)" and "days(o)".
#[test]
fn weights() {
    let all = "BYSETPOS=1";
    let lists = |n: u32| (0..n).map(|v| v.to_string()).collect::<Vec<_>>().join(",");
    let (hours, sixty) = (lists(24), lists(60));
    for (rule, weight) in [
        ("FREQ=YEARLY;BYMONTH=3;BYHOUR=1,2".to_string(), 1),
        (format!("FREQ=YEARLY;BYDAY=SU;{all}"), 366),
        (format!("FREQ=YEARLY;BYMONTH=3,11,3;{all}"), 62),
        (format!("FREQ=MONTHLY;BYMONTH=3,11;{all}"), 31),
        (format!("FREQ=WEEKLY;BYDAY=SU;{all}"), 7),
        (format!("FREQ=DAILY;BYHOUR=1,01,2;{all}"), 2),
        (format!("FREQ=HOURLY;BYMINUTE=1,2,3;BYSECOND=4,5;{all}"), 6),
        // "n(X) is the number of different values", also if the period can hold only one.
        (format!("FREQ=SECONDLY;BYSECOND=4,5;{all}"), 2),
        (format!("FREQ=YEARLY;BYHOUR=0,6,12,18;{all}"), 1_464),
        // "366 × 86,400 = 31,622,400".
        (
            format!(
                "FREQ=YEARLY;BYDAY=SU,MO,TU,WE,TH,FR,SA;BYSETPOS=-1;BYHOUR={hours};\
                 BYMINUTE={sixty};BYSECOND={sixty}"
            ),
            31_622_400,
        ),
    ] {
        assert_eq!(pattern(&rule).weight(), weight, "{rule}");
    }
    let october = "FREQ=YEARLY;BYDAY=SU;BYMONTH=10;BYSETPOS=-1";
    assert_eq!(ruled("16011028T020000", 0, october).weighted(), 260_369);
}

/// "The sum is at most 1,000,000", over all observances with an RRULE.
#[test]
fn weighted_periods_are_summed() {
    // 999,999 days are the day before 47071128, and one more period is of another rule.
    let days = |until: &str| {
        let rule = format!("RRULE:FREQ=DAILY;BYMONTH=1;BYMONTHDAY=1;UNTIL={until}T000000Z");
        observance("19700101T000000", "+0000", "+0000", &rule)
    };
    let once = observance(
        "20230101T000000",
        "+0000",
        "+0000",
        "RRULE:FREQ=YEARLY;UNTIL=20230101T000000Z",
    );
    let unruled = observance("20230101T000000", "+0000", "+0000", "RDATE:20240101T000000");
    let with = |until: &str, other: &str| zone(&format!("{}|{other}", days(until))).map(drop);
    let refused = Err("InputLimit at 3".to_string());
    assert_eq!(with("47071127", &once), Ok(()));
    assert_eq!(with("47071128", &once), refused);
    assert_eq!(with("47071128", &unruled), Ok(()));
    // COUNT ends the search and not the number: hourly from 2023 is far over the limit.
    let hourly = observance(
        "20230101T000000",
        "+0000",
        "+0000",
        "RRULE:FREQ=HOURLY;COUNT=1",
    );
    assert_eq!(zone(&hourly).map(drop), refused);
    // Without BYSETPOS a large period is no large number. Its onsets are too many.
    let lists = |n: u32| (0..n).map(|v| v.to_string()).collect::<Vec<_>>().join(",");
    let dense = format!(
        "RRULE:FREQ=YEARLY;UNTIL=@;BYDAY=SU,MO,TU,WE,TH,FR,SA;BYHOUR={};BYMINUTE={1};BYSECOND={1}",
        lists(24),
        lists(60)
    );
    // The labels of the first period before the start do not count: 65,536 seconds from the
    // start on, the last included, are 18 hours, 12 minutes and 15 seconds.
    let seconds = |until: &str| {
        let rule = dense.replace('@', until);
        zone(&observance("20231231T000000", "+0000", "+0000", &rule)).map(drop)
    };
    assert_eq!(seconds("20231231T181215Z"), Ok(()));
    assert_eq!(seconds("20231231T181216Z"), refused);
    assert_eq!(seconds("99990101T000000Z"), refused);
}

/// "searched(o)".
#[test]
fn days_of_the_periods_of_each_frequency() {
    for (start, rule, days) in [
        // 7,977 × 366, and no other part nor COUNT has an effect.
        ("20230312T020000", "FREQ=YEARLY", 2_919_582),
        (
            "20230312T020000",
            "FREQ=YEARLY;COUNT=1;BYMONTH=3;BYDAY=2SU;BYHOUR=1,2;BYSETPOS=1",
            2_919_582,
        ),
        // 14 months, and 7 with INTERVAL=2.
        (
            "20231231T000000",
            "FREQ=MONTHLY;UNTIL=20250101T000000Z",
            434,
        ),
        (
            "20231231T000000",
            "FREQ=MONTHLY;INTERVAL=2;BYMONTHDAY=1;UNTIL=20250101T000000Z",
            217,
        ),
        // Two weeks.
        ("20240309T000000", "FREQ=WEEKLY;UNTIL=20240311T000000Z", 14),
        ("20240309T235959", "FREQ=DAILY;UNTIL=20240310T000000Z", 2),
        ("20240309T235959", "FREQ=HOURLY;UNTIL=20240310T010000Z", 3),
        ("20240309T235959", "FREQ=MINUTELY;UNTIL=20240310T000100Z", 3),
        ("20240309T235959", "FREQ=SECONDLY;UNTIL=20240310T000001Z", 3),
        ("20240309T000000", "FREQ=YEARLY;UNTIL=20240308T235959Z", 0),
    ] {
        assert_eq!(ruled(start, 0, rule).searched(), days, "{start} {rule}");
    }
    // "Each period counts whole", so File C and Outlook have 2 × 7,977 × 366 and
    // 2 × 8,399 × 366 days.
    let yearly = |start: &str| ruled(start, 0, "FREQ=YEARLY;BYMONTH=3;BYDAY=2SU").searched();
    assert_eq!(2 * yearly("20230312T020000"), 5_839_164);
    assert_eq!(2 * yearly("16010311T020000"), 6_148_068);
}

/// "The sum is at most 16,000,000", over all observances with an RRULE.
#[test]
fn days_of_the_periods_are_summed() {
    // Five yearly rules leave 629,830 days. May 31, 3694 is 629,829 days after January
    // 1, 1970: four cycles of 146,097 days to 3570, 124 years with 31 leap days, and 150
    // days.
    let with = |until: &str| {
        let rule = format!("RRULE:FREQ=DAILY;BYMONTH=2;BYMONTHDAY=30;UNTIL={until}T000000Z");
        let daily = observance("19700101T000000", "+0000", "+0000", &rule);
        let yearly = vec![never_from_1601(); 5].join("|");
        refused(&format!("{yearly}|{daily}"))
    };
    // Nothing has an onset, so at the limit that is the fault.
    assert_eq!(with("36940531"), "Invalid(IcalObservance) at 3");
    assert_eq!(with("36940601"), "InputLimit at 3");
    // An observance without an RRULE has no days.
    let unruled = observance("20240101T000000", "+0000", "+0000", "");
    let limit = "RRULE:FREQ=DAILY;BYMONTH=2;BYMONTHDAY=30;UNTIL=36940531T000000Z";
    let daily = observance("19700101T000000", "+0000", "+0000", limit);
    let yearly = vec![never_from_1601(); 5].join("|");
    assert_eq!(
        zone(&format!("{yearly}|{daily}|{unruled}")).map(drop),
        Ok(())
    );
}

// ---------------------------------------------------------------- second ways

/// The same cases in every run, unless `PROPTEST_RNG_SEED` is set.
fn config(cases: u32) -> ProptestConfig {
    let mut config = ProptestConfig {
        failure_persistence: None,
        ..ProptestConfig::default()
    };
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = cases;
    }
    if std::env::var_os("PROPTEST_RNG_SEED").is_none() {
        config.rng_seed = RngSeed::Fixed(0x2_2026_1225);
    }
    config
}

/// A rule as its text, with a start. Some of the combinations are refused.
fn rules() -> impl Strategy<Value = (i64, String)> {
    fn some<T: std::fmt::Display + std::fmt::Debug>(
        name: &'static str,
        item: impl Strategy<Value = T>,
    ) -> impl Strategy<Value = String> {
        let list = proptest::collection::vec(item, 1..4);
        prop_oneof![
            3 => Just(String::new()),
            1 => list.prop_map(move |list| {
                let list: Vec<String> = list.iter().map(T::to_string).collect();
                format!(";{name}={}", list.join(","))
            }),
        ]
    }
    const DAYS: [&str; 7] = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
    let signed =
        |most: i64| (1..=most, any::<bool>()).prop_map(|(n, back)| if back { -n } else { n });
    let weekday = (0..7_usize, prop_oneof![2 => Just(0), 1 => signed(5)]);
    let weekday = weekday.prop_map(|(day, n)| match n {
        0 => DAYS[day].to_string(),
        n => format!("{n}{}", DAYS[day]),
    });
    let names = [
        "YEARLY", "MONTHLY", "WEEKLY", "DAILY", "HOURLY", "MINUTELY", "SECONDLY",
    ];
    let days = (
        some("BYMONTH", 1..=12_i64),
        some("BYWEEKNO", signed(53)),
        some("BYYEARDAY", signed(366)),
        some("BYMONTHDAY", signed(31)),
        some("BYDAY", weekday),
    );
    let clocks = (
        some("BYHOUR", 0..24_i64),
        some("BYMINUTE", 0..60_i64),
        some("BYSECOND", 0..60_i64),
        some("BYSETPOS", signed(4)),
    );
    let start = label("19900101T000000")..label("20300101T000000");
    let head = (start, 0..7_usize, 1..5_u32, 0..7_usize);
    (head, days, clocks).prop_map(move |((start, freq, interval, wkst), d, c)| {
        let head = format!(
            "FREQ={};INTERVAL={interval};WKST={}",
            names[freq], DAYS[wkst]
        );
        let days = format!("{}{}{}{}{}", d.0, d.1, d.2, d.3, d.4);
        (start, format!("{head}{days}{}{}{}{}", c.0, c.1, c.2, c.3))
    })
}

/// How far a comparison looks, so that a period or two of each frequency is in it.
fn reach(freq: Frequency) -> i64 {
    use Frequency::*;
    match freq {
        Yearly => 6 * 366 * DAY,
        Monthly => 800 * DAY,
        Weekly => 300 * DAY,
        Daily => 120 * DAY,
        Hourly => 12 * DAY,
        Minutely => DAY / 2,
        Secondly => 2_000,
    }
}

/// The labels by the enumeration that the other models use.
fn enumerated(rule: &Rule, start: i64, last: i64) -> Vec<i64> {
    let civil = |label: i64| {
        chrono::DateTime::from_timestamp(label, 0)
            .unwrap()
            .naive_utc()
    };
    let labels = rule
        .enumerate(civil(start), civil(last), usize::MAX)
        .unwrap();
    labels
        .iter()
        .map(|label| label.and_utc().timestamp())
        .collect()
}

proptest! {
    #![proptest_config(config(1_500))]

    /// The labels of the two enumerations, and the number of the periods and their weight
    /// by counting. The profile: "The weight is never less than the largest set of a
    /// period".
    #[test]
    fn the_other_enumeration_agrees((start, text) in rules()) {
        let Ok(recur) = rule_of(&text) else {
            return Ok(());
        };
        let last = start + reach(recur.rule.freq);
        let labels = enumerated(&recur.rule, start, last);
        let interval = i64::from(recur.rule.interval);
        let positions = !recur.rule.positions.is_empty();
        let mut whole = recur.rule;
        whole.positions.clear();
        let pattern = pattern(&text);
        prop_assert_eq!(&pattern.labels(start, last, usize::MAX), &labels, "{}", text);
        // The first labels are the same ones.
        prop_assert_eq!(&pattern.labels(start, last, 3)[..], &labels[..labels.len().min(3)]);

        // Each label is in a period that the interval reaches.
        let first = pattern.period(start);
        for label in &labels {
            prop_assert_eq!((pattern.period(*label) - first) % interval, 0);
        }
        if positions {
            // The set of a period without BYSETPOS.
            let mut sizes: BTreeMap<i64, i64> = BTreeMap::new();
            for label in enumerated(&whole, start, last) {
                *sizes.entry(pattern.period(label)).or_default() += 1;
            }
            let largest = sizes.values().max().copied().unwrap_or(0);
            prop_assert!(largest <= pattern.weight(), "{} {}", largest, text);
        }
    }

    /// *periods(o)* is the number of the periods of the interval that meet the time from
    /// the start to the end.
    #[test]
    fn periods_by_counting((start, text) in rules(), part in 0.0..1.0_f64) {
        let Ok(recur) = rule_of(&text) else {
            return Ok(());
        };
        let freq = recur.rule.freq;
        let last = start + (reach(freq).min(40 * DAY) as f64 * part) as i64;
        let until = chrono::DateTime::from_timestamp(last, 0).unwrap();
        let text = format!("{text};UNTIL={}", until.format("%Y%m%dT%H%M%SZ"));
        let pattern = pattern(&text);
        // Every period that begins or goes on in that time holds a minute mark, an end of
        // the time, or is a second.
        let step = if freq == Frequency::Secondly { 1 } else { 60 };
        let marks = (start.div_euclid(step)..=last.div_euclid(step)).map(|n| n * step);
        let marks = marks.filter(|t| (start..=last).contains(t)).chain([start, last]);
        let met: BTreeSet<i64> = marks.map(|t| pattern.period(t)).collect();
        let (first, interval) = (pattern.period(start), pattern.interval);
        let counted = met.iter().filter(|p| (*p - first) % interval == 0).count() as i64;
        let observance = Observance {
            start,
            dates: BTreeSet::new(),
            from: 0,
            to: 0,
            rule: Some(pattern),
        };
        prop_assert_eq!(observance.periods(), counted, "{}", text);
    }
}

type Drawn = Vec<(i64, i64, i64, Vec<i64>)>;

/// Observances with a start and dates on a grid of 12 hours in 40 days, so that onsets
/// meet, and offsets of a few hours.
fn observances() -> impl Strategy<Value = Drawn> {
    let time = || (0..80_i64).prop_map(|n| n * DAY / 2);
    let offset = || (-2..=2_i64).prop_map(|n| n * DAY / 8);
    let dates = proptest::collection::vec(time(), 0..3);
    proptest::collection::vec((time(), offset(), offset(), dates), 1..4)
}

/// The formula of offset(t), read by the letter: the last onset at or before t, or the
/// TZOFFSETFROM of the earliest one.
fn by_formula(drawn: &Drawn, t: i64) -> i64 {
    let mut last: Option<(i64, i64)> = None;
    let mut earliest: Option<(i64, i64)> = None;
    for (start, from, to, dates) in drawn {
        for label in [*start].iter().chain(dates) {
            let onset = label - from;
            if onset <= t && last.is_none_or(|(x, _)| onset > x) {
                last = Some((onset, *to));
            }
            if earliest.is_none_or(|(x, _)| onset < x) {
                earliest = Some((onset, *from));
            }
        }
    }
    last.or(earliest).unwrap().1
}

fn written(drawn: &Drawn, zero: i64) -> String {
    let time = |t: i64| {
        let time = chrono::DateTime::from_timestamp(zero + t, 0).unwrap();
        time.format("%Y%m%dT%H%M%S").to_string()
    };
    let offset = |o: i64| {
        let sign = if o < 0 { '-' } else { '+' };
        format!("{sign}{:02}{:02}", o.abs() / 3_600, o.abs() / 60 % 60)
    };
    let one = |(start, from, to, dates): &(i64, i64, i64, Vec<i64>)| {
        let dates: Vec<String> = dates
            .iter()
            .map(|t| format!("RDATE:{}", time(*t)))
            .collect();
        observance(
            &time(*start),
            &offset(*from),
            &offset(*to),
            &dates.join("|"),
        )
    };
    drawn.iter().map(one).collect::<Vec<_>>().join("|")
}

proptest! {
    #![proptest_config(config(1_500))]

    /// The table against the formula, a second before each grid point, at it and after it.
    /// A refused definition has the fault that the formula shows.
    #[test]
    fn the_table_is_the_formula(drawn in observances()) {
        let zero = label("20230101T000000");
        // Two onsets at one instant with different offsets.
        let mut at: BTreeMap<i64, BTreeSet<i64>> = BTreeMap::new();
        for (start, from, to, dates) in &drawn {
            for label in [*start].iter().chain(dates) {
                at.entry(label - from).or_default().insert(*to);
            }
        }
        let conflict = at.values().any(|to| to.len() > 1);
        // Every onset is on a grid of three hours.
        let grid = (-10..330).map(|n| n * DAY / 8);
        let changed = |t: &i64| by_formula(&drawn, *t) != by_formula(&drawn, t - 1);
        let changes: Vec<i64> = grid.clone().filter(changed).collect();
        let close = changes.windows(2).any(|pair| pair[1] - pair[0] < 2 * DAY);
        let zone = zone(&written(&drawn, zero));
        let wanted = match (conflict, close) {
            (true, _) => Err("Invalid(IcalConflict) at 3".to_string()),
            (_, true) => Err("Unsupported(TransitionSpacing) at 3".to_string()),
            _ => Ok(()),
        };
        prop_assert_eq!(zone.as_ref().map(drop).map_err(String::clone), wanted);
        let Ok(found) = zone else { return Ok(()) };
        for t in grid.flat_map(|t| [t - 1, t, t + 1]) {
            prop_assert_eq!(found.zone.offset(zero + t), by_formula(&drawn, t));
        }
        let at: Vec<i64> = found.changes.iter().map(|change| change.0 - zero).collect();
        prop_assert_eq!(at, changes);
    }
}

/// The generators reach what they are for. The seed is fixed.
#[test]
fn the_generators_reach_the_interesting_cases() {
    use proptest::strategy::ValueTree;
    use proptest::test_runner::TestRunner;
    let mut runner = TestRunner::new(ProptestConfig {
        rng_seed: RngSeed::Fixed(7),
        ..ProptestConfig::default()
    });
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for _ in 0..1_500 {
        let (start, text) = rules().new_tree(&mut runner).unwrap().current();
        let known = match rule_of(&text) {
            Err(_) => "refused".to_string(),
            Ok(recur) => {
                let last = start + reach(recur.rule.freq);
                match (
                    enumerated(&recur.rule, start, last).len(),
                    recur.rule.positions.is_empty(),
                ) {
                    (0, _) => "no label".to_string(),
                    (_, false) => "positions".to_string(),
                    _ => format!("{:?}", recur.rule.freq),
                }
            }
        };
        *seen.entry(known).or_default() += 1;
        let drawn = observances().new_tree(&mut runner).unwrap().current();
        let zone = zone(&written(&drawn, label("20230101T000000")));
        let kind = zone.map_or_else(
            |e| e,
            |zone| format!("{} changes", zone.changes.len().min(3)),
        );
        *seen.entry(kind).or_default() += 1;
    }
    println!("{seen:?}");
    assert_eq!(seen.len(), 16, "{seen:?}");
    assert!(seen.values().all(|&count| count >= 20), "{seen:?}");
}

/// A definition with the rules of New York since 1967 against the bundled data, which has
/// them from another source. The changes of rules are those of the example of §3.6.5.
#[test]
fn new_york_as_in_the_rfc() {
    let daylight = |start: &str, rule: &str| {
        let rule = format!("RRULE:FREQ=YEARLY;{rule}");
        observance(start, "-0500", "-0400", &rule).replace("STANDARD", "DAYLIGHT")
    };
    let standard = |start: &str, rule: &str| {
        observance(
            start,
            "-0400",
            "-0500",
            &format!("RRULE:FREQ=YEARLY;{rule}"),
        )
    };
    let body = [
        daylight(
            "19670430T020000",
            "BYDAY=-1SU;BYMONTH=4;UNTIL=19730429T070000Z",
        ),
        standard(
            "19671029T020000",
            "BYDAY=-1SU;BYMONTH=10;UNTIL=20061029T060000Z",
        ),
        observance("19740106T020000", "-0500", "-0400", "RDATE:19750223T020000"),
        daylight(
            "19760425T020000",
            "BYDAY=-1SU;BYMONTH=4;UNTIL=19860427T070000Z",
        ),
        daylight(
            "19870405T020000",
            "BYDAY=1SU;BYMONTH=4;UNTIL=20060402T070000Z",
        ),
        daylight("20070311T020000", "BYDAY=2SU;BYMONTH=3"),
        standard("20071104T020000", "BYDAY=1SU;BYMONTH=11"),
    ];
    let found = zone(&body.join("|")).unwrap().zone.changes();
    let bundled = iana("America/New_York").unwrap().changes();
    let since = |changes: Vec<(i64, i64, i64)>| {
        let from = instant("19670101T000000Z");
        changes
            .into_iter()
            .filter(|c| c.0 >= from)
            .collect::<Vec<_>>()
    };
    let (found, bundled) = (since(found), since(bundled));
    // Two a year from 1967 through 9999.
    assert_eq!(found.len(), 2 * (9_999 - 1_967 + 1));
    assert!(found == bundled);
}

/// A file with one octet replaced, at every place. Nothing panics.
#[test]
fn a_damaged_definition_gives_an_answer() {
    let day = "RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20300101T000000Z";
    let whole = change(&format!("C: 8 = `{day}` and 14 = `RDATE:20241103T020000`"));
    let mut kinds = BTreeSet::new();
    for at in 0..whole.len() {
        for octet in [0xff, b'0', b'9', b';', b'\n'] {
            let mut damaged = whole.clone();
            damaged[at] = octet;
            for mode in [Mode::UnknownNames, Mode::Always] {
                match rows(&damaged, mode, context(&iana)) {
                    Err(_) => kinds.insert("stream"),
                    Ok(rows) if rows.iter().all(|row| row.1.is_ok()) => kinds.insert("items"),
                    Ok(_) => kinds.insert("row"),
                };
            }
        }
    }
    assert_eq!(kinds.len(), 3);
}
