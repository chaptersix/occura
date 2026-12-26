//! Lengths and the overlap query through the host API. The expected values are
//! the examples of "Occurrences that overlap a window" in docs/engine.md, or
//! are derived by hand from it and from "Event ends and durations" in
//! docs/rfc5545.md.
use occura::recurrence::{Instant, Reason};
use occura_host::{open, Detail, Format, Handle, NamedPolicy, Occurrence, Spans, Status, Stop};

const EFFORT: u32 = 100_000;
const NEW_YORK: Option<&str> = Some("America/New_York");
const FRAGMENT: Format = Format::RruleFragment;

fn at(text: &str) -> i64 {
    text.parse::<Instant>().unwrap().unix_seconds()
}

fn fragment(text: &str, zone: Option<&str>, length: Option<&str>) -> Handle {
    open(FRAGMENT, text, None, zone, None, length).unwrap()
}

fn occurrence(start: &str, end: &str) -> Occurrence {
    Occurrence {
        key: at(start),
        start: at(start),
        end: at(end),
    }
}

fn codes<T: std::fmt::Debug>(result: Result<T, Stop>) -> (Status, Detail) {
    let stop = result.unwrap_err();
    (stop.status, stop.detail)
}

#[test]
fn the_window_table() {
    let hour = fragment("DTSTART:20240102T090000Z", None, Some("PT1H"));
    let instant = fragment("DTSTART:20240102T090000Z", None, None);
    for (from, to, long, zero) in [
        ("080000", "090000", false, false),
        ("080000", "090001", true, true),
        ("090000", "100000", true, true),
        ("090000", "090000", false, false),
        ("093000", "093100", true, false),
        ("095959", "110000", true, false),
        ("100000", "110000", false, false),
    ] {
        let time = |t| at(&format!("20240102T{t}Z"));
        for (handle, meets, end) in [(&hour, long, "100000"), (&instant, zero, "090000")] {
            let page = handle
                .overlapping(time(from), time(to), 10, EFFORT)
                .unwrap();
            let want = occurrence("20240102T090000Z", &format!("20240102T{end}Z"));
            let want = if meets { vec![want] } else { vec![] };
            assert_eq!(page.items, want, "{from} {to} {end}");
            assert_eq!(page.more, None);
        }
    }
}

#[test]
fn pages_of_occurrences_in_progress() {
    let text = "DTSTART:20240101T000000Z\nDURATION:PT3H30M\nRRULE:FREQ=HOURLY";
    let hourly = fragment(text, None, None);
    let (from, to) = (at("20240102T120000Z"), at("20240102T130000Z"));
    let all = [
        occurrence("20240102T090000Z", "20240102T123000Z"),
        occurrence("20240102T100000Z", "20240102T133000Z"),
        occurrence("20240102T110000Z", "20240102T143000Z"),
        occurrence("20240102T120000Z", "20240102T153000Z"),
    ];
    let whole = hourly.overlapping(from, to, 10, EFFORT).unwrap();
    assert_eq!((&whole.items[..], whole.more), (&all[..], None));
    let first = hourly.overlapping(from, to, 2, EFFORT).unwrap();
    let ten = at("20240102T100000Z");
    assert_eq!(
        (&first.items[..], first.more),
        (&all[..2], Some((ten, ten)))
    );
    let second = hourly
        .resume_overlapping(from, to, ten, ten, 2, EFFORT)
        .unwrap();
    assert_eq!((&second.items[..], second.more), (&all[2..], None));
    let half = hourly
        .overlapping(at("20240102T123000Z"), to, 10, EFFORT)
        .unwrap();
    assert_eq!(half.items, all[1..]);
}

