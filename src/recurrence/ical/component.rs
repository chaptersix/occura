//! Content lines to components, and components to rows.
//!
//! One pass over the lines with a stack of the open components. A fault of the
//! stream ends it. A fault of a row is kept with its component, and the row
//! gets the first one in the order of the profile when its object ends.
use super::lines::{decoded, key, Head, Lexer, Name, Parameters, Reads, Scanner, BEGIN, END};
use super::uids::{Probe, Uids};
use super::vtimezone::Definition;
use super::{Component, Error, Fault, Kind, Reason, Row, Stream};
use alloc::{string::String, vec::Vec};

const TEXT: usize = 16_777_216;
const NESTING: usize = 8;
const ROWS: usize = 65_536;
pub(super) const PROPERTIES: usize = 4_096;
pub(super) const FRAGMENT: usize = 65_536;

pub(super) const CONTENT: Error = Error::Invalid(Reason::ContentLine);
const STRUCTURE: Error = Error::Invalid(Reason::IcalStructure);
pub(super) const REPEATED: Error = Error::Invalid(Reason::IcalRepeated);
const NAMELESS: Error = Error::Invalid(Reason::IcalUid);

const VCALENDAR: u128 = key("VCALENDAR");
const VEVENT: u128 = key("VEVENT");
const VTODO: u128 = key("VTODO");
const VJOURNAL: u128 = key("VJOURNAL");
const VFREEBUSY: u128 = key("VFREEBUSY");
const VTIMEZONE: u128 = key("VTIMEZONE");

const VERSION: u128 = key("VERSION");
const CALSCALE: u128 = key("CALSCALE");
const METHOD: u128 = key("METHOD");
const UID: u128 = key("UID");
pub(super) const STATUS: u128 = key("STATUS");
pub(super) const SEQUENCE: u128 = key("SEQUENCE");
pub(super) const DTSTAMP: u128 = key("DTSTAMP");
pub(super) const RECURRENCE_ID: u128 = key("RECURRENCE-ID");
pub(super) const DTSTART: u128 = key("DTSTART");
pub(super) const DTEND: u128 = key("DTEND");
pub(super) const DUE: u128 = key("DUE");
pub(super) const DURATION: u128 = key("DURATION");
pub(super) const RRULE: u128 = key("RRULE");
pub(super) const RDATE: u128 = key("RDATE");
pub(super) const EXDATE: u128 = key("EXDATE");
pub(super) const EXRULE: u128 = key("EXRULE");

/// What a property of TEXT reads.
pub(super) const WORDS: Reads = Reads {
    types: &["TEXT"],
    ..Reads::NONE
};
/// What a property with one date reads.
pub(super) const DATES: Reads = Reads {
    tzid: true,
    types: &["DATE-TIME", "DATE"],
    ..Reads::NONE
};

/// The stream, or its fault, and the number of octets examined.
pub(super) fn read(input: &[u8]) -> (Result<Stream<'_>, Fault>, usize) {
    if input.len() > TEXT {
        return (Err(Fault::new(Error::InputLimit, 1)), 0);
    }
    let marked = input.strip_prefix(b"\xEF\xBB\xBF");
    let mut lexer = Lexer::new(marked.unwrap_or(input), 1);
    let mut reader = Reader {
        open: Vec::new(),
        skipped: 0,
        object: None,
        draft: None,
        definition: None,
        stream: Stream {
            methods: Vec::new(),
            definitions: Vec::new(),
            rows: Vec::new(),
        },
        // Those compared with the mark.
        examined: input.len().min(3),
    };
    let result = reader.all(&mut lexer);
    let examined = reader.examined.saturating_add(lexer.examined());
    (result.map(|()| reader.stream), examined)
}

struct Reader<'a> {
    open: Vec<Open>,
    /// How many of the innermost open components are skipped.
    skipped: usize,
    /// The open calendar object.
    object: Option<Object>,
    /// The open VEVENT, VTODO or VJOURNAL that is read.
    draft: Option<Draft<'a>>,
    /// The open VTIMEZONE directly in the object, with all input from it on.
    definition: Option<Definition<'a>>,
    stream: Stream<'a>,
    examined: usize,
}

struct Open {
    /// In capitals.
    name: Vec<u8>,
    line: usize,
}

struct Object {
    properties: usize,
    version: bool,
    scale: bool,
    method: Option<String>,
    /// Its first row.
    rows: usize,
    /// One tree for each [`Kind`].
    uids: [Uids; 3],
}

