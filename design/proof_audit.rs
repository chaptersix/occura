//! Replay core proofs and check their dependency closure with a second kernel.
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashMap},
    fs::{self, File},
    io::{BufRead, BufReader},
    path::Path,
    process::Command,
};

use occura::recurrence::{Gap, Overlap};
#[path = "../src/recurrence/civil_oracle.rs"]
mod civil_oracle;

// Translate only the finite result alphabet. All decisions come from the
// same Rust functions called by the Kani harness, with work capped at two.
fn civil_certificate() -> String {
    use civil_oracle::{decision, policies, Decision};
    use std::fmt::Write;
    let mut proof = String::from(
        "import BudgetQuery\nnamespace Occura.CivilCertificate\nopen BudgetQuery Work\n",
    );
    for mode in 0..=4 {
        let (gap, overlap) = policies(mode);
        let gap = match gap {
            Gap::Skip => "skip",
            Gap::ShiftForward => "forward",
            Gap::ShiftBackward => "backward",
            Gap::Transition => "boundary",
            Gap::Error => "reject",
        };
        let overlap = match overlap {
            Overlap::Skip => "skip",
            Overlap::Earlier => "earlier",
            Overlap::Later => "later",
            Overlap::Both => "both",
            Overlap::Error => "reject",
        };
        writeln!(
            proof,
            "theorem mode_{mode} : civilMode {mode} = (.{gap}, .{overlap}) := by rfl"
        )
        .unwrap();
        for fold in [false, true] {
            for included in [false, true] {
                for boundary in [false, true] {
                    for work in 0..=2 {
                        let expected = match decision(fold, included, mode, work, boundary) {
                            Decision::Budget => ".budget",
                            Decision::Missing => ".failure .missing",
                            Decision::Repeated => ".failure .repeated",
                            Decision::Candidate => ".done [x]",
                            Decision::Addition => ".done [t + width]",
                        };
                        let relation = if boundary { "=" } else { "≠" };
                        let budget = if work == 2 {
                            "2 ≤ w".to_string()
                        } else {
                            format!("w = {work}")
                        };
                        writeln!(proof,
                            "theorem case_{mode}_{fold}_{included}_{boundary}_{work} (t width x : Int) (w : Nat)
    (_label : x {relation} t) (_budget : {budget}) :
    civilOracle {fold} {included} {mode} w t width x = {expected} := by
  unfold civilOracle
  grind").unwrap();
                    }
                }
            }
        }
    }
    assert_eq!(proof.matches("theorem case_").count(), 120);
    assert_eq!(proof.matches("theorem mode_").count(), 5);
    proof.push_str("end Occura.CivilCertificate\n");
    proof
}

#[path = "../src/recurrence/filtered_oracle.rs"]
mod filtered_oracle;

fn filtered_certificate() -> String {
    use filtered_oracle::{decision, Decision};
    use std::fmt::Write;
    let mut proof =
        String::from("import Filtered\nnamespace Occura.FilteredCertificate\nopen Filtered Work\n");
    for minute in [false, true] {
        for count in [1, 2] {
            for exclude in [false, true] {
                for add in [false, true] {
                    for work in 0..=4 {
                        let expected = match decision(minute, count, exclude, add, work) {
                            Decision::Budget => ".budget",
                            Decision::Second => ".done [2]",
                            Decision::Addition => ".done [3]",
                            Decision::Exhausted => ".done []",
                        };
                        let budget = if work == 4 {
                            "4 ≤ w".to_string()
                        } else {
                            format!("w = {work}")
                        };
                        writeln!(proof,
                        "theorem case_{minute}_{count}_{exclude}_{add}_{work} (w : Nat) (_budget : {budget}) :
    oracle {minute} {count} {exclude} {add} w = {expected} := by
  unfold oracle
  grind").unwrap();
                    }
                }
            }
        }
    }
    assert_eq!(proof.matches("theorem case_").count(), 80);
    proof.push_str("end Occura.FilteredCertificate\n");
    proof
}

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
        "Filtered",
        "Pagination",
        "ZonedPages",
        "FilteredCertificate",
        "CivilCertificate",
    ];
    let mut expected = BTreeSet::new();
    for m in modules {
        let file = format!("{m}.lean");
        let generated = match m {
            "CivilCertificate" => Some(civil_certificate()),
            "FilteredCertificate" => Some(filtered_certificate()),
            _ => None,
        };
        let root = if let Some(proof) = generated {
            fs::write(out.join(&file), proof).unwrap();
            &out
        } else {
            &formal
        };
        assert!(tool("lean")
            .current_dir(root)
            .args(["-DwarningAsError=true", "-o"])
            .arg(out.join(format!("{m}.olean")))
            .arg(&file)
            .status()
            .unwrap()
            .success());
        // Core files use a single fully qualified namespace and one
        // top-level 'theorem NAME' header per proof.
        let source = fs::read_to_string(root.join(file)).unwrap();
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
    assert!(expected.len() >= 668);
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
