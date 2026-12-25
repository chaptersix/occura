//! Helpers shared by the format test targets. Include with `mod kit;`.
//!
//! Nothing here may be used by a `*_reference.rs` model. The kit drives
//! Occura's queries, and a model must not depend on Occura. Zone offsets come
//! from jiff rather than from Occura's zone layer.
//!
//! See docs/formats.md for how a new format uses these.
use jiff::{tz::TimeZone, Timestamp};
use occura::recurrence::cron::CronPlan;
use occura::recurrence::temporal::SpecPlan;
use occura::recurrence::{Error, Instant, Limits, Next, Occurrences, Page, Plan, RecurrenceSet};
use proptest::strategy::Strategy;
use proptest::test_runner::{Config, FileFailurePersistence, RngSeed, TestRunner};
use std::cell::Cell;
use std::collections::BTreeSet;
use std::fmt::Display;
use std::io::Write;
use std::ops::Range;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{channel, RecvTimeoutError};
use std::sync::Mutex;
use std::time::{Duration, Instant as Clock};

pub fn instant(t: i64) -> Instant {
    Instant::from_unix(t).unwrap()
}

/// `PROPTEST_CASES` and `PROPTEST_RNG_SEED` override the defaults given here.
pub fn config(cases: u32, seed: u64) -> Config {
    let mut c = Config {
        failure_persistence: Some(Box::new(FileFailurePersistence::WithSource(
            "proptest-regressions",
        ))),
        ..Config::default()
    };
    if std::env::var_os("PROPTEST_CASES").is_none() {
        c.cases = cases;
    }
    if std::env::var_os("PROPTEST_RNG_SEED").is_none() {
        c.rng_seed = RngSeed::Fixed(seed);
    }
    c
}

/// Runs a slow property on every core, over the cases that `proptest!` draws
/// for the same configuration and strategies. `file` is `file!()`.
///
/// Each thread runs proptest's own runner from the same seed, so all of them
/// draw the same cases in the same order, and each case is checked by the
/// first thread to reach it. The thread whose case fails shrinks, saves and
/// reports it as usual, and the others stop. `check` fails by panicking.
///
/// A case that takes longer than [`SLOW`] is written to stderr while it is still
/// being checked, so a run that is stopped by a time limit names it.
pub fn on_every_core<S: Strategy>(
    config: Config,
    file: &'static str,
    strategy: impl Fn() -> S + Sync,
    check: impl Fn(S::Value) + Sync,
) {
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
    on_threads(threads, config, file, strategy, check);
}

/// When to name a case that is still being checked.
const SLOW: Duration = Duration::from_secs(30);

pub fn on_threads<S: Strategy>(
    threads: usize,
    config: Config,
    file: &'static str,
    strategy: impl Fn() -> S + Sync,
    check: impl Fn(S::Value) + Sync,
) {
    // Not `eprintln!`: the test harness would hold its text back until the end
    // of the test.
    let report = |text: &str| {
        let _ = writeln!(std::io::stderr(), "{text}");
    };
    on_threads_watched(threads, config, file, strategy, check, SLOW, report);
}

