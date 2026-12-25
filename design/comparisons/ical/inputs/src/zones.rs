//! Calendar files with their own VTIMEZONE: the hand-written ones of
//! `design/corpus/written/`, a generated set and the vendored ones of
//! `design/corpus/vendored/`. Only the `.ics` files are read, never the expected
//! answers beside the first.
//!
//! A line of `zones-<set>.tsv` has four columns, separated by tabs: the members
//! of a JSON object that name the input, the window in Unix seconds, the path of
//! the file from the root of the repository, and the ranges of Unix seconds in
//! which the offsets of its zones are read, as `from:to,from:to`.

mod generate;

use crate::{files::vendored, instant, json, parse, seconds};
use chrono::{Datelike, Months, NaiveDate, NaiveDateTime, TimeDelta};
use std::path::Path;

const WRITTEN: &str = "design/corpus/written";
const BEFORE: TimeDelta = TimeDelta::days(40);
const AFTER: Months = Months::new(5 * 12);

/// The lines of a file, unfolded, in capitals. Bytes that are not UTF-8 are
/// replaced: this is only for the choice of a window and of ranges.
fn lines(octets: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(octets)
        .to_ascii_uppercase()
        .replace('\r', "")
        .replace("\n ", "")
        .replace("\n\t", "")
        .lines()
        .map(str::to_string)
        .collect()
}

const DATED: [&str; 6] = [
    "DTSTART",
    "DTEND",
    "DUE",
    "RDATE",
    "EXDATE",
    "RECURRENCE-ID",
];

/// The dates of a line that is one of `DATED`. Of a date-time, the clock is
/// dropped where it is no clock.
fn values(line: &str) -> Vec<NaiveDateTime> {
    if !DATED.iter().any(|name| line.starts_with(name)) {
        return Vec::new();
    }
    line.rsplit_once(':').map_or(Vec::new(), |(_, values)| {
        values
            .split([',', '/'])
            .filter_map(|v| parse(v.trim()))
            .filter(|time| (1..=9999).contains(&time.year()))
            .collect()
    })
}

fn first() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(1, 1, 1).unwrap().into()
}

fn last() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(9999, 12, 31)
        .unwrap()
        .and_hms_opt(23, 59, 59)
        .unwrap()
}

/// The window of the occurrences: from 40 days before the first date that a
/// VEVENT, VTODO or VJOURNAL writes to five years after the last one.
fn window(lines: &[String]) -> (NaiveDateTime, NaiveDateTime) {
    let mut inside = 0;
    let mut dates = Vec::new();
    for line in lines {
        let component = |name: &str| ["VEVENT", "VTODO", "VJOURNAL"].contains(&name);
        match line.split_once(':') {
            Some(("BEGIN", name)) if component(name) => inside += 1,
            Some(("END", name)) if component(name) => inside -= 1,
            _ if inside > 0 => dates.extend(values(line)),
            _ => {}
        }
    }
    let at = parse("20240101T000000Z").unwrap();
    let low = dates.iter().min().copied().unwrap_or(at);
    let high = dates.iter().max().copied().unwrap_or(at);
    let off = |time: NaiveDateTime| time.date().and_hms_opt(3, 7, 13).unwrap();
    let low = low
        .checked_sub_signed(BEFORE)
        .map_or(first(), |t| off(t).max(first()));
    let high = high
        .checked_add_months(AFTER)
        .map_or(last(), |t| off(t).min(last()));
    (low, high)
}

/// The ranges in which offsets are read: for every year that the file writes in
/// a date or in the UNTIL of a rule, from 2 years before it to the end of the
/// second year after it. Ranges that touch are one.
fn ranges(lines: &[String], also: &[i32]) -> Vec<(NaiveDateTime, NaiveDateTime)> {
    let mut years: Vec<i32> = also.to_vec();
    for line in lines {
        years.extend(values(line).iter().map(Datelike::year));
        if line.starts_with("RRULE") {
            years.extend(
                line.split([':', ';'])
                    .filter_map(|part| part.strip_prefix("UNTIL="))
                    .filter_map(parse)
                    .map(|time| time.year())
                    .filter(|year| (1..=9999).contains(year)),
            );
        }
    }
    years.sort_unstable();
    years.dedup();
    let mut spans: Vec<(i32, i32)> = Vec::new();
    for year in years {
        let (from, to) = ((year - 2).max(1), (year + 3).min(10_000));
        match spans.last_mut() {
            Some(span) if from <= span.1 => span.1 = to,
            _ => spans.push((from, to)),
        }
    }
    let january = |year: i32| {
        NaiveDate::from_ymd_opt(year, 1, 1)
            .filter(|_| year <= 9999)
            .map_or(last(), Into::into)
    };
    spans
        .into_iter()
        .map(|(from, to)| (january(from), january(to)))
        .collect()
}

