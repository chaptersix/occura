//! Independent reference model of the reader of calendar files.
//!
//! Written from `docs/icalendar.md` and the sections of `docs/rfc5545.md` that it
//! names. It is simple rather than fast and never calls Occura.
//!
//! `read_stream` goes from octets to rows and gives the faults of the stream. It finds
//! *every* fault of the stream with the place where the profile says that it is
//! found, and then takes the least. `Row::compile` walks the steps of "Faults of a
//! row" for one row. `Series::items` is the definition in "The items of a series",
//! written out.
//!
//! Zones, the resolution of labels and the grammar of DURATION come from
//! `duration_reference.rs`, and the labels of a rule from `enumeration.rs`. The rest
//! of a master is written again here, because that model reads neither periods, nor
//! UTC dates on a zoned start, nor the reason of a fault.
//!
//! `vtimezone_reference.rs` adds the zones that a file defines. It uses the content
//! lines, the nesting, the parameters and the reading of a rule from here.
//!
//! A reason of `None` says that the profile gives the class of the error alone. A
//! comparison compares only the class there.

#[allow(dead_code)]
#[path = "duration_reference.rs"]
pub mod duration_reference;
// `duration_reference.rs` has a private copy of its own.
#[allow(dead_code, clippy::duplicate_mod)]
#[path = "enumeration.rs"]
pub mod enumeration;

use duration_reference::LONGEST;
pub use duration_reference::{Fold, Gap, Length, Policy, Zone, PRE_TRANSITION};
pub use duration_reference::{DAY, FIRST, LAST};
use enumeration::{Frequency, Rule};
use std::collections::{BTreeMap, BTreeSet};

/// "Limits".
pub const MOST_OCTETS: usize = 16_777_216;
pub const MOST_OPEN: usize = 8;
pub const MOST_ROWS: usize = 65_536;
pub const MOST_PROPERTIES: usize = 4_096;
pub const MOST_PARAMETERS: usize = 64;
pub const MOST_OVERRIDES: usize = 65_536;
pub const MOST_FRAGMENT: usize = 65_536;

type Reason = Option<&'static str>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Invalid(Reason),
    Unsupported(Reason),
    MissingZone,
    InputLimit,
    Unsynchronized,
    MissingTime,
    RepeatedTime,
    OutOfRange,
}
use Fault::*;

pub const CONTENT_LINE: Fault = Invalid(Some("ContentLine"));
const STRUCTURE: Fault = Invalid(Some("IcalStructure"));
pub const REPEATED: Fault = Invalid(Some("IcalRepeated"));
const PARAMETER: Fault = Invalid(Some("Parameter"));
const QUOTES: Fault = Invalid(Some("ParameterQuotes"));
pub const FORBIDDEN: Fault = Invalid(Some("Property"));
const NO_UID: Fault = Invalid(Some("IcalUid"));
const REFUSED: Fault = Unsupported(Some("Property"));
const MIXED: Fault = Unsupported(Some("MixedTimeBases"));

/// "A fault is an error and a line."
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    pub fault: Fault,
    pub line: usize,
}

impl Fault {
    pub fn at(self, line: usize) -> Error {
        Error { fault: self, line }
    }
}

// ---------------------------------------------------------------- content lines

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    /// Of the physical line where it begins, from 1.
    pub number: usize,
    /// Unfolded, without the line end.
    pub octets: Vec<u8>,
}

fn in_name(octet: &u8) -> bool {
    octet.is_ascii_alphanumeric() || *octet == b'-'
}

/// "00 to 08, 0A to 1F and 7F".
fn control(octet: &u8) -> bool {
    matches!(octet, 0x00..=0x08 | 0x0a..=0x1f | 0x7f)
}

impl Line {
    fn split(&self) -> (&[u8], &[u8]) {
        let end = self.octets.iter().take_while(|o| in_name(o)).count();
        self.octets.split_at(end)
    }

    /// In capitals.
    pub fn name(&self) -> String {
        String::from_utf8(self.split().0.to_ascii_uppercase()).unwrap()
    }

    fn is_utf8(&self) -> bool {
        std::str::from_utf8(&self.octets).is_ok()
    }

    fn delimited(&self) -> bool {
        matches!(self.split().1.first(), Some(b';' | b':'))
    }

    pub fn well_formed(&self) -> bool {
        self.is_utf8() && !self.split().0.is_empty() && self.delimited()
    }

    /// "if it is well formed and its name is BEGIN or END".
    fn structure(&self) -> bool {
        self.well_formed() && matches!(self.name().as_str(), "BEGIN" | "END")
    }
}

/// Steps 1 to 5 of "Content lines".
pub fn unfold(stream: &[u8]) -> Vec<Line> {
    let stream = stream.strip_prefix(b"\xef\xbb\xbf").unwrap_or(stream);
    let mut pieces: Vec<&[u8]> = stream.split(|&o| o == b'\n').collect();
    // What stands after the last LF is a line only if there is something.
    let last = pieces.pop().filter(|last| !last.is_empty());
    let ended = pieces
        .into_iter()
        .map(|p| p.strip_suffix(b"\r").unwrap_or(p));
    let mut lines: Vec<Line> = Vec::new();
    for (before, physical) in ended.chain(last).enumerate() {
        match (physical.first(), lines.last_mut()) {
            (Some(b' ' | b'\t'), Some(line)) => line.octets.extend(&physical[1..]),
            _ => {
                // An empty line that no fold has continued is skipped.
                lines.pop_if(|line| line.octets.is_empty());
                lines.push(Line {
                    number: before + 1,
                    octets: physical.to_vec(),
                });
            }
        }
    }
    lines.pop_if(|line| line.octets.is_empty());
    lines
}

// ---------------------------------------------------------------- parameters

/// What the properties that are read take from their parameters, and the value.
#[derive(Clone, Debug, Default)]
pub struct Cut {
    /// Decoded and in capitals, or None for the default type of the property.
    kind: Option<String>,
    /// VALUE as it is written, decoded.
    written: Option<String>,
    pub tzid: Option<String>,
    range: Option<String>,
    pub value: String,
}

/// "Allowed VALUE". The first is the default.
fn allowed(name: &str) -> &'static [&'static str] {
    match name {
        "DTSTART" | "DTEND" | "DUE" | "EXDATE" | "RECURRENCE-ID" => &["DATE-TIME", "DATE"],
        "RDATE" => &["DATE-TIME", "DATE", "PERIOD"],
        "DURATION" => &["DURATION"],
        "RRULE" => &["RECUR"],
        "SEQUENCE" => &["INTEGER"],
        "DTSTAMP" => &["DATE-TIME"],
        _ => &["TEXT"],
    }
}

/// RFC 6868, in one pass from the left.
fn unescape_parameter(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(first) = rest.chars().next() {
        let pair = [("^n", '\n'), ("^^", '^'), ("^'", '"')];
        match pair.iter().find(|(escape, _)| rest.starts_with(escape)) {
            Some((escape, stands_for)) => {
                out.push(*stands_for);
                rest = &rest[escape.len()..];
            }
            None => {
                out.push(first);
                rest = &rest[first.len_utf8()..];
            }
        }
    }
    out
}

/// The parts between the `separator`s that are not in quotes. An octet is in
/// quotes if an odd number of DQUOTE stands before it.
fn parts(text: &str, separator: char) -> Vec<&str> {
    let mut quoted = false;
    let split = text.split(|c| {
        quoted ^= c == '"';
        c == separator && !quoted
    });
    split.collect()
}

/// "Parameters". The line is well formed.
///
/// The text up to the first `:` outside quotes is divided at each `;` outside
/// quotes, and each part must be one parameter. The first bad part from the left
/// has the fault that the cut from left to right would meet first: up to its
/// first misplaced quote the two read the same characters.
fn cut(line: &Line) -> Result<Cut, Fault> {
    cut_as(line, allowed(&line.name()))
}

/// The same, where the place of the property gives the allowed values of VALUE.
pub fn cut_as(line: &Line, allowed: &[&str]) -> Result<Cut, Fault> {
    const DATED: [&str; 6] = [
        "DTSTART",
        "DTEND",
        "DUE",
        "RECURRENCE-ID",
        "RDATE",
        "EXDATE",
    ];
    let name = line.name();
    let rest = std::str::from_utf8(line.split().1).expect("a well-formed line");
    let head = parts(rest, ':')[0];
    let mut out = Cut::default();
    // The first part is what stands before the first `;`: nothing.
    for (before, parameter) in parts(head, ';').into_iter().skip(1).enumerate() {
        if before == MOST_PARAMETERS {
            return Err(InputLimit);
        }
        let (key, values) = parameter.split_once('=').ok_or(PARAMETER)?;
        if key.is_empty() || !key.as_bytes().iter().all(in_name) {
            return Err(PARAMETER);
        }
        let values = parts(values, ',');
        for value in &values {
            let quotes = value.matches('"').count();
            let around = value.starts_with('"') && value.ends_with('"');
            if !(quotes == 0 || quotes == 2 && around) {
                return Err(QUOTES);
            }
        }
        let key = key.to_ascii_uppercase();
        let slot = match key.as_str() {
            "VALUE" => &mut out.written,
            "TZID" if DATED.contains(&name.as_str()) => &mut out.tzid,
            "RANGE" if name == "RECURRENCE-ID" => &mut out.range,
            _ => continue,
        };
        if slot.is_some() {
            return Err(Invalid(Some("DuplicateParameter")));
        }
        let [value] = values[..] else {
            return Err(PARAMETER);
        };
        let value = unescape_parameter(value.trim_matches('"'));
        if value.is_empty() {
            return Err(Invalid(Some("EmptyParameter")));
        }
        if key == "TZID" && value.bytes().any(|o| o == b'"' || control(&o)) {
            return Err(Invalid(Some("Tzid")));
        }
        if key == "VALUE" {
            let kind = value.to_ascii_uppercase();
            if !allowed.contains(&kind.as_str()) {
                return Err(Unsupported(Some("ValueType")));
            }
            out.kind = Some(kind);
        }
        *slot = Some(value);
    }
    if head.len() == rest.len() {
        return Err(CONTENT_LINE);
    }
    out.value = rest[head.len() + 1..].to_string();
    Ok(out)
}

