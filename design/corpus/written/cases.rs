//! The expected answer to each calendar file of this directory.
//!
//! Each was derived by hand from `docs/icalendar.md`, the profiles that it names
//! and the offsets below. No reader, model or library evaluated a file. `why`
//! holds the derivation. Never paste what a program printed. If a program and
//! this table differ, report both and the profile's sentence, and change neither.
//!
//! The file of a case is `<name>.ics`. A file too large to store is described by
//! its [`Part`]s. The files are octets: `.gitattributes` keeps Git from changing
//! their line ends, `.editorconfig` asks the same of editors, and `octets.txt`
//! has the length and the FNV-1a hash of each. `design/ical_table.rs` checks
//! that, and the form of this table. It evaluates nothing.
//!
//! Offsets used: Asia/Tokyo and Asia/Seoul +09:00. Europe/Paris +01:00, and
//! +02:00 from 2025-03-30 01:00Z, so 02:00 to 03:00 is missing on that day. It is
//! +01:00 again from 2025-10-26 01:00Z, so 02:00 to 03:00 is there twice on that day.
//! Africa/Cairo +02:00, and +03:00 from 2025-04-24 22:00Z, so 00:00 to 01:00 is
//! missing on April 25.
//! January 14, 2025 is a Tuesday.
//!
//! Most files are one of these with a change:
//!
//! * [`ONE`]: an event from January 14 08:30Z for 45 minutes. BEGIN:VEVENT is
//!   line 4 and END:VCALENDAR line 10.
//! * [`WEEKS`]: weekly on January 14, 21 and 28, 17:30 to 18:15 in Tokyo.
//!   END:VCALENDAR is line 11.
//! * [`MOVED`]: the same with an override on lines 11 to 17. Its key is January
//!   21 17:30, and it takes place on January 22 from 10:00 to 11:30.

/// A class of error, with the name of its reason in the profile. The name is
/// empty where the profile gives the class alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    Invalid(&'static str),
    Unsupported(&'static str),
    InputLimit,
    MissingZone,
    MissingTime,
    OutOfRange,
    Unsynchronized,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Event,
    Todo,
    Journal,
}

