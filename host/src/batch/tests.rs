//! What the public API cannot show: sharing turned off, and chunk edges.
extern crate std;
use super::call::{due, next, Source, CHUNK_BYTES, CHUNK_ROWS};
use super::*;
use crate::Status;
use std::{
    cell::Cell,
    ops::Range,
    string::String,
    sync::atomic::{AtomicBool, Ordering},
    vec,
    vec::Vec,
};

const EFFORT: Effort = Effort {
    row: 1_000,
    call: u64::MAX,
};

/// [`Source::chunks`] with a closure by value.
trait Visit: Source {
    fn visit(&self, range: Range<usize>, mut each: impl FnMut(&Batch, Range<usize>) -> bool) {
        self.chunks(range, &mut each);
    }
}

impl<S: Source> Visit for S {}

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
    f(Rows::new(&format, &text, &none, &zone, &none, &none).unwrap())
}

#[test]
fn results_do_not_depend_on_sharing() {
    with_rows(&repeated(200), |rows| {
        let shared = rows.open();
        let apart = Batch::build(&rows, 0..200, &mut ZoneCache::new(), false);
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
        assert_eq!(batch.repeats(0..5, &|i| cursors[i]), [0, 1, 0, 3, 1]);
        // Positions count from the start of the range.
        assert_eq!(batch.repeats(1..5, &|i| cursors[i + 1]), [0, 1, 2, 0]);
    });
}

/// Repeated rows in every chunk, with a cursor for each row, room that ends
/// a call within a chunk, and no sharing to compare with.
#[test]
fn chunks_equal_one_batch() {
    let n = 2 * CHUNK_ROWS + 100;
    with_rows(&repeated(n), |rows| {
        let apart = Batch::build(&rows, 0..n, &mut ZoneCache::new(), false);
        let cursors: Vec<i64> = (0..n as i64).map(|i| i * 7 % 3 * 86_400).collect();
        for after in [After::All(-1), After::Each(&cursors)] {
            let want = run_next(&apart, after, EFFORT);
            assert_eq!(run_next(&rows, after, EFFORT), want);
        }
        for room in [3, 997, 9_000, 3 * n] {
            let want = run_due(&apart, room, EFFORT);
            assert_eq!(run_due(&rows, room, EFFORT), want);
        }
    });
}

/// A name that is absent and one that is empty hash alike.
#[test]
fn an_empty_zone_is_not_an_absent_one() {
    let row = |zone| ("cron-vixie", "0 0 * * *", zone);
    with_rows(&[row(None), row(Some("")), row(None)], |rows| {
        assert_eq!(rows.open().entries(), 2);
        let (_, status, ..) = run_next(&rows, After::All(0), EFFORT);
        assert_eq!(status, [0, Status::MissingZone.code(), 0]);
    });
}

/// Rows too long to open are not read to find equal ones.
#[test]
fn rows_too_long_are_not_shared() {
    for (length, entries) in [(65_536, 1), (65_537, 2)] {
        let text = " ".repeat(length);
        with_rows(&[("cron-vixie", text.as_str(), None); 2], |rows| {
            assert_eq!(rows.open().entries(), entries);
            let (_, status, ..) = run_next(&rows, After::All(0), EFFORT);
            assert_eq!(status, [Status::InputLimit.code(); 2]);
        });
    }
    for (length, entries) in [(255, 1), (256, 2)] {
        let zone = "x".repeat(length);
        with_rows(
            &[("cron-vixie", "* * * * *", Some(zone.as_str())); 2],
            |rows| {
                assert_eq!(rows.open().entries(), entries);
                let (_, status, ..) = run_next(&rows, After::All(0), EFFORT);
                assert_eq!(status, [Status::MissingZone.code(); 2]);
            },
        );
    }
}