struct Draft<'a> {
    kind: Kind,
    component: Component<'a>,
    properties: usize,
    /// The value of its first STATUS line.
    status: Option<String>,
    /// Whether a line is named UID.
    named: bool,
    /// That of its first line without a fault, also if it is empty.
    uid: Option<Probe>,
    /// It is empty, or a line has a fault or another UID.
    unknown: bool,
    /// The first fault that counts only in a master, and that which counts only in
    /// an override. Which of the two the component is shows at its end.
    master: Option<Fault>,
    overriding: Option<Fault>,
}

/// A content line cut after its name.
pub(super) struct Cut<'l, 'a> {
    pub head: Head<'a>,
    pub name: Name,
    /// The octet after the name.
    stop: Option<u8>,
    /// The line, if it is well formed.
    pub text: Option<&'l str>,
    /// Behind that octet.
    pub scan: Scanner<'l>,
}

impl<'l, 'a> Cut<'l, 'a> {
    /// `valid` is the line if it is UTF-8.
    pub(super) fn new(head: Head<'a>, line: &'l [u8], valid: Option<&'l str>) -> Self {
        let mut scan = Scanner::new(line);
        let (name, stop) = scan.name();
        let formed = name.len > 0 && matches!(stop, Some(b';' | b':'));
        Self {
            head,
            name,
            stop,
            text: valid.filter(|_| formed),
            scan,
        }
    }
    /// [`BEGIN`] or [`END`], if the line is one of the structure.
    pub(super) fn structure(&self) -> Option<u128> {
        let key = self.name.key;
        (self.text.is_some() && matches!(key, BEGIN | END)).then_some(key)
    }
    /// The parameters and the value of a property that is read.
    pub(super) fn parameters(&mut self, reads: &Reads) -> Result<(Parameters<'l>, &'l str), Error> {
        let text = self.text.ok_or(CONTENT)?;
        let found = self.scan.parameters(self.stop, text, reads)?;
        let from = text.len().saturating_sub(self.scan.rest().len());
        Ok((found, text.get(from..).unwrap_or_default()))
    }
    /// The value alone.
    pub(super) fn value(&mut self, reads: &Reads) -> Result<&'l str, Error> {
        self.parameters(reads).map(|(_, value)| value)
    }
}

