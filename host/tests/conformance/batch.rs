//! The `batches` of host/conformance.json, streamed and kept. The calls of
//! `calendars` are made here too.
use super::{load, number, Expect, Open};
use occura_host::{
    versions, After, Answers, Batch, Due, Earliest, Effort, Entries, Groups, Pairs, Rows, Status,
    NO_ROW,
};
use serde::{Deserialize, Deserializer};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub name: String,
    pub source: String,
    pub why: String,
    rows: Vec<Open>,
    /// Made in order. `best` passes from each to the next.
    calls: Vec<Call>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Call {
    pub query: Query,
    pub expect: Outcome,
    /// The instants of `query` and `expect` in readable form.
    utc: Map<String, Value>,
}

#[derive(Clone, Deserialize)]
#[serde(untagged)]
pub enum Cursor {
    All(i64),
    Each(Vec<i64>),
}

#[derive(Clone, Deserialize)]
#[serde(tag = "call", rename_all = "lowercase", deny_unknown_fields)]
pub enum Query {
    Next {
        from: usize,
        to: usize,
        after: Cursor,
        row_effort: u32,
        call_effort: u64,
    },
    Due {
        from: usize,
        to: usize,
        start: i64,
        end: i64,
        max_items: u32,
        room: usize,
        row_effort: u32,
        call_effort: u64,
    },
    /// Of `calendars` alone.
    Spans {
        from: usize,
        to: usize,
        start: i64,
        end: i64,
        max_items: u32,
        room: usize,
        row_effort: u32,
        call_effort: u64,
    },
    Earliest {
        from: usize,
        to: usize,
        after: Cursor,
        most: usize,
        row_effort: u32,
        call_effort: u64,
    },
    Least {
        from: usize,
        to: usize,
        after: Cursor,
        group: Vec<u32>,
        groups: usize,
        row_effort: u32,
        call_effort: u64,
    },
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outcome {
    /// As the single call would report each row of the range.
    pub rows: Vec<Expect>,
    #[serde(deserialize_with = "present")]
    resume: Option<usize>,
    /// Row and instant, for `earliest` and `least` alone.
    best: Option<Vec<Option<(u64, i64)>>>,
}

/// Without this, serde reads a missing member as `null`.
fn present<'de, D: Deserializer<'de>>(d: D) -> Result<Option<usize>, D::Error> {
    Option::deserialize(d)
}

#[test]
fn resume_must_be_written() {
    let read = |text| serde_json::from_str::<Outcome>(text);
    assert!(read(r#"{"rows": [], "resume": null}"#).is_ok());
    assert!(read(r#"{"rows": []}"#).is_err());
}

/// The reductions between the calls of a case.
#[derive(Default)]
pub struct Best {
    row: Vec<u64>,
    unix: Vec<i64>,
    len: usize,
}

/// Where the schedules of a call come from.
pub enum Source<'a> {
    Streamed(&'a Rows<'a>),
    Kept(&'a Batch),
}

macro_rules! run {
    ($source:expr, $s:ident => $call:expr) => {
        match $source {
            Source::Streamed($s) => $call,
            Source::Kept($s) => $call,
        }
    };
}

fn cursor(after: &Cursor) -> After<'_> {
    match after {
        Cursor::All(t) => After::All(*t),
        Cursor::Each(ts) => After::Each(ts),
    }
}

pub fn answer(source: &Source<'_>, query: &Query, best: &mut Best) -> Outcome {
    let (from, to, effort) = match *query {
        Query::Next {
            from,
            to,
            row_effort,
            call_effort,
            ..
        }
        | Query::Due {
            from,
            to,
            row_effort,
            call_effort,
            ..
        }
        | Query::Spans {
            from,
            to,
            row_effort,
            call_effort,
            ..
        }
        | Query::Earliest {
            from,
            to,
            row_effort,
            call_effort,
            ..
        }
        | Query::Least {
            from,
            to,
            row_effort,
            call_effort,
            ..
        } => {
            let (row, call) = (row_effort, call_effort);
            (from, to, Effort { row, call })
        }
    };
    let n = to - from;
    let (mut status, mut reason, mut unix) = (vec![99; n], vec![99; n], vec![99; n]);
    let mut values = vec![Value::Null; n];
    let mut reduced = None;
    let resume;
    if let Query::Due {
        start,
        end,
        max_items,
        room,
        ..
    } = *query
    {
        let mut more = vec![true; n];
        let (mut pair_row, mut pair_unix) = (vec![0; room], vec![0; room]);
        let mut out = Due {
            status: &mut status,
            reason: &mut reason,
            more: &mut more,
        };
        let mut pairs = Pairs {
            row: &mut pair_row,
            unix: &mut pair_unix,
        };
        let done = run!(source, s => {
            s.due(from..to, start..end, max_items, effort, &mut out, &mut pairs)
        });
        let used;
        (used, resume) = done.unwrap();
        assert!(pair_row[..used].is_sorted());
        let mut placed = 0;
        for (i, value) in values.iter_mut().enumerate() {
            let pairs = pair_row[..used].iter().zip(&pair_unix);
            let items: Vec<i64> = pairs
                .filter(|(&r, _)| r == (from + i) as u64)
                .map(|(_, &t)| t)
                .collect();
            placed += items.len();
            assert!(status[i] == 0 || (items.is_empty() && !more[i]));
            let last = items.last().filter(|_| more[i]);
            *value = json!({"items": items, "more": last});
        }
        assert_eq!(placed, used, "a pair has a row outside the range");
    } else if let Query::Spans {
        start,
        end,
        max_items,
        room,
        ..
    } = *query
    {
        let mut more = vec![true; n];
        let mut row = vec![0; room];
        let [mut key, mut starts, mut ends] = [(); 3].map(|()| vec![0; room]);
        let mut out = Due {
            status: &mut status,
            reason: &mut reason,
            more: &mut more,
        };
        let mut entries = Entries {
            row: &mut row,
            key: &mut key,
            start: &mut starts,
            end: &mut ends,
        };
        let done = run!(source, s => {
            s.spans(from..to, start..end, max_items, effort, &mut out, &mut entries)
        });
        let used;
        (used, resume) = done.unwrap();
        assert!(row[..used].is_sorted());
        let mut placed = 0;
        for (i, value) in values.iter_mut().enumerate() {
            let of_row = (0..used).filter(|&at| row[at] == (from + i) as u64);
            let items: Vec<_> = of_row.map(|at| [key[at], starts[at], ends[at]]).collect();
            placed += items.len();
            assert!(status[i] == 0 || (items.is_empty() && !more[i]));
            let last = items.last().filter(|_| more[i]);
            *value = json!({"items": items, "more": last.map(|[key, start, _]| [start, key])});
        }
        assert_eq!(placed, used, "an entry has a row outside the range");
    } else {
        let mut out = Answers {
            status: &mut status,
            reason: &mut reason,
            unix: &mut unix,
        };
        let done = match query {
            Query::Next { after, .. } => {
                run!(source, s => s.next(from..to, cursor(after), effort, &mut out))
            }
            Query::Earliest { after, most, .. } => {
                best.row.resize(*most, 0);
                best.unix.resize(*most, 0);
                let mut kept = Earliest {
                    row: &mut best.row,
                    unix: &mut best.unix,
                    len: best.len,
                };
                let done = run!(source, s => {
                    s.earliest(from..to, cursor(after), effort, &mut out, &mut kept)
                });
                best.len = kept.len;
                let entries = best.row.iter().zip(&best.unix).take(best.len);
                reduced = Some(entries.map(|(&r, &t)| Some((r, t))).collect());
                done
            }
            Query::Least {
                after,
                group,
                groups,
                ..
            } => {
                best.row.resize(*groups, NO_ROW);
                best.unix.resize(*groups, 0);
                let mut kept = Groups {
                    row: &mut best.row,
                    unix: &mut best.unix,
                };
                let done = run!(source, s => {
                    s.least(from..to, group, cursor(after), effort, &mut out, &mut kept)
                });
                let entries = best.row.iter().zip(&best.unix);
                reduced = Some(
                    entries
                        .map(|(&r, &t)| (r != NO_ROW).then_some((r, t)))
                        .collect(),
                );
                done
            }
            Query::Due { .. } | Query::Spans { .. } => unreachable!(),
        };
        resume = done.unwrap();
        for i in 0..n {
            assert!(status[i] == 0 || unix[i] == 0);
            values[i] = json!(unix[i]);
        }
    }
    let rows = status.into_iter().zip(reason).zip(values);
    let rows = rows.map(|((status, reason), value)| Expect {
        status,
        reason: Some(reason),
        value: (status == 0).then_some(value),
    });
    Outcome {
        rows: rows.collect(),
        resume,
        best: reduced,
    }
}

/// What differs from the expectations, with everything needed to judge it.
fn mismatch(case: &Case, written_for: &str, running: &str) -> Option<String> {
    fn column(rows: &[Open], f: impl Fn(&Open) -> Option<&str>) -> Vec<Option<&str>> {
        rows.iter().map(f).collect()
    }
    let format: Vec<_> = case.rows.iter().map(|r| r.format.as_str()).collect();
    let text: Vec<_> = case.rows.iter().map(|r| r.text.as_str()).collect();
    let start = column(&case.rows, |r| r.start.as_deref());
    let zone = column(&case.rows, |r| r.zone.as_deref());
    let policy = column(&case.rows, |r| r.policy.as_deref());
    let length = column(&case.rows, |r| r.length.as_deref());
    let rows = Rows::new(&format, &text, &start, &zone, &policy, &length).unwrap();
    let batch = rows.open();
    let sources = [Source::Streamed(&rows), Source::Kept(&batch)];
    let found = sources.iter().zip(["streamed", "kept"]);
    let found = found.filter_map(|(source, how)| Some((differs(source, &case.calls)?, how)));
    let (found, how) = found.into_iter().next()?;
    Some(format!(
        "{} ({}), {how}, {found}. The file is for tzdb {written_for} and this build has tzdb \
         {running}",
        case.name, case.source,
    ))
}

/// The first of the calls whose outcome is not the expected one.
pub fn differs(source: &Source<'_>, calls: &[Call]) -> Option<String> {
    let mut best = Best::default();
    calls.iter().enumerate().find_map(|(i, call)| {
        let mut got = answer(source, &call.query, &mut best);
        // A reason is compared only where the file states one.
        for (got, want) in got.rows.iter_mut().zip(&call.expect.rows) {
            got.reason = got.reason.filter(|_| want.reason.is_some());
        }
        let expect = &call.expect;
        (got != *expect).then(|| format!("call {i}: expected {expect:?}, got {got:?}"))
    })
}

#[test]
fn every_batch() {
    let file = load();
    let running = versions().tzdb;
    let cases = file.batches.iter();
    let found: Vec<_> = cases
        .filter_map(|case| mismatch(case, &file.tzdb, &running))
        .collect();
    assert!(found.is_empty(), "\n{}", found.join("\n"));
}

/// Every way to change one value of an expectation.
pub fn altered(expect: &Outcome) -> Vec<Outcome> {
    let mut all = Vec::new();
    let mut change = |f: &dyn Fn(&mut Outcome)| {
        let mut changed = expect.clone();
        f(&mut changed);
        all.push(changed);
    };
    for (i, row) in expect.rows.iter().enumerate() {
        for other in super::altered(row) {
            change(&|e| e.rows[i] = other.clone());
        }
    }
    change(&|e| drop(e.rows.pop()));
    change(&|e| e.resume = e.resume.map_or(Some(0), |row| Some(row + 1)));
    if expect.resume.is_some() {
        change(&|e| e.resume = None);
    }
    for (i, entry) in expect.best.iter().flatten().enumerate() {
        let set = |to| move |e: &mut Outcome| e.best.as_mut().unwrap()[i] = to;
        match *entry {
            None => change(&set(Some((0, 0)))),
            Some((row, unix)) => {
                change(&set(None));
                change(&set(Some((row + 1, unix))));
                change(&set(Some((row, unix + 1))));
            }
        }
    }
    change(&|e| match &mut e.best {
        Some(best) => drop(best.pop()),
        None => e.best = Some(vec![]),
    });
    all
}

/// As for the single calls.
#[test]
fn every_changed_batch_expectation_is_reported() {
    for case in load().batches {
        for (i, call) in case.calls.iter().enumerate() {
            for expect in altered(&call.expect) {
                let mut case = case.clone();
                case.calls[i].expect = expect;
                let report = mismatch(&case, "2007a", "2026f").unwrap_or_default();
                for part in [&case.name, "2007a", "2026f"] {
                    let expect = &case.calls[i].expect;
                    assert!(report.contains(part), "{}: {expect:?}", case.name);
                }
            }
        }
    }
}

#[test]
fn readable_batch_instants_equal_the_numbers() {
    for case in load().batches {
        readable_calls(&case.name, &case.calls);
    }
}

/// That `utc` of each call has the instants of its query and outcome.
pub fn readable_calls(name: &str, calls: &[Call]) {
    // A number without a readable form is null.
    let readable = |t: i64| Instant::from_unix(t).is_ok().then_some(t);
    use occura::recurrence::Instant;
    for (i, call) in calls.iter().enumerate() {
        let mut want = Map::new();
        match &call.query {
            Query::Due { start, end, .. } | Query::Spans { start, end, .. } => {
                want.insert("start".into(), json!(start));
                want.insert("end".into(), json!(end));
            }
            Query::Next { after, .. }
            | Query::Earliest { after, .. }
            | Query::Least { after, .. } => {
                let after = match after {
                    Cursor::All(t) => json!(readable(*t)),
                    Cursor::Each(ts) => ts.iter().map(|&t| json!(readable(t))).collect(),
                };
                want.insert("after".into(), after);
            }
        }
        let rows = call.expect.rows.iter().map(|r| json!(r.value));
        want.insert("rows".into(), rows.collect());
        if let Some(best) = &call.expect.best {
            let best = best.iter().map(|b| json!(b.map(|(_, t)| t)));
            want.insert("best".into(), best.collect());
        }
        let got: Map<_, _> = call
            .utc
            .iter()
            .map(|(k, v)| (k.clone(), number(v)))
            .collect();
        assert_eq!(got, want, "{name} call {i}");
    }
}

/// The parts that docs/testing.md says the batches cover.
#[test]
fn batch_coverage() {
    let file = load();
    let single = file.cases.iter().map(|c| c.name.as_str());
    let names: BTreeSet<_> = single
        .chain(file.batches.iter().map(|c| c.name.as_str()))
        .collect();
    assert_eq!(names.len(), file.cases.len() + file.batches.len());
    // A binding need not know `spans` here.
    let mut calls = file.batches.iter().flat_map(|case| &case.calls);
    assert!(!calls.any(|call| matches!(call.query, Query::Spans { .. })));

    for call in 0..4 {
        let kind = |q: &Query| match q {
            Query::Next { .. } => 0,
            Query::Due { .. } => 1,
            Query::Earliest { .. } => 2,
            Query::Least { .. } => 3,
            Query::Spans { .. } => 4,
        };
        // A call that stops, and one of the same kind that continues it.
        let continued = file.batches.iter().any(|case| {
            case.calls.windows(2).any(|pair| {
                let from = match pair[1].query {
                    Query::Next { from, .. }
                    | Query::Due { from, .. }
                    | Query::Spans { from, .. }
                    | Query::Earliest { from, .. }
                    | Query::Least { from, .. } => from,
                };
                let same = pair.iter().all(|c| kind(&c.query) == call);
                let left = pair[0].expect.rows.last().map(|r| r.status);
                same && pair[0].expect.resume == Some(from)
                    && left == Some(Status::NotAttempted.code())
            })
        });
        assert!(continued, "no continued call of kind {call}");
    }
    let mixed = |call: &Call| {
        let bad = |s| s != 0 && s != Status::NotAttempted.code();
        let rows = &call.expect.rows;
        rows.iter().any(|r| r.status == 0) && rows.iter().any(|r| bad(r.status))
    };
    assert!(file.batches.iter().any(|c| c.calls.iter().any(mixed)));
}
