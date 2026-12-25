//! The tests of the model of the reader of calendar files. Nothing here uses
//! Occura, because the engine does not read calendar files yet.
//!
//! `examples!` holds every example of `docs/icalendar.md` with the outcome that the
//! document states, and `the_examples_are_those_of_the_profile` compares the two
//! lists. The instants, and every expected value of the other tests, were derived by
//! hand from that document, from `docs/rfc5545.md` and from a calendar. Never paste
//! what the model printed.
mod ical_reference;
#[allow(dead_code, unused_imports, clippy::duplicate_mod)]
mod series_reference;

use ical_reference::*;
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::sync::OnceLock;

const PROFILE: &str = include_str!("../docs/icalendar.md");

/// "Notation of the examples".
const FILE_A: [&str; 11] = [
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
const FILE_B: [&str; 17] = [
    FILE_A[0],
    FILE_A[1],
    FILE_A[2],
    FILE_A[3],
    FILE_A[4],
    FILE_A[5],
    FILE_A[6],
    FILE_A[7],
    FILE_A[8],
    FILE_A[9],
    "BEGIN:VEVENT",
    "UID:a@example.com",
    "RECURRENCE-ID;TZID=America/New_York:20240604T120000",
    "DTSTART;TZID=America/New_York:20240604T150000",
    "DTEND;TZID=America/New_York:20240604T163000",
    "END:VEVENT",
    "END:VCALENDAR",
];

/// Items are written `MMDD HHMM-HHMM` or `MMDD HHMM-MMDD HHMM`, in UTC and 2024, in
/// the order of their starts.
type Items = &'static [&'static str];
/// "The June series": noon in New York is 16:00Z in June.
const JUNE: Items = &[
    "0603 1600-1700",
    "0604 1600-1700",
    "0605 1600-1700",
    "0606 1600-1700",
    "0607 1600-1700",
];
const MOVED: Items = &[
    "0603 1600-1700",
    "0604 1900-2030",
    "0605 1600-1700",
    "0606 1600-1700",
    "0607 1600-1700",
];
const WITHOUT_4: Items = &[
    "0603 1600-1700",
    "0605 1600-1700",
    "0606 1600-1700",
    "0607 1600-1700",
];
/// The override of file B without its master.
const ALONE: Items = &["0604 1900-2030"];
/// The June series without an end.
const POINTS: Items = &[
    "0603 1600-1600",
    "0604 1600-1600",
    "0605 1600-1600",
    "0606 1600-1600",
    "0607 1600-1600",
];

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

fn zone(name: &str) -> Zone {
    thread_local!(static LOADED: RefCell<BTreeMap<String, Zone>> = RefCell::default());
    let load = || iana(name).unwrap();
    LOADED.with_borrow_mut(|loaded| loaded.entry(name.into()).or_insert_with(load).clone())
}

/// `iana`, without decoding New York again for each row.
fn bundled(name: &str) -> Result<Zone, Fault> {
    match name {
        "America/New_York" => Ok(zone(name)),
        name => iana(name),
    }
}

fn windows(name: &str) -> Result<Zone, Fault> {
    match name {
        "Eastern Standard Time" => Ok(zone("America/New_York")),
        name => bundled(name),
    }
}

fn instant(text: &str) -> i64 {
    let time = chrono::NaiveDateTime::parse_from_str(text, "%Y%m%dT%H%M%SZ");
    time.unwrap().and_utc().timestamp()
}

fn shown(from: i64, to: i64) -> String {
    let time = |t: i64| chrono::DateTime::from_timestamp(t, 0).unwrap();
    let (from, to) = (time(from), time(to));
    let day = match from.date_naive() == to.date_naive() {
        true => "",
        false => "%m%d ",
    };
    format!(
        "{}-{}",
        from.format("%m%d %H%M"),
        to.format(&format!("{day}%H%M"))
    )
}

fn name_of(fault: Fault) -> String {
    match fault {
        Fault::Invalid(Some(reason)) => format!("Invalid({reason})"),
        Fault::Invalid(None) => "Invalid".into(),
        Fault::Unsupported(Some(reason)) => format!("Unsupported({reason})"),
        Fault::Unsupported(None) => "Unsupported".into(),
        other => format!("{other:?}"),
    }
}

fn said(error: Error) -> String {
    format!("{} at {}", name_of(error.fault), error.line)
}

const YEAR_END: &str = "20241231T000000Z";

fn context(zones: Zones) -> Context {
    Context {
        zones,
        projection: None,
        policy: PRE_TRANSITION,
    }
}

type Built = Result<Vec<String>, String>;

fn built(row: &Row, context: Context) -> Built {
    let series = row.compile(context).map_err(said)?;
    let items = series.items(instant(YEAR_END)).map_err(name_of)?;
    Ok(items.iter().map(|i| shown(i.start, i.end)).collect())
}

/// Every row with its BEGIN line, or the fault of the stream.
fn rows_in(stream: &[u8], context: Context) -> Result<Vec<(usize, Built)>, String> {
    let rows = read_stream(stream).map_err(said)?;
    Ok(rows.iter().map(|r| (r.line, built(r, context))).collect())
}

fn rows(stream: &[u8]) -> Result<Vec<(usize, Built)>, String> {
    rows_in(stream, context(&bundled))
}

/// The items or the fault of the only row.
fn row_in(stream: &[u8], context: Context) -> Built {
    let rows = rows_in(stream, context).expect("no fault of the stream");
    let [(_, only)] = &rows[..] else {
        panic!("{} rows", rows.len());
    };
    only.clone()
}

fn row(stream: &[u8]) -> Built {
    row_in(stream, context(&bundled))
}

fn items(items: Items) -> Built {
    Ok(items.iter().map(|item| item.to_string()).collect())
}

fn fault(text: &str) -> Built {
    Err(text.to_string())
}

/// `<0D>` is one octet.
fn octets(text: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let hex = rest.strip_prefix('<').and_then(|r| r.split_once('>'));
        let hex = hex.filter(|(digits, _)| digits.len() == 2);
        if let Some((octet, after)) =
            hex.and_then(|(d, after)| Some((u8::from_str_radix(d, 16).ok()?, after)))
        {
            out.push(octet);
            rest = after;
        } else {
            out.extend(first.to_string().bytes());
            rest = &rest[first.len_utf8()..];
        }
    }
    out
}

fn stream<T: AsRef<str>>(lines: &[T]) -> Vec<u8> {
    let line = |line: &T| [octets(line.as_ref()), b"\r\n".to_vec()].concat();
    lines.iter().flat_map(line).collect()
}

/// Reads "7 = `X` and 9 + `X`, `Y` and 3 −", and returns the text after it.
fn changed(input: &str) -> (Vec<u8>, &str) {
    let (file, mut rest) = input.split_once(": ").expect("a file and its changes");
    let file: &[&str] = match file {
        "A" => &FILE_A,
        "B" => &FILE_B,
        _ => panic!("{file}"),
    };
    // What stands in the place of each line, and what follows it.
    let mut lines: Vec<(Option<String>, Vec<String>)> = file
        .iter()
        .map(|line| (Some(line.to_string()), vec![]))
        .collect();
    loop {
        let (number, after) = rest.split_once(' ').expect("a line number");
        let line = &mut lines[number.parse::<usize>().expect("a line number") - 1];
        let sign = after.chars().next().unwrap();
        rest = &after[sign.len_utf8()..];
        let mut given = Vec::new();
        while let Some(text) = rest
            .strip_prefix(if given.is_empty() { " `" } else { ", `" })
            .filter(|_| sign != '−')
        {
            let (text, after) = text.split_once('`').expect("a closing mark");
            given.push(text.to_string());
            rest = after;
        }
        match (sign, &given[..]) {
            ('=', [text]) => line.0 = Some(text.clone()),
            ('=', [text, more @ ..]) => *line = (Some(text.clone()), more.to_vec()),
            ('+', [_, ..]) => line.1 = given,
            ('−', []) => line.0 = None,
            _ => panic!("{input}"),
        }
        match rest.strip_prefix(" and ") {
            Some(next) => rest = next,
            None => break,
        }
    }
    let lines = lines
        .into_iter()
        .flat_map(|(own, more)| own.into_iter().chain(more));
    (stream(&lines.collect::<Vec<_>>()), rest)
}

fn change(input: &str) -> Vec<u8> {
    let (stream, rest) = changed(input);
    assert_eq!(rest, "", "{input}");
    stream
}

/// Runs one example of the document.
fn example(input: &str, outcome: &str, want: Want) {
    let (stream, rest) = changed(input);
    let new_york = zone("America/New_York");
    let mut context = context(&bundled);
    match rest {
        "" | " with a blank at the end" => {}
        ", projected to New York" => context.projection = Some(&new_york),
        rest if rest.starts_with(", with a resolver that answers that name") => {
            context.zones = &windows;
        }
        rest => panic!("{rest}"),
    }
    let found = rows_in(&stream, context);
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
        Stated => match outcome {
            "The June series" => one(items(JUNE)),
            "The moved series" => one(items(MOVED)),
            "One row without occurrences" => one(items(&[])),
            "No rows" => assert_eq!(found, Ok(vec![]), "{input}"),
            outcome if outcome.starts_with("The moved series, since") => one(items(MOVED)),
            outcome => {
                let (place, rest) = outcome.split_once(" `").expect("Row or Stream");
                let (error, rest) = rest.split_once('`').unwrap();
                let line = rest.strip_prefix(", line ").expect("a line");
                let line = line.split(['.', ',', ' ']).next().unwrap();
                let error = format!("{error} at {line}");
                match place {
                    "Row" => one(Err(error)),
                    "Stream" => assert_eq!(found, Err(error), "{input}"),
                    _ => panic!("{outcome}"),
                }
            }
        },
    }
}

// ---------------------------------------------------------------- the examples

/// One test for each row of a table, in the order of the document.
macro_rules! examples {
    ($table:ident: $($name:ident($input:expr, $outcome:expr, $want:expr);)*) => {
        mod $table {
            use super::*;

            pub const TEXTS: &[(&str, &str)] = &[$(($input, $outcome)),*];

            $(#[test]
            fn $name() {
                example($input, $outcome, $want);
            })*
        }
    };
}

examples! {
    choices:
        choice_01_octets_are_the_input(
            r#"A: 9 + `SUMMARY:Caf<C3>`, `<20><A9>`"#,
            r#"The June series"#,
            Stated
        );
        choice_02_undecodable_line_fails_its_row(
            r#"A: 9 + `SUMMARY:Caf<E9>`"#,
            r#"Row `Invalid(ContentLine)`, line 10"#,
            Stated
        );
        choice_05_byte_order_mark_is_ignored(
            r#"A: 1 = `<EF><BB><BF>BEGIN:VCALENDAR`"#,
            r#"The June series"#,
            Stated
        );
        choice_07_blank_is_part_of_the_value(
            r#"A: 7 = `DTSTART;TZID=America/New_York: 20240603T120000`"#,
            r#"Row `Invalid(DateTimeSyntax)`, line 4"#,
            Stated
        );
        choice_08_malformed_line_fails_its_series(
            r#"A: 9 + `SUMMARY:Lunch`, `Room 4`"#,
            r#"Row `Invalid(ContentLine)`, line 11"#,
            Stated
        );
        choice_09_skipped_property_is_not_examined(
            r#"A: 9 + `SUMMARY;X-A="x:Lunch`"#,
            r#"The June series"#,
            Stated
        );
        choice_10_unknown_property_is_skipped(
            r#"A: 9 + `DRESSCODE:CASUAL`"#,
            r#"The June series"#,
            Stated
        );
        choice_11_skipped_component_is_not_examined(
            r#"A: 9 + `BEGIN:VALARM`, `Room 4`, `END:VALARM`"#,
            r#"The June series"#,
            Stated
        );
        choice_12_quoted_parameters_equal_plain_ones(
            r#"B: 13 = `RECURRENCE-ID;VALUE="DATE-TIME";TZID="America/New_York":20240604T120000`"#,
            r#"The moved series"#,
            Stated
        );
        choice_13_tzid_with_an_escaped_quote(
            r#"A: 7 = `DTSTART;TZID=New^'York:20240603T120000`"#,
            r#"Row `Invalid(Tzid)`, line 7"#,
            Stated
        );
        choice_14_due_in_an_event(
            r#"A: 8 = `DUE;TZID=America/New_York:20240603T130000`"#,
            r#"Row `Invalid(Property)`, line 8"#,
            Stated
        );
        choice_15_repeated_status(
            r#"A: 9 + `STATUS:CONFIRMED`, `STATUS:CANCELLED`"#,
            r#"Row `Invalid(IcalRepeated)`, line 11"#,
            Stated
        );
        choice_16_event_in_an_event(
            r#"A: 9 + `BEGIN:VEVENT`, `END:VEVENT`"#,
            r#"Stream `Invalid(IcalStructure)`, line 10"#,
            Stated
        );
        choice_17_stream_without_its_end(
            r#"A: 11 −"#,
            r#"Stream `Invalid(IcalStructure)`, line 1"#,
            Stated
        );
        choice_18_free_busy_is_skipped(
            r#"A: 10 + `BEGIN:VFREEBUSY`, `UID:b`, `END:VFREEBUSY`"#,
            r#"The June series"#,
            Stated
        );
        choice_19_object_without_components(
            r#"A: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 −"#,
            r#"No rows"#,
            Stated
        );
        choice_20_no_version(
            r#"A: 2 −"#,
            r#"Stream `Invalid(IcalVersion)`, line 1"#,
            Stated
        );
        choice_21_version_that_is_a_range(
            r#"A: 2 = `VERSION:2.0;2.0`"#,
            r#"Stream `Unsupported(IcalVersion)`, line 2"#,
            Stated
        );
        choice_22_no_prodid(
            r#"A: 3 −"#,
            r#"The June series"#,
            Stated
        );
        choice_23_calendar_fault_in_a_second_object(
            r#"A: 11 + `BEGIN:VCALENDAR`, `VERSION:1.0`, `END:VCALENDAR`"#,
            r#"Stream `Unsupported(IcalVersion)`, line 13"#,
            Stated
        );
        choice_24_method_changes_nothing(
            r#"A: 3 + `METHOD:CANCEL`"#,
            r#"The June series"#,
            Stated
        );
        choice_25_one_uid_in_two_objects(
            r#"B: 10 + `END:VCALENDAR`, `BEGIN:VCALENDAR`, `VERSION:2.0`"#,
            r#"Two rows. The June series, and one item on June 4 from 19:00Z to 20:30Z"#,
            Rows(&[(4, Ok(JUNE)), (14, Ok(ALONE))])
        );
        choice_26_one_uid_on_an_event_and_a_todo(
            r#"B: 11 = `BEGIN:VTODO` and 15 = `DUE;TZID=America/New_York:20240604T163000` and 16 = `END:VTODO`"#,
            r#"Two rows, as in the row above"#,
            Rows(&[(4, Ok(JUNE)), (11, Ok(ALONE))])
        );
        choice_27_no_uid(
            r#"A: 5 −"#,
            r#"Row `Invalid(IcalUid)`, line 4"#,
            Stated
        );
        choice_28_uid_with_an_unescaped_comma(
            r#"B: 5 = `UID:a\,b` and 12 = `UID:a,b`"#,
            r#"The moved series"#,
            Stated
        );
        choice_29_two_masters(
            r#"A: 10 + `BEGIN:VEVENT`, `UID:a@example.com`, `DTSTART:20240610T160000Z`, `END:VEVENT`"#,
            r#"Row `Invalid(IcalMaster)`, line 11"#,
            Stated
        );
        choice_30_todo_with_due_alone(
            r#"A: 4 = `BEGIN:VTODO` and 7 − and 8 = `DUE:20240603T170000Z` and 9 − and 10 = `END:VTODO`"#,
            r#"One row without occurrences"#,
            Stated
        );
        choice_31_todo_with_a_date_and_no_end(
            r#"A: 4 = `BEGIN:VTODO` and 7 = `DTSTART;VALUE=DATE:20240603` and 8 − and 9 − and 10 = `END:VTODO`, projected to New York"#,
            r#"June 3 04:00Z to June 4 04:00Z"#,
            Items(&["0603 0400-0604 0400"])
        );
        choice_32_malformed_line_before_a_bad_date(
            r#"A: 7 = `DTSTART;TZID=America/New_York:2024` and 9 + `Room 4`"#,
            r#"Row `Invalid(ContentLine)`, line 10"#,
            Stated
        );
        choice_33_fault_of_meaning_names_the_begin_line(
            r#"A: 7 = `DTSTART;TZID=America/New_York:2024`"#,
            r#"Row `Invalid(DateTimeSyntax)`, line 4"#,
            Stated
        );
        choice_34_bad_sequence_fails_the_series(
            r#"B: 13 + `SEQUENCE:one`"#,
            r#"Row `Invalid(IcalSequence)`, line 14"#,
            Stated
        );
        choice_36_exrule(
            r#"A: 9 + `EXRULE:FREQ=DAILY;INTERVAL=2`"#,
            r#"Row `Unsupported(Property)`, line 4"#,
            Stated
        );
        choice_37_tzid_with_a_leading_slash(
            r#"A: 7 = `DTSTART;TZID=/America/New_York:20240603T120000` and 8 = `DURATION:PT1H`"#,
            r#"Row `MissingZone`, line 4"#,
            Stated
        );
        choice_38_zone_of_another_name(
            r#"A: 7 = `DTSTART;TZID=Eastern Standard Time:20240603T120000` and 8 = `DURATION:PT1H`, with a resolver that answers that name with the zone `America/New_York`"#,
            r#"The June series"#,
            Stated
        );
        choice_41_undecodable_line_in_an_alarm(
            r#"A: 9 + `BEGIN:VALARM`, `X-A:<E9>`, `END:VALARM`"#,
            r#"Row `Invalid(ContentLine)`, line 11"#,
            Stated
        );
        choice_42_no_dtstamp(
            r#"A: 6 −"#,
            r#"The June series"#,
            Stated
        );
        choice_43_lines_of_an_undecodable_component(
            r#"A: 9 + `SUMMARY:Caf<E9>`"#,
            r#"Row `Invalid(ContentLine)`, line 10. The component gives no lines"#,
            Stated
        );
}

examples! {
    content_lines:
        fold_with_a_space(
            r#"A: 7 = `DTSTART;TZID=America/New_`, `<20>York:20240603T120000`"#,
            r#"The June series"#,
            Stated
        );
        fold_with_tabs_and_spaces(
            r#"A: 7 = `DTSTART;TZID=America/New_York:2024`, `<09>0603T12`, `<20>0000`"#,
            r#"The June series"#,
            Stated
        );
        names_in_lower_case(
            r#"A: 7 = `dtstart;tzid=America/New_York:20240603T120000`"#,
            r#"The June series"#,
            Stated
        );
        line_of_one_space_is_a_fold(
            r#"A: 9 + `SUMMARY:one`, `<20>` and 10 = `end:vevent`"#,
            r#"The June series"#,
            Stated
        );
        name_ends_at_an_underscore(
            r#"A: 9 + `SUMMARY:one`, `<20><20>two`, `X_A:1`"#,
            r#"Row `Invalid(ContentLine)`, line 12"#,
            Stated
        );
        line_without_a_name(
            r#"A: 9 + `:x`"#,
            r#"Row `Invalid(ContentLine)`, line 10"#,
            Stated
        );
        name_without_a_colon(
            r#"A: 9 + `SUMMARY`"#,
            r#"Row `Invalid(ContentLine)`, line 10"#,
            Stated
        );
        control_character_in_a_skipped_property(
            r#"A: 9 + `SUMMARY:a<0B>b`"#,
            r#"The June series"#,
            Stated
        );
        carriage_return_in_a_uid(
            r#"A: 5 = `UID:a<0D>b`"#,
            r#"Row `Invalid(ContentLine)`, line 5"#,
            Stated
        );
        tab_in_a_uid(
            r#"A: 5 = `UID:a<09>b`"#,
            r#"The June series"#,
            Stated
        );
        undecodable_line_in_a_free_busy(
            r#"A: 3 + `BEGIN:VFREEBUSY`, `COMMENT:<E9>`, `END:VFREEBUSY`"#,
            r#"Stream `Invalid(ContentLine)`, line 5"#,
            Stated
        );
        undecodable_end_is_no_structure(
            r#"A: 7 = `DTSTART:x` and 9 + `BEGIN:VALARM`, `BEGIN:X-A`, `END:X-A<FF>`, `END:X-A`, `END:VALARM`"#,
            r#"Row `Invalid(ContentLine)`, line 12"#,
            Stated
        );
        first_line_cannot_continue(
            r#"A: 1 = `<20>BEGIN:VCALENDAR`"#,
            r#"Stream `Invalid(IcalStructure)`, line 1"#,
            Stated
        );
        end_without_a_colon(
            r#"A: 9 + `END`"#,
            r#"Row `Invalid(ContentLine)`, line 10"#,
            Stated
        );
        end_without_a_colon_in_the_object(
            r#"A: 3 + `END`"#,
            r#"Stream `Invalid(ContentLine)`, line 4"#,
            Stated
        );
        begin_without_a_colon(
            r#"A: 4 = `BEGIN VEVENT`"#,
            r#"Stream `Invalid(ContentLine)`, line 4"#,
            Stated
        );
        end_without_a_colon_in_an_alarm(
            r#"A: 9 + `BEGIN:VALARM`, `END`, `END:VALARM`"#,
            r#"The June series"#,
            Stated
        );
        undecodable_end_closes_nothing(
            r#"A: 10 = `END:VEVENT<E9>`"#,
            r#"Stream `Invalid(IcalStructure)`, line 11. Line 10 closes nothing"#,
            Stated
        );
}

examples! {
    parameters:
        unread_parameters_quotes_and_lists(
            r#"A: 7 = `DTSTART;X-A="1;2:3",4;TZID="America/New_York";X-A=:20240603T120000`"#,
            r#"The June series"#,
            Stated
        );
        value_in_lower_case(
            r#"A: 7 = `DTSTART;value=date-time;TZID=America/New_York:20240603T120000`"#,
            r#"The June series"#,
            Stated
        );
        parameter_without_equals(
            r#"A: 7 = `DTSTART;X-A;TZID=America/New_York:20240603T120000`"#,
            r#"Row `Invalid(Parameter)`, line 7"#,
            Stated
        );
        parameter_without_a_name(
            r#"A: 7 = `DTSTART;:20240603T160000Z`"#,
            r#"Row `Invalid(Parameter)`, line 7"#,
            Stated
        );
        two_values_of_a_tzid(
            r#"A: 7 = `DTSTART;TZID=America/New_York,UTC:20240603T120000`"#,
            r#"Row `Invalid(Parameter)`, line 7"#,
            Stated
        );
        quote_that_is_not_closed(
            r#"A: 7 = `DTSTART;TZID="America/New_York:20240603T120000`"#,
            r#"Row `Invalid(ParameterQuotes)`, line 7"#,
            Stated
        );
        text_after_a_closing_quote(
            r#"A: 7 = `DTSTART;TZID="America"/New_York:20240603T120000`"#,
            r#"Row `Invalid(ParameterQuotes)`, line 7"#,
            Stated
        );
        second_tzid(
            r#"A: 7 = `DTSTART;TZID=America/New_York;TZID=America/New_York:20240603T120000`"#,
            r#"Row `Invalid(DuplicateParameter)`, line 7"#,
            Stated
        );
        empty_tzid(
            r#"A: 7 = `DTSTART;TZID=:20240603T120000`"#,
            r#"Row `Invalid(EmptyParameter)`, line 7"#,
            Stated
        );
        value_type_time(
            r#"A: 7 = `DTSTART;VALUE=TIME;TZID=America/New_York:120000`"#,
            r#"Row `Unsupported(ValueType)`, line 7"#,
            Stated
        );
        value_type_of_a_rule(
            r#"A: 9 = `RRULE;VALUE=TEXT:FREQ=DAILY;COUNT=5`"#,
            r#"Row `Unsupported(ValueType)`, line 9"#,
            Stated
        );
        tzid_on_a_rule_is_skipped(
            r#"A: 9 = `RRULE;X-A=1;TZID=UTC:FREQ=DAILY;COUNT=5`"#,
            r#"The June series"#,
            Stated
        );
        no_colon_after_a_parameter(
            r#"A: 5 = `UID;X-A=1`"#,
            r#"Row `Invalid(ContentLine)`, line 5"#,
            Stated
        );
        tzid_ends_at_a_colon(
            r#"A: 7 = `DTSTART;TZID=GMT-05:00:20240603T120000` and 8 −"#,
            r#"Row `Invalid(DateTimeSyntax)`, line 4. The TZID ends at the colon"#,
            Stated
        );
        two_carets_are_one(
            r#"A: 7 = `DTSTART;TZID=a^^b:20240603T120000` and 8 −"#,
            r#"Row `MissingZone`, line 4. The name is `a^b`"#,
            Stated
        );
}

