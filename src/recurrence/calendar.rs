use super::Error;
use crate::{days_in_month, is_valid_date};
use core::{fmt, str::FromStr};

pub(super) const DAY: i64 = 86400;
pub(super) const fn jan(y: i32) -> i64 {
    let n = y as i64 - 1;
    // For y <= 0 and positive d, trunc(y / d) - 1 = floor((y - 1) / d).
    // The three leap terms need a net correction of -1. Using ordinary
    // division keeps this calculation in the supported Anneal MIR subset.
    let k = if y > 0 { n } else { y as i64 };
    let adjust = if y > 0 { 0 } else { 1 };
    365 * n + k / 4 - k / 100 + k / 400 - adjust
}
pub(super) const END: i64 = jan(10000) * DAY;
const EPOCH: i64 = jan(1970) * DAY;

// Called after validating the month. Each iteration adds exactly one
// preceding month, with at most eleven lookups for December.
fn days_before_month(y: i32, m: u8) -> i64 {
    let mut sum = 0;
    let mut i = 1;
    while i < m {
        let len = match days_in_month(y, i) {
            Ok(n) => n as i64,
            Err(_) => panic!("invalid calendar month"),
        };
        sum += len;
        i += 1;
    }
    sum
}

/// Whole UTC seconds within Gregorian years 0001 through 9999.
#[derive(Clone, Copy, Debug, Eq, Ord, PartialEq, PartialOrd, Hash)]
pub struct Instant(pub(super) i64);
impl Instant {
    pub fn from_unix(seconds: i64) -> Result<Self, Error> {
        Self::checked_unix(seconds).ok_or(Error::OutOfRange)
    }

    // Check the mathematical domain before adding the epoch so even i64::MAX
    // can be rejected without overflow. Keep the conversion independent of
    // the public error payload, which Anneal cannot currently represent.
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
                .ok_or(Error::Unsupported("expected UTC"))?,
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
pub(super) fn parse_local(s: &str) -> Result<i64, Error> {
    if s.len() != 15
        || !s.bytes().enumerate().all(|(i, c)| {
            if i == 8 {
                matches!(c, b'T' | b't')
            } else {
                c.is_ascii_digit()
            }
        })
    {
        return Err(Error::Invalid("expected YYYYMMDDTHHMMSS"));
    }
    let num = |a, b| s[a..b].parse::<u8>().unwrap();
    let (y, m, d) = (s[..4].parse::<i32>().unwrap(), num(4, 6), num(6, 8));
    let (h, min, sec) = (num(9, 11), num(11, 13), num(13, 15));
    if sec == 60 {
        return Err(Error::Unsupported("leap second"));
    }
    if y == 0 || !is_valid_date(y, m, d) || h >= 24 || min >= 60 || sec >= 60 {
        return Err(Error::Invalid("date or time"));
    }
    let days = jan(y) + days_before_month(y, m) + i64::from(d) - 1;
    Ok(days * DAY + i64::from(h) * 3600 + i64::from(min) * 60 + i64::from(sec))
}
#[derive(Clone, Copy)]
pub(super) struct Date {
    pub y: i32,
    pub m: u8,
    pub d: u8,
    pub day: i64,
}
pub(super) fn date(day: i64) -> Date {
    // Keep the range test and month result explicit for Anneal MIR capture.
    debug_assert!(0 <= day && day < jan(10000));
    let (mut y, mut hi) = (1, 10000);
    while hi - y > 1 {
        let mid = (y + hi) / 2;
        if jan(mid) <= day {
            y = mid
        } else {
            hi = mid
        }
    }
    let mut d = day - jan(y) + 1;
    let mut m = 1;
    loop {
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
        return Err(Error::Invalid("expected YYYYMMDD"));
    }
    parse_local(&alloc::format!("{s}T000000"))
}

#[cfg(kani)]
mod verification;

#[cfg(test)]
mod tests {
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
