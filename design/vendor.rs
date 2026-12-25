//! Builds `corpus/vendored/` from the pinned sources of `corpus/vendored.json`,
//! and checks what is there.
//!
//! `mise run vendor` writes candidates to a directory outside the checkout.
//! Every edit is a rule about where a text stands. The tool holds no list of
//! names, addresses or other values of a source.
//!
//! The checks pass while `corpus/vendored/` is absent or empty.

use chrono::{Datelike, Duration, NaiveDate};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

const PLACEHOLDER_HOST: &str = "example.com";

/// The words that generic test wording is made of. A text property is kept
/// only if each of its words is here; any other text is replaced.
const WORDS: &str = "a add added after again alarm all an and another at attendee \
    bad bis block blocked blocking bound busy call cancel cancelled change changed \
    class component confidential control count create daily date day days default \
    delete deleted duration end error escaping event events every exception exdate \
    fail first for free from here hour illegal in instance instances invalid is \
    last list master meeting minute modified month monthly more new no not notes of \
    on one only option organizer original other override overridden overrides past \
    period poll private properties property public range rdate recurrence recurring \
    reminder repeated repeating restricted rrule second simple single some start \
    task tasks test testing text the third this time timezone to todo too two tz \
    tzid unbounded until update updated value week weekly with without year yearly \
    zone rd nd st th \
    another bar caldav foo from here home message my prop summer tests winter x";

/// The words of a test user that is nobody: `User 01`, `Off Server`.
const TEST_USERS: &str = "attendee external off organizer remote resource server to user";

#[derive(Deserialize)]
struct Manifest {
    sources: Vec<Source>,
}

#[derive(Deserialize)]
struct Source {
    name: String,
    url: String,
    commit: String,
    license: String,
    license_file: String,
    /// The files are CalDAVTester templates, with `$name:` in them.
    templates: bool,
    /// The copyright line that the source's files carry.
    copyright: Option<String>,
    files: Vec<Entry>,
}

#[derive(Deserialize)]
struct Entry {
    path: String,
    /// For a calendar inside code: the 1-based index of the line with
    /// `BEGIN:VCALENDAR`, counting only those outside an earlier block.
    block: Option<usize>,
    /// The function that holds the block, for a reader.
    function: Option<String>,
    /// What differs from the source, as the build found it.
    changes: Option<String>,
}

impl Entry {
    fn output(&self, source: &str) -> String {
        let path = Path::new(&self.path);
        let stem = path.file_stem().unwrap().to_str().unwrap();
        let parent = path.parent().unwrap().to_str().unwrap();
        // The part of the path that tells files of one source apart.
        let folders: Vec<&str> = parent
            .split('/')
            .skip_while(|part| {
                [
                    "Resource",
                    "CalDAV",
                    "zoneinfo",
                    "src",
                    "icalendar",
                    "tests",
                ]
                .contains(part)
                    || ["VObject", "twistedcaldav", "test"].contains(part)
            })
            .collect();
        let mut name = folders.join("-");
        if !name.is_empty() {
            name.push('-');
        }
        name.push_str(stem);
        if let Some(block) = self.block {
            name.push_str(&format!("-{block}"));
        }
        format!("{source}/{name}.ics")
    }

    fn locator(&self) -> String {
        match (self.block, &self.function) {
            (Some(block), Some(function)) => {
                format!("`{}`, calendar {block}, in `{function}`", self.path)
            }
            _ => format!("`{}`", self.path),
        }
    }
}

fn design() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

fn manifest() -> Manifest {
    serde_json::from_str(include_str!("corpus/vendored.json")).unwrap()
}

// Octets are handled as characters U+0000 to U+00FF, so that a file that is
// not UTF-8 comes out as it went in.
fn chars_of(octets: &[u8]) -> String {
    octets.iter().map(|&octet| char::from(octet)).collect()
}

fn octets_of(text: &str) -> Vec<u8> {
    text.chars().map(|c| u8::try_from(c).unwrap()).collect()
}

