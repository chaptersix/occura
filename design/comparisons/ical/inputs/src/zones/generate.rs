//! Calendar files with their own VTIMEZONE, from a fixed seed: rules as
//! libraries and Outlook write them, onsets written one by one, a change of
//! rules, offsets of parts of an hour, names that the zone data knows with a
//! definition that agrees or disagrees, and events around the changes.

use crate::generate::Random;
use chrono::{Datelike, Months, NaiveDate, NaiveDateTime, TimeDelta, Weekday};

/// The files of each kind.
const OF_EACH: usize = 12;

#[derive(Clone, Copy)]
struct Change {
    month: u32,
    /// The Sunday of the month: 1 and 2 from its start, -1 the last.
    nth: i32,
    hour: u32,
}

fn sunday(year: i32, change: Change) -> NaiveDateTime {
    let day = if change.nth > 0 {
        NaiveDate::from_weekday_of_month_opt(year, change.month, Weekday::Sun, change.nth as u8)
            .unwrap()
    } else {
        let next = NaiveDate::from_ymd_opt(year, change.month, 1).unwrap() + Months::new(1);
        let end = next.pred_opt().unwrap();
        end - TimeDelta::days(end.weekday().num_days_from_sunday().into())
    };
    day.and_hms_opt(change.hour, 0, 0).unwrap()
}

fn local(time: NaiveDateTime) -> String {
    time.format("%Y%m%dT%H%M%S").to_string()
}

fn offset(minutes: i64) -> String {
    let sign = if minutes < 0 { '-' } else { '+' };
    let minutes = minutes.abs();
    format!("{sign}{:02}{:02}", minutes / 60, minutes % 60)
}

/// An observance from its first onset, with a rule or dates after it.
fn observance(
    name: &str,
    start: NaiveDateTime,
    from: i64,
    to: i64,
    more: Option<String>,
) -> Vec<String> {
    let mut lines = vec![
        format!("BEGIN:{name}"),
        format!("DTSTART:{}", local(start)),
        format!("TZOFFSETFROM:{}", offset(from)),
        format!("TZOFFSETTO:{}", offset(to)),
    ];
    lines.extend(more);
    lines.push(format!("END:{name}"));
    lines
}

/// The two changes of a year and the two offsets, in minutes.
#[derive(Clone, Copy)]
struct Rules {
    forward: Change,
    back: Change,
    standard: i64,
    daylight: i64,
}

const fn change(month: u32, nth: i32, hour: u32) -> Change {
    Change { month, nth, hour }
}

const EUROPE: (Change, Change) = (change(3, -1, 2), change(10, -1, 3));
const AMERICA: (Change, Change) = (change(3, 2, 2), change(11, 1, 2));

fn rules(random: &mut Random) -> Rules {
    let (forward, back) = random.of(&[EUROPE, AMERICA]);
    let standard = 60 * random.between(-10, 11);
    Rules {
        forward,
        back,
        standard,
        daylight: standard + 60,
    }
}

/// The yearly rule of a change, ending at `until` if one is given.
fn yearly(change: Change, until: Option<NaiveDateTime>, from: i64) -> String {
    let end = until.map_or(String::new(), |time| {
        format!(";UNTIL={}Z", local(time - TimeDelta::minutes(from)))
    });
    format!(
        "RRULE:FREQ=YEARLY;BYMONTH={};BYDAY={}SU{end}",
        change.month, change.nth
    )
}

/// Both observances by rules that start in `year`, and end with the changes of
/// the year `through` if one is given.
fn by_rules(rules: Rules, year: i32, through: Option<i32>) -> Vec<Vec<String>> {
    let Rules {
        forward,
        back,
        standard,
        daylight,
    } = rules;
    vec![
        observance(
            "STANDARD",
            sunday(year, back),
            daylight,
            standard,
            Some(yearly(back, through.map(|y| sunday(y, back)), daylight)),
        ),
        observance(
            "DAYLIGHT",
            sunday(year, forward),
            standard,
            daylight,
            Some(yearly(
                forward,
                through.map(|y| sunday(y, forward)),
                standard,
            )),
        ),
    ]
}

