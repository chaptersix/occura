//! Every schedule format must reach the same level of evidence.
//!
//! `formats.toml` lists each format's artifacts. This test checks that they
//! exist and are wired into the build, CI and the documents, and prints one
//! line per missing piece. A new entry with nothing behind it therefore
//! prints the list of work to do. See docs/formats.md.
mod unproved;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use unproved::{Cause, Unproved, UNPROVED};

/// Keys of `[<format>]` with what each must name.
const KEYS: [(&str, &str); 13] = [
    ("source", "its files or directories under src/recurrence"),
    ("profile", "its profile document, docs/<format>.md"),
    (
        "model",
        "its independent model, design/<format>_reference.rs",
    ),
    ("tests", "the test targets that compare it with the model"),
    ("sweep", "the test targets whose ignored tests CI runs"),
    ("upstream", "the test target that compares upstream results"),
    ("fuzz", "its fuzz targets"),
    ("bench", "the prefixes of its benchmark rows"),
    ("proofs", "its Lean modules"),
    ("testing", "its section of docs/testing.md"),
    ("verification", "its section of docs/verification.md"),
    ("performance", "its section of docs/performance.md"),
    (
        "architecture",
        "the section of docs/architecture.md that links it",
    ),
];

/// Keys of `[shared]`: what more than one format uses.
const SHARED: [&str; 2] = ["source", "fuzz"];

/// Keys of `[<format>.headings]`: sections that a profile must have.
const HEADINGS: [(&str, &str); 6] = [
    ("scope", "the section saying what input is accepted"),
    ("model", "the section defining the set of occurrences"),
    ("zones", "the section on zones and daylight saving time"),
    ("queries", "the section on queries and work"),
    ("differences", "the section on upstream differences"),
    ("not_covered", "the section on what is not covered"),
];

// ---------------------------------------------------------------- repository

/// The working tree, with edits laid over it so that the tests below can
/// break a requirement without touching a file.
struct Repo {
    root: PathBuf,
    edits: BTreeMap<String, Option<String>>,
}

impl Repo {
    fn new() -> Repo {
        Repo {
            root: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(".."),
            edits: BTreeMap::new(),
        }
    }

    fn read(&self, path: &str) -> Option<String> {
        match self.edits.get(path) {
            Some(text) => text.clone(),
            None => std::fs::read_to_string(self.root.join(path)).ok(),
        }
    }

    fn text(&self, path: &str) -> String {
        self.read(path).unwrap_or_default()
    }

    /// Names directly inside a directory. Empty if there is no such directory.
    fn names(&self, dir: &str) -> BTreeSet<String> {
        let entries = std::fs::read_dir(self.root.join(dir));
        let mut names: BTreeSet<String> = entries
            .into_iter()
            .flatten()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        for (path, text) in &self.edits {
            let Some(rest) = path.strip_prefix(&format!("{dir}/")) else {
                continue;
            };
            match (rest.split_once('/'), text) {
                (Some((name, _)), Some(_)) => names.insert(name.to_string()),
                (None, Some(_)) => names.insert(rest.to_string()),
                (None, None) => names.remove(rest),
                (Some(_), None) => false,
            };
        }
        names
    }

    fn exists(&self, path: &str) -> bool {
        self.read(path).is_some() || !self.names(path).is_empty()
    }
}

// ---------------------------------------------------------------- manifest

enum Value {
    Listed(Vec<String>),
    /// `{ missing = "reason" }`
    Missing(String),
}

type Table = BTreeMap<String, Value>;

fn string(text: &str) -> Option<String> {
    let inner = text.trim().strip_prefix('"')?.strip_suffix('"')?;
    (!inner.contains(['"', '\\'])).then(|| inner.to_string())
}

fn value(text: &str) -> Option<Value> {
    if let Some(inner) = text.strip_prefix('{').and_then(|t| t.strip_suffix('}')) {
        let (key, reason) = inner.split_once('=')?;
        return (key.trim() == "missing").then_some(Value::Missing(string(reason)?));
    }
    let Some(inner) = text.strip_prefix('[').and_then(|t| t.strip_suffix(']')) else {
        return Some(Value::Listed(vec![string(text)?]));
    };
    let items = inner.split(',').map(str::trim).filter(|t| !t.is_empty());
    items.map(string).collect::<Option<_>>().map(Value::Listed)
}

/// The subset of TOML that the manifest uses: tables, whole-line comments,
/// strings, lists of strings over any number of lines, and `{ missing }`.
fn parse(text: &str) -> Result<BTreeMap<String, Table>, String> {
    let mut tables = BTreeMap::new();
    let mut current = None;
    let mut lines = text.lines().enumerate();
    while let Some((i, line)) = lines.next() {
        let bad = |what: &str| format!("design/formats.toml:{}: {what}", i + 1);
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|t| t.strip_suffix(']')) {
            if tables.insert(name.to_string(), Table::new()).is_some() {
                return Err(bad("the table is repeated"));
            }
            current = Some(name.to_string());
            continue;
        }
        let (key, first) = line.split_once('=').ok_or_else(|| bad("not a key"))?;
        let mut whole = first.trim().to_string();
        while whole.starts_with('[') && !whole.ends_with(']') {
            let (_, more) = lines.next().ok_or_else(|| bad("the list is not closed"))?;
            if !more.trim().starts_with('#') {
                whole.push_str(more.trim());
            }
        }
        let value = value(&whole).ok_or_else(|| bad("not a string, a list or `missing`"))?;
        let name = current
            .as_ref()
            .ok_or_else(|| bad("the key is in no table"))?;
        let table: &mut Table = tables.get_mut(name).unwrap();
        if table.insert(key.trim().to_string(), value).is_some() {
            return Err(bad("the key is repeated"));
        }
    }
    Ok(tables)
}

// ---------------------------------------------------------------- readers

/// The body under a heading, including deeper headings, or None if there is
/// no such heading outside a code block.
fn section(text: &str, title: &str) -> Option<String> {
    let mut fenced = false;
    let mut found: Option<(usize, String)> = None;
    for line in text.lines() {
        fenced ^= line.starts_with("```");
        let depth = line.bytes().take_while(|&b| b == b'#').count();
        if !fenced && depth > 0 && line[depth..].starts_with(' ') {
            match &found {
                Some((level, _)) if depth <= *level => break,
                None if line[depth..].trim() == title => {
                    found = Some((depth, String::new()));
                    continue;
                }
                _ => {}
            }
        }
        if let Some((_, body)) = &mut found {
            body.push_str(line);
            body.push('\n');
        }
    }
    found.map(|(_, body)| body)
}

/// `name` and `path` of each `[[kind]]` in a Cargo manifest.
fn targets(manifest: &str, kind: &str) -> BTreeMap<String, String> {
    let header = format!("[[{kind}]]");
    let mut out = BTreeMap::new();
    for block in manifest.split("\n[").map(|b| format!("[{b}")) {
        let Some(body) = block.strip_prefix(&header) else {
            continue;
        };
        let get = |key: &str| {
            let mut pairs = body.lines().filter_map(|l| l.split_once('='));
            pairs
                .find(|(k, _)| k.trim() == key)
                .and_then(|p| string(p.1))
        };
        if let (Some(name), Some(path)) = (get("name"), get("path")) {
            out.insert(name, path);
        }
    }
    out
}

/// The `[tasks.name]` table of mise.toml.
fn task(repo: &Repo, name: &str) -> String {
    let text = repo.text("mise.toml");
    let header = format!("\n[tasks.{name}]\n");
    let Some(start) = text.find(&header) else {
        return String::new();
    };
    let body = &text[start + header.len()..];
    body[..body.find("\n[").unwrap_or(body.len())].to_string()
}

/// The tasks that a `run` list names.
fn subtasks(body: &str) -> Vec<&str> {
    body.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .flat_map(|l| l.split("task = \"").skip(1))
        .filter_map(|t| t.split('"').next())
        .collect()
}

/// The quoted `cargo test` commands in a part of mise.toml.
fn test_commands(text: &str) -> Vec<String> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .flat_map(|l| l.split('"'))
        .filter(|c| c.contains("cargo test "))
        .map(str::to_string)
        .collect()
}

/// The `cargo test` commands of a task and of the tasks that it runs.
fn commands(repo: &Repo, name: &str) -> Vec<String> {
    let body = task(repo, name);
    let mut out = test_commands(&body);
    for name in subtasks(&body) {
        out.extend(commands(repo, name));
    }
    out
}

/// Joins each pair of commands that split a target into the tests with a name
/// and those without it, as in `-- NAME` and `-- --skip NAME`. The harness
/// puts every test in exactly one of the two. A command that selects by name
/// without its opposite is reported and left out.
fn joined(commands: &[String]) -> (Vec<String>, Vec<String>) {
    // The command without the names, the names it runs and the names it skips.
    let parts = |command: &str| {
        let (cargo, harness) = command.rsplit_once(" -- ").unwrap_or((command, ""));
        let (mut whole, mut only, mut skip) = (format!("{cargo} --"), Vec::new(), Vec::new());
        let mut words = harness.split_whitespace();
        while let Some(word) = words.next() {
            match word {
                "--skip" => skip.push(words.next().unwrap_or_default().to_string()),
                w if w.starts_with('-') => whole += &format!(" {w}"),
                w => only.push(w.to_string()),
            }
        }
        (whole, only, skip)
    };
    let commands: BTreeSet<&String> = commands.iter().collect();
    let all: Vec<_> = commands.iter().map(|c| parts(c)).collect();
    let (mut out, mut wrong) = (Vec::new(), Vec::new());
    for (command, (whole, only, skip)) in commands.iter().zip(&all) {
        let opposite = (whole.clone(), skip.clone(), only.clone());
        if only.is_empty() && skip.is_empty() {
            out.push(command.to_string());
        } else if only.len() + skip.len() > 1 || !all.contains(&opposite) {
            wrong.push(format!("no command runs what `{command}` leaves out"));
        } else if skip.is_empty() {
            out.push(whole.clone());
        }
    }
    (out, wrong)
}

fn has_word(text: &str, word: &str) -> bool {
    text.split(|c: char| !c.is_alphanumeric() && c != '_')
        .any(|w| w == word)
}

/// The rows of `performance.rs` that must not allocate, and the rest of it.
fn bench_source(repo: &Repo) -> (String, String) {
    let text = repo.text("design/performance.rs");
    let span = text.find("assert_eq!(end - a, 0").and_then(|end| {
        let start = text[..end].rfind("matches!(")?;
        Some((start, end))
    });
    match span {
        Some((a, b)) => (
            text[a..b].to_string(),
            format!("{}{}", &text[..a], &text[b..]),
        ),
        None => (String::new(), text),
    }
}