impl Cut {
    fn date(&self) -> bool {
        self.kind.as_deref() == Some("DATE")
    }

    fn period(&self) -> bool {
        self.kind.as_deref() == Some("PERIOD")
    }
}

// ---------------------------------------------------------------- components

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Kind {
    Event,
    ToDo,
    Journal,
}

/// A component of the stream, read or skipped.
#[derive(Debug)]
pub struct Node {
    pub name: String,
    pub parent: Option<usize>,
    /// Places of its BEGIN and END in the list of content lines.
    pub begin: usize,
    pub end: usize,
    /// The content lines directly in it, without BEGIN and END.
    pub direct: Vec<usize>,
}

fn kind(name: &str) -> Option<Kind> {
    match name {
        "VEVENT" => Some(Kind::Event),
        "VTODO" => Some(Kind::ToDo),
        "VJOURNAL" => Some(Kind::Journal),
        _ => None,
    }
}

/// "Components and nesting": the components that begin before the first fault, and
/// that fault with its place.
pub fn nest(lines: &[Line]) -> (Vec<Node>, Option<(usize, Error)>) {
    let mut nodes: Vec<Node> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for (place, line) in lines.iter().enumerate() {
        let failed = |fault: Fault| Some((place, fault.at(line.number)));
        let Some(&inner) = open.last() else {
            if !line.octets.eq_ignore_ascii_case(b"BEGIN:VCALENDAR") {
                return (nodes, failed(STRUCTURE));
            }
            open.push(nodes.len());
            nodes.push(Node::new("VCALENDAR", None, place));
            continue;
        };
        if !line.structure() {
            nodes[inner].direct.push(place);
            continue;
        }
        let name = match line.split().1.strip_prefix(b":") {
            Some(name) if !name.is_empty() && name.iter().all(in_name) => name,
            _ => return (nodes, failed(STRUCTURE)),
        };
        let name = String::from_utf8(name.to_ascii_uppercase()).unwrap();
        if line.name() == "END" {
            if nodes[inner].name != name {
                return (nodes, failed(STRUCTURE));
            }
            nodes[inner].end = place;
            open.pop();
            continue;
        }
        let whole = ["VEVENT", "VTODO", "VJOURNAL", "VFREEBUSY", "VTIMEZONE"];
        let inside_whole = kind(&nodes[inner].name).is_some() && whole.contains(&name.as_str());
        if name == "VCALENDAR" || inside_whole && is_read(&nodes, inner) {
            return (nodes, failed(STRUCTURE));
        }
        if open.len() == MOST_OPEN {
            return (nodes, failed(InputLimit));
        }
        open.push(nodes.len());
        nodes.push(Node::new(&name, Some(inner), place));
    }
    let fault = match (open.last(), nodes.is_empty()) {
        (Some(&inner), _) => Some(STRUCTURE.at(lines[nodes[inner].begin].number)),
        (None, true) => Some(STRUCTURE.at(1)),
        (None, false) => None,
    };
    (nodes, fault.map(|fault| (lines.len(), fault)))
}

impl Node {
    fn new(name: &str, parent: Option<usize>, begin: usize) -> Node {
        Node {
            name: name.to_string(),
            parent,
            begin,
            // Until its END is met. No place is as late.
            end: usize::MAX,
            direct: Vec::new(),
        }
    }
}

/// A VCALENDAR, or a VEVENT, VTODO or VJOURNAL directly in one.
fn is_read(nodes: &[Node], node: usize) -> bool {
    match nodes[node].parent {
        None => true,
        Some(parent) => nodes[parent].parent.is_none() && kind(&nodes[node].name).is_some(),
    }
}

/// The VEVENT, VTODO or VJOURNAL that is read and holds this component.
fn holder(nodes: &[Node], mut node: usize) -> Option<usize> {
    loop {
        let parent = nodes[node].parent?;
        if is_read(nodes, node) {
            return Some(node);
        }
        node = parent;
    }
}

// ---------------------------------------------------------------- one property

/// A content line directly in a component that is read.
#[derive(Clone, Debug)]
pub struct Property {
    pub line: Line,
    pub name: String,
    /// "among the first 4,096 properties"
    counted: bool,
    /// An earlier line of the component has this name.
    pub again: bool,
}

pub fn properties(lines: &[Line], direct: &[usize]) -> Vec<Property> {
    let mut names = BTreeSet::new();
    let property = |(before, &place): (usize, &usize)| {
        let name = lines[place].name();
        Property {
            line: lines[place].clone(),
            counted: before < MOST_PROPERTIES,
            again: !names.insert(name.clone()),
            name,
        }
    };
    direct.iter().enumerate().map(property).collect()
}

impl Property {
    pub fn at(&self, fault: Fault) -> Error {
        fault.at(self.line.number)
    }

    fn is(&self, names: &[&str]) -> bool {
        names.contains(&self.name.as_str())
    }

    /// Faults 1 and 2 of "Faults of one line", without the control character.
    pub fn unreadable(&self) -> Result<(), Fault> {
        if !self.counted {
            return Err(InputLimit);
        }
        match self.line.well_formed() {
            true => Ok(()),
            false => Err(CONTENT_LINE),
        }
    }

    /// The other half of fault 2.
    pub fn controlled(&self) -> Result<(), Fault> {
        match self.line.octets.iter().any(control) {
            true => Err(CONTENT_LINE),
            false => Ok(()),
        }
    }

    /// Fault 3.
    fn forbidden(&self, kind: Kind) -> Result<(), Fault> {
        let names: &[&str] = match kind {
            Kind::Event => &["DUE"],
            Kind::ToDo => &["DTEND"],
            Kind::Journal => &["DTEND", "DUE", "DURATION"],
        };
        match self.is(names) {
            true => Err(FORBIDDEN),
            false => Ok(()),
        }
    }

    /// Fault 4.
    pub fn repeated(&self) -> Result<(), Fault> {
        match self.again {
            true => Err(REPEATED),
            false => Ok(()),
        }
    }

    /// Faults 2 to 5 of a property of an override that may occur once. The line is
    /// readable.
    fn once(&self, kind: Kind) -> Result<Cut, Fault> {
        self.controlled()?;
        self.forbidden(kind)?;
        self.repeated()?;
        cut(&self.line)
    }
}

// ---------------------------------------------------------------- the stream

#[derive(Clone, Debug)]
pub struct Component {
    kind: Kind,
    /// Number of the BEGIN line.
    line: usize,
    properties: Vec<Property>,
    /// The lines in it that are not UTF-8 and stand in a skipped component.
    undecodable: Vec<usize>,
    /// Its content lines from BEGIN to END, for the caller. None if one of them is
    /// not UTF-8. (Choice 43)
    pub lines: Option<Vec<Line>>,
}

/// "a list of rows": every component with one key.
#[derive(Clone, Debug)]
pub struct Row {
    pub kind: Kind,
    pub uid: Option<String>,
    /// The text of METHOD of the object, as written.
    pub method: Option<String>,
    pub line: usize,
    pub components: Vec<Component>,
}

/// TEXT, for a UID.
pub fn unescape_text(text: &str) -> String {
    let mut out = String::new();
    let mut characters = text.chars().peekable();
    while let Some(c) = characters.next() {
        let stands_for = match (c, characters.peek()) {
            ('\\', Some('n' | 'N')) => '\n',
            ('\\', Some(&next @ ('\\' | ';' | ','))) => next,
            _ => {
                out.push(c);
                continue;
            }
        };
        characters.next();
        out.push(stands_for);
    }
    out
}

/// Every fault of one line that a UID can have alone, and its value, empty or not.
fn uid(property: &Property) -> Result<String, Fault> {
    property.unreadable()?;
    property.controlled()?;
    Ok(unescape_text(&cut(&property.line)?.value))
}

