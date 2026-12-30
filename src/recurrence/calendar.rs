use super::{Error, Reason};
use crate::{days_in_month, is_valid_date};
use core::{fmt, str::FromStr};
#[cfg(verus_keep_ghost)]
#[allow(unused_imports)]
use vstd::prelude::*;
// Ghost code for Verus, as in `transition.rs`.
#[cfg(verus_keep_ghost)]
use crate::gregorian_spec as spec;
#[cfg(verus_keep_ghost)]
#[path = "../../formal/verus/calendar_proof.rs"]
pub(super) mod proof;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub(super) const DAY: i64 = 86400;
// Spec division is floor division, so this holds in every i32 year.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    ensures r == 365 * (y - 1) + (y - 1) / 4 - (y - 1) / 100 + (y - 1) / 400,
))]
pub(super) const fn jan(y: i32) -> i64 {
    let n = y as i64 - 1;
    // For y <= 0 and positive d, trunc(y / d) - 1 = floor((y - 1) / d).
    // The three leap terms need a net correction of -1.
    let k = if y > 0 { n } else { y as i64 };
    let adjust = if y > 0 { 0 } else { 1 };
    365 * n + k / 4 - k / 100 + k / 400 - adjust
}
#[cfg_attr(verus_keep_ghost, verus_spec(ensures END == 315537897600))]
pub(super) const END: i64 = jan(10000) * DAY;
const EPOCH: i64 = jan(1970) * DAY;

// Called after validating the month. Each iteration adds exactly one
// preceding month, with at most eleven lookups for December.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires m <= 13,
    ensures
        r == spec::month_start(y as int, m as int),
        0 <= r <= 366,
))]
pub(super) fn days_before_month(y: i32, m: u8) -> i64 {
    let mut sum = 0;
    let mut i = 1;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            1 <= i <= 13,
            i <= m || i == 1,
            m <= 13,
            sum == spec::month_start(y as int, i as int),
            0 <= sum <= 31 * (i - 1),
        decreases 13 - i,
    ))]
    while i < m {
        let len = match days_in_month(y, i) {
            Ok(n) => n as i64,
            Err(_) => panic!("invalid calendar month"),
        };
        sum += len;
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        proof::months(y as int);
        assert(sum == spec::month_start(y as int, m as int));
    }
    sum
}

/// Whole UTC seconds within Gregorian years 0001 through 9999.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub struct Instant(pub(super) i64);
impl Instant {
    pub fn from_unix(seconds: i64) -> Result<Self, Error> {
        Self::checked_unix(seconds).ok_or(Error::OutOfRange)
    }

    // Check the mathematical domain before adding the epoch so even i64::MAX
    // can be rejected without overflow.
    const fn checked_unix(seconds: i64) -> Option<Self> {
        if seconds < -EPOCH || seconds >= END - EPOCH {
            return None;
        }
        Some(Self(seconds + EPOCH))
    }
    pub fn unix_seconds(self) -> i64 {
        self.0 - EPOCH
    }
}
impl FromStr for Instant {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self, Error> {
        parse_local(
            s.strip_suffix(['Z', 'z'])
                .ok_or(Error::Unsupported(Reason::ExpectedUtc))?,
        )
        .map(Self)
    }
}
impl fmt::Display for Instant {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Date { y, m, d, .. } = date(self.0 / DAY);
        write!(
            f,
            "{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z",
            self.0 % DAY / 3600,
            self.0 % 3600 / 60,
            self.0 % 60
        )
    }
}

pub(super) fn decimal_pair(a: u8, b: u8) -> Option<u8> {
    match (a, b) {
        (b'0'..=b'9', b'0'..=b'9') => Some(10 * (a - b'0') + (b - b'0')),
        _ => None,
    }
}

// Basic DATE-TIME without a UTC suffix. Recognize all fields before
// interpreting any of them, including the leap-second diagnostic.
fn local_fields(bytes: [u8; 15]) -> Option<(i32, u8, u8, u8, u8, u8)> {
    let [y0, y1, y2, y3, m0, m1, d0, d1, b'T' | b't', h0, h1, i0, i1, s0, s1] = bytes else {
        return None;
    };
    let year = 100 * decimal_pair(y0, y1)? as i32 + decimal_pair(y2, y3)? as i32;
    Some((
        year,
        decimal_pair(m0, m1)?,
        decimal_pair(d0, d1)?,
        decimal_pair(h0, h1)?,
        decimal_pair(i0, i1)?,
        decimal_pair(s0, s1)?,
    ))
}

