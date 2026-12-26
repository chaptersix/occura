#![cfg(feature = "recurrence")]
//! A plan with overrides. Every expected value is one that "Overrides" in
//! docs/rfc5545.md or "A series and its overrides" in docs/engine.md states, or
//! is derived by hand from its rules and the offsets below. The properties
//! compare the queries with the definition of the items, computed from the
//! starts of the plan. design/series_evaluator.rs runs a larger table.
use occura::recurrence::*;
use std::ops::Range;

const HOUR: i64 = 3600;
const NEW_YORK: &str = "America/New_York";
const REJECT: Policy = Policy {
    gap: Gap::Error,
    overlap: Overlap::Error,
    ..PRE_TRANSITION
};
const SKIP: Policy = Policy {
    gap: Gap::Skip,
    overlap: Overlap::Skip,
    ..PRE_TRANSITION
};

/// An instant of 2024 such as "0604T1600", or a whole one.
fn at(text: &str) -> Instant {
    let whole = match text.len() {
        9 => format!("2024{text}00Z"),
        _ => text.into(),
    };
    whole.parse().expect(text)
}
fn plus(t: Instant, seconds: i64) -> Instant {
    Instant::from_unix(t.unix_seconds() + seconds).unwrap()
}
fn window(from: &str, to: &str) -> Range<Instant> {
    at(from)..at(to)
}
fn limits(items: usize) -> Limits {
    Limits {
        items,
        work: 1_000_000,
    }
}
/// -05:00, and -04:00 from March 10 07:00Z to November 3 06:00Z.
fn new_york() -> Zone {
    let change = |t, hours| Transition {
        at: at(t),
        offset: hours * 3600,
    };
    let changes = [change("0310T0700", -4), change("1103T0600", -5)];
    Zone::new(NEW_YORK, "hand", -5 * 3600, &changes).unwrap()
}
fn plan_by(text: &str, policy: Policy) -> Plan {
    let schedule = Schedule::parse(text).expect(text);
    match schedule.basis() {
        Basis::Utc => schedule.compile(),
        _ => schedule.compile_in(new_york(), policy),
    }
    .expect(text)
}
fn build(builder: SeriesBuilder, overrides: &[&str]) -> Result<Series, Error> {
    let add = |builder: SeriesBuilder, text: &&str| {
        // `{NY}` keeps the lines short.
        builder.with_override(&text.replace("{NY}", ";TZID=America/New_York"))
    };
    overrides.iter().fold(builder, add).build()
}
fn series_by(text: &str, policy: Policy, overrides: &[&str]) -> Series {
    build(Series::builder(plan_by(text, policy)), overrides).expect(text)
}

/// June 3 to 7 at 12:00 for an hour in New York: 16:00Z to 17:00Z.
const JUNE: &str = "DTSTART;TZID=America/New_York:20240603T120000\n\
                    DTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=5";
fn june(overrides: &[&str]) -> Series {
    series_by(JUNE, PRE_TRANSITION, overrides)
}

type Item = (Instant, Instant, Instant);
/// Key, start and end of each item and the cursor.
fn read(page: &Spans) -> (Vec<Item>, Option<(Instant, Instant)>) {
    let items = page.items().iter().map(|o| (o.key(), o.start(), o.end()));
    (items.collect(), page.more())
}
#[track_caller]
fn has(series: &Series, from: &str, to: &str, items: &[(&str, &str, &str)]) {
    let page = series.overlapping(window(from, to), limits(100)).unwrap();
    let items = items.iter().map(|&(k, s, e)| (at(k), at(s), at(e)));
    assert_eq!(read(&page), (items.collect(), None));
}
/// All items of the June series from June 1 to July 1.
#[track_caller]
fn june_has(overrides: &[&str], items: &[(&str, &str, &str)]) {
    has(&june(overrides), "0601T0000", "0701T0000", items);
}
const JUNE_3: (&str, &str, &str) = ("0603T1600", "0603T1600", "0603T1700");
const JUNE_4: (&str, &str, &str) = ("0604T1600", "0604T1600", "0604T1700");
const JUNE_5: (&str, &str, &str) = ("0605T1600", "0605T1600", "0605T1700");
const JUNE_6: (&str, &str, &str) = ("0606T1600", "0606T1600", "0606T1700");
const JUNE_7: (&str, &str, &str) = ("0607T1600", "0607T1600", "0607T1700");
/// June 4 with the given lines after its key.
fn fourth(lines: &str) -> String {
    format!("RECURRENCE-ID{{NY}}:20240604T120000\n{lines}")
}

// ---- items ----

#[test]
fn an_override_replaces_its_instance() {
    // June 4 -> 15:00-16:30.
    let moved =
        fourth("DTSTART{NY}:20240604T150000\nDTEND{NY}:20240604T163000\nSUMMARY:x;y\nX-A;B=c:d");
    let item = ("0604T1600", "0604T1900", "0604T2030");
    june_has(&[&moved], &[JUNE_3, item, JUNE_5, JUNE_6, JUNE_7]);
    let series = june(&[&moved]);
    has(&series, "0604T1600", "0604T1700", &[]);
    has(&series, "0604T2000", "0604T2001", &[item]);
    // The same override with folded lines, CRLF and other letter case.
    let folded = "recurrence-id;tzid=\"America/New_York\":20240604\r\n T120000\r\n\
                  dtstart;TZID=America/New_York;value=date-time:20240604T150000\r\nDuration:pt90m\r\n";
    june_has(&[folded], &[JUNE_3, item, JUNE_5, JUNE_6, JUNE_7]);
}

/// The window of the new time has the item, whatever its original time.
#[test]
fn the_new_time_decides() {
    let series = june(&[&fourth("DTSTART{NY}:20240620T120000\nDURATION:PT1H")]);
    let item = ("0604T1600", "0620T1600", "0620T1700");
    has(&series, "0620T0000", "0621T0000", &[item]);
    has(&series, "0604T0000", "0605T0000", &[]);
    assert_eq!(series.matches(at("0604T1600"), 100), Ok(false));
    assert_eq!(series.matches(at("0620T1600"), 100), Ok(true));
    // Moved to a time before the master begins.
    let series = june(&[&fourth("DTSTART{NY}:20240501T120000\nDURATION:PT1H")]);
    let item = ("0604T1600", "0501T1600", "0501T1700");
    has(&series, "0501T0000", "0502T0000", &[item]);
    assert_eq!(
        series.next(at("0101T0000"), 100),
        Ok(Next::At(at("0501T1600")))
    );
}

#[test]
fn a_cancelled_override_removes_its_instance() {
    let cancelled = fourth("STATUS:cancelled\nDTSTART;TZID=Europe/Berlin:20240604T210000");
    june_has(&[&cancelled], &[JUNE_3, JUNE_5, JUNE_6, JUNE_7]);
    let tentative = fourth("STATUS:TENTATIVE");
    june_has(&[&tentative], &[JUNE_3, JUNE_4, JUNE_5, JUNE_6, JUNE_7]);
}

