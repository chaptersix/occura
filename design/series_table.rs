//! The form of the table of cases for a series, `series_cases.rs`.
//!
//! This test evaluates no case and needs neither the model nor Occura. It
//! checks that each case names an existing rule and carries its derivation, that
//! every rule and decision has a case, and that inputs and answers are well
//! formed and ordered as the profile requires. An answer can pass and be wrong.
// The comparison reads what the form does not depend on, such as each fault.
#[allow(dead_code)]
mod series_cases;

use chrono::{NaiveDate, NaiveDateTime};
use series_cases::*;
use std::collections::{BTreeMap, BTreeSet};

const PROFILE: &str = include_str!("../docs/rfc5545.md");
const ENGINE: &str = include_str!("../docs/engine.md");

/// Headings that state no rule of their own.
const WITHOUT_RULES: [&str; 4] = [
    "Decisions on overrides",
    "Observed product behaviour",
    "Not covered",
    "Series examples",
];

/// The cases about an override with a TZID that is not the zone of the series.
const FOREIGN: [&str; 16] = [
    "no-master-another-zone",
    "no-master-first-key-in-another-zone",
    "no-master-key-before-start",
    "range-that-starts-in-another-zone",
    "end-in-another-zone",
    "start-in-another-zone",
    "key-in-another-zone",
    "key-in-a-zone-of-another-name",
    "zoned-key-on-a-utc-master",
    "no-master-two-zones",
    "no-master-cancelled-key-counts",
    "no-master-cancelled-start-does-not-count",
    "step-3-before-step-5",
    "step-5-goes-by-override",
    "dropped-dates-are-not-read",
    "cancelled-dates-are-not-read",
];

/// The cases about an override whose text is at fault. Its lines are not checked.
const MALFORMED: [&str; 14] = [
    "malformed-key-before-start",
    "basis-before-repetition",
    "repeated-start",
    "forbidden-parameter",
    "unused-property",
    "malformed-dtstamp-of-a-dropped-override",
    "sequence-twice-with-one-value",
    "sequence-with-two-values-alone",
    "sequence-with-two-values-that-decides",
    "empty-dtstamp-alone",
    "empty-dtstamp-after-a-sequence-that-decides",
    "empty-dtstamp-that-decides",
    "status-twice-with-one-value",
    "status-twice-with-two-values",
];

fn cases() -> impl Iterator<Item = &'static Case> {
    ALL.iter().flat_map(|part| part.iter())
}