/// Both observances with each onset of the years written.
fn by_dates(rules: Rules, years: std::ops::RangeInclusive<i32>) -> Vec<Vec<String>> {
    let dates = |change: Change| {
        let after: Vec<String> = years
            .clone()
            .skip(1)
            .map(|year| local(sunday(year, change)))
            .collect();
        (!after.is_empty()).then(|| format!("RDATE:{}", after.join(",")))
    };
    let year = *years.start();
    vec![
        observance(
            "STANDARD",
            sunday(year, rules.back),
            rules.daylight,
            rules.standard,
            dates(rules.back),
        ),
        observance(
            "DAYLIGHT",
            sunday(year, rules.forward),
            rules.standard,
            rules.daylight,
            dates(rules.forward),
        ),
    ]
}

fn definition(tzid: &str, observances: Vec<Vec<String>>) -> Vec<String> {
    let mut lines = vec!["BEGIN:VTIMEZONE".to_string(), format!("TZID:{tzid}")];
    lines.extend(observances.into_iter().flatten());
    lines.push("END:VTIMEZONE".into());
    lines
}

fn event(uid: usize, properties: &[String]) -> Vec<String> {
    let mut lines = vec![
        "BEGIN:VEVENT".to_string(),
        format!("UID:z{uid}@example.com"),
        "DTSTAMP:20000101T000000Z".into(),
    ];
    lines.extend_from_slice(properties);
    lines.push("END:VEVENT".into());
    lines
}

fn object(components: Vec<Vec<String>>) -> Vec<String> {
    let mut lines = vec![
        "BEGIN:VCALENDAR".to_string(),
        "VERSION:2.0".into(),
        "PRODID:-//Example//Generated//EN".into(),
    ];
    lines.extend(components.into_iter().flatten());
    lines.push("END:VCALENDAR".into());
    lines
}

fn at(name: &str, tzid: &str, time: NaiveDateTime) -> String {
    format!("{name};TZID={tzid}:{}", local(time))
}

/// A series around one change of `year`: daily or weekly from days before it,
/// at a clock that is often skipped or repeated by the change.
fn around(random: &mut Random, uid: usize, tzid: &str, rules: Rules, year: i32) -> Vec<String> {
    let change = random.of(&[rules.forward, rules.back]);
    let day = sunday(year, change).date();
    let clock = random.of(&[(1, 30), (2, 30), (9, 0), (12, 0), (23, 30)]);
    let (frequency, before) = random.of(&[("DAILY", 2), ("DAILY", 0), ("WEEKLY", 14)]);
    let start = day.and_hms_opt(clock.0, clock.1, 0).unwrap() - TimeDelta::days(before);
    let mut all = vec![at("DTSTART", tzid, start)];
    match random.below(3) {
        0 => all.push(at("DTEND", tzid, start + TimeDelta::hours(1))),
        1 => all.push(format!("DURATION:{}", random.of(&["PT1H", "P1D", "PT24H"]))),
        _ => {}
    }
    all.push(format!(
        "RRULE:FREQ={frequency};COUNT={}",
        random.between(3, 6)
    ));
    event(uid, &all)
}

const KNOWN: [(&str, i64, (Change, Change)); 3] = [
    ("Europe/Berlin", 60, EUROPE),
    ("America/New_York", -300, AMERICA),
    ("Europe/London", 0, (change(3, -1, 1), change(10, -1, 2))),
];

fn known(random: &mut Random) -> (&'static str, Rules) {
    let (name, standard, (forward, back)) = random.of(&KNOWN);
    let rules = Rules {
        forward,
        back,
        standard,
        daylight: standard + 60,
    };
    (name, rules)
}

const KINDS: [&str; 12] = [
    "rules",
    "rules-from-1601",
    "dates",
    "change-of-rules",
    "known-name-that-agrees",
    "known-name-that-disagrees",
    "known-name-of-some-years",
    "one-offset",
    "parts-of-an-hour",
    "end-in-another-zone",
    "two-objects-one-name",
    "windows-name",
];

