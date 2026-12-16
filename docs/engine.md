# Recurrence preview contract

The development API is under `occura::recurrence`. It uses Rust's alloc
library and no host clock. The optional IANA adapter is the only part that
needs third-party runtime dependencies. No remote service is involved.

## Supported input

Accept a recurrence fragment of at most 65,536 UTF-8 bytes. CRLF and LF
lines are accepted, including a final line without a terminator. Unfold
CRLF followed by a space or tab. Save the exact fragment with
`Schedule::source`. Syntax is validated using typed rule parts, then lowered
to an immutable selector. A bare `RRule::parse` accepts the value without
the property name. Bind it to a UTC start with `Schedule::from_rule`.

* Empty input denotes the empty set. Otherwise require exactly one DTSTART,
  at most one RRULE and any number of RDATE and EXDATE lists. A standalone
  DTSTART is a single occurrence. All dates share a time basis.
* Use Gregorian whole seconds, years 0001–9999. UTC uses YYYYMMDDTHHMMSSZ.
  Named local times use `DTSTART;TZID=Area/Location:YYYYMMDDTHHMMSS`.
  Instant conversion uses Unix seconds without leap seconds.
* DAILY, WEEKLY, MONTHLY and YEARLY support INTERVAL, COUNT or inclusive
  UTC UNTIL, BYMONTH, BYMONTHDAY and BYDAY subject to the
  [RFC constraints](rfc5545.md). COUNT and UNTIL are mutually exclusive.
  Weeks start Monday. Signed weekday ordinals refer to the month for monthly
  rules and yearly rules with BYMONTH, otherwise to the year for yearly rules.
  Require a synchronized seed. Skip invalid dates without consuming COUNT.
* No full VCALENDAR, embedded VTIMEZONE, floating or date-only values,
  mixed zones, subdaily frequency, explicit WKST, BYSETPOS or other BY
  parts yet. Unknown clauses are rejected. Diagnostics currently identify
  error classes and reasons without source spans.

## Resolution and sets

Use `compile()` for UTC. For local times supply `compile_in(zone, policy)`.
A Zone borrows a sorted table of UTC transitions, a name, a version and
an initial offset. The caller guarantees full coverage. Require offsets
strictly within ±24 hours, no more than 65,536 transitions and at least
48 hours between changes for this table adapter.

With feature `iana`, load `IanaZone::load("America/New_York")` and pass
`zone.as_zone()`. This adapter uses Jiff to read bundled jiff-tzdb 1.0.0
(IANA 2026f). The exact name must match the fragment. It never reads
system zone files. Keep the zone alive while querying the borrowed plan.

PRE_TRANSITION follows the pre-transition offset. LITERAL_CLOCK skips
missing times and emits both branches of overlaps. A custom Policy controls
gap and overlap independently. Transition snaps to the first instant
after a gap. Shifts use the actual offset change. Each nominal candidate
surviving resolution consumes one count, including when it produces two
instants. A skipped time consumes zero. Apply UNTIL to each branch. Resolve
explicit dates once, union inclusions and subtract exclusions by instant.
Thus a repeated EXDATE in both mode removes both instants. COUNT is never
refilled by exclusions. Deduplicate collisions and emit in UTC order.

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
* Queries charge one unit per inspected rule step or explicit addition read
  from the compiled set. Compile cost is bounded separately by input limits.
  Insufficient work returns BudgetExceeded without a partial answer.
* Uncounted rules seek to the window using conservative offset bounds.
  Unfiltered counted UTC daily and weekly rules also compute rank directly.
  Other counted rules scan from the seed under budget. Monthly, yearly and
  multi-weekday selection currently inspect civil days. Sparse schedules
  can exhaust the budget. Plans hold no mutable progress between calls.
* Error policies can fail compilation on explicit dates or the seed. During
  evaluation, speculative candidates wholly beyond the requested window or
  current result cutoff cannot raise a DST error. Counted rules may need to
  resolve earlier candidates to establish rank.