#[test]
fn an_overnight_event_across_a_change() {
    let text = "DTSTART;TZID=America/New_York:20240308T220000\nRRULE:FREQ=DAILY";
    let nightly = fragment(text, NEW_YORK, Some("PT10H"));
    let window = (at("20240310T120000Z"), at("20240310T123000Z"));
    let page = nightly.overlapping(window.0, window.1, 10, EFFORT).unwrap();
    let want = occurrence("20240310T030000Z", "20240310T130000Z");
    assert_eq!(page.items, [want]);
    assert_eq!(nightly.end_of(want.start, EFFORT), Ok(Some(want.end)));
    assert_eq!(nightly.end_of(want.start + 1, EFFORT), Ok(None));
}

#[test]
fn days_are_nominal_and_hours_elapsed() {
    let text = "DTSTART;TZID=America/New_York:20240309T120000";
    let start = at("20240309T170000Z");
    for (length, end) in [("P1D", "20240310T160000Z"), ("PT24H", "20240310T170000Z")] {
        let handle = fragment(text, NEW_YORK, Some(length));
        assert_eq!(handle.end_of(start, EFFORT), Ok(Some(at(end))), "{length}");
    }
    // Without a length the end is the start.
    let none = fragment(text, NEW_YORK, None);
    assert_eq!(none.end_of(start, EFFORT), Ok(Some(start)));
    // 2025-01-05 is a Sunday.
    let cron = open(
        Format::CronPosix2017,
        "0 22 * * 0",
        None,
        None,
        None,
        Some("PT10H"),
    )
    .unwrap();
    let start = at("20250105T220000Z");
    let end = at("20250106T080000Z");
    assert_eq!(cron.end_of(start, EFFORT), Ok(Some(end)));
    let page = cron.overlapping(end - 1, end, 10, EFFORT).unwrap();
    assert_eq!(
        page,
        Spans {
            items: vec![occurrence("20250105T220000Z", "20250106T080000Z")],
            more: None,
        }
    );
    assert!(cron
        .overlapping(end, end + 1, 10, EFFORT)
        .unwrap()
        .items
        .is_empty());
}

#[test]
fn ends_past_year_9999() {
    let text = "DTSTART:99991230T230000Z\nDURATION:PT2H\nRRULE:FREQ=DAILY";
    let daily = fragment(text, None, None);
    let (from, to) = (at("99991231T000000Z"), at("99991231T233000Z"));
    let out = (Status::OutOfRange, Detail::None);
    assert_eq!(codes(daily.overlapping(from, to, 2, EFFORT)), out);
    let first = daily.overlapping(from, to, 1, EFFORT).unwrap();
    let start = at("99991230T230000Z");
    assert_eq!(
        first.items,
        [occurrence("99991230T230000Z", "99991231T010000Z")]
    );
    assert_eq!(first.more, Some((start, start)));
    let rest = daily.resume_overlapping(from, to, start, start, 1, EFFORT);
    assert_eq!(codes(rest), out);
    assert_eq!(codes(daily.end_of(at("99991231T230000Z"), EFFORT)), out);
    // At +14:00 the end label is in the year 10000 and the end is not.
    let text = "DTSTART;TZID=Pacific/Kiritimati:99991231T050000";
    let day = fragment(text, Some("Pacific/Kiritimati"), Some("P1D"));
    let end = day.end_of(at("99991230T150000Z"), EFFORT);
    assert_eq!(end, Ok(Some(at("99991231T150000Z"))));
    let (from, to) = (at("99991231T200000Z"), at("99991231T210000Z"));
    assert_eq!(day.overlapping(from, to, 1, EFFORT).unwrap().items, []);
}

