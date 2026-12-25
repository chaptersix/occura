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
>>> daily.previous(1_762_065_000)
1762061400

```

`Schedule` has `next`, `previous`, `matches`, `between`, `resume` and, for
[lengths and overlap](#lengths-and-overlap), `end_of`, `overlapping` and
`resume_overlapping`. `effort`, the limit
on the work of one query, is a keyword argument with the default 100,000. A
schedule can be shared between threads. `previous` is
[for the cron formats alone](../../docs/host.md#previous-occurrence) and raises
`Unsupported` for the others. The batch calls have no `previous`.

## Lengths and overlap

`open` takes a `length`, the value of a DURATION such as `P1DT2H`, which gives
every occurrence that length. [The host document](../../docs/host.md#opening-a-schedule)
has what a day means and which lengths are refused.
`overlapping(start, end, max_items)` returns `Spans`: every occurrence that
starts in `[start, end)` or is in progress at `start`, as a tuple of key, start
and exclusive end. The key names an occurrence within its schedule and equals
its start for every format. If there are more, `more` is the pair of start and
key to pass to `resume_overlapping` with the same window. `end_of(start)` is
the end of the occurrence at `start`, or None if none starts there.

```python
>>> weekly = occura.open("cron-posix-2017", "0 22 * * 0", length="PT10H")
>>> monday, later = 1_736_121_600, 1_736_726_400
>>> page = weekly.overlapping(monday, later, 1)
>>> page.items, page.more
(((1736114400, 1736114400, 1736150400),), (1736114400, 1736114400))
>>> weekly.resume_overlapping(monday, later, *page.more, 10).items
((1736719200, 1736719200, 1736755200),)
>>> weekly.end_of(1_736_114_400)
1736150400
>>> weekly.end_of(monday) is None
True

```

## Instants

An instant is an int of Unix seconds or an aware `datetime`. Results have the
form of the arguments, and a `datetime` result is in UTC. That holds for the
keys, starts and ends of `Spans` too. The ends of a window and its cursor must
have the same form.

A naive `datetime` is a `ValueError`, since it does not name one instant. So
is a `datetime` with a fraction of a second. Rounding down never changes the
result of `next`: use `now.replace(microsecond=0)`. For `previous` round up
instead, because rounding down can lose an occurrence at that second. Convert
to UTC before you add, since Python adds on the local clock and forgets `fold`:

```python
>>> from datetime import timedelta
>>> now = datetime(2025, 11, 2, 1, 30, 0, 500_000, tzinfo=timezone(timedelta(hours=-5)))
>>> up = now.astimezone(timezone.utc)
>>> if up.microsecond:
...     up = up.replace(microsecond=0) + timedelta(seconds=1)
>>> daily.previous(up)
datetime.datetime(2025, 11, 2, 6, 30, tzinfo=datetime.timezone.utc)

```

## Errors

A status other than `ok` is an exception with the numbers `status` and
`reason`. There is one class for each status, all under `OccuraError`:

| Class | Status |
|---|---|
| `KnownEmpty`, `Exhausted` | 1, 2. Both are `NoOccurrence`: `next` or `previous` has no answer |
| `Invalid`, `Unsupported` | 3, 4 |
| `MissingZone`, `OutOfRange`, `InputLimit`, `BudgetExceeded` | 5 to 8 |
| `Unsynchronized`, `MissingTime`, `RepeatedTime` | 9 to 11 |

Arguments that no status describes, such as a naive `datetime`, a wrong type
or text that has no UTF-8 form, are a `ValueError` or `TypeError`. A limit
or count that its integer type cannot hold is an `OverflowError`, such as an
`effort` or `max_items` outside 0 through 2³² − 1.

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

`Rows(format, text, start, zone, policy, length)` takes any iterable of `str`
for each column. Every column but `text` can also be one value for all rows. A row means
what `open` means with its values.

| Call | Result |
|---|---|
| `rows.open()` | A `Batch`, which has the same calls as `Rows` and keeps the compiled schedules |
| `next(after)` | `Answers` with the columns `status`, `reason` and `unix` |
| `earliest(after, most)` | `Reduced`: what `next` gives, and in `best` the `most` least results as the columns `row` and `unix`, in ascending order |
| `least(after, group, groups)` | `Reduced`: what `next` gives, and in `best` the least result of each group. A group without one has the row -1 |
| `due(start, end, max_items)` | `Due` with `status`, `reason` and `more` for each row, and all occurrences as the columns `row` and `unix` |
| `spans(start, end, max_items)` | `Entries` with `status`, `reason` and `more` for each row, and what `overlapping` gives for each as the columns `row`, `key`, `start` and `end` |

Use `Rows` for one call and `Batch` for several. `Batch` needs more memory. No
schedule can fail a call. A row has its codes in `status` and `reason`, and
`STATUS_NAMES` has the names. `after` is one instant, a buffer of int64 or an
iterable of instants. `group` is a buffer of int64 or an iterable of int with
the group of each row, from 0 and below `groups`. Unlike `after`, it can also be
an array of int8 or uint8. Of equal instants the lower
row wins. `earliest` and `least` leave out rows that failed: read their
statuses.

```python
>>> rows_with_lengths = occura.Rows(
...     "cron-kubernetes", ["0 22 * * 0", "0 9 * * 1"], length=["PT10H", None]
... )
>>> entries = rows_with_lengths.spans(monday, later, 10)
>>> entries.row.tolist(), entries.start.tolist()
([0, 0, 1], [1736114400, 1736719200, 1736154000])
>>> entries.end.tolist()
[1736150400, 1736755200, 1736154000]

