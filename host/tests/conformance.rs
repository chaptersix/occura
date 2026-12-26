//! Runs host/conformance.json, the cases that every host has to pass. See
//! docs/testing.md. Nothing here knows an expected result.
use occura::recurrence::{Instant, Reason};
use occura_host::{open, versions, Detail, Format, NamedPolicy, Spans, Status, Stop};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

#[path = "conformance/batch.rs"]
mod batch;
#[path = "conformance/calendar.rs"]
mod calendar;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    version: u32,
    /// The IANA release that the expected instants were derived for.
    tzdb: String,
    /// Single calls.
    cases: Vec<Case>,
    /// Calls over many rows.
    batches: Vec<batch::Case>,
    /// Single calls of `overlapping`, `resume_overlapping` and `end_of`, and
    /// lengths that `open` refuses.
    spans: Vec<Case>,
    /// Calendar files, with batch calls over their rows.
    calendars: Vec<calendar::Case>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    /// A document of the repository and a heading in it.
    source: String,
    /// How the expected value follows from the source.
    why: String,
    open: Open,
    /// None if `open` itself is expected to fail.
    query: Option<Query>,
    expect: Expect,
    /// The instants of `query` and `expect` in readable form.
    utc: Map<String, Value>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Open {
    format: String,
    text: String,
    start: Option<String>,
    zone: Option<String>,
    policy: Option<String>,
    length: Option<String>,
}

#[derive(Clone, Deserialize, Serialize)]
#[serde(tag = "call", rename_all = "lowercase", deny_unknown_fields)]
enum Query {
    Next {
        after: i64,
        effort: u32,
    },
    Previous {
        before: i64,
        effort: u32,
    },
    Matches {
        at: i64,
        effort: u32,
    },
    Between {
        start: i64,
        end: i64,
        max_items: u32,
        effort: u32,
    },
    Resume {
        start: i64,
        end: i64,
        last: i64,
        max_items: u32,
        effort: u32,
    },
    Overlapping {
        start: i64,
        end: i64,
        max_items: u32,
        effort: u32,
    },
    #[serde(rename = "resume_overlapping")]
    ResumeOverlapping {
        start: i64,
        end: i64,
        last_start: i64,
        last_key: i64,
        max_items: u32,
        effort: u32,
    },
    #[serde(rename = "end_of")]
    EndOf {
        start: i64,
        effort: u32,
    },
}