#[test]
fn faults_of_a_length() {
    let engine = Detail::Engine;
    let utc = "DTSTART:20240101T000000Z";
    let date = "DTSTART;VALUE=DATE:20240101";
    for (text, zone, length, reason) in [
        (utc, None, "1H", Reason::DurationSyntax),
        (utc, None, "", Reason::DurationSyntax),
        (utc, None, "-PT1H", Reason::NegativeDuration),
        (utc, None, "P0D", Reason::ZeroLength),
        (date, NEW_YORK, "PT1H", Reason::DateLength),
        (
            "DTSTART:20240101T000000Z\nDURATION:PT1H",
            None,
            "PT1H",
            Reason::ExistingLength,
        ),
        (
            "DTSTART:20240101T000000Z\nDTEND:20240101T010000Z",
            None,
            "PT1H",
            Reason::ExistingLength,
        ),
    ] {
        let got = codes(open(FRAGMENT, text, None, zone, None, Some(length)));
        assert_eq!(got, (Status::Invalid, engine(reason)), "{text} {length}");
    }
    // A DATE schedule takes days.
    let day = fragment(date, NEW_YORK, Some("P1D"));
    let start = at("20240101T050000Z");
    assert_eq!(day.end_of(start, EFFORT), Ok(Some(start + 86_400)));
    // 315,537,897,599 is the last instant of year 9999 after the first.
    let longest = Some("PT315537897599S");
    assert!(open(FRAGMENT, utc, None, None, None, longest).is_ok());
    for too_long in ["PT315537897600S", "P99999999999999999999W"] {
        let got = codes(open(FRAGMENT, utc, None, None, None, Some(too_long)));
        assert_eq!(got, (Status::OutOfRange, Detail::None), "{too_long}");
    }
    let mars = Some("Mars/Olympus");
    // The text is read first, then the length, then the zone.
    let cron = Format::CronVixie;
    let got = codes(open(cron, "bad", None, mars, None, Some("x")));
    assert_eq!(got, codes(open(cron, "bad", None, mars, None, None)));
    // One field is not five.
    assert_eq!(got, (Status::Invalid, engine(Reason::CronFiveFields)));
    // A fault of compiling comes before one of attaching the length: New York
    // skips this start, and the fragment has a length already.
    let skipped = "DTSTART;TZID=America/New_York:20250309T023000\nDURATION:PT1H";
    let reject = Some(NamedPolicy::Reject);
    let got = codes(open(
        FRAGMENT,
        skipped,
        None,
        NEW_YORK,
        reject,
        Some("PT1H"),
    ));
    assert_eq!(got, (Status::MissingTime, Detail::None));
    let got = codes(open(
        FRAGMENT,
        "RRULE:FREQ=DAILY",
        None,
        mars,
        None,
        Some("x"),
    ));
    assert_eq!(got, (Status::Invalid, engine(Reason::MissingStart)));
    for (format, text) in [(FRAGMENT, utc), (Format::CronVixie, "0 0 * * *")] {
        let got = codes(open(format, text, None, mars, None, Some("x")));
        assert_eq!(got, (Status::Invalid, engine(Reason::DurationSyntax)));
        let got = codes(open(format, text, None, mars, None, Some("P1D")));
        assert_eq!(got, (Status::MissingZone, Detail::None));
    }
}

