//! Which rows of a calendar file wait for step 2 of #241. The profile and the model accept
//! forms that the reader refuses until then. Step 2 removes this file, and what uses it.
//!
//! `ical_sides.rs` and `vtimezone_sides.rs` pin the number of these. The fuzz target
//! `ical_events` skips them.
use super::ical_reference as ical;
use std::collections::BTreeMap;

/// A fault as `Class(Reason)`, or the class alone, and its line.
type Place = (String, usize);

/// The property lines of every component of a row, by their number. The lines of the
/// components in it are left out.
pub fn components(octets: &[u8]) -> Vec<BTreeMap<usize, String>> {
    let mut out: Vec<BTreeMap<usize, String>> = Vec::new();
    let (mut depth, mut row) = (0, false);
    for line in ical::unfold(octets) {
        let text = String::from_utf8_lossy(&line.octets).to_string();
        // A line that is no UTF-8 is malformed, and neither begins nor ends a component.
        let upper = match std::str::from_utf8(&line.octets) {
            Ok(text) => text.to_ascii_uppercase(),
            Err(_) => String::new(),
        };
        if let Some(name) = upper.strip_prefix("BEGIN:") {
            if depth == 1 {
                row = ["VEVENT", "VTODO", "VJOURNAL"].contains(&name);
                if row {
                    out.push(BTreeMap::from([(line.number, String::new())]));
                }
            }
            depth += 1;
        } else if upper.starts_with("END:") {
            depth -= 1;
        } else if depth == 2 && row {
            let last = out.last_mut().expect("the component of the row");
            last.insert(line.number, text);
        }
    }
    out
}

/// Whether a component has its UID more than once and with one value. The reader makes it a
/// row of its own, so that the rows of the two sides differ.
pub fn repeats_its_uid(all: &[BTreeMap<usize, String>]) -> bool {
    all.iter().any(|lines| {
        let named = |line: &&String| {
            let name = line.split([':', ';']).next().unwrap_or_default();
            name.eq_ignore_ascii_case("UID")
        };
        let uids = lines.values().filter(named);
        let values = uids.filter_map(|line| line.split_once(':'));
        let values: Vec<_> = values.map(|value| ical::unescape_text(value.1)).collect();
        values.len() > 1 && values.iter().all(|value| *value == values[0])
    })
}

/// [`waits`] for the comparison of files with their own zones, by the octets of the file.
pub fn waits_in(octets: &[u8], fault: &Place) -> bool {
    waits(&components(octets), fault)
}

/// Whether a fault of the reader is one that #241 takes away, and the component has a form
/// that had it. What the model gives instead is not judged here: that is the work of the
/// written cases, which `ical.rs` gives to the model alone.
pub fn waits(all: &[BTreeMap<usize, String>], (fault, at): &Place) -> bool {
    let after = all.partition_point(|lines| lines.keys().next() <= Some(at));
    let Some(lines) = after.checked_sub(1).map(|place| &all[place]) else {
        return false;
    };
    let upper = |line: &String| line.to_ascii_uppercase();
    let named = |names: &[&str]| -> Vec<String> {
        let found = lines.values().map(upper);
        let named = |line: &String| names.contains(&line.split([':', ';']).next().unwrap());
        found.filter(named).collect()
    };
    let value = |line: &str| line.rsplit(':').next().unwrap_or_default().to_string();
    let own = lines.get(at).map(upper).unwrap_or_default();
    let own_name = own.split([':', ';']).next().unwrap_or_default();
    let ends = ["DTSTART", "DTEND", "DUE"];
    let until = |line: &String| line.contains("UNTIL=");
    match fault.as_str() {
        "Unsupported(MixedTimeBases)" => {
            let zoned = |line: &String| line.contains("TZID=") || line.ends_with('Z');
            named(&ends).iter().any(zoned)
        }
        "Invalid(EndNotLater)" => !named(&ends[1..]).is_empty(),
        "Invalid(ZeroLength)" => {
            let zero = |line: &String| !value(line).contains(|c: char| ('1'..='9').contains(&c));
            named(&["DURATION"]).iter().any(zero)
        }
        "Invalid(DurationSyntax)" => {
            let empty = |line: &String| line.split([',', ':']).any(|part| part.ends_with("DT"));
            named(&["DURATION", "RDATE"]).iter().any(empty)
        }
        "Invalid(UntilBeforeStart)" => named(&["RRULE"]).iter().any(until),
        "Invalid(UntilType)" => {
            let date = |line: &String| line.contains("DATE");
            named(&["RRULE"]).iter().any(until) && named(&["DTSTART"]).iter().any(date)
        }
        "Invalid(RulePart)" => named(&["RRULE"]).iter().any(|line| line.ends_with(';')),
        "Invalid(IcalUid)" => named(&["RECURRENCE-ID"]).is_empty(),
        "Invalid(IcalRepeated)" => ["UID", "STATUS", "SEQUENCE"].contains(&own_name),
        "Unsupported(ExpectedUtc)" => own_name == "DTSTAMP" && value(&own).is_empty(),
        _ => false,
    }
}
