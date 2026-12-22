//! Check parse_for from the syntax boundary to the applicability checks.
mod rule {
    include!("reason.rs");
    type Instant = i64;
    type String = u64;
    #[derive(Clone, Copy, PartialEq, kani::Arbitrary)]
    struct Vec<T>(u64, core::marker::PhantomData<T>);
    impl<T> Vec<T> {
        fn new() -> Self {
            Self(0, core::marker::PhantomData)
        }
    }
    #[derive(PartialEq)]
    enum Error {
        Invalid(Reason),
    }
    type Selector<T> = Vec<T>;
    include!("assign.rs");

    // Iteration preserves order and yields owned payloads as in Vec::into_iter.
    struct Parts<'a>(&'a [Part]);
    impl Parts<'_> {
        fn iter(&self) -> core::slice::Iter<'_, Part> {
            self.0.iter()
        }
    }
    impl<'a> IntoIterator for Parts<'a> {
        type Item = Part;
        type IntoIter = core::iter::Copied<core::slice::Iter<'a, Part>>;
        fn into_iter(self) -> Self::IntoIter {
            self.0.iter().copied()
        }
    }

    #[kani::proof]
    #[kani::unwind(17)]
    fn part_assembly() {
        let parts: [Part; 14] = kani::any();
        let n: usize = kani::any();
        kani::assume(n <= parts.len());
        let original = kani::any();
        let actual = RRule::assemble(original, Parts(&parts[..n]));

        // Independent lookup per field. On distinct tags this is the
        // unique supplied value or the default. Also check repeated tags.
        macro_rules! lookup {
            ($variant:ident) => {{
                let mut found = None;
                for i in (0..14).rev() {
                    if i < n && found.is_none() {
                        if let Part::$variant(v) = parts[i] {
                            found = Some(v);
                        }
                    }
                }
                found
            }};
        }
        let mut first = None;
        for i in (0..14).rev() {
            if i < n {
                if let Part::Frequency(f) = parts[i] {
                    first = Some(f);
                }
            }
        }
        let expected = first
            .ok_or(Error::Invalid(Reason::MissingFrequency))
            .map(|freq| RRule {
                original,
                freq,
                date_clocks_ignored: false,
                interval: lookup!(Interval).unwrap_or(1),
                count: lookup!(Count),
                until: lookup!(Until),
                months: lookup!(Months).unwrap_or(Vec::new()),
                days: lookup!(MonthDays).unwrap_or(Vec::new()),
                weekdays: lookup!(Weekdays).unwrap_or(Vec::new()),
                hours: lookup!(Hours).unwrap_or(Vec::new()),
                minutes: lookup!(Minutes).unwrap_or(Vec::new()),
                seconds: lookup!(Seconds).unwrap_or(Vec::new()),
                year_days: lookup!(YearDays).unwrap_or(Vec::new()),
                weeks: lookup!(Weeks).unwrap_or(Vec::new()),
                positions: lookup!(Positions).unwrap_or(Vec::new()),
                wkst: lookup!(WeekStart).unwrap_or(0),
            });
        assert!(actual == expected);
        kani::cover!(n == 14 && actual.is_ok(), "complete prefix");
        kani::cover!(n == 13 && actual.is_err(), "no frequency");
        kani::cover!(n == 1 && actual.is_ok(), "frequency only");
    }
}
