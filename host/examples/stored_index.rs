//! Keep one next time per schedule in a map and advance only what fired.
//! docs/stored-index.md explains each step.
use occura_host::{open, versions, After, Answers, Effort, Format, Handle, Rows, Status, Stop};
use std::collections::BTreeMap;

const EFFORT: u32 = 100_000;

/// The columns that `open` needs.
#[derive(Debug, Clone, Copy)]
struct Schedule {
    format: Format,
    text: &'static str,
    zone: Option<&'static str>,
}

/// One row of the store.
#[derive(Debug)]
struct Row {
    schedule: Schedule,
    /// `next` is the least occurrence strictly after this instant.
    cursor: i64,
    /// A status other than `ok` is stored too, not dropped.
    next: Result<i64, Status>,
    /// The versions that `next` was computed with.
    stamp: String,
}

type Index = BTreeMap<&'static str, Row>;

/// What the answers for a format depend on.
fn stamp(format: Format) -> String {
    let v = versions();
    format!("{} {} {}", v.engine, v.tzdb, format.profile())
}

/// Compute a row from a cursor.
fn row(schedule: Schedule, cursor: i64) -> Row {
    let Schedule { format, text, zone } = schedule;
    let handle: Result<Handle, Stop> = open(format, text, None, zone, None, None);
    let next = handle.and_then(|h| h.next(cursor, EFFORT));
    Row {
        schedule,
        cursor,
        next: next.map_err(|stop| stop.status),
        stamp: stamp(format),
    }
}

/// Run every due occurrence once, in order for each schedule. A late tick
/// catches up, because the cursor is the instant that ran and not the clock.
fn tick(index: &mut Index, now: i64) -> Vec<(&'static str, i64)> {
    let mut ran = Vec::new();
    for (&name, r) in index.iter_mut() {
        while let Ok(t) = r.next {
            if t > now {
                break;
            }
            ran.push((name, t));
            *r = row(r.schedule, t);
        }
    }
    ran
}

/// Replace a schedule. The new one starts now and never before its cursor.
fn edit(index: &mut Index, name: &'static str, schedule: Schedule, now: i64) {
    let cursor = index.get(name).map_or(now, |r| r.cursor.max(now));
    index.insert(name, row(schedule, cursor));
}

/// Compute every row whose stamp is not current, from its own cursor.
fn upgrade(index: &mut Index) {
    let stale = index.values_mut();
    let mut stale: Vec<_> = stale
        .filter(|r| r.stamp != stamp(r.schedule.format))
        .collect();
    let answers = recompute(&stale.iter().map(|r| &**r).collect::<Vec<_>>());
    for (r, next) in stale.iter_mut().zip(answers) {
        r.next = next;
        r.stamp = stamp(r.schedule.format);
    }
}

/// `next` of many rows in one batch call, each after its own cursor.
fn recompute(rows: &[&Row]) -> Vec<Result<i64, Status>> {
    let n = rows.len();
    let format: Vec<_> = rows.iter().map(|r| r.schedule.format.name()).collect();
    let text: Vec<_> = rows.iter().map(|r| r.schedule.text).collect();
    let zone: Vec<_> = rows.iter().map(|r| r.schedule.zone).collect();
    let cursor: Vec<_> = rows.iter().map(|r| r.cursor).collect();
    let none = vec![None; n];
    let (mut status, mut reason, mut unix) = (vec![0; n], vec![0; n], vec![0; n]);
    let batch = Rows::new(&format, &text, &none, &zone, &none, &none).unwrap();
    let effort = Effort {
        row: EFFORT,
        call: u64::MAX,
    };
    let mut out = Answers {
        status: &mut status,
        reason: &mut reason,
        unix: &mut unix,
    };
    let rest = batch.next(0..n, After::Each(&cursor), effort, &mut out);
    assert_eq!(rest, Ok(None), "the call has no overall limit");
    let status_of = |code| Status::ALL.iter().find(|s| s.code() == code).unwrap();
    let rows = status.iter().zip(&unix);
    rows.map(|(&code, &t)| match status_of(code) {
        Status::Ok => Ok(t),
        &status => Err(status),
    })
    .collect()
}

/// The stored values equal a full recompute.
fn check(index: &Index) {
    let rows: Vec<_> = index.values().collect();
    let stored: Vec<_> = rows.iter().map(|r| r.next).collect();
    assert_eq!(stored, recompute(&rows));
}

fn main() {
    // 2027-03-12T00:00:00Z. New York changes to daylight time on 14 March.
    const DAY: i64 = 86_400;
    const HOUR: i64 = 3_600;
    let start = 1_804_809_600;
    let new_york = Some("America/New_York");
    let nine = Schedule {
        format: Format::CronKubernetes,
        text: "0 9 * * *",
        zone: new_york,
    };
    let twice = Schedule {
        format: Format::RruleFragment,
        text: "DTSTART:20270312T060000Z\nRRULE:FREQ=DAILY;COUNT=2",
        zone: None,
    };
    let mut index = Index::new();
    edit(&mut index, "nine", nine, start);
    edit(&mut index, "twice", twice, start);
    check(&index);

    // Nothing is due yet.
    assert_eq!(tick(&mut index, start), []);

    // The process was down for two days. Every missed occurrence runs once.
    let now = start + 2 * DAY + 13 * HOUR;
    let ran = tick(&mut index, now);
    let expected = [
        ("nine", start + 14 * HOUR),
        ("nine", start + DAY + 14 * HOUR),
        ("nine", start + 2 * DAY + 13 * HOUR),
        ("twice", start + 6 * HOUR),
        ("twice", start + DAY + 6 * HOUR),
    ];
    assert_eq!(ran, expected);
    assert_eq!(index["nine"].next, Ok(start + 3 * DAY + 13 * HOUR));
    assert_eq!(index["twice"].next, Err(Status::Exhausted));
    check(&index);

    // An edit computes from the time of the edit: 10:00 today is still ahead.
    let ten = Schedule {
        text: "0 10 * * *",
        ..nine
    };
    edit(&mut index, "nine", ten, now);
    assert_eq!(index["nine"].next, Ok(start + 2 * DAY + 14 * HOUR));
    check(&index);

    // Pretend that another build wrote this row, with an answer that this
    // build does not agree with.
    let nine = index.get_mut("nine").unwrap();
    nine.stamp = "an older build".into();
    nine.next = Ok(start + 9 * DAY);
    upgrade(&mut index);
    check(&index);

    for (name, r) in &index {
        println!("{name}: {:?} after {} ({})", r.next, r.cursor, r.stamp);
    }
}
