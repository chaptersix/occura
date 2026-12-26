# Recurrence architecture

Occura evaluates several recurrence languages in one crate. Each format keeps
its own syntax tree, validation, defaults and selection semantics. Formats
share a layer only where the equivalence has been established, by proof or
by an independent model. This page records which layers are shared today
and why.

```
 formats        RRULE (RFC 5545)   cron profiles   Temporal specs   [JSCalendar]  [ISO 8601]
                      │                  │               │
 selection      period grid,       field sets and   field sets, intervals,
                BY rules, COUNT    day rules        bounds and exclusions
                      │                  │               │
                      └──── local civil labels ──────────┘
 calendar       proleptic Gregorian second axis, years 0001–9999
 business       [not yet: adjustments, holiday calendars]
 zone           Zone + Policy → instants   (one implementation)
 series         Series: a plan with overrides
 sets           RDATE/EXDATE in a fragment; RecurrenceSet across formats
 query          next / matches / between / resume under a work budget
```

Bracketed layers are not implemented.

## Formats keep their semantics

An RRULE and a cron expression can select the same labels, but they reach
them differently. An RRULE expands periods from DTSTART, applies BY rules
and BYSETPOS, and counts surviving candidates for COUNT (see [the RRULE
contract](engine.md)). A cron profile
tests every label against independent field sets, combined by a
dialect-specific day rule (see [cron profiles](cron.md)). Neither is
lowered into the other:

* RRULE has state that cron lacks: COUNT depends on the seed and on how
  many earlier candidates survived resolution.
* Cron has selectors that RRULE lacks or expresses differently: Quartz
  `nW` and `LW`, the POSIX disjunction `(month ∧ day) ∨ weekday`, and the
  Vixie and robfig star rules.
* Each source text is kept verbatim (`Schedule::source`, `Cron::source`).
  Its parsed form is private to its format.

A Temporal `ScheduleSpec` is a third format (see
[Temporal schedule specs](temporal.md)). Its calendars are field sets with
the conjunctive day rule and no special day forms, so they use the cron
field search directly: the predicate is the same by definition, and the
[independent model](../design/temporal_reference.rs) checks it. Its
intervals are arithmetic on Unix seconds and bypass the label layer. A
`cron_string` stays text: `Dialect::Temporal` parses it into the same
field sets, and the spec holds it as a member beside the calendars, never
as calendar ranges. An `@every` string becomes an interval and keeps its
text. The spec's own union, bounds and exclusions stay in its plan, since an
exclusion calendar is a predicate and not a list of instants.

## Calendar files

The reader of calendar files (the feature `ical`, [its
profile](icalendar.md)) adds no recurrence language. It turns the octets of a
file into the input of the engine:

```
file      → content lines → components → one row for each object, type and UID
row       → the fragment of the master and the text of each override → Series
VTIMEZONE → observances → onsets → table of offset changes → Zone
```

**Its own.** Unfolding, parameters and nesting, the grouping of components to
rows, the choice of the properties that are read, the limits of a file and the
line of each fault. A fault in one row leaves the others.

