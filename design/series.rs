//! A series and its overrides: tests of the independent model. Nothing here uses
//! Occura. Each test names the rule of the profile that it covers. The inputs
//! and the expected values are the examples of the profile, "Overrides" in
//! docs/rfc5545.md and "A series and its overrides" in docs/engine.md. A value
//! that is not there has its derivation beside it. Work is not counted.
//!
//! In the texts below a blank separates lines, and `@` stands for
//! `;TZID=America/New_York:`. An instant is shown as `0604T1600`, with the year
//! if it is not 2024 and the seconds if there are any. An item is shown as
//! `key: start-end`.
mod series_reference;
mod set_models;

use proptest::prelude::*;
use proptest::test_runner::RngSeed;
use series_reference::duration_reference as plans;
use series_reference::*;
use std::cell::RefCell;
use std::collections::BTreeMap;

const JUNE: &str = "DTSTART@20240603T120000 DTEND@20240603T130000 RRULE:FREQ=DAILY;COUNT=5";
const JUNE_WITHOUT_END: &str = "DTSTART@20240603T120000 RRULE:FREQ=DAILY;COUNT=5";
/// The June override of most examples.
const JUNE_4: &str = "RECURRENCE-ID@20240604T120000 DTSTART@20240604T150000 DTEND@20240604T163000";
const STRICT: Policy = Policy {
    gap: Gap::Reject,
    fold: Fold::Reject,
};

// ---------------------------------------------------------------- notation

fn lines(text: &str) -> String {
    text.replace('@', ";TZID=America/New_York:")
        .replace(' ', "\n")
}

/// `0604T1600`, `0604T160001` or `20110604T1600`.
fn at(text: &str) -> i64 {
    let (date, time) = text.split_once('T').unwrap();
    let year = if date.len() == 4 { "2024" } else { "" };
    let whole = format!("{year}{date}T{time:0<6}");
    let whole = chrono::NaiveDateTime::parse_from_str(&whole, "%Y%m%dT%H%M%S");
    whole.unwrap().and_utc().timestamp()
}

fn shown(t: i64) -> String {
    if t > LAST {
        return "-".into();
    }
    let time = chrono::DateTime::from_timestamp(t, 0).unwrap();
    let text = time.format("%Y%m%dT%H%M%S").to_string();
    let text = text.strip_prefix("2024").unwrap_or(&text);
    text.strip_suffix("00").unwrap_or(text).to_string()
}

fn show(item: &Item) -> String {
    let [key, start, end] = [item.key, item.start, item.end].map(shown);
    format!("{key}: {start}-{end}")
}

fn zone(name: &str) -> Zone {
    thread_local!(static LOADED: RefCell<BTreeMap<String, Zone>> = RefCell::default());
    let make = || match name {
        // The zone fixed at +14:00 of several examples.
        "Test/East" => Zone::table(name, 14 * 3_600, &[]),
        _ => Zone::load(name),
    };
    LOADED.with_borrow_mut(|loaded| loaded.entry(name.into()).or_insert_with(make).clone())
}

fn overrides(texts: &[&str]) -> Vec<Override> {
    let read = |text: &&str| Override::read(&lines(text)).expect(text);
    texts.iter().map(read).collect()
}

fn master(text: &str) -> Master {
    Master {
        fragment: lines(text),
        attached: None,
        cancelled: false,
    }
}

fn build(text: &str, with: &[&str], name: &str, policy: Policy) -> Result<Series, Fault> {
    Series::build(Some(master(text)), &overrides(with), &zone(name), policy)
}

/// The zones that a DTSTART or DTEND in another zone names below.
fn build_among(
    text: Option<&str>,
    with: &[&str],
    name: &str,
    policy: Policy,
) -> Result<Series, Fault> {
    let others = ["America/New_York", "Europe/Berlin", "Europe/London"].map(zone);
    let master = text.map(master);
    Series::build_with(master, &overrides(with), &zone(name), &others, policy)
}

/// In New York under PRE_TRANSITION.
fn ny(text: &str, with: &[&str]) -> Series {
    build(text, with, "America/New_York", PRE_TRANSITION).unwrap()
}

fn utc(text: &str, with: &[&str]) -> Series {
    build(text, with, "UTC", PRE_TRANSITION).unwrap()
}

fn alone(with: &[&str], name: &str) -> Result<Series, Fault> {
    Series::build(None, &overrides(with), &zone(name), PRE_TRANSITION)
}

fn gap(gap: Gap) -> Policy {
    Policy {
        gap,
        ..PRE_TRANSITION
    }
}

fn fold(fold: Fold) -> Policy {
    Policy {
        fold,
        ..PRE_TRANSITION
    }
}

/// Every item that starts before the end of 2024, or a later `until`.
fn all_until(series: &Series, until: &str) -> Vec<String> {
    let items = series.items(at(until));
    items.iter().map(show).collect()
}

#[track_caller]
fn items(series: &Series, want: &[&str]) {
    assert_eq!(all_until(series, "20250101T0000"), want);
}

/// The starts of the items, in the order of their keys.
#[track_caller]
fn starts_by_key(series: &Series, want: &[(&str, &str)]) {
    let mut items = series.items(at("20250101T0000"));
    items.sort_by_key(|item| item.key);
    let got = items
        .iter()
        .map(|item| (shown(item.key), shown(item.start)));
    let got: Vec<(String, String)> = got.collect();
    let want = want.iter().map(|(k, s)| (k.to_string(), s.to_string()));
    assert_eq!(got, want.collect::<Vec<_>>());
}

fn window(from: &str, to: &str) -> Window {
    Window::whole(at(from), at(to))
}

/// An overlap query without a page limit that matters.
fn overlap(series: &Series, from: &str, to: &str) -> Asked<Vec<String>> {
    let page = series.overlapping(window(from, to), None, 1000)?;
    assert_eq!(page.more, None);
    Ok(page.items.iter().map(show).collect())
}

fn starts(series: &Series, from: &str, to: &str) -> Asked<Vec<String>> {
    let page = series.between(window(from, to), None, 1000)?;
    Ok(page.items.into_iter().map(shown).collect())
}

fn listed(series: &Series) -> Result<Vec<String>, Fault> {
    Ok(series.unmatched()?.into_iter().map(shown).collect())
}

fn next(series: &Series, after: &str) -> Asked<String> {
    Ok(match series.next(at(after))? {
        Next::At(start) => shown(start),
        other => format!("{other:?}"),
    })
}

/// The June series without the instances whose days are named.
fn june_but(days: &[u32]) -> Vec<String> {
    let left = (3..=7).filter(|day| !days.contains(day));
    left.map(|d| format!("060{d}T1600: 060{d}T1600-060{d}T1700"))
        .collect()
}

#[track_caller]
fn june(series: &Series, but: &[u32], more: &[&str]) {
    let mut want = june_but(but);
    want.extend(more.iter().map(|item| item.to_string()));
    let start = |item: &String| at(item.split([' ', '-']).nth(1).unwrap());
    want.sort_by_key(start);
    assert_eq!(all_until(series, "20250101T0000"), want);
}

// ---------------------------------------------------------------- decisions

#[test]
fn decision_1_an_override_replaces_the_instance_of_its_key() {
    let series = ny(JUNE, &[JUNE_4]);
    june(&series, &[4], &["0604T1600: 0604T1900-0604T2030"]);
    // Only the current time counts for a window.
    let away = "RECURRENCE-ID@20240604T120000 DTSTART@20240620T120000 DTEND@20240620T130000";
    let series = ny(JUNE, &[away]);
    let moved = "0604T1600: 0620T1600-0620T1700";
    assert_eq!(overlap(&series, "0620T0000", "0621T0000").unwrap(), [moved]);
    assert!(overlap(&series, "0604T0000", "0605T0000")
        .unwrap()
        .is_empty());
}

#[test]
fn items_count_and_until_do_not_see_the_overrides() {
    let last = "RECURRENCE-ID@20240607T120000 DTSTART@20240607T150000 DTEND@20240607T160000";
    june(
        &ny(JUNE, &[last]),
        &[7],
        &["0607T1600: 0607T1900-0607T2000"],
    );
    // UNTIL is June 5 16:00Z. A later new time neither ends nor extends the rule.
    let until = "DTSTART@20240603T120000 RRULE:FREQ=DAILY;UNTIL=20240605T160000Z";
    let away = "RECURRENCE-ID@20240604T120000 DTSTART@20240609T120000";
    let want = [
        "0603T1600: 0603T1600-0603T1600",
        "0605T1600: 0605T1600-0605T1600",
        "0604T1600: 0609T1600-0609T1600",
    ];
    items(&ny(until, &[away]), &want);
}

#[test]
fn decision_2_a_key_is_matched_by_instant_in_utc() {
    let series = ny(
        JUNE,
        &["RECURRENCE-ID:20240604T160000Z DTSTART@20240604T150000 DURATION:PT1H"],
    );
    june(&series, &[4], &["0604T1600: 0604T1900-0604T2000"]);
}

#[test]
fn decision_2_a_date_key_is_matched_by_instant() {
    let daily = "DTSTART;VALUE=DATE:20111229 RRULE:FREQ=DAILY;COUNT=4";
    let key = "RECURRENCE-ID;VALUE=DATE:20111230 STATUS:CANCELLED";
    let build = |with: &[&str]| build(daily, with, "Pacific/Apia", PRE_TRANSITION).unwrap();
    // December 29, then 30 and 31 as one instant, then January 1.
    let want = [
        "20111229T1000: 20111229T1000-20111230T1000",
        "20111230T1000: 20111230T1000-20111231T1000",
        "20111231T1000: 20111231T1000-20120101T1000",
    ];
    assert_eq!(all_until(&build(&[]), "20120201T0000"), want);
    let left = all_until(&build(&[key]), "20120201T0000");
    assert_eq!(left, [want[0], want[2]]);
}

#[test]
fn decision_2_a_floating_key_is_matched_by_instant() {
    let daily = "DTSTART:20240309T023000 RRULE:FREQ=DAILY;COUNT=3";
    for key in ["20240310T023000", "20240310T033000"] {
        let cancelled = format!("RECURRENCE-ID:{key} STATUS:CANCELLED");
        // March 9 at 02:30 EST and March 11 at 02:30 EDT.
        let want = [
            "0309T0730: 0309T0730-0309T0730",
            "0311T0630: 0311T0630-0311T0630",
        ];
        items(&ny(daily, &[&cancelled]), &want);
    }
}

#[test]
fn a_key_names_one_instance_of_a_repeated_time() {
    let zoned = "DTSTART@20241103T013000 RRULE:FREQ=DAILY;COUNT=1";
    let left = |text: &str, key: &str| {
        let key = format!("{key} STATUS:CANCELLED");
        let series = build(text, &[&key], "America/New_York", fold(Fold::Both)).unwrap();
        starts(&series, "1103T0000", "1104T0000").unwrap()
    };
    assert_eq!(left(zoned, "RECURRENCE-ID@20241103T013000"), ["1103T0630"]);
    assert_eq!(left(zoned, "RECURRENCE-ID:20241103T063000Z"), ["1103T0530"]);
    let floating = "DTSTART:20241103T013000 RRULE:FREQ=DAILY;COUNT=1";
    let key = "RECURRENCE-ID:20241103T013000";
    assert_eq!(left(floating, key), ["1103T0630"]);
}

#[test]
fn a_key_names_the_original_start() {
    let series = ny(
        JUNE,
        &[
            "RECURRENCE-ID@20240604T120000 DTSTART@20240604T150000",
            "RECURRENCE-ID@20240604T150000 STATUS:CANCELLED",
        ],
    );
    june(&series, &[4], &["0604T1600: 0604T1900-0604T1900"]);
    assert_eq!(listed(&series).unwrap(), ["0604T1900"]);
}

#[test]
fn decision_3_dtstart_alone_has_the_length_of_3_6_1() {
    let alone = "RECURRENCE-ID@20240604T120000 DTSTART@20240604T150000";
    let series = ny(JUNE, &[alone]);
    june(&series, &[4], &["0604T1600: 0604T1900-0604T1900"]);
    assert!(overlap(&series, "0604T1930", "0604T2000")
        .unwrap()
        .is_empty());
    // One day for a DATE, although the master has two.
    let weekly = "DTSTART;VALUE=DATE:20240603 DTEND;VALUE=DATE:20240605 RRULE:FREQ=WEEKLY;COUNT=2";
    let moved = "RECURRENCE-ID;VALUE=DATE:20240610 DTSTART;VALUE=DATE:20240612";
    let want = [
        "0603T0400: 0603T0400-0605T0400",
        "0610T0400: 0612T0400-0613T0400",
    ];
    items(&ny(weekly, &[moved]), &want);
}

#[test]
fn decision_4_without_dtstart_an_override_starts_at_its_key() {
    for (rest, end) in [
        ("", "0604T1700"),
        (" DURATION:PT2H", "0604T1800"),
        (" DTEND@20240604T140000", "0604T1800"),
    ] {
        let series = ny(JUNE, &[&format!("RECURRENCE-ID@20240604T120000{rest}")]);
        june(&series, &[4], &[&format!("0604T1600: 0604T1600-{end}")]);
    }
}

#[test]
fn the_length_of_an_override_is_exact_or_nominal_by_its_property() {
    let daily = "DTSTART@20240309T120000 RRULE:FREQ=DAILY;COUNT=1";
    for (rest, end) in [
        // 23 hours, 24 hours, and an exact length across the change.
        ("DURATION:P1D", "0310T1700"),
        ("DURATION:PT24H", "0310T1800"),
        ("DTEND@20240310T130000", "0310T1700"),
    ] {
        let o = format!("RECURRENCE-ID@20240309T120000 DTSTART@20240309T130000 {rest}");
        items(&ny(daily, &[&o]), &[&format!("0309T1700: 0309T1800-{end}")]);
    }
    // A DATE end is a number of days: March 9 to 11 in midnights.
    let date = "DTSTART;VALUE=DATE:20240309 RRULE:FREQ=DAILY;COUNT=1";
    for rest in ["DTEND;VALUE=DATE:20240311", "DURATION:P2D"] {
        let o = format!("RECURRENCE-ID;VALUE=DATE:20240309 {rest}");
        items(&ny(date, &[&o]), &["0309T0500: 0309T0500-0311T0400"]);
    }
}

#[test]
fn decision_5_an_override_of_no_instance_stands() {
    let moved = "RECURRENCE-ID@20240610T120000 DTSTART@20240610T150000 DTEND@20240610T160000";
    june(
        &ny(JUNE, &[moved]),
        &[],
        &["0610T1600: 0610T1900-0610T2000"],
    );
    let bare = "RECURRENCE-ID@20240610T120000";
    june(&ny(JUNE, &[bare]), &[], &["0610T1600: 0610T1600-0610T1700"]);
}

#[test]
fn decision_6_unmatched_lists_the_keys_of_no_instance() {
    let excluded = format!("{JUNE} EXDATE@20240605T120000");
    let with = [
        "RECURRENCE-ID@20240610T120000",
        "RECURRENCE-ID@20240605T120000",
        "RECURRENCE-ID@20240604T120000 STATUS:CANCELLED",
    ];
    let want = ["0605T1600", "0610T1600"];
    assert_eq!(listed(&ny(&excluded, &with)).unwrap(), want);
    // The STATUS of the master does not matter.
    let cancelled = Master {
        cancelled: true,
        ..master(&excluded)
    };
    let zone = zone("America/New_York");
    let series = Series::build(Some(cancelled), &overrides(&with), &zone, PRE_TRANSITION);
    assert_eq!(listed(&series.unwrap()).unwrap(), want);
    // Cancelled overrides and ranges are listed, and without a master all are.
    let lost = [
        "RECURRENCE-ID@20240609T120000 STATUS:CANCELLED",
        "RECURRENCE-ID;RANGE=THISANDFUTURE@20240608T120000",
    ];
    let want = ["0608T1600", "0609T1600"];
    assert_eq!(listed(&ny(JUNE, &lost)).unwrap(), want);
    let series = alone(&lost, "America/New_York").unwrap();
    assert_eq!(listed(&series).unwrap(), want);
}

#[test]
fn unmatched_fails_when_matches_on_the_master_fails() {
    let daily = "DTSTART@20240308T023000 RRULE:FREQ=DAILY";
    let ask = |rule: &str, key: &str| {
        let key = format!("RECURRENCE-ID@{key}");
        listed(&build(rule, &[&key], "America/New_York", STRICT).unwrap())
    };
    // 03:30 on March 10 is 07:30Z, inside the span of the missing 02:30.
    let missing = Err(Fault::MissingTime);
    assert_eq!(ask(daily, "20240310T033000"), missing);
    assert_eq!(ask(daily, "20240311T033000").unwrap(), ["0311T0730"]);
    // A counted rule is counted from DTSTART, past March 10.
    assert_eq!(ask(&format!("{daily};COUNT=9"), "20240311T033000"), missing);
}

#[test]
fn decision_7_overrides_stand_without_a_master() {
    let series = alone(&[JUNE_4], "America/New_York").unwrap();
    items(&series, &["0604T1600: 0604T1900-0604T2030"]);
    // A range has only its own item.
    let range = JUNE_4.replace("ID@", "ID;RANGE=THISANDFUTURE@");
    let series = alone(&[&range], "America/New_York").unwrap();
    items(&series, &["0604T1600: 0604T1900-0604T2030"]);
}

#[test]
fn decision_8_exdate_does_not_remove_an_override() {
    let excluded = format!("{JUNE} EXDATE@20240604T120000");
    let series = ny(&excluded, &[JUNE_4]);
    june(&series, &[4], &["0604T1600: 0604T1900-0604T2030"]);
    // An EXDATE at the new time of an override removes nothing.
    let excluded = format!("{JUNE} EXDATE@20240604T150000");
    let series = ny(&excluded, &[JUNE_4]);
    june(&series, &[4], &["0604T1600: 0604T1900-0604T2030"]);
}

/// Two overrides of June 4, at 15:00 and at 17:00, in both orders.
fn revisions(first: &str, second: &str) -> [Vec<String>; 2] {
    let at_15 = "RECURRENCE-ID@20240604T120000 DTSTART@20240604T150000 DURATION:PT1H";
    let at_17 = "RECURRENCE-ID:20240604T160000Z DTSTART@20240604T170000 DURATION:PT1H";
    let (one, two) = (format!("{at_15}{first}"), format!("{at_17}{second}"));
    [[&one[..], &two], [&two, &one]]
        .map(|with| overlap(&ny(JUNE, &with), "0604T0000", "0605T0000").unwrap())
}

#[test]
fn decision_9_one_of_two_overrides_with_one_key_counts() {
    let (at_15, at_17) = (
        "0604T1600: 0604T1900-0604T2000",
        "0604T1600: 0604T2100-0604T2200",
    );
    // The higher SEQUENCE. A missing one is 0.
    for lower in [" SEQUENCE:1", " SEQUENCE:1 DTSTAMP:20300101T000000Z", ""] {
        assert_eq!(revisions(" SEQUENCE:2", lower), [[at_15], [at_15]]);
    }
    // Then the later DTSTAMP. A missing one is the earliest.
    let stamped = " SEQUENCE:2 DTSTAMP:20240102T000000Z";
    for older in [" SEQUENCE:2 DTSTAMP:20240101T000000Z", " SEQUENCE:2"] {
        assert_eq!(revisions(older, stamped), [[at_17], [at_17]]);
    }
    // Then the last one given.
    assert_eq!(revisions(stamped, stamped), [[at_17], [at_15]]);
    assert_eq!(revisions("", " SEQUENCE:0"), [[at_17], [at_15]]);
    // One that counts and is cancelled leaves nothing.
    let gone = revisions(" SEQUENCE:1", " SEQUENCE:2 STATUS:CANCELLED");
    assert!(gone.iter().all(Vec::is_empty));
}

#[test]
fn decision_9_range_is_not_part_of_the_key() {
    let with = [
        "RECURRENCE-ID;RANGE=THISANDFUTURE@20240605T120000 DTSTART@20240605T130000 DTEND@20240605T140000 SEQUENCE:1",
        "RECURRENCE-ID@20240605T120000 DTSTART@20240605T150000 DTEND@20240605T160000 SEQUENCE:2",
    ];
    june(&ny(JUNE, &with), &[5], &["0605T1600: 0605T1900-0605T2000"]);
}

#[test]
fn sequence_is_not_compared_with_the_master() {
    // The model of the master has no SEQUENCE to compare with: a fragment has
    // none. An override with SEQUENCE 0 applies.
    let zero = format!("{JUNE_4} SEQUENCE:0");
    june(
        &ny(JUNE, &[&zero]),
        &[4],
        &["0604T1600: 0604T1900-0604T2030"],
    );
}

/// The example of "The three rules": June 4 is moved onto June 5.
fn two_at_one_start() -> Series {
    let daily = JUNE.replace("COUNT=5", "COUNT=3");
    let moved = "RECURRENCE-ID@20240604T120000 DTSTART@20240605T120000 DTEND@20240605T140000";
    ny(&daily, &[moved])
}

#[test]
fn decision_10_and_rule_1_items_with_one_start_are_ordered_by_key() {
    let series = two_at_one_start();
    let day = window("0605T0000", "0606T0000");
    let first = series.overlapping(day, None, 1).unwrap();
    assert_eq!(show(&first.items[0]), "0604T1600: 0605T1600-0605T1800");
    assert_eq!(first.more, Some((at("0605T1600"), at("0604T1600"))));
    let second = series.overlapping(day, first.more, 1).unwrap();
    assert_eq!(show(&second.items[0]), "0605T1600: 0605T1600-0605T1700");
    assert_eq!((second.items.len(), second.more), (1, None));
}

#[test]
fn rule_2_in_a_set_a_series_has_the_latest_end_for_each_start() {
    let set = Set::of(vec![(Side::Include, two_at_one_start())]);
    let day = window("0605T0000", "0606T0000");
    let page = set.overlapping(day, None, 9).unwrap();
    assert_eq!(page.items, [(at("0605T1600"), at("0605T1800"))]);
    // With another member that ends later, and one that excludes the start.
    let longer = || ny("DTSTART@20240605T120000 DURATION:PT3H", &[]);
    let set = Set::of(vec![
        (Side::Include, longer()),
        (Side::Include, two_at_one_start()),
    ]);
    let page = set.overlapping(day, None, 9).unwrap();
    assert_eq!(page.items, [(at("0605T1600"), at("0605T1900"))]);
    let set = Set::of(vec![
        (Side::Include, longer()),
        (Side::Exclude, two_at_one_start()),
    ]);
    assert!(set.overlapping(day, None, 9).unwrap().items.is_empty());
}

