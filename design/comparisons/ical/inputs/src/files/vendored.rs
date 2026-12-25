//! The vendored calendar files. A line of their results may hold nothing of a
//! file but its path, how many components it has of each kind, the names of its
//! zones, and dates and times.

use super::{lines, off_boundary};
use crate::{instant, json, parse, seconds};
use chrono::{NaiveDateTime, TimeDelta};
use std::collections::{BTreeMap, BTreeSet};

const VENDORED: &str = "design/corpus/vendored";

/// The names of components that a line counts. Every other is `other`.
const KINDS: [&str; 11] = [
    "VCALENDAR",
    "VEVENT",
    "VTODO",
    "VJOURNAL",
    "VFREEBUSY",
    "VTIMEZONE",
    "STANDARD",
    "DAYLIGHT",
    "VALARM",
    "VAVAILABILITY",
    "AVAILABLE",
];

/// The first DTSTART, or else the first DUE, of an event, a to-do or a journal.
fn first(text: &str) -> Option<NaiveDateTime> {
    let of = |name: &str| {
        let mut open: Vec<&str> = Vec::new();
        text.lines().find_map(|line| {
            if let Some(kind) = line.strip_prefix("BEGIN:") {
                open.push(kind);
            } else if line.starts_with("END:") {
                open.pop();
            } else if matches!(open.last(), Some(&("VEVENT" | "VTODO" | "VJOURNAL")))
                && line.starts_with(name)
                && line[name.len()..].starts_with([':', ';'])
            {
                return parse(line.rsplit_once(':')?.1.trim());
            }
            None
        })
    };
    of("DTSTART").or_else(|| of("DUE"))
}

/// From 40 days before the first start to 400 days after it, so that a yearly
/// rule shows a second instance. 30 seconds on each side of it for a file with
/// a rule by the second.
fn window(text: &str) -> (NaiveDateTime, NaiveDateTime) {
    let first = first(text).unwrap_or_else(|| parse("20240101T000000Z").unwrap());
    if text
        .lines()
        .any(|l| l.starts_with("RRULE") && l.contains("FREQ=SECONDLY"))
    {
        let half = TimeDelta::seconds(30);
        return (first - half, first + half);
    }
    (
        off_boundary(first - TimeDelta::days(40)),
        off_boundary(first + TimeDelta::days(400)),
    )
}

/// The TZID parameters and the TZID properties of a file, unfolded.
fn zone_names(octets: &[u8]) -> BTreeSet<String> {
    let text = String::from_utf8_lossy(octets)
        .replace('\r', "")
        .replace("\n ", "")
        .replace("\n\t", "");
    let mut names = BTreeSet::new();
    for line in text.lines() {
        if let Some((head, value)) = line.split_once(':')
            && head.eq_ignore_ascii_case("TZID")
        {
            names.insert(value.to_string());
        }
        // The parameters end at the first colon outside quotes.
        let mut quoted = false;
        let end = line
            .find(|c| {
                quoted ^= c == '"';
                c == ':' && !quoted
            })
            .unwrap_or(line.len());
        let head = &line[..end];
        for (at, _) in head.to_ascii_uppercase().match_indices(";TZID=") {
            let value = &head[at + 6..];
            let value = match value.strip_prefix('"') {
                Some(rest) => rest.split('"').next(),
                None => value.split(';').next(),
            };
            names.extend(value.map(String::from));
        }
    }
    names
}

/// The members of a line that name a file, and nothing else of it.
fn head(name: &str, octets: &[u8]) -> String {
    let text = lines(octets);
    let mut counts = BTreeMap::new();
    for kind in text.lines().filter_map(|l| l.strip_prefix("BEGIN:")) {
        let kind = if KINDS.contains(&kind) { kind } else { "other" };
        *counts.entry(kind).or_insert(0) += 1;
    }
    let counts: Vec<String> = counts
        .iter()
        .map(|(kind, n)| format!("{}:{n}", json::string(kind)))
        .collect();
    let zones: Vec<String> = zone_names(octets).iter().map(|z| json::string(z)).collect();
    format!(
        "\"file\":{},\"components\":{{{}}},\"tzids\":[{}]",
        json::string(name),
        counts.join(","),
        zones.join(",")
    )
}

fn row(name: &str, octets: &[u8]) -> String {
    let (from, to) = window(&lines(octets));
    format!(
        "{},\"window\":[\"{}\",\"{}\"]\t{} {}\t{VENDORED}/{name}\n",
        head(name, octets),
        instant(from),
        instant(to),
        seconds(from),
        seconds(to)
    )
}

/// Every file, in the order of the paths: its path below the directory, the
/// members that name it and its bytes.
pub fn all() -> Vec<(String, String, Vec<u8>)> {
    paths()
        .into_iter()
        .map(|name| {
            let octets = std::fs::read(format!("{VENDORED}/{name}")).unwrap();
            (format!("{VENDORED}/{name}"), head(&name, &octets), octets)
        })
        .collect()
}

/// The paths below the directory, in order.
fn paths() -> Vec<String> {
    let mut names = Vec::new();
    for source in std::fs::read_dir(VENDORED).expect("run from the root of the repository") {
        let source = source.unwrap().file_name().into_string().unwrap();
        for file in std::fs::read_dir(format!("{VENDORED}/{source}")).unwrap() {
            let file = file.unwrap().file_name().into_string().unwrap();
            if file.ends_with(".ics") {
                names.push(format!("{source}/{file}"));
            }
        }
    }
    names.sort();
    names
}

/// One line for each file, in the order of the paths.
pub fn rows() -> Vec<String> {
    paths()
        .iter()
        .map(|name| {
            let octets = std::fs::read(format!("{VENDORED}/{name}")).unwrap();
            row(name, &octets)
        })
        .collect()
}