/// `report` gets one text for each case that takes longer than `slow`.
pub fn on_threads_watched<S: Strategy>(
    threads: usize,
    mut config: Config,
    file: &'static str,
    strategy: impl Fn() -> S + Sync,
    check: impl Fn(S::Value) + Sync,
    slow: Duration,
    report: impl Fn(&str) + Sync,
) {
    assert!(
        matches!(config.rng_seed, RngSeed::Fixed(_)),
        "the threads need one seed to draw the same cases"
    );
    config.source_file = Some(file);
    let cases = config.cases as usize;
    let taken = Mutex::new(BTreeSet::new());
    let failed = AtomicBool::new(false);
    // The case that each thread checks, and since when.
    let checked_now: Vec<Mutex<Option<(Clock, String)>>> =
        (0..threads).map(|_| Mutex::new(None)).collect();
    let run = |thread: usize| {
        let note = |now| *checked_now[thread].lock().unwrap() = now;
        // Calls so far. Until a case fails, that is its place in the order.
        let calls = Cell::new(0);
        // Set while `check` runs, so it stays set if that panics. Every later
        // call then comes from shrinking.
        let checking = Cell::new(false);
        let shrinking = Cell::new(false);
        let mut runner = TestRunner::new(config.clone());
        let result = runner.run(&strategy(), |case| {
            let place = calls.replace(calls.get() + 1);
            // Also after a check that panicked.
            note(None);
            if checking.get() {
                shrinking.set(true);
                failed.store(true, Ordering::Relaxed);
            }
            let skip = failed.load(Ordering::Relaxed) || !taken.lock().unwrap().insert(place);
            if shrinking.get() || !skip {
                checking.set(true);
                note(Some((Clock::now(), format!("case {place}: {case:?}"))));
                check(case);
                note(None);
                checking.set(false);
            }
            Ok(())
        });
        note(None);
        if let Err(e) = result {
            failed.store(true, Ordering::Relaxed);
            panic!("{e}\n{runner}");
        }
        calls.get()
    };
    let calls: Vec<usize> = std::thread::scope(|scope| {
        let run = &run;
        let threads: Vec<_> = (0..threads).map(|n| scope.spawn(move || run(n))).collect();
        let (done, end) = channel::<()>();
        let (checked_now, report) = (&checked_now, &report);
        scope.spawn(move || {
            while end.recv_timeout(slow / 10) == Err(RecvTimeoutError::Timeout) {
                for now in checked_now {
                    // Each case once.
                    let long = now.lock().unwrap().take_if(|(t, _)| t.elapsed() >= slow);
                    if let Some((_, case)) = long {
                        report(&format!("{file}: still checking after {slow:?}: {case}"));
                    }
                }
            }
        });
        let ended: Vec<_> = threads.into_iter().map(|t| t.join()).collect();
        drop(done);
        ended
            .into_iter()
            .map(|end| end.unwrap_or_else(|panic| std::panic::resume_unwind(panic)))
            .collect()
    });
    // Saved failures are replayed on top of the configured cases.
    let checked = taken.into_inner().unwrap().len();
    assert!(checked >= cases, "{checked} of {cases} cases were checked");
    assert!(calls.iter().all(|&n| n == checked), "{calls:?}, {checked}");
}

// ---------------------------------------------------------------- zones

fn zone(name: &str) -> TimeZone {
    let (canon, data) = jiff_tzdb::get(name).expect("zone");
    TimeZone::tzif(canon, data).expect("tzif")
}

fn timestamp(t: i64) -> Timestamp {
    Timestamp::from_second(t).unwrap()
}

/// Seconds east of UTC at an instant.
pub fn offset(name: &str, t: i64) -> i64 {
    i64::from(zone(name).to_offset(timestamp(t)).seconds())
}

/// `(instant, offset before, offset after)` of each real offset change in
/// `[lo, hi)`. Transitions that keep the offset are left out.
pub fn changes(name: &str, lo: i64, hi: i64) -> Vec<(i64, i64, i64)> {
    let zone = zone(name);
    // `following` is strict, so start one second early to include `lo`.
    let from = timestamp(lo - 1);
    let mut before = i64::from(zone.to_offset(from).seconds());
    let mut out = Vec::new();
    for change in zone.following(from) {
        let at = change.timestamp().as_second();
        if at >= hi {
            break;
        }
        let after = i64::from(change.offset().seconds());
        if after != before {
            out.push((at, before, after));
            before = after;
        }
    }
    out
}

// ---------------------------------------------------------------- queries

