# Recurrence editors and clock policies

A user should be able to set “the last weekday of each month at 09:00 in
Paris” without knowing RRULE. A user importing an advanced rule should be
able to view it without changing its meaning. These are two entry points
to the same validation and preview API.

## Evidence from editor documentation

This is a documentation review. The right column proposes Occura behavior.

| Product | Documented controls or behavior | Consequence for the API |
|---|---|---|
| [Apple Calendar](https://support.apple.com/guide/calendar/set-up-or-delete-a-repeating-event-icl1018/mac) | Custom frequency, pattern such as last weekday, and end repeat | Represent a positional selector over a group of days. The last weekday differs from the last Friday and from the last business day. |
| [Google Calendar](https://support.google.com/calendar/answer/37115?hl=en) | Repeat and end controls, edit one, this and following, or all. Product limit of 730 occurrences. | Carry an original recurrence ID and edit scope. Keep product quotas configurable outside the engine. |
| [Syncfusion Recurrence Editor](https://ej2.syncfusion.com/javascript/documentation/schedule/recurrence-editor) | Load a rule string, select allowed frequencies and end types, receive a changed rule | Offer capability discovery and a fallible projection into editable fields. Use one end choice among never, until and count. |
| [Azure Logic Apps](https://learn.microsoft.com/en-us/azure/connectors/connectors-native-recurrence) | Frequency and interval, weekday, hours and minutes, conditional preview | Show expanded times. Pairing 08:15 and 17:45 differs from independently selecting two hours and two minutes, which can produce four times. |
| [Amazon EventBridge Scheduler](https://docs.aws.amazon.com/scheduler/latest/UserGuide/schedule-types.html) | Rate versus cron, timezone selection. Cron skips gaps and runs once in an overlap. Rate days last 24 hours. | Ask whether the user wants a local clock time or elapsed time. “Once” alone does not establish which offset to select. |
| [Google Cloud Scheduler](https://cloud.google.com/scheduler/docs/configuring/cron-job-schedules) | Cron, timezone and warnings about wall-clock anomalies | Show the zone and upcoming offset changes beside the preview. UTC is an explicit choice. |

## Proposed editor contract

1. Choose a local pattern, elapsed interval or advanced source. Collect
   anchor, frequency, positive interval, relevant selectors, time basis,
   zone and end condition. Only offer selectors the destination can encode.
   Use a list of paired clock times for independent slots. Distinguish a
   civil end date through the last local day from an inclusive instant.
2. Ask the adapter for an editable projection. Return Exact(fields) or
   Advanced(original, reasons, spans). Preserve original bytes on a no-op
   save. Never drop an unsupported clause just because the UI hides it.
   For example, a form without BYSETPOS must keep the last-weekday rule
   in advanced mode. A preview match on five dates cannot prove equivalence.
3. Validate candidate edits before replacing the original. Return errors
   against controls or source spans. Edits to a moved occurrence use its
   original recurrence ID. Editing this and following may require splitting
   a series, redistributing counts and preserving overrides. Report an
   unsupported edit until the destination can do so losslessly.
4. Preview a bounded number of rows with the same evaluator and data as
   execution. Include nominal local time, resolved time with numeric offset,
   UTC instant, decision and source ID. A skipped row has no instant. For
   both, show distinct offsets. Preserve explanations when instants merge.
   Bound explanation rows independently so an all-skipped period terminates.
5. Export only if the destination can represent the policy. Offer the
   [envelope](wire.md) when plain RRULE or cron would lose behavior. Warn
   before changing profile or tzdb and compare affected preview rows.

For a New York 02:30 daily schedule on 2007-03-11, show “02:30 skipped”,
“02:30 → 03:00 EDT (07:00Z)” or “02:30 → 03:30 EDT (07:30Z)” according
to the selected gap policy. On the next day, return to 02:30. Every 24
elapsed hours from March 10 at 02:30 instead lands at 03:30 on both
March 11 and March 12. A date without a time needs no DST controls.

## Shared resolution, independent source semantics

A calendar adapter produces a valid local candidate and retains its identity.
A pinned zone lookup classifies it as unique, missing or repeated. Apply
one policy pair per source, independent of parser syntax. Absolute instants
bypass this step. Floating values require explicit binding. A nonexistent
calendar date such as February 30 is a separate issue from a clock gap.

| Profile | Missing local time | Repeated local time |
|---|---|---|
| [rfc5545-eid4271-v1](../docs/rfc5545.md) | Use pre-transition offset | Earlier |
| [rfc8984-v1 §1.4.5](https://www.rfc-editor.org/rfc/rfc8984#section-1.4.5) | Use pre-transition offset | Earlier |
| [temporal-calendar-v1](https://pkg.go.dev/go.temporal.io/api@v1.64.6/schedule/v1#ScheduleSpec) | Skip | Both |
| explicit-v1, any supported local syntax | Skip, shift forward, shift backward, transition instant or error | Earlier, later, both, skip or error |

A UI may apply one explicit pair to several compatible sources. Materialize
it per source to avoid hidden inheritance. Changing a fixed profile requires
an explicit switch to custom semantics. There is no universal cron default.

For a transition at instant T from offset A to B, test both possible UTC
values for local coordinate L. Keep L−A if strictly before T and L−B if at
or after T. Two hits are ordered by instant. In a gap, shifting forward by
B−A yields L−A and shifting backward yields L−B. Snapping to T is distinct.
[The Rust experiment](../src/recurrence/resolution.rs) covers an isolated transition using
checked seconds. A real zone provider must validate neighboring transitions
and data coverage. No host zone or fixed one-hour assumption is needed.

**Proposed explicit-v1 counting rule for count-bearing sources.** For
synchronized starts, count valid nominal rule candidates in local order
that survive resolution. Skip consumes zero, both consumes one, shifts
consume one even on collision. Apply an instant UNTIL inclusively to each
hit before counting surviving candidates. Keep native date bounds in the
civil domain. Apply COUNT before external additions, exceptions and final
instant deduplication. A local exception keyed by original ID removes both
branches. An instant exclusion removes just that instant. Source-specific
overrides retain their original IDs. A query boundary never resets COUNT.
Sort by actual instant before emitting. Both branches of 01:15 can straddle
the earlier branch of 01:45. A source-order iterator alone is insufficient.

These counting rules are proposals for explicit mode. The current resolver
tests classification and policy application only. Native rule generation,
override handling, bounded preview and cross-source ordering remain open.
