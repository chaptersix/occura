//! The rows of the measurement, and Occura's own time on them.
//!
//! `rows write MIX COUNT FILE` writes them as CSV. `rows time MIX COUNT` asks
//! the batch API for them without DuckDB, on one thread and on all: in one
//! call per thread, in calls of 2,048 rows, the size of a DuckDB vector, and in
//! those calls with the zones that each thread keeps, as the extension does.
//! The mixes `distinct` and `calendar` are those of design/batch.rs.
use occura_host::{After, Answers, Due, Effort, Pairs, Rows, ZoneCache};
use std::{
    cell::RefCell,
    env,
    fmt::Write as _,
    fs,
    hint::black_box,
    sync::atomic::{AtomicI64, AtomicUsize, Ordering},
    thread,
    time::Instant,
};

const DAY: i64 = 86_400;
/// 1990-01-01, 2024-01-01 (a Monday) and 2027-01-15 09:00, all UTC.
const SEED: i64 = 631_152_000;
const MONDAY: i64 = 1_704_067_200;
const AFTER: i64 = 1_800_003_600;
const VECTOR: usize = 2_048;
const EFFORT: Effort = Effort {
    row: 100_000,
    call: u64::MAX,
};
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

type Row = (&'static str, String, Option<&'static str>);

/// `YYYYMMDDTHHMMSS` for a second after 1970.
fn local(unix: i64) -> String {
    let (mut days, second) = (unix / DAY, unix % DAY);
    let leap = |y: i64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let mut year = 1970;
    while days >= 365 + i64::from(leap(year)) {
        days -= 365 + i64::from(leap(year));
        year += 1;
    }
    let february = 28 + i64::from(leap(year));
    let mut month = 1;
    for length in [31, february, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31] {
        if days < length {
            break;
        }
        days -= length;
        month += 1;
    }
    let (h, m, s) = (second / 3600, second / 60 % 60, second % 60);
    format!("{year:04}{month:02}{:02}T{h:02}{m:02}{s:02}", days + 1)
}

fn fragment(start: i64, zone: Option<&'static str>, rule: &str) -> Row {
    let start = local(start);
    let text = match zone {
        Some(zone) => format!("DTSTART;TZID={zone}:{start}\nRRULE:{rule}"),
        None => format!("DTSTART:{start}Z\nRRULE:{rule}"),
    };
    ("rrule-fragment", text, zone)
}

fn row(mix: &str, i: usize) -> Row {
    let seed = SEED + i as i64;
    let new_york = Some(ZONES[0]);
    let zone = Some(ZONES[i / 10 % ZONES.len()]);
    let monday = MONDAY + (i / 10 % 40) as i64 * 900;
    match (mix, i % 4, i % 10) {
        ("distinct", 0, _) => fragment(seed, None, "FREQ=DAILY"),
        ("distinct", 1, _) => fragment(seed, None, "FREQ=WEEKLY;COUNT=5000"),
        ("distinct", 2, _) => fragment(seed, new_york, "FREQ=MINUTELY"),
        ("distinct", ..) => fragment(seed, new_york, "FREQ=DAILY"),
        ("calendar", _, k @ 0..=3) => {
            let days = ["MO", "MO,WE", "MO,TU,WE,TH,FR", "MO,FR"][k];
            fragment(monday, zone, &format!("FREQ=WEEKLY;BYDAY={days}"))
        }
        ("calendar", _, 4 | 5) => fragment(monday, zone, "FREQ=WEEKLY;INTERVAL=2;COUNT=52"),
        ("calendar", _, 6) => fragment(monday, zone, "FREQ=MONTHLY;BYDAY=1MO"),
        ("calendar", _, 7) => fragment(seed, zone, "FREQ=YEARLY"),
        ("calendar", _, 8) => fragment(monday, zone, "FREQ=DAILY;UNTIL=20271231T000000Z"),
        ("calendar", ..) => {
            let job = i / 10;
            let text = format!("{} {} * * 1-5", job % 60, job / 60 % 24);
            ("cron-kubernetes", text, zone)
        }
        _ => panic!("unknown mix {mix}"),
    }
}

