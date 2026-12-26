//! The model's own tests for "UTC values on a zoned start" and "RDATE with
//! periods" in docs/rfc5545.md. Every expected value was derived by hand from the
//! sentence that the test quotes. New York changes from -05:00 to -04:00 at
//! 2024-03-10 07:00Z and back at 2024-11-03 06:00Z.
use super::*;

const NY: &str = "America/New_York";
const DEFAULT: Policy = PRE_TRANSITION;
const GAP_SKIP: Policy = with(Gap::Skip, Fold::Earlier);
const GAP_ERROR: Policy = with(Gap::Reject, Fold::Earlier);
const LATER: Policy = with(Gap::Forward, Fold::Later);
const BOTH: Policy = with(Gap::Forward, Fold::Both);

const fn with(gap: Gap, fold: Fold) -> Policy {
    Policy { gap, fold }
}

/// Lines are separated by a space. `@` is a TZID of New York and `%` a list of
/// periods, so `RDATE%@` is one with both.
fn long(text: &str) -> String {
    text.replace('%', ";VALUE=PERIOD")
        .replace('@', ";TZID=America/New_York:")
        .replace(' ', "\n")
}

fn compiled(text: &str, name: &str, policy: Policy) -> Result<Plan, Fault> {
    read(&long(text))?.compile(&zone(name), policy)
}

/// Month, day and time of a start and its end in UTC. A zero length has no end.
fn all_in(text: &str, name: &str, policy: Policy) -> Result<String, Fault> {
    let source = Source::from(compiled(text, name, policy)?);
    let brief = |t| shown(t)[4..13].to_string();
    let items = source.occurrences(LAST + 1).into_iter();
    let items = items.map(|(s, e)| match s == e {
        true => brief(s),
        false => format!("{}-{}", brief(s), brief(e)),
    });
    Ok(items.collect::<Vec<_>>().join(" "))
}

fn all(text: &str, policy: Policy) -> Result<String, Fault> {
    all_in(text, NY, policy)
}

#[track_caller]
fn same(text: &str, policy: Policy, want: &str) {
    assert_eq!(all(text, policy).as_deref(), Ok(want), "{text}");
}

#[track_caller]
fn fails(text: &str, want: Fault) {
    assert_eq!(read(&long(text)).unwrap_err(), want, "{text}");
}

#[track_caller]
fn fails_later(text: &str, policy: Policy, want: Fault) {
    assert!(read(&long(text)).is_ok(), "{text}");
    assert_eq!(compiled(text, NY, policy).unwrap_err(), want, "{text}");
}

// ---------------------------------------------------------------- UTC values

/// 12:00 daily: March 9 17:00Z, March 10 and 11 16:00Z.
const NOONS: &str = "DTSTART@20240309T120000 RRULE:FREQ=DAILY;COUNT=3";
/// 01:30 daily: November 2 05:30Z, November 3 05:30Z, November 4 06:30Z.
const NIGHTS: &str = "DTSTART@20241102T013000 RRULE:FREQ=DAILY;COUNT=3";

/// "The value is an instant. An EXDATE removes the start at that instant, and an
/// RDATE adds it."
#[test]
fn a_utc_value_is_an_instant() {
    let noons = |line: &str| all(&format!("{NOONS} {line}"), DEFAULT).unwrap();
    assert_eq!(noons("EXDATE:20240310T160000Z"), "0309T1700 0311T1600");
    let unchanged = "0309T1700 0310T1600 0311T1600";
    // 13:00 EDT.
    assert_eq!(noons("EXDATE:20240310T170000Z"), unchanged);
    assert_eq!(
        noons("RDATE:20240310T180000Z"),
        "0309T1700 0310T1600 0310T1800 0311T1600"
    );
    // The two forms on separate lines, and lowercase.
    assert_eq!(
        noons("EXDATE:20240310t160000z EXDATE@20240311T120000"),
        "0309T1700"
    );
    // One pass of a repeated hour. A zoned EXDATE removes both.
    let nights = |line: &str| all(&format!("{NIGHTS} {line}"), BOTH).unwrap();
    assert_eq!(
        nights("EXDATE:20241103T063000Z"),
        "1102T0530 1103T0530 1104T0630"
    );
    assert_eq!(nights("EXDATE@20241103T013000"), "1102T0530 1104T0630");
    // The zoned label is 06:30Z under Later.
    let text = format!("{NIGHTS} EXDATE:20241103T053000Z");
    same(&text, LATER, "1102T0530 1103T0630 1104T0630");
}

/// "A UTC value never meets the gap or the overlap policy, so it cannot raise
/// MissingTime or RepeatedTime, is never skipped and is always one instant."
#[test]
fn a_utc_value_is_never_resolved() {
    let text = "DTSTART@20240309T120000 RDATE:20240310T073000Z";
    same(text, STRICT, "0309T1700 0310T0730");
    same(text, GAP_SKIP, "0309T1700 0310T0730");
    let text = "DTSTART@20241102T120000 RDATE:20241103T053000Z";
    same(text, STRICT, "1102T1600 1103T0530");
    same(text, BOTH, "1102T1600 1103T0530");
    let text = "DTSTART@20241102T120000 RDATE:20241103T063000Z EXDATE:20241103T053000Z";
    same(text, STRICT, "1102T1600 1103T0630");
}

/// "The zone, the policy, and the length of the event with its days are those of the
/// zoned start. [...] it merges with an equal instant, and COUNT and UNTIL do not see
/// it."
#[test]
fn a_utc_start_has_the_length_and_the_zone_of_the_event() {
    // 13:00 to 13:00 over the change: 23 hours.
    same(
        "DTSTART@20240308T120000 DURATION:P1D RDATE:20240309T180000Z",
        DEFAULT,
        "0308T1700-0309T1700 0309T1800-0310T1700",
    );
    same(
        &format!("{NOONS} RDATE:20240310T160000Z"),
        DEFAULT,
        "0309T1700 0310T1600 0311T1600",
    );
    same(
        "DTSTART@20240309T120000 RRULE:FREQ=DAILY;UNTIL=20240310T160000Z RDATE:20240320T000000Z",
        DEFAULT,
        "0309T1700 0310T1600 0320T0000",
    );
}

/// "Any instant in years 1 through 9999 is accepted, also if its reading in the zone
/// is not in them." The first is December 31 of year 0 in New York, where a day has
/// 86,400 seconds then.
#[test]
fn a_utc_value_can_be_read_in_year_0() {
    let text = "DTSTART@20240309T120000 DURATION:P1D RDATE:00010101T000000Z";
    let plan = compiled(text, NY, STRICT).unwrap();
    assert_eq!(Source::from(plan).end_of(FIRST), Ok(Some(FIRST + DAY)));
    let text = "DTSTART@20240309T120000 RDATE:99991231T235959Z";
    let plan = compiled(text, NY, STRICT).unwrap();
    assert_eq!(Source::from(plan).end_of(LAST), Ok(Some(LAST)));
    // "As for a local label that leaves the years": 04:00Z of the next day.
    let text = "DTSTART@20240309T120000 RDATE@99991231T230000";
    fails_later(text, STRICT, Fault::OutOfRange);
}

/// "What stays refused, each time with Unsupported(Reason::MixedTimeBases)".
#[test]
fn other_mixtures_stay_refused() {
    for text in [
        "DTSTART@20240603T120000 DTEND:20240603T130000",
        "DTSTART:20240603T120000 DTEND:20240603T170000Z",
        "DTSTART:20240603T120000 DTEND;TZID=Europe/Berlin:20240603T190000",
        "DTSTART@20240603T120000 EXDATE;TZID=Europe/Berlin:20240604T180000",
        "DTSTART@20240603T120000 EXDATE:20240604T120000",
        "DTSTART@20240603T120000 EXDATE;VALUE=DATE:20240604",
        "DTSTART:20240603T160000Z EXDATE@20240604T120000",
        "DTSTART:20240603T120000 EXDATE:20240604T160000Z",
        "DTSTART;VALUE=DATE:20240603 RDATE:20240604T160000Z",
        // "On that line or an earlier one."
        "DTSTART@20240603T120000 RDATE:20240604T160000Z,20240605T120000",
        "RDATE:20240604T160000Z,20240605T120000",
    ] {
        fails(text, Fault::MixedTimeBases);
    }
}