**Shared with the engine.** The master becomes the text of a fragment, which
`Schedule::parse` reads and compiles like a caller's. Each override goes to the
`Series` builder as text. RDATE, EXDATE, lengths, RANGE, gaps and overlaps thus
follow [the fragment and override profiles](rfc5545.md), and the queries,
`overlapping` for spans among them, are those of a series. A TZID is resolved
through `Zones`, a name to a `Zone`. In [the host API](host.md#calendars),
`open_calendar` returns the rows of a file as a batch.

**Zones of a file.** A VTIMEZONE is read only in [the two modes that use
definitions](icalendar.md#zones-from-a-vtimezone), and only when a row asks for
its name. Each STANDARD or DAYLIGHT observance gives onsets: the labels of its RRULE,
or its DTSTART if it has none, and its RDATE values, all dated by its
TZOFFSETFROM. The onsets of all observances, sorted, give the offset changes
of an ordinary `Zone`. Its
version is a hash of its offsets. `FileZones` keeps the zones that were built
and can bound the work of building them.

**No rules of its own.** `RRule::parse` reads every rule, and the engine
selects its labels, those of an observance too. A rule in a file means what it
means anywhere else, and there is no second expansion to model or to prove. The
reader uses only the public API of the crate, with one item that the documents
hide: the labels of a rule, without a zone. A [test
target](../design/ical_outside.rs) compiles the reader as another crate to hold
this.

## Shared layers

**Calendar.** Both formats use the civil second axis of `calendar.rs`:
day 0 is Monday 0001-01-01, and dates are proleptic Gregorian. The weekday
of a day is `(day + 1) mod 7` with 0 = Sunday. Cron searches rely on the
400-year cycle of 146,097 days, a multiple of seven, so weekdays and
month lengths repeat. If no label matches within one cycle of the start,
none matches later.

**Zone resolution.** A format produces local civil labels. One
implementation turns a label into instants: `Zone::mapping` classifies it
as unique, gap or overlap, and `Policy::resolve` applies the gap and
overlap policies. Both RRULE plans and cron plans call the same
`relevant_hits`, so a label in a gap or overlap resolves identically in
every format, and an error is raised only when the label's possible
instants meet the queried window. The Lean `Resolution` and `Relevance`
modules prove this layer's properties. They apply to every format through
that single code path. Formats differ only in their default policy:
RRULE and POSIX cron use `PRE_TRANSITION`, Quartz skips gaps and takes the
later instant of an overlap, Kubernetes and Temporal use `LITERAL_CLOCK`,
and Vixie
chooses per label from the job and the size of the change. A caller policy
always replaces the default.

**Query API.** Plans of every format answer the same queries with the same
types: `next` (strict successor), `matches`, `between` and `resume` pages
over half-open UTC windows, `Limits`, `Next` and `Page`. Cron plans alone
also answer [`previous`](cron.md#previous-occurrence), which `Occurrences`
does not require. A work budget
bounds every query, and exceeding it is an error rather than a truncated
answer.

**Series.** A `Series` is one compiled plan of a fragment with overrides, each of
which replaces or removes the instance that its key names, and a range the later
ones too. The overrides are resolved once, in the zone and policy of the plan, and
kept sorted by key and by start. A query searches the plan as before, leaves out the instances that have an
override and merges the overrides in reach. With ranges it searches the plan once for the
instances under each, in the window moved back by the shift. [The
contract](engine.md#a-series-and-its-overrides) has the bounds.

**Sets.** Within a fragment, RFC 5545 unions RDATE and subtracts EXDATE by
instant. `RecurrenceSet` applies the same rule across formats. Its members
are any compiled plans that implement `Occurrences`, each already resolved
in its own zone and policy. The set owns them. Combining instants rather than labels is what
makes this sound: two members may use different zones or policies, and
only their UTC instants are comparable. The successor of a set is the
least included instant above the cursor that no exclusion matches. The set
charges one unit per member query. For a flat set, a budget of w allows up to w
member queries and at most w(w−1)/2 units inside members. The members that are
asked in one step are charged together and then
[have the same budget](engine.md#the-budget-of-a-step), so that neither the answer nor
the fault depends on [the order of the
members](engine.md#when-a-member-of-a-set-fails). The bound holds, since n members with
w − n units each have no more than members with w − 1, w − 2 and so on. Nested sets
apply the same rule at each level. The [two promises about
work](engine.md#what-work-promises) thus hold for each member query, while the
total for a set can exceed w. Bounded queries ask each member for its first instant
in the remaining half-open window, including during exclusion retries.
Use `resume` with the original window and the cursor from `Page::more`. A set
has no `first_page` or `next_page`; those belong to `Plan`.

```rust
use occura::recurrence::cron::{Cron, Dialect};
use occura::recurrence::{Instant, Next, Occurrences, RecurrenceSet, Schedule};

let days = Schedule::parse("DTSTART:20250101T090000Z\nRRULE:FREQ=DAILY")?;
let firsts = Cron::parse(Dialect::Kubernetes, "0 9 1 * *")?;
let set = RecurrenceSet::new()
    .include(days.compile()?)
    .exclude(firsts.compile()?);
let start: Instant = "20250101T000000Z".parse()?;
assert_eq!(set.next(start, 1_000)?, Next::At("20250102T090000Z".parse()?));
# Ok::<(), occura::recurrence::Error>(())
```

**Host API.** Bindings to other languages go through one crate outside the
engine, which selects the format by name and reports flat status codes. See
[the host API](host.md). It changes no semantics: a format's parser, default
policy and errors are those described above.

No crate keeps an index of next times. [Keeping a stored index](stored-index.md)
says how a host can.

## Not yet shared

* **Business adjustments.** Holiday calendars and business-day shifts would
  sit between selection and zone resolution, acting on labels. No format
  uses them yet.
* **JSCalendar and ISO 8601 repeating intervals.** These would add formats
  above the shared label layer. A JSCalendar `RecurrenceRule` is close to
  RRULE, but it must not reuse the RRULE grid until its differences,
  including `skip`, `firstDayOfWeek` and its rscale handling, are modelled.
* **Selection primitives.** RRULE's period grid and cron's field search
  both enumerate labels, but no common primitive has been proved
  equivalent to both, so they stay separate.

## Adding a format

Follow [the format playbook](formats.md). Two rules come from this page.
Lower a format to local labels and reuse zone resolution, the query API
and `Occurrences`. Share any other layer only after establishing the
equivalence, by proof or by an independent model.