#[test]
fn arguments_of_the_queries() {
    let daily = fragment(
        "DTSTART:20240101T090000Z\nRRULE:FREQ=DAILY",
        None,
        Some("PT1H"),
    );
    let (from, to) = (at("20240101T000000Z"), at("20240103T000000Z"));
    let nine = at("20240101T090000Z");
    let invalid = |reason| (Status::Invalid, Detail::Engine(reason));
    let cursor = invalid(Reason::Cursor);
    let size = invalid(Reason::RangeOrPageSize);
    let out = (Status::OutOfRange, Detail::None);
    let over = (Status::InputLimit, Detail::None);
    for bad in [i64::MIN, -62_135_596_801, 253_402_300_800, i64::MAX] {
        assert_eq!(codes(daily.overlapping(bad, to, 1, EFFORT)), out);
        assert_eq!(codes(daily.overlapping(from, bad, 1, EFFORT)), out);
        assert_eq!(codes(daily.end_of(bad, EFFORT)), out);
        for (last_start, last_key) in [(bad, nine), (nine, bad)] {
            let page = daily.resume_overlapping(from, to, last_start, last_key, 1, EFFORT);
            assert_eq!(codes(page), out);
        }
    }
    assert_eq!(codes(daily.overlapping(to, from, 1, EFFORT)), size);
    assert_eq!(codes(daily.overlapping(from, to, 0, EFFORT)), size);
    assert!(daily.overlapping(from, to, 65_536, EFFORT).is_ok());
    assert_eq!(codes(daily.overlapping(from, to, 65_537, EFFORT)), over);
    let resume = |start, key, items| daily.resume_overlapping(from, to, start, key, items, EFFORT);
    assert!(resume(nine, nine, 65_536).is_ok());
    assert_eq!(codes(resume(nine, nine, 65_537)), over);
    // The two values of a cursor are equal for a plan.
    assert_eq!(codes(resume(nine, nine + 1, 1)), cursor);
    assert_eq!(codes(resume(to, to, 1)), cursor);
    // The cursor is checked before the window, and may lie before it.
    assert_eq!(codes(resume(to, to, 0)), cursor);
    assert!(resume(from - 1, from - 1, 1).is_ok());
    // An empty window costs nothing.
    assert!(daily
        .overlapping(from, from, 1, 0)
        .unwrap()
        .items
        .is_empty());
    let spent = (Status::BudgetExceeded, Detail::None);
    assert_eq!(codes(daily.overlapping(from, to, 1, 0)), spent);
    assert_eq!(
        codes(daily.resume_overlapping(from, to, nine, nine, 1, 0)),
        spent
    );
    assert_eq!(codes(daily.end_of(nine, 0)), spent);
}

#[test]
fn rejected_labels() {
    // New York skips 02:30 on March 9 and repeats 01:30 on November 2.
    let reject = Some(NamedPolicy::Reject);
    for (clock, month, want) in [
        ("023000", "03", Status::MissingTime),
        ("013000", "11", Status::RepeatedTime),
    ] {
        let day = if month == "03" { "07" } else { "31" };
        let first = if month == "03" { "03" } else { "10" };
        let text =
            format!("DTSTART;TZID=America/New_York:2025{first}{day}T{clock}\nRRULE:FREQ=DAILY");
        let handle = open(FRAGMENT, &text, None, NEW_YORK, reject, Some("PT1H")).unwrap();
        let from = at(&format!("2025{month}01T000000Z"));
        let to = at(&format!("2025{month}12T000000Z"));
        assert_eq!(codes(handle.overlapping(from, to, 10, EFFORT)).0, want);
        let start = handle.next(from - 7 * 86_400, EFFORT).unwrap();
        let page = handle.resume_overlapping(from, to, start, start, 10, EFFORT);
        assert_eq!(codes(page).0, want);
        // An instant in the hour that the change concerns.
        let day = if month == "03" { "09" } else { "02" };
        let hour = if month == "03" { "07" } else { "05" };
        let label = at(&format!("2025{month}{day}T{hour}3000Z"));
        assert_eq!(codes(handle.end_of(label, EFFORT)).0, want);
    }
}

/// Without a length, or with a good one, `open` reports what it reported
/// before it took one.
#[test]
fn a_length_changes_no_other_fault() {
    let mars = Some("Mars/Olympus");
    let gap = "DTSTART;TZID=America/New_York:20250309T023000";
    let engine = Detail::Engine;
    let invalid = |reason| (Status::Invalid, engine(reason));
    let missing = (Status::MissingZone, Detail::None);
    let reject = Some(NamedPolicy::Reject);
    let value = Format::RruleValue;
    let bridge = Format::CronEventBridge;
    for (format, text, start, zone, policy, want) in [
        (
            Format::CronVixie,
            "x",
            Some("20250101T000000Z"),
            mars,
            None,
            (Status::Invalid, Detail::UnexpectedStart),
        ),
        (
            value,
            "FREQ=OFTEN",
            Some("20250101T000000"),
            mars,
            None,
            invalid(Reason::Frequency),
        ),
        (bridge, "0 9 * * ? *", None, mars, None, missing),
        (
            bridge,
            "0 9 * * ? *",
            None,
            NEW_YORK,
            None,
            (Status::Unsupported, engine(Reason::CronPolicy)),
        ),
        (
            FRAGMENT,
            gap,
            None,
            NEW_YORK,
            reject,
            (Status::MissingTime, Detail::None),
        ),
    ] {
        for length in [None, Some("P1D")] {
            let got = codes(open(format, text, start, zone, policy, length));
            assert_eq!(got, want, "{text} {length:?}");
        }
    }
}

