//! Calls through a [`ZoneCache`] against the same calls without one.
use occura_host::{
    After, Answers, Batch, Due, Earliest, Effort, Entries, Groups, Pairs, Rows, ZoneCache, NO_ROW,
};
use std::ops::Range;

const ROWS: usize = 40;
const ROOM: usize = 7;
const WINDOW: Range<i64> = 1_741_392_000..1_741_651_200;

/// Everything that the calls of one kind of source write and return.
macro_rules! calls {
    ($source:expr, $range:expr, $effort:expr) => {{
        let source = $source;
        let (range, effort): (Range<usize>, Effort) = ($range, $effort);
        let n = range.len();
        let after = After::All(WINDOW.start);
        let (mut status, mut reason, mut unix) = (vec![9; n], vec![9; n], vec![9; n]);
        let mut answers = Answers {
            status: &mut status,
            reason: &mut reason,
            unix: &mut unix,
        };
        let next = source.next(range.clone(), after, effort, &mut answers);
        let (mut unixes, mut rows) = ([0; 3], [0; 3]);
        let mut best = Earliest {
            unix: &mut unixes,
            row: &mut rows,
            len: 0,
        };
        let earliest = source.earliest(range.clone(), after, effort, &mut answers, &mut best);
        let earliest = (earliest, best.len, unixes, rows);
        let group: Vec<u32> = (0..n as u32).map(|i| i % 3).collect();
        let (mut unixes, mut rows) = ([0; 3], [NO_ROW; 3]);
        let mut groups = Groups {
            unix: &mut unixes,
            row: &mut rows,
        };
        let least = source.least(
            range.clone(),
            &group,
            after,
            effort,
            &mut answers,
            &mut groups,
        );
        let least = (least, unixes, rows);
        let answered = (next, status, reason, unix);

        let (mut status, mut reason, mut more) = (vec![9; n], vec![9; n], vec![true; n]);
        let mut out = Due {
            status: &mut status,
            reason: &mut reason,
            more: &mut more,
        };
        let (mut row, mut unix) = ([0; ROOM], [0; ROOM]);
        let mut pairs = Pairs {
            row: &mut row,
            unix: &mut unix,
        };
        let due = source.due(range.clone(), WINDOW, 3, effort, &mut out, &mut pairs);
        let due = (due, row, unix, out.status.to_vec(), out.more.to_vec());
        let (mut row, mut key, mut start, mut end) = ([0; ROOM], [0; ROOM], [0; ROOM], [0; ROOM]);
        let mut entries = Entries {
            row: &mut row,
            key: &mut key,
            start: &mut start,
            end: &mut end,
        };
        let spans = source.spans(range, WINDOW, 3, effort, &mut out, &mut entries);
        let spans = (spans, row, key, start, end, status, reason, more);
        (answered, earliest, least, due, spans)
    }};
}

#[test]
fn a_cache_changes_no_answer() {
    let zones = [
        None,
        Some("America/New_York"),
        Some("Europe/London"),
        Some("Asia/Kolkata"),
        Some("Mars/Olympus"),
        Some("europe/london"),
        Some(""),
    ];
    let format = ["cron-vixie"; ROWS];
    let text = ["30 2 * * *"; ROWS];
    let zone: Vec<_> = (0..ROWS).map(|i| zones[i % zones.len()]).collect();
    let none = [None; ROWS];
    let rows = Rows::new(&format, &text, &none, &zone, &none, &none).unwrap();

    // Kept from one call to the next, whatever its range and effort.
    let mut cache = ZoneCache::new();
    for range in [0..ROWS, 3..11, 11..ROWS] {
        for call in [0, 5_000, u64::MAX] {
            let effort = Effort { row: 1_000, call };
            let want = calls!(rows, range.clone(), effort);
            let got = calls!(rows.with_cache(&mut cache), range.clone(), effort);
            assert_eq!(got, want, "{range:?} {call}");
        }
    }
    let kept: Batch = rows.with_cache(&mut cache).open();
    let opened = rows.open();
    for row in 0..ROWS {
        let next = |b: &Batch| b.get(row).unwrap().map(|h| h.next(WINDOW.start, 1_000));
        assert_eq!(next(&kept), next(&opened), "{row}");
    }
}

#[test]
fn a_cache_can_move_between_threads() {
    fn check<T: Send + Sync + 'static>() {}
    check::<ZoneCache>();
}