#[test]
fn decision_14_a_cancelled_override_removes_its_instance() {
    let bare = "RECURRENCE-ID@20240604T120000 STATUS:CANCELLED";
    june(&ny(JUNE, &[bare]), &[4], &[]);
    june(
        &ny(JUNE, &[&format!("{JUNE_4} STATUS:CANCELLED")]),
        &[4],
        &[],
    );
    // Every other STATUS has no effect.
    let tentative = format!("{JUNE_4} STATUS:TENTATIVE");
    let moved = "0604T1600: 0604T1900-0604T2030";
    june(&ny(JUNE, &[&tentative]), &[4], &[moved]);
}

fn cancelled_june(with: &[&str]) -> Result<Series, Fault> {
    let cancelled = Master {
        cancelled: true,
        ..master(JUNE)
    };
    let zone = zone("America/New_York");
    Series::build(Some(cancelled), &overrides(with), &zone, PRE_TRANSITION)
}

#[test]
fn decision_15_a_cancelled_master_empties_the_series() {
    for with in [&[][..], &[JUNE_4]] {
        let series = cancelled_june(with).unwrap();
        items(&series, &[]);
        assert!(overlap(&series, "0601T0000", "0630T0000")
            .unwrap()
            .is_empty());
        assert!(!series.matches(at("0604T1900")).unwrap());
        assert_eq!(next(&series, "0601T0000").unwrap(), "KnownEmpty");
    }
}

#[test]
fn decision_16_a_cancelled_range_removes_all_up_to_the_next_range() {
    let cancelled = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240605T120000 STATUS:CANCELLED";
    june(&ny(JUNE, &[cancelled]), &[5, 6, 7], &[]);
    // A single override with a later key stands.
    let single = "RECURRENCE-ID@20240606T120000 DTSTART@20240606T200000 DTEND@20240606T210000";
    let item = "0606T1600: 0607T0000-0607T0100";
    june(&ny(JUNE, &[cancelled, single]), &[5, 6, 7], &[item]);
    // The next range takes over: June 6 and 7 an hour later.
    let range =
        "RECURRENCE-ID;RANGE=THISANDFUTURE@20240606T120000 DTSTART@20240606T130000 DURATION:PT1H";
    let moved = [
        "0606T1600: 0606T1700-0606T1800",
        "0607T1600: 0607T1700-0607T1800",
    ];
    june(&ny(JUNE, &[cancelled, range]), &[5, 6, 7], &moved);
}

#[test]
fn decision_17_other_values_of_range_are_refused() {
    let with = |value: &str| {
        let o = format!("RECURRENCE-ID;RANGE={value}@20240605T120000 DTSTART@20240605T130000");
        build(JUNE, &[&o], "America/New_York", PRE_TRANSITION).err()
    };
    assert_eq!(with("THISANDPRIOR"), Some(Fault::Parameter));
    assert_eq!(with("THISONLY"), Some(Fault::Invalid));
    assert_eq!(with("THISANDFUTURE"), None);
}

/// "A reader of text first reports a fault in the parameters of the key's line."
#[test]
fn the_parameters_of_the_key_come_before_range() {
    let ask = |head: &str, value: &str| refused(&[&format!("RECURRENCE-ID;{head}:{value}")]);
    let kind = Some(Fault::ValueType);
    assert_eq!(ask("RANGE=ALL;VALUE=TIME", "120000"), kind);
    assert_eq!(ask("VALUE=TIME;RANGE=ALL", "120000"), kind);
    let parameter = Some(Fault::Parameter);
    assert_eq!(ask("RANGE=ALL;X-A=1", "20240604T160000Z"), parameter);
    // RANGE comes before the value, and before an RRULE.
    assert_eq!(ask("RANGE=THISANDPRIOR", "x"), parameter);
    let ruled = "20240604T160000Z RRULE:FREQ=DAILY";
    assert_eq!(ask("RANGE=ALL", ruled), Some(Fault::Invalid));
}

#[test]
fn decision_19_a_written_date_is_one_instant_or_an_error() {
    let ask = |text: &str, o: &str, policy: Policy| {
        let series = build(text, &[o], "America/New_York", policy)?;
        Ok(all_until(&series, "20250101T0000"))
    };
    let fall = "DTSTART@20241103T120000";
    let to_0130 = "RECURRENCE-ID@20241103T120000 DTSTART@20241103T013000";
    let once = Ok(vec!["1103T1700: 1103T0530-1103T0530".to_string()]);
    assert_eq!(ask(fall, to_0130, fold(Fold::Both)), once);
    let repeated = Err(Fault::RepeatedTime);
    assert_eq!(ask(fall, to_0130, fold(Fold::Reject)), repeated);
    let spring = "DTSTART@20240310T120000";
    let to_0230 = "RECURRENCE-ID@20240310T120000 DTSTART@20240310T023000";
    let once = Ok(vec!["0310T1600: 0310T0730-0310T0730".to_string()]);
    assert_eq!(ask(spring, to_0230, gap(Gap::Skip)), once);
    let missing = Err(Fault::MissingTime);
    assert_eq!(ask(spring, to_0230, gap(Gap::Reject)), missing);
    // The key and DTEND likewise.
    let key = "RECURRENCE-ID@20240310T023000 STATUS:CANCELLED";
    assert_eq!(ask(spring, key, gap(Gap::Reject)), missing);
    let end = "RECURRENCE-ID@20240310T120000 DTSTART@20240309T120000 DTEND@20240310T023000";
    assert_eq!(ask(spring, end, gap(Gap::Reject)), missing);
}

#[test]
fn decision_22_an_override_cannot_recur() {
    for line in [
        "RRULE:FREQ=DAILY",
        "RDATE@20240604T180000",
        "EXDATE@20240604T180000",
        "EXRULE:FREQ=DAILY",
    ] {
        for status in ["", " STATUS:CANCELLED"] {
            let o = format!("{JUNE_4} {line}{status}");
            let series = build(JUNE, &[&o], "America/New_York", PRE_TRANSITION);
            assert_eq!(series.unwrap_err(), Fault::Property, "{o}");
        }
    }
}

// ---------------------------------------------------------------- ranges

const JUNE_5_ON: &str =
    "RECURRENCE-ID;RANGE=THISANDFUTURE@20240605T120000 DTSTART@20240605T130000 DTEND@20240605T150000";

#[test]
fn range_covers_its_instance_and_all_later_ones_with_its_length() {
    let moved = [
        "0605T1600: 0605T1700-0605T1900",
        "0606T1600: 0606T1700-0606T1900",
        "0607T1600: 0607T1700-0607T1900",
    ];
    june(&ny(JUNE, &[JUNE_5_ON]), &[5, 6, 7], &moved);
    // Instances that have a component of their own are not impacted.
    let single = "RECURRENCE-ID@20240606T120000 DTSTART@20240606T200000 DTEND@20240606T210000";
    let own = [moved[0], "0606T1600: 0607T0000-0607T0100", moved[2]];
    june(&ny(JUNE, &[JUNE_5_ON, single]), &[5, 6, 7], &own);
}

#[test]
fn decision_4_without_dtstart_an_override_returns_from_a_range() {
    let bare = "RECURRENCE-ID@20240606T120000";
    let want = [
        "0605T1600: 0605T1700-0605T1900",
        "0606T1600: 0606T1600-0606T1700",
        "0607T1600: 0607T1700-0607T1900",
    ];
    june(&ny(JUNE, &[JUNE_5_ON, bare]), &[5, 6, 7], &want);
}

#[test]
fn decision_11_the_shift_is_a_difference_of_local_readings() {
    let spring = "DTSTART@20240308T120000 DURATION:PT1H RRULE:FREQ=DAILY;COUNT=5";
    let march = [
        ("0308T1700", "0308T1700"),
        ("0309T1700", "0310T1600"),
        ("0310T1600", "0311T1600"),
        ("0311T1600", "0312T1600"),
        ("0312T1600", "0313T1600"),
    ];
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240309T120000 DTSTART@20240310T120000 DTEND@20240310T130000";
    starts_by_key(&ny(spring, &[range]), &march);
    let fall = "DTSTART@20241101T120000 DURATION:PT1H RRULE:FREQ=DAILY;COUNT=4";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20241102T120000 DTSTART@20241103T120000 DTEND@20241103T130000";
    let november = [
        ("1101T1600", "1101T1600"),
        ("1102T1600", "1103T1700"),
        ("1103T1700", "1104T1700"),
        ("1104T1700", "1105T1700"),
    ];
    starts_by_key(&ny(fall, &[range]), &november);
    // A shift of hours that carries an instance across the change.
    let night = "DTSTART@20240308T220000 RRULE:FREQ=DAILY;COUNT=3";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240308T220000 DTSTART@20240309T040000";
    let nights = [
        ("0309T0300", "0309T0900"),
        ("0310T0300", "0310T0800"),
        ("0311T0200", "0311T0800"),
    ];
    starts_by_key(&ny(night, &[range]), &nights);
}

#[test]
fn decision_11_the_shift_is_in_days_for_dates_and_seconds_in_utc() {
    let date = "DTSTART;VALUE=DATE:20240308 RRULE:FREQ=DAILY;COUNT=3";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE;VALUE=DATE:20240309 DTSTART;VALUE=DATE:20240310";
    let want = [
        "0308T0500: 0308T0500-0309T0500",
        "0309T0500: 0310T0500-0311T0400",
        "0310T0500: 0311T0400-0312T0400",
    ];
    items(&ny(date, &[range]), &want);
    let elapsed = "DTSTART:20240309T120000Z RRULE:FREQ=DAILY;COUNT=2";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE:20240309T120000Z DTSTART:20240309T123000Z";
    let want = [("0309T1200", "0309T1230"), ("0310T1200", "0310T1230")];
    starts_by_key(&utc(elapsed, &[range]), &want);
}

#[test]
fn a_range_without_a_shift_resolves_nothing_again() {
    let daily = "DTSTART@20241102T013000 DURATION:PT1H RRULE:FREQ=DAILY;COUNT=2";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20241102T013000 DTSTART@20241102T013000 DTEND@20241102T033000";
    let series = build(daily, &[range], "America/New_York", fold(Fold::Both)).unwrap();
    let want = [
        "1102T0530: 1102T0530-1102T0730",
        "1103T0530: 1103T0530-1103T0730",
        "1103T0630: 1103T0630-1103T0830",
    ];
    items(&series, &want);
}

#[test]
fn decision_20_a_shifted_start_in_a_gap_or_overlap_is_one_instant() {
    let spring = "DTSTART@20240308T013000 RRULE:FREQ=DAILY;COUNT=4";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240309T013000 DTSTART@20240309T023000";
    let march = [
        ("0308T0630", "0308T0630"),
        ("0309T0630", "0309T0730"),
        ("0310T0630", "0310T0730"),
        ("0311T0530", "0311T0630"),
    ];
    for policy in [PRE_TRANSITION, gap(Gap::Skip), gap(Gap::Reject)] {
        let series = build(spring, &[range], "America/New_York", policy).unwrap();
        starts_by_key(&series, &march);
        // No query fails either, since no label of the master is in the gap.
        let day = starts(&series, "0310T0000", "0311T0000").unwrap();
        assert_eq!(day, ["0310T0730"]);
    }
    let fall = "DTSTART@20241101T003000 RRULE:FREQ=DAILY;COUNT=3";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20241102T003000 DTSTART@20241102T013000";
    for (policy, third) in [
        (Fold::Earlier, "1103T0530"),
        (Fold::Later, "1103T0630"),
        (Fold::Both, "1103T0530"),
        (Fold::Reject, "1103T0530"),
    ] {
        let series = build(fall, &[range], "America/New_York", fold(policy)).unwrap();
        let november = [
            ("1101T0430", "1101T0430"),
            ("1102T0430", "1102T0530"),
            ("1103T0430", third),
        ];
        starts_by_key(&series, &november);
    }
}

#[test]
fn both_passes_can_move_to_one_start_with_two_keys() {
    let daily = "DTSTART@20241101T013000 RRULE:FREQ=DAILY;COUNT=3";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20241102T013000 DTSTART@20241102T023000";
    let series = build(daily, &[range], "America/New_York", fold(Fold::Both)).unwrap();
    let want = [
        ("1101T0530", "1101T0530"),
        ("1102T0530", "1102T0630"),
        ("1103T0530", "1103T0730"),
        ("1103T0630", "1103T0730"),
    ];
    starts_by_key(&series, &want);
}

#[test]
fn the_shift_uses_the_reading_after_resolution() {
    let key_in_gap = "DTSTART@20240309T023000 RRULE:FREQ=DAILY;COUNT=3";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240310T023000 DTSTART@20240310T040000";
    let want = [
        ("0309T0730", "0309T0730"),
        ("0310T0730", "0310T0800"),
        ("0311T0630", "0311T0700"),
    ];
    starts_by_key(&ny(key_in_gap, &[range]), &want);
    let start_in_gap = "DTSTART@20240308T013000 RRULE:FREQ=DAILY;COUNT=4";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240310T013000 DTSTART@20240310T023000";
    let want = [
        ("0308T0630", "0308T0630"),
        ("0309T0630", "0309T0630"),
        ("0310T0630", "0310T0730"),
        ("0311T0530", "0311T0730"),
    ];
    starts_by_key(&ny(start_in_gap, &[range]), &want);
}

#[test]
fn decision_21_a_shifted_start_outside_the_years_does_not_occur() {
    let daily = "DTSTART:99991229T230000Z RRULE:FREQ=DAILY";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE:99991230T230000Z DTSTART:99991231T010000Z";
    let series = utc(daily, &[range]);
    let all = series.items(LAST + 1);
    let starts: Vec<String> = all.iter().map(|item| shown(item.start)).collect();
    assert_eq!(starts, ["99991229T2300", "99991231T0100"]);
    assert_eq!(next(&series, "99991231T0100").unwrap(), "Exhausted");
}

#[test]
fn decision_21_the_instant_decides_and_not_the_label() {
    // In Tokyo, nine hours ahead, the instance of December 31 moves to 05:00 on
    // January 1 of the year 10000, which is December 31 20:00Z.
    let tokyo = |date: &str| format!(";TZID=Asia/Tokyo:{date}");
    let daily = format!("DTSTART{} RRULE:FREQ=DAILY", tokyo("99991230T230000"));
    let range = format!(
        "RECURRENCE-ID;RANGE=THISANDFUTURE{} DTSTART{}",
        tokyo("99991230T230000"),
        tokyo("99991231T050000")
    );
    let series = build(&daily, &[&range], "Asia/Tokyo", PRE_TRANSITION).unwrap();
    let all = series.items(LAST + 1);
    let starts: Vec<String> = all.iter().map(|item| shown(item.start)).collect();
    assert_eq!(starts, ["99991230T2000", "99991231T2000"]);
    // The example of the profile, at +14:00.
    let east = |date: &str| format!(";TZID=Test/East:9999123{date}T050000");
    let daily = format!("DTSTART{} RRULE:FREQ=DAILY", east("0"));
    let (key, start) = (east("0"), east("1"));
    let range = format!("RECURRENCE-ID;RANGE=THISANDFUTURE{key} DTSTART{start}");
    let series = build(&daily, &[&range], "Test/East", PRE_TRANSITION).unwrap();
    let want = [
        "99991229T1500: 99991230T1500-99991230T1500",
        "99991230T1500: 99991231T1500-99991231T1500",
    ];
    assert_eq!(
        series.items(LAST + 1).iter().map(show).collect::<Vec<_>>(),
        want
    );
}

#[test]
fn decision_12_a_range_gives_its_kind_of_length() {
    let daily = "DTSTART@20240307T120000 DURATION:P1D RRULE:FREQ=DAILY;COUNT=3";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240308T120000 DTSTART@20240308T130000 DTEND@20240309T130000";
    let want = [
        "0307T1700: 0307T1700-0308T1700",
        "0308T1700: 0308T1800-0309T1800",
        "0309T1700: 0309T1800-0310T1800",
    ];
    items(&ny(daily, &[range]), &want);
    // DTSTART alone gives zero length to all of them.
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240605T120000 DTSTART@20240605T130000";
    let moved = [
        "0605T1600: 0605T1700-0605T1700",
        "0606T1600: 0606T1700-0606T1700",
        "0607T1600: 0607T1700-0607T1700",
    ];
    june(&ny(JUNE, &[range]), &[5, 6, 7], &moved);
}

#[test]
fn decision_13_a_later_range_takes_over_from_its_key() {
    let range = |day: u32, hour: u32, sequence: u32| {
        let next = hour + 1;
        format!(
            "RECURRENCE-ID;RANGE=THISANDFUTURE@2024060{day}T120000 DTSTART@2024060{day}T{hour}0000 DTEND@2024060{day}T{next}0000 SEQUENCE:{sequence}"
        )
    };
    // Later is a later key and not a later revision.
    for (first, second) in [(0, 0), (3, 1)] {
        let with = [range(6, 14, second), range(5, 13, first)];
        let moved = [
            "0605T1600: 0605T1700-0605T1800",
            "0606T1600: 0606T1800-0606T1900",
            "0607T1600: 0607T1800-0607T1900",
        ];
        june(&ny(JUNE, &[&with[0], &with[1]]), &[5, 6, 7], &moved);
    }
}

#[test]
fn a_range_moves_rdates_and_exdates_name_original_starts() {
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240605T120000 DTSTART@20240605T130000 DTEND@20240605T140000";
    let dates = |exdate: &str| format!("{JUNE} RDATE@20240606T180000 EXDATE@{exdate}");
    let moved = [
        "0605T1600: 0605T1700-0605T1800",
        "0606T1600: 0606T1700-0606T1800",
        "0606T2200: 0606T2300-0607T0000",
        "0607T1600: 0607T1700-0607T1800",
    ];
    let series = ny(&dates("20240607T120000"), &[range]);
    june(&series, &[5, 6, 7], &moved[..3]);
    let series = ny(&dates("20240607T130000"), &[range]);
    june(&series, &[5, 6, 7], &moved);
}

#[test]
fn a_range_whose_key_is_no_instance_applies_after_its_key() {
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240605T090000 DTSTART@20240605T100000 DTEND@20240605T110000";
    let moved = [
        "0605T1300: 0605T1400-0605T1500",
        "0605T1600: 0605T1700-0605T1800",
        "0606T1600: 0606T1700-0606T1800",
        "0607T1600: 0607T1700-0607T1800",
    ];
    june(&ny(JUNE, &[range]), &[5, 6, 7], &moved);
}

// ---------------------------------------------------------------- bases

#[test]
fn decision_18_utc_values_on_a_zoned_master() {
    let utc_key = "RECURRENCE-ID:20240604T160000Z DTSTART@20240604T150000 DURATION:PT1H";
    let moved = "0604T1600: 0604T1900-0604T2000";
    june(&ny(JUNE, &[utc_key]), &[4], &[moved]);
    let utc_dates = "RECURRENCE-ID@20240604T120000 DTSTART:20240604T190000Z DTEND:20240604T203000Z";
    let moved = "0604T1600: 0604T1900-0604T2030";
    june(&ny(JUNE, &[utc_dates]), &[4], &[moved]);
    // The days of a DURATION count in the zone.
    let daily = "DTSTART@20240309T120000 RRULE:FREQ=DAILY;COUNT=1";
    let o = "RECURRENCE-ID@20240309T120000 DTSTART:20240309T180000Z DURATION:P1D";
    items(&ny(daily, &[o]), &["0309T1700: 0309T1800-0310T1700"]);
    // So does the shift of a range, as in the March table.
    let spring = "DTSTART@20240308T120000 RRULE:FREQ=DAILY;COUNT=5";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE:20240309T170000Z DTSTART:20240310T160000Z";
    let march = [
        ("0308T1700", "0308T1700"),
        ("0309T1700", "0310T1600"),
        ("0310T1600", "0311T1600"),
        ("0311T1600", "0312T1600"),
        ("0312T1600", "0313T1600"),
    ];
    starts_by_key(&ny(spring, &[range]), &march);
}

#[test]
fn decision_18_other_mixtures_are_refused() {
    let date = "DTSTART;VALUE=DATE:20240604";
    let floating = "DTSTART:20240604T120000";
    let in_utc = "DTSTART:20240604T160000Z";
    let key = "RECURRENCE-ID@20240604T120000";
    let berlin = "DTSTART;TZID=Europe/Berlin:20240604T210000";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240604T120000";
    for (text, o) in [
        (
            JUNE,
            format!("{key} DTSTART:20240604T190000Z DTEND:20240604T163000"),
        ),
        (
            JUNE,
            format!("{key} DTSTART@20240604T150000 DTEND;VALUE=DATE:20240605"),
        ),
        (JUNE, format!("{key} DTSTART:20240604T150000")),
        (JUNE, format!("{range} {berlin}")),
        (
            JUNE,
            "RECURRENCE-ID;TZID=Europe/Berlin:20240604T180000".into(),
        ),
        (date, format!("RECURRENCE-ID;VALUE=DATE:20240604 {berlin}")),
        (floating, format!("RECURRENCE-ID:20240604T120000 {berlin}")),
        (JUNE, "RECURRENCE-ID:20240604T120000".into()),
        (JUNE, "RECURRENCE-ID;VALUE=DATE:20240604".into()),
        (date, "RECURRENCE-ID:20240604T040000Z".into()),
        (date, format!("RECURRENCE-ID;VALUE=DATE:20240604 {in_utc}")),
        (floating, "RECURRENCE-ID:20240604T160000Z".into()),
        (floating, format!("RECURRENCE-ID:20240604T120000 {in_utc}")),
    ] {
        let series = build_among(Some(text), &[&o], "America/New_York", PRE_TRANSITION);
        assert_eq!(series.err(), Some(Fault::MixedTimeBases), "{text} {o}");
    }
    let series = build(in_utc, &[key], "UTC", PRE_TRANSITION);
    assert_eq!(series.unwrap_err(), Fault::MixedTimeBases);
}

