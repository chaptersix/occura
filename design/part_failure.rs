//! Probe the value slice seen at each failing decoder boundary.
#![feature(ascii_char)]
#![allow(dead_code)]
mod rule {
    include!("reason.rs");
    type Instant = i64;
    type String = u64;
    #[derive(Clone, Copy, PartialEq, kani::Arbitrary)]
    struct Vec<T>(core::marker::PhantomData<T>);
    impl<T> Vec<T> {
        fn new() -> Self {
            Self(core::marker::PhantomData)
        }
    }
    type Selector<T> = Vec<T>;
    include!("assign.rs");

    #[derive(PartialEq)]
    enum Error {
        Invalid(Reason),
        Unsupported(Reason),
        Decoder(u8, *const u8, usize),
    }
    fn failure(code: u8, value: &str) -> Error {
        Error::Decoder(code, value.as_ptr(), value.len())
    }
    fn positive(v: &str) -> Result<u32, Error> {
        Err(failure(1, v))
    }
    impl Until {
        fn parse(v: &str) -> Result<Self, Error> {
            Err(failure(2, v))
        }
    }
    fn weekday(v: &str) -> Result<(i8, i8), Error> {
        Err(failure(3, v))
    }
    fn number(_: &str, _: i8, _: bool) -> Result<i8, Error> {
        unreachable!()
    }
    fn ordinal(_: &str) -> Result<i16, Error> {
        unreachable!()
    }
    fn clock(_: &str, _: u8, _: bool) -> Result<u8, Error> {
        unreachable!()
    }
    fn list<T>(v: &str, _: impl Fn(&str) -> Result<T, Error>) -> Result<Vec<T>, Error> {
        Err(failure(4, v))
    }

    #[kani::proof]
    #[kani::unwind(20)]
    fn part_failure() {
        let bytes: [u8; 16] = kani::any();
        let ascii = bytes.map(|b| {
            kani::assume(b < 128);
            core::ascii::Char::from_u8(b).unwrap()
        });
        let n = usize::from(kani::any::<u8>());
        kani::assume((1..=16).contains(&n));
        let value = ascii[..n].as_str();
        let date = kani::any();
        let (name, code) = match kani::any::<u8>() {
            0 => ("INTERVAL", 1),
            1 => ("COUNT", 1),
            2 => ("UNTIL", 2),
            3 => ("WKST", 3),
            4 => ("BYMONTH", 4),
            5 => ("BYMONTHDAY", 4),
            6 => ("BYDAY", 4),
            7 => ("BYHOUR", 4),
            8 => ("BYMINUTE", 4),
            9 => ("BYSECOND", 4),
            10 => ("BYWEEKNO", 4),
            11 => ("BYYEARDAY", 4),
            _ => ("BYSETPOS", 4),
        };
        let actual = dispatch(name, value, date).err();
        let expected = if code == 3 && n != 2 {
            Error::Invalid(Reason::WeekStart)
        } else {
            failure(code, value)
        };
        assert!(actual == Some(expected));
        kani::cover!(code == 3 && n == 2, "weekday decoder failure");
        kani::cover!(code == 4 && n == 16 && date, "full list failure");
        kani::cover!(code == 2 && n == 16, "UTC length failure");
    }
}