/// Give every worker ranges of `size` rows until none is left, and return the
/// seconds and the sum of what `work` returned.
fn share(
    threads: usize,
    count: usize,
    size: usize,
    work: impl Fn(usize, usize) -> i64 + Sync,
) -> (f64, i64) {
    let (at, sum) = (AtomicUsize::new(0), AtomicI64::new(0));
    let clock = Instant::now();
    thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                loop {
                    let from = at.fetch_add(size, Ordering::Relaxed);
                    if from >= count {
                        break;
                    }
                    sum.fetch_add(work(from, count.min(from + size)), Ordering::Relaxed);
                }
            });
        }
    });
    (clock.elapsed().as_secs_f64(), sum.into_inner())
}

fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let (command, mix) = (args[0].as_str(), args[1].as_str());
    let count: usize = args[2].parse().expect("a number of rows");
    let rows: Vec<Row> = (0..count).map(|i| row(mix, i)).collect();
    if command == "write" {
        let mut out = String::from("id,format,schedule,zone\n");
        for (i, (format, text, zone)) in rows.iter().enumerate() {
            let zone = zone.unwrap_or("");
            writeln!(out, "{i},{format},\"{text}\",{zone}").expect("a string");
        }
        return fs::write(&args[3], out).expect("the file is writable");
    }

    let format: Vec<&str> = rows.iter().map(|r| r.0).collect();
    let text: Vec<&str> = rows.iter().map(|r| r.1.as_str()).collect();
    let zone: Vec<Option<&str>> = rows.iter().map(|r| r.2).collect();
    let none = vec![None; count];
    let input = Rows::new(&format, &text, &none, &zone, &none, &none).expect("one length");
    thread_local!(static ZONES_KEPT: RefCell<ZoneCache> = RefCell::default());
    let next = |from: usize, to: usize, keep: bool| {
        let n = to - from;
        let (mut status, mut reason, mut unix) = (vec![0; n], vec![0; n], vec![0; n]);
        let mut out = Answers {
            status: &mut status,
            reason: &mut reason,
            unix: &mut unix,
        };
        let after = After::All(black_box(AFTER));
        let rest = ZONES_KEPT.with_borrow_mut(|zones| match keep {
            true => input
                .with_cache(zones)
                .next(from..to, after, EFFORT, &mut out),
            false => input.next(from..to, after, EFFORT, &mut out),
        });
        assert_eq!(rest, Ok(None));
        unix.iter().sum()
    };
    let due = |from: usize, to: usize, keep: bool| {
        let n = to - from;
        let (mut status, mut reason, mut more) = (vec![0; n], vec![0; n], vec![false; n]);
        let mut out = Due {
            status: &mut status,
            reason: &mut reason,
            more: &mut more,
        };
        let (mut row, mut unix) = (vec![0; 2 * n], vec![0; 2 * n]);
        let mut pairs = Pairs {
            row: &mut row,
            unix: &mut unix,
        };
        let window = black_box(AFTER)..AFTER + DAY;
        let found = ZONES_KEPT.with_borrow_mut(|zones| match keep {
            true => input
                .with_cache(zones)
                .due(from..to, window, 2, EFFORT, &mut out, &mut pairs),
            false => input.due(from..to, window, 2, EFFORT, &mut out, &mut pairs),
        });
        let (used, rest) = found.expect("the slices fit");
        assert_eq!(rest, None);
        unix[..used].iter().sum()
    };
    let all = thread::available_parallelism().map_or(1, usize::from);
    let calls: &[&str] = if args.len() > 3 {
        &["next", "due"]
    } else {
        &["next"]
    };
    for &call in calls {
        for threads in [1, all] {
            let whole = (count.div_ceil(threads), false, "whole");
            let vectors = [(VECTOR, false, "2048"), (VECTOR, true, "2048-kept")];
            for (size, keep, name) in [whole].into_iter().chain(vectors) {
                for pass in 1..=3 {
                    let (seconds, sum) = match call {
                        "next" => share(threads, count, size, |a, b| next(a, b, keep)),
                        _ => share(threads, count, size, |a, b| due(a, b, keep)),
                    };
                    println!("native,{mix},{call},{threads},{name},{pass},{seconds:.3},{sum}");
                }
            }
        }
    }
}
