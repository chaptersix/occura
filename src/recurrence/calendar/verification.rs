//! Optional Kani checks of UTC input and Unix conversion.
use super::{Error, Instant, Reason};

#[kani::proof]
fn unix_public() {
    let seconds: i64 = kani::any();
    // Clock.epoch and Clock.domain, widened independently of Rust's jan().
    let tick = i128::from(seconds) + 62_135_596_800;
    let result = Instant::from_unix(seconds);
    if (0..315_537_897_600).contains(&tick) {
        assert!(matches!(result, Ok(t) if i128::from(t.0) == tick && t.unix_seconds() == seconds));
    } else {
        assert!(matches!(result, Err(Error::OutOfRange)));
    }
}

#[kani::proof]
#[kani::unwind(20)]
fn unix_epoch_time_fields() {
    let mut text = *b"19700101T000000Z";
    text[8] = if kani::any() { b'T' } else { b't' };
    text[15] = if kani::any() { b'Z' } else { b'z' };
    for byte in &mut text[9..15] {
        let digit: u8 = kani::any();
        kani::assume(digit < 10);
        *byte = b'0' + digit;
    }
    let pair = |i: usize| 10 * i64::from(text[i] - b'0') + i64::from(text[i + 1] - b'0');
    let (h, m, s) = (pair(9), pair(11), pair(13));
    // Keep the six symbolic digits in a fixed-size ASCII buffer. This avoids
    // modeling allocation and general UTF-8 validation in the harness.
    let input = text.map(|b| core::ascii::Char::from_u8(b).unwrap());
    let result = input.as_str().parse::<Instant>();
    if s == 60 {
        assert!(matches!(result, Err(Error::Unsupported(_))));
    } else if h >= 24 || m >= 60 || s > 60 {
        assert!(matches!(result, Err(Error::Invalid(_))));
    } else {
        assert!(matches!(result, Ok(t) if t.unix_seconds() == (h * 60 + m) * 60 + s));
    }
}

#[kani::proof]
#[kani::unwind(20)]
fn malformed_utc_ascii() {
    let bytes: [u8; 16] = kani::any();
    let input = bytes.map(|b| {
        kani::assume(b < 128);
        core::ascii::Char::from_u8(b).unwrap()
    });
    let suffix = matches!(bytes[15], b'Z' | b'z');
    let separator = matches!(bytes[8], b'T' | b't');
    let digits = bytes[..8]
        .iter()
        .chain(&bytes[9..15])
        .all(|b| (48..=57).contains(b));
    kani::assume(!(suffix && separator && digits));
    let result = input.as_str().parse::<Instant>();
    if suffix {
        assert!(matches!(result, Err(Error::Invalid(_))));
    } else {
        assert!(matches!(result, Err(Error::Unsupported(_))));
    }
}

// Compare the byte parser with the field positions and decimal weights in
// BasicUTC.lexical. No UTF-8, digit, case or calendar validity assumptions.
#[kani::proof]
#[kani::unwind(16)]
fn local_grammar() {
    let bytes: [u8; 15] = kani::any();
    let result = super::local_fields(bytes);
    for (i, b) in bytes.into_iter().enumerate() {
        let valid = if i == 8 {
            b == 84 || b == 116
        } else {
            (48..=57).contains(&b)
        };
        if !valid {
            assert!(result.is_none());
            return;
        }
    }
    let digit = |i: usize| i32::from(bytes[i]) - 48;
    let year = 1000 * digit(0) + 100 * digit(1) + 10 * digit(2) + digit(3);
    let pair = |i| 10 * digit(i) + digit(i + 1);
    let (y, m, d, h, min, sec) = result.unwrap();
    assert_eq!(y, year);
    assert_eq!(i32::from(m), pair(4));
    assert_eq!(i32::from(d), pair(6));
    assert_eq!(i32::from(h), pair(9));
    assert_eq!(i32::from(min), pair(11));
    assert_eq!(i32::from(sec), pair(13));
}

// Exercise the public parser, including the actual Gregorian predicate and
// the mapping from LocalStatus to Error. Check classification only.
#[kani::proof]
#[kani::unwind(20)]
fn utc_numeric_status() {
    let mut text = *b"00000000T000000Z";
    for byte in &mut text {
        if *byte == b'0' {
            let digit: u8 = kani::any();
            kani::assume(digit < 10);
            *byte += digit;
        }
    }
    let pair = |i: usize| 10 * (text[i] - b'0') + (text[i + 1] - b'0');
    let y = u32::from(pair(0)) * 100 + u32::from(pair(2));
    let (m, d, h, i, s) = (pair(4), pair(6), pair(9), pair(11), pair(13));
    let leap = y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    let limit = match m {
        2 => 28 + u8::from(leap),
        4 | 6 | 9 | 11 => 30,
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        _ => 0,
    };
    let input = text.map(|b| core::ascii::Char::from_u8(b).unwrap());
    let result = input.as_str().parse::<Instant>();
    if s == 60 {
        assert!(matches!(result, Err(Error::Unsupported(_))));
    } else if y == 0 || d == 0 || d > limit || h >= 24 || i >= 60 || s > 60 {
        assert!(matches!(result, Err(Error::Invalid(_))));
    } else {
        assert!(result.is_ok());
    }
}

// Check the actual adapters, including ASCII lengths, suffix priority and
// diagnostic payloads. The fixed-width parser is the verified boundary.
#[kani::proof]
#[kani::unwind(25)]
fn utc_adapter() {
    let storage: [u8; 17] = kani::any();
    let chars = storage.map(|b| {
        kani::assume(b < 128);
        core::ascii::Char::from_u8(b).unwrap()
    });
    let len: usize = kani::any();
    kani::assume(len <= storage.len());
    let bytes = &storage[..len];
    let input = chars[..len].as_str();
    let expected = if !matches!(bytes.last(), Some(b'Z' | b'z')) {
        Err(Error::Unsupported(Reason::ExpectedUtc))
    } else if len != 16 {
        Err(Error::Invalid(Reason::DateTimeSyntax))
    } else {
        let prefix = core::array::from_fn(|i| bytes[i]);
        match super::parse_basic(prefix) {
            super::LocalResult::Malformed => Err(Error::Invalid(Reason::DateTimeSyntax)),
            super::LocalResult::Invalid => Err(Error::Invalid(Reason::DateOrTime)),
            super::LocalResult::LeapSecond => Err(Error::Unsupported(Reason::LeapSecond)),
            super::LocalResult::Accepted(tick) => Ok(Instant(tick)),
        }
    };
    assert_eq!(input.parse::<Instant>(), expected);
}

// Any valid string of length < 17 can be followed by 0xff to end the
// first valid chunk. A valid 17-byte string fills the array exactly.
#[kani::proof]
#[kani::unwind(25)]
fn non_ascii_utc() {
    let storage: [u8; 17] = kani::any();
    let input = storage.utf8_chunks().next().unwrap().valid();
    let bytes = input.as_bytes();
    kani::assume(!bytes.is_ascii());
    let result = input.parse::<Instant>();
    if matches!(bytes.last(), Some(b'Z' | b'z')) {
        assert_eq!(result, Err(Error::Invalid(Reason::DateTimeSyntax)));
    } else {
        assert_eq!(result, Err(Error::Unsupported(Reason::ExpectedUtc)));
    }
}
