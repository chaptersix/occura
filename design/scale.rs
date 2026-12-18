//! A single-threaded sweep of independent schedules, sharing one zone.
use occura::recurrence::{IanaZone, Instant, Next, Schedule, PRE_TRANSITION};
use std::{hint::black_box, time::Instant as Clock};

fn main() {
    let count = std::env::var("OCCURA_SCHEDULES")
        .map(|s| s.parse::<usize>().unwrap())
        .unwrap_or(1_000_000);
    assert!((1..=2_000_000).contains(&count));
    let zone = IanaZone::load("America/New_York").unwrap();
    let origin = "19900101T000000Z"
        .parse::<Instant>()
        .unwrap()
        .unix_seconds();
    let at = "20500101T090000Z".parse::<Instant>().unwrap();
    let start = Clock::now();
    let schedules: Vec<_> = (0..count)
        .map(|i| {
            let seed = Instant::from_unix(origin + i as i64).unwrap().to_string();
            let source = match i % 4 {
                0 => format!("DTSTART:{seed}\nRRULE:FREQ=DAILY"),
                1 => format!("DTSTART:{seed}\nRRULE:FREQ=WEEKLY;COUNT=5000"),
                2 => format!(
                    "DTSTART;TZID=America/New_York:{}\nRRULE:FREQ=MINUTELY",
                    seed.trim_end_matches('Z')
                ),
                _ => format!(
                    "DTSTART;TZID=America/New_York:{}\nRRULE:FREQ=DAILY",
                    seed.trim_end_matches('Z')
                ),
            };
            Schedule::parse(&source).unwrap()
        })
        .collect();
    let parse = start.elapsed();
    let start = Clock::now();
    let plans: Vec<_> = schedules
        .iter()
        .enumerate()
        .map(|(i, s)| {
            if i % 4 < 2 {
                s.compile()
            } else {
                s.compile_in(zone.as_zone(), PRE_TRANSITION)
            }
            .unwrap()
        })
        .collect();
    let compile = start.elapsed();
    if let Ok(status) = std::fs::read_to_string("/proc/self/status") {
        for line in status
            .lines()
            .filter(|s| s.starts_with("VmRSS:") || s.starts_with("VmHWM:"))
        {
            eprintln!("{line}");
        }
    }
    println!("schedules,parse_ms,compile_ms,pass,sweep_ns,checksum");
    for pass in 1..=5 {
        let start = Clock::now();
        let mut sum = 0;
        for p in &plans {
            let Next::At(hit) = p.next(black_box(at), 3000).unwrap() else {
                panic!("unexpected exhaustion")
            };
            let delta = hit.unix_seconds() - at.unix_seconds();
            assert!((1..=604800).contains(&delta));
            sum += delta;
        }
        let elapsed = start.elapsed();
        println!(
            "{count},{},{},{pass},{},{sum}",
            parse.as_millis(),
            compile.as_millis(),
            elapsed.as_nanos()
        );
    }
}