```

For a row whose `more` is true, open its schedule with `occura.open` and pass
the start and key of its last entry to `resume_overlapping`.

**Limits and continuing.** `effort` limits each row. `call_effort` limits the
call: every row that is attempted takes `effort` from it, whatever it needs, so
a call attempts at most `call_effort / effort` rows. With an `effort` of 0 it has
no effect. If it is less than `effort`, the call attempts no row, `resume` is the
first one, and a loop over the parts would not end. For `due`, `max_pairs`
limits the occurrences of the call, and a row is written whole or not at all.
It must be at least `max_items`. `spans` has `max_entries`, which does the same
for its entries. The row that does not fit is evaluated again in
the next call. With several threads, so are some rows after it. A call that stops at a limit has the row to
continue from in `resume`, which is otherwise None. That row and those after it
have the status 12, `not-attempted`.

`rows` is a `range` of the rows to ask, and all of them by default. The results,
and `after` and `group` if they are columns, have one entry for each of its
rows. `row` and `resume` count from the first row of the batch. Pass `best` to
the next call to go on with it, and each row only once. The results have an entry
for every row asked, attempted or not, so ask a part of a large batch at a time.
The parts together equal one call without a limit:

```python
>>> best, first = None, 0
>>> while first < len(rows):
...     asked = range(first, min(first + 10_000, len(rows)))
...     part = rows.earliest(
...         1_798_761_600, 2, best=best, call_effort=200_000, rows=asked
...     )
...     best = part.best
...     first = asked.stop if part.resume is None else part.resume
>>> best.row.tolist(), best.unix.tolist()
([0, 1], [1798794000, 1799053200])

```

`due` takes 16 bytes for each occurrence and `spans` 32, so `max_items` and the
window bound their memory. If memory runs out, a batch call is a `MemoryError` if this crate
or Python notices first. The engine cannot report it, and then the process
ends. Opening rows takes the most memory.

**Arrays.** Every result column is a read-only `memoryview` over one block of
memory. `status` and `reason` are uint32, `unix`, `row`, `key`, `start` and
`end` are int64 and `more` is bool. NumPy, Arrow and Polars read such a buffer without a copy:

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
columns of the rows that it attempts and copies the results. `threads` splits the rows over that many
threads, at most one for each processor. It never changes a result.
`rows.open()` uses one thread. Ctrl-C ends the other batch calls after the
rows in work, at most 16,384 for each thread, and fewer for `due` and `spans`
with a `max_items` over 16. It does not end `rows.open()`. A single call
releases the lock only if its `effort` is over the default, and it does not look
for signals.

## Development

```sh
mise run python        # build a wheel and test it on Python 3.11 and 3.14
mise run python-bench  # compare with python-dateutil and croniter
```

The tests run [the conformance cases](../../docs/testing.md#conformance-cases).
They compare every member of every case, single and batch, and fail on a list or
a kind of call that they do not know.
[Measurements](../../docs/performance.md#python-package) are with the others.
There is no unsafe code in this crate, and the compiler enforces that. The
wheel uses the stable ABI, so each platform has one for all versions. That ABI
does not cover free-threaded builds of Python.
