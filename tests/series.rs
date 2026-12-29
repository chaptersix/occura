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
    // Two that differ are a fault only where they decide.
    assert_eq!(fault("SEQUENCE:1\nSEQUENCE:2\nSEQUENCE;X=1:1"), parameter);
    assert_eq!(fault("SEQUENCE:1\nSEQUENCE:x"), property);
    assert_eq!(fault("STATUS:CONFIRMED\nSTATUS:TENTATIVE"), property);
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
            Invalid(Reason::NegativeDuration),
        ),
        ("DURATION:-PT1H", Invalid(Reason::NegativeDuration)),
        ("DURATION:1H", Invalid(Reason::DurationSyntax)),
        (
            "DTEND:20240604T190000Z\nDURATION:PT1H",
            Invalid(Reason::EndWithDuration),
        ),
        ("DTEND:20240604T155959Z", Invalid(Reason::EndNotLater)),
        (
            "DTSTART;VALUE=PERIOD:20240604T160000Z/PT1H",
            Unsupported(Reason::ValueType),
        ),
        (
            "DTSTART;RANGE=THISANDFUTURE:20240604T160000Z",
            Unsupported(Reason::Parameter),
        ),
        (
            "DTSTART:20240604T190000Z\nDTEND:20240604T163000",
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

/// "Repetition": the lines of one property are read in the order given, and each is
/// finished before the next. A repetition is found at the second line, after the faults
/// of that line.
#[test]
fn each_line_is_finished_before_the_next() {
    use Error::{Invalid, Unsupported};
    let parameter = Unsupported(Reason::Parameter);
    let mixed = Unsupported(Reason::MixedTimeBases);
    let syntax = Invalid(Reason::DateTimeSyntax);
    let key = "RECURRENCE-ID:20240604T160000Z";
    let good = "20240604T190000Z";
    // No zone of that name is given.
    let berlin = ";TZID=Europe/Berlin:20240604T210000";
    let missing = Error::MissingZone;
    for (name, twice) in [
        ("DTSTART", Reason::DuplicateStart),
        ("DTEND", Reason::DuplicateEnd),
    ] {
        for (first, second, error) in [
            // The first line's value and basis come before the second's parameters.
            (":2024", ";X-A=1:1", syntax.clone()),
            (berlin, ";X-A=1:1", missing.clone()),
            (berlin, ":2024", missing.clone()),
            (":20240604T190000Z", berlin, missing.clone()),
            (":20240604T190000", ":2024", mixed.clone()),
            (":20240604T190000Z", ":20240604T190000Z", Invalid(twice)),
        ] {
            refused(&[&format!("{key}\n{name}{first}\n{name}{second}")], error);
        }
        let third = format!("{key}\n{name}:{good}\n{name}:{good}\n{name};X-A=1:1");
        refused(&[&third], Invalid(twice));
    }
    let negative = Invalid(Reason::NegativeDuration);
    for (lines, error) in [
        (
            "DURATION:1H\nDURATION;X=1:PT1H",
            Invalid(Reason::DurationSyntax),
        ),
        ("DURATION:-PT1H\nDURATION:1H", negative.clone()),
        ("DURATION:PT1H\nDURATION:-PT1H", negative),
        (
            "DURATION:PT1H\nDURATION:-PT0S",
            Invalid(Reason::NegativeDuration),
        ),
        (
            "DURATION:PT1H\nDURATION:PT1H\nDURATION:1H",
            Invalid(Reason::DuplicateDuration),
        ),
        ("SEQUENCE:x\nSEQUENCE;X=1:1", Invalid(Reason::Property)),
        ("SEQUENCE:1\nSEQUENCE:1\nSEQUENCE;X=1:1", parameter.clone()),
        ("DTSTAMP:2024Z\nDTSTAMP;X=1:1", syntax.clone()),
        (
            "DTSTAMP:20240601T000000\nDTSTAMP:2024",
            Unsupported(Reason::ExpectedUtc),
        ),
        (
            "DTSTAMP:20240601T000000Z\nDTSTAMP:20240601T000000",
            Unsupported(Reason::ExpectedUtc),
        ),
    ] {
        refused(&[&format!("{key}\n{lines}")], error);
    }

    // The key: the first line, its RANGE and the check for RRULE come before the second.
    let rule = "RRULE:FREQ=DAILY";
    let property = Unsupported(Reason::Property);
    for (first, second, error) in [
        (
            ":20240604T160000Z",
            ";X-A=1:20240604T160000Z",
            parameter.clone(),
        ),
        (
            ":20240604T160000Z",
            ";RANGE=ALL:1",
            Invalid(Reason::Parameter),
        ),
        (
            ":20240604T160000Z",
            ";RANGE=THISANDPRIOR:1",
            parameter.clone(),
        ),
        (":20240604T160000Z", ":2024", syntax.clone()),
        (":20240604T160000Z", berlin, mixed.clone()),
        (
            ":20240604T160000Z",
            ":20240604T160000Z",
            Invalid(Reason::Property),
        ),
        (
            ";RANGE=THISANDFUTURE:20240604T160000Z",
            ";RANGE=THISANDFUTURE:20240604T160000Z",
            Invalid(Reason::Property),
        ),
        (":2024", ";X-A=1:1", syntax),
        (berlin, ";X-A=1:1", mixed),
        (";RANGE=ALL:1", ";X-A=1:1", Invalid(Reason::Parameter)),
        // RANGE counts in each line.
        (
            ";RANGE=ALL:20240604T160000Z",
            ";RANGE=ALL:20240604T160000Z",
            Invalid(Reason::Parameter),
        ),
    ] {
        let lines = format!("RECURRENCE-ID{first}\nRECURRENCE-ID{second}");
        refused(&[&lines], error);
    }
    refused(
        &[&format!("{key}\nRECURRENCE-ID;X-A=1:1\n{rule}")],
        property.clone(),
    );
    refused(&[&format!("RECURRENCE-ID:2024\n{rule}")], property);
    refused(&[&format!("RECURRENCE-ID;X-A=1:1\n{rule}")], parameter);

    // Without a master the zone of a second line is not the one given.
    for name in ["RECURRENCE-ID", "DTSTART", "DTEND"] {
        let first = if name == "RECURRENCE-ID" {
            ""
        } else {
            "RECURRENCE-ID:20240604T160000Z\n"
        };
        let text = format!("{first}{name}:{good}\n{name}{berlin}");
        let builder = Series::without_master(Some(new_york()), PRE_TRANSITION);
        let got = build(builder, &[&text]).map(|_| ());
        assert_eq!(got, Err(Error::MissingZone), "{text}");
    }
}

/// "RANGE" and "SEQUENCE and DTSTAMP" of the profile: which parameters are read.
#[test]
fn the_parameters_of_an_override() {
    let cancelled = [JUNE_3, JUNE_5, JUNE_6, JUNE_7];
    june_has(&[&fourth("STATUS;X-A=1:CANCELLED")], &cancelled);
    june_has(&[&fourth("STATUS;:CANCELLED")], &cancelled);
    let range = "RECURRENCE-ID;RANGE=thisandfuture:20240604T160000Z\nSTATUS:CANCELLED";
    june_has(&[range], &[JUNE_3]);
    let quoted = "RECURRENCE-ID;RANGE=\"THISANDFUTURE\":20240604T160000Z";
    refused(&[quoted], Error::Invalid(Reason::Parameter));
    let parameter = Error::Unsupported(Reason::Parameter);
    for parameters in [";X=1", ";X=", ";X", ";", ";TZID=America/New_York"] {
        for property in ["SEQUENCE", "DURATION"] {
            let value = if property == "SEQUENCE" { "1" } else { "PT1H" };
            let line = format!("{property}{parameters}:{value}");
            refused(&[&fourth(&line)], parameter.clone());
        }
    }
    let stamp = |parameters| fourth(&format!("DTSTAMP{parameters}:20240601T000000Z"));
    refused(&[&stamp(";X=1")], parameter);
    refused(&[&stamp(";X=")], Error::Invalid(Reason::EmptyParameter));
    refused(&[&stamp(";X")], Error::Invalid(Reason::Parameter));
}

/// "SEQUENCE and DTSTAMP": after its parameters a DTSTAMP without a `Z` at its end is
/// not in UTC, whatever its form.
#[test]
fn a_stamp_that_does_not_end_in_z() {
    use Error::{Invalid, Unsupported};
    let utc = Unsupported(Reason::ExpectedUtc);
    for (stamp, error) in [
        (":x", utc.clone()),
        (":2024", utc.clone()),
        (":20240604T120060", utc.clone()),
        (":20240604T120000", utc.clone()),
        (";VALUE=DATE:20240604", utc.clone()),
        (";TZID=America/New_York:20240604T120000", utc.clone()),
        (";X-A=1:x", Unsupported(Reason::Parameter)),
        (";X-A=:x", Invalid(Reason::EmptyParameter)),
        (";VALUE=TIME:x", Unsupported(Reason::ValueType)),
        (":xZ", Invalid(Reason::DateTimeSyntax)),
        (":xz", Invalid(Reason::DateTimeSyntax)),
        (":20240604T120060Z", Unsupported(Reason::LeapSecond)),
        (":20240604T120060z", Unsupported(Reason::LeapSecond)),
        (":20240601T000000Z\nDTSTAMP:x", utc),
    ] {
        refused(&[&fourth(&format!("DTSTAMP{stamp}"))], error);
    }
}

/// "Two overrides with one key", a value that is not known: an empty DTSTAMP and
/// SEQUENCE lines that differ are faults only where they decide.
#[test]
fn a_revision_that_is_not_known() {
    use Error::{Invalid, Unsupported};
    let at_3 = "DTSTART:20240604T190000Z\nDTEND:20240604T200000Z";
    let at_5 = "DTSTART:20240604T210000Z\nDTEND:20240604T220000Z";
    let empty = fourth(&format!("{at_3}\nDTSTAMP:"));
    let two = fourth(&format!("{at_3}\nSEQUENCE:1\nSEQUENCE:2"));
    let first = ("0604T1600", "0604T1900", "0604T2000");
    let second = ("0604T1600", "0604T2100", "0604T2200");
    let one = |lines: &str| fourth(&format!("{at_5}\n{lines}"));
    let answer = |overrides: &[&str]| {
        let series = build(Series::builder(plan_by(JUNE, PRE_TRANSITION)), overrides)?;
        let page = series.overlapping(window("0604T0000", "0605T0000"), limits(9))?;
        Ok(read(&page).0)
    };
    let item = |(key, from, to): (&str, &str, &str)| Ok(vec![(at(key), at(from), at(to))]);
    assert_eq!(answer(&[&empty]), item(first));
    assert_eq!(answer(&[&two]), item(first));
    let repeated = Invalid(Reason::IcalRepeated);
    let utc = Unsupported(Reason::ExpectedUtc);
    let stamped = one("DTSTAMP:20240601T000000Z");
    for (a, b, expected) in [
        (&empty, &one("SEQUENCE:1"), item(second)),
        (&empty, &stamped, Err(utc.clone())),
        (&empty, &empty, Err(utc)),
        (&two, &one("SEQUENCE:3"), Err(repeated.clone())),
        // Every SEQUENCE comes before a DTSTAMP.
        (&two, &empty, Err(repeated)),
    ] {
        assert_eq!(answer(&[a, b]), expected, "{a}\n{b}");
        assert_eq!(answer(&[b, a]), expected, "{b}\n{a}");
    }
    // Another key has nothing to do with it.
    let fifth = "RECURRENCE-ID:20240605T160000Z\nDTSTAMP:20240601T000000Z";
    assert_eq!(answer(&[&empty, fifth]), item(first));
}

/// "Time bases": an instance can move to another zone, or into UTC, by itself.
#[test]
fn an_override_in_another_zone() {
    let berlin = || {
        let changes = [Transition {
            at: at("0331T0100"),
            offset: 7200,
        }];
        Zone::new("Europe/Berlin", "hand", 3600, &changes).unwrap()
    };
    let text = fourth("DTSTART;TZID=Europe/Berlin:20240604T210000\nDURATION:PT30M");
    let items = |series: Series| {
        let page = series.overlapping(window("0604T0000", "0605T0000"), limits(9));
        read(&page.unwrap()).0
    };
    // 21:00 in Berlin is 19:00Z.
    let expected = [(at("0604T1600"), at("0604T1900"), at("0604T1930"))];
    let builder = || Series::builder(plan_by(JUNE, PRE_TRANSITION));
    let with = build(builder().with_zone(berlin()), &[&text]).unwrap();
    assert_eq!(items(with), expected);
    let without = build(builder(), &[&text]).map(|_| ());
    assert_eq!(without, Err(Error::MissingZone));
    // The last one of a name is used.
    let other = Zone::new("Europe/Berlin", "other", 0, &[]).unwrap();
    let last = builder().with_zone(other).with_zone(berlin());
    assert_eq!(items(build(last, &[&text]).unwrap()), expected);
    // The end alone, on a master in UTC as well.
    let end = "RECURRENCE-ID:20240604T160000Z\nDTEND;TZID=Europe/Berlin:20240604T190000";
    let utc = plan_by("DTSTART:20240603T160000Z\nRRULE:FREQ=DAILY", PRE_TRANSITION);
    for plan in [plan_by(JUNE, PRE_TRANSITION), utc] {
        let series = build(Series::builder(plan).with_zone(berlin()), &[end]).unwrap();
        assert_eq!(
            items(series),
            [(at("0604T1600"), at("0604T1600"), at("0604T1700"))]
        );
    }
    // A key and the start of a range have the zone of the series.
    let mixed = Err(Error::Unsupported(Reason::MixedTimeBases));
    for text in [
        "RECURRENCE-ID;TZID=Europe/Berlin:20240604T180000",
        "RECURRENCE-ID;RANGE=THISANDFUTURE:20240604T160000Z\n\
            DTSTART;TZID=Europe/Berlin:20240604T210000",
    ] {
        let series = build(builder().with_zone(berlin()), &[text]);
        assert_eq!(series.map(|_| ()), mixed, "{text}");
    }
}

/// "Those that start in the window or before it, by no more than the longest override
/// lasts, are read".
#[test]
fn the_end_of_the_longest_override_in_another_zone() {
    let tokyo = Zone::new("Asia/Tokyo", "hand", 9 * 3600, &[]).unwrap();
    // 04:00 on June 5 in Tokyo is June 4 19:00Z. Five hours later it is midnight.
    let text = fourth("DTSTART;TZID=Asia/Tokyo:20240605T040000\nDURATION:PT5H");
    let builder = Series::builder(plan_by(JUNE, PRE_TRANSITION)).with_zone(tokyo);
    let series = build(builder, &[&text]).unwrap();
    let end = at("0605T0000");
    let long = (at("0604T1600"), at("0604T1900"), end);
    for (from, expected) in [
        (at("0604T2300"), vec![long]),
        (plus(end, -1), vec![long]),
        (end, vec![]),
    ] {
        let page = series.overlapping(from..at("0605T0100"), limits(9));
        assert_eq!(read(&page.unwrap()).0, expected, "{from}");
    }
}

/// "Each is resolved in the zone that it names, with the policy of the series".
#[test]
fn the_policy_in_the_zone_of_an_override() {
    // 02:30 on October 27 is in Berlin at 00:30Z and at 01:30Z, and once in New York.
    let change = Transition {
        at: at("1027T0100"),
        offset: 3600,
    };
    let berlin = Zone::new("Europe/Berlin", "hand", 7200, &[change]).unwrap();
    let master = "DTSTART;TZID=America/New_York:20241026T200000\nRRULE:FREQ=DAILY;COUNT=1";
    let key = "RECURRENCE-ID:20241027T000000Z";
    let midnight = at("1027T0000");
    let (early, late) = (at("1027T0030"), at("1027T0130"));
    let start = "DTSTART;TZID=Europe/Berlin:20241027T023000\nDURATION:PT1H";
    let end = "DTEND;TZID=Europe/Berlin:20241027T023000";
    let hour = |t| plus(t, HOUR);
    for (overlap, text, expected) in [
        (Overlap::Earlier, start, Ok((early, hour(early)))),
        (Overlap::Later, start, Ok((late, hour(late)))),
        (Overlap::Error, start, Err(Error::RepeatedTime)),
        (Overlap::Earlier, end, Ok((midnight, early))),
        (Overlap::Later, end, Ok((midnight, late))),
        (Overlap::Error, end, Err(Error::RepeatedTime)),
    ] {
        let policy = Policy {
            overlap,
            ..PRE_TRANSITION
        };
        let builder = Series::builder(plan_by(master, policy)).with_zone(berlin.clone());
        let found = build(builder, &[&format!("{key}\n{text}")]).map(|series| {
            let page = series.overlapping(window("1026T0000", "1028T0000"), limits(9));
            read(&page.unwrap()).0
        });
        let expected = expected.map(|(start, end)| vec![(midnight, start, end)]);
        assert_eq!(found, expected, "{overlap:?} {text}");
    }
}

/// The days of a DURATION are those of the zone that DTSTART names, or of the series.
#[test]
fn the_days_of_an_override_in_another_zone() {
    // New York changes on March 10, 2024 at 07:00Z and Tokyo never.
    let tokyo = Zone::new("Asia/Tokyo", "hand", 9 * 3600, &[]).unwrap();
    let master = "DTSTART;TZID=America/New_York:20240309T120000\nRRULE:FREQ=DAILY;COUNT=1";
    let key = "RECURRENCE-ID:20240309T170000Z";
    for (start, hours) in [
        ("DTSTART;TZID=Asia/Tokyo:20240310T020000\n", 24),
        ("DTSTART:20240309T170000Z\n", 23),
        ("", 23),
    ] {
        let builder = Series::builder(plan_by(master, PRE_TRANSITION)).with_zone(tokyo.clone());
        let series = build(builder, &[&format!("{key}\n{start}DURATION:P1D")]).unwrap();
        let page = series
            .overlapping(window("0309T0000", "0312T0000"), limits(9))
            .unwrap();
        let noon = at("0309T1700");
        assert_eq!(
            read(&page).0,
            [(noon, noon, plus(noon, hours * HOUR))],
            "{start}"
        );
    }
}

/// The value of RANGE that RFC 5545 deprecates.
#[test]
fn a_range_of_earlier_instances_is_refused() {
    let text = "RECURRENCE-ID;RANGE=THISANDPRIOR:20240605T160000Z";
    refused(&[text], Error::Unsupported(Reason::Parameter));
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

// ---- RANGE=THISANDFUTURE ----

/// A range from a key in New York, and what it changes.
fn range(key: &str, lines: &str) -> String {
    format!("RECURRENCE-ID;RANGE=THISANDFUTURE{{NY}}:{key}\n{lines}")
}
/// From a start to an end in New York.
fn times(start: &str, end: &str) -> String {
    format!("DTSTART{{NY}}:{start}\nDTEND{{NY}}:{end}")
}
/// The range June 5 -> 13:00-14:00.
fn one_hour_later() -> String {
    range(
        "20240605T120000",
        &times("20240605T130000", "20240605T140000"),
    )
}

/// The table of "RANGE=THISANDFUTURE".
#[test]
fn a_range_changes_later_instances() {
    let longer = range(
        "20240605T120000",
        &times("20240605T130000", "20240605T150000"),
    );
    let (fifth, seventh) = (
        ("0605T1600", "0605T1700", "0605T1900"),
        ("0607T1600", "0607T1700", "0607T1900"),
    );
    let sixth = ("0606T1600", "0606T1700", "0606T1900");
    june_has(&[&longer], &[JUNE_3, JUNE_4, fifth, sixth, seventh]);
    let lower = longer.replace("THISANDFUTURE", "ThisAndFuture");
    june_has(&[&lower], &[JUNE_3, JUNE_4, fifth, sixth, seventh]);
    // A later single override is neither shifted nor given two hours.
    let key = "RECURRENCE-ID{NY}:20240606T120000\n";
    let single = key.to_owned() + &times("20240606T200000", "20240606T210000");
    let evening = ("0606T1600", "0607T0000", "0607T0100");
    for overrides in [[&*longer, &*single], [&*single, &*longer]] {
        june_has(&overrides, &[JUNE_3, JUNE_4, fifth, evening, seventh]);
    }
    // One without DTSTART returns to the original time and the plan's length.
    june_has(&[&longer, key], &[JUNE_3, JUNE_4, fifth, JUNE_6, seventh]);
    // The last instance is not shifted past COUNT, and an earlier one never.
    let series = june(&[&longer]);
    assert_eq!(series.next(at("0607T1700"), 100), Ok(Next::Exhausted));
    assert_eq!(series.matches(at("0606T1600"), 100), Ok(false));
    assert_eq!(series.matches(at("0606T1700"), 100), Ok(true));
}

/// "Several ranges, RDATE and EXDATE".
#[test]
fn a_later_range_replaces_an_earlier_one() {
    let key = "20240606T120000";
    let second = range(key, &times("20240606T140000", "20240606T150000"));
    let expected = [
        JUNE_3,
        JUNE_4,
        ("0605T1600", "0605T1700", "0605T1800"),
        ("0606T1600", "0606T1800", "0606T1900"),
        ("0607T1600", "0607T1800", "0607T1900"),
    ];
    june_has(&[&one_hour_later(), &second], &expected);
    june_has(&[&second, &one_hour_later()], &expected);
    // A later key counts, and not a later revision.
    june_has(&[&(one_hour_later() + "\nSEQUENCE:7"), &second], &expected);
    // The original times and the plan's length again, from June 6 on.
    let back = range(key, "");
    june_has(
        &[&one_hour_later(), &back],
        &[JUNE_3, JUNE_4, expected[2], JUNE_6, JUNE_7],
    );
}

#[test]
fn a_cancelled_range_removes_later_instances() {
    let fifth = range("20240605T120000", "STATUS:CANCELLED");
    june_has(&[&fifth], &[JUNE_3, JUNE_4]);
    // A single override with a later key stands.
    let single = "RECURRENCE-ID{NY}:20240606T120000\n".to_owned()
        + &times("20240606T200000", "20240606T210000");
    let evening = ("0606T1600", "0607T0000", "0607T0100");
    june_has(&[&fifth, &single], &[JUNE_3, JUNE_4, evening]);
    // It ends at the next range.
    june_has(
        &[&fifth, &range("20240607T120000", "")],
        &[JUNE_3, JUNE_4, JUNE_7],
    );
    // One key: the later revision counts, and with it whether there is a range.
    let revised = "RECURRENCE-ID{NY}:20240605T120000\nSEQUENCE:2\n".to_owned()
        + &times("20240605T150000", "20240605T160000");
    let three = ("0605T1600", "0605T1900", "0605T2000");
    june_has(
        &[&fifth, &revised],
        &[JUNE_3, JUNE_4, three, JUNE_6, JUNE_7],
    );
    june_has(
        &[&(fifth.clone() + "\nSEQUENCE:3"), &revised],
        &[JUNE_3, JUNE_4],
    );
    // All instances are gone, and that is not `KnownEmpty`.
    let all = june(&[&range("20240603T120000", "STATUS:CANCELLED")]);
    assert_eq!(all.next(at("0601T0000"), 100), Ok(Next::Exhausted));
}

#[test]
fn a_range_moves_rdate_and_exdate_names_the_original_start() {
    let text = |exdate| {
        format!(
            "{JUNE}\nRDATE;TZID=America/New_York:20240606T180000\n\
             EXDATE;TZID=America/New_York:{exdate}"
        )
    };
    let shifted = |day: &str| -> [String; 3] {
        ["T1600", "T1700", "T1800"].map(|time| format!("{day}{time}"))
    };
    let days = ["0605", "0606", "0607"].map(shifted);
    let [fifth, sixth, seventh] = days.each_ref().map(|[k, s, e]| (&**k, &**s, &**e));
    let added = ("0606T2200", "0606T2300", "0607T0000");
    let has_items = |exdate, items: &[(&str, &str, &str)]| {
        let series = series_by(&text(exdate), PRE_TRANSITION, &[&one_hour_later()]);
        has(&series, "0601T0000", "0701T0000", items);
    };
    has_items("20240607T120000", &[JUNE_3, JUNE_4, fifth, sixth, added]);
    // An EXDATE is not matched with a shifted start.
    let all = [JUNE_3, JUNE_4, fifth, sixth, added, seventh];
    has_items("20240607T130000", &all);
    // One on the key of the range removes neither its item nor the range.
    has_items("20240605T120000", &all);
}

#[test]
fn a_range_whose_key_is_no_instance() {
    let early = range(
        "20240605T090000",
        &times("20240605T100000", "20240605T110000"),
    );
    let hour = |day: &str| [day.to_owned() + "T1600", day.to_owned() + "T1700"];
    let days = ["0605", "0606", "0607"].map(hour);
    let ends = ["0605T1800", "0606T1800", "0607T1800"];
    let own = ("0605T1300", "0605T1400", "0605T1500");
    let mut items = vec![JUNE_3, JUNE_4, own];
    items.extend((0..3).map(|i| (&*days[i][0], &*days[i][1], ends[i])));
    june_has(&[&early], &items);
    let series = june(&[&early, &range("20240620T120000", "STATUS:CANCELLED")]);
    let missing = vec![at("0605T1300"), at("0620T1600")];
    assert_eq!(series.unmatched(1_000), Ok(missing));
    // Without a master the later instances are unknown.
    let alone = build(
        Series::without_master(Some(new_york()), PRE_TRANSITION),
        &[&early],
    );
    let alone = alone.unwrap();
    has(&alone, "0601T0000", "0701T0000", &[own]);
    assert_eq!(alone.next(at("0605T1400"), 100), Ok(Next::Exhausted));
    assert_eq!(alone.unmatched(1), Ok(vec![at("0605T1300")]));
}

/// "The length under a range".
#[test]
fn the_length_under_a_range() {
    // Neither DTEND nor DURATION: zero length.
    let bare = range("20240605T120000", "DTSTART{NY}:20240605T130000");
    let zero = [
        ("0605T1600", "0605T1700", "0605T1700"),
        ("0606T1600", "0606T1700", "0606T1700"),
        ("0607T1600", "0607T1700", "0607T1700"),
    ];
    june_has(&[&bare], &[JUNE_3, JUNE_4, zero[0], zero[1], zero[2]]);
    // An exact day from DTEND over a nominal one, and the other way round. March 10
    // has 23 hours.
    let daily = "DTSTART;TZID=America/New_York:20240307T120000\nRRULE:FREQ=DAILY;COUNT=3\n";
    let ninth = |length: &str, lines: &str| {
        let series = series_by(
            &format!("{daily}{length}"),
            PRE_TRANSITION,
            &[&range("20240308T120000", lines)],
        );
        let page = series.overlapping(window("0309T0000", "0310T0000"), limits(9));
        *read(&page.unwrap()).0.last().unwrap()
    };
    let exact = times("20240308T130000", "20240309T130000");
    let expected = |end| (at("0309T1700"), at("0309T1800"), at(end));
    assert_eq!(ninth("DURATION:P1D", &exact), expected("0310T1800"));
    let nominal = "DTSTART{NY}:20240308T130000\nDURATION:P1D";
    assert_eq!(ninth("DURATION:PT24H", nominal), expected("0310T1700"));
    // A length alone, without a shift.
    let (key, _, _) = expected("0309T1900");
    assert_eq!(
        ninth("DURATION:P1D", "DURATION:PT2H"),
        (key, key, at("0309T1900"))
    );
}

/// The instances under a range in New York by the rule, and by the alternative
/// that adds the elapsed seconds between the key and the new start.
fn both_readings(
    text: &str,
    policy: Policy,
    overrides: &str,
    from: &str,
    to: &str,
    rows: &[(&str, &str, &str)],
) {
    let series = series_by(text, policy, &[overrides]);
    let page = series.overlapping(window(from, to), limits(99)).unwrap();
    let items = read(&page).0;
    let starts: Vec<_> = items.iter().map(|item| (item.0, item.1)).collect();
    let expected: Vec<_> = rows.iter().map(|row| (at(row.0), at(row.1))).collect();
    assert_eq!(starts, expected, "{text} {overrides}");
    // The first row is that of the key of the range.
    let elapsed = expected[0].1.unix_seconds() - expected[0].0.unix_seconds();
    for &(key, _, alternative) in rows {
        assert_eq!(plus(at(key), elapsed), at(alternative), "{key}");
    }
}

/// The two tables of "The shift of a range": key, start, and start by elapsed
/// seconds, which is not the rule.
#[test]
fn a_shift_keeps_the_local_time_across_a_change() {
    let noon = |day: &str, count| {
        format!(
            "DTSTART;TZID=America/New_York:2024{day}T120000\nDURATION:PT1H\n\
             RRULE:FREQ=DAILY;COUNT={count}"
        )
    };
    both_readings(
        &noon("0308", 5),
        PRE_TRANSITION,
        &range(
            "20240309T120000",
            &times("20240310T120000", "20240310T130000"),
        ),
        "0309T0000",
        "0401T0000",
        &[
            ("0309T1700", "0310T1600", "0310T1600"),
            ("0310T1600", "0311T1600", "0311T1500"),
            ("0311T1600", "0312T1600", "0312T1500"),
            ("0312T1600", "0313T1600", "0313T1500"),
        ],
    );
    both_readings(
        &noon("1101", 4),
        PRE_TRANSITION,
        &range(
            "20241102T120000",
            &times("20241103T120000", "20241103T130000"),
        ),
        "1102T0000",
        "1201T0000",
        &[
            ("1102T1600", "1103T1700", "1103T1700"),
            ("1103T1700", "1104T1700", "1104T1800"),
            ("1104T1700", "1105T1700", "1105T1800"),
        ],
    );
    // A shift of hours differs only where it carries an instance over the change.
    both_readings(
        "DTSTART;TZID=America/New_York:20240308T220000\nRRULE:FREQ=DAILY;COUNT=3",
        PRE_TRANSITION,
        &range("20240308T220000", "DTSTART{NY}:20240309T040000"),
        "0308T0000",
        "0401T0000",
        &[
            ("0309T0300", "0309T0900", "0309T0900"),
            ("0310T0300", "0310T0800", "0310T0900"),
            ("0311T0200", "0311T0800", "0311T0800"),
        ],
    );
    // The key and the new start in UTC: the shift counts in the zone all the same.
    both_readings(
        &noon("0308", 5),
        PRE_TRANSITION,
        "RECURRENCE-ID;RANGE=THISANDFUTURE:20240309T170000Z\nDTSTART:20240310T160000Z",
        "0309T0000",
        "0312T0000",
        &[
            ("0309T1700", "0310T1600", "0310T1600"),
            ("0310T1600", "0311T1600", "0311T1500"),
        ],
    );
    // DATE: a day later is the next midnight, 04:00Z after the change.
    both_readings(
        "DTSTART;VALUE=DATE:20240308\nRRULE:FREQ=DAILY;COUNT=3",
        PRE_TRANSITION,
        "RECURRENCE-ID;VALUE=DATE;RANGE=THISANDFUTURE:20240309\nDTSTART;VALUE=DATE:20240310",
        "0309T0500",
        "0401T0000",
        &[
            ("0309T0500", "0310T0500", "0310T0500"),
            ("0310T0500", "0311T0400", "0311T0500"),
        ],
    );
}

/// Starts by key under a range, from the key of the range on.
fn starts_under(text: &str, policy: Policy, lines: &str) -> Vec<(Instant, Instant)> {
    let series = series_by(text, policy, &[lines]);
    let page = series.overlapping(window("0101T0000", "1231T0000"), limits(99));
    let items = read(&page.unwrap()).0;
    items.iter().map(|item| (item.0, item.1)).collect()
}

/// "A gap or an overlap" and "The reading of a key in a gap".
#[test]
fn a_shifted_reading_in_a_gap_or_an_overlap() {
    let with = |gap, overlap| Policy {
        gap,
        overlap,
        ..PRE_TRANSITION
    };
    let daily = |start: &str, count| {
        format!("DTSTART;TZID=America/New_York:2024{start}\nRRULE:FREQ=DAILY;COUNT={count}")
    };
    let pairs = |all: &[(&str, &str)]| -> Vec<_> {
        all.iter()
            .map(|&(key, start)| (at(key), at(start)))
            .collect()
    };
    let march = daily("0308T013000", 4);
    let half_past_two = range("20240309T013000", "DTSTART{NY}:20240309T023000");
    for gap in [Gap::ShiftForward, Gap::Skip, Gap::Error] {
        assert_eq!(
            starts_under(&march, with(gap, Overlap::Earlier), &half_past_two),
            pairs(&[
                ("0308T0630", "0308T0630"),
                ("0309T0630", "0309T0730"),
                ("0310T0630", "0310T0730"),
                ("0311T0530", "0311T0630"),
            ])
        );
    }
    let november = daily("1101T003000", 3);
    let half_past_one = range("20241102T003000", "DTSTART{NY}:20241102T013000");
    for (overlap, third) in [
        (Overlap::Earlier, "1103T0530"),
        (Overlap::Later, "1103T0630"),
        (Overlap::Both, "1103T0530"),
        (Overlap::Error, "1103T0530"),
    ] {
        assert_eq!(
            starts_under(&november, with(Gap::ShiftForward, overlap), &half_past_one),
            pairs(&[
                ("1101T0430", "1101T0430"),
                ("1102T0430", "1102T0530"),
                ("1103T0430", third),
            ])
        );
    }
    // Both passes move to one start, and stay two items.
    let both = with(Gap::ShiftForward, Overlap::Both);
    let later = range("20241102T013000", "DTSTART{NY}:20241102T023000");
    assert_eq!(
        starts_under(&daily("1101T013000", 3), both, &later),
        pairs(&[
            ("1101T0530", "1101T0530"),
            ("1102T0530", "1102T0630"),
            ("1103T0530", "1103T0730"),
            ("1103T0630", "1103T0730"),
        ])
    );
    // Without a shift nothing is resolved again: the second pass stays.
    let longer = range("20241102T013000", "DTEND{NY}:20241102T033000");
    let series = series_by(&daily("1102T013000", 2), both, &[&longer]);
    has(
        &series,
        "1101T0000",
        "1201T0000",
        &[
            ("1102T0530", "1102T0530", "1102T0730"),
            ("1103T0530", "1103T0530", "1103T0730"),
            ("1103T0630", "1103T0630", "1103T0830"),
        ],
    );
    // The key 02:30 in the gap reads 03:30, so the shift is 30 minutes.
    let key = range("20240310T023000", "DTSTART{NY}:20240310T040000");
    assert_eq!(
        starts_under(&daily("0309T023000", 3), PRE_TRANSITION, &key),
        pairs(&[
            ("0309T0730", "0309T0730"),
            ("0310T0730", "0310T0800"),
            ("0311T0630", "0311T0700"),
        ])
    );
    // So does the new start 02:30, and the shift from 01:30 is two hours.
    let start = range("20240310T013000", "DTSTART{NY}:20240310T023000");
    assert_eq!(
        starts_under(&daily("0309T013000", 3), PRE_TRANSITION, &start),
        pairs(&[
            ("0309T0630", "0309T0630"),
            ("0310T0630", "0310T0730"),
            ("0311T0530", "0311T0730"),
        ])
    );
}

/// "Outside the supported years".
#[test]
fn a_start_shifted_past_the_supported_years_does_not_occur() {
    let text = "DTSTART:99991229T230000Z\nRRULE:FREQ=DAILY";
    let moved = "RECURRENCE-ID;RANGE=THISANDFUTURE:99991230T230000Z\nDTSTART:99991231T010000Z";
    let series = series_by(text, PRE_TRANSITION, &[moved]);
    let next = |t| series.next(at(t), 1_000);
    let last = at("99991231T010000Z");
    assert_eq!(
        next("99991229T000000Z"),
        Ok(Next::At(at("99991229T230000Z")))
    );
    assert_eq!(next("99991229T230000Z"), Ok(Next::At(last)));
    assert_eq!(next("99991231T010000Z"), Ok(Next::Exhausted));
    // The instant decides, and not the label in the year 10000.
    let zone = Zone::new("Fixed", "v", 14 * 3600, &[]).unwrap();
    let text = "DTSTART;TZID=Fixed:99991230T050000\nRRULE:FREQ=DAILY";
    let plan = Schedule::parse(text).unwrap();
    let plan = plan.compile_in(zone.clone(), PRE_TRANSITION).unwrap();
    let moved = "RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Fixed:99991230T050000\n\
                 DTSTART;TZID=Fixed:99991231T050000";
    let series = build(Series::builder(plan), &[moved]).unwrap();
    has(
        &series,
        "99991201T000000Z",
        "99991231T235959Z",
        &[
            ("99991229T150000Z", "99991230T150000Z", "99991230T150000Z"),
            ("99991230T150000Z", "99991231T150000Z", "99991231T150000Z"),
        ],
    );
    // Dates too, whose last start is the midnight of January 1.
    let plan = Schedule::parse("DTSTART;VALUE=DATE:99991229\nRRULE:FREQ=DAILY").unwrap();
    let plan = plan.compile_in(zone, PRE_TRANSITION).unwrap();
    let moved = "RECURRENCE-ID;VALUE=DATE;RANGE=THISANDFUTURE:99991230\n\
                 DTSTART;VALUE=DATE:99991231";
    let series = build(Series::builder(plan), &[moved]).unwrap();
    assert_eq!(
        series.next(at("99991230T100000Z"), 1_000),
        Ok(Next::At(at("99991231T100000Z")))
    );
    assert_eq!(
        series.next(at("99991231T100000Z"), 1_000),
        Ok(Next::Exhausted)
    );
}
/// The bounds of the search are clamped to the supported instants.
#[test]
fn a_range_shifted_to_the_first_second() {
    let text = "DTSTART:00010103T000000Z\nRRULE:FREQ=DAILY;COUNT=3";
    let moved = "RECURRENCE-ID;RANGE=THISANDFUTURE:00010103T000000Z\nDTSTART:00010101T000000Z";
    let series = series_by(text, PRE_TRANSITION, &[moved]);
    let page = series.between(at("00010101T000000Z")..at("00010201T000000Z"), limits(9));
    let starts = ["00010101T000000Z", "00010102T000000Z", "00010103T000000Z"];
    assert_eq!(page.unwrap().items, starts.map(at));
}

/// The shift of a year: the window has nothing of the plan near it.
#[test]
fn a_range_reaches_a_window_far_from_its_instances() {
    let year = range(
        "20240605T120000",
        &times("20250605T120000", "20250605T130000"),
    );
    let series = june(&[&year]);
    // The zone of these tests stays at -05:00 in 2023 and 2025.
    let day = |n| at(&format!("202506{n}T170000Z"));
    let item = |key: &str, n| (at(key), day(n), plus(day(n), HOUR));
    let page = series
        .overlapping(day("07")..plus(day("07"), 1), limits(9))
        .unwrap();
    assert_eq!(read(&page).0, [item("0607T1600", "07")]);
    has(&series, "0605T0000", "0701T0000", &[]);
    assert_eq!(series.next(at("0604T1600"), 100), Ok(Next::At(day("05"))));
    // Back by a year, and in the order of the new starts.
    let back = range(
        "20240605T120000",
        &times("20230605T120000", "20230605T130000"),
    );
    let series = june(&[&back]);
    let first = at("20230605T170000Z");
    assert_eq!(
        series.next(at("20230101T000000Z"), 100),
        Ok(Next::At(first))
    );
    let third = at("20230607T170000Z");
    assert_eq!(series.next(third, 100), Ok(Next::At(at("0603T1600"))));
}

/// "Series examples".
fn the_example() -> Series {
    let text = "DTSTART;TZID=America/New_York:20240308T120000\n\
                DTEND;TZID=America/New_York:20240308T130000\nRRULE:FREQ=DAILY;COUNT=6";
    let single = |key: &str, lines: String| format!("RECURRENCE-ID{{NY}}:{key}\n{lines}");
    let a = single(
        "20240309T120000",
        times("20240312T120000", "20240312T140000"),
    );
    let b = single("20240310T120000", "STATUS:CANCELLED".into());
    let c = range(
        "20240311T120000",
        &times("20240311T130000", "20240311T133000"),
    );
    let d = single("20240320T120000", "DTSTART{NY}:20240312T130000".into());
    series_by(text, PRE_TRANSITION, &[&a, &b, &c, &d])
}
#[test]
fn the_series_of_the_contract() {
    let series = the_example();
    let items = [
        ("0308T1700", "0308T1700", "0308T1800"),
        ("0311T1600", "0311T1700", "0311T1730"),
        ("0309T1700", "0312T1600", "0312T1800"),
        ("0312T1600", "0312T1700", "0312T1730"),
        ("0320T1600", "0312T1700", "0312T1700"),
        ("0313T1600", "0313T1700", "0313T1730"),
    ];
    has(&series, "0301T0000", "0401T0000", &items);
    has(&series, "0309T0000", "0311T0000", &[]);
    has(&series, "0312T1700", "0312T1701", &items[2..5]);
    let minute = window("0312T1700", "0312T1701");
    let page = series.overlapping(minute.clone(), limits(2)).unwrap();
    let more = (at("0312T1700"), at("0312T1600"));
    assert_eq!((page.items().len(), page.more()), (2, Some(more)));
    let page = series.resume_overlapping(minute, more, limits(2)).unwrap();
    assert_eq!(read(&page).0.len(), 1);
    assert_eq!(page.items()[0].key(), at("0320T1600"));
    has(&series, "0312T1715", "0312T1720", &items[2..4]);
    has(&series, "0312T1730", "0312T1800", &items[2..3]);
    has(&series, "0312T1600", "0312T1700", &items[2..3]);
    let starts = series.between(window("0312T0000", "0313T0000"), limits(9));
    assert_eq!(starts.unwrap().items, ["0312T1600", "0312T1700"].map(at));
    for (t, is) in [
        ("0309T1700", false),
        ("0311T1600", false),
        ("0312T1600", true),
    ] {
        assert_eq!(series.matches(at(t), 1_000), Ok(is), "{t}");
    }
    let next = |t| series.next(at(t), 1_000);
    assert_eq!(next("0308T1700"), Ok(Next::At(at("0311T1700"))));
    assert_eq!(next("0313T1700"), Ok(Next::Exhausted));
    assert_eq!(series.unmatched(1_000), Ok(vec![at("0320T1600")]));
    let set = RecurrenceSet::new().include(series);
    let page = set.overlapping(window("0312T1715", "0312T1720"), limits(9));
    let of = |start, end| (at(start), at(start), at(end));
    let latest = vec![of("0312T1600", "0312T1800"), of("0312T1700", "0312T1730")];
    assert_eq!(read(&page.unwrap()), (latest, None));
}

/// Daily at 02:30 from March 8 under a policy, with the range March 9 -> 14:00-14:30.
fn moved_from_the_gap(policy: Policy, rule: &str) -> Series {
    let text = format!("DTSTART;TZID=America/New_York:20240308T023000\nRRULE:FREQ=DAILY{rule}");
    let lines = times("20240309T140000", "20240309T143000");
    series_by(&text, policy, &[&range("20240309T023000", &lines)])
}

/// The examples of "Errors on a series" and "The search before the window".
#[test]
fn a_missing_time_under_a_range() {
    let missing = Error::MissingTime;
    let series = moved_from_the_gap(REJECT, "");
    let page = |series: &Series, from, to| {
        let page = series.overlapping(window(from, to), limits(9));
        page.map(|page| read(&page).0)
    };
    assert_eq!(
        page(&series, "0310T1700", "0310T2000"),
        Err(missing.clone())
    );
    let item = |k, s, e| (at(k), at(s), at(e));
    let twentieth = vec![item("0320T0630", "0320T1800", "0320T1830")];
    assert_eq!(page(&series, "0320T1700", "0320T2000"), Ok(twentieth));
    let counted = moved_from_the_gap(REJECT, ";COUNT=20");
    assert_eq!(
        page(&counted, "0320T1700", "0320T2000"),
        Err(missing.clone())
    );
    // The item of the range ends the search of no other source.
    let next = |t: &str| series.next(at(t), 1_000);
    assert_eq!(next("0308T0730"), Err(missing.clone()));
    assert_eq!(series.matches(at("0309T1900"), 1_000), Ok(true));
    let own = vec![item("0309T0730", "0309T1900", "0309T1930")];
    assert_eq!(page(&series, "0309T1900", "0309T1901"), Ok(own));
    let skipped = moved_from_the_gap(SKIP, "");
    let found = skipped.next(at("0308T0730"), 1_000);
    assert_eq!(found, Ok(Next::At(at("0309T1900"))));
    // The search begins with the cursor.
    assert_eq!(next("0310T1959"), Err(missing.clone()));
    assert_eq!(next("20240310T195959Z"), Err(missing.clone()));
    assert_eq!(next("0310T2000"), Ok(Next::At(at("0311T1800"))));
    // A set stops at its lookahead, and each member at its next start after it.
    let other = plan_by("DTSTART:20240309T200000Z", REJECT);
    let set = RecurrenceSet::new().include(series).include(other);
    let got = set.overlapping(window("0309T1800", "0312T0000"), limits(1));
    assert_eq!(got, Err(missing));
}

/// "Errors on a series": the lookahead is found as if no label were rejected, also when
/// an item behind the rejected label of one source ends the interval of another.
#[test]
fn a_lookahead_behind_a_rejected_label() {
    // 01:30 on March 10 is 06:30Z, and the missing 02:30 comes after it.
    let text = "DTSTART;TZID=America/New_York:20240309T003000\n\
                RRULE:FREQ=DAILY;BYHOUR=0,1,2;BYMINUTE=30";
    // November 3 at 02:30 moves to March 10 at 01:15, 06:15Z. 01:30 is repeated before it.
    let moved = range("20241102T023000", "DTSTART{NY}:20240309T011500");
    let series = series_by(text, REJECT, &[&moved]);
    let page = window("0310T0600", "0311T0000");
    let repeated = Error::RepeatedTime;
    let starts = |size| series.between(page.clone(), limits(size)).map(|_| ());
    let items = |size| series.overlapping(page.clone(), limits(size)).map(|_| ());
    assert_eq!(starts(1), Err(repeated.clone()));
    assert_eq!(items(1), Err(repeated.clone()));
    // Without a lookahead both labels count.
    assert_eq!(starts(9), Err(Error::MissingTime));
    assert_eq!(items(9), Err(Error::MissingTime));
    let set = RecurrenceSet::new().include(series.clone());
    let page = set.between(page.clone(), limits(1)).map(|_| ());
    assert_eq!(page, Err(repeated));
}

/// "Decisions on overrides", 10: two items with one start are one in a set, "with the
/// latest end". Here a range has one of them, and the other comes first with a later end.
#[test]
fn equal_starts_under_a_range_in_a_set() {
    let text = "DTSTART:20240101T090000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=6";
    // January 4 at 09:00 moves by three hours, to 12:00 for an hour.
    let later = "RECURRENCE-ID;RANGE=THISANDFUTURE:20240103T090000Z\n\
                 DTSTART:20240103T120000Z\nDURATION:PT1H";
    let long = "RECURRENCE-ID:20240102T090000Z\nDTSTART:20240104T120000Z\nDURATION:PT5H";
    let plan = Schedule::parse(text).unwrap().compile().unwrap();
    let series = build(Series::builder(plan), &[later, long]).unwrap();
    let day = window("0104T0000", "0105T0000");
    let ends = |page: Spans| -> Vec<_> {
        let items = page.items().iter();
        items.map(|item| (item.start(), item.end())).collect()
    };
    let noon = at("0104T1200");
    let both = ends(series.overlapping(day.clone(), limits(9)).unwrap());
    assert_eq!(both, [(noon, at("0104T1700")), (noon, at("0104T1300"))]);
    let set = RecurrenceSet::new().include(series);
    let one = ends(set.overlapping(day, limits(9)).unwrap());
    assert_eq!(one, [(noon, at("0104T1700"))]);
}

/// "Errors on a series": T is the start "of the first item whose end cannot be reported".
/// That is March 7, and the next item under the range is that of March 8. So the interval
/// of the range ends before the missing 02:30 of March 10.
#[test]
fn a_label_behind_an_end_that_cannot_be_reported() {
    let policy = Policy {
        gap: Gap::Error,
        ..PRE_TRANSITION
    };
    let text = "DTSTART;TZID=America/New_York:20240305T023000\nDURATION:PT1H\n\
                RRULE:FREQ=DAILY;COUNT=10";
    let later = range(
        "20240306T023000",
        "DTSTART{NY}:20240306T023000\nDURATION:PT2H",
    );
    // 3,000,000 days are more than 8,213 years.
    let long = "RECURRENCE-ID{NY}:20240307T023000\nDTSTART{NY}:20240307T023000\n\
                DURATION:P3000000D";
    let page = window("0305T0000", "0314T0000");
    let ask = |overrides: &[&str]| {
        let series = series_by(text, policy, overrides);
        series.overlapping(page.clone(), limits(20)).map(|_| ())
    };
    assert_eq!(ask(&[&later, long]), Err(Error::OutOfRange));
    // Without that end T is the end of the window, and the label counts.
    assert_eq!(ask(&[&later]), Err(Error::MissingTime));
}

/// "The search before the window": the interval of a range reaches 2W further than the
/// last second that is left after the cursor, and holds the missing 02:30 of March 10.
#[test]
fn a_cursor_in_the_last_second_under_a_range() {
    let series = moved_from_the_gap(REJECT, "");
    let page = window("0310T1700", "0310T1900");
    let resume = |last| {
        let page = series.resume(page.clone(), last, limits(9));
        page.map(|page| page.items)
    };
    assert_eq!(resume(plus(page.end, -1)), Err(Error::MissingTime));
    let quiet = moved_from_the_gap(SKIP, "");
    let found = quiet.resume(page.clone(), plus(page.end, -1), limits(9));
    assert_eq!(found.unwrap().items, []);
}

/// "The length of a member": date(s) is the latest date whose midnight resolves to s.
/// June 6 is missing and June 7 is repeated, and R sends both to June 6 at 01:00Z.
#[test]
fn a_date_whose_next_midnight_has_the_same_instant() {
    let change = |t, offset| Transition { at: at(t), offset };
    let changes = [change("0605T0200", 82_800), change("0607T0200", -86_399)];
    let zone = Zone::new("Jumps", "v", -3_600, &changes).unwrap();
    let text = "DTSTART;VALUE=DATE:20240604\nRRULE:FREQ=WEEKLY;COUNT=3";
    for overlap in [Overlap::Skip, Overlap::Error] {
        let gap = Gap::Skip;
        let policy = Policy {
            gap,
            overlap,
            ..PRE_TRANSITION
        };
        let built = |parameter: &str| {
            let plan = Schedule::parse(text).unwrap();
            let plan = plan.compile_in(zone.clone(), policy).unwrap();
            let moved = format!(
                "RECURRENCE-ID;VALUE=DATE{parameter}:20240604\n\
                 DTSTART;VALUE=DATE:20240606\nDURATION:P1D"
            );
            build(Series::builder(plan), &[&moved]).unwrap()
        };
        let first = ("0604T0100", "0606T0100", "0607T0100");
        let single = built("");
        has(&single, "0601T0000", "0610T0000", &[first]);
        let day = |k, s, e| {
            let second = |day: &str| format!("2024{day}T235959Z");
            (second(k), second(s), second(e))
        };
        let (second, third) = (day("0611", "0614", "0615"), day("0618", "0621", "0622"));
        let under = built(";RANGE=THISANDFUTURE");
        let items = [
            first,
            (&*second.0, &*second.1, &*second.2),
            (&*third.0, &*third.1, &*third.2),
        ];
        has(&under, "0601T0000", "0701T0000", &items);
    }
}

/// The end of a DATE that a shift puts on a missing midnight counts from that date. The
/// zone has the change of Beirut in 2024.
#[test]
fn a_shifted_date_on_a_missing_midnight() {
    let change = Transition {
        at: at("0330T2200"),
        offset: 3 * HOUR as i32,
    };
    let zone = Zone::new("Beirut", "v", 2 * HOUR as i32, &[change]).unwrap();
    let plan = Schedule::parse("DTSTART;VALUE=DATE:20240328\nRRULE:FREQ=DAILY").unwrap();
    let plan = plan.compile_in(zone, SKIP).unwrap();
    let moved = "RECURRENCE-ID;VALUE=DATE;RANGE=THISANDFUTURE:20240328\n\
                 DTSTART;VALUE=DATE:20240329\nDURATION:P1D";
    let series = build(Series::builder(plan), &[moved]).unwrap();
    has(
        &series,
        "0329T2300",
        "0402T0000",
        &[
            ("0328T2200", "0329T2200", "0330T2200"),
            ("0329T2200", "0330T2200", "0331T2100"),
            // March 31 is no instance.
            ("0331T2100", "0401T2100", "0402T2100"),
        ],
    );
}

/// The search of the master ends before the key of the first range, and that of a
/// range before the key of the next.
#[test]
fn a_search_ends_at_the_next_range() {
    let cancelled = range("20240309T023000", "STATUS:CANCELLED");
    let series = series_by(HALF_PAST_TWO, REJECT, &[&cancelled]);
    let eighth = ("0308T0730", "0308T0730", "0308T0730");
    has(&series, "0308T0000", "0312T0000", &[eighth]);
    let text = "DTSTART;TZID=America/New_York:20240309T001000\n\
                RRULE:FREQ=DAILY;BYHOUR=0,2;BYMINUTE=10,50";
    let first = range("20240309T001000", "DTSTART{NY}:20240309T001500");
    let second = "RECURRENCE-ID;RANGE=THISANDFUTURE:20240310T060000Z\nSTATUS:CANCELLED";
    let after = |overrides: &[&str]| {
        let series = series_by(text, REJECT, overrides);
        series.next(at("0310T0554"), 1_000)
    };
    assert_eq!(after(&[&first, second]), Ok(Next::At(at("0310T0555"))));
    assert_eq!(after(&[&first]), Err(Error::MissingTime));
}

/// Two sources that fail: the fault has the order of the members of a set. The
/// instances under the second range are searched on November 3 and meet the repeated
/// 01:30. Those under the first are searched 238 days earlier and meet the missing
/// 02:30 of March 10.
#[test]
fn the_fault_of_several_sources_has_the_order_of_a_set() {
    let text = "DTSTART;TZID=America/New_York:20240309T013000\n\
                RRULE:FREQ=DAILY;BYHOUR=1,2;BYMINUTE=30";
    let far = range("20240309T013000", "DTSTART{NY}:20241102T013000");
    let back = range("20241001T013000", "DTSTART{NY}:20241001T013000");
    let got = series_by(text, REJECT, &[&far, &back])
        .between(window("1103T0000", "1104T0000"), limits(99))
        .map(|page| page.items);
    assert_eq!(got, Err(Error::MissingTime));
    let near = series_by(text, REJECT, &[&back]);
    let got = near.between(window("1103T0000", "1104T0000"), limits(99));
    assert_eq!(got.map(|page| page.items), Err(Error::RepeatedTime));
}

/// The end of an instance under a range cannot be reported: `OutOfRange`, unless it is
/// the lookahead, or a rejected label comes before it. The zone changes from 0 to
/// +01:00 at 01:00 on December 30, 9999, so 01:30 is missing there.
#[test]
fn an_end_under_a_range_past_the_last_second() {
    let change = Transition {
        at: at("99991230T010000Z"),
        offset: 3600,
    };
    let zone = Zone::new("Late", "v", 0, &[change]).unwrap();
    let schedule = Schedule::parse("DTSTART;TZID=Late:99991226T013000\nRRULE:FREQ=DAILY").unwrap();
    let get = |policy, lines: &str, items| {
        let plan = schedule.compile_in(zone.clone(), policy).unwrap();
        let range = "RECURRENCE-ID;RANGE=THISANDFUTURE:99991227T013000Z\n\
                     DTSTART:99991227T233000Z\nDURATION:";
        let single = "RECURRENCE-ID:99991228T013000Z\nDTSTART:99991231T050000Z\nDURATION:P9D";
        let series = build(
            Series::builder(plan),
            &[&format!("{range}{lines}"), single][..if lines == "P3D" { 1 } else { 2 }],
        );
        let all = at("99991226T000000Z")..at("99991231T235959Z");
        let page = series.unwrap().overlapping(all, limits(items));
        page.map(|page| page.items().len())
    };
    // The instance of December 29 ends on January 1. The missing 01:30 is after it.
    assert_eq!(get(REJECT, "P3D", 3), Ok(3));
    assert_eq!(get(REJECT, "P3D", 4), Err(Error::OutOfRange));
    // The single override of December 31 ends in the year 10000. Before that the search
    // under the range meets 01:30. It has two items, and the plan has one.
    assert_eq!(get(REJECT, "PT1H", 2), Ok(2));
    assert_eq!(get(REJECT, "PT1H", 3), Err(Error::MissingTime));
    assert_eq!(get(REJECT, "PT1H", 4), Err(Error::MissingTime));
    assert_eq!(get(SKIP, "PT1H", 3), Ok(3));
    assert_eq!(get(SKIP, "PT1H", 4), Err(Error::OutOfRange));
}

/// "Periods in a series": the length of a range replaces that of a period. A range
/// with no time of its own has the lengths of the plan, those of periods included.
#[test]
fn a_range_and_the_periods_of_its_plan() {
    let text = format!("{JUNE}\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T180000/PT2H");
    let keyed = |lines: &str| {
        let series = series_by(&text, PRE_TRANSITION, &[&range("20240604T120000", lines)]);
        let page = series.overlapping(window("0604T2000", "0605T0000"), limits(9));
        read(&page.unwrap()).0
    };
    let half = keyed(&times("20240604T130000", "20240604T133000"));
    let item = |k, s, e| vec![(at(k), at(s), at(e))];
    assert_eq!(half, item("0604T2200", "0604T2300", "0604T2330"));
    assert_eq!(keyed(""), item("0604T2200", "0604T2200", "0605T0000"));
    let shorter = keyed("DURATION:PT30M");
    assert_eq!(shorter, item("0604T2200", "0604T2200", "0604T2230"));

    // June 5 at 12:00 moves to 18:00, where a period without a shift starts.
    let text = format!("{JUNE}\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240605T180000/PT2H");
    let lines = times("20240604T180000", "20240604T183000");
    let series = series_by(&text, PRE_TRANSITION, &[&range("20240604T120000", &lines)]);
    let fifth = ("0605T1600", "0605T2200", "0605T2230");
    has(&series, "0605T1200", "0606T0000", &[fifth]);
}

/// A rejected label after the first item that a source has at or after the lookahead
/// fails no query, also if the search met it before another source gave the lookahead.
#[test]
fn a_missing_time_behind_the_lookahead() {
    // Before the range: March 7, 8 and 9 at 02:30, 07:30Z. March 10 is missing.
    let text = "DTSTART;TZID=America/New_York:20240307T023000\nRRULE:FREQ=DAILY";
    // March 12 -> March 7 at 03:00, 08:00Z, so March 13 -> March 8 at 08:00Z.
    let earlier = range("20240312T023000", "DTSTART{NY}:20240307T030000");
    let series = series_by(text, REJECT, &[&earlier]);
    let page = |size| series.overlapping(window("0307T0000", "0315T0000"), limits(size));
    let item = |k, s| (at(k), at(s), at(s));
    let first = [
        item("0307T0730", "0307T0730"),
        item("0312T0630", "0307T0800"),
        item("0308T0730", "0308T0730"),
        item("0313T0630", "0308T0800"),
    ];
    // The lookahead is March 8 at 08:00Z, and the master has March 9 after it.
    let (items, more) = read(&page(3).unwrap());
    assert_eq!(items, first[..3]);
    assert_eq!(more, Some((first[2].1, first[2].0)));
    // With March 9 as the lookahead the master still has an item there.
    assert_eq!(read(&page(4).unwrap()).0, first);
    // With March 9 at 08:00Z it has none before the missing time.
    assert_eq!(page(5), Err(Error::MissingTime));
}

/// A page of the window's last second, and cursors before and at its end.
#[test]
fn cursors_under_a_range() {
    let series = june(&[&one_hour_later()]);
    let days = window("0605T0000", "0607T0000");
    let after = |last: (Instant, Instant)| {
        let page = series.resume_overlapping(days.clone(), last, limits(9));
        page.map(|page| {
            page.items()
                .iter()
                .map(|item| item.key())
                .collect::<Vec<_>>()
        })
    };
    let (fifth, sixth) = (at("0605T1600"), at("0606T1600"));
    let start = plus(fifth, HOUR);
    assert_eq!(after((start, fifth)), Ok(vec![sixth]));
    assert_eq!(after((start, plus(fifth, -1))), Ok(vec![fifth, sixth]));
    assert_eq!(after((start, plus(start, 9))), Ok(vec![sixth]));
    // At the start under the range, with a key before and after its own.
    let start = plus(sixth, HOUR);
    assert_eq!(after((start, plus(sixth, -1))), Ok(vec![sixth]));
    assert_eq!(after((start, sixth)), Ok(vec![]));
    let refused = Err(Error::Invalid(Reason::Cursor));
    assert_eq!(after((days.end, sixth)), refused);
    assert_eq!(after((plus(days.end, -1), sixth)), Ok(vec![]));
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

/// A series with ranges as its definition has it: "The items of a series" and
/// "Errors on a series", with offsets and dates worked out here.
#[cfg_attr(not(feature = "iana"), allow(dead_code))]
struct Ranged {
    text: String,
    schedule: Schedule,
    texts: Vec<String>,
    series: Series,
    /// The plan with its errors, and its instances without them.
    plan: Plan,
    starts: Vec<Instant>,
    policy: Policy,
    date: bool,
    counted: bool,
    /// By key, one of each: whether it is a range, and its start and length, unless
    /// it is cancelled.
    overrides: Vec<Given>,
}
type Given = (Instant, bool, Option<(Instant, Lasts)>);
/// Days and seconds.
type Lasts = (i64, i64);

const DAY: i64 = 86_400;
/// March 10 07:00Z and November 3 06:00Z.
fn offset(t: i64) -> i64 {
    let summer = at("0310T0700").unix_seconds()..at("1103T0600").unix_seconds();
    if summer.contains(&t) {
        -4 * HOUR
    } else {
        -5 * HOUR
    }
}
/// R of the profile, for a label as if it were in UTC.
fn resolved(label: i64, policy: Policy) -> i64 {
    let hits: Vec<_> = [4, 5]
        .map(|hours| label + hours * HOUR)
        .into_iter()
        .filter(|&t| t + offset(t) == label)
        .collect();
    match (&hits[..], policy.overlap) {
        // Missing on March 10: the offset before the gap.
        ([], _) => label + 5 * HOUR,
        (&[_, later], Overlap::Later) => later,
        (&[first, ..], _) => first,
    }
}

impl Ranged {
    /// The clock reading, or the midnight of the date. No midnight is missing or
    /// repeated here.
    fn label(&self, t: Instant) -> i64 {
        let t = t.unix_seconds();
        t + offset(t)
    }
    fn end(&self, t: Instant, (days, seconds): Lasts) -> Instant {
        let end = match days {
            0 => t.unix_seconds(),
            _ => resolved(self.label(t) + days * DAY, self.policy),
        };
        Instant::from_unix(end.max(t.unix_seconds()) + seconds).unwrap()
    }
    /// Each source: the keys that it is between, the shift, W, N + V, and its items.
    fn sources(&self, own: Lasts) -> Vec<Part> {
        let mut parts = vec![Part::new(-1, 0, own)];
        for &(key, range, new) in &self.overrides {
            if range {
                parts.last_mut().unwrap().until = key.unix_seconds();
                let shift = new.map(|(start, _)| self.label(start) - self.label(key));
                let length = new.map_or((0, 0), |(_, length)| length);
                let mut part = Part::new(key.unix_seconds(), shift.unwrap_or(0), length);
                part.cancelled = new.is_none();
                parts.push(part);
            }
        }
        for part in &mut parts {
            for &t in &self.starts {
                let replaced = self.overrides.iter().any(|item| item.0 == t);
                let inside = part.after < t.unix_seconds() && t.unix_seconds() < part.until;
                if part.cancelled || replaced || !inside {
                    continue;
                }
                let start = match part.shift {
                    0 => t,
                    shift => {
                        let start = resolved(self.label(t) + shift, self.policy);
                        Instant::from_unix(start).unwrap()
                    }
                };
                part.items.push((t, start, self.end(start, part.length)));
            }
            part.items.sort_by_key(|&(key, start, _)| (start, key));
        }
        parts.retain(|part| !part.cancelled);
        parts
    }
    fn own(&self) -> Vec<Item> {
        let live = self.overrides.iter();
        live.filter_map(|&(key, _, new)| new.map(|(s, n)| (key, s, self.end(s, n))))
            .collect()
    }
}
#[derive(Debug)]
struct Part {
    after: i64,
    until: i64,
    cancelled: bool,
    shift: i64,
    length: Lasts,
    items: Vec<Item>,
}
impl Part {
    fn new(after: i64, shift: i64, length: Lasts) -> Self {
        Self {
            after,
            until: i64::MAX,
            cancelled: false,
            shift,
            length,
            items: vec![],
        }
    }
    fn width(&self) -> i64 {
        if self.shift == 0 {
            0
        } else {
            HOUR
        }
    }
    fn reach(&self) -> i64 {
        let (days, seconds) = self.length;
        days * DAY + seconds + if days == 0 { 0 } else { HOUR }
    }
}

/// A series with some ranges among its overrides.
fn ranged(draw: &mut Draw, policy: Policy) -> Option<(Ranged, Lasts)> {
    let date = draw.below(5) == 0;
    let rule = draw.pick(&[
        "FREQ=HOURLY;INTERVAL=7",
        "FREQ=HOURLY;BYMINUTE=0,30;BYHOUR=1,2,3,4",
        "FREQ=DAILY;BYHOUR=1,2,3;BYMINUTE=10,30",
        "FREQ=DAILY;COUNT=25",
        "FREQ=WEEKLY;BYDAY=TU,SU;BYHOUR=2",
        "FREQ=HOURLY;COUNT=500",
        "FREQ=DAILY",
    ]);
    let (own, length) = draw.pick(&[
        ((0, 0), ""),
        ((0, 3000), "\nDURATION:PT50M"),
        ((1, 25_200), "\nDURATION:P1DT7H"),
    ]);
    // The plan begins on February 20 or October 15.
    let month = draw.pick(&["0220", "1015"]);
    let (text, own) = if date {
        let days = draw.pick(&[1, 3]);
        let rule = draw.pick(&["", ";COUNT=30", ";INTERVAL=2"]);
        let text =
            format!("DTSTART;VALUE=DATE:2024{month}\nDURATION:P{days}D\nRRULE:FREQ=DAILY{rule}");
        (text, (days, 0))
    } else {
        let dates = draw.pick(&[
            "",
            "RDATE{TZID}:20240309T121500,20240310T033000,20241103T123000",
        ]);
        let text = format!("DTSTART{{TZID}}:2024{month}T023000{length}\nRRULE:{rule}\n{dates}");
        (text.replace("{TZID}", TZID), own)
    };
    let schedule = Schedule::parse(&text).ok()?;
    let compile = |policy| schedule.compile_in(new_york(), policy).ok();
    let (plan, quiet) = (compile(policy)?, compile(silent(policy))?);
    let first = plus(at(&format!("{month}T0000")), 0);
    let span = first..plus(first, 90 * DAY);
    let starts = quiet.between(span, limits(9_999)).unwrap().items;
    let mut overrides: Vec<Given> = vec![];
    let mut texts = vec![];
    let name = if date { ";VALUE=DATE" } else { "" };
    let write = |t: Instant| match date {
        false => t.to_string(),
        true => plus(t, -5 * HOUR + HOUR).to_string()[..8].to_owned(),
    };
    let near: Vec<_> = starts
        .iter()
        .filter(|t| **t < plus(first, 35 * DAY))
        .copied()
        .collect();
    for _ in 0..draw.pick(&[1, 2, 5, 12]) {
        let off = if date {
            0
        } else {
            draw.pick(&[0, 0, 0, 1, -600])
        };
        let key = plus(draw.pick(&near), off);
        if overrides.iter().any(|item| item.0 == key) {
            continue;
        }
        let range = draw.below(3) > 0;
        let mut text = format!(
            "RECURRENCE-ID{}{name}:{}",
            if range { ";RANGE=THISANDFUTURE" } else { "" },
            write(key)
        );
        let new = match draw.below(7) {
            0 => None,
            1 => Some((key, own)),
            _ => {
                let start = match draw.below(4) {
                    0 => draw.pick(&near),
                    1 if !date => plus(key, draw.pick(&[-HOUR, 1800, HOUR, 5400, 23 * HOUR])),
                    _ if date => draw.pick(&near),
                    _ => plus(key, draw.below(30 * DAY as u64) as i64 - 15 * DAY),
                };
                let length = if date {
                    (draw.pick(&[1, 2, 9]), 0)
                } else {
                    draw.pick(&[(0, 0), (0, 60), (0, 90_000), (1, 0), (2, 3600)])
                };
                text += &format!("\nDTSTART{name}:{}", write(start));
                match length {
                    (0, 0) => (),
                    (days, 0) => text += &format!("\nDURATION:P{days}D"),
                    (days, seconds) => text += &format!("\nDURATION:P{days}DT{seconds}S"),
                }
                Some((start, length))
            }
        };
        if new.is_none() {
            text += "\nSTATUS:CANCELLED";
        }
        overrides.push((key, range, new));
        texts.push(text);
    }
    overrides.sort_by_key(|item| item.0);
    let builder = Series::builder(plan.clone());
    let series = texts.iter().fold(builder, |b, t| b.with_override(t));
    let text = format!("{text} {policy:?} {texts:#?}");
    let series = series.build().expect(&text);
    let counted = text.contains("COUNT");
    let ranged = Ranged {
        text,
        schedule,
        texts,
        series,
        plan,
        starts,
        policy,
        date,
        counted,
        overrides,
    };
    Some((ranged, own))
}
/// The policy without its errors. A shifted start and an end follow the same rule.
fn silent(policy: Policy) -> Policy {
    Policy {
        gap: if policy.gap == Gap::Error {
            Gap::Skip
        } else {
            policy.gap
        },
        overlap: match policy.overlap {
            Overlap::Error => Overlap::Skip,
            overlap => overlap,
        },
        ..policy
    }
}

/// Every query on a series with ranges gives the items of the definition, and fails
/// exactly when `between` on the plan fails over one of the intervals of "Errors on a
/// series". So pages join too.
#[test]
fn queries_with_ranges_equal_the_definition() {
    let mut draw = Draw(198);
    let (mut failed, mut passed, mut shifted, mut dates) = (0, 0, 0, 0);
    for round in 0..400 {
        let policy = draw.pick(&[
            PRE_TRANSITION,
            LITERAL_CLOCK,
            SKIP,
            REJECT,
            REJECT,
            PRE_TRANSITION.elapsed(),
            Policy {
                overlap: Overlap::Later,
                gap: Gap::Error,
                ..PRE_TRANSITION
            },
        ]);
        let Some((of, own)) = ranged(&mut draw, policy) else {
            continue;
        };
        dates += usize::from(of.date);
        let case = format!("{round}: {}", of.text);
        let parts = of.sources(own);
        shifted += parts.iter().filter(|part| part.shift != 0).count();
        let mut items: Vec<_> = parts.iter().flat_map(|part| part.items.clone()).collect();
        items.extend(of.own());
        items.sort_by_key(|&(key, start, _)| (start, key));
        let first = of.starts[0];
        // A cancelled range can leave nothing.
        let nothing = [(first, first, first)];
        let picked = if items.is_empty() {
            &nothing[..]
        } else {
            &items[..]
        };
        for _ in 0..10 {
            let a = plus(first, draw.below(30 * DAY as u64) as i64);
            let soon = |t: &Instant| *t < plus(first, 30 * DAY);
            let a = match draw.below(3) {
                0 => a,
                1 => Some(draw.pick(picked).1).filter(soon).map_or(a, |t| {
                    let by = draw.pick(&[0, 1, -1]);
                    plus(t, by)
                }),
                _ => {
                    let change = ["0310T0700", "1103T0600"].map(at);
                    let change = change.into_iter().find(|t| *t > first).unwrap();
                    plus(change, draw.pick(&[0, -HOUR, 1800]))
                }
            };
            let window = a..plus(a, 1 + draw.pick(&[0, 600, 20_000, 90_000, 300_000]));
            let size = draw.pick(&[1, 2, 6, 500]);
            for kind in [Kind::Items, Kind::Starts, Kind::Latest] {
                let passing = check(&of, &parts, &items, &window, None, size, kind, &case);
                failed += usize::from(!passing);
                passed += usize::from(passing);
            }
            // A cursor with any key, and one of an item.
            let near = draw.pick(picked);
            let start = if draw.below(2) == 0 { near.1 } else { a };
            if start < window.end {
                let last = (start, plus(near.0, draw.pick(&[0, 0, 1, -1])));
                let last = Some(last);
                check(&of, &parts, &items, &window, last, size, Kind::Items, &case);
            }
            // One instant, which can be in the last second before the end.
            let last = draw.pick(&[
                a,
                near.1.clamp(a, plus(window.end, -1)),
                plus(window.end, -1),
            ]);
            let last = Some((last, last));
            check(
                &of,
                &parts,
                &items,
                &window,
                last,
                size,
                Kind::Starts,
                &case,
            );
        }
        let missing: Vec<_> = of.overrides.iter().map(|item| item.0).collect();
        let missing = missing.into_iter().filter(|key| !of.starts.contains(key));
        if let Ok(keys) = of.series.unmatched(1_000_000) {
            assert_eq!(keys, missing.collect::<Vec<_>>(), "{case}");
        }
    }
    let counts = (failed, passed, shifted, dates);
    assert!(
        failed > 300 && passed > 3_000 && shifted > 300 && dates > 40,
        "{counts:?}"
    );
}

/// Ranges that bring instances from November to March, where labels of both kinds are
/// rejected: a page then depends on the items behind each of them.
#[test]
fn two_kinds_of_faults_in_one_query() {
    let mut draw = Draw(200);
    let policy = REJECT;
    let mut seen = [0; 3];
    for round in 0..200 {
        let hours = draw.pick(&["0,1,2", "1,2", "0,1,2,3", "1,2,3"]);
        let minutes = draw.pick(&["30", "0,30", "10,50"]);
        let first = minutes.split(',').next().unwrap();
        let text = format!(
            "DTSTART{TZID}:202403{}T0{}{first:0>2}00\n\
             RRULE:FREQ=DAILY;BYHOUR={hours};BYMINUTE={minutes}",
            draw.pick(&["08", "09"]),
            &hours[..1],
        );
        let schedule = Schedule::parse(&text).unwrap();
        let compile = |policy| schedule.compile_in(new_york(), policy).unwrap();
        let (plan, quiet) = (compile(policy), compile(silent(policy)));
        let span = at("0308T0000")..at("1125T0000");
        let starts = quiet.between(span, limits(9_999)).unwrap().items;
        let near = |from, to| {
            let window = window(from, to);
            let near = starts.iter().filter(move |t| window.contains(t));
            near.copied().collect::<Vec<_>>()
        };
        let mut overrides: Vec<Given> = vec![];
        let mut keys = vec![draw.pick(&near("1101T0000", "1103T0500"))];
        if draw.below(2) == 0 {
            keys.push(draw.pick(&near("0309T0000", "0313T0000")));
        }
        keys.sort();
        for key in keys {
            let to = plus(at("0309T0000"), draw.below(3 * 48) as i64 * 1800 + 900);
            let length = draw.pick(&[(0, 0), (0, 60), (1, 0)]);
            overrides.push((key, true, Some((to, length))));
        }
        let texts: Vec<_> = overrides
            .iter()
            .map(|&(key, _, new)| {
                let (start, (days, seconds)) = new.unwrap();
                let length = match (days, seconds) {
                    (0, 0) => String::new(),
                    (days, 0) => format!("\nDURATION:P{days}D"),
                    (_, seconds) => format!("\nDURATION:PT{seconds}S"),
                };
                format!("RECURRENCE-ID;RANGE=THISANDFUTURE:{key}\nDTSTART:{start}{length}")
            })
            .collect();
        let builder = Series::builder(plan.clone());
        let series = texts.iter().fold(builder, |b, t| b.with_override(t));
        let case = format!("{round}: {text} {texts:?}");
        let of = Ranged {
            text,
            schedule,
            texts,
            series: series.build().expect(&case),
            plan,
            starts,
            policy,
            date: false,
            counted: false,
            overrides,
        };
        let parts = of.sources((0, 0));
        let mut items: Vec<_> = parts.iter().flat_map(|part| part.items.clone()).collect();
        items.extend(of.own());
        items.sort_by_key(|&(key, start, _)| (start, key));
        for _ in 0..12 {
            let a = plus(at("0309T1200"), draw.below(48) as i64 * 1800);
            let window = a..plus(a, draw.pick(&[3_600, 20_000, 64_800, 200_000]));
            let size = draw.pick(&[1, 1, 2, 3, 6]);
            for kind in [Kind::Items, Kind::Starts, Kind::Latest] {
                check(&of, &parts, &items, &window, None, size, kind, &case);
            }
            let index = match of.series.between(window, limits(size)) {
                Ok(_) => 0,
                Err(Error::MissingTime) => 1,
                Err(_) => 2,
            };
            seen[index] += 1;
        }
    }
    assert!(seen.iter().all(|&n| n > 100), "{seen:?}");
}

/// The same in the bundled zone, where no label of the plan can fail and a search can
/// so end before its first item. The hand-made one has the same offsets in 2024.
#[cfg(feature = "iana")]
#[test]
fn ranges_in_a_bundled_zone_give_the_same_answers() {
    let mut draw = Draw(199);
    let zone = IanaZone::load(NEW_YORK).unwrap().as_zone();
    for round in 0..200 {
        let policy = draw.pick(&[PRE_TRANSITION, PRE_TRANSITION.elapsed()]);
        let Some((of, _)) = ranged(&mut draw, policy) else {
            continue;
        };
        let plan = of.schedule.compile_in(zone.clone(), policy).unwrap();
        let builder = Series::builder(plan);
        let bundled = of.texts.iter().fold(builder, |b, t| b.with_override(t));
        let (bundled, hand) = (bundled.build().unwrap(), &of.series);
        let case = format!("{round}: {}", of.text);
        for _ in 0..12 {
            let a = plus(of.starts[0], draw.below(30 * DAY as u64) as i64);
            let window = a..plus(a, 1 + draw.pick(&[0, 20_000, 300_000]));
            let size = limits(draw.pick(&[1, 3, 500]));
            let page = |series: &Series| series.overlapping(window.clone(), size);
            assert_eq!(page(&bundled), page(hand), "{case}");
            let page = |series: &Series| series.between(window.clone(), size);
            assert_eq!(page(&bundled), page(hand), "{case}");
            let times = window.start.into()..window.end.into();
            let first = |series: &Series| Occurrences::spans(series, times.clone(), None, 99_999);
            assert_eq!(first(&bundled), first(hand), "{case}");
            assert_eq!(
                bundled.matches(a, 99_999),
                hand.matches(a, 99_999),
                "{case}"
            );
            let next = bundled.next(a, 99_999).unwrap();
            // The hand-made zone looks at every range up to the end of the years.
            let days = a..plus(a, 5 * DAY);
            let found = hand.between(days.clone(), limits(9_999)).unwrap().items;
            let found = found.into_iter().find(|&t| t > a);
            let near = match next {
                Next::At(t) if t < days.end => Some(t),
                _ => None,
            };
            assert_eq!(near, found, "{case} {a:?}");
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Kind {
    Items,
    /// The starts, without ends.
    Starts,
    /// One occurrence for each start with the latest end, as in a set.
    Latest,
}

/// One query against the definition. False if it fails, as it has to.
#[allow(clippy::too_many_arguments)]
fn check(
    of: &Ranged,
    parts: &[Part],
    items: &[Item],
    window: &Range<Instant>,
    last: Option<(Instant, Instant)>,
    size: usize,
    kind: Kind,
    case: &str,
) -> bool {
    let case = format!("{case} {window:?} {last:?} {size} {kind:?}");
    let (a, b) = (window.start.unix_seconds(), window.end.unix_seconds());
    let meets = |&&(key, start, end): &&Item| {
        let end = if kind == Kind::Starts { start } else { end };
        let after = last.is_none_or(|last| match kind {
            Kind::Starts => start > last.0,
            _ => (start, key) > last,
        });
        after && start < window.end && (end > window.start || start >= window.start)
    };
    let mut expected: Vec<Item> = vec![];
    for &(key, start, end) in items.iter().filter(meets) {
        match expected.last_mut() {
            Some(last) if kind != Kind::Items && last.1 == start => last.2 = last.2.max(end),
            _ if kind == Kind::Items => expected.push((key, start, end)),
            _ => expected.push((start, start, end)),
        }
    }
    // A member of a set is asked for one occurrence.
    let wanted = if kind == Kind::Latest { 0 } else { size };
    let t = expected.get(wanted).map_or(b, |item| item.1.unix_seconds());
    let mut faults = vec![];
    for part in parts {
        let reach = if kind == Kind::Starts {
            0
        } else {
            part.reach()
        };
        let mut least = a.min(a - reach + 1);
        if let Some((start, key)) = last {
            // One instant is a cursor for every source.
            let whole = kind == Kind::Starts || part.after < 0 && key >= start;
            least = least.max(start.unix_seconds() + i64::from(whole));
        }
        let from = (least - part.shift - part.width()).max(part.after + 1);
        let end = part.until.min(b - part.shift + part.width());
        if from >= end {
            continue;
        }
        let own = part
            .items
            .iter()
            .filter(meets)
            .map(|item| item.1.unix_seconds());
        let first = own.filter(|&start| start >= t).min();
        let end = first.map_or(end, |s| end.min(s - part.shift + part.width()));
        let instant = |t| Instant::from_unix(t).unwrap();
        // The interval of a counted rule begins at DTSTART.
        let from = if of.counted {
            of.starts[0].unix_seconds().min(end - 1)
        } else {
            from
        };
        let found = if from < end {
            let found = of.plan.between(instant(from)..instant(end), limits(9_999));
            found.err()
        } else {
            // Cut at its beginning, it is not empty: a label counts if its first
            // projection is before the end and its last one is not. In the hour up to
            // a change that is every rejected label from the second before.
            let last = |t: &str| (0..HOUR).contains(&(at(t).unix_seconds() - end));
            if last("0310T0700") || last("1103T0600") {
                let second = instant(end - 1)..instant(end);
                of.plan.between(second, limits(9)).err()
            } else {
                of.plan.matches(instant(end), 1_000_000).err()
            }
        };
        faults.extend(found);
    }
    // In the order of the members of a set.
    let rank = |error: &Error| match error {
        Error::MissingTime => 0,
        Error::RepeatedTime => 1,
        error => panic!("{error:?} {case}"),
    };
    faults.sort_by_key(rank);
    let more = expected.len() > size;
    let page: Vec<_> = expected.iter().copied().take(size).collect();
    let got = match kind {
        Kind::Items => {
            let page = match last {
                None => of.series.overlapping(window.clone(), limits(size)),
                Some(last) => of
                    .series
                    .resume_overlapping(window.clone(), last, limits(size)),
            };
            page.map(|page| (read(&page).0, page.more().is_some()))
        }
        Kind::Starts => {
            let page = match last {
                None => of.series.between(window.clone(), limits(size)),
                Some((last, _)) => of.series.resume(window.clone(), last, limits(size)),
            };
            if size == 1 && last.is_none() {
                let found = of.series.matches(window.start, 1_000_000);
                if let (Ok(found), Ok(page)) = (found, &page) {
                    assert_eq!(found, page.items.first() == Some(&window.start), "{case}");
                }
            }
            let item = |t: Instant| (t, t);
            page.map(|page| {
                (
                    page.items.into_iter().map(item).collect::<Vec<_>>(),
                    page.more,
                )
            })
            .map(|(page, more)| {
                let ends = expected.iter().map(|item| item.2);
                let page = page.into_iter().zip(ends).map(|((k, s), e)| (k, s, e));
                (page.collect(), more.is_some())
            })
        }
        Kind::Latest => {
            let times = window.start.into()..window.end.into();
            let found = Occurrences::spans(&of.series, times, None, 1_000_000);
            let found = found.map(|found| found.map(|(start, end)| (start, start, end.unwrap())));
            let one = expected.first().copied();
            let expected = faults.first().map_or(Ok(one), |error| Err(error.clone()));
            assert_eq!(found, expected, "{case}");
            return faults.is_empty();
        }
    };
    let expected = faults
        .first()
        .map_or(Ok((page, more)), |error| Err(error.clone()));
    assert_eq!(got, expected, "{case}");
    faults.is_empty()
}

#[test]
fn zone_versions_name_every_zone_that_is_used() {
    let zone = |name: &str, version: &str| Zone::new(name, version, 3600, &[]).unwrap();
    let own = |name| (name, "v-other");
    let text = "DTSTART;TZID=Home:20240603T120000\nDTEND;TZID=Away:20240603T140000\n\
        RRULE:FREQ=DAILY;COUNT=5";
    let zones = [zone("Home", "v-home"), zone("Away", "v-away")];
    let schedule = Schedule::parse(text).unwrap();
    let plan = schedule.compile_zones(&zones, PRE_TRANSITION).unwrap();
    let both = [("Away", "v-away"), ("Home", "v-home")];
    assert_eq!(plan.zone_versions(), both);
    assert_eq!(plan.snapshot(), Some("v-home"));
    let builder = |plan: &Plan| {
        let builder = Series::builder(plan.clone()).with_zone(zone("Unused", "v-other"));
        builder
            .with_zone(zone("Start", "v-other"))
            .with_zone(zone("End", "v-other"))
            .with_zone(zone("Gone", "v-other"))
    };
    let none = build(builder(&plan), &[]).unwrap();
    assert_eq!(none.zone_versions(), both);
    // The second line replaces the first one of its key, and a cancelled
    // override has no DTSTART that is read.
    let lines = [
        "RECURRENCE-ID;TZID=Home:20240604T120000\nDTSTART;TZID=Gone:20240604T120000",
        "RECURRENCE-ID;TZID=Home:20240604T120000\nDTSTART;TZID=Start:20240604T130000\n\
         DTEND;TZID=End:20240604T150000",
        "RECURRENCE-ID;TZID=Home:20240605T120000\nSTATUS:CANCELLED\n\
         DTSTART;TZID=Gone:20240605T120000",
    ];
    let series = build(builder(&plan), &lines).unwrap();
    let all = [both[0], own("End"), both[1], own("Start")];
    assert_eq!(series.zone_versions(), all);
    // The zone of the plan's DTEND is also that of an override's DTSTART.
    let line = "RECURRENCE-ID;TZID=Home:20240604T120000\nDTSTART;TZID=Away:20240604T130000";
    let series = build(builder(&plan).with_zone(zone("Away", "v-away")), &[line]).unwrap();
    assert_eq!(series.zone_versions(), both);
    // Without a plan, the zone of the series counts if a value is in it.
    let alone = |zone_of: Zone| Series::without_master(Some(zone_of), PRE_TRANSITION);
    let local = "RECURRENCE-ID;TZID=Home:20240605T120000";
    let series = build(alone(zone("Home", "v-home")), &[local]).unwrap();
    assert_eq!(series.zone_versions(), [both[1]]);
    let utc = "RECURRENCE-ID:20240605T120000Z";
    let series = build(alone(zone("Home", "v-home")), &[utc]).unwrap();
    assert_eq!(series.zone_versions(), []);
}