// ---------------------------------------------------------------- checks

/// Lines of a model that reach outside it, to Occura or to code that uses it.
fn dependence(path: &str, text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (i, line) in text.lines().enumerate() {
        let code = line.split("//").next().unwrap();
        // An indented `use super::` is the model's own test module.
        let parent = code.starts_with("use super::") || code.contains("super::super");
        let word = ["occura", "kit"].into_iter().find(|w| has_word(code, w));
        let reach = word
            .or(code.contains("../src").then_some("../src"))
            .or(code.contains("crate::").then_some("crate::"))
            .or(parent.then_some("super::"));
        if let Some(reach) = reach {
            out.push(format!(
                "{path}:{} uses `{reach}`. A model must not depend on Occura",
                i + 1
            ));
        }
    }
    out
}

/// What is wrong with one item listed under `key`.
fn artifact(repo: &Repo, format: &Table, key: &str, item: &str) -> Vec<String> {
    let listed = |key: &str| match format.get(key) {
        Some(Value::Listed(items)) => items.clone(),
        _ => Vec::new(),
    };
    let base = |path: &str| path.rsplit('/').next().unwrap().to_string();
    let mut out = Vec::new();
    let mut need = |ok: bool, message: String| {
        if !ok {
            out.push(message);
        }
        ok
    };
    match key {
        "source" | "profile" => {
            need(repo.exists(item), format!("{item} does not exist"));
        }
        "model" => {
            if need(repo.exists(item), format!("{item} does not exist")) {
                let file = base(item);
                let include = [
                    format!("#[path = \"{file}\"]"),
                    format!("mod {};", file.trim_end_matches(".rs")),
                ];
                let used = listed("tests").iter().any(|t| {
                    let test = repo.text(&format!("design/{t}.rs"));
                    include.iter().any(|i| test.contains(i))
                });
                need(used, format!("no target under `tests` includes {item}"));
                out.extend(dependence(item, &repo.text(item)));
            }
        }
        "tests" | "upstream" | "sweep" => {
            let declared = targets(&repo.text("design/Cargo.toml"), "test");
            match declared.get(item) {
                None => out.push(format!("design/Cargo.toml has no [[test]] named {item}")),
                Some(path) => {
                    let path = format!("design/{path}");
                    need(repo.exists(&path), format!("{path} does not exist"));
                }
            }
            if key == "sweep" {
                let (run, _) = joined(&commands(repo, "sweeps"));
                let want = format!("--test {item} -- --include-ignored");
                if !run.iter().any(|c| c.ends_with(&want)) {
                    out.push(format!("the sweeps task in mise.toml does not run {item}"));
                }
            }
        }
        "fuzz" => {
            let path = format!("fuzz/fuzz_targets/{item}.rs");
            need(repo.exists(&path), format!("{path} does not exist"));
            let bins = targets(&repo.text("fuzz/Cargo.toml"), "bin");
            need(
                bins.get(item) == Some(&format!("fuzz_targets/{item}.rs")),
                format!("fuzz/Cargo.toml has no [[bin]] for {item}"),
            );
            let seeds = format!("fuzz/seeds/{item}");
            need(
                !repo.names(&seeds).is_empty(),
                format!("{seeds} has no seeds"),
            );
            let want = format!("fuzz run {item} fuzz/corpus/{item} {seeds} ");
            need(
                task(repo, "fuzz").contains(&want),
                format!("the fuzz task in mise.toml does not run {item}"),
            );
            let nightly = repo.text(".github/workflows/fuzz-scheduled.yml");
            need(
                nightly.contains(&format!("- target: {item}\n")),
                format!("the scheduled fuzz workflow does not run {item}"),
            );
            let body = section(&repo.text("docs/testing.md"), "Fuzzing").unwrap_or_default();
            need(
                body.contains(item),
                format!("the Fuzzing section of docs/testing.md does not describe {item}"),
            );
        }
        "bench" => {
            let row = format!("\"{item}");
            let (free, rest) = bench_source(repo);
            need(
                rest.contains(&row),
                format!("design/performance.rs has no {item}* row"),
            );
            need(
                free.contains(&row),
                format!("no {item}* row is asserted to be allocation-free"),
            );
            for kind in ["-time.csv", "-mem.csv"] {
                let recorded = repo.names("design/results").iter().any(|f| {
                    f.ends_with(kind)
                        && repo
                            .text(&format!("design/results/{f}"))
                            .lines()
                            .any(|l| l.starts_with(item))
                });
                need(
                    recorded,
                    format!("no design/results/*{kind} records a {item}* row"),
                );
            }
        }
        "proofs" => {
            let path = format!("formal/{item}.lean");
            need(repo.exists(&path), format!("{path} does not exist"));
            let audit = repo.text("design/proof_audit.rs");
            need(
                audit.lines().any(|l| l.trim() == format!("\"{item}\",")),
                format!("the module list in design/proof_audit.rs omits {item}"),
            );
        }
        "testing" | "verification" | "performance" | "architecture" => {
            let doc = format!("docs/{key}.md");
            let Some(body) = section(&repo.text(&doc), item) else {
                return vec![format!("{doc} has no section \"{item}\"")];
            };
            need(
                !body.trim().is_empty(),
                format!("section \"{item}\" of {doc} is empty"),
            );
            let mentions: Vec<String> = match key {
                "testing" => listed("model").iter().map(|m| base(m)).collect(),
                "verification" => {
                    let modules = listed("proofs");
                    modules.iter().map(|m| format!("{m}.lean")).collect()
                }
                _ => Vec::new(),
            };
            for name in mentions {
                need(
                    body.contains(&name),
                    format!("section \"{item}\" of {doc} does not mention {name}"),
                );
            }
            if key == "architecture" {
                let profiles = listed("profile");
                need(
                    profiles.is_empty()
                        || profiles
                            .iter()
                            .any(|p| body.contains(&format!("({})", base(p)))),
                    format!("section \"{item}\" of {doc} does not link the profile"),
                );
            }
        }
        _ => unreachable!("{key} is in KEYS"),
    }
    out
}

fn heading(repo: &Repo, profile: &[String], title: &str) -> Vec<String> {
    let bodies: Vec<String> = profile
        .iter()
        .filter_map(|p| section(&repo.text(p), title))
        .collect();
    if bodies.is_empty() {
        vec![format!("{} has no section \"{title}\"", profile.join(", "))]
    } else if bodies.iter().all(|b| b.trim().is_empty()) {
        vec![format!("section \"{title}\" of the profile is empty")]
    } else {
        Vec::new()
    }
}

/// Every key of `keys` is present, and either holds what it names or gives a
/// reason why there is nothing.
fn check_table(
    name: &str,
    table: &Table,
    keys: &[(&str, &str)],
    check: impl Fn(&str, &str) -> Vec<String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for &(key, hint) in keys {
        match table.get(key) {
            None => out.push(format!("[{name}] {key}: not listed. Name {hint}")),
            Some(Value::Missing(reason)) if reason.split_whitespace().count() < 5 => out.push(
                format!("[{name}] {key}: \"{reason}\" does not explain why it is missing"),
            ),
            Some(Value::Missing(_)) => {}
            Some(Value::Listed(items)) if items.is_empty() => {
                out.push(format!("[{name}] {key}: the list is empty. Name {hint}"))
            }
            Some(Value::Listed(items)) => {
                for item in items {
                    let found = check(key, item).into_iter();
                    out.extend(found.map(|m| format!("[{name}] {key}: {m}")));
                }
            }
        }
    }
    for key in table.keys() {
        if !keys.iter().any(|k| k.0 == key) {
            out.push(format!("[{name}] {key}: unknown key"));
        }
    }
    out
}

/// Files that exist but that no format lists under `key`.
fn unclaimed(
    tables: &BTreeMap<String, Table>,
    key: &str,
    found: impl IntoIterator<Item = String>,
) -> Vec<String> {
    let mut owners: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (name, table) in tables {
        if let Some(Value::Listed(items)) = table.get(key) {
            for item in items {
                owners.entry(item).or_default().push(name);
            }
        }
    }
    let mut out = Vec::new();
    for item in found {
        match owners.get(item.as_str()).map_or(&[][..], |o| &o[..]) {
            [] => out.push(format!(
                "{item} belongs to no format in design/formats.toml"
            )),
            [_] => {}
            many => out.push(format!("{item} belongs to {}", many.join(" and "))),
        }
    }
    out
}

/// The jobs of a workflow with their lines.
fn jobs(text: &str) -> Vec<(String, Vec<String>)> {
    let mut out: Vec<(String, Vec<String>)> = Vec::new();
    for line in text.lines().skip_while(|l| *l != "jobs:").skip(1) {
        let line = line.split(" #").next().unwrap().trim_end();
        let name = line.strip_prefix("  ").and_then(|l| l.strip_suffix(':'));
        match (name.filter(|n| !n.starts_with([' ', '#'])), out.last_mut()) {
            (Some(name), _) => out.push((name.to_string(), Vec::new())),
            (None, Some((_, lines))) => lines.push(line.trim().to_string()),
            (None, None) => {}
        }
    }
    out
}

/// The tasks that a workflow runs by name or through a matrix of them.
fn tasks_run(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for (_, lines) in jobs(text) {
        let bare = || lines.iter().map(|l| l.trim_start_matches("- "));
        for name in bare().filter_map(|l| l.strip_prefix("run: mise run ")) {
            if name == "${{ matrix.task }}" {
                out.extend(bare().filter_map(|l| l.strip_prefix("task: ").map(str::to_string)));
            } else {
                out.push(name.to_string());
            }
        }
    }
    out
}

/// The tasks that are not among `runs`, neither by name nor by all their parts.
fn not_run(repo: &Repo, name: &str, runs: &[String]) -> Vec<String> {
    if runs.iter().any(|r| r == name) {
        return Vec::new();
    }
    // Only a task that consists of other tasks can be run in parts.
    let body = task(repo, name);
    let list = body.lines().find(|l| l.starts_with("run = "));
    let parts = list.map(subtasks).unwrap_or_default();
    let quotes = list.map_or(0, |l| l.matches('"').count());
    if parts.is_empty() || quotes != 2 * parts.len() {
        return vec![name.to_string()];
    }
    let missing = parts.iter().map(|part| not_run(repo, part, runs));
    missing.collect::<Vec<_>>().concat()
}