/// The calendar number `wanted` in a file of code, with CRLF line ends.
fn extract(code: &str, wanted: usize, python: bool) -> Option<String> {
    let lines: Vec<&str> = code.split('\n').collect();
    let (mut at, mut count) = (0, 0);
    while at < lines.len() {
        let Some(begin) = lines[at].find("BEGIN:VCALENDAR") else {
            at += 1;
            continue;
        };
        let end = at
            + lines[at..]
                .iter()
                .position(|l| l.contains("END:VCALENDAR"))?;
        count += 1;
        if count < wanted {
            at = end + 1;
            continue;
        }
        let indent = &lines[end][..lines[end].len() - lines[end].trim_start().len()];
        let mut block = Vec::new();
        for (number, line) in lines[at..=end].iter().enumerate() {
            let mut line = line.trim_end_matches('\r');
            if number == 0 {
                line = &line[begin..];
            } else {
                line = line.strip_prefix(indent).unwrap_or(line);
            }
            if number == end - at {
                line = &line[..line.find("END:VCALENDAR")? + "END:VCALENDAR".len()];
            }
            block.push(line);
        }
        let text = block.join("\n") + "\n";
        let text = if python {
            unescape(&text)
        } else {
            // PHP strings and heredocs both read `\\` as one backslash.
            text.replace("\\\\", "\\")
        };
        return Some(text.replace("\r\n", "\n").replace('\n', "\r\n"));
    }
    None
}

/// The escapes of a Python string that is not raw.
fn unescape(text: &str) -> String {
    let mut out = String::new();
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('"') => out.push('"'),
            Some('\'') => out.push('\''),
            Some('\n') => {}
            Some('x') => {
                let hex: String = [chars.next(), chars.next()].into_iter().flatten().collect();
                out.push(char::from(u8::from_str_radix(&hex, 16).unwrap()));
            }
            Some(other) => out.extend(['\\', other]),
            None => out.push('\\'),
        }
    }
    out
}

/// Fills the `$name:` variables of a CalDAVTester template. Dates are relative
/// to 2026-06-15; every other variable becomes its own name.
fn expand(text: &str) -> String {
    let now = NaiveDate::from_ymd_opt(2026, 6, 15).unwrap();
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        rest = &rest[at + 1..];
        let length = rest
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '.' || c == '-'))
            .unwrap_or(rest.len());
        let name = &rest[..length];
        if name.is_empty() || !rest[length..].starts_with(':') {
            out.push('$');
            continue;
        }
        let offset = |prefix: &str| name.strip_prefix(prefix)?.parse::<i32>().ok();
        let day = |date: NaiveDate| date.format("%Y%m%d").to_string();
        let value = if let Some(years) = offset("now.year.") {
            (now.year() + years).to_string()
        } else if let Some(months) = offset("now.month.") {
            let month = now.month0() as i32 + months;
            format!(
                "{}{:02}",
                now.year() + month.div_euclid(12),
                month.rem_euclid(12) + 1
            )
        } else if let Some(weeks) = offset("now.week.") {
            day(now + Duration::weeks(weeks.into()))
        } else if let Some(days) = offset("now.") {
            day(now + Duration::days(days.into()))
        } else {
            name.to_string()
        };
        out.push_str(&value);
        rest = &rest[length + 1..];
    }
    out + rest
}

/// The number of a test account: `User 01`, `username1`, `cuaddr1` or
/// `user01@example.org`.
fn test_number(value: &str) -> Option<usize> {
    let value = value.to_ascii_lowercase();
    let value = value.strip_prefix("mailto:").unwrap_or(&value);
    let value = value.strip_prefix("urn:uuid:").unwrap_or(value);
    let local = match value.split_once('@') {
        Some((local, host)) if host.starts_with("example.") => local,
        Some(_) => return None,
        None => value,
    };
    let word = local.trim_end_matches(|c: char| c.is_ascii_digit());
    let kinds = ["user", "user ", "username", "email", "cuaddr", "cuaddrurn"];
    kinds
        .contains(&word)
        .then(|| local[word.len()..].parse().ok())?
}

/// An address that is already a placeholder of a test account.
fn is_test_address(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    let bare = value.strip_prefix("mailto:").unwrap_or(&value);
    let urn = bare.strip_prefix("urn:uuid:");
    let local = match urn.unwrap_or(bare).split_once('@') {
        Some((local, host)) if host.starts_with("example.") => local,
        Some(_) => return false,
        None => match urn {
            Some(local) => local,
            None => return false,
        },
    };
    local
        .strip_prefix("user")
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|c| c.is_ascii_digit()))
}

fn is_test_user(name: &str) -> bool {
    let known: Vec<&str> = TEST_USERS.split_whitespace().collect();
    name.split(|c: char| !c.is_ascii_alphabetic())
        .filter(|word| !word.is_empty())
        .all(|word| known.contains(&word.to_ascii_lowercase().as_str()))
        && name.contains(|c: char| c.is_ascii_alphabetic())
}

/// One number for each distinct address of a file, so that two properties that
/// named the same person still do. A test account keeps its own number.
#[derive(Default)]
struct People {
    numbers: BTreeMap<String, usize>,
    taken: BTreeSet<usize>,
}

impl People {
    fn key(address: &str) -> String {
        let key = address.trim_matches('"').to_ascii_lowercase();
        key.strip_prefix("mailto:").unwrap_or(&key).to_string()
    }