/// A length is part of what makes rows equal. One too long to compare is
/// opened by itself, and can be valid.
#[test]
fn lengths_tell_rows_apart() {
    let format = ["cron-vixie"; 3];
    let text = ["0 0 * * *"; 3];
    let none = [None; 3];
    let with = |length: &[Option<&str>; 3], want: usize, status: [Status; 3]| {
        let rows = Rows::new(&format, &text, &none, &none, &none, length).unwrap();
        assert_eq!(rows.open().entries(), want, "{length:?}");
        let (_, got, ..) = run_next(&rows, After::All(0), EFFORT);
        assert_eq!(got, status.map(Status::code), "{length:?}");
    };
    let ok = Status::Ok;
    with(&[Some("P1D"), Some("P2D"), Some("P1D")], 2, [ok; 3]);
    with(&[None, Some(""), None], 2, [ok, Status::Invalid, ok]);
    for (bytes, want) in [(255, 1), (256, 3)] {
        let length = alloc::format!("P{}1D", "0".repeat(bytes - 3));
        assert_eq!(length.len(), bytes);
        with(&[Some(length.as_str()); 3], want, [ok; 3]);
    }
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
    // Chunks double from 16 rows, so the first 4,096 rows take nine.
    let growing = vec![16, 16, 32, 64, 128, 256, 512, 1024, 2048];
    let full = [&growing[..], &[CHUNK_ROWS]].concat();
    let past = [&full[..], &[1]].concat();
    for (n, want) in [
        (0, vec![]),
        (CHUNK_ROWS, growing),
        (2 * CHUNK_ROWS, full),
        (2 * CHUNK_ROWS + 1, past),
    ] {
        with_rows(&repeated(n), |rows| assert_eq!(chunks(rows), want));
    }
    // Chunks grow from the start of the range, not from the first row.
    with_rows(&repeated(200), |rows| {
        let mut sizes = Vec::new();
        rows.visit(100..200, |_, r| {
            sizes.push(r.len());
            true
        });
        assert_eq!(sizes, [16, 16, 32, 36]);
    });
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

/// A later call reads the zones that an earlier one left. A zone put there
/// under the name of another shows that it is read and not loaded again.
#[test]
fn a_cache_is_read_by_later_calls() {
    let rows = [
        ("cron-vixie", "0 0 * * *", Some("Europe/Paris")),
        ("cron-vixie", "0 0 * * *", Some("Asia/Tokyo")),
        ("cron-vixie", "0 0 * * *", Some("Europe/Paris")),
        ("cron-vixie", "0 0 * * *", Some("Mars/Olympus")),
    ];
    with_rows(&rows, |rows| {
        let mut cache = ZoneCache::new();
        let cold = run_next(&rows.with_cache(&mut cache), After::All(0), EFFORT);
        assert_eq!(cold, run_next(&rows, After::All(0), EFFORT));
        // Each bundled name once, and no other name.
        let names: Vec<_> = cache.zones.keys().collect();
        assert_eq!(names, ["Asia/Tokyo", "Europe/Paris"]);

        let tokyo = cache.zones["Asia/Tokyo"].clone();
        cache.zones.insert("Europe/Paris".into(), tokyo);
        let (_, _, _, unix) = run_next(&rows.with_cache(&mut cache), After::All(0), EFFORT);
        assert_eq!(unix, [cold.3[1], cold.3[1], cold.3[1], 0]);
        let batch = rows.with_cache(&mut cache).open();
        assert_eq!(run_next(&batch, After::All(0), EFFORT).3, unix);
        assert_eq!(cache.zones.len(), 2);
    });
}

/// A source that asks for cancellation from the check numbered `after`,
/// counted from 0, so that every point of a call can be cancelled.
struct CancelAfter<'a> {
    source: &'a dyn Source,
    after: usize,
    checks: Cell<usize>,
}

impl<'a> CancelAfter<'a> {
    fn new(source: &'a dyn Source, after: usize) -> Self {
        Self {
            source,
            after,
            checks: Cell::new(0),
        }
    }
}