/// The lines of ci.yml that decide which runs replace others, what runs, and
/// what counts as passed, in order. A pull request must run everything whatever
/// the lookup finds. A skipped `ci` could count as passed, so a run that may
/// skip it has another name for it.
const DECIDES: [&str; 19] = [
    "group: ${{ github.workflow }}-${{ github.event_name }}-${{ github.ref == 'refs/heads/main' && github.run_id || github.ref }}",
    "cancel-in-progress: true",
    "found: ${{ steps.find.outputs.found }}",
    "if: github.event_name == 'push' && startsWith(github.ref, 'refs/heads/') && github.ref != 'refs/heads/main'",
    r#"number=$(gh api -X GET "$pulls" -f state=open -f head="$HEAD" --jq '.[0].number // empty') || exit 0"#,
    r#"[ -n "$number" ] || exit 0"#,
    r#"now=$(gh api "$pulls/$number" --jq '[.state, .head.repo.full_name, .head.sha, .mergeable] | map(tostring) | join(" ")') || exit 0"#,
    r#""open $GITHUB_REPOSITORY $GITHUB_SHA true")"#,
    r#"echo found=true >> "$GITHUB_OUTPUT""#,
    r#""open $GITHUB_REPOSITORY $GITHUB_SHA false") exit 0 ;;"#,
    "if: github.event_name == 'pull_request' || needs.covered.outputs.found != 'true'",
    "- run: mise run ${{ matrix.task }}",
    "if: failure()",
    "if-no-files-found: ignore",
    "if: github.event_name == 'pull_request' || needs.covered.outputs.found != 'true'",
    "- run: mise run python",
    "name: ${{ github.event_name == 'pull_request' && 'ci' || 'branch-ci' }}",
    "if: always() && (github.event_name == 'pull_request' || needs.covered.outputs.found != 'true')",
    r#"- run: echo "$NEEDS" | jq --exit-status 'length > 0 and all(.[]; .result == "success")'"#,
];

/// Branches and pull requests run ci.yml, and its last job, `ci`, stands for
/// all of it.
fn one_result(repo: &Repo) -> Vec<String> {
    let mut out = Vec::new();
    let dir = ".github/workflows";
    for file in repo.names(dir) {
        let text = repo.text(&format!("{dir}/{file}"));
        if file != "ci.yml" && text.contains("pull_request") {
            out.push(format!(
                "{dir}/{file}: only ci.yml may run on a pull request"
            ));
        }
    }
    let text = repo.text(&format!("{dir}/ci.yml"));
    if !text.contains("\non:\n  push:\n  pull_request:\n  workflow_dispatch:\npermissions:\n") {
        out.push(format!(
            "{dir}/ci.yml does not start on every push and pull request"
        ));
    }
    let words = ["if:", "||", "exclude", "continue-on-error", "group:"];
    let more = ["cancel-in-progress", "mise run", "jq ", "found", "open $"];
    let mut found = text
        .lines()
        .map(|l| l.split(" #").next().unwrap().trim())
        .filter(|l| !l.starts_with('#'))
        .filter(|l| words.iter().chain(&more).any(|w| l.contains(w)));
    let mut listed = DECIDES.into_iter();
    loop {
        let (line, due) = (found.next(), listed.next());
        if line != due {
            let [line, due] = [line, due].map(|l| l.unwrap_or("the end"));
            out.push(format!(
                "{dir}/ci.yml has `{line}` where DECIDES in design/formats.rs has `{due}`"
            ));
            break;
        }
        if line.is_none() {
            break;
        }
    }
    let jobs = jobs(&text);
    let last = jobs.iter().find(|j| j.0 == "ci");
    let needs = last.and_then(|j| j.1.iter().find_map(|l| l.strip_prefix("needs: ")));
    for (name, _) in jobs.iter().filter(|j| j.0 != "ci") {
        if !needs.is_some_and(|n| has_word(n, name)) {
            out.push(format!("{dir}/ci.yml: the job ci does not need {name}"));
        }
    }
    out
}

/// ci.yml must run every task of `mise run verify`. Workflows may run more.
fn workflows(repo: &Repo) -> Vec<String> {
    let dir = ".github/workflows";
    let mut out = Vec::new();
    for file in repo.names(dir) {
        for (i, line) in repo.text(&format!("{dir}/{file}")).lines().enumerate() {
            if has_word(line, "cargo") {
                out.push(format!(
                    "{dir}/{file}:{} calls cargo directly. Use a mise task",
                    i + 1
                ));
            }
        }
    }
    let manifest = repo.text("Cargo.toml");
    let minimum = manifest
        .lines()
        .find_map(|l| l.strip_prefix("rust-version = "))
        .and_then(string)
        .unwrap_or_default();
    if !task(repo, "msrv").contains(&format!("version = \"{minimum}.0\"")) {
        out.push(format!(
            "the msrv task in mise.toml does not use Rust {minimum}, the rust-version in Cargo.toml"
        ));
    }
    // A scheduled run comes too late for a pull request, so it does not count.
    let mut runs = tasks_run(&repo.text(&format!("{dir}/ci.yml")));
    let mut next = 0;
    while next < runs.len() {
        let body = task(repo, &runs[next]);
        let parts = subtasks(&body).into_iter().map(str::to_string);
        let new: Vec<String> = parts.filter(|p| !runs.contains(p)).collect();
        runs.extend(new);
        next += 1;
    }
    let verify = task(repo, "verify");
    let tasks = subtasks(&verify);
    if tasks.is_empty() {
        out.push("mise.toml has no verify task that lists others".to_string());
    }
    for name in tasks {
        let missing = not_run(repo, name, &runs).into_iter();
        out.extend(missing.map(|name| format!("ci.yml does not run `mise run {name}`")));
    }
    out.extend(one_result(repo));
    let mut tests = commands(repo, "verify");
    out.extend(joined(&tests).1);
    tests.sort();
    let twice = tests.windows(2).filter(|w| w[0] == w[1]);
    out.extend(twice.map(|w| format!("`mise run verify` runs `{}` twice", w[0])));
    out
}

/// One line for each thing that is missing or not wired in.
fn check(repo: &Repo) -> Vec<String> {
    let Some(text) = repo.read("design/formats.toml") else {
        return vec!["design/formats.toml does not exist".to_string()];
    };
    let tables = match parse(&text) {
        Ok(tables) => tables,
        Err(message) => return vec![message],
    };
    let mut out = Vec::new();
    for (name, table) in &tables {
        if name == "shared" {
            let keys = KEYS.into_iter();
            let keys: Vec<_> = keys.filter(|k| SHARED.contains(&k.0)).collect();
            out.extend(check_table(name, table, &keys, |key, item| {
                artifact(repo, table, key, item)
            }));
        } else if let Some(format) = name.strip_suffix(".headings") {
            let profile = match tables.get(format).and_then(|t| t.get("profile")) {
                Some(Value::Listed(items)) => items.clone(),
                _ => Vec::new(),
            };
            out.extend(check_table(name, table, &HEADINGS, |_, title| {
                heading(repo, &profile, title)
            }));
        } else {
            out.extend(check_table(name, table, &KEYS, |key, item| {
                artifact(repo, table, key, item)
            }));
            if !tables.contains_key(&format!("{name}.headings")) {
                out.push(format!("[{name}.headings]: no such table"));
            }
        }
    }
    let under = |dir: &'static str| {
        let names = repo.names(dir).into_iter();
        names.map(move |f| format!("{dir}/{f}"))
    };
    out.extend(unclaimed(&tables, "source", under("src/recurrence")));
    let models = under("design").filter(|f| f.ends_with("_reference.rs"));
    out.extend(unclaimed(&tables, "model", models));
    let fuzz = repo.names("fuzz/fuzz_targets").into_iter();
    let fuzz = fuzz.map(|f| f.trim_end_matches(".rs").to_string());
    out.extend(
        unclaimed(&tables, "fuzz", fuzz)
            .into_iter()
            .map(|m| format!("fuzz target {m}")),
    );
    out.extend(workflows(repo));
    out
}

#[test]
fn every_format_is_complete() {
    let missing = check(&Repo::new());
    assert!(missing.is_empty(), "\n{}\n", missing.join("\n"));
}

// ---------------------------------------------------------------- the gate itself

fn edit(repo: &mut Repo, path: &str, from: &str, to: &str) {
    let text = repo.text(path);
    assert!(text.contains(from), "{path} has no {from:?}");
    repo.edits
        .insert(path.to_string(), Some(text.replace(from, to)));
}

/// What the edits add to the gate's output. A format that is still being
/// built fails `every_format_is_complete` and nothing else.
fn added(repo: &Repo) -> Vec<String> {
    let before = check(&Repo::new());
    let mut after = check(repo);
    after.retain(|m| !before.contains(m));
    // Line numbers depend on unrelated edits to the files.
    let unnumbered = |m: String| {
        let parts = m.split(':');
        let parts = parts.map(|p| p.trim_start_matches(|c: char| c.is_ascii_digit()));
        parts.collect::<Vec<_>>().join(":")
    };
    after.into_iter().map(unnumbered).collect()
}

