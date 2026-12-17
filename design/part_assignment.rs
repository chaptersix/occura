//! Extracted parse_for step. Treat moved collections and source as opaque identities.
#![allow(dead_code)]
mod rule {
    type String = u64;
    type Instant = i64;
    #[derive(Clone, Copy, PartialEq, kani::Arbitrary)]
    struct Vec<T> {
        identity: u64,
        element_type: core::marker::PhantomData<T>,
    }
    impl<T> Vec<T> {
        fn new() -> Self {
            Self {
                identity: 0,
                element_type: core::marker::PhantomData,
            }
        }
    }
    include!("assign.rs");

    #[kani::proof]
    fn part_assignment() {
        let freq = kani::any();
        let original = kani::any();
        let initial = RRule::initial(original, freq);
        let defaults = RRule {
            original,
            freq,
            interval: 1,
            wkst: 0,
            date_clocks_ignored: false,
            count: None,
            until: None,
            months: Vec::new(),
            days: Vec::new(),
            weekdays: Vec::new(),
            hours: Vec::new(),
            minutes: Vec::new(),
            seconds: Vec::new(),
            year_days: Vec::new(),
            weeks: Vec::new(),
            positions: Vec::new(),
        };
        assert!(initial == defaults);
        let before: RRule = kani::any();
        let part: Part = kani::any();
        // Frequency was selected before the loop. Every other field must
        // equal its payload if present, and retain its old value otherwise.
        use Part::*;
        let expected = RRule {
            interval: if let Interval(v) = part {
                v
            } else {
                before.interval
            },
            count: if let Count(v) = part {
                Some(v)
            } else {
                before.count
            },
            until: if let Until(v) = part {
                Some(v)
            } else {
                before.until
            },
            months: if let Months(v) = part {
                v
            } else {
                before.months
            },
            days: if let MonthDays(v) = part {
                v
            } else {
                before.days
            },
            weekdays: if let Weekdays(v) = part {
                v
            } else {
                before.weekdays
            },
            hours: if let Hours(v) = part { v } else { before.hours },
            minutes: if let Minutes(v) = part {
                v
            } else {
                before.minutes
            },
            seconds: if let Seconds(v) = part {
                v
            } else {
                before.seconds
            },
            year_days: if let YearDays(v) = part {
                v
            } else {
                before.year_days
            },
            weeks: if let Weeks(v) = part { v } else { before.weeks },
            positions: if let Positions(v) = part {
                v
            } else {
                before.positions
            },
            wkst: if let WeekStart(v) = part {
                v
            } else {
                before.wkst
            },
            ..before
        };
        let actual = assign(before, part);
        assert!(actual == expected);
        kani::cover!(actual != before, "replacement changes state");
        kani::cover!(matches!(part, Frequency(_)), "frequency already bound");
    }
}
