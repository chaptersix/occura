# Keeping a stored index of next times

A scheduler can keep one next time per schedule in its own store and compute
only the row that fired. This page says when that pays, what to store and when
a stored time must be computed again. Occura has no index type. The calls are
those of [the host API](host.md).
[The example](../host/examples/stored_index.rs) adds, runs, catches up, edits
and upgrades rows in a map. [A simulation](../design/stored_index.rs) compares
these steps with a full recompute.

## Recompute or keep an index

| Need | Use |
|---|---|
| Show, check or rebuild next times | [`next` of a batch](host.md#batches) |
| All occurrences in a window, such as a day view | `due` of a batch, or `between` |
| Find what is due on every tick, over many schedules | A stored index |

On the machine of [the batch measurements](performance.md#batches), `next` for
a million plain schedules took 0.17 s on one thread if the batch was kept in
memory, at 776 bytes per row, and 0.9 s from text. Costly rules took longer, up
to about 440 µs each. A `due` call can cost far more than `next`: 70 s for a
day of the same rows, nearly all of it in minutely rules.

For a few thousand schedules, or a tick every few minutes, recomputing is
simpler. Keep the time of the last tick and call `due` with the window
`last + 1 .. now + 1`. `next(now)` does not find due work, because it is
strictly after now.

## What to store

| Column | Content |
|---|---|
| Schedule | Format, text, start, zone and policy, as given to `open` |
| Cursor | The instant after which the next time was computed |
| Next time | The value of `next(cursor)`, or nothing. Index this column |
| Status | The status code of that call |
| Versions | The engine, the tzdb and the profile of the row's format, from [`versions()`](host.md#versions). For a row of [a calendar](host.md#calendars) also `icalendar`, and in Rust `zone_versions` of the row |

One rule holds for every row at all times:

> The next time and status are the result of `next` for the row's schedule
> after the row's cursor, computed with the row's versions.

Write all of these columns together, in one transaction. A row whose status is
not 0 has no next time and is never due, but keep it:

* `known-empty` and `exhausted` are answers. The schedule is finished until it
  is edited or a version changes.
* `budget-exceeded` is not an answer. Call again with the same cursor and more
  effort. An upgrade needs the larger limit again, so store it if you use one.
* `not-attempted` is not an answer either. A batch call gives it to rows that it
  did not reach. Never store it. Leave those rows as they were and
  [continue the call](host.md#batches) from the row that it returned.
* The others need an edit or new zone data. `missing-time` and
  `repeated-time`, from the policy `reject`, are the exception: if `open`
  succeeds and the rule has no COUNT, a cursor past the change also works.
  With COUNT [later queries can fail too](engine.md#when-a-dst-error-affects-a-query).

Show rows with any status from 3 up to someone. They have stopped silently.

## Advancing

A row is due if its next time is at or before now. `next` is strict, so an
occurrence at the cursor itself is not returned again.

| Event | New cursor |
|---|---|
| Schedule added | Now. One second earlier to include an occurrence at this second |
| Occurrence run | The next time that was stored, not the clock |
| Late or missed, run every one | The same, repeated until the row is not due |
| Late or missed, skip | Now |
| Schedule, zone or policy edited | As for a new schedule, or the old cursor if that is later |
| Paused | The cursor stays |
| Resumed | As for a late occurrence: run every one, or skip |
| Version changed | The cursor stays |

**Now.** Read the clock once for each step. The due check, the list of missed
occurrences and the new cursor must use the same value, or an occurrence
between two readings is lost. Adding, editing and skipping with a clock that
runs ahead drops the occurrences up to that time, and correcting the clock does
not bring them back.

**Fires.** Advance from the stored next time, even if the fire is late.
Advancing from the clock drops every occurrence in between. Advancing from the
old cursor returns the same occurrence for ever.

**Late and missed fires.** Whether to run each missed occurrence, one for all
of them or none is the host's choice. To run each, repeat the step above. To
run at most one, list what was missed with `between(cursor + 1, now + 1)`, then
set the cursor to now. The list is a page, so check `more`. Both ways end with
the same next time, unless the policy is `reject` and a change lies in between.
Then running each stops at the change, and `between` fails with the same status
and no list. Setting the cursor to now can still work.

**Edits.** An old cursor with a new rule would return occurrences of the new
rule from before the edit. First decide what happens to an occurrence of the
old rule that is already due, since the edit drops it. The cursor never moves
back, so a corrected clock does not repeat a fire. COUNT still counts from
DTSTART, not from the edit.

**Pausing.** Keep a paused row and leave it out of the search for due rows. On
resuming, its next time can be long past. With the old cursor it would run the
whole backlog, so choose as for a late fire. Version changes apply to paused
rows too.

**Two workers.** Update a row only if its schedule, cursor and versions are
still those that were read. If they are not, read the row again. This holds
for every update: fires, skips, edits, retries with more effort and upgrades.
A retry or an upgrade that writes back an old cursor would repeat a fire. The
condition keeps the index right, but two workers can still both run the job if
they update afterwards. Update first and run only if the update took effect,
or take a lease on the row. If the update comes first, a crash before the run
loses it.

## When a version changes

A new version can move, add or remove occurrences, so stored next times can be
wrong until they are computed again. Compare each row's versions with
`versions()` when the process starts:

| Changed | Rows to compute |
|---|---|
| Engine | All |
| tzdb | Those with a zone |
| Profile | Those with that format |
| `icalendar` | Those of calendar files |
| `zone_versions` of a calendar row | That row |

A zone that a calendar file [defines itself](host.md#where-zones-come-from) has
no part in `versions()`. `zone_versions`, which only Rust has, names it. Elsewhere,
keep the file, or a hash of it, beside such a row and compute the row again when
the file changes.

Compute them with `next` of a batch and `After::Each`, each row after its own
stored cursor, and store the result with the new versions. Do not use now as
the cursor: an occurrence that became due and has not run would be lost.

If the call has an overall limit, it can stop early and return the row to
continue from. Store only the rows before that one. The new versions on a
`not-attempted` row would mark it as done, without a next time, and it would
never be due again.

Work in ranges and commit each one, with the condition on
[every update](#advancing). After a crash, the rows that still have old versions
are those left to do.

Do this before the new build looks for due rows. An occurrence that moved
earlier is otherwise found late. Compare versions for equality, not order, and
do not let two builds with different versions fire from one index. The engine
version is that of the crate, so it does not tell apart two builds of
unreleased source. Add your own revision if you use those.

Near the cursor, new zone data can repeat or lose a local time. The index is
right in both cases, since it knows only instants:

* 09:00 ran at 08:00 UTC, and new data puts the same 09:00 at 09:00 UTC. It is
  after the cursor and comes a second time.
* The cursor is 08:30 UTC, from an edit, with 09:00 still to come at 09:00 UTC.
  New data puts it at 08:00 UTC. It is before the cursor and never comes.

A host that must run each local time exactly once should look at the rows whose
next time changed, before it overwrites the old one.

### Finding the affected rows

`Context::compare_zone` of the `occura` crate lists the instants that two
snapshots of a zone add and remove in a window. For a stored next time, the
window is `cursor + 1 .. next + 1`. If nothing is added or removed in it, the
next time stands, and only the versions need to be written. On a difference or
an error, compute the row again.

This does not save work. It evaluates the window twice, where the recompute is
one `next`. Use it to report which occurrences moved, not to maintain the
index. It has other limits too:

* The host API does not have it, and always uses the bundled data. Batches do
  not take a caller's snapshot either.
* A build bundles one version of the data. To compare two, the caller supplies
  the other as a table for `Zone::new`.
* It takes an RRULE `Schedule`. For cron, compile the expression in both zones
  and compare the pages of `between`.
* It needs a window with an end, so it says nothing of a row without a next
  time.

## In a database

A sketch, with a partial index on the next time:

```sql
CREATE INDEX due ON schedules (next_at) WHERE next_at IS NOT NULL;

-- Due.
SELECT * FROM schedules
 WHERE next_at <= :now AND NOT paused AND versions = :versions
 ORDER BY next_at LIMIT 100;

-- Left to compute after an upgrade.
SELECT * FROM schedules WHERE versions <> :versions LIMIT 1000;

-- Every update. A retry and an upgrade set the cursor to its old value.
UPDATE schedules
   SET cursor_at = :cursor, next_at = :next, status = :status, versions = :versions
 WHERE id = :id AND revision = :revision
   AND cursor_at = :old_cursor AND versions = :old_versions;
```

`versions` depends on the format, so run the queries for each format or join a
table of current versions. `revision` changes on every edit of the schedule. An
update of no rows means that another worker or an edit came first.

## What Occura does not provide

* Storage, transactions and the search for due rows.
* Locks or leases between workers.
* Timers, firing, retries and overlap rules. In particular, whether a crash
  between the run and the update repeats the run or loses it depends on which
  the host does first.
* Jitter. Store the nominal time as the next time and the cursor, and add the
  jitter when the job starts. A jittered cursor can skip an occurrence.