fn file(random: &mut Random, kind: &str) -> Vec<String> {
    let year = random.between(2008, 2030) as i32;
    let custom = random.of(&["Depot", "Annex/East", "example.com/Harbour"]);
    let one = |random: &mut Random, tzid: &str, observances, rules: Rules| {
        let series = around(random, 1, tzid, rules, year);
        object(vec![definition(tzid, observances), series])
    };
    match kind {
        "rules" => {
            let r = rules(random);
            one(random, custom, by_rules(r, 2007, None), r)
        }
        "rules-from-1601" => {
            let r = rules(random);
            one(random, custom, by_rules(r, 1601, None), r)
        }
        "dates" => {
            let r = rules(random);
            one(random, custom, by_dates(r, year - 1..=year + 1), r)
        }
        "change-of-rules" => {
            // One era of rules up to the year before, another from the year.
            let (forward, back) = EUROPE;
            let (later_forward, later_back) = AMERICA;
            let standard = 60 * random.between(-10, 11);
            let old = Rules {
                forward,
                back,
                standard,
                daylight: standard + 60,
            };
            let new = Rules {
                forward: later_forward,
                back: later_back,
                ..old
            };
            let mut all = by_rules(old, 2000, Some(year - 1));
            all.extend(by_rules(new, year, None));
            let r = random.of(&[new, new, old]);
            one(random, custom, all, r)
        }
        "known-name-that-agrees" => {
            let (name, r) = known(random);
            one(random, name, by_rules(r, 2007, None), r)
        }
        "known-name-that-disagrees" => {
            let (name, r) = known(random);
            let shift = random.of(&[180, -180, 330]);
            let other = Rules {
                standard: r.standard + shift,
                daylight: r.daylight + shift,
                ..r
            };
            one(random, name, by_rules(other, 2007, None), other)
        }
        "known-name-of-some-years" => {
            let (name, r) = known(random);
            let shift = random.of(&[0, 0, 180]);
            let other = Rules {
                standard: r.standard + shift,
                daylight: r.daylight + shift,
                ..r
            };
            // The series is before, inside or after the years written.
            let written = year + random.of(&[-4, 0, 4]);
            let all = by_dates(other, written..=written + 1);
            one(random, name, all, other)
        }
        "one-offset" => {
            let standard = 60 * random.between(-12, 14);
            let tzid = random.of(&["Depot", "Europe/Berlin", "Asia/Tokyo"]);
            let all = vec![observance(
                "STANDARD",
                NaiveDate::from_ymd_opt(1970, 1, 1).unwrap().into(),
                standard,
                standard,
                None,
            )];
            let r = Rules {
                forward: EUROPE.0,
                back: EUROPE.1,
                standard,
                daylight: standard,
            };
            one(random, tzid, all, r)
        }
        "parts-of-an-hour" => {
            let standard = random.of(&[330, 345, -210, 570, 765]);
            // The last has a change of half an hour, one a change downwards.
            let delta = random.of(&[60, 30, -60]);
            let r = Rules {
                forward: EUROPE.0,
                back: EUROPE.1,
                standard,
                daylight: standard + delta,
            };
            one(random, custom, by_rules(r, 2007, None), r)
        }
        "end-in-another-zone" => {
            let (first, second) = (rules(random), rules(random));
            let change = random.of(&[first.forward, first.back]);
            let start = sunday(year, change).date().and_hms_opt(0, 30, 0).unwrap();
            let start = start - TimeDelta::days(1);
            let series = event(
                1,
                &[
                    at("DTSTART", "Depot", start),
                    at("DTEND", "Annex", start + TimeDelta::hours(30)),
                    "RRULE:FREQ=DAILY;COUNT=4".into(),
                ],
            );
            object(vec![
                definition("Depot", by_rules(first, 2007, None)),
                definition("Annex", by_rules(second, 2007, None)),
                series,
            ])
        }
        "two-objects-one-name" => {
            let (first, second) = (rules(random), rules(random));
            let mut lines = one(random, "Depot", by_rules(first, 2007, None), first);
            let series = around(random, 2, "Depot", second, year);
            lines.extend(object(vec![
                definition("Depot", by_rules(second, 2007, None)),
                series,
            ]));
            lines
        }
        "windows-name" => {
            let (name, standard) = random.of(&[
                ("W. Europe Standard Time", 60),
                ("Eastern Standard Time", -300),
                ("Tokyo Standard Time", 540),
            ]);
            // The definition is that of the name, or three hours from it.
            let standard = standard + random.of(&[0, 180]);
            let (forward, back) = EUROPE;
            let r = Rules {
                forward,
                back,
                standard,
                daylight: standard + 60,
            };
            let tzid = format!("\"{name}\"");
            let series = around(random, 1, &tzid, r, year);
            object(vec![definition(name, by_rules(r, 1601, None)), series])
        }
        _ => unreachable!("{kind}"),
    }
}

/// The name and the text of each file.
pub fn all() -> Vec<(String, String)> {
    let mut random = Random(0x0C_CA_07_03);
    KINDS
        .iter()
        .flat_map(|kind| (0..OF_EACH).map(move |i| (*kind, i)))
        .map(|(kind, i)| {
            let lines = file(&mut random, kind);
            let text = lines.iter().map(|line| format!("{line}\r\n")).collect();
            (format!("{kind}-{i}"), text)
        })
        .collect()
}
