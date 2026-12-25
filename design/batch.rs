//! Batch calls of the host API over many rows on one thread, kept and
//! streamed. Each run measures one mix in its own process, because peak
//! memory never falls: `OCCURA_MIX` names it, and `OCCURA_MODE` is `keep`
//! or `stream`. docs/performance.md has the results.
use occura::recurrence::{IanaZone, Instant, Schedule, PRE_TRANSITION};
use occura_host::{
    After, Answers, Due, Earliest, Effort, Format, Groups, Handle, NamedPolicy, Pairs, Rows, NO_ROW,
};
use std::{hint::black_box, time::Instant as Clock};

const EFFORT: Effort = Effort {
    row: 100_000,
    call: u64::MAX,
};
const DAY: i64 = 86_400;
const ZONES: [&str; 8] = [
    "America/New_York",
    "Europe/London",
    "Asia/Tokyo",
    "Australia/Sydney",
    "America/Sao_Paulo",
    "Asia/Kolkata",
    "America/Los_Angeles",
    "Africa/Cairo",
];

struct Row {
    format: Format,
    text: String,
    zone: Option<&'static str>,
}

fn at(text: &str) -> i64 {
    text.parse::<Instant>().unwrap().unix_seconds()
}

fn fragment(seed: i64, zone: Option<&'static str>, rule: &str) -> Row {
    let start = Instant::from_unix(seed).unwrap().to_string();
    let start = start.trim_end_matches('Z');
    Row {
        format: Format::RruleFragment,
        text: match zone {
            Some(zone) => format!("DTSTART;TZID={zone}:{start}\nRRULE:{rule}"),
            None => format!("DTSTART:{start}Z\nRRULE:{rule}"),
        },
        zone,
    }
}

fn cron(i: usize, zone: Option<&'static str>) -> Row {
    let (minute, hour) = (i % 60, i / 60 % 24);
    Row {
        format: Format::CronKubernetes,
        text: format!("{minute} {hour} * * 1-5"),
        zone,
    }
}

/// Row `i` of a mix.
fn row(mix: &str, i: usize) -> Row {
    let seed = at("19900101T000000Z") + i as i64;
    let new_york = Some(ZONES[0]);
    let plain = |i: usize, zone| match i % 4 {
        0 => fragment(seed, None, "FREQ=DAILY"),
        1 => fragment(seed, None, "FREQ=WEEKLY;COUNT=5000"),
        2 => fragment(seed, zone, "FREQ=MINUTELY"),
        _ => fragment(seed, zone, "FREQ=DAILY"),
    };
    match mix {
        // The rows of design/scale.rs.
        "distinct" | "change" => plain(i, new_york),
        // The same with 1,000 distinct rows, in a scattered order.
        "repeated" => {
            let i = i * 7919 % 1000;
            let seed = at("19900101T000000Z") + i as i64;
            match i % 4 {
                0 => fragment(seed, None, "FREQ=DAILY"),
                1 => fragment(seed, None, "FREQ=WEEKLY;COUNT=5000"),
                2 => fragment(seed, new_york, "FREQ=MINUTELY"),
                _ => fragment(seed, new_york, "FREQ=DAILY"),
            }
        }
        "zones" => plain(i, Some(ZONES[i / 4 % ZONES.len()])),
        // Ten rows for each calendar: meetings, birthdays and a job.
        "calendar" => {
            let zone = Some(ZONES[i / 10 % ZONES.len()]);
            // 2024-01-01 is a Monday.
            let monday = at("20240101T000000Z") + (i / 10 % 40) as i64 * 900;
            match i % 10 {
                0..=3 => {
                    let days = ["MO", "MO,WE", "MO,TU,WE,TH,FR", "MO,FR"][i % 10];
                    fragment(monday, zone, &format!("FREQ=WEEKLY;BYDAY={days}"))
                }
                4 | 5 => fragment(monday, zone, "FREQ=WEEKLY;INTERVAL=2;COUNT=52"),
                6 => fragment(monday, zone, "FREQ=MONTHLY;BYDAY=1MO"),
                7 => fragment(seed, zone, "FREQ=YEARLY"),
                8 => fragment(monday, zone, "FREQ=DAILY;UNTIL=20271231T000000Z"),
                _ => cron(i / 10, zone),
            }
        }
        // Shapes that keep the general scan near a change of offset.
        "costly" => {
            let monday = at("20240101T000000Z") + (i % DAY as usize) as i64;
            match i % 4 {
                0 => fragment(monday, new_york, "FREQ=MONTHLY"),
                1 => fragment(monday, new_york, "FREQ=YEARLY"),
                2 => fragment(monday, new_york, "FREQ=DAILY;UNTIL=20271231T000000Z"),
                _ => fragment(monday, new_york, "FREQ=HOURLY;BYDAY=MO,TU,WE,TH,FR"),
            }
        }
        // Minutely rules with a selector, the costliest of these shapes.
        "minutely" => fragment(
            at("20240101T000000Z") + (i % DAY as usize) as i64,
            new_york,
            "FREQ=MINUTELY;BYDAY=MO,TU,WE,TH,FR",
        ),
        _ => panic!("unknown mix {mix}"),
    }
}

