# Occura for Python

A native extension over [the host API](../../docs/host.md). It has one call
for every text format, and batch calls that take columns of text and return
arrays. The host document has the formats, zones, policies, limits and codes.
This page has what Python adds.

The package needs Python 3.11 or later and nothing else at run time. It is not
published, and its name and version are provisional.

```python
>>> from datetime import datetime, timezone
>>> import occura
>>> daily = occura.open("cron-kubernetes", "30 1 * * *", zone="America/New_York")
>>> daily.next(datetime(2025, 11, 2, 5, 30, tzinfo=timezone.utc))
datetime.datetime(2025, 11, 2, 6, 30, tzinfo=datetime.timezone.utc)
>>> daily.next(1_762_061_400)
1762065000

```

`Schedule` has `next`, `matches`, `between` and `resume`. `effort`, the limit
on the work of one query, is a keyword argument with the default 100,000. A
schedule can be shared between threads.

## Instants

An instant is an int of Unix seconds or an aware `datetime`. Results have the
form of the arguments, and a `datetime` result is in UTC. The ends of a window
and its cursor must have the same form.

A naive `datetime` is a `ValueError`, since it does not name one instant. So
is a `datetime` with a fraction of a second. Rounding down never changes the
result of `next`: use `now.replace(microsecond=0)`.

## Errors

A status other than `ok` is an exception with the numbers `status` and
`reason`. There is one class for each status, all under `OccuraError`:

| Class | Status |
|---|---|
| `KnownEmpty`, `Exhausted` | 1, 2. Both are `NoOccurrence`: `next` has no answer |
| `Invalid`, `Unsupported` | 3, 4 |
| `MissingZone`, `OutOfRange`, `InputLimit`, `BudgetExceeded` | 5 to 8 |
| `Unsynchronized`, `MissingTime`, `RepeatedTime` | 9 to 11 |

Arguments that no status describes, such as a naive `datetime`, a wrong type
or text that has no UTF-8 form, are a `ValueError` or `TypeError`. An `effort`
or `max_items` outside 0 through 2³² − 1 is an `OverflowError`.

## Batches

```python
>>> text = ["0 9 * * *", "0 9 * * 1", "0 25 * * *"]
>>> rows = occura.Rows("cron-kubernetes", text)
>>> answers = rows.next(1_798_761_600, threads=4)
>>> answers.status.tolist()
[0, 0, 3]
>>> answers.unix.tolist()
[1798794000, 1799053200, 0]

```

`Rows(format, text, start, zone, policy)` takes any iterable of `str` for each
column. Every column but `text` can also be one value for all rows. A row means
what `open` means with its values.

| Call | Result |
|---|---|
| `rows.open()` | A `Batch`, which has the same calls as `Rows` and keeps the compiled schedules |
| `next(after)` | `Answers` with the columns `status`, `reason` and `unix` |
| `due(start, end, max_items)` | `Due` with `status`, `reason` and `more` for each row, and all occurrences as the columns `row` and `unix` |

Use `Rows` for one call and `Batch` for several. `Batch` needs more memory. No
schedule can fail a call. A row has its codes in `status` and `reason`, and
`STATUS_NAMES` has the names. `after` is one instant, a buffer of int64 or an
iterable of instants. `effort` limits each row and not the call, whose work is
at most `effort` times the number of rows.

`due` takes 16 bytes for each occurrence, so `max_items` and the window bound
its memory. If memory runs out, a batch call is a `MemoryError` if this crate
or Python notices first. The engine cannot report it, and then the process
ends. Opening rows takes the most memory.

**Arrays.** Every result column is a read-only `memoryview` over one block of
memory. `status` and `reason` are uint32, `unix` and `row` are int64 and `more`
is bool. NumPy, Arrow and Polars read such a buffer without a copy:

```python
>>> import numpy
>>> when = numpy.asarray(answers.unix).view("datetime64[s]")
>>> print(when[numpy.asarray(answers.status) == 0].min())
2027-01-01T09:00:00

```

NumPy does not export `datetime64` as a buffer. Pass a column of it as
`column.astype("datetime64[s]").view("int64")`.

The buffer protocol is the one interface that all of these libraries read and
that the standard library has. NumPy or Arrow arrays would make one of them a
dependency of everyone. The Arrow C interface needs none, but consumers without
Arrow could not read it, and it needs unsafe code here.

**Repeated rows.** Equal rows with an equal cursor are evaluated once, but only
within the same 16,384 rows or fewer, since a call looks for signals between
such blocks. If costly schedules repeat, pass each once.

**Threads and the interpreter lock.** A batch call releases the lock while it
evaluates, and so does `rows.open()`. It holds the lock while it reads the
columns and copies the results. `threads` splits the rows over that many
threads, at most one for each processor. It never changes a result.
`rows.open()` uses one thread. Ctrl-C ends `next` and `due` after the rows in
work, at most 16,384 for each thread, but not `rows.open()`. A single call
releases the lock only if its `effort` is over the default, and it does not look
for signals.

The host calls `earliest` and `least` are not here, since array libraries
reduce `unix` directly.

## Development

```sh
mise run python        # build a wheel and test it on Python 3.11 and 3.14
mise run python-bench  # compare with python-dateutil and croniter
```

The tests run [the conformance cases](../../docs/testing.md#conformance-cases).
Of the batch cases they compare the status, reason and value of each row.
`earliest`, `least` and the limits of a whole call are not bound, so the `best`
and `resume` of a case are not compared. The test prints how many calls that
concerns, and fails on a kind of call that it does not know.
[Measurements](../../docs/performance.md#python-package) are with the others.
There is no unsafe code in this crate, and the compiler enforces that. The
wheel uses the stable ABI, so each platform has one for all versions. That ABI
does not cover free-threaded builds of Python.