/// Break one requirement at a time. The gate must report exactly that.
#[test]
fn each_requirement_is_enforced() {
    let manifest = "design/formats.toml";
    let case = |edits: &[(&str, &str, &str)], want: &[&str]| {
        let mut repo = Repo::new();
        for &(path, from, to) in edits {
            edit(&mut repo, path, from, to);
        }
        assert_eq!(added(&repo), want, "{edits:?}");
    };
    let gone = |paths: &[&str], want: &[&str]| {
        let mut repo = Repo::new();
        for path in paths {
            assert!(repo.exists(path), "{path}");
            repo.edits.insert(path.to_string(), None);
        }
        assert_eq!(added(&repo), want, "{paths:?}");
    };
    let new = |path: &str, text: &str, want: &[&str]| {
        let mut repo = Repo::new();
        assert!(!repo.exists(path), "{path}");
        repo.edits.insert(path.to_string(), Some(text.to_string()));
        assert_eq!(added(&repo), want, "{path}");
    };

    // The manifest speaks for every format, and never by silence.
    case(
        &[(manifest, "fuzz = \"cron\"\n", "")],
        &[
            "[cron] fuzz: not listed. Name its fuzz targets",
            "fuzz target cron belongs to no format in design/formats.toml",
        ],
    );
    case(
        &[(
            manifest,
            "proofs = \"CronCycle\"",
            "proofs = { missing = \"todo\" }",
        )],
        &["[cron] proofs: \"todo\" does not explain why it is missing"],
    );
    case(
        &[(manifest, "bench = \"cron_\"", "bench = []")],
        &["[cron] bench: the list is empty. Name the prefixes of its benchmark rows"],
    );
    case(
        &[(manifest, "sweep = \"cron\"", "sweeps = \"cron\"")],
        &[
            "[cron] sweep: not listed. Name the test targets whose ignored tests CI runs",
            "[cron] sweeps: unknown key",
        ],
    );
    new(
        "src/recurrence/jscalendar/mod.rs",
        "",
        &["src/recurrence/jscalendar belongs to no format in design/formats.toml"],
    );
    case(
        &[(
            manifest,
            "source = \"src/recurrence/cron\"",
            "source = \"src/recurrence/temporal\"",
        )],
        &[
            "src/recurrence/cron belongs to no format in design/formats.toml",
            "src/recurrence/temporal belongs to cron and temporal",
        ],
    );

    // Profile.
    case(
        &[("docs/temporal.md", "## Not covered\n", "## Limits\n")],
        &["[temporal.headings] not_covered: docs/temporal.md has no section \"Not covered\""],
    );

    // Independent model.
    gone(
        &["design/temporal_reference.rs"],
        &["[temporal] model: design/temporal_reference.rs does not exist"],
    );
    case(
        &[(
            "design/temporal_reference.rs",
            "use std::ops::Range;",
            "use occura::recurrence::Instant;",
        )],
        &["[temporal] model: design/temporal_reference.rs: uses `occura`. A model must not depend on Occura"],
    );
    case(
        &[(
            "design/temporal_reference.rs",
            "use std::ops::Range;",
            "use super::Instant;",
        )],
        &["[temporal] model: design/temporal_reference.rs: uses `super::`. A model must not depend on Occura"],
    );
    case(
        &[(
            "design/temporal.rs",
            "#[path = \"temporal_reference.rs\"]",
            "",
        )],
        &["[temporal] model: no target under `tests` includes design/temporal_reference.rs"],
    );
    new(
        "design/iso_reference.rs",
        "",
        &["design/iso_reference.rs belongs to no format in design/formats.toml"],
    );

    // Test targets.
    case(
        &[(
            "design/Cargo.toml",
            "name = \"temporal_server\"",
            "name = \"server\"",
        )],
        &["[temporal] upstream: design/Cargo.toml has no [[test]] named temporal_server"],
    );
    case(
        &[(
            "mise.toml",
            "--test cron -- --include-ignored",
            "--test cron",
        )],
        &["[cron] sweep: the sweeps task in mise.toml does not run cron"],
    );

    // Fuzzing.
    gone(
        &["fuzz/fuzz_targets/cron.rs"],
        &["[cron] fuzz: fuzz/fuzz_targets/cron.rs does not exist"],
    );
    case(
        &[("fuzz/Cargo.toml", "name = \"cron\"", "name = \"crons\"")],
        &["[cron] fuzz: fuzz/Cargo.toml has no [[bin]] for cron"],
    );
    case(
        &[("mise.toml", "fuzz run cron ", "fuzz run parse ")],
        &["[cron] fuzz: the fuzz task in mise.toml does not run cron"],
    );
    case(
        &[(
            ".github/workflows/fuzz-scheduled.yml",
            "- target: cron\n",
            "- target: parse\n",
        )],
        &["[cron] fuzz: the scheduled fuzz workflow does not run cron"],
    );
    case(
        &[("mise.toml", "fuzz run batch ", "fuzz run parse ")],
        &["[shared] fuzz: the fuzz task in mise.toml does not run batch"],
    );
    let seeds: Vec<String> = Repo::new()
        .names("fuzz/seeds/cron")
        .iter()
        .map(|f| format!("fuzz/seeds/cron/{f}"))
        .collect();
    gone(
        &seeds.iter().map(String::as_str).collect::<Vec<_>>(),
        &["[cron] fuzz: fuzz/seeds/cron has no seeds"],
    );

    // Benchmarks.
    case(
        &[("design/performance.rs", "| \"cron_", "| \"job_")],
        &["[cron] bench: no cron_* row is asserted to be allocation-free"],
    );
    case(
        &[(manifest, "bench = \"cron_\"", "bench = \"crontab_\"")],
        &[
            "[cron] bench: design/performance.rs has no crontab_* row",
            "[cron] bench: no crontab_* row is asserted to be allocation-free",
            "[cron] bench: no design/results/*-time.csv records a crontab_* row",
            "[cron] bench: no design/results/*-mem.csv records a crontab_* row",
        ],
    );

    // Proofs.
    gone(
        &["formal/Temporal.lean"],
        &["[temporal] proofs: formal/Temporal.lean does not exist"],
    );
    case(
        &[("design/proof_audit.rs", "\"CronCycle\",\n", "")],
        &["[cron] proofs: the module list in design/proof_audit.rs omits CronCycle"],
    );

    // Documents.
    case(
        &[("docs/testing.md", "\n## Cron\n", "\n## Crontab\n")],
        &["[cron] testing: docs/testing.md has no section \"Cron\""],
    );
    case(
        &[("docs/performance.md", "\n## Temporal specs\n", "\n## T\n")],
        &["[temporal] performance: docs/performance.md has no section \"Temporal specs\""],
    );
    case(
        &[("docs/verification.md", "/CronCycle.lean", "/Cycle.lean")],
        &["[cron] verification: section \"Cron cycle and cross-format sets\" of docs/verification.md does not mention CronCycle.lean"],
    );
    case(
        &[("docs/architecture.md", "(cron.md)", "(engine.md)")],
        &["[cron] architecture: section \"Formats keep their semantics\" of docs/architecture.md does not link the profile"],
    );

    // CI and local runs.
    case(
        &[(
            "Cargo.toml",
            "rust-version = \"1.85\"",
            "rust-version = \"1.86\"",
        )],
        &["the msrv task in mise.toml does not use Rust 1.86, the rust-version in Cargo.toml"],
    );
    case(
        &[(".github/workflows/ci.yml", "- task: proofs", "- os: proofs")],
        &["ci.yml does not run `mise run proofs`"],
    );
    case(
        &[(
            ".github/workflows/ci.yml",
            "run: mise run python",
            "run: mise run python\n      - run: cargo test",
        )],
        &[".github/workflows/ci.yml: calls cargo directly. Use a mise task"],
    );
    let ci = ".github/workflows/ci.yml";
    const TASK: &str = DECIDES[11];
    let decides = |line: &str, due: &str| {
        format!("{ci} has `{line}` where DECIDES in design/formats.rs has `{due}`")
    };
    // A part of a group, a group that gains a command of its own, and a matrix
    // that no step reads.
    case(
        &[(ci, "- task: sweep-temporal-heavy\n", "")],
        &["ci.yml does not run `mise run sweep-temporal-heavy`"],
    );
    // platforms.yml also runs this one, but only nightly.
    case(
        &[(ci, "mise run python", "true")],
        &[
            "ci.yml does not run `mise run python`",
            &decides(DECIDES[16], DECIDES[15]),
        ],
    );
    let weekly = "jobs:\n  a:\n    steps:\n      - run: mise run proofs\n";
    let mut repo = Repo::new();
    edit(&mut repo, ci, "- task: proofs", "- os: proofs");
    let extra = ".github/workflows/extra.yml".to_string();
    repo.edits.insert(extra, Some(weekly.to_string()));
    assert_eq!(added(&repo), ["ci.yml does not run `mise run proofs`"]);
    case(
        &[(
            "mise.toml",
            "run = [{ task = \"crate\" }, ",
            "run = [\"true\", { task = \"crate\" }, ",
        )],
        &["ci.yml does not run `mise run check`"],
    );
    case(
        &[(ci, "mise run ${{ matrix.task }}", "true")],
        &[
            "ci.yml does not run `mise run fmt`",
            "ci.yml does not run `mise run clippy`",
            "ci.yml does not run `mise run test`",
            "ci.yml does not run `mise run package`",
            "ci.yml does not run `mise run design`",
            "ci.yml does not run `mise run host`",
            "ci.yml does not run `mise run wasm`",
            "ci.yml does not run `mise run wasm-demo`",
            "ci.yml does not run `mise run sweep-fixed`",
            "ci.yml does not run `mise run sweep-temporal`",
            "ci.yml does not run `mise run sweep-temporal-heavy`",
            "ci.yml does not run `mise run bench`",
            "ci.yml does not run `mise run msrv`",
            "ci.yml does not run `mise run no-std`",
            "ci.yml does not run `mise run proofs`",
            "ci.yml does not run `mise run verus`",
            "ci.yml does not run `mise run kani-types`",
            "ci.yml does not run `mise run fuzz`",
            &decides("if: failure()", TASK),
        ],
    );

    case(
        &[(
            "mise.toml",
            "run = [{ task = \"bindings\" }, { task = \"bench\" }, ",
            "run = [{ task = \"bindings\" },\n# { task = \"bench\" },\n",
        )],
        &["ci.yml does not run `mise run bench`"],
    );
    case(
        &[(ci, "  pull_request:\n", "")],
        &[".github/workflows/ci.yml does not start on every push and pull request"],
    );
    case(
        &[(ci, "  python:\n", "  extra: # note\n  python:\n")],
        &[".github/workflows/ci.yml: the job ci does not need extra"],
    );

    // The one required result.
    case(
        &[(
            ci,
            "needs: [covered, linux, python]",
            "needs: [covered, linux]",
        )],
        &[".github/workflows/ci.yml: the job ci does not need python"],
    );
    let covered = "needs.covered.outputs.found != 'true'";
    let runs = format!("if: github.event_name == 'pull_request' || {covered}");
    let last = format!("if: always() && (github.event_name == 'pull_request' || {covered})");
    let named = "name: ${{ github.event_name == 'pull_request' && 'ci' || 'branch-ci' }}";
    let verdict = DECIDES[18];
    for (from, to, line, due) in [
        // A pull request's result must not depend on the lookup.
        ("if: always() && (github.event_name == 'pull_request' || needs.covered.outputs.found != 'true')", "if: always() && needs.covered.outputs.found != 'true'", "if: always() && needs.covered.outputs.found != 'true'", &*last),
        ("if: github.event_name == 'push' && ", "if: ", "if: startsWith(github.ref, 'refs/heads/') && github.ref != 'refs/heads/main'", DECIDES[3]),
        ("if: always() &&", "if: success() &&", "if: success() && (github.event_name == 'pull_request' || needs.covered.outputs.found != 'true')", &*last),
        (" || 'branch-ci' }}", " || 'ci' }}", "name: ${{ github.event_name == 'pull_request' && 'ci' || 'ci' }}", named),
        // Nothing may leave out a step or a job, or hide its failure.
        ("      - run: mise run python\n", "      - run: mise run python\n        if: false\n", "if: false", named),
        ("        include:\n          - task: fuzz\n", "        exclude:\n          - task: fuzz\n        include:\n          - task: fuzz\n", "exclude:", TASK),
        ("    name: python (", "    continue-on-error: true\n    name: python (", "continue-on-error: true", &*runs),
        ("        env:\n          NEEDS:", "        continue-on-error: true\n        env:\n          NEEDS:", "continue-on-error: true", "the end"),
        ("== \"success\")'", "== \"success\")' || true", &*format!("{verdict} || true"), verdict),
        // Only the lookup may answer that a pull request covers a push.
        ("found: ${{ steps.find.outputs.found }}", "found: true", "found: true", DECIDES[2]),
        ("$GITHUB_SHA false\") exit 0 ;;", "$GITHUB_SHA false\")", "\"open $GITHUB_REPOSITORY $GITHUB_SHA false\")", DECIDES[9]),
        // Runs on main are not cancelled.
        ("github.ref == 'refs/heads/main' && github.run_id || github.ref", "github.ref", "group: ${{ github.workflow }}-${{ github.event_name }}-${{ github.ref }}", DECIDES[0]),
    ] {
        case(&[(ci, from, to)], &[&decides(line, due)]);
    }
    new(
        ".github/workflows/extra.yml",
        "on: pull_request\n",
        &[".github/workflows/extra.yml: only ci.yml may run on a pull request"],
    );

    // The halves of the Temporal sweep must stay opposites.
    let run = "cargo test --profile sweep --manifest-path design/Cargo.toml --locked --test temporal -- --include-ignored";
    let left_out = |rest: &str| format!("no command runs what `{run} {rest}` leaves out");
    let unswept = "[temporal] sweep: the sweeps task in mise.toml does not run temporal";
    case(
        &[("mise.toml", "ignored props::heavy::", "ignored props::")],
        &[
            unswept,
            &left_out("--skip props::heavy::"),
            &left_out("props::"),
        ],
    );
    case(
        &[(
            "mise.toml",
            "ignored --skip props::heavy::",
            "ignored props::heavy::",
        )],
        &[
            unswept,
            &left_out("props::heavy::"),
            &format!("`mise run verify` runs `{run} props::heavy::` twice"),
        ],
    );
}

