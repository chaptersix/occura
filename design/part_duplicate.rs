//! Check syntax's duplicate guard against an explicit mapping to PartScan tags.
#![allow(dead_code)]
mod rule {
    include!("reason.rs");
    type Instant = i64;
    type String = u64;
    #[derive(Clone, Copy, PartialEq, kani::Arbitrary)]
    struct Vec<T>(u64, core::marker::PhantomData<T>);
    #[derive(PartialEq)]
    enum Error {
        Invalid(Reason),
    }
    type Selector<T> = Vec<T>;
    include!("assign.rs");

    fn tag(p: Part) -> u8 {
        match p {
            Part::Frequency(_) => 0,
            Part::Interval(_) => 1,
            Part::Count(_) => 2,
            Part::Until(_) => 3,
            Part::Months(_) => 4,
            Part::MonthDays(_) => 5,
            Part::Weekdays(_) => 6,
            Part::Hours(_) => 7,
            Part::Minutes(_) => 8,
            Part::Seconds(_) => 9,
            Part::YearDays(_) => 10,
            Part::Weeks(_) => 11,
            Part::Positions(_) => 12,
            Part::WeekStart(_) => 13,
        }
    }

    #[kani::proof]
    #[kani::unwind(17)]
    fn part_duplicate() {
        let parts: [Part; 14] = kani::any();
        let n: usize = kani::any();
        kani::assume(n <= 14);
        let p = kani::any();
        let actual = guard(&parts[..n], p);
        let mut seen = 0u16;
        for i in 0..14 {
            if i < n {
                seen |= 1 << tag(parts[i]);
            }
        }
        let repeated = (seen & (1 << tag(p))) != 0;
        let expected = if repeated {
            Err(Error::Invalid(Reason::DuplicateRulePart))
        } else {
            Ok(())
        };
        assert!(actual == expected);
        kani::cover!(n == 0 && actual.is_ok(), "empty prefix");
        kani::cover!(
            n == 14 && actual.is_err() && tag(parts[13]) == tag(p),
            "last slot"
        );
        kani::cover!(
            n == 1 && actual.is_err() && parts[0] != p,
            "different payload"
        );
    }
}