/// "A Z on a line with TZID stays Invalid. [...] So a UTC value and a zoned value need
/// separate lines."
#[test]
fn a_z_on_a_line_with_a_zone_is_invalid() {
    fails("DTSTART@20240603T120000Z", Fault::Invalid);
    for value in ["20240604T160000Z", "20240604T120000,20240604T160000Z"] {
        fails(
            &format!("DTSTART@20240603T120000 RDATE@{value}"),
            Fault::Invalid,
        );
    }
}

/// "A line has the fault if the basis of one of its values differs from that of any
/// date before it". `DURATION:P`, an Invalid line, shows which line is reported.
#[test]
fn the_line_with_another_basis() {
    let (utc, ny) = ("EXDATE:20240604T160000Z", "EXDATE@20240604T120000");
    let start = "DTSTART@20240603T120000";
    let bad = "DURATION:P";
    for text in [
        format!("{utc} {start}"),
        format!("{utc} {ny} {start}"),
        format!("{ny} {utc} {start}"),
        format!("{start} {utc} {ny}"),
    ] {
        assert!(read(&long(&text)).is_ok(), "{text}");
    }
    for (before, line) in [
        // It differs from the second line.
        (format!("{utc} {ny}"), "DTSTART:20240603T160000Z"),
        (
            format!("{utc} {start}"),
            "RDATE;TZID=Europe/Berlin:20240604T180000",
        ),
        (start.to_string(), "DTEND:20240603T130000"),
        (format!("{utc} {start}"), "DTEND:20240603T130000"),
        (utc.to_string(), "DTSTART:20240603T120000"),
        (utc.to_string(), "DTSTART;VALUE=DATE:20240603"),
        // A DTSTART in UTC is no exception.
        ("DTSTART:20240603T160000Z".to_string(), ny),
        ("DTEND:20240603T130000".to_string(), start),
    ] {
        fails(&format!("{before} {line} {bad}"), Fault::MixedTimeBases);
        fails(&format!("{before} {bad} {line}"), Fault::Invalid);
    }
    // "Without any DTSTART the first two lines are the fault of a missing DTSTART".
    fails(&format!("{utc} {ny}"), Fault::Invalid);
}

/// "After lexical recognition, second 60 yields Unsupported even if another field is
/// out of range." (docs/engine.md)
#[test]
fn a_second_of_60_in_a_date() {
    let start = "DTSTART@20240603T120000";
    fails(
        &format!("{start} RDATE:20240604T160060Z"),
        Fault::LeapSecond,
    );
    fails(
        &format!("{start} EXDATE:20249904T160060Z"),
        Fault::LeapSecond,
    );
    fails(&format!("{start} RDATE:20240604T1600Z"), Fault::Invalid);
    fails(&format!("{start} RDATE:20240604T160061Z"), Fault::Invalid);
}

// ---------------------------------------------------------------- reading a period

/// June 3, 4 and 5 from 16:00Z to 17:00Z.
const NOON: &str = "DTSTART@20240603T120000 DTEND@20240603T130000 RRULE:FREQ=DAILY;COUNT=3";
const START: &str = "DTSTART@20240603T120000";

fn noon(rest: &str) -> String {
    format!("{NOON} {rest}")
}

/// "A period is a date-time, a /, and either a date-time or a dur-value. A line can
/// hold several, and both forms". The list is the one of §3.8.5.2.
#[test]
fn a_list_of_periods() {
    let list = "19960403T020000Z/19960403T040000Z,19960404T010000Z/PT3H";
    let text = format!("DTSTART:19960402T010000Z DURATION:PT1H RDATE%:{list}");
    let want = "0402T0100-0402T0200 0403T0200-0403T0400 0404T0100-0404T0400";
    assert_eq!(all_in(&text, "UTC", DEFAULT).as_deref(), Ok(want));
    // Either order of the parameters, and lowercase letters.
    let want = "0603T1600 0604T2200-0604T2330";
    for line in [
        "RDATE%@20240604T180000/20240604T193000",
        "RDATE;TZID=America/New_York;VALUE=PERIOD:20240604T180000/PT1H30M",
        "RDATE%:20240604t220000z/+pt90m",
    ] {
        same(&format!("{START} {line}"), DEFAULT, want);
    }
}

/// "A / in an RDATE without it is Invalid, as today, and so is a value without / in an
/// RDATE with it. A date is no date-time". "A leading - and a total of zero are
/// Invalid."
#[test]
fn bad_periods() {
    for line in [
        "RDATE@20240604T180000/20240604T193000",
        "RDATE:20240604T220000Z/PT1H",
        "RDATE%@20240604T180000",
        "RDATE%:20240604/20240605",
        "RDATE%@20240604/PT1H",
        "RDATE%@20240604T180000/20240605",
        "RDATE%@20240604T180000/",
        "RDATE%@/PT1H",
        "RDATE%@",
        "RDATE%@20240604T180000/PT1H,",
        "RDATE%@20240604T180000/PT1H/PT1H",
        "RDATE%@20240604T180000/-PT1H",
        "RDATE%@20240604T180000/PT0S",
        "RDATE%@20240604T180000/P1W2D",
        "RDATE%@20240604T180000/PT1H30S",
        "RDATE%@20240631T180000/PT1H",
        // "A Z at the start or the end of a period on a line with TZID is Invalid".
        "RDATE%@20240604T220000Z/PT1H",
        "RDATE%@20240604T180000/20240604T233000Z",
        "RDATE%@20240604T220000Z/20240604T233000Z",
    ] {
        fails(&format!("{START} {line}"), Fault::Invalid);
    }
}

/// "Both date-times of a period have one basis." "A DATE event with a period is
/// Unsupported(Reason::MixedTimeBases)". Else the bases are "those of RDATE".
#[test]
fn bases_of_a_period() {
    for text in [
        "DTSTART@20240603T120000 RDATE%:20240604T160000Z/20240604T130000",
        "DTSTART:20240603T160000Z RDATE%:20240604T160000Z/20240604T173000",
        "DTSTART:20240603T120000 RDATE%:20240604T120000/20240604T173000Z",
        "DTSTART;VALUE=DATE:20240603 RDATE%@20240604T180000/20240604T193000",
        "DTSTART;VALUE=DATE:20240603 RDATE%:20240604T180000Z/PT1H",
        "RDATE%:20240604T180000/PT1H DTSTART;VALUE=DATE:20240603",
        "DTSTART@20240603T120000 RDATE%:20240604T120000/PT1H",
        "DTSTART@20240603T120000 RDATE%;TZID=Europe/Berlin:20240604T120000/PT1H",
        "DTSTART:20240603T160000Z RDATE%@20240604T120000/PT1H",
        "DTSTART:20240603T120000 RDATE%:20240604T120000Z/PT1H",
    ] {
        fails(text, Fault::MixedTimeBases);
    }
    let text = "RDATE%:20240604T220000Z/PT1H EXDATE@20240604T120000 DTSTART@20240603T120000";
    same(text, DEFAULT, "0603T1600 0604T2200-0604T2300");
}

/// "EXDATE, DTSTART and DTEND with VALUE=PERIOD stay Unsupported(Reason::ValueType)."
#[test]
fn only_rdate_takes_periods() {
    for name in ["EXDATE", "DTSTART", "DTEND"] {
        for value in [":20240604T220000Z/PT1H", "@20240604T180000/PT1H", ":x"] {
            fails(&format!("{START} {name}%{value}"), Fault::ValueType);
        }
    }
}

// ---------------------------------------------------------------- the length of a member