/// The rows of "Time bases" with a DTSTART or DTEND in another basis or zone than the
/// master. 21:00 in Berlin is 19:00Z in June.
#[test]
fn an_override_can_name_another_zone() {
    let key = "RECURRENCE-ID@20240604T120000";
    let berlin = "DTSTART;TZID=Europe/Berlin:20240604T210000";
    let built = |text: &str, o: &str, name: &str| {
        build_among(Some(text), &[o], name, PRE_TRANSITION).unwrap()
    };
    let moved = |rest: &str, want: &str| {
        let series = built(JUNE, &format!("{key} {rest}"), "America/New_York");
        june(&series, &[4], &[&format!("0604T1600: {want}")]);
    };
    moved(
        "DTSTART:20240604T190000Z DTEND@20240604T163000",
        "0604T1900-0604T2030",
    );
    moved(
        &format!("{berlin} DTEND;TZID=Europe/Berlin:20240604T220000"),
        "0604T1900-0604T2000",
    );
    moved(
        "DTSTART@20240604T150000 DTEND;TZID=Europe/Berlin:20240604T220000",
        "0604T1900-0604T2000",
    );
    moved(berlin, "0604T1900-0604T1900");
    // Three zones: 21:00 in London is 20:00Z.
    moved(
        &format!("{berlin} DTEND;TZID=Europe/London:20240604T210000"),
        "0604T1900-0604T2000",
    );
    // An end that is the start in another zone, and one a second before it.
    moved(
        "DTSTART@20240604T150000 DTEND;TZID=Europe/Berlin:20240604T210000",
        "0604T1900-0604T1900",
    );
    let early = "DTSTART@20240604T150000 DTEND;TZID=Europe/Berlin:20240604T205959";
    let early = format!("{key} {early}");
    let fault = build_among(Some(JUNE), &[&early], "America/New_York", STRICT).err();
    assert_eq!(fault, Some(Fault::Invalid));
    // "The DTEND of a range can have any zone, because it gives only an exact length."
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240604T120000 DTSTART@20240604T150000 \
                 DTEND;TZID=Europe/Berlin:20240604T220000";
    june(
        &built(JUNE, range, "America/New_York"),
        &[4, 5, 6, 7],
        &[
            "0604T1600: 0604T1900-0604T2000",
            "0605T1600: 0605T1900-0605T2000",
            "0606T1600: 0606T1900-0606T2000",
            "0607T1600: 0607T1900-0607T2000",
        ],
    );
    // A series in UTC.
    let utc = "DTSTART:20240603T160000Z RRULE:FREQ=DAILY;COUNT=2";
    let o = format!("RECURRENCE-ID:20240604T160000Z {berlin} DURATION:PT1H");
    items(
        &built(utc, &o, "UTC"),
        &[
            "0603T1600: 0603T1600-0603T1600",
            "0604T1600: 0604T1900-0604T2000",
        ],
    );
    // "The days of a DURATION count in the zone that DTSTART names." Berlin loses an hour
    // on March 31 at 01:00Z: 12:00 CET is 11:00Z and 12:00 CEST is 10:00Z.
    let daily = "DTSTART@20240330T120000 RRULE:FREQ=DAILY;COUNT=1";
    let day =
        "RECURRENCE-ID@20240330T120000 DTSTART;TZID=Europe/Berlin:20240330T120000 DURATION:P1D";
    let series = built(daily, day, "America/New_York");
    items(&series, &["0330T1600: 0330T1100-0331T1000"]);
}

/// "Each is resolved in the zone that it names, with the policy of the series." 02:30 on
/// March 31 is missing in Berlin and nowhere else here.
#[test]
fn a_label_of_another_zone_has_the_policy_of_the_series() {
    let daily = "DTSTART@20240330T120000 RRULE:FREQ=DAILY;COUNT=1";
    let o = "RECURRENCE-ID@20240330T120000 DTSTART;TZID=Europe/Berlin:20240331T023000";
    let start = |gap| {
        let policy = self::gap(gap);
        let series = build_among(Some(daily), &[o], "America/New_York", policy)?;
        Ok(series.items(at("20250101T0000")).iter().map(show).collect())
    };
    // By +01:00 it is 01:30Z, by +02:00 00:30Z, and the change is at 01:00Z.
    for (gap, want) in [
        (Gap::Forward, "0331T0130"),
        (Gap::Backward, "0331T0030"),
        (Gap::Boundary, "0331T0100"),
    ] {
        assert_eq!(start(gap), Ok(vec![format!("0330T1600: {want}-{want}")]));
    }
    assert_eq!(start(Gap::Reject), Err(Fault::MissingTime));
}

/// "An interface that takes only the zone of the series answers `MissingZone` for another
/// name in DTSTART or DTEND."
#[test]
fn the_other_zones_have_to_be_given() {
    let key = "RECURRENCE-ID@20240604T120000";
    let missing = Some(Fault::MissingZone);
    let berlin = ";TZID=Europe/Berlin:20240604T210000";
    assert_eq!(refused(&[&format!("{key} DTSTART{berlin}")]), missing);
    let end = format!("{key} DTSTART@20240604T150000 DTEND{berlin}");
    assert_eq!(refused(&[&end]), missing);
    let unknown = format!("{key} DTSTART;TZID=Nowhere/Town:20240604T210000");
    let fault = build_among(Some(JUNE), &[&unknown], "America/New_York", STRICT).err();
    assert_eq!(fault, missing);
}

/// Without a master the first TZID gives the zone of the series. A DTSTART or DTEND after
/// it can name another.
#[test]
fn without_a_master_an_override_can_name_another_zone() {
    let built = |o: &str| build_among(None, &[o], "America/New_York", PRE_TRANSITION).unwrap();
    let key = "RECURRENCE-ID@20240604T120000";
    let berlin = "DTSTART;TZID=Europe/Berlin:20240604T210000";
    let end = "DTEND;TZID=Europe/London:20240604T210000";
    let want = ["0604T1600: 0604T1900-0604T2000"];
    items(&built(&format!("{key} {berlin} {end}")), &want);
    // The example of the profile.
    let mixed = "RECURRENCE-ID:20240604T160000Z DTSTART:20240604T190000Z DTEND@20240604T163000";
    items(&built(mixed), &["0604T1600: 0604T1900-0604T2030"]);
}

/// "An end equal to the start": as in an event, also for the later instances of a range.
#[test]
fn an_override_without_a_length() {
    let key = "RECURRENCE-ID@20240604T120000 DTSTART@20240604T150000";
    for end in ["DTEND@20240604T150000", "DURATION:PT0S", "DURATION:P0D"] {
        let series = ny(JUNE, &[&format!("{key} {end}")]);
        june(&series, &[4], &["0604T1600: 0604T1900-0604T1900"]);
    }
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240606T120000 DTEND@20240606T120000";
    let want = [
        "0606T1600: 0606T1600-0606T1600",
        "0607T1600: 0607T1600-0607T1600",
    ];
    june(&ny(JUNE, &[range]), &[6, 7], &want);
}

#[test]
fn without_a_master_the_overrides_give_the_basis() {
    let keys = [
        "RECURRENCE-ID:20240604T160000Z",
        "RECURRENCE-ID@20240605T120000",
    ];
    let want = [
        "0604T1600: 0604T1600-0604T1600",
        "0605T1600: 0605T1600-0605T1600",
    ];
    for with in [keys, [keys[1], keys[0]]] {
        items(&alone(&with, "America/New_York").unwrap(), &want);
    }
    let berlin = "RECURRENCE-ID;TZID=Europe/Berlin:20240604T180000";
    let mixed = alone(&[keys[1], berlin], "America/New_York");
    assert_eq!(mixed.unwrap_err(), Fault::MixedTimeBases);
    let mixed = alone(&[keys[0], "RECURRENCE-ID;VALUE=DATE:20240604"], "UTC");
    assert_eq!(mixed.unwrap_err(), Fault::MixedTimeBases);
    // In UTC a day has 86,400 seconds. A zoned DTSTART puts it in the zone.
    let day = "RECURRENCE-ID:20240309T170000Z DTSTART:20240309T180000Z DURATION:P1D";
    let series = alone(&[day], "UTC").unwrap();
    items(&series, &["0309T1700: 0309T1800-0310T1800"]);
    let day = "RECURRENCE-ID:20240309T170000Z DTSTART@20240309T130000 DURATION:P1D";
    let series = alone(&[day], "America/New_York").unwrap();
    items(&series, &["0309T1700: 0309T1800-0310T1700"]);
}

// ---------------------------------------------------------------- building

/// The first fault of the June series with these overrides.
fn refused(with: &[&str]) -> Option<Fault> {
    build(JUNE, with, "America/New_York", STRICT).err()
}

const BAD_RANGE: &str = "RECURRENCE-ID;RANGE=THISONLY@20240604T120000";
const RECURS: &str = "RECURRENCE-ID@20240604T120000 RRULE:FREQ=DAILY";
/// Neither in UTC nor with a TZID, so another basis than that of the June series.
const FLOATING: &str = "DTSTART:20240604T210000";
const BERLIN_KEY: &str = "RECURRENCE-ID;TZID=Europe/Berlin:20240604T120000";
const MISSING_KEY: &str = "RECURRENCE-ID@20240310T023000";
const BACKWARDS: &str =
    "RECURRENCE-ID@20240604T120000 DTSTART@20240604T150000 DTEND@20240604T140000";

#[test]
fn building_reports_the_first_fault_in_the_order_of_the_steps() {
    // 1 before 2: the master, then the number of overrides.
    let many = vec![overrides(&[BAD_RANGE])[0].clone(); MOST_OVERRIDES + 1];
    let new_york = zone("America/New_York");
    let invalid = JUNE.replace("0603T130000", "0603T110000");
    let build_many = |text: &str, many: &[Override]| {
        Series::build(Some(master(text)), many, &new_york, PRE_TRANSITION).unwrap_err()
    };
    assert_eq!(build_many(&invalid, &many), Fault::Invalid);
    // 2 before 3, and the limit itself is accepted by step 2.
    assert_eq!(build_many(JUNE, &many), Fault::InputLimit);
    assert_eq!(build_many(JUNE, &many[1..]), Fault::Invalid);
    // 3: within one override RANGE, the properties, the basis, the label.
    let all = "RECURRENCE-ID;RANGE=THISONLY;TZID=Europe/Berlin:20240310T023000 RRULE:X";
    assert_eq!(refused(&[all]), Some(Fault::Invalid));
    let all = all.replace("RANGE=THISONLY;", "");
    assert_eq!(refused(&[&all]), Some(Fault::Property));
    let all = all.replace(" RRULE:X", "");
    assert_eq!(refused(&[&all]), Some(Fault::MixedTimeBases));
    assert_eq!(refused(&[MISSING_KEY]), Some(Fault::MissingTime));
    // Between overrides, the order given.
    assert_eq!(refused(&[RECURS, BAD_RANGE]), Some(Fault::Property));
    assert_eq!(refused(&[BAD_RANGE, RECURS]), Some(Fault::Invalid));
    // 3 of the last before 5 of the first.
    let mixed = Some(Fault::MixedTimeBases);
    assert_eq!(refused(&[BACKWARDS, BERLIN_KEY]), mixed);
    assert_eq!(refused(&[BACKWARDS]), Some(Fault::Invalid));
}

#[test]
fn building_step_5_has_an_order_within_an_override() {
    let key = "RECURRENCE-ID@20240604T120000";
    let ask = |rest: &str| refused(&[&format!("{key} {rest}")]);
    let missing = "20240310T023000";
    let repeated = "20241103T013000";
    // The basis of DTSTART and of DTEND before DTEND with DURATION.
    let both = "DTEND:20240604T150000 DURATION:PT1H";
    assert_eq!(ask(both), Some(Fault::MixedTimeBases));
    // DTEND with DURATION before a label.
    let both = format!("DTSTART@{missing} DTEND@{repeated} DURATION:PT1H");
    assert_eq!(ask(&both), Some(Fault::Invalid));
    // The label of DTSTART before that of DTEND.
    let labels = format!("DTSTART@{repeated} DTEND@{missing}");
    assert_eq!(ask(&labels), Some(Fault::RepeatedTime));
    // The label of DTEND before the comparison: March is before June.
    let backwards = format!("DTSTART@20240604T120000 DTEND@{missing}");
    assert_eq!(ask(&backwards), Some(Fault::MissingTime));
    // An end that is earlier than the start, or than the key.
    assert_eq!(ask("DTEND@20240604T115959"), Some(Fault::Invalid));
    assert_eq!(ask("DTEND@20240604T120000"), None);
    // The limit of a length, and one second less.
    assert_eq!(ask("DURATION:PT315537897600S"), Some(Fault::OutOfRange));
    assert_eq!(ask("DURATION:PT315537897599S"), None);
    // Hours on a DATE, although a DATE accepts days.
    let date = |rest: &str| {
        let o = format!("RECURRENCE-ID;VALUE=DATE:20240604 {rest}");
        let master = "DTSTART;VALUE=DATE:20240604";
        build(master, &[&o], "America/New_York", STRICT).err()
    };
    assert_eq!(date("DURATION:PT24H"), Some(Fault::Invalid));
    assert_eq!(date("DURATION:P1D"), None);
    let same = "DTSTART;VALUE=DATE:20240605 DTEND;VALUE=DATE:20240605";
    assert_eq!(date(same), None);
    let earlier = "DTSTART;VALUE=DATE:20240605 DTEND;VALUE=DATE:20240604";
    assert_eq!(date(earlier), Some(Fault::Invalid));
}

#[test]
fn dates_of_dropped_and_cancelled_overrides_are_not_read() {
    let key = "RECURRENCE-ID@20240604T120000";
    for fault in [
        "DTSTART;TZID=Europe/Berlin:20240604T210000",
        FLOATING,
        "DTSTART@nonsense",
        "DTSTART@20240310T023000",
        "DTEND@20240604T130000 DURATION:PT1H",
        "DTEND@20240604T110000",
        "DURATION:nonsense",
    ] {
        let cancelled = format!("{key} {fault} STATUS:CANCELLED");
        june(&ny(JUNE, &[&cancelled]), &[4], &[]);
        let dropped = format!("{key} {fault}");
        let kept = format!("{JUNE_4} SEQUENCE:1");
        let series = build(JUNE, &[&dropped, &kept], "America/New_York", STRICT).unwrap();
        june(&series, &[4], &["0604T1600: 0604T1900-0604T2030"]);
        // Without a master they do not count for the basis either.
        let series = alone(&[&cancelled], "America/New_York").unwrap();
        items(&series, &[]);
    }
    // Step 3 comes before the dropping.
    let kept = format!("{JUNE_4} SEQUENCE:1");
    assert_eq!(refused(&[BAD_RANGE, &kept]), Some(Fault::Invalid));
}

#[test]
fn a_faulty_duration_comes_after_the_bases_and_before_the_rest() {
    let key = "RECURRENCE-ID@20240604T120000";
    let ask = |rest: &str| refused(&[&format!("{key} {rest}")]);
    for value in ["P", "-PT1H", "PT", "P1W2D"] {
        let value = format!("DURATION:{value}");
        assert_eq!(ask(&value), Some(Fault::Invalid), "{value}");
        let mixed = format!("{FLOATING} {value}");
        assert_eq!(ask(&mixed), Some(Fault::MixedTimeBases), "{value}");
        let label = format!("DTSTART@20240310T023000 {value}");
        assert_eq!(ask(&label), Some(Fault::Invalid), "{value}");
    }
}

#[test]
fn a_label_outside_the_supported_years_is_out_of_range() {
    // Tokyo was ahead of UTC in year 1 too, so its first midnight is in year 0.
    let ask = |with: &[&str], name: &str| alone(with, name).err();
    let key = "RECURRENCE-ID;TZID=Asia/Tokyo:";
    let early = Some(Fault::OutOfRange);
    let cancelled = format!("{key}00010101T000000 STATUS:CANCELLED");
    assert_eq!(ask(&[&cancelled], "Asia/Tokyo"), early);
    let moved = format!("{key}20240604T120000 DTSTART;TZID=Asia/Tokyo:00010101T000000");
    assert_eq!(ask(&[&moved], "Asia/Tokyo"), early);
    // 23:30 on the last day in New York is in the year 10000.
    let end = "RECURRENCE-ID@20240604T120000 DTEND@99991231T233000";
    assert_eq!(ask(&[end], "America/New_York"), early);
    // A computed end there is no fault of the building.
    let end = "RECURRENCE-ID@99991231T120000 DURATION:P1D";
    assert_eq!(ask(&[end], "America/New_York"), None);
}

#[test]
fn a_date_whose_midnight_is_missing_or_repeated_has_an_end() {
    // Havana has no midnight on March 10. R gives 05:00Z under every policy that
    // selects nothing, and that is March 10.
    let daily = "DTSTART;VALUE=DATE:20240308 RRULE:FREQ=DAILY;COUNT=2";
    let o = "RECURRENCE-ID;RANGE=THISANDFUTURE;VALUE=DATE:20240308 DTSTART;VALUE=DATE:20240309";
    let want = [
        "0308T0500: 0309T0500-0310T0500",
        "0309T0500: 0310T0500-0311T0400",
    ];
    for policy in [gap(Gap::Skip), gap(Gap::Reject), PRE_TRANSITION] {
        items(
            &build(daily, &[o], "America/Havana", policy).unwrap(),
            &want,
        );
    }
    // The example: March 9 moves to March 10, alone and as a range.
    let daily = "DTSTART;VALUE=DATE:20240308 RRULE:FREQ=DAILY;COUNT=3";
    for (range, last) in [
        ("", "0311T0400-0312T0400"),
        (";RANGE=THISANDFUTURE", "0312T0400-0313T0400"),
    ] {
        let o = format!("RECURRENCE-ID{range};VALUE=DATE:20240309 DTSTART;VALUE=DATE:20240310");
        let series = build(daily, &[&o], "America/Havana", gap(Gap::Skip)).unwrap();
        // No instance of March 10 under Skip, and it spends no COUNT.
        let want = [
            "0308T0500: 0308T0500-0309T0500",
            "0309T0500: 0310T0500-0311T0400",
            &format!("0311T0400: {last}"),
        ];
        items(&series, &want);
    }
    // Under Both the second midnight of November 3 is November 3 too.
    let daily = "DTSTART;VALUE=DATE:20241102 RRULE:FREQ=DAILY;COUNT=2";
    let o = "RECURRENCE-ID;RANGE=THISANDFUTURE;VALUE=DATE:20241102 DURATION:P1D";
    let series = build(daily, &[o], "America/Havana", fold(Fold::Both)).unwrap();
    let want = [
        "1102T0400: 1102T0400-1103T0400",
        "1103T0400: 1103T0400-1104T0500",
        "1103T0500: 1103T0500-1104T0500",
    ];
    items(&series, &want);
}

#[test]
fn the_order_of_the_faults_of_one_value() {
    let ask = |o: &str| refused(&[o]);
    let key = "RECURRENCE-ID@20240604T120000";
    let berlin = "DTSTART;TZID=Europe/Berlin:20240604T210000";
    let floating = FLOATING;
    // DTSTART is read before DTEND.
    let mixed = Some(Fault::MixedTimeBases);
    assert_eq!(ask(&format!("{key} {floating} DTEND@20240604T2500")), mixed);
    // The key is read in step 3.
    let invalid = Some(Fault::Invalid);
    let short = format!("RECURRENCE-ID@20240604T12 {berlin}");
    assert_eq!(ask(&short), invalid);
    // A parameter before the grammar, the grammar before the basis, and the
    // basis before a second occurrence. DTSTART is wholly before DTEND.
    let parameter = Some(Fault::Parameter);
    assert_eq!(ask("RECURRENCE-ID;X-A=1;TZID=Europe/Berlin:x"), parameter);
    assert_eq!(ask(&format!("{key} DTSTART;X-A=1:x")), parameter);
    assert_eq!(ask("RECURRENCE-ID;TZID=Europe/Berlin:x"), invalid);
    assert_eq!(ask(&format!("{key} {floating} {floating}")), mixed);
    // The zone of a name comes with the basis, and so before a second occurrence too.
    let missing = Some(Fault::MissingZone);
    assert_eq!(ask(&format!("{key} {berlin} {berlin}")), missing);
    let twice = "DTSTART@20240604T150000 DTSTART@20240604T150000";
    assert_eq!(ask(&format!("{key} {twice}")), invalid);
    let end = "DTEND:20240604T230000";
    assert_eq!(ask(&format!("{key} {twice} {end}")), invalid);
    // The key twice, in step 3 and before its label, also if it is cancelled.
    let twice = format!("{MISSING_KEY} {MISSING_KEY} STATUS:CANCELLED");
    assert_eq!(ask(&twice), invalid);
    // DURATION carries no parameter, and comes after DTEND.
    assert_eq!(ask(&format!("{key} DURATION;X-A=1:P")), parameter);
    assert_eq!(ask(&format!("{key} {end} DURATION;X-A=1:P")), mixed);
}

#[test]
fn faults_of_sequence_and_dtstamp_come_in_step_3() {
    let late = "RECURRENCE-ID@20240604T120000 DTSTART@20240604T150000 DTEND@20240604T140000";
    for status in ["", " STATUS:CANCELLED"] {
        for fault in ["SEQUENCE:-1", "SEQUENCE:x", "DTSTAMP:xZ"] {
            // The basis of the next key is a fault of step 3 as well, but later.
            let o = format!("{late} {fault}{status}");
            assert_eq!(refused(&[&o, BERLIN_KEY]), Some(Fault::Invalid), "{o}");
        }
        // After the label of the key.
        let o = format!("{MISSING_KEY} SEQUENCE:-1{status}");
        assert_eq!(refused(&[&o]), Some(Fault::MissingTime));
    }
    let o = format!("{JUNE_4} STATUS:NONSENSE SUMMARY:x");
    assert_eq!(refused(&[&o]), None);
}

/// A second STATUS with another value is `Invalid(Reason::Property)`, and one with the same
/// value changes nothing.
#[test]
fn an_override_with_two_statuses() {
    let invalid = Some(Fault::Invalid);
    let values = ["CANCELLED", "CONFIRMED", "x"];
    for first in values {
        assert_eq!(refused(&[&format!("{JUNE_4} STATUS:{first}")]), None);
        for second in values {
            let o = format!("{JUNE_4} STATUS:{first} STATUS:{second}");
            if first == second {
                assert_eq!(refused(&[&o]), None, "{o}");
                let lower = o.replace("STATUS:C", "STATUS;X-A=1:c");
                assert_eq!(refused(&[&lower]), None, "{lower}");
                continue;
            }
            assert_eq!(refused(&[&o]), invalid, "{o}");
            // Step 3 comes before one of two equal keys is dropped.
            let kept = format!("{JUNE_4} SEQUENCE:1");
            assert_eq!(refused(&[&o, &kept]), invalid, "{o}");
        }
    }
    // After the label of the key and what comes before that, and before SEQUENCE and
    // DTSTAMP, whose faults here are no `Invalid`.
    let twice = "STATUS:CANCELLED STATUS:CONFIRMED";
    let ask = |o: &str| refused(&[&format!("{o} {twice}")]);
    assert_eq!(ask(MISSING_KEY), Some(Fault::MissingTime));
    assert_eq!(ask(RECURS), Some(Fault::Property));
    assert_eq!(ask(BERLIN_KEY), Some(Fault::MixedTimeBases));
    assert_eq!(ask(&format!("{JUNE_4} SEQUENCE;X-A=1:1")), invalid);
    assert_eq!(ask(&format!("{JUNE_4} DTSTAMP:x")), invalid);
    // It is a fault of its override, before those of the next one and after those of the
    // one before.
    let twice = format!("{JUNE_4} {twice}");
    assert_eq!(refused(&[&twice, BERLIN_KEY]), invalid);
    let mixed = Some(Fault::MixedTimeBases);
    assert_eq!(refused(&[BERLIN_KEY, &twice]), mixed);
}