examples! {
    nesting:
        no_begin_of_the_object(
            r#"A: 1 −"#,
            r#"Stream `Invalid(IcalStructure)`, line 1"#,
            Stated
        );
        property_after_the_object(
            r#"A: 11 + `X-A:1`"#,
            r#"Stream `Invalid(IcalStructure)`, line 12"#,
            Stated
        );
        end_after_the_object(
            r#"A: 11 + `END:VCALENDAR`"#,
            r#"Stream `Invalid(IcalStructure)`, line 12"#,
            Stated
        );
        begin_with_a_parameter(
            r#"A: 4 = `BEGIN;X-A=1:VEVENT`"#,
            r#"Stream `Invalid(IcalStructure)`, line 4"#,
            Stated
        );
        begin_with_a_blank(
            r#"A: 4 = `BEGIN:VEVENT ` with a blank at the end"#,
            r#"Stream `Invalid(IcalStructure)`, line 4"#,
            Stated
        );
        no_end_of_the_event(
            r#"A: 10 −"#,
            r#"Stream `Invalid(IcalStructure)`, line 10. END:VCALENDAR meets an open VEVENT"#,
            Stated
        );
        end_of_another_component(
            r#"A: 10 = `END:VTODO`"#,
            r#"Stream `Invalid(IcalStructure)`, line 10"#,
            Stated
        );
        end_of_nothing_open(
            r#"A: 9 + `END:VALARM`"#,
            r#"Stream `Invalid(IcalStructure)`, line 10"#,
            Stated
        );
        innermost_open_component_is_named(
            r#"A: 10 − and 11 −"#,
            r#"Stream `Invalid(IcalStructure)`, line 4"#,
            Stated
        );
        calendar_in_a_calendar(
            r#"A: 3 + `BEGIN:VCALENDAR`"#,
            r#"Stream `Invalid(IcalStructure)`, line 4"#,
            Stated
        );
        calendar_in_a_skipped_component(
            r#"A: 3 + `BEGIN:X-A`, `BEGIN:VCALENDAR`, `END:VCALENDAR`, `END:X-A`"#,
            r#"Stream `Invalid(IcalStructure)`, line 5"#,
            Stated
        );
        end_with_a_blank(
            r#"A: 11 = `END:VCALENDAR<20>`"#,
            r#"Stream `Invalid(IcalStructure)`, line 11"#,
            Stated
        );
        event_in_a_skipped_component(
            r#"A: 3 + `BEGIN:X-A`, `BEGIN:VEVENT`, `END:VEVENT`, `END:X-A`"#,
            r#"The June series"#,
            Stated
        );
        components_in_a_skipped_component(
            r#"A: 9 + `BEGIN:PARTICIPANT`, `UID:p`, `DTSTART:x`, `BEGIN:VLOCATION`, `END:VLOCATION`, `END:PARTICIPANT`"#,
            r#"The June series"#,
            Stated
        );
        event_in_an_event_in_a_skipped_component(
            r#"A: 3 + `BEGIN:X-A`, `BEGIN:VEVENT`, `BEGIN:VEVENT`, `END:VEVENT`, `END:VEVENT`, `END:X-A`"#,
            r#"The June series"#,
            Stated
        );
        begin_with_a_parameter_in_a_skipped_component(
            r#"A: 3 + `BEGIN:X-A`, `BEGIN;X-B=1:VEVENT`, `END:VEVENT`, `END:X-A`"#,
            r#"Stream `Invalid(IcalStructure)`, line 5"#,
            Stated
        );
}

examples! {
    objects:
        version_1(
            r#"A: 2 = `VERSION:1.0`"#,
            r#"Stream `Unsupported(IcalVersion)`, line 2"#,
            Stated
        );
        version_with_a_parameter(
            r#"A: 2 = `VERSION;X-A=1:2.0`"#,
            r#"The June series"#,
            Stated
        );
        version_with_a_bad_parameter(
            r#"A: 2 = `VERSION;X-A:2.0`"#,
            r#"Stream `Invalid(Parameter)`, line 2"#,
            Stated
        );
        version_with_a_value_type(
            r#"A: 2 = `VERSION;VALUE=FLOAT:2.0`"#,
            r#"Stream `Unsupported(ValueType)`, line 2"#,
            Stated
        );
        second_version(
            r#"A: 3 + `VERSION:2.0`"#,
            r#"Stream `Invalid(IcalRepeated)`, line 4"#,
            Stated
        );
        calscale_and_wr_timezone(
            r#"A: 3 + `CALSCALE:gregorian`, `X-WR-TIMEZONE:Asia/Tokyo`"#,
            r#"The June series"#,
            Stated
        );
        calscale_julian(
            r#"A: 3 + `CALSCALE:JULIAN`"#,
            r#"Stream `Unsupported(IcalScale)`, line 4"#,
            Stated
        );
        second_method(
            r#"A: 3 + `METHOD:REQUEST`, `METHOD:REQUEST`"#,
            r#"Stream `Invalid(IcalRepeated)`, line 5"#,
            Stated
        );
        malformed_line_in_the_object(
            r#"A: 3 + `X_A:1`"#,
            r#"Stream `Invalid(ContentLine)`, line 4"#,
            Stated
        );
        version_after_the_components(
            r#"A: 2 − and 10 + `VERSION:2.0`"#,
            r#"The June series"#,
            Stated
        );
}

examples! {
    table_of_rows:
        todo_with_due(
            r#"A: 4 = `BEGIN:VTODO` and 8 = `DUE;TZID=America/New_York:20240603T130000` and 10 = `END:VTODO`"#,
            r#"The June series"#,
            Stated
        );
        journal(
            r#"A: 4 = `BEGIN:VJOURNAL` and 8 − and 10 = `END:VJOURNAL`"#,
            r#"June 3 to 7 at 16:00Z with zero length"#,
            Items(POINTS)
        );
        journal_with_an_end(
            r#"A: 4 = `BEGIN:VJOURNAL` and 10 = `END:VJOURNAL`"#,
            r#"Row `Invalid(Property)`, line 8"#,
            Stated
        );
        todo_and_event_of_one_uid(
            r#"B: 4 = `BEGIN:VTODO` and 8 = `DUE;TZID=America/New_York:20240603T130000` and 10 = `END:VTODO`"#,
            r#"Two rows. The June series, line 4, and one item on June 4 from 19:00Z to 20:30Z, line 11"#,
            Rows(&[(4, Ok(JUNE)), (11, Ok(ALONE))])
        );
        uid_is_case_sensitive(
            r#"B: 5 = `UID:A@example.com`"#,
            r#"The same two rows"#,
            Rows(&[(4, Ok(JUNE)), (11, Ok(ALONE))])
        );
        two_uids_and_a_cancelled_key(
            r#"B: 12 = `UID:b` and 16 + `BEGIN:VEVENT`, `UID:a@example.com`, `RECURRENCE-ID:20240605T160000Z`, `STATUS:cancelled`, `END:VEVENT`"#,
            r#"Two rows. June 3, 4, 6 and 7 from 16:00Z to 17:00Z, line 4, and one item on June 4 from 19:00Z to 20:30Z, line 11"#,
            Rows(&[(4, Ok(&["0603 1600-1700", "0604 1600-1700", "0606 1600-1700", "0607 1600-1700"])), (11, Ok(ALONE))])
        );
        override_alone(
            r#"B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 −"#,
            r#"One item on June 4 from 19:00Z to 20:30Z, line 4"#,
            Rows(&[(4, Ok(ALONE))])
        );
        undated_event_with_method(
            r#"A: 3 + `METHOD:REPLY` and 7 − and 8 − and 9 −"#,
            r#"One row without occurrences"#,
            Stated
        );
        cancelled_undated_event(
            r#"A: 3 + `METHOD:CANCEL` and 7 − and 8 − and 9 = `STATUS:CANCELLED`"#,
            r#"One row without occurrences"#,
            Stated
        );
        undated_master_with_an_override(
            r#"B: 3 + `METHOD:REQUEST` and 7 − and 8 − and 9 −"#,
            r#"One item on June 4 from 19:00Z to 20:30Z"#,
            Items(ALONE)
        );
        cancelled_undated_master_with_an_override(
            r#"B: 3 + `METHOD:CANCEL` and 7 − and 8 − and 9 = `STATUS:CANCELLED`"#,
            r#"One row without occurrences"#,
            Stated
        );
        event_without_dtstart(
            r#"A: 7 −"#,
            r#"Row `Invalid(MissingStart)`, line 4"#,
            Stated
        );
        event_with_no_time_property(
            r#"A: 7 − and 8 − and 9 −"#,
            r#"Row `Invalid(MissingStart)`, line 4"#,
            Stated
        );
        todo_with_a_rule_and_no_start(
            r#"A: 4 = `BEGIN:VTODO` and 7 − and 8 − and 10 = `END:VTODO`"#,
            r#"Row `Invalid(MissingStart)`, line 4"#,
            Stated
        );
        higher_sequence_counts(
            r#"B: 13 + `SEQUENCE:+1` and 16 + `BEGIN:VEVENT`, `UID:a@example.com`, `RECURRENCE-ID:20240604T160000Z`, `STATUS:CANCELLED`, `END:VEVENT`"#,
            r#"The moved series, since the cancelled override has the sequence 0"#,
            Stated
        );
}

examples! {
    zones:
        unknown_zone(
            r#"A: 7 = `DTSTART;TZID=Nowhere/Town:20240603T120000` and 8 −"#,
            r#"Row `MissingZone`, line 4"#,
            Stated
        );
        unknown_zone_fails_one_row(
            r#"A: 7 = `DTSTART;TZID=Nowhere/Town:20240603T120000` and 8 − and 10 + `BEGIN:VEVENT`, `UID:b`, `DTSTART:20240603T160000Z`, `END:VEVENT`"#,
            r#"Two rows. `MissingZone`, line 4, and one item, June 3 at 16:00Z with zero length"#,
            Rows(&[(4, Err("MissingZone at 4")), (10, Ok(&["0603 1600-1600"]))])
        );
        floating_without_a_projection(
            r#"A: 7 = `DTSTART:20240603T120000` and 8 = `DURATION:PT1H`"#,
            r#"Row `MissingZone`, line 4"#,
            Stated
        );
        utc_event(
            r#"A: 7 = `DTSTART:20240603T160000Z` and 8 = `DTEND:20240603T170000Z`"#,
            r#"The June series"#,
            Stated
        );
        tzid_on_a_utc_value(
            r#"A: 7 = `DTSTART;TZID=America/New_York:20240603T160000Z` and 8 −"#,
            r#"Row `Invalid(DateParameters)`, line 4"#,
            Stated
        );
        end_in_another_zone(
            r#"A: 8 = `DTEND;TZID=Europe/London:20240603T180000`"#,
            r#"Row `Unsupported(MixedTimeBases)`, line 4"#,
            Stated
        );
        zone_from_the_dtstart_of_an_override(
            r#"B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID:20240604T160000Z`"#,
            r#"One item on June 4 from 19:00Z to 20:30Z, by step 3"#,
            Items(ALONE)
        );
}

examples! {
    faults:
        empty_tzid_of_a_key(
            r#"B: 13 = `RECURRENCE-ID;TZID=:20240604T120000`"#,
            r#"Row `Invalid(EmptyParameter)`, line 13"#,
            Stated
        );
        master_before_overrides(
            r#"B: 7 = `DTSTART;TZID=America/New_York:2024` and 13 = `RECURRENCE-ID;TZID=:20240604T120000`"#,
            r#"Row `Invalid(DateTimeSyntax)`, line 4. The master comes before the overrides"#,
            Stated
        );
        lines_before_the_master(
            r#"B: 7 = `DTSTART;TZID=America/New_York:2024` and 15 + `Room 4`"#,
            r#"Row `Invalid(ContentLine)`, line 16"#,
            Stated
        );
        end_equal_to_the_start(
            r#"A: 8 = `DTEND;TZID=America/New_York:20240603T120000`"#,
            r#"Row `Invalid`, line 4"#,
            Stated
        );
        zero_duration(
            r#"A: 8 = `DURATION:PT0S`"#,
            r#"Row `Invalid`, line 4"#,
            Stated
        );
        empty_uid(
            r#"A: 5 = `UID:`"#,
            r#"Row `Invalid(IcalUid)`, line 5"#,
            Stated
        );
        second_uid(
            r#"A: 5 + `UID:b`"#,
            r#"Row `Invalid(IcalRepeated)`, line 6"#,
            Stated
        );
        second_recurrence_id(
            r#"B: 13 + `RECURRENCE-ID:20240604T160000Z`"#,
            r#"Row `Invalid(IcalRepeated)`, line 14"#,
            Stated
        );
        second_dtstart_in_another_basis(
            r#"A: 9 + `DTSTART:20240603T160000Z`"#,
            r#"Row `Unsupported(MixedTimeBases)`, line 4"#,
            Stated
        );
        second_rule(
            r#"A: 9 + `RRULE:FREQ=WEEKLY`"#,
            r#"Row `Unsupported(MultipleRules)`, line 4"#,
            Stated
        );
        until_of_another_type(
            r#"A: 9 = `RRULE:FREQ=DAILY;UNTIL=20240607`"#,
            r#"Row `Invalid(UntilType)`, line 4"#,
            Stated
        );
        unsynchronized_rule(
            r#"A: 9 = `RRULE:FREQ=WEEKLY;BYDAY=TU;COUNT=5`"#,
            r#"Row `Unsynchronized`, line 4"#,
            Stated
        );
        period(
            r#"A: 9 + `RDATE;VALUE=PERIOD:20240610T160000Z/PT2H`"#,
            r#"June 3 to 7 from 16:00Z to 17:00Z, and June 10 from 16:00Z to 18:00Z"#,
            Items(&["0603 1600-1700", "0604 1600-1700", "0605 1600-1700", "0606 1600-1700", "0607 1600-1700", "0610 1600-1800"])
        );
        period_in_an_exdate(
            r#"A: 9 + `EXDATE;VALUE=PERIOD:20240604T160000Z/PT2H`"#,
            r#"Row `Unsupported(ValueType)`, line 10"#,
            Stated
        );
        utc_exdate_on_a_zoned_start(
            r#"A: 9 + `EXDATE:20240604T160000Z`"#,
            r#"June 3, 5, 6 and 7 from 16:00Z to 17:00Z"#,
            Items(WITHOUT_4)
        );
        dtstamp_without_z(
            r#"B: 13 + `DTSTAMP:20240601T000000`"#,
            r#"Row `Unsupported(ExpectedUtc)`, line 14"#,
            Stated
        );
        malformed_dtstamp_without_z(
            r#"B: 13 + `DTSTAMP:2024`"#,
            r#"Row `Unsupported(ExpectedUtc)`, line 14"#,
            Stated
        );
        malformed_dtstamp_with_z(
            r#"B: 13 + `DTSTAMP:2024Z`"#,
            r#"Row `Invalid(DateTimeSyntax)`, line 14"#,
            Stated
        );
        dtstamp_with_a_leap_second(
            r#"B: 13 + `DTSTAMP:20240630T235960Z`"#,
            r#"Row `Unsupported(LeapSecond)`, line 14"#,
            Stated
        );
        dtstamp_on_no_day(
            r#"B: 13 + `DTSTAMP:20240230T000000Z`"#,
            r#"Row `Invalid(DateOrTime)`, line 14"#,
            Stated
        );
        dtstamp_in_lower_case(
            r#"B: 13 + `DTSTAMP:20240601t000000z`"#,
            r#"The moved series"#,
            Stated
        );
        negative_sequence(
            r#"B: 13 + `SEQUENCE:-1`"#,
            r#"Row `Invalid(IcalSequence)`, line 14"#,
            Stated
        );
        minus_zero_sequence(
            r#"B: 13 + `SEQUENCE:-0`"#,
            r#"The moved series"#,
            Stated
        );
        largest_sequence(
            r#"B: 13 + `SEQUENCE:2147483647`"#,
            r#"The moved series"#,
            Stated
        );
        sequence_too_large(
            r#"B: 13 + `SEQUENCE:2147483648`"#,
            r#"Row `Invalid(IcalSequence)`, line 14"#,
            Stated
        );
        malformed_key(
            r#"B: 13 = `RECURRENCE-ID;TZID=America/New_York:2024`"#,
            r#"Row `Invalid(DateTimeSyntax)`, line 13"#,
            Stated
        );
        key_with_a_list(
            r#"B: 13 = `RECURRENCE-ID:20240604T160000Z,20240605T160000Z`"#,
            r#"Row `Invalid(DateTimeSyntax)`, line 13"#,
            Stated
        );
        rule_in_an_override_before_its_key(
            r#"B: 13 = `RECURRENCE-ID;TZID=America/New_York:2024` and 15 + `RRULE:FREQ=DAILY`"#,
            r#"Row `Unsupported(Property)`, line 11"#,
            Stated
        );
        second_key_before_sequence(
            r#"B: 13 + `RECURRENCE-ID:20240604T160000Z`, `SEQUENCE:one`"#,
            r#"Row `Invalid(IcalRepeated)`, line 14"#,
            Stated
        );
        range_this_and_prior(
            r#"B: 13 = `RECURRENCE-ID;RANGE=THISANDPRIOR;TZID=America/New_York:20240604T120000`"#,
            r#"Row `Unsupported(Parameter)`, line 11"#,
            Stated
        );
        range_of_an_unknown_value(
            r#"B: 13 = `RECURRENCE-ID;RANGE=ALL;TZID=America/New_York:20240604T120000`"#,
            r#"Row `Invalid(Parameter)`, line 11"#,
            Stated
        );
        date_key_on_a_zoned_master(
            r#"B: 13 = `RECURRENCE-ID;VALUE=DATE:20240604`"#,
            r#"Row `Unsupported(MixedTimeBases)`, line 11"#,
            Stated
        );
        rule_in_an_override(
            r#"B: 15 + `RRULE:FREQ=DAILY`"#,
            r#"Row `Unsupported(Property)`, line 11"#,
            Stated
        );
        control_character_in_the_rule_of_an_override(
            r#"B: 15 + `RRULE:FREQ=DAILY<01>`"#,
            r#"Row `Unsupported(Property)`, line 11"#,
            Stated
        );
        bad_parameters_in_the_rdate_of_an_override(
            r#"B: 15 + `RDATE;VALUE=TIME;X-A:1`"#,
            r#"Row `Unsupported(Property)`, line 11"#,
            Stated
        );
        key_parameters_before_range(
            r#"B: 13 = `RECURRENCE-ID;RANGE=ALL;VALUE=TIME:120000`"#,
            r#"Row `Unsupported(ValueType)`, line 13. The parameters are read before RANGE is judged"#,
            Stated
        );
        tzid_on_a_utc_key(
            r#"B: 13 = `RECURRENCE-ID;TZID=America/New_York:20240604T160000Z`"#,
            r#"Row `Invalid(DateParameters)`, line 13"#,
            Stated
        );
        utc_dtend_without_dtstart(
            r#"B: 14 − and 15 = `DTEND:20240604T180000Z`"#,
            r#"June 3 to 7 from 16:00Z to 17:00Z, but June 4 to 18:00Z"#,
            Items(&["0603 1600-1700", "0604 1600-1800", "0605 1600-1700", "0606 1600-1700", "0607 1600-1700"])
        );
        zoned_key_after_a_floating_one(
            r#"B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID:20240604T120000` and 14 − and 15 − and 16 + `BEGIN:VEVENT`, `UID:a@example.com`, `RECURRENCE-ID;TZID=Nowhere/Town:20240605T120000`, `END:VEVENT`, projected to New York"#,
            r#"Row `Unsupported(MixedTimeBases)`, line 8, and not `MissingZone`"#,
            Stated
        );
        date_key_with_a_z(
            r#"B: 13 = `RECURRENCE-ID;VALUE=DATE:20240604Z`"#,
            r#"Row `Invalid(DateParameters)`, line 13"#,
            Stated
        );
        leap_second_in_an_override(
            r#"B: 14 = `DTSTART;TZID=America/New_York:20240604T150060`"#,
            r#"Row `Unsupported(LeapSecond)`, line 14"#,
            Stated
        );
        exrule_in_a_cancelled_override(
            r#"B: 15 + `EXRULE:FREQ=DAILY`, `STATUS:CANCELLED`"#,
            r#"Row `Unsupported(Property)`, line 11"#,
            Stated
        );
        malformed_dtstart_of_an_override(
            r#"B: 14 = `DTSTART;TZID=America/New_York:2024`"#,
            r#"Row `Invalid(DateTimeSyntax)`, line 14"#,
            Stated
        );
        malformed_dtstart_of_a_cancelled_override(
            r#"B: 14 = `DTSTART;TZID=America/New_York:2024` and 15 + `STATUS:CANCELLED`"#,
            r#"June 3, 5, 6 and 7 from 16:00Z to 17:00Z"#,
            Items(WITHOUT_4)
        );
        control_character_in_a_cancelled_override(
            r#"B: 14 = `DTSTART:2024<01>` and 15 + `STATUS:CANCELLED`"#,
            r#"June 3, 5, 6 and 7 from 16:00Z to 17:00Z"#,
            Items(WITHOUT_4)
        );
        dtstart_before_dtend(
            r#"B: 14 = `DTSTART;TZID=Europe/Berlin:20240604T210000` and 15 = `DTEND:2024`"#,
            r#"Row `Unsupported(MixedTimeBases)`, line 11. DTSTART comes before DTEND"#,
            Stated
        );
        first_override_before_the_second(
            r#"B: 14 = `DTSTART;TZID=Europe/Berlin:20240604T210000` and 16 + `BEGIN:VEVENT`, `UID:a@example.com`, `RECURRENCE-ID:20240605T160000Z`, `DTSTART:2024`, `END:VEVENT`"#,
            r#"Row `Unsupported(MixedTimeBases)`, line 11. The first override comes before the second"#,
            Stated
        );
        dtstart_first_whatever_the_order(
            r#"B: 14 = `DTEND:2024` and 15 = `DTSTART;TZID=America/New_York:2024`"#,
            r#"Row `Invalid(DateTimeSyntax)`, line 15. DTSTART comes first, whatever the order of the lines"#,
            Stated
        );
        second_dtend_of_an_override(
            r#"B: 15 + `DTEND;TZID=America/New_York:20240604T170000`"#,
            r#"Row `Invalid(IcalRepeated)`, line 16"#,
            Stated
        );
        end_before_the_start_of_an_override(
            r#"B: 15 = `DTEND;TZID=America/New_York:20240604T140000`"#,
            r#"Row `Invalid`, line 11"#,
            Stated
        );
        due_in_an_override_of_an_event(
            r#"B: 15 = `DUE;TZID=America/New_York:20240604T163000`"#,
            r#"Row `Invalid(Property)`, line 15"#,
            Stated
        );
        unknown_zone_of_a_key(
            r#"B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID;TZID=Nowhere/Town:20240604T120000`"#,
            r#"Row `MissingZone`, line 4"#,
            Stated
        );
        rdate_before_an_unknown_zone(
            r#"B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID;TZID=Nowhere/Town:20240604T120000` and 15 + `RDATE:20240604T160000Z`"#,
            r#"Row `Unsupported(Property)`, line 4. The zone is needed later"#,
            Stated
        );
        fault_in_one_row_of_two(
            r#"B: 9 + `Room 4` and 10 + `BEGIN:VEVENT`, `UID:b`, `DTSTART:20240603T160000Z`, `END:VEVENT`"#,
            r#"Two rows. `Invalid(ContentLine)`, line 10, and one item, June 3 at 16:00Z with zero length"#,
            Rows(&[(4, Err("Invalid(ContentLine) at 10")), (12, Ok(&["0603 1600-1600"]))])
        );
        second_dtstart(
            r#"A: 9 + `DTSTART;TZID=America/New_York:20240604T120000`"#,
            r#"Row `Invalid(DuplicateStart)`, line 4. The basis is compared first"#,
            Stated
        );
        unknown_part_of_a_rule(
            r#"A: 9 = `RRULE:FREQ=DAILY;X-A=1`"#,
            r#"Row `Unsupported(RulePart)`, line 4, by [the faults of a rule](rfc5545.md#the-faults-of-a-rule)"#,
            Stated
        );
        tzid_on_a_dtstamp(
            r#"B: 13 + `DTSTAMP;TZID=America/New_York:20240601T000000Z`"#,
            r#"The moved series"#,
            Stated
        );
        control_character_in_a_second_key(
            r#"B: 13 + `RECURRENCE-ID:2024<01>`"#,
            r#"Row `Invalid(ContentLine)`, line 14"#,
            Stated
        );
        bad_parameter_in_a_second_key(
            r#"B: 13 + `RECURRENCE-ID;TZID=:2024`"#,
            r#"Row `Invalid(IcalRepeated)`, line 14"#,
            Stated
        );
        utc_start_and_zoned_end_without_a_master(
            r#"B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID:20240604T160000Z` and 14 = `DTSTART:20240604T190000Z`"#,
            r#"Row `Unsupported(MixedTimeBases)`, line 4"#,
            Stated
        );
        utc_start_and_end_in_an_unknown_zone_without_a_master(
            r#"B: 4 − and 5 − and 6 − and 7 − and 8 − and 9 − and 10 − and 13 = `RECURRENCE-ID:20240604T160000Z` and 14 = `DTSTART:20240604T190000Z` and 15 = `DTEND;TZID=Nowhere/Town:20240604T163000`"#,
            r#"Row `Unsupported(MixedTimeBases)`, line 4, and not `MissingZone`"#,
            Stated
        );
        start_of_a_period_before_its_end(
            r#"A: 9 + `RDATE;VALUE=PERIOD:20240604T160060Z/PT0S`"#,
            r#"Row `Unsupported(LeapSecond)`, line 4. The start of a period is read before its end"#,
            Stated
        );
        period_without_a_slash(
            r#"A: 9 + `RDATE;VALUE=PERIOD:20240604T160060Z`"#,
            r#"Row `Invalid`, line 4. Without a `/` it is no period, whatever its second"#,
            Stated
        );
}

