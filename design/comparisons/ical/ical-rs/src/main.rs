//! What ical-rs returns for the inputs of `../inputs`, one JSON object for each
//! line of standard input. The arguments are the version of ical-rs and, for
//! calendar files in place of series, `files`, `zones` for files whose own
//! zones are recorded too, or `vendored` for files of which a line may hold no
//! text: an error is then its class, and a row has `first`, the place of its
//! first component, in place of its UID. `zones-vendored` is both.

use ical::{
    component::{IcalComponent, IcalComponentKind, IcalComponentName},
    prop::{IcalPropKind, IcalPropName},
    recur::{IcalRecurDateTime, instant::IcalRecurTimeline},
    tree::cst::IcalCst,
    tz::IcalTz,
    tzdb,
    value::IcalValue,
};
use std::io::{BufRead, Write};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering};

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
    format!("\"status\":\"answered\",{}", occurrences(&series, from, to))
}

/// The members `occurrences` and `more` of a series.
fn occurrences(series: &IcalRecurTimeline, from: i64, to: i64) -> String {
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
    format!("\"occurrences\":[{}],\"more\":{more}", found.join(","))
}

fn uid(component: &IcalComponent<'_>) -> Option<String> {
    component.props.iter().find_map(|prop| match prop.value {
        IcalValue::Text(ref text) if matches!(prop.name, IcalPropName::Kind(IcalPropKind::Uid)) => {
            Some(text.0.to_string())
        }
        _ => None,
    })
}

fn has_occurrences(component: &IcalComponent<'_>) -> bool {
    matches!(
        component.name,
        IcalComponentName::Kind(
            IcalComponentKind::VEvent | IcalComponentKind::VTodo | IcalComponentKind::VJournal
        )
    )
}

/// Set for the vendored files, of which a line holds no text.
static VENDORED: AtomicBool = AtomicBool::new(false);

fn vendored() -> bool {
    VENDORED.load(Ordering::Relaxed)
}

/// One row: the answer for a series, or what went wrong.
fn expanded(
    object: usize,
    uid: Option<&str>,
    first: usize,
    from: i64,
    to: i64,
    series: impl FnOnce() -> IcalRecurTimeline,
) -> String {
    let result = catch_unwind(AssertUnwindSafe(|| occurrences(&series(), from, to))).map_or_else(
        |panic| format!("\"status\":\"failed\",{}", panicked(&*panic)),
        |found| format!("\"status\":\"answered\",{found}"),
    );
    let name = if vendored() {
        format!("\"first\":{first}")
    } else {
        format!("\"uid\":{}", uid.map_or_else(|| "null".into(), quoted))
    };
    format!("{{\"object\":{object},{name},{result}}}")
}

/// The members of a file that the parser rejected.
fn refused<E: std::fmt::Display + std::fmt::Debug>(error: &E) -> String {
    let message = if vendored() {
        // The name of the variant, without the line that it holds.
        format!("{error:?}").split('(').next().unwrap().to_string()
    } else {
        error.to_string()
    };
    format!("\"status\":\"refused\",\"error\":{}", quoted(&message))
}

/// The members of the answer for a calendar file: every object, and in each the
/// series of every UID, then every component without one.
fn file(from: i64, to: i64, octets: &[u8]) -> String {
    let mut rows = Vec::new();
    for (object, calendar) in IcalCst::parse_many(octets).enumerate() {
        let calendar = match calendar {
            Ok(calendar) => calendar,
            Err(error) => {
                return refused(&error);
            }
        };
        let calendar = calendar.decode();
        let components = &calendar.components;
        let zones = tzdb::zones(components, THROUGH);
        let mut uids: Vec<String> = Vec::new();
        for found in components
            .iter()
            .filter(|c| has_occurrences(c))
            .filter_map(uid)
        {
            if !uids.contains(&found) {
                uids.push(found);
            }
        }
        let series: Vec<_> = components.iter().filter(|c| has_occurrences(c)).collect();
        for found in &uids {
            let first = series
                .iter()
                .position(|c| uid(c).as_deref() == Some(found))
                .unwrap();
            rows.push(expanded(object, Some(found), first, from, to, || {
                IcalRecurTimeline::of_uid(components, found, &zones)
            }));
        }
        for (first, component) in series.iter().enumerate().filter(|(_, c)| uid(c).is_none()) {
            rows.push(expanded(object, None, first, from, to, || {
                IcalRecurTimeline::of_component(component, &zones)
            }));
        }
    }
    format!("\"status\":\"read\",\"rows\":[{}]", rows.join(","))
}