/// Resident and peak memory in KiB.
fn memory() -> (u64, u64) {
    let status = std::fs::read_to_string("/proc/self/status").unwrap_or_default();
    let field = |name: &str| {
        let line = status.lines().find_map(|l| l.strip_prefix(name));
        line.and_then(|l| l.split_whitespace().next()?.parse().ok())
            .unwrap_or(0)
    };
    (field("VmRSS:"), field("VmHWM:"))
}

fn main() {
    let set = |name: &str, default: &str| std::env::var(name).unwrap_or(default.into());
    let count: usize = set("OCCURA_SCHEDULES", "1000000").parse().unwrap();
    assert!((1..=2_000_000).contains(&count));
    let (mix, mode) = (set("OCCURA_MIX", "distinct"), set("OCCURA_MODE", "keep"));
    // An hour before the spring change of New York in 2027.
    let after = match mix.as_str() {
        "change" | "costly" | "minutely" => at("20270314T060000Z"),
        _ => at("20270115T090000Z"),
    };

    let rows: Vec<Row> = (0..count).map(|i| row(&mix, i)).collect();
    let format: Vec<&str> = rows.iter().map(|r| r.format.name()).collect();
    let text: Vec<&str> = rows.iter().map(|r| r.text.as_str()).collect();
    let zone: Vec<Option<&str>> = rows.iter().map(|r| r.zone).collect();
    let none = vec![None; count];
    let input = Rows::new(&format, &text, &none, &zone, &none, &none).unwrap();
    let group: Vec<u32> = (0..count).map(|i| (i / 10) as u32).collect();

    // Touch every output first, so that memory growth is the crate's own.
    let (mut status, mut reason) = (vec![1u32; count], vec![1u32; count]);
    let (mut unix, mut more) = (vec![1i64; count], vec![true; count]);
    let (mut pair_row, mut pair_unix) = (vec![1u64; 2 * count], vec![1i64; 2 * count]);
    let (mut best_row, mut best_unix) = (vec![1u64; count], vec![1i64; count]);
    let (before, _) = memory();
    let report = |rows: usize, name: &str, pass: usize, time: std::time::Duration, sum: i64| {
        let ms = time.as_secs_f64() * 1e3;
        println!("{rows},{mix},{mode},{name},{pass},{ms:.1},{sum}");
    };
    println!("rows,mix,mode,call,pass,ms,checksum");

    let start = Clock::now();
    let batch = (mode == "keep").then(|| input.open());
    if batch.is_some() {
        report(count, "open", 1, start.elapsed(), 0);
    }
    let passes = if batch.is_some() { 5 } else { 2 };
    macro_rules! run {
        ($source:ident => $call:expr) => {
            match &batch {
                Some($source) => $call,
                None => {
                    let $source = &input;
                    $call
                }
            }
        };
    }
    let check = |status: &[u32]| assert!(status.iter().all(|&s| s <= 2), "a row failed");

    for pass in 1..=passes {
        let mut out = Answers {
            status: &mut status,
            reason: &mut reason,
            unix: &mut unix,
        };
        let cursor = After::All(black_box(after));
        let start = Clock::now();
        let end = run!(s => s.next(0..count, cursor, EFFORT, &mut out));
        report(count, "next", pass, start.elapsed(), out.unix.iter().sum());
        assert_eq!(end, Ok(None));
        // The other calls are longer and mostly repeat the same queries.
        if pass > 1 {
            continue;
        }

        let mut best = Earliest {
            row: &mut best_row[..100],
            unix: &mut best_unix[..100],
            len: 0,
        };
        let start = Clock::now();
        let end = run!(s => s.earliest(0..count, cursor, EFFORT, &mut out, &mut best));
        report(
            count,
            "earliest 100",
            pass,
            start.elapsed(),
            best.unix.iter().sum(),
        );
        assert_eq!(end, Ok(None));

        best_row.fill(NO_ROW);
        let mut best = Groups {
            row: &mut best_row,
            unix: &mut best_unix,
        };
        let start = Clock::now();
        let end = run!(s => s.least(0..count, &group, cursor, EFFORT, &mut out, &mut best));
        let found = best.row.iter().zip(best.unix.iter());
        let sum = found.filter(|(&r, _)| r != NO_ROW).map(|(_, t)| t).sum();
        report(count, "least of 10", pass, start.elapsed(), sum);
        assert_eq!(end, Ok(None));
        check(&status);

        let mut out = Due {
            status: &mut status,
            reason: &mut reason,
            more: &mut more,
        };
        let mut pairs = Pairs {
            row: &mut pair_row,
            unix: &mut pair_unix,
        };
        let window = after..after + DAY;
        let start = Clock::now();
        let end = run!(s => s.due(0..count, window, 2, EFFORT, &mut out, &mut pairs));
        let time = start.elapsed();
        let (used, end) = end.unwrap();
        report(
            count,
            "due in a day",
            pass,
            time,
            pairs.unix[..used].iter().sum(),
        );
        assert_eq!(end, None);
        check(&status);
    }
    let (now, peak) = memory();
    eprintln!("{mix},{mode}: {before} KiB before the calls, now {now}, peak {peak}");

    if mode == "keep" {
        // A query that opens its schedule each time, as one handle per call.
        let some = count.min(100_000);
        let start = Clock::now();
        let sum = (0..some)
            .map(|i| {
                let policy: Option<NamedPolicy> = None;
                let handle =
                    occura_host::open(rows[i].format, &rows[i].text, None, zone[i], policy, None);
                handle.unwrap().next(after, EFFORT.row).unwrap_or(0)
            })
            .sum();
        report(some, "open and next singly", 1, start.elapsed(), sum);
        // The same handles without a batch around them.
        let handles: Vec<Handle> = (0..some)
            .map(|i| {
                occura_host::open(rows[i].format, &rows[i].text, None, zone[i], None, None).unwrap()
            })
            .collect();
        let start = Clock::now();
        let sum = handles
            .iter()
            .map(|h| h.next(after, EFFORT.row).unwrap_or(0))
            .sum();
        report(some, "next singly", 1, start.elapsed(), sum);
        drop(handles);
        // Compiling alone, for the rows that are fragments.
        let mut zones = std::collections::BTreeMap::new();
        for name in zone[..some].iter().flatten() {
            let load = || IanaZone::load(name).unwrap();
            zones.entry(*name).or_insert_with(load);
        }
        let fragments = (0..some).filter(|&i| rows[i].format == Format::RruleFragment);
        let parsed: Vec<_> = fragments
            .map(|i| {
                (
                    Schedule::parse(text[i]).unwrap(),
                    zone[i].map(|z| &zones[z]),
                )
            })
            .collect();
        let start = Clock::now();
        for (schedule, zone) in &parsed {
            let plan = match zone {
                Some(zone) => schedule.compile_in(zone.as_zone(), PRE_TRANSITION),
                None => schedule.compile(),
            };
            black_box(plan.unwrap());
        }
        report(
            parsed.len(),
            "compile and drop singly",
            1,
            start.elapsed(),
            0,
        );
    }
}
