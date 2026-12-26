#![cfg(feature = "ical")]
//! `RRule::readings`, a hidden item for the reader of calendar files. Expected
//! values are derived by hand from its doc comment and a calendar. March 1, 2024 is
//! a Friday.
use occura::recurrence::{Error, Instant, Limits, LocalDateTime, RRule, Reason, Schedule};

fn local(text: &str) -> LocalDateTime {
    text.parse().unwrap()
}
#[track_caller]
fn gives(rule: &str, start: &str, end: &str, expected: &[&str]) {
    let rule = RRule::parse(rule).unwrap();
    let found: Vec<_> = rule.readings(local(start), local(end)).collect();
    let expected: Vec<_> = expected.iter().map(|text| local(text)).collect();
    assert_eq!(found, expected);
}

#[test]
fn both_ends_are_included() {
    let days = ["20240301T020000", "20240302T020000"];
    gives("FREQ=DAILY", days[0], days[1], &days);
    gives("FREQ=DAILY", days[0], "20240302T015959", &days[..1]);
    gives("FREQ=DAILY", days[0], days[0], &days[..1]);
    gives("FREQ=DAILY", days[0], "20240301T015959", &[]);
}

#[test]
fn a_start_that_is_no_reading() {
    // The Sundays of March are 3, 10, 17, 24 and 31. The time is that of the start.
    let first = "FREQ=MONTHLY;BYDAY=1SU";
    gives(
        first,
        "20240304T020305",
        "20240505T020305",
        &["20240407T020305", "20240505T020305"],
    );
    // The month and the day too, if they are left out.
    gives(
        "FREQ=YEARLY;BYHOUR=1",
        "20240310T020000",
        "20260310T010000",
        &["20250310T010000", "20260310T010000"],
    );
    // A start in a month that the rule doesn't name, between two that it does.
    gives(
        "FREQ=YEARLY;BYMONTH=11,3;BYDAY=1SU",
        "20240615T020000",
        "20251102T020000",
        &["20241103T020000", "20250302T020000", "20251102T020000"],
    );
    // A schedule refuses such a start.
    let schedule = Schedule::parse(&format!("DTSTART:20240304T020305Z\nRRULE:{first}"));
    assert_eq!(schedule.unwrap_err(), Error::Unsynchronized);
}

#[test]
fn count_and_until_have_no_effect() {
    let days = ["20240301T020000", "20240302T020000", "20240303T020000"];
    for bound in ["COUNT=1", "UNTIL=20240101T000000Z", "UNTIL=20240302"] {
        gives(&format!("FREQ=DAILY;{bound}"), days[0], days[2], &days);
    }
}

#[test]
fn intervals_count_from_the_period_of_the_start() {
    // Sunday, March 3 ends the week from February 26, or begins one.
    let mondays = "FREQ=WEEKLY;INTERVAL=2;BYDAY=MO";
    let (start, end) = ("20240303T090000", "20240325T090000");
    gives(mondays, start, end, &["20240311T090000", "20240325T090000"]);
    let sunday = format!("{mondays};WKST=SU");
    gives(&sunday, start, end, &["20240304T090000", "20240318T090000"]);
    // The years are 2023, 2028, 2033, 2038, 2043 and 2048. 2028 and 2048 are leap years.
    gives(
        "FREQ=YEARLY;INTERVAL=5;BYMONTH=2;BYMONTHDAY=29",
        "20230101T060000",
        "20481231T000000",
        &["20280229T060000", "20480229T060000"],
    );
}

#[test]
fn rules_of_less_than_a_day() {
    gives(
        "FREQ=HOURLY;INTERVAL=5",
        "20240301T221500",
        "20240302T081500",
        &["20240301T221500", "20240302T031500", "20240302T081500"],
    );
    // From 01:50 every 20 minutes.
    gives(
        "FREQ=MINUTELY;INTERVAL=20;BYHOUR=2",
        "20240301T015005",
        "20240301T235959",
        &["20240301T021005", "20240301T023005", "20240301T025005"],
    );
    gives(
        "FREQ=SECONDLY;BYSECOND=0,59",
        "20240301T235930",
        "20240302T000059",
        &["20240301T235959", "20240302T000000", "20240302T000059"],
    );
}

#[test]
fn positions_count_in_whole_periods() {
    // March 10 is the second Sunday and before the start. April has 7, 14, 21 and 28.
    gives(
        "FREQ=MONTHLY;BYDAY=SU;BYSETPOS=2,-1",
        "20240311T020000",
        "20240430T000000",
        &["20240331T020000", "20240414T020000", "20240428T020000"],
    );
    // The second of 01:00, 01:20 and 01:40 is before the start.
    gives(
        "FREQ=HOURLY;BYMINUTE=0,20,40;BYSETPOS=2",
        "20240301T013000",
        "20240301T032000",
        &["20240301T022000", "20240301T032000"],
    );
}

/// Clocks in New York skip 02:30 on March 10 and have 01:30 twice on November 3.
#[test]
fn no_zone_has_a_part() {
    let gap = ["20240309T023000", "20240310T023000", "20240311T023000"];
    gives("FREQ=DAILY", gap[0], gap[2], &gap);
    let overlap = ["20241102T013000", "20241103T013000", "20241104T013000"];
    gives("FREQ=DAILY", overlap[0], overlap[2], &overlap);
}

