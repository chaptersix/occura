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
        "Periods",
        "Series",
        "Denotation",
        "Optimization",
        "January",
        "Civil",
        "WeekNumber",
        "Candidates",
        "DateSelection",
        "MonthSum",
        "DateBounds",
        "Clock",
        "Assembly",
        "DateTime",
        "BasicUTC",
        "Positive",
        "ClockSelector",
        "ClockList",
        "Transitions",
        "Resolution",
        "ZoneTable",
        "Relevance",
        "Page",
        "Collector",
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
        "Work",
        "Debit",
        "FirstError",
        "BudgetQuery",
        "Seek",
        "Ranked",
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
    assert!(expected.len() >= 371);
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
