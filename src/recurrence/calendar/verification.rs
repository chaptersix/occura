//! Optional Kani checks of the public conversion, including the Error enum.
use super::{Error, Instant};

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
