# DuckDB extension: a spike

**Since [#282](https://github.com/chaptersix/occura/issues/282) the prototype
is a maintained extension, [bindings/duckdb](../bindings/duckdb/README.md).**
That README has what it does now. What follows is the record of the spike, whose
recommendation was to wait. It still is not published.

This answers [#37](https://github.com/chaptersix/occura/issues/37). Outside
facts were read on 2026-12-24. The prototype is not part of the published
crate, `mise run check` or `mise run verify`.

```sh
mise run duckdb             # build, lint, test, examples, conformance cases
mise run duckdb-bench calendar
mise run duckdb-wasm        # link for DuckDB-Wasm
```

## What it does

```sql
SELECT calendar, min(occura_next(format, schedule, now(), zone := zone).instant)
FROM schedules GROUP BY calendar;
```

| Function | Result |
|---|---|
| `occura_next(format, schedule, after)` | Scalar. A struct of `instant`, `status`, `reason` and `message` |
| `occura_due(format, schedule, window_start, window_end, max_items := 1000)` | Scalar. A struct of `items`, a list to `unnest`, `more`, and the same three |
| `occura_between(format, schedule, window_start, window_end)` | Table function for one schedule. One row per occurrence, in pages of 2,048 |

All take `zone`, `dtstart`, `policy` and `effort` by name. The two scalars call
the [batch API](../docs/host.md#batches) once per DuckDB vector of 2,048 rows,
or once per run of rows with an equal window and effort. The table function
uses a handle, as it has one schedule. Every
[single-call conformance case](../host/conformance.json) but those of `previous` gives the expected status, reason
and instants [through SQL](../bindings/duckdb/sql/conformance.sql), 152 of 152.
SQL has no `previous`, so its cases are not run. It has no `matches` or `resume`: the script asks `occura_due` for a window of
one second and for the window after the cursor.

**A table function over a table of schedules is not possible.** The C API v2
has no function that reads rows and returns rows. A correlated call fails with
"does not support lateral join column parameters". The scalar with `unnest`
answers the same question and runs on all threads, but it holds the items of a
whole vector in memory, up to 2,048 × `max_items`.

## Unsafe code

None is written by hand. The crate denies `unsafe_code` outside one module of
30 lines, where macros of `duckdb-neo` expand to 11 `unsafe` blocks:

| Blocks | What they do |
|---|---|
| 1 | The exported C entrypoint passes DuckDB's pointer to the wrapper |
| 2 × 5 | For each of the two output structs: prepare the field writers over distinct child vectors, hand them out, mark a row valid, mark it NULL, and refresh the writers after a resize |

The derives also implement a few `unsafe` traits that state which SQL type a
struct has. The unsafe code has not gone away: `duckdb-neo` 0.20001.0 has about
570 lines that mention `unsafe` and calls itself beta. We would trust it, not
audit it. The core and `occura-host` still forbid unsafe code.

## Build matrix

**Versions.** One binary for each platform and each exact DuckDB release. The
v2 API is only available as `C_STRUCT_UNSTABLE`, and DuckDB checks the version:
the build for 2.0.1 is refused by 2.0.0 and 1.5.6. `duckdb-neo` is released per
DuckDB version too, with four releases since October. DuckDB 2.0.2 is planned
for 2027-01-13 and 2.1 for the first half of 2027. The 1.x line would need the
older C API and a second code base.

**Platforms.** The template's pipeline builds these unless one is excluded:

| Platform | State here |
|---|---|
| `linux_amd64` | Built, loaded, all tests. 1.1 MB |
| `wasm_eh` | Built with Emscripten 6.0.9. 0.76 MB. Loaded by DuckDB-Wasm 1.33.1-dev136.0 (DuckDB 2.0.1) in Chromium, where one `occura_next` and one `occura_between` were right |
| `linux_arm64`, `osx_arm64`, `windows_amd64`, `windows_amd64_mingw`, `wasm_mvp`, `wasm_threads` | Not tried |
| `osx_amd64`, `windows_arm64`, both `musl` | Opt-in. Not tried |

The WebAssembly check in a browser was done by hand and is not a task. The
DuckDB-Wasm version used is its `next` tag, not `latest`.

**The template builds.** `duckdb/extension-template-rs` at `c517ec1` built in
22 s and passed its 12 tests, and `make wasm_eh` worked. The prototype uses the
same crate but not the template's Makefile, which needs Python. A small Rust
program appends the metadata.

## Speed

A million rows, Intel Xeon at 2.80 GHz, four CPUs, a shared VM with nothing
else of ours running, rustc 1.100.1, Occura at `949a410`. A second run of
`next` over `distinct` at `029435f` was within 2% on one thread. The mixes `distinct`
and `calendar` and the cursor are those of [the batch
measurements](../docs/performance.md#batches). Medians of three passes in
seconds, from [duckdb-time.csv](results/duckdb-time.csv):

| Query | Threads | Scan | Control | Occura alone | In DuckDB | Rows per second |
|---|---:|---:|---:|---:|---:|---:|
| `next`, `distinct` | 1 | 0.02 | 0.10 | 1.26 | 1.47 | 680,000 |
| | 4 | 0.01 | 0.06 | 0.43 | 0.54 | 1,850,000 |
| `next`, `calendar` | 1 | 0.02 | 0.15 | 9.07 | 9.64 | 104,000 |
| | 4 | 0.01 | 0.06 | 2.27 | 2.56 | 391,000 |
| Due in a day, `calendar` | 1 | 0.02 | 0.19 | 6.51 | 7.18 | 139,000 |
| | 4 | 0.01 | 0.09 | 1.65 | 2.63 | 380,000 |
| Due in a day, `distinct`, one pass | 4 | | | | 19.0 | 53,000 |

* **Scan** reads the three text columns and adds up their lengths.
* **Control** is `occura_next_control` or `occura_due_control`. It reads every
  argument and writes every result, but does not ask Occura. So it is DuckDB's
  overhead, and includes the scan.
* **Occura alone** is a Rust program with the same rows, in calls of 2,048. Its
  results have the same sums as the queries.

DuckDB's own overhead is 0.1 to 0.2 µs per row on one thread, 2 to 7% of the
query. The query takes a further 0.1 to 0.5 µs per row that neither column
explains. Four threads are noisier: `due` in DuckDB took from 2.1 to 2.7 s, and
Occura alone on `distinct` from 0.31 to 0.46 s, so do not read a gap from them. Four threads gave 2.7 to 3.8 times the speed of
one.

The engine decides the time. `due` over `distinct` is slow for the reason
[already recorded](../docs/performance.md#batches): `between` on minutely rules.

**The size of a vector costs little.** Calls of 2,048 rows took 16 to 20%
longer than one call for `calendar`, and 6% less for `distinct`. Rows that
repeat are shared within a call only, and each call loads its zones again. A
zone cache that outlives a call would help every host that works in vectors.
How much of the 16 to 20% is zones was not measured.

**Keeping the zones does not close that gap.** The extension now keeps them
for each thread. On 2026-12-31, on a shared VM with four CPUs, `rows time
calendar 1000000 due` gave these medians of three passes in seconds. `2048-kept`
is what the extension does.

| Call | Threads | One call per thread | Calls of 2,048 | 2,048, zones kept |
|---|---:|---:|---:|---:|
| `next` | 1 | 6.87 | 7.60 | 7.66 |
| | 4 | 1.73 | 1.99 | 2.19 |
| Due in a day | 1 | 5.19 | 6.15 | 5.80 |
| | 4 | 1.93 | 1.53 | 1.40 |

The runs are noisy, and keeping the zones makes no difference that they can
show. So loading zones was not the cost. A guess, not measured: a short call
shares fewer equal rows, because its first parts are small.

## Errors and limits in SQL

* **A row never fails the query.** It has a NULL `instant` or `items`, and a
  `status` with the name from [the status table](../docs/host.md#status-codes),
  such as `invalid` or `missing-zone`. `reason` is the number and `message` the
  text, such as `invalid: range`. A NULL format, schedule, instant or effort
  gives a NULL struct.
* **Aggregates hide failures.** `min(...)` skips NULL, so a calendar whose rows
  all failed looks like one with nothing planned. Count the statuses beside it,
  as [the examples](../bindings/duckdb/sql/examples.sql) do.
* **The effort limit** is per row, `effort`, 100,000 by default. A row over it
  has the status `budget-exceeded`. The limit per call is not used, because a
  scalar function must answer every row it is given.
* **Cancelling.** The prototype does not check for an interrupt inside a
  vector, so a cancelled query can first finish 2,048 rows at their full effort.
* **One schedule** has no row for a status. `occura_between` fails the query,
  with "Invalid Input Error: occura_between: invalid: range".

The batch API reports codes only. For `message` the prototype opens a refused
row again on its own. A function from reason code to text in `occura-host`
would avoid that, and other bindings need the same.

## Community repository

It accepts this kind of extension now, although its FAQ says Rust needs C++ glue
and its descriptor page lists only `cmake`. The template's README still says
"(Coming soon)". What it serves says otherwise: of 118 descriptors that name
Rust or cargo, at least 17 have a Linux binary for 2.0.1 with the v2 entrypoint
and `duckdb-neo` inside, one of them the template's own `rusty_quack`.

To submit, open a pull request with one `description.yml` that names a public
GitHub repository and a commit. Their CI builds and hosts the binaries,
for the latest stable DuckDB only. Older versions keep what they have. An
extension that breaks needs a new commit from us at each release. The
descriptor has a `build_directory`, so a separate repository may not be needed.
That was not tried.

## Demand

No evidence was found, for or against.

* Of 496 descriptors none mentions RRULE, iCalendar or recurrence. Two offer
  something with cron: `cronjob`, and `duckorch` as a trigger.
* `cronjob`, which runs SQL on a schedule, had 998 downloads in a week. The
  median over all extensions is 937, so that count says nothing.
* In this repository only the maintainers' own issues mention DuckDB.

## When to look again

* Somebody with schedules in DuckDB asks for it. One real user is enough.
* DuckDB offers the v2 API with a stable ABI, so that one binary lasts.
* `occura` has a release that is not an alpha, with profiles that hold still.

Then the work left is a pipeline for the platforms above, a rebuild at each
DuckDB release and a decision on names. The code itself is about 650 lines.
**Dropping** it would save little, as nothing runs it. **Shipping** now would
mean a rebuild within three weeks, for users we have not found.
