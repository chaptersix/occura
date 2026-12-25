//! Calendar files from fixed seeds, inside the scope of `docs/icalendar.md`:
//! IANA names and instants from 2000 through 2025, without a VTIMEZONE.

use crate::generate::Random;
use chrono::{Datelike, NaiveDate, NaiveDateTime, TimeDelta, Weekday};

const ZONES: [&str; 4] = ["UTC", "America/New_York", "Europe/Berlin", "Asia/Tokyo"];

fn local(time: NaiveDateTime) -> String {
    time.format("%Y%m%dT%H%M%S").to_string()
}

/// A property with a reading in `zone`, or a date if `zone` is empty.
fn at(name: &str, zone: &str, time: NaiveDateTime) -> String {
    match zone {
        "" => format!("{name};VALUE=DATE:{}", time.format("%Y%m%d")),
        "UTC" => format!("{name}:{}Z", local(time)),
        _ => format!("{name};TZID={zone}:{}", local(time)),
    }
}

fn component(kind: &str, uid: &str, properties: &[String]) -> Vec<String> {
    let mut lines = vec![format!("BEGIN:{kind}")];
    if !uid.is_empty() {
        lines.push(format!("UID:{uid}@example.com"));
    }
    lines.push("DTSTAMP:20000101T000000Z".into());
    lines.extend_from_slice(properties);
    lines.push(format!("END:{kind}"));
    lines
}

fn object(method: Option<&str>, components: Vec<Vec<String>>) -> Vec<String> {
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".into(),
        "PRODID:-//Example//Generated//EN".into(),
    ];
    lines.extend(method.map(|m| format!("METHOD:{m}")));
    lines.extend(components.into_iter().flatten());
    lines.push("END:VCALENDAR".into());
    lines
}

fn text(lines: &[String]) -> String {
    lines.iter().map(|line| format!("{line}\r\n")).collect()
}

/// A day in June, when no zone used here changes its offset, and a time.
fn june(random: &mut Random) -> NaiveDateTime {
    let year = random.between(2000, 2025) as i32;
    let day = random.between(1, 10) as u32;
    let hour = random.between(8, 18) as u32;
    NaiveDate::from_ymd_opt(year, 6, day)
        .unwrap()
        .and_hms_opt(hour, random.of(&[0, 15, 30]), 0)
        .unwrap()
}

/// One component in June with what is common.
fn ordinary_component(random: &mut Random, uid: &str, year: i32) -> Vec<Vec<String>> {
    let kind = random.of(&["VEVENT", "VEVENT", "VEVENT", "VTODO", "VJOURNAL"]);
    let date = random.below(5) == 0;
    let zone = if date { "" } else { random.of(&ZONES) };
    let start = june(random).with_year(year).unwrap();
    let start = if date { start.date().into() } else { start };
    let day = TimeDelta::days(1);
    let mut all = vec![at("DTSTART", zone, start)];
    if kind != "VJOURNAL" {
        let end = if kind == "VTODO" { "DUE" } else { "DTEND" };
        match random.below(3) {
            0 if date => all.push(at(end, zone, start + day * 2)),
            0 => all.push(at(
                end,
                zone,
                start + TimeDelta::minutes(random.of(&[30, 60, 90])),
            )),
            1 if date => all.push(format!("DURATION:P{}D", random.between(1, 3))),
            1 => all.push(format!("DURATION:PT{}M", random.of(&[30, 45, 120]))),
            _ => {}
        }
    }
    let count = random.between(3, 7);
    let step = if random.below(4) == 0 { 7 } else { 1 };
    let repeats = random.below(3) != 0;
    if repeats {
        let frequency = if step == 7 { "WEEKLY" } else { "DAILY" };
        all.push(format!("RRULE:FREQ={frequency};COUNT={count}"));
        if random.below(3) == 0 {
            all.push(at("EXDATE", zone, start + day * step));
        }
        if random.below(4) == 0 {
            all.push(at("RDATE", zone, start + day * (step * count as i32 + 1)));
        }
    }
    if random.below(2) == 0 {
        all.push("SUMMARY:A meeting\\, with a comma".into());
    }
    if random.below(5) == 0 {
        all.push("BEGIN:VALARM\r\nACTION:DISPLAY\r\nTRIGGER:-PT5M\r\nEND:VALARM".into());
    }
    let mut out = vec![component(kind, uid, &all)];
    if repeats && random.below(3) == 0 {
        let key = start + day * (step * 2);
        let new = if date {
            key + day
        } else {
            key + TimeDelta::hours(2)
        };
        let properties = [at("RECURRENCE-ID", zone, key), at("DTSTART", zone, new)];
        out.push(component(kind, uid, &properties));
    }
    out
}

