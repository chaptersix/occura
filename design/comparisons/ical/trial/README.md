# Trial of outside iCalendar implementations

The inputs, programs and raw results behind
[the research record](../../../calendar-research.md#implementations-tried),
from 2026-12-24. A judge can run a case again with them. They are a trial
made once to choose references. They are not the recorders of
[the plan](../../../calendar.md#outside-implementations), which package D4
writes, and no check reads them.

Two runs were made, by separate agents with separate inputs.

| Directory | Languages | Inputs | Raw results |
|---|---|---|---|
| `a/` | Python, JavaScript, Rust | `a/cases/*.ics` with `cases.json` for the windows, written by `gen.py`. `a/cases/jscal/` for JSCalendar, by `jscal_gen.py` | `a/results/res_utc.json`: case, then library, then the printed instances and the seconds taken. `robust.json` for the robustness files, `verdicts.json` for the comparison with the hand-derived values in `gen.py` |
| `b/` | Java, Go, C, PHP, Ruby, .NET | `b/cases/*.ics` with `index.tsv` for the windows, written by `gen_cases.py` | `b/results/matrix.txt`: one block per case, one line per library |

Two inputs of each run are not stored because of their size: a line of
10 MB and 100,000 nested components. The two generators write them.

## Running a case again

Each program takes a library name, a file and a window, and prints start and
end in UTC, one instance per line. `a/run.py` and `b/run_all.sh` run every
case in its own process with a limit of 20 seconds and `TZ=UTC`. Both expect
a base directory that holds the installed libraries:

* `a/`: a Python environment with the packages of `py_engines.py`, `npm
  install` of the packages that `js_engines.mjs` imports, and
  `cargo build --release` in `rs_engines/`, whose `Cargo.toml` pins every
  crate.
* `b/`: the jars on a class path for `JavaProbe.java`, `go build` in `go/`,
  `libical_probe.c` built against libical 3.0.20 and against 4.0.9,
  Composer packages for the PHP programs, gems for the Ruby ones, and
  `dotnet build` in `dotnet/`. `fetch_sources.sh` names the archives.

The versions are in the research record. Installing them is not scripted
beyond that, and the base directory was not kept.

## What to know before trusting a line

* The expected values of `a/` are in `gen.py`, derived by hand from the
  RFCs. Cases without one defensible answer have none. `b/` stores no
  expected values: those of its cases that the plan relies on are stated in
  the research record.
* `rs_engines` builds every Rust library into one binary. Cargo then unified
  their features, and two of them read the system's zone files. The
  recorders build each reference alone.
* The zone data differs by library: 2025b in chrono-tz, 2026e in ical4j and
  in Node's ICU, 2026f in jiff and on the system. The cases use dates on
  which these agree.
* The robustness cases were run once.