/// `between` and `resume` are inherent methods in the crate. A new plan type
/// joins the list below.
pub trait Paged: Occurrences {
    fn between(&self, window: Range<Instant>, limits: Limits) -> Result<Page, Error>;
    fn resume(&self, window: Range<Instant>, last: Instant, limits: Limits) -> Result<Page, Error>;
}

macro_rules! paged {
    ($($plan:ty),*) => {$(
        impl Paged for $plan {
            fn between(&self, window: Range<Instant>, limits: Limits) -> Result<Page, Error> {
                <$plan>::between(self, window, limits)
            }
            fn resume(
                &self,
                window: Range<Instant>,
                last: Instant,
                limits: Limits,
            ) -> Result<Page, Error> {
                <$plan>::resume(self, window, last, limits)
            }
        }
    )*};
}
paged!(Plan, CronPlan, SpecPlan, RecurrenceSet);

/// The window through `between` and `resume`, `limits.items` at a time.
/// A page that reports more must be full and end at its cursor.
pub fn pages(plan: &impl Paged, window: &Range<i64>, limits: Limits) -> Vec<i64> {
    let window = instant(window.start)..instant(window.end);
    let mut page = plan.between(window.clone(), limits).expect("between");
    let mut out = Vec::new();
    loop {
        assert!(page.items.len() <= limits.items);
        out.extend(page.items.iter().map(|i| i.unix_seconds()));
        let Some(last) = page.more else { return out };
        assert_eq!(page.items.len(), limits.items);
        assert_eq!(page.items.last(), Some(&last));
        page = plan.resume(window.clone(), last, limits).expect("resume");
    }
}

/// Why a walk over `next` stopped.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stop {
    /// It took every step it was given.
    Steps,
    /// This occurrence is at or after the limit. It is not in the list.
    Limit(i64),
    /// `Exhausted` or `KnownEmpty`.
    End,
}

/// Successive `next` results after `after` and before `limit`, at most
/// `steps` of them. Each must be later than its cursor.
pub fn walk(
    plan: &impl Occurrences,
    after: i64,
    limit: i64,
    steps: usize,
    work: usize,
) -> (Vec<i64>, Stop) {
    let mut out = Vec::new();
    let mut cursor = after;
    while out.len() < steps {
        match plan.next(instant(cursor), work).expect("next") {
            Next::At(i) => {
                let t = i.unix_seconds();
                assert!(t > cursor, "{t} is not after {cursor}");
                if t >= limit {
                    return (out, Stop::Limit(t));
                }
                out.push(t);
                cursor = t;
            }
            Next::Exhausted | Next::KnownEmpty => return (out, Stop::End),
        }
    }
    (out, Stop::Steps)
}

/// Instants where membership is likely to go wrong: next to each occurrence,
/// and at each offset change and its images on either clock.
pub fn edges(hits: &[i64], changes: &[(i64, i64, i64)]) -> Vec<i64> {
    let mut out = Vec::new();
    for &(t, before, after) in changes {
        let step = after - before;
        out.extend([t - 1, t, t + 1, t - step, t + step]);
    }
    for &t in hits {
        out.extend([t - 1, t + 1]);
    }
    out
}

/// `matches` must equal `member` at every probe inside the window.
pub fn membership(
    plan: &impl Occurrences,
    window: &Range<i64>,
    probes: impl IntoIterator<Item = i64>,
    member: impl Fn(i64) -> bool,
    work: usize,
    what: &impl Display,
) {
    for t in probes.into_iter().filter(|t| window.contains(t)) {
        let got = plan.matches(instant(t), work).expect("matches");
        assert_eq!(got, member(t), "{what}: matches at {t}");
    }
}

// ---------------------------------------------------------------- recorded results

/// Results recorded from an upstream implementation, compared with Occura.
///
/// Implement [`Case`] for one line of the recorded file and call
/// [`compare`]. A case that differs passes only if the independent model
/// agrees with Occura there, `classify` names the documented deviation that
/// explains it, and the count for that class is the pinned one.
pub mod recorded {
    use serde::de::DeserializeOwned;
    use std::collections::BTreeMap;
    use std::fmt::Debug;

