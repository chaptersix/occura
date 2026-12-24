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
//! Three answers are not results:
//!
//! * `Fault::Open`: the profile can be read in two ways for this input. A comparison
//!   must skip such a case and count it.
//! * `Fault::Elsewhere`: the input has a fault that only the profile of RRULE
//!   decides, and the sections read here do not name its class.
//! * A reason of `None`: the profile gives the class of the error alone.

#[allow(dead_code)]
#[path = "duration_reference.rs"]
pub mod duration_reference;
// `duration_reference.rs` has a private copy of its own.
#[allow(dead_code, clippy::duplicate_mod)]
#[path = "enumeration.rs"]
mod enumeration;

pub use duration_reference::{Fold, Gap, Length, Policy, Zone, PRE_TRANSITION};
use duration_reference::{DAY, FIRST, LAST, LONGEST};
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
    Open(&'static str),
    Elsewhere(&'static str),
}
use Fault::*;

const CONTENT_LINE: Fault = Invalid(Some("ContentLine"));
const STRUCTURE: Fault = Invalid(Some("IcalStructure"));
const REPEATED: Fault = Invalid(Some("IcalRepeated"));
const PARAMETER: Fault = Invalid(Some("Parameter"));
const QUOTES: Fault = Invalid(Some("ParameterQuotes"));
const FORBIDDEN: Fault = Invalid(Some("Property"));
const REFUSED: Fault = Unsupported(Some("Property"));
const MIXED: Fault = Unsupported(Some("MixedTimeBases"));

/// "A fault is an error and a line."
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Error {
    pub fault: Fault,
    pub line: usize,
}

impl Fault {
    fn at(self, line: usize) -> Error {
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
    fn name(&self) -> String {
        String::from_utf8(self.split().0.to_ascii_uppercase()).unwrap()
    }

    fn is_utf8(&self) -> bool {
        std::str::from_utf8(&self.octets).is_ok()
    }

    fn delimited(&self) -> bool {
        matches!(self.split().1.first(), Some(b';' | b':'))
    }

    fn well_formed(&self) -> bool {
        self.is_utf8() && !self.split().0.is_empty() && self.delimited()
    }

    fn bracket(&self) -> bool {
        matches!(self.name().as_str(), "BEGIN" | "END")
    }

    /// "A line that is not UTF-8 is never structure."
    fn structure(&self) -> bool {
        self.bracket() && self.is_utf8() && self.delimited()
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
struct Cut {
    /// Decoded and in capitals, or None for the default type of the property.
    kind: Option<String>,
    /// VALUE as it is written, decoded.
    written: Option<String>,
    tzid: Option<String>,
    range: Option<String>,
    value: String,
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
            "TZID" if allowed(&name).contains(&"DATE") => &mut out.tzid,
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
            if !allowed(&name).contains(&kind.as_str()) {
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
struct Node {
    name: String,
    parent: Option<usize>,
    /// Places of its BEGIN and END in the list of content lines.
    begin: usize,
    end: usize,
    /// The content lines directly in it, without BEGIN and END.
    direct: Vec<usize>,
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
fn nest(lines: &[Line]) -> (Vec<Node>, Option<(usize, Error)>) {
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
            if line.bracket() && line.is_utf8() && is_read(&nodes, inner) {
                let why = "a BEGIN or END without `:` in a component that is read";
                return (nodes, failed(Open(why)));
            }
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
        if inside_whole {
            let why = "an event directly in an event, both in a skipped component";
            return (nodes, failed(Open(why)));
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
struct Property {
    line: Line,
    name: String,
    /// "among the first 4,096 properties"
    counted: bool,
    /// An earlier line of the component has this name.
    again: bool,
}

fn properties(lines: &[Line], direct: &[usize]) -> Vec<Property> {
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
    fn at(&self, fault: Fault) -> Error {
        fault.at(self.line.number)
    }

    fn is(&self, names: &[&str]) -> bool {
        names.contains(&self.name.as_str())
    }

    /// Faults 1 and 2 of "Faults of one line", without the control character.
    fn unreadable(&self) -> Result<(), Fault> {
        if !self.counted {
            // Whether a BEGIN that is not UTF-8 counts as a property is not said.
            return Err(match self.line.bracket() {
                true => Open("a BEGIN or END that is not UTF-8, beyond 4,096 properties"),
                false => InputLimit,
            });
        }
        match self.line.well_formed() {
            true => Ok(()),
            false => Err(CONTENT_LINE),
        }
    }

    /// The other half of fault 2.
    fn controlled(&self) -> Result<(), Fault> {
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
    fn repeated(&self) -> Result<(), Fault> {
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
    /// Every content line between its BEGIN and its END.
    pub inside: Vec<Line>,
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
fn unescape_text(text: &str) -> String {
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

/// Every fault of one line that a UID can have, and its value.
fn uid(property: &Property) -> Result<String, Fault> {
    property.unreadable()?;
    property.controlled()?;
    property.repeated()?;
    let value = cut(&property.line)?.value;
    match value.is_empty() {
        true => Err(Invalid(Some("IcalUid"))),
        false => Ok(unescape_text(&value)),
    }
}

/// "The UID of a component is known if".
fn known_uid(properties: &[Property]) -> Option<String> {
    let mut lines = properties.iter().filter(|p| p.name == "UID");
    let only = lines.next()?;
    match lines.next() {
        Some(_) => None,
        None => uid(only).ok(),
    }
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
    // last place that was reached, so no two faults have one place, but for the END
    // of a calendar, where only VERSION can be missing.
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
            if !direct().iter().any(|p| p.name == "VERSION") {
                faults.push((node.end, Invalid(Some("IcalVersion")).at(begin)));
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
        let inside = &lines[node.begin + 1..node.end.min(lines.len())];
        let own: BTreeSet<usize> = node.direct.iter().map(|&p| lines[p].number).collect();
        let undecodable = inside
            .iter()
            .filter(|line| !line.is_utf8() && !own.contains(&line.number));
        row.components.push(Component {
            kind,
            line: begin,
            properties,
            undecodable: undecodable.map(|line| line.number).collect(),
            inside: inside.to_vec(),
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
struct When {
    basis: Basis,
    label: i64,
}

/// The table of faults of one value, in its order.
fn when(text: &str, tzid: Option<&str>, date: bool) -> Result<When, Fault> {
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

/// Several faults in one value, where no text says which comes first.
fn any_of(faults: Vec<Fault>, why: &'static str) -> Result<(), Fault> {
    let class = |fault: &Fault| match *fault {
        Invalid(_) => Invalid(None),
        Unsupported(_) => Unsupported(None),
        other => other,
    };
    match &faults[..] {
        [] => Ok(()),
        [only] => Err(*only),
        [first, rest @ ..] if rest.iter().all(|fault| fault == first) => Err(*first),
        [first, rest @ ..] if rest.iter().all(|fault| class(fault) == class(first)) => {
            Err(class(first))
        }
        _ => Err(Elsewhere(why)),
    }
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
    let start = when(start, tzid, false).map_err(unnamed);
    let end = match end.starts_with(['P', 'p', '+', '-']) {
        true => duration(end).map(|(length, _)| End::After(length)),
        false => when(end, tzid, false).map(End::At).map_err(unnamed),
    };
    match (start, end) {
        (Ok(start), Ok(end)) => Ok((start, end)),
        (start, end) => {
            let faults = start.err().into_iter().chain(end.err()).collect();
            any_of(faults, "two faults in one period")?;
            unreachable!("there is a fault")
        }
    }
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

/// The value of an RRULE, checked in part. The UNTIL is not compared with the start.
fn rule(value: &str, date: bool) -> Result<(Rule, Option<usize>, Option<When>), Fault> {
    let mut rule = Rule::new(Frequency::Yearly);
    let (mut count, mut until) = (None, None);
    let mut faults = Vec::new();
    let mut seen = BTreeSet::new();
    let days = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
    /// `1*DIGIT` from `low` to `high`, after a sign if one is allowed.
    fn number(text: &str, low: i64, high: i64, signed: bool) -> Option<i64> {
        let digits = match signed {
            true => text.strip_prefix(['+', '-']).unwrap_or(text),
            false => text,
        };
        if digits.is_empty() || !digits.bytes().all(|d| d.is_ascii_digit()) {
            return None;
        }
        let cap = |n: i64, d: u8| (n * 10 + i64::from(d - b'0')).min(i64::MAX / 100);
        let size = digits.bytes().fold(0, cap);
        let sign = if text.starts_with('-') { -1 } else { 1 };
        (low..=high).contains(&size).then_some(sign * size)
    }
    fn list(text: &str, low: i64, high: i64, signed: bool) -> Option<Vec<i64>> {
        let items = text.split(',').map(|item| number(item, low, high, signed));
        items.collect()
    }
    let narrow = |list: Vec<i64>| list.into_iter().map(|n| n as u32).collect::<Vec<_>>();
    let whole = |list: Vec<i64>| list.into_iter().map(|n| n as i32).collect::<Vec<_>>();
    for part in value.split(';') {
        let Some((name, value)) = part.split_once('=') else {
            faults.push(Invalid(None));
            continue;
        };
        let (name, value) = (name.to_ascii_uppercase(), value.to_ascii_uppercase());
        let value = value.as_str();
        let good = match name.as_str() {
            "FREQ" => {
                let all = [
                    ("SECONDLY", Frequency::Secondly),
                    ("MINUTELY", Frequency::Minutely),
                    ("HOURLY", Frequency::Hourly),
                    ("DAILY", Frequency::Daily),
                    ("WEEKLY", Frequency::Weekly),
                    ("MONTHLY", Frequency::Monthly),
                    ("YEARLY", Frequency::Yearly),
                ];
                let found = all.iter().find(|(name, _)| *name == value);
                found.map(|(_, freq)| {
                    rule.freq = *freq;
                })
            }
            "COUNT" => number(value, 1, 2_147_483_647, false).map(|n| count = Some(n as usize)),
            "INTERVAL" => number(value, 1, 2_147_483_647, false).map(|n| rule.interval = n as u32),
            "UNTIL" => match when(value, None, value.len() == 8) {
                Ok(bound) => {
                    until = Some(bound);
                    Some(())
                }
                Err(Invalid(_)) => None,
                Err(fault) => {
                    faults.push(fault);
                    Some(())
                }
            },
            "WKST" => {
                let found = days.iter().position(|day| *day == value);
                found.map(|day| rule.wkst = day as u32)
            }
            "BYDAY" => {
                let item = |item: &str| {
                    let split = item.len().checked_sub(2)?;
                    let (ordinal, day) = item.split_at_checked(split)?;
                    let day = days.iter().position(|name| *name == day)?;
                    let ordinal = match ordinal {
                        "" => 0,
                        ordinal => number(ordinal, 1, 53, true)?,
                    };
                    Some((ordinal as i32, day as u32))
                };
                let all: Option<Vec<_>> = value.split(',').map(item).collect();
                all.map(|all| rule.weekdays = all)
            }
            "BYMONTH" => list(value, 1, 12, false).map(|all| rule.months = narrow(all)),
            "BYMONTHDAY" => list(value, 1, 31, true).map(|all| rule.month_days = whole(all)),
            "BYYEARDAY" => list(value, 1, 366, true).map(|all| rule.year_days = whole(all)),
            "BYWEEKNO" => list(value, 1, 53, true).map(|all| rule.weeks = whole(all)),
            "BYHOUR" => list(value, 0, 23, false).map(|all| rule.hours = narrow(all)),
            "BYMINUTE" => list(value, 0, 59, false).map(|all| rule.minutes = narrow(all)),
            "BYSECOND" => list(value, 0, 60, false).map(|all| rule.seconds = narrow(all)),
            "BYSETPOS" => list(value, 1, 366, true).map(|all| rule.positions = whole(all)),
            _ => {
                faults.push(Elsewhere("an unknown part of RRULE"));
                Some(())
            }
        };
        if good.is_none() || !seen.insert(name) {
            faults.push(Invalid(None));
        }
    }
    let has = |name: &str| seen.contains(name);
    if !has("FREQ") || has("COUNT") && has("UNTIL") {
        faults.push(Invalid(None));
    }
    use Frequency::*;
    let clocks = ["BYHOUR", "BYMINUTE", "BYSECOND", "BYSETPOS"];
    let selectors: Vec<&String> = seen.iter().filter(|n| n.starts_with("BY")).collect();
    let beside = |n: &&String| *n != "BYSETPOS" && !(date && clocks.contains(&n.as_str()));
    let ordinal = rule.weekdays.iter().any(|day| day.0 != 0);
    let refused = date && matches!(rule.freq, Secondly | Minutely | Hourly)
        || has("BYWEEKNO") && rule.freq != Yearly
        || has("BYMONTHDAY") && rule.freq == Weekly
        || has("BYYEARDAY") && matches!(rule.freq, Daily | Weekly | Monthly)
        || ordinal && (!matches!(rule.freq, Monthly | Yearly) || has("BYWEEKNO"))
        || has("BYSETPOS") && !selectors.iter().any(beside);
    if refused {
        faults.push(Elsewhere("a combination of parts that RRULE cannot have"));
    }
    if date {
        // "For DATE, validate clock selectors and ignore them".
        (rule.hours, rule.minutes, rule.seconds) = (vec![], vec![], vec![]);
    } else if rule.seconds.contains(&60) {
        faults.push(Unsupported(None));
    }
    any_of(faults, "several faults in one RRULE")?;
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
    Ok((rule, count, until))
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

    // Each line in turn. A date is also kept with whether it is an RDATE or EXDATE.
    let mut before: Vec<(Basis, bool)> = Vec::new();
    let mut compare = |when: &When, listed: bool| {
        let loose = |(basis, listed): (&Basis, bool), other: &Basis| {
            listed && *basis == Basis::Utc && matches!(other, Basis::Zoned(_))
        };
        let agrees = |(basis, was_listed): &(Basis, bool)| {
            *basis == when.basis
                || loose((basis, *was_listed), &when.basis)
                || loose((&when.basis, listed), basis)
        };
        if !before.iter().all(agrees) {
            return Err(MIXED);
        }
        let seen = (when.basis.clone(), listed);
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
                let when = cut.when()?;
                compare(&when, false)?;
                let slot = match name.as_str() {
                    "DTSTART" => &mut start,
                    _ => &mut dtend,
                };
                if slot.replace(when).is_some() {
                    return Err(Invalid(None));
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
                    compare(&start, true)?;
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
                    compare(&when, true)?;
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
    if let (None, Some(text)) = (&start, rule_text) {
        if rule(text, true).err() != rule(text, false).err() {
            return Err(Elsewhere(
                "an RRULE whose fault needs the DTSTART that is missing",
            ));
        }
    }
    let rule = rule_text.map(|text| rule(text, date)).transpose()?;
    let start = start.ok_or(Invalid(Some("MissingStart")))?;
    if dtend.is_some() && length.is_some() {
        return Err(Invalid(None));
    }
    if date && length.is_some_and(|(_, timed)| timed) {
        return Err(Invalid(None));
    }
    let apart = !matches!(start.basis, Basis::Utc | Basis::Date);
    if !apart && dtend.as_ref().is_some_and(|end| end.label <= start.label) {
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
    let rule = rule.map(|parsed| bind(parsed, &start)).transpose()?;
    Ok(Fragment {
        lines,
        start,
        end,
        rule,
        additions,
        exclusions,
    })
}

/// For a zoned start `compile` finds it.
const EARLY: Fault = Elsewhere("UNTIL before DTSTART");

/// "last the present checks that bind the rule to its start".
fn bind(parsed: (Rule, Option<usize>, Option<When>), start: &When) -> Result<(Rule, Bound), Fault> {
    let (rule, count, until) = parsed;
    let mut faults = Vec::new();
    let bound = match (count, until) {
        (Some(count), _) => Bound::Count(count),
        (None, None) => Bound::None,
        (None, Some(until)) => {
            let wanted = match start.basis {
                Basis::Utc | Basis::Zoned(_) => Basis::Utc,
                Basis::Floating => Basis::Floating,
                Basis::Date => Basis::Date,
            };
            if until.basis != wanted {
                faults.push(Invalid(Some("UntilType")));
            } else if until.basis == start.basis && until.label < start.label {
                faults.push(EARLY);
            }
            Bound::Until(until.label)
        }
    };
    let first = civil(start.label);
    if rule.enumerate(first, first, 1) != Ok(vec![first]) {
        faults.push(Unsynchronized);
    }
    any_of(faults, "two faults of a rule with its start")?;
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
    /// Every instant that the policy selects for a label that is written.
    fn resolve(&self, when: &When) -> Result<Vec<i64>, Fault> {
        if when.basis == Basis::Utc {
            return Ok(vec![when.label]);
        }
        let hits = self.zone.resolve(when.label, self.policy);
        let hits = hits.map_err(|fault| match fault {
            duration_reference::Fault::MissingTime => MissingTime,
            _ => RepeatedTime,
        })?;
        match hits.iter().all(|t| (FIRST..=LAST).contains(t)) {
            true => Ok(hits),
            false => Err(OutOfRange),
        }
    }

    /// R of a label that is written: one instant, or the fault of an error policy.
    fn written(&self, when: &When) -> Result<i64, Fault> {
        self.resolve(when)?;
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

fn compile(fragment: Fragment, clock: &Clock) -> Result<Master, Fault> {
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
    if let Some((_, Bound::Until(until))) = fragment.rule {
        let first = clock.zone.one(fragment.start.label, clock.policy);
        if matches!(fragment.start.basis, Basis::Zoned(_)) && until < first {
            return Err(EARLY);
        }
    }
    let length = match &fragment.end {
        None if date => Length::new(1, 0),
        None => Length::default(),
        Some(End::After(length)) => *length,
        Some(End::At(end)) if date => Length::new((end.label - fragment.start.label) / DAY, 0),
        Some(End::At(end)) => span(&fragment.start, end, clock)?,
    };
    let mut lengths: BTreeMap<i64, Vec<Length>> = BTreeMap::new();
    let mut additions = BTreeSet::new();
    for ((start, end), instants) in fragment.additions.iter().zip(starts) {
        additions.extend(&instants);
        let length = match end {
            None => continue,
            Some(End::After(length)) => *length,
            Some(End::At(end)) => span(start, end, clock)?,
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

/// R(end) − R(start), with the end resolved first and then compared.
fn span(start: &When, end: &When, clock: &Clock) -> Result<Length, Fault> {
    let end = clock.written(end)?;
    let start = match start.basis {
        Basis::Utc => start.label,
        _ => clock.zone.one(start.label, clock.policy),
    };
    match end > start {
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
                    let zoned = matches!(start.basis, Basis::Utc | Basis::Zoned(_));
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
    sequence: i64,
    dtstamp: Option<i64>,
    /// Of a kept override that is not cancelled.
    start: i64,
    length: Option<Length>,
}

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
                end: end(o.start, o.length),
            });
        }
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
        match self.has(&["UID"]) {
            true => Ok(()),
            false => Err(Invalid(Some("IcalUid")).at(self.line)),
        }
    }

    fn line(&self, property: &Property) -> Result<(), Fault> {
        property.unreadable()?;
        match property.name.as_str() {
            "UID" => uid(property).map(|_| ()),
            "STATUS" => {
                property.controlled()?;
                property.repeated()?;
                cut(&property.line).map(|_| ())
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

    /// SEQUENCE, by "Overrides".
    fn sequence(&self) -> Result<i64, Error> {
        let mut sequence = 0;
        for property in self.named(&["SEQUENCE"]) {
            let read = || {
                let text = property.once(self.kind)?.value;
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
            sequence = read().map_err(|fault| property.at(fault))?;
        }
        Ok(sequence)
    }

    /// DTSTAMP. A missing one "comes before any other".
    fn dtstamp(&self) -> Result<Option<i64>, Error> {
        let mut dtstamp = None;
        for property in self.named(&["DTSTAMP"]) {
            let read = || {
                let text = property.once(self.kind)?.value;
                match text.ends_with(['Z', 'z']) {
                    true => when(&text, None, false),
                    false => Err(Unsupported(Some("ExpectedUtc"))),
                }
            };
            dtstamp = Some(read().map_err(|fault| property.at(fault))?.label);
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
            return Err(second.at(match second.controlled() {
                Err(_) => Open("a control character in a second RECURRENCE-ID"),
                Ok(()) => REPEATED,
            }));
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
        })
    }

    /// "Step 5 there", for one override that is kept and not cancelled.
    fn times(&self, o: &mut Override, bases: &mut Bases) -> Result<(), Error> {
        let whole = |fault: Fault| fault.at(self.line);
        let mut dtstart: Option<When> = None;
        let mut dtend: Option<When> = None;
        for (names, slot) in [(&["DTSTART"][..], 0), (&["DTEND", "DUE"][..], 1)] {
            for property in self.named(names) {
                let cut = property.once(self.kind);
                let when = cut.and_then(|cut| cut.when());
                let when = when.map_err(|fault| property.at(fault))?;
                if let (1, Some(start)) = (slot, &dtstart) {
                    let first = !bases.master && bases.zone.is_none();
                    match (&start.basis, &when.basis) {
                        (Basis::Utc, Basis::Zoned(_)) if first => {
                            let why = "no master, DTSTART in UTC and DTEND with the first TZID";
                            return Err(whole(Open(why)));
                        }
                        (start, end) if start != end => return Err(whole(MIXED)),
                        _ => {}
                    }
                }
                bases.admit(&when.basis).map_err(whole)?;
                match slot {
                    0 => dtstart = Some(when),
                    _ => dtend = Some(when),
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
            o.start = clock.written(dtstart).map_err(whole)?;
        }
        o.length = match (&dtend, length) {
            (Some(end), _) => {
                let instant = clock.written(end);
                let (from, to) = match (date, &dtstart) {
                    // "For a DATE the dates are the written ones".
                    (true, start) => {
                        if instant.is_err() {
                            let why = "a DATE DTEND of an override whose midnight has a fault";
                            return Err(whole(Open(why)));
                        }
                        (start.as_ref().unwrap_or(&o.written_key).label, end.label)
                    }
                    (false, _) => (o.start, instant.map_err(whole)?),
                };
                if to <= from {
                    return Err(whole(Invalid(None)));
                }
                Some(match date {
                    true => Length::new((to - from) / DAY, 0),
                    false => Length::new(0, to - from),
                })
            }
            (None, Some((length, _))) if too_long(length) => return Err(whole(OutOfRange)),
            (None, Some((length, _))) => Some(length),
            (None, None) if dtstart.is_some() => Some(Length::new(i64::from(date), 0)),
            (None, None) => None,
        };
        Ok(())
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
                let named = |line: &Written| {
                    line.length(line.cut.tzid.as_ref().map(|_| zone.name.as_str()))
                };
                if fragment.lines.iter().map(named).sum::<usize>() > MOST_FRAGMENT {
                    return Err(InputLimit);
                }
                let basis = fragment.start.basis.clone();
                let policy = context.policy;
                let clock = Clock { zone, policy };
                Ok((basis, compile(fragment, &clock)?, clock))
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
        // The place of the one that counts, for each key. Of equals it is the last.
        let mut counts: BTreeMap<i64, usize> = BTreeMap::new();
        for (place, o) in read.iter().enumerate() {
            let best = counts.entry(o.key).or_insert(place);
            let rank = |o: &Override| (o.sequence, o.dtstamp);
            if rank(o) >= rank(&read[*best]) {
                *best = place;
            }
        }
        let mut overrides = Vec::new();
        for (place, mut o) in read.into_iter().enumerate() {
            if counts[&o.key] != place {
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
