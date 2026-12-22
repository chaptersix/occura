//! Hand-derived vectors for the cron strings of the `temporal-calendar-v1`
//! profile.
//!
//! Every expectation was worked out from `docs/temporal.md` and a calendar,
//! not by running code. Each is plain data handed to one of the helpers
//! `check_parse`, `check_local`, `check_spec`, `check_times` and
//! `check_absent`. Each helper asks the independent model in
//! `temporal_reference.rs` and then Occura for the same answer. Set
//! `TEMPORAL_MODEL_ONLY=1` to run the model alone.
#[path = "temporal_production.rs"]
mod production;
#[path = "temporal_reference.rs"]
#[allow(dead_code)]
mod reference;

use chrono::{Datelike, NaiveDate};
use occura::recurrence::cron::Dialect;
use occura::recurrence::temporal::{CronString, Spec};
use occura::recurrence::{Instant, LocalDateTime, Next};
use production::{class, inst, model_only, pages, production_spec, with_plan, WORK};

use reference as r;
use reference::RefError::{InputLimit, Invalid, Unsupported};
use reference::{RefCalendar, RefCron, RefError, RefGap, RefOverlap, RefRange, RefSpec};
use std::ops::Range;

type Policy = Option<(RefGap, RefOverlap)>;

const NEW_YORK: Option<&str> = Some("America/New_York");
const LONDON: Option<&str> = Some("Europe/London");
const LORD_HOWE: Option<&str> = Some("Australia/Lord_Howe");
const AUCKLAND: Option<&str> = Some("Pacific/Auckland");

// ------------------------------------------------------------ expectations

/// What a string must parse to. Values are ascending, with Sunday as 0.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Want {
    Fields(Fields),
    /// Whole seconds, then the comment.
    Every(i64, i64, &'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Fields {
    second: Vec<i32>,
    minute: Vec<i32>,
    hour: Vec<i32>,
    day_of_month: Vec<i32>,
    month: Vec<i32>,
    day_of_week: Vec<i32>,
    /// None is every year.
    year: Option<Vec<i32>>,
    zone: Option<&'static str>,
    comment: String,
}

fn span(first: i32, last: i32) -> Vec<i32> {
    (first..=last).collect()
}

/// Midnight every day.
fn midnight() -> Fields {
    Fields {
        second: vec![0],
        minute: vec![0],
        hour: vec![0],
        day_of_month: span(1, 31),
        month: span(1, 12),
        day_of_week: span(0, 6),
        year: None,
        zone: None,
        comment: String::new(),
    }
}

fn commented(comment: &str) -> Fields {
    Fields {
        comment: comment.to_string(),
        ..midnight()
    }
}

fn zoned(zone: &'static str) -> Fields {
    Fields {
        zone: Some(zone),
        ..midnight()
    }
}

/// Unix seconds of a UTC instant or a civil label, without a suffix.
fn at(text: &str) -> i64 {
    chrono::NaiveDateTime::parse_from_str(text, "%Y-%m-%dT%H:%M:%S")
        .unwrap()
        .and_utc()
        .timestamp()
}

fn win(from: &str, to: &str) -> Range<i64> {
    at(from)..at(to)
}

fn cron(texts: &[&str]) -> RefSpec {
    RefSpec {
        cron: texts.iter().map(|t| t.to_string()).collect(),
        ..RefSpec::default()
    }
}

fn rg(start: i32, end: i32) -> RefRange {
    RefRange {
        start,
        end,
        step: 1,
    }
}

/// A structured calendar on every date and weekday, at whole minutes.
fn calendar(hour: RefRange, minute: RefRange) -> RefCalendar {
    RefCalendar {
        second: vec![rg(0, 0)],
        minute: vec![minute],
        hour: vec![hour],
        day_of_month: vec![rg(1, 31)],
        month: vec![rg(1, 12)],
        year: vec![],
        day_of_week: vec![rg(0, 6)],
        comment: String::new(),
    }
}

// ----------------------------------------------------------------- helpers

/// The class of `text` and, when it is accepted, everything it says.
#[track_caller]
fn check_parse(text: &str, want: Result<Want, RefError>) {
    let got = r::parse_cron(text).map(|cron| match cron {
        RefCron::Every {
            every,
            phase,
            comment,
        } => {
            let Ok(Want::Every(_, _, wanted)) = &want else {
                panic!("{text:?} is an interval")
            };
            assert_eq!(&comment, wanted, "{text:?}");
            Want::Every(every, phase, wanted)
        }
        RefCron::Fields {
            second,
            minute,
            hour,
            day_of_month,
            month,
            day_of_week,
            year,
            zone,
            comment,
        } => {
            let Ok(Want::Fields(wanted)) = &want else {
                panic!("{text:?} has fields")
            };
            assert_eq!(zone.as_deref(), wanted.zone, "{text:?}");
            Want::Fields(Fields {
                second: second.into_iter().collect(),
                minute: minute.into_iter().collect(),
                hour: hour.into_iter().collect(),
                day_of_month: day_of_month.into_iter().collect(),
                month: month.into_iter().collect(),
                day_of_week: day_of_week.into_iter().collect(),
                year: year.map(|y| y.into_iter().collect()),
                zone: wanted.zone,
                comment,
            })
        }
    });
    assert_eq!(got, want, "{text:?}");
    if !model_only() {
        occura_parse(text, &want);
    }
}

fn local(date: NaiveDate, h: u32, m: u32, s: u32) -> LocalDateTime {
    let (y, mo, d) = (date.year(), date.month() as u8, date.day() as u8);
    LocalDateTime::new(y, mo, d, h as u8, m as u8, s as u8).unwrap()
}

/// Occura keeps the text, so what a string selects is observed through
/// `matches_local`: on every day from 1999 through 2101 at one matching
/// time, and at every time of one matching day.
#[track_caller]
fn occura_parse(text: &str, want: &Result<Want, RefError>) {
    let got = CronString::parse(text).map_err(class);
    let (cron, want) = match (got, want) {
        (Err(got), Err(want)) => return assert_eq!(got, *want, "occura {text:?}"),
        (Ok(cron), Ok(want)) => (cron, want),
        (got, want) => panic!("occura {text:?}: {got:?}, expected {want:?}"),
    };
    assert_eq!(cron.source(), text);
    let fields = match want {
        Want::Every(every, phase, comment) => {
            let i = cron.interval().expect("an interval");
            assert_eq!((i.every() as i64, i.phase() as i64), (*every, *phase));
            assert_eq!(cron.comment(), *comment, "occura {text:?}");
            assert_eq!(cron.zone_name(), None);
            assert!(cron.cron().is_none());
            return;
        }
        Want::Fields(fields) => fields,
    };
    assert_eq!(cron.interval(), None);
    assert_eq!(cron.zone_name(), fields.zone, "occura {text:?}");
    assert_eq!(cron.comment(), fields.comment, "occura {text:?}");
    let cron = cron.cron().expect("fields");
    assert_eq!(cron.dialect(), Dialect::Temporal);
    assert_eq!(cron.source(), text);
    let (h, m, sec) = (fields.hour[0], fields.minute[0], fields.second[0]);
    let (h, m, sec) = (h as u32, m as u32, sec as u32);
    let has = |set: &[i32], v: u32| set.contains(&(v as i32));
    let mut day = NaiveDate::from_ymd_opt(1999, 1, 1).unwrap();
    let mut probe = None;
    while day.year() < 2102 {
        let wanted = has(&fields.day_of_month, day.day())
            && has(&fields.month, day.month())
            && has(&fields.day_of_week, day.weekday().num_days_from_sunday())
            && fields.year.as_ref().is_none_or(|y| y.contains(&day.year()));
        assert_eq!(
            cron.matches_local(local(day, h, m, sec)),
            wanted,
            "occura {text:?} on {day}"
        );
        if wanted {
            probe = Some(day);
        }
        day = day.succ_opt().unwrap();
    }
    let Some(day) = probe else { return };
    for v in 0..60 {
        let at = |h, m, s| cron.matches_local(local(day, h, m, s));
        assert_eq!(
            at(h, m, v),
            has(&fields.second, v),
            "occura {text:?} second {v}"
        );
        assert_eq!(
            at(h, v, sec),
            has(&fields.minute, v),
            "occura {text:?} minute {v}"
        );
        if v < 24 {
            assert_eq!(
                at(v, m, sec),
                has(&fields.hour, v),
                "occura {text:?} hour {v}"
            );
        }
    }
}

