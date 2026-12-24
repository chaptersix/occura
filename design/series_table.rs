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

/// A property line with a date, as DTSTART, or another one of an override.
fn property(line: &str, zone: &str) -> Result<(), String> {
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
            Some(("TZID", id)) => local = id == zone || id.contains('/'),
            Some(("RANGE", _)) if name == "RECURRENCE-ID" => {}
            _ => return Err(format!("parameter {parameter:?}")),
        }
    }
    let dates = match name {
        "RECURRENCE-ID" | "DTSTART" | "DTEND" | "RDATE" | "EXDATE" => true,
        "RRULE" | "DURATION" | "SEQUENCE" => false,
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

fn input(series: &Series) -> Result<(), String> {
    if let Some(master) = series.master {
        ensure(names(master.text)[0] == "DTSTART", "a master has DTSTART")?;
        for line in master.text.lines() {
            property(line, series.zone)?;
        }
    }
    match series.overrides {
        Overrides::Listed(overrides) => {
            for text in overrides {
                let names = names(text);
                ensure(names[0] == "RECURRENCE-ID", "an override has its key first")?;
                let distinct: BTreeSet<_> = names.iter().collect();
                ensure(distinct.len() == names.len(), "a repeated property")?;
                for line in text.lines() {
                    property(line, series.zone)?;
                }
            }
        }
        Overrides::Generated {
            count,
            first,
            step,
            rest,
        } => {
            instant(first)?;
            ensure(count > 0 && step >= 0, "count and step")?;
            for line in rest.lines() {
                property(line, series.zone)?;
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
        ensure(
            end == "-" || instant(end)? >= at.0,
            "an end before its start",
        )?;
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
        let meets = at.0 < to && (at.0 >= from || end == "-" || instant(end)? > from);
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
                property(line, "UTC")?;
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
    input(&case.series)?;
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

/// A decision that is a Choice also has a case that names what the alternative
/// would answer.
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
            let told = found.any(|case| !case.otherwise.is_empty());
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
        Case {
            name: "Page 1",
            ..good
        },
        Case {
            rule: Rule::Profile("The three rules"),
            ..good
        },
        Case {
            rule: Rule::Engine("Series examples"),
            ..good
        },
        Case {
            rows: &[23],
            ..good
        },
        Case { why: "", ..good },
        Case {
            otherwise: "unfinished",
            ..good
        },
        Case {
            series: listed(&["DTSTART:20240814T070000Z"]),
            ..good
        },
        Case {
            series: listed(&["RECURRENCE-ID:20240230T070000Z"]),
            ..good
        },
        Case {
            series: listed(&["RECURRENCE-ID:20240814T070000Z\nSUMMARY:x"]),
            ..good
        },
        Case {
            series: listed(&["RECURRENCE-ID:20240814T070000Z\nSEQUENCE:1\nSEQUENCE:2"]),
            ..good
        },
        Case {
            ask: Ask::Items,
            ..good
        },
        Case {
            ask: window(1, more),
            ..good
        },
        Case {
            ask: window(2, None),
            ..good
        },
        Case {
            expect: Expect::Page(&[ITEM], Some((ITEM.0, ITEM.1))),
            ..good
        },
        Case {
            expect: Expect::Page(&[EARLY], None),
            ..good
        },
        Case {
            expect: Expect::Page(&[(ITEM.0, ITEM.1, ITEM.0)], None),
            ..good
        },
        Case {
            expect: Expect::Page(&[("2024-08-12", ITEM.1, ITEM.2)], None),
            ..good
        },
        Case {
            ask: window(9, None),
            expect: Expect::Page(&[ITEM, ITEM], None),
            ..good
        },
        Case {
            ask: window(9, None),
            expect: Expect::Page(&[ITEM, (ITEM.0, "20240814T080000Z", ITEM.2)], None),
            ..good
        },
        Case {
            ask: Ask::Next(ITEM.1),
            expect: Expect::Found(ITEM.1),
            ..good
        },
        Case {
            ask: Ask::Unmatched,
            expect: Expect::Keys(&[ITEM.1, ITEM.0]),
            ..good
        },
    ];
    for (number, case) in bad.iter().enumerate() {
        assert!(check(case).is_err(), "fault {number} is not found");
    }
}