/// 200 files of one to three components.
pub fn ordinary() -> Vec<(String, String)> {
    let mut random = Random(0x0C_CA_07_01);
    (0..200)
        .map(|number| {
            // One year for a file, so that one window holds its components.
            let year = random.between(2000, 2025) as i32;
            let components = (0..random.between(1, 3))
                .flat_map(|i| ordinary_component(&mut random, &format!("g{i}"), year))
                .collect();
            let lines = object(None, components);
            (format!("generated-{number:03}"), text(&lines))
        })
        .collect()
}

/// The day of a change in New York or Berlin, and the hour that it skips or
/// repeats.
fn change(random: &mut Random, spring: bool) -> (&'static str, NaiveDate, u32) {
    let year = random.between(2008, 2025) as i32;
    if random.below(2) == 0 {
        let (month, nth) = if spring { (3, 2) } else { (11, 1) };
        let day = NaiveDate::from_weekday_of_month_opt(year, month, Weekday::Sun, nth).unwrap();
        ("America/New_York", day, if spring { 2 } else { 1 })
    } else {
        let end = NaiveDate::from_ymd_opt(year, if spring { 3 } else { 10 }, 31).unwrap();
        let day = end - TimeDelta::days(i64::from(end.weekday().num_days_from_sunday()));
        ("Europe/Berlin", day, 2)
    }
}

const KINDS: [&str; 24] = [
    "rdate-period-end",
    "rdate-period-duration",
    "rdate-without-rrule",
    "negative-duration",
    "end-before-start",
    "days-and-time-duration",
    "start-in-gap",
    "rule-through-gap",
    "start-in-overlap",
    "end-across-change",
    "week-number-without-day",
    "rdate-with-zone",
    "unknown-zone",
    "windows-zone",
    "names-in-lower-case",
    "quoted-zone",
    "folded-lines",
    "bare-lf",
    "two-objects",
    "two-masters",
    "no-uid",
    "method-undated",
    "exrule",
    "month-day-without-month",
];

