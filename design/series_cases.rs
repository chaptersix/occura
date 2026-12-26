//! Hand-derived cases for a series: a master with overrides.
//!
//! Each expected value was derived from "Overrides" in `docs/rfc5545.md`, "A
//! series and its overrides" in `docs/engine.md` and the zone changes below,
//! before any program evaluated it. `why` holds the derivation. Never paste
//! what a program printed.
//!
//! The table names no implementation and uses none of their types, so the model
//! and the evaluator can both run it. `series_table.rs` checks its form only.
//! The inputs are not those of the profile's own examples.
//!
//! Every instant is `YYYYMMDDTHHMMSSZ`. K, S and D in a derivation are the key,
//! the new start and the shift of an override, M the instances of the master.
//!
//! Offsets used, with the instant of each change:
//!
//! | Zone | Change |
//! |---|---|
//! | America/New_York | −05:00 to −04:00 at 2024-03-10 07:00Z, back at 2024-11-03 06:00Z |
//! | Europe/Berlin | +01:00 to +02:00 at 2024-03-31 01:00Z, back at 2024-10-27 01:00Z |
//! | Australia/Lord_Howe | +10:30 to +11:00 at 2024-10-05 15:30Z |
//! | America/Havana | −05:00 to −04:00 at 2024-03-10 05:00Z |
//! | America/Havana | −04:00 to −05:00 at 2024-11-03 05:00Z |
//! | Asia/Tokyo | +09:18:59 before 1887, +09:00 in 9999 |
//! | America/Bogota | −05:00 in 9999 |
//! | Pacific/Kwajalein | −12:00 to +12:00 at 1993-08-21 12:00Z |
//!
//! So in Berlin the readings from 02:00 to 03:00 are missing on March 31 and
//! repeated on October 27, and in New York on March 10 and from 01:00 to 02:00
//! on November 3. The offsets of Berlin since the first supported instant lie
//! between +00:53:28 and +03:00, so its span W is 02:06:32.
//!
//! The table cannot express these rules:
//!
//! * A `RecurrenceSet`, a cron plan or a Temporal plan cannot be given as a
//!   master. A master here is a fragment.
//! * There is no query for the end of one start.
//! * Building spends no work on the rule. `building-does-not-look-for-keys`
//!   shows one effect of it.
//! * A shifted start before year 1. The new start of the range is in a supported
//!   year and later instances start after it, so no zone here has one.
//! * The exact work of a query. The cases give a bound that must suffice or one
//!   that cannot.

/// What a missing reading becomes, by the names of the profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gap {
    ShiftForward,
    ShiftBackward,
    Transition,
    Skip,
    Error,
}

/// What a repeated reading becomes, by the names of the profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Overlap {
    Earlier,
    Later,
    Both,
    Skip,
    Error,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Policy {
    pub gap: Gap,
    pub overlap: Overlap,
}

/// An error as far as the profile names it. Compare the reason only where the
/// variant has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fault {
    /// `Invalid` with any reason.
    Invalid,
    /// `Invalid(Reason::Cursor)`.
    Cursor,
    /// `Invalid(Reason::RangeOrPageSize)`.
    RangeOrPageSize,
    /// `Invalid(Reason::Parameter)`.
    InvalidParameter,
    /// `Unsupported(Reason::Property)`.
    UnsupportedProperty,
    /// `Unsupported(Reason::Parameter)`.
    UnsupportedParameter,
    /// `Unsupported(Reason::MixedTimeBases)`.
    MixedTimeBases,
    /// `Unsupported(Reason::ExpectedUtc)`.
    ExpectedUtc,
    /// A TZID is not the name of the given zone.
    MissingZone,
    /// `Error::Unsynchronized`: the DTSTART of the master is no instance of its
    /// rule.
    Unsynchronized,
    InputLimit,
    MissingTime,
    RepeatedTime,
    OutOfRange,
    BudgetExceeded,
}

#[derive(Clone, Copy, Debug)]
pub struct Master {
    /// A fragment that the recurrence parser accepts, with its length.
    pub text: &'static str,
    /// Days and seconds of a length attached to the compiled plan.
    pub attached: Option<(i64, i64)>,
    /// The component has `STATUS:CANCELLED`.
    pub cancelled: bool,
    /// The SEQUENCE of the component. It has no effect.
    pub sequence: u32,
}

#[derive(Clone, Copy, Debug)]
pub enum Overrides {
    /// Each override as its property lines, in the order given. The runner reads
    /// them. If the interface under test cannot hold a RANGE value or a property
    /// such as RRULE, the runner reports the fault itself, at its place in
    /// "Building a series".
    Listed(&'static [&'static str]),
    /// `count` overrides. Number i, from 0, has the UTC key `first` + i × `step`
    /// seconds and the lines `rest`. If `last` is not empty, it is the last of
    /// the `count` overrides in place of a generated one.
    Generated {
        count: usize,
        first: &'static str,
        step: i64,
        rest: &'static str,
        last: &'static str,
    },
}

#[derive(Clone, Copy, Debug)]
pub struct Series {
    pub master: Option<Master>,
    pub overrides: Overrides,
    /// The zone of a TZID or the projection zone. `UTC` means a series whose
    /// values are all in UTC: a runner may give no zone or one without offset.
    pub zone: &'static str,
    pub policy: Policy,
}

/// A cursor: start, then key, as the profile writes it. The other way round in
/// [`Item`].
pub type Position = (&'static str, &'static str);

/// Another member of a set: a UTC fragment, included or excluded.
#[derive(Clone, Copy, Debug)]
pub struct Member {
    pub included: bool,
    pub text: &'static str,
}

/// The `work` of a question that is not in `Ask::Within`.
pub const AMPLE: usize = 10_000_000;