/// "start/end: exact, t = R(end) - R(start), where a UTC value is already an instant".
/// "start/duration: nominal".
#[test]
fn the_two_lengths_of_a_period() {
    for (period, want) in [
        // 12:00 EST to 12:00 EDT, 23 hours.
        ("@20240309T120000/20240310T120000", "0309T1700-0310T1600"),
        ("@20240309T120000/P1D", "0309T1700-0310T1600"),
        ("@20240309T120000/PT24H", "0309T1700-0310T1700"),
        // "The days of a UTC period on a zoned start are counted in the zone."
        (":20240309T170000Z/P1D", "0309T1700-0310T1600"),
        (":20240309T170000Z/P1DT2H", "0309T1700-0310T1800"),
        (":20240309T170000Z/20240310T170000Z", "0309T1700-0310T1700"),
        // 12:00 EDT to 12:00 EST, 25 hours.
        ("@20241102T120000/P1D", "1102T1600-1103T1700"),
        // The start is 03:30 EDT.
        ("@20240310T023000/PT1H", "0310T0730-0310T0830"),
        ("@20240310T023000/P1D", "0310T0730-0311T0730"),
        // The end is 03:30 EDT.
        ("@20240309T220000/20240310T023000", "0310T0300-0310T0730"),
        // One second pass.
        (":20241103T063000Z/PT1H", "1103T0630-1103T0730"),
    ] {
        same(
            &format!("DTSTART@20240101T120000 RDATE%{period}"),
            DEFAULT,
            &format!("0101T1700 {want}"),
        );
    }
    // The same days in UTC have 86,400 seconds.
    let text = "DTSTART:20240101T170000Z RDATE%:20240309T170000Z/P1D";
    let want = Ok("0101T1700 0309T1700-0310T1700");
    assert_eq!(all_in(text, "UTC", DEFAULT).as_deref(), want);
}

/// "R [...] with the zone and policy of the plan": the end 01:30 on November 3 is
/// 05:30Z or, under Later, 06:30Z. The same for one that is computed.
#[test]
fn the_end_of_a_period_follows_the_policy() {
    for period in ["20241102T013000/20241103T013000", "20241102T013000/P1D"] {
        let text = format!("DTSTART@20240101T120000 RDATE%@{period}");
        same(&text, DEFAULT, "0101T1700 1102T0530-1103T0530");
        same(&text, LATER, "0101T1700 1102T0530-1103T0630");
    }
}

/// "Under the overlap policy Both a label can be two starts. Each then has the length
/// measured from R(start)". "None, one or two."
#[test]
fn a_period_can_have_two_starts_or_none() {
    let period = |period: &str| format!("DTSTART@20240101T120000 RDATE%@{period}");
    same(
        &period("20241103T013000/20241103T023000"),
        BOTH,
        "0101T1700 1103T0530-1103T0730 1103T0630-1103T0830",
    );
    same(
        &period("20241103T013000/P1D"),
        BOTH,
        "0101T1700 1103T0530-1104T0630 1103T0630-1104T0630",
    );
    same(&period("20240310T023000/PT1H"), GAP_SKIP, "0101T1700");
}

/// "Floating Mar 10 01:30/03:30": the zone of the projection measures the length.
#[test]
fn a_floating_period_has_the_length_of_its_projection() {
    let text = "DTSTART:20240101T120000 RDATE%:20240310T013000/20240310T033000";
    let there = |name| all_in(text, name, DEFAULT).unwrap();
    assert_eq!(there(NY), "0101T1700 0310T0630-0310T0730");
    assert_eq!(there("Europe/London"), "0101T1200 0310T0130-0310T0330");
}

/// "P(s) empty: the end of s with the length of the event, otherwise: the latest of
/// the ends of s with the lengths of P(s)".
#[test]
fn a_period_replaces_the_length_at_its_start() {
    let three = |four: &str| format!("0603T1600-0603T1700 {four} 0605T1600-0605T1700");
    // "It applies to a shorter period too."
    same(
        &noon("RDATE%@20240604T120000/PT30M"),
        DEFAULT,
        &three("0604T1600-0604T1630"),
    );
    // "Two periods with one start give the later end [...] in either order."
    for list in [
        "20240604T120000/PT30M,20240604T120000/PT2H",
        "20240604T120000/PT2H,20240604T120000/PT30M",
    ] {
        let want = three("0604T1600-0604T1800");
        same(&noon(&format!("RDATE%@{list}")), DEFAULT, &want);
    }
    // "DTSTART and a plain RDATE at the start of a period give way in the same manner."
    same(
        "DTSTART@20240603T120000 DURATION:PT1H RDATE@20240604T180000 \
         RDATE%@20240604T180000/PT30M,20240603T120000/PT10M",
        DEFAULT,
        "0603T1600-0603T1610 0604T2200-0604T2230",
    );
    // "The same start is the same instant": 02:30 is 03:30 EDT.
    same(
        "DTSTART@20240310T033000 DURATION:PT1H RDATE%@20240310T023000/PT2H",
        DEFAULT,
        "0310T0730-0310T0930",
    );
    // "The ends are compared, not the lengths." A day has 23 hours, then 25.
    let ends = |day: &str| format!("DTSTART@20240101T120000 RDATE%@{day}/PT24H,{day}/P1D");
    same(
        &ends("20240309T120000"),
        DEFAULT,
        "0101T1700 0309T1700-0310T1700",
    );
    same(
        &ends("20241102T120000"),
        DEFAULT,
        "0101T1700 1102T1600-1103T1700",
    );
}

/// "A set of this series and the plain noon series has June 4 from 16:00Z to 17:00Z."
#[test]
fn a_set_takes_the_latest_end_of_its_members() {
    let member = |text: &str| -> Source { compiled(text, NY, DEFAULT).unwrap().into() };
    let short = noon("RDATE%@20240604T120000/PT30M");
    let set = Source::Set(vec![
        (Side::Include, member(&short)),
        (Side::Include, member(NOON)),
    ]);
    let four = instant("20240604T160000Z");
    assert_eq!(member(&short).end_of(four), Ok(Some(four + 1_800)));
    assert_eq!(set.end_of(four), Ok(Some(four + 3_600)));
}

/// "A length can still be attached, and it becomes the length of the event."
#[test]
fn a_length_attached_beside_a_period() {
    let text = format!("{START} RDATE%@20240604T180000/PT2H");
    same(&text, DEFAULT, "0603T1600 0604T2200-0605T0000");
    let plan = compiled(&text, NY, DEFAULT).unwrap();
    let source = Source::from(plan.attach(Length::new(0, 3_600)).unwrap());
    let [three, four] = ["20240603T160000Z", "20240604T220000Z"].map(instant);
    let want = BTreeMap::from([(three, three + 3_600), (four, four + 7_200)]);
    assert_eq!(source.occurrences(LAST + 1), want);
    let given = compiled(&noon("RDATE%@20240604T180000/PT2H"), NY, DEFAULT).unwrap();
    assert_eq!(
        given.attach(Length::new(0, 3_600)).unwrap_err(),
        Fault::Invalid
    );
}

// ---------------------------------------------------------------- exclusions and bounds

/// "An EXDATE is compared with the start of a period and never with its end or a time
/// inside it." "The generated hour does not come back."
#[test]
fn an_exclusion_removes_a_period_by_its_start() {
    let plain = "0603T1600-0603T1700 0604T1600-0604T1700 0605T1600-0605T1700";
    let evening = |line: &str| noon(&format!("RDATE%@20240604T180000/20240604T193000 {line}"));
    same(&evening("EXDATE@20240604T180000"), DEFAULT, plain);
    same(&evening("EXDATE:20240604T220000Z"), DEFAULT, plain);
    for inside in ["190000", "193000"] {
        same(
            &evening(&format!("EXDATE@20240604T{inside}")),
            DEFAULT,
            "0603T1600-0603T1700 0604T1600-0604T1700 0604T2200-0604T2330 0605T1600-0605T1700",
        );
    }
    same(
        &noon("RDATE%@20240604T120000/PT30M EXDATE@20240604T120000"),
        DEFAULT,
        "0603T1600-0603T1700 0605T1600-0605T1700",
    );
}