/// Key, start and end of one item, each `YYYYMMDDTHHMMSSZ`.
pub type Item = (&'static str, &'static str, &'static str);

/// A fault: the error, its line, and the first characters of that content line.
/// The last is no part of the answer. It guards the line number.
pub type Place = (Fault, usize, &'static str);

#[derive(Clone, Copy, Debug)]
pub enum Gives {
    /// The items that meet the window, in the order (start, key).
    Items(&'static [Item]),
    /// No items, and a query for starts answers `KnownEmpty`.
    KnownEmpty,
    Fails(Place),
}

#[derive(Clone, Copy, Debug)]
pub struct Row {
    /// The place of the VCALENDAR in the stream, from 1.
    pub object: usize,
    pub kind: Kind,
    /// Decoded. `None` if the UID is not known.
    pub uid: Option<&'static str>,
    pub method: Option<&'static str>,
    pub line: usize,
    pub gives: Gives,
}

#[derive(Clone, Copy, Debug)]
pub enum Expect {
    Rows(&'static [Row]),
    /// `count` rows in object 1 before `then`: a VEVENT without a UID begins on
    /// line `first` and on every second line after it. It has no DTSTART either, so
    /// each is `Invalid(MissingStart)` on its own line.
    WithoutUid {
        count: usize,
        first: usize,
        then: &'static [Row],
    },
    Stream(Place),
}

/// What the resolver answers for a name.
#[derive(Clone, Copy, Debug)]
pub enum Answer {
    /// The zone of this IANA name.
    Zone(&'static str),
    Fails(Fault),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    /// The offset before the gap, the rule of §3.3.5.
    Default,
    Skip,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlap {
    /// The first of the two instants, the rule of §3.3.5.
    Default,
    Later,
    Both,
}

/// What the caller gives beside the octets.
#[derive(Clone, Copy, Debug)]
pub struct Setting {
    /// Names that the resolver answers besides those of the bundled IANA data.
    pub names: &'static [(&'static str, Answer)],
    pub projection: Option<&'static str>,
    pub gap: Gap,
    pub overlap: Overlap,
    /// The window of the overlap query for the items: from, and up to.
    pub window: (&'static str, &'static str),
}

/// The text of a file that is not stored.
#[derive(Clone, Copy, Debug)]
pub enum Part {
    Once(&'static str),
    Times(usize, &'static str),
    /// So many octets FF.
    Ff(usize),
}

#[derive(Clone, Copy, Debug)]
pub enum Source {
    /// `<name>.ics`.
    Stored,
    /// These parts and so many octets in all, counted by hand.
    Described(&'static [Part], usize),
}

#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub name: &'static str,
    pub source: Source,
    pub setting: Setting,
    /// The rows of the table "Choices" that the case tests.
    pub choices: &'static [u8],
    /// Words from each rule that the case tests. They are in one table row, list
    /// item or paragraph of `docs/icalendar.md`, or of "The faults of a rule" in
    /// `docs/rfc5545.md`.
    pub rules: &'static [&'static str],
    pub expect: Expect,
    /// The derivation.
    pub why: &'static str,
    /// For a Choice, what its alternative would answer.
    pub otherwise: &'static str,
}

use Expect::{Rows, Stream, WithoutUid};
use Fault::*;
use Gives::{Fails, Items, KnownEmpty};
use Part::*;
use Source::Described;

/// The window that holds every item. No item here starts in the last second.
pub const WHOLE: (&str, &str) = ("00010101T000000Z", "99991231T235959Z");

/// The bundled IANA names, the default policy, no projection zone, all items.
pub const IANA: Setting = Setting {
    names: &[],
    projection: None,
    gap: Gap::Default,
    overlap: Overlap::Default,
    window: WHOLE,
};
const IN_TOKYO: Setting = Setting {
    projection: Some("Asia/Tokyo"),
    ..IANA
};
const CAIRO_GAP_ERROR: Setting = Setting {
    projection: Some("Africa/Cairo"),
    gap: Gap::Error,
    ..IANA
};
const GAP_SKIP: Setting = Setting {
    gap: Gap::Skip,
    ..IANA
};
const GAP_ERROR: Setting = Setting {
    gap: Gap::Error,
    ..IANA
};
const OVERLAP_LATER: Setting = Setting {
    overlap: Overlap::Later,
    ..IANA
};
const OVERLAP_BOTH: Setting = Setting {
    overlap: Overlap::Both,
    ..IANA
};
const fn named(names: &'static [(&'static str, Answer)]) -> Setting {
    Setting { names, ..IANA }
}
const fn during(from: &'static str, to: &'static str) -> Setting {
    Setting {
        window: (from, to),
        ..IANA
    }
}
const TOKYO: Answer = Answer::Zone("Asia/Tokyo");

const fn row(kind: Kind, line: usize, uid: &'static str, gives: Gives) -> Row {
    Row {
        object: 1,
        kind,
        uid: if uid.is_empty() { None } else { Some(uid) },
        method: None,
        line,
        gives,
    }
}
const fn event(line: usize, uid: &'static str, gives: Gives) -> Row {
    row(Kind::Event, line, uid, gives)
}
const fn todo(line: usize, gives: Gives) -> Row {
    row(Kind::Todo, line, W1, gives)
}
const fn journal(line: usize, gives: Gives) -> Row {
    row(Kind::Journal, line, W1, gives)
}
impl Row {
    const fn of(self, object: usize) -> Row {
        Row { object, ..self }
    }
    const fn method(self, method: &'static str) -> Row {
        Row {
            method: Some(method),
            ..self
        }
    }
}
const fn fails(fault: Fault, line: usize, at: &'static str) -> Gives {
    Fails((fault, line, at))
}

const W1: &str = "w1@example.com";
const W2: &str = "w2@example.com";
const W3: &str = "w3@example.com";
const BEGIN: &str = "BEGIN:VEVENT";

const FIRST: Item = ("20250114T083000Z", "20250114T083000Z", "20250114T091500Z");
const SECOND: Item = ("20250121T083000Z", "20250121T083000Z", "20250121T091500Z");
const THIRD: Item = ("20250128T083000Z", "20250128T083000Z", "20250128T091500Z");
/// January 21 17:30 in Tokyo, moved to January 22 10:00 to 11:30.
const CHANGED: Item = ("20250121T083000Z", "20250122T010000Z", "20250122T023000Z");
const ONE: Gives = Items(&[FIRST]);
const WEEKS: Gives = Items(&[FIRST, SECOND, THIRD]);
const MOVED: Gives = Items(&[FIRST, CHANGED, THIRD]);
const WITHOUT_SECOND: Gives = Items(&[FIRST, THIRD]);
const ALONE: Gives = Items(&[CHANGED]);
/// The range of January 21 takes the instance of January 28 along.
const RANGE: Gives = Items(&[
    FIRST,
    CHANGED,
    ("20250128T083000Z", "20250129T010000Z", "20250129T023000Z"),
]);
/// The instance of January 21 at 08:00Z on January 23, for five minutes.
const LAST: Gives = Items(&[
    FIRST,
    ("20250121T083000Z", "20250123T080000Z", "20250123T080500Z"),
    THIRD,
]);
/// Starts with [`FIRST`] and has no length.
const POINT: Gives = Items(&[("20250114T083000Z", "20250114T083000Z", "20250114T083000Z")]);
/// January 14 as a day in Tokyo.
const DAY: Gives = Items(&[("20250113T150000Z", "20250113T150000Z", "20250114T150000Z")]);
/// The unrelated event beside another one.
const OTHER: Gives = Items(&[("20250205T110000Z", "20250205T110000Z", "20250205T111000Z")]);

const STRUCTURE: Fault = Invalid("IcalStructure");
const LINE: Fault = Invalid("ContentLine");
const PARAMETER: Fault = Invalid("Parameter");
const QUOTES: Fault = Invalid("ParameterQuotes");
const TWICE: Fault = Invalid("DuplicateParameter");
const EMPTY: Fault = Invalid("EmptyParameter");
const VALUE_TYPE: Fault = Unsupported("ValueType");
const REFUSED: Fault = Invalid("Property");
const PROPERTY: Fault = Unsupported("Property");
const REPEATED: Fault = Invalid("IcalRepeated");
const SEQUENCE: Fault = Invalid("IcalSequence");
const FORM: Fault = Invalid("DateTimeSyntax");
const NO_DATE: Fault = Invalid("DateOrTime");
const LEAP: Fault = Unsupported("LeapSecond");
const NOT_UTC: Fault = Unsupported("ExpectedUtc");
const BOTH: Fault = Invalid("DateParameters");
const BASES: Fault = Unsupported("MixedTimeBases");
const NO_START: Fault = Invalid("MissingStart");
const NO_UID: Fault = Invalid("IcalUid");
const MASTERS: Fault = Invalid("IcalMaster");
const OTHER_VERSION: Fault = Unsupported("IcalVersion");
/// The profile names the class and no reason.
const INVALID: Fault = Invalid("");

/// `otherwise` of a case that does not tell a Choice from its alternative.
pub const THE_SAME: &str = "The same.";

macro_rules! cases {
    ($($name:literal, $setting:expr, $choices:expr, $rules:expr $(, $source:expr)? => $expect:expr, $why:expr, $otherwise:expr;)*) => {
        &[$(Case {
            name: $name,
            source: { let _source = Source::Stored; $(let _source = $source;)? _source },
            setting: $setting,
            choices: &$choices,
            rules: &$rules,
            expect: $expect,
            why: $why,
            otherwise: $otherwise,
        }),*]
    };
}

/// What a caller reads of one component: the case, the BEGIN line, and each
/// content line with its number. `None` if the component gives no lines.
pub type Read = (
    &'static str,
    usize,
    Option<&'static [(usize, &'static str)]>,
);

pub static READ: &[Read] = &[
    // Line 6 is a fold, line 11 is empty and line 16 is a fold inside a character.
    (
        "lines-that-a-caller-reads",
        4,
        Some(&[
            (4, "BEGIN:VEVENT"),
            (5, "UID:w1@example.com"),
            (7, "DTSTAMP:20250102T090000Z"),
            (8, "DTSTART:20250114T083000Z"),
            (9, "DURATION:PT45M"),
            (10, "X-NOTE;X-A=\"1;2\":one\\, two^n"),
            (12, "begin:valarm"),
            (13, "Room 4"),
            (14, "END:VALARM"),
            (15, "SUMMARY:Caf\u{e9}"),
            (17, "end:vevent"),
        ]),
    ),
    // The master beside the override that gives none.
    (
        "component-that-gives-no-lines",
        4,
        Some(&[
            (4, "BEGIN:VEVENT"),
            (5, "UID:w1@example.com"),
            (6, "DTSTAMP:20250102T090000Z"),
            (7, "DTSTART;TZID=Asia/Tokyo:20250114T173000"),
            (8, "DTEND;TZID=Asia/Tokyo:20250114T181500"),
            (9, "RRULE:FREQ=WEEKLY;COUNT=3"),
            (10, "END:VEVENT"),
        ]),
    ),
    ("component-that-gives-no-lines", 11, None),
    // A malformed line is a fault of the row and is given all the same.
    (
        "malformed-line-before-the-missing-uid",
        4,
        Some(&[
            (4, "BEGIN:VEVENT"),
            (5, "DTSTAMP:20250102T090000Z"),
            (6, "DTSTART:20250114T083000Z"),
            (7, "DURATION:PT45M"),
            (8, "Room 4"),
            (9, "END:VEVENT"),
        ]),
    ),
];

pub static ALL: &[&[Case]] = &[
    LINES, PARAMETERS, COMPONENTS, OBJECTS, GROUPS, VALUES, ZONES, ORDER, RULES, LIMITS, COMMON,
];

const LINES: &[Case] = cases! {
    // Octets, line ends and folds.
    "bare-lf", IANA, [3], ["The stream is cut into **physical lines**"]
        => Rows(&[event(4, W1, WEEKS)]),
        "Every line ends with LF alone, and a line is cut after each LF.", "A stream fault, since no line ends with CRLF.";
    "cr-alone-ends-no-line", IANA, [], ["The stream is cut into **physical lines**", "its value must be a name of one or more letters"]
        => Stream((STRUCTURE, 1, "BEGIN:VCALENDAR\rVERSION")),
        "There is no LF, so the stream is one line. Its name is BEGIN and its value is all the rest. That has CR and `:` in it and is no name.", "";
    "cr-before-the-line-end", IANA, [], ["The stream is cut into **physical lines**", "On a property that is read, a control character"]
        => Rows(&[event(4, "", fails(LINE, 5, "UID:w1@"))]),
        "The line ends with CR CR LF. Only the second CR is part of the line end. The first is 0D in a UID line, a control character. A UID with a fault is not known.", "";
    "cr-in-a-skipped-property", IANA, [], ["The stream is cut into **physical lines**", "The first two also hold for a property that is skipped"]
        => Rows(&[event(4, W1, ONE)]),
        "The CR inside COMMENT is a control character and ends no line. COMMENT is skipped, so it is no fault.", "";
    "cr-at-the-end-of-the-stream", IANA, [], ["The stream is cut into **physical lines**", "its value must be a name of one or more letters"]
        => Stream((STRUCTURE, 10, "END:VCALENDAR\r")),
        "The last line is a line without LF. Its CR is in front of no LF and stays in the value, which is then no name.", "";
    "last-line-without-end", IANA, [4], ["The stream is cut into **physical lines**"]
        => Rows(&[event(4, W1, ONE)]),
        "END:VCALENDAR has no line end and is a line.", "A stream fault.";
    "byte-order-mark", IANA, [5], ["If the stream begins with EF BB BF"]
        => Rows(&[event(4, W1, ONE)]),
        "The three octets are ignored, and line 1 is BEGIN:VCALENDAR.", "`Invalid(IcalStructure)` on line 1.";
    "byte-order-mark-twice", IANA, [], ["If the stream begins with EF BB BF"]
        => Stream((STRUCTURE, 1, "\u{feff}BEGIN:VCALENDAR")),
        "Only the first one is ignored. Line 1 then begins with U+FEFF and is not BEGIN:VCALENDAR.", "";
    "byte-order-mark-alone", IANA, [], ["If the stream begins with EF BB BF", "| No object at all |"]
        => Stream((STRUCTURE, 1, "")),
        "Nothing is left after the mark, so there is no object.", "";
    "byte-order-mark-and-blank", IANA, [], ["A physical line that begins with SPACE or HTAB, other than the first"]
        => Stream((STRUCTURE, 1, " BEGIN:VCALENDAR")),
        "The mark is ignored first. The first line begins with SPACE and has none before it to continue, so the SPACE stays.", "";
    "byte-order-mark-of-a-second-file", IANA, [], ["If the stream begins with EF BB BF", "| Outside every object |"]
        => Stream((STRUCTURE, 11, "\u{feff}BEGIN:VCALENDAR")),
        "Two files were joined. The mark of the second is not at the start of the stream, so line 11 is not BEGIN:VCALENDAR.", "";
    "byte-order-mark-in-an-event", IANA, [], ["the name has at least one character"]
        => Rows(&[event(4, W1, fails(LINE, 7, "\u{feff}DTSTART"))]),
        "U+FEFF is no letter, digit or `-`, so the name of line 7 is empty.", "";
    "fold-inside-a-character", IANA, [1], ["The input is a sequence of octets.", "| Folding |", "`NON-US-ASCII`"]
        => Rows(&[event(4, "Z\u{fc}rich@example.com", ONE)]),
        "Line 5 ends with C3 and line 6 is SPACE BC and the rest. Joined they are C3 BC, U+00FC. The UID takes two lines, but the event still begins on line 4.",
        "The file is not UTF-8 before it is unfolded and cannot be given to the reader.";
    "folds-everywhere", IANA, [], ["A physical line that begins with SPACE or HTAB, other than the first", "| Folding |"]
        => Rows(&[event(4, W1, WEEKS)]),
        "Joined, lines 7 to 11 are DTSTART;TZID=Asia/Tokyo:20250114T173000. The folds are in the name, in TZID, in the zone and in the time.", "";
    "fold-removes-one-blank", IANA, [33], ["A physical line that begins with SPACE or HTAB, other than the first", "**The master**, unless it is undated", "The faults of a master are those of this text"]
        => Rows(&[event(4, W1, fails(FORM, 4, BEGIN))]),
        "One of two blanks is removed. The value is `20250114 T173000`, no date-time. A fault in a value of a master is one of its fragment and names line 4.", "`Invalid(DateTimeSyntax)` for line 7, where the value stands.";
    "fold-of-a-begin-line", IANA, [], ["A physical line that begins with SPACE or HTAB, other than the first", "`BEGIN:X` opens the component X"]
        => Rows(&[event(5, W1, ONE)]),
        "BEG and IN:VCALENDAR are one line, and so are END: and VEVENT. One line more stands before the event.", "";
    "fold-after-the-last-line", IANA, [], ["A content line of no octets is skipped", "A physical line that begins with SPACE or HTAB, other than the first"]
        => Rows(&[event(4, W1, ONE)]),
        "Line 11 is one SPACE. It is a fold that adds nothing to END:VCALENDAR.", "";
    "text-folded-to-the-last-line", IANA, [], ["`BEGIN:X` opens the component X"]
        => Stream((STRUCTURE, 10, "END:VCALENDARX")),
        "Line 11 is SPACE X, so line 10 is END:VCALENDARX. The open component is VCALENDAR.", "";
    "line-number-after-folds", IANA, [], ["The **number** of a content line"]
        => Rows(&[event(4, W1, fails(LINE, 11, "Room 4upstairs"))]),
        "COMMENT takes lines 9 and 10. The malformed line begins on 11 and continues on 12.", "";
    "fold-after-an-empty-line", IANA, [], ["The **number** of a content line", "This is one pass from the start"]
        => Rows(&[event(4, W1, fails(LINE, 9, "Room 4"))]),
        "Line 9 is empty and line 10 is SPACE and `Room 4`. The fold continues line 9, whose content is then `Room 4`: malformed, and no longer empty. It begins on line 9.", "";
    "fold-after-an-empty-first-line", IANA, [], ["This is one pass from the start"]
        => Rows(&[event(5, W1, ONE)]),
        "Line 1 is empty. Line 2 begins with SPACE and is not the first, so it continues line 1, which becomes BEGIN:VCALENDAR.", "";
    "empty-lines", IANA, [6], ["A content line of no octets is skipped"]
        => Rows(&[event(5, W1, ONE)]),
        "One empty line stands before the object, two in the event and two after the object. All are skipped, outside the object too.", "`Invalid`, and already on line 1.";
    "empty-stream", IANA, [], ["| No object at all |"]
        => Stream((STRUCTURE, 1, "")),
        "No octets hold no object. The profile gives line 1.", "";
    "only-empty-lines", IANA, [], ["| No object at all |", "A content line of no octets is skipped"]
        => Stream((STRUCTURE, 1, "")),
        "Three empty lines are skipped, and no object is left.", "";

    // Names and encoding.
    "names-in-any-case", IANA, [], ["Names are compared without regard to ASCII case", "| `contentline`, `name`", "`BEGIN:X` opens the component X"]
        => Rows(&[event(4, W1, WEEKS)]),
        "Names of properties, parameters and components are compared without case, and so is the value of BEGIN and END.", "";
    "prose-in-an-event", IANA, [8], ["the character after the name is", "| Directly in a VCALENDAR, VEVENT, VTODO or VJOURNAL |"]
        => Rows(&[event(4, W1, fails(LINE, 9, "Bring a laptop"))]),
        "The name is `Bring`, and a blank follows it.", "The line is skipped, and the event is as without it.";
    "line-without-a-name", IANA, [], ["the name has at least one character"]
        => Rows(&[event(4, W1, fails(LINE, 9, ";X-A=1:b"))]),
        "The line begins with `;`, so its name is empty.", "";
    "name-with-an-underscore", IANA, [], ["the character after the name is"]
        => Rows(&[event(4, W1, fails(LINE, 9, "X_ROOM"))]),
        "The longest prefix of letters, digits and `-` is X, and `_` follows it.", "";
    "name-alone", IANA, [], ["the character after the name is"]
        => Rows(&[event(4, W1, fails(LINE, 9, "COMMENT"))]),
        "Nothing follows the name.", "";
    "not-utf-8", IANA, [2], ["the whole line is UTF-8", "| Character set |"]
        => Rows(&[event(4, W1, fails(LINE, 9, "COMMENT:caf"))]),
        "E9 begins a sequence of three octets and stands alone. COMMENT is skipped, but every line must be UTF-8.", "No rows.";
    "surrogate-in-utf-8", IANA, [], ["the whole line is UTF-8"]
        => Rows(&[event(4, W1, fails(LINE, 9, "COMMENT:"))]),
        "ED A0 80 would be U+D800. RFC 3629 §3 excludes the surrogates from UTF-8.", "";
    "character-cut-by-a-line-end", IANA, [], ["the whole line is UTF-8", "The first fault in these steps"]
        => Rows(&[event(4, W1, fails(LINE, 9, "COMMENT:Z"))]),
        "Line 10 begins with BC and not with a blank, so nothing is joined. Line 9 ends inside a sequence and is the first of two faulty lines.", "";
    "not-utf-8-in-the-uid", IANA, [], ["The UID of a component is **known**", "the whole line is UTF-8"]
        => Rows(&[event(4, "", fails(LINE, 5, "UID:w"))]),
        "The UID line has a fault, so the UID is not known. The fault of the line comes before the missing UID.", "";
    "not-utf-8-on-an-end-line", IANA, [], ["A line that is not UTF-8 is never structure"]
        => Rows(&[event(4, W1, fails(LINE, 9, "END:VEVENT"))]),
        "Line 9 is END:VEVENT and FF. It is not UTF-8 and so closes nothing. Line 10 closes the event. Line 9 is a malformed line in it.", "";
    "not-utf-8-in-an-alarm", IANA, [41], ["a line that is not UTF-8 in a component skipped inside it", "| In a skipped component, at any depth |", "Every line inside an object is checked as UTF-8"]
        => Rows(&[event(4, W1, fails(LINE, 10, "DESCRIPTION:"))]),
        "The alarm is skipped, but its line 10 has the octet FF. The alarm is in an event that is read, so the row fails.", "The alarm is ignored with its line, and the event is as without it.";
    "not-utf-8-in-a-zone-definition", IANA, [], ["| A line that is not UTF-8 in a skipped component outside", "Every line inside an object is checked as UTF-8"]
        => Stream((LINE, 5, "TZID:Z")),
        "FC is no UTF-8. The VTIMEZONE is directly in the object, where no row could carry the fault.", "";
    "not-utf-8-after-the-object", IANA, [], ["| Outside every object |"]
        => Stream((STRUCTURE, 11, "X-A:")),
        "Outside an object anything but BEGIN:VCALENDAR is `IcalStructure`, whatever its encoding.", "";

    // Control characters.
    "nul-in-a-uid", IANA, [], ["On a property that is read, a control character"]
        => Rows(&[event(4, "", fails(LINE, 5, "UID:w\0"))]),
        "00 is the first of the control characters. The UID is not known.", "";
    "tab-in-a-uid", IANA, [], ["On a property that is read, a control character"]
        => Rows(&[event(4, "w\t1", ONE)]),
        "HTAB, 09, is not among the control characters. The line does not begin with it, so it is no fold.", "";
    "c1-control-in-a-uid", IANA, [], ["On a property that is read, a control character"]
        => Rows(&[event(4, "w\u{85}1", ONE)]),
        "C2 85 is U+0085. The profile lists 00 to 08, 0A to 1F and 7F, which are octets of ASCII, and not U+0085.", "";
    "delete-in-a-status", IANA, [], ["On a property that is read, a control character", "the line is malformed, or has a control character"]
        => Rows(&[event(4, W1, fails(LINE, 9, "STATUS:CONFIRMED"))]),
        "7F is a control character, and STATUS is read.", "";
    "control-in-a-skipped-parameter", IANA, [], ["On a property that is read, a control character"]
        => Rows(&[event(4, W1, fails(LINE, 7, "DTSTART;X-A="))]),
        "The 01 is in a skipped parameter. The rule says anywhere in the line of a property that is read.", "";
    "controls-in-skipped-properties", IANA, [], ["The first two also hold for a property that is skipped", "| SEQUENCE, DTSTAMP | override |"]
        => Rows(&[event(4, W1, ONE)]),
        "SUMMARY and X-A are skipped, and so is DTSTAMP in a master. A control character in them is no fault. All three lines are well formed.", "";
    "control-in-an-exrule", IANA, [], ["EXRULE is examined like a skipped property"]
        => Rows(&[event(4, W1, fails(PROPERTY, 4, BEGIN))]),
        "The 01 in EXRULE is no fault. The fragment then has the line `EXRULE:` and is refused for the property. A fault of the fragment names line 4.", "";

    // Lines and their place.
    "line-before-the-object", IANA, [], ["| Outside every object |", "| A line outside every object |"]
        => Stream((STRUCTURE, 1, "X-NOTE:1")),
        "The first line is well formed and is not BEGIN:VCALENDAR.", "";
    "line-between-objects", IANA, [], ["| A line outside every object |", "| `IcalStructure` |"]
        => Stream((STRUCTURE, 11, "X-NOTE:1")),
        "Line 10 ends the first object, and line 12 begins the second.", "";
    "event-without-an-object", IANA, [], ["| Outside every object |"]
        => Stream((STRUCTURE, 1, BEGIN)),
        "BEGIN:VEVENT is a well-formed BEGIN, but outside an object only BEGIN:VCALENDAR may stand.", "";
    "malformed-lines-in-an-alarm", IANA, [11], ["| In a skipped component, at any depth |"]
        => Rows(&[event(4, W1, ONE)]),
        "Four lines of the alarm are malformed. `BEGIN` and `END VALARM` have no `;` or `:` after the name, so they are no structure there. END:VALARM closes the alarm.", "`Invalid(ContentLine)` on line 10.";
    "prose-in-an-object", IANA, [23], ["| Directly in a VCALENDAR, VEVENT, VTODO or VJOURNAL |", "| A fault of one line directly in an object |", "A fault in one of these, a malformed line directly in the object"]
        => Stream((LINE, 4, "Team calendar")),
        "Line 4 is malformed and belongs to the object, so the stream fails with the sound object after it.", "The row of the first object fails. The second object gives its event.";

    // The lines that a caller reads. `READ` has them.
    "lines-that-a-caller-reads", IANA, [], ["A caller can read all content lines of a component that is read"]
        => Rows(&[event(4, W1, ONE)]),
        "Lines 6 and 16 are folds and line 11 is empty. The fold on line 16 splits C3 A9, which is whole once unfolded. The malformed line 13 is in an alarm.", "";
    "component-that-gives-no-lines", IANA, [43], ["A caller can read all content lines of a component that is read", "a line that is not UTF-8 in a component skipped inside it"]
        => Rows(&[event(4, W1, fails(LINE, 18, "COMMENT:"))]),
        "FF is no UTF-8. It is in the alarm of the override, so the override gives no lines, and the master gives 4 to 10.", "The override gives the lines 11 to 17, 19 and 20. The row has the same fault.";

    // BEGIN and END without `;` or `:`.
    "begin-alone-in-an-event", IANA, [], ["Any other line is malformed", "| Directly in a VCALENDAR, VEVENT, VTODO or VJOURNAL |"]
        => Rows(&[event(4, W1, fails(LINE, 9, "BEGIN"))]),
        "Line 9 has a name and no `;` or `:`. It is malformed and opens nothing, so the lines after it nest.", "";
    "end-alone-in-an-event", IANA, [], ["Any other line is malformed", "| Directly in a VCALENDAR, VEVENT, VTODO or VJOURNAL |"]
        => Rows(&[event(4, W1, fails(LINE, 9, "end"))]),
        "It closes nothing. Line 10 closes the event.", "";
    "begin-without-a-colon-in-an-object", IANA, [], ["Any other line is malformed", "| A fault of one line directly in an object |"]
        => Stream((LINE, 4, "BEGIN VTODO")),
        "A blank follows the name. The malformed line is directly in the object, so the stream fails.", "";
    "end-of-an-event-without-a-colon", IANA, [], ["Any other line is malformed", "`BEGIN:X` opens the component X"]
        => Stream((STRUCTURE, 10, "END:VCALENDAR")),
        "Line 9 closes nothing. That is a fault of the row, but line 10 then meets an open VEVENT, and the stream gives no rows.", "";
    "begin-with-a-semicolon-alone", IANA, [], ["the character after the name is `;` or `:`", "its value must be a name of one or more letters"]
        => Stream((STRUCTURE, 9, "BEGIN;VALARM")),
        "`;` follows the name, so the line is well formed and structure. It has no value.", "";
    "end-of-an-alarm-that-is-not-utf-8", IANA, [], ["A line that is not UTF-8 is never structure", "`BEGIN:X` opens the component X"]
        => Stream((STRUCTURE, 11, "END:VEVENT")),
        "Line 10 closes nothing, so line 11 meets an open VALARM.", "";
};

const PARAMETERS: &[Case] = cases! {
    "quoted-delimiters", IANA, [35], ["rest = *( \";\" name", "| `param`, `param-name`", "The cut goes from left to right"]
        => Rows(&[event(4, W1, WEEKS)]),
        "`;`, `:` and `,` in quotes end nothing. X-B has three values. The value begins after the `:` behind Asia/Tokyo.", "`Invalid`, since the file has no VTIMEZONE for Asia/Tokyo.";
    "empty-values-of-skipped-parameters", IANA, [], ["rest = *( \";\" name"]
        => Rows(&[event(4, W1, WEEKS)]),
        "A plain value may have no characters. X-A has three such values, X-B an empty quoted one and X-C one. An empty value is a fault only of a parameter that is read.", "";
    "delimiters-in-a-value", IANA, [28], ["It may contain any of these characters", "| `value`, `VALUE-CHAR` |"]
        => Rows(&[event(4, "a\"b;c:d,e", ONE)]),
        "The value is all after the first `:`. In TEXT a `;` or `,` without a backslash stands for itself.", "`Invalid`, since TEXT needs a backslash before `;` and `,`.";
    "64-parameters", IANA, [], ["| Parameters of one property | 64 |", "All limits are inclusive"]
        => Rows(&[event(4, W1, WEEKS)]),
        "RRULE has 64 parameters, all skipped. The limit is 64.", "";
    "65-parameters", IANA, [], ["| Parameters of one property | 64 |", "| The 65th parameter begins |"]
        => Rows(&[event(4, W1, fails(InputLimit, 9, "RRULE;"))]),
        "One more. It is a fault of one line and names line 9.", "";
    "65th-parameter-without-a-name", IANA, [], ["| The 65th parameter begins |", "The cut goes from left to right"]
        => Rows(&[event(4, W1, fails(InputLimit, 9, "RRULE;"))]),
        "The 65th `;` is followed by `:`. The limit is reached when the parameter begins, before its missing name is seen.", "";
    "65-parameters-of-a-skipped-property", IANA, [], ["| Parameters of one property | 64 |"]
        => Rows(&[event(4, W1, ONE)]),
        "COMMENT is skipped, and its parameters are neither read nor counted.", "";
    "65-parameters-of-a-calendar-property", IANA, [], ["| Parameters of one property | 64 |", "| A fault of one line directly in an object |"]
        => Stream((InputLimit, 2, "VERSION;")),
        "VERSION is read. A fault of a line directly in an object fails the stream.", "";
    "parameter-without-a-name", IANA, [], ["| No name or no `=` after a `;` |"]
        => Rows(&[event(4, W1, fails(PARAMETER, 8, "DTEND;=1"))]),
        "`=` follows the `;` at once. DTEND in a master reports the faults of its line in step 1, with that line.", "";
    "parameter-without-equals", IANA, [], ["| No name or no `=` after a `;` |", "A skipped parameter must still have"]
        => Rows(&[event(4, W1, fails(PARAMETER, 9, "RRULE;X-A:"))]),
        "`:` follows the name X-A. The parameter would be skipped, but it has no syntax of one.", "";
    "parameter-name-with-an-underscore", IANA, [], ["| No name or no `=` after a `;` |"]
        => Rows(&[event(4, W1, fails(PARAMETER, 9, "RRULE;X_A"))]),
        "The name is X, and `_` follows it in place of `=`.", "";
    "quote-not-closed", IANA, [], ["| A quote that is not closed"]
        => Rows(&[event(4, W1, fails(QUOTES, 9, "STATUS;X-A="))]),
        "The quote before b is the only one, so the line ends inside it.", "";
    "quote-in-a-plain-value", IANA, [], ["| A quote that is not closed"]
        => Rows(&[event(4, W1, fails(QUOTES, 7, "DTSTART;TZID=Asia\""))]),
        "The value begins with A and is plain. A plain value holds no quote.", "";
    "text-after-a-closing-quote", IANA, [], ["| A quote that is not closed"]
        => Rows(&[event(4, W1, fails(QUOTES, 8, "DTEND;TZID="))]),
        "A blank follows the closing quote. Only `,`, `;`, `:` or the end of the line may.", "";
    "value-twice", IANA, [], ["| A second VALUE, TZID or RANGE", "| VALUE | Read on every property"]
        => Rows(&[event(4, W1, fails(TWICE, 7, "DTSTART;VALUE="))]),
        "`value` and `VALUE` are one name. That both say the same does not matter.", "";
    "range-twice", IANA, [], ["| A second VALUE, TZID or RANGE", "| RANGE | Read on RECURRENCE-ID"]
        => Rows(&[event(4, W1, fails(TWICE, 14, "RECURRENCE-ID;RANGE="))]),
        "RECURRENCE-ID reads RANGE. The master is sound, and the fault is one of the line of the key.", "";
    "parameters-that-the-property-does-not-read", IANA, [], ["| TZID or RANGE on any other property that is read |", "| Remove other parameters |"]
        => Rows(&[event(4, W1, WEEKS)]),
        "DTSTART does not read RANGE and RRULE does not read TZID. There they are skipped like any other: twice, empty or with two values.", "";
    "two-zones-in-one-parameter", IANA, [], ["| Two or more values of such a parameter |", "| TZID | Read on DTSTART"]
        => Rows(&[event(4, W1, fails(PARAMETER, 10, "EXDATE;TZID="))]),
        "TZID is read on EXDATE and has two values.", "";
    "two-values-of-which-one-is-empty", IANA, [], ["One parameter is cut to its end", "| Two or more values of such a parameter |"]
        => Rows(&[event(4, W1, fails(PARAMETER, 7, "DTSTART;VALUE="))]),
        "VALUE has the values DATE-TIME and nothing. Two values are checked before an empty one.", "";
    "quoted-empty-zone", IANA, [], ["| An empty value of such a parameter"]
        => Rows(&[event(4, W1, fails(EMPTY, 7, "DTSTART;TZID="))]),
        "`\"\"` is an empty value.", "";
    "line-feed-in-a-zone-name", IANA, [13], ["| A TZID that contains", "| `^` escapes |"]
        => Rows(&[event(4, W1, fails(Invalid("Tzid"), 7, "DTSTART;TZID=Asia^n"))]),
        "`^n` is a line feed, 0A, a control character. The line itself holds none.", "`MissingZone` on line 4, since no zone has that name.";
    "start-as-a-period", IANA, [], ["| A VALUE that is not [allowed]", "| DTSTART | yes | yes | yes |"]
        => Rows(&[event(4, W1, fails(VALUE_TYPE, 7, "DTSTART;VALUE="))]),
        "DTSTART allows DATE-TIME and DATE. The fault is one of the line and names it.", "";
    "status-as-a-uri", IANA, [], ["| A VALUE that is not [allowed]", "| STATUS | yes | yes | yes |"]
        => Rows(&[event(4, W1, fails(VALUE_TYPE, 9, "STATUS;VALUE="))]),
        "STATUS allows TEXT. The value CANCELLED is not reached.", "";
    "value-types-written-out", IANA, [], ["| VALUE | Read on every property", "One parameter is cut to its end", "| INTEGER |", "| RECUR | §3.3.10", "| DURATION | §3.3.6"]
        => Rows(&[event(6, W1, MOVED).method("PUBLISH")]),
        "Every property that is read names its own type. DURATION and RRULE reach the fragment without the parameter. Two lines more stand before the event.", "";
    "no-colon-after-parameters", IANA, [], ["| No `:` |", "[its parameters](#parameters), and a missing `:`"]
        => Rows(&[event(4, W1, fails(LINE, 7, "DTSTART;TZID="))]),
        "`;` follows the name, so the line is well formed. The line may end after a closing quote, but there is no `:`.", "";
    "parameters-are-checked-from-the-left", IANA, [], ["The cut goes from left to right", "One parameter is cut to its end"]
        => Rows(&[event(4, W1, fails(VALUE_TYPE, 7, "DTSTART;VALUE=TIME"))]),
        "VALUE is cut and checked before TZID is cut. TIME is not allowed, and the empty TZID is not reached.", "";
    "first-parameter-fault-ends-the-cut", IANA, [], ["The cut goes from left to right", "| An empty value of such a parameter"]
        => Rows(&[event(4, W1, fails(EMPTY, 7, "DTSTART;TZID="))]),
        "The empty TZID ends the cut, before the quote of X-A that is not closed.", "";
    "second-parameter-that-is-empty", IANA, [], ["One parameter is cut to its end"]
        => Rows(&[event(4, W1, fails(TWICE, 7, "DTSTART;TZID="))]),
        "The second TZID is empty and a second one. A second one stands first in the table.", "";
    "parameter-is-cut-before-it-is-checked", IANA, [], ["One parameter is cut to its end"]
        => Rows(&[event(4, W1, fails(QUOTES, 7, "DTSTART;TZID=,x\""))]),
        "TZID has an empty value and then `x\"y`. The quote is a fault of the cut, which comes before the number of values and the empty one.", "";
    "caret-escapes", named(&[("Depot ^n^x", TOKYO)]), [12], ["The value of a parameter that is read is what stands between the quotes", "| `^` escapes |", "* The name is the decoded TZID"]
        => Rows(&[event(4, W1, WEEKS)]),
        "In `Depot ^^n^x` the pair `^^` is `^`, the n after it is a plain n, and `^x` stays. The result is `Depot ^n^x`, quoted on line 8 and plain on line 7. Both are one name.", THE_SAME;
    "quoted-parameters", IANA, [12], ["The value of a parameter that is read is what stands between the quotes", "| RANGE | Read on RECURRENCE-ID"]
        => Rows(&[event(4, W1, RANGE)]),
        "The quotes are no part of a value, and VALUE and RANGE are compared without case. The shift is from 17:30 to 10:00 on the next day, 16 h 30 min. January 28 17:30 goes to January 29 10:00, 01:00Z, for 90 minutes.", "`Invalid` on line 7, since VALUE is quoted.";
    "zone-name-with-a-colon", named(&[("Depot: North", TOKYO)]), [], ["§3.2.19 gives TZID only a plain value"]
        => Rows(&[event(4, W1, WEEKS)]),
        "The quotes keep the colon in the name.", "";
    "zone-name-in-another-case", IANA, [], ["A TZID is compared exactly, once decoded", "`IanaZones` answers the names of the bundled data"]
        => Rows(&[event(4, W1, fails(MissingZone, 4, BEGIN))]),
        "The bundled data has Asia/Tokyo and not asia/tokyo, and names are spelled exactly.", "";
    "zone-names-in-two-cases", IANA, [], ["A TZID is compared exactly, once decoded", "| Supply the zone of a DTEND"]
        => Rows(&[event(4, W1, fails(MissingZone, 4, BEGIN))]),
        "DTSTART has Asia/Tokyo and DTEND asia/tokyo. They are two names. The resolver knows the first and not the second.", "";
    "skipped-parameters", IANA, [], ["| ALTREP, CN, CUTYPE", "| Any other, X- parameters included |", "| `icalparameter` |"]
        => Rows(&[event(4, W1, WEEKS)]),
        "DTSTART has every parameter of RFC 5545 that is not read, an X- one and an unknown one with two values. All have the syntax of a parameter.", "";
    "broken-parameters-of-a-skipped-property", IANA, [9], ["| `param`, `param-name`", "| Directly in a VCALENDAR, VEVENT, VTODO or VJOURNAL |"]
        => Rows(&[event(4, W1, ONE)]),
        "SUMMARY has a quote that is not closed and LOCATION a parameter without a name. Both are skipped, and both lines are well formed.", "`Invalid(ParameterQuotes)` on line 9.";
};

const COMPONENTS: &[Case] = cases! {
    // Skipped components.
    "zone-definition-that-disagrees", IANA, [], ["| VTIMEZONE, with STANDARD and DAYLIGHT |", "A VTIMEZONE is not consulted"]
        => Rows(&[event(17, W1, WEEKS)]),
        "The file defines Asia/Tokyo with −05:00. The definition is skipped, and the bundled zone gives 08:30Z. It has 13 lines.", "";
    "zone-defined-only-in-the-file", IANA, [], ["A VTIMEZONE is not consulted", "| Observances in one VTIMEZONE |", "| Onsets of one VTIMEZONE |"]
        => Rows(&[event(17, W1, fails(MissingZone, 17, BEGIN))]),
        "Depot is defined in the file and unknown to the resolver.", "";
    "free-busy-and-alarm", IANA, [18], ["| VFREEBUSY | Skipped", "| VALARM | Skipped", "Skipping VFREEBUSY and VALARM departs"]
        => Rows(&[event(8, W1, ONE)]),
        "The VFREEBUSY of March 1 gives no row, and the alarm changes nothing.", "Beside the row, a notice of what was skipped on lines 4 and 13.";
    "components-that-are-skipped", IANA, [], ["| VAVAILABILITY, PARTICIPANT, VLOCATION", "| `component`, `iana-comp`", "* Any other component there"]
        => Rows(&[event(12, W1, ONE)]),
        "The UID, DTSTART, RRULE and STATUS in the skipped components are none of the event.", "";
    "event-in-a-skipped-component", IANA, [], ["| VEVENT, VTODO, VJOURNAL directly in a VCALENDAR |", "* Any other component there"]
        => Rows(&[event(12, W1, ONE)]),
        "The event w2 is in X-ARCHIVE and not directly in the object.", "";
    "object-of-skipped-components", IANA, [], ["| VFREEBUSY | Skipped", "A stream without a fault of its own"]
        => Rows(&[]),
        "A VFREEBUSY makes no row, also with a UID.", "";
    "object-without-components", IANA, [19], ["| VCALENDAR | Read"]
        => Rows(&[]),
        "The object is sound and has nothing that makes a row.", "A stream fault.";

    // Properties of a calendar.
    "calendar-properties-that-are-skipped", IN_TOKYO, [], ["| NAME, DESCRIPTION, UID, LAST-MODIFIED", "| X-WR-TIMEZONE, X-WR-CALNAME", "| PRODID | Skipped", "| BINARY, BOOLEAN, CAL-ADDRESS"]
        => Rows(&[event(20, W1, ONE)]),
        "All 16 lines are skipped, repeated ones and a DTSTART in the object too. The floating start is read in the projection zone: 17:30 in Tokyo is 08:30Z. In the zone of X-WR-TIMEZONE it would be 22:30Z.", "";
    "no-prodid", IANA, [22], ["| PRODID | Skipped"]
        => Rows(&[event(3, W1, ONE)]),
        "PRODID may be missing. The event moves up one line.", "A stream fault.";
    "calendar-properties-after-the-event", IANA, [], ["The properties of a calendar may stand anywhere", "| `icalbody`, `calprops` |"]
        => Rows(&[event(3, W1, ONE).method("PUBLISH")]),
        "VERSION, CALSCALE and METHOD follow the event. They may stand anywhere directly in the object, and the row has the METHOD of its object.", "";

    // Properties of a component.
    "properties-that-are-skipped", IANA, [], ["| ATTACH, ATTENDEE, CATEGORIES", "| GEO, LOCATION, PRIORITY, RESOURCES |", "| TRANSP |", "| COMPLETED, PERCENT-COMPLETE |", "| COLOR, CONFERENCE, IMAGE (RFC 7986)", "| Any other name, X- names included |", "| Binary content |", "| VEVENT, VTODO, VJOURNAL directly in a VCALENDAR |"]
        => Rows(&[event(4, W1, POINT), todo(42, POINT), journal(80, POINT)]),
        "Each component has DTSTART alone and 33 skipped lines, so it takes 38 lines. ESTIMATED-DURATION, X-END and COMPLETED give no end. One UID on three types makes three rows.", "";
    "unknown-property", IANA, [10], ["| Any other name, X- names included |"]
        => Rows(&[event(4, W1, ONE)]),
        "FLOOR and X-FLOOR are in no list.", "`Unsupported(Property)` for FLOOR, line 9.";
    "due-in-an-event", IANA, [14], ["| DUE | refused | yes | refused |", "its component cannot have it"]
        => Rows(&[event(4, W1, fails(REFUSED, 8, "DUE:"))]),
        "An event has no DUE. The fault is one of the line.", "DUE is skipped, and the event has no length: 08:30Z to 08:30Z.";
    "dtend-in-a-to-do", IANA, [14], ["| DTEND | yes | refused | refused |", "its component cannot have it"]
        => Rows(&[todo(4, fails(REFUSED, 8, "DTEND:"))]),
        "A to-do ends by DUE.", "DTEND is skipped, and the to-do has no length: 08:30Z to 08:30Z.";
    "dtend-in-a-journal", IANA, [14], ["| DTEND | yes | refused | refused |", "its component cannot have it"]
        => Rows(&[journal(4, fails(REFUSED, 8, "DTEND:"))]),
        "A journal has no end of any kind.", "DTEND is skipped: 08:30Z to 08:30Z.";
    "due-in-a-journal", IANA, [14], ["| DUE | refused | yes | refused |", "its component cannot have it"]
        => Rows(&[journal(4, fails(REFUSED, 8, "DUE:"))]),
        "As for DTEND.", "DUE is skipped: 08:30Z to 08:30Z.";
    "duration-in-a-journal", IANA, [14], ["| DURATION | yes | yes | refused |", "its component cannot have it"]
        => Rows(&[journal(4, fails(REFUSED, 8, "DURATION:"))]),
        "As for DTEND.", "DURATION is skipped: 08:30Z to 08:30Z.";
    "exrule", IANA, [36], ["| EXRULE | refused | refused | refused |", "| Decide on a second RRULE or EXRULE |", "DTSTART, DTEND, DUE, RDATE, EXDATE name"]
        => Rows(&[event(4, W1, fails(PROPERTY, 4, BEGIN))]),
        "The fragment has a line `EXRULE:`, which it cannot have. A fault of the fragment names line 4.", "January 14, 21 and 28, although the file excludes January 14 and 28.";
    "exrule-in-a-journal", IANA, [], ["| EXRULE | refused | refused | refused |"]
        => Rows(&[journal(4, fails(PROPERTY, 4, "BEGIN:VJOURNAL"))]),
        "As in an event.", "";
    "journal-with-every-property", IANA, [], ["| UID | yes | yes | yes |", "| DTSTART | yes | yes | yes |", "| RRULE | yes | yes | yes |", "| RDATE | yes | yes | yes |", "| EXDATE | yes | yes | yes |", "| RECURRENCE-ID | yes | yes | yes |", "| STATUS | yes | yes | yes |", "| SEQUENCE, DTSTAMP | override |"]
        => Rows(&[journal(4, Items(&[
            ("20250114T083000Z", "20250114T083000Z", "20250114T083000Z"),
            ("20250116T013000Z", "20250116T013000Z", "20250116T013000Z"),
            ("20250121T083000Z", "20250122T010000Z", "20250122T010000Z"),
        ]))]),
        "The rule gives January 14, 21 and 28 at 17:30. January 16 10:30 is added and January 28 excluded. The override moves January 21 to January 22 10:00. FINAL has no effect, and a journal has no length.", "";
    "to-do-with-every-property", IANA, [], ["| UID | yes | yes | yes |", "| DTSTART | yes | yes | yes |", "| RRULE | yes | yes | yes |", "| RDATE | yes | yes | yes |", "| EXDATE | yes | yes | yes |", "| RECURRENCE-ID | yes | yes | yes |", "| STATUS | yes | yes | yes |", "| SEQUENCE, DTSTAMP | override |"]
        => Rows(&[todo(4, Items(&[FIRST, ("20250116T013000Z", "20250116T013000Z", "20250116T021500Z"), CHANGED]))]),
        "As the journal, with 45 minutes from DUE for the master and 90 minutes from DURATION for the override.", "";
    "status-tentative", IANA, [], ["| STATUS | yes | yes | yes |"]
        => Rows(&[event(4, W1, ONE)]),
        "Only CANCELLED has an effect.", "";
    "status-with-a-blank", IANA, [7], ["Nothing is trimmed anywhere", "| STATUS | yes | yes | yes |"]
        => Rows(&[event(4, W1, ONE)]),
        "The value is `CANCELLED ` with a blank, which is another text than CANCELLED.", "Trimmed, the event is cancelled and has no occurrences.";
    "cancelled-master", IANA, [], ["An override is cancelled if its STATUS is", "A row without occurrences because it is undated or cancelled", "| STATUS | yes | yes | yes |"]
        => Rows(&[event(4, W1, KnownEmpty)]),
        "`Cancelled` is CANCELLED in any case. A cancelled master empties its series, with the override that is not cancelled.", "";
    "sequence-and-stamp-of-a-master", IANA, [], ["| SEQUENCE, DTSTAMP | override |"]
        => Rows(&[event(4, W1, ONE)]),
        "In a master both are skipped: repeated, with broken parameters and with other values. The four lines are well formed.", "";
    "no-dtstamp", IANA, [42], ["| SEQUENCE, DTSTAMP | override |"]
        => Rows(&[event(4, W1, ONE)]),
        "A master without DTSTAMP is accepted.", "`Invalid`.";

    // BEGIN and END.
    "end-with-a-parameter", IANA, [], ["its value must be a name of one or more letters"]
        => Stream((STRUCTURE, 9, "END;X-A=1")),
        "END has a parameter.", "";
    "begin-without-a-value", IANA, [], ["its value must be a name of one or more letters"]
        => Stream((STRUCTURE, 9, "BEGIN:")),
        "The name has to have one character at least.", "";
    "end-with-a-blank", IANA, [], ["its value must be a name of one or more letters", "Nothing is trimmed anywhere"]
        => Stream((STRUCTURE, 9, "END:VEVENT ")),
        "A blank is no letter, digit or `-`, and nothing is trimmed.", "";
    "bad-name-in-a-skipped-component", IANA, [], ["| In a skipped component, at any depth |", "Inside it these are checked and nothing else"]
        => Stream((STRUCTURE, 10, "BEGIN:X ROOM")),
        "BEGIN with `:` is structure in an alarm too, and `X ROOM` is no name. The stream fails, although the alarm is in an event.", "";
    "crossed-components", IANA, [], ["`BEGIN:X` opens the component X", "| [A fault in the nesting]"]
        => Stream((STRUCTURE, 11, "END:VALARM")),
        "X-A is the innermost open component on line 11.", "";
    "end-without-a-begin", IANA, [], ["`BEGIN:X` opens the component X"]
        => Stream((STRUCTURE, 10, "END:VEVENT")),
        "Line 9 closed the event. On line 10 the innermost open component is VCALENDAR.", "";
    "object-in-an-object", IANA, [], ["VCALENDAR opens only outside every other component"]
        => Stream((STRUCTURE, 10, "BEGIN:VCALENDAR")),
        "The first object is still open.", "";
    "object-in-an-alarm", IANA, [], ["VCALENDAR opens only outside every other component"]
        => Stream((STRUCTURE, 10, "BEGIN:VCALENDAR")),
        "An object does not open in a skipped component either.", "";
    "event-in-an-event", IANA, [16], ["VEVENT, VTODO, VJOURNAL, VFREEBUSY and VTIMEZONE do not open"]
        => Stream((STRUCTURE, 9, BEGIN)),
        "Line 9 opens an event directly in an event.", "The outer event fails and the rest of the stream is read.";
    "to-do-in-a-journal", IANA, [], ["VEVENT, VTODO, VJOURNAL, VFREEBUSY and VTIMEZONE do not open"]
        => Stream((STRUCTURE, 8, "BEGIN:VTODO")),
        "A to-do does not open directly in a journal.", "";
    "journal-in-a-to-do", IANA, [], ["VEVENT, VTODO, VJOURNAL, VFREEBUSY and VTIMEZONE do not open"]
        => Stream((STRUCTURE, 9, "BEGIN:VJOURNAL")),
        "A journal does not open directly in a to-do.", "";
    "free-busy-in-an-event", IANA, [], ["VEVENT, VTODO, VJOURNAL, VFREEBUSY and VTIMEZONE do not open"]
        => Stream((STRUCTURE, 9, "BEGIN:VFREEBUSY")),
        "VFREEBUSY is skipped in an object, but it does not open in an event.", "";
    "zone-definition-in-a-to-do", IANA, [], ["VEVENT, VTODO, VJOURNAL, VFREEBUSY and VTIMEZONE do not open"]
        => Stream((STRUCTURE, 9, "BEGIN:VTIMEZONE")),
        "As VFREEBUSY.", "";
    "stream-ends-in-an-alarm", IANA, [], ["At the end of the stream no component is open", "| A component is still open |"]
        => Stream((STRUCTURE, 9, "BEGIN:VALARM")),
        "Three components are open at the end. The innermost begins on line 9.", "";
    "object-not-closed", IANA, [17], ["| A component is still open |", "A fault here fails the stream"]
        => Stream((STRUCTURE, 1, "BEGIN:VCALENDAR")),
        "Only the object is open.", "The event is complete and is kept.";
    "second-object-not-closed", IANA, [17], ["A fault here fails the stream", "The first one ends the reading, and the stream gives no rows"]
        => Stream((STRUCTURE, 11, "BEGIN:VCALENDAR")),
        "The first object is sound, and the stream gives no rows all the same.", "Both events are complete and are kept.";
    "event-in-an-event-of-a-skipped-component", IANA, [], ["VFREEBUSY and VTIMEZONE do not open directly", "Inside it these are checked and nothing else"]
        => Rows(&[event(12, W1, ONE)]),
        "The VAVAILABILITY is skipped, and the components in it are not read. They can hold one another. They take the lines 4 to 11.", "";
    "end-with-a-parameter-in-an-alarm", IANA, [], ["its value must be a name of one or more letters", "Inside it these are checked and nothing else"]
        => Stream((STRUCTURE, 10, "END;X-A=1:VALARM")),
        "The form of an END line is checked in a skipped component too.", "";
};

const OBJECTS: &[Case] = cases! {
    "two-objects", IANA, [], ["A stream holds one or more objects", "| `icalstream`, `icalobject` |", "METHOD says that an object is a message", "METHOD may occur once. Its value is not checked"]
        => Rows(&[event(5, W1, ONE).method("x-Own;a\\,b"), event(15, W2, WEEKS).of(2)]),
        "The first object has 11 lines. Its METHOD is given as written, with the backslash. The second has none.", "";
    "vcalendar-1", IANA, [], ["**vCalendar 1.0** is `Unsupported`", "| `IcalVersion` |", "| VERSION or CALSCALE with another value |"]
        => Stream((OTHER_VERSION, 2, "VERSION:1.0")),
        "Another value than 2.0.", "";
    "version-missing", IANA, [20], ["VERSION may be missing"]
        => Rows(&[event(3, W1, ONE)]),
        "The object is read as version 2.0. The event begins one line earlier than in a file with the line.", "`Invalid(IcalVersion)` on line 1. The file has a PRODID, so with that condition it is read.";
    "version-and-prodid-missing", IANA, [20, 22], ["VERSION may be missing", "| PRODID | Skipped, also when it is missing"]
        => Rows(&[event(2, W1, ONE)]),
        "Neither line is needed, and the one does not depend on the other. The event begins on line 2.", "`Invalid(IcalVersion)` on line 1, also if VERSION may be missing only beside a PRODID.";
    "version-missing-in-the-second-object", IANA, [], ["VERSION may be missing", "A stream holds one or more objects"]
        => Rows(&[event(4, W1, ONE), event(13, W1, ONE).of(2)]),
        "Each object is read by itself, the second as version 2.0. The object is part of the key, so the one UID gives two rows.", "";
    "version-missing-before-another-version", IANA, [], ["VERSION may be missing", "| VERSION or CALSCALE with another value |"]
        => Stream((OTHER_VERSION, 11, "VERSION:1.0")),
        "The first object has 9 lines and no VERSION, which is no fault. The second begins on line 10, and its VERSION is another one.", "";
    "version-missing-and-another-scale", IANA, [], ["VERSION may be missing", "CALSCALE may occur once"]
        => Stream((Unsupported("IcalScale"), 3, "CALSCALE:CHINESE")),
        "Without a VERSION the other properties of the object are checked as always. CALSCALE is on line 3.", "";
    "version-missing-and-a-line-after", IANA, [], ["VERSION may be missing", "| A line outside every object |"]
        => Stream((STRUCTURE, 10, "X-NOTE:1")),
        "The object ends on line 9 without a fault. X-NOTE is outside every object.", "";
    "version-missing-and-a-nesting-fault", IANA, [], ["VERSION may be missing", "| [A fault in the nesting]"]
        => Stream((STRUCTURE, 8, "END:VTODO")),
        "END:VTODO meets an open VEVENT on line 8, and that ends the reading. The missing VERSION is no fault before or after it.", "";
    "version-range", IANA, [21], ["VERSION may be missing", "| VERSION | Read. Must be `2.0`"]
        => Stream((OTHER_VERSION, 2, "VERSION:2.0;2.1")),
        "The value is not the three characters 2.0.", "The event, since the range has 2.0 in it.";
    "version-with-a-blank", IANA, [7], ["VERSION may be missing", "Nothing is trimmed anywhere"]
        => Stream((OTHER_VERSION, 2, "VERSION: 2.0")),
        "The value begins with a blank.", "Trimmed, it is 2.0, and the event is given.";
    "version-twice", IANA, [15], ["A second VERSION, CALSCALE or METHOD", "| `IcalRepeated` |", "it occurs a second time"]
        => Stream((REPEATED, 4, "VERSION:1.0")),
        "A repeated property is reported before its value, so the 1.0 is not looked at.", "The last one counts, and 1.0 is `Unsupported(IcalVersion)` on line 4.";
    "calscale-in-mixed-case", IANA, [], ["CALSCALE may occur once", "| CALSCALE | Read. Must be"]
        => Rows(&[event(5, W1, ONE)]),
        "`Gregorian` is GREGORIAN in any case.", "";
    "calscale-other", IANA, [], ["CALSCALE may occur once", "| `IcalScale` |", "| VERSION or CALSCALE with another value |"]
        => Stream((Unsupported("IcalScale"), 3, "CALSCALE:CHINESE")),
        "Another scale.", "";
    "calscale-twice", IANA, [], ["A second VERSION, CALSCALE or METHOD"]
        => Stream((REPEATED, 4, "CALSCALE:GREGORIAN")),
        "The second CALSCALE is on line 4.", "";
    "method-twice", IANA, [], ["A second VERSION, CALSCALE or METHOD"]
        => Stream((REPEATED, 11, "METHOD:REQUEST")),
        "The second METHOD follows the event, which ends on line 10.", "";
    "method-with-a-faulty-parameter", IANA, [23], ["A fault in one of these, a malformed line directly in the object", "| A fault of one line directly in an object |"]
        => Stream((PARAMETER, 4, "METHOD;X-A=1;=2")),
        "The value of METHOD is not checked, but its parameters are. The second has no name.", "The row of the first object fails, and the second object gives its event.";
    "value-type-of-calscale", IANA, [], ["One parameter is cut to its end"]
        => Stream((VALUE_TYPE, 3, "CALSCALE;VALUE=")),
        "The properties of a calendar allow TEXT.", "";
    "method-cancel", IANA, [24], ["A file with METHOD:CANCEL and without STATUS:CANCELLED", "| METHOD | Read, given to the caller"]
        => Rows(&[event(5, W1, ONE).method("CANCEL")]),
        "METHOD:CANCEL cancels nothing. The caller sees it with the row.", "One row without occurrences.";
    "method-add-with-two-components", IANA, [29], ["The components of METHOD:ADD have the UID"]
        => Rows(&[event(5, W1, fails(MASTERS, 11, BEGIN)).method("ADD")]),
        "Neither component has a RECURRENCE-ID. The second begins on line 11.", "Both have SEQUENCE 0 and one DTSTAMP, so the last counts: February 10 at 08:30Z.";
    "method-after-an-event-without-a-start", IANA, [], ["METHOD has one effect", "A component without RECURRENCE-ID is **undated**"]
        => Rows(&[event(4, W1, KnownEmpty).method("REPLY")]),
        "The object has a METHOD, on line 9 after the event. The event is then undated, and its DURATION is not used.", "";
};

const GROUPS: &[Case] = cases! {
    // Rows and their UID.
    "rows-in-the-order-of-their-first-component", IANA, [], ["key(c) = (the object of c, the type of c, the UID of c)", "A stream without a fault of its own", "| RECURRENCE-ID | yes | yes | yes |"]
        => Rows(&[event(4, W1, MOVED), event(11, W2, Items(&[("20250205T110000Z", "20250122T010000Z", "20250122T023000Z")]))]),
        "The four components are the override of w1, the master of w2, its override and the master of w1. Row w1 begins with its override on line 4. In w2 the key February 5 11:00Z is the one instance, and moves to January 22 01:00Z.", "";
    "one-uid-in-two-objects", IANA, [25], ["A component **has a RECURRENCE-ID** if", "key(c) = (the object of c, the type of c, the UID of c)"]
        => Rows(&[event(4, W1, WEEKS), event(14, W1, ALONE).of(2)]),
        "The master is in the first object and the override in the second. The object is part of the key, so the master keeps January 21, and the override stands alone.", "One series, with January 21 moved.";
    "one-uid-on-three-types", IANA, [26], ["A component **has a RECURRENCE-ID** if", "A row without occurrences because it is undated or cancelled"]
        => Rows(&[event(4, W1, ONE), todo(10, KnownEmpty), journal(16, POINT)]),
        "The type is part of the key. The to-do is a cancelled override without a master, so nothing can occur. The journal has no length.", "One series, in which the event is cancelled or two components are masters.";
    "malformed-recurrence-id", IANA, [], ["A component **has a RECURRENCE-ID** if", "the first two faults of one line, for every property"]
        => Rows(&[event(4, W1, fails(LINE, 14, "RECURRENCE-ID"))]),
        "Line 14 is the name alone. The component still has a RECURRENCE-ID and is no second master. The malformed line is a fault of step 1.", "";
    "no-uid", IANA, [27], ["The UID of a component is **known**", "A row does not affect the others", "| UID | yes | yes | yes |"]
        => Rows(&[event(4, "", ONE), event(9, W2, OTHER)]),
        "The first event has no UID line. It is a row and a series of its own. The second event is sound.", "The first event is `Invalid(IcalUid)`, line 4.";
    "empty-uid", IANA, [27], ["The UID of a component is **known**"]
        => Rows(&[event(4, "", ONE)]),
        "The UID is there and empty. That is as if it were missing.", "`Invalid(IcalUid)`, line 5.";
    "uid-twice", IANA, [15], ["The UID of a component is **known**", "for UID and STATUS, another value"]
        => Rows(&[event(4, W1, ONE)]),
        "Two UID lines, with one value. They are one.", "The same.";
    "uid-with-a-faulty-parameter", IANA, [], ["The UID of a component is **known**", "the other faults of one line, for UID and STATUS"]
        => Rows(&[event(4, W1, WEEKS), event(11, "", fails(PARAMETER, 12, "UID;X-A:"))]),
        "The UID line of the override has a parameter without `=`. The override joins no series, and the master keeps January 21.", "";
    "override-without-a-uid", IANA, [65], ["After the lines of an override comes its missing UID", "| `IcalUid` |", "The UID of a component is **known**"]
        => Rows(&[event(4, W1, WEEKS), event(11, "", fails(NO_UID, 11, BEGIN))]),
        "An override without a UID belongs to no master.", "A series of its own: January 22 01:00Z to 02:30Z.";
    "uid-with-escapes", IANA, [28], ["The value is TEXT. `\\\\` stands for `\\`", "| TEXT, with its escapes |"]
        => Rows(&[event(4, "a\\b;c,d\ne\nf\\xg\\", ONE)]),
        "`\\\\`, `\\;`, `\\,`, `\\n` and `\\N` are decoded. The backslash before x and the one at the end stand for themselves.", "`Invalid`, since TEXT has no `\\x`.";
    "uids-equal-once-decoded", IANA, [28], ["The value is TEXT. `\\\\` stands for `\\`"]
        => Rows(&[event(4, "w;\\x1", MOVED)]),
        "`w\\;\\x1` and `w;\\\\x1` both decode to `w;\\x1`.", "`Invalid`, since the first has `\\x` and the second a plain `;`.";
    "uids-that-differ-once-decoded", IANA, [], ["The value is TEXT. `\\\\` stands for `\\`"]
        => Rows(&[event(4, "w\\n1", WEEKS), event(11, "w\n1", ALONE)]),
        "`w\\\\n1` is w, a backslash, n and 1. The pair is read from the left, so no `\\n` is left. `w\\n1` is w, a line feed and 1.", "";
    "uids-in-two-cases", IANA, [], ["The value is TEXT. `\\\\` stands for `\\`"]
        => Rows(&[event(4, W1, WEEKS), event(11, "W1@example.com", ALONE)]),
        "Values are case-sensitive, so the override has another UID.", "";

    // The fragment of a master.
    "parameters-that-a-fragment-refuses", IANA, [], ["| DURATION | yes | yes | refused |", "| Remove other parameters |", "| Extract the properties and drop the rest |", "The master becomes one text for"]
        => Rows(&[event(4, W1, WEEKS)]),
        "The fragment has no parameters on DURATION and RRULE. The reader drops them, with every other property. 45 minutes from 17:30 is 18:15.", "";
    "until-of-another-type", IANA, [], ["| Correct an UNTIL whose type does not match |", "| RRULE | yes | yes | yes |"]
        => Rows(&[event(4, W1, fails(Invalid("UntilType"), 4, BEGIN))]),
        "A zoned start needs a UTC UNTIL, and this one is a DATE.", "";
    "end-equal-to-the-start", IANA, [], ["| VEVENT | DTEND or DURATION"]
        => Rows(&[event(4, W1, POINT)]),
        "The end is the start, so the event has zero length, as one without an end.", "";
    "zero-duration", IANA, [], ["| VEVENT | DTEND or DURATION"]
        => Rows(&[event(4, W1, POINT)]),
        "`PT0H0M` totals zero. The event has zero length, as one without an end.", "";
    "two-rules", IANA, [], ["| Decide on a second RRULE or EXRULE |"]
        => Rows(&[event(4, W1, fails(Unsupported("MultipleRules"), 4, BEGIN))]),
        "Both rules are in the fragment, which allows one.", "";
    "added-period", IANA, [], ["| Decide on an RDATE with periods |", "| PERIOD | §3.3.9", "| RDATE | yes | yes | yes |"]
        => Rows(&[event(4, W1, Items(&[FIRST, ("20250116T010000Z", "20250116T010000Z", "20250116T030000Z"), SECOND, THIRD]))]),
        "A UTC period on a zoned start adds January 16 01:00Z with its own two hours.", "";
    "utc-dates-on-a-zoned-start", IANA, [], ["| Decide on an RDATE with periods |", "| EXDATE | yes | yes | yes |"]
        => Rows(&[event(4, W1, Items(&[FIRST, ("20250116T013000Z", "20250116T013000Z", "20250116T021500Z"), THIRD]))]),
        "The UTC EXDATE is the instant of January 21 17:30 in Tokyo. The RDATE adds a start with the 45 minutes of the event.", "";
    "dates-separated-by-commas", IANA, [], ["| Lists and structured values |", "| RDATE | yes | yes | yes |", "| EXDATE | yes | yes | yes |"]
        => Rows(&[event(4, W1, Items(&[FIRST, ("20250116T013000Z", "20250116T013000Z", "20250116T021500Z"), ("20250117T013000Z", "20250117T013000Z", "20250117T021500Z")]))]),
        "Two dates are excluded and two added. 10:30 in Tokyo is 01:30Z.", "";
    "start-that-the-rule-does-not-select", IANA, [], ["| Handle `Unsynchronized` |"]
        => Rows(&[event(4, W1, fails(Unsynchronized, 4, BEGIN))]),
        "January 14, 2025 is a Tuesday, and the rule selects Wednesdays.", "";
    "fragment-faults-in-the-order-of-lines", IANA, [], ["The faults of a master are those of this text", "DTSTART, DTEND, DUE, RDATE, EXDATE name"]
        => Rows(&[event(4, W1, fails(PROPERTY, 4, BEGIN))]),
        "DTEND can be in Seoul. EXRULE after it is refused.", "";

    // Ends.
    "event-without-an-end", IANA, [], ["| VEVENT | DTEND or DURATION"]
        => Rows(&[event(4, W1, POINT)]),
        "A time without an end has no length.", "";
    "all-day-event", IN_TOKYO, [], ["| VEVENT | DTEND or DURATION", "| DATE, DATE-TIME |"]
        => Rows(&[event(4, W1, DAY)]),
        "A DATE without an end lasts one day. Midnight of January 14 in Tokyo is January 13 15:00Z.", "";
    "all-day-event-of-two-days", IN_TOKYO, [], ["| DTEND | yes | refused | refused |", "| VEVENT | DTEND or DURATION", "* Values without a TZID and without `Z`, and DATE values"]
        => Rows(&[event(4, W1, Items(&[("20250113T150000Z", "20250113T150000Z", "20250115T150000Z")]))]),
        "From January 14 to 16 are two days, and the end is not part of the event.", "";
    "to-do-with-due", IANA, [], ["| VTODO | DUE or DURATION", "| DUE | refused | yes | refused |", "*name* is in capitals, and DTEND in the place of DUE"]
        => Rows(&[todo(4, WEEKS)]),
        "DUE is handed on as DTEND, so each instance lasts 45 minutes.", "";
    "to-do-with-duration", IANA, [], ["| VTODO | DUE or DURATION", "| DURATION | yes | yes | refused |"]
        => Rows(&[todo(4, ONE)]),
        "DURATION counts from DTSTART, as in an event.", "";
    "to-do-without-an-end", IANA, [31], ["| VTODO with neither |"]
        => Rows(&[todo(4, POINT)]),
        "Zero for a time.", THE_SAME;
    "to-do-on-a-date", IN_TOKYO, [31], ["| VTODO with neither |"]
        => Rows(&[todo(4, DAY)]),
        "One day for a DATE, January 13 15:00Z to January 14 15:00Z.", "Zero length, January 13 15:00Z to 15:00Z.";
    "to-do-due-when-it-starts", IANA, [], ["RFC 4791 §9.9 also accepts a DUE that equals DTSTART", "| VTODO | DUE or DURATION"]
        => Rows(&[todo(4, POINT)]),
        "DUE equals DTSTART, so the to-do has zero length.", "";
    "journal", IANA, [], ["| VJOURNAL | Zero for a time"]
        => Rows(&[journal(4, POINT)]),
        "Zero for a time.", "";
    "journal-on-a-date", IN_TOKYO, [], ["| VJOURNAL | Zero for a time"]
        => Rows(&[journal(4, DAY)]),
        "One day for a DATE.", "";

    // Without a start.
    "to-do-with-due-alone", IANA, [30], ["A component without RECURRENCE-ID is **undated**", "An undated component without overrides is", "A row without occurrences because it is undated or cancelled"]
        => Rows(&[todo(4, KnownEmpty)]),
        "Without DTSTART and without a property that makes it recur the to-do is undated.", "One item at DUE, January 14 08:30Z.";
    "to-do-with-duration-alone", IANA, [30], ["A component without RECURRENCE-ID is **undated**"]
        => Rows(&[todo(4, KnownEmpty)]),
        "A length has no start to count from.", "The same, since there is no DUE.";
    "undated-journal", IANA, [], ["A component without RECURRENCE-ID is **undated**"]
        => Rows(&[journal(4, KnownEmpty)]),
        "A journal without DTSTART has no time.", "";
    "undated-due-is-not-read", IANA, [], ["A component without RECURRENCE-ID is **undated**"]
        => Rows(&[todo(4, KnownEmpty)]),
        "The first DUE is no date, and the second repeats it in an unknown zone. In a master these are faults of the fragment, and an undated component has none. The parameters of both lines are sound.", "";
    "undated-due-with-a-faulty-parameter", IANA, [], ["A component without RECURRENCE-ID is **undated**", "the other faults of one line, for UID and STATUS"]
        => Rows(&[todo(4, fails(VALUE_TYPE, 7, "DUE;VALUE="))]),
        "The faults of the line are reported in an undated component too. DUE allows no TIME.", "";
    "to-do-with-a-rule-and-no-start", IANA, [], ["A to-do or journal without DTSTART but with RRULE"]
        => Rows(&[todo(4, fails(NO_START, 4, "BEGIN:VTODO"))]),
        "With an RRULE it is not undated, and its fragment has no DTSTART.", "";
    "to-do-with-rdate-and-no-start", IANA, [30], ["A to-do or journal without DTSTART but with RRULE"]
        => Rows(&[todo(4, fails(NO_START, 4, "BEGIN:VTODO"))]),
        "RDATE makes it recur, so it is not undated.", THE_SAME;
    "journal-with-exdate-and-no-start", IANA, [30], ["A to-do or journal without DTSTART but with RRULE"]
        => Rows(&[journal(4, fails(NO_START, 4, "BEGIN:VJOURNAL"))]),
        "An EXDATE alone also keeps a journal from being undated.", THE_SAME;
    "to-do-with-exrule-and-no-start", IANA, [], ["| EXRULE | refused | refused | refused |", "A to-do or journal without DTSTART but with RRULE"]
        => Rows(&[todo(4, fails(PROPERTY, 4, "BEGIN:VTODO"))]),
        "The fragment is the line `EXRULE:`. The property that it cannot have shows in its line, before the missing DTSTART is looked for.", "";
    "event-without-a-start", IANA, [], ["Any other master without DTSTART has the fault of its fragment"]
        => Rows(&[event(4, W1, fails(NO_START, 4, BEGIN))]),
        "The object has no METHOD, so the event is not undated.", "";
    "event-without-any-time", IANA, [], ["Any other master without DTSTART has the fault of its fragment"]
        => Rows(&[event(4, W1, fails(NO_START, 4, BEGIN))]),
        "Its fragment is empty. That is an empty schedule for the fragment profile and a fault here.", "";
    "method-and-a-rule-without-a-start", IANA, [], ["Any other master without DTSTART has the fault of its fragment", "METHOD has one effect"]
        => Rows(&[event(5, W1, fails(NO_START, 5, BEGIN)).method("REQUEST")]),
        "METHOD makes an event undated only if it has no RRULE either.", "";
    "undated-master-with-an-override", IANA, [], ["A row with an undated master is built as a series"]
        => Rows(&[todo(4, Items(&[("20250121T083000Z", "20250121T083000Z", "20250121T100000Z")]))]),
        "The undated to-do is no master of a series, and the override stands. It starts at its key and ends at its DUE.", "";
    "cancelled-undated-master", IANA, [], ["A row with an undated master is built as a series"]
        => Rows(&[event(5, W1, KnownEmpty).method("CANCEL")]),
        "The event has no DTSTART and is undated by METHOD. It is cancelled, so the override does not stand either.", "";

    "second-start", IANA, [], ["it occurs a second time", "The faults of a master are those of this text"]
        => Rows(&[event(4, W1, fails(Invalid("DuplicateStart"), 4, BEGIN))]),
        "Line 10 repeats line 7 in the same basis. It is a fault of the fragment and names the BEGIN line.", "";
    "floating-until-on-the-last-start", IN_TOKYO, [], ["| RRULE | yes | yes | yes |"]
        => Rows(&[event(4, W1, WEEKS)]),
        "UNTIL is floating like the start and is the reading of January 28. The bound is part of the rule.", "";
    "floating-until-before-the-last-start", IN_TOKYO, [], ["| RRULE | yes | yes | yes |"]
        => Rows(&[event(4, W1, Items(&[FIRST, SECOND]))]),
        "UNTIL is one second before the reading of January 28.", "";
    "until-on-the-last-date", IN_TOKYO, [], ["| RRULE | yes | yes | yes |"]
        => Rows(&[event(4, W1, Items(&[
            ("20250113T150000Z", "20250113T150000Z", "20250114T150000Z"),
            ("20250114T150000Z", "20250114T150000Z", "20250115T150000Z"),
            ("20250115T150000Z", "20250115T150000Z", "20250116T150000Z"),
        ]))]),
        "January 14, 15 and 16. The date of UNTIL is part of the rule. Midnight in Tokyo is 15:00Z of the day before.", "";
    "period-that-starts-in-a-leap-second", IANA, [], ["| Decide on an RDATE with periods |"]
        => Rows(&[event(4, W1, fails(LEAP, 4, BEGIN))]),
        "The second of the start is 60, and the duration is zero. The start is read first.", "";
    "period-without-an-end", IANA, [], ["| Decide on an RDATE with periods |"]
        => Rows(&[event(4, W1, fails(INVALID, 4, BEGIN))]),
        "Without a `/` the value is no period. That comes before its second of 60.", "";
};

const VALUES: &[Case] = cases! {
    // DTSTAMP, dates and times.
    "stamp-not-in-utc", IANA, [34], ["| A DTSTAMP that does not end in `Z`"]
        => Rows(&[event(4, W1, fails(NOT_UTC, 13, "DTSTAMP:"))]),
        "The DTSTAMP of an override is read and has to be in UTC.", "It counts as missing, and January 21 is moved.";
    "empty-stamp", IANA, [66], ["| A DTSTAMP that does not end in `Z`"]
        => Rows(&[event(4, W1, MOVED)]),
        "DTSTAMP only decides between two overrides of one key, and there is one.", "The series fails with `Unsupported(ExpectedUtc)` on line 13.";
    "stamp-of-a-bad-form", IANA, [], ["| Another form than eight digits for a DATE"]
        => Rows(&[event(4, W1, fails(FORM, 13, "DTSTAMP:2025-01-02Z"))]),
        "It ends in Z, so its form is next. `-` is no digit.", "";
    "stamp-as-a-date", IANA, [], ["| SEQUENCE, DTSTAMP | override |", "| A VALUE that is not [allowed]"]
        => Rows(&[event(4, W1, fails(VALUE_TYPE, 13, "DTSTAMP;VALUE="))]),
        "DTSTAMP allows DATE-TIME alone. The parameters come before the value, which is not in UTC either.", "";
    "stamp-with-a-zone", IANA, [], ["| Two of these three together", "| TZID or RANGE on any other property that is read |"]
        => Rows(&[event(4, W1, MOVED)]),
        "TZID is skipped on DTSTAMP, so it does not meet the Z.", "";
    "lowercase-letters-in-dates", IANA, [], ["`T` and `Z` can be lowercase"]
        => Rows(&[event(4, W1, MOVED)]),
        "DTSTAMP, the UTC key and DTSTART have lowercase letters. 08:30Z is 17:30 in Tokyo, the instance of January 21.", "";
    "date-key-with-a-zone", IANA, [], ["| Two of these three together"]
        => Rows(&[event(4, W1, fails(BOTH, 14, "RECURRENCE-ID;VALUE=DATE;TZID="))]),
        "`VALUE=DATE` and a TZID. A fault of a value names its own line in an override.", "";
    "date-parameters-before-the-form", IANA, [], ["| Two of these three together"]
        => Rows(&[event(4, W1, fails(BOTH, 15, "DTSTART;VALUE=DATE;TZID="))]),
        "`soon` is no date, but the two parameters are asked first.", "";
    "utc-end-with-a-zone", IANA, [], ["| Two of these three together"]
        => Rows(&[event(4, W1, fails(BOTH, 16, "DTEND;TZID="))]),
        "A TZID and a value that ends in Z.", "";
    "time-in-a-date", IANA, [], ["| Another form than eight digits for a DATE"]
        => Rows(&[event(4, W1, fails(Invalid("DateSyntax"), 15, "DTSTART;VALUE=DATE:"))]),
        "A DATE has eight digits. The form comes before the basis, which is not that of the master.", "";
    "two-starts-in-one-line", IANA, [], ["| Another form than eight digits for a DATE", "The value of RECURRENCE-ID, DTSTART, DTEND, DUE and DTSTAMP is one date or time"]
        => Rows(&[event(4, W1, fails(FORM, 15, "DTSTART;TZID="))]),
        "A list with a comma is no date-time.", "";
    "two-time-bases-in-one-start", IANA, [], ["| Another form than eight digits for a DATE", "except a list: a fragment reads a list value by value, and here a comma is a fault of the form"]
        => Rows(&[event(4, W1, fails(FORM, 15, "DTSTART:20250122T010000Z,"))]),
        "The comma is the fault. The list is not read value by value, so its two time bases do not show.", "";
    "list-with-a-leap-second", IANA, [], ["| Another form than eight digits for a DATE", "except a list: a fragment reads a list value by value, and here a comma is a fault of the form"]
        => Rows(&[event(4, W1, fails(FORM, 16, "DTEND;TZID="))]),
        "The form comes before the seconds, and the list has a wrong form. A fragment would read the first value first, whose seconds are 60.", "";
    "two-instances-in-one-key", IANA, [], ["| Another form than eight digits for a DATE", "except a list: a fragment reads a list value by value, and here a comma is a fault of the form"]
        => Rows(&[event(4, W1, fails(FORM, 14, "RECURRENCE-ID;TZID="))]),
        "Each value alone names an instance of the series, but a list is no key.", "";
    "leap-second-in-a-stamp", IANA, [], ["| The seconds are 60 |", "so a leap second is `Unsupported` in each of the five"]
        => Rows(&[event(4, W1, fails(LEAP, 13, "DTSTAMP:20250102T090060Z"))]),
        "It ends in Z and has the right form, and its seconds are 60.", "";
    "leap-second-in-a-key", IANA, [], ["| The seconds are 60 |"]
        => Rows(&[event(4, W1, fails(LEAP, 14, "RECURRENCE-ID;TZID="))]),
        "The form is right and the seconds are 60.", "";
    "leap-second-on-a-missing-date", IANA, [], ["| The seconds are 60 |", "They are, in this order"]
        => Rows(&[event(4, W1, fails(LEAP, 16, "DTEND;TZID="))]),
        "There is no February 30, but the seconds are asked first.", "";
    "second-61", IANA, [], ["| No such date or time, or the year 0000 |"]
        => Rows(&[event(4, W1, fails(NO_DATE, 15, "DTSTART;TZID="))]),
        "Only 60 is a leap second. 61 is no time.", "";
    "date-that-does-not-exist", IANA, [], ["| No such date or time, or the year 0000 |"]
        => Rows(&[event(4, W1, fails(NO_DATE, 14, "RECURRENCE-ID;TZID="))]),
        "2025 is no leap year and has no February 29.", "";
    "stamp-in-the-year-0", IANA, [], ["| No such date or time, or the year 0000 |"]
        => Rows(&[event(4, W1, fails(NO_DATE, 13, "DTSTAMP:0000"))]),
        "The first year is 0001.", "";

    // SEQUENCE and the choice between two overrides.
    "sequence-that-is-no-integer", IANA, [34], ["SEQUENCE is an optional sign and one or more digits", "| `IcalSequence` |"]
        => Rows(&[event(4, W1, fails(SEQUENCE, 14, "SEQUENCE:1.5"))]),
        "`.` is no digit.", "It counts as missing, and January 21 is moved.";
    "empty-sequence", IANA, [], ["SEQUENCE is an optional sign and one or more digits"]
        => Rows(&[event(4, W1, fails(SEQUENCE, 14, "SEQUENCE:"))]),
        "It has no digit.", "";
    "sequence-over-its-range", IANA, [], ["SEQUENCE is an optional sign and one or more digits"]
        => Rows(&[event(4, W1, fails(SEQUENCE, 14, "SEQUENCE:2147483648"))]),
        "One more than the largest value.", "";
    "negative-sequence", IANA, [], ["SEQUENCE is an optional sign and one or more digits"]
        => Rows(&[event(4, W1, fails(SEQUENCE, 14, "SEQUENCE:-3"))]),
        "The sign is legal and the value is below 0.", "";
    "sequences-with-signs", IANA, [], ["SEQUENCE is an optional sign and one or more digits", "RECURRENCE-ID, RANGE, DTSTART, DTEND or DUE"]
        => Rows(&[event(4, W1, MOVED)]),
        "`+0000000000002` is 2 and `-0` is 0. Both keys are January 21 08:30Z. The higher SEQUENCE counts, although the cancelled override comes last.", "";
    "largest-sequence", IANA, [], ["SEQUENCE is an optional sign and one or more digits"]
        => Rows(&[event(4, W1, MOVED)]),
        "2,147,483,647 is accepted and is higher than 2,147,483,646.", "";
    "missing-stamp-is-the-earliest", IANA, [42], ["A missing DTSTAMP is accepted (Choice 42) and [comes before any other]"]
        => Rows(&[event(4, W1, MOVED)]),
        "Both have the SEQUENCE 0. The first has a DTSTAMP in the year 1 and the last none, which is earlier than any. So the cancelled one is dropped.", "`Invalid`, since the last component has no DTSTAMP.";
    "later-stamp", IANA, [], ["RECURRENCE-ID, RANGE, DTSTART, DTEND or DUE"]
        => Rows(&[event(4, W1, MOVED)]),
        "January 3 is later than January 2, so the cancelled override that follows is dropped.", "";
    "last-of-equal-overrides", IANA, [], ["RECURRENCE-ID, RANGE, DTSTART, DTEND or DUE", "in the order of the stream"]
        => Rows(&[event(4, W1, LAST)]),
        "SEQUENCE and DTSTAMP are equal, so the last one in the stream counts. It has a UTC start on January 23 and five minutes.", "";

    // Overrides.
    "range-this-and-future", IANA, [], ["| RANGE | Read on RECURRENCE-ID", "RECURRENCE-ID, RANGE, DTSTART, DTEND or DUE"]
        => Rows(&[event(4, W1, RANGE)]),
        "From 17:30 to 10:00 on the next day are 16 h 30 min of clock reading. January 28 17:30 becomes January 29 10:00, 01:00Z, with the 90 minutes of the range.", "";
    "to-do-override-with-due", IANA, [], ["RECURRENCE-ID, RANGE, DTSTART, DTEND or DUE", "| DUE | refused | yes | refused |"]
        => Rows(&[todo(4, MOVED)]),
        "In an override of a to-do DUE has the place of DTEND.", "";
    "cancelled-override", IANA, [], ["An override is cancelled if its STATUS is"]
        => Rows(&[event(4, W1, WITHOUT_SECOND)]),
        "`cancelled` is CANCELLED in any case. January 21 does not occur, and neither does January 22.", "";
    "override-without-times", IANA, [], ["RECURRENCE-ID, RANGE, DTSTART, DTEND or DUE"]
        => Rows(&[event(4, W1, WEEKS)]),
        "The override changes a text. It starts at its key and has the length of the master.", "";
    "override-alone", IANA, [], ["key(c) = (the object of c, the type of c, the UID of c)", "The first override, in order, whose RECURRENCE-ID has a TZID"]
        => Rows(&[event(4, W1, ALONE)]),
        "No master is needed. The key gives the zone.", "";
    "every-instance-cancelled", IANA, [], ["An override is cancelled if its STATUS is"]
        => Rows(&[event(4, W1, Items(&[]))]),
        "The one instance is cancelled. The master is neither cancelled nor empty, so a query for starts answers `Exhausted` and not `KnownEmpty`.", "";
    "stamp-in-an-unknown-zone", IANA, [], ["A TZID on DTSTAMP is not handed on"]
        => Rows(&[event(4, W1, MOVED)]),
        "The TZID is skipped, so no zone is asked for and it does not meet the Z.", "";
};

const ZONES: &[Case] = cases! {
    // The resolver, the projection zone and the policy.
    "start-in-a-gap", IANA, [], ["Compiling a row takes a **resolver**"]
        => Rows(&[event(4, W1, Items(&[
            ("20250329T013000Z", "20250329T013000Z", "20250329T020000Z"),
            ("20250330T013000Z", "20250330T013000Z", "20250330T020000Z"),
            ("20250331T003000Z", "20250331T003000Z", "20250331T010000Z"),
        ]))]),
        "02:30 in Paris is 01:30Z on March 29. On March 30 it is missing and by the offset before the gap 01:30Z. On March 31 it is 00:30Z.", "";
    "start-in-a-gap-that-is-skipped", GAP_SKIP, [], ["Compiling a row takes a **resolver**"]
        => Rows(&[event(4, W1, Items(&[
            ("20250329T013000Z", "20250329T013000Z", "20250329T020000Z"),
            ("20250331T003000Z", "20250331T003000Z", "20250331T010000Z"),
            ("20250401T003000Z", "20250401T003000Z", "20250401T010000Z"),
        ]))]),
        "The policy of the caller skips March 30. A skipped label spends no COUNT, so April 1 is the third.", "";
    "zone-that-nobody-knows", IANA, [], ["* An unknown name is `MissingZone`", "A row does not affect the others"]
        => Rows(&[event(4, W1, fails(MissingZone, 4, BEGIN)), event(11, W2, OTHER)]),
        "Nowhere/Depot is no IANA name. The other event is not affected.", "";
    "zone-with-a-slash", IANA, [37], ["* The name is the decoded TZID"]
        => Rows(&[event(4, W1, fails(MissingZone, 4, BEGIN))]),
        "The name is `/Asia/Tokyo`, and the bundled data has none with a slash in front.", "January 14, 21 and 28 in Tokyo.";
    "zone-of-another-name", named(&[("Tokyo Standard Time", TOKYO)]), [38], ["* The zone is used whatever its own name is"]
        => Rows(&[event(4, W1, MOVED)]),
        "The resolver gives the zone Asia/Tokyo for the name of Windows. The override has the same name, so it has the basis of the master.", "`MissingZone` on line 4.";
    "two-names-of-one-zone", named(&[("East", TOKYO), ("Sunrise", TOKYO)]), [], ["| Supply the zone of a DTEND"]
        => Rows(&[event(4, W1, WEEKS)]),
        "DTSTART and DTEND have two names. Each is asked for by itself, and the end is in the zone of its own name.", "";
    "resolver-with-another-error", named(&[("Depot", Answer::Fails(OutOfRange))]), [], ["The resolver has one operation", "* An unknown name is `MissingZone`"]
        => Rows(&[event(4, W1, fails(OutOfRange, 4, BEGIN)), event(11, W2, OTHER)]),
        "An error of the resolver other than `MissingZone` is the error of the row, here `OutOfRange`.", "";
    "floating-start", IN_TOKYO, [], ["* Values without a TZID and without `Z`, and DATE values"]
        => Rows(&[event(4, W1, ONE)]),
        "17:30 in the projection zone Tokyo is 08:30Z.", "";
    "floating-start-without-a-zone", IANA, [], ["* Values without a TZID and without `Z`, and DATE values"]
        => Rows(&[event(4, W1, fails(MissingZone, 4, BEGIN))]),
        "No projection zone is given.", "";
    "date-without-a-zone", IANA, [], ["* Values without a TZID and without `Z`, and DATE values"]
        => Rows(&[event(4, W1, fails(MissingZone, 4, BEGIN))]),
        "A DATE needs the projection zone too.", "";
    "unknown-zone-after-the-fragment", IANA, [], ["**The master**, unless it is undated"]
        => Rows(&[event(4, W1, fails(Invalid("UntilType"), 4, BEGIN))]),
        "The zone is unknown, and UNTIL is a DATE. The faults of the fragment come before those of the zone.", "";
    "unknown-zone-before-the-ends", IANA, [], ["**The master**, unless it is undated"]
        => Rows(&[event(4, W1, fails(MissingZone, 4, BEGIN))]),
        "DTEND is half an hour before DTSTART. Zoned values are compared when compiled, after the zone was asked for.", "";
    "cancelled-master-in-an-unknown-zone", IANA, [], ["**The master**, unless it is undated"]
        => Rows(&[event(4, W1, fails(MissingZone, 4, BEGIN))]),
        "A cancelled master is compiled like any other, and only an undated one is not. Its faults are reported.", "";
    "zoned-override-of-a-utc-master", IANA, [], ["**Which zone a row uses.**"]
        => Rows(&[event(4, W1, fails(BASES, 10, BEGIN))]),
        "The master is in UTC and the key in Tokyo. The key names the instant of the master, January 14 08:30Z, but only a zoned master takes values of a second basis. The first key is the first value compared, a fault of the override on line 10.", "";

    // A row without a master.
    "key-names-the-zone-before-a-start", IANA, [], ["The first override, in order, whose RECURRENCE-ID has a TZID", "**Which zone a row uses.**"]
        => Rows(&[event(4, W1, Items(&[
            ("20250121T083000Z", "20250122T010000Z", "20250122T010000Z"),
            ("20250128T083000Z", "20250128T083000Z", "20250128T083000Z"),
        ]))]),
        "The first override has a UTC key and a start in Seoul. The second has a key in Tokyo. Every key is read before any start, so the zone is Tokyo, and the start in Seoul has its own zone: 10:00 is 01:00Z. Neither has an end or a master, so both have zero length.", "";
    "floating-key-alone", IN_TOKYO, [], ["Else, if one of the keys is floating or a DATE"]
        => Rows(&[event(4, W1, ALONE)]),
        "The key is floating, so the zone is the projection zone. The readings are those of the override in Tokyo.", "";
    "start-names-the-zone", IANA, [], ["Else every key is in UTC", "4. Else there is no zone"]
        => Rows(&[event(4, W1, Items(&[("20250328T110000Z", "20250329T110000Z", "20250330T100000Z")]))]),
        "The key is in UTC, so the start names Paris. March 29 12:00 is 11:00Z. One day later 12:00 is by +02:00 10:00Z, 23 hours after the start.", "";
    "end-names-the-zone", IANA, [], ["Else every key is in UTC"]
        => Rows(&[event(4, W1, Items(&[
            ("20250328T110000Z", "20250328T110000Z", "20250328T123000Z"),
            ("20250329T110000Z", "20250329T110000Z", "20250330T100000Z"),
        ]))]),
        "Both keys are in UTC and there is no DTSTART. The DTEND of the first override names Paris: 13:30 is 12:30Z. The day of the second is then a day in Paris, from 12:00 to 12:00, 23 hours.", "";
    "no-zone-at-all", IANA, [], ["Else there is no zone"]
        => Rows(&[event(4, W1, Items(&[("20250328T110000Z", "20250329T110000Z", "20250330T110000Z")]))]),
        "Every value is in UTC, where a day has 24 hours.", "";
    "cancelled-start-names-no-zone", IANA, [], ["Else every key is in UTC", "* **Step 5 there**, for every override that is kept and not cancelled"]
        => Rows(&[event(4, W1, Items(&[("20250329T110000Z", "20250329T110000Z", "20250330T110000Z")]))]),
        "The start in the unknown zone is one of a cancelled override and is not read. No other value has a TZID, so the day of the second override is one of UTC.", "";
    "second-key-in-an-unknown-zone", IANA, [], ["The zone is asked for when the basis of that value is checked"]
        => Rows(&[event(4, W1, fails(MissingZone, 9, BEGIN))]),
        "The first key is in UTC and needs no zone. The second names Nowhere/Depot and is the first that needs it, so its BEGIN line has the fault.", "";
    "date-key-and-a-key-in-an-unknown-zone", IN_TOKYO, [], ["The zone is asked for when the basis of that value is checked"]
        => Rows(&[event(4, W1, fails(BASES, 9, BEGIN))]),
        "The first key is a DATE. The second is compared with it before its zone is asked for, and a zoned value is no DATE.", "";
    "utc-start-and-an-end-in-an-unknown-zone", IANA, [], ["The zone is asked for when the basis of that value is checked", "the lines of DTSTART, then those of DTEND and DUE together"]
        => Rows(&[event(4, W1, fails(MissingZone, 4, BEGIN))]),
        "The key and the start are in UTC. The end can have a zone, but nobody knows this one.", "";
    "utc-start-and-zoned-end-without-a-master", IANA, [], ["The first override, in order, whose RECURRENCE-ID has a TZID"]
        => Rows(&[event(4, W1, Items(&[
            CHANGED,
            ("20250128T083000Z", "20250128T083000Z", "20250128T083000Z"),
        ]))]),
        "The second key names Tokyo, so the series is in that zone. The first override is from 01:00Z to 11:30 in Tokyo, 02:30Z. The second has no time of its own and there is no master, so it is at its key with zero length.", "";
};

const ORDER: &[Case] = cases! {
    // Steps 1 to 3.
    "one-bad-event-of-three", IANA, [], ["A row does not affect the others", "A fault is an error and a line"]
        => Rows(&[event(4, W1, fails(LINE, 9, "Room 4")), event(11, W2, Items(&[("20250205T110000Z", "20250205T110000Z", "20250205T110000Z")])), event(17, W3, OTHER)]),
        "The first event has a malformed line. The second has a DURATION of zero and so no length. It is given, and so is the third.", "";
    "stream-fault-after-a-row-fault", IANA, [], ["The first one ends the reading, and the stream gives no rows"]
        => Stream((LINE, 11, "X_NOTE:1")),
        "Line 9 is a fault of a row, which does not end the reading. Line 11 is malformed directly in the object and fails the stream, so there is no row.", "";
    "repeated-status-before-a-bad-rule", IANA, [15], ["for UID and STATUS, another value"]
        => Rows(&[event(4, W1, fails(Invalid("UntilType"), 4, BEGIN))]),
        "The two STATUS lines have one value and are no fault. The UNTIL on line 9 is a DATE on a zoned start.", "The same.";
    "override-line-before-the-master", IANA, [32], ["**The lines.** The components are taken in order", "the other faults of one line, for UID and STATUS"]
        => Rows(&[event(4, W1, fails(PARAMETER, 17, "STATUS;X-A:"))]),
        "The lines of all components come before the fragment of the master, whose UNTIL is a DATE.", "`Invalid(UntilType)` for line 9.";
    "malformed-line-before-the-missing-uid", IANA, [], ["The UID of a component is **known**"]
        => Rows(&[event(4, "", fails(LINE, 8, "Room 4"))]),
        "That the event has no UID is no fault. Its malformed line is.", "";
    "two-masters", IANA, [29], ["**A second master.**", "| `IcalMaster` |"]
        => Rows(&[event(4, W1, fails(MASTERS, 10, BEGIN))]),
        "Neither component has a RECURRENCE-ID. The second begins on line 10.", "SEQUENCE and DTSTAMP are equal, so the last counts: February 10 at 08:30Z.";
    "two-masters-and-a-bad-line", IANA, [], ["The first fault in these steps"]
        => Rows(&[event(4, W1, fails(LINE, 14, "Room 4"))]),
        "The malformed line is a fault of step 1, the second master one of step 2, although it begins earlier.", "";
    "two-masters-and-a-bad-rule", IANA, [], ["The first fault in these steps"]
        => Rows(&[event(4, W1, fails(MASTERS, 10, BEGIN))]),
        "The first event is sound, with zero length. The second is a second master.", "";
    "two-undated-to-dos", IANA, [], ["**A second master.**"]
        => Rows(&[todo(4, fails(MASTERS, 8, "BEGIN:VTODO"))]),
        "Both are undated, but neither has a RECURRENCE-ID.", "";
    "master-before-the-overrides", IANA, [], ["**The overrides**, by steps 2 to 5"]
        => Rows(&[event(4, W1, fails(FORM, 14, "RECURRENCE-ID;TZID="))]),
        "The DTEND of the master equals its DTSTART, which is zero length and no fault. The bad key on line 14 is.", "";

    // The key, SEQUENCE and DTSTAMP of each override.
    "key-parameters-before-the-range", IANA, [], ["the faults of one line of the first RECURRENCE-ID"]
        => Rows(&[event(4, W1, fails(EMPTY, 14, "RECURRENCE-ID;RANGE=NEXT"))]),
        "RANGE=NEXT is a bad value, but the parameters are read first, and TZID is empty.", "";
    "range-this-and-prior", IANA, [], ["a bad RANGE value", "Every other fault of an override, with that of its RANGE"]
        => Rows(&[event(4, W1, fails(Unsupported("Parameter"), 11, BEGIN))]),
        "THISANDPRIOR is refused by the profile of overrides. The fault of a RANGE names the BEGIN line.", "";
    "unknown-range-before-a-rule", IANA, [], ["a bad RANGE value"]
        => Rows(&[event(4, W1, fails(PARAMETER, 11, BEGIN))]),
        "NEXT is no value of RANGE. The RRULE of the override is asked for after it.", "";
    "rdate-before-the-value-of-the-key", IANA, [], ["an RRULE, RDATE, EXDATE or EXRULE", "EXRULE is examined like a skipped property"]
        => Rows(&[event(4, W1, fails(PROPERTY, 11, BEGIN))]),
        "The key is no date-time, but the RDATE comes first. `RDATE;=` has a broken parameter and no `:`, which is no fault in an override.", "";
    "exdate-in-a-cancelled-override", IANA, [], ["* **Step 3 there**, for every override, a cancelled or dropped one included", "an RRULE, RDATE, EXDATE or EXRULE"]
        => Rows(&[event(4, W1, fails(PROPERTY, 11, BEGIN))]),
        "A cancelled override may not have an EXDATE either. Its control character is no fault.", "";
    "basis-of-the-key-before-a-second-key", IANA, [], ["the value of the key, its basis"]
        => Rows(&[event(4, W1, fails(BASES, 11, BEGIN))]),
        "The first key is in Seoul and the master in Tokyo. The second RECURRENCE-ID on line 15 comes after that.", "";
    "control-in-a-second-key", IANA, [], ["a second RECURRENCE-ID", "the line is malformed, or has a control character"]
        => Rows(&[event(4, W1, fails(LINE, 15, "RECURRENCE-ID:"))]),
        "Line 15 repeats line 14 and has the octet 01. Among the faults of one line the control character comes first.", "";
    "bad-parameters-in-a-second-key", IANA, [], ["a second RECURRENCE-ID"]
        => Rows(&[event(4, W1, fails(REPEATED, 15, "RECURRENCE-ID;RANGE:x"))]),
        "RANGE has no `=` and the value is no date, but neither is read in a second key.", "";
    "two-keys", IANA, [15], ["a second RECURRENCE-ID", "it occurs a second time"]
        => Rows(&[event(4, W1, fails(REPEATED, 15, "RECURRENCE-ID:"))]),
        "Both name one instant. The bad DTSTART on line 16 is a fault of a later step.", "The last one counts. Then the DTSTART on line 16 is `Invalid(DateTimeSyntax)`.";
    "second-key-before-the-label", GAP_ERROR, [], ["a second RECURRENCE-ID"]
        => Rows(&[event(4, W1, fails(REPEATED, 15, "RECURRENCE-ID:"))]),
        "The first key is 02:30 on March 30 in Paris, which is missing. Its label is resolved after the second key is seen. The master at 12:00 has no missing label.", "";
    "label-of-the-key-before-the-sequence", GAP_ERROR, [], ["the label of the key", "Every other fault of an override, with that of its RANGE"]
        => Rows(&[event(4, W1, fails(MissingTime, 11, BEGIN))]),
        "02:30 on March 30 is missing in Paris, and the policy makes that an error. SEQUENCE is asked later, although its line is first. A label is no value, so the BEGIN line has the fault.", "";
    "sequence-before-the-stamp", IANA, [], ["SEQUENCE, then DTSTAMP"]
        => Rows(&[event(4, W1, fails(SEQUENCE, 14, "SEQUENCE:x"))]),
        "DTSTAMP is faulty too and stands on line 13, but SEQUENCE is asked first.", "";
    "sequence-twice", IANA, [66], ["SEQUENCE, then DTSTAMP", "SEQUENCE is an optional sign"]
        => Rows(&[event(4, W1, MOVED)]),
        "Both lines have the value 1, so they are one.", "The series fails with `Invalid(IcalRepeated)` on line 15.";
    "bad-sequence-before-its-repetition", IANA, [], ["SEQUENCE, then DTSTAMP"]
        => Rows(&[event(4, W1, fails(SEQUENCE, 14, "SEQUENCE:x"))]),
        "The value on line 14 is no integer. The other SEQUENCE on line 15 does not replace it.", "";
    "stamp-of-a-dropped-override", IANA, [], ["* **Step 3 there**, for every override, a cancelled or dropped one included"]
        => Rows(&[event(4, W1, fails(NOT_UTC, 13, "DTSTAMP:20250102"))]),
        "The second override has the higher SEQUENCE, so the first is dropped. Its DTSTAMP is read before that.", "";
    "first-override-is-finished-first", IANA, [], ["Steps 3 and 5 there each take one override after the other"]
        => Rows(&[event(4, W1, fails(SEQUENCE, 14, "SEQUENCE:x"))]),
        "SEQUENCE is the last thing asked of the first override. The empty TZID in the key of the second comes after it.", "";
    "keys-before-starts", IANA, [], ["Steps 3 and 5 there each take one override after the other"]
        => Rows(&[event(4, W1, fails(SEQUENCE, 22, "SEQUENCE:x"))]),
        "The DTSTART of the first override is a fault of step 5 there. The SEQUENCE of the second is one of step 3.", "";

    // The dates of each override.
    "start-twice", IANA, [15], ["the lines of DTSTART, then those of DTEND and DUE together", "A fault of one line, a repeated property included"]
        => Rows(&[event(4, W1, fails(REPEATED, 16, "DTSTART;TZID="))]),
        "Line 16 repeats line 15, with the same value.", "The last one counts, and January 21 is moved.";
    "start-before-the-end", IANA, [], ["the lines of DTSTART, then those of DTEND and DUE together"]
        => Rows(&[event(4, W1, fails(EMPTY, 16, "DTSTART;TZID=:"))]),
        "DTEND with its faulty VALUE is on line 15, but DTSTART is asked first.", "";
    "end-before-the-duration", IANA, [], ["the lines of DTSTART, then those of DTEND and DUE together"]
        => Rows(&[event(4, W1, fails(FORM, 16, "DTEND;TZID="))]),
        "`later` in DTEND comes before `soon` in DURATION, whatever the order of the lines.", "";
    "basis-of-the-end-before-a-second-end", IANA, [], ["the lines of DTSTART, then those of DTEND and DUE together"]
        => Rows(&[event(4, W1, fails(REPEATED, 17, "DTEND;TZID=Asia/Tokyo"))]),
        "The DTEND on line 16 can be in Seoul. Line 17 repeats it.", "";
    "utc-start-and-zoned-end", IANA, [], ["**Which zone a row uses.**"]
        => Rows(&[event(4, W1, MOVED)]),
        "The start is 01:00Z and the end 11:30 in Tokyo, 02:30Z.", "";
    "utc-start-and-end", IANA, [], ["RECURRENCE-ID, RANGE, DTSTART, DTEND or DUE"]
        => Rows(&[event(4, W1, MOVED)]),
        "Both are in UTC, 01:00Z and 02:30Z.", "";
    "end-and-duration-in-an-override", IANA, [], ["the comparisons and labels that are listed there"]
        => Rows(&[event(4, W1, fails(INVALID, 11, BEGIN))]),
        "Both are sound and agree on 90 minutes, but only one may stand. That is no fault of one line.", "";
    "negative-duration-and-an-end", IANA, [], ["A negative DURATION is a fault of its value"]
        => Rows(&[event(4, W1, fails(INVALID, 17, "DURATION:-PT5M"))]),
        "The value is asked before DTEND together with DURATION. It names its own line.", "";
    "override-that-ends-when-it-starts", IANA, [], ["the comparisons and labels that are listed there"]
        => Rows(&[event(4, W1, Items(&[
            FIRST,
            ("20250121T083000Z", "20250122T010000Z", "20250122T010000Z"),
            THIRD,
        ]))]),
        "Start and end are January 22 10:00 in Tokyo, 01:00Z. The instance has zero length. January 28 keeps the 45 minutes of the master.", "";
    "date-end-on-a-missing-midnight", CAIRO_GAP_ERROR, [], ["the comparisons and labels that are listed there"]
        => Rows(&[event(4, W1, Items(&[
            ("20250422T220000Z", "20250422T220000Z", "20250424T220000Z"),
            ("20250429T210000Z", "20250429T210000Z", "20250430T210000Z"),
        ]))]),
        "In Cairo midnight of April 25 is missing, and the policy makes a missing label an error. The DATE DTEND of the override is no label. It gives two days from April 23, and that end takes the offset before the gap, +02:00: April 24 22:00Z. April 30 has +03:00 and lasts one day.", "";
    "hours-on-a-date", IN_TOKYO, [], ["the comparisons and labels that are listed there"]
        => Rows(&[event(4, W1, fails(INVALID, 11, BEGIN))]),
        "`PT5H` is a sound value, but the start is the key, a DATE, and takes days or weeks only. That is seen after the lines, so it names the BEGIN line and not line 15.", "";
    "dates-of-a-dropped-override", IANA, [], ["A dropped or a cancelled override reports nothing of step 5"]
        => Rows(&[event(4, W1, LAST)]),
        "The first override has the SEQUENCE 0 and is dropped for the second. Its empty TZID, its DUE in an event and the control character there are not reported.", "";
    "due-in-a-cancelled-override", IANA, [], ["A dropped or a cancelled override reports nothing of step 5"]
        => Rows(&[event(4, W1, WITHOUT_SECOND)]),
        "An event cannot have DUE, but in an override that waits for step 5 there, which a cancelled one does not reach. The same holds for its control character.", "";
    "due-in-an-override", IANA, [14], ["the lines of DTSTART, then those of DTEND and DUE together", "its component cannot have it"]
        => Rows(&[event(4, W1, fails(REFUSED, 16, "DUE;TZID="))]),
        "The override is not cancelled, so its DUE is a fault.", "DUE is skipped, and the override has no length: January 22 01:00Z to 01:00Z.";
    "malformed-start-of-a-cancelled-override", IANA, [], ["the first two faults of one line, for every property"]
        => Rows(&[event(4, W1, fails(LINE, 15, "DTSTART"))]),
        "Line 15 is the name alone. A malformed line is a fault of step 1, in a cancelled override too.", "";
    "control-in-the-start-of-an-override", IANA, [], ["the lines of DTSTART, then those of DTEND and DUE together", "the line is malformed, or has a control character"]
        => Rows(&[event(4, W1, fails(LINE, 15, "DTSTART;TZID="))]),
        "The control character is reported in step 4, before the form of the value.", "";

    // Queries.
    "to-do-that-ended-when-the-window-begins", during("20250114T091500Z", "20250114T100000Z"), [], ["A to-do is found by [the overlap query]"]
        => Rows(&[todo(4, Items(&[]))]),
        "The to-do ends at 09:15Z, where the window begins. An end is not part of the time.", "";
    "endless-rule", during("20250121T083000Z", "20250121T083003Z"), [], ["It does not enumerate the master"]
        => Rows(&[event(4, W1, Items(&[
            ("20250121T083000Z", "20250121T083000Z", "20250121T083000Z"),
            ("20250121T083002Z", "20250121T083002Z", "20250121T083002Z"),
        ]))]),
        "An event without a length occurs every second from January 1 without an end. The instance of 08:30:01Z is cancelled, and 08:30:03Z is after the window.", "";
};

/// Lines 1 to 3 of a file here, 62 octets.
const HEAD: &str = "BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//Written//EN\r\n";
/// Lines 4 to 8 of [`ONE`], 102 octets.
const EVENT: &str = "BEGIN:VEVENT\r\nUID:w1@example.com\r\nDTSTAMP:20250102T090000Z\r\nDTSTART:20250114T083000Z\r\nDURATION:PT45M\r\n";
/// 12 octets.
const END_EVENT: &str = "END:VEVENT\r\n";
/// 15 octets.
const END: &str = "END:VCALENDAR\r\n";
/// 26 octets.
const NO_UID_EVENT: &str = "BEGIN:VEVENT\r\nEND:VEVENT\r\n";
/// Lines 4 to 10 of [`WEEKS`], 14 + 20 + 26 + 41 + 39 + 27 + 12 = 179 octets.
const WEEKS_EVENT: &str = "BEGIN:VEVENT\r\nUID:w1@example.com\r\nDTSTAMP:20250102T090000Z\r\nDTSTART;TZID=Asia/Tokyo:20250114T173000\r\nDTEND;TZID=Asia/Tokyo:20250114T181500\r\nRRULE:FREQ=WEEKLY;COUNT=3\r\nEND:VEVENT\r\n";
/// Lines 11 to 17 of [`MOVED`], 14 + 20 + 26 + 47 + 41 + 39 + 12 = 199 octets.
const OVERRIDE: &str = "BEGIN:VEVENT\r\nUID:w1@example.com\r\nDTSTAMP:20250102T090000Z\r\nRECURRENCE-ID;TZID=Asia/Tokyo:20250121T173000\r\nDTSTART;TZID=Asia/Tokyo:20250122T100000\r\nDTEND;TZID=Asia/Tokyo:20250122T113000\r\nEND:VEVENT\r\n";
/// Five lines, 96 octets.
const CANCELLED: &str = "BEGIN:VEVENT\r\nUID:w1@example.com\r\nRECURRENCE-ID:20250121T083000Z\r\nSTATUS:CANCELLED\r\nEND:VEVENT\r\n";
/// BEGIN and UID, 34 octets.
const OPEN: &str = "BEGIN:VEVENT\r\nUID:w1@example.com\r\n";
/// Six lines, 114 octets.
const OTHER_EVENT: &str = "BEGIN:VEVENT\r\nUID:w2@example.com\r\nDTSTAMP:20250102T090000Z\r\nDTSTART:20250205T110000Z\r\nDURATION:PT10M\r\nEND:VEVENT\r\n";

/// Most files are [`ONE`] with an RRULE on line 9, or a DATE with one on line 8.
const RULES: &[Case] = cases! {
    "rule-after-all-lines", IANA, [], ["The value of the RRULE is read after all lines"]
        => Rows(&[event(4, W1, fails(FORM, 4, BEGIN))]),
        "EXDATE on line 10 has a bad form. The unknown frequency on line 9 is a fault of the rule, which is read after all lines.", "";
    "rule-before-the-missing-start", IANA, [], ["The value of the RRULE is read after all lines"]
        => Rows(&[event(4, W1, fails(Invalid("Frequency"), 4, BEGIN))]),
        "There is no DTSTART. A fault in the value of the rule comes before that.", "";
    "rule-outside-ascii", IANA, [], ["1. A value over 65,536 bytes"]
        => Rows(&[event(4, W1, fails(Invalid("NonAsciiRule"), 4, BEGIN))]),
        "The value has C3 89. That is asked before the parts, one of which is an unknown frequency, and before the blank.", "";
    "rule-without-a-value", IANA, [], ["| No `=`."]
        => Rows(&[event(4, W1, fails(Invalid("RulePart"), 4, BEGIN))]),
        "An empty value is one part without `=`.", "";
    "rule-that-ends-with-a-semicolon", during("20250114T000000Z", "20250115T000000Z"), [], ["One `;` at the end of the value is ignored"]
        => Rows(&[event(4, W1, Items(&[FIRST]))]),
        "The `;` is ignored, and `FREQ=DAILY` is left. In the window it gives January 14 alone.", "";
    "rule-part-without-a-value", IANA, [], ["| Nothing before or after the `=` |"]
        => Rows(&[event(4, W1, fails(Invalid("EmptyRulePart"), 4, BEGIN))]),
        "BYHOUR has nothing after its `=`. That comes before the items of its list.", "";
    "unknown-rule-part-before-a-bad-count", IANA, [], ["2. The parts, from left to right", "| An unknown name |"]
        => Rows(&[event(4, W1, fails(Unsupported("RulePart"), 4, BEGIN))]),
        "BYEASTER is unknown. The parts are taken from the left, so the bad COUNT after it is not reached.", "";
    "bad-count-before-an-unknown-rule-part", IANA, [], ["2. The parts, from left to right", "| COUNT or INTERVAL that is no integer"]
        => Rows(&[event(4, W1, fails(Invalid("PositiveInteger"), 4, BEGIN))]),
        "COUNT stands on the left and `x` is no integer. Its value is read before the next part.", "";
    "unknown-frequency", IANA, [], ["| FREQ with an unknown value |"]
        => Rows(&[event(4, W1, fails(Invalid("Frequency"), 4, BEGIN))]),
        "FORTNIGHTLY is no frequency.", "";
    "count-with-a-sign", IANA, [], ["| COUNT or INTERVAL that is no integer"]
        => Rows(&[event(4, W1, fails(Invalid("PositiveInteger"), 4, BEGIN))]),
        "COUNT has digits alone. A sign is outside its grammar.", "";
    "interval-with-a-sign", IANA, [], ["| COUNT or INTERVAL that is no integer"]
        => Rows(&[event(4, W1, fails(Invalid("PositiveInteger"), 4, BEGIN))]),
        "INTERVAL has digits alone too. Without the sign the rule would be sound.", "";
    "blank-elsewhere-in-a-bad-rule", IANA, [], ["If this fault is an `Invalid` one", "| COUNT or INTERVAL that is no integer"]
        => Rows(&[event(4, W1, fails(Invalid("RuleWhitespace"), 4, BEGIN))]),
        "INTERVAL=0 is the first fault and an `Invalid` one. The blank stands in WKST, a later part, and still changes the error.", "";
    "blank-after-an-unknown-rule-part", IANA, [], ["If this fault is an `Invalid` one", "| An unknown name |"]
        => Rows(&[event(4, W1, fails(Unsupported("RulePart"), 4, BEGIN))]),
        "The first fault is an unknown name, which is `Unsupported`. The blank at the end changes nothing.", "";
    "empty-item-in-days-of-the-month", IANA, [], ["The items of a list are read from left to right", "| BYMONTH, BYMONTHDAY, BYWEEKNO, or the number in BYDAY |"]
        => Rows(&[event(4, W1, fails(Invalid("SelectorRange"), 4, BEGIN))]),
        "14 is sound. The empty item is a fault of the range and comes before `x`, a fault of the form.", "";
    "empty-item-in-hours", IANA, [], ["The items of a list are read from left to right", "| BYHOUR, BYMINUTE, BYSECOND |"]
        => Rows(&[event(4, W1, fails(Invalid("ClockRange"), 4, BEGIN))]),
        "An empty item follows the comma.", "";
    "empty-item-in-positions", IANA, [], ["The items of a list are read from left to right", "| BYYEARDAY, BYSETPOS |"]
        => Rows(&[event(4, W1, fails(Invalid("OrdinalRange"), 4, BEGIN))]),
        "An empty item follows the comma.", "";
    "empty-item-in-weekdays", IANA, [], ["The items of a list are read from left to right", "| The day in BYDAY, also a missing one"]
        => Rows(&[event(4, W1, fails(Invalid("Weekday"), 4, BEGIN))]),
        "The empty item between TU and WE has no day.", "";
    "one-letter-in-weekdays", IANA, [], ["The items of a list are read from left to right", "| The day in BYDAY, also a missing one"]
        => Rows(&[event(4, W1, fails(Invalid("Weekday"), 4, BEGIN))]),
        "`W` is too short for a day.", "";
    "sign-alone-in-days-of-the-month", IANA, [], ["The items of a list are read from left to right", "| BYMONTH, BYMONTHDAY, BYWEEKNO, or the number in BYDAY |"]
        => Rows(&[event(4, W1, fails(Invalid("SelectorRange"), 4, BEGIN))]),
        "BYMONTHDAY can have a sign, so a sign without a digit is a fault of the range.", "";
    "sign-alone-in-weeks", IANA, [], ["The items of a list are read from left to right", "| BYMONTH, BYMONTHDAY, BYWEEKNO, or the number in BYDAY |"]
        => Rows(&[event(4, W1, fails(Invalid("SelectorRange"), 4, BEGIN))]),
        "BYWEEKNO can have a sign too.", "";
    "sign-alone-in-positions", IANA, [], ["The items of a list are read from left to right", "| BYYEARDAY, BYSETPOS |"]
        => Rows(&[event(4, W1, fails(Invalid("OrdinalRange"), 4, BEGIN))]),
        "BYSETPOS can have a sign too.", "";
    "sign-alone-in-weekdays", IANA, [], ["The items of a list are read from left to right", "| BYMONTH, BYMONTHDAY, BYWEEKNO, or the number in BYDAY |"]
        => Rows(&[event(4, W1, fails(Invalid("SelectorRange"), 4, BEGIN))]),
        "TU is a day. Its number is a sign without a digit.", "";
    "sign-alone-in-months", IANA, [], ["The items of a list are read from left to right", "| BYMONTH, BYMONTHDAY, BYWEEKNO, or the number in BYDAY |"]
        => Rows(&[event(4, W1, fails(Invalid("SelectorSyntax"), 4, BEGIN))]),
        "BYMONTH has no sign, so `-` is a fault of the form.", "";
    "month-with-a-sign", IANA, [], ["| BYMONTH, BYMONTHDAY, BYWEEKNO, or the number in BYDAY |", "The items of a list are read from left to right"]
        => Rows(&[event(4, W1, fails(Invalid("SelectorSyntax"), 4, BEGIN))]),
        "BYMONTH has no sign, so `+1` is a fault of the form. The month 1 is that of the start.", "";
    "sign-alone-in-minutes", IANA, [], ["The items of a list are read from left to right"]
        => Rows(&[event(4, W1, fails(Invalid("ClockSyntax"), 4, BEGIN))]),
        "BYMINUTE has no sign. A sign without a digit is a fault of its form and not of its range.", "";
    "second-with-a-sign", IANA, [], ["| BYHOUR, BYMINUTE, BYSECOND |", "The items of a list are read from left to right"]
        => Rows(&[event(4, W1, fails(Invalid("ClockSyntax"), 4, BEGIN))]),
        "BYSECOND has no sign, so `+0` is a fault of the form. The second 0 is that of the start.", "";
    "weekday-before-its-number", IANA, [], ["The items of a list are read from left to right", "| The day in BYDAY, also a missing one"]
        => Rows(&[event(4, W1, fails(Invalid("Weekday"), 4, BEGIN))]),
        "ZZ is no day. 99 is out of range too, but the day is read first.", "";
    "number-of-a-weekday-out-of-range", IANA, [], ["| BYMONTH, BYMONTHDAY, BYWEEKNO, or the number in BYDAY |"]
        => Rows(&[event(4, W1, fails(Invalid("SelectorRange"), 4, BEGIN))]),
        "No year has 54 Tuesdays.", "";
    "letters-before-a-weekday", IANA, [], ["| BYMONTH, BYMONTHDAY, BYWEEKNO, or the number in BYDAY |"]
        => Rows(&[event(4, W1, fails(Invalid("SelectorSyntax"), 4, BEGIN))]),
        "TU is a day, and `x` is no number.", "";
    "range-before-syntax-in-a-list", IANA, [], ["The items of a list are read from left to right", "| BYMONTH, BYMONTHDAY, BYWEEKNO, or the number in BYDAY |"]
        => Rows(&[event(4, W1, fails(Invalid("SelectorRange"), 4, BEGIN))]),
        "32 is no day of a month. It stands before `x`.", "";
    "syntax-before-range-in-a-list", IANA, [], ["The items of a list are read from left to right", "| BYMONTH, BYMONTHDAY, BYWEEKNO, or the number in BYDAY |"]
        => Rows(&[event(4, W1, fails(Invalid("SelectorSyntax"), 4, BEGIN))]),
        "`x` stands before 32.", "";
    "range-before-syntax-in-days-of-the-year", IANA, [], ["The items of a list are read from left to right", "| BYYEARDAY, BYSETPOS |"]
        => Rows(&[event(4, W1, fails(Invalid("OrdinalRange"), 4, BEGIN))]),
        "No year has 367 days. The item stands before `x`.", "";
    "syntax-before-range-in-days-of-the-year", IANA, [], ["The items of a list are read from left to right", "| BYYEARDAY, BYSETPOS |"]
        => Rows(&[event(4, W1, fails(Invalid("OrdinalSyntax"), 4, BEGIN))]),
        "`x` stands before 367.", "";
    "leap-second-before-a-bad-second", IANA, [], ["The items of a list are read from left to right", "| BYHOUR, BYMINUTE, BYSECOND |"]
        => Rows(&[event(4, W1, fails(LEAP, 4, BEGIN))]),
        "60 stands before `x`, and the start is a time.", "";
    "bad-second-before-a-leap-second", IANA, [], ["The items of a list are read from left to right", "| BYHOUR, BYMINUTE, BYSECOND |"]
        => Rows(&[event(4, W1, fails(Invalid("ClockSyntax"), 4, BEGIN))]),
        "`x` stands before 60.", "";
    "start-of-the-week-of-two-letters", IANA, [], ["| The day in BYDAY, also a missing one"]
        => Rows(&[event(4, W1, fails(Invalid("Weekday"), 4, BEGIN))]),
        "XY has two letters and is no day.", "";
    "start-of-the-week-of-three-letters", IANA, [], ["| WKST of another length |"]
        => Rows(&[event(4, W1, fails(Invalid("WeekStart"), 4, BEGIN))]),
        "MON has three letters.", "";
    "until-on-no-date", IANA, [], ["| UNTIL | As a date of DTSTART"]
        => Rows(&[event(4, W1, fails(NO_DATE, 4, BEGIN))]),
        "There is no February 30.", "";
    "until-in-a-leap-second", IANA, [], ["| UNTIL | As a date of DTSTART"]
        => Rows(&[event(4, W1, fails(LEAP, 4, BEGIN))]),
        "The second is 60.", "";
    "until-without-its-form-on-a-date", IN_TOKYO, [], ["| UNTIL | As a date of DTSTART"]
        => Rows(&[event(4, W1, fails(FORM, 4, BEGIN))]),
        "2025 has neither form. On a DATE start the error is still that of a date-time.", "";
    "rule-part-twice", IANA, [], ["| A name that occurs a second time |"]
        => Rows(&[event(4, W1, fails(Invalid("DuplicateRulePart"), 4, BEGIN))]),
        "`count` is COUNT, in another case.", "";
    "bad-value-before-its-repetition", IANA, [], ["2. The parts, from left to right", "| A name that occurs a second time |"]
        => Rows(&[event(4, W1, fails(Invalid("PositiveInteger"), 4, BEGIN))]),
        "The second COUNT is 0. Its value is read before the repetition is seen.", "";
    "no-frequency-before-a-combination", IANA, [], ["3. No FREQ"]
        => Rows(&[event(4, W1, fails(Invalid("MissingFrequency"), 4, BEGIN))]),
        "COUNT with UNTIL and BYSETPOS alone are refused combinations. The missing FREQ comes before them.", "";
    "count-and-until-before-a-day-of-the-month", IANA, [], ["4. A refused combination"]
        => Rows(&[event(4, W1, fails(Invalid("CountWithUntil"), 4, BEGIN))]),
        "BYMONTHDAY with WEEKLY is refused too, and stands between the two bounds. COUNT with UNTIL is the first combination.", "";
    "day-of-the-month-before-a-numbered-weekday", IANA, [], ["4. A refused combination"]
        => Rows(&[event(4, W1, fails(Invalid("WeeklyMonthDay"), 4, BEGIN))]),
        "2TU is refused with WEEKLY too and stands first, but BYMONTHDAY with WEEKLY comes before it in the order of the combinations.", "";
    "numbered-weekday-before-a-week-number", IANA, [], ["4. A refused combination"]
        => Rows(&[event(4, W1, fails(Invalid("OrdinalWeekday"), 4, BEGIN))]),
        "With DAILY both parts are refused. The numbered day is asked first.", "";
    "week-number-before-a-day-of-the-year", IANA, [], ["4. A refused combination"]
        => Rows(&[event(4, W1, fails(Invalid("WeekNumberFrequency"), 4, BEGIN))]),
        "With MONTHLY both parts are refused. BYWEEKNO is asked first.", "";
    "day-of-the-year-in-a-month", IANA, [], ["4. A refused combination"]
        => Rows(&[event(4, W1, fails(Invalid("YearDayFrequency"), 4, BEGIN))]),
        "BYYEARDAY is refused with MONTHLY. BYSETPOS has it beside it and is no fault.", "";
    "position-alone", IANA, [], ["4. A refused combination"]
        => Rows(&[event(4, W1, fails(Invalid("PositionAlone"), 4, BEGIN))]),
        "BYSETPOS has no other BY part beside it.", "";
    "length-before-the-type-of-until", IANA, [], ["5. After the faults of DTSTART"]
        => Rows(&[event(4, W1, fails(OutOfRange, 4, BEGIN))]),
        "3,652,059 days are 315,537,897,600 seconds, one more than a length can have. UNTIL is a DATE on a UTC start, which is asked after the length.", "";
    "until-before-the-start", IN_TOKYO, [], ["5. After the faults of DTSTART"]
        => Rows(&[event(4, W1, fails(Unsupported("SubdailyDate"), 4, BEGIN))]),
        "January 13 is before the DATE January 14, which is no fault. HOURLY is refused on a DATE, whatever the UNTIL.", "";
    "until-a-second-before-a-utc-start", IANA, [], ["5. After the faults of DTSTART", "An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, Items(&[]))]),
        "UNTIL is 08:29:59Z and the start 08:30Z. The rule gives nothing, and the start is its first instance and does not occur either.", "";
    "until-on-a-utc-start", IANA, [], ["5. After the faults of DTSTART", "An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, ONE)]),
        "UNTIL is the start, which is not before it. The bound is part of the rule, so the start is the one instance.", "";
    "until-a-second-before-a-floating-start", IN_TOKYO, [], ["5. After the faults of DTSTART", "An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, Items(&[]))]),
        "Both are floating, 17:29:59 and 17:30. Nothing is left.", "";
    "until-a-second-before-a-zoned-start", IANA, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, Items(&[]))]),
        "17:30 in Tokyo is 08:30Z, and UNTIL is 08:29:59Z. Nothing is left.", "";
    "until-on-a-zoned-start", IANA, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, ONE)]),
        "UNTIL is the instant of the start. The start is the one instance.", "";
    "until-between-the-instants-of-a-start", IANA, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, Items(&[("20251026T003000Z", "20251026T003000Z", "20251026T011500Z")]))]),
        "02:30 on October 26 is 00:30Z and 01:30Z in Paris. The policy selects the first, and UNTIL is 01:00Z, after it. 45 minutes from 00:30Z is 01:15Z. The start of October 27 is after UNTIL.", "";
    "until-between-the-instants-of-a-start-that-is-both", OVERLAP_BOTH, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, Items(&[("20251026T003000Z", "20251026T003000Z", "20251026T011500Z")]))]),
        "The policy selects both instants, and UNTIL is compared with the first, 00:30Z. The second, 01:30Z, is after UNTIL and is no instance.", "";
    "until-between-the-instants-of-a-start-that-is-the-later", OVERLAP_LATER, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, Items(&[]))]),
        "The policy selects 01:30Z alone. UNTIL, 01:00Z, is before it, so nothing is left, although it is after the first instant of the label.", "";
    "until-before-both-instants-of-a-start", OVERLAP_BOTH, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, Items(&[]))]),
        "UNTIL is one second before 00:30Z, the first of the two instants. Nothing is left.", "";
    "until-before-a-start-that-is-skipped", GAP_SKIP, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, Items(&[]))]),
        "02:30 on March 30 is missing in Paris and the policy skips it, so the start is no instance. Every later instance is after UNTIL. No item is left, and that is no fault.", "";
    "unsynchronized-start-after-until", IANA, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, fails(Unsynchronized, 4, BEGIN))]),
        "January 14 is a Tuesday and the rule selects Wednesdays. UNTIL is January 1, so the rule gives nothing, but a start that the rule does not generate is a fault whatever the UNTIL.", "";
    "unknown-zone-before-until", IANA, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, fails(MissingZone, 4, BEGIN))]),
        "UNTIL is January 1. No instance would be left, but the zone is asked for all the same, and nobody knows it.", "";
    "excluded-label-before-until", GAP_ERROR, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, fails(MissingTime, 4, BEGIN))]),
        "The EXDATE names 02:30 on March 30, which is missing in Paris, and the policy makes that an error. Its label is resolved, although UNTIL, March 28, is before the start and the rule gives nothing.", "";
    "until-before-the-label-of-the-end", GAP_ERROR, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, fails(MissingTime, 4, BEGIN))]),
        "The DTEND names 02:30 on March 30, which is missing in Paris. UNTIL, March 28, is before the start, but the faults of the length stay.", "";
    "hourly-on-a-date", IN_TOKYO, [], ["5. After the faults of DTSTART"]
        => Rows(&[event(4, W1, fails(Unsupported("SubdailyDate"), 4, BEGIN))]),
        "The start is a DATE. BYSETPOS has only a clock part beside it, which is asked later.", "";
    "position-beside-a-clock-on-a-date", IN_TOKYO, [], ["5. After the faults of DTSTART"]
        => Rows(&[event(4, W1, fails(Invalid("PositionWithoutDate"), 4, BEGIN))]),
        "BYHOUR is ignored on a DATE, and nothing is left beside BYSETPOS.", "";
    "leap-second-on-a-date", IN_TOKYO, [], ["| BYHOUR, BYMINUTE, BYSECOND |"]
        => Rows(&[event(4, W1, Items(&[
            ("20250113T150000Z", "20250113T150000Z", "20250114T150000Z"),
            ("20250114T150000Z", "20250114T150000Z", "20250115T150000Z"),
        ]))]),
        "A clock part is read and then ignored on a DATE, 60 included. January 14 and 15 remain.", "";
};

