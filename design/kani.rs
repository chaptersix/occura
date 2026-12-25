//! Run every Kani harness. Require successful assertions and reachable witnesses.
//!
//! `mise run kani` installs the tools and runs all of it. Each `#[kani::proof]`
//! needs an ignored test here that names it. design/formats.rs checks that.
//! unproved.rs lists the harnesses that may end without a verdict.
/// The set with which some harnesses run the evaluator, for a native test.
#[path = "../src/recurrence/query_set.rs"]
#[allow(clippy::should_implement_trait)]
mod query_set;
mod unproved;

use std::{
    collections::BTreeSet,
    path::Path,
    process::{Command, Output},
    time::Instant,
};
use unproved::{Cause, Unproved, UNPROVED};

/// The most time one harness may take. Kani then reports it as failed.
const TIMEOUT: [&str; 4] = ["-Z", "unstable-options", "--harness-timeout", "60m"];

#[test]
#[ignore = "requires Kani 0.68.0 with loop contracts"]
fn numeric_loop() {
    check(
        "occura_loop",
        "loop-contracts",
        "numeric_loop",
        &[
            ("positive_scan.loop_invariant_base.", "SUCCESS"),
            ("positive_scan.loop_invariant_step.", "SUCCESS"),
            ("acc >= 0 && acc as u64 == value", "SUCCESS"),
            ("b == BYTE.load(Relaxed)", "SUCCESS"),
            ("rejected || SEEN.remaining.load(Relaxed) == 0", "SUCCESS"),
            ("!rejected && u64::from(n) == value", "SUCCESS"),
            ("rejected || value == 0", "SUCCESS"),
            ("full input budget", "SATISFIED"),
            ("rejected byte", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn indexed_mapping() {
    check(
        "occura_partition",
        "stubbing",
        "indexed_mapping",
        &[
            ("assertion failed: key_matches", "SUCCESS"),
            ("assertion failed: actual.unwrap() == expected", "SUCCESS"),
            ("empty table", "SATISFIED"),
            ("first transition", "SATISFIED"),
            ("interior", "SATISFIED"),
            ("past last transition", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with loop contracts"]
fn validated_offsets() {
    check(
        "occura_loop",
        "loop-contracts",
        "validated_offsets",
        &[
            ("offset_range.loop_invariant_base.1", "SUCCESS"),
            ("offset_range.loop_invariant_step.1", "SUCCESS"),
            ("first_close.loop_invariant_base.1", "SUCCESS"),
            ("first_close.loop_invariant_step.1", "SUCCESS"),
            ("assertion failed: seen == changes.len()", "SUCCESS"),
            (
                "assertion failed: min <= i64::from(initial) && i64::from(initial) <= max",
                "SUCCESS",
            ),
            (
                "assertion failed: min <= sample && sample <= max",
                "SUCCESS",
            ),
            ("assertion failed: bounds == (min, max)", "SUCCESS"),
            ("assertion failed: -86400 < min && max < 86400", "SUCCESS"),
            ("assertion failed: pairs == changes.len()", "SUCCESS"),
            ("assertion failed: delta <= 0", "SUCCESS"),
            ("assertion failed: 0 < delta && delta < 172800", "SUCCESS"),
            (
                "assertion failed: changes[pairs - 1].at.0 == first",
                "SUCCESS",
            ),
            ("assertion failed: spaced", "SUCCESS"),
            ("assertion failed: earlier", "SUCCESS"),
            ("last entry is minimum", "SATISFIED"),
            ("last entry is maximum", "SATISFIED"),
            ("invalid final offset", "SATISFIED"),
            ("duplicate transition", "SATISFIED"),
            ("one second short", "SATISFIED"),
            ("accepted empty table", "SATISFIED"),
            ("accepted last pair", "SATISFIED"),
            ("full constructor input", "SATISFIED"),
            ("size precedes identity", "SATISFIED"),
            ("result.unwrap_err() == Error::InputLimit", "SUCCESS"),
            (
                r#"result.unwrap_err() == Error::Invalid(Reason::ZoneIdentity)"#,
                "SUCCESS",
            ),
            (
                r#"result.unwrap_err() == Error::Unsupported(Reason::ZoneOffset)"#,
                "SUCCESS",
            ),
        ],
    );
}

/// The functions that the stubs of validated_offsets replace.
#[test]
#[ignore = "requires Kani 0.68.0"]
fn validation_steps() {
    check(
        "occura_loop",
        "loop-contracts",
        "widen_domain",
        &[("widen(range, offset) == widened", "SUCCESS")],
    );
    check(
        "occura_loop",
        "loop-contracts",
        "apart_domain",
        &[
            ("apart(first, second) == two_days", "SUCCESS"),
            ("equal", "SATISFIED"),
            ("two days", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn query_windows() {
    check(
        "occura_partition",
        "stubbing",
        "query_windows",
        &[
            ("previous == -1", "SUCCESS"),
            (r#"error == Error::Invalid(Reason::Cursor)"#, "SUCCESS"),
            (
                r#"error == Error::Invalid(Reason::RangeOrPageSize)"#,
                "SUCCESS",
            ),
            ("error == Error::InputLimit", "SUCCESS"),
            ("error == Error::BudgetExceeded", "SUCCESS"),
            ("LO.load(Relaxed) == -1", "SUCCESS"),
            ("LO.load(Relaxed) == lower", "SUCCESS"),
            ("HI.load(Relaxed) == end.0", "SUCCESS"),
            ("CAP.load(Relaxed) == limits.items + 1", "SUCCESS"),
            ("WORK.load(Relaxed) == limits.work", "SUCCESS"),
            ("resume at final tick", "SATISFIED"),
            ("ranked empty suffix", "SATISFIED"),
            ("rule-free empty range", "SATISFIED"),
            ("largest page", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn query_points() {
    check(
        "occura_partition",
        "stubbing",
        "query_points",
        &[
            ("previous == -1", "SUCCESS"),
            ("p.next(t, work) == Ok(Next::KnownEmpty)", "SUCCESS"),
            ("p.next(t, work) == Err(Error::BudgetExceeded)", "SUCCESS"),
            (
                "p.matches(t, work) == Err(Error::BudgetExceeded)",
                "SUCCESS",
            ),
            ("LO.load(Relaxed) == t.0 + 1", "SUCCESS"),
            ("HI.load(Relaxed) == 315537897600", "SUCCESS"),
            ("LO.load(Relaxed) == t.0\"", "SUCCESS"),
            ("HI.load(Relaxed) == t.0 + 1", "SUCCESS"),
            ("CAP.load(Relaxed) == 1", "SUCCESS"),
            ("WORK.load(Relaxed) == work", "SUCCESS"),
            ("strict next at upper edge", "SATISFIED"),
            ("match at lower edge", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn ranked_period() {
    let harnesses = [
        "grid_secondly",
        "grid_minutely",
        "grid_hourly",
        "grid_daily",
        "grid_weekly",
    ];
    each(&harnesses, |harness| {
        check(
            "occura_partition",
            "stubbing",
            harness,
            &[
                ("grid.fixed() && rule.plain()", "SUCCESS"),
                ("grid.width == width", "SUCCESS"),
                ("grid.stride == stride", "SUCCESS"),
                ("grid.base == expected", "SUCCESS"),
                ("maximum inputs", "SATISFIED"),
                ("first day Tuesday start", "SATISFIED"),
            ],
        );
    });
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn fixed_period_edges() {
    check(
        "occura_partition",
        "stubbing",
        "fixed_period_edges",
        &[
            ("result.is_some() ==", "SUCCESS"),
            ("i128::from(p.start) ==", "SUCCESS"),
            ("i128::from(p.end) ==", "SUCCESS"),
            ("p.start < p.end", "SUCCESS"),
            ("clipped start", "SATISFIED"),
            ("clipped end", "SATISFIED"),
            ("distant rank", "SATISFIED"),
            ("offset beyond era", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn collector_page() {
    verify(
        collector("collector_page"),
        &[
            ("result == Err(Error::BudgetExceeded)", "SUCCESS"),
            ("page.items.0 == first", "SUCCESS"),
            ("page.items.1 ==", "SUCCESS"),
            ("page.more ==", "SUCCESS"),
            ("unfunded pair", "SATISFIED"),
            ("trim pair", "SATISFIED"),
            ("resume between images", "SATISFIED"),
            ("resumed lookahead", "SATISFIED"),
            ("full final page", "SATISFIED"),
            ("exclusive late image", "SATISFIED"),
            ("empty resumed window", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn collector_until() {
    verify(
        collector("collector_until"),
        &[
            ("next == expected", "SUCCESS"),
            ("first image inclusive", "SATISFIED"),
            ("second image inclusive", "SATISFIED"),
            ("split pair retains addition", "SATISFIED"),
            ("only explicit debit", "SATISFIED"),
            ("past explicit date", "SATISFIED"),
            ("rule debit required", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn collector_gap() {
    verify(
        collector("collector_gap"),
        &[
            ("actual == expected", "SUCCESS"),
            ("skip preserves quota", "SATISFIED"),
            ("gap hidden at equality", "SATISFIED"),
            ("budget before missing time", "SATISFIED"),
            ("funded missing time", "SATISFIED"),
            ("backward displacement", "SATISFIED"),
            ("shift to later instant", "SATISFIED"),
            ("snap to transition", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn collector_points() {
    verify(
        collector("collector_points"),
        &[
            ("answer == expected", "SUCCESS"),
            ("membership == expected.map", "SUCCESS"),
            ("match after exclusion", "SATISFIED"),
            ("match underfunded", "SATISFIED"),
            ("second tick", "SATISFIED"),
            ("duplicate cutoff", "SATISFIED"),
            ("excluded then displaced", "SATISFIED"),
            ("count before clipping", "SATISFIED"),
            ("one debit short", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn collector_fold() {
    verify(
        collector("collector_fold"),
        &[
            ("successor == expected", "SUCCESS"),
            ("interleaved replacement", "SATISFIED"),
            ("one group both hits", "SATISFIED"),
            ("later fold image", "SATISFIED"),
            ("hidden groups debit", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn collector_ranked() {
    verify(
        collector("collector_ranked"),
        &[
            ("answer == expected", "SUCCESS"),
            ("before seed", "SATISFIED"),
            ("distant retry", "SATISFIED"),
            ("retry underfunded", "SATISFIED"),
            ("last counted excluded", "SATISFIED"),
            ("last civil excluded", "SATISFIED"),
            ("past count", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn collector_civil() {
    verify(
        collector("collector_civil"),
        &[
            ("next == expected", "SUCCESS"),
            ("civil stop before rejection", "SATISFIED"),
            ("budget before rejection", "SATISFIED"),
            ("civil fold error", "SATISFIED"),
            ("civil gap error", "SATISFIED"),
            ("civil later image", "SATISFIED"),
            ("boundary behind cursor", "SATISFIED"),
        ],
    );
}

fn collector(harness: &str) -> Option<Run> {
    let _lock = artifact_lock();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    // Standalone Kani places artifacts beside its input.
    let out = root.join("target/collector");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::copy(root.join("collector.rs"), out.join("collector.rs")).unwrap();
    std::fs::copy(
        root.join("../src/recurrence/query_set.rs"),
        out.join("collections.rs"),
    )
    .unwrap();
    if matches!(
        harness,
        "collector_ranked"
            | "collector_civil"
            | "ranked_suffix_page"
            | "gap_collision"
            | "daily_fold_pair"
            | "daily_gap_skip"
    ) {
        // Copy the complete Period, Grid, first_index and Grid impl verbatim.
        let source = std::fs::read_to_string(root.join("../src/recurrence/period.rs")).unwrap();
        let types = source
            .find("#[derive(Clone, Copy)]\npub(super) struct Period")
            .unwrap();
        let months = source.find("fn month(day:").unwrap();
        let rank = source.find("fn first_index(").unwrap();
        let fields = source.find("#[derive(Clone, Copy)]\nenum Field").unwrap();
        std::fs::write(
            out.join("grid.rs"),
            format!("{}{}", &source[types..months], &source[rank..fields]),
        )
        .unwrap();
    }
    for file in ["zone.rs", "resolution.rs", "reason.rs"] {
        std::fs::copy(
            root.parent().unwrap().join("src/recurrence").join(file),
            out.join(file),
        )
        .unwrap();
    }
    let mut command = tool("kani");
    command
        .current_dir(out)
        .env(
            "OCCURA_QUERY",
            root.parent().unwrap().join("src/recurrence/query.rs"),
        )
        .env(
            "RUSTFLAGS",
            if matches!(harness, "daily_fold_pair" | "daily_gap_skip") {
                "--edition=2021 --cfg collector_ranked_model --cfg collector_page_model --cfg collector_daily_clock"
            } else if matches!(harness, "ranked_suffix_page" | "gap_collision") {
                "--edition=2021 --cfg collector_ranked_model --cfg collector_page_model"
            } else if matches!(harness, "collector_ranked" | "collector_civil") {
                "--edition=2021 --cfg collector_ranked_model"
            } else if harness == "explicit_retry_pages" {
                "--edition=2021 --cfg collector_explicit_model --cfg collector_page_model"
            } else if matches!(harness, "compile_explicit" | "compile_fold") {
                "--edition=2021 --cfg collector_explicit_model"
            } else if matches!(harness, "collector_page" | "zoned_page_error") {
                "--edition=2021 --cfg collector_page_model"
            } else {
                "--edition=2021"
            },
        )
        .args([
            "collector.rs",
            "--harness",
            harness,
            "--solver",
            if matches!(
                harness,
                "collector_points"
                    | "collector_civil"
                    | "compile_explicit"
                    | "compile_fold"
                    | "zoned_page_error"
                    | "daily_fold_pair"
                    | "daily_gap_skip"
                    | "gap_collision"
            ) {
                "cadical"
            } else {
                "minisat"
            },
        ])
        .args(TIMEOUT)
        .args(["--cbmc-args", "--slice-formula", "--object-bits", "12"]);
    run(harness, &mut command)
}

fn artifact_lock() -> std::fs::File {
    // Kani rewrites intermediate GOTO files in place. Serialize even
    // separate test processes sharing this workspace.
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("target");
    std::fs::create_dir_all(&directory).unwrap();
    let lock = std::fs::File::options()
        .create(true)
        .append(true)
        .open(directory.join("kani.lock"))
        .unwrap();
    lock.lock().expect("lock Kani artifacts");
    lock
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn secondly_built() {
    let parts: [(&str, &[&str]); 5] = [
        (
            "secondly_built_shape",
            &[
                "product.days.len() == 1",
                "product.positions.is_empty()",
                "product.size == 1",
            ],
        ),
        ("secondly_built_day", &["product.days[0] == t / DAY"]),
        (
            "secondly_built_hour",
            &["product.hours, Field::One(v) if i64::from(v) == t / 3600 % 24"],
        ),
        (
            "secondly_built_minute",
            &["product.minutes, Field::One(v) if i64::from(v) == t / 60 % 60"],
        ),
        (
            "secondly_built_second",
            &["product.seconds, Field::One(v) if i64::from(v) == t % 60"],
        ),
    ];
    each(&parts.map(|(harness, _)| harness), |harness| {
        let (_, asserted) = parts.iter().find(|(name, _)| *name == harness).unwrap();
        let mut checks: Vec<_> = asserted.iter().map(|text| (*text, "SUCCESS")).collect();
        checks.push(("earliest tick", "SATISFIED"));
        checks.push(("latest tick", "SATISFIED"));
        check("occura_partition", "stubbing", harness, &checks);
    });
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn singleton_iteration() {
    check(
        "occura_partition",
        "stubbing",
        "singleton_iteration",
        &[
            ("hits.next() == Some(expected)", "SUCCESS"),
            ("hits.next().is_none()", "SUCCESS"),
            ("(0..END).contains", "SUCCESS"),
            ("first civil second", "SATISFIED"),
            ("last civil second", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn plain_date_selection() {
    check(
        "occura_partition",
        "stubbing",
        "plain_date_selection",
        &[
            ("r.selects(a, b) == expected", "SUCCESS"),
            ("full span", "SATISFIED"),
            ("different weekday", "SATISFIED"),
            ("month changes", "SATISFIED"),
            ("year requires month", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn subday_product() {
    check(
        "occura_partition",
        "stubbing",
        "subday_product",
        &[
            ("hits.next() == Some(expected)", "SUCCESS"),
            ("hits.next().is_none()", "SUCCESS"),
            ("current second", "SATISFIED"),
            ("seed second", "SATISFIED"),
            ("seed minute", "SATISFIED"),
            ("seed hour", "SATISFIED"),
        ],
    );
}

fn check(cfg: &str, feature: &str, harness: &str, checks: &[(&str, &str)]) {
    let _lock = artifact_lock();
    let mut command = tool("cargo");
    command
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())
        .env("RUSTFLAGS", format!("--cfg {cfg}"))
        .args(["kani"])
        .args(if feature == "loop-contracts" {
            &["-Z", "stubbing"][..]
        } else {
            &[][..]
        })
        .args([
            "-Z",
            feature,
            "--harness",
            harness,
            "--solver",
            if matches!(
                harness,
                "validated_offsets"
                    | "query_points"
                    | "query_windows"
                    | "calendar_grid_seek_month"
                    | "calendar_grid_seek_year"
            ) {
                "minisat"
            } else {
                "cadical"
            },
        ])
        .args(TIMEOUT)
        .args(["--cbmc-args", "--slice-formula"])
        .args(
            if matches!(harness, "product_field_decode" | "calendar_day_arguments")
                || harness.starts_with("product_clock_")
            {
                &[
                    "--bitwuzla",
                    "--external-smt2-solver",
                    "z3",
                    "--object-bits",
                    "12",
                ][..]
            } else if ["page_between_", "page_resume_", "ranked_next_"]
                .iter()
                .any(|family| harness.starts_with(family))
            {
                &["--object-bits", "14"][..]
            } else if matches!(
                harness,
                "secondly_built_shape"
                    | "secondly_built_day"
                    | "secondly_built_hour"
                    | "secondly_built_minute"
                    | "secondly_built_second"
                    | "product_presence"
                    | "product_block"
                    | "month_intersection"
                    | "selector_token"
                    | "weekday_token"
                    | "year_ordinal_scope"
                    | "subday_product"
                    | "collector_filtered"
                    | "collector_dispatch"
                    | "collector_minute"
                    | "matches_minute"
                    | "matches_offset_seed_all"
                    | "matches_offset_seed_last"
                    | "page_minute"
                    | "page_conversion_success"
                    | "point_outcomes"
                    | "matches_filtered"
                    | "compile_filtered"
                    | "compile_minute"
                    | "rule_bind"
                    | "product_projection"
                    | "civil_product"
                    | "civil_compile"
            ) {
                &["--object-bits", "12"][..]
            } else {
                &["--arrays-uf-always", "--object-bits", "9"][..]
            },
        )
        // Equality of singleton i64 date lists can compare eight bytes.
        .args(
            if matches!(harness, "compile_filtered" | "compile_minute")
                || harness.starts_with("page_between_")
                || harness.starts_with("page_resume_")
            {
                &["--unwindset", "memcmp.0:9"][..]
            } else {
                &[][..]
            },
        );
    verify(run(harness, &mut command), checks);
}

/// A harness that needs neither a condition nor a solver option.
fn plain(harness: &str, checks: &[(&str, &str)]) {
    let _lock = artifact_lock();
    let mut command = tool("cargo");
    command
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())
        .env_remove("RUSTFLAGS")
        .args(["kani", "-Z", "stubbing", "--harness", harness])
        .args(TIMEOUT);
    verify(run(harness, &mut command), checks);
}

/// Check every harness, also after one fails.
fn each(harnesses: &[&str], check: impl Fn(&str)) {
    let failed: Vec<_> = harnesses
        .iter()
        .filter(|harness| {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| check(harness))).is_err()
        })
        .collect();
    assert!(failed.is_empty(), "failed: {failed:?}");
}

/// A command that may use the memory that is free now, less one GiB. Without the
/// limit, a solver that needs more stops the machine of a workflow job, and the
/// log does not name the harness.
fn tool(program: &str) -> Command {
    let free = std::fs::read_to_string("/proc/meminfo")
        .ok()
        .and_then(|text| {
            let line = text.lines().find(|l| l.starts_with("MemAvailable:"))?;
            line.split_whitespace().nth(1)?.parse::<u64>().ok()
        });
    let Some(free) = free else {
        return Command::new(program);
    };
    let kib = free.saturating_sub(1 << 20).to_string();
    let mut command = Command::new("sh");
    command.args(["-c", r#"ulimit -v "$0" && exec "$@""#, &kib, program]);
    command
}

/// Why Kani did not succeed. Without a verdict, the harness showed nothing.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Failure {
    Check,
    NoVerdict(Option<Cause>),
}

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Failure::Check => f.write_str("a check failed"),
            Failure::NoVerdict(None) => f.write_str("no verdict"),
            Failure::NoVerdict(Some(cause)) => write!(f, "no verdict, {cause}"),
        }
    }
}

fn failure(log: &str) -> Failure {
    if log.contains("Status: FAILURE") {
        Failure::Check
    } else {
        Failure::NoVerdict(limit(log).map(|(cause, _)| cause))
    }
}

/// The limit that stopped CBMC, with the line of the log that shows it. The
/// compiler's limits do not count: Kani prints a verdict only after CBMC ran.
/// CBMC reports a lack of memory in several ways, and one of them can be cut
/// off after "ran out".
fn limit(log: &str) -> Option<(Cause, &str)> {
    if !log.contains("VERIFICATION:- FAILED") {
        return None;
    }
    let find = |cause, texts: &[&str]| {
        log.lines()
            .find(|line| {
                let line = line.to_lowercase();
                texts.iter().any(|text| line.contains(text))
            })
            .map(|line| (cause, line.trim()))
    };
    find(
        Cause::Memory,
        &["out of memory", "solver ran out", "bad_alloc"],
    )
    .or_else(|| find(Cause::Time, &["cbmc timed out"]))
}

/// With room for a further value in the set, an enum around it keeps its
/// variant there. `Retained` does. Kani then checks the cases that a harness
/// cannot reach too, and the page harnesses run out of memory.
#[test]
fn the_set_model_lends_no_value_to_an_enum() {
    type Model = query_set::BTreeSet<i64>;
    assert!(size_of::<Option<Model>>() > size_of::<Model>());
}

/// Every sequence of five changes to at most two of the values 0 to 3.
#[test]
fn the_set_model_behaves_as_the_real_set() {
    type Model = query_set::BTreeSet<i64>;
    let same = |model: &Model, real: &BTreeSet<i64>| {
        assert!(model.iter().eq(real));
        assert!(model.iter().rev().eq(real.iter().rev()));
        assert!(model.clone().into_iter().eq(real.clone()));
        assert_eq!(model.first(), real.first());
        assert_eq!(model.last(), real.last());
        assert_eq!(model.len(), real.len());
        assert_eq!(model.is_empty(), real.is_empty());
        for t in 0..4 {
            assert_eq!(model.contains(&t), real.contains(&t));
            for end in t..=4 {
                assert!(model.range(t..end).eq(real.range(t..end)));
            }
        }
    };
    let mut states = vec![(Model::new(), BTreeSet::new())];
    let mut full = 0;
    for _ in 0..5 {
        let mut next = Vec::new();
        for (model, real) in &states {
            for change in 0..4 + 1 + 16 {
                let (mut model, mut real) = (model.clone(), real.clone());
                match change {
                    t @ 0..4 => {
                        if real.len() == 2 && !real.contains(&t) {
                            full += 1;
                            let insert = std::panic::AssertUnwindSafe(|| model.insert(t));
                            assert!(std::panic::catch_unwind(insert).is_err());
                            continue;
                        }
                        model.insert(t);
                        real.insert(t);
                    }
                    4 => assert_eq!(model.pop_last(), real.pop_last()),
                    mask => {
                        model.retain(|t| (mask - 5) >> t & 1 == 1);
                        real.retain(|t| (mask - 5) >> t & 1 == 1);
                    }
                }
                same(&model, &real);
                // What an entry held before it was removed does not matter.
                for (other, set) in &states {
                    assert_eq!(model == *other, real == *set);
                }
                next.push((model, real));
            }
        }
        // One state for each set and each value of the unused entries.
        next.sort_by_key(|(model, _)| format!("{model:?}"));
        next.dedup_by_key(|(model, _)| format!("{model:?}"));
        states = next;
    }
    assert!(full > 0);
}

#[test]
fn causes_are_told_apart() {
    for (log, expected) in [
        ("Check 1: a\n - Status: FAILURE", "a check failed"),
        (
            "Check 1: a\n - Status: FAILURE\nOut of memory\nVERIFICATION:- FAILED",
            "a check failed",
        ),
        (
            "Out of memory\nCBMC failed with status 6\nVERIFICATION:- FAILED",
            "no verdict, out of memory",
        ),
        (
            "Solver ran out of memory during propositional reduction.\n\
             Check 1: a\n - Status: ERROR\nVERIFICATION:- FAILED",
            "no verdict, out of memory",
        ),
        (
            "Solver ran out \nTry reducing th\n\
             Check 1: a\n - Status: ERROR\nVERIFICATION:- FAILED",
            "no verdict, out of memory",
        ),
        (
            "SAT checker ran out of memory\nVERIFICATION:- FAILED",
            "no verdict, out of memory",
        ),
        (
            "CBMC failed\nVERIFICATION:- FAILED\nCBMC timed out. You may",
            "no verdict, out of time",
        ),
        (
            "CBMC failed with status 139\nVERIFICATION:- FAILED",
            "no verdict",
        ),
        ("error: could not compile", "no verdict"),
        (
            "rustc: out of memory\nerror: could not compile",
            "no verdict",
        ),
    ] {
        assert_eq!(failure(log).to_string(), expected, "{log}");
    }
    let log = "a\n Solver ran out \nTry reducing th\nVERIFICATION:- FAILED";
    assert_eq!(limit(log), Some((Cause::Memory, "Solver ran out")));
}

/// A finished run of one harness.
struct Run {
    harness: String,
    output: Output,
}

/// Run one harness and print its time and result, or nothing if another shard has it.
fn run(harness: &str, command: &mut Command) -> Option<Run> {
    if let Ok(shard) = std::env::var("OCCURA_KANI_SHARD") {
        if !in_shard(harness, &shard) {
            return None;
        }
    }
    let start = Instant::now();
    let output = command.output().expect("run Kani");
    let result = if output.status.success() {
        "verified".to_string()
    } else {
        failure(&text(&output)).to_string()
    };
    eprintln!(
        "kani {harness}: {:.1} s, {result}",
        start.elapsed().as_secs_f64()
    );
    if !output.status.success() {
        if let Some((_, line)) = limit(&text(&output)) {
            eprintln!("  from: {line}");
        }
    }
    Some(Run {
        harness: harness.to_string(),
        output,
    })
}

/// Whether shard `K/N`, with K from 0, runs the harness. The name decides, so
/// a new harness joins a shard by itself.
fn in_shard(harness: &str, shard: &str) -> bool {
    let (index, count) = shard
        .split_once('/')
        .and_then(|(k, n)| Some((k.parse::<u32>().ok()?, n.parse::<u32>().ok()?)))
        .filter(|(k, n)| k < n)
        .unwrap_or_else(|| panic!("OCCURA_KANI_SHARD is {shard:?}, not K/N with K < N"));
    // FNV-1a
    let hash = harness.bytes().fold(0x811c_9dc5, |h: u32, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    });
    hash % count == index
}

#[test]
fn each_harness_is_in_one_shard() {
    for harness in ["unix_public", "product_clock_hms", "collector_page"] {
        for count in 1..=20 {
            let shards = (0..count).filter(|k| in_shard(harness, &format!("{k}/{count}")));
            assert_eq!(shards.count(), 1, "{harness} of {count}");
        }
    }
}

fn text(output: &Output) -> String {
    format!(
        "{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    )
}

fn verify(run: Option<Run>, checks: &[(&str, &str)]) {
    let Some(Run { harness, output }) = run else {
        return;
    };
    let entry = UNPROVED.iter().find(|e| e.harness == harness);
    match judge(entry, output.status.success(), &text(&output), checks) {
        Ok(None) => {}
        Ok(Some(note)) => eprintln!("kani {harness}: {note}"),
        Err(error) => panic!("{error}"),
    }
}

/// Whether the result of a harness is the expected one: success, or for a
/// harness in the list, no verdict for the listed cause. The note says so.
fn judge(
    entry: Option<&Unproved>,
    success: bool,
    log: &str,
    checks: &[(&str, &str)],
) -> Result<Option<String>, String> {
    if !success {
        let failure = failure(log);
        return match entry {
            Some(e) if failure == Failure::NoVerdict(Some(e.cause)) => Ok(Some(e.status())),
            Some(e) => Err(format!(
                "{log}\n{failure}, but design/unproved.rs lists it as {}",
                e.cause
            )),
            None => Err(format!("{log}\n{failure}")),
        };
    }
    if !log.contains("Complete - 1 successfully verified harnesses, 0 failures, 1 total.") {
        return Err(log.to_string());
    }
    for &(marker, status) in checks {
        let expected = format!("Status: {status}");
        if !log
            .split("\nCheck ")
            .any(|block| block.contains(marker) && block.contains(&expected))
        {
            return Err(format!("missing {status} for {marker}\n{log}"));
        }
    }
    match entry {
        Some(e) => Err(format!(
            "verified: remove {} from design/unproved.rs and see #{}",
            e.harness, e.issue
        )),
        None => Ok(None),
    }
}

#[test]
fn an_unproved_harness_may_only_have_its_listed_cause() {
    const PASS: &str = "\nCheck 1: a\n - Status: SUCCESS\n\
        Complete - 1 successfully verified harnesses, 0 failures, 1 total.";
    const MEMORY: &str = "Out of memory\nCBMC failed with status 6\nVERIFICATION:- FAILED";
    const TIME: &str = "CBMC failed\nVERIFICATION:- FAILED\nCBMC timed out. You may";
    let checks = [("a", "SUCCESS")];
    let listed = |cause| Unproved {
        harness: "h",
        issue: 9,
        cause,
        defect: (cause == Cause::Time).then_some("a low bound"),
    };
    let (memory, time) = (listed(Cause::Memory), listed(Cause::Time));
    let fails = |entry, success, log, checks: &[_], expected: &str| {
        let error = judge(entry, success, log, checks).expect_err(log);
        assert!(
            error.ends_with(expected) || error.starts_with(expected),
            "{error}"
        );
    };

    let note = Ok(Some("not proved (#9)".to_string()));
    assert_eq!(judge(Some(&memory), false, MEMORY, &checks), note);
    let note = Ok(Some(
        "not proved (#9), known defect: a low bound".to_string(),
    ));
    assert_eq!(judge(Some(&time), false, TIME, &checks), note);
    assert_eq!(judge(None, true, PASS, &checks), Ok(None));

    let other = "but design/unproved.rs lists it as out of memory";
    for (log, cause) in [
        ("Check 1: a\n - Status: FAILURE", "a check failed"),
        (TIME, "no verdict, out of time"),
        ("error: could not compile", "no verdict"),
        (
            "CBMC failed with status 139\nVERIFICATION:- FAILED",
            "no verdict",
        ),
    ] {
        fails(
            Some(&memory),
            false,
            log,
            &checks,
            &format!("{cause}, {other}"),
        );
        fails(None, false, log, &checks, cause);
    }
    fails(
        Some(&time),
        false,
        MEMORY,
        &checks,
        "no verdict, out of memory, but design/unproved.rs lists it as out of time",
    );
    fails(None, false, MEMORY, &checks, "no verdict, out of memory");
    fails(
        Some(&memory),
        true,
        PASS,
        &checks,
        "verified: remove h from design/unproved.rs and see #9",
    );
    for entry in [None, Some(&memory)] {
        let missing = [("a", "SATISFIED")];
        fails(entry, true, PASS, &missing, "missing SATISFIED for a");
        fails(entry, true, "", &checks, "");
    }
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn collector_filtered() {
    check_filtered("collector_filtered");
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn collector_minute() {
    check_filtered("collector_minute");
}

fn check_filtered(harness: &str) {
    check(
        "occura_small_set",
        "stubbing",
        harness,
        &[
            ("answer == expected", "SUCCESS"),
            ("filtered hit", "SATISFIED"),
            ("excluded fallback", "SATISFIED"),
            ("excluded exhaustion", "SATISFIED"),
            ("one short", "SATISFIED"),
            ("seed exhausts", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn compile_explicit() {
    verify(
        collector("compile_explicit"),
        &[
            ("answer == expected", "SUCCESS"),
            ("fully cancelled", "SATISFIED"),
            ("surviving maximum", "SATISFIED"),
            ("addition wins", "SATISFIED"),
            ("empty suffix", "SATISFIED"),
            ("duplicate unfunded", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn compile_fold() {
    verify(
        collector("compile_fold"),
        &[
            ("answer == expected", "SUCCESS"),
            ("both cancelled", "SATISFIED"),
            ("first image", "SATISFIED"),
            ("strict second image", "SATISFIED"),
            ("past both", "SATISFIED"),
            ("later unfunded", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn civil_product() {
    check(
        "occura_small_set",
        "stubbing",
        "civil_product",
        &[
            ("answer == expected", "SUCCESS"),
            ("compiled fold", "SATISFIED"),
            ("compiled boundary", "SATISFIED"),
            ("compiled fold error", "SATISFIED"),
            ("compiled gap error", "SATISFIED"),
            ("compiled addition", "SATISFIED"),
            ("compiled shortfall", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn civil_compile() {
    check(
        "occura_small_set",
        "stubbing",
        "civil_compile",
        &[
            ("same(&schedule, &plan.schedule)", "SUCCESS"),
            ("same_snapshot(plan.zone.as_ref().unwrap())", "SUCCESS"),
            ("policy == plan.policy", "SUCCESS"),
            ("extra == plan.extra", "SUCCESS"),
            ("removed == plan.removed", "SUCCESS"),
            ("fold plan", "SATISFIED"),
            ("gap plan", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn compile_filtered() {
    check_compile_filtered("compile_filtered");
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn compile_minute() {
    check_compile_filtered("compile_minute");
}

fn check_compile_filtered(harness: &str) {
    check(
        "occura_small_set",
        "stubbing",
        harness,
        &[
            ("assertion failed: rejected", "SUCCESS"),
            ("assertion failed: valid", "SUCCESS"),
            ("same(&checked, &s)", "SUCCESS"),
            ("unsynchronized start", "SATISFIED"),
            ("same(&schedule, &plan.schedule)", "SUCCESS"),
            ("zone.is_none() && plan.zone.is_none()", "SUCCESS"),
            ("policy == plan.policy", "SUCCESS"),
            ("extra == plan.extra", "SUCCESS"),
            ("removed == plan.removed", "SUCCESS"),
            ("filtered both sets", "SATISFIED"),
            ("filtered empty sets", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn matches_minute() {
    check_point("matches_minute");
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn matches_filtered() {
    check_point("matches_filtered");
}

fn check_point(harness: &str) {
    check(
        "occura_small_set",
        "stubbing",
        harness,
        &[
            ("answer == expected", "SUCCESS"),
            ("outside addition", "SATISFIED"),
            ("removed point", "SATISFIED"),
            ("point short", "SATISFIED"),
            ("past count", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn page_minute() {
    check_page("page_minute");
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn page_filtered() {
    each(
        &[
            "page_between_1_plain",
            "page_between_1_add",
            "page_between_1_exclude",
            "page_between_1_both",
            "page_between_2_plain",
            "page_between_2_add",
            "page_between_2_exclude",
            "page_between_2_both",
            "page_resume_1_plain",
            "page_resume_1_add",
            "page_resume_1_exclude",
            "page_resume_1_both",
            "page_resume_2_plain",
            "page_resume_2_add",
            "page_resume_2_exclude",
            "page_resume_2_both",
        ],
        |harness| {
            // The name gives the fixed values. Each witness belongs to the
            // parts that can reach it.
            let two = harness.contains("_2");
            let resume = harness.starts_with("page_resume");
            let exclude = harness.ends_with("_exclude") || harness.ends_with("_both");
            let add = harness.ends_with("_add") || harness.ends_with("_both");
            let mut checks = PAGE.to_vec();
            for (reached, witness) in [
                (!resume && two && !exclude && add, "lookahead cursor"),
                (resume && two && !exclude && add, "resumed addition"),
                (!resume && two && exclude && !add, "empty page"),
                (resume && two && add, "resume short"),
            ] {
                if reached {
                    checks.push((witness, "SATISFIED"));
                }
            }
            check("occura_small_set", "stubbing", harness, &checks);
        },
    );
}

const PAGE: [(&str, &str); 4] = [
    ("matches!(result, Err(Error::BudgetExceeded))", "SUCCESS"),
    ("page.items.len()", "SUCCESS"),
    ("page.items.first()", "SUCCESS"),
    ("page.more == cursor", "SUCCESS"),
];

fn check_page(harness: &str) {
    let mut checks = PAGE.to_vec();
    checks.extend(
        [
            "lookahead cursor",
            "resumed addition",
            "empty page",
            "resume short",
        ]
        .map(|witness| (witness, "SATISFIED")),
    );
    check("occura_small_set", "stubbing", harness, &checks);
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn explicit_retry_pages() {
    verify(
        collector("explicit_retry_pages"),
        &[
            ("matches!(short, Err(Error::BudgetExceeded))", "SUCCESS"),
            ("first.items.0", "SUCCESS"),
            ("cursor == Instant(a)", "SUCCESS"),
            ("matches!(retry, Err(Error::BudgetExceeded))", "SUCCESS"),
            ("last.items.0", "SUCCESS"),
            ("last.more.is_none()", "SUCCESS"),
            ("wide retry", "SATISFIED"),
            ("adjacent retry", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn ranked_suffix_page() {
    verify(
        collector("ranked_suffix_page"),
        &[
            ("matches!(result, Err(Error::BudgetExceeded))", "SUCCESS"),
            ("page.items.0 == Some(Instant(first))", "SUCCESS"),
            ("page.items.1 == second", "SUCCESS"),
            ("page.more == cursor", "SUCCESS"),
            ("unfunded suffix", "SATISFIED"),
            ("unfunded last", "SATISFIED"),
            ("distant cursor", "SATISFIED"),
            ("explicit only", "SATISFIED"),
            ("both dates", "SATISFIED"),
            (
                "matches!(retry(1, 0), Err(Error::BudgetExceeded))",
                "SUCCESS",
            ),
            ("suffix.items.0 == Some(Instant(add))", "SUCCESS"),
            ("suffix.items.1.is_none()", "SUCCESS"),
            ("suffix.more.is_none()", "SUCCESS"),
            ("last window retry", "SATISFIED"),
            ("adjacent suffix retry", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn zoned_page_error() {
    verify(
        collector("zoned_page_error"),
        &[
            ("matches!(result, Err(Error::BudgetExceeded))", "SUCCESS"),
            ("page.items.0 == Some(first)", "SUCCESS"),
            ("page.more == Some(first)", "SUCCESS"),
            ("matches!(result, Err(Error::RepeatedTime))", "SUCCESS"),
            ("matches!(result, Err(Error::MissingTime))", "SUCCESS"),
            ("short resume", "SATISFIED"),
            ("early cutoff", "SATISFIED"),
            ("resumed fold", "SATISFIED"),
            ("wide gap page", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn daily_fold_pair() {
    verify(
        collector("daily_fold_pair"),
        &[
            ("matches!(answer, Err(Error::BudgetExceeded))", "SUCCESS"),
            ("page.items.0 == Some(hit)", "SUCCESS"),
            ("page.more == more", "SUCCESS"),
            ("extra midnight debit", "SATISFIED"),
            ("exact midnight cutoff", "SATISFIED"),
            ("second group lookahead", "SATISFIED"),
            ("last image", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn daily_gap_skip() {
    verify(
        collector("daily_gap_skip"),
        &[
            ("matches!(result, Err(Error::BudgetExceeded))", "SUCCESS"),
            ("page.items.0 == hit", "SUCCESS"),
            ("page.more == more", "SUCCESS"),
            ("gap shortfall", "SATISFIED"),
            ("after skipped day", "SATISFIED"),
            ("gap lookahead", "SATISFIED"),
            ("count already spent", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn gap_collision() {
    verify(
        collector("gap_collision"),
        &[
            ("plan.removed.contains(&seed)", "SUCCESS"),
            ("plan.removed.contains(&(seed + d))", "SUCCESS"),
            ("plan.removed.len()", "SUCCESS"),
            ("plan.extra.is_empty()", "SUCCESS"),
            ("matches!(result, Err(Error::BudgetExceeded))", "SUCCESS"),
            ("page.items.0 == hit", "SUCCESS"),
            ("page.more == more", "SUCCESS"),
            ("collision shortfall", "SATISFIED"),
            ("after duplicate", "SATISFIED"),
            ("collision lookahead", "SATISFIED"),
            ("duplicate spent count", "SATISFIED"),
            ("excluded collision", "SATISFIED"),
            ("excluded all", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn rule_shape() {
    let _lock = artifact_lock();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = root.join("target/rule_shape");
    std::fs::create_dir_all(&out).unwrap();
    let source = std::fs::read_to_string(root.join("../src/recurrence/rule.rs")).unwrap();
    let freq = source
        .find("#[derive(Debug, Clone, Copy, PartialEq, Eq)]\npub(super) enum Freq")
        .unwrap();
    let end = source.find("use Freq::*;").unwrap();
    std::fs::write(
        out.join("frequency.rs"),
        format!("mod rule {{ {} }}\nuse rule::Freq;", &source[freq..end]),
    )
    .unwrap();
    let start = source.find("        for p in parts {").unwrap();
    let end = source.find("    // Period alignment").unwrap();
    let (_, checks) = source[start..end].split_once("\n        }\n").unwrap();
    let (body, plain) = checks.split_once("    pub(super) fn plain").unwrap();
    let generated = format!(
        "fn checks(r: RRule<'_>) -> Result<RRule<'_>,Error> {{ let freq = r.freq; {body} impl RRule<'_> {{ fn plain{plain} }}"
    );
    std::fs::write(out.join("checks.rs"), generated).unwrap();
    std::fs::copy(root.join("rule_shape.rs"), out.join("rule_shape.rs")).unwrap();
    copy_reasons(root, &out);
    let mut command = tool("kani");
    command
        .current_dir(out)
        .env("RUSTFLAGS", "--edition=2021")
        .args([
            "rule_shape.rs",
            "--harness",
            "rule_shape",
            "--solver",
            "cadical",
        ])
        .args(TIMEOUT);
    verify(
        run("rule_shape", &mut command),
        &[
            ("r.plain() == !any_by", "SUCCESS"),
            ("accepted == allowed", "SUCCESS"),
            ("position in numbered week", "SATISFIED"),
            ("subdaily year day", "SATISFIED"),
            ("second weekday ordinal", "SATISFIED"),
            ("lone position", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn rule_bind() {
    check(
        "occura_small_set",
        "stubbing",
        "rule_bind",
        &[
            ("accepted == allowed", "SUCCESS"),
            ("date_clocks_ignored ==", "SUCCESS"),
            ("deferred UTC comparison", "SATISFIED"),
            ("retained date position", "SATISFIED"),
            ("lost date selector", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn position_membership() {
    check(
        "occura_small_set",
        "stubbing",
        "position_membership",
        &[
            ("synchronized == expected", "SUCCESS"),
            ("middle rank accepted", "SATISFIED"),
            ("middle rank excluded", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn rank_search() {
    check(
        "occura_rank",
        "loop-contracts",
        "rank_search",
        &[
            ("found == present", "SUCCESS"),
            ("contains.loop_invariant_base.", "SUCCESS"),
            ("contains.loop_invariant_step.", "SUCCESS"),
            ("probes <= 25", "SUCCESS"),
            ("i < self.size", "SUCCESS"),
            ("last annual slot", "SATISFIED"),
            ("internal gap", "SATISFIED"),
            ("empty product", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 and Z3"]
fn product_field_decode() {
    check(
        "occura_small_set",
        "stubbing",
        "product_field_decode",
        &[
            ("remaining == rank / n", "SUCCESS"),
            ("actual == i64::from(data[offset])", "SUCCESS"),
            ("maximum digit", "SATISFIED"),
            ("first digit", "SATISFIED"),
            ("interior digit", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn product_projection() {
    check(
        "occura_small_set",
        "stubbing",
        "product_projection",
        &[
            ("*index == input as usize", "SUCCESS"),
            ("actual == expected", "SUCCESS"),
            ("actual >= 0 && actual < END", "SUCCESS"),
            ("first projection", "SATISFIED"),
            ("last projection", "SATISFIED"),
            ("distinct quotients", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 and Z3"]
fn product_clock_indices() {
    let harnesses = [
        "product_clock_indices",
        "product_clock_hms",
        "product_clock_hm_only",
        "product_clock_hs",
        "product_clock_ms",
        "product_clock_h_only",
        "product_clock_m_only",
        "product_clock_s_only",
    ];
    each(&harnesses, |harness| {
        let mut checks = vec![
            ("index == rank / s", "SUCCESS"),
            ("rank / s / m == index", "SUCCESS"),
            ("index == d", "SUCCESS"),
            ("h_actual == i64::from(hour)", "SUCCESS"),
            ("m_actual == i64::from(minute)", "SUCCESS"),
            ("s_actual == i64::from(second)", "SUCCESS"),
            ("annual endpoint", "SATISFIED"),
            ("singleton origin", "SATISFIED"),
        ];
        if harness == "product_clock_indices" {
            checks.push(("unequal widths", "SATISFIED"));
        }
        check("occura_small_set", "stubbing", harness, &checks);
    });
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn product_interior_decode() {
    check(
        "occura_small_set",
        "stubbing",
        "product_interior_decode",
        &[
            ("remaining == rank / n", "SUCCESS"),
            ("actual == i64::from(data[rank % n])", "SUCCESS"),
            ("maximum digit", "SATISFIED"),
            ("first digit", "SATISFIED"),
            ("interior digit", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn positioned_lookup() {
    let _lock = artifact_lock();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = root.join("target/positioned_lookup");
    std::fs::create_dir_all(&out).unwrap();
    let source = std::fs::read_to_string(root.join("../src/recurrence/period.rs")).unwrap();
    let body = source
        .split_once("pub fn iter(&self) -> impl Iterator<Item = i64> + '_ {")
        .unwrap()
        .1
        .split_once("\n    }")
        .unwrap()
        .0
        .trim();
    let lookup = body
        .strip_prefix("(0..self.size).map(|i| ")
        .unwrap()
        .strip_suffix(')')
        .unwrap();
    std::fs::write(
        out.join("lookup.rs"),
        format!("impl Product<'_> {{ fn lookup(&self,i:usize)->i64 {{ {lookup} }} }}"),
    )
    .unwrap();
    std::fs::copy(
        root.join("positioned_lookup.rs"),
        out.join("positioned_lookup.rs"),
    )
    .unwrap();
    let mut command = tool("kani");
    command
        .current_dir(out)
        .env("RUSTFLAGS", "--edition=2021")
        .args([
            "positioned_lookup.rs",
            "--harness",
            "positioned_lookup",
            "--solver",
            "cadical",
        ])
        .args(TIMEOUT);
    verify(
        run("positioned_lookup", &mut command),
        &[
            ("i < self.full", "SUCCESS"),
            ("actual == expected", "SUCCESS"),
            ("empty selection", "SATISFIED"),
            ("unfiltered last", "SATISFIED"),
            ("last selected", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn product_presence() {
    check(
        "occura_partition",
        "stubbing",
        "product_presence",
        &[
            ("assertion failed: product.is_some() == expected", "SUCCESS"),
            ("position miss retains product", "SATISFIED"),
            ("all clock axes expand", "SATISFIED"),
            ("day rejected", "SATISFIED"),
            ("hour rejected", "SATISFIED"),
            ("minute rejected", "SATISFIED"),
            ("second rejected", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn product_block() {
    check(
        "occura_partition",
        "stubbing",
        "product_block",
        &[
            ("product.size == selected * 24", "SUCCESS"),
            ("product.at(probe) == expected", "SUCCESS"),
            ("all days rejected", "SATISFIED"),
            ("skip middle day", "SATISFIED"),
            ("last clock slot", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn month_intersection() {
    check(
        "occura_partition",
        "stubbing",
        "month_intersection",
        &[
            ("r.selects(a, b) == expected", "SUCCESS"),
            ("leap fifth", "SATISFIED"),
            ("reverse fifth", "SATISFIED"),
            ("weekday veto", "SATISFIED"),
            ("inherited day", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn year_ordinal_scope() {
    check(
        "occura_partition",
        "stubbing",
        "year_ordinal_scope",
        &[
            ("r.selects(b, b) == expected", "SUCCESS"),
            ("last leap day", "SATISFIED"),
            ("reverse annual", "SATISFIED"),
            ("local fifth", "SATISFIED"),
            ("month excludes annual rank", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn date_probes() {
    let _lock = artifact_lock();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = root.join("target/date_probes");
    std::fs::create_dir_all(&out).unwrap();
    let source = include_str!("../src/recurrence/rule.rs");
    let signature = "fn selects(&self, a: Date, b: Date) -> bool {";
    let body = source
        .split_once(signature)
        .unwrap()
        .1
        .split_once("\n    }")
        .unwrap()
        .0;
    std::fs::write(
        out.join("selects.rs"),
        format!("impl Rule {{ {signature}{body} }} }}"),
    )
    .unwrap();
    std::fs::copy(root.join("date_probes.rs"), out.join("date_probes.rs")).unwrap();
    let mut command = tool("kani");
    command
        .current_dir(out)
        .env("RUSTFLAGS", "--edition=2021")
        .args([
            "date_probes.rs",
            "--harness",
            "date_probes",
            "--solver",
            "cadical",
        ])
        .args(TIMEOUT);
    verify(
        run("date_probes", &mut command),
        &[
            ("actual == expected", "SUCCESS"),
            ("last annual probe", "SATISFIED"),
            ("inherited weekday veto", "SATISFIED"),
            ("negative day intersection", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn selector_token() {
    check(
        "occura_partition",
        "stubbing",
        "selector_token",
        &[
            ("actual == expected", "SUCCESS"),
            ("negative limit", "SATISFIED"),
            ("positive week", "SATISFIED"),
            ("unsigned month", "SATISFIED"),
            ("padded ordinal", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn weekday_token() {
    check(
        "occura_partition",
        "stubbing",
        "weekday_token",
        &[
            ("actual == expected", "SUCCESS"),
            ("plain Monday", "SATISFIED"),
            ("reverse Sunday", "SATISFIED"),
            ("signed Thursday", "SATISFIED"),
            ("explicit zero", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn part_assignment() {
    check_parts(
        "part_assignment",
        &[
            ("actual == expected", "SUCCESS"),
            ("initial == defaults", "SUCCESS"),
            ("decoded == requested", "SUCCESS"),
            ("selected == expected_frequency", "SUCCESS"),
            ("frequency last", "SATISFIED"),
            ("missing frequency", "SATISFIED"),
            ("date seconds", "SATISFIED"),
            ("two-byte week start", "SATISFIED"),
            ("valid frequency", "SATISFIED"),
            ("replacement changes state", "SATISFIED"),
            ("frequency already bound", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn part_failure() {
    check_parts(
        "part_failure",
        &[
            ("actual == Some(expected)", "SUCCESS"),
            ("weekday decoder failure", "SATISFIED"),
            ("full list failure", "SATISFIED"),
            ("UTC length failure", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn part_assembly() {
    check_parts(
        "part_assembly",
        &[
            ("actual == expected", "SUCCESS"),
            ("complete prefix", "SATISFIED"),
            ("no frequency", "SATISFIED"),
            ("frequency only", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn part_duplicate() {
    check_parts(
        "part_duplicate",
        &[
            ("actual == expected", "SUCCESS"),
            ("empty prefix", "SATISFIED"),
            ("last slot", "SATISFIED"),
            ("different payload", "SATISFIED"),
        ],
    );
}

// Standalone inputs name the production reasons.
fn copy_reasons(root: &Path, out: &Path) {
    std::fs::copy(
        root.join("../src/recurrence/reason.rs"),
        out.join("reason.rs"),
    )
    .unwrap();
}

fn check_parts(harness: &str, checks: &[(&str, &str)]) {
    let _lock = artifact_lock();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let out = root.join("target").join(harness);
    std::fs::create_dir_all(&out).unwrap();
    let source = std::fs::read_to_string(root.join("../src/recurrence/rule.rs")).unwrap();
    let item = |start: &str| {
        let tail = &source[source.find(start).unwrap()..];
        tail.split_once("\n}").unwrap().0.to_owned() + "\n}"
    };
    let mut generated = String::new();
    for name in [
        "pub(super) enum Freq",
        "pub(super) enum Until",
        "enum Part {",
        "pub struct RRule",
    ] {
        generated.push_str("#[derive(Clone, Copy, PartialEq, kani::Arbitrary)]\n");
        generated.push_str(&item(name));
        generated.push('\n');
    }
    if harness == "part_duplicate" {
        let syntax = source.split_once("fn syntax(").unwrap().1;
        let guard = syntax
            .split_once("        if parts\n")
            .unwrap()
            .1
            .split_once("        parts.push(p);")
            .unwrap()
            .0;
        generated.push_str(&format!(
            "fn guard(parts: &[Part], p: Part) -> Result<(), Error> {{ if parts\n{guard} Ok(()) }}"
        ));
    } else if harness == "part_assembly" {
        let assembly = source
            .split_once("let parts = syntax(text, date)?;")
            .unwrap()
            .1
            .split_once("        if r.until.is_some()")
            .unwrap()
            .0;
        generated.push_str(&format!("impl RRule {{ fn assemble(text: String, parts: Parts) -> Result<Self, Error> {{ {assembly} Ok(r) }} }}"));
    } else {
        let defaults = source
            .split_once("        let mut r = Self {")
            .unwrap()
            .1
            .split_once("        };")
            .unwrap()
            .0;
        generated.push_str(&format!(
        "impl RRule {{ fn initial(text: String, freq: Freq) -> Self {{ Self {{{defaults} }} }} }}"
    ));
        let (_, tail) = source.split_once("        for p in parts {\n").unwrap();
        let (step, _) = tail.split_once("\n        }\n").unwrap();
        generated.push_str(&format!(
            "fn assign(mut r: RRule, p: Part) -> RRule {{\n{step}\nr\n}}"
        ));
        let dispatch = source
            .split_once("        let p = match name {")
            .unwrap()
            .1
            .split_once("\n        };")
            .unwrap()
            .0;
        generated.push_str(&format!("fn dispatch(name: &str, v: &str, date: bool) -> Result<Part, Error> {{ use Freq::*; let p = match name {{{dispatch} }}; Ok(p) }}"));
        let lookup = source
            .split_once("let parts = syntax(text, date)?;")
            .unwrap()
            .1
            .split_once("let mut r = Self {")
            .unwrap()
            .0;
        generated.push_str(&format!(
            "fn frequency(parts: &[Part]) -> Result<Freq,Error> {{ {lookup} Ok(freq) }}"
        ));
    }
    std::fs::write(out.join("assign.rs"), generated).unwrap();
    let file = format!("{harness}.rs");
    std::fs::copy(root.join(&file), out.join(&file)).unwrap();
    copy_reasons(root, &out);
    let mut command = tool("kani");
    command
        .current_dir(out)
        .env("RUSTFLAGS", "--edition=2021")
        .args([&file, "--harness", harness, "--solver", "cadical"])
        .args(TIMEOUT);
    verify(run(harness, &mut command), checks);
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn matches_offset_seed_all() {
    check(
        "occura_small_set",
        "stubbing",
        "matches_offset_seed_all",
        &[
            ("actual == expected", "SUCCESS"),
            ("late second free", "SATISFIED"),
            ("preseed debit", "SATISFIED"),
            ("quota preserved", "SATISFIED"),
            ("no later hit", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn matches_offset_seed_last() {
    check(
        "occura_small_set",
        "stubbing",
        "matches_offset_seed_last",
        &[
            ("actual == expected", "SUCCESS"),
            ("values.len() <= 1", "SUCCESS"),
            ("late first charged", "SATISFIED"),
            ("position saves debit", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn calendar_grid_seek() {
    let harnesses = ["calendar_grid_seek_month", "calendar_grid_seek_year"];
    each(&harnesses, |harness| {
        check(
            "occura_partition",
            "stubbing",
            harness,
            &[
                ("seed_day >= 0", "SUCCESS"),
                ("index >= 0", "SUCCESS"),
                ("!grid.fixed() && grid.base == base", "SUCCESS"),
                ("grid.width == width && grid.stride == stride", "SUCCESS"),
                ("lower >= 0 || day == 0", "SUCCESS"),
                ("lower < END || day == 3652058", "SUCCESS"),
                ("negative local key", "SATISFIED"),
                ("last period", "SATISFIED"),
                ("maximum stride", "SATISFIED"),
            ],
        );
    });
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn calendar_month_key() {
    check(
        "occura_partition",
        "stubbing",
        "calendar_month_key",
        &[
            ("DAY_READ.load(Relaxed) == day", "SUCCESS"),
            ("key == KEY.load(Relaxed)", "SUCCESS"),
            ("(0..119988).contains(&key)", "SUCCESS"),
            ("first calendar month", "SATISFIED"),
            ("last calendar month", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn calendar_period_probe() {
    check(
        "occura_partition",
        "stubbing",
        "calendar_period_probe",
        &[
            ("(0..=119988).contains(&m)", "SUCCESS"),
            ("unset == usize::MAX", "SUCCESS"),
            ("calls == if start < 119988", "SUCCESS"),
            ("result.is_some() == (start < 119988)", "SUCCESS"),
            ("p.start == start && p.end == start + width", "SUCCESS"),
            ("last year", "SATISFIED"),
            ("last month", "SATISFIED"),
            ("exclusive end", "SATISFIED"),
            ("maximum jump", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn collector_dispatch() {
    check(
        "occura_small_set",
        "stubbing",
        "collector_dispatch",
        &[
            ("probe == expected", "SUCCESS"),
            ("result.is_ok() == exhausted", "SUCCESS"),
            ("result == Err(Error::BudgetExceeded)", "SUCCESS"),
            ("weekly quota met", "SATISFIED"),
            ("weekly filter seeks", "SATISFIED"),
            ("one remaining", "SATISFIED"),
            ("offset seek", "SATISFIED"),
            ("zone replays", "SATISFIED"),
            ("month filter replays", "SATISFIED"),
            ("second filter seeks", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn ranked_next() {
    ranked_check("ranked_next_through_daily");
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn ranked_weekly() {
    ranked_check("ranked_next_weekly");
}

fn ranked_check(harness: &str) {
    check(
        "occura_small_set",
        "stubbing",
        harness,
        &[
            ("answer == expected", "SUCCESS"),
            ("rank exhausted", "SATISFIED"),
            ("last eligible hit", "SATISFIED"),
            ("excluded last hit", "SATISFIED"),
            ("second debit missing", "SATISFIED"),
            ("fourth hit", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn query_page_conversion() {
    check(
        "occura_small_set",
        "stubbing",
        "page_conversion_success",
        &[
            ("page.more == trim.then_some", "SUCCESS"),
            ("page.items.len() == items.min", "SUCCESS"),
            ("page.items[0] == Instant(a)", "SUCCESS"),
            ("page.items[1] == Instant(b)", "SUCCESS"),
            ("resume trims lookahead", "SATISFIED"),
            ("exact fit", "SATISFIED"),
            ("empty largest page", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing"]
fn query_point_outcomes() {
    check(
        "occura_small_set",
        "stubbing",
        "point_outcomes",
        &[
            ("unset == i64::MIN", "SUCCESS"),
            ("schedule.additions.capacity() == 0", "SUCCESS"),
            ("REPLY.load(Relaxed) == reply", "SUCCESS"),
            ("previous == -1 && cap == 1", "SUCCESS"),
            ("answer == Ok(Next::KnownEmpty)", "SUCCESS"),
            ("LOWER.load(Relaxed) == -1", "SUCCESS"),
            ("answer == expected", "SUCCESS"),
            ("found == response.map", "SUCCESS"),
            ("LOWER.load(Relaxed) == x", "SUCCESS"),
            ("UPPER.load(Relaxed) == if next", "SUCCESS"),
            ("WORK.load(Relaxed) == work", "SUCCESS"),
            ("empty bypasses budget", "SATISFIED"),
            ("rule exhausted at end", "SATISFIED"),
            ("explicit exhausted", "SATISFIED"),
            ("last hit", "SATISFIED"),
            ("forward overlap", "SATISFIED"),
            ("match first tick", "SATISFIED"),
            ("forward gap", "SATISFIED"),
            ("forward range error", "SATISFIED"),
            ("forward budget", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0 with stubbing and Z3"]
fn calendar_day_arguments() {
    check(
        "occura_partition",
        "stubbing",
        "calendar_day_arguments",
        &[
            ("(0..3652059).contains(&day)", "SUCCESS"),
            ("origin.base == seed / DAY", "SUCCESS"),
            ("day == lower.clamp(0, END - 1) / DAY", "SUCCESS"),
            ("minimum lower", "SATISFIED"),
            ("maximum lower", "SATISFIED"),
            ("interior midnight", "SATISFIED"),
        ],
    );
}

/// The check in core that the failure of any `assert_eq!` reaches. It shows
/// that the harness contains one, not which.
const EQUAL: &str = "core::panicking::assert_failed_inner.assertion.2";

#[test]
#[ignore = "requires Kani 0.68.0"]
fn unix_public() {
    plain(
        "unix_public",
        &[
            ("i128::from(t.0) == tick", "SUCCESS"),
            ("Err(Error::OutOfRange)", "SUCCESS"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn unix_epoch_time_fields() {
    plain(
        "unix_epoch_time_fields",
        &[
            ("Err(Error::Unsupported(_))", "SUCCESS"),
            ("Err(Error::Invalid(_))", "SUCCESS"),
            ("t.unix_seconds() == (h * 60 + m) * 60 + s", "SUCCESS"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn malformed_utc_ascii() {
    plain(
        "malformed_utc_ascii",
        &[
            ("Err(Error::Invalid(_))", "SUCCESS"),
            ("Err(Error::Unsupported(_))", "SUCCESS"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn local_grammar() {
    plain(
        "local_grammar",
        &[
            ("assertion failed: result.is_none()", "SUCCESS"),
            (EQUAL, "SUCCESS"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn utc_numeric_status() {
    plain(
        "utc_numeric_status",
        &[
            ("Err(Error::Unsupported(_))", "SUCCESS"),
            ("Err(Error::Invalid(_))", "SUCCESS"),
            ("assertion failed: result.is_ok()", "SUCCESS"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn utc_adapter() {
    plain("utc_adapter", &[(EQUAL, "SUCCESS")]);
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn non_ascii_utc() {
    plain("non_ascii_utc", &[(EQUAL, "SUCCESS")]);
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn clock_item() {
    plain("clock_item", &[(EQUAL, "SUCCESS")]);
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn positive_integer() {
    plain("positive_integer", &[(EQUAL, "SUCCESS")]);
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn positive_result() {
    plain("positive_result", &[(EQUAL, "SUCCESS")]);
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn positive_step_domain() {
    plain("positive_step_domain", &[(EQUAL, "SUCCESS")]);
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn positive_finish_domain() {
    plain("positive_finish_domain", &[(EQUAL, "SUCCESS")]);
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn week_start_partition() {
    plain(
        "week_start_partition",
        &[
            ("start <= day && day < start + 7", "SUCCESS"),
            (EQUAL, "SUCCESS"),
            ("start == -6 && day == 0", "SATISFIED"),
            ("day == 3_652_428", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn field_selection() {
    plain(
        "field_selection",
        &[
            ("!expand && len != 0 && !present", "SUCCESS"),
            ("len == 0 && v == seed", "SUCCESS"),
            ("v == current && (len == 0 || present)", "SUCCESS"),
            ("expand && len > 0", "SUCCESS"),
            ("core::ptr::eq(values, input)", "SUCCESS"),
            ("!expand && output.is_none()", "SATISFIED"),
            ("!expand && output.is_some()", "SATISFIED"),
            ("matches!(output, Some(Field::Many(_)))", "SATISFIED"),
            ("len == 0 && expand", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn product_annual_rank() {
    plain(
        "product_annual_rank",
        &[
            (EQUAL, "SUCCESS"),
            ("(0..315_537_897_600).contains(&actual)", "SUCCESS"),
            (
                "rank == 31_622_399 && actual == 315_537_897_599",
                "SATISFIED",
            ),
            ("rank == 0 && actual == 0", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn positioned_product_iteration() {
    plain(
        "positioned_product_iteration",
        &[
            (EQUAL, "SUCCESS"),
            (": specified && mask == 0", "SATISFIED"),
            (": !specified", "SATISFIED"),
            ("mask == 5", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn signed_position_domain() {
    plain(
        "signed_position_domain",
        &[
            ("assertion failed: i < size", "SUCCESS"),
            (
                "assertion failed: p == before + 1 || p == -(after + 1)",
                "SUCCESS",
            ),
            ("p < -n || p > n", "SUCCESS"),
            (EQUAL, "SUCCESS"),
            (
                "size == 31_622_400 && rank == Some(31_622_399)",
                "SATISFIED",
            ),
            ("position == 366 && rank == Some(365)", "SATISFIED"),
            ("position == -366 && rank == Some(0)", "SATISFIED"),
            ("position == -366 && rank.is_none()", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn position_collection_pair() {
    plain(
        "position_collection_pair",
        &[
            ("ranks.len() <= len", "SUCCESS"),
            ("ranks[0] < ranks[1]", "SUCCESS"),
            ("rank < size", "SUCCESS"),
            (EQUAL, "SUCCESS"),
            ("signed alias", "SATISFIED"),
            ("empty pair", "SATISFIED"),
            ("sorted pair", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn fixed_seek_safety() {
    plain(
        "fixed_seek_safety",
        &[
            ("index >= 0", "SUCCESS"),
            ("negative weekly base", "SATISFIED"),
            ("before first period", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn transition_classification() {
    plain(
        "transition_classification",
        &[
            ("actual == expected", "SUCCESS"),
            ("image underflow", "SATISFIED"),
            ("image overflow", "SATISFIED"),
            ("gap start", "SATISFIED"),
            ("overlap start", "SATISFIED"),
            ("return to unique", "SATISFIED"),
            ("wide local boundary", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn zone_constructor() {
    plain(
        "zone_constructor",
        &[
            ("Err(Error::Invalid(_))", "SUCCESS"),
            ("Err(Error::Unsupported(_))", "SUCCESS"),
            (
                "owned.changes.len() == n && owned.initial == offsets[0]",
                "SUCCESS",
            ),
            ("z.name() == name && z.version() == version", "SUCCESS"),
            (
                "kept.at == table[j].at && kept.offset == table[j].offset",
                "SUCCESS",
            ),
            ("z.min <= value && value <= z.max", "SUCCESS"),
            ("minimum && maximum", "SUCCESS"),
            ("late rejection", "SATISFIED"),
            ("constant offset", "SATISFIED"),
            ("offset extremes", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn counted_transition_image() {
    plain(
        "counted_transition_image",
        &[
            ("(c.hits, c.consumes)", "SUCCESS"),
            ("hidden policy error", "SATISFIED"),
            ("hidden double image", "SATISFIED"),
            ("visible double image", "SATISFIED"),
            ("skipped local time", "SATISFIED"),
            ("underflowing image", "SATISFIED"),
        ],
    );
}

#[test]
#[ignore = "requires Kani 0.68.0"]
fn two_transition_inverse() {
    plain(
        "two_transition_inverse",
        &[
            ("zone.mapping(local) == Ok(expected)", "SUCCESS"),
            ("x <= local - zone.min", "SUCCESS"),
            ("y <= local - zone.min", "SUCCESS"),
            ("z <= local - zone.min", "SUCCESS"),
            ("first fold", "SATISFIED"),
            ("second fold", "SATISFIED"),
            ("first gap", "SATISFIED"),
            ("second gap", "SATISFIED"),
            ("tight spacing", "SATISFIED"),
            ("search past table", "SATISFIED"),
        ],
    );
}