#[test]
fn a_cancelled_master_has_no_items() {
    let moved = fourth("DTSTART{NY}:20240604T150000\nDTEND{NY}:20240604T163000");
    let builder = Series::builder(plan_by(JUNE, PRE_TRANSITION)).cancelled();
    let series = build(builder, &[&moved]).unwrap();
    let june = window("0601T0000", "0701T0000");
    let none = Limits { items: 9, work: 0 };
    let page = series.overlapping(june.clone(), none).unwrap();
    assert_eq!(read(&page), (vec![], None));
    let last = (at("0604T1900"), at("0604T1600"));
    let page = series.resume_overlapping(june.clone(), last, none).unwrap();
    assert_eq!(read(&page), (vec![], None));
    let empty = Page {
        items: vec![],
        more: None,
    };
    assert_eq!(series.between(june.clone(), none), Ok(empty));
    assert_eq!(series.next(at("0601T0000"), 0), Ok(Next::KnownEmpty));
    assert_eq!(
        series.next_at_or_after(at("0601T0000"), 0),
        Ok(Next::KnownEmpty)
    );
    assert_eq!(series.matches(at("0604T1900"), 0), Ok(false));
    // The arguments are still checked.
    let zero = Limits { items: 0, work: 0 };
    let range = Err(Error::Invalid(Reason::RangeOrPageSize));
    assert_eq!(series.between(june.clone(), zero), range);
    let refused = Err(Error::Invalid(Reason::Cursor));
    let end = (june.end, june.end);
    assert_eq!(series.resume_overlapping(june, end, none), refused);
    // The keys are compared with the plan all the same.
    assert_eq!(series.unmatched(100), Ok(vec![]));
    let stray = "RECURRENCE-ID:20240610T160000Z";
    let builder = Series::builder(plan_by(JUNE, PRE_TRANSITION)).cancelled();
    let series = build(builder, &[stray, &moved]).unwrap();
    assert_eq!(series.unmatched(100), Ok(vec![at("0610T1600")]));
}

/// The table "The length of an override", for June 4.
#[test]
fn the_length_of_an_override() {
    for (lines, start, end) in [
        // DTSTART alone has length zero.
        ("DTSTART{NY}:20240604T150000", "0604T1900", "0604T1900"),
        ("", "0604T1600", "0604T1700"),
        ("DURATION:PT2H", "0604T1600", "0604T1800"),
        ("DTEND{NY}:20240604T140000", "0604T1600", "0604T1800"),
        ("DTEND:20240604T180000Z", "0604T1600", "0604T1800"),
        (
            "DTSTART:20240604T190000Z\nDTEND:20240604T203000Z",
            "0604T1900",
            "0604T2030",
        ),
    ] {
        let item = ("0604T1600", start, end);
        june_has(&[&fourth(lines)], &[JUNE_3, item, JUNE_5, JUNE_6, JUNE_7]);
    }
    // A day is nominal and 24 hours are not: March 9 13:00 EST to 13:00 EDT.
    let noon = "DTSTART{NY}:20240308T120000\nRRULE:FREQ=DAILY;COUNT=3".replace("{NY}", TZID);
    for (length, end) in [("P1D", "0310T1700"), ("PT24H", "0310T1800")] {
        let moved = format!(
            "RECURRENCE-ID{{NY}}:20240309T120000\nDTSTART{{NY}}:20240309T130000\nDURATION:{length}"
        );
        let series = series_by(&noon, PRE_TRANSITION, &[&moved]);
        let item = ("0309T1700", "0309T1800", end);
        has(&series, "0309T0000", "0310T0000", &[item]);
    }
}
const TZID: &str = ";TZID=America/New_York";

#[test]
fn a_date_lasts_days() {
    // Two days from Monday June 3, 10 and 17. Midnight is 04:00Z.
    let weekly = "DTSTART;VALUE=DATE:20240603\nDTEND;VALUE=DATE:20240605\nRRULE:FREQ=WEEKLY";
    for (lines, start, end) in [
        ("DTSTART;VALUE=DATE:20240612", "0612T0400", "0613T0400"),
        ("", "0610T0400", "0612T0400"),
        ("DTEND;VALUE=DATE:20240613", "0610T0400", "0613T0400"),
        (
            "DTSTART;VALUE=DATE:20240608\nDURATION:P1W",
            "0608T0400",
            "0615T0400",
        ),
    ] {
        let text = format!("RECURRENCE-ID;VALUE=DATE:20240610\n{lines}");
        let series = series_by(weekly, PRE_TRANSITION, &[&text]);
        let first = ("0603T0400", "0603T0400", "0605T0400");
        let item = ("0610T0400", start, end);
        has(&series, "0603T0400", "0616T0000", &[first, item]);
    }
    // March 10 lasts 23 hours.
    let daily = "DTSTART;VALUE=DATE:20240309\nRRULE:FREQ=DAILY";
    let text = "RECURRENCE-ID;VALUE=DATE:20240309\nDTSTART;VALUE=DATE:20240310";
    let series = series_by(daily, PRE_TRANSITION, &[text]);
    let moved = ("0309T0500", "0310T0500", "0311T0400");
    let tenth = ("0310T0500", "0310T0500", "0311T0400");
    has(&series, "0309T0500", "0311T0400", &[moved, tenth]);
}

/// An override in a gap or an overlap has one instant, or an error under an
/// Error policy.
#[test]
fn a_written_date_is_one_instant() {
    let text = "DTSTART{NY}:20240308T120000\nRRULE:FREQ=DAILY".replace("{NY}", TZID);
    let gap = "RECURRENCE-ID{NY}:20240310T120000\nDTSTART{NY}:20240310T023000";
    let fold = "RECURRENCE-ID{NY}:20241103T120000\nDTSTART{NY}:20241103T013000";
    for policy in [SKIP, LITERAL_CLOCK, PRE_TRANSITION] {
        // Read with the offset before the change: 07:30Z and 05:30Z.
        let series = series_by(&text, policy, &[gap, fold]);
        let first = ("0310T1600", "0310T0730", "0310T0730");
        let second = ("1103T1700", "1103T0530", "1103T0530");
        has(&series, "0310T0000", "0311T0000", &[first]);
        has(&series, "1103T0000", "1104T0000", &[second]);
    }
    let builder = || Series::builder(plan_by(&text, REJECT));
    let error = |text| build(builder(), &[text]).map(|_| ());
    assert_eq!(error(gap), Err(Error::MissingTime));
    assert_eq!(error(fold), Err(Error::RepeatedTime));
}

#[test]
fn a_key_in_utc_names_the_same_instance() {
    let moved = "RECURRENCE-ID:20240604T160000Z\nDTSTART{NY}:20240604T150000\nDURATION:PT1H";
    let item = ("0604T1600", "0604T1900", "0604T2000");
    june_has(&[moved], &[JUNE_3, item, JUNE_5, JUNE_6, JUNE_7]);
}

/// The override stands at its own time, also where an EXDATE removed the
/// instance.
#[test]
fn a_key_that_is_no_instance() {
    let tenth = "RECURRENCE-ID{NY}:20240610T120000\nDTSTART{NY}:20240610T150000\nDURATION:PT1H";
    let all = [JUNE_3, JUNE_4, JUNE_5, JUNE_6, JUNE_7];
    let item = ("0610T1600", "0610T1900", "0610T2000");
    june_has(&[tenth], &[&all[..], &[item]].concat());
    // At its key it has the length of the master.
    let item = ("0610T1600", "0610T1600", "0610T1700");
    let bare = "RECURRENCE-ID{NY}:20240610T120000";
    june_has(&[bare], &[&all[..], &[item]].concat());

    let excluded = format!("{JUNE}\nEXDATE{TZID}:20240604T120000,20240605T120000");
    let moved = fourth("DTSTART{NY}:20240604T150000\nDTEND{NY}:20240604T163000");
    let cancelled = "RECURRENCE-ID{NY}:20240604T120000\nSTATUS:CANCELLED";
    let series = series_by(&excluded, PRE_TRANSITION, &[&moved]);
    let item = ("0604T1600", "0604T1900", "0604T2030");
    has(
        &series,
        "0601T0000",
        "0701T0000",
        &[JUNE_3, item, JUNE_6, JUNE_7],
    );
    assert_eq!(series.unmatched(100), Ok(vec![at("0604T1600")]));

    // The example of "Keys that name no instance".
    let text = format!("{JUNE}\nEXDATE{TZID}:20240605T120000");
    let fifth = "RECURRENCE-ID:20240605T160000Z\nDTSTART:20240601T160000Z";
    let series = series_by(&text, PRE_TRANSITION, &[tenth, cancelled, fifth]);
    let keys = vec![at("0605T1600"), at("0610T1600")];
    assert_eq!(series.unmatched(100), Ok(keys));
    assert_eq!(series.unmatched(2), Err(Error::BudgetExceeded));
}