/// "The UID of a component is known if".
fn known_uid(properties: &[Property]) -> Option<String> {
    let lines = properties.iter().filter(|p| p.name == "UID");
    let values: Vec<String> = lines.map(uid).collect::<Result<_, _>>().ok()?;
    let first = values.first().filter(|value| !value.is_empty())?;
    values
        .iter()
        .all(|value| value == first)
        .then(|| first.clone())
}

/// The faults of a line directly in a VCALENDAR.
fn calendar_line(property: &Property) -> Result<(), Fault> {
    property.unreadable()?;
    if !property.is(&["VERSION", "CALSCALE", "METHOD"]) {
        return Ok(());
    }
    property.controlled()?;
    property.repeated()?;
    let value = cut(&property.line)?.value;
    match property.name.as_str() {
        "VERSION" if value != "2.0" => Err(Unsupported(Some("IcalVersion"))),
        "CALSCALE" if !value.eq_ignore_ascii_case("GREGORIAN") => {
            Err(Unsupported(Some("IcalScale")))
        }
        _ => Ok(()),
    }
}

/// From octets to rows, or the fault of the stream.
pub fn read_stream(stream: &[u8]) -> Result<Vec<Row>, Error> {
    if stream.len() > MOST_OCTETS {
        return Err(InputLimit.at(1));
    }
    let lines = unfold(stream);
    let (nodes, fault) = nest(&lines);
    // Every fault with the place where it is found. A fault of the nesting has the
    // last place that was reached, so no two faults have one place.
    let mut faults: Vec<(usize, Error)> = fault.into_iter().collect();
    let mut rows: BTreeMap<usize, Row> = BTreeMap::new();
    let mut keys: BTreeMap<(usize, Kind, String), usize> = BTreeMap::new();
    for (id, node) in nodes.iter().enumerate() {
        let begin = lines[node.begin].number;
        let direct = || properties(&lines, &node.direct);
        let Some(parent) = node.parent else {
            for (property, &place) in direct().iter().zip(&node.direct) {
                if let Err(fault) = calendar_line(property) {
                    faults.push((place, property.at(fault)));
                }
            }
            continue;
        };
        if !is_read(&nodes, id) {
            if holder(&nodes, id).is_none() {
                let bad = node.direct.iter().filter(|&&place| !lines[place].is_utf8());
                faults.extend(bad.map(|&place| (place, CONTENT_LINE.at(lines[place].number))));
            }
            continue;
        }
        let kind = kind(&node.name).expect("a component that is read");
        let properties = direct();
        let uid = known_uid(&properties);
        let key = uid.clone().map(|uid| (parent, kind, uid));
        let first = match key {
            Some(key) => *keys.entry(key).or_insert(begin),
            None => begin,
        };
        if first == begin && rows.len() >= MOST_ROWS {
            faults.push((node.end, InputLimit.at(begin)));
            // The fault of a later row is found later.
            break;
        }
        let row = rows.entry(first).or_insert_with(|| Row {
            kind,
            uid,
            method: None,
            line: begin,
            components: Vec::new(),
        });
        // A component without its END is in no list that is given.
        let whole = &lines[node.begin..lines.len().min(node.end.saturating_add(1))];
        let own: BTreeSet<usize> = node.direct.iter().map(|&p| lines[p].number).collect();
        let undecodable = whole
            .iter()
            .filter(|line| !line.is_utf8() && !own.contains(&line.number));
        row.components.push(Component {
            kind,
            line: begin,
            properties,
            undecodable: undecodable.map(|line| line.number).collect(),
            lines: whole.iter().all(Line::is_utf8).then(|| whole.to_vec()),
        });
        // The METHOD of the object can stand after the component.
        let method = nodes[parent].direct.iter().map(|&place| &lines[place]);
        let method = method.filter(|line| line.name() == "METHOD" && line.well_formed());
        let method = method.map(cut).next();
        row.method = method.and_then(Result::ok).map(|cut| cut.value);
    }
    match faults.into_iter().min_by_key(|(place, _)| *place) {
        Some((_, fault)) => Err(fault),
        None => Ok(rows.into_values().collect()),
    }
}

// ---------------------------------------------------------------- dates

#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Basis {
    Utc,
    Zoned(String),
    Floating,
    Date,
}

/// One date or time as it is written: the seconds from 1970-01-01T00:00:00 on the
/// clock of its basis.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct When {
    pub basis: Basis,
    pub label: i64,
}

/// The table of faults of one value, in its order.
pub fn when(text: &str, tzid: Option<&str>, date: bool) -> Result<When, Fault> {
    let utc = text.ends_with(['Z', 'z']);
    if [tzid.is_some(), date, utc].iter().filter(|&&is| is).count() > 1 {
        return Err(Invalid(Some("DateParameters")));
    }
    let digits = |text: &[u8]| text.iter().all(u8::is_ascii_digit);
    let octets = &text.as_bytes()[..text.len() - usize::from(utc)];
    let formed = match octets {
        _ if date => octets.len() == 8 && digits(octets),
        [day @ .., b'T' | b't', _, _, _, _, _, _] => {
            day.len() == 8 && digits(day) && digits(&octets[9..])
        }
        _ => false,
    };
    if !formed {
        return Err(Invalid(Some(match date {
            true => "DateSyntax",
            false => "DateTimeSyntax",
        })));
    }
    let number = |from: usize, to: usize| {
        let digits = octets.get(from..to).unwrap_or(b"0");
        digits.iter().fold(0, |n, d| n * 10 + u32::from(d - b'0'))
    };
    let second = number(13, 15);
    if second == 60 {
        return Err(Unsupported(Some("LeapSecond")));
    }
    let day = chrono::NaiveDate::from_ymd_opt(number(0, 4) as i32, number(4, 6), number(6, 8));
    let time = day.and_then(|day| day.and_hms_opt(number(9, 11), number(11, 13), second));
    let label = match time {
        Some(time) if number(0, 4) > 0 => time.and_utc().timestamp(),
        _ => return Err(Invalid(Some("DateOrTime"))),
    };
    let basis = match (tzid, date, utc) {
        (Some(name), ..) => Basis::Zoned(name.to_string()),
        (_, true, _) => Basis::Date,
        (_, _, true) => Basis::Utc,
        _ => Basis::Floating,
    };
    Ok(When { basis, label })
}

impl Cut {
    fn when(&self) -> Result<When, Fault> {
        when(&self.value, self.tzid.as_deref(), self.date())
    }
}

/// A DURATION, and whether it has hours, minutes or seconds. Its limit is checked
/// later.
fn duration(text: &str) -> Result<(Length, bool), Fault> {
    duration_reference::duration(text).map_err(|_| Invalid(None))
}

fn too_long(length: Length) -> bool {
    length.nominal() > LONGEST
}

// ---------------------------------------------------------------- the master

/// A line of the fragment.
#[derive(Clone, Debug)]
struct Written {
    name: String,
    cut: Cut,
}

impl Written {
    fn length(&self, tzid: Option<&str>) -> usize {
        let value = self.cut.written.as_deref();
        let value = value.map_or(String::new(), |v| format!(";VALUE={v}"));
        let tzid = tzid.map_or(String::new(), |z| format!(";TZID=\"{z}\""));
        let line = match self.name.as_str() {
            "EXRULE" => "EXRULE:\n".to_string(),
            "DURATION" | "RRULE" => format!("{}:{}\n", self.name, self.cut.value),
            name => format!("{name}{value}{tzid}:{}\n", self.cut.value),
        };
        line.len()
    }
}

#[derive(Clone, Debug)]
enum End {
    At(When),
    After(Length),
}