/// "A second DTSTART, DTEND, DURATION, SEQUENCE or DTSTAMP that is itself faulty has the
/// fault of its line, because the faults of a line come before repetition".
#[test]
fn a_faulty_repetition_has_the_fault_of_its_line() {
    let key = "RECURRENCE-ID@20240604T120000";
    let ask = |rest: &str| refused(&[&format!("{key} {rest}")]);
    let invalid = Some(Fault::Invalid);
    let parameter = Some(Fault::Parameter);
    let mixed = Some(Fault::MixedTimeBases);
    for name in ["DTSTART", "DTEND"] {
        for (second, want) in [
            (";X-A=1:20240604T190000Z", parameter),
            (";VALUE=TIME:150000", Some(Fault::ValueType)),
            (":20240604T190060Z", Some(Fault::LeapSecond)),
            // A sound form comes before the basis, which "is compared first", before the
            // repetition.
            (
                ";TZID=Europe/Berlin:20240604T210000",
                Some(Fault::MissingZone),
            ),
            (":20240604T150000", mixed),
            // The example of the profile, and no fault but the repetition.
            (":2024", invalid),
            ("@20240604T150000", invalid),
            // A label is resolved after the repetition.
            ("@20240310T023000", invalid),
        ] {
            let twice = format!("{name}@20240604T150000 {name}{second}");
            assert_eq!(ask(&twice), want, "{twice}");
            // "The repetition" is found on the second line. A third is not read.
            let thrice = format!("{name}@20240604T150000 {twice}");
            assert_eq!(ask(&thrice), invalid, "{thrice}");
        }
    }
    // DTSTART is wholly before DTEND, and DTEND before DURATION.
    let start = "DTSTART@20240604T150000 DTSTART;X-A=1:x";
    assert_eq!(ask(&format!("DTEND:20240604T200060Z {start}")), parameter);
    // The basis of each DTEND is compared: the second is floating.
    let end = "DTSTART@20240604T130000 DTEND@20240604T140000 DTEND:20240604T190000";
    assert_eq!(ask(end), mixed);
    let end = "DTSTART@20240604T130000 DTEND@20240604T140000 DTEND:20240604T190000Z";
    assert_eq!(ask(end), invalid);
    assert_eq!(ask("DURATION:PT1H DURATION;X-A=1:PT1H"), parameter);
    for second in ["PT1H", "x", "PT0S", "-PT1H", "PT315537897600S"] {
        assert_eq!(ask(&format!("DURATION:PT1H DURATION:{second}")), invalid);
    }
    // DTSTAMP in step 3, so also in a cancelled override.
    for (second, want) in [
        (";X-A=1:20240601T000000Z", parameter),
        (";VALUE=TEXT:x", Some(Fault::ValueType)),
        (":20240601T000000", Some(Fault::ExpectedUtc)),
        (":20240601T000060Z", Some(Fault::LeapSecond)),
        (":20240631T000000Z", invalid),
        (":20240601T000000Z", invalid),
    ] {
        let twice = format!("DTSTAMP:20240601T000000Z DTSTAMP{second} STATUS:CANCELLED");
        assert_eq!(ask(&twice), want, "{twice}");
    }
    // Without a master the first DTSTART gives the zone that the second is compared with.
    let start = |second: &str| {
        let key = "RECURRENCE-ID:20240604T160000Z DTSTART:20240604T170000Z";
        alone(&[&format!("{key} DTSTART{second}")], "America/New_York").err()
    };
    let berlin = ";TZID=Europe/Berlin:20240604T210000";
    assert_eq!(start(berlin), Some(Fault::MissingZone));
    assert_eq!(start("@20240604T150000"), invalid);
}

/// "A RECURRENCE-ID with RANGE given twice is `Invalid(Reason::DuplicateParameter)`, also if
/// both values are the same." The model has no reason of an `Invalid`.
#[test]
fn a_repeated_range_is_invalid() {
    let ask = |head: &str| refused(&[&format!("RECURRENCE-ID;{head}:20240604T160000Z")]);
    let invalid = Some(Fault::Invalid);
    let values = ["THISANDFUTURE", "THISANDPRIOR", "ALL"];
    for first in values {
        for second in values {
            let twice = format!("RANGE={first};RANGE={second}");
            assert_eq!(ask(&twice), invalid, "{twice}");
            // From left to right, and all of them before a value of RANGE counts.
            assert_eq!(ask(&format!("{twice};X-A=1")), invalid);
            let other = Some(Fault::Parameter);
            assert_eq!(ask(&format!("X-A=1;{twice}")), other);
            let between = format!("RANGE={first};X-A=1;RANGE={second}");
            assert_eq!(ask(&between), other);
        }
    }
    // Another line has no RANGE at all.
    let start = "RECURRENCE-ID@20240604T120000 DTSTART;RANGE=ALL;RANGE=ALL:x";
    assert_eq!(refused(&[start]), Some(Fault::Parameter));
}

/// "A parameter with an empty value, quoted or not, is `Invalid(EmptyParameter)` before its
/// name is looked at", and the parameters come before the value and its basis.
#[test]
fn an_empty_tzid_is_invalid() {
    let key = "RECURRENCE-ID@20240604T120000";
    let invalid = Some(Fault::Invalid);
    for empty in ["TZID=", "TZID=\"\""] {
        let line = format!(";{empty}:20240604T150000");
        assert_eq!(refused(&[&format!("RECURRENCE-ID{line}")]), invalid);
        for name in ["DTSTART", "DTEND", "DTSTAMP"] {
            assert_eq!(refused(&[&format!("{key} {name}{line}")]), invalid);
            // From left to right.
            let o = format!("{key} {name};{empty};X-A=1:x");
            assert_eq!(refused(&[&o]), invalid);
            let o = format!("{key} {name};X-A=1;{empty}:x");
            assert_eq!(refused(&[&o]), Some(Fault::Parameter));
        }
        // Without a master it is no zone that is missing.
        let o = format!("RECURRENCE-ID{line}");
        assert_eq!(alone(&[&o], "America/New_York").err(), invalid);
    }
}

/// "A second DTSTART, DTEND, DURATION, SEQUENCE or DTSTAMP that is itself faulty has the
/// fault of its line". In step 3, so also in a cancelled override and before DTSTAMP.
#[test]
fn a_faulty_second_sequence_has_the_fault_of_its_line() {
    for (second, want) in [
        (";X-A=1:1", Fault::Parameter),
        (":x", Fault::Invalid),
        (":-1", Fault::Invalid),
        // Two values that differ are no fault of the line, and the next is DTSTAMP.
        (":2", Fault::ExpectedUtc),
    ] {
        let twice = format!("SEQUENCE:1 SEQUENCE{second} DTSTAMP:x STATUS:CANCELLED");
        let o = format!("RECURRENCE-ID@20240604T120000 {twice}");
        assert_eq!(refused(&[&o]), Some(want), "{o}");
        // One value twice is no fault, so a third line is read.
        let o = o.replacen("SEQUENCE:1", "SEQUENCE:1 SEQUENCE:1", 1);
        assert_eq!(refused(&[&o]), Some(want), "{o}");
    }
}

/// The four lines whose parameters an override reads as a fragment reads those of DTSTART.
/// `line` is what follows the name.
#[track_caller]
fn each_dated_line(line: &str, want: Option<Fault>) {
    assert_eq!(refused(&[&format!("RECURRENCE-ID{line}")]), want, "{line}");
    for name in ["DTSTART", "DTEND", "DTSTAMP"] {
        let o = format!("RECURRENCE-ID@20240604T120000 {name}{line}");
        assert_eq!(refused(&[&o]), want, "{o}");
    }
}

/// "A name written a second time is `Invalid(DuplicateParameter)`, whatever its value", and
/// each parameter "has its own fault where it is read", from left to right.
#[test]
fn a_repeated_parameter_is_invalid() {
    let invalid = Some(Fault::Invalid);
    let ny = "TZID=America/New_York";
    for line in [
        // Both are equal, and the value is sound.
        format!(";{ny};{ny}:20240604T150000"),
        format!(";TZID=Europe/Berlin;{ny}:20240604T150000"),
        ";VALUE=DATE-TIME;VALUE=DATE-TIME:20240604T190000Z".into(),
        // "Whatever its value": the second one is not looked at.
        ";VALUE=DATE;VALUE=PERIOD:20240604".into(),
        // Before a later parameter and before the value.
        format!(";{ny};{ny};X-A=1:x"),
        ";VALUE=DATE;VALUE=DATE;X-A=1:x".into(),
    ] {
        each_dated_line(&line, invalid);
    }
    // The rows of the table that have another fault first.
    each_dated_line(";VALUE=PERIOD;VALUE=PERIOD:x", Some(Fault::ValueType));
    each_dated_line(&format!(";{ny};X-A=1;{ny}:x"), Some(Fault::Parameter));
}

/// "A parameter with an empty value, quoted or not, is `Invalid(EmptyParameter)` before its
/// name is looked at".
#[test]
fn an_empty_parameter_is_invalid_whatever_its_name() {
    let invalid = Some(Fault::Invalid);
    let parameter = Some(Fault::Parameter);
    for empty in ["X-A=", "VALUE=", "RANGE=", "="] {
        for quotes in ["", "\"\""] {
            each_dated_line(&format!(";{empty}{quotes}:20240604T190000Z"), invalid);
            each_dated_line(&format!(";{empty}{quotes};X-B=1:x"), invalid);
            each_dated_line(&format!(";X-B=1;{empty}{quotes}:x"), parameter);
        }
    }
    // A repetition whose second value is empty is Invalid for either.
    each_dated_line(";VALUE=DATE;VALUE=:x", invalid);
    // An empty name is another name than TZID and VALUE.
    each_dated_line(";=x:x", parameter);
}

/// "The name of a parameter and the value of VALUE compare without regard to case, so
/// `tzid=America/New_York;TZID=America/New_York` is a repetition."
#[test]
fn parameters_compare_without_regard_to_case() {
    let zone = "America/New_York";
    let key = "RECURRENCE-ID@20240604T120000";
    for tzid in ["tzid", "Tzid"] {
        let o = format!(
            "RECURRENCE-ID;{tzid}={zone}:20240604T120000 DTSTART;{tzid}={zone}:20240604T150000 \
             DTEND;{tzid}={zone}:20240604T163000"
        );
        let moved = ["0604T1600: 0604T1900-0604T2030"];
        june(&ny(JUNE, &[&o]), &[4], &moved);
        each_dated_line(
            &format!(";{tzid}={zone};TZID={zone}:x"),
            Some(Fault::Invalid),
        );
    }
    // The text of a TZID is compared as it is written.
    let other = format!("{key} DTSTART;tzid=america/new_york:20240604T150000");
    assert_eq!(refused(&[&other]), Some(Fault::MissingZone));
    for value in ["value=date-time", "VALUE=Date-Time"] {
        each_dated_line(
            &format!(";{value}:20240604T190060Z"),
            Some(Fault::LeapSecond),
        );
        let stamped = format!("{key} DTSTAMP;{value}:20240601T000000Z");
        assert_eq!(refused(&[&stamped]), None);
    }
    each_dated_line(";value=time:x", Some(Fault::ValueType));
    // A DATE in a zoned series, and with a TZID.
    let date = format!("{key} DTSTART;value=date:20240604");
    assert_eq!(refused(&[&date]), Some(Fault::MixedTimeBases));
    let both = format!("{key} DTSTART;value=date;tzid={zone}:20240604");
    assert_eq!(refused(&[&both]), Some(Fault::Invalid));
    // RANGE is a name too. The range moves June 4 to 7 by an hour.
    let range = "RECURRENCE-ID;range=THISANDFUTURE@20240604T120000 DTSTART@20240604T130000";
    let moved = [4, 5, 6, 7].map(|d| format!("060{d}T1600: 060{d}T1700-060{d}T1700"));
    june(
        &ny(JUNE, &[range]),
        &[4, 5, 6, 7],
        &moved.each_ref().map(|item| &item[..]),
    );
    let range = |head: &str| refused(&[&format!("RECURRENCE-ID;{head}:20240604T160000Z")]);
    let parameter = Some(Fault::Parameter);
    assert_eq!(range("range=THISANDPRIOR"), parameter);
    assert_eq!(range("range=ALL;Range=ALL"), Some(Fault::Invalid));
}

/// The lines of one property "are read in the order given, and each is finished before the
/// next, as in a fragment". A second RECURRENCE-ID "is read after the first one, its RANGE
/// and the check for RRULE".
#[test]
fn a_faulty_second_key_has_the_fault_of_its_line() {
    let key = "RECURRENCE-ID@20240604T120000";
    let ask = |rest: &str| refused(&[&format!("{key} {rest}")]);
    let invalid = Some(Fault::Invalid);
    let parameter = Some(Fault::Parameter);
    let mixed = Some(Fault::MixedTimeBases);
    for (second, want) in [
        (";X-A=1:x", parameter),
        (";VALUE=TIME:120000", Some(Fault::ValueType)),
        (";RANGE=THISANDPRIOR:x", parameter),
        // Its parameters before its RANGE, and its RANGE before its value and basis.
        (";RANGE=ALL;X-A=1:x", parameter),
        (";RANGE=ALL:20240604T120060Z", invalid),
        (":20240604T120060Z", Some(Fault::LeapSecond)),
        (";TZID=Europe/Berlin:20240604T180000", mixed),
        (":20240604T120000", mixed),
        // The repetition, also with a sound RANGE, and before a label is resolved.
        (":20240604T160000Z", invalid),
        (";RANGE=THISANDFUTURE:20240604T160000Z", invalid),
        ("@20240310T023000", invalid),
    ] {
        let twice = format!("RECURRENCE-ID{second} STATUS:CANCELLED");
        assert_eq!(ask(&twice), want, "{twice}");
        // A third line is not read.
        assert_eq!(ask(&format!("{key} {twice}")), invalid, "{twice}");
        // The check for RRULE is before the second line.
        let ruled = format!("{twice} RRULE:FREQ=DAILY");
        assert_eq!(ask(&ruled), Some(Fault::Property), "{ruled}");
    }
    // The first line is finished first: its value, and its basis.
    let second = "RECURRENCE-ID;X-A=1:x";
    assert_eq!(refused(&[&format!("RECURRENCE-ID:2024 {second}")]), invalid);
    assert_eq!(refused(&[&format!("{BERLIN_KEY} {second}")]), mixed);
    // Without a master the second line can be the first value with a TZID.
    let bare = "RECURRENCE-ID:20240604T160000Z";
    let berlin = format!("{bare} {BERLIN_KEY}");
    let missing = Some(Fault::MissingZone);
    assert_eq!(alone(&[&berlin], "America/New_York").err(), missing);
    assert_eq!(alone(&[&berlin], "Europe/Berlin").err(), invalid);
}

/// The same for two faulty lines of the other properties.
#[test]
fn of_two_faulty_lines_the_first_has_the_fault() {
    let key = "RECURRENCE-ID@20240604T120000";
    let ask = |rest: &str| refused(&[&format!("{key} {rest}")]);
    let invalid = Some(Fault::Invalid);
    assert_eq!(ask("DTSTART:2024 DTSTART;X-A=1:1"), invalid);
    assert_eq!(ask("DURATION:P DURATION;X-A=1:PT1H"), invalid);
    let floating = "DTEND:20240604T210000 DTEND;X-A=1:x";
    assert_eq!(ask(floating), Some(Fault::MixedTimeBases));
}

/// "Parameters of STATUS are never looked at".
#[test]
fn parameters_of_status_are_not_looked_at() {
    for parameters in ["X-A=1", "X-A", "", "X-A=", "VALUE=DATE;VALUE=DATE"] {
        let o = format!("{JUNE_4} STATUS;{parameters}:CANCELLED");
        june(&ny(JUNE, &[&o]), &[4], &[]);
    }
}

/// "The quotes are not part of the zone name", and a quoted TZID "can contain `:`, `;` or
/// `,`".
#[test]
fn a_quoted_tzid_is_the_zone_without_the_quotes() {
    let quoted = |text: &str| text.replace('@', ";TZID=\"America/New_York\":");
    // As the first example of the profile.
    let o = quoted(JUNE_4);
    let moved = ["0604T1600: 0604T1900-0604T2030"];
    june(&ny(JUNE, &[&o]), &[4], &moved);
    let stamped = quoted(&format!("{JUNE_4} DTSTAMP@20240601T000000Z"));
    assert_eq!(refused(&[&stamped]), Some(Fault::Invalid));
    // One line in quotes and the other without have one basis, and a repetition is one.
    let one = "RECURRENCE-ID@20240604T120000 DTSTART@20240604T150000";
    let end = quoted("DTEND@20240604T163000");
    june(&ny(JUNE, &[&format!("{one} {end}")]), &[4], &moved);
    let twice = ";TZID=\"America/New_York\";TZID=America/New_York:x";
    each_dated_line(twice, Some(Fault::Invalid));
    // Without a master the name is that of the given zone, or it is missing.
    assert_eq!(alone(&[&o], "America/New_York").err(), None);
    assert_eq!(alone(&[&o], "UTC").err(), Some(Fault::MissingZone));
    // 12:00 at +14:00 is 22:00Z on the day before.
    let odd = "Test;East:1,2";
    let east = Zone::table(odd, 14 * 3_600, &[]);
    let key = Override::read(&format!("RECURRENCE-ID;TZID=\"{odd}\":20240604T120000"));
    let series = Series::build(None, &[key.unwrap()], &east, PRE_TRANSITION).unwrap();
    items(&series, &["0603T2200: 0603T2200-0603T2200"]);
    // A quoted VALUE names no value type.
    each_dated_line(";VALUE=\"DATE\":20240604", Some(Fault::ValueType));
}

/// The fault of reading or building the June series with one override, given line by line.
fn refused_text(override_lines: &str) -> Option<Fault> {
    let new_york = zone("America/New_York");
    let build = |o| Series::build(Some(master(JUNE)), &[o], &new_york, STRICT);
    Override::read(override_lines).and_then(build).err()
}

/// "A `:` or `;` between quotes separates nothing. A line is malformed [...] if it has no
/// `:` outside quotes or nothing before the first `:` or `;`".
#[test]
fn an_override_with_an_open_quote_is_invalid() {
    let open = [
        ";TZID=\"America/New_York:20240604T120000",
        ";X-A=a\"b:20240604T120000",
        // Three quotes, of which the last one opens. X-A alone would be `Unsupported`.
        ";X-A=\"a\"\":20240604T120000",
        ";VALUE=TIME;TZID=\"America/New_York:20240604T120000",
    ];
    for line in open {
        each_dated_text(line, Some(Fault::Invalid));
    }
    // A quote in a value opens nothing: the value has no such form.
    each_dated_text(":\"20240604T120000Z", Some(Fault::Invalid));
}

/// `each_dated_line` for lines that `Override::read` can refuse.
#[track_caller]
fn each_dated_text(line: &str, want: Option<Fault>) {
    let key = "RECURRENCE-ID;TZID=America/New_York:20240604T120000";
    let key_line = format!("RECURRENCE-ID{line}");
    assert_eq!(refused_text(&key_line), want, "{line}");
    for name in ["DTSTART", "DTEND", "DTSTAMP"] {
        let o = format!("{key}\n{name}{line}");
        assert_eq!(refused_text(&o), want, "{o}");
    }
}

/// "A malformed line is `Invalid(Reason::ContentLine)`, whatever its property, so also a
/// SUMMARY and also in an override that is cancelled or dropped. [...] It comes after the
/// faults of the overrides before it."
#[test]
fn a_malformed_line_of_an_override() {
    let key = "RECURRENCE-ID@20240604T120000";
    for line in [
        "DTSTART",
        "DTSTART;TZID=\"America/New_York:20240604T120000",
        ":x",
        ";A=1:x",
        "SUMMARY",
        "SUMMARY;X-A=\"a:b",
        "STATUS",
        "SEQUENCE;X-A=\"a:1",
    ] {
        let invalid = Some(Fault::Invalid);
        let o = format!("{key} {line}");
        assert_eq!(refused(&[&o]), invalid, "{o}");
        // The line of the key can be the malformed one.
        assert_eq!(refused(&[line]), invalid, "{line}");
        assert_eq!(refused(&[&format!("{o} STATUS:CANCELLED")]), invalid);
        // The second one is kept, as it has the greater SEQUENCE.
        let later = format!("{key} SEQUENCE:1");
        assert_eq!(refused(&[&o, &later]), invalid);
        // Before the other faults of the override, in whatever order the lines are.
        for other in [
            "RECURRENCE-ID;X-A=1:x",
            "RECURRENCE-ID;RANGE=THISANDPRIOR@20240604T120000",
            "RECURRENCE-ID@20240604T120000 RRULE:FREQ=DAILY",
            "RECURRENCE-ID:20240604T120060Z",
            BERLIN_KEY,
            MISSING_KEY,
        ] {
            assert!(![None, invalid].contains(&refused(&[other])), "{other}");
            assert_eq!(refused(&[&format!("{other} {line}")]), invalid);
            // After a fault of an earlier override, and before one of a later one.
            assert_eq!(refused(&[other, &o]), refused(&[other]));
            assert_eq!(refused(&[&o, other]), invalid);
        }
        // Step 5 of an earlier override comes after it, and the master before it.
        let forbidden = format!("{key} DTSTART;X-A=1:x");
        assert_eq!(refused(&[&forbidden]), Some(Fault::Parameter));
        let next = format!("RECURRENCE-ID@20240605T120000 {line}");
        assert_eq!(refused(&[&forbidden, &next]), invalid);
        let master = format!("{JUNE} EXDATE;X-A=1:x");
        let built = build(&master, &[&o], "America/New_York", STRICT);
        assert_eq!(built.err(), Some(Fault::Parameter));
        assert_eq!(alone(&[&o], "America/New_York").err(), invalid);
    }
    // In an override a list is a fault of the form.
    let list = format!("{key} DTSTART:20240604T190000Z,20240604T190060Z");
    assert_eq!(refused(&[&list]), Some(Fault::Invalid));
}

/// "A TZID with a quote other than the two around it is `Invalid(ParameterQuotes)`. Quotes
/// in another parameter are not judged."
#[test]
fn other_quotes_in_a_tzid_are_invalid() {
    for tzid in [
        "\"America\"/New_York",
        "America\"/New\"_York",
        "\"\"America/New_York\"\"",
        "\"America/\"\"New_York\"",
        "\"\"\"\"",
    ] {
        each_dated_text(
            &format!(";TZID={tzid}:20240604T120000"),
            Some(Fault::Invalid),
        );
        // "Each has its own fault where it is read", from left to right.
        let line = format!(";TZID={tzid};X-A=1:20240604T120000");
        each_dated_text(&line, Some(Fault::Invalid));
        let line = format!(";X-A=1;TZID={tzid}:20240604T120000");
        each_dated_text(&line, Some(Fault::Parameter));
    }
    // The `:` in quotes is no end of the line, so X-A is read, and refused by its name.
    for quoted in ["a\"b\"", "a\"b:c;d\"", "\"a\"b"] {
        let line = format!(";X-A={quoted}:20240604T120000");
        each_dated_text(&line, Some(Fault::Parameter));
    }
}

