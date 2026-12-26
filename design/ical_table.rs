//! The form of the calendar files in `corpus/written` and of their two tables, with
//! that of the files in `zones`.
//!
//! This test reads no calendar and needs neither the model nor Occura. It checks
//! that every rule of `docs/icalendar.md`, every fault of a rule in
//! `docs/rfc5545.md` and every Choice has a case, that the
//! files are the octets that were written, and that rows, lines and instants
//! are well formed. An answer can pass and be wrong.
// What the caller gives is in the table for its readers. The form needs the window.
#[allow(dead_code)]
#[path = "corpus/written/cases.rs"]
mod cases;
#[allow(dead_code)]
mod vtimezone_cases;

use cases::*;
use chrono::NaiveDateTime;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use vtimezone_cases::{Case as ZoneCase, Defined, Mode, Offset, Rest};

const PROFILE: &str = include_str!("../docs/icalendar.md");
/// The profile of the fragment, and its one section that is covered here.
const FRAGMENT: &str = include_str!("../docs/rfc5545.md");
const FAULTS_OF_A_RULE: &str = "The faults of a rule";
const OCTETS: &str = include_str!("corpus/written/octets.txt");
const ZONE_OCTETS: &str = include_str!("corpus/written/zones/octets.txt");

/// Sections that state no rule of their own. "Choices" is read by number. No case
/// has an allowance: see the unit tests of src/recurrence/ical and host/tests.
const WITHOUT_RULES: [&str; 7] = [
    "Reading calendar files",
    "Notation of the examples",
    "Choices",
    "Examples of rows",
    "The allowance of a file",
    "Observed product behaviour",
    "Not covered",
];

/// Words of each rule without a case, and why it has none.
const WITHOUT_CASE: [(&str, &str); 19] = [
    ("*Read* means that the value is used", "defines words"),
    ("E is VEVENT, T is VTODO", "defines words"),
    ("**Writing a file, scheduling messages", "no input is read"),
    ("**A file, a socket or a URL.**", "about the interface"),
    (
        "A content line has a **name**",
        "leads to the list after it",
    ),
    (
        "What else is examined depends on the place",
        "leads to the table after it",
    ),
    (
        "After the name of a property that is read, the line is cut",
        "leads to the grammar after it",
    ),
    (
        "A property that is read can have these faults",
        "leads to the list after it. The cases of the list test the order",
    ),
    (
        "In the row before the last, the lines of the fragment",
        "explains an example",
    ),
    (
        "In the third row the rule has a period for each day",
        "explains examples",
    ),
    (
        "These are the instants of file C",
        "leads to the list after it",
    ),
    ("* **The depot series.**", "derives the examples of file C"),
    ("* **The other onset.**", "derives the examples of file C"),
    (
        "Reading does no recurrence work",
        "the octets examined are counted by package R9",
    ),
    (
        "With a definition it also reads the lines",
        "about work. See the unit tests of src/recurrence/ical",
    ),
    (
        "The limits are those of one definition",
        "about work. See the unit tests of src/recurrence/ical",
    ),
    (
        "`BudgetExceeded` comes only from a query",
        "no case has a budget",
    ),
    (
        "* A zone from the resolver whose name contains",
        "a case can name only IANA zones. See tests/ical.rs",
    ),
    (
        "The reader hands each override on as text",
        "a case can name only IANA zones. See tests/ical.rs",
    ),
];

/// Words of each rule that waits for its case, with the package that writes the
/// case and removes the entry.
const WAITING_RULES: &[(&str, &str)] = &[];

/// The same for a Choice, by its number.
const WAITING_CHOICES: &[(u8, &str)] = &[];

fn written() -> impl Iterator<Item = &'static Case> {
    ALL.iter().flat_map(|part| part.iter())
}

fn zone_cases() -> impl Iterator<Item = &'static ZoneCase> {
    vtimezone_cases::ALL.iter().flat_map(|part| part.iter())
}

/// Those of both tables.
fn cases() -> impl Iterator<Item = &'static Case> {
    written().chain(zone_cases().map(|zoned| &zoned.case))
}

/// The folders of the two tables. No name is in both.
fn folders() -> [PathBuf; 2] {
    let written = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus/written");
    let zones = written.join("zones");
    [written, zones]
}

/// A table row, list item, paragraph or formula, with its section and with one
/// blank for each run of white space.
struct Unit {
    section: &'static str,
    text: String,
}

