#![cfg(feature = "recurrence")]
//! Lengths and ends, from "Event ends and durations" in docs/rfc5545.md. Each
//! row of its example tables is one test. Every expected value comes from the
//! profile or is derived by hand from the offsets below.
use occura::recurrence::cron::{Cron, Dialect};
use occura::recurrence::temporal::{Interval, Spec};
use occura::recurrence::*;

const WORK: usize = 100_000;
const HOUR: i32 = 3600;
const LAST: &str = "99991231T235959Z";

fn at(text: &str) -> Instant {
    text.parse().unwrap()
}
fn table(name: &str, initial: i32, changes: &[(&str, i32)]) -> Zone {
    let changes: Vec<_> = changes
        .iter()
        .map(|&(t, offset)| Transition { at: at(t), offset })
        .collect();
    Zone::new(name, "hand", initial, &changes).unwrap()
}
/// The zone from the changes that the profile states and, with the bundled
/// data, also from that.
fn zones(name: &str) -> Vec<Zone> {
    let by_hand = match name {
        "America/New_York" => table(
            name,
            -5 * HOUR,
            &[
                ("20240310T070000Z", -4 * HOUR),
                ("20241103T060000Z", -5 * HOUR),
            ],
        ),
        "America/Havana" => table(
            name,
            -5 * HOUR,
            &[
                ("20240310T050000Z", -4 * HOUR),
                ("20241103T050000Z", -5 * HOUR),
            ],
        ),
        "Pacific/Apia" => table(name, -10 * HOUR, &[("20111230T100000Z", 14 * HOUR)]),
        "Europe/London" => table(name, 0, &[("20240331T010000Z", HOUR)]),
        _ => panic!("{name}"),
    };
    vec![
        by_hand,
        #[cfg(feature = "iana")]
        IanaZone::load(name).unwrap().as_zone(),
    ]
}
fn gap(gap: Gap) -> Policy {
    Policy {
        gap,
        ..PRE_TRANSITION
    }
}
fn overlap(overlap: Overlap) -> Policy {
    Policy {
        overlap,
        ..PRE_TRANSITION
    }
}
fn starts(plan: &Plan) -> Vec<Instant> {
    let page = plan.between(at("00010101T000000Z")..at(LAST), Limits::default());
    let page = page.unwrap();
    assert_eq!(page.more, None);
    page.items
}
/// All occurrences of a plan, each as a start and its end.
fn spans(plan: &Plan) -> Vec<(Instant, Instant)> {
    let end = |s| plan.end_of(s, WORK).unwrap().unwrap();
    starts(plan).into_iter().map(|s| (s, end(s))).collect()
}
fn pairs(expected: &[(&str, &str)]) -> Vec<(Instant, Instant)> {
    expected.iter().map(|&(s, e)| (at(s), at(e))).collect()
}
#[track_caller]
fn assert_spans(zone: &str, policy: Policy, text: &str, expected: &[(&str, &str)]) {
    for zone in zones(zone) {
        let schedule = Schedule::parse(text).expect(text);
        let plan = schedule.compile_in(zone, policy).expect(text);
        assert_eq!(spans(&plan), pairs(expected), "{text}");
    }
}
#[track_caller]
fn assert_refused(zone: &str, policy: Policy, text: &str, error: Error) {
    for zone in zones(zone) {
        let schedule = Schedule::parse(text).expect(text);
        let refused = schedule.compile_in(zone, policy).map(|_| ());
        assert_eq!(refused, Err(error.clone()), "{text}");
    }
}
fn refusal(text: &str) -> Error {
    Schedule::parse(text).map(|_| ()).expect_err(text)
}
fn new_york(start: &str, end: &str, rest: &str) -> String {
    let end = match end {
        "" => String::new(),
        end if end.starts_with('P') => format!("DURATION:{end}\n"),
        end => format!("DTEND;TZID=America/New_York:{end}\n"),
    };
    format!("DTSTART;TZID=America/New_York:{start}\n{end}{rest}")
}