/// "A period spends no COUNT and is not cut off by UNTIL, and one that equals a
/// generated start does not refill the count". "So is a period before DTSTART".
#[test]
fn count_and_until_do_not_see_periods() {
    same(
        &noon("RDATE%@20240604T120000/PT2H"),
        DEFAULT,
        "0603T1600-0603T1700 0604T1600-0604T1800 0605T1600-0605T1700",
    );
    same(
        "DTSTART@20240603T120000 DURATION:PT1H RRULE:FREQ=DAILY;UNTIL=20240604T160000Z \
         RDATE%@20240610T120000/PT2H,20240531T120000/PT2H",
        DEFAULT,
        "0531T1600-0531T1800 0603T1600-0603T1700 0604T1600-0604T1700 0610T1600-0610T1800",
    );
}

/// "Two periods are equal if the starts are written alike, in basis and time, and the
/// ends are equal date-times or equal pairs (d, t)." "A UTC and a zoned RDATE or EXDATE
/// are not equal, even if they name one instant." "RDATE and EXDATE values compare as
/// sets." (docs/engine.md)
#[test]
fn equal_dates() {
    let equal = |a: &str, b: &str| {
        let [a, b] = [a, b].map(|line| read(&long(&format!("{START} {line}"))).unwrap());
        assert_eq!(a.same_dates(&b), b.same_dates(&a));
        a.same_dates(&b)
    };
    let period = |end: &str| format!("RDATE%@20240604T180000/{end}");
    assert!(equal(&period("PT60M"), &period("PT1H")));
    assert!(equal(&period("P7D"), &period("P1W")));
    assert!(!equal(&period("P1D"), &period("PT24H")));
    assert!(!equal(&period("20240604T190000"), &period("PT1H")));
    assert!(!equal(&period("PT1H"), "RDATE%:20240604T220000Z/PT1H"));
    assert!(!equal(&period("PT1H"), "RDATE@20240604T180000"));
    let two = "RDATE%@20240604T180000/PT1H,20240605T180000/PT2H";
    let turned = "RDATE%@20240605T180000/PT2H RDATE%@20240604T180000/PT1H,20240604T180000/PT60M";
    assert!(equal(two, turned));
    let zoned = "EXDATE@20240604T120000";
    assert!(!equal("EXDATE:20240604T160000Z", zoned));
    assert!(!equal("RDATE@20240604T120000", zoned));
    assert!(equal("EXDATE@20240604T120000,20240604T120000", zoned));
}

// ---------------------------------------------------------------- faults

/// "The values of a line are read from left to right, each with its form first, then
/// its basis, then the comparison of a UTC end."
#[test]
fn the_first_fault_of_a_line_of_periods() {
    let utc = |list: &str, want| fails(&format!("DTSTART:20240603T160000Z RDATE%:{list}"), want);
    let floating = "20240604T120000/PT1H";
    let equal = "20240604T160000Z/20240604T160000Z";
    let good = "20240604T160000Z/PT1H";
    utc("20240604T120000/PT0S", Fault::Invalid);
    utc(&format!("{floating},x"), Fault::MixedTimeBases);
    utc(&format!("x,{floating}"), Fault::Invalid);
    utc(&format!("{good},{floating}"), Fault::MixedTimeBases);
    utc(&format!("{equal},{floating}"), Fault::Invalid);
    utc(&format!("{floating},{equal}"), Fault::MixedTimeBases);
    // "Invalid for a UTC end is a fault of its line", also on a zoned start.
    for end in ["20240604T160000Z", "20240604T155959Z"] {
        let line = format!("RDATE%:20240604T160000Z/{end}");
        fails(&format!("{START} {line} DTEND:x"), Fault::Invalid);
        let later = "RDATE:20240604T120000";
        fails(&format!("{START} {line} {later}"), Fault::Invalid);
        fails(&format!("{START} {later} {line}"), Fault::MixedTimeBases);
    }
}

/// "The start of a period is read before its end." "A value without a / is no period.
/// That is a fault of its form and comes before its start is read".
#[test]
fn a_second_of_60_in_a_period() {
    let zoned = |line: &str, want| fails(&format!("{START} {line}"), want);
    zoned("RDATE%:20240604T160060Z/PT0S", Fault::LeapSecond);
    zoned("RDATE%:20240604T160060Z", Fault::Invalid);
    zoned("RDATE%@20240604T180060/PT1H", Fault::LeapSecond);
    zoned("RDATE%@20240604T180000/20240604T190060", Fault::LeapSecond);
    zoned("RDATE%@2024060T180000/20240604T190060", Fault::Invalid);
    // Reading comes before the basis.
    zoned("RDATE%:20240604T180060/PT1H", Fault::LeapSecond);
}

/// "Duration over the limit: OutOfRange, after the length of the event is checked
/// against it, before the rule is bound to its start". P3652059D is 315,537,897,600 s.
#[test]
fn the_limit_of_a_period() {
    let long = "RDATE%:20240604T160000Z/P3652059D";
    fails(&format!("{START} {long}"), Fault::OutOfRange);
    // 12:00 is no instance of the rule. This is checked last.
    let rule = "RRULE:FREQ=DAILY;BYHOUR=1";
    fails(&format!("{START} {rule}"), Fault::Unsynchronized);
    fails(&format!("{START} {rule} {long}"), Fault::OutOfRange);
    // It is no fault of its line.
    fails(&format!("{long} {START} DURATION:P"), Fault::Invalid);
    fails(&format!("{long} {START} RRULE:FREQ=x"), Fault::Invalid);
    fails(long, Fault::Invalid);
    // "P3652058D is accepted, and its end is out of range only when it is reported."
    let text = format!("{START} RDATE%:20240604T160000Z/P3652058D");
    let source = Source::from(compiled(&text, NY, DEFAULT).unwrap());
    let [three, four] = ["20240603T160000Z", "20240604T160000Z"].map(instant);
    assert_eq!(source.end_of(three), Ok(Some(three)));
    let far = Answer::Fails(Fault::OutOfRange);
    assert_eq!(source.end_of(four), Err(far));
}

/// "Start in a gap or an overlap under an Error policy: compilation, with the other
/// RDATE values", which are after EXDATE and before DTSTART.
#[test]
fn the_start_of_a_period_under_an_error_policy() {
    // March 10 02:30 is missing. November 3 01:30 is repeated.
    let missing = "RDATE%@20240310T023000/PT1H";
    fails_later(
        &format!("DTSTART@20241103T013000 {missing}"),
        STRICT,
        Fault::MissingTime,
    );
    fails_later(
        &format!("DTSTART@20240309T120000 {missing} EXDATE@20241103T013000"),
        STRICT,
        Fault::RepeatedTime,
    );
    let repeated = "RDATE%@20241103T013000/20241103T040000";
    let text = format!("DTSTART@20240309T120000 {repeated}");
    fails_later(&text, STRICT, Fault::RepeatedTime);
}

/// "End in a gap or an overlap under an Error policy: compilation, after DTEND is
/// compared with DTSTART". "The periods are taken in the order written, each with its
/// end label first and then the comparison."
#[test]
fn the_ends_of_periods_are_checked_last_and_in_order() {
    let missing = "20240309T220000/20240310T023000";
    let repeated = "20241102T220000/20241103T013000";
    let earlier = "20240604T120000/20240604T110000";
    let ask = |list: &str, want| fails_later(&format!("{START} RDATE%@{list}"), STRICT, want);
    ask(missing, Fault::MissingTime);
    ask(repeated, Fault::RepeatedTime);
    ask(earlier, Fault::Invalid);
    ask(&format!("{missing},{earlier}"), Fault::MissingTime);
    ask(&format!("{earlier},{missing}"), Fault::Invalid);
    ask(&format!("{repeated},{missing}"), Fault::RepeatedTime);
    // The end label comes before the comparison: 02:30 is missing and not later.
    ask("20240310T033000/20240310T023000", Fault::MissingTime);
    // Every start is resolved before any end.
    let start = "20241103T013000/PT1H";
    ask(&format!("{missing},{start}"), Fault::RepeatedTime);
    // DTEND has a fault of each kind first.
    for (end, want) in [
        ("20240603T110000", Fault::Invalid),
        ("20241103T013000", Fault::RepeatedTime),
    ] {
        let text = format!("RDATE%@{missing} {START} DTEND@{end}");
        fails_later(&text, STRICT, want);
    }
}