    fn reserve(&mut self, address: &str, number: usize) {
        self.numbers.entry(Self::key(address)).or_insert(number);
        self.taken.insert(number);
    }

    fn number(&mut self, address: &str) -> usize {
        let key = Self::key(address);
        if let Some(&number) = self.numbers.get(&key) {
            return number;
        }
        let number =
            test_number(&key).unwrap_or_else(|| (1..).find(|n| !self.taken.contains(n)).unwrap());
        self.reserve(&key, number);
        number
    }
}

/// A content line cut at the first `:` outside quotes.
struct Line<'a> {
    name: &'a str,
    parameters: Vec<&'a str>,
    value: &'a str,
}

fn cut(line: &str) -> Option<Line<'_>> {
    let mut quoted = false;
    let mut marks = Vec::new();
    for (at, c) in line.char_indices() {
        match c {
            '"' => quoted = !quoted,
            ';' if !quoted => marks.push(at),
            ':' if !quoted => {
                let name = &line[..*marks.first().unwrap_or(&at)];
                let ends = marks.iter().skip(1).copied().chain([at]);
                let parameters = marks.iter().zip(ends);
                return Some(Line {
                    name,
                    parameters: parameters.map(|(&a, b)| &line[a + 1..b]).collect(),
                    value: &line[at + 1..],
                });
            }
            _ => {}
        }
    }
    None
}

impl Line<'_> {
    fn upper(&self) -> String {
        let name = self.name.trim_start_matches(['\u{ef}', '\u{bb}', '\u{bf}']);
        name.to_ascii_uppercase()
    }

    fn parameter(&self, wanted: &str) -> Option<&str> {
        self.parameters.iter().find_map(|text| {
            let (name, value) = text.split_once('=')?;
            let value = value.trim_matches('"');
            (name.eq_ignore_ascii_case(wanted) && !value.is_empty()).then_some(value)
        })
    }

    /// The address of the person that the line is about. It is the value of an
    /// address property, and of an `X-` property that names somebody.
    fn person(&self) -> Option<&str> {
        let upper = self.upper();
        let named = self.parameter("CN").or(self.parameter("EMAIL")).is_some();
        let is_person = matches!(upper.as_str(), "ORGANIZER" | "ATTENDEE" | "VOTER")
            || upper.starts_with("X-") && (named || is_uri_of_a_person(self.value));
        (is_person && !self.value.is_empty()).then_some(self.value)
    }
}

fn is_uri_of_a_person(value: &str) -> bool {
    let value = value.to_ascii_lowercase();
    value.starts_with("mailto:") || value.starts_with("urn:uuid:")
}

/// A value that a rule may keep in an `X-` parameter or property: a number, a
/// date, a colour, an upper-case token, a UUID or the name or abbreviation of a
/// time zone.
fn is_token(value: &str) -> bool {
    let code = value
        .chars()
        .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || "-+.:;#".contains(c));
    let zone = value.contains('/')
        && value.split('/').all(|part| {
            part.starts_with(|c: char| c.is_ascii_uppercase())
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || "_-+".contains(c))
        });
    let groups: Vec<usize> = value.split('-').map(str::len).collect();
    let uuid =
        groups == [8, 4, 4, 4, 12] && value.chars().all(|c| c == '-' || c.is_ascii_hexdigit());
    (code && value.len() <= 32) || zone || uuid
}

fn is_test_wording(value: &str) -> bool {
    let mut text = value.to_string();
    for escape in ["\\n", "\\N", "\\,", "\\;", "\\\\", "\\\"", "->", "<-"] {
        text = text.replace(escape, " ");
    }
    // Seven digits in one run of digits and separators can be a telephone.
    let mut digits = 0;
    for c in text.chars() {
        if c.is_ascii_digit() {
            digits += 1;
        } else if !" -.()+".contains(c) {
            digits = 0;
        }
        if digits >= 7 {
            return false;
        }
    }
    let known: Vec<&str> = WORDS.split_whitespace().collect();
    text.split(|c: char| !c.is_alphabetic())
        .filter(|word| !word.is_empty())
        .all(|word| known.contains(&word.to_ascii_lowercase().as_str()))
}

/// The placeholder of a text, with the control characters and the octets
/// outside ASCII of the text still marked, so that a bad file stays bad.
fn placeholder(value: &str) -> String {
    let mut out = String::from("Text");
    if !value.is_ascii() {
        // U+00E9 in UTF-8.
        out.push_str(" \u{c3}\u{a9}");
    }
    out.extend(value.chars().filter(|&c| c.is_ascii_control() && c != '\t'));
    out
}