/// The lines of the section `## title`.
fn section(text: &'static str, title: &str) -> Vec<&'static str> {
    let start = format!("## {title}");
    let lines = text.lines().skip_while(|line| **line != start).skip(1);
    lines.take_while(|line| !line.starts_with("## ")).collect()
}

fn headings(lines: &[&'static str]) -> BTreeSet<&'static str> {
    let titles = lines.iter().filter(|line| line.starts_with("###"));
    titles.map(|line| line.trim_matches(['#', ' '])).collect()
}

/// Number and basis of each row of "Decisions on overrides".
fn decisions() -> BTreeMap<u8, &'static str> {
    let mut rows = BTreeMap::new();
    for line in section(PROFILE, "Overrides") {
        let cells: Vec<_> = line.split('|').map(str::trim).collect();
        if let (7, Some(Ok(row))) = (cells.len(), cells.get(1).map(|cell| cell.parse())) {
            assert!(rows.insert(row, cells[4]).is_none(), "row {row} twice");
        }
    }
    rows
}

fn instant(text: &str) -> Result<NaiveDateTime, String> {
    NaiveDateTime::parse_from_str(text, "%Y%m%dT%H%M%SZ")
        .ok()
        .filter(|_| text.len() == 16)
        .ok_or(format!("{text:?} is no instant"))
}

fn position((start, key): Position) -> Result<(NaiveDateTime, NaiveDateTime), String> {
    Ok((instant(start)?, instant(key)?))
}

fn ensure(holds: bool, fault: &str) -> Result<(), String> {
    holds.then_some(()).ok_or(fault.into())
}

/// A property line of a master or an override. `foreign` permits a TZID other
/// than the zone of the case.
fn property(line: &str, zone: &str, foreign: bool) -> Result<(), String> {
    let (head, value) = line
        .split_once(':')
        .ok_or(format!("{line:?} has no value"))?;
    let mut parameters = head.split(';');
    let name = parameters.next().unwrap_or_default();
    let mut date = false;
    let mut local = false;
    for parameter in parameters {
        match parameter.split_once('=') {
            Some(("VALUE", "DATE")) => date = true,
            Some(("TZID", id)) => {
                ensure(id == zone || foreign, &format!("the zone {id:?}"))?;
                local = true;
            }
            Some(("RANGE", _)) if name == "RECURRENCE-ID" => {}
            _ => return Err(format!("parameter {parameter:?}")),
        }
    }
    let dates = match name {
        "RECURRENCE-ID" | "DTSTART" | "DTEND" | "RDATE" | "EXDATE" => true,
        "RRULE" | "EXRULE" | "DURATION" | "SEQUENCE" => false,
        "DTSTAMP" => return instant(value).map(|_| ()),
        "STATUS" => return ensure(["CANCELLED", "TENTATIVE"].contains(&value), "STATUS"),
        _ => return Err(format!("property {name:?}")),
    };
    ensure(!value.is_empty(), "an empty value")?;
    if !dates {
        return Ok(());
    }
    for value in value.split(',') {
        let read = match value.strip_suffix('Z') {
            _ if date => NaiveDate::parse_from_str(value, "%Y%m%d").is_ok() && value.len() == 8,
            Some(_) => !local && instant(value).is_ok(),
            None => instant(&format!("{value}Z")).is_ok(),
        };
        ensure(read, &format!("the date in {line:?}"))?;
    }
    Ok(())
}

fn names(text: &str) -> Vec<&str> {
    text.lines()
        .map(|line| line.split([';', ':']).next().unwrap_or_default())
        .collect()
}

fn input(series: &Series, foreign: bool, malformed: bool) -> Result<(), String> {
    if let Some(master) = series.master {
        ensure(names(master.text)[0] == "DTSTART", "a master has DTSTART")?;
        for line in master.text.lines() {
            property(line, series.zone, false)?;
        }
    }
    match series.overrides {
        Overrides::Listed(overrides) => {
            for text in overrides.iter().filter(|_| !malformed) {
                let names = names(text);
                ensure(names[0] == "RECURRENCE-ID", "an override has its key first")?;
                let distinct: BTreeSet<_> = names.iter().collect();
                ensure(distinct.len() == names.len(), "a repeated property")?;
                for line in text.lines() {
                    property(line, series.zone, foreign)?;
                }
            }
        }
        Overrides::Generated {
            count,
            first,
            step,
            rest,
            last,
        } => {
            instant(first)?;
            ensure(count > 0 && step >= 0, "count and step")?;
            for line in rest.lines().chain(last.lines()) {
                property(line, series.zone, foreign)?;
            }
        }
    }
    Ok(())
}

/// Items with instants in the order (start, key) and with distinct keys.
fn items(items: &[Item]) -> Result<Vec<(NaiveDateTime, NaiveDateTime)>, String> {
    let mut positions = Vec::new();
    for &(key, start, end) in items {
        let at = position((start, key))?;
        ensure(instant(end)? >= at.0, "an end before its start")?;
        positions.push(at);
    }
    ensure(
        positions.windows(2).all(|pair| pair[0] < pair[1]),
        "items out of order",
    )?;
    let keys: BTreeSet<_> = positions.iter().map(|at| at.1).collect();
    ensure(keys.len() == positions.len(), "a key twice")?;
    Ok(positions)
}

fn overlap(
    (from, to, page, cursor): (&str, &str, usize, Option<Position>),
    (found, more): (&[Item], Option<Position>),
) -> Result<(), String> {
    let (from, to) = (instant(from)?, instant(to)?);
    let positions = items(found)?;
    ensure(from <= to && found.len() <= page, "window or page size")?;
    for (&(_, _, end), at) in found.iter().zip(&positions) {
        let meets = at.0 < to && (at.0 >= from || instant(end)? > from);
        ensure(meets, "an item outside the window")?;
    }
    if let Some(cursor) = cursor.map(position).transpose()? {
        ensure(
            positions.iter().all(|at| *at > cursor),
            "an item before the cursor",
        )?;
    }
    if let Some(more) = more.map(position).transpose()? {
        ensure(
            found.len() == page && positions.last() == Some(&more),
            "`more` is not the last item of a full page",
        )?;
    }
    Ok(())
}

fn ascending(instants: &[&str]) -> Result<Vec<NaiveDateTime>, String> {
    let read: Vec<_> = instants
        .iter()
        .map(|text| instant(text))
        .collect::<Result<_, _>>()?;
    ensure(
        read.windows(2).all(|pair| pair[0] < pair[1]),
        "instants out of order",
    )?;
    Ok(read)
}

fn answer(ask: &Ask, expect: &Expect) -> Result<(), String> {
    match (*ask, *expect) {
        (Ask::Within(_, ask), _) => {
            ensure(!matches!(ask, Ask::Within(..)), "work given twice")?;
            answer(ask, expect)
        }
        (Ask::Build, Expect::BuildFails(_)) => Ok(()),
        (Ask::Items, Expect::Are(found)) => items(found).map(|_| ()),
        (Ask::Overlap(from, to, page, cursor), Expect::Page(found, more)) => {
            overlap((from, to, page, cursor), (found, more))
        }
        (
            Ask::InSet {
                others,
                from,
                to,
                page,
                cursor,
                ..
            },
            Expect::Page(found, more),
        ) => {
            for line in others.iter().flat_map(|member| member.text.lines()) {
                property(line, "UTC", false)?;
            }
            let keys_are_starts = found.iter().all(|item| item.0 == item.1);
            ensure(keys_are_starts, "in a set the key is the start")?;
            overlap((from, to, page, cursor), (found, more))
        }
        (Ask::Starts(from, to, page, cursor), Expect::StartsAre(found, more)) => {
            let (from, to) = (instant(from)?, instant(to)?);
            let starts = ascending(found)?;
            let inside = starts.iter().all(|at| (from..to).contains(at));
            ensure(inside && found.len() <= page, "window or page size")?;
            if let Some(cursor) = cursor.map(instant).transpose()? {
                let after = starts.iter().all(|at| *at > cursor);
                ensure(after, "a start before the cursor")?;
            }
            let full = more.is_none() || found.len() == page && found.last().copied() == more;
            ensure(full, "`more` is not the last start of a full page")
        }
        (Ask::Next(after), Expect::Found(start)) => {
            ensure(instant(start)? > instant(after)?, "`next` is strict")
        }
        (Ask::Next(after), Expect::Exhausted | Expect::KnownEmpty) => instant(after).map(|_| ()),
        (Ask::Matches(at), Expect::Is(_)) => instant(at).map(|_| ()),
        (Ask::Unmatched, Expect::Keys(keys)) => ascending(keys).map(|_| ()),
        (Ask::Overlap(from, to, _, cursor), Expect::Fails(_))
        | (
            Ask::InSet {
                from, to, cursor, ..
            },
            Expect::Fails(_),
        ) => {
            cursor.map(position).transpose()?;
            instant(from).and(instant(to)).map(|_| ())
        }
        (Ask::Starts(from, to, _, cursor), Expect::Fails(_)) => {
            cursor.map(instant).transpose()?;
            instant(from).and(instant(to)).map(|_| ())
        }
        (Ask::Next(at) | Ask::Matches(at), Expect::Fails(_)) => instant(at).map(|_| ()),
        (Ask::Unmatched, Expect::Fails(_)) => Ok(()),
        _ => Err("the answer does not fit the question".into()),
    }
}

fn check(case: &Case) -> Result<(), String> {
    let kebab = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    ensure(
        !case.name.is_empty() && case.name.chars().all(kebab),
        "the name",
    )?;
    let (known, title) = match case.rule {
        Rule::Profile(title) => (section(PROFILE, "Overrides"), title),
        Rule::Engine(title) => (section(ENGINE, "A series and its overrides"), title),
    };
    let known = headings(&known).contains(title) && !WITHOUT_RULES.contains(&title);
    ensure(known, &format!("no rule {title:?}"))?;
    let decisions = decisions();
    for row in case.rows {
        ensure(decisions.contains_key(row), &format!("no decision {row}"))?;
    }
    ensure(case.why.ends_with('.'), "no derivation")?;
    let other = case.otherwise;
    ensure(
        other.is_empty() || other.ends_with('.'),
        "the alternative is no sentence",
    )?;
    let choice = |row| {
        decisions
            .get(row)
            .is_some_and(|basis| basis.contains("Choice"))
    };
    let told = !other.is_empty() || !case.rows.iter().any(choice);
    ensure(told, "a Choice without its alternative")?;
    input(
        &case.series,
        FOREIGN.contains(&case.name),
        MALFORMED.contains(&case.name),
    )?;
    answer(&case.ask, &case.expect)
}

#[test]
fn cases_are_well_formed() {
    let mut names = BTreeSet::new();
    let mut faults = Vec::new();
    for case in cases() {
        if let Err(fault) = check(case) {
            faults.push(format!("{}: {fault}", case.name));
        }
        if !names.insert(case.name) {
            faults.push(format!("{}: the name is taken", case.name));
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
}

/// A seed of `fuzz/fuzz_targets/series.rs` is 3, the index of its first case in two
/// bytes and the number of cases after that one.
#[test]
fn the_seeds_of_the_fuzz_target_hold_every_case() {
    let seeds = concat!(env!("CARGO_MANIFEST_DIR"), "/../fuzz/seeds/series");
    let mut asked = BTreeSet::new();
    for entry in std::fs::read_dir(seeds).unwrap() {
        let path = entry.unwrap().path();
        if !path.to_str().unwrap().contains("cases-") {
            continue;
        }
        let Ok([3, low, high, more @ 0..16]) = <[u8; 4]>::try_from(std::fs::read(&path).unwrap())
        else {
            panic!("{} is no run of cases", path.display());
        };
        let first = usize::from(u16::from_le_bytes([low, high]));
        asked.extend(first..=first + usize::from(more));
    }
    let all: BTreeSet<_> = (0..cases().count()).collect();
    assert_eq!(asked, all);
}

/// The two lists hold no case that would pass without them.
#[test]
fn exceptions_are_needed() {
    for name in MALFORMED {
        let case = cases().find(|case| case.name == name);
        let case = case.unwrap_or_else(|| panic!("no case {name}"));
        assert!(input(&case.series, true, false).is_err(), "{name}");
    }
    for name in FOREIGN {
        let case = cases().find(|case| case.name == name);
        let case = case.unwrap_or_else(|| panic!("no case {name}"));
        assert!(input(&case.series, false, false).is_err(), "{name}");
    }
}

#[test]
fn every_rule_has_a_case() {
    let documents = [
        section(PROFILE, "Overrides"),
        section(ENGINE, "A series and its overrides"),
    ];
    let named: [BTreeSet<_>; 2] = [
        cases()
            .filter_map(|case| match case.rule {
                Rule::Profile(title) => Some(title),
                Rule::Engine(_) => None,
            })
            .collect(),
        cases()
            .filter_map(|case| match case.rule {
                Rule::Engine(title) => Some(title),
                Rule::Profile(_) => None,
            })
            .collect(),
    ];
    for (document, named) in documents.iter().zip(&named) {
        let titles = headings(document);
        assert!(!titles.is_empty());
        for title in titles {
            let covered = WITHOUT_RULES.contains(&title) || named.contains(title);
            assert!(covered, "no case for {title:?}");
        }
    }
}

/// A decision that is a Choice also has a case where the alternative would
/// answer something else.
#[test]
fn every_decision_has_a_case() {
    let decisions = decisions();
    assert_eq!(
        decisions.keys().copied().collect::<Vec<_>>(),
        (1..=22).collect::<Vec<u8>>()
    );
    for (row, basis) in decisions {
        let mut found = cases().filter(|case| case.rows.contains(&row)).peekable();
        assert!(found.peek().is_some(), "no case for decision {row}");
        if basis.contains("Choice") {
            let told = found.any(|case| !["", THE_SAME].contains(&case.otherwise));
            assert!(told, "decision {row} has no case with its alternative");
        }
    }
}

/// Each fault that `check` looks for is found in a case that has it.
#[test]
fn the_check_finds_faults() {
    let good = *cases()
        .find(|case| case.name == "page-1-of-3")
        .expect("the case exists");
    assert_eq!(check(&good), Ok(()));
    let listed = |overrides| Series {
        overrides: Overrides::Listed(overrides),
        ..good.series
    };
    const ITEM: Item = ("20240812T070000Z", "20240814T070000Z", "20240814T090000Z");
    let more = Some((ITEM.1, ITEM.0));
    let window = |page, cursor| Ask::Overlap("20240814T000000Z", "20240815T000000Z", page, cursor);
    const EARLY: Item = ("20240812T070000Z", "20240813T070000Z", "20240813T090000Z");
    let bad = [
        (
            "the name",
            Case {
                name: "Page 1",
                ..good
            },
        ),
        (
            "no rule \"The three rules\"",
            Case {
                rule: Rule::Profile("The three rules"),
                ..good
            },
        ),
        (
            "no rule \"Series examples\"",
            Case {
                rule: Rule::Engine("Series examples"),
                ..good
            },
        ),
        (
            "no decision 23",
            Case {
                rows: &[23],
                ..good
            },
        ),
        ("no derivation", Case { why: "", ..good }),
        (
            "the alternative is no sentence",
            Case {
                otherwise: "unfinished",
                ..good
            },
        ),
        (
            "an override has its key first",
            Case {
                series: listed(&["DTSTART:20240814T070000Z"]),
                ..good
            },
        ),
        (
            "the date in",
            Case {
                series: listed(&["RECURRENCE-ID:20240230T070000Z"]),
                ..good
            },
        ),
        (
            "property \"SUMMARY\"",
            Case {
                series: listed(&["RECURRENCE-ID:20240814T070000Z\nSUMMARY:x"]),
                ..good
            },
        ),
        (
            "a repeated property",
            Case {
                series: listed(&["RECURRENCE-ID:20240814T070000Z\nSEQUENCE:1\nSEQUENCE:2"]),
                ..good
            },
        ),
        (
            "the answer does not fit the question",
            Case {
                ask: Ask::Items,
                ..good
            },
        ),
        (
            "an item before the cursor",
            Case {
                ask: window(1, more),
                ..good
            },
        ),
        (
            "`more` is not the last item",
            Case {
                ask: window(2, None),
                ..good
            },
        ),
        (
            "`more` is not the last item",
            Case {
                expect: Expect::Page(&[ITEM], Some((ITEM.0, ITEM.1))),
                ..good
            },
        ),
        (
            "an item outside the window",
            Case {
                expect: Expect::Page(&[EARLY], None),
                ..good
            },
        ),
        (
            "an end before its start",
            Case {
                expect: Expect::Page(&[(ITEM.0, ITEM.1, ITEM.0)], None),
                ..good
            },
        ),
        (
            "\"2024-08-12\" is no instant",
            Case {
                expect: Expect::Page(&[("2024-08-12", ITEM.1, ITEM.2)], None),
                ..good
            },
        ),
        (
            "items out of order",
            Case {
                ask: window(9, None),
                expect: Expect::Page(&[ITEM, ITEM], None),
                ..good
            },
        ),
        (
            "a key twice",
            Case {
                ask: window(9, None),
                expect: Expect::Page(&[ITEM, (ITEM.0, "20240814T080000Z", ITEM.2)], None),
                ..good
            },
        ),
        (
            "`next` is strict",
            Case {
                ask: Ask::Next(ITEM.1),
                expect: Expect::Found(ITEM.1),
                ..good
            },
        ),
        (
            "instants out of order",
            Case {
                ask: Ask::Unmatched,
                expect: Expect::Keys(&[ITEM.1, ITEM.0]),
                ..good
            },
        ),
        (
            "the zone \"America/New_York\"",
            Case {
                series: listed(&["RECURRENCE-ID;TZID=America/New_York:20240814T070000"]),
                ..good
            },
        ),
        (
            "a Choice without its alternative",
            Case {
                otherwise: "",
                ..good
            },
        ),
    ];
    for (reason, case) in &bad {
        let fault = check(case).expect_err(reason);
        assert!(fault.starts_with(reason), "{fault:?} is not {reason:?}");
    }
}