/// "A period is checked whether or not an EXDATE removes its start or a policy skips
/// it." March 10 03:15 is 07:15Z, and 02:30 is 07:30Z.
#[test]
fn a_period_without_a_start_is_checked() {
    let short = format!("{START} RDATE%@20240310T023000/20240310T031500");
    fails_later(&short, DEFAULT, Fault::Invalid);
    let text = format!("{short} EXDATE@20240310T023000");
    fails_later(&text, DEFAULT, Fault::Invalid);
    fails_later(&short, GAP_SKIP, Fault::Invalid);
    // 04:00 is 08:00Z.
    let text = format!("{START} RDATE%@20240310T023000/20240310T040000");
    same(&text, GAP_SKIP, "0603T1600");
}

/// "An end outside the supported years is OutOfRange", when it is written. 23:00 on
/// the last day is 04:00Z of the next.
#[test]
fn a_written_end_after_the_last_year() {
    let period = |end: &str| format!("{START} RDATE%{end}");
    fails_later(
        &period("@99991230T120000/99991231T230000"),
        DEFAULT,
        Fault::OutOfRange,
    );
    let text = period(":99991230T120000Z/99991231T235959Z");
    let source = Source::from(compiled(&text, NY, DEFAULT).unwrap());
    let start = instant("99991230T120000Z");
    assert_eq!(source.end_of(start), Ok(Some(LAST)));
}

/// "A computed end raises no DST error".
#[test]
fn a_computed_end_of_a_period_raises_no_error() {
    let period = |list: &str| format!("DTSTART@20240101T120000 RDATE%@{list}");
    let text = period("20240309T220000/PT4H30M");
    same(&text, STRICT, "0101T1700 0310T0300-0310T0730");
    let text = period("20240309T023000/P1D");
    same(&text, STRICT, "0101T1700 0309T0730-0310T0730");
}

/// "The values of a plain RDATE or EXDATE list are read from left to right, each with
/// its form first and then its basis, as those of a period line."
#[test]
fn the_first_fault_of_a_plain_list() {
    let (floating, good) = ("20240604T120000", "20240604T160000Z");
    for name in ["RDATE", "EXDATE"] {
        let zoned = |list: String, want| fails(&format!("{START} {name}:{list}"), want);
        for bad in ["x", "20240631T120000", "20240604"] {
            zoned(format!("{floating},{bad}"), Fault::MixedTimeBases);
            zoned(format!("{good},{floating},{bad}"), Fault::MixedTimeBases);
            zoned(format!("{bad},{floating}"), Fault::Invalid);
            zoned(format!("{good},{bad},{floating}"), Fault::Invalid);
        }
        let leap = "20240604T160060Z";
        zoned(format!("{floating},{leap}"), Fault::MixedTimeBases);
        zoned(format!("{leap},{floating}"), Fault::LeapSecond);
    }
}

/// "The values of a list in DTSTART or DTEND are read from left to right, each finished
/// before the next: its form, its basis, and then whether it is a repetition. [...] With one
/// basis [...] the list is Invalid".
#[test]
fn a_list_where_one_date_belongs() {
    let (floating, utc) = ("20240604T120000", "20240604T160000Z");
    for before in ["DTSTART:", "DTSTART:20240603T160000Z DTEND:"] {
        fails(&format!("{before}{utc},{floating}"), Fault::MixedTimeBases);
        fails(
            &format!("{before}{utc},{floating},x"),
            Fault::MixedTimeBases,
        );
        fails(&format!("{before}{utc},x,{floating}"), Fault::Invalid);
        fails(
            &format!("{before}{utc},20240605T160060Z"),
            Fault::LeapSecond,
        );
        fails(&format!("{before}{utc},20240605T160000Z"), Fault::Invalid);
        // The second value is "the last one read".
        for third in [floating, "20240605T160060Z"] {
            let list = format!("{before}{utc},20240605T160000Z,{third}");
            fails(&list, Fault::Invalid);
        }
    }
    // "On whichever line it stands", and its basis before the repetition.
    let end = format!("DTSTART:20240603T160000Z DTEND:{utc}");
    for (second, want) in [
        ("20240604T160000Z,20240605T160000", Fault::Invalid),
        ("20240604T160000,20240605T160000Z", Fault::MixedTimeBases),
        ("20240604T160060Z,20240605T160000Z", Fault::LeapSecond),
    ] {
        fails(&format!("{end} DTEND:{second}"), want);
    }
    fails(&format!("DTSTART:{floating},{utc}"), Fault::MixedTimeBases);
    fails("DTSTART:20240604T120000,20240605T120000", Fault::Invalid);
}

/// "A Z on a line with TZID is Invalid before its seconds are read [...] The same holds
/// for the start and the end of a period."
#[test]
fn a_z_on_a_line_with_a_zone_comes_before_a_second_of_60() {
    let zoned = |line: &str, want| fails(&format!("{START} {line}"), want);
    for line in [
        "RDATE@20240604T160060Z",
        "EXDATE@20240604T160060z",
        "DTEND@20240604T160060Z",
        "RDATE%@20240604T160060Z/PT1H",
        "RDATE%@20240604T120000/20240604T170060Z",
    ] {
        zoned(line, Fault::Invalid);
    }
    fails("DTSTART@20240604T160060Z", Fault::Invalid);
    // The first value, and the start of a period, are read before the Z.
    zoned("RDATE@20240604T120060,20240604T160000Z", Fault::LeapSecond);
    zoned("RDATE%@20240604T120060/20240604T170000Z", Fault::LeapSecond);
}

/// "A parameter written twice is Invalid(DuplicateParameter), also if both are equal.
/// This concerns TZID and VALUE on DTSTART, DTEND, RDATE and EXDATE".
#[test]
fn a_repeated_parameter() {
    let ny = ";TZID=America/New_York";
    for twice in [
        format!("{ny}{ny}"),
        format!("{ny};TZID=Europe/Berlin"),
        format!("{ny};VALUE=DATE-TIME;VALUE=DATE-TIME"),
        format!(";VALUE=DATE-TIME{ny};VALUE=DATE-TIME"),
    ] {
        fails(&format!("DTSTART{twice}:20240603T120000"), Fault::Invalid);
        for name in ["DTEND", "RDATE", "EXDATE"] {
            let line = format!("{name}{twice}:20240604T120000");
            fails(&format!("{START} {line}"), Fault::Invalid);
        }
    }
    let line = format!("RDATE%%{ny}:20240604T120000/PT1H");
    fails(&format!("{START} {line}"), Fault::Invalid);
    // Before the value is read: another basis, a second of 60 and no date at all.
    for rest in [
        ";TZID=Europe/Berlin;TZID=Europe/Berlin:20240604T120000",
        ";TZID=America/New_York;TZID=America/New_York:20240604T120060",
        ";VALUE=DATE;VALUE=DATE:x",
    ] {
        fails(&format!("{START} RDATE{rest}"), Fault::Invalid);
    }
    // "DURATION takes no parameter. Any parameter is Unsupported(Reason::Parameter)".
    fails(&format!("{START} DURATION{ny}{ny}:PT1H"), Fault::Parameter);
}