/// Whether a field-form string matches a civil label.
#[track_caller]
fn check_local(text: &str, label: &str, want: bool) {
    let cron = r::parse_cron(text).expect(text);
    assert_eq!(
        r::cron_matches_local(&cron, at(label)),
        want,
        "{text:?} at {label}"
    );
    if model_only() {
        return;
    }
    let parsed = CronString::parse(text).expect(text);
    let label = chrono::NaiveDateTime::parse_from_str(label, "%Y-%m-%dT%H:%M:%S").unwrap();
    let (h, m, s) = {
        use chrono::Timelike;
        (label.hour(), label.minute(), label.second())
    };
    assert_eq!(
        parsed
            .cron()
            .unwrap()
            .matches_local(local(label.date(), h, m, s)),
        want,
        "occura {text:?} at {label}"
    );
}

/// The class of a whole spec and, when it is valid, the zone it names.
#[track_caller]
fn check_spec(spec: &RefSpec, want: Result<Option<&str>, RefError>) {
    let got = r::validate(spec).map(|()| r::spec_zone_name(spec));
    let want = want.map(|zone| zone.map(str::to_string));
    assert_eq!(got, want, "{:?}", spec.cron);
    if model_only() {
        return;
    }
    let got = production_spec(spec)
        .map(|s: Spec| s.zone_name().map(str::to_string))
        .map_err(class);
    assert_eq!(got, want, "occura {:?}", spec.cron);
}

/// Every occurrence in the half-open window, and membership at each of them
/// and one second either side.
#[track_caller]
fn check_times(
    spec: &RefSpec,
    zone: Option<&str>,
    policy: Policy,
    window: Range<i64>,
    want: &[&str],
) {
    assert_eq!(r::validate(spec), Ok(()));
    if let Some(name) = r::spec_zone_name(spec) {
        assert_eq!(zone, Some(name.as_str()), "the vector passes another zone");
    }
    let want: Vec<i64> = want.iter().map(|t| at(t)).collect();
    assert_eq!(r::occurrences(spec, zone, policy, window.clone()), want);
    for &w in &want {
        for t in [w - 1, w, w + 1] {
            if window.contains(&t) {
                assert_eq!(
                    r::is_occurrence(spec, zone, policy, t),
                    want.contains(&t),
                    "membership at {t}"
                );
            }
        }
    }
    if model_only() {
        return;
    }
    with_plan(spec, zone, policy, |plan| {
        for items in [1, 3, 1000] {
            assert_eq!(pages(plan, &window, items), want, "occura pages of {items}");
        }
        // The chain of successors from just before the window.
        let mut cursor = inst(window.start - 1);
        let mut chain = Vec::new();
        while let Next::At(t) = plan.next(cursor, WORK).unwrap() {
            if t.unix_seconds() >= window.end {
                break;
            }
            chain.push(t.unix_seconds());
            cursor = t;
        }
        assert_eq!(chain, want, "occura next");
        for &w in &want {
            for t in [w - 1, w, w + 1] {
                if window.contains(&t) {
                    let got = plan.matches(inst(t), WORK).unwrap();
                    assert_eq!(got, want.contains(&t), "occura membership at {t}");
                }
            }
        }
    });
}

/// None of the instants is a member.
#[track_caller]
fn check_absent(spec: &RefSpec, zone: Option<&str>, policy: Policy, instants: &[&str]) {
    for text in instants {
        assert!(!r::is_occurrence(spec, zone, policy, at(text)), "{text}");
    }
    if model_only() {
        return;
    }
    with_plan(spec, zone, policy, |plan| {
        for text in instants {
            let t: Instant = inst(at(text));
            assert!(!plan.matches(t, WORK).unwrap(), "occura {text}");
        }
    });
}

// --------------------------------------------------------- shorthand tables

#[track_caller]
fn rejects(class: RefError, texts: &[&str]) {
    for text in texts {
        check_parse(text, Err(class));
    }
}

#[derive(Clone, Copy, PartialEq)]
enum At {
    Second,
    Minute,
    Hour,
    DayOfMonth,
    Month,
    DayOfWeek,
    Year,
}
use At::{DayOfMonth, DayOfWeek, Hour, Minute, Month, Second, Year};

/// Seven fields, midnight every day but for one of them.
fn with_field(field: At, text: &str) -> String {
    let pick = |f: At, other: &str| if f == field { text } else { other }.to_string();
    [
        pick(Second, "0"),
        pick(Minute, "0"),
        pick(Hour, "0"),
        pick(DayOfMonth, "*"),
        pick(Month, "*"),
        pick(DayOfWeek, "*"),
        pick(Year, "*"),
    ]
    .join(" ")
}

#[track_caller]
fn selects(field: At, cases: &[(&str, &[i32])]) {
    for (text, values) in cases {
        let values = values.to_vec();
        let mut want = midnight();
        match field {
            Second => want.second = values,
            Minute => want.minute = values,
            Hour => want.hour = values,
            DayOfMonth => want.day_of_month = values,
            Month => want.month = values,
            DayOfWeek => want.day_of_week = values,
            Year => want.year = Some(values),
        }
        check_parse(&with_field(field, text), Ok(Want::Fields(want)));
    }
}

#[track_caller]
fn field_rejects(field: At, class: RefError, texts: &[&str]) {
    for text in texts {
        check_parse(&with_field(field, text), Err(class));
    }
}

/// `(duration text after "@every ", seconds, phase)`.
#[track_caller]
fn everies(cases: &[(&str, i64, i64)]) {
    for &(text, every, phase) in cases {
        check_parse(&format!("@every {text}"), Ok(Want::Every(every, phase, "")));
    }
}

#[track_caller]
fn every_rejects(class: RefError, texts: &[&str]) {
    for text in texts {
        check_parse(&format!("@every {text}"), Err(class));
    }
}

// ------------------------------------------------------------ field counts

#[test]
fn field_counts() {
    // Minute, hour, day of month, month, day of week.
    let five = Fields {
        minute: vec![1],
        hour: vec![2],
        day_of_month: vec![3],
        month: vec![4],
        day_of_week: vec![5],
        ..midnight()
    };
    check_parse("1 2 3 4 5", Ok(Want::Fields(five.clone())));
    // The sixth is the year.
    let six = Fields {
        year: Some(vec![2030]),
        ..five
    };
    check_parse("1 2 3 4 5 2030", Ok(Want::Fields(six.clone())));
    // With seven the first is the second.
    let seven = Fields {
        second: vec![6],
        ..six
    };
    check_parse("6 1 2 3 4 5 2030", Ok(Want::Fields(seven)));
    // Six fields that make sense only with the second first.
    rejects(Invalid, &["0 1 2 3 4 5", "30 0 12 * * 1"]);
    rejects(
        Invalid,
        &[
            "",
            " ",
            "0",
            "0 0",
            "0 0 *",
            "* * * *",
            "0 0 0 * * * * *",
            "0 0 0 1 1 * 2030 2031",
        ],
    );
}

#[test]
fn a_star_in_each_position() {
    check_parse(
        "* * * * * * *",
        Ok(Want::Fields(Fields {
            second: span(0, 59),
            minute: span(0, 59),
            hour: span(0, 23),
            ..midnight()
        })),
    );
    // Five and six stars keep second 0.
    for text in ["* * * * *", "* * * * * *"] {
        check_parse(
            text,
            Ok(Want::Fields(Fields {
                minute: span(0, 59),
                hour: span(0, 23),
                ..midnight()
            })),
        );
    }
}

// -------------------------------------------------------------- item table