fn quote_as(original: &str, value: String) -> String {
    if original.starts_with('"') {
        format!("\"{value}\"")
    } else {
        value
    }
}

/// The kinds of things that were replaced in a file.
type Changes = BTreeSet<&'static str>;

fn parameter(
    text: &str,
    person: Option<usize>,
    people: &mut People,
    changes: &mut Changes,
) -> String {
    let Some((name, value)) = text.split_once('=') else {
        return text.to_string();
    };
    let upper = name.to_ascii_uppercase();
    let bare = value.trim_matches('"');
    let (kind, new) = match upper.as_str() {
        _ if value.is_empty() => return text.to_string(),
        "CN" if is_test_user(bare) => return text.to_string(),
        "CN" => {
            let number = person.unwrap_or_else(|| people.number(bare));
            ("names", quote_as(value, format!("User {number}")))
        }
        "EMAIL" if is_test_address(bare) => return text.to_string(),
        "EMAIL" => {
            let number = person.unwrap_or_else(|| people.number(bare));
            let new = format!("user{number}@{PLACEHOLDER_HOST}");
            ("addresses", quote_as(value, new))
        }
        "SENT-BY" | "DELEGATED-TO" | "DELEGATED-FROM" | "MEMBER" => {
            let each: Vec<String> = value
                .split(',')
                .map(|one| {
                    if is_test_address(one.trim_matches('"')) {
                        return one.to_string();
                    }
                    let number = people.number(one);
                    format!("\"mailto:user{number}@{PLACEHOLDER_HOST}\"")
                })
                .collect();
            ("addresses", each.join(","))
        }
        "DIR" | "ALTREP" => ("URLs", format!("\"https://{PLACEHOLDER_HOST}/\"")),
        _ if upper.starts_with("X-")
            && (is_uri_of_a_person(bare) || test_number(bare).is_some()) =>
        {
            ("addresses", quote_as(value, address(bare, people)))
        }
        _ if upper.starts_with("X-") && !is_token(bare) && !is_test_wording(bare) => {
            ("X- values", quote_as(value, "x".to_string()))
        }
        _ => return text.to_string(),
    };
    if new != value {
        changes.insert(kind);
    }
    format!("{name}={new}")
}

fn address(value: &str, people: &mut People) -> String {
    if value.is_empty() || is_test_address(value) {
        return value.to_string();
    }
    let number = people.number(value);
    let scheme = value.split_once(':').map(|(scheme, _)| scheme);
    match scheme {
        Some(scheme) if scheme.eq_ignore_ascii_case("mailto") => {
            format!("{scheme}:user{number}@{PLACEHOLDER_HOST}")
        }
        Some("urn") => format!("urn:uuid:user{number}"),
        Some("http" | "https") => format!("https://{PLACEHOLDER_HOST}/user{number}"),
        _ => format!("mailto:user{number}@{PLACEHOLDER_HOST}"),
    }
}

/// The rules for one unfolded line, by the property that it is.
fn property(line: &str, people: &mut People, changes: &mut Changes) -> String {
    let Some(cut) = cut(line) else {
        return line.to_string();
    };
    let upper = cut.upper();
    let person = cut.person().map(|value| people.number(value));
    let is_person = person.is_some();
    let Line {
        name,
        parameters,
        value,
    } = cut;
    let binary = parameters.iter().any(|p| {
        let p = p.to_ascii_uppercase();
        p == "ENCODING=BASE64" || p == "VALUE=BINARY"
    });
    let text = || {
        if is_test_wording(value) {
            value.to_string()
        } else {
            placeholder(value)
        }
    };
    let (kind, new) = match upper.as_str() {
        _ if value.is_empty() => ("", String::new()),
        _ if is_person => ("addresses", address(value, people)),
        "ATTACH" | "IMAGE" if binary => ("attachments", "QUJD".to_string()),
        "ATTACH" | "IMAGE" | "URL" | "TZURL" | "SOURCE" | "CONFERENCE" => {
            ("URLs", format!("https://{PLACEHOLDER_HOST}/"))
        }
        "GEO" => ("positions", "0;0".to_string()),
        "SUMMARY"
        | "DESCRIPTION"
        | "LOCATION"
        | "COMMENT"
        | "CONTACT"
        | "RESOURCES"
        | "CATEGORIES"
        | "NAME"
        | "STRUCTURED-LOCATION" => ("texts", text()),
        // An `X-…-UID` is an identifier. The sweep replaces its host.
        _ if upper.starts_with("X-") && !upper.ends_with("-UID") && !is_token(value) => {
            ("X- values", text())
        }
        _ => ("", value.to_string()),
    };
    if new != value {
        changes.insert(kind);
    }
    let mut out = name.to_string();
    for text in parameters {
        out.push(';');
        out.push_str(&parameter(text, person, people, changes));
    }
    out.push(':');
    out + &new
}

