//! `host/conformance.json` through the Arrow calls. This binding has `next`,
//! `due` as `between`, `spans` as `overlapping` and `open_calendar`. It leaves
//! out the other calls by name and prints how many.
use arrow_array::cast::AsArray;
use arrow_array::types::{TimestampSecondType, UInt32Type};
use arrow_array::{Array, Int64Array, RecordBatch, StringArray, TimestampSecondArray};
use occura_arrow::{open_calendar, Calendar, Cursors, Evaluator, Schedules};
use serde_json::{json, Map, Value};
use std::collections::BTreeMap;

fn file() -> Value {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../host/conformance.json");
    let file: Value = serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(file["version"], 1);
    let mut lists: Vec<_> = file.as_object().unwrap().keys().cloned().collect();
    lists.sort();
    let known = ["batches", "calendars", "cases", "spans", "tzdb", "version"];
    assert_eq!(lists, known, "a list that this test does not run");
    file
}

fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    let list = value[name].as_array().unwrap();
    assert!(
        !list.is_empty() || ["calls", "rows"].contains(&name),
        "{name} is empty"
    );
    list
}

/// The arguments of `open` of some rows, as columns.
struct Columns([StringArray; 6]);

impl Columns {
    fn new(rows: &[&Value]) -> Self {
        let names = ["format", "text", "start", "zone", "policy", "length"];
        Self(names.map(|name| rows.iter().map(|row| row[name].as_str()).collect()))
    }

    fn schedules(&self) -> Schedules<'_> {
        let [format, text, start, zone, policy, length] = &self.0;
        let schedules = Schedules::new(format, text).unwrap();
        let schedules = schedules.start(start).unwrap().zone(zone).unwrap();
        schedules.policy(policy).unwrap().length(length).unwrap()
    }
}

/// Status, reason and value of one row, as the file writes them.
fn row(found: &RecordBatch, i: usize) -> (u32, u32, Value) {
    let code = |name: &str| {
        let column = found.column_by_name(name).unwrap();
        column.as_primitive::<UInt32Type>().value(i)
    };
    let (status, reason) = (code("status"), code("reason"));
    if let Some(next) = found.column_by_name("next") {
        assert_eq!(next.is_null(i), status != 0);
        let next = next.as_primitive::<TimestampSecondType>();
        return (status, reason, json!(next.value(i)));
    }
    let items = found
        .column_by_name("items")
        .unwrap()
        .as_list::<i32>()
        .value(i);
    let more = found.column_by_name("more").unwrap().as_boolean().value(i);
    let seconds = |array: &dyn Array| {
        array
            .as_primitive::<TimestampSecondType>()
            .values()
            .to_vec()
    };
    let (items, last) = match items.as_struct_opt() {
        Some(spans) => {
            let [key, start, end] = [0, 1, 2].map(|c| seconds(spans.column(c)));
            let items: Vec<_> = (0..key.len()).map(|i| [key[i], start[i], end[i]]).collect();
            (json!(items), items.last().map(|&[k, s, _]| json!([s, k])))
        }
        None => {
            let items = seconds(&items);
            (json!(items), items.last().map(|&t| json!(t)))
        }
    };
    let more = if more { last.unwrap() } else { Value::Null };
    (status, reason, json!({"items": items, "more": more}))
}

fn check(found: &RecordBatch, i: usize, expect: &Value, say: &str) {
    let (status, reason, value) = row(found, i);
    assert_eq!(json!(status), expect["status"], "{say}: status");
    if !expect["reason"].is_null() {
        assert_eq!(json!(reason), expect["reason"], "{say}: reason");
    }
    if status == 0 {
        assert_eq!(value, expect["value"], "{say}: value");
    }
}