impl<'a> Reader<'a> {
    fn all(&mut self, lexer: &mut Lexer<'a>) -> Result<(), Fault> {
        while let Some(head) = lexer.advance() {
            let line = lexer.line();
            self.count(line.len());
            let valid = core::str::from_utf8(line).ok();
            let mut cut = Cut::new(head, line, valid);
            let number = cut.head.number;
            let result = self.line(&mut cut, valid.is_some(), lexer.rest());
            self.count(cut.scan.examined());
            result.map_err(|(error, line)| Fault::new(error, line.unwrap_or(number)))?;
        }
        match self.open.last() {
            Some(open) => Err(Fault::new(STRUCTURE, open.line)),
            None if self.stream.methods.is_empty() => Err(Fault::new(STRUCTURE, 1)),
            None => Ok(()),
        }
    }
    fn count(&mut self, octets: usize) {
        self.examined = self.examined.saturating_add(octets);
    }
    /// One content line. An error is a fault of the stream, in this line unless
    /// it names another. `rest` is the input after it.
    fn line(
        &mut self,
        cut: &mut Cut<'_, 'a>,
        valid: bool,
        rest: &'a [u8],
    ) -> Result<(), (Error, Option<usize>)> {
        if let Some(draft) = &mut self.draft {
            draft.component.text &= valid;
        }
        if let Some(key) = cut.structure() {
            if cut.stop != Some(b':') {
                return Err((STRUCTURE, None));
            }
            let value = cut.scan.rest();
            return match key {
                BEGIN => self.begin(value, &cut.head).map_err(here),
                _ => self.end(value, rest),
            };
        }
        let Some(object) = &mut self.object else {
            return Err((STRUCTURE, None));
        };
        match &mut self.draft {
            Some(draft) if self.skipped > 0 => {
                if !valid {
                    draft.fail(CONTENT, cut.head.number);
                }
                Ok(())
            }
            None if self.skipped > 0 => match valid {
                true => Ok(()),
                false => Err((CONTENT, None)),
            },
            Some(draft) => {
                draft.property(cut, &object.uids, &self.stream.rows);
                Ok(())
            }
            None => {
                let copied = object.property(cut).map_err(here)?;
                self.examined = self.examined.saturating_add(copied);
                Ok(())
            }
        }
    }
    fn begin(&mut self, value: &[u8], head: &Head<'a>) -> Result<(), Error> {
        let line = head.number;
        self.count(value.len());
        let mut short = Name::default();
        let mut name = Vec::new();
        for &octet in value {
            if !short.push(octet) {
                return Err(STRUCTURE);
            }
            name.push(octet.to_ascii_uppercase());
        }
        // A component that is read, and in which the line is directly.
        let inside = self.draft.is_some() && self.skipped == 0;
        let fits = match short.key {
            _ if name.is_empty() => false,
            VCALENDAR => self.open.is_empty(),
            VEVENT | VTODO | VJOURNAL | VFREEBUSY | VTIMEZONE => !inside,
            _ => true,
        };
        if !fits || (self.open.is_empty() && short.key != VCALENDAR) {
            return Err(STRUCTURE);
        }
        if self.open.len() >= NESTING {
            return Err(Error::InputLimit);
        }
        let kind = match short.key {
            VEVENT => Some(Kind::Event),
            VTODO => Some(Kind::Todo),
            VJOURNAL => Some(Kind::Journal),
            _ => None,
        };
        if self.open.is_empty() {
            self.object = Some(Object {
                properties: 0,
                version: false,
                scale: false,
                method: None,
                rows: self.stream.rows.len(),
                uids: Default::default(),
            });
        } else if let Some(kind) = kind.filter(|_| self.skipped == 0) {
            let component = Component {
                line,
                octets: head.from,
                text: true,
                overriding: false,
                dated: false,
                fragment: 0,
                fault: None,
            };
            self.draft = Some(Draft {
                kind,
                component,
                properties: 0,
                status: None,
                named: false,
                uid: None,
                unknown: false,
                master: None,
                overriding: None,
            });
        } else {
            if short.key == VTIMEZONE && self.skipped == 0 {
                self.definition = Some(Definition {
                    object: self.stream.methods.len(),
                    line,
                    octets: head.from,
                });
            }
            self.skipped = self.skipped.saturating_add(1);
        }
        self.open.push(Open { name, line });
        Ok(())
    }
    /// `rest` is the input after this END line.
    fn end(&mut self, value: &[u8], rest: &[u8]) -> Result<(), (Error, Option<usize>)> {
        let open = self.open.pop().ok_or((STRUCTURE, None))?;
        if open.name.len() == value.len() {
            self.count(value.len().saturating_mul(2));
        }
        if !open.name.eq_ignore_ascii_case(value) {
            return Err((STRUCTURE, None));
        }
        if self.skipped > 0 {
            self.skipped = self.skipped.saturating_sub(1);
            if self.skipped == 0 {
                if let Some(mut definition) = self.definition.take() {
                    definition.octets = before(definition.octets, rest);
                    self.stream.definitions.push(definition);
                }
            }
        } else if let Some(draft) = self.draft.take() {
            self.component(draft, rest)
                .map_err(|(error, line)| (error, Some(line)))?;
        } else if let Some(object) = self.object.take() {
            let method = object.method.is_some();
            for row in self.stream.rows.iter_mut().skip(object.rows) {
                row.fault = row.first_fault(method);
            }
            self.stream.methods.push(object.method);
        }
        Ok(())
    }
    /// Put a complete component into its row.
    fn component(&mut self, draft: Draft<'a>, rest: &[u8]) -> Result<(), (Error, usize)> {
        let Draft {
            kind,
            mut component,
            named,
            uid,
            unknown,
            master,
            overriding,
            ..
        } = draft;
        let line = component.line;
        component.octets = before(component.octets, rest);
        // One that is in every component and one of these are never in the same line.
        let own = if component.overriding {
            overriding
        } else {
            master
        };
        let faults = component.fault.take().into_iter().chain(own);
        component.fault = faults.min_by_key(|fault| fault.line);
        // A series without a UID stands alone, but an override belongs to one.
        if component.overriding && !named && component.fault.is_none() {
            component.fault = Some(Fault::new(NAMELESS, line));
        }
        let known = uid.filter(|_| !unknown);
        let rows = &mut self.stream.rows;
        let object = self.stream.methods.len();
        let mut uids = self
            .object
            .as_mut()
            .and_then(|object| object.uids.get_mut(kind as usize));
        if let (Some(probe), Some(uids)) = (&known, &uids) {
            if let Some(row) = uids.row(probe).and_then(|row| rows.get_mut(row)) {
                row.components.push(component);
                return Ok(());
            }
        }
        if rows.len() >= ROWS {
            return Err((Error::InputLimit, line));
        }
        if let (Some(probe), Some(uids)) = (&known, &mut uids) {
            uids.add(rows.as_slice(), probe, rows.len());
            // The octet where an edge is cut.
            self.examined = self.examined.saturating_add(1);
        }
        rows.push(Row {
            kind,
            uid: known.map(|probe| probe.uid),
            object,
            components: alloc::vec![component],
            fault: None,
        });
        Ok(())
    }
}