#[test]
fn second_and_minute_items() {
    for field in [Second, Minute] {
        selects(
            field,
            &[
                ("*", &span(0, 59)),
                ("0", &[0]),
                ("59", &[59]),
                ("5-8", &[5, 6, 7, 8]),
                ("7-7", &[7]),
                ("*/20", &[0, 20, 40]),
                ("*/59", &[0, 59]),
                ("*/60", &[0]),
                ("*/1", &span(0, 59)),
                ("10/20", &[10, 30, 50]),
                ("59/2", &[59]),
                ("3-10/3", &[3, 6, 9]),
                ("3-10/7", &[3, 10]),
                ("3-10/8", &[3]),
                ("50,1,50,2-4,*/30", &[0, 1, 2, 3, 4, 30, 50]),
            ],
        );
        field_rejects(field, Invalid, &["60", "0-60", "60/2", "9-8"]);
    }
}

#[test]
fn hour_items() {
    selects(
        Hour,
        &[
            ("*", &span(0, 23)),
            ("23", &[23]),
            ("22-23", &[22, 23]),
            ("*/7", &[0, 7, 14, 21]),
            ("9/5", &[9, 14, 19]),
            ("8-17/4", &[8, 12, 16]),
            ("0,12", &[0, 12]),
        ],
    );
    field_rejects(Hour, Invalid, &["24", "0-24", "22-2"]);
}

#[test]
fn day_of_month_items() {
    selects(
        DayOfMonth,
        &[
            ("*", &span(1, 31)),
            ("31", &[31]),
            ("30-31", &[30, 31]),
            // From 1, not from 0.
            ("*/10", &[1, 11, 21, 31]),
            (
                "*/2",
                &[1, 3, 5, 7, 9, 11, 13, 15, 17, 19, 21, 23, 25, 27, 29, 31],
            ),
            ("5/10", &[5, 15, 25]),
            ("10-20/5", &[10, 15, 20]),
            ("15,1", &[1, 15]),
        ],
    );
    field_rejects(DayOfMonth, Invalid, &["0", "32", "0-5", "1-32", "0/2"]);
}

#[test]
fn month_items() {
    selects(
        Month,
        &[
            ("*", &span(1, 12)),
            ("12", &[12]),
            ("3-5", &[3, 4, 5]),
            ("*/5", &[1, 6, 11]),
            ("2/3", &[2, 5, 8, 11]),
            ("2-8/3", &[2, 5, 8]),
            ("11,2", &[2, 11]),
        ],
    );
    field_rejects(Month, Invalid, &["0", "13", "0-3", "11-2"]);
}

#[test]
fn year_items() {
    // `*` alone is every year; every other text is within 2000-2100.
    check_parse("0 0 0 * * * *", Ok(Want::Fields(midnight())));
    selects(
        Year,
        &[
            ("2000", &[2000]),
            ("2100", &[2100]),
            ("2025-2027", &[2025, 2026, 2027]),
            ("*/50", &[2000, 2050, 2100]),
            ("*/1", &span(2000, 2100)),
            ("*,*", &span(2000, 2100)),
            ("*,2030", &span(2000, 2100)),
            ("2090/4", &[2090, 2094, 2098]),
            ("2001-2010/4", &[2001, 2005, 2009]),
            ("2031,2029", &[2029, 2031]),
        ],
    );
    field_rejects(
        Year,
        Invalid,
        &[
            "1999",
            "2101",
            "0",
            "25",
            "1999-2001",
            "2100-2101",
            "2027-2025",
        ],
    );
}

#[test]
fn numbers() {
    selects(
        Minute,
        &[
            ("05", &[5]),
            ("0000000000000000000000000000000000000000000000005", &[5]),
            ("+5", &[5]),
            ("+05", &[5]),
            ("+0", &[0]),
            ("+1-+3", &[1, 2, 3]),
            ("1-+3", &[1, 2, 3]),
            ("5/+20", &[5, 25, 45]),
            ("*/020", &[0, 20, 40]),
        ],
    );
    field_rejects(
        Minute,
        Invalid,
        &[
            "-5",
            "-0",
            "++5",
            "+",
            "5+",
            "+-5",
            "1--3",
            "0x5",
            "5.0",
            "1_0",
            "1e1",
            // Past 2^63 and past 2^128.
            "9223372036854775813",
            "340282366920938463463374607431768211461",
            // U+0665 and U+FF15 are digits, but not ASCII ones.
            "\u{665}",
            "\u{ff15}",
        ],
    );
}

#[test]
fn steps() {
    // The largest step is 2^63 - 1.
    selects(
        Minute,
        &[
            ("*/9223372036854775807", &[0]),
            ("7/9223372036854775807", &[7]),
            ("7-9/9223372036854775807", &[7]),
        ],
    );
    field_rejects(
        Minute,
        Invalid,
        &[
            "*/9223372036854775808",
            "7/9223372036854775808",
            "*/340282366920938463463374607431768211457",
            "*/0",
            "5/0",
            "1-5/0",
            "*/+0",
            "*/",
            "5/",
            "1-5/",
            "/",
            "/5",
            "*/-1",
            "*/5/2",
            "*/5/",
            "5//2",
            "*/a",
            "*/*",
            "*/1-2",
        ],
    );
    // A step is a number, never a name.
    field_rejects(Month, Invalid, &["*/jan"]);
    field_rejects(DayOfWeek, Invalid, &["*/mon"]);
}

#[test]
fn malformed_items() {
    for field in [Second, Minute, Hour, DayOfMonth, Month, DayOfWeek, Year] {
        field_rejects(
            field,
            Invalid,
            &[
                ",", "*,", ",*", "*,,*", "?", "L", "W", "LW", "15W", "5L", "*5", "**", "*-*",
                "*-5", "1-*", "-", "--", "x", "@", "$", "H", "*;*", "0-1-2",
            ],
        );
    }
    field_rejects(
        Minute,
        Invalid,
        &["5-", "-5", "1-5-7", "1-5-", "-1-5", "1,,2"],
    );
    field_rejects(Hour, Invalid, &["9-", "1-5-7"]);
    // No name belongs to these fields.
    for field in [Second, Minute, Hour, DayOfMonth, Year] {
        field_rejects(field, Invalid, &["jan", "mon", "MAY", "1-fri"]);
    }
}

// ------------------------------------------------------------------- names

#[test]
fn month_names() {
    let names = [
        ("january", 3),
        ("february", 3),
        ("march", 3),
        ("april", 3),
        ("may", 3),
        ("june", 3),
        ("july", 3),
        ("august", 3),
        ("september", 3),
        ("october", 3),
        ("november", 3),
        ("december", 3),
    ];
    for (i, (name, shortest)) in names.into_iter().enumerate() {
        let month = [i as i32 + 1];
        for length in shortest..=name.len() {
            selects(Month, &[(&name[..length], &month)]);
        }
        for length in 1..shortest {
            field_rejects(Month, Invalid, &[&name[..length]]);
        }
        field_rejects(Month, Invalid, &[&format!("{name}s")]);
    }
    selects(
        Month,
        &[
            ("JAN", &[1]),
            ("Sept", &[9]),
            ("dEcEmBeR", &[12]),
            ("jun-aug", &[6, 7, 8]),
            ("june-8", &[6, 7, 8]),
            ("6-AUGUST", &[6, 7, 8]),
            ("jan/4", &[1, 5, 9]),
            ("oct/2", &[10, 12]),
            ("jan-dec/5", &[1, 6, 11]),
            ("may,Feb,9", &[2, 5, 9]),
        ],
    );
    field_rejects(
        Month,
        Invalid,
        &[
            "mon", "nov-feb", "jann", "janx", "jan.", "+jan", "jan1", "jan-", "-jan", "jaN-foo",
        ],
    );
}

#[test]
fn weekday_names() {
    let names = [
        "sunday",
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
    ];
    for (day, name) in names.into_iter().enumerate() {
        for length in 2..=name.len() {
            selects(DayOfWeek, &[(&name[..length], &[day as i32])]);
        }
        field_rejects(DayOfWeek, Invalid, &[&name[..1], &format!("{name}s")]);
    }
    selects(
        DayOfWeek,
        &[
            ("MO", &[1]),
            ("Thurs", &[4]),
            ("SUNDAY", &[0]),
            ("mon-fri", &[1, 2, 3, 4, 5]),
            ("mo-5", &[1, 2, 3, 4, 5]),
            ("2-we", &[2, 3]),
            ("sun-tue", &[0, 1, 2]),
            ("mon-fri/2", &[1, 3, 5]),
            ("mon,wed,FRI", &[1, 3, 5]),
        ],
    );
    field_rejects(
        DayOfWeek,
        Invalid,
        // `sun` is 0, below any other day. `mar` is a month.
        &["fri-mon", "fri-sun", "sat-sun", "mar", "thu-tu", "frid4y"],
    );
}