#[derive(Debug, PartialEq, Eq)]
enum LocalStatus {
    Valid,
    Invalid,
    LeapSecond,
}

// The lexical decoder bounds the year to 0000..=9999. A spelled leap
// second takes precedence over other range errors in this profile.
fn local_status(year: i32, date_valid: bool, hour: u8, minute: u8, second: u8) -> LocalStatus {
    if second == 60 {
        LocalStatus::LeapSecond
    } else if year == 0 || !date_valid || hour >= 24 || minute >= 60 || second >= 60 {
        LocalStatus::Invalid
    } else {
        LocalStatus::Valid
    }
}

pub(super) fn parse_local(s: &str) -> Result<i64, Error> {
    let syntax = Error::Invalid(Reason::DateTimeSyntax);
    let Ok(bytes) = s.as_bytes().try_into() else {
        return Err(syntax);
    };
    match parse_basic(bytes) {
        LocalResult::Malformed => Err(syntax),
        LocalResult::Invalid => Err(Error::Invalid(Reason::DateOrTime)),
        LocalResult::LeapSecond => Err(Error::Unsupported(Reason::LeapSecond)),
        LocalResult::Accepted(tick) => Ok(tick),
    }
}

// Keep the fixed-width parser independent of error reasons.
#[derive(Debug, PartialEq, Eq)]
enum LocalResult {
    Malformed,
    Invalid,
    LeapSecond,
    Accepted(i64),
}

fn parse_basic(bytes: [u8; 15]) -> LocalResult {
    let Some((y, m, d, h, min, sec)) = local_fields(bytes) else {
        return LocalResult::Malformed;
    };
    match local_status(y, is_valid_date(y, m, d), h, min, sec) {
        LocalStatus::LeapSecond => return LocalResult::LeapSecond,
        LocalStatus::Invalid => return LocalResult::Invalid,
        LocalStatus::Valid => {}
    }
    LocalResult::Accepted(civil_tick(
        jan(y),
        days_before_month(y, m),
        d as i64,
        h as i64,
        min as i64,
        sec as i64,
    ))
}

// Inputs come from a validated date and time. Both offsets count whole days.
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires
        0 <= january <= 3652059,
        0 <= preceding <= 366,
        1 <= day <= 31,
        0 <= hour < 24,
        0 <= minute < 60,
        0 <= second < 60,
    ensures
        r == (january + preceding + day - 1) * DAY + hour * 3600 + minute * 60 + second,
))]
pub(super) fn civil_tick(
    january: i64,
    preceding: i64,
    day: i64,
    hour: i64,
    minute: i64,
    second: i64,
) -> i64 {
    let days = january + preceding + day - 1;
    days * DAY + hour * 3600 + minute * 60 + second
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub(super) struct Date {
    pub y: i32,
    pub m: u8,
    pub d: u8,
    pub day: i64,
}
#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires 0 <= day < spec::year_start(10000),
    ensures
        r.day == day,
        1 <= r.y <= 9999,
        spec::valid(r.y as int, r.m as int, r.d as int),
        spec::ordinal(r.y as int, r.m as int, r.d as int) == day,
))]
pub(super) fn date(day: i64) -> Date {
    debug_assert!(0 <= day && day < jan(10000));
    let (mut y, mut hi) = (1, 10000);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            1 <= y < hi <= 10000,
            spec::year_start(y as int) <= day < spec::year_start(hi as int),
        decreases hi - y,
    ))]
    while hi - y > 1 {
        let mid = (y + hi) / 2;
        if jan(mid) <= day {
            y = mid
        } else {
            hi = mid
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        proof::year_step(y as int);
        proof::months(y as int);
    }
    let mut d = day - jan(y) + 1;
    let mut m = 1;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant
            0 <= day,
            1 <= y <= 9999,
            1 <= m <= 12,
            d >= 1,
            spec::month_start(y as int, m as int) + d <= spec::year_len(y as int),
            spec::ordinal(y as int, m as int, d as int) == day,
        decreases 13 - m,
    ))]
    loop {
        #[cfg(verus_keep_ghost)]
        proof! {
            proof::months(y as int);
        }
        let len = match days_in_month(y, m) {
            Ok(n) => n as i64,
            Err(_) => panic!("invalid calendar month"),
        };
        if d <= len {
            return Date {
                y,
                m,
                d: d as u8,
                day,
            };
        }
        d -= len;
        m += 1;
    }
}

