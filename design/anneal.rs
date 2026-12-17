//! Optional Linux x86-64 check. See docs/verification.md for pinned prerequisites.
use std::{env, fs, path::Path, process::Command};

fn run(cmd: &mut Command) -> String {
    let out = cmd.output().unwrap_or_else(|e| panic!("{cmd:?}: {e}"));
    let stdout = String::from_utf8(out.stdout).unwrap();
    assert!(
        out.status.success(),
        "{cmd:?}\n{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    stdout
}

#[test]
#[ignore = "requires a prepared Anneal tree and nightly rustc-dev"]
fn leap_unit() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let anneal = fs::canonicalize(env::var_os("ANNEAL_ROOT").expect("set ANNEAL_ROOT")).unwrap();
    let libs = anneal.join("trusted/lean/.lake/build/lib/lean");
    assert!(
        libs.join("Anneal/MirWp/Execution.olean").is_file(),
        "build the pinned Anneal Lean libraries first"
    );
    let compiler =
        run(Command::new("rustup").args(["which", "--toolchain", "nightly-2026-05-31", "rustc"]));
    let sysroot = Path::new(compiler.trim()).ancestors().nth(2).unwrap();
    let dir = root.join("design/target/anneal");
    fs::create_dir_all(&dir).unwrap();
    // Isolate generated modules from any previous capture or other test process.
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let out = dir.join(format!("capture-{stamp}"));
    assert!(
        !out.exists(),
        "capture directory already exists: {}",
        out.display()
    );
    run(
        Command::new(anneal.join("target/debug/anneal-rustc-capture"))
            .current_dir(root)
            .env("LD_LIBRARY_PATH", sysroot.join("lib"))
            .args([
                "capture",
                "--crate-root",
                "src/lib.rs",
                "--crate-name",
                "occura",
                "--target",
                "x86_64-unknown-linux-gnu",
                "--sysroot",
            ])
            .arg(sysroot)
            .arg("--out-dir")
            .arg(&out)
            .args([
                "--source-file",
                "src/lib.rs",
                "--source-file",
                "README.md",
                "--select",
                "is_leap_year",
                "--edition",
                "2021",
                "--overflow-checks",
            ]),
    );
    let data: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("capture.json")).unwrap()).unwrap();
    assert_eq!(
        data["compiler"]["commit"],
        "f8a08b688cbe60acc386ed1fbd1b7cbaaf5576b1"
    );
    assert_eq!(data["selected"].as_array().unwrap().len(), 1);
    assert_eq!(data["selected"][0]["path"], "is_leap_year");
    assert_eq!(data["configuration"]["overflow_checks"], true);
    assert_eq!(data["program"]["mir_profile_version"], 1);

    let formal = root.join("formal");
    let path = env::join_paths([&out, &libs]).unwrap();
    for (name, source) in [
        ("Captured", out.join("Captured.lean")),
        ("Gregorian", formal.join("Gregorian.lean")),
        ("LeapCapture", formal.join("anneal/LeapCapture.lean")),
        ("LeapUnit", formal.join("anneal/LeapUnit.lean")),
    ] {
        let log = run(Command::new("lean")
            .current_dir(&formal)
            .env("LEAN_PATH", &path)
            .arg("-DwarningAsError=true")
            .arg("-R")
            .arg(source.parent().unwrap())
            .arg("-o")
            .arg(out.join(format!("{name}.olean")))
            .arg(&source));
        if name == "LeapUnit" {
            assert!(log.contains("'Occura.Mir.leapUnit' depends on axioms: [propext, Classical.choice, Quot.sound]"),"{log}");
            eprintln!("{log}Capture and proofs in {}", out.display());
        }
    }

    // Replay just the unit theorem and its dependencies with a second checker.
    let prefix = run(Command::new("lean")
        .current_dir(&formal)
        .arg("--print-prefix"));
    let bin = Path::new(prefix.trim()).join("bin");
    let export = out.join("unit.ndjson");
    let status = Command::new(bin.join("leanexport"))
        .current_dir(&formal)
        .env("LEAN_PATH", &path)
        .args(["LeapUnit", "--", "Occura.Mir.leapUnit"])
        .stdout(fs::File::create(&export).unwrap())
        .status()
        .unwrap();
    assert!(status.success());
    assert!(Command::new(bin.join("con-ron"))
        .arg("--verified")
        .arg(export)
        .status()
        .unwrap()
        .success());
}
