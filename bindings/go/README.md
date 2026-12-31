# Occura for Go

RRULE, cron and Temporal schedules and iCalendar files in Go. The recurrence
logic is the Rust crate, built to WebAssembly and run with
[wazero](https://wazero.io), so there is no cgo and no library to install. The
[host document](../../docs/host.md) has the formats, zones, policies, limits and
codes. The package is not released, and its API can change.

```sh
go get github.com/chaptersix/occura/bindings/go@main
```

```go
daily, err := occura.Open("cron-kubernetes", "30 1 * * *",
	occura.Options{Zone: "America/New_York"})
if err != nil {
	return err
}
defer daily.Close()
next, err := daily.Next(time.Date(2025, 11, 2, 5, 30, 0, 0, time.UTC))
// 2025-11-02 06:30:00 +0000 UTC
```

## Instants and errors

An instant is a `time.Time` of whole seconds. A fraction of a second is an
error. Results are in UTC.

A call without a value returns an `*occura.Error` with the `Status` and `Reason`
of the host API. `errors.Is(err, occura.Exhausted)` tests the status.

## Schedules

`Open` reads the text formats and `OpenTemporalSpec` the time selection of a
[Temporal `ScheduleSpec`](../../docs/host.md#temporal-specs) from Go values. A
`Schedule` has `Next`, `Previous`, `Matches`, `Between`, `Resume`, `EndOf`,
`Overlapping`, `ResumeOverlapping` and `Unmatched`. The limit on the work of one
query is 100,000, and `WithEffort` changes it. Close a schedule after use.

## Batches

`Engine.OpenBatch` opens many rows, and `Engine.OpenStream` keeps their text and
opens them again in each call. A `Batch` has `Next`, `Due`, `Spans`, `Earliest`
and `Least`. The options `Rows`, `Effort`, `CallEffort`, `AfterEach` and `Room`
are the limits of [the host API](../../docs/host.md#batches).

Each call takes a `context.Context`. The module has one thread and no imports,
so nothing can stop it within a call. The package therefore asks it for 256 rows
at a time and looks at the context between those parts. Once the context is
done, the call returns the context's error, the results so far and, in `Resume`,
the row to continue from.

## Calendar files

`OpenCalendar` gives a `Calendar`: a `Batch` with a row for each event, to-do and
journal entry, and `Kind`, `UID`, `Method`, `Line`, `FaultLine` and
`ZoneVersions` for a row.

## Engines

An `Engine` is one instance of the module. It is safe for concurrent use and
runs one call at a time, so use several to evaluate in parallel. The package
functions share one. The memory of an instance grows as needed and never
shrinks. `Close` of the engine frees it.

## The module

`occura.wasm` is committed, because `go get` cannot build it. It is
`bindings/wasm` with the features `calendar` and `temporal`.

```sh
mise run go-wasm  # build it from the sources and replace the committed file
mise run go       # test the sources, and the committed file
```

The bytes differ between builds, so no check compares them. Run `go-wasm` after
a change to the engine, the host API or the WebAssembly binding, and before a
release. `mise run go` runs [the conformance cases](../../docs/testing.md#conformance-cases)
on a build of the sources and on the committed file.
