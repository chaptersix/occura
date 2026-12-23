//! What the public API cannot show: sharing turned off, and chunk edges.
extern crate std;
use super::call::{due, next, Source, CHUNK_BYTES, CHUNK_ROWS};
use super::open::Zones;
use super::*;
use std::{string::String, vec, vec::Vec};

const EFFORT: Effort = Effort {
    row: 1_000,
    call: u64::MAX,
};

type Answered = (Option<usize>, Vec<u32>, Vec<u32>, Vec<i64>);
type Found = ((usize, Option<usize>), Vec<u32>, Vec<bool>, Vec<(u64, i64)>);

fn run_next(source: &impl Source, after: After<'_>, effort: Effort) -> Answered {
    let n = source.rows();
    let (mut status, mut reason, mut unix) = (vec![99; n], vec![99; n], vec![99; n]);
    let mut out = Answers {
        status: &mut status,
        reason: &mut reason,
        unix: &mut unix,
    };
    let resume = next(source, 0..n, after, effort, &mut out).unwrap();
    (resume, status, reason, unix)
}

fn run_due(source: &impl Source, room: usize, effort: Effort) -> Found {
    let n = source.rows();
    let (mut status, mut reason, mut more) = (vec![99; n], vec![99; n], vec![true; n]);
    let (mut row, mut unix) = (vec![0; room], vec![0; room]);
    let mut out = Due {
        status: &mut status,
        reason: &mut reason,
        more: &mut more,
    };
    let mut pairs = Pairs {
        row: &mut row,
        unix: &mut unix,
    };
    let end = due(source, 0..n, 0..4 * 86_400, 3, effort, &mut out, &mut pairs).unwrap();
    let pairs = row.into_iter().zip(unix).take(end.0).collect();
    (end, status, more, pairs)
}

/// Rows that repeat a few schedules, some of which fail.
fn repeated(n: usize) -> Vec<(&'static str, &'static str, Option<&'static str>)> {
    let pool = [
        ("cron-vixie", "0 0 * * *", None),
        ("cron-vixie", "0 0 * * *", Some("Europe/Paris")),
        ("cron-posix-2017", "0 0 * * *", None),
        ("cron-vixie", "@reboot", None),
        ("cron-vixie", "0 0 1 1 *", None),
        ("cron-vixie", "0 0 * * *", Some("Mars/Olympus")),
        ("rrule-fragment", "", None),
        ("nonsense", "0 0 * * *", None),
    ];
    (0..n).map(|i| pool[i % 13 % pool.len()]).collect()
}

fn with_rows<T>(rows: &[(&str, &str, Option<&str>)], f: impl for<'a> FnOnce(Rows<'a>) -> T) -> T {
    let format: Vec<_> = rows.iter().map(|r| r.0).collect();
    let text: Vec<_> = rows.iter().map(|r| r.1).collect();
    let zone: Vec<_> = rows.iter().map(|r| r.2).collect();
    let none = vec![None; rows.len()];
    f(Rows::new(&format, &text, &none, &zone, &none).unwrap())
}

#[test]
fn results_do_not_depend_on_sharing() {
    with_rows(&repeated(200), |rows| {
        let shared = rows.open();
        let apart = Batch::build(&rows, 0..200, &mut Zones::new(), false);
        assert_eq!(shared.entries(), 8);
        assert_eq!(apart.entries(), 200);
        let cursors: Vec<i64> = (0..200).map(|i| i * 7 % 3 * 86_400).collect();
        for call in [0, 999, 1_000, 57_000, u64::MAX] {
            let effort = Effort { call, ..EFFORT };
            for after in [After::All(-1), After::Each(&cursors), After::All(i64::MAX)] {
                let want = run_next(&apart, after, effort);
                assert_eq!(run_next(&shared, after, effort), want);
                assert_eq!(run_next(&rows, after, effort), want);
            }
            for room in [3, 4, 5, 50, 1_000] {
                let want = run_due(&apart, room, effort);
                assert_eq!(run_due(&shared, room, effort), want);
                assert_eq!(run_due(&rows, room, effort), want);
            }
        }
    });
}

/// Equal rows are answered once only if the cursors are equal too.
#[test]
fn repeats_need_an_equal_cursor() {
    let row = ("cron-vixie", "0 0 * * *", None);
    with_rows(&[row; 5], |rows| {
        let batch = rows.open();
        let cursors = [5, 7, 5, 9, 7];
        assert_eq!(batch.repeats(0..5, |i| cursors[i]), [0, 1, 0, 3, 1]);
        // Positions count from the start of the range.
        assert_eq!(batch.repeats(1..5, |i| cursors[i + 1]), [0, 1, 2, 0]);
    });
}

#[test]
fn chunks_end_at_their_limits() {
    let chunks = |rows: Rows<'_>| {
        let mut sizes = Vec::new();
        rows.visit(0..rows.len(), |_, r| {
            sizes.push(r.len());
            true
        });
        sizes
    };
    for (n, want) in [
        (0, vec![]),
        (CHUNK_ROWS, vec![CHUNK_ROWS]),
        (CHUNK_ROWS + 1, vec![CHUNK_ROWS, 1]),
    ] {
        with_rows(&repeated(n), |rows| {
            assert_eq!(chunks(rows), want);
            let batch = rows.open();
            let after = After::All(-1);
            let kept = run_next(&batch, after, EFFORT);
            assert_eq!(run_next(&rows, after, EFFORT), kept);
            // Room for about half of the items, so a call ends within a chunk.
            for room in [n + 3, 3 * n + 3] {
                assert_eq!(run_due(&rows, room, EFFORT), run_due(&batch, room, EFFORT));
            }
        });
    }
    // Equal rows after the first chunk, with cursors a day apart.
    let n = CHUNK_ROWS + 2;
    with_rows(&vec![("cron-vixie", "0 0 * * *", None); n], |rows| {
        let mut cursors = vec![-1; n];
        cursors[n - 1] = 0;
        let (_, _, _, unix) = run_next(&rows, After::Each(&cursors), EFFORT);
        assert_eq!(unix[n - 3..], [0, 0, 86_400]);
    });
    let half: String = " ".repeat(CHUNK_BYTES / 2);
    let less: String = " ".repeat(CHUNK_BYTES / 2 - 1);
    let sizes = |texts: [&str; 3]| with_rows(&texts.map(|t| ("cron-vixie", t, None)), chunks);
    assert_eq!(sizes([&half, &half, ""]), [2, 1]);
    assert_eq!(sizes([&half, &less, ""]), [3]);
}
