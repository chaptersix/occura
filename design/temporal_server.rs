//! Occura against nominal times recorded from Temporal server v1.33.0.
//!
//! `design/comparisons/temporal` wrote the two result files by calling the
//! server's own `scheduler.CompiledSpec.GetNextTime`. Each line holds a spec,
//! a cursor and up to twelve successive nominal times.
//!
//! Every case that differs must fall under one of the server's departures
//! from literal matching listed in docs/temporal.md, and the independent
//! model must then side with Occura. The counts per zone are pinned.
//!
//! Two more files hold specs with cron strings, each with the structured
//! calendars and intervals that the server compiled the strings to. Occura
//! evaluates the strings directly, so there are two comparisons: Occura on
//! the text against Occura on the server's compiled form, which isolates
//! how the text is read, and the server's times against that compiled
//! form, which is the comparison above.

#[path = "temporal_reference.rs"]
#[allow(dead_code)]
mod reference;

use occura::recurrence::temporal::{Calendar, CronString, Field, Interval, Range, Spec};
use occura::recurrence::{Error, IanaZone, Instant, Next, Zone};
use serde::Deserialize;

#[derive(Deserialize, Clone)]
struct Cal {
    second: Vec<[i32; 3]>,
    minute: Vec<[i32; 3]>,
    hour: Vec<[i32; 3]>,
    day_of_month: Vec<[i32; 3]>,
    month: Vec<[i32; 3]>,
    year: Vec<[i32; 3]>,
    day_of_week: Vec<[i32; 3]>,
}

#[derive(Deserialize)]
struct Case {
    zone: String,
    calendars: Vec<Cal>,
    intervals: Vec<[u64; 2]>,
    excludes: Vec<Cal>,
    start: Option<i64>,
    end: Option<i64>,
    after: i64,
    times: Vec<i64>,
    exhausted: bool,
}

const WORK: usize = 50_000_000;
const STEPS: usize = 12;

fn calendar(c: &Cal) -> Calendar {
    let ranges =
        |v: &[[i32; 3]]| -> Vec<Range> { v.iter().map(|r| Range::new(r[0], r[1], r[2])).collect() };
    Calendar::new()
        .with(Field::Second, &ranges(&c.second))
        .and_then(|x| x.with(Field::Minute, &ranges(&c.minute)))
        .and_then(|x| x.with(Field::Hour, &ranges(&c.hour)))
        .and_then(|x| x.with(Field::DayOfMonth, &ranges(&c.day_of_month)))
        .and_then(|x| x.with(Field::Month, &ranges(&c.month)))
        .and_then(|x| x.with(Field::Year, &ranges(&c.year)))
        .and_then(|x| x.with(Field::DayOfWeek, &ranges(&c.day_of_week)))
        .expect("the server accepted this calendar")
}

fn spec(case: &Case) -> Spec {
    let mut spec = Spec::new();
    for c in &case.calendars {
        spec = spec.calendar(calendar(c)).unwrap();
    }
    for [every, phase] in &case.intervals {
        spec = spec
            .interval(Interval::new(*every, *phase).unwrap())
            .unwrap();
    }
    for c in &case.excludes {
        spec = spec.exclude(calendar(c)).unwrap();
    }
    if let Some(t) = case.start {
        spec = spec.starting(Instant::from_unix(t).unwrap());
    }
    if let Some(t) = case.end {
        spec = spec.ending(Instant::from_unix(t).unwrap());
    }
    spec
}

/// Occura's successive occurrences after the cursor, as Unix seconds, and
/// whether the set ran out within `STEPS`.
fn occura(case: &Case) -> (Vec<i64>, bool) {
    let zone = (!case.zone.is_empty()).then(|| IanaZone::load(&case.zone).unwrap());
    chain(&spec(case), zone.as_ref(), case.after)
}

fn chain(spec: &Spec, zone: Option<&IanaZone>, after: i64) -> (Vec<i64>, bool) {
    let plan = match zone {
        Some(z) => spec.compile_in(z.as_zone(), None).unwrap(),
        None => spec.compile().unwrap(),
    };
    let mut cursor = Instant::from_unix(after).unwrap();
    let mut times = Vec::new();
    while times.len() < STEPS {
        match plan.next(cursor, WORK).unwrap() {
            Next::At(t) => {
                times.push(t.unix_seconds());
                cursor = t;
            }
            Next::Exhausted | Next::KnownEmpty => return (times, true),
        }
    }
    (times, false)
}