#[test]
fn dotted_capital_i() {
    // U+0130 stands for `i` on the server.
    field_rejects(
        DayOfWeek,
        Unsupported,
        &[
            "FR\u{130}",
            "fr\u{130}",
            "Fr\u{130}day",
            "mon-FR\u{130}",
            "FR\u{130}/2",
            "1,FR\u{130}",
        ],
    );
    field_rejects(
        Month,
        Unsupported,
        &["APR\u{130}L", "apr\u{130}", "jan-APR\u{130}"],
    );
    // Not a name of the field either way.
    field_rejects(Month, Invalid, &["FR\u{130}", "\u{130}", "JAN\u{130}"]);
    field_rejects(
        DayOfWeek,
        Invalid,
        &["APR\u{130}L", "MON\u{130}", "+FR\u{130}"],
    );
    field_rejects(Minute, Invalid, &["FR\u{130}", "\u{130}"]);
    // Dotless i (U+0131) is another letter.
    field_rejects(DayOfWeek, Invalid, &["FR\u{131}"]);
    // An invalid part elsewhere wins, whichever comes first.
    rejects(
        Invalid,
        &[
            "60 0 * * FR\u{130}",
            "0 0 * * FR\u{130} 1999",
            "0 0 * * FR\u{130},8",
            "0 0 * * FR\u{130}/0",
            "0 0 * APR\u{130} 8",
            "0 0 * FR\u{130}",
            // Friday to Monday, once the name is read.
            "0 0 * * FR\u{130}-mon",
        ],
    );
}

// --------------------------------------------------------------- weekday 7

#[test]
fn day_of_week_seven() {
    selects(
        DayOfWeek,
        &[
            ("*", &span(0, 6)),
            ("0", &[0]),
            ("7", &[0]),
            ("07", &[0]),
            ("0,7", &[0]),
            ("7-7", &[0]),
            ("5-7", &[0, 5, 6]),
            ("6-7", &[0, 6]),
            ("1-7", &span(0, 6)),
            ("0-7", &span(0, 6)),
            ("sat-7", &[0, 6]),
            ("sun-7", &span(0, 6)),
            ("3,7", &[0, 3]),
            // The step runs before 7 becomes 0.
            ("7/2", &[0]),
            ("7/1", &[0]),
            ("1-7/2", &[0, 1, 3, 5]),
            ("1-7/3", &[0, 1, 4]),
            ("1-7/4", &[1, 5]),
            ("2-7/5", &[0, 2]),
            ("0-7/7", &[0]),
            ("0-7/2", &[0, 2, 4, 6]),
            // `*` and `a/n` run up to 7, not 6.
            ("*/7", &[0]),
            ("*/6", &[0, 6]),
            ("*/2", &[0, 2, 4, 6]),
            ("*/3", &[0, 3, 6]),
            ("*/1", &span(0, 6)),
            ("1/2", &[0, 1, 3, 5]),
            ("mon/2", &[0, 1, 3, 5]),
            ("1/1", &span(0, 6)),
            ("5/2", &[0, 5]),
            ("fri/2", &[0, 5]),
            ("sat/1", &[0, 6]),
            ("6/2", &[6]),
            ("3/4", &[0, 3]),
        ],
    );
    field_rejects(
        DayOfWeek,
        Invalid,
        &["8", "7-0", "7-1", "7-sun", "0-8", "8/2"],
    );
}

// ----------------------------------------------------------- @ names

#[test]
fn at_names() {
    let first_of_month = Fields {
        day_of_month: vec![1],
        ..midnight()
    };
    let new_year = Fields {
        month: vec![1],
        ..first_of_month.clone()
    };
    let sundays = Fields {
        day_of_week: vec![0],
        ..midnight()
    };
    let hourly = Fields {
        hour: span(0, 23),
        ..midnight()
    };
    for (text, want) in [
        ("@yearly", new_year.clone()),
        ("@annually", new_year),
        ("@monthly", first_of_month),
        ("@weekly", sundays),
        ("@daily", midnight()),
        ("@midnight", midnight()),
        ("@hourly", hourly),
    ] {
        check_parse(text, Ok(Want::Fields(want.clone())));
        // Trimming, a prefix and a comment come off first.
        let dressed = format!("\t CRON_TZ=UTC  {text} # c ");
        let want = Fields {
            zone: Some("UTC"),
            comment: "c".to_string(),
            ..want
        };
        check_parse(&dressed, Ok(Want::Fields(want)));
    }
    rejects(
        Invalid,
        &[
            "@Daily",
            "@DAILY",
            "@reboot",
            "@fortnightly",
            "@",
            "@daily 2030",
            "@daily @daily",
            "@ daily",
            "daily",
            "0 @daily",
            "@Every 5m",
            "@EVERY 5m",
            "@ every 5m",
            "@ever 5m",
        ],
    );
}

// ---------------------------------------------------------------- comments

#[test]
fn comments() {
    for (text, comment) in [
        ("0 0 * * * # note", "note"),
        ("0 0 * * *#note", "note"),
        ("0 0 * * * #", ""),
        ("0 0 * * * #  \t two words \u{a0} ", "two words"),
        ("0 0 * * * # a # b #", "a # b #"),
        ("0 0 * * * # TZ=UTC 60 FR\u{130}", "TZ=UTC 60 FR\u{130}"),
        ("0 0 * * * ## x", "# x"),
        ("@daily#c", "c"),
    ] {
        check_parse(text, Ok(Want::Fields(commented(comment))));
    }
    // Not "the third Friday".
    check_parse(
        "0 0 * * 5#3",
        Ok(Want::Fields(Fields {
            day_of_week: vec![5],
            ..commented("3")
        })),
    );
    // The rest of the fields are lost to the comment.
    rejects(
        Invalid,
        &["0 0 # * * *", "#", "# 0 0 * * *", "0 0 * *# *", "#@daily"],
    );
}

#[test]
fn comment_length() {
    // 200 bytes at most, counted after trimming.
    let long = "x".repeat(200);
    let accented = "\u{e9}".repeat(100);
    for comment in [&long, &accented] {
        for text in ["0 0 * * *", "@daily"] {
            check_parse(
                &format!("{text} # {comment} \t"),
                Ok(Want::Fields(commented(comment))),
            );
            check_parse(&format!("{text} # {comment}x"), Err(Invalid));
        }
    }
    // Inner spaces count.
    let spaced = format!("a{}b", " ".repeat(199));
    check_parse(&format!("@daily #{spaced}"), Err(Invalid));
    // An `@every` string has no such limit.
    check_parse("@every 5m # why not", Ok(Want::Every(300, 0, "why not")));
    let longer: &'static str = "x".repeat(1000).leak();
    check_parse(
        &format!("@every 5m #{longer}"),
        Ok(Want::Every(300, 0, longer)),
    );
    check_parse(&format!("0 0 * * FR\u{130} #{longer}"), Err(Invalid));
}

// --------------------------------------------------------------- whitespace

#[test]
fn unicode_whitespace() {
    // Every kind of White_Space outside the prefix.
    for space in [
        '\t', '\n', '\u{b}', '\u{c}', '\r', ' ', '\u{85}', '\u{a0}', '\u{1680}', '\u{2000}',
        '\u{2003}', '\u{200a}', '\u{2028}', '\u{2029}', '\u{202f}', '\u{205f}', '\u{3000}',
    ] {
        let s = space;
        check_parse(
            &format!("{s}0{s}0{s}{s}*{s}* {s}*{s}#{s}c{s}"),
            Ok(Want::Fields(commented("c"))),
        );
        check_parse(&format!("{s}@every 5m{s}"), Ok(Want::Every(300, 0, "")));
        check_parse(
            &format!("{s}TZ=UTC {s}@daily{s}"),
            Ok(Want::Fields(zoned("UTC"))),
        );
    }
    // These are not White_Space.
    for other in [
        '\u{0}', '\u{1c}', '\u{1f}', '\u{180e}', '\u{200b}', '\u{2060}', '\u{feff}',
    ] {
        check_parse(&format!("0{other}0 * * *"), Err(Invalid));
        check_parse(&format!("{other}0 0 * * *"), Err(Invalid));
        check_parse(&format!("@daily{other}"), Err(Invalid));
    }
}