// ---------------------------------------------------------------- ignored tests

struct Ignored {
    file: String,
    name: String,
}

/// The Rust files under the directories.
fn sources(repo: &Repo, dirs: &[&str]) -> Vec<String> {
    fn walk(repo: &Repo, dir: &str, out: &mut Vec<String>) {
        for name in repo.names(dir) {
            let path = format!("{dir}/{name}");
            if name.ends_with(".rs") {
                out.push(path);
            } else if name != "target" {
                walk(repo, &path, out);
            }
        }
    }
    let mut out = Vec::new();
    for dir in dirs {
        walk(repo, dir, &mut out);
    }
    out
}

/// The name that a line declares with `fn`.
fn declared(line: &str) -> Option<&str> {
    let (_, after) = line.split_once("fn ")?;
    let end = after.find(|c: char| !c.is_alphanumeric() && c != '_' && c != '$');
    Some(&after[..end.unwrap_or(after.len())])
}

/// Every test marked `#[ignore]` under `src/`, `tests/` and `design/`. The
/// attribute must start its line, and the next `fn` names the test.
fn ignored_tests(repo: &Repo) -> Vec<Ignored> {
    let mut out = Vec::new();
    for file in sources(repo, &["src", "tests", "design"]) {
        let mut pending = false;
        for line in repo.text(&file).lines().map(str::trim) {
            pending |= line.starts_with("#[ignore");
            let Some(name) = declared(line) else { continue };
            if std::mem::take(&mut pending) {
                out.push(Ignored {
                    file: file.clone(),
                    name: name.to_string(),
                });
            }
        }
    }
    out
}

/// The matching rule. A quoted `cargo test` command in mise.toml runs an
/// ignored test if all of these hold:
///
/// * it passes `--ignored` or `--include-ignored` after `--`;
/// * its crate has the test's file: `--manifest-path design/Cargo.toml` for
///   `design/`, and no manifest path for `src/` and `tests/`;
/// * its target has the file: `--lib` is `src/`, `--test NAME` is
///   `tests/NAME.rs` or the path of that target in design/Cargo.toml, and no
///   target option is the whole crate;
/// * it has no name filter, or the filter is part of the function name.
///
/// So a command without a filter runs every ignored test of its target. Names
/// after `--` count only as a pair of opposites, see [`joined`].
/// `uv run OPTIONS -- cargo test ..` counts as the cargo command it wraps.
fn runs(repo: &Repo, command: &str, test: &Ignored) -> bool {
    let mut words: Vec<&str> = command.split_whitespace().collect();
    if words.starts_with(&["uv", "run"]) {
        let wrapped = words
            .iter()
            .position(|w| *w == "--")
            .map_or(words.len(), |i| i + 1);
        words.drain(..wrapped);
    }
    let Some(("cargo", "test")) = words.first().copied().zip(words.get(1).copied()) else {
        return false;
    };
    let dashes = words.iter().position(|w| *w == "--").unwrap_or(words.len());
    let (cargo, harness) = words.split_at(dashes);
    if !harness
        .iter()
        .any(|w| ["--ignored", "--include-ignored"].contains(w))
    {
        return false;
    }
    let (mut manifest, mut lib, mut target, mut filter) = (None, false, None, None);
    let mut rest = cargo[2..].iter().copied();
    while let Some(word) = rest.next() {
        match word {
            "--manifest-path" => manifest = rest.next(),
            "--test" => target = rest.next(),
            "--lib" => lib = true,
            "--profile" | "--features" => {
                rest.next();
            }
            w if !w.starts_with('-') => filter = Some(w),
            _ => {}
        }
    }
    let design = test.file.starts_with("design/");
    if design != (manifest == Some("design/Cargo.toml")) {
        return false;
    }
    let in_target = match target {
        _ if lib => test.file.starts_with("src/"),
        Some(t) if design => targets(&repo.text("design/Cargo.toml"), "test")
            .get(t)
            .is_some_and(|p| test.file == format!("design/{p}")),
        Some(t) => test.file == format!("tests/{t}.rs"),
        None => true,
    };
    in_target && filter.is_none_or(|f| test.name.contains(f))
}

fn orphans(repo: &Repo) -> Vec<String> {
    let mise = repo.text("mise.toml");
    let (commands, _) = joined(&test_commands(&mise));
    ignored_tests(repo)
        .iter()
        .filter(|test| !commands.iter().any(|c| runs(repo, c, test)))
        .map(|test| {
            format!(
                "{}: no mise task runs the ignored test {}",
                test.file, test.name
            )
        })
        .collect()
}

