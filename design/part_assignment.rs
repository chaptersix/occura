//! Extracted parse_for step. Treat moved collections and source as opaque identities.
#![allow(dead_code)]
mod rule {
    include!("reason.rs");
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
    type Selector<T> = Vec<T>;
    include!("assign.rs");
    // Successful decoder stubs encode their arguments in the returned payload.
    #[derive(Clone, Copy, PartialEq)]
    enum Error {
        Invalid(Reason),
        Unsupported(Reason),
    }
    fn positive(_: &str) -> Result<u32, Error> {
        Ok(7)
    }
    impl Until {
        fn parse(_: &str) -> Result<Self, Error> {
            Ok(Self::Date(8))
        }
    }
    fn number(_: &str, cap: i8, signed: bool) -> Result<i8, Error> {
        Ok(if signed { -cap } else { cap })
    }
    fn clock(_: &str, cap: u8, leap: bool) -> Result<u8, Error> {
        Ok(cap | ((leap as u8) << 7))
    }
    fn ordinal(_: &str) -> Result<i16, Error> {
        Ok(366)
    }
    fn weekday(_: &str) -> Result<(i8, i8), Error> {
        Ok((0, 4))
    }
    trait Code {
        fn code(self) -> u64;
    }
    impl Code for i8 {
        fn code(self) -> u64 {
            self as u64
        }
    }
    impl Code for u8 {
        fn code(self) -> u64 {
            self as u64
        }
    }
    impl Code for i16 {
        fn code(self) -> u64 {
            self as u64
        }
    }
    impl Code for (i8, i8) {
        fn code(self) -> u64 {
            self.1 as u64
        }
    }
    fn singleton<T>(identity: u64) -> Vec<T> {
        Vec {
            identity,
            ..Vec::new()
        }
    }
    fn list<T: Code>(v: &str, parse: impl Fn(&str) -> Result<T, Error>) -> Result<Vec<T>, Error> {
        Ok(singleton(parse(v)?.code()))
    }

    fn check_dispatch() {
        let value = match kani::any::<u8>() {
            0 => "SECONDLY",
            1 => "MINUTELY",
            2 => "HOURLY",
            3 => "DAILY",
            4 => "WEEKLY",
            5 => "MONTHLY",
            6 => "YEARLY",
            7 => "MO",
            8 => "1",
            _ => "1MO",
        };
        let date: bool = kani::any();
        let (name, requested) = match kani::any::<u8>() {
            0 => (
                "FREQ",
                match value.as_bytes() {
                    b"SECONDLY" => Ok(Part::Frequency(Freq::Secondly)),
                    b"MINUTELY" => Ok(Part::Frequency(Freq::Minutely)),
                    b"HOURLY" => Ok(Part::Frequency(Freq::Hourly)),
                    b"DAILY" => Ok(Part::Frequency(Freq::Daily)),
                    b"WEEKLY" => Ok(Part::Frequency(Freq::Weekly)),
                    b"MONTHLY" => Ok(Part::Frequency(Freq::Monthly)),
                    b"YEARLY" => Ok(Part::Frequency(Freq::Yearly)),
                    _ => Err(Error::Invalid(Reason::Frequency)),
                },
            ),
            1 => ("COUNT", Ok(Part::Count(7))),
            2 => ("INTERVAL", Ok(Part::Interval(7))),
            3 => ("UNTIL", Ok(Part::Until(Until::Date(8)))),
            4 => ("BYDAY", Ok(Part::Weekdays(singleton(4)))),
            5 => (
                "BYSECOND",
                Ok(Part::Seconds(singleton(if date { 188 } else { 60 }))),
            ),
            6 => ("BYMINUTE", Ok(Part::Minutes(singleton(59)))),
            7 => ("BYHOUR", Ok(Part::Hours(singleton(23)))),
            8 => ("BYMONTH", Ok(Part::Months(singleton(12)))),
            9 => ("BYMONTHDAY", Ok(Part::MonthDays(singleton((-31i8) as u64)))),
            10 => ("BYWEEKNO", Ok(Part::Weeks(singleton((-53i8) as u64)))),
            11 => ("BYYEARDAY", Ok(Part::YearDays(singleton(366)))),
            12 => ("BYSETPOS", Ok(Part::Positions(singleton(366)))),
            13 => (
                "WKST",
                if value == "MO" {
                    Ok(Part::WeekStart(4))
                } else {
                    Err(Error::Invalid(Reason::WeekStart))
                },
            ),
            _ => ("UNKNOWN", Err(Error::Unsupported(Reason::RulePart))),
        };
        let decoded = dispatch(name, value, date);
        assert!(decoded == requested);
        kani::cover!(
            date && matches!(decoded, Ok(Part::Seconds(_))),
            "date seconds"
        );
        kani::cover!(
            matches!(decoded, Ok(Part::WeekStart(_))),
            "two-byte week start"
        );
        kani::cover!(matches!(decoded, Ok(Part::Frequency(_))), "valid frequency");
    }

    #[kani::proof]
    #[kani::unwind(20)]
    fn part_assignment() {
        check_dispatch();
        let parts: [Part; 14] = kani::any();
        let len = kani::any::<usize>();
        kani::assume(len <= 14);
        let selected = frequency(&parts[..len]);
        let mut expected_frequency = Err(Error::Invalid(Reason::MissingFrequency));
        let mut first = None;
        for i in (0..14).rev() {
            if i >= len {
                continue;
            }
            if let Part::Frequency(f) = parts[i] {
                expected_frequency = Ok(f);
                first = Some(i);
            }
        }
        assert!(selected == expected_frequency);
        kani::cover!(first == Some(13), "frequency last");
        kani::cover!(len == 13 && selected.is_err(), "missing frequency");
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
