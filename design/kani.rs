//! Require successful assertions and reachable witnesses in experimental Kani runs.
use std::{path::Path, process::Command};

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
            ("assertion failed: raw.len() - i < before", "SUCCESS"),
            ("full input budget", "SATISFIED"),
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
            ("branch == SIZE", "SUCCESS"),
            ("branch == IDENTITY", "SUCCESS"),
            ("new.loop_invariant_base.1", "SUCCESS"),
            ("new.loop_invariant_step.1", "SUCCESS"),
            ("new.loop_invariant_base.2", "SUCCESS"),
            ("new.loop_invariant_step.2", "SUCCESS"),
            ("assertion failed: seen == changes.len()", "SUCCESS"),
            ("assertion failed: min == attained(low)", "SUCCESS"),
            ("assertion failed: max == attained(high)", "SUCCESS"),
            (
                "assertion failed: min <= sample && sample <= max",
                "SUCCESS",
            ),
            ("assertion failed: bad_offset", "SUCCESS"),
            ("assertion failed: probe >= w || spaced", "SUCCESS"),
            ("assertion failed: unordered", "SUCCESS"),
            ("assertion failed: 0 < delta && delta < 172800", "SUCCESS"),
            ("last entry is minimum", "SATISFIED"),
            ("last entry is maximum", "SATISFIED"),
            ("invalid final offset", "SATISFIED"),
            ("duplicate transition", "SATISFIED"),
            ("one second short", "SATISFIED"),
            (
                "assertion failed: min <= offset && offset <= max",
                "SUCCESS",
            ),
            (
                "assertion failed: min <= initial as i64 && initial as i64 <= max",
                "SUCCESS",
            ),
            ("assertion failed: -86400 < min && max < 86400", "SUCCESS"),
            ("assertion failed: spaced", "SUCCESS"),
            ("accepted empty table", "SATISFIED"),
            ("accepted last pair", "SATISFIED"),
            ("full constructor input", "SATISFIED"),
            ("size precedes identity", "SATISFIED"),
            ("result.unwrap_err() == Error::InputLimit", "SUCCESS"),
            (
                r#"result.unwrap_err() == Error::Invalid("zone identity")"#,
                "SUCCESS",
            ),
            (
                r#"result.unwrap_err() == Error::Unsupported("zone offset")"#,
                "SUCCESS",
            ),
            (
                r#"result.unwrap_err() == Error::Invalid("transition order")"#,
                "SUCCESS",
            ),
            (
                r#"result.unwrap_err() == Error::Unsupported("closely spaced transitions")"#,
                "SUCCESS",
            ),
            ("core::ptr::eq(zone.changes, changes)", "SUCCESS"),
            ("core::ptr::eq(zone.name(), name)", "SUCCESS"),
            ("core::ptr::eq(zone.version(), version)", "SUCCESS"),
            ("zone.initial == initial", "SUCCESS"),
            ("zone.min == LOW.load(Relaxed)", "SUCCESS"),
            ("zone.max == HIGH.load(Relaxed)", "SUCCESS"),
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
            (r#"error == Error::Invalid("cursor")"#, "SUCCESS"),
            (
                r#"error == Error::Invalid("range or page size")"#,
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
    for harness in [
        "grid_secondly",
        "grid_minutely",
        "grid_hourly",
        "grid_daily",
        "grid_weekly",
    ] {
        eprintln!("checking {harness}");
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
    }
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

fn collector(harness: &str) -> std::process::Output {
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
    for file in ["zone.rs", "resolution.rs"] {
        std::fs::copy(
            root.parent().unwrap().join("src/recurrence").join(file),
            out.join(file),
        )
        .unwrap();
    }
    Command::new("kani")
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
            "-Z",
            "unstable-options",
            "--cbmc-args",
            "--slice-formula",
            "--object-bits",
            "12",
        ])
        .output()
        .expect("run standalone Kani")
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
fn secondly_product() {
    check(
        "occura_partition",
        "stubbing",
        "secondly_product",
        &[
            ("hits.next() == Some(expected)", "SUCCESS"),
            ("hits.next().is_none()", "SUCCESS"),
            ("earliest tick", "SATISFIED"),
            ("latest tick", "SATISFIED"),
        ],
    );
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
    let run = Command::new("cargo")
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())
        .env("RUSTFLAGS", format!("--cfg {cfg}"))
        .args(["kani"])
        .args(if harness == "rank_search" {
            &["-Z", "loop-contracts"][..]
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
            "-Z",
            "unstable-options",
            "--cbmc-args",
            "--slice-formula",
        ])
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
            } else if harness == "page_filtered" || harness.starts_with("ranked_next_") {
                &["--object-bits", "14"][..]
            } else if matches!(
                harness,
                "secondly_product"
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
            if matches!(harness, "compile_filtered" | "compile_minute") {
                &["--unwindset", "memcmp.0:9"][..]
            } else if harness == "ranked_next_weekly" {
                // Only the seven-day product scan needs a larger bound. Kani 0.68.0
                // uses this compiler-specific RangeInclusive<i64> loop ID. If it
                // changes, the default bound of three fails the unwinding check.
                &["--unwindset", "_RINvXsc_NtNtCs8xvirJzNMvV_4core4iter5rangeINtNtNtBa_3ops5range14RangeInclusivexENtB6_26RangeInclusiveIteratorImpl13spec_try_folduNCINvNvNtNtNtB8_6traits8iterator8Iterator4find5checkxQNCNvMs1_NtNtCskpqEtkOIbIE_6occura10recurrence6periodNtNtB35_4rule5RRule7products0_0E0INtNtBJ_12control_flow11ControlFlowxEEB37_.0:9"][..]
            } else {
                &[][..]
            },
        )
        .output()
        .expect("run cargo kani");
    verify(run, checks);
}