/// "The parameters of these four lines are read from left to right, and all of them before
/// the value. Each has its own fault where it is read".
#[test]
fn the_first_fault_of_the_parameters() {
    let ny = "TZID=America/New_York";
    for name in ["DTEND", "EXDATE"] {
        for (list, want) in [
            ("VALUE=PERIOD;VALUE=PERIOD".to_string(), Fault::ValueType),
            (format!("VALUE=PERIOD;{ny};{ny}"), Fault::ValueType),
            (format!("{ny};{ny};VALUE=PERIOD"), Fault::Invalid),
            // "Whatever its value".
            ("VALUE=DATE;VALUE=PERIOD".to_string(), Fault::Invalid),
            ("VALUE=PERIOD;X-A=1".to_string(), Fault::ValueType),
            ("X-A=1;VALUE=PERIOD".to_string(), Fault::Parameter),
        ] {
            fails(&format!("{START} {name};{list}:20240604"), want);
        }
    }
    for name in ["DTEND", "RDATE", "EXDATE"] {
        for (list, want) in [
            ("X-A=1;X-A=1".to_string(), Fault::Parameter),
            (format!("X-A=1;{ny};{ny}"), Fault::Parameter),
            (format!("{ny};X-A=1;{ny}"), Fault::Parameter),
            (format!("{ny};{ny};X-A=1"), Fault::Invalid),
            ("VALUE=TEXT".to_string(), Fault::ValueType),
            (format!("VALUE=TEXT;{ny};{ny}"), Fault::ValueType),
        ] {
            fails(&format!("{START} {name};{list}:x"), want);
        }
    }
    fails(&format!("DTSTART;X-A=1;{ny};{ny}:x"), Fault::Parameter);
    // An RDATE takes periods, so there the repetition is the fault.
    fails(
        &format!("{START} RDATE%%:20240604T160000Z/PT1H"),
        Fault::Invalid,
    );
}

/// "One without = is Invalid(Parameter), a parameter with an empty value, quoted or not,
/// is Invalid(EmptyParameter) before its name is looked at".
#[test]
fn a_parameter_without_a_value() {
    for name in ["DTEND", "RDATE", "EXDATE"] {
        for (list, want) in [
            ("VALUE=DATE;VALUE=", Fault::Invalid),
            ("X-A=", Fault::Invalid),
            ("X-A=\"\"", Fault::Invalid),
            ("TZID=;X-A=1", Fault::Invalid),
            ("TZID=\"\";X-A=1", Fault::Invalid),
            ("VALUE=;X-A=1", Fault::Invalid),
            ("X-A;X-B=1", Fault::Invalid),
            ("TZID;X-B=1", Fault::Invalid),
            // The first of two parameters has its fault first.
            ("X-A=1;TZID=", Fault::Parameter),
            ("X-B=1;X-A", Fault::Parameter),
            // "A name other than TZID and VALUE, also an empty one".
            ("=1", Fault::Parameter),
            ("=", Fault::Invalid),
            ("VALUE=TEXT;TZID=", Fault::ValueType),
        ] {
            fails(&format!("{START} {name};{list}:x"), want);
        }
    }
    fails("DTSTART;TZID=;X-A=1:20240603T120000", Fault::Invalid);
    // DURATION and RRULE take no parameter, so any is Unsupported(Reason::Parameter).
    for line in [
        "DURATION;X-A=:PT1H",
        "RRULE;X-A=:FREQ=DAILY",
        "RRULE;X-A:FREQ=DAILY",
    ] {
        fails(&format!("{START} {line}"), Fault::Parameter);
    }
}

/// "accepts a quoted TZID, which can contain `:`, `;` or `,`. The quotes are not part of the
/// zone name."
#[test]
fn a_quoted_tzid_is_the_zone_without_the_quotes() {
    let quoted = |text: &str| text.replace('@', ";TZID=\"America/New_York\":");
    // 12:00 is 17:00Z on March 9 and 16:00Z from March 10.
    let noons = "0309T1700 0310T1600 0311T1600";
    same(&quoted(NOONS), DEFAULT, noons);
    // Lines with and without quotes have one basis.
    let without = quoted("EXDATE@20240310T120000");
    same(
        &format!("{NOONS} {without}"),
        DEFAULT,
        "0309T1700 0311T1600",
    );
    let end = format!(
        "{} DTEND@20240309T123000",
        quoted("DTSTART@20240309T120000")
    );
    same(&end, DEFAULT, "0309T1700-0309T1730");
}

/// "A line is malformed, Invalid(Reason::ContentLine), if it has no `:` outside quotes or
/// nothing before the first `:` or `;` [...] reported in line order and before an unknown
/// name is."
#[test]
fn a_malformed_line() {
    for line in [
        "DTSTART",
        "DTSTART;TZID=\"America/New_York:20240604T120000",
        ":x",
        ";A=1:x",
        ";A=1",
        "SUMMARY",
        "SUMMARY;X-A=\"a:b",
        "RRULE",
        "RRULE;X-A=\"a:FREQ=DAILY",
        "DURATION;X-A=\"a:PT1H",
    ] {
        fails(line, Fault::Invalid);
        fails(&format!("{START} {line}"), Fault::Invalid);
        // A line before it has its own fault first.
        let earlier = format!("{START} EXDATE;X-A=1:x {line}");
        fails(&earlier, Fault::Parameter);
        fails(&format!("{START} {line} EXDATE;X-A=1:x"), Fault::Invalid);
    }
}

/// "A quoted value of VALUE names no value type and is Unsupported(Reason::ValueType)."
#[test]
fn a_quoted_value_of_value() {
    for line in [
        "DTSTART;VALUE=\"DATE\":20240604",
        "DTSTART:20240603T160000Z DTEND;VALUE=\"DATE-TIME\":20240604T160000Z",
        "DTSTART:20240603T160000Z RDATE;VALUE=\"PERIOD\":20240604T160000Z/PT1H",
        "DTSTART:20240603T160000Z EXDATE;VALUE=\"date\";VALUE=DATE:x",
    ] {
        fails(line, Fault::ValueType);
    }
    fails("DTSTART;VALUE=\"\":20240604T160000Z", Fault::Invalid);
}

/// "A TZID with a quote other than the two around it is `Invalid(ParameterQuotes)`. Quotes in
/// another parameter are not judged."
#[test]
fn quotes_in_other_places() {
    for name in ["DTEND", "RDATE", "EXDATE"] {
        for (list, want) in [
            ("TZID=\"America/New_York", Fault::Invalid),
            ("X-A=a\"b", Fault::Invalid),
            ("VALUE=TEXT;X-A=\"", Fault::Invalid),
            ("TZID=\"America\"/New_York", Fault::Invalid),
            ("TZID=America\"/New\"_York", Fault::Invalid),
            ("TZID=\"America\"/New_York;X-A=1", Fault::Invalid),
            ("X-A=1;TZID=\"America\"/New_York", Fault::Parameter),
            ("X-A=a\"b\"", Fault::Parameter),
            ("X-A=\"b:c;d\"", Fault::Parameter),
        ] {
            fails(&format!("{START} {name};{list}:20240604T120000"), want);
        }
    }
}

/// "TZID together with VALUE=DATE is Invalid(DateParameters). [...] It is found after
/// every parameter has been read with its own fault, and before the value and its basis."
#[test]
fn a_zone_on_a_date() {
    for name in ["DTEND", "RDATE", "EXDATE"] {
        for both in [
            "TZID=America/New_York;VALUE=DATE",
            "VALUE=DATE;TZID=America/New_York",
        ] {
            let line = |rest: &str| format!("{START} {name};{both}{rest}");
            // A DATE would be another basis than that of the start.
            fails(&line(":20240604"), Fault::Invalid);
            fails(&line(":x"), Fault::Invalid);
            fails(&line(";X-A=1:20240604"), Fault::Parameter);
            fails(&line(";VALUE=DATE:20240604"), Fault::Invalid);
            fails(&line(";X-A=:20240604"), Fault::Invalid);
        }
    }
    let line = "DTSTART;TZID=America/New_York;VALUE=DATE:20240604";
    fails(line, Fault::Invalid);
}

