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

fn check(cfg: &str, feature: &str, harness: &str, checks: &[(&str, &str)]) {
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
    let run = Command::new("cargo")
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())
        .env("RUSTFLAGS", format!("--cfg {cfg}"))
        .args([
            "kani",
            "-Z",
            feature,
            "--harness",
            harness,
            "--solver",
            if harness == "validated_offsets" {
                "minisat"
            } else {
                "cadical"
            },
            "-Z",
            "unstable-options",
            "--cbmc-args",
            "--slice-formula",
            "--arrays-uf-always",
            "--object-bits",
            "9",
        ])
        .output()
        .expect("run cargo kani");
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
