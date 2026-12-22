# Verification report

## Anneal snapshot

The Anneal experiment is frozen at `e4a1b27` on `archive/anneal-experiment`.
Except for the [targeted seek capture](#targeted-seek-capture), Anneal
results in this report and the conformance matrix describe
individual captures made during the experiment. The snapshot preserves
the sources and replay instructions. It does not certify that every proof
was rerun together at that commit. CI checks the core Lean model.
Anneal and Kani are manual checks.

The most useful examples to revisit are the three public Gregorian
functions and the Unix conversion helpers. Some captures share dependencies
with internal helpers, so the archive retains the complete proof tree.
The proofs concern selected MIR on a pinned nightly with optimization
disabled. A symbolic interpretation of selected blocks, such as policy
dispatch, has a narrower scope than a full function execution theorem.
Neither establishes correctness of a native release binary.

Keep production code independent of extractor limitations. A refactor can
retire a capture without preserving its old control flow. To claim current
coverage, rerun the relevant capture and record the source revision,
toolchain, theorem and assumptions. Reassess broader use when optimized
call graphs can be checked and replayed routinely.

## Core model checks

With [Elan](https://github.com/leanprover/elan) on PATH, run this from the repository root.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test proof_audit -- --ignored --nocapture
```

The [Rust audit](../design/proof_audit.rs) compiles 87 core modules and six generated modules with
Lean 4.35.0 and warnings as errors, replays them with leanchecker and sends
785 core theorems, 921 generated theorems and their dependencies through
leanexport to con-ron
in verified mode. It checks each name occurs as a theorem in the export.
Only propext, Classical.choice and Quot.sound are permitted as exported
axioms. Keep top-level `theorem NAME` headers and fully qualified namespaces
for discovery. This check excludes the separate Anneal experiment.
Both checkers consume definitions supplied by the same toolchain.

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
the verified leap predicate. Run `cargo test --locked --release --lib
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

`cargo kani --harness week_start_partition` checks that the Rust week
start has the requested weekday and contains the input day for all
seven starts and days −366 through 3,652,428, including adjacent
January 4 anchors. The pinned Anneal extractor rejects i64::rem_euclid.
A diagnostic capture succeeded with week_start stubbed. This does not
establish correspondence of the full Rust computation with Lean.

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
captured control flow of `RRule::selects`. Lookup assumes standard membership
and binary search contracts on the appropriate tables.

For rules without BY selectors, [Ranked.plain_date_selection](../formal/Ranked.lean)
reduces the date predicate to four cases. SECONDLY through DAILY accept
the day. WEEKLY requires the same weekday, MONTHLY the same day number
within the month, and YEARLY the same month and day. Replay the matching
[production predicate check](../src/recurrence/rule.rs) with Kani 0.68.0.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani plain_date_selection -- --ignored
```

The check ranges over all seven frequencies, every pair of civil day
indices and arbitrary labels with month 1–12, day 1–31 and any i32 year.
It includes inconsistent labels. Relating a given label to its day index
requires correct date conversion. The fixture fixes interval one and
Monday week start, with no COUNT or UNTIL. The production predicate
ignores these parameters for this fixture. The Lean and Rust contracts
are matched by inspection. Explicit selectors remain outside this check.

[Clipping.scan_contract](../formal/Clipping.lean) lifts agreement with
`DateSelection.test` on supported day indices to equality of the ordered
day lists. `scan_expansion` carries this equality through the clock product
and any finite prefix of periods, preserving all other rule fields.
Agreement of the Rust predicate with the lookup model is a premise.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani month_intersection -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test reference monthly_intersection_over_gregorian_cycle
```

Kani checks the monthly Rust predicate with independently omitted or
singleton BYMONTH, BYMONTHDAY and BYDAY, including signed ordinals.
It allows any supported day index independently of the valid Gregorian
label, and any anchor day number from 1 to 31. The expected predicate
counts earlier and later days in the original month. The harness uses
Rust month lengths and assumes the correspondence to Lean by inspection.
The public range test covers one multi-value intersection from 2000
through 2399 using Chrono to enumerate months and weekdays. Arbitrary
selector lists and other frequencies remain outside this Kani check.

`DateSelection.yearly_contract` proves the yearly harness formula
against `Candidates.dates` for one BYDAY entry, optional singleton
BYYEARDAY, and either no BYMONTH or a singleton matching the candidate.
The ordinal counts weekdays in the whole year without BYMONTH and in
the original month with it, before intersection with BYYEARDAY.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani year_ordinal_scope -- --ignored
cargo test --locked --lib yearly_representative_dates
cargo test --locked --manifest-path design/Cargo.toml --test reference yearly_weekday_scope_over_gregorian_cycle
```

The yearly Kani check covers 14 representative years, one per January 1
weekday and leap status. `DateSelection.yearly_reduction` proves that
every supported civil date has a representative with the same date
selection result for YEARLY with explicit BYDAY and no BYWEEKNO. This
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

The Rust harness allows a valid month and day label independently of
the offset inside its year. It uses the same date for anchor and candidate
and assumes the January and month-length helpers agree with Lean. The
formula translation is manual. Rust measures from the January boundaries.
Lean rewrites the year offset and width to those differences. The harness
assumes 365 or 366 days and in-range January and candidate indices.
The native range test enumerates the
first Saturday, last Friday, 53rd Sunday and 53rd Monday from the end
over 400 years, both annually and within January, February and December.

### Numeric selector tokens

[SelectorToken](../formal/SelectorToken.lean) defines the decimal grammar
of BYMONTH, BYMONTHDAY, BYWEEKNO, the numeric prefix of BYDAY, BYYEARDAY
and BYSETPOS under RFC 5545 §3.3.10. The model accepts a nonzero magnitude
in range, optionally signed except for BYMONTH. Width applies after the
sign. The first four productions allow one or two digits and the last two
allow one to three digits. A missing BYDAY prefix is handled separately.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani selector_token -- --ignored
cargo test --locked --test periods selector_numeric_grammar
```

Lean proves successful decoding, rejection and the four-byte bound on
accepted tokens. Kani compares the production Rust `number` and `ordinal`
results with an independent decimal fold for ASCII lengths zero through
five, covering all supported limits. It compares values and rejection,
ignoring diagnostic text. Longer tokens necessarily exceed the width
after removing at most one sign. This last observation about Rust is by
inspection. Token extraction, part dispatch and the translation of the
oracle to Lean remain manual. Public parser tests exercise all six parts,
including omitted weekday ordinals, signed zero, padding and malformed
lists. They do not establish arbitrary list parsing correspondence.

### Weekday tokens

[WeekdayToken](../formal/WeekdayToken.lean) proves that splitting off
the final two uppercase bytes accepts precisely a weekday name with an
optional signed ordinal under §3.3.10. A stored zero represents only an
omitted ordinal. Every explicit rank has magnitude 1–53. The proof
discharges `DateSelection.validKeys` for any weekday table whose entries
originate in successful decodes, regardless of order or duplication.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani weekday_token -- --ignored
cargo test --locked --lib weekday_name_dispatch
```

Kani checks the production weekday decoder on all ASCII strings of length
zero through six, including the first length beyond the grammar. The
oracle matches numeric byte pairs and reuses the separately checked
`number` helper for nonempty prefixes. It compares rejection and returned
keys. The link to Lean is manual. Native parser tests exercise all 2,704
ASCII letter pairs, including mixed case, and check ordinal handling for
BYDAY and rejection for WKST. The uppercase conversion and construction
of arbitrary lists from submitted text remain outside the proof.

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
cargo test --locked --manifest-path design/Cargo.toml --test kani date_probes -- --ignored
cargo test --locked --lib date_probe_equivalence
```

The [Kani harness](../design/date_probes.rs) compiles the extracted
`RRule::selects` body against symbolic membership tables. It checks all
seven frequencies, independent flags and answers, and rejects unexpected
lookup keys. Synthetic labels encode the January weekday, year and month
lengths, year offset and positive and negative week ranks for 52- or
53-week years. The anchor preserves only weekday and month/day equality.
This checks control flow and probe selection under those substitutions.
Source extraction, the calendar encoding and translation of the expected
predicate to Lean are trusted. It assumes sorted lists and standard
membership contracts. Equivalence to the compiled function with real
dates and vectors is open. The native test compares six parsed rules
with reduced lists on every date in years 1–28, keeping one nonmatching
entry when a nonempty list misses every probe.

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

The [Rust query checks](../src/recurrence/query.rs) can be replayed with
Kani 0.68.0 on the 64-bit target.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani query_ -- --ignored
```

For arbitrary representable instants and machine-sized limits,
`query_windows` checks cursor, range and page-size error precedence,
exclusive resume, the half-open interval and one extra lookahead item.
`query_points` checks the known-empty shortcut, strict next and single
tick membership, including the upper sentinel. Both check work forwarding
and propagation of a forced budget error. The collector stub records
arguments and rejects a second request. The window check selects either
a plain SECONDLY plan or a rule-free plan, both without a zone. The
point check uses a rule-free plan and a stub for explicit set emptiness.

`query_page_conversion` supplies zero to two ordered hits through the
two-entry set model. For every legal size, it checks successful page
conversion, lookahead removal and cursor selection for both entry points.
The window starts at zero and ends after the larger symbolic timestamp.
These checks assume the Kani translation, stubs and solver. They leave
collector execution and conversion of larger result sets open.

`query_point_outcomes` checks the Rust `next` and `matches` wrappers with
a plain SECONDLY rule or no rule, independently varying whether the plan
has explicit additions. A stub supplies an empty result, any one hit in
the requested interval, or a budget, range, gap or overlap error. It records
the range, capacity and work and rejects a second call. The check covers
the known-empty shortcut, exhaustion, successful conversion and error
propagation. It does not establish which response the collector produces.
The two-entry set model holds at most one hit here.

The point harness uses ordinary Rust destruction. Its reply register
starts at `i64::MIN`, outside the encoded response range. It checks the
initial marker, the stored reply and zero capacity of the fixture's
empty additions vector. These checks guard against a Kani 0.68.0 issue
observed before the query ran. With a zero-initialized register, the
counterexample assigned the reply value to empty vector capacities and
later reported deallocation failures. The following standalone input
reproduced the capacity failure with `kani repro.rs` on the pinned setup.

```rust
use std::sync::atomic::{AtomicI64, Ordering::Relaxed};
static REPLY: AtomicI64 = AtomicI64::new(0);
#[kani::proof]
fn probe() {
    let r = kani::any::<i64>();
    REPLY.store(r, Relaxed);
    let v = Vec::<i64>::new();
    assert!(v.capacity() == 0);
    assert!(REPLY.load(Relaxed) == r);
}
```

Changing only the initializer to `i64::MIN` made this check pass. Native
debug and optimized runs with the witness value 1 passed with the original
initializer. The exact cause in the verification toolchain remains open.
The same standalone check failed with `AtomicUsize` and a symbolic
`usize` value when initialized to zero and passed with `usize::MAX`.
The query, timezone and calendar harnesses use nonzero static initializers
as a precaution. The month conversion counter is explicitly reset to
zero at harness entry. These changes affect verification builds only.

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

The separate [collector harness](../design/collector.rs) includes the
production query, timezone and policy sources unchanged in a standalone
Rust 2021 translation unit. Run with the same Kani version.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani collector_ -- --ignored
```

`collector_points` executes `Plan::collect`, `next` and `matches` for two supplied
strictly increasing UTC ticks. Each is the sole candidate at the start of
its period. DTSTART equals the first tick, COUNT is one or two and the
rank shortcut is disabled. The compiled plan may have one explicit date
and one exclusion, including coincidences. A value of −1 represents
absence in the harness only. For every civil cursor and 64-bit work
budget the oracle takes the minimum eligible set member and computes
the exact debit threshold from the two period starts and the visible
explicit date. This checks clipping after COUNT, displacement, duplicates,
exhaustion, membership and budget errors. The runner requires both
result assertions and seven reachable witnesses.

`collector_fold` checks strict next and the work threshold when both
local ticks fall in one overlap. Each starts its own supplied period.
The initial offset is 2 through 86,399 seconds, the new offset is zero
and the repeated interval and both images lie inside the civil domain.
COUNT is one or two, the overlap policy emits both images, and there
are no explicit additions or exclusions. The first local tick can have
a later UTC image than the second tick's earliest image. The check
requires witnesses for that displacement, both images under COUNT one,
the final image and a budget failure after a hidden group.

[Resolution.fold_successor](../formal/Resolution.lean) proves the
chronological case split for arbitrary integer offsets from the inverse
clock relation. The Kani oracle manually specializes it to the zero
final offset and adds the expected work threshold. The
[native test](../tests/audit.rs) checks both exact and insufficient
budgets with parsed SECONDLY rules at four overlap widths.

`collector_gap` checks strict next for three supplied singleton periods
with COUNT two. The offset increases from zero by 1 to 86,399 seconds.
A valid seed precedes one nonexistent label and a valid final label.
The transition is far enough from both civil limits for either shift.
The check varies all five gap policies, every representable cursor and
every 64-bit work budget. A skip leaves quota for the last period.
A shifted duplicate still uses quota. A backward shift may displace
the retained seed. The error policy can fail even for a gap before the
cursor, since COUNT requires history. The final civil cursor bypasses
collection. Seven witnesses exercise these policy and debit decisions.

[Relevance](../formal/Relevance.lean) proves the two counted images
or error for arbitrary offsets, the rejection cutoff at a retained seed,
and the strict successor of an unordered pair. The Rust oracle manually
combines these laws with the budget threshold. The
[native test](../tests/audit.rs) uses parsed rules with three interval
lengths and checks both sides of the budget threshold for every policy.

`collector_until` checks strict next with a single repeated label, both
images enabled, a UTC UNTIL at or after the earlier image, and one
explicit addition beyond both the bound and the overlap. The offset
falls from 1 through 86,399 seconds to zero. The oracle compares each
image independently to the inclusive bound. It charges for the visible
addition and for one period exactly when the cursor precedes UNTIL.
This cost assumes the supplied grid seeks to period zero. The check
does not verify the production seek algorithm. Six witnesses cover both
inclusive endpoints, an interior split, the explicit-only suffix,
exhaustion and an insufficient budget.

[Denotation](../formal/Denotation.lean) proves UTC and civil membership
for arbitrary finite periods, resolved images and exception sets.
`after_until` proves that the ordered suffix strictly after a cursor
at or beyond UTC UNTIL equals the suffix of explicit additions after
exclusions. A civil bound applies to local labels before projection.
The [midnight test](../tests/audit.rs) checks UTC, floating and DATE
bounds across the same overlap with an inclusion and an exclusion.

`collector_page` checks the production `between`, `resume`, page conversion
and collector for one repeated label under COUNT one. Both UTC images
are enabled. The offset falls from 1 through 86,399 seconds to zero.
The query varies over all valid windows, in-window resume cursors,
permitted page sizes and 64-bit work budgets. The oracle filters the
two inverse images, then checks items and continuation independently.
A nonempty window costs one visit if its end exceeds the earlier image,
even when neither image survives lower clipping. The harness models
the result vector by two ordered optional entries and asserts that the
iterator supplies no third item. Seven witnesses include a trimmed
pair, a full terminal page and resumption between the images.

For arbitrary finite expansions, `Query.merge_pages` proves that taking
a page of size n and resuming with size m yields the same items and
continuation as a request for n + m, provided the first page has a
cursor and all requests succeed. It makes no equality claim for work
costs. The [fold pagination test](../tests/audit.rs) varies the second
page size with interleaved images, duplicates and exclusions.

**Collector dispatch at the first period**

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani collector_dispatch -- --ignored
```

The [Kani harness](../src/recurrence/query.rs) calls the production
collector with zero work, empty explicit sets, a one-hit cap and a lower
bound one second before the fourth nominal hit or one second before
the fourth period start. For SECONDLY both coincide since the period
origin is the seed, as in [Seek.index](../formal/Seek.lean). For wider
grids the two lower bounds straddle a period start. It checks the first period
index and whether COUNT is already exhausted before the first debit.
The five fixed frequencies use interval three, Monday week start and
DTSTART at second 17 of day zero. COUNT is absent or any positive signed
32-bit value. The zone is absent or fixed at −17 seconds. All 256
presence masks for the eight selector lists in `RRule::plain` are covered,
including combinations the parser would reject. BYSETPOS is empty.

The harness supplies a plan directly, substitutes the day-zero date,
uses the two-entry set model and records the index at `Grid::period`.
The probe returns a synthetic period with a start before the cutoff
to isolate the quota guard. Reaching product generation fails the check.
Real period bounds, parsing, zone binding,
candidate generation and later visits are outside this check.

**Ranked next through candidate generation**

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani ranked_next ranked_weekly -- --ignored
```

[ranked_next_through_daily](../src/recurrence/query.rs) exercises the
production UTC grid, plain candidate calculation, collector and strict next for plain SECONDLY
through DAILY at interval one. The seed is second 17 of day zero and
the cursor is one second before the third nominal hit. COUNT ranges from
1 through 2147483647, work spans usize and EXDATE may remove the third
hit. There are no additions. Skipping two hits costs zero. Visiting the
third costs one unit even when excluded. Only an exclusion with COUNT
at least four requires a second debit to return the fourth hit.

The check supplies a plan, uses the two-entry set model and substitutes
January 0001 date conversion with an assertion that each day is in range.
The separate `ranked_next_weekly` harness checks the same assertions for
WEEKLY with a Monday week start. Plain fixed periods use the seed plus
the period index times the stride, with no date scan. The native test
`ranked_weekly_inherits_seed_weekday_across_every_week_start` checks all
seven week starts, including a clipped initial week with WKST=TU.
The [native regression](../tests/audit.rs) covers the same boundary via
parsing and compilation for five fixed frequencies including WEEKLY,
two seeds and five COUNT values. These cases leave arbitrary cursors,
other intervals and general filtered traversal open.

`collector_ranked` runs the production Grid constructor, rank calculation,
period lookup, collector and strict next together for plain UTC SECONDLY
rules with interval one, valid COUNT and up to one EXDATE. There are no
additions. The runner extracts the grid definitions directly from
`period.rs` on each run. Calls to calendar-month or week helpers fail
the check. The harness supplies a plain rule. Grid::plain_tick computes each
candidate. It bypasses date conversion, parsing and compilation.

The oracle intersects [seed, seed + COUNT) with the civil domain and
the strict cursor suffix, then removes the excluded second. Each
attempt costs one unit, including an excluded hit. A second attempt
is necessary only when the first hit is excluded and another remains.
Six witnesses include a retry beyond two billion seconds, insufficient
budget, and exclusions at the COUNT and civil boundaries. A
[native test](../tests/audit.rs) exercises the distant retry with parsed
rules and the production candidate generator.

`collector_civil` connects production SECONDLY seek, period construction,
zone lookup, policy resolution and strict next for floating UNTIL.
The interval is one second. A single transition changes the offset
between zero and a positive width below one day. The seed precedes the
transition. The first queried second is any label inside the gap or
overlap and UNTIL includes that label or ends one second earlier.
A compiled addition follows the affected interval. Every work budget
and all five relevant choices for each transition direction are checked.
The unused half of the policy pair is fixed by the relevant choice.

The earlier inverse precedes the window. The later inverse equals the
first queried second. A gap shifted to the transition remains visible
only at the first missing second. The oracle charges one unit for the
addition and one for the label exactly when included. Six witnesses
exercise rejection, budget precedence, a surviving later image and
a transition behind the cursor. The harness supplies the compiled plan
and uses Grid::plain_tick. CaDiCaL checks an unwind bound of three with
unwinding assertions enabled. The [parsed test](../tests/audit.rs) exercises
all 25 pairs with production candidate generation and a distant seed. The link
to `Seek.civil_policy` is a manual translation of this restricted case.

The five supplied-grid checks trust their period streams. All seven
standalone checks trust a two-element ordered set model (including
transient overflow), the standalone types,
Kani and its solver. The two-element bound is asserted at insertion.
Parsing, compilation, general period generation, longer streams, general zones,
general page conversion and the translation of the mathematical specification
into the Rust oracle remain open. The [native matrix](../tests/audit.rs)
exercises 2,000 queries with parsed SECONDLY rules and real collections.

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

The [duplicate guard](../design/part_duplicate.rs) check compares the
extracted Rust discriminant search with an explicit tag membership mask
for any incoming part and zero through 14 prior parts. It assumes the
same payload abstraction as assembly and a faithful decoded prefix.
The tag mapping and source extraction are trusted. This check does not
compose token decoding, appending to the prefix and early return.

[Rust tests](../design/properties.rs) check error precedence for all 14
names and compare occurrences and source preservation for shuffled,
lowercase 13-part rules with either bound. Concrete Rust dispatch and Rust
error strings remain outside the model.

Given prebound FREQ and defaults, PartScan proves that folding distinct
decoded parts writes each supplied payload, retains all absent fields and
FREQ, and yields the same fields for every permutation. Option wrapping
for COUNT and UNTIL is represented by supplying the wrapped payload.
The [Kani harness](../design/part_assignment.rs) checks the extracted defaults
for arbitrary source and frequency, then one arbitrary
iteration of the extracted Rust assignment loop against a field-by-field
postcondition for all 14 variants. It models vectors, finalized selector slices and source strings
as opaque 64-bit identities (zero for empty vectors) and Instants as
signed seconds. Vector-to-slice conversion preserves the payload by assumption. Extraction,
representation and the translation between postconditions are trusted.
The extracted frequency lookup must return the first frequency or the
missing-FREQ error for every slice of zero to 14 symbolic parts, including
repeated names. Fourteen covers the entire distinct-name domain before
semantic validation. The reference scans backwards, overwriting each hit.

[Assembly](../design/part_assembly.rs) checks frequency lookup, defaults
and the full assignment loop together, from the return of syntax to the
first applicability check. An independent reverse lookup per field gives
the first FREQ and last value of every other supplied field. For distinct
tags these are the unique payloads in PartScan. Repetitions in this check
exercise a larger input domain than syntax permits. The check uses all
lengths through 14, symbolic payloads under the same identity abstraction
and a copied slice iterator in place of consuming a vector. It trusts
iteration order and payload preservation. The native yearly_field_assembly
test exercises 44,032 real parser inputs with fixed payloads, every subset
of eleven optional fields, no bound or either bound and each position for
FREQ. It checks every stored field or the lone BYSETPOS error.

The part_assignment harness checks the extracted name match on all 14 uppercase
names plus UNKNOWN, crossed with the seven frequencies, MO, 1 and 1MO
and both DATE flags. Successful decoder stubs encode numeric limits,
sign permissions and clock flags as payloads. This checks routing,
including the WKST length guard on these inputs.

[Decoder failure probes](../design/part_failure.rs) check the extracted
match for all 13 names that delegate decoding, both DATE flags and every
ASCII value of 1–16 bytes. The stub error records the decoder family,
slice pointer and length. Kani checks that the entire supplied value
reaches the expected decoder and its error survives unchanged, except
when WKST rejects the length before decoding. The list stub fails at
entry. It does not exercise individual list elements. Native tests cover
real first errors through RRule and Schedule, including the DATE exception
for leap seconds. Longer values, raw input splitting and case conversion,
arbitrary unknown spellings and composition
with actual decoders remain outside these Kani checks.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test properties rule_part_
cargo test --locked --manifest-path design/Cargo.toml --test kani part_assignment -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani part_assembly -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani part_duplicate -- --ignored
cargo test --locked --lib yearly_field_assembly
cargo test --locked --manifest-path design/Cargo.toml --test kani part_failure -- --ignored
```

[RuleShape](../formal/RuleShape.lean) proves that the ordered checks
accept exactly the frequency and selector combinations permitted by the
[RFC 5545 §3.3.10 applicability rules](https://www.rfc-editor.org/rfc/rfc5545#section-3.3.10).
It assumes a frequency, unique parts and valid field values. It includes
COUNT versus UNTIL, the ordinal BYDAY restriction and the BYSETPOS
dependency. The first diagnostic among simultaneous violations is an
Occura choice. DATE clock erasure and synchronization occur later.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani rule_shape -- --ignored
cargo test --locked --test periods recur_selector_combinations
```

The [Kani runner](../design/kani.rs) extracts the frequency enum, final
checks from `RRule::parse_for` and `plain` from the current Rust source.
The [harness](../design/rule_shape.rs) checks acceptance against the
positive applicability conditions for all frequencies, ten independent
presence flags and zero through two arbitrary weekday entries. The other
lists use empty or singleton slices because these checks only inspect
emptiness. The list representation, presence encoding, extraction and
translation of the Lean predicate into assertions are trusted. Kani
checks acceptance and the plain-rule predicate. The [native test](../tests/periods.rs)
checks exact diagnostics and source retention on 21,504 combinations in
two part orders. These checks leave general parsing and arbitrary-length
Rust weekday scans open.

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
cargo test --locked --manifest-path design/Cargo.toml --test kani rule_bind -- --ignored
cargo test --locked --test periods recur_binding_matrix
```

The in-crate Kani harness calls `RRule::bind` with all four bases, all
seven frequencies, optional bounds of every type, arbitrary i64 endpoints
and independent empty or singleton hour, minute, second, weekday and
position lists. Other selectors are absent. It checks acceptance, list
presence and the erased-clock flag. A stub fails if binding a fresh rule
tries to reparse the source. The translation of the predicate to Rust
assertions is manual. The native matrix checks diagnostic precedence for
504 inputs and compares compilation under opposite offsets in 84 cases.
Rebinding a previously erased rule, arbitrary lists, synchronization
and general Rust correspondence through zone resolution remain open.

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
It proves the minimum/maximum formula in the [Kani harness](../design/collector.rs)
against the full materialized set, including duplicates and cancellation.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani compile_explicit -- --ignored
```

The standalone input contains one DTSTART, one RDATE and one EXDATE.
Single-element arrays replace the two input vectors. The library run
with allocated vectors was stopped without a verdict.
The harness calls UTC compilation and strict next with arbitrary civil
ticks, cursor and work budget. It uses production UTC resolution and a
[two-element set model](../src/recurrence/query_set.rs) with checked
capacity, including insertion and retention during compilation.
Kani with CaDiCaL verified the outcome and all five witnesses.
Translation of the Lean formula into Rust is manual. The text parser,
longer lists, zones and rule-bearing plans are outside this check.
The [native audit](../tests/audit.rs) parses all combinations of these
three dates and cursor drawn from the civil endpoints and Unix epoch at
three budgets, using the real collections.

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

`repeated_exact` derives the formula used in the [standalone Kani check](../design/collector.rs).
The structured input repeats DTSTART in RDATE, with EXDATE anywhere
inside the same overlap. The offset drops from 1–86,399 seconds to zero.
Both images fit in the domain by construction. Compilation must remove
both images for an equal EXDATE. Otherwise the strict cursor can select
either image or exhaust the set. A visible image costs one work unit.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani compile_fold -- --ignored
```

The check runs Zone construction, compile_in, resolution, exclusion
and strict next for arbitrary in-domain cursors and work budgets.
Kani verified the outcome and reached all five witnesses.
It shares the UTC check's array and set assumptions. The Lean formula
is translated manually. Arbitrary transition tables, general inputs
and parsing remain outside this check.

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

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani gap_collision -- --ignored
```

The [Kani harness](../design/collector.rs) fixes the transition at civil
second 86,400 and varies the jump from 1 through 86,399 seconds, the
missing label, COUNT two or three, exclusions of each of the two possible
instants, first or resumed page and work budget.
It constructs a floating schedule and calls Rust `compile_in` with local
EXDATE labels. Either label can remove the shared instant. Kani checks
the exact compiled sets and runs the Rust grid and collector with direct
candidate calculation and modeled collections.
The expected answers are transcribed manually
from the model. The [native regression](../tests/audit.rs) also parses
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

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani daily_gap_skip -- --ignored
```

The [Rust check](../design/collector.rs) fixes the transition at the start
of civil day three and varies d, k, COUNT one or two, the operation and
the work budget. It uses the daily grid, collector and zone code with the
same direct candidate calculation and modeled collections as the overlap check.
It starts from a prebuilt plan. The Lean and Rust assertions are paired
manually. [Native tests](../tests/audit.rs) cover parsed TZID schedules,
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

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani daily_fold_pair -- --ignored
```

The [standalone harness](../design/collector.rs) uses the production grid,
zone and query methods with a prebuilt floating plan and a transition at
the start of civil day two. It varies the offset, clock, count, query
mode and work budget. It calculates the plain candidate at the inherited
time of day and models the ordered set and output vector with two entries.
The mapping to the proof is manual. [Native tests](../tests/audit.rs)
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

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani zoned_page_error -- --ignored
```

`reject_fields` derives a concrete boundary case from three supplied daily
labels under COUNT three. The third is the first label in a gap or fold.
Both policies reject. A one-item first page requires two visits and stops
before the transition. Larger first pages and resumes after the first
tick require three visits to report the error. With less work the caller
gets a budget error. The [Kani harness](../design/collector.rs) checks the
Rust query and zone methods for a single change between zero and a
positive offset below one day, all valid page sizes and all work budgets.
It supplies the plan and three singleton periods and models the set and
output vector with two entries. The correspondence to the Lean assertion
is manual. [Parsed tests](../tests/audit.rs) also exercise retries inside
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

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani ranked_suffix_page -- --ignored
```

The [standalone harness](../design/collector.rs) checks those assertions
with symbolic ordered ticks, every valid page size and every work budget.
When a page returns a cursor, the harness passes it back to the same plan
with the original bounds. A zero-work resume fails, then one work unit
returns only the later addition with no cursor at any legal retry size.
Coverage checks require adjacent ticks and a maximum-size retry at the
last representable exclusive endpoint.
It includes the production grid and query methods, starts with an
assembled plan and computes the candidate with Grid::plain_tick.
The two-entry set and output vector are modeled. The mapping to the Lean
formula is manual. [Native tests](../tests/audit.rs) exercise the parser,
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

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani explicit_retry_pages -- --ignored
```

The [standalone Kani harness](../design/collector.rs) includes the
production query methods. It starts with a structured UTC DTSTART, one
later RDATE and an EXDATE at the exclusive upper bound. It runs compilation
and all four calls with arbitrary ordered civil ticks admitting that bound.
The first and last calls share an arbitrary valid size from 1 to 65,536.
The middle calls request one item. The harness uses fixed input arrays,
a two-entry set and a two-item output vector model with capacity assertions.
An integrated build with the standard vector was stopped without a verdict.
Native tests use the parser and standard collections at civil and Unix
boundaries, with and without the EXDATE. The mapping between Lean and
the Rust assertions for this sequence is manual.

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

The two page harnesses exercise `between` and `resume` on the shared plan.
They compare the budget error, item count, first item and cursor for every
work budget and require witnesses for lookahead, a resumed addition, an
empty result and insufficient work on resume. The two-entry set model
suffices here because the seed precedes the window. Its insertion assertion
remains active. Native tests also compare the same window with resuming
after the seed in [0, 4). The SECONDLY harness requires more than 4,096
addressable objects during symbolic execution. Its runner uses 14 object
bits and retains the unwinding assertions.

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
parser or compiled executable. Attempts to run the entire structured
validation, compiler and page collector together under Kani were stopped
without a verdict due to solver cost. The separate Kani checks still
meet at the shared reference plan.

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
cargo test --locked --manifest-path design/Cargo.toml --test kani matches_offset_seed -- --ignored
```

The [native test](../tests/audit.rs) checks parsed schedules with the real
calendar and sets at and one below the threshold for each second of
minute zero. The two [Kani harnesses](../src/recurrence/query.rs) start with
a supplied plan and check the production product, iterator, collector
and membership query against the same formula for every first-minute
second and machine work budget. They use the day-zero date stub and
bounded set model described below. For BYSETPOS=-1 the harness also
replaces slice sorting with an identity operation after asserting the
slice contains at most one rank. The translation of the formula to
Rust and the input plan are manually matched to Lean.

The [proof audit](../design/proof_audit.rs) records 480 public Rust
`matches` results for both parsed schedules, every second in the first
minute and work budgets 0, 1, 2 and `usize::MAX`. Lean checks eight
ordered lists against `OffsetSeed.point`. The theorem `public_result`
derives that prediction from the budgeted model for any nonempty
expansion horizon. The native run trusts the input mapping and capture
code. It does not prove the parser or compiler correct for other inputs.

### Filtered UTC seconds

Run the [integrated Rust harness](../src/recurrence/query.rs)
with Kani 0.68.0.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani compile_filtered -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani collector_filtered -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani compile_minute -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani collector_minute -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani matches_filtered -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani matches_minute -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani page_filtered -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani page_minute -- --ignored
```

The checks share a structured schedule and a reference plan.
`compile_filtered` and `compile_minute` verify that schedule validation preserves the
valid input and rejects a seed at second one. For valid inputs each check
compares every field returned by `compile()` against the reference plan.
`collector_filtered` and `collector_minute` run strict next from that plan in a separate check.
Period generation, date filtering, candidate iteration and work charging
use production code. The Kani configuration replaces
BTreeSet with the [two-entry set model](../src/recurrence/query_set.rs)
used by the standalone checks. Insertion asserts capacity.
The compiler check allows nine loop iterations for the byte comparison
of singleton 64-bit date lists. Unwinding assertions remain enabled.
The date stub asserts every lookup
is day zero and returns January 1 of year 1. The set model, that date
identity, Kani translation and solver are trusted.

The input is a structured SECONDLY or MINUTELY rule at the first civil second,
interval one, BYSECOND 0 and 2, COUNT one or two. EXDATE at second two
and RDATE at second three vary independently. For every work budget,
strict next after the seed must match a closed formula. COUNT one
requires just the seed visit. COUNT two requires three SECONDLY visits, including
the rejected middle second. MINUTELY expands both hits in one period
and charges two visits. An addition costs one more unit regardless
of whether it wins. The excluded second still consumes COUNT. Kani
verified the query equality and reached all five query witnesses. Earlier
combined attempts with real BTreeSet operations or plan construction
proved expensive. Those
runs were stopped without a verdict.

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

The [proof audit](../design/proof_audit.rs) evaluates the same
[Rust oracle](../src/recurrence/filtered_oracle.rs) used by Kani.
It generates 80 Lean theorems covering both frequencies, two counts, both inclusion and
exclusion choices, and five work classes. Only the oracle input is
capped at four. Lean checks the last class for every budget of four or
more. The Rust generator, interpretation of result variants and consistent
oracle execution between the host and Kani remain trusted.
Parsing and general selector combinations remain open.

For membership at second two, `Filtered.matches_second` relates the
same oracle to `Denotation.denotes` and the exact work threshold. The
window is [2, 3), so RDATE at second three costs nothing even when present
in the plan. The seed still consumes COUNT. `matches_filtered` and
`matches_minute` check the public Rust call against the oracle with the
addition flag cleared only in the expected result. They cover a hit with
an outside addition, an excluded hit, a budget one unit short and a point
past COUNT. Native checks use both addition choices in the parsed source.

`Filtered.synchronized` and `Filtered.minute_synchronized` prove that only starts at seconds zero and two
match this rule in the first minute. Occura rejects unsynchronized starts
under its [RFC profile](rfc5545.md). The native parser test covers all
60 seconds with both counts, two exclusion choices and three addition
choices, including an explicit addition at the proposed start.

### Floating SECONDLY from compilation to next

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani civil_compile -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani civil_product -- --ignored
```

The [in-crate checks](../src/recurrence/query.rs) share a structured
floating SECONDLY rule with interval one and one RDATE. `civil_compile` runs
`compile_in`, including resolution of DTSTART and RDATE. It checks the
schedule reference, explicit zone snapshot, policy, singleton addition
and empty exclusions. `civil_product` starts with these fields and runs
production seek, period generation, date selection, candidate iteration,
timezone resolution, work charging and strict next. The offset changes
between zero and 1800 seconds at 01:00 UTC on day zero. DTSTART is 00:30
local. The first queried second ranges over the entire affected half
hour. Local UNTIL includes that label or ends one second earlier.
The explicit addition resolves to 01:30 UTC in both directions.

The oracle charges one unit for the addition and one when the final
label is included. It checks each transition direction, all five choices
relevant to that direction and every work budget. The earlier inverse
precedes the window. The later inverse is at the lower bound, and
shifting to the transition is visible only at the first missing label.
Six witnesses cover both rejection errors, budget precedence, the
explicit-only suffix, the transition boundary and a surviving fold image.

The checks use the two-entry set model and a date stub asserting day zero.
Both harnesses construct the same reference plan before branching. The
compiler check compares all fields against it, including both storage
slots of each modeled set. Exhaustive patterns on Plan and Zone require
new fields to be considered. The query check consumes that reference
plan. These are separate Kani runs. A combined run was stopped during
symbolic execution without a verdict.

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
There is one addition and no exclusion. The in-crate Kani checks use
the narrower day-zero inputs described above.

The [Rust audit](../design/proof_audit.rs) calls the [same oracle](../src/recurrence/civil_oracle.rs)
as the Kani harness. It writes `design/target/proofs/CivilCertificate.lean`
and checks five policy pairs and 120 decision cases against `civilMode`
and `civilOracle`. The cases cover both transition directions, both
inclusion choices, five modes, equality or inequality with the transition
instant, and zero, one or at least two work units. Only the oracle input
is capped at two. The collector receives the full symbolic budget. Lean
checks the last class for every budget of two or more, with symbolic
transition times, widths and local labels.

This finite check relies on the Rust generator, the translation of enum
variants and timestamps, and consistent execution of the oracle in the
host build and Kani. The proof audit runs in CI. Kani remains manual.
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

The [Kani check](../src/recurrence/period.rs) calls the production grid
constructor and seek for both frequencies, valid seeds and intervals
and a lower bound with one day of offset slack. It records the day
passed to month conversion and substitutes arbitrary month keys in
0–119987. MiniSat checks base, stride, width, a nonnegative seed day,
clamping on both outer edges, arithmetic safety and a nonnegative index.
The month keys are independent of the supplied days. Exact conversion
and quotient equality remain open in this check.
Attempts to check the quotient directly were stopped
without a verdict. An experimental Bitwuzla encoding with Z3 reported
subtraction overflow despite the bounded keys. That result conflicts
with the checked MiniSat run and the mathematical bounds and is excluded.
See the [encoding limitation](#rust-period-indexing).

`calendar_day_arguments` separates the conversion input from the month
key arithmetic. It replaces month conversion with the identity on valid
day numbers. The monthly constructor exposes the seed day directly.
A calendar grid with base zero and unit stride exposes the day for
every signed 64-bit lower bound through the shared seek path. The harness
asserts that the converter input is in range, checks the exact quotient
after clamping and requires both signed extremes and an interior midnight
to be reachable. It uses CBMC's Bitwuzla encoding with Z3 4.15.4 on PATH.
The combined arbitrary-key and exact-day check was stopped without a verdict.

The [native test](../design/properties.rs) uses Chrono to derive query
ticks at all 119,988 month starts and 9,999 year starts. For unit-stride
UTC rules seeded at the start of year one it checks membership there
with one unit of work. At each preceding representable second it checks
both budget exhaustion with zero work and a negative result with one.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test properties calendar_seek_every_month
cargo test --locked --manifest-path design/Cargo.toml --test kani calendar_grid_seek -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani calendar_day_arguments -- --ignored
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

The [Kani harness](../src/recurrence/period.rs) exercises the Rust
`Grid::period` method under those bounds. It substitutes an identity
function for month conversion to expose the arguments and reject any
call outside 0–119988. It verifies exactly two conversions for a live
period and zero for a missing period. It checks both edges and the
absence of a period from the exclusive end onward. The harness assumes
the live-end inequality proved in Lean. The correspondence of these
preconditions to the running Rust loop remains a manual connection.

The [native test](../tests/audit.rs) checks exact budgets for strict next
and a full range with COUNT replay and with seeking. It varies the stride
to land on the final period, the exclusive end, just beyond it and at
the largest supported interval.

```sh
cargo test --locked --test audit terminal_calendar_probe_never_costs_a_visit
cargo test --locked --manifest-path design/Cargo.toml --test kani calendar_period_probe -- --ignored
```

#### Month conversion

`CalendarSeek.decoded_month` proves that a supported Gregorian date
whose ordinal is the input day gives a month interval containing that
day. `CalendarSeek.unique_key` proves any such interval identifies
the reference search key, including for lower bounds outside the era.

The [Kani check](../src/recurrence/period.rs) calls Rust `month` for every
supported day, substituting a date with any valid year and month. It
checks that the decoder receives the original day and that the result
equals the widened month formula and lies in 0–119987. The [native
partition test](../src/recurrence/period.rs) uses the actual decoder and
independently accumulates Gregorian month lengths. It checks all 3,652,059
day keys and 119,989 start boundaries including the exclusive end.
The Kani formula is manually matched to Lean. The native run is exhaustive
for this finite domain on the tested build. Linking the compiled decoder
to the converter in a single execution proof remains open.

```sh
cargo test --locked --lib calendar_month_partition
cargo test --locked --manifest-path design/Cargo.toml --test kani calendar_month_key -- --ignored
```

#### Targeted seek capture

The optional [CalendarBridge](../formal/anneal/CalendarBridge.lean) check
uses the production seek code at `673a4b9` and nightly-2026-05-31 with overflow checks
on, optimization off and the Linux x86-64 target. After the
[Anneal setup](#reproduce-the-optional-anneal-checks), run only the seek test.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test anneal floor_seek_capture -- --ignored --nocapture
```

The driver generates fresh MIR for `Grid::seek`, checks the identity of
the one external function and builds the model dependencies from source.
`CalendarBridge.calendar_suffix` pins the monthly and yearly path through
the call to `month` and the join with the fixed-grid quotient. It evaluates
the captured checked subtraction, clamp, division guards and signed
division on scalar operands under Anneal semantics. For every signed
64-bit lower bound it derives the clamped day argument. Given a
month interval containing that day and the modeled grid fields, the shared
arithmetic returns exactly the period index used by
`CalendarSeek.prepared_suffix`. Thus every skipped local label is strictly
before the lower bound for that prepared stream.

This check assumes the external month contract, loaded operands, control
flow, grid construction, position normalization and the capture toolchain.
It does not execute a complete MIR frame or establish correctness of
the native binary. The candidate prefix result alone does not authorize
skipping COUNT history. The driver exports the two targeted theorems
and their dependencies to con-ron separately from the core audit.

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
The direct Anneal capture of `Grid::seek` encounters an unsupported
`From<u8> for i32` call in the month branch. The optional
`floor_seek_capture` test marks only the month function external and
checks its identity. [FloorSeek](../formal/anneal/FloorSeek.lean) checks
the exact fixed branch blocks and reads their operators from fresh MIR.
Given loaded scalar inputs, `safe_skip` checks signed subtraction, the
maximum with zero, division guards and division using Anneal semantics.
The result is the floor quotient. Every earlier period ends by the search
key and the following period starts strictly after it for a positive width
no greater than the stride. The scalar evaluator manually supplies operand
values and control flow. Branch dispatch, field loads, frame execution,
return and the monthly branch are outside this result.

Run `cargo kani --harness fixed_seek_safety` to check the fixed branch of
[Grid::seek](../src/recurrence/period.rs) for arithmetic safety and
nonnegative indices over those base and lower bounds and every positive
stride up to the weekly maximum. Width is unused in this method. Both
cover checks were reached. Separate attempts at symbolic quotient equality
with CaDiCaL and Z3 were stopped without a verdict. The Rust test
`fixed_seek_period_edges` checks quotient inequalities in i128 and probes
neighboring periods on a finite boundary matrix. Full method
correspondence is still open.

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

With ANNEAL_ROOT set as below, run
`cargo test --locked --manifest-path design/Cargo.toml --test anneal policy_dispatch_capture -- --ignored --nocapture`.
[Policy](../formal/anneal/Policy.lean) interprets the captured Rust
`Policy::resolve` blocks over symbolic field indices. For every policy pair
and classified inverse, `agreement` proves the decoded result coincides
with Resolution.resolve within six blocks, including errors and the order
of both overlap hits. The interpreter reads assignments, discriminants,
switch targets, copies, moves and aggregate construction from fresh MIR.
It assumes the Rust variant and field order, initialized well-typed values
and the supplied classification. It treats moves as reads and omits layout,
byte validity and frame semantics. Full Anneal execution and caller
composition remain open.

Anneal rejects `classify` at the core `From<i32> for i64` call. Run
`cargo kani --harness transition_classification` to check the actual
[isolated classifier](../src/recurrence/resolution.rs) for all i64 local
and transition seconds and all i32 offsets. The independent oracle widens
to i128 and compares against local interval endpoints. It reports overflow
if either inverse subtraction fails, even for an unused image. All six
cover conditions were reached. [Transitions](../formal/Transitions.lean)
proves this range test equivalent to checking both subtractions and the
interval cases equivalent to the UTC inverse tests. `interval_agreement`
then proves representability for civil inputs and agreement of the interval
model followed by captured policy dispatch with `Resolution.resolve`.
The Rust oracle and its Lean counterpart are manually matched. Neither
checker certifies that translation or the link between toolchains.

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

Run `cargo kani --harness zone_constructor` with default features for
the actual constructor on zero through three changes, all civil instants
and i32 offsets, and empty or single fixed nonempty metadata strings.
It checks the first failing error category, the initial offset, table
length and exact extrema on success. All three cover conditions were
reached with unwind bound five. [Boundary tests](../tests/audit.rs)
check error ordering at lengths 65,536 and 65,537.

Run `cargo test --locked --manifest-path design/Cargo.toml --test kani validated_offsets -- --ignored`
for the two inductive safety checks on all supported lengths. The
[runner](../design/kani.rs) uses Kani 0.68.0 with MiniSat and requires
both entry and preservation checks for each loop. An arbitrary probe
tracks one offset and one adjacent pair. Before the offset rejection
check, witnesses identify the initial offset or an actual transition for
each bound. The bounds contain all offsets, so they are exact. The second
loop checks that every earlier pair meets the spacing requirement and
that an order or spacing rejection has a corresponding offending pair.
On success the bounds lie strictly inside ±24 hours and all adjacent
pairs are separated by at least 172,800 seconds. The harness uses
empty or fixed nonempty names and versions, arbitrary slice lengths
including oversized inputs, and civil Instant values at pair access.
Single-threaded verification instrumentation records the branch and
extrema before return. The harness checks separate branch markers for
oversized input and missing identity, including their precedence. It checks
all six returned fields,
including slice and string pointer identity, and all five error values
including diagnostic strings. The unwind bound of 32 accommodates the
string comparisons. The two table loops use inductive contracts.
The loop contracts abstract iteration. Coverage in this abstraction is
not a concrete witness for a complete traversal. The public boundary
tests exercise actual traversal.

Kani lacks a model for `slice::Windows`. In this verification configuration
only, the second loop indexes adjacent slices over 0..len.saturating_sub(1).
Trust includes this substitution, the Kani iterator models and the loop
contract transformation. A scratch mutation accepting 172,799 seconds
failed the second preservation check. Widening the minimum to include
zero failed the first preservation check. Swapping the returned extrema
failed the minimum field check. All nine cover conditions were reached.
General metadata contents, equivalence of the instrumented iterators and
mechanized translation between Lean and Kani remain open. The public
[budget test](../tests/audit.rs) exercises both signs of the offset with
the last entry supplying the new extremum.

For explicit tables, `table_agreement` connects the indexed lookup model
to captured policy dispatch and the independent local interval scan,
including errors. Adjacent spacing implies pairwise spacing and makes
the partition predicate monotone. Given the standard library partition
contract, Lean checks the predecessor index, initial offset fallback,
constant tail and representability of the search key and offset images.
The constructor and index selection are modeled manually in Lean. This
theorem assumes valid offsets and civil local seconds. It ends before
filtering by relevance or checking the resulting civil range. The
[maximum table test](../tests/audit.rs) compares 42 boundary lookups
with full UTC segment inversion on 65,536 changes at minimum spacing.

Run `cargo test --locked --manifest-path design/Cargo.toml --test kani indexed_mapping -- --ignored`
with Kani 0.68.0. The harness checks Rust `Zone::mapping` on arbitrary
transition slices of length 0–65,536 and civil local seconds. Its library
stub evaluates the actual predicate at an arbitrary element and returns
any index from zero through the slice length, independent of that probe.
The harness checks the one-day predicate and compares the returned mapping
with the last offset in the prefix and first change in the suffix, calling
the separately checked classifier. It permits even unsorted slices here.
The constructor, sortedness and library partition contract are needed to
interpret that index as the right split. The runner requires coverage of
an empty table and three splits of a maximum-size table. Trust includes
Kani stubbing, symbolic slice allocation and sequential execution of the
harness bookkeeping. The unwind bound is three. The manual Lean translation
and IANA adapter remain outside this check.

Run `cargo kani --harness counted_transition_image` with default features
for a bounded check of [Rust zone lookup and resolution](../src/recurrence/zone.rs).
The harness constructs one transition with arbitrary valid offsets, transition
and local ticks, all 25 policy pairs and any nonempty i64 relevance range.
It compares `relevant_hits` with a local interval specification for the exact
hit pair, COUNT consumption and errors, including civil range overflow.
A hidden successful group consumes once if nonempty. Hidden policy errors
consume nothing. The unwind bound is five with unwinding assertions enabled.
The Rust oracle is a manual translation. General tables, the IANA adapter,
query cutoff selection and the loop updating COUNT remain outside this check.

Run `cargo kani --harness two_transition_inverse` for the Rust lookup on
exactly two valid transitions. The oracle inverts all three UTC segments
independently and compares the complete mapping, including gap boundaries
and ordered overlap images. It also checks the search bounds computed by
`Zone::new` against all three offsets. All six cover assertions were reached,
including the minimum 48-hour spacing and a lookup beyond the last change.
This uses default features and an unwind bound of five. Policy application
and query execution are outside this harness.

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

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani subday_product -- --ignored
```

The [Kani check](../src/recurrence/period.rs) runs the production builder
and iterator on the first civil day. It admits all 86,400 seed clock values
independently of all 86,400 target clock values and all four frequencies.
It checks the sole hit against the formula above and requires iterator
exhaustion. Four covers reach the last second of the day via four different
combinations of inherited fields. It uses the date stub described below,
interval one and Monday week start. The Rust check does not establish
invariance under changing either day index. The all-day-index proof in
Lean concerns the reference model and the formula is translated manually.

### Plain SECONDLY candidate

The independent iterator check runs with

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani singleton_iteration -- --ignored
```

Kani 0.68.0 checked the production iterator for a supplied one-day
vector, three singleton clock fields, no positions and size one.
Every valid combination of day index, hour, minute and second must
emit the civil tick in the formula of [Clock.tick](../formal/Clock.lean)
exactly once and stay within the civil domain. Both extreme ticks were
reachable. This checks the assumptions on the output side of the
product builder. It does not establish that the builder creates these
axes or connect the Rust expression to Lean automatically.

[Ranked.secondly_domain](../formal/Ranked.lean) proves that every
supported seed and exclusive period end fits in the 39-bit inputs,
that the projected days and clock fields satisfy the harness bounds
before narrowing, and that recomposition returns the input tick.
These input lemmas do not prove the builder's output assertions.

A separate [native audit](../design/audit.rs) checks membership and
strict next with a one-unit budget at one instant per civil day for a
single SECONDLY rule starting in year 1. Chrono supplies the midnight
timestamps. Advancing the clock reading by 7,919 seconds modulo 86,400
covers every second of the day in each full cycle. The last civil
second is checked separately. This samples day and clock combinations.

```sh
cargo test --locked --release --manifest-path design/Cargo.toml --test audit secondly_across_civil_days -- --ignored
```

The combined builder and iterator check remains open. Replay this experimental check separately.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani secondly_product -- --ignored
```

For any valid seed and any civil second t, the [Rust check](../src/recurrence/period.rs)
constructs a plain SECONDLY rule with interval one, Monday week start
and no limits. It exercises the production product builder, date predicate,
clock selection and iterator on [t, t + 1). The first item must equal

```text
(t / 86400) * 86400 + (t / 3600 % 24) * 3600 + (t / 60 % 60) * 60 + t % 60
```

and the next call must return None. Both civil extremes are required
witnesses. The date stub asserts the day input is in range and preserves
it, with arbitrary year and day-of-month and any month from 1 to 12.
This includes all correct Gregorian conversions. The plain predicate
still calls days_in_month, so it requires a valid month.

[Ranked.secondly_product](../formal/Ranked.lean) proves this expression
gives the unique mathematical candidate at every supported rank. All
division operands are nonnegative and the divisors are positive, so
Rust truncation and Lean Euclidean division agree. The expression and
its translation between tools are manually matched. The ranked collector
still uses a singleton model. Its COUNT and optional EXDATE do not enter
the product code, a dependency checked by inspection. Neither automatic
composition nor rules with explicit selectors are covered here.

### Rust clock field selection

Run `cargo kani --harness field_selection` with the
[pinned Kani setup](#public-unix-conversion-with-kani). The
[harness](../src/recurrence/period.rs) invokes Field::select on a
symbolic prefix of a 60-byte array. Seed and current values span all
bytes and both expansion modes are checked. Sixty covers a deduplicated
minute or second list because this profile rejects leap seconds.

* Expansion of an empty list returns the seed. A nonempty expansion
  returns the original slice with its length unchanged.
* Filtering returns the current value exactly when the list is empty
  or contains that value. A separate scan supplies the membership check.

The unwind bound is 65 with unwinding assertions enabled. All five
result assertions passed. Four covers reached empty expansion, nonempty
expansion and both outcomes of filtering at length 60. This check uses
one backing array layout. It does not establish the caller's length
bound, field arguments or downstream use of the returned values.

The pinned Anneal crate-scope capture with recurrence enabled rejects
the borrowed byte slice in Field::Many under the Profile v2 owned data
rules. This affects Field::select, Field::take and Product::at. The
date predicate RRule::selects separately passes a closure to Iterator::any
that capture cannot lower. The mapping from these Kani assertions to
Fields.choose is manual. A composed proof remains open.

### Rust period indexing

Use the commands below with Kani 0.68.0. The variable-width checks also
require Z3 (tested with 4.15.4) as `z3` on PATH. CBMC 6.11 fails to
translate Rust formatting types in its default Z3 mode. The runner uses
the Bitwuzla SMT-LIB encoding with Z3 as the external solver for the
two division and indexing checks only. Both the encoding and solver
are trust assumptions. Do not generalize this result to checked arithmetic.
In a standalone test of the timestamp expression, CBMC 6.11 concatenated
the multiplication result with its overflow flag in the low bit and then
read the low 64 bits as the result. That encoding produced a spurious
range failure. The Vec export also included a zero-width allocation symbol.
The combined SMT run is excluded. The separate CaDiCaL projection check
retains checked arithmetic and real day storage.

* product_field_decode checks the real `Field::take` for every rank below
  31,622,400 and widths 1 through 60 with arbitrary byte values. Both
  singleton and slice representations are covered. The reference uses
  Rust division and remainder as the integer operations in Product.decode.
* product_clock_indices chains the three production `Field::take` calls
  for all eight combinations of singleton and slice storage. Each slice
  ranges over nonempty prefixes of arbitrary arrays of 24, 60 and 60
  bytes respectively, including one-element slices. The runner compares
  the three returned values and all three successive indices with Product.decode
  and requires witnesses at rank zero and each layout’s maximum rank.
  The day index bound follows from Product.decode_valid.
* mixed_clock_order exercises real day lookup, timestamp construction,
  iteration and binary search with 27 combinations of singleton values,
  one-element slices and sparse lists, including the last civil tick.
* product_interior_decode retains the independent CaDiCaL run at width
  37 and with singleton storage. The exhaustive native test separately
  compares nested iteration with one distinct-value array at each width.
* product_annual_rank calls Product::at at a symbolic rank in a
  366 × 24 × 60 × 60 product. It reads the expected entries directly
  using Product.decode's projections. Only the selected entries need
  valid civil values. The check compares the resulting timestamp with
  Axes.tick's arithmetic and checks the supported civil range. Covers
  exercise both rank endpoints and both civil extremes. The maximum
  rank paired with the maximum timestamp is synthetic because year
  9999 has 365 days. The [public tests](../tests/periods.rs) separately
  exercise dense rules from leap year 9996 through exhaustion in 9999.
* product_projection checks the Rust `Product::at` caller with a stub
  for `Field::take`. Each field supplies its expected input index, next
  index and selected value. The harness checks index handoff, day lookup,
  timestamp arithmetic and civil bounds for all nonincreasing index
  sequences starting below 31,622,400 and ending inside a day vector
  of length 1 through 366. It assumes valid selected civil values.
  `Axes.decoder_trace` proves these premises for each modeled slot and
  equates the expanded timestamp with nested civil arithmetic. The
  trace encoding and translation between Rust and Lean are manual.
* clock_width_rollovers exercises the real field reads at minute, hour
  and day boundaries over all 86,400 nonempty clock width combinations
  with two selected days and consecutive clock values starting at zero.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani product_field_decode -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani product_clock_indices -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani product_interior_decode -- --ignored
cargo test --locked --manifest-path design/Cargo.toml --test kani product_projection -- --ignored
cargo test --locked --lib clock_width_rollovers
cargo test --locked --lib mixed_clock_order
cargo test --locked --lib --release every_product_rank_and_width -- --ignored
```

[Axes.projection_order](../formal/Axes.lean) proves that three successive
field reads yield strictly increasing timestamps when each read returns
the remainder-indexed value and the remaining quotient. It assumes ordered
axes, bounded clock values and the annual capacity bound.

`Axes.compose_reads` joins the two harness contracts. For an in-range
rank, `clockContract` supplies the three successive indices and values.
`decoder_trace` proves that these meet every premise of `callerContract`,
so the composed timestamp equals `tick` and lies in the civil era.
`Axes.composed_period` lifts the result to the full ordered civil period
and arbitrary BYSETPOS lists, assuming the selected axes meet the model’s
ordering, size and value conditions. The theorem includes empty products.

The proof is conditional. The Kani assertions and their Lean counterparts
are connected by hand. The projection harness uses synthetic field storage,
sets size to rank plus one and supplies no positions. Applying its result
to real products relies on `at` using the fields only through `take` and
ignoring size and positions. Verification of that substitution, caller
rank bounds and general Rust selection remains open.

### Signed position selection

[Positions](../formal/Positions.lean) proves that converting each signed
position to an index and dropping invalid indices gives the same ordered
list as testing every candidate against the reference definition. The
contract for sorting and deduplication requires strict order and unchanged
membership. Every resulting rank is in bounds. An omitted selector iterates
the whole period. A supplied selector with no in-range ranks yields an
empty list. The proof composes with Clipping for each complete period.

Run `cargo kani --harness signed_position_domain` to check the Rust
position_rank helper on every size from 0 through 31,622,400 and every
nonzero position from −366 through 366. For each candidate, the output
identifies that rank exactly when its preceding or following count
satisfies the signed selector. The harness also checks rejection and
index bounds. Positions.assembled lifts that local contract to the
ordered list given the sort and deduplication contract. The link from
the Kani assertions to Positions.rankContract is manual.

With ANNEAL_ROOT set as below, run `cargo test --locked --manifest-path
design/Cargo.toml --test anneal signed_position_capture -- --ignored`.
[PositionRank.decision](../formal/anneal/PositionRank.lean) checks the
freshly captured Profile v2 execution from block 0 statement 13 after
the input casts. For sizes 0–31,622,400 and positions −366 through 366,
it reaches block 7 with the exact Periods.index when the position is
nonzero and in range, or block 10 on rejection. Both checked arithmetic
branches avoid overflow.

[PositionUnit.execution](../formal/anneal/PositionUnit.lean) extends this
result from entry through both input casts, Option construction and the
unique return on the pinned 64-bit target. PositionUnit.membership decodes
the returned index against the count of candidates on either side.
PositionUnit.assembled uses actual MIR return observations to discharge
Positions.rankContract and prove agreement with full rank enumeration.
The caller must still establish the size and position bounds, execute the
correct calls, and retain exactly their successful ranks in strict order.
The theorem includes zero as a rejected position. Parser rejection of an
explicit zero remains a separate obligation.

PositionUnit.collection supplies the unique captured result for each
input and assumes only strict order and preservation of membership for
the sort and deduplication step, given the size and selector bounds.
PositionUnit.civil combines this result with Clipping to prove agreement
with the complete positioned civil list. These theorems model the
[collect_positions](../src/recurrence/period.rs) adapter. The pinned
extractor rejects its FilterMap local because it stores a closure. The
connection from that adapter to the model is manual. Tests cover all
732 distinct signed positions together, including the boundary between
overlapping and disjoint groups, and generated aliases under COUNT.

Run `cargo kani --harness positioned_product_iteration` to check the Rust
iterator over all subsets of three fixed candidates plus the omitted
selector case. The harness supplies the normalized ranks and iterator
length. [Public tests](../tests/periods.rs) check signed aliases, empty
February selections and COUNT across periods.

`Positions.signed_capacity` bounds the deduplicated legal input at 732
positions. `storage_bounds` bounds stored ranks by both the submitted
length and the product size. `read_indices` and `sparse_period` prove
that decoding only those ranks, in order, agrees with selecting from
the full civil period under the decoder and normalization contracts.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani positioned_lookup -- --ignored
cargo test --locked --lib positioned_iteration_at_capacity
```

The [runner](../design/kani.rs) extracts the body of the range map from
`Product::iter`. The [harness](../design/positioned_lookup.rs) checks the
rank supplied to `at` at any valid iterator index, for product sizes up
to 31,622,400 and up to 732 stored ranks. It assumes the probed stored
rank is in bounds, observes that rank in place of decoding it and uses
a slice for the vector. Empty selections have no valid index. A cover
checks that this case is reachable. The native test exercises the real
iterator and decoder at both maximum sizes. Source extraction, slice
equivalence, the range and map contracts and the translation to Lean
are trusted.

`Positions.collection` proves the result of a manual transcription of
`collect_positions` given the rank and standard library contracts.
`collection_reads` connects its returned length and vector to the full
selection. `lookup_bounds` supplies storage and index bounds for the
lookup harness given distinct, legal selector values. The ordinary
`position_collection_source` test flags changes to the transcribed
Rust body for review. It cannot establish semantic equivalence. The
compiled adapter remains open for general selector lists.

Run `cargo kani -Z stubbing --harness position_collection_pair` for
the Rust collector on zero, one or two legal signed positions at any
supported product size. A compare-and-swap replaces the standard sort
and asserts its input has at most two entries. The checks cover length,
strict ordering, bounds and membership against the counts on either side
of an arbitrary candidate. This bound allows aliases and empty selections.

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

The `product_presence` Kani check runs Rust `RRule::product` for all seven
frequencies on a synthetic one-second window in day zero with the seed
at its start and singleton clock selectors. It substitutes a day predicate,
date conversion and a missed second position on a one-slot product.
The native test uses real grids and selectors at both civil limits.

The `product_block` check uses a synthetic three-day window and a weekly
rule. It checks every subset of those days with fixed lists of two hours,
three minutes and four seconds. Kani checks the ordered days, size and
any decoded slot. Date conversion, the day predicate and the omitted
position selector are stubbed. The annual native test uses all clock
values and real date selection for a 400-year Gregorian cycle, checking
the full size and four signed positions per year. General Rust construction
for arbitrary lists and day predicates remains open.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani position_membership -- --ignored
cargo test --locked --test periods weekly_start_rank_in_full_period
cargo test --locked --lib first_period_membership_across_signed_boundaries
cargo test --locked --manifest-path design/Cargo.toml --test kani product_presence -- --ignored
cargo test --locked --lib product_presence_at_civil_limits
cargo test --locked --manifest-path design/Cargo.toml --test kani product_block -- --ignored
cargo test --locked --lib annual_product_size_over_gregorian_cycle
```

Kani checks both branches of Rust `Product::contains` for any i64 seed,
all subsets of three slots and omitted BYSETPOS. It supplies normalized
ranks and stubs `at` with the ordered slots 2, 17 and 59. The public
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
cargo test --locked --manifest-path design/Cargo.toml --test kani rank_search -- --ignored
cargo test --locked --test periods dense_annual_start_membership
```

The Kani loop contract checks the binary branch of `Product::contains`
for every size from zero through 31,622,400 and every such rank and bit.
The harness encodes them in the day vector and replaces `at` with a
bounds check and the corresponding comparison against zero. The search
retains the insertion point, keeps a present slot strictly below the
upper bound and at least halves the remaining width on each continuing
iteration. This gives at most 25 probes since 31,622,400 is below 2²⁵.
The translation of the comparison contract is manual. Actual Rust
slot decoding and ordering are separate obligations. The native test
uses the real decoder with descending clock lists at both ends of a
leap year and on February 29, then removes each seed's second.

## What we assume from dependencies

Use the documented contracts of Rust core, alloc and std and of external
libraries as assumptions at their call sites. For example, trust slice
indexing on a valid index and BTreeSet ordering for integer keys. Prove
that Occura supplies valid indices, selects the right input, uses the
right ordering and discards only candidates that cannot affect the answer.
Likewise, assume a timezone provider reports its pinned data correctly.
Check Occura’s interpretation of offsets, transitions and errors.

Keep these assumptions explicit in correspondence claims. Where extraction
requires detailed reasoning about compiler internals, prefer a smaller
Occura function boundary. Record any unverified connection to its callers
as open. Existing proofs about local slots and memory describe individual
captured programs and do not certify general library behavior.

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
  Check the [work accounting contract](engine.md) separately. A new seek
  may visit fewer periods and succeed where a scan ran out of work. That
  is a visible difference at a fixed budget. Claim full equivalence only
  if budget outcomes also agree. A transparent cache must preserve
  observable outcomes, including errors, regardless of cache warmth.
* **Implementation.** Track correspondence at observable boundaries such
  as collector inputs and returned pages. Keep compiler details out of
  the reference definitions. The archived MIR proofs apply only to their
  original captures. A current claim would require a fresh targeted replay
  of the relevant capture and its dependencies. A semantic profile change
  requires separate review of the mathematical contract.

For an unfiltered fixed grid without a zone, grid_prefix shows that
the indices strictly below the computed rank are exactly those before
the query lower bound. grid_remaining checks COUNT exhaustion on an
unbounded grid. grid_window includes a finite upper bound, and grid_bounds
checks signed arithmetic for the initial seek within the civil horizon.
These statements concern rule candidates before exclusions or additions.
The fixed_seek replay checks [first_index](../src/recurrence/period.rs)
against [these laws](../formal/anneal/GridSeek.lean). For a seed within
the civil domain, a lower bound through its exclusive end and a positive
stride up to 2,147,483,647 weeks in seconds, the captured helper terminates
with the unique rank. Its decoded answer satisfies grid_prefix and the
finite-window existence test. Rust caller composition remains open.

Two Kani checks exercise the production [fixed grid](../src/recurrence/period.rs)
without replacing arithmetic or enumerating the intervening periods.
Replay with Kani 0.68.0 on the 64-bit target.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani -- ranked_period fixed_period_edges --ignored
```

`ranked_period` constructs a plain rule directly and checks grid base,
width and stride across SECONDLY through WEEKLY, every valid interval,
every week start and every supported seed. `fixed_period_edges` checks
the existence and clipped endpoints of a period against widened arithmetic
for arbitrary fixed grids in the declared ranges. The harness admits ranks
through 315,537,984,001 whose elapsed seconds are at most the exclusive
civil end plus one day and two strides. It checks partial weeks at both ends and
requires witnesses beyond the maximum COUNT and beyond the civil era.
A positive minimum zone offset can place a SECONDLY seek thousands of
seconds past the era. The native test `fixed_zone_seek_past_era_costs_no_work`
checks the last supported hit and exhaustion with zero remaining work.

In [Ranked](../formal/Ranked.lean), `constructor_domain` derives the
alignment and arithmetic premises from the base formula.
`probe_domain` proves the rank and elapsed-time bounds include every
index through the probe following the first unsupported nominal hit.
`CalendarTraversal.fixed_probes` covers the general path from zero,
an initial seek with one day of offset slack, and the successor of any
live period. It includes the potentially negative weekly origin.
`grid_bounds_exact`, `clipped_slots` and `grid_candidates` relate these
endpoints to the complete ordered candidate list for arbitrary selectors
on the five fixed frequencies. The Rust assertions are a manual translation.
The checks leave Rust product generation, parsing and composition with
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
of the Rust expression. The compiled program has separate evidence below.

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
They exclude the final January lookup and do not measure MIR steps.

[Clock.lean](../formal/Clock.lean) extends both round trips to all
315,537,897,600 whole-second ticks in the UTC domain. Unix seconds range
from −62,135,596,800 through 253,402,300,799 inclusive. Accepted conversions
fit signed 64-bit integers. This model excludes leap seconds. The numeric
Unix conversions have captured proofs below. Correspondence for parsing
and formatting remains open.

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
lengths. The captured decimal and separator proofs below cover part of
the parser. Full correspondence with the Rust parser remains open.

[MonthSum.lean](../formal/MonthSum.lean) proves that the forward scan
starting at January needs exactly one lookup per preceding month. Eleven
lookups suffice for December. [Assembly.lean](../formal/Assembly.lean)
combines that scan with January.index and time arithmetic. Given validated
fields, the resulting tick is exactly the one that decodes to those fields.
Every intermediate in the final day and time expression fits i64. The
composition is a model proof. The compiler's translation of the caller
and the validation preconditions still require separate proofs.

## Rust correspondence for is_leap_year

[LeapUnit.lean](../formal/anneal/LeapUnit.lean) proves Anneal's Profile v1
`UnitTheorem` for a fresh capture of the Rust function in [lib.rs](../src/lib.rs).
The specification requires the unique normal result for every signed 32-bit
year to be the Boolean given by 400 dividing the year, or 4 dividing it and
100 failing to divide it. This includes negative years, zero and both endpoints.
The safety precondition is true for every input.

* The input proof covers every argument list accepted by the captured
  signature. The encoding and decoding proofs handle both signs.
* The execution proof checks the captured MIR statements and terminators
  against Anneal's step semantics. It proves signed remainder safety and
  follows each short-circuit path symbolically. The numbers in `advance`
  count steps to the next checkpoint. A fault, early return or different
  state fails that obligation.
* Anneal's `Executes` certificate gives safety, normal return and uniqueness.
  The [Gregorian theorem](../formal/Gregorian.lean) connects the result to
  divisibility. The unit theorem lifts this result to the captured program's
  behavior and checks static admission and body safety.

[LeapCapture.lean](../formal/anneal/LeapCapture.lean) separately replays
six inputs with 100 steps of fuel. These are useful regression checks.
For example, reversing the comparison with zero after remainder by 400 in
a scratch copy made the 1900 and 2000 checks fail. The symbolic proof also
failed to check at the last checkpoint, reaching Lean's heartbeat limit.
A proof timeout alone cannot distinguish incorrect code from insufficient
prover resources. Anneal also describes [differential trace comparisons](https://github.com/google/anneal/blob/30f745ebcf00f95a8ec8d326aa1d91b1209aca99/README.md)
across execution engines. The Occura check uses symbolic MIR execution and
does not require collecting native branch traces.

## Rust correspondence for days_in_month

The Result and CalendarError payloads use Anneal's experimental
[Profile v2](https://github.com/google/anneal/blob/30f745ebcf00f95a8ec8d326aa1d91b1209aca99/docs/semantics/PROFILE_CARD.md).
[DateUnit.lean](../formal/anneal/DateUnit.lean) proves WellFormedV2 and
an exact equivalence for BehaviorV2 at the days_in_month entry. For every
Int32 year and UInt8 month with empty caller memory, execution terminates
without a fault. Its only observable outcome is the expected return value
with empty caller memory.

* [Month.lean](../formal/anneal/Month.lean) checks every non-February byte
  by kernel reduction with a symbolic year. The 244 invalid months return
  InvalidMonth with the original byte. The model's internal zero length
  for invalid table indices never appears as a successful result.
* February requires the actual nested call. The proof follows the captured
  caller into the leap-year function, preserves the suspended frame and
  checks the return to the correct continuation. Both profiles use
  [Scalar.lean](../formal/anneal/Scalar.lean) for signed arithmetic.

## Rust correspondence for is_valid_date

[ValidUnit.lean](../formal/anneal/ValidUnit.lean) proves fault freedom,
termination and a unique Boolean result equal to `Civil.valid` for every
Int32 year and every pair of UInt8 month and day values. This includes
astronomical year zero and negative years. The recurrence parser's separate
restriction to years 1–9999 applies when parsing a recurrence fragment.

* [MonthCall.lean](../formal/anneal/MonthCall.lean) checks the return to
  the validator for each non-February month byte. February reuses the
  symbolic leap-year proof, preserving every suspended frame.
* [DayGuard.lean](../formal/anneal/DayGuard.lean) checks the by-value
  projection of the successful Result payload, the lower bound of one and
  the inclusive upper bound for each possible month length. An invalid
  month takes the error branch directly to false.

The two Profile v2 theorems cover specific entries with empty initial
caller memory. Arbitrary caller memory and a whole-program Profile v2
certificate remain outside these claims. The civil_tick replay checks both
entry theorems on the same capture as the nested parser proof.

### January day index

The pinned extractor rejects the core i64 div_euclid call. For nonpositive
years the Rust calculation uses truncation on the year and subtracts one
across the three leap terms. [January.lean](../formal/January.lean) proves
this expression equals Series.jan for every integer year and bounds the
intermediate results within i64 for every i32 input.
[Wide.lean](../formal/anneal/Wide.lean) proves the Anneal signed i64
division result for positive divisors up to 400. It also proves checked
addition, subtraction and multiplication return the exact result and a
clear overflow flag whenever the operands and result fit in i64.
[JanOps.lean](../formal/anneal/JanOps.lean) composes those results for
all nine arithmetic operations for every i32 year, assuming the correct
branch selects the dividend and correction.
[JanBranch.lean](../formal/anneal/JanBranch.lean) proves that selection
from the freshly captured entry for every i32 year. It checks initialization,
signed widening, subtraction with its overflow assertion and both comparisons.
At the join in block 7, local 2 holds the widened year minus one, local 6
holds the dividend and local 10 holds the correction.

[JanUnit.lean](../formal/anneal/JanUnit.lean) follows the remaining
blocks through multiplication, the division guards, quotient accumulation,
correction and return. For every i32 year, Occura.Jan.january establishes
WellFormedV2 and the unique returned scalar with empty caller memory.
Decoding that signed i64 scalar gives Series.jan exactly. This proof
covers the standalone entry. The execution proof also preserves the
suspended date frame when the loop calls jan.

[JanRun.lean](../formal/anneal/JanRun.lean) checks the captured Profile v2
entry by reduction with 110 steps of fuel at i32::MIN, zero, 1970, 10000
and i32::MAX. It compares the returned scalar and empty memory to the
reference result as a separate regression check.

### Civil date conversion

The pinned extractor rejects Range::contains and Result::unwrap in date.
Explicit comparisons and a match keep both the debug assertion and the
invalid-month panic in the source. The capture disables debug assertions.
The date input domain is the supported day indices 0 through 3,652,058.

[CivilEntry.lean](../formal/anneal/CivilEntry.lean) checks the date entry
through the first midpoint call and return for every encoded day. The
initial year interval is [1, 10000) and the first midpoint is 5000.
Occura.Conversion.midpoint also proves the nested call for any i32 midpoint
in the specified pre-call frame. It checks argument transfer, the suspended
caller, return to block 16 and the January value in local 31.

[CivilCompare.lean](../formal/anneal/CivilCompare.lean) proves that the
comparison keeps the midpoint as the lower bound on equality and on later
days. Earlier days make it the exclusive upper bound. Both paths restore
the loop-head state. Occura.Conversion.firstIteration composes the entry,
first midpoint, nested call and comparison for every supported day.

[YearOps.lean](../formal/anneal/YearOps.lean) and
[YearStep.lean](../formal/anneal/YearStep.lean) verify the signed i32
width test, checked sum and midpoint division on any interval satisfying
1 ≤ lo < hi ≤ 10000. [YearSearch.lean](../formal/anneal/YearSearch.lean)
follows each recursive step of DateBounds.years with a complete captured
iteration. For every supported day, 14 units of model fuel suffice to
reach block 20 with adjacent bounds y and y+1 and
Series.jan y ≤ day < Series.jan (y+1). This counts midpoint evaluations.
It gives no bound on individual MIR instructions or CPU cycles.

[YearOrigin.lean](../formal/anneal/YearOrigin.lean) verifies the second
January call site with a different return destination.
[DayIndex.lean](../formal/anneal/DayIndex.lean) composes the search,
lookup, checked subtraction and addition through block 24. The first
month is January and the one-based residual lies between 1 and the
length of the selected year, at most 366.

[MonthLookup.lean](../formal/anneal/MonthLookup.lean) checks the call to
days_in_month with the date frame suspended. February reuses the symbolic
leap-year proof with both callers on the stack. [MonthTest.lean](../formal/anneal/MonthTest.lean)
checks the Ok discriminant, unsigned length projection, widening and
inclusive comparison. [MonthAdvance.lean](../formal/anneal/MonthAdvance.lean)
checks the signed subtraction and the month increment for January through
November. [MonthLoop.lean](../formal/anneal/MonthLoop.lean) follows the
successful DateBounds.months run with 12 units of lookup fuel. It proves
the loop never skips December and selects the month and day in Civil.civil.

[DateFields.lean](../formal/anneal/DateFields.lean) proves the day fits
the unsigned byte field. [DateReturn.lean](../formal/anneal/DateReturn.lean)
checks the struct construction and return. [CivilUnit.lean](../formal/anneal/CivilUnit.lean)
composes the entire captured date entry. For every supported day, it
proves fault freedom and a unique return with empty caller memory. The
decoded year, month and day form a valid date whose ordinal equals the
input. The fourth field preserves that input. Conversely, the captured
entry decodes the mathematical ordinal of every supported Gregorian date
back to that date. The inverse uses the model encoder. Rust parsing,
formatting, out-of-domain calls and native struct layout remain outside
this claim.

### Decimal pairs and DATE-TIME syntax

[DecimalUnit.lean](../formal/anneal/DecimalUnit.lean) proves the unique
normal return of decimal_pair on all 65,536 byte pairs with empty caller
memory. [DecimalEntry](../formal/anneal/DecimalEntry.lean) follows input
packing and [DecimalGuard](../formal/anneal/DecimalGuard.lean) checks the
four ASCII bounds. A non-digit in either position returns None. For two
digits, [DecimalValue](../formal/anneal/DecimalValue.lean) checks the
subtractions, multiplication by ten and addition against BasicUTC.pair.
[DecimalOps](../formal/anneal/DecimalOps.lean) proves the byte decoding
and overflow facts used by these steps.

The pinned extractor rejected the earlier iterator closure, unsized slice
dereference and From conversion. The current local_fields helper takes
a fixed array and uses widening casts. [FieldEntry](../formal/anneal/FieldEntry.lean)
proves the captured branch for every 15-byte input. Only T and t in the
ninth position enter the decimal path. Every other separator yields the
unique normal return None.

[FieldCall](../formal/anneal/FieldCall.lean) proves the call and return
at each of the seven decimal call sites in local_fields. The theorem
starts at the call terminator with an empty destination and two immediate
byte arguments in the expected slots. It checks the captured block,
argument moves, destination and continuation. The same decimal execution
proof runs with the caller suspended and at the standalone entry. On
return, the two argument slots are empty, the destination holds the exact
Option result and every other local is unchanged. Both success and
rejection are covered for all byte values.

[FieldLoad](../formal/anneal/FieldLoad.lean) checks all fourteen byte
copies from the input array in order, skipping the separator.
[FieldCentury](../formal/anneal/FieldCentury.lean) connects the entry
and separator branch to those copies and the first decimal call. For
either accepted separator, the first result is the decoding of bytes
zero and one. If either byte is outside ASCII 0–9, badCentury proves
the unique normal return None for the entire local_fields helper,
regardless of the other thirteen bytes. This includes the early return
through Rust's question mark operator.

[FieldYear](../formal/anneal/FieldYear.lean) and
[FieldYearLow](../formal/anneal/FieldYearLow.lean) check each possible
decoded pair value from 0 through 99 separately, keeping the input bytes
symbolic. [FieldYearCall](../formal/anneal/FieldYearCall.lean) connects
the two calls and proves a malformed four-byte year always returns None.
[FieldYearUnit](../formal/anneal/FieldYearUnit.lean) proves that with an
accepted separator and four ASCII digits the captured Rust code stores
exactly 100 times the first pair plus the second, without overflow. The
lexical range is 0000 through 9999. Calendar validation rejects year zero.

[FieldMonth](../formal/anneal/FieldMonth.lean) follows execution from entry
through the third call and proves that a non-digit anywhere in the first
six bytes forces the unique normal return None.
[FieldOption](../formal/anneal/FieldOption.lean) checks the successful
Try::branch contract at all seven call sites and connects the month result
to the exact decoded value inside ControlFlow::Continue.

[FieldCarry](../formal/anneal/FieldCarry.lean) proves each decoded byte is
stored in its designated slot. [FieldChain](../formal/anneal/FieldChain.lean)
checks transitions between calls and the remaining early returns.
[FieldReturn](../formal/anneal/FieldReturn.lean) checks the final tuple
and Some construction, including field order and normal return.
[FieldUnit](../formal/anneal/FieldUnit.lean) composes these paths for every
15-byte input. Its reference appends a fixed Z to reuse the lexical grammar
in [BasicUTC](../formal/BasicUTC.lean). This tests the local date-time prefix
without assigning a time zone. The only behavior is a normal return of
the six decoded values on syntactic success or None on malformed input.

This theorem covers syntax only. For example, month 99 decodes to 99.
The numeric decision is checked separately below.

### Numeric DATE-TIME validation

[StatusOps](../formal/anneal/StatusOps.lean) checks the signed year and
unsigned time comparisons. [StatusUnit](../formal/anneal/StatusUnit.lean)
follows the captured local_status branches through the enum return.
For years 0000–9999, every byte-valued hour, minute and second, and a
Boolean equal to Gregorian date validity, the unique normal return equals
the classification in [DateTime.validate](../formal/DateTime.lean).
The captured variants in declaration order are Valid, Invalid and
LeapSecond. Second 60 takes precedence even for an invalid date. This
diagnostic priority is a profile decision.

The [date validator proof](../formal/anneal/ValidUnit.lean) establishes the
Gregorian predicate independently. The parser now computes it even on
second 60 and year zero. The nested proof below connects that result to
the diagnostic decision. An unbounded implementation proof of slice
conversion and mapping from enum variants to public errors remains open.

### Civil tick arithmetic

[TickOps](../formal/anneal/TickOps.lean) checks the six signed i64 inputs
and the MIR sequence for a checked operation, its overflow assertion and
the move of the result. [TickUnit](../formal/anneal/TickUnit.lean) follows
all nine operations through the normal return of civil_tick. For every
supported Gregorian date and valid time, civilTick proves the unique
return is exactly [Clock.tick](../formal/Clock.lean), with no intermediate
overflow. Decoding the result recovers the original fields. Conversely,
roundTrip proves that every tick from 0 through 315537897599 has exactly
representable input components that reproduce it.

The inputs are the mathematical January day index, days preceding the
month, one-based day of month, hour, minute and second. The proofs for
January and preceding months check their own captured entries.

### Fixed-width parser composition

The civil_tick check captures parse_basic and all nine dependencies in a
single MIR program. [ParserFrame](../formal/anneal/ParserFrame.lean) keeps
the active body and suspended caller explicit. [ParserEdges](../formal/anneal/ParserEdges.lean)
checks that entry passes any 15-byte array unchanged to local_fields.
At the decoder return, None yields Malformed. For a returned tuple,
[ParserDate](../formal/anneal/ParserDate.lean) checks all six projections,
retains the year and passes year, month and day to is_valid_date.

[ParserValidation](../formal/anneal/ParserValidation.lean) follows the
validator into days_in_month and, for February, is_leap_year. It proves
that the parser receives Civil.valid in its destination slot. The composed
validateTuple theorem starts at a decoded tuple with a four-digit year
and five byte fields. For accepted inputs it checks that jan receives the
original year. It assumes no date validity.

[ParserStatus](../formal/anneal/ParserStatus.lean) starts at the date
validator return with its Boolean equal to Civil.valid. It checks the
argument moves and executes local_status with parse_basic suspended.
[ParserDecision](../formal/anneal/ParserDecision.lean) then proves both
error returns and the valid continuation up to the call to jan. The
branch agrees with DateTime.validate for years 0000–9999 and all three
byte-valued time fields. In particular, second 60 yields LeapSecond even
when the date is invalid. The civil_tick check also replays the standalone
localStatus theorem on this same capture.

[ParserJanuary](../formal/anneal/ParserJanuary.lean) runs the same January
proof used by date conversion. It checks the write of Series.jan to the
parser and the transfer of year and month into days_before_month. The
tupleReturn theorem connects validation to the final result conditional
on the month loop reaching the specified return state.
[ParserMonth](../formal/anneal/ParserMonth.lean) discharges that condition
for every admissible tuple. Its decodedReturn theorem covers every
four-digit year and all five byte fields without assuming either offset.

[ParserReturn](../formal/anneal/ParserReturn.lean) starts at the return
from days_before_month with supported fields and both correct offsets
already in their slots. It checks all four byte-to-i64 conversions.
[ParserTick](../formal/anneal/ParserTick.lean) checks the argument moves,
executes civil_tick with parse_basic suspended and checks the return to
the caller. The remaining instructions construct Accepted with the exact
model tick and return normally.

[ParserLexical](../formal/anneal/ParserLexical.lean) proves the complete
return from the decoder result, including malformed input, using the
field bounds implied by the grammar. [ParserUnit](../formal/anneal/ParserUnit.lean)
connects the decoder to the parser. Its decoderCall theorem executes
local_fields with parse_basic suspended and returns the exact lexical
result to slot 9. The same decoder proof also runs at its standalone entry.

The parseBasic theorem covers every 15-byte array with empty caller memory
under Anneal Profile v2. It proves fault freedom and a unique normal return
matching the model, including malformed bytes, invalid fields, unsupported
leap seconds and the exact civil tick on success. No time zone is applied.

The enclosing parse_local adapter checks the input length and maps the
four results to public values and errors. Anneal rejected the borrowed
str field of recurrence::Error under its Profile v2 owned data rules.
The adapter remains outside this capture.

[ParserAdapter](../formal/anneal/ParserAdapter.lean) models the public
Instant adapter as a relation over arbitrary byte lists. Missing Z or z
yields an unsupported time basis before length checking. With a suffix,
a prefix of any length other than 15 is invalid. For the remaining inputs
the relation uses BehaviorV2 of the captured parse_basic and decodes its
actual signed return value. The adapterExact theorem proves totality and
exact agreement with BasicUTC.instant. The adapterAccepted theorem gives
both directions of the spelling and tick correspondence. These theorems
cover the wrapper model. Correspondence of the Rust string operations
and diagnostic mapping remains open outside the bounded check below.

### Days preceding a month

[PrefixUnit.lean](../formal/anneal/PrefixUnit.lean) proves the unique normal
return of the captured days_before_month entry for every i32 year and
month 1–12 with empty caller memory. The returned i64 decodes to Civil.before.
At each [loop comparison](../formal/anneal/PrefixGuard.lean) the accumulator
counts the days preceding the current month. [PrefixLookup.lean](../formal/anneal/PrefixLookup.lean)
follows the nested days_in_month call and February's is_leap_year call.
[PrefixAdd.lean](../formal/anneal/PrefixAdd.lean) checks the successful
Result projection, widening, addition, increment and overflow assertions.
The difference between target and current month decreases on each taken
branch. The panic branch is unreachable under the stated month precondition.
No claim is made about calling this private helper with invalid months.

### Instant to Unix seconds

[UnixSeconds.lean](../formal/anneal/UnixSeconds.lean) verifies the captured
Instant::unix_seconds entry with empty caller memory for every whole-second
tick in Clock.domain. It checks the Instant field projection, subtraction
of the 1970 epoch, the overflow assertion and the return. Both signed i64
encodings decode exactly. Adding the mathematical epoch to the returned
seconds recovers the input tick. The proof assumes an in-domain Instant.

### Unix seconds to Instant

[UnixGuard.lean](../formal/anneal/UnixGuard.lean) follows both rejection
paths of the captured Instant::checked_unix helper. [UnixInput.lean](../formal/anneal/UnixInput.lean)
proves Occura.Input.convert for all signed 64-bit inputs with empty caller
memory. The unique behavior returns Some with exactly the mathematical
tick when the unbounded sum lies in Clock.domain, and None otherwise.
The guards reject even inputs that would overflow the epoch addition
before performing it. [Boundary tests](../tests/audit.rs) exercise the
public API using widened arithmetic.

The pinned extractor rejected the former Option::filter closure. The
explicit guards now capture, but Profile v2 still rejects the borrowed
string fields of the public Error enum. The Lean proof therefore stops
before Instant::from_unix maps None to Error::OutOfRange via Option::ok_or.

### Public Unix conversion with Kani

The [Rust harness](../src/recurrence/calendar/verification.rs) passes an
unconstrained i64 to Instant::from_unix. It computes the mathematical sum
in i128, using the numerical constants from Clock.unix_domain independently
of the engine. It checks the exact stored tick and unix_seconds round trip
on success, and exactly Error::OutOfRange on rejection. There are no input
assumptions or data-dependent loops in this check.

Reproduce on Linux x86-64 from the repository root with rustup available.

```sh
cargo install --locked --version 0.68.0 kani-verifier
cargo kani setup
cargo kani
```

[Kani](https://github.com/model-checking/kani/releases/tag/kani-0.68.0)
uses bounded model checking. This harness covers the full finite input
space under Kani's translation and checks. It uses nightly-2026-08-21
and CBMC 6.11.0. Trust extends to that compiler, Kani, CBMC, its solver
and the manual translation of the specification into Rust assertions.
The result is independent of the Anneal capture. Composing the public
wrapper with the numeric theorem in Lean remains open.

### Bounded DATE-TIME parser check

The same cargo kani command runs local_grammar with an unwind bound of
16 and unwinding assertions enabled. It checks the actual local_fields
helper on an arbitrary 15-byte array. The harness checks all six numeric
fields against their decimal weights and rejects malformed syntax.
The domain includes non-UTF-8 bytes. The check ends before interpreting
field values as dates or times. The assertions are a manual translation
of the grammar and share the Kani trust boundary above.

The utc_adapter harness compares the public Instant parser with the
byte-level adapter rules for all ASCII strings of length 0 through 17.
It checks suffix priority, length, all diagnostic strings and the exact
Instant returned on success. Both sides use parse_basic. This isolates
the wrapper from the arithmetic checked by Anneal. The unwind bound of
25 includes the comparison of the longest diagnostic (24 bytes). Native
[regressions](../tests/recurrence.rs) exercise multibyte replacements and
longer inputs.

The non_ascii_utc harness covers the remaining valid UTF-8 strings up
to 17 bytes with the same unwind bound. It takes the first valid prefix
of an arbitrary 17-byte array and requires at least one non-ASCII byte.
Every shorter string can be followed by 0xff to terminate that prefix.
This coverage argument relies on the standard library's utf8_chunks
contract. [BasicUTC.nonASCII](../formal/BasicUTC.lean) proves at every
length that such bytes rule out even a leap-second diagnosis. The
harness checks the exact syntax error for a Z or z suffix and the UTC
requirement otherwise. Public Rust inputs longer than 17 bytes remain
outside both bounded checks.

The utc_numeric_status harness uses an unwind bound of 20. It checks the
public Instant parser on all 14 independent decimal digits with uppercase
T and Z. An independent month table and Gregorian leap-year predicate
select the expected outcome. The harness checks success, Invalid or
Unsupported, including the precedence of second 60. Exact error strings
and the numeric tick on success are outside this check.

The unix_epoch_time_fields harness runs with an unwind
bound of 20 and unwinding assertions enabled. It varies all six ASCII
digits in 19700101THHMMSSZ independently and both letter cases at each
separator. Each digit is constrained to 0–9. The Kani-only harness uses
the pinned nightly’s ascii_char feature
to form a fixed-size string. The public parser must return the exact Unix
second for a valid time or the expected Invalid or Unsupported variant.
All three assertions are reachable. The [native audit](../design/audit.rs)
enumerates all one million uppercase tokens in this family.

With the same unwind bound, malformed_utc_ascii checks every 16-byte
ASCII input that violates the digit, separator or suffix grammar. The
assumptions exclude well-shaped tokens even when their dates are invalid.
Both rejection assertions are reachable. A missing Z or z takes precedence
over other syntax errors. Neither check verifies diagnostic text. Other
lengths, non-ASCII inputs and well-shaped tokens on other dates remain
outside these checks. The same Kani trust boundary applies.

```sh
cargo test --locked --release --manifest-path design/Cargo.toml --test audit -- every_epoch_time_token --ignored
```

### COUNT and INTERVAL parsing

[Positive](../formal/Positive.lean) defines decimal value by positional
weights and proves a guarded left-to-right scan equivalent for any
length. The guard ensures both multiplication and addition stay within
2,147,483,647. The [profile](rfc5545.md#rule-bounds-and-set-operations)
requires a nonempty digit string and a positive result.

[AppendDigit](../formal/anneal/AppendDigit.lean) proves normal return
and the exact result of the captured Rust append_digit function for
every prefix in 0–2,147,483,647 and digit in 0–9. Rust computes the
candidate in i64 before checking the limit. Even the largest rejected
candidate is at most 21,474,836,479. Both overflow assertions are
discharged under these preconditions.

[PositiveStep](../formal/anneal/PositiveStep.lean) proves the captured
Rust byte step for every in-range prefix and all 256 byte values. It
checks both ASCII bounds, subtraction of 48, widening to i64, the
nested append_digit call and the Option return. The pinned extractor
rejected is_ascii_digit, so the step matches the ASCII digit range
directly. [ByteOps](../formal/anneal/ByteOps.lean) supplies the same
byte arithmetic lemmas as the DATE-TIME proof.

[PositiveTrace](../formal/anneal/PositiveTrace.lean) feeds each decoded
MIR return into the next step. It derives the prefix invariant and proves
totality, exact acceptance and rejection for any byte list. A trace
inspects at most one byte per input position, with equality on success.
The work measure counts inspected bytes, excluding MIR instruction costs.
At end of input [PositiveFinish](../formal/anneal/PositiveFinish.lean)
proves that the captured finalizer rejects zero and casts every other
in-range accumulator to u32 without losing any bits. The trace uses its
decoded return. The positive_step_domain Kani harness independently checks
every byte and in-range prefix against a widened i128 expression.
positive_finish_domain checks the finalizer on the entire prefix domain.

Two Kani harnesses check the [Rust positive helper](../src/recurrence/rule.rs)
on all ASCII lengths 0–11 with unwind bound 20. This covers both the
profile and u32 overflow thresholds, including a leading zero.
positive_integer compares acceptance with a widened u64 accumulator.
positive_result checks the exact error or, on success, the low 32 bits
of the decimal value. The Lean theorems wideSafe and lowAccepted justify
the width and the modular comparison respectively. The translation to
assertions is manual. Anneal profile v2 rejects the borrowed str in
the Error payload of positive. [Native tests](../tests/periods.rs)
also exercise leading zeros at the rule byte limit.

The positive_slice capture selects positive_scan, the production
slice loop returning Option, without the diagnostic wrapper or Kani
instrumentation. [PositiveSlice](../formal/anneal/PositiveSlice.lean)
constructs a canonical caller allocation for each list of 0–65,536
bytes. It proves initialization, bounds, alignment and validity of
the shared reference, including length zero. Starting from that query,
firstLength follows the compiled initialization, reborrow and sliceLen
call to the first comparison. The accumulator and index are zero,
the measured length equals the input length and memory is unchanged.
This covers a single live allocation at offset zero.

[SliceGuard](../formal/anneal/SliceGuard.lean) starts at the loop
header with any cursor from zero through the slice length. At the
end, including on empty input, execution branches to the finalization
block. Otherwise the compiler reads the slice metadata again for its
bounds assertion. Both lengths equal the mathematical list length,
and execution reaches the indexed load with the original cursor.
The proof allows a previous metadata value in the temporary slot.

[SliceRead](../formal/anneal/SliceRead.lean) follows the dynamic index
from the Rust local through slice address calculation and the one-byte
memory read. For every in-bounds cursor, readStep composes the guard,
bounds assertion and assignment. At the call site the byte argument
equals the corresponding list element, with caller memory unchanged.
[SliceCalls](../formal/anneal/SliceCalls.lean) follows both calls into
their initial frames. The digit step receives the accumulator and
selected byte. At the end of input the finalizer receives the accumulator.
Both preserve the caller allocation at entry.

[SliceFinish](../formal/anneal/SliceFinish.lean) starts at the loop
header with the cursor equal to the input length and an accumulator
in 0–2,147,483,647. It proves that the nested finalizer and the outer
scan return None for zero and the exact u32 otherwise, with unchanged
caller memory. For an empty numeric token the proof runs from entry
to the unique terminal outcome. An empty numeric token differs from an empty schedule.

[SliceDigit](../formal/anneal/SliceDigit.lean) follows one in-bounds
step through the production digit decision and back to the scanner.
A non-digit or a prefix exceeding 2,147,483,647 returns None immediately
regardless of the suffix. The general loop back edge and composition
from arbitrary nonempty input to the final result remain open.

The separate numeric_loop harness checks positive_bytes on arbitrary
byte slices of length 0–65,536. Run with Kani 0.68.0 on PATH.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test kani -- --ignored
```

Only this build enables the experimental loop contract. A second cursor
counts down from the slice length. A u64 reference accumulator follows
Positive.scan, checking the decimal bound before multiplication. The
invariant relates both cursors and accumulators at entry and after each
successful step. Assertions check rejection, the final value, the exact
error and strict decrease of the remaining length. The latter is explicit
because the experimental loop_decreases annotation did not reliably
produce a check. The unwind bound of 20 covers auxiliary loops such as
error string comparison. The numeric loop uses induction.

The [runner](../design/kani.rs) requires successful entry, step and
progress checks and a reachable maximum length. Trust includes Kani's
loop transformation and CBMC's symbolic array representation. Scratch
mutations to stall or skip a byte, reject the upper bound, suppress a
rejection or change the diagnostic all failed verification.

[ReferenceFits](../formal/anneal/ReferenceFits.lean) proves that the
captured Rust reference guard returns Positive.fits for every pair of
u64 arguments. For an in-range prefix and a decimal digit, agreement
relates both MIR returns to the unbounded sum. The reference checks
before multiplying, while append_digit checks after adding. Only on
this digit domain does the guard theorem justify the arithmetic test.

[ReferenceByte](../formal/anneal/ReferenceByte.lean) follows the compiled
reference through the ASCII bounds, subtraction, unsigned widening,
nested guard call and checked multiplication and addition.
[ReferenceDigit](../formal/anneal/ReferenceDigit.lean) proves its exact
Option return. For every prefix in 0–2,147,483,647 and all 256 byte
values, stepAgreement decodes both captured returns and proves equality
to the same mathematical decision. Invalid bytes and oversized sums
yield None. Zero remains a valid prefix until finalization.

The outer loop invariant, cursor updates and final assertions still
rely on manual translation. The Kani and Anneal compiler builds are
separate. Equivalence across builds and the end-to-end proof through
the str adapter remain open.

### Clock selector items

For DATE, `ClockSelector.dateAxisExact` and `dateAxisLeap` in
[ClockList](../formal/ClockList.lean) prove that a split list produces
an empty axis exactly when every item is grammatical, including 60 for
seconds. The remaining list and historical capture claims below describe
the standalone and timed profile. Binding and rebinding are tested in Rust.

[ClockSelector](../formal/ClockSelector.lean) models a single BYHOUR,
BYMINUTE or BYSECOND item under RFC 5545 §3.3.10. The proofs characterize
accepted values, unsupported second 60 and invalid items for every input
list. One or two digits are allowed, including a leading zero.

The Rust helper pads single digits with ASCII zero and calls the same
decimal_pair as the DATE-TIME parser. [ClockStatus](../formal/anneal/ClockStatus.lean)
proves the captured clock_status function returns the exact status for
every u8 with each field's limit. The range check runs first, so 60 is
out of range for hours and minutes and unsupported for seconds.
[ClockAdapter](../formal/anneal/ClockAdapter.lean) composes two separate
MIR returns. A successful decimal result supplies the same byte to
clock_status, and the resulting adapter relation agrees with the model
on every byte list. Anneal rejected the original iterator closure and
the reference in the error payload. Slice matching, padding, choice of
limit, handoff between functions and diagnostic mapping remain modeled.

`cargo kani --harness clock_item` checks the [Rust helper](../src/recurrence/rule.rs)
for all ASCII inputs of zero through three bytes with each of the three
limits, both DATE and timed contexts and an unwind bound of 25. The assertions distinguish syntax and
range errors within the model's invalid outcome. The public parser rejects
an empty part before calling the helper. [Integration tests](../tests/periods.rs)
cover this distinction and all decimal spellings. The Kani assertions
are a manual translation. Wider inputs remain outside this check.

[ClockList](../formal/ClockList.lean) proves that splitting on ASCII
comma accepts exactly one or more valid items joined by commas.
It characterizes the first error by a prefix of valid items. On
success the reference set enumerates the field domain
in strictly increasing order, including each selected number once.
[ClockListAdapter](../formal/anneal/ClockListAdapter.lean) proves the
modeled call trace total and deterministic for every list. It stops at
the same error and succeeds exactly on the supported list grammar.
Given any sorted permutation of its raw values, collapsing adjacent
duplicates yields exactly the reference list, in order. The trace is
a Lean relation over calls to the item adapter.
It does not capture Rust's split, collection, sort or deduplication.
The [property tests](../design/properties.rs) exercise those operations
through public daily expansion and check diagnostic precedence separately.
Validation in context and composed parser correspondence remain open.

### Reproduce the optional Anneal checks

Use a scratch checkout of [Anneal at 30f745e](https://github.com/google/anneal/tree/30f745ebcf00f95a8ec8d326aa1d91b1209aca99)
on Linux x86-64. Set ANNEAL_ROOT to its absolute path. The extractor needs
the rustc-dev and llvm-tools-preview components from the pinned compiler.
Use Elan with the Lean version pinned in Occura's formal directory.

```sh
export ANNEAL_ROOT=/absolute/path/to/anneal
cd "$ANNEAL_ROOT"
rustup toolchain install nightly-2026-05-31 --component rustc-dev --component llvm-tools-preview
cargo +nightly-2026-05-31 build --locked -p anneal-rustc-capture
cd trusted/lean
cp -R ../../theory/Anneal .
```

In that scratch trusted/lean directory use this lakefile.toml.

```toml
name = "checkCapture"
[[lean_lib]]
name = "Trusted"
[[lean_lib]]
name = "Anneal"
```

Run `lake build Anneal.MirWp.Execution Anneal.MirWp.V2StepShield Anneal.MirWp.ProofErgonomics` there. Then run this from Occura's root.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test anneal -- --ignored --nocapture
```

The [Rust tests](../design/anneal.rs) capture selected functions from the
working tree with overflow checks, optimization level zero
and the x86_64-unknown-linux-gnu target. Each checks the compiler commit and
selection. Captures of recurrence functions enable the recurrence feature.
The positive_integer capture also sets occura_loop to include the
reference byte step and guard. The loop instrumentation requires kani as well and
stays disabled during capture.
The other captures enable no features. Each run builds fresh Lean modules,
checks the requested theorem’s axioms and replays its dependency closure using
con-ron in verified mode. The Profile v1 run accepted 3,182 declarations.
The Profile v1 Captured.lean had SHA-256
`14745c07b33bd3c2b190fcbd35c561e79d0ce8ceaac259caf51cbe76e19f824b`.
Each run keeps the capture and proof artifacts under design/target/anneal.
The caller supplies the pinned Anneal build. Its provenance remains a trust
assumption. This optional test runs separately from the core proof CI job.

## Trust boundary

The mathematical proofs rely on the Lean kernel, standard logical axioms
and execution environment. Human review connects the definitions to the
intended calendar and RFC semantics. For the captured functions, the additional trust
boundary includes the pinned compiler, MIR extraction and Anneal semantics.
The proofs cover the specified MIR entries. They provide no guarantee about
backend code generation, other build configurations, timezone data or the
rest of the recurrence engine. No official Anneal audit receipt was issued.

## Dense IANA successor

[DenseSeek](../formal/DenseSeek.lean) proves minimality on a fixed
grid under a constant offset. For a stride of at most one day and a
seed at least a day before the lower bound, it bounds the visited
local labels between two days before and three days after that bound.
The debit theorem identifies the final charged period by its start.
Every earlier period's inherited clock is before this start. The formula
therefore includes a final visit even when the candidate itself is late.

The Rust implementation requires an IANA snapshot, an unbounded plain
fixed rule and empty compiled inclusion and exclusion sets. It checks
for transitions over the extended neighborhood and falls back when
that check fails. The proof assumes the constant offset. It relies on
the pinned data, Jiff's transition iterator, absolute offsets below one
day and correct implementation of the arithmetic. Unit tests compare
3,060 combinations of lower bound and offset against period-by-period
charging. Integration tests compare the optimized and explicit-clock
paths at exact and insufficient budgets across three zones. The
SECONDLY regression checks the 172,800-unit threshold separately.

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
accepted case. The loop correspondence between `Debit.loop` and the
closed form is argued in the module comment but not mechanized: the loop
cannot stop before the minimizing label, and every later label maps
after the minimum. The [native comparison](../src/recurrence/transition_tests.rs)
checks each accepted reply against the collector at exactly the reported
work and one unit less. The default run covers New York and Lord Howe,
three rules, two seeds, 27 cursors and all 25 policies. The ignored full
sweep adds Apia (including the 2011 date-line jump), Kathmandu, Dublin's
negative daylight saving time and Troll's two-hour change, seven rules and
a seed at second 01 that places `h + 1d - 1` on a period boundary. It
accepts 160,050 calls, 9,405 of them policy errors, and declines 75 DAILY
calls with `Overlap::Skip`. The counted sweep accepts 27,130 calls, 7,056
of them exhausted. It starts Apia in December 2011 so that COUNT can end
before, during or after the date-line jump. Run it with
`cargo test --release --all-features --lib one_change -- --ignored`.
Deliberate faults in the error cost, error condition, boundary image,
debit bound, quota cap, relevance bound and overlap branch each fail it.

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
`counted_weekday_cycles_match_generic_at_every_debit` compares a rule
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

No Lean theorem or Kani harness covers this skip yet. The evidence is
differential testing. Treat the argument below as a proof obligation.

The collector skips whole periods of a counted rule when
[RRule::uniform](../src/recurrence/rule.rs) holds. The first period
runs normally because DTSTART clips it. The candidate count is read
from the second period. Every later period that ends at or before the
lower bound less the largest offset holds that many candidates, all at
or after DTSTART and all before the window. Each skipped period debits
one unit plus one per additional candidate and spends one COUNT slot
per candidate. The skip stops one slot short of COUNT so the ordinary
guards handle exhaustion. Explicit exclusions do not affect COUNT and
skipped labels precede the window, so explicit sets do not disable it.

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
named `counted_uniform_periods_match_generic_at_every_debit` and
`counted_zone_skip_matches_generic_at_every_debit` compare each
accepted shape with the same rule listing all twelve months, which
selects the same dates and disables the skip. They cover every budget
through the first success across next, matches, between and resume,
with RDATE and EXDATE, both built-in policies and starts in a gap and
a fold. Rejected shapes such as a fifth weekday or mixed ordinal signs
are included to show they still agree.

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
