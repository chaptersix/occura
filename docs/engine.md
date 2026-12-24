# Recurrence preview contract

The development API is under `occura::recurrence`. It uses Rust's alloc
library and no host clock. The optional IANA adapter is the only part that
needs third-party runtime dependencies. No remote service is involved.

## Supported input

Accept a recurrence fragment of at most 65,536 UTF-8 bytes. CRLF and LF
lines are accepted, including a final line without a terminator. Unfold
CRLF or LF followed by a space or tab, and skip blank lines. This is a
[strict fragment](rfc5545.md#what-does-the-fragment-parser-accept), not an
iCalendar reader. Save the exact fragment with
`Schedule::source`. Syntax is validated using typed rule parts, then lowered
to an immutable selector. A bare `RRule::parse` accepts the value without
the property name. Bind it to a UTC start with `Schedule::from_rule`.

* Refusals are `Error::Invalid` or `Error::Unsupported` with a `Reason` to
  match on. The displayed text can change. An unknown property name is
  Unsupported, whatever its value.
* Empty input denotes the empty set. Otherwise require exactly one DTSTART,
  at most one RRULE and any number of RDATE and EXDATE lists. A standalone
  DTSTART is a single occurrence. All dates share a time basis.
* Use Gregorian whole seconds, years 0001–9999. UTC uses YYYYMMDDTHHMMSSZ.
  Named local times use `DTSTART;TZID=Area/Location:YYYYMMDDTHHMMSS`.
  The TZID can be quoted. The quotes are not part of the name.
  Instant conversion uses Unix seconds without leap seconds.
  After lexical recognition, second 60 yields Unsupported even if another
  field is out of range. Other out-of-range fields yield Invalid.
* All seven frequencies, INTERVAL, COUNT or inclusive UNTIL, WKST and the
  nine BY selectors are supported within the [documented subset](conformance.md).
  COUNT and UNTIL are mutually exclusive. A DTSTART that is not
  an instance of the rule returns `Error::Unsynchronized`.
  Default to Monday week start. Skip invalid Gregorian dates.
  Only representable dates participate in BYSETPOS, including partial
  weeks at years 0001 and 9999. Apply DTSTART and UNTIL after positioning.
* Floating DATE-TIME uses YYYYMMDDTHHMMSS. DATE uses an explicit VALUE=DATE
  parameter and YYYYMMDD. Inspect Schedule::basis before compiling.
  For DATE, validate clock selectors and ignore them, including BYSECOND=60.
  A bare rule or timed schedule still rejects second 60 as unsupported.
  Pass a projection zone to compile_in for either form. DATE projects to
  local midnight. Missing or repeated projections use the chosen policy.
  Floating and DATE bounds are compared locally before resolving instants.
  A TZID must match the supplied zone exactly.

## Reading, building and comparing

`RRule`, `Schedule` and `Cron` report their validated parts, so an editor
does not have to parse the text again. `Schedule::start`, `additions` and
`exceptions` return civil readings, to be read as `Schedule::basis` says.

`RRule::builder` and `Schedule::builder` write their parts as text and parse
it. A builder therefore accepts what the parser accepts and returns the
parser's errors. Two limits are its own: an empty list omits the part, and a
TZID that holds a double quote or a line feed is refused with
`Reason::Tzid`. The `source` of a built value is the written text.

`Eq` and `Hash` cover the validated parts and not the source text:

* Order, case, repeated list values, signs, folding and written defaults
  such as `INTERVAL=1` or `WKST=MO` do not matter. RDATE and EXDATE values
  compare as sets.
* Equality is not equality of occurrences. An EXDATE that excludes nothing,
  or a BY part that DTSTART already implies, makes a value unequal.
* A rule of a DATE schedule compares without the clock parts that DATE
  ignores. Binding a clone of it to a date-time start restores them from its
  source text, so two equal rules can then differ.

A `Cursor` is still bound to the source text. Equal schedules written
differently do not share cursors.

## Zone snapshots and stored results

Results are a function of the fragment, the zone snapshot and the policy.
A `Page` and its `more` instant carry no snapshot identity, and resume does
not check it.
Under a different snapshot the same local label can resolve to another
instant, and a COUNT rule can yield a different set. Callers who persist
cursors or occurrences must store the zone version beside them and
recompute when it changes. `Plan::snapshot` returns that version, or None
for a plan without a zone. The `Cursor` from `first_page` and `next_page`
does carry its binding: hashes of the schedule source and of the zone name
and version, the policy and the window. `next_page` returns
`Error::Invalid` with a reason for the first part that differs. It cannot
see different transitions behind the same name and version, and it detects
mistakes, not tampering. Save it as text with `to_string` and `parse`.
[The type](../src/recurrence/cursor.rs) documents the versioned format.
Stored occurrences still need the zone version beside them. To use data
newer than the bundled release, build a zone with `Zone::new`.

## Resolution and sets

Use `compile()` for UTC. For local times supply `compile_in(zone, policy)`.
A Zone owns a sorted table of UTC transitions, a name, a version and
an initial offset. The caller guarantees full coverage. Require offsets
strictly within ±24 hours, no more than 65,536 transitions and at least
48 hours between changes for this table adapter.

With feature `iana`, load `IanaZone::load("America/New_York")` and pass
`zone.as_zone()`. This adapter uses Jiff to read bundled jiff-tzdb 1.0.0
(IANA 2026f). The exact name must match the fragment. It never reads
system zone files. It covers years 0001–9999, like caller tables, although
Jiff timestamps end earlier. It
[corrects Jiff](verification.md#zone-provider-contract) where the last listed
transition of a zone meets its rule for later years.

A compiled plan owns its schedule and zone, so it can be returned from a
function, cached, moved to another thread or held behind a handle. Plans are
Send and Sync. The crate does no reference counting of its own: wrap a plan
in Arc, or whatever the target offers, to share it. Compilation copies the
schedule and takes the zone. Clone a zone to compile several plans with it.
That copies the whole table of a `Zone::new` zone, 16 bytes per transition,
into each plan. Zones from `as_zone()` share the loaded data and clone
without allocating.

PRE_TRANSITION follows the pre-transition offset. LITERAL_CLOCK skips
missing times and emits both branches of overlaps. A custom Policy controls
gap and overlap independently. Transition snaps to the first instant
after a gap. Shifts use the actual offset change. Each nominal candidate
surviving resolution consumes one count, including when it produces two
instants. A skipped time consumes zero. Count in nominal order before query
filtering, even when a shift maps a later candidate to an earlier instant.
Apply inclusive UTC UNTIL to each branch. For floating and DATE bounds,
compare the local label to UNTIL before projection. Both images of a
repeated label at that civil bound remain eligible under LITERAL_CLOCK.
UNTIL limits the RRULE only. Resolve explicit dates once, union
inclusions and subtract exclusions by instant.
Thus a repeated EXDATE in both mode removes both instants. COUNT is never
refilled by exclusions. Deduplicate collisions and emit in UTC order.
`RecurrenceSet` applies the same instant rule across RRULE, cron and Temporal plans;
see [the architecture](architecture.md).

### Sub-daily rules in elapsed time

`Policy::sub_daily` selects how SECONDLY, MINUTELY and HOURLY rules step in
a zone. `SubDaily::LocalLabels` is the behaviour above and the default of
every named policy and profile. Select `SubDaily::Elapsed` with
`policy.elapsed()` or `Context::with_sub_daily`.

In elapsed mode the candidates are the instants DTSTART + k × INTERVAL in
real time, from the instant that DTSTART resolves to.

* BY parts filter the local reading at each candidate. In a fold BYHOUR=1
  selects both hours. A DTSTART in a gap is tested at its resolved reading,
  so it can be left out of its own rule.
* A BY part finer than FREQ expands a period of labels, which a change can
  cut or repeat. HOURLY with BYMINUTE or BYSECOND and MINUTELY with BYSECOND
  are Unsupported with `Reason::ElapsedSelector`. Use a faster FREQ, such as
  MINUTELY;INTERVAL=30 for BYMINUTE=0,30.
* Without finer parts each step has one candidate. BYSETPOS must select it
  for DTSTART to be valid, so it has no further effect.
* COUNT counts selected instants before exclusions. UNTIL is inclusive by
  instant. A floating UNTIL resolves with the policy.
* DTSTART and a floating UNTIL must each resolve to exactly one instant.
  Otherwise compilation returns `Reason::ElapsedInstant`. LITERAL_CLOCK
  thus refuses a DTSTART in a gap or fold. An error policy returns its own
  error. An UNTIL before the DTSTART instant is Invalid.
* A filtered rule returns OutOfRange when it inspects a candidate whose
  local reading is outside years 1 through 9999.

RDATE, EXDATE, DAILY through YEARLY rules, UTC plans, previews and cron
plans ignore the field.

LITERAL_CLOCK with local labels also returns every instant of an hourly or
half-hourly rule across a one-hour change. There a repeated label spends one
COUNT and yields two instants: HOURLY;COUNT=5 from 23:00 on 2 November 2024
in New York returns six. Longer steps are not evenly spaced across a change.

Each step tested costs one work unit. A rule without BY parts starts at the
query by arithmetic, with or without COUNT. A filtered rule without COUNT
starts at the query and pays for the steps it rejects. With COUNT it is counted from DTSTART. The shortcuts for local
labels described below are not used.

### Preview a local time

Use `LocalDateTime::new(year, month, day, hour, minute, second)` for
a civil reading and `Instant::utc` for known UTC fields. Both validate
Gregorian dates and whole seconds. Call `zone.preview(local)` once to
inspect the requested label and its classification. A gap or
overlap includes the UTC transition and offsets in seconds east of UTC.
Try different policies on the same preview with `preview.resolve(policy)`.

A resolution is skipped, one projected reading or two in instant order.
Each reading carries the UTC instant, actual local date and clock, and
offset. Rejection returns MissingTime or RepeatedTime. A valid civil
reading may map beyond the representable years. Resolution returns
OutOfRange if either the instant or projected local time is outside them.
Preview applies no recurrence filters or exclusions. A schedule query
determines which resolved instants actually appear.

## Costs and outcomes

Queries operate on the finite instant domain above. Exhausted means no later
representable occurrence in this domain. KnownEmpty is returned when a
plan without an RRULE has no remaining explicit dates. A matching rule
whose entire output was excluded can instead yield Exhausted. Invalid
dates, unsupported features, missing zones, arithmetic range and work limits
are distinct error paths.

* next is strict. matches tests exact membership. between uses [start,end).
  Use resume with the same window and Page.more. The cursor is exclusive.
  Pages hold at most 65,536 results and require a positive cap. A one-item
  lookahead distinguishes more results from an exactly full final page.
* `work` is an upper bound, with [two promises](#what-work-promises).
  Insufficient work returns BudgetExceeded without a partial answer.
  Compile cost is bounded separately by input limits.
* `Page.more` is an instant and holds no COUNT, so each resume of a counted
  rule counts from DTSTART again. If the engine cannot skip the prefix by
  arithmetic, reading such a series in pages costs roughly pages × prefix in
  work units, and the budget must cover the history before the last page.
  Prefer large pages for these rules, or use a cursor as below.
* `first_page` and `next_page` avoid that cost. Their `Cursor` also holds a
  restart: a period index and the COUNT used before that period. The next
  page is searched from there, so each page costs about the periods it spans.
  The restart is the last period that no
  earlier label can outrun: a period with local start S is safe for a last
  item L if S is at most L + 1 + the least zone offset. Labels from S on are
  resolved again and filtered by L. An IANA zone uses an offset bound of one
  day, so it repeats about one day, and at most 90 minutes more when periods
  are shorter than that.
  The cursor holds no rank of the last item, because a later label can have
  an earlier instant and labels can merge, split or vanish at a DST change.
  Uncounted rules, schedules without a rule, ranked UTC rules and
  elapsed-time rules have no restart and are searched as with resume. A
  filtered elapsed-time rule with COUNT is therefore still counted from
  DTSTART for every page, even with a cursor. Cron plans and `RecurrenceSet`
  have only the instant form.
* Uncounted rules seek to the window using conservative offset bounds.
  For an IANA zone these are a day on either side. A sub-daily rule in local
  labels uses the offsets in force around the start of the window instead,
  for its seek and for its end, unless the zone changes twice within about a
  week there. The [conditions](verification.md#offsets-near-a-window) hold for
  counted rules too, where they can skip a prefix. A cursor of such a rule
  still names a restart by the day on either side, but the next page does not
  search the periods from there to its own start.
  Unfiltered fixed-step UTC rules through weekly compute rank directly.
  Counted daily rules filtered only by weekday skip complete cycles.
  Counted rules whose later periods all hold the same number of
  candidates skip the periods that end before the window. This covers
  plain grids, WEEKLY with BYDAY, DAILY with clock selectors, MONTHLY
  on a day through 28 or on ordinal weekdays through the fourth, and
  YEARLY away from February 29. Both skips serve next, matches, between
  and resume with explicit dates. In a zone they need an IANA snapshot
  and PRE_TRANSITION. For next, plain IANA grids with strides up to a
  day can also skip stable windows.
  A skipped prefix is not searched and costs no work. Which rules have a
  shortcut can change in any version.
  Other counted cases can scan from the seed under budget. Monthly, yearly and
  multi-weekday periods inspect up to 366 dates. BYSETPOS selects by rank
  without materializing the full date and clock product. Sparse schedules
  can exhaust the budget. Plans hold no mutable progress between calls.
* Error policies can fail compilation on explicit dates or the seed. During
  evaluation, speculative candidates wholly beyond the requested window or
  current result cutoff cannot raise a DST error. Counted rules may need to
  resolve earlier candidates to establish rank.

### What work promises

A query on a plan keeps two promises.

1. It never does more than `work` units of physical effort.
2. An outcome other than BudgetExceeded under one budget is the outcome under
   every larger one.

One unit is one of these steps:

* read one explicit date from the compiled set,
* evaluate one period of the rule and resolve the first label in it,
* resolve one further label in that period,
* test one step of a rule in elapsed time.

Evaluating a period covers its BY parts on at most 366 dates. Resolving a
label covers its lookup in the zone. A period that turns out to be empty still
costs its unit, as does one that is evaluated only to learn how many labels it
holds. Choosing where to start by arithmetic, looking at the next start or
label to see that the search is over, and validating the arguments are not
units. Their cost does not grow with the distance of the window. The arithmetic
takes a bounded number of operations per call or per unit. A page with a cursor
also hashes the schedule source and the zone name and version on every call.
The source is at most 65,536 bytes, but a zone built with `Zone::new` can have a
name and version of any length. A unit is a step, not a duration.

Nothing else is promised. Two rules with the same occurrences can cost
different amounts, and the least budget that suffices can change in any
version. Choose a budget for the effort a call may take, not from the least
value that worked. An instant that a UTC query returns has cost at least one
unit, so a page of n instants needs a budget of at least n.

Cron plans keep the second promise and define [their own unit](cron.md). A
`RecurrenceSet` and a Temporal plan keep the second promise. Their unit is one
member query, and each member query has the remaining budget for itself, so the
first promise holds for each member query and not for their sum. See
[the bound](architecture.md) for the total.

### When a DST error affects a query

For a generated gap or overlap the preview tests the closed span of the
two UTC projections against the interval still needed by the query. This
is conservative. For example, when a repeated local time maps to 01:45
and 02:15 UTC, an uncounted rule with the overlap error policy can return
RepeatedTime for a matches query at 02:00. The both policy returns false
there if no other candidate matches. Counted rules can also report errors
before the lower bound when computing consumed occurrences.

A page needs one more distinct hit than it returns to determine Page.more.
If a DST error affects that lookahead, the page fails even when next can
already return the first hit. Once the lookahead is known, a candidate whose
earliest projection is at or beyond that cutoff cannot change the page.

### Civil range errors at a transition

After testing relevance, the engine checks every instant selected by the
policy against years 1 through 9999, before filtering by query bounds.
For example, suppose a repeated time maps to 23:15 UTC on December 31,
9999 and 00:15 UTC the following day. A query for the earlier instant
returns OutOfRange under Both. Earlier selects only the representable
instant and can succeed. If the requested interval ends at or before
23:15, the whole pair is hidden and cannot cause a range error. Visiting
the period still costs work. If that work is unavailable, BudgetExceeded
takes precedence. Explicit dates and DTSTART are resolved at compilation
without a query cutoff.

## Authoring and querying in Rust

Use `Schedule::from_rule` with an `Instant::utc` anchor or
`Schedule::from_local` with a `LocalDateTime`, unquoted zone ID and
validated RRULE. For UTC, call methods directly on the schedule. For
local inputs, use `Context::new(zone, Profile::Rfc5545V1)` or
`Profile::LiteralClockV1` and optionally chain `with_gap` and
`with_overlap`, or `with_sub_daily` for elapsed time. These names version
the resolution defaults only.
The context exposes the zone snapshot, base profile, explicit overrides
and effective policy. Keep those choices alongside the source. A custom
override can depart from RFC behavior. Displaying a result in another
zone leaves the scheduling zone unchanged.

One-shot calls compile first, which copies the schedule and zone. For repeated calls reuse `schedule.compile()`
or `context.compile(&schedule)`. The methods `next_after`,
`next_at_or_after`, `contains` and `window` use 100,000 work units and
a page size of 100. The compiled plan's corresponding `_with` methods
accept an explicit work budget or page limits. Resume a window with
`resume_window`, the unchanged range, the returned cursor and limits.
Defaults may return BudgetExceeded, including for dense zoned rules.

### Fractional boundaries

Use `QueryTime::from_unix(seconds, nanos)` with signed floor seconds and
0 through 999,999,999 nanoseconds. The optional `std` feature accepts
SystemTime directly. Conversion to Instant requires a whole second.
Conversion to SystemTime checks platform range and precision by round trip.
No operation reads the host clock.

For whole-second occurrence k and precise boundary t, strict next requires
k ≥ floor(t) + 1 and inclusive next requires k ≥ ceil(t). Apply ceil to
both ends of a half-open range after checking original order. This also
works before 1970. A fractional point cannot match, so contains returns
false without visiting candidates. An end within the final second can
include that second without constructing an out-of-domain Instant.

### Comparing updates

Call `context.compare_zone(&schedule, replacement, window, limits)`
with a second immutable snapshot bearing the same name. The caller
provides the replacement data. The bundled IANA feature contains one
release. Each snapshot is compiled independently with identical policy
and evaluated with the full supplied limits. A second page on either side
returns InputLimit. Budget and resolution errors propagate. Otherwise the
result contains sorted set differences by UTC instant, after exclusions.
The comparison takes linear merge time and space in the page lengths.
An existing plan keeps its original snapshot.
