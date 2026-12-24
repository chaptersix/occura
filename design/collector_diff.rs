//! Compare the collector at a fixed commit with the present tree.
//!
//! Both trees are copied under `design/target/collector-diff`, given a public
//! probe and linked into one runner. Nothing under `src` is changed, and the
//! old engine is read from git instead of being kept in the repository.
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
    process::Command,
};

// The runner is built in the generated crate. This lets rustfmt find it.
#[cfg(any())]
#[path = "collector_diff/main.rs"]
mod runner;

const OLD: &str = "95ae3af";
// Edit only the new probe if `collect_from` or `Retained` changes shape.
const OLD_PROBE: &str = include_str!("collector_diff/probe_old.rs");
const NEW_PROBE: &str = include_str!("collector_diff/probe_new.rs");
const PARTS: [&str; 4] = ["Cargo.toml", "Cargo.lock", "README.md", "src"];

const MANIFEST: &str = r#"[package]
name = "collector-diff"
version = "0.0.0"
edition = "2021"
publish = false

[workspace]

[dependencies]
old_engine = { package = "occura-old", path = "../old", features = ["iana"] }
new_engine = { package = "occura-new", path = "../new", features = ["iana"] }

[profile.compare]
inherits = "release"
overflow-checks = true
debug-assertions = true
"#;

fn run(command: &mut Command) {
    let status = command
        .status()
        .unwrap_or_else(|e| panic!("{command:?}: {e}"));
    assert!(status.success(), "{command:?}: {status}");
}

fn files(root: &Path, at: &Path, out: &mut BTreeSet<PathBuf>) {
    let path = root.join(at);
    if path.is_dir() {
        for entry in fs::read_dir(&path).unwrap() {
            files(root, &at.join(entry.unwrap().file_name()), out);
        }
    } else if path.exists() {
        out.insert(at.to_owned());
    }
}

/// Keep the time stamps of unchanged files, so that Cargo can reuse them.
fn write(path: &Path, bytes: &[u8]) {
    if fs::read(path).ok().as_deref() != Some(bytes) {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
    }
}

/// Copy the crate under another package name, with the probe appended.
fn materialize(from: &Path, to: &Path, name: &str, probe: &str) {
    let mut wanted = BTreeSet::new();
    for part in PARTS {
        files(from, Path::new(part), &mut wanted);
    }
    let mut present = BTreeSet::new();
    files(to, Path::new(""), &mut present);
    for stale in present.difference(&wanted) {
        fs::remove_file(to.join(stale)).unwrap();
    }
    for file in &wanted {
        let mut bytes = fs::read(from.join(file)).unwrap();
        if file == Path::new("Cargo.toml") {
            let text = String::from_utf8(bytes).unwrap();
            let renamed = text.replacen("name = \"occura\"", &format!("name = \"{name}\""), 1);
            assert_ne!(text, renamed, "no package name in {}", from.display());
            bytes = renamed.into_bytes();
        } else if file == Path::new("src/recurrence/query.rs") {
            bytes.extend_from_slice(probe.as_bytes());
        }
        write(&to.join(file), &bytes);
    }
}

#[test]
#[ignore = "about a minute of comparisons, run by mise run compare-collector"]
fn collector_matches_the_old_engine() {
    let design = Path::new(env!("CARGO_MANIFEST_DIR"));
    let root = design.parent().unwrap();
    let out = design.join("target/collector-diff");
    let source = out.join("source");
    if source.exists() {
        fs::remove_dir_all(&source).unwrap();
    }
    fs::create_dir_all(&source).unwrap();
    let archive = out.join("old.tar");
    run(Command::new("git")
        .current_dir(root)
        .args(["archive", "--format=tar", "-o"])
        .arg(&archive)
        .arg(OLD)
        .args(PARTS));
    run(Command::new("tar")
        .arg("-xf")
        .arg(&archive)
        .arg("-C")
        .arg(&source));
    let new = env::var_os("OCCURA_NEW").map_or(root.to_owned(), PathBuf::from);
    eprintln!("old: {OLD}\nnew: {}", new.display());
    materialize(&source, &out.join("old"), "occura-old", OLD_PROBE);
    materialize(&new, &out.join("new"), "occura-new", NEW_PROBE);

    let runner = out.join("runner");
    write(&runner.join("Cargo.toml"), MANIFEST.as_bytes());
    // Start from the reviewed versions. Cargo renames the package entries.
    if !runner.join("Cargo.lock").exists() {
        write(
            &runner.join("Cargo.lock"),
            &fs::read(source.join("Cargo.lock")).unwrap(),
        );
    }
    for file in ["main.rs", "generate.rs"] {
        let text = fs::read(design.join("collector_diff").join(file)).unwrap();
        write(&runner.join("src").join(file), &text);
    }
    run(Command::new("cargo")
        .current_dir(&runner)
        .env("CARGO_TARGET_DIR", out.join("build"))
        .args(["run", "--profile", "compare"]));
}