#[test]
fn input_limit() {
    // 9 bytes of fields.
    let padded = |spaces: usize| format!("0 0 * * *{}", " ".repeat(spaces));
    check_parse(&padded(1015), Ok(Want::Fields(midnight())));
    // One more byte, although it would be trimmed.
    check_parse(&padded(1016), Err(InputLimit));
    // Bytes, not characters: 9 + 508 * 2 = 1025.
    let wide = format!("0 0 * * *{}", "\u{a0}".repeat(508));
    check_parse(&wide, Err(InputLimit));
    check_parse(&"x".repeat(1024), Err(Invalid));
    check_parse(&"x".repeat(1025), Err(InputLimit));
}

// ------------------------------------------------------------- zone prefix

#[test]
fn zone_prefix() {
    for (text, zone) in [
        ("TZ=UTC 0 0 * * *", "UTC"),
        ("CRON_TZ=UTC 0 0 * * *", "UTC"),
        ("  TZ=America/New_York   0 0 * * *  ", "America/New_York"),
        ("CRON_TZ=Asia/Kolkata @daily", "Asia/Kolkata"),
        ("TZ=UTC \t0 0 * * *", "UTC"),
        // The name is not checked, and runs to U+0020 whatever is in it.
        ("TZ=no-such-zone 0 0 * * *", "no-such-zone"),
        ("TZ=Etc/GMT+5 0 0 * * *", "Etc/GMT+5"),
        ("TZ=a=b 0 0 * * *", "a=b"),
        ("TZ=CRON_TZ=UTC 0 0 * * *", "CRON_TZ=UTC"),
        ("TZ=UTC#1 0 0 * * *", "UTC#1"),
        ("TZ=UTC\t0 0 0 * * *", "UTC\t0"),
        ("TZ=\t 0 0 * * *", "\t"),
        ("TZ=\u{e9} 0 0 * * *", "\u{e9}"),
    ] {
        check_parse(text, Ok(Want::Fields(zoned(zone))));
    }
    rejects(
        Invalid,
        &[
            "TZ=UTC",
            "TZ=UTC ",
            "TZ=",
            "TZ= ",
            "CRON_TZ=",
            "TZ=UTC\t@daily",
            "TZ=UTC\u{a0}@daily",
            "TZ=UTC # 0 0 * * *",
            "TZ=UTC 0 0 * *",
            // A second prefix is only a bad field.
            "TZ=UTC TZ=UTC 0 0 * * *",
            // Neither of these is a prefix.
            "tz=UTC 0 0 * * *",
            "Cron_TZ=UTC 0 0 * * *",
            "CRON_TZ UTC 0 0 * * *",
            "TZ =UTC 0 0 * * *",
            "0 0 * * * TZ=UTC",
        ],
    );
}

#[test]
fn unsupported_zone_prefix() {
    rejects(
        Unsupported,
        &[
            // An empty name.
            "TZ= 0 0 * * *",
            "CRON_TZ= 0 0 * * *",
            "TZ= @daily",
            // A prefix on an interval.
            "TZ=UTC @every 5m",
            "CRON_TZ=America/New_York  @every 1h/5m # c",
            "TZ= @every 5m",
        ],
    );
    rejects(
        Invalid,
        &[
            "TZ= 60 0 * * *",
            "TZ= 0 0 * *",
            "TZ= #0 0 * * *",
            "TZ=UTC @every",
            "TZ=UTC @every 0",
            "TZ=UTC @every 5m/5m",
            "TZ=UTC @every 5x",
        ],
    );
    check_parse(&format!("TZ= 0 0 * * * #{}", "x".repeat(201)), Err(Invalid));
}

#[test]
fn spec_zone_agreement() {
    // `(cron strings, the class or the agreed name)`.
    type Case = (
        &'static [&'static str],
        Result<Option<&'static str>, RefError>,
    );
    let cases: &[Case] = &[
        (&[], Ok(None)),
        (&["0 0 * * *"], Ok(None)),
        (&["@every 5m"], Ok(None)),
        (&["0 0 * * *", "@every 5m", "@daily"], Ok(None)),
        (&["TZ=UTC 0 0 * * *"], Ok(Some("UTC"))),
        // The two spellings of the prefix are the same rule.
        (
            &["TZ=UTC 0 0 * * *", "CRON_TZ=UTC @hourly"],
            Ok(Some("UTC")),
        ),
        (&["TZ=no-such-zone @daily"], Ok(Some("no-such-zone"))),
        // Different names.
        (&["TZ=UTC @daily", "TZ=Europe/London @daily"], Err(Invalid)),
        (
            &["TZ=UTC @daily", "TZ=UTC @hourly", "TZ=Asia/Tokyo @daily"],
            Err(Invalid),
        ),
        // Names are compared as text.
        (&["TZ=UTC @daily", "TZ=utc @daily"], Err(Invalid)),
        (&["TZ=UTC @daily", "TZ=Etc/UTC @daily"], Err(Invalid)),
        // Some with and some without, in either order.
        (&["TZ=UTC @daily", "@daily"], Err(Invalid)),
        (&["@daily", "TZ=UTC @daily"], Err(Invalid)),
        // An interval counts as carrying none.
        (&["TZ=UTC @daily", "@every 5m"], Err(Invalid)),
        (&["@every 5m", "TZ=UTC @daily"], Err(Invalid)),
        // A string that is rejected alone.
        (&["@daily", "60 0 * * *"], Err(Invalid)),
        (&["@daily", "@every 1.5h"], Err(Unsupported)),
        (&["TZ=UTC @daily", "TZ=UTC @every 5m"], Err(Unsupported)),
    ];
    for (texts, want) in cases {
        check_spec(&cron(texts), *want);
    }
    // Calendars, intervals and exclusions carry no name.
    let mixed = RefSpec {
        calendars: vec![calendar(rg(9, 9), rg(0, 0))],
        intervals: vec![(60, 0)],
        excludes: vec![calendar(rg(9, 9), rg(0, 0))],
        ..cron(&["TZ=UTC @daily"])
    };
    check_spec(&mixed, Ok(Some("UTC")));
}

#[test]
fn spec_limits() {
    check_spec(&cron(&["@daily"; 1024]), Ok(None));
    check_spec(&cron(&["@daily"; 1025]), Err(InputLimit));
    let long = "x".repeat(1025);
    check_spec(&cron(&["@daily", &long]), Err(InputLimit));
}

// ------------------------------------------------------------------ @every

#[test]
fn every_units() {
    everies(&[
        ("1s", 1, 0),
        ("90s", 90, 0),
        ("1m", 60, 0),
        ("1h", 3_600, 0),
        ("1d", 86_400, 0),
        ("7d", 604_800, 0),
        ("1000ms", 1, 0),
        ("1000000us", 1, 0),
        ("1000000\u{b5}s", 1, 0),
        ("1000000\u{3bc}s", 1, 0),
        ("1000000000ns", 1, 0),
        // Compound, in any order and with repeats.
        ("1h30m", 5_400, 0),
        ("1d2h3m4s", 93_784, 0),
        ("30m1h", 5_400, 0),
        ("1m1m1m", 180, 0),
        ("999ms1us999us", 1, 0),
        ("0d0h5m0s", 300, 0),
        ("+5m", 300, 0),
        ("005m", 300, 0),
    ]);
}

