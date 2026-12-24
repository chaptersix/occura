//! Runs host/conformance.json, the cases that every host has to pass. See
//! docs/testing.md. Nothing here knows an expected result.
use occura::recurrence::Instant;
use occura_host::{open, versions, Format, NamedPolicy, Status, Stop};
use serde::{Deserialize, Serialize};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;

#[path = "conformance/batch.rs"]
mod batch;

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
}

#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Expect {
    status: u32,
    /// Absent if the documents do not fix it.
    reason: Option<u32>,
    /// Present for status 0 alone.
    value: Option<Value>,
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
    } = &case.open;
    let handle = Format::from_name(format).and_then(|format| {
        let policy = policy.as_deref().map(NamedPolicy::from_name).transpose()?;
        open(format, text, start.as_deref(), zone.as_deref(), policy)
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
    };
    (true, value)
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
        .filter_map(|case| mismatch(case, &file.tzdb, &running))
        .collect();
    assert!(found.is_empty(), "\n{}", found.join("\n"));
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
    let mut values = Vec::new();
    match &expect.value {
        None => {}
        Some(Value::Bool(b)) => values.push(json!(!b)),
        Some(Value::Number(n)) => values.push(json!(n.as_i64().unwrap() + 1)),
        Some(page) => {
            let items = page["items"].as_array().unwrap();
            let more = &page["more"];
            for i in 0..items.len() {
                let mut changed = items.clone();
                changed[i] = json!(items[i].as_i64().unwrap() + 1);
                values.push(json!({"items": changed, "more": more}));
                changed.remove(i);
                values.push(json!({"items": changed, "more": more}));
            }
            let longer = [items.as_slice(), &[json!(0)]].concat();
            values.push(json!({"items": longer, "more": more}));
            let other = more.as_i64().map_or(json!(0), |_| Value::Null);
            values.push(json!({"items": items, "more": other}));
            if let Some(t) = more.as_i64() {
                values.push(json!({"items": items, "more": t + 1}));
            }
        }
    }
    all.extend(values.into_iter().map(|value| Expect {
        value: Some(value),
        ..expect.clone()
    }));
    all
}

/// No expected value can change without a report that names the case and
/// both releases of the zone data.
#[test]
fn every_changed_expectation_is_reported() {
    for case in load().cases {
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
    for case in load().cases {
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
            Some(value @ Value::Number(_)) => {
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

/// A source is a heading that exists, by the anchor that GitHub gives it.
#[test]
fn sources_exist() {
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/..");
    let file = load();
    let single = file.cases.into_iter().map(|c| (c.name, c.source, c.why));
    let batches = file.batches.into_iter().map(|c| (c.name, c.source, c.why));
    for (name, source, why) in single.chain(batches) {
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