/// "The names of properties and the value `CANCELLED` compare without regard to case."
#[test]
fn names_of_properties_and_cancelled_compare_without_regard_to_case() {
    let moved = ["0604T1600: 0604T1900-0604T2030"];
    let names = "recurrence-id@20240604T120000 DtStart@20240604T150000 dtend@20240604T163000";
    june(&ny(JUNE, &[names]), &[4], &moved);
    let key = "RECURRENCE-ID@20240604T120000";
    for (line, want) in [
        ("dtstart:x", Fault::Invalid),
        ("Dtstart;X-A=1:x", Fault::Parameter),
        ("dtend:x", Fault::Invalid),
        ("duration:P", Fault::Invalid),
        ("sequence:-1", Fault::Invalid),
        ("dtstamp:20240601T000000", Fault::ExpectedUtc),
        ("rrule:FREQ=DAILY", Fault::Property),
        ("rdate:x", Fault::Property),
        ("exDate:x", Fault::Property),
        ("exrule:x", Fault::Property),
        // Two lines of one property.
        (
            "DTSTART@20240604T150000 dtstart@20240604T150000",
            Fault::Invalid,
        ),
        ("STATUS:CONFIRMED status:CANCELLED", Fault::Invalid),
        ("recurrence-id@20240604T120000", Fault::Invalid),
    ] {
        let o = format!("{key} {line}");
        assert_eq!(refused(&[&o]), Some(want), "{o}");
    }
    let range = "recurrence-id;RANGE=THISANDFUTURE@20240607T120000 dtstart@20240607T150000 dtend@20240607T160000";
    june(
        &ny(JUNE, &[range]),
        &[7],
        &["0607T1600: 0607T1900-0607T2000"],
    );
    for status in [
        "STATUS:cancelled",
        "status:CANCELLED",
        "Status;X-A=1:Cancelled",
    ] {
        june(&ny(JUNE, &[&format!("{JUNE_4} {status}")]), &[4], &[]);
    }
    // Any other STATUS has no effect.
    for status in ["STATUS:canceled", "STATUS:cancelled-"] {
        june(&ny(JUNE, &[&format!("{JUNE_4} {status}")]), &[4], &moved);
    }
}

/// "The quotes are not part of the zone name", in a master too.
#[test]
fn a_master_with_a_quoted_tzid_has_the_zone_without_the_quotes() {
    let quoted = JUNE.replace('@', ";TZID=\"America/New_York\":");
    let moved = ["0604T1600: 0604T1900-0604T2030"];
    // The key has the TZID without quotes, which is one basis.
    june(&ny(&quoted, &[JUNE_4]), &[4], &moved);
    let o = JUNE_4.replace('@', ";TZID=\"America/New_York\":");
    june(&ny(&quoted, &[&o]), &[4], &moved);
}

/// "One without `=` is `Invalid(Parameter)`", also "an empty parameter".
#[test]
fn a_parameter_without_a_value_is_invalid() {
    for bare in ["X-A", "TZID", "RANGE", ""] {
        each_dated_line(&format!(";{bare}:20240604T190000Z"), Some(Fault::Invalid));
        each_dated_line(&format!(";{bare};X-B=1:x"), Some(Fault::Invalid));
        each_dated_line(&format!(";X-B=1;{bare}:x"), Some(Fault::Parameter));
    }
}

/// "The value compares without regard to case, as that of VALUE does [...] A quoted value is
/// another value and `Invalid(Reason::Parameter)`."
#[test]
fn the_value_of_range_compares_without_regard_to_case() {
    let ask = |value: &str| refused(&[&format!("RECURRENCE-ID;RANGE={value}@20240604T120000")]);
    for value in ["thisandfuture", "ThisAndFuture"] {
        assert_eq!(ask(value), None);
        // It is a range: June 4 to 7 move by an hour.
        let o = format!("RECURRENCE-ID;RANGE={value}@20240604T120000 DTSTART@20240604T130000");
        let moved = [4, 5, 6, 7].map(|d| format!("060{d}T1600: 060{d}T1700-060{d}T1700"));
        let moved = moved.each_ref().map(|item| &item[..]);
        june(&ny(JUNE, &[&o]), &[4, 5, 6, 7], &moved);
    }
    assert_eq!(ask("thisandprior"), Some(Fault::Parameter));
    for value in ["all", "\"THISANDFUTURE\"", "\"THISANDPRIOR\""] {
        assert_eq!(ask(value), Some(Fault::Invalid), "{value}");
    }
}

/// "SEQUENCE takes no parameter. Any parameter is `Unsupported(Reason::Parameter)`, also an
/// empty or malformed one, as for DURATION."
#[test]
fn sequence_and_duration_take_no_parameter() {
    for parameter in ["X-A=1", "X-A=", "X-A", "", "TZID=\"\"", "VALUE=INTEGER"] {
        for line in ["SEQUENCE;P:x", "DURATION;P:x"] {
            let o = format!("RECURRENCE-ID@20240604T120000 {line}").replace('P', parameter);
            assert_eq!(refused(&[&o]), Some(Fault::Parameter), "{o}");
        }
    }
}

#[test]
fn labels_at_the_edges_of_the_years() {
    let honolulu = |end: &str| {
        let at = |date: &str| format!(";TZID=Pacific/Honolulu:9999123{date}");
        let daily = format!("DTSTART{} RRULE:FREQ=DAILY", at("0T120000"));
        let (key, start, end) = (at("1T120000"), at("1T130000"), at(end));
        let o = format!("RECURRENCE-ID{key} DTSTART{start} DTEND{end}");
        let series = build(&daily, &[&o], "Pacific/Honolulu", PRE_TRANSITION)?;
        Ok(show(series.items(LAST + 1).last().unwrap()))
    };
    assert_eq!(honolulu("1T140000"), Err(Fault::OutOfRange));
    let last = "99991231T2200: 99991231T2300-99991231T235959";
    assert_eq!(honolulu("1T135959"), Ok(last.to_string()));
    let east = |o: &str| {
        let o = o.replace('+', ";TZID=Test/East:");
        let daily = "DTSTART;TZID=Test/East:00010102T000000 RRULE:FREQ=DAILY;COUNT=2";
        build(daily, &[&o], "Test/East", PRE_TRANSITION).err()
    };
    let early = Some(Fault::OutOfRange);
    assert_eq!(east("RECURRENCE-ID+00010101T000000"), early);
    // DTSTART is January 1 01:00Z and DTEND the day before at 23:00Z.
    let key = "RECURRENCE-ID+00010102T000000";
    let o = format!("{key} DTSTART+00010101T150000 DTEND+00010101T130000");
    assert_eq!(east(&o), early);
    assert_eq!(east(key), None);
}

#[test]
fn without_a_master_the_first_tzid_stands_for_its_zone() {
    let ny = "RECURRENCE-ID@20240605T120000";
    let built = |with: &[&str], name: &str| alone(with, name).err();
    let (new_york, berlin) = ("America/New_York", "Europe/Berlin");
    let (missing, mixed) = (Some(Fault::MissingZone), Some(Fault::MixedTimeBases));
    assert_eq!(built(&[BERLIN_KEY], new_york), missing);
    assert_eq!(built(&[BERLIN_KEY], berlin), None);
    assert_eq!(built(&[BERLIN_KEY, ny], new_york), missing);
    assert_eq!(built(&[BERLIN_KEY, ny], berlin), mixed);
    assert_eq!(built(&[ny, BERLIN_KEY], new_york), mixed);
    assert_eq!(built(&[ny, BERLIN_KEY], berlin), missing);
    // Every key is read before any DTSTART.
    let start = "RECURRENCE-ID:20240604T160000Z DTSTART;TZID=Europe/Berlin:20240604T210000";
    // So the DTSTART of the first override is in another zone, which is not given.
    assert_eq!(built(&[start, ny], new_york), missing);
    assert_eq!(built(&[start, ny], berlin), missing);
    // That of a range has to be in the zone of the series.
    let range = start.replace("ID:", "ID;RANGE=THISANDFUTURE:");
    assert_eq!(built(&[&range, ny], new_york), mixed);
    assert_eq!(built(&[start], new_york), missing);
    assert_eq!(built(&[start], berlin), None);
    // After a floating or DATE key a TZID never fits, whatever its zone.
    for key in [
        "RECURRENCE-ID:20240604T120000",
        "RECURRENCE-ID;VALUE=DATE:20240604",
    ] {
        assert_eq!(built(&[key, BERLIN_KEY], new_york), mixed);
        assert_eq!(built(&[key, ny], new_york), mixed);
    }
    // Values in UTC alone are a series in UTC in any zone.
    let day = "RECURRENCE-ID:20240309T170000Z DTSTART:20240309T180000Z DURATION:P1D";
    let series = alone(&[day], new_york).unwrap();
    items(&series, &["0309T1700: 0309T1800-0310T1800"]);
}

#[test]
fn a_series_of_nothing_can_be_built() {
    let empty = || alone(&[], "America/New_York").unwrap();
    let series = empty();
    assert_eq!(next(&series, "0601T0000").unwrap(), "KnownEmpty");
    assert_eq!(series.matches(at("0601T0000")), Ok(false));
    let none: [&str; 0] = [];
    assert_eq!(starts(&series, "0601T0000", "0701T0000").unwrap(), none);
    assert_eq!(overlap(&series, "0601T0000", "0701T0000").unwrap(), none);
    assert_eq!(listed(&series).unwrap(), none);
    let set = Set::of(vec![
        (Side::Include, empty()),
        (Side::Include, ny(JUNE, &[])),
    ]);
    let page = set.overlapping(window("0601T0000", "0701T0000"), None, 9);
    assert_eq!(page.unwrap().items.len(), 5);
}

#[test]
fn a_date_length_counts_the_written_dates() {
    // Kwajalein had no August 21, 1993.
    let daily = "DTSTART;VALUE=DATE:19930819 RRULE:FREQ=DAILY;COUNT=1";
    let ask = |end: &str| {
        let o = format!("RECURRENCE-ID;VALUE=DATE:19930821 DTEND;VALUE=DATE:{end}");
        let series = build(daily, &[&o], "Pacific/Kwajalein", PRE_TRANSITION).unwrap();
        show(series.items(LAST + 1).last().unwrap())
    };
    let two = "19930821T1200: 19930821T1200-19930823T1200";
    assert_eq!(ask("19930823"), two);
    // One day: date(s) is August 22, so the end is the midnight of August 23.
    let one = "19930821T1200: 19930821T1200-19930822T1200";
    assert_eq!(ask("19930822"), one);
}

#[test]
fn a_cancelled_master_changes_no_step() {
    assert_eq!(cancelled_june(&[BACKWARDS]).unwrap_err(), Fault::Invalid);
}

#[test]
fn a_length_can_be_attached_to_the_master() {
    let attached = Master {
        attached: Some(Length::new(0, 3_600)),
        ..master(JUNE_WITHOUT_END)
    };
    let zone = zone("America/New_York");
    let bare = "RECURRENCE-ID@20240604T120000";
    let series = Series::build(Some(attached), &overrides(&[bare]), &zone, PRE_TRANSITION);
    // The override without a length takes the attached hour as well.
    june(&series.unwrap(), &[], &[]);
}

// ---------------------------------------------------------------- queries

/// "Series examples".
fn march() -> Series {
    ny(
        "DTSTART@20240308T120000 DTEND@20240308T130000 RRULE:FREQ=DAILY;COUNT=6",
        &[
            "RECURRENCE-ID@20240309T120000 DTSTART@20240312T120000 DTEND@20240312T140000",
            "RECURRENCE-ID@20240310T120000 STATUS:CANCELLED",
            "RECURRENCE-ID;RANGE=THISANDFUTURE@20240311T120000 DTSTART@20240311T130000 DTEND@20240311T133000",
            "RECURRENCE-ID@20240320T120000 DTSTART@20240312T130000",
        ],
    )
}

const MARCH: [&str; 6] = [
    "0308T1700: 0308T1700-0308T1800",
    "0311T1600: 0311T1700-0311T1730",
    "0309T1700: 0312T1600-0312T1800",
    "0312T1600: 0312T1700-0312T1730",
    "0320T1600: 0312T1700-0312T1700",
    "0313T1600: 0313T1700-0313T1730",
];

#[test]
fn series_example_items() {
    items(&march(), &MARCH);
}

#[test]
fn series_example_overlap_uses_the_current_times() {
    let series = march();
    for (from, to, want) in [
        ("0309T0000", "0311T0000", &[][..]),
        ("0312T1700", "0312T1701", &[3, 4, 5]),
        ("0312T1715", "0312T1720", &[3, 4]),
        ("0312T1730", "0312T1800", &[3]),
        ("0312T1600", "0312T1700", &[3]),
    ] {
        let want: Vec<&str> = want.iter().map(|&n: &usize| MARCH[n - 1]).collect();
        assert_eq!(overlap(&series, from, to).unwrap(), want, "{from} {to}");
    }
}

#[test]
fn series_example_pages_continue_after_the_pair() {
    let (series, minute) = (march(), window("0312T1700", "0312T1701"));
    let page = series.overlapping(minute, None, 2).unwrap();
    let shown: Vec<String> = page.items.iter().map(show).collect();
    assert_eq!(shown, MARCH[2..4]);
    assert_eq!(page.more, Some((at("0312T1700"), at("0312T1600"))));
    let page = series.overlapping(minute, page.more, 2).unwrap();
    let shown: Vec<String> = page.items.iter().map(show).collect();
    assert_eq!((&shown[..], page.more), (&[MARCH[4].to_string()][..], None));
}

#[test]
fn series_example_queries_for_starts_see_each_start_once() {
    let series = march();
    let day = ["0312T1600", "0312T1700"];
    assert_eq!(starts(&series, "0312T0000", "0313T0000").unwrap(), day);
    for (t, is) in [
        ("0309T1700", false),
        ("0311T1600", false),
        ("0312T1600", true),
    ] {
        assert_eq!(series.matches(at(t)), Ok(is), "{t}");
    }
    assert_eq!(next(&series, "0308T1700").unwrap(), "0311T1700");
    assert_eq!(next(&series, "0313T1700").unwrap(), "Exhausted");
    // The other example: 16:00Z once, and not where June 4 was.
    let series = two_at_one_start();
    let once = ["0605T1600"];
    assert_eq!(starts(&series, "0605T0000", "0606T0000").unwrap(), once);
    assert_eq!(series.matches(at("0604T1600")), Ok(false));
    assert_eq!(series.matches(at("0605T1600")), Ok(true));
}

#[test]
fn between_and_resume_keep_an_instant_as_cursor() {
    let (series, week) = (march(), window("0308T0000", "0314T0000"));
    let page = series.between(week, None, 3).unwrap();
    let want = ["0308T1700", "0311T1700", "0312T1600"].map(at);
    assert_eq!((&page.items[..], page.more), (&want[..], Some(want[2])));
    let page = series.between(week, page.more, 3).unwrap();
    let want = ["0312T1700", "0313T1700"].map(at);
    assert_eq!((&page.items[..], page.more), (&want[..], None));
    let early = series.between(week, Some(at("0307T0000")), 3);
    assert_eq!(early, Err(vec![Fault::Cursor]));
}

#[test]
fn series_example_unmatched_and_set() {
    assert_eq!(listed(&march()).unwrap(), ["0320T1600"]);
    let set = Set::of(vec![(Side::Include, march())]);
    let page = set.overlapping(window("0312T1715", "0312T1720"), None, 9);
    let want = [("0312T1600", "0312T1800"), ("0312T1700", "0312T1730")];
    assert_eq!(page.unwrap().items, want.map(|(s, e)| (at(s), at(e))));
}

#[test]
fn next_is_known_empty_only_without_anything_to_find() {
    let one = "DTSTART@20240603T120000";
    let cancelled = "RECURRENCE-ID@20240603T120000 STATUS:CANCELLED";
    // The master has a start, so the answer is Exhausted for every cursor.
    let series = ny(one, &[cancelled]);
    for after in ["0601T0000", "0701T0000"] {
        assert_eq!(next(&series, after).unwrap(), "Exhausted");
    }
    // No master, and nothing that stands.
    let series = alone(&[cancelled], "America/New_York").unwrap();
    assert_eq!(next(&series, "0601T0000").unwrap(), "KnownEmpty");
    // A master that is itself known to be empty, without and with an override.
    let empty = "DTSTART@20240603T120000 EXDATE@20240603T120000";
    let series = ny(empty, &[cancelled]);
    assert_eq!(next(&series, "0601T0000").unwrap(), "KnownEmpty");
    let series = ny(empty, &["RECURRENCE-ID@20240603T120000"]);
    assert_eq!(next(&series, "0601T0000").unwrap(), "0603T1600");
    assert_eq!(next(&series, "0603T1600").unwrap(), "Exhausted");
}

#[test]
fn overlap_checks_the_cursor_then_the_window_then_the_limit() {
    let series = march();
    let ask = |from: &str, to: &str, after: Option<(&str, &str)>, items: usize| {
        let after = after.map(|(c, k)| (at(c), at(k)));
        let page = series.overlapping(window(from, to), after, items);
        page.map(|page| page.items.len())
    };
    let late = Some(("0313T0000", "0312T0000"));
    let fails = |fault: Fault| Err(vec![fault]);
    assert_eq!(ask("0314T0000", "0313T0000", late, 0), fails(Fault::Cursor));
    let shape = Fault::RangeOrPageSize;
    assert_eq!(ask("0314T0000", "0313T0000", None, 1), fails(shape));
    assert_eq!(ask("0312T0000", "0313T0000", None, 0), fails(shape));
    let limit = Fault::InputLimit;
    assert_eq!(
        ask("0312T0000", "0312T0000", None, MOST_ITEMS + 1),
        fails(limit)
    );
    assert_eq!(ask("0312T0000", "0313T0000", None, MOST_ITEMS), Ok(3));
    assert_eq!(ask("0312T1700", "0312T1700", None, 1), Ok(0));
    // The pair need not be an item, and its key can be before or after the start.
    for (key, left) in [("0301T0000", 2), ("0312T1600", 1), ("0401T0000", 0)] {
        let after = Some(("0312T1700", key));
        assert_eq!(ask("0312T0000", "0313T0000", after, 9), Ok(left), "{key}");
    }
}

#[test]
fn a_plan_in_a_set_refuses_a_cursor_whose_values_differ() {
    // The last example: the profile states it for a plan and for a set.
    let plan = ny(
        "DTSTART@20240308T120000 DTEND@20240308T130000 RRULE:FREQ=DAILY;COUNT=6",
        &[],
    );
    let set = Set::of(vec![(Side::Include, plan)]);
    let after = Some((at("0312T1700"), at("0312T1600")));
    let page = set.overlapping(window("0312T0000", "0313T0000"), after, 9);
    assert_eq!(page, Err(vec![Fault::Cursor]));
}

#[test]
fn the_search_reaches_a_range_that_shifts_far() {
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240605T120000 DTSTART@20240705T120000 DTEND@20240705T130000";
    let series = ny(JUNE, &[range]);
    let want = ["0607T1600: 0707T1600-0707T1700"];
    assert_eq!(overlap(&series, "0707T0000", "0708T0000").unwrap(), want);
    let day = window("0707T0000", "0708T0000");
    let searched = series.searched(day, None);
    assert_eq!(searched.iter().map(show).collect::<Vec<_>>(), want);
}

#[test]
fn the_search_before_the_window_counts_the_offset_change() {
    // November 2 12:00 to 3 12:00 EST is 25 hours, so N alone starts too late.
    let series = ny("DTSTART@20241102T120000 DURATION:P1D", &[]);
    let quarter = window("1103T1630", "1103T1645");
    let want = ["1102T1600: 1102T1600-1103T1700"];
    assert_eq!(overlap(&series, "1103T1630", "1103T1645").unwrap(), want);
    let searched = series.searched(quarter, None);
    assert_eq!(searched.iter().map(show).collect::<Vec<_>>(), want);
}

#[test]
fn an_end_after_the_years_fails_the_page_that_reports_it() {
    let daily = "DTSTART:99991229T230000Z RRULE:FREQ=DAILY";
    let o = "RECURRENCE-ID:99991230T230000Z DTSTART:99991231T230000Z DURATION:PT2H";
    let series = utc(daily, &[o]);
    let first = overlap(&series, "99991229T0000", "99991230T0000").unwrap();
    assert_eq!(first, ["99991229T2300: 99991229T2300-99991229T2300"]);
    let last = overlap(&series, "99991231T0000", "99991231T2330");
    assert_eq!(last, Err(vec![Fault::OutOfRange]));
    // As the lookahead it needs no end that can be reported.
    let both = window("99991229T0000", "99991231T2330");
    let page = series.overlapping(both, None, 1).unwrap();
    assert_eq!(page.more, Some((at("99991229T2300"), at("99991229T2300"))));
}

// ---------------------------------------------------------------- errors

fn strict_range(rule: &str) -> Series {
    let text = format!("DTSTART@20240308T023000 RRULE:{rule}");
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240309T023000 DTSTART@20240309T140000 DTEND@20240309T143000";
    build(&text, &[range], "America/New_York", gap(Gap::Reject)).unwrap()
}

#[test]
fn a_rejected_label_in_the_interval_of_a_range_fails_the_query() {
    let missing = Err(vec![Fault::MissingTime]);
    let series = strict_range("FREQ=DAILY");
    assert_eq!(overlap(&series, "0310T1700", "0310T2000"), missing);
    let want = ["0320T0630: 0320T1800-0320T1830"];
    assert_eq!(overlap(&series, "0320T1700", "0320T2000").unwrap(), want);
    // The count passes March 10.
    let series = strict_range("FREQ=DAILY;COUNT=20");
    assert_eq!(overlap(&series, "0320T1700", "0320T2000"), missing);
    // A window whose intervals end before the missing label does not fail.
    let want = ["0308T0730: 0308T0730-0308T0730"];
    assert_eq!(overlap(&series, "0308T0000", "0309T0000").unwrap(), want);
}