#[test]
fn overrides_without_a_master() {
    let moved = "RECURRENCE-ID{NY}:20240604T120000\nDTSTART{NY}:20240604T150000\nDURATION:PT90M";
    let item = ("0604T1600", "0604T1900", "0604T2030");
    let alone = || Series::without_master(Some(new_york()), PRE_TRANSITION);
    let series = build(alone(), &[moved]).unwrap();
    has(&series, "0101T0000", "1231T0000", &[item]);
    assert_eq!(series.snapshot(), Some("hand"));
    assert_eq!(series.unmatched(1), Ok(vec![at("0604T1600")]));
    assert_eq!(series.unmatched(0), Err(Error::BudgetExceeded));
    assert_eq!(series.next(item_start(item), 9), Ok(Next::Exhausted));
    // The key gives the start, and there is no master to give a length.
    let series = build(alone(), &["RECURRENCE-ID{NY}:20240604T120000"]).unwrap();
    let bare = ("0604T1600", "0604T1600", "0604T1600");
    has(&series, "0101T0000", "1231T0000", &[bare]);

    // Values in UTC only need no zone, and a day in UTC is 24 hours.
    let day = "RECURRENCE-ID:20240309T170000Z\nDURATION:P1D";
    for zone in [None, Some(new_york())] {
        let series = build(Series::without_master(zone, PRE_TRANSITION), &[day]).unwrap();
        let item = ("0309T1700", "0309T1700", "0310T1700");
        has(&series, "0101T0000", "1231T0000", &[item]);
        assert_eq!(series.snapshot(), None);
    }
    // A second override in New York gives the first a day of 23 hours.
    let series = build(alone(), &[day, moved]).unwrap();
    let short = ("0309T1700", "0309T1700", "0310T1600");
    has(&series, "0101T0000", "1231T0000", &[short, item]);

    let none = Series::without_master(None, PRE_TRANSITION);
    let missing = |text| build(none.clone(), &[text]).map(|_| ());
    assert_eq!(missing(moved), Err(Error::MissingZone));
    assert_eq!(
        missing("RECURRENCE-ID:20240604T120000"),
        Err(Error::MissingZone)
    );
    assert_eq!(
        missing("RECURRENCE-ID;VALUE=DATE:20240604"),
        Err(Error::MissingZone)
    );
    // A floating value needs a zone and not one of a certain name. After one in
    // UTC the basis is at fault, with a zone or without.
    let floating = "RECURRENCE-ID:20240604T120000";
    let series = build(alone(), &[floating]).unwrap();
    has(&series, "0101T0000", "1231T0000", &[bare]);
    for builder in [alone(), none] {
        let mixed = build(builder, &[day, floating]).map(|_| ());
        assert_eq!(mixed, Err(Error::Unsupported(Reason::MixedTimeBases)));
    }
}

/// "Periods in a series". June 4 has a second instance, 22:00Z to June 5 00:00Z.
#[test]
fn an_override_and_the_periods_of_its_plan() {
    let text = format!("{JUNE}\nRDATE{TZID};VALUE=PERIOD:20240604T180000/PT2H");
    let period = ("0604T2200", "0604T2200", "0605T0000");
    let between = |overrides: &[&str], items: &[(&str, &str, &str)]| {
        let series = series_by(&text, PRE_TRANSITION, overrides);
        has(&series, "0604T0000", "0605T0000", items);
    };
    between(&[], &[JUNE_4, period]);
    // Without a word about time it keeps the two hours.
    let key = "RECURRENCE-ID{NY}:20240604T180000";
    between(&[key], &[JUNE_4, period]);
    // A length of its own replaces them.
    let half = format!("{key}\nDURATION:PT30M");
    between(&[&half], &[JUNE_4, ("0604T2200", "0604T2200", "0604T2230")]);
    // So does that of another override which starts with the period.
    let fifth = "RECURRENCE-ID{NY}:20240605T120000\nDTSTART{NY}:20240604T180000\nDURATION:PT30M";
    let moved = ("0605T1600", "0604T2200", "0604T2230");
    between(&[fifth], &[JUNE_4, period, moved]);
}

/// In a bundled zone `next` computes an instance instead of searching for it.
#[cfg(feature = "iana")]
#[test]
fn next_in_a_bundled_zone_skips_and_merges_overrides() {
    let schedule = Schedule::parse(JUNE).unwrap();
    let zone = IanaZone::load(NEW_YORK).unwrap();
    let plan = schedule.compile_in(zone.as_zone(), PRE_TRANSITION).unwrap();
    let cancelled = "RECURRENCE-ID{NY}:20240604T120000\nSTATUS:CANCELLED";
    let earlier = "RECURRENCE-ID{NY}:20240605T120000\nDTSTART:20240603T200000Z";
    let later = "RECURRENCE-ID{NY}:20240610T120000\nDTSTART:20240620T160000Z";
    let chain = |overrides: &[&str], starts: &[&str]| {
        let series = build(Series::builder(plan.clone()), overrides).unwrap();
        let mut t = at("0101T0000");
        for start in starts {
            assert_eq!(series.next(t, 100), Ok(Next::At(at(start))), "{start}");
            assert_eq!(
                series.next_at_or_after(at(start), 100),
                Ok(Next::At(at(start)))
            );
            t = at(start);
        }
        assert_eq!(series.next(t, 100), Ok(Next::Exhausted));
    };
    chain(
        &[cancelled, earlier],
        &["0603T1600", "0603T2000", "0606T1600", "0607T1600"],
    );
    // The computation begins a day after DTSTART, so it meets these two keys.
    let fifth = "RECURRENCE-ID{NY}:20240605T120000\nSTATUS:CANCELLED";
    let sixth = "RECURRENCE-ID{NY}:20240606T120000\nSTATUS:CANCELLED";
    chain(
        &[fifth, sixth, later],
        &["0603T1600", "0604T1600", "0607T1600", "0620T1600"],
    );
    chain(&[fifth, sixth], &["0603T1600", "0604T1600", "0607T1600"]);
}

/// Starts report no end, so an end after the year 9999 fails only a page of
/// items: "Result" in docs/engine.md.
#[test]
fn an_end_past_the_range_fails_no_query_for_starts() {
    let start: Instant = "99991231T120000Z".parse().unwrap();
    let window = plus(start, -12 * HOUR)..plus(start, 12 * HOUR - 1);
    let day = "RECURRENCE-ID:99991231T120000Z\nDURATION:P1D";
    let series = build(Series::without_master(None, PRE_TRANSITION), &[day]).unwrap();
    for size in [1, 2] {
        let page = series.between(window.clone(), limits(size)).unwrap();
        assert_eq!((page.items, page.more), (vec![start], None));
        let page = series.resume(window.clone(), window.start, limits(size));
        assert_eq!(page.unwrap().items, [start]);
    }
    assert_eq!(series.next(window.start, 9), Ok(Next::At(start)));
    assert_eq!(series.matches(start, 9), Ok(true));
    let page = series.overlapping(window.clone(), limits(1));
    assert_eq!(page, Err(Error::OutOfRange));

    // As a lookahead it fails neither: its end is not reported.
    let first = "RECURRENCE-ID:99991231T110000Z";
    let series = Series::without_master(None, PRE_TRANSITION);
    let series = build(series, &[first, day]).unwrap();
    let page = series.overlapping(window.clone(), limits(1)).unwrap();
    let eleven = plus(start, -HOUR);
    assert_eq!(read(&page).0, [(eleven, eleven, eleven)]);
    assert_eq!(page.more(), Some((eleven, eleven)));
    let page = series.between(window, limits(1)).unwrap();
    assert_eq!((page.items, page.more), (vec![eleven], Some(eleven)));
}