macro_rules! by_hand {
    ($($name:ident: $(($input:expr, $outcome:expr))*;)*) => {
        mod by_hand {
            pub const TEXTS: &[(&str, &str)] = &[$($(($input, $outcome),)*)*];

            $(#[test]
            fn $name() {
                super::$name();
            })*
        }
    };
}

// The examples that have no change of the usual form, each with its test.
by_hand! {
    choice_03_line_feed_alone_ends_a_line:
        (r#"A with LF in the place of each CRLF"#, r#"The June series"#);
    choice_04_last_line_needs_no_end:
        (r#"A without the last CRLF"#, r#"The June series"#);
    choice_06_empty_line_is_skipped:
        (r#"A: 9 + one empty line"#, r#"The June series"#);
    choice_35_tzid_without_a_definition:
        (r#"A"#, r#"The June series"#);
    property_limit_of_a_component:
        (r#"A: 9 + 4,092 lines `COMMENT:x`"#, r#"Row `InputLimit`, line 4,101"#)
        (r#"A: 9 + *n* lines `COMMENT:x`"#, r#"4,091: the June series | 4,092: Row `InputLimit`, line 4,101"#);
    fragment_limit_in_dates:
        (r#"[Below](#limits)"#, r#""#)
        (r#"A: 7 = `DTSTART;VALUE=DATE:20240603` and 8 − and 9 = `EXDATE;VALUE=DATE:` with *n* times `20240604`, separated by commas, in one line, projected to New York"#, r#"7,276: June 3 04:00Z to June 4 04:00Z | 7,277: Row `InputLimit`, line 4"#);
    empty_stream:
        (r#"Nothing, or empty lines only"#, r#"Stream `Invalid(IcalStructure)`, line 1"#);
    floating_with_a_projection:
        (r#"The same, projected to New York"#, r#"The June series"#);
    size_limit:
        (r#"A, with LF appended until the stream has *n* octets"#, r#"16,777,216: the June series | 16,777,217: Stream `InputLimit`, line 1"#);
    depth_limit:
        (r#"A: 9 + *n* lines `BEGIN:X-N` and then *n* lines `END:X-N`"#, r#"6: the June series | 7: Stream `InputLimit`, line 16"#);
    row_limit:
        (r#"A: lines 4 to 10 replaced by *n* times `BEGIN:VTODO`, `UID:`*k*, `END:VTODO` for *k* from 1"#, r#"65,536: as many rows without occurrences | 65,537: Stream `InputLimit`, line 196,612"#);
    property_limit_of_an_object:
        (r#"A: 3 + *n* lines `X-A:1`"#, r#"4,094: the June series | 4,095: Stream `InputLimit`, line 4,098"#);
    parameter_limit:
        (r#"A: 7 = `DTSTART`, *n* times `;X-A=1`, `;TZID=America/New_York:20240603T120000` in one line"#, r#"63: the June series | 64: Row `InputLimit`, line 7"#);
    override_limit:
        (r#"B: lines 11 to 16 replaced by *n* times `BEGIN:VEVENT`, `UID:a@example.com`, `RECURRENCE-ID:20240604T160000Z`, `STATUS:CANCELLED`, `END:VEVENT`"#, r#"65,536: June 3, 5, 6 and 7 from 16:00Z to 17:00Z | 65,537: Row `InputLimit`, line 327,691"#);
    fragment_limit_in_a_rule:
        (r#"A: 7 = `DTSTART:20240603T160000Z` and 8 − and 9 = `RRULE:FREQ=DAILY;COUNT=`, *n* times `0`, `5` in one line"#, r#"65,486: June 3 to 7 at 16:00Z with zero length | 65,487: Row `InputLimit`, line 4"#);
}

/// The tables of examples of the document: the input and the cells after it.
fn stated() -> Vec<(String, String)> {
    let mut out = Vec::new();
    // The number of cells before the input, and of those that state an outcome.
    let mut table = None;
    for line in PROFILE.lines() {
        let Some(inner) = line.strip_prefix("| ") else {
            if !line.starts_with("|---") {
                table = None;
            }
            continue;
        };
        let cells: Vec<&str> = inner
            .split(" | ")
            .map(|cell| cell.trim_matches([' ', '|']))
            .collect();
        match (&cells[..], table) {
            (["Input", rest @ ..], _) => table = Some((0, rest.len())),
            (["#", "File and change", ..], _) => table = Some((1, 1)),
            (cells, Some((skip, outcomes))) => {
                let outcome = cells[skip + 1..].iter().take(outcomes).copied();
                let outcome = outcome.collect::<Vec<_>>().join(" | ");
                out.push((cells[skip].to_string(), outcome));
            }
            _ => {}
        }
    }
    out
}

/// The input of each example of the document that waits for a model, with the
/// package that lists the example above and removes the entry.
const WAITING: &[(&str, &str)] = &[
    (
        r#"C: 5 = `TZID:America/New_York` and 10 = `TZOFFSETTO:-0300` and 21 = `DTSTART;TZID=America/New_York:20240309T120000`"#,
        "Z2",
    ),
    (
        r#"C, with a resolver that answers `Depot` with `OutOfRange`"#,
        "Z2",
    ),
    (
        r#"C: 9 = `TZOFFSETFROM:0500` and 21 = `DTSTART;TZID=America/New_York:20240309T120000`"#,
        "Z2",
    ),
    (r#"C: 9 = `TZOFFSETFROM:0500`"#, "Z2"),
    (r#"C: 5 + `TZID:Annex`"#, "Z2"),
    (
        r#"C: 5 = `TZID:Depot\, North` and 21 = `DTSTART;TZID="Depot, North":20240309T120000`"#,
        "Z2",
    ),
    (
        r#"C: 18 + `BEGIN:VTIMEZONE`, `TZID:Depot`, `BEGIN:STANDARD`, `DTSTART:19700101T000000`, `TZOFFSETFROM:+0900`, `TZOFFSETTO:+0900`, `END:STANDARD`, `END:VTIMEZONE`"#,
        "Z2",
    ),
    (r#"C: 21 = `DTSTART;TZID=Depot:20230102T120000`"#, "Z2"),
    (
        r#"C: 7 = `DTSTART:16010101T020000` and 13 = `DTSTART:16010101T020000`"#,
        "Z2",
    ),
    (r#"C: 15 = `TZOFFSETFROM:-0500`"#, "Z2"),
    (
        r#"C: 17 + `BEGIN:STANDARD`, `DTSTART:20231105T020000`, `TZOFFSETFROM:-0400`, `TZOFFSETTO:-0600`, `END:STANDARD`"#,
        "Z2",
    ),
    (
        r#"C: 17 + `BEGIN:STANDARD`, `DTSTART:20231106T000000`, `TZOFFSETFROM:-0500`, `TZOFFSETTO:-0500`, `END:STANDARD`"#,
        "Z2",
    ),
    (
        r#"C: 17 + `BEGIN:STANDARD`, `DTSTART:20231106T000000`, `TZOFFSETFROM:-0500`, `TZOFFSETTO:-0600`, `END:STANDARD`"#,
        "Z2",
    ),
    (r#"C: 14 + `EXDATE:20241103T020000`"#, "Z2"),
    (
        r#"C: 6 = `BEGIN:STANDARD` and 10 + `TZNAME:Summer` and 11 = `END:STANDARD`"#,
        "Z2",
    ),
    (r#"C: 8 + `RRULE:FREQ=YEARLY;BYMONTH=9;BYDAY=1SU`"#, "Z2"),
    (
        r#"C: 8 = `RRULE:FREQ=HOURLY;BYMONTH=2;BYMONTHDAY=30`"#,
        "Z2",
    ),
    (
        r#"C: 7 = `DTSTART:00010101T000000` and 8 = `TZNAME:X` and 9 = `TZOFFSETFROM:+0100` and 10 = `TZOFFSETTO:+0100` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        "Z2",
    ),
    (
        r#"C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20230101T000000Z` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        "Z2",
    ),
    (r#"C: 10 + `TZNAME:EDT`"#, "Z2"),
    (
        r#"C: 21 = `DTSTART;TZID=Depot:20240310T030000` and 23 −"#,
        "Z2",
    ),
    (r#"C, unchanged"#, "Z2"),
    (r#"C, in the mode *resolver only*"#, "Z2"),
    (r#"C, in the mode *always*"#, "Z2"),
    (r#"C: 21 = `DTSTART;TZID=Annex:20240309T120000`"#, "Z2"),
    (r#"C: 21 = `DTSTART;TZID=depot:20240309T120000`"#, "Z2"),
    (r#"C: 21 = `DTSTART:20240309T120000`"#, "Z2"),
    (
        r#"C: 18 + `END:VCALENDAR`, `BEGIN:VCALENDAR`, `VERSION:2.0`"#,
        "Z2",
    ),
    (
        r#"C: 5 = `TZID:/example.org/Depot` and 21 = `DTSTART;TZID=/example.org/Depot:20240309T120000`"#,
        "Z2",
    ),
    (r#"C: 5 = `TZID;VALUE=TEXT;X-A=1:Depot`"#, "Z2"),
    (r#"C: 5 = `TZID;X-A:Depot`"#, "Z2"),
    (r#"C: 5 = `TZID:`"#, "Z2"),
    (r#"C: 5 −"#, "Z2"),
    (
        r#"C: 5 = `TZID:America/New_York` and 9 = `TZOFFSETFROM:x` and 21 = `DTSTART;TZID=America/New_York:20240309T120000`, in the mode *always*"#,
        "Z2",
    ),
    (
        r#"C: 6 = `begin:daylight` and 9 = `tzoffsetfrom;x-a=1;value=utc-offset:-050000`"#,
        "Z2",
    ),
    (r#"C: 10 + `BEGIN:X-A`, `Room 4`, `END:X-A`"#, "Z2"),
    (r#"C: 10 + `BEGIN:X-A`, `X-B:<E9>`, `END:X-A`"#, "Z2"),
    (r#"C: 5 + `DTSTART:x`"#, "Z2"),
    (r#"C: 5 + `X_A:1`"#, "Z2"),
    (r#"C: 8 + `Room 4`"#, "Z2"),
    (r#"C: 9 = `TZOFFSETFROM:-05<01>00`"#, "Z2"),
    (r#"C: 9 = `TZOFFSETFROM:-05`"#, "Z2"),
    (r#"C: 9 = `TZOFFSETFROM:-05:00`"#, "Z2"),
    (r#"C: 9 = `TZOFFSETFROM:-0000`"#, "Z2"),
    (r#"C: 9 = `TZOFFSETFROM:-2400`"#, "Z2"),
    (r#"C: 9 = `TZOFFSETFROM:-050060`"#, "Z2"),
    (r#"C: 9 = `TZOFFSETFROM;VALUE=TEXT:-0500`"#, "Z2"),
    (r#"C: 9 = `TZOFFSETFROM:x` and 10 = `TZOFFSETTO:y`"#, "Z2"),
    (r#"C: 10 + `TZOFFSETTO:-0400`"#, "Z2"),
    (r#"C: 9 −"#, "Z2"),
    (r#"C: 7 − and 9 −"#, "Z2"),
    (r#"C: 7 − and 8 = `RRULE:FREQ=FORTNIGHTLY`"#, "Z2"),
    (r#"C: 7 = `DTSTART;TZID=Depot:20230312T020000`"#, "Z2"),
    (r#"C: 7 = `DTSTART;TZID=:20230312T020000`"#, "Z2"),
    (r#"C: 7 = `DTSTART:20230312T070000Z`"#, "Z2"),
    (r#"C: 7 = `DTSTART:20230312`"#, "Z2"),
    (r#"C: 7 = `DTSTART;VALUE=DATE:20230312`"#, "Z2"),
    (r#"C: 7 = `DTSTART;TZID=Depot;VALUE=DATE:20230312`"#, "Z2"),
    (r#"C: 7 = `DTSTART:20230312T020060`"#, "Z2"),
    (r#"C: 7 = `DTSTART:00000312T020000`"#, "Z2"),
    (r#"C: 8 = `RDATE:20240310T020000,20240310T070000Z`"#, "Z2"),
    (r#"C: 8 = `RDATE:20240310T020000,`"#, "Z2"),
    (r#"C: 8 = `RDATE;VALUE=PERIOD:20240310T020000/PT1H`"#, "Z2"),
    (
        r#"C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20300310T020000`"#,
        "Z2",
    ),
    (
        r#"C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20300310`"#,
        "Z2",
    ),
    (r#"C: 8 + `EXRULE;X-A:<01>`"#, "Z2"),
    (
        r#"C: 6 − and 7 − and 8 − and 9 − and 10 − and 11 − and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        "Z2",
    ),
    (
        r#"C: 9 = `TZOFFSETFROM:x` and 23 = `RRULE:FREQ=FORTNIGHTLY`"#,
        "Z2",
    ),
    (
        r#"C: 9 = `TZOFFSETFROM:x` and 24 + `BEGIN:VEVENT`, `UID:b`, `DTSTART:20240603T160000Z`, `END:VEVENT`"#,
        "Z2",
    ),
    (r#"C: 18 + a copy of lines 4 to 18"#, "Z2"),
    (
        r#"C: 18 + a copy of the unchanged lines 4 to 18 and 8 = `RRULE:FREQ=YEARLY;BYDAY=2SU;BYMONTH=3`"#,
        "Z2",
    ),
    (
        r#"C: 18 + a copy of the unchanged lines 4 to 18 and 7 = `DTSTART:20230312t020000` and 8 = `rrule:wkst=mo;byday=+2su;bymonth=03;interval=1;freq=yearly` and 9 = `TZOFFSETFROM:-050000`"#,
        "Z2",
    ),
    (
        r#"C: 18 + a copy of the unchanged lines 4 to 18 and 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;BYHOUR=2`"#,
        "Z2",
    ),
    (
        r#"C: 18 + `BEGIN:VTIMEZONE`, `TZID:Depot`, `END:VTIMEZONE`"#,
        "Z2",
    ),
    (r#"C: 21 = `DTSTART;TZID=Depot:20240309T023000`"#, "Z2"),
    (
        r#"C: 21 = `DTSTART;TZID=Depot:20240309T023000`, with the policy LITERAL_CLOCK"#,
        "Z2",
    ),
    (r#"C: 21 = `DTSTART;TZID=Depot:20241102T013000`"#, "Z2"),
    (
        r#"C: 21 = `DTSTART;TZID=Depot:20241103T023000` and 23 −"#,
        "Z2",
    ),
    (
        r#"C: 15 = `TZOFFSETFROM:-0500` and 21 = `DTSTART;TZID=Depot:20241103T023000` and 23 −"#,
        "Z2",
    ),
    (r#"C: 8 − and 14 −"#, "Z2"),
    (
        r#"C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20240310T070000Z`"#,
        "Z2",
    ),
    (
        r#"C: 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;UNTIL=20240310T065959Z`"#,
        "Z2",
    ),
    (
        r#"C: 7 = `DTSTART:16010101T020000` and 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;COUNT=424`"#,
        "Z2",
    ),
    (
        r#"C: 7 = `DTSTART:16010101T020000` and 8 = `RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU;COUNT=423`"#,
        "Z2",
    ),
    (
        r#"C: 7 = `DTSTART:16010311T020000` and 8 = `RRULE:FREQ=YEARLY;BYDAY=SU;BYMONTH=3;BYSETPOS=2` and 13 = `DTSTART:16011104T020000` and 14 = `RRULE:FREQ=YEARLY;BYDAY=SU;BYMONTH=11;BYSETPOS=1`"#,
        "Z2",
    ),
    (
        r#"C: 8 = `RRULE:FREQ=YEARLY;BYHOUR=0,6,12,18;BYSETPOS=-1`"#,
        "Z2",
    ),
    (r#"C: 8 = `RDATE:20240310T020000,20250309T020000`"#, "Z2"),
    (
        r#"C: 7 = `DTSTART:20240310T020000` and 8 = `RDATE:20230312T020000`"#,
        "Z2",
    ),
    (r#"C: 16 = `TZOFFSETTO:-045602`"#, "Z2"),
    (
        r#"C: 17 + `BEGIN:DAYLIGHT`, `DTSTART:20240201T000000`, `TZOFFSETFROM:-0500`, `TZOFFSETTO:-0300`, `END:DAYLIGHT`"#,
        "Z2",
    ),
    (
        r#"C: 17 + `BEGIN:STANDARD`, `DTSTART:20231105T010000`, `TZOFFSETFROM:-0500`, `TZOFFSETTO:-0500`, `END:STANDARD`"#,
        "Z2",
    ),
    (
        r#"C: 17 + *n* times `BEGIN:STANDARD`, `DTSTART:20231105T020000`, `TZOFFSETFROM:-0400`, `TZOFFSETTO:-0500`, `END:STANDARD`"#,
        "Z2",
    ),
    (r#"C: 10 + *n* lines `COMMENT:x`"#, "Z2"),
    (
        r#"C: 7 = `DTSTART:19700101T000000` and 8 = `RRULE:FREQ=DAILY;BYMONTH=1;BYMONTHDAY=1;UNTIL=`*d*`T000000Z` and 9 = `TZOFFSETFROM:+0000` and 10 = `TZOFFSETTO:+0000` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        "Z2",
    ),
    (
        r#"C: 7 = `DTSTART:19700101T000000` and 8 = `RRULE:FREQ=DAILY;BYMONTH=1;BYMONTHDAY=1;BYHOUR=0,12;BYSETPOS=1;UNTIL=`*d*`T000000Z` and 9 = `TZOFFSETFROM:+0000` and 10 = `TZOFFSETTO:+0000` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        "Z2",
    ),
    (
        r#"C: 7 = `DTSTART:19700101T000000` and 8 = `RRULE:FREQ=DAILY;UNTIL=`*d*`T000000Z` and 9 = `TZOFFSETFROM:+0000` and 10 = `TZOFFSETTO:+0000` and 12 − and 13 − and 14 − and 15 − and 16 − and 17 −"#,
        "Z2",
    ),
];

#[test]
fn the_examples_are_those_of_the_profile() {
    let tables = [
        choices::TEXTS,
        content_lines::TEXTS,
        parameters::TEXTS,
        nesting::TEXTS,
        objects::TEXTS,
        table_of_rows::TEXTS,
        zones::TEXTS,
        faults::TEXTS,
    ];
    let texts = tables.into_iter().flatten().copied();
    let texts = texts.chain(by_hand::TEXTS.iter().copied());
    let mut listed: Vec<_> = texts.map(|(a, b)| (a.to_string(), b.to_string())).collect();
    let mut stated = stated();
    for (input, package) in WAITING {
        let found = stated.iter().filter(|example| example.0 == *input).count();
        let waits = !listed.iter().any(|example| example.0 == *input);
        assert!(
            !package.is_empty() && waits && found == 1,
            "{input:?} waits for nothing"
        );
        stated.retain(|example| example.0 != *input);
    }
    listed.sort();
    stated.sort();
    assert_eq!(listed.len(), 198);
    for (listed, stated) in listed.iter().zip(&stated) {
        assert_eq!(listed, stated);
    }
    assert_eq!(stated.len(), 198);
}

// ---------------------------------------------------------------- examples by hand

fn choice_03_line_feed_alone_ends_a_line() {
    let text = stream(&FILE_A);
    let text: Vec<u8> = text.into_iter().filter(|o| *o != b'\r').collect();
    assert_eq!(row(&text), items(JUNE));
}

fn choice_04_last_line_needs_no_end() {
    let text = stream(&FILE_A);
    assert_eq!(row(&text[..text.len() - 2]), items(JUNE));
}

fn choice_06_empty_line_is_skipped() {
    assert_eq!(row(&change("A: 9 + ``")), items(JUNE));
}

fn choice_35_tzid_without_a_definition() {
    assert_eq!(row(&stream(&FILE_A)), items(JUNE));
}

fn empty_stream() {
    for text in ["", "\r\n", "\n\n", "\r\n\r\n\n", "\u{feff}", "\u{feff}\n"] {
        let found = rows(text.as_bytes());
        assert_eq!(found, Err("Invalid(IcalStructure) at 1".into()), "{text:?}");
    }
}

fn floating_with_a_projection() {
    let text = change("A: 7 = `DTSTART:20240603T120000` and 8 = `DURATION:PT1H`");
    assert_eq!(row_in(&text, new_york().context()), items(JUNE));
}

fn repeated(line: &str, times: usize) -> String {
    vec![format!("`{line}`"); times].join(", ")
}

fn size_limit() {
    let mut text = stream(&FILE_A);
    text.resize(16_777_216, b'\n');
    assert_eq!(row(&text), items(JUNE));
    text.push(b'\n');
    assert_eq!(rows(&text), Err("InputLimit at 1".into()));
    // A byte order mark counts.
    let text = [b"\xef\xbb\xbf".as_slice(), &text[..16_777_214]].concat();
    assert_eq!(rows(&text), Err("InputLimit at 1".into()));
}

fn depth_limit() {
    let nested = |n: usize| {
        let (begin, end) = (repeated("BEGIN:X-N", n), repeated("END:X-N", n));
        change(&format!("A: 9 + {begin}, {end}"))
    };
    assert_eq!(row(&nested(6)), items(JUNE));
    assert_eq!(rows(&nested(7)), Err("InputLimit at 16".into()));
}

fn row_limit() {
    let todos = |n: usize| {
        let mut lines: Vec<String> = FILE_A[..3].iter().map(|l| l.to_string()).collect();
        for k in 1..=n {
            lines.extend(["BEGIN:VTODO".into(), format!("UID:{k}"), "END:VTODO".into()]);
        }
        lines.push("END:VCALENDAR".into());
        stream(&lines)
    };
    let found = read_stream(&todos(65_536)).unwrap();
    assert_eq!(found.len(), 65_536);
    let empty = |row: &Row| built(row, context(&bundled)) == items(&[]);
    assert!(found.iter().all(empty));
    assert_eq!(found[65_535].line, 4 + 3 * 65_535);
    let past = read_stream(&todos(65_537)).map(|_| ()).map_err(said);
    assert_eq!(past, Err("InputLimit at 196612".into()));
}

fn property_limit_of_a_component() {
    let comments = |n| change(&format!("A: 9 + {}", repeated("COMMENT:x", n)));
    assert_eq!(row(&comments(4_091)), items(JUNE));
    assert_eq!(row(&comments(4_092)), fault("InputLimit at 4101"));
}

fn property_limit_of_an_object() {
    let others = |n| change(&format!("A: 3 + {}", repeated("X-A:1", n)));
    assert_eq!(row(&others(4_094)), items(JUNE));
    assert_eq!(rows(&others(4_095)), Err("InputLimit at 4098".into()));
}

fn parameter_limit() {
    let start = |n: usize| {
        let more = ";X-A=1".repeat(n);
        let rest = ";TZID=America/New_York:20240603T120000";
        change(&format!("A: 7 = `DTSTART{more}{rest}`"))
    };
    assert_eq!(row(&start(63)), items(JUNE));
    assert_eq!(row(&start(64)), fault("InputLimit at 7"));
}

fn override_limit() {
    let overrides = |n: usize| {
        let mut lines = FILE_B[..10].to_vec();
        for _ in 0..n {
            lines.extend([
                "BEGIN:VEVENT",
                "UID:a@example.com",
                "RECURRENCE-ID:20240604T160000Z",
                "STATUS:CANCELLED",
                "END:VEVENT",
            ]);
        }
        lines.push("END:VCALENDAR");
        stream(&lines)
    };
    assert_eq!(row(&overrides(65_536)), items(WITHOUT_4));
    assert_eq!(row(&overrides(65_537)), fault("InputLimit at 327691"));
}

fn fragment_limit_in_a_rule() {
    let rule = |n: usize| {
        let zeros = "0".repeat(n);
        change(&format!(
            "A: 7 = `DTSTART:20240603T160000Z` and 8 − and 9 = `RRULE:FREQ=DAILY;COUNT={zeros}5`"
        ))
    };
    assert_eq!(row(&rule(65_486)), items(POINTS));
    assert_eq!(row(&rule(65_487)), fault("InputLimit at 4"));
}

fn fragment_limit_in_dates() {
    let dates = |n: usize| {
        let list = vec!["20240604"; n].join(",");
        let start = "DTSTART;VALUE=DATE:20240603";
        change(&format!(
            "A: 7 = `{start}` and 8 − and 9 = `EXDATE;VALUE=DATE:{list}`"
        ))
    };
    let run = |n| row_in(&dates(n), new_york().context());
    assert_eq!(run(7_276), items(&["0603 0400-0604 0400"]));
    assert_eq!(run(7_277), fault("InputLimit at 4"));
    // "or 3,853 excluded UTC times": 25 + 7 + 17 × 3,853 = 65,533 octets.
    let times = |n: usize| {
        let list = vec!["20240604T160000Z"; n].join(",");
        event(&["DTSTART:20240603T160000Z", &format!("EXDATE:{list}")])
    };
    assert_eq!(row(&times(3_853)), items(&["0603 1600-1600"]));
    assert_eq!(row(&times(3_854)), fault("InputLimit at 3"));
}

// ---------------------------------------------------------------- files of one's own

/// A zone, for both the TZIDs and the projection, and a policy.
struct Place {
    zone: Zone,
    policy: Policy,
}

fn place(name: &str, policy: Policy) -> Place {
    let zone = zone(name);
    Place { zone, policy }
}

fn new_york() -> Place {
    place("America/New_York", PRE_TRANSITION)
}

impl Place {
    fn context(&self) -> Context<'_> {
        Context {
            zones: &bundled,
            projection: Some(&self.zone),
            policy: self.policy,
        }
    }
}

const REJECT: Policy = Policy {
    gap: Gap::Reject,
    fold: Fold::Reject,
};
const SKIP: Policy = Policy {
    gap: Gap::Skip,
    fold: Fold::Skip,
};
const BOTH: Policy = Policy {
    gap: Gap::Forward,
    fold: Fold::Both,
};

/// `;NY` stands for the TZID of New York.
fn long(line: &str) -> String {
    line.replace(";NY", ";TZID=America/New_York")
}

/// An object with components, each a name with its lines. `UID:a` is added.
fn object(components: &[(&str, &[&str])]) -> Vec<u8> {
    let mut lines = vec!["BEGIN:VCALENDAR".to_string(), "VERSION:2.0".into()];
    for (name, body) in components {
        lines.extend([format!("BEGIN:{name}"), "UID:a".into()]);
        lines.extend(body.iter().map(|line| long(line)));
        lines.push(format!("END:{name}"));
    }
    lines.push("END:VCALENDAR".into());
    stream(&lines)
}

/// One VEVENT. It begins on line 3 and its first own line is line 5.
fn event(body: &[&str]) -> Vec<u8> {
    object(&[("VEVENT", body)])
}

/// A master of up to three lines and its overrides. The first override begins on
/// line 6 + the number of lines of the master.
fn series(master: &[&str], overrides: &[&[&str]]) -> Vec<u8> {
    let overrides = overrides.iter().map(|body| ("VEVENT", *body));
    let all: Vec<_> = [("VEVENT", master)].into_iter().chain(overrides).collect();
    object(&all)
}

const NOON: [&str; 3] = [
    "DTSTART;NY:20240603T120000",
    "DTEND;NY:20240603T130000",
    "RRULE:FREQ=DAILY;COUNT=5",
];

/// The June series on lines 3 to 8 with overrides from line 9.
fn june_with(overrides: &[&[&str]]) -> Built {
    row(&series(&NOON, overrides))
}

/// Overrides without a master. The first begins on line 3.
fn alone(overrides: &[&[&str]]) -> Vec<u8> {
    let all: Vec<_> = overrides.iter().map(|body| ("VEVENT", *body)).collect();
    object(&all)
}

// ---------------------------------------------------------------- content lines

#[test]
fn a_byte_order_mark_stands_only_at_the_start() {
    let second = change("A: 2 = `<EF><BB><BF>VERSION:2.0`");
    assert_eq!(rows(&second), Err("Invalid(ContentLine) at 2".into()));
    let two = change("A: 1 = `<EF><BB><BF><EF><BB><BF>BEGIN:VCALENDAR`");
    assert_eq!(rows(&two), Err("Invalid(IcalStructure) at 1".into()));
}

#[test]
fn a_fold_can_continue_an_empty_line() {
    // The content line begins on line 10, which is empty by itself.
    let text = change("A: 9 + ``, `<20>Room 4`");
    assert_eq!(row(&text), fault("Invalid(ContentLine) at 10"));
    // Three physical lines without an octet of content.
    let text = change("A: 9 + ``, `<20>`, `<09>`");
    assert_eq!(row(&text), items(JUNE));
}

#[test]
fn a_carriage_return_without_a_line_feed_belongs_to_its_line() {
    let text = stream(&FILE_A);
    let end = "Invalid(IcalStructure) at 11";
    assert_eq!(rows(&text[..text.len() - 1]), Err(end.into()));
    // Only the one directly in front of the LF is part of the line end.
    let text = change("A: 5 = `UID:a<0D>`");
    assert_eq!(row(&text), fault("Invalid(ContentLine) at 5"));
}

#[test]
fn control_characters_in_a_property_that_is_read() {
    for octet in (0..=0x20).chain([0x7e, 0x7f]) {
        // A CR in front of a letter, and an LF as the end of `UID:a` with a line `b`.
        let text = change(&format!("A: 5 = `UID:a<{octet:02X}>b`"));
        let want = match octet {
            0x09 | 0x20 | 0x7e => items(JUNE),
            0x0a => fault("Invalid(ContentLine) at 6"),
            _ => fault("Invalid(ContentLine) at 5"),
        };
        assert_eq!(row(&text), want, "{octet:02X}");
    }
    // In a parameter too, and U+0085 is no such character.
    let text = change("A: 5 = `UID;X-A=<01>:a`");
    assert_eq!(row(&text), fault("Invalid(ContentLine) at 5"));
    let text = change("A: 5 = `UID:a<C2><85>`");
    assert_eq!(row(&text), items(JUNE));
}

#[test]
fn unfolding_undoes_a_fold_at_every_octet() {
    let whole = change("B: 9 + `SUMMARY:Caf<C3><A9>`");
    for at in 1..whole.len() {
        // A fold between CR and LF would make another line end.
        let inside = whole[at - 1] != b'\n' && whole[at - 1] != b'\r';
        if inside && whole[at] != b'\r' {
            for fold in [b"\r\n ".as_slice(), b"\n\t"] {
                let folded = [&whole[..at], fold, &whole[at..]].concat();
                let same = unfold(&folded).into_iter().map(|line| line.octets);
                let same = same.eq(unfold(&whole).into_iter().map(|line| line.octets));
                assert!(same, "a fold at {at}");
            }
        }
    }
    // The faulty line keeps the number of its first physical line.
    let text = change("A: 9 + `SUM`, `<20>MARY:x`, `Ro`, `<20>om`, `X-A:1`");
    assert_eq!(row(&text), fault("Invalid(ContentLine) at 12"));
}

#[test]
fn a_caller_can_read_the_lines_of_a_component() {
    let numbers = |text: &[u8]| -> Vec<Option<Vec<usize>>> {
        let rows = read_stream(text).unwrap();
        let components = rows.iter().flat_map(|row| &row.components);
        let number = |lines: &Vec<Line>| lines.iter().map(|line| line.number).collect();
        components.map(|c| c.lines.as_ref().map(number)).collect()
    };
    assert_eq!(numbers(&stream(&FILE_A)), [Some((4..=10).collect())]);
    let empty = change("A: 9 + ``");
    assert_eq!(numbers(&empty), [Some(vec![4, 5, 6, 7, 8, 9, 11])]);
    // Unfolded and not decoded, with the skipped components and malformed lines.
    let text =
        change("A: 6 = `SUM`, `<20>MARY:a\\,b` and 8 − and 9 + `BEGIN:X-A`, `END`, `END:X-A`");
    let rows = read_stream(&text).unwrap();
    let lines = rows[0].components[0].lines.as_ref().unwrap();
    let lines: Vec<_> = lines
        .iter()
        .map(|l| (l.number, String::from_utf8(l.octets.clone()).unwrap()))
        .collect();
    let want = [
        (4, "BEGIN:VEVENT"),
        (5, "UID:a@example.com"),
        (6, "SUMMARY:a\\,b"),
        (8, "DTSTART;TZID=America/New_York:20240603T120000"),
        (9, "RRULE:FREQ=DAILY;COUNT=5"),
        (10, "BEGIN:X-A"),
        (11, "END"),
        (12, "END:X-A"),
        (13, "END:VEVENT"),
    ];
    assert_eq!(lines, want.map(|(n, text)| (n, text.to_string())));
    // Not UTF-8, directly or in a skipped component: none, and the others give theirs.
    let after = Some((12..=17).collect());
    for line in ["`SUMMARY:<E9>`", "`BEGIN:X-A`, `X<E9>`, `END:X-A`"] {
        let extra = line.split(", ").count();
        let text = change(&format!("B: 9 + {line}"));
        let last: Option<Vec<usize>> = after
            .as_ref()
            .map(|lines: &Vec<usize>| lines.iter().map(|n| n - 1 + extra).collect());
        assert_eq!(numbers(&text), [None, last], "{line}");
    }
}

// ---------------------------------------------------------------- parameters

#[test]
fn faults_of_parameters_in_their_order() {
    // Each is what stands between DTSTART and `20240603T120000`.
    for (parameters, want) in [
        // No name, or no `=`.
        (";=1:", "Invalid(Parameter)"),
        (";X_A=1:", "Invalid(Parameter)"),
        (";X-A", "Invalid(Parameter)"),
        (";;X-A=1:", "Invalid(Parameter)"),
        // Quotes.
        (";X-A=a\"b\":", "Invalid(ParameterQuotes)"),
        (";X-A=\"a\"\"b\":", "Invalid(ParameterQuotes)"),
        (";X-A=\"a\"", "Invalid(ContentLine)"),
        (";X-A=1,\"a:", "Invalid(ParameterQuotes)"),
        // The row of the quotes comes before those of the reading.
        (";TZID=A;TZID=\"B\"x:", "Invalid(ParameterQuotes)"),
        // The second one, then its values, then an empty value.
        (";TZID=A;TZID=B,C:", "Invalid(DuplicateParameter)"),
        (";TZID=A;tzid=:", "Invalid(DuplicateParameter)"),
        (";VALUE=DATE;VALUE=TIME:", "Invalid(DuplicateParameter)"),
        (";TZID=,:", "Invalid(Parameter)"),
        (";VALUE=DATE,TIME:", "Invalid(Parameter)"),
        (";VALUE=:", "Invalid(EmptyParameter)"),
        (";TZID=\"\":", "Invalid(EmptyParameter)"),
        // A TZID once decoded.
        (";TZID=^n:", "Invalid(Tzid)"),
        (";TZID=\"a^'\":", "Invalid(Tzid)"),
        // A type that is not allowed.
        (";VALUE=PERIOD:", "Unsupported(ValueType)"),
        (";VALUE=\"text\":", "Unsupported(ValueType)"),
        (";VALUE=^^:", "Unsupported(ValueType)"),
        // The first bad parameter counts, and a missing `:` comes last.
        (";VALUE=TIME;X-A:", "Unsupported(ValueType)"),
        (";X-A;VALUE=TIME:", "Invalid(Parameter)"),
        (";VALUE=TIME", "Unsupported(ValueType)"),
        (";X-A=1,2", "Invalid(ContentLine)"),
    ] {
        let value = if parameters.ends_with(':') {
            "20240603T120000"
        } else {
            ""
        };
        let line = format!("DTSTART{parameters}{value}");
        assert_eq!(row(&event(&[&line])), Err(format!("{want} at 5")), "{line}");
    }
}

#[test]
fn the_sixty_fifth_parameter_is_not_looked_at() {
    let many = ";X-A=1".repeat(64);
    let line = format!("DTSTART{many};X_A:20240603T160000Z");
    assert_eq!(row(&event(&[&line])), fault("InputLimit at 5"));
    // A fault before it comes first.
    let line = format!("DTSTART;X-A{many}:20240603T160000Z");
    assert_eq!(row(&event(&[&line])), fault("Invalid(Parameter) at 5"));
    // On a property that is skipped nothing is counted.
    let line = format!("SUMMARY{many}{many}:x");
    assert_eq!(
        row(&event(&["DTSTART:20240603T160000Z", &line])),
        items(&["0603 1600-1600"])
    );
}

#[test]
fn a_parameter_that_the_property_does_not_read_is_skipped() {
    for line in [
        "DTSTART;RANGE=;RANGE=a,b:20240603T160000Z",
        "DTSTART;X-A=1;X-A=2:20240603T160000Z",
        "DTSTART;LANGUAGE=:20240603T160000Z",
    ] {
        assert_eq!(row(&event(&[line])), items(&["0603 1600-1600"]), "{line}");
    }
    let start = "DTSTART:20240603T160000Z";
    let got = row(&event(&[start, "DURATION;TZID=;TZID=:PT1H"]));
    assert_eq!(got, items(&["0603 1600-1700"]));
}

#[test]
fn the_resolver_gets_the_decoded_name() {
    for (written, name) in [
        ("a^^b", "a^b"),
        ("^^n", "^n"),
        ("a^b", "a^b"),
        ("a^", "a^"),
        ("^^^^", "^^"),
        ("^N", "^N"),
        ("\"a:b;c,d\"", "a:b;c,d"),
        ("/America/New_York", "/America/New_York"),
        (" UTC", " UTC"),
        ("utc", "utc"),
    ] {
        let asked = RefCell::new(Vec::new());
        let ask = |name: &str| {
            asked.borrow_mut().push(name.to_string());
            Err(Fault::MissingZone)
        };
        let line = format!("DTSTART;TZID={written}:20240603T120000");
        let got = row_in(&event(&[&line]), context(&ask));
        assert_eq!(got, fault("MissingZone at 3"));
        assert_eq!(asked.into_inner(), [name]);
    }
}

/// "Parameters", as the grammar reads: one character after the other. The second
/// way to cut a line without VALUE, TZID and RANGE.
fn from_left(line: &str) -> Result<&str, &'static str> {
    let name = |text: &str| {
        let end = text.find(|c: char| !(c.is_ascii_alphanumeric() || c == '-'));
        end.unwrap_or(text.len())
    };
    let mut rest = &line[name(line)..];
    while let Some(parameter) = rest.strip_prefix(';') {
        let key = name(parameter);
        rest = parameter[key..]
            .strip_prefix('=')
            .filter(|_| key > 0)
            .ok_or("Parameter")?;
        loop {
            rest = match rest.strip_prefix('"') {
                Some(quoted) => quoted.split_once('"').ok_or("ParameterQuotes")?.1,
                None => &rest[rest.find(['"', ';', ':', ',']).unwrap_or(rest.len())..],
            };
            match rest.chars().next() {
                Some(',') => rest = &rest[1..],
                None | Some(';' | ':') => break,
                Some(_) => return Err("ParameterQuotes"),
            }
        }
    }
    rest.strip_prefix(':').ok_or("ContentLine")
}

#[test]
fn both_ways_to_cut_a_line_agree() {
    // Every text of up to six of these characters, after `UID;` or `UID:`.
    let alphabet = [';', '=', '"', ':', ',', 'a'];
    let mut texts = vec![String::new()];
    let mut from = 0;
    for _ in 0..6 {
        let to = texts.len();
        for i in from..to {
            let longer = alphabet.map(|c| format!("{}{c}", texts[i]));
            texts.extend(longer);
        }
        from = to;
    }
    assert_eq!(texts.len(), 55_987);
    for text in texts {
        for first in [';', ':'] {
            let line = format!("UID{first}{text}");
            let want = match from_left(&line) {
                Ok("") => Err("Invalid(IcalUid) at 4".into()),
                Ok(value) => Ok(value.to_string()),
                Err(reason) => Err(format!("Invalid({reason}) at 4")),
            };
            let file = format!(
                "BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VTODO\n{line}\nEND:VTODO\nEND:VCALENDAR"
            );
            let row = &read_stream(file.as_bytes()).unwrap()[0];
            let found = row.check().map_err(said).map(|()| row.uid.clone().unwrap());
            assert_eq!(found, want, "{line}");
        }
    }
}

// ---------------------------------------------------------------- nesting

#[test]
fn what_cannot_open_in_a_component_that_is_read() {
    for outer in ["VEVENT", "VTODO", "VJOURNAL"] {
        for inner in [
            "VEVENT",
            "VTODO",
            "VJOURNAL",
            "VFREEBUSY",
            "VTIMEZONE",
            "VCALENDAR",
        ] {
            let (begin, end) = (format!("BEGIN:{inner}"), format!("END:{inner}"));
            let text = object(&[(outer, &[&begin, &end])]);
            assert_eq!(
                rows(&text),
                Err("Invalid(IcalStructure) at 5".into()),
                "{begin}"
            );
        }
        for inner in ["VALARM", "X-A", "STANDARD", "7-", "vevent2"] {
            let (begin, end) = (format!("BEGIN:{inner}"), format!("END:{inner}"));
            assert!(
                rows(&object(&[(outer, &[&begin, &end])])).is_ok(),
                "{begin}"
            );
        }
    }
}

#[test]
fn the_name_of_a_component_is_letters_digits_and_hyphens() {
    for line in [
        "BEGIN:",
        "BEGIN:X_A",
        "BEGIN;:X-A",
        "BEGIN:X-A ",
        "END:",
        "END;X-A=1:VEVENT",
    ] {
        let text = change(&format!("A: 9 + `{line}`"));
        assert_eq!(
            rows(&text),
            Err("Invalid(IcalStructure) at 10".into()),
            "{line}"
        );
        // The same in a component that is skipped.
        let text = change(&format!("A: 9 + `BEGIN:VALARM`, `{line}`, `END:VALARM`"));
        assert_eq!(
            rows(&text),
            Err("Invalid(IcalStructure) at 11".into()),
            "{line}"
        );
    }
    // Without `;` or `:` it is no structure there.
    let text = change("A: 9 + `BEGIN:VALARM`, `BEGIN`, `END VALARM`, `END:VALARM`");
    assert_eq!(row(&text), items(JUNE));
}

#[test]
fn nesting_comes_before_depth() {
    let begin = repeated("BEGIN:X-N", 6);
    let text = change(&format!("A: 9 + {begin}, `BEGIN:VCALENDAR`"));
    assert_eq!(rows(&text), Err("Invalid(IcalStructure) at 16".into()));
    // Eight levels are counted from the outside, not one after the other.
    let beside = vec!["`BEGIN:X-N`, `END:X-N`"; 20].join(", ");
    assert_eq!(row(&change(&format!("A: 9 + {beside}"))), items(JUNE));
}

/// The nesting by recursion: the line of the first fault.
fn descend(lines: &[&str], at: &mut usize, outer: &[&str]) -> Result<(), String> {
    let here = format!("Invalid(IcalStructure) at {}", *at + 1);
    let begin = lines[*at].strip_prefix("BEGIN:").ok_or(here.clone())?;
    let parent = outer.last().copied();
    let held = parent == Some("VEVENT") && begin == "VEVENT";
    if (begin == "VCALENDAR") != outer.is_empty() || held && outer.len() == 2 {
        return Err(here);
    }
    let own = *at + 1;
    *at += 1;
    let inside = [outer, &[begin]].concat();
    while *at < lines.len() {
        match lines[*at].strip_prefix("END:") {
            Some(name) if name == begin => {
                *at += 1;
                return Ok(());
            }
            Some(_) => return Err(format!("Invalid(IcalStructure) at {}", *at + 1)),
            None if lines[*at].starts_with("VERSION") => *at += 1,
            None => descend(lines, at, &inside)?,
        }
    }
    Err(format!("Invalid(IcalStructure) at {own}"))
}

#[test]
fn both_ways_to_nest_agree() {
    let tokens: [&[&str]; 6] = [
        &["BEGIN:VCALENDAR", "VERSION:2.0"],
        &["END:VCALENDAR"],
        &["BEGIN:VEVENT"],
        &["END:VEVENT"],
        &["BEGIN:X-A"],
        &["END:X-A"],
    ];
    // Every sequence of one to six of them.
    let mut valid = 0;
    for length in 1..=6u32 {
        for mut code in 0..6usize.pow(length) {
            let mut lines = Vec::new();
            for _ in 0..length {
                lines.extend(tokens[code % 6]);
                code /= 6;
            }
            let mut at = 0;
            let mut want = Ok(());
            while want.is_ok() && at < lines.len() {
                want = descend(&lines, &mut at, &[]);
            }
            let found = read_stream(lines.join("\n").as_bytes());
            assert_eq!(found.map(|_| ()).map_err(said), want, "{lines:?}");
            valid += usize::from(want.is_ok());
        }
    }
    // One to three objects. Let a tree of n components be counted by n. One: 1. Two:
    // 2 objects, or 1 with a child of 2 names. Three: 3 objects; 2 objects of which
    // one has a child, 2 × 2; one object with two children, 2 × 2, or with a child of
    // a child, which is 4 less an event in an event.
    assert_eq!(valid, 1 + (1 + 2) + (1 + 4 + 4 + 3));
}

#[test]
fn faults_of_the_stream_come_in_the_order_of_their_places() {
    for (input, want) in [
        // No VERSION is found at the END line of its object, not at the end.
        ("A: 2 − and 11 + `X-A:1`", "Invalid(IcalVersion) at 1"),
        ("A: 2 − and 9 + `END:VALARM`", "Invalid(IcalStructure) at 9"),
        ("A: 2 − and 10 + `X_A:1`", "Invalid(ContentLine) at 10"),
        ("A: 2 − and 11 −", "Invalid(IcalStructure) at 1"),
        (
            "A: 2 = `VERSION:3.0` and 1 = `BEGIN:VCALENDAR`, `X_A:1`",
            "Invalid(ContentLine) at 2",
        ),
        // A fault of a row does not come before one of the stream, wherever it is.
        (
            "A: 5 = `UID:` and 10 + `CALSCALE:x`",
            "Unsupported(IcalScale) at 11",
        ),
        // Outside an object nothing but the BEGIN line is known.
        ("A: 11 + `<FF>`", "Invalid(IcalStructure) at 12"),
        (
            "A: 11 + `BEGIN;X-A=1:VCALENDAR`",
            "Invalid(IcalStructure) at 12",
        ),
        ("A: 11 + `BEGIN:VEVENT`", "Invalid(IcalStructure) at 12"),
    ] {
        assert_eq!(rows(&change(input)), Err(want.into()), "{input}");
    }
}

// ---------------------------------------------------------------- objects

#[test]
fn faults_of_one_calendar_property_in_their_order() {
    for (line, want) in [
        ("VERSION:2.0<01>", "Invalid(ContentLine) at 4"),
        ("VERSION;X-A:3.0", "Invalid(IcalRepeated) at 4"),
        ("CALSCALE;VALUE=TEXT;X-A:x", "Invalid(Parameter) at 4"),
        ("CALSCALE;VALUE=DATE:x", "Unsupported(ValueType) at 4"),
        ("CALSCALE: GREGORIAN", "Unsupported(IcalScale) at 4"),
        ("METHOD;X-A=\":x", "Invalid(ParameterQuotes) at 4"),
        ("METHOD:a<7F>", "Invalid(ContentLine) at 4"),
        ("X-A:<FF>", "Invalid(ContentLine) at 4"),
    ] {
        let text = change(&format!("A: 3 + `{line}`"));
        assert_eq!(rows(&text), Err(want.into()), "{line}");
    }
    for value in ["2", "2.00", " 2.0", "2.0 ", ""] {
        let text = change(&format!("A: 2 = `VERSION:{value}`"));
        assert_eq!(rows(&text), Err("Unsupported(IcalVersion) at 2".into()));
    }
}

#[test]
fn other_calendar_properties_are_skipped() {
    let names = [
        "PRODID",
        "NAME",
        "DESCRIPTION",
        "UID",
        "LAST-MODIFIED",
        "URL",
        "CATEGORIES",
        "REFRESH-INTERVAL",
        "SOURCE",
        "COLOR",
        "IMAGE",
        "X-WR-TIMEZONE",
        "X-WR-CALNAME",
        "DTSTART",
        "RRULE",
    ];
    for name in names {
        // Not even the parameters are looked at.
        let line = format!("`{name};\"<01>`");
        let text = change(&format!("A: 3 + {line}, {line}"));
        assert_eq!(row(&text), items(JUNE), "{name}");
    }
    // The UID of an object names no event.
    let text = change("A: 3 + `UID:x` and 5 −");
    assert_eq!(row(&text), fault("Invalid(IcalUid) at 5"));
}

#[test]
fn each_row_has_the_method_of_its_object() {
    let one = "BEGIN:VCALENDAR\nVERSION:2.0\nBEGIN:VEVENT\nUID:a\nEND:VEVENT\n";
    let text = format!("{one}METHOD;X-A=1:Re\\,q \nEND:VCALENDAR\n{one}END:VCALENDAR\n");
    let rows = read_stream(text.as_bytes()).unwrap();
    let methods: Vec<_> = rows.iter().map(|row| row.method.as_deref()).collect();
    assert_eq!(methods, [Some("Re\\,q "), None]);
    // The first event is undated, although METHOD stands after it.
    assert_eq!(built(&rows[0], context(&bundled)), items(&[]));
    assert_eq!(
        built(&rows[1], context(&bundled)),
        fault("Invalid(MissingStart) at 10")
    );
}

#[test]
fn method_add_with_two_components() {
    let start = ["DTSTART:20240603T160000Z"];
    let text = object(&[("VEVENT", &start), ("VEVENT", &start)]);
    let text = String::from_utf8(text).unwrap();
    let text = text.replace("VERSION:2.0", "VERSION:2.0\r\nMETHOD:ADD");
    assert_eq!(row(text.as_bytes()), fault("Invalid(IcalMaster) at 8"));
}

// ---------------------------------------------------------------- rows

#[test]
fn escapes_of_a_uid() {
    for (written, uid) in [
        ("a\\\\b", "a\\b"),
        ("a\\;b\\,c", "a;b,c"),
        ("a;b,c", "a;b,c"),
        ("a\\nb\\Nc", "a\nb\nc"),
        ("a\\\\n", "a\\n"),
        ("a\\xb", "a\\xb"),
        ("a\\", "a\\"),
        ("a\\:b", "a\\:b"),
        (" a ", " a "),
    ] {
        let text = change(&format!("A: 5 = `UID:{written}`"));
        assert_eq!(
            read_stream(&text).unwrap()[0].uid.as_deref(),
            Some(uid),
            "{written}"
        );
    }
}

#[test]
fn a_component_without_a_known_uid_is_a_row_of_its_own() {
    // Two events with one bad UID line each, and one that is good.
    let text = change(
        "A: 5 = `UID;X-A:a` and 10 + `BEGIN:VEVENT`, `UID;X-A:a`, `END:VEVENT`, \
         `BEGIN:VEVENT`, `UID:a`, `UID:a`, `END:VEVENT`, `BEGIN:VEVENT`, `UID`, `UID:a`, \
         `DTSTART:20240603T160000Z`, `END:VEVENT`",
    );
    let want = [
        (4, fault("Invalid(Parameter) at 5")),
        (11, fault("Invalid(Parameter) at 12")),
        (14, fault("Invalid(IcalRepeated) at 16")),
        (18, fault("Invalid(ContentLine) at 19")),
    ];
    assert_eq!(rows(&text), Ok(want.to_vec()));
    assert!(read_stream(&text)
        .unwrap()
        .iter()
        .all(|row| row.uid.is_none()));
}

#[test]
fn a_faulty_recurrence_id_makes_an_override() {
    // Otherwise the fault would be that of a second master.
    let text = change("B: 13 = `RECURRENCE-ID;X-A:x`");
    assert_eq!(row(&text), fault("Invalid(Parameter) at 13"));
    let text = change("B: 13 = `RECURRENCE-ID_`");
    assert_eq!(row(&text), fault("Invalid(ContentLine) at 13"));
}

#[test]
fn rows_are_in_the_order_of_their_first_components() {
    let text = object(&[
        ("VJOURNAL", &["RECURRENCE-ID:20240604T160000Z"]),
        ("VEVENT", &["DTSTART:20240603T160000Z"]),
        ("VTODO", &["DUE:x"]),
        ("VJOURNAL", &["DTSTART:20240603T160000Z"]),
    ]);
    let kinds: Vec<Kind> = read_stream(&text).unwrap().iter().map(|r| r.kind).collect();
    assert_eq!(kinds, [Kind::Journal, Kind::Event, Kind::ToDo]);
    let want = [
        (3, items(&["0603 1600-1600", "0604 1600-1600"])),
        (7, items(&["0603 1600-1600"])),
        (11, items(&[])),
    ];
    assert_eq!(rows(&text), Ok(want.to_vec()));
}

#[test]
fn which_component_can_have_which_end() {
    let start = "DTSTART:20240603T160000Z";
    for (kind, dtend, due, duration) in [
        ("VEVENT", true, false, true),
        ("VTODO", false, true, true),
        ("VJOURNAL", false, false, false),
    ] {
        for (line, can) in [
            ("DTEND:20240603T170000Z", dtend),
            ("DUE:20240603T170000Z", due),
            ("DURATION:PT1H", duration),
        ] {
            let got = row(&object(&[(kind, &[start, line])]));
            let want = match can {
                true => items(&["0603 1600-1700"]),
                false => fault("Invalid(Property) at 6"),
            };
            assert_eq!(got, want, "{line} in {kind}");
            // In an override too, where it is reported in the step of the times.
            let key = "RECURRENCE-ID:20240603T160000Z";
            let got = row(&object(&[(kind, &[key, line])]));
            assert_eq!(got, want, "{line} in an override of {kind}");
        }
        for line in ["RDATE:20240604T160000Z", "RRULE:FREQ=DAILY;COUNT=2"] {
            let got = row(&object(&[(kind, &[start, line])]));
            assert_eq!(got, items(&["0603 1600-1600", "0604 1600-1600"]));
        }
        let got = row(&object(&[(kind, &[start, "EXDATE:20240603T160000Z"])]));
        assert_eq!(got, items(&[]));
        let got = row(&object(&[(kind, &[start, "STATUS:cAnCELLED"])]));
        assert_eq!(got, items(&[]));
        let got = row(&object(&[(kind, &[start, "STATUS:CANCELLED "])]));
        assert_eq!(got, items(&["0603 1600-1600"]));
        let got = row(&object(&[(kind, &[start, "EXRULE:"])]));
        assert_eq!(got, fault("Unsupported(Property) at 3"));
    }
}

#[test]
fn properties_that_say_nothing_about_time_are_skipped() {
    let names = [
        "ATTACH",
        "ATTENDEE",
        "CATEGORIES",
        "CLASS",
        "COMMENT",
        "CONTACT",
        "CREATED",
        "DESCRIPTION",
        "LAST-MODIFIED",
        "ORGANIZER",
        "RELATED-TO",
        "REQUEST-STATUS",
        "SUMMARY",
        "URL",
        "GEO",
        "LOCATION",
        "PRIORITY",
        "RESOURCES",
        "TRANSP",
        "COMPLETED",
        "PERCENT-COMPLETE",
        "COLOR",
        "CONFERENCE",
        "IMAGE",
        "LINK",
        "CONCEPT",
        "REFID",
        "STRUCTURED-DATA",
        "STYLED-DESCRIPTION",
        "ESTIMATED-DURATION",
        "TASK-MODE",
        "X-A",
        "VERSION",
        "METHOD",
        "RANGE",
    ];
    let lines = names.map(|name| format!("{name};\"<01>"));
    let twice: Vec<&str> = lines.iter().chain(&lines).map(String::as_str).collect();
    for kind in ["VEVENT", "VTODO", "VJOURNAL"] {
        let body = [&["DTSTART:20240603T160000Z"], &twice[..]].concat();
        assert_eq!(row(&object(&[(kind, &body)])), items(&["0603 1600-1600"]));
        let body = [&["RECURRENCE-ID:20240603T160000Z"], &twice[..]].concat();
        assert_eq!(row(&object(&[(kind, &body)])), items(&["0603 1600-1600"]));
        // SEQUENCE and DTSTAMP are skipped in a master alone.
        let body = [
            "DTSTART:20240603T160000Z",
            "SEQUENCE;:x<01>",
            "DTSTAMP;:",
            "DTSTAMP;:",
        ];
        assert_eq!(row(&object(&[(kind, &body)])), items(&["0603 1600-1600"]));
    }
}

#[test]
fn undated_components() {
    // DUE and DURATION of an undated component are not used, together or malformed,
    // beyond the faults of their lines.
    let ends = ["DUE:x", "DURATION:x", "DUE:y"];
    assert_eq!(row(&object(&[("VTODO", &ends)])), items(&[]));
    assert_eq!(
        row(&object(&[("VTODO", &["DUE;X-A:x"])])),
        fault("Invalid(Parameter) at 5")
    );
    assert_eq!(
        row(&object(&[("VJOURNAL", &["DURATION:PT1H"])])),
        fault("Invalid(Property) at 5")
    );
    // Any of these four makes it a component with a fragment.
    for (line, want) in [
        ("RRULE:FREQ=DAILY", "Invalid(MissingStart) at 3"),
        ("RDATE:20240603T160000Z", "Invalid(MissingStart) at 3"),
        ("EXDATE:20240603T160000Z", "Invalid(MissingStart) at 3"),
        ("EXRULE:FREQ=DAILY", "Unsupported(Property) at 3"),
        ("RDATE:2024", "Invalid(DateTimeSyntax) at 3"),
    ] {
        for kind in ["VTODO", "VJOURNAL", "VEVENT"] {
            assert_eq!(
                row(&object(&[(kind, &[line])])),
                fault(want),
                "{line} in {kind}"
            );
        }
    }
    // An undated master takes no part in the bases of its overrides.
    let text = object(&[
        ("VTODO", &["DUE;VALUE=DATE:20240603"]),
        ("VTODO", &["RECURRENCE-ID;NY:20240604T120000"]),
    ]);
    assert_eq!(row(&text), items(&["0604 1600-1600"]));
}

// ---------------------------------------------------------------- the fragment of a master

#[test]
fn faults_of_a_fragment_in_their_order() {
    let start = "DTSTART:20240603T160000Z";
    let date = "DTSTART;VALUE=DATE:20240603";
    let long = "DURATION:P3652059D";
    for (lines, want) in [
        // Lines in their order.
        (
            &["RDATE:2024", "EXDATE:20240230T000000Z"][..],
            "Invalid(DateTimeSyntax)",
        ),
        (
            &["EXDATE:20240230T000000Z", "RDATE:2024"],
            "Invalid(DateOrTime)",
        ),
        (&["EXRULE:", "DTSTART:2024"], "Unsupported(Property)"),
        (&[start, "DURATION:PT", "EXRULE:"], "Invalid"),
        (
            &["RRULE:x", "RRULE:y", "DTSTART:2024"],
            "Unsupported(MultipleRules)",
        ),
        (&["RRULE:x", "DTSTART:2024"], "Invalid(DateTimeSyntax)"),
        // The rule, then a missing start.
        (
            &["RRULE:FREQ=DAILY;COUNT=0", "DTEND:20240603T160000Z"],
            "Invalid(PositiveInteger)",
        ),
        (
            &["DTEND:20240603T160000Z", "DURATION:PT1H"],
            "Invalid(MissingStart)",
        ),
        (
            &["RDATE;VALUE=PERIOD:20240603T160000Z/P3652059D"],
            "Invalid(MissingStart)",
        ),
        // DTEND with DURATION, and a timed one on a DATE.
        (&[start, "DTEND:20240603T170000Z", long], "Invalid"),
        (&[date, "DURATION:PT24H"], "Invalid"),
        (&[date, "DURATION:P3652059DT1H"], "Invalid"),
        // An end that is not later, then the limit, then the start of the rule.
        (&[date, "DTEND;VALUE=DATE:20240603"], "Invalid"),
        (
            &[
                start,
                "DTEND:20240603T160000Z",
                "RRULE:FREQ=WEEKLY;BYDAY=TU",
            ],
            "Invalid",
        ),
        (&[start, long, "RRULE:FREQ=WEEKLY;BYDAY=TU"], "OutOfRange"),
        (&[start, "RRULE:FREQ=WEEKLY;BYDAY=TU"], "Unsynchronized"),
        (
            &[start, "RRULE:FREQ=DAILY;UNTIL=20240607T160000"],
            "Invalid(UntilType)",
        ),
        (
            &[date, "RRULE:FREQ=DAILY;UNTIL=20240607T160000Z"],
            "Invalid(UntilType)",
        ),
        // Something twice.
        (&[start, start], "Invalid(DuplicateStart)"),
        (&[start, "DURATION:PT1H", "DURATION:PT1H"], "Invalid"),
        (
            &[start, "DTEND:20240603T170000Z", "DTEND:20240603T170000Z"],
            "Invalid",
        ),
        // A list where one value is wanted.
        (
            &["DTSTART:20240603T160000Z,20240604T160000Z"],
            "Invalid(DateTimeSyntax)",
        ),
    ] {
        let place = new_york();
        let got = row_in(&event(lines), place.context());
        assert_eq!(got, Err(format!("{want} at 3")), "{lines:?}");
    }
}

#[test]
fn faults_of_one_date_in_their_order() {
    for (line, want) in [
        ("DTSTART;NY;VALUE=DATE:20240603", "Invalid(DateParameters)"),
        ("DTSTART;NY;VALUE=DATE:x", "Invalid(DateParameters)"),
        ("DTSTART;VALUE=DATE:xz", "Invalid(DateParameters)"),
        ("DTSTART;NY:Z", "Invalid(DateParameters)"),
        ("DTSTART;VALUE=DATE:20240603T160000", "Invalid(DateSyntax)"),
        ("DTSTART;VALUE=DATE:", "Invalid(DateSyntax)"),
        ("DTSTART:20240603", "Invalid(DateTimeSyntax)"),
        ("DTSTART:", "Invalid(DateTimeSyntax)"),
        ("DTSTART:20240603X160000Z", "Invalid(DateTimeSyntax)"),
        ("DTSTART:2024060ÄT160000", "Invalid(DateTimeSyntax)"),
        ("DTSTART:20240603T160000ZZ", "Invalid(DateTimeSyntax)"),
        ("DTSTART:20240230T996060Z", "Unsupported(LeapSecond)"),
        ("DTSTART:20240603T160061Z", "Invalid(DateOrTime)"),
        ("DTSTART:20240603T240000Z", "Invalid(DateOrTime)"),
        ("DTSTART:00000101T000000Z", "Invalid(DateOrTime)"),
        ("DTSTART;VALUE=DATE:20230229", "Invalid(DateOrTime)"),
    ] {
        assert_eq!(row(&event(&[line])), Err(format!("{want} at 3")), "{line}");
    }
    assert_eq!(
        row(&event(&["DTSTART:20240603t160000z"])),
        items(&["0603 1600-1600"])
    );
}

#[test]
fn which_line_has_another_basis() {
    let (utc, new_york) = ("EXDATE:20240604T160000Z", "EXDATE;NY:20240605T120000");
    let start = "DTSTART;NY:20240603T120000";
    let one = items(&["0603 1600-1600"]);
    assert_eq!(row(&event(&[utc, start])), one);
    assert_eq!(row(&event(&[utc, new_york, start])), one);
    let mixed = fault("Unsupported(MixedTimeBases) at 3");
    for lines in [
        &[utc, new_york, "DTSTART:20240603T160000Z"][..],
        &[utc, start, "RDATE;TZID=Europe/Berlin:20240604T120000"],
        &[start, "DTEND:20240603T170000Z"],
        &[utc, start, "DTEND:20240603T170000Z"],
        &[start, "EXDATE:20240604T120000"],
        &[start, "EXDATE;VALUE=DATE:20240604"],
        &["DTSTART:20240603T160000Z", new_york],
        &["DTSTART;VALUE=DATE:20240603", utc],
        &["DTSTART:20240603T120000", utc],
        &[
            "DTSTART:20240603T120000",
            "RDATE:20240604T120000,20240604T160000Z",
        ],
        &[
            "DTSTART;VALUE=DATE:20240603",
            "RDATE;NY;VALUE=PERIOD:20240604T180000/PT1H",
        ],
        &[start, "RDATE;VALUE=PERIOD:20240604T160000Z/20240604T130000"],
        &[start, "RDATE;VALUE=PERIOD:20240604T120000/PT1H"],
    ] {
        assert_eq!(row(&event(lines)), mixed, "{lines:?}");
    }
    // The second line is no fault, so what stands between it and DTSTART comes first.
    let lines = [utc, new_york, "DURATION:x", "DTSTART:20240603T160000Z"];
    assert_eq!(row(&event(&lines)), fault("Invalid at 3"));
}

#[test]
fn tzids_are_compared_as_written() {
    // One zone for two names.
    let any = |_: &str| Ok(zone("America/New_York"));
    let text = event(&[
        "DTSTART;TZID=a:20240603T120000",
        "DTEND;TZID=b:20240603T130000",
    ]);
    let mixed = fault("Unsupported(MixedTimeBases) at 3");
    assert_eq!(row_in(&text, context(&any)), mixed);
    let text = event(&[
        "DTSTART;TZID=a:20240603T120000",
        "DTEND;TZID=\"a\":20240603T130000",
    ]);
    assert_eq!(row_in(&text, context(&any)), items(&["0603 1600-1700"]));
}

#[test]
fn the_fragment_with_the_name_of_the_zone_has_the_limit_too() {
    // DTSTART;TZID="a":20240603T120000 has 32 octets and its LF. The list fills the
    // text: EXDATE;TZID="a": with 16 octets, and 4,094 times 16 less one comma, and LF.
    let list = vec!["20240604T120000"; 4_093].join(",");
    let exdate = format!("EXDATE;TZID=a:{list}");
    let text = event(&["DTSTART;TZID=a:20240603T120000", &exdate]);
    let size = 33 + 16 + 4_093 * 16;
    assert_eq!(size, 65_537);
    assert_eq!(row_in(&text, context(&bundled)), fault("InputLimit at 3"));
    // One date less has 65,521 octets. The name of the zone takes 15 more, twice.
    let exdate = &exdate[..exdate.len() - 16];
    let text = event(&["DTSTART;TZID=a:20240603T120000", exdate]);
    assert_eq!(row_in(&text, context(&bundled)), fault("MissingZone at 3"));
    let any = |_: &str| Ok(zone("America/New_York"));
    assert_eq!(row_in(&text, context(&any)), fault("InputLimit at 3"));
    let short = |_: &str| Ok(Zone::table("ab", -4 * 3_600, &[]));
    assert_eq!(row_in(&text, context(&short)), items(&["0603 1600-1600"]));
}

#[test]
fn utc_values_on_a_zoned_start() {
    // "Examples of UTC values": rules A to D, three days each.
    let a: Items = &["0309 1700-1700", "0310 1600-1600", "0311 1600-1600"];
    for (start, policy, line, want) in [
        (
            "20240309T120000",
            PRE_TRANSITION,
            "EXDATE:20240310T160000Z",
            &[a[0], a[2]][..],
        ),
        (
            "20240309T120000",
            PRE_TRANSITION,
            "EXDATE:20240310T170000Z",
            a,
        ),
        (
            "20240309T120000",
            PRE_TRANSITION,
            "RDATE:20240310T160000Z",
            a,
        ),
        (
            "20240309T023000",
            PRE_TRANSITION,
            "EXDATE:20240310T073000Z",
            &["0309 0730-0730", "0311 0630-0630"],
        ),
        (
            "20240309T023000",
            SKIP,
            "RDATE:20240310T073000Z",
            &[
                "0309 0730-0730",
                "0310 0730-0730",
                "0311 0630-0630",
                "0312 0630-0630",
            ],
        ),
        (
            "20241102T013000",
            PRE_TRANSITION,
            "RDATE:20241103T063000Z",
            &[
                "1102 0530-0530",
                "1103 0530-0530",
                "1103 0630-0630",
                "1104 0630-0630",
            ],
        ),
        (
            "20241102T013000",
            BOTH,
            "EXDATE:20241103T063000Z",
            &["1102 0530-0530", "1103 0530-0530", "1104 0630-0630"],
        ),
        (
            "20241102T013000",
            BOTH,
            "EXDATE;NY:20241103T013000",
            &["1102 0530-0530", "1104 0630-0630"],
        ),
    ] {
        let start = format!("DTSTART;NY:{start}");
        let text = event(&[&start, "RRULE:FREQ=DAILY;COUNT=3", line]);
        let place = place("America/New_York", policy);
        let want: Vec<String> = want.iter().map(|item| item.to_string()).collect();
        assert_eq!(row_in(&text, place.context()), Ok(want), "{start} {line}");
    }
    // A UTC value raises no error, and a zoned one in the gap does.
    let place = place("America/New_York", REJECT);
    let text = event(&["DTSTART;NY:20240309T120000", "RDATE:20240310T073000Z"]);
    let want = items(&["0309 1700-1700", "0310 0730-0730"]);
    assert_eq!(row_in(&text, place.context()), want);
    let text = event(&["DTSTART;NY:20240309T120000", "RDATE;NY:20240310T023000"]);
    assert_eq!(row_in(&text, place.context()), fault("MissingTime at 3"));
}

#[test]
fn periods() {
    // "Period examples", beside an event of June 1 at noon without an end.
    let zoned = "RDATE;NY;VALUE=PERIOD:";
    let utc = "RDATE;VALUE=PERIOD:";
    let none: Result<Items, &str> = Ok(&[]);
    let cases: &[(&str, &str, Policy, Result<Items, &str>)] = &[
        (
            zoned,
            "20240604T180000/20240604T193000",
            REJECT,
            Ok(&["0604 2200-2330"]),
        ),
        (
            zoned,
            "20240604T180000/PT1H30M",
            REJECT,
            Ok(&["0604 2200-2330"]),
        ),
        (
            utc,
            "20240604T220000Z/20240604T233000Z",
            REJECT,
            Ok(&["0604 2200-2330"]),
        ),
        (
            utc,
            "20240604T220000Z/PT1H30M",
            REJECT,
            Ok(&["0604 2200-2330"]),
        ),
        (
            zoned,
            "20240309T120000/20240310T120000",
            REJECT,
            Ok(&["0309 1700-0310 1600"]),
        ),
        (
            zoned,
            "20240309T120000/P1D",
            REJECT,
            Ok(&["0309 1700-0310 1600"]),
        ),
        (
            utc,
            "20240309T170000Z/P1D",
            REJECT,
            Ok(&["0309 1700-0310 1600"]),
        ),
        (
            zoned,
            "20240309T120000/PT24H",
            REJECT,
            Ok(&["0309 1700-0310 1700"]),
        ),
        (
            zoned,
            "20241102T120000/20241103T120000",
            REJECT,
            Ok(&["1102 1600-1103 1700"]),
        ),
        (
            zoned,
            "20241102T120000/P1D",
            REJECT,
            Ok(&["1102 1600-1103 1700"]),
        ),
        (
            zoned,
            "20241102T120000/PT24H",
            REJECT,
            Ok(&["1102 1600-1103 1600"]),
        ),
        // Two periods with one start: the later end, in either order.
        (
            zoned,
            "20240309T120000/PT24H,20240309T120000/P1D",
            REJECT,
            Ok(&["0309 1700-0310 1700"]),
        ),
        (
            zoned,
            "20241102T120000/PT24H,20241102T120000/P1D",
            REJECT,
            Ok(&["1102 1600-1103 1700"]),
        ),
        (
            zoned,
            "20240310T023000/PT1H",
            PRE_TRANSITION,
            Ok(&["0310 0730-0830"]),
        ),
        (zoned, "20240310T023000/PT1H", SKIP, none),
        (
            zoned,
            "20240310T023000/PT1H",
            REJECT,
            Err("MissingTime at 3"),
        ),
        (
            zoned,
            "20240309T220000/20240310T023000",
            PRE_TRANSITION,
            Ok(&["0310 0300-0730"]),
        ),
        (
            zoned,
            "20240309T220000/20240310T023000",
            REJECT,
            Err("MissingTime at 3"),
        ),
        (
            zoned,
            "20240309T220000/PT4H30M",
            REJECT,
            Ok(&["0310 0300-0730"]),
        ),
        (
            zoned,
            "20240310T023000/20240310T031500",
            PRE_TRANSITION,
            Err("Invalid at 3"),
        ),
        (
            zoned,
            "20240310T023000/20240310T031500",
            SKIP,
            Err("Invalid at 3"),
        ),
        (zoned, "20240310T023000/20240310T040000", SKIP, none),
        (
            zoned,
            "20241103T013000/20241103T023000",
            BOTH,
            Ok(&["1103 0530-0730", "1103 0630-0830"]),
        ),
        (
            zoned,
            "20241103T013000/P1D",
            BOTH,
            Ok(&["1103 0530-1104 0630", "1103 0630-1104 0630"]),
        ),
        (
            utc,
            "20241103T063000Z/PT1H",
            REJECT,
            Ok(&["1103 0630-0730"]),
        ),
        // Faults of a period.
        (
            utc,
            "20240604T160000Z/20240604T160000Z",
            REJECT,
            Err("Invalid at 3"),
        ),
        (utc, "20240604T160000Z", REJECT, Err("Invalid at 3")),
        (utc, "20240604/20240605", REJECT, Err("Invalid at 3")),
        (utc, "20240604T160000Z/-PT1H", REJECT, Err("Invalid at 3")),
        (utc, "20240604T160000Z/PT0S", REJECT, Err("Invalid at 3")),
        (zoned, "20240604T160000Z/PT1H", REJECT, Err("Invalid at 3")),
        (
            zoned,
            "20240604T120000/20240604T170000Z",
            REJECT,
            Err("Invalid at 3"),
        ),
        (
            utc,
            "20240604T160000Z/P3652059D",
            REJECT,
            Err("OutOfRange at 3"),
        ),
        (
            utc,
            "20240604T160060Z/PT1H",
            REJECT,
            Err("Unsupported(LeapSecond) at 3"),
        ),
        // Without the type it is a malformed time.
        (
            "RDATE:",
            "20240604T160000Z/PT1H",
            REJECT,
            Err("Invalid(DateTimeSyntax) at 3"),
        ),
    ];
    for &(line, value, policy, want) in cases {
        let line = format!("{line}{value}");
        let place = place("America/New_York", policy);
        let got = row_in(
            &event(&["DTSTART;NY:20240601T120000", &line]),
            place.context(),
        );
        let got = got.map(|mut items| {
            items.retain(|item| item != "0601 1600-1600");
            items
        });
        assert_eq!(got, want.map_or_else(fault, items), "{line}");
    }
}

#[test]
fn the_length_of_a_member() {
    let with = |lines: &[&str]| {
        let three = [
            "DTSTART;NY:20240603T120000",
            NOON[1],
            "RRULE:FREQ=DAILY;COUNT=2",
        ];
        row(&event(&[&three, lines].concat()))
    };
    const FIRST: &str = "0603 1600-1700";
    // A period decides for its start, also if it is shorter.
    let short = "RDATE;NY;VALUE=PERIOD:20240604T120000/PT30M";
    assert_eq!(with(&[short]), items(&[FIRST, "0604 1600-1630"]));
    // An EXDATE removes both, by the start alone.
    assert_eq!(with(&[short, "EXDATE;NY:20240604T120000"]), items(&[FIRST]));
    let both = items(&[FIRST, "0604 1600-1630"]);
    assert_eq!(with(&[short, "EXDATE;NY:20240604T123000"]), both);
    // A plain RDATE at the start of a period gives way.
    let plain = [
        "RDATE;NY:20240604T180000",
        "RDATE;NY;VALUE=PERIOD:20240604T180000/PT30M",
    ];
    assert_eq!(
        with(&plain),
        items(&[FIRST, "0604 1600-1700", "0604 2200-2230"])
    );
}

#[test]
fn compiling_a_master_reports_its_faults_in_order() {
    let place = place("America/New_York", REJECT);
    let (missing, repeated) = ("20240310T023000", "20241103T013000");
    let start = "DTSTART;NY:20240309T120000";
    let run = |lines: &[String]| {
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        row_in(&event(&lines), place.context())
    };
    let line = |name: &str, label: &str| format!("{name};NY:{label}");
    // EXDATE, RDATE, DTSTART, DTEND, whatever the order of the lines.
    let lines = [line("DTSTART", missing), line("EXDATE", repeated)];
    assert_eq!(run(&lines), fault("RepeatedTime at 3"));
    let lines = [line("DTSTART", missing), line("RDATE", repeated)];
    assert_eq!(run(&lines), fault("RepeatedTime at 3"));
    let lines = [
        line("RDATE", missing),
        line("EXDATE", repeated),
        start.into(),
    ];
    assert_eq!(run(&lines), fault("RepeatedTime at 3"));
    let lines = [line("DTEND", repeated), line("DTSTART", missing)];
    assert_eq!(run(&lines), fault("MissingTime at 3"));
    let lines = [start.into(), line("DTEND", missing)];
    assert_eq!(run(&lines), fault("MissingTime at 3"));
    // The end of a period after DTEND.
    let period = format!("RDATE;NY;VALUE=PERIOD:20240309T220000/{missing}");
    let lines = [start.into(), period, line("DTEND", repeated)];
    assert_eq!(run(&lines), fault("RepeatedTime at 3"));
    // An unknown zone before all of them.
    let lines = [missing, repeated].map(|label| format!("RDATE;TZID=x:{label}"));
    let lines = [
        lines[0].clone(),
        lines[1].clone(),
        format!("DTSTART;TZID=x:{missing}"),
    ];
    assert_eq!(run(&lines), fault("MissingZone at 3"));
}

#[test]
fn the_other_model_of_a_plan_agrees() {
    // `duration_reference.rs` reads plain fragments from their text.
    use ical_reference::duration_reference::{read, Source};
    let cases: &[(&str, &[&str])] = &[
        (
            "America/New_York",
            &["DTSTART;NY:20240308T120000", "DURATION:P1D"],
        ),
        (
            "America/New_York",
            &["DTSTART;NY:20240309T023000", "DURATION:P1DT2H"],
        ),
        (
            "America/New_York",
            &["DTSTART;NY:20241101T013000", "DTEND;NY:20241101T021500"],
        ),
        (
            "America/New_York",
            &["DTSTART:20241030T013000", "DTEND:20241030T021500"],
        ),
        (
            "America/New_York",
            &["DTSTART;VALUE=DATE:20240308", "DTEND;VALUE=DATE:20240310"],
        ),
        ("America/Havana", &["DTSTART;VALUE=DATE:20240308"]),
        (
            "America/Havana",
            &["DTSTART;VALUE=DATE:20241031", "DURATION:P1W"],
        ),
        (
            "Pacific/Apia",
            &["DTSTART;VALUE=DATE:20111227", "DURATION:P1D"],
        ),
        (
            "Australia/Lord_Howe",
            &["DTSTART:20240405T014500", "DURATION:PT20M"],
        ),
    ];
    let rules = [
        None,
        Some("RRULE:FREQ=DAILY;COUNT=6"),
        Some("RRULE:FREQ=WEEKLY;INTERVAL=2;COUNT=9"),
        Some("RRULE:FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR,SA,SU;COUNT=40"),
        Some("RRULE:FREQ=YEARLY"),
    ];
    let mut compared = 0;
    for (name, lines) in cases {
        for rule in rules {
            for policy in [PRE_TRANSITION, SKIP, BOTH] {
                let lines: Vec<&str> = lines.iter().copied().chain(rule).collect();
                let place = place(name, policy);
                let text = lines
                    .iter()
                    .map(|line| long(line) + "\n")
                    .collect::<String>();
                let plan = read(&text).unwrap().compile(&place.zone, policy).unwrap();
                let through = instant("20260101T000000Z");
                let want = Source::from(plan).occurrences(through + 1);
                let row = &read_stream(&event(&lines)).unwrap()[0];
                let found = row
                    .compile(place.context())
                    .unwrap()
                    .items(through)
                    .unwrap();
                let found: BTreeMap<i64, i64> = found.iter().map(|i| (i.start, i.end)).collect();
                assert_eq!(found, want, "{lines:?} in {name}");
                compared += found.len();
            }
        }
    }
    assert!(compared > 1_000, "{compared}");
}

// ---------------------------------------------------------------- overrides

#[test]
fn the_length_of_an_override() {
    let key = "RECURRENCE-ID;NY:20240604T120000";
    let start = "DTSTART;NY:20240604T150000";
    for (lines, want) in [
        (
            &[key, start, "DTEND;NY:20240604T163000"][..],
            "0604 1900-2030",
        ),
        (&[key, start, "DURATION:PT2H"], "0604 1900-2100"),
        (&[key, start], "0604 1900-1900"),
        (&[key, "DTEND;NY:20240604T140000"], "0604 1600-1800"),
        (&[key, "DURATION:PT2H"], "0604 1600-1800"),
        (&[key], "0604 1600-1700"),
        // UTC values on a zoned master.
        (&["RECURRENCE-ID:20240604T160000Z", start], "0604 1900-1900"),
        (
            &[key, "DTSTART:20240604T190000Z", "DTEND:20240604T203000Z"],
            "0604 1900-2030",
        ),
    ] {
        let mut all = JUNE.to_vec();
        all[1] = want;
        let want: Vec<String> = all.iter().map(|item| item.to_string()).collect();
        assert_eq!(june_with(&[lines]), Ok(want), "{lines:?}");
    }
    // Without a master there is no length to take.
    assert_eq!(row(&alone(&[&[key]])), items(&["0604 1600-1600"]));
    // Nominal days are counted in the zone, also from a UTC value.
    let master = ["DTSTART;NY:20240308T120000", "RRULE:FREQ=DAILY;COUNT=2"];
    let body = [
        "RECURRENCE-ID;NY:20240309T120000",
        "DTSTART:20240309T180000Z",
        "DURATION:P1D",
    ];
    let want = items(&["0308 1700-1700", "0309 1800-0310 1700"]);
    assert_eq!(row(&series(&master, &[&body])), want);
}

#[test]
fn dates_of_a_date_override_are_the_written_ones() {
    // Kwajalein had no August 21, 1993. Its midnight and that of August 22 are both
    // August 21 12:00Z. The override has two days from the written August 21.
    let place = place("Pacific/Kwajalein", PRE_TRANSITION);
    let master = ["DTSTART;VALUE=DATE:19930819", "RRULE:FREQ=DAILY;COUNT=5"];
    let body = [
        "RECURRENCE-ID;VALUE=DATE:19930821",
        "DTEND;VALUE=DATE:19930823",
    ];
    let want = items(&[
        "0819 1200-0820 1200",
        "0820 1200-0821 1200",
        "0821 1200-0823 1200",
        "0822 1200-0823 1200",
    ]);
    assert_eq!(row_in(&series(&master, &[&body]), place.context()), want);
}

#[test]
fn a_key_that_is_no_instance_stands() {
    let body = [
        "RECURRENCE-ID;NY:20240610T120000",
        "DTSTART;NY:20240610T150000",
        "DTEND;NY:20240610T160000",
    ];
    let want = Ok([JUNE, &["0610 1900-2000"]]
        .concat()
        .iter()
        .map(|i| i.to_string())
        .collect());
    assert_eq!(june_with(&[&body]), want);
    // So does one whose instance an EXDATE removes.
    let text = change("B: 9 + `EXDATE:20240604T160000Z`");
    assert_eq!(row(&text), items(MOVED));
}

#[test]
fn ranges() {
    let five = "RECURRENCE-ID;RANGE=ThisAndFuture;NY:20240605T120000";
    let range = [
        five,
        "DTSTART;NY:20240605T130000",
        "DTEND;NY:20240605T150000",
    ];
    let (three, four) = ("0603 1600-1700", "0604 1600-1700");
    let want = [
        three,
        four,
        "0605 1700-1900",
        "0606 1700-1900",
        "0607 1700-1900",
    ];
    assert_eq!(june_with(&[&range]), Ok(want.map(String::from).to_vec()));
    let six = [
        "RECURRENCE-ID;NY:20240606T120000",
        "DTSTART;NY:20240606T200000",
        "DTEND;NY:20240606T210000",
    ];
    let want = [
        three,
        four,
        "0605 1700-1900",
        "0607 0000-0100",
        "0607 1700-1900",
    ];
    assert_eq!(
        june_with(&[&range, &six]),
        Ok(want.map(String::from).to_vec())
    );
    // One that says nothing returns to the original time.
    let want = [
        three,
        four,
        "0605 1700-1900",
        "0606 1600-1700",
        "0607 1700-1900",
    ];
    assert_eq!(
        june_with(&[&six[..1], &range]),
        Ok(want.map(String::from).to_vec())
    );
    // A later range counts from the original start.
    let second = [
        "RECURRENCE-ID;RANGE=THISANDFUTURE;NY:20240606T120000",
        "DTSTART;NY:20240606T140000",
        "DTEND;NY:20240606T150000",
    ];
    let want = [
        three,
        four,
        "0605 1700-1900",
        "0606 1800-1900",
        "0607 1800-1900",
    ];
    assert_eq!(
        june_with(&[&second, &range]),
        Ok(want.map(String::from).to_vec())
    );
    let cancelled = [five, "STATUS:CANCELLED"];
    assert_eq!(
        june_with(&[&cancelled]),
        items(&["0603 1600-1700", "0604 1600-1700"])
    );
}

#[test]
fn the_shift_of_a_range() {
    let policy = PRE_TRANSITION;
    // "The shift of a range": across the change, into the gap, from the gap, by dates.
    for (master, key, start, want) in [
        (
            &[
                "DTSTART;NY:20240308T120000",
                "DURATION:PT1H",
                "RRULE:FREQ=DAILY;COUNT=5",
            ][..],
            ";NY:20240309T120000",
            &["DTSTART;NY:20240310T120000", "DURATION:PT1H"][..],
            &[
                "0308 1700-1800",
                "0310 1600-1700",
                "0311 1600-1700",
                "0312 1600-1700",
                "0313 1600-1700",
            ][..],
        ),
        (
            &["DTSTART;NY:20240308T013000", "RRULE:FREQ=DAILY;COUNT=4"],
            ";NY:20240309T013000",
            &["DTSTART;NY:20240309T023000"],
            &[
                "0308 0630-0630",
                "0309 0730-0730",
                "0310 0730-0730",
                "0311 0630-0630",
            ],
        ),
        (
            &["DTSTART;NY:20240309T023000", "RRULE:FREQ=DAILY;COUNT=3"],
            ";NY:20240310T023000",
            &["DTSTART;NY:20240310T040000"],
            &["0309 0730-0730", "0310 0800-0800", "0311 0700-0700"],
        ),
        (
            &["DTSTART;VALUE=DATE:20240308", "RRULE:FREQ=DAILY;COUNT=4"],
            ";VALUE=DATE:20240309",
            &["DTSTART;VALUE=DATE:20240310"],
            &[
                "0308 0500-0309 0500",
                "0310 0500-0311 0400",
                "0311 0400-0312 0400",
                "0312 0400-0313 0400",
            ],
        ),
        (
            &["DTSTART:20240309T170000Z", "RRULE:FREQ=DAILY;COUNT=3"],
            ":20240310T170000Z",
            &["DTSTART:20240310T183000Z"],
            &["0309 1700-1700", "0310 1830-1830", "0311 1830-1830"],
        ),
    ] {
        let key = format!("RECURRENCE-ID;RANGE=THISANDFUTURE{key}");
        let body = [&[key.as_str()], start].concat();
        let place = place("America/New_York", policy);
        let got = row_in(&series(master, &[&body]), place.context());
        let want: Vec<String> = want.iter().map(|item| item.to_string()).collect();
        assert_eq!(got, Ok(want), "{master:?}");
    }
    // No shift: nothing is resolved again.
    let master = [
        "DTSTART;NY:20241102T013000",
        "DURATION:PT1H",
        "RRULE:FREQ=DAILY;COUNT=2",
    ];
    let body = [
        "RECURRENCE-ID;RANGE=THISANDFUTURE;NY:20241102T013000",
        "DURATION:PT2H",
    ];
    let want = items(&["1102 0530-0730", "1103 0530-0730", "1103 0630-0830"]);
    let place = place("America/New_York", BOTH);
    assert_eq!(row_in(&series(&master, &[&body]), place.context()), want);
}

#[test]
fn a_shifted_start_outside_the_years_does_not_occur() {
    let master = ["DTSTART:99991229T230000Z", "RRULE:FREQ=DAILY"];
    let body = [
        "RECURRENCE-ID;RANGE=THISANDFUTURE:99991230T230000Z",
        "DTSTART:99991231T010000Z",
    ];
    let row = &read_stream(&series(&master, &[&body])).unwrap()[0];
    let items = row.compile(context(&bundled)).unwrap();
    let items = items.items(instant("99991231T235959Z")).unwrap();
    let starts: Vec<i64> = items.iter().map(|item| item.start).collect();
    assert_eq!(
        starts,
        [instant("99991229T230000Z"), instant("99991231T010000Z")]
    );
}

#[test]
fn two_overrides_with_one_key() {
    let of = |hour: &str, more: &[&str]| {
        let start = format!("DTSTART;NY:20240604T{hour}0000");
        let lines = ["RECURRENCE-ID;NY:20240604T120000", &start, "DURATION:PT1H"];
        lines
            .iter()
            .chain(more)
            .map(|line| line.to_string())
            .collect::<Vec<_>>()
    };
    let (early, late) = ("0604 1900-2000", "0604 2100-2200");
    let old = "DTSTAMP:20240601T000000Z";
    let new = "DTSTAMP:20240601T000001Z";
    for (first, second, want) in [
        (&["SEQUENCE:2"][..], &["SEQUENCE:1", new][..], early),
        (&["SEQUENCE:1", new], &["SEQUENCE:2"], late),
        (&["SEQUENCE:2", old], &["SEQUENCE:2", new], late),
        (&["SEQUENCE:2", new], &["SEQUENCE:2", old], early),
        // A missing SEQUENCE is 0, and a missing DTSTAMP comes before any other.
        (&["SEQUENCE:1"], &[], early),
        (&[], &["SEQUENCE:+0"], late),
        (&["DTSTAMP:00010101T000000Z"], &[], early),
        (&[], &[], late),
    ] {
        let (first, second) = (of("15", first), of("17", second));
        let lines = |body: &[String]| body.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        let (first, second) = (lines(&first), lines(&second));
        let refs = |body: &'_ [String]| body.iter().map(|l| l.clone().leak() as &str).collect();
        let (a, b): (Vec<&str>, Vec<&str>) = (refs(&first), refs(&second));
        let mut all = JUNE.to_vec();
        all[1] = want;
        let want: Vec<String> = all.iter().map(|item| item.to_string()).collect();
        assert_eq!(june_with(&[&a, &b]), Ok(want), "{first:?} {second:?}");
    }
    // RANGE is no part of the key, and the obsolete range moves nothing.
    let range = [
        "RECURRENCE-ID;RANGE=THISANDFUTURE;NY:20240605T120000",
        "DTSTART;NY:20240605T130000",
        "DURATION:PT1H",
        "SEQUENCE:1",
    ];
    let single = [
        "RECURRENCE-ID:20240605T160000Z",
        "DTSTART;NY:20240605T150000",
        "DURATION:PT1H",
        "SEQUENCE:2",
    ];
    let mut want = JUNE.to_vec();
    want[2] = "0605 1900-2000";
    let want: Vec<String> = want.iter().map(|item| item.to_string()).collect();
    assert_eq!(june_with(&[&single, &range]), Ok(want));
    let row = &read_stream(&series(&NOON, &[&single, &range])).unwrap()[0];
    assert_eq!(row.compile(context(&bundled)).unwrap().kept(), [9]);
}

#[test]
fn a_cancelled_master_hides_items_and_no_faults() {
    let text = change("B: 9 + `STATUS:CANCELLED`");
    assert_eq!(row(&text), items(&[]));
    let text = change("B: 9 + `STATUS:CANCELLED` and 15 = `DTEND;TZID=America/New_York:2024`");
    assert_eq!(row(&text), fault("Invalid(DateTimeSyntax) at 16"));
    let text = change("A: 8 = `DTEND:2024` and 9 + `STATUS:CANCELLED`");
    assert_eq!(row(&text), fault("Invalid(DateTimeSyntax) at 4"));
}

#[test]
fn the_step_of_the_keys() {
    // Two faults in one override, of which the first listed is reported.
    let key = "RECURRENCE-ID;NY:20240604T120000";
    let berlin = "RECURRENCE-ID;TZID=Europe/Berlin:20240604T180000";
    for (lines, want) in [
        (
            &["RECURRENCE-ID;RANGE=x;X-A:2024<01>"][..],
            "Invalid(ContentLine) at 10",
        ),
        (
            &["RECURRENCE-ID;RANGE=x;X-A:2024"],
            "Invalid(Parameter) at 11",
        ),
        (
            &["RECURRENCE-ID;RANGE=x:2024", "RDATE:x"],
            "Invalid(Parameter) at 9",
        ),
        (
            &["RECURRENCE-ID:2024", "EXDATE:x"],
            "Unsupported(Property) at 9",
        ),
        (&[berlin, key], "Unsupported(MixedTimeBases) at 9"),
        (&[key, "SEQUENCE:x", key], "Invalid(IcalRepeated) at 13"),
        // SEQUENCE before DTSTAMP, whatever the order of the lines.
        (
            &["DTSTAMP:x", "SEQUENCE:x", key],
            "Invalid(IcalSequence) at 12",
        ),
        (
            &[key, "SEQUENCE:1", "SEQUENCE:x"],
            "Invalid(IcalRepeated) at 13",
        ),
        (
            &[key, "SEQUENCE:x", "SEQUENCE:1"],
            "Invalid(IcalSequence) at 12",
        ),
        (&[key, "SEQUENCE:1<01>"], "Invalid(ContentLine) at 12"),
        (
            &[key, "SEQUENCE;VALUE=TEXT:1"],
            "Unsupported(ValueType) at 12",
        ),
        (
            &[key, "DTSTAMP;VALUE=DATE:20240601"],
            "Unsupported(ValueType) at 12",
        ),
        (
            &[key, "DTSTAMP;TZID=x:20240601T000000Z", "SEQUENCE:"],
            "Invalid(IcalSequence) at 13",
        ),
        (&[key, "DTSTAMP:"], "Unsupported(ExpectedUtc) at 12"),
        // They come before the times, also of a cancelled override.
        (
            &[key, "DTSTART:x", "SEQUENCE:x"],
            "Invalid(IcalSequence) at 13",
        ),
        (
            &[key, "STATUS:CANCELLED", "DTSTAMP:x"],
            "Unsupported(ExpectedUtc) at 13",
        ),
    ] {
        // The UID stands first, on line 10.
        let want = match want {
            "Invalid(ContentLine) at 10" => "Invalid(ContentLine) at 11",
            want => want,
        };
        assert_eq!(june_with(&[lines]), fault(want), "{lines:?}");
    }
    // One override after the other, and the steps of the keys before those of the times.
    let bad_start = [key, "DTSTART:x"];
    let bad_key = ["RECURRENCE-ID:x"];
    let bad_sequence = [key, "SEQUENCE:x"];
    let got = june_with(&[&bad_start, &bad_key]);
    assert_eq!(got, fault("Invalid(DateTimeSyntax) at 16"));
    let got = june_with(&[&bad_sequence, &bad_key]);
    assert_eq!(got, fault("Invalid(IcalSequence) at 12"));
}

#[test]
fn numbers_of_a_sequence() {
    for (value, good) in [
        ("0", true),
        ("+0", true),
        ("-00", true),
        ("0000000000000000000007", true),
        ("+2147483647", true),
        ("99999999999999999999999", false),
        ("", false),
        ("+", false),
        ("+-1", false),
        ("1 ", false),
        ("1.0", false),
        ("١", false),
    ] {
        let line = format!("SEQUENCE:{value}");
        let got = row(&alone(&[&["RECURRENCE-ID:20240604T160000Z", &line]]));
        let want = match good {
            true => items(&["0604 1600-1600"]),
            false => fault("Invalid(IcalSequence) at 6"),
        };
        assert_eq!(got, want, "{value}");
    }
}

#[test]
fn the_step_of_the_times() {
    let key = "RECURRENCE-ID;NY:20240604T120000";
    let start = "DTSTART;NY:20240604T150000";
    let end = "DTEND;NY:20240604T160000";
    for (lines, want) in [
        // DTSTART, then DTEND and DUE together, then DURATION.
        (
            &[key, "DURATION:x", end, "DTSTART:x"][..],
            "Invalid(DateTimeSyntax) at 14",
        ),
        (
            &[key, "DURATION:x", "DUE:x", "DTEND:x"],
            "Invalid(Property) at 13",
        ),
        (
            &[key, "DURATION:x", "DTEND:x", "DUE:x"],
            "Invalid(DateTimeSyntax) at 13",
        ),
        (&[key, start, start], "Invalid(IcalRepeated) at 13"),
        (&[key, start, "DTSTART:x<01>"], "Invalid(ContentLine) at 13"),
        (&[key, "DUE;X-A:x"], "Invalid(Property) at 12"),
        (
            &[key, "DURATION:PT1H", "DURATION;X-A:x"],
            "Invalid(IcalRepeated) at 13",
        ),
        (&[key, "DURATION:-PT1H"], "Invalid at 12"),
        (&[key, "DURATION:PT0S", end], "Invalid at 12"),
        (
            &[key, "DURATION;VALUE=TEXT:PT1H"],
            "Unsupported(ValueType) at 12",
        ),
        // The value before the basis, and the basis before the comparisons.
        (
            &[key, "DTSTART:20240604T1500"],
            "Invalid(DateTimeSyntax) at 12",
        ),
        (
            &[key, "DTSTART:20240604T150000", "DTEND:x"],
            "Unsupported(MixedTimeBases) at 9",
        ),
        (
            &[key, "DTSTART:20240604T190000Z", end],
            "Unsupported(MixedTimeBases) at 9",
        ),
        (
            &[key, start, "DTEND:20240604T200000Z"],
            "Unsupported(MixedTimeBases) at 9",
        ),
        (&[key, start, end, "DURATION:PT1H"], "Invalid at 9"),
        (&[key, start, "DTEND;NY:20240604T150000"], "Invalid at 9"),
        (&[key, "DTEND;NY:20240604T120000"], "Invalid at 9"),
        (&[key, "DURATION:P3652059D"], "OutOfRange at 9"),
    ] {
        assert_eq!(june_with(&[lines]), fault(want), "{lines:?}");
        // Cancelled, it reports none of them.
        let cancelled = [lines, &["STATUS:CANCELLED"]].concat();
        assert_eq!(june_with(&[&cancelled]), items(WITHOUT_4), "{lines:?}");
        // Dropped neither.
        let newer = [key, "SEQUENCE:1", "STATUS:CANCELLED"];
        assert_eq!(june_with(&[lines, &newer]), items(WITHOUT_4), "{lines:?}");
    }
    let master = ["DTSTART;VALUE=DATE:20240603"];
    let body = ["RECURRENCE-ID;VALUE=DATE:20240604", "DURATION:PT24H"];
    let got = row_in(&series(&master, &[&body]), new_york().context());
    assert_eq!(got, fault("Invalid at 7"));
}

#[test]
fn labels_of_an_override() {
    let place = place("America/New_York", REJECT);
    let master = ["DTSTART;NY:20240308T120000", "RRULE:FREQ=DAILY;COUNT=3"];
    let run = |body: &[&str]| row_in(&series(&master, &[body]), place.context());
    let key = "RECURRENCE-ID;NY:20240310T120000";
    // The override begins on line 8, and its third line is line 12.
    let gap = "DTSTART;NY:20240310T023000";
    assert_eq!(run(&[key, gap, "DURATION:-PT1H"]), fault("Invalid at 12"));
    assert_eq!(run(&[key, gap, "DURATION:PT1H"]), fault("MissingTime at 8"));
    let end = "DTEND;NY:20241103T013000";
    assert_eq!(run(&[key, end]), fault("RepeatedTime at 8"));
    assert_eq!(run(&[key, gap, end]), fault("MissingTime at 8"));
    // A key comes with its label before SEQUENCE, also if it is cancelled.
    let gap = "RECURRENCE-ID;NY:20240310T023000";
    let got = run(&[gap, "SEQUENCE:x", "STATUS:CANCELLED"]);
    assert_eq!(got, fault("MissingTime at 8"));
    // Under Skip a written label is still one instant.
    let place = Place {
        policy: SKIP,
        ..place
    };
    let body = [key, "DTSTART;NY:20240310T023000"];
    let got = row_in(&series(&master, &[&body]), place.context());
    let want = items(&["0308 1700-1700", "0309 1700-1700", "0310 0730-0730"]);
    assert_eq!(got, want);
}

#[test]
fn labels_outside_the_supported_years() {
    let master = [
        "DTSTART;TZID=Pacific/Honolulu:99991230T120000",
        "RRULE:FREQ=DAILY",
    ];
    let key = "RECURRENCE-ID;TZID=Pacific/Honolulu:99991231T120000";
    let start = "DTSTART;TZID=Pacific/Honolulu:99991231T130000";
    // 14:00 at −10:00 is midnight of the year 10000.
    let body = [key, start, "DTEND;TZID=Pacific/Honolulu:99991231T140000"];
    let text = series(&master, &[&body]);
    assert_eq!(row(&text), fault("OutOfRange at 8"));
    let body = [key, start, "DTEND;TZID=Pacific/Honolulu:99991231T135959"];
    let text = series(&master, &[&body]);
    // The model gives every override, also one after the window.
    assert_eq!(row(&text), items(&["1231 2300-2359"]));

    let far = |_: &str| Ok(Zone::table("Far", 14 * 3_600, &[]));
    let master = [
        "DTSTART;TZID=Far:00010102T000000",
        "RRULE:FREQ=DAILY;COUNT=2",
    ];
    let run = |body: &[&str]| row_in(&series(&master, &[body]), context(&far));
    let body = ["RECURRENCE-ID;TZID=Far:00010101T000000", "STATUS:CANCELLED"];
    assert_eq!(run(&body), fault("OutOfRange at 8"));
    // The label of DTEND comes before the comparison with DTSTART.
    let body = [
        "RECURRENCE-ID;TZID=Far:00010102T000000",
        "DTSTART;TZID=Far:00010101T150000",
        "DTEND;TZID=Far:00010101T130000",
    ];
    assert_eq!(run(&body), fault("OutOfRange at 8"));
    let got = row_in(&event(&["DTSTART;TZID=Far:00010101T000000"]), context(&far));
    assert_eq!(got, fault("OutOfRange at 3"));
}

#[test]
fn bases_without_a_master() {
    let new_york_key = "RECURRENCE-ID;NY:20240605T120000";
    let berlin_key = "RECURRENCE-ID;TZID=Europe/Berlin:20240604T120000";
    let utc_key = "RECURRENCE-ID:20240604T160000Z";
    let floating_key = "RECURRENCE-ID:20240604T120000";
    let place = new_york();
    let run = |bodies: &[&[&str]]| row_in(&alone(bodies), place.context());
    // UTC keys and those of one zone, in either order.
    let want = items(&["0604 1600-1600", "0605 1600-1600"]);
    assert_eq!(run(&[&[utc_key], &[new_york_key]]), want);
    assert_eq!(run(&[&[new_york_key], &[utc_key]]), want);
    // The second override begins on line 7.
    let mixed = fault("Unsupported(MixedTimeBases) at 7");
    for (first, second) in [
        (berlin_key, new_york_key),
        (new_york_key, berlin_key),
        (utc_key, floating_key),
        (floating_key, utc_key),
        (floating_key, new_york_key),
        (floating_key, "RECURRENCE-ID;TZID=x:20240605T120000"),
        ("RECURRENCE-ID;VALUE=DATE:20240604", floating_key),
    ] {
        assert_eq!(run(&[&[first], &[second]]), mixed, "{first} {second}");
        // A cancelled key counts too.
        let cancelled = [first, "STATUS:CANCELLED"];
        let got = run(&[&cancelled, &[second]]);
        assert_eq!(got, fault("Unsupported(MixedTimeBases) at 8"));
    }
    // Every key is read before any DTSTART: the zone is New York.
    let body = [utc_key, "DTSTART;TZID=Europe/Berlin:20240604T200000"];
    let got = run(&[&body, &[new_york_key]]);
    assert_eq!(got, fault("Unsupported(MixedTimeBases) at 3"));
    // A DTSTART of a cancelled override gives no zone and no fault.
    let body = [
        utc_key,
        "DTSTART;TZID=x:20240604T200000",
        "STATUS:CANCELLED",
    ];
    assert_eq!(run(&[&body]), items(&[]));
    let body = [utc_key, "DTSTART;TZID=x:20240604T200000"];
    assert_eq!(run(&[&body]), fault("MissingZone at 3"));
    // The key was in UTC alone, so a DTEND can name the zone by itself.
    let body = [utc_key, "DTEND;NY:20240604T130000"];
    assert_eq!(run(&[&body]), items(&["0604 1600-1700"]));
    let body = [utc_key, "DTSTART:20240604T120000"];
    assert_eq!(run(&[&body]), fault("Unsupported(MixedTimeBases) at 3"));
}

#[test]
fn a_master_in_utc_takes_no_zoned_value() {
    let master = ["DTSTART:20240603T160000Z", "RRULE:FREQ=DAILY;COUNT=2"];
    let key = "RECURRENCE-ID:20240604T160000Z";
    for body in [
        &["RECURRENCE-ID;NY:20240604T120000"][..],
        &[key, "DTSTART;NY:20240604T120000"],
        &[key, "DTEND;NY:20240604T130000"],
        &[key, "DTSTART:20240604T120000"],
    ] {
        let got = row(&series(&master, &[body]));
        assert_eq!(got, fault("Unsupported(MixedTimeBases) at 8"), "{body:?}");
    }
}

#[test]
fn an_end_is_never_before_its_start() {
    // The clock goes back by 30 hours at noon UTC on June 3, from +15 to -15 hours.
    // June 3 13:00Z reads June 2 22:00. A day later is June 3 22:00, which was first
    // read at 07:00Z.
    let change = instant("20240603T120000Z");
    let far = |_: &str| Ok(Zone::table("Far", 15 * 3_600, &[(change, -15 * 3_600)]));
    let period = "RDATE;VALUE=PERIOD:20240603T130000Z/P1D";
    let hour = "RDATE;VALUE=PERIOD:20240603T140000Z/P1DT1H";
    let text = event(&["DTSTART;TZID=Far:20240601T120000", period, hour]);
    let want = items(&["0531 2100-2100", "0603 1300-1300", "0603 1400-1500"]);
    assert_eq!(row_in(&text, context(&far)), want);
}

#[test]
fn days_without_a_master() {
    let rest = ["DTSTART:20240309T180000Z", "DURATION:P1D"];
    // All in UTC: a day of 86,400 seconds. With a key in New York: a day there.
    let body = [&["RECURRENCE-ID:20240309T170000Z"], &rest[..]].concat();
    assert_eq!(row(&alone(&[&body])), items(&["0309 1800-0310 1800"]));
    let body = [&["RECURRENCE-ID;NY:20240309T120000"], &rest[..]].concat();
    assert_eq!(row(&alone(&[&body])), items(&["0309 1800-0310 1700"]));
}

#[test]
fn projection_without_a_master() {
    let text = alone(&[&["RECURRENCE-ID;VALUE=DATE:20240604"]]);
    assert_eq!(row(&text), fault("MissingZone at 3"));
    let got = row_in(&text, new_york().context());
    assert_eq!(got, items(&["0604 0400-0605 0400"]));
    // The value of the key comes before its zone, and the zone before a second key.
    let text = alone(&[&["RECURRENCE-ID:20240604T1200"]]);
    assert_eq!(row(&text), fault("Invalid(DateTimeSyntax) at 5"));
    let key = "RECURRENCE-ID:20240604T120000";
    assert_eq!(row(&alone(&[&[key, key]])), fault("MissingZone at 3"));
}

// ---------------------------------------------------------------- the order of a row

#[test]
fn lines_come_first() {
    for (input, want) in [
        // In every component before the master, in the order of the lines.
        (
            "B: 7 = `DTSTART:x` and 14 = `DTSTART`",
            "Invalid(ContentLine) at 14",
        ),
        (
            "B: 7 = `DTSTART:x` and 15 + `STATUS:a`, `STATUS:b`",
            "Invalid(IcalRepeated) at 17",
        ),
        (
            "B: 9 + `X_A:1` and 12 = `UID:a@example.com`, `X_A:1`",
            "Invalid(ContentLine) at 10",
        ),
        (
            "A: 7 = `DTSTART;X-A:x` and 6 = `BEGIN:X-A`, `Y:<FF>`, `END:X-A`",
            "Invalid(ContentLine) at 7",
        ),
        (
            "A: 7 = `DTSTART;X-A:x` and 9 + `BEGIN:X-A`, `Y:<FF>`, `END:X-A`",
            "Invalid(Parameter) at 7",
        ),
        // Those of an override wait: the first two faults of a line do not.
        (
            "B: 7 = `DTSTART:x` and 14 = `DTSTART:x<01>`",
            "Invalid(DateTimeSyntax) at 4",
        ),
        (
            "B: 7 = `DTSTART:x` and 13 + `SEQUENCE:x<01>`",
            "Invalid(DateTimeSyntax) at 4",
        ),
        (
            "B: 7 = `DTSTART:x` and 13 + `SEQUENCE:x<FF>`",
            "Invalid(ContentLine) at 14",
        ),
        // A missing UID comes after the lines of its component.
        ("A: 5 − and 9 + `Room 4`", "Invalid(ContentLine) at 9"),
        ("A: 5 − and 7 = `DTSTART:x`", "Invalid(IcalUid) at 4"),
        // One line: the control character, the component, the parameters.
        ("A: 8 = `DUE;X-A:x<01>`", "Invalid(ContentLine) at 8"),
        ("A: 8 = `DUE;X-A:x`", "Invalid(Property) at 8"),
        ("A: 5 + `UID;X-A:<01>`", "Invalid(ContentLine) at 6"),
        ("A: 5 + `UID;X-A:`", "Invalid(IcalRepeated) at 6"),
        ("A: 5 = `UID;X-A:`", "Invalid(Parameter) at 5"),
        (
            "A: 9 + `STATUS;VALUE=DATE:x`",
            "Unsupported(ValueType) at 10",
        ),
        ("A: 9 + `RDATE:x<01>`", "Invalid(ContentLine) at 10"),
        // EXRULE is examined like a skipped property.
        ("A: 9 + `EXRULE;\":<01>`", "Unsupported(Property) at 4"),
        ("A: 9 + `EXRULE`", "Invalid(ContentLine) at 10"),
    ] {
        assert_eq!(row(&change(input)), fault(want), "{input}");
    }
}

#[test]
fn a_second_master_comes_after_the_lines_and_before_the_first() {
    let more = "`BEGIN:VEVENT`, `UID:a@example.com`, `DTSTART:x`, `END:VEVENT`";
    let text = change(&format!("A: 7 = `DTSTART:x` and 10 + {more}"));
    assert_eq!(row(&text), fault("Invalid(IcalMaster) at 11"));
    let last = "`BEGIN:VEVENT`, `UID:a@example.com`, `Room 4`, `END:VEVENT`";
    let text = change(&format!("A: 10 + {more}, {last}"));
    assert_eq!(row(&text), fault("Invalid(ContentLine) at 17"));
}

#[test]
fn a_property_past_the_limit_is_not_looked_at() {
    // Line 4,101 is the 4,097th property, of any kind and in any state.
    let more = repeated("X_A", 1);
    for last in ["Room 4", "UID:b<01>", "DTSTART", "X-A:<FF>"] {
        let text = change(&format!(
            "A: 9 + {}, `{last}`",
            repeated("COMMENT:x", 4_091)
        ));
        assert_eq!(row(&text), fault("InputLimit at 4101"), "{last}");
    }
    // Nested lines, BEGIN and END and empty lines do not count.
    let comments = repeated("COMMENT:x", 4_091);
    let text = change(&format!(
        "A: 9 + ``, `BEGIN:X-A`, {more}, `END:X-A`, {comments}"
    ));
    assert_eq!(row(&text), items(JUNE));
    // A UID there is not known.
    let text = change(&format!(
        "A: 5 − and 9 + {}, `UID:a`",
        repeated("COMMENT:x", 4_092)
    ));
    assert_eq!(read_stream(&text).unwrap()[0].uid, None);
    assert_eq!(row(&text), fault("InputLimit at 4101"));
}

// ---------------------------------------------------------------- zones

#[test]
fn bundled_names_are_spelled_exactly() {
    for name in [
        "america/new_york",
        "America/New_York ",
        "Eastern Standard Time",
        "EST5",
    ] {
        assert_eq!(
            iana(name).map(|zone| zone.name),
            Err(Fault::MissingZone),
            "{name}"
        );
    }
    assert_eq!(iana("America/New_York").unwrap().name, "America/New_York");
}

#[test]
fn an_error_of_the_resolver_is_the_error_of_the_row() {
    let bad = |_: &str| Err(Fault::OutOfRange);
    let text = stream(&FILE_A);
    assert_eq!(row_in(&text, context(&bad)), fault("OutOfRange at 4"));
}

#[test]
fn a_definition_in_the_file_is_not_used() {
    let zone = "`BEGIN:VTIMEZONE`, `TZID:Nowhere/Town`, `BEGIN:STANDARD`, \
                `DTSTART:19700101T000000`, `TZOFFSETFROM:+0000`, `TZOFFSETTO:+0000`, \
                `END:STANDARD`, `END:VTIMEZONE`";
    let text = change(&format!("A: 3 + {zone}"));
    assert_eq!(row(&text), items(JUNE));
    let start = "DTSTART;TZID=Nowhere/Town:20240603T120000";
    let text = change(&format!("A: 3 + {zone} and 7 = `{start}` and 8 −"));
    assert_eq!(row(&text), fault("MissingZone at 12"));
}

// ---------------------------------------------------------------- the faults of a rule

fn rule_of(start: &str, rule: &str) -> Built {
    row_in(
        &event(&[start, &format!("RRULE:{rule}")]),
        new_york().context(),
    )
}

const UTC: &str = "DTSTART:20240603T160000Z";
const FLOATING: &str = "DTSTART:20240603T120000";
const DATE: &str = "DTSTART;VALUE=DATE:20240603";

fn rule_faults(start: &str, cases: &[(&str, &str)]) {
    for (rule, want) in cases {
        assert_eq!(rule_of(start, rule), Err(format!("{want} at 3")), "{rule}");
    }
}

/// The rows of the table "RRULE, with a start in UTC", as they stand in the document.
#[test]
fn examples_of_the_faults_of_a_rule() {
    let document = include_str!("../docs/rfc5545.md");
    let (_, table) = document
        .split_once("| RRULE, with a start in UTC | Error |\n|---|---|\n")
        .expect("the table");
    let rows = table.lines().take_while(|line| line.starts_with('|'));
    let rows: Vec<Vec<&str>> = rows.map(|line| line.split('`').collect()).collect();
    assert_eq!(rows.len(), 23);
    for row in rows {
        // `| `, the rule, ` | `, the error and the rest.
        rule_faults(UTC, &[(row[1], row[3])]);
    }
}

#[test]
fn faults_of_the_parts_of_a_rule() {
    rule_faults(
        UTC,
        &[
            // The whole value, before its parts.
            ("X;FREQ=DÄILY", "Invalid(NonAsciiRule)"),
            ("FREQ=DAILY ;X-A=Ä", "Invalid(NonAsciiRule)"),
            // The form.
            ("", "Invalid(RulePart)"),
            ("FREQ=DAILY;", "Invalid(RulePart)"),
            ("FREQ=DAILY;;COUNT=2", "Invalid(RulePart)"),
            ("FREQ", "Invalid(RulePart)"),
            ("=DAILY", "Invalid(EmptyRulePart)"),
            ("FREQ=", "Invalid(EmptyRulePart)"),
            ("X-A=", "Invalid(EmptyRulePart)"),
            ("X-A=1", "Unsupported(RulePart)"),
            ("RSCALE=GREGORIAN;FREQ=x", "Unsupported(RulePart)"),
            // The values.
            ("FREQ=FORTNIGHTLY", "Invalid(Frequency)"),
            ("COUNT=2147483648", "Invalid(PositiveInteger)"),
            ("COUNT=+1", "Invalid(PositiveInteger)"),
            ("COUNT=1=2", "Invalid(PositiveInteger)"),
            ("INTERVAL=0", "Invalid(PositiveInteger)"),
            (
                "INTERVAL=99999999999999999999999",
                "Invalid(PositiveInteger)",
            ),
            ("BYMONTH=+1", "Invalid(SelectorSyntax)"),
            ("BYMONTH=001", "Invalid(SelectorSyntax)"),
            ("BYMONTH=1,", "Invalid(SelectorRange)"),
            ("BYMONTH=13", "Invalid(SelectorRange)"),
            ("BYMONTH=0", "Invalid(SelectorRange)"),
            ("BYMONTHDAY=x", "Invalid(SelectorSyntax)"),
            ("BYMONTHDAY=-32", "Invalid(SelectorRange)"),
            ("BYMONTHDAY=--1", "Invalid(SelectorSyntax)"),
            ("BYWEEKNO=54", "Invalid(SelectorRange)"),
            ("BYDAY=0MO", "Invalid(SelectorRange)"),
            ("BYDAY=-54MO", "Invalid(SelectorRange)"),
            ("BYDAY=+MO", "Invalid(SelectorRange)"),
            ("BYMONTHDAY=-", "Invalid(SelectorRange)"),
            ("BYMONTH=+", "Invalid(SelectorSyntax)"),
            ("BYWEEKNO=+", "Invalid(SelectorRange)"),
            ("BYYEARDAY=+", "Invalid(OrdinalRange)"),
            ("BYSETPOS=-", "Invalid(OrdinalRange)"),
            // An empty item is out of range, but in BYDAY, where the day is missing.
            ("BYMONTHDAY=,1", "Invalid(SelectorRange)"),
            ("BYWEEKNO=1,,2", "Invalid(SelectorRange)"),
            ("BYYEARDAY=1,", "Invalid(OrdinalRange)"),
            ("BYSETPOS=,", "Invalid(OrdinalRange)"),
            ("BYMINUTE=,1", "Invalid(ClockRange)"),
            ("BYSECOND=1,", "Invalid(ClockRange)"),
            ("BYDAY=,MO", "Invalid(Weekday)"),
            // No sign, with a digit or without.
            ("BYHOUR=+", "Invalid(ClockSyntax)"),
            ("BYHOUR=-1", "Invalid(ClockSyntax)"),
            ("BYMINUTE=-", "Invalid(ClockSyntax)"),
            ("BYMINUTE=+0", "Invalid(ClockSyntax)"),
            ("BYSECOND=+", "Invalid(ClockSyntax)"),
            ("BYSECOND=+60", "Invalid(ClockSyntax)"),
            ("BYMONTH=-", "Invalid(SelectorSyntax)"),
            ("COUNT=+2", "Invalid(PositiveInteger)"),
            ("COUNT=-1", "Invalid(PositiveInteger)"),
            ("INTERVAL=+2", "Invalid(PositiveInteger)"),
            ("INTERVAL=1.0", "Invalid(PositiveInteger)"),
            // The items from the left, and the day of one before its number.
            ("BYMONTHDAY=32,x", "Invalid(SelectorRange)"),
            ("BYMONTHDAY=x,32", "Invalid(SelectorSyntax)"),
            ("BYDAY=1XX,0MO", "Invalid(Weekday)"),
            ("BYDAY=0MO,1XX", "Invalid(SelectorRange)"),
            ("BYDAY=xMO,0MO", "Invalid(SelectorSyntax)"),
            ("BYDAY=0XX", "Invalid(Weekday)"),
            ("BYDAY=MON", "Invalid(Weekday)"),
            ("BYSECOND=61,60", "Invalid(ClockRange)"),
            ("BYSECOND=60,x", "Unsupported(LeapSecond)"),
            ("BYDAY=001MO", "Invalid(SelectorSyntax)"),
            ("BYDAY=1XX", "Invalid(Weekday)"),
            ("BYDAY=M", "Invalid(Weekday)"),
            ("BYDAY=MO,", "Invalid(Weekday)"),
            ("BYYEARDAY=367", "Invalid(OrdinalRange)"),
            ("BYYEARDAY=0001", "Invalid(OrdinalSyntax)"),
            ("BYSETPOS=0", "Invalid(OrdinalRange)"),
            ("BYSETPOS=a", "Invalid(OrdinalSyntax)"),
            ("BYHOUR=24", "Invalid(ClockRange)"),
            ("BYHOUR=+1", "Invalid(ClockSyntax)"),
            ("BYHOUR=1,", "Invalid(ClockRange)"),
            ("BYMINUTE=60", "Invalid(ClockRange)"),
            ("BYSECOND=61", "Invalid(ClockRange)"),
            ("BYSECOND=000", "Invalid(ClockSyntax)"),
            ("BYSECOND=60", "Unsupported(LeapSecond)"),
            ("WKST=XX", "Invalid(Weekday)"),
            ("WKST=MON", "Invalid(WeekStart)"),
            ("WKST=1MO", "Invalid(WeekStart)"),
            ("UNTIL=2024", "Invalid(DateTimeSyntax)"),
            ("UNTIL=20240604Z", "Invalid(DateTimeSyntax)"),
            ("UNTIL=2024060x", "Invalid(DateTimeSyntax)"),
            ("UNTIL=20240230", "Invalid(DateOrTime)"),
            ("UNTIL=20240230T000060Z", "Unsupported(LeapSecond)"),
            // The repetition last, whatever the case of the name.
            ("FREQ=DAILY;freq=daily", "Invalid(DuplicateRulePart)"),
            ("COUNT=1;COUNT=0", "Invalid(PositiveInteger)"),
            ("COUNT=1;COUNT=1;X-A=1", "Invalid(DuplicateRulePart)"),
            // A blank anywhere, for an `Invalid` fault of a part alone.
            ("COUNT=0;X- A=1", "Invalid(RuleWhitespace)"),
            ("COUNT=1;COUNT=1;FREQ= DAILY", "Invalid(RuleWhitespace)"),
            ("BYSECOND=60;FREQ= DAILY", "Unsupported(LeapSecond)"),
            ("BYMONTH=13,x;FREQ=DAILY ", "Invalid(RuleWhitespace)"),
            ("BYSECOND=60, 1", "Unsupported(LeapSecond)"),
            ("BYSECOND= 1,60", "Invalid(RuleWhitespace)"),
            ("FREQ=\tDAILY", "Invalid(RuleWhitespace)"),
        ],
    );
}

#[test]
fn refused_combinations_of_a_rule_in_their_order() {
    let bounds = "COUNT=1;UNTIL=20240604T000000Z";
    rule_faults(
        UTC,
        &[
            ("INTERVAL=2;BYSETPOS=1", "Invalid(MissingFrequency)"),
            (
                &format!("FREQ=DAILY;BYSETPOS=1;{bounds}"),
                "Invalid(CountWithUntil)",
            ),
            (
                "FREQ=WEEKLY;BYMONTHDAY=3;BYDAY=1MO",
                "Invalid(WeeklyMonthDay)",
            ),
            (
                "FREQ=WEEKLY;BYDAY=1MO;BYWEEKNO=1",
                "Invalid(OrdinalWeekday)",
            ),
            ("FREQ=DAILY;BYDAY=MO,-1MO", "Invalid(OrdinalWeekday)"),
            (
                "FREQ=YEARLY;BYDAY=1MO;BYWEEKNO=23",
                "Invalid(OrdinalWeekday)",
            ),
            (
                "FREQ=MONTHLY;BYWEEKNO=23;BYYEARDAY=155",
                "Invalid(WeekNumberFrequency)",
            ),
            ("FREQ=DAILY;BYYEARDAY=155", "Invalid(YearDayFrequency)"),
            (
                "FREQ=WEEKLY;BYYEARDAY=155;BYSETPOS=1",
                "Invalid(YearDayFrequency)",
            ),
            ("FREQ=MONTHLY;BYYEARDAY=155", "Invalid(YearDayFrequency)"),
            ("FREQ=DAILY;BYSETPOS=1", "Invalid(PositionAlone)"),
        ],
    );
    // June 3 is day 155 of 2024, and a Monday.
    let one = items(&["0603 1600-1600"]);
    for rule in [
        "FREQ=HOURLY;BYYEARDAY=155;COUNT=1",
        "FREQ=YEARLY;BYDAY=MO;BYWEEKNO=23;COUNT=1",
        "FREQ=DAILY;BYHOUR=16;BYSETPOS=1;COUNT=1",
        "count=01;freq=daily;wkst=su",
    ] {
        assert_eq!(rule_of(UTC, rule), one, "{rule}");
    }
}

#[test]
fn faults_of_a_rule_with_its_start_in_their_order() {
    rule_faults(
        UTC,
        &[
            ("FREQ=WEEKLY;BYDAY=TU;UNTIL=20240601", "Invalid(UntilType)"),
            (
                "FREQ=WEEKLY;BYDAY=TU;UNTIL=20240603T155959Z",
                "Invalid(UntilBeforeStart)",
            ),
            (
                "FREQ=WEEKLY;BYDAY=TU;UNTIL=20240603T160000Z",
                "Unsynchronized",
            ),
        ],
    );
    rule_faults(
        FLOATING,
        &[
            ("FREQ=DAILY;UNTIL=20240603T160000Z", "Invalid(UntilType)"),
            (
                "FREQ=DAILY;UNTIL=20240603T115959",
                "Invalid(UntilBeforeStart)",
            ),
        ],
    );
    rule_faults(
        DATE,
        &[
            ("FREQ=HOURLY;UNTIL=20240602T000000", "Invalid(UntilType)"),
            ("FREQ=HOURLY;UNTIL=20240602", "Invalid(UntilBeforeStart)"),
            (
                "FREQ=HOURLY;BYHOUR=1;BYSETPOS=1",
                "Unsupported(SubdailyDate)",
            ),
            ("FREQ=SECONDLY;BYDAY=TU", "Unsupported(SubdailyDate)"),
            (
                "FREQ=YEARLY;BYHOUR=1;BYSETPOS=2",
                "Invalid(PositionWithoutDate)",
            ),
            ("FREQ=WEEKLY;BYHOUR=1;BYDAY=TU;BYSETPOS=1", "Unsynchronized"),
            ("FREQ=DAILY;BYSECOND=61", "Invalid(ClockRange)"),
        ],
    );
    let two = items(&["0603 0400-0604 0400", "0604 0400-0605 0400"]);
    assert_eq!(rule_of(DATE, "FREQ=DAILY;BYSECOND=60;COUNT=2"), two);
    // Without a DTSTART there is no DATE start.
    let got = row(&event(&["RRULE:FREQ=DAILY;BYSECOND=60"]));
    assert_eq!(got, fault("Unsupported(LeapSecond) at 3"));
}

/// "UNTIL is compared with the first instant that the policy selects for the start".
#[test]
fn an_until_before_a_zoned_start() {
    const BEFORE: &str = "Invalid(UntilBeforeStart) at 3";
    let built = |start: &str, until: &str, policy: Policy, more: &[&str]| {
        let start = format!("DTSTART;NY:{start}");
        let rule = format!("RRULE:FREQ=DAILY;UNTIL={until}");
        let lines = [&[start.as_str(), rule.as_str()], more].concat();
        let place = place("America/New_York", policy);
        row_in(&event(&lines), place.context())
    };
    let with = |gap, fold| Policy { gap, fold };
    let earlier = with(Gap::Forward, Fold::Earlier);
    let later = with(Gap::Forward, Fold::Later);

    // The start exists once, at 16:00Z.
    let noon = "20240603T120000";
    assert_eq!(built(noon, "20240603T155959Z", earlier, &[]), fault(BEFORE));
    let one = items(&["0603 1600-1600"]);
    assert_eq!(built(noon, "20240603T160000Z", earlier, &[]), one);
    let added = ["RDATE;NY:20240605T120000"];
    let got = built(noon, "20240603T155959Z", earlier, &added);
    assert_eq!(got, fault(BEFORE));

    // The start is repeated, at 05:30Z and 06:30Z.
    let night = "20241103T013000";
    let first = items(&["1103 0530-0530"]);
    let second = items(&["1103 0630-0630"]);
    let two = items(&["1103 0530-0530", "1103 0630-0630"]);
    for (until, policy, want) in [
        ("20241103T052959Z", earlier, fault(BEFORE)),
        ("20241103T053000Z", earlier, first.clone()),
        ("20241103T052959Z", BOTH, fault(BEFORE)),
        ("20241103T053000Z", BOTH, first),
        ("20241103T063000Z", BOTH, two),
        ("20241103T062959Z", later, fault(BEFORE)),
        ("20241103T063000Z", later, second),
        // No instant is selected, so nothing is compared.
        ("20241103T052959Z", SKIP, items(&[])),
        ("20241104T063000Z", SKIP, items(&["1104 0630-0630"])),
    ] {
        let got = built(night, until, policy, &[]);
        assert_eq!(got, want, "{until} {policy:?}");
    }

    // The start is missing. The offset before the gap gives 07:30Z.
    let gap = "20240310T023000";
    for (until, policy, want) in [
        ("20240310T060000Z", SKIP, items(&[])),
        ("20240310T072959Z", earlier, fault(BEFORE)),
        ("20240310T073000Z", earlier, items(&["0310 0730-0730"])),
        ("20240310T060000Z", REJECT, fault("MissingTime at 3")),
    ] {
        assert_eq!(built(gap, until, policy, &[]), want, "{until} {policy:?}");
    }

    // After the labels of EXDATE and RDATE, and before that of DTEND.
    let (evening, until) = ("20240309T220000", "20240308T000000Z");
    for (line, want) in [
        ("EXDATE;NY:20240310T023000", "MissingTime at 3"),
        ("RDATE;NY:20240310T023000", "MissingTime at 3"),
        ("DTEND;NY:20240310T023000", BEFORE),
    ] {
        let got = built(evening, until, REJECT, &[line]);
        assert_eq!(got, fault(want), "{line}");
    }

    // A start that the rule does not generate comes before the zone, and the zone
    // before the comparison. June 3 is a Monday.
    for (zone, rule, want) in [
        (
            "America/New_York",
            "FREQ=WEEKLY;BYDAY=TU",
            "Unsynchronized at 3",
        ),
        (
            "Nowhere/Town",
            "FREQ=WEEKLY;BYDAY=TU",
            "Unsynchronized at 3",
        ),
        ("Nowhere/Town", "FREQ=WEEKLY;BYDAY=MO", "MissingZone at 3"),
        ("America/New_York", "FREQ=WEEKLY;BYDAY=MO", BEFORE),
    ] {
        let start = format!("DTSTART;TZID={zone}:20240603T120000");
        let got = rule_of(&start, &format!("{rule};UNTIL=20240602T160000Z"));
        assert_eq!(got, fault(want), "{zone} {rule}");
    }
}

#[test]
fn an_until_is_inclusive() {
    let three = items(&["0603 1600-1600", "0604 1600-1600", "0605 1600-1600"]);
    let two = items(&["0603 1600-1600", "0604 1600-1600"]);
    // Noon in New York for the floating and the zoned start.
    for (start, at, before) in [
        (UTC, "20240605T160000Z", "20240605T155959Z"),
        (FLOATING, "20240605T120000", "20240605T115959"),
        (
            "DTSTART;NY:20240603T120000",
            "20240605T160000Z",
            "20240605T155959Z",
        ),
    ] {
        assert_eq!(rule_of(start, &format!("FREQ=DAILY;UNTIL={at}")), three);
        assert_eq!(rule_of(start, &format!("FREQ=DAILY;UNTIL={before}")), two);
    }
    let days = [
        "0603 0400-0604 0400",
        "0604 0400-0605 0400",
        "0605 0400-0606 0400",
    ];
    let days = days.map(String::from).to_vec();
    assert_eq!(rule_of(DATE, "FREQ=DAILY;UNTIL=20240605"), Ok(days.clone()));
    assert_eq!(
        rule_of(DATE, "FREQ=DAILY;UNTIL=20240604"),
        Ok(days[..2].to_vec())
    );
}

#[test]
fn the_start_of_a_period_is_read_before_its_end() {
    for (period, want) in [
        // Without a `/` nothing is read.
        ("20240604T160060Z", "Invalid"),
        ("20240604T160060Z/PT0S", "Unsupported(LeapSecond)"),
        ("20240604T160060Z/20240604", "Unsupported(LeapSecond)"),
        ("20240604T1600Z/20240604T160060Z", "Invalid"),
        (
            "20240604T160000Z/20240604T170060Z",
            "Unsupported(LeapSecond)",
        ),
        (
            "20240604T160060Z/20240604T170060Z",
            "Unsupported(LeapSecond)",
        ),
    ] {
        let line = format!("RDATE;VALUE=PERIOD:{period}");
        let got = row(&event(&[UTC, &line]));
        assert_eq!(got, Err(format!("{want} at 3")), "{period}");
    }
}

// ---------------------------------------------------------------- at the end of a query

#[test]
fn a_date_end_of_an_override_is_not_resolved() {
    // Havana has no midnight on March 10, 2024. Its offset before is -05:00.
    let place = place("America/Havana", REJECT);
    let master = ["DTSTART;VALUE=DATE:20240301", "RRULE:FREQ=WEEKLY;COUNT=2"];
    let body = [
        "RECURRENCE-ID;VALUE=DATE:20240308",
        "DTEND;VALUE=DATE:20240310",
    ];
    let want = items(&["0301 0500-0302 0500", "0308 0500-0310 0500"]);
    assert_eq!(row_in(&series(&master, &[&body]), place.context()), want);
    // Its DTSTART is.
    let body = [
        "RECURRENCE-ID;VALUE=DATE:20240308",
        "DTSTART;VALUE=DATE:20240310",
    ];
    let got = row_in(&series(&master, &[&body]), place.context());
    assert_eq!(got, fault("MissingTime at 8"));
}

#[test]
fn a_label_with_one_instant_after_the_last_second() {
    let change = instant("99991231T233000Z");
    let end = |_: &str| Ok(Zone::table("End", 0, &[(change, -2 * 3_600)]));
    let context = Context {
        zones: &end,
        projection: None,
        policy: BOTH,
    };
    let build = |text: &[u8]| read_stream(text).unwrap()[0].compile(context);
    let master = [
        "DTSTART;TZID=End:99991230T230000",
        "RRULE:FREQ=DAILY;COUNT=2",
    ];
    let starts = |text: &[u8], through: &str| {
        let items = build(text).unwrap().items(instant(through));
        items.map(|items| items.iter().map(|item| item.start).collect::<Vec<_>>())
    };
    let first = instant("99991230T230000Z");
    let text = event(&master);
    assert_eq!(starts(&text, "99991231T210000Z"), Ok(vec![first]));
    assert_eq!(starts(&text, "99991231T225959Z"), Ok(vec![first]));
    assert_eq!(starts(&text, "99991231T230000Z"), Err(Fault::OutOfRange));
    // An override takes the first instant alone.
    let body = [
        "RECURRENCE-ID;TZID=End:99991230T230000",
        "DTSTART;TZID=End:99991231T230000",
    ];
    let text = series(&master, &[&body]);
    let moved = instant("99991231T230000Z");
    assert_eq!(starts(&text, "99991231T210000Z"), Ok(vec![moved]));
    // DTSTART, RDATE and EXDATE fail where the master is compiled.
    let late = "TZID=End:99991231T230000";
    for lines in [
        vec![format!("DTSTART;{late}")],
        vec![master[0].into(), format!("RDATE;{late}")],
        vec![master[0].into(), format!("EXDATE;{late}")],
    ] {
        let lines: Vec<&str> = lines.iter().map(String::as_str).collect();
        let error = build(&event(&lines)).err().map(said);
        assert_eq!(error, Some("OutOfRange at 3".into()), "{lines:?}");
    }
}

#[test]
fn a_rejected_label_fails_the_queries_that_it_can_change() {
    // March 10 02:30 is missing: 06:30Z with the later offset, 07:30Z with the earlier.
    let place = place("America/New_York", REJECT);
    let text = event(&["DTSTART;NY:20240308T023000", "RRULE:FREQ=DAILY;COUNT=5"]);
    let row = &read_stream(&text).unwrap()[0];
    let series = row.compile(place.context()).unwrap();
    let found = series.items(instant("20240310T062959Z")).unwrap();
    assert_eq!(found.len(), 2);
    let found = series.items(instant("20240310T063000Z"));
    assert_eq!(found, Err(Fault::MissingTime));
}

// ---------------------------------------------------------------- the model of a series

/// The date `day` at `hour` in one of the four bases.
fn written(basis: &str, day: u32, hour: u32) -> String {
    match basis {
        "zoned" => format!(";TZID=America/New_York:202403{day:02}T{hour:02}3000"),
        "utc" => format!(":202403{day:02}T{hour:02}3000Z"),
        "floating" => format!(":202403{day:02}T{hour:02}3000"),
        _ => format!(";VALUE=DATE:202403{day:02}"),
    }
}

/// `design/series_reference.rs` was written from the same profile by another author
/// and shares the expansion of a master. It has no periods, and no RDATE or EXDATE in
/// UTC on a zoned start.
#[test]
fn the_other_model_of_a_series_agrees() {
    use series_reference as other;
    let (mut built_both, mut refused, mut compared) = (0, 0, 0);
    for basis in ["zoned", "utc", "floating", "date"] {
        let at = |day, hour| written(basis, day, hour);
        let key = |day| format!("RECURRENCE-ID{}", at(day, 2));
        let range = |day| format!("RECURRENCE-ID;RANGE=THISANDFUTURE{}", at(day, 2));
        let start = |day, hour| format!("DTSTART{}", at(day, hour));
        let end = |day, hour| format!("DTEND{}", at(day, hour));
        let own = |lines: &[&str]| lines.iter().map(|l| l.to_string()).collect::<Vec<_>>();
        let of = |lines: &[String]| lines.to_vec();
        // Around March 10, when 02:30 is missing in New York.
        let masters = [
            None,
            Some(vec![start(8, 2), "RRULE:FREQ=DAILY;COUNT=6".into()]),
            Some(vec![
                start(8, 2),
                end(9, 3),
                "RRULE:FREQ=DAILY;COUNT=5".into(),
            ]),
            Some(vec![
                start(7, 2),
                "DURATION:P1D".into(),
                "RRULE:FREQ=WEEKLY;UNTIL=20240328T233000Z".replace(
                    "20240328T233000Z",
                    match basis {
                        "floating" => "20240328T233000",
                        "date" => "20240328",
                        _ => "20240328T233000Z",
                    },
                ),
                format!("RDATE{}", at(9, 2)),
                format!("EXDATE{}", at(14, 2)),
            ]),
        ];
        let bodies = [
            of(&[key(9)]),
            of(&[key(9), start(10, 2)]),
            of(&[key(9), start(9, 5), end(10, 6)]),
            of(&[
                key(9),
                start(11, 2),
                "DURATION:P2D".into(),
                "SEQUENCE:1".into(),
            ]),
            of(&[
                key(9),
                "STATUS:CANCELLED".into(),
                "DTSTAMP:20240301T000000Z".into(),
            ]),
            of(&[key(10), end(12, 3)]),
            of(&[key(20), start(21, 1)]),
            of(&[range(9), start(10, 3), "DURATION:P1D".into()]),
            of(&[range(11), start(9, 1)]),
            of(&[range(10), "STATUS:CANCELLED".into()]),
            of(&[range(12)]),
            // Refused.
            of(&[key(9), start(9, 5), end(8, 2)]),
            of(&[key(9), "DURATION:PT1H".into(), end(10, 2)]),
            of(&[key(9), "RRULE:FREQ=DAILY".into()]),
            own(&["RECURRENCE-ID:20240309T073000Z", "DTSTART:20240309T120000Z"]),
            own(&[
                "RECURRENCE-ID:20240309T073000Z",
                "DTSTART;TZID=America/New_York:20240309T120000",
                "DTEND:20240309T190000Z",
            ]),
        ];
        let mut lists: Vec<Vec<&Vec<String>>> = vec![vec![]];
        for one in &bodies {
            lists.push(vec![one]);
            lists.extend(bodies.iter().map(|two| vec![one, two]));
        }
        for master in &masters {
            for list in &lists {
                if master.is_none() && list.is_empty() {
                    continue;
                }
                let all: Vec<Vec<String>> = master
                    .iter()
                    .cloned()
                    .chain(list.iter().map(|l| l.to_vec()))
                    .collect();
                let all: Vec<Vec<&str>> = all
                    .iter()
                    .map(|c| c.iter().map(String::as_str).collect())
                    .collect();
                let events: Vec<(&str, &[&str])> = all.iter().map(|c| ("VEVENT", &c[..])).collect();
                let text = object(&events);
                let row = &read_stream(&text).unwrap()[0];
                let texts: Vec<String> = list.iter().map(|lines| lines.join("\n")).collect();
                for (gap, fold, gap2, fold2) in [
                    (
                        Gap::Forward,
                        Fold::Earlier,
                        other::Gap::Forward,
                        other::Fold::Earlier,
                    ),
                    (Gap::Skip, Fold::Both, other::Gap::Skip, other::Fold::Both),
                    (
                        Gap::Backward,
                        Fold::Later,
                        other::Gap::Backward,
                        other::Fold::Later,
                    ),
                    (
                        Gap::Reject,
                        Fold::Reject,
                        other::Gap::Reject,
                        other::Fold::Reject,
                    ),
                ] {
                    let place = place("America/New_York", Policy { gap, fold });
                    let mine = row.compile(place.context());
                    let zone = other_zone(basis == "utc" && master.is_some());
                    let master = master.as_ref().map(|lines| other::Master {
                        fragment: lines.join("\n"),
                        attached: None,
                        cancelled: false,
                    });
                    let overrides: Vec<_> = texts
                        .iter()
                        .map(|t| other::Override::read(t).unwrap())
                        .collect();
                    let policy = other::Policy {
                        gap: gap2,
                        fold: fold2,
                    };
                    let theirs = other::Series::build(master, &overrides, zone, policy);
                    let what = format!("{} {gap:?}", String::from_utf8_lossy(&text));
                    let (mine, theirs) = match (mine, theirs) {
                        (Ok(mine), Ok(theirs)) => (mine, theirs),
                        (Err(mine), Err(theirs)) => {
                            let mine = name_of(mine.fault);
                            let mine = match mine.split_once('(') {
                                Some(("Invalid", _)) => "Invalid".to_string(),
                                _ => mine,
                            };
                            let theirs = match theirs {
                                other::Fault::Property => "Unsupported(Property)".into(),
                                other::Fault::MixedTimeBases => {
                                    "Unsupported(MixedTimeBases)".into()
                                }
                                fault => format!("{fault:?}"),
                            };
                            assert_eq!(mine, theirs, "{what}");
                            refused += 1;
                            continue;
                        }
                        (mine, theirs) => panic!("{what}: {:?} {:?}", mine.err(), theirs.err()),
                    };
                    built_both += 1;
                    if matches!(gap, Gap::Reject) {
                        continue;
                    }
                    let until = instant("20240401T000000Z");
                    let mine = mine.items(until).unwrap();
                    let mine = mine.iter().map(|i| (i.start, i.key, i.end));
                    let theirs = theirs.items(until);
                    let theirs: Vec<_> = theirs.iter().map(|i| (i.start, i.key, i.end)).collect();
                    assert_eq!(mine.collect::<Vec<_>>(), theirs, "{what}");
                    compared += theirs.len();
                }
            }
        }
    }
    assert!(built_both > 1_000 && refused > 1_000 && compared > 10_000);
}

/// The zone that a caller gives to the other model: UTC for a master in UTC.
fn other_zone(utc: bool) -> &'static series_reference::Zone {
    static ZONES: OnceLock<[series_reference::Zone; 2]> = OnceLock::new();
    let load = || {
        use series_reference::Zone;
        [Zone::load("America/New_York"), Zone::utc()]
    };
    &ZONES.get_or_init(load)[usize::from(utc)]
}

// ---------------------------------------------------------------- damaged files

#[test]
fn a_damaged_file_gives_an_answer() {
    let whole =
        change("B: 13 + `SEQUENCE:1` and 9 + `BEGIN:VALARM`, `X-A;B=\"c\":d`, `END:VALARM`");
    let mut answers = BTreeMap::new();
    for at in 0..whole.len() {
        for octet in *b"\0\n\r\t \":;,=0Z\xff" {
            let mut text = whole.clone();
            text[at] = octet;
            let found = rows(&text);
            if let Ok(rows) = &found {
                assert!(!rows.is_empty() && rows.windows(2).all(|two| two[0].0 < two[1].0));
            }
            *answers.entry(found.is_ok()).or_insert(0) += 1;
        }
    }
    // Both kinds of answer are common.
    assert!(
        answers[&true] > 1_000 && answers[&false] > 1_000,
        "{answers:?}"
    );
}
