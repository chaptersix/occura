# Occura

*Time, formally defined.*

Occura aims to provide deterministic calendar and recurrence computation in one
portable Rust library. The first alpha covers Gregorian arithmetic only. Each
release should state its domain, compatibility, limitations and proof status.

## Bootstrap contract

Extend the Gregorian rule in both directions without a historical cutover.
Use astronomical years (0 is 1 BCE), January = 1 and day numbers starting at 1.
For every integer y representable as i32 and month and day representable as u8,

- L(y) holds iff 400 divides y or (4 divides y and 100 does not divide y).
- M(y) is the vector (31, 28 + indicator(L(y)), 31, 30, 31, 30, 31, 31, 30, 31, 30, 31).
- Month length is M(y)[m] indexed from 1 for 1 ≤ m ≤ 12. Otherwise return
  an invalid-month error containing m.
- A date is valid iff m is in range and 1 ≤ d ≤ M(y)[m].

No operation relies on the host calendar, wall clock, locale or timezone.
The calendar repeats every 400 years with 97 leap days and 146097 days.
The mathematical period does not authorize overflowing a machine year.

## Reference semantics for future recurrence work

Take a discrete totally ordered instant domain T with finite bounded intervals.
Fix an immutable context C containing the calendar, timezone database version,
external data versions, compatibility profile and resolution policies. Preserve
each original input alongside any derived representation. Reject invalid and
unsupported inputs before interpreting them as sets.

For each supported source s let R(s,C) be its set of eligible instants. Given
inclusion sources I (including applicable explicit starts and dates) and
exclusion sources X, define

    S = (⋃ s ∈ I, R(s,C)) ∖ (⋃ x ∈ X, R(x,C))
    matches(t) = t ∈ S
    next(a) = min { t ∈ S | t > a } when that set is inhabited
    between(a,b) = increasing enumeration of S ∩ [a,b) for a ≤ b

Duplicates collapse and exclusion wins even for explicit dates. An empty
union is empty. Distinguish a known empty schedule from exhaustion after a
query bound. Failure to establish an answer within budget is a separate error.
For example, including {1,3,5} and {3,4} and excluding {3} yields next(1) = 4
and between(1,5) = [1,4]. A proof of next must show membership, strict
progress and absence of a smaller eligible instant.

These definitions specify observable results. They impose no common internal
format or requirement to materialize sets. Infinite schedules need effective
search and termination arguments for each supported domain.

## Open questions and roadmap

The API proposal in the repository (`design/README.md`) explores the query surface, input languages and optional interchange format.

See the [RFC 5545 cases](rfc5545.md) for the verified DST correction and rule bounds.

1. Publish the tested calendar primitives. Keep one crate until distribution
   or dependency boundaries justify a split.
2. Establish Lean 4 models and assess [Anneal](https://github.com/google/anneal).
   Start with divisibility, negative remainder semantics and arithmetic safety.
   Anneal's alpha status makes review of assumptions and proof receipts essential.
   Compare a pinned toolchain's supported Rust subset with the primitives before
   adopting it. Record kernel, translation, compiler and data assumptions.
   Tests, bounded checks, mathematical proofs and Rust correspondence are
   separate claims. See the [verification report](verification.md) for the checked subset.
3. Model [RFC 5545 §§3.3.10 and 3.8.5](https://www.rfc-editor.org/rfc/rfc5545)
   before implementing rules. Separate local candidate generation from IANA
   zone resolution. Study gap skip, shift by ±gap, boundary and error policies
   independently of overlap earlier, later, both, skip and error policies.
   Specify COUNT, UNTIL, invalid dates, DTSTART, ordering and deduplication
   per versioned profile before exposing them. Pin zone data for reproducibility.
4. Prove soundness, completeness, ordering, uniqueness, determinism, emptiness,
   minimality and termination under explicit bounds. Test RFC vectors, transitions,
   adversarial inputs and public compatibility examples. Use fuzzing and
   differential testing to find disagreements, then resolve them from the model.
5. Benchmark CPU and memory for millions of independent schedules. Seek directly
   from distant starts where possible. Establish reference equivalence before
   adopting optimized search, compilation or caching.
6. Assess C ABI, Go integration, packaging and overhead. Isolate versioned
   Temporal compatibility from persistence, orchestration and execution.
7. Explore JSCalendar, RFC 7529, cron, repeating intervals, OnCalendar and
   vendor formats after licensing review. Allow independent date selectors,
   versioned business calendar sets, fiscal periods, holiday adjustments,
   trading sessions and logical business dates.
