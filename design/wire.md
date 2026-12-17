# Schedule interchange draft 1

## What needs serialization?

Rust callers can build a schedule directly. A stored submission or a binding
that needs portable input can use this optional [JSON Schema](schedule.schema.json)
and [example](example.json). This document carries schedules only. Queries,
pages, compiled plans and AST nodes are outside the wire contract. Typed
callers need a lossless source encoder or must decline export.

| Boundary | Proposal | Reason |
|---|---|---|
| Rust API | Native values | No serialization or code generator. |
| User files and cross-language fixtures | UTF-8 JSON | Readable diffs and independent validation. |
| Existing Temporal integration | Existing ScheduleSpec protobuf via an adapter | Preserve field presence, raw TZif and original message. No parallel Temporal schema. |
| New network API | Defer | Consider protobuf if multiple clients need generated types or profiling shows decoding cost matters. |

If protobuf becomes useful, map the same domain concepts to versioned messages,
reserve removed tags, distinguish absent from zero, and test against the same
fixtures. Never derive identity from arbitrary serialized bytes. Protobuf
[serialization is not canonical](https://protobuf.dev/programming-guides/serialization-not-canonical/).
Raw input identity and semantic equality are different. Preserve submitted bytes
for audit. A future cache key also needs the exact policy and data versions.

## Decoding rules

1. Bound document bytes and nesting before parsing. Proposed defaults are
   one MiB and 16 levels. Reject malformed UTF-8, non-scalar strings, duplicate
   object keys, non-JSON numbers and unknown fields. Limits in the schema
   count characters or items, independently of transport byte limits.
2. Require version 1, include and exclude. Two empty arrays are valid.
   Reject unknown versions, languages and profiles as unsupported. Never infer
   a dialect from field count. Version changes to semantics require a new
   profile even when syntax stays identical.
3. Parse decoded text verbatim. Preserve case, line endings, escapes within
   the language and parameter order. Diagnostics refer to decoded source bytes.
   Preserve original envelope bytes separately if transport fidelity matters.
4. Apply [language validation](languages.md). For iCalendar and JSCalendar,
   preserve the zone in the original text. Strict profiles use that zone.
   The UTC iCalendar example needs no zone data. Named zones require a
   matching pinned tzdb at semantic validation. This draft requires a pin
   for every JSCalendar source. Cron always requires zone and tzdb.
   Reject embedded cron timezone directives. In explicit mode the envelope
   zone must agree with embedded named zones. Reject conflicting zones,
   multiple-zone inputs, UTC-only overrides and implicit floating projections.
   These constraints require source parsing beyond JSON Schema.
5. Apply [clock policies](editors.md) per source. Standard and compatibility
   profiles reject gap and overlap overrides. The opt-in explicit-v1 profile
   requires both fields and preserves the selected language's grammar. The
   Temporal profile covers only literal calendar matching. Resolve each
   source's own exceptions before outer union and subtraction.

Schema checks alone cannot validate a rule, zone, or budget. The example
should yield Jan 1 and 3, 2025 at 09:00Z. That result is a future semantic
test. The current fixture checks structure and source preservation only.

## Temporal adapter constraints

[ScheduleSpec](https://pkg.go.dev/go.temporal.io/api@v1.64.6/schedule/v1#ScheduleSpec)
unions calendar and interval matches, then subtracts matching exclusion
calendars. Its optional schedule bounds are inclusive, while Occura's query
end is exclusive. Intersect both predicates directly without adding a tick.
Use supplied TZif bytes in preference to environment data. When absent,
bind a named snapshot explicitly, with UTC as the default zone. Preserve
the original request before server-side normalization. Separate nominal
times from jittered execution. Never silently discard unsupported fields.
A full Temporal message cannot round-trip through this narrow JSON draft.