fn units() -> Vec<Unit> {
    let mut units = units_of(PROFILE);
    units.retain(|unit| !WITHOUT_RULES.contains(&unit.section));
    let rules = units_of(FRAGMENT).into_iter();
    units.extend(rules.filter(|unit| unit.section == FAULTS_OF_A_RULE));
    units
}

fn units_of(profile: &'static str) -> Vec<Unit> {
    let mut units = Vec::new();
    let mut section = "";
    let mut open = String::new();
    let mut table: Option<&str> = None;
    let mut formula = false;
    let mut close = |section, text: &mut String| {
        let words: Vec<_> = text.split_whitespace().collect();
        if !words.is_empty() {
            let text = words.join(" ");
            units.push(Unit { section, text });
        }
        text.clear();
    };
    for line in profile.lines() {
        let number = line
            .trim_start()
            .trim_start_matches(|c: char| c.is_ascii_digit());
        let item = line.trim_start().starts_with("* ")
            || number.len() < line.trim_start().len() && number.starts_with(". ");
        if line.starts_with("```") {
            formula = !formula;
            continue;
        }
        if formula {
            open += line;
            open.push(' ');
        } else if line.starts_with('#') {
            close(section, &mut open);
            section = line.trim_matches(['#', ' ']);
            table = None;
        } else if line.trim_start().starts_with('|') {
            // A table can stand in a list item.
            let line = line.trim_start();
            close(section, &mut open);
            let Some(head) = table else {
                table = Some(line);
                continue;
            };
            // A table of inputs holds examples.
            if !line.starts_with("|---")
                && !["| Input", "| RRULE"]
                    .iter()
                    .any(|name| head.starts_with(name))
            {
                open = line.into();
                close(section, &mut open);
            }
        } else {
            table = None;
            if line.trim().is_empty() || item {
                close(section, &mut open);
            }
            open += line;
            open.push(' ');
        }
    }
    close(section, &mut open);
    units
}

/// The place of the one unit that has these words.
fn unit(units: &[Unit], words: &str) -> Result<usize, String> {
    let mut found = (0..units.len()).filter(|&at| units[at].text.contains(words));
    match (found.next(), found.next()) {
        (Some(at), None) => Ok(at),
        (None, _) => Err(format!("no rule {words:?}")),
        _ => Err(format!("more than one rule {words:?}")),
    }
}

/// The numbers in the first table of "Choices".
fn choices() -> BTreeSet<u8> {
    let lines = PROFILE.lines().skip_while(|line| *line != "## Choices");
    let rows = lines
        .skip_while(|line| !line.starts_with('|'))
        .take_while(|line| line.starts_with('|'));
    rows.filter_map(|row| row.split('|').nth(1)?.trim().parse().ok())
        .collect()
}

fn octets(case: &Case) -> Result<Vec<u8>, String> {
    let Source::Described(parts, length) = case.source else {
        let paths = folders().map(|folder| folder.join(format!("{}.ics", case.name)));
        let found = paths.iter().find_map(|path| std::fs::read(path).ok());
        return found.ok_or("no file".into());
    };
    let mut octets = Vec::with_capacity(length);
    for part in parts {
        match *part {
            Part::Once(text) => octets.extend_from_slice(text.as_bytes()),
            Part::Times(count, text) => {
                (0..count).for_each(|_| octets.extend_from_slice(text.as_bytes()))
            }
            Part::Ff(count) => octets.resize(octets.len() + count, 0xff),
        }
    }
    ensure(
        octets.len() == length,
        &format!("{} octets and not {length}", octets.len()),
    )?;
    Ok(octets)
}

/// Unfolded lines that are not empty, by the number of their first line.
fn lines(octets: &[u8]) -> BTreeMap<usize, Vec<u8>> {
    let octets = octets.strip_prefix(b"\xef\xbb\xbf").unwrap_or(octets);
    let mut lines: Vec<(usize, Vec<u8>)> = Vec::new();
    for (at, line) in octets.split_inclusive(|octet| *octet == b'\n').enumerate() {
        let line = match line.strip_suffix(b"\n") {
            Some(line) => line.strip_suffix(b"\r").unwrap_or(line),
            None => line,
        };
        match (line, lines.last_mut()) {
            ([b' ' | b'\t', rest @ ..], Some(last)) => last.1.extend_from_slice(rest),
            _ => lines.push((at + 1, line.to_vec())),
        }
    }
    lines.retain(|line| !line.1.is_empty());
    lines.into_iter().collect()
}