#[test]
fn every_single_call() {
    let file = file();
    let mut left_out = BTreeMap::<String, usize>::new();
    for case in list(&file, "cases").iter().chain(list(&file, "spans")) {
        let say = case["name"].as_str().unwrap();
        let columns = Columns::new(&[&case["open"]]);
        let schedules = columns.schedules();
        let query = &case["query"];
        let effort = query["effort"].as_u64().map_or(100_000, |e| e as u32);
        let mut evaluator = Evaluator::new().effort(effort);
        let at = |name: &str| query[name].as_i64().unwrap();
        let max = || query["max_items"].as_u64().unwrap() as u32;
        let found = match query["call"].as_str() {
            // `open` has to fail, and the status of the row says so.
            None => evaluator.next(&schedules, Cursors::All(0)),
            Some("next") => evaluator.next(&schedules, Cursors::All(at("after"))),
            Some("between") => evaluator.due(&schedules, at("start"), at("end"), max()),
            Some("overlapping") => evaluator.spans(&schedules, at("start"), at("end"), max()),
            Some(call @ ("previous" | "matches" | "resume" | "resume_overlapping" | "end_of")) => {
                *left_out.entry(call.to_string()).or_default() += 1;
                continue;
            }
            Some(call) => panic!("{say}: unknown call {call}"),
        };
        check(&found.unwrap(), 0, &case["expect"], say);
    }
    println!("single calls left out: {left_out:?}");
}

