#![cfg(feature = "recurrence")]
//! Documented limits, exercised at the limit and one past it through each
//! entry point. Expected values come from the documents, not from the engine.
//! design/limits.toml says which limit each test covers.
// With the feature `ical` the reader is compiled here from its own sources, as design/ical_outside.rs
// does, since only its parent sees the count of the octets examined. It uses
// the public API through `super`, and its unit tests run here once more.
extern crate alloc;

use occura::recurrence::cron::{Cron, Dialect};
use occura::recurrence::temporal::{Calendar, CronString, Field, Interval, Range, Spec};
use occura::recurrence::*;
use occura::{days_in_month, is_valid_date, CalendarError};

#[cfg(feature = "ical")]
#[allow(dead_code, unexpected_cfgs)]
#[path = "../src/recurrence/ical/mod.rs"]
mod ical;

/// 0001-01-01T00:00:00Z and 9999-12-31T23:59:59Z in Unix seconds.
const FIRST: i64 = -62_135_596_800;
const LAST: i64 = 253_402_300_799;
/// 9999 years hold 3,652,059 days.
const AXIS: u64 = 3_652_059 * 86_400;

fn t(s: &str) -> Instant {
    s.parse().unwrap()
}
fn plus(i: Instant, seconds: i64) -> Instant {
    Instant::from_unix(i.unix_seconds() + seconds).unwrap()
}
fn limits(items: usize, work: usize) -> Limits {
    Limits { items, work }
}
fn schedule(text: &str) -> Schedule {
    Schedule::parse(text).unwrap()
}
fn zone(offset: i32) -> Zone {
    Zone::new("Test", "v", offset, &[]).unwrap()
}
const EVERY_SECOND: &str = "DTSTART:20250101T000000Z\nRRULE:FREQ=SECONDLY";
const EVERY_SECOND_LOCAL: &str = "DTSTART:20250101T000000\nRRULE:FREQ=SECONDLY";

// ---- input sizes ----

/// A valid fragment padded with blank lines to `len` bytes.
fn padded_fragment(len: usize) -> String {
    let mut s = String::from("DTSTART:20250101T000000Z\n");
    let pad = len - s.len();
    s.push_str(&"\n".repeat(pad));
    s
}

#[test]
fn fragment_bytes_parse_at() {
    let text = padded_fragment(65_536);
    assert_eq!(Schedule::parse(&text).unwrap().source(), text);
}

#[test]
fn fragment_bytes_parse_past() {
    assert_eq!(
        Schedule::parse(&padded_fragment(65_537)).map(|_| ()),
        Err(Error::InputLimit)
    );
}

/// The greatest length: the distance from the first supported second to the
/// last, 3,652,058 days and 86,399 seconds.
const LONGEST: u64 = AXIS - 1;

#[test]
fn longest_duration_in_a_fragment() {
    assert_eq!(LONGEST, 315_537_897_599);
    let parse = |start: &str, value: &str| {
        Schedule::parse(&format!("DTSTART{start}\nDURATION:{value}")).map(|_| ())
    };
    let timed = ":00010101T000000Z";
    for (at, past) in [
        ("PT315537897599S", "PT315537897600S"),
        ("P3652058DT86399S", "P3652058DT86400S"),
        ("P3652058DT23H59M59S", "P3652059D"),
        // Beyond 64 bits.
        ("P521722W", "P99999999999999999999999999W"),
        ("PT87649415H", "PT18446744073709551616H"),
    ] {
        assert_eq!(parse(timed, at), Ok(()), "{at}");
        assert_eq!(parse(timed, past), Err(Error::OutOfRange), "{past}");
    }
    let date = ";VALUE=DATE:00010101";
    assert_eq!(parse(date, "P3652058D"), Ok(()));
    assert_eq!(parse(date, "P3652059D"), Err(Error::OutOfRange));
}

#[test]
fn longest_period() {
    let parse = |value: &str| {
        let text = format!("DTSTART:20240604T160000Z\nRDATE;VALUE=PERIOD:20240604T160000Z/{value}");
        Schedule::parse(&text)
    };
    for (at, past) in [
        ("PT315537897599S", "PT315537897600S"),
        ("P3652058D", "P3652059D"),
        ("P521722W", "P99999999999999999999999999W"),
    ] {
        // Its end is out of range only when it is reported.
        let plan = parse(at).unwrap().compile().unwrap();
        let start = t("20240604T160000Z");
        assert_eq!(plan.end_of(start, 9), Err(Error::OutOfRange), "{at}");
        assert_eq!(plan.matches(start, 9), Ok(true), "{at}");
        let refused = parse(past).map(|_| ());
        assert_eq!(refused, Err(Error::OutOfRange), "{past}");
    }
}

/// A plan of each format, each with a start at 1970-01-01T00:00:00Z.
macro_rules! each_plan {
    (|$plan:ident| $check:block) => {{
        let $plan = schedule("DTSTART:19700101T000000Z").compile().unwrap();
        $check
        let cron = Cron::parse(Dialect::Posix2017, "0 0 * * *").unwrap();
        let $plan = cron.compile().unwrap();
        $check
        let spec = Spec::new().interval(Interval::new(86_400, 0).unwrap());
        let $plan = spec.unwrap().compile().unwrap();
        $check
    }};
}

#[test]
fn longest_attached_length() {
    each_plan!(|plan| {
        for at in [Length::exact(LONGEST), Length::nominal(3_652_058, 86_399)] {
            assert!(plan.clone().lasting(at).is_ok());
        }
        for past in [
            Length::exact(LONGEST + 1),
            Length::nominal(3_652_058, 86_400),
            Length::nominal(3_652_059, 0),
            Length::nominal(u64::MAX, u64::MAX),
        ] {
            let refused = plan.clone().lasting(past).map(|_| ());
            assert_eq!(refused, Err(Error::OutOfRange), "{past:?}");
        }
    });
}

#[test]
fn shortest_attached_length() {
    let start = t("19700101T000000Z");
    each_plan!(|plan| {
        let shortest = plan.clone().lasting(Length::exact(1)).unwrap();
        assert_eq!(shortest.end_of(start, 100), Ok(Some(plus(start, 1))));
        let refused = plan.lasting(Length::nominal(0, 0)).map(|_| ());
        assert_eq!(refused, Err(Error::Invalid(Reason::ZeroLength)));
    });
}

#[test]
fn an_end_at_the_last_second() {
    let start = t("19700101T000000Z");
    let last = LAST as u64;
    each_plan!(|plan| {
        let at = plan.clone().lasting(Length::exact(last)).unwrap();
        assert_eq!(at.end_of(start, 100), Ok(Some(t("99991231T235959Z"))));
        let past = plan.lasting(Length::exact(last + 1)).unwrap();
        assert_eq!(past.end_of(start, 100), Err(Error::OutOfRange));
    });
}

// ---- overrides ----

const JANUARY: &str = "DTSTART:20250101T000000Z\nRRULE:FREQ=DAILY";

/// Overrides of one key count as others do, and all but one are dropped.
fn overrides_of(count: usize) -> Result<Series, Error> {
    let master = schedule(JANUARY).compile().unwrap();
    let text = "RECURRENCE-ID:20250102T000000Z\nSTATUS:CANCELLED";
    let builder = Series::builder(master);
    let add = |builder: SeriesBuilder, _| builder.with_override(text);
    (0..count).fold(builder, add).build()
}
#[test]
fn overrides_of_a_series_at() {
    let series = overrides_of(65_536).unwrap();
    let start = t("20250101T000000Z");
    let next = Ok(Next::At(t("20250103T000000Z")));
    assert_eq!(series.next(start, 100), next);
}
#[test]
fn overrides_of_a_series_past() {
    let refused = overrides_of(65_537).map(|_| ());
    assert_eq!(refused, Err(Error::InputLimit));
    // Without a master too, and also if a text is at fault.
    let builder = Series::without_master(None, PRE_TRANSITION);
    let add = |builder: SeriesBuilder, _| builder.with_override("");
    let refused = (0..65_537).fold(builder, add).build().map(|_| ());
    assert_eq!(refused, Err(Error::InputLimit));
}

/// A summary of so many bytes in all, which a series does not use.
fn override_of(bytes: usize) -> String {
    let mut text = String::from("RECURRENCE-ID:20250102T000000Z\nSTATUS:CANCELLED\nSUMMARY:");
    text.extend(std::iter::repeat_n('x', bytes - text.len()));
    text
}
#[test]
fn override_bytes_at() {
    let series = one_override(&override_of(65_536)).unwrap();
    let next = Ok(Next::At(t("20250103T000000Z")));
    assert_eq!(series.next(t("20250101T000000Z"), 100), next);
}
#[test]
fn override_bytes_past() {
    let long = override_of(65_537);
    assert_eq!(one_override(&long).map(|_| ()), Err(Error::InputLimit));
    // Before a fault of another override, in either order.
    for texts in [["", &long], [&long, ""]] {
        let builder = Series::without_master(None, PRE_TRANSITION);
        let builder = texts.iter().fold(builder, |b, text| b.with_override(text));
        assert_eq!(builder.build().map(|_| ()), Err(Error::InputLimit));
    }
    // The line breaks of folds count, as in a fragment.
    let folded = format!("{}\n x", override_of(65_534));
    assert_eq!(folded.len(), 65_537);
    assert_eq!(one_override(&folded).map(|_| ()), Err(Error::InputLimit));
}

