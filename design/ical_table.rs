//! The form of the calendar files in `corpus/written` and of their table.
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

use cases::*;
use chrono::NaiveDateTime;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

const PROFILE: &str = include_str!("../docs/icalendar.md");
/// The profile of the fragment, and its one section that is covered here.
const FRAGMENT: &str = include_str!("../docs/rfc5545.md");
const FAULTS_OF_A_RULE: &str = "The faults of a rule";
const OCTETS: &str = include_str!("corpus/written/octets.txt");

/// Sections that state no rule of their own. "Choices" is read by number.
const WITHOUT_RULES: [&str; 6] = [
    "Reading calendar files",
    "Notation of the examples",
    "Choices",
    "Examples of rows",
    "Observed product behaviour",
    "Not covered",
];

/// Words of each rule without a case, and why it has none.
const WITHOUT_CASE: [(&str, &str); 11] = [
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
        "Reading does no recurrence work",
        "the octets examined are counted by package R9",
    ),
    (
        "`BudgetExceeded` comes only from a query",
        "no case has a budget",
    ),
];

/// Words of each rule that waits for its case, with the package that writes the
/// case and removes the entry.
const WAITING_RULES: &[(&str, &str)] = &[
    ("**Specified, not implemented.** A", "Z3"),
    ("The caller selects one", "Z3"),
    ("| *resolver only*, the", "Z3"),
    ("| *unknown names* | That", "Z3"),
    ("| *always* | That of the", "Z3"),
    ("* Any other error of the", "Z3"),
    ("* A definition with a fault", "Z3"),
    ("* A definition that no", "Z3"),
    ("* Definitions serve only", "Z3"),
    ("* A floating or DATE value", "Z3"),
    ("* The mode changes nothing", "Z3"),
    ("**The name of a definition**", "Z3"),
    ("The value is TEXT, decoded", "Z3"),
    ("A definition is read when", "Z3"),
    ("| TZID | VTIMEZONE | TEXT", "Z3"),
    ("| DTSTART | Observance", "Z3"),
    ("| TZOFFSETFROM, TZOFFSETTO", "Z3"),
    ("| RRULE | Observance |", "Z3"),
    ("| RDATE | Observance |", "Z3"),
    ("| EXDATE, EXRULE | Observance", "Z3"),
    ("| TZNAME, COMMENT, LAST-MODIFIED,", "Z3"),
    ("**An offset** is `+` or", "Z3"),
    ("**DTSTART and RDATE** hold", "Z3"),
    ("1. it ends in `Z` or `z`:", "Z3"),
    ("2. it is not eight digits,", "Z3"),
    ("3. its seconds are 60:", "Z3"),
    ("4. there is no such date", "Z3"),
    ("**The RRULE** has [the", "Z3"),
    ("**The faults of a definition**", "Z3"),
    ("1. it comes after the 4,096th", "Z3"),
    ("2. it is malformed, or", "Z3"),
    ("3. it is an EXDATE or EXRULE", "Z3"),
    ("4. it is a second DTSTART,", "Z3"),
    ("5. it has a fault in [its", "Z3"),
    ("6. it has a fault in its", "Z3"),
    ("Four faults come from a", "Z3"),
    ("| BEGIN of an observance", "Z3"),
    ("| END of an observance |", "Z3"),
    ("| END of an observance,", "Z3"),
    ("| END of the VTIMEZONE", "Z3"),
    ("A malformed line fails", "Z3"),
    ("**Several definitions of", "Z3"),
    ("Two definitions are equal", "Z3"),
    ("* DTSTART, as a clock reading,", "Z3"),
    ("* TZOFFSETFROM and TZOFFSETTO,", "Z3"),
    ("* RDATE, as the set of", "Z3"),
    ("* RRULE: both have none,", "Z3"),
    ("**The line of a fault**", "Z3"),
    ("For an observance o let", "Z3"),
    ("labels(o) = {start(o)}", "Z3"),
    ("* *dates(o)* are the values", "Z3"),
    ("* *rule(o)* are the labels", "Z3"),
    ("* A start that its rule", "Z3"),
    ("* No gap or overlap policy", "Z3"),
    ("An onset x of o has the", "Z3"),
    ("offset(t) = to(o) for the", "Z3"),
    ("* The offset changes at", "Z3"),
    ("* Before the first onset", "Z3"),
    ("* After the last onset", "Z3"),
    ("* TZOFFSETFROM has no other", "Z3"),
    ("* Observances overlap freely.", "Z3"),
    ("* STANDARD, DAYLIGHT and", "Z3"),
    ("The zone is a table: the", "Z3"),
    ("The name of the zone is", "Z3"),
    ("**The faults of the zone**", "Z3"),
    ("1. [the weighted periods](#periods-of-a-definition)", "Z3"),
    ("2. the sum over all o of", "Z3"),
    ("3. there is no onset at", "Z3"),
    ("4. two observances have", "Z3"),
    ("5. two neighbouring changes", "Z3"),
    ("**Gaps and overlaps** of", "Z3"),
    ("Two limits bound the work", "Z3"),
    ("The number is found by", "Z3"),
    ("end(o) = 9999-12-31T23:59:59", "Z3"),
    ("Both ends are clock readings", "Z3"),
    ("| YEARLY | y |", "Z3"),
    ("| MONTHLY | 12 y + m |", "Z3"),
    ("| WEEKLY | ⌊(d − w) / 7⌋,", "Z3"),
    ("| DAILY | d |", "Z3"),
    ("| HOURLY | ⌊(86,400 d +", "Z3"),
    ("| MINUTELY | ⌊(86,400 d", "Z3"),
    ("| SECONDLY | 86,400 d +", "Z3"),
    ("For each FREQ, *days(o)*", "Z3"),
    ("The **weighted periods**", "Z3"),
    ("* A yearly rule for the", "Z3"),
    ("* A daily rule from January", "Z3"),
    (
        "* `FREQ=YEARLY;BYDAY=SU,MO,TU,WE,TH,FR,SA;BYSETPOS=-1`",
        "Z3",
    ),
    ("These are inclusive, like", "Z3"),
    ("| Observances of a definition", "Z3"),
    ("| Weighted periods of a", "Z3"),
    ("| Onsets of a definition", "Z3"),
    ("In the third row the rule", "Z3"),
    ("These are the instants", "Z3"),
    ("* **The depot series.**", "Z3"),
    ("* **The other onset.**", "Z3"),
    ("* **A TZOFFSETFROM that", "Z3"),
    ("* **An overlapping observance.**", "Z3"),
    ("* **A start in 1601.**", "Z3"),
    ("* **The count.** From 1601", "Z3"),
    ("* **A version.** A definition", "Z3"),
    ("| `IcalOffset` | TZOFFSETFROM", "Z3"),
    ("| `IcalOnset` | DTSTART", "Z3"),
    ("| `IcalObservance` | A", "Z3"),
    ("| `IcalConflict` | Two", "Z3"),
    ("| Weighted periods of the", "Z3"),
];

