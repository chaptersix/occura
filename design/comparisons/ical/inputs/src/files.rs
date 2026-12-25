//! Calendar files for the recorders: the hand-written ones of
//! `design/corpus/written/`, two generated sets and the vendored ones of
//! `design/corpus/vendored/`. Only the `.ics` files are read, never the expected
//! answers beside the first.
//!
//! A line of `files-<set>.tsv` has three columns, separated by tabs: the members
//! of a JSON object that name the input, the window in Unix seconds, and the path
//! of the file from the root of the repository. The bytes of a file reach a
//! recorder as they are.

mod generate;
pub mod vendored;

use crate::{instant, json, parse, seconds};
use chrono::{NaiveDateTime, TimeDelta};
use std::path::Path;

const WRITTEN: &str = "design/corpus/written";
const MARGIN: TimeDelta = TimeDelta::days(40);
const LONGEST: TimeDelta = TimeDelta::days(400);

/// The lines of a file, unfolded, in capitals. Bytes that are not UTF-8 are
/// replaced: this is only for the choice of a window.
fn lines(octets: &[u8]) -> String {
    String::from_utf8_lossy(octets)
        .to_ascii_uppercase()
        .replace('\r', "")
        .replace("\n ", "")
        .replace("\n\t", "")
}

/// Hours, minutes and seconds that no rule with whole minutes starts at.
fn off_boundary(time: NaiveDateTime) -> NaiveDateTime {
    time.date().and_hms_opt(3, 7, 13).unwrap()
}

/// A window from 40 days before the first date that the file writes to 40 days
/// after the last one.
fn window(text: &str) -> (NaiveDateTime, NaiveDateTime) {
    let names = [
        "DTSTART",
        "DTEND",
        "DUE",
        "RECURRENCE-ID",
        "RDATE",
        "EXDATE",
    ];
    let dates: Vec<NaiveDateTime> = text
        .lines()
        .filter(|line| names.iter().any(|name| line.starts_with(name)))
        .filter_map(|line| line.rsplit_once(':'))
        .flat_map(|(_, values)| values.split([',', '/']).filter_map(|v| parse(v.trim())))
        .filter(|time| (1970..=2100).contains(&chrono::Datelike::year(time)))
        .collect();
    let at = parse("20240101T000000Z").unwrap();
    let mut low = dates.iter().min().copied().unwrap_or(at);
    let mut high = dates.iter().max().copied().unwrap_or(at);
    // A rule by the second holds too many instances for a window of days.
    if text
        .lines()
        .any(|l| l.starts_with("RRULE") && l.contains("FREQ=SECONDLY"))
    {
        let half = TimeDelta::seconds(30);
        return (high - half, high + half);
    }
    if high - low > LONGEST {
        (low, high) = (dates[0], dates[0]);
    }
    (off_boundary(low - MARGIN), off_boundary(high + MARGIN))
}

fn row(head: String, octets: &[u8], path: &str) -> String {
    let (from, to) = window(&lines(octets));
    format!(
        "{head},\"window\":[\"{}\",\"{}\"]\t{} {}\t{path}\n",
        instant(from),
        instant(to),
        seconds(from),
        seconds(to)
    )
}

/// The hand-written files without a VTIMEZONE of their own.
fn written() -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(WRITTEN)
        .expect("run from the root of the repository")
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".ics"))
        .collect();
    names.sort();
    names
        .iter()
        .filter_map(|name| {
            let path = format!("{WRITTEN}/{name}");
            let octets = std::fs::read(&path).unwrap();
            let zones = lines(&octets).lines().any(|l| l == "BEGIN:VTIMEZONE");
            (!zones).then(|| row(format!("\"file\":{}", json::string(name)), &octets, &path))
        })
        .collect()
}

pub fn write(directory: &str) {
    let files = Path::new(directory).join("files");
    std::fs::create_dir_all(&files).unwrap();
    let generated = |all: Vec<(String, String)>| {
        all.iter()
            .map(|(name, text)| {
                let path = format!("{directory}/files/{name}.ics");
                std::fs::write(&path, text).unwrap();
                let head = format!(
                    "\"case\":{},\"input\":{}",
                    json::string(name),
                    json::string(&text.replace("\r\n", "\n"))
                );
                // The line ends of the input are CRLF, except where a case says
                // otherwise, and then none is.
                let head = format!("{head},\"crlf\":{}", text.contains("\r\n"));
                row(head, text.as_bytes(), &path)
            })
            .collect::<Vec<_>>()
    };
    for (set, rows) in [
        ("written", written()),
        ("generated", generated(generate::ordinary())),
        ("irregular", generated(generate::irregular())),
    ] {
        std::fs::write(format!("{directory}/files-{set}.tsv"), rows.concat()).unwrap();
        println!("files {set}: {} inputs", rows.len());
    }
    let rows = vendored::rows();
    std::fs::write(format!("{directory}/vendored.tsv"), rows.concat()).unwrap();
    println!("vendored: {} inputs", rows.len());
}