/// "Building a series": the faults of each line come before a second line.
#[test]
fn a_fault_of_a_line_comes_before_its_repetition() {
    let fault = |lines: &str| {
        let text = format!("RECURRENCE-ID{{NY}}:20240604T120000\n{lines}");
        let builder = Series::builder(plan_by(JUNE, PRE_TRANSITION));
        build(builder, &[&text]).map(|_| ()).unwrap_err()
    };
    let parameter = Error::Unsupported(Reason::Parameter);
    let property = Error::Invalid(Reason::Property);
    assert_eq!(fault("SEQUENCE;X=1:1\nSEQUENCE:1"), parameter);
    assert_eq!(fault("SEQUENCE:1\nSEQUENCE;X=1:1"), parameter);
    assert_eq!(fault("SEQUENCE:1\nSEQUENCE:1"), property);
    assert_eq!(fault("STATUS:CONFIRMED\nSTATUS:CONFIRMED"), property);
    let good = "20240604T120000Z";
    assert_eq!(
        fault(&format!("DTSTAMP:{good}\nDTSTAMP;X=1:{good}")),
        parameter
    );
    assert_eq!(fault(&format!("DTSTAMP:{good}\nDTSTAMP:{good}")), property);
    for (name, reason) in [
        ("DTSTART", Reason::DuplicateStart),
        ("DTEND", Reason::DuplicateEnd),
    ] {
        let twice = |second: &str| fault(&format!("{name}:{good}\n{name}{second}"));
        assert_eq!(twice(&format!(";X=1:{good}")), parameter);
        assert_eq!(twice(&format!(":{good}")), Error::Invalid(reason));
        // The error that this value has alone.
        assert_eq!(twice(":2024"), fault(&format!("{name}:2024")));
        assert_ne!(twice(":2024"), Error::Invalid(reason));
    }
    let syntax = Error::Invalid(Reason::DurationSyntax);
    assert_eq!(fault("DURATION:PT1H\nDURATION:1H"), syntax);
    let twice = Error::Invalid(Reason::DuplicateDuration);
    assert_eq!(fault("DURATION:PT1H\nDURATION:PT1H"), twice);

    let single = "RECURRENCE-ID;RANGE=THISANDFUTURE;RANGE=THISANDFUTURE:20240604T160000Z";
    let builder = Series::builder(plan_by(JUNE, PRE_TRANSITION));
    let twice = build(builder, &[single]).map(|_| ());
    assert_eq!(twice, Err(Error::Invalid(Reason::DuplicateParameter)));
}

/// "Work on a series": one unit for each override examined. All four are in reach.
/// An instance with an override has no end to compute.
#[test]
fn each_override_in_reach_costs_one_unit() {
    let plan = plan_by(
        "DTSTART:20240101T090000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY",
        PRE_TRANSITION,
    );
    let overrides = [
        "RECURRENCE-ID:20240102T090000Z\nDTSTART:20240102T100000Z",
        "RECURRENCE-ID:20240104T090000Z\nDTSTART:20240104T100000Z",
        "RECURRENCE-ID:20240106T090000Z\nSTATUS:CANCELLED",
        "RECURRENCE-ID:20240120T090000Z\nDTSTART:20240103T120000Z",
    ];
    let series = build(Series::builder(plan.clone()), &overrides).unwrap();
    let ten = window("0101T0000", "0111T0000");
    let with = |work| Limits { items: 99, work };
    let least = |answers: &dyn Fn(usize) -> bool| (0..99).find(|&w| answers(w)).unwrap();
    let starts = least(&|w| plan.between(ten.clone(), with(w)).is_ok());
    assert_eq!(
        least(&|w| series.between(ten.clone(), with(w)).is_ok()),
        starts + 4
    );
    let spans = least(&|w| plan.overlapping(ten.clone(), with(w)).is_ok());
    assert_eq!(
        least(&|w| series.overlapping(ten.clone(), with(w)).is_ok()),
        spans - 3 + 4
    );
}

/// `resume` refuses a cursor outside its window, on both sides, as on a plan.
#[test]
fn resume_refuses_a_cursor_outside_the_window() {
    let series = june(&["RECURRENCE-ID{NY}:20240604T120000\nSTATUS:CANCELLED"]);
    let page = window("0604T0000", "0606T0000");
    let after = |last| {
        series
            .resume(page.clone(), last, limits(9))
            .map(|page| page.items)
    };
    let refused = Err(Error::Invalid(Reason::Cursor));
    assert_eq!(after(plus(page.start, -1)), refused);
    assert_eq!(after(page.start), Ok(vec![at("0605T1600")]));
    assert_eq!(after(plus(page.end, -1)), Ok(vec![]));
    assert_eq!(after(page.end), refused);
}

/// "Search and work": after a start in the last second before the end of the window
/// a set searches nothing. A quarter past each hour in New York, 02:15 is missing on
/// March 10, and its first projection is 06:15Z.
#[test]
fn a_series_in_a_set_and_the_last_second_of_a_window() {
    let hourly = "DTSTART;TZID=America/New_York:20240309T201500\nRRULE:FREQ=HOURLY";
    let cancelled = "RECURRENCE-ID:20240310T021500Z\nSTATUS:CANCELLED";
    let series = series_by(hourly, REJECT, &[cancelled]);
    let from = at("0310T0600");
    let start = at("0310T0615");
    let set = RecurrenceSet::new().include(series.clone());
    let missing = Err(Error::MissingTime);
    for (end, in_a_set) in [(1, Ok(vec![start])), (2, missing.clone())] {
        let window = from..plus(start, end);
        let page = set
            .between(window.clone(), limits(9))
            .map(|page| page.items);
        assert_eq!(page, in_a_set, "{end}");
        // The series itself is searched up to the end of the window.
        let page = series.between(window, limits(9)).map(|page| page.items);
        assert_eq!(page, missing, "{end}");
    }
}

/// A set asks an excluded member whether it has a start, and a set in a set for
/// the first start of a window.
#[test]
fn a_series_in_a_set() {
    let fourth = "RECURRENCE-ID{NY}:20240604T120000\nDTSTART{NY}:20240604T150000";
    let series = june(&[fourth]);
    let all = window("0601T0000", "0701T0000");
    let starts = |set: RecurrenceSet| set.between(all.clone(), limits(99)).unwrap().items;
    // The plan has June 4 at 16:00Z and the series has not.
    let plan = plan_by(JUNE, PRE_TRANSITION);
    let set = RecurrenceSet::new().include(plan).exclude(series.clone());
    assert_eq!(starts(set), [at("0604T1600")]);
    let inner = RecurrenceSet::new().include(series);
    let nested = starts(RecurrenceSet::new().include(inner));
    let expected = [
        "0603T1600",
        "0604T1900",
        "0605T1600",
        "0606T1600",
        "0607T1600",
    ];
    assert_eq!(nested, expected.map(at));
}
fn item_start(item: (&str, &str, &str)) -> Instant {
    at(item.1)
}