fn is(line: &[u8], text: &str) -> bool {
    line.eq_ignore_ascii_case(text.as_bytes())
}

fn component(kind: Kind) -> &'static str {
    match kind {
        Kind::Event => "BEGIN:VEVENT",
        Kind::Todo => "BEGIN:VTODO",
        Kind::Journal => "BEGIN:VJOURNAL",
    }
}

fn ensure(holds: bool, fault: &str) -> Result<(), String> {
    holds.then_some(()).ok_or(fault.into())
}

fn instant(text: &str) -> Result<NaiveDateTime, String> {
    NaiveDateTime::parse_from_str(text, "%Y%m%dT%H%M%SZ")
        .ok()
        .filter(|_| text.len() == 16)
        .ok_or(format!("{text:?} is no instant"))
}

/// The class and the reason stand together somewhere in the profile.
fn named(fault: Fault) -> Result<(), String> {
    let text = match fault {
        Fault::Invalid("") => return Ok(()),
        Fault::Invalid(reason) => format!("`Invalid({reason})`"),
        Fault::Unsupported(reason) => format!("`Unsupported({reason})`"),
        Fault::InputLimit => "`InputLimit`".into(),
        Fault::MissingZone => "`MissingZone`".into(),
        Fault::Unsynchronized => "`Unsynchronized`".into(),
        // An error of the resolver, or of the policy of the caller.
        Fault::OutOfRange | Fault::MissingTime => return Ok(()),
    };
    let known = PROFILE.contains(&text)
        || FRAGMENT.contains(&text)
        || FRAGMENT.contains(&text.replace('(', "(Reason::"));
    ensure(known, &format!("no error {text}"))
}

fn place((fault, line, at): Place, lines: &BTreeMap<usize, Vec<u8>>) -> Result<(), String> {
    named(fault)?;
    let found = lines.get(&line).map_or(&[][..], |line| line);
    if at.is_empty() {
        let nothing = line == 1 && std::str::from_utf8(found).map_or(true, str::is_empty);
        return ensure(nothing, "a fault without the text of its line");
    }
    ensure(
        found.starts_with(at.as_bytes()),
        &format!("line {line} does not begin with {at:?}"),
    )
}

fn items(items: &[Item], window: (&str, &str)) -> Result<(), String> {
    let (from, to) = (instant(window.0)?, instant(window.1)?);
    ensure(from < to, "an empty window")?;
    let mut last = None;
    let mut keys = BTreeSet::new();
    for &(key, start, end) in items {
        let (key, start, end) = (instant(key)?, instant(start)?, instant(end)?);
        ensure(end >= start, "an end before its start")?;
        ensure(
            start < to && (start >= from || end > from),
            "an item outside the window",
        )?;
        ensure(last < Some((start, key)), "items out of order")?;
        ensure(keys.insert(key), "a key twice")?;
        last = Some((start, key));
    }
    Ok(())
}

/// The line is in a VTIMEZONE that is directly in an object.
fn in_a_definition(at: usize, lines: &BTreeMap<usize, Vec<u8>>) -> bool {
    let mut open: Vec<&[u8]> = Vec::new();
    for (number, line) in lines {
        if line.len() > 6 && is(&line[..6], "BEGIN:") {
            open.push(&line[6..]);
        }
        if *number == at {
            return open.get(1).is_some_and(|name| is(name, "VTIMEZONE"));
        }
        if line.len() > 4 && is(&line[..4], "END:") {
            open.pop();
        }
    }
    false
}

/// A fault of a definition can stand before the row, if `defines`.
fn row(
    row: &Row,
    defines: bool,
    window: (&str, &str),
    lines: &BTreeMap<usize, Vec<u8>>,
) -> Result<(), String> {
    let begin = component(row.kind);
    let found = lines.get(&row.line).is_some_and(|line| is(line, begin));
    ensure(found, &format!("line {} is no {begin}", row.line))?;
    let objects: Vec<_> = lines
        .iter()
        .filter(|line| is(line.1, "BEGIN:VCALENDAR"))
        .map(|line| *line.0)
        .collect();
    let object = objects.iter().filter(|begin| **begin < row.line).count();
    ensure(object == row.object, "the number of the object")?;
    let end = objects.get(object).copied().unwrap_or(usize::MAX);
    let method = lines
        .range(objects[object - 1]..end)
        .find(|line| line.1.len() > 6 && is(&line.1[..6], "METHOD"))
        .map(|line| String::from_utf8_lossy(line.1).into_owned());
    let method = method.as_deref().and_then(|line| line.split_once(':'));
    ensure(
        method.map(|line| line.1) == row.method,
        "the METHOD of the object",
    )?;
    ensure(
        row.uid.is_some() || matches!(row.gives, Gives::Fails(_)),
        "a series without a UID",
    )?;
    match row.gives {
        Gives::Items(found) => items(found, window),
        Gives::KnownEmpty => Ok(()),
        Gives::Fails(fault) => {
            let from = match defines && in_a_definition(fault.1, lines) {
                true => objects[object - 1],
                false => row.line,
            };
            ensure(fault.1 >= from && fault.1 < end, "a fault outside the row")?;
            place(fault, lines)
        }
    }
}