/// "The name of a parameter and the value of VALUE compare without regard to case".
#[test]
fn the_case_of_a_parameter_does_not_matter() {
    let evening = "0603T1600 0604T2200-0604T2300";
    for line in [
        "RDATE;tzid=America/New_York;Value=Period:20240604T180000/PT1H",
        "RDATE;value=period:20240604T220000Z/PT1H",
    ] {
        same(&format!("{START} {line}"), DEFAULT, evening);
    }
    let text = "DTSTART;Value=Date:20240309 RDATE;VALUE=date:20240311";
    same(text, DEFAULT, "0309T0500-0310T0500 0311T0400-0312T0400");
    for (line, want) in [
        (
            "EXDATE;tzid=America/New_York;TZID=America/New_York:x",
            Fault::Invalid,
        ),
        ("EXDATE;value=DATE;VALUE=PERIOD:x", Fault::Invalid),
        ("EXDATE;value=Period;X-A=1:x", Fault::ValueType),
        ("EXDATE;x-a=1;value=period:x", Fault::Parameter),
    ] {
        fails(&format!("{START} {line}"), want);
    }
}

/// "The values of all RDATE lines, the starts of periods included, are resolved in the
/// order written, and the first that fails is reported." November 3 01:30 is repeated
/// and March 10 02:30 is missing.
#[test]
fn the_first_start_that_fails_is_reported() {
    let (repeated, missing) = ("20241103T013000", "20240310T023000");
    for (a, b, want) in [
        (repeated, missing, Fault::RepeatedTime),
        (missing, repeated, Fault::MissingTime),
    ] {
        for lines in [
            format!("RDATE@{a},{b}"),
            format!("RDATE@{a} RDATE@{b}"),
            format!("RDATE%@{a}/PT1H RDATE@{b}"),
            format!("RDATE@{a} RDATE%@{b}/PT1H"),
            format!("RDATE%@{a}/PT1H,{b}/PT1H"),
        ] {
            fails_later(&format!("{START} {lines}"), STRICT, want);
        }
    }
}

// ---------------------------------------------------------------- overlap queries

fn ask(text: &str, policy: Policy, from: &str, to: &str) -> (Answer, Search) {
    let plan = compiled(text, NY, policy).unwrap();
    let window = Window::whole(instant(from), instant(to));
    let (answer, search) = plan.query(window, None, 9);
    (answer, search.unwrap())
}

fn found(items: &[(&str, &str)]) -> Answer {
    let items = items.iter().map(|(s, e)| (instant(s), instant(e)));
    Answer::Page(Page {
        items: items.collect(),
        more: None,
    })
}

/// "The window June 4 from 16:30Z to 17:00Z is empty: the only occurrence of that day
/// has ended."
#[test]
fn a_window_after_a_short_period_is_empty() {
    let text = noon("RDATE%@20240604T120000/PT30M");
    let window = ("20240604T163000Z", "20240604T170000Z");
    assert_eq!(ask(&text, DEFAULT, window.0, window.1).0, found(&[]));
    let hour = found(&[("20240604T160000Z", "20240604T170000Z")]);
    assert_eq!(ask(NOON, DEFAULT, window.0, window.1).0, hour);
}

/// "The lower bound of the search is the least of the bounds [...] of these lengths,
/// each with its own N, and with V zero only for a length without days or in UTC."
#[test]
fn the_search_goes_back_for_the_longest_reach() {
    let (from, to) = ("20240605T180000Z", "20240605T190000Z");
    let lower = |text: &str| shown(ask(text, DEFAULT, from, to).1.lower);
    assert_eq!(lower(NOON), "20240605T170001Z");
    let long = noon("RDATE%@20240531T120000/P7D");
    let (answer, search) = ask(&long, DEFAULT, from, to);
    let item = ("20240531T160000Z", "20240607T160000Z");
    assert_eq!(answer, found(&[item]));
    assert_eq!(shown(search.lower), "20240529T170001Z");
    // "The query tests May 31 and June 3, 4 and 5 and returns the first."
    assert_eq!((search.tested, search.rejected), (4, 3));
    // 168 hours have no days.
    let exact = noon("RDATE%@20240531T120000/PT168H");
    assert_eq!(lower(&exact), "20240529T180001Z");
    // "Excluded, skipped or merged ones included."
    let (answer, search) = ask(&format!("{long} EXDATE@20240531T120000"), DEFAULT, from, to);
    assert_eq!(answer, found(&[]));
    assert_eq!(shown(search.lower), "20240529T170001Z");
    assert_eq!(search.tested, 3);
    let merged = noon("RDATE%@20240604T120000/P7D,20240604T120000/P8D");
    assert_eq!(lower(&merged), "20240528T170001Z");
    let skipped = noon("RDATE%@20240310T023000/P7D");
    let search = ask(&skipped, GAP_SKIP, from, to).1;
    assert_eq!(shown(search.lower), "20240529T170001Z");
    // One day reaches 25 hours, and 24 hours and a half less, though N is larger.
    let mixed = "DTSTART@20240603T120000 DURATION:PT24H30M RDATE%@20240604T120000/P1D";
    assert_eq!(lower(mixed), "20240604T170001Z");
}

/// "Under an error policy a long period widens the span of labels that can fail a
/// query. [...] This holds for every window on the plan".
#[test]
fn a_long_period_lets_an_old_label_fail_a_query() {
    let daily = "DTSTART@20240308T023000 DURATION:PT1H RRULE:FREQ=DAILY";
    let long = format!("{daily} RDATE%@20240301T120000/P14D");
    for (day, lower) in [("20240320", "20240306"), ("20250320", "20250306")] {
        let window = [18, 19].map(|hour| format!("{day}T{hour}0000Z"));
        let (answer, search) = ask(&long, GAP_ERROR, &window[0], &window[1]);
        assert_eq!(answer, Answer::Fails(Fault::MissingTime));
        assert_eq!(shown(search.lower), format!("{lower}T170001Z"));
        let (answer, search) = ask(daily, GAP_ERROR, &window[0], &window[1]);
        assert_eq!(answer, found(&[]));
        assert_eq!(shown(search.lower), format!("{day}T170001Z"));
    }
}

// ---------------------------------------------------------------- properties

/// One RDATE value: its start in quarter hours after DTSTART, its end or none, and
/// whether it is written in UTC.
#[derive(Clone, Copy, Debug)]
struct Added {
    start: i64,
    end: Given,
    utc: bool,
}

#[derive(Clone, Copy, Debug)]
enum Given {
    No,
    Label(i64),
    Length(i64, i64),
}

fn added() -> impl Strategy<Value = Added> {
    let end = prop_oneof![
        1 => Just(Given::No),
        3 => (-2..=300i64).prop_map(Given::Label),
        3 => (0..4i64, 1..=40i64).prop_map(|(days, quarters)| Given::Length(days, quarters)),
        1 => (1..4i64).prop_map(|days| Given::Length(days, 0)),
    ];
    let start = -96..=4 * 96i64;
    (start, end, any::<bool>()).prop_map(|(start, end, utc)| Added { start, end, utc })
}

/// A generated schedule that is no DATE one, and its added values. Of these, each has
/// the parameters, the value before the `/` and the one after it.
struct Extended {
    base: Generated,
    values: Vec<(String, String, Option<String>)>,
}

impl Extended {
    fn new(base: Generated, added: &[Added]) -> Option<Extended> {
        let (head, value) = base.text.lines().next().unwrap().split_once(':').unwrap();
        if head.contains("VALUE=DATE") {
            return None;
        }
        let zoned = head.contains("TZID");
        let in_utc = value.ends_with('Z');
        let first = instant(value);
        let own = zone(base.zone);
        let values = added.iter().map(|added| {
            let utc = in_utc || zoned && added.utc;
            // The instants of a UTC value begin near the same reading.
            let shift = if zoned && utc { own.offset(first) } else { 0 };
            let text = |label: i64| {
                let label = (label - shift).clamp(FIRST, LAST);
                shown(label)[..if utc { 16 } else { 15 }].to_string()
            };
            let start = first + added.start * 900;
            let end = match added.end {
                Given::No => None,
                Given::Label(quarters) => Some(text(start + quarters * 900)),
                Given::Length(days, 0) => Some(format!("P{days}D")),
                Given::Length(0, quarters) => Some(format!("PT{}M", quarters * 15)),
                Given::Length(days, quarters) => Some(format!("P{days}DT{}M", quarters * 15)),
            };
            let parameters = match utc {
                true => String::new(),
                false => head["DTSTART".len()..].to_string(),
            };
            (parameters, text(start), end)
        });
        let values = values.collect();
        Some(Extended { base, values })
    }