impl Query {
    /// Whether the call belongs to the `spans` list.
    fn is_of_spans(&self) -> bool {
        matches!(
            self,
            Self::Overlapping { .. } | Self::ResumeOverlapping { .. } | Self::EndOf { .. }
        )
    }
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Expect {
    status: u32,
    /// Absent if the documents do not fix it.
    reason: Option<u32>,
    /// Present for status 0 alone. `end_of` can give `null`.
    #[serde(default, deserialize_with = "written")]
    value: Option<Value>,
}

/// Without this, serde reads a value of `null` as an absent one.
fn written<'de, D: serde::Deserializer<'de>>(d: D) -> Result<Option<Value>, D::Error> {
    Value::deserialize(d).map(Some)
}

fn load() -> File {
    serde_json::from_str(include_str!("../conformance.json")).unwrap()
}

/// Make the calls of a case. The flag is whether `open` succeeded.
fn answer(case: &Case) -> (bool, Result<Value, Stop>) {
    let Open {
        format,
        text,
        start,
        zone,
        policy,
        length,
    } = &case.open;
    let handle = Format::from_name(format).and_then(|format| {
        let policy = policy.as_deref().map(NamedPolicy::from_name).transpose()?;
        let (start, zone) = (start.as_deref(), zone.as_deref());
        open(format, text, start, zone, policy, length.as_deref())
    });
    let handle = match handle {
        Ok(handle) => handle,
        Err(stop) => return (false, Err(stop)),
    };
    let value = match case.query {
        None => Ok(Value::Null),
        Some(Query::Next { after, effort }) => handle.next(after, effort).map(Value::from),
        Some(Query::Previous { before, effort }) => {
            handle.previous(before, effort).map(Value::from)
        }
        Some(Query::Matches { at, effort }) => handle.matches(at, effort).map(Value::from),
        Some(Query::Between {
            start,
            end,
            max_items,
            effort,
        }) => handle
            .between(start, end, max_items, effort)
            .map(|p| json!({"items": p.items, "more": p.more})),
        Some(Query::Resume {
            start,
            end,
            last,
            max_items,
            effort,
        }) => handle
            .resume(start, end, last, max_items, effort)
            .map(|p| json!({"items": p.items, "more": p.more})),
        Some(Query::Overlapping {
            start,
            end,
            max_items,
            effort,
        }) => handle.overlapping(start, end, max_items, effort).map(spans),
        Some(Query::ResumeOverlapping {
            start,
            end,
            last_start,
            last_key,
            max_items,
            effort,
        }) => handle
            .resume_overlapping(start, end, last_start, last_key, max_items, effort)
            .map(spans),
        Some(Query::EndOf { start, effort }) => handle.end_of(start, effort).map(Value::from),
    };
    (true, value)
}

/// A page of spans as the file writes it: items of key, start and end, and a
/// cursor of start and key.
fn spans(page: Spans) -> Value {
    let items: Vec<_> = page.items.iter().map(|o| [o.key, o.start, o.end]).collect();
    json!({"items": items, "more": page.more})
}

/// What differs from the expectation, with everything needed to judge it.
fn mismatch(case: &Case, written_for: &str, running: &str) -> Option<String> {
    let (opened, got) = answer(case);
    let got = Expect {
        status: Status::of(&got).code(),
        // Compared only where the file states a reason.
        reason: case
            .expect
            .reason
            .map(|_| got.as_ref().err().map_or(0, |s| s.detail.code())),
        value: got.ok(),
    };
    if opened == case.query.is_some() && got == case.expect {
        return None;
    }
    Some(format!(
        "{} ({}): expected {:?}, got {got:?}, open {}. The file is for tzdb {written_for} \
         and this build has tzdb {running}",
        case.name,
        case.source,
        case.expect,
        if opened { "succeeded" } else { "failed" },
    ))
}

#[test]
fn every_case() {
    let file = load();
    assert_eq!(file.version, 1);
    let running = versions().tzdb;
    let found: Vec<_> = file
        .cases
        .iter()
        .chain(&file.spans)
        .filter_map(|case| mismatch(case, &file.tzdb, &running))
        .collect();
    assert!(found.is_empty(), "\n{}", found.join("\n"));
}

/// Every way to change one part of a value.
fn changed(value: &Value) -> Vec<Value> {
    match value {
        Value::Null => vec![json!(0)],
        Value::Bool(b) => vec![json!(!b)],
        Value::Number(n) => vec![json!(n.as_i64().unwrap() + 1), Value::Null],
        Value::Array(items) => {
            let mut all = vec![json!([items.as_slice(), &[json!(0)]].concat())];
            for (i, item) in items.iter().enumerate() {
                for other in changed(item) {
                    let mut items = items.clone();
                    items[i] = other;
                    all.push(Value::Array(items));
                }
                let mut shorter = items.clone();
                shorter.remove(i);
                all.push(Value::Array(shorter));
            }
            all
        }
        Value::Object(members) => {
            let mut all = Vec::new();
            for (key, member) in members {
                for other in changed(member) {
                    let mut members = members.clone();
                    members.insert(key.clone(), other);
                    all.push(Value::Object(members));
                }
            }
            all
        }
        Value::String(_) => unreachable!("no call gives text"),
    }
}

/// Every way to change one value of an expectation.
fn altered(expect: &Expect) -> Vec<Expect> {
    let mut all = Vec::new();
    for status in 0..=12 {
        if status != expect.status {
            all.push(Expect {
                status,
                ..expect.clone()
            });
        }
    }
    if let Some(reason) = expect.reason {
        all.push(Expect {
            reason: Some(reason + 1),
            ..expect.clone()
        });
    }
    let values = expect.value.iter().flat_map(changed);
    all.extend(values.map(|value| Expect {
        value: Some(value),
        ..expect.clone()
    }));
    all
}

/// No expected value can change without a report that names the case and
/// both releases of the zone data.
#[test]
fn every_changed_expectation_is_reported() {
    let file = load();
    for case in file.cases.into_iter().chain(file.spans) {
        for expect in altered(&case.expect) {
            let case = Case {
                expect,
                ..case.clone()
            };
            let report = mismatch(&case, "2007a", "2026f").unwrap_or_default();
            for part in [&case.name, "2007a", "2026f"] {
                assert!(report.contains(part), "{}: {:?}", case.name, case.expect);
            }
        }
    }
}

/// The numbers of readable instants, in the same arrangement.
fn number(value: &Value) -> Value {
    match value {
        Value::String(text) => json!(text.parse::<Instant>().unwrap().unix_seconds()),
        Value::Array(items) => items.iter().map(number).collect(),
        Value::Object(members) => {
            let members = members.iter().map(|(k, v)| (k.clone(), number(v)));
            Value::Object(members.collect())
        }
        other => other.clone(),
    }
}

/// The readable instants are the numbers, all of them and nothing else.
#[test]
fn readable_instants_equal_the_numbers() {
    // Numbers outside years 1 through 9999 have no readable form.
    let domain = -62_135_596_800..=253_402_300_799;
    let file = load();
    for case in file.cases.into_iter().chain(file.spans) {
        let mut want = Map::new();
        if let Some(query) = &case.query {
            let query = serde_json::to_value(query).unwrap();
            for (key, value) in query.as_object().unwrap() {
                let instant = !matches!(key.as_str(), "call" | "max_items" | "effort");
                if instant && domain.contains(&value.as_i64().unwrap()) {
                    want.insert(key.clone(), value.clone());
                }
            }
        }
        match &case.expect.value {
            Some(Value::Object(page)) => want.extend(page.clone()),
            Some(value @ (Value::Number(_) | Value::Null)) if case.query.is_some() => {
                want.insert("value".into(), value.clone());
            }
            _ => {}
        }
        let got: Map<_, _> = case
            .utc
            .iter()
            .map(|(k, v)| (k.clone(), number(v)))
            .collect();
        assert_eq!(got, want, "{}", case.name);
    }
}

/// The parts that docs/testing.md says the file covers.
#[test]
fn coverage() {
    let cases = load().cases;
    let names: BTreeSet<_> = cases.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names.len(), cases.len(), "a name is used twice");