/// Make the batch calls that this binding has. Returns how many it leaves out.
fn run_calls(
    calls: &[Value],
    name: &str,
    mut call: impl FnMut(&mut Evaluator<'_>, &str, &Map<String, Value>) -> RecordBatch,
) -> usize {
    let mut left_out = 0;
    for (at, one) in calls.iter().enumerate() {
        let query = one["query"].as_object().unwrap();
        let say = format!("{name}, call {at}");
        let kind = query["call"].as_str().unwrap();
        match kind {
            "next" | "due" | "spans" => {}
            "earliest" | "least" => {
                left_out += 1;
                continue;
            }
            _ => panic!("{say}: unknown call {kind}"),
        }
        let number = |name: &str| query[name].as_u64().unwrap();
        let (from, to) = (number("from") as usize, number("to") as usize);
        let (effort, call_effort) = (number("row_effort") as u32, number("call_effort"));
        // This binding has no limit on the items of a call, so it cannot stop
        // where `room` does.
        let attempted = call_effort.checked_div(effort.into());
        let attempted = attempted.map_or(to - from, |n| (to - from).min(n as usize));
        let resume = (attempted < to - from).then_some(from + attempted);
        if json!(resume) != one["expect"]["resume"] {
            assert!(query.contains_key("room"), "{say}: resume");
            left_out += 1;
            continue;
        }
        let mut evaluator = Evaluator::new().effort(effort).call_effort(call_effort);
        let found = call(&mut evaluator, kind, query);
        let expect = list(&one["expect"], "rows");
        assert_eq!(found.num_rows(), expect.len(), "{say}");
        for (i, expect) in expect.iter().enumerate() {
            check(&found, i, expect, &format!("{say}, row {i}"));
        }
    }
    left_out
}

fn number(query: &Map<String, Value>, name: &str) -> u32 {
    query[name].as_u64().unwrap() as u32
}

fn after(query: &Map<String, Value>) -> Result<i64, Int64Array> {
    match &query["after"] {
        Value::Array(each) => Err(each.iter().map(|t| t.as_i64()).collect()),
        one => Ok(one.as_i64().unwrap()),
    }
}

#[test]
fn every_batch() {
    let file = file();
    let mut left_out = 0;
    for case in list(&file, "batches") {
        let rows: Vec<_> = list(case, "rows").iter().collect();
        let name = case["name"].as_str().unwrap();
        left_out += run_calls(list(case, "calls"), name, |evaluator, kind, query| {
            let index = |name: &str| query[name].as_u64().unwrap() as usize;
            let columns = Columns::new(&rows[index("from")..index("to")]);
            let schedules = columns.schedules();
            if kind == "next" {
                return match after(query) {
                    Ok(one) => evaluator.next(&schedules, Cursors::All(one)),
                    Err(each) => evaluator.next(&schedules, Cursors::Each(&each)),
                }
                .unwrap();
            }
            let at = |name: &str| query[name].as_i64().unwrap();
            let max = index("max_items") as u32;
            let (start, end) = (at("start"), at("end"));
            match kind {
                "due" => evaluator.due(&schedules, start, end, max),
                _ => evaluator.spans(&schedules, start, end, max),
            }
            .unwrap()
        });
    }
    println!("batch calls left out: {left_out}");
}

fn octets(open: &Value) -> Vec<u8> {
    if let Some(text) = open["text"].as_str() {
        return text.as_bytes().to_vec();
    }
    let digits = open["octets"].as_str().unwrap();
    let pairs = (0..digits.len()).step_by(2);
    pairs
        .map(|i| u8::from_str_radix(&digits[i..i + 2], 16).unwrap())
        .collect()
}

#[test]
fn every_calendar() {
    let file = file();
    let mut left_out = 0;
    for case in list(&file, "calendars") {
        let (open, expect) = (&case["open"], &case["expect"]);
        let name = case["name"].as_str().unwrap();
        let text = |name: &str| open[name].as_str();
        let opened = open_calendar(&octets(open), text("zone"), text("policy"), text("zones"));
        let calendar: Calendar = match opened {
            Ok(calendar) => calendar,
            Err(fault) => {
                assert_eq!(json!(fault.stop.status.code()), expect["status"], "{name}");
                assert_eq!(json!(fault.line), expect["line"], "{name}");
                if !expect["reason"].is_null() {
                    assert_eq!(json!(fault.stop.detail.code()), expect["reason"], "{name}");
                }
                continue;
            }
        };
        assert_eq!(expect["status"], 0, "{name}");
        let rows = list(expect, "rows");
        let described = calendar.rows().unwrap();
        assert_eq!(described.num_rows(), rows.len(), "{name}");
        let states = calendar
            .next(&mut Evaluator::new(), Cursors::All(0))
            .unwrap();
        for (i, want) in rows.iter().enumerate() {
            let column = |c: &str| described.column_by_name(c).unwrap();
            let text = |c: &str| {
                let array = column(c).as_string::<i32>();
                array.is_valid(i).then(|| array.value(i))
            };
            let line = |c: &str| {
                let array = column(c).as_primitive::<arrow_array::types::Int64Type>();
                array.is_valid(i).then(|| array.value(i))
            };
            assert_eq!(json!(text("kind")), want["type"], "{name}, row {i}");
            assert_eq!(json!(text("uid")), want["uid"], "{name}, row {i}");
            assert_eq!(json!(text("method")), want["method"], "{name}, row {i}");
            assert_eq!(json!(line("line")), want["line"], "{name}, row {i}");
            assert_eq!(
                json!(line("fault_line")),
                want["fault_line"],
                "{name}, row {i}"
            );
            // A row that did not open has its status in every call.
            if want["status"] != 0 {
                assert_eq!(json!(row(&states, i).0), want["status"], "{name}, row {i}");
            }
        }
        left_out += run_calls(list(case, "calls"), name, |evaluator, kind, query| {
            let index = |name: &str| query[name].as_u64().unwrap() as usize;
            let (from, to) = (index("from"), index("to"));
            let at = |name: &str| query[name].as_i64().unwrap();
            // A calendar is asked whole. A part of it is a slice of the result,
            // if the limit of the call does not stop within the part.
            let whole = (from, to) == (0, calendar.len());
            let mut unlimited = Evaluator::new().effort(number(query, "row_effort"));
            let evaluator = if whole { evaluator } else { &mut unlimited };
            let found = if kind == "next" {
                match after(query) {
                    Ok(one) => calendar.next(evaluator, Cursors::All(one)),
                    // A cursor for each row of the file, the others unused.
                    Err(each) => {
                        let mut all = vec![0; calendar.len()];
                        all[from..to].copy_from_slice(each.values());
                        let all = TimestampSecondArray::from(all);
                        calendar.next(evaluator, Cursors::Each(&all))
                    }
                }
            } else {
                let max = index("max_items") as u32;
                match kind {
                    "due" => calendar.due(evaluator, at("start"), at("end"), max),
                    _ => calendar.spans(evaluator, at("start"), at("end"), max),
                }
            };
            found.unwrap().slice(from, to - from)
        });
    }
    println!("calendar calls left out: {left_out}");
}