fn period(text: &str, tzid: Option<&str>) -> Result<(When, End), Fault> {
    // No text gives the reason of a bad period.
    let unnamed = |fault| match fault {
        Invalid(_) => Invalid(None),
        fault => fault,
    };
    let (start, end) = text.split_once('/').ok_or(Invalid(None))?;
    // "The start of a period is read before its end."
    let start = when(start, tzid, false).map_err(unnamed)?;
    let end = match end.starts_with(['P', 'p', '+', '-']) {
        // "The duration of a period is more than zero."
        true => match duration(end)?.0 {
            zero if zero == Length::default() => return Err(Invalid(None)),
            length => End::After(length),
        },
        false => End::At(when(end, tzid, false).map_err(unnamed)?),
    };
    Ok((start, end))
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Bound {
    None,
    Count(usize),
    Until(i64),
}

/// A master that has passed the checks of its text.
#[derive(Debug)]
struct Fragment {
    lines: Vec<Written>,
    start: When,
    end: Option<End>,
    rule: Option<(Rule, Bound)>,
    /// Each RDATE value in its order, and its end if it is a period.
    additions: Vec<(When, Option<End>)>,
    exclusions: Vec<When>,
}

/// An RRULE after steps 1 to 4 of "The faults of a rule".
#[derive(Debug)]
pub struct Recur {
    pub rule: Rule,
    pub count: Option<usize>,
    pub until: Option<When>,
    /// BYSETPOS beside clock parts alone, which a DATE start ignores.
    alone: bool,
}

/// `[plus / minus] 1*ndigit`: a fault of its form, and then of its value.
fn number(
    text: &str,
    signed: bool,
    digits: usize,
    range: std::ops::RangeInclusive<i64>,
    names: (&'static str, &'static str),
) -> Result<i64, Fault> {
    let bare = match signed {
        true => text.strip_prefix(['+', '-']).unwrap_or(text),
        false => text,
    };
    // "An empty item is the range error", and "a sign without a digit [...] too where
    // a sign is allowed".
    if bare.is_empty() {
        return Err(Invalid(Some(names.1)));
    }
    let formed = (1..=digits).contains(&bare.len()) && bare.bytes().all(|d| d.is_ascii_digit());
    if !formed {
        return Err(Invalid(Some(names.0)));
    }
    // A COUNT can have any number of zeros in front.
    let size = bare.trim_start_matches('0');
    let size = match size.len() {
        0 => 0,
        1..=18 => size.parse().unwrap(),
        _ => i64::MAX,
    };
    match range.contains(&size) {
        true if text.starts_with('-') => Ok(-size),
        true => Ok(size),
        false => Err(Invalid(Some(names.1))),
    }
}

/// Steps 1 to 4 of "The faults of a rule".
pub fn rule(value: &str, date: bool) -> Result<Recur, Fault> {
    if value.len() > MOST_FRAGMENT {
        return Err(InputLimit);
    }
    if !value.is_ascii() {
        return Err(Invalid(Some("NonAsciiRule")));
    }
    let mut out = Recur {
        rule: Rule::new(Frequency::Yearly),
        count: None,
        until: None,
        alone: false,
    };
    let mut seen = BTreeSet::new();
    // "One `;` at the end of the value is ignored."
    for text in value.strip_suffix(';').unwrap_or(value).split(';') {
        part(text, date, &mut seen, &mut out).map_err(|fault| match fault {
            Invalid(_) if value.contains([' ', '\t']) => Invalid(Some("RuleWhitespace")),
            fault => fault,
        })?;
    }

    use Frequency::*;
    let rule = &mut out.rule;
    let has = |name: &str| seen.contains(name);
    let ordinal = rule.weekdays.iter().any(|day| day.0 != 0);
    let clocks = ["BYHOUR", "BYMINUTE", "BYSECOND"];
    let others = seen
        .iter()
        .filter(|n| n.starts_with("BY") && *n != "BYSETPOS");
    let others: Vec<&str> = others.map(String::as_str).collect();
    let refused = [
        (!has("FREQ"), "MissingFrequency"),
        (has("COUNT") && has("UNTIL"), "CountWithUntil"),
        (has("BYMONTHDAY") && rule.freq == Weekly, "WeeklyMonthDay"),
        (
            ordinal && (!matches!(rule.freq, Monthly | Yearly) || has("BYWEEKNO")),
            "OrdinalWeekday",
        ),
        (
            has("BYWEEKNO") && rule.freq != Yearly,
            "WeekNumberFrequency",
        ),
        (
            has("BYYEARDAY") && matches!(rule.freq, Daily | Weekly | Monthly),
            "YearDayFrequency",
        ),
        (has("BYSETPOS") && others.is_empty(), "PositionAlone"),
    ];
    if let Some((_, reason)) = refused.iter().find(|(refused, _)| *refused) {
        return Err(Invalid(Some(reason)));
    }
    if date {
        // "For DATE, validate clock selectors and ignore them".
        (rule.hours, rule.minutes, rule.seconds) = (vec![], vec![], vec![]);
        out.alone = has("BYSETPOS") && others.iter().all(|name| clocks.contains(name));
    }
    Ok(out)
}

/// Step 2: "its form, its name or value, and then whether it is a repetition".
fn part(text: &str, date: bool, seen: &mut BTreeSet<String>, out: &mut Recur) -> Result<(), Fault> {
    const SELECTOR: (&str, &str) = ("SelectorSyntax", "SelectorRange");
    const ORDINAL: (&str, &str) = ("OrdinalSyntax", "OrdinalRange");
    const CLOCK: (&str, &str) = ("ClockSyntax", "ClockRange");
    const POSITIVE: (&str, &str) = ("PositiveInteger", "PositiveInteger");
    let invalid = |reason: &'static str| Invalid(Some(reason));

    let (name, value) = text.split_once('=').ok_or(invalid("RulePart"))?;
    if name.is_empty() || value.is_empty() {
        return Err(invalid("EmptyRulePart"));
    }
    let (name, value) = (name.to_ascii_uppercase(), value.to_ascii_uppercase());
    let value = value.as_str();
    let weekday = |name: &str| {
        let days = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
        let day = days.iter().position(|day| *day == name);
        day.map(|day| day as u32).ok_or(invalid("Weekday"))
    };
    let clock = |item: &str, most: i64| match item {
        "60" if most == 59 && name == "BYSECOND" => match date {
            true => Ok(60),
            false => Err(Unsupported(Some("LeapSecond"))),
        },
        item => number(item, false, 2, 0..=most, CLOCK).map(|n| n as u32),
    };
    let signed = |item: &str, digits: usize, most: i64, names| {
        number(item, true, digits, 1..=most, names).map(|n| n as i32)
    };
    let rule = &mut out.rule;
    match name.as_str() {
        "FREQ" => {
            rule.freq = match value {
                "SECONDLY" => Frequency::Secondly,
                "MINUTELY" => Frequency::Minutely,
                "HOURLY" => Frequency::Hourly,
                "DAILY" => Frequency::Daily,
                "WEEKLY" => Frequency::Weekly,
                "MONTHLY" => Frequency::Monthly,
                "YEARLY" => Frequency::Yearly,
                _ => return Err(invalid("Frequency")),
            }
        }
        "COUNT" | "INTERVAL" => {
            let n = number(value, false, usize::MAX, 1..=2_147_483_647, POSITIVE)?;
            match name.as_str() {
                "COUNT" => out.count = Some(n as usize),
                _ => rule.interval = n as u32,
            }
        }
        "UNTIL" => {
            let day = value.len() == 8 && value.bytes().all(|d| d.is_ascii_digit());
            out.until = Some(when(value, None, day)?);
        }
        "WKST" => {
            rule.wkst = match value.len() {
                2 => weekday(value)?,
                _ => return Err(invalid("WeekStart")),
            }
        }
        "BYDAY" => {
            rule.weekdays = list(value, |item| {
                let (ordinal, day) = item.split_at(item.len().saturating_sub(2));
                // An item of fewer than two characters has no day.
                let day = weekday(day)?;
                match ordinal {
                    "" => Ok((0, day)),
                    ordinal => Ok((signed(ordinal, 2, 53, SELECTOR)?, day)),
                }
            })?
        }
        "BYMONTH" => {
            let month = |item: &str| number(item, false, 2, 1..=12, SELECTOR).map(|n| n as u32);
            rule.months = list(value, month)?
        }
        "BYMONTHDAY" => rule.month_days = list(value, |item| signed(item, 2, 31, SELECTOR))?,
        "BYWEEKNO" => rule.weeks = list(value, |item| signed(item, 2, 53, SELECTOR))?,
        "BYYEARDAY" => rule.year_days = list(value, |item| signed(item, 3, 366, ORDINAL))?,
        "BYSETPOS" => rule.positions = list(value, |item| signed(item, 3, 366, ORDINAL))?,
        "BYHOUR" => rule.hours = list(value, |item| clock(item, 23))?,
        "BYMINUTE" => rule.minutes = list(value, |item| clock(item, 59))?,
        "BYSECOND" => rule.seconds = list(value, |item| clock(item, 59))?,
        _ => return Err(Unsupported(Some("RulePart"))),
    }
    match seen.insert(name) {
        true => Ok(()),
        false => Err(invalid("DuplicateRulePart")),
    }
}

/// "The items of a list are read from left to right".
fn list<T>(value: &str, item: impl Fn(&str) -> Result<T, Fault>) -> Result<Vec<T>, Fault> {
    value.split(',').map(item).collect()
}

fn civil(label: i64) -> chrono::NaiveDateTime {
    let time = chrono::DateTime::from_timestamp(label, 0);
    time.expect("a label near the supported years").naive_utc()
}

/// "The fragment of a master" and "Reading DTEND and DURATION", up to the point
/// where the zone is needed.
fn fragment(properties: &[Property]) -> Result<Fragment, Fault> {
    let names = [
        "DTSTART", "DTEND", "DUE", "DURATION", "RRULE", "RDATE", "EXDATE", "EXRULE",
    ];
    let mut lines = Vec::new();
    for property in properties.iter().filter(|p| p.is(&names)) {
        lines.push(Written {
            name: match property.name.as_str() {
                "DUE" => "DTEND".to_string(),
                name => name.to_string(),
            },
            cut: match property.name.as_str() {
                "EXRULE" => Cut::default(),
                _ => cut(&property.line).expect("checked in step 1"),
            },
        });
    }
    let size: usize = lines.iter().map(|l| l.length(l.cut.tzid.as_deref())).sum();
    if size > MOST_FRAGMENT {
        return Err(InputLimit);
    }

    // Each line in turn. A date is also kept with its property.
    let mut before: Vec<(Basis, String)> = Vec::new();
    let mut compare = |when: &When, name: &str| {
        let absolute = |basis: &Basis| matches!(basis, Basis::Utc | Basis::Zoned(_));
        // "A DTEND in UTC or with a TZID differs from no other value in UTC or with a
        // TZID", and an RDATE or EXDATE in UTC from none with a TZID.
        let loose = |(basis, name): (&Basis, &str), other: &Basis| match name {
            "DTEND" => absolute(basis) && absolute(other),
            "DTSTART" => false,
            _ => *basis == Basis::Utc && absolute(other),
        };
        let agrees = |(basis, earlier): &(Basis, String)| {
            // An RDATE in UTC and a DTSTART in UTC are of one basis.
            *basis == when.basis
                || loose((basis, earlier), &when.basis)
                || loose((&when.basis, name), basis)
        };
        if !before.iter().all(agrees) {
            return Err(MIXED);
        }
        let seen = (when.basis.clone(), name.to_string());
        if !before.contains(&seen) {
            before.push(seen);
        }
        Ok(())
    };
    let (mut start, mut dtend, mut length, mut rule_text) = (None, None, None, None);
    let (mut additions, mut exclusions) = (vec![], vec![]);
    for Written { name, cut } in &lines {
        let tzid = cut.tzid.as_deref();
        match name.as_str() {
            "DTSTART" | "DTEND" => {
                let (slot, twice) = match name.as_str() {
                    "DTSTART" => (&mut start, Some("DuplicateStart")),
                    _ => (&mut dtend, None),
                };
                // "Each finished before the next: its form, its basis, and then whether it is
                // a repetition."
                for text in cut.value.split(',') {
                    let when = when(text, tzid, cut.date())?;
                    compare(&when, name)?;
                    if slot.replace(when).is_some() {
                        return Err(Invalid(twice));
                    }
                }
            }
            "DURATION" => {
                if length.replace(duration(&cut.value)?).is_some() {
                    return Err(Invalid(None));
                }
            }
            "RRULE" => {
                if rule_text.replace(cut.value.as_str()).is_some() {
                    return Err(Unsupported(Some("MultipleRules")));
                }
            }
            "EXRULE" => return Err(REFUSED),
            _ if cut.period() => {
                for text in cut.value.split(',') {
                    let (start, end) = period(text, tzid)?;
                    compare(&start, name)?;
                    if let End::At(end) = &end {
                        if end.basis != start.basis {
                            return Err(MIXED);
                        }
                        if end.basis == Basis::Utc && end.label <= start.label {
                            return Err(Invalid(None));
                        }
                    }
                    additions.push((start, Some(end)));
                }
            }
            _ => {
                for text in cut.value.split(',') {
                    let when = when(text, tzid, cut.date())?;
                    compare(&when, name)?;
                    match name.as_str() {
                        "RDATE" => additions.push((when, None)),
                        _ => exclusions.push(when),
                    }
                }
            }
        }
    }

    let date = start
        .as_ref()
        .is_some_and(|s: &When| s.basis == Basis::Date);
    // Without a DTSTART the start is no DATE.
    let rule = rule_text.map(|text| rule(text, date)).transpose()?;
    let start = start.ok_or(Invalid(Some("MissingStart")))?;
    if dtend.is_some() && length.is_some() {
        return Err(Invalid(None));
    }
    if date && length.is_some_and(|(_, timed)| timed) {
        return Err(Invalid(None));
    }
    // "UTC and DATE values are compared when parsed."
    let as_written = matches!(start.basis, Basis::Utc | Basis::Date);
    let before = |end: &When| end.basis == start.basis && end.label < start.label;
    if as_written && dtend.as_ref().is_some_and(before) {
        return Err(Invalid(None));
    }
    let long = |end: &End| matches!(end, End::After(length) if too_long(*length));
    let end = dtend.map(End::At);
    let end = end.or(length.map(|(length, _)| End::After(length)));
    if end
        .iter()
        .chain(additions.iter().filter_map(|a| a.1.as_ref()))
        .any(long)
    {
        return Err(OutOfRange);
    }
    let rule = rule.map(|recur| bind(recur, &start)).transpose()?;
    Ok(Fragment {
        lines,
        start,
        end,
        rule,
        additions,
        exclusions,
    })
}

/// Step 5 of "The faults of a rule". An UNTIL before the start is none of them.
fn bind(recur: Recur, start: &When) -> Result<(Rule, Bound), Fault> {
    let Recur {
        mut rule,
        count,
        until,
        alone,
    } = recur;
    let wanted = match start.basis {
        Basis::Utc | Basis::Zoned(_) => Basis::Utc,
        Basis::Floating => Basis::Floating,
        Basis::Date => Basis::Date,
    };
    // "On a DATE start a local time gives its date."
    let until = until.map(|until| match (&start.basis, &until.basis) {
        (Basis::Date, Basis::Floating) => When {
            basis: Basis::Date,
            label: until.label.div_euclid(DAY) * DAY,
        },
        _ => until,
    });
    let bound = match (count, until) {
        (Some(count), _) => Bound::Count(count),
        (None, None) => Bound::None,
        (None, Some(until)) if until.basis != wanted => {
            return Err(Invalid(Some("UntilType")));
        }
        (None, Some(until)) => Bound::Until(until.label),
    };
    use Frequency::*;
    if start.basis == Basis::Date && matches!(rule.freq, Hourly | Minutely | Secondly) {
        return Err(Unsupported(Some("SubdailyDate")));
    }
    if alone {
        return Err(Invalid(Some("PositionWithoutDate")));
    }
    // More periods than the supported years have are as good as any number.
    let most = match rule.freq {
        Yearly => 10_000,
        Monthly => 120_000,
        Weekly => 530_000,
        Daily => 3_700_000,
        Hourly => 88_800_000,
        Minutely | Secondly => u32::MAX,
    };
    rule.interval = rule.interval.min(most);
    let first = civil(start.label);
    if rule.enumerate(first, first, 1) != Ok(vec![first]) {
        return Err(Unsynchronized);
    }
    Ok((rule, bound))
}

// ---------------------------------------------------------------- zones

/// "The resolver has one operation". An error is the error of the row.
pub type Zones<'a> = &'a dyn Fn(&str) -> Result<Zone, Fault>;

/// "answers the names of the bundled data, spelled exactly".
pub fn iana(name: &str) -> Result<Zone, Fault> {
    match jiff_tzdb::get(name) {
        Some((exact, _)) if exact == name => Ok(Zone::load(name)),
        _ => Err(MissingZone),
    }
}

/// What compiling takes: "a resolver, an optional projection zone and a policy".
#[derive(Clone, Copy)]
pub struct Context<'a> {
    pub zones: Zones<'a>,
    pub projection: Option<&'a Zone>,
    pub policy: Policy,
}