const LIMITS: &[Case] = cases! {
    // Nesting.
    "8-open-components", IANA, [], ["| Nesting | 8 open components |", "All limits are inclusive"]
        => Rows(&[event(18, W1, ONE)]),
        "With VCALENDAR eight components are open on line 10. The skipped ones take 14 lines.", "";
    "9-open-components", IANA, [], ["| Nesting | 8 open components |", "| Nesting too deep |"]
        => Stream((InputLimit, 11, "BEGIN:X-F")),
        "The ninth opens on line 11.", "";
    "9-open-components-in-an-event", IANA, [], ["| Nesting | 8 open components |", "| Nesting too deep |"]
        => Stream((InputLimit, 15, "BEGIN:X-F")),
        "VCALENDAR and VEVENT are open on line 8. Seven more open on lines 9 to 15. The stream fails and not the row.", "";
    "ninth-component-is-an-object", IANA, [], ["Of two faults on one BEGIN line the nesting comes before the depth"]
        => Stream((STRUCTURE, 11, "BEGIN:VCALENDAR")),
        "Line 11 opens an object in a skipped component and is the ninth. The nesting comes first.", "";

    // The text.
    "text-at-the-limit", IANA, [], ["| Text of one stream | 16,777,216 octets |", "There is no limit on one content line"],
        Described(&[Once(HEAD), Once(EVENT), Once("COMMENT:"), Times(16_777_015, "x"), Once("\r\n"), Once(END_EVENT), Once(END)], 16_777_216)
        => Rows(&[event(4, W1, ONE)]),
        "The file of ONE has 62 + 102 + 12 + 15 = 191 octets, and COMMENT: with its line end 10. So 16,777,015 letters make 16,777,216. They stand on one line, which has no limit.", "";
    "text-over-the-limit", IANA, [], ["| Text of one stream | 16,777,216 octets |", "| The stream is too large |"],
        Described(&[Once(HEAD), Once(EVENT), Once("COMMENT:"), Times(16_777_016, "x"), Once("\r\n"), Once(END_EVENT), Once(END)], 16_777_217)
        => Stream((InputLimit, 1, "BEGIN:VCALENDAR")),
        "One letter more. The fault names line 1.", "";
    "size-before-anything-else", IANA, [], ["The size is checked before anything is read"],
        Described(&[Ff(16_777_217)], 16_777_217)
        => Stream((InputLimit, 1, "")),
        "The stream is neither UTF-8 nor an object, but its size is asked first.", "";

    // Rows.
    "rows-at-the-limit", IANA, [], ["| Rows of one stream | 65,536 |"],
        Described(&[Once(HEAD), Times(65_536, NO_UID_EVENT), Once(END)], 1_704_013)
        => WithoutUid { count: 65_536, first: 4, then: &[] },
        "Each event has no DTSTART and is a row with that fault, and those count. 62 + 26 × 65,536 + 15 = 1,704,013.", "";
    "rows-over-the-limit", IANA, [], ["| Rows of one stream | 65,536 |", "| Too many rows |"],
        Described(&[Once(HEAD), Times(65_537, NO_UID_EVENT), Once(END)], 1_704_039)
        => Stream((InputLimit, 131_076, BEGIN)),
        "Event k begins on line 2k + 2, so event 65,537 on line 131,076.", "";
    "components-that-start-no-row", IANA, [], ["| Rows of one stream | 65,536 |", "| Too many rows |"],
        Described(&[Once(HEAD), Times(65_535, NO_UID_EVENT), Once(WEEKS_EVENT), Once(OVERRIDE), Once(END)], 1_704_365)
        => WithoutUid { count: 65_535, first: 4, then: &[event(131_074, W1, MOVED)] },
        "There are 65,537 components, but the last is an override of the one before it and starts no row. The 65,535 events take lines 4 to 131,073. WEEKS_EVENT has 179 octets and OVERRIDE 199, so 62 + 26 × 65,535 + 179 + 199 + 15 = 1,704,365.", "";

    // Properties.
    "properties-at-the-limit", IANA, [], ["| Properties directly in one component | 4,096 |", "it is not among the first 4,096 properties", "A content line of no octets is skipped"],
        Described(&[Once(HEAD), Once("BEGIN:VEVENT\r\n\r\n"), Times(4_093, "COMMENT:x\r\n"), Once("DTSTART:20250114T083000Z\r\nDURATION:PT45M\r\nUID:w1@example.com\r\n"), Once(END_EVENT), Once(OTHER_EVENT), Once(END)], 45_304)
        => Rows(&[event(4, W1, ONE), event(4_103, W2, OTHER)]),
        "4,093 COMMENT, DTSTART, DURATION and UID are 4,096 properties. The empty line 5 is none. UID is on line 5 + 4,096 = 4,101 and the second event on 4,103. 62 + 16 + 11 × 4,093 + 26 + 16 + 20 + 12 + 114 + 15 = 45,304.", "";
    "properties-over-the-limit", IANA, [39], ["| Properties directly in one component | 4,096 |", "it is not among the first 4,096 properties", "A limit on one component fails its row"],
        Described(&[Once(HEAD), Once("BEGIN:VEVENT\r\n\r\n"), Times(4_094, "COMMENT:x\r\n"), Once("DTSTART:20250114T083000Z\r\nDURATION:PT45M\r\nUID:w1@example.com\r\n"), Once(END_EVENT), Once(OTHER_EVENT), Once(END)], 45_315)
        => Rows(&[event(4, "", fails(InputLimit, 4_102, "UID:w1@")), event(4_104, W2, OTHER)]),
        "UID is property 4,097, on line 4,102. Its line has a fault, so the UID is not known. The second event is read.", "The stream fails with `InputLimit` on line 4,102.";
    "bad-octet-in-the-last-property", IANA, [], ["A line that is not UTF-8 counts like any other", "it is not among the first 4,096 properties"],
        Described(&[Once(HEAD), Once(EVENT), Times(4_091, "COMMENT:x\r\n"), Once("X-A:"), Ff(1), Once("\r\n"), Once(END_EVENT), Once(END)], 45_199)
        => Rows(&[event(4, W1, fails(LINE, 4_100, "X-A:"))]),
        "The event has four properties on lines 5 to 8, then 4,091 COMMENT. X-A is number 4,096, on line 4,100, and is not UTF-8. 62 + 102 + 11 × 4,091 + 7 + 12 + 15 = 45,199.", "";
    "bad-octet-in-a-property-too-many", IANA, [], ["A line that is not UTF-8 counts like any other", "it is not among the first 4,096 properties"],
        Described(&[Once(HEAD), Once(EVENT), Times(4_092, "COMMENT:x\r\n"), Once("X-A:"), Ff(1), Once("\r\n"), Once(END_EVENT), Once(END)], 45_210)
        => Rows(&[event(4, W1, fails(InputLimit, 4_101, "X-A:"))]),
        "X-A is number 4,097, on line 4,101. The number is asked before the form of the line. 11 octets more than 45,199.", "";
    "end-alone-in-a-property-too-many", IANA, [], ["it is not among the first 4,096 properties"],
        Described(&[Once(HEAD), Once(EVENT), Times(4_092, "COMMENT:x\r\n"), Once("END\r\n"), Once(END_EVENT), Once(END)], 45_208)
        => Rows(&[event(4, W1, fails(InputLimit, 4_101, "END"))]),
        "`END` without `:` is no structure, so it counts. It is number 4,097. 62 + 102 + 11 × 4,092 + 5 + 12 + 15 = 45,208.", "";
    "lines-of-a-skipped-component-are-not-counted", IANA, [], ["| Properties directly in one component | 4,096 |"],
        Described(&[Once(HEAD), Once(EVENT), Once("BEGIN:VALARM\r\n"), Times(5_000, "X-A:1\r\n"), Once("END:VALARM\r\n"), Once(END_EVENT), Once(END)], 35_217)
        => Rows(&[event(4, W1, ONE)]),
        "The alarm has 5,000 lines and the event four properties. 191 + 14 + 7 × 5,000 + 12 = 35,217.", "";
    "calendar-properties-at-the-limit", IANA, [], ["| Properties directly in one component | 4,096 |"],
        Described(&[Once("BEGIN:VCALENDAR\r\n"), Times(4_095, "X-A:1\r\n"), Once("VERSION:2.0\r\n"), Once(EVENT), Once(END_EVENT), Once(END)], 28_824)
        => Rows(&[event(4_098, W1, ONE)]),
        "4,095 X-A and VERSION are 4,096. VERSION is on line 4,097. 17 + 7 × 4,095 + 13 + 102 + 12 + 15 = 28,824.", "";
    "calendar-properties-over-the-limit", IANA, [], ["| Properties directly in one component | 4,096 |", "| A fault of one line directly in an object |"],
        Described(&[Once("BEGIN:VCALENDAR\r\n"), Times(4_096, "X-A:1\r\n"), Once("VERSION:2.0\r\n"), Once(EVENT), Once(END_EVENT), Once(END)], 28_831)
        => Stream((InputLimit, 4_098, "VERSION:2.0")),
        "VERSION is property 4,097 of the object, on line 4,098. A fault of a line there fails the stream.", "";

    // Overrides.
    "overrides-at-the-limit", IANA, [], ["| Overrides of one series | 65,536 |"],
        Described(&[Once(HEAD), Once(WEEKS_EVENT), Times(65_535, CANCELLED), Once(OVERRIDE), Once(END)], 6_291_815)
        => Rows(&[event(4, W1, MOVED)]),
        "65,535 cancelled overrides and one that moves have one key. All have the SEQUENCE 0. Only the last has a DTSTAMP, so it counts. 62 + 179 + 96 × 65,535 + 199 + 15 = 6,291,815.", "";
    "overrides-over-the-limit", IANA, [], ["| Overrides of one series | 65,536 |", "**The overrides**, by steps 2 to 5"],
        Described(&[Once(HEAD), Once(WEEKS_EVENT), Times(65_536, CANCELLED), Once(OVERRIDE), Once(END)], 6_291_911)
        => Rows(&[event(4, W1, fails(InputLimit, 327_691, BEGIN))]),
        "Dropped overrides count too. Number 65,537 begins on line 11 + 5 × 65,536 = 327,691.", "";

    // The fragment.
    "fragment-at-the-limit", IANA, [], ["| Fragment of a master | 65,536 octets |", "*name* is in capitals, and DTEND in the place of DUE"],
        Described(&[Once(HEAD), Once(OPEN), Once("DTSTART;X-A=not counted;TZID=Asia/Tokyo:20250114T173000\r\nDURATION;X-A=1:PT"), Times(65_479, "0"), Once("45M\r\n"), Once(END_EVENT), Once(END)], 65_681)
        => Rows(&[event(4, W1, ONE)]),
        "The fragment is DTSTART;TZID=\"Asia/Tokyo\":20250114T173000 and DURATION:PT…45M. The first has 7 + 6 + 12 + 1 + 15 = 41 octets and an LF, with the quotes that the reader writes. The second has 11 + 65,479 + 3 and an LF. 42 + 65,494 = 65,536. The X-A parameters and the CRs are no part of it. Leading zeros are legal.", "";
    "fragment-over-the-limit", IANA, [], ["| Fragment of a master | 65,536 octets |", "The faults of a master are those of this text"],
        Described(&[Once(HEAD), Once(OPEN), Once("DTSTART;X-A=not counted;TZID=Asia/Tokyo:20250114T173000\r\nDURATION;X-A=1:PT"), Times(65_480, "0"), Once("45M\r\n"), Once(END_EVENT), Once(END)], 65_682)
        => Rows(&[event(4, W1, fails(InputLimit, 4, BEGIN))]),
        "One zero more makes 65,537. A fault of the fragment names the BEGIN line.", "";
    "fragment-with-the-name-of-the-zone", named(&[("T", TOKYO)]), [], ["* The zone is used whatever its own name is", "**The master**, unless it is undated"],
        Described(&[Once(HEAD), Once(OPEN), Once("DTSTART;TZID=T:20250114T173000\r\nDURATION:PT"), Times(65_479, "0"), Once("45M\r\n"), Once(END_EVENT), Once(END)], 65_650)
        => Rows(&[event(4, W1, ONE)]),
        "With the TZID T the fragment has 65,527 octets. With Asia/Tokyo, nine more, it has 65,536.", "";
    "fragment-over-the-limit-with-the-name-of-the-zone", named(&[("T", TOKYO)]), [], ["* The zone is used whatever its own name is", "**The master**, unless it is undated"],
        Described(&[Once(HEAD), Once(OPEN), Once("DTSTART;TZID=T:20250114T173000\r\nDURATION:PT"), Times(65_480, "0"), Once("45M\r\n"), Once(END_EVENT), Once(END)], 65_651)
        => Rows(&[event(4, W1, fails(InputLimit, 4, BEGIN))]),
        "As written the fragment has 65,528 octets, under the limit. With the name of the zone in the place of T it has 65,537.", "";
    "fragment-of-a-to-do-at-the-limit", IANA, [], ["*name* is in capitals, and DTEND in the place of DUE"],
        Described(&[Once(HEAD), Once("BEGIN:VTODO\r\nUID:w1@example.com\r\nDTSTART:20250114T083000Z\r\nDUE:20250114T091500Z\r\nRRULE:FREQ=DAILY;COUNT="), Times(65_463, "0"), Once("1\r\nEND:VTODO\r\n"), Once(END)], 65_658)
        => Rows(&[todo(4, ONE)]),
        "The lines of the fragment have 25, 23 and 25 octets without the zeros, since DUE is written DTEND. 73 + 65,463 = 65,536. COUNT is 1.", "";
    "fragment-of-a-to-do-over-the-limit", IANA, [], ["*name* is in capitals, and DTEND in the place of DUE"],
        Described(&[Once(HEAD), Once("BEGIN:VTODO\r\nUID:w1@example.com\r\nDTSTART:20250114T083000Z\r\nDUE:20250114T091500Z\r\nRRULE:FREQ=DAILY;COUNT="), Times(65_464, "0"), Once("1\r\nEND:VTODO\r\n"), Once(END)], 65_659)
        => Rows(&[todo(4, fails(InputLimit, 4, "BEGIN:VTODO"))]),
        "65,537 octets. With the name DUE there would be 65,535.", "";
    "excluded-dates-at-the-limit", IANA, [40], ["**RDATE and EXDATE** have no limit of their own"],
        Described(&[Once(HEAD), Once(OPEN), Once("DTSTART:20250114T083000Z\r\nEXDATE:20250115T083000Z"), Times(3_852, ",20250115T083000Z"), Once("\r\n"), Once(END_EVENT), Once(END)], 65_658)
        => Rows(&[event(4, W1, POINT)]),
        "3,853 values and one LF take 17 × 3,853 = 65,501 octets, EXDATE: 7 and the line of DTSTART 25, in all 65,533. January 15 is no instance, so nothing is removed.", "The same. No fragment reaches 65,536 dates.";
    "excluded-dates-over-the-limit", IANA, [40], ["**RDATE and EXDATE** have no limit of their own"],
        Described(&[Once(HEAD), Once(OPEN), Once("DTSTART:20250114T083000Z\r\nEXDATE:20250115T083000Z"), Times(3_853, ",20250115T083000Z"), Once("\r\n"), Once(END_EVENT), Once(END)], 65_675)
        => Rows(&[event(4, W1, fails(InputLimit, 4, BEGIN))]),
        "One date more makes 65,550 octets.", "The same. The fragment fails first.";
};