/// The rules for every line, whatever it is: each `@` is followed by the
/// placeholder host, and each URL and telephone URI is a placeholder.
fn sweep(line: &str, changes: &mut Changes) -> String {
    let mut out = line.to_string();
    let mut from = 0;
    while let Some(at) = out[from..].find('@').map(|at| from + at + 1) {
        let length = out[at..]
            .find(|c: char| !(c.is_ascii_alphanumeric() || ".-_[]".contains(c)))
            .unwrap_or(out.len() - at);
        if &out[at..at + length] != PLACEHOLDER_HOST {
            out.replace_range(at..at + length, PLACEHOLDER_HOST);
            changes.insert("host names");
        }
        from = at + PLACEHOLDER_HOST.len();
    }
    for (mark, new, kind) in [
        ("://", "example.com/", "URLs"),
        ("tel:", "+15550100", "telephone numbers"),
    ] {
        let mut from = 0;
        while let Some(at) = out[from..]
            .to_ascii_lowercase()
            .find(mark)
            .map(|at| from + at + mark.len())
        {
            let length = out[at..]
                .find(|c: char| c.is_whitespace() || "\"';,<>\\".contains(c))
                .unwrap_or(out.len() - at);
            if length > 0 && !out[at..].starts_with(new) {
                out.replace_range(at..at + length, new);
                changes.insert(kind);
            }
            from = at;
        }
    }
    out
}

/// Each content line, unfolded, with its physical lines and its line end.
fn content_lines(text: &str) -> Vec<(String, String, &str)> {
    let mut lines: Vec<(String, String, &str)> = Vec::new();
    for physical in text.split_inclusive('\n') {
        let body = physical.trim_end_matches(['\n', '\r']);
        let end = &physical[body.len()..];
        match lines.last_mut() {
            Some(last) if body.starts_with([' ', '\t']) => {
                last.0.push_str(&body[1..]);
                last.1.push_str(physical);
                last.2 = end;
            }
            _ => lines.push((body.to_string(), physical.to_string(), end)),
        }
    }
    lines
}

/// Folds `line` at the widths of the physical lines that it came from, so that
/// an edited line is folded as it was.
fn fold(line: &str, physical: &str) -> String {
    let parts: Vec<&str> = physical.split_inclusive('\n').collect();
    let body = |part: &str| part.trim_end_matches(['\n', '\r']).len();
    let end = |part: &str| part[body(part)..].to_string();
    let last = parts.len() - 1;
    if last == 0 {
        return line.to_string() + &end(parts[0]);
    }
    // The octets of the line that each part but the last holds.
    let widths: Vec<usize> = (0..last)
        .map(|i| body(parts[i]) - usize::from(i > 0))
        .collect();
    // A line that got longer goes on at the widest of them.
    let full = *widths.iter().max().unwrap();
    // One character stands for one octet.
    let mut rest = line.chars().peekable();
    let mut out = String::new();
    for number in 0.. {
        if number > 0 {
            out.push_str(&end(parts[0]));
            out.push_str(&parts[number.min(last)][..1]);
        }
        let width = widths.get(number).copied().unwrap_or(full).max(1);
        out.extend(rest.by_ref().take(width));
        if rest.peek().is_none() {
            break;
        }
    }
    out + &end(parts[last])
}

/// Applies the rules. A line that no rule changes keeps its octets.
fn edit(text: &str) -> (String, Changes) {
    let lines = content_lines(text);
    let mut people = People::default();
    // The test accounts take their numbers before anybody else gets one.
    for (line, _, _) in &lines {
        let Some(line) = cut(line) else { continue };
        let Some(address) = line.person() else {
            continue;
        };
        let name = line.parameter("CN").and_then(test_number);
        if let Some(number) = name.or_else(|| test_number(address)) {
            people.reserve(address, number);
        }
    }
    let mut changes = Changes::new();
    let mut out = String::new();
    for (line, physical, _) in lines {
        let new = property(&line, &mut people, &mut changes);
        let new = sweep(&new, &mut changes);
        if new == line {
            out.push_str(&physical);
        } else {
            out.push_str(&fold(&new, &physical));
        }
    }
    (out, changes)
}