impl Context<'_> {
    /// The zone that a basis needs. UTC needs none.
    fn zone(&self, basis: &Basis) -> Result<Zone, Fault> {
        match basis {
            Basis::Utc => Ok(Zone::utc()),
            Basis::Zoned(name) => (self.zones)(name),
            Basis::Floating | Basis::Date => self.projection.cloned().ok_or(MissingZone),
        }
    }
}

/// A zone with a policy.
#[derive(Clone, Debug)]
struct Clock {
    zone: Zone,
    policy: Policy,
}

impl Clock {
    /// The instants that the policy selects for a label, in the supported years or not.
    fn selected(&self, when: &When) -> Result<Vec<i64>, Fault> {
        if when.basis == Basis::Utc {
            return Ok(vec![when.label]);
        }
        let hits = self.zone.resolve(when.label, self.policy);
        hits.map_err(|fault| match fault {
            duration_reference::Fault::MissingTime => MissingTime,
            _ => RepeatedTime,
        })
    }

    /// The same for a label of a master, which has every instant or a fault.
    fn resolve(&self, when: &When) -> Result<Vec<i64>, Fault> {
        let hits = self.selected(when)?;
        match hits.iter().all(|t| (FIRST..=LAST).contains(t)) {
            true => Ok(hits),
            false => Err(OutOfRange),
        }
    }

    /// The earliest of the projections of a label, with either offset at a change.
    fn earliest(&self, when: &When) -> i64 {
        if when.basis == Basis::Utc {
            return when.label;
        }
        let with = |gap| {
            let fold = Fold::Earlier;
            self.zone.one(when.label, Policy { gap, fold })
        };
        with(Gap::Forward).min(with(Gap::Backward))
    }

    /// R of a label that is written: one instant, or the fault of an error policy.
    fn written(&self, when: &When) -> Result<i64, Fault> {
        self.selected(when)?;
        if when.basis == Basis::Utc {
            return Ok(when.label);
        }
        let instant = self.zone.one(when.label, self.policy);
        match (FIRST..=LAST).contains(&instant) {
            true => Ok(instant),
            false => Err(OutOfRange),
        }
    }

    fn reading(&self, instant: i64) -> i64 {
        instant + self.zone.offset(instant)
    }

