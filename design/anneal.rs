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
    verify(
        1,
        &["is_leap_year"],
        &["Captured", "Gregorian", "Scalar", "LeapCapture", "LeapUnit"],
        &["Occura.Mir.leapUnit"],
    );
}

// Build the model dependencies from source in the fresh capture directory.
// The seek check must not rely on cached oleans from a previous core audit.
fn model_imports(formal: &Path, name: &str, order: &mut Vec<String>) {
    if name == "Std" || order.iter().any(|module| module == name) {
        return;
    }
    let source = fs::read_to_string(formal.join(format!("{name}.lean"))).unwrap();
    for import in source
        .lines()
        .filter_map(|line| line.strip_prefix("import "))
    {
        model_imports(formal, import.trim(), order);
    }
    order.push(name.to_owned());
}

fn capture(
    profile: u64,
    selected: &[&str],
    modules: &[&str],
) -> (std::path::PathBuf, std::ffi::OsString, String) {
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
    let mut flags = Vec::new();
    let floor_seek = selected == ["recurrence::period::Grid::seek"];
    if floor_seek {
        // Calendar seek assumes the checked day maps to its civil month.
        flags.extend(["--assume-stub", "recurrence::period::month"]);
    }
    let numeric = selected.contains(&"recurrence::rule::reference_fits");
    if numeric {
        flags.extend(["--cfg", "occura_loop"]);
    }
    let recurrence = selected.iter().any(|s| s.starts_with("recurrence::"));
    if recurrence {
        flags.extend(["--cfg", r#"feature="recurrence""#]);
        for file in [
            "src/recurrence/calendar.rs",
            "src/recurrence/mod.rs",
            "src/recurrence/period.rs",
            "src/recurrence/query.rs",
            "src/recurrence/resolution.rs",
            "src/recurrence/rule.rs",
            "src/recurrence/zone.rs",
        ] {
            flags.extend(["--source-file", file]);
        }
    }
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
                "--edition",
                "2021",
                "--overflow-checks",
            ])
            .args(flags)
            .args(selected.iter().flat_map(|name| ["--select", *name])),
    );
    let data: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("capture.json")).unwrap()).unwrap();
    assert_eq!(
        data["compiler"]["commit"],
        "f8a08b688cbe60acc386ed1fbd1b7cbaaf5576b1"
    );
    assert_eq!(data["selected"].as_array().unwrap().len(), selected.len());
    for (index, name) in selected.iter().enumerate() {
        assert_eq!(data["selected"][index]["path"], *name);
        assert_eq!(data["selected"][index]["body_index"], index);
    }
    assert!(data["unsupported"].as_array().unwrap().is_empty());
    assert_eq!(data["configuration"]["overflow_checks"], true);
    assert_eq!(data["configuration"]["target"], "x86_64-unknown-linux-gnu");
    assert_eq!(data["configuration"]["opt_level"], 0);
    assert_eq!(data["configuration"]["debug_assertions"], false);
    assert_eq!(data["configuration"]["panic"], "unwind");
    let cfg = if numeric {
        serde_json::json!([r#"feature="recurrence""#, "occura_loop"])
    } else if recurrence {
        serde_json::json!([r#"feature="recurrence""#])
    } else {
        serde_json::json!([])
    };
    assert_eq!(data["configuration"]["cfg"], cfg);
    assert_eq!(data["program"]["mir_profile_version"], profile);
    if floor_seek {
        let bodies = data["program"]["bodies"].as_array().unwrap();
        assert_eq!(bodies.len(), 2);
        assert_eq!(bodies[0]["blocks"].as_array().unwrap().len(), 13);
        assert_eq!(bodies[1]["is_external"], true);
        assert_eq!(
            bodies[1]["identity"],
            "rust-path-v1::recurrence::period::month"
        );
    }

    let formal = root.join("formal");
    let path = env::join_paths([&out, &libs]).unwrap();
    let mut reports = String::new();
    for &name in modules {
        let source = match name {
            "Captured" => out.join("Captured.lean"),
            _ if floor_seek && formal.join(format!("{name}.lean")).is_file() => {
                formal.join(format!("{name}.lean"))
            }
            "Occurrences" | "Optimization" | "Gregorian" | "Series" | "Civil" | "Clock"
            | "DateBounds" | "January" | "MonthSum" | "DateTime" | "BasicUTC" | "Positive"
            | "ClockSelector" | "ClockList" | "Periods" | "WeekNumber" | "Denotation"
            | "Candidates" | "Product" | "Axes" | "Fields" | "Clipping" | "Positions"
            | "Transitions" | "Resolution" | "ZoneTable" => formal.join(format!("{name}.lean")),
            _ => formal.join("anneal").join(format!("{name}.lean")),
        };
        let log = run(Command::new("lean")
            .current_dir(&formal)
            .env("LEAN_PATH", &path)
            .arg("-j1")
            .arg("-DwarningAsError=true")
            .arg("-R")
            .arg(source.parent().unwrap())
            .arg("-o")
            .arg(out.join(format!("{name}.olean")))
            .arg(&source));
        reports.push_str(&log);
    }
    (out, path, reports)
}

fn verify(profile: u64, selected: &[&str], modules: &[&str], theorems: &[&str]) {
    assert!(!theorems.is_empty());
    let (out, path, reports) = capture(profile, selected, modules);
    let formal = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("formal");
    for theorem in theorems {
        assert!(
            reports.lines().any(
                |line| line == format!("'{theorem}' depends on axioms: [propext]")
                    || line == format!("'{theorem}' depends on axioms: [propext, Quot.sound]")
                    || line
                        == format!(
                        "'{theorem}' depends on axioms: [propext, Classical.choice, Quot.sound]"
                    )
            ),
            "{reports}"
        );
    }
    eprintln!("{reports}Capture and proofs in {}", out.display());

    // Replay the requested theorems and their dependencies with a second checker.
    let prefix = run(Command::new("lean")
        .current_dir(&formal)
        .arg("--print-prefix"));
    let bin = Path::new(prefix.trim()).join("bin");
    let export = out.join("unit.ndjson");
    let status = Command::new(bin.join("leanexport"))
        .current_dir(&formal)
        .env("LEAN_PATH", &path)
        .args(modules)
        .arg("--")
        .args(theorems)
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

#[test]
#[ignore = "requires the experimental Anneal v2 libraries and nightly rustc-dev"]
fn civil_date_and_january() {
    verify(
        2,
        &[
            "is_leap_year",
            "days_in_month",
            "recurrence::calendar::jan",
            "recurrence::calendar::date",
        ],
        &[
            "Captured",
            "Series",
            "January",
            "Wide",
            "JanOps",
            "Gregorian",
            "Scalar",
            "JanBranch",
            "JanUnit",
            "CivilEntry",
            "CivilCompare",
            "Civil",
            "DateBounds",
            "YearOps",
            "YearStep",
            "YearSearch",
            "YearOrigin",
            "DayIndex",
            "Month",
            "DateUnit",
            "MonthLookup",
            "MonthTest",
            "MonthAdvance",
            "MonthLoop",
            "DateFields",
            "DateReturn",
            "CivilUnit",
            "JanRun",
        ],
        &[
            "Occura.Wide.january",
            "Occura.Jan.branches",
            "Occura.Jan.january",
            "Occura.Conversion.firstReturn",
            "Occura.Conversion.firstIteration",
            "Occura.Conversion.yearSearch",
            "Occura.Conversion.dayIndex",
            "Occura.Conversion.monthLoop",
            "Occura.Conversion.date",
            "Occura.Conversion.ordinalToDate",
            "Occura.JanRun.samples",
        ],
    );
}

#[test]
#[ignore = "requires the experimental Anneal v2 libraries and nightly rustc-dev"]
fn unix_seconds() {
    verify(
        2,
        &["recurrence::calendar::Instant::unix_seconds"],
        &[
            "Captured",
            "Gregorian",
            "Series",
            "Civil",
            "Clock",
            "Wide",
            "UnixSeconds",
        ],
        &["Occura.Unix.unixSeconds"],
    );
}

#[test]
#[ignore = "requires the experimental Anneal v2 libraries and nightly rustc-dev"]
fn unix_input() {
    verify(
        2,
        &["recurrence::calendar::Instant::checked_unix"],
        &[
            "Captured",
            "Gregorian",
            "Series",
            "Civil",
            "Clock",
            "Wide",
            "UnixGuard",
            "UnixInput",
        ],
        &["Occura.Input.convert"],
    );
}

#[test]
#[ignore = "requires the experimental Anneal v2 libraries and nightly rustc-dev"]
fn civil_tick() {
    verify(
        2,
        &[
            "is_leap_year",
            "days_in_month",
            "is_valid_date",
            "recurrence::calendar::jan",
            "recurrence::calendar::days_before_month",
            "recurrence::calendar::decimal_pair",
            "recurrence::calendar::local_fields",
            "recurrence::calendar::local_status",
            "recurrence::calendar::parse_basic",
            "recurrence::calendar::civil_tick",
            "recurrence::rule::clock_status",
        ],
        &[
            "Captured",
            "Gregorian",
            "Series",
            "Civil",
            "Clock",
            "Wide",
            "DateTime",
            "BasicUTC",
            "ByteOps",
            "DecimalOps",
            "Scalar",
            "ParserFrame",
            "Month",
            "DateUnit",
            "DayGuard",
            "MonthCall",
            "ValidUnit",
            "StatusOps",
            "StatusUnit",
            "TickOps",
            "TickUnit",
            "ParserTick",
            "ParserReturn",
            "ParserEdges",
            "ParserStatus",
            "ParserDecision",
            "ParserDate",
            "ParserValidation",
            "January",
            "JanOps",
            "JanBranch",
            "JanUnit",
            "ParserJanuary",
            "MonthSum",
            "PrefixGuard",
            "PrefixLookup",
            "PrefixAdd",
            "PrefixUnit",
            "ParserMonth",
            "ParserLexical",
            "DecimalEntry",
            "DecimalGuard",
            "DecimalValue",
            "DecimalUnit",
            "ClockSelector",
            "ClockStatus",
            "ClockAdapter",
            "ClockList",
            "ClockListAdapter",
            "FieldEntry",
            "FieldCall",
            "FieldLoad",
            "FieldCentury",
            "FieldYear",
            "FieldYearCall",
            "FieldYearLow",
            "FieldYearUnit",
            "FieldMonth",
            "FieldOption",
            "FieldCarry",
            "FieldChain",
            "FieldReturn",
            "FieldUnit",
            "ParserUnit",
            "ParserAdapter",
        ],
        &[
            "Occura.Tick.civilTick",
            "Occura.Tick.roundTrip",
            "Occura.Parser.tickCall",
            "Occura.Parser.acceptedTail",
            "Occura.Parser.decoderEntry",
            "Occura.Parser.malformed",
            "Occura.Parser.diagnostic",
            "Occura.Status.localStatus",
            "Occura.Parser.statusCall",
            "Occura.Parser.fromDate",
            "Occura.Parser.statusDecision",
            "Occura.Parser.decodedDate",
            "Occura.Date.days_in_month",
            "Occura.Valid.is_valid_date",
            "Occura.Parser.validatorCall",
            "Occura.Parser.validateTuple",
            "Occura.Parser.januaryCall",
            "Occura.Parser.toMonth",
            "Occura.Parser.tupleReturn",
            "Occura.Prefix.daysBeforeMonth",
            "Occura.Parser.monthCall",
            "Occura.Parser.decodedReturn",
            "Occura.Parser.lexicalReturn",
            "Occura.Parser.parserOfDecoder",
            "Occura.Decimal.decimalPair",
            "Occura.ClockSelector.Status.clockStatus",
            "Occura.ClockSelector.adapterExact",
            "Occura.ClockSelector.traceExact",
            "Occura.ClockSelector.traceError",
            "Occura.ClockSelector.traceValues",
            "Occura.ClockSelector.traceNormalized",
            "Occura.ClockSelector.traceSpelling",
            "Occura.Field.dispatch",
            "Occura.Field.badSeparator",
            "Occura.Field.pairCall",
            "Occura.Field.firstPair",
            "Occura.Field.badCentury",
            "Occura.Field.secondPair",
            "Occura.Field.badYear",
            "Occura.Field.yearValue",
            "Occura.Field.thirdPair",
            "Occura.Field.badMonth",
            "Occura.Field.takeSome",
            "Occura.Field.monthSuccess",
            "Occura.Field.localFields",
            "Occura.Parser.decoderCall",
            "Occura.Parser.parseBasic",
            "Occura.Parser.adapterExact",
            "Occura.Parser.adapterAccepted",
        ],
    );
}

#[test]
#[ignore = "requires the experimental Anneal v2 libraries and nightly rustc-dev"]
fn positive_integer() {
    verify(
        2,
        &[
            "recurrence::rule::append_digit",
            "recurrence::rule::positive_step",
            "recurrence::rule::positive_finish",
            "recurrence::rule::reference_digit",
            "recurrence::rule::reference_fits",
        ],
        &[
            "Captured",
            "Gregorian",
            "Series",
            "Civil",
            "Clock",
            "DateTime",
            "BasicUTC",
            "Positive",
            "Wide",
            "ParserFrame",
            "ByteOps",
            "AppendDigit",
            "PositiveStep",
            "PositiveFinish",
            "PositiveTrace",
            "ReferenceFits",
            "ReferenceByte",
            "ReferenceDigit",
        ],
        &[
            "Occura.Positive.Mir.appendDigit",
            "Occura.Positive.Mir.Step.positiveStep",
            "Occura.Positive.Mir.Finish.positiveFinish",
            "Occura.Positive.Mir.work",
            "Occura.Positive.Mir.traceExact",
            "Occura.Positive.Mir.traceAccepted",
            "Occura.Positive.Mir.traceRejected",
            "Occura.Positive.Mir.Reference.referenceFits",
            "Occura.Positive.Mir.Reference.agreement",
            "Occura.Positive.Mir.RefDigit.referenceDigit",
            "Occura.Positive.Mir.RefDigit.stepAgreement",
        ],
    );
}

#[test]
#[ignore = "requires the experimental Anneal v2 libraries and nightly rustc-dev"]
fn positive_slice() {
    verify(
        2,
        &[
            "recurrence::rule::append_digit",
            "recurrence::rule::positive_step",
            "recurrence::rule::positive_finish",
            "recurrence::rule::positive_scan",
        ],
        &[
            "Captured",
            "Gregorian",
            "Series",
            "Civil",
            "Clock",
            "DateTime",
            "BasicUTC",
            "Positive",
            "Wide",
            "ParserFrame",
            "PositiveSlice",
            "SliceGuard",
            "SliceRead",
            "ByteOps",
            "AppendDigit",
            "PositiveStep",
            "PositiveFinish",
            "SliceCalls",
            "SliceFinish",
            "SliceDigit",
        ],
        &[
            "Occura.Positive.Slice.entry",
            "Occura.Positive.Slice.firstLength",
            "Occura.Positive.Slice.guard",
            "Occura.Positive.Slice.bounds",
            "Occura.Positive.Slice.exhausted",
            "Occura.Positive.Slice.loadAt",
            "Occura.Positive.Slice.readStep",
            "Occura.Positive.Slice.enterDigit",
            "Occura.Positive.Slice.enterFinish",
            "Occura.Positive.Slice.finishScan",
            "Occura.Positive.Slice.emptyInput",
            "Occura.Positive.Slice.digitStep",
            "Occura.Positive.Slice.rejectDigit",
        ],
    );
}

#[test]
#[ignore = "requires a prepared Anneal tree and nightly rustc-dev"]
fn fixed_seek() {
    verify(
        2,
        &["recurrence::period::first_index"],
        &[
            "Captured",
            "Occurrences",
            "Series",
            "Optimization",
            "Wide",
            "ParserFrame",
            "GridSeek",
        ],
        &["Occura.GridSeek.rank", "Occura.GridSeek.window"],
    );
}

#[test]
#[ignore = "requires a prepared Anneal tree and nightly rustc-dev"]
fn signed_position_capture() {
    verify(
        2,
        &["recurrence::period::position_rank"],
        &[
            "Captured",
            "Periods",
            "Gregorian",
            "Occurrences",
            "Series",
            "Civil",
            "WeekNumber",
            "Denotation",
            "Candidates",
            "Product",
            "Axes",
            "Fields",
            "Clipping",
            "Positions",
            "Wide",
            "ParserFrame",
            "PositionRank",
            "PositionUnit",
        ],
        &[
            "Occura.PositionRank.decision",
            "Occura.PositionUnit.execution",
            "Occura.PositionUnit.membership",
            "Occura.PositionUnit.assembled",
            "Occura.PositionUnit.collection",
            "Occura.PositionUnit.civil",
        ],
    );
}

#[test]
#[ignore = "requires a prepared Anneal tree and nightly rustc-dev"]
fn floor_seek_capture() {
    let formal = Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join("formal");
    let mut model = Vec::new();
    model_imports(&formal, "CalendarSeek", &mut model);
    let mut modules = vec!["Captured", "Wide", "FloorSeek"];
    modules.extend(model.iter().map(String::as_str));
    modules.push("CalendarBridge");
    verify(
        2,
        &["recurrence::period::Grid::seek"],
        &modules,
        &[
            "Occura.FloorSeek.safe_skip",
            "Occura.CalendarBridge.calendar_suffix",
        ],
    );
}

#[test]
#[ignore = "requires a prepared Anneal tree and nightly rustc-dev"]
fn policy_dispatch_capture() {
    verify(
        2,
        &["recurrence::resolution::Policy::resolve"],
        &[
            "Captured",
            "Occurrences",
            "Periods",
            "Series",
            "Denotation",
            "Transitions",
            "Resolution",
            "ZoneTable",
            "Policy",
        ],
        &[
            "Occura.PolicyCapture.agreement",
            "Occura.PolicyCapture.interval_agreement",
            "Occura.PolicyCapture.table_agreement",
        ],
    );
}
