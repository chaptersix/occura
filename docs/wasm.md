# WebAssembly module

[bindings/wasm](../bindings/wasm) exports the [host API](host.md) as a
WebAssembly module, with a TypeScript wrapper. The module has no imports: it
needs no WASI, no clock and no JavaScript, and includes the time zone data.
The host API defines what every call means. This page defines how to make it.
Neither the module nor the wrapper is published.

```sh
mise run wasm        # build, test in Node, check the size
mise run wasm-bench  # time calls in Node
```

The build writes `target/wasm32-unknown-unknown/release/occura_wasm.wasm`
and the wrapper `target/js/occura.js` with its types, both in `bindings/wasm`.
The task fails if the module, compressed by Node's `gzipSync` at level 9, is
larger than the limit in [mise.toml](../mise.toml).

## TypeScript

```js
import { Occura } from "./occura.js";

const wasm = await fetch("occura_wasm.wasm");
const occura = await Occura.load(await wasm.arrayBuffer());

const daily = occura.open("cron-kubernetes", "30 1 * * *", { zone: "America/New_York" });
// 2025-11-02 01:30 occurs twice, at 05:30 and 06:30 UTC.
daily.next(1_762_056_000n); // 1762061400n
daily.next(1_762_061_400n); // 1762065000n
daily.previous(1_762_065_000n); // 1762061400n
daily.close();

const batch = occura.openBatch({
  format: "cron-vixie", // one value for every row, or an array
  text: ["0 9 * * 1-5", "@hourly", "bad"],
  zone: ["Europe/Paris", null, null],
});
const { status, unix } = batch.next(1_762_056_000n); // Uint32Array, BigInt64Array
batch.close();
```