fn sha256(octets: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let mut data = octets.to_vec();
    data.push(0x80);
    while data.len() % 64 != 56 {
        data.push(0);
    }
    data.extend((octets.len() as u64 * 8).to_be_bytes());
    for block in data.chunks(64) {
        let mut w = [0u32; 64];
        for (i, word) in block.chunks(4).enumerate() {
            w[i] = u32::from_be_bytes(word.try_into().unwrap());
        }
        for i in 16..64 {
            let a = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let b = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(a)
                .wrapping_add(w[i - 7])
                .wrapping_add(b);
        }
        let mut v = state;
        for i in 0..64 {
            let [a, b, c, d, e, f, g, h] = v;
            let one = h
                .wrapping_add(e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25))
                .wrapping_add((e & f) ^ (!e & g))
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let two = (a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22))
                .wrapping_add((a & b) ^ (a & c) ^ (b & c));
            v = [one.wrapping_add(two), a, b, c, d.wrapping_add(one), e, f, g];
        }
        for (s, v) in state.iter_mut().zip(v) {
            *s = s.wrapping_add(v);
        }
    }
    state.iter().map(|word| format!("{word:08x}")).collect()
}

/// The octets of one file of a source at its pinned commit.
fn blob(clone: &Path, commit: &str, path: &str) -> Vec<u8> {
    let out = Command::new("git")
        .arg("-C")
        .arg(clone)
        .args(["cat-file", "blob", &format!("{commit}:{path}")])
        .output()
        .expect("git runs");
    assert!(
        out.status.success(),
        "{}: no {path} at {commit}",
        clone.display()
    );
    out.stdout
}

fn notice_head() -> String {
    "# Notices of the vendored calendar files\n\n\
     **No file may be added to or changed under `vendored/` unless a reviewer\n\
     who did not select it has read it in full, source and result, and left out\n\
     anything that looks like a real person's or organisation's calendar or\n\
     event.**\n\n\
     The files under `vendored/` come from the sources below, at the commit named.\n\
     `vendored.json` selects them and `mise run vendor` writes them.\n\
     In the column Change, *extracted* means that the calendar was taken out of a\n\
     file of code and written with CRLF line ends. *Template filled* means that\n\
     the `$name:` variables of a CalDAVTester template were filled, its dates\n\
     relative to 2026-06-15. *Replaced* names the kinds of things that the\n\
     rules of `design/vendor.rs` replaced. An empty cell means that the file is\n\
     as in its source.\n"
        .to_string()
}

#[test]
#[ignore = "needs clones of the sources: mise run vendor"]
fn build_vendored_corpus() {
    let variable = |name| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
    let clones = PathBuf::from(variable("OCCURA_VENDOR_SOURCES"));
    let out = PathBuf::from(variable("OCCURA_VENDOR_OUT"));
    assert!(
        out.is_absolute(),
        "the output directory is an absolute path"
    );
    std::fs::create_dir_all(&out).unwrap();
    let out = out.canonicalize().unwrap();
    let checkout = design().join("..").canonicalize().unwrap();
    assert!(
        !out.starts_with(&checkout),
        "the output must be outside the checkout"
    );
    assert!(
        std::fs::read_dir(&out).unwrap().next().is_none(),
        "the output directory must be empty"
    );

    let mut notice = notice_head();
    let mut hashes = String::new();
    let mut licences = String::new();
    for source in manifest().sources {
        let clone = clones.join(&source.name);
        notice.push_str(&format!(
            "\n## {name}\n\nSource: <{url}>, commit `{commit}`. Licence: {license}, \
             stated in `{file}`.{copyright}\n\n| File under `vendored/` | In the source | Change |\n\
             |---|---|---|\n",
            name = source.name,
            url = source.url,
            commit = source.commit,
            license = source.license,
            file = source.license_file,
            copyright = source
                .copyright
                .as_ref()
                .map(|line| format!("\n\n{line}"))
                .unwrap_or_default(),
        ));
        std::fs::create_dir(out.join(&source.name)).unwrap();
        for entry in &source.files {
            let octets = blob(&clone, &source.commit, &entry.path);
            let text = match entry.block {
                Some(block) => {
                    let code = String::from_utf8(octets).unwrap();
                    let python = entry.path.ends_with(".py");
                    let text = extract(&code, block, python).expect("the block exists");
                    chars_of(text.as_bytes())
                }
                None => chars_of(&octets),
            };
            let filled = if source.templates {
                expand(&text)
            } else {
                text.clone()
            };
            let (new, replaced) = edit(&filled);
            let mut change = Vec::new();
            if entry.block.is_some() {
                change.push("extracted".to_string());
            }
            if filled != text {
                change.push("template filled".to_string());
            }
            if !replaced.is_empty() {
                let kinds: Vec<&str> = replaced.into_iter().collect();
                change.push(format!("replaced {}", kinds.join(", ")));
            }
            let change = change.join("; ");
            let name = entry.output(&source.name);
            let new = octets_of(&new);
            let path = out.join(&name);
            assert!(!path.exists(), "two entries write {name}");
            std::fs::write(&path, &new).unwrap();
            hashes.push_str(&format!("{}  {name}\n", sha256(&new)));
            notice.push_str(&format!("| `{name}` | {} | {change} |\n", entry.locator()));
        }
        // BSD asks for its text with a copy. The Apache text is `../../LICENSE`,
        // and CC0 asks for nothing.
        if source.license.starts_with("BSD") {
            let text = blob(&clone, &source.commit, &source.license_file);
            let text = String::from_utf8(text).unwrap();
            licences.push_str(&format!(
                "\n## Licence of {}\n\n```text\n{}\n```\n",
                source.name,
                text.trim_end()
            ));
        }
    }
    notice.push_str(
        "\nThe text of the Apache License 2.0 is in [`LICENSE`](../../LICENSE). The\n\
         files of libical are under CC0 1.0 by its `REUSE.toml`.\n",
    );
    notice.push_str(&licences);
    // What the checks of `corpus/vendored/` would say about these files.
    assert_eq!(faults(&out, &notice, &hashes), Vec::<String>::new());
    std::fs::write(out.join("NOTICE.md"), notice).unwrap();
    std::fs::write(out.join("vendored.sha256"), hashes).unwrap();
}

