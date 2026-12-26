//! The expected answer to each calendar file of `corpus/written/zones`, for the
//! section "Zones from a VTIMEZONE" of `docs/icalendar.md`.
//!
//! Each was derived by hand from that section, from the profiles that it names
//! and from a calendar. No reader, model or library evaluated a file. `why` holds
//! the derivation. Never paste what a program printed. If a program and this
//! table differ, report both and the profile's sentence, and change neither.
//!
//! The form of a case is that of `corpus/written/cases.rs`, with the mode of the
//! caller and the zones that the file defines. `design/ical_table.rs` checks the
//! form. It evaluates nothing.
//!
//! Most files have this definition of Depot, on lines 4 to 16, or a changed one:
//!
//! * STANDARD from 2024-10-27 03:00 with +02:00, which is 01:00Z, to +01:00,
//! * DAYLIGHT from 2025-03-30 02:00 with +01:00, which is 01:00Z, to +02:00,
//!
//! and an event at noon in Depot on March 29 and 30, 2025, for an hour. With both
//! onsets it is at 11:00Z and at 10:00Z, see [`BOTH_DAYS`].
//!
//! Other offsets used: Asia/Tokyo +09:00.
//!
//! March 29, 2025 is a Saturday. The last Sundays of March are the 31st in 2024
//! and the 30th in 2025, and those of October the 27th and the 26th.

use super::cases::{Answer, Expect, Fault, Gap, Gives, Item, Kind, Overlap, Part, Row};
use super::cases::{Setting, Source, IANA};
use Expect::{Rows, Stream};
use Fault::*;
use Gives::{Fails, Items};
use Mode::*;
use Part::*;
use Source::Described;

/// What the caller selects, by "When a definition is used".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    ResolverOnly,
    UnknownNames,
    Always,
}