#[derive(Clone, Copy, Debug)]
pub enum Ask {
    /// Building the series and nothing else. This includes parsing and compiling
    /// the master and attaching its length.
    Build,
    /// Every item of the series: the overlap query from `00010101T000000Z` to
    /// `99991231T235959Z` with a page of 65,536 items. No item of such a case
    /// starts in the last second.
    Items,
    /// The overlap query: from, to, page size, cursor.
    Overlap(&'static str, &'static str, usize, Option<Position>),
    /// The query for starts from, to, page size, cursor.
    Starts(&'static str, &'static str, usize, Option<&'static str>),
    /// The first start after an instant.
    Next(&'static str),
    Matches(&'static str),
    Unmatched,
    /// The overlap query on a set of the series and other members. `included`
    /// is the role of the series.
    InSet {
        included: bool,
        others: &'static [Member],
        from: &'static str,
        to: &'static str,
        page: usize,
        cursor: Option<Position>,
    },
    /// Another question with this value of `work`. Without it, `work` is
    /// [`AMPLE`].
    Within(usize, &'static Ask),
}

/// Key, start and end, as the tables of the profile are written. A cursor,
/// [`Position`], has the start first.
pub type Item = (&'static str, &'static str, &'static str);

#[derive(Clone, Copy, Debug)]
pub enum Expect {
    /// The answer to `Items`, in the order (start, key).
    Are(&'static [Item]),
    /// A page of items and its `more`. In a set the key is the start.
    Page(&'static [Item], Option<Position>),
    /// A page of starts and its `more`.
    StartsAre(&'static [&'static str], Option<&'static str>),
    Found(&'static str),
    Exhausted,
    KnownEmpty,
    Is(bool),
    Keys(&'static [&'static str]),
    /// Building the series fails.
    BuildFails(Fault),
    /// The series is built and the query fails.
    Fails(Fault),
}

/// The heading of the rule.
#[derive(Clone, Copy, Debug)]
pub enum Rule {
    /// In `docs/rfc5545.md`, under "Overrides".
    Profile(&'static str),
    /// In `docs/engine.md`, under "A series and its overrides".
    Engine(&'static str),
}

/// `otherwise` of a case that does not tell a Choice from its alternative.
pub const THE_SAME: &str = "The same.";

#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub name: &'static str,
    pub rule: Rule,
    /// The rows of the table "Decisions on overrides" that the case tests.
    pub rows: &'static [u8],
    pub series: Series,
    pub ask: Ask,
    pub expect: Expect,
    /// The derivation.
    pub why: &'static str,
    /// For a Choice, the alternative and the answer it would give, or
    /// [`THE_SAME`]. A case that names no Choice in `rows` can leave it empty.
    pub otherwise: &'static str,
}

use Ask::*;
use Expect::*;
use Overrides::*;
use Rule::*;

const fn policy(gap: Gap, overlap: Overlap) -> Policy {
    Policy { gap, overlap }
}
const DEFAULT: Policy = policy(Gap::ShiftForward, Overlap::Earlier);
const BACKWARD: Policy = policy(Gap::ShiftBackward, Overlap::Earlier);
const TRANSITION: Policy = policy(Gap::Transition, Overlap::Earlier);
const GAP_SKIP: Policy = policy(Gap::Skip, Overlap::Earlier);
const GAP_ERROR: Policy = policy(Gap::Error, Overlap::Earlier);
const LATER: Policy = policy(Gap::ShiftForward, Overlap::Later);
const BOTH: Policy = policy(Gap::ShiftForward, Overlap::Both);
const FOLD_SKIP: Policy = policy(Gap::ShiftForward, Overlap::Skip);
const FOLD_ERROR: Policy = policy(Gap::ShiftForward, Overlap::Error);
const STRICT: Policy = policy(Gap::Error, Overlap::Error);

const fn plan(text: &'static str) -> Option<Master> {
    Some(Master {
        text,
        attached: None,
        cancelled: false,
        sequence: 0,
    })
}
const fn cancelled(text: &'static str) -> Option<Master> {
    Some(Master {
        text,
        attached: None,
        cancelled: true,
        sequence: 0,
    })
}
const fn series(
    master: Option<Master>,
    overrides: &'static [&'static str],
    zone: &'static str,
    policy: Policy,
) -> Series {
    Series {
        master,
        overrides: Listed(overrides),
        zone,
        policy,
    }
}
/// A series in UTC.
const fn utc(master: &'static str, overrides: &'static [&'static str]) -> Series {
    series(plan(master), overrides, "UTC", DEFAULT)
}
/// A series in or projected to Berlin with the default policy.
const fn berlin(master: &'static str, overrides: &'static [&'static str]) -> Series {
    series(plan(master), overrides, B, DEFAULT)
}
const fn berlin_by(
    policy: Policy,
    master: &'static str,
    overrides: &'static [&'static str],
) -> Series {
    series(plan(master), overrides, B, policy)
}
/// A series in or projected to New York with the default policy.
const fn new_york(master: &'static str, overrides: &'static [&'static str]) -> Series {
    series(plan(master), overrides, N, DEFAULT)
}
/// A series in New York with the policy gap Error.
const fn gap_error(master: &'static str, overrides: &'static [&'static str]) -> Series {
    series(plan(master), overrides, N, GAP_ERROR)
}
/// Overrides without a master.
const fn alone(overrides: &'static [&'static str], zone: &'static str) -> Series {
    series(None, overrides, zone, DEFAULT)
}

const B: &str = "Europe/Berlin";
const N: &str = "America/New_York";
const HAVANA: &str = "America/Havana";
const LORD_HOWE: &str = "Australia/Lord_Howe";
const TOKYO: &str = "Asia/Tokyo";
const BOGOTA: &str = "America/Bogota";
const KWAJALEIN: &str = "Pacific/Kwajalein";

/// August 12 to 15 in Berlin from 09:00 to 09:45: 07:00Z to 07:45Z.
const AUGUST: &str = "DTSTART;TZID=Europe/Berlin:20240812T090000\nDTEND;TZID=Europe/Berlin:20240812T094500\nRRULE:FREQ=DAILY;COUNT=4";
/// AUGUST without the instance of August 13.
const AUGUST_LESS_13: &str = "DTSTART;TZID=Europe/Berlin:20240812T090000\nDTEND;TZID=Europe/Berlin:20240812T094500\nRRULE:FREQ=DAILY;COUNT=4\nEXDATE;TZID=Europe/Berlin:20240813T090000";
/// February 5, 12, 19 and 26 from 14:00Z to 15:30Z.
const FEBRUARY: &str = "DTSTART:20240205T140000Z\nDURATION:PT90M\nRRULE:FREQ=WEEKLY;COUNT=4";
/// Berlin noon for 30 minutes: March 30 11:00Z, March 31 and April 1 10:00Z.
const NOON_MARCH: &str =
    "DTSTART;TZID=Europe/Berlin:20240330T120000\nDURATION:PT30M\nRRULE:FREQ=DAILY;COUNT=3";
/// Berlin noon for 30 minutes: October 26 10:00Z, October 27 and 28 11:00Z.
const NOON_OCTOBER: &str =
    "DTSTART;TZID=Europe/Berlin:20241026T120000\nDURATION:PT30M\nRRULE:FREQ=DAILY;COUNT=3";
/// Berlin 02:20 for 15 minutes: October 26 00:20Z, October 27 00:20Z and, in the
/// second pass, 01:20Z, October 28 01:20Z.
const NIGHT_OCTOBER: &str =
    "DTSTART;TZID=Europe/Berlin:20241026T022000\nDURATION:PT15M\nRRULE:FREQ=DAILY;COUNT=3";
/// New York 17:00 for 40 minutes: March 8 and 9 22:00Z, March 10 21:00Z.
const FIVE_PM: &str = "DTSTART;TZID=America/New_York:20240308T170000\nDTEND;TZID=America/New_York:20240308T174000\nRRULE:FREQ=DAILY;COUNT=3";
/// Two days from Monday August 5, 12 and 19. Midnight in Berlin is 22:00Z.
const ALL_DAY: &str =
    "DTSTART;VALUE=DATE:20240805\nDTEND;VALUE=DATE:20240807\nRRULE:FREQ=WEEKLY;COUNT=3";
/// Berlin 02:30 for 20 minutes without an end of the rule: March 28 to 30 at
/// 01:30Z, March 31 missing, from April 1 at 00:30Z.
const HALF_PAST_TWO: &str =
    "DTSTART;TZID=Europe/Berlin:20240328T023000\nDURATION:PT20M\nRRULE:FREQ=DAILY";
/// From March 29 on at 15:00 for 20 minutes.
const TO_THREE_PM: &str = "RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240329T023000\nDTSTART;TZID=Europe/Berlin:20240329T150000\nDURATION:PT20M";
/// New York at a quarter past each hour, for no time, from March 9, 2024 20:15 EST:
/// 01:15Z, 02:15Z and so on to 06:15Z on March 10, which is 01:15 EST. 02:15 is
/// missing. Read with −04:00 it is 06:15Z, its first projection, and with −05:00
/// it is 07:15Z, its last. 07:15Z is 03:15 EDT and an instance, as is each
/// quarter past after it.
const QUARTER_PAST: &str = "DTSTART;TZID=America/New_York:20240309T201500\nRRULE:FREQ=HOURLY";
/// QUARTER_PAST with a second instance one second after each.
const QUARTER_PAST_TWICE: &str =
    "DTSTART;TZID=America/New_York:20240309T201500\nRRULE:FREQ=HOURLY;BYSECOND=0,1";
/// QUARTER_PAST from 23:15 EST = 04:15Z. Its instances are 04:15Z, 05:15Z and
/// 06:15Z, and the fourth label is the missing one.
const COUNT_3: &str = "DTSTART;TZID=America/New_York:20240309T231500\nRRULE:FREQ=HOURLY;COUNT=3";
const COUNT_4: &str = "DTSTART;TZID=America/New_York:20240309T231500\nRRULE:FREQ=HOURLY;COUNT=4";
const COUNT_9: &str = "DTSTART;TZID=America/New_York:20240309T231500\nRRULE:FREQ=HOURLY;COUNT=9";
/// New York 02:15 each day: March 8 and 9 07:15Z, March 10 missing, March 11
/// 06:15Z.
const QUARTER_PAST_TWO: &str = "DTSTART;TZID=America/New_York:20240308T021500\nRRULE:FREQ=DAILY";
/// Removes the instance of 02:15Z, far from the missing label.
const LESS_ONE: &str = "RECURRENCE-ID:20240310T021500Z\nSTATUS:CANCELLED";
/// From 02:15Z on half an hour later, so D is 30 minutes. W is one hour in New
/// York. A search for the start s ends before s + 30 min.
const TO_QUARTER_TO: &str =
    "RECURRENCE-ID;RANGE=THISANDFUTURE:20240310T021500Z\nDTSTART:20240310T024500Z";
/// The same from 04:15Z on, the first instance of COUNT_3 and COUNT_9.
const TO_QUARTER_TO_FIVE: &str =
    "RECURRENCE-ID;RANGE=THISANDFUTURE:20240310T041500Z\nDTSTART:20240310T044500Z";
/// December 28, 29 and 30, 9999 from 22:00Z to 23:00Z.
const LAST_DAYS: &str = "DTSTART:99991228T220000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=3";

/// Three items start on August 14 at 07:00Z: that of August 12 for two hours,
/// the instance for 45 minutes and that of August 20, which is no instance, for
/// no time. August 13 and 15 are as in AUGUST.
const PILE: Series = berlin(
    AUGUST,
    &[
        "RECURRENCE-ID;TZID=Europe/Berlin:20240820T090000\nDTSTART;TZID=Europe/Berlin:20240814T090000",
        "RECURRENCE-ID;TZID=Europe/Berlin:20240812T090000\nDTSTART;TZID=Europe/Berlin:20240814T090000\nDTEND;TZID=Europe/Berlin:20240814T110000",
    ],
);

macro_rules! cases {
    ($($name:literal, $rule:expr, $rows:expr, $series:expr, $ask:expr => $expect:expr, $why:literal, $otherwise:literal;)+) => {
        &[$(Case {
            name: $name,
            rule: $rule,
            rows: &$rows,
            series: $series,
            ask: $ask,
            expect: $expect,
            why: $why,
            otherwise: $otherwise,
        }),+]
    };
}

/// One instance replaced: which one, by what, and how long.
pub const SINGLE: &[Case] = cases![
    "replaces-its-instance", Profile("What an override does"), [1],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T141000\nDTEND;TZID=Europe/Berlin:20240813T150000"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T121000Z", "20240813T130000Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "K = 09:00 CEST = 07:00Z is the second instance. 14:10 CEST is 12:10Z and 15:00 is 13:00Z. The other three stay.",
        "";
    "original-time-is-free", Profile("What an override does"), [1],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T141000\nDTEND;TZID=Europe/Berlin:20240813T150000"]), Overlap("20240813T070000Z", "20240813T080000Z", 10, None)
        => Page(&[], None),
        "The window holds only the original time. The item runs from 12:10Z.",
        "";
    "rrule-in-an-override", Profile("What an override does"), [22],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nRRULE:FREQ=DAILY;COUNT=2"]), Build
        => BuildFails(Fault::UnsupportedProperty), "An override with RRULE is refused.",
        "Ignoring the RRULE builds the series, with one item at February 12 16:00Z.";
    "rdate-in-an-override", Profile("What an override does"), [22],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nRDATE:20240213T160000Z"]), Build
        => BuildFails(Fault::UnsupportedProperty), "An override with RDATE is refused.",
        "Ignoring the RDATE builds the series.";
    "exdate-in-an-override", Profile("What an override does"), [22],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nEXDATE:20240212T160000Z"]), Build
        => BuildFails(Fault::UnsupportedProperty), "An override with EXDATE is refused.",
        "Ignoring the EXDATE builds the series.";
    "exrule-in-an-override", Profile("What an override does"), [22],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nEXRULE:FREQ=WEEKLY"]), Build
        => BuildFails(Fault::UnsupportedProperty), "EXRULE is refused like RRULE.",
        "Ignoring the EXRULE builds the series.";
    "unused-property", Profile("What an override does"), [],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nSUMMARY:Moved\nDTSTART:20240212T160000Z\nDURATION:PT1H"]), Overlap("20240212T000000Z", "20240213T000000Z", 10, None)
        => Page(&[("20240212T140000Z", "20240212T160000Z", "20240212T170000Z")], None),
        "SUMMARY is not part of a series and raises nothing.", "`Unsupported` for every property that the profile does not use.";
    "other-status", Profile("Terms"), [],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nDURATION:PT1H\nSTATUS:TENTATIVE"]), Overlap("20240212T000000Z", "20240213T000000Z", 10, None)
        => Page(&[("20240212T140000Z", "20240212T160000Z", "20240212T170000Z")], None),
        "Only CANCELLED has an effect, so this is a plain override of February 12.", "";
    "moved-past-a-neighbour", Profile("The items of a series"), [1],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240812T090000\nDTSTART;TZID=Europe/Berlin:20240814T110000\nDTEND;TZID=Europe/Berlin:20240814T113000"]), Items
        => Are(&[("20240813T070000Z", "20240813T070000Z", "20240813T074500Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z"), ("20240812T070000Z", "20240814T090000Z", "20240814T093000Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "11:00 CEST on August 14 is 09:00Z. The order is by start, so the smallest key comes third.", "";
    "count-is-not-refilled", Profile("The items of a series"), [],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240815T090000\nDTSTART;TZID=Europe/Berlin:20240813T120000\nDTEND;TZID=Europe/Berlin:20240813T123000"]), Next("20240814T070000Z")
        => Exhausted,
        "COUNT=4 ends with August 15, which moved to August 13 10:00Z. The last start is August 14 07:00Z. There is no August 16.", "";
    "until-ignores-the-new-time", Profile("The items of a series"), [],
        utc("DTSTART:20240205T140000Z\nDURATION:PT90M\nRRULE:FREQ=WEEKLY;UNTIL=20240219T140000Z", &["RECURRENCE-ID:20240219T140000Z\nDTSTART:20240304T090000Z\nDURATION:PT20M"]), Items
        => Are(&[("20240205T140000Z", "20240205T140000Z", "20240205T153000Z"), ("20240212T140000Z", "20240212T140000Z", "20240212T153000Z"), ("20240219T140000Z", "20240304T090000Z", "20240304T092000Z")]),
        "UNTIL selects February 5, 12 and 19. The override of the last one lies after UNTIL and stands.", "";

    // How a key is matched.
    "utc-key-on-a-zoned-master", Profile("How a key is matched"), [2, 18],
        berlin(AUGUST, &["RECURRENCE-ID:20240814T070000Z\nDTSTART;TZID=Europe/Berlin:20240814T100000\nDTEND;TZID=Europe/Berlin:20240814T104500"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T070000Z", "20240813T074500Z"), ("20240814T070000Z", "20240814T080000Z", "20240814T084500Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "07:00Z is 09:00 CEST, the instance of August 14. 10:00 CEST is 08:00Z.",
        "Compared as text the key names nothing, and August 14 has two items, at 07:00Z and 08:00Z.";
    "date-key-of-a-missing-date", Profile("How a key is matched"), [2],
        series(plan("DTSTART;VALUE=DATE:19930820\nRRULE:FREQ=DAILY;COUNT=4"), &["RECURRENCE-ID;VALUE=DATE:19930821\nSTATUS:CANCELLED"], KWAJALEIN, DEFAULT), Items
        => Are(&[("19930820T120000Z", "19930820T120000Z", "19930821T120000Z"), ("19930822T120000Z", "19930822T120000Z", "19930823T120000Z")]),
        "Kwajalein had no August 21. Midnight on August 20 by −12:00 is 12:00Z that day. Midnight on August 21 is missing and by −12:00 is August 21 12:00Z. Midnight on August 22 by +12:00 is the same instant, so M has it once. Midnight on August 23 is August 22 12:00Z. The key is August 21 12:00Z and removes the shared instance. The first item ends at the midnight of August 21, August 21 12:00Z. The last has the date August 23 and ends at the midnight of August 24, August 23 12:00Z.",
        "Compared by date, August 22 still gives an item at August 21 12:00Z.";
    "floating-key-by-instant", Profile("How a key is matched"), [2],
        berlin("DTSTART:20240330T021500\nDURATION:PT20M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID:20240331T031500\nSTATUS:CANCELLED"]), Items
        => Are(&[("20240330T011500Z", "20240330T011500Z", "20240330T013500Z"), ("20240401T001500Z", "20240401T001500Z", "20240401T003500Z")]),
        "02:15 on March 31 is missing in Berlin and by +01:00 is 01:15Z, which reads 03:15. The key 03:15 by +02:00 is 01:15Z too. 02:15 on March 30 is 01:15Z and on April 1 00:15Z.",
        "Compared by reading, 03:15 names nothing, and March 31 01:15Z stays.";
    "key-names-the-first-pass", Profile("How a key is matched"), [2],
        berlin_by(BOTH, NIGHT_OCTOBER, &["RECURRENCE-ID;TZID=Europe/Berlin:20241027T022000\nSTATUS:CANCELLED"]), Items
        => Are(&[("20241026T002000Z", "20241026T002000Z", "20241026T003500Z"), ("20241027T012000Z", "20241027T012000Z", "20241027T013500Z"), ("20241028T012000Z", "20241028T012000Z", "20241028T013500Z")]),
        "R(02:20) under Both is the first pass, 00:20Z. The second pass, 01:20Z, is another instance and stays.",
        "A key that names both, as an EXDATE does, leaves only October 26 and 28.";
    "utc-key-names-the-second-pass", Profile("How a key is matched"), [2],
        berlin_by(BOTH, NIGHT_OCTOBER, &["RECURRENCE-ID:20241027T012000Z\nDTSTART;TZID=Europe/Berlin:20241027T050000\nDURATION:PT15M"]), Items
        => Are(&[("20241026T002000Z", "20241026T002000Z", "20241026T003500Z"), ("20241027T002000Z", "20241027T002000Z", "20241027T003500Z"), ("20241027T012000Z", "20241027T040000Z", "20241027T041500Z"), ("20241028T012000Z", "20241028T012000Z", "20241028T013500Z")]),
        "01:20Z is the second pass. 05:00 CET is 04:00Z. The first pass stays.",
        "Compared by text the UTC key names nothing, and 01:20Z stays as a fifth item.";
    "floating-key-names-the-first-pass", Profile("How a key is matched"), [2],
        berlin_by(BOTH, "DTSTART:20241026T022000\nDURATION:PT15M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID:20241027T022000\nSTATUS:CANCELLED"]), Items
        => Are(&[("20241026T002000Z", "20241026T002000Z", "20241026T003500Z"), ("20241027T012000Z", "20241027T012000Z", "20241027T013500Z"), ("20241028T012000Z", "20241028T012000Z", "20241028T013500Z")]),
        "The key is R(02:20) = 00:20Z. The second pass has no floating key.",
        "A comparison by reading removes both passes.";
    "key-under-later", Profile("How a key is matched"), [2],
        berlin_by(LATER, NIGHT_OCTOBER, &["RECURRENCE-ID;TZID=Europe/Berlin:20241027T022000\nSTATUS:CANCELLED"]), Items
        => Are(&[("20241026T002000Z", "20241026T002000Z", "20241026T003500Z"), ("20241028T012000Z", "20241028T012000Z", "20241028T013500Z")]),
        "Under Later both the instance and R of the key are 01:20Z.", "The same.";
    "utc-key-of-the-pass-not-chosen", Profile("How a key is matched"), [2],
        berlin_by(LATER, NIGHT_OCTOBER, &["RECURRENCE-ID:20241027T002000Z\nSTATUS:CANCELLED"]), Unmatched
        => Keys(&["20241027T002000Z"]),
        "Under Later the instance of October 27 is 01:20Z. 00:20Z reads 02:20 as well and is no instance.",
        "Compared by local reading, the key names the instance and the list is empty.";
    "key-is-the-original-start", Profile("How a key is matched"), [],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T141000\nDTEND;TZID=Europe/Berlin:20240813T150000", "RECURRENCE-ID;TZID=Europe/Berlin:20240813T141000\nDTSTART;TZID=Europe/Berlin:20240813T180000\nDTEND;TZID=Europe/Berlin:20240813T183000"]), Overlap("20240813T000000Z", "20240814T000000Z", 10, None)
        => Page(&[("20240813T070000Z", "20240813T121000Z", "20240813T130000Z"), ("20240813T121000Z", "20240813T160000Z", "20240813T163000Z")], None),
        "The second key, 12:10Z, is the new time of the first override and no instance. So both items exist.", "";

    // Dates written in an override.
    "new-start-repeated-both", Profile("Dates written in an override"), [19],
        berlin_by(BOTH, NOON_OCTOBER, &["RECURRENCE-ID;TZID=Europe/Berlin:20241027T120000\nDTSTART;TZID=Europe/Berlin:20241027T024000\nDURATION:PT30M"]), Items
        => Are(&[("20241026T100000Z", "20241026T100000Z", "20241026T103000Z"), ("20241027T110000Z", "20241027T004000Z", "20241027T011000Z"), ("20241028T110000Z", "20241028T110000Z", "20241028T113000Z")]),
        "02:40 occurs twice. R under Both is the first, CEST, 00:40Z. K is 12:00 CET = 11:00Z.",
        "Two items with the key October 27 11:00Z, at 00:40Z and 01:40Z.";
    "new-start-repeated-skip", Profile("Dates written in an override"), [19],
        berlin_by(FOLD_SKIP, NOON_OCTOBER, &["RECURRENCE-ID;TZID=Europe/Berlin:20241027T120000\nDTSTART;TZID=Europe/Berlin:20241027T024000\nDURATION:PT30M"]), Overlap("20241027T000000Z", "20241028T000000Z", 10, None)
        => Page(&[("20241027T110000Z", "20241027T004000Z", "20241027T011000Z")], None),
        "Skip selects no instant for 02:40, so R is the first occurrence, 00:40Z.",
        "The policy skips the label, and October 27 has no item.";
    "new-start-repeated-later", Profile("Dates written in an override"), [19],
        berlin_by(LATER, NOON_OCTOBER, &["RECURRENCE-ID;TZID=Europe/Berlin:20241027T120000\nDTSTART;TZID=Europe/Berlin:20241027T024000\nDURATION:PT30M"]), Overlap("20241027T000000Z", "20241028T000000Z", 10, None)
        => Page(&[("20241027T110000Z", "20241027T014000Z", "20241027T021000Z")], None),
        "Later selects one instant, 02:40 CET = 01:40Z.", "The same.";
    "new-start-repeated-error", Profile("Dates written in an override"), [19],
        berlin_by(FOLD_ERROR, NOON_OCTOBER, &["RECURRENCE-ID;TZID=Europe/Berlin:20241027T120000\nDTSTART;TZID=Europe/Berlin:20241027T024000\nDURATION:PT30M"]), Build
        => BuildFails(Fault::RepeatedTime), "02:40 was written and is repeated.",
        "The first occurrence, as for a shifted start: 00:40Z.";
    "new-start-missing-default", Profile("Dates written in an override"), [19],
        berlin(NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T120000\nDTSTART;TZID=Europe/Berlin:20240331T024000\nDURATION:PT30M"]), Items
        => Are(&[("20240330T110000Z", "20240330T110000Z", "20240330T113000Z"), ("20240331T100000Z", "20240331T014000Z", "20240331T021000Z"), ("20240401T100000Z", "20240401T100000Z", "20240401T103000Z")]),
        "02:40 is missing. By +01:00, the offset before the gap, it is 01:40Z.", "The same.";
    "new-start-missing-skip", Profile("Dates written in an override"), [19],
        berlin_by(GAP_SKIP, NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T120000\nDTSTART;TZID=Europe/Berlin:20240331T024000\nDURATION:PT30M"]), Overlap("20240331T000000Z", "20240401T000000Z", 10, None)
        => Page(&[("20240331T100000Z", "20240331T014000Z", "20240331T021000Z")], None),
        "Skip selects no instant, so R uses the offset before the gap: 01:40Z.",
        "The label is skipped and March 31 has no item.";
    "new-start-missing-backward", Profile("Dates written in an override"), [19],
        berlin_by(BACKWARD, NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T120000\nDTSTART;TZID=Europe/Berlin:20240331T024000\nDURATION:PT30M"]), Overlap("20240331T000000Z", "20240401T000000Z", 10, None)
        => Page(&[("20240331T100000Z", "20240331T004000Z", "20240331T011000Z")], None),
        "By +02:00, the offset after the gap, 02:40 is 00:40Z.", "The same.";
    "new-start-missing-transition", Profile("Dates written in an override"), [19],
        berlin_by(TRANSITION, NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T120000\nDTSTART;TZID=Europe/Berlin:20240331T024000\nDURATION:PT30M"]), Overlap("20240331T000000Z", "20240401T000000Z", 10, None)
        => Page(&[("20240331T100000Z", "20240331T010000Z", "20240331T013000Z")], None),
        "The first instant after the gap is 01:00Z.", "The same.";
    "new-start-missing-error", Profile("Dates written in an override"), [19],
        berlin_by(GAP_ERROR, NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T120000\nDTSTART;TZID=Europe/Berlin:20240331T024000\nDURATION:PT30M"]), Build
        => BuildFails(Fault::MissingTime), "02:40 was written and is missing.",
        "The offset before the gap, as for a shifted start: 01:40Z.";
    "key-missing-error", Profile("Dates written in an override"), [19],
        berlin_by(GAP_ERROR, NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T024000\nSTATUS:CANCELLED"]), Build
        => BuildFails(Fault::MissingTime), "The key is a written label too, also if the override is cancelled.", "The same.";
    "key-repeated-error", Profile("Dates written in an override"), [19],
        berlin_by(FOLD_ERROR, NOON_OCTOBER, &["RECURRENCE-ID;TZID=Europe/Berlin:20241027T024000\nSTATUS:CANCELLED"]), Build
        => BuildFails(Fault::RepeatedTime), "The key occurs twice.", "The same.";
    "key-missing-skip", Profile("Dates written in an override"), [5, 19],
        berlin_by(GAP_SKIP, "DTSTART;TZID=Europe/Berlin:20240330T021500\nDURATION:PT20M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T021500\nDTSTART;TZID=Europe/Berlin:20240331T100000\nDURATION:PT20M"]), Items
        => Are(&[("20240330T011500Z", "20240330T011500Z", "20240330T013500Z"), ("20240331T011500Z", "20240331T080000Z", "20240331T082000Z"), ("20240401T001500Z", "20240401T001500Z", "20240401T003500Z"), ("20240402T001500Z", "20240402T001500Z", "20240402T003500Z")]),
        "Skip gives the rule no instance on March 31, and a skipped label spends no COUNT, so M is March 30, April 1 and 2. The key is R(02:15) = 01:15Z. It is no instance, and the override stands at 10:00 CEST = 08:00Z.",
        "The label of the key is skipped like one of the rule, and the override is lost.";
    "end-repeated-later", Profile("Dates written in an override"), [19],
        berlin_by(LATER, NOON_OCTOBER, &["RECURRENCE-ID;TZID=Europe/Berlin:20241027T120000\nDTSTART;TZID=Europe/Berlin:20241027T013000\nDTEND;TZID=Europe/Berlin:20241027T023000"]), Overlap("20241026T230000Z", "20241027T090000Z", 10, None)
        => Page(&[("20241027T110000Z", "20241026T233000Z", "20241027T013000Z")], None),
        "01:30 is CEST, 23:30Z on October 26. DTEND 02:30 under Later is CET, 01:30Z. The length is two hours.", "The same.";
    "end-missing-error", Profile("Dates written in an override"), [19],
        berlin_by(GAP_ERROR, NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T120000\nDTSTART;TZID=Europe/Berlin:20240331T013000\nDTEND;TZID=Europe/Berlin:20240331T023000"]), Build
        => BuildFails(Fault::MissingTime), "A written DTEND is missing.", "The same.";
    "date-start-without-midnight", Profile("Dates written in an override"), [19],
        series(plan("DTSTART;VALUE=DATE:20240305\nRRULE:FREQ=DAILY;COUNT=2"), &["RECURRENCE-ID;VALUE=DATE:20240306\nDTSTART;VALUE=DATE:20240310"], HAVANA, BACKWARD), Items
        => Are(&[("20240305T050000Z", "20240305T050000Z", "20240306T050000Z"), ("20240306T050000Z", "20240310T040000Z", "20240311T040000Z")]),
        "Midnight on March 10 is missing in Havana. By −04:00, the offset after the gap, it is 04:00Z, which reads March 9 23:00. Its date is still March 10, so one day ends at midnight on March 11, 04:00Z.", "The same.";
    "key-before-year-1", Profile("Building a series"), [19],
        series(plan("DTSTART;TZID=Asia/Tokyo:00010102T120000\nRRULE:FREQ=DAILY;COUNT=2"), &["RECURRENCE-ID;TZID=Asia/Tokyo:00010101T080000\nSTATUS:CANCELLED"], TOKYO, DEFAULT), Build
        => BuildFails(Fault::OutOfRange), "Tokyo began at +09:18:59, so 08:00 on the first day is 22:41:01Z on the last day of year 0. The label is resolved in step 3, also for a cancelled override.",
        "As a key that is no instance, the series is built with two items.";
    "end-after-year-9999", Profile("Building a series"), [],
        series(plan("DTSTART;TZID=America/Bogota:99991230T170000\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=2"), &["RECURRENCE-ID;TZID=America/Bogota:99991231T170000\nDTSTART;TZID=America/Bogota:99991231T180000\nDTEND;TZID=America/Bogota:99991231T190000"], BOGOTA, DEFAULT), Build
        => BuildFails(Fault::OutOfRange), "18:00 is 23:00Z on the last day. The written DTEND, 19:00, is 00:00Z on the first day of the year 10000. It is resolved when the series is built.",
        "Like a computed end, it fails only the query that reports it.";

    // The length.
    "start-and-end-across-a-change", Profile("The length of an override"), [],
        new_york(FIVE_PM, &["RECURRENCE-ID;TZID=America/New_York:20240309T170000\nDTSTART;TZID=America/New_York:20240309T183000\nDTEND;TZID=America/New_York:20240310T183000"]), Items
        => Are(&[("20240308T220000Z", "20240308T220000Z", "20240308T224000Z"), ("20240309T220000Z", "20240309T233000Z", "20240310T223000Z"), ("20240310T210000Z", "20240310T210000Z", "20240310T214000Z")]),
        "18:30 EST is 23:30Z and 18:30 EDT on March 10 is 22:30Z: 23 hours.", "";
    "one-day-is-nominal", Profile("The length of an override"), [],
        new_york(FIVE_PM, &["RECURRENCE-ID;TZID=America/New_York:20240309T170000\nDTSTART;TZID=America/New_York:20240309T183000\nDURATION:P1D"]), Overlap("20240309T230000Z", "20240310T000000Z", 10, None)
        => Page(&[("20240309T220000Z", "20240309T233000Z", "20240310T223000Z")], None),
        "One day after March 9 18:30 is March 10 18:30 EDT, 22:30Z.", "";
    "24-hours-are-exact", Profile("The length of an override"), [],
        new_york(FIVE_PM, &["RECURRENCE-ID;TZID=America/New_York:20240309T170000\nDTSTART;TZID=America/New_York:20240309T183000\nDURATION:PT24H"]), Overlap("20240309T230000Z", "20240310T000000Z", 10, None)
        => Page(&[("20240309T220000Z", "20240309T233000Z", "20240310T233000Z")], None),
        "86,400 seconds after 23:30Z.", "";
    "start-alone-is-zero", Profile("The length of an override"), [3],
        new_york(FIVE_PM, &["RECURRENCE-ID;TZID=America/New_York:20240309T170000\nDTSTART;TZID=America/New_York:20240309T183000"]), Items
        => Are(&[("20240308T220000Z", "20240308T220000Z", "20240308T224000Z"), ("20240309T220000Z", "20240309T233000Z", "20240309T233000Z"), ("20240310T210000Z", "20240310T210000Z", "20240310T214000Z")]),
        "§3.6.1: a timed DTSTART without an end ends when it starts.",
        "With the master's 40 minutes the item ends at March 10 00:10Z.";
    "start-alone-window-after", Profile("The length of an override"), [3],
        new_york(FIVE_PM, &["RECURRENCE-ID;TZID=America/New_York:20240309T170000\nDTSTART;TZID=America/New_York:20240309T183000"]), Overlap("20240309T234000Z", "20240309T235000Z", 10, None)
        => Page(&[], None),
        "The item of zero length at 23:30Z does not reach the window.",
        "With the master's 40 minutes the item is in progress.";
    "start-alone-date", Profile("The length of an override"), [3],
        berlin(ALL_DAY, &["RECURRENCE-ID;VALUE=DATE:20240812\nDTSTART;VALUE=DATE:20240814"]), Items
        => Are(&[("20240804T220000Z", "20240804T220000Z", "20240806T220000Z"), ("20240811T220000Z", "20240813T220000Z", "20240814T220000Z"), ("20240818T220000Z", "20240818T220000Z", "20240820T220000Z")]),
        "Midnight on August 14 is August 13 22:00Z. A DATE without an end lasts one day.",
        "With the master's two days the item ends at August 15 22:00Z.";
    "end-alone", Profile("The length of an override"), [4],
        new_york(FIVE_PM, &["RECURRENCE-ID;TZID=America/New_York:20240309T170000\nDTEND;TZID=America/New_York:20240309T190000"]), Overlap("20240309T000000Z", "20240310T120000Z", 10, None)
        => Page(&[("20240309T220000Z", "20240309T220000Z", "20240310T000000Z")], None),
        "It starts at its key, 22:00Z, and ends at 19:00 EST, March 10 00:00Z.",
        "`Invalid`, for the missing DTSTART.";
    "end-alone-date", Profile("The length of an override"), [4],
        berlin(ALL_DAY, &["RECURRENCE-ID;VALUE=DATE:20240812\nDTEND;VALUE=DATE:20240815"]), Items
        => Are(&[("20240804T220000Z", "20240804T220000Z", "20240806T220000Z"), ("20240811T220000Z", "20240811T220000Z", "20240814T220000Z"), ("20240818T220000Z", "20240818T220000Z", "20240820T220000Z")]),
        "From the key, August 12, to August 15 are three days. Midnight on August 12 is August 11 22:00Z.", "`Invalid`, for the missing DTSTART.";
    "end-alone-on-a-missing-date", Profile("The length of an override"), [4],
        series(plan("DTSTART;VALUE=DATE:19930820\nRRULE:FREQ=DAILY;COUNT=4"), &["RECURRENCE-ID;VALUE=DATE:19930821\nDTEND;VALUE=DATE:19930824"], KWAJALEIN, DEFAULT), Overlap("19930821T120000Z", "19930821T130000Z", 10, None)
        => Page(&[("19930821T120000Z", "19930821T120000Z", "19930824T120000Z")], None),
        "The written dates, August 21 and 24, are three days apart. K is August 21 12:00Z, which has the date August 22. Three days later is August 25, whose midnight by +12:00 is August 24 12:00Z. The item of August 20 ends when the window begins.",
        "From date(K), August 22, to August 24 are two days, and the item ends at August 23 12:00Z.";
    "duration-alone", Profile("The length of an override"), [4],
        new_york(FIVE_PM, &["RECURRENCE-ID;TZID=America/New_York:20240309T170000\nDURATION:PT3H"]), Overlap("20240309T000000Z", "20240310T120000Z", 10, None)
        => Page(&[("20240309T220000Z", "20240309T220000Z", "20240310T010000Z")], None),
        "It starts at its key, 22:00Z, and lasts three hours.", "`Invalid`, for the missing DTSTART.";
    "nothing-written", Profile("The length of an override"), [4],
        new_york("DTSTART;TZID=America/New_York:20240308T170000\nDURATION:P1D\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;TZID=America/New_York:20240309T170000\nSEQUENCE:1"]), Items
        => Are(&[("20240308T220000Z", "20240308T220000Z", "20240309T220000Z"), ("20240309T220000Z", "20240309T220000Z", "20240310T210000Z"), ("20240310T210000Z", "20240310T210000Z", "20240311T210000Z")]),
        "The override has its key as start and the master's length, one nominal day: March 10 17:00 EDT is 21:00Z.",
        "`Invalid`, for the missing DTSTART.";
    "attached-length-is-the-masters", Profile("The length of an override"), [4],
        series(Some(Master { text: "DTSTART;TZID=Europe/Berlin:20240812T090000\nRRULE:FREQ=DAILY;COUNT=2", attached: Some((0, 2_700)), cancelled: false, sequence: 0 }), &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000"], B, DEFAULT), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T070000Z", "20240813T074500Z")]),
        "The attached 2,700 seconds are the length of the master, and the override without dates takes it.",
        "`Invalid`, for the missing DTSTART.";
    "nothing-written-no-master", Profile("The length of an override"), [4, 7],
        alone(&["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000"], B), Items
        => Are(&[("20240813T070000Z", "20240813T070000Z", "20240813T070000Z")]),
        "Without a master the length is that of §3.6.1, zero for a timed start.", "`Invalid`, for the missing DTSTART or master.";
    "nothing-written-no-master-date", Profile("The length of an override"), [4, 7],
        alone(&["RECURRENCE-ID;VALUE=DATE:20240331"], B), Items
        => Are(&[("20240330T230000Z", "20240330T230000Z", "20240331T220000Z")]),
        "One day for a DATE. Midnight on March 31 is 23:00Z the day before, and on April 1 by +02:00 22:00Z: 23 hours.", "`Invalid`, for the missing DTSTART or master.";
    "end-at-the-key", Profile("The length of an override"), [],
        new_york(FIVE_PM, &["RECURRENCE-ID;TZID=America/New_York:20240309T170000\nDTEND;TZID=America/New_York:20240309T170000"]), Items
        => Are(&[("20240308T220000Z", "20240308T220000Z", "20240308T224000Z"), ("20240309T220000Z", "20240309T220000Z", "20240309T220000Z"), ("20240310T210000Z", "20240310T210000Z", "20240310T214000Z")]),
        "The end equals the start, which is the key: no length.", "";
    "date-end-at-the-key", Profile("The length of an override"), [],
        berlin(ALL_DAY, &["RECURRENCE-ID;VALUE=DATE:20240812\nDTEND;VALUE=DATE:20240812"]), Items
        => Are(&[("20240804T220000Z", "20240804T220000Z", "20240806T220000Z"), ("20240811T220000Z", "20240811T220000Z", "20240812T220000Z"), ("20240818T220000Z", "20240818T220000Z", "20240820T220000Z")]),
        "A DATE that ends on the day of its start lasts that day.", "";
    "date-end-before-the-key", Profile("The length of an override"), [],
        berlin(ALL_DAY, &["RECURRENCE-ID;VALUE=DATE:20240812\nDTEND;VALUE=DATE:20240811"]), Build
        => BuildFails(Fault::Invalid), "August 11 is before August 12.", "";
    "date-of-zero-days", Profile("The length of an override"), [],
        berlin(ALL_DAY, &["RECURRENCE-ID;VALUE=DATE:20240812\nDTSTART;VALUE=DATE:20240813\nDURATION:P0D"]), Items
        => Are(&[("20240804T220000Z", "20240804T220000Z", "20240806T220000Z"), ("20240811T220000Z", "20240812T220000Z", "20240813T220000Z"), ("20240818T220000Z", "20240818T220000Z", "20240820T220000Z")]),
        "One day from August 13, as without an end.", "";
    "end-before-the-start", Profile("The length of an override"), [],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nDTEND:20240212T153000Z"]), Build
        => BuildFails(Fault::Invalid), "15:30Z is before 16:00Z.", "";
    "duration-of-zero", Profile("The length of an override"), [],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nDURATION:PT0S"]), Items
        => Are(&[("20240205T140000Z", "20240205T140000Z", "20240205T153000Z"), ("20240212T140000Z", "20240212T160000Z", "20240212T160000Z"), ("20240219T140000Z", "20240219T140000Z", "20240219T153000Z"), ("20240226T140000Z", "20240226T140000Z", "20240226T153000Z")]),
        "A DURATION of zero ends at the start, as in an event.", "";
    "duration-with-a-t-at-its-end", Profile("The length of an override"), [],
        new_york(FIVE_PM, &["RECURRENCE-ID;TZID=America/New_York:20240309T170000\nDURATION:P1DT"]), Overlap("20240309T000000Z", "20240310T120000Z", 10, None)
        => Page(&[("20240309T220000Z", "20240309T220000Z", "20240310T210000Z")], None),
        "One nominal day: 17:00 EDT on March 10 is 21:00Z.", "";
    "longest-length", Profile("The length of an override"), [],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDURATION:P3652058DT23H59M59S"]), Matches("20240212T140000Z")
        => Is(true), "3,652,058 × 86,400 + 86,399 = 315,537,897,599 seconds, which is the limit. The end is out of range and is not reported by a query for starts.", "";
    "length-over-the-limit", Profile("The length of an override"), [],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDURATION:P3652059D"]), Build
        => BuildFails(Fault::OutOfRange), "3,652,059 × 86,400 = 315,537,897,600 seconds, one over the limit.", "";
];

/// Keys that are no instance, series without a master, several overrides of one
/// key, and cancelled components.
pub const KEYS: &[Case] = cases![
    "unmatched-key-stands", Profile("A key that is no instance"), [5],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240820T090000\nDTSTART;TZID=Europe/Berlin:20240820T100000\nDTEND;TZID=Europe/Berlin:20240820T110000"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T070000Z", "20240813T074500Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z"), ("20240820T070000Z", "20240820T080000Z", "20240820T090000Z")]),
        "M ends on August 15. The override of August 20 stands at 10:00 CEST = 08:00Z.",
        "Dropped, the series has four items. As `Invalid`, it is not built.";
    "unmatched-key-without-dates", Profile("A key that is no instance"), [4, 5],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240820T090000"]), Overlap("20240816T000000Z", "20240901T000000Z", 10, None)
        => Page(&[("20240820T070000Z", "20240820T070000Z", "20240820T074500Z")], None),
        "It stands at its key with the master's 45 minutes.", "Dropped, the window is empty.";
    "exdate-leaves-the-override", Profile("A key that is no instance"), [8],
        berlin(AUGUST_LESS_13, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T141000\nDTEND;TZID=Europe/Berlin:20240813T150000"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T121000Z", "20240813T130000Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "The EXDATE takes August 13 out of M. The override then has an unmatched key and stands at 12:10Z.",
        "The EXDATE removes the override too, and three items are left.";
    "exdate-at-the-new-time", Profile("A key that is no instance"), [],
        berlin("DTSTART;TZID=Europe/Berlin:20240812T090000\nDTEND;TZID=Europe/Berlin:20240812T094500\nRRULE:FREQ=DAILY;COUNT=4\nEXDATE;TZID=Europe/Berlin:20240813T141000", &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T141000\nDTEND;TZID=Europe/Berlin:20240813T150000"]), Overlap("20240813T000000Z", "20240814T000000Z", 10, None)
        => Page(&[("20240813T070000Z", "20240813T121000Z", "20240813T130000Z")], None),
        "14:10 is no start of the master, so the EXDATE removes nothing.", "";
    "exdate-and-cancelled", Profile("A key that is no instance"), [8, 14],
        berlin(AUGUST_LESS_13, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "Neither the master nor the cancelled override gives an item on August 13.", "An item with a status, at August 13 07:00Z.";
    "no-master", Profile("A key that is no instance"), [7],
        alone(&["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T141000\nDTEND;TZID=Europe/Berlin:20240813T150000", "RECURRENCE-ID;TZID=Europe/Berlin:20240815T090000\nDTSTART;TZID=Europe/Berlin:20240812T080000\nDTEND;TZID=Europe/Berlin:20240812T081500"], B), Items
        => Are(&[("20240815T070000Z", "20240812T060000Z", "20240812T061500Z"), ("20240813T070000Z", "20240813T121000Z", "20240813T130000Z")]),
        "M is empty and both stand, in the order of their starts.", "`Invalid`.";
    "no-master-range", Profile("A key that is no instance"), [7],
        alone(&["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T141000\nDTEND;TZID=Europe/Berlin:20240813T150000"], B), Items
        => Are(&[("20240813T070000Z", "20240813T121000Z", "20240813T130000Z")]),
        "There is no later instance to shift.", "`Invalid`.";

    // Several overrides with one key.
    "higher-sequence", Profile("Two overrides with one key"), [9],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nDURATION:PT1H\nSEQUENCE:3", "RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T180000Z\nDURATION:PT1H\nSEQUENCE:1"]), Overlap("20240212T000000Z", "20240213T000000Z", 10, None)
        => Page(&[("20240212T140000Z", "20240212T160000Z", "20240212T170000Z")], None),
        "3 is higher than 1, although the other one was given last.", "`Invalid`. If the last one counted, 18:00Z.";
    "sequence-before-dtstamp", Profile("Two overrides with one key"), [9],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nDURATION:PT1H\nSEQUENCE:10\nDTSTAMP:20240101T000000Z", "RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T180000Z\nDURATION:PT1H\nSEQUENCE:9\nDTSTAMP:20240201T000000Z"]), Overlap("20240212T000000Z", "20240213T000000Z", 10, None)
        => Page(&[("20240212T140000Z", "20240212T160000Z", "20240212T170000Z")], None),
        "SEQUENCE is compared first and as a number, 10 over 9. DTSTAMP is not reached.", "`Invalid`.";
    "later-dtstamp", Profile("Two overrides with one key"), [9],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nDURATION:PT1H\nSEQUENCE:2\nDTSTAMP:20240201T080000Z", "RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T180000Z\nDURATION:PT1H\nSEQUENCE:2\nDTSTAMP:20240201T075900Z"]), Overlap("20240212T000000Z", "20240213T000000Z", 10, None)
        => Page(&[("20240212T140000Z", "20240212T160000Z", "20240212T170000Z")], None),
        "Equal SEQUENCE. 08:00Z is later than 07:59Z.", "`Invalid`.";
    "missing-sequence-is-0", Profile("Two overrides with one key"), [9],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nDURATION:PT1H\nDTSTAMP:20240201T080000Z", "RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T180000Z\nDURATION:PT1H\nSEQUENCE:0\nDTSTAMP:20240201T075900Z"]), Overlap("20240212T000000Z", "20240213T000000Z", 10, None)
        => Page(&[("20240212T140000Z", "20240212T160000Z", "20240212T170000Z")], None),
        "The missing SEQUENCE is 0 and equals the written 0, so the later DTSTAMP decides.", "`Invalid`.";
    "missing-dtstamp-is-earliest", Profile("Two overrides with one key"), [9],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nDURATION:PT1H\nDTSTAMP:19700101T000000Z", "RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T180000Z\nDURATION:PT1H"]), Overlap("20240212T000000Z", "20240213T000000Z", 10, None)
        => Page(&[("20240212T140000Z", "20240212T160000Z", "20240212T170000Z")], None),
        "A missing DTSTAMP is earlier than any written one, so the first counts although the second was given last.", "`Invalid`.";
    "last-one-given", Profile("Two overrides with one key"), [9],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nDURATION:PT1H", "RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T180000Z\nDURATION:PT1H", "RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T170000Z\nDURATION:PT1H"]), Overlap("20240212T000000Z", "20240213T000000Z", 10, None)
        => Page(&[("20240212T140000Z", "20240212T170000Z", "20240212T180000Z")], None),
        "SEQUENCE and DTSTAMP are missing in all three, so the third counts.", "`Invalid`.";
    "one-key-written-in-two-ways", Profile("Two overrides with one key"), [2, 9],
        berlin(AUGUST, &["RECURRENCE-ID:20240813T070000Z\nDTSTART;TZID=Europe/Berlin:20240813T110000\nDTEND;TZID=Europe/Berlin:20240813T120000\nSEQUENCE:1", "RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T130000\nDTEND;TZID=Europe/Berlin:20240813T140000"]), Overlap("20240813T000000Z", "20240814T000000Z", 10, None)
        => Page(&[("20240813T070000Z", "20240813T090000Z", "20240813T100000Z")], None),
        "Both keys are 07:00Z. SEQUENCE 1 counts: 11:00 CEST = 09:00Z.", "With keys compared as text both stand, at 09:00Z and 11:00Z.";
    "cancelled-one-counts", Profile("Two overrides with one key"), [9, 14],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nSTATUS:CANCELLED\nSEQUENCE:2", "RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T180000Z\nDURATION:PT1H\nSEQUENCE:1"]), Items
        => Are(&[("20240205T140000Z", "20240205T140000Z", "20240205T153000Z"), ("20240219T140000Z", "20240219T140000Z", "20240219T153000Z"), ("20240226T140000Z", "20240226T140000Z", "20240226T153000Z")]),
        "The cancelled revision is the newer one, so February 12 has no item.", "`Invalid`.";
    "cancelled-one-is-obsolete", Profile("Two overrides with one key"), [9, 14],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T180000Z\nDURATION:PT1H\nSEQUENCE:3", "RECURRENCE-ID:20240212T140000Z\nSTATUS:CANCELLED\nSEQUENCE:2"]), Overlap("20240212T000000Z", "20240213T000000Z", 10, None)
        => Page(&[("20240212T140000Z", "20240212T180000Z", "20240212T190000Z")], None),
        "The meeting was reinstated by SEQUENCE 3.", "`Invalid`.";
    "single-makes-a-range-obsolete", Profile("Two overrides with one key"), [9],
        utc(FEBRUARY, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z\nDTSTART:20240212T150000Z\nDURATION:PT1H\nSEQUENCE:1", "RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T170000Z\nDURATION:PT1H\nSEQUENCE:2"]), Items
        => Are(&[("20240205T140000Z", "20240205T140000Z", "20240205T153000Z"), ("20240212T140000Z", "20240212T170000Z", "20240212T180000Z"), ("20240219T140000Z", "20240219T140000Z", "20240219T153000Z"), ("20240226T140000Z", "20240226T140000Z", "20240226T153000Z")]),
        "RANGE is not part of the key. The range is dropped, so February 19 and 26 are not shifted.",
        "If the range lives on for later instances, they are at 15:00Z for one hour.";
    "range-makes-a-single-obsolete", Profile("Two overrides with one key"), [9],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T170000Z\nDURATION:PT1H\nSEQUENCE:1", "RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z\nDTSTART:20240212T150000Z\nDURATION:PT1H\nSEQUENCE:2"]), Items
        => Are(&[("20240205T140000Z", "20240205T140000Z", "20240205T153000Z"), ("20240212T140000Z", "20240212T150000Z", "20240212T160000Z"), ("20240219T140000Z", "20240219T150000Z", "20240219T160000Z"), ("20240226T140000Z", "20240226T150000Z", "20240226T160000Z")]),
        "The single is dropped. The range moves February 12 and the later ones by one hour.",
        "If a single were always kept beside a range, February 12 would be at 17:00Z.";
    "older-than-the-master", Profile("Two overrides with one key"), [9],
        series(Some(Master { text: FEBRUARY, attached: None, cancelled: false, sequence: 7 }), &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nDURATION:PT1H\nSEQUENCE:1"], "UTC", DEFAULT), Overlap("20240212T000000Z", "20240213T000000Z", 10, None)
        => Page(&[("20240212T140000Z", "20240212T160000Z", "20240212T170000Z")], None),
        "SEQUENCE is compared between overrides of one key only.", "The override is older than the master and ignored: 14:00Z to 15:30Z.";

    // Cancelled components.
    "cancelled-override", Profile("Cancelled components"), [14],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000\nSTATUS:CANCELLED"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T070000Z", "20240813T074500Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "August 14 does not occur.", "An item with a status, at August 14 07:00Z.";
    "cancelled-override-with-dates", Profile("Cancelled components"), [14],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000\nDTSTART;TZID=Europe/Berlin:20240814T150000\nDTEND;TZID=Europe/Berlin:20240814T160000\nSTATUS:CANCELLED"]), Overlap("20240814T000000Z", "20240815T000000Z", 10, None)
        => Page(&[], None),
        "The dates of a cancelled override are not used.", "An item with a status, at 13:00Z.";
    "cancelled-master", Profile("Cancelled components"), [15],
        series(cancelled(AUGUST), &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T141000\nDTEND;TZID=Europe/Berlin:20240813T150000"], B, DEFAULT), Items
        => Are(&[]),
        "The status of the master empties the series, the override included.",
        "With STATUS read for each component alone, August 13 12:10Z to 13:00Z stays.";
    "cancelled-range", Profile("Cancelled components"), [16],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z")]),
        "The key and the instances of August 14 and 15 are gone.", "Only August 13 is cancelled, and August 14 and 15 stay.";
    "single-in-a-cancelled-range", Profile("Cancelled components"), [16],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED", "RECURRENCE-ID;TZID=Europe/Berlin:20240815T090000\nDTSTART;TZID=Europe/Berlin:20240815T120000\nDTEND;TZID=Europe/Berlin:20240815T123000"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240815T070000Z", "20240815T100000Z", "20240815T103000Z")]),
        "The override with a later key stands: 12:00 CEST = 10:00Z.", "By the letter of \"all instances after\" it is cancelled too.";
    "earlier-instance-moved-into-a-cancelled-range", Profile("Cancelled components"), [16],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED", "RECURRENCE-ID;TZID=Europe/Berlin:20240812T090000\nDTSTART;TZID=Europe/Berlin:20240815T120000\nDTEND;TZID=Europe/Berlin:20240815T123000"]), Items
        => Are(&[("20240812T070000Z", "20240815T100000Z", "20240815T103000Z")]),
        "A range goes by keys. The key of August 12 is before it, whatever the new time.", "Only August 13 is cancelled, and August 14 and 15 stay.";
    "cancelled-range-until-the-next", Profile("Cancelled components"), [13, 16],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED", "RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240814T090000\nDTSTART;TZID=Europe/Berlin:20240814T100000\nDTEND;TZID=Europe/Berlin:20240814T103000"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240814T070000Z", "20240814T080000Z", "20240814T083000Z"), ("20240815T070000Z", "20240815T080000Z", "20240815T083000Z")]),
        "The cancelled range ends where the next one begins. August 14 and 15 are one hour later, at 08:00Z for 30 minutes.", "If the cancellation reached all later instances, August 15 would be gone.";
    "cancelled-range-between-two-instances", Profile("Cancelled components"), [5, 16],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T200000\nSTATUS:CANCELLED"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T070000Z", "20240813T074500Z")]),
        "18:00Z on August 13 is no instance. August 14 and 15 have later keys and are gone.", "A range that covers only its own key leaves all four.";
    "cancelled-inside-a-range", Profile("Cancelled components"), [14],
        utc(FEBRUARY, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z\nDTSTART:20240212T150000Z\nDURATION:PT1H", "RECURRENCE-ID:20240219T140000Z\nSTATUS:CANCELLED"]), Items
        => Are(&[("20240205T140000Z", "20240205T140000Z", "20240205T153000Z"), ("20240212T140000Z", "20240212T150000Z", "20240212T160000Z"), ("20240226T140000Z", "20240226T150000Z", "20240226T160000Z")]),
        "The key names the original start of February 19, which the range would have moved to 15:00Z.", "An item with a status, at February 19 14:00Z.";
];

/// RANGE=THISANDFUTURE.
pub const RANGES: &[Case] = cases![
    "shifts-later-instances", Profile("RANGE=THISANDFUTURE"), [11, 12],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T113000\nDTEND;TZID=Europe/Berlin:20240813T130000"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T093000Z", "20240813T110000Z"), ("20240814T070000Z", "20240814T093000Z", "20240814T110000Z"), ("20240815T070000Z", "20240815T093000Z", "20240815T110000Z")]),
        "D is 2 h 30 min and the length 90 minutes. August 12 has an earlier key.", "The same.";
    "single-inside-a-range", Profile("RANGE=THISANDFUTURE"), [11],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T113000\nDTEND;TZID=Europe/Berlin:20240813T130000", "RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000\nDTSTART;TZID=Europe/Berlin:20240814T100000\nDTEND;TZID=Europe/Berlin:20240814T101000"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T093000Z", "20240813T110000Z"), ("20240814T070000Z", "20240814T080000Z", "20240814T081000Z"), ("20240815T070000Z", "20240815T093000Z", "20240815T110000Z")]),
        "The single of August 14 has its own time and length. August 15 is shifted as before.", "The same.";
    "single-without-dates-inside-a-range", Profile("RANGE=THISANDFUTURE"), [4],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T113000\nDTEND;TZID=Europe/Berlin:20240813T130000", "RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000"]), Overlap("20240814T000000Z", "20240815T000000Z", 10, None)
        => Page(&[("20240814T070000Z", "20240814T070000Z", "20240814T074500Z")], None),
        "Without DTSTART it starts at its key, the original time, with the master's 45 minutes. The range does not reach it.",
        "`Invalid`, for the missing DTSTART.";
    "earlier-key-moved-behind-a-range", Profile("RANGE=THISANDFUTURE"), [11],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240812T090000\nDTSTART;TZID=Europe/Berlin:20240814T200000\nDTEND;TZID=Europe/Berlin:20240814T210000", "RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T100000\nDTEND;TZID=Europe/Berlin:20240813T103000"]), Items
        => Are(&[("20240813T070000Z", "20240813T080000Z", "20240813T083000Z"), ("20240814T070000Z", "20240814T080000Z", "20240814T083000Z"), ("20240812T070000Z", "20240814T180000Z", "20240814T190000Z"), ("20240815T070000Z", "20240815T080000Z", "20240815T083000Z")]),
        "Subsequent goes by the key. That of August 12 is before the range, so its item stays at 20:00 CEST = 18:00Z.", "The same.";

    // The shift, across an offset change.
    "march-25-hours", Profile("The shift of a range"), [11],
        new_york("DTSTART;TZID=America/New_York:20240307T181500\nDURATION:PT45M\nRRULE:FREQ=DAILY;COUNT=5", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=America/New_York:20240308T181500\nDTSTART;TZID=America/New_York:20240309T191500\nDTEND;TZID=America/New_York:20240309T204500"]), Items
        => Are(&[("20240307T231500Z", "20240307T231500Z", "20240308T000000Z"), ("20240308T231500Z", "20240310T001500Z", "20240310T014500Z"), ("20240309T231500Z", "20240310T231500Z", "20240311T004500Z"), ("20240310T221500Z", "20240311T231500Z", "20240312T004500Z"), ("20240311T221500Z", "20240312T231500Z", "20240313T004500Z")]),
        "M is 23:15Z on March 7 to 9 and 22:15Z on March 10 and 11. S is March 9 19:15 EST = March 10 00:15Z, so D is 25 h of reading. March 9 18:15 + 25 h = March 10 19:15 EDT = 23:15Z. March 10 18:15 gives March 11 19:15 EDT = 23:15Z, and March 11 gives March 12 23:15Z. Each lasts 90 minutes.",
        "With 25 elapsed hours the key March 9 23:15Z is at March 11 00:15Z, 20:15 EDT.";
    "march-into-the-change", Profile("The shift of a range"), [11],
        new_york("DTSTART;TZID=America/New_York:20240302T100000\nDURATION:PT2H\nRRULE:FREQ=WEEKLY;COUNT=4", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=America/New_York:20240309T100000\nDTSTART;TZID=America/New_York:20240311T083000\nDTEND;TZID=America/New_York:20240311T093000"]), Items
        => Are(&[("20240302T150000Z", "20240302T150000Z", "20240302T170000Z"), ("20240309T150000Z", "20240311T123000Z", "20240311T133000Z"), ("20240316T140000Z", "20240318T123000Z", "20240318T133000Z"), ("20240323T140000Z", "20240325T123000Z", "20240325T133000Z")]),
        "S is Monday 08:30 EDT = 12:30Z. From Saturday 10:00 to Monday 08:30 are 46 h 30 min of reading. Saturday March 16 10:00 gives Monday March 18 08:30 EDT = 12:30Z, and March 23 gives March 25 12:30Z.",
        "The elapsed difference is 45 h 30 min: March 18 and 25 at 11:30Z, 07:30 EDT.";
    "november-into-the-change", Profile("The shift of a range"), [11],
        new_york("DTSTART;TZID=America/New_York:20241025T160000\nDURATION:PT30M\nRRULE:FREQ=WEEKLY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=America/New_York:20241101T160000\nDTSTART;TZID=America/New_York:20241104T092000\nDTEND;TZID=America/New_York:20241104T100000"]), Items
        => Are(&[("20241025T200000Z", "20241025T200000Z", "20241025T203000Z"), ("20241101T200000Z", "20241104T142000Z", "20241104T150000Z"), ("20241108T210000Z", "20241111T142000Z", "20241111T150000Z")]),
        "S is Monday 09:20 EST = 14:20Z. From Friday 16:00 to Monday 09:20 are 65 h 20 min of reading. Friday November 8 16:00 EST = 21:00Z gives Monday November 11 09:20 = 14:20Z.",
        "The elapsed difference is 66 h 20 min: November 11 at 15:20Z, 10:20 EST.";
    "november-back-over-the-change", Profile("The shift of a range"), [11],
        new_york("DTSTART;TZID=America/New_York:20241101T030000\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=4", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=America/New_York:20241102T030000\nDTSTART;TZID=America/New_York:20241101T230000\nDURATION:PT1H"]), Items
        => Are(&[("20241101T070000Z", "20241101T070000Z", "20241101T080000Z"), ("20241102T070000Z", "20241102T030000Z", "20241102T040000Z"), ("20241103T080000Z", "20241103T030000Z", "20241103T040000Z"), ("20241104T080000Z", "20241104T040000Z", "20241104T050000Z")]),
        "D is −4 h. November 3 03:00 EST = 08:00Z reads 03:00 and moves to November 2 23:00 EDT = November 3 03:00Z. November 4 03:00 moves to November 3 23:00 EST = November 4 04:00Z.",
        "Four elapsed hours before November 3 08:00Z is 04:00Z, 00:00 EDT.";
    "berlin-march", Profile("The shift of a range"), [11],
        berlin("DTSTART;TZID=Europe/Berlin:20240328T233000\nDURATION:PT25M\nRRULE:FREQ=DAILY;COUNT=5", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240329T233000\nDTSTART;TZID=Europe/Berlin:20240330T034500\nDURATION:PT25M"]), Items
        => Are(&[("20240328T223000Z", "20240328T223000Z", "20240328T225500Z"), ("20240329T223000Z", "20240330T024500Z", "20240330T031000Z"), ("20240330T223000Z", "20240331T014500Z", "20240331T021000Z"), ("20240331T213000Z", "20240401T014500Z", "20240401T021000Z"), ("20240401T213000Z", "20240402T014500Z", "20240402T021000Z")]),
        "D is 4 h 15 min. S is 03:45 CET = 02:45Z. March 30 23:30 CET = 22:30Z moves to March 31 03:45 CEST = 01:45Z, although only 3 h 15 min pass. March 31 and April 1 23:30 CEST = 21:30Z move to 03:45 CEST = 01:45Z.",
        "4 h 15 min after March 30 22:30Z is March 31 02:45Z, 04:45 CEST.";
    "berlin-october", Profile("The shift of a range"), [11],
        berlin("DTSTART;TZID=Europe/Berlin:20241025T200000\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=4", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241026T200000\nDTSTART;TZID=Europe/Berlin:20241027T100000\nDTEND;TZID=Europe/Berlin:20241027T110000"]), Items
        => Are(&[("20241025T180000Z", "20241025T180000Z", "20241025T190000Z"), ("20241026T180000Z", "20241027T090000Z", "20241027T100000Z"), ("20241027T190000Z", "20241028T090000Z", "20241028T100000Z"), ("20241028T190000Z", "20241029T090000Z", "20241029T100000Z")]),
        "20:00 is 18:00Z until October 26 and 19:00Z after. S is 10:00 CET = 09:00Z. D is 14 h of reading. October 27 20:00 gives October 28 10:00 = 09:00Z, and October 28 gives October 29 09:00Z.",
        "15 hours elapse from K to S, so October 28 would be at 10:00Z, 11:00 CET.";
    "lord-howe-half-hour", Profile("The shift of a range"), [11],
        series(plan("DTSTART;TZID=Australia/Lord_Howe:20240928T110000\nDURATION:PT1H\nRRULE:FREQ=WEEKLY;COUNT=3"), &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Australia/Lord_Howe:20241005T110000\nDTSTART;TZID=Australia/Lord_Howe:20241006T110000\nDURATION:PT1H"], LORD_HOWE, DEFAULT), Items
        => Are(&[("20240928T003000Z", "20240928T003000Z", "20240928T013000Z"), ("20241005T003000Z", "20241006T000000Z", "20241006T010000Z"), ("20241012T000000Z", "20241013T000000Z", "20241013T010000Z")]),
        "11:00 by +10:30 is 00:30Z and by +11:00 00:00Z. D is 24 h of reading, so October 12 moves to October 13 11:00 = 00:00Z.",
        "23 h 30 min elapse from K to S, so October 13 would be at October 12 23:30Z, 10:30.";
    "floating-november", Profile("The shift of a range"), [11],
        new_york("DTSTART:20241101T200000\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE:20241102T200000\nDTSTART:20241103T040000\nDURATION:PT1H"]), Items
        => Are(&[("20241102T000000Z", "20241102T000000Z", "20241102T010000Z"), ("20241103T000000Z", "20241103T090000Z", "20241103T100000Z"), ("20241104T010000Z", "20241104T090000Z", "20241104T100000Z")]),
        "Projected to New York. 20:00 EDT is 00:00Z the next day, and 20:00 EST on November 3 is 01:00Z. S is 04:00 EST = 09:00Z. D is 8 h of reading, so November 3 20:00 gives November 4 04:00 = 09:00Z.",
        "9 hours elapse from K to S, so the last start would be 10:00Z.";
    "utc-seconds", Profile("The shift of a range"), [11],
        utc(FEBRUARY, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z\nDTSTART:20240213T151500Z\nDTEND:20240213T171500Z"]), Items
        => Are(&[("20240205T140000Z", "20240205T140000Z", "20240205T153000Z"), ("20240212T140000Z", "20240213T151500Z", "20240213T171500Z"), ("20240219T140000Z", "20240220T151500Z", "20240220T171500Z"), ("20240226T140000Z", "20240227T151500Z", "20240227T171500Z")]),
        "D is 25 h 15 min, for every later instance.", "The same.";
    "date-days", Profile("The shift of a range"), [11],
        berlin("DTSTART;VALUE=DATE:20240329\nRRULE:FREQ=DAILY;COUNT=4", &["RECURRENCE-ID;RANGE=THISANDFUTURE;VALUE=DATE:20240330\nDTSTART;VALUE=DATE:20240331\nDTEND;VALUE=DATE:20240402"]), Items
        => Are(&[("20240328T230000Z", "20240328T230000Z", "20240329T230000Z"), ("20240329T230000Z", "20240330T230000Z", "20240401T220000Z"), ("20240330T230000Z", "20240331T220000Z", "20240402T220000Z"), ("20240331T220000Z", "20240401T220000Z", "20240403T220000Z")]),
        "Midnight is 23:00Z the day before through March 31 and 22:00Z from April 1. D is one day and the length two days. March 31 moves to April 1 = March 31 22:00Z and ends on April 3 = April 2 22:00Z. April 1 moves to April 2 = April 1 22:00Z.",
        "With 24 elapsed hours the key March 30 23:00Z is at March 31 23:00Z, 01:00 CEST.";
    "date-key-on-a-merged-day", Profile("The shift of a range"), [2, 11],
        series(plan("DTSTART;VALUE=DATE:19930820\nRRULE:FREQ=DAILY;COUNT=4"), &["RECURRENCE-ID;RANGE=THISANDFUTURE;VALUE=DATE:19930821\nDTSTART;VALUE=DATE:19930823"], KWAJALEIN, DEFAULT), Items
        => Are(&[("19930820T120000Z", "19930820T120000Z", "19930821T120000Z"), ("19930821T120000Z", "19930822T120000Z", "19930823T120000Z"), ("19930822T120000Z", "19930823T120000Z", "19930824T120000Z")]),
        "K is August 21 12:00Z, the midnight of the missing August 21 and of August 22. date(K) is the later one, August 22. S is the midnight of August 23 by +12:00, August 22 12:00Z. So D is one day. The instance August 22 12:00Z has the date August 23 and moves to the midnight of August 24, August 23 12:00Z.",
        "Between the written dates D is two days, and the last item starts at August 24 12:00Z.";
    "date-shift-onto-a-missing-midnight", Profile("The shift of a range"), [20],
        series(plan("DTSTART;VALUE=DATE:20240308\nRRULE:FREQ=DAILY;COUNT=3"), &["RECURRENCE-ID;RANGE=THISANDFUTURE;VALUE=DATE:20240308\nDTSTART;VALUE=DATE:20240309"], HAVANA, DEFAULT), Items
        => Are(&[("20240308T050000Z", "20240309T050000Z", "20240310T050000Z"), ("20240309T050000Z", "20240310T050000Z", "20240311T040000Z"), ("20240310T050000Z", "20240311T040000Z", "20240312T040000Z")]),
        "Midnight on March 10 is missing in Havana and by −05:00 is 05:00Z. From March 11 midnight is 04:00Z. The instance of March 10, 05:00Z, reads 01:00 and has the date March 10, so it moves to the midnight of March 11.", "The same.";
    "date-shift-under-backward", Profile("The shift of a range"), [20],
        series(plan("DTSTART;VALUE=DATE:20240308\nRRULE:FREQ=DAILY;COUNT=3"), &["RECURRENCE-ID;RANGE=THISANDFUTURE;VALUE=DATE:20240308\nDTSTART;VALUE=DATE:20240309"], HAVANA, BACKWARD), Items
        => Are(&[("20240308T050000Z", "20240309T050000Z", "20240310T040000Z"), ("20240309T050000Z", "20240310T040000Z", "20240311T040000Z"), ("20240310T040000Z", "20240311T040000Z", "20240312T040000Z")]),
        "By −04:00 the missing midnight is 04:00Z, which reads March 9 23:00. date() is the latest date whose midnight it is, March 10. So the instance of March 10 moves to March 11, not to March 10.", "The same.";
    "date-shift-from-a-midnight-the-policy-skips", Profile("The shift of a range"), [20],
        series(plan("DTSTART;VALUE=DATE:20241101\nRRULE:FREQ=DAILY;COUNT=4"), &["RECURRENCE-ID;RANGE=THISANDFUTURE;VALUE=DATE:20241102\nDTSTART;VALUE=DATE:20241103"], HAVANA, FOLD_SKIP), Items
        => Are(&[("20241101T040000Z", "20241101T040000Z", "20241102T040000Z"), ("20241102T040000Z", "20241103T040000Z", "20241104T050000Z"), ("20241104T050000Z", "20241105T050000Z", "20241106T050000Z"), ("20241105T050000Z", "20241106T050000Z", "20241107T050000Z")]),
        "Midnight on November 3 occurs twice in Havana, at 04:00Z and 05:00Z. Skip gives the rule no instance there and spends no COUNT, so M is November 1, 2, 4 and 5. S is R of that midnight, 04:00Z. No midnight resolves to it under the policy, but that of November 3 does with R, so date(S) is November 3 and D is one day. It ends at the midnight of November 4, 05:00Z.",
        "The same.";
    "date-shift-of-both-passes", Profile("The shift of a range"), [10, 20],
        series(plan("DTSTART;VALUE=DATE:20241102\nRRULE:FREQ=DAILY;COUNT=2"), &["RECURRENCE-ID;RANGE=THISANDFUTURE;VALUE=DATE:20241102\nDTSTART;VALUE=DATE:20241104"], HAVANA, BOTH), Items
        => Are(&[("20241102T040000Z", "20241104T050000Z", "20241105T050000Z"), ("20241103T040000Z", "20241105T050000Z", "20241106T050000Z"), ("20241103T050000Z", "20241105T050000Z", "20241106T050000Z")]),
        "Under Both, November 3 has the instances 04:00Z and 05:00Z, and the date of both is November 3 by the policy. D is two days, so both move to the midnight of November 5.",
        "With date(s) from R alone, 05:00Z is R of no midnight and has no date. With one item for each start, two items.";
    "no-shift-keeps-both-passes", Profile("The shift of a range"), [11],
        berlin_by(BOTH, NIGHT_OCTOBER, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241026T022000\nDTSTART;TZID=Europe/Berlin:20241026T022000\nDTEND;TZID=Europe/Berlin:20241026T031000"]), Items
        => Are(&[("20241026T002000Z", "20241026T002000Z", "20241026T011000Z"), ("20241027T002000Z", "20241027T002000Z", "20241027T011000Z"), ("20241027T012000Z", "20241027T012000Z", "20241027T021000Z"), ("20241028T012000Z", "20241028T012000Z", "20241028T021000Z")]),
        "S = K, so D = 0 and nothing is resolved again. Each instance lasts 50 elapsed minutes.",
        "Resolved again, the second pass at 01:20Z would move to R(02:20) = 00:20Z.";
    "range-from-the-second-pass", Profile("The shift of a range"), [2, 11],
        berlin_by(BOTH, NIGHT_OCTOBER, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20241027T012000Z\nDTSTART;TZID=Europe/Berlin:20241027T042000\nDURATION:PT15M"]), Items
        => Are(&[("20241026T002000Z", "20241026T002000Z", "20241026T003500Z"), ("20241027T002000Z", "20241027T002000Z", "20241027T003500Z"), ("20241027T012000Z", "20241027T032000Z", "20241027T033500Z"), ("20241028T012000Z", "20241028T032000Z", "20241028T033500Z")]),
        "K is the second pass and reads 02:20. S is 04:20 CET = 03:20Z, so D is 2 h. The first pass, 00:20Z, is before K. October 28 02:20 gives 04:20 = 03:20Z.", "Compared as text the UTC key names nothing, and 01:20Z stays as a fifth item.";
    "both-passes-shifted-to-one-start", Profile("The shift of a range"), [10, 20],
        berlin_by(BOTH, NIGHT_OCTOBER, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241026T022000\nDTSTART;TZID=Europe/Berlin:20241027T090000\nDURATION:PT15M"]), Items
        => Are(&[("20241026T002000Z", "20241027T080000Z", "20241027T081500Z"), ("20241027T002000Z", "20241028T080000Z", "20241028T081500Z"), ("20241027T012000Z", "20241028T080000Z", "20241028T081500Z"), ("20241028T012000Z", "20241029T080000Z", "20241029T081500Z")]),
        "D is 30 h 40 min. Both passes of October 27 read 02:20 and move to October 28 09:00 CET = 08:00Z. They are two items with different keys.",
        "One item for each start leaves three.";
    "starts-out-of-the-order-of-keys", Profile("The shift of a range"), [10, 11],
        berlin_by(BOTH, "DTSTART;TZID=Europe/Berlin:20241026T021000\nDURATION:PT5M\nRDATE;TZID=Europe/Berlin:20241027T021000,20241027T025000", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241026T021000\nDTSTART;TZID=Europe/Berlin:20241027T051000\nDURATION:PT5M"]), Items
        => Are(&[("20241026T001000Z", "20241027T041000Z", "20241027T041500Z"), ("20241027T001000Z", "20241028T041000Z", "20241028T041500Z"), ("20241027T011000Z", "20241028T041000Z", "20241028T041500Z"), ("20241027T005000Z", "20241028T045000Z", "20241028T045500Z"), ("20241027T015000Z", "20241028T045000Z", "20241028T045500Z")]),
        "M is October 26 00:10Z and on October 27 00:10Z, 00:50Z, 01:10Z and 01:50Z, which read 02:10, 02:50, 02:10 and 02:50. D is 27 h. They move to October 28 05:10, 05:50, 05:10 and 05:50 CET. The start of the key 01:10Z is before that of the key 00:50Z.",
        "With 28 elapsed hours the four starts are 04:10Z, 04:50Z, 05:10Z and 05:50Z.";
    "shifted-into-a-gap", Profile("The shift of a range"), [20],
        berlin("DTSTART;TZID=Europe/Berlin:20240330T011000\nDURATION:PT10M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240330T011000\nDTSTART;TZID=Europe/Berlin:20240330T025000\nDURATION:PT10M"]), Items
        => Are(&[("20240330T001000Z", "20240330T015000Z", "20240330T020000Z"), ("20240331T001000Z", "20240331T015000Z", "20240331T020000Z"), ("20240331T231000Z", "20240401T005000Z", "20240401T010000Z")]),
        "D is 1 h 40 min. March 31 02:50 is missing and by +01:00 is 01:50Z, 03:50 CEST. April 1 01:10 CEST = March 31 23:10Z moves to 02:50 CEST = 00:50Z.", "The same.";
    "shifted-into-a-gap-error", Profile("The shift of a range"), [20],
        berlin_by(STRICT, "DTSTART;TZID=Europe/Berlin:20240330T011000\nDURATION:PT10M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240330T011000\nDTSTART;TZID=Europe/Berlin:20240330T025000\nDURATION:PT10M"]), Overlap("20240331T000000Z", "20240331T120000Z", 10, None)
        => Page(&[("20240331T001000Z", "20240331T015000Z", "20240331T020000Z")], None),
        "A shifted reading never fails. Error selects no instant, so R uses +01:00.", "Applied as to a label of the rule, Error fails with `MissingTime`.";
    "shifted-into-a-gap-skip", Profile("The shift of a range"), [20],
        berlin_by(GAP_SKIP, "DTSTART;TZID=Europe/Berlin:20240330T011000\nDURATION:PT10M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240330T011000\nDTSTART;TZID=Europe/Berlin:20240330T025000\nDURATION:PT10M"]), Overlap("20240331T000000Z", "20240331T120000Z", 10, None)
        => Page(&[("20240331T001000Z", "20240331T015000Z", "20240331T020000Z")], None),
        "Skip selects no instant, so R uses +01:00.", "Applied as to a label of the rule, Skip leaves March 31 without an item.";
    "shifted-into-a-gap-backward", Profile("The shift of a range"), [20],
        berlin_by(BACKWARD, "DTSTART;TZID=Europe/Berlin:20240330T011000\nDURATION:PT10M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240330T011000\nDTSTART;TZID=Europe/Berlin:20240330T025000\nDURATION:PT10M"]), Overlap("20240331T000000Z", "20240331T120000Z", 10, None)
        => Page(&[("20240331T001000Z", "20240331T005000Z", "20240331T010000Z")], None),
        "02:50 by +02:00 is 00:50Z.", "The same.";
    "shifted-into-a-gap-transition", Profile("The shift of a range"), [20],
        berlin_by(TRANSITION, "DTSTART;TZID=Europe/Berlin:20240330T011000\nDURATION:PT10M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240330T011000\nDTSTART;TZID=Europe/Berlin:20240330T025000\nDURATION:PT10M"]), Overlap("20240331T000000Z", "20240331T120000Z", 10, None)
        => Page(&[("20240331T001000Z", "20240331T010000Z", "20240331T011000Z")], None),
        "The first instant after the gap is 01:00Z.", "The same.";
    "shifted-into-an-overlap", Profile("The shift of a range"), [20],
        berlin("DTSTART;TZID=Europe/Berlin:20241025T235000\nDURATION:PT10M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241025T235000\nDTSTART;TZID=Europe/Berlin:20241026T021000\nDURATION:PT10M"]), Items
        => Are(&[("20241025T215000Z", "20241026T001000Z", "20241026T002000Z"), ("20241026T215000Z", "20241027T001000Z", "20241027T002000Z"), ("20241027T225000Z", "20241028T011000Z", "20241028T012000Z")]),
        "D is 2 h 20 min. October 27 02:10 is repeated and the first is CEST, 00:10Z. October 27 23:50 CET = 22:50Z moves to October 28 02:10 CET = 01:10Z.", "The same.";
    "shifted-into-an-overlap-later", Profile("The shift of a range"), [20],
        berlin_by(LATER, "DTSTART;TZID=Europe/Berlin:20241025T235000\nDURATION:PT10M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241025T235000\nDTSTART;TZID=Europe/Berlin:20241026T021000\nDURATION:PT10M"]), Overlap("20241027T000000Z", "20241027T120000Z", 10, None)
        => Page(&[("20241026T215000Z", "20241027T011000Z", "20241027T012000Z")], None),
        "The second 02:10 is CET, 01:10Z.", "The same.";
    "shifted-into-an-overlap-both", Profile("The shift of a range"), [20],
        berlin_by(BOTH, "DTSTART;TZID=Europe/Berlin:20241025T235000\nDURATION:PT10M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241025T235000\nDTSTART;TZID=Europe/Berlin:20241026T021000\nDURATION:PT10M"]), Overlap("20241027T000000Z", "20241027T120000Z", 10, None)
        => Page(&[("20241026T215000Z", "20241027T001000Z", "20241027T002000Z")], None),
        "One instance moves to one instant, the first 02:10.", "Two items with the key October 26 21:50Z, at 00:10Z and 01:10Z.";
    "shifted-into-an-overlap-skip", Profile("The shift of a range"), [20],
        berlin_by(FOLD_SKIP, "DTSTART;TZID=Europe/Berlin:20241025T235000\nDURATION:PT10M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241025T235000\nDTSTART;TZID=Europe/Berlin:20241026T021000\nDURATION:PT10M"]), Overlap("20241027T000000Z", "20241027T120000Z", 10, None)
        => Page(&[("20241026T215000Z", "20241027T001000Z", "20241027T002000Z")], None),
        "Skip selects no instant for 02:10, so R is the first occurrence, 00:10Z.", "Applied as to a label of the rule, Skip leaves October 27 without an item.";
    "shifted-into-an-overlap-error", Profile("The shift of a range"), [20],
        berlin_by(STRICT, "DTSTART;TZID=Europe/Berlin:20241025T235000\nDURATION:PT10M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241025T235000\nDTSTART;TZID=Europe/Berlin:20241026T021000\nDURATION:PT10M"]), Overlap("20241027T000000Z", "20241027T120000Z", 10, None)
        => Page(&[("20241026T215000Z", "20241027T001000Z", "20241027T002000Z")], None),
        "A shifted reading never fails.", "`RepeatedTime`.";
    "key-in-a-gap", Profile("The shift of a range"), [11],
        berlin("DTSTART;TZID=Europe/Berlin:20240330T021500\nDURATION:PT20M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240331T021500\nDTSTART;TZID=Europe/Berlin:20240331T050000\nDURATION:PT20M"]), Items
        => Are(&[("20240330T011500Z", "20240330T011500Z", "20240330T013500Z"), ("20240331T011500Z", "20240331T030000Z", "20240331T032000Z"), ("20240401T001500Z", "20240401T020000Z", "20240401T022000Z")]),
        "K is 01:15Z, which reads 03:15 CEST. S is 05:00 CEST = 03:00Z. D is 1 h 45 min. April 1 02:15 moves to 04:00 CEST = 02:00Z.",
        "Between the written labels, 02:15 and 05:00, D is 2 h 45 min and April 1 is at 05:00, 03:00Z.";
    "new-start-in-a-gap", Profile("The shift of a range"), [11, 19],
        berlin("DTSTART;TZID=Europe/Berlin:20240330T090000\nDURATION:PT20M\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240331T090000\nDTSTART;TZID=Europe/Berlin:20240331T021500\nDURATION:PT20M"]), Items
        => Are(&[("20240330T080000Z", "20240330T080000Z", "20240330T082000Z"), ("20240331T070000Z", "20240331T011500Z", "20240331T013500Z"), ("20240401T070000Z", "20240401T011500Z", "20240401T013500Z")]),
        "S is 01:15Z, which reads 03:15 CEST. K reads 09:00, so D is −5 h 45 min. April 1 09:00 moves to 03:15 CEST = 01:15Z.",
        "Between the written labels D is −6 h 45 min and April 1 is at 02:15, 00:15Z.";
    "past-the-last-year", Profile("The shift of a range"), [21],
        utc("DTSTART:99991210T060000Z\nDURATION:PT1H\nRRULE:FREQ=WEEKLY;COUNT=4", &["RECURRENCE-ID;RANGE=THISANDFUTURE:99991217T060000Z\nDTSTART:99991225T050000Z\nDURATION:PT1H"]), Items
        => Are(&[("99991210T060000Z", "99991210T060000Z", "99991210T070000Z"), ("99991217T060000Z", "99991225T050000Z", "99991225T060000Z")]),
        "D is 7 days 23 h. December 24 06:00Z and December 31 06:00Z would start on January 1 05:00Z and January 8 05:00Z of the year 10000. They do not occur.", "`OutOfRange`, since the query reaches the two instances.";
    "next-past-the-last-year", Profile("The shift of a range"), [21],
        utc("DTSTART:99991210T060000Z\nDURATION:PT1H\nRRULE:FREQ=WEEKLY;COUNT=4", &["RECURRENCE-ID;RANGE=THISANDFUTURE:99991217T060000Z\nDTSTART:99991225T050000Z\nDURATION:PT1H"]), Next("99991225T050000Z")
        => Exhausted,
        "The two later instances start outside the supported years and do not occur.", "`OutOfRange`.";
    "shifted-label-after-year-9999", Profile("The shift of a range"), [21],
        series(plan("DTSTART;TZID=Asia/Tokyo:99991229T060000\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=3"), &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Asia/Tokyo:99991230T060000\nDTSTART;TZID=Asia/Tokyo:99991231T050000\nDURATION:PT1H"], TOKYO, DEFAULT), Items
        => Are(&[("99991228T210000Z", "99991228T210000Z", "99991228T220000Z"), ("99991229T210000Z", "99991230T200000Z", "99991230T210000Z"), ("99991230T210000Z", "99991231T200000Z", "99991231T210000Z")]),
        "06:00 by +09:00 is 21:00Z the day before. D is 23 h. December 31 06:00 moves to 05:00 on the next day, a label of the year 10000, and that is December 31 20:00Z. The instant is supported, so the item occurs.",
        "Judged by its label, the third item does not occur.";

    // The length under a range.
    "range-nominal-over-exact", Profile("The length under a range"), [12],
        new_york("DTSTART;TZID=America/New_York:20241101T080000\nDTEND;TZID=America/New_York:20241101T090000\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=America/New_York:20241101T080000\nDTSTART;TZID=America/New_York:20241101T083000\nDURATION:P1D"]), Items
        => Are(&[("20241101T120000Z", "20241101T123000Z", "20241102T123000Z"), ("20241102T120000Z", "20241102T123000Z", "20241103T133000Z"), ("20241103T130000Z", "20241103T133000Z", "20241104T133000Z")]),
        "08:30 is 12:30Z in EDT and 13:30Z from November 3. The nominal day of the range from November 2 08:30 ends at November 3 08:30 EST, after 25 h.",
        "With the exact kind of the master's DTEND, 24 h, the second item ends at November 3 12:30Z.";
    "range-exact-over-nominal", Profile("The length under a range"), [12],
        berlin("DTSTART;TZID=Europe/Berlin:20241025T070000\nDURATION:P1D\nRRULE:FREQ=DAILY;COUNT=3", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241025T070000\nDTSTART;TZID=Europe/Berlin:20241025T073000\nDTEND;TZID=Europe/Berlin:20241026T073000"]), Items
        => Are(&[("20241025T050000Z", "20241025T053000Z", "20241026T053000Z"), ("20241026T050000Z", "20241026T053000Z", "20241027T053000Z"), ("20241027T060000Z", "20241027T063000Z", "20241028T063000Z")]),
        "07:30 is 05:30Z in CEST and 06:30Z from October 27. DTEND gives 24 exact hours, so the second item ends at October 27 05:30Z, 06:30 CET.",
        "With the master's nominal day it ends at 07:30 CET, 06:30Z.";
    "range-without-an-end", Profile("The length under a range"), [3, 12],
        utc(FEBRUARY, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z\nDTSTART:20240212T150000Z"]), Items
        => Are(&[("20240205T140000Z", "20240205T140000Z", "20240205T153000Z"), ("20240212T140000Z", "20240212T150000Z", "20240212T150000Z"), ("20240219T140000Z", "20240219T150000Z", "20240219T150000Z"), ("20240226T140000Z", "20240226T150000Z", "20240226T150000Z")]),
        "DTSTART alone has zero length, and so have the later instances.", "With the master's 90 minutes each ends at 16:30Z.";
    "range-with-a-length-only", Profile("The length under a range"), [4, 12],
        utc(FEBRUARY, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z\nDURATION:PT15M"]), Items
        => Are(&[("20240205T140000Z", "20240205T140000Z", "20240205T153000Z"), ("20240212T140000Z", "20240212T140000Z", "20240212T141500Z"), ("20240219T140000Z", "20240219T140000Z", "20240219T141500Z"), ("20240226T140000Z", "20240226T140000Z", "20240226T141500Z")]),
        "S = K, so there is no shift. The length applies to the later instances.", "`Invalid`, for the missing DTSTART.";

    // Several ranges, RDATE and EXDATE.
    "second-range-replaces-the-first", Profile("Several ranges, RDATE and EXDATE"), [13],
        utc(FEBRUARY, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z\nDTSTART:20240212T150000Z\nDURATION:PT1H", "RECURRENCE-ID;RANGE=THISANDFUTURE:20240219T140000Z\nDTSTART:20240219T170000Z\nDURATION:PT30M"]), Items
        => Are(&[("20240205T140000Z", "20240205T140000Z", "20240205T153000Z"), ("20240212T140000Z", "20240212T150000Z", "20240212T160000Z"), ("20240219T140000Z", "20240219T170000Z", "20240219T173000Z"), ("20240226T140000Z", "20240226T170000Z", "20240226T173000Z")]),
        "The second D is 3 h from the original 14:00Z. Only it applies to February 26.", "If shifts add up, February 26 is at 18:00Z.";
    "later-key-not-later-revision", Profile("Several ranges, RDATE and EXDATE"), [13],
        utc(FEBRUARY, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240219T140000Z\nDTSTART:20240219T170000Z\nDURATION:PT30M\nSEQUENCE:1", "RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z\nDTSTART:20240212T150000Z\nDURATION:PT1H\nSEQUENCE:8"]), Items
        => Are(&[("20240205T140000Z", "20240205T140000Z", "20240205T153000Z"), ("20240212T140000Z", "20240212T150000Z", "20240212T160000Z"), ("20240219T140000Z", "20240219T170000Z", "20240219T173000Z"), ("20240226T140000Z", "20240226T170000Z", "20240226T173000Z")]),
        "The keys differ, so SEQUENCE is not compared. February 26 follows the range with the greatest key before it.", "The newest revision would put February 26 at 15:00Z for one hour.";
    "second-range-without-dates", Profile("Several ranges, RDATE and EXDATE"), [4, 13],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T100000\nDTEND;TZID=Europe/Berlin:20240813T110000", "RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240814T090000"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T080000Z", "20240813T090000Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "The second range starts at its key, so its shift is 0, and has the master's length. It ends the first range.", "If shifts add up, August 15 stays at 08:00Z.";
    "rdate-and-exdate-in-a-range", Profile("Several ranges, RDATE and EXDATE"), [11],
        berlin("DTSTART;TZID=Europe/Berlin:20240812T090000\nDTEND;TZID=Europe/Berlin:20240812T094500\nRRULE:FREQ=DAILY;COUNT=4\nRDATE;TZID=Europe/Berlin:20240814T210000\nEXDATE;TZID=Europe/Berlin:20240815T090000", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T113000\nDTEND;TZID=Europe/Berlin:20240813T130000"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T093000Z", "20240813T110000Z"), ("20240814T070000Z", "20240814T093000Z", "20240814T110000Z"), ("20240814T190000Z", "20240814T213000Z", "20240814T230000Z")]),
        "The RDATE, 21:00 CEST = 19:00Z, moves by 2 h 30 min like the others. The EXDATE names the original start of August 15.", "Matched with shifted starts, 09:00 on August 15 removes nothing, and that instance is at 09:30Z.";
    "exdate-at-a-shifted-start", Profile("Several ranges, RDATE and EXDATE"), [11],
        berlin("DTSTART;TZID=Europe/Berlin:20240812T090000\nDTEND;TZID=Europe/Berlin:20240812T094500\nRRULE:FREQ=DAILY;COUNT=4\nEXDATE;TZID=Europe/Berlin:20240815T113000", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T113000\nDTEND;TZID=Europe/Berlin:20240813T130000"]), Overlap("20240815T000000Z", "20240816T000000Z", 10, None)
        => Page(&[("20240815T070000Z", "20240815T093000Z", "20240815T110000Z")], None),
        "11:30 is no start of the master.", "Matched with shifted starts, the EXDATE removes the item.";
    "exdate-on-the-key-of-a-range", Profile("Several ranges, RDATE and EXDATE"), [5, 8],
        berlin(AUGUST_LESS_13, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T113000\nDTEND;TZID=Europe/Berlin:20240813T130000"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T093000Z", "20240813T110000Z"), ("20240814T070000Z", "20240814T093000Z", "20240814T110000Z"), ("20240815T070000Z", "20240815T093000Z", "20240815T110000Z")]),
        "August 13 is not in M, but the range stands and applies to every later instance.", "If a range needs its instance, August 14 and 15 stay at 07:00Z.";
    "tie-at-the-widest-change", Profile("Several ranges, RDATE and EXDATE"), [10, 11],
        series(plan("DTSTART;TZID=Pacific/Kwajalein:19930816T100000\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=10"), &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Pacific/Kwajalein:19930817T100000\nDTSTART;TZID=Pacific/Kwajalein:19930820T100000", "RECURRENCE-ID;TZID=Pacific/Kwajalein:19930823T100000\nDTSTART;TZID=Pacific/Kwajalein:19930822T100000", "RECURRENCE-ID;TZID=Pacific/Kwajalein:19930824T100000\nDTSTART;TZID=Pacific/Kwajalein:19930822T100000", "RECURRENCE-ID;TZID=Pacific/Kwajalein:19930825T100000\nDTSTART;TZID=Pacific/Kwajalein:19930822T100000"], KWAJALEIN, DEFAULT), Overlap("19930821T220000Z", "19930822T000000Z", 2, None)
        => Page(&[("19930818T220000Z", "19930821T220000Z", "19930821T220000Z"), ("19930819T220000Z", "19930821T220000Z", "19930821T220000Z")], Some(("19930821T220000Z", "19930819T220000Z"))),
        "D is three days. 10:00 on August 18 is 22:00Z by −12:00. It moves to August 21, which is missing, and by −12:00 is August 21 22:00Z. August 19 moves to August 22, by +12:00 the same instant. The keys August 23, 24 and 25 are 22:00Z of the day before and start at that instant too. No item has a length. Of the five the two smallest keys fill the page, and three follow.",
        "A search for the instances of the range that ends a second early misses August 19, and the second key is August 22 22:00Z.";
    "range-between-two-instances", Profile("Several ranges, RDATE and EXDATE"), [5, 11],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T100000\nDTSTART;TZID=Europe/Berlin:20240813T103000\nDTEND;TZID=Europe/Berlin:20240813T110000"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T070000Z", "20240813T074500Z"), ("20240813T080000Z", "20240813T083000Z", "20240813T090000Z"), ("20240814T070000Z", "20240814T073000Z", "20240814T080000Z"), ("20240815T070000Z", "20240815T073000Z", "20240815T080000Z")]),
        "10:00 CEST = 08:00Z is no instance, and the range has its own item. D is 30 minutes. August 13 07:00Z is before the key.", "A range that covers only itself leaves August 14 and 15 at 07:00Z.";
    "this-and-prior", Profile("Other values of RANGE"), [17],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDPRIOR;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T100000\nDTEND;TZID=Europe/Berlin:20240813T104500"]), Build
        => BuildFails(Fault::UnsupportedParameter), "The value is known and gives a reader no instruction.", "Shifting August 12 and 13 to 08:00Z, or August 13 alone.";
    "unknown-range", Profile("Other values of RANGE"), [],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDNEXT;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T100000\nDTEND;TZID=Europe/Berlin:20240813T104500"]), Build
        => BuildFails(Fault::InvalidParameter), "§3.2.13 knows no such value.", "";
];

/// Time bases and the order of building.
pub const BUILDING: &[Case] = cases![
    "utc-start-and-end", Profile("Time bases"), [18],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000\nDTSTART:20240814T160000Z\nDTEND:20240814T173000Z"]), Overlap("20240814T000000Z", "20240815T000000Z", 10, None)
        => Page(&[("20240814T070000Z", "20240814T160000Z", "20240814T173000Z")], None),
        "UTC values are instants. The key is 07:00Z.", "If only the key can be in UTC, `Unsupported`.";
    "utc-everywhere", Profile("Time bases"), [2, 18],
        berlin(AUGUST, &["RECURRENCE-ID:20240814T070000Z\nDTSTART:20240814T160000Z\nDTEND:20240814T173000Z"]), Overlap("20240814T000000Z", "20240815T000000Z", 10, None)
        => Page(&[("20240814T070000Z", "20240814T160000Z", "20240814T173000Z")], None),
        "The same with the key in UTC.", "If only the key can be in UTC, `Unsupported`.";
    "utc-end-alone", Profile("Time bases"), [4, 18],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000\nDTEND:20240814T083000Z"]), Overlap("20240814T000000Z", "20240815T000000Z", 10, None)
        => Page(&[("20240814T070000Z", "20240814T070000Z", "20240814T083000Z")], None),
        "There is no DTSTART to agree with. The item runs from the key to 08:30Z.", "If only the key can be in UTC, `Unsupported`.";
    "utc-start-counts-days-in-the-zone", Profile("Time bases"), [18],
        new_york(FIVE_PM, &["RECURRENCE-ID;TZID=America/New_York:20240309T170000\nDTSTART:20240309T233000Z\nDURATION:P1D"]), Overlap("20240309T230000Z", "20240310T000000Z", 10, None)
        => Page(&[("20240309T220000Z", "20240309T233000Z", "20240310T223000Z")], None),
        "23:30Z is 18:30 EST. One day later 18:30 is EDT, 22:30Z.", "If the days counted in UTC, the end would be 23:30Z.";
    "utc-range-shifts-in-the-zone", Profile("Time bases"), [11, 18],
        new_york("DTSTART;TZID=America/New_York:20240308T170000\nDTEND;TZID=America/New_York:20240308T174000\nRRULE:FREQ=DAILY;COUNT=4", &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240309T220000Z\nDTSTART:20240311T130000Z\nDTEND:20240311T131000Z"]), Items
        => Are(&[("20240308T220000Z", "20240308T220000Z", "20240308T224000Z"), ("20240309T220000Z", "20240311T130000Z", "20240311T131000Z"), ("20240310T210000Z", "20240312T130000Z", "20240312T131000Z"), ("20240311T210000Z", "20240313T130000Z", "20240313T131000Z")]),
        "K reads March 9 17:00 and S, 13:00Z, March 11 09:00 EDT: 40 h of reading. March 10 17:00 EDT = 21:00Z gives March 12 09:00 = 13:00Z, and March 11 gives March 13 13:00Z.",
        "39 hours elapse from K to S, so March 12 and 13 would be at 12:00Z, 08:00 EDT.";
    "utc-start-zoned-end", Profile("Time bases"), [18],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000\nDTSTART:20240814T160000Z\nDTEND;TZID=Europe/Berlin:20240814T193000"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T070000Z", "20240813T074500Z"), ("20240814T070000Z", "20240814T160000Z", "20240814T173000Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "Each end is read in its own basis. 19:30 CEST is 17:30Z.", "`MixedTimeBases`, for the whole series.";
    "zoned-start-utc-end", Profile("Time bases"), [18],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000\nDTSTART;TZID=Europe/Berlin:20240814T180000\nDTEND:20240814T173000Z"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T070000Z", "20240813T074500Z"), ("20240814T070000Z", "20240814T160000Z", "20240814T173000Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "The same the other way round. 18:00 CEST is 16:00Z.", "`MixedTimeBases`, for the whole series.";
    "zoned-start-floating-end", Profile("Time bases"), [18],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000\nDTSTART;TZID=Europe/Berlin:20240814T180000\nDTEND:20240814T193000"]), Build
        => BuildFails(Fault::MixedTimeBases), "A floating time names no zone.", "Read in the zone of the series, 16:00Z to 17:30Z.";
    "range-with-a-utc-end", Profile("Time bases"), [18],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240814T090000\nDTSTART;TZID=Europe/Berlin:20240814T180000\nDTEND:20240814T173000Z"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T070000Z", "20240813T074500Z"), ("20240814T070000Z", "20240814T160000Z", "20240814T173000Z"), ("20240815T070000Z", "20240815T160000Z", "20240815T173000Z")]),
        "The end gives 90 minutes, which hold for August 15 too.", "`MixedTimeBases`, for the whole series.";
    "range-without-a-length", Profile("The length under a range"), [12],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240814T090000\nDTSTART;TZID=Europe/Berlin:20240814T180000\nDURATION:PT0S"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240813T070000Z", "20240813T070000Z", "20240813T074500Z"), ("20240814T070000Z", "20240814T160000Z", "20240814T160000Z"), ("20240815T070000Z", "20240815T160000Z", "20240815T160000Z")]),
        "The length of the range is zero and holds for August 15 too.", "With the length of the master, 45 minutes on August 15.";
    "range-that-starts-in-another-zone", Profile("Time bases"), [18],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240814T090000\nDTSTART;TZID=America/New_York:20240814T120000\nDURATION:PT1H"]), Build
        => BuildFails(Fault::MixedTimeBases), "The text does not say in which zone the later instances keep their clock.", "With a second zone, 16:00Z on August 14 and 15.";
    "start-in-another-zone", Profile("Time bases"), [18],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000\nDTSTART;TZID=America/New_York:20240814T120000\nDURATION:PT1H"]), Build
        => BuildFails(Fault::MissingZone), "A start can be in another zone than the master, but this interface is given Berlin only.", "`MixedTimeBases`, whatever zones are given.";
    "end-in-another-zone", Profile("Time bases"), [18],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000\nDTSTART;TZID=Europe/Berlin:20240814T180000\nDTEND;TZID=America/New_York:20240814T133000"]), Build
        => BuildFails(Fault::MissingZone), "The same for an end.", "`MixedTimeBases`, whatever zones are given.";
    "key-in-another-zone", Profile("Time bases"), [18],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=America/New_York:20240814T030000\nSTATUS:CANCELLED"]), Build
        => BuildFails(Fault::MixedTimeBases), "03:00 EDT is the instant of the instance, but the TZID differs.", "With a second zone, August 14 is cancelled.";
    "key-in-a-zone-of-another-name", Profile("Time bases"), [18],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Arctic/Longyearbyen:20240814T090000\nSTATUS:CANCELLED"]), Build
        => BuildFails(Fault::MixedTimeBases), "Longyearbyen is a link to Berlin with the same offsets, but the TZID text differs.", "With zones compared by their rules, August 14 is cancelled.";
    "floating-key-on-a-zoned-master", Profile("Time bases"), [18],
        berlin(AUGUST, &["RECURRENCE-ID:20240814T090000\nSTATUS:CANCELLED"]), Build
        => BuildFails(Fault::MixedTimeBases), "A floating key has another basis than a zoned master.", "Read in the zone, it cancels August 14.";
    "date-key-on-a-zoned-master", Profile("Time bases"), [18],
        berlin(AUGUST, &["RECURRENCE-ID;VALUE=DATE:20240814\nSTATUS:CANCELLED"]), Build
        => BuildFails(Fault::MixedTimeBases), "A DATE key has another basis than a zoned master.", "Matched by day, it cancels August 14.";
    "utc-key-on-a-floating-master", Profile("Time bases"), [18],
        berlin("DTSTART:20240812T090000\nDURATION:PT45M\nRRULE:FREQ=DAILY;COUNT=4", &["RECURRENCE-ID:20240814T070000Z\nSTATUS:CANCELLED"]), Build
        => BuildFails(Fault::MixedTimeBases), "Only a zoned master takes UTC values.", "As an instant, it cancels August 14.";
    "utc-start-on-a-date-master", Profile("Time bases"), [18],
        berlin(ALL_DAY, &["RECURRENCE-ID;VALUE=DATE:20240812\nDTSTART:20240813T220000Z"]), Build
        => BuildFails(Fault::MixedTimeBases), "Only a zoned master takes UTC values.", "The same.";
    "timed-start-on-a-date-master", Profile("Time bases"), [18],
        berlin(ALL_DAY, &["RECURRENCE-ID;VALUE=DATE:20240812\nDTSTART:20240814T090000\nDURATION:PT1H"]), Build
        => BuildFails(Fault::MixedTimeBases), "An all-day instance cannot become a timed one.", "The same.";
    "zoned-key-on-a-utc-master", Profile("Time bases"), [18],
        utc(FEBRUARY, &["RECURRENCE-ID;TZID=Europe/Berlin:20240212T150000\nSTATUS:CANCELLED"]), Build
        => BuildFails(Fault::MixedTimeBases), "15:00 CET is 14:00Z, but a series in UTC has no zone.", "As an instant, it cancels February 12.";
    "no-master-utc-and-a-zone", Profile("Time bases"), [7, 18],
        alone(&["RECURRENCE-ID:20240330T140000Z\nDURATION:P1D", "RECURRENCE-ID;TZID=Europe/Berlin:20240405T100000"], B), Items
        => Are(&[("20240330T140000Z", "20240330T140000Z", "20240331T130000Z"), ("20240405T080000Z", "20240405T080000Z", "20240405T080000Z")]),
        "The basis of the series is Berlin. 14:00Z is 15:00 CET, and one day later 15:00 CEST is 13:00Z.", "With a zone for each override the first is in UTC and ends at 14:00Z.";
    "no-master-zone-from-a-start", Profile("Time bases"), [7, 18],
        alone(&["RECURRENCE-ID:20240330T140000Z\nDURATION:P1D", "RECURRENCE-ID:20240405T080000Z\nDTSTART;TZID=Europe/Berlin:20240405T120000"], B), Items
        => Are(&[("20240330T140000Z", "20240330T140000Z", "20240331T130000Z"), ("20240405T080000Z", "20240405T100000Z", "20240405T100000Z")]),
        "Both keys are in UTC. The DTSTART of the second gives the zone, and the day of the first counts in it.", "With a zone for each override the first ends at March 31 14:00Z.";
    "no-master-utc-only", Profile("Time bases"), [7, 18],
        alone(&["RECURRENCE-ID:20240330T140000Z\nDURATION:P1D"], "UTC"), Items
        => Are(&[("20240330T140000Z", "20240330T140000Z", "20240331T140000Z")]),
        "The series is in UTC, where a day is 86,400 seconds.", "`Invalid`, for the missing master.";
    "no-master-two-zones", Profile("Time bases"), [7, 18],
        alone(&["RECURRENCE-ID;TZID=Europe/Berlin:20240405T100000", "RECURRENCE-ID;TZID=America/New_York:20240406T100000"], B), Build
        => BuildFails(Fault::MixedTimeBases), "Two zones among the keys.", "With a zone for each override both stand.";
    "no-master-another-zone", Profile("Building a series"), [7],
        alone(&["RECURRENCE-ID;TZID=America/New_York:20240405T100000"], B), Build
        => BuildFails(Fault::MissingZone), "The first value with a TZID stands for the master, and New York is not the given zone.", "`Unsupported` for a mixture, or `Invalid` for the missing master.";
    "no-master-first-key-in-another-zone", Profile("Building a series"), [7],
        alone(&["RECURRENCE-ID;TZID=America/New_York:20240405T100000", "RECURRENCE-ID;TZID=Europe/Berlin:20240406T100000"], B), Build
        => BuildFails(Fault::MissingZone), "The keys of no-master-two-zones in the other order. The first is already at fault.", "If two zones are always a mixture, `Unsupported`.";
    "no-master-key-before-start", Profile("Building a series"), [7],
        alone(&["RECURRENCE-ID;RANGE=THISANDFUTURE:20240405T080000Z\nDTSTART;TZID=America/New_York:20240405T100000", "RECURRENCE-ID;TZID=Europe/Berlin:20240406T100000"], B), Build
        => BuildFails(Fault::MixedTimeBases), "Every key is read in step 3, so the first value with a TZID is the key in Berlin. The DTSTART of the range is compared with it in step 5, and a range starts in UTC or in the zone of the series.", "If the DTSTART is read before the second key, New York stands for the zone of the series, and `MissingZone`.";
    "no-master-utc-and-zoned-dates", Profile("Time bases"), [7, 18],
        alone(&["RECURRENCE-ID:20240405T080000Z\nDTSTART:20240405T090000Z\nDTEND;TZID=Europe/Berlin:20240405T113000"], B), Items
        => Are(&[("20240405T080000Z", "20240405T090000Z", "20240405T093000Z")]),
        "The first TZID is that of DTEND, so the series is in Berlin. 11:30 CEST is 09:30Z.", "`MixedTimeBases`.";
    "no-master-no-overrides", Profile("Time bases"), [7],
        alone(&[], B), Next("20240101T000000Z")
        => KnownEmpty, "A series without a master and overrides has no items.", "`Invalid`.";
    "no-master-no-overrides-unmatched", Profile("Time bases"), [7],
        alone(&[], B), Unmatched
        => Keys(&[]), "There is no key.", "`Invalid`.";
    "no-master-no-overrides-in-a-set", Profile("Time bases"), [7],
        alone(&[], B), InSet { included: true, others: &[Member { included: true, text: "DTSTART:20240814T070000Z\nDURATION:PT4H" }], from: "20240814T000000Z", to: "20240815T000000Z", page: 10, cursor: None }
        => Page(&[("20240814T070000Z", "20240814T070000Z", "20240814T110000Z")], None), "It adds nothing to the other member.", "`Invalid`.";
    "no-master-utc-and-floating", Profile("Time bases"), [7, 18],
        alone(&["RECURRENCE-ID:20240405T080000Z", "RECURRENCE-ID:20240406T100000"], B), Build
        => BuildFails(Fault::MixedTimeBases), "UTC goes with one zone and with nothing else.", "With a basis for each override both stand.";
    "no-master-cancelled-key-counts", Profile("Time bases"), [7, 18],
        alone(&["RECURRENCE-ID;TZID=Europe/Berlin:20240405T100000", "RECURRENCE-ID;TZID=America/New_York:20240406T100000\nSTATUS:CANCELLED"], B), Build
        => BuildFails(Fault::MixedTimeBases), "Every key gives a basis, also that of a cancelled override.", "With a zone for each override the first one stands.";
    "no-master-cancelled-start-does-not-count", Profile("Time bases"), [7, 14],
        alone(&["RECURRENCE-ID;TZID=Europe/Berlin:20240405T100000", "RECURRENCE-ID;TZID=Europe/Berlin:20240406T100000\nDTSTART;TZID=America/New_York:20240406T100000\nSTATUS:CANCELLED"], B), Items
        => Are(&[("20240405T080000Z", "20240405T080000Z", "20240405T080000Z")]),
        "The DTSTART of a cancelled override is not read. 10:00 CEST is 08:00Z.", "`Invalid`, for the missing master.";

    // The order of building.
    "master-fault-first", Profile("Building a series"), [],
        utc("DTSTART:20240205T140000Z\nRRULE:FREQ=WEEKLY;BYDAY=TU;COUNT=4", &["RECURRENCE-ID;RANGE=THISANDNEXT:20240212T140000Z"]), Build
        => BuildFails(Fault::Unsynchronized), "Step 1 before step 3. February 5 is a Monday and no instance of the rule.", "";
    "master-fault-before-the-limit", Profile("Building a series"), [],
        Series { master: plan("DTSTART:20240205T140000Z\nRRULE:FREQ=WEEKLY;BYDAY=TU;COUNT=4"), overrides: Generated { count: 65_537, first: "20240101T000000Z", step: 60, rest: "", last: "" }, zone: "UTC", policy: DEFAULT }, Build
        => BuildFails(Fault::Unsynchronized), "Step 1 before step 2.", "";
    "as-many-overrides-as-allowed", Profile("Building a series"), [7],
        Series { master: None, overrides: Generated { count: 65_536, first: "20240101T000000Z", step: 60, rest: "DURATION:PT1M", last: "" }, zone: "UTC", policy: DEFAULT }, Overlap("20240215T121400Z", "20240216T000000Z", 10, None)
        => Page(&[("20240215T121400Z", "20240215T121400Z", "20240215T121500Z"), ("20240215T121500Z", "20240215T121500Z", "20240215T121600Z")], None),
        "One override each minute. The last is 65,535 minutes = 45 days 12 h 15 min after January 1. The one of 12:13 ends when the window begins.", "`Invalid`.";
    "one-override-too-many", Profile("Building a series"), [],
        Series { master: plan(FEBRUARY), overrides: Generated { count: 65_537, first: "20240101T000000Z", step: 60, rest: "", last: "" }, zone: "UTC", policy: DEFAULT }, Build
        => BuildFails(Fault::InputLimit), "One over 65,536.", "Without a limit the series is built.";
    "limit-counts-equal-keys", Profile("Building a series"), [9],
        Series { master: plan(FEBRUARY), overrides: Generated { count: 65_537, first: "20240212T140000Z", step: 0, rest: "", last: "" }, zone: "UTC", policy: DEFAULT }, Build
        => BuildFails(Fault::InputLimit), "All that were given count, although step 4 would keep one.", "Without a limit the series is built.";
    "limit-before-each-override", Profile("Building a series"), [],
        Series { master: plan(FEBRUARY), overrides: Generated { count: 65_537, first: "20240101T000000Z", step: 60, rest: "RRULE:FREQ=DAILY", last: "" }, zone: "UTC", policy: DEFAULT }, Build
        => BuildFails(Fault::InputLimit), "Step 2 before step 3.", "";
    "range-value-before-property", Profile("Building a series"), [],
        utc(FEBRUARY, &["RECURRENCE-ID;RANGE=THISANDNEXT:20240212T140000Z\nRRULE:FREQ=DAILY"]), Build
        => BuildFails(Fault::InvalidParameter), "In step 3 a bad RANGE comes before a property that an override cannot have.", "";
    "range-value-before-basis", Profile("Building a series"), [],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDNEXT:20240814T090000"]), Build
        => BuildFails(Fault::InvalidParameter), "The key is floating too, which is checked later in step 3.", "";
    "property-before-label", Profile("Building a series"), [],
        berlin_by(GAP_ERROR, NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T024000\nRDATE;TZID=Europe/Berlin:20240401T130000"]), Build
        => BuildFails(Fault::UnsupportedProperty), "RDATE comes before the missing label of the key.", "";
    "property-before-basis", Profile("Building a series"), [],
        berlin(AUGUST, &["RECURRENCE-ID:20240814T090000\nRRULE:FREQ=DAILY"]), Build
        => BuildFails(Fault::UnsupportedProperty), "RRULE comes before the other basis of the floating key.", "";
    "malformed-key-before-start", Profile("Building a series"), [],
        berlin(AUGUST, &["DTSTART;TZID=America/New_York:20240813T100000\nRECURRENCE-ID;TZID=Europe/Berlin:20240813T09"]), Build
        => BuildFails(Fault::Invalid), "The grammar of the key belongs to step 3, the basis of DTSTART to step 5.", "In the order of the lines, `Unsupported` from DTSTART.";
    "start-basis-before-duration-value", Profile("Building a series"), [],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDURATION:P\nDTSTART:20240813T100000"]), Build
        => BuildFails(Fault::MixedTimeBases), "The faults of DTSTART come before those of DURATION, whatever the order of the lines.", "With all faults of grammar first, `Invalid`.";
    "basis-before-repetition", Profile("Building a series"), [],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART:20240813T100000\nDTSTART:20240813T100000"]), Build
        => BuildFails(Fault::MixedTimeBases), "For one property the basis comes before a second occurrence.", "With all other faults first, `Invalid` for the repetition.";
    "repeated-start", Profile("Building a series"), [],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T100000\nDTSTART;TZID=Europe/Berlin:20240813T100000"]), Build
        => BuildFails(Fault::Invalid), "A second DTSTART is a fault although the two agree.", "";
    "forbidden-parameter", Profile("Building a series"), [],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDURATION;LANGUAGE=de:PT1H"]), Build
        => BuildFails(Fault::UnsupportedParameter), "DURATION carries no parameter.", "";
    "duration-value-before-label", Profile("Building a series"), [],
        berlin_by(GAP_ERROR, NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T120000\nDTSTART;TZID=Europe/Berlin:20240331T024000\nDURATION:P"]), Build
        => BuildFails(Fault::Invalid), "A DURATION without a number is a fault of its value and comes before the missing label of DTSTART.", "Reported with the length at the end of step 5, `MissingTime` comes first.";
    "negative-sequence", Profile("Building a series"), [9],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED\nSEQUENCE:-2"]), Build
        => BuildFails(Fault::Invalid), "Step 3 reads SEQUENCE, also of a cancelled override, and a negative one is a fault.", "Compared as integers, the series is built without August 13.";
    "sequence-twice-with-one-value", Profile("Two overrides with one key"), [9],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED\nSEQUENCE:2\nSEQUENCE:2", "RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSEQUENCE:1"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "The SEQUENCE is 2, which is greater than 1, so the cancelled one counts.", "`Invalid`, for the repetition.";
    "sequence-with-two-values-alone", Profile("Two overrides with one key"), [9],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED\nSEQUENCE:1\nSEQUENCE:2"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "The SEQUENCE is not known, and no other override has the key.", "`Invalid`, for the repetition.";
    "sequence-with-two-values-that-decides", Profile("Two overrides with one key"), [9],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED\nSEQUENCE:1\nSEQUENCE:3", "RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSEQUENCE:2"]), Build
        => BuildFails(Fault::Invalid), "With 1 the second override counts and with 3 the first.", "With the greater value, August 13 is cancelled.";
    "empty-dtstamp-alone", Profile("Two overrides with one key"), [9],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED\nDTSTAMP:"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "Nothing is compared with it.", "`Invalid`, for the empty value.";
    "empty-dtstamp-after-a-sequence-that-decides", Profile("Two overrides with one key"), [9],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED\nSEQUENCE:2\nDTSTAMP:", "RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSEQUENCE:1\nDTSTAMP:20240801T000000Z"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "SEQUENCE decides, and DTSTAMP is not compared.", "`Invalid`, for the empty value.";
    "empty-dtstamp-that-decides", Profile("Two overrides with one key"), [9],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED\nDTSTAMP:", "RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTAMP:20240801T000000Z"]), Build
        => BuildFails(Fault::ExpectedUtc), "The two have no SEQUENCE, so DTSTAMP decides, and one is not known.", "Read as missing, it is the least, and August 13 stands.";
    "status-twice-with-one-value", Profile("Building a series"), [14],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED\nSTATUS:cancelled"]), Items
        => Are(&[("20240812T070000Z", "20240812T070000Z", "20240812T074500Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "The two values are one.", "`Invalid`, for the repetition.";
    "status-twice-with-two-values", Profile("Building a series"), [14],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED\nSTATUS:CONFIRMED"]), Build
        => BuildFails(Fault::Invalid), "One says that August 13 is off and the other that it is on.", "With the first, August 13 is cancelled.";
    "rule-that-ends-before-the-start", Profile("Building a series"), [5],
        utc("DTSTART:20240205T140000Z\nDURATION:PT90M\nRRULE:FREQ=WEEKLY;UNTIL=20240204T000000Z\nRDATE:20240212T140000Z,20240219T140000Z", &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nDURATION:PT1H", "RECURRENCE-ID:20240205T140000Z\nDTSTART:20240205T170000Z\nDURATION:PT1H"]), Items
        => Are(&[("20240205T140000Z", "20240205T170000Z", "20240205T180000Z"), ("20240212T140000Z", "20240212T160000Z", "20240212T170000Z"), ("20240219T140000Z", "20240219T140000Z", "20240219T153000Z")]),
        "The rule gives nothing, not even February 5. The dates stand, and so do both overrides, one of them for no instance.", "Without the override of no instance, February 12 and 19.";
    "malformed-dtstamp-of-a-dropped-override", Profile("Building a series"), [9],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTAMP:20240801Z", "RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSEQUENCE:4"]), Build
        => BuildFails(Fault::Invalid), "A date with a Z is no date-time. Step 3 reads it before step 4 drops the override.", "Checked in step 5, the dropped override has no fault and the series is built.";
    "key-basis-before-key-label", Profile("Building a series"), [],
        berlin_by(GAP_ERROR, NOON_MARCH, &["RECURRENCE-ID:20240331T024000"]), Build
        => BuildFails(Fault::MixedTimeBases), "The floating key has another basis, which is checked before its label.", "";
    "step-3-goes-by-override", Profile("Building a series"), [],
        berlin_by(GAP_ERROR, NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T024000", "RECURRENCE-ID;RANGE=THISANDNEXT;TZID=Europe/Berlin:20240401T120000"]), Build
        => BuildFails(Fault::MissingTime), "The first override passes through all of step 3 before the second.", "";
    "step-3-before-step-5", Profile("Building a series"), [],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=America/New_York:20240813T090000", "RECURRENCE-ID;RANGE=THISANDNEXT;TZID=Europe/Berlin:20240814T090000"]), Build
        => BuildFails(Fault::InvalidParameter), "The basis of DTSTART in the first override belongs to step 5.", "";
    "step-5-goes-by-override", Profile("Building a series"), [],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000\nDTEND;TZID=Europe/Berlin:20240814T080000", "RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=America/New_York:20240813T090000"]), Build
        => BuildFails(Fault::Invalid), "The first given is the one of August 14, whose end is before its start.", "";
    "dropped-dates-are-not-read", Profile("Building a series"), [9],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=America/New_York:20240813T090000\nDTEND;TZID=Europe/Berlin:20240813T010000\nDURATION:PT1H", "RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T100000\nDURATION:PT5M\nSEQUENCE:1"]), Overlap("20240813T000000Z", "20240814T000000Z", 10, None)
        => Page(&[("20240813T070000Z", "20240813T080000Z", "20240813T080500Z")], None),
        "The first is dropped in step 4, before its faults would be found.", "`Invalid`.";
    "cancelled-dates-are-not-read", Profile("Building a series"), [14],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=America/New_York:20240813T090000\nDTEND;TZID=Europe/Berlin:20240813T010000\nDURATION:PT1H\nSTATUS:CANCELLED"]), Overlap("20240813T000000Z", "20240814T000000Z", 10, None)
        => Page(&[], None),
        "Neither the zone nor DTEND beside DURATION is reported.", "An item with a status.";
    "dropped-range-value-is-read", Profile("Building a series"), [9, 17],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDPRIOR;TZID=Europe/Berlin:20240813T090000\nSTATUS:CANCELLED", "RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nSEQUENCE:1"]), Build
        => BuildFails(Fault::UnsupportedParameter), "Step 3 reads every override, also a cancelled one that step 4 would drop.", "Ignoring it, the series is that of the master.";
    "basis-before-end-and-duration", Profile("Building a series"), [],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART:20240813T090000\nDTEND:20240813T100000\nDURATION:PT1H"]), Build
        => BuildFails(Fault::MixedTimeBases), "In step 5 the basis comes before DTEND together with DURATION.", "";
    "end-and-duration", Profile("Building a series"), [],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T100000\nDTEND;TZID=Europe/Berlin:20240813T110000\nDURATION:PT1H"]), Build
        => BuildFails(Fault::Invalid), "An event has one of them.", "";
    "end-and-duration-before-label", Profile("Building a series"), [],
        berlin_by(GAP_ERROR, NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T120000\nDTSTART;TZID=Europe/Berlin:20240331T024000\nDTEND;TZID=Europe/Berlin:20240331T110000\nDURATION:PT1H"]), Build
        => BuildFails(Fault::Invalid), "Both properties are found before the missing label of DTSTART.", "";
    "timed-duration-on-a-date", Profile("Building a series"), [],
        berlin(ALL_DAY, &["RECURRENCE-ID;VALUE=DATE:20240812\nDURATION:PT24H"]), Build
        => BuildFails(Fault::Invalid), "A DATE lasts days or weeks.", "";
    "timed-duration-before-label", Profile("Building a series"), [],
        series(plan("DTSTART;VALUE=DATE:20240305\nRRULE:FREQ=DAILY;COUNT=2"), &["RECURRENCE-ID;VALUE=DATE:20240306\nDTSTART;VALUE=DATE:20240310\nDURATION:PT5H"], HAVANA, GAP_ERROR), Build
        => BuildFails(Fault::Invalid), "The hours are found before the missing midnight of March 10.", "";
    "start-label-before-end-label", Profile("Building a series"), [],
        berlin_by(STRICT, NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T120000\nDTSTART;TZID=Europe/Berlin:20240331T024000\nDTEND;TZID=Europe/Berlin:20241027T024000"]), Build
        => BuildFails(Fault::MissingTime), "DTSTART is missing and DTEND is repeated.", "";
    "end-label-after-start-label", Profile("Building a series"), [],
        berlin_by(STRICT, NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T120000\nDTSTART;TZID=Europe/Berlin:20241027T024000\nDTEND;TZID=Europe/Berlin:20240331T024000"]), Build
        => BuildFails(Fault::RepeatedTime), "DTSTART is repeated, and DTEND is missing and earlier.", "";
    "label-before-order", Profile("Building a series"), [],
        berlin_by(GAP_ERROR, NOON_MARCH, &["RECURRENCE-ID;TZID=Europe/Berlin:20240331T120000\nDTSTART;TZID=Europe/Berlin:20240331T090000\nDTEND;TZID=Europe/Berlin:20240331T024000"]), Build
        => BuildFails(Fault::MissingTime), "The missing DTEND is found before it is compared with DTSTART.", "";
    "one-fault-fails-the-series", Profile("Building a series"), [],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240812T090000\nDTSTART;TZID=Europe/Berlin:20240812T100000\nDTEND;TZID=Europe/Berlin:20240812T103000", "RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T100000\nDTEND;TZID=Europe/Berlin:20240813T093000"]), Build
        => BuildFails(Fault::Invalid), "The second override ends before it starts.", "Leaving it out gives a series with August 13 at 07:00Z.";
    "cancelled-master-with-a-fault", Profile("Building a series"), [15],
        series(cancelled(AUGUST), &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T100000\nDTEND;TZID=Europe/Berlin:20240813T093000"], B, DEFAULT), Build
        => BuildFails(Fault::Invalid), "The status of the master changes no step.", "The same.";
];

/// The queries of the engine.
pub const QUERIES: &[Case] = cases![
    "three-items-at-one-start", Engine("The three rules"), [10],
        PILE, Items
        => Are(&[("20240813T070000Z", "20240813T070000Z", "20240813T074500Z"), ("20240812T070000Z", "20240814T070000Z", "20240814T090000Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z"), ("20240820T070000Z", "20240814T070000Z", "20240814T070000Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")]),
        "09:00 CEST is 07:00Z. The three items of August 14 are in the order of their keys, not in that of their ends or of the input.", "One item for each start leaves one on August 14.";
    "page-1-of-3", Engine("The three rules"), [10],
        PILE, Overlap("20240814T000000Z", "20240815T000000Z", 1, None)
        => Page(&[("20240812T070000Z", "20240814T070000Z", "20240814T090000Z")], Some(("20240814T070000Z", "20240812T070000Z"))),
        "The least key comes first, and two more items follow.", "With one item for each start there is no further page.";
    "page-2-of-3", Engine("The three rules"), [10],
        PILE, Overlap("20240814T000000Z", "20240815T000000Z", 1, Some(("20240814T070000Z", "20240812T070000Z")))
        => Page(&[("20240814T070000Z", "20240814T070000Z", "20240814T074500Z")], Some(("20240814T070000Z", "20240814T070000Z"))),
        "The next key at the same start.", "A cursor that is only the start skips this item or repeats the first.";
    "page-3-of-3", Engine("The three rules"), [10],
        PILE, Overlap("20240814T000000Z", "20240815T000000Z", 1, Some(("20240814T070000Z", "20240814T070000Z")))
        => Page(&[("20240820T070000Z", "20240814T070000Z", "20240814T070000Z")], None),
        "The greatest key at that start. The next item, August 15, is outside.", "A cursor that is only the start skips this item.";
    "page-ends-between-equal-starts", Engine("The three rules"), [10],
        PILE, Overlap("20240813T000000Z", "20240816T000000Z", 3, None)
        => Page(&[("20240813T070000Z", "20240813T070000Z", "20240813T074500Z"), ("20240812T070000Z", "20240814T070000Z", "20240814T090000Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z")], Some(("20240814T070000Z", "20240814T070000Z"))),
        "Two items are left: that of August 20 at the same start, and August 15.", "With one item for each start, August 13, 14 and 15 and no `more`.";
    "after-a-page-between-equal-starts", Engine("The three rules"), [10],
        PILE, Overlap("20240813T000000Z", "20240816T000000Z", 3, Some(("20240814T070000Z", "20240814T070000Z")))
        => Page(&[("20240820T070000Z", "20240814T070000Z", "20240814T070000Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")], None),
        "Strictly after the pair.", "A cursor that is only the start skips the first of the two.";
    "in-a-set-one-for-each-start", Engine("The three rules"), [10],
        PILE, InSet { included: true, others: &[], from: "20240813T000000Z", to: "20240816T000000Z", page: 10, cursor: None }
        => Page(&[("20240813T070000Z", "20240813T070000Z", "20240813T074500Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T090000Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")], None),
        "At August 14 07:00Z the latest of the ends 09:00Z, 07:45Z and 07:00Z counts.", "With the keys kept the set has five items.";
    "in-a-set-page", Engine("The three rules"), [10],
        PILE, InSet { included: true, others: &[], from: "20240813T000000Z", to: "20240816T000000Z", page: 1, cursor: Some(("20240813T070000Z", "20240813T070000Z")) }
        => Page(&[("20240814T070000Z", "20240814T070000Z", "20240814T090000Z")], Some(("20240814T070000Z", "20240814T070000Z"))),
        "One occurrence at that start. Its key in the set is the start.", "With the keys kept, the page holds one of three items at that start.";
    "in-a-set-with-another-member", Engine("The three rules"), [10],
        PILE, InSet { included: true, others: &[Member { included: true, text: "DTSTART:20240814T070000Z\nDURATION:PT4H" }], from: "20240814T073000Z", to: "20240815T000000Z", page: 10, cursor: None }
        => Page(&[("20240814T070000Z", "20240814T070000Z", "20240814T110000Z")], None),
        "The other member ends at 11:00Z, later than the 09:00Z of the series.", "With the keys kept, three items: this one and those of August 12 and 14.";
    "in-a-set-excluded-start", Engine("The three rules"), [10],
        PILE, InSet { included: true, others: &[Member { included: false, text: "DTSTART:20240814T070000Z" }], from: "20240813T000000Z", to: "20240816T000000Z", page: 10, cursor: None }
        => Page(&[("20240813T070000Z", "20240813T070000Z", "20240813T074500Z"), ("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")], None),
        "An exclusion removes an occurrence by its start, and the three items are one occurrence.", "The same.";
    "excluded-from-a-set", Engine("The three rules"), [10],
        PILE, InSet { included: false, others: &[Member { included: true, text: "DTSTART:20240812T070000Z\nDURATION:PT15M\nRRULE:FREQ=DAILY;COUNT=5" }], from: "20240812T000000Z", to: "20240817T000000Z", page: 10, cursor: None }
        => Page(&[("20240812T070000Z", "20240812T070000Z", "20240812T071500Z"), ("20240816T070000Z", "20240816T070000Z", "20240816T071500Z")], None),
        "The starts of the series are August 13, 14 and 15 at 07:00Z. August 12 07:00Z is only a key.", "The same.";
    "set-cursor-with-another-key", Engine("The three rules"), [10],
        PILE, InSet { included: true, others: &[], from: "20240813T000000Z", to: "20240816T000000Z", page: 1, cursor: Some(("20240814T070000Z", "20240812T070000Z")) }
        => Fails(Fault::Cursor),
        "For a set the two values of a cursor are equal.", "With the keys kept, the cursor is valid.";

    // Starts.
    "starts-each-once", Engine("Queries for starts"), [10],
        PILE, Starts("20240812T000000Z", "20240816T000000Z", 10, None)
        => StartsAre(&["20240813T070000Z", "20240814T070000Z", "20240815T070000Z"], None),
        "Three items share August 14 07:00Z, which is returned once. August 12 moved away.", "August 14 07:00Z three times.";
    "starts-page", Engine("Queries for starts"), [10],
        PILE, Starts("20240812T000000Z", "20240816T000000Z", 2, None)
        => StartsAre(&["20240813T070000Z", "20240814T070000Z"], Some("20240814T070000Z")),
        "August 15 is left.", "With starts repeated, the second page would begin at August 14 07:00Z again.";
    "starts-resumed", Engine("Queries for starts"), [10],
        PILE, Starts("20240812T000000Z", "20240816T000000Z", 2, Some("20240814T070000Z"))
        => StartsAre(&["20240815T070000Z"], None),
        "The cursor is an instant, and the next start is later.", "The same.";
    "matches-the-last-second", Engine("Errors on a series"), [],
        utc(LAST_DAYS, &["RECURRENCE-ID:99991229T220000Z\nDTSTART:99991231T235959Z"]), Matches("99991231T235959Z")
        => Is(true), "The item starts in the last supported second, and the window of the query ends with the domain.", "`Invalid`, because one second later is no supported instant.";
    "matches-an-original-start", Engine("Queries for starts"), [1],
        PILE, Matches("20240812T070000Z") => Is(false), "The instance moved to August 14.", "";
    "matches-a-shared-start", Engine("Queries for starts"), [10],
        PILE, Matches("20240814T070000Z") => Is(true), "Three items start there.", "The same.";
    "next-passes-equal-starts", Engine("Queries for starts"), [10],
        PILE, Next("20240814T070000Z") => Found("20240815T070000Z"), "`next` is strict in the start.", "August 14 07:00Z again.";
    "next-finds-a-moved-start", Engine("Queries for starts"), [1],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240812T090000\nDTSTART;TZID=Europe/Berlin:20240818T090000\nDURATION:PT1H"]), Next("20240815T070000Z")
        => Found("20240818T070000Z"), "The key is before the cursor and the start after it.", "";
    "known-empty-master", Engine("Queries for starts"), [14],
        utc("DTSTART:20240205T140000Z\nEXDATE:20240205T140000Z", &["RECURRENCE-ID:20240206T140000Z\nSTATUS:CANCELLED"]), Next("20240101T000000Z")
        => KnownEmpty, "The master has no RRULE and no date left, and no override that is not cancelled is left.", "An item with a status, at February 6 14:00Z.";
    "override-on-an-empty-master", Engine("Queries for starts"), [5, 8],
        utc("DTSTART:20240205T140000Z\nEXDATE:20240205T140000Z", &["RECURRENCE-ID:20240205T140000Z\nDTSTART:20240205T150000Z"]), Next("20240205T150000Z")
        => Exhausted, "The override stands at 15:00Z, so the series is not empty. Nothing is later.", "If the EXDATE removed the override, `KnownEmpty`.";
    "only-start-cancelled", Engine("Queries for starts"), [14],
        utc("DTSTART:20240205T140000Z", &["RECURRENCE-ID:20240205T140000Z\nSTATUS:CANCELLED"]), Next("20240101T000000Z")
        => Exhausted, "The master alone is not `KnownEmpty`, and the overrides are not compared with it.", "`KnownEmpty`, after a comparison when the series is built.";
    "all-in-a-cancelled-range", Engine("Queries for starts"), [16],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240812T090000\nSTATUS:CANCELLED"]), Next("20240101T000000Z")
        => Exhausted, "No item is left, but the master has instances.", "`KnownEmpty`, after a comparison when the series is built.";
    "cancelled-master-known-empty", Engine("Queries for starts"), [15],
        series(cancelled(AUGUST), &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T141000"], B, DEFAULT), Next("20240101T000000Z")
        => KnownEmpty, "A cancelled master, whatever its overrides.", "If the override stood, August 13 12:10Z.";
    "no-master-all-cancelled", Engine("Queries for starts"), [7, 14],
        alone(&["RECURRENCE-ID:20240205T140000Z\nSTATUS:CANCELLED", "RECURRENCE-ID:20240206T140000Z\nSTATUS:CANCELLED"], "UTC"), Next("20240101T000000Z")
        => KnownEmpty, "The master is absent and no override that is not cancelled is left.", "`Invalid`, for the missing master.";
    "no-master-exhausted", Engine("Queries for starts"), [7],
        alone(&["RECURRENCE-ID:20240205T140000Z"], "UTC"), Next("20240205T140000Z")
        => Exhausted, "The only start is not after itself.", "`Invalid`, for the missing master.";

    // The overlap query.
    "in-progress-by-length", Engine("The overlap query on a series"), [10],
        PILE, Overlap("20240814T071000Z", "20240814T072000Z", 10, None)
        => Page(&[("20240812T070000Z", "20240814T070000Z", "20240814T090000Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z")], None),
        "The item of zero length is not in progress at 07:10Z. The others end at 09:00Z and 07:45Z.", "One item for each start loses the instance of August 14.";
    "ends-when-the-window-begins", Engine("The overlap query on a series"), [],
        PILE, Overlap("20240814T074500Z", "20240814T080000Z", 10, None)
        => Page(&[("20240812T070000Z", "20240814T070000Z", "20240814T090000Z")], None),
        "The instance of August 14 ends at 07:45Z.", "";
    "cursor-that-is-no-item", Engine("The overlap query on a series"), [],
        PILE, Overlap("20240814T000000Z", "20240815T000000Z", 10, Some(("20240814T070000Z", "20240813T123400Z")))
        => Page(&[("20240814T070000Z", "20240814T070000Z", "20240814T074500Z"), ("20240820T070000Z", "20240814T070000Z", "20240814T070000Z")], None),
        "At the start of the cursor the keys after August 13 12:34Z are left: August 14 and 20.", "A pair that is no item is refused.";
    "cursor-key-after-every-key", Engine("The overlap query on a series"), [],
        PILE, Overlap("20240814T000000Z", "20240816T000000Z", 10, Some(("20240814T070000Z", "20310101T000000Z")))
        => Page(&[("20240815T070000Z", "20240815T070000Z", "20240815T074500Z")], None),
        "No key at 07:00Z is later, so the next start follows.", "A pair that is no item is refused.";
    "cursor-before-the-window", Engine("The overlap query on a series"), [],
        PILE, Overlap("20240814T071000Z", "20240814T072000Z", 10, Some(("20240801T000000Z", "20240901T000000Z")))
        => Page(&[("20240812T070000Z", "20240814T070000Z", "20240814T090000Z"), ("20240814T070000Z", "20240814T070000Z", "20240814T074500Z")], None),
        "Both starts are after August 1, whatever the key of the cursor.", "A pair that is no item is refused.";
    "cursor-in-front-of-the-window", Engine("The overlap query on a series"), [],
        PILE, Overlap("20240814T071000Z", "20240814T072000Z", 10, Some(("20240814T070000Z", "20240812T070000Z")))
        => Page(&[("20240814T070000Z", "20240814T070000Z", "20240814T074500Z")], None),
        "The start of the cursor is before the window, and another item in progress starts there.", "";
    "cursor-at-the-end-of-the-window", Engine("The overlap query on a series"), [],
        PILE, Overlap("20240814T000000Z", "20240815T000000Z", 10, Some(("20240815T000000Z", "20240812T070000Z")))
        => Fails(Fault::Cursor), "The start of a cursor is before the end of the window.", "";
    "cursor-checked-first", Engine("The overlap query on a series"), [],
        PILE, Overlap("20240815T000000Z", "20240814T000000Z", 0, Some(("20240814T000000Z", "20240814T000000Z")))
        => Fails(Fault::Cursor), "The cursor is checked before the reversed window and the page of zero.", "";
    "page-of-zero", Engine("The overlap query on a series"), [],
        PILE, Overlap("20240814T000000Z", "20240815T000000Z", 0, None)
        => Fails(Fault::RangeOrPageSize), "A page has at least one item.", "";
    "reversed-window", Engine("The overlap query on a series"), [],
        PILE, Overlap("20240815T000000Z", "20240814T000000Z", 65_537, None)
        => Fails(Fault::RangeOrPageSize), "The window is checked before the item bound.", "";
    "page-too-large", Engine("The overlap query on a series"), [],
        PILE, Overlap("20240814T000000Z", "20240815T000000Z", 65_537, None)
        => Fails(Fault::InputLimit), "At most 65,536 items.", "";
    "empty-window", Engine("The overlap query on a series"), [],
        PILE, Overlap("20240814T070000Z", "20240814T070000Z", 10, None)
        => Page(&[], None), "Nothing intersects an empty window, not even at a start.", "";
    "page-out-of-the-order-of-keys", Engine("The overlap query on a series"), [10, 11],
        berlin_by(BOTH, "DTSTART;TZID=Europe/Berlin:20241026T021000\nDURATION:PT5M\nRDATE;TZID=Europe/Berlin:20241027T021000,20241027T025000", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241026T021000\nDTSTART;TZID=Europe/Berlin:20241027T051000\nDURATION:PT5M"]), Overlap("20241028T000000Z", "20241029T000000Z", 3, None)
        => Page(&[("20241027T001000Z", "20241028T041000Z", "20241028T041500Z"), ("20241027T011000Z", "20241028T041000Z", "20241028T041500Z"), ("20241027T005000Z", "20241028T045000Z", "20241028T045500Z")], Some(("20241028T045000Z", "20241027T005000Z"))),
        "Derived in starts-out-of-the-order-of-keys. The third item has a smaller key than the second.", "With 28 elapsed hours the third start is 05:10Z.";
    "resumed-out-of-the-order-of-keys", Engine("The overlap query on a series"), [10, 11],
        berlin_by(BOTH, "DTSTART;TZID=Europe/Berlin:20241026T021000\nDURATION:PT5M\nRDATE;TZID=Europe/Berlin:20241027T021000,20241027T025000", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241026T021000\nDTSTART;TZID=Europe/Berlin:20241027T051000\nDURATION:PT5M"]), Overlap("20241028T000000Z", "20241029T000000Z", 3, Some(("20241028T045000Z", "20241027T005000Z")))
        => Page(&[("20241027T015000Z", "20241028T045000Z", "20241028T045500Z")], None),
        "Of the keys after 00:50Z, that of 01:10Z starts at 04:10Z, before the cursor. Only 01:50Z is left.", "With 28 elapsed hours the keys 01:10Z and 01:50Z follow, at 05:10Z and 05:50Z.";

    // The search before the window.
    "moved-in-from-years-away", Engine("The search before the window"), [1],
        utc("DTSTART:20240101T060000Z\nDURATION:PT10M\nRRULE:FREQ=DAILY", &["RECURRENCE-ID:20310704T060000Z\nDTSTART:20240301T090000Z\nDURATION:PT10M"]), Overlap("20240301T080000Z", "20240301T100000Z", 10, None)
        => Page(&[("20310704T060000Z", "20240301T090000Z", "20240301T091000Z")], None),
        "Only the current time of an item counts. The key is seven years later.", "";
    "moved-out-to-years-away", Engine("The search before the window"), [1],
        utc("DTSTART:20240101T060000Z\nDURATION:PT10M\nRRULE:FREQ=DAILY", &["RECURRENCE-ID:20240301T060000Z\nDTSTART:20310704T090000Z\nDURATION:PT10M"]), Overlap("20240301T000000Z", "20240302T000000Z", 10, None)
        => Page(&[], None),
        "The only instance of March 1 moved.", "";
    "long-override-in-progress", Engine("The search before the window"), [],
        utc(FEBRUARY, &["RECURRENCE-ID:20240212T140000Z\nDTSTART:20240212T160000Z\nDURATION:P10D"]), Overlap("20240220T000000Z", "20240220T010000Z", 10, None)
        => Page(&[("20240212T140000Z", "20240212T160000Z", "20240222T160000Z")], None),
        "Ten days from February 12 16:00Z. The search with the master's 90 minutes would miss it.", "";
    "long-range-in-progress", Engine("The search before the window"), [12],
        utc(FEBRUARY, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z\nDTSTART:20240212T160000Z\nDURATION:P10D"]), Overlap("20240224T000000Z", "20240224T010000Z", 10, None)
        => Page(&[("20240219T140000Z", "20240219T160000Z", "20240229T160000Z")], None),
        "February 12 ended on February 22 16:00Z. February 19 + 10 days is February 29 16:00Z, as 2024 is a leap year.", "With the master's length the window is empty.";
    "range-a-year-away", Engine("The search before the window"), [11],
        utc(FEBRUARY, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z\nDTSTART:20250212T140000Z\nDURATION:PT90M"]), Overlap("20250219T143000Z", "20250219T150000Z", 10, None)
        => Page(&[("20240219T140000Z", "20250219T140000Z", "20250219T153000Z")], None),
        "From February 12, 2024 to February 12, 2025 are 366 days, and February 19 + 366 days is February 19, 2025.", "The same.";
    "range-a-year-away-original-time", Engine("The search before the window"), [11],
        utc(FEBRUARY, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z\nDTSTART:20250212T140000Z\nDURATION:PT90M"]), Overlap("20240212T000000Z", "20240301T000000Z", 10, None)
        => Page(&[], None),
        "The instances of February 12, 19 and 26 moved to 2025.", "The same.";
    "between-two-range-keys", Engine("The search before the window"), [13],
        utc(FEBRUARY, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z\nDTSTART:20240212T150000Z\nDURATION:PT1H", "RECURRENCE-ID;RANGE=THISANDFUTURE:20240219T140000Z\nDTSTART:20240219T170000Z\nDURATION:PT30M"]), Overlap("20240226T150000Z", "20240226T151000Z", 10, None)
        => Page(&[], None),
        "The first range covers the instances before February 19 14:00Z only. That of February 26 is under the second one and starts at 17:00Z.", "If shifts add up, 18:00Z, and the window is empty too. Without the key of the next range in the bound, the first range gives an item at 15:00Z.";
    "nominal-day-found-through-v", Engine("The search before the window"), [],
        berlin("DTSTART;TZID=Europe/Berlin:20241025T100000\nDURATION:P1D\nRRULE:FREQ=DAILY;COUNT=4", &["RECURRENCE-ID;TZID=Europe/Berlin:20241028T100000\nSTATUS:CANCELLED"]), Overlap("20241027T083000Z", "20241027T084000Z", 10, None)
        => Page(&[("20241026T080000Z", "20241026T080000Z", "20241027T090000Z")], None),
        "10:00 CEST on October 26 is 08:00Z, and 10:00 CET a day later is 09:00Z: 25 h. The window begins 24 h 30 min after the start, so a search from 08:30Z − 86,400 s + 1 s = October 26 08:30:01Z misses it. V moves the bound earlier. October 27 10:00 CET is after the window.", "";
    "nominal-day-of-a-range-found-through-v", Engine("The search before the window"), [12],
        berlin("DTSTART;TZID=Europe/Berlin:20241025T080000\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=4", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241025T080000\nDTSTART;TZID=Europe/Berlin:20241025T100000\nDURATION:P1D"]), Overlap("20241027T083000Z", "20241027T084000Z", 10, None)
        => Page(&[("20241026T060000Z", "20241026T080000Z", "20241027T090000Z")], None),
        "D is 2 h. October 26 08:00 CEST = 06:00Z moves to 10:00 CEST = 08:00Z and ends at 10:00 CET = 09:00Z. The next one starts at October 27 09:00Z.", "With the master's exact kind of length the item ends at October 27 08:00Z and the window is empty.";
    "shifted-start-found-through-w-before", Engine("The search before the window"), [11],
        berlin("DTSTART;TZID=Europe/Berlin:20241024T200000\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=5", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20241025T200000\nDTSTART;TZID=Europe/Berlin:20241026T100000\nDURATION:PT5M"]), Overlap("20241027T090000Z", "20241027T090500Z", 10, None)
        => Page(&[("20241026T180000Z", "20241027T090000Z", "20241027T090500Z")], None),
        "D is 14 h of reading. October 26 20:00 CEST = 18:00Z moves to October 27 10:00 CET = 09:00Z, 15 h later. 09:00Z − 14 h is 19:00Z, so the instance is found only an offset change earlier.", "With 14 elapsed hours the item starts at 08:00Z and the window is empty.";
    "shifted-start-found-through-w-after", Engine("The search before the window"), [11],
        berlin("DTSTART;TZID=Europe/Berlin:20240328T233000\nDURATION:PT25M\nRRULE:FREQ=DAILY;COUNT=5", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240329T233000\nDTSTART;TZID=Europe/Berlin:20240330T034500\nDURATION:PT25M"]), Overlap("20240331T014500Z", "20240331T015000Z", 10, None)
        => Page(&[("20240330T223000Z", "20240331T014500Z", "20240331T021000Z")], None),
        "Derived in berlin-march. The end of the window − 4 h 15 min is March 30 21:35Z, and the instance is at 22:30Z, so it is found only an offset change later.", "With 4 h 15 min elapsed the item starts at 02:45Z and the window is empty.";
    "end-out-of-range-is-built", Engine("The search before the window"), [],
        utc(LAST_DAYS, &["RECURRENCE-ID:99991229T220000Z\nDTSTART:99991231T223000Z\nDURATION:PT3H"]), Overlap("99991228T000000Z", "99991229T000000Z", 10, None)
        => Page(&[("99991228T220000Z", "99991228T220000Z", "99991228T230000Z")], None),
        "The override ends at 01:30Z in the year 10000. This window does not reach it.", "";
    "end-out-of-range-is-reported", Engine("The search before the window"), [],
        utc(LAST_DAYS, &["RECURRENCE-ID:99991229T220000Z\nDTSTART:99991231T223000Z\nDURATION:PT3H"]), Overlap("99991230T000000Z", "99991231T230000Z", 10, None)
        => Fails(Fault::OutOfRange), "The item of December 31 22:30Z is on the page and its end is after the last second.", "";
    "end-out-of-range-in-the-lookahead", Engine("The search before the window"), [],
        utc(LAST_DAYS, &["RECURRENCE-ID:99991229T220000Z\nDTSTART:99991231T223000Z\nDURATION:PT3H"]), Overlap("99991230T000000Z", "99991231T230000Z", 1, None)
        => Page(&[("99991230T220000Z", "99991230T220000Z", "99991230T230000Z")], Some(("99991230T220000Z", "99991230T220000Z"))),
        "The lookahead needs no reportable end.", "";
    "end-out-of-range-start", Engine("The search before the window"), [],
        utc(LAST_DAYS, &["RECURRENCE-ID:99991229T220000Z\nDTSTART:99991231T223000Z\nDURATION:PT3H"]), Next("99991230T220000Z")
        => Found("99991231T223000Z"), "A query for starts reports no end.", "";

    // Work. Without a master and ranges, only overrides are examined.
    "work-for-each-override", Engine("Work on a series"), [7],
        alone(&["RECURRENCE-ID:20240205T140000Z", "RECURRENCE-ID:20240206T140000Z", "RECURRENCE-ID:20240207T140000Z", "RECURRENCE-ID:20240208T140000Z"], "UTC"), Within(4, &Overlap("20240205T000000Z", "20240209T000000Z", 10, None))
        => Page(&[("20240205T140000Z", "20240205T140000Z", "20240205T140000Z"), ("20240206T140000Z", "20240206T140000Z", "20240206T140000Z"), ("20240207T140000Z", "20240207T140000Z", "20240207T140000Z"), ("20240208T140000Z", "20240208T140000Z", "20240208T140000Z")], None),
        "A query examines at most all four, one unit each, and there is no master to search.", "`Invalid`, for the missing master.";
    "too-little-work-for-the-overrides", Engine("Work on a series"), [7],
        alone(&["RECURRENCE-ID:20240205T140000Z", "RECURRENCE-ID:20240206T140000Z", "RECURRENCE-ID:20240207T140000Z", "RECURRENCE-ID:20240208T140000Z"], "UTC"), Within(3, &Overlap("20240205T000000Z", "20240209T000000Z", 10, None))
        => Fails(Fault::BudgetExceeded), "Four items cannot be returned without reading four overrides. There is no partial answer.", "If overrides are free, the page of four.";
    "every-range-is-examined", Engine("Work on a series"), [],
        alone(&["RECURRENCE-ID;RANGE=THISANDFUTURE:20240205T140000Z", "RECURRENCE-ID;RANGE=THISANDFUTURE:20240206T140000Z", "RECURRENCE-ID;RANGE=THISANDFUTURE:20240207T140000Z"], "UTC"), Within(2, &Overlap("20240801T000000Z", "20240802T000000Z", 10, None))
        => Fails(Fault::BudgetExceeded), "Nothing is near the window, but each of the three ranges is examined.", "If overrides are free, an empty page.";
    "work-for-each-range", Engine("Work on a series"), [],
        alone(&["RECURRENCE-ID;RANGE=THISANDFUTURE:20240205T140000Z", "RECURRENCE-ID;RANGE=THISANDFUTURE:20240206T140000Z", "RECURRENCE-ID;RANGE=THISANDFUTURE:20240207T140000Z"], "UTC"), Within(3, &Overlap("20240801T000000Z", "20240802T000000Z", 10, None))
        => Page(&[], None), "Three overrides, each read once, and no master.", "";
    "cancelled-master-costs-nothing", Engine("Work on a series"), [15],
        series(cancelled(FEBRUARY), &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240205T140000Z", "RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z", "RECURRENCE-ID;RANGE=THISANDFUTURE:20240219T140000Z"], "UTC", DEFAULT), Within(1, &Overlap("20240201T000000Z", "20240301T000000Z", 10, None))
        => Page(&[], None), "It answers without work, so the three ranges are not examined.", "If the overrides stood, their three items.";
    "work-of-the-master-and-a-range", Engine("Work on a series"), [],
        utc(FEBRUARY, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240212T140000Z\nDTSTART:20240212T150000Z\nDURATION:PT1H"]), Within(8, &Overlap("20240201T000000Z", "20240301T000000Z", 10, None))
        => Fails(Fault::BudgetExceeded),
        "At least nine units: one for each of the instances of February 5, 19 and 26 that the master returns, one for each of their ends, one for each of the two shifted starts and one for the range.", "If overrides and shifted starts are free, six units give the page of four.";
    "only-overrides-in-reach-are-examined", Engine("Work on a series"), [7],
        Series { master: None, overrides: Generated { count: 65_536, first: "20240101T000000Z", step: 3_600, rest: "DURATION:PT1M", last: "" }, zone: "UTC", policy: DEFAULT }, Within(35, &Overlap("20240211T160000Z", "20240211T160100Z", 10, None))
        => Page(&[("20240211T160000Z", "20240211T160000Z", "20240211T160100Z")], None),
        "One override each hour. E is 60 s, so those that start from 15:59Z to before 16:01Z are in reach: number 1,000, 41 days 16 h after January 1. k + 2 × 16 + 2 = 35.", "`Invalid`, for the missing master.";
    "a-long-override-puts-others-in-reach", Engine("Work on a series"), [7],
        Series { master: None, overrides: Generated { count: 65_536, first: "20240101T000000Z", step: 3_600, rest: "DURATION:PT1M", last: "RECURRENCE-ID:20240101T003000Z\nDURATION:P100D" }, zone: "UTC", policy: DEFAULT }, Within(2_435, &Overlap("20240719T000000Z", "20240719T000100Z", 10, None))
        => Page(&[("20240719T000000Z", "20240719T000000Z", "20240719T000100Z")], None),
        "July 19 is 200 days = 4,800 h after January 1. E is 100 days = 2,400 h, so numbers 2,400 to 4,800 are in reach, k = 2,401. 2,401 + 2 × 16 + 2 = 2,435. The long one ended on April 10. An index of intervals needs less, which is allowed.", "`Invalid`, for the missing master.";

    // DST errors.
    "missing-label-under-a-range", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &[TO_THREE_PM]), Overlap("20240331T120000Z", "20240331T140000Z", 10, None)
        => Fails(Fault::MissingTime),
        "D is 12 h 30 min. The window needs the instances from 12:00Z − 19 min 59 s − 12:30 − W = March 30 21:03:29Z to 14:00Z − 12:30 + W = 03:36:32Z. The label 02:30 of March 31 is missing there, between 00:30Z and 01:30Z.",
        "An empty page, as under Skip.";
    "later-window-under-a-range", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &[TO_THREE_PM]), Overlap("20240403T120000Z", "20240403T140000Z", 10, None)
        => Page(&[("20240403T003000Z", "20240403T130000Z", "20240403T132000Z")], None),
        "02:30 CEST + 12 h 30 min is 15:00 = 13:00Z. The instances searched begin on April 2 21:03:29Z, after the missing label.", "";
    "later-window-with-count", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, "DTSTART;TZID=Europe/Berlin:20240328T023000\nDURATION:PT20M\nRRULE:FREQ=DAILY;COUNT=10", &[TO_THREE_PM]), Overlap("20240403T120000Z", "20240403T140000Z", 10, None)
        => Fails(Fault::MissingTime), "A counted rule is counted from DTSTART, over March 31.", "";
    "page-before-the-missing-label", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &[TO_THREE_PM]), Overlap("20240329T000000Z", "20240402T000000Z", 1, None)
        => Page(&[("20240329T013000Z", "20240329T140000Z", "20240329T142000Z")], Some(("20240329T140000Z", "20240329T013000Z"))),
        "15:00 CET is 14:00Z. The lookahead is March 30 14:00Z, so the instances are needed up to but not including 14:00Z − 12:30 + W = March 30 03:36:32Z. The master before the range ends at the key of March 29.", "";
    "master-ends-at-the-first-range", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240330T023000\nSTATUS:CANCELLED"]), Overlap("20240329T000000Z", "20240403T000000Z", 10, None)
        => Page(&[("20240329T013000Z", "20240329T013000Z", "20240329T015000Z")], None),
        "The search of the master ends before the key of the cancelled range, March 30 01:30Z, and no source searches March 31.", "With the master searched to the end of the window, `MissingTime`.";
    "range-ends-at-the-next-range", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, "DTSTART;TZID=Europe/Berlin:20240330T001500\nRRULE:FREQ=DAILY;BYHOUR=0,2;BYMINUTE=15,45", &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240330T001500\nDTSTART;TZID=Europe/Berlin:20240330T002500", "RECURRENCE-ID;RANGE=THISANDFUTURE:20240331T000000Z\nSTATUS:CANCELLED"]), Next("20240330T234000Z")
        => Found("20240330T235500Z"),
        "D is 10 minutes. March 31 00:45 CET = March 30 23:45Z starts at 23:55Z. Its search would run through 23:45Z + W = 01:51:32Z, over the missing 02:15, whose first projection is 00:15Z. It ends at the key of the cancelled range, 00:00Z.", "Without the key of the next range, `MissingTime`.";
    "cursor-just-behind-the-missing-label", Engine("The search before the window"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &[TO_THREE_PM]), Next("20240331T160632Z")
        => Found("20240401T130000Z"),
        "The bound is the instant after the cursor, 16:06:33Z. Less D = 12:30:00 and W = 02:06:32 it is 01:30:01Z, after the last projection of the missing 02:30, 01:30:00Z.", "With the bound at the cursor itself the search begins at 01:30:00Z: `MissingTime`.";
    "cursor-just-before-it", Engine("The search before the window"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &[TO_THREE_PM]), Next("20240331T160631Z")
        => Fails(Fault::MissingTime),
        "One second earlier the search begins at 01:30:00Z, the last projection of the missing label.", "";
    "next-is-an-override-before-the-missing-label", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240330T023000\nDTSTART;TZID=Europe/Berlin:20240330T150000\nDURATION:PT20M"]), Next("20240329T013000Z")
        => Fails(Fault::MissingTime),
        "The answer would be the item of the range itself, March 30 14:00Z. It ends no other search. The first instance under the range from there on is April 1, at 13:00Z, and the search up to it meets March 31.", "With every search ended at the answer, March 30 14:00Z.";
    "next-is-an-override-under-skip", Engine("Errors on a series"), [],
        berlin_by(GAP_SKIP, HALF_PAST_TWO, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240330T023000\nDTSTART;TZID=Europe/Berlin:20240330T150000\nDURATION:PT20M"]), Next("20240329T013000Z")
        => Found("20240330T140000Z"), "The same without an error for the missing label.", "";
    "matches-an-override-before-the-missing-label", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240330T023000\nDTSTART;TZID=Europe/Berlin:20240330T150000\nDURATION:PT20M"]), Matches("20240330T140000Z")
        => Is(true), "The search under the range ends at 14:00:01Z − 12:30 + W = 03:36:33Z on March 30.", "";
    "set-stops-before-the-missing-label", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &[TO_THREE_PM]), InSet { included: true, others: &[Member { included: true, text: "DTSTART:20240330T150000Z" }], from: "20240330T000000Z", to: "20240402T000000Z", page: 1, cursor: None }
        => Fails(Fault::MissingTime),
        "The page is March 30 14:00Z and the lookahead 15:00Z, where the set stops. The next item of the series from there on is April 1 13:00Z, and the search up to it meets March 31.", "With the search of the member ended where the set stops, March 30 14:00Z and `more`.";
    "lookahead-behind-the-missing-label", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &[TO_THREE_PM]), Overlap("20240329T000000Z", "20240402T000000Z", 1, Some(("20240329T140000Z", "20240329T013000Z")))
        => Fails(Fault::MissingTime), "The item is March 30 14:00Z. The lookahead is April 1 13:00Z, and the instances up to it include March 31.", "Without the missing label, March 30 14:00Z and `more`.";
    "next-behind-the-missing-label", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &[TO_THREE_PM]), Next("20240330T140000Z")
        => Fails(Fault::MissingTime), "The next start would be April 1 13:00Z, behind the missing label of March 31.", "April 1 13:00Z, as under Skip.";
    "matches-away-from-the-missing-label", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &[TO_THREE_PM]), Matches("20240331T050000Z")
        => Is(false), "The instances that could start there lie within W of March 30 16:30Z, so between 14:23Z and 18:37Z, before the missing label.", "";
    "matches-at-the-missing-label", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &[TO_THREE_PM]), Matches("20240331T130000Z")
        => Fails(Fault::MissingTime), "15:00 on March 31. The instances that could start there lie within W of 00:30Z, and the missing label spans 00:30Z to 01:30Z.", "False, as under Skip.";
    "override-does-not-hide-a-missing-label", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &["RECURRENCE-ID:20240331T013000Z\nSTATUS:CANCELLED"]), Overlap("20240331T000000Z", "20240331T060000Z", 10, None)
        => Fails(Fault::MissingTime), "The UTC key raises no error itself. The rule still has the label 02:30 on March 31, and `between` on the master fails.", "An empty page, as under Skip.";
    "dst-error-before-an-end-out-of-range", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, "DTSTART;TZID=Europe/Berlin:99990325T023000\nDURATION:PT20M\nRRULE:FREQ=DAILY", &["RECURRENCE-ID;TZID=Europe/Berlin:99990330T023000\nDTSTART;TZID=Europe/Berlin:99990330T050000\nDURATION:P300D"]), Overlap("99990327T000000Z", "99990331T000000Z", 10, None)
        => Fails(Fault::MissingTime),
        "The gap of 9999 is on Sunday March 28, where 02:30 is missing. The override starts on March 30 at 03:00Z and ends in the year 10000, so T is its start. The search of the master reaches it over March 28.", "";
    "end-out-of-range-behind-the-dst-error", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, "DTSTART;TZID=Europe/Berlin:99990325T023000\nDURATION:PT20M\nRRULE:FREQ=DAILY", &["RECURRENCE-ID;TZID=Europe/Berlin:99990330T023000\nDTSTART;TZID=Europe/Berlin:99990330T050000\nDURATION:P300D"]), Overlap("99990329T000000Z", "99990331T000000Z", 10, None)
        => Fails(Fault::OutOfRange),
        "The same series. The window and its search begin after March 28, so only the end is at fault.", "";
    "end-out-of-range-before-the-dst-error", Engine("Errors on a series"), [],
        berlin_by(GAP_ERROR, "DTSTART;TZID=Europe/Berlin:99990325T023000\nDURATION:PT20M\nRRULE:FREQ=DAILY", &["RECURRENCE-ID;TZID=Europe/Berlin:99990326T023000\nDTSTART;TZID=Europe/Berlin:99990326T050000\nDURATION:P300D", "RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:99990330T023000\nSTATUS:CANCELLED"]), Overlap("99990326T000000Z", "99990331T000000Z", 10, None)
        => Fails(Fault::OutOfRange),
        "The first item starts on March 26 at 04:00Z and ends in the year 10000, so T is its start. The interval before the range ends at the first instance from there, March 27 01:30Z, and 02:30 on March 28 is behind it.",
        "If the page went on behind that item, `MissingTime` for March 28.";

    // Where the search for a rejected label ends: before the cutoff.
    "next-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), Next("20240310T051500Z")
        => Found("20240310T061500Z"), "s is 06:15Z, the first projection of the missing 02:15. The search ends before it.", "With the start included in the search, `MissingTime`.";
    "next-after-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), Next("20240310T061500Z")
        => Fails(Fault::MissingTime), "The next instance is 07:15Z. The missing label begins before it and ends after 06:15:01Z.", "07:15Z, as under Skip.";
    "next-just-before-the-last-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), Next("20240310T071459Z")
        => Fails(Fault::MissingTime), "The search begins at 07:15:00Z, where the instance of 03:15 EDT is. The missing label begins at 06:15Z and reaches it.", "07:15Z, as under Skip.";
    "next-from-the-last-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), Next("20240310T071500Z")
        => Found("20240310T081500Z"), "The search begins at 07:15:01Z, one second after the last projection.", "";
    "lookahead-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), Starts("20240310T050000Z", "20240310T080000Z", 1, None)
        => StartsAre(&["20240310T051500Z"], Some("20240310T051500Z")), "The page is 05:15Z and the lookahead 06:15Z. The search ends before it.", "With the start included in the search, `MissingTime`.";
    "lookahead-after-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), Starts("20240310T050000Z", "20240310T080000Z", 2, None)
        => Fails(Fault::MissingTime), "The page would be 05:15Z and 06:15Z. The lookahead is 07:15Z, after the first projection.", "05:15Z and 06:15Z with `more`.";
    "overlap-lookahead-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error("DTSTART;TZID=America/New_York:20240309T201500\nDURATION:PT20M\nRRULE:FREQ=HOURLY", &[LESS_ONE]), Overlap("20240310T052000Z", "20240310T080000Z", 1, None)
        => Page(&[("20240310T051500Z", "20240310T051500Z", "20240310T053500Z")], Some(("20240310T051500Z", "20240310T051500Z"))), "05:15Z to 05:35Z is in progress at 05:20Z. The lookahead is 06:15Z, where the search ends.", "With the start included in the search, `MissingTime`.";
    "window-ends-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), Starts("20240310T050000Z", "20240310T061500Z", 10, None)
        => StartsAre(&["20240310T051500Z"], None), "There is no lookahead, so the search ends before the end of the window.", "With the start included in the search, `MissingTime`.";
    "window-ends-after-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), Starts("20240310T050000Z", "20240310T061501Z", 10, None)
        => Fails(Fault::MissingTime), "The last start is 06:15Z, but the page is not full and the search goes on to 06:15:01Z.", "05:15Z and 06:15Z.";
    "matches-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), Matches("20240310T061500Z")
        => Is(true), "06:15Z is an instance of the master, so T and s are 06:15Z. The missing label of the same source begins there and not before.", "With the start included in the search, `MissingTime`.";
    "matches-before-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), Matches("20240310T061459Z")
        => Is(false), "The window ends at 06:15:00Z, before which the missing label does not begin.", "With the end of the window included in the search, `MissingTime`.";
    "matches-after-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), Matches("20240310T061501Z")
        => Fails(Fault::MissingTime), "No item starts there, so the search ends at 06:15:02Z, after the first projection.", "False, as under Skip.";
    "matches-at-the-last-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), Matches("20240310T071500Z")
        => Fails(Fault::MissingTime), "03:15 EDT is an instance. An interval cut at it still fails for a label that begins before it, at 06:15Z, and reaches it.", "True, if an interval that begins at s is empty.";
    "matches-behind-the-missing-label", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), Matches("20240310T081500Z")
        => Is(true), "The missing label ends at 07:15Z, before the search begins.", "";
    "next-one-second-after-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST_TWICE, &[LESS_ONE]), Next("20240310T061500Z")
        => Fails(Fault::MissingTime), "s is 06:15:01Z, one second after the first projection of the missing 02:15:00.", "06:15:01Z, as under Skip.";
    "matches-one-second-after-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST_TWICE, &[LESS_ONE]), Matches("20240310T061501Z")
        => Fails(Fault::MissingTime), "06:15:01Z is an instance, but 02:15:00 begins one second before it and reaches it. Only 02:15:01 begins at it.", "True, if a start excuses every rejected label.";
    "range-next-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[TO_QUARTER_TO]), Next("20240310T044500Z")
        => Found("20240310T054500Z"), "05:15Z moves to 05:45Z. The instances are needed up to but not including 05:45Z − 30 min + W = 06:15Z, the first projection of the missing 02:15.", "With the start included in the search, `MissingTime`.";
    "range-next-after-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[TO_QUARTER_TO]), Next("20240310T054500Z")
        => Fails(Fault::MissingTime), "06:15Z moves to 06:45Z. The search for it ends before 07:15Z and meets the missing label.", "06:45Z, as under Skip.";
    "range-lookahead-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[TO_QUARTER_TO]), Starts("20240310T040000Z", "20240310T080000Z", 1, None)
        => StartsAre(&["20240310T044500Z"], Some("20240310T044500Z")), "The lookahead is 05:45Z, so the search ends before 06:15Z.", "With the start included in the search, `MissingTime`.";
    "range-window-ends-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[TO_QUARTER_TO]), Starts("20240310T040000Z", "20240310T054500Z", 10, None)
        => StartsAre(&["20240310T044500Z"], None), "The window ends at 05:45Z, and the search before 05:45Z − 30 min + W = 06:15Z.", "With the start included in the search, `MissingTime`.";
    "range-window-ends-after-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[TO_QUARTER_TO]), Starts("20240310T040000Z", "20240310T054501Z", 10, None)
        => Fails(Fault::MissingTime), "There is no lookahead, so the search ends one second later, at 06:15:01Z.", "04:45Z and 05:45Z.";
    "range-matches-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[TO_QUARTER_TO]), Matches("20240310T054500Z")
        => Is(true), "T and s are 05:45Z. The search ends before 06:15Z.", "With the start included in the search, `MissingTime`.";
    "range-matches-before-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[TO_QUARTER_TO]), Matches("20240310T054459Z")
        => Is(false), "The window ends at 05:45:00Z and the search before 06:15:00Z.", "With the end of the window included in the search, `MissingTime`.";
    "range-matches-after-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[TO_QUARTER_TO]), Matches("20240310T054501Z")
        => Fails(Fault::MissingTime), "No item starts there. The window ends at 05:45:02Z and the search at 06:15:02Z.", "False, as under Skip.";
    "range-matches-one-second-after-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST_TWICE, &[TO_QUARTER_TO]), Matches("20240310T054501Z")
        => Fails(Fault::MissingTime), "05:15:01Z moves to 05:45:01Z, so s is that. The search ends at 06:15:01Z, one second after the first projection of 02:15:00.", "True, if a start excuses every rejected label.";
    "range-matches-at-the-last-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[TO_QUARTER_TO]), Matches("20240310T084500Z")
        => Fails(Fault::MissingTime), "08:15Z moves to 08:45Z. The search begins at 08:45Z − 30 min − W = 07:15Z, the last projection of the missing 02:15.", "True, as under Skip.";
    "range-next-from-the-last-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[TO_QUARTER_TO]), Next("20240310T084500Z")
        => Found("20240310T094500Z"), "The search begins at 07:15:01Z, one second after the last projection. 09:15Z moves to 09:45Z.", "";
    "cancelled-range-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &["RECURRENCE-ID;RANGE=THISANDFUTURE:20240310T061500Z\nSTATUS:CANCELLED"]), Next("20240310T051500Z")
        => Exhausted, "The master is searched before the key of the range, 06:15Z. Nothing is searched under a cancelled range.", "With the key included, `MissingTime`.";
    "override-does-not-excuse-the-master", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST_TWO, &["RECURRENCE-ID:20240309T071500Z\nDTSTART:20240310T061500Z"]), Matches("20240310T061500Z")
        => Fails(Fault::MissingTime), "The item at 06:15Z belongs to the overrides. The master has no item there, so its search goes on to 06:15:01Z and meets the missing label of March 10.", "True, if any item at the instant excuses the label.";
    "override-just-before-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST_TWO, &["RECURRENCE-ID:20240309T071500Z\nDTSTART:20240310T061459Z"]), Matches("20240310T061459Z")
        => Is(true), "The search of the master ends with the window, before 06:15:00Z.", "With the end of the window included in the search, `MissingTime`.";
    "next-is-an-override-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST_TWO, &["RECURRENCE-ID:20240309T071500Z\nDTSTART:20240310T061500Z"]), Next("20240310T050000Z")
        => Fails(Fault::MissingTime), "The answer would be 06:15Z. The next instance of the master is March 11 06:15Z, and the search up to it meets March 10.", "06:15Z, if any item ends every search.";
    "override-on-a-start-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &["RECURRENCE-ID:20240310T081500Z\nDTSTART:20240310T061500Z"]), Matches("20240310T061500Z")
        => Is(true), "The master has its own item at 06:15Z beside that of the override, so its search ends before 06:15Z.", "With the start included in the search, `MissingTime`.";
    "page-ends-between-two-items-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &["RECURRENCE-ID:20240310T081500Z\nDTSTART:20240310T061500Z"]), Overlap("20240310T060000Z", "20240310T080000Z", 1, None)
        => Page(&[("20240310T061500Z", "20240310T061500Z", "20240310T061500Z")], Some(("20240310T061500Z", "20240310T061500Z"))), "The item of the master has the lower key. The lookahead is the override, also at 06:15Z, so the search of the master ends before 06:15Z.", "With the start included in the search, `MissingTime`.";
    "override-in-place-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &["RECURRENCE-ID:20240310T061500Z\nDURATION:PT20M"]), Matches("20240310T061500Z")
        => Fails(Fault::MissingTime), "The override keeps its start, but the item is no longer one of the master. The master has none at 06:15Z, and its search meets the missing label.", "True, if any item at the instant excuses the label.";
    "removed-start-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &["RECURRENCE-ID:20240310T061500Z\nSTATUS:CANCELLED"]), Matches("20240310T061500Z")
        => Fails(Fault::MissingTime), "An instance that a key removes is no item, so the search ends at 06:15:01Z.", "False, if a removed instance ends the search.";
    "next-behind-a-removed-start", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &["RECURRENCE-ID:20240310T061500Z\nSTATUS:CANCELLED"]), Next("20240310T051500Z")
        => Fails(Fault::MissingTime), "The removed 06:15Z does not end the search. The next item is 07:15Z, behind the missing label.", "07:15Z, if a removed instance ends the search.";
    "count-reaches-the-label-at-the-start", Engine("Errors on a series"), [],
        gap_error(COUNT_4, &["RECURRENCE-ID:20240310T041500Z\nSTATUS:CANCELLED"]), Matches("20240310T061500Z")
        => Is(true), "The missing 02:15 is the fourth label counted. The search begins at DTSTART and ends before 06:15Z.", "With the start included in the search, `MissingTime`.";
    "count-reaches-the-label-after-the-start", Engine("Errors on a series"), [],
        gap_error(COUNT_4, &["RECURRENCE-ID:20240310T041500Z\nSTATUS:CANCELLED"]), Next("20240310T061500Z")
        => Fails(Fault::MissingTime), "The third label is 06:15Z. The search for a later one reaches the fourth, which is missing.", "`Exhausted`, as under Skip.";
    "count-reaches-the-label-long-before", Engine("Errors on a series"), [],
        gap_error(COUNT_4, &["RECURRENCE-ID:20240310T041500Z\nSTATUS:CANCELLED"]), Matches("20240320T000000Z")
        => Fails(Fault::MissingTime), "The search begins at DTSTART and ends after the first projection of the fourth label.", "False, if the search begins at the instant asked about.";
    "count-reaches-the-label-before-a-start", Engine("Errors on a series"), [],
        gap_error(COUNT_9, &["RECURRENCE-ID:20240310T041500Z\nSTATUS:CANCELLED"]), Matches("20240310T081500Z")
        => Fails(Fault::MissingTime), "04:15 EDT is an instance. A counted rule is searched from DTSTART also when the interval is cut at the start asked about.", "True, as without COUNT.";
    "count-window-ends-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(COUNT_9, &["RECURRENCE-ID:20240310T041500Z\nSTATUS:CANCELLED"]), Starts("20240310T040000Z", "20240310T061500Z", 10, None)
        => StartsAre(&["20240310T051500Z"], None), "04:15Z is removed. The search ends before 06:15Z.", "With the end of the window included in the search, `MissingTime`.";
    "count-ends-before-the-label", Engine("Errors on a series"), [],
        gap_error(COUNT_3, &["RECURRENCE-ID:20240310T041500Z\nSTATUS:CANCELLED"]), Next("20240310T061500Z")
        => Exhausted, "06:15Z is the third and last label. The count does not reach 02:15.", "`MissingTime`, if the label is tested without the count.";
    "count-ends-long-before", Engine("Errors on a series"), [],
        gap_error(COUNT_3, &["RECURRENCE-ID:20240310T041500Z\nSTATUS:CANCELLED"]), Matches("20240310T081500Z")
        => Is(false), "The count does not reach the missing 02:15.", "`MissingTime`, if the label is tested without the count.";
    "range-count-at-the-first-projection", Engine("Errors on a series"), [],
        gap_error(COUNT_9, &[TO_QUARTER_TO_FIVE]), Matches("20240310T054500Z")
        => Is(true), "The instances are searched from DTSTART up to but not including 05:45Z − 30 min + W = 06:15Z.", "With the start included in the search, `MissingTime`.";
    "range-count-reaches-the-label", Engine("Errors on a series"), [],
        gap_error(COUNT_9, &[TO_QUARTER_TO_FIVE]), Matches("20240310T094500Z")
        => Fails(Fault::MissingTime), "09:15Z moves to 09:45Z. Without COUNT the search would begin at 08:15Z, behind the missing label. With it, it begins at DTSTART.", "True, as without COUNT.";
    "range-count-ends-before-the-label", Engine("Errors on a series"), [],
        gap_error(COUNT_3, &[TO_QUARTER_TO_FIVE]), Next("20240310T054500Z")
        => Found("20240310T064500Z"), "06:15Z, the third and last instance, moves to 06:45Z. The search for it goes on to 07:15Z, but the count does not reach 02:15.", "`MissingTime`, if the label is tested without the count.";
    "set-lookahead-before-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), InSet { included: true, others: &[Member { included: true, text: "DTSTART:20240310T053000Z" }], from: "20240310T050000Z", to: "20240310T080000Z", page: 1, cursor: None }
        => Page(&[("20240310T051500Z", "20240310T051500Z", "20240310T051500Z")], Some(("20240310T051500Z", "20240310T051500Z"))), "The set stops at its lookahead, 05:30Z. The first item of the series from there on is 06:15Z, and its search ends before it.", "With the start included in the search, `MissingTime`.";
    "set-lookahead-after-the-first-projection", Engine("Errors on a series"), [],
        gap_error(QUARTER_PAST, &[LESS_ONE]), InSet { included: true, others: &[Member { included: true, text: "DTSTART:20240310T061501Z" }], from: "20240310T060000Z", to: "20240310T080000Z", page: 1, cursor: None }
        => Fails(Fault::MissingTime), "The page would be 06:15Z. The set stops at 06:15:01Z, and the first item of the series from there on is 07:15Z, behind the missing label.", "06:15Z with `more`.";

    // Keys that name no instance.
    "unmatched-in-order", Engine("Keys that name no instance"), [5, 6, 8],
        berlin(AUGUST_LESS_13, &["RECURRENCE-ID;TZID=Europe/Berlin:20240820T090000", "RECURRENCE-ID;TZID=Europe/Berlin:20240810T090000\nSTATUS:CANCELLED", "RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000\nDTSTART;TZID=Europe/Berlin:20240814T100000", "RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000"]), Unmatched
        => Keys(&["20240810T070000Z", "20240813T070000Z", "20240820T070000Z"]),
        "August 10 and 20 are outside the rule, and August 13 is excluded. August 14 is an instance. The cancelled one counts too.", "If the EXDATE removed the override with its instance, August 13 would not be listed.";
    "unmatched-each-once", Engine("Keys that name no instance"), [6, 9],
        berlin(AUGUST, &["RECURRENCE-ID;TZID=Europe/Berlin:20240820T090000", "RECURRENCE-ID:20240820T070000Z\nSEQUENCE:1", "RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T100000\nSTATUS:CANCELLED"]), Unmatched
        => Keys(&["20240813T080000Z", "20240820T070000Z"]),
        "Two overrides have the key 07:00Z on August 20. The cancelled range is at 08:00Z, which is no instance.", "`Invalid`, for the repeated key.";
    "unmatched-ignores-a-range", Engine("Keys that name no instance"), [6],
        berlin(AUGUST, &["RECURRENCE-ID;RANGE=THISANDFUTURE;TZID=Europe/Berlin:20240813T090000\nDTSTART;TZID=Europe/Berlin:20240813T100000", "RECURRENCE-ID;TZID=Europe/Berlin:20240814T090000\nSTATUS:CANCELLED", "RECURRENCE-ID;TZID=Europe/Berlin:20240815T100000\nSTATUS:CANCELLED"]), Unmatched
        => Keys(&["20240815T080000Z"]),
        "Keys are compared with the original starts. 10:00 on August 15 is the shifted time and no instance.", "The same.";
    "unmatched-cancelled-master", Engine("Keys that name no instance"), [6, 15],
        series(cancelled(AUGUST), &["RECURRENCE-ID;TZID=Europe/Berlin:20240813T090000", "RECURRENCE-ID;TZID=Europe/Berlin:20240820T090000"], B, DEFAULT), Unmatched
        => Keys(&["20240820T070000Z"]),
        "The status of the master does not change M.", "The same.";
    "unmatched-without-a-master", Engine("Keys that name no instance"), [6, 7],
        alone(&["RECURRENCE-ID:20240212T140000Z", "RECURRENCE-ID:20240205T140000Z\nSTATUS:CANCELLED"], "UTC"), Unmatched
        => Keys(&["20240205T140000Z", "20240212T140000Z"]),
        "M is empty, so every key is returned.", "`Invalid`, for the missing master.";
    "unmatched-needs-work", Engine("Keys that name no instance"), [6],
        alone(&["RECURRENCE-ID:20240212T140000Z", "RECURRENCE-ID:20240205T140000Z", "RECURRENCE-ID:20240219T140000Z"], "UTC"), Within(2, &Unmatched)
        => Fails(Fault::BudgetExceeded), "Three keys cost three units. There is no partial list.", "In pages of two keys, February 5 and 12 and a cursor.";
    "unmatched-at-a-missing-label", Engine("Keys that name no instance"), [6],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &["RECURRENCE-ID:20240331T010000Z\nSTATUS:CANCELLED"]), Unmatched
        => Fails(Fault::MissingTime), "`matches` on the master at 01:00Z fails, because the missing 02:30 spans 00:30Z to 01:30Z.", "A check when the series is built fails there, and no series is left to ask.";
    "unmatched-at-the-first-projection", Engine("Keys that name no instance"), [6],
        gap_error(QUARTER_PAST, &["RECURRENCE-ID:20240310T061500Z\nSTATUS:CANCELLED"]), Unmatched
        => Keys(&[]), "`matches` on the master at 06:15Z is true. The missing 02:15 begins there and not before.", "With the start included in the search, `MissingTime`.";
    "unmatched-at-the-last-projection", Engine("Keys that name no instance"), [6],
        gap_error(QUARTER_PAST, &["RECURRENCE-ID:20240310T071500Z\nSTATUS:CANCELLED"]), Unmatched
        => Fails(Fault::MissingTime), "07:15Z is an instance, but the missing 02:15 begins before it and reaches it, so `matches` on the master fails.", "No key, if a start excuses every rejected label.";
    "unmatched-two-faults", Engine("Keys that name no instance"), [6],
        berlin_by(STRICT, "DTSTART;TZID=Europe/Berlin:20240330T021500\nRRULE:FREQ=DAILY", &["RECURRENCE-ID:20241027T003000Z\nSTATUS:CANCELLED", "RECURRENCE-ID:20240331T010000Z\nSTATUS:CANCELLED"]), Unmatched
        => Fails(Fault::MissingTime),
        "02:15 is missing on March 31, from 00:15Z to 01:15Z, and repeated on October 27, at 00:15Z and 01:15Z. Both keys lie in between. The least one gives the fault, not the first one given.", "Either fault, if it is unspecified.";
    "unmatched-two-faults-cancelled-master", Engine("Keys that name no instance"), [6, 15],
        series(cancelled("DTSTART;TZID=Europe/Berlin:20240330T021500\nRRULE:FREQ=DAILY"), &["RECURRENCE-ID:20241027T003000Z\nSTATUS:CANCELLED", "RECURRENCE-ID:20240331T010000Z\nSTATUS:CANCELLED"], B, STRICT), Unmatched
        => Fails(Fault::MissingTime),
        "The status of the master does not change the search for its instances.", "Either fault, if it is unspecified.";
    "building-does-not-look-for-keys", Engine("Keys that name no instance"), [6],
        berlin_by(GAP_ERROR, HALF_PAST_TWO, &["RECURRENCE-ID:20240331T010000Z\nSTATUS:CANCELLED"]), Overlap("20240403T000000Z", "20240403T040000Z", 10, None)
        => Page(&[("20240403T003000Z", "20240403T003000Z", "20240403T005000Z")], None),
        "The series is built although `matches` fails at its key. 02:30 CEST is 00:30Z, and the search begins after March 31.", "A check when the series is built meets the missing label and fails with `MissingTime`.";
];

/// All cases.
pub const ALL: [&[Case]; 5] = [SINGLE, KEYS, RANGES, BUILDING, QUERIES];
