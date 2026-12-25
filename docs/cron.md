# Cron profiles

Occura evaluates cron expressions under `occura::recurrence::cron`. Each
dialect is a versioned profile with its own grammar, validation, defaults
and evaluation rule. A profile accepts an input only where the pinned
implementations agree on its meaning. Inputs that the sources leave
undefined, or that pinned versions interpret differently, are rejected as
`Unsupported`. Inputs that every pinned implementation rejects are
`Invalid`. The exact source text is retained by `Cron::source`.

If an input has an `Invalid` part, the result is `Invalid`, even when
another part is `Unsupported`. Otherwise any `Unsupported` part makes the
result `Unsupported`.

Sources were read on 2026-12-18. Behaviour marked *observed* was executed
against the named release. See [the research notes](#sources) for links.

## Shared model

A cron expression denotes a set of **local civil labels**: whole seconds
of a proleptic Gregorian wall clock in years 0001–9999. A label matches
when this predicate holds.

```
second ∈ S  ∧  minute ∈ M  ∧  hour ∈ H  ∧  year ∈ Y  ∧  day(y, m, d)
```

Profiles without a seconds field use S = {0}. Five-field profiles
use Y = all years. Quartz and EventBridge restrict Y to 1970–2199, even
when the optional Quartz year is omitted. `day` combines month, day of
month and day of week according to the profile. For POSIX a weekday can
match outside the selected months. Weekdays use the proleptic Gregorian
calendar.

Labels become instants exactly as RFC 5545 local times do. In UTC the
label is the instant. In a zone, a label in a gap or overlap resolves by a
[policy](engine.md): `Gap` ∈ {Skip, ShiftForward, ShiftBackward,
Transition, Error} and `Overlap` ∈ {Earlier, Later, Both, Skip, Error}.
Callers can override profile defaults. `Policy::sub_daily` is ignored,
because an expression matches labels and has no steps. EventBridge
requires an explicit policy in a zone. Distinct labels resolving to one
instant produce one occurrence.

Evaluation answers the same queries as RRULE plans: strict successor,
membership, and pages over half-open UTC windows, with a work budget. It also
answers [the previous occurrence](#previous-occurrence).
One work unit is charged for each year or month the search skips, for
each civil day it inspects, and for each day whose clock fields it
inspects. A jump across several rejected years charges once per year
intersecting the civil search interval, including partial years. Each
search for a matching label inspects at most 400 years of civil
time beyond its starting label for expressions without a year field,
because the Gregorian calendar repeats every 146,097 days, a multiple
of seven. If no label matches in that span, no label matches later.

`Cron` reports the dialect and the selected values of each field. `Eq` and
`Hash` cover the dialect, those values, the day rule, whether a Vixie job is
a wildcard job, and the zone name and comment of a Temporal string. They do
not cover the rest of the source text. Expressions that match the same
labels through different fields are unequal, and so are equal fields under
different dialects. There is no cron builder, because each dialect has its
own grammar.

## Labels that a window needs

A label outside every gap and overlap has one instant. A label L in the gap or
overlap of a change has two UTC projections. Let the change at the instant T be
from offset a to offset b, with w = |b − a|. The projections are

```
e = L − max(a, b)        l = L − min(a, b) = e + w
T + min(a, b) ≤ L < T + max(a, b),   so   T − w ≤ e < T ≤ l < T + w
```

A window from lo up to but not including hi needs a matching label when e < hi
and l ≥ lo. That is [the rule for errors](engine.md#when-a-dst-error-affects-a-query),
and the instants that a policy selects lie between e and l. It follows that:

* A change has a say in a window whenever T − w < hi and T + w > lo. Offsets are
  strictly within ±24 hours, so w is less than 48 hours. A window can need labels
  of a change that is up to two days after its end or before its start.
* The needed labels lie from lo + min up to but not including hi + max, where min
  and max are over the offsets in force in the window *and* on both sides of
  each such change. The offsets in force in the window alone are not enough: a
  gap raises the offset after T, and with it the labels below hi + max.
* For an overlap the offset before T is the greater one. It is in force up to T,
  so it bounds the labels below hi.

This holds for a caller's table and for a bundled zone alike. The bundled zones
have changes of a day in both directions. A cutoff takes the place of hi when a
query stops before the end of its window.

**Example.** Apia changed from −10:00 to +14:00 at T = 2011-12-30T10:00Z, so w is
24 hours. The gap has the labels of December 30. Its label 03:00 has
e = 2011-12-29T13:00Z, a day before the 13:00Z of December 30, which is l. Take
`0 3 * * *` and the window from 2011-12-26T09:00Z to 2011-12-29T13:00:01Z. The
offset in the whole window is −10:00, and hi + (−10:00) is the label December 29
03:00:01. The needed label December 30 03:00 is beyond that and below
hi + 14:00, December 30 03:00:01.

| Gap policy | `between` |
|---|---|
| Error | `MissingTime`, since e < hi. With hi one second earlier it is 13:00Z of December 26, 27 and 28 |
| ShiftBackward | 13:00Z of December 26 to 29. December 29 and 30 give the last one |
| ShiftForward, Transition, Skip | The same four, all from their own labels |

`0 3 30 12 *` has only the missing label. The same window has one occurrence with
ShiftBackward, 2011-12-29T13:00Z, and none with ShiftForward, Transition or Skip.

Which labels are needed depends on the policy. For the change above, the matching
labels L that a window needs are:

| Label | Policy | Needed if |
|---|---|---|
| outside every gap and overlap | any | lo + o ≤ L < hi + o, with o the offset in force |
| in a gap or overlap | Skip | never |
| in a gap | ShiftForward | lo + a ≤ L < hi + a |
| in a gap | ShiftBackward | lo + b ≤ L < hi + b |
| in a gap | Transition | lo ≤ T < hi, and then every label in the gap |
| in an overlap | Earlier | lo + a ≤ L < hi + a |
| in an overlap | Later | lo + b ≤ L < hi + b |
| in an overlap | Both | either of these two |
| in a gap or overlap | Error | lo + min(a, b) ≤ L < hi + max(a, b) |

Near the start of year 1 and the end of year 9999 the policy can give a label an instant outside
the era. Such a label [counts as rejected](engine.md#civil-range-errors-at-a-transition),
so the last line holds for it.

A search visits labels in order. After one that says nothing about its window it
goes on at the next label that the window needs. So an expression that matches
every second does not pay for the labels between the offsets on the two sides of a
change, or for a day of labels after its answer. The exception is an
[overlap query](engine.md#search-and-work) of a cron plan near a gap whose labels
the policy shifts or rejects. Its page can go through the labels between two
ranges that it needs, which take less than two days, and pays for them. Within
six days of the ends of the era a search visits every label.

## Previous occurrence

`previous` is the mirror of `next`: the greatest occurrence strictly before
a cursor. It holds for every dialect, because it is defined on instants. Let
O be the set of occurrences of a plan in years 0001–9999, resolved by the
plan's policy as [above](#shared-model). For a cursor t, itself an instant
of those years:

```
previous(t) = max { o ∈ O : o < t }
```

**Outcomes.** An instant, or `Exhausted` if O has nothing before t. Then no
earlier occurrence exists from 0001-01-01T00:00:00Z on, and for Quartz and
EventBridge none with a local label from 1970 on. `next` uses the same word
for the other direction. The outcome is never `KnownEmpty`, which
[the engine](engine.md#costs-and-outcomes) reserves for a plan without a
rule, even if the expression matches no date at all, as `0 0 31 2 *`. The
first second of year 1 has no predecessor. The last second of year 9999 is
the predecessor of no cursor, just as `next` never returns the first second
of year 1.

**Repeated and skipped times.** The order is that of instants and not of
labels.

* A repeated label has the instants that the policy selects. With Both, a
  cursor after the overlap gives the later one first and the earlier one next.
* A label in a gap has no instant with Skip. A shift or Transition gives it
  one, which can be later than the instant of a later label, or equal to it.
  Equal instants are one occurrence.
* The Vixie default chooses per label, by the job and the change, as in its
  [table](#dialectvixie).

**Round trips.** For every instant t, when neither query fails:

* `next(previous(t))` is t if t is an occurrence, and otherwise `next(t)`.
* `previous(next(t))` is t if t is an occurrence, and otherwise `previous(t)`.
* If the window [s, t) has an occurrence, `previous(t)` is the last item of
  its last page. If it has none, `previous(t)` is before s or `Exhausted`.

The first holds only if `previous(t)` is an instant, and the second only if
`next(t)` is.

**Errors.** A matching label that the policy rejects fails the query only if
it could change the answer. This is
[the rule of the other queries](engine.md#when-a-dst-error-affects-a-query)
with the needed interval at the other end. Let e ≤ l be the two UTC
projections of the label, and r the greatest occurrence before t among the
labels that are not rejected. The label fails the query if e < t and l > r,
or if e < t and l ≥ 0001-01-01T00:00:00Z when there is no r. Only e, l and r
decide, even if no whole second lies between r and t. The error is
`MissingTime` or `RepeatedTime`, and `Unsupported` for a change of exactly
three hours backward under the Vixie default. If several labels qualify, the
greatest one gives the error. A label that the policy resolves to an instant
outside years 1 through 9999 is `OutOfRange` under the same condition, as
[elsewhere](engine.md#civil-range-errors-at-a-transition). Only the instant
is checked, not its local reading. Such a label counts as rejected as a whole,
so with Both its other instant is not r. At 0001-01-01T00:00:00Z nothing can
change the answer, so the outcome there is `Exhausted` and no label fails.

**Work.** The units are those of the other queries: one for each year or
month skipped, each day inspected and each day whose clock fields are
inspected, and one per year for a jump across rejected years. Each search for
a matching label inspects at most 400 years of civil time before its starting
label for an expression without a year field. Insufficient work is
`BudgetExceeded`, without a partial answer. In a zone, a query can go on
after it has a candidate, because an earlier label can have a later instant.
It then goes on at the next label
[that it needs](#labels-that-a-window-needs). `previous` allocates nothing.

**Examples.** New York changes at 2025-03-09T07:00Z (02:00 EST to 03:00 EDT)
and 2025-11-02T06:00Z (02:00 EDT to 01:00 EST). Lord Howe changes at
2025-10-04T15:30Z, from +10:30 at 02:00 to +11 at 02:30.

| Fields (minute first) | Zone and policy | Cursor | Previous |
|---|---|---|---|
| `30 9 * * 1-5` | UTC | 2025-01-06T09:30Z, a Monday | 2025-01-03T09:30Z |
| `0 0 29 2 *` | UTC | 2104-02-29T00:00Z | 2096-02-29T00:00Z |
| `0 0 1 1 *` | UTC | 0001-01-01T00:00:01Z | 0001-01-01T00:00Z |
| `0 0 1 1 *` | UTC | 0001-01-01T00:00Z | `Exhausted` |
| `30 2 * * *` | New York, gap Skip | 2025-03-09T12:00Z | 2025-03-08T07:30Z |
| `30 2 * * *` | New York, gap ShiftForward | 2025-03-09T12:00Z | 2025-03-09T07:30Z |
| `30 2 * * *` | New York, gap ShiftBackward | 2025-03-09T12:00Z | 2025-03-09T06:30Z |
| `30 2 * * *` | New York, gap Transition | 2025-03-09T12:00Z | 2025-03-09T07:00Z |
| `30 2 * * *` | New York, gap Error | 2025-03-09T12:00Z | `MissingTime`: e = 06:30Z, l = 07:30Z, r is the day before |
| `30 2 * * *` | New York, gap Error | 2025-03-09T06:30Z | 2025-03-08T07:30Z, since e is not before the cursor |
| `30 2,3 * * *` | New York, gap Error | 2025-03-09T07:30:01Z | 2025-03-09T07:30Z from the label 03:30, since l = r for 02:30. One second earlier it is `MissingTime` |
| `30 1 * * *` | New York, overlap Both | 2025-11-02T12:00Z | 2025-11-02T06:30Z, and 05:30Z before that |
| `30 1 * * *` | New York, overlap Earlier | 2025-11-02T12:00Z | 2025-11-02T05:30Z |
| `30 1 * * *` | New York, overlap Later | 2025-11-02T06:30Z | 2025-11-01T05:30Z |
| `15,30 2 * * *` | Lord Howe, gap ShiftForward | 2025-10-04T16:00Z | 2025-10-04T15:45Z from the label 02:15, and 15:30Z from 02:30 before that |

There is no local counterpart of `Cron::next_local` and no backward paging.
RRULE plans, `temporal::SpecPlan` and `RecurrenceSet` have no `previous`.

## Common lexical rules

Unless a profile says otherwise:

* Fields are separated by one or more ASCII spaces or tabs. Leading and
  trailing spaces and tabs are ignored. Any other character outside the
  field grammar is `Invalid`. Input is limited to 1,024 bytes
  (`InputLimit`).
* Numbers are ASCII decimal digits. Leading zeros are allowed (`05`).
* A field is a comma-separated list of items. Empty items are `Invalid`.
* `a-b` is the inclusive range. `*` is the whole field range.
* `*/n` steps from the field minimum. `a-b/n` steps from `a`. A step
  never wraps past the range end.
* Names are three letters, matched case-insensitively: `JAN`–`DEC`
  for months 1–12 and `SUN`–`SAT` for weekdays.

| Field | Range |
|---|---|
| second | 0–59 |
| minute | 0–59 |
| hour | 0–23 |
| day of month | 1–31 |
| month | 1–12 |

A day of month beyond the length of a month never matches in that month.

## `Dialect::Posix2017`

IEEE Std 1003.1-2017, XCU `crontab`, INPUT FILES. Five fields: minute,
hour, day of month, month, day of week (0–6, 0 = Sunday). Each field is
`*` or a list of numbers and ranges `a-b` with `a ≤ b`. No steps, names,
`?`, special characters, macros or weekday 7. Ranges with `a > b` are
`Unsupported` (the standard does not define them). Out-of-range numbers
are `Invalid`.

The day rule follows the text of the standard literally. A field is
*restricted* when it is not exactly `*`.

* If day of week is not restricted: month ∧ day of month.
* If day of week is restricted and neither month nor day of month is:
  day of week alone (month is `*`).
* Otherwise: (month ∧ day of month) ∨ day of week.

The month field therefore sits on the day-of-month side of the
disjunction. Vixie-family daemons instead compute month ∧ (day of month
∨ day of week). Use `Dialect::Vixie` for that behaviour.

The standard says nothing about time zones. The default policy is
`PRE_TRANSITION`, Occura's RFC 5545 default.

## `Dialect::Vixie`

The grammar shared by Vixie cron 4.1 (`vixie/cron` master), Debian cron
3.0pl1 with its patch series, and cronie 1.7. Five fields as in POSIX.
Day of week is 0–7, where 0 and 7 are both Sunday.

* Items: `*`, `*/n`, `a`, `a-b`, `a-b/n`. Names for month and day of
  week, also as range ends. `n ≥ 1`. A token is a maximal run of ASCII
  letters and digits; it must be a number or a name.
* `Invalid`: step 0, `a/n` (step on a single value), month 0, day of
  month 0, out-of-range values, tokens that are neither a number nor a
  name of the field (including `L`, `W` and names that are not exactly
  three letters), empty items, and a wrong number of fields.
* `Unsupported`, because the pinned implementations disagree:
  * a range `a-b` with `a > b` (Vixie master and cronie master reject,
    Debian and cronie 1.7 accept it as an empty set);
  * `a-b/n` with `a < b` and `n > b - min`, or `*/n` with
    `n > max - min`, where `min` and `max` bound the field (Vixie master's
    `set_range` then selects the whole range, Debian and cronie select
    only `a`);
  * text after a complete item other than `,` or the end of the field,
    such as `1;2`, `*5`, `*-5`, `1-2-3` or `*/5;`. Every token, steps
    included, is a maximal run of letters and digits, so `*/5x` is
    `Invalid`. Debian reads each item
    as `*` or `a[-b]`, then an optional `/n`, and skips the rest of the
    field. Vixie master and cronie reject it. Only the part Debian reads is
    checked, so `1;x` is `Unsupported` and `99;1` is `Invalid`;
  * a day-of-month field that is exactly `$` (Vixie master: last day) and
    an item that begins with `~` (cronie: random choice). An item that
    begins with any other character that is not a letter, digit or `*`
    (such as `;`, `?`, `#` or `-`) is `Invalid`, as is a missing range
    end or step;
  * a token longer than ten characters, or a number above 2^31 − 1
    (buffer limits and `atoi` overflow differ).
* Macros, lowercase only, as the whole expression: `@yearly` and
  `@annually` = `0 0 1 1 *`, `@monthly` = `0 0 1 * *`, `@weekly` =
  `0 0 * * 0`, `@daily` and `@midnight` = `0 0 * * *`, `@hourly` =
  `0 * * * *`. `@reboot` is `Unsupported`: it is not a time schedule.

Day rule. A day field is *starred* when its text begins with `*`, so
`*/2` is starred. If either day field is starred: month ∧ day of month ∧
day of week. Otherwise: month ∧ (day of month ∨ day of week). For macros,
`@weekly` has a starred day of month, and all others star both day fields.

Daylight saving time. These daemons poll a wall-clock minute counter. A
job is a *wildcard job* when its minute or hour field text begins with `*`,
or it is `@hourly`. For a transition that changes the offset by less than
three hours:

| Job | Gap (clock jumps forward) | Overlap (clock repeats) |
|---|---|---|
| wildcard | Skip | Both |
| fixed time | Transition (runs at the change) | Earlier (first pass) |

For a change of more than three hours the daemon treats the clock as
reset: every job uses Skip and Both. For exactly three hours backward the
versions differ, so evaluation fails with `Unsupported`. Exactly three
hours forward follows the first table in all versions. A caller-supplied
policy replaces this rule entirely.

## `Dialect::Quartz`

`org.quartz.CronExpression` from Quartz 2.3.2, restricted to inputs whose
meaning also holds in Quartz main. Six or seven fields: second, minute,
hour, day of month, month, day of week (1–7, 1 = Sunday), optional year.

* Items as Vixie plus `a/n`, which means `a-max/n`. `*/n` steps from the
  field minimum, which is 1 for day of month, month and day of week.
  `*/0` means `*` and `a/0` means `a`. `a-b/0` is `Unsupported`.
* For `*/n` and `a/n`, `n` above 59 (second, minute), 23 (hour), 31 (day
  of month), 12 (month) or 7 (day of week) is `Invalid`.
* A range `a-b` with `a > b` wraps: it denotes `a`, `a+1`, … taken
  modulo 60, 60, 24, 31, 12 or 7 for the six fields, mapping 0 to the
  maximum in fields that start at 1, through `b`. A step on a wrapping
  range is `Unsupported`. Year ranges must be ascending. A descending one is
  `Invalid`, even when an end is outside 1970–2199.
* Ranges must use two numbers or two names. Mixed endpoints are
  `Invalid`. A step on a name or named range is `Unsupported`. Both
  Quartz 2.3.2 and main silently ignore the step, reading `JAN/2` as
  January alone and `MON-FRI/2` as all five weekdays. Use numeric
  endpoints to request a step. This restriction is specific to Quartz.
* Exactly one of day of month and day of week must be `?`. Otherwise
  `Invalid`. `?` elsewhere is `Invalid`.
* Day of month also accepts, as its only item: `L` (last day), `L-n` with
  `1 ≤ n ≤ 27` (n days before the last), `LW` (last weekday), and `nW`
  with `1 ≤ n ≤ 28` (the weekday nearest day n within the month: if day n
  is Saturday use Friday, except that day 1 moves to Monday the 3rd; if
  Sunday use Monday, except that the last day moves to Friday). `L-n`
  with `n = 0` or `28 ≤ n ≤ 30` and `nW` with `29 ≤ n ≤ 31` are `Unsupported`
  (versions differ); larger values are `Invalid`.
* Day of week also accepts, as its only item: `L` (Saturday), `nL` with
  `1 ≤ n ≤ 7` (the last such weekday of the month), and `n#k` with
  `1 ≤ k ≤ 5` (the k-th such weekday; no match in months without one).
  Names may replace `n`. Out-of-range `n` or `k` is `Invalid`.
* Any other use of `L`, `W` or `#` (in a list or range, with a step, in
  another field, or combined such as `L-3W` or `6L#2`) is `Unsupported`.
* Allowed characters are ASCII letters, digits, `*`, `?`, `,`, `-`, `/`
  and `#`. Others are `Invalid`.
* Names are case-insensitive. Words of four or more letters whose first
  three letters form a name are `Unsupported` (Quartz reads only the first
  three letters). Other words are `Invalid`. EventBridge does the same,
  since its guide documents only three-letter names.
* An `L`, `nL`, `n#k`, `L-n`, `LW` or `nW` form is read as such only when
  it is the whole field. Otherwise the field is read as a list, so an
  invalid item beside such a form makes the field `Invalid`.
* A *special token* is exactly `L`, `W`, `LW`, or `nL` or `nW` where `n` is
  digits or a weekday name. Any other run of letters and digits that is not
  a number, a name or a long name (four or more letters that start with a
  name of the field) is `Invalid`, even if it contains `L` or `W`.
* In an item that is not a whole-field special form, a missing value, range
  end or step is `Invalid`, and so is a step that is not a number, a special
  token or an operand that contains `#`. A long name or a range as a step is
  therefore `Invalid`.
* `*` is valid only as the whole range part of an item. Joined to other text
  or used as a range end it is `Invalid`, unless it is in the same operand
  as a `#`.
* More than one `/` in an item is `Invalid`. A range with more than two ends
  is `Invalid`, unless one of its ends is a special token or contains `#`,
  when it is `Unsupported`.
* Outside a whole-field `n#k`, an operand that contains `#` (the text between
  `,`, `/` and `-`) is `Unsupported` and its text is not checked further, even
  if it contains `?`. The other operands of the item are still checked.
* A day-of-week field is read as `n#k` when `k` is digits and `n` is one run
  of letters and digits other than a special token. `n` is then classified
  as it would be alone in a list, and `k` outside 1–5 is `Invalid`.
* The step limit applies only after `*` or a valid number or name. Beside an
  `Unsupported` operand a numeric step is not checked.
* Year values outside 1970–2199 are `Unsupported`: Quartz accepts them but
  stops evaluating at a year that depends on when the class was loaded.
  Year steps accept any `n ≥ 1`; year `n = 0` is `Unsupported`.
* An eighth field is `Unsupported` (ignored by 2.3.2, rejected by main).

Evaluation is confined to the years 1970–2199, with or without a year
field. Quartz itself returns no fire time after the year in which its
class was loaded plus 100 (2126 for a class loaded in 2026), so it reports
nothing after that year where Occura still does. A year step such as
`2120/10` ends at that year in Quartz and at 2199 in Occura.

Day rule: the field that is not `?` alone. Default policy: gap Skip,
overlap Later. *Observed* with 2.3.2, 2.5.1 and main: a time in a gap
never fires that day, and a repeated time fires once, at the standard
time (second) occurrence.

## `Dialect::EventBridge`

Amazon EventBridge rule and Scheduler `cron(...)` expressions, from the
EventBridge user guide. The input is either `cron(fields)` or the bare
fields. Six fields: minute, hour, day of month, month, day of week (1–7,
1 = Sunday), year (1970–2199).

* Items as Quartz, including `a/n`. Mixed range endpoints and steps on
  names are permitted here, except that day of week does not
  accept steps. A step of 0, or above the field maximum, is
  `Unsupported`: the guide does not define it. Any step in the day-of-week
  field is `Invalid`, whatever its value or the item beside it.
* Day of month and day of week must not both be values or `*`
  (`Invalid`). Both `?` is `Unsupported`.
* Day of month: `L` and `nW` (`1 ≤ n ≤ 28`) as in Quartz, as the only
  item. Day of week: `L`, `nL` and `n#k` as in Quartz, as the only item.
  Any other use of `L`, `W` or `#` is `Unsupported`, including `L-n`,
  `LW` and `nW` with `n ≥ 29`. `0W` is `Invalid`.
* A wrapping range is documented only for hours (`20-2`) and is accepted
  there without a step. Wrapping ranges elsewhere or with a step, and
  names that are not uppercase, are `Unsupported`: the guide does not
  define them. Year values outside 1970–2199 are `Invalid`.
* Letters are uppercase in every example of the guide. An input with a
  lowercase letter is `Unsupported`, unless it is `Invalid` once
  uppercased.
* Allowed characters are as for Quartz. A wrong number of fields is
  `Invalid`. The wrapper is exactly `cron(` and `)` around the fields,
  with no space before `(`. Blanks around the wrapper are ignored.

Rules evaluate in UTC. [EventBridge Scheduler](https://docs.aws.amazon.com/scheduler/latest/UserGuide/schedule-types.html#daylist-savings-time)
skips missing times and runs once during a repeated hour. Its example
says to use the second occurrence, although 02:30 does not repeat in
Los Angeles on that date. Use `Gap::Skip` and `Overlap::Later` for that
interpretation. This shared profile requires an explicit policy in a zone
and returns `Unsupported` when it is omitted.

## `Dialect::Kubernetes`

The `schedule` of a Kubernetes `batch/v1` CronJob: `robfig/cron` v3
`ParseStandard` as wrapped by Kubernetes validation. Five fields as in
POSIX, day of week 0–6 (7 is `Invalid`).

* Fields split on any Unicode whitespace. List items split on commas,
  and empty items are ignored (`1,,2` = `1,2`). A field with no item at
  all (such as `,`) is `Unsupported`: robfig accepts it as an empty set.
* Items: `*` or `?` (identical, in every field), `*/n`, `a`, `a/n`
  (= `a-max/n`), `a-b`, `a-b/n`, names in any case. Numbers are ASCII
  digits with an optional leading `+` and a value of at most 2^63 − 1
  (Go's `strconv.Atoi`). `n ≥ 1`. A
  range with `a > b` is `Invalid`. Any other item is `Invalid`, except
  that `*` or `?` followed by `-` is `Unsupported` (robfig ignores the
  rest of the range).
* A descriptor must be the entire input, without surrounding whitespace.
* Any schedule containing the substring `TZ` is `Invalid` (use the
  CronJob `timeZone`, which corresponds to the zone given at evaluation).
* Descriptors: `@yearly`, `@annually`, `@monthly`, `@weekly`, `@daily`,
  `@midnight`, `@hourly`, lowercase. `@every ` followed by anything is
  `Unsupported`: it depends on the query time rather than denoting a set
  of instants. Bare `@every` is `Invalid`, as robfig rejects it.

Day rule. An item is *starred* when its range part is `*` or `?` and its
step is absent or 1. A day field is starred when any of its items is.
If either day field is starred: day of month ∧ day of week. Otherwise:
day of month ∨ day of week. Month is always conjoined. For descriptors,
the fields that are all values are starred.

Default policy: gap Skip, overlap Both. *Observed* with robfig v3: a
time in a gap does not fire that day, and a repeated time fires at every
instant showing it.

robfig's `Next` gives up after five years without a match. Occura
evaluates the full set, so a sparse schedule such as `0 0 29 2 *` has an
occurrence after 2097 (on 2104-02-29, since 2100 is not a leap year) that
robfig would not report.

## `Dialect::Temporal`

A field-form `cron_string` of a Temporal `ScheduleSpec`. The grammar, its
sources and the differences from the server are in
[Temporal schedule specs](temporal.md#cron-strings). In brief: five, six
or seven fields (the sixth is the year, 2000–2100), items `*`, `a`, `a-b`
and each with `/n`, name prefixes, day of week 0–7 with 7 read as Sunday,
a `#` comment and a `TZ=` or `CRON_TZ=` prefix. There are no special day
forms.

Day rule: day of month ∧ day of week, always. `0 0 13 * fri` is Friday
the 13th. Vixie, robfig and POSIX take the union when neither field is
starred, and read the same text as every 13th and every Friday.

`Cron::zone_name` and `Cron::comment` report the prefix and the comment.
`Cron::compile` is `MissingZone` when a prefix is present, and
`Cron::compile_in` is `Invalid` unless the zone has that name. `@every`
denotes an interval and is `Unsupported` here; `temporal::CronString`
accepts it.

Default policy: gap Skip, overlap Both, as for a Temporal calendar.

## Sources

* `go.temporal.io/server` v1.33.0 `service/worker/scheduler/calendar.go`
  and `go.temporal.io/api` `schedule/v1/message.proto`, for
  `Dialect::Temporal`.

* POSIX.1-2017 `crontab` (manpages-posix 2017a).
* `vixie/cron` master `entry.c`, `cron.c`; Debian cron 3.0pl1 as packaged
  in Ubuntu `cron_3.0pl1-213ubuntu2`; cronie 1.7.1, 1.7.2 and master.
* Quartz `CronExpression.java` at v2.3.2 and main; releases 2.3.2 and
  2.5.1 executed.
* `robfig/cron` v3 `parser.go`, `spec.go`; Kubernetes
  `pkg/apis/batch/validation/validation.go` and the CronJob controller.
* `awsdocs/amazon-eventbridge-user-guide` `eb-create-rule-schedule.md`.

Version differences found while pinning these profiles: Quartz 2.5.1
skips months where `nW` moves later; Quartz main does not terminate for
`0 15 2 * * ?` in Australia/Lord_Howe after 2012-10-06; cronie 1.7.1
`cronnext` disagrees with its own daemon on `*/n` day fields.