impl Source for CancelAfter<'_> {
    fn rows(&self) -> usize {
        self.source.rows()
    }
    fn chunks(&self, range: Range<usize>, each: &mut dyn FnMut(&Batch, Range<usize>) -> bool) {
        self.source.chunks(range, each);
    }
    fn cancelled(&self) -> bool {
        let checks = self.checks.get();
        self.checks.set(checks + 1);
        checks >= self.after
    }
}

/// Cancel a `next` call at each of the checks in `points`, resume from the row
/// it returns, and compare with the call that nothing cancels.
fn next_resumes(source: &dyn Source, cursors: &[i64], points: impl Iterator<Item = usize>) {
    let n = source.rows();
    let (mut status, mut reason, mut unix) = (vec![99; n], vec![99; n], vec![99; n]);
    let want = {
        let mut out = Answers {
            status: &mut status,
            reason: &mut reason,
            unix: &mut unix,
        };
        let resume = next(source, 0..n, After::Each(cursors), EFFORT, &mut out);
        assert_eq!(resume, Ok(None));
        (status.clone(), reason.clone(), unix.clone())
    };
    for point in points {
        status.fill(99);
        reason.fill(99);
        unix.fill(99);
        let mut out = Answers {
            status: &mut status,
            reason: &mut reason,
            unix: &mut unix,
        };
        let cancelled = CancelAfter::new(source, point);
        let resume = next(&cancelled, 0..n, After::Each(cursors), EFFORT, &mut out).unwrap();
        let Some(from) = resume else {
            assert_eq!((&status, &reason, &unix), (&want.0, &want.1, &want.2));
            continue;
        };
        let left = Status::NotAttempted.code();
        assert!(status[from..].iter().all(|&s| s == left), "{point}");
        assert!(reason[from..].iter().all(|&r| r == 0), "{point}");
        assert!(unix[from..].iter().all(|&t| t == 0), "{point}");
        let mut out = Answers {
            status: &mut status[from..],
            reason: &mut reason[from..],
            unix: &mut unix[from..],
        };
        let after = After::Each(&cursors[from..]);
        assert_eq!(next(source, from..n, after, EFFORT, &mut out), Ok(None));
        assert_eq!((&status, &reason, &unix), (&want.0, &want.1, &want.2));
    }
}

/// As `next_resumes`, for the pairs of `due`.
fn due_resumes(source: &dyn Source, points: impl Iterator<Item = usize>) {
    let n = source.rows();
    let call = |source: &dyn Source, from: usize| {
        let (mut status, mut reason, mut more) =
            (vec![99; n - from], vec![99; n - from], vec![true; n - from]);
        let (mut row, mut unix) = (vec![0; 3 * n], vec![0; 3 * n]);
        let mut out = Due {
            status: &mut status,
            reason: &mut reason,
            more: &mut more,
        };
        let mut pairs = Pairs {
            row: &mut row,
            unix: &mut unix,
        };
        let window = 0..4 * 86_400;
        let (used, resume) = due(source, from..n, window, 3, EFFORT, &mut out, &mut pairs).unwrap();
        let pairs: Vec<(u64, i64)> = row.into_iter().zip(unix).take(used).collect();
        (resume, status, reason, more, pairs)
    };
    let want = call(source, 0);
    assert_eq!(want.0, None);
    for point in points {
        let (resume, mut status, mut reason, mut more, mut pairs) =
            call(&CancelAfter::new(source, point), 0);
        if let Some(from) = resume {
            let left = Status::NotAttempted.code();
            assert!(status[from..].iter().all(|&s| s == left), "{point}");
            assert!(reason[from..].iter().all(|&r| r == 0), "{point}");
            assert!(!more[from..].contains(&true), "{point}");
            assert!(pairs.iter().all(|&(r, _)| r < from as u64), "{point}");
            let rest = call(source, from);
            assert_eq!(rest.0, None);
            status.splice(from.., rest.1);
            reason.splice(from.., rest.2);
            more.splice(from.., rest.3);
            pairs.extend(rest.4);
        }
        assert_eq!((None, status, reason, more, pairs), want, "{point}");
    }
}