/// The most changes of offset that a range of a zone holds.
const MOST_CHANGES: usize = 200;

/// The members `occurrences` and `more` of a series, each occurrence with the
/// two offsets that this library does not give.
fn occurrences_without_offsets(series: &IcalRecurTimeline, from: i64, to: i64) -> String {
    let mut found: Vec<String> = series
        .expand(from, to)
        .take(MOST + 1)
        .map(|o| {
            format!(
                "[{},{},{},null,null]",
                shown(o.id_instant, o.date, o.floating),
                shown(o.start, o.date, o.floating),
                shown(o.end, o.date, o.floating)
            )
        })
        .collect();
    let more = found.len() > MOST;
    found.truncate(MOST);
    format!("\"occurrences\":[{}],\"more\":{more}", found.join(","))
}

/// The offset at the start of each range and every later change in it, with
/// whether changes are left out. An offset at an instant is what
/// `IcalTz::local` gives. It takes the offset of the last transition at or
/// before the instant, so the changes are read from the transitions.
fn offsets(zone: &IcalTz, ranges: &[(i64, i64)]) -> String {
    let mut more = false;
    let ranges: Vec<String> = ranges
        .iter()
        .map(|&(from, to)| {
            let year = IcalRecurDateTime::from_seconds(to).year;
            let transitions = zone.transitions(year.saturating_add(1));
            let at = |i: usize| transitions[i].local.seconds() - i64::from(transitions[i].from);
            let mut offset = zone.local(from).seconds() - from;
            let first = offset;
            let mut changes = Vec::new();
            for (i, transition) in transitions.iter().enumerate() {
                let instant = at(i);
                let replaced = i + 1 < transitions.len() && at(i + 1) == instant;
                if instant <= from || instant >= to || replaced {
                    continue;
                }
                if i64::from(transition.to) == offset {
                    continue;
                }
                offset = i64::from(transition.to);
                if changes.len() == MOST_CHANGES {
                    more = true;
                    break;
                }
                changes.push(format!("[{},{offset}]", shown(instant, false, false)));
            }
            format!("[{first},[{}]]", changes.join(","))
        })
        .collect();
    format!("\"offsets\":[{}],\"more\":{more}", ranges.join(","))
}