/// For each yearly rule with a COUNT in a definition, the year of its last
/// onset if every year has one: the year of DTSTART and COUNT − 1 intervals.
/// No year that the file writes need be near it.
fn counted(lines: &[String]) -> Vec<i32> {
    let mut years = Vec::new();
    let (mut start, mut rule) = (None, None);
    for line in lines {
        match line.as_str() {
            "BEGIN:STANDARD" | "BEGIN:DAYLIGHT" => (start, rule) = (None, None),
            "END:STANDARD" | "END:DAYLIGHT" => {
                years.extend(
                    start
                        .zip(rule)
                        .and_then(|(year, rule)| last_year(year, rule)),
                );
                (start, rule) = (None, None);
            }
            _ if line.starts_with("DTSTART") => {
                start = values(line).first().map(Datelike::year);
            }
            _ if line.starts_with("RRULE:") => rule = Some(&line[6..]),
            _ => {}
        }
    }
    years
}

fn last_year(start: i32, rule: &str) -> Option<i32> {
    let part = |name: &str| rule.split(';').find_map(|p| p.strip_prefix(name));
    if part("FREQ=") != Some("YEARLY") {
        return None;
    }
    let count: i64 = part("COUNT=")?.parse().ok()?;
    let interval: i64 = part("INTERVAL=").map_or(Some(1), |i| i.parse().ok())?;
    let last = i64::from(start).checked_add((count - 1).checked_mul(interval)?)?;
    i32::try_from(last).ok().filter(|y| (1..=9999).contains(y))
}

/// A line of the input. `also` are years for the ranges beside those written.
fn row(head: String, octets: &[u8], path: &str, also: fn(&[String]) -> Vec<i32>) -> String {
    let lines = lines(octets);
    let (from, to) = window(&lines);
    let ranges = ranges(&lines, &also(&lines));
    let shown: Vec<String> = ranges
        .iter()
        .map(|(from, to)| format!("[\"{}\",\"{}\"]", instant(*from), instant(*to)))
        .collect();
    let given: Vec<String> = ranges
        .iter()
        .map(|(from, to)| format!("{}:{}", seconds(*from), seconds(*to)))
        .collect();
    format!(
        "{head},\"window\":[\"{}\",\"{}\"],\"ranges\":[{}]\t{} {}\t{path}\t{}\n",
        instant(from),
        instant(to),
        shown.join(","),
        seconds(from),
        seconds(to),
        given.join(",")
    )
}

/// The `.ics` files of a directory under `design/corpus/written/`, in the order
/// of their names.
fn names(directory: &str) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(directory)
        .expect("run from the root of the repository")
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".ics"))
        .collect();
    names.sort();
    names
}

/// The hand-written files with a VTIMEZONE of their own: all of `zones/`, and
/// those beside it that `files-written.tsv` leaves out.
fn written() -> Vec<String> {
    let beside = names(WRITTEN)
        .into_iter()
        .map(|name| (name, false))
        .collect::<Vec<_>>();
    let inside = names(&format!("{WRITTEN}/zones"))
        .into_iter()
        .map(|name| (format!("zones/{name}"), true));
    beside
        .into_iter()
        .chain(inside)
        .filter_map(|(name, all)| {
            let path = format!("{WRITTEN}/{name}");
            let octets = std::fs::read(&path).unwrap();
            let zones = all || lines(&octets).iter().any(|l| l == "BEGIN:VTIMEZONE");
            let head = format!("\"file\":{}", json::string(&name));
            zones.then(|| row(head, &octets, &path, none))
        })
        .collect()
}

/// The ranges of the written and generated files are those of the years that
/// they write, and no more.
fn none(_: &[String]) -> Vec<i32> {
    Vec::new()
}

/// The vendored files with a VTIMEZONE.
fn vendored_rows() -> Vec<String> {
    vendored::all()
        .into_iter()
        .filter(|(_, _, octets)| lines(octets).iter().any(|l| l == "BEGIN:VTIMEZONE"))
        .map(|(path, head, octets)| row(head, &octets, &path, counted))
        .collect()
}

pub fn write(directory: &str) {
    let files = Path::new(directory).join("zones");
    std::fs::create_dir_all(&files).unwrap();
    let generated: Vec<String> = generate::all()
        .iter()
        .map(|(name, text)| {
            let path = format!("{directory}/zones/{name}.ics");
            std::fs::write(&path, text).unwrap();
            let head = format!(
                "\"case\":{},\"input\":{}",
                json::string(name),
                json::string(&text.replace("\r\n", "\n"))
            );
            row(head, text.as_bytes(), &path, none)
        })
        .collect();
    for (set, rows) in [
        ("written", written()),
        ("generated", generated),
        ("vendored", vendored_rows()),
    ] {
        std::fs::write(format!("{directory}/zones-{set}.tsv"), rows.concat()).unwrap();
        println!("zones {set}: {} inputs", rows.len());
    }
}
