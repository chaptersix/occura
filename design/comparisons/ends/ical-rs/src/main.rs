//! Occurrences that overlap a window, from ical-rs. See the README for the format.
//! The argument is the version of ical-rs.
use ical::{recur::instant::IcalRecurTimeline, tree::cst::IcalCst, tzdb};
use std::io::BufRead;

/// A DATE is midnight in UTC in ical-rs.
fn shown(seconds: i64, date: bool) -> String {
    if !date {
        return seconds.to_string();
    }
    let day = ical::recur::IcalRecurDateTime::from_seconds(seconds);
    format!("D{:04}{:02}{:02}", day.year, day.month, day.day)
}

fn occurrences(from: i64, to: i64, body: &str) -> String {
    let body = body.replace("\\n", "\r\n");
    let text = format!(
        "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//x//EN\r\nBEGIN:VEVENT\r\nUID:1\r\n\
         DTSTAMP:20240101T000000Z\r\n{body}\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n"
    );
    let Ok(calendar) = IcalCst::parse(&text) else {
        return "!Refused".into();
    };
    let calendar = calendar.decode();
    let zones = tzdb::zones(&calendar.components, 2040);
    let events = IcalRecurTimeline::of_uid(&calendar.components, "1", &zones);
    let pairs = events.expand(from, to).map(|event| {
        let (start, end) = (shown(event.start, event.date), shown(event.end, event.date));
        format!("{start} {end}")
    });
    pairs.collect::<Vec<_>>().join(",")
}

fn main() {
    let version = std::env::args().nth(1).expect("the version of ical-rs");
    println!(
        "ical-rs {version}, tzdb {} bundled",
        tzdb::version().unwrap()
    );
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let (window, body) = line.split_once('|').unwrap();
        let (from, to) = window.split_once(' ').unwrap();
        let answer = occurrences(from.parse().unwrap(), to.parse().unwrap(), body);
        println!("{answer}");
    }
}
