# Performance measurements

Run from the repository root on an idle machine. Keep timing and allocation
runs separate. Compare the same toolchain, host, profile and workload.

```sh
cargo bench --locked --manifest-path design/Cargo.toml --bench performance
cargo bench --locked --manifest-path design/Cargo.toml --bench performance --features allocation-counts
```

[Workloads](../design/performance.rs) use compiled plans except for the
parse and compile rows. Each timing row has one warmup and 2,001 timed
calls. Times include the clock read overhead shown by the clock row.
Results are dropped outside the timer. The maximum includes scheduling
noise. The allocation build counts requests to the system allocator for
one warmed call. Reallocation counts as allocate and copy. Retained heap
bytes exclude allocator overhead and are sampled before dropping the
return value. Inline bytes describe the return type, including Result
where applicable. Zone loading is outside the query measurements.

## Baseline at 1cf7fdc

[Timings](../design/results/1cf7fdc-base.csv) and
[allocations](../design/results/1cf7fdc-mem.csv) on Linux x86-64,
AMD EPYC 9V74 VM, four CPU quota, rustc 1.100.1, optimized bench profile.
These are single-threaded warm measurements. The daily schedule and
borrowed plan together occupy 384 + 144 inline bytes and 51 retained
heap bytes. The plan alone needs no heap allocations.