A schedule can give every occurrence a length, and then answers which
[occurrences overlap](host.md#overlapping-occurrences) a window:

```js
const nights = occura.open("cron-kubernetes", "0 22 * * *", { length: "PT10H" });
// 2025-01-01T22:00:00Z, which lasts until 08:00 the next day.
nights.endOf(1_735_768_800n); // 1735804800n
// From midnight to 06:00 that night is still in progress.
const page = nights.overlapping(1_735_776_000n, 1_735_797_600n);
page.key; // BigInt64Array [1735768800n]
page.start; // BigInt64Array [1735768800n]
page.end; // BigInt64Array [1735804800n]
page.more; // null, or { start, key } for resumeOverlapping
nights.close();
```

**Instants** are whole Unix seconds as `bigint`, and `BigInt64Array` in
batches. That is the engine's own unit: nothing is rounded, and a column is
copied as it is. For a `Date`, use `new Date(Number(instant) * 1000)`.

**Answers.** `next` returns the instant, or `"known-empty"` or `"exhausted"`
if there is none. `previous` returns the instant or `"exhausted"`, and throws
`unsupported` for [an RRULE format](host.md#previous-occurrence). A call without a value throws `OccuraError` with `status`,
`reason` and the text of both as `message`. The batch calls give a status for
each row instead. They throw only if their arguments do not fit together or
the batch is closed (`closed-handle`).
`Status` has the number of each status by name.

**Lengths and overlap.** `length` is an option of `open` and a column of
`openBatch`, the [value of a DURATION](host.md#opening-a-schedule). The rows
of a batch are those of `text`, whatever this column is called. `endOf`
returns the end of the occurrence that starts at an instant, or `null` if
none does. `overlapping` returns a page of columns, `key`, `start` and `end`,
with `more` as `between` has it, except that the cursor has two values:
pass `more.start` and `more.key` to `resumeOverlapping`. `batch.spans` is for
overlap what `batch.due` is for `between`. Its `entries` are the columns
`row`, `key`, `start` and `end`, and `room` is for them what it is for the
pairs of `due`. A row with `more` goes on with `resumeOverlapping` of its
schedule, after the start and key of its last entry.

**Limits.** `effort` is 100,000 unless given, as in the Rust crate, and
`callEffort` has no limit. A number that does not fit its WebAssembly type is
a `RangeError`, because the runtime would wrap it silently.

**Closing.** Call `close()` on every schedule and batch, or declare it with
`using`. The garbage collector does not free them. A later call throws
`closed-handle`. `batch.row(i)` gives a schedule of its own to close, for
example to `resume` a page. It stays valid when the batch is closed.

**Batches.** `next`, `earliest`, `least`, `due` and `spans` take a span of rows and
return typed arrays that the caller owns. `openBatch(rows, false)` keeps the
text and not the plans, as [`Rows`](host.md#batches) does. If `resume` is not
null, continue with a span from that row. `due` reserves room for `maxItems`
pairs of every row, up to 1,048,576 in all unless given another `room`.
`spans` does the same with entries, up to 449,389, which take as many bytes as
those pairs, about 12 MiB. A larger `maxItems` raises either default to itself,
so that one row always fits. What does not fit is left to `resume`.

**Types.** `occura.d.ts` declares `Symbol.dispose`, so compile against it with
`esnext.disposable` in `lib`.

Unpaired surrogates in a string become U+FFFD, as in any conversion to UTF-8.

## Demo page

`mise run wasm-demo` builds a [static page](../bindings/wasm/demo) in
`bindings/wasm/target/demo` and checks its two prepared examples. The
[conformance cases](testing.md#conformance-cases) cover four of the six
policies, and the first instant of three of the six dialects. The others are
checked against the [engine contract](engine.md), [cron](cron.md) and
[Temporal](temporal.md) documents. The page shows the README's rule
under each policy, one cron line in each dialect, and any schedule under two
policies side by side. Serve the directory with any static file server, such as

```sh
python3 -m http.server --directory bindings/wasm/target/demo
```

The page loads nothing from another origin. The server has to be there because
browsers do not load modules from `file:` addresses.

## The exports

Any runtime can call the module directly. There are three kinds of value:
`u32` and `i64` numbers, addresses, which are `u32`, and handles, which are
`u64`. A runtime may show an unsigned number as a negative one of the same
bits. Everything in memory is little-endian.

**Buffers.** The caller allocates every buffer with `occura_alloc`, writes the
arguments, makes the call, reads the results and calls `occura_free`. A
buffer is aligned to 8 bytes and zeroed. The module checks each address and
length against the live buffers, so a wrong one is `bad-buffer`. A part of a
buffer is fine too. An empty column needs no buffer, and an empty text any
address but 0. A buffer is smaller than 2 GiB. Memory can grow in any call, so
do not keep a view of it.

**Record.** `out` is the address of 24 bytes that every call with this
argument fills in, whatever its status, unless `out` itself is not in a
buffer:

| Offset | Type | Contents |
|---|---|---|
| 0 | `i64` | `value`: the handle, instant, truth value, cursor or row |
| 8 | `u32` | `reason`: the [reason code](host.md#reason-codes) |
| 12 | `u32` | `count`: items or bytes written |
| 16 | `u32` | `more`: 1 if `value` is where to continue |
| 20 | `u32` | 0 |

**Status.** Every call but `occura_alloc` returns one. Beside
[those of the host API](host.md#status-codes) there are:

| Code | Name | Meaning |
|---|---|---|
| 1000 | `closed-handle` | The handle is closed, was never open or is of the other kind. Handles are never reused |
| 1001 | `bad-buffer` | An address and length are not within one live buffer |
| 1002 | `buffer-too-small` | The answer does not fit in `room`. `count` is the room it needs |
| 1003 | `invalid-utf8` | Text is not UTF-8 |

Unless the status is 0, nothing but the record is written.

| Export | Record |
|---|---|
| `occura_alloc(len) → address` | None. The address is 0 if there is no memory or `len` is 2 GiB or more |
| `occura_free(address)` | None |
| `occura_open(format, format_len, text, text_len, start, start_len, zone, zone_len, policy, policy_len, length, length_len, out)` | `value`: a handle. An absent argument has address and length 0 |
| `occura_close(handle)` | None. Closes a schedule or a batch |
| `occura_next(handle, after, effort, out)` | `value`: the instant |
| `occura_previous(handle, before, effort, out)` | `value`: the instant. [Cron formats only](host.md#previous-occurrence) |
| `occura_matches(handle, at, effort, out)` | `value`: 1 or 0 |
| `occura_between(handle, start, end, max_items, effort, items, room, out)` | `count` instants at `items`, a column of `room` `i64`. `value`: the cursor |
| `occura_resume(handle, start, end, last, max_items, effort, items, room, out)` | The same |
| `occura_end_of(handle, start, effort, out)` | `value`: the end. `count`: 0 if no occurrence starts at `start`, else 1 |
| `occura_overlapping(handle, start, end, max_items, effort, keys, starts, ends, cursor, room, out)` | `count` occurrences in the columns `keys`, `starts` and `ends`, each of `room` `i64`. With `more` 1, `cursor`, two `i64`, has the start and the key to resume after. `value` is 0 |
| `occura_resume_overlapping(handle, start, end, last_start, last_key, max_items, effort, keys, starts, ends, cursor, room, out)` | The same |
| `occura_versions(text, room, out)` | `count` bytes of JSON at `text`: `engine`, `tzdb` and `profiles` |
| `occura_message(text, room, out)` | `count` bytes at `text`: why the last call had no value. The calls of this one, `occura_alloc` and `occura_free` do not count |
| `occura_batch_open(cells, rows, keep, out)` | `value`: a handle. For bad text, the row |
| `occura_batch_row(handle, row, out)` | `value`: the handle of a schedule |
| `occura_batch_next(handle, start, end, after, each, row_effort, call_effort, status, reason, unix, out)` | `value`: the row to continue from |
| `occura_batch_due(handle, start, end, from, to, max_items, row_effort, call_effort, status, reason, more, pair_row, pair_unix, room, out)` | The same. `count`: pairs written |
| `occura_batch_spans(handle, start, end, from, to, max_items, row_effort, call_effort, status, reason, more, entry_row, entry_key, entry_start, entry_end, room, out)` | The same. `count`: entries written |
| `occura_batch_earliest(handle, start, end, after, each, row_effort, call_effort, status, reason, unix, best_row, best_unix, room, len, out)` | The same. `count`: the new `len` |
| `occura_batch_least(handle, start, end, after, each, row_effort, call_effort, status, reason, unix, group, best_row, best_unix, groups, out)` | `value`: the row to continue from |

Instants and `call_effort` are 64 bits wide, and every other number is `u32`.
In a batch:

* `cells` has twelve `u32` per row: the address and length of format, text,
  start, zone, policy and length. Rows can share the bytes, and then the
  module copies them once. The buffers can be freed after the call. With `keep` 0 the text is kept and not the plans.
* `start` and `end` are the range of rows. `each` is a column with a cursor
  for each of them, or 0 to use `after` for all.
* `status`, `reason` and `group` are columns of `u32`, `unix` of `i64` and
  `more` of `u8`, with an entry for each row of the range.
* `pair_row` and `best_row` are columns of `u32`, `pair_unix` and `best_unix`
  of `i64`, with `room` or `groups` entries. The number for no row is 2³² − 1.
* `entry_row` is a column of `u32` and `entry_key`, `entry_start` and
  `entry_end` of `i64`, each with `room` entries.

A module has one thread and one state. Use an instance per thread. If the
module runs out of memory within a call it traps, and so would a fault in
Occura. Discard an instance that has trapped.

## Go and Java

A Go program can load the file with [wazero](https://wazero.io), which needs
no cgo. This was run with wazero 1.12.0 and Go
1.27.5:

```go
package main

import (
	"context"
	"fmt"
	"log"
	"os"

	"github.com/tetratelabs/wazero"
)

func main() {
	ctx := context.Background()
	wasm, err := os.ReadFile("occura_wasm.wasm")
	if err != nil {
		log.Fatal(err)
	}
	runtime := wazero.NewRuntime(ctx)
	defer runtime.Close(ctx)
	module, err := runtime.Instantiate(ctx, wasm)
	if err != nil {
		log.Fatal(err)
	}
	// Only a trap is an error of the call. The status is its result.
	call := func(name string, args ...uint64) uint64 {
		result, err := module.ExportedFunction(name).Call(ctx, args...)
		if err != nil {
			log.Fatal(err)
		}
		return result[0]
	}
	text := func(s string) (address, length uint64) {
		address = call("occura_alloc", uint64(len(s)))
		module.Memory().WriteString(uint32(address), s)
		return address, uint64(len(s))
	}

	out := call("occura_alloc", 24)
	format, formatLen := text("cron-kubernetes")
	cron, cronLen := text("30 1 * * *")
	zone, zoneLen := text("America/New_York")
	status := call("occura_open", format, formatLen, cron, cronLen, 0, 0, zone, zoneLen, 0, 0, 0, 0, out)
	if status != 0 {
		log.Fatalf("status %d", status)
	}
	handle, _ := module.Memory().ReadUint64Le(uint32(out))
	after := int64(1_762_061_400)
	status = call("occura_next", handle, uint64(after), 100_000, out)
	next, _ := module.Memory().ReadUint64Le(uint32(out))
	fmt.Println(status, int64(next)) // 0 1762065000
	call("occura_close", handle)
}
```

A Java program can do the same with a runtime such as
[Chicory](https://chicory.dev), which is written in Java. That was not tried
here. Java has no unsigned integers, so read an address, a count or a status
as an `int` and widen it with `Integer.toUnsignedLong`.