#[test]
fn every_phases() {
    everies(&[
        ("1h/15m", 3_600, 900),
        ("90m/1h29m59s", 5_400, 5_399),
        ("7d/4d", 604_800, 345_600),
        // No phase.
        ("1h/", 3_600, 0),
        // Zero in every accepted spelling.
        ("1h/0", 3_600, 0),
        ("1h/+0", 3_600, 0),
        ("1h/-0", 3_600, 0),
        ("1h/0s", 3_600, 0),
        ("1h/-0s", 3_600, 0),
        ("1h/-0h00m", 3_600, 0),
        ("1h/+15m", 3_600, 900),
    ]);
}

#[test]
fn every_truncates_to_seconds() {
    everies(&[
        ("1500ms", 1, 0),
        ("1999999999ns", 1, 0),
        ("1h/999ms", 3_600, 0),
        ("1h/1999ms", 3_600, 1),
        // 1.2 s is below 1.5 s, and then 1 modulo 1 is 0.
        ("1500ms/1200ms", 1, 0),
        ("2999ms/2998ms", 2, 0),
        ("2999ms/1998ms", 2, 1),
        ("10s1ns/10s", 10, 0),
    ]);
    // The comparison comes before the truncation.
    every_rejects(
        Invalid,
        &["1200ms/1500ms", "1500ms/1500ms", "999ms", "999999999ns"],
    );
}

#[test]
fn every_largest_values() {
    // 2^63 - 1 ns is 9223372036.854775807 s, which is
    // 106751 d 23 h 47 min 16.854775807 s.
    everies(&[
        ("9223372036854775807ns", 9_223_372_036, 0),
        ("106751d23h47m16s854ms775us807ns", 9_223_372_036, 0),
        ("106751d", 9_223_286_400, 0),
        ("9223372036s", 9_223_372_036, 0),
        (
            "9223372036854775807ns/9223372035s",
            9_223_372_036,
            9_223_372_035,
        ),
        (
            "9223372036854775807ns/9223372036854775806ns",
            9_223_372_036,
            0,
        ),
        ("0000000000000000000000000000000000000000000060s", 60, 0),
    ]);
    every_rejects(
        Invalid,
        &[
            "9223372036854775808ns",
            "106751d23h47m16s854ms775us808ns",
            "9223372036854775807ns1ns",
            "9223372037s",
            "106752d",
            "106751d106751d",
            "9223372036854775807ns/9223372036854775807ns",
            "1h/9223372036854775808ns",
            // 2^64 and 2^128, where a narrow sum would wrap.
            "18446744073709551616ns",
            "18446744073709551616s",
            "340282366920938463463374607431768211456ns1s",
            "340282366920938463463374607431768211457d",
        ],
    );
}

#[test]
fn every_invalid() {
    rejects(
        Invalid,
        &[
            "@every",
            "@every ",
            "@every\t5m",
            "@every\u{a0}5m",
            "@every/5m",
            "@every5m",
            "@everything",
            "@every #5m",
            // What follows the first space is not trimmed or split.
            "@every  5m",
            "@every \t5m",
            "@every 5m 5m",
            "@every 5m /1m",
            "@every 5m/ 1m",
            "@every 1h /",
        ],
    );
    every_rejects(
        Invalid,
        &[
            // Below one second.
            "0", "0s", "+0", "-0", "1ns", "0/0", // Not below the interval.
            "1h/1h", "1h/60m", "1h/2h", // Signs.
            "-5m", "-1ns", "1h/-1m", "1h/-1ns", "++5m", "--0", "+-5m", "5m-1m", "1h+5m", "+", "-",
            "1h/-", // Units and digits.
            "5", "05", "00", "5m5", "m", "5M", "5S", "5H", "5D", "5w", "5min", "5sec", "5 m",
            "1h 5m", "5\u{b5}", "5\u{b5}m", "\u{665}m", "5m,", "*", "5e3s", "0x5s", "1h/00",
            // Slashes.
            "/", "/5m", "1h/5m/", "1h/5m/1m", "1h//5m", "1h/x",
        ],
    );
}

#[test]
fn every_fractions() {
    every_rejects(
        Unsupported,
        &[
            "1.5h",
            ".5d",
            "1.h",
            "1.0s",
            "+1.5h",
            "1h1.5m",
            "1.5h30m",
            "1h/1.5m",
            "1.5h/",
            "1.5h/0.5h",
            // The value is not examined.
            "0.1s",
            "0.0s",
            "-1.5h",
            "1h/-1.5m",
            "1h/1.5h",
            "1.5h/9h",
            "999999999999999999999.5d",
            "9223372036854775808ns1.5s",
            // The other value is unknown, so 500ms is not compared.
            "500ms/1.5s",
            "0/.1s",
        ],
    );
    every_rejects(
        Invalid,
        &[
            // No digit, no unit, or two points.
            ".s",
            ".",
            "1.5",
            "0.0",
            "1.5.5s",
            "1..5s",
            "1.5hx",
            "1.5h5",
            "-.h",
            // The other duration is invalid by itself.
            "1.5h/x",
            "x/1.5h",
            "1.5h/-1m",
            "-1h/1.5m",
            "1.5h/106752d",
            "1.5h/1m/1m",
        ],
    );
}

#[test]
fn every_longer_first_word() {
    rejects(
        Unsupported,
        &[
            "@everything 90m",
            "@every5m 5m",
            "@every/ 5m",
            "@every\t5m 5m",
            "@every\u{a0} 5m",
            "@everything 90m/5m # c",
            "@everything 1.5h",
        ],
    );
    rejects(
        Invalid,
        &[
            "@everything x",
            "@everything 0",
            "@everything 5m 5m",
            "@everything 5m/5m",
            "@everything 106752d",
        ],
    );
}

// ------------------------------------------------------------ local labels

#[test]
fn day_fields_are_conjoined() {
    // 2025-06-13 is a Friday.
    let friday_13th = "0 0 13 * fri";
    for (label, want) in [
        ("2023-01-13T00:00:00", true),
        ("2023-10-13T00:00:00", true),
        ("2024-09-13T00:00:00", true),
        ("2024-12-13T00:00:00", true),
        ("2025-06-13T00:00:00", true),
        ("2026-02-13T00:00:00", true),
        ("2026-03-13T00:00:00", true),
        ("2026-11-13T00:00:00", true),
        // The 13th on a Sunday, and Fridays on other days.
        ("2025-07-13T00:00:00", false),
        ("2025-06-06T00:00:00", false),
        ("2025-06-20T00:00:00", false),
        // The right day at other times.
        ("2025-06-13T00:00:01", false),
        ("2025-06-13T00:01:00", false),
        ("2025-06-13T01:00:00", false),
    ] {
        check_local(friday_13th, label, want);
    }
    // Monday the 1st to the 7th is the first Monday.
    check_local("0 9 1-7 * 1", "2025-06-02T09:00:00", true);
    check_local("0 9 1-7 * 1", "2025-06-09T09:00:00", false);
    check_local("0 9 1-7 * 1", "2025-06-03T09:00:00", false);
}

#[test]
fn local_labels() {
    for (text, label, want) in [
        // 2025-06-15 is a Sunday.
        ("0 0 * * 7", "2025-06-15T00:00:00", true),
        ("0 0 * * 7", "2025-06-14T00:00:00", false),
        ("0 0 * * 5-7", "2025-06-15T00:00:00", true),
        ("0 0 * * 5-7", "2025-06-16T00:00:00", false),
        // Without a second field the second is 0.
        ("* * * * *", "2025-06-15T13:07:00", true),
        ("* * * * *", "2025-06-15T13:07:30", false),
        ("30 7 13 * * * *", "2025-06-15T13:07:30", true),
        ("30 7 13 * * * *", "2025-06-15T13:07:00", false),
        // Leap days. 2100 is not a leap year.
        ("0 0 29 2 *", "2024-02-29T00:00:00", true),
        ("0 0 29 2 *", "2025-03-01T00:00:00", false),
        ("0 0 29 2 *", "2100-03-01T00:00:00", false),
        ("0 0 31 * *", "2025-05-01T00:00:00", false),
        // The bounds of a spec are not applied to a label.
        ("0 0 * * *", "1950-01-01T00:00:00", true),
        ("0 0 * * *", "2150-01-01T00:00:00", true),
        ("0 0 * * * *", "1999-12-31T00:00:00", true),
        ("0 0 * * * */1", "1999-12-31T00:00:00", false),
        ("0 0 * * * */1", "2000-01-01T00:00:00", true),
        ("0 0 * * * *,*", "2101-01-01T00:00:00", false),
        ("0 0 1 1 * 2025,2027", "2025-01-01T00:00:00", true),
        ("0 0 1 1 * 2025,2027", "2026-01-01T00:00:00", false),
        // The prefix plays no part in the label.
        ("TZ=Asia/Tokyo 0 9 * * *", "2025-01-01T09:00:00", true),
    ] {
        check_local(text, label, want);
    }
}