/// The same for a Choice, by its number.
const WAITING_CHOICES: &[(u8, &str)] = &[
    (44, "Z3"),
    (45, "Z3"),
    (46, "Z3"),
    (47, "Z3"),
    (48, "Z3"),
    (49, "Z3"),
    (50, "Z3"),
    (51, "Z3"),
    (52, "Z3"),
    (53, "Z3"),
    (54, "Z3"),
    (55, "Z3"),
    (56, "Z3"),
    (57, "Z3"),
    (58, "Z3"),
    (59, "Z3"),
    (60, "Z3"),
    (61, "Z3"),
    (62, "Z3"),
    (63, "Z3"),
    (64, "Z3"),
];

fn cases() -> impl Iterator<Item = &'static Case> {
    ALL.iter().flat_map(|part| part.iter())
}

fn folder() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("corpus/written")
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
        let path = folder().join(format!("{}.ics", case.name));
        return std::fs::read(path).map_err(|_| "no file".into());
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

fn row(row: &Row, window: (&str, &str), lines: &BTreeMap<usize, Vec<u8>>) -> Result<(), String> {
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
            ensure(
                fault.1 >= row.line && fault.1 < end,
                "a fault outside the row",
            )?;
            place(fault, lines)
        }
    }
}

fn check(case: &Case, units: &[Unit]) -> Result<(), String> {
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
    rows.iter().try_for_each(|found| row(found, window, &lines))
}

#[test]
fn cases_are_well_formed() {
    let units = units();
    let mut names = BTreeSet::new();
    let mut faults = Vec::new();
    for case in cases() {
        if let Err(fault) = check(case, &units) {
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

/// Each stored file is in the table and in `octets.txt`, and nothing else is.
/// Git, an editor or a formatter that changes one octet fails here.
#[test]
fn files_are_the_octets_that_were_written() {
    let listed: BTreeSet<String> = OCTETS.lines().map(str::to_string).collect();
    let mut found = BTreeSet::new();
    for entry in std::fs::read_dir(folder()).unwrap() {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|end| end == "ics") {
            let octets = std::fs::read(&path).unwrap();
            let name = path.file_name().unwrap().to_str().unwrap();
            found.insert(format!("{name} {} {:016x}", octets.len(), hash(&octets)));
        }
    }
    assert_eq!(found, listed);
    let stored = cases().filter(|case| matches!(case.source, Source::Stored));
    let stored: BTreeSet<_> = stored.map(|case| format!("{}.ics", case.name)).collect();
    let names = listed.iter().filter_map(|line| line.split(' ').next());
    assert_eq!(stored, names.map(str::to_string).collect());
    let attributes = include_str!("../.gitattributes");
    let line = "design/corpus/written/*.ics -text";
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