    for format in Format::ALL {
        let answered = cases
            .iter()
            .any(|c| c.open.format == format.name() && c.expect.value.is_some());
        assert!(answered, "no case with a value for {}", format.name());
    }
    // Only a batch leaves a row unattempted. See batch_coverage.
    let single = Status::ALL.iter().filter(|s| **s != Status::NotAttempted);
    for status in single {
        let found = cases.iter().any(|c| c.expect.status == status.code());
        assert!(found, "no case for status {status:?}");
    }
    for policy in NamedPolicy::ALL {
        for kind in ["gap", "overlap"] {
            let name = format!("{kind}-{}", policy.name());
            let case = cases.iter().find(|c| c.name == name).expect(&name);
            assert_eq!(case.open.policy.as_deref(), Some(policy.name()));
            assert!(case.open.zone.is_some());
        }
    }
    assert!(cases.iter().any(|c| c.open.zone.is_none()));

    // `previous` has an answer in every cron format, the gap and the overlap
    // that a policy rejects, no occurrence, and the refusal of RRULE formats.
    let previous = |format: &Format, status: Status| {
        cases.iter().any(|c| {
            matches!(c.query, Some(Query::Previous { .. }))
                && c.open.format == format.name()
                && c.expect.status == status.code()
        })
    };
    for format in Format::ALL {
        let rule = matches!(format, Format::RruleFragment | Format::RruleValue);
        let status = if rule {
            Status::Unsupported
        } else {
            Status::Ok
        };
        assert!(
            previous(format, status),
            "no previous for {}",
            format.name()
        );
    }
    for status in [Status::Exhausted, Status::MissingTime, Status::RepeatedTime] {
        let found = Format::ALL.iter().any(|f| previous(f, status));
        assert!(found, "no previous for status {status:?}");
    }