/// Forms that programs write and RFC 5545 does not allow or leaves open, with the nearest
/// ones that stay refused.
const COMMON: &[Case] = cases! {
    // An end in another zone than its start.
    "utc-end-of-a-zoned-start", IANA, [], ["| Supply the zone of a DTEND"]
        => Rows(&[event(4, W1, WEEKS)]),
        "17:30 in Tokyo is 08:30Z and the end 09:15Z. All three have 45 minutes.", "";
    "zoned-end-of-a-utc-start", IANA, [], ["| Supply the zone of a DTEND"]
        => Rows(&[event(4, W1, WEEKS)]),
        "18:15 in Tokyo is 09:15Z, 45 minutes after the start. The rule runs in UTC.", "";
    "end-in-another-zone-across-a-change", IANA, [], ["| Supply the zone of a DTEND"]
        => Rows(&[event(4, W1, Items(&[
            ("20250325T110000Z", "20250325T110000Z", "20250325T230000Z"),
            ("20250401T100000Z", "20250401T100000Z", "20250401T220000Z"),
        ]))]),
        "Noon in Paris is 11:00Z on March 25 and 08:00 in Tokyo 23:00Z of the day before, so the length is twelve hours. On April 1 noon is 10:00Z, and the end is twelve hours later, 07:00 in Tokyo.", "";
    "end-with-an-earlier-reading-in-another-zone", IANA, [], ["| Supply the zone of a DTEND"]
        => Rows(&[event(4, W1, ONE)]),
        "The clock reads 17:30 at the start and 10:15 at the end. 10:15 in Paris is 09:15Z, 45 minutes after 08:30Z.", "";
    "end-with-a-later-reading-before-the-start", IANA, [], ["| Supply the zone of a DTEND"]
        => Rows(&[event(4, W1, fails(INVALID, 4, BEGIN))]),
        "The clock reads 10:00 at the start and 17:30 at the end, but these are 09:00Z and 08:30Z.", "";
    "end-that-is-missing-in-its-own-zone", IANA, [], ["| Supply the zone of a DTEND"]
        => Rows(&[event(4, W1, Items(&[("20250330T000000Z", "20250330T000000Z", "20250330T013000Z")]))]),
        "09:00 in Tokyo is 00:00Z. 02:30 is missing in Paris and is read with the offset before the gap, +01:00: 01:30Z.", "";
    "end-that-is-missing-in-its-own-zone-is-an-error", GAP_ERROR, [], ["| Supply the zone of a DTEND"]
        => Rows(&[event(4, W1, fails(MissingTime, 4, BEGIN))]),
        "The same, and the policy makes a missing label an error. It holds for the end in Paris, although no label is missing in Tokyo.", "";
    "end-in-an-unknown-zone", IANA, [], ["| Supply the zone of a DTEND", "The zone is asked for when the basis of that value is checked"]
        => Rows(&[event(4, W1, fails(MissingZone, 4, BEGIN))]),
        "Nobody knows the zone of the end. It is not read in the zone of the start.", "";
    "zone-of-the-start-before-that-of-the-end", named(&[("Broken", Answer::Fails(OutOfRange))]), [], ["The zone is asked for when the basis of that value is checked"]
        => Rows(&[event(4, W1, fails(MissingZone, 4, BEGIN))]),
        "The resolver does not know the name of the start and fails with OutOfRange for that of the end. The start is asked for first.", "";
    "floating-end-of-a-zoned-start", IN_TOKYO, [], ["The faults of a master are those of this text"]
        => Rows(&[event(4, W1, fails(BASES, 4, BEGIN))]),
        "The end is floating. That the projection zone is Tokyo too makes no difference.", "";
    "utc-end-of-a-floating-start", IN_TOKYO, [], ["The faults of a master are those of this text"]
        => Rows(&[event(4, W1, fails(BASES, 4, BEGIN))]),
        "The start is floating and the end in UTC, so the length would depend on the projection zone.", "";
    "floating-end-before-an-exrule", IANA, [], ["The faults of a master are those of this text"]
        => Rows(&[event(4, W1, fails(BASES, 4, BEGIN))]),
        "The floating DTEND comes before EXRULE in the file and so in the fragment. Both show in one line, and the first is reported.", "";
    "excluded-date-in-another-zone", IANA, [], ["TZIDs are compared as they are written"]
        => Rows(&[event(4, W1, fails(BASES, 4, BEGIN))]),
        "Only an end can have a zone of its own. Seoul and Tokyo have one offset, but they are two names.", "";
    "due-in-another-zone", IANA, [], ["| VTODO | DUE or DURATION"]
        => Rows(&[todo(4, ONE)]),
        "10:15 in Paris is 09:15Z.", "";

    // An override in another zone.
    "override-in-another-zone", IANA, [], ["TZIDs are compared as they are written", "**Which zone a row uses.**"]
        => Rows(&[event(4, W1, MOVED)]),
        "02:00 in Paris is 01:00Z and 03:30 is 02:30Z.", "";
    "days-of-an-override-in-its-own-zone", IANA, [], ["TZIDs are compared as they are written"]
        => Rows(&[event(4, W1, Items(&[
            FIRST,
            THIRD,
            ("20250121T083000Z", "20250329T110000Z", "20250330T100000Z"),
        ]))]),
        "The day goes from noon to noon in Paris, 11:00Z to 10:00Z of March 30, 23 hours. In Tokyo it would have 24.", "";
    "override-in-an-unknown-zone", IANA, [], ["The zone is asked for when the basis of that value is checked"]
        => Rows(&[event(4, W1, fails(MissingZone, 11, BEGIN))]),
        "Nobody knows the zone of the start. The override needs it, so its BEGIN line is named.", "";
    "floating-override-of-a-zoned-series", IN_TOKYO, [], ["Every other fault of an override, with that of its RANGE"]
        => Rows(&[event(4, W1, fails(BASES, 11, BEGIN))]),
        "The start is floating on a zoned series.", "";
    "floating-end-before-a-second-end", IANA, [], ["the lines of DTSTART, then those of DTEND and DUE together"]
        => Rows(&[event(4, W1, fails(BASES, 11, BEGIN))]),
        "The DTEND on line 16 is floating. Its line is finished before line 17, which repeats it.", "";
    "key-in-another-zone", IANA, [], ["TZIDs are compared as they are written"]
        => Rows(&[event(4, W1, fails(BASES, 11, BEGIN))]),
        "09:30 in Paris is 08:30Z, the instant of an instance. But only DTSTART and DTEND can have a zone of their own.", "";
    "range-in-another-zone", IANA, [], ["TZIDs are compared as they are written", "Every other fault of an override, with that of its RANGE"]
        => Rows(&[event(4, W1, fails(BASES, 11, BEGIN))]),
        "The shift of a range is one of clock readings, and the two readings belong to two clocks.", "";
    "range-with-an-end-in-another-zone", IANA, [], ["TZIDs are compared as they are written"]
        => Rows(&[event(4, W1, RANGE)]),
        "The start is in Tokyo, so the shift is 16 h 30 min as in range-this-and-future. The end is 02:30Z, 90 minutes after the start, and that length holds for January 28 too.", "";
    "key-names-the-zone-for-a-day", IANA, [], ["The first override, in order, whose RECURRENCE-ID has a TZID"]
        => Rows(&[event(4, W1, Items(&[
            ("20250328T110000Z", "20250328T110000Z", "20250328T110000Z"),
            ("20250321T110000Z", "20250329T110000Z", "20250330T100000Z"),
        ]))]),
        "The second key names Paris, so the series is in Paris, also for the first override. Its start in UTC is noon there, and its day ends at noon of March 30, 23 hours later.", "";

    // An end that is no later than its start.
    "end-a-second-before-the-start", IANA, [], ["| VEVENT | DTEND or DURATION"]
        => Rows(&[event(4, W1, fails(INVALID, 4, BEGIN))]),
        "The end is earlier than the start.", "";
    "override-that-ends-before-it-starts", IANA, [], ["the comparisons and labels that are listed there"]
        => Rows(&[event(4, W1, fails(INVALID, 11, BEGIN))]),
        "The end is a second earlier than the start. A comparison names the BEGIN line.", "";
    "day-that-ends-when-it-starts", IN_TOKYO, [], ["| VEVENT | DTEND or DURATION"]
        => Rows(&[event(4, W1, DAY)]),
        "A DATE that ends on its own date lasts one day, as one without an end.", "";
    "day-that-ends-before-it-starts", IN_TOKYO, [], ["| VEVENT | DTEND or DURATION"]
        => Rows(&[event(4, W1, fails(INVALID, 4, BEGIN))]),
        "The end is a day earlier than the start.", "";
    "day-with-a-zero-duration", IN_TOKYO, [], ["| VEVENT | DTEND or DURATION"]
        => Rows(&[event(4, W1, DAY)]),
        "A DATE with a DURATION of zero lasts one day.", "";
    "day-to-do-due-when-it-starts", IN_TOKYO, [], ["| VTODO | DUE or DURATION"]
        => Rows(&[todo(4, DAY)]),
        "DUE has the rules of DTEND, so the to-do lasts one day.", "";
    "override-of-a-day-that-ends-when-it-starts", IN_TOKYO, [], ["the comparisons and labels that are listed there"]
        => Rows(&[event(4, W1, Items(&[
            ("20250113T150000Z", "20250113T150000Z", "20250114T150000Z"),
            ("20250120T150000Z", "20250121T150000Z", "20250122T150000Z"),
            ("20250127T150000Z", "20250127T150000Z", "20250128T150000Z"),
        ]))]),
        "January 21 moves to January 22 and lasts that one day in Tokyo.", "";
    "zero-duration-in-an-override", IANA, [], ["RECURRENCE-ID, RANGE, DTSTART, DTEND or DUE"]
        => Rows(&[event(4, W1, Items(&[
            FIRST,
            ("20250121T083000Z", "20250121T083000Z", "20250121T083000Z"),
            THIRD,
        ]))]),
        "The override starts at its key. Zero is a length of its own, so it does not have the 45 minutes of the master.", "";
    "range-that-ends-when-it-starts", IANA, [], ["the comparisons and labels that are listed there"]
        => Rows(&[event(4, W1, Items(&[
            FIRST,
            ("20250121T083000Z", "20250122T010000Z", "20250122T010000Z"),
            ("20250128T083000Z", "20250129T010000Z", "20250129T010000Z"),
        ]))]),
        "The range moves January 21 and 28 by 16 h 30 min and gives both zero length.", "";
    "negative-zero-duration", IANA, [], ["| VEVENT | DTEND or DURATION"]
        => Rows(&[event(4, W1, fails(INVALID, 4, BEGIN))]),
        "A `-` is refused, before a zero too.", "";
    "period-without-a-length", IANA, [], ["| Decide on an RDATE with periods |"]
        => Rows(&[event(4, W1, fails(INVALID, 4, BEGIN))]),
        "A period has to have a length.", "";
    "earlier-end-of-the-master-before-the-overrides", IANA, [], ["**The overrides**, by steps 2 to 5"]
        => Rows(&[event(4, W1, fails(INVALID, 4, BEGIN))]),
        "The DTEND of the master is earlier than its DTSTART, step 3. The bad key on line 14 is step 4.", "";
    "two-masters-and-a-negative-duration", IANA, [], ["The first fault in these steps"]
        => Rows(&[event(4, W1, fails(MASTERS, 10, BEGIN))]),
        "The negative DURATION in the first is a fault of its fragment, step 3. The second master is step 2.", "";

    // A DURATION with a T and no time.
    "duration-with-a-t-and-no-time", IANA, [], ["| VEVENT | DTEND or DURATION"]
        => Rows(&[event(4, W1, Items(&[("20250114T083000Z", "20250114T083000Z", "20250115T083000Z")]))]),
        "`P1DT` is `P1D`, from 17:30 to 17:30 of the next day.", "";
    "day-with-a-t-and-no-time", IN_TOKYO, [], ["| VEVENT | DTEND or DURATION"]
        => Rows(&[event(4, W1, DAY)]),
        "`P1DT` is `P1D`, which a DATE can have.", "";
    "override-with-a-t-and-no-time", IANA, [], ["RECURRENCE-ID, RANGE, DTSTART, DTEND or DUE"]
        => Rows(&[event(4, W1, Items(&[
            FIRST,
            ("20250121T083000Z", "20250122T010000Z", "20250123T010000Z"),
            THIRD,
        ]))]),
        "One day from January 22 10:00 in Tokyo.", "";
    "duration-of-a-t-alone", IANA, [], ["| VEVENT | DTEND or DURATION"]
        => Rows(&[event(4, W1, fails(INVALID, 4, BEGIN))]),
        "There is no day and no time, so there is no length to read.", "";

    // An UNTIL before the start, or with another type.
    "until-before-the-start-with-an-extra-date", IANA, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, Items(&[THIRD]))]),
        "The rule ends on January 13 and gives nothing, and January 14 does not occur. The extra date stands, with the 45 minutes.", "";
    "until-before-the-start-with-an-override", IANA, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, ALONE)]),
        "The rule gives nothing. The override is in the series, although its key is no instance.", "";
    "until-before-the-start-with-a-range", IANA, [], ["An UNTIL before the start is no fault"]
        => Rows(&[event(4, W1, Items(&[
            CHANGED,
            ("20250128T083000Z", "20250129T010000Z", "20250129T023000Z"),
        ]))]),
        "The rule gives nothing. The range stands at its own time and takes the extra date of January 28 along by 16 h 30 min.", "";
    "local-until-on-a-date", IN_TOKYO, [], ["A start in UTC or with a TZID needs an UNTIL in UTC"]
        => Rows(&[event(4, W1, Items(&[
            ("20250113T150000Z", "20250113T150000Z", "20250114T150000Z"),
            ("20250114T150000Z", "20250114T150000Z", "20250115T150000Z"),
        ]))]),
        "The UNTIL gives its date, January 15, which is the last day.", "";
    "utc-until-on-a-date", IN_TOKYO, [], ["A start in UTC or with a TZID needs an UNTIL in UTC"]
        => Rows(&[event(4, W1, fails(Invalid("UntilType"), 4, BEGIN))]),
        "The instant is January 15 or January 14, by the zone, which the text does not name.", "";
    "utc-until-on-a-floating-start", IN_TOKYO, [], ["A start in UTC or with a TZID needs an UNTIL in UTC"]
        => Rows(&[event(4, W1, fails(Invalid("UntilType"), 4, BEGIN))]),
        "A floating start needs a local UNTIL.", "";
    "local-until-on-a-zoned-start", IANA, [], ["A start in UTC or with a TZID needs an UNTIL in UTC"]
        => Rows(&[event(4, W1, fails(Invalid("UntilType"), 4, BEGIN))]),
        "A zoned start needs an UNTIL in UTC. Only a DATE start takes a local one.", "";

    // The end of a rule.
    "rule-that-ends-with-two-semicolons", IANA, [], ["One `;` at the end of the value is ignored", "| No `=`."]
        => Rows(&[event(4, W1, fails(Invalid("RulePart"), 4, BEGIN))]),
        "One `;` is ignored. The other one leaves an empty part.", "";

    // UID.
    "two-events-without-a-uid", IANA, [27], ["The UID of a component is **known**"]
        => Rows(&[event(4, "", ONE), event(9, "", ONE)]),
        "The two are alike and have no UID. Nothing connects them, so they are two series, and no second master.", "Both rows are `Invalid(IcalUid)`, lines 4 and 9.";
    "override-with-an-empty-uid", IANA, [65], ["its value: an empty UID of an override"]
        => Rows(&[event(4, W1, WEEKS), event(11, "", fails(NO_UID, 12, "UID:"))]),
        "The override belongs to no master. The fault names the line of the UID.", "A series of its own: January 22 01:00Z to 02:30Z.";
    "malformed-line-before-the-missing-uid-of-an-override", IANA, [], ["After the lines of an override comes its missing UID"]
        => Rows(&[event(4, W1, WEEKS), event(11, "", fails(LINE, 16, "Room 4"))]),
        "The malformed line is on line 16 of the override. That fault comes before the missing UID.", "";
    "two-uids", IANA, [15], ["The UID of a component is **known**", "for UID and STATUS, another value"]
        => Rows(&[event(4, "", fails(REPEATED, 9, "UID:w2@"))]),
        "The two values differ, so nobody can say which one counts. The line of the second is named.", "The last one counts, and the UID is w2@example.com.";
    "empty-uid-before-another", IANA, [], ["for UID and STATUS, another value"]
        => Rows(&[event(4, "", fails(REPEATED, 9, "UID:w1@"))]),
        "An empty value and `w1@example.com` are two values.", "";
    "uid-twice-in-an-override", IANA, [], ["The UID of a component is **known**"]
        => Rows(&[event(4, W1, MOVED)]),
        "The two values are equal, so the UID is known and the override belongs to the master.", "";

    // STATUS, SEQUENCE and DTSTAMP.
    "two-statuses-before-a-bad-rule", IANA, [32, 15], ["Step 1 lets a reader refuse a component", "the other faults of one line, for UID and STATUS"]
        => Rows(&[event(4, W1, fails(REPEATED, 11, "STATUS:CANC"))]),
        "The UNTIL on line 9 is a fault of step 3. The second STATUS with another value is one of step 1.", "In the order of the lines `Invalid(UntilType)` for line 9 comes first.";
    "cancelled-twice", IANA, [], ["for UID and STATUS, another value"]
        => Rows(&[event(4, W1, WITHOUT_SECOND)]),
        "The values of STATUS are compared without regard to case. January 21 is cancelled.", "";
    "two-sequences-that-decide-nothing", IANA, [66], ["SEQUENCE is an optional sign"]
        => Rows(&[event(4, W1, MOVED)]),
        "No other override has this key, so its SEQUENCE is not needed.", "The series fails with `Invalid(IcalRepeated)` on line 15.";
    "two-sequences-that-decide", IANA, [], ["* **Step 4 there**", "SEQUENCE is an optional sign"]
        => Rows(&[event(4, W1, fails(REPEATED, 16, "SEQUENCE:2"))]),
        "Another override has the key, so the SEQUENCE has to decide. It is 1 or 2. Line 16 is the first that differs. That the other one has 3 changes nothing.", "";
    "empty-stamp-that-a-sequence-replaces", IANA, [], ["| A DTSTAMP that does not end in `Z`"]
        => Rows(&[event(4, W1, LAST)]),
        "The second override has the higher SEQUENCE, 3 and not 0. The empty DTSTAMP of the first is not needed.", "";
    "empty-stamp-that-decides", IANA, [], ["* **Step 4 there**", "| A DTSTAMP that does not end in `Z`"]
        => Rows(&[event(4, W1, fails(NOT_UTC, 13, "DTSTAMP:"))]),
        "Both overrides have one key and the SEQUENCE 0, so DTSTAMP has to decide, and the first has none that can be read.", "";
};