/// An instant, `YYYYMMDDTHHMMSSZ`, and an offset in seconds east of UTC.
pub type Offset = (&'static str, i32);

#[derive(Clone, Copy, Debug)]
pub enum Rest {
    /// There is no other change. This is the version of the zone.
    Nothing(&'static str),
    /// Other changes follow. These are the offsets at some later instants.
    Continues(&'static [Offset]),
}

/// A zone that a definition gives, by "The zone of a definition".
#[derive(Clone, Copy, Debug)]
pub struct Defined {
    /// The place of the VCALENDAR in the stream, from 1.
    pub object: usize,
    /// The name of the definition, decoded.
    pub name: &'static str,
    /// The offset at 0001-01-01T00:00:00Z.
    pub first: i32,
    /// The changes of the table, each with its new offset, from the first one on.
    pub changes: &'static [Offset],
    pub rest: Rest,
}

#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub mode: Mode,
    /// The file `zones/<name>.ics`, what the caller gives beside the mode, and
    /// the rows. A fault of a definition can be on a line before its row.
    pub case: super::cases::Case,
    /// Every zone that a row without a fault takes from the file.
    pub zones: &'static [Defined],
}

const IN_TOKYO: Setting = Setting {
    projection: Some("Asia/Tokyo"),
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
        uid: Some(uid),
        method: None,
        line,
        gives,
    }
}
const fn event(line: usize, uid: &'static str, gives: Gives) -> Row {
    row(Kind::Event, line, uid, gives)
}
const fn todo(line: usize, uid: &'static str, gives: Gives) -> Row {
    row(Kind::Todo, line, uid, gives)
}
const fn journal(line: usize, uid: &'static str, gives: Gives) -> Row {
    row(Kind::Journal, line, uid, gives)
}
/// A row in another object than the first.
const fn in_object(object: usize, row: Row) -> Row {
    Row { object, ..row }
}
const fn fails(fault: Fault, line: usize, at: &'static str) -> Gives {
    Fails((fault, line, at))
}
/// An item whose key is its start.
const fn span(start: &'static str, end: &'static str) -> Item {
    (start, start, end)
}
/// The same without a length.
const fn point(start: &'static str) -> Item {
    (start, start, start)
}

/// Every change of the table, and the version.
const fn whole(first: i32, changes: &'static [Offset], version: &'static str) -> Defined {
    Defined {
        object: 1,
        name: "Depot",
        first,
        changes,
        rest: Rest::Nothing(version),
    }
}
/// The first changes of a table that goes on, and offsets at later instants.
const fn begins(first: i32, changes: &'static [Offset], later: &'static [Offset]) -> Defined {
    Defined {
        rest: Rest::Continues(later),
        ..whole(first, changes, "")
    }
}
impl Defined {
    const fn named(self, name: &'static str) -> Defined {
        Defined { name, ..self }
    }
    const fn of(self, object: usize) -> Defined {
        Defined { object, ..self }
    }
}

/// The two onsets of most files.
const DEPOT: Defined = whole(
    7200,
    &[("20241027T010000Z", 3600), ("20250330T010000Z", 7200)],
    "vtimezone-f48638118d93b95f",
);
/// The same with an onset on March 31, 2024 before them.
const THREE: Defined = whole(
    3600,
    &[
        ("20240331T010000Z", 7200),
        ("20241027T010000Z", 3600),
        ("20250330T010000Z", 7200),
    ],
    "vtimezone-53cffc52257b5009",
);

/// +02:00 at all times.
const FLAT: Defined = whole(7200, &[], "vtimezone-e6991be17c52eb2c");

/// Noon on March 29 with +01:00, and on March 30 with +02:00.
const BOTH_DAYS: Gives = Items(&[
    span("20250329T110000Z", "20250329T120000Z"),
    span("20250330T100000Z", "20250330T110000Z"),
]);
/// The same with +01:00 on both days.
const AT_ELEVEN: Gives = Items(&[
    span("20250329T110000Z", "20250329T120000Z"),
    span("20250330T110000Z", "20250330T120000Z"),
]);
/// The same with +02:00 on both days.
const AT_TEN: Gives = Items(&[
    span("20250329T100000Z", "20250329T110000Z"),
    span("20250330T100000Z", "20250330T110000Z"),
]);
/// The same with +09:00 on both days.
const IN_TOKYO_TWICE: Gives = Items(&[
    span("20250329T030000Z", "20250329T040000Z"),
    span("20250330T030000Z", "20250330T040000Z"),
]);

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
const FORM: Fault = Invalid("DateTimeSyntax");
const NO_DATE: Fault = Invalid("DateOrTime");
const LEAP: Fault = Unsupported("LeapSecond");
const NO_START: Fault = Invalid("MissingStart");
const OFFSET: Fault = Invalid("IcalOffset");
const ONSET: Fault = Invalid("IcalOnset");
const OBSERVANCE: Fault = Invalid("IcalObservance");
const CONFLICT: Fault = Invalid("IcalConflict");

macro_rules! cases {
    ($($name:literal, $mode:expr, $setting:expr, $choices:expr, $rules:expr $(, $source:expr)? => $expect:expr, $zones:expr, $why:expr, $otherwise:expr;)*) => {
        &[$(Case {
            mode: $mode,
            case: super::cases::Case {
                name: $name,
                source: { let _source = Source::Stored; $(let _source = $source;)? _source },
                setting: $setting,
                choices: &$choices,
                rules: &$rules,
                expect: $expect,
                why: $why,
                otherwise: $otherwise,
            },
            zones: $zones,
        }),*]
    };
}

pub static ALL: &[&[Case]] = &[
    USE, NAMES, READING, EQUAL, ONSETS, OFFSETS, YEARS, FAULTS, GAPS, PERIODS, SIZES,
];

/// When a definition is used.
const USE: &[Case] = cases! {
    "definition-of-an-unknown-name", UnknownNames, IANA, [], ["A definition is a VTIMEZONE directly in a calendar object", "The caller selects one of three modes", "| *unknown names* | That of the resolver."]
        => Rows(&[event(17, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The resolver does not know Depot, so the definition is used. Its onsets are October 27, 2024 at 03:00 − 02:00 = 01:00Z and March 30, 2025 at 02:00 − 01:00 = 01:00Z. Noon on March 29 has +01:00 and is 11:00Z, and noon on March 30 has +02:00 and is 10:00Z.", "";
    "definition-with-the-resolver-only", ResolverOnly, IANA, [44], ["| *resolver only*, the default |", "The caller selects one of three modes"]
        => Rows(&[event(17, "w1@example.com", fails(MissingZone, 17, "BEGIN:VEVENT"))]), &[],
        "The same file in the default mode. The resolver does not know Depot, and nothing else is asked.", "March 29 from 11:00Z and March 30 from 10:00Z, by the definition.";
    "faulty-definition-with-the-resolver-only", ResolverOnly, named(&[("Depot", TOKYO)]), [46], ["| *resolver only*, the default |"]
        => Rows(&[event(17, "w1@example.com", IN_TOKYO_TWICE)]), &[],
        "The resolver answers Depot with Tokyo: noon is 03:00Z on both days. The definition has a bad offset and is not examined.", "The stream fails with `Invalid(IcalOffset)` on line 8.";
    "definition-of-a-known-name", UnknownNames, IANA, [44], ["| *unknown names* | That of the resolver."]
        => Rows(&[event(17, "w1@example.com", IN_TOKYO_TWICE)]), &[],
        "The bundled data knows Asia/Tokyo, so its +09:00 counts and noon is 03:00Z.", "March 29 from 11:00Z and March 30 from 10:00Z, by the definition.";
    "definition-of-a-known-name-that-always-counts", Always, IANA, [], ["| *always* | That of the definition"]
        => Rows(&[event(17, "w1@example.com", BOTH_DAYS)]), &[DEPOT.named("Asia/Tokyo")],
        "The same file. The definition of the file is taken before the resolver is asked, with +01:00 on March 29 and +02:00 on March 30.", "";
    "known-name-without-a-definition", Always, IANA, [35], ["| *always* | That of the definition", "* The mode changes nothing else"]
        => Rows(&[event(17, "w1@example.com", IN_TOKYO_TWICE)]), &[],
        "The object defines Depot and not Asia/Tokyo, so the resolver answers. That Asia/Tokyo has no VTIMEZONE is no fault.", "`Invalid`, since the file has no VTIMEZONE for Asia/Tokyo.";
    "unknown-name-without-a-definition", UnknownNames, IANA, [35], ["| *unknown names* | That of the resolver.", "* The mode changes nothing else"]
        => Rows(&[event(17, "w1@example.com", fails(MissingZone, 17, "BEGIN:VEVENT"))]), &[],
        "Neither the resolver nor the object knows Annex. The error stays that of the resolver.", "`Invalid`, since the file has no VTIMEZONE for Annex.";
    "unknown-name-without-a-definition-always", Always, IANA, [], ["| *always* | That of the definition"]
        => Rows(&[event(17, "w1@example.com", fails(MissingZone, 17, "BEGIN:VEVENT"))]), &[],
        "The object has no definition of Annex, so the resolver is asked, and it does not know the name.", "";
    "resolver-error-beside-a-definition", UnknownNames, named(&[("Depot", Answer::Fails(OutOfRange))]), [45], ["* Any other error of the resolver is the error of the row, in the mode"]
        => Rows(&[event(17, "w1@example.com", fails(OutOfRange, 17, "BEGIN:VEVENT"))]), &[],
        "The resolver answers Depot with OutOfRange. Only `MissingZone` leads to the definition.", "March 29 from 11:00Z and March 30 from 10:00Z, by the definition.";
    "resolver-error-that-is-not-asked-for", Always, named(&[("Depot", Answer::Fails(OutOfRange))]), [], ["| *always* | That of the definition"]
        => Rows(&[event(17, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The same file. The object defines Depot, so the resolver is not asked.", "";
    "resolver-error-without-a-definition", Always, named(&[("Annex", Answer::Fails(OutOfRange))]), [], ["| *always* | That of the definition", "* Any other error of the resolver is the error of the row, in the mode"]
        => Rows(&[event(17, "w1@example.com", fails(OutOfRange, 17, "BEGIN:VEVENT"))]), &[],
        "The object does not define Annex. The answer is that of the resolver, its error included.", "";
    "faulty-definition-of-a-known-name", UnknownNames, IANA, [46], ["* A definition that no row asks for is not examined"]
        => Rows(&[event(17, "w1@example.com", IN_TOKYO_TWICE)]), &[],
        "The resolver knows the name, so nothing asks for the definition and its bad offset has no effect.", "The stream fails with `Invalid(IcalOffset)` on line 8.";
    "faulty-definition-is-not-replaced", Always, IANA, [47], ["* A definition with a fault is still the definition", "**The line of a fault** of a definition"]
        => Rows(&[event(17, "w1@example.com", fails(OFFSET, 8, "TZOFFSETFROM:x"))]), &[],
        "The definition is that of Asia/Tokyo, faulty or not. The resolver knows the name and is not asked. The fault names its own line, which comes before the row.", "Row `Invalid(IcalOffset)`, line 17, the BEGIN of the event.";
    "faulty-definition-that-nobody-asks-for", Always, IANA, [46], ["* A definition that no row asks for is not examined"]
        => Rows(&[event(12, "w1@example.com", Items(&[span("20250329T110000Z", "20250329T120000Z")]))]), &[],
        "The event is in UTC and asks for no zone, in the mode that prefers definitions too.", "The stream fails with `Invalid(IcalOffset)` on line 8.";
    "crossed-observances-that-nobody-asks-for", ResolverOnly, IANA, [], ["* A definition that no row asks for is not examined"]
        => Stream((STRUCTURE, 8, "END:DAYLIGHT")), &[],
        "END:DAYLIGHT meets an open STANDARD. The nesting of a definition is checked in the mode that never uses it, and fails the stream.", "";
    "not-utf-8-in-an-observance", Always, IANA, [], ["* A definition that no row asks for is not examined"]
        => Stream((LINE, 8, "TZNAME:Z")), &[],
        "FC is no UTF-8. TZNAME is skipped and nobody asks for the definition, but the encoding of every line in an object is checked, and here it is a fault of the stream.", "";
    "definition-in-another-object", UnknownNames, IANA, [], ["* Definitions serve only the TZIDs of their own object"]
        => Rows(&[event(17, "w1@example.com", BOTH_DAYS), in_object(2, event(28, "w2@example.com", fails(MissingZone, 28, "BEGIN:VEVENT")))]), &[DEPOT],
        "The first object defines Depot for its own event. The second object has no definition, so there the name is unknown.", "";
    "one-name-in-two-objects", UnknownNames, IANA, [], ["* Definitions serve only the TZIDs of their own object", "**Several definitions of one name** in an object"]
        => Rows(&[event(17, "w1@example.com", BOTH_DAYS), in_object(2, event(36, "w2@example.com", IN_TOKYO_TWICE))]), &[DEPOT, whole(32400, &[], "vtimezone-6a5eb3c4e667ec0c").of(2)],
        "Each object has a Depot of its own. The second has +09:00 before and after its only onset, so noon is 03:00Z there. Definitions of two objects are not compared.", "";
    "floating-event-beside-a-definition", Always, IN_TOKYO, [], ["* A floating or DATE value uses the projection zone, never a definition"]
        => Rows(&[event(17, "w1@example.com", IN_TOKYO_TWICE)]), &[],
        "The projection zone is Asia/Tokyo of the bundled data. The definition has the same name, but a floating value asks for no name.", "";
    "all-day-event-beside-a-definition", Always, IN_TOKYO, [], ["* A floating or DATE value uses the projection zone, never a definition"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20250329T150000Z", "20250330T150000Z")]))]), &[],
        "A DATE uses the projection zone too. March 30 in Tokyo lasts from March 29 15:00Z for 24 hours. By the definition it would have 23.", "";
    "definition-after-its-event", UnknownNames, IANA, [], ["A definition is a VTIMEZONE directly in a calendar object"]
        => Rows(&[event(4, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "A definition is any VTIMEZONE directly in the object, also one that follows the event.", "";
    "definition-in-a-skipped-component", UnknownNames, IANA, [], ["A definition is a VTIMEZONE directly in a calendar object"]
        => Rows(&[event(19, "w1@example.com", fails(MissingZone, 19, "BEGIN:VEVENT"))]), &[],
        "The VTIMEZONE is not directly in the object, so it defines nothing.", "";
    "two-rows-with-one-faulty-definition", UnknownNames, IANA, [47], ["**The line of a fault** of a definition"]
        => Rows(&[
            event(17, "w1@example.com", fails(OFFSET, 8, "TZOFFSETFROM:x")),
            event(24, "w2@example.com", Items(&[span("20250329T110000Z", "20250329T120000Z")])),
            event(30, "w3@example.com", fails(OFFSET, 8, "TZOFFSETFROM:x")),
        ]), &[],
        "Both rows that ask for Depot have the fault, on line 8. The event in UTC between them has none.", "Lines 17 and 30, the BEGIN lines of the two events.";
    "fragment-before-its-definition", UnknownNames, IANA, [], ["**The line of a fault** of a definition", "**The master**, unless it is undated"]
        => Rows(&[event(12, "w1@example.com", fails(Invalid("UntilType"), 12, "BEGIN:VEVENT"))]), &[],
        "UNTIL is a DATE and the start is not. That fault of the fragment comes before the zone, where the definition is first read.", "";
    "definition-before-the-ends", UnknownNames, IANA, [], ["**The line of a fault** of a definition", "**The master**, unless it is undated"]
        => Rows(&[event(12, "w1@example.com", fails(OFFSET, 8, "TZOFFSETFROM:x"))]), &[],
        "DTEND is before DTSTART. Zoned values are compared when they are compiled, and the zone is asked for before that.", "";
    "override-that-asks-for-the-definition", UnknownNames, IANA, [], ["The caller selects one of three modes", "Else every key is in UTC"]
        => Rows(&[event(17, "w1@example.com", Items(&[("20250329T110000Z", "20250330T100000Z", "20250330T110000Z")]))]), &[DEPOT],
        "There is no master and the key is in UTC, so the start of the override names Depot. Noon on March 30 is 10:00Z.", "";
    "faulty-definition-that-an-override-asks-for", UnknownNames, IANA, [47], ["**The line of a fault** of a definition"]
        => Rows(&[event(12, "w1@example.com", fails(OFFSET, 8, "TZOFFSETFROM:x"))]), &[],
        "The key of the second override is the first value that needs a zone. The fault names the line of the definition and not that override.", "The same error on line 17, the BEGIN of the second override.";
    "fault-of-an-override-before-the-definition", UnknownNames, IANA, [], ["**The line of a fault** of a definition", "an RRULE, RDATE, EXDATE or EXRULE, `Unsupported(Property)`"]
        => Rows(&[event(12, "w1@example.com", fails(PROPERTY, 12, "BEGIN:VEVENT"))]), &[],
        "The RRULE is refused before the basis of the key is checked, and only there the zone is asked for.", "";
};

/// The name of a definition.
const NAMES: &[Case] = cases! {
    "name-with-escapes", UnknownNames, IANA, [49], ["The value is TEXT, decoded [like a UID]", "**The name of a definition**"]
        => Rows(&[event(17, "w1@example.com", BOTH_DAYS)]), &[DEPOT.named("Depot, East; \\ Hall")],
        "As TEXT the property is `Depot, East; \\ Hall`, which is the text between the quotes of the parameter.", "`MissingZone`, since the two are written differently.";
    "name-with-another-backslash", UnknownNames, IANA, [], ["The value is TEXT, decoded [like a UID]"]
        => Rows(&[event(17, "w1@example.com", BOTH_DAYS)]), &[DEPOT.named("Depot\\East")],
        "A backslash in front of E stands for itself, so nothing changes in the property.", "";
    "parameter-with-an-escape-of-text", UnknownNames, IANA, [49], ["The value is TEXT, decoded [like a UID]"]
        => Rows(&[event(17, "w1@example.com", fails(MissingZone, 17, "BEGIN:VEVENT"))]), &[],
        "The property is `Depot, East`. A parameter is not TEXT, so it keeps its backslash and the two differ.", "March 29 from 11:00Z and March 30 from 10:00Z, since both are written alike.";
    "parameter-with-a-caret", UnknownNames, IANA, [], ["The value is TEXT, decoded [like a UID]"]
        => Rows(&[event(17, "w1@example.com", BOTH_DAYS)]), &[DEPOT.named("Depot^1")],
        "In the parameter `^^` is `^`. In TEXT a `^` has no meaning.", "";
    "name-in-another-case", UnknownNames, IANA, [], ["The value is TEXT, decoded [like a UID]"]
        => Rows(&[event(17, "w1@example.com", fails(MissingZone, 17, "BEGIN:VEVENT"))]), &[],
        "The two texts do not have the same octets.", "";
    "name-with-a-blank-at-the-end", UnknownNames, IANA, [], ["The value is TEXT, decoded [like a UID]"]
        => Rows(&[event(17, "w1@example.com", fails(MissingZone, 17, "BEGIN:VEVENT"))]), &[],
        "The blank is part of the value.", "";
    "name-with-a-slash-in-front", UnknownNames, IANA, [], ["The value is TEXT, decoded [like a UID]"]
        => Rows(&[event(17, "w1@example.com", BOTH_DAYS), event(24, "w2@example.com", fails(MissingZone, 24, "BEGIN:VEVENT"))]), &[DEPOT.named("/example.com/Depot")],
        "The slash is part of both texts. The second event has none.", "";
    "definition-without-a-name", UnknownNames, IANA, [48], ["**The name of a definition**"]
        => Rows(&[event(16, "w1@example.com", fails(MissingZone, 16, "BEGIN:VEVENT"))]), &[],
        "There is no TZID, so the component defines nothing.", "The stream fails.";
    "definition-with-an-empty-name", UnknownNames, IANA, [48], ["**The name of a definition**"]
        => Rows(&[event(17, "w1@example.com", fails(MissingZone, 17, "BEGIN:VEVENT"))]), &[],
        "The value is empty.", "The stream fails.";
    "definition-with-its-name-twice", UnknownNames, IANA, [48], ["**The name of a definition**"]
        => Rows(&[event(18, "w1@example.com", fails(MissingZone, 18, "BEGIN:VEVENT"))]), &[],
        "Two lines have the name TZID. That both say the same does not matter.", "The stream fails with `Invalid(IcalRepeated)` on line 6.";
    "name-beside-a-malformed-tzid", UnknownNames, IANA, [], ["**The name of a definition**", "2. it is malformed, or has a control character"]
        => Rows(&[event(18, "w1@example.com", fails(LINE, 6, "TZID"))]), &[],
        "Line 6 is not well formed, so exactly one well-formed line has the name TZID and the definition is that of Depot. When it is read, line 6 is its first fault.", "";
    "name-with-a-control-in-its-line", UnknownNames, IANA, [48], ["**The name of a definition**"]
        => Rows(&[event(17, "w1@example.com", fails(MissingZone, 17, "BEGIN:VEVENT"))]), &[],
        "The control character is in a skipped parameter, but the line has one.", "The stream fails with `Invalid(ContentLine)` on line 5.";
    "name-with-parameters", UnknownNames, IANA, [], ["**The name of a definition**", "| TZID | VTIMEZONE | TEXT |"]
        => Rows(&[event(17, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "TEXT is the allowed VALUE, in any case and with quotes. LANGUAGE is skipped.", "";
    "name-with-another-value-type", UnknownNames, IANA, [48], ["**The name of a definition**", "| TZID | VTIMEZONE | TEXT |"]
        => Rows(&[event(17, "w1@example.com", fails(MissingZone, 17, "BEGIN:VEVENT"))]), &[],
        "URI is not allowed. The line has a fault in its parameters, so there is no name.", "The stream fails with `Unsupported(ValueType)` on line 5.";
    "name-with-64-parameters", UnknownNames, IANA, [], ["**The name of a definition**"]
        => Rows(&[event(17, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "64 parameters are the limit.", "";
    "name-with-65-parameters", UnknownNames, IANA, [], ["**The name of a definition**"]
        => Rows(&[event(17, "w1@example.com", fails(MissingZone, 17, "BEGIN:VEVENT"))]), &[],
        "The 65th parameter is a fault in the parameters, so there is no name and no `InputLimit`.", "";
    "name-in-an-observance", UnknownNames, IANA, [], ["**The name of a definition**", "| TZNAME, COMMENT, LAST-MODIFIED, TZURL and any other name"]
        => Rows(&[event(18, "w1@example.com", BOTH_DAYS), event(25, "w2@example.com", fails(MissingZone, 25, "BEGIN:VEVENT"))]), &[DEPOT],
        "The TZID in the observance is not directly in the VTIMEZONE. It neither names the definition nor makes a second name.", "";
    "nameless-definition-with-a-fault", UnknownNames, IANA, [], ["**The name of a definition**"]
        => Rows(&[event(24, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The first VTIMEZONE defines nothing and is never examined. It is no definition of Depot to compare with either.", "";
};

/// Reading a definition.
const READING: &[Case] = cases! {
    "forms-that-are-accepted", UnknownNames, IANA, [], ["A definition is read when a row first asks for its name", "| DTSTART | Observance |", "| TZOFFSETFROM, TZOFFSETTO | Observance |", "| RRULE | Observance |", "| RDATE | Observance |", "| TZNAME, COMMENT, LAST-MODIFIED, TZURL and any other name", "| VTIMEZONE, with STANDARD and DAYLIGHT |"]
        => Rows(&[event(22, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "Names, `T`, value types and the names of the components are read in any case, the properties stand in any order, and `TZOFFSETFROM` is folded. TZID and RANGE are skipped on it. A control character in TZNAME is no fault, since TZNAME is skipped. The rule gives March 30 once. The two RDATE values repeat the offset in force.", "";
    "names-of-this-table-in-another-place", UnknownNames, IANA, [], ["| TZNAME, COMMENT, LAST-MODIFIED, TZURL and any other name"]
        => Rows(&[event(23, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The six lines beside TZID are directly in the VTIMEZONE and not in an observance, so they are skipped. Each is well formed.", "";
    "components-in-a-definition", UnknownNames, IANA, [], ["A definition is read when a row first asks for its name"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "Observances are directly in the VTIMEZONE. The STANDARD in X-A, the one in DAYLIGHT and the VEVENT are parts of components that are skipped, with a malformed line too.", "";
    "offsets-that-are-none", UnknownNames, IANA, [], ["**An offset** is `+` or `-`", "| `IcalOffset` | TZOFFSETFROM or TZOFFSETTO is missing or is no UTC offset |", "6. it has a fault in its value"]
        => Rows(&[
            event(132, "w1@example.com", fails(OFFSET, 8, "TZOFFSETFROM:")),
            event(138, "w2@example.com", fails(OFFSET, 16, "TZOFFSETFROM:+")),
            event(144, "w3@example.com", fails(OFFSET, 24, "TZOFFSETFROM:0100")),
            event(150, "w4@example.com", fails(OFFSET, 32, "TZOFFSETFROM:+01")),
            event(156, "w5@example.com", fails(OFFSET, 40, "TZOFFSETFROM:+01:00")),
            event(162, "w6@example.com", fails(OFFSET, 48, "TZOFFSETFROM:+01000")),
            event(168, "w7@example.com", fails(OFFSET, 56, "TZOFFSETFROM:+01 00")),
            event(174, "w8@example.com", fails(OFFSET, 64, "TZOFFSETFROM: +0100")),
            event(180, "w9@example.com", fails(OFFSET, 72, "TZOFFSETFROM:+0100 ")),
            event(186, "w10@example.com", fails(OFFSET, 80, "TZOFFSETFROM:+2400")),
            event(192, "w11@example.com", fails(OFFSET, 88, "TZOFFSETFROM:+0160")),
            event(198, "w12@example.com", fails(OFFSET, 96, "TZOFFSETFROM:+010060")),
            event(204, "w13@example.com", fails(OFFSET, 104, "TZOFFSETFROM:-0000")),
            event(210, "w14@example.com", fails(OFFSET, 112, "TZOFFSETFROM:-000000")),
            event(216, "w15@example.com", fails(OFFSET, 120, "TZOFFSETFROM:−0100")),
            event(222, "w16@example.com", fails(OFFSET, 128, "TZOFFSETFROM:+01000000")),
        ]), &[],
        "In this order: nothing, a sign alone, no sign, no minutes, a colon, five digits, a blank inside, in front and at the end, the hour 24, the minute 60, the second 60, zero with a minus in both forms, U+2212 for the minus, and eight digits.", "";
    "offsets-at-their-bounds", UnknownNames, IANA, [], ["**An offset** is `+` or `-`", "**Gaps and overlaps** of such a zone", "* **A version.** A definition with a single observance"]
        => Rows(&[
            event(76, "w1@example.com", Items(&[span("20250328T120001Z", "20250328T130001Z")])),
            event(82, "w2@example.com", Items(&[span("20250330T115959Z", "20250330T125959Z")])),
            event(88, "w3@example.com", Items(&[span("20250329T110000Z", "20250329T120000Z")])),
            event(94, "w4@example.com", Items(&[span("20250329T120000Z", "20250329T130000Z")])),
            event(100, "w5@example.com", Items(&[span("20250329T120000Z", "20250329T130000Z")])),
            event(106, "w6@example.com", Items(&[span("20250329T120100Z", "20250329T130100Z")])),
            event(112, "w7@example.com", Items(&[span("20250329T120001Z", "20250329T130001Z")])),
            event(118, "w8@example.com", Items(&[span("20250329T110100Z", "20250329T120100Z")])),
            event(124, "w9@example.com", Items(&[span("20250328T130000Z", "20250328T140000Z")])),
        ]), &[whole(86399, &[], "vtimezone-4484ebe43c914e96").named("D1"), whole(-86399, &[], "vtimezone-6d282c356e19e555").named("D2"), whole(3600, &[], "vtimezone-738d78024b6d673c").named("D3"), whole(0, &[], "vtimezone-af63ad4c86019caf").named("D4"), whole(0, &[], "vtimezone-af63ad4c86019caf").named("D5"), whole(-60, &[], "vtimezone-de64d717de06c0ae").named("D6"), whole(-1, &[], "vtimezone-07d00b07b497d12b").named("D7"), whole(3540, &[], "vtimezone-8e55f1025ad2d739").named("D8"), whole(82800, &[], "vtimezone-982808057c0d59bd").named("D9")],
        "Each definition has one offset at all times, so each event is at 12:00 on March 29 less that offset. 12:00 − 23:59:59 is 12:00:01 on the day before. The forms with and without seconds of zero give one version. That of +0100 is the hash of `3600`.", "";
    "starts-of-an-observance-at-fault", UnknownNames, IANA, [], ["**DTSTART and RDATE** hold clock readings", "1. it ends in `Z` or `z`", "2. it is not eight digits, `T` or `t`", "3. its seconds are 60", "4. there is no such date or time", "| `IcalOnset` | DTSTART or RDATE of an observance"]
        => Rows(&[
            event(156, "w1@example.com", fails(ONSET, 7, "DTSTART;TZID=Depot:20250330T020000")),
            event(162, "w2@example.com", fails(ONSET, 15, "DTSTART;TZID=Depot:x")),
            event(168, "w3@example.com", fails(ONSET, 23, "DTSTART:20250330T010000Z")),
            event(174, "w4@example.com", fails(ONSET, 31, "DTSTART:20250330t010000z")),
            event(180, "w5@example.com", fails(ONSET, 39, "DTSTART:Z")),
            event(186, "w6@example.com", fails(ONSET, 47, "DTSTART:20250330T010060Z")),
            event(192, "w7@example.com", fails(FORM, 55, "DTSTART:")),
            event(198, "w8@example.com", fails(FORM, 63, "DTSTART:20250330 ")),
            event(204, "w9@example.com", fails(FORM, 71, "DTSTART:20250330T0200")),
            event(210, "w10@example.com", fails(FORM, 79, "DTSTART:20250330 020000")),
            event(216, "w11@example.com", fails(FORM, 87, "DTSTART:20250330T020000,20250331T020000")),
            event(222, "w12@example.com", fails(FORM, 95, "DTSTART:2025033xT020060")),
            event(228, "w13@example.com", fails(LEAP, 103, "DTSTART:20250330T020060")),
            event(234, "w14@example.com", fails(LEAP, 111, "DTSTART:20250230T250060")),
            event(240, "w15@example.com", fails(NO_DATE, 119, "DTSTART:20250230T020000")),
            event(246, "w16@example.com", fails(NO_DATE, 127, "DTSTART:20250330T240000")),
            event(252, "w17@example.com", fails(NO_DATE, 135, "DTSTART:20250330T026000")),
            event(258, "w18@example.com", fails(NO_DATE, 143, "DTSTART:20250330T020061")),
            event(264, "w19@example.com", fails(NO_DATE, 151, "DTSTART:00000330T020000")),
        ]), &[],
        "A TZID comes before the value, whatever that is. Of a value the first question is a final `Z`, also behind the second 60 and alone. Then comes its form: nothing, a date with a blank, four digits of time, a blank for `T`, two values, a letter in the date. Then the second 60, also with a date that does not exist. Then February 30, the hour 24, the minute 60, the second 61 and the year 0000.", "";
    "parameters-of-a-start-at-fault", UnknownNames, IANA, [], ["**DTSTART and RDATE** hold clock readings", "5. it has a fault in [its parameters]"]
        => Rows(&[
            event(60, "w1@example.com", fails(VALUE_TYPE, 7, "DTSTART;VALUE=DATE:20250330")),
            event(66, "w2@example.com", fails(VALUE_TYPE, 15, "DTSTART;TZID=Depot;VALUE=DATE:20250330")),
            event(72, "w3@example.com", fails(EMPTY, 23, "DTSTART;TZID=:20250330T020000")),
            event(78, "w4@example.com", fails(PARAMETER, 31, "DTSTART;TZID=Depot;X-A:20250330T020000")),
            event(84, "w5@example.com", fails(QUOTES, 39, "DTSTART;TZID=\"Depot:20250330T020000")),
            event(90, "w6@example.com", fails(TWICE, 47, "DTSTART;TZID=Depot;TZID=Depot:20250330T020000")),
            event(96, "w7@example.com", fails(LINE, 55, "DTSTART;X-A=1")),
        ]), &[],
        "That DTSTART has a TZID is a fault of its value. Every fault of a parameter comes before it, also one that stands behind the TZID. The last line has no `:`.", "";
    "extra-onsets-at-fault", UnknownNames, IANA, [], ["**DTSTART and RDATE** hold clock readings", "| RDATE | Observance |", "1. it ends in `Z` or `z`", "2. it is not eight digits, `T` or `t`", "3. its seconds are 60", "4. there is no such date or time"]
        => Rows(&[
            event(103, "w1@example.com", fails(ONSET, 8, "RDATE;TZID=Depot:20250330T020000")),
            event(109, "w2@example.com", fails(ONSET, 17, "RDATE:20250330T020000,20250331T020000Z")),
            event(115, "w3@example.com", fails(FORM, 26, "RDATE:,20250330T020000Z")),
            event(121, "w4@example.com", fails(FORM, 35, "RDATE:20250330T020000,")),
            event(127, "w5@example.com", fails(FORM, 44, "RDATE:20250330T020000,,20250331T020000Z")),
            event(133, "w6@example.com", fails(NO_DATE, 53, "RDATE:20250230T020000,20250330T020060")),
            event(139, "w7@example.com", fails(LEAP, 62, "RDATE:20250330T020060,20250230T020000")),
            event(145, "w8@example.com", fails(FORM, 71, "RDATE:20250330T020000/PT1H")),
            event(151, "w9@example.com", fails(VALUE_TYPE, 80, "RDATE;VALUE=PERIOD:20250330T020000/PT1H")),
            event(157, "w10@example.com", fails(VALUE_TYPE, 89, "RDATE;VALUE=DATE:20250330")),
            event(163, "w11@example.com", fails(FORM, 98, "RDATE:20250330")),
        ]), &[],
        "The values are read from left to right, and each is finished before the next one. An empty value has no form of a time. PERIOD and DATE are not allowed here.", "";
    "rules-of-an-observance-at-fault", UnknownNames, IANA, [], ["**The RRULE** has [the faults of a rule]", "| RRULE | Observance |", "6. it has a fault in its value", "| Nothing before or after the `=` |", "4. A refused combination, in this order"]
        => Rows(&[
            event(184, "w1@example.com", fails(Invalid("RulePart"), 8, "RRULE:")),
            event(190, "w2@example.com", fails(Invalid("Frequency"), 17, "RRULE:FREQ=FORTNIGHTLY")),
            event(196, "w3@example.com", fails(Invalid("EmptyRulePart"), 26, "RRULE:FREQ=YEARLY;BYMONTH=")),
            event(202, "w4@example.com", fails(Unsupported("RulePart"), 35, "RRULE:FREQ=YEARLY;X-A=1")),
            event(208, "w5@example.com", fails(Invalid("PositiveInteger"), 44, "RRULE:FREQ=YEARLY;COUNT=0")),
            event(214, "w6@example.com", fails(Invalid("SelectorRange"), 53, "RRULE:FREQ=YEARLY;BYMONTH=13")),
            event(220, "w7@example.com", fails(LEAP, 62, "RRULE:FREQ=YEARLY;BYSECOND=60")),
            event(226, "w8@example.com", fails(Invalid("DuplicateRulePart"), 71, "RRULE:FREQ=YEARLY;FREQ=YEARLY")),
            event(232, "w9@example.com", fails(Invalid("RuleWhitespace"), 80, "RRULE:FREQ=YEARLY;BYDAY= SU")),
            event(238, "w10@example.com", fails(Invalid("NonAsciiRule"), 89, "RRULE:FREQ=YEARLYé")),
            event(244, "w11@example.com", fails(Invalid("MissingFrequency"), 98, "RRULE:BYMONTH=3")),
            event(250, "w12@example.com", fails(Invalid("CountWithUntil"), 107, "RRULE:FREQ=YEARLY;COUNT=2;UNTIL=20300101")),
            event(256, "w13@example.com", fails(Invalid("WeeklyMonthDay"), 116, "RRULE:FREQ=WEEKLY;BYMONTHDAY=1")),
            event(262, "w14@example.com", fails(Invalid("PositionAlone"), 125, "RRULE:FREQ=YEARLY;BYSETPOS=1;UNTIL=20300101")),
            event(268, "w15@example.com", fails(Invalid("UntilType"), 134, "RRULE:FREQ=YEARLY;UNTIL=20300330T020000")),
            event(274, "w16@example.com", fails(Invalid("UntilType"), 143, "RRULE:FREQ=YEARLY;UNTIL=20300330")),
            event(280, "w17@example.com", fails(FORM, 152, "RRULE:FREQ=YEARLY;UNTIL=2030")),
            event(286, "w18@example.com", fails(NO_DATE, 161, "RRULE:FREQ=YEARLY;UNTIL=20300230T010000Z")),
            event(292, "w19@example.com", fails(LEAP, 170, "RRULE:FREQ=YEARLY;UNTIL=20300330T010060Z")),
            event(298, "w20@example.com", fails(VALUE_TYPE, 179, "RRULE;VALUE=TEXT:FREQ=YEARLY")),
        ]), &[],
        "The faults of steps 1 to 4 have the errors that they have in a fragment, but they name the line of the RRULE. An UNTIL that is no UTC time is asked for after them, so `COUNT` with `UNTIL` and `BYSETPOS` alone come before it. A second of 60 is refused, since the start of an observance is never a DATE.", "";
    "until-before-the-start-of-its-rule", UnknownNames, IANA, [], ["**The RRULE** has [the faults of a rule]", "* *dates(o)* are the values of its RDATE lines"]
        => Rows(&[event(18, "w1@example.com", AT_ELEVEN), event(40, "w2@example.com", BOTH_DAYS)]), &[whole(7200, &[("20241027T010000Z", 3600)], "vtimezone-f70f86e6ad914173"), DEPOT.named("Annex")],
        "UNTIL is before the start, which is no fault in an observance. The rule gives no label, so in Depot +01:00 stays. In Annex an RDATE gives March 30, and UNTIL does not limit it.", "";
    "prose-in-an-observance", UnknownNames, IANA, [8], ["A malformed line fails the definition for the reason of Choice 8", "2. it is malformed, or has a control character"]
        => Rows(&[event(18, "w1@example.com", fails(LINE, 10, "Clocks"))]), &[],
        "The line has no `;` or `:` after its name. It may be a broken RRULE, so it is not skipped.", "The line is skipped, and the event is on March 29 from 11:00Z and March 30 from 10:00Z.";
    "prose-in-a-definition", UnknownNames, IANA, [], ["A malformed line fails the definition for the reason of Choice 8", "2. it is malformed, or has a control character"]
        => Rows(&[event(18, "w1@example.com", fails(LINE, 16, "Depot time"))]), &[],
        "A malformed line directly in the VTIMEZONE, after its observances. It fails the row and not the stream.", "";
    "order-of-the-faults-of-one-line", UnknownNames, IANA, [], ["**The faults of a definition** are found line by line", "2. it is malformed, or has a control character", "3. it is an EXDATE or EXRULE in an observance", "4. it is a second DTSTART, TZOFFSETFROM or TZOFFSETTO", "5. it has a fault in [its parameters]", "6. it has a fault in its value", "| EXDATE, EXRULE | Observance |"]
        => Rows(&[
            event(77, "w1@example.com", fails(LINE, 8, "RDATE;X-A=\x01")),
            event(83, "w2@example.com", fails(LINE, 17, "DTSTART;VALUE=DATE:x\x01")),
            event(89, "w3@example.com", fails(REFUSED, 26, "EXDATE:x\x01")),
            event(95, "w4@example.com", fails(REFUSED, 35, "EXRULE;X-B")),
            event(101, "w5@example.com", fails(REFUSED, 44, "EXRULE;X-A:")),
            event(107, "w6@example.com", fails(REPEATED, 53, "DTSTART;X-A:y")),
            event(113, "w7@example.com", fails(Unsupported("MultipleRules"), 63, "RRULE;X-A:FREQ=x")),
            event(119, "w8@example.com", fails(VALUE_TYPE, 72, "RDATE;VALUE=TEXT:x")),
        ]), &[],
        "A control character comes first on a property that is read, before a parameter, a value and a repetition. On EXDATE and EXRULE, which are refused, neither it nor a parameter matters. That holds for `EXRULE;X-B` too, which has no `:`: a line is well formed if `;` follows its name. A second DTSTART or RRULE is refused before its parameters are read. A bad value type comes before the value.", "";
    "excluded-onset", UnknownNames, IANA, [57], ["3. it is an EXDATE or EXRULE in an observance", "| EXDATE, EXRULE | Observance |"]
        => Rows(&[event(19, "w1@example.com", fails(REFUSED, 14, "EXDATE"))]), &[],
        "EXDATE is no property of an observance.", "March 29 from 11:00Z and March 30 from 10:00Z.";
    "second-rule-of-an-observance", UnknownNames, IANA, [59], ["4. it is a second DTSTART, TZOFFSETFROM or TZOFFSETTO"]
        => Rows(&[event(19, "w1@example.com", fails(Unsupported("MultipleRules"), 14, "RRULE:FREQ=YEARLY;BYMONTH=9"))]), &[],
        "One RRULE at most. The fault names the second.", "March 29 from 11:00Z and March 30 from 10:00Z.";
    "properties-that-occur-twice", UnknownNames, IANA, [], ["4. it is a second DTSTART, TZOFFSETFROM or TZOFFSETTO", "| TZOFFSETFROM, TZOFFSETTO | Observance |", "| DTSTART | Observance |"]
        => Rows(&[
            event(31, "w1@example.com", fails(REPEATED, 9, "TZOFFSETFROM:+0200")),
            event(37, "w2@example.com", fails(REPEATED, 19, "TZOFFSETTO:+0100")),
            event(43, "w3@example.com", fails(REPEATED, 26, "DTSTART:20240101T000000")),
        ]), &[],
        "In the first the two values differ, in the others they are equal. The fault names the second line.", "";
    "observances-that-lack-a-property", UnknownNames, IANA, [], ["**The faults of a definition** are found line by line", "Four faults come from a BEGIN or END line", "| END of an observance | It has no DTSTART", "| END of an observance, after that |"]
        => Rows(&[
            event(58, "w1@example.com", fails(NO_START, 6, "BEGIN:STANDARD")),
            event(64, "w2@example.com", fails(NO_START, 13, "BEGIN:STANDARD")),
            event(70, "w3@example.com", fails(OFFSET, 18, "BEGIN:STANDARD")),
            event(76, "w4@example.com", fails(OFFSET, 25, "BEGIN:STANDARD")),
            event(82, "w5@example.com", fails(OFFSET, 33, "TZOFFSETTO:x")),
            event(88, "w6@example.com", fails(NO_START, 38, "BEGIN:STANDARD")),
            event(94, "w7@example.com", fails(OFFSET, 53, "BEGIN:DAYLIGHT")),
        ]), &[],
        "What is missing is found at the END line and names the BEGIN line. A missing DTSTART comes before a missing offset. The fifth has a bad line before its END, which comes first. In the sixth the first observance ends before the bad line of the second. In the last the second observance has no TZOFFSETTO.", "";
    "definitions-without-an-observance", UnknownNames, IANA, [], ["Four faults come from a BEGIN or END line", "| END of the VTIMEZONE | It has no observance", "| `IcalObservance` | A VTIMEZONE has no observance, or no onset |"]
        => Rows(&[
            event(21, "w1@example.com", fails(OBSERVANCE, 4, "BEGIN:VTIMEZONE")),
            event(27, "w2@example.com", fails(OBSERVANCE, 7, "BEGIN:VTIMEZONE")),
            event(33, "w3@example.com", fails(LINE, 19, "Room 4")),
        ]), &[],
        "The first has only its name. The second has a STANDARD in a component that is skipped, which is no observance. In the third the malformed line comes before the END line.", "";
};

/// Several definitions of one name.
const EQUAL: &[Case] = cases! {
    "one-definition-twice", UnknownNames, IANA, [50], ["**Several definitions of one name** in an object", "Two definitions are equal as read"]
        => Rows(&[event(30, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The two are equal, so they are one.", "The same. The first one counts.";
    "two-definitions-that-differ", UnknownNames, IANA, [50], ["**Several definitions of one name** in an object", "| `IcalConflict` | Two definitions of one TZID differ"]
        => Rows(&[event(30, "w1@example.com", fails(CONFLICT, 17, "BEGIN:VTIMEZONE"))]), &[],
        "The last offsets differ. The fault names the later definition.", "March 29 from 11:00Z and March 30 from 10:00Z, by the first one.";
    "one-definition-in-two-forms", UnknownNames, IANA, [], ["Two definitions are equal as read", "* DTSTART, as a clock reading,", "* TZOFFSETFROM and TZOFFSETTO, each as a number", "* RDATE, as the set of the clock readings"]
        => Rows(&[event(36, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "STANDARD and DAYLIGHT, TZNAME, comments and the order of the lines do not count. `+020000` is +0200. The RDATE lines of both have the set March 29, 2026 and March 28, 2027. Those onsets repeat +02:00.", "";
    "one-rule-in-two-forms", UnknownNames, IANA, [], ["* RRULE: both have none, or both have the same parts"]
        => Rows(&[event(32, "w1@example.com", BOTH_DAYS)]), &[THREE],
        "Case, order, leading zeros and repeated values do not count, and INTERVAL=1 and WKST=MO are what a missing part means. The rule gives March 31, 2024 and March 30, 2025, both at 01:00Z. Before the first of them +01:00 holds.", "";
    "one-until-in-two-forms", UnknownNames, IANA, [], ["* RRULE: both have none, or both have the same parts"]
        => Rows(&[event(32, "w1@example.com", BOTH_DAYS)]), &[THREE],
        "UNTIL is compared as an instant. The onset of March 30, 2025 is that instant and is included.", "";
    "definitions-that-differ-as-read", UnknownNames, IANA, [], ["**Several definitions of one name** in an object", "Two definitions are equal as read", "* DTSTART, as a clock reading,", "* RDATE, as the set of the clock readings", "* RRULE: both have none, or both have the same parts"]
        => Rows(&[
            event(203, "w1@example.com", fails(CONFLICT, 17, "BEGIN:VTIMEZONE")),
            event(209, "w2@example.com", fails(CONFLICT, 43, "BEGIN:VTIMEZONE")),
            event(215, "w3@example.com", fails(CONFLICT, 74, "BEGIN:VTIMEZONE")),
            event(221, "w4@example.com", fails(CONFLICT, 101, "BEGIN:VTIMEZONE")),
            event(227, "w5@example.com", fails(CONFLICT, 123, "BEGIN:VTIMEZONE")),
            event(233, "w6@example.com", fails(CONFLICT, 140, "BEGIN:VTIMEZONE")),
            event(239, "w7@example.com", fails(CONFLICT, 158, "BEGIN:VTIMEZONE")),
            event(245, "w8@example.com", fails(CONFLICT, 176, "BEGIN:VTIMEZONE")),
            event(251, "w9@example.com", fails(CONFLICT, 194, "BEGIN:VTIMEZONE")),
        ]), &[],
        "No rule is expanded for this. The pairs differ in the order of the observances, in their number, in an RDATE that repeats DTSTART, in DTSTART and TZOFFSETFROM of one onset, in an RRULE that gives only DTSTART, in a BYMONTH that DTSTART implies, in COUNT for UNTIL, in a WKST that has no effect, and in 5SU for SU, which here select one day.", "";
    "fault-in-a-second-definition", UnknownNames, IANA, [], ["**Several definitions of one name** in an object"]
        => Rows(&[event(25, "w1@example.com", fails(OFFSET, 21, "TZOFFSETFROM:x"))]), &[],
        "The second is read to its end before it is compared, so its own fault comes before the conflict.", "";
    "fault-in-a-third-definition", UnknownNames, IANA, [], ["**Several definitions of one name** in an object"]
        => Rows(&[event(33, "w1@example.com", fails(CONFLICT, 17, "BEGIN:VTIMEZONE"))]), &[],
        "The second is compared as soon as it is read, before the third is.", "";
    "fault-in-a-first-definition", UnknownNames, IANA, [], ["**Several definitions of one name** in an object"]
        => Rows(&[event(25, "w1@example.com", fails(OFFSET, 8, "TZOFFSETFROM:x"))]), &[],
        "The first is read before the second.", "";
    "third-definition-that-differs", UnknownNames, IANA, [], ["**Several definitions of one name** in an object"]
        => Rows(&[event(38, "w1@example.com", fails(CONFLICT, 30, "BEGIN:VTIMEZONE"))]), &[],
        "The second equals the first and the third does not.", "";
    "conflict-before-the-faults-of-the-zone", UnknownNames, IANA, [], ["**Several definitions of one name** in an object", "**The line of a fault** of a definition", "**The faults of the zone** are looked for"]
        => Rows(&[event(26, "w1@example.com", fails(CONFLICT, 13, "BEGIN:VTIMEZONE"))]), &[],
        "The rule of the first asks for February 30, so it has no onset. That is a fault of the zone, and those come after all faults of reading.", "";
    "two-equal-definitions-without-an-onset", UnknownNames, IANA, [], ["**Several definitions of one name** in an object", "4. there is no onset at all"]
        => Rows(&[event(22, "w1@example.com", fails(OBSERVANCE, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The two are equal and the first is used. Its fault names its own BEGIN line.", "";
};

/// The onsets of an observance.
const ONSETS: &[Case] = cases! {
    "definition-as-exchange-writes-it", UnknownNames, IANA, [52], ["* A start that its rule does not generate is no onset", "* *rule(o)* are the labels that", "* **A start in 1601.**"]
        => Rows(&[event(19, "w1@example.com", BOTH_DAYS)]), &[begins(3600, &[("16010325T010000Z", 7200), ("16011028T010000Z", 3600)], &[("20250330T005959Z", 3600), ("20250330T010000Z", 7200), ("20251026T005959Z", 7200), ("20251026T010000Z", 3600), ("99991231T235959Z", 3600)]).named("Depot Standard Time")],
        "January 1, 1601 was a Monday and no Sunday in March or October, so neither start is an onset. March 1, 1601 was a Thursday, and its last Sunday is the 25th. October 1 was a Monday, and its last Sunday is the 28th. In 2025 they are March 30 and October 26. Every onset is at 01:00Z.", "Row `Invalid(IcalConflict)`, line 4: both starts would be onsets at 01:00Z on January 1, 1601, with different offsets.";
    "definition-as-outlook-writes-it", UnknownNames, IANA, [], ["* *rule(o)* are the labels that", "labels(o) = {start(o)}", "* A definition as Outlook writes it, with one yearly rule"]
        => Rows(&[event(19, "w1@example.com", BOTH_DAYS)]), &[begins(3600, &[("16010325T010000Z", 7200), ("16011028T010000Z", 3600)], &[("20250330T005959Z", 3600), ("20250330T010000Z", 7200), ("20251026T005959Z", 7200), ("20251026T010000Z", 3600), ("99991231T235959Z", 3600)]).named("Depot Standard Time")],
        "The starts are the last Sundays of October and March 1601, which the rules generate. The zone is the one of the file with January 1, 1601. Each rule has 8,399 periods, and the days of both are 2 × 8,399 × 366 = 6,148,068.", "";
    "change-of-rules", UnknownNames, IANA, [], ["* Observances overlap freely", "* *rule(o)* are the labels that"]
        => Rows(&[event(31, "w1@example.com", Items(&[span("20050320T170000Z", "20050320T180000Z"), span("20060320T170000Z", "20060320T180000Z"), span("20070320T160000Z", "20070320T170000Z"), span("20080320T160000Z", "20080320T170000Z")])), event(38, "w2@example.com", Items(&[span("20051101T170000Z", "20051101T180000Z"), span("20061101T170000Z", "20061101T180000Z"), span("20071101T160000Z", "20071101T170000Z"), span("20081101T160000Z", "20081101T170000Z")]))]), &[begins(-18000, &[("20000402T070000Z", -14400), ("20001029T060000Z", -18000)], &[("20060402T065959Z", -18000), ("20060402T070000Z", -14400), ("20061029T055959Z", -14400), ("20061029T060000Z", -18000), ("20070311T065959Z", -18000), ("20070311T070000Z", -14400), ("20071104T055959Z", -14400), ("20071104T060000Z", -18000)])],
        "The first pair of rules ends in 2006 and the second begins in 2007. Each UNTIL is the last onset itself and includes it. March 20 is before the first Sunday of April in 2005 and 2006, −05:00, and after the second Sunday of March in 2007 and 2008, −04:00. November 1 is after the last Sunday of October in 2005 and 2006. In 2007 the first Sunday of November is the 4th and in 2008 the 2nd, so November 1 still has −04:00.", "";
    "start-that-spends-no-count", UnknownNames, IANA, [52], ["* A start that its rule does not generate is no onset"]
        => Rows(&[event(19, "w1@example.com", BOTH_DAYS)]), &[THREE],
        "The two starts are no onsets. The first rule gives March 31, 2024 and March 30, 2025, and the second October 27, 2024.", "Row `Invalid(IcalConflict)`, line 4: both starts would be onsets at 01:00Z on January 1, 2024.";
    "count-of-425-from-1601", UnknownNames, IANA, [], ["* **The count.** From 1601 to 2024 are 424 years", "* A start that its rule does not generate is no onset"]
        => Rows(&[event(18, "w1@example.com", BOTH_DAYS)]), &[whole(3600, &[("16010325T010000Z", 7200), ("20241027T010000Z", 3600), ("20250330T010000Z", 7200)], "vtimezone-4bc0e548e6f4df0f")],
        "The start is no onset and spends no COUNT. The rule gives the last Sunday of each March from 1601 on. The 425th is that of 2025.", "";
    "count-of-424-from-1601", UnknownNames, IANA, [], ["* **The count.** From 1601 to 2024 are 424 years", "* A start that its rule does not generate is no onset"]
        => Rows(&[event(18, "w1@example.com", AT_ELEVEN)]), &[whole(3600, &[("16010325T010000Z", 7200), ("20241027T010000Z", 3600)], "vtimezone-9b9648d754b88283")],
        "The start is no onset and spends no COUNT. The rule gives the last Sunday of each March from 1601 on. The 424th and last is that of 2024, so nothing follows October 27, 2024.", "";
    "start-outside-its-rule", UnknownNames, IANA, [52], ["* A start that its rule does not generate is no onset"]
        => Rows(&[event(18, "w1@example.com", AT_ELEVEN), event(40, "w2@example.com", BOTH_DAYS)]), &[whole(7200, &[("20241027T010000Z", 3600), ("20250401T010000Z", 7200)], "vtimezone-b4462f94da4e28b5"), DEPOT.named("Annex")],
        "March 30 is not April 1, so in Depot the offset changes on April 1 at 01:00Z and both events have +01:00. In Annex an RDATE names the start, which makes it an onset. The onset of April 1 then repeats +02:00.", "In Depot March 30 is at 10:00Z.";
    "interval-of-a-rule-counts-from-its-start", UnknownNames, IANA, [52], ["* A start that its rule does not generate is no onset"]
        => Rows(&[event(13, "w1@example.com", Items(&[span("20260328T110000Z", "20260328T120000Z"), span("20260329T100000Z", "20260329T110000Z")]))]), &[whole(3600, &[("20260329T010000Z", 7200)], "vtimezone-95249570b3ecdf80")],
        "The start is in 2024, so the years are 2024, 2026 and so on. The Sunday of March 2024 is before the start. March 1, 2026 is a Sunday, and the last one is the 29th.", "June 1, 2024 would be an onset too, and March 28 would be at 10:00Z.";
    "rule-that-takes-the-rest-from-its-start", UnknownNames, IANA, [], ["* A start that its rule does not generate is no onset", "* *rule(o)* are the labels that"]
        => Rows(&[event(13, "w1@example.com", Items(&[span("20240309T110000Z", "20240309T120000Z"), span("20240310T100000Z", "20240310T110000Z")]))]), &[whole(3600, &[("20240310T003005Z", 7200)], "vtimezone-203de22eb0839299")],
        "The rule names a month alone. The day 10 and the time 01:30:05 come from the start, which is in January and so no onset. The onset is March 10 at 00:30:05Z.", "";
    "extra-onset-before-the-start", UnknownNames, IANA, [], ["* *dates(o)* are the values of its RDATE lines", "labels(o) = {start(o)}"]
        => Rows(&[event(18, "w1@example.com", Items(&[span("20240330T110000Z", "20240330T120000Z"), span("20240331T100000Z", "20240331T110000Z")]))]), &[THREE],
        "The RDATE is a year before the DTSTART and counts. It is then the first onset of all.", "";
    "onset-given-twice", UnknownNames, IANA, [], ["* *dates(o)* are the values of its RDATE lines", "3. the sum over all o of the size"]
        => Rows(&[event(19, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The rule and both values give one label, and the onsets are a set.", "";
    "until-at-an-onset", UnknownNames, IANA, [], ["* *rule(o)* are the labels that"]
        => Rows(&[event(18, "w1@example.com", BOTH_DAYS)]), &[THREE],
        "The label of March 30, 2025 less +01:00 is 01:00Z, which is UNTIL. That is included.", "";
    "until-a-second-before-an-onset", UnknownNames, IANA, [], ["* *rule(o)* are the labels that"]
        => Rows(&[event(18, "w1@example.com", AT_ELEVEN)]), &[whole(3600, &[("20240331T010000Z", 7200), ("20241027T010000Z", 3600)], "vtimezone-82f2f011f7e298f9")],
        "The label of 2025 is one second after UNTIL, so +01:00 stays from October 2024 on.", "";
    "position-counted-before-the-start", UnknownNames, IANA, [], ["* *rule(o)* are the labels that", "Two limits bound the work of finding onsets"]
        => Rows(&[event(13, "w1@example.com", Items(&[span("20250412T110000Z", "20250412T120000Z"), span("20250413T100000Z", "20250413T110000Z")]))]), &[whole(3600, &[("20250413T010000Z", 7200)], "vtimezone-edc82005f9730a57")],
        "The second Sunday of March 2025 is the 9th, before the start. The Sundays from the start on are not counted anew, so March gives nothing. The second Sunday of April is the 13th. Its onset is 02:00 − 01:00 = 01:00Z, which is UNTIL and included. March and April are 2 periods of the weight 31.", "";
    "position-in-the-last-week", UnknownNames, IANA, [], ["* *rule(o)* are the labels that"]
        => Rows(&[event(13, "w1@example.com", Items(&[span("99991230T120000Z", "99991230T130000Z")])), event(19, "w2@example.com", Items(&[span("99991231T110000Z", "99991231T120000Z")]))]), &[whole(0, &[("99991231T000000Z", 3600)], "vtimezone-4f5432cb4861545e")],
        "December 31, 9999 is a Friday. Its week begins on Monday the 27th and has five days in the supported years. Only those take a position, so the last is the Friday and not a Sunday of the year 10000.", "";
    "position-in-the-first-week", UnknownNames, IANA, [], ["* *rule(o)* are the labels that"]
        => Rows(&[event(13, "w1@example.com", Items(&[span("00010103T120000Z", "00010103T130000Z")]))]), &[whole(-3600, &[("00010101T010000Z", 0)], "vtimezone-41e36e48d87e80db")],
        "January 1 of year 1 is a Monday. With WKST=SU its week begins on a Sunday outside the supported years, which takes no position, so the first is the Monday. The next week begins on January 7, after UNTIL. By the Sunday there would be no onset at all.", "";
    "position-that-the-last-week-lacks", UnknownNames, IANA, [], ["* *rule(o)* are the labels that", "4. there is no onset at all"]
        => Rows(&[event(13, "w1@example.com", fails(OBSERVANCE, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The week of December 27, 9999 has five days in the supported years, so it has no sixth. It is the only week of the rule.", "";
};

/// The offsets of a zone.
const OFFSETS: &[Case] = cases! {
    "time-before-the-first-onset", UnknownNames, IANA, [51], ["* Before the first onset the TZOFFSETFROM of that onset holds", "offset(t) = to(o) for the last onset", "For an observance o let *from(o)* and *to(o)*"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20241026T100000Z", "20241026T110000Z"), span("20241027T110000Z", "20241027T120000Z")]))]), &[DEPOT],
        "October 26 is before both onsets. The first is that of October 27, and its TZOFFSETFROM is +02:00.", "A fault of the row, since the definition does not cover October 26.";
    "first-onset-in-a-later-observance", UnknownNames, IANA, [], ["* Before the first onset the TZOFFSETFROM of that onset holds"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20241026T090000Z", "20241026T100000Z")]))]), &[whole(10800, &[("20241027T000000Z", 3600), ("20250330T010000Z", 7200)], "vtimezone-adcdd38708f45591")],
        "The first onset is the one with the least instant, of the second observance: 03:00 − 03:00 = 00:00Z on October 27. Before it +03:00 holds.", "";
    "first-onset-is-the-first-instant", UnknownNames, IANA, [], ["* Before the first onset the TZOFFSETFROM of that onset holds", "For an observance o let *from(o)* and *to(o)*"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20250327T230000Z", "20250328T000000Z")])), event(23, "w2@example.com", Items(&[span("20250330T120000Z", "20250330T130000Z")]))]), &[whole(46800, &[("20250329T130000Z", 0)], "vtimezone-4df02842c39e6317")],
        "The reading of the first observance is earlier, but 23:00 + 11:00 is March 30 10:00Z and 02:00 − 13:00 is March 29 13:00Z. So +13:00 holds before, and noon on March 28 is 23:00Z on the day before. The onset on March 30 repeats +00:00.", "";
    "two-first-onsets-at-one-instant", UnknownNames, IANA, [], ["* Before the first onset the TZOFFSETFROM of that onset holds"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20241026T100000Z", "20241026T110000Z")]))]), &[whole(7200, &[("20241027T010000Z", 3600)], "vtimezone-f70f86e6ad914173")],
        "Both observances have the onset October 27 at 01:00Z with the offset +01:00, which is no conflict. Before it the TZOFFSETFROM of the first one in the file holds, +02:00.", "";
    "two-first-onsets-in-the-other-order", UnknownNames, IANA, [], ["* Before the first onset the TZOFFSETFROM of that onset holds"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20241026T090000Z", "20241026T100000Z")]))]), &[whole(10800, &[("20241027T010000Z", 3600)], "vtimezone-1c7b20b75bba293b")],
        "Both observances have the onset October 27 at 01:00Z with the offset +01:00, which is no conflict. Before it the TZOFFSETFROM of the first one in the file holds, +03:00.", "";
    "event-at-the-instant-of-an-onset", UnknownNames, IANA, [64], ["* The offset changes at the onset itself"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20250330T010000Z", "20250330T020000Z")]))]), &[DEPOT],
        "At 01:00Z the new offset +02:00 holds, so that instant reads 03:00.", "March 30 from 02:00Z: 03:00 would still be in the gap.";
    "time-after-the-last-onset", UnknownNames, IANA, [], ["* After the last onset its TZOFFSETTO holds"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20251225T100000Z", "20251225T110000Z")])), event(23, "w2@example.com", Items(&[span("99990101T100000Z", "99990101T110000Z")]))]), &[DEPOT],
        "No onset follows March 30, 2025, so +02:00 holds in the next winter and for ever.", "";
    "offset-before-an-onset-that-disagrees", UnknownNames, IANA, [53], ["* TZOFFSETFROM has no other use", "* **A TZOFFSETFROM that disagrees.**"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20250330T023000Z", "20250330T033000Z")]))]), &[whole(7200, &[("20241027T010000Z", 3600), ("20250330T020000Z", 7200)], "vtimezone-84bb049a711395bf")],
        "The onset is 02:00 − 00:00 = 02:00Z, but the offset in force before it is +01:00. The readings from 03:00 to 03:59:59 are missing, and 03:30 is by +01:00 02:30Z.", "`Invalid`.";
    "observance-that-another-one-ends", UnknownNames, IANA, [], ["* Observances overlap freely", "* **An overlapping observance.**"]
        => Rows(&[event(22, "w1@example.com", Items(&[span("20250329T090000Z", "20250329T100000Z"), span("20250330T100000Z", "20250330T110000Z")]))]), &[whole(7200, &[("20241027T010000Z", 3600), ("20250228T230000Z", 10800), ("20250330T010000Z", 7200)], "vtimezone-c7bc7af00001431d")],
        "The third observance begins on February 28 at 23:00Z and its +03:00 holds until the onset of March 30, so noon on March 29 is 09:00Z.", "";
    "observances-under-each-others-names", UnknownNames, IANA, [58], ["* STANDARD, DAYLIGHT and TZNAME have no effect"]
        => Rows(&[event(19, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "What an observance is called says nothing about its offset.", "Each time also has a name, here the wrong one.";
    "onset-that-repeats-the-offset", UnknownNames, IANA, [55], ["The zone is a table: the offset at *first*", "* STANDARD, DAYLIGHT and TZNAME have no effect", "6. two neighbouring changes of the table"]
        => Rows(&[event(28, "w1@example.com", AT_TEN)]), &[whole(7200, &[("20241027T010000Z", 3600), ("20241030T010000Z", 7200)], "vtimezone-796777adf03be6c3")],
        "The onset of October 28 at 02:00Z changes no offset and is not in the table, and neither is that of March 30. The two changes, October 27 and 30 at 01:00Z, are 72 hours apart.", "Row `Unsupported(TransitionSpacing)`, line 4: October 28 is 25 hours after October 27.";
    "one-zone-under-two-names", UnknownNames, IANA, [63], ["The name of the zone is the name of the definition", "The zone is a table: the offset at *first*"]
        => Rows(&[event(33, "w1@example.com", BOTH_DAYS), event(40, "w2@example.com", BOTH_DAYS)]), &[THREE, THREE.named("Annex")],
        "One definition has a rule with COUNT and a TZNAME, the other an RDATE and its observances in another order. The onsets are the same, so the offsets and the version are.", "The two zones have different versions.";
};

/// The ends of the supported years.
const YEARS: &[Case] = cases! {
    "onset-before-the-first-year", UnknownNames, IANA, [61], ["The zone is a table: the offset at *first*", "An onset x of o has the offset *to(o)*"]
        => Rows(&[event(12, "w1@example.com", AT_TEN)]), &[whole(7200, &[], "vtimezone-e6991be17c52eb2c")],
        "The onset is 23:00Z on the day before the first supported one. It gives the offset at the start of the table, which then has no change.", "Row `OutOfRange`.";
    "onset-at-the-first-second", UnknownNames, IANA, [], ["The zone is a table: the offset at *first*"]
        => Rows(&[event(12, "w1@example.com", AT_TEN)]), &[whole(7200, &[], "vtimezone-e6991be17c52eb2c")],
        "The onset is *first* itself, and an onset at *first* counts for the offset there.", "";
    "onset-at-the-second-second", UnknownNames, IANA, [], ["The zone is a table: the offset at *first*", "* Before the first onset the TZOFFSETFROM of that onset holds"]
        => Rows(&[event(12, "w1@example.com", AT_TEN)]), &[whole(-1, &[("00010101T000001Z", 7200)], "vtimezone-a131cc2ae505401e")],
        "00:00:00 + 1 second is one second after *first*, so −00:00:01 holds for that second and the table has a change.", "";
    "two-onsets-before-the-first-year", UnknownNames, IANA, [], ["The zone is a table: the offset at *first*", "6. two neighbouring changes of the table"]
        => Rows(&[event(17, "w1@example.com", AT_TEN)]), &[whole(7200, &[], "vtimezone-e6991be17c52eb2c")],
        "The onsets are 14 hours and one hour before *first*. The later one counts, which is that of the first observance. They are 13 hours apart, but no changes of the table.", "";
    "conflict-before-the-first-year", UnknownNames, IANA, [], ["5. two observances have an onset at one instant"]
        => Rows(&[event(22, "w1@example.com", fails(CONFLICT, 4, "BEGIN:VTIMEZONE"))]), &[],
        "Both onsets are half an hour before *first*, with different offsets. An onset there is an onset like any other.", "";
    "onset-at-the-last-second", UnknownNames, IANA, [], ["labels(o) = {start(o)}", "The zone is a table: the offset at *first*"]
        => Rows(&[event(22, "w1@example.com", BOTH_DAYS)]), &[whole(7200, &[("20241027T010000Z", 3600), ("20250330T010000Z", 7200), ("99991231T235959Z", 10800)], "vtimezone-22d77664d76f9683")],
        "22:59:59 + 1 hour is *last*, which is included.", "";
    "onset-after-the-last-second", UnknownNames, IANA, [61], ["labels(o) = {start(o)}"]
        => Rows(&[event(27, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "23:00 + 1 hour is one second after *last*, so neither of the last two observances has an onset. They cannot be in conflict.", "Row `OutOfRange`.";
    "only-onset-after-the-last-second", UnknownNames, IANA, [], ["4. there is no onset at all", "labels(o) = {start(o)}"]
        => Rows(&[event(12, "w1@example.com", fails(OBSERVANCE, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The only onset is dropped, and none is left.", "";
};

/// The faults of a zone.
const FAULTS: &[Case] = cases! {
    "no-onset-at-all", UnknownNames, IANA, [62], ["4. there is no onset at all", "| `IcalObservance` | A VTIMEZONE has no observance, or no onset |"]
        => Rows(&[event(13, "w1@example.com", fails(OBSERVANCE, 4, "BEGIN:VTIMEZONE"))]), &[],
        "There is no February 30, and the start is not generated by its rule.", "March 29 and 30 from 11:00Z, with the TZOFFSETFROM.";
    "one-observance-without-an-onset", UnknownNames, IANA, [], ["4. there is no onset at all", "* Before the first onset the TZOFFSETFROM of that onset holds"]
        => Rows(&[event(23, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The first observance has no onset and gives no offset at any time. The others have onsets, so that is no fault.", "";
    "two-offsets-at-one-instant", UnknownNames, IANA, [54], ["5. two observances have an onset at one instant", "| `IcalConflict` | Two definitions of one TZID differ"]
        => Rows(&[event(22, "w1@example.com", fails(CONFLICT, 4, "BEGIN:VTIMEZONE"))]), &[],
        "03:00 − 02:00 and 02:00 − 01:00 are both 01:00Z on October 27. One gives +01:00 and the other +00:00.", "March 29 from 12:00Z, and March 30 from 10:00Z.";
    "conflict-in-a-later-year", UnknownNames, IANA, [], ["5. two observances have an onset at one instant", "**The faults of the zone** are looked for"]
        => Rows(&[event(19, "w1@example.com", fails(CONFLICT, 4, "BEGIN:VTIMEZONE"))]), &[],
        "In 2025 the onsets are March 30 and 31, 24 hours apart. March 31, 2030 is a Sunday, so there both rules have an onset at 01:00Z with different offsets. The conflict is looked for before the distance.", "";
    "changes-48-hours-apart", UnknownNames, IANA, [], ["6. two neighbouring changes of the table"]
        => Rows(&[event(17, "w1@example.com", AT_TEN)]), &[whole(7200, &[("20241027T010000Z", 3600), ("20241029T010000Z", 7200)], "vtimezone-22826cee9038a106")],
        "From October 27 to October 29, both at 01:00Z, are 172,800 seconds. Less than that is refused.", "";
    "changes-a-second-closer", UnknownNames, IANA, [56], ["6. two neighbouring changes of the table"]
        => Rows(&[event(17, "w1@example.com", fails(Unsupported("TransitionSpacing"), 4, "BEGIN:VTIMEZONE"))]), &[],
        "172,799 seconds. The event is months later, but the zone is refused as a whole.", "March 29 and 30 from 10:00Z.";
    "changes-too-close-in-a-later-year", UnknownNames, IANA, [], ["6. two neighbouring changes of the table"]
        => Rows(&[event(19, "w1@example.com", fails(Unsupported("TransitionSpacing"), 4, "BEGIN:VTIMEZONE"))]), &[],
        "In 2025 the changes are March 30 at 01:00Z and April 1 at 02:00Z, 49 hours apart. In 2030 the last Sunday of March is the 31st, and they are 25 hours apart.", "";
};

/// Events in a zone of a definition.
const GAPS: &[Case] = cases! {
    "start-in-a-gap-of-a-definition", UnknownNames, IANA, [], ["**Gaps and overlaps** of such a zone"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20250329T013000Z", "20250329T020000Z"), span("20250330T013000Z", "20250330T020000Z"), span("20250331T003000Z", "20250331T010000Z")]))]), &[DEPOT],
        "On March 30 the readings from 02:00 to 02:59:59 are missing. 02:30 is by the offset before the gap 01:30Z.", "";
    "gap-of-a-definition-that-is-skipped", UnknownNames, GAP_SKIP, [], ["**Gaps and overlaps** of such a zone", "* No gap or overlap policy applies to an onset"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20250329T013000Z", "20250329T020000Z"), span("20250331T003000Z", "20250331T010000Z"), span("20250401T003000Z", "20250401T010000Z")]))]), &[DEPOT],
        "The policy skips March 30, which spends no COUNT. The label of the onset, 02:00 on March 30, is a reading of the same gap. The policy does not apply to it, so the offset changes all the same.", "";
    "error-policy-beside-an-onset", UnknownNames, GAP_ERROR, [], ["* No gap or overlap policy applies to an onset"]
        => Rows(&[event(17, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "No label of the event is in a gap. That of the onset is, and it is read with one fixed offset.", "";
    "start-in-an-overlap-of-a-definition", UnknownNames, IANA, [], ["**Gaps and overlaps** of such a zone"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20241026T003000Z", "20241026T010000Z"), span("20241027T003000Z", "20241027T010000Z"), span("20241028T013000Z", "20241028T020000Z")]))]), &[DEPOT],
        "On October 27 the readings from 02:00 to 02:59:59 occur twice, and 02:30 is 00:30Z and 01:30Z. The first of the two counts.", "";
    "later-start-in-an-overlap-of-a-definition", UnknownNames, OVERLAP_LATER, [], ["**Gaps and overlaps** of such a zone"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20241026T003000Z", "20241026T010000Z"), span("20241027T013000Z", "20241027T020000Z"), span("20241028T013000Z", "20241028T020000Z")]))]), &[DEPOT],
        "On October 27 the readings from 02:00 to 02:59:59 occur twice, and 02:30 is 00:30Z and 01:30Z. The policy takes the later one.", "";
    "both-starts-in-an-overlap-of-a-definition", UnknownNames, OVERLAP_BOTH, [], ["**Gaps and overlaps** of such a zone"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20241026T003000Z", "20241026T010000Z"), span("20241027T003000Z", "20241027T010000Z"), span("20241027T013000Z", "20241027T020000Z"), span("20241028T013000Z", "20241028T020000Z")]))]), &[DEPOT],
        "On October 27 the readings from 02:00 to 02:59:59 occur twice, and 02:30 is 00:30Z and 01:30Z. The policy takes both, which spend one COUNT.", "";
    "edges-of-a-gap-of-a-definition", UnknownNames, IANA, [], ["**Gaps and overlaps** of such a zone"]
        => Rows(&[event(17, "w1@example.com", Items(&[point("20250330T005959Z"), point("20250330T010000Z"), point("20250330T015959Z")]))]), &[DEPOT],
        "01:59:59 is the last reading before the gap. 02:00:00 and 02:59:59 are missing and by +01:00 01:00:00Z and 01:59:59Z. 03:00:00 is the first after the gap, by +02:00 01:00:00Z, which is there already.", "";
    "edges-of-an-overlap-of-a-definition", UnknownNames, IANA, [], ["**Gaps and overlaps** of such a zone"]
        => Rows(&[event(17, "w1@example.com", Items(&[point("20241026T235959Z"), point("20241027T000000Z"), point("20241027T005959Z"), point("20241027T020000Z")]))]), &[DEPOT],
        "01:59:59 and 03:00:00 occur once, at 23:59:59Z and by +01:00 at 02:00Z. Of 02:00:00 and 02:59:59 the first instant counts, by +02:00.", "";
    "hours-across-a-gap-of-a-definition", UnknownNames, IANA, [], ["**Gaps and overlaps** of such a zone"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20250329T233000Z", "20250329T234500Z"), span("20250330T003000Z", "20250330T004500Z"), span("20250330T013000Z", "20250330T014500Z")]))]), &[DEPOT],
        "The labels are 00:30, 01:30, 02:30 and 03:30. The third is in the gap and is 01:30Z, and the fourth is 01:30Z too.", "";
    "change-of-an-odd-number-of-seconds", UnknownNames, IANA, [], ["**Gaps and overlaps** of such a zone", "For an observance o let *from(o)* and *to(o)*"]
        => Rows(&[event(12, "w1@example.com", Items(&[span("19001231T115039Z", "19001231T125039Z"), span("19010101T120000Z", "19010101T130000Z")])), event(19, "w2@example.com", Items(&[span("19001231T234539Z", "19010101T004539Z")]))]), &[whole(561, &[("19001231T235039Z", 0)], "vtimezone-55480e54f379eef2")],
        "The onset is 24:00 − 00:09:21 = 23:50:39Z. The readings from 23:50:39 to 23:59:59 on December 31 occur twice, and the first 23:55 is 23:45:39Z.", "";
    "day-that-a-definition-skips", UnknownNames, IANA, [], ["**Gaps and overlaps** of such a zone"]
        => Rows(&[event(12, "w1@example.com", Items(&[span("20250329T230000Z", "20250330T000000Z"), span("20250330T230000Z", "20250331T000000Z")]))]), &[whole(-39600, &[("20250330T110000Z", 46800)], "vtimezone-166d5bc5a2c44cd0")],
        "The onset is March 30 at 11:00Z and the clock goes from 00:00 on March 30 to 00:00 on March 31. Noon on March 30 is by −11:00 23:00Z, and noon on March 31 is by +13:00 the same instant.", "";
    "largest-change", UnknownNames, IANA, [], ["**Gaps and overlaps** of such a zone", "**An offset** is `+` or `-`"]
        => Rows(&[
            event(12, "w1@example.com", Items(&[span("20250101T115959Z", "20250101T125959Z")])),
            event(18, "w2@example.com", Items(&[span("20250103T115959Z", "20250103T125959Z")])),
            event(24, "w3@example.com", Items(&[span("20250109T120001Z", "20250109T130001Z")])),
        ]), &[whole(-86399, &[("20250101T235959Z", 86399)], "vtimezone-09c1ddbed7aa6e81")],
        "The onset is January 1 at 23:59:59Z. The readings from January 1 00:00:00 to January 2 23:59:57 are missing. Noon on January 2 is one of them and is read with −23:59:59.", "";
    "end-across-a-change-of-a-definition", UnknownNames, IANA, [], ["**Gaps and overlaps** of such a zone", "**The master**, unless it is undated"]
        => Rows(&[
            event(17, "w1@example.com", Items(&[span("20250329T110000Z", "20250330T100000Z")])),
            event(23, "w2@example.com", Items(&[span("20250329T110000Z", "20250330T100000Z")])),
            event(29, "w3@example.com", Items(&[span("20250329T110000Z", "20250330T110000Z")])),
            todo(35, "w4@example.com", Items(&[span("20250329T110000Z", "20250330T100000Z")])),
            journal(41, "w5@example.com", Items(&[point("20250329T110000Z")])),
        ]), &[DEPOT],
        "Noon to noon is 23 hours over the gap, also for a day as DURATION and for the DUE of a to-do. 24 hours are exact. The journal has no length.", "";
    "override-in-a-zone-of-a-definition", UnknownNames, IANA, [], ["Definitions serve only the TZIDs of their own object", "**Gaps and overlaps** of such a zone"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20250329T110000Z", "20250329T120000Z"), ("20250330T100000Z", "20250330T130000Z", "20250330T133000Z"), span("20250331T100000Z", "20250331T110000Z")]))]), &[DEPOT],
        "The key is noon on March 30, 10:00Z. The new start 15:00 is 13:00Z.", "";
    "dates-in-a-zone-of-a-definition", UnknownNames, IANA, [], ["**Gaps and overlaps** of such a zone"]
        => Rows(&[event(17, "w1@example.com", Items(&[span("20241026T100000Z", "20241026T110000Z"), span("20250329T110000Z", "20250329T120000Z")]))]), &[DEPOT],
        "March 30 is excluded by its reading and March 31 by its instant. The extra date is before the first onset, with +02:00.", "";
    "two-definitions-of-one-zone-are-two-bases", UnknownNames, IANA, [], ["TZIDs are compared as they are written", "The name of the zone is the name of the definition"]
        => Rows(&[event(30, "w1@example.com", Items(&[span("20250329T110000Z", "20250329T120000Z")]))]), &[DEPOT, DEPOT.named("Annex")],
        "Depot and Annex have the same offsets and the same version, but two names are two zones. The start is in the one and the end in the other: 12:00 and 13:00 with +01:00.", "";
    "end-in-the-zone-of-a-definition", UnknownNames, IANA, [], ["* A row can ask for several names"]
        => Rows(&[event(17, "w1@example.com", Items(&[
            span("20250329T110000Z", "20250329T120000Z"),
            span("20250330T110000Z", "20250330T120000Z"),
        ]))]), &[DEPOT],
        "The resolver knows Asia/Tokyo, and the end is in Depot of the file. 20:00 in Tokyo is 11:00Z and 13:00 in Depot 12:00Z. On March 30 the event has its hour too, although Depot then has +02:00.", "";
    "override-in-the-zone-of-a-definition", UnknownNames, IANA, [], ["* A row can ask for several names"]
        => Rows(&[event(17, "w1@example.com", Items(&[
            span("20250329T110000Z", "20250329T120000Z"),
            ("20250330T110000Z", "20250330T100000Z", "20250330T110000Z"),
        ]))]), &[DEPOT],
        "The series is in Tokyo. The override of March 30 is from 12:00 to 13:00 in Depot, which is 10:00Z to 11:00Z with +02:00.", "";
    "end-in-a-faulty-definition", UnknownNames, IANA, [], ["* A row can ask for several names", "**The line of a fault** of a definition"]
        => Rows(&[event(17, "w1@example.com", fails(OFFSET, 8, "TZOFFSETFROM:x"))]), &[],
        "Only the end is in Depot. The fault of its definition is that of the row.", "";
    "event-without-an-end-in-a-late-year", UnknownNames, during("99980704T000000Z", "99980706T000000Z"), [], ["* *rule(o)* are the labels that"]
        => Rows(&[event(19, "w1@example.com", Items(&[span("99980704T100000Z", "99980704T110000Z"), span("99980705T100000Z", "99980705T110000Z")]))]), &[begins(3600, &[("20240331T010000Z", 7200), ("20241027T010000Z", 3600), ("20250330T010000Z", 7200)], &[("20251026T005959Z", 7200), ("20251026T010000Z", 3600), ("99980704T000000Z", 7200)])],
        "The rules have no end, so July 9998 lies between the onsets of March and October and has +02:00.", "";
};

/// The weighted periods.
const PERIODS: &[Case] = cases! {
    "periods-of-seconds", UnknownNames, IANA, [], ["| SECONDLY | 86,400 d + s |", "The number is found by arithmetic", "Both ends are clock readings and both are inclusive", "The **weighted periods** of a definition are the sum", "1. [the weighted periods](#periods-of-a-definition) are more than", "| Weighted periods of a definition | 1,000,000 |", "| Weighted periods of the rules of one VTIMEZONE | 1,000,000 |", "These are inclusive, like [the others]"]
        => Rows(&[event(23, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The last rule never gives an onset, since there is no February 30. It has a period for each second from January 1, 2025 00:00:00 to its UNTIL, both included. 11 days, 13:46:39 are 950,400 + 49,599 = 999,999 seconds, so 1,000,000 periods of the weight 1.", "";
    "periods-of-seconds-one-more", UnknownNames, IANA, [], ["| SECONDLY | 86,400 d + s |", "The number is found by arithmetic", "Both ends are clock readings and both are inclusive", "The **weighted periods** of a definition are the sum", "1. [the weighted periods](#periods-of-a-definition) are more than", "| Weighted periods of a definition | 1,000,000 |", "| Weighted periods of the rules of one VTIMEZONE | 1,000,000 |", "These are inclusive, like [the others]"]
        => Rows(&[event(23, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The last rule has one second more, so the sum is 1,000,001. The fault names the VTIMEZONE.", "";
    "periods-of-every-second-second", UnknownNames, IANA, [], ["end(o) = 9999-12-31T23:59:59", "| SECONDLY | 86,400 d + s |"]
        => Rows(&[event(23, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "23 days, 03:33:19 are 1,987,200 + 12,799 = 1,999,999 seconds. Half of that, rounded down, is 999,999, and one more is 1,000,000.", "";
    "periods-of-every-second-second-one-more", UnknownNames, IANA, [], ["end(o) = 9999-12-31T23:59:59", "| SECONDLY | 86,400 d + s |"]
        => Rows(&[event(23, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "2,000,000 seconds make 1,000,001 periods.", "";
    "periods-up-to-the-reading-of-until", UnknownNames, IANA, [], ["end(o) = 9999-12-31T23:59:59", "Both ends are clock readings and both are inclusive"]
        => Rows(&[event(23, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The end is the reading of UNTIL with +01:00, January 12 14:46:39, and the start is 01:00:00. That is 999,999 seconds. Without the offset it would be 3,600 fewer, and with it at the start alone 3,600 more.", "";
    "periods-up-to-the-reading-of-until-one-more", UnknownNames, IANA, [], ["end(o) = 9999-12-31T23:59:59", "Both ends are clock readings and both are inclusive"]
        => Rows(&[event(23, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "One second more makes 1,000,001 periods. Without the TZOFFSETFROM there would be 996,401.", "";
    "periods-of-a-yearly-rule", UnknownNames, IANA, [], ["| YEARLY | y |", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The first rule asks for a sixth Sunday of March, which there never is. From 2025 to 9999 are 7,975 years with the weight 31, 247,225. The last rule never gives an onset, since there is no February 30. It has a period for each second from January 1, 2025 00:00:00 to its UNTIL, both included. 8 days, 17:06:14 are 691,200 + 61,574 = 752,774 seconds, so 752,775 periods, and 247,225 + 752,775 = 1,000,000.", "";
    "periods-of-a-yearly-rule-one-more", UnknownNames, IANA, [], ["| YEARLY | y |", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The last rule has one second more, so the sum is 1,000,001. The fault names the VTIMEZONE.", "";
    "until-after-the-last-year", UnknownNames, IANA, [], ["end(o) = 9999-12-31T23:59:59"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "UNTIL reads 00:59:59 on January 1 of the year 10000. The end is not after December 31, 9999, so there are 7,975 years as without UNTIL, 247,225 + 752,775 = 1,000,000 in all. One year more would add 31.", "";
    "values-that-count-once", UnknownNames, IANA, [], ["For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "BYMONTH has one different value and BYHOUR too, so the weight is 31 as with `BYMONTH=3`. 247,225 + 752,775 = 1,000,000.", "";
    "values-that-count-once-one-more", UnknownNames, IANA, [], ["For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The last rule has one second more, so the sum is 1,000,001. The fault names the VTIMEZONE.", "";
    "periods-of-a-yearly-rule-without-a-month", UnknownNames, IANA, [], ["| YEARLY | y |", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "No year has 54 Sundays. From 2025 to 2050 are 26 years with the weight 366, 9,516. 11 days, 11:08:03 are 950,400 + 40,083 = 990,483 seconds, so 990,484 periods. The sum is 1,000,000.", "";
    "periods-of-a-yearly-rule-without-a-month-one-more", UnknownNames, IANA, [], ["| YEARLY | y |", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The last rule has one second more, so the sum is 1,000,001. The fault names the VTIMEZONE.", "";
    "periods-of-a-monthly-rule", UnknownNames, IANA, [], ["| MONTHLY | 12 y + m |", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "No month has a second 31st. From December 2024 to January 2026 are 14 months with the weight 31, 434. 11 days, 13:39:25 are 950,400 + 49,165 = 999,565 seconds, so 999,566 periods. The sum is 1,000,000.", "";
    "periods-of-a-monthly-rule-one-more", UnknownNames, IANA, [], ["| MONTHLY | 12 y + m |", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The last rule has one second more, so the sum is 1,000,001. The fault names the VTIMEZONE.", "";
    "periods-of-a-weekly-rule", UnknownNames, IANA, [], ["| WEEKLY | ⌊(d − w) / 7⌋", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "No week has a second Sunday. March 30, 2025 is a Sunday and March 31 a Monday, so they are in two weeks that begin on Monday, of the weight 7: 14. 11 days, 13:46:25 are 950,400 + 49,585 = 999,985 seconds, so 999,986 periods. The sum is 1,000,000.", "";
    "periods-of-a-weekly-rule-one-more", UnknownNames, IANA, [], ["| WEEKLY | ⌊(d − w) / 7⌋", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The last rule has one second more, so the sum is 1,000,001. The fault names the VTIMEZONE.", "";
    "periods-of-a-weekly-rule-from-sunday", UnknownNames, IANA, [], ["| WEEKLY | ⌊(d − w) / 7⌋"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "With WKST=SU the Sunday and the Monday are in one week, 7. 999,992 seconds make 999,993 periods, and the sum is 1,000,000. With weeks from Monday it would be 1,000,007.", "";
    "periods-of-a-weekly-rule-from-sunday-one-more", UnknownNames, IANA, [], ["| WEEKLY | ⌊(d − w) / 7⌋"]
        => Rows(&[event(29, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The last rule has one second more, so the sum is 1,000,001. The fault names the VTIMEZONE.", "";
    "periods-of-weeks-from-the-first-day", UnknownNames, IANA, [], ["| WEEKLY | ⌊(d − w) / 7⌋"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "January 1 of year 1 is a Monday, day 0, and w is 6: ⌊−6 / 7⌋ = −1. January 7 is the Sunday, day 6: ⌊0 / 7⌋ = 0. These are two weeks, 14, and 999,986 periods beside them make 1,000,000.", "";
    "periods-of-weeks-from-the-first-day-one-more", UnknownNames, IANA, [], ["| WEEKLY | ⌊(d − w) / 7⌋"]
        => Rows(&[event(29, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The last rule has one second more, so the sum is 1,000,001. The fault names the VTIMEZONE. With −6 / 7 rounded to 0 there would be one week, and 999,994 in all.", "";
    "periods-of-a-daily-rule", UnknownNames, IANA, [], ["| DAILY | d |", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The start and the end are one second apart and on two days. A day has 2 × 2 × 3 = 12 times and so no thirteenth. 2 × 12 = 24. 11 days, 13:46:15 are 999,975 seconds, so 999,976 periods. The sum is 1,000,000.", "";
    "periods-of-a-daily-rule-one-more", UnknownNames, IANA, [], ["| DAILY | d |", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The last rule has one second more, so the sum is 1,000,001. The fault names the VTIMEZONE.", "";
    "periods-of-an-hourly-rule", UnknownNames, IANA, [], ["| HOURLY | ⌊(86,400 d + s) / 3,600⌋", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The start and the end are one second apart and in two hours. An hour has three of the minutes and no fourth. BYHOUR only selects hours here, but the weight has its number all the same: 1 × 2 × 3 = 6, twice. 999,987 seconds make 999,988 periods, and the sum is 1,000,000.", "";
    "periods-of-an-hourly-rule-one-more", UnknownNames, IANA, [], ["| HOURLY | ⌊(86,400 d + s) / 3,600⌋", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The last rule has one second more, so the sum is 1,000,001. The fault names the VTIMEZONE.", "";
    "periods-of-a-minutely-rule", UnknownNames, IANA, [], ["| MINUTELY | ⌊(86,400 d + s) / 60⌋", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The start and the end are in two minutes. A minute has two of the seconds and no third: 2 × 2 = 4. 999,995 seconds make 999,996 periods, and the sum is 1,000,000.", "";
    "periods-of-a-minutely-rule-one-more", UnknownNames, IANA, [], ["| MINUTELY | ⌊(86,400 d + s) / 60⌋", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(29, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The last rule has one second more, so the sum is 1,000,001. The fault names the VTIMEZONE.", "";
    "rule-that-ends-before-it-starts", UnknownNames, IANA, [], ["end(o) = 9999-12-31T23:59:59"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The end of the first rule is a second before its start, so it has no period, and the last rule alone has 1,000,000.", "";
    "rule-that-ends-as-it-starts", UnknownNames, IANA, [], ["end(o) = 9999-12-31T23:59:59"]
        => Rows(&[event(29, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "With the end at the start the first rule has one period, of the weight 366. The sum is 1,000,366.", "";
    "count-does-not-bound-the-periods", UnknownNames, IANA, [], ["The number is found by arithmetic", "* A daily rule from January 1, 1970"]
        => Rows(&[event(18, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The rule has one onset. COUNT has no effect on the number of its periods, which are the days from January 1, 1970 to December 31, 9999: 2,932,897.", "";
    "count-does-not-bound-periods-by-position", UnknownNames, IANA, [], ["The number is found by arithmetic", "| MONTHLY | 12 y + m |", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(13, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The rule has one onset, April 13, 2025. COUNT has no effect on the number of its periods. From March 2025 to December 9999 are 12 × 7,974 + 9 = 95,697 months, so 95,698 periods. The weight is 31 for a month, and the product is 2,966,638.", "";
    "rule-that-never-gives-a-label", UnknownNames, IANA, [60], ["Two limits bound the work of finding onsets", "1. [the weighted periods](#periods-of-a-definition) are more than"]
        => Rows(&[event(23, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "From 2025 to 9999 are more than 7,900 years of 8,760 hours or more, over 69 million periods. None has a label.", "`BudgetExceeded`, or with enough work March 29 from 11:00Z and March 30 from 10:00Z.";
    "last-sundays-by-position-from-1601", UnknownNames, IANA, [], ["* A yearly rule for the last Sunday of October", "For each FREQ, *days(o)* is 366"]
        => Rows(&[event(19, "w1@example.com", BOTH_DAYS)]), &[begins(3600, &[("16010325T010000Z", 7200), ("16011028T010000Z", 3600)], &[("20250330T005959Z", 3600), ("20250330T010000Z", 7200), ("20251026T005959Z", 7200), ("20251026T010000Z", 3600), ("99991231T235959Z", 3600)])],
        "From 1601 to 9999 are 8,399 years of the weight 31, 260,369 for each rule and 520,738 for both. The last of the Sundays is the last Sunday, so the zone is that of the rules with BYDAY=-1SU.", "";
    "four-rules-by-position-from-1601", UnknownNames, IANA, [], ["* A yearly rule for the last Sunday of October", "The **weighted periods** of a definition are the sum"]
        => Rows(&[event(31, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "Four such rules have 4 × 260,369 = 1,041,476. That two of them repeat the others does not matter.", "";
    "every-second-of-a-year-by-position", UnknownNames, IANA, [], ["* `FREQ=YEARLY;BYDAY=SU,MO,TU,WE,TH,FR,SA;BYSETPOS=-1`"]
        => Rows(&[event(18, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "One year alone has the weight 366 × 86,400 = 31,622,400.", "";
    "every-second-of-a-year-before-the-start", UnknownNames, IANA, [], ["Two limits bound the work of finding onsets", "The number is found by arithmetic", "* *rule(o)* are the labels that"]
        => Rows(&[event(18, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "Without BYSETPOS the weight is 1, so the rule has 7,975 periods. Its first label from the start on is the start itself, and COUNT ends there. The year 2025 has millions of labels before the start, which neither number counts: they are no onsets, and their year is one period.", "";
    "equal-copies-are-counted-once", UnknownNames, IANA, [], ["The **weighted periods** of a definition are the sum", "**Several definitions of one name** in an object"]
        => Rows(&[event(42, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "Each definition has 1,000,000 periods. The two are equal and the first is used, so nothing is added up.", "";
    "definition-of-another-name-is-not-counted", UnknownNames, IANA, [], ["The **weighted periods** of a definition are the sum"]
        => Rows(&[event(42, "w1@example.com", BOTH_DAYS), event(49, "w2@example.com", BOTH_DAYS)]), &[DEPOT, DEPOT.named("Annex")],
        "The limit is one of each definition.", "";
    "periods-before-a-conflict", UnknownNames, IANA, [], ["**The faults of the zone** are looked for", "1. [the weighted periods](#periods-of-a-definition) are more than"]
        => Rows(&[event(23, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "October 27 at 01:00Z has two offsets, and there are 1,000,001 periods. The periods are counted first.", "";
    "days-of-yearly-rules", UnknownNames, IANA, [], ["2. [the days of its periods](#periods-of-a-definition) are more than", "The **days of the periods** of a definition are this second sum", "searched(o) = periods(o) × 366", "A further limit bounds the time", "| Days of the periods of a definition | 16,000,000 |", "| Days of the periods of the rules of one VTIMEZONE | 16,000,000 |", "* Five yearly rules from 1601 without an end", "These are inclusive, like [the others]"]
        => Rows(&[event(43, "w1@example.com", AT_TEN)]), &[FLAT],
        "Five yearly rules from 1601 have 5 × 8,399 × 366 = 15,370,170 days, which leaves 629,830. The last rule never gives an onset, since there is no February 30. It has a period for each second from January 1, 2025 00:00:00 to its UNTIL. 7 days, 06:57:09 are 604,800 + 25,029 = 629,829 seconds, so 629,830 periods of one day each, although they are in eight days. The sum is 16,000,000. The weighted periods are 5 × 8,399 + 629,830 = 671,825. The 41,995 onsets all have +02:00, so the zone has no change and noon is 10:00Z.", "";
    "days-of-yearly-rules-one-more", UnknownNames, IANA, [], ["2. [the days of its periods](#periods-of-a-definition) are more than", "The **days of the periods** of a definition are this second sum", "searched(o) = periods(o) × 366", "A further limit bounds the time", "| Days of the periods of a definition | 16,000,000 |", "| Days of the periods of the rules of one VTIMEZONE | 16,000,000 |", "These are inclusive, like [the others]"]
        => Rows(&[event(43, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The last rule has one second more, so the days are 16,000,001 and the weighted periods 671,826. The fault names the VTIMEZONE.", "";
    "count-does-not-bound-the-days", UnknownNames, IANA, [], ["*periods(o)* is the number defined above, before any weight", "* Five yearly rules from 1601 without an end", "2. [the days of its periods](#periods-of-a-definition) are more than"]
        => Rows(&[event(43, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "Each of the six rules has one onset, January 1, 1601. COUNT has no effect on the number of the periods: 6 × 8,399 × 366 = 18,444,204 days. The weighted periods are 50,394.", "";
    "days-of-monthly-rules", UnknownNames, IANA, [], ["searched(o) = periods(o) × 366", "The **days of the periods** of a definition are this second sum"]
        => Rows(&[event(59, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The monthly rules never give an onset, since there is no February 30. From January 1601 to December 9999 are 12 × 8,399 = 100,788 months, 503,940 for five rules. The sixth ends in September 2616, 12 × 1,015 + 9 = 12,189 months. That makes 516,129 months, and × 31 they are 15,999,999 days. The daily rule has one period, January 1, 2025. The sum is 16,000,000. The weighted periods are 516,129 + 1 = 516,130.", "";
    "days-of-monthly-rules-one-more", UnknownNames, IANA, [], ["searched(o) = periods(o) × 366", "The **days of the periods** of a definition are this second sum"]
        => Rows(&[event(59, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The daily rule has a second day, so the days are 16,000,001 and the weighted periods 516,131. The fault names the VTIMEZONE.", "";
    "days-of-a-weekly-rule", UnknownNames, IANA, [], ["searched(o) = periods(o) × 366", "*periods(o)* is the number defined above, before any weight"]
        => Rows(&[event(49, "w1@example.com", AT_TEN)]), &[FLAT],
        "Five yearly rules from 1601 have 5 × 8,399 × 366 = 15,370,170 days, also with COUNT=1, which leaves 629,830. The weekly rule is for every second week. From Monday, March 22, 6551 to Monday, December 27, 9999 are 1,259,636 days, 179,948 weeks, and December 31 is in that last week. That makes 179,948 / 2 + 1 = 89,975 periods and × 7 they are 629,825 days. The daily rule has the five days from December 27, 9999. The sum is 16,000,000. The weighted periods are 41,995 + 89,975 + 5 = 131,975. Every onset has +02:00.", "";
    "days-of-a-weekly-rule-one-more", UnknownNames, IANA, [], ["searched(o) = periods(o) × 366", "*periods(o)* is the number defined above, before any weight"]
        => Rows(&[event(49, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The weekly rule starts two weeks earlier, so it has one period more, of 7 days: 16,000,007. The weighted periods are 131,976.", "";
    "days-of-an-hourly-rule", UnknownNames, IANA, [], ["searched(o) = periods(o) × 366", "*periods(o)* is the number defined above, before any weight"]
        => Rows(&[event(43, "w1@example.com", AT_TEN)]), &[FLAT],
        "Five yearly rules from 1601 have 5 × 8,399 × 366 = 15,370,170 days, also with COUNT=1, which leaves 629,830. From February 25, 9928 02:00 to December 31, 9999 02:00 are 26,242 days, 629,808 hours, and 21 more are to 23:00. So the hourly rule has 629,830 periods, and each counts as one day. The sum is 16,000,000. The weighted periods are 41,995 + 629,830 = 671,825. Every onset has +02:00.", "";
    "days-of-an-hourly-rule-one-more", UnknownNames, IANA, [], ["searched(o) = periods(o) × 366", "*periods(o)* is the number defined above, before any weight"]
        => Rows(&[event(43, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The hourly rule starts an hour earlier, at 01:00, and has one period more: 16,000,001 days. The weighted periods are 671,826.", "";
    "days-and-weighted-periods-over-their-limits", UnknownNames, IANA, [], ["**The faults of the zone** are looked for", "1. [the weighted periods](#periods-of-a-definition) are more than", "2. [the days of its periods](#periods-of-a-definition) are more than"]
        => Rows(&[event(53, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "No February has six Mondays. Each of the six rules has 8,399 periods of the weight 31, 260,369, and the sum is 1,562,214. The days are 6 × 8,399 × 366 = 18,444,204. The weighted periods are looked at first. Both faults are the same error on the same line.", "";
    "days-before-a-conflict", UnknownNames, IANA, [], ["**The faults of the zone** are looked for", "2. [the days of its periods](#periods-of-a-definition) are more than", "* Five yearly rules from 1601 without an end"]
        => Rows(&[event(53, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "October 27 at 01:00Z has two offsets, and the periods have 18,444,204 days. The days are counted first. The weighted periods are 50,394.", "";
};

/// The other limits of a definition.
const SIZES: &[Case] = cases! {
    "onsets-at-the-limit", UnknownNames, IANA, [], ["3. the sum over all o of the size", "| Onsets of a definition | 65,536 |", "| Onsets of one VTIMEZONE | 65,536", "These are inclusive, like [the others]"]
        => Rows(&[event(23, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The rule repeats the offset +02:00 that holds before the first change. It has an onset for each second from December 31, 2023 22:00:00Z to January 1 16:12:13Z. 18:12:13 are 65,533 seconds, so 65,534 onsets, and with those of the two others 65,536.", "";
    "onsets-over-the-limit", UnknownNames, IANA, [], ["3. the sum over all o of the size", "| Onsets of a definition | 65,536 |", "| Onsets of one VTIMEZONE | 65,536"]
        => Rows(&[event(23, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "One second more makes 65,537 onsets. That most of them change no offset does not matter.", "";
    "onsets-of-two-observances-at-the-limit", UnknownNames, IANA, [], ["3. the sum over all o of the size"]
        => Rows(&[event(29, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "09:06:06 are 32,766 seconds, so each of the two rules has 32,767 onsets, 65,534 together. The two others make 65,536.", "";
    "onsets-of-two-observances-over-the-limit", UnknownNames, IANA, [], ["3. the sum over all o of the size"]
        => Rows(&[event(29, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The sum is over the observances. The instants that both have count twice, so there are 65,537, although only 32,770 are different.", "";
    "onsets-before-the-first-year-at-the-limit", UnknownNames, IANA, [], ["3. the sum over all o of the size"]
        => Rows(&[event(23, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "UNTIL is *first* and reads 18:12:13 there, so the labels are 65,534 seconds from 00:00:00 on. Their onsets are at or before *first* and count like any other: 65,536 with the two others. The last gives +02:00 at the start of the table.", "";
    "onsets-before-the-first-year-over-the-limit", UnknownNames, IANA, [], ["3. the sum over all o of the size"]
        => Rows(&[event(23, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "The TZOFFSETFROM is a second larger, so there is one label more.", "";
    "labels-after-the-last-year-are-not-counted", UnknownNames, IANA, [], ["3. the sum over all o of the size", "labels(o) = {start(o)}"]
        => Rows(&[event(23, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The rule has 86,400 labels, one for each second of December 31, 9999. With −23:59 only those up to 00:00:59 are instants of the supported years, 60 onsets. The others are dropped before they are counted.", "";
    "onsets-before-a-conflict", UnknownNames, IANA, [], ["**The faults of the zone** are looked for", "3. the sum over all o of the size"]
        => Rows(&[event(23, "w1@example.com", fails(InputLimit, 4, "BEGIN:VTIMEZONE"))]), &[],
        "October 27 at 01:00Z has two offsets, and there are 65,535 + 2 = 65,537 onsets. The number comes first.", "";
    "observances-at-the-limit", UnknownNames, IANA, [], ["| Observances of a definition | 1,024 |", "| Observances in one VTIMEZONE | 1,024 |", "| BEGIN of an observance |"],
        Described(&[Once("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//Written//EN\r\nBEGIN:VTIMEZONE\r\nTZID:Depot\r\nBEGIN:STANDARD\r\nDTSTART:20241027T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\nEND:STANDARD\r\nBEGIN:DAYLIGHT\r\nDTSTART:20250330T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\n"), Times(1_022, "BEGIN:DAYLIGHT\r\nDTSTART:20250330T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\n"), Once("END:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:w1@example.com\r\nDTSTAMP:20250102T090000Z\r\nDTSTART;TZID=Depot:20250329T120000\r\nDURATION:PT1H\r\nRRULE:FREQ=DAILY;COUNT=2\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")], 95_502)
        => Rows(&[event(5127, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "1,022 copies of the DAYLIGHT stand after the first two, 1,024 observances in all. Their onsets are one instant with one offset.", "";
    "observances-over-the-limit", UnknownNames, IANA, [], ["| Observances of a definition | 1,024 |", "| Observances in one VTIMEZONE | 1,024 |", "| BEGIN of an observance |", "Four faults come from a BEGIN or END line"],
        Described(&[Once("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//Written//EN\r\nBEGIN:VTIMEZONE\r\nTZID:Depot\r\nBEGIN:STANDARD\r\nDTSTART:20241027T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\nEND:STANDARD\r\nBEGIN:DAYLIGHT\r\nDTSTART:20250330T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\n"), Times(1_022, "BEGIN:DAYLIGHT\r\nDTSTART:20250330T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\n"), Once("BEGIN:STANDARD\r\nRoom 4\r\nEND:STANDARD\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:w1@example.com\r\nDTSTAMP:20250102T090000Z\r\nDTSTART;TZID=Depot:20250329T120000\r\nDURATION:PT1H\r\nRRULE:FREQ=DAILY;COUNT=2\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")], 95_540)
        => Rows(&[event(5130, "w1@example.com", fails(InputLimit, 5126, "BEGIN:STANDARD"))]), &[],
        "The copies begin on line 16 and take 5 lines each, so number 1,025 begins on 16 + 5 × 1,022 = 5,126. Its BEGIN line comes before the malformed line in it.", "";
    "skipped-components-are-no-observances", UnknownNames, IANA, [], ["| Observances of a definition | 1,024 |"],
        Described(&[Once("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//Written//EN\r\nBEGIN:VTIMEZONE\r\nTZID:Depot\r\nBEGIN:STANDARD\r\nDTSTART:20241027T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\nEND:STANDARD\r\nBEGIN:DAYLIGHT\r\nDTSTART:20250330T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\n"), Times(1_100, "BEGIN:X-A\r\nEND:X-A\r\n"), Once("END:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:w1@example.com\r\nDTSTAMP:20250102T090000Z\r\nDTSTART;TZID=Depot:20250329T120000\r\nDURATION:PT1H\r\nRRULE:FREQ=DAILY;COUNT=2\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")], 22_456)
        => Rows(&[event(2217, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "1,100 components of another name are skipped.", "";
    "properties-of-an-observance-at-the-limit", UnknownNames, IANA, [], ["1. it comes after the 4,096th property"],
        Described(&[Once("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//Written//EN\r\nBEGIN:VTIMEZONE\r\nTZID:Depot\r\nBEGIN:STANDARD\r\nDTSTART:20241027T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\n"), Times(4_093, "COMMENT:x\r\n"), Once("END:STANDARD\r\nBEGIN:DAYLIGHT\r\nDTSTART:20250330T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:w1@example.com\r\nDTSTAMP:20250102T090000Z\r\nDTSTART;TZID=Depot:20250329T120000\r\nDURATION:PT1H\r\nRRULE:FREQ=DAILY;COUNT=2\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")], 45_479)
        => Rows(&[event(4110, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "DTSTART and the two offsets are three, and 4,093 COMMENT make 4,096.", "";
    "properties-of-an-observance-over-the-limit", UnknownNames, IANA, [], ["1. it comes after the 4,096th property"],
        Described(&[Once("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//Written//EN\r\nBEGIN:VTIMEZONE\r\nTZID:Depot\r\nBEGIN:STANDARD\r\nDTSTART:20241027T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\n"), Times(4_093, "COMMENT:x\r\n"), Once("EXDATE:x\r\nEND:STANDARD\r\nBEGIN:DAYLIGHT\r\nDTSTART:20250330T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:w1@example.com\r\nDTSTAMP:20250102T090000Z\r\nDTSTART;TZID=Depot:20250329T120000\r\nDURATION:PT1H\r\nRRULE:FREQ=DAILY;COUNT=2\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")], 45_489)
        => Rows(&[event(4111, "w1@example.com", fails(InputLimit, 4103, "EXDATE"))]), &[],
        "The COMMENT lines are 10 to 4,102. EXDATE is property 4,097, on line 4,103. The number is asked before the name.", "";
    "properties-of-a-definition-at-the-limit", UnknownNames, IANA, [], ["1. it comes after the 4,096th property"],
        Described(&[Once("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//Written//EN\r\nBEGIN:VTIMEZONE\r\n"), Times(4_095, "X-A:1\r\n"), Once("TZID:Depot\r\nBEGIN:STANDARD\r\nDTSTART:20241027T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\nEND:STANDARD\r\nBEGIN:DAYLIGHT\r\nDTSTART:20250330T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:w1@example.com\r\nDTSTAMP:20250102T090000Z\r\nDTSTART;TZID=Depot:20250329T120000\r\nDURATION:PT1H\r\nRRULE:FREQ=DAILY;COUNT=2\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")], 29_121)
        => Rows(&[event(4112, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "4,095 X-A and TZID are 4,096. The lines of the observances are counted for each of them.", "";
    "properties-of-a-definition-over-the-limit", UnknownNames, IANA, [], ["1. it comes after the 4,096th property", "**The name of a definition**"],
        Described(&[Once("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//Written//EN\r\nBEGIN:VTIMEZONE\r\n"), Times(4_096, "X-A:1\r\n"), Once("TZID:Depot\r\nBEGIN:STANDARD\r\nDTSTART:20241027T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\nEND:STANDARD\r\nBEGIN:DAYLIGHT\r\nDTSTART:20250330T020000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:w1@example.com\r\nDTSTAMP:20250102T090000Z\r\nDTSTART;TZID=Depot:20250329T120000\r\nDURATION:PT1H\r\nRRULE:FREQ=DAILY;COUNT=2\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")], 29_128)
        => Rows(&[event(4113, "w1@example.com", fails(InputLimit, 4101, "TZID"))]), &[],
        "TZID is property 4,097, on line 5 + 4,096 = 4,101. It still names the definition, since its line is well formed and the only one. The limit is found when the definition is read.", "";
    "rule-of-an-observance-at-the-limit", UnknownNames, IANA, [], ["**The RRULE** has [the faults of a rule]", "A value over 65,536 bytes is `InputLimit`"],
        Described(&[Once("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//Written//EN\r\nBEGIN:VTIMEZONE\r\nTZID:Depot\r\nBEGIN:STANDARD\r\nDTSTART:20241027T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\nEND:STANDARD\r\nBEGIN:DAYLIGHT\r\nDTSTART:20250330T020000\r\n"), Once("RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU;COUNT="), Times(65_496, "0"), Once("1\r\n"), Once("TZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:w1@example.com\r\nDTSTAMP:20250102T090000Z\r\nDTSTART;TZID=Depot:20250329T120000\r\nDURATION:PT1H\r\nRRULE:FREQ=DAILY;COUNT=2\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")], 66_000)
        => Rows(&[event(18, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "The value has 39 characters, 65,496 zeros and a 1, 65,536 in all. COUNT is 1.", "";
    "rule-of-an-observance-over-the-limit", UnknownNames, IANA, [], ["**The RRULE** has [the faults of a rule]", "A value over 65,536 bytes is `InputLimit`"],
        Described(&[Once("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//Written//EN\r\nBEGIN:VTIMEZONE\r\nTZID:Depot\r\nBEGIN:STANDARD\r\nDTSTART:20241027T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\nEND:STANDARD\r\nBEGIN:DAYLIGHT\r\nDTSTART:20250330T020000\r\n"), Once("RRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=-1SU;COUNT="), Times(65_497, "0"), Once("1\r\n"), Once("TZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:w1@example.com\r\nDTSTAMP:20250102T090000Z\r\nDTSTART;TZID=Depot:20250329T120000\r\nDURATION:PT1H\r\nRRULE:FREQ=DAILY;COUNT=2\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")], 66_001)
        => Rows(&[event(18, "w1@example.com", fails(InputLimit, 13, "RRULE"))]), &[],
        "One zero more. In an observance the fault names the line of the RRULE.", "";
    "one-extra-onset-70000-times", UnknownNames, IANA, [], ["* *dates(o)* are the values of its RDATE lines", "3. the sum over all o of the size"],
        Described(&[Once("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Example//Written//EN\r\nBEGIN:VTIMEZONE\r\nTZID:Depot\r\nBEGIN:STANDARD\r\nDTSTART:20241027T030000\r\nTZOFFSETFROM:+0200\r\nTZOFFSETTO:+0100\r\nEND:STANDARD\r\nBEGIN:DAYLIGHT\r\nDTSTART:20250330T020000\r\n"), Once("RDATE:20250330T020000"), Times(69_999, ",20250330T020000"), Once("\r\n"), Once("TZOFFSETFROM:+0100\r\nTZOFFSETTO:+0200\r\nEND:DAYLIGHT\r\nEND:VTIMEZONE\r\nBEGIN:VEVENT\r\nUID:w1@example.com\r\nDTSTAMP:20250102T090000Z\r\nDTSTART;TZID=Depot:20250329T120000\r\nDURATION:PT1H\r\nRRULE:FREQ=DAILY;COUNT=2\r\nEND:VEVENT\r\nEND:VCALENDAR\r\n")], 1_120_463)
        => Rows(&[event(18, "w1@example.com", BOTH_DAYS)]), &[DEPOT],
        "One RDATE line has 70,000 values, all of them the start. The onsets are a set, so there are two in all, and the number of the values has no limit.", "";
};