/// Every check of a call is a point to cancel at: before each chunk's rows
/// and between them, in an opened batch too, which is one chunk.
#[test]
fn a_cancelled_call_resumes_to_the_same_result() {
    let n = 100;
    let cursors: Vec<i64> = (0..n as i64).map(|i| i * 7 % 3 * 86_400).collect();
    with_rows(&repeated(n), |rows| {
        let batch = rows.open();
        for source in [&rows as &dyn Source, &batch] {
            // Past the last check, nothing is cancelled.
            next_resumes(source, &cursors, 0..n + 20);
            due_resumes(source, 0..n + 20);
        }
    });
}

/// The same at the edges of the largest chunks.
#[test]
fn a_call_cancelled_at_a_chunk_edge_resumes() {
    let n = 2 * CHUNK_ROWS + 1;
    let cursors: Vec<i64> = (0..n as i64).map(|i| i * 7 % 3 * 86_400).collect();
    with_rows(&repeated(n), |rows| {
        let edges = [16, CHUNK_ROWS, 2 * CHUNK_ROWS];
        // A chunk adds a check or a few to those of its rows.
        let points = || edges.iter().flat_map(|&e| e - 1..e + 12);
        next_resumes(&rows, &cursors, points());
        due_resumes(&rows, points());
    });
}

/// The calls stop at the row where they are cancelled, not at the end of its
/// chunk.
#[test]
fn a_call_stops_at_the_cancelled_row() {
    with_rows(&repeated(100), |rows| {
        let batch = rows.open();
        for k in [0, 1, 57] {
            let cancelled = CancelAfter::new(&batch, k);
            let (resume, ..) = run_next(&cancelled, After::All(0), EFFORT);
            assert_eq!(resume, Some(k));
        }
    });
}

/// A flag that is already set opens nothing, so loads no zone.
#[test]
fn a_cancelled_call_opens_nothing() {
    let row = ("cron-vixie", "0 0 * * *", Some("Europe/Paris"));
    with_rows(&[row; 3], |rows| {
        let flag = AtomicBool::new(true);
        let mut cache = ZoneCache::new();
        let cached = rows.until(&flag).with_cache(&mut cache);
        let (resume, ..) = run_next(&cached, After::All(0), EFFORT);
        assert_eq!(resume, Some(0));
        assert!(cache.zones.is_empty());
    });
}

/// A source that sets the flag of another once its first chunk is open, which
/// only that source's own check can then see.
struct SetWhenOpen<'a> {
    source: &'a dyn Source,
    flag: &'a AtomicBool,
}

impl Source for SetWhenOpen<'_> {
    fn rows(&self) -> usize {
        self.source.rows()
    }
    fn chunks(&self, range: Range<usize>, each: &mut dyn FnMut(&Batch, Range<usize>) -> bool) {
        self.source.chunks(range, &mut |batch, rows| {
            self.flag.store(true, Ordering::Relaxed);
            each(batch, rows)
        });
    }
    fn cancelled(&self) -> bool {
        self.source.cancelled()
    }
}

/// Each view reads its flag before a row, not only before a chunk.
#[test]
fn a_flag_set_in_an_open_chunk_stops_it() {
    with_rows(&repeated(3), |rows| {
        let flag = AtomicBool::new(false);
        let stops = |source: &dyn Source| {
            flag.store(false, Ordering::Relaxed);
            let source = SetWhenOpen {
                source,
                flag: &flag,
            };
            let (resume, ..) = run_next(&source, After::All(0), EFFORT);
            assert_eq!(resume, Some(0));
        };
        let batch = rows.open();
        stops(&rows.until(&flag));
        stops(&rows.until(&flag).with_cache(&mut ZoneCache::new()));
        stops(&batch.until(&flag));
    });
}