/// The members of the answer for a file with zones of its own: the rows of
/// `file`, and each zone that the library reads the object through.
fn zoned_file(from: i64, to: i64, ranges: &[(i64, i64)], octets: &[u8]) -> String {
    let mut rows = Vec::new();
    let mut found_zones = Vec::new();
    for (object, calendar) in IcalCst::parse_many(octets).enumerate() {
        let calendar = match calendar {
            Ok(calendar) => calendar,
            Err(error) => {
                return refused(&error);
            }
        };
        let calendar = calendar.decode();
        let components = &calendar.components;
        let zones = tzdb::zones(components, THROUGH);
        for zone in &zones {
            let result = catch_unwind(AssertUnwindSafe(|| offsets(zone, ranges))).map_or_else(
                |panic| format!("\"status\":\"failed\",{}", panicked(&*panic)),
                |found| format!("\"status\":\"answered\",{found}"),
            );
            found_zones.push(format!(
                "{{\"object\":{object},\"tzid\":{},{result}}}",
                quoted(&zone.id)
            ));
        }
        let mut uids: Vec<String> = Vec::new();
        for found in components
            .iter()
            .filter(|c| has_occurrences(c))
            .filter_map(uid)
        {
            if !uids.contains(&found) {
                uids.push(found);
            }
        }
        let series: Vec<_> = components.iter().filter(|c| has_occurrences(c)).collect();
        let row = |uid: Option<&str>, first: usize, series: &dyn Fn() -> IcalRecurTimeline| {
            let result = catch_unwind(AssertUnwindSafe(|| {
                occurrences_without_offsets(&series(), from, to)
            }))
            .map_or_else(
                |panic| format!("\"status\":\"failed\",{}", panicked(&*panic)),
                |found| format!("\"status\":\"answered\",{found}"),
            );
            let name = if vendored() {
                format!("\"first\":{first}")
            } else {
                format!("\"uid\":{}", uid.map_or_else(|| "null".into(), quoted))
            };
            format!("{{\"object\":{object},{name},{result}}}")
        };
        for found in &uids {
            let first = series
                .iter()
                .position(|c| uid(c).as_deref() == Some(found))
                .unwrap();
            rows.push(row(Some(found), first, &|| {
                IcalRecurTimeline::of_uid(components, found, &zones)
            }));
        }
        for (first, component) in series.iter().enumerate().filter(|(_, c)| uid(c).is_none()) {
            rows.push(row(None, first, &|| {
                IcalRecurTimeline::of_component(component, &zones)
            }));
        }
    }
    format!(
        "\"status\":\"read\",\"rows\":[{}],\"zones\":[{}]",
        rows.join(","),
        found_zones.join(",")
    )
}

/// The ranges of a line of `zones`, each two Unix seconds.
fn ranges(column: &str) -> Vec<(i64, i64)> {
    column
        .split(',')
        .filter(|range| !range.is_empty())
        .map(|range| {
            let (from, to) = range.split_once(':').unwrap();
            (from.parse().unwrap(), to.parse().unwrap())
        })
        .collect()
}

fn panicked(panic: &(dyn std::any::Any + Send)) -> String {
    if vendored() {
        return "\"error\":\"panic\"".into();
    }
    let message = panic
        .downcast_ref::<&str>()
        .map(|m| (*m).to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_default();
    format!("\"error\":{}", quoted(&message))
}

fn main() {
    let version = std::env::args().nth(1).expect("the version of ical-rs");
    let mode = std::env::args().nth(2).unwrap_or_default();
    VENDORED.store(
        mode == "vendored" || mode == "zones-vendored",
        Ordering::Relaxed,
    );
    let files = mode == "files" || vendored();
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
        let result = if mode.starts_with("zones") {
            let octets = std::fs::read(calendar).expect("the calendar file");
            let ranges = ranges(columns.next().unwrap());
            catch_unwind(AssertUnwindSafe(|| zoned_file(from, to, &ranges, &octets)))
                .unwrap_or_else(|p| format!("\"status\":\"failed\",{}", panicked(&*p)))
        } else if files {
            // The third column is the path of the file.
            let octets = std::fs::read(calendar).expect("the calendar file");
            catch_unwind(AssertUnwindSafe(|| file(from, to, &octets)))
                .unwrap_or_else(|p| format!("\"status\":\"failed\",{}", panicked(&*p)))
        } else if calendar == "-" {
            "\"status\":\"inexpressible\",\"error\":\"an attached length is no part of a calendar\""
                .into()
        } else {
            let calendar = calendar.replace("\\n", "\r\n");
            catch_unwind(AssertUnwindSafe(|| answer(from, to, &calendar)))
                .unwrap_or_else(|p| format!("\"status\":\"failed\",{}", panicked(&*p)))
        };
        writeln!(out, "{{\"library\":\"ical-rs {version}\",\"zone_data\":\"{zones} bundled\",{head},{result}}}").unwrap();
    }
}