A UTC daily weekday filter with COUNT takes 35.5 µs after one year and
2.20 ms after sixty years. The latter query makes 15,657 allocations.
The work contract of that time counted even earlier periods that produce no
returned hit, so every shortcut had to reproduce the debits of the scan.
Since [#9](https://github.com/chaptersix/occura/issues/9) it does not. A
shortcut must count excluded dates before removing them, and it is charged
only for [the steps it takes](engine.md#what-work-promises). The sections
below are measurements in order of time. Where they give a logical budget
for a skipped prefix, that budget applied when they were written.

## Plain fixed periods and point retention

[Timings](../design/results/plain-time.csv) and
[allocations](../design/results/plain-mem.csv) on the baseline host.
New York uses tzdb 2026f and PRE_TRANSITION. Spring crosses the March 2024
offset change at 09:00 local. The ordinary query is in January 2050.

| Operation | Baseline median | Updated median | Updated p99 | Allocations before → after |
|---|---:|---:|---:|---:|
| UTC daily next | 200 ns | 70 ns | 81 ns | 2 → 0 |
| New York daily next | 631 ns | 311 ns | 351 ns | 4 → 0 |
| New York spring next | 831 ns | 410 ns | 431 ns | 5 → 0 |
| UTC daily between, eight hits | 1,032 ns | 300 ns | 330 ns | 11 → 2 |

The [grid](../src/recurrence/period.rs) generates an unfiltered fixed
period's one nominal label directly in constant space and time.
[Ranked.singleton](../formal/Ranked.lean) covers in-domain labels.
The final clipped week can have no label. Its period debit still applies.
The optimization uses local coordinates before the same resolution and
COUNT logic. It retains the original conservative IANA offset bounds.
[PointMinimum](../formal/PointMinimum.lean) proves the scalar accumulator
agrees with a one-entry collector for any input order and exclusions.
Point retention uses constant space. Filtered products can still allocate.
The allocation benchmark asserts zero allocations on the daily next
and matches cases. Timing results describe these fixtures on one VM.

A [follow-up run](../design/results/subdaily-time.csv) added hourly
and minutely New York rules. With a solver running on another core,
their medians were 4.31 µs and 254.53 µs. Both had zero allocations.
The conservative ±24-hour envelope makes the number of visits grow
as the interval shrinks. These measurements motivate a separate
optimization that preserves the existing logical debit count.

## Stable IANA windows

[Timings](../design/results/dense-time.csv) and
[allocations](../design/results/dense-mem.csv) for the same January 2050
New York cursor, after the proof audit and solver finished. All four
frequencies below used zero heap allocations per compiled next call.

| Frequency | Median | p95 | p99 |
|---|---:|---:|---:|
| DAILY | 200 ns | 211 ns | 221 ns |
| HOURLY | 210 ns | 211 ns | 221 ns |
| MINUTELY | 210 ns | 270 ns | 291 ns |
| SECONDLY | 210 ns | 211 ns | 241 ns |

For eligible plain, unbounded rules the engine checks the next transition
and current offset once, then computes the answer and logical work with
constant arithmetic. The SECONDLY fixture still requires 172,800 work
units. The benchmark supplies 200,000. See [assumptions and proof
scope](verification.md#dense-iana-successor). Near transitions the
engine pays for the extra check and then scans. Spring daily median
rose from 410 to 501 ns in these runs, still below the 831 ns baseline.
Subdaily transition windows and counted rules can still be expensive.

## Offsets of the zone in sub-daily scans

A sub-daily scan in an IANA zone is bounded by the least and greatest offsets
of that zone, not by a day on either side (#303). For New York these are five
and four hours west. Medians in µs and allocations per call, on one Linux VM,
for minutely rules from March 1, 2024:

| Call | Before | After | Allocations |
|---|---:|---:|---:|
| `BYHOUR=2`, one item from March 9 | 24.9 | 24.9 | 62 → 62 |
| `BYHOUR=9;BYMINUTE=0`, the week of March 10 | 91.1 | 81.0 | 10 → 9 |
| `BYHOUR=9;COUNT=100000`, one item from March 9 | 174 | 176 | 544 → 544 |
| `BYHOUR=9;BYMINUTE=0;COUNT=1000`, the week of March 10 | 145 | 134 | 16 → 15 |
| `next` after 2050 of `BYDAY=SU` (`next_ny_minutely_byday_far`) | 665 | 446 | 1,440 → 60 |

A call saves where its window ends more than two days after it starts, or
runs long past it in search of a next item: the scan now stops 28 hours of
periods earlier. One that ends near its start already used the offsets in
force there, and costs what it did. So does the history that a counted rule
with `BYxxx` parts reads from DTSTART. The first scan of a loaded zone reads
its transitions once.

## Counted daily weekday rules

[Timings](../design/results/weekday-time.csv) and
[allocations](../design/results/weekday-mem.csv) on the same VM.
UTC weekday next after a year took 130 ns median and 131 ns p99.
After sixty years it took 180 ns median and 181 ns p99. Neither
allocated. For positive hit density the engine skips whole cycles
in constant space. Before reaching the lower bound or exhausting COUNT
it scans at most seven remaining periods. Further work depends on the
window, exclusions and result limit. The logical budget still includes
the prefix. See [verification](verification.md) for the assumptions.

## One million independent schedules

Run `cargo bench --locked --manifest-path design/Cargo.toml --bench scale`.
Set OCCURA_SCHEDULES to change the population. The [driver](../design/scale.rs)
uses distinct starts in 1990, split evenly between UTC daily, counted UTC
weekly, New York minutely and New York daily. One zone is shared.
Building sources and parsing took 1,997 ms and compiling took 485 ms.
Linux VmRSS and VmHWM after compilation were both 634,292 KiB, about
650 resident bytes per entry including process overhead and allocator
slack. This exceeds the provisional 512-byte target for simple state.
The [five sweeps](../design/results/million.csv) took 115.5–119.0 ms each
on one thread with identical checksums. Each query uses the same January
2050 cursor. This measures sequential throughput with predictable rule
mix and shared zone data. Random access, zone diversity, transitions
and concurrent service latency need separate measurements.

## External daily next comparison

[Raw nanoseconds](../design/results/peers.csv) on the same host. Each
rule starts at 09:00 local on 1990-01-01. Ask strictly after 2050-01-01
09:00 UTC. The expected hits are January 2 at 09:00 UTC and January 1
at 09:00 EST. Drivers check every result. Reuse parsed rules, discard
one warmup and time 101 calls per zone, except Occura which uses the
2,001-call [weekday run](../design/results/weekday-time.csv).

| Implementation | UTC median | New York median |
|---|---:|---:|
| Occura | 70 ns | 200 ns |
| libical 3.0.20 | 3.42 µs | 4.13 µs |
| rrule-temporal 2.3.2 | 4.86 µs | 2.00 µs |
| rrule-go 1.8.2 | 1.94 ms | 7.11 ms |
| python-dateutil 4.0.0 | 29.61 ms | 29.23 ms |

These measure public query APIs including their language and timer costs.
Mutable libical iterators are created, positioned one second past the
cursor and freed inside each sample. Dateutil caching is off. Other
implementations retain their defaults, including any internal caches.
Repeated inputs can favor memoization. No process startup, zone loading
or inter-language calls are timed. System timezone data and bundled
versions can differ. These two answers establish agreement only on the
fixtures. They say little about complex selectors or transition costs.

Copy [the four drivers](../design/comparisons) to an empty temporary
directory with libical development files and python-dateutil installed.
The measured runtimes were Go 1.24.4, Python 3.12.14 and Node 24.22.3.

```sh
cc -O3 next.c -lical -o ical && ./ical
npm install --ignore-scripts rrule-temporal@2.3.2 temporal-polyfill@1.0.1
node next.mjs
go mod init comparison
go get github.com/teambition/rrule-go@v1.8.2
go run next.go
python3 next.py
```

## Compact immutable selectors

Freezing the nine deduplicated selector vectors as boxed slices saves a
capacity word each. The [allocation check](../design/results/compact-mem.csv)
now enforces a combined simple UTC footprint under 512 bytes on this
target. Schedule takes 312 bytes, Plan takes 144 and retained text takes
51, totaling 507 bytes before allocator overhead. Finalizing nonempty
lists can require a shrink allocation during parsing. The simple fixture
still uses eight parse allocations and zero compile allocations.

[Timing](../design/results/compact-time.csv) and
[scale](../design/results/compact-scale.csv) runs yielded 70 ns UTC and
210 ns New York daily medians. At a million mixed plans VmRSS and VmHWM
fell to 563,952 KiB, saving 68.7 MiB. Sweeps took 114.8–152.5 ms
(median 123.7 ms, previously 116.3 ms). All checksums matched.
Mixed resident memory including longer inputs, zone names, process and
allocator overhead still averages around 577 bytes per schedule.

Later, plans came to own their schedule and zone. On x86-64 a Plan takes
448 bytes including its 312-byte Schedule. With 51 bytes of text the simple
UTC plan takes 499 bytes, and the original schedule can be dropped. Keeping
both takes 862 bytes. Compiling that fixture makes two allocations. The
512-byte gate now measures the compiled plan alone.

Later still, `RecurrenceSet` came to own its members. The allocation check
measures the same Plan at 448 bytes and 51 of text. A set of a daily rule
minus a Kubernetes cron plan (`set_build`) takes 48 bytes inline and 803 on
the heap: 499 for the rule, 176 for the cron plan and 128 for the two member
lists, which start with room for four members each. Building it from clones
of the plans makes six allocations. `next` on it still allocates nothing.
Its median was 228 to 256 ns in four runs, against 229 to 259 ns in four runs
when the set borrowed its members, on a shared Intel Xeon VM at 2.10 GHz.
That is no measurable difference.

## Cost and regression checks

* For a fragment of B bytes, parsing uses O(B) space and at most
  O(B log B) sorting work for selector lists. B is capped at 65,536.
  Compiling A explicit dates builds two ordered sets in O(A log(A+1))
  work plus timezone lookups, with at most two projections per date.
  The plan owns a copy of the schedule, including its text and explicit
  dates, and its zone. Clones of a zone share its data. Only on a
  target without atomic pointers is a caller table of up to 65,536
  transitions copied with each clone.
  A Temporal plan copies the fields of each calendar. Each compile
  makes these copies again.
* Plain UTC fixed-grid point queries without additions or exceptions
  use constant space and direct arithmetic. Stable IANA next uses one
  transition probe and one offset lookup plus constant arithmetic.
  Zone library costs depend on the snapshot. Explicit transition
  tables use binary search over at most 65,536 changes.
* In the fallback evaluator, W work units allow at most W charged
  periods, additional candidates and explicit additions combined.
  A charged period can inspect up to 366 dates, with selector widths
  capped by the grammar. It can sort at most 732 BYSETPOS ranks.
  The engine indexes the date and clock product without allocating
  all 31,622,400 possible labels. Temporary storage is bounded by
  these date and rank lists and one page of at most 65,537 distinct
  instants including lookahead. Tree lookups depend logarithmically
  on exclusion and page sizes. A work unit is not a time guarantee.
* CI checks the benchmark answers, common zero-allocation calls and
  simple UTC state size. For timing comparisons rerun both revisions
  on the same idle host. Compare median and tails against the raw
  CSVs and repeat outliers before attributing a change to code.
  A shared runner's maximum latency is unsuitable as a pass criterion.
* No query cache was introduced. The mixed sweep reuses no answers.
  The [conformance matrix](conformance.md) tracks Phase 4 obligations,
  including general Rust correspondence and expand/limit dispatch.
  Arithmetic proofs cover model contracts. Snapshot and compiler
  correctness, general parser equivalence and optimized native code
  remain outside those guarantees.

## Phase 5 results and operating limits

The [final timing sample](../design/results/counted-zone-time.csv) and
[allocation sample](../design/results/counted-zone-mem.csv) include
COUNT=2,000,000,000 on plain New York rules after sixty years.
The benchmark supplies the full logical budget. With PRE_TRANSITION,
the [counted shortcut](verification.md#count-on-a-stable-iana-successor-window)
takes constant arithmetic work after the stable-offset check.

| Compiled next | Median | p99 | Allocations |
|---|---:|---:|---:|
| UTC daily | 70 ns | 81 ns | 0 |
| New York daily | 210 ns | 221 ns | 0 |
| New York spring daily | 521 ns | 561 ns | 0 |
| New York counted daily | 210 ns | 231 ns | 0 |
| New York counted secondly | 201 ns | 290 ns | 0 |
| UTC counted weekdays after 60 years | 180 ns | 181 ns | 0 |
| UTC monthly last weekday | 2,033 ns | 3,084 ns | 5 |

Keep 250 ns for plain UTC, 1 µs for plain zoned and 10 µs for the
monthly fixture as p99 investigation thresholds on this host class.
These fixtures meet the targets. Maxima include scheduler noise.
A 128-unit unsuccessful sparse query reached 20.4 µs p99. Retain
zero allocations for plain point calls and 512 bytes for the simple
UTC state as regression gates. Size a mixed deployment from measured
RSS with headroom for application data, zones and allocator behavior.

Avoid provisioning billion-unit budgets for arbitrary input. Subdaily queries near
transitions, counted rules that the
[uniform period skip](#counted-uniform-periods) rejects, sparse
filtered calendars and paged scans can still visit large prefixes.
Bound work per call and handle BudgetExceeded.
Phase 6.5 below addresses plain rules near one isolated change.

## Phase 6 preview and native call costs

Use the same performance and allocation commands above. The
[Phase 6 timings](../design/results/phase6-time.csv) and
[allocator results](../design/results/phase6-mem.csv) include zone
classification and policy application separately. Each row below had
zero allocation requests on this Linux x86-64 run.

| Operation | Median | p99 |
|---|---:|---:|
| UTC daily next | 70 ns | 81 ns |
| New York daily next | 210 ns | 231 ns |
| New York daily next across spring change | 550 ns | 932 ns |
| New York minutely next in January | 210 ns | 231 ns |
| New York minutely next at spring change | 273.81 µs | 533.75 µs |
| Preview an ordinary New York reading | 110 ns | 121 ns |
| Preview a gap | 210 ns | 311 ns |
| Preview an overlap | 220 ns | 261 ns |
| Resolve a prepared overlap with both branches | 30 ns | 40 ns |
| Direct Rust UTC next with Unix input | 70 ns | 81 ns |
| Scoped C ABI UTC next | 70 ns | 100 ns |
| Direct Rust loop of 16 UTC queries | 811 ns | 1,322 ns |
| Scoped C ABI batch of 16 UTC queries | 781 ns | 832 ns |

The transition cursor is 2024-03-10 06:59:59Z in New York. Near the
jump, the stable-offset shortcut declines and the engine visits a
conservative range of local periods. This misses the 1 µs target by a
wide margin. A future optimization must account for two offsets,
collisions, the first eligible instant, exact logical work and policy
errors. Keep this case in every timing run. Common state still occupies
507 bytes on this target and the monthly last-weekday median was 2.00 µs.

The [native prototype](../design/native.rs) times Rust calling a private
non-inlined C ABI function in the same executable. The batch numbers
are total time for 16 inputs against one borrowed plan. Different return
layouts, timer overhead and compiler choices limit the comparison.
There is no evidence here of a throughput improvement from batching.
No cgo call, language runtime switch, foreign allocator, shared library
loading, handle lookup or cross-thread contention is included.

## Counted uniform periods

[Timings](../design/results/counted-skip-time.csv) and
[allocations](../design/results/counted-skip-mem.csv) after the change,
with [baseline timings](../design/results/counted-skip-base.csv) and
[baseline allocations](../design/results/counted-skip-base-mem.csv)
from main at bc49859 with the same fixtures. Both ran on Linux x86-64,
Intel Xeon 2.10 GHz VM, four CPUs, rustc 1.97.0, optimized bench
profile. This host differs from the earlier sections, so compare
absolute numbers only within this table. Each rule starts in 1990 and
consumes sixty years of COUNT before the January 2050 cursor. New York
rules use tzdb 2026f and PRE_TRANSITION. EXDATE removes one 1995 date.
Between asks for at most eight items over nine days.

| Fixture | Before median | Before p99 | After median | After p99 | Allocations |
|---|---:|---:|---:|---:|---:|
| New York daily, EXDATE, next | 1.61 ms | 2.72 ms | 328 ns | 570 ns | 0 → 0 |
| New York daily, EXDATE, between | 1.60 ms | 2.24 ms | 977 ns | 1,870 ns | 2 → 2 |
| New York weekly, next | 228 µs | 412 µs | 398 ns | 584 ns | 0 → 0 |
| New York weekly, between | 228 µs | 402 µs | 351 ns | 451 ns | 2 → 2 |
| New York workdays, next | 2.78 ms | 4.16 ms | 2.29 µs | 2.86 µs | 6,264 → 8 |
| New York workdays, between | 2.74 ms | 3.31 ms | 3.02 µs | 4.14 µs | 6,268 → 12 |
| New York minutely, EXDATE, next | 2.32 s | 2.59 s | 207 µs | 329 µs | 0 → 0 |
| New York minutely, EXDATE, between | 2.37 s | 2.80 s | 218 µs | 375 µs | 2 → 2 |
| UTC workdays, next | 1.78 ms | 3.24 ms | 2.08 µs | 2.77 µs | 6,264 → 8 |
| UTC workdays, between | 1.78 ms | 2.94 ms | 2.65 µs | 3.72 µs | 6,268 → 12 |
| UTC monthly, next | 1.19 ms | 2.07 ms | 6.14 µs | 15.90 µs | 722 → 4 |
| UTC monthly, between | 1.12 ms | 1.37 ms | 4.80 µs | 19.52 µs | 723 → 5 |
| UTC first Monday, next | 1.28 ms | 2.00 ms | 4.99 µs | 9.05 µs | 721 → 3 |
| UTC first Monday, between | 1.17 ms | 2.14 ms | 5.02 µs | 10.72 µs | 723 → 5 |

The baseline minutely rows took over two seconds per call, so only
those two rows used one warmup and 21 timed calls instead of 2,001.
Their p99 is the slowest of the 21 calls. Every other row in both
runs used the standard 2,001 calls. Rows outside this table stayed
within run-to-run noise. The sparse 128-unit query median moved from
6.83 to 7.22 µs and its p99 from 13.7 to 18.6 µs. The UTC monthly
p99 exceeds the 10 µs monthly threshold above on this host.

When every period after the first holds the same number of candidates,
the collector skips the periods that end before the window and spends the
same COUNT as the scan. The skip costs at most one unit. The
[argument](verification.md#counted-uniform-periods) has differential
test evidence only. No Lean theorem or Verus contract covers the skip.
The in-repository tests compare each accepted shape with an equivalent
rule that disables the skip. When the skip was added, a separate comparison
with the engine before the change agreed on result and minimal work
for 12,000 random rules, 6,000 against 5bf456e and 6,000 against
bc49859, each across next, matches, between and resume.

The skip declines and the engine still scans from DTSTART for plain
MONTHLY seeds on day 29–31, YEARLY seeds on February 29, rules with
BYMONTH, BYYEARDAY or BYWEEKNO, DAILY weekday filters combined with
clock selectors and subdaily rules with selectors. In a zone it also
needs an IANA snapshot, PRE_TRANSITION and a seed at least a day
inside the era. Other policies and caller-supplied zone tables scan.
When these figures were taken, subdaily zoned rules skipped only to the
conservative two-day envelope and walked it, which kept the minutely fixture
in the hundreds of microseconds. [Windows of sub-daily
rules](#windows-of-sub-daily-rules) has the figures since.

## Phase 6.5 transition windows

[Timings](../design/results/phase65-time.csv) and
[allocations](../design/results/phase65-mem.csv) on Linux x86-64, Intel
Xeon at 2.30 GHz, four CPUs. This host differs from the earlier runs, so
compare rows within this file only.

| Compiled next | Median | p99 | Allocations |
|---|---:|---:|---:|
| UTC daily | 68 ns | 78 ns | 0 |
| New York daily | 169 ns | 247 ns | 0 |
| New York daily across spring change | 229 ns | 299 ns | 0 |
| New York minutely in January | 169 ns | 186 ns | 0 |
| New York minutely at spring change | 236 ns | 243 ns | 0 |

The spring minutely row was 273.81 µs in Phase 6. When the zone probe
finds one change near the cursor, the engine computes the least image of
each of three runs of local labels, the first relevant policy error and
the logical work in constant time. See [the proof and test
scope](verification.md#one-change-iana-successor). The logical debit is
unchanged: the benchmark still supplies 3,000 units and the result needs
the same count. Two changes within about a week of the cursor, DAILY
rules whose next hit is two days away, explicit dates, BYxxx selectors,
UNTIL, monthly and yearly rules, and COUNT with skipping or rejecting
policies still use the general scan.

## Phase 7.2 cron and sets

[Timings](../design/results/phase72-time.csv) and
[allocations](../design/results/phase72-mem.csv) on the Phase 6.5 host.
All cron and set queries below allocate nothing. Parsing allocates the
retained source text.

| Query | Median | p99 | Allocations |
|---|---:|---:|---:|
| Parse Vixie `*/15 9-17 * * mon-fri` | 215 ns | 254 ns | 3 |
| UTC minutely | 88 ns | 108 ns | 0 |
| New York daily, Vixie default policy | 209 ns | 229 ns | 0 |
| New York minutely at spring change | 3.53 µs | 4.65 µs | 0 |
| Quartz `LW`, 30 days ahead | 1.44 µs | 1.74 µs | 0 |
| Sparse `0 0 29 2 *` from 2097 to 2104 | 13.7 µs | 29.2 µs | 0 |
| Daily RRULE minus a cron exclusion | 204 ns | 233 ns | 0 |

A cron search tests each day against the day fields and then searches the
clock fields within a matching day, so its cost grows with the number of
days and labels inspected rather than with elapsed seconds. Near the
cursor it uses the same zone probe as Phase 6.5. When that probe finds a
constant offset or one isolated change, it classifies labels by
arithmetic and narrows the searched labels to the offsets actually in
force. Without that narrowing, the IANA adapter's conservative bound of
one day made the spring minutely query inspect about 1,440 labels
(366 µs). It now inspects the 60 labels in the gap and the first label
after it.

### Previous occurrence

[Timings](../design/results/cron-previous-time.csv) and
[allocations](../design/results/cron-previous-mem.csv) of
`CronPlan::previous` on Linux x86-64, Intel Xeon at 2.10 GHz, four CPUs,
rustc 1.100.1, optimized bench profile, from `mise run bench-time` and
`mise run bench`. The `next` rows search the same expressions forward in the
same run.

| Query | Median | p99 | Median of `next` | Allocations |
|---|---:|---:|---:|---:|
| UTC minutely | 150 ns | 190 ns | 147 ns | 0 |
| New York daily, Vixie default policy | 560 ns | 745 ns | 468 ns | 0 |
| New York minutely at the spring change | 5.05 µs | 7.39 µs | 6.75 µs | 0 |
| Quartz `LW`, a month away | 2.34 µs | 3.34 µs | 2.43 µs | 0 |
| Sparse `0 0 29 2 *`, across 2100 | 20.9 µs | 41.7 µs | 23.9 µs | 0 |

The benchmark asserts the answers and that no row allocates. The VM is shared
and noisy: this is the fastest of three runs, and the others read up to two
thirds higher. Read the table as `previous` costing about what `next` costs, and
record it again on an idle host before using it as a baseline. Three runs
each of this tree and of the one before it show no change in `next` beyond
that noise.

## Temporal specs

[Timings](../design/results/temporal-time.csv) and
[allocations](../design/results/temporal-mem.csv) on Linux x86-64, Intel
Xeon at 2.30 GHz, four CPUs, rustc 1.97.0, optimized bench profile. The
machine was a shared VM, so record these again on an idle host before
using them as a baseline. The timing file is the run with the lowest
temporal medians of five. The cron rows were measured in the same run
and the clock row was 29 ns.

| Query | Median | p99 | Allocations |
|---|---:|---:|---:|
| UTC minutely | 98 ns | 118 ns | 0 |
| New York daily 09:00 | 221 ns | 240 ns | 0 |
| New York minutely at the March 2025 spring change | 3.73 µs | 3.95 µs | 0 |
| Hourly interval with a phase | 39 ns | 41 ns | 0 |
| Two New York calendars and an interval | 417 ns | 445 ns | 0 |
| New York weekday 09:00, first candidate excluded | 875 ns | 918 ns | 0 |
| 29 February, from 2049 to 2052 | 6.43 µs | 11.1 µs | 0 |
| `matches` on a New York occurrence | 214 ns | 229 ns | 0 |
| `between`, every 15 minutes over a New York day, 96 hits | 7.21 µs | 11.8 µs | 25 |
| `compile_in` | 34 ns | 35 ns | 0 |

A spec query makes one member query for each calendar, interval and
exclusion that it consults. `next` consults every inclusion, then the
exclusions of the earliest candidate, and starts again if one removes it.
So the union costs about two calendar queries, and the excluded row makes
four: inclusion and exclusion, twice. UTC minutely takes 98 ns against 88 ns
for cron, New York daily 221 ns against 209 ns and the spring change 3.73 µs
against 3.53 µs for the 2050 cron fixture. The excluded row is about four
times `set_next_excluded` at 201 ns, which is a different workload: a UTC
RRULE with a cron exclusion that does not remove the candidate. The sparse
row is not comparable with the cron row of 13.4 µs, which searches from 2097
to 2104. An interval is direct arithmetic. `matches` and `compile_in` have
no cron row.

`between` takes a page from each inclusion per pass, merges the pages and
drops excluded instants, so the 96-hit page costs about 75 ns per hit. Its
row was recorded in a later run than the others, after paging changed from
one search per hit, which took 19.4 µs. That run used rustc 1.100.1, and
New York daily read 224 ns in it. The 25 allocations are the member page, the merge buffer and the
result vector, which retains 1,024 bytes.

### Cron strings

[Timings](../design/results/temporal-cron-time.csv) and
[allocations](../design/results/temporal-cron-mem.csv) on Linux x86-64,
Intel Xeon at 2.10 GHz, four CPUs, rustc 1.100.1, optimized bench profile,
from `mise run bench-time` and `mise run bench`. This is a different VM and
compiler than the section above, so the files repeat the calendar rows
from the same run for comparison. Nothing else was running, but the VM is
shared and was noisy: of ten runs, three agreed to within 3% on every
cron-string median and the timing file is one of those. The other seven
read higher, by up to 80% on a row. Record again on an idle host before
using these as a baseline.

| Query | Median | p99 | Allocations | Calendar row, same run |
|---|---:|---:|---:|---:|
| `* * * * *` in UTC | 125 ns | 148 ns | 0 | 128 ns |
| `CRON_TZ=America/New_York 0 9 * * *` | 277 ns | 329 ns | 0 | 277 ns |
| `0 0 13 * fri`, from January to May 2050 | 6.82 µs | 12.2 µs | 0 | |
| `@every 90m` | 47 ns | 50 ns | 0 | 47 ns |
| `0 9 * * mon-fri`, a calendar and an exclusion that removes the first candidate | 1.70 µs | 2.33 µs | 0 | |
| `matches` on a New York occurrence | 260 ns | 275 ns | 0 | 264 ns |
| `CronString::parse` with a prefix and a comment | 229 ns | 257 ns | 1 | |
| `compile_in` with a prefix | 42 ns | 57 ns | 0, now 2 | 39 ns |

A cron string is searched by the same field search as a calendar, so the
minutely, daily, `@every` and `matches` rows cost what the calendar and
interval rows cost. Compiling adds the comparison of the zone name with
the prefix. Friday the 13th searches 132 days ahead, about 50 ns for
each day of the distance. The mixed row makes the cron and calendar
queries, an exclusion test that removes the first candidate, and the
queries again. Parsing makes one allocation of 51 bytes, the copy of the
text, against three for `cron_parse_vixie`.

The timings and both files predate plans that own their data. `compile_in`
then stored references. It now copies the fields, in two allocations of 440
bytes that keep 88. The queries still allocate nothing. The `compile_in`
timings have not been recorded again.

## Windows of sub-daily rules

Before and after [the seek by the offsets near the
window](verification.md#offsets-near-a-window), on Linux x86-64, Intel Xeon at
2.10 GHz, four CPUs, rustc 1.100.1. The machine was a shared VM with nothing
else of ours running. The two binaries ran in turn, 15 times each, with the
same benchmark. Each figure is the least of the 15 medians, and each column
of the files the least of its 15 values:
[timings before](../design/results/window-seek-base.csv) and
[after](../design/results/window-seek-time.csv),
[allocations before](../design/results/window-seek-base-mem.csv) and
[after](../design/results/window-seek-mem.csv).

| New York | Row | Before | After |
|---|---|---:|---:|
| Minutely, `between` | `between_ny_minutely` | 234 µs | 0.54 µs |
| The same at the spring change | `between_ny_minutely_spring` | 249 µs | 12.1 µs |
| The same with BYDAY | `between_ny_minutely_byday` | 404 µs | 0.85 µs |
| Hourly, `between` | `between_ny_hourly` | 4.18 µs | 0.54 µs |
| Minutely, `resume` | `resume_ny_minutely` | 233 µs | 0.62 µs |
| Minutely, `matches` | `matches_ny_minutely` | 232 µs | 0.32 µs |
| Minutely with BYDAY, `next` | `next_ny_minutely_byday` | 404 µs | 0.64 µs |
| The same at the spring change | `next_ny_minutely_byday_spring` | 526 µs | 11.2 µs |
| The same with days to the next hit | `next_ny_minutely_byday_far` | 896 µs | 749 µs |
| Counted with EXDATE, `next` | `count_ny_minutely_exdate_next` | 231 µs | 0.49 µs |
| Counted with EXDATE, `between` | `count_ny_minutely_exdate_between` | 235 µs | 1.16 µs |

Near a change the scan still walks the hour on either side of it. `next` with
BYDAY rejects every minute until the next listed day. To skip whole days needs
a separate design.

The other rows are within 3%, except `resume_8`, `direct_one` and `abi_one`. For
these the binary before had a single faster run, at 228, 63 and 64 ns. The
middle of its 15 medians is 276, 75 and 75 ns, against 247, 76 and 77 ns after.

## Overlap query

[Timings](../design/results/spans-time.csv) and
[allocations](../design/results/spans-mem.csv) of [the overlap
query](engine.md#occurrences-that-overlap-a-window) and `end_of` on Linux
x86-64, Intel Xeon at 2.10 GHz, four CPUs, rustc 1.100.1, optimized bench
profile, from `mise run bench-time` and `mise run bench`. The VM is shared and
was noisy: the timing file is the fastest of five runs, and in the others some
`spans_` medians are up to three times as high. Record again on an idle host
before using these as a baseline.

| Query | Median | p99 | Allocations |
|---|---:|---:|---:|
| `end_of` of a UTC daily event of an hour | 73 ns | 117 ns | 0 |
| `end_of` of a New York daily event of a day | 366 ns | 583 ns | 0 |
| Hourly event of 3 h 30 min, an hour's window, 4 items | 190 ns | 425 ns | 2 |
| The second page of two of the same | 130 ns | 286 ns | 2 |
| New York overnight event of ten hours, daily, 1 item | 254 ns | 477 ns | 2 |
| New York every minute, lasting a day, a page of 2 | 11.8 µs | 23.6 µs | 2 |
| Daily event that lasts sixty years, a page of 2 | 154 ns | 348 ns | 2 |
| `30 9 * * *` in New York, lasting a day, 2 items | 610 ns | 924 ns | 2 |
| Temporal calendar at 09:00 in New York, lasting a day, 2 items | 617 ns | 936 ns | 2 |
| Daily event of an hour minus a cron exclusion, as a set, 2 items | 521 ns | 934 ns | 7 |

The benchmark asserts every answer, and that `end_of` allocates nothing. A
page allocates its items and the starts that wait for their end. The seek is
not proportional to the length: the event of sixty years finds its first item
as quickly as a short one. A length with days on a frequent rule is different.
The search begins V before the least start in progress, which in New York is an
hour, so the row of every minute computes 60 ends that it rejects before its
two items and the lookahead. That is the r of [the bound on
work](engine.md#search-and-work).

## Batches

[Timings](../design/results/batch-time.csv) and
[memory](../design/results/batch-mem.csv) of the [host API's batch
calls](host.md#batches) on Linux x86-64, Intel Xeon at 2.10 GHz, four CPUs,
rustc 1.100.1, optimized bench profile. The machine was a shared VM with
nothing else of ours running. Each mix and mode ran in its own process on one
thread. Run one with

```sh
OCCURA_MIX=calendar OCCURA_MODE=stream cargo bench --locked --manifest-path design/Cargo.toml --bench batch
```

The [driver](../design/batch.rs) has seven mixes. The first six have one
million rows. The cursor is in January 2027, or for `change`, `costly` and
`minutely` one hour before the spring change of New York that year.

| Mix | Rows |
|---|---|
| `distinct` | Those of the [million schedules](#one-million-independent-schedules): daily, counted weekly, New York minutely and daily |
| `change` | The same at the change |
| `zones` | The same over eight zones |
| `repeated` | The same with 1,000 distinct rows |
| `calendar` | Ten per calendar over eight zones: weekly and monthly meetings, one yearly date, an UNTIL and a cron job. The meetings repeat between calendars |
| `costly` | New York monthly, yearly, daily with UNTIL and hourly with BYDAY, 86,400 distinct rows |
| `minutely` | 10,000 distinct New York minutely rules with BYDAY |

Kept rows were opened once. `next` is the median of five calls kept and the
range of two streamed. The other calls ran once. `due` covers one day with at
most two items per row.

| Mix | Open | `next`, kept | `next`, streamed | `due`, kept | `due`, streamed |
|---|---:|---:|---:|---:|---:|
| `distinct` | 1.16 s | 0.18 s | 1.04–1.07 s | 0.35 s | 1.25 s |
| `change` | 1.13 s | 0.24 s | 1.16–1.17 s | 1.74 s | 2.80 s |
| `zones` | 1.14 s | 0.17 s | 1.04–1.07 s | 0.32 s | 1.23 s |
| `repeated` | 0.65 s | 0.06 s | 0.45 s | 0.13 s | 0.55 s |
| `calendar` | 2.68 s | 3.78 s | 6.28–6.47 s | 1.96 s | 4.41 s |
| `costly` | 1.17 s | 1.03 s | 17.4–17.5 s | 0.63 s | 12.2 s |
| `minutely`, 10,000 rows | 0.01 s | 0.98 s | 0.98 s | 1.01 s | 1.01 s |

`due` before and after [the seek for windows](#windows-of-sub-daily-rules), on
this machine and with [equal
checksums](../design/results/window-seek-batch-base.csv):

| Mix | Kept, before | After | Streamed, before | After |
|---|---:|---:|---:|---:|
| `distinct` | 61.1 s | 0.35 s | 63.0 s | 1.25 s |
| `change` | 68.3 s | 1.74 s | 70.5 s | 2.80 s |
| `zones` | 46.1 s | 0.32 s | 47.1 s | 1.23 s |
| `repeated` | 0.20 s | 0.13 s | 15.6 s | 0.55 s |
| `calendar` | 1.95 s | 1.96 s | 4.42 s | 4.41 s |
| `costly` | 0.78 s | 0.63 s | 14.4 s | 12.2 s |
| `minutely` | 5.20 s | 1.01 s | 5.19 s | 1.01 s |

| Mix | Growth of peak memory, kept | Streamed |
|---|---:|---:|
| `distinct` | 740 MiB, 776 bytes per row | 3.2 MiB |
| `repeated` | 43 MiB | 1.0 MiB |
| `calendar` | 116 MiB | 1.3 MiB |
| `costly` | 110 MiB | 3.5 MiB |

Growth is over the resident size with every input and output slice in place.

* **Compiling.** A batch keeps plans, so no call compiles. Compiling and
  dropping a parsed fragment took 0.11 µs per row for `distinct` and up to
  0.20 µs for `costly`. Opening, which also parses, takes 1.1 to 2.7 µs.
  A streamed call pays for opening every time. Opening each row alone and
  asking once, over 100,000 rows of `distinct`, took 3.8 µs per row, as each
  handle also loads its own zone.
* **Shared zones.** A loop over 100,000 separately opened handles took 0.45 µs
  per row against 0.18 µs in the kept batch. Sizes and layouts differ as well,
  so this is not the cost of a zone alone.
* **Repeated rows.** Sharing pays most for costly shapes. A kept batch answers
  the 86,400 distinct rows of `costly` once, at about 12 µs each. Streaming
  rarely finds equal rows within a chunk there and is about
  seventeen times slower. With plain rules it is `open` that sharing saves.
* **`earliest` and `least`.** Mostly within the noise of `next`: 0.17 to
  0.24 s for the three plain mixes.
* **General scan.** `next` takes about 100 µs for a minutely rule with BYDAY an
  hour before the change, a Sunday, against 0.2 µs for the plain shapes. It
  took about 520 µs before the seek for windows. What is left is the walk to
  the next listed day.
* **Windows.** `due` for the 250,000 minutely rows of `distinct` took most of
  its 61 s, about 240 µs a row to return two items. The whole mix now takes
  0.35 µs a row. At the change it takes 1.7 µs a row, as the scan walks the
  hour on either side.

## Python package

[Single calls](../bindings/python/results/single.csv),
[loops](../bindings/python/results/loop.csv) and
[batches](../bindings/python/results/batch.csv) of [the Python
package](../bindings/python/README.md) on Linux x86-64, Intel Xeon at 2.10 GHz,
four CPUs, CPython 3.14.6, rustc 1.100.1, release profile. The machine was a
shared VM with nothing else of ours running. Run `mise run python-bench` for
all three. The [driver](../bindings/python/bench.py) uses one process at a time
and checks every answer of a peer against the expected one.

`next` of one open schedule. The daily rule is that of the [external
comparison](#external-daily-next-comparison): sixty years after its start. The
cron schedule is `30 9 * * 1-5`. Occura and croniter have 2,001 calls, dateutil
has 101 and no cache.

| Query, median | UTC | New York |
|---|---:|---:|
| Daily rule, Occura with ints | 0.20 µs | 0.37 µs |
| Daily rule, Occura with `datetime` | 1.31 µs | 1.47 µs |
| Daily rule, python-dateutil 4.0.0 | 51.4 ms | 64.1 ms |
| Cron, Occura with `datetime` | 2.79 µs | 3.22 µs |
| Cron, croniter 8.0.1 | 33.4 µs | 33.0 µs |
| Cron with opening, Occura | 4.22 µs | 16.3 µs |
| Cron with opening, croniter | 55.2 µs | 54.5 µs |

A `datetime` costs about 1.1 µs, more than the query of a plain rule. Dateutil
walks from the start of the rule, so its time depends on the distance. Opening
in New York loads the zone every time.

One million rows of text, asked once with `Rows` or five times with a `Batch`.
`rrule` is the mix `distinct` of [the host's batches](#batches). `cron` has
40,320 distinct New York schedules. Times of `next` are the median and the
range of five calls. The driver compares every 97th row with the single call.

| Mix | Source | 1 thread | 2 threads | 4 threads | Growth of peak memory |
|---|---|---:|---:|---:|---:|
| `rrule` | `Rows` | 1.71 s (1.47–2.17) | 0.89 s (0.81–1.02) | 0.58 s (0.54–0.65) | 147–158 MiB |
| `rrule` | `Batch` | 0.30 s (0.22–0.35) | 0.15 s (0.14–0.15) | 0.08 s (0.08–0.09) | 814 MiB |
| `cron` | `Rows` | 3.40 s (3.35–3.57) | 1.44 s (1.17–1.60) | 0.77 s (0.69–0.95) | 142–144 MiB |
| `cron` | `Batch` | 1.88 s (1.51–2.40) | 0.91 s (0.84–1.25) | 0.42 s (0.40–0.48) | 77 MiB |

Opening the `Batch` took 1.6 to 2.6 s for `rrule` and 0.6 to 0.9 s for `cron`,
on one thread. Growth is over the resident size with the lists of text in
place. For `Rows` it is mostly the five columns that the host reads, 80 bytes
per row, and the results, 16 bytes per row held twice while they are copied.
The runs vary by up to a third, so do not read more than that into a
difference. `cron` on one thread is slower than twice the time of two threads,
which is not explained.

A loop that opens and asks each row alone, on one thread:

| Rows | Occura, a loop | Peer, a loop |
|---|---:|---:|
| UTC daily rules of `rrule`, 37 years after their start | 1.15 µs per row | python-dateutil: 48.0 ms per row, 200 rows |
| `cron` | 15.1 µs per row | croniter: 55.0 µs per row, 20,000 rows |

A batch of `cron` takes 3.4 µs per row on one thread and 0.8 µs on four. It
loads the zone once for a block and makes no object for a row.

## WebAssembly in Node

`mise run wasm-bench` times the [module](wasm.md) through its TypeScript
wrapper on Linux x86-64, Intel Xeon at 2.10 GHz, a shared VM with four CPUs
and nothing else of ours running, Node 24.22.3 and rustc 1.100.1, on one
thread. Each row of the [driver](../bindings/wasm/js/bench.mjs) is the median
of 21 samples of at least 20 ms, after a warmup, with the range of the
samples. Times include the wrapper's checks and, for pages and batches, the
copies into and out of the module.

| One schedule | `next` | `matches` | `between`, 8 items | Open and close |
|---|---:|---:|---:|---:|
| UTC daily RRULE | 134 ns (133–172) | 97 ns (96–105) | 613 ns (607–691) | 1.5 µs |
| New York daily RRULE | 270 ns (253–278) | 335 ns (328–344) | 1.7 µs | 9.9 µs |
| New York weekday cron | 490 ns (485–540) | 343 ns (342–344) | 4.1 µs | 8.5 µs |

A batch of 10,000 different rows, a third of each shape, takes per row:

| Call | Per row | Whole call |
|---|---:|---:|
| `next`, plans kept | 379 ns (345–396) | 3.8 ms |
| `next`, opened again by each call | 1,489 ns (1,474–1,503) | 14.9 ms |
| `due` in one day, plans kept | 417 ns (407–440) | 4.2 ms |
| Open and close | 1,642 ns (1,576–1,875) | 16.4 ms |
| `next` of 10,000 open schedules in a loop | 1,092 ns (1,065–1,203) | 10.9 ms |

The times are of a build before the last changes to the binding. The kept batch
`next` of both builds, run in turn, was equal within 1%.

The module has 606,938 bytes, or 212,139 after Node's `gzipSync` at level 9.
In an earlier build, an `opt-level` of `s` saved 5% of the latter and made
these calls 1.2 to 2.3 times as slow.

## Series

The `series_` rows of [the workloads](../design/performance.rs) ask a daily event of an
hour in New York, 60 years after its start, and a daily event in UTC with as many
overrides as a series can have. [Timings](../design/results/series-time.csv) and
[allocations](../design/results/series-mem.csv) on Linux x86-64, Intel Xeon at 2.10 GHz,
a shared VM with four CPUs, rustc 1.101.0, optimized bench profile. The timings are the
fastest of five runs, and in the others a median is up to 1.8 times as high.

| Row | What it does | p50 | Allocations |
|---|---|---:|---:|
| `series_build` | Builds the series with one moved and one cancelled instance | 2.0 µs | 30 |
| `series_next_plain` | `next` without overrides | 0.40 µs | 0, asserted |
| `series_next_moved` | `next`, which finds the moved instance | 0.70 µs | 2 |
| `series_next_range` | `next` under a range that moves and shortens each instance | 0.92 µs | 6 |
| `series_matches_moved` | `matches` at the start that the moved instance had | 0.51 µs | 2 |
| `series_overlapping_moved` | Three items over four days, with both overrides | 1.0 µs | 3 |
| `series_overlapping_range` | The same with the range as well | 1.6 µs | 6 |
| `series_next_65536` | `next` with every second day moved, 65,536 times | 1.2 µs | 5 |
| `series_next_65536_ranges` | The same with 65,536 ranges | 0.62 ms | 4 |

Only a series without overrides answers without an allocation. The last row is slow
because [every query examines every range](engine.md#work-on-a-series).

A series without ranges also reads each replaced instance up to the first one that is
not replaced, although an override may start before it. If the next 10 instances are all
replaced, `next` spends 21 units, for 365 it spends 731 and about 0.1 ms.

## Calendar files

The `ical_` rows of [the workloads](../design/performance.rs) read one file of
29 lines that was written for them: a weekly meeting with an excluded date and
a daily one with a moved instance. The zone is loaded before the rows.
[Timings](../design/results/ical-time.csv) and
[allocations](../design/results/ical-mem.csv) on Linux x86-64, Intel Xeon at
2.10 GHz, a shared VM with four CPUs, rustc 1.101.0, optimized bench profile.
The timings are of the reader before RANGE=THISANDFUTURE was added
([#198](https://github.com/chaptersix/occura/issues/198)), and the allocations
of the reader with it.

| Row | What it does | p50 | Allocations |
|---|---|---:|---:|
| `ical_read` | `Stream::read` of the file | 3.0 µs | 26 |
| `ical_compile` | `Event::compile` of the weekly event | 2.4 µs | 34 |
| `ical_next` | `next` of that series | 0.33 µs | 0, asserted |
| `ical_compile_override` | `Event::compile` of the daily event and its override | 7.6 µs | 101 |
| `ical_next_override` | `next` of that series | 0.36 µs | 2, 200 bytes |

A series without an override answers `next` as its plan does, so nothing is
allocated. One with an override collects its answer.

### Sweep of the corpora

[ical_sweep.rs](../design/ical_sweep.rs) reads every file of a corpus, compiles
every event and pins the class of each result: a series, the error, or a fault
of the whole stream. It also asserts the reader's bound of four octets examined
for each octet of input. Compiling has a bound of its own, which the sweep does
not check, since its counter is not visible outside the reader. TZIDs are those
of the bundled data, floating times and dates are read in UTC, and no VTIMEZONE
is used. No instant is compared, so a series with wrong items passes.

The vendored files run in `mise run sweeps`. In CI that adds about 3 seconds to
the `sweep-fixed` job, nearly all of it to build the target.

`mise run corpora` fetches calendar files under LGPL or MPL, at pinned commits,
into `design/target/corpora`, which git ignores, and runs the same steps on
them. It is not part of `mise run verify`. **Nothing from these files is
committed**, and the test prints and pins counts and classes only.

| Folder | Source | Licence | Files read |
|---|---|---|---:|
| `icaljs` | `samples` and `test/parser` of kewisch/ical.js | MPL-2.0 | 49 |
| `libical` | `test-data` and `zoneinfo` of libical/libical | LGPL-2.1 or MPL-2.0; `zoneinfo` CC0-1.0 | 1,825 |
| `recurring` | `recurring_ical_events/test/calendars` of niccokunzmann/python-recurring-ical-events | LGPL-3.0 | 106 |

Not fetched, of the sources that [the plan](../design/calendar.md#public-corpora)
names: the `test_recur.js` of Thunderbird, whose calendars are strings in a
script, and the rule and RSCALE vectors of libical, which are not calendar
files.
