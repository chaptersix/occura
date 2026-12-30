//! Replay core proofs and check their dependency closure with a second kernel.
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashMap},
    fs::{self, File},
    io::{BufRead, BufReader},
    path::Path,
    process::Command,
};

#[test]
#[ignore = "requires the Lean toolchain pinned in formal/"]
fn check_proofs() {
    let formal = Path::new("../formal").canonicalize().unwrap();
    let out = formal.parent().unwrap().join("design/target/proofs");
    fs::create_dir_all(&out).unwrap();
    let prefix = Command::new("lean")
        .current_dir(&formal)
        .arg("--print-prefix")
        .output()
        .unwrap();
    assert!(prefix.status.success());
    let bin = Path::new(String::from_utf8(prefix.stdout).unwrap().trim()).join("bin");
    let tool = |name: &str| {
        let mut cmd = Command::new(bin.join(name));
        cmd.current_dir(&formal).env("LEAN_PATH", &out);
        cmd
    };
    let modules = [
        "Gregorian",
        "Occurrences",
        "Sources",
        "Periods",
        "Series",
        "Denotation",
        "Optimization",
        "DenseSeek",
        "January",
        "Civil",
        "WeekNumber",
        "Candidates",
        "Normalization",
        "RuleShape",
        "PartScan",
        "RawRule",
        "DateSelection",
        "MonthSum",
        "DateBounds",
        "Clock",
        "Assembly",
        "DateTime",
        "BasicUTC",
        "Positive",
        "SelectorToken",
        "WeekdayToken",
        "SelectorList",
        "ClockSelector",
        "ClockList",
        "RuleDecoder",
        "ValidatedRule",
        "BoundRule",
        "Transitions",
        "Resolution",
        "ZoneTable",
        "Spans",
        "Relevance",
        "TransitionSeek",
        "CronCycle",
        "Temporal",
        "TemporalCron",
        "Page",
        "Collector",
        "PointMinimum",
        "Query",
        "Horizon",
        "Window",
        "Dynamic",
        "Nominal",
        "Streaming",
        "Product",
        "Axes",
        "Fields",
        "Clipping",
        "Positions",
        "StartRule",
        "ParsedEvaluation",
        "Work",
        "Debit",
        "FirstError",
        "BudgetQuery",
        "Seek",
        "Ranked",
        "Filtered",
        "WeekdayCycle",
        "OffsetSeed",
        "Pagination",
        "ZonedPages",
        "ZonedCompile",
        "ZonedExplicit",
        "ZonedHorizon",
        "ZonedPoints",
        "ParsedZone",
        "PreparedVisits",
        "CalendarSeek",
        "CalendarProbe",
        "CalendarTraversal",
        "ParsedRank",
        "RankedDates",
        "RankedPoints",
        "RankedWindow",
        "ZonedWindow",
        "CollectorLoop",
        "CollectorCounters",
        "RankedCounters",
    ];
    let mut expected = BTreeSet::new();
    for m in modules {
        let file = format!("{m}.lean");
        assert!(tool("lean")
            .args(["-DwarningAsError=true", "-o"])
            .arg(out.join(format!("{m}.olean")))
            .arg(&file)
            .status()
            .unwrap()
            .success());
        // Core files use a single fully qualified namespace and one
        // top-level 'theorem NAME' header per proof.
        let source = fs::read_to_string(formal.join(file)).unwrap();
        let mut ns = "";
        for line in source.lines().map(str::trim) {
            if let Some(name) = line.strip_prefix("namespace ") {
                ns = name;
            }
            if let Some(header) = line.strip_prefix("theorem ") {
                expected.insert(format!(
                    "{ns}.{}",
                    header.split_whitespace().next().unwrap()
                ));
            }
        }
    }
    assert!(expected.len() >= 788);
    assert!(tool("leanchecker")
        .args(modules)
        .status()
        .unwrap()
        .success());
    let export = out.join("core.ndjson");
    assert!(tool("leanexport")
        .args(modules)
        .arg("--")
        .args(&expected)
        .stdout(File::create(&export).unwrap())
        .status()
        .unwrap()
        .success());
    // Check coverage and reject undeclared assumptions, including sorryAx.
    let mut names = HashMap::from([(0, String::new())]);
    let qualified = |id: &Value| id.as_u64().unwrap();
    for row in BufReader::new(File::open(&export).unwrap()).lines() {
        let v: Value = serde_json::from_str(&row.unwrap()).unwrap();
        if let Some(s) = v.get("str") {
            let parent = &names[&qualified(&s["pre"])];
            let leaf = s["str"].as_str().unwrap();
            names.insert(
                qualified(&v["in"]),
                if parent.is_empty() {
                    leaf.into()
                } else {
                    format!("{parent}.{leaf}")
                },
            );
        }
        if let Some(n) = v.get("num") {
            names.insert(
                qualified(&v["in"]),
                format!("{}.{}", names[&qualified(&n["pre"])], n["i"]),
            );
        }
        if let Some(a) = v.get("axiom") {
            let name = &names[&qualified(&a["name"])];
            assert!(
                matches!(name.as_str(), "propext" | "Classical.choice" | "Quot.sound"),
                "unexpected axiom {name}"
            );
        }
        if let Some(t) = v.get("thm") {
            expected.remove(&names[&qualified(&t["name"])]);
        }
    }
    assert!(expected.is_empty(), "missing proofs {expected:?}");
    assert!(tool("con-ron")
        .arg("--verified")
        .arg(export)
        .status()
        .unwrap()
        .success());
}

// A change detector for the manual transcription in Positions.lean.
// Recheck the abstraction against the updated function before refreshing.
#[test]
fn position_collection_source() {
    let source = include_str!("../src/recurrence/period.rs");
    let expected = r#"fn collect_positions(size: usize, requested: &[i16]) -> (Vec<usize>, usize) {
    // Only omission falls back to the whole period. An explicit selector
    // whose ranks are all out of range has iteration length zero.
    if requested.is_empty() {
        return (Vec::new(), size);
    }
    let mut ranks: Vec<_> = requested
        .iter()
        .filter_map(|&p| position_rank(size, p))
        .collect();
    ranks.sort_unstable();
    ranks.dedup();
    let count = ranks.len();
    (ranks, count)
}"#;
    assert_eq!(source.matches("fn collect_positions(").count(), 1);
    assert!(
        source.contains(expected),
        "review Positions.collectPositions"
    );
}