fn exclusion(kind: &str, random: &mut Random) -> String {
    let day = TimeDelta::days(1);
    let hour = TimeDelta::hours(1);
    let zone = random.of(&ZONES[1..]);
    let start = june(random);
    let event = |properties: &[String]| object(None, vec![component("VEVENT", "i", properties)]);
    let daily = "RRULE:FREQ=DAILY;COUNT=4".to_string();
    let simple = |zone: &str| {
        vec![
            at("DTSTART", zone, start),
            at("DTEND", zone, start + hour),
            daily.clone(),
        ]
    };
    let lines = match kind {
        "rdate-period-end" | "rdate-period-duration" => {
            let from = start + day * 6;
            let value = if kind == "rdate-period-end" {
                format!("{}/{}", local(from), local(from + hour * 3))
            } else {
                format!("{}/PT3H", local(from))
            };
            let mut all = simple(zone);
            all.push(format!("RDATE;VALUE=PERIOD;TZID={zone}:{value}"));
            event(&all)
        }
        "rdate-without-rrule" => event(&[
            at("DTSTART", zone, start),
            at("DTEND", zone, start + hour),
            at("RDATE", zone, start + day * 3),
        ]),
        "negative-duration" => event(&[
            at("DTSTART", zone, start),
            "DURATION:-PT1H".into(),
            daily.clone(),
        ]),
        "end-before-start" => event(&[at("DTSTART", zone, start), at("DTEND", zone, start - hour)]),
        "days-and-time-duration" | "end-across-change" => {
            let spring = random.below(2) == 0;
            let (zone, change, _) = change(random, spring);
            let first = (change - day).and_hms_opt(12, 0, 0).unwrap();
            let end = if kind == "end-across-change" {
                at("DTEND", zone, first + day)
            } else {
                "DURATION:P1DT2H".into()
            };
            event(&[
                at("DTSTART", zone, first),
                end,
                "RRULE:FREQ=DAILY;COUNT=2".into(),
            ])
        }
        "start-in-gap" | "rule-through-gap" | "start-in-overlap" => {
            let spring = kind != "start-in-overlap";
            let (zone, mut change, skipped) = change(random, spring);
            if kind == "rule-through-gap" {
                change -= day * 2;
            }
            let first = change.and_hms_opt(skipped, 30, 0).unwrap();
            event(&[
                at("DTSTART", zone, first),
                "DURATION:PT15M".into(),
                daily.clone(),
            ])
        }
        "week-number-without-day" => event(&[
            at("DTSTART", zone, start),
            format!(
                "RRULE:FREQ=YEARLY;BYWEEKNO={};COUNT=3",
                random.between(20, 30)
            ),
        ]),
        "rdate-with-zone" => {
            let mut all = simple("UTC");
            all.push(at("RDATE", zone, start + day * 6));
            event(&all)
        }
        "unknown-zone" => event(&simple("Nowhere/Town")),
        "windows-zone" => event(&simple("Eastern Standard Time")),
        "names-in-lower-case" => {
            let lines = event(&simple(zone));
            lines
                .iter()
                .map(|line| match line.split_once([';', ':']) {
                    Some((name, _)) => name.to_lowercase() + &line[name.len()..],
                    None => line.clone(),
                })
                .collect()
        }
        "quoted-zone" => {
            let lines = event(&simple(zone));
            lines
                .iter()
                .map(|l| l.replace(&format!("TZID={zone}"), &format!("TZID=\"{zone}\"")))
                .collect()
        }
        "folded-lines" => {
            let width = random.between(1, 9) as usize;
            let lines = event(&simple(zone));
            lines
                .iter()
                .map(|line| {
                    let parts: Vec<_> = line
                        .as_bytes()
                        .chunks(width)
                        .map(|part| std::str::from_utf8(part).unwrap())
                        .collect();
                    parts.join(if width % 2 == 0 { "\r\n\t" } else { "\r\n " })
                })
                .collect()
        }
        "bare-lf" => {
            let lines = event(&simple(zone));
            return lines.iter().map(|line| format!("{line}\n")).collect();
        }
        "two-objects" => {
            let mut lines = event(&simple(zone));
            lines.extend(object(
                None,
                vec![component(
                    "VEVENT",
                    "j",
                    &[at("DTSTART", zone, start + day)],
                )],
            ));
            lines
        }
        "two-masters" => object(
            None,
            vec![
                component("VEVENT", "i", &simple(zone)),
                component("VEVENT", "i", &[at("DTSTART", zone, start + day * 10)]),
            ],
        ),
        "no-uid" => object(None, vec![component("VEVENT", "", &simple(zone))]),
        "method-undated" => object(Some("REPLY"), vec![component("VEVENT", "i", &[])]),
        "exrule" => {
            let mut all = simple(zone);
            all.push("EXRULE:FREQ=DAILY;INTERVAL=2".into());
            event(&all)
        }
        "month-day-without-month" => event(&[
            at("DTSTART", zone, start),
            format!("RRULE:FREQ=YEARLY;BYMONTHDAY={};COUNT=4", start.day()),
        ]),
        _ => unreachable!("{kind}"),
    };
    text(&lines)
}

/// Twelve files of each kind that the plan lists as departed from, or that the
/// profile decides by a Choice.
pub fn irregular() -> Vec<(String, String)> {
    let mut random = Random(0x0C_CA_07_02);
    let mut out = Vec::new();
    for kind in KINDS {
        for number in 0..12 {
            let name = format!("irregular-{kind}-{number:02}");
            out.push((name, exclusion(kind, &mut random)));
        }
    }
    out
}