/// The files under `root`, by their path below it.
fn files_below(root: &Path) -> Vec<(String, PathBuf)> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        let Ok(entries) = std::fs::read_dir(folder) else {
            continue;
        };
        for entry in entries {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(root).unwrap().to_str().unwrap();
                found.push((name.to_string(), path));
            }
        }
    }
    found.sort();
    found
}

/// What is wrong with the vendored files, given the notice and the hashes.
fn faults(root: &Path, notice: &str, hashes: &str) -> Vec<String> {
    let mut faults = Vec::new();
    for (name, path) in files_below(root) {
        let octets = std::fs::read(path).unwrap();
        let row = format!("| `{name}` |");
        if !notice.lines().any(|line| line.starts_with(&row)) {
            faults.push(format!("{name}: no notice row"));
        }
        let hash = format!("{}  {name}", sha256(&octets));
        if !hashes.lines().any(|line| line == hash) {
            faults.push(format!("{name}: not the octets that were built"));
        }
        for (line, _, _) in content_lines(&chars_of(&octets)) {
            let line = line.to_ascii_lowercase();
            let outside = |mark: &str, after: &str| {
                line.match_indices(mark).any(|(at, _)| {
                    let rest = &line[at + mark.len()..];
                    !rest.strip_prefix(after).is_some_and(|rest| {
                        !rest.starts_with(|c: char| c.is_ascii_alphanumeric() || ".-_".contains(c))
                    })
                })
            };
            if outside("@", PLACEHOLDER_HOST) || line.contains("%40") {
                faults.push(format!("{name}: an address outside {PLACEHOLDER_HOST}"));
            }
            if outside("://", "example.com/") && outside("://", PLACEHOLDER_HOST) {
                faults.push(format!("{name}: a URL outside {PLACEHOLDER_HOST}"));
            }
        }
    }
    faults
}

#[test]
fn vendored_files_have_notices_and_name_nobody() {
    let root = design().join("corpus/vendored");
    let read = |name: &str| std::fs::read_to_string(design().join("corpus").join(name)).unwrap();
    let found = faults(&root, &read("NOTICE.md"), &read("vendored.sha256"));
    assert_eq!(found, Vec::<String>::new());
}

/// CalDAVTester's `problemics` group is left out by origin.
#[test]
fn no_file_of_a_left_out_group_is_selected() {
    for entry in manifest().sources.iter().flat_map(|source| &source.files) {
        assert!(
            !entry.path.contains("problemics"),
            "{} is in the group `problemics`, which is left out by origin: \
             remove it from corpus/vendored.json",
            entry.path
        );
    }
}

/// The notice and the hashes list what the manifest selects, at its pins.
#[test]
fn notice_and_hashes_follow_the_manifest() {
    let notice = include_str!("corpus/NOTICE.md");
    let hashes = include_str!("corpus/vendored.sha256");
    let mut names = Vec::new();
    for source in manifest().sources {
        assert_eq!(source.commit.len(), 40);
        for word in [&source.url, &source.commit, &source.license] {
            assert!(notice.contains(word.as_str()), "{word}");
        }
        if let Some(line) = &source.copyright {
            assert!(notice.contains(line.as_str()), "{line}");
        }
        for entry in &source.files {
            let name = entry.output(&source.name);
            let changes = entry.changes.as_deref().unwrap_or("");
            let row = format!("| `{name}` | {} | {changes} |", entry.locator());
            assert!(notice.lines().any(|line| line == row), "{name}");
            names.push(name);
        }
    }
    assert!(names.len() <= 250);
    let hashed: Vec<&str> = hashes
        .lines()
        .map(|line| line.split_once("  ").unwrap().1)
        .collect();
    assert_eq!(hashed, names);
    let rows = notice.lines().filter(|line| line.starts_with("| `"));
    assert_eq!(rows.count(), names.len());
}