#[test]
fn every_ignored_test_is_run() {
    let found = orphans(&Repo::new());
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn an_orphaned_ignored_test_is_reported() {
    let mut repo = Repo::new();
    // Split so that this file does not contain the attribute at a line start.
    let text = concat!("#[test]\n#[", "ignore]\nfn nobody_runs_this() {}\n");
    repo.edits
        .insert("tests/orphan.rs".to_string(), Some(text.to_string()));
    assert_eq!(
        orphans(&repo),
        ["tests/orphan.rs: no mise task runs the ignored test nobody_runs_this"]
    );

    let mut repo = Repo::new();
    let mise = repo
        .text("mise.toml")
        .replace("--test audit -- --include-ignored", "--test audit");
    repo.edits.insert("mise.toml".to_string(), Some(mise));
    let found = orphans(&repo);
    assert!(
        found.iter().any(|m| m.ends_with("every_utc_midnight")),
        "{found:#?}"
    );
}

/// The harness attribute, split so that this file does not contain it.
const PROOF: &str = concat!("kani::", "proof");

/// The Kani harnesses of every crate, by file, and what cannot be read. The
/// attribute must be on its own line, and the next `fn` names the harness. A
/// macro that writes a harness takes the name as its first argument.
fn harnesses(repo: &Repo) -> (Vec<(String, String)>, Vec<String>) {
    let (mut out, mut unread) = (Vec::new(), Vec::new());
    let dirs = [
        "src", "tests", "design", "host", "bindings", "fuzz", "spikes",
    ];
    for file in sources(repo, &dirs) {
        let text = repo.text(&file);
        let (mut pending, mut rules) = (false, "");
        for line in text.lines().map(str::trim) {
            if let Some(rest) = line.strip_prefix("macro_rules! ") {
                rules = rest.trim_end_matches([' ', '{']);
            }
            if line.contains(PROOF) && !line.starts_with("//") {
                if pending || !line.starts_with("#[") || line.contains("fn ") {
                    unread.push(format!("{file}: cannot read the harness at `{line}`"));
                }
                pending = true;
                continue;
            }
            let Some(name) = declared(line) else { continue };
            if !std::mem::take(&mut pending) {
                continue;
            }
            if !name.starts_with('$') {
                out.push((file.clone(), name.to_string()));
                continue;
            }
            let calls: Vec<_> = text.split(&format!("{rules}!(")).skip(1).collect();
            if calls.is_empty() || text.contains(&format!("{rules}! ")) {
                unread.push(format!("{file}: cannot read the harnesses of {rules}!"));
            }
            for call in calls {
                let end = call.find([',', ')']).unwrap_or(call.len());
                out.push((file.clone(), call[..end].trim().to_string()));
            }
        }
        if pending {
            unread.push(format!("{file}: a harness attribute has no function"));
        }
    }
    (out, unread)
}

/// Harnesses that no ignored test of design/kani.rs passes to Kani, and names
/// that two harnesses share, because one test cannot stand for both.
fn unrun(repo: &Repo) -> Vec<String> {
    let runner = repo.text("design/kani.rs");
    let (mut pending, mut inside) = (false, false);
    let mut bodies = String::new();
    for line in runner.lines() {
        pending |= line.starts_with("#[ignore");
        if line.starts_with("fn ") {
            inside = std::mem::take(&mut pending);
        }
        if inside && !line.trim_start().starts_with("//") {
            bodies.push_str(line.trim());
        }
        inside &= line != "}";
    }
    // The name in a comparison, or as the text of a check, runs nothing.
    let named = |name: &str| {
        let quoted = format!("\"{name}\"");
        bodies.match_indices(&quoted).any(|(at, _)| {
            let after = bodies[at + quoted.len()..].trim_start_matches([',', ' ']);
            !bodies[..at].trim_end().ends_with("==")
                && !["\"SUCCESS\"", "\"SATISFIED\""]
                    .iter()
                    .any(|status| after.starts_with(status))
        })
    };
    let (found, mut out) = harnesses(repo);
    let mut seen = BTreeSet::new();
    for (file, name) in &found {
        if !seen.insert(name) {
            out.push(format!("{file}: another harness is named {name}"));
        } else if !named(name) {
            out.push(format!(
                "{file}: no test in design/kani.rs runs the harness {name}"
            ));
        }
    }
    out
}

#[test]
fn every_kani_harness_is_run() {
    let repo = Repo::new();
    let (names, _) = harnesses(&repo);
    for name in ["unix_public", "product_clock_hms", "part_assembly"] {
        assert!(names.iter().any(|(_, n)| n == name), "{name} is not found");
    }
    let found = unrun(&repo);
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_kani_harness_without_a_runner_test_is_reported() {
    let case = |path: &str, text: String, expected: &[&str]| {
        let mut repo = Repo::new();
        repo.edits.insert(path.to_string(), Some(text));
        assert_eq!(unrun(&repo), expected);
    };
    let missing = "src/orphan.rs: no test in design/kani.rs runs the harness";
    case(
        "src/orphan.rs",
        format!(
            "#[{PROOF}]\n#[kani::unwind(3)]\nfn alone() {{}}\n\
             macro_rules! many {{\n($name:ident) => {{\n#[{PROOF}]\nfn $name() {{}}\n}};\n}}\n\
             many!(first);\nmany!(second);\n"
        ),
        &["alone", "first", "second"]
            .map(|name| format!("{missing} {name}"))
            .each_ref()
            .map(String::as_str),
    );
    // The text of a check in the runner has this name.
    case(
        "src/orphan.rs",
        format!("#[{PROOF}]\nfn interior() {{}}\n"),
        &[&format!("{missing} interior")],
    );
    case(
        "host/src/orphan.rs",
        format!("#[{PROOF}]\nfn unix_public() {{}}\n"),
        &["host/src/orphan.rs: another harness is named unix_public"],
    );
    case(
        "src/orphan.rs",
        format!("use {PROOF};\n"),
        &[
            &format!("src/orphan.rs: cannot read the harness at `use {PROOF};`"),
            "src/orphan.rs: a harness attribute has no function",
        ],
    );
    case(
        "src/orphan.rs",
        format!(
            "macro_rules! m {{\n($n:ident) => {{\n#[{PROOF}]\nfn $n() {{}}\n}};\n}}\nm! {{ a }}\n"
        ),
        &["src/orphan.rs: cannot read the harnesses of m!"],
    );

    let runner = |from: &str, to: &str| {
        let text = Repo::new().text("design/kani.rs");
        assert_eq!(text.matches(from).count(), 1, "{from}");
        text.replace(from, to)
    };
    case(
        "design/kani.rs",
        runner(
            "collector(\"collector_page\")",
            "// \"collector_page\"\ncollector(\"other\")",
        ),
        &["design/collector.rs: no test in design/kani.rs runs the harness collector_page"],
    );
    case(
        "design/kani.rs",
        runner("        \"product_clock_indices\",\n", ""),
        &["src/recurrence/period.rs: no test in design/kani.rs runs the harness product_clock_indices"],
    );
}

/// The verification flags, from the list that Cargo.toml gives the compiler.
/// `mise run clippy` refuses a flag that is not in it.
fn flags(repo: &Repo) -> Vec<String> {
    let manifest = repo.text("Cargo.toml");
    let list = manifest.split_once("check-cfg = [").unwrap().1;
    let names = list.split_once(']').unwrap().0.split("'cfg(").skip(1);
    names
        .filter_map(|rest| Some(rest.split_once(")'")?.0.to_string()))
        .collect()
}

/// How the task `kani-types` differs from what Kani compiles: in the flags,
/// which it tries one by one after a build without any, or in the nightly.
fn mistyped(repo: &Repo) -> Vec<String> {
    let body = task(repo, "kani-types");
    let tried: BTreeSet<&str> = body
        .lines()
        .filter_map(|line| line.strip_prefix("for flag in ")?.strip_suffix("; do"))
        .flat_map(str::split_whitespace)
        .collect();
    let flags = flags(repo);
    let expected: BTreeSet<&str> = flags
        .iter()
        .map(String::as_str)
        .filter(|flag| flag.starts_with("occura_"))
        .chain(["''"])
        .collect();
    let rust = |name: &str| {
        let tools = task(repo, name);
        let line = tools.lines().find(|line| line.starts_with("rust = "));
        line.map(str::to_string)
    };
    let mut out: Vec<String> = expected
        .symmetric_difference(&tried)
        .map(|flag| format!("kani-types and Cargo.toml differ in the flag {flag}"))
        .collect();
    let nightly = rust("kani.tools");
    if nightly.is_none() || nightly != rust("kani-types.tools") {
        out.push("kani-types and kani use different versions of Rust".to_string());
    }
    out
}

#[test]
fn the_type_check_covers_every_flag_with_the_nightly_of_kani() {
    let mut repo = Repo::new();
    assert_eq!(mistyped(&repo), [""; 0]);
    let differs = |flag: &str| format!("kani-types and Cargo.toml differ in the flag {flag}");
    edit(
        &mut repo,
        "Cargo.toml",
        "'cfg(occura_rank)'",
        "'cfg(occura_rank)', 'cfg(occura_new)'",
    );
    assert_eq!(mistyped(&repo), [differs("occura_new")]);

    let mut repo = Repo::new();
    edit(&mut repo, "mise.toml", "in '' occura_loop ", "in ");
    assert_eq!(mistyped(&repo), [differs("''"), differs("occura_loop")]);

    let mut repo = Repo::new();
    let types = "[tasks.kani-types.tools]\nrust = { version = \"nightly-";
    edit(&mut repo, "mise.toml", types, &format!("{types}1"));
    assert_eq!(
        mistyped(&repo),
        ["kani-types and kani use different versions of Rust"]
    );
}

/// Whether a `cfg` condition can hold only if one of the names is set.
fn requires(condition: &str, names: &[&str]) -> bool {
    let condition = condition.trim();
    let Some((operator, rest)) = condition.split_once('(') else {
        return names.contains(&condition);
    };
    let inner = rest.strip_suffix(')').unwrap_or(rest);
    let mut depth = 0;
    let mut parts = inner.trim_end_matches(',').split(|c| {
        depth += i32::from(c == '(') - i32::from(c == ')');
        c == ',' && depth == 0
    });
    match operator {
        "all" => parts.any(|part| requires(part, names)),
        "any" => parts.all(|part| requires(part, names)),
        _ => false,
    }
}

/// Uses of a verification flag that can change shipped code. Allowed in `src/`:
///
/// * a whole item at the left margin that only a verification or test build
///   has. For Kani it cannot be a `use`, implement a trait or take a name that
///   shipped code of the same file uses. Any of these could change the code
///   around it. `mod transition` also has a feature that turns it on;
/// * on shipped code, `cfg_attr` with a contract, which generates no code that
///   the function can observe, or with a compiler feature for the whole crate;
/// * a Verus `proof!` block, which is erased.
///
/// Cargo.toml cannot have a table for a target with such a flag.
///
/// It reads lines as rustfmt writes them. docs/verification.md lists what it
/// does not see.
fn altered(repo: &Repo) -> Vec<String> {
    const CONTRACTS: [&str; 6] = [
        "kani::loop_invariant(",
        "kani::loop_modifies(",
        "verus_verify",
        "vstd::prelude::verus_verify",
        "verus_spec(",
        "feature(",
    ];
    // An `impl` has no name of its own.
    const ITEMS: [&str; 9] = [
        "fn",
        "mod",
        "struct",
        "enum",
        "trait",
        "type",
        "const",
        "static",
        "macro_rules",
    ];
    const QUALIFIERS: [&str; 4] = ["mut", "unsafe", "async", "extern"];
    // Passes an item at the left margin. Returns its first line without
    // attributes, and whether it implements a trait.
    fn skip<'a>(lines: &mut impl Iterator<Item = &'a str>) -> (&'a str, bool) {
        let (mut item, mut implements) = ("", false);
        for line in lines {
            let code = line.trim_start().trim_start_matches("unsafe ");
            implements |= code.starts_with("impl") && code.contains(" for ");
            let margin = !line.starts_with([' ', '#', '/']) && !line.is_empty();
            if margin && item.is_empty() {
                item = line;
            }
            if margin && line.ends_with(['}', ';']) {
                break;
            }
        }
        (item, implements)
    }
    let flags = flags(repo);
    let flagged = |text: &str| flags.iter().any(|flag| has_word(text, flag));
    let kani: Vec<&str> = flags
        .iter()
        .map(String::as_str)
        .filter(|flag| *flag != "verus_keep_ghost")
        .collect();
    let mut out: Vec<String> = repo
        .text("Cargo.toml")
        .lines()
        .filter(|line| line.trim_start().starts_with("[target") && flagged(line))
        .map(|line| format!("Cargo.toml: `{line}` can change shipped code"))
        .collect();
    for file in sources(repo, &["src"]) {
        let text = repo.text(&file);
        let mut lines = text.lines().peekable();
        // Names of the Kani items, and the lines of code that is not a test.
        let (mut names, mut shipped) = (Vec::new(), Vec::new());
        while let Some(line) = lines.next() {
            if line.trim_start().starts_with("//") {
                continue;
            }
            let mut attribute = line.trim().to_string();
            if attribute.starts_with("#[cfg") || attribute.starts_with("#![cfg") {
                let open = |text: &str| text.matches('[').count() > text.matches(']').count();
                while open(&attribute) {
                    let Some(next) = lines.next() else { break };
                    attribute.push_str(next.trim());
                }
            }
            // Any other use of Kani or Verus does not compile without it.
            if !flagged(&attribute) || !attribute.contains("cfg") {
                let condition = line
                    .strip_prefix("#[cfg(")
                    .and_then(|rest| rest.strip_suffix(")]"));
                if line == "#[test]" || condition.is_some_and(|c| requires(c, &["test"])) {
                    skip(&mut lines);
                } else {
                    shipped.push(attribute);
                }
                continue;
            }
            let next = lines.peek().map_or("", |next| next.trim());
            let fine = if let Some((_, rest)) = attribute.split_once("cfg_attr(") {
                // The condition ends at the first comma outside parentheses.
                let mut depth = 0;
                let end = rest.find(|c| {
                    depth += i32::from(c == '(') - i32::from(c == ')');
                    c == ',' && depth == 0
                });
                let then = end.map_or("", |end| rest[end + 1..].trim_start());
                CONTRACTS.iter().any(|contract| then.starts_with(contract))
            } else if !attribute.starts_with("#[cfg(") {
                false
            } else if line.starts_with(' ') {
                attribute == "#[cfg(verus_keep_ghost)]" && next.starts_with("proof! {")
            } else {
                let condition = attribute
                    .strip_prefix("#[cfg(")
                    .and_then(|rest| rest.strip_suffix(")]"))
                    .unwrap_or_default();
                if kani.iter().any(|flag| has_word(condition, flag)) {
                    let (item, implements) = skip(&mut lines);
                    let mut words = item
                        .split(|c: char| !c.is_alphanumeric() && c != '_')
                        .filter(|word| !word.is_empty())
                        .skip_while(|word| !ITEMS.contains(word))
                        .skip_while(|word| QUALIFIERS.contains(word) || ITEMS.contains(word));
                    let test = requires(condition, &["test"]);
                    if !test {
                        names.extend(words.next().map(str::to_string));
                    }
                    let import = has_word(item, "use");
                    let only: Vec<_> = kani.iter().copied().chain(["test"]).collect();
                    requires(condition, &only) && (test || !(import || implements))
                } else {
                    requires(condition, &["verus_keep_ghost"])
                        || (condition == r#"any(feature = "iana", verus_keep_ghost)"#
                            && next == "mod transition;")
                }
            };
            if !fine {
                out.push(format!("{file}: `{attribute}` can change shipped code"));
            }
        }
        for name in names {
            if shipped.iter().any(|line| has_word(line, &name)) {
                out.push(format!("{file}: shipped code uses `{name}`, a Kani item"));
            }
        }
    }
    out
}

#[test]
fn verification_flags_do_not_change_shipped_code() {
    let repo = Repo::new();
    let flags = flags(&repo);
    for flag in ["kani", "verus_keep_ghost", "occura_loop"] {
        assert!(flags.iter().any(|name| name == flag), "{flag} is not found");
    }
    let found = altered(&repo);
    assert!(found.is_empty(), "{found:#?}");
}

#[test]
fn a_verification_flag_in_shipped_code_is_reported() {
    let changed = |path: &str, text: &str| {
        let mut repo = Repo::new();
        let path = path.to_string();
        repo.edits.insert(path, Some(text.to_string()));
        altered(&repo).len()
    };
    let reported = |text: &str| changed("src/added.rs", text);
    let manifest = Repo::new().text("Cargo.toml");
    for (condition, count) in [("kani", 1), ("all(unix, occura_loop)", 1), ("unix", 0)] {
        let table = format!("{manifest}\n[target.'cfg({condition})'.dependencies]\n");
        assert_eq!(changed("Cargo.toml", &table), count, "{condition}");
    }
    for text in [
        "fn a() {\n    #[cfg(kani)]\n    seen += 1;\n}\n",
        "fn a() {\n    #[cfg(all(kani, occura_loop))]\n    let w = 0;\n}\n",
        "fn a() {\n    #[cfg(not(kani))]\n    let w = 0;\n}\n",
        "fn a() {\n    if cfg!(kani) {}\n}\n",
        "fn a() {\n    #[cfg(verus_keep_ghost)]\n    let w = 0;\n}\n",
        "struct A {\n    #[cfg(kani)]\n    seen: u8,\n}\n",
        "#[cfg_attr(kani, derive(PartialEq))]\nstruct A;\n",
        "#[cfg_attr(\n    all(kani, occura_loop),\n    derive(PartialEq)\n)]\nstruct A;\n",
        "#[cfg(not(all(kani, occura_small_set)))]\nuse alloc::collections::BTreeSet;\n",
        "#[cfg(all(kani, occura_small_set))]\nuse query_set::BTreeSet;\n",
        "#[cfg(kani)]\npub(crate) use query_set::BTreeSet;\n",
        "#[cfg(not(kani))]\nfn a() {}\n",
        "#[cfg(any(kani, feature = \"iana\"))]\nfn a() {}\n",
        "#[cfg(all(unix, any(occura_loop, unix)))]\nfn a() {}\n",
        "#[cfg(any(feature = \"iana\", verus_keep_ghost))]\nmod other;\n",
        "#[cfg(kani)]\nimpl Drop for Plan {\n    fn drop(&mut self) {}\n}\n",
        "#[cfg(kani)]\nmod b {\n    impl Drop for Plan {}\n}\n",
        // It hides a name that comes from a glob import.
        "use c::*;\n#[cfg(kani)]\nfn jan(y: i32) -> i64 {\n    0\n}\nfn a() {\n    jan(1);\n}\n",
        "use c::*;\nfn a() -> u8 {\n    N\n}\n#[cfg(kani)]\npub(super) const N: u8 = 1;\n",
        "use c::*;\n#[cfg(kani)]\nconst fn jan() {}\nfn a() {\n    jan();\n}\n",
        "#[cfg(kani)]\nmacro_rules! matches {\n    () => {};\n}\nfn a() {\n    matches!(1, 1);\n}\n",
        // The item ends before the function.
        "#[cfg(kani)]\nmod b;\nfn a() {\n    #[cfg(kani)]\n    c();\n}\n",
    ] {
        assert_eq!(reported(text), 1, "{text}");
    }
    for text in [
        "#[cfg(kani)]\n#[path = \"b.rs\"]\nmod b;\n",
        "#[cfg(all(kani, not(feature = \"iana\")))]\nmod b {\n    #[cfg(kani)]\n    use c;\n}\n",
        "#[cfg(all(test, not(kani)))]\nmod tests {}\n",
        "#[cfg(any(test, all(kani, occura_loop)))]\nfn a() {}\n#[test]\nfn b() {\n    a();\n}\n",
        "#[cfg(kani)]\nimpl Plan {\n    fn probe(&self) {}\n}\n",
        "fn a() {\n    #[cfg_attr(\n        all(kani, occura_loop),\n        kani::loop_invariant(i < 3)\n    )]\n    while i < 3 {}\n}\n",
        "fn a() {\n    #[cfg(verus_keep_ghost)]\n    proof! {\n    }\n}\n",
        "// Kani: kani\n",
    ] {
        assert_eq!(reported(text), 0, "{text}");
    }
}

/// Harnesses whose name is part of another. Kani runs every harness whose name
/// contains the one it is given, and the runner expects one.
fn ambiguous(repo: &Repo) -> Vec<String> {
    let (found, _) = harnesses(repo);
    let mut out = Vec::new();
    for (_, name) in &found {
        for (_, other) in &found {
            if other != name && other.contains(name.as_str()) {
                out.push(format!("Kani also runs {other} for {name}"));
            }
        }
    }
    out
}

#[test]
fn no_kani_harness_name_is_part_of_another() {
    let mut repo = Repo::new();
    assert_eq!(ambiguous(&repo), [""; 0]);
    repo.edits.insert(
        "src/orphan.rs".to_string(),
        Some(format!("#[{PROOF}]\nfn unix_publi() {{}}\n")),
    );
    assert_eq!(
        ambiguous(&repo),
        ["Kani also runs unix_public for unix_publi"]
    );
}

/// Functions that only Kani compiles, and the others, in one file of `src/`.
fn compiled_by_kani<'a>(repo: &Repo, text: &'a str) -> [BTreeSet<&'a str>; 2] {
    let flags = flags(repo);
    let kani: Vec<&str> = flags
        .iter()
        .map(String::as_str)
        .filter(|flag| *flag != "verus_keep_ghost")
        .collect();
    let [mut harness, mut shipped] = [BTreeSet::new(), BTreeSet::new()];
    // Whether the item at the left margin is one, and whether its code began.
    let (mut inside, mut begun) = (false, false);
    for line in text.lines().filter(|l| !l.trim_start().starts_with("//")) {
        let condition = line
            .strip_prefix("#[cfg(")
            .and_then(|rest| rest.strip_suffix(")]"));
        inside |= condition.is_some_and(|c| requires(c, &kani));
        if let Some(name) = declared(line).filter(|name| !name.starts_with('$')) {
            if inside {
                harness.insert(name);
            } else {
                shipped.insert(name);
            }
        }
        let margin = !line.starts_with([' ', '#']) && !line.is_empty();
        begun |= margin;
        if margin && begun && line.ends_with(['}', ';']) {
            (inside, begun) = (false, false);
        }
    }
    [harness, shipped]
}