fn verify(run: std::process::Output, checks: &[(&str, &str)]) {
    let log = format!(
        "{}\n{}",
        String::from_utf8_lossy(&run.stdout),
        String::from_utf8_lossy(&run.stderr)
    );
    assert!(run.status.success(), "{log}");
    assert!(
        log.contains("Complete - 1 successfully verified harnesses, 0 failures, 1 total."),
        "{log}"
    );
    for &(marker, status) in checks {
        let expected = format!("Status: {status}");
        assert!(
            log.split("\nCheck ")
                .any(|block| block.contains(marker) && block.contains(&expected)),
            "missing {status} for {marker}\n{log}"
        );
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
            ("plan.schedule", "SUCCESS"),
            ("same_snapshot(plan.zone.unwrap())", "SUCCESS"),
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
            ("checked == s", "SUCCESS"),
            ("unsynchronized start", "SATISFIED"),
            ("plan.schedule", "SUCCESS"),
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
    check_page("page_filtered");
}

fn check_page(harness: &str) {
    check(
        "occura_small_set",
        "stubbing",
        harness,
        &[
            ("matches!(result, Err(Error::BudgetExceeded))", "SUCCESS"),
            ("page.items.len()", "SUCCESS"),
            ("page.items.first()", "SUCCESS"),
            ("page.more == cursor", "SUCCESS"),
            ("lookahead cursor", "SATISFIED"),
            ("resumed addition", "SATISFIED"),
            ("empty page", "SATISFIED"),
            ("resume short", "SATISFIED"),
        ],
    );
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
    let run = Command::new("kani")
        .current_dir(out)
        .env("RUSTFLAGS", "--edition=2021")
        .args([
            "rule_shape.rs",
            "--harness",
            "rule_shape",
            "--solver",
            "cadical",
        ])
        .output()
        .unwrap();
    verify(
        run,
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
        "stubbing",
        "rank_search",
        &[
            ("found == present", "SUCCESS"),
            ("contains.loop_invariant_base.", "SUCCESS"),
            ("contains.loop_invariant_step.", "SUCCESS"),
            ("hi - lo <= before / 2", "SUCCESS"),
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
    for suffix in [
        "indices", "hms", "hm_only", "hs", "ms", "h_only", "m_only", "s_only",
    ] {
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
        if suffix == "indices" {
            checks.push(("unequal widths", "SATISFIED"));
        }
        check(
            "occura_small_set",
            "stubbing",
            &format!("product_clock_{suffix}"),
            &checks,
        );
    }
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
    let run = Command::new("kani")
        .current_dir(out)
        .env("RUSTFLAGS", "--edition=2021")
        .args([
            "positioned_lookup.rs",
            "--harness",
            "positioned_lookup",
            "--solver",
            "cadical",
        ])
        .output()
        .unwrap();
    verify(
        run,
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
    let run = Command::new("kani")
        .current_dir(out)
        .env("RUSTFLAGS", "--edition=2021")
        .args([
            "date_probes.rs",
            "--harness",
            "date_probes",
            "--solver",
            "cadical",
        ])
        .output()
        .unwrap();
    verify(
        run,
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
    let run = Command::new("kani")
        .current_dir(out)
        .env("RUSTFLAGS", "--edition=2021")
        .args([&file, "--harness", harness, "--solver", "cadical"])
        .output()
        .unwrap();
    verify(run, checks);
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
    for harness in ["calendar_grid_seek_month", "calendar_grid_seek_year"] {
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
    }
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