    /// Successive occurrences after a cursor.
    #[derive(Clone, Debug, PartialEq, Eq)]
    pub struct Successors {
        pub times: Vec<i64>,
        /// Nothing follows the last time.
        pub exhausted: bool,
    }

    pub trait Case: DeserializeOwned {
        /// The documented deviations of the upstream implementation.
        type Class: Copy + Debug + Ord;
        /// The most times that either side lists for a case.
        const STEPS: usize;

        /// Counts are pinned per group, for example per zone.
        fn group(&self) -> &str;
        fn after(&self) -> i64;
        fn upstream(&self) -> Successors;
        fn occura(&self) -> Successors;
        /// The independent model's occurrences after the cursor through
        /// `last`.
        fn model(&self, last: i64) -> Vec<i64>;
        /// The deviation that explains a difference first seen in
        /// `(from, to]`, or None if no documented one does.
        fn classify(&self, from: i64, to: i64) -> Option<Self::Class>;
    }

    fn read<C: Case>(file: &str) -> Vec<C> {
        let path = format!("{}/results/{file}", env!("CARGO_MANIFEST_DIR"));
        std::fs::read_to_string(&path)
            .unwrap_or_else(|e| panic!("{path}: {e}"))
            .lines()
            .enumerate()
            .map(|(i, line)| {
                serde_json::from_str(line).unwrap_or_else(|e| panic!("{file} line {}: {e}", i + 1))
            })
            .collect()
    }

    /// None when the two sides agree. `place` names the case in a failure.
    pub fn difference<C: Case>(case: &C, place: &str) -> Option<C::Class> {
        let (upstream, occura) = (case.upstream(), case.occura());
        if upstream == occura {
            return None;
        }
        // Where the two differ, the model decides. Occura's list is complete
        // up to its own last time, and the model may know more only when
        // upstream ran further.
        let last = occura.times.iter().chain(&upstream.times).max();
        let model = last.map_or_else(Vec::new, |&last| case.model(last));
        assert_eq!(
            model[..occura.times.len().min(model.len())],
            occura.times[..],
            "{place}: the model disagrees with Occura"
        );
        if model.len() > occura.times.len() {
            assert!(
                !occura.exhausted && occura.times.len() == C::STEPS,
                "{place}: Occura stopped early"
            );
        }
        // The lists agree up to the first difference, so its cause lies
        // between the cursor there and the later of the two candidates.
        let same = occura
            .times
            .iter()
            .zip(&upstream.times)
            .take_while(|(a, b)| a == b)
            .count();
        let from = match same {
            0 => case.after(),
            k => occura.times[k - 1],
        };
        let candidates = [occura.times.get(same), upstream.times.get(same)];
        let to = candidates.into_iter().flatten().max().map_or(from, |&t| t);
        Some(
            case.classify(from, to)
                .unwrap_or_else(|| panic!("{place}: no documented deviation explains this case")),
        )
    }

    /// Compare all `lines` cases of `design/results/{file}`. `pinned` lists
    /// `(group, class, count)`, with None for the cases that agree.
    pub fn compare<C: Case>(file: &str, lines: usize, pinned: &[(&str, Option<C::Class>, usize)]) {
        let cases: Vec<C> = read(file);
        assert_eq!(cases.len(), lines, "{file}");
        let mut counts = BTreeMap::new();
        for (i, case) in cases.iter().enumerate() {
            let class = difference(case, &format!("{file} line {}", i + 1));
            *counts.entry((case.group(), class)).or_insert(0) += 1;
        }
        let want: BTreeMap<_, _> = pinned.iter().map(|&(g, c, n)| ((g, c), n)).collect();
        assert_eq!(want.len(), pinned.len(), "{file}: a pinned row is repeated");
        assert_eq!(counts, want, "{file}");
    }
}
