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
  at most one RRULE, at most one of
  [DTEND and DURATION](rfc5545.md#reading-dtend-and-duration), and any number
  of RDATE and EXDATE lists. A standalone DTSTART is a single occurrence. All
  dates share a time basis, except that
  [RDATE and EXDATE can be in UTC](rfc5545.md#utc-values-on-a-zoned-start) when
  DTSTART has a TZID. An RDATE can hold
  [periods](rfc5545.md#rdate-with-periods), which add starts with a length of
  their own.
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
`exceptions` return civil readings, to be read as `Schedule::basis` says. Three
other accessors return the values that need more than a reading:
`utc_additions` and `utc_exceptions` the instants of values in UTC beside a start
with a TZID, and `periods` each period with its end. Every RDATE value is in
exactly one of `additions`, `utc_additions` and `periods`. `ScheduleBuilder` has
no method for these forms. Write them as text.

`RRule::builder` and `Schedule::builder` write their parts as text and parse
it. A builder therefore accepts what the parser accepts and returns the
parser's errors. Two limits are its own: an empty list omits the part, and a
TZID that holds a double quote or a line feed is refused with
`Reason::Tzid`. The `source` of a built value is the written text.

`Eq` and `Hash` cover the validated parts and not the source text. Equal means
written with the same parts, not selecting the same occurrences. Use it to see
whether a value changed. Do not use it to find values that behave alike: with a
DTSTART on a Monday, `FREQ=WEEKLY` and `FREQ=WEEKLY;BYDAY=MO` select the same
instants and are unequal. A test that compares occurrences over one window says
nothing about the instants outside it.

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
Stored occurrences still need the zone version beside them.

`Plan::zone_versions` and `Series::zone_versions` return the name and version of
every zone that the plan or series used, in the order of the names, each once.
`snapshot` names only the zone of DTSTART or of the series. The starts and ends of
overrides also depend on the zones given with `with_zone`, and the ends of a plan
on the zone of its DTEND, so a stored page or cursor of `overlapping` depends on
that too. Store every pair, and recompute when one changes. A zone of `with_zone`
that no override names is not among them.

To use data newer than the bundled release, build a zone with `Zone::new`.

## Resolution and sets

Use `compile()` for UTC. For local times supply `compile_in(zone, policy)`.
If [the DTEND has another zone](rfc5545.md#an-end-in-another-zone), which
`Schedule::end_zone` names, supply both to `compile_zones(&zones, policy)`.
A Zone owns a sorted table of UTC transitions, a name, a version and
an initial offset. The caller guarantees full coverage. Require offsets
strictly within ±24 hours, no more than 65,536 transitions and at least
48 hours between changes for this table adapter.

With feature `iana`, load `IanaZone::load("America/New_York")` and pass
`zone.as_zone()`. This adapter uses Jiff to read the zone data bundled in
jiff-tzdb. The requirement is `1.0.0` and not exact, so Cargo may resolve a
later 1.x release with other data. This repository locks and tests 1.0.0
(IANA 2026f), and `version()` of a zone reports the release in use. The
exact name must match the fragment. It never reads system zone files. It covers years 0001–9999, like caller tables, although
Jiff timestamps end earlier. It
[corrects Jiff](verification.md#zone-provider-contract) where the last listed
transition of a zone meets its rule for later years.

A compiled plan owns its schedule and zone, so it can be returned from a
function, cached, moved to another thread or held behind a handle. Plans are
Send and Sync. Wrap a plan in Arc to share it, also between recurrence sets.
Compilation copies the schedule and takes the zone. Clone a zone to compile
several plans with it. The clones share the loaded data or the table of
`Zone::new` and do not allocate. A target without atomic pointers, such as
thumbv6m, has no Arc. There each clone of a `Zone::new` zone copies the table,
16 bytes per transition.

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
UNTIL limits the RRULE only. One before DTSTART leaves the rule without an
occurrence, DTSTART included. Resolve explicit dates once, union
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
  error. An UNTIL before the DTSTART instant leaves the rule without
  occurrences, as it does for every rule.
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
representable occurrence in this domain. From
[`CronPlan::previous`](cron.md#previous-occurrence) it means no earlier one.
KnownEmpty is returned, for every
cursor, when a plan without an RRULE holds no dates at all: none were given,
or each one was excluded or skipped in a gap by the policy. If any date is
left, the answer after the last one is Exhausted. A plan with an RRULE never
yields KnownEmpty, even if its entire output was excluded. Invalid dates,
unsupported features, missing zones, arithmetic range and work limits are
distinct error paths.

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
  for its seek and for its end. It still uses the day on either side in three
  cases: the zone changes twice within about a week there, the window starts in
  the first four or the last five days of the supported range, or, for the end
  alone, the cutoff is more than two days after the start of the window. The
  [conditions](verification.md#offsets-near-a-window) hold for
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
* test one step of a rule in elapsed time,
* compute the end of an occurrence.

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
member query. In a set each member query has [the budget of its
step](#the-budget-of-a-step) for itself, and [a Temporal plan](temporal.md#queries-and-work)
divides its budget in its own way. So the first promise holds for each member query
and not for their sum. See [the bound](architecture.md) for the total.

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
earliest projection is at or beyond that cutoff cannot change the page. For
`matches` at t on a plan the cutoff is t if t is a start of that plan: a rejected
label whose first projection is t does not fail it. A
rejected label whose first projection is before the cutoff and whose last projection
is at or after the lower bound still fails the query. That holds for a search that
is not empty: a query from a lower bound at or after the end of its window searches nothing and fails on
nothing. A set asks each member again from the instant after each start it finds,
with the cutoff of that member query, so a set fails only where one of those member
queries fails. A counted rule fails every
query whose cutoff is after the first projection of a rejected label that its count
reaches.

Which of these member queries a set makes, and what it does with one that fails, is
[below](#when-a-member-of-a-set-fails).

### When a member of a set fails

No query on a `RecurrenceSet` depends on the order in which its members were added:
not its answer, not its fault, and not the budget it needs. A query is a sequence of
steps. One step asks several members the same question.

* A **search** asks every included member for its first start from some instant on,
  before the end of the window if there is one. The least of these starts is the
  next start of the set.
* A **test** asks every included member, or every excluded member, for `matches` at
  one instant.

These rules hold for each step:

1. **Among included members an error wins.** If an included member fails, the set
   fails, even if another included member has a start there.
2. **Among excluded members an answer wins.** If an excluded member has the start,
   the start is excluded, even if another excluded member fails there. If none has it
   and one fails, the set fails.
3. **A member that fails has given no answer.** A member that fails at t does not
   count as having a start at t, even if one of its labels resolves to t. This follows
   from the first two rules: an included one fails the set in any case, and an
   excluded one can be outvoted only by the answer of another.
4. **The fault has a fixed order.** If several members fail in one step, the fault
   reported is the first of `BudgetExceeded`, `MissingTime`, `RepeatedTime`,
   `OutOfRange`. Any other fault comes after these, by
   [its status code](host.md#status-codes), and two with one status by
   [the reason code](host.md#reason-codes). A reason without a code
   follows every coded one, in the order in which
   [`Reason`](../src/recurrence/reason.rs) declares them. The instants of the faults do not matter.
5. **The earliest failing step gives the fault.** The query ends there, whatever a
   later step would report.

`BudgetExceeded` has to be first. Otherwise a larger budget could replace one fault by
another, against [the second promise](#what-work-promises). The rest of the order is
a Choice, and `MissingTime` before `RepeatedTime` is an arbitrary one. A built-in
member returns one other fault from a query, `Unsupported` from a
[Vixie plan](cron.md#dialectvixie) at a change of three hours backward. A type
of the caller that implements `Occurrences` can return any error, which is ranked by
its value like that of any member. It must give the same answer whenever it is asked
the same question, and it must keep [the second promise](#what-work-promises): an
outcome other than `BudgetExceeded` under one budget is its outcome under every larger
one. Otherwise the set cannot keep these rules.

| Query on a set | Steps |
|---|---|
| `matches` at t | A test of the included members at t. If none of them has a start at t the answer is false, and no excluded member is asked. Otherwise a test of the excluded members at t |
| `next` after t | A search from the instant after t, then a test of the excluded members at the start it finds. If that start is excluded, both again from the instant after it |
| `between`, `resume` | The same from the start of the window, or from the instant after the cursor, up to the end of the window. Each start that is found is tested, the lookahead too. The query ends at the lookahead, or when a search finds nothing |
| `overlapping`, `resume_overlapping` | The same, with [the bounds of each member](#search-and-work). An item has the latest end of the included members that have its start. If that end cannot be reported, the page fails with `OutOfRange` after the test of its start and before the next search |

A set has no `previous`, `first_page`, `next_page` or `end_of`. The end of one
occurrence would follow the rules for `matches`, [as for a plan](#result). Arguments
are checked before the first step.

Every search asks each included member, also one whose last answer was not used yet.
An evaluator that keeps such an answer must report what it would have reported by
asking again. A search that would begin at the end of the window asks nobody and
fails on nothing. So a rejected label whose first projection is a start of the same
member fails a set only if the set searches on after that start.

**A set in a set** is one member. It follows these rules for its own members and
reports one fault, which the outer set ranks. To exclude a set is therefore not the same
as to exclude its members: where one of two members fails and the other has the
start, the set that includes both fails.

If the end of an occurrence cannot be reported, a set that is a member still finds its
start. Only the set that reports the item fails with `OutOfRange`. So the outer set can
exclude the start or have it as its lookahead, and does not fail for that end.

**A series** is one member too. [Its own rules](#errors-on-a-series) say when it
fails, and rule 3 holds for the items of its overrides as well. Where they leave open
which of several faults it reports, that is the same in every order of the members of
the set.

**A Temporal plan** combines members of its own. The first two rules hold
[for them too](temporal.md#queries-and-work), and their order does not matter either.

#### The budget of a step

A step that asks n members is charged n units before the first of them is asked. If
fewer are left, it fails with `BudgetExceeded`. Each of the n members then has all that
is left after the charge, whatever the others spend. The charge is the same if an
excluded member settles the step before the others are asked. (Choice) With 10 units, a
test of two included members gives each of them 8. The alternative is a charge for each
member just before it is asked, where the first would have 9 and the order would decide.

What is promised about [the work of a set](#what-work-promises) stays: a unit is one
member query, an outcome other than `BudgetExceeded` holds for every larger budget, and
the members of a flat set spend [at most w(w−1)/2 units](architecture.md#shared-layers)
for a budget of w. The members of a step that starts with w units use at most n(w − n).
One charge after the other allows (w − 1) + (w − 2) + … + (w − n), which is n(n − 1)/2
more.

A step with one member is charged the same either way, so these examples do not change:

* The [set of the architecture](architecture.md#shared-layers), daily at 09:00 without the
  first of the month, with a budget of 1,000. `next` finds January 1, tests it, finds
  January 2 and tests that. Each step has one member. They have 999, 998, 997 and 996
  units, and the query charges 4.
* A set of one rule with an occurrence every second, and a page of five items. Five
  searches find the items and the sixth the lookahead. The sixth member has w − 6 units
  and needs one for its instant, so w is at least 7.

Where a step of a flat set has several members, the least budget that suffices can be
higher than with one charge after the other: by at most n − 1 for a step of n that asked
them all, and by the members that were not asked where the step stopped early.

#### Examples of a failing member

In New York with the gap policy Error, G is daily at 02:30 from March 8, 2024. The
label of March 10 is missing and projects to 06:30Z and 07:30Z, so G fails at 07:00Z.
S has the one start March 10 07:00Z. The window is March 10 from 00:00Z to 08:00Z.

| Set | `matches` 07:00Z | `between` |
|---|---|---|
| G and S included | `MissingTime` | `MissingTime` |
| S included, G excluded | `MissingTime` | `MissingTime` |
| S included, G and S excluded | false | Nothing |
| G and S included, S excluded | `MissingTime` | `MissingTime` |
| S included, the set of G and S excluded | `MissingTime` | `MissingTime` |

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

## Occurrences that overlap a window

`overlapping` gives a page of the occurrences that overlap a window, and
`resume_overlapping` the page after it. `Plan`, `CronPlan`, `SpecPlan`,
`RecurrenceSet` and `Series` have both. They return [`Spans`](../src/recurrence/spans.rs), and
`Page` below stands for it. `end_of` gives the end of one occurrence from its
start, and all other queries are about starts. A member of a set that does not
override `Occurrences::spans` has only occurrences of length zero.
[The tests](../tests/spans.rs) hold every example below. Lengths and ends are
defined in [Event ends and durations](rfc5545.md#event-ends-and-durations). This
section was the profile for
[issue 55](https://github.com/chaptersix/occura/issues/55). [The queries on a
series](#a-series-and-its-overrides) have a section of their own.

### Meaning

For an occurrence with start s and end e ≥ s, and a window from a up to but not
including b with a < b, the occurrence intersects the window when

    s < b  and  (e > a  or  s ≥ a)

The answer is thus every start in the window, whatever its length, plus every
occurrence that is in progress at a. RFC 5545 defines no such query. For a
positive length this is the usual test of two half-open intervals. A zero-length
occurrence intersects a window that contains its start. That agrees with
`between`, and with the CalDAV test for events without an end
([RFC 4791 §9.9](https://www.rfc-editor.org/rfc/rfc4791#section-9.9)):
"(start <= DTSTART AND end > DTSTART)". The alternative is that nothing of zero
length intersects anything, which would lose every plan that has no length.

An empty window, a = b, intersects nothing. Ask about a whole second t with the
window from t to t + 1 second. As in `between`, a whole-second
bound is a supported instant, so a window contains the last supported second only
when its end is a fractional time inside that second.

A fractional bound is not rounded the way `between` rounds it. The test for whole
seconds s and e is s < ceil(b) and (e > floor(a) or s ≥ ceil(a)), after
checking a < b on the original values. An occurrence that ends at 10:00:00 is in
progress at 09:59:59.5.

### Result

A page holds items of key, start and end in ascending order of (start, key). For a
plan and a `RecurrenceSet` the key equals the start, so there is at most one item
for each start. [A series](#a-series-and-its-overrides) can have several. Ends can
be out of order. `Limits` has its present meaning and
bounds: 1 through 65,536 items. A window with a > b or a page of zero items is
`Invalid(Reason::RangeOrPageSize)`, and more items than the bound is
`InputLimit`. As today, the cursor is checked first, then the window and a page of
zero, then the item bound. An empty window then returns an empty page and costs
nothing.

`Page.more` is the pair (start, key) of the last item when a further item intersects
the window. To resume, give the same window and that pair. The next page
continues strictly after it, so pages joined together equal one larger page,
even when many occurrences are in progress at a and their starts lie before the
window. A cursor whose start is at or after b is `Invalid(Reason::Cursor)`. So is one
whose two values differ, when the query is on a plan or a set. An earlier start is
accepted, also before a. That differs from `resume`, which refuses a cursor before
the window: here an item can start there.

An item whose end is outside the supported years fails the page with
`OutOfRange`. The lookahead that sets `Page.more` needs no reportable end and
does not fail for that reason. Step 2 [below](#search-and-work) ends at the first
item, the lookahead excepted, whose end is outside the supported years. The page
fails with the DST error if the rule below gives one before that
start, and with `OutOfRange` otherwise. If a query on a plan meets
several rejected labels, the one with the earliest first projection is reported. So
the first fault in the search is the same for every page of a plan that reaches it.
For a set [the earliest failing step and the kind of the
fault](#when-a-member-of-a-set-fails) decide between its members.

A second, smaller query gives the end of one occurrence from its start. An
instant that is not a start has no end. Under an error policy it fails exactly
when `matches` at that instant fails.

### Search and work

Let N = 86,400 d + t be the length of a plan. A plan with periods has several, and
its lower bound is [the least that they give](rfc5545.md#periods-in-an-overlap-query).
An occurrence in progress at a
starts at a − N − V + 1 or later. V is 0 when d = 0 or the plan is in UTC.
Otherwise it is the largest minus the smallest UTC offset that the zone snapshot
has at any supported instant. For New York that is one hour. It is always below
48 hours, because offsets are strictly within ±24 hours. The lower bound is

    min(ceil(a), floor(a) − N − V + 1)

which includes a itself for zero-length plans. The search is

1. seek to the first start at or after max(lower bound, cursor + 1 second),
2. for each start before b, compute the end and test it,
3. stop after one item more than the page holds, or at b.

The lower bound is clamped to the first supported second. Testing each end is
necessary, since ends can be out of order. A binary search over ends would be
wrong.

The [two promises](#what-work-promises) hold for a plan. Starts cost what they
cost in a query for starts over the same instants, and each end computed costs
one more unit. An end takes a fixed number of zone lookups and arithmetic. The
seek is by the same means as today and is not proportional to N, except where a
rule can only be counted from DTSTART.

A call that returns n items therefore costs at most what a query for starts, from
where step 1 begins, costs to reach its (n + 1 + r)th start or b, plus n + 1 + r.
Here r is the number of starts tested and rejected. All of them lie within 2V of
the lower bound, so r does not grow with the length, and r = 0 when V = 0. That
does not hold for a plan with periods. There r can be every start of the rule
within the longest period. For a
nominal length on a frequent rule r can still be large: up to 7,200 for a rule of
every second in New York. The bound of 2V is largest for zones that crossed the
date line. In Pacific/Apia V is 25 hours 30 minutes and 2V is 183,600 seconds. A
long length on such a rule otherwise fills pages with occurrences that are in
progress. The query never exceeds `work` for any length. If `work` runs out the
call returns BudgetExceeded without a partial answer.

A `RecurrenceSet` and a Temporal plan keep the second promise only, as for starts.
Cron plans count in their own unit, as for starts. A set searches each included
member from that member's own lower bound, merges by start, takes the latest end,
and tests exclusions by start. Each member query is one unit.

The set stops at its lookahead, at the first item whose end is outside the
supported years, or when no included member has a further occurrence. It gets there
by a sequence of searches. In each one every included member is searched as a plan,
from its own lower bound, from just after the cursor or from just after the last start
that the set found, whichever is latest. That search goes up to the member's first
occurrence there that meets the window, excluded or not, or up to b if it has no such
occurrence. Each member is thus read up to its first occurrence at or after the point
where the set stops. After a start in the last second before b nothing is searched. A
rejected label whose first projection is that start then fails a plan, and does not
fail a set in which the same member has the start.

An excluded member is asked for `matches` at every start that a search finds.
[The rules for a member that fails](#when-a-member-of-a-set-fails) say when the set
fails and with which fault. Example: a daily event at 02:30 in New York from
March 8, 2024, with the start on March 9 excluded and an error policy. A page of
one item from March 8 fails with `MissingTime`, because the lookahead is March 11,
beyond the missing March 10.

Under an error policy a missing or repeated start label fails the query exactly
when it would fail a `between` query for starts, with no item limit, over the
instants from where step 1 begins up to but not including the last start that step 2
tests, the lookahead counted, or up to b if the search gets there. The [relevance
rule](#when-a-dst-error-affects-a-query) is unchanged. V is fixed above so that
this does not depend on the implementation. A computed end never raises one.
For a counted rule the span begins at DTSTART, not at the lower bound or the
cursor, when anything is searched. The query must then fail, since the count is
undefined after a rejected label. If the cursor is the last second before b,
nothing is searched and nothing fails. A label of a rule with a UTC UNTIL is
rejected only if its first projection is not after UNTIL, and its span then ends
at UNTIL. A local or DATE UNTIL is compared with the label.

### Window examples

All on January 2, 2024 in UTC. The first event runs from 09:00 to 10:00. The
second starts at 09:00 and has zero length.

| Window | 09:00 to 10:00 | Zero length at 09:00 |
|---|---|---|
| 08:00 to 09:00 | no | no |
| 08:00 to 09:00:01 | yes | yes |
| 09:00 to 10:00 | yes | yes |
| 09:00 to 09:00 | no | no |
| 09:00:00.5 to 09:30 | yes | no |
| 09:30 to 09:31 | yes | no |
| 09:59:59 to 11:00 | yes | no |
| 09:59:59.2 to 09:59:59.4 | yes | no |
| 10:00 to 11:00 | no | no |

* `DTSTART:20240101T000000Z`, `DURATION:PT3H30M`, `FREQ=HOURLY`, window January 2
  from 12:00 to 13:00. The starts are 09:00, 10:00, 11:00 and 12:00 with ends
  12:30, 13:30, 14:30 and 15:30. The start at 08:00 ended at 11:30. With pages of
  two items the first page holds 09:00 and 10:00 with `more` (10:00, 10:00), and the
  second 11:00 and 12:00 without `more`. The window from 12:30 to 13:00 has
  10:00, 11:00 and 12:00.
* The overnight event of the profile, March 8, 2024 at 22:00 in New York for ten
  elapsed hours, daily. The window March 10 from 12:00Z to 12:30Z contains 08:00
  EDT. It meets the occurrence that started at 03:00Z and ends at 13:00Z. A
  caller who takes the end from the clock, 08:00, misses it.
* `DTSTART:99991230T230000Z`, `DURATION:PT2H`, `FREQ=DAILY`. December 30 at 23:00
  ends on December 31 at 01:00. December 31 at 23:00 would end in the year 10000.
  A window from December 31 at 00:00 to 23:30 returns `OutOfRange` with a page of
  two items. With a page of one it returns the first occurrence and `more`, and
  the resumed page returns `OutOfRange`.
* In a zone fixed at +14:00, a one-day event that starts at 05:00 local on December
  31, 9999 ends at 05:00 on the next day. Its end label is in the year 10000, but
  the end is December 31 at 15:00Z and can be reported. The window from 20:00Z to
  21:00Z on December 31 does not meet it.

## A series and its overrides

**Implemented.** This section is the profile for the queries on a series, a plan with
overrides. [Overrides](rfc5545.md#overrides) defines the items
of a series: a key, a start and an end each. [`Series`](../src/recurrence/series.rs)
has `next`, `next_at_or_after`, `matches`, `between`, `resume`, `overlapping`,
`resume_overlapping` and `unmatched`, and is an `Occurrences`. Rules are marked with
their basis as in that section. [The tests](../tests/series.rs) hold the examples.

### The three rules

1. **An overlap query on a series returns every item**, in the order (start, key),
   with that pair as its cursor. Two items can have one start. (Choice) RFC 4791
   §9.6.5 returns a component for each instance, all but the initial one with a
   RECURRENCE-ID, and says nothing about order. The alternative is one item for each start, which
   loses a meeting that was moved onto another.
2. **As a member of a set, a series has one occurrence for each start, with the
   latest end.** (Choice) That is [the rule of a set](rfc5545.md#exclusions-and-sets)
   for its other members. The key in a set is the start, so the keys of the series
   are lost there. The alternative is a set whose items carry the keys of their
   members, which would be equal by accident across members.
3. **A series spends what its master spends, plus one unit for each override
   examined.** (Choice) See [work](#work-on-a-series). The alternative is to call
   the overrides free, and 65,536 of them are not.

Daily at 12:00 for one hour in New York, June 3 to 5, 2024, with June 4 moved to
June 5 12:00–14:00. The items of June 5 are

| Key | Start | End |
|---|---|---|
| June 4 16:00Z | June 5 16:00Z | June 5 18:00Z |
| June 5 16:00Z | June 5 16:00Z | June 5 17:00Z |

With pages of one item the window of June 5 has the first item with `more` (June 5
16:00Z, June 4 16:00Z), and then the second without `more`. A cursor that was only
the start would skip the second or repeat the first. A set with this series as its
only member has one occurrence on June 5, from 16:00Z to 18:00Z.

### Queries for starts

`next`, `matches`, `between` and `resume` see the set of the starts of all items,
each once. They keep their meaning and their cursor, which is an instant. (Choice)
The alternative returns a start twice when two items have it, and then needs keys
here too. In the example, `between` over June 5 returns 16:00Z once. `matches`
answers false for June 4 16:00Z, where the instance was, and true for June 5
16:00Z.

`next` is `KnownEmpty` when no override that is not cancelled is left and the
master is absent or itself answers `KnownEmpty`. It is also `KnownEmpty` for a
cancelled master, whatever its overrides. In every other case the answer after the
last start is `Exhausted`. (Choice) A series whose master has the one start June 3
16:00Z and a cancelled override for it is `Exhausted`, for every cursor. The
alternative, `KnownEmpty`, needs a comparison of the overrides with the master
when the series is built.

There is no query for the end of one start. Two items can have that start, so the
question has no single answer. (Choice) The alternative is the latest end, 18:00Z
in the example, which would be wrong for one of the two meetings. The items of an
overlap query carry their ends.

### The overlap query on a series

The [meaning](#meaning), the limits, the order of the checks and an end that cannot
be reported are as [for a plan](#result). They apply to the start and the end of
an item. The key has no part in whether an item intersects the window: an override
that moves an instance into the window is returned, and one that moves it out is
not. ([RFC 4791 §9.6.5 and §9.9](https://www.rfc-editor.org/rfc/rfc4791#section-9.6.5))

The cursor (c, k) continues with the items whose start is after c, and those that
start at c with a key after k. Starts and keys are compared as instants. It need not be an item of the series, and k can be
any supported instant, before or after c. A start c at or after b is
`Invalid(Reason::Cursor)`. (Choice) The alternative refuses a pair that is no item,
which would cost a search for each page. This holds for a series without overrides too,
so there it differs from its plan, which [refuses a key other than the start](#result).

### The search before the window

Let N and V be the length and the offset span of
[the contract](#search-and-work), with N taken from the master or from a range g
as N(g). The least start that can intersect the window is

    lower(N) = min(ceil(a), floor(a) − N − V + 1)

where V is 0 if N has no days, or in UTC. A cursor (c, k) raises the bound to c if c
is later. For the master before the first range it raises it to the instant after c
if k ≥ c, because the only item there that starts at c has the key c.

A cursor that is one instant c, in a query for starts or for a series in a set,
raises the bound of every source to the instant after c. (Choice) The alternative
raises it to c, as for a pair, and can meet a rejected label that no later start
needs. In [the series with 02:30 under gap Error](#errors-on-a-series), `next` after
March 10 20:00:00Z is March 11 18:00Z. The search of the range begins at m =
07:30:01Z, after the last projection of the missing 02:30. `next` after 19:59:59Z
begins at 07:30:00Z and is `MissingTime`.

Queries for starts use the same search with N = 0. The query has three sources.

* **The master before the first range.** Its starts from lower(N) up to b, or up to
  the key of the first range, cancelled or not, if that is earlier, without those that
  are the key of an override.
* **Each range g that is not cancelled**, over the instances m after its key and
  before the key of the next range, cancelled or not. The start of the item is
  within W of m + D(g). W is 0 for a UTC series or a range without a shift, and
  otherwise the largest minus the smallest UTC offset of the zone, whatever N(g)
  is. So only these m can count:

      max(K(g) + 1, lower(N(g)) − D(g) − W)  ≤  m  <  min(K(h), ceil(b) − D(g) + W)

  Here K(g) is the key of g and K(h) that of the next range, cancelled or not.
  Without a next range the upper bound is the second term.
  D(g) is in seconds, 86,400 for each day of a DATE. The start of each m is
  computed and tested. Starts can be out of the order of m by less than 2W, so
  the search may stop for a start s only after m has passed s − D(g) + W.
* **The overrides that are not cancelled**, by their own start and end. Both are
  computed when the series is built. An override whose computed end is after the
  last supported second is still built. A page that reports it fails with
  `OutOfRange`, [as for a plan](#result). A daily UTC event from 99991229T230000Z with December 30 →
  December 31 23:00Z and `DURATION:PT2H` answers a window on December 29, and a window
  on December 31 that reaches this item fails. The keys play no part here.

The items of the sources are merged by (start, key). Instances under a cancelled
range are not searched. All bounds are clamped to the supported instants.

A range that shifts by a year makes the query look at the master a year away. That
is why a search of the master around the window alone is wrong. With the June
series of the profile and the range June 5 → July 5 12:00–13:00, the window of July
7 has the instance of June 7.

### Work on a series

The [two promises](#what-work-promises) hold, with one budget for the whole query.
The units are

* what the master spends in a query for starts over each interval above,
* one for each start computed for an instance under a range that has a shift,
* one for each end computed for an instance of the master or of a range,
* one for each override examined. An override is examined when the query reads its
  key, its start or its end. A second reading in the same query costs nothing.

An override that is not cancelled is **in reach** of a query if it starts before b
and at or after a − E, where E is the longest time from start to end of any single
override or range of the series. Any override is in reach if its key is in an
interval of the master that is searched. With n overrides, k of them in reach and
no ranges, a query examines at most k + 2 ⌈log₂ n⌉ + 2.

**Every query that searches anything examines every range**, since a shift can send
any of them to the window. A series with 65,536 ranges thus spends 65,536 units on
each query before it reads the master. A series without overrides spends what its
plan spends.

With r ranges among the n overrides, k others in reach and j intervals of the master
that are not empty, a query examines at most r + k + (j + 1)(⌈log₂ n⌉ + 1). That is one
search among the starts of the overrides and one among the keys of each interval. j is
at most r + 1, and without ranges it is at most 1, which gives the bound above. The
intervals are those of [the search before the window](#the-search-before-the-window),
before they are cut at an item. In them the query spends at most what `between` spends on
the master, one unit for each instance under a shift and one for each end.

Where no label of the master can fail, which holds in UTC and in an IANA zone under
`PRE_TRANSITION`, a query does not search an interval whose items all start after the last
one that it needs. So `next` on a series with 65,536 ranges costs little more than their
65,536 units. Otherwise [a rejected label](#errors-on-a-series) can fail the query in each
interval, and each is searched up to its first item from there on.

Under a policy with Error for both gaps and overlaps, a rejected label does not end the
search of its interval, because an item behind it can be the lookahead that decides
whether another interval fails, and with which fault. Such a query spends at most what it
would spend under Skip in place of Error.

One long override therefore puts others in reach. With 1,000 overrides of an hour,
one a day, and one of 100 days, a query for one hour examines up to about 100 more.
It never examines more than all of them. (Choice) The alternative is an index of
intervals, which is allowed and costs less.

No instance of the master is read for two ranges, because the intervals of m are
disjoint. A series with a cancelled master answers every query but
[`unmatched`](#keys-that-name-no-instance) without work. If `work` runs out the call
returns `BudgetExceeded` without a partial answer.

### Errors on a series

A computed end and a shifted start raise no DST error. Labels written in overrides
are resolved when the series is built. So under an error policy only the labels of
the master can fail a query. (Choice, from
[the profile](rfc5545.md#the-shift-of-a-range))

Let T be the start of the lookahead, or of the first item whose end cannot be
reported, whichever is first, or b if there is neither. For `next` T is the start
that is returned, or the end of the domain. For a series that is a member of a set, T
is the point where the set stops: its lookahead, the first item whose end cannot be
reported, a start in the last second before b, or else b. For `matches` at
t the window is t to t + 1 second, or to the end of the domain at the last supported second. If t is the start of an item, T is
t: a rejected label of that item's source whose first projection is t does not fail
`matches` at t. A rejected label counts as
no start when T is determined. The query fails when `between` on the master, without
an item limit, fails over one of these intervals:

* before the first range, from the bound above up to but not including s,
* for a range, from the bound above up to but not including s − D(g) + W.

The interval of a range begins after its key and ends before the key of the next range,
cancelled or not, if these are tighter. The interval before the first range ends before
the key of that range. The key of a range is in no interval. For a counted rule only the
ends hold: the beginning is DTSTART, as below, and the interval can then contain earlier
keys. (Choice) Take New York under gap Error, with
`DTSTART;TZID=America/New_York:20240309T001000` and
`FREQ=DAILY;BYHOUR=0,2;BYMINUTE=10,50`. A range moves March 9 00:10 → 00:15, a shift of
300 seconds, and a cancelled range has the key `20240310T060000Z`. `next` after March 10
05:54Z is March 10 05:55Z, from the instance 05:50Z. The alternative does not stop at
the next key. The interval would run up to 06:50Z and meet the missing 02:10, whose
first projection is 06:10Z, and the query would fail with `MissingTime` for a label that
the cancelled range covers.

For the interval before the first range, take a daily event at 02:30 in New York from
March 7, 2024, gap Error, with a cancelled range at March 9 02:30. The window March 8
00:00Z to March 12 00:00Z has one item, March 8 07:30Z, without `more`. The alternative
searches the master up to b and fails with `MissingTime` for March 10.

Here s is the start of the first item of that source at or after T that intersects
the window. If there is none, the interval ends where the search of the source ends.
An instance that a key removes is not an item of a source. This is the rule for
[the members of a set](#search-and-work), with the sources in their place, except
that an instance removed by a key does not end the search, where an excluded
occurrence of a set member does. A series without overrides fails exactly when its
plan does.

For a counted rule each interval that is not empty begins at DTSTART, as for a
plan. An interval is empty only if it is empty before it is cut at s, and such an
interval fails on nothing. An interval that is cut at s is not empty, also when it
begins at s: it fails for a rejected label whose first projection is before s and
whose last projection is at or after its beginning, and for a counted rule it begins
at DTSTART. If more than one interval fails, the fault that is reported is the first of theirs in
[the fixed order of a set](#when-a-member-of-a-set-fails), rule 4 there. Neither the
instants of the labels nor the order of the sources matter. (Choice) Only a series with a range has more than one interval. The alternative leaves the
fault unspecified. In New York under gap and overlap Error, take
`DTSTART;TZID=America/New_York:20240309T013000` with
`FREQ=DAILY;BYHOUR=1,2;BYMINUTE=30`, the range March 9 01:30 → November 2 01:30 and a
range at October 1 01:30 without a shift. `between` over November 3 in UTC meets the
missing 02:30 of March 10 under the first range and the repeated 01:30 of November 3 under
the second. It fails with `MissingTime`. A
DST error comes before the `OutOfRange` of an end.

Example: daily at 02:30 in New York from March 8, 2024 without COUNT, gap Error,
with the range March 9 → 14:00–14:30. The shift is 11 hours 30 minutes. The window
March 10 from 17:00Z to 20:00Z searches the instances from 04:00:01Z up to 09:30Z on
that day. The label 02:30 is missing there, so the query fails with `MissingTime`. The
alternative ignores the label, as if the rule had no instance that day, which is
what the policy Skip is for.

The master before the first range is not searched in this window, because the
instances of that source end before March 9 07:30Z.

The item of an override, that of a range included, belongs to the overrides. It ends
the search of no other source. (Choice, from [the rule for the members of a
set](#search-and-work)) A query can therefore fail although its answer is such an item.
In the example, `next` after March 8 07:30Z fails with `MissingTime`: the answer would be
March 9 19:00Z, but the first instance under the range at or after it is that of March
11, and the interval up to March 11 07:30Z holds the missing label of March 10.
`matches` at March 9 19:00Z is true, and the overlap window from 19:00Z to 19:01Z on
March 9 returns the item, because the searches of the range end at March 9 08:30:01Z and
08:31:00Z. Under gap Skip the same `next` is March 9 19:00Z. The alternative ends every
interval at T − D(g) + W. It would return March 9 19:00Z here, and would give a series
another rule than a set.

The window March 20 from 17:00Z to 20:00Z has one item, 18:00Z to 18:30Z, from the
instance March 20 06:30Z. With COUNT=20 the same query fails with `MissingTime`,
because the count passes March 10.

**In a set.** That T is the point where the set stops is a Choice. Daily at 02:30 in
New York from March 8, 2024, gap Error, with the range March 9 → 14:00–14:30, is in a
set with `DTSTART:20240309T200000Z`. A page of one item from March 9 18:00Z to March
12 00:00Z fails with `MissingTime`. The set stops at its lookahead, 20:00Z. The next
item of the series after that is March 11 18:00Z, so the interval of the range runs
up to March 11 07:30Z and meets the missing 02:30 of March 10. The alternative ends
the search of the member where the set stops. It returns the item of March 9 19:00Z
with `more`. The set asks a series again after each start that it finds, as it asks
[any member](#search-and-work), and after a start in the last second before b it does not
ask.

**The last supported second.** `DTSTART:99991231T235958Z` with an override that moves
23:59:58Z to `99991231T235959Z`: `matches` at 23:59:59Z is true, and at 23:59:58Z
false. (Choice) The alternative is `Invalid`, because t + 1 second is not a supported
instant.

### Keys that name no instance

`unmatched(work)` returns the keys that are not instances of the master, in
ascending order, each once. (Choice) Cancelled overrides and ranges are included.
An instance removed by EXDATE is not an instance. The STATUS of the master does not
matter, because it does not change the recurrence set. Without a master every key
is returned.

There is no page: a series has at most 65,536 overrides. Each key costs one unit
and at most what `matches` on the master costs there. The query fails when one of
these `matches` fails, with the fault of the least such key, and returns
`BudgetExceeded` without a partial list. The alternative is a page with a cursor, for
a list that already fits in one page.

That the least key gives the fault is a Choice. In New York under gap and overlap
Error, take `DTSTART;TZID=America/New_York:20240309T013000` with
`FREQ=DAILY;BYHOUR=1,2;BYMINUTE=30` and cancelled overrides with the keys
`20240310T070000Z` and `20241103T060000Z`. The first key meets the missing 02:30 and
the second the repeated 01:30, so the answer is `MissingTime` and not `RepeatedTime`.
It is the same with a cancelled master. The alternative leaves the fault unspecified.

In the June series with a cancelled override for June 4 12:00, an EXDATE for June 5
12:00 with an override for it, and an override for June 10 12:00, the answer is
June 5 16:00Z and June 10 16:00Z.

### Series examples

One series, in New York: `DTSTART;TZID=America/New_York:20240308T120000`, DTEND at
13:00, `FREQ=DAILY;COUNT=6`. Its instances are March 8 and 9 at 17:00Z and March 10
to 13 at 16:00Z. The overrides are

* A: March 9 12:00 → March 12 12:00–14:00,
* B: March 10 12:00, cancelled,
* C: March 11 12:00 → 13:00–13:30, RANGE=THISANDFUTURE,
* D: March 20 12:00 → March 12 13:00, without an end. The key is no instance.

The items, in order:

| Item | Key | Start | End |
|---|---|---|---|
| 1 | Mar 8 17:00Z | Mar 8 17:00Z | Mar 8 18:00Z |
| 2, from C | Mar 11 16:00Z | Mar 11 17:00Z | Mar 11 17:30Z |
| 3, from A | Mar 9 17:00Z | Mar 12 16:00Z | Mar 12 18:00Z |
| 4, under C | Mar 12 16:00Z | Mar 12 17:00Z | Mar 12 17:30Z |
| 5, from D | Mar 20 16:00Z | Mar 12 17:00Z | Mar 12 17:00Z |
| 6, under C | Mar 13 16:00Z | Mar 13 17:00Z | Mar 13 17:30Z |

| Query | Answer |
|---|---|
| Overlap, Mar 9 00:00Z to Mar 11 00:00Z | Nothing. A moved out and B is cancelled |
| Overlap, Mar 12 17:00Z to 17:01Z, three items or more | 3, 4, 5 |
| The same, with a page of two items | 3 and 4, `more` (Mar 12 17:00Z, Mar 12 16:00Z). Resumed: 5 |
| Overlap, Mar 12 17:15Z to 17:20Z | 3, 4 |
| Overlap, Mar 12 17:30Z to 18:00Z | 3 |
| Overlap, Mar 12 16:00Z to 17:00Z | 3 |
| Starts, Mar 12 00:00Z to Mar 13 00:00Z | 16:00Z, 17:00Z |
| `matches` Mar 9 17:00Z, Mar 11 16:00Z, Mar 12 16:00Z | no, no, yes by A |
| `next` after Mar 8 17:00Z | Mar 11 17:00Z |
| `next` after Mar 13 17:00Z | `Exhausted` |
| `unmatched` | Mar 20 16:00Z |
| In a set, overlap Mar 12 17:15Z to 17:20Z | (16:00Z, 18:00Z), (17:00Z, 17:30Z) |
| The overlap query on the master plan alone, to Mar 13 00:00Z, resumed with (Mar 12 17:00Z, Mar 12 16:00Z) | `Invalid(Reason::Cursor)` |

## Authoring and querying in Rust

Use `Schedule::from_rule` with an `Instant::utc` anchor or
`Schedule::from_local` with a `LocalDateTime`, unquoted zone ID and
validated RRULE. Compile a UTC schedule with `schedule.compile()`. For
local inputs, use `Context::new(zone, Profile::Rfc5545V1)` or
`Profile::LiteralClockV1`, optionally chain `with_gap` and
`with_overlap`, or `with_sub_daily` for elapsed time, and compile with
`context.compile(&schedule)`. The profile names version the resolution
defaults only.
The context exposes the zone snapshot, base profile, explicit overrides
and effective policy. Keep those choices alongside the source. A custom
override can depart from RFC behavior. Displaying a result in another
zone leaves the scheduling zone unchanged.

Compiling copies the schedule and zone, so keep the plan for repeated
queries. `next` is strict and `next_at_or_after` is inclusive. Both, and
`matches`, take a work budget. `between` takes a half-open window and
`Limits`. Resume a window with `resume`, the unchanged window, the returned
cursor and limits. The values of `Limits::default()` use 100,000 work units and
a page size of 100. They may return BudgetExceeded, including for dense
zoned rules.

### Fractional boundaries

Use `QueryTime::from_unix(seconds, nanos)` with signed floor seconds and
0 through 999,999,999 nanoseconds. The optional `std` feature accepts
SystemTime directly. Conversion to Instant requires a whole second.
Conversion to SystemTime checks platform range and precision by round trip.
No operation reads the host clock.

For whole-second occurrence k and precise boundary t, strict next requires
k ≥ floor(t) + 1 and inclusive next requires k ≥ ceil(t). Apply ceil to
both ends of a half-open range after checking original order. This also
works before 1970. A fractional point cannot match, so `matches` returns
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