/// The octets of a component, from all input after its beginning and after its end.
fn before<'a>(from: &'a [u8], rest: &[u8]) -> &'a [u8] {
    let len = from.len().saturating_sub(rest.len());
    from.get(..len).unwrap_or_default()
}

fn here(error: Error) -> (Error, Option<usize>) {
    (error, None)
}

impl Object {
    /// A property directly in a VCALENDAR. The octets that were read again.
    fn property(&mut self, cut: &mut Cut<'_, '_>) -> Result<usize, Error> {
        self.properties = self.properties.saturating_add(1);
        if self.properties > PROPERTIES {
            return Err(Error::InputLimit);
        }
        if cut.text.is_none() {
            return Err(CONTENT);
        }
        let mut method = self.method.is_some();
        let before = match cut.name.key {
            VERSION => &mut self.version,
            CALSCALE => &mut self.scale,
            METHOD => &mut method,
            _ => return Ok(0),
        };
        if cut.head.control {
            return Err(CONTENT);
        }
        if *before {
            return Err(REPEATED);
        }
        *before = true;
        let value = cut.value(&WORDS)?;
        match cut.name.key {
            VERSION if value != "2.0" => Err(Error::Unsupported(Reason::IcalVersion)),
            CALSCALE if !value.eq_ignore_ascii_case("GREGORIAN") => {
                Err(Error::Unsupported(Reason::IcalScale))
            }
            METHOD => {
                self.method = Some(value.into());
                Ok(value.len())
            }
            _ => Ok(value.len()),
        }
    }
}

/// A property that is part of the fragment of a master.
pub(super) struct Timed {
    /// Its name there.
    pub name: &'static str,
    pub reads: Reads,
}

/// `None` for any other property.
pub(super) fn timed(key: u128) -> Option<Timed> {
    let dates = |name, types| {
        let reads = Reads { types, ..DATES };
        Some(Timed { name, reads })
    };
    let other = |name, types| {
        let reads = Reads {
            types,
            ..Reads::NONE
        };
        Some(Timed { name, reads })
    };
    match key {
        DTSTART => dates("DTSTART", DATES.types),
        DTEND | DUE => dates("DTEND", DATES.types),
        RDATE => dates("RDATE", &["DATE-TIME", "DATE", "PERIOD"]),
        EXDATE => dates("EXDATE", DATES.types),
        DURATION => other("DURATION", &["DURATION"]),
        RRULE => other("RRULE", &["RECUR"]),
        _ => None,
    }
}

/// Whether a component can have a property that is read.
pub(super) fn allowed(kind: Kind, key: u128) -> bool {
    match key {
        DTEND => kind == Kind::Event,
        DUE => kind == Kind::Todo,
        DURATION => kind != Kind::Journal,
        _ => true,
    }
}

/// Whether a STATUS line says so.
pub(super) fn cancelled(cut: &mut Cut<'_, '_>) -> Result<bool, Error> {
    let value = cut.value(&WORDS)?;
    Ok(value.eq_ignore_ascii_case("CANCELLED"))
}