/// No master and no override: everything is empty without work.
#[test]
fn a_series_of_nothing() {
    let series = Series::without_master(None, PRE_TRANSITION)
        .build()
        .unwrap();
    let all = window("0101T0000", "1231T0000");
    let limits = Limits { items: 5, work: 0 };
    assert_eq!(series.next(all.start, 0), Ok(Next::KnownEmpty));
    assert_eq!(series.matches(all.start, 0), Ok(false));
    assert_eq!(series.between(all.clone(), limits).unwrap().items, []);
    assert_eq!(series.overlapping(all, limits).unwrap().items(), []);
    assert_eq!(series.unmatched(0), Ok(vec![]));
}

/// "Two overrides with one key": the higher SEQUENCE, the later DTSTAMP, the
/// last one given.
#[test]
fn one_override_of_a_key_counts() {
    let version = |start: &str, more: &str| {
        fourth(&format!(
            "DTSTART{{NY}}:20240604T{start}\nDURATION:PT1H\n{more}"
        ))
    };
    let three = |more| version("150000", more);
    let five = |more| version("170000", more);
    let (at_three, at_five) = ("0604T1900", "0604T2100");
    for (first, second, start) in [
        (three("SEQUENCE:2"), five("SEQUENCE:1"), at_three),
        (five("SEQUENCE:1"), three("SEQUENCE:2"), at_three),
        (
            five("SEQUENCE:2\nDTSTAMP:20240601T000000Z"),
            three("SEQUENCE:+2"),
            at_five,
        ),
        (
            five("DTSTAMP:20240602T000000Z"),
            three("SEQUENCE:0\nDTSTAMP:20240601T000000Z"),
            at_five,
        ),
        (three(""), five("SEQUENCE:-0"), at_five),
        (five("SEQUENCE:0"), three(""), at_three),
        (three("SEQUENCE:2147483647"), five("SEQUENCE:9"), at_three),
    ] {
        let series = june(&[&first, &second]);
        let end = plus(at(start), HOUR).to_string();
        let item = ("0604T1600", start, &*end);
        has(&series, "0604T0000", "0605T0000", &[item]);
    }
    let cancelled = fourth("STATUS:CANCELLED\nSEQUENCE:3");
    has(
        &june(&[&cancelled, &three("SEQUENCE:2")]),
        "0604T0000",
        "0605T0000",
        &[],
    );
}

// ---- building ----

#[track_caller]
fn refused(overrides: &[&str], error: Error) {
    let builder = Series::builder(plan_by(JUNE, PRE_TRANSITION));
    let got = build(builder, overrides).map(|_| ());
    assert_eq!(got, Err(error), "{overrides:?}");
}

/// In each of its dates, whatever the length.
#[test]
fn a_date_of_an_override_that_is_not_eight_digits() {
    let plan = || plan_by("DTSTART;VALUE=DATE:20240603", PRE_TRANSITION);
    for date in ["2024060x", "2024060", "20240604T000000"] {
        let key = format!("RECURRENCE-ID;VALUE=DATE:{date}");
        let start = format!("RECURRENCE-ID;VALUE=DATE:20240604\nDTSTART;VALUE=DATE:{date}");
        let end = format!("RECURRENCE-ID;VALUE=DATE:20240604\nDTEND;VALUE=DATE:{date}");
        for text in [key, start, end] {
            let built = build(Series::builder(plan()), &[&text]);
            assert_eq!(
                built.map(|_| ()),
                Err(Error::Invalid(Reason::DateSyntax)),
                "{text}"
            );
        }
    }
}

/// Faults that the table in design/series_cases.rs does not have, because it
/// leaves them to the reader of the text, or whose reason it does not name.
#[test]
fn faults_of_the_text() {
    use Error::{Invalid, Unsupported};
    let key = "RECURRENCE-ID:20240604T160000Z";
    refused(&[""], Invalid(Reason::Property));
    refused(&["DTSTART:20240604T190000Z"], Invalid(Reason::Property));
    refused(&["RECURRENCE-ID"], Invalid(Reason::ContentLine));
    refused(&[":x"], Invalid(Reason::ContentLine));
    for (lines, error) in [
        (key, Invalid(Reason::Property)),
        ("SUMMARY", Invalid(Reason::ContentLine)),
        ("EXRULE:FREQ=DAILY", Unsupported(Reason::Property)),
        ("STATUS:CANCELLED\nSTATUS:X", Invalid(Reason::Property)),
        ("SEQUENCE:1\nSEQUENCE:1", Invalid(Reason::Property)),
        ("SEQUENCE:", Invalid(Reason::Property)),
        ("SEQUENCE:1.5", Invalid(Reason::Property)),
        ("SEQUENCE:2147483648", Invalid(Reason::Property)),
        (
            "SEQUENCE:99999999999999999999999",
            Invalid(Reason::Property),
        ),
        ("SEQUENCE;X=1:1", Unsupported(Reason::Parameter)),
        ("DTSTAMP:20240601T000000", Unsupported(Reason::ExpectedUtc)),
        (
            "DTSTAMP;VALUE=DATE:20240601",
            Unsupported(Reason::ExpectedUtc),
        ),
        (
            "DTSTAMP;TZID=America/New_York:20240601T000000Z",
            Invalid(Reason::DateParameters),
        ),
        ("DTSTAMP:20240601T000060Z", Unsupported(Reason::LeapSecond)),
        (
            "DTSTAMP:20240601T000000Z\nDTSTAMP:20240601T000000Z",
            Invalid(Reason::Property),
        ),
        (
            "DTSTART:20240604T190000Z\nDTSTART:20240604T190000Z",
            Invalid(Reason::DuplicateStart),
        ),
        (
            "DTEND:20240604T190000Z\nDTEND:20240604T190000Z",
            Invalid(Reason::DuplicateEnd),
        ),
        (
            "DURATION:PT1H\nDURATION:PT1H",
            Invalid(Reason::DuplicateDuration),
        ),
        (
            "DURATION:-PT1H\nDURATION:PT1H",
            Invalid(Reason::DuplicateDuration),
        ),
        ("DURATION:-PT1H", Invalid(Reason::NegativeDuration)),
        ("DURATION:PT0S", Invalid(Reason::ZeroLength)),
        ("DURATION:1H", Invalid(Reason::DurationSyntax)),
        (
            "DTEND:20240604T190000Z\nDURATION:PT1H",
            Invalid(Reason::EndWithDuration),
        ),
        ("DTEND:20240604T160000Z", Invalid(Reason::EndNotLater)),
        (
            "DTSTART;VALUE=PERIOD:20240604T160000Z/PT1H",
            Unsupported(Reason::ValueType),
        ),
        (
            "DTSTART;RANGE=THISANDFUTURE:20240604T160000Z",
            Unsupported(Reason::Parameter),
        ),
        (
            "DTSTART:20240604T190000Z\nDTEND{NY}:20240604T163000",
            Unsupported(Reason::MixedTimeBases),
        ),
    ] {
        refused(&[&format!("{key}\n{lines}")], error);
    }
    // The parameters of the key come before the value of RANGE, and that before
    // the value of the key.
    let time = "RECURRENCE-ID;RANGE=ALL;VALUE=TIME:120000";
    refused(&[time], Unsupported(Reason::ValueType));
    let twice = "RECURRENCE-ID;RANGE=THISANDFUTURE;RANGE=THISANDFUTURE:20240604T160000Z";
    refused(&[twice], Invalid(Reason::DuplicateParameter));
    refused(&["RECURRENCE-ID;RANGE=ALL:x"], Invalid(Reason::Parameter));
}