fn check(case: &Case, units: &[Unit]) -> Result<(), String> {
    check_in(case, false, units)
}

fn check_in(case: &Case, defines: bool, units: &[Unit]) -> Result<(), String> {
    let kebab = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
    ensure(
        !case.name.is_empty() && case.name.chars().all(kebab),
        "the name",
    )?;
    ensure(!case.rules.is_empty(), "no rule named")?;
    for words in case.rules {
        unit(units, words)?;
    }
    let known = choices();
    for number in case.choices {
        ensure(known.contains(number), &format!("no Choice {number}"))?;
    }
    ensure(case.why.ends_with('.'), "no derivation")?;
    let told = case.otherwise.ends_with('.');
    ensure(
        told || case.otherwise.is_empty(),
        "the alternative is no sentence",
    )?;
    ensure(
        told != case.choices.is_empty(),
        "a Choice and its alternative go together",
    )?;
    let lines = lines(&octets(case)?);
    let window = case.setting.window;
    items(&[], window)?;
    let rows = match case.expect {
        Expect::Stream(fault) => return place(fault, &lines),
        Expect::Rows(rows) => rows,
        Expect::WithoutUid { count, first, then } => {
            for at in 0..count {
                let begins = lines.get(&(first + 2 * at));
                let begins = begins.is_some_and(|line| is(line, "BEGIN:VEVENT"));
                ensure(begins, "a row without a UID begins elsewhere")?;
            }
            let after = then.first().is_none_or(|row| row.line >= first + 2 * count);
            ensure(after, "rows out of order")?;
            then
        }
    };
    ensure(
        rows.windows(2).all(|pair| pair[0].line < pair[1].line),
        "rows out of order",
    )?;
    rows.iter()
        .try_for_each(|found| row(found, defines, window, &lines))
}

/// Unix seconds, and an offset that a UTC-OFFSET can have.
fn offset((at, offset): Offset) -> Result<(i64, i32), String> {
    ensure(offset.abs() < 86_400, "an offset of a day")?;
    Ok((instant(at)?.and_utc().timestamp(), offset))
}

/// The form of a table, and the version that its text gives. That the changes are
/// those of the file is not checked.
fn defined(zone: &Defined, lines: &BTreeMap<usize, Vec<u8>>) -> Result<(), String> {
    let mut object = 0;
    let holds = |(number, line): (&usize, &Vec<u8>)| {
        object += usize::from(is(line, "BEGIN:VCALENDAR"));
        object == zone.object && is(line, "BEGIN:VTIMEZONE") && in_a_definition(*number, lines)
    };
    ensure(lines.iter().any(holds), "a zone without a definition")?;
    ensure(!zone.name.is_empty(), "a zone without a name")?;
    ensure(zone.first.abs() < 86_400, "an offset of a day")?;
    let mut text = zone.first.to_string();
    let (mut before, mut last) = (zone.first, None);
    let first = instant("00010101T000000Z")?.and_utc().timestamp();
    for change in zone.changes {
        let (at, to) = offset(*change)?;
        ensure(at > first, "a change at the first second")?;
        ensure(to != before, "a change that repeats the offset")?;
        let spaced = last.is_none_or(|last| at - last >= 172_800);
        ensure(spaced, "changes less than 48 hours apart")?;
        text += &format!(";{at},{to}");
        (before, last) = (to, Some(at));
    }
    match zone.rest {
        Rest::Nothing(version) => {
            let found = format!("vtimezone-{:016x}", hash(text.as_bytes()));
            ensure(found == version, "the version")
        }
        Rest::Continues(later) => {
            ensure(!later.is_empty(), "nothing after the listed changes")?;
            for next in later {
                let (at, _) = offset(*next)?;
                ensure(last < Some(at), "offsets out of order")?;
                last = Some(at);
            }
            Ok(())
        }
    }
}