/// Each step of `open` in docs/host.md reports before the next one. Every
/// input has the faults of two neighbouring steps.
#[test]
fn the_order_of_faults() {
    let mars = Some("Mars/Olympus");
    let engine = Detail::Engine;
    let invalid = |reason| (Status::Invalid, engine(reason));
    let missing = (Status::MissingZone, Detail::None);
    let start = Some("20250101T000000Z");
    let utc = "DTSTART:20250101T000000Z";
    let date = "DTSTART;VALUE=DATE:20250101";
    let ended = "DTSTART:20250101T000000Z\nDURATION:PT1H";
    let gap = "DTSTART;TZID=America/New_York:20250309T023000\nDURATION:PT1H";
    let dated = "DTSTART;VALUE=DATE:20250101\nDURATION:P1D";
    let too_long = "PT315537897600S";
    let reject = Some(NamedPolicy::Reject);
    let open = |format, text, start, zone, policy, length| {
        codes(open(format, text, start, zone, policy, length))
    };
    // A start that the format does not take, then the text.
    assert_eq!(
        open(FRAGMENT, "x", start, None, None, None),
        (Status::Invalid, Detail::UnexpectedStart)
    );
    // The text, then the length.
    assert_eq!(
        open(FRAGMENT, "x", None, None, None, Some("x")),
        invalid(Reason::ContentLine)
    );
    // The length, then the zone.
    assert_eq!(
        open(FRAGMENT, utc, None, mars, None, Some("x")),
        invalid(Reason::DurationSyntax)
    );
    // So is a length of zero, and before a second length.
    for (format, text, zone) in [
        (FRAGMENT, utc, mars),
        (FRAGMENT, ended, None),
        (Format::CronVixie, "0 9 * * *", mars),
    ] {
        assert_eq!(
            open(format, text, None, zone, None, Some("PT0S")),
            invalid(Reason::ZeroLength)
        );
    }
    // Loading the zone, then compiling: EventBridge needs a policy.
    assert_eq!(
        open(
            Format::CronEventBridge,
            "0 9 * * ? *",
            None,
            mars,
            None,
            None
        ),
        missing
    );
    // Compiling, then attaching the length.
    assert_eq!(
        open(FRAGMENT, gap, None, NEW_YORK, reject, Some("PT1H")),
        (Status::MissingTime, Detail::None)
    );
    // Within the last step: a second length, a DATE, the limit.
    assert_eq!(
        open(FRAGMENT, dated, None, NEW_YORK, None, Some("PT1H")),
        invalid(Reason::ExistingLength)
    );
    assert_eq!(
        open(FRAGMENT, ended, None, None, None, Some(too_long)),
        invalid(Reason::ExistingLength)
    );
    assert_eq!(
        open(FRAGMENT, date, None, NEW_YORK, None, Some(too_long)),
        invalid(Reason::DateLength)
    );
}

/// No end to report is a value of nothing. An end that cannot be reported is
/// a fault.
#[test]
fn no_start_is_not_an_end_past_year_9999() {
    let text = "DTSTART:99991230T230000Z\nDURATION:PT2H\nRRULE:FREQ=DAILY";
    let daily = fragment(text, None, None);
    let last = at("99991231T230000Z");
    assert_eq!(daily.end_of(last - 1, EFFORT), Ok(None));
    assert_eq!(daily.end_of(last + 1, EFFORT), Ok(None));
    let past = codes(daily.end_of(last, EFFORT));
    assert_eq!(past, (Status::OutOfRange, Detail::None));
}