/// The two values of RANGE that RFC 5545 has.
#[test]
fn a_range_is_refused() {
    for value in ["THISANDFUTURE", "thisandfuture", "THISANDPRIOR"] {
        let text = format!("RECURRENCE-ID;RANGE={value}:20240605T160000Z");
        refused(&[&text], Error::Unsupported(Reason::Parameter));
    }
}

/// A computed end past the last second is no fault before a page reports it.
/// The example of "The search before the window".
#[test]
fn an_end_past_the_last_second() {
    let text = "DTSTART:99991229T230000Z\nRRULE:FREQ=DAILY";
    let moved = "RECURRENCE-ID:99991230T230000Z\nDTSTART:99991231T230000Z\nDURATION:PT2H";
    let series = series_by(text, PRE_TRANSITION, &[moved]);
    let day = |n| at(&format!("999912{n}T000000Z"));
    let first = series.overlapping(day(29)..day(30), limits(5)).unwrap();
    let start = at("99991229T230000Z");
    assert_eq!(read(&first), (vec![(start, start, start)], None));
    let last = day(31)..at("99991231T235959Z");
    let page = series.overlapping(last.clone(), limits(5));
    assert_eq!(page, Err(Error::OutOfRange));
    // The lookahead reports no end.
    let page = series.overlapping(day(29)..last.end, limits(1)).unwrap();
    assert_eq!(
        read(&page),
        (vec![(start, start, start)], Some((start, start)))
    );
    assert_eq!(series.matches(at("99991231T230000Z"), 9), Ok(true));
}

#[test]
fn a_start_in_the_last_second() {
    let moved = "RECURRENCE-ID:99991231T235958Z\nDTSTART:99991231T235959Z";
    let series = series_by("DTSTART:99991231T235958Z", PRE_TRANSITION, &[moved]);
    let last = at("99991231T235959Z");
    let before = plus(last, -1);
    assert_eq!(series.matches(last, 9), Ok(true));
    assert_eq!(series.matches(before, 9), Ok(false));
    assert_eq!(series.next(before, 9), Ok(Next::At(last)));
    assert_eq!(series.next(last, 9), Ok(Next::Exhausted));
}

// ---- queries ----

/// June 3 to 5, with June 4 moved to June 5 12:00-14:00: "The three rules".
fn two_at_one_start() -> Series {
    let text = JUNE.replace("COUNT=5", "COUNT=3");
    let moved = fourth("DTSTART{NY}:20240605T120000\nDTEND{NY}:20240605T140000");
    series_by(&text, PRE_TRANSITION, &[&moved])
}

#[test]
fn two_items_with_one_start() {
    let series = two_at_one_start();
    let day = window("0605T0000", "0606T0000");
    let noon = at("0605T1600");
    let moved = (at("0604T1600"), noon, at("0605T1800"));
    let own = (noon, noon, at("0605T1700"));
    let both = series.overlapping(day.clone(), limits(2)).unwrap();
    assert_eq!(read(&both), (vec![moved, own], None));
    let first = series.overlapping(day.clone(), limits(1)).unwrap();
    let cursor = (noon, moved.0);
    assert_eq!(read(&first), (vec![moved], Some(cursor)));
    let rest = |last| {
        read(
            &series
                .resume_overlapping(day.clone(), last, limits(1))
                .unwrap(),
        )
    };
    assert_eq!(rest(cursor), (vec![own], None));
    assert_eq!(rest((noon, noon)), (vec![], None));
    // The cursor need not be an item.
    assert_eq!(rest((noon, at("0101T0000"))), (vec![moved], Some(cursor)));
    assert_eq!(rest((noon, at("0604T1601"))), (vec![own], None));
    assert_eq!(rest((at("0605T1559"), at("1231T0000"))).0, [moved]);
    assert_eq!(rest((noon, at("1231T0000"))), (vec![], None));
    let late = (day.end, noon);
    let got = series.resume_overlapping(day.clone(), late, limits(1));
    assert_eq!(got, Err(Error::Invalid(Reason::Cursor)));

    // The starts, each once.
    let page = series.between(day.clone(), limits(5)).unwrap();
    assert_eq!(page.items, [noon]);
    assert_eq!(series.matches(at("0604T1600"), 100), Ok(false));
    assert_eq!(series.matches(noon, 100), Ok(true));
    assert_eq!(series.next(at("0603T1600"), 100), Ok(Next::At(noon)));
    assert_eq!(series.next_at_or_after(noon, 100), Ok(Next::At(noon)));
    assert_eq!(series.next(noon, 100), Ok(Next::Exhausted));
    // In a set, once with the latest end.
    let set = RecurrenceSet::new().include(series);
    let page = set.overlapping(day, limits(5)).unwrap();
    assert_eq!(read(&page), (vec![(noon, noon, at("0605T1800"))], None));
}

#[test]
fn known_empty_and_exhausted() {
    let from = at("0101T0000");
    // The one instance is cancelled, which a comparison would have to find out.
    let cancelled = "RECURRENCE-ID:20240603T160000Z\nSTATUS:CANCELLED";
    let once = "DTSTART:20240603T160000Z";
    let series = series_by(once, PRE_TRANSITION, &[cancelled]);
    for t in [from, at("1231T0000")] {
        assert_eq!(series.next(t, 100), Ok(Next::Exhausted));
    }
    // A plan without a date.
    let none = format!("{once}\nEXDATE:20240603T160000Z");
    let series = series_by(&none, PRE_TRANSITION, &[cancelled]);
    assert_eq!(series.next(from, 100), Ok(Next::KnownEmpty));
    let stands = "RECURRENCE-ID:20240603T160000Z";
    let series = series_by(&none, PRE_TRANSITION, &[stands]);
    assert_eq!(series.next(from, 100), Ok(Next::At(at("0603T1600"))));
    assert_eq!(series.next(at("0603T1600"), 100), Ok(Next::Exhausted));
    let empty = Schedule::default().compile().unwrap();
    let series = build(Series::builder(empty), &[]).unwrap();
    assert_eq!(series.next(from, 0), Ok(Next::KnownEmpty));
}

/// The search goes back by the longest override, not by the length of the plan.
#[test]
fn a_long_override_is_found_in_progress() {
    // June 4 for four weeks.
    let long = fourth("DURATION:P4W");
    let short = "RECURRENCE-ID{NY}:20240606T120000\nDURATION:PT5M";
    let series = june(&[&long, short]);
    let item = ("0604T1600", "0604T1600", "0702T1600");
    has(&series, "0702T1559", "0702T1600", &[item]);
    has(&series, "0702T1600", "0702T1700", &[]);
    let five = ("0606T1600", "0606T1600", "0606T1605");
    has(&series, "0606T1604", "0606T1700", &[item, five]);
    has(&series, "0606T1605", "0606T1700", &[item]);
    // Fractions of a second round as in a plan.
    let half = |t: Instant| QueryTime::from_unix(t.unix_seconds(), 500_000_000).unwrap();
    let last = plus(at("0702T1600"), -1);
    let page = series
        .overlapping(half(last)..half(at("0702T1600")), limits(5))
        .unwrap();
    assert_eq!(page.items().len(), 1);
}

#[test]
fn starts_in_pages() {
    let moved = fourth("DTSTART{NY}:20240606T130000");
    let cancelled = "RECURRENCE-ID{NY}:20240605T120000\nSTATUS:CANCELLED";
    let series = june(&[&moved, cancelled]);
    let all = window("0601T0000", "0701T0000");
    let page = |items: &[&str], more: Option<&str>| {
        Ok(Page {
            items: items.iter().map(|t| at(t)).collect(),
            more: more.map(at),
        })
    };
    assert_eq!(
        series.between(all.clone(), limits(2)),
        page(&["0603T1600", "0606T1600"], Some("0606T1600"))
    );
    assert_eq!(
        series.resume(all.clone(), at("0606T1600"), limits(2)),
        page(&["0606T1700", "0607T1600"], None)
    );
    let refused = Err(Error::Invalid(Reason::Cursor));
    assert_eq!(series.resume(all.clone(), all.end, limits(2)), refused);
    let reversed = Err(Error::Invalid(Reason::RangeOrPageSize));
    assert_eq!(series.between(all.end..all.start, limits(2)), reversed);
}