#[test]
fn the_check_finds_faults() {
    let root = std::env::temp_dir().join(format!("occura-vendor-{}", std::process::id()));
    std::fs::create_dir_all(root.join("a")).unwrap();
    let bad = "UID:1@exam\r\n ple.org\r\nURL:http://example.org/\r\n";
    std::fs::write(root.join("a/b.ics"), bad).unwrap();
    let found = faults(&root, "", "");
    std::fs::remove_dir_all(&root).unwrap();
    for part in ["no notice row", "not the octets", "an address", "a URL"] {
        assert!(found.iter().any(|fault| fault.contains(part)), "{part}");
    }
}

/// Every input here is invented for this test.
#[test]
fn rules_replace_by_place() {
    let new = |line: &str| edit(line).0;
    assert_eq!(
        new("ATTENDEE;CN=\"Qq Zz\":mailto:qq@host.invalid\r\nORGANIZER:MAILTO:qq@host.invalid\r\n"),
        "ATTENDEE;CN=\"User 1\":mailto:user1@example.com\r\n\
         ORGANIZER:MAILTO:user1@example.com\r\n"
    );
    assert_eq!(new("UID:77@qqzz\n"), "UID:77@example.com\n");
    assert_eq!(new("SUMMARY:Qqzz with Zz\n"), "SUMMARY:Text\n");
    let kept = "SUMMARY:Recurring event - override #1\n";
    assert_eq!(new(kept), kept);
    assert_eq!(new("DESCRIPTION:+1 555 010 0199\n"), "DESCRIPTION:Text\n");
    assert_eq!(new("X-QQ:see http://host.invalid/q\n"), "X-QQ:Text\n");
    assert_eq!(
        new("PRODID:-//q//http://host.invalid/q//EN\n"),
        "PRODID:-//q//http://example.com/\n"
    );
    // A test account keeps its name and number, and nobody else gets the number.
    let kept = "ATTENDEE;CN=User 01:mailto:user01@example.com\r\n";
    assert_eq!(new(kept), kept);
    assert_eq!(
        new("ATTENDEE;CN=Qq:qq@host.invalid\nX-QQ;CN=username1;EMAIL=email1:cuaddr1\n"),
        "ATTENDEE;CN=User 2:mailto:user2@example.com\n\
         X-QQ;CN=User 1;EMAIL=user1@example.com:mailto:user1@example.com\n"
    );
    let oracles = "X-TZNAME:winter\nX-FOO:bar\nX-QQ-MASK-UID:uid1\n";
    assert_eq!(new(oracles), oracles);
    // A reference to an attendee follows the address of the attendee.
    let linked = new("ATTENDEE:cuaddr2\nX-QQ;X-REF=\"cuaddr2\":1\n");
    assert_eq!(
        linked,
        "ATTENDEE:mailto:user2@example.com\nX-QQ;X-REF=\"mailto:user2@example.com\":1\n"
    );
    // An edited line is folded at the widths that it had.
    assert_eq!(
        new("SUMMARY:Qq\r\n zzzzzz\r\n z\r\n"),
        "SUMMARY:Te\r\n xt\r\n"
    );
    // Text that got longer goes on in more lines of the same width.
    assert_eq!(new("UID:1@q\n q\n"), "UID:1@e\n xample.\n com\n");
    // A line that no rule changes keeps its folding.
    let folded = "RRULE:FREQ=DAI\r\n LY\r\n";
    assert_eq!(new(folded), folded);
}

#[test]
fn templates_and_code_are_read() {
    assert_eq!(
        expand("$now.year.1:0102 $now.month.-6:01 $now.3: $uid1: $x"),
        "20270102 20251201 20260618 uid1 $x"
    );
    let code = "  a = \"\"\"BEGIN:VCALENDAR\n X:a\\\\n\n  END:VCALENDAR\n  \"\"\"\n";
    assert_eq!(
        extract(code, 1, true).unwrap(),
        "BEGIN:VCALENDAR\r\n X:a\\n\r\nEND:VCALENDAR\r\n"
    );
    assert_eq!(extract(code, 2, true), None);
}

#[test]
fn sha256_of_the_standard_example() {
    assert_eq!(
        sha256(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
}
