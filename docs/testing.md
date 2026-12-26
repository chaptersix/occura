# Testing a recurrence change

1. State the input domain, profile and expected result. Add a test before
   editing the evaluator. Reproduce the failure on the old code.
2. Extend the independent model if the feature is in its domain. Keep it
   simple. For example, increment by calendar months in the model while the
   production selector filters days by period index.
3. Check a disagreement against the RFC, errata and versioned policy. Either
   side can be wrong. A minimized case starting on Saturday 1974-09-07
   exposed an oracle bug. A Friday at UNTIL still belongs to the last week,
   even when that week's Saturday is beyond the bound.
4. Fix one cause and keep the test. Retain proptest regression seeds in
   design/properties.proptest-regressions and turn fuzz crashes into named
   Rust tests. Recheck the same seed and broader suite after refactoring.

## Local commands

External tools and the checks that use them are declared in
[mise.toml](../mise.toml). Install [mise](https://mise.jdx.dev) 2026.12.15
or later, run `mise trust` once, and run a task from anywhere in the
repository. mise installs the pinned tools that the task needs, Rust
included.

| Task | What it runs |
|---|---|
| `mise run check` | Formatting, clippy, the crate in three feature modes, the design tests, the host API and packaging |
| `mise run sweeps` | The ignored long tests, optimized with overflow checks and debug assertions. Set `PROPTEST_CASES` for more cases |
| `mise run fresh-properties` | [Every property from a new seed](#fresh-seeds). Not part of `verify` |
| `mise run newest-rust` | [`check` with the newest stable Rust](#rust-version). Not part of `verify` |
| `mise run bench` | Benchmark answers and allocation assertions |
| `mise run proofs` | [The Lean audit](verification.md#core-model-checks), about four minutes |
| `mise run verus` | [The Verus proof](verification.md#verus-proof-of-the-one-change-successor) of the one-change successor, about ten seconds. Pinned for Linux x64 and Apple silicon |
| `mise run kani-types` | [Compiles the Kani harnesses](verification.md#running-the-kani-harnesses) in `src/` against stand-in types, in seconds. It proves nothing |
| `mise run fuzz` | [Bounded fuzz runs](#fuzzing) |
| `mise run msrv` | Builds with the minimum supported Rust |
| `mise run no-std` | Builds for WebAssembly and Armv6-M, and the host API crate for WebAssembly |
| `mise run python` | Builds [the Python package](../bindings/python) and tests it on its oldest and newest Python. A nightly run also does so [on macOS and Windows](#macos-and-windows) |
| `mise run verify` | All of the above, which is what CI runs |
| `mise run host` | The tests and the example of [the host API](host.md) crate |
| `mise run formats` | What each format still lacks. See [the playbook](formats.md) |
| `mise run limits` | Documented limits that lack an [edge test](#limits) |
| `mise run compare-dateutil` | The python-dateutil comparison of UTC rules |
| `mise run compare-collector` | [The collector comparison](#collector-comparison) with an earlier commit. Not part of `verify` |
| `mise run mutants` | [Mutation testing](#mutation-testing). Not part of `verify` |
| `mise run compare-ends` | [The comparison of the overlap model](#event-ends-and-overlap) with ical-rs, ical4j and libical. Needs a C compiler. Not part of `verify` |
| `mise run kani` | [Every Kani harness](verification.md#running-the-kani-harnesses), on Linux x64. Hours of work, so a nightly workflow runs it in shards. Not part of `verify` |
| `mise run kani-unproved` | The Kani harnesses that are not proved, and whether their issues are open. Needs `GH_TOKEN`. Not part of `verify` |
| `mise run compare-js` | [The JavaScript comparison](#zoned-javascript-comparison) |
| `mise run duckdb` | [The DuckDB prototype](../design/duckdb.md). Not part of `verify` |
| `mise run record-temporal` | Regenerate [the recorded Temporal results](#temporal) |
| `mise run record-ical-rs`, `record-ical4j`, `record-icaljs` | Regenerate [what three libraries return for a series](#recorded-icalendar-series). Not part of `verify` |

[CI](#ci) runs the parts of these tasks side by side.

A design test fails if an `#[ignore]` test is run by no mise task. Another
fails if a Kani harness is run by no test in [the runner](../design/kani.rs),
or if [the list of unproved harnesses](../design/unproved.rs) and the
verification document differ.

`mise tasks info TASK` prints the commands. They are plain cargo commands
and run without mise if the tools are installed. The main crate has no
property or fuzz dependencies. For one part of the design tests, name it:

```sh
PROPTEST_CASES=4096 cargo test --locked --manifest-path design/Cargo.toml --test properties
mise run compare-dateutil
```

The last command compares with python-dateutil 2.9.0.post0. mise installs uv,
which supplies Python 3.13 and the package for that command. The test checks 105 UTC rules with 20 occurrences
each. CI runs Rust properties with automatic shrinking and replay. To repeat
an exploratory run, set PROPTEST_RNG_SEED to a fixed unsigned integer before
invoking Cargo.

[enumeration.rs](../design/enumeration.rs) expands typed rules in small
calendar periods using Chrono and ordinary vectors. It enumerates dates
and field domains before selecting positions. It clips at DTSTART and
the inclusive civil horizon only after positioning. A period limit error
means the reference result is incomplete. [reference.rs](../design/reference.rs)
compares synchronized UTC fixtures across all seven frequencies with
public range, continuation, membership and successor queries. These tests
use bounded dates and small products.

[projection.rs](../design/projection.rs) inverts synthetic clocks by
checking every UTC segment. It counts surviving nominal groups, applies
UTC bounds per branch or local bounds before projection, resolves RDATE
and EXDATE independently and sorts the resulting instants. Daily tests
exercise 288 combinations of local time basis, transition width, successful
policy pair and bound. Explicit dates also test rejection at compilation.
These checks assume validated inputs, isolated transitions and a sufficient
civil horizon. They do not cover arbitrary TZif data, query-specific error
precedence or every combination of selectors.

The elapsed_sub_daily_rules property covers `SubDaily::Elapsed`. The model
walks real time from the resolved start, reads the fixture clock at each
step and filters the reading. It compares pages, membership, successors and
window minima on caller tables and bundled zones, over a gap and a fold in
New York, London and Lord Howe. Work counts are checked by unit tests only.

[cursor.rs](../design/cursor.rs) pages with `first_page` and `next_page`. The
clock model lists each restart from which no later instant is lost, by
resolving every earlier label. A generated daily rule next to a synthetic
change must match the model's pages, and each cursor's restart must be on
that list. A second property compares cursor pages, instant pages and one
large page for bundled zones, seven frequencies and explicit dates, with
each cursor saved and restored. Both default to a few hundred cases. Set
PROPTEST_CASES for more. [Hand-written cases](../tests/cursor.rs) cover each
kind of mismatch, damaged and forged text and a bound on the work per page.

[work_tests.rs](../src/recurrence/work_tests.rs) checks the
[two promises about work](engine.md#what-work-promises) for every query form
over a table of rules, bounds, explicit dates, cursors, zones and policies.
The test build counts evaluated periods and resolved labels at the calls that do
them. For explicit dates, elapsed steps and arithmetic answers the counter
stands beside the step. A missing charge fails. Elsewhere, a test that knows a
sufficient budget asserts the answer from there on, and below it either that
answer or `BudgetExceeded`. Do not assert `BudgetExceeded` one unit below a
known cost unless the unit's definition implies it, as for a UTC page of n
instants with n − 1 units.

[mode_tests.rs](../src/recurrence/mode_tests.rs) holds a table of rules, each
with the way of searching it must select. Each row runs against the general
form of the same scan, which starts at DTSTART and expands every BY part, from
several lower bounds and from every restart period that a cursor may name. A new
way of searching does not compile without a name in the test, and a named one
without a row fails it. Rules in elapsed time run against an equal rule that
tests every step.

The design test crate enables the IANA adapter without changing public
crate defaults. The iana_transition_series test compares bundled 2026f
against seven fixed UTC transition fixtures for New York, London, Lord
Howe and Apia. It checks counted schedules with additions and exclusions
under all 16 successful policy pairs, including a 24-hour gap. Fixture
offsets apply only to the tested windows.

[model.rs](../design/model.rs) generates complete UTC result sets from a
12-byte input using Chrono dates. It advances weeks, months and years,
handles last weekdays, count or inclusive end, additional dates, exclusions
and duplicates, then compares membership, strict successor and every page
of a generated range. Its seven pattern families are a sample of the
supported grammar. It never calls Occura for the reference expansion.
A separate property inverts a synthetic clock by checking candidate offsets
against their UTC intervals. It covers literal matching for isolated gaps
and folds. The clock_list property builds daily rules with a synchronized
midnight start and one BYHOUR, BYMINUTE or BYSECOND list. It checks the
first UTC day against domain enumeration, including duplicates, padded
digits and preservation of the original text. Additional properties
exercise Unicode parsing and signed monthly positions. A separate test
compares ISO week numbers over a full Gregorian cycle.

### Event ends and overlap

The engine has [event ends](rfc5545.md#event-ends-and-durations) and
[the overlap query](engine.md#occurrences-that-overlap-a-window), with
[tests of the examples of the query](../tests/spans.rs). The independent model of
both came first.
[duration_reference.rs](../design/duration_reference.rs) was written from the
documents alone: those two sections, and for DATE clock selectors, the empty
schedule and rejected labels [Supported input](engine.md#supported-input),
[When a DST error affects a query](engine.md#when-a-dst-error-affects-a-query), the
[fragment parser](rfc5545.md#what-does-the-fragment-parser-accept) and the
[RECUR reader audit](rfc5545.md#recur-reader-audit). It reads a fragment, computes each end and answers a window
query in two ways: by a filter over every occurrence since DTSTART, and by the
search that the profile describes. Offsets come from
[the TZif decoder](#zone-data).

[duration_cases.rs](../design/duration_cases.rs) is a table of hand-derived cases
with the reasoning for each: every example of the profile, gaps and overlaps
from half an hour to 40 hours under every policy, each basis, reading faults and
their order, limits, cursors, sets and error policies.
[durations.rs](../design/durations.rs) runs it through the model and checks
properties: the two ways agree, pages of any size join to the same items or the same
fault, adjacent windows join, an empty window has nothing, each end reads the
wanted label, DTEND equals DURATION where the profile says so, and a set merges by
start. It also compares 100,000 ends around real changes with jiff's calendar
arithmetic.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test durations
mise run compare-ends
```

The second command compares cases and windows with ical-rs, ical4j and libical,
which share no recurrence or time zone library with each other. It pins every
answer that differs. [Its README](../design/comparisons/ends/README.md)
ties each rule to RFC 5545 or RFC 4791 §9.9, explains each difference and lists
what is not compared.

#### Sets in the model

A set is asked as [the contract](engine.md#when-a-member-of-a-set-fails) says: a search
or a test asks each member of one kind, the first fault of a step in the fixed order is
reported, and the first failing step ends the query. A member is a plan, another set, or
anything that answers the two questions of a step: a series, or `Given`, which stands for a
type of the caller with chosen starts and faults.
[duration_sets.rs](../design/duration_sets.rs) has a test for each sentence, in every
order of the members. It also covers
[a civil range error](engine.md#civil-range-errors-at-a-transition), which makes a member
fail with `OutOfRange`. The model counts no work, so [the budget of a
step](engine.md#the-budget-of-a-step) is not modelled, and `BudgetExceeded` comes only
from a `Given`.

#### Periods and UTC values in the model

The model also reads [RDATE with periods](rfc5545.md#rdate-with-periods) and
[UTC values on a zoned start](rfc5545.md#utc-values-on-a-zoned-start), from those two
sections alone. [The evaluator is compared with it](#periods-and-utc-values-compared).
[duration_periods.rs](../design/duration_periods.rs) holds the model's own tests, in the
target `durations`:

* One test for each rule, which quotes it, with values derived by hand: the reading of a
  period, its two lengths, one start with several sources, exclusions, bounds, equality
  of parsed values, each fault with its place in the order, and the search before a
  window with the starts that it reads.
* Two properties over generated schedules near the changes of 12 zones, under all 25
  policies, with up to three added values. The occurrences equal those computed in a
  second way: each period as an event of its own, laid over the same schedule with plain
  RDATEs. And the search from the one lower bound equals the filter over every
  occurrence, for pages of any size. A third test counts that the generator reaches the
  interesting cases.

The order of two faults in one line, or of two starts that fail, follows the sentences
that the profile has for it. The model does not tell `KnownEmpty` from `Exhausted`, and it
counts no work.

#### The evaluator against the cases and the model

[duration_evaluator.rs](../design/duration_evaluator.rs) runs in the same target.
It asks `Schedule::parse`, `compile_in`, `lasting`, `end_of`, `overlapping` and
`resume_overlapping`, and the last two and `matches` also on a `RecurrenceSet`:

* Every hand-derived case. 329 of 330 are compared whole: every start with its end,
  one end, a page with its cursor, or the fault. The other has a start in year 1,
  where an interval has none. A case that lists all occurrences of a set is read one
  start at a time, since a page fails as a whole if one end is `OutOfRange`.
* All 61 rows of the reading table, and the four fragments kept for the other
  implementations.
* All 75 rows of `DATE_LINES`, on which fault of a malformed date line comes first, with
  the reason where the profile names one. The model runs all rows and has an
  answer to each.
* 4,000 generated events under all 25 policies near the changes of 12 zones, with
  and without an attached length. The starts nearest to the change are asked about,
  the seconds beside them, the ends of the spans of a gap or an overlap, and a few
  other instants.
* 4,000 starts of a plan in which every second is a start, so also in the second
  pass of a repeated hour. An interval has starts from 1970 through 2100 only. The
  others are counted.
* Windows near the same changes: eight for each of 6,000 events, three for each of
  2,000 sets of up to three neighbours, and six for each of 1,500 plans of an interval
  or a cron expression. Some windows begin within a second of an end, or end just after
  a start. Up to six pages of each are read, then one page of everything and one after
  an unrelated cursor. In a set each member is included or excluded, or two are a set of
  their own. Some rules get an UNTIL, and some events and members an attached length,
  up to the longest one. That is about 225,000 page queries.
* `matches` on each of those sets at the starts, the changes and the seconds beside them.
* 4,000 fragments of valid and faulty lines in any order, for the fault that is
  reported.

Every count is asserted for the fixed seed. A change of a generator changes them:
look at what moved before you update one. Reasons of `Invalid` are not compared,
because the model has only one.

Every query on a set agrees with the model, whatever the order of its members. The
smallest sets with a member that fails beside one with the start are
`members_that_fail_and_have_the_start` and `matches_on_a_set_with_a_member_that_fails`.
[Another target](#the-order-of-the-members) asks every order.

The model answers `Unsynchronized` for a timed start with BYHOUR=24 or BYSECOND=60.
No generated input has one.

Five earlier differences are settled by the documents, and each has a regression:

* A start that is also the first projection of a rejected label
  ([issue 124](https://github.com/chaptersix/occura/issues/124)) has an end:
  `a_label_that_projects_first_to_a_start`. `the_same_label_in_queries_for_starts`
  pins what the queries that `end_of` rests on do there.
* BYHOUR on a DATE start is ignored: `a_clock_selector_on_a_date_is_ignored`.
* The empty string is the empty schedule: `the_empty_string_has_no_ends`.
* A rejected label that projects first to a start in the last second of the window. A
  plan fails, and a set of it does not, since after that start nothing is left to ask
  its member. The model failed the set too: `a_label_at_a_start_in_the_last_second`.
  `windows_that_end_beside_a_label` compares 2,900 pages of sets there.
* An UNTIL before the start is
  [`Invalid(UntilBeforeStart)`](rfc5545.md#the-faults-of-a-rule), and the model read
  it: `an_until_before_the_start`.

A failure prints the shrunk input and both answers. It also saves a seed in
`design/duration_evaluator.proptest-regressions`, which the next run replays
first. All generated tests replay every saved seed, so the counts are off until
the file is deleted. Keep the counterexample as a named test instead of the seed.
To repeat a run with another seed or more cases, which skips the counts:

```sh
PROPTEST_CASES=40000 PROPTEST_RNG_SEED=7 cargo test --locked --profile sweep --manifest-path design/Cargo.toml --test durations duration_evaluator
```

Not covered: `work` and `BudgetExceeded`, folded lines, quoted zone names and
other faults that are older than these two properties, rules in elapsed time,
and the default policy of Vixie cron, whose starts are given.

#### Periods and UTC values, compared

Two more files of the target `durations` compare
[RDATE with periods](rfc5545.md#rdate-with-periods) and
[UTC values on a zoned start](rfc5545.md#utc-values-on-a-zoned-start). Their author wrote
neither side.

By hand, whole:

* 75 cases in the table `PERIODS` of
  [duration_cases.rs](../design/duration_cases.rs): every row of the profile's tables of
  examples, and the examples in its text. The model and the evaluator run them. The other
  implementations do not.
* Every assertion of [duration_periods.rs](../design/duration_periods.rs), and its two
  properties. [duration_periods_evaluator.rs](../design/duration_periods_evaluator.rs)
  includes that file a second time, with the evaluator behind the names that it asks. A
  new assertion there is thus compared too. The file also asserts where a search begins
  and how many starts it tests, which no query returns. Both are measured. The first is
  the distance from which a repeated label still fails a query, with the lengths of the
  same event. That event is moved to a change of November 2025, and the profile's formula
  then gives the bound of the window, so this checks how far a search goes back and not
  the instant at which the search of the query itself begins. The second is the
  least budget of the overlap query less that of `between` over the same instants, since
  [each end costs one more unit](engine.md#search-and-work).

Generated, in [duration_periods_compared.rs](../design/duration_periods_compared.rs):

* 6,000 events near the changes of the same 12 zones and under all 25 policies, each with
  up to five more dates. These are periods with an end or a duration, plain RDATEs and
  EXDATEs, in UTC or as the start is written. Many share an instant with a start of the
  event or with each other, and some periods begin up to 400 days before the change. The
  counts name each such situation, for example two periods at one start or a UTC EXDATE at
  a zoned period. For an event that compiles, `end_of`, `matches` and `next` are
  asked at each date, each start near the change and the seconds beside them. Four windows
  are read as [above](#the-evaluator-against-the-cases-and-the-model), with all pages
  joined against one call. Two are read with `between` and `resume`.
* 2,500 sets of three such events around one change, or with two in a set of their own:
  the same pages, `matches`, `next` and `between`. A rule there without an end gets an
  UNTIL 30 days after the change, so that a set whose exclusions remove every start does
  not search to the year 9999. `an_exclusion_that_removes_every_start` is one set that
  does, by hand.
* 20,000 fragments of good and faulty lines in any order, for the fault that is reported.
  Where the first fault is one for which the profile names the reason of `Invalid`, the
  reason is compared too. That is a bad parameter or a `Z` on a line with TZID.

For a single event this comparison does not use the model's queries for starts. The
overlap query on the event without lengths answers `between`, and that query up to the
next start tells whether a rejected label fails `next`. For a set under a policy that
rejects a label it does use them.

Every answer agrees. The counts are asserted for the fixed seed. A
failure shrinks and is repeated as above, with `periods_compared` as the name of the tests.
It saves its seed in `design/duration_periods_compared.proptest-regressions`.
They add 10 to 13 seconds to the design tests on four cores.
`mise run fresh-properties` runs them [from a new seed](#fresh-seeds).

Not covered: `first_page` and `next_page`, `work` beyond the count of tested starts, the
instant at which the search of a query begins, quoted parameters except in the
hand-derived lines, cron and Temporal plans in one set with a period, and rules in elapsed
time.

#### Sets with a member that fails

[set_cases.rs](../design/set_cases.rs) is a table of hand-derived cases for
[the rules for a member that fails](engine.md#when-a-member-of-a-set-fails) and for
[those of a Temporal plan](temporal.md#queries-and-work). Each case quotes the sentence
that it rests on, and its answer holds for every order of the members, also inside a
set in a set. `orders` lists them, and whoever runs a case runs them all. A member is a
fragment, a set, a series, a Temporal plan or a type of the caller with given starts
and faults, which can also need a given budget.

The models run the table, each case in every order that `orders` lists:

| Test target | Cases of 126 | A member that the model cannot express |
|---|---|---|
| `durations` | 94 | A series, a Temporal plan |
| `series`, with every plan as a series without overrides | 104 | A Temporal plan |
| `temporal`, for a set of one Temporal plan | 8 | Any other member |

The 14 cases about [the budget of a step](engine.md#the-budget-of-a-step) run in no model,
since no model counts work. A type of the caller that no budget satisfies is a member that
always fails, so the cases with one do run.
[set_models.rs](../design/set_models.rs) holds the runner of the first two targets. Each
target names the cases that it leaves out with the reason, or for `temporal` the ones that
it runs, and fails if that list is not exact.

[set_evaluator.rs](../design/set_evaluator.rs) runs the table through the evaluator in the
target `set_order`: all 126 cases, those about a budget included.

[set_table.rs](../design/set_table.rs) checks the form of the table: the documents have
each quoted sentence, each sentence has a case, instants and answers are well formed, and a
case has at least two orders. It also checks that every runner reads the table.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test set_table
cargo test --locked --manifest-path design/Cargo.toml --test durations --test series --test temporal sets_with_a_member_that_fails
cargo test --locked --manifest-path design/Cargo.toml --test set_order hand_cases_in_every_order
```

#### The order of the members

[set_order.rs](../design/set_order.rs) needs no model. It asks a generated set or Temporal
spec the same questions in several orders of its members. Every order must give the same
answer or fault, and need the same least budget:

* 600 sets of two to four members, in every order of the members and with the lists
  inside a member as they are and turned round. A member is a rule, a cron expression, a
  Temporal spec, a type of the caller with given starts, faults and a least budget, or a set
  of these. They lie near the changes of real and made-up zones, one of them in the last
  hours of the year 9999, and mostly under policies that reject a label.
* 600 Temporal specs, in every order of the calendars and of the exclusions. Cron strings
  and intervals are turned round.
* 12 questions for each: `matches`, `next`, `between`, `overlapping` and the two ways to
  resume, in windows that often end in the last second after a start. The least budget is
  found by bisection, up to 1,024 units.

One test counts how often a member fails beside another with the start, so that the
properties cannot pass on easy sets. The smallest counterexamples of the evaluator before
this rule are named tests. An evaluator that is wrong in the same way in every order passes
the two properties. The hand-derived cases and the comparisons with the models find that. It
takes about 15 seconds.

```sh
PROPTEST_CASES=20000 PROPTEST_RNG_SEED=7 cargo test --locked --profile sweep --manifest-path design/Cargo.toml --test set_order
```

### Series

`Series` has [overrides](rfc5545.md#overrides) and
[the queries on a series](engine.md#a-series-and-its-overrides), ranges included.
[series_reference.rs](../design/series_reference.rs) is their independent model,
written from those two sections alone. It takes the starts and ends of the master
from the model of event ends, applies the profile's table of items to each
instance, and filters the result for a query. A second way reads only the
instances that the profile's search bounds allow.

[series.rs](../design/series.rs) has a test for each rule of the profile, named
after it, with the inputs and results of the profile's examples. Its properties
generate zoned series with ranges near offset changes. The two ways agree, pages
join to one larger page, and `next` walks the starts of `between`.

[series_cases.rs](../design/series_cases.rs) is a table of cases that another author
derived by hand, and [series_table.rs](../design/series_table.rs) checks its form.
[series_compared.rs](../design/series_compared.rs), by a third author, runs each case
through the model and compares the whole outcome: every item, `more`, and whether the
building or the query fails, with which fault. It pins the counts: 363 cases, of which
359 agree and 4 cannot be compared, because they expect `BudgetExceeded` and the model
counts no work. The model does not tell `Invalid(Reason::Parameter)` from another
`Invalid`, so four of the 359 are compared without that reason. If a case differs, the
profile decides which side is wrong. Report it, and do not change a count.

The model takes a parameter of DTSTAMP for a fault, where a reader of files skips it
first. No case has one. The comparison counts such a case as not comparable, so adding one
fails the pinned list until a reader is in front of the model.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test series --test series_table --test series_compared
```

[series_evaluator.rs](../design/series_evaluator.rs) runs the same cases through the
engine. All 363 pass, but for [the forms that
wait](#forms-that-the-reader-still-refuses). The [series fuzz target](#fuzzing) also compares the
engine with the model, on these cases and on series made from bytes.

`series_compared` also compares the engine with the model on generated input: 3,000 series,
1,000 sets with series in them and 10,000 texts of a master and its overrides. The places
are changes of offset, among them a date that two zones skipped and the change of Kwajalein by
its whole range of offsets, and both ends of the supported years. The series have single
overrides, ranges, singles in a range, cancelled ones and a cancelled master, two overrides
of a key, keys that are no instance, no master, EXDATE, RDATE and lengths of each kind, under
all 25 policies. Each is asked every query, with pages, the resumed queries with cursors that
belong to an item and that do not, and budgets that just suffice or do not. A
part of the series reaches from one change to another under Error policies, so that two
sources of a query fail at once. Another part of the cursors is in the last second of a
window. The seed is fixed and the test pins how often each of these occurs.

If more than one interval of a query fails, the fault is the one of the
[fixed order](engine.md#when-a-member-of-a-set-fails) of a set, and the engine has to
return the first that the model lists. `planted_faults_are_found` changes the answers of either
side in 15 ways, such as a cancelled range that is ignored, and each is found.

A sixth of the series have only single overrides under a rule without an end or with a COUNT, as
a meeting with some instances moved or cancelled has. `next` has a way of its own for these. In
each series without a range it is asked from just before every overridden instance.

In 400 more series two ranges fail near one instant, each at another change, so about 2,100
queries have two faults of different kinds. Random series rarely do.

The default run doesn't cover the work of a query beyond what suffices, more than a few
overrides, or masters other than daily, weekly, hourly and half-hourly rules. `mise run fresh-properties` runs more cases from a new seed.

The tests of the crate itself are in [tests/series.rs](../tests/series.rs) and
[series_tests.rs](../src/recurrence/series_tests.rs). The first has the examples of the
profile, the order of the faults of building, and four properties. One compares every query
on random overrides with the items computed one by one. The next checks that a query under an
error policy fails exactly where `between` on the plan does. The third does both for random
ranges, by a list of items and intervals with offsets of its own. The last compares ranges in
the bundled zone with those in a hand-made one. The second file measures effort: a series
without overrides spends what its plan spends, a query on one with 65,536 overrides
examines those in reach and no more than 34 others, and one with up to 65,536 ranges keeps
[its bound](engine.md#work-on-a-series).

```sh
cargo test --locked --test series
cargo test --locked --lib --features iana series
cargo test --locked --manifest-path design/Cargo.toml --test series_evaluator
```

`mise run fresh-properties` also runs the properties of `series` [from a new
seed](#fresh-seeds).

A failed query on a series returns every fault that it may report, since the profile leaves
the choice between its intervals open for the caller of the model. The first is the one
that the engine reports. A set is
[that of the model of event ends](#sets-in-the-model), with the series as members, so it
returns several only if a series in it may choose.

Not covered: `work` and `BudgetExceeded`, the syntax of calendar files, members of
a set that are cron or Temporal plans, the empty schedule as a master, and a master with
[periods](rfc5545.md#periods-in-a-series) or
[UTC dates on a zoned start](rfc5545.md#utc-values-on-a-zoned-start). The last two are
valid. The model of event ends reads them and the model of a series does not, so its
result is `Fault::NotModelled`.

## CI

[ci.yml](../.github/workflows/ci.yml) runs all of `mise run verify` on every
push and pull request, one job for each task in its matrix. `mise run TASK`
repeats a job. The groups `crate`, `short` and `sweep-*` exist only to give
the jobs similar lengths. [The format gate](#format-gate) expands
`verify` into its tasks and fails if ci.yml leaves one out.
It also lists every condition in ci.yml, so changing one means changing
`DECIDES` in design/formats.rs too.

The Temporal sweep is too long for one job. One half runs the tests whose path
contains `props::heavy::` and the other skips the same text, so every test is
in exactly one half, and a new one needs no entry anywhere. The gate accepts a
sweep that selects by name only beside its opposite.

The job `ci` is the one result to require. It fails unless every other job
succeeded, also if one was cancelled or skipped. A new commit cancels the run
of the one before it on the same branch or pull request. Runs on `main` are
never cancelled.

A commit pushed to an open pull request starts two runs. The one for the push
tests the branch alone, and the other tests its merge with the base. The first
stops early if the pull request already has the commit and can be merged. If
there is a conflict, or it cannot tell, it runs everything. The run for the
pull request never depends on that lookup.

`ci` is the name of the last job only in the run for the pull request. In the
other it is `branch-ci`. After an early stop that job is skipped, and GitHub
shows it under the text of the expression for its name. The run as a whole is
then green although it ran no test, so look at `ci`. Changing the base of a
pull request starts no run, so push again after doing that.

### Fresh seeds

The cron and Temporal properties draw from a fixed seed, so `check` and
`sweeps` repeat the same cases every time. Once a day
[another workflow](../.github/workflows/properties-scheduled.yml) runs every
property of the design crate with the case count of the sweeps and a new seed.
It also draws new rows for [the UTC sample](#extended-audit) and keeps them if
it fails. The first line of its output has the seed. To repeat a run at the same
commit:

```sh
PROPTEST_RNG_SEED=N mise run fresh-properties
```

Keep a failure as a named test, as for any other counterexample.

### Rust version

mise.toml pins an exact Rust release, so a new one cannot turn a pull request
red. Once a week [another workflow](../.github/workflows/rust-scheduled.yml)
runs `check` with the newest stable release and prints which one that is. If it
fails, raise the pin and fix the new lints in one commit. The pins for Verus,
the nightly and the minimum version are separate.

## macOS and Windows

[A workflow of its own](../.github/workflows/platforms.yml) runs
`mise run python` on macOS and Windows, nightly and by hand. Branches, pull
requests and merges run on Linux only, and neither `check` nor `verify` needs
another system.
[Its runs](https://github.com/chaptersix/occura/actions/workflows/platforms.yml)
show the last results and their commit.

* A passing run of a branch or of `main` covers Linux only. The nightly run
  finds a fault that only one of the others shows. An example is a test that
  measures short times, since the CPU clock of Windows has steps of 16 ms.
* A job that never started counts as not tested. GitHub often has no macOS
  runner, and cancels that job before it starts.
* A release needs a macOS and a Windows job that passed on that exact commit.
  Start the workflow by hand on a branch or tag that points to it.

To find the results for a commit, look for the run of the "Platforms" workflow
with its hash, or for the checks `python (macos-latest)` and
`python (windows-latest)` on the page of the commit. Most commits have none.
The nightly run tests the head of `main` at that time.

GitHub turns off the schedule of a public repository after 60 days without
activity. Then nothing tests macOS and Windows until someone turns the workflow
on again.

## Host API

[The host crate's tests](../host/tests) run the README and
`Schedule::compile_in` examples through [the host API](host.md) and through
the API of the format. They also produce every status code from text, compare
all cron dialects and named policies with `Cron`, and check that an effort
limit above one that suffices gives the same answer. Unit tests compare the
code tables with `docs/host.md` and read the engine's source to find an
`Error` or `Reason` variant without a number. To add a reason, append it to
the list in [status.rs](../host/src/status.rs) and to the document with the
next free number, wherever it stands in the engine's enum.

[The tests of lengths and overlap](../host/tests/spans.rs) hold the examples of
[the contract](engine.md#occurrences-that-overlap-a-window) as host calls.

[The calendar tests](../host/tests/calendar.rs) hold each limit that a file can
reach through `open_calendar`, the calls of a row, the order of the faults and every
reason that a file can give, files that are not UTF-8 and the lines of faults. Unit tests in
[calendar.rs](../host/src/calendar.rs) count the zones that are loaded and the copies
of a METHOD. The crate is also linted and its unit tests run without its feature
`ical`, as the WebAssembly module takes it.

[The batch tests](../host/tests/batch.rs) compare each batch call with the
single calls, row by row, for 400 generated batches of valid and invalid rows,
kept and streamed. Some rows have a length. They repeat each batch in random
ranges with small limits and compare the parts with the whole. Unit tests in
[tests.rs](../host/src/batch/tests.rs) turn sharing off and test the edges of
a chunk.

[stored_index.rs](../design/stored_index.rs) simulates [a stored index of next
times](stored-index.md). It applies generated clock steps, fires, skips, edits
and version changes to generated schedules, and compares the stored values with
a full recompute after each. The expected cursors come from a separate log. The
zone data changes between two synthetic snapshots, which the host API cannot
take, so that part uses the core API and recomputes in a loop. With the bundled
data the test instead spoils the rows, and batch calls that stop early repair
them. Tests by hand cover late fires and what a new snapshot moves.
`mise run host` also runs [the example](../host/examples/stored_index.rs).

### Conformance cases

[host/conformance.json](../host/conformance.json) holds one list of cases for
every host: this crate and each binding. `cases` has single calls,
`batches` has [batch calls](#batch-cases), `spans` has the single calls of
[lengths and overlap](host.md#overlapping-occurrences) and `calendars` has
[calendar files](#calendar-cases).
[The test](../host/tests/conformance.rs) runs it here. Each member of `cases`
and `spans` has:

| Member | Contents |
|---|---|
| `name` | Unique. `gap-POLICY` and `overlap-POLICY` cover the named policies |
| `source`, `why` | The heading that fixes the result, and how the result follows from it |
| `open` | The arguments of `open`. `null` is an absent argument. `length` is `null` outside `spans` |
| `query` | The call and its arguments, or `null` if `open` has to fail |
| `expect` | `status`, the `reason` if the documents fix it, and for status 0 the `value`: an instant, a truth value, or a page with `items` and `more`. In `spans`, `end_of` gives an instant or `null`, and an item is `[key, start, end]` and `more` is `[start, key]` |
| `utc` | The instants of `query` and `expect` in readable form, for reviewers |

To add a case, derive the result by hand from the source, as
[rule 2](formats.md#rules) says. Write the readable instants first and convert
them. Never paste what an implementation printed, Occura included. If Occura
disagrees, report it and change neither side to make the test pass. Do not use
an input whose meaning is still open. The test checks that the readable
instants equal the numbers, that each source exists, that every format, named
policy and status code of a single call is covered, that `previous` has an
answer in every cron format, both local-time errors, `exhausted` and the refusal
of every RRULE format, that `spans` has a case for every status that each of
its calls can give and that the other lists use none of those calls, and that
any change to an expected value is reported. `spans` has no batch call: the
[batch tests](../host/tests/batch.rs) compare `spans` of a batch with the single
calls.

[The Python package](../bindings/python/README.md) and the
[WebAssembly binding](wasm.md) run `spans` and pass `length` in `cases` and
`batches`. The Python package and the second WebAssembly module also run `calendars`. Their runners fail on a list that they do not know.

A binding must read this file, not a copy, and run every case through its own
public interface:

* Pass `format` and `policy` as names and `text` unchanged, including line
  ends, NUL and characters outside ASCII.
* Keep instants and `effort` exact. They need 64 signed and 32 unsigned bits.
* If `query` is `null`, `open` has to fail with the expected status. Otherwise
  `open` has to succeed and the query has to give it.
* Compare the status number, the reason number if there is one, and the whole
  value. A page without a cursor has `more` set to `null`.
* Do not skip a case. A binding without batch calls runs `cases` alone and says
  so. A binding that lacks a call leaves out the cases of that call by its name,
  prints how many, and says so in its document. Fail on a `version` or a call
  that it does not know, even then.
* For a mismatch, report the name of the case, the `tzdb` of the file and the
  one from `versions()`. If they differ, the cause can be new zone data.

`version` changes when the meaning of an existing member changes. New cases and
new members leave it as it is.

When an update of the zone data moves an expected instant, derive it again from
the new data and update `tzdb`. If no case fails, update only `tzdb`.

#### Batch cases

The rules above hold for `batches` too. `name`, `source` and `why` are the same.
`rows` lists the arguments of `open` for each row, and `calls` the
[calls](host.md#batches) to make over them in order. Each call has:

| Member | Contents |
|---|---|
| `query` | `call` is `next`, `due`, `earliest` or `least`, over the rows `from` up to but not including `to`. `row_effort` and `call_effort` are the two limits |
| `query.after` | One cursor, or a list with one for each row of the range |
| `query.start`, `end`, `max_items`, `room` | For `due`: the window, the items per row and the number of pairs that the output holds |
| `query.most` | For `earliest`: the number of results to keep |
| `query.group`, `groups` | For `least`: the group of each row of the range, and the number of groups |
| `expect.rows` | For each row of the range, what `expect` of a single call has: `status`, `reason` if the documents fix it, and for status 0 the `value` |
| `expect.resume` | The row to continue from, or `null`. It is never left out |
| `expect.best` | For `earliest` and `least`: a row and an instant for each result, or `null` for a group without one |
| `utc` | The instants in readable form. `null` stands for a row without a value and for a number that is no instant |

The `value` of a row of `due` is a page of the pairs that the call wrote for it,
with the last item as `more` if the row has more. Pairs come in the order of
rows. `from`, `to`, `resume` and the rows in `best` count from the first row of
the case. `after`, `group` and `expect.rows` count from the first of the range.
Every number in the file is below 2⁵³ in magnitude, so a reader with only
doubles is exact. `best` starts empty in each case and passes from each call to the next.
Make the calls both on kept schedules and streamed, if a binding has both. The
test checks that the batches cover each kind of call with one that stops and
one that continues it, and good and failing rows in one call.

The file has no call that is refused because its arguments do not fit together
(`BatchShape`). What can be passed wrongly depends on the binding, so each
tests that itself. [The batch tests](../host/tests/batch.rs) do so for this
crate.

`mise run wasm` runs the file through the
[TypeScript wrapper](wasm.md) in Node. Its
[tests](../bindings/wasm/js/test.mjs) compare `spans` of a batch, kept and
streamed, with `overlapping` of each row, and check what only this binding can
get wrong: the buffers of the new exports, the room for entries and numbers
that WebAssembly would wrap. All of them run on both modules. The
[tests of the second](../bindings/wasm/js/calendar.mjs) add the calendar cases,
octets that are not UTF-8, files that are cut short, memory that grows while a file
opens, and closing.

#### Calendar cases

Each member of `calendars` is one call of [`open_calendar`](host.md#calendars) and
batch calls over its rows. The rules above hold. The Python package runs
this list, and passes each `text` both as `str` and as `bytes`. The second
[WebAssembly module](wasm.md#calendar-files) runs it too, and the first has no call for it.

| Member | Contents |
|---|---|
| `open` | `text`, whose UTF-8 is the file, `zone`, `policy` and `zones`. A `zone` or `policy` of `null` is an absent argument. `zones` is never `null`: a case that does not name one leaves it out, and the call then takes its default, `bundled`. A file that is not UTF-8 has `octets` in place of `text`: two hexadecimal digits for each octet |
| `expect` | The `status` of the call and the `reason` if the documents fix it. For status 0 the `rows`, and for any other the `line` of the fault, `null` if it is not in the file |
| `expect.rows` | For each row its `status`, the `reason` if the documents fix it, and its `type`, `uid`, `method`, `line` and `fault_line`. `null` is an absent value |
| `calls` | As in `batches`. Empty if the call fails |

A call can also be `spans`, with the members of `due`. The `value` of a row is a page
as in the list `spans`: the entries that the call wrote for it as
`[key, start, end]`, and `more` as `[start, key]` of the last one if the row has more.

The files are written by hand for the cases. Do not add one from anywhere else. The
test checks that each status is one of a file, of a row or of a call, and that each
choice of `zones` has a file that opens.

## Fuzzing

`mise run fuzz` runs every target with a bounded number of inputs. It
installs the pinned nightly toolchain and cargo-fuzz. The temporal, cursor, series,
spans, batch, calendar, `ical` and `ical_events` targets run side by side, the first
two in two halves, so their output is mixed. For each target,
`fuzz/corpus` receives mutations and `fuzz/seeds` contains reviewed seeds.
The parser target checks UTF-8 input, round trips and bounded queries. The
structured model target drives the same independent oracle as proptest, avoiding
the low acceptance rate of randomly generated RRULE strings. Bytes after the
oracle's twelve give its plan a length of up to 40 days, and the pages of the
[overlap query](engine.md#occurrences-that-overlap-a-window) then equal the
oracle's list filtered by the rule of that section. The spans target is for the
same query. It builds rules with a length, in UTC, floating, DATE or a made-up
zone, under every gap and overlap policy, near a change and at both ends of the
supported years, alone or in a set. Each page, fault and `end_of` equals that of
[the model of lengths](#event-ends-and-overlap). Cron plans, Temporal plans and
sets of them, also with a member that has no `spans`, are compared with a test
of each start by `end_of`, from well before the bound that the search uses. It
also checks the order of the argument faults, that pages join, that a budget
either runs out or gives the full answer, and for a rule the bound on work
against a query for starts. A set is compared with the model only while the
window ends within 100 of its starts. Seeds in `fuzz/seeds/spans/` hold a set
whose members disagree on a rejected label, an UNTIL before the start and a label
that projects first to the last second of the window. The cron
target takes a dialect from the first byte, the Temporal one from 0x40 to 0x7f,
and the expression from the rest. It compares the class of the answer,
accepted, Invalid, Unsupported or InputLimit, with the independent cron model,
or the Temporal one. For every accepted expression it checks that the source is
kept, that each label `next_local` returns matches, and that UTC and zoned
successors lie after the cursor and are members, and the same for `previous`,
which must also undo `next`. It scans up to 128 minutes, or seconds in Quartz,
from each end of the space before a successor for a skipped member. The
cursor target takes a real cursor, replaces fields and computes its check again.
It also compares pages walked by saved cursors with `next` and `resume`. The temporal
target decodes bytes into a schedule spec, reads up to three cron strings
from the bytes that remain, and checks
accessors, successors, membership and pages against the public pieces, in
UTC and in a zone with one forward and one backward change. Inputs that
start with `PAGE` build up to 1,024 intervals and pages of up to 65,536
items. The batch target builds a table of up to 255 rows, many of them equal
or different in one column, and makes the [batch calls](host.md#batches) of
the host API on it, `spans` included, streamed and kept. Some rows have a
length text. It compares every output with a model
that opens and queries one row at a time, also for ranges, limits and slices
that do not fit, and joins calls that were cut short. The code is in
[fuzz/batch.rs](../fuzz/batch.rs), and a test of the host crate checks that
each seed still reaches what its name says. Write the seeds again if a change
to the encoding breaks it. The calendar target builds a file of up to 32 components, some after a VTIMEZONE,
and compares `open_calendar` with the reader, row by row, and the batch calls with
the queries of each series. Its code is in [fuzz/calendar.rs](../fuzz/calendar.rs),
with a test of its seeds too. These two targets need `--features host`, after
their paths and before `--`, because the host crate turns on the `iana` feature
that the others run without. The scheduled run of `batch` starts with long inputs:
short ones reach little.

Two targets fuzz [the reader of calendar files](icalendar.md). `ical` gives it
any octets. It checks that nothing panics, that it examines
[at most four octets for each](icalendar.md#queries-and-work), that no component
is nested deeper than the limit, that compiling asks the resolver once at most,
and that queries of a series give bounded pages. It asks each event for the zone
of a TZID of the file. Its seeds are calendar files written by hand, among them
the inputs on which [other libraries failed](icalendar.md#observed-product-behaviour),
and `tests/limits.rs` bounds the octets examined for each. Only the reader's
parent module sees that count, so the target compiles the reader from its
sources. The bound on [compiling](icalendar.md#queries-and-work) is not checked
here.

`ical_events` chooses a tree of components with its input, writes it as a file
and compares the reader with [its models](#calendar-files): the fault of the
stream, the rows, their lines, the items of each series or its fault, and the
zone of each definition. The tree has no rule in seconds or minutes, and one in
hours has a COUNT, since the model needs much time and memory for them.
Each file is compiled in one of the three
[modes for its zones](icalendar.md#zones-from-a-vtimezone), as `ical` does too.
It starts with long inputs too. `OCCURA_PRINT=1` with a saved input prints its file.

The slowest inputs found for both are definitions with rules without an end,
which [the limits of a definition](icalendar.md#limits-of-a-definition) bound.
Every run limits memory to 1,024 MiB in all and 256
MiB in one allocation. The workflow uses AddressSanitizer and bounded smoke
runs. Its failure artifacts can be replayed with `mise run fuzz-target -- run
TARGET PATH` and minimized with `mise run fuzz-target -- tmin TARGET PATH`.
Fuzzing samples inputs and does not establish correctness over the full
domain.

The series target is for [a master with overrides](engine.md#a-series-and-its-overrides),
ranges included. It builds one from bytes near the changes of a made-up zone, or takes a
hand-derived case by its index, and asks the engine and [the independent model](#series)
the same questions: building, pages of items and of starts with their cursors, a cursor
that is no item, `next`, `matches`, `unmatched` and the overlap query on a set with the
series in it. The answers are equal, and a fault is one that the model allows. It also
checks that joined pages equal one call and that more `work` never changes an answer. Its
seeds, `fuzz/seeds/series/cases-*`, ask every case of
[series_cases.rs](../design/series_cases.rs), which a test in
[series_table.rs](../design/series_table.rs) checks. Four more hold what random bytes
rarely reach: `lookahead-behind-a-rejected-label`, where two sources fail in different
ways, `cursor-key-before-the-start`, `equal-starts-in-a-set` and
`end-past-the-last-year`, with a rejected label behind that item. A change to the encoding needs new ones. Its runs
start with long inputs, because short ones reach little. The cases with thousands of
overrides made by a rule, and the questions of the cases on a set, are left to
[series_evaluator.rs](../design/series_evaluator.rs). The work is not compared, because
the model counts none.

## Mutation testing

`mise run mutants` uses cargo-mutants to make one small change to the code at
a time and run the crate's tests in all features against each. A change that
no test notices shows a condition that nothing checks.
[.cargo/mutants.toml](../.cargo/mutants.toml) limits the default run to the
cron parser and field sets and to the period, calendar, zone and context
code, where preconditions have been relied on only by callers.

```sh
mise run mutants -- -j 2
git diff origin/main... > /tmp/change.diff
mise run mutants -- -j 2 --in-diff /tmp/change.diff
mise run mutants -- -j 2 --file 'src/**' --in-diff /tmp/change.diff
mise run mutants -- -j 2 --iterate
```

The first command runs the whole scope. `--in-diff` keeps only the mutants on
changed lines of the scoped files, and `--file 'src/**'` widens it to every
source file. Run the diff form before a pull request that changes guards,
limits, arithmetic or indexing. After adding tests, `--iterate` skips the
mutants that were already caught. `--list` shows what would run.
`--re PATTERN` narrows by mutant name, but cargo-mutants 27.1.0 keeps the
mutants that delete a struct field in other files.

Results are written to `mutants.out/`. In `missed.txt`, each line names a
file, a line and the change that survived. `timeout.txt` lists changes that
made the tests run too long, usually a loop that stopped advancing. Unviable
mutants did not compile and need nothing. The command exits with 2 if a
mutant was missed and with 3 if one timed out.

For a miss, find the input that tells the mutant from the original through
the public API, derive the expected result from the profile and add the
test. If no input can, the code may be redundant or the mutant equivalent.
Say which in the pull request. Only the crate's own tests run, so the design
tests may already cover a miss. A crate test is still the cheaper place to
keep it.

cargo-mutants does not know `cfg(kani)`, and `cargo test` compiles no Kani
harness, so every mutant inside one survives. The `exclude_re` list in the
settings names every function in `period.rs` and `zone.rs` that only Kani
compiles, and a design test fails if a name is missing or belongs to shipped
code. The list does not reach a deleted struct field: a harness that has one
carries `#[cfg_attr(test, mutants::skip)]`. A negated constant outside a
function of `period.rs` is excluded as well, since only harnesses have one. A
miss in code that all features compile out needs no test.

A sample of 53 mutants, mostly from `context.rs`, took about 15 minutes with
`-j 2` on a loaded 4-CPU machine: 25 caught, 10 missed and 18 unviable. Two
of the misses were in a Kani harness. The default scope has about 1,200
mutants, which is hours of work. It is therefore in neither `check` nor
`verify`. [A weekly workflow](../.github/workflows/mutants-scheduled.yml) runs
it in eight shards, keeps `mutants.out` for each and fails while anything is
missed.

## Adversarial audit

Run this before a release and as [stage E](formats.md#stage-e-adversarial-audit)
of a format. Tests show that chosen inputs work. The audit looks for inputs
that nobody chose.

Use two reviewers with disjoint scope: the engine core and the format front
ends. The [audit-reviewer](../.claude/agents/audit-reviewer.md) agent is one
reviewer. Each one treats the following as obligations.

* Every integer operation, index, slice, narrowing or sign-changing cast and
  `unwrap` reachable from the public API. Name the guard and where it is
  established, or give an input through the public API that breaks it. A
  guard that only today's callers provide is worth reporting.
* Every documented limit, at its edge and one past it, through every entry
  point.
* Every round trip, such as parse and format or save and restore.

Run reproducers in debug and in release, because overflow panics in one and
wraps in the other. A finding needs a minimal reproducer and the line of
documentation that fixes the expected result. Without such a line, report a
gap in the document. Scratch tests stay untracked and are removed
afterwards. A confirmed finding becomes a failing regression test first and
then the fix.

## Extended audit

[The transition regression](../tests/audit.rs) exercises COUNT before query
filtering. Its independent clock inversion covers 960 schedules across three
transition sizes, both directions, 16 non-error policy pairs and ten counts.
Each compares strict next and membership at 45 cursors and walks two-item pages.
The oracle expands 30 nominal slots. At most eight quarter-hour slots are lost
in a two-hour gap, so ten surviving groups fit even when gaps are skipped.

[The extended tests](../design/audit.rs) compare UTC parse, formatting and Unix
seconds at midnight on all 3,652,059 supported dates with Chrono. A separate
test reads exactly 10,000 consecutive 12-byte cases. For a new experiment,
fix the implementation, generator and sample size before drawing. Retain
the file for replay and record any failures before changing code.

```sh
mkdir -p design/target
export OCCURA_SAMPLE="$PWD/design/target/audit.bin"
head -c 120000 /dev/urandom > "$OCCURA_SAMPLE"
sha256sum "$OCCURA_SAMPLE"
cargo test --locked --profile sweep --manifest-path design/Cargo.toml --test audit -- --ignored
```

`mise run sweeps` draws a new sample and leaves it in
`design/target/utc-sample.bin`. For replay, set OCCURA_SAMPLE to an existing file and run just the cargo
command. The first post-fix draw had SHA-256
`85ef2b9917f0bffc81f6ba3dae35452484280413227d2febab812079691b173f`.
All 10,000 cases agreed on next, membership and paged ranges. Assuming
independent uniform bytes, the chance of zero disagreements at per-case
disagreement probability p is (1 − p)^10000. The exact one-sided 95% upper
confidence limit with zero failures is 1 − 0.05^(1/10000), about 0.029953%.

This limit applies only to [the generator](../design/model.rs). It weights
byte inputs uniformly, which gives unequal weights to rules. It covers seven
UTC rule families with COUNT or UNTIL, duplicate inclusions and an exclusion.
It cannot quantify errors shared by the oracle, other RFC inputs, timezones,
or the probability that the entire specification is correct. Replaying the
file, shrinking cases and fuzzing add no independent draws to this estimate.

## Zoned JavaScript comparison

`mise run compare-js` runs this comparison with Node 24.22.3 and
rrule-temporal 2.3.2, installed under `design/target`. CI does not run it.

The 21 cases compare 12 instants each in New York, London and Lord Howe.
With Node 24.22.3 (tzdata 2026e) and Occura (2026f), all matched with
Gap::Skip and Overlap::Earlier. PRE_TRANSITION differed on the three
gap cases, consistent with [erratum 4271](rfc5545.md#which-clock-reading-counts).
The UTC comparison uses dateutil where the interpretations coincide.

To isolate week numbering from weekday inheritance in dateutil, use
`rrule(YEARLY, dtstart=datetime(2010, 1, 2), byweekno=53, byweekday=(SA, SU), count=4)`.
The first two weekends in week 53 are January 2–3, 2010 and January 2–3,
2016. The January 1–2, 2011 weekend belongs to week 52 of 2010.

## Collector comparison

`mise run compare-collector` compares `Plan::collect_from` and the queries
above it with the engine at commit 95ae3af. Use it for a refactoring that
must not change results, errors or visited periods. Work can differ,
because the old engine charges for prefixes that it skips. Under any budget
the new engine must give the outcome that the old one reaches with enough
work, or `BudgetExceeded`. It may need at most one unit more than the old
engine, which it spends to count the candidates of a uniform period.

For a rule with COUNT and as many candidates in every period, the new engine
also skips from a restart later than the second period. Its visited periods must
then be the end of those of the old one, and its next cursor can name another
restart, which must lead to the same page. For no other rule may the cursors
differ.

For a sub-daily rule in an IANA zone the new engine
[visits fewer periods](verification.md#offsets-near-a-window). Its visited
periods must then be a part of those of the old one without a gap, with the same
instants retained at each. It can end sooner. It can start later only if the
rule has no COUNT or is uniform. A uniform rule may visit its first period and
then skip. A scan that ends at the period it skipped to may do so past the old
end. `used` is compared from the first shared period if the rule
has no COUNT. The old engine may read up to 4,500 more periods for these rules,
so that it can finish. Where it cannot, such as with SECONDLY, the case is
counted as cut short and only the public queries that the old engine answers are
compared.

The command copies both trees under
`design/target/collector-diff`, appends a [probe](../design/collector_diff/probe_new.rs)
to each copy and links them into one [runner](../design/collector_diff/main.rs).
If the signature of `collect_from` changes, edit the new probe only. A
difference prints the schedule, both answers and a replay command. Set
COLLECTOR_CASES and COLLECTOR_SEED for other cases, and OCCURA_NEW to the
absolute path of another tree. The old engine is not an authority on
recurrence: a bug that both sides share is not reported.

## Cron

[cron_reference.rs](../design/cron_reference.rs) is an independent model of
[the cron profiles](cron.md). It was written from that document alone and
shares no code with `src/recurrence/cron`. Each field is a plain set of
values. Day rules are explicit predicates over Chrono dates and weekdays.
Parsing follows the document's error precedence: any Invalid part makes the
input Invalid, otherwise any Unsupported part makes it Unsupported. Local
search walks civil days and a sorted time list. The zoned enumerator reads
UTC offsets from jiff, finds every instant whose wall clock shows a label,
and applies the policy to gaps and overlaps. Vixie's width and wildcard rule
chooses the default per transition. Vixie items are read as Debian's prefix scanner does, so text after a
complete item makes the rest of the field Unsupported without validating it.

[cron.rs](../design/cron.rs) holds literal vectors and properties. The
vectors come from the Quartz, robfig, Debian crontab, AWS and POSIX texts
and check both the model and Occura against dates written out by hand,
including DST days in New York, London, Lord Howe, Apia and Sao Paulo.
The properties draw expressions from a per-dialect token grammar that also
emits invalid and unsupported tokens, and compare the parse class,
`matches_local`, `next_local`, UTC `next`, `between` and `matches`, and zoned
queries in a window around a real transition with the default and with
random explicit policies. Work counts are not compared.

`previous` is compared as [the profile](cron.md#previous-occurrence) defines
it: the vectors are its table and the two New York changes of 2025, and the
properties cover UTC, real transitions and random caller tables with offsets
up to a day and changes as close as two days, under every policy including
the rejecting ones. Errors are compared too. Each answer is also checked
against the round trips with `next` and the last item of `between`. Where the
model found nothing in its lookback of 40 days, or three years in UTC, only
an instant inside that span is a failure. The model has no Temporal dialect,
so that one has hand vectors alone.

Those windows all hold their transition or start within half a day of it. A
change of a day also decides about windows that
[end a day before it](cron.md#labels-that-a-window-needs). For these
`wide_changes_by_definition` takes every bundled change of 23 hours or more, and
tables with changes of 24 to 48 hours. It puts the end or the start of a window
within two seconds of a projection of a label that the change leaves out or
repeats, with the other end days away. The expected answer applies the rule in
that section to the listed labels. Every policy is used, with the error policies,
in pages, overlap queries, `next`, `previous` and Temporal specs, in the bundled
zone and in a table with the same change. It runs 20 cases for each one that
`PROPTEST_CASES` asks for.

No bundled zone has a gap of more than 24 hours, or two wide changes within a
week. The unit test `wide_changes_match_a_table` in
[the evaluator's tests](../src/recurrence/cron/tests.rs) writes such zones as
TZif data and compares them with tables. [Hand-derived cases](../tests/day_changes.rs)
cover Apia, Kwajalein, Kiritimati, Kanton and Fakaofo.

A search passes over labels that its window does not need. The unit tests
`skipped_labels_are_not_needed` and `skipped_labels_are_not_needed_in_iana_zones`
compare each such step with the instants of the labels themselves: every label in
tables with offsets of a few minutes, and a sample at one change of each bundled
zone. Tests with small budgets bound the labels that an expression for every
second visits near a change and years after a cursor.

For Quartz and EventBridge a second generator puts one odd item in an
otherwise valid expression: up to three range ends and up to two steps, each
a value, a special token, a near miss of one, `*` joined to other text, text
around `#` or nothing. Only that item can then decide the class.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test cron
CRON_MODEL_ONLY=1 cargo test --locked --manifest-path design/Cargo.toml --test cron
PROPTEST_CASES=4000 cargo test --locked --profile sweep --manifest-path design/Cargo.toml --test cron -- --include-ignored
```

The second command runs the vectors against the model alone, which checks
the hand-written expectations without the production code. The third adds
the ignored sweeps. Runs use a fixed seed unless `PROPTEST_RNG_SEED` is set.

The model does not cover the error policies (`Gap::Error`, `Overlap::Error`),
work accounting, `KnownEmpty` against `Exhausted`, years outside 1970-2199 for
Quartz and EventBridge, or searches beyond the generators' eight-year
horizon. Zones are limited to five transition-rich years, and Vixie's
exactly-three-hours-backward error is modelled but no tested zone has one.

## Temporal

[temporal_reference.rs](../design/temporal_reference.rs) is an independent
model of [the Temporal profile](temporal.md). It was written from that
document alone and shares no code with `src/recurrence/temporal`. Fields
are plain sets of values over Chrono dates. Default-policy membership
reads jiff's offset at the instant and tests the wall clock, and
enumeration maps labels to instants through an offset table. The model
checks the two against each other second by second around real changes.

[temporal.rs](../design/temporal.rs) holds hand-written vectors and
properties. Each vector states its expected instants and runs through both
the model and Occura. The properties draw specs with calendars, intervals,
exclusions and bounds, and compare pages with `resume`, `next` chains,
`matches`, `matches_local` and `KnownEmpty`. They use eight zones in
windows around real offset changes, 1970 and the end of 2100, with the
default and with random explicit policies.

Under an error policy `Queries` in the model answers `matches`, `next`, `between` and the
overlap query with the fault that [the profile](temporal.md#queries-and-work) gives, for
lengths in seconds. Its tests in temporal.rs follow the sentences of that section, with
the calendars and the exclusions in both orders. They ask the model alone.

[temporal_faults.rs](../design/temporal_faults.rs) compares the evaluator with those
answers, for 20,000 generated specs in six zones that change their offset. Calendars,
exclusions, bounds and questions lie on quarters of an hour near a change, so that a
rejected label often meets a start. `matches`, `next` and the overlap query agree
everywhere. `between` and `resume` agree except in 88 of 80,000 pages with a rejected
label after the lookahead. There the evaluator fails and the model gives the page, because
the evaluator [can read a calendar beyond its lookahead](temporal.md#queries-and-work).
Each such page has to fail in the model too when it is longer:
`a_page_with_a_label_after_the_lookahead` is the smallest.

None of those questions meets an excluded start in the last second of the bounds with a
rejected label that projects first to it. 3,000 more specs aim at that: their bounds and
windows end at that start or a second beside it. There
[`next` has to fail](temporal.md#queries-and-work), and the evaluator and the model agree in
all 12,000 questions to `next`. Until
[issue 215](https://github.com/chaptersix/occura/issues/215) the evaluator found nothing in
1,452 of them. `next_after_an_excluded_start_in_the_last_second` is the smallest. The pages of
these specs differ only by a label after the lookahead, in 258 of 9,000.
[Hand-derived cases](../tests/day_changes.rs) ask the same of a set with such a spec, in every
order of its members, and have a label that projects first to the second after the bounds,
which fails nothing.

Under the policies of this comparison only a missing label meets an excluded start in this
way. The clock shows a repeated label at its first projection, so an exclusion calendar has
that start by the same label, and fails there itself. A policy that shifts missing labels
gives another way: the exclusion can have the start by a label that it moves there.
`next_fails_for_a_repeated_label_at_an_excluded_start` in
[day_changes.rs](../tests/day_changes.rs) is such a case, in a zone of the caller.

A spec is [one plan and not a set](temporal.md#queries-and-work). So a rejected label that
projects first to a start in the last second of the window, or of the bounds of the spec,
fails `between` and `resume` if that start is not the lookahead. The model let them answer
there, against its own overlap query of length 0:
`a_label_that_projects_first_to_a_start_in_the_last_second`.

[Cron strings](temporal.md#cron-strings) are modelled as text: the model
has its own parser and never sees Occura's.
[temporal_cron.rs](../design/temporal_cron.rs) holds 43 tests with 1,037
hand-derived checks of that grammar: what each string selects, which
class of error it gets, the zone name, the comment and the instants of
whole specs. Each check runs through the model and through Occura. The
properties in temporal.rs generate cron text from the grammar, with names,
steps, `+` signs, both prefixes, comments, `@every` and odd whitespace,
and mix the strings with calendars, intervals and exclusions in pages,
`next` chains and `matches`. The slowest properties divide their cases among
all cores with `on_every_core` in [the kit](#shared-test-kit). The seed, the
cases and their number are those of one thread. A case that takes more than 30
seconds is written to stderr while it is still being checked, so the log of a run
that its time limit stopped names it. Two more compare the class of error and the
selected labels for generated text, for mutations of it and for arbitrary
strings.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test temporal_cron
cargo test --locked --manifest-path design/Cargo.toml --test temporal
TEMPORAL_MODEL_ONLY=1 cargo test --locked --manifest-path design/Cargo.toml --test temporal
PROPTEST_CASES=2000 cargo test --locked --profile sweep --manifest-path design/Cargo.toml --test temporal -- --include-ignored
```

The second command runs the vectors against the model alone. The third adds
the ignored sweep over windows of up to 40 days. Runs use a fixed seed
unless `PROPTEST_RNG_SEED` is set.

[temporal_server.rs](../design/temporal_server.rs) compares Occura with
nominal times recorded from Temporal server v1.33.0. The Go program in
[comparisons/temporal](../design/comparisons/temporal/main.go) calls the
server's own `GetNextTime` on generated specs and writes two files under
`design/results`: 2,500 regular cases in six zones and 410 cases aimed at
irregular zone changes and intervals near 1970. The test requires every
difference to fall under a class listed in
[Differences from the server](temporal.md#differences-from-the-server),
requires the model to agree with Occura in each differing case, and pins
the count per zone and class.

Two more files cover cron strings. `temporal-server-1.33.0-cron.jsonl` has
2,000 specs that mix cron strings with the other members, each with the
calendars and intervals that the server compiled the strings to and the
times it then returned. `temporal-server-1.33.0-cron-text.jsonl` has 3,528
specs of cron strings alone, valid and invalid, with the server's error
or its compiled form. For each accepted spec the test evaluates the text
with Occura and the compiled form with Occura. The two must give the same
times, or the difference must be the
[dropped Sunday](temporal.md#differences-from-the-server), shown by
putting Sunday back, or a wide step. Where they differ the model must
side with the text. The model also reads 1,760 of the 2,000 mixed specs,
those whose times span under 800 days, and classes every text case. The
server's own search of its compiled form is classified as before. Counts
are pinned per zone and class.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test temporal_server
mise run record-temporal
```

The second command regenerates the recorded files with Go 1.27.5 and the
server module. CI does not run it. The files must come out unchanged.

## Vendored calendar files

[corpus/vendored](../design/corpus/vendored/) holds calendar files from five public
test suites, as inputs for the reader, its comparisons and its fuzz targets. They
have no expected values. [vendored.json](../design/corpus/vendored.json) selects them
at pinned commits, [NOTICE.md](../design/corpus/NOTICE.md) gives the origin, licence
and changes of each, and [vendored.sha256](../design/corpus/vendored.sha256) its
octets. The published crate has none of them.

**No file may be added to or changed under `design/corpus/vendored/` unless a
reviewer who did not select it has read it in full, source and result, and left out
anything that looks like a real person's or organisation's calendar or event.** The
repository is public. Leave such a file out; do not rewrite it to make it pass.

To rebuild, clone the sources named in `vendored.json` into one folder, each under its
`name` there and holding its pinned commit, and run:

```sh
OCCURA_VENDOR_SOURCES=<that folder> OCCURA_VENDOR_OUT=<empty folder outside the checkout> mise run vendor
```

[vendor.rs](../design/vendor.rs) replaces names, addresses, texts, URLs and telephone
numbers by where they stand, and holds no value of a source. The same commits give
the same octets. It writes the files, `NOTICE.md` and `vendored.sha256`; copy them
into the checkout only after the review. A test fails for a file without a notice
row or with other octets than the list has, for an `@` or a URL outside
`example.com`, and for a selected path under `problemics`. It cannot tell a real
name or event from an invented one.

## Calendar files

[ical_reference.rs](../design/ical_reference.rs) is an independent model of
[the reader of calendar files](icalendar.md). It was written from that document and
the sections of [docs/rfc5545.md](rfc5545.md) that it names, before the reader. It
goes from octets to rows, and from a row to its master, overrides and lengths or to
the error with its class, reason and line. It is simple rather than fast: it finds
every fault of a stream and takes the first, and it applies the overrides to an
enumerated master. Zones, the resolution of labels and the grammar of DURATION come
from [the model of ends](#event-ends-and-overlap), and the labels of a rule from
`enumeration.rs`.

[ical.rs](../design/ical.rs) runs the model, and [compares it with the
reader](#the-model-and-the-reader). [The hand-derived files](#the-hand-derived-files-and-the-reader)
test the reader too. The tests of the model alone are of these kinds:

* Every example of the document but those of file C, one test for each. Another test
  compares the inputs and the outcomes with the tables of the document, so a changed
  table fails.
* Vectors for the rules without an example and for pairs of faults, derived by hand
  from the two documents.
* Second ways to compute: parameters cut character by character for every text of up
  to six characters of a small alphabet, nesting by recursion for every sequence of
  up to six lines of a small set, folds at every octet of a file, and plans that
  `duration_reference.rs` reads from their text.
* A comparison with [the model of a series](../design/series_reference.rs), by another
  author, around the March change in New York: up to two overrides in each time basis,
  with and without a master, under four policies. That model has no periods and no UTC
  dates on a zoned start. Both expand a master with the same `enumeration.rs`.
* A file with one octet replaced, at every place. Only the absence of a panic and
  the order of the rows are checked.

Where the document gives only the class of an error, the model has no reason for it,
and a comparison compares the class alone. The model does not cover the queries of a
series or the work of the reader. It checks the lines and the nesting of a VTIMEZONE and
does not use its definitions.

### The model and the reader

The module `compared` of [ical.rs](../design/ical.rs) gives the same octets, names of zones, policy
and window to both sides. [ical_sides.rs](../design/ical_sides.rs) puts their answers in one form:
the rows with kind, UID, METHOD and line, what a caller reads of each component, and the items that
meet the window or the fault with its class, reason and line. For the reader it also asks `between`
and `next_at_or_after`, and they have to agree with `overlapping`.

* **The corpus.** Every written and vendored file, the described ones included, with its own setting
  or with two others.
* **Generated files.** One or more objects with series of every kind and property of the profile,
  and a fault in some. A second set damages a few lines or octets of the files of the corpus.
* **Planted faults.** 22 changes of an answer, on each side in turn. The comparison has to find each
  of them in 1,000 generated files.

A difference is a fault of one side or a gap in the profile. The known ones are in a table with the
smallest file, the sentence that decides it and the side at fault. An entry fails when either side
changes. A difference of any other kind fails, except in
[the forms that wait](#forms-that-the-reader-still-refuses).

The model searches keys, and an instance under a range can start before its key. The comparison
lets it search that much further. A label that Error rejects between the two cutoffs would then be a
false difference. No file of the fixed seed has one.

The default run draws 3,000 generated and 2,000 damaged files. It doesn't check the counts of the
full run, 100,000 and 60,000 files from a fixed seed. Those tests are ignored, and
`mise run fresh-properties` runs them twice: from the fixed seed with the counts, and from a new one
with 2,000 files of each kind, or as many as `PROPTEST_CASES` says.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test ical compared::
cargo test --locked --manifest-path design/Cargo.toml --test ical every_generated -- --ignored
```

Not covered: the definitions of a VTIMEZONE, which have [a comparison of their
own](#the-zones-of-the-model-and-the-evaluator), a resolver whose zone has a name of its own, and
the cost of a call.

[vtimezone_reference.rs](../design/vtimezone_reference.rs) models
[the use of a VTIMEZONE](icalendar.md#zones-from-a-vtimezone) on top of it, by the same
rules: the three modes, the reading of the definitions of a name with the place of the
first fault, their equality as read, the onsets, the table with its version, and the
limits. It enumerates the labels of a rule itself, period by period, and finds the number
of periods by the formula of the document. It does not call `enumeration.rs`, so that the
two can be compared.

[vtimezone.rs](../design/vtimezone.rs) also runs the model alone. Its tests are of these
kinds:

* Every example of file C, with the sentence of the document that decides it. Another test
  compares the inputs, the outcomes and the sentences with the document.
* Vectors for each fault, for the order of the faults and for what makes two definitions
  equal, derived by hand.
* Second ways to compute: the labels of random rules by `enumeration.rs`, the number of
  periods by counting them, and the table by the formula for the offset at an instant.
* The rules that RFC 5545 gives for New York against the bundled zone, through year 9999.
* A definition with one octet replaced, at every place. Only the absence of a panic is
  checked.

[vtimezone_cases.rs](../design/vtimezone_cases.rs) holds 208 cases for
[the use of a VTIMEZONE](icalendar.md#zones-from-a-vtimezone), derived by hand by an author
who did not see the model, with their files in `design/corpus/written/zones`.
[ical_table.rs](../design/ical_table.rs) checks their form: every rule and Choice of the
section has a case, the files are the octets that were written, and each version is the
hash of its table.

[vtimezone_compared.rs](../design/vtimezone_compared.rs), by a third author, runs each case
through the model in the mode that the case names, and compares all that it states:

* the rows with their object, kind, UID, METHOD and line,
* the items in the window of the case, or the fault with its class, reason and line,
* the zones that the rows take from the file, none missing and none more. For each its
  offset at the first supported instant, its changes and its version, and what it answers
  on both sides of each change. For a zone with more changes than the case lists, the
  listed ones and the offsets that the case gives for later instants.

All 208 cases are compared whole and agree. They have 2 faults of a stream, and 328
rows with 184 faults and 268 items. They state 126 zones with 218 changes, 121 of them with every
change and the version. The counts are pinned for each group of the table. Ten files are
built from their description, and the number of their octets is checked. If a case differs,
the profile decides which side is wrong. Report it, and do not change a case, the model or a
count. Two more tests change the mode or one stated value of a case and require a difference.

No case has a query that fails, a row that is `KnownEmpty` or rows without a UID, so the
comparison fails if one is added.

[vtimezone_evaluator.rs](../design/vtimezone_evaluator.rs) runs the same 208 cases through
`Event::compile_with` in the mode of each, without the model, with one `FileZones` for the rows of a
file. It compares every row and by `Event::defined_zone` every stated zone. Four cases
[wait](#forms-that-the-reader-still-refuses). The others have 183 faults, 263 items and 122 zones. If a case differs, report it as above. Two properties are over generated definitions:

* Up to four observances with rules, RDATE values and offsets, some of them close together. The zone has
  the offset of the last onset on both sides of each change, at the ends of the supported years and at
  random instants. Its version is the hash of its offsets, whatever the spelling, and differs if an
  offset differs. The faults for two offsets at one instant, close changes and no onset are those
  of the profile. The labels of the rules come from the engine here too, so this does not test them.
* Any lines in an observance, with bad values and rules without an end. There is no panic, and a zone has
  one offset at an instant.

`tests/ical_zones.rs` has the examples of the document and the limits, derived by hand. One test
there shows that no rule is expanded before its periods are counted. `tests/readings.rs` has
the tests of the labels of a rule from any start, also derived by hand, and compares them with
schedules in UTC. They come from `RRule::readings`, which is no documented API, see
[ical_outside.rs](../design/ical_outside.rs).
The cases and the properties of the evaluator take about 11 seconds of the design tests on four
cores.

### The hand-derived files and the reader

[ical_evaluator.rs](../design/ical_evaluator.rs) runs the reader without the model. It has two
sources of answers:

* The 472 cases of `design/corpus/written/cases.rs`, derived by hand by an author who did not
  see the reader, from the octets to the answers of the queries. It compares the fault of a stream, and for
  each row its kind, UID, METHOD and line with its items, or its fault with class, reason and line. A row without
  occurrences has to be `KnownEmpty`, and a query for starts has to give each start once. The number of rows of
  each kind is pinned. The object of a row is not compared, since the reader does not give it.
* The 296 examples in docs/icalendar.md, 203 of files A and B and 93 of file C, read from its tables.
  Words of an outcome that the test does not know fail it. Those of the two tables of limits are in
  `tests/ical_lines.rs`, `tests/ical.rs` and `tests/ical_zones.rs`.

If a case differs, the profile decides which side is
wrong. Report it, and do not change a case or a count.

`tests/ical.rs` has the choices of a caller, the order of the faults of an override and the limits, derived by
hand. The unit tests of `src/recurrence/ical` count the octets that reading and compiling
examine, and the days of the rules that a definition expands, for files that are built to cost much.
They also show that a definition is built once for all events that ask for it, one with a fault too.

### Forms that the reader still refuses

The profile, its cases and the models accept forms that the parser and the reader refuse until step
2 of #241: ends and overrides in another zone, an end equal to its start, an UNTIL before the start,
an event without a UID and a few smaller ones. Each comparison has them in a strict list, "waits for
step 2 of #241". A listed case has to give the old fault, and fails as soon as the answers agree. An
unlisted one that differs fails too.

* `duration_evaluator.rs`, `series_evaluator.rs`, `ical_evaluator.rs` and `vtimezone_evaluator.rs`
  list the hand-derived cases, and `ical_evaluator.rs` the examples of docs/icalendar.md too.
* `ical_sides.rs` has the class `WaitsForStep2Of241` for the files of the corpus and the generated
  ones: the old fault of the reader in a component that has the form. The test with one file for
  each form fails when the reader accepts it, and the number of files is pinned. This class does not
  compare the answers of such a file. The model gives every hand-derived case without the reader.
* `vtimezone_compared.rs` lists the rows of the cases with their own zones, and
  `vtimezone_files.rs` counts those of its generated files.
* `series_recorded.rs` lists the recorded inputs. The model is given the zones that a line names, except
  where it is compared with the evaluator.
* The comparisons of generated ends, periods and series count such inputs, and pin the count.
* `ical_waits.rs` holds that rule for files. The fuzz target `ical_events` skips what waits by it.
* `series_waits.rs` says which plans and series wait, for `series_compared.rs` and the fuzz targets
  `spans` and `series`. The targets skip them.

Step 2 removes the lists.

### The zones of the model and the evaluator

[vtimezone_sides.rs](../design/vtimezone_sides.rs) runs the model and the evaluator, by an author who
wrote neither. Asked for the zone of one name, both give the same answer if

* both give a zone, or both refuse with the same reason and line, or both find no definition,
* the versions are equal, and so the tables, whose hash the version is,
* the offsets are equal at the first and the last supported instant and at each change of the
  model, one second before it and halfway to the next.

[vtimezone_compared.rs](../design/vtimezone_compared.rs) asks them on two kinds of files. The
first is every hand-derived case, with every name in its file and not only the names that its rows
use. Every row is compared with the model too, through `Event::compile_with` in the mode of its case.
A zone that a row takes is compared by its version there, and another ignored test asks for its offsets.
Both are ignored: `mise run fresh-properties` runs them. By default the model alone runs the cases
here, against all that they state, and
[vtimezone_evaluator.rs](../design/vtimezone_evaluator.rs) runs the evaluator against the same
expected values.

[vtimezone_generated.rs](../design/vtimezone_generated.rs) draws the second kind, 500 files: one to
four observances with every FREQ and BY part, COUNT, UNTIL at an onset and beside it, starts outside
the rule, RDATE values before and after the start or on an onset of another observance, a second
definition that is equal as read or differs in one thing, folded lines, unusual names and edits of
single lines. An UNTIL or RDATE that has to meet an onset takes it from the model. That only aims:
both sides then read the text. 284 of the 500 files give a zone, 11 have no definition of the name,
and the others are refused for 25 reasons. The count of each answer is pinned for the fixed seed. By
default the first 100 files of that seed are compared, without the counts. The test of all 500 is
ignored, and `mise run fresh-properties` runs it twice: from a new seed, and from the fixed seed
with the counts. A last test has 33 pairs of definitions at a limit and one past it, built from the
arithmetic of the document. In six of them the last period reaches the limit on the days of the
periods.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test vtimezone_compared
cargo test --profile sweep --locked --manifest-path design/Cargo.toml --test vtimezone_compared -- --include-ignored
PROPTEST_CASES=20000 cargo test --profile sweep --locked --manifest-path design/Cargo.toml --test vtimezone_compared generated -- --include-ignored
PROPTEST_RNG_SEED=7 cargo test --locked --manifest-path design/Cargo.toml --test vtimezone_compared generated -- --include-ignored
```

A difference prints the shrunk file and both answers. It is not saved, because the pinned counts
are those of the fixed seed alone: keep the printed file as a test. `mise run fresh-properties`
runs the generated files from a new seed, and then with the fixed one.

`Series::items(through)` lists every override, and the master from DTSTART to that
second, included. The [queries](engine.md#when-a-dst-error-affects-a-query) end before a
cutoff c. Without ranges that is `through` = c − 1, where c is b for a window that ends
at b, and t for `matches` at a start t. A label that a policy rejects fails the call if
its first projection is at `through` or before. A query has a lower bound too, and an
uncounted rule does not fail it for a label whose last projection is before that bound.
This list has none, so a comparison of such faults needs a window that begins at DTSTART
or earlier. The cutoff of each source of a series and of each member of a set is not
modelled.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test ical
cargo test --locked --manifest-path design/Cargo.toml --test vtimezone --test vtimezone_compared
cargo test --locked --manifest-path design/Cargo.toml --test vtimezone_evaluator
```

`mise run fresh-properties` also runs the properties of `vtimezone` [from a new
seed](#fresh-seeds).

### Whole files with their own zones

[vtimezone_files.rs](../design/vtimezone_files.rs) compares what the events of a file give, in each
of the three modes. It draws batches of one to three files, and the evaluator has one `FileZones` for
all the events of a batch. Both sides have to agree on the head of every row, on its items in 2024
and 2025 or its fault with the line, and on the version of the zone that it takes from the file. The
text is invented. A batch has

* definitions as Outlook, Google, Apple and libical write them, some with a flaw that real files
  have, equal twice or in conflict, before or behind the events,
* names with a path, a comma or a colon, names that the resolver knows with other offsets, one that
  it gives another zone for and one that it fails with another error. The names of a batch are few, so
  its objects and files define one name differently, or leave it undefined,
* events, to-dos and journal entries around the changes of the offset, in a zone, in UTC, floating or
  all-day, with overrides and THISANDFUTURE ranges, and with ends, overrides and date lists in UTC or
  in another zone.

The 1,000 batches of the fixed seed have 8,274 rows, each compared in the three modes. 1,381 have items
in a zone of their file for unknown names, and 2,288 if it always counts. The count of each answer is
pinned, and so is how often each kind of definition, name and override has a part in such items. By
default 25 batches are compared. The test of all is ignored, and `mise run fresh-properties` runs it
from a new seed and from the fixed one. One more test has two files that define a name differently,
with answers derived by hand.

`planted_faults_are_found` puts a stand-in in the place of `FileZones`, made of `Event::compile` and
`Event::defined_zone`. It agrees with the model. With each of nine faults it does not, in every mode
that the fault concerns: a definition taken from another object or from another file, the mode ignored
from the second object on, the resolver preferred in *always*, a fault that later events don't get, a
fault replaced by the resolver, any error of the resolver taken for an unknown name, a fault that names the
line of the row, and a floating time in a zone of the file.

Not covered: that a definition or its fault is built only once, which no answer shows. The unit tests of
`src/recurrence/ical` count the work.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test vtimezone_compared files::
cargo test --profile sweep --locked --manifest-path design/Cargo.toml --test vtimezone_compared every_generated_file -- --ignored
```

## Recorded iCalendar series

[comparisons/ical](../design/comparisons/ical/README.md) gives series with
overrides to ical-rs, ical4j, ical.js and libical and writes what each returns to
`design/results/ical-series-*.jsonl`: the series of the hand-derived cases,
ordinary series from a fixed seed and series aimed at what the plan excludes.

The same tasks give the four libraries whole calendar files, for the reader of
[the iCalendar profile](icalendar.md): the hand-written files of
`design/corpus/written/` without their expected answers, those with a VTIMEZONE
apart, and two generated sets. The results are in
`design/results/ical-files-*.jsonl`.

They also give them the [vendored files](#vendored-calendar-files), those with a
VTIMEZONE among them, in `design/results/ical-vendored-*.jsonl`. These lines
hold no text of a file: no UID, summary, description, name or address, and of an
error its class alone.

| Library | Files read / refused | Rows answered / failed / inexpressible / stopped |
|---|---|---|
| ical-rs | 203 / 5 | 160 / 0 / 0 / 0 |
| ical4j | 159 / 49 | 119 / 7 / 0 / 0 |
| ical.js, each way of giving zones | 200 / 8 | 132 / 5 / 20 / 1 |
| libical | 205 / 3 | 151 / 0 / 10 / 0 |

The window of a file reaches from 40 days before its first DTSTART to 400 days
after it. [The README](../design/comparisons/ical/README.md#vendored-files) has
the other choices.

The files with a VTIMEZONE, those of `design/corpus/written/zones/` and the
vendored ones among them, and a set generated from a fixed seed are recorded with
the offsets of
[their own zones](../design/comparisons/ical/README.md#files-with-their-own-zones),
in `design/results/ical-zones-*.jsonl`.

```sh
mise run record-ical-rs
mise run record-ical4j
mise run record-icaljs
mise run record-libical
```

libical applies no override, so its lines of a series hold the instances of the
master alone.

The lines hold no expected value. CI compiles and runs none of the recorders. The
lines of the series, of the files and of the zones are compared as follows.

### Recorded series

[series_recorded.rs](../design/series_recorded.rs) compares the recorded series with the model,
and the evaluator with the model on the same 893 inputs. An answer of a library has to be the
list of the profile, or the list that a few named habits of the library make of the same input,
to the second. ical-rs, for one, has no effect for STATUS:CANCELLED, and ical4j applies a range
to one instance. The habits are inferred from the recorded answers, not read in the source of the
libraries. An answer that no habits give is pinned by its name, with the reason. Do not widen a
habit.

| Library | As the profile | By its habits | Otherwise | Not compared |
|---|---|---|---|---|
| ical-rs | 628 | 199 | 10 | 65 |
| ical4j | 440 | 392 | 4 | 66 |
| ical.js | 472 | 200 | 8 | 222 |
| libical | 41 | 747 | 9 | 105 |

These are pinned:

* the number of lines for each combination of habits, and what the profile and the library
  have that the other has not, for one example of each habit and for each line of "otherwise",
* the cases that are not compared, by name, with the reason: the profile refuses the input, the
  library failed or cannot be asked, or the case has more than 50 overrides,
* the inputs to which every library gives one answer and the profile another or none,
* a case for each Choice of [the profile](rfc5545.md#decisions-on-overrides) with the four
  answers. The comment there names the Choices on which the libraries do not split.

libical applies no override, so it is not asked for the last two where there is one. Of
ical.js only the lines with zones are compared. The recorded reason of a failure is not
compared.

In the first line of each class the first item is left out, doubled, given an end a second
later, and given another key. The test fails if the habits of the class still give such an answer.
This says nothing of the other lines, of the other items or of other habits. Some altered answers
have an explanation: without the item that a library leaves for a cancelled override, its answer
is the one of the profile. The line then changes its class, and the pinned count differs.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test series_recorded
```

### Recorded files

[ical_recorded.rs](../design/ical_recorded.rs) reads the recorded files of all four sets. The model
and the reader have to agree on each, but for [the forms that
wait](#forms-that-the-reader-still-refuses), and every row of a library is one of these:

* the answer of the profile,
* the answer that the model gives after the library's habits have changed the file. A habit is one
  departure from the profile, such as an occurrence that a cancelled override leaves. Every start
  and end has to be the recorded one,
* a row in a table with its reason: the sentence of the profile or the defect of the library,
* an answer where the profile refuses the row or the file, counted by the fault.

An answer of another kind fails the test, and so does a habit or a reason that nothing uses. Another
table has the recorded files of each [Choice](icalendar.md#choices) with the side that each library
takes. A third one has the files for which all the libraries agree and the profile differs.
Their agreement decides nothing.

Not covered: the keys of the occurrences, which two libraries give, the lines of ical.js without zone
data, the occurrences after the first 100, and overrides for libical, which got none. Of the
written files 68 have no recorded line, 60 of them the group `COMMON` of `cases.rs`.

By default four files that take a second or more are left out, and nobody looks for habits in the
rows that have a reason. `mise run fresh-properties` runs the ignored test with both.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test ical_recorded -- --include-ignored
```

### Recorded zones

[vtimezone_recorded.rs](../design/vtimezone_recorded.rs) compares the recorded offsets with the
zone of the model, for the written, the generated and the vendored files. The evaluator gives the
same zones, with the same version and the same offsets in the recorded ranges.

[vtimezone_libraries.rs](../design/vtimezone_libraries.rs) has the known habits of each library:
the things that it does in another way than the profile, each found in the source of the recorded
version. A recorded answer has to be the zone of the profile with a few of these habits, to the
second and as the recorder samples it. If no habits give the answer, the test fails. Look for the
cause in the lines, in the library and in the profile. Do not widen a habit.

These are the counts for the 128 written, 168 generated and 77 vendored definitions that the
profile accepts. For ical.js the first column has the zones that differ only by its way of
asking: it looks an offset up by a clock reading, and gives 0 before the first onset.

| Library | Agrees | Differs by its habits | No answer |
|---|---|---|---|
| ical-rs | 233 | 136 | 4 |
| ical4j | 293 | 41 | 39 |
| ical.js | 278 | 69 | 26 |
| libical | 318 | 53 | 2 |

The tests pin the number for each combination of habits, what each library does with each
definition that the profile refuses, and one example for each habit with the instant, both offsets
and the sentence of the profile. Two more lists are pinned:

* the definitions for which all four libraries have the same offsets and the profile others or
  none, and the files that all four read and the profile refuses,
* the vendored definitions with a name of the bundled zone data whose offsets from 2000 through
  2025 differ from that data, with the reason.

ical4j continues the last rules of a zone from the day of the recording, 2026-12-25. If the
results are recorded again, the date in `vtimezone_libraries.rs` changes with them.

By default every vendored file is compared, and of the written and generated files a sample of 51.
The sample has each combination of habits and each outcome that the pinned lists of these two sets
name, every file of the list of definitions against the profile, and the files of the examples. It
doesn't check how many definitions are in each class. The tests of the whole written set, the whole
generated set and the list against the profile over all files are ignored, and
`mise run fresh-properties` runs them. So by default a recorded offset that changes in a written or
generated file outside the sample is not noticed.

The evaluator is asked for the zones of 16 vendored files with different definitions, and by the
ignored tests for every other file too.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test vtimezone_recorded
cargo test --profile sweep --locked --manifest-path design/Cargo.toml --test vtimezone_recorded -- --include-ignored
```

## Zone data

[tzif_model.rs](../design/tzif_model.rs) decodes TZif bytes and the
POSIX footer rule. It was written from RFC 9636 alone, without jiff or Occura,
and its own tests include the RFC's Appendix B files.
[zone_data.rs](../design/zone_data.rs) compares every bundled zone with it.
[The contract](verification.md#zone-provider-contract) says what is compared,
what was found and what stays trusted. The target compiles `zone.rs` a second
time to reach its private functions.

Around each transition it probes the instants one second either side of it,
at it, a day either side and halfway to the next. It probes the labels one
second either side of both ends of the gap or overlap, at the ends and in the
middle, and the cursors at which the change enters or leaves the
neighborhood. It adds the turn of each year, the ends of the range, the start
of the 400-year shift, and every quarter hour within two days of the last
explicit transition. Two daily rules cross each transition.

```sh
cargo test --locked --manifest-path design/Cargo.toml --test zone_data -- --nocapture
cargo test --locked --profile sweep --manifest-path design/Cargo.toml --test zone_data -- --include-ignored --nocapture
```

| | Default | Sweep |
|---|---|---|
| Zones | 345 with distinct data | all 598 names |
| Years | 1800-2100 and samples to 9999 | 1-9999 |
| Transitions | 38,928 | 3,065,951 |
| Instants, each with its next change | 1,846,339 | 97,102,376 |
| Labels | 3,004,629 | 164,051,961 |
| Neighborhoods | 756,235 | 42,880,853 |
| Rule queries | 1,323,516 | 104,242,286 |

`mise run sweeps` runs the target a second time with `--features tz-fat`, the
form in which jiff reads zones by default.

A new jiff-tzdb release changes the pinned counts. Run both commands, review
any difference against the RFC and then pin the new counts.

Further tests plant faults and require a difference: ten in the bytes that
jiff reads, twelve in the engine's answers and five in the reference. jiff
itself refuses one of the ten, a footer that contradicts the last transition.

## Shared test kit

[kit.rs](../design/kit.rs) holds what the format targets have in common:
real offset changes read from jiff, pages through `between` and `resume`,
walks over `next`, membership at the instants where it tends to go wrong,
a way to check the cases of one property on every core, and the comparison
with recorded upstream results. The models do not use
it, because it calls Occura.

## Format gate

[formats.rs](../design/formats.rs) checks [formats.toml](../design/formats.toml),
which lists the evidence behind each format, and prints one line for each
missing piece. Its own tests break every requirement in turn and compare
the message. It checks that artifacts exist and are wired in. It cannot
judge whether they are any good.

Not covered: work counts and `BudgetExceeded` thresholds, the error
policies, random invalid calendars and intervals, zones beyond those eight, and windows
longer than 40 days. The model and Occura read the same bundled zone
data through jiff. An error in that data would not show. An error in jiff's
reading of it is what the [zone data check](#zone-data) looks for.

## Limits

A documented limit has a test at it and one past it for every public method
that can reach it. [limits.toml](../design/limits.toml) lists them and
[limits.rs](../design/limits.rs) checks the list. Each `[[limit]]` names a
document, a phrase from it that states the limit, and any `constant` as
`file::text` in `src/` or `host/src/`. Each `[[limit.entry]]` under it lists `points` as
`Type::method`, and either the tests `at` and `past` as `file::function`, a
`waiver` with the reason, or `pending = true` for a test still being written.
A pending entry fails unless `LIMITS_ALLOW_PENDING=1`.

The gate also fails when a type under `[scan]` gains a public method that is
neither an entry point nor listed under `[exempt]`. It cannot tell whether a
test reaches the edge, and the comment at the top of limits.rs says what its
source scan misses. Derive expected values from the documents. New edge tests
go in [tests/limits.rs](../tests/limits.rs).