// ------------------------------------------------------- evaluation in UTC

#[test]
fn utc_times() {
    // Every Friday the 13th from 2023 to 2026.
    check_times(
        &cron(&["0 0 13 * fri"]),
        None,
        None,
        win("2023-01-01T00:00:00", "2027-01-01T00:00:00"),
        &[
            "2023-01-13T00:00:00",
            "2023-10-13T00:00:00",
            "2024-09-13T00:00:00",
            "2024-12-13T00:00:00",
            "2025-06-13T00:00:00",
            "2026-02-13T00:00:00",
            "2026-03-13T00:00:00",
            "2026-11-13T00:00:00",
        ],
    );
    // 2025-01-05 is a Sunday.
    check_times(
        &cron(&["@weekly"]),
        None,
        None,
        win("2025-01-01T00:00:00", "2025-01-19T00:00:00"),
        &["2025-01-05T00:00:00", "2025-01-12T00:00:00"],
    );
    check_times(
        &cron(&["@monthly"]),
        None,
        None,
        win("2025-01-01T00:00:00", "2025-04-01T00:00:00"),
        &[
            "2025-01-01T00:00:00",
            "2025-02-01T00:00:00",
            "2025-03-01T00:00:00",
        ],
    );
    check_times(
        &cron(&["@hourly"]),
        None,
        None,
        win("2024-12-31T22:30:00", "2025-01-01T01:00:01"),
        &[
            "2024-12-31T23:00:00",
            "2025-01-01T00:00:00",
            "2025-01-01T01:00:00",
        ],
    );
    check_times(
        &cron(&["*/30 59 23 28-29 feb * 2024"]),
        None,
        None,
        win("2023-01-01T00:00:00", "2026-01-01T00:00:00"),
        &[
            "2024-02-28T23:59:00",
            "2024-02-28T23:59:30",
            "2024-02-29T23:59:00",
            "2024-02-29T23:59:30",
        ],
    );
    // No February has 30 days.
    check_times(
        &cron(&["0 0 30 2 *"]),
        None,
        None,
        win("2024-01-01T00:00:00", "2032-01-01T00:00:00"),
        &[],
    );
    // An explicit UTC prefix.
    check_times(
        &cron(&["TZ=UTC 0 9 * * *"]),
        Some("UTC"),
        None,
        win("2025-01-01T00:00:00", "2025-01-03T00:00:00"),
        &["2025-01-01T09:00:00", "2025-01-02T09:00:00"],
    );
}

#[test]
fn every_times() {
    // 2025-01-01 is 20089 days, or 321424 periods of 90 minutes, after 1970.
    check_times(
        &cron(&["@every 90m/15m"]),
        None,
        None,
        win("2025-01-01T00:00:00", "2025-01-01T05:00:00"),
        &[
            "2025-01-01T00:15:00",
            "2025-01-01T01:45:00",
            "2025-01-01T03:15:00",
            "2025-01-01T04:45:00",
        ],
    );
    // 1970-01-01 was a Thursday, so four days on is a Monday.
    for zone in [None, NEW_YORK] {
        check_times(
            &cron(&["@every 7d/4d"]),
            zone,
            None,
            win("2025-01-01T00:00:00", "2025-01-20T00:00:00"),
            &["2025-01-06T00:00:00", "2025-01-13T00:00:00"],
        );
    }
    check_times(
        &cron(&["@every 1500ms/1200ms"]),
        None,
        None,
        win("2025-01-01T00:00:00", "2025-01-01T00:00:03"),
        &[
            "2025-01-01T00:00:00",
            "2025-01-01T00:00:01",
            "2025-01-01T00:00:02",
        ],
    );
    check_times(
        &cron(&["@every 1d"]),
        None,
        None,
        win("1969-12-30T00:00:00", "1970-01-03T00:00:00"),
        &["1970-01-01T00:00:00", "1970-01-02T00:00:00"],
    );
}

#[test]
fn union_with_other_members() {
    // Friday 3 to Monday 6 January 2025. No hour of Sunday survives.
    let sunday = RefCalendar {
        day_of_week: vec![rg(0, 0)],
        ..calendar(rg(0, 23), rg(0, 59))
    };
    let saturday_noon = RefCalendar {
        day_of_week: vec![rg(6, 6)],
        ..calendar(rg(12, 12), rg(0, 0))
    };
    let spec = RefSpec {
        calendars: vec![saturday_noon],
        intervals: vec![(43_200, 21_600)],
        excludes: vec![sunday],
        ..cron(&["0 9 * * mon-fri", "@every 1d/6h", "0 10 * * 7"])
    };
    check_times(
        &spec,
        None,
        None,
        win("2025-01-03T00:00:00", "2025-01-07T00:00:00"),
        &[
            "2025-01-03T06:00:00",
            "2025-01-03T09:00:00",
            "2025-01-03T18:00:00",
            "2025-01-04T06:00:00",
            "2025-01-04T12:00:00",
            "2025-01-04T18:00:00",
            "2025-01-06T06:00:00",
            "2025-01-06T09:00:00",
            "2025-01-06T18:00:00",
        ],
    );
}

#[test]
fn bounds() {
    let daily = || cron(&["0 0 * * *"]);
    // The lower bound is 1970 unless the spec has a start.
    let w = win("1969-12-30T00:00:00", "1970-01-03T00:00:00");
    check_times(
        &daily(),
        None,
        None,
        w.clone(),
        &["1970-01-01T00:00:00", "1970-01-02T00:00:00"],
    );
    let early = RefSpec {
        start: Some(at("1969-12-31T00:00:00")),
        ..daily()
    };
    check_times(
        &early,
        None,
        None,
        w,
        &[
            "1969-12-31T00:00:00",
            "1970-01-01T00:00:00",
            "1970-01-02T00:00:00",
        ],
    );
    // The bound is an instant: 19:00 on 31 December in New York is allowed.
    check_times(
        &cron(&["TZ=America/New_York 0 * * * *"]),
        NEW_YORK,
        None,
        win("1969-12-31T22:00:00", "1970-01-01T02:00:00"),
        &["1970-01-01T00:00:00", "1970-01-01T01:00:00"],
    );
    // Both ends are inclusive.
    let bounded = RefSpec {
        start: Some(at("2025-01-02T00:00:00")),
        end: Some(at("2025-01-03T00:00:00")),
        ..daily()
    };
    check_times(
        &bounded,
        None,
        None,
        win("2025-01-01T00:00:00", "2025-01-09T00:00:00"),
        &["2025-01-02T00:00:00", "2025-01-03T00:00:00"],
    );
}

#[test]
fn years() {
    let from_1998 = |text: &str| RefSpec {
        start: Some(at("1998-01-01T00:00:00")),
        ..cron(&[text])
    };
    let w = win("1998-01-01T00:00:00", "2002-01-01T00:00:00");
    // `*` selects years before 2000. A range in any other form does not.
    for text in ["0 0 1 1 *", "0 0 1 1 * *", "0 0 0 1 1 * *", "@yearly"] {
        check_times(
            &from_1998(text),
            None,
            None,
            w.clone(),
            &[
                "1998-01-01T00:00:00",
                "1999-01-01T00:00:00",
                "2000-01-01T00:00:00",
                "2001-01-01T00:00:00",
            ],
        );
    }
    for text in ["0 0 1 1 * */1", "0 0 1 1 * *,*", "0 0 1 1 * 2000-2100"] {
        check_times(
            &from_1998(text),
            None,
            None,
            w.clone(),
            &["2000-01-01T00:00:00", "2001-01-01T00:00:00"],
        );
    }
    check_times(
        &cron(&["0 0 1 1 * 2001,2005-2007,2098/2"]),
        None,
        None,
        win("1970-01-01T00:00:00", "2200-01-01T00:00:00"),
        &[
            "2001-01-01T00:00:00",
            "2005-01-01T00:00:00",
            "2006-01-01T00:00:00",
            "2007-01-01T00:00:00",
            "2098-01-01T00:00:00",
            "2100-01-01T00:00:00",
        ],
    );
}