    /// The midnight, as a label, of "the latest date whose midnight resolves to s,
    /// under the plan's policy or with R".
    fn midnight(&self, s: i64) -> i64 {
        let today = self.reading(s).div_euclid(DAY);
        let mut near = (today - 3..=today + 3).rev().map(|day| day * DAY);
        let resolves = |midnight: &i64| {
            let hits = self.zone.resolve(*midnight, self.policy);
            hits.is_ok_and(|hits| hits.contains(&s)) || self.zone.one(*midnight, self.policy) == s
        };
        near.find(resolves).expect("a DATE start is a midnight")
    }

    /// "The end of an occurrence".
    fn end(&self, s: i64, length: Length, date: bool) -> i64 {
        let Length { days, seconds } = length;
        let shown = match (date, days) {
            (true, _) => self.midnight(s),
            (false, 0) => return s + seconds,
            (false, _) => self.reading(s),
        };
        s.max(self.zone.one(shown + days * DAY, self.policy)) + seconds
    }
}

// ---------------------------------------------------------------- compiling

#[derive(Debug)]
struct Master {
    fragment: Fragment,
    additions: BTreeSet<i64>,
    exclusions: BTreeSet<i64>,
    /// For each start of a period, the lengths of the periods that produce it.
    periods: BTreeMap<i64, Vec<Length>>,
    length: Length,
}

/// `of_end` is the clock of a DTEND that has another basis than DTSTART.
fn compile(fragment: Fragment, clock: &Clock, of_end: &Clock) -> Result<Master, Fault> {
    let date = fragment.start.basis == Basis::Date;
    let mut exclusions = BTreeSet::new();
    for when in &fragment.exclusions {
        exclusions.extend(clock.resolve(when)?);
    }
    let mut starts = Vec::new();
    for (when, _) in &fragment.additions {
        starts.push(clock.resolve(when)?);
    }
    clock.resolve(&fragment.start)?;
    let length = match &fragment.end {
        None => Length::new(i64::from(date), 0),
        // "A DATE event whose end equals its start, or whose DURATION is zero, lasts one
        // day."
        Some(End::After(length)) if date => Length::new(length.days.max(1), 0),
        Some(End::After(length)) => *length,
        Some(End::At(end)) if date => days(&fragment.start, end),
        Some(End::At(end)) => span(&fragment.start, end, clock, of_end)?,
    };
    let mut lengths: BTreeMap<i64, Vec<Length>> = BTreeMap::new();
    let mut additions = BTreeSet::new();
    for ((start, end), instants) in fragment.additions.iter().zip(starts) {
        additions.extend(&instants);
        let length = match end {
            None => continue,
            Some(End::After(length)) => *length,
            Some(End::At(end)) => match span(start, end, clock, clock)? {
                zero if zero == Length::default() => return Err(Invalid(None)),
                length => length,
            },
        };
        for instant in instants {
            lengths.entry(instant).or_default().push(length);
        }
    }
    Ok(Master {
        fragment,
        additions,
        exclusions,
        periods: lengths,
        length,
    })
}

/// The days from one DATE to another, and one from a date to itself.
fn days(start: &When, end: &When) -> Length {
    Length::new(((end.label - start.label) / DAY).max(1), 0)
}

/// R(end) − R(start), each in its own zone, with the end resolved first and then
/// compared.
fn span(start: &When, end: &When, clock: &Clock, of_end: &Clock) -> Result<Length, Fault> {
    let end = of_end.written(end)?;
    let start = match start.basis {
        Basis::Utc => start.label,
        _ => clock.zone.one(start.label, clock.policy),
    };
    match end >= start {
        true => Ok(Length::new(0, end - start)),
        false => Err(Invalid(None)),
    }
}

impl Master {
    /// M: the instances through an instant. The error is that of a label of the rule
    /// that an error policy rejects, which can fail a query and not the building.
    fn instances(&self, clock: &Clock, through: i64) -> Result<BTreeSet<i64>, Fault> {
        let Fragment { start, rule, .. } = &self.fragment;
        let mut out: BTreeSet<i64> = self.additions.clone();
        let at = |label: i64| When {
            basis: start.basis.clone(),
            label,
        };
        match rule {
            None => out.extend(clock.resolve(&at(start.label))?),
            Some((rule, bound)) => {
                // No label after this one has an instant through `through`.
                let last = through.saturating_add(3 * DAY).min(LAST).max(start.label);
                let mut used = 0;
                for label in self.labels(rule, *bound, last, clock) {
                    if *bound == Bound::Count(used) {
                        break;
                    }
                    // A fault counts only for a label that can matter to the query.
                    let zoned = matches!(start.basis, Basis::Utc | Basis::Zoned(_));
                    let earliest = clock.earliest(&at(label));
                    let beyond = match *bound {
                        Bound::Until(until) if zoned => earliest > until,
                        Bound::Until(until) => label > until,
                        _ => false,
                    };
                    if beyond || earliest > through {
                        continue;
                    }
                    let hits = clock.resolve(&at(label))?;
                    used += usize::from(!hits.is_empty());
                    out.extend(hits.into_iter().filter(|&t| match *bound {
                        Bound::Until(until) if zoned => t <= until,
                        Bound::Until(until) => label <= until,
                        _ => true,
                    }));
                }
            }
        }
        out.retain(|t| *t <= through && !self.exclusions.contains(t));
        Ok(out)
    }

    /// Labels of the rule through `last`, or enough of them for a COUNT.
    fn labels(&self, rule: &Rule, bound: Bound, last: i64, clock: &Clock) -> Vec<i64> {
        let first = self.fragment.start.label;
        let mut reach = 64 * DAY;
        loop {
            let stop = match bound {
                Bound::Count(_) => last.min(first.saturating_add(reach)),
                Bound::Until(until) => last.min(until + 2 * DAY).max(first),
                Bound::None => last,
            };
            let labels = rule.enumerate(civil(first), civil(stop), usize::MAX);
            let labels = labels.expect("no limit of periods").into_iter();
            let labels: Vec<i64> = labels.map(|label| label.and_utc().timestamp()).collect();
            let kept = |label: &&i64| clock.zone.resolve(**label, clock.policy) != Ok(vec![]);
            match bound {
                Bound::Count(n) if stop < last && labels.iter().filter(kept).count() < n => {
                    reach *= 4;
                }
                _ => return labels,
            }
        }
    }

    /// "end(s)" of "The length of a member".
    fn end(&self, clock: &Clock, s: i64) -> i64 {
        let date = self.fragment.start.basis == Basis::Date;
        let own = vec![self.length];
        let lengths = self.periods.get(&s).unwrap_or(&own);
        let ends = lengths.iter().map(|&length| clock.end(s, length, date));
        ends.max().expect("one length or more")
    }
}

#[derive(Clone, Debug)]
struct Override {
    line: usize,
    key: i64,
    written_key: When,
    range: bool,
    cancelled: bool,
    sequence: Revised<i64>,
    dtstamp: Revised<Option<i64>>,
    /// Of a kept override that is not cancelled.
    start: i64,
    length: Option<Length>,
    /// The clock of a DTSTART in another zone than the series.
    own: Option<Clock>,
}

/// SEQUENCE or DTSTAMP: a value, or the fault that it is only if the value has to
/// decide between two overrides.
type Revised<T> = Result<T, Error>;

/// A row that was built.
#[derive(Debug)]
pub struct Series {
    /// None for a row without a zone, such as an undated one alone.
    pub basis: Option<Basis>,
    clock: Clock,
    cancelled: bool,
    master: Option<Master>,
    overrides: Vec<Override>,
}

/// "a key, a start and an end".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Item {
    pub start: i64,
    pub key: i64,
    pub end: i64,
}