/// One test for each row of a table.
macro_rules! rows {
    ($check:ident: $($name:ident($($value:expr),* $(,)?);)*) => {
        $(#[test] fn $name() { $check($($value),*) })*
    };
}

// ---- One day at noon ----

/// The day of DTSTART, the day after it, then the start and the end of the
/// row with DTEND one day later and with DURATION:P1D.
fn noon(first: &str, second: &str, start: &str, exact: &str, nominal: &str) {
    let rule = "RRULE:FREQ=DAILY;COUNT=3";
    let first = format!("{first}T120000");
    for (length, end) in [(format!("{second}T120000"), exact), ("P1D".into(), nominal)] {
        let text = new_york(&first, &length, rule);
        for zone in zones("America/New_York") {
            let schedule = Schedule::parse(&text).unwrap();
            let plan = schedule.compile_in(zone, PRE_TRANSITION).unwrap();
            assert_eq!(starts(&plan).len(), 3);
            assert_eq!(plan.end_of(at(start), WORK), Ok(Some(at(end))), "{text}");
        }
    }
}
rows! { noon:
    noon_mar_8("20240308", "20240309", "20240308T170000Z", "20240309T170000Z", "20240309T170000Z");
    noon_mar_9("20240308", "20240309", "20240309T170000Z", "20240310T170000Z", "20240310T160000Z");
    noon_mar_10("20240308", "20240309", "20240310T160000Z", "20240311T160000Z", "20240311T160000Z");
    noon_nov_1("20241101", "20241102", "20241101T160000Z", "20241102T160000Z", "20241102T160000Z");
    noon_nov_2("20241101", "20241102", "20241102T160000Z", "20241103T160000Z", "20241103T170000Z");
    noon_nov_3("20241101", "20241102", "20241103T170000Z", "20241104T170000Z", "20241104T170000Z");
}

// ---- Overnight ----

fn overnight(first: &str, end: &str, row: (&str, &str)) {
    let text = new_york(first, end, "RRULE:FREQ=DAILY;COUNT=3");
    for zone in zones("America/New_York") {
        let schedule = Schedule::parse(&text).unwrap();
        let plan = schedule.compile_in(zone, PRE_TRANSITION).unwrap();
        assert_eq!(starts(&plan).len(), 3);
        assert_eq!(plan.end_of(at(row.0), WORK), Ok(Some(at(row.1))), "{text}");
    }
}
/// With DTEND and with the DURATION of ten hours.
fn ten_hours(start: &str, end: &str) {
    for length in ["20240309T080000", "PT10H"] {
        overnight("20240308T220000", length, (start, end));
    }
}
rows! { ten_hours:
    overnight_mar_8("20240309T030000Z", "20240309T130000Z");
    overnight_mar_9("20240310T030000Z", "20240310T130000Z");
    overnight_mar_10("20240311T020000Z", "20240311T120000Z");
}
#[test]
fn overnight_measured_across_the_change() {
    for row in [
        ("20240310T030000Z", "20240310T120000Z"),
        ("20240311T020000Z", "20240311T110000Z"),
    ] {
        overnight("20240309T220000", "20240310T080000", row);
    }
}

// ---- Single events ----

fn single(start: &str, end: &str, policy: Policy, expected: &[(&str, &str)]) {
    assert_spans(
        "America/New_York",
        policy,
        &new_york(start, end, ""),
        expected,
    );
}
fn single_refused(start: &str, end: &str, policy: Policy, error: Error) {
    let text = new_york(start, end, "");
    assert_refused("America/New_York", policy, &text, error);
}
const MAR_9: &str = "20240309T023000";
const NOV_2: &str = "20241102T013000";
rows! { single:
    single_days_before_hours("20241102T003000", "P1DT2H", PRE_TRANSITION,
        &[("20241102T043000Z", "20241103T063000Z")]);
    single_end_in_gap(MAR_9, "P1D", PRE_TRANSITION, &[("20240309T073000Z", "20240310T073000Z")]);
    single_end_in_gap_backward(MAR_9, "P1D", gap(Gap::ShiftBackward),
        &[("20240309T073000Z", "20240310T063000Z")]);
    single_end_in_gap_transition(MAR_9, "P1D", gap(Gap::Transition),
        &[("20240309T073000Z", "20240310T070000Z")]);
    single_end_in_gap_skip(MAR_9, "P1D", gap(Gap::Skip),
        &[("20240309T073000Z", "20240310T073000Z")]);
    single_end_in_gap_error(MAR_9, "P1D", gap(Gap::Error),
        &[("20240309T073000Z", "20240310T073000Z")]);
    single_end_in_overlap(NOV_2, "P1D", PRE_TRANSITION,
        &[("20241102T053000Z", "20241103T053000Z")]);
    single_end_in_overlap_later(NOV_2, "P1D", overlap(Overlap::Later),
        &[("20241102T053000Z", "20241103T063000Z")]);
    single_end_in_overlap_skip(NOV_2, "P1D", overlap(Overlap::Skip),
        &[("20241102T053000Z", "20241103T053000Z")]);
    single_end_in_overlap_both(NOV_2, "P1D", overlap(Overlap::Both),
        &[("20241102T053000Z", "20241103T053000Z")]);
    single_end_in_overlap_error(NOV_2, "P1D", overlap(Overlap::Error),
        &[("20241102T053000Z", "20241103T053000Z")]);
    single_start_in_gap("20240310T023000", "P1D", PRE_TRANSITION,
        &[("20240310T073000Z", "20240311T073000Z")]);
    single_written_end_in_gap("20240309T220000", "20240310T023000", PRE_TRANSITION,
        &[("20240310T030000Z", "20240310T073000Z")]);
    single_both_ends_moved("20240310T023000", "20240310T034500", PRE_TRANSITION,
        &[("20240310T073000Z", "20240310T074500Z")]);
    single_hour_in_both_passes("20241103T013000", "PT30M", LITERAL_CLOCK,
        &[("20241103T053000Z", "20241103T060000Z"), ("20241103T063000Z", "20241103T070000Z")]);
    single_day_from_both_passes("20241103T013000", "P1D", LITERAL_CLOCK,
        &[("20241103T053000Z", "20241104T063000Z"), ("20241103T063000Z", "20241104T063000Z")]);
    single_written_end_from_both_passes("20241103T013000", "20241103T023000", LITERAL_CLOCK,
        &[("20241103T053000Z", "20241103T073000Z"), ("20241103T063000Z", "20241103T083000Z")]);
    single_without_end("20241103T013000", "", PRE_TRANSITION,
        &[("20241103T053000Z", "20241103T053000Z")]);
}
rows! { single_refused:
    single_written_end_in_gap_error("20240309T220000", "20240310T023000", gap(Gap::Error),
        Error::MissingTime);
    single_written_end_in_overlap_error("20241102T220000", "20241103T013000",
        overlap(Overlap::Error), Error::RepeatedTime);
    single_end_before_moved_start("20240310T023000", "20240310T031500", PRE_TRANSITION,
        Error::Invalid(Reason::EndNotLater));
    single_end_label_before_start("20241103T014500", "20241103T011500", PRE_TRANSITION,
        Error::Invalid(Reason::EndNotLater));
    // The text of the profile: 01:45 is 06:45Z and 02:30 shifts back to 06:30Z.
    single_end_shifted_before_start("20240310T014500", "20240310T023000",
        gap(Gap::ShiftBackward), Error::Invalid(Reason::EndNotLater));
}

#[test]
fn ends_out_of_order() {
    let rdate = "RDATE;TZID=America/New_York:20241103T015000";
    assert_spans(
        "America/New_York",
        LITERAL_CLOCK,
        &new_york("20241103T011000", "P1D", rdate),
        &[
            ("20241103T051000Z", "20241104T061000Z"),
            ("20241103T055000Z", "20241104T065000Z"),
            ("20241103T061000Z", "20241104T061000Z"),
            ("20241103T065000Z", "20241104T065000Z"),
        ],
    );
}

// ---- All-day events ----

/// Without an end, with DURATION:P1D and with a DTEND one date later.
fn all_day(first: &str, second: &str, start: &str, end: &str) {
    for length in [
        String::new(),
        "DURATION:P1D\n".into(),
        format!("DTEND;VALUE=DATE:{second}\n"),
    ] {
        let text = format!("DTSTART;VALUE=DATE:{first}\n{length}RRULE:FREQ=DAILY;COUNT=3");
        for zone in zones("America/New_York") {
            let schedule = Schedule::parse(&text).unwrap();
            let plan = schedule.compile_in(zone, PRE_TRANSITION).unwrap();
            assert_eq!(starts(&plan).len(), 3);
            assert_eq!(plan.end_of(at(start), WORK), Ok(Some(at(end))), "{text}");
        }
    }
}
rows! { all_day:
    all_day_mar_9("20240309", "20240310", "20240309T050000Z", "20240310T050000Z");
    all_day_mar_10("20240309", "20240310", "20240310T050000Z", "20240311T040000Z");
    all_day_mar_11("20240309", "20240310", "20240311T040000Z", "20240312T040000Z");
    all_day_nov_2("20241102", "20241103", "20241102T040000Z", "20241103T040000Z");
    all_day_nov_3("20241102", "20241103", "20241103T040000Z", "20241104T050000Z");
    all_day_nov_4("20241102", "20241103", "20241104T050000Z", "20241105T050000Z");
}
#[test]
fn all_day_for_two_days() {
    assert_spans(
        "America/New_York",
        PRE_TRANSITION,
        "DTSTART;VALUE=DATE:20240309\nDTEND;VALUE=DATE:20240311\nRRULE:FREQ=WEEKLY;COUNT=2",
        &[
            ("20240309T050000Z", "20240311T040000Z"),
            ("20240316T040000Z", "20240318T040000Z"),
        ],
    );
}

fn midnight(zone: &str, date: &str, policy: Policy, start: &str, end: &str) {
    for length in ["", "DURATION:P1D"] {
        let text = format!("DTSTART;VALUE=DATE:{date}\n{length}");
        assert_spans(zone, policy, &text, &[(start, end)]);
    }
}
const HAVANA: &str = "America/Havana";
const APIA: &str = "Pacific/Apia";
rows! { midnight:
    midnight_havana_mar_9(HAVANA, "20240309", PRE_TRANSITION,
        "20240309T050000Z", "20240310T050000Z");
    midnight_havana_mar_10(HAVANA, "20240310", PRE_TRANSITION,
        "20240310T050000Z", "20240311T040000Z");
    midnight_havana_mar_9_backward(HAVANA, "20240309", gap(Gap::ShiftBackward),
        "20240309T050000Z", "20240310T040000Z");
    midnight_havana_mar_10_backward(HAVANA, "20240310", gap(Gap::ShiftBackward),
        "20240310T040000Z", "20240311T040000Z");
    midnight_havana_nov_2(HAVANA, "20241102", PRE_TRANSITION,
        "20241102T040000Z", "20241103T040000Z");
    midnight_havana_nov_2_later(HAVANA, "20241102", overlap(Overlap::Later),
        "20241102T040000Z", "20241103T050000Z");
    midnight_havana_nov_3(HAVANA, "20241103", PRE_TRANSITION,
        "20241103T040000Z", "20241104T050000Z");
    midnight_havana_nov_3_later(HAVANA, "20241103", overlap(Overlap::Later),
        "20241103T050000Z", "20241104T050000Z");
    midnight_apia_dec_29(APIA, "20111229", PRE_TRANSITION,
        "20111229T100000Z", "20111230T100000Z");
}
#[test]
fn midnight_apia_dec_30_and_31() {
    assert_spans(
        APIA,
        PRE_TRANSITION,
        "DTSTART;VALUE=DATE:20111230\nRDATE;VALUE=DATE:20111231",
        &[("20111230T100000Z", "20111231T100000Z")],
    );
}

// ---- Other formats and sets ----

#[test]
fn attached_to_kubernetes_cron() {
    let cron = Cron::parse(Dialect::Kubernetes, "0 0 * * *").unwrap();
    let start = at("20241103T040000Z");
    for zone in zones("America/New_York") {
        let plan = cron.compile_in(zone, None).unwrap();
        for (length, end) in [
            (Length::nominal(1, 0), "20241104T050000Z"),
            (Length::exact(86_400), "20241104T040000Z"),
        ] {
            let plan = plan.clone().lasting(length).unwrap();
            assert_eq!(plan.end_of(start, WORK), Ok(Some(at(end))));
        }
        // Without a length it has zero-length occurrences.
        assert_eq!(plan.end_of(start, WORK), Ok(Some(start)));
    }
}

fn mornings(rest: &str) -> Plan {
    let text = format!("DTSTART:20250101T090000Z\n{rest}\nRRULE:FREQ=DAILY;COUNT=3");
    Schedule::parse(&text).unwrap().compile().unwrap()
}
#[test]
fn an_exdate_removes_by_start_alone() {
    let jan_2_and_3 = [
        ("20250102T090000Z", "20250102T100000Z"),
        ("20250103T090000Z", "20250103T100000Z"),
    ];
    let plan = mornings("DURATION:PT1H\nEXDATE:20250101T090000Z");
    assert_eq!(spans(&plan), pairs(&jan_2_and_3));
    assert_eq!(plan.end_of(at("20250101T090000Z"), WORK), Ok(None));

    let inside = mornings("DURATION:PT1H\nEXDATE:20250101T093000Z");
    let first = ("20250101T090000Z", "20250101T100000Z");
    let all = [&[first][..], &jan_2_and_3].concat();
    assert_eq!(spans(&inside), pairs(&all));
}
/// The ends of a set belong to the overlap query. Its starts and the ends of
/// its members, of which the latest counts, are here.
#[test]
fn a_set_with_two_lengths_has_three_starts() {
    let short = mornings("DURATION:PT1H");
    let long = mornings("DURATION:PT3H");
    let set = RecurrenceSet::new()
        .include(short.clone())
        .include(long.clone());
    let window = at("20250101T000000Z")..at("20250105T000000Z");
    let page = set.between(window, Limits::default()).unwrap();
    let days = ["20250101", "20250102", "20250103"];
    assert_eq!(page.items, days.map(|day| at(&format!("{day}T090000Z"))));
    for (start, day) in page.items.into_iter().zip(days) {
        let ends = [&short, &long].map(|plan| plan.end_of(start, WORK).unwrap());
        assert_eq!(
            ends.into_iter().max(),
            Some(Some(at(&format!("{day}T120000Z"))))
        );
    }
}

// ---- Reading DTEND and DURATION ----

const UTC: &str = "DTSTART:20240308T120000Z";
const DATE: &str = "DTSTART;VALUE=DATE:20240308";

#[test]
fn duration_values() {
    // 15 days, 5 hours and 20 seconds from March 8 at 12:00 is March 23 at
    // 17:00:20. Seven weeks are 49 days: 23 to March 31, then April 26.
    for (value, end) in [
        ("P7W", "20240426T120000Z"),
        ("P15DT5H0M20S", "20240323T170020Z"),
        ("PT90M", "20240308T133000Z"),
        ("+P1D", "20240309T120000Z"),
        ("p1dt1h", "20240309T130000Z"),
        ("PT5S", "20240308T120005Z"),
        ("PT1M5S", "20240308T120105Z"),
        ("PT1H1M", "20240308T130100Z"),
        ("P0DT1S", "20240308T120001Z"),
        (
            "P00000000000000000000000000000000000000001D",
            "20240309T120000Z",
        ),
    ] {
        let plan = Schedule::parse(&format!("{UTC}\nDURATION:{value}")).expect(value);
        let expected = pairs(&[("20240308T120000Z", end)]);
        assert_eq!(spans(&plan.compile().unwrap()), expected, "{value}");
    }
}
#[test]
fn duration_values_outside_the_grammar() {
    for value in [
        "P1W2D", "P1WT1H", "P1DT", "P", "PT", "PT1H30S", "", "+", "1D", "P1", "PD", "PT1", "P1H",
        "PT1D", "P1M", "P1Y", "P1D1H", "PT1M1H", "PT1S1M", "PT1H1H", "P1D2D", "P1.5D", "P 1D",
        " P1D", "P1D ", "++P1D", "P+1D", "P1D,P2D", "P1Dé", "P١D",
    ] {
        let text = format!("{UTC}\nDURATION:{value}");
        assert_eq!(
            refusal(&text),
            Error::Invalid(Reason::DurationSyntax),
            "{value}"
        );
    }
}
#[test]
fn a_duration_is_positive() {
    for (value, reason) in [
        ("-P1D", Reason::NegativeDuration),
        ("-PT0S", Reason::NegativeDuration),
        ("PT0S", Reason::ZeroLength),
        ("P0W", Reason::ZeroLength),
        ("+P0DT0H0M0S", Reason::ZeroLength),
    ] {
        let text = format!("{UTC}\nDURATION:{value}");
        assert_eq!(refusal(&text), Error::Invalid(reason), "{value}");
    }
    // A fault of the line, so it comes before the fault of a later line.
    let text = format!("{UTC}\nDURATION:PT0S\nSUMMARY:x");
    assert_eq!(refusal(&text), Error::Invalid(Reason::ZeroLength));
}
#[test]
fn a_date_has_a_length_in_days() {
    for value in ["PT24H", "P1DT0H", "P1DT1S"] {
        let text = format!("{DATE}\nDURATION:{value}");
        assert_eq!(
            refusal(&text),
            Error::Invalid(Reason::DateLength),
            "{value}"
        );
    }
    for value in ["P1D", "P1W"] {
        assert!(Schedule::parse(&format!("{DATE}\nDURATION:{value}")).is_ok());
    }
}
#[test]
fn an_end_is_later_than_the_start() {
    let later = Error::Invalid(Reason::EndNotLater);
    for end in ["20240308T120000Z", "20240308T115959Z"] {
        assert_eq!(refusal(&format!("{UTC}\nDTEND:{end}")), later);
    }
    for end in ["20240308", "20240307"] {
        assert_eq!(refusal(&format!("{DATE}\nDTEND;VALUE=DATE:{end}")), later);
    }
    assert!(Schedule::parse(&format!("{UTC}\nDTEND:20240308T120001Z")).is_ok());
    // Zoned and floating values are compared when compiled.
    single_refused("20240308T120000", "20240308T120000", PRE_TRANSITION, later);
}
#[test]
fn a_dtend_has_the_basis_of_dtstart() {
    let mixed = Error::Unsupported(Reason::MixedTimeBases);
    for text in [
        "DTSTART:20240308T120000Z\nDTEND:20240308T130000",
        "DTSTART:20240308T120000Z\nDTEND;VALUE=DATE:20240309",
        "DTSTART;VALUE=DATE:20240308\nDTEND:20240309T000000Z",
        "DTSTART;TZID=Europe/London:20240308T120000\nDTEND:20240308T130000Z",
        "DTSTART;TZID=Europe/London:20240308T120000\nDTEND;TZID=Europe/Lisbon:20240308T130000",
        // The later line carries the fault, whichever property it is.
        "DTEND:20240308T130000\nDTSTART:20240308T120000Z\nSUMMARY:x",
        "DTEND:20240308T130000\nRDATE:20240308T120000Z\nDTSTART:20240308T120000",
    ] {
        assert_eq!(refusal(text), mixed, "{text}");
    }
}
#[test]
fn faults_of_one_line() {
    let invalid = Error::Invalid;
    for (line, error) in [
        ("DTEND", invalid(Reason::ContentLine)),
        ("DURATION", invalid(Reason::ContentLine)),
        (
            "DTEND;X=1:20240308T130000Z",
            Error::Unsupported(Reason::Parameter),
        ),
        (
            "DTEND;VALUE=PERIOD:20240308T130000Z",
            Error::Unsupported(Reason::ValueType),
        ),
        (
            "DTEND;VALUE=DATE-TIME;VALUE=DATE-TIME:20240308T130000Z",
            invalid(Reason::DuplicateParameter),
        ),
        (
            "DTEND;TZID=Europe/London;TZID=Europe/London:20240308T130000",
            invalid(Reason::DuplicateParameter),
        ),
        ("DTEND:20240308T13000Z", invalid(Reason::DateTimeSyntax)),
        (
            "DTEND:20240308T130060Z",
            Error::Unsupported(Reason::LeapSecond),
        ),
        (
            "DTEND:20240308T130000Z,20240308T140000Z",
            invalid(Reason::DuplicateEnd),
        ),
        (
            "DTEND:20240308T130000Z\nDTEND:20240308T130000Z",
            invalid(Reason::DuplicateEnd),
        ),
        (
            "DURATION:P1D\nDURATION:P1D",
            invalid(Reason::DuplicateDuration),
        ),
        // A parameter is refused before the value is read.
        (
            "DURATION;VALUE=DURATION:x",
            Error::Unsupported(Reason::Parameter),
        ),
        ("DURATION;X=1:P1D", Error::Unsupported(Reason::Parameter)),
    ] {
        assert_eq!(refusal(&format!("{UTC}\n{line}")), error, "{line}");
    }
}
#[test]
fn names_and_parameters_are_read_like_those_of_dtstart() {
    for line in [
        "dtend:20240308T130000Z",
        "DTEND;VALUE=DATE-TIME:20240308T130000z",
        "dtend;value=date-time:20240308T130000Z",
        "Duration:PT1H",
        "DURA\n TION:PT\r\n\t1H",
    ] {
        // Before and after DTSTART.
        for text in [format!("{line}\n{UTC}"), format!("{UTC}\n{line}\n")] {
            let schedule = Schedule::parse(&text).expect(&text);
            assert_eq!(schedule.source(), text);
            let expected = pairs(&[("20240308T120000Z", "20240308T130000Z")]);
            assert_eq!(spans(&schedule.compile().unwrap()), expected, "{text}");
        }
    }
    assert_spans(
        "America/New_York",
        PRE_TRANSITION,
        "DTSTART;TZID=America/New_York:20240308T120000\n\
         DTEND;TZID=\"America/New_York\":20240308T130000",
        &[("20240308T170000Z", "20240308T180000Z")],
    );
}

/// The faults that no single line shows, in the order of the profile. Each
/// text has the fault that is reported and the one after it.
#[test]
fn faults_in_order() {
    let invalid = Error::Invalid;
    for (text, error) in [
        // A line fault, though the RRULE before it has one too.
        (
            "RRULE:FREQ=X\nDURATION:P1D\nDURATION:P1D",
            invalid(Reason::DuplicateDuration),
        ),
        ("RRULE:FREQ=X\nDURATION:P1D", invalid(Reason::Frequency)),
        (
            "DTEND:20240308T130000Z\nDURATION:P1D",
            invalid(Reason::MissingStart),
        ),
        ("DURATION:P1D", invalid(Reason::MissingStart)),
        (
            "DTSTART;VALUE=DATE:20240308\nDTEND;VALUE=DATE:20240309\nDURATION:PT1H",
            invalid(Reason::EndWithDuration),
        ),
        (
            "DTSTART:20240308T120000Z\nDTEND:20240308T120000Z\nDURATION:P1D",
            invalid(Reason::EndWithDuration),
        ),
        (
            "DTSTART:20240308T120000Z\nDURATION:P9999999D\nDTEND:20240308T130000Z",
            invalid(Reason::EndWithDuration),
        ),
        (
            "DTSTART;VALUE=DATE:20240308\nDURATION:P9999999DT1H",
            invalid(Reason::DateLength),
        ),
        // March 8, 2024 is a Friday, so it is no instance of these rules.
        (
            "DTSTART;VALUE=DATE:20240308\nDURATION:PT1H\nRRULE:FREQ=DAILY;BYDAY=MO",
            invalid(Reason::DateLength),
        ),
        (
            "DTSTART:20240308T120000Z\nDTEND:20240308T120000Z\nRRULE:FREQ=DAILY;BYDAY=MO",
            invalid(Reason::EndNotLater),
        ),
        (
            "DTSTART:20240308T120000Z\nDURATION:P9999999D\nRRULE:FREQ=DAILY;BYDAY=MO",
            Error::OutOfRange,
        ),
        (
            "DTSTART:20240308T120000Z\nDURATION:P1D\nRRULE:FREQ=DAILY;BYDAY=MO",
            Error::Unsynchronized,
        ),
    ] {
        assert_eq!(refusal(text), error, "{text}");
    }
}

#[test]
fn faults_at_compilation_in_order() {
    let strict = Policy {
        gap: Gap::Error,
        overlap: Overlap::Error,
        ..PRE_TRANSITION
    };
    let missing = "20240310T023000";
    let repeated = "20241103T013000";
    let tz = "TZID=America/New_York";
    let zone = "America/New_York";
    for line in ["EXDATE", "RDATE"] {
        let text = new_york(
            "20240309T120000",
            missing,
            &format!("{line};{tz}:{repeated}"),
        );
        assert_refused(zone, strict, &text, Error::RepeatedTime);
    }
    // 2024-03-09 12:00 is 17:00Z, one hour after UNTIL.
    let rule = "RRULE:FREQ=DAILY;UNTIL=20240309T160000Z";
    let text = new_york("20240309T120000", missing, rule);
    assert_refused(
        zone,
        strict,
        &text,
        Error::Invalid(Reason::UntilBeforeStart),
    );
    // The label is rejected before the two instants are compared.
    let text = new_york("20240310T034500", missing, "");
    assert_refused(zone, strict, &text, Error::MissingTime);
    // A zone fault comes first.
    let schedule = Schedule::parse(&new_york("20240309T120000", missing, "")).unwrap();
    let refused = |plan: Result<Plan, Error>| plan.map(|_| ()).unwrap_err();
    assert_eq!(refused(schedule.compile()), Error::MissingZone);
    for zone in zones("Europe/London") {
        assert_eq!(
            refused(schedule.compile_in(zone, strict)),
            Error::MissingZone
        );
    }
}

#[test]
fn a_dtend_after_the_last_second() {
    // 18:00 at UTC-5 is 23:00Z, and 20:00 is in the year 10000.
    let west = table("West", -5 * HOUR, &[]);
    let text = |end| format!("DTSTART;TZID=West:99991231T180000\nDTEND;TZID=West:99991231T{end}");
    let compile = |end| {
        let schedule = Schedule::parse(&text(end)).unwrap();
        schedule.compile_in(west.clone(), PRE_TRANSITION)
    };
    assert_eq!(compile("200000").map(|_| ()), Err(Error::OutOfRange));
    let plan = compile("185959").unwrap();
    assert_eq!(
        plan.end_of(at("99991231T230000Z"), WORK),
        Ok(Some(at(LAST)))
    );
}

/// Only the instant that ends the event has to be in the supported years.
#[test]
fn a_dtend_whose_second_pass_is_after_the_last_second() {
    // UTC until 23:00Z on the last day, then an hour behind it. The labels
    // from 22:00 to 23:00 are repeated, and 22:30 is 22:30Z and 23:30Z. Two
    // hours behind, its second pass is 00:30Z in the year 10000.
    for (offset, policy, expected) in [
        (-HOUR, LITERAL_CLOCK, Ok(())),
        (-2 * HOUR, LITERAL_CLOCK, Ok(())),
        (-HOUR, overlap(Overlap::Later), Ok(())),
        (-2 * HOUR, overlap(Overlap::Later), Err(Error::OutOfRange)),
        (-2 * HOUR, overlap(Overlap::Error), Err(Error::RepeatedTime)),
    ] {
        let zone = table("Edge", 0, &[("99991231T230000Z", offset)]);
        let text = "DTSTART;TZID=Edge:99991231T120000\nDTEND;TZID=Edge:99991231T223000";
        let plan = Schedule::parse(text).unwrap().compile_in(zone, policy);
        assert_eq!(plan.as_ref().map(|_| ()).map_err(Clone::clone), expected);
        if let (Ok(plan), LITERAL_CLOCK) = (plan, policy) {
            let end = Ok(Some(at("99991231T223000Z")));
            assert_eq!(plan.end_of(at("99991231T120000Z"), WORK), end);
        }
    }
}

// ---- Starts ----

#[test]
fn a_length_changes_no_start() {
    let rule = "RRULE:FREQ=HOURLY;COUNT=30";
    for policy in [PRE_TRANSITION, LITERAL_CLOCK, PRE_TRANSITION.elapsed()] {
        for zone in zones("America/New_York") {
            let plan = |length| {
                let schedule = Schedule::parse(&new_york("20241102T230000", length, rule));
                schedule.unwrap().compile_in(zone.clone(), policy).unwrap()
            };
            let plain = plan("");
            for length in ["P1D", "PT10H", "20241103T080000"] {
                assert_eq!(starts(&plan(length)), starts(&plain));
            }
        }
    }
}
#[test]
fn an_instant_that_is_no_start_has_no_end() {
    let plan = mornings("DURATION:PT1H");
    for t in ["20250101T093000Z", "20250101T100000Z", "20250104T090000Z"] {
        assert_eq!(plan.end_of(at(t), WORK), Ok(None));
    }
}
/// `end_of` fails where `matches` does, and never on the end it computes.
#[test]
fn a_rejected_start_fails_and_a_computed_end_does_not() {
    let text = new_york(MAR_9, "P1D", "RRULE:FREQ=DAILY;COUNT=2");
    for zone in zones("America/New_York") {
        let plan = Schedule::parse(&text).unwrap();
        let plan = plan.compile_in(zone, gap(Gap::Error)).unwrap();
        let (first, second) = (at("20240309T073000Z"), at("20240310T073000Z"));
        assert_eq!(plan.end_of(first, WORK), Ok(Some(second)));
        assert_eq!(plan.matches(second, WORK), Err(Error::MissingTime));
        assert_eq!(plan.end_of(second, WORK), Err(Error::MissingTime));
    }
}

// ---- The end of an occurrence ----

/// A zone that jumps 26 hours, from -12:00 to +14:00, when June 10 begins in
/// it. The labels from June 10 00:00 to June 11 02:00 are missing.
fn long_gap() -> Zone {
    table("Jump", -12 * HOUR, &[("20240610T120000Z", 14 * HOUR)])
}
#[test]
fn midnights_in_a_gap_longer_than_a_day() {
    let schedule = Schedule::parse("DTSTART;VALUE=DATE:20240609\nRRULE:FREQ=DAILY;COUNT=5");
    let plan = schedule.unwrap().compile_in(long_gap(), PRE_TRANSITION);
    // June 11 shifts forward to June 11 12:00Z, which reads June 12 02:00.
    // Its day ends at the midnight of June 12, which is June 11 10:00Z. That
    // is before the start, so the length is zero.
    assert_eq!(
        spans(&plan.unwrap()),
        pairs(&[
            ("20240609T120000Z", "20240610T120000Z"),
            ("20240610T120000Z", "20240611T120000Z"),
            ("20240611T100000Z", "20240612T100000Z"),
            ("20240611T120000Z", "20240611T120000Z"),
            ("20240612T100000Z", "20240613T100000Z"),
        ])
    );
}
#[test]
fn an_end_is_never_before_its_start() {
    // June 9 12:00 is June 10 00:00Z. One day later is missing, and shifts
    // back to June 9 22:00Z. The time of the length is added to the start.
    let schedule = Schedule::parse("DTSTART:20240609T120000\nDURATION:P1DT1H").unwrap();
    let policy = gap(Gap::ShiftBackward);
    let plan = schedule.compile_in(long_gap(), policy).unwrap();
    let expected = [("20240610T000000Z", "20240610T010000Z")];
    assert_eq!(spans(&plan), pairs(&expected));
}
#[test]
fn an_end_label_in_the_year_10000() {
    // The last example of docs/engine.md. December 31 05:00 at +14:00 is
    // December 30 15:00Z.
    let east = table("East", 14 * HOUR, &[]);
    let text = "DTSTART;TZID=East:99991231T050000\nDURATION:P1D";
    let plan = Schedule::parse(text).unwrap();
    let plan = plan.compile_in(east.clone(), PRE_TRANSITION).unwrap();
    let expected = pairs(&[("99991230T150000Z", "99991231T150000Z")]);
    assert_eq!(spans(&plan), expected);
    // The last date ends at a midnight that no label of the era has.
    let plan = Schedule::parse("DTSTART;VALUE=DATE:99991231").unwrap();
    let plan = plan.compile_in(east, PRE_TRANSITION).unwrap();
    let expected = pairs(&[("99991230T100000Z", "99991231T100000Z")]);
    assert_eq!(spans(&plan), expected);
}
#[cfg(feature = "iana")]
#[test]
fn an_end_label_in_the_year_10000_in_a_bundled_zone() {
    // Tokyo is at +09:00.
    let zone = IanaZone::load("Asia/Tokyo").unwrap().as_zone();
    let plan = Schedule::parse("DTSTART;VALUE=DATE:99991231").unwrap();
    let plan = plan.compile_in(zone, PRE_TRANSITION).unwrap();
    let expected = pairs(&[("99991230T150000Z", "99991231T150000Z")]);
    assert_eq!(spans(&plan), expected);
}
#[test]
fn an_end_after_the_last_second_fails_alone() {
    let text = "DTSTART:99991230T230000Z\nDURATION:PT2H\nRRULE:FREQ=DAILY";
    let plan = Schedule::parse(text).unwrap().compile().unwrap();
    let (first, second) = (at("99991230T230000Z"), at("99991231T230000Z"));
    assert_eq!(plan.end_of(first, WORK), Ok(Some(at("99991231T010000Z"))));
    assert_eq!(plan.end_of(second, WORK), Err(Error::OutOfRange));
    assert_eq!(plan.next(first, WORK), Ok(Next::At(second)));
}

// ---- Bases ----

#[test]
fn a_floating_length_depends_on_the_projection_zone() {
    let text = "DTSTART:20240310T023000\nDTEND:20240310T031500";
    let later = Error::Invalid(Reason::EndNotLater);
    assert_refused("America/New_York", PRE_TRANSITION, text, later);
    let expected = [("20240310T023000Z", "20240310T031500Z")];
    assert_spans("Europe/London", PRE_TRANSITION, text, &expected);
}
#[test]
fn a_utc_day_has_86_400_seconds() {
    let expected = pairs(&[("20240308T120000Z", "20240309T120000Z")]);
    for line in ["DTEND:20240309T120000Z", "DURATION:P1D", "DURATION:PT24H"] {
        let schedule = Schedule::parse(&format!("{UTC}\n{line}")).unwrap();
        assert_eq!(spans(&schedule.compile().unwrap()), expected);
    }
}

// ---- Attached lengths ----

#[test]
fn attaching_means_the_same_as_a_duration_line() {
    let rule = "RRULE:FREQ=DAILY;COUNT=3";
    for (value, length) in [
        ("P1D", Length::nominal(1, 0)),
        ("P1DT2H", Length::nominal(1, 7200)),
        ("PT24H", Length::exact(86_400)),
    ] {
        assert_eq!(value.parse(), Ok(length));
        for zone in zones("America/New_York") {
            let plan = |value| {
                let schedule = Schedule::parse(&new_york("20241101T120000", value, rule)).unwrap();
                schedule.compile_in(zone.clone(), PRE_TRANSITION).unwrap()
            };
            let attached = plan("").lasting(length).unwrap();
            assert_eq!(spans(&attached), spans(&plan(value)), "{value}");
        }
    }
}
#[test]
fn attached_lengths_are_checked_in_order() {
    let refused = |text: &str, length| {
        let schedule = Schedule::parse(text).unwrap();
        let plan = match schedule.basis() {
            Basis::Utc => schedule.compile(),
            _ => schedule.compile_in(table("Fixed", 0, &[]), PRE_TRANSITION),
        };
        plan.unwrap().lasting(length).map(|_| ()).unwrap_err()
    };
    let invalid = Error::Invalid;
    let (zero, huge) = (Length::exact(0), Length::exact(u64::MAX));
    let day = Length::nominal(1, 0);
    // A length that is there already, before any fault of the new one.
    for line in ["DTEND:20240309T120000Z", "DURATION:P1D"] {
        for length in [day, zero, huge] {
            let error = refused(&format!("{UTC}\n{line}"), length);
            assert_eq!(error, invalid(Reason::ExistingLength));
        }
    }
    let error = refused(&format!("{DATE}\nDURATION:P1D"), huge);
    assert_eq!(error, invalid(Reason::ExistingLength));
    // Seconds on a DATE schedule, before the limit.
    for length in [Length::exact(86_400), Length::nominal(1, 1), huge] {
        assert_eq!(refused(DATE, length), invalid(Reason::DateLength));
    }
    for text in [UTC, DATE] {
        assert_eq!(refused(text, zero), invalid(Reason::ZeroLength));
        let huge = Length::nominal(u64::MAX, 0);
        assert_eq!(refused(text, huge), Error::OutOfRange);
    }
}
#[test]
fn one_length_on_a_plan_of_each_format() {
    let hour = Length::exact(3600);
    let cron = Cron::parse(Dialect::Posix2017, "0 9 * * *").unwrap();
    let spec = Spec::new().interval(Interval::new(86_400, 32_400).unwrap());
    let start = at("20250101T090000Z");
    let expected = Ok(Some(at("20250101T100000Z")));
    macro_rules! check {
        ($plan:expr) => {{
            let plan = $plan;
            assert_eq!(plan.end_of(start, WORK), Ok(Some(start)));
            let plan = plan.lasting(hour).unwrap();
            assert_eq!(plan.end_of(start, WORK), expected);
            assert_eq!(plan.end_of(at("20250101T093000Z"), WORK), Ok(None));
            let again = plan.lasting(Length::exact(0)).map(|_| ());
            assert_eq!(again, Err(Error::Invalid(Reason::ExistingLength)));
        }};
    }
    check!(mornings(""));
    check!(cron.compile().unwrap());
    check!(spec.unwrap().compile().unwrap());
    // Attached to an all-day event, a length replaces the day it has by default.
    let schedule = Schedule::parse(DATE).unwrap();
    let plan = schedule.compile_in(table("Fixed", 0, &[]), PRE_TRANSITION);
    let plan = plan.unwrap().lasting(Length::nominal(3, 0)).unwrap();
    let expected = pairs(&[("20240308T000000Z", "20240311T000000Z")]);
    assert_eq!(spans(&plan), expected);
}
#[test]
fn a_cron_end_label_uses_the_policy_of_its_plan() {
    let day = Length::nominal(1, 0);
    // The end label is missing on March 10 and repeated on November 3.
    let rows = [
        ("30 2 * * *", "20240309T073000Z"),
        ("30 1 * * *", "20241102T053000Z"),
    ];
    for (dialect, policy, ends) in [
        // Vixie starts the missing job at 07:00Z. It has no policy, so its
        // end follows section 3.3.5.
        (
            Dialect::Vixie,
            None,
            ["20240310T073000Z", "20241103T053000Z"],
        ),
        (
            Dialect::Vixie,
            Some(gap(Gap::Transition)),
            ["20240310T070000Z", "20241103T053000Z"],
        ),
        (
            Dialect::Vixie,
            Some(overlap(Overlap::Later)),
            ["20240310T073000Z", "20241103T063000Z"],
        ),
        (
            Dialect::Kubernetes,
            None,
            ["20240310T073000Z", "20241103T053000Z"],
        ),
        // Quartz skips a missing time and takes the later repeated one.
        (
            Dialect::Quartz,
            None,
            ["20240310T073000Z", "20241103T063000Z"],
        ),
    ] {
        for ((text, start), end) in rows.into_iter().zip(ends) {
            let text = match dialect {
                Dialect::Quartz => format!("0 {}", text.replacen("* * *", "* * ?", 1)),
                _ => text.into(),
            };
            for zone in zones("America/New_York") {
                let cron = Cron::parse(dialect, &text).unwrap();
                let plan = cron.compile_in(zone, policy).unwrap().lasting(day).unwrap();
                let end = Ok(Some(at(end)));
                assert_eq!(plan.end_of(at(start), WORK), end, "{dialect:?} {text}");
            }
        }
    }
}
#[test]
fn an_interval_has_nominal_ends_in_the_zone_of_its_spec() {
    // Every day at 17:00Z, which is 12:00 EST and 13:00 EDT.
    let spec = Spec::new().interval(Interval::new(86_400, 61_200).unwrap());
    let spec = spec.unwrap();
    let start = at("20240309T170000Z");
    for zone in zones("America/New_York") {
        let plan = spec.compile_in(zone, None).unwrap();
        let plan = plan.lasting(Length::nominal(1, 0)).unwrap();
        let end = Ok(Some(at("20240310T160000Z")));
        assert_eq!(plan.end_of(start, WORK), end);
    }
    let plan = spec.compile().unwrap().lasting(Length::nominal(1, 0));
    let end = Ok(Some(at("20240310T170000Z")));
    assert_eq!(plan.unwrap().end_of(start, WORK), end);
}

// ---- Values ----

#[test]
fn length_values() {
    assert_eq!("P2W".parse(), Ok(Length::nominal(14, 0)));
    assert_eq!("PT1H1M1S".parse(), Ok(Length::exact(3661)));
    assert_ne!(Length::nominal(1, 0), Length::exact(86_400));
    let length = Length::nominal(3, 7);
    assert_eq!((length.days(), length.seconds()), (3, 7));
    for (text, reason) in [
        ("P1W2D", Reason::DurationSyntax),
        ("-P1D", Reason::NegativeDuration),
        ("PT0S", Reason::ZeroLength),
    ] {
        assert_eq!(text.parse::<Length>(), Err(Error::Invalid(reason)));
    }
}
#[test]
fn schedules_compare_by_their_ends() {
    let schedule = |line| Schedule::parse(&format!("{UTC}\n{line}")).unwrap();
    let day = schedule("DURATION:P1D");
    assert_eq!(day, schedule("DURATION:+p01d"));
    assert_eq!(schedule("DURATION:P1W"), schedule("DURATION:P7D"));
    for other in [
        "",
        "DURATION:PT24H",
        "DURATION:P2D",
        "DTEND:20240309T120000Z",
    ] {
        assert_ne!(day, schedule(other), "{other}");
    }
    let end = schedule("DTEND:20240309T120000Z");
    assert_eq!(end, schedule("DTEND;VALUE=DATE-TIME:20240309T120000Z"));
    assert_ne!(end, schedule("DTEND:20240309T120001Z"));
    // Only a plan without a written length takes another.
    let date = |line| Schedule::parse(&format!("{DATE}\n{line}")).unwrap();
    assert_ne!(date(""), date("DURATION:P1D"));
}

/// Each midnight is one second before the next midnight of UTC.
#[test]
fn a_date_in_a_zone_almost_a_day_behind_utc() {
    let zone = table("Test", -(24 * HOUR - 1), &[]);
    let plan = Schedule::parse("DTSTART;VALUE=DATE:20240101\nRRULE:FREQ=DAILY;COUNT=2")
        .unwrap()
        .compile_in(zone, PRE_TRANSITION)
        .unwrap();
    let expected = [
        ("20240101T235959Z", "20240102T235959Z"),
        ("20240102T235959Z", "20240103T235959Z"),
    ];
    assert_eq!(spans(&plan), pairs(&expected));
}

/// The gap runs from December 30 13:00 to January 1 11:00, so the midnight of
/// December 31 resolves to the change, 12:00Z. So would the next midnight, but
/// it is of the year 10000, and no date. The date of the start is December 31,
/// and its end is that next midnight. A label outside the years has the offset
/// at the last supported instant, +23:00, which gives December 31 01:00Z. That
/// is before the start, and an end is never before its start.
#[test]
fn a_last_date_that_shares_its_start_with_the_next_midnight() {
    let zone = table("Test", -23 * HOUR, &[("99991231T120000Z", 23 * HOUR)]);
    let plan = Schedule::parse("DTSTART;VALUE=DATE:99991231")
        .unwrap()
        .compile_in(zone, gap(Gap::Transition))
        .unwrap();
    let change = "99991231T120000Z";
    assert_eq!(spans(&plan), pairs(&[(change, change)]));
}
