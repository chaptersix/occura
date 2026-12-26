//! The reader of calendar files on any octets: no panic, the stated bound on the
//! octets examined, the limits of one stream and bounded queries of what it gives.
//!
//! The reader is compiled here from its own sources, as design/ical_outside.rs
//! does, since only its parent sees the count of octets. It uses the public API
//! of `occura` through `super`.
#![no_main]
// The reader has documentation tests behind a feature that this crate lacks.
#![allow(unexpected_cfgs)]
extern crate alloc;

use libfuzzer_sys::fuzz_target;
#[allow(unused_imports)]
use occura::recurrence::*;
use std::cell::RefCell;
use std::collections::BTreeSet;

#[allow(dead_code)]
#[path = "../../src/recurrence/ical/mod.rs"]
mod ical;

/// Events that are compiled, and names that are asked of each. Every call of
/// `defined_zone` reads and expands a definition again.
const EVENTS: usize = 4;
const NAMES: usize = 2;

/// A zone with one forward and one backward change, under any name.
fn zone(name: &str) -> Result<Zone, Error> {
    let change = |at: &str, offset| Transition {
        at: at.parse().unwrap(),
        offset,
    };
    let changes = [
        change("20240310T070000Z", -14_400),
        change("20241103T060000Z", -18_000),
    ];
    Zone::new(name, "v", -18_000, &changes)
}

/// The texts that follow `TZID` in the input, as written.
fn names(input: &[u8]) -> BTreeSet<&str> {
    let mut names = BTreeSet::new();
    let text = input.utf8_chunks().next().map_or("", |chunk| chunk.valid());
    for (at, _) in text.match_indices("TZID") {
        let rest = text[at + 4..].trim_start_matches([':', '=', '"']);
        let end = rest.find([':', ';', '"', '\r', '\n']).unwrap_or(rest.len());
        names.insert(&rest[..end]);
        if names.len() == NAMES {
            break;
        }
    }
    names
}

fn query(series: &Series) {
    let at = |text: &str| -> Instant { text.parse().unwrap() };
    let window = at("20240101T000000Z")..at("20250101T000000Z");
    let limits = Limits {
        work: 2_000,
        items: 16,
    };
    if let Ok(page) = series.overlapping(window.clone(), limits) {
        assert!(page.items().len() <= 16);
        for item in page.items() {
            assert!(item.end() >= item.start());
        }
    }
    if let Ok(page) = series.between(window, limits) {
        assert!(page.items.len() <= 16);
        assert!(page.items.windows(2).all(|pair| pair[0] < pair[1]));
    }
    let _ = series.unmatched(2_000);
}

fn check(input: &[u8]) {
    let (stream, examined) = ical::read_counted(input);
    assert!(
        examined <= 4 * input.len(),
        "{examined} octets of {}",
        input.len()
    );
    // The physical lines, and one for an input without any.
    let lines = input.split(|&octet| octet == b'\n').count();
    let stream = match stream {
        Ok(stream) => stream,
        Err(fault) => return assert!((1..=lines).contains(&fault.line())),
    };
    assert!(stream.events().len() <= 65_536);
    let names = names(input);
    // For one row, and whether it asked for a name twice.
    let asked = RefCell::new((BTreeSet::new(), false));
    let resolver = |name: &str| {
        let mut asked = asked.borrow_mut();
        asked.1 |= !asked.0.insert(name.to_string());
        match name.len() % 3 {
            0 => Err(Error::MissingZone),
            1 => zone(name),
            _ => zone("Alias/Zone"),
        }
    };
    // One mode for a file, and one memory of its definitions.
    let mode = [
        ical::Mode::ResolverOnly,
        ical::Mode::UnknownNames,
        ical::Mode::Always,
    ][input.len() % 3];
    let mut zones = ical::FileZones::new(mode, &resolver);
    let mut given = 0;
    let mut previous = 0;
    for (place, event) in stream.events().enumerate() {
        assert!(event.line() > previous && event.line() <= lines);
        previous = event.line();
        assert!(event.uid() != Some(""));
        assert!(event.uid().is_some() || event.components().len() == 1);
        for component in event.components() {
            let Some(content) = component.lines() else {
                assert!(event.fault().is_some());
                continue;
            };
            let (mut number, mut depth) = (0, 0usize);
            for line in content {
                assert!(line.number() > number && line.number() <= lines);
                number = line.number();
                given += line.text().len();
                let begins = |word: &str| {
                    let start = line.text().get(..word.len());
                    start.is_some_and(|start| start.eq_ignore_ascii_case(word))
                };
                if begins("BEGIN:") {
                    depth += 1;
                } else if begins("END:") {
                    depth -= 1;
                }
                // One of the eight open components is the VCALENDAR.
                assert!(depth <= 7);
            }
            assert_eq!(depth, 0);
        }
        if place >= EVENTS {
            continue;
        }
        let projection = zone("Projected/Zone").unwrap();
        for projection in [None, Some(&projection)] {
            asked.borrow_mut().0.clear();
            match event.compile_with(&mut zones, projection, PRE_TRANSITION) {
                Ok(series) => query(&series),
                Err(fault) => assert!((1..=lines).contains(&fault.line())),
            }
            assert!(!asked.borrow().1, "a row asked for a name twice");
        }
        for name in &names {
            match event.defined_zone(name) {
                Ok(Some(zone)) => assert!(zone.version().starts_with("vtimezone-")),
                Ok(None) => {}
                Err(fault) => assert!((1..=lines).contains(&fault.line())),
            }
        }
    }
    // The lines of the components are parts of the input, each once.
    assert!(given <= input.len());
}

fuzz_target!(|input: &[u8]| check(input));