fn one_override(text: &str) -> Result<Series, Error> {
    let master = schedule(JANUARY).compile().unwrap();
    Series::builder(master).with_override(text).build()
}
#[test]
fn greatest_sequence_of_an_override() {
    let of = |n: &str| {
        one_override(&format!("RECURRENCE-ID:20250102T000000Z\nSEQUENCE:{n}")).map(|_| ())
    };
    let invalid = Err(Error::Invalid(Reason::Property));
    assert_eq!(of("2147483647"), Ok(()));
    assert_eq!(of("2147483648"), invalid);
    assert_eq!(of("0"), Ok(()));
    assert_eq!(of("-1"), invalid);
}
#[test]
fn longest_duration_of_an_override() {
    let of = |value: &str| {
        one_override(&format!("RECURRENCE-ID:20250102T000000Z\nDURATION:{value}")).map(|_| ())
    };
    assert_eq!(of(&format!("PT{LONGEST}S")), Ok(()));
    assert_eq!(of(&format!("PT{}S", LONGEST + 1)), Err(Error::OutOfRange));
}
/// The table of "Building a series", with a zone at -10:00: 13:59:59 on the last
/// day is the last supported second.
#[test]
fn a_date_of_an_override_at_the_last_second() {
    let schedule = schedule("DTSTART;TZID=Test:99991230T120000\nRRULE:FREQ=DAILY");
    let plan = schedule.compile_in(zone(-36_000), PRE_TRANSITION).unwrap();
    let of = |key: &str, more: &str| {
        let text = format!("RECURRENCE-ID;TZID=Test:{key}{more}");
        let builder = Series::builder(plan.clone()).with_override(&text);
        builder.build().map(|_| ())
    };
    let noon = "99991231T120000";
    let past = Err(Error::OutOfRange);
    for (last, expected) in [("135959", Ok(())), ("140000", past)] {
        let label = format!("99991231T{last}");
        assert_eq!(of(&label, ""), expected);
        assert_eq!(of(noon, &format!("\nDTSTART;TZID=Test:{label}")), expected);
        assert_eq!(of(noon, &format!("\nDTEND;TZID=Test:{label}")), expected);
    }
}

/// `from_local` with a source of exactly `len` bytes, using COUNT digits.
fn local_of(len: usize) -> Result<Schedule, Error> {
    let start = LocalDateTime::new(2025, 1, 1, 0, 0, 0).unwrap();
    // "DTSTART;TZID=Test:20250101T000000\r\nRRULE:" + rule + "\r\n"
    let fixed = 33 + 2 + 6 + 2;
    let prefix = "FREQ=DAILY;COUNT=";
    let rule = format!("{prefix}{}1", "0".repeat(len - fixed - prefix.len() - 1));
    Schedule::from_local(start, "Test", RRule::parse(&rule).unwrap())
}

#[test]
fn fragment_bytes_from_local_at() {
    let s = local_of(65_536).unwrap();
    assert_eq!(s.source().len(), 65_536);
    assert!(Schedule::parse(s.source()).is_ok());
}

#[test]
fn fragment_bytes_from_local_past() {
    assert_eq!(local_of(65_537).map(|_| ()), Err(Error::InputLimit));
}

#[test]
fn count_and_interval_maximum_in_a_fragment() {
    for part in ["COUNT", "INTERVAL"] {
        let text = |n: u64| format!("DTSTART:20250101T000000Z\nRRULE:FREQ=SECONDLY;{part}={n}");
        assert!(Schedule::parse(&text(2_147_483_647)).is_ok(), "{part}");
        assert!(
            matches!(
                Schedule::parse(&text(2_147_483_648)),
                Err(Error::Invalid(_))
            ),
            "{part}"
        );
    }
}

#[test]
fn count_and_interval_maximum_in_a_builder() {
    let daily = || RRule::builder(Frequency::Daily);
    assert!(daily().count(2_147_483_647).build().is_ok());
    assert!(daily().interval(2_147_483_647).build().is_ok());
    for past in [
        daily().count(2_147_483_648),
        daily().interval(2_147_483_648),
    ] {
        assert_eq!(
            past.build().map(|_| ()),
            Err(Error::Invalid(Reason::PositiveInteger))
        );
    }
}

#[test]
fn rule_bytes_builder() {
    // "FREQ=DAILY;BYMONTH=" is 19 bytes and 32,759 values of one digit with
    // their commas are 65,517, so the text has 65,536 bytes.
    let mut months = [1; 32_759];
    let build = |months: &[i8]| RRule::builder(Frequency::Daily).by_month(months).build();
    assert_eq!(build(&months).unwrap().source().len(), 65_536);
    // A second digit adds one byte.
    months[0] = 12;
    assert_eq!(build(&months).map(|_| ()), Err(Error::InputLimit));
}

#[test]
fn fragment_bytes_builder() {
    // "DTSTART:20250101T000000Z\r\n" is 26 bytes, "RRULE:" 6 and the final
    // CRLF 2, which leaves 65,502 bytes for the rule.
    let start = LocalDateTime::new(2025, 1, 1, 0, 0, 0).unwrap();
    let build = |len: usize| {
        let head = "FREQ=DAILY;COUNT=";
        let rule = format!("{head}{}1", "0".repeat(len - head.len() - 1));
        Schedule::builder(Basis::Utc, start)
            .rule(RRule::parse(&rule).unwrap())
            .build()
    };
    assert_eq!(build(65_502).unwrap().source().len(), 65_536);
    assert_eq!(build(65_503).map(|_| ()), Err(Error::InputLimit));
}

// ---- the instant domain ----

#[test]
fn instant_range_constructors() {
    for (at, past) in [(FIRST, FIRST - 1), (LAST, LAST + 1)] {
        assert_eq!(Instant::from_unix(at).unwrap().unix_seconds(), at);
        assert_eq!(Instant::from_unix(past), Err(Error::OutOfRange));
        assert_eq!(QueryTime::from_unix(at, 0).unwrap().unix_seconds(), at);
        assert_eq!(QueryTime::from_unix(past, 0), Err(Error::OutOfRange));
    }
    for (year, month, day, ok) in [(1, 1, 1, true), (9999, 12, 31, true)] {
        assert_eq!(Instant::utc(year, month, day, 0, 0, 0).is_ok(), ok);
        assert_eq!(LocalDateTime::new(year, month, day, 0, 0, 0).is_ok(), ok);
    }
    for year in [0, 10_000] {
        assert!(matches!(
            Instant::utc(year, 1, 1, 0, 0, 0),
            Err(Error::Invalid(_))
        ));
        assert!(matches!(
            LocalDateTime::new(year, 1, 1, 0, 0, 0),
            Err(Error::Invalid(_))
        ));
    }
}

#[test]
fn instant_range_text() {
    for at in ["00010101T000000", "99991231T235959"] {
        assert!(format!("{at}Z").parse::<Instant>().is_ok());
        assert!(at.parse::<LocalDateTime>().is_ok());
        assert!(Schedule::parse(&format!("DTSTART:{at}Z")).is_ok());
    }
    // The year below the range, and the first year that needs five digits.
    for past in ["00001231T235959", "100000101T000000"] {
        assert!(format!("{past}Z").parse::<Instant>().is_err(), "{past}");
        assert!(past.parse::<LocalDateTime>().is_err(), "{past}");
        assert!(Schedule::parse(&format!("DTSTART:{past}Z")).is_err());
    }
}

#[cfg(feature = "std")]
#[test]
fn instant_range_system_time() {
    use std::time::{Duration, UNIX_EPOCH};
    let last = UNIX_EPOCH + Duration::from_secs(LAST as u64);
    let past = last + Duration::from_secs(1);
    assert_eq!(QueryTime::try_from(last).unwrap().unix_seconds(), LAST);
    assert_eq!(Instant::try_from(last).unwrap().unix_seconds(), LAST);
    assert_eq!(QueryTime::try_from(past), Err(Error::OutOfRange));
    assert_eq!(Instant::try_from(past), Err(Error::OutOfRange));
}

