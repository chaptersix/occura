//! Writes the inputs of the recorders, one directory given as the argument.
//!
//! `cases.tsv` holds the inputs of the hand-derived cases of
//! `design/series_cases.rs`. `generated.tsv` holds ordinary series from fixed
//! seeds and `irregular.tsv` series aimed at what the plan excludes. Only the
//! inputs of the cases are read, never an expected answer.
//!
//! A line has four columns, separated by tabs: the members of a JSON object
//! that describe the input, the window in Unix seconds, and the calendar with
//! `\n` between its lines. A calendar of `-` means that the input cannot be
//! written as one.

mod files;
mod generate;
mod json;
mod zones;

#[allow(dead_code)]
#[path = "../../../../series_cases.rs"]
mod series_cases;

use chrono::{DateTime, NaiveDate, NaiveDateTime, TimeDelta, Utc};
use series_cases::{Ask, Overrides};

/// What one line describes: a series and the window in which to expand it.
pub struct Input {
    /// Members of the JSON object, without braces.
    pub head: String,
    /// The lines of the master, whether it is cancelled, and its SEQUENCE.
    pub master: Option<(String, bool, u32)>,
    pub overrides: Vec<String>,
    pub window: (NaiveDateTime, NaiveDateTime),
    pub expressible: bool,
}

/// The longest window that is given to a library. A longer one is replaced:
/// ical4j holds every instance of a window in memory.
const LONGEST: TimeDelta = TimeDelta::days(400);
const MARGIN: TimeDelta = TimeDelta::days(40);

fn first() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(1, 1, 1).unwrap().into()
}

fn last() -> NaiveDateTime {
    NaiveDate::from_ymd_opt(9999, 12, 31)
        .unwrap()
        .and_hms_opt(23, 59, 59)
        .unwrap()
}

pub fn parse(text: &str) -> Option<NaiveDateTime> {
    let text = text.strip_suffix('Z').unwrap_or(text);
    match text.len() {
        8 => NaiveDate::parse_from_str(text, "%Y%m%d")
            .ok()
            .map(Into::into),
        15 => NaiveDateTime::parse_from_str(text, "%Y%m%dT%H%M%S").ok(),
        _ => None,
    }
}

pub fn instant(time: NaiveDateTime) -> String {
    time.format("%Y%m%dT%H%M%SZ").to_string()
}

pub fn seconds(time: NaiveDateTime) -> i64 {
    DateTime::<Utc>::from_naive_utc_and_offset(time, Utc).timestamp()
}

/// The dates and date-times written in the lines of a component.
fn written(lines: &str) -> impl Iterator<Item = NaiveDateTime> + '_ {
    let names = ["DTSTART", "DTEND", "RECURRENCE-ID", "RDATE", "EXDATE"];
    lines
        .lines()
        .filter(move |line| names.iter().any(|name| line.starts_with(name)))
        .filter_map(|line| line.split_once(':'))
        .flat_map(|(_, values)| values.split([',', '/']).filter_map(parse))
}

/// A window around what the input writes, and around `also`.
fn around(
    master: &str,
    overrides: &[String],
    also: Option<NaiveDateTime>,
) -> (NaiveDateTime, NaiveDateTime) {
    let all: Vec<_> = written(master)
        .chain(overrides.iter().flat_map(|lines| written(lines)))
        .chain(also)
        .collect();
    let low = all.iter().min().copied();
    let high = all.iter().max().copied();
    let (Some(mut low), Some(mut high)) = (low, high) else {
        let at = parse("20240101T000000Z").unwrap();
        return (at - MARGIN, at + MARGIN);
    };
    if high - low > LONGEST {
        (low, high) = (all[0], all[0]);
    }
    let low = low
        .checked_sub_signed(MARGIN)
        .map_or(first(), |t| t.max(first()));
    let high = high
        .checked_add_signed(MARGIN)
        .map_or(last(), |t| t.min(last()));
    (low, high)
}

fn name_of(ask: &Ask) -> &'static str {
    match ask {
        Ask::Build => "Build",
        Ask::Items => "Items",
        Ask::Overlap(..) => "Overlap",
        Ask::Starts(..) => "Starts",
        Ask::Next(_) => "Next",
        Ask::Matches(_) => "Matches",
        Ask::Unmatched => "Unmatched",
        Ask::InSet { .. } => "InSet",
        Ask::Within(_, ask) => name_of(ask),
    }
}

/// The window of a question, or the instant it is about.
fn asked(ask: &Ask) -> (Option<(&str, &str)>, Option<&str>) {
    match *ask {
        Ask::Overlap(from, to, ..) | Ask::Starts(from, to, ..) => (Some((from, to)), None),
        Ask::InSet { from, to, .. } => (Some((from, to)), None),
        Ask::Next(at) | Ask::Matches(at) => (None, Some(at)),
        Ask::Within(_, ask) => asked(ask),
        Ask::Build | Ask::Items | Ask::Unmatched => (None, None),
    }
}