impl Draft<'_> {
    /// Keep the first fault. The lines come in order.
    fn fail(&mut self, error: Error, line: usize) {
        let fault = &mut self.component.fault;
        fault.get_or_insert_with(|| Fault::new(error, line));
    }
    fn property(&mut self, cut: &mut Cut<'_, '_>, uids: &[Uids; 3], rows: &[Row<'_>]) {
        let line = cut.head.number;
        self.properties = self.properties.saturating_add(1);
        // A faulty line names its property too.
        match cut.name.key {
            UID => self.named = true,
            RECURRENCE_ID => self.component.overriding = true,
            DTSTART | RRULE | RDATE | EXDATE | EXRULE => self.component.dated = true,
            _ => {}
        }
        let over = self.properties > PROPERTIES;
        if over || cut.text.is_none() {
            self.unknown |= cut.name.key == UID;
            return self.fail(if over { Error::InputLimit } else { CONTENT }, line);
        }
        let result = match cut.name.key {
            UID => {
                let result = self.uid(cut, uids, rows);
                self.unknown |= result.is_err();
                result
            }
            STATUS => self.status(cut),
            // The fragment has `EXRULE:` and a line end in its place.
            EXRULE => {
                self.add(8);
                Ok(())
            }
            key => {
                if let Some(timed) = timed(key).filter(|_| self.master.is_none()) {
                    let result = self.timed(cut, &timed);
                    self.master = result.err().map(|error| Fault::new(error, line));
                }
                Ok(())
            }
        };
        if let Err(error) = result {
            self.fail(error, line);
        }
    }
    fn uid(
        &mut self,
        cut: &mut Cut<'_, '_>,
        uids: &[Uids; 3],
        rows: &[Row<'_>],
    ) -> Result<(), Error> {
        if cut.head.control {
            return Err(CONTENT);
        }
        let value = cut.value(&WORDS)?;
        let line = cut.head.number;
        if value.is_empty() {
            self.unknown = true;
            self.overriding
                .get_or_insert_with(|| Fault::new(NAMELESS, line));
        }
        if let Some(first) = &self.uid {
            // Each is read once more to compare them.
            cut.scan.reread(value.len().saturating_mul(2));
            if !decoded(value).eq(first.uid.chars()) {
                if !value.is_empty() {
                    return Err(REPEATED);
                }
                self.unknown = true;
                self.master
                    .get_or_insert_with(|| Fault::new(REPEATED, line));
            }
            return Ok(());
        }
        let probe = uids
            .get(self.kind as usize)
            .map(|uids| uids.probe(rows, value));
        cut.scan
            .reread(probe.as_ref().map_or(0, |probe| probe.examined));
        self.uid = probe;
        Ok(())
    }
    fn status(&mut self, cut: &mut Cut<'_, '_>) -> Result<(), Error> {
        if cut.head.control {
            return Err(CONTENT);
        }
        let value = cut.value(&WORDS)?;
        cut.scan.reread(value.len());
        match &self.status {
            None => self.status = Some(value.into()),
            // Values of two lengths are not compared.
            Some(first) if !first.eq_ignore_ascii_case(value) => return Err(REPEATED),
            Some(_) => {}
        }
        Ok(())
    }
    /// The faults of one line of a master, and its part of the fragment:
    /// `name[;VALUE=v][;TZID="z"]:value` and a line end.
    fn timed(&mut self, cut: &mut Cut<'_, '_>, timed: &Timed) -> Result<(), Error> {
        if cut.head.control {
            return Err(CONTENT);
        }
        if !allowed(self.kind, cut.name.key) {
            return Err(Error::Invalid(Reason::Property));
        }
        let (found, value) = cut.parameters(&timed.reads)?;
        self.add(timed.name.len());
        // The parameters of a DURATION or an RRULE are left out.
        if timed.reads.tzid {
            if let Some(kind) = &found.value {
                self.add(";VALUE=".len());
                self.add(kind.len());
            }
            if let Some(tzid) = &found.tzid {
                self.add(";TZID=\"\"".len());
                self.add(tzid.len());
            }
        }
        self.add(value.len());
        self.add(":\n".len());
        Ok(())
    }
    fn add(&mut self, octets: usize) {
        let fragment = &mut self.component.fragment;
        *fragment = fragment.saturating_add(octets);
    }
}

impl Row<'_> {
    /// Whether it has a master, and that one is undated. `method`: its object
    /// has one.
    pub(super) fn undated(&self, method: bool) -> bool {
        let mut components = self.components.iter();
        let master = components.find(|component| !component.overriding);
        let other = method || self.kind != Kind::Event;
        other && master.is_some_and(|master| !master.dated)
    }
    /// The first fault of steps 1 and 2 of the profile, and of step 3 the size
    /// of the fragment, which is the first there. `method`: its object has one.
    fn first_fault(&self, method: bool) -> Option<Fault> {
        let faults = self.components.iter();
        if let Some(fault) = faults.clone().find_map(|c| c.fault.clone()) {
            return Some(fault);
        }
        let mut masters = faults.filter(|component| !component.overriding);
        let master = masters.next()?;
        if let Some(second) = masters.next() {
            let error = Error::Invalid(Reason::IcalMaster);
            return Some(Fault::new(error, second.line));
        }
        let over = !self.undated(method) && master.fragment > FRAGMENT;
        over.then(|| Fault::new(Error::InputLimit, master.line))
    }
}