    // A resumed page continues a page of the file.
    let resumed = cases.iter().any(|c| {
        let Some(Query::Resume { last, .. }) = c.query else {
            return false;
        };
        cases.iter().any(|p| {
            let more = p.expect.value.as_ref().and_then(|v| v.get("more"));
            p.open.text == c.open.text && more == Some(&json!(last))
        })
    });
    assert!(resumed);
}

/// Each call of `spans` has a case for each status that it can give, and the
/// older lists have none of them, which a binding would not know.
#[test]
fn spans_coverage() {
    use Status::*;
    let file = load();
    let cases = file.cases.iter();
    let names: BTreeSet<_> = cases
        .chain(&file.spans)
        .map(|c| c.name.as_str())
        .chain(file.batches.iter().map(|c| c.name.as_str()))
        .chain(file.calendars.iter().map(|c| c.name.as_str()))
        .collect();
    let lists = [file.cases.len(), file.spans.len(), file.batches.len()];
    let all = lists.iter().sum::<usize>() + file.calendars.len();
    assert_eq!(names.len(), all, "a name is used twice");
    for case in &file.cases {
        assert!(case.open.length.is_none(), "{}", case.name);
        let new = case.query.as_ref().is_some_and(Query::is_of_spans);
        assert!(!new, "{}", case.name);
    }
    let found = |call: &str, status: Status| {
        file.spans.iter().any(|c| {
            let query = c.query.as_ref();
            let query = query.map(|q| serde_json::to_value(q).unwrap());
            query.is_some_and(|q| q["call"] == call) && c.expect.status == status.code()
        })
    };
    let faults = [OutOfRange, BudgetExceeded, MissingTime, RepeatedTime];
    for call in ["overlapping", "resume_overlapping", "end_of"] {
        for status in [Ok].into_iter().chain(faults) {
            assert!(found(call, status), "{call} {status:?}");
        }
    }
    for call in ["overlapping", "resume_overlapping"] {
        for status in [Invalid, InputLimit] {
            assert!(found(call, status), "{call} {status:?}");
        }
    }
    // What `open` says about a length.
    for reason in [
        Reason::DurationSyntax,
        Reason::NegativeDuration,
        Reason::ZeroLength,
        Reason::DateLength,
        Reason::ExistingLength,
    ] {
        let code = Detail::Engine(reason).code();
        let refused = |c: &Case| c.query.is_none() && c.expect.reason == Some(code);
        assert!(file.spans.iter().any(refused), "{reason:?}");
    }
}

/// A source is a heading that exists, by the anchor that GitHub gives it.
#[test]
fn sources_exist() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let file = load();
    let single = file.cases.into_iter().chain(file.spans);
    let single = single.map(|c| (c.name, c.source, c.why));
    let batches = file.batches.into_iter().map(|c| (c.name, c.source, c.why));
    let calendars = file.calendars.into_iter();
    let calendars = calendars.map(|c| (c.name, c.source, c.why));
    for (name, source, why) in single.chain(batches).chain(calendars) {
        assert!(!why.is_empty(), "{name}");
        let (path, anchor) = source.split_once('#').expect(&name);
        let text = std::fs::read_to_string(format!("{root}/{path}")).expect(path);
        let found = text.lines().filter(|l| l.starts_with('#')).any(|line| {
            let title = line.trim_start_matches('#').trim().to_lowercase();
            let kept = title
                .chars()
                .filter(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
            kept.map(|c| if c == ' ' { '-' } else { c })
                .eq(anchor.chars())
        });
        assert!(found, "{name}: no heading for {source}");
    }
}