fn hand_derived() -> Vec<Input> {
    let mut out = Vec::new();
    for case in series_cases::ALL.iter().flat_map(|part| part.iter()) {
        let series = &case.series;
        let master = series
            .master
            .map(|m| (m.text.to_string(), m.cancelled, m.sequence));
        let mut head = format!(
            "\"case\":{},\"ask\":\"{}\"",
            json::string(case.name),
            name_of(&case.ask)
        );
        head += &format!(",\"zone\":{}", json::string(series.zone));
        head += &format!(
            ",\"policy\":\"{:?}/{:?}\"",
            series.policy.gap, series.policy.overlap
        );
        head += &format!(",\"master\":{}", json::component(master.as_ref()));
        let overrides: Vec<String> = match series.overrides {
            Overrides::Listed(all) => {
                head += &format!(",\"overrides\":{}", json::strings(all));
                all.iter().map(|lines| lines.to_string()).collect()
            }
            Overrides::Generated {
                count,
                first,
                step,
                rest,
                last,
            } => {
                head += &format!(
                    ",\"generated_overrides\":{{\"count\":{count},\"first\":{},\"step\":{step},\"rest\":{},\"last\":{}}}",
                    json::string(first),
                    json::string(rest),
                    json::string(last)
                );
                let start = parse(first).expect("a first key");
                (0..count)
                    .map(|i| {
                        if i + 1 == count && !last.is_empty() {
                            return last.to_string();
                        }
                        let key = instant(start + TimeDelta::seconds(step * i as i64));
                        match rest {
                            "" => format!("RECURRENCE-ID:{key}"),
                            _ => format!("RECURRENCE-ID:{key}\n{rest}"),
                        }
                    })
                    .collect()
            }
        };
        let (window, at) = asked(&case.ask);
        let at = at.and_then(parse);
        let text = master.as_ref().map_or("", |m| m.0.as_str());
        let given = window
            .map(|(from, to)| (parse(from).expect("from"), parse(to).expect("to")))
            .filter(|(from, to)| *to - *from <= LONGEST);
        let window = given.unwrap_or_else(|| around(text, &overrides, at));
        // A length attached to a compiled plan is not part of any component.
        let attached = series.master.and_then(|m| m.attached);
        if let Some((days, secs)) = attached {
            head += &format!(",\"attached\":[{days},{secs}]");
        }
        out.push(Input {
            head,
            master,
            overrides,
            window,
            expressible: attached.is_none(),
        });
    }
    out
}

/// The VEVENT of a component. A missing DTSTAMP is the earliest one, as a
/// missing one is earlier than any other.
fn event(lines: &str, cancelled: bool, sequence: u32) -> String {
    let mut out = String::from("BEGIN:VEVENT\nUID:series@example.com\n");
    if !lines.lines().any(|line| line.starts_with("DTSTAMP")) {
        out += "DTSTAMP:19700101T000000Z\n";
    }
    if !lines.is_empty() {
        out += lines;
        out += "\n";
    }
    if sequence > 0 {
        out += &format!("SEQUENCE:{sequence}\n");
    }
    if cancelled {
        out += "STATUS:CANCELLED\n";
    }
    out += "END:VEVENT\n";
    out
}

fn row(input: &Input) -> String {
    let (from, to) = input.window;
    let head = format!(
        "{},\"window\":[\"{}\",\"{}\"]",
        input.head,
        instant(from),
        instant(to)
    );
    let calendar = if input.expressible {
        let mut text =
            String::from("BEGIN:VCALENDAR\nVERSION:2.0\nPRODID:-//example.com//record//EN\n");
        if let Some((lines, cancelled, sequence)) = &input.master {
            text += &event(lines, *cancelled, *sequence);
        }
        for lines in &input.overrides {
            text += &event(lines, false, 0);
        }
        text += "END:VCALENDAR\n";
        assert!(!text.contains(['\t', '\r', '\\']), "{head}");
        text.replace('\n', "\\n")
    } else {
        "-".into()
    };
    format!("{head}\t{} {}\t{calendar}\n", seconds(from), seconds(to))
}

fn main() {
    let directory = std::env::args().nth(1).expect("the output directory");
    std::fs::create_dir_all(&directory).unwrap();
    for (set, inputs) in [
        ("cases", hand_derived()),
        ("generated", generate::ordinary()),
        ("irregular", generate::irregular()),
    ] {
        let rows: String = inputs.iter().map(row).collect();
        std::fs::write(format!("{directory}/{set}.tsv"), rows).unwrap();
        println!("{set}: {} inputs", inputs.len());
    }
    files::write(&directory);
    zones::write(&directory);
}
