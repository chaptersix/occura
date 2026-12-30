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
`reason`. For a fault of [a calendar file](#calendar-files) `line` is its line,
and otherwise None. There is one class for each status, all under `OccuraError`:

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

`batch.row(row)` is the schedule of one row of a `Batch`, with every call of
one that `occura.open` returns. It stays valid without the batch, and so keeps
the whole batch in memory. A row that did not open raises its error, and a number
that is not a row is an `IndexError`, or an `OverflowError` if it does not fit in
64 bits. For a row whose `more` is true, pass the start and key of its last entry to its
`resume_overlapping`. `Rows` has no `row`: open the schedule with `occura.open`.

```pycon
>>> batch = rows_with_lengths.open()
>>> batch.row(1).next(monday)
1736154000

```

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

**Cancelling.** The batch calls of `Rows` and `Batch` take `cancel`, an
`occura.Cancel`. Once another thread calls its `cancel()`, the call ends before
its next row and returns as at a limit, with the row to continue from in
`resume`. This is [cooperative](../../docs/host.md#cancellation): a query that
has started runs to its `effort`. The flag stays set, so take a new one for the
next call. A call evaluates without the interpreter lock, so any thread can set
it.

```python
>>> cancel = occura.Cancel()
>>> cancel.cancel()
>>> rows.next(1_798_761_600, cancel=cancel).resume
0

```

**Messages.** `occura.status_message(status, reason)` is the text of the two
codes of a row, or None for codes that this build does not know:

```python
>>> answers = rows.next(1_798_761_600)
>>> occura.status_message(answers.status[2], answers.reason[2])
'invalid: range'

```

**Zones.** `Rows` keeps the time zones that it has loaded, so a later call of
the same object does not load them again. That changes no result.

**Repeated rows.** Equal rows with an equal cursor are evaluated once, but only
within the same 16,384 rows or fewer, since a call looks for signals between
such blocks. If costly schedules repeat, pass each once.

**Threads and the interpreter lock.** A batch call releases the lock while it
evaluates, and so do `rows.open()` and `open_calendar`. It holds the lock while it reads the
columns of the rows that it attempts and copies the results. `threads` splits the rows over that many
threads, at most one for each processor. It never changes a result.
`rows.open()` and `open_calendar` use one thread. Ctrl-C ends the other batch calls after the
rows in work, at most 16,384 for each thread, and fewer for `due` and `spans`
with a `max_items` over 16. It does not end `rows.open()` or `open_calendar`. A single call
releases the lock only if its `effort` is over the default, and it does not look
for signals.

## Temporal specs

`open_temporal_spec` opens the time selection of a
[Temporal `ScheduleSpec`](../../docs/host.md#temporal-specs) from values, without
JSON or Protobuf. All its arguments are keywords. A `TemporalCalendar` has a
list of `(start, end, step)` for each field, and no default is filled in. The
result is a `Schedule`.

```python
>>> noon = occura.TemporalCalendar(
...     second=[(0, 0, 0)], minute=[(0, 0, 0)], hour=[(12, 0, 0)],
...     day_of_month=[(1, 31, 1)], month=[(1, 12, 1)], day_of_week=[(1, 5, 1)],
... )
>>> weekdays = occura.open_temporal_spec(calendars=[noon], zone="Europe/London")
>>> weekdays.next(1_798_761_600)
1798804800
>>> occura.open_temporal_spec(intervals=[(3_600, 60)]).next(0)
60

```

## Calendar files

`open_calendar(text, zone=None, policy=None, zones="bundled")` reads an iCalendar file. Each
event is one row, with its moved and cancelled instances, and so is each to-do
and journal entry. The result is a `Calendar`, which is a `Batch` with columns
that say what each row is. [The host document](../../docs/host.md#calendars) has
the meaning of a row, of `zone` and of `policy`.

A TZID names a zone of the bundled data. With `zones="unknown"` the file's own
definition is used for a name that the bundled data does not have, such as that of a
Windows zone, and with `zones="file"` for every name that the file defines. [Which one to
choose](../../docs/host.md#where-zones-come-from) depends on the file.

```python
>>> file = b"""BEGIN:VCALENDAR
... VERSION:2.0
... BEGIN:VEVENT
... UID:standup@example.com
... DTSTART;TZID=America/New_York:20240603T120000
... DURATION:PT1H
... RRULE:FREQ=DAILY;COUNT=3
... END:VEVENT
... BEGIN:VEVENT
... UID:standup@example.com
... RECURRENCE-ID;TZID=America/New_York:20240604T120000
... DTSTART;TZID=America/New_York:20240604T150000
... DURATION:PT1H
... END:VEVENT
... BEGIN:VEVENT
... UID:wrong@example.com
... DTSTART:20240631T090000Z
... END:VEVENT
... END:VCALENDAR
... """
>>> calendar = occura.open_calendar(file)
>>> calendar.uid
('standup@example.com', 'wrong@example.com')
>>> june = datetime(2024, 6, 1, tzinfo=timezone.utc), datetime(2024, 7, 1, tzinfo=timezone.utc)
>>> found = calendar.spans(*june, 100)
>>> for row, start in zip(found.row, found.start):
...     print(calendar.uid[row], datetime.fromtimestamp(start, timezone.utc))
standup@example.com 2024-06-03 16:00:00+00:00
standup@example.com 2024-06-04 19:00:00+00:00
standup@example.com 2024-06-05 16:00:00+00:00

```

Open the file in binary mode and pass its `bytes`, or another buffer of bytes. A
`str` is read as its UTF-8. Do not decode a file first: a long line can be folded
inside a character, and one line that is not UTF-8 would keep the whole file
from opening, where `open_calendar` mostly refuses one event.

| Column | Value for each row |
|---|---|
| `kind` | `"VEVENT"`, `"VTODO"` or `"VJOURNAL"` |
| `uid` | The UID, or None if the row has none that can be read. Two rows can have the same one |
| `method` | The METHOD of the calendar object, or None. A row with one is a message about an event |
| `line` | The line where the row begins, from 1 |
| `fault_line` | The line of the fault of the row, or 0 if it has none |

`calendar.zone_versions(row)` is the name and version of every time zone that
the row used, or None for a row that did not open. `calendar.row(row).unmatched()`
gives [the changed instances that no rule contains](../../docs/host.md#calls-on-rows).

The first three are tuples, and the lines are int64 arrays like the results of
a batch call. The `Batch` of `rows.open()` has none of these columns.

**Faults.** An event with a fault does not raise. Its `status` and `reason` are
in the results of every batch call that attempts its row, and `fault_line` says
where to look:

```python
>>> states = calendar.next(0)
>>> for row, line in enumerate(calendar.fault_line):
...     if line:
...         print(calendar.uid[row], line, occura.STATUS_NAMES[states.status[row]])
wrong@example.com 15 invalid

```

A fault of the whole file, such as one that was cut short, raises the exception
of its status, with the line in `line`. So does an unknown `zone`, `policy` or `zones`,
where `line` is None:

```python
>>> try:
...     occura.open_calendar(file[:-15])
... except occura.Invalid as error:
...     print(error.line)
1

```

**What a row does not have.** There is no `Schedule` for a row, and so no
`resume` or `resume_overlapping`. If `more` is true, ask again with a greater
`max_items`, up to 65,536, or a shorter window. `previous` and `end_of` do not
exist for a calendar at all. `previous` is for the cron formats alone. Two
instances that start together can have different ends, so a start does not have
one end: `spans` gives each instance with its own. There the key of a moved
instance is its start before the move.

`open_calendar` has no `effort`. A file of the greatest size, 16 MiB, can take a few
seconds, and Ctrl-C has to wait for it. Limit the size of files that you do not
trust.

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