// ---- errors ----

/// Daily at 02:30 from March 7 under gap Error: 07:30Z, missing on March 10.
const HALF_PAST_TWO: &str = "DTSTART;TZID=America/New_York:20240307T023000\nRRULE:FREQ=DAILY";

#[test]
fn a_missing_time_of_the_plan() {
    let early = "RECURRENCE-ID{NY}:20240308T023000\nDTSTART{NY}:20240310T120000";
    let series = series_by(HALF_PAST_TWO, REJECT, &[early]);
    let next = |t| series.next(at(t), 1_000);
    assert_eq!(next("0307T0000"), Ok(Next::At(at("0307T0730"))));
    // The override is no instance of the plan, whose search passes it.
    assert_eq!(next("0309T0730"), Err(Error::MissingTime));
    // After the missing time the search begins later: 16:00Z is 12:00 EDT.
    assert_eq!(next("0310T0730"), Ok(Next::At(at("0310T1600"))));
    assert_eq!(series.matches(at("0310T1600"), 100), Ok(true));
    assert_eq!(
        series.matches(at("0310T0700"), 100),
        Err(Error::MissingTime)
    );
    // An instance that a key removes does not end the search.
    let ninth = "RECURRENCE-ID{NY}:20240309T023000\nSTATUS:CANCELLED";
    let series = series_by(HALF_PAST_TWO, REJECT, &[ninth]);
    let page = |to: &str, items| {
        let page = series.overlapping(window("0308T0000", to), limits(items));
        page.map(|page| page.items().len())
    };
    assert_eq!(page("0310T0000", 1), Ok(1));
    assert_eq!(page("0311T0000", 1), Err(Error::MissingTime));
    let excluded = format!("{HALF_PAST_TWO}\nEXDATE:20240309T073000Z");
    let plan = plan_by(&excluded, REJECT);
    let got = plan.overlapping(window("0308T0000", "0311T0000"), limits(1));
    assert_eq!(got, Err(Error::MissingTime));
}

/// The end of the last override of the page cannot be reported, and the plan has
/// a missing time before it. The DST error is reported, also without another
/// instance.
#[test]
fn a_dst_error_comes_before_an_end_out_of_range() {
    let zone = Zone::new(
        "Late",
        "v",
        0,
        &[Transition {
            at: at("99991230T010000Z"),
            offset: 3600,
        }],
    )
    .unwrap();
    let schedule = Schedule::parse("DTSTART;TZID=Late:99991229T013000\nRRULE:FREQ=DAILY").unwrap();
    let plan = schedule.compile_in(zone, REJECT).unwrap();
    let long = |day: u32| {
        format!("RECURRENCE-ID:99991229T013000Z\nDTSTART:999912{day}T050000Z\nDURATION:P9D")
    };
    let all = at("99991229T000000Z")..at("99991231T235959Z");
    for (day, error) in [(29, Error::MissingTime), (30, Error::MissingTime)] {
        let series = build(Series::builder(plan.clone()), &[&long(day)]).unwrap();
        assert_eq!(series.overlapping(all.clone(), limits(5)), Err(error));
        // Before the missing time only the override is found.
        let short = all.start..at("99991229T230000Z");
        let got = series
            .overlapping(short, limits(5))
            .map(|page| read(&page).0);
        let expected = if day == 29 {
            Err(Error::OutOfRange)
        } else {
            Ok(vec![])
        };
        assert_eq!(got, expected);
    }
}

// ---- properties ----

/// A fixed sequence of numbers below `n`.
struct Draw(u64);
impl Draw {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (self.0 >> 33) % n
    }
    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u64) as usize]
    }
}

const RULES: [&str; 6] = [
    "FREQ=MINUTELY;INTERVAL=147",
    "FREQ=HOURLY;BYMINUTE=0,30;BYHOUR=1,2,3,4",
    "FREQ=DAILY;BYHOUR=1,2,3;BYMINUTE=10,30",
    "FREQ=DAILY;COUNT=25",
    "FREQ=WEEKLY;BYDAY=TU,SU;BYHOUR=2",
    "FREQ=HOURLY;COUNT=500",
];

/// Overrides of `plan`, whose starts are `starts`, and all items by the
/// definition: the overrides that are not cancelled, and each start that is no
/// key, with its end. Keys without an instance are among them.
fn drawn(
    plan: &Plan,
    within: &[Instant],
    starts: &[Instant],
    draw: &mut Draw,
) -> (Vec<String>, Vec<Item>, Vec<Instant>) {
    let (mut texts, mut items, mut keys) = (vec![], vec![], vec![]);
    for _ in 0..draw.pick(&[1, 3, 9, 40]) {
        let near = draw.pick(within);
        let key = plus(near, draw.pick(&[0, 0, 0, 0, 1, -600]));
        if keys.contains(&key) {
            continue;
        }
        keys.push(key);
        let mut text = format!("RECURRENCE-ID:{key}");
        let mut start = key;
        match draw.below(5) {
            0 => {
                texts.push(text + "\nSTATUS:CANCELLED");
                continue;
            }
            1 => (),
            // Another item can start there.
            2 => start = draw.pick(within),
            _ => start = plus(key, draw.below(8 * 86_400) as i64 - 4 * 86_400),
        }
        if start != key {
            text += &format!("\nDTSTART:{start}");
        }
        let mut seconds = draw.pick(&[0, 1, 1800, 90_000, 600_000]);
        // Without a start and a length it has the length of its instance.
        let own = plan.end_of(key, 1_000_000).unwrap();
        if start == key && own.is_none() {
            seconds = seconds.max(1);
        }
        let end = match own {
            _ if seconds > 0 => {
                text += &format!("\nDURATION:PT{seconds}S");
                plus(start, seconds)
            }
            Some(end) if start == key => end,
            _ => start,
        };
        texts.push(text);
        items.push((key, start, end));
    }
    let own = starts.iter().filter(|t| !keys.contains(t));
    items.extend(own.map(|&t| (t, t, plan.end_of(t, 1_000_000).unwrap().unwrap())));
    items.sort_by_key(|&(key, start, _)| (start, key));
    keys.sort();
    (texts, items, keys)
}