fn cases(file: &str) -> Vec<Case> {
    let path = format!("{}/results/{file}", env!("CARGO_MANIFEST_DIR"));
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// Offset changes of a zone as (instant, seconds before, seconds after),
/// read from jiff rather than from Occura.
fn changes(zone: &str, lo: i64, hi: i64) -> Vec<(i64, i64, i64)> {
    use jiff::{tz::TimeZone, Timestamp};
    let (canon, data) = jiff_tzdb::get(zone).unwrap();
    let tz = TimeZone::tzif(canon, data).unwrap();
    let ts = |s: i64| Timestamp::from_second(s).unwrap();
    let mut cur = i64::from(tz.to_offset(ts(lo)).seconds());
    let mut out = Vec::new();
    for tr in tz.following(ts(lo)) {
        let at = tr.timestamp().as_second();
        if at >= hi {
            break;
        }
        let off = i64::from(tr.offset().seconds());
        if off != cur {
            out.push((at, cur, off));
            cur = off;
        }
    }
    out
}

/// Why a recorded case differs from Occura. See "Differences from the
/// server" in docs/temporal.md.
#[derive(Debug, PartialEq, Eq, Clone, Copy, PartialOrd, Ord)]
enum Kind {
    Same,
    /// A repeated hour in a zone at or east of Greenwich.
    EasternOverlap,
    /// A gap that is not a whole number of hours, or is a multiple of a
    /// day, or an overlap that is not one hour starting on the hour.
    IrregularChange,
    /// A gap that covers local midnight. The server reads the weekday of
    /// the missing midnight label, which Go moves to the previous day.
    MidnightGap,
    /// An interval queried from before its first period after the epoch,
    /// or from before 1970.
    EarlyInterval,
    Unexplained,
}

/// The model's occurrences from just after the cursor through the last
/// time that either side reported.
fn model(case: &Case, times: &[i64]) -> Vec<i64> {
    let cal = |c: &Cal| {
        let ranges = |v: &[[i32; 3]]| -> Vec<reference::RefRange> {
            v.iter()
                .map(|r| reference::RefRange {
                    start: r[0],
                    end: r[1],
                    step: r[2],
                })
                .collect()
        };
        reference::RefCalendar {
            second: ranges(&c.second),
            minute: ranges(&c.minute),
            hour: ranges(&c.hour),
            day_of_month: ranges(&c.day_of_month),
            month: ranges(&c.month),
            year: ranges(&c.year),
            day_of_week: ranges(&c.day_of_week),
            comment: String::new(),
        }
    };
    let spec = reference::RefSpec {
        calendars: case.calendars.iter().map(cal).collect(),
        intervals: case
            .intervals
            .iter()
            .map(|x| (x[0] as i64, x[1] as i64))
            .collect(),
        cron: Vec::new(),
        excludes: case.excludes.iter().map(cal).collect(),
        start: case.start,
        end: case.end,
    };
    reference::validate(&spec).unwrap();
    let last = times.iter().chain(&case.times).copied().max();
    let Some(last) = last else { return Vec::new() };
    let zone = (!case.zone.is_empty()).then_some(case.zone.as_str());
    reference::occurrences(&spec, zone, None, case.after + 1..last + 1)
}

fn classify(case: &Case) -> Kind {
    let (times, exhausted) = occura(case);
    if times == case.times && exhausted == case.exhausted {
        return Kind::Same;
    }
    // Where the server and Occura differ, the model decides. Occura's
    // list is complete up to its own last time, and the model may know
    // more only when the server ran further.
    let literal = model(case, &times);
    assert_eq!(
        literal[..times.len().min(literal.len())],
        times[..],
        "the model disagrees with Occura"
    );
    if literal.len() > times.len() {
        assert!(!exhausted && times.len() == STEPS);
    }
    // The sequences agree up to the first difference, so its cause lies
    // between the cursor there and the later of the two candidates.
    let k = times
        .iter()
        .zip(&case.times)
        .take_while(|(a, b)| a == b)
        .count();
    let from = if k == 0 { case.after } else { times[k - 1] };
    let to = times
        .get(k)
        .into_iter()
        .chain(case.times.get(k))
        .copied()
        .max()
        .unwrap_or(from);
    if case.zone.is_empty() {
        let early = case.start.map_or(from, |s| s.min(from));
        let longest = case.intervals.iter().map(|x| x[0] as i64).max();
        return match longest {
            Some(every) if early < every => Kind::EarlyInterval,
            _ => Kind::Unexplained,
        };
    }
    let hour = 3600;
    let near = changes(
        &case.zone,
        from.min(to) - 26 * hour,
        from.max(to) + 26 * hour,
    );
    let irregular = near.iter().any(|&(at, before, after)| {
        let width = (after - before).abs();
        let local = at + before.max(after);
        if after > before {
            width % hour != 0 || width % (24 * hour) == 0
        } else {
            width != hour || local % hour != 0
        }
    });
    let eastern = near
        .iter()
        .any(|&(_, before, after)| after < before && after >= 0);
    let midnight = near.iter().any(|&(at, before, after)| {
        let day = 24 * hour;
        after > before && (at + before).div_euclid(day) != (at + after - 1).div_euclid(day)
            || after > before && (at + before).rem_euclid(day) == 0
    });
    if irregular {
        Kind::IrregularChange
    } else if midnight {
        Kind::MidnightGap
    } else if eastern {
        Kind::EasternOverlap
    } else {
        Kind::Unexplained
    }
}

fn tally(file: &str, expected: usize) -> std::collections::BTreeMap<(String, Kind), usize> {
    let cases = cases(file);
    assert_eq!(cases.len(), expected);
    let mut counts = std::collections::BTreeMap::new();
    for (i, case) in cases.iter().enumerate() {
        let kind = classify(case);
        assert_ne!(kind, Kind::Unexplained, "{file} line {}", i + 1);
        *counts.entry((case.zone.clone(), kind)).or_insert(0) += 1;
    }
    counts
}

fn pinned(rows: &[(&str, Kind, usize)]) -> std::collections::BTreeMap<(String, Kind), usize> {
    rows.iter()
        .map(|&(zone, kind, n)| ((zone.to_string(), kind), n))
        .collect()
}

#[test]
fn regular_cases_differ_only_where_documented() {
    let counts = tally("temporal-server-1.33.0.jsonl", 2500);
    let want = pinned(&[
        ("", Kind::Same, 417),
        ("America/New_York", Kind::Same, 417),
        ("America/Sao_Paulo", Kind::Same, 415),
        ("America/Sao_Paulo", Kind::MidnightGap, 1),
        ("Asia/Kolkata", Kind::Same, 416),
        ("Australia/Sydney", Kind::Same, 401),
        ("Australia/Sydney", Kind::EasternOverlap, 16),
        ("Europe/London", Kind::Same, 405),
        ("Europe/London", Kind::EasternOverlap, 12),
    ]);
    assert_eq!(counts, want);
}

#[test]
fn irregular_cases_differ_only_where_documented() {
    let counts = tally("temporal-server-1.33.0-irregular.jsonl", 410);
    let want = pinned(&[
        ("", Kind::Same, 22),
        ("", Kind::EarlyInterval, 68),
        ("Asia/Kathmandu", Kind::Same, 58),
        ("Asia/Kathmandu", Kind::IrregularChange, 2),
        ("Australia/Lord_Howe", Kind::Same, 134),
        ("Australia/Lord_Howe", Kind::IrregularChange, 16),
        ("Pacific/Apia", Kind::Same, 99),
        ("Pacific/Apia", Kind::EasternOverlap, 2),
        ("Pacific/Apia", Kind::IrregularChange, 9),
    ]);
    assert_eq!(counts, want);
}

// ------------------------------------------------------------ cron strings

/// What the server compiled a spec to: its zone, its structured calendars
/// (those sent, then one for each field-form cron string) and its
/// intervals in nanoseconds.
#[derive(Deserialize)]
struct Canonical {
    zone: String,
    calendars: Vec<Cal>,
    intervals: Vec<[i64; 2]>,
}

#[derive(Deserialize)]
struct CronCase {
    zone: String,
    cron: Vec<String>,
    calendars: Vec<Cal>,
    intervals: Vec<[u64; 2]>,
    excludes: Vec<Cal>,
    start: Option<i64>,
    end: Option<i64>,
    after: i64,
    canonical: Canonical,
    times: Vec<i64>,
    exhausted: bool,
}

#[derive(Deserialize)]
struct TextCase {
    zone: String,
    cron: Vec<String>,
    #[allow(dead_code)]
    note: String,
    error: Option<String>,
    canonical: Option<Canonical>,
    after: i64,
    times: Vec<i64>,
    exhausted: bool,
}

fn lines<T: serde::de::DeserializeOwned>(file: &str) -> Vec<T> {
    let path = format!("{}/results/{file}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(path).unwrap();
    text.lines()
        .map(|line| serde_json::from_str(line).unwrap())
        .collect()
}

/// The compiled form as a spec of structured members only. The server
/// truncates an interval to whole seconds when it searches. `sunday` puts
/// Sunday back into the weekday ranges `1-6` of the calendars from index
/// `from`, which the server writes for the item `1-7`.
fn compiled(
    c: &Canonical,
    rest: (&[Cal], Option<i64>, Option<i64>, i64),
    served: (&[i64], bool),
    sunday: Option<usize>,
) -> Case {
    let mut calendars = c.calendars.clone();
    if let Some(from) = sunday {
        for cal in &mut calendars[from..] {
            for r in &mut cal.day_of_week {
                if r[0] == 1 && r[1] == 6 && r[2] <= 1 {
                    r[0] = 0;
                }
            }
        }
    }
    let second = 1_000_000_000;
    Case {
        zone: c.zone.clone(),
        calendars,
        intervals: c
            .intervals
            .iter()
            .map(|&[interval, phase]| {
                let every = interval / second;
                [every as u64, (phase / second % every) as u64]
            })
            .collect(),
        excludes: rest.0.to_vec(),
        start: rest.1,
        end: rest.2,
        after: rest.3,
        times: served.0.to_vec(),
        exhausted: served.1,
    }
}

/// The model's reading of the text, over the span that Occura reported.
fn model_of_text(
    cron: &[String],
    structured: &Case,
    zone: &str,
    times: &[i64],
    exhausted: bool,
) -> bool {
    let mut spec = reference_spec(structured);
    spec.cron = cron.to_vec();
    reference::validate(&spec).unwrap();
    let Some(&last) = times.last() else {
        // Nothing through 2100: too long a span for the model to list.
        return exhausted;
    };
    let zone = (!zone.is_empty()).then_some(zone);
    reference::occurrences(&spec, zone, None, structured.after + 1..last + 1) == times
}

fn reference_spec(case: &Case) -> reference::RefSpec {
    let cal = |c: &Cal| {
        let ranges = |v: &[[i32; 3]]| -> Vec<reference::RefRange> {
            v.iter()
                .map(|r| reference::RefRange {
                    start: r[0],
                    end: r[1],
                    step: r[2],
                })
                .collect()
        };
        reference::RefCalendar {
            second: ranges(&c.second),
            minute: ranges(&c.minute),
            hour: ranges(&c.hour),
            day_of_month: ranges(&c.day_of_month),
            month: ranges(&c.month),
            year: ranges(&c.year),
            day_of_week: ranges(&c.day_of_week),
            comment: String::new(),
        }
    };
    reference::RefSpec {
        calendars: case.calendars.iter().map(cal).collect(),
        intervals: case
            .intervals
            .iter()
            .map(|x| (x[0] as i64, x[1] as i64))
            .collect(),
        cron: Vec::new(),
        excludes: case.excludes.iter().map(cal).collect(),
        start: case.start,
        end: case.end,
    }
}

/// How Occura's reading of cron text relates to the server's compiled form.
#[derive(Debug, PartialEq, Eq, Clone, Copy, PartialOrd, Ord)]
enum Reading {
    /// The same times from the text and from the compiled form.
    Same,
    /// The server compiled a weekday item from 1 through 7 in steps of one
    /// to the range 1-6. With Sunday put back the times are the same.
    SundayDropped,
    Unexplained,
}

/// The text read by Occura against the server's compiled form read by
/// Occura. Where they differ the model must side with the text.
fn reading(
    cron: &[String],
    sent: &Case,
    canonical: &Canonical,
    direct: &(Vec<i64>, bool),
) -> Reading {
    let rest = (&sent.excludes[..], sent.start, sent.end, sent.after);
    let served = (&sent.times[..], sent.exhausted);
    if occura(&compiled(canonical, rest, served, None)) == *direct {
        return Reading::Same;
    }
    assert!(
        model_of_text(cron, sent, &canonical.zone, &direct.0, direct.1),
        "the model disagrees with Occura on {cron:?}"
    );
    let patched = compiled(canonical, rest, served, Some(sent.calendars.len()));
    if occura(&patched) == *direct {
        Reading::SundayDropped
    } else {
        Reading::Unexplained
    }
}

/// The structured members of a case as sent, without its cron strings.
fn sent(c: &CronCase) -> Case {
    Case {
        zone: c.zone.clone(),
        calendars: c.calendars.clone(),
        intervals: c.intervals.clone(),
        excludes: c.excludes.clone(),
        start: c.start,
        end: c.end,
        after: c.after,
        times: c.times.clone(),
        exhausted: c.exhausted,
    }
}

fn with_cron(mut spec: Spec, cron: &[String]) -> Result<Spec, Error> {
    for text in cron {
        spec = spec.cron_string(CronString::parse(text)?)?;
    }
    Ok(spec)
}

#[test]
fn cron_cases_differ_only_where_documented() {
    let cases: Vec<CronCase> = lines("temporal-server-1.33.0-cron.jsonl");
    assert_eq!(cases.len(), 2000);
    let mut counts = std::collections::BTreeMap::new();
    let mut arbitrated = 0;
    for (i, case) in cases.iter().enumerate() {
        let line = i + 1;
        let sent = sent(case);
        let spec = with_cron(spec(&sent), &case.cron).expect("the server accepted these strings");
        // A prefix names the zone that the server then uses.
        let effective = &case.canonical.zone;
        if let Some(name) = spec.zone_name() {
            assert_eq!(name, effective, "line {line}");
        } else {
            assert_eq!(&case.zone, effective, "line {line}");
        }
        let zone = (!effective.is_empty()).then(|| IanaZone::load(effective).unwrap());
        let direct = chain(&spec, zone.as_ref(), case.after);
        // The model reads every text too, where the span is short enough.
        let span = direct.0.last().map_or(i64::MAX, |last| last - case.after);
        if span < 800 * 86_400 {
            arbitrated += 1;
            assert!(
                model_of_text(&case.cron, &sent, effective, &direct.0, direct.1),
                "line {line}: the model disagrees with Occura"
            );
        }
        let reading = reading(&case.cron, &sent, &case.canonical, &direct);
        assert_ne!(reading, Reading::Unexplained, "line {line}");
        // The server's own search, against the form it searched.
        let rest = (&case.excludes[..], case.start, case.end, case.after);
        let served = (&case.times[..], case.exhausted);
        let search = classify(&compiled(&case.canonical, rest, served, None));
        assert_ne!(search, Kind::Unexplained, "line {line}");
        *counts
            .entry((effective.clone(), reading, search))
            .or_insert(0) += 1;
    }
    println!("model read {arbitrated} of {} cases", cases.len());
    for ((zone, reading, search), n) in &counts {
        println!("(\"{zone}\", Reading::{reading:?}, Kind::{search:?}, {n}),");
    }
    let want: std::collections::BTreeMap<_, _> = CRON_COUNTS
        .iter()
        .map(|&(zone, reading, search, n)| ((zone.to_string(), reading, search), n))
        .collect();
    assert_eq!(counts, want);
    assert_eq!(arbitrated, CRON_ARBITRATED);
}

const CRON_ARBITRATED: usize = 1760;
const CRON_COUNTS: &[(&str, Reading, Kind, usize)] = &[
    ("", Reading::Same, Kind::Same, 251),
    ("", Reading::SundayDropped, Kind::Same, 21),
    ("America/New_York", Reading::Same, Kind::Same, 308),
    ("America/New_York", Reading::SundayDropped, Kind::Same, 26),
    ("America/Sao_Paulo", Reading::Same, Kind::Same, 312),
    ("America/Sao_Paulo", Reading::Same, Kind::MidnightGap, 3),
    ("America/Sao_Paulo", Reading::SundayDropped, Kind::Same, 13),
    (
        "America/Sao_Paulo",
        Reading::SundayDropped,
        Kind::MidnightGap,
        5,
    ),
    ("Asia/Kolkata", Reading::Same, Kind::Same, 311),
    ("Asia/Kolkata", Reading::SundayDropped, Kind::Same, 22),
    ("Australia/Sydney", Reading::Same, Kind::Same, 313),
    ("Australia/Sydney", Reading::Same, Kind::EasternOverlap, 4),
    ("Australia/Sydney", Reading::SundayDropped, Kind::Same, 16),
    ("Europe/London", Reading::Same, Kind::Same, 296),
    ("Europe/London", Reading::Same, Kind::EasternOverlap, 14),
    ("Europe/London", Reading::SundayDropped, Kind::Same, 23),
    ("UTC", Reading::Same, Kind::Same, 55),
    ("UTC", Reading::SundayDropped, Kind::Same, 7),
];

/// How Occura and the server treat one spec of cron strings.
#[derive(Debug, PartialEq, Eq, Clone, PartialOrd, Ord)]
enum Text {
    /// Both accept it and report the same times.
    Same,
    /// Both reject it.
    Rejected,
    /// Both reject it for zone names that do not agree.
    Conflict,
    /// The zone is not in the bundled database, and the server rejects it.
    UnknownZone,
    /// See `Reading::SundayDropped`.
    SundayDropped,
    /// A step of 2^31 or more, of which the server keeps the low 32 bits.
    /// It then selects other values, or rejects a step that reads negative.
    WideStep {
        served: bool,
    },
    /// Occura declines text that the server accepts without a documented
    /// meaning. The server may also reject the string for another reason.
    Unsupported {
        why: &'static str,
        served: bool,
    },
    /// Longer than Occura's 1,024 bytes.
    InputLimit {
        served: bool,
    },
    Unexplained,
}

/// Whether some item has a step of 2^31 or more.
fn wide_step(cron: &[String]) -> bool {
    cron.iter().any(|text| {
        text.split('/').skip(1).any(|rest| {
            let digits: String = rest
                .trim_start_matches('+')
                .chars()
                .take_while(char::is_ascii_digit)
                .collect();
            digits.parse::<u128>().is_ok_and(|n| n >= 1 << 31)
        })
    })
}

const CONFLICT: &str = "conflicting time zone names";

fn text_class(case: &TextCase) -> Text {
    let served = case.error.is_none();
    let error = case.error.as_deref().unwrap_or("");
    let spec = match with_cron(Spec::new(), &case.cron) {
        Ok(spec) => spec,
        Err(Error::Invalid(why)) if why == CONFLICT => {
            return if error == "conflicting timezone names" {
                Text::Conflict
            } else {
                Text::Unexplained
            };
        }
        Err(Error::Invalid(_)) if !served => return Text::Rejected,
        Err(Error::Invalid(_)) => return Text::Unexplained,
        Err(Error::Unsupported(why)) => return Text::Unsupported { why, served },
        Err(Error::InputLimit) => return Text::InputLimit { served },
        Err(e) => panic!("{e:?}"),
    };
    // The server compares a `timezone_name` with the prefix as text.
    if !case.zone.is_empty() {
        let named = Zone::new(&case.zone, "1", 0, &[]).unwrap();
        match spec.compile_in(named, None) {
            Err(Error::Invalid(why)) if why == CONFLICT => {
                return if error == "conflicting timezone names" {
                    Text::Conflict
                } else {
                    Text::Unexplained
                };
            }
            other => assert!(other.is_ok()),
        }
    }
    let name = spec.zone_name().unwrap_or(&case.zone).to_string();
    let zone = match (name.is_empty(), IanaZone::load(&name)) {
        (true, _) => None,
        (false, Ok(zone)) => Some(zone),
        (false, Err(_)) => {
            let unknown =
                error.starts_with("unknown time zone") || error == "time: invalid location name";
            return if unknown {
                Text::UnknownZone
            } else {
                Text::Unexplained
            };
        }
    };
    if !served {
        return if wide_step(&case.cron) && error.contains("has invalid Step") {
            Text::WideStep { served }
        } else {
            Text::Unexplained
        };
    }
    let canonical = case.canonical.as_ref().unwrap();
    assert_eq!(canonical.zone, name);
    let direct = chain(&spec, zone.as_ref(), case.after);
    let none = Case {
        zone: name.clone(),
        calendars: Vec::new(),
        intervals: Vec::new(),
        excludes: Vec::new(),
        start: None,
        end: None,
        after: case.after,
        times: case.times.clone(),
        exhausted: case.exhausted,
    };
    assert!(
        model_of_text(&case.cron, &none, &name, &direct.0, direct.1),
        "the model disagrees with Occura on {:?}",
        case.cron
    );
    let reading = reading(&case.cron, &none, canonical, &direct);
    let agree = direct == (case.times.clone(), case.exhausted);
    match (reading, agree) {
        (Reading::Same, true) => Text::Same,
        (Reading::SundayDropped, false) if !wide_step(&case.cron) => Text::SundayDropped,
        (_, false) if wide_step(&case.cron) => Text::WideStep { served },
        _ => Text::Unexplained,
    }
}

/// The model's class of the spec: its first faulty string, or a conflict.
fn model_class(case: &TextCase) -> Result<(), reference::RefError> {
    reference::validate(&reference::RefSpec {
        cron: case.cron.clone(),
        ..reference::RefSpec::default()
    })
}

#[test]
fn cron_text_is_read_as_documented() {
    let cases: Vec<TextCase> = lines("temporal-server-1.33.0-cron-text.jsonl");
    assert_eq!(cases.len(), 3528);
    let mut counts = std::collections::BTreeMap::new();
    for (i, case) in cases.iter().enumerate() {
        let class = text_class(case);
        assert_ne!(class, Text::Unexplained, "line {}: {:?}", i + 1, case.cron);
        // The model must class every spec as Occura does.
        let want = match &class {
            Text::Rejected | Text::Conflict => Err(reference::RefError::Invalid),
            Text::Unsupported { .. } => Err(reference::RefError::Unsupported),
            Text::InputLimit { .. } => Err(reference::RefError::InputLimit),
            _ => Ok(()),
        };
        let model = model_class(case);
        // A `timezone_name` is not part of the model's spec.
        if !(class == Text::Conflict && model.is_ok()) {
            assert_eq!(model, want, "line {}: {:?}", i + 1, case.cron);
        }
        *counts.entry(class).or_insert(0) += 1;
    }
    for (class, n) in &counts {
        println!("({class:?}, {n}),");
    }
    let want: std::collections::BTreeMap<_, _> = TEXT_COUNTS.iter().cloned().collect();
    assert_eq!(counts, want);
}

const TEXT_COUNTS: &[(Text, usize)] = &[
    (Text::Same, 1404),
    (Text::Rejected, 1565),
    (Text::Conflict, 102),
    (Text::UnknownZone, 34),
    (Text::SundayDropped, 42),
    (Text::WideStep { served: false }, 98),
    (Text::WideStep { served: true }, 102),
    (
        Text::Unsupported {
            why: "U+0130 in a name",
            served: true,
        },
        6,
    ),
    (
        Text::Unsupported {
            why: "empty zone name",
            served: false,
        },
        38,
    ),
    (
        Text::Unsupported {
            why: "empty zone name",
            served: true,
        },
        21,
    ),
    (
        Text::Unsupported {
            why: "fractional duration",
            served: false,
        },
        18,
    ),
    (
        Text::Unsupported {
            why: "fractional duration",
            served: true,
        },
        27,
    ),
    (
        Text::Unsupported {
            why: "word beginning with @every",
            served: true,
        },
        10,
    ),
    (
        Text::Unsupported {
            why: "zone prefix on @every",
            served: false,
        },
        35,
    ),
    (
        Text::Unsupported {
            why: "zone prefix on @every",
            served: true,
        },
        23,
    ),
    (Text::InputLimit { served: true }, 3),
];
