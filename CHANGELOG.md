# Changelog

## Unreleased

### Observable behaviour changes

List here any change to results, errors, defaults or the work budget at
which a query returns `BudgetExceeded`.

- The new default feature `recurrence` requires an allocator. Use
  `default-features = false` to keep the allocation-free calendar API of
  0.1.0-alpha.1. The results of that API are unchanged.

### Added

- Experimental RFC 5545 recurrence queries with work budgets, explicit
  gap and overlap policies and caller-supplied zones (#1).
- Shortcuts for distant and counted recurrence queries, intended to keep
  the same results and work debits (#2, #15, #16).
- Local-time previews, zone snapshot comparison and queries from Rust time
  types (#4).
- Cron profiles for POSIX, Vixie, Quartz, EventBridge and Kubernetes, and
  `RecurrenceSet` for combining RRULE and cron plans (#16).
- Optional `iana` and `std` features.
- A declared minimum supported Rust version of 1.85.

## 0.1.0-alpha.1

- Proleptic Gregorian calendar utilities.
