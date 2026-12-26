//! UTC rules with added and excluded dates against the list that
//! `design/model.rs` builds, and the same rules with a length against that
//! list filtered as "Occurrences that overlap a window" in docs/engine.md says.
#![no_main]
#[path = "../../design/model.rs"]
mod model;
use libfuzzer_sys::fuzz_target;
use occura::recurrence::{Instant, Length, Limits, Schedule};

// The first twelve bytes are the case of the model and the rest its length.
// Missing bytes are zero.
fuzz_target!(|bytes: &[u8]| {
    let mut input = [0; 12];
    let n = bytes.len().min(12);
    input[..n].copy_from_slice(&bytes[..n]);
    let case = model::check(input);
    let rest = &bytes[n..];
    let byte = |i: usize| u64::from(rest.get(i).copied().unwrap_or(0));
    let days = byte(0) % 40;
    // The starts are at 09:00 and a window begins there or a second before, so
    // that the first three end an occurrence exactly at a window or beside it.
    let seconds = match byte(1) % 4 {
        0 => 0,
        1 => 1,
        2 => 86_399,
        _ => byte(2) | byte(3) << 8,
    };
    if (days, seconds) != (0, 0) {
        overlap(&case, days, seconds);
    }
});

fn overlap(case: &model::Case, days: u64, seconds: u64) {
    let at = |t| Instant::from_unix(t).unwrap();
    let source = &case.source;
    let plain = Schedule::parse(source).unwrap().compile().unwrap();
    // "A caller may attach a length to a compiled plan of any format", and it
    // means the same as a DURATION line.
    let plan = plain.lasting(Length::nominal(days, seconds)).unwrap();
    let written = format!("{source}\nDURATION:P{days}DT{seconds}S");
    let written = Schedule::parse(&written).unwrap().compile().unwrap();

    // "For an occurrence with start s and end e >= s, and a window from a up to
    // but not including b with a < b, the occurrence intersects the window when
    // s < b and (e > a or s >= a)." "An empty window, a = b, intersects
    // nothing." A day of a UTC plan is 86,400 seconds.
    let (a, b) = (case.window.start, case.window.end);
    let length = (86_400 * days + seconds) as i64;
    let expected: Vec<(i64, i64)> = case
        .starts
        .iter()
        .map(|&s| (s, s + length))
        .filter(|&(s, e)| a < b && s < b && (e > a || s >= a))
        .collect();

    // "Pages joined together equal one larger page, even when many occurrences
    // are in progress at a and their starts lie before the window."
    let window = at(a)..at(b);
    let limits = Limits {
        work: 50_000,
        items: case.items,
    };
    for plan in [plan, written] {
        let mut seen = Vec::new();
        let mut page = plan.overlapping(window.clone(), limits).unwrap();
        loop {
            let items = page.items().iter();
            let items = items.map(|i| (i.start().unix_seconds(), i.end().unix_seconds()));
            seen.extend(items);
            assert!(expected.starts_with(&seen), "{source} {days} {seconds}");
            let Some(last) = page.more() else { break };
            assert_eq!(page.items().len(), limits.items, "{source}");
            page = plan
                .resume_overlapping(window.clone(), last, limits)
                .unwrap();
            assert!(!page.items().is_empty(), "{source}");
        }
        assert_eq!(seen, expected, "{source} {days} {seconds}");
    }
}