#[test]
fn end_of_2100() {
    let w = || win("2100-12-31T09:00:00", "2102-01-01T00:00:00");
    check_times(
        &cron(&["59 59 23 * * * *", "@every 1d/23h"]),
        None,
        None,
        w(),
        &["2100-12-31T23:00:00", "2100-12-31T23:59:59"],
    );
    // Auckland is at +13, so 23:00 on 31 December is 10:00Z. The label
    // 2101-01-01T00:00 is an instant in 2100, and is not matched.
    check_times(
        &cron(&["TZ=Pacific/Auckland 0 * * * *"]),
        AUCKLAND,
        None,
        w(),
        &["2100-12-31T09:00:00", "2100-12-31T10:00:00"],
    );
    // 00:00, 01:00 and 12:00 on 1 January 2101 there, also when shifted.
    for policy in [None, Some((RefGap::ShiftForward, RefOverlap::Earlier))] {
        check_absent(
            &cron(&["TZ=Pacific/Auckland 0 * * * *"]),
            AUCKLAND,
            policy,
            &[
                "2100-12-31T11:00:00",
                "2100-12-31T12:00:00",
                "2100-12-31T23:00:00",
            ],
        );
    }
    // New York is at -5. The last instant is 18:59:59 there.
    check_times(
        &cron(&["TZ=America/New_York 0 17-20 * * *"]),
        NEW_YORK,
        None,
        w(),
        &["2100-12-31T22:00:00", "2100-12-31T23:00:00"],
    );
}

// ----------------------------------------------------- evaluation in zones

#[test]
fn new_york_gap() {
    // EST is -5 and EDT is -4. 2025-03-09 has no 02:30.
    let spec = cron(&["TZ=America/New_York 30 2 * * *"]);
    let w = || win("2025-03-08T00:00:00", "2025-03-11T00:00:00");
    let (before, after) = ("2025-03-08T07:30:00", "2025-03-10T06:30:00");
    check_absent(
        &spec,
        NEW_YORK,
        None,
        &[
            "2025-03-09T06:30:00",
            "2025-03-09T07:00:00",
            "2025-03-09T07:30:00",
        ],
    );
    check_times(&spec, NEW_YORK, None, w(), &[before, after]);
    for (gap, moved) in [
        // The offset before the gap, the offset after it, and the change.
        (RefGap::ShiftForward, "2025-03-09T07:30:00"),
        (RefGap::ShiftBackward, "2025-03-09T06:30:00"),
        (RefGap::Transition, "2025-03-09T07:00:00"),
    ] {
        check_times(
            &spec,
            NEW_YORK,
            Some((gap, RefOverlap::Both)),
            w(),
            &[before, moved, after],
        );
    }
}

#[test]
fn new_york_overlap() {
    // 2025-11-02 has two 01:30s, first in EDT and then in EST.
    let spec = cron(&["CRON_TZ=America/New_York 30 1 * * *"]);
    let w = || win("2025-11-01T00:00:00", "2025-11-04T00:00:00");
    let (before, after) = ("2025-11-01T05:30:00", "2025-11-03T06:30:00");
    let (first, second) = ("2025-11-02T05:30:00", "2025-11-02T06:30:00");
    check_times(&spec, NEW_YORK, None, w(), &[before, first, second, after]);
    let with = |overlap| Some((RefGap::Skip, overlap));
    check_times(
        &spec,
        NEW_YORK,
        with(RefOverlap::Earlier),
        w(),
        &[before, first, after],
    );
    check_times(
        &spec,
        NEW_YORK,
        with(RefOverlap::Later),
        w(),
        &[before, second, after],
    );
    check_times(
        &spec,
        NEW_YORK,
        with(RefOverlap::Skip),
        w(),
        &[before, after],
    );
}

#[test]
fn london_gap_and_overlap() {
    // The changes are at 01:00Z on 30 March and 26 October 2025.
    let spec = cron(&["TZ=Europe/London 30 1 * * *"]);
    check_times(
        &spec,
        LONDON,
        None,
        win("2025-03-29T00:00:00", "2025-04-01T00:00:00"),
        &["2025-03-29T01:30:00", "2025-03-31T00:30:00"],
    );
    check_times(
        &spec,
        LONDON,
        None,
        win("2025-10-25T00:00:00", "2025-10-27T12:00:00"),
        &[
            "2025-10-25T00:30:00",
            "2025-10-26T00:30:00",
            "2025-10-26T01:30:00",
            "2025-10-27T01:30:00",
        ],
    );
}

#[test]
fn lord_howe_half_hour_changes() {
    // +11 to +10:30 at 15:00Z on 5 April 2025, so 01:30 to 02:00 repeats.
    check_times(
        &cron(&["TZ=Australia/Lord_Howe */15 1 6 4 *"]),
        LORD_HOWE,
        None,
        win("2025-04-05T00:00:00", "2025-04-06T00:00:00"),
        &[
            "2025-04-05T14:00:00",
            "2025-04-05T14:15:00",
            "2025-04-05T14:30:00",
            "2025-04-05T14:45:00",
            "2025-04-05T15:00:00",
            "2025-04-05T15:15:00",
        ],
    );
    // +10:30 to +11 at 15:30Z on 4 October, so 02:00 to 02:30 is missing.
    check_times(
        &cron(&["TZ=Australia/Lord_Howe */15 2 5 10 *"]),
        LORD_HOWE,
        None,
        win("2025-10-04T00:00:00", "2025-10-05T00:00:00"),
        &["2025-10-04T15:30:00", "2025-10-04T15:45:00"],
    );
}

#[test]
fn zoned_union_and_exclusion() {
    // An unprefixed string and an interval in the caller's zone. The
    // exclusion removes both copies of 01:30, whichever member gave them.
    let hour_one = calendar(rg(1, 1), rg(0, 59));
    let w = || win("2025-11-02T04:00:00", "2025-11-02T08:00:00");
    let spec = RefSpec {
        excludes: vec![hour_one.clone()],
        ..cron(&["30 1 * * *", "15 2 * * 7", "@every 1h/30m"])
    };
    check_times(
        &spec,
        NEW_YORK,
        None,
        w(),
        &[
            "2025-11-02T04:30:00",
            "2025-11-02T07:15:00",
            "2025-11-02T07:30:00",
        ],
    );
    // The same through a structured interval, beside a prefixed string.
    let spec = RefSpec {
        intervals: vec![(3600, 1800)],
        excludes: vec![hour_one],
        ..cron(&["TZ=America/New_York 0,30 1-2 2 nov sun 2025"])
    };
    check_times(
        &spec,
        NEW_YORK,
        None,
        w(),
        &[
            "2025-11-02T04:30:00",
            "2025-11-02T07:00:00",
            "2025-11-02T07:30:00",
        ],
    );
    // A calendar and a string with the same labels give each instant once.
    let spec = RefSpec {
        calendars: vec![calendar(rg(1, 1), rg(30, 30))],
        ..cron(&[
            "TZ=America/New_York 30 1 * * *",
            "TZ=America/New_York 30 1 * * 0",
        ])
    };
    check_times(
        &spec,
        NEW_YORK,
        None,
        w(),
        &["2025-11-02T05:30:00", "2025-11-02T06:30:00"],
    );
    // The weekday is read in the zone: Sunday 20:00 is Monday in UTC.
    check_times(
        &cron(&["TZ=America/New_York 0 20 * * sun"]),
        NEW_YORK,
        None,
        win("2025-01-05T00:00:00", "2025-01-12T00:00:00"),
        &["2025-01-06T01:00:00"],
    );
}
