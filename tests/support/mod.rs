//! Assertions for the work budget. The documents promise an upper bound and
//! that larger budgets keep an answer. They promise no failure threshold, so a
//! test must not require `BudgetExceeded` one unit below a known cost.
#![allow(unused_macros)]

/// The outcome is the expected one. Without enough work for it to be certain
/// it may also be `BudgetExceeded`, but nothing else.
macro_rules! assert_outcome {
    ($got:expr, $expected:expr, enough: $enough:expr $(,)?) => {
        assert_outcome!($got, $expected, enough: $enough, "")
    };
    ($got:expr, $expected:expr, enough: $enough:expr, $($case:tt)+) => {{
        let (got, enough) = ($got, $enough);
        if enough || got != Err(occura::recurrence::Error::BudgetExceeded) {
            assert_eq!(got, $expected, $($case)+);
        }
    }};
}

/// A call with less work gives the outcome of the call with more, or
/// `BudgetExceeded`.
macro_rules! assert_kept {
    ($less:expr, $more:expr $(, $($case:tt)*)?) => {{
        let more = $more;
        assert_ne!(more, Err(occura::recurrence::Error::BudgetExceeded));
        assert_outcome!($less, more, enough: false $(, $($case)*)?);
    }};
}

/// Two plans of one set give the same outcome wherever both answer, and the
/// one with the shortcut needs at most one unit more than the other.
#[allow(dead_code)]
#[track_caller]
pub fn assert_agree<T: PartialEq + std::fmt::Debug>(
    budgets: impl IntoIterator<Item = usize>,
    case: &str,
    fast: impl Fn(usize) -> Result<T, occura::recurrence::Error>,
    slow: impl Fn(usize) -> Result<T, occura::recurrence::Error>,
) {
    let full = slow(1_000_000);
    assert_eq!(fast(1_000_000), full, "{case}");
    for work in budgets {
        let scan = slow(work);
        let answered = scan != Err(occura::recurrence::Error::BudgetExceeded);
        assert_outcome!(scan, full, enough: false, "{case} work={work}");
        assert_outcome!(fast(work), full, enough: false, "{case} work={work}");
        assert_outcome!(fast(work + 1), full, enough: answered, "{case} work={work}");
    }
}