#[test]
fn nanoseconds_at_and_past() {
    assert_eq!(
        QueryTime::from_unix(0, 999_999_999).unwrap().subsec_nanos(),
        999_999_999
    );
    assert!(matches!(
        QueryTime::from_unix(0, 1_000_000_000),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn the_last_second_is_the_last_occurrence() {
    let last = Instant::from_unix(LAST).unwrap();
    let before = plus(last, -1);
    let s = schedule("DTSTART:99991231T235900Z\nRRULE:FREQ=SECONDLY");
    let rule = s.compile().unwrap();
    assert_eq!(rule.next(before, 100), Ok(Next::At(last)));
    assert_eq!(rule.next(last, 100), Ok(Next::Exhausted));
    assert_eq!(rule.matches(last, 100), Ok(true));
    // A window cannot end after the last second, so it cannot hold it.
    let page = rule.between(before..last, limits(10, 100)).unwrap();
    assert_eq!((page.items, page.more), (vec![before], None));
    let end = QueryTime::from_unix(LAST, 1).unwrap();
    let page = rule
        .between(QueryTime::from(last)..end, limits(10, 100))
        .unwrap();
    assert_eq!((page.items, page.more), (vec![last], None));

    let set = RecurrenceSet::new().include(rule.clone());
    assert_eq!(set.next(before, 100), Ok(Next::At(last)));
    assert_eq!(set.next(last, 100), Ok(Next::Exhausted));

    let cron = Cron::parse(Dialect::Vixie, "59 23 31 12 *").unwrap();
    let minute = t("99991231T235900Z");
    let plan = cron.compile().unwrap();
    assert_eq!(plan.next(plus(minute, -1), 1000), Ok(Next::At(minute)));
    assert_eq!(plan.next(minute, 1000), Ok(Next::Exhausted));
    let label: LocalDateTime = "99991231T235900".parse().unwrap();
    assert_eq!(
        cron.next_local("99991231T235859".parse().unwrap(), 1000),
        Ok(Some(label))
    );
    assert_eq!(cron.next_local(label, 1000), Ok(None));
}

/// The last second is the start of an override, and no later one follows.
#[test]
fn the_last_second_is_a_start_of_a_series() {
    let last = Instant::from_unix(LAST).unwrap();
    let before = plus(last, -1);
    let plan = schedule("DTSTART:99991231T000000Z").compile().unwrap();
    let moved = format!("RECURRENCE-ID:99991231T000000Z\nDTSTART:{last}");
    let series = Series::builder(plan).with_override(&moved).build().unwrap();
    assert_eq!(series.next(before, 100), Ok(Next::At(last)));
    assert_eq!(series.next_at_or_after(last, 100), Ok(Next::At(last)));
    assert_eq!(series.next(last, 100), Ok(Next::Exhausted));
    assert_eq!(series.matches(last, 100), Ok(true));
    let end = QueryTime::from_unix(LAST, 1).unwrap();
    let window = QueryTime::from(before)..end;
    let page = series.between(window, limits(10, 100)).unwrap();
    assert_eq!((page.items, page.more), (vec![last], None));
}

/// docs/cron.md, "Previous occurrence".
#[test]
fn previous_at_the_ends_of_the_era() {
    let first = t("00010101T000000Z");
    let plan = Cron::parse(Dialect::Vixie, "* * * * *").unwrap();
    let plan = plan.compile().unwrap();
    assert_eq!(plan.previous(first, 100), Ok(Next::Exhausted));
    assert_eq!(plan.previous(plus(first, 1), 100), Ok(Next::At(first)));
    let last = Instant::from_unix(LAST).unwrap();
    let minute = t("99991231T235900Z");
    assert_eq!(plan.previous(last, 100), Ok(Next::At(minute)));
    assert_eq!(plan.previous(minute, 100), Ok(Next::At(plus(minute, -60))));
}

#[test]
fn local_images_past_the_last_second() {
    // One hour west of UTC, label 22:59:59 is 23:59:59Z. 23:00:00 is year 10000.
    let west = zone(-3600);
    let at: LocalDateTime = "99991231T225959".parse().unwrap();
    let past: LocalDateTime = "99991231T230000".parse().unwrap();
    let resolve = |l| west.preview(l).unwrap().resolve(PRE_TRANSITION);
    let Ok(Resolution::One(hit)) = resolve(at) else {
        panic!("{:?}", resolve(at))
    };
    assert_eq!(hit.instant.unix_seconds(), LAST);
    assert_eq!(resolve(past), Err(Error::OutOfRange));

    let ok = schedule("DTSTART;TZID=Test:99991231T225959");
    assert!(ok.compile_in(west.clone(), PRE_TRANSITION).is_ok());
    let out = schedule("DTSTART;TZID=Test:99991231T230000");
    assert_eq!(
        out.compile_in(west.clone(), PRE_TRANSITION).map(|_| ()),
        Err(Error::OutOfRange)
    );
    let context = Context::new(west, Profile::Rfc5545V1);
    assert!(context.compile(&ok).is_ok());
    assert_eq!(context.compile(&out).map(|_| ()), Err(Error::OutOfRange));
}

#[test]
fn elapsed_filter_at_the_last_local_year() {
    // One hour east of UTC. The step after local 23:00 reads year 10000
    // while its instant is still inside the domain.
    let s = schedule("DTSTART;TZID=Test:99991231T220000\nRRULE:FREQ=HOURLY;BYMONTH=12");
    let plan = s.compile_in(zone(3600), PRE_TRANSITION.elapsed()).unwrap();
    let start = t("99991231T210000Z");
    assert_eq!(plan.next(start, 100), Ok(Next::At(plus(start, 3600))));
    assert_eq!(plan.next(plus(start, 3600), 100), Err(Error::OutOfRange));
}

/// The ends of the items that overlap the second from `start`, where no
/// earlier occurrence reaches it. Both overlap queries must agree.
macro_rules! ends_from {
    ($plan:expr, $start:expr) => {{
        let (plan, start) = ($plan, $start);
        let window = start..plus(start, 1);
        let before = plus(start, -1);
        let l = limits(5, 100_000);
        let first = plan.overlapping(window.clone(), l);
        let resumed = plan.resume_overlapping(window, (before, before), l);
        assert_eq!(first, resumed);
        first.map(|p| p.items().iter().map(|item| item.end()).collect::<Vec<_>>())
    }};
}

/// An item can end at the last second and not one second later, through every
/// overlap query.
#[test]
fn an_item_that_ends_at_the_last_second() {
    macro_rules! check {
        ($plan:expr, $start:expr, $length:expr) => {{
            let (plan, start, length) = ($plan, t($start), $length);
            let at = plan.clone().lasting(Length::exact(length)).unwrap();
            let last = Ok(vec![t("99991231T235959Z")]);
            assert_eq!(ends_from!(&at, start), last);
            assert_eq!(ends_from!(RecurrenceSet::new().include(at), start), last);
            let past = plan.lasting(Length::exact(length + 1)).unwrap();
            let none = Err(Error::OutOfRange);
            assert_eq!(ends_from!(&past, start), none);
            assert_eq!(ends_from!(RecurrenceSet::new().include(past), start), none);
        }};
    }
    // By an override. The plan has no other occurrence that ends so late.
    let once = schedule("DTSTART:99991201T000000Z").compile().unwrap();
    let key = "RECURRENCE-ID:99991201T000000Z\nDTSTART:99991231T000000Z";
    let start = t("99991231T000000Z");
    for (length, ends) in [
        (86_399, Ok(vec![t("99991231T235959Z")])),
        (86_400, Err(Error::OutOfRange)),
    ] {
        let builder = Series::builder(once.clone());
        let builder = builder.with_override(&format!("{key}\nDURATION:PT{length}S"));
        let series = builder.build().unwrap();
        assert_eq!(ends_from!(&series, start), ends);
        assert_eq!(
            ends_from!(RecurrenceSet::new().include(series), start),
            ends
        );
    }
    // Daily. The occurrence of December 30 ends at the window at the latest.
    let rule = schedule("DTSTART:99991201T000000Z\nRRULE:FREQ=DAILY");
    check!(rule.compile().unwrap(), "99991231T000000Z", 86_399);
    let cron = Cron::parse(Dialect::Posix2017, "0 0 * * *").unwrap();
    check!(cron.compile().unwrap(), "99991231T000000Z", 86_399);
    // A spec has no times near the last year, so this one starts in 1970.
    let start = "19700101T000000Z";
    let spec = Spec::new().interval(Interval::new(86_400, 0).unwrap());
    let spec = spec.unwrap().starting(t(start));
    check!(spec.compile().unwrap(), start, LAST as u64);
}

// ---- pages ----

/// 65,536 items are returned with more to follow, and 65,537 are refused.
fn page_cap(check: impl Fn(usize) -> Result<usize, Error>) {
    assert_eq!(check(65_536), Ok(65_536));
    assert_eq!(check(65_537), Err(Error::InputLimit));
}

/// A page needs at least one item.
fn page_floor(check: impl Fn(usize) -> Result<usize, Error>) {
    assert_eq!(check(1), Ok(1));
    assert!(matches!(check(0), Err(Error::Invalid(_))));
}

fn taken(page: Page) -> usize {
    assert!(page.more.is_some());
    page.items.len()
}

fn taken_spans(page: Spans) -> usize {
    assert!(page.more().is_some());
    page.items().len()
}

/// Run a page check through every method that takes a page size.
fn every_pager(check: fn(&dyn Fn(usize) -> Result<usize, Error>)) {
    const WORK: usize = 1_000_000;
    let start = t("20250101T000000Z");
    let window = start..plus(start, 100_000);
    let l = |items| limits(items, WORK);

    let s = schedule(EVERY_SECOND);
    let rule = s.compile().unwrap();
    check(&|n| rule.between(window.clone(), l(n)).map(taken));
    check(&|n| rule.resume(window.clone(), start, l(n)).map(taken));
    check(&|n| rule.overlapping(window.clone(), l(n)).map(taken_spans));
    check(&|n| {
        rule.resume_overlapping(window.clone(), (start, start), l(n))
            .map(taken_spans)
    });
    check(&|n| {
        rule.first_page(window.clone(), l(n)).map(|p| {
            assert!(p.more.is_some());
            p.items.len()
        })
    });
    let cursor = rule.first_page(window.clone(), l(1)).unwrap().more.unwrap();
    check(&|n| {
        rule.next_page(window.clone(), &cursor, l(n)).map(|p| {
            assert!(p.more.is_some());
            p.items.len()
        })
    });

    let cron = Cron::parse(Dialect::Quartz, "* * * * * ?").unwrap();
    let cron = cron.compile().unwrap();
    check(&|n| cron.between(window.clone(), l(n)).map(taken));
    check(&|n| cron.resume(window.clone(), start, l(n)).map(taken));
    check(&|n| cron.overlapping(window.clone(), l(n)).map(taken_spans));
    check(&|n| {
        cron.resume_overlapping(window.clone(), (start, start), l(n))
            .map(taken_spans)
    });

    let spec = Spec::new().interval(Interval::new(1, 0).unwrap()).unwrap();
    let spec = spec.compile().unwrap();
    check(&|n| spec.between(window.clone(), l(n)).map(taken));
    check(&|n| spec.resume(window.clone(), start, l(n)).map(taken));
    check(&|n| spec.overlapping(window.clone(), l(n)).map(taken_spans));
    check(&|n| {
        spec.resume_overlapping(window.clone(), (start, start), l(n))
            .map(taken_spans)
    });

    // Without overrides, and with one that removes an instance of every page.
    let cancelled = format!("RECURRENCE-ID:{}\nSTATUS:CANCELLED", plus(start, 1));
    for series in [
        Series::builder(rule.clone()),
        Series::builder(rule.clone()).with_override(&cancelled),
    ] {
        let series = series.build().unwrap();
        check(&|n| series.between(window.clone(), l(n)).map(taken));
        check(&|n| series.resume(window.clone(), start, l(n)).map(taken));
        check(&|n| series.overlapping(window.clone(), l(n)).map(taken_spans));
        check(&|n| {
            series
                .resume_overlapping(window.clone(), (start, start), l(n))
                .map(taken_spans)
        });
    }

    let set = RecurrenceSet::new().include(rule.clone());
    check(&|n| set.between(window.clone(), l(n)).map(taken));
    check(&|n| set.resume(window.clone(), start, l(n)).map(taken));
    check(&|n| set.overlapping(window.clone(), l(n)).map(taken_spans));
    check(&|n| {
        set.resume_overlapping(window.clone(), (start, start), l(n))
            .map(taken_spans)
    });
}

#[test]
fn page_size_cap() {
    every_pager(|check| page_cap(check));
}

#[test]
fn page_size_floor() {
    every_pager(|check| page_floor(check));
}

#[test]
fn compare_zone_page_bounds() {
    // Each side must hold the whole window in one page.
    let s = schedule(EVERY_SECOND_LOCAL);
    let context = Context::new(zone(0), Profile::Rfc5545V1);
    let start = t("20250101T000000Z");
    let diff = |count: i64, items| {
        context
            .compare_zone(
                &s,
                zone(0),
                start..plus(start, count),
                limits(items, 1_000_000),
            )
            .map(|d| d.added.len() + d.removed.len())
    };
    assert_eq!(diff(65_536, 65_536), Ok(0));
    assert_eq!(diff(65_537, 65_536), Err(Error::InputLimit));
    assert_eq!(diff(1, 65_537), Err(Error::InputLimit));
    assert_eq!(diff(1, 1), Ok(0));
    assert!(matches!(diff(1, 0), Err(Error::Invalid(_))));
}

// ---- work budgets ----

/// `work` units give the unlimited answer and one fewer is BudgetExceeded.
/// Use it where the document implies both. A UTC rule plan must examine one
/// label for each instant that a page returns or looks ahead to.
fn needs<T: PartialEq + std::fmt::Debug>(work: usize, query: impl Fn(usize) -> Result<T, Error>) {
    let full = query(1_000_000).unwrap();
    assert_eq!(query(work), Ok(full), "work {work}");
    assert_eq!(query(work - 1), Err(Error::BudgetExceeded), "work {work}");
}

#[test]
fn work_budget_rule_plans() {
    // Every instant is one period of one label. A page looks one item ahead.
    let s = schedule(EVERY_SECOND);
    let plan = s.compile().unwrap();
    let start = t("20250101T000000Z");
    let window = start..plus(start, 100);
    needs(1, |w| plan.next(start, w));
    needs(1, |w| plan.next_at_or_after(start, w));
    needs(1, |w| plan.matches(start, w));
    // The start and then its end.
    needs(2, |w| plan.end_of(start, w));
    needs(6, |w| plan.between(window.clone(), limits(5, w)));
    needs(6, |w| plan.resume(window.clone(), start, limits(5, w)));
    // Six starts and their six ends.
    needs(12, |w| plan.overlapping(window.clone(), limits(5, w)));
    needs(12, |w| {
        plan.resume_overlapping(window.clone(), (start, start), limits(5, w))
    });
    needs(6, |w| plan.first_page(window.clone(), limits(5, w)));
    let cursor = plan.first_page(window.clone(), limits(5, 100)).unwrap();
    let cursor = cursor.more.unwrap();
    needs(6, |w| plan.next_page(window.clone(), &cursor, limits(5, w)));
}

#[test]
fn work_budget_series() {
    // What the plan spends, and one unit for the override, which each query
    // reads once. It removes the second instant.
    let s = schedule(EVERY_SECOND);
    let start = t("20250101T000000Z");
    let window = start..plus(start, 100);
    let cancelled = format!("RECURRENCE-ID:{}\nSTATUS:CANCELLED", plus(start, 1));
    let series = Series::builder(s.compile().unwrap());
    let series = series.with_override(&cancelled).build().unwrap();
    // The removed instant and the one after it.
    needs(3, |w| series.next(start, w));
    needs(2, |w| series.next_at_or_after(start, w));
    needs(2, |w| series.matches(plus(start, 1), w));
    // Five starts, the lookahead and the removed one.
    needs(8, |w| series.between(window.clone(), limits(5, w)));
    needs(8, |w| series.resume(window.clone(), start, limits(5, w)));
    // The removed one needs no end.
    needs(14, |w| series.overlapping(window.clone(), limits(5, w)));
    needs(14, |w| {
        series.resume_overlapping(window.clone(), (start, start), limits(5, w))
    });
    // The key and the search for it.
    needs(2, |w| series.unmatched(w));
}

#[test]
fn work_budget_compare_zone() {
    // Three daily periods on each side, each with the full budget.
    let s = schedule("DTSTART:20250101T090000\nRRULE:FREQ=DAILY;COUNT=3");
    let context = Context::new(zone(0), Profile::Rfc5545V1);
    let window = t("20250101T000000Z")..t("20250201T000000Z");
    needs(3, |w| {
        context.compare_zone(&s, zone(0), window.clone(), limits(3, w))
    });
}

#[test]
fn work_budget_cron_plans() {
    // Each search for a label costs one unit for the civil day and one for
    // its clock fields. A page of five searches for a sixth label.
    let cron = Cron::parse(Dialect::Vixie, "* * * * *").unwrap();
    let plan = cron.compile().unwrap();
    let start = t("20250101T000000Z");
    let window = start..plus(start, 3600);
    needs(2, |w| plan.next(start, w));
    // The day before the cursor and its clock fields.
    needs(2, |w| plan.previous(start, w));
    needs(2, |w| plan.matches(start, w));
    // The start and then its end.
    needs(3, |w| plan.end_of(start, w));
    needs(12, |w| plan.between(window.clone(), limits(5, w)));
    needs(12, |w| plan.resume(window.clone(), start, limits(5, w)));
    // Two units for each of six labels, and one for each end.
    needs(18, |w| plan.overlapping(window.clone(), limits(5, w)));
    needs(18, |w| {
        plan.resume_overlapping(window.clone(), (start, start), limits(5, w))
    });
    needs(2, |w| {
        cron.next_local("20250101T000000".parse().unwrap(), w)
    });
}

#[test]
fn work_budget_temporal_plans() {
    // One unit for each member queried, then the member's own work.
    let start = t("20250101T000000Z");
    let window = start..plus(start, 3600);
    let spec = Spec::new().interval(Interval::new(60, 0).unwrap()).unwrap();
    let plan = spec.compile().unwrap();
    needs(1, |w| plan.next(start, w));
    needs(1, |w| plan.matches(start, w));
    // The start and then its end.
    needs(2, |w| plan.end_of(start, w));
    needs(1, |w| plan.between(window.clone(), limits(5, w)));
    needs(1, |w| plan.resume(window.clone(), start, limits(5, w)));
    // The member, and six ends.
    needs(7, |w| plan.overlapping(window.clone(), limits(5, w)));
    needs(7, |w| {
        plan.resume_overlapping(window.clone(), (start, start), limits(5, w))
    });

    // A calendar costs one unit and then the two units of a cron search.
    let every = Calendar::daily()
        .with(Field::Hour, &[Range::span(0, 23)])
        .unwrap()
        .with(Field::Minute, &[Range::span(0, 59)])
        .unwrap();
    let spec = Spec::new().calendar(every).unwrap();
    let plan = spec.compile().unwrap();
    needs(3, |w| plan.next(start, w));
    needs(3, |w| plan.matches(start, w));
    needs(4, |w| plan.end_of(start, w));
    // A spec page of five asks each calendar for six labels, and that page
    // searches for a seventh: 1 + 7 x 2.
    needs(15, |w| plan.between(window.clone(), limits(5, w)));
    needs(15, |w| plan.resume(window.clone(), start, limits(5, w)));
    // For this query the calendar searches for the six labels only, 1 + 6 x 2.
    // The ends come out of the same units as the member's own work.
    needs(13, |w| plan.overlapping(window.clone(), limits(5, w)));
    needs(13, |w| {
        plan.resume_overlapping(window.clone(), (start, start), limits(5, w))
    });
}

#[test]
fn work_budget_sets() {
    // One unit per member query, and the member gets what remains.
    let s = schedule(EVERY_SECOND);
    let rule = s.compile().unwrap();
    let set = RecurrenceSet::new().include(rule.clone());
    let start = t("20250101T000000Z");
    let window = start..plus(start, 100);
    needs(2, |w| set.next(start, w));
    needs(2, |w| set.matches(start, w));
    // Six member queries for five items and one lookahead. The sixth member
    // query still needs a unit.
    needs(7, |w| set.between(window.clone(), limits(5, w)));
    needs(7, |w| set.resume(window.clone(), start, limits(5, w)));
    // The sixth member query needs a unit for the start and one for its end.
    needs(8, |w| set.overlapping(window.clone(), limits(5, w)));
    needs(8, |w| {
        set.resume_overlapping(window.clone(), (start, start), limits(5, w))
    });
}

// ---- default limits ----

/// Every second of every Monday, from Monday 1 January 2024.
const MONDAYS: &str = "DTSTART:20240101T000000Z\nRRULE:FREQ=SECONDLY;BYDAY=MO";
const MONDAYS_LOCAL: &str = "DTSTART:20240101T000000\nRRULE:FREQ=SECONDLY;BYDAY=MO";

#[test]
fn default_work_is_one_hundred_thousand() {
    let limits = Limits::default();
    let work = limits.work;
    assert_eq!(work, 100_000);
    let context = Context::new(zone(0), Profile::Rfc5545V1);
    let plans = |rule: &str| {
        let s = schedule(&format!("{MONDAYS}{rule}"));
        let local = schedule(&format!("{MONDAYS_LOCAL}{rule}"));
        [s.compile().unwrap(), context.compile(&local).unwrap()]
    };
    // The next Monday starts 100,000 periods after `at`.
    let hit = t("20240108T000000Z");
    let at = plus(hit, -100_000);
    let past = plus(at, -1);
    let found = Ok(Next::At(hit));
    let over = Err(Error::BudgetExceeded);
    for plan in plans("") {
        assert_eq!(plan.next(at, work), found);
        assert_eq!(plan.next(past, work), over);
        assert_eq!(plan.next_at_or_after(plus(at, 1), work), found);
        assert_eq!(plan.next_at_or_after(at, work), over);
    }

    // With COUNT the prefix from DTSTART is charged.
    let seed = t("20240101T000000Z");
    // The 100,000th period, and the one after it, are on the first Tuesday.
    let at = plus(seed, 99_999);
    let past = plus(seed, 100_000);
    // [at, at + 1) ends after 100,000 periods.
    let empty = Ok(Page {
        items: vec![],
        more: None,
    });
    let one = at..plus(at, 1);
    let two = at..plus(at, 2);
    for plan in plans(";COUNT=2147483647") {
        assert_eq!(plan.matches(at, work), Ok(false));
        assert_eq!(plan.matches(past, work), Err(Error::BudgetExceeded));
        assert_eq!(plan.between(one.clone(), limits), empty);
        assert_eq!(
            plan.between(two.clone(), limits),
            Err(Error::BudgetExceeded)
        );
    }
}

#[test]
fn default_page_is_one_hundred_items() {
    let limits = Limits::default();
    assert_eq!(limits.items, 100);
    let context = Context::new(zone(0), Profile::Rfc5545V1);
    let start = t("20250101T000000Z");
    let plans = [
        schedule(EVERY_SECOND).compile().unwrap(),
        context.compile(&schedule(EVERY_SECOND_LOCAL)).unwrap(),
    ];
    for (length, more) in [(100, false), (101, true)] {
        let window = start..plus(start, length);
        for plan in &plans {
            let page = plan.between(window.clone(), limits).unwrap();
            assert_eq!((page.items.len(), page.more.is_some()), (100, more));
        }
    }
}

// ---- cursor text ----

#[test]
fn cursor_text_length() {
    // Another version is Unsupported, unless the text is over 256 bytes.
    let other = |len: usize| format!("occura2.{}", "0".repeat(len - 8)).parse::<Cursor>();
    assert_eq!(other(256), Err(Error::Unsupported(Reason::CursorVersion)));
    assert_eq!(other(257), Err(Error::Invalid(Reason::Cursor)));
}

#[test]
fn cursor_text_of_a_late_plan_fits() {
    let s = schedule("DTSTART:00010101T000000Z\nRRULE:FREQ=DAILY;COUNT=2147483647");
    let plan = s.compile().unwrap();
    let window = t("99990101T000000Z")..t("99991231T235959Z");
    let page = plan
        .first_page(window.clone(), limits(1, 5_000_000))
        .unwrap();
    let text = page.more.unwrap().to_string();
    assert!(text.len() <= 256, "{}", text.len());
    assert!(text.parse::<Cursor>().is_ok());
}

// ---- cron ----

fn class(dialect: Dialect, text: &str) -> &'static str {
    match Cron::parse(dialect, text) {
        Ok(_) => "ok",
        Err(Error::Invalid(_)) => "invalid",
        Err(Error::Unsupported(_)) => "unsupported",
        Err(Error::InputLimit) => "limit",
        Err(_) => "other",
    }
}

fn classes(dialect: Dialect, cases: &[(&str, &str)]) {
    for (text, expected) in cases {
        assert_eq!(class(dialect, text), *expected, "{dialect:?} {text}");
    }
}

/// An expression padded with blanks to `len` bytes.
fn padded(text: &str, len: usize) -> String {
    format!("{text}{}", " ".repeat(len - text.len()))
}

fn cron_bytes(dialect: Dialect, text: &str) {
    assert_eq!(class(dialect, &padded(text, 1024)), "ok");
    assert_eq!(class(dialect, &padded(text, 1025)), "limit");
}

#[test]
fn cron_bytes_posix() {
    cron_bytes(Dialect::Posix2017, "0 0 * * *");
}
#[test]
fn cron_bytes_vixie() {
    cron_bytes(Dialect::Vixie, "0 0 * * *");
}
#[test]
fn cron_bytes_quartz() {
    cron_bytes(Dialect::Quartz, "0 0 0 * * ?");
}
#[test]
fn cron_bytes_eventbridge() {
    cron_bytes(Dialect::EventBridge, "cron(0 0 * * ? *)");
}
#[test]
fn cron_bytes_kubernetes() {
    cron_bytes(Dialect::Kubernetes, "0 0 * * *");
}
#[test]
fn cron_bytes_temporal() {
    temporal_cron(&padded("0 0 * * *", 1024), "ok");
    temporal_cron(&padded("0 0 * * *", 1025), "limit");
}
/// The class of a field-form Temporal string through both of its parsers.
fn temporal_cron(text: &str, want: &str) {
    assert_eq!(class(Dialect::Temporal, text), want, "{text:?}");
    assert_eq!(cron_string(text), want, "{text:?}");
}
fn cron_string(text: &str) -> &'static str {
    match CronString::parse(text) {
        Ok(_) => "ok",
        Err(Error::Invalid(_)) => "invalid",
        Err(Error::Unsupported(_)) => "unsupported",
        Err(Error::InputLimit) => "limit",
        Err(e) => panic!("{text:?}: {e:?}"),
    }
}

/// `template` with `#` replaced: both ends are accepted, one outside is `past`.
fn bounds(dialect: Dialect, template: &str, min: i64, max: i64, past: &str) {
    let with = |v: i64| template.replace('@', &v.to_string());
    classes(dialect, &[(&with(min), "ok"), (&with(max), "ok")]);
    classes(dialect, &[(&with(max + 1), past)]);
    if min > 0 {
        classes(dialect, &[(&with(min - 1), past)]);
    }
}

fn five_fields(dialect: Dialect, weekdays: i64) {
    bounds(dialect, "@ * * * *", 0, 59, "invalid");
    bounds(dialect, "* @ * * *", 0, 23, "invalid");
    bounds(dialect, "* * @ * *", 1, 31, "invalid");
    bounds(dialect, "* * * @ *", 1, 12, "invalid");
    bounds(dialect, "* * * * @", 0, weekdays, "invalid");
}

#[test]
fn cron_fields_posix() {
    five_fields(Dialect::Posix2017, 6);
}
#[test]
fn cron_fields_vixie() {
    five_fields(Dialect::Vixie, 7);
}
#[test]
fn cron_fields_kubernetes() {
    five_fields(Dialect::Kubernetes, 6);
}

#[test]
fn cron_fields_quartz() {
    let q = Dialect::Quartz;
    bounds(q, "@ * * * * ?", 0, 59, "invalid");
    bounds(q, "* @ * * * ?", 0, 59, "invalid");
    bounds(q, "* * @ * * ?", 0, 23, "invalid");
    bounds(q, "* * * @ * ?", 1, 31, "invalid");
    bounds(q, "* * * * @ ?", 1, 12, "invalid");
    bounds(q, "* * * ? * @", 1, 7, "invalid");
    bounds(q, "* * * * * ? @", 1970, 2199, "unsupported");
}

#[test]
fn cron_fields_eventbridge() {
    let e = Dialect::EventBridge;
    bounds(e, "@ * * * ? *", 0, 59, "invalid");
    bounds(e, "* @ * * ? *", 0, 23, "invalid");
    bounds(e, "* * @ * ? *", 1, 31, "invalid");
    bounds(e, "* * * @ ? *", 1, 12, "invalid");
    bounds(e, "* * ? * @ *", 1, 7, "invalid");
    bounds(e, "* * * * ? @", 1970, 2199, "invalid");
}

#[test]
fn cron_special_forms_quartz() {
    classes(
        Dialect::Quartz,
        &[
            // `*/n` and `a/n` up to the field's limit.
            ("*/59 * * * * ?", "ok"),
            ("*/60 * * * * ?", "invalid"),
            ("* */59 * * * ?", "ok"),
            ("* */60 * * * ?", "invalid"),
            ("* * */23 * * ?", "ok"),
            ("* * */24 * * ?", "invalid"),
            ("* * * */31 * ?", "ok"),
            ("* * * */32 * ?", "invalid"),
            ("* * * * */12 ?", "ok"),
            ("* * * * */13 ?", "invalid"),
            ("* * * ? * */7", "ok"),
            ("* * * ? * */8", "invalid"),
            ("* * * L-1 * ?", "ok"),
            ("* * * L-27 * ?", "ok"),
            ("* * * L-0 * ?", "unsupported"),
            ("* * * L-28 * ?", "unsupported"),
            ("* * * L-30 * ?", "unsupported"),
            ("* * * L-31 * ?", "invalid"),
            ("* * * 1W * ?", "ok"),
            ("* * * 28W * ?", "ok"),
            ("* * * 29W * ?", "unsupported"),
            ("* * * 31W * ?", "unsupported"),
            ("* * * 32W * ?", "invalid"),
            ("* * * ? * 1L", "ok"),
            ("* * * ? * 7L", "ok"),
            ("* * * ? * 8L", "invalid"),
            ("* * * ? * 1#1", "ok"),
            ("* * * ? * 7#5", "ok"),
            ("* * * ? * 1#0", "invalid"),
            ("* * * ? * 1#6", "invalid"),
            ("* * * ? * 8#1", "invalid"),
        ],
    );
}

#[test]
fn cron_special_forms_eventbridge() {
    classes(
        Dialect::EventBridge,
        &[
            ("*/59 * * * ? *", "ok"),
            ("*/60 * * * ? *", "unsupported"),
            ("*/0 * * * ? *", "unsupported"),
            ("* * 28W * ? *", "ok"),
            ("* * 29W * ? *", "unsupported"),
            ("* * 0W * ? *", "invalid"),
            ("* * ? * 7#5 *", "ok"),
            ("* * ? * 7#6 *", "invalid"),
        ],
    );
}

#[test]
fn cron_numbers_vixie() {
    classes(
        Dialect::Vixie,
        &[
            // A token of ten characters is read, one of eleven is not.
            ("0000000001 * * * *", "ok"),
            ("00000000001 * * * *", "unsupported"),
            // 2^31 - 1 is a number out of range, 2^31 is too large to read.
            ("2147483647 * * * *", "invalid"),
            ("2147483648 * * * *", "unsupported"),
            // `*/n` up to max - min, `a-b/n` up to b - min.
            ("*/59 * * * *", "ok"),
            ("*/60 * * * *", "unsupported"),
            ("5-10/10 * * * *", "ok"),
            ("5-10/11 * * * *", "unsupported"),
        ],
    );
}

#[test]
fn cron_numbers_kubernetes() {
    classes(
        Dialect::Kubernetes,
        &[
            ("*/9223372036854775807 * * * *", "ok"),
            ("*/9223372036854775808 * * * *", "invalid"),
        ],
    );
}

/// Quartz and EventBridge are evaluated from 1970 through 2199 only.
fn year_window(dialect: Dialect, text: &str) {
    let cron = Cron::parse(dialect, text).unwrap();
    let plan = cron.compile().unwrap();
    let first = t("19700101T000000Z");
    let last = t("21991231T000000Z");
    let label = |s: &str| s.parse::<LocalDateTime>().unwrap();
    assert!(cron.matches_local(label("19700101T000000")));
    assert!(!cron.matches_local(label("19691231T000000")));
    assert!(cron.matches_local(label("21991231T000000")));
    assert!(!cron.matches_local(label("22000101T000000")));
    assert_eq!(
        cron.next_local(label("19600101T000000"), 100_000),
        Ok(Some(label("19700101T000000")))
    );
    assert_eq!(cron.next_local(label("21991231T000000"), 100_000), Ok(None));
    assert_eq!(
        plan.next(t("19600101T000000Z"), 100_000),
        Ok(Next::At(first))
    );
    assert_eq!(plan.next(last, 100_000), Ok(Next::Exhausted));
    assert_eq!(plan.previous(first, 100_000), Ok(Next::Exhausted));
    assert_eq!(plan.previous(plus(first, 1), 100_000), Ok(Next::At(first)));
    let end = Instant::from_unix(LAST).unwrap();
    assert_eq!(plan.previous(end, 100_000), Ok(Next::At(last)));
    assert_eq!(plan.matches(last, 100), Ok(true));
    assert_eq!(plan.matches(t("22000101T000000Z"), 100), Ok(false));
    let around = |from: &str, to: &str| {
        plan.between(t(from)..t(to), limits(10, 100_000))
            .unwrap()
            .items
    };
    assert_eq!(around("19691231T000000Z", "19700102T000000Z"), [first]);
    assert_eq!(around("21991231T000000Z", "22000102T000000Z"), [last]);
    let window = last..t("22000102T000000Z");
    let page = plan.resume(window, last, limits(10, 100_000)).unwrap();
    assert!(page.items.is_empty());
}

#[test]
fn year_window_quartz() {
    year_window(Dialect::Quartz, "0 0 0 * * ?");
}
#[test]
fn year_window_eventbridge() {
    year_window(Dialect::EventBridge, "0 0 * * ? *");
}

/// The instants of `text` on 1 January 2025 around one change at 12:00Z.
fn vixie_day(text: &str, offset: i32) -> Result<Vec<Instant>, Error> {
    let changes = [Transition {
        at: t("20250101T120000Z"),
        offset,
    }];
    let zone = Zone::new("Test", "v", 0, &changes).unwrap();
    let cron = Cron::parse(Dialect::Vixie, text).unwrap();
    let plan = cron.compile_in(zone, None).unwrap();
    let window = t("20250101T000000Z")..t("20250102T000000Z");
    plan.between(window, limits(10, 1000)).map(|p| p.items)
}

#[test]
fn vixie_three_hours_forward() {
    // A fixed job in a gap of exactly three hours runs at the change.
    assert_eq!(
        vixie_day("30 13 * * *", 10_800),
        Ok(vec![t("20250101T120000Z")])
    );
    // One second more and the clock is reset, so the job is skipped.
    assert_eq!(vixie_day("30 13 * * *", 10_801), Ok(vec![]));
}

#[test]
fn vixie_three_hours_backward() {
    let first = t("20250101T103000Z");
    // Below three hours a fixed job runs on the first pass only.
    assert_eq!(vixie_day("30 10 * * *", -10_799), Ok(vec![first]));
    // Exactly three hours backward is undefined.
    assert!(matches!(
        vixie_day("30 10 * * *", -10_800),
        Err(Error::Unsupported(_))
    ));
    // Above it every job runs both times.
    assert_eq!(
        vixie_day("30 10 * * *", -10_801),
        Ok(vec![first, plus(first, 10_801)])
    );
}

// ---- Temporal ----

#[test]
fn temporal_comment_bytes() {
    assert!(Calendar::new().with_comment(&"x".repeat(200)).is_ok());
    assert!(matches!(
        Calendar::new().with_comment(&"x".repeat(201)),
        Err(Error::Invalid(_))
    ));
}

#[test]
fn temporal_cron_comment_bytes() {
    let with = |n: usize| format!("0 0 * * * # {} ", "x".repeat(n));
    temporal_cron(&with(200), "ok");
    temporal_cron(&with(201), "invalid");
}

#[test]
fn temporal_cron_fields() {
    // Second, minute, hour, day of month, month, day of week, year.
    for (template, min, max) in [
        ("@ 0 0 * * * *", 0, 59),
        ("@ 0 * * *", 0, 59),
        ("0 @ * * *", 0, 23),
        ("0 0 @ * *", 1, 31),
        ("0 0 * @ *", 1, 12),
        ("0 0 * * @", 0, 7),
        ("0 0 * * * @", 2000, 2100),
    ] {
        let with = |v: i32| template.replace('@', &v.to_string());
        temporal_cron(&with(min), "ok");
        temporal_cron(&with(max), "ok");
        temporal_cron(&with(min - 1), "invalid");
        temporal_cron(&with(max + 1), "invalid");
    }
}

#[test]
fn temporal_cron_steps() {
    temporal_cron("*/1 * * * *", "ok");
    temporal_cron("*/0 * * * *", "invalid");
    temporal_cron("*/9223372036854775807 * * * *", "ok");
    temporal_cron("*/9223372036854775808 * * * *", "invalid");
}

#[test]
fn temporal_cron_durations() {
    assert_eq!(cron_string("@every 9223372036854775807ns"), "ok");
    assert_eq!(cron_string("@every 9223372036854775808ns"), "invalid");
}

#[test]
fn temporal_cron_every_bounds() {
    assert_eq!(cron_string("@every 1s"), "ok");
    assert_eq!(cron_string("@every 999999999ns"), "invalid");
    assert_eq!(cron_string("@every 1s/999999999ns"), "ok");
    assert_eq!(cron_string("@every 1s/1s"), "invalid");
}

#[test]
fn temporal_cron_strings_per_spec() {
    let daily = CronString::parse("@daily").unwrap();
    let mut spec = Spec::new();
    for _ in 0..1_024 {
        spec = spec.cron_string(daily.clone()).unwrap();
    }
    assert_eq!(spec.cron_strings().len(), 1_024);
    assert_eq!(spec.cron_string(daily).map(|_| ()), Err(Error::InputLimit));
}

#[test]
fn temporal_cron_horizon() {
    let text = CronString::parse("59 23 31 12 *").unwrap();
    let plan = Spec::new().cron_string(text).unwrap().compile().unwrap();
    let last = t("21001231T235900Z");
    let past = t("21011231T235900Z");
    assert_eq!(plan.next(t("21000101T000000Z"), 100), Ok(Next::At(last)));
    assert_eq!(plan.next(last, 100), Ok(Next::Exhausted));
    assert_eq!(plan.matches(last, 100), Ok(true));
    assert_eq!(plan.matches(past, 100), Ok(false));
    let page = |from, to| plan.between(from..to, limits(10, 100)).unwrap().items;
    assert_eq!(page(last, plus(past, 1)), [last]);
    assert!(page(plus(last, 1), plus(past, 1)).is_empty());
}

#[test]
fn temporal_interval_period_and_phase() {
    assert!(Interval::new(1, 0).is_ok());
    assert!(matches!(Interval::new(0, 0), Err(Error::Invalid(_))));
    assert!(matches!(Interval::new(1, 1), Err(Error::Invalid(_))));
    assert!(Interval::new(AXIS, AXIS - 1).is_ok());
    assert!(matches!(Interval::new(AXIS, AXIS), Err(Error::Invalid(_))));
    assert_eq!(Interval::new(AXIS + 1, 0), Err(Error::OutOfRange));
}

#[test]
fn temporal_stops_after_2100() {
    let top = t("21001231T235959Z");
    let past = t("21010101T000000Z");
    let every = Calendar::daily()
        .with(Field::Hour, &[Range::span(0, 23)])
        .unwrap()
        .with(Field::Minute, &[Range::span(0, 59)])
        .unwrap()
        .with(Field::Second, &[Range::span(0, 59)])
        .unwrap();
    let ending = t("30000101T000000Z");
    for spec in [
        Spec::new().calendar(every).unwrap(),
        Spec::new().interval(Interval::new(1, 0).unwrap()).unwrap(),
    ] {
        let spec = spec.ending(ending);
        let plan = spec.compile().unwrap();
        assert_eq!(plan.matches(top, 100), Ok(true));
        assert_eq!(plan.matches(past, 100), Ok(false));
        assert_eq!(plan.next(plus(top, -1), 100), Ok(Next::At(top)));
        assert_eq!(plan.next(top, 100), Ok(Next::Exhausted));
        let window = plus(top, -1)..plus(top, 100);
        let page = plan.between(window.clone(), limits(10, 100)).unwrap();
        assert_eq!((page.items, page.more), (vec![plus(top, -1), top], None));
        let page = plan.resume(window, plus(top, -1), limits(10, 100)).unwrap();
        assert_eq!((page.items, page.more), (vec![top], None));
    }
}

// ---- the calendar primitives ----

#[test]
fn calendar_months_and_extreme_years() {
    for year in [i32::MIN, i32::MAX] {
        assert_eq!(days_in_month(year, 1), Ok(31));
        assert_eq!(days_in_month(year, 12), Ok(31));
        assert_eq!(days_in_month(year, 0), Err(CalendarError::InvalidMonth(0)));
        assert_eq!(
            days_in_month(year, 13),
            Err(CalendarError::InvalidMonth(13))
        );
        assert!(is_valid_date(year, 1, 31));
        assert!(!is_valid_date(year, 1, 32));
        assert!(!is_valid_date(year, 1, 0));
    }
}

#[test]
fn temporal_matches_local_has_no_2100_bound() {
    let daily = Calendar::daily();
    for label in ["21000101T000000", "21010101T000000"] {
        assert!(daily.matches_local(label.parse().unwrap()), "{label}");
    }
}

/// New York is at -5 at the end of the range, so local 18:00 on the last day
/// is 23:00Z and 19:00 is year 10000.
#[cfg(feature = "iana")]
#[test]
fn cron_in_an_iana_zone_at_the_last_hour() {
    let zone = IanaZone::load("America/New_York").unwrap();
    let cron = Cron::parse(Dialect::Vixie, "0 * * * *").unwrap();
    let plan = cron.compile_in(zone.as_zone(), None).unwrap();
    let last = t("99991231T230000Z");
    let before = t("99991231T220000Z");
    assert_eq!(plan.next(before, 1000), Ok(Next::At(last)));
    assert_eq!(plan.next(last, 1000), Ok(Next::Exhausted));
    assert_eq!(plan.previous(last, 1000), Ok(Next::At(before)));
    // The label 19:00 would be in year 10000.
    let end = t("99991231T235959Z");
    assert_eq!(plan.previous(end, 1000), Ok(Next::At(last)));
    assert_eq!(plan.matches(last, 1000), Ok(true));
    assert_eq!(plan.matches(t("99991231T235959Z"), 1000), Ok(false));
    let window = before..t("99991231T235959Z");
    let page = plan.between(window, limits(10, 1000)).unwrap();
    assert_eq!((page.items, page.more), (vec![before, last], None));
}

/// 1,024 intervals of period 1,024 s, one at each phase, together hit every
/// second. So the largest page of the largest spec is the first 65,536
/// seconds of the window, from `between` and from `resume` alike.
/// design/temporal_memory.rs bounds the heap of the same page.
#[test]
fn temporal_largest_spec_fills_the_largest_page() {
    const PAGE: usize = 65_536;
    let spec = (0..1024u64).fold(Spec::new(), |spec, phase| {
        spec.interval(Interval::new(1024, phase).unwrap()).unwrap()
    });
    let plan = spec.compile().unwrap();
    let start = t("20250101T000000Z");
    let window = start..plus(start, 2 * PAGE as i64);
    let seconds = |from: i64| -> Vec<Instant> {
        (from..from + PAGE as i64).map(|s| plus(start, s)).collect()
    };

    let page = plan.between(window.clone(), limits(PAGE, 100_000)).unwrap();
    assert_eq!(page.items, seconds(0));
    assert_eq!(page.more, page.items.last().copied());

    let page = plan
        .resume(window.clone(), start, limits(PAGE, 100_000))
        .unwrap();
    assert_eq!(page.items, seconds(1));

    // One item past the page cap is refused whatever the spec.
    assert!(plan
        .between(window.clone(), limits(PAGE + 1, 100_000))
        .is_err());
    assert!(plan
        .resume(window, start, limits(PAGE + 1, 100_000))
        .is_err());
}

#[cfg(feature = "ical")]
mod examined {
    use super::*;
    // ---- calendar files: octets examined ----
    // docs/icalendar.md, "Queries and work": "the reader examines at most four
    // octets for each octet of the input, also for one line of 16 MiB, for 100,000
    // nested BEGIN lines and for a stream one over a limit."

    /// The error of the stream, or else the number of rows and the first fault of a
    /// row. Checks the bound.
    #[track_caller]
    fn read_in_bound(input: &[u8]) -> Result<(usize, Option<Error>), Error> {
        let (stream, examined) = ical::read_counted(input);
        let most = 4 * input.len();
        assert!(examined <= most, "{examined} octets of {}", input.len());
        let stream = stream.map_err(|fault| fault.error().clone())?;
        let mut faults = stream.events().filter_map(|event| event.fault());
        let fault = faults.next().map(|fault| fault.error().clone());
        let rows = stream.events().len();
        Ok((rows, fault))
    }

    fn lines(lines: &[&str]) -> String {
        lines.iter().map(|line| format!("{line}\r\n")).collect()
    }
    /// A calendar with one event, which has these lines beside its UID and start.
    fn one_event(more: &str) -> String {
        let head = lines(&[
            "BEGIN:VCALENDAR",
            "VERSION:2.0",
            "BEGIN:VEVENT",
            "UID:a@example.com",
            "DTSTART:20240603T160000Z",
        ]);
        head + more + &lines(&["END:VEVENT", "END:VCALENDAR"])
    }

    const CLEAN: Result<(usize, Option<Error>), Error> = Ok((1, None));
    const ROW_LIMIT: Result<(usize, Option<Error>), Error> = Ok((1, Some(Error::InputLimit)));

    /// A line of 10 MB, which takes one library 17 seconds, and the same folded.
    #[test]
    fn examined_of_a_line_of_ten_megabytes() {
        let long = "x".repeat(10_000_000);
        let file = one_event(&format!("SUMMARY:{long}\r\n"));
        assert_eq!(read_in_bound(file.as_bytes()), CLEAN);
        let folded = "x\r\n ".repeat(2_500_000);
        let file = one_event(&format!("SUMMARY:{folded}\r\n"));
        assert_eq!(read_in_bound(file.as_bytes()), CLEAN);
    }

    /// 100,000 nested components, at which one library overflows its stack.
    #[test]
    fn examined_of_a_hundred_thousand_nested_components() {
        let file = one_event(&"BEGIN:X-A\r\n".repeat(100_000));
        assert_eq!(read_in_bound(file.as_bytes()), Err(Error::InputLimit));
    }

    /// The inputs that are fuzz seeds, each with what its name says.
    #[test]
    fn examined_of_the_fuzz_seeds() {
        use Reason::{ContentLine, IcalStructure, IcalVersion};
        let structure = Err(Error::Invalid(IcalStructure));
        let expected = [
            ("dates", CLEAN),
            ("definition-depot", CLEAN),
            ("definition-many-periods", CLEAN),
            ("definition-start-outside-rule", CLEAN),
            ("dense-rule", CLEAN),
            ("end-before-start", CLEAN),
            ("end-in-another-zone", CLEAN),
            ("folded", CLEAN),
            ("gap", CLEAN),
            ("lower-case", CLEAN),
            ("mark-and-empty-lines", CLEAN),
            ("nested", Err(Error::InputLimit)),
            ("not-utf8", Ok((1, Some(Error::Invalid(ContentLine))))),
            ("override", CLEAN),
            ("periods", CLEAN),
            ("quoted-parameters", CLEAN),
            ("range", CLEAN),
            ("todo-and-journal", Ok((2, None))),
            ("truncated", structure),
            ("unknown-zone", CLEAN),
            ("version-one", Err(Error::Unsupported(IcalVersion))),
            ("windows-zone", CLEAN),
        ];
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fuzz/seeds/ical");
        // The published crate has no seeds.
        let Ok(files) = std::fs::read_dir(&folder) else {
            return;
        };
        let mut found: Vec<_> = files.map(|file| file.unwrap().file_name()).collect();
        found.sort();
        assert_eq!(found, expected.clone().map(|(name, _)| name));
        for (name, gives) in expected {
            let input = std::fs::read(folder.join(name)).unwrap();
            assert_eq!(read_in_bound(&input), gives, "{name}");
        }
    }

    /// Each limit of reading, at it and one past it.
    #[test]
    fn examined_at_each_limit_of_a_stream() {
        // 16,777,216 octets in one stream.
        let empty = one_event("SUMMARY:\r\n").len();
        let filled =
            |octets: usize| one_event(&format!("SUMMARY:{}\r\n", "x".repeat(octets - empty)));
        assert_eq!(read_in_bound(filled(16_777_216).as_bytes()), CLEAN);
        let past = read_in_bound(filled(16_777_217).as_bytes());
        assert_eq!(past, Err(Error::InputLimit));

        // 8 open components: the calendar, the event and six more.
        let nested = |n: usize| {
            let begin = "BEGIN:X-A\r\n".repeat(n);
            one_event(&(begin + &"END:X-A\r\n".repeat(n)))
        };
        assert_eq!(read_in_bound(nested(6).as_bytes()), CLEAN);
        let past = read_in_bound(nested(7).as_bytes());
        assert_eq!(past, Err(Error::InputLimit));

        // 65,536 rows.
        let todos = |n: usize| {
            let todo = |k| format!("BEGIN:VTODO\r\nUID:{k}\r\nEND:VTODO\r\n");
            let todos: String = (0..n).map(todo).collect();
            lines(&["BEGIN:VCALENDAR"]) + &todos + &lines(&["END:VCALENDAR"])
        };
        let at = read_in_bound(todos(65_536).as_bytes());
        assert_eq!(at, Ok((65_536, None)));
        let past = read_in_bound(todos(65_537).as_bytes());
        assert_eq!(past, Err(Error::InputLimit));
    }

    #[test]
    fn examined_at_each_limit_of_a_component() {
        // 4,096 properties: the UID, the start and the comments.
        let comments = |n: usize| one_event(&"COMMENT:x\r\n".repeat(n));
        assert_eq!(read_in_bound(comments(4_094).as_bytes()), CLEAN);
        assert_eq!(read_in_bound(comments(4_095).as_bytes()), ROW_LIMIT);

        // The same of a calendar fails the stream.
        let calendar = |n: usize| {
            let head = lines(&["BEGIN:VCALENDAR"]) + &"X-A:1\r\n".repeat(n);
            head + &lines(&["END:VCALENDAR"])
        };
        let at = read_in_bound(calendar(4_096).as_bytes());
        assert_eq!(at, Ok((0, None)));
        let past = read_in_bound(calendar(4_097).as_bytes());
        assert_eq!(past, Err(Error::InputLimit));

        // 64 parameters of one property.
        let parameters = |n: usize| {
            let more = ";X-A=1".repeat(n);
            one_event(&format!("EXDATE{more}:20240604T160000Z\r\n"))
        };
        assert_eq!(read_in_bound(parameters(64).as_bytes()), CLEAN);
        assert_eq!(read_in_bound(parameters(65).as_bytes()), ROW_LIMIT);

        // A fragment of 65,536 octets: `DTSTART:20240603T160000Z` and its end are
        // 25, `RRULE:FREQ=DAILY;COUNT=` with `1` and its end 25 without the zeros.
        let fragment = |zeros: usize| {
            let count = "0".repeat(zeros) + "1";
            one_event(&format!("RRULE:FREQ=DAILY;COUNT={count}\r\n"))
        };
        assert_eq!(read_in_bound(fragment(65_486).as_bytes()), CLEAN);
        assert_eq!(read_in_bound(fragment(65_487).as_bytes()), ROW_LIMIT);
    }
}