impl Series {
    /// "The items of a series": every override, and every instance of the master
    /// through an instant. An item can start after it, or an earlier key after a
    /// later one, since a range moves both ways.
    ///
    /// The search runs from DTSTART to the second `through`, included. The queries of
    /// `docs/engine.md` end before a cutoff, so without ranges a cutoff c is
    /// `through` = c - 1: c is b for a window that ends at b, and t for `matches` at a
    /// start t. A label that a policy rejects fails the call if its first projection is
    /// at `through` or before, and before the key of a cancelled range that is the last one.
    /// A query has a lower bound too, and an uncounted rule does
    /// not fail it for a label whose last projection is before that bound. This call has
    /// none. The cutoffs of the single sources of a series, or of the members of a set,
    /// are not modelled.
    pub fn items(&self, through: i64) -> Result<Vec<Item>, Fault> {
        if self.cancelled {
            return Ok(vec![]);
        }
        let date = self.basis == Some(Basis::Date);
        let clock = &self.clock;
        let master_end = |s: i64| match &self.master {
            Some(master) => master.end(clock, s),
            None => clock.end(s, Length::new(i64::from(date), 0), date),
        };
        let end = |s: i64, length: Option<Length>| match length {
            Some(length) => clock.end(s, length, date),
            None => master_end(s),
        };
        let mut items = Vec::new();
        for o in self.overrides.iter().filter(|o| !o.cancelled) {
            items.push(Item {
                key: o.key,
                start: o.start,
                end: match (&o.own, o.length) {
                    (Some(own), Some(length)) => own.end(o.start, length, date),
                    _ => end(o.start, o.length),
                },
            });
        }
        // "The interval before the first range ends before the key of that range", and that of
        // a range before the key of the next one. No instance under a cancelled range is an
        // item, so none is searched from the key of the last range on if it is cancelled.
        let last = self.overrides.iter().filter(|o| o.range);
        let last = last.max_by_key(|o| o.key).filter(|o| o.cancelled);
        let through = last.map_or(through, |o| through.min(o.key - 1));
        let instances = match &self.master {
            Some(master) => master.instances(clock, through)?,
            None => BTreeSet::new(),
        };
        let keys: BTreeSet<i64> = self.overrides.iter().map(|o| o.key).collect();
        for m in instances.into_iter().filter(|m| !keys.contains(m)) {
            let ranges = self.overrides.iter().filter(|o| o.range && o.key < m);
            let Some(g) = ranges.max_by_key(|o| o.key) else {
                items.push(Item {
                    key: m,
                    start: m,
                    end: master_end(m),
                });
                continue;
            };
            let start = self.shifted(m, g);
            if !g.cancelled && (FIRST..=LAST).contains(&start) {
                items.push(Item {
                    key: m,
                    start,
                    end: end(start, g.length),
                });
            }
        }
        items.sort();
        Ok(items)
    }

    /// start(m, g).
    fn shifted(&self, m: i64, g: &Override) -> i64 {
        let clock = &self.clock;
        if g.start == g.key {
            return m;
        }
        match self.basis {
            Some(Basis::Utc) => m + (g.start - g.key),
            Some(Basis::Date) => {
                let shift = clock.midnight(g.start) - clock.midnight(g.key);
                clock.zone.one(clock.midnight(m) + shift, clock.policy)
            }
            _ => {
                let shift = clock.reading(g.start) - clock.reading(g.key);
                clock.zone.one(clock.reading(m) + shift, clock.policy)
            }
        }
    }

    /// The BEGIN lines of the overrides that count, one for each key.
    pub fn kept(&self) -> Vec<usize> {
        self.overrides.iter().map(|o| o.line).collect()
    }
}

/// The basis of a series while its overrides are read.
struct Bases<'a> {
    context: Context<'a>,
    /// With a master its basis and zone are given.
    master: bool,
    seen: BTreeSet<Basis>,
    zone: Option<Zone>,
}

impl Bases<'_> {
    /// "Time bases", for one value after those before it, then its zone.
    fn admit(&mut self, basis: &Basis) -> Result<(), Fault> {
        use Basis::*;
        let agrees = |other: &Basis| match (other, basis) {
            (Zoned(_), Utc) => true,
            // Only with a master is UTC the basis of the series and not of a value.
            (Utc, Zoned(_)) => !self.master,
            (other, basis) => other == basis,
        };
        if !self.seen.iter().all(agrees) {
            return Err(MIXED);
        }
        if self.master {
            return Ok(());
        }
        if self.zone.is_none() && *basis != Utc {
            self.zone = Some(self.context.zone(basis)?);
        }
        self.seen.insert(basis.clone());
        Ok(())
    }

    /// DTSTART or DTEND of an override, and its zone if that is not the zone of the
    /// series. `any` says whether it can have a zone of its own.
    fn admit_date(&mut self, basis: &Basis, any: bool) -> Result<Option<Clock>, Fault> {
        use Basis::*;
        let absolute = |basis: &Basis| matches!(basis, Utc | Zoned(_));
        let named = self.seen.iter().any(|basis| matches!(basis, Zoned(_)));
        // Without a zone so far the first TZID names that of the series.
        let first = !self.master && !named;
        let other = matches!(basis, Zoned(_)) && !self.seen.contains(basis) && !first;
        if !(any && other && self.seen.iter().all(absolute)) {
            return self.admit(basis).map(|()| None);
        }
        let policy = self.context.policy;
        let zone = self.context.zone(basis)?;
        Ok(Some(Clock { zone, policy }))
    }

    /// The basis of the series.
    fn series(&self) -> Option<Basis> {
        let zoned = self.seen.iter().find(|basis| **basis != Basis::Utc);
        zoned.or(self.seen.first()).cloned()
    }

    fn clock(&self) -> Clock {
        Clock {
            zone: self.zone.clone().unwrap_or_else(Zone::utc),
            policy: self.context.policy,
        }
    }
}

// ---------------------------------------------------------------- faults of a row

const RECURRING: [&str; 4] = ["RRULE", "RDATE", "EXDATE", "EXRULE"];