#[test]
fn a_rejected_label_after_the_lookahead_does_not_fail() {
    // Shifted by 11 hours 30 minutes from March 6 on. The lookahead of the first
    // page is March 6 19:00Z. The first item of the range from there on is March 7
    // 19:00Z, so the range is read up to 19:00Z − 11:30 + 1:00 = 08:30Z that day.
    let daily = "DTSTART@20240305T023000 RRULE:FREQ=DAILY";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240306T023000 DTSTART@20240306T140000 DTEND@20240306T143000";
    let series = build(daily, &[range], "America/New_York", STRICT).unwrap();
    let missing = vec![Fault::MissingTime];
    let days = window("0305T0000", "0320T0000");
    let page = series.overlapping(days, None, 1).unwrap();
    assert_eq!(page.more, Some((at("0305T0730"), at("0305T0730"))));
    // March 5 to 9 are five items. Then the lookahead is beyond the missing label.
    assert_eq!(series.overlapping(days, None, 4).unwrap().items.len(), 4);
    assert_eq!(series.overlapping(days, None, 5).unwrap_err(), missing);
    // `next` stops at its answer, and `matches` at its second.
    assert_eq!(next(&series, "0308T1900").unwrap(), "0309T1900");
    assert_eq!(next(&series, "0309T1900").unwrap_err(), missing);
    assert_eq!(series.matches(at("0309T1900")), Ok(true));
    // 19:00Z on March 10 looks at 06:30Z to 08:30Z there.
    assert_eq!(series.matches(at("0310T1900")).unwrap_err(), missing);
}

#[test]
fn the_own_item_of_a_range_is_not_an_item_of_its_source() {
    // The range has its key on March 9. The answer to `next` is its own item,
    // which belongs to the overrides. The first item of the instances after the
    // key is that of March 11, so the range is read past March 10.
    let series = strict_range("FREQ=DAILY");
    let asked = next(&series, "0308T0730");
    assert_eq!(asked, Err(vec![Fault::MissingTime]));
    assert_eq!(series.matches(at("0309T1900")), Ok(true));
    let item = ["0309T0730: 0309T1900-0309T1930"];
    assert_eq!(overlap(&series, "0309T1900", "0309T1901").unwrap(), item);
}

#[test]
fn a_cursor_of_one_instant_raises_the_bound_to_the_next_second() {
    let series = strict_range("FREQ=DAILY");
    assert_eq!(next(&series, "0310T200000").unwrap(), "0311T1800");
    let early = next(&series, "0310T195959");
    assert_eq!(early, Err(vec![Fault::MissingTime]));
}

#[test]
fn an_interval_ends_before_the_key_of_the_next_range() {
    // The example with 300 seconds: read through 06:50Z it would meet 06:10Z.
    let rule = "DTSTART@20240309T001000 RRULE:FREQ=DAILY;BYHOUR=0,2;BYMINUTE=10,50";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240309T001000 DTSTART@20240309T001500";
    let cancelled = "RECURRENCE-ID;RANGE=THISANDFUTURE:20240310T060000Z STATUS:CANCELLED";
    let strict = gap(Gap::Reject);
    let series = build(rule, &[range, cancelled], "America/New_York", strict).unwrap();
    assert_eq!(next(&series, "0310T0554").unwrap(), "0310T0555");
    let series = build(rule, &[range], "America/New_York", strict).unwrap();
    let missing = Err(vec![Fault::MissingTime]);
    assert_eq!(next(&series, "0310T0554"), missing);
    // The master before the first range.
    let daily = "DTSTART@20240307T023000 RRULE:FREQ=DAILY";
    let cancelled = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240309T023000 STATUS:CANCELLED";
    let ask = |with: &[&str]| {
        let series = build(daily, with, "America/New_York", strict).unwrap();
        overlap(&series, "0308T0000", "0312T0000")
    };
    let first = vec!["0308T0730: 0308T0730-0308T0730".to_string()];
    assert_eq!(ask(&[cancelled]), Ok(first));
    assert_eq!(ask(&[]), Err(vec![Fault::MissingTime]));
}

#[test]
fn a_series_in_a_set_is_searched_past_the_point_where_the_set_stops() {
    let one = utc("DTSTART:20240309T200000Z", &[]);
    let set = Set::of(vec![
        (Side::Include, strict_range("FREQ=DAILY")),
        (Side::Include, one),
    ]);
    let page = set.overlapping(window("0309T1800", "0312T0000"), None, 1);
    assert_eq!(page, Err(vec![Fault::MissingTime]));
}

#[test]
fn matches_at_the_last_supported_second() {
    let o = "RECURRENCE-ID:99991231T235958Z DTSTART:99991231T235959Z";
    let series = utc("DTSTART:99991231T235958Z", &[o]);
    assert_eq!(series.matches(LAST), Ok(true));
    assert_eq!(series.matches(LAST - 1), Ok(false));
}

#[test]
fn unmatched_reports_the_fault_of_the_least_key() {
    let rule = "DTSTART@20240309T013000 RRULE:FREQ=DAILY;BYHOUR=1,2;BYMINUTE=30";
    let with = [
        "RECURRENCE-ID:20241103T060000Z STATUS:CANCELLED",
        "RECURRENCE-ID:20240310T070000Z STATUS:CANCELLED",
    ];
    for cancelled in [false, true] {
        let master = Master {
            cancelled,
            ..master(rule)
        };
        let ask = |with: &[&str]| {
            let zone = zone("America/New_York");
            let series = Series::build(Some(master.clone()), &overrides(with), &zone, STRICT);
            listed(&series.unwrap())
        };
        assert_eq!(ask(&with), Err(Fault::MissingTime));
        assert_eq!(ask(&with[..1]), Err(Fault::RepeatedTime));
    }
}

#[test]
fn a_dst_error_comes_before_an_end_that_cannot_be_reported() {
    // Daily at 02:30 from March 9 with the greatest length. No end after the
    // first second of year 1 can be reported.
    let long = "DTSTART@20240309T023000 DURATION:PT315537897599S RRULE:FREQ=DAILY";
    let series = build(long, &[], "America/New_York", STRICT).unwrap();
    let missing = Err(vec![Fault::MissingTime]);
    assert_eq!(
        overlap(&series, "0310T0000", "0312T0000").err(),
        Some(vec![Fault::OutOfRange])
    );
    // Without March 9 the first item is March 11, after the missing label.
    let gone = "RECURRENCE-ID@20240309T023000 STATUS:CANCELLED";
    let series = build(long, &[gone], "America/New_York", STRICT).unwrap();
    assert_eq!(overlap(&series, "0310T0000", "0312T0000"), missing);
}

#[test]
fn a_set_fails_through_the_first_occurrence_of_each_member() {
    // The example of the overlap contract, with series as members.
    let daily = "DTSTART@20240308T023000 RRULE:FREQ=DAILY";
    let one = |text: &str| build(text, &[], "America/New_York", STRICT).unwrap();
    let set = Set::of(vec![
        (Side::Include, one(daily)),
        (Side::Exclude, one("DTSTART@20240309T023000")),
    ]);
    let page = set.overlapping(window("0308T0000", "0320T0000"), None, 1);
    assert_eq!(page, Err(vec![Fault::MissingTime]));
}

#[test]
fn a_range_is_not_searched_past_the_key_of_the_next() {
    // Every half hour from November 2 23:30, a range at November 3 00:00 that
    // shifts by a day, and a cancelled one at 01:00, 05:00Z. The last instance of
    // the first is 00:30, 04:30Z, with its item on November 4 at 05:30Z. Read
    // through 05:30Z − 24:00 + 1:00 = 06:30Z, it would meet the repeated 01:00,
    // whose span begins at 05:00Z.
    let half_hours = "DTSTART@20241102T233000 RRULE:FREQ=MINUTELY;INTERVAL=30";
    let first = "RECURRENCE-ID;RANGE=THISANDFUTURE@20241103T000000 DTSTART@20241104T000000";
    let second = "RECURRENCE-ID;RANGE=THISANDFUTURE:20241103T050000Z STATUS:CANCELLED";
    let ask = |with: &[&str]| {
        let series = build(half_hours, with, "America/New_York", STRICT).unwrap();
        let page = series.overlapping(window("1104T0500", "1104T0700"), None, 1)?;
        Ok(page.more.map(|(start, key)| (shown(start), shown(key))))
    };
    let more = Some(("1104T0500".to_string(), "1103T0400".to_string()));
    assert_eq!(ask(&[first, second]), Ok(more));
    assert_eq!(ask(&[first]), Err(vec![Fault::RepeatedTime]));
}

#[test]
fn after_a_cursor_of_one_instant_a_range_is_searched_from_the_next_second() {
    // Daily at 02:00, an hour later from March 8 on. The span of the missing
    // label ends at 07:00Z. From 09:00Z the range is read from 09:00Z − 1:00 −
    // 1:00 = 07:00Z on, and after a cursor at 09:00Z from one second later.
    let daily = "DTSTART@20240308T020000 RRULE:FREQ=DAILY";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240308T020000 DTSTART@20240308T030000";
    let series = build(daily, &[range], "America/New_York", STRICT).unwrap();
    let days = window("0310T0900", "0312T0000");
    let missing = Err(vec![Fault::MissingTime]);
    assert_eq!(series.between(days, None, 9), missing);
    let page = series.between(days, Some(at("0310T0900")), 9).unwrap();
    assert_eq!(page.items, [at("0311T0700")]);
    // The same as a member of a set. For a pair the bound is the start itself.
    let pair = (at("0310T0900"), at("0310T0900"));
    assert_eq!(series.overlapping(days, Some(pair), 9).err(), missing.err());
    let set = Set::of(vec![(Side::Include, series)]);
    let page = set.overlapping(days, Some(pair), 9).unwrap();
    assert_eq!(page.items, [(at("0311T0700"), at("0311T0700"))]);
}

// ---------------------------------------------------------------- a member that fails

/// Daily at 02:30 in New York from March 8 with both errors. The label of March 10 is
/// missing, from 06:30Z to 07:30Z.
fn half_past_two(with: &[&str]) -> Series {
    let rule = "DTSTART@20240308T023000 RRULE:FREQ=DAILY";
    build(rule, with, "America/New_York", STRICT).unwrap()
}

/// Weekly at 01:30 on Sundays from October 13, 2024. The label of November 3 is repeated,
/// at 05:30Z and 06:30Z.
fn half_past_one() -> Series {
    let rule = "DTSTART@20241013T013000 RRULE:FREQ=WEEKLY";
    build(rule, &[], "America/New_York", STRICT).unwrap()
}

const BUDGET: PlanFault = PlanFault::BudgetExceeded;

/// A type of the caller, with starts and the instants at which it fails.
fn given(starts: &[i64], fails: &[(i64, PlanFault)]) -> Source {
    Source::Own(Box::new(Given {
        starts: starts.iter().copied().collect(),
        fails: fails.iter().copied().collect(),
    }))
}

const MARCH_10: (&str, &str) = ("0310T0000", "0310T0800");

