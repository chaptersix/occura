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
        "Europe/Berlin" => table(
            name,
            HOUR,
            &[("20240331T010000Z", 2 * HOUR), ("20241027T010000Z", HOUR)],
        ),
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
        "P1W2D", "P1WT1H", "P1WT", "P", "PT", "PT1H30S", "", "+", "1D", "P1", "PD", "PT1", "P1H",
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
fn a_duration_is_not_negative() {
    let negative = Error::Invalid(Reason::NegativeDuration);
    for value in ["-P1D", "-PT0S"] {
        let text = format!("{UTC}\nDURATION:{value}");
        assert_eq!(refusal(&text), negative, "{value}");
    }
    // A fault of the line, so it comes before the fault of a later line.
    let text = format!("{UTC}\nDURATION:-PT0S\nSUMMARY:x");
    assert_eq!(refusal(&text), negative);
}
/// Zero is no length with a time and one day with a DATE, and `P1DT` is `P1D`.
#[test]
fn durations_that_other_programs_write() {
    let noon = "20240308T120000Z";
    for (value, end) in [
        ("PT0S", noon),
        ("P0W", noon),
        ("P0DT", noon),
        ("+P0DT0H0M0S", noon),
        ("P1DT", "20240309T120000Z"),
    ] {
        let plan = Schedule::parse(&format!("{UTC}\nDURATION:{value}")).expect(value);
        let expected = pairs(&[(noon, end)]);
        assert_eq!(spans(&plan.compile().unwrap()), expected, "{value}");
    }
    let (from, to) = ("20240308T000000Z", "20240309T000000Z");
    for value in ["PT0S", "P0D", "P0DT", "P0DT0H", "P1DT", "P1D"] {
        let text = format!("{DATE}\nDURATION:{value}");
        assert_spans("Europe/London", PRE_TRANSITION, &text, &[(from, to)]);
    }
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
    let end = "20240308T115959Z";
    assert_eq!(refusal(&format!("{UTC}\nDTEND:{end}")), later);
    let end = "20240307";
    assert_eq!(refusal(&format!("{DATE}\nDTEND;VALUE=DATE:{end}")), later);
    assert!(Schedule::parse(&format!("{UTC}\nDTEND:20240308T120001Z")).is_ok());
    // Zoned and floating values are compared when compiled.
    single_refused("20240308T120000", "20240308T115959", PRE_TRANSITION, later);
}
/// It has no length, and one day if both are a DATE.
#[test]
fn an_end_that_equals_the_start() {
    let noon = "20240308T120000Z";
    let plan = Schedule::parse(&format!("{UTC}\nDTEND:{noon}")).unwrap();
    let nothing = [(noon, noon)];
    assert_eq!(spans(&plan.compile().unwrap()), pairs(&nothing));
    // It is written, so no other length can be attached.
    let plan = plan.compile().unwrap();
    let attached = plan.lasting(Length::exact(60)).map(|_| ());
    assert_eq!(attached, Err(Error::Invalid(Reason::ExistingLength)));
    let zoned = "DTSTART;TZID=Europe/London:20240308T120000\n\
        DTEND;TZID=Europe/London:20240308T120000";
    assert_spans("Europe/London", PRE_TRANSITION, zoned, &nothing);
    let date = format!("{DATE}\nDTEND;VALUE=DATE:20240308");
    let day = [("20240308T000000Z", "20240309T000000Z")];
    assert_spans("Europe/London", PRE_TRANSITION, &date, &day);
}
/// Each date is an instant in its own zone, and the time between them is the length
/// of every occurrence.
#[test]
fn a_dtend_in_another_zone() {
    // New York is at UTC-5 until March 10, 2024 and Berlin at UTC+1 until March 31.
    // 18:00 is 23:00Z, and 07:30 on the next day 06:30Z: 7 hours and 30 minutes.
    let flight = "DTSTART;TZID=America/New_York:20240308T180000\n\
        DTEND;TZID=Europe/Berlin:20240309T073000\nRRULE:FREQ=WEEKLY;COUNT=2";
    let schedule = Schedule::parse(flight).unwrap();
    assert_eq!(schedule.end_zone(), Some("Europe/Berlin"));
    for (new_york, berlin) in zones("America/New_York")
        .into_iter()
        .zip(zones("Europe/Berlin"))
    {
        let compile = |zones: &[Zone]| schedule.compile_zones(zones, PRE_TRANSITION);
        // The names count, not the order.
        let plan = compile(&[berlin.clone(), new_york.clone()]).unwrap();
        // On March 15 New York is at UTC-4, and the length is the same.
        let expected = pairs(&[
            ("20240308T230000Z", "20240309T063000Z"),
            ("20240315T220000Z", "20240316T053000Z"),
        ]);
        assert_eq!(spans(&plan), expected);
        // The first one of a name is used.
        let other = Zone::new("Europe/Berlin", "other", 0, &[]).unwrap();
        let first = compile(&[new_york.clone(), berlin.clone(), other]).unwrap();
        assert_eq!(spans(&first), expected);
        for given in [vec![], vec![new_york.clone()], vec![berlin]] {
            let refused = compile(&given).map(|_| ());
            assert_eq!(refused, Err(Error::MissingZone), "{given:?}");
        }
        let one = schedule.compile_in(new_york, PRE_TRANSITION).map(|_| ());
        assert_eq!(one, Err(Error::MissingZone));
    }
    // One in UTC needs no zone of its own.
    let text = "DTSTART;TZID=America/New_York:20240308T120000\nDTEND:20240308T173000Z";
    assert_eq!(Schedule::parse(text).unwrap().end_zone(), None);
    let half = [("20240308T170000Z", "20240308T173000Z")];
    assert_spans("America/New_York", PRE_TRANSITION, text, &half);
    // The start in UTC and the end not: 18:30 in Berlin is 17:30Z.
    let text = "DTSTART:20240308T170000Z\nDTEND;TZID=Europe/Berlin:20240308T183000";
    let schedule = Schedule::parse(text).unwrap();
    assert_eq!(schedule.compile().map(|_| ()), Err(Error::MissingZone));
    for berlin in zones("Europe/Berlin") {
        let plan = schedule.compile_zones(&[berlin], PRE_TRANSITION).unwrap();
        assert_eq!(spans(&plan), pairs(&half));
    }
}
/// Its label is rejected by the policy in its own zone, before the two are compared.
#[test]
fn a_dtend_that_its_own_zone_rejects() {
    // 02:30 on March 31, 2024 is missing in Berlin, and 02:30 on October 27 is there
    // twice. Neither is so in New York.
    for (start, end, error) in [
        ("20240330T200000", "20240331T023000", Error::MissingTime),
        ("20240401T200000", "20240331T023000", Error::MissingTime),
        ("20241026T200000", "20241027T023000", Error::RepeatedTime),
    ] {
        let text = format!("DTSTART;TZID=America/New_York:{start}\nDTEND;TZID=Europe/Berlin:{end}");
        let schedule = Schedule::parse(&text).unwrap();
        let strict = Policy {
            gap: Gap::Error,
            overlap: Overlap::Error,
            ..PRE_TRANSITION
        };
        let given = [zones("America/New_York"), zones("Europe/Berlin")].concat();
        let refused = schedule.compile_zones(&given, strict).map(|_| ());
        assert_eq!(refused, Err(error), "{text}");
    }
}
#[test]
fn a_dtend_has_the_basis_of_dtstart() {
    let mixed = Error::Unsupported(Reason::MixedTimeBases);
    for text in [
        "DTSTART:20240308T120000Z\nDTEND:20240308T130000",
        "DTSTART:20240308T120000Z\nDTEND;VALUE=DATE:20240309",
        "DTSTART;VALUE=DATE:20240308\nDTEND:20240309T000000Z",
        "DTSTART:20240308T120000\nDTEND:20240308T130000Z",
        "DTSTART:20240308T120000\nDTEND;TZID=Europe/Lisbon:20240308T130000",
        "DTSTART;TZID=Europe/London:20240308T120000\nDTEND:20240308T130000",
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
            "DTSTART:20240308T120000Z\nDTEND:20240308T115959Z\nRRULE:FREQ=DAILY;BYDAY=MO",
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
    // 2024-03-09 12:00 is 17:00Z, one hour after UNTIL, which is no fault.
    let rule = "RRULE:FREQ=DAILY;UNTIL=20240309T160000Z";
    let text = new_york("20240309T120000", missing, rule);
    assert_refused(zone, strict, &text, Error::MissingTime);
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
    ] {
        assert_eq!(text.parse::<Length>(), Err(Error::Invalid(reason)));
    }
    assert_eq!("PT0S".parse(), Ok(Length::exact(0)));
    assert_eq!("P1DT".parse(), Ok(Length::nominal(1, 0)));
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

// ---- UTC values on a zoned start ----

const NEW_YORK: &str = "America/New_York";

/// Daily with COUNT=3 from a local time in New York, with one more line.
fn three_days(start: &str, rest: &str) -> String {
    new_york(start, "", &format!("RRULE:FREQ=DAILY;COUNT=3\n{rest}"))
}
/// The starts of rule A, B, C or D of the profile with one more line.
fn with_line(first: &str, policy: Policy, line: &str, expected: &[&str]) {
    for zone in zones(NEW_YORK) {
        let text = three_days(first, line);
        let schedule = Schedule::parse(&text).expect(&text);
        let plan = schedule.compile_in(zone, policy).expect(&text);
        let expected: Vec<_> = expected.iter().map(|t| at(t)).collect();
        assert_eq!(starts(&plan), expected, "{text}");
    }
}
const A: &str = "20240309T120000";
const B: &str = "20240309T023000";
const C: &str = "20241102T013000";
const D: &str = "20241102T120000";
// "Every value was derived by hand." Each row of "Examples of UTC values".
rows! { with_line:
    utc_exdate_after_the_spring_change(A, PRE_TRANSITION, "EXDATE:20240310T160000Z",
        &["20240309T170000Z", "20240311T160000Z"]);
    utc_exdate_at_an_hour_later(A, PRE_TRANSITION, "EXDATE:20240310T170000Z",
        &["20240309T170000Z", "20240310T160000Z", "20240311T160000Z"]);
    utc_exdate_after_the_autumn_change(D, PRE_TRANSITION, "EXDATE:20241103T170000Z",
        &["20241102T160000Z", "20241104T170000Z"]);
    utc_exdate_at_an_hour_earlier(D, PRE_TRANSITION, "EXDATE:20241103T160000Z",
        &["20241102T160000Z", "20241103T170000Z", "20241104T170000Z"]);
    utc_exdate_of_a_start_moved_by_the_gap(B, PRE_TRANSITION, "EXDATE:20240310T073000Z",
        &["20240309T073000Z", "20240311T063000Z"]);
    utc_rdate_is_never_skipped(B, gap(Gap::Skip), "RDATE:20240310T073000Z",
        &["20240309T073000Z", "20240310T073000Z", "20240311T063000Z", "20240312T063000Z"]);
    zoned_rdate_is_skipped(B, gap(Gap::Skip), "RDATE;TZID=America/New_York:20240310T023000",
        &["20240309T073000Z", "20240311T063000Z", "20240312T063000Z"]);
    utc_exdate_of_the_first_pass(C, PRE_TRANSITION, "EXDATE:20241103T053000Z",
        &["20241102T053000Z", "20241104T063000Z"]);
    utc_exdate_of_the_second_pass(C, PRE_TRANSITION, "EXDATE:20241103T063000Z",
        &["20241102T053000Z", "20241103T053000Z", "20241104T063000Z"]);
    utc_rdate_names_the_second_pass(C, PRE_TRANSITION, "RDATE:20241103T063000Z",
        &["20241102T053000Z", "20241103T053000Z", "20241103T063000Z", "20241104T063000Z"]);
    utc_exdate_of_the_first_pass_under_later(C, overlap(Overlap::Later),
        "EXDATE:20241103T053000Z",
        &["20241102T053000Z", "20241103T063000Z", "20241104T063000Z"]);
    zoned_exdate_under_later(C, overlap(Overlap::Later),
        "EXDATE;TZID=America/New_York:20241103T013000",
        &["20241102T053000Z", "20241104T063000Z"]);
    utc_exdate_of_one_pass_under_both(C, overlap(Overlap::Both), "EXDATE:20241103T063000Z",
        &["20241102T053000Z", "20241103T053000Z", "20241104T063000Z"]);
    zoned_exdate_under_both(C, overlap(Overlap::Both),
        "EXDATE;TZID=America/New_York:20241103T013000",
        &["20241102T053000Z", "20241104T063000Z"]);
    utc_rdate_at_a_generated_start(A, PRE_TRANSITION, "RDATE:20240310T160000Z",
        &["20240309T170000Z", "20240310T160000Z", "20240311T160000Z"]);
}

/// "The zone, the policy, and the length of the event with its days are those
/// of the zoned start."
#[test]
fn a_utc_rdate_counts_its_days_in_the_zone() {
    let day = "DURATION:P1D\nRDATE:";
    let spring = three_days(A, &format!("{day}20240309T180000Z"));
    let autumn = three_days(D, &format!("{day}20241102T170000Z"));
    for (text, expected) in [
        (
            spring,
            [
                ("20240309T170000Z", "20240310T160000Z"),
                ("20240309T180000Z", "20240310T170000Z"),
                ("20240310T160000Z", "20240311T160000Z"),
                ("20240311T160000Z", "20240312T160000Z"),
            ],
        ),
        (
            autumn,
            [
                ("20241102T160000Z", "20241103T170000Z"),
                ("20241102T170000Z", "20241103T180000Z"),
                ("20241103T170000Z", "20241104T170000Z"),
                ("20241104T170000Z", "20241105T170000Z"),
            ],
        ),
    ] {
        assert_spans(NEW_YORK, PRE_TRANSITION, &text, &expected);
    }
}

/// "A UTC value never meets the gap or the overlap policy, so it cannot raise
/// `MissingTime` or `RepeatedTime`".
#[test]
fn a_utc_value_compiles_under_an_error_policy() {
    for (line, start, second) in [
        (
            "RDATE:20240310T073000Z",
            "20240309T170000Z",
            "20240310T073000Z",
        ),
        (
            "RDATE;VALUE=PERIOD:20240310T073000Z/PT1H\nEXDATE:20241103T053000Z",
            "20240309T170000Z",
            "20240310T073000Z",
        ),
    ] {
        for zone in zones(NEW_YORK) {
            let strict = Policy {
                gap: Gap::Error,
                overlap: Overlap::Error,
                ..PRE_TRANSITION
            };
            let schedule = Schedule::parse(&new_york(A, "", line)).unwrap();
            let plan = schedule.compile_in(zone, strict).unwrap();
            assert_eq!(starts(&plan), [at(start), at(second)], "{line}");
        }
    }
    let zoned = new_york(A, "", "RDATE;TZID=America/New_York:20240310T023000");
    assert_refused(NEW_YORK, gap(Gap::Error), &zoned, Error::MissingTime);
}

/// "Any instant in years 1 through 9999 is accepted, also if its reading in the
/// zone is not in them."
#[test]
fn a_utc_value_whose_reading_leaves_the_years() {
    let first = "00010101T000000Z";
    // 19:00 on December 31 of year 0, and a day later 19:00 on January 1.
    let west = table("Z", -5 * HOUR, &[]);
    let text = format!("DTSTART;TZID=Z:20240101T000000\nDURATION:P1D\nRDATE:{first}");
    let plan = Schedule::parse(&text).unwrap();
    let plan = plan.compile_in(west, PRE_TRANSITION).unwrap();
    let day = ("20240101T050000Z", "20240102T050000Z");
    assert_eq!(spans(&plan), pairs(&[(first, "00010102T000000Z"), day]));
    // The last second reads 13:59:59 in the year 10000.
    let east = table("Z", 14 * HOUR, &[]);
    let text = format!("DTSTART;TZID=Z:20240101T140000\nRDATE:{LAST}\nEXDATE:{first}");
    let plan = Schedule::parse(&text).unwrap();
    let plan = plan.compile_in(east, PRE_TRANSITION).unwrap();
    assert_eq!(plan.matches(at(LAST), WORK), Ok(true));
}

/// "What stays refused, each time with `Unsupported(Reason::MixedTimeBases)`",
/// and "Which line has the fault". An unknown property after a line shows that
/// the fault is reported there and not later.
#[test]
fn which_line_has_another_basis() {
    let mixed = Error::Unsupported(Reason::MixedTimeBases);
    let zoned = "DTSTART;TZID=America/New_York:20240603T120000";
    let utc = "DTSTART:20240603T160000Z";
    let exdate = "EXDATE:20240604T160000Z";
    let local = "EXDATE;TZID=America/New_York:20240604T120000";
    for lines in [
        // The table of what stays refused.
        &[zoned, "EXDATE;TZID=Europe/Berlin:20240604T180000"][..],
        &[zoned, "DTEND:20240603T170000"],
        &["DTSTART:20240603T120000", "DTEND:20240603T170000Z"],
        // The zone of a DTEND is not that of the other dates.
        &[
            zoned,
            "DTEND;TZID=Europe/Berlin:20240603T190000",
            "EXDATE;TZID=Europe/Berlin:20240604T180000",
        ],
        &[zoned, "RDATE;TZID=Europe/Berlin:20240604T180000"],
        &[zoned, "EXDATE:20240604T120000"],
        &[zoned, "EXDATE;VALUE=DATE:20240604"],
        &[utc, local],
        &["DTSTART:20240603T120000", exdate],
        &["DTSTART;VALUE=DATE:20240603", exdate],
        &["DTSTART;VALUE=DATE:20240603", "RDATE:20240604T160000Z"],
        // The table of lines in order.
        &[exdate, local, utc],
        &[exdate, zoned, "RDATE;TZID=Europe/Berlin:20240604T180000"],
        // A value in UTC differs from one that is floating or a date.
        &[exdate, "DTSTART:20240603T120000"],
        &[exdate, "DTSTART;VALUE=DATE:20240603"],
        &["RDATE:20240604T120000", "EXDATE:20240604T160000Z,20240605"],
    ] {
        let text = lines.join("\n");
        assert_eq!(refusal(&text), mixed, "{text}");
        assert_eq!(refusal(&format!("{text}\nX-A:1")), mixed, "{text}");
        // Not one line earlier.
        let before = lines[..lines.len() - 1].join("\n");
        let unknown = Error::Unsupported(Reason::Property);
        assert_eq!(refusal(&format!("{before}\nX-A:1")), unknown, "{text}");
    }
    for lines in [
        &[exdate, zoned][..],
        &[zoned, "DTEND;TZID=Europe/Berlin:20240603T190000"],
        &[exdate, zoned, "DTEND:20240603T170000Z"],
        &[exdate, local, zoned],
        &[local, exdate, zoned],
        &[zoned, exdate, local, exdate],
        &["RDATE:20240604T160000Z", zoned, local],
        &[exdate, utc],
    ] {
        let text = lines.join("\n");
        assert!(Schedule::parse(&text).is_ok(), "{text}");
    }
    // "Without any DTSTART the first two lines are the fault of a missing
    // DTSTART here."
    let missing = Error::Invalid(Reason::MissingStart);
    assert_eq!(refusal(&format!("{exdate}\n{local}")), missing);
    // "A `Z` on a line with TZID stays `Invalid`."
    let text = format!("{zoned}\nEXDATE;TZID=America/New_York:20240604T160000Z");
    assert_eq!(refusal(&text), Error::Invalid(Reason::DateParameters));
}

/// "As parsed values, a UTC and a zoned RDATE or EXDATE are not equal, even if
/// they name one instant."
#[test]
fn a_utc_and_a_zoned_value_are_unequal() {
    let schedule = |lines: &str| Schedule::parse(&new_york(A, "", lines)).expect(lines);
    let utc = schedule("EXDATE:20240604T160000Z");
    assert_ne!(
        utc,
        schedule("EXDATE;TZID=America/New_York:20240604T120000")
    );
    // The same digits.
    assert_ne!(
        utc,
        schedule("EXDATE;TZID=America/New_York:20240604T160000")
    );
    let more = "EXDATE:20240605T160000Z,20240604T160000Z\nEXDATE:20240604T160000Z";
    assert_ne!(utc, schedule(more));
    assert_eq!(
        schedule("EXDATE:20240604T160000Z,20240605T160000Z"),
        schedule(more)
    );
}

// ---- RDATE with periods ----

/// "DTSTART;TZID=America/New_York:20240603T120000, DTEND at 13:00 and
/// FREQ=DAILY;COUNT=3, which is June 3, 4 and 5 from 16:00Z to 17:00Z."
fn noon_series(rest: &str) -> String {
    new_york(
        "20240603T120000",
        "20240603T130000",
        &format!("RRULE:FREQ=DAILY;COUNT=3\n{rest}"),
    )
}
/// A line with periods in local times of New York.
fn local(periods: &str) -> String {
    format!("RDATE;TZID=America/New_York;VALUE=PERIOD:{periods}")
}
const JUNE_3: (&str, &str) = ("20240603T160000Z", "20240603T170000Z");
const JUNE_4: (&str, &str) = ("20240604T160000Z", "20240604T170000Z");
const JUNE_5: (&str, &str) = ("20240605T160000Z", "20240605T170000Z");

fn noon_with(rest: &str, expected: &[(&str, &str)]) {
    assert_spans(NEW_YORK, PRE_TRANSITION, &noon_series(rest), expected);
}

/// §3.8.5.2: a period adds its start and a length for that start alone.
#[test]
fn a_period_brings_its_own_length() {
    let added = ("20240604T220000Z", "20240604T233000Z");
    let expected = [JUNE_3, JUNE_4, added, JUNE_5];
    noon_with(&local("20240604T180000/20240604T193000"), &expected);
    noon_with(&local("20240604T180000/PT1H30M"), &expected);
    noon_with(&local("20240604T180000/pt90m"), &expected);
    noon_with(
        "RDATE;VALUE=PERIOD:20240604T220000Z/20240604T233000Z",
        &expected,
    );
    noon_with("rdate;value=period:20240604T220000z/PT1H30M", &expected);
}

/// "§5 item 2 [...] It applies to a shorter period too."
#[test]
fn a_period_replaces_the_length_of_its_start() {
    let half = ("20240604T160000Z", "20240604T163000Z");
    noon_with(&local("20240604T120000/PT30M"), &[JUNE_3, half, JUNE_5]);
    noon_with(
        "RDATE;VALUE=PERIOD:20240604T160000Z/PT30M",
        &[JUNE_3, half, JUNE_5],
    );
    // "DTSTART and a plain RDATE at the start of a period give way in the same
    // manner."
    let first = ("20240603T160000Z", "20240603T163000Z");
    noon_with(&local("20240603T120000/PT30M"), &[first, JUNE_4, JUNE_5]);
    let plain = "RDATE;TZID=America/New_York:20240604T180000";
    let period = local("20240604T180000/PT30M");
    let evening = ("20240604T220000Z", "20240604T223000Z");
    for rest in [format!("{plain}\n{period}"), format!("{period}\n{plain}")] {
        noon_with(&rest, &[JUNE_3, JUNE_4, evening, JUNE_5]);
    }
    // "*The same start* is the same instant": 02:30 is 03:30 on March 10.
    assert_spans(
        NEW_YORK,
        PRE_TRANSITION,
        &new_york(
            "20240309T033000",
            "PT1H",
            &format!(
                "RRULE:FREQ=DAILY;COUNT=2\n{}",
                local("20240310T023000/PT2H")
            ),
        ),
        &[
            ("20240309T083000Z", "20240309T093000Z"),
            ("20240310T073000Z", "20240310T093000Z"),
        ],
    );
}

/// "Two periods with one start give the later end [...] in either order." "The
/// ends are compared, not the lengths."
#[test]
fn the_latest_of_several_periods_counts() {
    let long = ("20240604T160000Z", "20240604T180000Z");
    for periods in [
        "20240604T120000/PT30M,20240604T120000/PT2H",
        "20240604T120000/PT2H,20240604T120000/PT30M",
    ] {
        noon_with(&local(periods), &[JUNE_3, long, JUNE_5]);
    }
    let utc = "RDATE;VALUE=PERIOD:20240604T160000Z/PT2H";
    let both = format!("{}\n{utc}", local("20240604T120000/PT30M"));
    noon_with(&both, &[JUNE_3, long, JUNE_5]);
}

/// "Excluding by the start alone", with the table of "Exclusions, bounds and
/// equality".
#[test]
fn an_exdate_removes_a_period_by_its_start() {
    let evening = local("20240604T180000/20240604T193000");
    let added = ("20240604T220000Z", "20240604T233000Z");
    let exdate = |time| format!("\nEXDATE;TZID=America/New_York:20240604T{time}");
    let all = [JUNE_3, JUNE_4, JUNE_5];
    noon_with(&(evening.clone() + &exdate("180000")), &all);
    for time in ["190000", "193000"] {
        let kept = [JUNE_3, JUNE_4, added, JUNE_5];
        noon_with(&(evening.clone() + &exdate(time)), &kept);
    }
    let noon = local("20240604T120000/PT30M");
    noon_with(&(noon.clone() + &exdate("120000")), &[JUNE_3, JUNE_5]);
    noon_with(&(noon + "\nEXDATE:20240604T160000Z"), &[JUNE_3, JUNE_5]);
}

/// "A period spends no COUNT and is not cut off by UNTIL, and one that equals a
/// generated start does not refill the count".
#[test]
fn count_and_until_do_not_see_a_period() {
    let long = ("20240604T160000Z", "20240604T180000Z");
    noon_with(&local("20240604T120000/PT2H"), &[JUNE_3, long, JUNE_5]);
    let evening = ("20240604T220000Z", "20240604T230000Z");
    let four = [JUNE_3, JUNE_4, evening, JUNE_5];
    noon_with(&local("20240604T180000/PT1H"), &four);
    let until = |period| {
        let rest = format!("RRULE:FREQ=DAILY;UNTIL=20240605T160000Z\n{}", local(period));
        new_york("20240603T120000", "20240603T130000", &rest)
    };
    let after = ("20240610T160000Z", "20240610T170000Z");
    let before = ("20240531T160000Z", "20240531T170000Z");
    for (period, expected) in [
        ("20240610T120000/PT1H", [JUNE_3, JUNE_4, JUNE_5, after]),
        ("20240531T120000/PT1H", [before, JUNE_3, JUNE_4, JUNE_5]),
    ] {
        assert_spans(NEW_YORK, PRE_TRANSITION, &until(period), &expected);
    }
}

/// "A fragment without DTEND and DURATION keeps the zero length for all starts
/// but those of its periods. A length can still be attached".
#[test]
fn a_length_is_attached_beside_periods() {
    let period = local("20240604T180000/PT2H");
    let text = three_days("20240603T120000", &period);
    for zone in zones(NEW_YORK) {
        let schedule = Schedule::parse(&text).unwrap();
        let plan = schedule.compile_in(zone, PRE_TRANSITION).unwrap();
        let evening = ("20240604T220000Z", "20240605T000000Z");
        let zero = |day: (&'static str, _)| (day.0, day.0);
        let without = [zero(JUNE_3), zero(JUNE_4), evening, zero(JUNE_5)];
        assert_eq!(spans(&plan), pairs(&without));
        let plan = plan.lasting(Length::exact(3600)).unwrap();
        assert_eq!(spans(&plan), pairs(&[JUNE_3, JUNE_4, evening, JUNE_5]));
        // It is the length of the event now.
        let again = plan.lasting(Length::exact(3600)).map(|_| ());
        assert_eq!(again, Err(Error::Invalid(Reason::ExistingLength)));
    }
}

/// One row of "Period examples": the occurrences of the periods beside an event
/// of length zero on January 1 at noon, 17:00Z.
fn example(periods: &str, policy: Policy, expected: &[(&str, &str)]) {
    let line = if periods.contains('Z') {
        format!("RDATE;VALUE=PERIOD:{periods}")
    } else {
        local(periods)
    };
    let new_year = "20240101T170000Z";
    let all = [&[(new_year, new_year)], expected].concat();
    let text = new_york("20240101T120000", "", &line);
    assert_spans(NEW_YORK, policy, &text, &all);
}
fn example_refused(period: &str, policy: Policy, error: Error) {
    let text = new_york("20240101T120000", "", &local(period));
    assert_refused(NEW_YORK, policy, &text, error);
}
rows! { example:
    period_june("20240604T180000/20240604T193000", PRE_TRANSITION,
        &[("20240604T220000Z", "20240604T233000Z")]);
    period_june_utc("20240604T220000Z/20240604T233000Z", PRE_TRANSITION,
        &[("20240604T220000Z", "20240604T233000Z")]);
    period_june_utc_duration("20240604T220000Z/PT1H30M", PRE_TRANSITION,
        &[("20240604T220000Z", "20240604T233000Z")]);
    period_spring_end("20240309T120000/20240310T120000", PRE_TRANSITION,
        &[("20240309T170000Z", "20240310T160000Z")]);
    period_spring_day("20240309T120000/P1D", PRE_TRANSITION,
        &[("20240309T170000Z", "20240310T160000Z")]);
    period_spring_day_utc("20240309T170000Z/P1D", PRE_TRANSITION,
        &[("20240309T170000Z", "20240310T160000Z")]);
    period_spring_hours("20240309T120000/PT24H", PRE_TRANSITION,
        &[("20240309T170000Z", "20240310T170000Z")]);
    period_autumn_end("20241102T120000/20241103T120000", PRE_TRANSITION,
        &[("20241102T160000Z", "20241103T170000Z")]);
    period_autumn_day("20241102T120000/P1D", PRE_TRANSITION,
        &[("20241102T160000Z", "20241103T170000Z")]);
    period_autumn_day_utc("20241102T160000Z/P1D", PRE_TRANSITION,
        &[("20241102T160000Z", "20241103T170000Z")]);
    period_autumn_hours("20241102T120000/PT24H", PRE_TRANSITION,
        &[("20241102T160000Z", "20241103T160000Z")]);
    period_two_in_spring("20240309T120000/PT24H,20240309T120000/P1D", PRE_TRANSITION,
        &[("20240309T170000Z", "20240310T170000Z")]);
    period_two_in_autumn("20241102T120000/PT24H,20241102T120000/P1D", PRE_TRANSITION,
        &[("20241102T160000Z", "20241103T170000Z")]);
    period_start_in_gap("20240310T023000/PT1H", PRE_TRANSITION,
        &[("20240310T073000Z", "20240310T083000Z")]);
    period_start_in_gap_skip("20240310T023000/PT1H", gap(Gap::Skip), &[]);
    // "March 10 02:30/04:00 has an end after its start [...] and only adds
    // nothing."
    period_skipped_with_an_end("20240310T023000/20240310T040000", gap(Gap::Skip), &[]);
    period_end_in_gap("20240309T220000/20240310T023000", PRE_TRANSITION,
        &[("20240310T030000Z", "20240310T073000Z")]);
    period_computed_end_in_gap_error("20240309T220000/PT4H30M", gap(Gap::Error),
        &[("20240310T030000Z", "20240310T073000Z")]);
    period_end_from_both_passes("20241103T013000/20241103T023000", overlap(Overlap::Both),
        &[("20241103T053000Z", "20241103T073000Z"), ("20241103T063000Z", "20241103T083000Z")]);
    period_day_from_both_passes("20241103T013000/P1D", overlap(Overlap::Both),
        &[("20241103T053000Z", "20241104T063000Z"), ("20241103T063000Z", "20241104T063000Z")]);
    period_in_the_second_pass("20241103T063000Z/PT1H", PRE_TRANSITION,
        &[("20241103T063000Z", "20241103T073000Z")]);
}
rows! { example_refused:
    period_start_in_gap_error("20240310T023000/PT1H", gap(Gap::Error), Error::MissingTime);
    period_end_in_gap_error("20240309T220000/20240310T023000", gap(Gap::Error),
        Error::MissingTime);
    period_end_in_overlap_error("20241102T220000/20241103T013000", overlap(Overlap::Error),
        Error::RepeatedTime);
    period_end_before_moved_start("20240310T023000/20240310T031500", PRE_TRANSITION,
        Error::Invalid(Reason::EndNotLater));
    // "Under gap Skip the same period has no start, and it is `Invalid` too".
    period_skipped_and_invalid("20240310T023000/20240310T031500", gap(Gap::Skip),
        Error::Invalid(Reason::EndNotLater));
}

#[test]
fn periods_of_a_floating_and_of_a_utc_event() {
    let text = "DTSTART:20240310T000000\nRDATE;VALUE=PERIOD:20240310T013000/20240310T033000";
    let floating = |zone, midnight: &'static str, span| {
        assert_spans(zone, PRE_TRANSITION, text, &[(midnight, midnight), span]);
    };
    floating(
        NEW_YORK,
        "20240310T050000Z",
        ("20240310T063000Z", "20240310T073000Z"),
    );
    floating(
        "Europe/London",
        "20240310T000000Z",
        ("20240310T013000Z", "20240310T033000Z"),
    );
    for (text, expected) in [
        (
            "DTSTART:20240309T170000Z\nRDATE;VALUE=PERIOD:20240309T170000Z/P1D",
            &[("20240309T170000Z", "20240310T170000Z")][..],
        ),
        // The RDATE of §3.8.5.2.
        (
            "DTSTART:19960402T010000Z\nDURATION:PT1H\nRDATE;VALUE=PERIOD:\
             19960403T020000Z/19960403T040000Z,19960404T010000Z/PT3H",
            &[
                ("19960402T010000Z", "19960402T020000Z"),
                ("19960403T020000Z", "19960403T040000Z"),
                ("19960404T010000Z", "19960404T040000Z"),
            ],
        ),
    ] {
        let plan = Schedule::parse(text).unwrap().compile().unwrap();
        assert_eq!(spans(&plan), pairs(expected), "{text}");
    }
}

/// Each fault of a line, from "Reading a period" and "Faults of a period". An
/// unknown property follows, so none of them waits for the last line.
#[test]
fn faults_of_a_period_in_its_line() {
    let invalid = Error::Invalid;
    let leap = Error::Unsupported(Reason::LeapSecond);
    let mixed = Error::Unsupported(Reason::MixedTimeBases);
    let ny = "TZID=America/New_York;VALUE=PERIOD";
    for (line, error) in [
        // Forms.
        (
            "RDATE:20240604T160000Z/PT1H".into(),
            invalid(Reason::DateTimeSyntax),
        ),
        (
            "RDATE;VALUE=PERIOD:20240604T160000Z".into(),
            invalid(Reason::ValueType),
        ),
        ("RDATE;VALUE=PERIOD:".into(), invalid(Reason::ValueType)),
        (
            "RDATE;VALUE=PERIOD:20240604/20240605".into(),
            invalid(Reason::DateTimeSyntax),
        ),
        (
            "RDATE;VALUE=PERIOD:20240604T160000Z/".into(),
            invalid(Reason::DateTimeSyntax),
        ),
        (
            "RDATE;VALUE=PERIOD:/PT1H".into(),
            invalid(Reason::DateTimeSyntax),
        ),
        (
            "RDATE;VALUE=PERIOD:20240604T160000Z/PT1H/PT1H".into(),
            invalid(Reason::DurationSyntax),
        ),
        (
            "RDATE;VALUE=PERIOD:20240604T160000Z/P1W2D".into(),
            invalid(Reason::DurationSyntax),
        ),
        // "a leading `-` and a total of zero are `Invalid`"
        (
            "RDATE;VALUE=PERIOD:20240604T160000Z/-PT1H".into(),
            invalid(Reason::NegativeDuration),
        ),
        (
            "RDATE;VALUE=PERIOD:20240604T160000Z/PT0S".into(),
            invalid(Reason::ZeroLength),
        ),
        // "a `Z` at the start or the end of a period on a line with TZID is
        // `Invalid`"
        (
            format!("RDATE;{ny}:20240604T160000Z/PT1H"),
            invalid(Reason::DateParameters),
        ),
        (
            format!("RDATE;{ny}:20240604T120000/20240604T170000Z"),
            invalid(Reason::DateParameters),
        ),
        // Leap seconds, and "The start of a period is read before its end."
        (
            "RDATE;VALUE=PERIOD:20240604T160060Z/PT0S".into(),
            leap.clone(),
        ),
        (
            "RDATE;VALUE=PERIOD:20240604T160000Z/20240604T170060Z".into(),
            leap,
        ),
        // "A value without a `/` is no period [...] and comes before its start
        // is read".
        (
            "RDATE;VALUE=PERIOD:20240604T160060Z".into(),
            invalid(Reason::ValueType),
        ),
        // Two bases in one period, and the form of the end before the basis.
        (
            "RDATE;VALUE=PERIOD:20240604T160000Z/20240604T130000".into(),
            mixed.clone(),
        ),
        (
            "RDATE;VALUE=PERIOD:20240604T160000/20240604T170000Z".into(),
            mixed.clone(),
        ),
        (
            "RDATE;VALUE=PERIOD:20240604T160000/PT0S".into(),
            invalid(Reason::ZeroLength),
        ),
        // A floating period of a zoned event.
        (
            "RDATE;VALUE=PERIOD:20240604T160000/PT1H".into(),
            mixed.clone(),
        ),
        (
            "RDATE;TZID=Europe/Berlin;VALUE=PERIOD:20240604T160000/PT1H".into(),
            mixed,
        ),
        // "End not later than the start, both in UTC".
        (
            "RDATE;VALUE=PERIOD:20240604T160000Z/20240604T160000Z".into(),
            invalid(Reason::EndNotLater),
        ),
        // Values from left to right.
        (
            "RDATE;VALUE=PERIOD:20240604T160000Z/20240604T160000Z,x".into(),
            invalid(Reason::EndNotLater),
        ),
        (
            "RDATE;VALUE=PERIOD:20240604T160000Z/PT1H,20240604T160000/PT1H,x".into(),
            Error::Unsupported(Reason::MixedTimeBases),
        ),
        // "Only RDATE takes periods."
        (
            "EXDATE;VALUE=PERIOD:20240604T160000Z/PT1H".into(),
            Error::Unsupported(Reason::ValueType),
        ),
        (
            "DTEND;VALUE=PERIOD:20240604T160000Z/PT1H".into(),
            Error::Unsupported(Reason::ValueType),
        ),
    ] {
        let line: String = line;
        let text = new_york("20240603T120000", "", &format!("{line}\nX-A:1"));
        assert_eq!(refusal(&text), error, "{line}");
    }
    let start = "DTSTART;VALUE=PERIOD:20240604T160000Z/PT1H";
    assert_eq!(refusal(start), Error::Unsupported(Reason::ValueType));
    // "A DATE event with a period is `Unsupported(Reason::MixedTimeBases)`".
    for period in ["20240604T160000Z/PT1H", "20240604T160000/P1D"] {
        let text = format!("DTSTART;VALUE=DATE:20240603\nRDATE;VALUE=PERIOD:{period}");
        let mixed = Error::Unsupported(Reason::MixedTimeBases);
        assert_eq!(refusal(&text), mixed, "{text}");
        let start_last = "DTSTART;VALUE=DATE:20240603";
        let text = format!("RDATE;VALUE=PERIOD:{period}\n{start_last}");
        assert_eq!(refusal(&text), mixed, "{text}");
    }
}

/// "Duration over the limit: `OutOfRange`, after the length of the event is
/// checked against it, before the rule is bound to its start".
#[test]
fn a_period_over_the_limit_comes_after_the_event() {
    let invalid = Error::Invalid;
    let over = "RDATE;VALUE=PERIOD:20240604T160000Z/P3652059D\n";
    // June 3, 2024 is a Monday.
    let unsynchronized = "RRULE:FREQ=DAILY;BYDAY=TU\n";
    let start = "DTSTART:20240603T160000Z\n";
    for (lines, error) in [
        ([over, start, unsynchronized, ""], Error::OutOfRange),
        (
            [over, start, "", "X-A:1"],
            Error::Unsupported(Reason::Property),
        ),
        (
            [over, start, "RRULE:FREQ=X", ""],
            invalid(Reason::Frequency),
        ),
        ([over, "", "", ""], invalid(Reason::MissingStart)),
        (
            [over, start, "DTEND:20240603T155959Z", ""],
            invalid(Reason::EndNotLater),
        ),
        (
            [over, start, "DURATION:PT1H\n", "DTEND:20240603T170000Z"],
            invalid(Reason::EndWithDuration),
        ),
    ] {
        let text = lines.concat();
        assert_eq!(refusal(&text), error, "{text}");
    }
}

/// "Compilation, with the other RDATE values", and the ends "after DTEND is
/// compared with DTSTART", "in the order written, each with its end label first
/// and then the comparison".
#[test]
fn faults_of_periods_at_compilation_in_order() {
    let strict = Policy {
        gap: Gap::Error,
        overlap: Overlap::Error,
        ..PRE_TRANSITION
    };
    let not_later = Error::Invalid(Reason::EndNotLater);
    let missing = "20240310T023000";
    let repeated = "20241103T013000";
    let noon = "20240309T120000";
    let end_missing = format!("20240309T220000/{missing}");
    let end_repeated = format!("20241102T220000/{repeated}");
    let reversed = "20240604T120000/20240604T110000";
    let plain = |label| format!("RDATE;TZID=America/New_York:{label}");
    for (text, error) in [
        // Starts, among the other RDATE values in the order written.
        (
            new_york(
                noon,
                "",
                &[plain(repeated), local(&format!("{missing}/PT1H"))].join("\n"),
            ),
            Error::RepeatedTime,
        ),
        (
            new_york(
                noon,
                "",
                &[local(&format!("{missing}/PT1H")), plain(repeated)].join("\n"),
            ),
            Error::MissingTime,
        ),
        // A later RDATE and DTSTART come before an end.
        (
            new_york(noon, "", &[local(&end_missing), plain(repeated)].join("\n")),
            Error::RepeatedTime,
        ),
        (
            new_york(repeated, "", &local(&end_missing)),
            Error::RepeatedTime,
        ),
        // So does DTEND, and its comparison.
        (
            new_york(noon, repeated, &local(&end_missing)),
            Error::RepeatedTime,
        ),
        (
            new_york(noon, "20240309T110000", &local(&end_missing)),
            not_later.clone(),
        ),
        // The periods in order.
        (
            new_york(noon, "", &local(&format!("{end_missing},{reversed}"))),
            Error::MissingTime,
        ),
        (
            new_york(noon, "", &local(&format!("{reversed},{end_missing}"))),
            not_later.clone(),
        ),
        (
            new_york(noon, "", &local(&format!("{end_repeated},{end_missing}"))),
            Error::RepeatedTime,
        ),
    ] {
        assert_refused(NEW_YORK, strict, &text, error);
    }
    // "A period is checked whether or not an EXDATE removes its start".
    let excluded = format!(
        "{}\nEXDATE;TZID=America/New_York:{missing}",
        local("20240310T023000/20240310T031500")
    );
    let text = new_york(noon, "", &excluded);
    assert_refused(NEW_YORK, PRE_TRANSITION, &text, not_later);
}

/// "An end outside the supported years is `OutOfRange`", and a computed one
/// "only when it is reported".
#[test]
fn a_period_that_ends_after_the_last_second() {
    let west = || table("Z", -5 * HOUR, &[]);
    let compile = |end: &str| {
        let text = format!(
            "DTSTART;TZID=Z:20240101T000000\nRDATE;TZID=Z;VALUE=PERIOD:99991231T180000/{end}"
        );
        Schedule::parse(&text)
            .unwrap()
            .compile_in(west(), PRE_TRANSITION)
    };
    // 18:00 is 23:00Z, and 20:00 is in the year 10000.
    let refused = compile("99991231T200000").map(|_| ());
    assert_eq!(refused, Err(Error::OutOfRange));
    let start = at("99991231T230000Z");
    let plan = compile("99991231T185959").unwrap();
    assert_eq!(plan.end_of(start, WORK), Ok(Some(at(LAST))));
    let plan = compile("PT1H").unwrap();
    assert_eq!(plan.end_of(start, WORK), Err(Error::OutOfRange));
    assert_eq!(plan.matches(start, WORK), Ok(true));
    let first = at("20240101T050000Z");
    assert_eq!(plan.end_of(first, WORK), Ok(Some(first)));
}

/// "two periods are equal if the starts are written alike, in basis and time,
/// and the ends are equal date-times or equal pairs (d, t)".
#[test]
fn periods_compare_as_written() {
    let schedule = |lines: &str| Schedule::parse(&new_york(A, "", lines)).expect(lines);
    let period = |text: &str| schedule(&local(text));
    let hour = period("20240604T120000/PT1H");
    assert_eq!(hour, period("20240604T120000/PT60M"));
    let week = period("20240604T120000/P1W");
    assert_eq!(week, period("20240604T120000/P7D"));
    let day = period("20240604T120000/P1D");
    for other in [
        "20240604T120000/PT24H",
        "20240604T120000/20240605T120000",
        "20240604T130000/P1D",
        "20240604T120000/P1D,20240604T120000/PT1H",
    ] {
        assert_ne!(day, period(other), "{other}");
    }
    assert_ne!(hour, schedule("RDATE;VALUE=PERIOD:20240604T160000Z/PT1H"));
    let plain = "RDATE;TZID=America/New_York:20240604T120000";
    assert_ne!(hour, schedule(plain));
    let both = schedule(&format!("{plain}\n{}", local("20240604T120000/PT1H")));
    assert_ne!(hour, both);
    // Values compare as sets.
    let (a, b) = ("20240604T120000/PT1H", "20240604T120000/PT2H");
    assert_eq!(period(&format!("{a},{b}")), period(&format!("{b},{a},{b}")));
    use std::hash::{BuildHasher, RandomState};
    let state = RandomState::new();
    let hash = |s: &Schedule| state.hash_one(s);
    assert_eq!(hash(&hour), hash(&period("20240604T120000/PT60M")));
    assert_eq!(
        hash(&period(&format!("{a},{b}"))),
        hash(&period(&format!("{b},{a},{b}")))
    );
}

/// "Take the event of June 3 12:00 without a rule, with an EXDATE for it and
/// the periods June 4 18:00/PT30M and June 4 18:00/PT2H."
#[test]
fn a_period_is_an_explicit_date_for_known_empty() {
    let periods = local("20240604T180000/PT30M,20240604T180000/PT2H");
    let exdate = "\nEXDATE;TZID=America/New_York:20240603T120000";
    let evening = at("20240604T220000Z");
    for zone in zones(NEW_YORK) {
        let compile = |more: &str| {
            let rest = format!("{periods}{exdate}{more}");
            let schedule = Schedule::parse(&new_york("20240603T120000", "", &rest));
            schedule
                .unwrap()
                .compile_in(zone.clone(), PRE_TRANSITION)
                .unwrap()
        };
        let plan = compile("");
        assert_eq!(plan.next(at("20240101T000000Z"), 1), Ok(Next::At(evening)));
        assert_eq!(plan.next(evening, WORK), Ok(Next::Exhausted));
        let window = at("20240604T000000Z")..at("20240606T000000Z");
        let limits = |work| Limits { items: 9, work };
        let page = plan.overlapping(window.clone(), limits(2)).unwrap();
        let [item] = page.items() else { panic!() };
        assert_eq!(
            (item.start(), item.end()),
            (evening, at("20240605T000000Z"))
        );
        let short = plan.overlapping(window, limits(1));
        assert_eq!(short, Err(Error::BudgetExceeded));
        let empty = compile(",20240604T180000");
        assert_eq!(empty.next(evening, 0), Ok(Next::KnownEmpty));
    }
}

/// "A `Z` on a line with TZID is `Invalid` before its seconds are read [...] The
/// same holds for the start and the end of a period." The parameters of a line
/// "are read from left to right, and all of them before the value".
#[test]
fn faults_of_a_period_line_and_its_parameters() {
    let invalid = Error::Invalid;
    let tz = "TZID=America/New_York";
    for (line, error) in [
        (
            format!("RDATE;{tz}:20240604T160060Z"),
            invalid(Reason::DateParameters),
        ),
        (
            format!("RDATE;{tz};VALUE=PERIOD:20240604T160060Z/PT0S"),
            invalid(Reason::DateParameters),
        ),
        (
            format!("RDATE;{tz};VALUE=PERIOD:20240604T120000/20240604T170060Z"),
            invalid(Reason::DateParameters),
        ),
        (
            "RDATE;VALUE=PERIOD;VALUE=PERIOD:x".into(),
            invalid(Reason::DuplicateParameter),
        ),
        (
            "RDATE;VALUE=PERIOD;value=date:x".into(),
            invalid(Reason::DuplicateParameter),
        ),
        (
            "RDATE;VALUE=PERIOD;X-A=1:x".into(),
            Error::Unsupported(Reason::Parameter),
        ),
        (
            "RDATE;VALUE=PERIOD;TZID=:x".into(),
            invalid(Reason::EmptyParameter),
        ),
        // Two bases in one list, from left to right.
        (
            "RDATE:20240604T160000Z,20240604T120000,x".into(),
            Error::Unsupported(Reason::MixedTimeBases),
        ),
        (
            "RDATE:20240604T160000Z,x,20240604T120000".into(),
            invalid(Reason::DateTimeSyntax),
        ),
    ] {
        let text = new_york("20240603T120000", "", &format!("{line}\nX-A:1"));
        assert_eq!(refusal(&text), error, "{line}");
    }
    let two = "DTSTART:20240604T160000Z,20240604T120000";
    assert_eq!(refusal(two), Error::Unsupported(Reason::MixedTimeBases));
}

/// "A second of 60 belongs to the form of a value, so it comes before the basis."
/// "A quoted value of VALUE names no value type and is
/// `Unsupported(Reason::ValueType)`." "An empty parameter [...] is one without `=`."
#[test]
fn a_leap_second_a_quoted_value_type_and_an_empty_parameter() {
    let leap = Error::Unsupported(Reason::LeapSecond);
    let value_type = Error::Unsupported(Reason::ValueType);
    let empty = Error::Invalid(Reason::Parameter);
    let mixed = Error::Unsupported(Reason::MixedTimeBases);
    for (line, error) in [
        // Each is in another basis than the start as well.
        ("RDATE:20240604T120060", &leap),
        ("RDATE;VALUE=PERIOD:20240604T120060/PT1H", &leap),
        ("RDATE;VALUE=PERIOD:20240604T120000/20240604T130060Z", &leap),
        ("RDATE;VALUE=PERIOD:20240604T120000/PT1H", &mixed),
        ("RDATE;VALUE=\"PERIOD\":20240604T160000Z/PT1H", &value_type),
        ("RDATE;VALUE=PERIOD;:20240604T160000Z/PT1H", &empty),
        ("RDATE;:20240604T160000Z", &empty),
        ("EXDATE;:20240604T160000Z", &empty),
    ] {
        let text = new_york("20240603T120000", "", line);
        assert_eq!(&refusal(&text), error, "{line}");
    }
}
