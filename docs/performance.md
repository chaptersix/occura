# Phase 5 performance measurements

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
The current work contract counts even earlier periods that produce no
returned hit. Any shortcut must preserve budget failures at the same
threshold and count excluded dates before removing them.
