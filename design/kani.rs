//! Check that Kani actually emitted and discharged the experimental loop contract.
use std::{path::Path, process::Command};

#[test]
#[ignore = "requires Kani 0.68.0 with loop contracts"]
fn numeric_loop() {
    let run = Command::new("cargo")
        .current_dir(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap())
        .env("RUSTFLAGS", "--cfg occura_loop")
        .args([
            "kani",
            "-Z",
            "loop-contracts",
            "--harness",
            "numeric_loop",
            "-Z",
            "unstable-options",
            "--cbmc-args",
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
    for (marker, status) in [
        ("positive_bytes.loop_invariant_base.", "SUCCESS"),
        ("positive_bytes.loop_invariant_step.", "SUCCESS"),
        ("assertion failed: raw.len() - i < before", "SUCCESS"),
        ("full input budget", "SATISFIED"),
    ] {
        let expected = format!("Status: {status}");
        assert!(
            log.split("\nCheck ")
                .any(|block| block.contains(marker) && block.contains(&expected)),
            "missing {status} for {marker}\n{log}"
        );
    }
}