    /// The schedule with the values, each with its end or without it.
    fn text(&self, ends: bool) -> String {
        let mut text = self.base.text.clone();
        for (parameters, start, end) in &self.values {
            text += &match end {
                Some(end) if ends => format!("\nRDATE;VALUE=PERIOD{parameters}:{start}/{end}"),
                _ => format!("\nRDATE{parameters}:{start}"),
            };
        }
        text
    }

    fn compile(&self, text: &str) -> Result<Plan, Fault> {
        read(text)?.compile(&zone(self.base.zone), self.base.policy)
    }

    /// The occurrences of one period, as an event of its own.
    fn alone(&self, index: usize) -> Result<BTreeMap<i64, i64>, Fault> {
        let (parameters, start, end) = &self.values[index];
        let end = end.as_ref().expect("a period");
        let zoned = self.base.text.starts_with("DTSTART;TZID=");
        let plan = if start.ends_with('Z') && zoned && end.starts_with('P') {
            // No event in UTC counts its days in a zone.
            let length = duration(end)?.0;
            let zone = zone(self.base.zone);
            Plan::from_starts([instant(start)], &zone, self.base.policy).attach(length)?
        } else {
            let line = match end.starts_with('P') {
                true => format!("DURATION:{end}"),
                false => format!("DTEND{parameters}:{end}"),
            };
            let name = if start.ends_with('Z') {
                "UTC"
            } else {
                self.base.zone
            };
            let text = format!("DTSTART{parameters}:{start}\n{line}");
            let plan = read(&text)?.compile(&zone(name), self.base.policy)?;
            // "So does a [period] of no length", which an event may have.
            let read = |label: &str| zone(name).one(instant(label), self.base.policy);
            if !end.starts_with('P') && read(start) == read(end) {
                return Err(Fault::Invalid);
            }
            plan
        };
        Ok(Source::from(plan).occurrences(LAST + 1))
    }
}

fn extended() -> impl Strategy<Value = Option<Extended>> {
    let added = prop::collection::vec(added(), 1..4);
    (generated(), added).prop_map(|(base, added)| Extended::new(base, &added))
}

impl std::fmt::Debug for Extended {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        let Generated { zone, policy, .. } = &self.base;
        write!(f, "{} in {zone} with {policy:?}", self.text(true))
    }
}

/// Counts for the test below. The seed is fixed, so none can vanish unseen.
#[test]
fn periods_reach_the_interesting_cases() {
    use proptest::strategy::ValueTree;
    let mut runner = proptest::test_runner::TestRunner::new(ProptestConfig {
        rng_seed: RngSeed::Fixed(0x55_2026_1224),
        ..ProptestConfig::default()
    });
    let mut seen: BTreeMap<&str, usize> = BTreeMap::new();
    let mut see = |what, is: bool| *seen.entry(what).or_default() += usize::from(is);
    for _ in 0..800 {
        let tree = (extended(), offsets(), offsets())
            .new_tree(&mut runner)
            .unwrap();
        let (Some(x), a, b) = tree.current() else {
            continue;
        };
        let plan = x.compile(&x.text(true));
        see("Invalid", matches!(plan, Err(Fault::Invalid)));
        let error = Err(Fault::MissingTime);
        see(
            "MissingTime",
            plan.as_ref().map(drop).map_err(|f| *f) == error,
        );
        let Ok(plan) = plan else { continue };
        let utc = x.values.iter().any(|v| v.1.ends_with('Z'));
        see("UTC on a zoned start", utc && x.base.zone != "UTC");
        let plain = Source::from(x.compile(&x.text(false)).unwrap());
        let window = window(x.base.near, a, b);
        let until = window.to.ceil();
        let plain = plain.occurrences(until);
        let ends = Source::from(plan).occurrences(until);
        let pairs = || plain.values().zip(ends.values());
        see("shorter", pairs().any(|(plain, end)| end < plain));
        see("longer", pairs().any(|(plain, end)| end > plain));
        let met = |ends: &BTreeMap<i64, i64>| ends.iter().any(|(&s, &e)| window.meets(s, e));
        see("a window met by a period alone", met(&ends) && !met(&plain));
        let alone: Vec<_> = (0..x.values.len())
            .filter(|&i| x.values[i].2.is_some())
            .filter_map(|i| x.alone(i).ok())
            .collect();
        see("two starts", alone.iter().any(|a| a.len() == 2));
        see("no start", alone.iter().any(|a| a.is_empty()));
    }
    println!("{seen:?}");
    for (what, times) in seen {
        assert!(times >= 3, "{what}: {times}");
    }
}

proptest! {
    #![proptest_config(config(400))]

    /// A second way to compute the occurrences. The starts are those of the same
    /// schedule with each period as a plain RDATE. An end is the latest one of the
    /// events that the periods are on their own, or else that of the plain schedule.
    #[test]
    fn a_period_is_an_event_of_its_own(x in extended()) {
        let Some(x) = x else { return Ok(()) };
        let [plan, plain] = [true, false].map(|ends| x.compile(&x.text(ends)));
        let periods = (0..x.values.len()).filter(|&i| x.values[i].2.is_some());
        let alone: Vec<_> = periods.map(|i| x.alone(i)).collect();
        let broken = alone.iter().any(|one| one.is_err());
        let (whole, bare) = (plan.as_ref().map(drop), plain.as_ref().map(drop));
        prop_assert_eq!(whole.is_err(), bare.is_err() || broken);
        let (Ok(plan), Ok(plain)) = (plan, plain) else {
            return Ok(());
        };
        let until = (x.base.near + 10 * DAY).min(LAST);
        let ends = |plan: Plan| Source::from(plan).occurrences(until);
        let mut wanted = ends(plain);
        let mut latest: BTreeMap<i64, i64> = BTreeMap::new();
        for one in alone {
            prop_assert!(one.is_ok());
            for (s, e) in one.unwrap() {
                let known = latest.entry(s).or_insert(e);
                *known = e.max(*known);
            }
        }
        for (s, e) in latest {
            wanted.entry(s).and_modify(|end| *end = e);
        }
        prop_assert_eq!(ends(plan), wanted);
    }

    /// The search from the one lower bound against the filter over every occurrence,
    /// and pages of any size against one page.
    #[test]
    fn the_search_misses_no_period(
        x in extended(), a in offsets(), b in offsets(), items in 1..5usize,
        after in prop::option::of(offsets()),
    ) {
        let Some(x) = x else { return Ok(()) };
        let Ok(plan) = x.compile(&x.text(true)) else { return Ok(()) };
        let window = window(x.base.near, a, b);
        let after = after.map(|after| bounded(x.base.near, after).floor());
        let after = after.filter(|&after| Bounded::at(after, 0) < window.to);
        let source = Source::from(plan);
        let policy = x.base.policy;
        match source.query(window, after, items) {
            Answer::Fails(Fault::MissingTime) => prop_assert!(matches!(policy.gap, Gap::Reject)),
            Answer::Fails(Fault::RepeatedTime) => prop_assert!(matches!(policy.fold, Fold::Reject)),
            answer => prop_assert_eq!(answer, source.filtered(window, after, items)),
        }
        let joined = |items| paged_by(|after| source.query(window, after, items), items);
        prop_assert_eq!(joined(items + 1), joined(MOST_ITEMS));
    }
}
