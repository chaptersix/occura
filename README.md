# Occura

*Time, formally defined.*

Occura provides deterministic Gregorian calendar arithmetic in Rust. This
alpha works without the standard library, allocation or dependencies.

```rust
use occura::{days_in_month, is_leap_year, is_valid_date, CalendarError};

assert!(is_leap_year(2000));
assert_eq!(days_in_month(1900, 2), Ok(28));
assert!(!is_valid_date(2025, 2, 29));
assert!(is_valid_date(2024, 2, 29));
assert_eq!(days_in_month(2024, 13), Err(CalendarError::InvalidMonth(13)));
```

The proleptic Gregorian calendar applies today's leap-year rule even before
1582. Years span the full signed 32-bit range, with year 0 representing
1 BCE and year −1 representing 2 BCE. Months and days start at 1.

## Development status

Version 0.1.0-alpha.1 contains three tested calendar functions. The API may
change. Recurrence rules and timezone resolution are future work. The independent
[Lean model](https://github.com/chaptersix/occura/blob/main/docs/verification.md)
checks selected mathematical properties. Rust correspondence remains open.
See the [mathematical model and roadmap](https://github.com/chaptersix/occura/blob/main/docs/specification.md).

Run `cargo test` to check the examples and calendar invariants.

Licensed under Apache-2.0.
