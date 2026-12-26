//! Which plans and series wait for step 2 of #241. The profile and the model accept forms that the
//! evaluator refuses until then. Step 2 removes this file, and what uses it.
//!
//! `series_compared.rs` pins the number of generated series that wait, and
//! `series_evaluator.rs` has a strict list of the cases. The fuzz targets of plans, `spans`,
//! and of series skip what waits.

/// Whether the evaluator's fault is one that #241 takes away, and the master or an override,
/// one text each, has a form that had it.
pub fn waits<'a>(mut parts: impl Iterator<Item = &'a String>, fault: &str) -> bool {
    parts.any(|part| has_a_form(&part.to_ascii_uppercase(), fault))
}

fn has_a_form(part: &str, fault: &str) -> bool {
    let name = |line: &str| line.split([':', ';']).next().unwrap().to_string();
    let named = |of: &'static str| part.lines().filter(move |line| name(line) == of);
    let value = |line: &str| line.rsplit(':').next().unwrap().to_string();
    let twice = |of| named(of).count() > 1;
    match fault {
        // Another zone, or UTC beside a zone.
        "MixedTimeBases" => named("DTSTART")
            .chain(named("DTEND"))
            .any(|line| line.contains("TZID=") || line.ends_with('Z')),
        // An end at the start, a length of zero, `P1DT`, a line with one value twice and an
        // UNTIL before the start.
        "Invalid" => {
            let zero = |line: &str| !value(line).contains(|c: char| ('1'..='9').contains(&c));
            named("DTEND").next().is_some()
                || named("DURATION").any(|line| zero(line) || line.ends_with('T'))
                || twice("STATUS")
                || twice("SEQUENCE")
                || named("RRULE").any(|line| line.contains("UNTIL="))
        }
        // An empty DTSTAMP that decides nothing.
        "ExpectedUtc" => named("DTSTAMP").any(|line| value(line).is_empty()),
        _ => false,
    }
}