fn check_zones(zoned: &ZoneCase, units: &[Unit]) -> Result<(), String> {
    let defines = zoned.mode != Mode::ResolverOnly;
    check_in(&zoned.case, defines, units)?;
    let lines = lines(&octets(&zoned.case)?);
    let gives = |row: &Row| !matches!(row.gives, Gives::Fails(_));
    let gives = matches!(zoned.case.expect, Expect::Rows(rows) if rows.iter().any(gives));
    ensure(
        zoned.zones.is_empty() || defines && gives,
        "a zone that no row takes",
    )?;
    let mut names = BTreeSet::new();
    for zone in zoned.zones {
        defined(zone, &lines)?;
        ensure(names.insert((zone.object, zone.name)), "a zone twice")?;
    }
    Ok(())
}

#[test]
fn cases_are_well_formed() {
    let units = units();
    let mut names = BTreeSet::new();
    let mut faults = Vec::new();
    let checked = written().map(|case| (case, check(case, &units)));
    let zones = zone_cases().map(|zoned| (&zoned.case, check_zones(zoned, &units)));
    for (case, result) in checked.chain(zones) {
        if let Err(fault) = result {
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
    let units = units();
    let mut open: BTreeSet<_> = (0..units.len()).collect();
    for words in cases().flat_map(|case| case.rules) {
        open.remove(&unit(&units, words).unwrap());
    }
    for (words, reason) in WITHOUT_CASE {
        let at = unit(&units, words).unwrap();
        assert!(
            !reason.is_empty() && open.remove(&at),
            "{words:?} has a case"
        );
    }
    for (words, package) in WAITING_RULES {
        let at = unit(&units, words).unwrap();
        assert!(
            !package.is_empty() && open.remove(&at),
            "{words:?} waits for nothing"
        );
    }
    let open: Vec<_> = open
        .iter()
        .map(|&at| format!("{}: {}", units[at].section, units[at].text))
        .collect();
    assert!(open.is_empty(), "no case for\n{}", open.join("\n"));
}

/// Every Choice has a case, and one where the alternative answers something else.
#[test]
fn every_choice_has_a_case() {
    let numbers = choices();
    assert_eq!(numbers, (1..=64).collect());
    for (number, package) in WAITING_CHOICES {
        let waits = !cases().any(|case| case.choices.contains(number));
        assert!(
            !package.is_empty() && waits && numbers.contains(number),
            "Choice {number} waits for nothing"
        );
    }
    let waiting = |number| WAITING_CHOICES.iter().any(|entry| entry.0 == number);
    for number in numbers.into_iter().filter(|number| !waiting(*number)) {
        let mut found = cases().filter(|case| case.choices.contains(&number));
        // The profile says that a limit of 65,536 dates could never be reached.
        let differs = found.any(|case| !case.otherwise.starts_with("The same") || number == 40);
        assert!(
            differs,
            "no case tells Choice {number} from its alternative"
        );
    }
}

/// The lines of [`READ`] are lines of the file of a case that gives rows. That
/// none is left out is not checked.
fn reads((name, begin, given): &Read) -> Result<(), String> {
    let case = cases().find(|case| case.name == *name).ok_or("no case")?;
    ensure(!matches!(case.expect, Expect::Stream(_)), "no rows")?;
    let lines = lines(&octets(case)?);
    let kinds = [Kind::Event, Kind::Todo, Kind::Journal];
    let first = lines.get(begin).ok_or("no line")?;
    let begins = kinds.iter().any(|kind| is(first, component(*kind)));
    ensure(begins, "no component that is read")?;
    let Some(given) = given else {
        let mut after = lines.range(begin..).map(|line| line.1);
        let bad = after.any(|line| std::str::from_utf8(line).is_err());
        return ensure(bad, "every line is UTF-8");
    };
    let [(from, _), .., (_, last)] = given else {
        return Err("fewer than two lines".into());
    };
    ensure(from == begin, "the first line")?;
    let end = String::from_utf8_lossy(first).replacen("BEGIN", "END", 1);
    ensure(is(last.as_bytes(), &end), "the last line")?;
    let ordered = given.windows(2).all(|pair| pair[0].0 < pair[1].0);
    ensure(ordered, "lines out of order")?;
    let found =
        |(at, text): &&(usize, &str)| lines.get(at).is_none_or(|line| line != text.as_bytes());
    match given.iter().find(found) {
        Some((at, _)) => Err(format!("line {at} is another")),
        None => Ok(()),
    }
}

#[test]
fn lines_that_a_caller_reads_are_in_the_files() {
    for read in READ {
        assert_eq!(reads(read), Ok(()), "{} {}", read.0, read.1);
    }
    let (name, begin, Some(given)) = READ[0] else {
        panic!("the first gives lines");
    };
    let bad: [(&str, Read); 8] = [
        ("no case", ("no-such-case", begin, None)),
        ("no rows", ("end-of-an-event-without-a-colon", begin, None)),
        ("no component that is read", (name, begin + 1, None)),
        ("every line is UTF-8", (name, begin, None)),
        ("the first line", (name, begin, Some(&given[1..]))),
        ("the last line", (name, begin, Some(&given[..5]))),
        ("fewer than two lines", (name, begin, Some(&given[..1]))),
        (
            "line 6 is another",
            (
                name,
                begin,
                Some(&[(4, "BEGIN:VEVENT"), (6, "@example.com"), (17, "end:vevent")]),
            ),
        ),
    ];
    for (reason, read) in &bad {
        assert_eq!(reads(read), Err(reason.to_string()));
    }
}

/// The names in the first cell of a row are all in the files of its cases. For a
/// property of a component that holds for each of the three types.
#[test]
fn every_name_is_in_a_file() {
    let units = units();
    let mut missing = Vec::new();
    for (at, row) in units.iter().enumerate() {
        let cells: Vec<_> = row.text.split('|').map(str::trim).collect();
        let types = match row.section {
            "Component properties" if cells.len() > 5 => {
                vec!["BEGIN:VEVENT", "BEGIN:VTODO", "BEGIN:VJOURNAL"]
            }
            "Parameters by name" | "Components by name" | "Calendar properties"
                if cells.len() > 2 =>
            {
                vec![""]
            }
            _ => continue,
        };
        let names = cells[1].split(|c: char| !c.is_ascii_uppercase() && c != '-');
        let names: Vec<_> = names
            .filter(|name| name.len() > 1 && !["RFC", "X-"].contains(name))
            .collect();
        let mut seen = BTreeSet::new();
        let quotes = |case: &&Case| case.rules.iter().any(|words| unit(&units, words) == Ok(at));
        for case in cases().filter(quotes) {
            let mut kind = String::new();
            for line in lines(&octets(case).unwrap()).values() {
                let line = String::from_utf8_lossy(line).to_ascii_uppercase();
                if ["BEGIN:VEVENT", "BEGIN:VTODO", "BEGIN:VJOURNAL"].contains(&line.as_str()) {
                    kind = line.clone();
                }
                for name in &names {
                    let whole = |part: &str| part == *name;
                    let split = |c: char| !c.is_ascii_uppercase() && c != '-';
                    let first = line.split(split).next().is_some_and(whole);
                    if types[0].is_empty() && line.split(split).any(whole) {
                        seen.insert((String::new(), *name));
                    } else if first {
                        seen.insert((kind.clone(), *name));
                    }
                }
            }
        }
        for kind in types {
            for name in &names {
                if !seen.contains(&(kind.to_string(), *name)) {
                    missing.push(format!("{}: {name} {kind}", row.section));
                }
            }
        }
    }
    assert!(missing.is_empty(), "no file for\n{}", missing.join("\n"));
}

fn hash(octets: &[u8]) -> u64 {
    octets.iter().fold(0xcbf2_9ce4_8422_2325, |hash, octet| {
        (hash ^ u64::from(*octet)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// Each stored file is in its table and in `octets.txt`, and nothing else is.
/// Git, an editor or a formatter that changes one octet fails here.
#[test]
fn files_are_the_octets_that_were_written() {
    let [written_in, zones_in] = folders();
    same_octets(written_in, OCTETS, "corpus/written", written());
    let zones = zone_cases().map(|zoned| &zoned.case);
    same_octets(zones_in, ZONE_OCTETS, "corpus/written/zones", zones);
}

fn same_octets(
    folder: PathBuf,
    octets: &str,
    place: &str,
    cases: impl Iterator<Item = &'static Case>,
) {
    let listed: BTreeSet<String> = octets.lines().map(str::to_string).collect();
    let mut found = BTreeSet::new();
    for entry in std::fs::read_dir(folder).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|end| end == "ics") {
            let octets = std::fs::read(&path).unwrap();
            let name = path.file_name().unwrap().to_str().unwrap();
            found.insert(format!("{name} {} {:016x}", octets.len(), hash(&octets)));
        }
    }
    assert_eq!(found, listed);
    let stored = cases.filter(|case| matches!(case.source, Source::Stored));
    let stored: BTreeSet<_> = stored.map(|case| format!("{}.ics", case.name)).collect();
    let names = listed.iter().filter_map(|line| line.split(' ').next());
    assert_eq!(stored, names.map(str::to_string).collect());
    let attributes = include_str!("../.gitattributes");
    let line = format!("design/{place}/*.ics -text");
    assert!(attributes.lines().any(|found| found == line));
}

/// All addresses in the files are invented.
#[test]
fn files_name_nobody() {
    for case in cases() {
        let text = String::from_utf8_lossy(&octets(case).unwrap()).into_owned();
        for (at, _) in text.match_indices('@') {
            assert!(text[at..].starts_with("@example.com"), "{}", case.name);
        }
        for (at, _) in text.match_indices("://") {
            assert!(text[at..].starts_with("://example.com/"), "{}", case.name);
        }
    }
}

/// Each fault that `check` looks for is found in a case that has it.
#[test]
fn the_check_finds_faults() {
    let units = units();
    let case = |name| {
        *cases()
            .find(|case| case.name == name)
            .expect("the case exists")
    };
    let good = case("last-of-equal-overrides");
    assert_eq!(check(&good, &units), Ok(()));
    let choice = case("two-masters");
    let Expect::Rows([first]) = good.expect else {
        panic!("one row");
    };
    let with = |row: Row| Case {
        expect: Expect::Rows(Box::leak(Box::new([row]))),
        ..good
    };
    let gives = |gives| with(Row { gives, ..*first });
    const A: Item = ("20250114T083000Z", "20250114T083000Z", "20250114T091500Z");
    const B: Item = ("20250121T083000Z", "20250121T083000Z", "20250121T091500Z");
    let stream = |fault| Case {
        expect: Expect::Stream(fault),
        ..good
    };
    let structure = Fault::Invalid("IcalStructure");
    let bad = [
        (
            "the name",
            Case {
                name: "Bare LF",
                ..good
            },
        ),
        (
            "no file",
            Case {
                name: "no-such-file",
                ..good
            },
        ),
        ("no rule named", Case { rules: &[], ..good }),
        (
            "no rule \"no such words\"",
            Case {
                rules: &["no such words"],
                ..good
            },
        ),
        (
            "more than one rule \"the\"",
            Case {
                rules: &["the"],
                ..good
            },
        ),
        (
            "no Choice 65",
            Case {
                choices: &[65],
                otherwise: "Other.",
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
            "a Choice and its alternative",
            Case {
                otherwise: "",
                ..choice
            },
        ),
        (
            "a Choice and its alternative",
            Case {
                otherwise: "Other.",
                ..good
            },
        ),
        (
            "3 octets and not 4",
            Case {
                source: Source::Described(&[Part::Once("X"), Part::Ff(2)], 4),
                ..good
            },
        ),
        (
            "no error `Invalid(IcalStructur)`",
            stream((Fault::Invalid("IcalStructur"), 1, "BEGIN")),
        ),
        (
            "no error `Unsupported(IcalStructure)`",
            stream((Fault::Unsupported("IcalStructure"), 1, "BEGIN")),
        ),
        (
            "line 2 does not begin with \"BEGIN\"",
            stream((structure, 2, "BEGIN")),
        ),
        (
            "line 99 does not begin with \"BEGIN\"",
            stream((structure, 99, "BEGIN")),
        ),
        ("a fault without the text", stream((structure, 1, ""))),
        ("line 5 is no BEGIN:VEVENT", with(Row { line: 5, ..*first })),
        (
            "line 4 is no BEGIN:VTODO",
            with(Row {
                kind: Kind::Todo,
                ..*first
            }),
        ),
        (
            "the number of the object",
            with(Row {
                object: 2,
                ..*first
            }),
        ),
        (
            "the METHOD of the object",
            with(Row {
                method: Some("ADD"),
                ..*first
            }),
        ),
        (
            "a series without a UID",
            with(Row {
                uid: None,
                ..*first
            }),
        ),
        (
            "a fault outside the row",
            gives(Gives::Fails((structure, 1, "BEGIN"))),
        ),
        (
            "line 9 does not begin",
            gives(Gives::Fails((structure, 9, "DTEND"))),
        ),
        (
            "\"2025-01-14\" is no instant",
            gives(Gives::Items(&[("2025-01-14", A.1, A.2)])),
        ),
        (
            "\"20250230T083000Z\" is no instant",
            gives(Gives::Items(&[("20250230T083000Z", A.1, A.2)])),
        ),
        (
            "an end before its start",
            gives(Gives::Items(&[(A.0, B.1, A.2)])),
        ),
        ("items out of order", gives(Gives::Items(&[B, A]))),
        ("a key twice", gives(Gives::Items(&[A, (A.0, B.1, B.2)]))),
        (
            "an item outside the window",
            Case {
                setting: Setting {
                    window: (A.2, B.0),
                    ..good.setting
                },
                ..good
            },
        ),
        (
            "an empty window",
            Case {
                setting: Setting {
                    window: (A.0, A.0),
                    ..good.setting
                },
                ..good
            },
        ),
        (
            "rows out of order",
            Case {
                expect: Expect::Rows(Box::leak(Box::new([*first, *first]))),
                ..good
            },
        ),
        (
            "a row without a UID begins elsewhere",
            Case {
                expect: Expect::WithoutUid {
                    count: 2,
                    first: 4,
                    then: &[],
                },
                ..good
            },
        ),
        (
            "rows out of order",
            Case {
                expect: Expect::WithoutUid {
                    count: 1,
                    first: 4,
                    then: Box::leak(Box::new([*first])),
                },
                ..good
            },
        ),
    ];
    for (reason, case) in &bad {
        let fault = check(case, &units).expect_err(reason);
        assert!(fault.starts_with(reason), "{fault:?} is not {reason:?}");
    }
}

/// The same for what `check_zones` adds.
#[test]
fn the_check_of_zones_finds_faults() {
    let units = units();
    let zoned = |name| {
        *zone_cases()
            .find(|zoned| zoned.case.name == name)
            .expect("the case exists")
    };
    let good = zoned("definition-of-an-unknown-name");
    assert_eq!(check_zones(&good, &units), Ok(()));
    let [depot] = good.zones else {
        panic!("one zone");
    };
    let with = |zone: Defined| ZoneCase {
        zones: Box::leak(Box::new([zone])),
        ..good
    };
    const A: Offset = ("20241027T010000Z", 3600);
    const B: Offset = ("20250330T010000Z", 7200);
    let changes = |changes| with(Defined { changes, ..*depot });
    let later = |later| {
        with(Defined {
            rest: Rest::Continues(later),
            ..*depot
        })
    };
    let faulty = zoned("faulty-definition-is-not-replaced");
    assert_eq!(check_zones(&faulty, &units), Ok(()));
    let bad = [
        (
            "a fault outside the row",
            ZoneCase {
                mode: Mode::ResolverOnly,
                ..faulty
            },
        ),
        (
            "a zone that no row takes",
            ZoneCase {
                zones: good.zones,
                ..faulty
            },
        ),
        (
            "a zone that no row takes",
            ZoneCase {
                mode: Mode::ResolverOnly,
                ..good
            },
        ),
        (
            "a zone twice",
            ZoneCase {
                zones: Box::leak(Box::new([*depot, *depot])),
                ..good
            },
        ),
        (
            "a zone without a definition",
            with(Defined {
                object: 2,
                ..*depot
            }),
        ),
        (
            "a zone without a name",
            with(Defined { name: "", ..*depot }),
        ),
        (
            "an offset of a day",
            with(Defined {
                first: 86_400,
                ..*depot
            }),
        ),
        ("an offset of a day", changes(&[(A.0, -86_400)])),
        (
            "a change at the first second",
            changes(&[("00010101T000000Z", 0)]),
        ),
        ("a change that repeats the offset", changes(&[(A.0, 7200)])),
        (
            "a change that repeats the offset",
            changes(&[A, (B.0, 3600)]),
        ),
        (
            "changes less than 48 hours apart",
            changes(&[A, ("20241029T005959Z", 7200)]),
        ),
        (
            "changes less than 48 hours apart",
            changes(&[(B.0, 3600), (A.0, 7200)]),
        ),
        ("the version", changes(&[A])),
        ("nothing after the listed changes", later(&[])),
        ("offsets out of order", later(&[B])),
    ];
    for (reason, zoned) in &bad {
        let fault = check_zones(zoned, &units).expect_err(reason);
        assert!(fault.starts_with(reason), "{fault:?} is not {reason:?}");
    }
}