#[test]
fn the_ends_of_the_supported_years() {
    let last = ["99991231T235958", "99991231T235959"];
    gives("FREQ=SECONDLY", last[0], last[1], &last);
    // The widest interval that a rule can have.
    let first = "00010101T000000";
    for freq in ["YEARLY", "MONTHLY", "WEEKLY", "DAILY"] {
        let rule = format!("FREQ={freq};INTERVAL=2147483647");
        gives(&rule, first, last[1], &[first]);
    }
    // January 1 of the year 1 is a Monday, so its week from Sunday is cut.
    gives(
        "FREQ=WEEKLY;WKST=SU;BYDAY=SU,MO",
        first,
        "00010108T000000",
        &[first, "00010107T000000", "00010108T000000"],
    );
}

/// All seconds of 9,999 years, of which three are taken. An iterator that computes
/// them first does not end, and one that walks to its start takes 31 million steps
/// for each of the 2,000 calls.
#[test]
fn only_what_is_taken_is_computed() {
    let end = local("99991231T235959");
    let seconds = RRule::parse("FREQ=SECONDLY").unwrap();
    let start = local("00010101T000000");
    assert_eq!(seconds.readings(start, end).take(3).count(), 3);
    let list = |n: usize| (0..n).map(|i| i.to_string()).collect::<Vec<_>>().join(",");
    let (hours, sixty) = (list(24), list(60));
    let rule = format!(
        "FREQ=YEARLY;BYDAY=SU,MO,TU,WE,TH,FR,SA;BYHOUR={hours};BYMINUTE={sixty};BYSECOND={sixty}"
    );
    let rule = RRule::parse(&rule).unwrap();
    let start = local("20241231T235958");
    for _ in 0..2_000 {
        let found: Vec<_> = rule.readings(start, end).take(3).collect();
        let expected = ["20241231T235958", "20241231T235959", "20250101T000000"];
        assert_eq!(found, expected.map(local));
    }
}

/// From a start that the rule generates they are the instants of a schedule in UTC.
#[test]
fn a_schedule_in_utc_has_the_same() {
    for rule in [
        "FREQ=YEARLY;BYWEEKNO=10,-1;BYDAY=TH,SU",
        "FREQ=YEARLY;BYDAY=SU;BYSETPOS=10,-3",
        // Those that are searched by their months, and with a position not.
        "FREQ=YEARLY;BYMONTH=3;BYDAY=2SU",
        "FREQ=YEARLY;BYMONTH=11,3,12,1;BYDAY=SU,-1WE;BYHOUR=9,17",
        "FREQ=YEARLY;INTERVAL=2;BYMONTH=3,2;BYMONTHDAY=10,29,-1",
        "FREQ=YEARLY;BYMONTH=3,11;BYWEEKNO=10,-7;BYDAY=TH,SU",
        "FREQ=YEARLY;BYMONTH=3,12;BYYEARDAY=70,-1",
        "FREQ=YEARLY;BYMONTH=3,5",
        "FREQ=YEARLY;BYMONTH=3,5;BYDAY=SU;BYSETPOS=2,-1",
        "FREQ=MONTHLY;INTERVAL=2;BYDAY=SU;BYMONTHDAY=8,9,10,11,12,13,14",
        "FREQ=WEEKLY;INTERVAL=3;BYDAY=SU,WE;BYHOUR=9,17",
        "FREQ=DAILY;INTERVAL=11;BYMONTH=3,5,8",
        "FREQ=HOURLY;INTERVAL=7;BYDAY=SU,TU",
        "FREQ=MINUTELY;INTERVAL=1441",
        "FREQ=SECONDLY;INTERVAL=86399;BYMONTH=3,4",
    ] {
        let start = "20240310T090000";
        let schedule = Schedule::parse(&format!("DTSTART:{start}Z\nRRULE:{rule}")).unwrap();
        let limits = Limits {
            items: 65_536,
            work: 10_000_000,
        };
        let ends = [start, "20291231T235959"].map(|text| format!("{text}Z"));
        let [from, to] = ends.map(|text| text.parse::<Instant>().unwrap());
        // Its last second is no reading of these rules.
        let page = schedule.compile().unwrap().between(from..to, limits);
        let page = page.unwrap();
        assert_eq!(page.more, None);
        let expected: Vec<_> = page.items.iter().map(|item| item.to_string()).collect();
        let parsed = RRule::parse(rule).unwrap();
        let readings = parsed.readings(local(start), local("20291231T235959"));
        let found: Vec<_> = readings.map(|reading| format!("{reading}Z")).collect();
        assert!(found.len() > 3, "{rule}");
        assert_eq!(found, expected, "{rule}");
    }
}

/// The method takes a parsed rule, so that a second of 60 never reaches it.
#[test]
fn a_leap_second_is_refused_before() {
    let error = RRule::parse("FREQ=MINUTELY;BYSECOND=60").unwrap_err();
    assert_eq!(error, Error::Unsupported(Reason::LeapSecond));
}