#[test]
fn queries_equal_the_definition() {
    let mut draw = Draw(152);
    let span = window("0210T0000", "0401T0000");
    let mut shared = 0;
    for round in 0..120 {
        let rule = draw.pick(&RULES);
        let policy = draw.pick(&[PRE_TRANSITION, LITERAL_CLOCK, SKIP]);
        let length = draw.pick(&["", "\nDURATION:PT50M", "\nDURATION:P1DT7H"]);
        let text = format!(
            "DTSTART{TZID}:20240220T023000{length}\nRRULE:{rule}\n\
             RDATE{TZID}:20240309T121500,20240310T033000\nEXDATE{TZID}:20240308T023000"
        );
        let plan = plan_by(&text, policy);
        let starts = plan.between(span.clone(), limits(9_999)).unwrap().items;
        let within: Vec<_> = starts
            .iter()
            .copied()
            .filter(|t| *t < at("0325T0000"))
            .collect();
        let (texts, items, keys) = drawn(&plan, &within, &starts, &mut draw);
        let case = format!("{round}: {text} {policy:?} {texts:?}");
        let builder = texts
            .iter()
            .fold(Series::builder(plan), |b, t| b.with_override(t));
        let series = builder.build().expect(&case);
        // Instances before the span could be in progress. None is before 0220.
        let mut distinct: Vec<Instant> = items.iter().map(|item| item.1).collect();
        distinct.dedup();
        shared += items.len() - distinct.len();

        for _ in 0..8 {
            let a = plus(at("0218T0000"), draw.below(30 * 86_400) as i64);
            let start = draw.pick(&within);
            let a = draw.pick(&[a, start]);
            let width = draw.pick(&[1, 60, 3_600, 90_000, 400_000]);
            let window = a..plus(a, 1 + draw.below(width) as i64);
            let meets = |&(_, s, e): &Item| s < window.end && (e > a || s >= a);
            let expected: Vec<_> = items.iter().copied().filter(meets).collect();
            let starts: Vec<_> = distinct
                .iter()
                .copied()
                .filter(|t| window.contains(t))
                .collect();
            for size in [1, 2, 5, 2_000] {
                let mut all = vec![];
                let mut page = series.overlapping(window.clone(), limits(size)).unwrap();
                while let Some(last) = page.more() {
                    assert_eq!(page.items().len(), size, "{case}");
                    all.extend(read(&page).0);
                    page = series
                        .resume_overlapping(window.clone(), last, limits(size))
                        .unwrap();
                    assert!(!page.items().is_empty(), "{case}");
                }
                all.extend(read(&page).0);
                assert_eq!(all, expected, "{case} {window:?} by {size}");

                let mut all = vec![];
                let mut page = series.between(window.clone(), limits(size)).unwrap();
                while let Some(last) = page.more {
                    assert_eq!(page.items.len(), size, "{case}");
                    all.extend(page.items);
                    page = series.resume(window.clone(), last, limits(size)).unwrap();
                    assert!(!page.items.is_empty(), "{case}");
                }
                all.extend(page.items);
                assert_eq!(all, starts, "{case} {window:?} by {size}");
            }
            let found = distinct.contains(&a);
            assert_eq!(series.matches(a, 1_000_000), Ok(found), "{case} {a:?}");
            let after = |least: Instant| {
                let next = distinct.iter().find(|&&t| t >= least).copied();
                // All rules without COUNT go on past the span.
                next.filter(|t| *t < span.end).map(Next::At)
            };
            if let Some(next) = after(a) {
                assert_eq!(series.next_at_or_after(a, 1_000_000), Ok(next), "{case}");
            }
            if let Some(next) = after(plus(a, 1)) {
                assert_eq!(series.next(a, 1_000_000), Ok(next), "{case}");
            }
            // A set has the latest end for each start.
            let set = RecurrenceSet::new().include(series.clone());
            let page = set.overlapping(window.clone(), limits(9_999)).unwrap();
            let mut merged: Vec<Item> = vec![];
            for &(_, s, e) in &expected {
                match merged.last_mut() {
                    Some(last) if last.1 == s => last.2 = last.2.max(e),
                    _ => merged.push((s, s, e)),
                }
            }
            assert_eq!(read(&page), (merged, None), "{case} {window:?}");
        }
        let missing: Vec<_> = keys.into_iter().filter(|t| !within.contains(t)).collect();
        assert_eq!(series.unmatched(1_000_000), Ok(missing), "{case}");
    }
    assert!(shared > 20, "{shared}");
}

/// "Several items at one start": the key of a cursor can be any instant, also in
/// a series without overrides, whose plan refuses it. An earlier key leaves the
/// instance at the start, and a later one does not.
#[test]
fn a_cursor_need_not_be_an_item() {
    let plan = plan_by("DTSTART:20240102T090000Z\nRRULE:FREQ=DAILY;COUNT=3", SKIP);
    let window = at("0101T0000")..at("0201T0000");
    let second = at("0103T0900");
    let series = Series::builder(plan.clone()).build().unwrap();
    let starts = |last| {
        let page = series.resume_overlapping(window.clone(), last, limits(9));
        read(&page.unwrap())
            .0
            .into_iter()
            .map(|item| item.1)
            .collect::<Vec<_>>()
    };
    let third = at("0104T0900");
    assert_eq!(starts((second, plus(second, -1))), [second, third]);
    assert_eq!(starts((second, second)), [third]);
    assert_eq!(starts((second, plus(second, 1))), [third]);
    let refused = plan.resume_overlapping(window, (second, plus(second, 1)), limits(9));
    assert_eq!(refused, Err(Error::Invalid(Reason::Cursor)));
}

/// "Errors on a series" without ranges: a query fails exactly when `between` on
/// the plan fails from its lower bound up to the first instance, that no key
/// removes, at or after the last item that the page needs.
#[test]
fn queries_fail_as_the_plan_does() {
    let mut draw = Draw(91);
    let span = window("0210T0000", "0401T0000");
    let (mut failed, mut passed) = (0, 0);
    for round in 0..150 {
        let rule = draw.pick(&RULES);
        let text = format!(
            "DTSTART{TZID}:20240220T{}\nRRULE:{rule}\nRDATE{TZID}:20240309T121500,20240310T033000",
            draw.pick(&["023000", "033000"]),
        );
        let Ok(schedule) = Schedule::parse(&text) else {
            continue;
        };
        let compile = |policy| schedule.compile_in(new_york(), policy).unwrap();
        // The same instances without the errors.
        let (plan, quiet) = (compile(REJECT), compile(SKIP));
        let starts = quiet.between(span.clone(), limits(9_999)).unwrap().items;
        let within: Vec<_> = starts
            .iter()
            .copied()
            .filter(|t| *t < at("0325T0000"))
            .collect();
        let (texts, items, keys) = drawn(&quiet, &within, &starts, &mut draw);
        let case = format!("{round}: {text} {texts:?}");
        let builder = texts
            .iter()
            .fold(Series::builder(plan.clone()), |b, t| b.with_override(t));
        let series = builder.build().expect(&case);
        let own: Vec<_> = starts
            .iter()
            .copied()
            .filter(|t| !keys.contains(t))
            .collect();
        for _ in 0..12 {
            // From an hour or more before the first instance on: 07:00Z on
            // March 10 is the change.
            let a = plus(at("0309T0000"), draw.below(3 * 86_400) as i64);
            let window = a..plus(a, 1 + draw.pick(&[600, 20_000, 90_000, 300_000]));
            let size = draw.pick(&[1, 2, 6]);
            let expected: Vec<_> = items
                .iter()
                .copied()
                .filter(|&(_, s, e)| s < window.end && (e > a || s >= a))
                .collect();
            // Every instance has length zero, so the lower bound is a. An item in
            // progress starts before it, and no instance there meets the window.
            let stop = expected.get(size).map_or(window.end, |item| item.1.max(a));
            let first = own.iter().copied().find(|&t| t >= stop);
            let s = first.filter(|&t| t < window.end).unwrap_or(window.end);
            if s == a {
                continue;
            }
            let got = series.overlapping(window.clone(), limits(size));
            match plan.between(a..s, limits(9_999)) {
                Ok(_) => {
                    passed += 1;
                    let (page, more) = read(&got.expect(&case));
                    assert_eq!(page, expected[..size.min(expected.len())], "{case}");
                    assert_eq!(more.is_some(), expected.len() > size, "{case}");
                }
                Err(error) => {
                    failed += 1;
                    assert_eq!(got, Err(error), "{case} {window:?} {size}");
                }
            }
        }
    }
    assert!(failed > 100 && passed > 300, "{failed} {passed}");
}
