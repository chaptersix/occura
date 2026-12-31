//! The Arrow calls against `occura-host`, row by row, and what only this crate
//! can get wrong.
use arrow_array::cast::AsArray;
use arrow_array::types::{TimestampSecondType, UInt32Type};
use arrow_array::{
    Array, LargeStringArray, RecordBatch, StringArray, StringViewArray, TimestampMillisecondArray,
};
use occura_arrow::{status_messages, Cursors, Error, Evaluator, Schedules};
use occura_host::{open, Format, Status, Stop};
use std::sync::atomic::AtomicBool;

const TEXT: [&str; 6] = [
    "30 1 * * *",
    "*/7 * * * *",
    "0 0 29 2 *",
    "0 25 * * *",
    "0 0 30 2 *",
    "30 2 * * *",
];
const ZONE: [Option<&str>; 4] = [
    None,
    Some("America/New_York"),
    Some("Europe/London"),
    Some("Nowhere"),
];
// An hour before the spring change of New York in 2027.
const AFTER: i64 = 1_805_004_000;

/// Enough rows, and enough items of each, that `due` asks the host twice.
fn rows(n: usize) -> (Vec<&'static str>, Vec<Option<&'static str>>) {
    let text = (0..n).map(|i| TEXT[i % TEXT.len()]).collect();
    let zone = (0..n)
        .map(|i| ZONE[(i / TEXT.len()) % ZONE.len()])
        .collect();
    (text, zone)
}

fn codes(found: &RecordBatch, name: &str) -> Vec<u32> {
    let column = found.column_by_name(name).unwrap();
    column.as_primitive::<UInt32Type>().values().to_vec()
}

#[test]
fn the_rows_are_those_of_the_host() {
    let (text, zone) = rows(2_000);
    let n = text.len();
    let format = StringArray::from(vec!["cron-kubernetes"; n]);
    let texts = StringArray::from(text.clone());
    let zones = StringArray::from(zone.clone());
    let schedules = Schedules::new(&format, &texts)
        .unwrap()
        .zone(&zones)
        .unwrap();
    let mut evaluator = Evaluator::new();
    let next = evaluator.next(&schedules, Cursors::All(AFTER)).unwrap();
    let due = evaluator
        .due(&schedules, AFTER, AFTER + 2 * 86_400, 1_000)
        .unwrap();
    let items = due.column_by_name("items").unwrap().as_list::<i32>();
    assert!(
        items.values().len() > 1 << 16,
        "one call to the host was enough"
    );
    let more = due.column_by_name("more").unwrap().as_boolean();
    for i in 0..n {
        let handle = open(Format::CronKubernetes, text[i], None, zone[i], None, None);
        let want = handle
            .as_ref()
            .map_err(|s| *s)
            .and_then(|h| h.next(AFTER, 100_000));
        let status = codes(&next, "status")[i];
        assert_eq!(status, Status::of(&want).code(), "row {i}");
        let column = next.column_by_name("next").unwrap();
        let got = column
            .is_valid(i)
            .then(|| column.as_primitive::<TimestampSecondType>().value(i));
        assert_eq!(got, want.ok(), "row {i}");

        let want = handle.and_then(|h| h.between(AFTER, AFTER + 2 * 86_400, 1_000, 100_000));
        assert_eq!(
            codes(&due, "status")[i],
            Status::of(&want).code(),
            "row {i}"
        );
        let got = items.value(i);
        let got = got.as_primitive::<TimestampSecondType>().values().to_vec();
        let (want, has_more) = want.map_or((Vec::new(), false), |p| (p.items, p.more.is_some()));
        assert_eq!((got, more.value(i)), (want, has_more), "row {i}");
    }
}

#[test]
fn every_string_type_and_null() {
    let format = StringViewArray::from(vec![Some("cron-kubernetes"); 3]);
    let text = LargeStringArray::from(vec![Some("0 9 * * *"), None, Some("0 25 * * *")]);
    let schedules = Schedules::new(&format, &text).unwrap();
    let after = TimestampMillisecondArray::from(vec![Some(0), Some(0), Some(0)]);
    let found = Evaluator::new()
        .next(&schedules, Cursors::Each(&after))
        .unwrap();
    for column in found.columns() {
        assert!(column.is_null(1));
    }
    assert_eq!(codes(&found, "status")[0], 0);
    let due = Evaluator::new().due(&schedules, 0, 86_400, 2).unwrap();
    let items = due.column_by_name("items").unwrap();
    assert_eq!(
        (items.is_null(1), items.as_list::<i32>().value(0).len()),
        (true, 1)
    );

    let status = found.column_by_name("status").unwrap().as_primitive();
    let reason = found.column_by_name("reason").unwrap().as_primitive();
    let messages = status_messages(status, reason).unwrap();
    let want: Stop =
        open(Format::CronKubernetes, "0 25 * * *", None, None, None, None).unwrap_err();
    assert_eq!(messages.value(2), want.to_string());
    assert!(messages.is_null(1));

    let fraction = TimestampMillisecondArray::from(vec![1, 0, 0]);
    let refused = Evaluator::new().next(&schedules, Cursors::Each(&fraction));
    assert!(matches!(refused, Err(Error::Input(_))));
    let short = StringArray::from(vec!["UTC"]);
    assert!(Schedules::new(&format, &text)
        .unwrap()
        .zone(&short)
        .is_err());
}

#[test]
fn a_limit_of_the_call_and_a_flag_leave_rows_not_attempted() {
    let (text, _) = rows(100);
    let format = StringArray::from(vec!["cron-kubernetes"; 100]);
    let texts = StringArray::from(text);
    let schedules = Schedules::new(&format, &texts).unwrap();
    let limited = Evaluator::new()
        .effort(1_000)
        .call_effort(40_500)
        .due(&schedules, 0, 86_400, 1)
        .unwrap();
    let status = codes(&limited, "status");
    assert!(status[..40]
        .iter()
        .all(|&s| s != Status::NotAttempted.code()));
    assert!(status[40..]
        .iter()
        .all(|&s| s == Status::NotAttempted.code()));
    let flag = AtomicBool::new(true);
    let mut cancelled = Evaluator::new().until(&flag);
    for found in [
        cancelled.next(&schedules, Cursors::All(0)).unwrap(),
        cancelled.due(&schedules, 0, 86_400, 1).unwrap(),
        cancelled.spans(&schedules, 0, 86_400, 1).unwrap(),
    ] {
        let status = codes(&found, "status");
        assert!(status.iter().all(|&s| s == Status::NotAttempted.code()));
    }
}
