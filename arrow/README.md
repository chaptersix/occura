# occura-arrow

The batch calls of [the host API](../docs/host.md) over Arrow arrays, so that
columnar engines share one adapter. It holds no recurrence logic. It is not
published. `occura` and `occura-host` do not depend on Arrow.

## Calls

`Schedules` borrows a column for each argument of `open`: `format` and `text`,
and optionally `start`, `zone`, `policy` and `length`, of any UTF-8 type. A null
`format` or `text` makes every result of the row null. A null elsewhere is an
absent argument.

An `Evaluator` answers them. Keep one for all the record batches of a scan: it
keeps the time zones that it has loaded, which changes no result.

| Call | Columns of the result |
|---|---|
| `next(schedules, after)` | `status`, `reason`: uint32. `next`: timestamp, null unless the status is 0 |
| `due(schedules, start, end, max_items)` | `status`, `reason`, `more`: whether the window holds more. `items`: a list of timestamps |
| `spans(schedules, start, end, max_items)` | The same, with `items` a list of structs of `key`, `start` and `end` |

Timestamps are in seconds with the zone `UTC`. `after` is one number of Unix
seconds or a column, of timestamps of any unit or of int64 seconds. A fraction
of a second is an error. `status_messages(status, reason)` gives the text of
each pair of codes.

`effort` limits the work of each row, 100,000 unless given. `call_effort` limits
a call, and `until` cancels one before its next row. The rows that are not
attempted have the status 12, `not-attempted`. A call has no limit on its items,
so `max_items`, the window and the number of rows bound its memory.

`open_calendar` reads an iCalendar file. `Calendar::rows` gives `kind`, `uid`,
`method`, `line` and `fault_line`, and `Calendar::next`, `due` and `spans` ask
its rows.

The arrays are those of arrow-rs. To pass one through the Arrow C Data
Interface, use `arrow_array::ffi` with the feature `ffi`.

## Tests

```sh
mise run arrow
```

The tests compare the calls with `occura-host` row by row and run
[the conformance cases](../docs/testing.md#conformance-cases) for `next`,
`between` as `due`, `overlapping` as `spans`, and calendars. The crate has no
`previous`, `matches`, `resume`, `resume_overlapping`, `end_of`, `earliest` or
`least`, and leaves out those cases. It also leaves out the batch cases that stop
for lack of room for items.