impl Component {
    fn named<'a>(&'a self, names: &'a [&'a str]) -> impl Iterator<Item = &'a Property> {
        self.properties.iter().filter(move |p| p.is(names))
    }

    fn has(&self, names: &[&str]) -> bool {
        self.named(names).next().is_some()
    }

    fn overrides(&self) -> bool {
        self.has(&["RECURRENCE-ID"])
    }

    /// After step 1, so STATUS has no fault.
    fn cancelled(&self) -> bool {
        let mut values = self.named(&["STATUS"]).map(|p| cut(&p.line));
        values.any(|cut| cut.is_ok_and(|cut| cut.value.eq_ignore_ascii_case("CANCELLED")))
    }

    fn undated(&self, method: bool) -> bool {
        !self.has(&["DTSTART"]) && !self.has(&RECURRING) && (self.kind != Kind::Event || method)
    }

    /// Step 1.
    fn lines(&self) -> Result<(), Error> {
        let mut faults = BTreeMap::new();
        for &number in &self.undecodable {
            faults.insert(number, CONTENT_LINE);
        }
        for property in &self.properties {
            if let Err(fault) = self.line(property) {
                faults.insert(property.line.number, fault);
            }
        }
        if let Some((&line, fault)) = faults.first_key_value() {
            return Err(fault.at(line));
        }
        // "An override needs a UID."
        match self.has(&["UID"]) || !self.overrides() {
            true => Ok(()),
            false => Err(NO_UID.at(self.line)),
        }
    }

    /// Whether an earlier line of this name has another value. An earlier line with a
    /// fault is reported before this one.
    fn differs(&self, property: &Property, value: impl Fn(&Property) -> Option<String>) -> bool {
        let mut all = self.properties.iter().filter(|p| p.name == property.name);
        all.next().map(&value) != Some(value(property))
    }

    fn line(&self, property: &Property) -> Result<(), Fault> {
        property.unreadable()?;
        match property.name.as_str() {
            "UID" => match uid(property)? {
                empty if empty.is_empty() && self.overrides() => Err(NO_UID),
                _ if self.differs(property, |p| uid(p).ok()) => Err(REPEATED),
                _ => Ok(()),
            },
            "STATUS" => {
                property.controlled()?;
                cut(&property.line)?;
                // The earlier line can be malformed. Then its own fault comes first.
                let value = |p: &Property| {
                    p.unreadable().ok()?;
                    Some(cut(&p.line).ok()?.value.to_ascii_uppercase())
                };
                match self.differs(property, value) {
                    true => Err(REPEATED),
                    false => Ok(()),
                }
            }
            "DTSTART" | "DTEND" | "DUE" | "DURATION" | "RRULE" | "RDATE" | "EXDATE"
                if !self.overrides() =>
            {
                property.controlled()?;
                property.forbidden(self.kind)?;
                cut(&property.line).map(|_| ())
            }
            _ => Ok(()),
        }
    }

    /// SEQUENCE, by "Overrides". Lines with different values have none that is known.
    fn sequence(&self) -> Result<Revised<i64>, Error> {
        let mut sequence = None;
        for property in self.named(&["SEQUENCE"]) {
            let read = || {
                property.controlled()?;
                let text = cut(&property.line)?.value;
                let digits = text.strip_prefix(['+', '-']).unwrap_or(&text);
                let size = match digits.is_empty() || !digits.bytes().all(|d| d.is_ascii_digit()) {
                    true => None,
                    false => Some(
                        digits
                            .bytes()
                            .fold(0, |n: i64, d| (n * 10 + i64::from(d - b'0')).min(1 << 31)),
                    ),
                };
                match size {
                    Some(0) => Ok(0),
                    Some(size) if size < 1 << 31 && !text.starts_with('-') => Ok(size),
                    _ => Err(Invalid(Some("IcalSequence"))),
                }
            };
            let value = read().map_err(|fault| property.at(fault))?;
            sequence = Some(match sequence {
                Some(Ok(earlier)) if earlier != value => Err(property.at(REPEATED)),
                Some(known) => known,
                None => Ok(value),
            });
        }
        Ok(sequence.unwrap_or(Ok(0)))
    }

    /// DTSTAMP. A missing one "comes before any other". An empty one has no value that is
    /// known.
    fn dtstamp(&self) -> Result<Revised<Option<i64>>, Error> {
        const EXPECTED: Fault = Unsupported(Some("ExpectedUtc"));
        let mut dtstamp = Ok(None);
        for property in self.named(&["DTSTAMP"]) {
            let read = || {
                let text = property.once(self.kind)?.value;
                match text.ends_with(['Z', 'z']) {
                    _ if text.is_empty() => Ok(None),
                    true => when(&text, None, false).map(Some),
                    false => Err(EXPECTED),
                }
            };
            dtstamp = match read().map_err(|fault| property.at(fault))? {
                Some(when) => Ok(Some(when.label)),
                None => Err(property.at(EXPECTED)),
            };
        }
        Ok(dtstamp)
    }

    /// "Step 3 there", for one override.
    fn key(&self, bases: &mut Bases) -> Result<Override, Error> {
        let whole = |fault: Fault| fault.at(self.line);
        let mut keys = self.named(&["RECURRENCE-ID"]);
        let first = keys.next().expect("an override has a key");
        let cut = first.once(self.kind).map_err(|fault| first.at(fault))?;
        let range = match cut
            .range
            .as_ref()
            .map(|r| r.to_ascii_uppercase())
            .as_deref()
        {
            None => false,
            Some("THISANDFUTURE") => true,
            Some("THISANDPRIOR") => return Err(whole(Unsupported(Some("Parameter")))),
            Some(_) => return Err(whole(PARAMETER)),
        };
        if self.has(&RECURRING) {
            return Err(whole(REFUSED));
        }
        let written_key = cut.when().map_err(|fault| first.at(fault))?;
        bases.admit(&written_key.basis).map_err(whole)?;
        if let Some(second) = keys.next() {
            let fault = second.controlled().and(second.repeated());
            return Err(second.at(fault.expect_err("it is the second")));
        }
        let key = bases.clock().written(&written_key).map_err(whole)?;
        Ok(Override {
            line: self.line,
            key,
            written_key,
            range,
            cancelled: self.cancelled(),
            sequence: self.sequence()?,
            dtstamp: self.dtstamp()?,
            start: key,
            length: None,
            own: None,
        })
    }

    /// "Step 5 there", for one override that is kept and not cancelled.
    fn times(&self, o: &mut Override, bases: &mut Bases) -> Result<(), Error> {
        let whole = |fault: Fault| fault.at(self.line);
        let mut dtstart: Option<When> = None;
        let mut dtend: Option<When> = None;
        let mut of_end = None;
        for (names, slot) in [(&["DTSTART"][..], 0), (&["DTEND", "DUE"][..], 1)] {
            for property in self.named(names) {
                let cut = property.once(self.kind);
                let when = cut.and_then(|cut| cut.when());
                let when = when.map_err(|fault| property.at(fault))?;
                // "The DTSTART of a range is in UTC or in the zone of the series."
                let any = slot == 1 || !o.range;
                let own = bases.admit_date(&when.basis, any).map_err(whole)?;
                match slot {
                    0 => (dtstart, o.own) = (Some(when), own),
                    _ => (dtend, of_end) = (Some(when), own),
                }
            }
        }
        let mut length = None;
        for property in self.named(&["DURATION"]) {
            let cut = property.once(self.kind);
            let read = cut.and_then(|cut| duration(&cut.value));
            length = Some(read.map_err(|fault| property.at(fault))?);
        }

        let date = o.written_key.basis == Basis::Date;
        let clock = bases.clock();
        if dtend.is_some() && length.is_some() {
            return Err(whole(Invalid(None)));
        }
        if date && length.is_some_and(|(_, timed)| timed) {
            return Err(whole(Invalid(None)));
        }
        if let Some(dtstart) = &dtstart {
            let own = o.own.as_ref().unwrap_or(&clock);
            o.start = own.written(dtstart).map_err(whole)?;
        }
        o.length = match (&dtend, length) {
            (Some(end), _) => {
                // "For a DATE the dates are the written ones", and none is resolved.
                let first = dtstart.as_ref().unwrap_or(&o.written_key);
                let of_end = of_end.as_ref().unwrap_or(&clock);
                let (from, to) = match date {
                    true => (first.label, end.label),
                    false => (o.start, of_end.written(end).map_err(whole)?),
                };
                if to < from {
                    return Err(whole(Invalid(None)));
                }
                Some(match date {
                    true => days(first, end),
                    false => Length::new(0, to - from),
                })
            }
            (None, Some((length, _))) if too_long(length) => return Err(whole(OutOfRange)),
            (None, Some((length, _))) if date => Some(Length::new(length.days.max(1), 0)),
            (None, Some((length, _))) => Some(length),
            (None, None) if dtstart.is_some() => Some(Length::new(i64::from(date), 0)),
            (None, None) => None,
        };
        Ok(())
    }
}

/// The places of the overrides that count, one for each key: the last of those with the
/// highest SEQUENCE and then the latest DTSTAMP. A value that is not known is a fault only
/// where it has to be compared.
fn counting(read: &[Override]) -> Result<BTreeSet<usize>, Error> {
    let mut groups: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
    for (place, o) in read.iter().enumerate() {
        groups.entry(o.key).or_default().push(place);
    }
    let mut faults = BTreeMap::new();
    let mut counts = BTreeSet::new();
    for group in groups.into_values() {
        if let [only] = group[..] {
            counts.insert(only);
            continue;
        }
        let sequence = |place: &usize| read[*place].sequence;
        let bad = group
            .iter()
            .filter_map(|p| Some(((0, *p), sequence(p).err()?)));
        faults.extend(bad);
        let highest = group.iter().filter_map(|p| sequence(p).ok()).max();
        let mut rest = group.clone();
        rest.retain(|p| sequence(p).ok() == highest);
        if rest.len() > 1 {
            let bad = rest
                .iter()
                .filter_map(|p| Some(((1, *p), read[*p].dtstamp.err()?)));
            faults.extend(bad);
        }
        // Of equals it is the last.
        let best = rest.into_iter().max_by_key(|p| (read[*p].dtstamp.ok(), *p));
        counts.extend(best);
    }
    // Every SEQUENCE comes before every DTSTAMP.
    match faults.into_iter().next() {
        Some((_, fault)) => Err(fault),
        None => Ok(counts),
    }
}

impl Row {
    /// "Faults of a row", steps 1 and 2: what can be said without a zone or a policy.
    pub fn check(&self) -> Result<(), Error> {
        for component in &self.components {
            component.lines()?;
        }
        let mut masters = self.components.iter().filter(|c| !c.overrides());
        match masters.nth(1) {
            Some(second) => Err(Invalid(Some("IcalMaster")).at(second.line)),
            None => Ok(()),
        }
    }

    /// The series, or the first fault of all steps.
    pub fn compile(&self, context: Context) -> Result<Series, Error> {
        self.check()?;
        let mut bases = Bases {
            context,
            master: false,
            seen: BTreeSet::new(),
            zone: None,
        };

        // Step 3.
        let master = self.components.iter().find(|c| !c.overrides());
        let cancelled = master.is_some_and(Component::cancelled);
        let dated = master.filter(|m| !m.undated(self.method.is_some()));
        let mut compiled = None;
        if let Some(master) = dated {
            let build = || {
                let fragment = fragment(&master.properties)?;
                let zone = context.zone(&fragment.start.basis)?;
                // "The zone of DTEND, if it has another TZID, comes after that of DTSTART."
                let of_end = match &fragment.end {
                    Some(End::At(end)) if end.basis != fragment.start.basis => {
                        context.zone(&end.basis)?
                    }
                    _ => zone.clone(),
                };
                let named = |line: &Written| {
                    let zone = if line.name == "DTEND" { &of_end } else { &zone };
                    line.length(line.cut.tzid.as_ref().map(|_| zone.name.as_str()))
                };
                if fragment.lines.iter().map(named).sum::<usize>() > MOST_FRAGMENT {
                    return Err(InputLimit);
                }
                let basis = fragment.start.basis.clone();
                let policy = context.policy;
                let clock = Clock { zone, policy };
                let of_end = Clock {
                    zone: of_end,
                    policy,
                };
                Ok((basis, compile(fragment, &clock, &of_end)?, clock))
            };
            let (basis, built, clock) = build().map_err(|fault: Fault| fault.at(master.line))?;
            bases.master = true;
            bases.seen.insert(basis);
            bases.zone = Some(clock.zone);
            compiled = Some(built);
        }

        // Step 4, by the steps of "Building a series".
        let given: Vec<&Component> = self.components.iter().filter(|c| c.overrides()).collect();
        if let Some(beyond) = given.get(MOST_OVERRIDES) {
            return Err(InputLimit.at(beyond.line));
        }
        let mut read = Vec::new();
        for component in &given {
            read.push(component.key(&mut bases)?);
        }
        let counts = counting(&read)?;
        let mut overrides = Vec::new();
        for (place, mut o) in read.into_iter().enumerate() {
            if !counts.contains(&place) {
                continue;
            }
            if !o.cancelled {
                given[place].times(&mut o, &mut bases)?;
            }
            overrides.push(o);
        }
        Ok(Series {
            basis: bases.series(),
            clock: bases.clock(),
            cancelled,
            master: compiled,
            overrides,
        })
    }
}
