//! What ical-rs returns for the inputs of `../inputs`, one JSON object for each
//! line of standard input. The argument is the version of ical-rs.

use ical::{
    recur::{IcalRecurDateTime, instant::IcalRecurTimeline},
    tree::cst::IcalCst,
    tzdb,
};
use std::io::{BufRead, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};

/// The most occurrences that a line holds.
const MOST: usize = 100;
/// The last year for which the zones are completed from the database. The
/// library completes none past 1 January 9999, whatever is asked.
const THROUGH: i32 = 9999;
const UID: &str = "series@example.com";

fn text(time: IcalRecurDateTime, date: bool) -> String {
    let day = format!("{:04}{:02}{:02}", time.year, time.month, time.day);
    if date {
        return day;
    }
    format!("{day}T{:02}{:02}{:02}", time.hour, time.minute, time.second)
}

/// An instant of the library as UTC, or a date or a reading without a zone.
fn shown(seconds: i64, date: bool, floating: bool) -> String {
    let time = IcalRecurDateTime::from_seconds(seconds);
    let zulu = if date || floating { "" } else { "Z" };
    format!("\"{}{zulu}\"", text(time, date))
}

fn quoted(message: &str) -> String {
    let escaped: String = message
        .chars()
        .flat_map(|c| match c {
            '"' | '\\' => vec!['\\', c],
            c if (c as u32) < 0x20 => vec![' '],
            c => vec![c],
        })
        .collect();
    format!("\"{escaped}\"")
}

/// The members of the answer: a status and what goes with it.
fn answer(from: i64, to: i64, calendar: &str) -> String {
    let calendar = match IcalCst::parse(calendar) {
        Ok(calendar) => calendar,
        Err(error) => {
            return format!(
                "\"status\":\"refused\",\"error\":{}",
                quoted(&error.to_string())
            );
        }
    };
    let calendar = calendar.decode();
    let zones = tzdb::zones(&calendar.components, THROUGH);
    let series = IcalRecurTimeline::of_uid(&calendar.components, UID, &zones);
    let mut found: Vec<String> = series
        .expand(from, to)
        .take(MOST + 1)
        .map(|o| {
            format!(
                "[{},{},{}]",
                shown(o.id_instant, o.date, o.floating),
                shown(o.start, o.date, o.floating),
                shown(o.end, o.date, o.floating)
            )
        })
        .collect();
    let more = found.len() > MOST;
    found.truncate(MOST);
    format!(
        "\"status\":\"answered\",\"occurrences\":[{}],\"more\":{more}",
        found.join(",")
    )
}

fn main() {
    let version = std::env::args().nth(1).expect("the version of ical-rs");
    let zones = tzdb::version().expect("bundled zone data");
    eprintln!("ical-rs {version}, tzdb {zones} bundled");
    std::panic::set_hook(Box::new(|_| {}));
    let mut out = std::io::stdout().lock();
    for line in std::io::stdin().lock().lines() {
        let line = line.unwrap();
        let mut columns = line.split('\t');
        let head = columns.next().unwrap();
        let window = columns.next().unwrap();
        let calendar = columns.next().unwrap();
        let (from, to) = window.split_once(' ').unwrap();
        let (from, to) = (from.parse().unwrap(), to.parse().unwrap());
        let result = if calendar == "-" {
            "\"status\":\"inexpressible\",\"error\":\"an attached length is no part of a calendar\""
                .into()
        } else {
            let calendar = calendar.replace("\\n", "\r\n");
            catch_unwind(AssertUnwindSafe(|| answer(from, to, &calendar))).unwrap_or_else(|panic| {
                let message = panic
                    .downcast_ref::<&str>()
                    .map(|m| (*m).to_string())
                    .or_else(|| panic.downcast_ref::<String>().cloned())
                    .unwrap_or_default();
                format!("\"status\":\"failed\",\"error\":{}", quoted(&message))
            })
        };
        writeln!(out, "{{\"library\":\"ical-rs {version}\",\"zone_data\":\"{zones} bundled\",{head},{result}}}").unwrap();
    }
}