pub(super) fn parse_date(s: &str) -> Result<i64, Error> {
    if s.len() != 8 {
        return Err(Error::Invalid(Reason::DateSyntax));
    }
    parse_local(&alloc::format!("{s}T000000"))
}

#[cfg(test)]
mod tests {
    #[test]
    fn local_parser_preserves_diagnostics() {
        use super::{parse_local, Error, Reason};
        let syntax = Err(Error::Invalid(Reason::DateTimeSyntax));
        assert_eq!(parse_local("00010101T00000"), syntax);
        assert_eq!(parse_local("00010101T0000000"), syntax);
        assert_eq!(parse_local("00010101X000060"), syntax);
        assert_eq!(
            parse_local("19000229T000000"),
            Err(Error::Invalid(Reason::DateOrTime))
        );
        assert_eq!(
            parse_local("19000229T000060"),
            Err(Error::Unsupported(Reason::LeapSecond))
        );
        assert_eq!(parse_local("20000229t123456"), Ok(63_087_424_496));
        assert_eq!(
            super::parse_basic(*b"00010101T00000\xff"),
            super::LocalResult::Malformed
        );
    }

    #[test]
    fn civil_tick_boundaries() {
        assert_eq!(super::civil_tick(0, 0, 1, 0, 0, 0), 0);
        assert_eq!(super::civil_tick(719_162, 0, 1, 0, 0, 0), 62_135_596_800);
        assert_eq!(
            super::civil_tick(3_651_694, 334, 31, 23, 59, 59),
            315_537_897_599
        );
        assert_eq!(super::parse_local("00010101T000000"), Ok(0));
        assert_eq!(super::parse_local("99991231T235959"), Ok(315_537_897_599));
    }

    #[test]
    fn numeric_validation_preserves_diagnostic_precedence() {
        use super::{local_status, LocalStatus::*};
        assert_eq!(local_status(0, false, 24, 60, 60), LeapSecond);
        assert_eq!(local_status(0, true, 0, 0, 0), Invalid);
        assert_eq!(local_status(2023, false, 0, 0, 0), Invalid);
        assert_eq!(local_status(1, true, 0, 0, 0), Valid);
        assert_eq!(local_status(9999, true, 23, 59, 59), Valid);
        for (hour, minute, second) in [(24, 0, 0), (0, 60, 0), (0, 0, 61)] {
            assert_eq!(local_status(2000, true, hour, minute, second), Invalid);
        }
    }

    #[test]
    fn decimal_pair_covers_all_byte_values() {
        let mut accepted = 0;
        for a in 0..=u8::MAX {
            for b in 0..=u8::MAX {
                let expected = (a.is_ascii_digit() && b.is_ascii_digit()).then(|| {
                    let bytes = [a, b];
                    core::str::from_utf8(&bytes).unwrap().parse::<u8>().unwrap()
                });
                let actual = super::decimal_pair(a, b);
                assert_eq!(actual, expected, "{a} {b}");
                accepted += usize::from(actual.is_some());
            }
        }
        assert_eq!(accepted, 100);
    }

    #[test]
    fn preceding_months_match_gregorian_table() {
        let common = [0, 31, 59, 90, 120, 151, 181, 212, 243, 273, 304, 334];
        for (year, leap) in [
            (i32::MIN, true),
            (-100, false),
            (0, true),
            (1900, false),
            (2000, true),
            (i32::MAX, false),
        ] {
            for (index, days) in common.into_iter().enumerate() {
                let month = index as u8 + 1;
                assert_eq!(
                    super::days_before_month(year, month),
                    days + i64::from(leap && month > 2),
                    "{year}-{month}"
                );
            }
        }
    }

    #[test]
    fn january_matches_floor_division() {
        for year in (-10000..=10000).chain([i32::MIN, i32::MIN + 1, i32::MAX]) {
            let n = i64::from(year) - 1;
            let expected = 365 * n + n.div_euclid(4) - n.div_euclid(100) + n.div_euclid(400);
            assert_eq!(super::jan(year), expected, "year {year}");
        }
    }
}
