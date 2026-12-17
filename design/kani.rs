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

fn check(cfg: &str, feature: &str, harness: &str, checks: &[(&str, &str)]) {
    let run = Command::new("cargo")
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())
        .env("RUSTFLAGS", format!("--cfg {cfg}"))
        .args([
            "kani",
            "-Z",
            feature,
            "--harness",
            harness,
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
