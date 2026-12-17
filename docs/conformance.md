# Recurrence conformance and proof matrix

Scope is the development branch's Gregorian recurrence fragment. The
published alpha predates this work. The [engine contract](engine.md) defines
the input domain. A row can have tests and a proof about its mathematics
while Rust correspondence remains open.

| Behavior | Implementation and evidence | Machine-checked scope |
|---|---|---|
| Gregorian leap years | [Rust cycle and boundaries](../tests/gregorian.rs) | [Gregorian](../formal/Gregorian.lean) proves the integer and Int32 models for every input. [Anneal](../formal/anneal/LeapUnit.lean) proves safety and the exact result for all i32 inputs to the captured Rust function. |
| Gregorian month lengths | [Rust cycle and invalid month cases](../tests/gregorian.rs) | [Profile v2](../formal/anneal/DateUnit.lean) proves a unique result and fault freedom for the captured days_in_month entry over all i32 years and u8 months with empty caller memory. |
| Gregorian date validation | [Full Gregorian cycle and invalid month inputs](../tests/gregorian.rs) | [Profile v2](../formal/anneal/ValidUnit.lean) proves the captured is_valid_date entry agrees with Civil.valid for all i32 years and u8 month and day values with empty caller memory. |
| January day index | [Floor division regression](../src/recurrence/calendar.rs) and [five execution samples](../formal/anneal/JanRun.lean) | [January](../formal/January.lean) proves the integer identity and i64 intermediate bounds. [Profile v2](../formal/anneal/JanUnit.lean) proves the captured jan entry is fault free and returns Series.jan for every i32 year with empty caller memory. |
| Days preceding a month | [Month totals and century cases](../src/recurrence/calendar.rs) | [PrefixUnit](../formal/anneal/PrefixUnit.lean) proves the captured helper returns Civil.before for all i32 years and valid months. [Assembly](../formal/Assembly.lean) proves the mathematical composition and arithmetic bounds for validated fields. [ParserMonth](../formal/anneal/ParserMonth.lean) covers the captured call in parse_basic. |
| Gregorian date conversion | [400-year conversion walk](../tests/recurrence.rs) and [every supported UTC midnight](../design/audit.rs) | [CivilUnit](../formal/anneal/CivilUnit.lean) proves the captured date entry returns the exact Gregorian fields and input index for days 0 through 3,652,058 with empty caller memory. [YearSearch](../formal/anneal/YearSearch.lean) and [MonthLoop](../formal/anneal/MonthLoop.lean) follow the model with 14 midpoint and 12 month lookup budgets. |
| Weekdays | [Calendar tests](../tests/recurrence.rs) | [Series](../formal/Series.lean) proves the weekday cycle. Rust correspondence remains open. |
| UTC seconds | [Boundary tests](../tests/audit.rs) and [UTC audit](../design/audit.rs) | [Clock](../formal/Clock.lean) proves whole-second round trips in the model. [UnixSeconds](../formal/anneal/UnixSeconds.lean) covers every in-domain tick. [UnixInput](../formal/anneal/UnixInput.lean) covers the captured checked_unix helper for every i64. [Kani](verification.md#public-unix-conversion-with-kani) checks the public constructor including its error mapping separately. The public wrapper remains outside the Lean proof. |
| DATE-TIME syntax (§3.3.5) | [All byte pairs](../src/recurrence/calendar.rs) and [Kani](verification.md#bounded-date-time-parser-check) on every 15-byte input | [FieldUnit](../formal/anneal/FieldUnit.lean) proves the complete captured 15-byte decoder against [BasicUTC](../formal/BasicUTC.lean), including malformed inputs. [Proof details](verification.md#decimal-pairs-and-date-time-syntax) cover all seven decimal calls. [ParserAdapter](../formal/anneal/ParserAdapter.lean) proves the byte-level UTC wrapper model agrees with BasicUTC.instant at every length. String operations remain outside Anneal. |
| Numeric DATE-TIME validation (§3.3.5) | [Diagnostic precedence and bounds](../src/recurrence/calendar.rs) and [Kani](verification.md#bounded-date-time-parser-check) for all uppercase UTC digit combinations | [StatusUnit](../formal/anneal/StatusUnit.lean) proves classification given Gregorian date validity. [ParserDecision](../formal/anneal/ParserDecision.lean) checks the nested status call and both diagnostic returns from that Boolean. [ParserValidation](../formal/anneal/ParserValidation.lean) proves both nested calls from decoded fields through the diagnostic returns or the valid branch before calendar offsets. |
| Civil tick arithmetic (§3.3.5) | [First and last seconds and Unix epoch](../src/recurrence/calendar.rs) | [TickUnit](../formal/anneal/TickUnit.lean) proves exact checked arithmetic and round trips for supported dates and times given the two calendar offsets. [Parser composition](verification.md#fixed-width-parser-composition) covers the widening casts, nested tick call and accepted result from prepared offset slots. [ParserJanuary](../formal/anneal/ParserJanuary.lean) proves the nested January calculation through entry to days_before_month. [ParserMonth](../formal/anneal/ParserMonth.lean) proves the nested month loop and full return from decoded fields. [ParserUnit](../formal/anneal/ParserUnit.lean) composes all nine dependencies and proves the exact parse_basic result for every 15-byte input with empty caller memory. The string adapter remains open. |
| UTC DATE-TIME fields (§3.3.5) | [Every HHMMSS token on the Unix epoch date](../design/audit.rs) | [BasicUTC](../formal/BasicUTC.lean) proves UTC spelling and error semantics over [numeric fields](../formal/DateTime.lean). [Kani](verification.md#bounded-date-time-parser-check) checks the public adapter for all valid UTF-8 strings through 17 bytes, using parse_basic for well-sized ASCII bodies. Arbitrary-length Rust adapter correspondence remains open. |
| RECUR grammar and anchor | [Parser and validation](../src/recurrence/rule.rs), [invalid combinations](../tests/periods.rs), [byte fuzzing](../fuzz/fuzz_targets/parse.rs) | No parser proof. Original fragment retained. |
| Clock selector items and lists (§3.3.10) | [Spellings](../tests/periods.rs), [list expansion and first errors](../design/properties.rs) | [ClockSelector](../formal/ClockSelector.lean) and [ClockList](../formal/ClockList.lean) characterize item outcomes, first failure and ordered membership. [Trace proofs](../formal/anneal/ClockListAdapter.lean) compose captured decimal_pair and [clock_status](../formal/anneal/ClockStatus.lean) through a modeled adapter. [Kani](verification.md#clock-selector-items) checks the Rust helper for ASCII lengths 0–3. Rust list and wrapper correspondence remain open. |
| WKST, BYWEEKNO | [Paired RFC examples](../tests/periods.rs), [400-year Chrono comparison](../design/properties.rs) for 1, 52, 53, −1 and −53 with Monday start | [Periods](../formal/Periods.lean) proves week alignment, uniqueness, first week and 52/53-week span for any start weekday. |
| BYYEARDAY, BYMONTHDAY, BYMONTH, BYDAY | [Annual and monthly cases](../tests/periods.rs), [calendar vectors](../tests/recurrence.rs) and [dateutil](../design/differential.rs) | Signed index law only. Date selector composition remains open. |
| All seven frequencies, BYHOUR, BYMINUTE, BYSECOND | [Subdaily cases](../tests/periods.rs), [dateutil](../design/differential.rs) | Grid successor and product index uniqueness, inversion and order. No proof of expand/limit dispatch. |
| BYSETPOS | [Monthly property](../design/properties.rs), dense leap year, [structured fuzzing](../design/model.rs) | Finite reference enumeration is sound, complete and strictly ordered given ordered distinct slots. Rust rank selection is not verified. |
| COUNT and INTERVAL numbers (§3.3.10) | [Numeric boundaries and leading zeros](../tests/periods.rs) | [Positive](../formal/Positive.lean) proves exact acceptance, rejection and arithmetic bounds for the model. [Traces](../formal/anneal/PositiveTrace.lean) compose [captured byte steps](../formal/anneal/PositiveStep.lean) with nested append_digit calls and the [final cast](../formal/anneal/PositiveFinish.lean) at any length. [Kani](verification.md#count-and-interval-parsing) checks every byte step and the whole numeric helper through 11 ASCII bytes. A separate Kani loop contract checks the byte helper through 65,536 bytes against a Rust translation of the model. [Anneal](../formal/anneal/ReferenceFits.lean) links the reference overflow guard to Lean and append_digit. The rest of the loop reference remains manually translated. |
| COUNT, UNTIL | [Calendar and zone cases](../tests/recurrence.rs) and [civil projections](../tests/periods.rs) | Grouped scan equivalence before query filtering, count upper bound, inclusive cutoff, empty group law, fixed-offset equivalence and changing-offset counterexample. |
| RDATE, EXDATE, next, matches, between, resume | [Independent model](../design/model.rs), generated set laws | [Occurrences](../formal/Occurrences.lean) proves least witness existence and uniqueness, surviving minimum and range partition. Finite set membership, strict order, first result minimality and exclusive cursor suffix. No proof of the Rust lookahead implementation. |
| Gaps and overlaps | All 25 policy pairs on isolated transitions, clock inversion property, interleaved overlap pages and IANA fixtures, [960 counted schedules](../tests/audit.rs) | [Transitions](../formal/Transitions.lean) proves isolated inversion, gap and overlap endpoints, shifts and a conservative cutoff. No zone lookup proof. |

## How to interpret the evidence

[Testing](testing.md) includes replay instructions. [Verification](verification.md)
documents pins, assumptions and limitations. RFC examples with a timezone
converted into UTC-only fixtures check nominal selection independently of DST.
Real transition tests exercise the optional IANA path separately.

The UTC parser follows the quoted literal rules in
[RFC 5234 §2.3](https://www.rfc-editor.org/rfc/rfc5234#section-2.3)
for T and Z. Output uses uppercase. [RFC 5545 §3.3.5](https://www.rfc-editor.org/rfc/rfc5545#section-3.3.5)
recommends treating a positive leap second as second 59 when leap seconds
are unsupported. The preview deliberately departs from that recommendation
and returns Unsupported for second 60. This keeps a distinct submitted
second from silently collapsing into the preceding second. The
[parser tests](../tests/recurrence.rs) include the RFC example 19970630T235960Z.

The implementation covers the standard RECUR part names. It does not claim
complete iCalendar compliance. Unsupported items include VCALENDAR and
VTIMEZONE components, PERIOD-valued RDATE, mixed time bases, leap seconds,
quoted parameters, year zero and subdaily DATE rules. The engine evaluates
start instants only. Recurrence overrides, event duration and scheduling
actions are outside this fragment.