/// "Among included members an error wins. Among excluded members an answer wins."
#[test]
fn a_series_that_fails_in_a_set() {
    let g = || (half_past_two(&[]), "0310T0700");
    // "Rule 3 holds for the items of its overrides as well": the instance of March 8 is
    // moved to 07:00Z, and the series fails there all the same.
    let moved = "RECURRENCE-ID@20240308T023000 DTSTART@20240310T030000";
    let o = || (half_past_two(&[moved]), "0310T0700");
    let s = || utc("DTSTART:20240310T070000Z", &[]);
    let missing = Err(vec![Fault::MissingTime]);
    for fails in [&g as &dyn Fn() -> (Series, &'static str), &o] {
        let (fails, at_seven) = (|| fails().0, fails().1);
        assert_eq!(fails().matches(at(at_seven)), Err(vec![Fault::MissingTime]));
        let (yes, no) = (Side::Include, Side::Exclude);
        for (members, want) in [
            (vec![(yes, fails()), (yes, s())], &missing),
            (vec![(yes, s()), (yes, fails())], &missing),
            (vec![(yes, s()), (no, fails())], &missing),
            (vec![(yes, s()), (no, fails()), (no, s())], &Ok(vec![])),
            (vec![(yes, s()), (no, s()), (no, fails())], &Ok(vec![])),
            (vec![(yes, fails()), (yes, s()), (no, s())], &missing),
        ] {
            let page = Set::of(members).overlapping(window(MARCH_10.0, MARCH_10.1), None, 9);
            assert_eq!(&page.map(|page| page.items), want);
        }
    }
}

/// "The earliest failing step gives the fault", and in one step `MissingTime` comes
/// before `RepeatedTime`.
#[test]
fn a_set_of_series_reports_one_fault() {
    let (yes, no) = (Side::Include, Side::Exclude);
    let ask = |members, from, to| {
        let page = Set::of(members).overlapping(window(from, to), None, 9);
        page.map(|page| page.items.len())
    };
    let [missing, repeated] = [Fault::MissingTime, Fault::RepeatedTime].map(|f| Err(vec![f]));
    // Weekly on Sundays from February 2, 2025. The label of March 9 is missing.
    let rule = "DTSTART@20250202T023000 RRULE:FREQ=WEEKLY";
    let later = || build(rule, &[], "America/New_York", STRICT).unwrap();
    // 06:00Z is inside the repeated label. The start is tested before February.
    let start = || utc("DTSTART:20241103T060000Z", &[]);
    let (from, to) = ("1101T0000", "20250501T0000");
    let mut members = [(yes, start()), (yes, later()), (no, half_past_one())];
    assert_eq!(ask(members.into(), from, to), repeated);
    members = [(no, half_past_one()), (yes, later()), (yes, start())];
    assert_eq!(ask(members.into(), from, to), repeated);
    // From March 1 the first search of one meets the missing label. The other one begins
    // in March too, and its first label is the repeated one of November 2.
    let yearly = "DTSTART@20250202T013000 RRULE:FREQ=YEARLY;BYMONTH=2,11;BYMONTHDAY=2";
    let yearly = || build(yearly, &[], "America/New_York", STRICT).unwrap();
    let (from, to) = ("20250309T0000", "20251201T0000");
    assert_eq!(ask(vec![(yes, yearly())], from, to), repeated);
    // The later one has its next start on March 16, so it is asked from March 9 on.
    assert_eq!(
        ask(vec![(yes, yearly()), (yes, later())], from, to),
        missing
    );
    assert_eq!(
        ask(vec![(yes, later()), (yes, yearly())], from, to),
        missing
    );
}

/// The table of cases, with each plan as a series without overrides.
#[test]
fn sets_with_a_member_that_fails() {
    let make = |input, zone: &Zone, policy| {
        let (fragment, texts) = match input {
            set_models::Input::Text(fragment, ..) => (fragment, &[][..]),
            set_models::Input::Series(fragment, _, _, texts) => (fragment, texts),
            other => unreachable!("{other:?}"),
        };
        let master = Master {
            fragment: fragment.into(),
            attached: None,
            cancelled: false,
        };
        let read = |text: &&str| Override::read(text).expect(text);
        let overrides: Vec<_> = texts.iter().map(read).collect();
        let series = Series::build(Some(master), &overrides, zone, policy);
        Ok(series.expect(fragment).into())
    };
    let cannot = [
        (set_models::NO_WORK, set_models::BUDGET),
        (set_models::NO_SPEC, set_models::TEMPORAL),
    ];
    set_models::check(&make, &cannot);
}

/// "`matches` at t: A test of the included members", "`next` after t: A search from the
/// instant after t, then a test of the excluded members", and `between` with a lookahead.
#[test]
fn queries_for_starts_on_a_set_of_series() {
    let start = |text: &str| utc(&format!("DTSTART:{text}"), &[]);
    let missing = vec![Fault::MissingTime];
    // March 9 07:30Z is excluded. March 10 07:00Z is a start of the other member only.
    let set = Set::of(vec![
        (Side::Include, start("20240309T080000Z")),
        (Side::Include, start("20240310T070000Z")),
        (Side::Exclude, half_past_two(&[])),
    ]);
    assert_eq!(set.matches(at("0309T0800")), Ok(true));
    assert_eq!(set.matches(at("0310T0700")), Err(missing.clone()));
    // "If none of them has a start at t the answer is false, and no excluded member is
    // asked."
    assert_eq!(set.matches(at("0310T0701")), Ok(false));
    assert_eq!(set.next(at("0308T0000")), Ok(Some(at("0309T0800"))));
    assert_eq!(set.next(at("0309T0800")), Err(missing.clone()));
    assert_eq!(set.next(at("0310T0700")), Ok(None));
    let days = window("0309T0000", "0310T0700");
    let page = set.between(days, None, 1).unwrap();
    assert_eq!((page.items, page.more), (vec![at("0309T0800")], None));
    // The lookahead is one second further.
    assert_eq!(
        set.between(window("0309T0000", "0310T070001"), None, 1)
            .err(),
        Some(missing)
    );
}

/// "A set in a set is one member", "has one budget" aside, and "reports one fault, which
/// the outer set ranks". A type of the caller can give any fault.
#[test]
fn a_series_beside_a_set_and_a_type_of_the_caller() {
    let seven = at("0310T0700");
    let start = || utc("DTSTART:20240310T070000Z", &[]);
    let inner = || {
        let members = vec![
            (Side::Include, start()),
            (Side::Include, half_past_two(&[])),
        ];
        Set::of(members).member()
    };
    // To exclude the set is not to exclude its members.
    let set = Set::of::<Source>(vec![
        (Side::Include, start().into()),
        (Side::Exclude, inner()),
    ]);
    assert_eq!(set.matches(seven), Err(vec![Fault::MissingTime]));
    let set = Set::of(vec![
        (Side::Include, start()),
        (Side::Exclude, half_past_two(&[])),
        (Side::Exclude, start()),
    ]);
    assert_eq!(set.matches(seven), Ok(false));
    // The budget comes before the missing time, in both orders and whatever the instant.
    let budget = || given(&[], &[(at("0311T0000"), BUDGET), (seven, BUDGET)]);
    let days = window("0310T0000", "0312T0000");
    for swapped in [false, true] {
        let mut members: Vec<(Side, Source)> = vec![
            (Side::Include, half_past_two(&[]).into()),
            (Side::Include, budget()),
        ];
        if swapped {
            members.reverse();
        }
        let set = Set::of(members);
        assert_eq!(set.matches(seven), Err(vec![Fault::Master(BUDGET)]));
        let page = set.overlapping(days, None, 9);
        assert_eq!(page.err(), Some(vec![Fault::Master(BUDGET)]));
    }
}

/// "A search that would begin at the end of the window asks nobody and fails on nothing."
/// "A series that is a member of a set [...] after a start in the last second before b it
/// does not ask." The first projection of the missing 02:15 is the start of 01:15.
#[test]
fn a_series_in_a_set_is_not_asked_after_the_last_second() {
    let rule = "DTSTART@20240308T001500 RRULE:FREQ=HOURLY";
    let hourly = || build(rule, &[], "America/New_York", STRICT).unwrap();
    let last = window("0310T0600", "0310T061501");
    let missing = Some(vec![Fault::MissingTime]);
    assert_eq!(hourly().overlapping(last, None, 9).err(), missing);
    let set = Set::of(vec![(Side::Include, hourly())]);
    let page = set.overlapping(last, None, 9).unwrap();
    assert_eq!(page.items, [(at("0310T0615"), at("0310T0615"))]);
    let more = window("0310T0600", "0310T061502");
    assert_eq!(set.overlapping(more, None, 9).err(), missing);
}

/// "If the end of an occurrence cannot be reported, a set that is a member still finds its
/// start", and so does a series: "the outer set can exclude the start or have it as its
/// lookahead".
#[test]
fn a_series_with_an_end_that_cannot_be_reported() {
    let long = || utc("DTSTART:99991231T220000Z DURATION:PT3H", &[]);
    let start = |text: &str| utc(&format!("DTSTART:{text}"), &[]);
    let day = window("99991231T0000", "99991231T2300");
    let beyond = Some(vec![Fault::OutOfRange]);
    let set = Set::of(vec![(Side::Include, long())]);
    assert_eq!(set.overlapping(day, None, 9).err(), beyond);
    let set = Set::of(vec![
        (Side::Include, long()),
        (Side::Exclude, start("99991231T220000Z")),
    ]);
    assert_eq!(set.overlapping(day, None, 9).unwrap().items, []);
    let set = Set::of(vec![
        (Side::Include, long()),
        (Side::Include, start("99991231T010000Z")),
    ]);
    let page = set.overlapping(day, None, 1).unwrap();
    assert_eq!(page.items.len(), 1);
    assert_eq!(set.overlapping(day, None, 2).err(), beyond);
}

/// "If that end cannot be reported, the page fails" is a rule of the overlap query. A query
/// for starts reports no end, so it answers.
#[test]
fn queries_for_starts_report_no_end() {
    // 02:30 in Berlin is 01:30Z in December. The occurrence of December 30 ends two days
    // later, in the year 10000, and that of December 29 on December 31.
    let daily = "DTSTART;TZID=Europe/Berlin:99991226T023000 DURATION:P2D RRULE:FREQ=DAILY";
    let long = || build(daily, &[], "Europe/Berlin", PRE_TRANSITION).unwrap();
    let quarters = || {
        let text = "DTSTART:99991226T000000Z RRULE:FREQ=HOURLY;INTERVAL=6";
        utc(text, &[])
    };
    let set = || Set::of(vec![(Side::Include, long()), (Side::Include, quarters())]);
    let days = window("99991228T0000", "99991231T0000");
    let day = |day: u32| ["0000", "0130", "0600", "1200", "1800"].map(|t| (day, t));
    let start = |(day, time)| at(&format!("999912{day}T{time}"));
    let want: Vec<i64> = (28..=30).flat_map(day).map(start).collect();
    let page = |items: &[i64], more| Page {
        items: items.to_vec(),
        more,
    };
    assert_eq!(set().between(days, None, 99), Ok(page(&want, None)));
    // The start is the last of a page, the lookahead, or after a cursor.
    assert_eq!(want[11], at("99991230T0130"));
    let ask = |after: Option<i64>, items| set().between(days, after, items);
    assert_eq!(ask(None, 12), Ok(page(&want[..12], Some(want[11]))));
    assert_eq!(ask(None, 11), Ok(page(&want[..11], Some(want[10]))));
    assert_eq!(ask(Some(want[10]), 9), Ok(page(&want[11..], None)));
    // A set in a set, and a set of the series alone.
    let outer = Set::of(vec![(Side::Include, set().member())]);
    assert_eq!(outer.between(days, None, 99), Ok(page(&want, None)));
    let alone = Set::of(vec![(Side::Include, long())]);
    let own = [want[1], want[6], want[11]];
    assert_eq!(alone.between(days, None, 99), Ok(page(&own, None)));
    // The end of an override is no different: December 30 moves to 04:00Z for two days.
    let moved = "RECURRENCE-ID:99991230T013000Z DTSTART:99991230T040000Z DURATION:P2D";
    let series = build(daily, &[moved], "Europe/Berlin", PRE_TRANSITION).unwrap();
    let alone = Set::of(vec![(Side::Include, series)]);
    let own = [want[1], want[6], at("99991230T0400")];
    assert_eq!(alone.between(days, None, 99), Ok(page(&own, None)));
    // The overlap query does report the end.
    let beyond = Err(vec![Fault::OutOfRange]);
    assert_eq!(set().overlapping(days, None, 99), beyond);
}

/// "If more than one interval fails, the fault that is reported is unspecified", and in a
/// set "that is the same in every order of the members". So a set reports one of the
/// faults that are the first for some choice of the series.
#[test]
fn a_series_that_may_choose_its_fault_in_a_set() {
    // Every day at 01:30 and 02:30 from March 1. From October 1 on each instance is moved
    // 238 days back, that of November 3 to March 10. After March 10 06:30Z the master
    // meets the missing 02:30, over at 07:30Z. The range is read from 06:31Z + 238 days -
    // 1:00 = November 3 05:31Z on, and meets the repeated 01:30, over at 06:30Z.
    let rule = "DTSTART@20240301T013000 RRULE:FREQ=DAILY;BYHOUR=1,2;BYMINUTE=30";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20241001T013000 DTSTART@20240206T013000";
    let choice = || build(rule, &[range], "America/New_York", STRICT).unwrap();
    let days = window("0310T0631", "0312T0000");
    let [missing, repeated] = [Fault::MissingTime, Fault::RepeatedTime];
    let both = vec![missing, repeated];
    let alone = choice().overlapping(days, None, 9).err();
    assert_eq!(alone.as_ref(), Some(&both));
    let of = |fault| given(&[], &[(at("0311T0000"), fault)]);
    for (other, want) in [
        (PlanFault::BudgetExceeded, vec![Fault::Master(BUDGET)]),
        (PlanFault::MissingTime, vec![missing]),
        (PlanFault::RepeatedTime, both.clone()),
        (PlanFault::OutOfRange, both.clone()),
    ] {
        let set = Set::of(vec![
            (Side::Include, choice().into()),
            (Side::Include, of(other)),
        ]);
        let other_way = Set::of(vec![
            (Side::Include, of(other)),
            (Side::Include, choice().into()),
        ]);
        for set in [set, other_way] {
            assert_eq!(set.overlapping(days, None, 9).err(), Some(want.clone()));
        }
    }
}

// ---------------------------------------------------------------- properties

/// The same cases in every run, unless `PROPTEST_RNG_SEED` is set.
fn config() -> ProptestConfig {
    let mut config = ProptestConfig::default();
    if std::env::var_os("PROPTEST_CASES").is_none() {
        config.cases = 300;
    }
    if std::env::var_os("PROPTEST_RNG_SEED").is_none() {
        config.rng_seed = RngSeed::Fixed(0x94_2026_1224);
    }
    config
}

/// A series around a change of offset, and a window near it.
#[derive(Clone, Debug)]
struct Generated {
    zone: &'static str,
    policy: Policy,
    master: String,
    overrides: Vec<String>,
    window: (i64, i64),
}

impl Generated {
    fn series(&self) -> Result<Series, Fault> {
        let with: Vec<&str> = self.overrides.iter().map(String::as_str).collect();
        build(&self.master, &with, self.zone, self.policy)
    }

    fn window(&self) -> Window {
        Window::whole(self.window.0, self.window.1)
    }
}

fn length() -> impl Strategy<Value = String> {
    let hours = (0..60i64).prop_map(|h| format!(" DURATION:PT{}M", 30 * h + 30));
    let days = (1..4i64).prop_map(|d| format!(" DURATION:P{d}DT1H"));
    prop_oneof![2 => Just(String::new()), 3 => hours, 2 => days]
}

fn generated() -> impl Strategy<Value = Generated> {
    let places = prop::sample::select(vec![
        ("America/New_York", "0310T0700"),
        ("America/New_York", "1103T0600"),
        ("Australia/Lord_Howe", "0406T1500"),
        ("Pacific/Apia", "20111230T1000"),
    ]);
    let gaps = prop::sample::select(vec![Gap::Skip, Gap::Forward, Gap::Backward, Gap::Boundary]);
    let folds = prop::sample::select(vec![Fold::Earlier, Fold::Later, Fold::Both, Fold::Skip]);
    // Half hours from the master's start: the key and the new start.
    let override_ = (0..20i64, 0..48i64, -200..200i64, length(), 0..8u32);
    (
        places,
        gaps,
        folds,
        (0..48i64, length(), 1..4u32),
        prop::collection::vec(override_, 0..6),
        (-300..500i64, 1..100i64),
    )
        .prop_map(
            |((zone, change), gap, fold, (time, length, freq), with, at_window)| {
                let day = at(change).div_euclid(DAY) * DAY - 4 * DAY;
                let half = 1_800;
                let label = |t: i64| {
                    let time = chrono::DateTime::from_timestamp(t, 0).unwrap();
                    format!(";TZID={zone}:{}", time.format("%Y%m%dT%H%M%S"))
                };
                let start = day + time * half;
                let step = [24, 12, 36][freq as usize - 1];
                let rule = match freq {
                    1 => "FREQ=DAILY;COUNT=12".to_string(),
                    _ => format!("FREQ=HOURLY;INTERVAL={step};COUNT=20"),
                };
                let master = format!("DTSTART{}{length} RRULE:{rule}", label(start));
                let one = |(nth, off, moved, length, kind): (i64, i64, i64, String, u32)| {
                    // Most keys are labels of the rule.
                    let off = if off < 40 { 0 } else { off };
                    let key = start + nth * step * 3_600 + off * half;
                    let range = if kind % 2 == 1 {
                        ";RANGE=THISANDFUTURE"
                    } else {
                        ""
                    };
                    let status = if kind >= 6 { " STATUS:CANCELLED" } else { "" };
                    let new = match kind {
                        2 => String::new(),
                        _ => format!(" DTSTART{}", label(key + moved * half)),
                    };
                    format!("RECURRENCE-ID{range}{}{new}{length}{status}", label(key))
                };
                let from = day + at_window.0 * half;
                Generated {
                    zone,
                    policy: Policy { gap, fold },
                    master,
                    overrides: with.into_iter().map(one).collect(),
                    window: (from, from + at_window.1 * half),
                }
            },
        )
}

/// The same for DATE series, whose shifts and lengths are days: Havana, where a
/// midnight is missing or repeated, and Apia, which skipped a whole date.
#[test]
fn the_search_finds_every_all_day_item() {
    let days = |date: &str| at(&format!("{date}T0000"));
    let label = |t: i64| {
        let time = chrono::DateTime::from_timestamp(t, 0).unwrap();
        format!(";VALUE=DATE:{}", time.format("%Y%m%d"))
    };
    let mut found = 0;
    for (zone, first) in [
        ("America/Havana", days("0307")),
        ("America/Havana", days("1031")),
        ("Pacific/Apia", days("20111227")),
    ] {
        for gap in [Gap::Forward, Gap::Backward, Gap::Boundary, Gap::Skip] {
            for fold in [Fold::Earlier, Fold::Later, Fold::Both, Fold::Skip] {
                for (key, shift, length) in [(1, 1, 1), (2, -1, 2), (3, 0, 3), (1, 5, 1)] {
                    let daily = format!("DTSTART{} RRULE:FREQ=DAILY;COUNT=9", label(first));
                    let key = first + key * DAY;
                    let start = label(key + shift * DAY);
                    let range = format!(
                        "RECURRENCE-ID;RANGE=THISANDFUTURE{} DTSTART{start} DURATION:P{length}D",
                        label(key)
                    );
                    let policy = Policy { gap, fold };
                    let series = build(&daily, &[&range], zone, policy).unwrap();
                    for hours in 0..60 {
                        let from = first + hours * 5 * 3_600;
                        let window = Window::whole(from, from + 3_600);
                        let whole = series.overlapping(window, None, 100).unwrap().items;
                        assert_eq!(series.searched(window, None), whole);
                        found += whole.len();
                    }
                }
            }
        }
    }
    assert!(found > 1_000, "{found}");
}

proptest! {
    #![proptest_config(config())]

    /// "The search before the window" loses no item: it finds what a filter
    /// over all items finds, also after a cursor.
    #[test]
    fn the_search_finds_what_the_definition_finds(case in generated()) {
        let series = case.series().unwrap();
        let window = case.window();
        let whole = series.overlapping(window, None, 1000).unwrap().items;
        prop_assert_eq!(&series.searched(window, None), &whole);
        for (at, item) in whole.iter().enumerate() {
            let after = Some((item.start, item.key));
            prop_assert_eq!(&series.searched(window, after)[..], &whole[at + 1..]);
        }
        let by_hand = series.items(window.to.ceil());
        let by_hand = by_hand.into_iter().filter(|i| window.meets(i.start, i.end));
        prop_assert_eq!(by_hand.collect::<Vec<_>>(), whole);
    }

    /// Pages joined together equal one larger page, for items and for starts,
    /// and `next` walks the same starts.
    #[test]
    fn pages_and_walks_join(case in generated(), size in 1..4usize) {
        let series = case.series().unwrap();
        let window = case.window();
        let whole = series.overlapping(window, None, 1000).unwrap().items;
        let (mut joined, mut after) = (Vec::new(), None);
        loop {
            let page = series.overlapping(window, after, size).unwrap();
            joined.extend(page.items);
            after = page.more;
            if after.is_none() {
                break;
            }
        }
        prop_assert_eq!(joined, whole);

        let starts = series.between(window, None, 1000).unwrap().items;
        let (mut joined, mut after) = (Vec::new(), None);
        loop {
            let page = series.between(window, after, size).unwrap();
            joined.extend(page.items);
            after = page.more;
            if after.is_none() {
                break;
            }
        }
        prop_assert_eq!(&joined, &starts);
        let mut last = case.window.0 - 1;
        for &start in &starts {
            prop_assert_eq!(series.next(last).unwrap(), Next::At(start));
            prop_assert!(series.matches(start).unwrap());
            last = start;
        }
    }

    /// Every item has its own key, and the keys are the instances and the
    /// overrides that are not cancelled.
    #[test]
    fn each_key_is_used_once(case in generated()) {
        let series = case.series().unwrap();
        let items = series.items(at("20250101T0000"));
        let mut keys: Vec<i64> = items.iter().map(|item| item.key).collect();
        keys.sort_unstable();
        let all = keys.len();
        keys.dedup();
        prop_assert_eq!(keys.len(), all);
        let plan = build(&case.master, &[], case.zone, case.policy).unwrap();
        let instances = plan.occurrences(at("20250101T0000"));
        let unmatched = series.unmatched().unwrap();
        let known = |key: &i64| instances.contains_key(key) || unmatched.contains(key);
        prop_assert!(keys.iter().all(known));
    }
}

/// "A series without overrides fails exactly when its plan does", and otherwise
/// returns the same. The plan is asked through a set of one.
#[test]
fn a_series_without_overrides_is_its_plan() {
    let text = "DTSTART@20240308T023000 DURATION:P1D RRULE:FREQ=DAILY";
    let own = || build(text, &[], "America/New_York", STRICT).unwrap();
    let (series, set) = (own(), Set::of(vec![(Side::Include, own())]));
    let mut failed = 0;
    for hours in 0..120 {
        let from = at("0308T0000") + hours * 3_600;
        let window = Window::whole(from, from + 7_200);
        let page = series.overlapping(window, None, 1);
        let pairs = page.map(|page| page.items.iter().map(|i| (i.start, i.end)).collect());
        let plan = set.overlapping(window, None, 1).map(|page| page.items);
        failed += usize::from(plan.is_err());
        assert_eq!(pairs, plan, "{}", shown(from));
    }
    assert!((1..120).contains(&failed), "{failed}");
}

// ---------------------------------------------------------------- faults of values

#[test]
fn a_tzid_on_a_utc_or_date_value_is_invalid() {
    let invalid = Some(Fault::Invalid);
    let key = "RECURRENCE-ID@20240604T120000";
    for value in [
        ";TZID=America/New_York:20240604T160000Z",
        ";TZID=America/New_York;VALUE=DATE:20240604",
        ";VALUE=DATE;TZID=America/New_York:20240604",
    ] {
        assert_eq!(refused(&[&format!("RECURRENCE-ID{value}")]), invalid);
        assert_eq!(refused(&[&format!("{key} DTSTART{value}")]), invalid);
        assert_eq!(refused(&[&format!("{key} DTEND{value}")]), invalid);
    }
    // A DTSTAMP without a final Z is refused for that first.
    let stamped = |value: &str| refused(&[&format!("{key} DTSTAMP;TZID=America/New_York{value}")]);
    assert_eq!(stamped(":20240604T160000Z"), invalid);
    assert_eq!(stamped(";VALUE=DATE:20240604"), Some(Fault::ExpectedUtc));
}

#[test]
fn a_date_of_another_value_type_is_unsupported() {
    let key = "RECURRENCE-ID@20240604T120000";
    let kind = Some(Fault::ValueType);
    for value in [
        ";VALUE=PERIOD:20240604T160000Z/PT1H",
        ";VALUE=TEXT:20240604T160000Z",
        ";TZID=America/New_York;VALUE=TIME:120000",
    ] {
        assert_eq!(refused(&[&format!("RECURRENCE-ID{value}")]), kind);
        assert_eq!(refused(&[&format!("{key} DTSTART{value}")]), kind);
        assert_eq!(refused(&[&format!("{key} DTEND{value}")]), kind);
    }
    let written = format!("{key} DTSTART;VALUE=DATE-TIME:20240604T190000Z");
    assert_eq!(refused(&[&written]), None);
}

#[test]
fn range_belongs_to_the_key_alone() {
    let key = "RECURRENCE-ID@20240604T120000";
    let range = ";RANGE=THISANDFUTURE:20240604T190000Z";
    for name in ["DTSTART", "DTEND"] {
        let o = format!("{key} {name}{range}");
        assert_eq!(refused(&[&o]), Some(Fault::Parameter), "{o}");
    }
}

/// "Second 60 yields Unsupported even if another field is out of range."
#[test]
fn second_60_is_unsupported() {
    let key = "RECURRENCE-ID@20240604T120000";
    let leap = Some(Fault::LeapSecond);
    assert_eq!(refused(&["RECURRENCE-ID@20240604T120060"]), leap);
    assert_eq!(refused(&[&format!("{key} DTSTART@20240604T250060")]), leap);
    assert_eq!(refused(&[&format!("{key} DTEND:20240604T170060Z")]), leap);
    // The form comes first, and "no such date" after second 60.
    // Two of a TZID, VALUE=DATE and a final Z come before it.
    let clash = "@20240604T160060Z";
    let invalid = Some(Fault::Invalid);
    assert_eq!(refused(&[&format!("RECURRENCE-ID{clash}")]), invalid);
    assert_eq!(refused(&[&format!("{key} DTSTART{clash}")]), invalid);
    assert_eq!(refused(&[&format!("{key} DTEND{clash}")]), invalid);
    let short = format!("{key} DTSTART@20240604T0060");
    assert_eq!(refused(&[&short]), Some(Fault::Invalid));
    let no_date = "20240631T120060";
    assert_eq!(refused(&[&format!("RECURRENCE-ID@{no_date}")]), leap);
    assert_eq!(refused(&[&format!("{key} DTSTART:{no_date}Z")]), leap);
    assert_eq!(refused(&[&format!("{key} DTEND@{no_date}")]), leap);
    let other = format!("{key} DTSTART@20240604T120061");
    assert_eq!(refused(&[&other]), Some(Fault::Invalid));
}

#[test]
fn sequence_is_an_integer_of_the_rfc() {
    let ask = |value: &str| refused(&[&format!("{JUNE_4} SEQUENCE:{value}")]);
    assert_eq!(ask("0"), None);
    assert_eq!(ask("2147483647"), None);
    for value in ["-1", "2147483648", "99999999999999999999"] {
        assert_eq!(ask(value), Some(Fault::Invalid), "{value}");
    }
}

/// A DTSTAMP is read as the DTSTART of a fragment in UTC: its parameters, the final
/// Z, the form, second 60, and then whether there is such a date.
#[test]
fn dtstamp_is_a_date_time_in_utc() {
    let ask = |rest: &str| refused(&[&format!("{JUNE_4} DTSTAMP{rest}")]);
    assert_eq!(ask(":20240601T120000Z"), None);
    assert_eq!(ask(":20240601T120000"), Some(Fault::ExpectedUtc));
    assert_eq!(ask("@20240601T120000"), Some(Fault::ExpectedUtc));
    assert_eq!(ask(";VALUE=DATE:20240601"), Some(Fault::ExpectedUtc));
    assert_eq!(ask(":20240601T235960Z"), Some(Fault::LeapSecond));
    assert_eq!(ask(":20240631T120000Z"), Some(Fault::Invalid));
    assert_eq!(ask(":x"), Some(Fault::ExpectedUtc));
    assert_eq!(ask(":xZ"), Some(Fault::Invalid));
    assert_eq!(ask(":20240601t120000z"), None);
    assert_eq!(ask(":20240601T235960"), Some(Fault::ExpectedUtc));
    assert_eq!(ask(":20240601T0060Z"), Some(Fault::Invalid));
    assert_eq!(ask(":20240631T250060Z"), Some(Fault::LeapSecond));
    assert_eq!(ask(";X-A=1:20240601T120000"), Some(Fault::Parameter));
    assert_eq!(ask(";VALUE=TEXT:x"), Some(Fault::ValueType));
}

/// "The key is in the zone and DTEND may be in UTC." 16:00Z is the key and 18:30Z
/// is 14:30 EDT.
#[test]
fn an_end_in_utc_can_follow_a_zoned_key() {
    let o = "RECURRENCE-ID@20240604T120000 DTEND:20240604T183000Z";
    let mut want = june_but(&[4]);
    want.insert(1, "0604T1600: 0604T1600-0604T1830".into());
    assert_eq!(all_until(&ny(JUNE, &[o]), "20250101T0000"), want);
}

// ---------------------------------------------------------------- masters

/// The profile accepts both, and the model of a series reads neither. An answer
/// here must not look like a refusal of the profile.
#[test]
fn a_master_with_utc_dates_or_periods_is_not_modelled() {
    let zoned = "DTSTART@20240603T120000 RRULE:FREQ=DAILY;COUNT=5";
    let ask = |text: &str| build(text, &[], "America/New_York", PRE_TRANSITION).err();
    let unread = Some(Fault::NotModelled);
    for line in [
        "RDATE:20240604T220000Z",
        "EXDATE:20240604T160000Z",
        "RDATE@20240604T180000 RDATE:20240604T220000Z",
        "RDATE;VALUE=PERIOD:20240604T220000Z/PT1H",
        "RDATE;value=Period:20240604T220000Z/PT1H",
        "RDATE;tzid=America/New_York:20240604T180000 RDATE:20240604T220000Z",
        "RDATE;TZID=America/New_York;VALUE=PERIOD:20240604T180000/20240604T193000",
    ] {
        assert_eq!(ask(&format!("{zoned} {line}")), unread, "{line}");
        assert_eq!(ask(&format!("{line} {zoned}")), unread, "{line}");
    }
    let mixed = Some(Fault::MixedTimeBases);
    assert_eq!(ask(&format!("{zoned} DTEND:20240603T170000Z")), None);
    assert_eq!(ask(&format!("{zoned} DTEND:20240603T130000")), mixed);
    assert_eq!(ask(&format!("{zoned} RDATE:20240604T180000")), mixed);
    let utc = "DTSTART:20240603T160000Z RDATE:20240604T220000Z EXDATE:20240603T160000Z";
    assert_eq!(build(utc, &[], "UTC", PRE_TRANSITION).err(), None);
}

/// At UTC until 23:30Z on the last day, and at -02:00 from then on. So the readings
/// from 21:30 to 23:30 occur twice, two hours apart. The second 23:00 would be 01:00Z
/// of year 10000. The second 21:45 is 23:45Z.
fn edge() -> Zone {
    Zone::table("Test/Edge", 0, &[(at("99991231T2330"), -7_200)])
}

fn at_the_edge(text: &str, with: &[&str], fold: Fold) -> Result<Series, Fault> {
    let zoned = |text: &str| text.replace('+', ";TZID=Test/Edge:");
    let with: Vec<String> = with.iter().map(|text| zoned(text)).collect();
    let with: Vec<&str> = with.iter().map(String::as_str).collect();
    let policy = self::fold(fold);
    Series::build(
        Some(master(&zoned(text))),
        &overrides(&with),
        &edge(),
        policy,
    )
}

/// "A label of the master is `OutOfRange`, as for a label outside the years: where the
/// master is compiled, for DTSTART, RDATE and EXDATE, and in a query that reads it, for
/// the rule." By the rule for a plan "a query for the earlier instant returns
/// OutOfRange under Both", and an interval that ends at or before it hides the pair.
#[test]
fn a_query_that_reads_a_pair_across_the_last_year_is_out_of_range() {
    let daily = "DTSTART+99991230T230000 RRULE:FREQ=DAILY;COUNT=2";
    let series = at_the_edge(daily, &[], Fold::Both).unwrap();
    let out = || vec![Fault::OutOfRange];
    let first = "99991230T2300";
    // The two queries of the example, and the last window that hides the pair.
    let through = |to: &str| starts(&series, "99991230T0000", to);
    assert_eq!(through("99991231T235959"), Err(out()));
    assert_eq!(through("99991231T2100").unwrap(), [first]);
    assert_eq!(through("99991231T2300").unwrap(), [first]);
    assert_eq!(through("99991231T230001"), Err(out()));
    let overlapping = overlap(&series, "99991230T0000", "99991231T2300");
    let item = format!("{first}: {first}-{first}");
    assert_eq!(overlapping.unwrap(), [item]);
    assert_eq!(
        overlap(&series, "99991230T0000", "99991231T235959"),
        Err(out())
    );
    // The pair is no lookahead that a page can stop at.
    let days = window("99991230T0000", "99991231T235959");
    assert_eq!(series.between(days, None, 1), Err(out()));
    assert_eq!(next(&series, "99991230T225959").unwrap(), first);
    assert_eq!(next(&series, first), Err(out()));
    assert_eq!(series.matches(at(first)), Ok(true));
    assert_eq!(series.matches(at("99991231T2259")), Ok(false));
    // The span of the pair reaches past the last second.
    for t in ["99991231T2300", "99991231T2345"] {
        assert_eq!(series.matches(at(t)), Err(out()), "{t}");
    }
    // These policies select the first instant or none, and COUNT=1 has no such label.
    for (fold, count) in [(Fold::Earlier, 2), (Fold::Skip, 1)] {
        let series = at_the_edge(daily, &[], fold).unwrap();
        let all = starts(&series, "99991230T0000", "99991231T235959");
        assert_eq!(all.unwrap().len(), count, "{fold:?}");
    }
    let one = at_the_edge("DTSTART+99991230T230000", &[], Fold::Both).unwrap();
    assert_eq!(next(&one, first).unwrap(), "Exhausted");
    // Both instants of 21:45 are in the years.
    let both = "DTSTART+99991230T214500 RRULE:FREQ=DAILY";
    let both = at_the_edge(both, &[], Fold::Both).unwrap();
    let want = ["99991230T2145", "99991231T2145", "99991231T2345"];
    assert_eq!(
        starts(&both, "99991230T0000", "99991231T235959").unwrap(),
        want
    );
}

/// "The engine checks every instant selected by the policy against years 1 through 9999,
/// before filtering by query bounds." Under Later that is the second instant of 23:00,
/// 01:00Z of year 10000. The span of the label still begins at 23:00Z.
#[test]
fn a_query_that_reads_a_label_whose_later_instant_is_too_late_is_out_of_range() {
    let daily = "DTSTART+99991230T230000 RRULE:FREQ=DAILY;COUNT=2";
    let series = at_the_edge(daily, &[], Fold::Later).unwrap();
    let out = || vec![Fault::OutOfRange];
    let first = "99991230T2300";
    let through = |to: &str| starts(&series, "99991230T0000", to);
    assert_eq!(through("99991231T2300").unwrap(), [first]);
    assert_eq!(through("99991231T230001"), Err(out()));
    assert_eq!(through("99991231T235959"), Err(out()));
    assert_eq!(series.matches(at(first)), Ok(true));
    for t in ["99991231T2300", "99991231T2345"] {
        assert_eq!(series.matches(at(t)), Err(out()), "{t}");
    }
    assert_eq!(next(&series, first), Err(out()));
    // Written dates, of the master and of an override.
    let ask = |text: &str, with: &[&str]| at_the_edge(text, with, Fold::Later).err();
    let pair = "99991231T230000";
    let start = "DTSTART+99991230T230000";
    assert_eq!(
        ask(&format!("DTSTART+{pair}"), &[]),
        Some(Fault::OutOfRange)
    );
    assert_eq!(
        ask(&format!("{start} RDATE+{pair}"), &[]),
        Some(Fault::OutOfRange)
    );
    let moved = format!("RECURRENCE-ID+99991230T230000 DTSTART+{pair}");
    assert_eq!(ask(start, &[&moved]), Some(Fault::OutOfRange));
    // The second instant of 21:45 is 23:45Z.
    let quarter = "DTSTART+99991230T214500 RRULE:FREQ=DAILY";
    let quarter = at_the_edge(quarter, &[], Fold::Later).unwrap();
    let want = ["99991230T2145", "99991231T2345"];
    assert_eq!(
        starts(&quarter, "99991230T0000", "99991231T235959").unwrap(),
        want
    );
}

/// The same sentence for a gap. The clock goes from -02:00 to UTC at 23:30Z on the last
/// day, so the readings from 21:30 to 23:30 are missing. Forward, 22:30 is 00:30Z of
/// year 10000, and backward it is 22:30Z.
#[test]
fn a_query_that_reads_a_missing_label_moved_past_the_years_is_out_of_range() {
    let zone = Zone::table("Test/Edge", -7_200, &[(at("99991231T2330"), 0)]);
    let ask = |policy: Gap, to: &str| {
        let text = "DTSTART;TZID=Test/Edge:99991230T223000 RRULE:FREQ=DAILY";
        let series = Series::build(Some(master(text)), &[], &zone, gap(policy)).unwrap();
        starts(&series, "99991230T0000", to)
    };
    let (first, second) = ("99991231T0030", "99991231T2230");
    let last = "99991231T235959";
    assert_eq!(ask(Gap::Forward, "99991231T2230").unwrap(), [first]);
    assert_eq!(
        ask(Gap::Forward, "99991231T223001"),
        Err(vec![Fault::OutOfRange])
    );
    assert_eq!(ask(Gap::Forward, last), Err(vec![Fault::OutOfRange]));
    assert_eq!(ask(Gap::Backward, last).unwrap(), [first, second]);
    assert_eq!(ask(Gap::Skip, last).unwrap(), [first]);
    // The other end of the years. The clock goes from UTC to +02:00 at 00:30Z on the
    // first day. Backward, 01:15 is 23:15Z of year 0 and 02:15 is 00:15Z. Forward they
    // are 01:15Z and 02:15Z, and 03:15 is 01:15Z as well.
    let zone = Zone::table("Test/Edge", 0, &[(at("00010101T0030"), 7_200)]);
    let build = |policy: Gap| {
        let text = "DTSTART;TZID=Test/Edge:00010101T001500 RRULE:FREQ=HOURLY";
        Series::build(Some(master(text)), &[], &zone, gap(policy)).unwrap()
    };
    let series = build(Gap::Backward);
    for t in ["00010101T0015", "00010101T0100", "00010101T0115"] {
        assert_eq!(series.matches(at(t)), Err(vec![Fault::OutOfRange]), "{t}");
    }
    assert_eq!(series.matches(at("00010101T0116")), Ok(false));
    assert_eq!(series.matches(at("00010101T0215")), Ok(true));
    let want = ["00010101T0015", "00010101T0115", "00010101T0215"];
    let all = starts(&build(Gap::Forward), "00010101T0000", "00010101T0300");
    assert_eq!(all.unwrap(), want);
}

/// "A label of a rule with a UTC UNTIL is rejected only if its first projection is not
/// after UNTIL, and its span then ends at UNTIL." The two projections of December 31
/// 23:00 are 23:00Z and 01:00Z of year 10000.
#[test]
fn until_reaches_a_label_at_the_end_of_the_years_by_its_first_projection() {
    let build = |until: &str, fold: Fold| {
        let text = format!("DTSTART+99991230T230000 RRULE:FREQ=DAILY;UNTIL=99991231T{until}Z");
        at_the_edge(&text, &[], fold).unwrap()
    };
    let out = || vec![Fault::OutOfRange];
    let (first, last) = ("99991230T2300", "99991231T235959");
    for fold in [Fold::Later, Fold::Both] {
        let series = build("233000", fold);
        assert_eq!(next(&series, first), Err(out()), "{fold:?}");
        assert_eq!(starts(&series, "99991230T0000", last), Err(out()));
        for t in ["99991231T2300", "99991231T2330"] {
            assert_eq!(series.matches(at(t)), Err(out()), "{fold:?} {t}");
        }
        assert_eq!(series.matches(at("99991231T233001")), Ok(false));
        assert_eq!(next(&series, "99991231T2330").unwrap(), "Exhausted");
        assert_eq!(next(&build("230000", fold), first), Err(out()));
        let before = build("225959", fold);
        assert_eq!(next(&before, first).unwrap(), "Exhausted");
        assert_eq!(starts(&before, "99991230T0000", last).unwrap(), [first]);
    }
    let earlier = build("233000", Fold::Earlier);
    assert_eq!(next(&earlier, first).unwrap(), "99991231T2300");
}

/// "A counted rule fails every query whose cutoff is after the first projection of a
/// rejected label that its count reaches." "Each nominal candidate surviving resolution
/// consumes one count", and "a skipped time consumes zero".
#[test]
fn a_count_that_reaches_a_label_outside_the_years_fails_every_later_query() {
    let out = || vec![Fault::OutOfRange];
    // Backward, 01:15 is 23:15Z of year 0, and its last projection is 01:15Z.
    let zone = Zone::table("Test/Edge", 0, &[(at("00010101T0030"), 7_200)]);
    let build = |bound: &str| {
        let text = format!("DTSTART;TZID=Test/Edge:00010101T001500 RRULE:FREQ=HOURLY{bound}");
        Series::build(Some(master(&text)), &[], &zone, gap(Gap::Backward)).unwrap()
    };
    for t in ["00010101T0116", "00010101T0215", "00020101T0000"] {
        for count in [2, 5] {
            let series = build(&format!(";COUNT={count}"));
            assert_eq!(series.matches(at(t)), Err(out()), "{count} {t}");
        }
        assert_eq!(build(";COUNT=1").matches(at(t)), Ok(false), "{t}");
    }
    assert_eq!(build("").matches(at("00010101T0215")), Ok(true));
    assert_eq!(build(";COUNT=1").matches(at("00010101T0015")), Ok(true));
    // Forward, December 31 22:30 is 00:30Z of year 10000. The count ends there.
    let zone = Zone::table("Test/Edge", -7_200, &[(at("99991231T2330"), 0)]);
    let ask = |count: u32| {
        let text = format!("DTSTART;TZID=Test/Edge:99991230T223000 RRULE:FREQ=DAILY;COUNT={count}");
        let series = Series::build(Some(master(&text)), &[], &zone, gap(Gap::Forward)).unwrap();
        next(&series, "99991231T0030")
    };
    assert_eq!(ask(1).unwrap(), "Exhausted");
    assert_eq!(ask(2), Err(out()));
    // Under fold Later and gap Skip, December 30 01:30 is missing and uses no count.
    let changes = [(at("99991230T0100"), 3_600), (at("99991231T2330"), -3_600)];
    let zone = Zone::table("Test/Edge", 0, &changes);
    let policy = Policy {
        gap: Gap::Skip,
        fold: Fold::Later,
    };
    let ask = |count: u32| {
        // The readings from 22:30 to 00:30 occur twice. The second 23:30 is 00:30Z.
        let rule = "RRULE:FREQ=DAILY;BYHOUR=1,23;BYMINUTE=30";
        let text = format!("DTSTART;TZID=Test/Edge:99991229T233000 {rule};COUNT={count}");
        let series = Series::build(Some(master(&text)), &[], &zone, policy).unwrap();
        next(&series, "99991231T0030")
    };
    // December 29 23:30, December 30 23:30, December 31 01:30 and 23:30.
    assert_eq!(ask(3).unwrap(), "Exhausted");
    assert_eq!(ask(4), Err(out()));
}

#[test]
fn a_written_pair_of_the_master_across_the_last_year_is_out_of_range() {
    let ask = |text: &str| at_the_edge(text, &[], Fold::Both).err();
    let out = Some(Fault::OutOfRange);
    assert_eq!(ask("DTSTART+99991231T230000"), out);
    assert_eq!(ask("DTSTART+99991230T230000 RDATE+99991231T230000"), out);
    assert_eq!(ask("DTSTART+99991230T230000 EXDATE+99991231T230000"), out);
    assert_eq!(ask("DTSTART+99991230T230000 RDATE+99991231T214500"), None);
}

/// "In the dates of an override R takes the first instant alone, so there is no fault."
/// An interval of the master that does not hold the label does not read it.
#[test]
fn a_date_of_an_override_across_the_last_year_is_its_first_instant() {
    let moved = "RECURRENCE-ID+99991230T230000 DTSTART+99991231T230000";
    let single = at_the_edge("DTSTART+99991230T230000", &[moved], Fold::Both).unwrap();
    let last = "99991231T2300";
    let item = format!("99991230T2300: {last}-{last}");
    let all = |series: &Series| overlap(series, "99991230T0000", "99991231T235959");
    assert_eq!(all(&single).unwrap(), [item]);
    let end = "RECURRENCE-ID+99991230T230000 DTEND+99991231T230000";
    let long = at_the_edge("DTSTART+99991230T230000", &[end], Fold::Both).unwrap();
    let item = format!("99991230T2300: 99991230T2300-{last}");
    assert_eq!(all(&long).unwrap(), [item]);
    let out = || vec![Fault::OutOfRange];
    let daily = "DTSTART+99991229T230000 RRULE:FREQ=DAILY";
    let series = at_the_edge(daily, &[moved], Fold::Both).unwrap();
    assert_eq!(all(&series), Err(out()));
    assert_eq!(series.matches(at(last)), Err(out()));
    // `matches` on the master fails at this key.
    let key = "RECURRENCE-ID+99991231T230000";
    let series = at_the_edge(daily, &[key], Fold::Both).unwrap();
    assert_eq!(listed(&series), Err(Fault::OutOfRange));
    // The label is after the key of a cancelled range.
    let gone = "RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Test/Edge:99991230T230000 STATUS:CANCELLED";
    let series = at_the_edge(daily, &[gone], Fold::Both).unwrap();
    assert!(all(&series).unwrap().is_empty());
    let kept = gone.replace("STATUS:CANCELLED", "DTSTART+99991230T220000");
    let series = at_the_edge(daily, &[&kept], Fold::Both).unwrap();
    assert_eq!(all(&series), Err(out()));
}

/// "If some have a TZID and the others are in UTC, the series is in the zone of the first
/// TZID". "Any other mixture is `Unsupported`".
#[test]
fn without_a_master_the_dates_of_an_override_give_its_zone() {
    let ask = |rest: &str| {
        let o = format!("RECURRENCE-ID:20240604T160000Z {rest}");
        alone(&[&o], "America/New_York").err()
    };
    let missing = Some(Fault::MissingZone);
    let start = "DTSTART:20240604T190000Z";
    assert_eq!(ask(&format!("{start} DTEND@20240604T163000")), None);
    let unknown = "DTEND;TZID=Nowhere/Town:20240604T163000";
    assert_eq!(ask(&format!("{start} {unknown}")), missing);
    // Alone, that DTEND is the first value with a TZID.
    assert_eq!(ask(unknown), missing);
    let zoned = "DTSTART;TZID=Nowhere/Town:20240604T150000 DTEND:20240604T203000Z";
    assert_eq!(ask(zoned), missing);
    let mixed = Some(Fault::MixedTimeBases);
    assert_eq!(ask(&format!("{start} DTEND:20240604T163000")), mixed);
}

/// Daily at 02:30 from March 8, whose own instance is cancelled. The instances are
/// March 9 07:30Z and March 11 06:30Z, and March 10 02:30 is missing. Its reading
/// projects to 06:30Z before the gap and to 07:30Z after it. After the pair (c, k)
/// with c = March 10 07:30Z, the master is searched from c if k < c, because an
/// instance at c would have a later key than k. The missing label then fails the
/// query. If k = c, no instance at c is left and the search begins at c + 1.
#[test]
fn a_pair_cursor_raises_the_bound_past_its_start_only_if_the_key_has_passed() {
    let text = "DTSTART@20240308T023000 RRULE:FREQ=DAILY";
    let cancelled = "RECURRENCE-ID:20240308T073000Z STATUS:CANCELLED";
    let policy = gap(Gap::Reject);
    let series = build(text, &[cancelled], "America/New_York", policy).unwrap();
    let after = |key: &str| {
        let cursor = Some((at("0310T0730"), at(key)));
        let page = series.overlapping(window("0310T0000", "0312T0000"), cursor, 10)?;
        Ok(page.items.iter().map(show).collect::<Vec<_>>())
    };
    assert_eq!(after("0309T0730"), Err(vec![Fault::MissingTime]));
    let next = "0311T0630: 0311T0630-0311T0630".to_string();
    assert_eq!(after("0310T0730"), Ok(vec![next]));
}

// ---------------------------------------------------------------- the cutoff

/// Hourly at :15 in New York from 00:15 on March 10, under gap Error. The starts are
/// 05:15Z, 06:15Z (01:15 EST), 07:15Z (03:15 EDT), 08:15Z and so on. The label 02:15
/// is missing: its projections are 06:15Z and 07:15Z.
const QUARTERS: &str = "DTSTART@20240310T001500 RRULE:FREQ=HOURLY";

fn quarters(text: &str) -> Series {
    build(text, &[], "America/New_York", gap(Gap::Reject)).unwrap()
}

/// "The interval before the first range" ends before s, and T is the lookahead.
#[test]
fn a_rejected_label_at_the_cutoff_does_not_fail() {
    let missing = || Err(vec![Fault::MissingTime]);
    let series = quarters(QUARTERS);
    // The search ends before 06:15Z.
    assert_eq!(next(&series, "0310T0515"), Ok("0310T0615".into()));
    assert_eq!(next(&series, "0310T061459"), Ok("0310T0615".into()));
    // It ends before 07:15Z, past the first projection.
    assert_eq!(
        next(&series, "0310T0615"),
        missing().map(|()| String::new())
    );
    let page = |items: usize| -> Asked<_> {
        let page = series.between(window("0310T0500", "0310T0900"), None, items)?;
        Ok((
            page.items.into_iter().map(shown).collect::<Vec<_>>(),
            page.more.map(shown),
        ))
    };
    let first = "0310T0515".to_string();
    assert_eq!(page(1), Ok((vec![first.clone()], Some(first))));
    assert_eq!(page(2).unwrap_err(), vec![Fault::MissingTime]);
    // The overlap query likewise, with ten minutes for each.
    let long = quarters("DTSTART@20240310T001500 DURATION:PT10M RRULE:FREQ=HOURLY");
    let page = |items| long.overlapping(window("0310T0500", "0310T0900"), None, items);
    let shown: Vec<String> = page(1).unwrap().items.iter().map(show).collect();
    assert_eq!(shown, ["0310T0515: 0310T0515-0310T0525"]);
    assert_eq!(page(2).unwrap_err(), vec![Fault::MissingTime]);
}

/// "If t is the start of an item, T is t: a rejected label of that item's source whose
/// first projection is t does not fail `matches` at t." At another t the window is t to
/// t + 1 second.
#[test]
fn a_rejected_label_that_begins_at_a_start_does_not_fail_matches() {
    let series = quarters(QUARTERS);
    let missing = Err(vec![Fault::MissingTime]);
    assert_eq!(series.matches(at("0310T0615")), Ok(true));
    assert_eq!(series.matches(at("0310T061501")), missing);
    // Without 01:15 no instance starts at 06:15Z.
    let alone = quarters("DTSTART@20240309T021500 RRULE:FREQ=DAILY");
    assert_eq!(alone.matches(at("0310T0615")), missing);
    // `unmatched` asks `matches` on the master at each key.
    let with = |text: &str| {
        let key = "RECURRENCE-ID:20240310T061500Z STATUS:CANCELLED";
        let series = build(text, &[key], "America/New_York", gap(Gap::Reject));
        listed(&series.unwrap())
    };
    assert_eq!(with(QUARTERS), Ok(vec![]));
    let daily = "DTSTART@20240309T021500 RRULE:FREQ=DAILY";
    assert_eq!(with(daily), Err(Fault::MissingTime));
}

/// "Up to but not including s - D(g) + W." Daily at 00:30, 00:31, 02:30 and 02:31, all
/// one hour later from March 9 on. W is one hour, so s - D(g) + W is s. On March 10
/// the instances 05:30Z and 05:31Z move to 06:30Z and 06:31Z. The label 02:30 is
/// missing, with 06:30Z as its first projection.
#[test]
fn a_rejected_label_at_the_end_of_a_range_search_does_not_fail() {
    let text = "DTSTART@20240309T003000 RRULE:FREQ=DAILY;BYHOUR=0,2;BYMINUTE=30,31";
    let range = "RECURRENCE-ID;RANGE=THISANDFUTURE@20240309T003000 DTSTART@20240309T013000";
    let series = build(text, &[range], "America/New_York", gap(Gap::Reject)).unwrap();
    assert_eq!(next(&series, "0310T062959"), Ok("0310T0630".into()));
    assert_eq!(series.matches(at("0310T0630")), Ok(true));
    // The search for 06:31Z passes 06:30Z.
    let missing = vec![Fault::MissingTime];
    assert_eq!(next(&series, "0310T0630").unwrap_err(), missing);
    assert_eq!(series.matches(at("0310T0631")).unwrap_err(), missing);
}

/// "A rejected label of that item's source whose first projection is t does not fail
/// `matches` at t." Daily at 02:15 from March 9. The override of that day starts at
/// 01:15 EST on March 10, 06:15Z, where the span of the missing 02:15 begins. It is
/// not an item of the master, whose interval then holds 06:15Z.
#[test]
fn an_override_at_t_does_not_end_the_search_of_the_master() {
    let daily = "DTSTART@20240309T021500 RRULE:FREQ=DAILY";
    let moved = |time: &str| {
        let o = format!("RECURRENCE-ID@20240309T021500 DTSTART@20240310T{time}");
        build(daily, &[&o], "America/New_York", gap(Gap::Reject)).unwrap()
    };
    let missing = Err(vec![Fault::MissingTime]);
    assert_eq!(moved("011500").matches(at("0310T0615")), missing);
    assert_eq!(moved("011459").matches(at("0310T061459")), Ok(true));
}

/// "An interval that is cut at s is not empty, also when it begins at s: it fails for a
/// rejected label whose first projection is before s and whose last projection is at or
/// after its beginning, and for a counted rule it begins at DTSTART."
#[test]
fn a_label_that_begins_before_a_start_fails_a_search_cut_there() {
    let missing = Err(vec![Fault::MissingTime]);
    // 03:15 EDT is a start at 07:15Z, the last instant of the span of 02:15.
    let series = quarters(QUARTERS);
    assert_eq!(series.matches(at("0310T0715")), missing);
    let after = next(&series, "0310T071459");
    assert_eq!(after.unwrap_err(), vec![Fault::MissingTime]);
    assert_eq!(series.matches(at("0310T0815")), Ok(true));
    let key = "RECURRENCE-ID:20240310T071500Z STATUS:CANCELLED";
    let keyed = build(QUARTERS, &[key], "America/New_York", gap(Gap::Reject));
    assert_eq!(listed(&keyed.unwrap()), Err(Fault::MissingTime));
    // Half past the hour as well. 01:30 EST is at 06:30Z, inside the span of 02:15,
    // and 03:30 EDT at 07:30Z, the last instant of the span of 02:30.
    let halves = quarters("DTSTART@20240310T001500 RRULE:FREQ=HOURLY;BYMINUTE=15,30");
    assert_eq!(halves.matches(at("0310T0630")), missing);
    assert_eq!(halves.matches(at("0310T0730")), missing);
    assert_eq!(halves.matches(at("0310T0815")), Ok(true));
}

/// "A counted rule fails every query whose cutoff is after the first projection of a
/// rejected label that its count reaches."
#[test]
fn a_count_that_reaches_a_rejected_label_fails_every_later_start() {
    let missing = Err(vec![Fault::MissingTime]);
    let counted = quarters(&format!("{QUARTERS};COUNT=20"));
    assert_eq!(counted.matches(at("0310T0515")), Ok(true));
    assert_eq!(counted.matches(at("0310T0615")), Ok(true));
    assert_eq!(counted.matches(at("0310T0715")), missing);
    assert_eq!(counted.matches(at("0310T0815")), missing);
    let after = next(&counted, "0310T081459");
    assert_eq!(after.unwrap_err(), vec![Fault::MissingTime]);
    // Two labels are 00:15 and 01:15, so the count does not reach 02:15.
    let two = quarters(&format!("{QUARTERS};COUNT=2"));
    assert_eq!(two.matches(at("0310T0615")), Ok(true));
    assert_eq!(two.matches(at("0310T0815")), Ok(false));
}