/// Differences between the functions that only Kani compiles in the files of
/// `mise run mutants`, and the names that .cargo/mutants.toml excludes there.
/// `cargo test` cannot catch a mutant in such a function.
fn mutated_harnesses(repo: &Repo) -> Vec<String> {
    let settings = repo.text(".cargo/mutants.toml");
    let (_, examined) = settings.split_once("examine_globs = [").unwrap();
    let (examined, _) = examined.split_once(']').unwrap();
    let mut out = Vec::new();
    for file in examined.split('"').skip(1).step_by(2) {
        let name = file.rsplit('/').next().unwrap().replace('.', "\\.");
        let excluded: BTreeSet<&str> = settings
            .split_once(&format!("'{name}:.*\\b("))
            .and_then(|(_, rest)| rest.split_once(")\\b'"))
            .map(|(names, _)| names.split('|').collect())
            .unwrap_or_default();
        let text = repo.text(file);
        let [harness, shipped] = compiled_by_kani(repo, &text);
        let missing = harness.difference(&excluded);
        out.extend(missing.map(|f| format!("{file}: {f} is not excluded")));
        let other = excluded.difference(&harness);
        out.extend(other.map(|f| format!("{file}: {f} is excluded, but only Kani code may be")));
        let both = harness.intersection(&shipped);
        out.extend(both.map(|f| format!("{file}: {f} is also the name of a shipped function")));
    }
    out
}

