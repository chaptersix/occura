# Occura for DuckDB

The next occurrences and windows of schedules and calendar files, in SQL. It is
built on [`occura-host`](../../docs/host.md), which has the meaning of every
argument and status. It is not published.

```sql
LOAD 'target/occura.duckdb_extension';  -- needs duckdb -unsigned
SELECT calendar, min(occura_next(format, schedule, now(), zone := zone).instant)
FROM schedules GROUP BY calendar;
```

| Function | Result |
|---|---|
| `occura_next(format, schedule, after)` | A struct of `instant`, `status`, `reason` and `message` |
| `occura_due(format, schedule, window_start, window_end, max_items := 1000)` | The starts in the window as a list `items`, with `more` and the same three |
| `occura_spans(format, schedule, window_start, window_end, max_items := 1000)` | As `due`, for the occurrences that overlap the window. Each item has `key`, `start` and `end` |
| `occura_between(format, schedule, window_start, window_end)` | Table function for one schedule, one row per occurrence |
| `occura_calendar(content, window_start, window_end, max_items := 1000)` | A calendar file: a list `events` with the spans of each, and `status`, `reason`, `message` and `line` of the file |
| `occura_calendar_due(content, window_start, window_end, max_items := 1000)` | As above, with the starts in the window |
| `occura_calendar_next(content, after)` | As above, with the next `instant` of each event |

The schedule functions take `zone`, `dtstart`, `policy`, `length` and `effort`
by name, and the calendar functions `zone`, `policy`, `zones` and `effort`.
`content` is a `BLOB`, so `read_blob('*.ics')` gives it.

* Every instant is a `TIMESTAMPTZ`.
* A row never fails the query: it has a `status` and a `message`.
  `occura_between` is the exception, as one schedule has no row for a status.
* `effort` limits each row. Each thread keeps the zones that it has loaded.
* **A cancelled query first finishes the chunk that each thread is in**, up to
  2,048 rows at their full effort. The C API v2 of DuckDB 2.0.1 gives an
  extension no way to see the interrupt. `occura_between` stops between its
  chunks of 2,048 occurrences.

## Build and test

```sh
mise run duckdb             # build, lint, test, examples, conformance cases
mise run duckdb-bench calendar
mise run duckdb-wasm        # link for DuckDB-Wasm (wasm_eh)
```

A build loads only in the exact DuckDB release that it is made for, here 2.0.1,
because the C API v2 is not stable yet. Each DuckDB release needs a new build.

[`description.yml`](description.yml) is a draft for DuckDB Community
Extensions. It has not been submitted. Their pipeline also needs a `Makefile`
and the `extension-ci-tools` submodule, which are not here.
