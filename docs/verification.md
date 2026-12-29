# Verification report

## Archived Anneal experiment

An earlier experiment used Anneal to prove properties of captured MIR for
selected leaf functions. It has been removed from this tree. The sources,
proofs and replay instructions are preserved on branch
`archive/anneal-experiment` at `e0b09d4`. The proofs concern individual
captures that were never rerun together. They make no claim about the
current Rust.

The checks have separate jobs. [Lean](#core-model-checks) proves laws of
mathematical models of the algorithms. Verus proves stated contracts of
selected Rust functions: the
[one-change successor](#verus-proof-of-the-one-change-successor) with its
helpers, and [DST resolution and table lookup](#verus-proof-of-dst-resolution-and-table-lookup).
[Independent reference models, property tests and fuzzers](testing.md) test
the rest of the Rust. CI runs all three, and no proof covers the engine as a
whole.

## Core model checks

Run `mise run proofs`. It installs [Elan](https://github.com/leanprover/elan)
4.5.0 by checksum, and Elan installs the Lean toolchain that
`formal/lean-toolchain` names. Elan does not verify that download against a
recorded checksum. With Elan already on PATH, the task's command is

```sh
cargo test --locked --manifest-path design/Cargo.toml --test proof_audit -- --ignored --nocapture
```

The [Rust audit](../design/proof_audit.rs) compiles 88 core modules and seven generated modules with
Lean 4.35.0 and warnings as errors, replays them with leanchecker and sends
796 core theorems, 2,082 generated theorems and their dependencies through
leanexport to con-ron
in verified mode. It checks each name occurs as a theorem in the export.
Only propext, Classical.choice and Quot.sound are permitted as exported
axioms. Keep top-level `theorem NAME` headers and fully qualified namespaces
for discovery. Both checkers consume definitions supplied by the same toolchain.

Run `cargo test --locked` separately for the Rust implementation.

## From candidate periods to query results

[WeekNumber](../formal/WeekNumber.lean) proves the week-year selection
for every Gregorian date and week start. The year owning a week contains
its fourth day. Signed BYWEEKNO values index the 52 or 53 weeks of that
year. WeekNumber.by_fourth proves equivalence to counting fourth weekdays
from both ends of the owning year. The week differences are multiples
of seven, so truncating signed division gives the same result as floor
division here. Both ranks fit in i8.

The [full-domain comparison](../src/recurrence/rule.rs) checks the Rust
week_numbers helper on all 3,652,059 dates and seven week starts, using
a running year boundary and a search for the fourth weekday. It shares
the Rust leap predicate. Run `cargo test --locked --profile sweep --lib
all_signed_week_numbers -- --ignored`. The separate 400-year comparison
exercises five boundary positions per week start through public queries.

`DateSelection.numbered_reduction` covers YEARLY date selection with
nonempty BYWEEKNO. Preserve the seed weekday and match the January 1
weekday and leap status of the candidate year, plus leap status on both
sides. At most one of three consecutive years can be leap. Years 1–28
cover all four patterns for each weekday, including the no-leap pattern
around a skipped century leap day. `week_transfer` proves that the two
signed ranks are preserved even across week-year boundaries. This
reduction concerns the date predicate, independent of period alignment.

Matching only the current calendar can give a wrong result. January 1
in 2001 and 2018 was Monday in a common year. With Wednesday as WKST,
the first date belongs to week 53 of 2000 and the second to week 52 of
2017. The native test checks this example and all 106 singleton signed
week numbers for all dates in years 1–28 and all seven week starts with
a Monday or matching anchor. It also checks a matching negative week
with explicit weekday or month day. Run `cargo test --locked --lib
numbered_week_selection_over_representatives`. General Rust predicate
equivalence across years and selector lists remains open.

[Candidates](../formal/Candidates.lean) defines periods for all seven
frequencies from a valid local seed, positive interval and validated
selectors. It enumerates civil seconds mathematically. Membership, strict
order, valid dates and signed positioning are checked for finite period
prefixes. This model deliberately ignores product indexing and cost.
The annual_selector_product property independently enumerates dates and
clock combinations before positioning and compares Rust range and next
results. It exercises a subset of selector combinations.

[DateSelection](../formal/DateSelection.lean) proves that signed date lookups,
ordinal weekday probes and inherited DTSTART fields together implement
`Candidates.dates` in the mathematical model for each civil day. Counting
equal weekdays in either direction independently justifies division by seven.
The model assumes explicit zero ordinals have been rejected. The Rust link
remains open for integer conversions, sorted selector construction and the
control flow of `RRule::selects`. Lookup assumes standard membership
and binary search contracts on the appropriate tables.

For rules without BY selectors, [Ranked.plain_date_selection](../formal/Ranked.lean)
reduces the date predicate to four cases. SECONDLY through DAILY accept
the day. WEEKLY requires the same weekday, MONTHLY the same day number
within the month, and YEARLY the same month and day.

[Clipping.scan_contract](../formal/Clipping.lean) lifts agreement with
`DateSelection.test` on supported day indices to equality of the ordered
day lists. `scan_expansion` carries this equality through the clock product
and any finite prefix of periods, preserving all other rule fields.
Agreement of the Rust predicate with the lookup model is a premise.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test reference monthly_intersection_over_gregorian_cycle
```

The public range test covers one multi-value intersection from 2000
through 2399 using Chrono to enumerate months and weekdays. Arbitrary
selector lists and other frequencies remain outside it.

`DateSelection.yearly_contract` proves a counting formula equal to `Candidates.dates` for one BYDAY entry, optional singleton
BYYEARDAY, and either no BYMONTH or a singleton matching the candidate.
The ordinal counts weekdays in the whole year without BYMONTH and in
the original month with it, before intersection with BYYEARDAY.

```sh
cargo test --locked --lib yearly_representative_dates
cargo test --locked --manifest-path design/Cargo.toml --test reference yearly_weekday_scope_over_gregorian_cycle
```

`DateSelection.yearly_reduction` proves that every supported civil date has a representative among 14 years, one per January 1 weekday and leap status, with the same date selection result for YEARLY with explicit BYDAY and no BYWEEKNO. This
includes multi-value selectors. Matching calendars preserve month lengths,
weekday, and counts to both year boundaries. The theorem permits different
anchors because explicit BYDAY suppresses day inheritance in this case.
It concerns the date predicate only. Period alignment, query boundaries
and timezone transitions can still distinguish years.

The Rust test checks day labels, month lengths, weekday and year offsets
against the representative for all 3,652,059 dates and compares two
multi-value rules at each date. This finite comparison cannot establish
that the compiled predicate respects the reduction for all selector lists.
The representative lists in Lean and Rust are matched manually.

The native range test enumerates the first Saturday, last Friday, 53rd
Sunday and 53rd Monday from the end over 400 years, both annually and
within January, February and December.

### Numeric selector tokens

[SelectorToken](../formal/SelectorToken.lean) defines the decimal grammar
of BYMONTH, BYMONTHDAY, BYWEEKNO, the numeric prefix of BYDAY, BYYEARDAY
and BYSETPOS under RFC 5545 §3.3.10. The model accepts a nonzero magnitude
in range, optionally signed except for BYMONTH. Width applies after the
sign. The first four productions allow one or two digits and the last two
allow one to three digits. A missing BYDAY prefix is handled separately.

```sh
cargo test --locked --test periods selector_numeric_grammar
```

Lean proves successful decoding, rejection and the four-byte bound on
accepted tokens. Public parser tests exercise all six parts, including
omitted weekday ordinals, signed zero, padding and malformed lists. They
do not establish that the Rust `number` and `ordinal` functions match the
model.

### Weekday tokens

[WeekdayToken](../formal/WeekdayToken.lean) proves that splitting off
the final two uppercase bytes accepts precisely a weekday name with an
optional signed ordinal under §3.3.10. A stored zero represents only an
omitted ordinal. Every explicit rank has magnitude 1–53. The proof
discharges `DateSelection.validKeys` for any weekday table whose entries
originate in successful decodes, regardless of order or duplication.

```sh
cargo test --locked --lib weekday_name_dispatch
```

Native parser tests exercise all 2,704 ASCII letter pairs, including mixed
case, and check ordinal handling for BYDAY and rejection for WKST. The Rust
decoder, the uppercase conversion and the construction of arbitrary lists
from submitted text remain outside the proof.

### Date and position lists

[SelectorList](../formal/SelectorList.lean) lifts the numeric and weekday
token models to comma-separated ASCII values. A rejection has a first
failed item preceded only by successful items. Success is equivalent to
a nonempty sequence of valid items separated by commas. No valid token
can contain a comma. Assuming sorting and deduplication preserve membership,
the stored values are exactly those spelled in the input. This supplies
the no-explicit-zero premise for weekday selection.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test properties -- date_list_first_error signed_list_positions
```

The public parser tests check error precedence for six list types, including
empty items and malformed values after valid prefixes. A property compares
BYYEARDAY and BYSETPOS over all weekdays against an independent leap-year
day mask for generated signed lists. The model begins after uppercasing,
uses rejection without diagnostic strings and assumes the standard split,
collection and normalization contracts. Rust list construction, dispatch
and diagnostic correspondence remain open.

### Selector normalization

[Normalization](../formal/Normalization.lean) proves that replacing the
eight date and clock lists and BYSETPOS with lists having the same
members preserves the ordered occurrence list for every finite horizon
in the successful-resolution model. The proof keeps frequency, week
start, interval, seed, bound, resolver and explicit dates fixed. It
preserves omission, defaults and complete periods before applying signed
positions, so duplicates cannot consume COUNT or move a position.

```sh
cargo test --locked --lib selector_tables_at_capacity
cargo test --locked --manifest-path design/Cargo.toml --test properties selector_normalization
```

The Rust parser test submits all supported values twice in reverse order,
using a separate rule for ordinal weekdays because they conflict with
BYWEEKNO. The property test shuffles and duplicates all nine lists of a
yearly rule and compares range and next queries with COUNT, RDATE and
EXDATE. Both check source preservation. These checks concern accepted
inputs. Reordering malformed text can change error precedence, and
duplicates can push text over the input limit. The proof assumes correct
token decoding and the standard sort and deduplication contracts. It
does not prove Rust parser correspondence or equal processing costs.

### Date selector lookups

For one civil date, `DateSelection.observed` proves that five emptiness
flags and ten membership answers suffice for any validated list lengths.
There is one month lookup, two signed lookups each for year day, week
and month day, and three weekday probes (plain, forward and backward).
`interchangeable` proves that equal answers at a fixed frequency preserve
the decision for that candidate and seed. Emptiness matters even on a
miss because an omitted list can enable inheritance. The answers must
be recomputed for each date.

```sh
cargo test --locked --lib date_probe_equivalence
```

The native test compares six parsed rules with reduced lists on every date
in years 1–28, keeping one nonmatching entry when a nonempty list misses
every probe. Equivalence of this reduction to the compiled `RRule::selects`
is not proved.

[Denotation](../formal/Denotation.lean) starts with complete periods of
ordered, distinct local ticks after the other BY selectors. Positions
use the full period before clipping at DTSTART. The model applies a
civil UNTIL before resolution or a UTC UNTIL to individual images.
Membership requires a witness with fewer than COUNT earlier nonempty
images, or a resolved inclusion. Exclusions take precedence.

The audit checks that a finite scan produces exactly this set in strict
order and that filtering yields the specified range, least successor or
exhaustion. The proof allows nonmonotonic images and collisions. It assumes
successful resolution and complete period inputs. Establishing a tighter query-specific
horizon, validating the parser mapping, resolving errors, handling budgets
and proving the Rust collector agrees remain separate obligations.

[Resolution](../formal/Resolution.lean) defines independent gap and fold
policies for an isolated transition. It checks literal inverse membership,
the pre-transition offset choice, both error conditions, strict ordering
and the two-hit limit. Given a sequence of relevant nominal candidates,
the first resolution error propagates exactly when the successful prefix
has consumed fewer counts than the quota. For a successful sequence the
result equals the flattened counted groups from Denotation. This leaves
range errors, table lookup and the Rust
implementation open. The [two-transition test](../tests/audit.rs) checks
how a skipped gap and an exclusion affect a subsequent fold error.

[Relevance](../formal/Relevance.lean) checks the conservative error span
for an isolated transition. For supplied query bounds the model preserves
visible hits and COUNT consumption, characterizes when errors propagate
and proves a sufficient suffix cutoff given a maximum offset. The
[overlap regression](../tests/audit.rs) covers both endpoints, the
interior, and page lookahead. Deriving the dynamic cutoff from the Rust
collector and composing it with earlier errors remain open.

[Page](../formal/Page.lean) proves that one lookahead preserves both
page contents and cursor, and resuming from that cursor yields exactly
the nonempty suffix of a strictly ordered result. When the lookahead
is known, future images at or beyond it cannot change the page, even
with duplicates, additions and exclusions. A maximum offset bound also
suppresses later policy errors. These results assume a correct prefix
of already materialized hits. Maintaining that prefix in the Rust loop
and validating offset bounds for each provider remain open.

[Query](../formal/Query.lean) models the final page conversion in
`finish_exact`. Removing just one largest item on overflow and reading
the remaining maximum agrees with taking the requested prefix because
the bounded collector retains at most one lookahead item.
For a fixed rule and upper bound, `drain_iff` and `drain_sound` show
that following cursors with a fixed positive page size returns exactly
the ordered window. A window containing *m* distinct ticks with page
size *n* requires exactly max(1, ⌈*m* / *n*⌉) successful calls. The
first call is required even for an empty result. A smaller call budget
cannot yield a completed traversal. This counts calls, assuming each
succeeds. It gives no bound on per-call work. The
[transition property](../design/properties.rs) checks the count and
contents against independent enumeration for generated gap and overlap
cases with additions and exclusions.

[Audit tests](../tests/audit.rs) exercise concrete successes and distinguish
known emptiness from exhaustion after counted exclusions.

[RankedWindow](../formal/RankedWindow.lean) connects the public range
and resume guards to the ranked UTC page model. The specification filters
the original window by a strict cursor predicate. The implementation model
advances the lower bound by one second. They agree for arbitrary cursors,
including a cursor between hits, and for invalid sizes and reversed ranges.
Cursor rejection takes precedence over size errors. A successful request
for 65,536 items allows 65,537 collector entries. The [native test](../tests/audit.rs)
`ranked_public_window_guards_precede_work` covers conflicting errors,
an empty suffix and lookahead near the last civil second.

`RankedWindow.decoded_sequence` keeps the original range fixed across
public calls on decoded plain UTC rules from SECONDLY through WEEKLY.
For an ordered range, an absent or valid initial cursor and page sizes
from 1 through 65,536, each returned cursor remains in range and advances
past the previous cursor. Budget failures preserve the cursor. A finite
sequence completes exactly when the funded requests cover the remaining
hits, including a funded call for an empty suffix. The concatenated pages
then equal the reference suffix. The native test
`ranked_retry_recomputes_quota_after_explicit_cursor` follows the returned
cursors through repeated failures and size changes for COUNT and UNTIL.
Linking the model to the compiled Rust guards and collector remains open.

[Resolution.fold_successor](../formal/Resolution.lean) proves the
chronological case split for arbitrary integer offsets from the inverse
clock relation.  The
[native test](../tests/audit.rs) checks both exact and insufficient
budgets with parsed SECONDLY rules at four overlap widths.

[Relevance](../formal/Relevance.lean) proves the two counted images
or error for arbitrary offsets, the rejection cutoff at a retained seed,
and the strict successor of an unordered pair.  The
[native test](../tests/audit.rs) uses parsed rules with three interval
lengths and checks both sides of the budget threshold for every policy.

[Denotation](../formal/Denotation.lean) proves UTC and civil membership
for arbitrary finite periods, resolved images and exception sets.
`after_until` proves that the ordered suffix strictly after a cursor
at or beyond UTC UNTIL equals the suffix of explicit additions after
exclusions. A civil bound applies to local labels before projection.
The [midnight test](../tests/audit.rs) checks UTC, floating and DATE
bounds across the same overlap with an inclusion and an exclusion.

For arbitrary finite expansions, `Query.merge_pages` proves that taking
a page of size n and resuming with size m yields the same items and
continuation as a request for n + m, provided the first page has a
cursor and all requests succeed. It makes no equality claim for work
costs. The [fold pagination test](../tests/audit.rs) varies the second
page size with interleaved images, duplicates and exclusions.

The native test `ranked_weekly_inherits_seed_weekday_across_every_week_start`
checks ranked `next` for WEEKLY on all seven week starts, including a
clipped initial week with WKST=TU. The [native regression](../tests/audit.rs)
covers the third hit through parsing and compilation for five fixed
frequencies, two seeds and five COUNT values.

A [native test](../tests/audit.rs) exercises a ranked retry beyond two
billion seconds with parsed rules and the production candidate generator.

The [native matrix](../tests/audit.rs) exercises 2,000 queries with parsed
SECONDLY rules and real collections.

### RRULE part combinations

[RawRule](../formal/RawRule.lean) models byte length and ASCII guards,
uppercasing, semicolon splitting and the first equals sign. The value may
contain further equals signs. Missing separators and empty fields fail
before dispatch. Given any name/value decoder, Lean proves that the
collector agrees with PartScan on the first failing index and category
(token or duplicate) and preserves decoded payloads in order on success.
The 15-token bound applies after the global guards pass. The supplied
decoder, correspondence to Rust string operations and concrete error
messages remain separate obligations. The native rule_part_raw_scan test
compares RRule::parse with expected results constructed before rendering
all 65,536 four-token sequences from 16 valid and malformed spellings.

[RuleDecoder](../formal/RuleDecoder.lean) supplies a concrete decoder
for all 14 names. It uses the selector, weekday, positive integer and
clock grammars. UNTIL retains its basis and uses BasicUTC on the UTC
form, appending a synthetic Z for floating time or midnight and Z for
a date. This permits civil validation without assigning a real zone.
The model retains list order and duplicates until normalization.
Lean checks name lookup in both directions, successful field membership,
numeric list decoding, COUNT and INTERVAL acceptance and the DATE
exception for second 60. It does not establish that Rust dispatch
implements this decoder on arbitrary input.

[ValidatedRule](../formal/ValidatedRule.lean) derives frequency, presence
flags and numbered weekdays from the decoded parts. It checks syntax
before requiring FREQ and applying RuleShape. Lean proves that success
is equivalent to successful decoding with a frequency and an allowed
shape. The resulting tags are distinct and there are at most 13. This
model ends before DTSTART binding and DATE clock erasure.

The audit generates 70 category comparisons from RRule::parse. The first
58 cover every name, all seven frequencies and each UNTIL basis. Twelve
more distinguish missing FREQ, every applicability diagnostic and syntax
errors that take precedence over an incompatible combination. The order
of competing diagnostics is an Occura choice.

Another 30 DecoderCertificate theorems compare all 14 fields for the 25
successful samples and five combined rules. A standalone [Rust observer](../design/decoder_trace.rs)
includes the production parser and calendar sources, with local error and
basis types, to inspect private fields without changing the public API.
The generator also checks source preservation via the public crate.
[DecoderReplay](../formal/DecoderReplay.lean) uses a slot per tag and
canonicalizes lists independently. An omitted weekday ordinal maps to
zero. UNTIL stores the basis and seconds since the start of year 1.
Lean proves lookup for distinct tags and numeric membership preservation.
These finite comparisons trust the observer build, encoding, generator
and native observations. They do not prove general parser equivalence.

[PartScan](../formal/PartScan.lean) models each decoded part as one of
14 tags or a token failure. It proves the first failing index after any
valid prefix. A malformed repeat fails during decoding, while a valid
repeat fails the duplicate check. Acceptance requires a successful scan,
FREQ and an applicable shape. Permutations preserve acceptance for a fixed
decoded shape. If the COUNT and UNTIL flags reflect the tags, accepted
rules contain at most 13 parts.

Before applicability checks, at most 14 decoded parts can pass the
duplicate scan. PartScan proves that truncating any decoded stream after
15 parts preserves its exact scan result. Token 15 may still determine
the error category. This bound does not permit truncating raw text.
Length and ASCII checks inspect the whole input first. The native
rule_part_scan_horizon test exercises both checks at 65,536 and 65,537
bytes, including a non-ASCII suffix after an earlier duplicate.

[Rust tests](../design/properties.rs) check error precedence for all 14
names and compare occurrences and source preservation for shuffled,
lowercase 13-part rules with either bound. Concrete Rust dispatch and Rust
error reasons remain outside the model.

Given prebound FREQ and defaults, PartScan proves that folding distinct
decoded parts writes each supplied payload, retains all absent fields and
FREQ, and yields the same fields for every permutation. Option wrapping
for COUNT and UNTIL is represented by supplying the wrapped payload.

The native yearly_field_assembly test exercises 44,032 real parser inputs
with fixed payloads, every subset of eleven optional fields, no bound or
either bound and each position for FREQ. It checks every stored field or
the lone BYSETPOS error.

Native tests cover real first errors through RRule and Schedule, including
the DATE exception for leap seconds.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test properties rule_part_
cargo test --locked --lib yearly_field_assembly
```

[RuleShape](../formal/RuleShape.lean) proves that the ordered checks
accept exactly the frequency and selector combinations permitted by the
[RFC 5545 §3.3.10 applicability rules](https://www.rfc-editor.org/rfc/rfc5545#section-3.3.10).
It assumes a frequency, unique parts and valid field values. It includes
COUNT versus UNTIL, the ordinal BYDAY restriction and the BYSETPOS
dependency. The first diagnostic among simultaneous violations is an
Occura choice. DATE clock erasure and synchronization occur later.

```sh
cargo test --locked --test periods recur_selector_combinations
```

The [native test](../tests/periods.rs) checks exact diagnostics and source
retention on 21,504 combinations in two part orders. It leaves general
parsing and arbitrary-length Rust weekday scans open.

The same Lean module proves when a fresh rule binds to DTSTART and
that successful DATE clock erasure preserves applicability. The endpoint
predicate compares UTC, floating and date coordinates in their own domains.
For TZID it checks only the endpoint type. Compilation compares the UTC
bound with the first resolved start when one exists.

[BoundRule](../formal/BoundRule.lean) connects this predicate to raw
RRULE bytes and a decoded start. It derives the DATE reader mode and
extracts the UNTIL basis and tick from the validated payload. Lean proves
the acceptance conditions in both directions, retention of the source,
preservation of frequency and applicability, and exact removal of clock
parts for DATE. The output carries the effective parts in source order.
It precedes synchronization and zone resolution.

The decoder audit also generates 16 binding comparisons from
Schedule::parse, each exercised with both property orders. All four
bases use the civil label at the start of 1970. The cases cover equality,
earlier bounds, type mismatches, deferred TZID comparison, DATE clock
erasure and diagnostic precedence. Successful inputs were selected to
match DTSTART. These finite checks compare acceptance or the binding
error and rely on the generator for the decoded start and source mapping.

```sh
cargo test --locked --test periods recur_binding_matrix
```

The native matrix checks diagnostic precedence for 504 inputs and compares
compilation under opposite offsets in 84 cases. Rebinding a previously
erased rule, arbitrary lists, synchronization and general Rust
correspondence through zone resolution remain open.

#### From bound RRULEs to first-period membership

[StartRule](../formal/StartRule.lean) maps the effective parts to
selectors, interval, signed positions and the count or time bound.
Every successful binding determines one input. Supplied values come
from the decoder, the interval is in 1 through 2,147,483,647 and DATE
inputs have empty clock lists. For any nonempty finite horizon the model
accepts the start exactly when binding produces that input and DTSTART
is selected in the first complete local period. This check precedes
resolution, COUNT, UNTIL clipping and explicit additions or exclusions.

The equivalence also holds for the indexed period given a nonnegative
seed, membership-preserving selector and position normalization and
sorted, unique, in-range clock lists. These contracts and general Rust
correspondence remain open. The model assumes a decoded start. The
[native matrix](../design/properties.rs) checks 4,410 weekly inputs over
all WKST and start weekdays, DATE and two UTC hours, duplicated selectors
and positions ±1 through ±15, including out-of-range positions.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test properties weekly_start_positions
```

#### Parsed rules and finite evaluation

[ParsedEvaluation](../formal/ParsedEvaluation.lean) derives the three
clock ranges from successful decoding and DATE erasure. Enumeration of
the finite clock domains gives sorted unique axes with the original
membership. For every nonnegative start and successful preparation,
indexed expansion equals the civil-second reference for every finite
number of periods, preserving signed positions, bounds and set operations.

For a synchronized rule and a seed in the supported era, expansion at or
beyond the frequency-specific [civil horizon](../formal/Horizon.lean)
gives a stable result. The model proves strict ordering, matches, strict
next or exhaustion and page equality at that horizon. This mathematical
bound can be impractical to scan. The context supplies successful local
resolution and already resolved additions and exclusions. The theorem
does not establish zone lookup, error or budget behavior, shorter search
horizons or correspondence to compiled Rust.

The native test checks six equivalent COUNT and inclusive UNTIL cutoffs
with duplicate clocks, signed BYSETPOS, exclusions and additions outside
the rule bound. It compares point queries and resumed pages of sizes 1–3
with explicit expected instants.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test properties parsed_position_queries
```

#### Prepared products and work budgets

[PreparedVisits](../formal/PreparedVisits.lean) connects product preparation
and signed position lookup to the budgeted evaluator. For parsed rules
with a nonnegative seed it allows any supplied sequence of period indices,
including a suffix after seeking. The prepared iterator and the civil
reference produce identical visits, including the start guard of each
period. This preserves charges for empty periods, candidates before DTSTART
and first candidates beyond the cutoff. Replacing the iterator preserves
the result at every budget under the same observer, quota and explicit
dates, including errors.

For each supplied period the number of charges is at most 31,622,400
(366 × 24 × 60 × 60). An explicit BYSETPOS list further bounds it by
the number of requested positions. One additional unit per preloaded
instant suffices. This bounds logical charges. It does not bound CPU
time for constructing a product or prove that a given search horizon
is sufficient. A funded query can still return a resolution error.

The theorem assumes position normalization preserves membership, and
rank sorting returns a strictly increasing list with the same members.
Rust code generation, calendar selection and the actual search remain
separate correspondence obligations. The [monthly property](../design/properties.rs)
checks the native threshold and returned page against independent month
lengths and forward and backward day ranks. It includes short months,
duplicate selector values and positions before the January 31 seed.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test properties positioned_month_work
```

#### Parsed rules and zoned queries

[ParsedZone](../formal/ParsedZone.lean) connects a synchronized RRULE
to compilation, policy resolution, seeking and budgeted queries. It
derives the positive interval and civil UNTIL bound from the parser.
The normalized plan has the same reference set as the parsed input
with explicit dates projected under the supplied policies. Lean proves
existence of a least sufficient period count for each upper endpoint.
At any sufficient stop the model covers compilation errors, short work
budgets, observable resolution errors, matches, strict next or exhaustion
and sequences of page requests including retries and size changes.

The theorem assumes a decoded in-domain start, local additions and
exclusions in the same basis, an accepted transition table appropriate
to that basis and a correct partition index. It does not verify TZID
selection, external data, parsing of schedule properties, or correspondence
between the modeled traversal and Rust work charges. The separate UTC
fixed-grid rank optimization and explicit-only schedules are outside it.

The native overlap test checks COUNT versus inclusive UTC UNTIL, both
images of each repeated label, an excluded addition, and retries with
page sizes one through three.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test properties parsed_overlap_retry
```

### Explicit zoned dates without a rule

[ZonedExplicit](../formal/ZonedExplicit.lean) starts with local EXDATE,
RDATE and optional DTSTART labels. For every accepted zone table and
correct partition index, compilation returns the first projection error
in that order or the sorted set of included instants minus the excluded
instants. The result covers all modeled gap and overlap policies. The
optional start also permits a globally empty input at the model layer.
The text parser requires DTSTART for nonempty fragments.

On success, `successor` characterizes the unique next outcome, including
KnownEmpty after complete cancellation and Exhausted after the last hit.
`membership` proves a miss costs no work and a hit costs one unit.
`pages` proves exact reconstruction when the request sequence has enough
funded capacity, accounting for lookahead and retries.

The [native matrix](../tests/audit.rs) combines a gap start and a duplicated
fold addition with all four exclusion choices and 25 policy pairs. It
checks error precedence, strict next, membership and one-item pagination
with exact and insufficient budgets. These 100 cases exercise the public
Rust API. The general theorems concern the model.

[ExplicitReplay](../formal/ExplicitReplay.lean) checks 100 recorded Rust
compilations on a two-transition table with validated partition indices.
The source has a gap start and a duplicated fold addition. Four exclusion
lists are crossed with all 25 policy pairs. For 36 rejected compilations
Lean checks the exact first error. For the 64 successful ones it checks
the complete sequence of 12 paired successor and membership observations
per plan, including zero work, cancellation and exhaustion. The proof
relates each recorded result to the local-label specification above.
The generator also requests a full page for each successful compilation
and rejects a remaining cursor. Lean checks that the recorded items are
strictly increasing, contain every included image surviving exclusion,
and contain no other instants. This witness avoids reducing the library
sort during replay.
The [generator](../design/proof_audit.rs), fixture encoding, timestamp
conversion and execution are trusted. This replay does not verify the
Rust compiler or establish universal implementation correspondence.

### Explicit UTC dates without a rule

For arbitrary finite lists of resolved inclusions and exclusions,
[Occurrences](../formal/Occurrences.lean) proves that strict next has
exactly one outcome. Global cancellation yields KnownEmpty. A nonempty
set with no future instant yields Exhausted. Otherwise one unit of work
suffices to return the least eligible instant and zero yields a budget
error. These work costs concern queries after compilation. The proof
uses the set difference of inclusions and exclusions (RFC 5545 §3.8.5.1).
The four outcomes and their costs are Occura API choices.

`pair_exact` specializes this result to two inclusions and one exclusion.
It proves the minimum/maximum formula against the full materialized set, including duplicates and cancellation.

The [native audit](../tests/audit.rs) parses all combinations of one
DTSTART, one RDATE, one EXDATE and a cursor drawn from the civil endpoints
and Unix epoch at three budgets, using the real collections.

### Explicit dates at a repeated time

[Resolution.literal_explicit](../formal/Resolution.lean) connects arbitrary
finite inclusion and exclusion lists to the strict next specification
under the literal clock policy for one isolated transition. A UTC tick
survives exactly when its clock label belongs to the inclusions and
is absent from the exclusions. This uses mathematical integers. Rust
requires all projected instants to fit in the civil domain.

This equivalence depends on the policy. A shift across a gap can map
two different labels to the same UTC instant. In the [native test](../tests/audit.rs)
the excluded 02:30 cancels 03:30 after a one-hour forward shift.
The literal policy skips the missing time and keeps 03:30.

`repeated_exact` treats an input that repeats DTSTART in RDATE, with EXDATE
anywhere inside the same overlap. Compilation must remove both images for
an equal EXDATE. Otherwise the strict cursor can select either image or
exhaust the set. A visible image costs one work unit. This is a theorem
about the model.

### Explicit dates across transition tables

[ZoneTable.lookup_project](../formal/ZoneTable.lean) proves that the
predecessor offset and the first transition after the one-day search
key give the recursive projection for every gap and overlap policy.
It assumes the standard partition contract. The constructor theorems
supply monotonicity on accepted tables.

For literal-clock resolution, `images_exact` connects that lookup to
the full piecewise UTC clock for any accepted table. `compile_failure`
characterizes out-of-range errors before cancellation. An instant
outside the civil domain mapping to any included or excluded label
is necessary and sufficient for failure in this model. On success,
`explicit_query` derives global emptiness, exhaustion, the work threshold
and the least strict successor from the civil clock predicate. These
results apply to finite explicit lists without an RRULE and assume
matching zone identity. They do not cover the IANA adapter, input
parsing, allocation failure or general Rust correspondence.

The [native test](../tests/audit.rs) walks UTC seconds across three
changes and compares all 1,728 combinations of DTSTART, RDATE and
EXDATE drawn from twelve boundary labels. It checks the complete
range and strict successors at the start and each emitted instant.
Six civil endpoint cases include an invalid exclusion and cancellation
of an invalid start. The Rust mapping check below covers the partition
interface separately.

### Shifted labels that coincide

[ZonedPages.gap_collision](../formal/ZonedPages.lean) starts inside a
forward jump from offset zero to d seconds. The secondly rule has
INTERVAL=d. With the pre-transition interpretation, the first label x
and its successor x+d both map to instant x. They spend two units of
COUNT before deduplication. With COUNT two and no exclusions, a one-item page ends at x.
With COUNT three and no exclusions it has a cursor and resuming yields x+d.
An arbitrary exclusion list can remove either or both instants. The
cursor appears only when both survive on the first call. Excluding x
removes both copies without restoring quota. Either call
requires exactly COUNT visits. The proof derives the three slots from
the period grid for any representable window [x, x+3d+1) and any
expansion containing at least three periods.

`compiled_collision` derives the exclusion list from civil labels through
zone lookup and checks DTSTART before running `gap_collision`. It assumes
a correct partition index for the single transition and no RDATEs.
For any list of in-domain EXDATE labels, x is hidden exactly when the
list contains x or x+d. Only x+2d can suppress the next result x+d.
The proof uses list membership, so duplicates have no effect on visibility.

[CollisionReplay](../formal/CollisionReplay.lean) proves the partition
index for a single transition and connects recorded answers to
`compiled_collision`. The [Rust audit](../design/proof_audit.rs) records
288 public API calls on 48 parsed TZID schedules. The four (jump, clock)
pairs in seconds are (1, 0), (1800, 899), (3600, 3599) and (86399, 86398).
Each uses COUNT two or three and six exclusion lists, including both
local labels of the shared instant. The audit queries first and resumed
pages at one unit short, exact cost and maximum work. Each generated
theorem requires successful exclusion compilation and agreement on the
budget outcome or full item list and cursor for any modeled expansion
containing at least three periods. An unexpected Rust error aborts the
audit. The source encoding, timestamp conversion, trace generator and
execution remain trusted. These are finite native observations.

The [native regression](../tests/audit.rs) also parses
TZID inputs and checks strict successor and membership at five jump sizes.
A one-hour jump fixture exercises all four exclusion combinations through
the parser, zone compiler and both page operations, including duplicate
images and unrelated exclusions.

### Skipped daily labels and pagination

[ZonedPages.daily_slots](../formal/ZonedPages.lean) derives the daily
period starts and inherited clock readings for any representable prefix
of a plain daily expansion. `daily_gap` uses the first three days. The
offset rises from zero by d seconds at the second midnight, with
0 < d < 86,400. The clock reading k is in [0, d). The gap policy skips
the second label. When COUNT is two, the first page has a cursor and
resuming after the seed returns the third day's instant, exactly
172,800 − d seconds after the seed. Both calls require three visits.
COUNT one stops after the first visit even on resume, where the seed
is outside the window. The proof allows any remaining expansion suffix.

[Native tests](../tests/audit.rs) cover parsed TZID schedules,
the first and last missing seconds and interior values, with `next`
and `matches` checks as well as first and resumed pages.

### Repeated labels and daily page costs

[ZonedPages.pair_page](../formal/ZonedPages.lean) derives a one-item page
and cursor for a midnight offset change from d seconds to zero. The selected
clock reading k satisfies 0 ≤ k < d < 86,400. Both inverses are emitted.
The earlier instant has a cursor even with COUNT one. Resuming after that
instant returns the later one. It has a cursor exactly when COUNT is two,
because only one nominal label has consumed quota.

The first page costs one visit except when COUNT is two and k + d > 86,400.
In that case the next midnight passes the period guard and costs one more
visit before its selected clock reading fails the cutoff. Equality stops
before the extra debit. Resuming after the earlier instant costs one visit
for COUNT one and two visits for COUNT two. The proof admits any suffix
after the first two daily periods. `daily_prefix` derives the period starts
and candidate ticks from the selector model. `daily_fold` composes this
with the page result for any expansion of at least two days.

[Native tests](../tests/audit.rs)
start from parsed TZID schedules, use real collections and check the
following day as well as the exact midnight guard boundary.

### Zoned pages and error precedence

[ZonedPages.sequence](../formal/ZonedPages.lean) compares every event of a
finite sequence of page requests with a reference that slices the full
ordered result. It covers COUNT, UTC UNTIL, civil UNTIL and unbounded rules
with all modeled selectors and gap/overlap policy pairs. Each request can
change page size and work. Budget exhaustion keeps the same lower bound.
The first funded resolution error ends the sequence. Successful pages
advance only at the returned cursor. An empty window bypasses the scan.

The model assumes a validated API request, a fixed compiled plan, resolved
explicit dates, an accepted transition table, correct transition lookup
and a finite expansion. The reference uses the model's charged trace for
the threshold and the full-history search for error visibility. The
denotation is consulted for page contents only on success. This theorem
does not establish that a particular expansion horizon suffices or that
the Rust implementation satisfies all these assumptions.

[ZonedCompile.compiled_pages](../formal/ZonedCompile.lean) starts one
step earlier for a parsed rule with local RDATE and EXDATE lists. For
any accepted transition table with a correct partition index, indexed
lookup agrees with a sequential scan under all modeled policy pairs.
The model checks EXDATEs, then RDATEs, then DTSTART, preserving the first
projection or civil-range failure. For UTC UNTIL it compares the first
start image, when present, with the inclusive end. A compilation failure
precedes every query. On success, deduplicating the explicit sets and
removing excluded additions before evaluation preserves the ordered
denotation. The sequence theorem then applies to the resulting plan.

The input assumes validated syntax, selector combinations, DTSTART
synchronization and time bases. The theorem inherits the finite expansion
and query assumptions above. It does not cover schedules without a rule.
A [native test](../tests/audit.rs) swaps a gap and overlap between EXDATE
and duplicated RDATE across two transitions and all 25 policy pairs. It
checks compilation error precedence or every item and cursor. General
correspondence to Rust compilation remains open.

[ZonedHorizon.pages](../formal/ZonedHorizon.lean) gives a sufficient
expansion length for the whole sequence, including compilation failures.
Keep periods up to, but excluding, the first clipped period start at or
after the earlier of the civil domain end and the exclusive UTC window
end plus the zone's maximum offset. This conservative threshold ignores
any earlier UNTIL. It is independent of the cursor, page size and budget.
`sufficient` proves such a stop exists within the civil period count.
`stable` proves equality of the complete fetch functions for any expansion
reaching that stop and the full civil expansion. This includes the work
and error behavior of empty periods after seeking. The theorem assumes
a civil UNTIL lies before the domain end, when present.

The [native boundary test](../tests/audit.rs) uses a future offset jump,
a 28-year stride and a single RDATE. After the first page, the client
changes page size and retries. At cutoff equality the resumed page ends
with the addition. Moving the endpoint one second later requires one
more visit and exposes a rejected gap once funded. It covers all seven
frequencies with COUNT, UTC UNTIL and no bound.

[ZonedPoints](../formal/ZonedPoints.lean) applies the same horizon to
rule-backed strict successor and membership. Both operations use a
collector of capacity one. In the model this is the internal traversal
with zero additional items. Public page sizes still have to be positive.
The contract reports a compilation failure first. Otherwise the full
traversal determines budget exhaustion or the first observable error.
For a successful query, `membership` proves the boolean exactly matches
the denotation at the requested second. `successor` proves minimality
or exhaustion in the representable civil domain. Restricting the result
to this domain matters because a projected label may fall outside it.
The separate known-empty branch for explicit-only schedules is excluded.

The native fixture above checks that an earlier RDATE lets `next`
succeed before the gap. Advancing the cursor past the RDATE exposes the
gap once funded. It also probes membership immediately before and at the
gap's backward edge and checks exhaustion at the last civil second.
These examples use the real Rust collector. The general proofs concern
the model and inherit its zone index and input assumptions.

`reject_fields` derives a concrete boundary case from three supplied daily
labels under COUNT three. The third is the first label in a gap or fold.
Both policies reject. A one-item first page requires two visits and stops
before the transition. Larger first pages and resumes after the first
tick require three visits to report the error. With less work the caller
gets a budget error. [Parsed tests](../tests/audit.rs) also exercise retries inside
the affected interval for all four rule bounds.

### Pagination after a ranked seek

[ParsedRank](../formal/ParsedRank.lean) connects the ranked page contract
to the full civil-era reference for accepted UTC RRULE bytes. It compares
both horizons at a common extension and derives the permitted end types
from binding. The model assumes a valid seed, fixed frequency, supplied
UTC additions and exclusions, and a successful eight-list check on the
prepared selectors. `plain_exact` proves that membership-preserving
normalization preserves this check. `position_guard` derives the RFC 5545
§3.3.10 requirement for another BY part from decoded lists and validation
for every start type, including DATE after clock erasure. Consequently
`no_positions` discharges the previously assumed absence of BYSETPOS.
The [duplicate selector test](../tests/periods.rs) covers each of the
eight lists as the sole companion to BYSETPOS across all four start types.
The Rust dispatch predicate and projection of explicit dates into those
inputs remain separate implementation obligations. The native test
`ranked_retry_recomputes_quota_after_explicit_cursor` retries from an
off-grid RDATE with a changed page size across all five frequencies.

[RankedDates](../formal/RankedDates.lean) starts with unfolded UTC property
values after parameter and basis checks. It splits repeated RDATE and
EXDATE values on commas and relates successful decoding to each original
UTC spelling. For a ranked rule, the reference retains the decoded lists
with duplicates. The traversal uses distinct ordered additions after
removing exclusions. The proof covers equality of results, the preload
prefix, the work threshold and reconstruction across retries. It leaves
property framing, failure diagnostics and compiled Rust correspondence
open. The [native test](../tests/audit.rs)
`ranked_utc_preload_debits_only_surviving_prefix` uses repeated lines,
case variants and a cancelled addition. Its four single-item pages cost
4, 4, 2 and 1 units. The second page pays for both a preloaded date and
a generated visit to the same instant.

[RankedPoints](../formal/RankedPoints.lean) proves the UTC reference stays
inside years 1 through 9999 for all seven frequencies when additions are
in range. Successful UTC date decoding supplies this premise. For the
five fixed frequencies with no selectors, `decoded_points` then connects
capacity-one ranked collection to membership and the least strict successor
or exhaustion over the entire reference. Each operation has its own work
threshold. The zero-size internal request means a collector capacity of
one. Public page sizes still have to be positive.

`final_second` proves the empty suffix after 9999-12-31 23:59:59 UTC
costs zero. The [Rust regression](../tests/audit.rs)
`ranked_points_with_duplicate_final_second` checks this case and the exact
budget for matching or finding that instant when duplicated in RDATE,
with and without EXDATE. A surviving addition fills the collector.
SECONDLY stops at the cutoff before a rule visit. Wider periods start
earlier and still cost a debit. General Rust correspondence remains open.

[Pagination.grid_pages](../formal/Pagination.lean) applies the retry and
reconstruction theorem to plain UTC SECONDLY through WEEKLY with a positive
interval. Each call seeks to the current lower bound and deducts the
skipped rank from COUNT or the machine quota. The proof covers COUNT,
inclusive UTC UNTIL and open-ended rules through the civil horizon.
It uses the rule stop only for generated hits. Preloading uses the query
end, so RDATE values past UNTIL can still supply the next page. Empty
windows cost zero. The result assumes valid API parameters and identity
resolution. It does not apply to filtered rules or zoned schedules.

`suffix_result` and `suffix_page` derive the exact budget threshold,
items and cursor for a unit SECONDLY window beginning at the inclusive
last rule hit with one later addition inside the window. The first page
costs two units. A size-one page has a cursor at the last rule hit.
Resuming after that tick costs one unit and returns just the addition.

[RankedWindow.suffix_retry](../formal/RankedWindow.lean) proves the three
public responses together for any such window and legal retry size.
The [audit](../design/proof_audit.rs) parses and compiles four UTC schedules,
then records the native first page, zero-work resume and funded retry for
sizes 1, 2 and 65,536. Each of the 12 generated theorems instantiates
the general result with the observed items, cursors and budget error.
This checks concrete executions through the native collections. It trusts
the Rust driver to construct the inputs and report the replies faithfully.

[Native tests](../tests/audit.rs) exercise the parser,
actual product, collections and compilation for all five frequencies,
an interval of three, a distant start and equivalent COUNT and UNTIL
rules. Correspondence for arbitrary Rust grids remains open.

### Counted UTC membership and pagination

[Filtered.utc_counted](../formal/Filtered.lean) composes explicit-date
preloading, quota, work accounting and collection for any modeled selectors,
positive stride, finite expansion length, COUNT and identity resolution.
It starts from the first period. Its cost applies to that traversal.
Optimized seeking needs its own argument for the skipped prefix.

`utc_point` proves membership against the denotation at any tick on success
and gives the exact threshold for budget failure. `utc_page` proves the
same threshold law for a page with one lookahead. A returned cursor leaves
exactly the nonempty suffix after the requested page, even with exclusions
and duplicate additions. These results assume the query parameters have
already passed validation. They concern a finite expansion and make no
claim that a particular horizon is sufficient for an arbitrary rule.

[Pagination.counted_utc](../formal/Pagination.lean) composes the counted
UTC traversal with the page conversion used by the Rust algorithm. For a
finite sequence of requests with positive page sizes, it proves completion
exactly when the funded calls cover the remaining hits. The model computes
each threshold from explicit-date preloading and the current visit trace.
A failed call consumes a request and keeps the same lower bound. A retry
can change both size and work. A completed sequence reconstructs the exact
ordered result. Even an empty result requires a successful call. The
empty-window fast path charges zero. When every call has enough work at
every cursor, `funded` reduces the criterion to a nonempty request list
with sufficient total page capacity.

The client in this proof retries only budget errors. It assumes valid API
arguments, a fixed upper bound and an unchanged schedule. The proof covers
finite counted UTC expansions from the first period. The [native retry
test](../tests/audit.rs) checks two frequencies with duplicate additions,
an exclusion, changing page sizes up to 65,536 and repeated failures
just below the predicted threshold. The general Rust collector and
arbitrary client code remain outside this proof.

`Pagination.explicit_pages` extends reconstruction to arbitrary resolved
inclusions and exclusions without an RRULE. It charges for distinct
surviving dates in the window up to the lookahead cap. The
`explicit_retry` theorem specializes to two dates a < b, window [a, b+1)
and four requests with work budgets 1, 2, 0, 1. The first and third
requests exhaust their budgets. The second returns a and its cursor.
The last returns b with no continuation.

Native tests use the parser and standard collections at civil and Unix
boundaries, with and without the EXDATE.

The [native page test](../tests/audit.rs) checks one-item pages and every
returned cursor for the filtered SECONDLY and MINUTELY fixtures below.
Each call must succeed at its predicted cost and fail one unit below it,
including on resume. Full Rust pagination correspondence remains open.

For page size one, the window [1, 4) and resume after second two,
`Filtered.page_work` derives the two-hit collector from the same
first-hit table used for strict next. The resume lower bound is three.
The oracle treats second two as excluded in that case. The actual
schedule is unchanged and earlier candidates still consume COUNT.
`page_fields` derives the items and cursor, and `filtered_page` connects
them to the full denotation, exact budget threshold and cursor suffix.
Only a surviving second two followed by the addition at three yields a
cursor. The proof requires one MINUTELY period or three SECONDLY periods,
enough to exhaust both possible counts.

The [proof audit](../design/proof_audit.rs) also records 192 native page
observations from the public Rust API. It parses the unsorted selector
BYSECOND=2,0, validates and compiles 16 UTC schedules, then calls
`between` and `resume` with work budgets zero through four and
`usize::MAX`. These calls use production date conversion, selection and
collections. For every call Lean checks the observed budget error or the
entire item list and cursor by reduction against `Filtered.pageOracle`.
`Filtered.filtered_page` relates that oracle to the recurrence denotation.
Unexpected Rust errors fail generation. A modeled failure cannot match a
budget error or a successful page.

The Rust generator, input translation, conversion to seconds relative to
the seed, and fidelity of the recorded execution are trusted. Each proof
certifies one recorded result. It gives no universal guarantee about the
parser or compiled executable.

### DTSTART inside the first minute

[OffsetSeed](../formal/OffsetSeed.lean) proves an exact point-query cost
for UTC MINUTELY with DTSTART at second two of day zero, BYSECOND=0,2
and COUNT=1. With or without BYSETPOS=-1, second two is the only member
for every expansion covering the first minute. Without the position,
second zero precedes DTSTART and costs one visit without consuming COUNT.
Testing second two or later costs a second visit. With the position,
only second two is selected. Even a query before it costs one visit
because the minute starts before the query's exclusive upper bound.

```sh
cargo test --locked --features recurrence --test audit first_minute_position
```

The [native test](../tests/audit.rs) checks parsed schedules with the real
calendar and sets at and one below the threshold for each second of
minute zero. 

The [proof audit](../design/proof_audit.rs) records 480 public Rust
`matches` results for both parsed schedules, every second in the first
minute and work budgets 0, 1, 2 and `usize::MAX`. Lean checks eight
ordered lists against `OffsetSeed.point`. The theorem `public_result`
derives that prediction from the budgeted model for any nonempty
expansion horizon. The native run trusts the input mapping and capture
code. It does not prove the parser or compiler correct for other inputs.

### Filtered UTC seconds

The results below concern a structured SECONDLY or MINUTELY rule at the
first civil second, interval one, BYSECOND 0 and 2, COUNT one or two.
EXDATE at second two and RDATE at second three vary independently.

The [native matrix](../tests/audit.rs) compares parsed schedules using the real
date converter and BTreeSet with all 80 certified cases and the maximum
work budget. A separate test parses unsorted selectors and
checks the exact budget and one unit less. It also compares a MINUTELY
expansion with the same candidate set, which saves one visit for COUNT
two.

[Filtered.denotation](../formal/Filtered.lean) derives the candidate
periods directly from BYSECOND and proves the result and exact work
threshold with at least three SECONDLY periods or one MINUTELY period. The seed
precedes the query window. For SECONDLY the next period is empty and the third
contains second two. `Filtered.work_difference` proves that for COUNT two,
adding one unit to the SECONDLY budget gives the same outcome as MINUTELY
for every budget. COUNT exhaustion makes the remaining suffix
irrelevant, even when EXDATE removes the second occurrence.

The [proof audit](../design/proof_audit.rs) evaluates a
[Rust oracle](../src/recurrence/filtered_oracle.rs).
It generates 80 Lean theorems covering both frequencies, two counts, both inclusion and
exclusion choices, and five work classes. Only the oracle input is
capped at four. Lean checks the last class for every budget of four or
more. The Rust generator, interpretation of result variants and execution of the oracle remain trusted.
Parsing and general selector combinations remain open.

For membership at second two, `Filtered.matches_second` relates the
same oracle to `Denotation.denotes` and the exact work threshold. The
window is [2, 3), so RDATE at second three costs nothing even when present
in the plan. The seed still consumes COUNT. Native checks use both addition choices in the parsed source.

`Filtered.synchronized` and `Filtered.minute_synchronized` prove that only starts at seconds zero and two
match this rule in the first minute. Occura rejects unsynchronized starts
under its [RFC profile](rfc5545.md). The native parser test covers all
60 seconds with both counts, two exclusion choices and three addition
choices, including an explicit addition at the proposed start.

### Floating SECONDLY from compilation to next

[BudgetQuery.civil_oracle](../formal/BudgetQuery.lean) derives the
decision table from the budgeted loop and an isolated transition.
[Ranked.floating_query](../formal/Ranked.lean) supplies its inputs from
a plain floating SECONDLY rule with unit interval. It proves the zone
table is accepted, establishes the partition lookup contract, resolves
the seed and explicit addition, and derives the seek index and period
stream. The first candidate equals the query lower bound. Each later
period starts strictly after that label, so neither choice of UNTIL
allows a second visit. The query starts one second after the cursor.

`Ranked.floating_denotation` connects the same decision table to full
expansion through the civil horizon, with the exact work threshold and
first observable error. The Lean results allow either direction between
zero offset and a positive offset below one day. The seed precedes the
transition by at least one second and is at least one offset width from
the start of the era. The query lower bound lies inside the affected
interval and two widths after the transition must still fit in the era.
There is one addition and no exclusion.

The [Rust audit](../design/proof_audit.rs) calls a [Rust oracle](../src/recurrence/civil_oracle.rs). It writes `design/target/proofs/CivilCertificate.lean`
and checks five policy pairs and 120 decision cases against `civilMode`
and `civilOracle`. The cases cover both transition directions, both
inclusion choices, five modes, equality or inequality with the transition
instant, and zero, one or at least two work units. Only the oracle input
is capped at two. The collector receives the full symbolic budget. Lean
checks the last class for every budget of two or more, with symbolic
transition times, widths and local labels.

This finite check relies on the Rust generator, the translation of enum
variants and timestamps, and execution of the oracle in the host build. The proof audit runs in CI.
Parsing, general transitions and a composed Rust execution proof remain
open. The [native test](../tests/audit.rs)
parses each case, uses the real set and calendar, and compares 72,000
queries with an independent
clock inversion at the exact budget and one unit below it.

### Collector model

[Collector](../formal/Collector.lean) proves the bounded insertion
algorithm yields the same page and continuation as full materialization.
Every discarded tick has at least the capacity in distinct earlier
witnesses. Subsequent insertions preserve those witnesses in the full
set. The proof assumes fixed exclusions, an initial set of additions and
a stream already restricted to eligible hits. The bounded_transition_collector
property checks public Rust pages against an independent inverse-clock
enumeration with random additions and exclusions. Rust correspondence,
work charging and production of that stream remain open.

[Query](../formal/Query.lean) connects the grouped scan to bounded collection.
For any predicate, observing hits after COUNT and filtering additions
yields the same sorted result as filtering the complete recurrence set.
The model checks strict next or exhaustion, exact membership, half-open
pages and continuation from a returned cursor. The Rust property compares
all four operations with full inverse-clock enumeration across a single
gap or overlap under LITERAL_CLOCK. Successful finite resolution is still
assumed. Query errors, work limits and correspondence remain separate.

[Work](../formal/Work.lean) models a finite trace of charges, including
empty periods and one charge for each distinct eligible addition read.
The model proves the threshold for a first policy failure, stability
under increased budget for a fixed trace, and absence of partial results
on insufficient work. Given successful batches flattening to the full
filtered grouped scan, the budgeted result agrees with Query at the exact
threshold and above. Producing these traces from the Rust loop, including
its early cutoff, and bounding the cost of each charge remain open.

[Debit](../formal/Debit.lean) constructs the charge trace for the recurrence
loop from supplied period slots, remaining quota and the retained set after
additions. It recomputes the cutoff from that set, shares the first candidate
charge with the period visit and stops at the first observed policy failure.
`replay` connects this trace to the budgeted loop. `threshold` proves that
work below its length is exactly the budget error case. `stable` preserves
both completed answers and policy failures under additional work. The
observer supplies relevance, hits and COUNT consumption. General failure composition,
Rust trace extraction and observer correspondence remain open.

[CollectorLoop](../formal/CollectorLoop.lean) models the outer period
loop and inner product loop separately. For any finite list of periods
and products, `flatten` proves that counting consumed labels upward and
breaking either loop gives the same outcome as the flat debit sequence
with a remaining quota. A period costs one unit even when empty or when
its first candidate is beyond the cutoff. Later candidates check the
cutoff before charging. The [native test](../tests/audit.rs)
`cutoff_charges_a_new_period_but_skips_a_late_additional_candidate`
compares hourly and daily rules with the same two hits at this boundary.

`execute_exact` connects the nested loops to prepared calendar products
on the general path. `budget_exact` gives the work threshold for nonempty
windows and `parsed_sequence` carries the result through public retries.
These proofs use mathematical counters and share the modeled observer,
cutoff, preload inputs and set insertion. They do not establish that the
compiled Rust loops implement those operations or that machine counters
cannot overflow.

[CollectorCounters](../formal/CollectorCounters.lean) checks the general
path's consumed-label counter and remaining work. It derives the COUNT
range of 1 through 2,147,483,647 from accepted RRULE bytes and the
unlimited sentinel from traversal construction. The checked model rejects
an increment past the signed 64-bit maximum and distinguishes an invalid
counter from a normal budget failure. Each attempted debit at zero work
returns the latter, including during explicit-date preload.

`safe` proves agreement with the general calendar traversal for every
representable initial work budget, parameterized by the platform maximum.
The [Rust regression](../tests/audit.rs)
`maximum_count_and_work_on_filtered_candidates` exercises both maximum
COUNT and an unbounded rule with an exclusion and addition. These results
leave compiled arithmetic correspondence, period and product indices,
and the separate ranked initialization outside this counter proof.

[RankedCounters](../formal/RankedCounters.lean) handles plain fixed UTC
rules. For an inclusive lower bound from zero through the civil horizon,
the initial consumed count is the seek rank, at most 315,537,897,600.
It can exceed COUNT. The checked nested loops compare the rank directly
with the limit and agree with the model that subtracts rank from quota
with saturation at zero. Each ranked slot supplies a singleton or empty
period. The proof assumes this slot construction and the modeled grid.

`parsed` connects the checked result to the parsed reference and its
work threshold. `past_count` proves that at or beyond COUNT only the
preloaded dates consume work. The [native test](../tests/audit.rs)
`ranked_seek_beyond_maximum_count_charges_only_surviving_additions`
checks SECONDLY and MINUTELY at the final counted hit, rank 2,147,483,647
and rank 2³² with duplicate and excluded additions. Correspondence to
the compiled collector and its product iteration remains open.

For resolved explicit dates, `extras_exact` proves that compiling a distinct
set with exclusions before restricting its range gives the same capped
initial values as filtering the submitted dates first. `full_threshold`
adds one debit per retained date to the dynamic trace length. Given a
first observed fault, `full_failure` proves exactly when the budget masks
it. The model assumes ascending range iteration and successful compilation.
The end of the explicit date range may exceed the rule’s UNTIL.

[FirstError](../formal/FirstError.lean) searches the supplied slots without
a work limit, retaining all previous hits and recomputing the cutoff by
rank after exclusions and deduplication. For a positive cap, `query_failure`
proves that the bounded collector reports a specific observer error if and
only if this search finds it and work covers the capped additions and
every slot through that failure. `fault_budget` proves that smaller budgets
return budget exhaustion without exposing a partial page. The
[lookahead test](../tests/audit.rs) checks how COUNT and page size affect
the first visible gap. The proof includes empty visits, skipped
hits, exhausted quota and a changing cutoff. The reference and collector
share the observer and the slot stream. Deriving both from Rust remains open.

For a fixed context, `tightening` proves the retained cutoff never
increases as batches arrive, even when a later local candidate supplies
an earlier instant. In `prune_trace` and `prune_loop`, if the first omitted
slot's guard minus the maximum offset reaches the initial cutoff, dropping
that suffix preserves the entire charged trace and the outcome for every
budget. The guard belongs to the period for its first candidate. Using
that candidate's own tick could incorrectly skip a debit.
`learned_cutoff` also permits the decision after a successful prefix
tightens the bound, even with no work left. These statements concern
the model's stopping rule. They assume the supplied offset bound and
slot construction are appropriate for the query. The
[gap test](../tests/audit.rs) exercises equality after a displacement,
then resumes with a larger cutoff that exposes the error on the fifth debit.

[BudgetQuery](../formal/BudgetQuery.lean) connects Debit to Streaming.
For a finite expansion starting at period zero, `expanded` generates
visits from the complete positioned periods, proves their guard order
and gives the exact remaining budget threshold after additions. Below
that threshold the outcome is a budget error. At or above it the retained
ticks equal the capped window of full evaluation. This assumes the civil
domain end as the local stop, a valid projection bound and an observer
returning successful rule images including any UNTIL filtering. The
observer can hide entire groups outside the live interval if it preserves
quota consumption. `counted_table` derives that property for COUNT rules
using the transition table model and proves equality to capped full
evaluation when every positioned candidate resolves successfully. This
assumes integer seconds, valid separated transitions, correct offset
bounds and an observation lower bound at or before the window start.
`checked_counted_table` adds the post-relevance civil range check when
all selected images are representable. `civil_visible` characterizes
range failure on a successfully resolved isolated transition, and
`civil_hidden` proves that a hidden group retains COUNT consumption
without range failure. `range_slot` proves that an active candidate with
an invalid selected hit fails with a budget error at zero work and a
range error otherwise. The
[March boundary test](../tests/audit.rs) distinguishes
entering a period from reaching its first eligible candidate.

### Counted literal-clock queries

For the literal-clock profile, [BudgetQuery.literal_counted](../formal/BudgetQuery.lean)
derives the observation and civil safety conditions for a finite expansion
of a COUNT rule. The transition table must be accepted, the index must
meet the partition contract and the full offset envelope of each
positioned label must fit the civil era. This last condition is sufficient
and conservative. It can fail near years 1 and 9999 even if the query
never visits the offending label. The proof uses the indexed observer,
including relevance filtering, and charges explicit additions before
the period loop. The result is either budget exhaustion below the trace
cost or the capped window of the full mathematical evaluation.

`literal_boundary` removes the offset-envelope restriction for the
same finite COUNT expansion with positive collector capacity. It
combines three results. The checked indexed observer agrees with
the recursive table observer. Adding range checks preserves the
unchecked traversal unless it reports an out-of-range image. The
[full-history search](../formal/FirstError.lean) identifies the first
fault by recomputing the cutoff from all previous hits. It shares
the slot order and observer with the collector model.

Work below the actual trace cost, including the preload, yields
budget exhaustion. With sufficient work, a fault found by the search
yields OutOfRange. Otherwise the result is exactly the capped window
of full evaluation. This allows invalid images in an unvisited suffix.
It assumes a compiled plan and covers the traversal after the public
empty-window shortcut. The [year 9999 matrix](../tests/audit.rs)
checks 96 parsed range queries varying quota, lookahead, cancellation,
duplicate additions and work. General Rust control flow remains open.

`literal_membership` characterizes membership in that evaluation using
the forward clock alone. A UTC tick is generated if its local label is
at or after DTSTART, occurs in the positioned sequence and has fewer
than COUNT preceding eligible labels. Eligibility requires a UTC inverse
and the DTSTART lower bound. A skipped label has no rank contribution.
Both images of a repeated label share a rank. Explicit inclusion and
exclusion operate after counting. This result assumes the literal
resolver for the rule and both explicit lists. It concerns the finite
sequence supplied to the model. Compilation,
cross-language translation and general Rust correspondence remain open.

The [native audit](../tests/audit.rs) scans UTC seconds across four
changes to obtain midnight labels and runs 220 parsed DAILY schedules
with varying COUNT, RDATE and EXDATE. It checks the exact range budget,
one unit less, each strict successor and final exhaustion.

### Counted queries under all DST policies

[BudgetQuery.policy_counted](../formal/BudgetQuery.lean) covers all
25 gap and overlap policy combinations for a finite COUNT expansion.
It assumes an accepted explicit transition table, the partition contract,
a compiled plan and positive collector capacity. The model covers the
traversal after the public empty-window shortcut.

Work below the preload and visited trace cost yields budget exhaustion.
Otherwise the first error found by the full-history search determines
the outcome, including a rejected gap, a rejected overlap or a civil
range failure. This search shares the model's observer and slot order.
It computes its cutoff from all previous hits.

Only when no error is observed does the proof compare the answer with
the capped window of full evaluation. For this comparison the reference
assigns an empty image to a rejected label. A hidden rejection consumes
no quota. A visible rejection stops evaluation before this comparison.
`total_observation` and `success_transfer` prove that the substitution
preserves successful observations and their traversal. The proof leaves
Rust control flow, parsing and compilation open. See the [query horizon](#query-horizon-and-work) for model bounds.

The [native matrix](../tests/audit.rs) exercises 350 queries across all
policy pairs. A gap precedes an excluded label and a repeated time
whose later image crosses into year 10000. Varying COUNT and work
distinguishes each error from exhaustion and a successful page.

### UTC UNTIL after seeking

[Seek.utc_policy](../formal/Seek.lean) covers all seven frequencies and
all gap and overlap policies on accepted explicit transition tables.
It assumes a valid seed, positive stride and capacity, a compiled plan,
the partition contract and a finite expansion. It models the ordinary
seek path. Ranked UTC starts and the IANA adapter remain separate.

The observer uses the query lower bound and a changing cutoff capped
by the smaller of the query end and the second after inclusive UNTIL.
The initial explicit additions still use the whole window. When the
rule window is empty the traversal charges only those additions.
Otherwise the proof accounts for preloading, the visited suffix,
budget exhaustion and the first error in the full-history search.
For successful queries, `utc_materialize` proves equality to the full
filtered denotation even when only one image of a fold survives.
This proof uses a nonbinding quota, so an image removed by UNTIL
cannot affect the quota of a later candidate.

The [native matrix](../tests/audit.rs) runs 640 queries seeking from
year 1 to a repeated time in 2025. It varies the lower bound, UTC
UNTIL, overlap policy, exclusion of a later RDATE and work budget.
General Rust correspondence remains open. See the [query horizon](#query-horizon-and-work) for model bounds.

For floating and DATE bounds, `civil_until` stops at the first local
second after UNTIL. It requires successful observations only between
DTSTART and UNTIL inclusive. Later explicit additions remain independent.

`Seek.civil_policy` covers the suffix after seeking with the inclusive
local cutoff, all gap and overlap policies and all seven frequencies. It
assumes a compiled plan, a nonempty query window, a valid seed, positive
stride and capacity, an accepted zone table with correct partition lookup
and a finite expansion. `Seek.policy_result` connects successful traversal
to the budget threshold and first observable error for both UNTIL bases.
The [midnight regression](../tests/audit.rs) checks a gap and a fold with
rejection enabled, varying the local end date and the budget for a later
explicit addition. It also checks the out-of-range first civil midnight
under a positive initial offset.

For rules without COUNT, `machineQuota` uses the Rust sentinel i64::MAX.
Strict ordering and the civil second domain bound every finite expansion
to 315,537,897,600 positioned groups, so this quota cannot bind when
starting at zero. A quota equal to the group count would preserve the set
but could undercharge empty trailing periods, as illustrated by the
[February regression](../tests/audit.rs).

### Open-ended queries

`Seek.unbounded_window` proves that a rule without COUNT or UNTIL has
the same results in a half-open window as one bounded at the last UTC
second of that window. This identity holds for arbitrary resolved images,
including labels whose images are out of order. The bound is internal
to the proof. It need not be a valid user-supplied UNTIL before DTSTART.

`Seek.unbounded_policy` uses that identity for ordinary seeking with the
same assumptions as `Seek.utc_policy`. It preserves the debit threshold,
first observable error and funded result. `Ranked.ranked_unbounded`
applies it to plain UTC SECONDLY through WEEKLY under the ranked observer
contract. The [Rust comparison](../tests/audit.rs) checks open and bounded
MINUTELY rules at five window ends with UTC and both directions of a
one-hour transition, all 25 policy pairs and work budgets zero through
fourteen. Both variants use the same Rust collector, so this checks the
relation between queries and leaves implementation correspondence open.

### Monthly and yearly seek

[CalendarSeek](../formal/CalendarSeek.lean) proves the day passed to month
conversion after clamping the local lower bound, the ranges of the two
month keys and the initial probe's arithmetic safety. The first probed
period fits in the civil era even for a maximum interval. Its end may
equal January 1 of year 10000. The calendar quotient gives the index
in [Seek](../formal/Seek.lean). For parsed rules, the prepared iterator
starting there yields a guarded suffix of the local candidate sequence.
Every skipped candidate lies strictly before the supplied local lower
bound. This result does not permit dropping COUNT history.

The [native test](../design/properties.rs) uses Chrono to derive query
ticks at all 119,988 month starts and 9,999 year starts. For unit-stride
UTC rules seeded at the start of year one it checks membership there
with one unit of work. At each preceding representable second it checks
both budget exhaustion with zero work and a negative result with one.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test properties calendar_seek_every_month
```

#### Calendar traversal from parsed rules

[CalendarTraversal](../formal/CalendarTraversal.lean) combines period
selection, prepared iteration and the first missing period for all seven
frequencies on the general traversal path. COUNT starts at zero on this
path. Plain fixed UTC schedules use [ranked traversal](#pagination-after-a-ranked-seek)
with separate work accounting. Uncounted general rules seek with the minimum
zone offset, and a UTC UNTIL earlier than the window suppresses rule
visits while preserving eligible additions. The dispatch theorem proves
the prepared visit stream equals the zoned model's stream. A sufficient
budget is the number of preloaded additions plus the number of selected
periods times the [per-period bound](#prepared-products-and-work-budgets).
It may overestimate the work before an early stop.

The first missing period supplies a sufficient horizon for every cursor
and work limit. The proof covers membership, strict next, exhaustion,
compilation and evaluation errors, page lookahead and sequences of retries.
It uses the zoned model's observer, quota and explicit sets and assumes
the parsed input, date and zone contracts in [ParsedZone](../formal/ParsedZone.lean).
The actual Rust loop and its connection to those contracts remain open.

[ZonedWindow](../formal/ZonedWindow.lean) carries that result through
the public range and cursor guards. For one request on a valid plan with
a nonnegative start, a bad cursor takes precedence over range and size
errors. Validation precedes budget exhaustion and a visible resolution
error. For an ordered window, valid initial cursor or no cursor, and
legal page sizes, the parsed sequence theorem compares every response
to the full reference. It preserves earlier pages when a later request
fails, retries short budgets at the same cursor and stops at a resolution
error. The [native test](../tests/audit.rs)
`zoned_retry_changes_lookahead_before_reaching_a_rejected_transition`
checks conflicting validation errors at both a gap and an overlap with
zero work and enough work to reach the transition.

The [Rust test](../tests/audit.rs) compares unbounded, UTC UNTIL and
COUNT rules with the same six rule hits near year 9999. An exclusion
removes the first hit in the window. An addition lies beyond the last
rule hit. Each query runs at and one below its predicted cost.
A second matrix compares plain fixed rules to equivalent filtered rules
with an excluded fourth hit. It checks the distinct work costs of
arithmetic rank and prefix replay from SECONDLY through WEEKLY.

```sh
cargo test --locked --test audit calendar_history_and_seek_at_exact_page_budgets
cargo test --locked --test audit fixed_
```

#### Last calendar period

[CalendarProbe](../formal/CalendarProbe.lean) derives the two month
indices passed to calendar conversion from the civil period definition
for MONTHLY and YEARLY. Even for INTERVAL=2147483647 the initial seek
lands on a live period. The first missing period has index at most
119,988. Every live period ends by month index 119,988, the exclusive
start of year 10000. Stopping before the missing period preserves the
budgeted model outcome for any starting index, quota, preloaded dates
and work limit when the civil stop is within the supported era.

The [native test](../tests/audit.rs) checks exact budgets for strict next
and a full range with COUNT replay and with seeking. It varies the stride
to land on the final period, the exclusive end, just beyond it and at
the largest supported interval.

```sh
cargo test --locked --test audit terminal_calendar_probe_never_costs_a_visit
```

#### Month conversion

`CalendarSeek.decoded_month` proves that a supported Gregorian date
whose ordinal is the input day gives a month interval containing that
day. `CalendarSeek.unique_key` proves any such interval identifies
the reference search key, including for lower bounds outside the era.

The [native partition test](../src/recurrence/period.rs) uses the actual
decoder and independently accumulates Gregorian month lengths. It checks all
3,652,059 day keys and 119,989 start boundaries including the exclusive end.
The native run is exhaustive for this finite domain on the tested build.
Linking the compiled decoder to the converter in a single execution proof
remains open.

```sh
cargo test --locked --lib calendar_month_partition
```

### Seek contracts and fixed grids

For uncounted queries, `seek` proves equivalence to full evaluation with
the budget of the visited suffix, assuming an ordered split, a prefix
before the lower bound plus minimum offset and sound projection bounds.
`fixed_seek` proves the skipped-period inequality for integer quotient
seeking with positive stride at least the period width. The [distant
zoned test](../tests/audit.rs) exercises an exact boundary and a stride gap.
[Seek](../formal/Seek.lean) derives that split from the integer grid
index for all seven frequencies. For monthly and yearly rules it proves
that clamping the search key to the supported civil domain is safe, even
when the offset moves the key outside the era. `Seek.query` connects the
resulting suffix to budgeted evaluation from a valid seed with a positive
interval and no COUNT. It assumes successful observation, valid projection
bounds and a silent civil suffix. The theorem uses a finite expansion
and the remaining budget after additions. Rust iterator correspondence,
ranked Rust starts and error behavior remain open.

`Seek.first_probe` and `Seek.next_probe` bound the initial index product,
base addition, period width and subsequent probe after any live period
for fixed grids. The domain includes weekly starts six days before the
era, one day of offset slack at both ends and INTERVAL up to 2147483647.

The Rust test `fixed_seek_period_edges` checks quotient inequalities in i128
and probes neighboring periods of the fixed branch of
[Grid::seek](../src/recurrence/period.rs) on a finite boundary matrix. Full
method correspondence is still open.

[ZoneTable](../formal/ZoneTable.lean) models a complete UTC transition
table with offsets strictly inside ±24 hours and changes at least 48
hours apart. It proves that using the first transition strictly after
local time minus one day gives exactly the inverse of the full piecewise
clock under literal matching. For every policy pair, `scan_exact` proves
that this lookup yields the same result or error as advancing through
local transition intervals. Both models share isolated policy resolution.
`image_bounds` proves every successful image lies between local time minus
the maximum offset and local time minus the minimum offset, including
boundary snaps. This assumes integer time without range
errors. It does not certify Rust lookup, TZif parsing or IANA data.

[Transitions](../formal/Transitions.lean) proves the range test of the
[isolated classifier](../src/recurrence/resolution.rs) equivalent to checking
both subtractions and the interval cases equivalent to the UTC inverse tests.
`civil_images` proves representability for civil inputs.
[Verus](#verus-proof-of-dst-resolution-and-table-lookup) proves the contract of
the Rust `classify` directly.

For explicit tables, `accepted_exact` characterizes the two constructor
passes in [ZoneTable](../formal/ZoneTable.lean). The running extrema fit
exactly those intervals containing every offset, including the initial
one. The pair checks enforce at least 48 hours between consecutive
transitions. [BudgetQuery](../formal/BudgetQuery.lean) uses these facts in
`constructed_table` to obtain the spacing and offset hypotheses for
successful COUNT queries from acceptance and the computed maximum.
Civil transition instants are a precondition supplied by the Instant type.
The model diagnoses size, identity and offset errors before inspecting
pairs. `diagnosis_success` proves absence of errors equivalent to acceptance.
With valid metadata, length and offsets, `diagnosis_pairs` and
`pair_diagnosis` characterize the first failing pair by a valid prefix
ending at its left member. A nonpositive delta means an order error. A
positive delta below 172,800 seconds means a spacing error.

[Boundary tests](../tests/audit.rs) check the constructor's error ordering at
lengths 65,536 and 65,537.

[Verus](#verus-proof-of-dst-resolution-and-table-lookup) proves that
`Zone::validate`, which `Zone::new` calls before it copies its inputs, returns
each of its errors exactly on its condition and in order of precedence.

The public [budget test](../tests/audit.rs) exercises both signs of the offset
with the last entry supplying the new extremum.

For explicit tables, `lookup_project` in [ZoneTable](../formal/ZoneTable.lean)
proves that indexed lookup followed by policy resolution agrees with the
transition projection, including errors. `scan_exact` connects that
projection to the independent local interval scan. Adjacent spacing implies
pairwise spacing and makes the partition predicate monotone. Given the
standard library partition contract, Lean checks the predecessor index,
initial offset fallback and constant tail. The constructor and index
selection are modeled manually in Lean. The composition assumes valid
offsets. It ends before filtering by relevance or checking the resulting
civil range. The
[maximum table test](../tests/audit.rs) compares 42 boundary lookups
with full UTC segment inversion on 65,536 changes at minimum spacing.

The same [Verus proof](#verus-proof-of-dst-resolution-and-table-lookup) covers
the binary search and the lookup of a label on an accepted table. It does not
cover the IANA adapter.

[Horizon](../formal/Horizon.lean) proves a finite upper bound on the
number of periods for each frequency given a valid seed and positive
interval. Every later period starts beyond year 9999, so extending the
period list cannot change resolved results or invalidate exhaustion.
These bounds establish mathematical completeness for the resolved set.

### Query horizon and work

[Seek.sufficient_horizon](../formal/Seek.lean) proves existence of the
first period that fails a static stopping test for all seven frequencies.
The threshold is the earlier of the civil stop and the exclusive UTC
stop plus the maximum offset. A period whose clipped start reaches that
threshold cannot add a debit. Later starts are monotone. This bound is
conservative because COUNT or a full collector may stop the query earlier.

For any starting index, quota, preloaded additions and work budget,
`suffix_trace` and `suffix_preload` prove that extending past this
horizon preserves the visited trace and the entire outcome, including
errors. `full_horizon` connects any such cutoff to the civil bound.
The assumptions are a valid seed, positive stride, civil stop no later
than year 10000 and the modeled traversal. Identifying the Rust iterator
with those visits remains open.

The first week can start before year 1. The model now clips its visit
guard to zero as Rust does, keeping week alignment unchanged. Previously
the model could debit a period that Rust omitted. With a fixed offset of
−3600 seconds and a query ending at 01:00 UTC on January 1 of year 1,
a raw negative start passed the guard even though no instant could be
visible. The [native audit](../tests/audit.rs) checks all week starts
and tests a separate 28-year stride at cutoff equality and one second
later across all seven frequencies.

[Window](../formal/Window.lean) proves period starts are monotone for
positive intervals across all seven frequencies. When the next local
period start minus the maximum offset reaches the exclusive window end,
further periods cannot change the page or its continuation. This assumes
successful resolution and an offset bound covering every image. The proof
does not require UTC order within or across groups.

[Dynamic](../formal/Dynamic.lean) allows an earlier cutoff when the
bounded collector is full. If the next period start minus the maximum
offset reaches the last retained tick, all later period expansions give
the same retained list. With one extra slot this proves equality to the
full page and cursor. Equality at the cutoff is safe because duplicates
cannot change the set. This covers successful resolution at period
boundaries. The Rust loop and work charges remain open.

[Nominal](../formal/Nominal.lean) proves strict civil ordering across
all seven frequencies after BYSETPOS. The same cutoff works inside a
period once the next positioned candidate minus the maximum offset
reaches the last retained hit. Position selection uses the complete
period. This result assumes successful bounded projection and says
nothing about whether the Rust product iterator emits those candidates.

[Streaming](../formal/Streaming.lean) recomputes the stopping condition
before every positioned candidate using the window end and the current
full collector’s last tick. `exact_run` proves equality with a complete
counted scan for any ordered input and prior retained prefix. `zone_page`
combines nominal order, valid table lookup, offset bounds, bounded insertion
and lookahead to prove page and cursor equality for finite expansions.
It assumes successful local resolution for every positioned candidate,
even those skipped by early exit. The model uses integer seconds and
starts from the complete positioned list. Rust iterator correspondence,
work charges, civil range failures and policy errors remain open.

[Product](../formal/Product.lean) proves that indexing the four selected
axes is a bijection between in-range ranks and valid slots in day, hour,
minute, second order. With at most 366 days and 24 × 60 × 60 clock
values, the product and the sum of two search endpoints fit in 32 bits.
The bounds are hypotheses.

[Axes](../formal/Axes.lean) connects product ranks to the independent
second-by-second enumeration in Candidates. For all seven frequencies,
the ordered lists coincide before and after applying the same BYSETPOS
operation. This includes empty products. The proof assumes strictly
increasing axes, valid clock ranges and a separate selection contract
for each axis. That contract fixes coarse clock units to the period
start and restricts dates to the supported era. Proving that Rust builds
these axes, decodes the ranks and implements position selection remains
open.

[Fields](../formal/Fields.lean) derives the three clock contracts from
the expansion and filter decisions for all seven frequencies. A missing
expansion inherits the seed value. A failed filter produces an empty
period. The resulting indexed list equals the reference period given
a correct sorted day list and sorted, unique, in-range clock selectors.
This result uses full period bounds.

[Clipping](../formal/Clipping.lean) constructs the day list from a scan
restricted to years 1–9999. A nonnegative seed and positive interval
ensure clipping cannot move a sub-day clock filter. For sorted, unique,
in-range clock selectors, replacing every civil second scan by the
clipped day scan and indexed clock product preserves the entire rule
for any finite horizon, including partial weeks before BYSETPOS. Both
sides use the same mathematical date predicate. The Rust date predicate,
grid construction, validation and product iteration still require
implementation correspondence.

### Clock inheritance within a day

[Ranked.relocate](../formal/Ranked.lean) proves a separation
for SECONDLY, MINUTELY, HOURLY and DAILY. For any window contained
within one supported day, apply the original date predicate to that day.
If it fails, no candidates survive. Otherwise strip the date selectors,
reduce DTSTART to its clock reading, run the same clock selectors and
positions on day zero, and add the day offset to each result. The list
equality preserves order even with duplicate requests and
positions counted from either end. Use the complete frequency period
as the window when applying BYSETPOS to a rule. Moving a query cutoff
before position selection would change the result.

`one_day` shows that complete SECONDLY through DAILY periods fit within
one civil day for a nonnegative seed and any positive interval.
`clockPeriod_exact` then applies the separation to each period, returning
no candidates beyond year 9999. `clockVisits_exact` proves equality of
the full visit lists, including the guard and debit for a rejected date.
`clock_loop` preserves every modeled outcome for any list of period
indices, remaining count, initial collector and work budget. This includes
resolution failures and a suffix after seeking, given the same indices
and starting state. It does not prove the seek itself.

`clock_query` composes these results with [BudgetQuery.expanded](../formal/BudgetQuery.lean).
For a finite expansion with correct successful observations and a sound
offset bound, the collector either reports budget exhaustion at the trace
threshold or returns the capped reference window. The threshold includes
one debit per distinct eligible addition loaded up to the result cap,
plus the rule visit trace. The [native example](../tests/audit.rs) uses
four frequency and interval combinations to check three period visits
across an exclusion and a rejected day. Duplicate late additions require
one further debit and remain visible on the resumed page.

The [Rust property](../design/properties.rs) compares public UTC queries
for corresponding periods with interval one. It varies the clock lists,
signed positions and BYDAY, BYMONTHDAY and BYMONTH filters. Chrono
determines date membership independently. Both queries use Occura for
clock selection, so a shared clock error could pass this property.
This theorem concerns the mathematical candidate lists. The production
builder still needs a proof that its projections obey the same law.

For SECONDLY, MINUTELY, HOURLY and DAILY with no BY parts,
[Ranked.subday_product](../formal/Ranked.lean) proves that an aligned
period containing any supported civil second has exactly one candidate.
It is the period start plus the seed modulo the period width. The proof
uses the independent candidate predicate and requires no alignment
between the period and DTSTART.

### Plain SECONDLY candidate

A separate [native audit](../design/audit.rs) checks membership and
strict next with a one-unit budget at one instant per civil day for a
single SECONDLY rule starting in year 1. Chrono supplies the midnight
timestamps. Advancing the clock reading by 7,919 seconds modulo 86,400
covers every second of the day in each full cycle. The last civil
second is checked separately. This samples day and clock combinations.

```sh
cargo test --locked --release --manifest-path design/Cargo.toml --test audit secondly_across_civil_days -- --ignored
```

For a plain SECONDLY rule with interval one, the candidate at a civil second
t is

```text
(t / 86400) * 86400 + (t / 3600 % 24) * 3600 + (t / 60 % 60) * 60 + t % 60
```

[Ranked.secondly_product](../formal/Ranked.lean) proves that this expression gives the unique mathematical candidate at every supported rank. All
division operands are nonnegative and the divisors are positive, so
Rust truncation and Lean Euclidean division agree. The expression is matched to the Rust product builder by hand. Rules with explicit selectors are not covered here.

### Rust period indexing

Native tests exercise the Rust indexing:

* mixed_clock_order exercises real day lookup, timestamp construction,
  iteration and binary search with 27 combinations of singleton values,
  one-element slices and sparse lists, including the last civil tick.
* clock_width_rollovers exercises the real field reads at minute, hour
  and day boundaries over all 86,400 nonempty clock width combinations
  with two selected days and consecutive clock values starting at zero.
* every_product_rank_and_width compares nested iteration with one
  distinct-value array at each width.
* The [public tests](../tests/periods.rs) exercise dense rules from leap
  year 9996 through exhaustion in 9999.

```sh
cargo test --locked --lib clock_width_rollovers
cargo test --locked --lib mixed_clock_order
cargo test --locked --lib --release every_product_rank_and_width -- --ignored
```

[Axes.projection_order](../formal/Axes.lean) proves that three successive
field reads yield strictly increasing timestamps when each read returns
the remainder-indexed value and the remaining quotient. It assumes ordered
axes, bounded clock values and the annual capacity bound.

`Axes.compose_reads` joins two contracts, one for the field reads and one for their caller. For an in-range
rank, `clockContract` supplies the three successive indices and values.
`decoder_trace` proves that these meet every premise of `callerContract`,
so the composed timestamp equals `tick` and lies in the civil era.
`Axes.composed_period` lifts the result to the full ordered civil period
and arbitrary BYSETPOS lists, assuming the selected axes meet the model’s
ordering, size and value conditions. The theorem includes empty products.

The proof is conditional. No machine check shows that the Rust field reads and
their caller meet these contracts. Caller rank bounds and general Rust
selection remain open.

### Signed position selection

[Positions](../formal/Positions.lean) proves that converting each signed
position to an index and dropping invalid indices gives the same ordered
list as testing every candidate against the reference definition. The
contract for sorting and deduplication requires strict order and unchanged
membership. Every resulting rank is in bounds. An omitted selector iterates
the whole period. A supplied selector with no in-range ranks yields an
empty list. The proof composes with Clipping for each complete period.

Positions.assembled lifts a local rank contract to the ordered list given
the sort and deduplication contract. The audit checks
[160 results](#scalar-functions-compared-with-their-models) of the Rust
`position_rank` helper against the contract.

The caller must establish the size and position bounds, execute the
correct calls, and retain exactly their successful ranks in strict order.
The connection from the [collect_positions](../src/recurrence/period.rs)
adapter to the model is manual. Tests cover all 732 distinct signed
positions together, including the boundary between overlapping and disjoint
groups, and generated aliases under COUNT.

[Public tests](../tests/periods.rs) check signed aliases, empty February
selections and COUNT across periods.

`Positions.signed_capacity` bounds the deduplicated legal input at 732
positions. `storage_bounds` bounds stored ranks by both the submitted
length and the product size. `read_indices` and `sparse_period` prove
that decoding only those ranks, in order, agrees with selecting from
the full civil period under the decoder and normalization contracts.

```sh
cargo test --locked --lib positioned_iteration_at_capacity
```

The native test exercises the real iterator and decoder at both maximum
sizes.

`Positions.collection` proves the result of a manual transcription of
`collect_positions` given the rank and standard library contracts.
`collection_reads` connects its returned length and vector to the full
selection. `lookup_bounds` supplies storage and index bounds for the
stored ranks given distinct, legal selector values. The ordinary
`position_collection_source` test flags changes to the transcribed
Rust body for review. It cannot establish semantic equivalence. The
compiled adapter remains open for general selector lists.

`Positions.sync_indexed` proves that membership in the indexed first
period is equivalent to finding DTSTART in the complete civil period
and counting candidates before it for a positive rank or after it for
a negative rank. This is Occura's validation policy for the mismatch
case left undefined by RFC 5545 §3.8.5.3. It assumes normalized ranks,
clean clock axes, a nonnegative seed and a positive interval.

`Positions.dispatch` proves both membership paths using the stored ranks
and iteration length. If the stored vector is empty, binary search sees
either the full ordered product or zero slots. In particular, a supplied
selector whose positions all miss cannot accept a start. Otherwise the
iterator tests equality on selected ranks. `Positions.first_membership`
composes this decision with collection and clock decoding for a supplied
first-period table. It assumes correct axis selection, ordering, bounds,
rank resolution, normalization, slot reads and the binary search contract.
The Rust dispatch and iterator contracts are manually modeled. The proof
starts with a supplied table.

`Positions.prepare_none` proves that preparation returns `None` exactly
when the complete civil period is empty before BYSETPOS. The model treats
clock rejection as a zero-length axis and uses the clipped day scan.
`Positions.prepared_start` connects that decision and both search paths
to synchronization for the first period. It uses the mathematical slot
decoder, assumes clean clock selectors, a nonnegative seed, a positive
interval and the rank, sort and search contracts. `Positions.table_capacity`
derives the 31,622,400-slot bound for every modeled period. The clipped
day scan spans at most 366 days by `Fields.day_span`. Strictly ordered
clock lists within their legal ranges give at most 24 hours, 60 minutes
and 60 seconds, including fields inherited from the seed.

The native test `product_presence_at_civil_limits` uses real grids and
selectors at both civil limits.

The annual native test uses all clock values and real date selection for a
400-year Gregorian cycle, checking the full size and four signed positions
per year. General Rust construction for arbitrary lists and day predicates
remains open.

```sh
cargo test --locked --test periods weekly_start_rank_in_full_period
cargo test --locked --lib first_period_membership_across_signed_boundaries
cargo test --locked --lib product_presence_at_civil_limits
cargo test --locked --lib annual_product_size_over_gregorian_cycle
```

The public
parser test checks 105,791 weekly cases with all seven week starts,
all nonempty weekday masks, every start weekday and either no position
or a single signed position of magnitude 1 through 8. A native test probes
every slot and its following second in products spanning the 366- and
732-slot boundaries, including all legal signed positions together. General Rust
product construction and membership correspondence remain open.

#### DTSTART search without BYSETPOS

`Positions.first_trace` proves that the ordered first period admits an
insertion rank and a membership bit. All comparisons below that rank
are less, equality occurs only at that rank with the bit set, and all
remaining comparisons are greater. The bit is true exactly for a
synchronized DTSTART. This also covers a missing start between slots.

```sh
cargo test --locked --test periods dense_annual_start_membership
```

The native test uses the real decoder with descending clock lists at both
ends of a leap year and on February 29, then removes each seed's second.

### Ends and the start of an overlap search

[Spans](../formal/Spans.lean) proves three facts about the profile in
[Event ends and durations](rfc5545.md#event-ends-and-durations) and
[the overlap query](engine.md#occurrences-that-overlap-a-window). The theorems are
about the profile. Nothing links them to the Rust code that implements it.

The length is d days and t seconds, both zero or more. A zone is the table of
[ZoneTable](../formal/ZoneTable.lean): a first offset and a list of changes. UTC
is offset zero with no change. V is zero when d is zero. Otherwise it is the
largest minus the smallest offset in the table.

* `utc_end`: in UTC the end of an occurrence that starts at s is
  s + 86,400 d + t.
* `zone_end`: in any zone the end is at most V seconds before or after that sum.
* `search_bound`: let N be at least 86,400 d + t. If an occurrence overlaps a
  window from a, it starts at min(ceil(a), floor(a) − N − V + 1) or later.
  `whole_bound` restates this for a whole second a and N + V ≥ 1: no occurrence
  that starts before a − N − V + 1 overlaps the window.

[Issue 90](https://github.com/chaptersix/occura/issues/90) asks for the last
sentence without the condition on N + V. That is false when N + V = 0. A
zero-length occurrence at 09:00:00 UTC overlaps the window from 09:00:00 to
09:00:01, but it starts before a − N − V + 1, which is 09:00:01. The minimum in
the contract covers this case.

The end is defined as in the profile. With d = 0 it is s + t. Otherwise the
days move a local label, the label is resolved to one instant, the later of that
instant and s is taken, and t is added. The theorems cover:

* All 25 pairs of gap and overlap policies. Skip, Both and Error have no single
  instant for some labels. There the model takes the offset before a gap and the
  first pass of an overlap, as §3.3.5 does. The lemma `single` proves that every
  label then has exactly one instant.
* Timed starts, whose label is the clock reading at s.
* DATE starts, whose label is a midnight that the plan's policy resolves to s.
  The theorems hold for every such label, so they do not depend on the choice
  of the latest date.

What is not proved:

* That a table equals a real zone. `ZoneTable.literal` proves that the
  label lookup is the inverse of the clock when changes are at least two days
  apart and every offset is within ±24 hours. The three facts need no such
  condition, but without it they may speak of that lookup and not of the zone. The
  [zone provider](#zone-provider-contract) is a separate assumption.
* That the end is a function of s alone, as the profile says, or that the date of
  s is the latest date. The model also takes the label as an input and accepts
  every label that the policy resolves to s. In New York under ShiftForward, a
  start at 2024-03-10 07:30Z admits 02:30 as well as its clock reading, 03:30.
  The theorems hold for this larger set of labels.
* That V as code will compute it from a zone snapshot equals the V of the table.
* Anything about the search: that it seeks to the bound, tests every start,
  pages correctly, spends the stated work or reports the right error.
* That a plan with [periods](rfc5545.md#rdate-with-periods), whose length depends on
  the start, is searched from the least bound of its lengths. The theorems hold for
  any length, so `search_bound` covers each start with its own, and of several
  periods at one start the one that gives the latest end. That the least of these
  bounds covers all of them follows, but it is not stated.
* Reading DTEND and DURATION, sets, and the limits of the supported years and of
  machine integers. The model uses unbounded integers.
* That the bound is the best possible.

## What we assume from dependencies

Use the documented contracts of Rust core, alloc and std and of external
libraries as assumptions at their call sites. For example, trust slice
indexing on a valid index and BTreeSet ordering for integer keys. Prove
that Occura supplies valid indices, selects the right input, uses the
right ordering and discards only candidates that cannot affect the answer.
Likewise, assume a timezone provider reports its pinned data correctly.
Check Occura’s interpretation of offsets, transitions and errors.

Keep these assumptions explicit in correspondence claims. Record any
unverified connection from a checked function to its callers as open.

### Zone provider contract

For a bundled zone the provider is jiff 1.1.1 reading the TZif data in
jiff-tzdb 1.0.0 (IANA 2026f), the versions of `Cargo.lock`. [zone.rs](../src/recurrence/zone.rs) relies on
the following. Ticks run from 0001-01-01 up to but excluding 10000-01-01.

1. **Offset.** The offset at every instant is the one in the data, and it
   applies from the second of a transition on.
2. **Label.** Every local label has one image, two on either side of one
   transition, or none because one transition skips it. The two offsets are
   those before and after that transition.
3. **Next change.** The first transition strictly after an instant is
   reported, also one that keeps the offset. The engine asks only where one
   follows within two days, or to look ahead up to eight days.
4. **Neighborhood.** From these, `neighborhood` finds no change in
   `(lo-3d, lo+4d]`, or one that is alone in `(lo-3d, lo+5d]`, or declines.
5. **Bounds.** Every offset is less than a day, so `Zone::min` and
   `Zone::max` of one day hold every image. Transitions are at least two
   days apart, so a label meets at most one.
6. **Shift.** From ten days before the end the engine asks about the
   instant 400 years earlier. That needs every explicit transition to be
   before that instant and the footer to give the same offsets there.
7. **Footer.** Every zone has one. Without it RFC 9636 leaves local time
   after the last transition unspecified.

[zone_data.rs](../design/zone_data.rs) checks the contract against
[tzif_model.rs](../design/tzif_model.rs), a decoder of the TZif bytes
and the footer rule written from RFC 9636 alone. It compares jiff, the
functions of `zone.rs` itself, `Zone::preview`, and `Plan::next` and
`Plan::window` on daily rules. The [testing guide](testing.md#zone-data)
lists the probes and counts. `mise run sweeps` covers all 598 names and every
explicit and footer transition through year 9999, without using a repeating
cycle to shorten the work.

Occura meets the contract at every probe, without exceptions. The last
explicit transition of any zone is Asia/Hebron's at 2086-10-25T23:00:00Z,
far before year 9599. The closest two are 5 days and 2 hours apart, in
America/Goose_Bay. Offsets run from -57,368 to 54,822 seconds.

**jiff 1.1.1 breaks item 2 for one hour in one zone, and `zone.rs` corrects
it.** In America/Nuuk and its alias America/Godthab, the last explicit
transition is at 2023-10-29T01:00:00Z. It keeps the offset -02 and only clears
the daylight saving flag. The footer rule has its autumn change from -01 to -02
at the same instant. Each label from 23:00:00 to 23:59:59 on 2023-10-28
therefore has one image, at -02. jiff applies the footer rule to these labels
and reports a repeated hour, although its own offset at the first of the two
instants is -02. RFC 9636 section 3.3 uses the footer only after the last
transition.

`IanaZone::mapping` accepts a repeated label only if the offset in force at
the earlier instant is the one that jiff names before the change. Otherwise
the label has the later image alone. The condition does not name a zone. A
unit test builds zones whose last transition comes from any of 41 offsets,
at both changes of a footer rule, and compares each minute around it with an
inverted clock. [iana_seam.rs](../tests/iana_seam.rs) checks the queries of
rules, cron and Temporal schedules in Nuuk, previews and zone comparison. The
sweep still compares jiff itself. It requires jiff to differ in that hour and
nowhere else, so it fails when a new release makes the correction unnecessary.

Jiff's feature `tz-fat`, which Occura does not enable but Jiff does by default,
turns the footer's transitions through 2037 into explicit ones and so hides the
defect. Cargo merges features, so Occura gets that reader in an application
that uses Jiff with its defaults. The sweep runs in both builds.

Still trusted:

* The bundled bytes. They are compared with neither the IANA source nor
  another compilation of it, and wrong data would be read alike by all.
* The interior of a stretch without transitions. It is probed at its middle,
  a day from its ends and five times in each year, not at every second.
* The step from an offset change found after the shift back to its real year
  in `neighborhood`. No bundled zone has a transition in the last days of
  year 9999, so no bundled zone reaches it.
* That the author of the decoder read the RFC correctly where both sides
  agree.

## Proof boundaries for optimization

The reference contract describes observable answers for a fixed input,
profile and data versions. Keep the following obligations separate.

* **Semantics.** Membership, strict successor, ranges, order and uniqueness
  do not depend on how Rust stores or visits candidates. Preserve the
  distinction between known empty, exhausted and errors at the API boundary.
* **Algorithm.** Prove the search, rank calculation or cache represents
  the required observations. [Optimization](../formal/Optimization.lean)
  proves that agreement strictly after the cursor preserves the unique
  next tick or absence of a later tick. This statement assumes resolved
  predicates and does not decide the API's known-empty classification.
* **Resources.** Prove termination and safe arithmetic for each algorithm.
  Check the [work contract](engine.md#what-work-promises) separately. A new
  seek may visit fewer periods and succeed where a scan ran out of work. The
  contract allows that. It does not allow an uncharged step or an answer that
  a larger budget loses. A transparent cache must preserve
  observable outcomes, including errors, regardless of cache warmth.
  The Lean models assign an exact debit to every query, taken from a scan of
  all visited periods. Their thresholds are facts about that scan and are no
  longer promises of the engine. Rust still charges as modeled where it
  scans. Where it skips a prefix or a window by arithmetic, it charges
  less than the models of [the dense successor](#dense-iana-successor),
  [one change](#one-change-iana-successor),
  [weekday cycles](#counted-weekday-cycles) and
  [a stable COUNT window](#count-on-a-stable-iana-successor-window). For those
  paths only the statements about answers and errors carry over.
* **Implementation.** Track correspondence at observable boundaries such
  as collector inputs and returned pages. Keep compiler details out of
  the reference definitions. A semantic profile change requires separate
  review of the mathematical contract.

For an unfiltered fixed grid without a zone, grid_prefix shows that
the indices strictly below the computed rank are exactly those before
the query lower bound. grid_remaining checks COUNT exhaustion on an
unbounded grid. grid_window includes a finite upper bound, and grid_bounds
checks signed arithmetic for the initial seek within the civil horizon.
These statements concern rule candidates before exclusions or additions.
The audit compares [first_index](../src/recurrence/period.rs) with
firstIndex on [204 inputs](#scalar-functions-compared-with-their-models).
General Rust correspondence of it and its callers remains open.

The native test `fixed_zone_seek_past_era_costs_no_work` checks the last
supported hit and exhaustion with zero remaining work after a seek past the
civil era. A positive minimum zone offset can place a SECONDLY seek
thousands of seconds past the era.

In [Ranked](../formal/Ranked.lean), `constructor_domain` derives the
alignment and arithmetic premises from the base formula.
`probe_domain` proves the rank and elapsed-time bounds include every
index through the probe following the first unsupported nominal hit.
`CalendarTraversal.fixed_probes` covers the general path from zero,
an initial seek with one day of offset slack, and the successor of any
live period. It includes the potentially negative weekly origin.
`grid_bounds_exact`, `clipped_slots` and `grid_candidates` relate these
endpoints to the complete ordered candidate list for arbitrary selectors
on the five fixed frequencies. These results leave Rust product generation, parsing and composition with
the actual seek and collector open. A [native test](../tests/audit.rs)
queries the final hit of schedules starting on day zero for each frequency,
week start and three intervals including the maximum.

[Ranked](../formal/Ranked.lean) derives the singleton candidate of each
plain SECONDLY through WEEKLY period whose nominal hit is in the civil
domain. For UTC COUNT rules, `expanded_query` derives the first index
outside that domain and proves that seeking and deducting the skipped
rank yields the same capped result as full evaluation when funded. The
budget threshold includes both the capped explicit dates and the suffix trace.
It includes a possible empty final period when the period begins before
year 10000 but its nominal hit falls beyond the era. The proof assumes
identity resolution and a counted observer that hides hits at or above
the dynamic cutoff. The Rust iterator and machine arithmetic remain open.
[Public query tests](../tests/audit.rs) check all five frequencies with
a skipped exclusion, a visible removal and an addition duplicating a hit.

`Ranked.ranked_horizon` connects that grid to the generic period traversal.
Given the same skipped prefix, remaining quota and initial items, both
produce identical debit traces and outcomes for every work budget. The
generic horizon must include the first period whose tick falls outside
the era. A partial final week can still charge a period visit. The proof
allows arbitrary observers and a civil cutoff no later than year 10000.
The Rust edge comparison runs UTC against a fixed zero-offset zone at
both ends of the era, giving the ordinary traversal one extra unit when
it must visit the seed. It checks next, matches, between and resume for five
frequencies, all seven week starts, intervals one and two and budgets
zero through four.

`Ranked.ranked_until` covers the same plain UTC frequencies with inclusive
UNTIL. It proves the remaining candidates fit the signed 64-bit quota
after deducting the skipped rank. Under identity resolution, the stated
UTC observation contract and a lower bound at most the civil endpoint,
it gives the exact budget threshold and capped result. The rule stops
at the earlier of the query end and the second after UNTIL. Explicit
dates use the entire window. `Seek.after_until` proves the surviving
set once that rule window is empty. The native tests exercise exclusion,
strict next and page resumption past UNTIL for each frequency.

For a counted seek, skip_counted proves that a prefix with no observed
hits can be replaced by its exact count of nonempty resolved groups.
An excluded occurrence can still consume COUNT. An overlap can emit two
instants while consuming one slot. seek_results preserves the entire
ordered suffix after additions and exclusions, even if the skipped groups
are out of instant order. The proof assumes successful resolution.
An implementation must also preserve relevant DST errors, prove its
rank and cutoff, and show how it obtains those facts without replay.
The Rust grid shortcut and any future cache still need those proofs.

## What the proofs establish

[Gregorian.lean](../formal/Gregorian.lean) uses integer divisibility as the
reference definition. The separate Boolean expression uses truncating
remainder. For example, −1 rem 4 is −1 while the Euclidean remainder is 3.
Only the zero tests must agree. The proofs cover all mathematical integers,
including year zero, and show 400-year periodicity and that the three divisors
cannot trigger zero-divisor or signed remainder overflow checks. Adding 400
in the proof does not license adding 400 to a machine integer near its maximum.
The machineLeap_correct theorem additionally proves the Boolean expression
using Lean Int32 remainder for every signed 32-bit input. This is a model
of the Rust expression. It does not cover the compiled program.

[Occurrences.lean](../formal/Occurrences.lean) assumes an already resolved
membership predicate on integer ticks. A later witness guarantees a least
eligible tick by descent on the distance to that witness. Two such minima
agree. Excluding other ticks preserves a surviving minimum. Empty schedules
are exhausted and exhaustion precludes a next result. Splitting a half-open
range at any in-range boundary preserves membership without overlap.

These are logical properties. The existence proof uses classical case analysis
on whether a smaller witness exists. It supplies neither a practical search
procedure nor a way to decide exhaustion within a budget. A finite machine
domain and actual RRULE expansion remain separate obligations.

For finite input lists, materialize_exact and materialize_strict prove
membership after union and subtraction, strict order and uniqueness.
first_next connects that list to IsNext. resume_exact proves that filtering
strictly past a delivered cursor returns the entire suffix of a strictly
ordered list. These results assume the input occurrences were generated
correctly. They leave the Rust bounded collector and lookahead to be verified.

[Series.lean](../formal/Series.lean) proves year lengths from the integer
January index, the exact 400-year day and weekday cycle, bounds on grouped
COUNT and inclusive UNTIL, skipping empty groups, the least strict successor
on a regular grid, and isolated gap and overlap identities. The grid lemma
is over integer indices. The caller must separately enforce a nonnegative
index and finite schedule bounds. No proof yet links the entire selector,
timezone provider or pagination implementation to those definitions.

scan_exact proves that observing only selected hits during a counted scan
agrees with counting nonempty groups first, then filtering. The proof permits
unordered instants and duplicate hits. clipping_counterexample shows why a
query cutoff cannot discard groups before they consume COUNT. The generalized
model can compose UNTIL and COUNT for reasoning. RFC input rejects that pair.

[Transitions.lean](../formal/Transitions.lean) inverts a piecewise clock over
integer seconds with one offset change. It proves the half-open gap and
overlap intervals, both shift identities and a safe upper cutoff for each
possible image, including the transition itself. Two transitions separated by
at least two days cannot both be inside an open two-day search window.
Selecting the right transition from a table and reading IANA data are separate
implementation obligations.

[Periods.lean](../formal/Periods.lean) proves the partition of integer days
into weeks, week-year lengths, signed rank and product indexing laws, plus
soundness, completeness and strict ordering for a finite enumeration of
position-filtered slots. The [matrix](conformance.md) records the premises
and unverified implementation boundaries.

## Calendar conversion in the model

[Civil.lean](../formal/Civil.lean) uses a month-length table, sums the days
preceding a month and establishes that the sum through December equals the
distance between adjacent January boundaries. The inverse searches for
the year by bisection, then subtracts whole months. Both searches have
decreasing measures. The proofs establish a bijection between valid dates
in years 1–9999 and day indices 0–3,652,058.

[DateBounds.lean](../formal/DateBounds.lean) proves a fuel-limited model
returns exactly Civil.civil on every supported day. It uses at most 14
midpoint evaluations and 12 month-length lookups, with truncating division
and a one-based residual. These counts cover the two loops in the model.
They exclude the final January lookup.

[Clock.lean](../formal/Clock.lean) extends both round trips to all
315,537,897,600 whole-second ticks in the UTC domain. Unix seconds range
from −62,135,596,800 through 253,402,300,799 inclusive. Accepted conversions
fit signed 64-bit integers. This model excludes leap seconds. [Boundary tests](../tests/audit.rs) exercise the public Unix conversion.
Correspondence for parsing and formatting remains open.

[DateTime.lean](../formal/DateTime.lean) models numeric fields after lexical
recognition of RFC 5545 §3.3.5. Acceptance is equivalent to decoding the
same fields from an in-domain tick, which is unique. The other two outcomes
are characterized exactly. Second 60 takes precedence over other invalid
fields under this profile. This model does not assign a timezone to local
fields or prove the Rust string parser.

[BasicUTC.lean](../formal/BasicUTC.lean) connects the numeric model to
UTC byte sequences. The instantAccepted theorem characterizes every
accepted spelling by the tick's decoded fields, exact decimal widths
and allowed letter cases. The other outcomes distinguish an absent UTC
suffix, invalid syntax or fields, and an unsupported leap second. This
specification takes natural numbers as byte codes and covers all list
lengths. [Tests](#calendar-and-parser-tests) check the parser. Full correspondence with the Rust parser remains open.

[MonthSum.lean](../formal/MonthSum.lean) proves that the forward scan
starting at January needs exactly one lookup per preceding month. Eleven
lookups suffice for December. [Assembly.lean](../formal/Assembly.lean)
combines that scan with January.index and time arithmetic. Given validated
fields, the resulting tick is exactly the one that decodes to those fields.
Every intermediate in the final day and time expression fits i64. The
composition is a model proof. The compiler's translation of the caller
and the validation preconditions still require separate proofs.

### January day index

For nonpositive years the Rust calculation uses truncation on the year and
subtracts one across the three leap terms. [January.lean](../formal/January.lean)
proves this expression equals Series.jan for every integer year and bounds
the intermediate results within i64 for every i32 input. The
[native test](../src/recurrence/calendar.rs) compares the Rust helper with
floor division for years −10,000 through 10,000 and at both i32 limits.

## Rust checks for calendar and parsing

No Lean proof covers the compiled is_leap_year, days_in_month,
is_valid_date or date conversion. [Gregorian tests](../tests/gregorian.rs)
check the three public functions over a full 400-year cycle and on invalid
months. The [conformance matrix](conformance.md) lists the tests for the
remaining helpers.

### What a verification build changes

The functions that Verus checks are the ones that ship. The verification
flag, `verus_keep_ghost`, appears in `src/` only in these ways:

* Specifications and proofs that only Verus reads, in `formal/verus/`, and the
  declarations that include them.
* Verus contracts, which are attributes, and `proof!` blocks. Verus checks
  that a proof block cannot affect the code around it and erases it. The
  [Verus section](#verus-proof-of-the-one-change-successor) has the details.
  `transition.rs` is also compiled without the `iana` feature then, which
  changes nothing in it.
* A compiler feature for the whole crate in `lib.rs`, which the annotations
  need.

### Calendar and parser tests

[Boundary tests](../tests/audit.rs) exercise the public Unix conversion using
widened arithmetic. [Regressions](../tests/recurrence.rs) exercise multibyte
replacements and long inputs of the UTC DATE-TIME parser. The
[native audit](../design/audit.rs) enumerates all one million uppercase time
tokens on the Unix epoch date:

```sh
cargo test --locked --release --manifest-path design/Cargo.toml --test audit -- every_epoch_time_token --ignored
```

### COUNT and INTERVAL parsing

[Positive](../formal/Positive.lean) defines decimal value by positional
weights and proves a guarded left-to-right scan equivalent for any
length. The guard ensures both multiplication and addition stay within
2,147,483,647. The [profile](rfc5545.md#rule-bounds-and-set-operations)
requires a nonempty digit string and a positive result.

[Tests](../tests/periods.rs) check numeric boundaries and leading zeros of
the [Rust positive helper](../src/recurrence/rule.rs), also at the rule byte
limit. Correspondence of the Rust with the model is not proved.

### Clock selector items

For DATE, `ClockSelector.dateAxisExact` and `dateAxisLeap` in
[ClockList](../formal/ClockList.lean) prove that a split list produces
an empty axis exactly when every item is grammatical, including 60 for
seconds. The remaining list claims below describe the standalone and
timed profile. Binding and rebinding are tested in Rust.

[ClockSelector](../formal/ClockSelector.lean) models a single BYHOUR,
BYMINUTE or BYSECOND item under RFC 5545 §3.3.10. The proofs characterize
accepted values, unsupported second 60 and invalid items for every input
list. One or two digits are allowed, including a leading zero.

The Rust helper pads single digits with ASCII zero and calls the same
decimal_pair as the DATE-TIME parser.

[Integration tests](../tests/periods.rs) cover all decimal spellings and the
rejection of an empty part. Correspondence of the Rust helper with the model
is not proved.

[ClockList](../formal/ClockList.lean) proves that splitting on ASCII
comma accepts exactly one or more valid items joined by commas.
It characterizes the first error by a prefix of valid items. On
success the reference set enumerates the field domain
in strictly increasing order, including each selected number once.
Given any sorted permutation of the selected values, `normalize` proves
that collapsing adjacent duplicates yields exactly the reference list, in
order. The model does not cover Rust's split, collection, sort or
deduplication.
The [property tests](../design/properties.rs) exercise those operations
through public daily expansion and check diagnostic precedence separately.
Validation in context and composed parser correspondence remain open.

## Scalar functions compared with their models

`mise run proofs` generates ScalarCertificate from 1,161 calls to five Rust
functions. Rust supplies each value. Lean checks one theorem per call, that
its own definition gives the same value. All of them agree.

| Rust | Lean | Cases |
|---|---|---|
| `period::position_rank` | `Positions.rankContract` | 160 |
| `resolution::classify`, then `Policy::resolve` | `Resolution.resolve` | 525 |
| `calendar::days_before_month` | `Civil.before` | 224 |
| `period::first_index` | `Optimization.firstIndex` | 204 |
| `calendar::jan` | `Series.jan` | 48 |

`scalar_cases` in the [audit](../design/proof_audit.rs) lists the inputs,
chosen by hand for the branches, their boundaries and the edges of the
preconditions:

* Period sizes from 0 to 31,622,400, with positions 0, ±1, ±2, the size and
  one either side of it, the parser's limit and one past it, and the ends
  of i16.
* All 25 policy pairs before, inside and after a gap and an overlap. Each
  policy again at ten other shifts and at 12 inputs near the i64 and i32
  limits.
* Months 0 through 13 in 16 years, including years 0, −1 and 9999 and both
  i32 limits. Month 13 is the end of December, which cron asks for.
* Lower bounds before, at and after the seed and either side of exact
  multiples of the stride, up to the widest stride a rule allows. Then
  equality in `lower - seed + stride <= i64::MAX`.
* Years either side of multiples of 4, 100 and 400 of both signs.

rankContract quantifies over every natural number, so Lean cannot decide it
as written. Each case decides that `PreparedVisits.rank` gives the Rust
result and applies `PreparedVisits.translation`, which proves the contract
for that function. The theorem states the contract itself. The contract
admits one result for each input, so a wrong result has no proof.

A standalone [observer](../design/scalar_trace.rs) includes the production
sources to call the private functions. It stands in for the error and basis
types and a test counter, and reads a copy of `period.rs` whose `//!` lines
are plain comments.

Still trusted: the observer and its stand-ins, the encoding of inputs,
policies and results as Lean terms, and rustc's debug build of the sources.
The sample is finite, so a fault that shows only on other inputs passes.
The models have no machine range, so no case takes the `OutOfRange` branch
of `classify`. Tests cover it. Callers are outside this check.

## Trust boundary

The mathematical proofs rely on the Lean kernel, standard logical axioms
and execution environment. Human review connects the definitions to the
intended calendar and RFC semantics. The proofs provide no guarantee about
compiled Rust, timezone data or the rest of the recurrence engine.
[Scalar comparisons](#scalar-functions-compared-with-their-models) sample five
Rust functions. The
[Verus proofs](#verus-proof-of-the-one-change-successor) cover the source of
the functions they name and state their own trust and gaps, also for
[DST resolution and table lookup](#verus-proof-of-dst-resolution-and-table-lookup). Tests check the
[zone provider](#zone-provider-contract) separately.

## Dense IANA successor

[DenseSeek](../formal/DenseSeek.lean) proves minimality on a fixed
grid under a constant offset. For a stride of at most one day and a
seed at least a day before the lower bound, it bounds the visited
local labels between two days before and three days after that bound.
The debit theorem identifies the final period that a scan charges, by its
start. Rust no longer reports that debit. A successful shortcut costs one unit.

The Rust implementation requires an IANA snapshot, an unbounded plain
fixed rule and empty compiled inclusion and exclusion sets. It checks
for transitions over the extended neighborhood and falls back when
that check fails. The proof assumes the constant offset. It relies on
the pinned data, Jiff's transition iterator, absolute offsets below one
day and correct implementation of the arithmetic. Unit tests compare
3,060 combinations of lower bound and offset against a period-by-period
scan. Integration tests compare the answers of the optimized and
explicit-clock paths over a range of budgets across three zones.

## One-change IANA successor

[TransitionSeek](../formal/TransitionSeek.lean) extends the
[dense shortcut](#dense-iana-successor) to a neighborhood with exactly one
offset change. It models labels on the grid `seed + i * stride` and
resolves them with `Resolution.resolve` for all 25 policy pairs. Labels
below `t + min a b` have the image `l - a`; labels from `t + max a b`
have `l - b`; labels between fall in a gap or overlap. `runs` proves this
split. The closed form takes one `firstIndex` per branch.

* `sound` proves every value of the closed form is a resolved image at
  or after the cursor of some label with index in `[first, cap)`.
* `complete` proves no such image is smaller. Together they identify the
  least image, which is what the point collector retains.
* `fault_first` covers the rejecting policies. It defines the cutoff on
  reaching label `i` as the closed form over labels before `i` and proves
  the reported index is the first label whose error is relevant under
  `Relevance.needed`. When none is reported, no label has a relevant
  error.
* `enclosed` bounds every image by the label minus either offset.
  `window` proves the charged labels lie in `(lo-2d, lo+4d)` when the hit
  is within two days of the cursor. `DenseSeek.debit` identifies the last
  charged period, independently of the offset.

The Rust [Lattice::successor](../src/recurrence/transition.rs) requires an
IANA snapshot, an unbounded plain fixed rule with stride at most one day,
a seed at least a day before the cursor and empty compiled inclusion and
exclusion sets. The zone probe returns the change only if no other change
lies in `(lo-3d, lo+5d]`. With COUNT it accepts only policies under which
every label resolves and consumes one slot, and a seed at least a day into
the era. It declines when the hit is two days or more after the cursor.
The generic collector handles every declined call.

The proof assumes Jiff's ambiguous-time mapping agrees with `resolve`
for the two offsets around the change, which the tests check for every
accepted case. The [zone provider check](#zone-provider-contract) covers all
bundled zones. It found one hour in which Jiff is wrong, which the engine
corrects. Lean does not connect the closed form to `Debit.loop`.
[Verus](#verus-proof-of-the-one-change-successor) proves that the Rust
equals its own model of the loop. The [native comparison](../src/recurrence/transition_tests.rs)
checks each accepted reply against the collector without a work limit, and
that the public query gives it for one unit and not for zero. The default run covers New York and Lord Howe,
three rules, two seeds, 27 cursors and all 25 policies. The ignored full
sweep adds Apia (including the 2011 date-line jump), Kathmandu, Dublin's
negative daylight saving time and Troll's two-hour change, seven rules and
a seed at second 01 that places `h + 1d - 1` on a period boundary. It
accepts 160,050 calls, 9,405 of them policy errors, and declines 75 DAILY
calls with `Overlap::Skip`. The counted sweep accepts 27,130 calls, 7,056
of them exhausted. It starts Apia in December 2011 so that COUNT can end
before, during or after the date-line jump. Run it with
`cargo test --release --all-features --lib one_change -- --ignored`.
Deliberate faults in the error condition, boundary image, quota cap,
relevance bound and overlap branch each failed it when it was written.

## Verus proof of the one-change successor

[Verus](https://github.com/verus-lang/verus) checks the Rust body of
`Lattice::successor` against a [contract](../formal/verus/transition_spec.rs)
that was written without reading that body. Run `mise run verus`. It takes
about ten seconds and is part of `mise run verify` and CI.

The contract, in plain words:

* The reply equals that of a recursive model of the generic loop. The model
  covers a plain fixed grid, one offset change, one retained hit and no
  UNTIL, RDATE or EXDATE. It also counts the steps of that loop, but the
  function does not return them, so nothing is claimed about work.
* A hit is the least resolved image at or after the cursor over every label
  of the rule. A policy error is the first refused label that could still
  improve on the earlier hits. Only COUNT exhausts the rule. These restate the first clause without the loop.
* `None` is returned exactly when a premise fails or the next hit is two
  days or more past the cursor with no policy error before it. The premises
  are a stride of at most a day, a seed at least a day before the cursor, a
  cursor at least four days into the era and more than five days before its
  end, offsets under a day, and with COUNT a seed at least a day into the
  era and a policy under which every label counts.
* No arithmetic overflows.

The helpers `tick`, `index`, `least`, `earlier` and `consumes_every_label`,
and `period::first_index`, have their own contracts. `calendar::jan` equals
the floor-division formula for every i32 year, which fixes the value of
`END`. The [checks](../formal/verus/transition_checks.rs) are hand-derived
examples and lemmas about the contract itself. The
[proof](../formal/verus/transition_proof.rs) also shows that the label of a
reported error lies in `(lo-2d, lo+4d)`, as `window` does for a hit.

Not proved:

* That the model of the loop agrees with `collect_from` in
  [query.rs](../src/recurrence/query.rs). It was compared by reading, and
  the [native comparison](#one-change-iana-successor) tests it.
* That the call site meets `callable`, the preconditions. The same holds for
  the other callers of `first_index`. Verus does not check unannotated code.
* `Grid::lattice`, which builds the grid, and `Zone::neighborhood`, which
  finds the change. Faults there pass Verus.
* That the zone's local-time mapping agrees with two offsets around one
  change. See the exception [above](#one-change-iana-successor).

Trusted: Verus, the Z3 it bundles, the pinned rustc, and the specifications
in vstd for the core library methods used, such as `bool::then`,
`Iterator::all`, `Range::contains`, `min`, `max` and `cmp`.
`--no-cheating` rejects `assume`, `admit`, `external_body` and
`assume_specification` in this crate.

Annotations are attributes behind `cfg(verus_keep_ghost)`, which only Verus
sets. Ordinary builds drop them, need no extra dependency and never open
`formal/verus`, so the published package leaves those files out. Verus must
therefore run in the repository.

A new function is annotated the same way after it is listed in
[AGENTS.md](../AGENTS.md). Someone who has not read the body writes the
contract first. Then plant faults in the body and confirm that Verus rejects
them.

To upgrade, change the release and its Rust version together, since each
release needs one exact toolchain:

1. Download the new release archive and unpack it. Its `verus --version`
   names the toolchain.
2. In the `verus` task of [mise.toml](../mise.toml) set `version` and the
   `rust` version, and for each platform the `url` and the SHA-256
   `checksum` of its archive.
3. Run `mise run verus`. If a proof fails, repair the proof and leave the
   contract alone.

The task pins linux-x64, which CI runs, and macos-arm64. The macOS archive
has the same layout and Rust version, but nobody has run it here yet. If
macOS blocks its programs, the archive has `macos_allow_gatekeeper.sh`.

On any other platform `mise run verus` fails, and so does `mise run verify`,
which includes it. Rely on the CI job there, or use a linux-x64 container.
If the release has an archive for the platform, add a `platforms` entry with
its checksum. The other tasks do not need Verus.

## Verus proof of DST resolution and table lookup

`mise run verus` also checks two pure kernels against the
[resolution contract](../formal/verus/resolution_spec.rs) and the
[table contract](../formal/verus/zone_spec.rs).

* `classify` returns `OutOfRange` exactly when the label less either offset
  leaves `i64`, and otherwise the unique image, gap or overlap, with the
  images in order. `Policy::resolve` gives the stated result for each of the
  25 pairs of a gap and an overlap policy, at most two hits in increasing
  order.
* `Zone::new` validation returns each of its errors exactly on its condition
  and in its order of precedence. An accepted table has offsets under a day
  and changes at least two days apart.
* The binary search returns the number of changes at or before a tick.
* For such a table and a label at least a day inside `i64`, the lookup lists
  exactly the instants at which the table's clock reads the label.

Not proved: that `Zone` stores only tables that validation accepted, that
its methods pass labels inside that range, the code around the search in
`reading`, `change_after` and `overlap_transition`, the error conversion in
`apply`, and anything about IANA zones.

## Counted weekday cycles

[WeekdayCycle](../formal/WeekdayCycle.lean) proves weekday repetition
after seven DAILY periods for any interval, bounds the number of complete
cycles strictly before exhaustion and sums the debits and consumed
labels of equally populated blocks. The skip theorem proves equivalence
to the UTC debit loop for a pre-window prefix with remaining quota,
including empty periods and excluded candidates. It assumes the input
slots, the lower bound on the retained cutoff and one label at most
per period. Mapping the parsed weekday list to the Rust bit mask and
identifying these slots in the compiled collector are open obligations.

The [native test](../tests/audit.rs)
`counted_weekday_cycles_match_generic_at_any_budget` compares a rule
using the shortcut with the equivalent explicit BYSECOND rule at 34
budgets, four intervals, three weekday sets and five counts across
next, matches, between and resume. It includes RDATE and EXDATE.

## COUNT on a stable IANA successor window

The counted variant of the [dense shortcut](#dense-iana-successor)
only accepts PRE_TRANSITION. Unique labels, shifted gaps and earlier
folds all consume exactly one slot, even if two labels map to the same
instant. For a seed at least a day inside the era, projected prefix
instants cannot underflow. The stable-window check keeps the upper
end inside the era. A prefix label before the conservative search
envelope cannot reach the lower bound, even with an earlier offset
different from the current one. This assumes total IANA mapping in the
interior, including the availability of the transition for every gap.

[DenseSeek.counted](../formal/DenseSeek.lean) proves that given a first
eligible rank and its inclusion in the charged prefix, quota clips
the stop index to the smaller of the two bounds. The hit survives
exactly when its zero-based rank is below quota. Rust uses this only
for next, with no explicit sets or UNTIL. The implementation of those
premises remains outside the proof. Tests compare 3,744 calls with
the explicit-clock path across New York, Lord Howe and Apia, both
PRE_TRANSITION and LITERAL_CLOCK, including insufficient budgets.

## Counted uniform periods

No Lean theorem or Verus contract covers this skip yet. The evidence is
differential testing. Treat the argument below as a proof obligation.

The [collector](../src/recurrence/query.rs) separates seeking from
scanning. `Seek::choose` picks one seek for a rule. Each seek returns a
period index and the COUNT used before it. The periods it skips cost no
work. The contract of each seek is stated at its method. `Scan::visit` then
searches one period at a time in a single loop, and `Scan::candidate`
examines one label of it. Neither depends on the seek. `Candidates` says
which labels a period can hold: one tick, a tick on the days of a
weekday mask, or a calendar product. It is separate from the seek so that it can be fixed for a given rule. Rules in elapsed time
step by instant and have a scan of their own, `Plan::step`.

`Scan::seek_uniform` skips whole periods of a counted rule when
[RRule::uniform](../src/recurrence/rule.rs) holds. The first period is
visited before the seek because DTSTART clips it. That visit can also
end the scan or fail. A cursor restart at a later period seeks from there,
so that a page of a uniform rule never needs more work than `resume`. The
weekday cycle skips only from DTSTART. A cursor written by hand can name an
early restart, and its page then scans what `resume` skips. The candidate
count is read from the second period or the restart. Every later period that
ends at or before the lower bound less the largest offset holds that many candidates, all at or after DTSTART
and all before the window. The skip costs one unit if it has to evaluate
that period, and each skipped period spends one COUNT slot per
candidate. It stops one slot short of COUNT so the ordinary guards handle
exhaustion. Explicit exclusions do not affect COUNT and skipped labels
precede the window, so explicit sets do not disable it.

The predicate rejects BYMONTH, BYYEARDAY and BYWEEKNO. It accepts
WEEKLY without ordinals, DAILY without date selectors, MONTHLY with
BYMONTHDAY of one sign through 28 or ordinal BYDAY of one sign through
4, inherited month days through 28 and YEARLY without date selectors
away from February 29. Clock selectors and BYSETPOS keep the count
constant because every such period has the same number of dates.
In a zone the skip needs an IANA snapshot, PRE_TRANSITION and a seed
at least a day inside the era, as for the
[counted dense shortcut](#count-on-a-stable-iana-successor-window).
The weekday cycle skip now runs under the same zone conditions.

[UTC](../tests/audit.rs) and [zoned](../tests/recurrence.rs) tests
named `counted_uniform_periods_match_generic_at_any_budget` and
`counted_zone_skip_matches_generic_at_any_budget` compare each
accepted shape with the same rule listing all twelve months, which
selects the same dates and disables the skip. They cover budgets
on both sides of the first success across next, matches, between and resume,
with RDATE and EXDATE, both built-in policies and starts in a gap and
a fold. Rejected shapes such as a fifth weekday or mixed ordinal signs
are included to show they still agree.

## Offsets near a window

No Lean theorem or Verus contract covers this seek. The
evidence is the argument below and tests. The existing proofs did not change.
Their models use supplied offset bounds or the plain successor.

A scan skips the labels before its `floor` and ends at a label from which on
no instant can precede the cutoff. Both need bounds on the offset. Those of
an IANA zone are a day on either side. `Neighborhood::offsets` in
[zone.rs](../src/recurrence/zone.rs) gives closer ones at a UTC instant `t`,
as `(min, max)`, for sub-daily rules in local labels:

* No label before `t + min` has an instant at or after `t`. With `t` the
  start of the window this is the floor.
* No label from `t + max` on has an instant before `t`. With `t` the cutoff
  this ends the scan.

An instant here includes both sides of a gap, so a policy error that a
skipped label would raise is not relevant either.

The argument uses the zone probe of the
[one-change successor](#one-change-iana-successor). It gives one offset for
all of (lo-3d, lo+4d], or a single change from offset a to b at instant c
with no other in (lo-3d, lo+5d]. Take a label x and the difference
w = |b - a|.

* With one offset o every label x has the single instant x - o.
* An instant of x is x - a before c, x - b from c on, or lies in a gap with
  both sides x - b < c <= x - a.
* If t < c - w, take `min = max = a`. An instant x - b >= c would need
  x >= c + b > t + a, so x is not before `t + a`. A gap label from `t + a` on
  is at least c + a, so its lower side x - b is at least c - w > t.
* If t > c + w, take `min = max = b`. An instant x - a < c would need
  x < c + a < t + b, so x is not from `t + b` on. A gap label is less than
  c + b, so its upper side x - a is less than c + w < t.
* Otherwise the least and greatest of a and b hold for every instant.

All of these instants and changes are within two days of t. The stop bound is
therefore used for a cutoff up to two days after the start of the window, and
the bounds of the whole zone after that. The probe declines two changes
close together and the ends of the era, and the scan then uses the bounds of
the zone for everything.

A cursor of a counted rule names a restart by the bounds of the zone, and
cursors do not change. `Scan::approach` therefore seeks a second time, from
where `Scan::seek_uniform` ends. It applies to plain
counted rules whose prefix [can be skipped](#counted-uniform-periods), so
each skipped period spends one COUNT. It reports the skipped periods that a
visit of each would have kept as restarts. They are a fixed number of periods
apart, because the periods are equally long, and at most about 32 of them lie
within the bounds of the zone.

[nearby_tests.rs](../src/recurrence/nearby_tests.rs) checks the two statements
on the mapping of labels around the changes of eight zones, and that the
bounds are not wider than needed away from a change. It also compares
between, resume, matches, the scan of next and cursor pages with a
`Zone::new` table of the same changes, which has no such probe, under all 25
policies with COUNT, UNTIL, RDATE and EXDATE. `mise run sweeps` runs the full
set of 1,029,000 comparisons. [The collector
comparison](testing.md#collector-comparison) covers 20 zones against an engine
without this seek, and it compares cursors as text. Seven deliberate faults in
the bounds, among them a seek one second late, a stop one second early, no
margin at the change and bounds used too far from the cursor, each failed both.
So did three in the restarts.

## Cron cycle and cross-format sets

[Sources](../formal/Sources.lean) proves that clipping each member before
merging preserves the bounded result after exclusion. It also covers
projection, minimum selection, retry and exhaustion for lists of sources.

[CronCycle](../formal/CronCycle.lean) proves the shared guarantees that
cron search and `RecurrenceSet` rely on.

* `length_period`, `before_period`, `ordinal_period` and `valid_period`:
  adding 400 years preserves month lengths and validity and shifts every
  ordinal by 146,097 days. `weekday_period` shows that the shift preserves
  the weekday. With `Series.cycle` and `Gregorian.leap_period` this is the
  400-year periodicity of the civil calendar.
* `horizon`: a predicate invariant under a positive shift `C` that holds at
  or after a cursor holds within `C` of it. Cron fields without a year
  depend on the month, day, month length, weekday and clock only, so a
  search may stop one cycle after its start. The correspondence between
  the Rust field predicate and this invariance is argued from the code and
  tested, not proved.
* `horizon_back`: the same before a cursor. It lets the search of
  `CronPlan::previous` stop one cycle before its start.
* `least_greatest`, `least_greatest_gap`, `greatest_least` and
  `greatest_least_gap`: the [round trips](cron.md#previous-occurrence) of
  `next` and `previous`, for any set of instants. That `previous` returns the
  greatest member is tested against the model, not proved.
* No proof covers the step by which a cron search passes over
  [labels that its window does not need](cron.md#labels-that-a-window-needs).
  It is tested.
* `union`: the least of two exact successor oracles is an exact successor
  oracle for the union. `loop_found` and `loop_none` show that taking the
  union's successor and skipping excluded instants returns exactly the
  least element of the difference above the cursor. It reports no element
  only when none exists, and fuel exhaustion is reported separately. This
  models `RecurrenceSet::next` with the member plans as oracles; the
  plans' own correctness is covered by their models and tests.

## Temporal specs

[Temporal](../formal/Temporal.lean) models the set that a
[Temporal spec](temporal.md) denotes and the search that `SpecPlan` makes.
Instants, labels and field values are integers. The map from labels to
field values and the relation from labels to instants are parameters.

Intervals. `wait` is `(phase - t) mod every` with a nonnegative remainder,
as in `Interval::wait`.

* `member_mod`: an instant is `n × every + phase` for some integer `n`
  exactly when its difference from the phase is a multiple of the period.
* `wait_range`: the wait is at least zero and below the period.
* `wait_member`: the instant after the wait is a member.
* `wait_gap` and `wait_least`: no member lies before it, at or after the
  start of the wait. It is therefore the least one.
* `wait_zero`: the wait is zero exactly at the members.

Ranges.

* `last_max`: the normalized end is the larger of `start` and `end`.
* `values_exact`: a range selects `start + k × step` for each `k ≥ 0` up to
  the normalized end, with a step of zero read as one.
* `start_selected`: `start` is always selected.
* `values_bounds`: every selected value lies from `start` through the
  larger of `start` and `end`.
* `valid_within`: a range that passes validation selects only values of its
  field.

Calendars.

* `selects_none`: a field selects nothing exactly when its list of ranges
  is empty. `Calendar::never` tests the selected values, and the profile
  speaks of the list.
* `never_accepts`: a calendar with an empty field other than the year
  matches no label.
* `never_exact`: leaving such a calendar out of the search loses nothing,
  for any zone relation and label bound.

Spec and query. `Spec.occ` is the set in the profile. An `exact` search
returns the least element of a half-open window, or none if there is none.

* `no_inclusions`: a spec with no calendar and no interval is empty, which
  justifies `KnownEmpty`.
* `occ_window`: clipping a window to the bounds and then taking the union
  minus the exclusions gives the occurrences in the window.
* `interval_exact`: `Interval::first_in` is an exact search.
* `exact_oracle`, `fold_oracle` and `included_oracle`: the least hit over
  exact member searches is an exact successor of their union in the window.
  This folds `CronCycle.union` over the list of members.
* `first_found` and `first_none`: taking that hit and retrying strictly
  after each excluded instant returns the least occurrence in the window.
  It reports none only when the window has none. These instantiate
  `CronCycle.loop_found` and `CronCycle.loop_none` for the clipped window.
* `next_correct`: with the window that `SpecPlan::next` uses, the result is
  the least occurrence strictly after the cursor, and `Exhausted` means
  that none is later.

Cron strings. [TemporalCron](../formal/TemporalCron.lean) covers the
members written as [cron strings](temporal.md#cron-strings), after
parsing. A field is its list of items, an item is `lo`, `hi` and `step`,
and `@every` is two numbers of nanoseconds. The theorems about weekday
items assume `0 ≤ lo ≤ hi ≤ 7` and `step ≥ 1`.

* `item_exact`: an item selects the values from `lo` through `hi` whose
  distance from `lo` is a multiple of `step`.
* `weekdays_exact`: a weekday item selects `d` exactly when `d ≤ 6` and
  its progression holds `d`, or holds 7 and `d` is 0.
* `weekdays_range`: the selected weekdays lie in 0 through 6.
* `full_week`: `1-7` selects all seven.
* `server_sunday`: Temporal server 1.33.0 makes the range 1 through 6 from
  `1-7`. That range does not select Sunday, and the item does.
* `server_exact` and `server_difference`: the server's ranges select the
  same weekdays as the item for every other `lo`, `hi` and `step`, and
  `1-7` with step 1 is the only exception. This compares single items. In
  a list, another item can still supply Sunday.
* `fields_calendar`: the field form accepts the labels that a structured
  calendar accepts, with one range for each folded weekday.
* `fields_times`: the two therefore have the same instants, for any zone
  relation and label bound.
* `every_valid`: an interval of at least one second truncates to a period
  of at least one, and the reduced phase is at least zero and below it.
* `member_phase` and `every_member`: reducing the phase modulo the period
  leaves the set unchanged.
* `every_exact`: `Interval::first_in` with the reduced phase is an exact
  search for the period and the phase before reduction.
* `cron_exact` and `cron_next`: cron members can be appended to any
  members with exact searches, and the result of `next_correct` holds for
  the whole spec. `cron_next` instantiates that theorem.

The following is not proved.

* The correspondence between the Rust code and these definitions. It is
  argued from the code and tested, with properties against the
  [independent model](../design/temporal_reference.rs) and recorded server
  results. The bit sets that hold the selected values and the 64-bit
  arithmetic are part of that argument.
* The calendar searches and the exclusion test. The theorems assume that
  each calendar search is exact and that the exclusion test is correct.
  Calendars use the cron field search, which rests on `CronCycle.horizon`
  and the tests of that search.
  The same is assumed of the search for each field-form cron string.
* Reading a cron string. The grammar, the names, the zone prefix, the
  comment and the checks on `@every` are tested only. A `@every` phase
  below the interval is not a hypothesis, because no theorem needs it.
* The server's code. `serverRanges` is transcribed by hand from
  `makeRange` in the server's calendar.go, over unbounded integers.
* Zone resolution. Calendars share the code path of cron and RRULE labels,
  and [Resolution](../formal/Resolution.lean) and
  [Relevance](../formal/Relevance.lean) cover its model. Errors from the
  Error policies are not modeled here.
* Work accounting. The loop has fuel, and running out of it is reported
  separately. The fuel is not the Rust budget, and no theorem bounds it.
* `SpecPlan::matches` and paging. They are tested only.