#[test]
fn mutation_testing_skips_exactly_the_kani_functions() {
    let mut repo = Repo::new();
    let found = mutated_harnesses(&repo);
    assert!(found.is_empty(), ".cargo/mutants.toml: {found:#?}");
    let settings = repo.text(".cargo/mutants.toml");
    let file = "src/recurrence/period.rs";
    for (from, to, expected) in [
        ("|valid_day)", ")", "valid_day is not excluded"),
        (
            "|valid_day)",
            "|valid_day|product)",
            "product is excluded, but only Kani code may be",
        ),
    ] {
        assert_eq!(settings.matches(from).count(), 1);
        let edited = Some(settings.replace(from, to));
        repo.edits.insert(".cargo/mutants.toml".to_string(), edited);
        assert_eq!(mutated_harnesses(&repo), [format!("{file}: {expected}")]);
    }
    repo.edits.clear();
    let text = repo.text(file) + "\nfn valid_day() {}\n";
    repo.edits.insert(file.to_string(), Some(text));
    assert_eq!(
        mutated_harnesses(&repo),
        [format!(
            "{file}: valid_day is also the name of a shipped function"
        )]
    );
}

/// Combinations of query, COUNT, EXDATE and RDATE that no `page_part!` in
/// query.rs has, and parts whose name does not say their values.
fn missing_page_parts(repo: &Repo) -> Vec<String> {
    let text = repo.text("src/recurrence/query.rs");
    let calls: Vec<String> = text
        .split("\npage_part!(")
        .skip(1)
        .filter_map(|call| call.split_once(')'))
        .map(|(call, _)| call.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect();
    let mut expected = Vec::new();
    for (past, query) in [(false, "between"), (true, "resume")] {
        for count in [1, 2] {
            for (exclude, add, dates) in [
                (false, false, "_plain"),
                (false, true, "_add"),
                (true, false, "_exclude"),
                (true, true, "_both"),
            ] {
                expected.push(format!(
                    "page_{query}_{count}{dates}, {past}, {count}, {exclude}, {add}"
                ));
            }
        }
    }
    let body = "filtered_values::<false, false, false, true>($past, $count, $exclude, $add);";
    if !text.contains(body) {
        return vec!["query.rs passes the values of a part in another order".to_string()];
    }
    let missing = expected.iter().filter(|part| !calls.contains(part));
    let other = calls.iter().filter(|call| !expected.contains(call));
    missing
        .map(|part| format!("query.rs has no part ({part})"))
        .chain(other.map(|call| format!("query.rs has a wrong part ({call})")))
        .collect()
}

#[test]
fn the_page_parts_cover_every_combination() {
    let mut repo = Repo::new();
    assert_eq!(missing_page_parts(&repo), [""; 0]);
    let text = repo.text("src/recurrence/query.rs");
    let part = "page_part!(page_resume_2_add, true, 2, false, true);";
    assert!(text.contains(part));
    for (edit, wrong) in [
        ("", None),
        (
            "page_part!(page_resume_2_add, true, 1, false, true);",
            Some("query.rs has a wrong part (page_resume_2_add, true, 1, false, true)"),
        ),
    ] {
        let edited = Some(text.replace(part, edit));
        repo.edits
            .insert("src/recurrence/query.rs".to_string(), edited);
        let mut expected = vec!["query.rs has no part (page_resume_2_add, true, 2, false, true)"];
        expected.extend(wrong);
        assert_eq!(missing_page_parts(&repo), expected);
    }
    let edited = Some(text.replace(
        "($past, $count, $exclude, $add)",
        "($past, $count, $add, $exclude)",
    ));
    repo.edits
        .insert("src/recurrence/query.rs".to_string(), edited);
    assert_eq!(missing_page_parts(&repo).len(), 1);
}

/// What docs/verification.md says of a harness in design/unproved.rs.
const NOT_PROVED: &str = "not currently proved on the nightly runner";

/// Entries of the list that name no harness or issue, and harnesses on which
/// the list and docs/verification.md differ. The statement belongs in the
/// section with the harness's command.
fn misreported(repo: &Repo, list: &[Unproved]) -> Vec<String> {
    let (found, _) = harnesses(repo);
    let doc = repo.text("docs/verification.md");
    // The harnesses that a paragraph says are not proved, by section.
    let stated = |section: &str| -> Vec<(String, String)> {
        section
            .split("\n\n")
            .map(|p| p.split_whitespace().collect::<Vec<_>>().join(" "))
            .filter(|p| p.contains(NOT_PROVED))
            .flat_map(|p| {
                let quoted = p.split('`').skip(1).step_by(2);
                let names: Vec<_> = quoted.map(|name| (name.to_string(), p.clone())).collect();
                names
            })
            .collect()
    };
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    for &Unproved { harness, issue, .. } in list {
        if !seen.insert(harness) {
            out.push(format!("{harness} is listed twice"));
        }
        if !found.iter().any(|(_, name)| name == harness) {
            out.push(format!("{harness} is not a harness"));
        }
        if issue == 0 {
            out.push(format!("{harness} has no issue"));
        }
        let command = format!("--test kani {harness} ");
        let link = format!("[#{issue}](");
        let said = doc
            .split("\n#")
            .filter(|section| section.contains(&command))
            .flat_map(stated)
            .any(|(name, paragraph)| name == harness && paragraph.contains(&link));
        if !said {
            out.push(format!(
                "docs/verification.md does not say at {harness} that it is {NOT_PROVED}, with #{issue}"
            ));
        }
    }
    for (name, _) in stated(&doc) {
        if found.iter().any(|(_, n)| *n == name) && !seen.contains(name.as_str()) {
            out.push(format!(
                "docs/verification.md says that {name} is {NOT_PROVED}, but it is not listed"
            ));
        }
    }
    out
}

#[test]
fn unproved_harnesses_are_reported_in_the_document() {
    let found = misreported(&Repo::new(), UNPROVED);
    assert!(found.is_empty(), "design/unproved.rs: {found:#?}");
}

#[test]
fn a_wrong_entry_for_an_unproved_harness_is_reported() {
    let mut repo = Repo::new();
    let doc = |statement: &str| {
        format!("### One\n\ncargo test --test kani unix_public -- --ignored\n\n{statement}\n\n### Two\n")
    };
    let entry = |harness, issue| Unproved {
        harness,
        issue,
        cause: Cause::Memory,
        defect: None,
    };
    let mut case = |text: String, list: &[Unproved], expected: &[&str]| {
        repo.edits
            .insert("docs/verification.md".to_string(), Some(text));
        assert_eq!(misreported(&repo, list), expected);
    };
    let good = "`unix_public` is not currently\nproved on the nightly runner ([#7](x)).";
    let unsaid =
        format!("docs/verification.md does not say at unix_public that it is {NOT_PROVED}");
    case(doc(good), &[entry("unix_public", 7)], &[]);
    case(
        doc(""),
        &[entry("unix_public", 7)],
        &[&format!("{unsaid}, with #7")],
    );
    // The statement in another section, and with another issue.
    case(
        doc("") + "\n" + good,
        &[entry("unix_public", 7)],
        &[&format!("{unsaid}, with #7")],
    );
    case(
        doc(good),
        &[entry("unix_public", 8)],
        &[&format!("{unsaid}, with #8")],
    );
    case(
        doc(&good.replace("#7", "#0")),
        &[entry("unix_public", 0)],
        &["unix_public has no issue"],
    );
    case(
        doc(good).replace("unix_public", "no_such"),
        &[entry("no_such", 7)],
        &["no_such is not a harness"],
    );
    case(
        doc(good),
        &[entry("unix_public", 7), entry("unix_public", 7)],
        &["unix_public is listed twice"],
    );
    case(
        doc(good),
        &[],
        &[&format!(
            "docs/verification.md says that unix_public is {NOT_PROVED}, but it is not listed"
        )],
    );
}

/// Name every unproved harness in the job summary, then ask GitHub for the
/// issues. Only the answer `open` passes, so an API error does not.
#[test]
#[ignore = "needs gh and network access"]
fn unproved_issues_are_open() {
    let mut summary = String::from("### Kani harnesses that are not proved\n\n");
    for e in UNPROVED {
        summary += &format!("* `{}`: {}, {}\n", e.harness, e.cause, e.status());
    }
    if UNPROVED.is_empty() {
        summary += "None is listed.\n";
    }
    eprintln!("{summary}");
    if let Some(path) = std::env::var_os("GITHUB_STEP_SUMMARY") {
        std::fs::write(path, &summary).expect("write the job summary");
    }
    let issues: BTreeSet<u32> = UNPROVED.iter().map(|e| e.issue).collect();
    let wrong: Vec<_> = issues.into_iter().filter_map(not_open).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Why an issue does not count as open.
fn not_open(issue: u32) -> Option<String> {
    let path = format!("repos/chaptersix/occura/issues/{issue}");
    let output = std::process::Command::new("gh")
        .args(["api", &path, "--jq", ".state"])
        .output()
        .expect("run gh");
    let state = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if output.status.success() && state == "open" {
        return None;
    }
    let error = String::from_utf8_lossy(&output.stderr);
    Some(format!("#{issue}: {state} {}", error.trim()))
}

/// The entry that docs/formats.md gives to start from names everything a
/// format needs, so the gate's output for it is the list of work.
#[test]
fn the_playbook_entry_is_a_checklist() {
    let playbook = Repo::new().text("docs/formats.md");
    let entry = playbook
        .split("```toml\n")
        .nth(1)
        .and_then(|t| t.split("```").next())
        .expect("docs/formats.md has a toml block");
    let entry = entry
        .replace("<format>", "jscalendar")
        .replace("<Format>", "JSCalendar");
    let mut repo = Repo::new();
    let manifest = repo.text("design/formats.toml") + "\n" + &entry;
    repo.edits
        .insert("design/formats.toml".to_string(), Some(manifest));
    let found = added(&repo);
    assert!(
        found
            .iter()
            .all(|m| m.starts_with("[jscalendar") && !m.contains("not listed")),
        "{found:#?}"
    );
    // The shared architecture section exists, so it lacks only the link.
    for (table, keys) in [
        ("jscalendar", &KEYS[..]),
        ("jscalendar.headings", &HEADINGS[..]),
    ] {
        for (key, _) in keys {
            let start = format!("[{table}] {key}: ");
            assert!(found.iter().any(|m| m.starts_with(&start)), "{start}");
        }
    }
}
