//! Hand-derived cases for event ends and the overlap query.
//!
//! Each expected value was derived from "Event ends and durations" in
//! `docs/rfc5545.md`, "Occurrences that overlap a window" in `docs/engine.md`
//! and the zone changes below, before any program ran it. `why` holds the
//! derivation. Never paste what a program printed.
//!
//! The table names no implementation, so the comparison with the evaluator can
//! run the same cases. Zones that start with `Test/` are in `MADE_UP`.
//!
//! Offsets used, with the instant of each change:
//!
//! | Zone | Change |
//! |---|---|
//! | America/New_York | −05:00 to −04:00 at 2024-03-10 07:00Z, back at 2024-11-03 06:00Z, −04:56:02 to −05:00 at 1883-11-18 17:00Z |
//! | Europe/London | 0 to +01:00 at 2024-03-31 01:00Z, back at 2024-10-27 01:00Z |
//! | Australia/Lord_Howe | +11:00 to +10:30 at 2024-04-06 15:00Z, back at 2024-10-05 15:30Z |
//! | America/Havana | −05:00 to −04:00 at 2024-03-10 05:00Z, back at 2024-11-03 05:00Z |
//! | America/Sao_Paulo | −02:00 to −03:00 at 2018-02-18 02:00Z, back at 2018-11-04 03:00Z |
//! | Asia/Pyongyang | +09:00 to +08:30 at 2015-08-14 15:00Z, back at 2018-05-04 15:00Z |
//! | Pacific/Apia | −10:00 to +14:00 at 2011-12-30 10:00Z |
//! | Pacific/Kwajalein | +11:00 to −12:00 at 1969-09-30 13:00Z, −12:00 to +12:00 at 1993-08-21 12:00Z |
//! | America/Juneau | +15:02:19 to −08:57:41 at 1867-10-19 00:31:13Z |

use super::duration_reference::{Fault, Fold, Gap, Policy, LITERAL_CLOCK, PRE_TRANSITION};
use Fault::*;

type MadeUp = (&'static str, i64, &'static [(&'static str, i64)]);
/// Name, first offset, and each change with the offset from it on.
pub const MADE_UP: [MadeUp; 4] = [
    ("Test/Plus14", 50_400, &[]),
    // Labels from January 9 04:00 to January 10 20:00 are missing.
    ("Test/Forward40", -72_000, &[("20240110T000000Z", 72_000)]),
    // The same labels occur twice.
    ("Test/Back40", 72_000, &[("20240110T000000Z", -72_000)]),
    // The last half hour of the domain is 23:30 to 24:00 for the second time.
    ("Test/LastFold", 3_600, &[("99991231T233000Z", 0)]),
];

#[derive(Clone, Copy, Debug)]
pub enum Input {
    /// A fragment.
    Text(&'static str),
    /// A fragment with an attached length: days and seconds.
    Attached(&'static str, i64, i64),
    /// All starts of a plan of another format with an attached length, or none
    /// if both are zero.
    Starts(&'static [&'static str], i64, i64),
}
use Input::*;

#[derive(Clone, Copy, Debug)]
pub struct Member {
    pub included: bool,
    pub input: Input,
    pub zone: &'static str,
    pub policy: Policy,
}

#[derive(Clone, Copy, Debug)]
pub enum Ask {
    /// Every occurrence with its end.
    All,
    /// The end of the occurrence with this start.
    EndOf(&'static str),
    /// Window from and to, page size, cursor.
    Window(&'static str, &'static str, usize, Option<&'static str>),
}
use Ask::*;

#[derive(Clone, Copy, Debug)]
pub enum Expect {
    /// Start and end of each occurrence. A dash is an end that is `OutOfRange`.
    Ends(&'static [(&'static str, &'static str)]),
    Page(
        &'static [(&'static str, &'static str)],
        Option<&'static str>,
    ),
    End(Option<&'static str>),
    Fails(Fault),
}
use Expect::*;

#[derive(Clone, Copy, Debug)]
pub struct Case {
    pub name: &'static str,
    pub why: &'static str,
    /// One member is a plain plan and more are a set.
    pub members: &'static [Member],
    pub ask: Ask,
    pub expect: Expect,
}

const NY: &str = "America/New_York";
const HAV: &str = "America/Havana";
const APIA: &str = "Pacific/Apia";
const JUNEAU: &str = "America/Juneau";
const LON: &str = "Europe/London";
const FWD: &str = "Test/Forward40";
const BACK: &str = "Test/Back40";

const DEFAULT: Policy = PRE_TRANSITION;
const LITERAL: Policy = LITERAL_CLOCK;
const fn gap(gap: Gap) -> Policy {
    Policy {
        gap,
        fold: Fold::Earlier,
    }
}
const fn fold(fold: Fold) -> Policy {
    Policy {
        gap: Gap::Forward,
        fold,
    }
}
const BACKWARD: Policy = gap(Gap::Backward);
const TRANSITION: Policy = gap(Gap::Boundary);
const LATER: Policy = fold(Fold::Later);
const STRICT: Policy = Policy {
    gap: Gap::Reject,
    fold: Fold::Reject,
};

const fn include(input: Input, zone: &'static str, policy: Policy) -> Member {
    Member {
        included: true,
        input,
        zone,
        policy,
    }
}
const fn exclude(input: Input) -> Member {
    Member {
        included: false,
        input,
        zone: "UTC",
        policy: DEFAULT,
    }
}
const fn excluded(member: Member) -> Member {
    Member {
        included: false,
        ..member
    }
}
const fn utc(text: &'static str) -> Member {
    include(Text(text), "UTC", DEFAULT)
}

macro_rules! cases {
    ($($name:literal, $why:literal, [$($member:expr),+], $ask:expr => $expect:expr;)+) => {
        &[$(Case {
            name: $name,
            why: $why,
            members: &[$($member),+],
            ask: $ask,
            expect: $expect,
        }),+]
    };
}
/// A fragment in New York.
macro_rules! ny {
    ($start:literal, $rest:literal, $policy:expr) => {
        include(
            Text(concat!(
                "DTSTART;TZID=America/New_York:",
                $start,
                "\n",
                $rest
            )),
            NY,
            $policy,
        )
    };
}
/// A fragment with DTSTART in some zone.
macro_rules! at {
    ($zone:literal, $start:literal, $rest:literal, $policy:expr) => {
        include(
            Text(concat!("DTSTART;TZID=", $zone, ":", $start, "\n", $rest)),
            $zone,
            $policy,
        )
    };
}
/// A DATE fragment and its projection zone.
macro_rules! date {
    ($start:literal, $rest:literal, $zone:expr, $policy:expr) => {
        include(
            Text(concat!("DTSTART;VALUE=DATE:", $start, "\n", $rest)),
            $zone,
            $policy,
        )
    };
}

/// The examples of the profile, "Examples" and "Window examples".
pub const PROFILE: &[Case] = cases![
    "noon-march-dtend", "DTEND at noon one day later: March 8 and 9 are 17:00Z both, so 24 elapsed hours for each start",
        [ny!("20240308T120000", "DTEND;TZID=America/New_York:20240309T120000\nRRULE:FREQ=DAILY;COUNT=3", DEFAULT)], All
        => Ends(&[("20240308T170000Z", "20240309T170000Z"), ("20240309T170000Z", "20240310T170000Z"), ("20240310T160000Z", "20240311T160000Z")]);
    "noon-march-duration", "the end label is noon of the next day: March 10 noon is 16:00Z, 23 h after March 9 17:00Z",
        [ny!("20240308T120000", "DURATION:P1D\nRRULE:FREQ=DAILY;COUNT=3", DEFAULT)], All
        => Ends(&[("20240308T170000Z", "20240309T170000Z"), ("20240309T170000Z", "20240310T160000Z"), ("20240310T160000Z", "20240311T160000Z")]);
    "noon-november-dtend", "November 1 and 2 noon are 16:00Z, so 24 h each. November 3 starts at 17:00Z",
        [ny!("20241101T120000", "DTEND;TZID=America/New_York:20241102T120000\nRRULE:FREQ=DAILY;COUNT=3", DEFAULT)], All
        => Ends(&[("20241101T160000Z", "20241102T160000Z"), ("20241102T160000Z", "20241103T160000Z"), ("20241103T170000Z", "20241104T170000Z")]);
    "noon-november-duration", "November 3 noon is 17:00Z, 25 h after November 2 16:00Z",
        [ny!("20241101T120000", "DURATION:P1D\nRRULE:FREQ=DAILY;COUNT=3", DEFAULT)], All
        => Ends(&[("20241101T160000Z", "20241102T160000Z"), ("20241102T160000Z", "20241103T170000Z"), ("20241103T170000Z", "20241104T170000Z")]);
    "overnight-dtend", "March 9 03:00Z to 13:00Z is ten hours, for every start",
        [ny!("20240308T220000", "DTEND;TZID=America/New_York:20240309T080000\nRRULE:FREQ=DAILY;COUNT=3", DEFAULT)], All
        => Ends(&[("20240309T030000Z", "20240309T130000Z"), ("20240310T030000Z", "20240310T130000Z"), ("20240311T020000Z", "20240311T120000Z")]);
    "overnight-duration", "PT10H is ten elapsed hours",
        [ny!("20240308T220000", "DURATION:PT10H\nRRULE:FREQ=DAILY;COUNT=3", DEFAULT)], All
        => Ends(&[("20240309T030000Z", "20240309T130000Z"), ("20240310T030000Z", "20240310T130000Z"), ("20240311T020000Z", "20240311T120000Z")]);
    "overnight-from-the-change", "March 10 08:00 EDT is 12:00Z, nine hours after 03:00Z. The next start, 02:00Z, ends at 11:00Z",
        [ny!("20240309T220000", "DTEND;TZID=America/New_York:20240310T080000\nRRULE:FREQ=DAILY;COUNT=2", DEFAULT)], All
        => Ends(&[("20240310T030000Z", "20240310T120000Z"), ("20240311T020000Z", "20240311T110000Z")]);
    "days-before-hours", "00:30 on November 3 is EDT, 04:30Z, and two elapsed hours follow",
        [ny!("20241102T003000", "DURATION:P1DT2H", DEFAULT)], All => Ends(&[("20241102T043000Z", "20241103T063000Z")]);
    "end-in-gap-default", "02:30 with the offset before the gap, −05:00, is 07:30Z",
        [ny!("20240309T023000", "DURATION:P1D", DEFAULT)], All => Ends(&[("20240309T073000Z", "20240310T073000Z")]);
    "end-in-gap-backward", "02:30 with the offset after the gap, −04:00, is 06:30Z",
        [ny!("20240309T023000", "DURATION:P1D", BACKWARD)], All => Ends(&[("20240309T073000Z", "20240310T063000Z")]);
    "end-in-gap-transition", "the change is at 07:00Z",
        [ny!("20240309T023000", "DURATION:P1D", TRANSITION)], All => Ends(&[("20240309T073000Z", "20240310T070000Z")]);
    "end-in-gap-skip", "Skip names no instant, so §3.3.5: 07:30Z",
        [ny!("20240309T023000", "DURATION:P1D", gap(Gap::Skip))], All => Ends(&[("20240309T073000Z", "20240310T073000Z")]);
    "end-in-gap-error", "a computed end never fails: §3.3.5",
        [ny!("20240309T023000", "DURATION:P1D", STRICT)], All => Ends(&[("20240309T073000Z", "20240310T073000Z")]);
    "end-in-overlap-default", "the first 01:30 is EDT, 05:30Z",
        [ny!("20241102T013000", "DURATION:P1D", DEFAULT)], All => Ends(&[("20241102T053000Z", "20241103T053000Z")]);
    "end-in-overlap-later", "the second 01:30 is EST, 06:30Z",
        [ny!("20241102T013000", "DURATION:P1D", LATER)], All => Ends(&[("20241102T053000Z", "20241103T063000Z")]);
    "end-in-overlap-skip", "Skip names no instant, so the first occurrence",
        [ny!("20241102T013000", "DURATION:P1D", fold(Fold::Skip))], All => Ends(&[("20241102T053000Z", "20241103T053000Z")]);
    "end-in-overlap-both", "Both names two instants, so the first occurrence",
        [ny!("20241102T013000", "DURATION:P1D", fold(Fold::Both))], All => Ends(&[("20241102T053000Z", "20241103T053000Z")]);
    "end-in-overlap-error", "a computed end never fails: the first occurrence",
        [ny!("20241102T013000", "DURATION:P1D", STRICT)], All => Ends(&[("20241102T053000Z", "20241103T053000Z")]);
    "start-in-gap", "the start reads 03:30 EDT, and 03:30 the next day is 07:30Z",
        [ny!("20240310T023000", "DURATION:P1D", DEFAULT)], All => Ends(&[("20240310T073000Z", "20240311T073000Z")]);
    "dtend-in-gap", "02:30 with −05:00 is 07:30Z",
        [ny!("20240309T220000", "DTEND;TZID=America/New_York:20240310T023000", DEFAULT)], All => Ends(&[("20240310T030000Z", "20240310T073000Z")]);
    "dtend-in-gap-error", "a written DTEND fails like DTSTART",
        [ny!("20240309T220000", "DTEND;TZID=America/New_York:20240310T023000", gap(Gap::Reject))], All => Fails(MissingTime);
    "dtend-in-overlap-error", "a written DTEND fails like DTSTART",
        [ny!("20241102T220000", "DTEND;TZID=America/New_York:20241103T013000", fold(Fold::Reject))], All => Fails(RepeatedTime);
    "gap-start-dtend-0345", "02:30 is 07:30Z and 03:45 EDT is 07:45Z",
        [ny!("20240310T023000", "DTEND;TZID=America/New_York:20240310T034500", DEFAULT)], All => Ends(&[("20240310T073000Z", "20240310T074500Z")]);
    "gap-start-dtend-0315", "03:15 EDT is 07:15Z, before the start at 07:30Z",
        [ny!("20240310T023000", "DTEND;TZID=America/New_York:20240310T031500", DEFAULT)], All => Fails(Invalid);
    "overlap-dtend-earlier", "both are first occurrences: 05:45Z and 05:15Z",
        [ny!("20241103T014500", "DTEND;TZID=America/New_York:20241103T011500", DEFAULT)], All => Fails(Invalid);
    "literal-half-hour", "each pass of 01:30 lasts 30 elapsed minutes",
        [ny!("20241103T013000", "DURATION:PT30M", LITERAL)], All => Ends(&[("20241103T053000Z", "20241103T060000Z"), ("20241103T063000Z", "20241103T070000Z")]);
    "literal-one-day", "both read 01:30, and 01:30 on November 4 is 06:30Z",
        [ny!("20241103T013000", "DURATION:P1D", LITERAL)], All => Ends(&[("20241103T053000Z", "20241104T063000Z"), ("20241103T063000Z", "20241104T063000Z")]);
    "literal-dtend", "R(DTSTART) is the first 01:30, 05:30Z. 02:30 EST is 07:30Z. Two hours for both starts",
        [ny!("20241103T013000", "DTEND;TZID=America/New_York:20241103T023000", LITERAL)], All => Ends(&[("20241103T053000Z", "20241103T073000Z"), ("20241103T063000Z", "20241103T083000Z")]);
    "timed-no-end", "a DATE-TIME start without an end ends when it starts",
        [ny!("20241103T013000", "", DEFAULT)], All => Ends(&[("20241103T053000Z", "20241103T053000Z")]);
    "ends-out-of-order", "both passes of 01:10 end at 01:10 EST on November 4, 06:10Z, and both of 01:50 at 06:50Z",
        [ny!("20241103T011000", "RDATE;TZID=America/New_York:20241103T015000\nDURATION:P1D", LITERAL)], All
        => Ends(&[("20241103T051000Z", "20241104T061000Z"), ("20241103T055000Z", "20241104T065000Z"), ("20241103T061000Z", "20241104T061000Z"), ("20241103T065000Z", "20241104T065000Z")]);
    "ends-out-of-order-window", "ends at 06:10Z are before the window and ends at 06:50Z are after it",
        [ny!("20241103T011000", "RDATE;TZID=America/New_York:20241103T015000\nDURATION:P1D", LITERAL)], Window("20241104T063000Z", "20241104T064000Z", 10, None)
        => Page(&[("20241103T055000Z", "20241104T065000Z"), ("20241103T065000Z", "20241104T065000Z")], None);
    "all-day-march-no-end", "one day by default. Midnight is 05:00Z through March 10 and 04:00Z from March 11",
        [date!("20240309", "RRULE:FREQ=DAILY;COUNT=3", NY, DEFAULT)], All
        => Ends(&[("20240309T050000Z", "20240310T050000Z"), ("20240310T050000Z", "20240311T040000Z"), ("20240311T040000Z", "20240312T040000Z")]);
    "all-day-march-duration", "the same with P1D",
        [date!("20240309", "RRULE:FREQ=DAILY;COUNT=3\nDURATION:P1D", NY, DEFAULT)], All
        => Ends(&[("20240309T050000Z", "20240310T050000Z"), ("20240310T050000Z", "20240311T040000Z"), ("20240311T040000Z", "20240312T040000Z")]);
    "all-day-march-dtend", "the same with DTEND, which counts days and not 24 h",
        [date!("20240309", "RRULE:FREQ=DAILY;COUNT=3\nDTEND;VALUE=DATE:20240310", NY, DEFAULT)], All
        => Ends(&[("20240309T050000Z", "20240310T050000Z"), ("20240310T050000Z", "20240311T040000Z"), ("20240311T040000Z", "20240312T040000Z")]);
    "all-day-november", "midnight is 04:00Z through November 3 and 05:00Z from November 4",
        [date!("20241102", "RRULE:FREQ=DAILY;COUNT=3", NY, DEFAULT)], All
        => Ends(&[("20241102T040000Z", "20241103T040000Z"), ("20241103T040000Z", "20241104T050000Z"), ("20241104T050000Z", "20241105T050000Z")]);
    "two-days-weekly", "March 9 to 11 is 47 h and March 16 to 18 is 48 h",
        [date!("20240309", "DTEND;VALUE=DATE:20240311\nRRULE:FREQ=WEEKLY;COUNT=2", NY, DEFAULT)], All
        => Ends(&[("20240309T050000Z", "20240311T040000Z"), ("20240316T040000Z", "20240318T040000Z")]);
    "havana-march", "midnight on March 10 is missing: −05:00 gives 05:00Z, which reads 01:00. Its date is March 10, so it ends at midnight on March 11, 04:00Z",
        [date!("20240309", "RRULE:FREQ=DAILY;COUNT=2", HAV, DEFAULT)], All
        => Ends(&[("20240309T050000Z", "20240310T050000Z"), ("20240310T050000Z", "20240311T040000Z")]);
    "havana-march-backward", "−04:00 gives 04:00Z, which reads March 9 23:00. The date is still March 10",
        [date!("20240309", "RRULE:FREQ=DAILY;COUNT=2", HAV, BACKWARD)], All
        => Ends(&[("20240309T050000Z", "20240310T040000Z"), ("20240310T040000Z", "20240311T040000Z")]);
    "havana-november", "the first midnight on November 3 is 04:00Z. November 4 is 05:00Z",
        [date!("20241102", "RRULE:FREQ=DAILY;COUNT=2", HAV, DEFAULT)], All
        => Ends(&[("20241102T040000Z", "20241103T040000Z"), ("20241103T040000Z", "20241104T050000Z")]);
    "havana-november-later", "the second midnight on November 3 is 05:00Z",
        [date!("20241102", "RRULE:FREQ=DAILY;COUNT=2", HAV, LATER)], All
        => Ends(&[("20241102T040000Z", "20241103T050000Z"), ("20241103T050000Z", "20241104T050000Z")]);
    "apia-days", "midnight on December 29 is 10:00Z. On the missing December 30 it is 10:00Z by −10:00, the same instant as December 31 by +14:00. The latest date is December 31, which ends on January 1, December 31 10:00Z",
        [date!("20111229", "RRULE:FREQ=DAILY;COUNT=3", APIA, DEFAULT)], All
        => Ends(&[("20111229T100000Z", "20111230T100000Z"), ("20111230T100000Z", "20111231T100000Z")]);
    "cron-midnight-day", "midnight on November 4 is 05:00Z",
        [include(Starts(&["20241103T040000Z"], 1, 0), NY, LITERAL)], All => Ends(&[("20241103T040000Z", "20241104T050000Z")]);
    "cron-midnight-seconds", "86,400 elapsed seconds",
        [include(Starts(&["20241103T040000Z"], 0, 86_400), NY, LITERAL)], All => Ends(&[("20241103T040000Z", "20241104T040000Z")]);
    "exdate-at-start", "removes January 1",
        [utc("DTSTART:20250101T090000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20250101T090000Z")], All
        => Ends(&[("20250102T090000Z", "20250102T100000Z"), ("20250103T090000Z", "20250103T100000Z")]);
    "exdate-inside", "09:30 is no start, so nothing is removed",
        [utc("DTSTART:20250101T090000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20250101T093000Z")], All
        => Ends(&[("20250101T090000Z", "20250101T100000Z"), ("20250102T090000Z", "20250102T100000Z"), ("20250103T090000Z", "20250103T100000Z")]);
    "set-latest-end", "one occurrence for each start, with the later end",
        [utc("DTSTART:20250101T090000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=3"), utc("DTSTART:20250101T090000Z\nDURATION:PT3H\nRRULE:FREQ=DAILY;COUNT=3")], All
        => Ends(&[("20250101T090000Z", "20250101T120000Z"), ("20250102T090000Z", "20250102T120000Z"), ("20250103T090000Z", "20250103T120000Z")]);
    "hourly-page-1", "08:00 ended at 11:30. 09:00, 10:00 and 11:00 are in progress at 12:00",
        [utc("DTSTART:20240101T000000Z\nDURATION:PT3H30M\nRRULE:FREQ=HOURLY")], Window("20240102T120000Z", "20240102T130000Z", 2, None)
        => Page(&[("20240102T090000Z", "20240102T123000Z"), ("20240102T100000Z", "20240102T133000Z")], Some("20240102T100000Z"));
    "hourly-page-2", "strictly after 10:00, which is before the window",
        [utc("DTSTART:20240101T000000Z\nDURATION:PT3H30M\nRRULE:FREQ=HOURLY")], Window("20240102T120000Z", "20240102T130000Z", 2, Some("20240102T100000Z"))
        => Page(&[("20240102T110000Z", "20240102T143000Z"), ("20240102T120000Z", "20240102T153000Z")], None);
    "hourly-from-1230", "09:00 ends at 12:30, which is not in progress at 12:30",
        [utc("DTSTART:20240101T000000Z\nDURATION:PT3H30M\nRRULE:FREQ=HOURLY")], Window("20240102T123000Z", "20240102T130000Z", 9, None)
        => Page(&[("20240102T100000Z", "20240102T133000Z"), ("20240102T110000Z", "20240102T143000Z"), ("20240102T120000Z", "20240102T153000Z")], None);
    "overnight-window", "the occurrence from 03:00Z lasts until 13:00Z, 09:00 EDT",
        [ny!("20240308T220000", "DTEND;TZID=America/New_York:20240309T080000\nRRULE:FREQ=DAILY", DEFAULT)], Window("20240310T120000Z", "20240310T123000Z", 9, None)
        => Page(&[("20240310T030000Z", "20240310T130000Z")], None);
    "year-10000-page-of-two", "December 31 23:00 ends at 01:00 in the year 10000 and is an item",
        [utc("DTSTART:99991230T230000Z\nDURATION:PT2H\nRRULE:FREQ=DAILY")], Window("99991231T000000Z", "99991231T233000Z", 2, None) => Fails(OutOfRange);
    "year-10000-page-of-one", "the lookahead needs no reportable end",
        [utc("DTSTART:99991230T230000Z\nDURATION:PT2H\nRRULE:FREQ=DAILY")], Window("99991231T000000Z", "99991231T233000Z", 1, None)
        => Page(&[("99991230T230000Z", "99991231T010000Z")], Some("99991230T230000Z"));
    "year-10000-resumed", "now it is an item",
        [utc("DTSTART:99991230T230000Z\nDURATION:PT2H\nRRULE:FREQ=DAILY")], Window("99991231T000000Z", "99991231T233000Z", 1, Some("99991230T230000Z")) => Fails(OutOfRange);
    "plus-14-end-label-in-10000", "05:00 on January 1, 10000 with +14:00 is December 31 15:00Z",
        [at!("Test/Plus14", "99991231T050000", "DURATION:P1D", DEFAULT)], All => Ends(&[("99991230T150000Z", "99991231T150000Z")]);
    "plus-14-window", "it ended at 15:00Z",
        [at!("Test/Plus14", "99991231T050000", "DURATION:P1D", DEFAULT)], Window("99991231T200000Z", "99991231T210000Z", 9, None) => Page(&[], None);
    "dtend-backward-before-start", "the text of the comparison rule: 01:45 is 06:45Z and 02:30 by −04:00 is 06:30Z",
        [ny!("20240310T014500", "DTEND;TZID=America/New_York:20240310T023000", BACKWARD)], All => Fails(Invalid);
    "floating-invalid-in-new-york", "the end is 07:15Z and the start 07:30Z",
        [include(Text("DTSTART:20240310T023000\nDTEND:20240310T031500"), NY, DEFAULT)], All => Fails(Invalid);
    "floating-in-london", "London has no change on that day: 45 minutes",
        [include(Text("DTSTART:20240310T023000\nDTEND:20240310T031500"), LON, DEFAULT)], All => Ends(&[("20240310T023000Z", "20240310T031500Z")]);
];

/// The window table of the profile. The first event is 09:00 to 10:00 and the
/// second starts at 09:00 with zero length.
pub const WINDOWS: [(&str, &str, bool, bool); 10] = [
    ("20240102T080000Z", "20240102T090000Z", false, false),
    ("20240102T080000Z", "20240102T090001Z", true, true),
    ("20240102T090000Z", "20240102T100000Z", true, true),
    ("20240102T090000Z", "20240102T090000Z", false, false),
    ("20240102T090000.5Z", "20240102T093000Z", true, false),
    ("20240102T093000Z", "20240102T093100Z", true, false),
    ("20240102T095959Z", "20240102T110000Z", true, false),
    ("20240102T095959.2Z", "20240102T095959.4Z", true, false),
    ("20240102T100000Z", "20240102T110000Z", false, false),
    // From the text: "in progress at 09:59:59.5".
    ("20240102T095959.5Z", "20240102T100000Z", true, false),
];

/// More kinds of zone change, bases and lengths.
pub const ENDS: &[Case] = cases![
    "london-gap", "March 31 01:30 is missing: offset 0 gives 01:30Z",
        [at!("Europe/London", "20240330T013000", "DURATION:P1D", DEFAULT)], All => Ends(&[("20240330T013000Z", "20240331T013000Z")]);
    "london-gap-backward", "offset +01:00 gives 00:30Z",
        [at!("Europe/London", "20240330T013000", "DURATION:P1D", BACKWARD)], All => Ends(&[("20240330T013000Z", "20240331T003000Z")]);
    "london-overlap", "October 27 01:30 is first BST, 00:30Z",
        [at!("Europe/London", "20241026T013000", "DURATION:P1D", DEFAULT)], All => Ends(&[("20241026T003000Z", "20241027T003000Z")]);
    "london-overlap-later", "and then GMT, 01:30Z",
        [at!("Europe/London", "20241026T013000", "DURATION:P1D", LATER)], All => Ends(&[("20241026T003000Z", "20241027T013000Z")]);
    "lord-howe-gap", "half an hour is missing from 02:00. October 5 02:15 is +10:30, October 4 15:45Z. October 6 02:15 by +10:30 is October 5 15:45Z",
        [at!("Australia/Lord_Howe", "20241005T021500", "DURATION:P1D", DEFAULT)], All => Ends(&[("20241004T154500Z", "20241005T154500Z")]);
    "lord-howe-gap-backward", "by +11:00 it is 15:15Z",
        [at!("Australia/Lord_Howe", "20241005T021500", "DURATION:P1D", BACKWARD)], All => Ends(&[("20241004T154500Z", "20241005T151500Z")]);
    "lord-howe-gap-transition", "the change is at 15:30Z",
        [at!("Australia/Lord_Howe", "20241005T021500", "DURATION:P1D", TRANSITION)], All => Ends(&[("20241004T154500Z", "20241005T153000Z")]);
    "lord-howe-overlap", "April 6 01:45 is +11:00, April 5 14:45Z. April 7 01:45 occurs by +11:00 at 14:45Z and by +10:30 at 15:15Z",
        [at!("Australia/Lord_Howe", "20240406T014500", "DURATION:P1D", DEFAULT)], All => Ends(&[("20240405T144500Z", "20240406T144500Z")]);
    "lord-howe-overlap-later", "the second one",
        [at!("Australia/Lord_Howe", "20240406T014500", "DURATION:P1D", LATER)], All => Ends(&[("20240405T144500Z", "20240406T151500Z")]);
    "lord-howe-exact", "DTEND at noon: April 6 12:00 is 01:00Z and April 7 12:00 is 01:30Z, 24 h 30 min. The next start, April 7 01:30Z, keeps that length",
        [at!("Australia/Lord_Howe", "20240406T120000", "DTEND;TZID=Australia/Lord_Howe:20240407T120000\nRRULE:FREQ=DAILY;COUNT=2", DEFAULT)], All
        => Ends(&[("20240406T010000Z", "20240407T013000Z"), ("20240407T013000Z", "20240408T020000Z")]);
    "new-york-1883", "November 17 12:02:00 by −04:56:02 is 16:58:02Z. November 18 12:02:00 occurs by both offsets, first at 16:58:02Z",
        [ny!("18831117T120200", "DURATION:P1D", DEFAULT)], All => Ends(&[("18831117T165802Z", "18831118T165802Z")]);
    "new-york-1883-later", "by −05:00 it is 17:02:00Z",
        [ny!("18831117T120200", "DURATION:P1D", LATER)], All => Ends(&[("18831117T165802Z", "18831118T170200Z")]);
    "pyongyang-2015", "midnight on August 14 is 15:00Z on the 13th. Midnight on August 15 by +09:00 is the change itself, which reads 23:30, so it is only 15:30Z: 24.5 h",
        [date!("20150814", "", "Asia/Pyongyang", DEFAULT)], All => Ends(&[("20150813T150000Z", "20150814T153000Z")]);
    "pyongyang-2018", "midnight on May 4 by +08:30 is 15:30Z on the 3rd. Midnight on May 5 is the change, 15:00Z: 23.5 h",
        [date!("20180504", "", "Asia/Pyongyang", DEFAULT)], All => Ends(&[("20180503T153000Z", "20180504T150000Z")]);
    "sao-paulo-november", "midnight on November 4 is missing: −03:00 gives 03:00Z. November 5 by −02:00 is 02:00Z",
        [date!("20181103", "RRULE:FREQ=DAILY;COUNT=2", "America/Sao_Paulo", DEFAULT)], All
        => Ends(&[("20181103T030000Z", "20181104T030000Z"), ("20181104T030000Z", "20181105T020000Z")]);
    "sao-paulo-february", "February 17 is 02:00Z. The change at 02:00Z on the 18th reads 23:00, so midnight is 03:00Z: 25 h",
        [date!("20180217", "", "America/Sao_Paulo", DEFAULT)], All => Ends(&[("20180217T020000Z", "20180218T030000Z")]);
    "kwajalein-1969", "September 30 by +11:00 is 13:00Z on the 29th. October 1 by +11:00 is the change, so it is by −12:00 October 1 12:00Z: 47 h",
        [date!("19690930", "", "Pacific/Kwajalein", DEFAULT)], All => Ends(&[("19690929T130000Z", "19691001T120000Z")]);
    "kwajalein-1993-two-days", "August 20 by −12:00 is 12:00Z. August 21 did not occur. August 22 by +12:00 is August 21 12:00Z: two days in 24 h",
        [date!("19930820", "DURATION:P2D", "Pacific/Kwajalein", DEFAULT)], All => Ends(&[("19930820T120000Z", "19930821T120000Z")]);
    "juneau-one-date-twice", "midnight on October 19 occurs by +15:02:19 at October 18 08:57:41Z and by −08:57:41 a day later. October 18 ends at the first",
        [date!("18671018", "", JUNEAU, DEFAULT)], All => Ends(&[("18671017T085741Z", "18671018T085741Z")]);
    "juneau-one-date-twice-later", "at the second, after 48 h",
        [date!("18671018", "", JUNEAU, LATER)], All => Ends(&[("18671017T085741Z", "18671019T085741Z")]);
    "juneau-both-midnights", "both starts have the date October 19 and end at October 20 by −08:57:41",
        [date!("18671019", "", JUNEAU, LITERAL)], All => Ends(&[("18671018T085741Z", "18671020T085741Z"), ("18671019T085741Z", "18671020T085741Z")]);
    "juneau-second-pass", "October 18 16:00 by −08:57:41 is October 19 00:57:41Z. October 19 16:00 is after the repeated labels, which end at 15:33:32",
        [at!("America/Juneau", "18671018T160000", "DURATION:P1D", LATER)], All => Ends(&[("18671019T005741Z", "18671020T005741Z")]);
    "apia-timed", "December 29 23:00 by −10:00 is December 30 09:00Z. December 30 23:00 is missing and by −10:00 is December 31 09:00Z",
        [at!("Pacific/Apia", "20111229T230000", "DURATION:P1D", DEFAULT)], All => Ends(&[("20111230T090000Z", "20111231T090000Z")]);
    "apia-timed-backward", "by +14:00 the end is December 30 09:00Z, the start itself: zero length",
        [at!("Pacific/Apia", "20111229T230000", "DURATION:P1D", BACKWARD)], All => Ends(&[("20111230T090000Z", "20111230T090000Z")]);
    "apia-timed-backward-and-time", "two elapsed hours after that",
        [at!("Pacific/Apia", "20111229T230000", "DURATION:P1DT2H", BACKWARD)], All => Ends(&[("20111230T090000Z", "20111230T110000Z")]);
    "apia-timed-transition", "the change is at 10:00Z",
        [at!("Pacific/Apia", "20111229T230000", "DURATION:P1D", TRANSITION)], All => Ends(&[("20111230T090000Z", "20111230T100000Z")]);
    "apia-date-backward", "December 30 by +14:00 is December 29 10:00Z, the start of December 29 too. The latest date is the 30th even though only the 29th is in the set. It ends on December 31 by +14:00, December 30 10:00Z",
        [date!("20111229", "", APIA, BACKWARD)], All => Ends(&[("20111229T100000Z", "20111230T100000Z")]);
    "apia-three-dates", "December 29 to January 1 by +14:00, December 31 10:00Z: 48 h",
        [date!("20111229", "DTEND;VALUE=DATE:20120101", APIA, DEFAULT)], All => Ends(&[("20111229T100000Z", "20111231T100000Z")]);
    "forward-40", "January 9 03:00 by −20:00 is 23:00Z. January 10 03:00 is missing and by −20:00 is 23:00Z",
        [at!("Test/Forward40", "20240109T030000", "DURATION:P1D", DEFAULT)], All => Ends(&[("20240109T230000Z", "20240110T230000Z")]);
    "forward-40-backward", "by +20:00 it is January 9 07:00Z, before the start, so the start",
        [at!("Test/Forward40", "20240109T030000", "DURATION:P1D", BACKWARD)], All => Ends(&[("20240109T230000Z", "20240109T230000Z")]);
    "forward-40-transition", "the change is at 00:00Z",
        [at!("Test/Forward40", "20240109T030000", "DURATION:P1D", TRANSITION)], All => Ends(&[("20240109T230000Z", "20240110T000000Z")]);
    "forward-40-date-backward", "January 9 is 20:00Z. January 10 by +20:00 is January 9 04:00Z, before it, so zero length",
        [date!("20240109", "", FWD, BACKWARD)], All => Ends(&[("20240109T200000Z", "20240109T200000Z")]);
    "forward-40-missing-date", "by −20:00 January 10 starts at 20:00Z, which reads January 11 16:00. Its date is January 10, and January 11 by +20:00 is January 10 04:00Z, before the start: zero length",
        [date!("20240110", "", FWD, DEFAULT)], All => Ends(&[("20240110T200000Z", "20240110T200000Z")]);
    "forward-40-missing-date-backward", "January 10 starts at January 9 04:00Z, which reads January 8 08:00. Its date is January 10, and January 11 by +20:00 is January 10 04:00Z",
        [date!("20240110", "", FWD, BACKWARD)], All => Ends(&[("20240109T040000Z", "20240110T040000Z")]);
    "back-40-both", "January 9 05:00 is January 8 09:00Z and January 10 01:00Z. January 10 05:00 is first January 9 09:00Z, which is before the second start: zero length there",
        [at!("Test/Back40", "20240109T050000", "DURATION:P1D", LITERAL)], All => Ends(&[("20240108T090000Z", "20240109T090000Z"), ("20240110T010000Z", "20240110T010000Z")]);
    "back-40-both-and-time", "the elapsed hour is added after the maximum",
        [at!("Test/Back40", "20240109T050000", "DURATION:P1DT1H", LITERAL)], All => Ends(&[("20240108T090000Z", "20240109T100000Z"), ("20240110T010000Z", "20240110T020000Z")]);
    "back-40-later", "January 10 05:00 by −20:00 is January 11 01:00Z",
        [at!("Test/Back40", "20240109T050000", "DURATION:P1D", LATER)], All => Ends(&[("20240110T010000Z", "20240111T010000Z")]);
    "back-40-dates", "January 10 occurs at January 9 04:00Z and January 10 20:00Z. January 11 by +20:00 would be January 10 04:00Z, after the change, so it is only January 11 20:00Z",
        [date!("20240110", "", BACK, LITERAL)], All => Ends(&[("20240109T040000Z", "20240111T200000Z"), ("20240110T200000Z", "20240111T200000Z")]);
    "gap-start-backward", "the start is 06:30Z and reads 01:30, so the end is March 11 01:30 EDT, 05:30Z",
        [ny!("20240310T023000", "DURATION:P1D", BACKWARD)], All => Ends(&[("20240310T063000Z", "20240311T053000Z")]);
    "gap-start-transition", "the start is 07:00Z and reads 03:00, so the end is March 11 03:00 EDT",
        [ny!("20240310T023000", "DURATION:P1D", TRANSITION)], All => Ends(&[("20240310T070000Z", "20240311T070000Z")]);
    "gap-start-skipped", "DTSTART has no instant and there is no rule",
        [ny!("20240310T023000", "DURATION:P1D", gap(Gap::Skip))], All => Ends(&[]);
    "gap-start-skipped-dtend", "the length is still R(03:45) − R(02:30) = 07:45Z − 07:30Z. COUNT falls to March 11 02:30 EDT",
        [ny!("20240310T023000", "DTEND;TZID=America/New_York:20240310T034500\nRRULE:FREQ=DAILY;COUNT=1", gap(Gap::Skip))], All => Ends(&[("20240311T063000Z", "20240311T064500Z")]);
    "gap-hours-after-days", "March 10 00:30 EST is 05:30Z, and three elapsed hours give 04:30 EDT. Hours first would give 07:30Z",
        [ny!("20240309T003000", "DURATION:P1DT3H", DEFAULT)], All => Ends(&[("20240309T053000Z", "20240310T083000Z")]);
    "one-week", "noon on March 15 is EDT: 167 h",
        [ny!("20240308T120000", "DURATION:P1W", DEFAULT)], All => Ends(&[("20240308T170000Z", "20240315T160000Z")]);
    "daily-from-a-gap", "DTSTART 02:30 is missing and by −05:00 is 07:30Z. It is one of the two. March 11 02:30 is EDT, 06:30Z",
        [ny!("20240310T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=2", DEFAULT)], All => Ends(&[("20240310T073000Z", "20240310T083000Z"), ("20240311T063000Z", "20240311T073000Z")]);
    "daily-through-a-gap", "March 9 is EST, 07:30Z. March 10 is missing and by −05:00 is 07:30Z. March 11 is 06:30Z",
        [ny!("20240309T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=3", DEFAULT)], All
        => Ends(&[("20240309T073000Z", "20240309T083000Z"), ("20240310T073000Z", "20240310T083000Z"), ("20240311T063000Z", "20240311T073000Z")]);
    "daily-through-an-overlap", "the first 01:30 on November 3 is EDT, 05:30Z, and lasts one elapsed hour. November 4 is EST, 06:30Z",
        [ny!("20241102T013000", "DURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=3", DEFAULT)], All
        => Ends(&[("20241102T053000Z", "20241102T063000Z"), ("20241103T053000Z", "20241103T063000Z"), ("20241104T063000Z", "20241104T073000Z")]);
    "yearly-month-day", "BYMONTHDAY expands a year, and without BYMONTH that is the 15th of each month",
        [utc("DTSTART:20240115T120000Z\nDURATION:PT1H\nRRULE:FREQ=YEARLY;BYMONTHDAY=15;COUNT=3")], All
        => Ends(&[("20240115T120000Z", "20240115T130000Z"), ("20240215T120000Z", "20240215T130000Z"), ("20240315T120000Z", "20240315T130000Z")]);
    "24-hours-are-not-a-day", "PT24H is 86,400 elapsed seconds",
        [ny!("20240309T120000", "DURATION:PT24H", DEFAULT)], All => Ends(&[("20240309T170000Z", "20240310T170000Z")]);
    "second-pass-stays", "with no days nothing is resolved again",
        [ny!("20241103T013000", "DURATION:PT20M", LATER)], All => Ends(&[("20241103T063000Z", "20241103T065000Z")]);
    "dtend-in-overlap-later", "22:00 EDT is 02:00Z and the second 01:30 is 06:30Z",
        [ny!("20241102T220000", "DTEND;TZID=America/New_York:20241103T013000", LATER)], All => Ends(&[("20241103T020000Z", "20241103T063000Z")]);
    "dtend-in-gap-skip", "Skip names no instant, so §3.3.5: 07:30Z",
        [ny!("20240309T220000", "DTEND;TZID=America/New_York:20240310T023000", gap(Gap::Skip))], All => Ends(&[("20240310T030000Z", "20240310T073000Z")]);
    "dtend-in-gap-transition", "07:00Z",
        [ny!("20240309T220000", "DTEND;TZID=America/New_York:20240310T023000", TRANSITION)], All => Ends(&[("20240310T030000Z", "20240310T070000Z")]);
    "date-dtend-is-not-resolved", "midnight on March 10 is missing in Havana, but a DATE DTEND is a count of days, so its end is computed: 05:00Z",
        [date!("20240309", "DTEND;VALUE=DATE:20240310", HAV, STRICT)], All => Ends(&[("20240309T050000Z", "20240310T050000Z")]);
    "date-start-missing", "DTSTART itself fails",
        [date!("20240310", "", HAV, STRICT)], All => Fails(MissingTime);
    "date-both-midnights", "both starts have the date November 3",
        [date!("20241103", "", HAV, LITERAL)], All => Ends(&[("20241103T040000Z", "20241104T050000Z"), ("20241103T050000Z", "20241104T050000Z")]);
    "date-skipped-start", "March 9 ends at the missing midnight by −05:00. March 10 has no start and spends no COUNT",
        [date!("20240309", "RRULE:FREQ=DAILY;COUNT=2", HAV, gap(Gap::Skip))], All => Ends(&[("20240309T050000Z", "20240310T050000Z"), ("20240311T040000Z", "20240312T040000Z")]);
    "date-in-utc", "days of 86,400 seconds",
        [date!("20240309", "DURATION:P1W", "UTC", DEFAULT)], All => Ends(&[("20240309T000000Z", "20240316T000000Z")]);
    "floating-ten-hours", "no change in UTC",
        [include(Text("DTSTART:20240309T220000\nDTEND:20240310T080000"), "UTC", DEFAULT)], All => Ends(&[("20240309T220000Z", "20240310T080000Z")]);
    "floating-nine-hours", "the same text in New York: 03:00Z to 12:00Z",
        [include(Text("DTSTART:20240309T220000\nDTEND:20240310T080000"), NY, DEFAULT)], All => Ends(&[("20240310T030000Z", "20240310T120000Z")]);
    "utc-day", "a UTC day is 86,400 seconds",
        [utc("DTSTART:20240309T120000Z\nDURATION:P1DT1H")], All => Ends(&[("20240309T120000Z", "20240310T130000Z")]);
    "rdate-shares-the-length", "members include RDATE values: nine hours, measured at DTSTART",
        [ny!("20240309T220000", "DTEND;TZID=America/New_York:20240310T080000\nRDATE;TZID=America/New_York:20240601T120000", DEFAULT)], All
        => Ends(&[("20240310T030000Z", "20240310T120000Z"), ("20240601T160000Z", "20240602T010000Z")]);
    "excluded-dtstart-gives-the-length", "the length stays nine hours",
        [ny!("20240309T220000", "DTEND;TZID=America/New_York:20240310T080000\nRRULE:FREQ=DAILY;COUNT=2\nEXDATE;TZID=America/New_York:20240309T220000", DEFAULT)], All
        => Ends(&[("20240311T020000Z", "20240311T110000Z")]);
    "until-is-about-starts", "the last occurrence runs past UNTIL",
        [utc("DTSTART:20250101T090000Z\nDURATION:P3D\nRRULE:FREQ=DAILY;UNTIL=20250102T090000Z")], All => Ends(&[("20250101T090000Z", "20250104T090000Z"), ("20250102T090000Z", "20250105T090000Z")]);
    "attached-like-duration", "noon on March 10 is 16:00Z",
        [include(Attached("DTSTART;TZID=America/New_York:20240309T120000", 1, 0), NY, DEFAULT)], All => Ends(&[("20240309T170000Z", "20240310T160000Z")]);
    "attached-to-date", "two dates across the change: 47 h",
        [include(Attached("DTSTART;VALUE=DATE:20240309", 2, 0), NY, DEFAULT)], All => Ends(&[("20240309T050000Z", "20240311T040000Z")]);
    "attached-seconds-to-date", "a DATE schedule accepts whole days only",
        [include(Attached("DTSTART;VALUE=DATE:20240309", 0, 86_400), NY, DEFAULT)], All => Fails(Invalid);
    "attached-to-duration", "the plan has a length already",
        [include(Attached("DTSTART:20240309T120000Z\nDURATION:PT1H", 0, 60), "UTC", DEFAULT)], All => Fails(Invalid);
    "attached-to-dtend", "the plan has a length already",
        [include(Attached("DTSTART:20240309T120000Z\nDTEND:20240309T130000Z", 0, 60), "UTC", DEFAULT)], All => Fails(Invalid);
    "attached-zero", "an attached length is positive",
        [include(Attached("DTSTART:20240309T120000Z", 0, 0), "UTC", DEFAULT)], All => Fails(Invalid);
    "cron-without-length", "zero length",
        [include(Starts(&["20241103T040000Z"], 0, 0), NY, LITERAL)], All => Ends(&[("20241103T040000Z", "20241103T040000Z")]);
    "interval-with-nominal-length", "a Temporal interval ignores the zone for its start, 12:00Z, but its day is a day in New York: 07:00 EST to 07:00 EDT",
        [include(Starts(&["20240309T120000Z"], 1, 0), NY, LITERAL)], All => Ends(&[("20240309T120000Z", "20240310T110000Z")]);
    "end-is-the-last-second", "23:59:59Z on December 31, 9999 is supported",
        [utc("DTSTART:99991231T235958Z\nDURATION:PT1S")], All => Ends(&[("99991231T235958Z", "99991231T235959Z")]);
    "end-after-the-last-second", "the plan compiles and only the end is out of range",
        [utc("DTSTART:99991231T235958Z\nDURATION:PT2S")], All => Ends(&[("99991231T235958Z", "-")]);
    "dtend-after-the-last-second", "20:00 EST on December 31, 9999 is 01:00Z in the year 10000, and a written DTEND is resolved at compilation",
        [ny!("99991231T180000", "DTEND;TZID=America/New_York:99991231T200000", DEFAULT)], All => Fails(OutOfRange);
    "duration-after-the-last-second", "18:00 EST is 23:00Z. The same length as a DURATION compiles",
        [ny!("99991231T180000", "DURATION:PT2H", DEFAULT)], All => Ends(&[("99991231T230000Z", "-")]);
    "label-after-year-9999", "January 1, 10000 at 00:15 is outside the years, so it takes the offset of the last second, 0, although 23:15Z by +01:00 reads the same",
        [at!("Test/LastFold", "99991231T001500", "DURATION:P1D", DEFAULT)], All => Ends(&[("99991230T231500Z", "-")]);
    "label-before-year-1", "the first second reads 19:03:58 on December 31 of the year before, by −04:56:02. A day later is January 1 19:03:58, 24 h",
        [include(Starts(&["00010101T000000Z"], 1, 0), NY, DEFAULT)], All => Ends(&[("00010101T000000Z", "00010102T000000Z")]);
    "longest-dtend", "from the first to the last supported second",
        [utc("DTSTART:00010101T000000Z\nDTEND:99991231T235959Z")], All => Ends(&[("00010101T000000Z", "99991231T235959Z")]);
    "longest-seconds", "315,537,897,599 s",
        [utc("DTSTART:00010101T000000Z\nDURATION:PT315537897599S")], All => Ends(&[("00010101T000000Z", "99991231T235959Z")]);
    "longest-days-and-time", "3,652,058 × 86,400 + 86,399 = 315,537,897,599",
        [utc("DTSTART:00010101T000000Z\nDURATION:P3652058DT23H59M59S")], All => Ends(&[("00010101T000000Z", "99991231T235959Z")]);
    "attached-longest", "the same limit",
        [include(Attached("DTSTART:00010101T000000Z", 3_652_058, 86_399), "UTC", DEFAULT)], All => Ends(&[("00010101T000000Z", "99991231T235959Z")]);
    "attached-too-long-to-duration", "the length that exists is checked before the limit",
        [include(Attached("DTSTART:20240309T170000Z\nDURATION:PT1H", 0, 315_537_897_600), "UTC", DEFAULT)], All => Fails(Invalid);
    "attached-too-many-seconds-to-date", "seconds on a DATE schedule are checked before the limit",
        [include(Attached("DTSTART;VALUE=DATE:20240309", 0, 315_537_897_600), "UTC", DEFAULT)], All => Fails(Invalid);
    "dtend-at-the-start-instant", "02:30 is missing and by −05:00 is 07:30Z, and 03:30 EDT is 07:30Z too: the same instant, so no length",
        [ny!("20240310T023000", "DTEND;TZID=America/New_York:20240310T033000", DEFAULT)], All => Ends(&[("20240310T073000Z", "20240310T073000Z")]);
    "floating-dtend-at-the-start-instant", "the same in a projection zone",
        [include(Text("DTSTART:20240310T023000\nDTEND:20240310T033000"), NY, DEFAULT)], All => Ends(&[("20240310T073000Z", "20240310T073000Z")]);
    "attached-too-long", "one second more",
        [include(Attached("DTSTART:00010101T000000Z", 3_652_058, 86_400), "UTC", DEFAULT)], All => Fails(OutOfRange);
];

/// Windows, pages, cursors, sets and error policies.
pub const QUERIES: &[Case] = cases![
    "dense-rule", "every second from June 2 on",
        [utc("DTSTART:20240602T000000Z\nDURATION:PT1S\nRRULE:FREQ=SECONDLY")], Window("20240603T000000Z", "20240603T000002Z", 9, None)
        => Page(&[("20240603T000000Z", "20240603T000001Z"), ("20240603T000001Z", "20240603T000002Z")], None);
    "resume-from-before-everything", "a cursor before the window is accepted and changes nothing here",
        [utc("DTSTART:20240101T000000Z\nDURATION:PT3H30M\nRRULE:FREQ=HOURLY")], Window("20240102T123000Z", "20240102T130000Z", 9, Some("20240101T000000Z"))
        => Page(&[("20240102T100000Z", "20240102T133000Z"), ("20240102T110000Z", "20240102T143000Z"), ("20240102T120000Z", "20240102T153000Z")], None);
    "cursor-between-starts", "a cursor need not be a start",
        [utc("DTSTART:20240101T000000Z\nDURATION:PT3H30M\nRRULE:FREQ=HOURLY")], Window("20240102T123000Z", "20240102T130000Z", 9, Some("20240102T113000Z"))
        => Page(&[("20240102T120000Z", "20240102T153000Z")], None);
    "cursor-at-the-end", "at b",
        [utc("DTSTART:20240101T000000Z\nRRULE:FREQ=HOURLY")], Window("20240102T120000Z", "20240102T130000Z", 9, Some("20240102T130000Z")) => Fails(Cursor);
    "cursor-before-a-fractional-end", "13:00:00 is before 13:00:00.5, and nothing starts between them",
        [utc("DTSTART:20240101T000000Z\nRRULE:FREQ=HOURLY")], Window("20240102T120000Z", "20240102T130000.5Z", 9, Some("20240102T130000Z")) => Page(&[], None);
    "cursor-before-window-fault", "the cursor is checked first",
        [utc("DTSTART:20240101T000000Z\nRRULE:FREQ=HOURLY")], Window("20240102T130000Z", "20240102T120000Z", 9, Some("20240102T123000Z")) => Fails(Cursor);
    "reversed", "a > b",
        [utc("DTSTART:20240101T000000Z\nRRULE:FREQ=HOURLY")], Window("20240102T130000Z", "20240102T120000Z", 9, None) => Fails(RangeOrPageSize);
    "reversed-within-a-second", "the bounds are compared before they are rounded",
        [utc("DTSTART:20240101T000000Z\nRRULE:FREQ=HOURLY")], Window("20240102T120000.6Z", "20240102T120000.4Z", 9, None) => Fails(RangeOrPageSize);
    "empty-page-size", "zero items, also for an empty window",
        [utc("DTSTART:20240101T000000Z\nRRULE:FREQ=HOURLY")], Window("20240102T120000Z", "20240102T120000Z", 0, None) => Fails(RangeOrPageSize);
    "largest-page", "65,536 items are allowed",
        [utc("DTSTART:20240101T000000Z")], Window("20240101T000000Z", "20240101T000001Z", 65_536, None) => Page(&[("20240101T000000Z", "20240101T000000Z")], None);
    "page-too-large", "one more, checked before the empty window",
        [utc("DTSTART:20240101T000000Z")], Window("20240101T000000Z", "20240101T000000Z", 65_537, None) => Fails(InputLimit);
    "reversed-page-too-large", "the window is checked before the bound on items",
        [utc("DTSTART:20240101T000000Z")], Window("20240101T000001Z", "20240101T000000Z", 65_537, None) => Fails(RangeOrPageSize);
    "full-last-page", "two items fill the page and nothing follows",
        [utc("DTSTART:20250101T090000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=2")], Window("20250101T093000Z", "20250109T000000Z", 2, None)
        => Page(&[("20250101T090000Z", "20250101T100000Z"), ("20250102T090000Z", "20250102T100000Z")], None);
    "25-hour-day-in-progress", "November 3 lasts until 05:00Z. Adding 24 h to its start would miss it",
        [date!("20241101", "RRULE:FREQ=DAILY", NY, DEFAULT)], Window("20241104T043000Z", "20241104T044500Z", 9, None) => Page(&[("20241103T040000Z", "20241104T050000Z")], None);
    "23-hour-day-is-over", "March 10 ended at 04:00Z and March 11 began",
        [date!("20240301", "RRULE:FREQ=DAILY", NY, DEFAULT)], Window("20240311T043000Z", "20240311T044500Z", 9, None) => Page(&[("20240311T040000Z", "20240312T040000Z")], None);
    "long-event-spans-the-window", "it starts years before and ends years after",
        [utc("DTSTART:20000101T000000Z\nDURATION:P20000D")], Window("20240311T043000Z", "20240311T044500Z", 9, None) => Page(&[("20000101T000000Z", "20541004T000000Z")], None);
    "zero-by-maximum-at-start", "the end in Apia falls back to the start, 09:00Z",
        [at!("Pacific/Apia", "20111229T230000", "DURATION:P1D", BACKWARD)], Window("20111230T090000Z", "20111230T090001Z", 9, None) => Page(&[("20111230T090000Z", "20111230T090000Z")], None);
    "zero-by-maximum-after-start", "nothing is in progress a second later",
        [at!("Pacific/Apia", "20111229T230000", "DURATION:P1D", BACKWARD)], Window("20111230T090001Z", "20111230T100000Z", 9, None) => Page(&[], None);
    "last-second-excluded", "a window that ends at the last second does not contain it",
        [utc("DTSTART:99991231T235959Z")], Window("99991231T235958Z", "99991231T235959Z", 9, None) => Page(&[], None);
    "last-second-included", "a fractional end inside it does",
        [utc("DTSTART:99991231T235959Z")], Window("99991231T235959Z", "99991231T235959.5Z", 9, None) => Page(&[("99991231T235959Z", "99991231T235959Z")], None);
    "window-at-the-first-second", "the lower bound is clamped to the first second",
        [utc("DTSTART:00010101T000000Z\nDURATION:P1D")], Window("00010101T000000Z", "00010101T000001Z", 9, None) => Page(&[("00010101T000000Z", "00010102T000000Z")], None);
    "out-of-range-not-met", "the window ends before the start whose end is out of range",
        [utc("DTSTART:99991230T230000Z\nDURATION:PT2H\nRRULE:FREQ=DAILY")], Window("99991231T000000Z", "99991231T230000Z", 9, None) => Page(&[("99991230T230000Z", "99991231T010000Z")], None);
    "error-after-the-window", "02:30 on March 10 projects to 06:30Z and 07:30Z, both after the window",
        [ny!("20240301T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY", STRICT)], Window("20240309T000000Z", "20240310T000000Z", 9, None) => Page(&[("20240309T073000Z", "20240309T083000Z")], None);
    "error-at-the-end-of-the-window", "06:30Z is not before b",
        [ny!("20240301T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY", STRICT)], Window("20240310T000000Z", "20240310T063000Z", 9, None) => Page(&[], None);
    "error-in-the-window", "06:30Z is before b",
        [ny!("20240301T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY", STRICT)], Window("20240310T000000Z", "20240310T063001Z", 9, None) => Fails(MissingTime);
    "error-before-the-window", "the search begins at 08:29:59Z − 1 h + 1 s = 07:30:00Z, the later projection",
        [ny!("20240301T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY", STRICT)], Window("20240310T082959Z", "20240310T120000Z", 9, None) => Fails(MissingTime);
    "error-before-the-search", "the search begins at 07:30:01Z",
        [ny!("20240301T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY", STRICT)], Window("20240310T083000Z", "20240310T120000Z", 9, None) => Page(&[], None);
    "error-before-a-nominal-search", "V is one hour: March 11 08:30:00Z − 24 h − 1 h + 1 s is March 10 07:30:01Z",
        [ny!("20240301T023000", "DURATION:P1D\nRRULE:FREQ=DAILY", STRICT)], Window("20240311T083000Z", "20240311T090000Z", 9, None) => Page(&[("20240311T063000Z", "20240312T063000Z")], None);
    "error-inside-a-nominal-search", "one second earlier the search begins at 07:30:00Z",
        [ny!("20240301T023000", "DURATION:P1D\nRRULE:FREQ=DAILY", STRICT)], Window("20240311T082959Z", "20240311T090000Z", 9, None) => Fails(MissingTime);
    "error-after-the-lookahead", "March 8 is the item and March 9 the lookahead, where the search stops",
        [ny!("20240301T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY", STRICT)], Window("20240308T000000Z", "20240312T000000Z", 1, None) => Page(&[("20240308T073000Z", "20240308T083000Z")], Some("20240308T073000Z"));
    "error-before-the-lookahead", "with two items the lookahead is March 11, beyond the missing label",
        [ny!("20240301T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY", STRICT)], Window("20240308T000000Z", "20240312T000000Z", 2, None) => Fails(MissingTime);
    "error-before-the-cursor", "the search begins after the cursor, March 10 08:00Z",
        [ny!("20240301T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY", STRICT)], Window("20240308T000000Z", "20240312T000000Z", 2, Some("20240310T080000Z")) => Page(&[("20240311T063000Z", "20240311T073000Z")], None);
    "error-between-the-projections", "01:30 projects to 05:30Z and 06:30Z, and the closed span meets a window between them",
        [ny!("20241101T013000", "RRULE:FREQ=DAILY", STRICT)], Window("20241103T060000Z", "20241103T061500Z", 9, None) => Fails(RepeatedTime);
    "error-after-the-later-projection", "06:30:01Z is past the span",
        [ny!("20241101T013000", "RRULE:FREQ=DAILY", STRICT)], Window("20241103T063001Z", "20241103T070000Z", 9, None) => Page(&[], None);
    "end-of-start", "nine hours",
        [ny!("20240309T220000", "DTEND;TZID=America/New_York:20240310T080000\nRRULE:FREQ=DAILY", DEFAULT)], EndOf("20240311T020000Z") => End(Some("20240311T110000Z"));
    "end-of-no-start", "a time inside an event is not a start",
        [ny!("20240309T220000", "DTEND;TZID=America/New_York:20240310T080000\nRRULE:FREQ=DAILY", DEFAULT)], EndOf("20240311T030000Z") => End(None);
    "end-of-excluded", "an excluded start is not a start",
        [utc("DTSTART:20250101T090000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20250102T090000Z")], EndOf("20250102T090000Z") => End(None);
    "end-of-out-of-range", "it is reported here",
        [utc("DTSTART:99991231T235958Z\nDURATION:PT2S")], EndOf("99991231T235958Z") => Fails(OutOfRange);
    "set-one-is-over", "the short one ended at 10:00, but the occurrence has the later end",
        [utc("DTSTART:20250101T090000Z\nDURATION:PT1H"), utc("DTSTART:20250101T090000Z\nDURATION:PT3H")], Window("20250101T110000Z", "20250101T113000Z", 9, None) => Page(&[("20250101T090000Z", "20250101T120000Z")], None);
    "set-of-zones", "the same start, 17:00Z on March 9. A day ends in New York at 16:00Z and in UTC at 17:00Z",
        [ny!("20240309T120000", "DURATION:P1D", DEFAULT), utc("DTSTART:20240309T170000Z\nDURATION:P1D")], All => Ends(&[("20240309T170000Z", "20240310T170000Z")]);
    "set-with-a-start-alone", "the member of zero length adds only its own start",
        [utc("DTSTART:20250101T090000Z\nDURATION:PT1H"), include(Starts(&["20250101T090000Z", "20250101T093000Z"], 0, 0), "UTC", LITERAL)], All
        => Ends(&[("20250101T090000Z", "20250101T100000Z"), ("20250101T093000Z", "20250101T093000Z")]);
    "set-exclusion-by-start", "the excluded member covers January 1 and 2 with its length, but only its start on January 1 counts",
        [utc("DTSTART:20250101T090000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=3"), exclude(Text("DTSTART:20250101T090000Z\nDURATION:P2D"))], All
        => Ends(&[("20250102T090000Z", "20250102T100000Z"), ("20250103T090000Z", "20250103T100000Z")]);
    "set-exclusion-wins", "two members include the start and one excludes it",
        [utc("DTSTART:20250101T090000Z\nDURATION:PT1H"), utc("DTSTART:20250101T090000Z\nDURATION:PT2H"), exclude(Text("DTSTART:20250101T090000Z"))], All => Ends(&[]);
    "set-out-of-range", "the latest of the two ends is out of range",
        [utc("DTSTART:99991231T235958Z\nDURATION:PT1S"), utc("DTSTART:99991231T235958Z\nDURATION:PT2S")], All => Ends(&[("99991231T235958Z", "-")]);
    "set-window-from-each-lower-bound", "the long member began on January 1, far before the short one's bound",
        [utc("DTSTART:20250101T000000Z\nDURATION:P9D"), utc("DTSTART:20250101T060000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY")], Window("20250105T063000Z", "20250105T064000Z", 9, None)
        => Page(&[("20250101T000000Z", "20250110T000000Z"), ("20250105T060000Z", "20250105T070000Z")], None);
    "two-faults-end-first", "November 6 01:30 EDT is 05:30Z, and 60 days later is January 5. The repeated 01:30 on November 7 comes after it",
        [ny!("99991106T013000", "DURATION:P60D\nRRULE:FREQ=DAILY", STRICT)], Window("99991106T000000Z", "99991108T000000Z", 9, None) => Fails(OutOfRange);
    "two-faults-label-first", "54 days after November 6 is December 30. The next start, November 8, would end on January 1, but November 7 comes before it",
        [ny!("99991106T013000", "DURATION:P54D\nRRULE:FREQ=DAILY", STRICT)], Window("99991106T000000Z", "99991109T000000Z", 9, None) => Fails(RepeatedTime);
    "earliest-label-missing", "March 10 02:30 comes before November 3 01:30",
        [ny!("20240309T003000", "RRULE:FREQ=HOURLY", STRICT)], Window("20240309T000000Z", "20241104T000000Z", 65_536, None) => Fails(MissingTime);
    "earliest-label-repeated", "November 3, 2024 01:30 comes before March 9, 2025 02:30",
        [ny!("20241102T003000", "RRULE:FREQ=HOURLY", STRICT)], Window("20241102T000000Z", "20250310T000000Z", 65_536, None) => Fails(RepeatedTime);
    "label-at-the-lookahead", "00:30 EST, 05:30Z, is the item and 01:30, 06:30Z, the lookahead. The search ends before it, and the missing 02:30 projects first to 06:30Z, so it is not met",
        [ny!("20240309T003000", "RRULE:FREQ=HOURLY", STRICT)], Window("20240310T050000Z", "20240310T120000Z", 1, None) => Page(&[("20240310T053000Z", "20240310T053000Z")], Some("20240310T053000Z"));
    "label-after-the-lookahead", "23:30 is the item and 00:30, 05:30Z, the lookahead, before 06:30Z",
        [ny!("20240309T003000", "RRULE:FREQ=HOURLY", STRICT)], Window("20240310T040000Z", "20240310T120000Z", 1, None) => Page(&[("20240310T043000Z", "20240310T043000Z")], Some("20240310T043000Z"));
    "counted-error-before-the-window", "COUNT passes the missing March 10",
        [ny!("20240309T023000", "RRULE:FREQ=DAILY;COUNT=5", STRICT)], Window("20240312T000000Z", "20240313T000000Z", 9, None) => Fails(MissingTime);
    "uncounted-error-before-the-window", "without COUNT nothing before the window is read",
        [ny!("20240309T023000", "RRULE:FREQ=DAILY", STRICT)], Window("20240312T000000Z", "20240313T000000Z", 9, None) => Page(&[("20240312T063000Z", "20240312T063000Z")], None);
    "counted-error-before-the-cursor", "the count passes it on every page",
        [ny!("20240309T023000", "RRULE:FREQ=DAILY;COUNT=5", STRICT)], Window("20240309T000000Z", "20240313T000000Z", 9, Some("20240311T063000Z")) => Fails(MissingTime);
    "counted-error-after-the-window", "06:30Z is not before b",
        [ny!("20240309T023000", "RRULE:FREQ=DAILY;COUNT=5", STRICT)], Window("20240309T000000Z", "20240310T063000Z", 9, None) => Page(&[("20240309T073000Z", "20240309T073000Z")], None);
    "count-ends-before-the-error", "COUNT=1 ends on March 9, so March 10 is no label of the rule",
        [ny!("20240309T023000", "RRULE:FREQ=DAILY;COUNT=1", STRICT)], Window("20240312T000000Z", "20240313T000000Z", 9, None) => Page(&[], None);
    "until-before-the-error", "the missing March 10 projects to 06:30Z and 07:30Z, both after UNTIL, so it is no label of the rule",
        [ny!("20240308T023000", "RRULE:FREQ=DAILY;UNTIL=20240310T062959Z", STRICT)], Window("20240310T000000Z", "20240311T000000Z", 9, None) => Page(&[], None);
    "until-at-the-error", "UNTIL is inclusive, so the instants of the rule reach the closed span",
        [ny!("20240308T023000", "RRULE:FREQ=DAILY;UNTIL=20240310T063000Z", STRICT)], Window("20240310T000000Z", "20240311T000000Z", 9, None) => Fails(MissingTime);
    "until-clips-the-span", "the span of March 10 is 06:30Z to 07:30Z and ends at UNTIL, 06:30:00Z, before the window",
        [ny!("20240308T023000", "RRULE:FREQ=DAILY;UNTIL=20240310T063000Z", STRICT)], Window("20240310T063001Z", "20240311T000000Z", 9, None) => Page(&[], None);
    "until-clips-a-repeated-label", "01:30 on November 3 projects to 05:30Z and 06:30Z, and its span ends at UNTIL",
        [ny!("20241101T013000", "RRULE:FREQ=DAILY;UNTIL=20241103T060000Z", STRICT)], Window("20241103T060001Z", "20241103T070000Z", 9, None) => Page(&[], None);
    "until-inside-a-repeated-span", "the window begins at UNTIL, the last second of the span",
        [ny!("20241101T013000", "RRULE:FREQ=DAILY;UNTIL=20241103T060000Z", STRICT)], Window("20241103T060000Z", "20241103T070000Z", 9, None) => Fails(RepeatedTime);
    "local-until-does-not-clip", "02:30 is before the local UNTIL, 12:00, so the whole span counts, through 07:30Z",
        [include(Text("DTSTART:20240308T023000\nRRULE:FREQ=DAILY;UNTIL=20240310T120000"), NY, STRICT)], Window("20240310T073000Z", "20240310T080000Z", 9, None) => Fails(MissingTime);
    "local-until-inside-the-gap", "02:30 is before 02:45, so the label counts, through 07:30Z. That 02:45 by −04:00 is 06:45Z, before the window, does not matter",
        [include(Text("DTSTART:20240308T023000\nRRULE:FREQ=DAILY;UNTIL=20240310T024500"), NY, STRICT)], Window("20240310T070000Z", "20240310T080000Z", 9, None) => Fails(MissingTime);
    "local-until-after-the-gap", "02:30 is before 03:00, so the label counts, through 07:30Z. That 03:00 EDT is 07:00Z, before the window, does not matter",
        [include(Text("DTSTART:20240308T023000\nRRULE:FREQ=DAILY;UNTIL=20240310T030000"), NY, STRICT)], Window("20240310T071000Z", "20240310T080000Z", 9, None) => Fails(MissingTime);
    "local-until-at-a-repeated-label", "01:30 is not after 01:30, so the label counts, through 06:30Z. That the first 01:30 is 05:30Z does not matter",
        [include(Text("DTSTART:20241101T013000\nRRULE:FREQ=DAILY;UNTIL=20241103T013000"), NY, STRICT)], Window("20241103T060000Z", "20241103T070000Z", 9, None) => Fails(RepeatedTime);
    "local-until-before-the-label", "02:30 is after the local UNTIL, 02:00",
        [include(Text("DTSTART:20240308T023000\nRRULE:FREQ=DAILY;UNTIL=20240310T020000"), NY, STRICT)], Window("20240310T000000Z", "20240311T000000Z", 9, None) => Page(&[], None);
    "end-of-after-until", "the span ends at UNTIL, 06:30:00Z, so 07:00Z is only no start",
        [ny!("20240308T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY;UNTIL=20240310T063000Z", STRICT)], EndOf("20240310T070000Z") => End(None);
    "cursor-before-the-later-projection", "the search begins at 07:30:00Z, inside the closed span",
        [ny!("20240309T023000", "RRULE:FREQ=DAILY", STRICT)], Window("20240310T000000Z", "20240312T000000Z", 9, Some("20240310T072959Z")) => Fails(MissingTime);
    "cursor-at-the-later-projection", "the search begins at 07:30:01Z",
        [ny!("20240309T023000", "RRULE:FREQ=DAILY", STRICT)], Window("20240310T000000Z", "20240312T000000Z", 9, Some("20240310T073000Z")) => Page(&[("20240311T063000Z", "20240311T063000Z")], None);
    "cursor-at-the-last-second", "nothing is left between 07:00Z and b, so the span from 06:30Z to 07:30Z has no part in it",
        [ny!("20240309T023000", "RRULE:FREQ=DAILY", STRICT)], Window("20240310T000000Z", "20240310T070000Z", 9, Some("20240310T065959Z")) => Page(&[], None);
    "counted-cursor-at-the-last-second", "nothing is searched, so the count is not needed either",
        [ny!("20240309T023000", "RRULE:FREQ=DAILY;COUNT=5", STRICT)], Window("20240312T000000Z", "20240313T000000Z", 9, Some("20240312T235959Z")) => Page(&[], None);
    "end-of-inside-the-span", "`matches` fails anywhere from 06:30Z through 07:30Z",
        [ny!("20240309T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY", STRICT)], EndOf("20240310T070000Z") => Fails(MissingTime);
    "end-of-before-the-span", "06:29:59Z is no start",
        [ny!("20240309T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY", STRICT)], EndOf("20240310T062959Z") => End(None);
    "end-of-at-the-later-projection", "the span is closed",
        [ny!("20240309T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY", STRICT)], EndOf("20240310T073000Z") => Fails(MissingTime);
    "end-of-after-the-span", "March 12 02:30 EDT is 06:30Z, and one hour follows",
        [ny!("20240309T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY", STRICT)], EndOf("20240312T063000Z") => End(Some("20240312T073000Z"));
    "end-of-counted", "the count passes March 10",
        [ny!("20240309T023000", "DURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=5", STRICT)], EndOf("20240312T063000Z") => Fails(MissingTime);
    "end-of-a-start-at-the-first-projection", "01:15 EST is 06:15Z, a start, so 06:15Z is the cutoff. The missing 02:15 projects first to 06:15Z, which is not before it. One hour follows",
        [ny!("20240310T001500", "DURATION:PT1H\nRRULE:FREQ=HOURLY", STRICT)], EndOf("20240310T061500Z") => End(Some("20240310T071500Z"));
    "end-of-an-excluded-start-at-the-first-projection", "without 01:15 nothing starts at 06:15Z, so the whole second counts, and the span of 02:15 begins in it",
        [ny!("20240310T001500", "DURATION:PT1H\nRRULE:FREQ=HOURLY\nEXDATE;TZID=America/New_York:20240310T011500", STRICT)], EndOf("20240310T061500Z") => Fails(MissingTime);
    "end-of-a-start-at-the-later-projection", "03:15 EDT is 07:15Z, a start. The missing 02:15 projects first to 06:15Z, before that cutoff, and its closed span reaches 07:15Z",
        [ny!("20240310T001500", "DURATION:PT1H\nRRULE:FREQ=HOURLY", STRICT)], EndOf("20240310T071500Z") => Fails(MissingTime);
    "end-of-a-start-a-second-after-the-first-projection", "the RDATE 01:15 EST is 06:15Z, a start and the cutoff. The missing 02:14:59 of the rule projects first to 06:14:59Z, one second before it, and its span reaches 07:14:59Z",
        [ny!("20240309T021459", "DURATION:PT1H\nRRULE:FREQ=DAILY\nRDATE;TZID=America/New_York:20240310T011500", STRICT)], EndOf("20240310T061500Z") => Fails(MissingTime);
    "end-of-uncounted-after-the-span", "08:15 EDT is 12:15Z, five hours after the span of 02:15",
        [ny!("20240310T001500", "DURATION:PT1H\nRRULE:FREQ=HOURLY", STRICT)], EndOf("20240310T121500Z") => End(Some("20240310T131500Z"));
    "end-of-counted-at-the-first-projection", "06:15Z is a start and the cutoff, which is not after the first projection of the missing 02:15. The count has reached 01:15",
        [ny!("20240310T001500", "DURATION:PT1H\nRRULE:FREQ=HOURLY;COUNT=100", STRICT)], EndOf("20240310T061500Z") => End(Some("20240310T071500Z"));
    "end-of-counted-after-the-span", "with COUNT the span begins at DTSTART, and after the rejected 02:15 the count is undefined",
        [ny!("20240310T001500", "DURATION:PT1H\nRRULE:FREQ=HOURLY;COUNT=100", STRICT)], EndOf("20240310T121500Z") => Fails(MissingTime);
    "end-of-a-count-that-stops-before-the-label", "00:15 and 01:15 use up the count, so it does not reach the missing 02:15, and nothing starts at 07:15Z",
        [ny!("20240310T001500", "DURATION:PT1H\nRRULE:FREQ=HOURLY;COUNT=2", STRICT)], EndOf("20240310T071500Z") => End(None);
    "end-of-a-count-that-reaches-the-label", "the missing 02:15 is the third label, and 08:15Z is after its first projection",
        [ny!("20240310T001500", "DURATION:PT1H\nRRULE:FREQ=HOURLY;COUNT=3", STRICT)], EndOf("20240310T081500Z") => Fails(MissingTime);
    "end-of-at-the-last-second", "59 seconds after 23:59:00 is the last supported second",
        [utc("DTSTART:99991231T235900Z\nDURATION:PT59S")], EndOf("99991231T235900Z") => End(Some("99991231T235959Z"));
    "set-error-in-a-member", "the other member has no missing label",
        [ny!("20240308T023000", "RRULE:FREQ=DAILY", STRICT), utc("DTSTART:20240301T120000Z\nRRULE:FREQ=DAILY")], Window("20240310T000000Z", "20240311T000000Z", 9, None) => Fails(MissingTime);
    "set-error-before-the-member's-bound", "the zero-length member is read from March 12 on, although the other began on March 11",
        [ny!("20240308T023000", "RRULE:FREQ=DAILY", STRICT), utc("DTSTART:20240311T120000Z\nDURATION:P2D")], Window("20240312T000000Z", "20240312T120000Z", 9, None)
        => Page(&[("20240311T120000Z", "20240313T120000Z"), ("20240312T063000Z", "20240312T063000Z")], None);
    "set-error-after-the-member's-bound", "with two days it is read from March 12 − 48 h − 1 h + 1 s = March 9 23:00:01Z",
        [ny!("20240308T023000", "DURATION:P2D\nRRULE:FREQ=DAILY", STRICT), utc("DTSTART:20240311T120000Z\nDURATION:P2D")], Window("20240312T000000Z", "20240312T120000Z", 9, None) => Fails(MissingTime);
    "set-error-after-the-lookahead", "March 8 07:30Z and 23:00Z are the items and March 9 07:30Z the lookahead. No member is read as far as March 10 06:30Z",
        [ny!("20240308T023000", "RRULE:FREQ=DAILY", STRICT), utc("DTSTART:20240308T230000Z\nRRULE:FREQ=DAILY;COUNT=2")], Window("20240308T000000Z", "20240312T000000Z", 2, None)
        => Page(&[("20240308T073000Z", "20240308T073000Z"), ("20240308T230000Z", "20240308T230000Z")], Some("20240308T230000Z"));
    "set-error-before-a-member's-next", "the lookahead is March 9 23:00Z of the second member. The merge knows that only after it reads the next start of the first, March 11",
        [ny!("20240308T023000", "RRULE:FREQ=DAILY", STRICT), utc("DTSTART:20240308T230000Z\nRRULE:FREQ=DAILY;COUNT=2")], Window("20240308T000000Z", "20240312T000000Z", 3, None) => Fails(MissingTime);
    "set-error-after-an-excluded-start", "March 9 07:30Z is excluded, so the lookahead is March 11, past the missing label",
        [ny!("20240308T023000", "RRULE:FREQ=DAILY", STRICT), exclude(Text("DTSTART:20240309T073000Z"))], Window("20240308T000000Z", "20240312T000000Z", 1, None) => Fails(MissingTime);
    "set-excluded-member-fails", "07:00Z is inside the closed span of the missing label",
        [utc("DTSTART:20240310T070000Z"), excluded(ny!("20240308T023000", "RRULE:FREQ=DAILY", STRICT))], Window("20240310T000000Z", "20240311T000000Z", 9, None) => Fails(MissingTime);
    "set-excluded-member-is-not-asked", "08:00Z is the only start that is tested, and it is past the span",
        [utc("DTSTART:20240310T080000Z"), excluded(ny!("20240308T023000", "RRULE:FREQ=DAILY", STRICT))], Window("20240310T000000Z", "20240311T000000Z", 9, None) => Page(&[("20240310T080000Z", "20240310T080000Z")], None);
    "set-excluded-member-is-not-asked-after-the-lookahead", "the merge stops at March 9, so it never tests March 10 07:00Z",
        [utc("DTSTART:20240308T120000Z\nRDATE:20240309T120000Z,20240310T070000Z"), excluded(ny!("20240308T023000", "RRULE:FREQ=DAILY", STRICT))], Window("20240308T100000Z", "20240311T000000Z", 1, None)
        => Page(&[("20240308T120000Z", "20240308T120000Z")], Some("20240308T120000Z"));
    "set-excluded-counted-member-fails", "its count passes March 10 before it can answer for March 12",
        [utc("DTSTART:20240312T000000Z"), excluded(ny!("20240308T023000", "RRULE:FREQ=DAILY;COUNT=9", STRICT))], Window("20240312T000000Z", "20240313T000000Z", 9, None) => Fails(MissingTime);
    "set-label-before-an-unreportable-end", "the first member stops at November 6 06:00Z, whose end is in January. To know that this start is next, the second is read up to November 8, past the repeated November 7",
        [utc("DTSTART:99991106T060000Z\nDURATION:P60D"), ny!("99991106T013000", "RRULE:FREQ=DAILY", STRICT)], Window("99991106T000000Z", "99991109T000000Z", 9, None) => Fails(RepeatedTime);
    "set-unreportable-end-before-a-label", "the second member ends with November 6 05:30Z",
        [utc("DTSTART:99991106T060000Z\nDURATION:P60D"), ny!("99991106T013000", "RRULE:FREQ=DAILY;COUNT=1", STRICT)], Window("99991106T000000Z", "99991109T000000Z", 9, None) => Fails(OutOfRange);
    "set-stops-at-an-unreportable-end", "both start on November 6 at 05:30Z, and the later end is in January. The second member is read no further, so November 7 does not count",
        [utc("DTSTART:99991106T053000Z\nDURATION:P60D"), ny!("99991106T013000", "RRULE:FREQ=DAILY", STRICT)], Window("99991106T000000Z", "99991109T000000Z", 9, None) => Fails(OutOfRange);
    "set-two-members-fail", "one has the missing March 10 and the other the repeated November 3",
        [ny!("20240308T023000", "RRULE:FREQ=DAILY", STRICT), ny!("20241101T013000", "RRULE:FREQ=DAILY", STRICT)], Window("20240308T000000Z", "20241104T000000Z", 65_536, None) => Fails(MissingTime);
];

/// The examples of "UTC values on a zoned start" and "RDATE with periods". The other
/// implementations are not asked for them.
pub const PERIODS: &[Case] = cases![
    // "Period examples". New Year noon is 17:00Z and has no length.
    "period-two-times", "18:00 and 19:30 EDT",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T180000/20240604T193000"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240604T220000Z", "20240604T233000Z")]);
    "period-duration", "90 minutes after 18:00 EDT",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T180000/PT1H30M"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240604T220000Z", "20240604T233000Z")]);
    "period-utc-two-times", "both are instants",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD:20240604T220000Z/20240604T233000Z"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240604T220000Z", "20240604T233000Z")]);
    "period-utc-duration", "90 minutes after 22:00Z",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD:20240604T220000Z/PT1H30M"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240604T220000Z", "20240604T233000Z")]);
    "period-noon-to-noon-march", "noon EST is 17:00Z and noon EDT 16:00Z, 23 h",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240309T120000/20240310T120000"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240309T170000Z", "20240310T160000Z")]);
    "period-one-day-march", "noon of the next day, 23 h",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240309T120000/P1D"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240309T170000Z", "20240310T160000Z")]);
    "period-utc-one-day-march", "the day is counted in New York, 23 h",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD:20240309T170000Z/P1D"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240309T170000Z", "20240310T160000Z")]);
    "period-24-hours-march", "86,400 elapsed seconds",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240309T120000/PT24H"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240309T170000Z", "20240310T170000Z")]);
    "period-noon-to-noon-november", "noon EDT is 16:00Z and noon EST 17:00Z, 25 h",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20241102T120000/20241103T120000"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20241102T160000Z", "20241103T170000Z")]);
    "period-one-day-november", "noon of the next day, 25 h",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20241102T120000/P1D"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20241102T160000Z", "20241103T170000Z")]);
    "period-utc-one-day-november", "the day is counted in New York, 25 h",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD:20241102T160000Z/P1D"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20241102T160000Z", "20241103T170000Z")]);
    "period-24-hours-november", "86,400 elapsed seconds",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20241102T120000/PT24H"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20241102T160000Z", "20241103T160000Z")]);
    "period-one-day-in-utc", "a day of a UTC event has 86,400 seconds",
        [include(Text("DTSTART:20240101T170000Z\nRDATE;VALUE=PERIOD:20240309T170000Z/P1D"), "UTC", DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240309T170000Z", "20240310T170000Z")]);
    "period-both-lengths-march", "the later end: 24 h are 17:00Z and the day ends at 16:00Z",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240309T120000/PT24H,20240309T120000/P1D"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240309T170000Z", "20240310T170000Z")]);
    "period-both-lengths-november", "the later end: 24 h are 16:00Z and the day ends at 17:00Z",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20241102T120000/PT24H,20241102T120000/P1D"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20241102T160000Z", "20241103T170000Z")]);
    "period-start-in-gap", "02:30 by −05:00 is 07:30Z",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240310T023000/PT1H"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240310T073000Z", "20240310T083000Z")]);
    "period-start-in-gap-skip", "the label is skipped, and the period with it",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240310T023000/PT1H"), NY, gap(Gap::Skip))], All => Ends(&[("20240101T170000Z", "20240101T170000Z")]);
    "period-start-in-gap-error", "a written start",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240310T023000/PT1H"), NY, gap(Gap::Reject))], All => Fails(MissingTime);
    "period-end-in-gap", "22:00 EST is 03:00Z, and 02:30 by −05:00 is 07:30Z",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240309T220000/20240310T023000"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240310T030000Z", "20240310T073000Z")]);
    "period-end-in-gap-error", "a written end",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240309T220000/20240310T023000"), NY, gap(Gap::Reject))], All => Fails(MissingTime);
    "period-computed-end-in-gap-error", "four hours and a half after 03:00Z, and nothing is resolved",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240309T220000/PT4H30M"), NY, gap(Gap::Reject))], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240310T030000Z", "20240310T073000Z")]);
    "period-end-before-a-start-in-gap", "03:15 EDT is 07:15Z, before 07:30Z",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240310T023000/20240310T031500"), NY, DEFAULT)], All => Fails(Invalid);
    "period-end-before-an-excluded-start", "a period is checked whether or not an EXDATE removes its start",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240310T023000/20240310T031500\nEXDATE;TZID=America/New_York:20240310T023000"), NY, DEFAULT)], All => Fails(Invalid);
    "period-end-before-a-skipped-start", "or a policy skips it",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240310T023000/20240310T031500"), NY, gap(Gap::Skip))], All => Fails(Invalid);
    "period-skipped-with-a-later-end", "04:00 EDT is 08:00Z, after 07:30Z. The start is skipped",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240310T023000/20240310T040000"), NY, gap(Gap::Skip))], All => Ends(&[("20240101T170000Z", "20240101T170000Z")]);
    "period-two-passes", "R(01:30) is 05:30Z and 02:30 EST is 07:30Z: two hours for both",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20241103T013000/20241103T023000"), NY, fold(Fold::Both))], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20241103T053000Z", "20241103T073000Z"), ("20241103T063000Z", "20241103T083000Z")]);
    "period-two-passes-one-day", "both read 01:30, and 01:30 on November 4 is 06:30Z",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20241103T013000/P1D"), NY, fold(Fold::Both))], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20241103T053000Z", "20241104T063000Z"), ("20241103T063000Z", "20241104T063000Z")]);
    "period-second-pass", "an instant, one hour",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD:20241103T063000Z/PT1H"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20241103T063000Z", "20241103T073000Z")]);
    "period-floating-in-new-york", "01:30 EST is 06:30Z and 03:30 EDT 07:30Z",
        [include(Text("DTSTART:20240101T120000\nRDATE;VALUE=PERIOD:20240310T013000/20240310T033000"), NY, DEFAULT)], All => Ends(&[("20240101T170000Z", "20240101T170000Z"), ("20240310T063000Z", "20240310T073000Z")]);
    "period-floating-in-london", "London is on UTC until March 31",
        [include(Text("DTSTART:20240101T120000\nRDATE;VALUE=PERIOD:20240310T013000/20240310T033000"), LON, DEFAULT)], All => Ends(&[("20240101T120000Z", "20240101T120000Z"), ("20240310T013000Z", "20240310T033000Z")]);
    "period-list-of-the-rfc", "the list of §3.8.5.2 beside an event of one hour",
        [include(Text("DTSTART:19960402T010000Z\nDURATION:PT1H\nRDATE;VALUE=PERIOD:19960403T020000Z/19960403T040000Z,19960404T010000Z/PT3H"), "UTC", DEFAULT)], All => Ends(&[("19960402T010000Z", "19960402T020000Z"), ("19960403T020000Z", "19960403T040000Z"), ("19960404T010000Z", "19960404T040000Z")]);
    // The noon series of "RDATE with periods": June 3, 4 and 5 from 16:00Z to 17:00Z.
    "noon-evening-period", "six in the evening is 22:00Z, and COUNT does not see it",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T180000/PT1H"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T170000Z"), ("20240604T220000Z", "20240604T230000Z"), ("20240605T160000Z", "20240605T170000Z")]);
    "noon-shorter-period", "the period decides, also if it is shorter",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T120000/PT30M"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T163000Z"), ("20240605T160000Z", "20240605T170000Z")]);
    "noon-longer-period", "COUNT is not refilled",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T120000/PT2H"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T180000Z"), ("20240605T160000Z", "20240605T170000Z")]);
    "noon-two-periods-longer-first", "the later end in either order",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T120000/PT2H,20240604T120000/PT30M"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T180000Z"), ("20240605T160000Z", "20240605T170000Z")]);
    "noon-two-periods-longer-last", "the later end in either order",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T120000/PT30M,20240604T120000/PT2H"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T180000Z"), ("20240605T160000Z", "20240605T170000Z")]);
    "noon-exdate-at-the-period", "18:00 is the start of the period",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T180000/20240604T193000\nEXDATE;TZID=America/New_York:20240604T180000"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T170000Z"), ("20240605T160000Z", "20240605T170000Z")]);
    "noon-utc-exdate-at-the-period", "22:00Z is the same instant",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T180000/20240604T193000\nEXDATE:20240604T220000Z"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T170000Z"), ("20240605T160000Z", "20240605T170000Z")]);
    "noon-exdate-at-1900", "no start is there",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T180000/20240604T193000\nEXDATE;TZID=America/New_York:20240604T190000"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T170000Z"), ("20240604T220000Z", "20240604T233000Z"), ("20240605T160000Z", "20240605T170000Z")]);
    "noon-exdate-at-1930", "no start is there",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T180000/20240604T193000\nEXDATE;TZID=America/New_York:20240604T193000"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T170000Z"), ("20240604T220000Z", "20240604T233000Z"), ("20240605T160000Z", "20240605T170000Z")]);
    "noon-exdate-at-a-period-of-the-rule", "both sources give one start, and the hour does not come back",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T120000/PT30M\nEXDATE;TZID=America/New_York:20240604T120000"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240605T160000Z", "20240605T170000Z")]);
    "noon-period-before-the-start", "May 31 12:00 EDT is 16:00Z",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240531T120000/PT1H"), NY, DEFAULT)], All => Ends(&[("20240531T160000Z", "20240531T170000Z"), ("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T170000Z"), ("20240605T160000Z", "20240605T170000Z")]);
    "period-after-until", "UNTIL limits the rule alone",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;UNTIL=20240605T160000Z\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240610T120000/PT1H"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T170000Z"), ("20240605T160000Z", "20240605T170000Z"), ("20240610T160000Z", "20240610T170000Z")]);
    "period-over-a-plain-rdate", "the RDATE and DTSTART at the start of a period give way",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDURATION:PT1H\nRDATE;TZID=America/New_York:20240604T180000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T180000/PT30M,20240603T120000/PT10M"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T161000Z"), ("20240604T220000Z", "20240604T223000Z")]);
    "period-at-the-instant-of-a-start", "02:30 by −05:00 and 03:30 EDT are 07:30Z both",
        [include(Text("DTSTART;TZID=America/New_York:20240309T033000\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=2\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240310T023000/PT2H"), NY, DEFAULT)], All => Ends(&[("20240309T083000Z", "20240309T093000Z"), ("20240310T073000Z", "20240310T093000Z")]);
    "noon-period-with-an-attached-length", "the attached hour is the length of the event, and the period keeps two",
        [include(Attached("DTSTART;TZID=America/New_York:20240603T120000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T180000/PT2H", 0, 3_600), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T170000Z"), ("20240604T220000Z", "20240605T000000Z"), ("20240605T160000Z", "20240605T170000Z")]);
    "noon-period-in-a-set", "between members the latest end counts: the hour of the plain series",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T120000/PT30M"), NY, DEFAULT), include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T170000Z"), ("20240605T160000Z", "20240605T170000Z")]);
    "noon-window-after-a-short-period", "the only occurrence of June 4 ended at 16:30Z",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T120000/PT30M"), NY, DEFAULT)], Window("20240604T163000Z", "20240604T170000Z", 9, None) => Page(&[], None);
    "noon-window-in-a-long-period", "seven days from May 31 16:00Z. June 5 ended at 17:00Z",
        [include(Text("DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240531T120000/P7D"), NY, DEFAULT)], Window("20240605T180000Z", "20240605T190000Z", 9, None) => Page(&[("20240531T160000Z", "20240607T160000Z")], None);
    "old-label-with-a-long-period-2024", "14 days and an hour before the window is March 6 17:00:01Z, before the missing 02:30",
        [include(Text("DTSTART;TZID=America/New_York:20240308T023000\nDURATION:PT1H\nRRULE:FREQ=DAILY\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240301T120000/P14D"), NY, gap(Gap::Reject))], Window("20240320T180000Z", "20240320T190000Z", 9, None) => Fails(MissingTime);
    "old-label-without-a-period-2024", "an hour before the window is after the missing 02:30",
        [include(Text("DTSTART;TZID=America/New_York:20240308T023000\nDURATION:PT1H\nRRULE:FREQ=DAILY"), NY, gap(Gap::Reject))], Window("20240320T180000Z", "20240320T190000Z", 9, None) => Page(&[], None);
    "old-label-with-a-long-period-2025", "14 days and an hour before the window is March 6 17:00:01Z, before the missing 02:30",
        [include(Text("DTSTART;TZID=America/New_York:20240308T023000\nDURATION:PT1H\nRRULE:FREQ=DAILY\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240301T120000/P14D"), NY, gap(Gap::Reject))], Window("20250320T180000Z", "20250320T190000Z", 9, None) => Fails(MissingTime);
    "old-label-without-a-period-2025", "an hour before the window is after the missing 02:30",
        [include(Text("DTSTART;TZID=America/New_York:20240308T023000\nDURATION:PT1H\nRRULE:FREQ=DAILY"), NY, gap(Gap::Reject))], Window("20250320T180000Z", "20250320T190000Z", 9, None) => Page(&[], None);
    "period-of-all-years", "3,652,058 days are within the limit, and the end is not in the years",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD:20240604T160000Z/P3652058D"), NY, DEFAULT)], EndOf("20240604T160000Z") => Fails(OutOfRange);
    "period-past-the-limit", "one second more than 315,537,897,599",
        [include(Text("DTSTART;TZID=America/New_York:20240101T120000\nRDATE;VALUE=PERIOD:20240604T160000Z/P3652059D"), NY, DEFAULT)], All => Fails(OutOfRange);
    // "Examples of UTC values". The letters are the rules of that table.
    "utc-value-a-removed", "noon EDT is 16:00Z",
        [include(Text("DTSTART;TZID=America/New_York:20240309T120000\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20240310T160000Z"), NY, DEFAULT)], All => Ends(&[("20240309T170000Z", "20240309T170000Z"), ("20240311T160000Z", "20240311T160000Z")]);
    "utc-value-a-not-there", "17:00Z is 13:00 EDT",
        [include(Text("DTSTART;TZID=America/New_York:20240309T120000\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20240310T170000Z"), NY, DEFAULT)], All => Ends(&[("20240309T170000Z", "20240309T170000Z"), ("20240310T160000Z", "20240310T160000Z"), ("20240311T160000Z", "20240311T160000Z")]);
    "utc-value-d-removed", "noon EST is 17:00Z",
        [include(Text("DTSTART;TZID=America/New_York:20241102T120000\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20241103T170000Z"), NY, DEFAULT)], All => Ends(&[("20241102T160000Z", "20241102T160000Z"), ("20241104T170000Z", "20241104T170000Z")]);
    "utc-value-d-not-there", "16:00Z is 11:00 EST",
        [include(Text("DTSTART;TZID=America/New_York:20241102T120000\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20241103T160000Z"), NY, DEFAULT)], All => Ends(&[("20241102T160000Z", "20241102T160000Z"), ("20241103T170000Z", "20241103T170000Z"), ("20241104T170000Z", "20241104T170000Z")]);
    "utc-value-b-removed", "the missing 02:30 is 07:30Z",
        [include(Text("DTSTART;TZID=America/New_York:20240309T023000\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20240310T073000Z"), NY, DEFAULT)], All => Ends(&[("20240309T073000Z", "20240309T073000Z"), ("20240311T063000Z", "20240311T063000Z")]);
    "utc-value-b-added-under-skip", "the instant is never skipped. The rule skips March 10 and goes on to March 12",
        [include(Text("DTSTART;TZID=America/New_York:20240309T023000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE:20240310T073000Z"), NY, gap(Gap::Skip))], All => Ends(&[("20240309T073000Z", "20240309T073000Z"), ("20240310T073000Z", "20240310T073000Z"), ("20240311T063000Z", "20240311T063000Z"), ("20240312T063000Z", "20240312T063000Z")]);
    "utc-value-b-zoned-under-skip", "the label is skipped",
        [include(Text("DTSTART;TZID=America/New_York:20240309T023000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE;TZID=America/New_York:20240310T023000"), NY, gap(Gap::Skip))], All => Ends(&[("20240309T073000Z", "20240309T073000Z"), ("20240311T063000Z", "20240311T063000Z"), ("20240312T063000Z", "20240312T063000Z")]);
    "utc-value-c-first-pass-removed", "the first 01:30 is 05:30Z",
        [include(Text("DTSTART;TZID=America/New_York:20241102T013000\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20241103T053000Z"), NY, DEFAULT)], All => Ends(&[("20241102T053000Z", "20241102T053000Z"), ("20241104T063000Z", "20241104T063000Z")]);
    "utc-value-c-second-pass-not-there", "06:30Z is the second 01:30",
        [include(Text("DTSTART;TZID=America/New_York:20241102T013000\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20241103T063000Z"), NY, DEFAULT)], All => Ends(&[("20241102T053000Z", "20241102T053000Z"), ("20241103T053000Z", "20241103T053000Z"), ("20241104T063000Z", "20241104T063000Z")]);
    "utc-value-c-second-pass-added", "the second 01:30 beside the first",
        [include(Text("DTSTART;TZID=America/New_York:20241102T013000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE:20241103T063000Z"), NY, DEFAULT)], All => Ends(&[("20241102T053000Z", "20241102T053000Z"), ("20241103T053000Z", "20241103T053000Z"), ("20241103T063000Z", "20241103T063000Z"), ("20241104T063000Z", "20241104T063000Z")]);
    "utc-value-c-later-not-there", "under Later the start is 06:30Z",
        [include(Text("DTSTART;TZID=America/New_York:20241102T013000\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20241103T053000Z"), NY, LATER)], All => Ends(&[("20241102T053000Z", "20241102T053000Z"), ("20241103T063000Z", "20241103T063000Z"), ("20241104T063000Z", "20241104T063000Z")]);
    "utc-value-c-later-zoned", "the label is 06:30Z under Later",
        [include(Text("DTSTART;TZID=America/New_York:20241102T013000\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE;TZID=America/New_York:20241103T013000"), NY, LATER)], All => Ends(&[("20241102T053000Z", "20241102T053000Z"), ("20241104T063000Z", "20241104T063000Z")]);
    "utc-value-c-both-one-pass", "it names one of the two",
        [include(Text("DTSTART;TZID=America/New_York:20241102T013000\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20241103T063000Z"), NY, fold(Fold::Both))], All => Ends(&[("20241102T053000Z", "20241102T053000Z"), ("20241103T053000Z", "20241103T053000Z"), ("20241104T063000Z", "20241104T063000Z")]);
    "utc-value-c-both-zoned", "the label names both",
        [include(Text("DTSTART;TZID=America/New_York:20241102T013000\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE;TZID=America/New_York:20241103T013000"), NY, fold(Fold::Both))], All => Ends(&[("20241102T053000Z", "20241102T053000Z"), ("20241104T063000Z", "20241104T063000Z")]);
    "utc-value-a-already-there", "equal instants merge",
        [include(Text("DTSTART;TZID=America/New_York:20240309T120000\nRRULE:FREQ=DAILY;COUNT=3\nRDATE:20240310T160000Z"), NY, DEFAULT)], All => Ends(&[("20240309T170000Z", "20240309T170000Z"), ("20240310T160000Z", "20240310T160000Z"), ("20240311T160000Z", "20240311T160000Z")]);
    "utc-value-a-one-day", "13:00 EST to 13:00 EDT, 23 h",
        [include(Text("DTSTART;TZID=America/New_York:20240309T120000\nRRULE:FREQ=DAILY;COUNT=3\nDURATION:P1D\nRDATE:20240309T180000Z"), NY, DEFAULT)], All => Ends(&[("20240309T170000Z", "20240310T160000Z"), ("20240309T180000Z", "20240310T170000Z"), ("20240310T160000Z", "20240311T160000Z"), ("20240311T160000Z", "20240312T160000Z")]);
    "utc-value-d-one-day", "13:00 EDT to 13:00 EST, 25 h",
        [include(Text("DTSTART;TZID=America/New_York:20241102T120000\nRRULE:FREQ=DAILY;COUNT=3\nDURATION:P1D\nRDATE:20241102T170000Z"), NY, DEFAULT)], All => Ends(&[("20241102T160000Z", "20241103T170000Z"), ("20241102T170000Z", "20241103T180000Z"), ("20241103T170000Z", "20241104T170000Z"), ("20241104T170000Z", "20241105T170000Z")]);
    "utc-value-added-under-error", "an instant meets no policy",
        [include(Text("DTSTART;TZID=America/New_York:20240309T120000\nRDATE:20240310T073000Z"), NY, gap(Gap::Reject))], All => Ends(&[("20240309T170000Z", "20240309T170000Z"), ("20240310T073000Z", "20240310T073000Z")]);
    "utc-value-zoned-under-error", "a label does",
        [include(Text("DTSTART;TZID=America/New_York:20240309T120000\nRDATE;TZID=America/New_York:20240310T023000"), NY, gap(Gap::Reject))], All => Fails(MissingTime);
    "utc-value-year-0", "00:00Z on the first day reads the day before in New York",
        [include(Text("DTSTART;TZID=America/New_York:20240309T120000\nRDATE:00010101T000000Z"), NY, DEFAULT)], All => Ends(&[("00010101T000000Z", "00010101T000000Z"), ("20240309T170000Z", "20240309T170000Z")]);
];

type Reading = (&'static str, &'static str, Result<(i64, i64), Fault>);
/// Cases for the comparison with other implementations that no table above has.
pub const OUTSIDE: &[Case] = cases![
    "mixed-across-march", "the day first: March 9 17:00Z to noon on March 10, 16:00Z, and two elapsed hours. 26 elapsed hours would end at 19:00Z",
        [ny!("20240309T120000", "DURATION:P1DT2H", DEFAULT)], All => Ends(&[("20240309T170000Z", "20240310T180000Z")]);
    "mixed-across-november", "November 2 16:00Z to noon on November 3, 17:00Z, and two elapsed hours",
        [ny!("20241102T120000", "DURATION:P1DT2H", DEFAULT)], All => Ends(&[("20241102T160000Z", "20241103T190000Z")]);
    "november-24-hours", "86,400 elapsed seconds from November 2 16:00Z",
        [ny!("20241102T120000", "DURATION:PT24H", DEFAULT)], All => Ends(&[("20241102T160000Z", "20241103T160000Z")]);
    "25-hour-day-of-a-timed-event", "noon to noon is 25 h: November 2 16:00Z to November 3 17:00Z",
        [ny!("20241101T120000", "DURATION:P1D\nRRULE:FREQ=DAILY", DEFAULT)], Window("20241103T163000Z", "20241103T164000Z", 9, None) => Page(&[("20241102T160000Z", "20241103T170000Z")], None);
    "exact-length-in-progress", "nine hours from March 12 02:00Z",
        [ny!("20240309T220000", "DTEND;TZID=America/New_York:20240310T080000\nRRULE:FREQ=DAILY", DEFAULT)], Window("20240312T105900Z", "20240312T110000Z", 9, None) => Page(&[("20240312T020000Z", "20240312T110000Z")], None);
    "exact-length-is-over", "it ended at 11:00Z",
        [ny!("20240309T220000", "DTEND;TZID=America/New_York:20240310T080000\nRRULE:FREQ=DAILY", DEFAULT)], Window("20240312T110000Z", "20240312T113000Z", 9, None) => Page(&[], None);
    "exact-hours-into-the-gap", "01:30 EST is 06:30Z, one hour later is 07:30Z, 03:30 EDT",
        [ny!("20240310T013000", "DURATION:PT1H", DEFAULT)], All => Ends(&[("20240310T063000Z", "20240310T073000Z")]);
    "exact-hours-into-the-overlap", "00:30 EDT is 04:30Z and two hours later is 06:30Z, the second 01:30",
        [ny!("20241103T003000", "DURATION:PT2H", DEFAULT)], All => Ends(&[("20241103T043000Z", "20241103T063000Z")]);
    "multi-day-all-day-november", "November 2 04:00Z to November 5 05:00Z, 73 h",
        [date!("20241102", "DTEND;VALUE=DATE:20241105", NY, DEFAULT)], All => Ends(&[("20241102T040000Z", "20241105T050000Z")]);
    "rdate-across-the-change", "the RDATE is March 9 12:00 EST and ends at noon EDT",
        [ny!("20240301T120000", "DURATION:P1D\nRDATE;TZID=America/New_York:20240309T120000", DEFAULT)], All
        => Ends(&[("20240301T170000Z", "20240302T170000Z"), ("20240309T170000Z", "20240310T160000Z")]);
];

/// The forms that #241 accepts, and their neighbours that stay refused: "An end in
/// another zone", "An end equal to the start", an UNTIL before the start, one with a time
/// on a DATE and a `;` at the end of a rule. New York and Berlin are at −04:00 and +02:00
/// in summer, and at −05:00 and +01:00 in winter. New York changes on March 10 and
/// November 3 and Berlin on March 31 and October 27, 2024.
#[rustfmt::skip]
pub const ACCEPTED: &[Case] = cases![
    // Ends in two zones.
    "end-in-berlin", "12:00 EDT is 16:00Z, and 19:00 CEST is 17:00Z",
        [ny!("20240603T120000", "DTEND;TZID=Europe/Berlin:20240603T190000", DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z")]);
    "end-in-berlin-before-the-start-in-the-text", "the order of the lines does not matter",
        [include(Text("DTEND;TZID=Europe/Berlin:20240603T190000\nDTSTART;TZID=America/New_York:20240603T120000"), NY, DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z")]);
    "night-flight", "18:00 EDT is 22:00Z, and 08:00 CEST on the next day is 06:00Z",
        [ny!("20240603T180000", "DTEND;TZID=Europe/Berlin:20240604T080000", DEFAULT)], All => Ends(&[("20240603T220000Z", "20240604T060000Z")]);
    "utc-start-berlin-end", "the start is an instant and 19:00 CEST is 17:00Z",
        [utc("DTSTART:20240603T160000Z\nDTEND;TZID=Europe/Berlin:20240603T190000")], All => Ends(&[("20240603T160000Z", "20240603T170000Z")]);
    "zoned-start-utc-end", "12:00 EDT is 16:00Z",
        [ny!("20240603T120000", "DTEND:20240603T170000Z", DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T170000Z")]);
    "end-in-berlin-at-the-start", "18:00 CEST is 16:00Z, the start: no length",
        [ny!("20240603T120000", "DTEND;TZID=Europe/Berlin:20240603T180000", DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T160000Z")]);
    "end-in-berlin-before-the-start", "17:00 CEST is 15:00Z, an hour before the start, though its clock is later",
        [ny!("20240603T120000", "DTEND;TZID=Europe/Berlin:20240603T170000", DEFAULT)], All => Fails(Invalid);
    "end-in-honolulu-with-an-earlier-clock", "a flight across the date line: 22:00 JST is 13:00Z, and 11:00 at −10:00 on that day is 21:00Z",
        [include(Text("DTSTART;TZID=Asia/Tokyo:20240603T220000\nDTEND;TZID=Pacific/Honolulu:20240603T110000"), "Asia/Tokyo", DEFAULT)], All => Ends(&[("20240603T130000Z", "20240603T210000Z")]);
    "end-in-a-gap-of-berlin", "20:00 EDT is 00:00Z. 02:30 on March 31 is missing in Berlin and by +01:00 is 01:30Z",
        [ny!("20240330T200000", "DTEND;TZID=Europe/Berlin:20240331T023000", DEFAULT)], All => Ends(&[("20240331T000000Z", "20240331T013000Z")]);
    "end-in-a-gap-of-berlin-backward", "by +02:00 the end is 00:30Z",
        [ny!("20240330T200000", "DTEND;TZID=Europe/Berlin:20240331T023000", BACKWARD)], All => Ends(&[("20240331T000000Z", "20240331T003000Z")]);
    "end-in-a-gap-of-berlin-skip", "the end is no start that can be skipped: the rule of §3.3.5 gives 01:30Z",
        [ny!("20240330T200000", "DTEND;TZID=Europe/Berlin:20240331T023000", gap(Gap::Skip))], All => Ends(&[("20240331T000000Z", "20240331T013000Z")]);
    "end-in-a-gap-of-berlin-error", "the policy holds in the zone of the end, though the start is unique",
        [ny!("20240330T200000", "DTEND;TZID=Europe/Berlin:20240331T023000", STRICT)], All => Fails(MissingTime);
    "end-in-an-overlap-of-berlin", "18:00 EDT is 22:00Z. 02:30 on October 27 is first by +02:00, 00:30Z",
        [ny!("20241026T180000", "DTEND;TZID=Europe/Berlin:20241027T023000", DEFAULT)], All => Ends(&[("20241026T220000Z", "20241027T003000Z")]);
    "end-in-an-overlap-of-berlin-later", "the second 02:30 is by +01:00, 01:30Z",
        [ny!("20241026T180000", "DTEND;TZID=Europe/Berlin:20241027T023000", LATER)], All => Ends(&[("20241026T220000Z", "20241027T013000Z")]);
    "end-in-an-overlap-of-berlin-error", "02:30 occurs twice there",
        [ny!("20241026T180000", "DTEND;TZID=Europe/Berlin:20241027T023000", STRICT)], All => Fails(RepeatedTime);
    "two-zones-across-a-change-of-the-start", "18:00 EST is 23:00Z and 08:00 CET is 07:00Z: eight hours. 18:00 EDT on March 10 is 22:00Z, and eight hours later is 06:00Z",
        [ny!("20240309T180000", "DTEND;TZID=Europe/Berlin:20240310T080000\nRRULE:FREQ=DAILY;COUNT=2", DEFAULT)], All => Ends(&[("20240309T230000Z", "20240310T070000Z"), ("20240310T220000Z", "20240311T060000Z")]);
    "two-zones-across-a-change-of-the-end", "12:00 EDT is 16:00Z on both days. 18:00 CET is 17:00Z, one hour, also on March 31, when Berlin reads 19:00 at the end",
        [ny!("20240330T120000", "DTEND;TZID=Europe/Berlin:20240330T180000\nRRULE:FREQ=DAILY;COUNT=2", DEFAULT)], All => Ends(&[("20240330T160000Z", "20240330T170000Z"), ("20240331T160000Z", "20240331T170000Z")]);
    "two-zones-with-dates", "the RDATE has the hour of the event, and 12:00 EST on December 2 is 17:00Z. The period keeps its two hours, and the EXDATE names June 4 12:00 EDT",
        [ny!("20240603T120000", "DTEND;TZID=Europe/Berlin:20240603T190000\nRRULE:FREQ=DAILY;COUNT=2\nRDATE;TZID=America/New_York:20241202T120000\nRDATE;VALUE=PERIOD:20240610T160000Z/PT2H\nEXDATE:20240604T160000Z", DEFAULT)], All
        => Ends(&[("20240603T160000Z", "20240603T170000Z"), ("20240610T160000Z", "20240610T180000Z"), ("20241202T170000Z", "20241202T180000Z")]);
    "utc-rule-with-a-zoned-end", "one hour for each start, and UTC has no change",
        [utc("DTSTART:20241026T160000Z\nDTEND;TZID=Europe/Berlin:20241026T190000\nRRULE:FREQ=DAILY;COUNT=2")], All => Ends(&[("20241026T160000Z", "20241026T170000Z"), ("20241027T160000Z", "20241027T170000Z")]);
    "two-zones-in-a-window", "the event of June 4 runs from 16:00Z to 17:00Z and meets a window that begins at 16:30Z",
        [ny!("20240603T120000", "DTEND;TZID=Europe/Berlin:20240603T190000\nRRULE:FREQ=DAILY", DEFAULT)], Window("20240604T163000Z", "20240604T180000Z", 9, None) => Page(&[("20240604T160000Z", "20240604T170000Z")], None);
    "floating-start-utc-end", "a floating time has no zone, so the length is not known",
        [include(Text("DTSTART:20240603T120000\nDTEND:20240603T170000Z"), NY, DEFAULT)], All => Fails(MixedTimeBases);
    "floating-start-berlin-end", "the same with a TZID",
        [include(Text("DTSTART:20240603T120000\nDTEND;TZID=Europe/Berlin:20240603T190000"), NY, DEFAULT)], All => Fails(MixedTimeBases);
    "zoned-start-date-end", "a DATE is of another type",
        [ny!("20240603T120000", "DTEND;VALUE=DATE:20240604", DEFAULT)], All => Fails(MixedTimeBases);
    // An end equal to the start.
    "end-at-the-start", "both are 16:00Z, on each day",
        [ny!("20240603T120000", "DTEND;TZID=America/New_York:20240603T120000\nRRULE:FREQ=DAILY;COUNT=2", DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T160000Z"), ("20240604T160000Z", "20240604T160000Z")]);
    "end-a-second-early", "11:59:59 is before 12:00",
        [ny!("20240603T120000", "DTEND;TZID=America/New_York:20240603T115959", DEFAULT)], All => Fails(Invalid);
    "zero-seconds", "a DURATION of zero ends at the start",
        [ny!("20240603T120000", "DURATION:PT0S", DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T160000Z")]);
    "zero-days-and-hours", "every number is zero",
        [ny!("20240603T120000", "DURATION:P0DT0H0M0S", DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T160000Z")]);
    "zero-days-at-a-gap", "02:30 is missing and is 07:30Z, and no day is added to it",
        [ny!("20240310T023000", "DURATION:P0D", DEFAULT)], All => Ends(&[("20240310T073000Z", "20240310T073000Z")]);
    "zero-length-in-a-window-that-starts-there", "a window has its start",
        [ny!("20240603T120000", "DURATION:PT0S", DEFAULT)], Window("20240603T160000Z", "20240603T170000Z", 9, None) => Page(&[("20240603T160000Z", "20240603T160000Z")], None);
    "zero-length-in-a-window-that-ends-there", "a window does not have its end",
        [ny!("20240603T120000", "DURATION:PT0S", DEFAULT)], Window("20240603T150000Z", "20240603T160000Z", 9, None) => Page(&[], None);
    "attached-to-a-zero-length", "a written zero is a length, and the plan refuses another",
        [include(Attached("DTSTART:20240309T120000Z\nDURATION:PT0S", 0, 60), "UTC", DEFAULT)], All => Fails(Invalid);
    "date-end-at-the-start", "one day: midnight of June 3 is 04:00Z, and so is that of June 4",
        [date!("20240603", "DTEND;VALUE=DATE:20240603", NY, DEFAULT)], All => Ends(&[("20240603T040000Z", "20240604T040000Z")]);
    "date-end-at-the-start-each-week", "one day each. The midnight of March 10 is 05:00Z and that of March 11 is 04:00Z, 23 hours",
        [date!("20240303", "DTEND;VALUE=DATE:20240303\nRRULE:FREQ=WEEKLY;COUNT=2", NY, DEFAULT)], All => Ends(&[("20240303T050000Z", "20240304T050000Z"), ("20240310T050000Z", "20240311T040000Z")]);
    "date-end-before-the-start", "June 2 is earlier",
        [date!("20240603", "DTEND;VALUE=DATE:20240602", NY, DEFAULT)], All => Fails(Invalid);
    "date-with-zero-days", "one day, as without an end",
        [date!("20240603", "DURATION:P0D", NY, DEFAULT)], All => Ends(&[("20240603T040000Z", "20240604T040000Z")]);
    "date-with-zero-seconds", "a zero is accepted in every form",
        [date!("20240603", "DURATION:PT0S", NY, DEFAULT)], All => Ends(&[("20240603T040000Z", "20240604T040000Z")]);
    // `P1DT`.
    "a-day-and-a-t", "a day in New York: 12:00 EST is 17:00Z, and 12:00 EDT is 16:00Z",
        [ny!("20240309T120000", "DURATION:P1DT", DEFAULT)], All => Ends(&[("20240309T170000Z", "20240310T160000Z")]);
    "a-day-and-a-t-on-a-date", "one day",
        [date!("20240603", "DURATION:P1DT", NY, DEFAULT)], All => Ends(&[("20240603T040000Z", "20240604T040000Z")]);
    "a-day-and-a-t-in-a-period", "the grammar of a period is that of DURATION",
        [ny!("20240603T120000", "RDATE;VALUE=PERIOD;TZID=America/New_York:20240604T120000/P1DT", DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T160000Z"), ("20240604T160000Z", "20240605T160000Z")]);
    "period-of-zero-days-and-a-t", "a period has a length, so zero stays refused",
        [ny!("20240603T120000", "RDATE;VALUE=PERIOD;TZID=America/New_York:20240604T120000/P0DT", DEFAULT)], All => Fails(Invalid);
    // An UNTIL before the start.
    "until-before-the-start", "June 2 16:00Z is a day before the start, so the rule gives nothing",
        [ny!("20240603T120000", "RRULE:FREQ=DAILY;UNTIL=20240602T160000Z", DEFAULT)], All => Ends(&[]);
    "until-a-second-before-the-start", "15:59:59Z is before 16:00Z",
        [ny!("20240603T120000", "RRULE:FREQ=DAILY;UNTIL=20240603T155959Z", DEFAULT)], All => Ends(&[]);
    "until-at-the-start", "UNTIL is inclusive",
        [ny!("20240603T120000", "RRULE:FREQ=DAILY;UNTIL=20240603T160000Z", DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T160000Z")]);
    "until-before-the-start-with-dates", "the RDATE of June 5 stands, and that of June 6 is excluded",
        [ny!("20240603T120000", "DURATION:PT1H\nRRULE:FREQ=DAILY;UNTIL=20240602T160000Z\nRDATE;TZID=America/New_York:20240605T120000,20240606T120000\nEXDATE;TZID=America/New_York:20240606T120000", DEFAULT)], All => Ends(&[("20240605T160000Z", "20240605T170000Z")]);
    "until-before-a-start-that-is-an-rdate-too", "DTSTART does not occur by the rule, and the RDATE at the same time does",
        [utc("DTSTART:20240603T160000Z\nRRULE:FREQ=DAILY;UNTIL=20240602T160000Z\nRDATE:20240603T160000Z")], All => Ends(&[("20240603T160000Z", "20240603T160000Z")]);
    "floating-until-before-the-start", "11:59:59 is before 12:00 as written",
        [include(Text("DTSTART:20240603T120000\nRRULE:FREQ=DAILY;UNTIL=20240603T115959"), NY, DEFAULT)], All => Ends(&[]);
    "date-until-before-the-start", "June 2 is before June 3",
        [date!("20240603", "RRULE:FREQ=DAILY;UNTIL=20240602", NY, DEFAULT)], All => Ends(&[]);
    "until-between-the-two-passes-of-the-start", "01:30 is 05:30Z and 06:30Z, and UNTIL is 06:00Z. The policy takes the second one, which is after it",
        [ny!("20241103T013000", "RRULE:FREQ=DAILY;UNTIL=20241103T060000Z", LATER)], All => Ends(&[]);
    "until-before-the-start-and-a-bad-end", "the length is read all the same, and the end is before the start",
        [ny!("20240603T120000", "DTEND;TZID=America/New_York:20240603T110000\nRRULE:FREQ=DAILY;UNTIL=20240602T160000Z", DEFAULT)], All => Fails(Invalid);
    "until-before-a-start-that-the-rule-does-not-give", "June 3 is a Monday. The start is still checked against the rule",
        [ny!("20240603T120000", "RRULE:FREQ=WEEKLY;BYDAY=TU;UNTIL=20240602T160000Z", DEFAULT)], All => Fails(Unsynchronized);
    // An UNTIL with a time on a DATE.
    "date-until-with-a-local-time", "June 4 at 08:00 is June 4, which is included",
        [date!("20240603", "RRULE:FREQ=DAILY;UNTIL=20240604T080000", NY, DEFAULT)], All => Ends(&[("20240603T040000Z", "20240604T040000Z"), ("20240604T040000Z", "20240605T040000Z")]);
    "date-until-with-midnight", "midnight belongs to June 4",
        [date!("20240603", "RRULE:FREQ=DAILY;UNTIL=20240604T000000", NY, DEFAULT)], All => Ends(&[("20240603T040000Z", "20240604T040000Z"), ("20240604T040000Z", "20240605T040000Z")]);
    "date-until-with-a-local-time-before-the-start", "June 2 at 23:59:59 is June 2",
        [date!("20240603", "RRULE:FREQ=DAILY;UNTIL=20240602T235959", NY, DEFAULT)], All => Ends(&[]);
    // A `;` at the end of a rule.
    "rule-with-a-final-semicolon", "the rule is FREQ=DAILY;COUNT=2",
        [ny!("20240603T120000", "RRULE:FREQ=DAILY;COUNT=2;", DEFAULT)], All => Ends(&[("20240603T160000Z", "20240603T160000Z"), ("20240604T160000Z", "20240604T160000Z")]);
];

/// "Reading DTEND and DURATION" and "Limits of a length". The first fault of
/// each fragment, or its length in days and seconds.
pub const READING: &[Reading] = &[
    ("weeks", "DTSTART:20240101T000000Z\nDURATION:P7W", Ok((49, 0))),
    ("days and time", "DTSTART:20240101T000000Z\nDURATION:P15DT5H0M20S", Ok((15, 18_020))),
    ("90 minutes", "DTSTART:20240101T000000Z\nDURATION:PT90M", Ok((0, 5_400))),
    ("plus sign", "DTSTART:20240101T000000Z\nDURATION:+P1D", Ok((1, 0))),
    ("lowercase", "DTSTART:20240101T000000Z\nDURATION:p1dt2h", Ok((1, 7_200))),
    ("leading zeros", "DTSTART:20240101T000000Z\nDURATION:P0001DT00H05M", Ok((1, 300))),
    ("zero days and an hour", "DTSTART:20240101T000000Z\nDURATION:P0DT1H", Ok((0, 3_600))),
    ("a day and zero hours", "DTSTART:20240101T000000Z\nDURATION:P1DT0H", Ok((1, 0))),
    ("minutes and seconds", "DTSTART:20240101T000000Z\nDURATION:PT1M1S", Ok((0, 61))),
    ("DURATION before DTSTART", "DURATION:PT1H\nDTSTART:20240101T000000Z", Ok((0, 3_600))),
    ("DTEND before DTSTART", "DTEND:20240101T010000Z\nDTSTART:20240101T000000Z", Ok((0, 3_600))),
    ("DATE and weeks", "DTSTART;VALUE=DATE:20240101\nDURATION:P2W", Ok((14, 0))),
    ("DATE across a leap day", "DTSTART;VALUE=DATE:20240228\nDTEND;VALUE=DATE:20240301", Ok((2, 0))),
    ("no end", "DTSTART:20240101T000000Z", Ok((0, 0))),
    ("DATE without an end", "DTSTART;VALUE=DATE:20240101", Ok((1, 0))),
    ("weeks with days", "DTSTART:20240101T000000Z\nDURATION:P1W2D", Err(Invalid)),
    ("weeks with time", "DTSTART:20240101T000000Z\nDURATION:P1WT1H", Err(Invalid)),
    ("T without a time", "DTSTART:20240101T000000Z\nDURATION:P1DT", Ok((1, 0))),
    ("weeks and a T", "DTSTART:20240101T000000Z\nDURATION:P1WT", Err(Invalid)),
    ("T after zero days", "DTSTART:20240101T000000Z\nDURATION:P0DT", Ok((0, 0))),
    ("DATE and a T without a time", "DTSTART;VALUE=DATE:20240101\nDURATION:P2DT", Ok((2, 0))),
    ("P alone", "DTSTART:20240101T000000Z\nDURATION:P", Err(Invalid)),
    ("PT alone", "DTSTART:20240101T000000Z\nDURATION:PT", Err(Invalid)),
    ("hours then seconds", "DTSTART:20240101T000000Z\nDURATION:PT1H30S", Err(Invalid)),
    ("minutes then hours", "DTSTART:20240101T000000Z\nDURATION:PT1M1H", Err(Invalid)),
    ("hours without T", "DTSTART:20240101T000000Z\nDURATION:P1H", Err(Invalid)),
    ("no number", "DTSTART:20240101T000000Z\nDURATION:PD", Err(Invalid)),
    ("no unit", "DTSTART:20240101T000000Z\nDURATION:P1", Err(Invalid)),
    ("a fraction", "DTSTART:20240101T000000Z\nDURATION:PT1.5H", Err(Invalid)),
    ("negative", "DTSTART:20240101T000000Z\nDURATION:-P1D", Err(Invalid)),
    ("zero", "DTSTART:20240101T000000Z\nDURATION:PT0S", Ok((0, 0))),
    ("zero days", "DTSTART:20240101T000000Z\nDURATION:P0D", Ok((0, 0))),
    ("a sign before zero", "DTSTART:20240101T000000Z\nDURATION:-PT0S", Err(Invalid)),
    ("DATE and no days", "DTSTART;VALUE=DATE:20240101\nDURATION:P0D", Ok((1, 0))),
    ("DATE and no seconds", "DTSTART;VALUE=DATE:20240101\nDURATION:PT0S", Ok((1, 0))),
    ("DATE and hours", "DTSTART;VALUE=DATE:20240101\nDURATION:PT24H", Err(Invalid)),
    ("DATE and zero hours", "DTSTART;VALUE=DATE:20240101\nDURATION:P1DT0H", Err(Invalid)),
    ("both", "DTSTART:20240101T000000Z\nDTEND:20240101T010000Z\nDURATION:PT1H", Err(Invalid)),
    ("two DTEND", "DTSTART:20240101T000000Z\nDTEND:20240101T010000Z\nDTEND:20240101T010000Z", Err(Invalid)),
    ("two DURATION", "DTSTART:20240101T000000Z\nDURATION:PT1H\nDURATION:PT1H", Err(Invalid)),
    ("DURATION with a parameter", "DTSTART:20240101T000000Z\nDURATION;X-A=B:PT1H", Err(Parameter)),
    ("DURATION without DTSTART", "DURATION:PT1H", Err(Invalid)),
    ("DTEND equal", "DTSTART:20240101T000000Z\nDTEND:20240101T000000Z", Ok((0, 0))),
    ("DTEND earlier", "DTSTART:20240101T000000Z\nDTEND:20231231T000000Z", Err(Invalid)),
    ("DATE DTEND equal", "DTSTART;VALUE=DATE:20240101\nDTEND;VALUE=DATE:20240101", Ok((1, 0))),
    ("DATE DTEND earlier", "DTSTART;VALUE=DATE:20240101\nDTEND;VALUE=DATE:20231231", Err(Invalid)),
    // Midnight in New York is 05:00Z, and 10:00 in London is 10:00Z.
    ("zoned start, UTC end", "DTSTART;TZID=America/New_York:20240101T000000\nDTEND:20240101T100000Z", Ok((0, 18_000))),
    ("two zones", "DTSTART;TZID=America/New_York:20240101T000000\nDTEND;TZID=Europe/London:20240101T100000", Ok((0, 18_000))),
    ("zoned start, floating end", "DTSTART;TZID=America/New_York:20240101T000000\nDTEND:20240101T100000", Err(MixedTimeBases)),
    ("two zones and an EXDATE in that of the end", "DTSTART;TZID=America/New_York:20240101T000000\nDTEND;TZID=Europe/London:20240101T100000\nEXDATE;TZID=Europe/London:20240102T050000", Err(MixedTimeBases)),
    ("DATE start, timed end", "DTSTART;VALUE=DATE:20240101\nDTEND:20240102T000000Z", Err(MixedTimeBases)),
    ("timed start, DATE end", "DTSTART:20240101T000000Z\nDTEND;VALUE=DATE:20240102", Err(MixedTimeBases)),
    ("floating start, UTC end", "DTSTART:20240101T000000\nDTEND:20240101T100000Z", Err(MixedTimeBases)),
    // 3,652,058 days are 315,537,811,200 s and 3,652,059 are 315,537,897,600 s.
    ("DATE at the limit", "DTSTART;VALUE=DATE:00010101\nDURATION:P3652058D", Ok((3_652_058, 0))),
    ("DATE DTEND at the limit", "DTSTART;VALUE=DATE:00010101\nDTEND;VALUE=DATE:99991231", Ok((3_652_058, 0))),
    ("days past the limit", "DTSTART:20240101T000000Z\nDURATION:P3652059D", Err(OutOfRange)),
    ("seconds past the limit", "DTSTART:20240101T000000Z\nDURATION:PT315537897600S", Err(OutOfRange)),
    ("time past the limit", "DTSTART:20240101T000000Z\nDURATION:P3652058DT24H", Err(OutOfRange)),
    // 521,722 weeks are 3,652,054 days.
    ("weeks at the limit", "DTSTART:20240101T000000Z\nDURATION:P521722W", Ok((3_652_054, 0))),
    ("weeks past the limit", "DTSTART:20240101T000000Z\nDURATION:P521723W", Err(OutOfRange)),
    ("many digits", "DTSTART:20240101T000000Z\nDURATION:PT99999999999999999999999999999999999999H", Err(OutOfRange)),
    // The order of faults.
    ("a sign before the limit", "DTSTART:20240101T000000Z\nDURATION:-P9999999D", Err(Invalid)),
    ("a time on a DATE before the limit", "DTSTART;VALUE=DATE:20240101\nDURATION:PT315537897600S", Err(Invalid)),
    ("lines in order, value first", "DTSTART:20240101T000000Z\nDURATION:P\nDTEND;VALUE=DATE:20240102", Err(Invalid)),
    ("lines in order, basis first", "DTSTART:20240101T000000Z\nDTEND;VALUE=DATE:20240102\nDURATION:P", Err(MixedTimeBases)),
    ("a line fault before both", "DTSTART:20240101T000000Z\nDURATION:PT1H\nDTEND;VALUE=DATE:20240102", Err(MixedTimeBases)),
    ("the limit before the start of the rule", "DTSTART:20240101T000000Z\nDURATION:P3652059D\nRRULE:FREQ=DAILY;BYHOUR=9", Err(OutOfRange)),
    ("the end before the start of the rule", "DTSTART:20240101T000000Z\nDTEND:20231231T000000Z\nRRULE:FREQ=DAILY;BYHOUR=9", Err(Invalid)),
    ("a zoned end after the start of the rule", "DTSTART;TZID=America/New_York:20240101T000000\nDTEND;TZID=America/New_York:20231231T000000\nRRULE:FREQ=DAILY;BYHOUR=9", Err(Unsynchronized)),
    ("EXDATE before DTEND", "DTSTART;TZID=America/New_York:20241102T220000\nDTEND;TZID=America/New_York:20241103T013000\nEXDATE;TZID=America/New_York:20240310T023000", Err(MissingTime)),
];
/// The policy of `READING`. It matters for zoned fragments only.
pub const READING_POLICY: Policy = STRICT;

/// Name, the sentence of `docs/rfc5545.md` that decides, derivation, fragment,
/// and the start and end of each occurrence or the first fault. The policy is
/// `READING_POLICY` and the zone New York. A fault is written as the profile has
/// it, without `Reason::`, and `Invalid` alone where it names no reason.
pub type Line = (
    &'static str,
    &'static str,
    &'static str,
    &'static str,
    Result<&'static [(&'static str, &'static str)], &'static str>,
);
/// Which fault comes first in the lines with dates: "UTC values on a zoned
/// start" and "Reading DTEND and DURATION".
#[rustfmt::skip]
pub const DATE_LINES: &[Line] = &[
    // A `Z` on a line with TZID.
    ("Z and a leap second in an RDATE", "A `Z` on a line with TZID is `Invalid` before its seconds are read", "TZID and `Z` meet before the second of 60 is seen",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York:20240604T160060Z", Err("Invalid(DateParameters)")),
    ("Z and a leap second in an EXDATE", "A `Z` on a line with TZID is `Invalid` before its seconds are read", "EXDATE is a line with TZID like RDATE",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;TZID=America/New_York:20240604T160060Z", Err("Invalid(DateParameters)")),
    ("Z and a leap second in DTSTART", "A `Z` on a line with TZID is `Invalid` before its seconds are read", "so is DTSTART",
        "DTSTART;TZID=America/New_York:20240603T160060Z", Err("Invalid(DateParameters)")),
    ("Z and a leap second in DTEND", "A `Z` on a line with TZID is `Invalid` before its seconds are read", "so is DTEND",
        "DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T170060Z", Err("Invalid(DateParameters)")),
    ("Z in the second value of a zoned list", "A `Z` on a line with TZID is `Invalid` before its seconds are read", "the first value has no fault",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York:20240604T120000,20240605T160060Z", Err("Invalid(DateParameters)")),
    ("Z and a leap second in the start of a period", "The same holds for the start and the end of a period.", "the start has TZID and `Z`",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T160060Z/PT1H", Err("Invalid(DateParameters)")),
    ("Z and a leap second in the end of a period", "The same holds for the start and the end of a period.", "the start has no fault, and the end has TZID and `Z`",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20240604T120000/20240604T170060Z", Err("Invalid(DateParameters)")),
    // Several values on one line.
    ("a basis before a form in an RDATE", "The values of a plain RDATE or EXDATE list are read from left to right, each with its form first and then its basis", "the floating first value differs from the zoned start, and `x` is not reached",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE:20240604T120000,x", Err("Unsupported(MixedTimeBases)")),
    ("a form before a basis in an RDATE", "The values of a plain RDATE or EXDATE list are read from left to right, each with its form first and then its basis", "`x` is no date",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE:x,20240604T120000", Err("Invalid")),
    ("a basis before a form in an EXDATE", "The values of a plain RDATE or EXDATE list are read from left to right, each with its form first and then its basis", "as in an RDATE",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE:20240604T120000,x", Err("Unsupported(MixedTimeBases)")),
    ("a form before a basis in an EXDATE", "The values of a plain RDATE or EXDATE list are read from left to right, each with its form first and then its basis", "as in an RDATE",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE:x,20240604T120000", Err("Invalid")),
    ("a value without a fault before a form", "The values of a plain RDATE or EXDATE list are read from left to right, each with its form first and then its basis", "the first value is zoned like the start, so `x` is the first fault",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York:20240604T120000,x", Err("Invalid")),
    ("a basis before a leap second", "The values of a plain RDATE or EXDATE list are read from left to right, each with its form first and then its basis", "the first value has the wrong basis, and the second is not reached",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE:20240604T120000,20240605T120060", Err("Unsupported(MixedTimeBases)")),
    ("a leap second before a form", "The values of a plain RDATE or EXDATE list are read from left to right, each with its form first and then its basis", "the first value has the right basis and a second of 60",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York:20240604T120060,x", Err("Unsupported(LeapSecond)")),
    ("a leap second before the basis of its value", "A second of 60 belongs to the form of a value, so it comes before the basis.", "the value is floating on a zoned start, but its second of 60 comes first",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE:20240604T120060", Err("Unsupported(LeapSecond)")),
    ("a DATE before a form", "The values of a plain RDATE or EXDATE list are read from left to right, each with its form first and then its basis", "a DATE on a zoned start has the wrong basis",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;VALUE=DATE:20240604,x", Err("Unsupported(MixedTimeBases)")),
    ("a floating value after one in UTC", "The values of a plain RDATE or EXDATE list are read from left to right, each with its form first and then its basis", "the first value may be in UTC, the second may not be floating, and `x` is not reached",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE:20240604T160000Z,20240605T120000,x", Err("Unsupported(MixedTimeBases)")),
    ("two bases in DTSTART", "The values of a list in DTSTART or DTEND are read from left to right, each finished before the next", "the second value is floating and the first is in UTC",
        "DTSTART:20240604T160000Z,20240604T120000", Err("Unsupported(MixedTimeBases)")),
    ("two bases in DTEND", "The values of a list in DTSTART or DTEND are read from left to right, each finished before the next", "the first value has the basis of DTSTART, the second is floating",
        "DTSTART:20240603T160000Z\nDTEND:20240604T160000Z,20240604T120000", Err("Unsupported(MixedTimeBases)")),
    ("a basis before a form in DTEND", "The values of a list in DTSTART or DTEND are read from left to right, each finished before the next", "a floating DTEND does not go with a zoned start, and `x` is not reached",
        "DTSTART;TZID=America/New_York:20240603T120000\nDTEND:20240604T160000,x", Err("Unsupported(MixedTimeBases)")),
    ("a form before a basis in DTSTART", "The values of a list in DTSTART or DTEND are read from left to right, each finished before the next", "`x` comes before the floating value",
        "DTSTART:20240604T160000Z,x,20240604T120000", Err("Invalid")),
    ("a leap second in a list in DTSTART", "The values of a list in DTSTART or DTEND are read from left to right, each finished before the next", "the second value is read, and its second is 60, before the list is refused",
        "DTSTART:20240604T120000,20240605T120060", Err("Unsupported(LeapSecond)")),
    ("one basis in a list in DTSTART", "With one basis, as in `DTSTART:20240604T120000,20240605T120000`, the list is `Invalid`", "both are floating, so only the list is left to refuse",
        "DTSTART:20240604T120000,20240605T120000", Err("Invalid")),
    ("one basis in a list in DTEND", "With one basis, as in `DTSTART:20240604T120000,20240605T120000`, the list is `Invalid`", "both are zoned like the start",
        "DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York:20240603T130000,20240603T140000", Err("Invalid")),
    // The rows of the table of parameters.
    ("row: TZID twice", "A parameter written twice is `Invalid(DuplicateParameter)`, also if both are equal.", "the second TZID comes before the basis and `x`",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=Europe/Berlin;TZID=Europe/Berlin:x", Err("Invalid(DuplicateParameter)")),
    ("row: VALUE twice, the second not taken", "a name written a second time is `Invalid(DuplicateParameter)`, whatever its value", "the name is asked before the value type",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;VALUE=DATE;VALUE=PERIOD:20240604", Err("Invalid(DuplicateParameter)")),
    ("row: empty before an unknown name", "a parameter with an empty value, quoted or not, is `Invalid(EmptyParameter)` before its name is looked at", "the first parameter is empty",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;TZID=;X-A=1:x", Err("Invalid(EmptyParameter)")),
    ("row: VALUE twice, the first not taken", "a value type that the line does not take is `Unsupported(Reason::ValueType)`", "EXDATE takes no PERIOD, which shows at the first parameter",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;VALUE=PERIOD;VALUE=PERIOD:20240604", Err("Unsupported(ValueType)")),
    ("row: an unknown name before a repetition", "a name other than TZID and VALUE, also an empty one, is `Unsupported(Reason::Parameter)`", "X-A comes before the second TZID",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York;X-A=1;TZID=America/New_York:x", Err("Unsupported(Parameter)")),
    ("row: no equals sign before an unknown name", "one without `=` is `Invalid(Parameter)`", "the first parameter has no `=`",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;X-A;X-B=1:x", Err("Invalid(Parameter)")),
    ("row: an unknown name before an empty value", "The parameters of these four lines are read from left to right, and all of them before the value.", "X-A comes first",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;X-A=1;TZID=:x", Err("Unsupported(Parameter)")),
    ("row: TZID with a DATE", "TZID together with `VALUE=DATE` is `Invalid(DateParameters)`.", "each parameter alone has no fault",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York;VALUE=DATE:20240604", Err("Invalid(DateParameters)")),
    ("row: TZID with a DATE before an unknown name", "It is found after every parameter has been read with its own fault, and before the value and its basis.", "X-A is read before the two are compared",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York;VALUE=DATE;X-A=1:20240604", Err("Unsupported(Parameter)")),
    // Parameters, each fault on each line where the table has none.
    ("TZID twice in DTSTART", "A parameter written twice is `Invalid(DuplicateParameter)`, also if both are equal.", "both are equal",
        "DTSTART;TZID=America/New_York;TZID=America/New_York:20240603T120000", Err("Invalid(DuplicateParameter)")),
    ("VALUE twice in DTEND", "A parameter written twice is `Invalid(DuplicateParameter)`, also if both are equal.", "both are equal",
        "DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York;VALUE=DATE-TIME;VALUE=DATE-TIME:20240603T130000", Err("Invalid(DuplicateParameter)")),
    ("two zones in an EXDATE", "A parameter written twice is `Invalid(DuplicateParameter)`, also if both are equal.", "they differ, and the name is the same",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;TZID=America/New_York;TZID=Europe/Berlin:20240604T120000", Err("Invalid(DuplicateParameter)")),
    ("no equals sign in DTSTART", "one without `=` is `Invalid(Parameter)`", "TZID without `=`",
        "DTSTART;TZID;X-A=1:x", Err("Invalid(Parameter)")),
    ("an empty parameter", "An empty parameter, as in `EXDATE;:…`, is one without `=`.", "nothing stands between `;` and `:`, so there is no `=`",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;:20240604T160000Z", Err("Invalid(Parameter)")),
    ("an empty value of an unknown name", "a parameter with an empty value, quoted or not, is `Invalid(EmptyParameter)` before its name is looked at", "the empty value comes before the name",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;X-A=:x", Err("Invalid(EmptyParameter)")),
    ("a quoted empty value", "a parameter with an empty value, quoted or not, is `Invalid(EmptyParameter)` before its name is looked at", "quotes with nothing between them",
        "DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=\"\":x", Err("Invalid(EmptyParameter)")),
    ("a quoted empty VALUE", "a parameter with an empty value, quoted or not, is `Invalid(EmptyParameter)` before its name is looked at", "empty comes before the value type",
        "DTSTART;TZID=America/New_York:20240603T120000\nDTEND;VALUE=\"\":x", Err("Invalid(EmptyParameter)")),
    ("an empty value in a repetition", "a parameter with an empty value, quoted or not, is `Invalid(EmptyParameter)` before its name is looked at", "the empty value comes before the name, so before its repetition",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;VALUE=DATE;VALUE=:20240604", Err("Invalid(EmptyParameter)")),
    ("an empty name", "a name other than TZID and VALUE, also an empty one, is `Unsupported(Reason::Parameter)`", "it has an `=` and a value",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;=1:x", Err("Unsupported(Parameter)")),
    ("an empty name with an empty value", "a parameter with an empty value, quoted or not, is `Invalid(EmptyParameter)` before its name is looked at", "the value is asked first",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;=:x", Err("Invalid(EmptyParameter)")),
    ("an unknown name twice", "a name other than TZID and VALUE, also an empty one, is `Unsupported(Reason::Parameter)`", "the first X-A has a fault of its own",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;X-A=1;X-A=1:x", Err("Unsupported(Parameter)")),
    ("an unknown name in DTSTART", "The parameters of these four lines are read from left to right, and all of them before the value.", "before the `Z` and the seconds",
        "DTSTART;TZID=America/New_York;X-A=1:20240603T160060Z", Err("Unsupported(Parameter)")),
    ("an unknown name before a missing equals sign", "The parameters of these four lines are read from left to right, and all of them before the value.", "X-A comes first",
        "DTSTART;TZID=America/New_York:20240603T120000\nDTEND;X-A=1;X-B:x", Err("Unsupported(Parameter)")),
    ("PERIOD in DTSTART", "a value type that the line does not take is `Unsupported(Reason::ValueType)`", "DTSTART takes DATE-TIME and DATE",
        "DTSTART;VALUE=PERIOD:x", Err("Unsupported(ValueType)")),
    ("PERIOD in DTEND", "a value type that the line does not take is `Unsupported(Reason::ValueType)`", "DTEND takes the forms of DTSTART, and X-A comes later",
        "DTSTART;TZID=America/New_York:20240603T120000\nDTEND;VALUE=PERIOD;X-A=1:x", Err("Unsupported(ValueType)")),
    ("TEXT in an RDATE before an empty value", "a value type that the line does not take is `Unsupported(Reason::ValueType)`", "the value type comes first",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;VALUE=TEXT;TZID=:x", Err("Unsupported(ValueType)")),
    // TZID with a DATE.
    ("TZID with a DATE in DTSTART", "TZID together with `VALUE=DATE` is `Invalid(DateParameters)`.", "no other fault",
        "DTSTART;TZID=America/New_York;VALUE=DATE:20240603", Err("Invalid(DateParameters)")),
    ("a DATE with TZID in DTEND", "TZID together with `VALUE=DATE` is `Invalid(DateParameters)`.", "in the other order",
        "DTSTART;TZID=America/New_York:20240603T120000\nDTEND;VALUE=DATE;TZID=America/New_York:20240604", Err("Invalid(DateParameters)")),
    ("TZID with a DATE before the value", "It is found after every parameter has been read with its own fault, and before the value and its basis.", "`x` is not read",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;TZID=America/New_York;VALUE=DATE:x", Err("Invalid(DateParameters)")),
    ("TZID with a DATE before the basis", "It is found after every parameter has been read with its own fault, and before the value and its basis.", "neither Berlin nor a DATE has the basis of the start",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;VALUE=DATE;TZID=Europe/Berlin:20240604", Err("Invalid(DateParameters)")),
    ("a repetition after TZID with a DATE", "It is found after every parameter has been read with its own fault, and before the value and its basis.", "the third parameter is read first",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;VALUE=DATE;TZID=America/New_York;VALUE=DATE:20240604", Err("Invalid(DuplicateParameter)")),
    // Case.
    ("names of parameters in two cases", "The name of a parameter and the value of VALUE compare without regard to case", "`tzid` is TZID",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;tzid=America/New_York;TZID=America/New_York:x", Err("Invalid(DuplicateParameter)")),
    ("VALUE in two cases", "The name of a parameter and the value of VALUE compare without regard to case", "`Value` is VALUE",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;Value=DATE;VALUE=DATE:20240604", Err("Invalid(DuplicateParameter)")),
    ("TZID with a date in lowercase", "The name of a parameter and the value of VALUE compare without regard to case", "`value=date` is `VALUE=DATE`",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York;value=date:20240604", Err("Invalid(DateParameters)")),
    ("DATE in lowercase", "The name of a parameter and the value of VALUE compare without regard to case", "two days from midnight EDT, 04:00Z",
        "DTSTART;value=Date:20240603\nDTEND;VALUE=date:20240605", Ok(&[("20240603T040000Z", "20240605T040000Z")])),
    ("DATE-TIME in lowercase", "The name of a parameter and the value of VALUE compare without regard to case", "noon EDT is 16:00Z",
        "DTSTART;tzid=America/New_York;Value=date-time:20240603T120000\nDURATION:PT1H\nRDATE;value=Date-Time;TzId=America/New_York:20240604T120000", Ok(&[("20240603T160000Z", "20240603T170000Z"), ("20240604T160000Z", "20240604T170000Z")])),
    ("PERIOD in lowercase", "The name of a parameter and the value of VALUE compare without regard to case", "noon EDT is 16:00Z. The start has no length, and the period has two hours",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;value=period;TZID=America/New_York:20240604T120000/PT2H", Ok(&[("20240603T160000Z", "20240603T160000Z"), ("20240604T160000Z", "20240604T180000Z")])),
    // A quoted value of VALUE.
    ("a quoted DATE in DTSTART", "A quoted value of VALUE names no value type and is `Unsupported(Reason::ValueType)`.", "unquoted it is accepted",
        "DTSTART;VALUE=\"DATE\":20240603", Err("Unsupported(ValueType)")),
    ("a quoted DATE-TIME in DTEND", "A quoted value of VALUE names no value type and is `Unsupported(Reason::ValueType)`.", "unquoted it is accepted",
        "DTSTART;TZID=America/New_York:20240603T120000\nDTEND;TZID=America/New_York;VALUE=\"DATE-TIME\":20240603T130000", Err("Unsupported(ValueType)")),
    ("a quoted PERIOD in an RDATE", "A quoted value of VALUE names no value type and is `Unsupported(Reason::ValueType)`.", "unquoted it is a period",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York;VALUE=\"PERIOD\":20240604T120000/PT1H", Err("Unsupported(ValueType)")),
    ("a quoted DATE in an EXDATE before the basis", "A quoted value of VALUE names no value type and is `Unsupported(Reason::ValueType)`.", "parameters come before the basis",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;VALUE=\"DATE\":20240604", Err("Unsupported(ValueType)")),
    ("a quoted DATE with TZID", "A quoted value of VALUE names no value type and is `Unsupported(Reason::ValueType)`.", "its own fault comes before the two together",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York;VALUE=\"DATE\":20240604", Err("Unsupported(ValueType)")),
    ("a quoted DATE in a repetition", "a name written a second time is `Invalid(DuplicateParameter)`, whatever its value", "whatever its value",
        "DTSTART;TZID=America/New_York:20240603T120000\nEXDATE;VALUE=DATE;VALUE=\"DATE\":20240604", Err("Invalid(DuplicateParameter)")),
    ("a quoted TZID", "skips blank lines and accepts a quoted TZID", "quotes mean nothing on TZID",
        "DTSTART;TZID=\"America/New_York\":20240603T120000\nDURATION:PT1H", Ok(&[("20240603T160000Z", "20240603T170000Z")])),
    // The first RDATE that fails at compilation. 01:30 on November 3 is repeated and 02:30 on March 10 is missing.
    ("RDATE repeated, then missing", "The values of all RDATE lines, the starts of periods included, are resolved in the order written, and the first that fails is reported.", "the later instant is written first",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York:20241103T013000,20240310T023000", Err("RepeatedTime")),
    ("RDATE missing, then repeated", "The values of all RDATE lines, the starts of periods included, are resolved in the order written, and the first that fails is reported.", "the other order",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York:20240310T023000,20241103T013000", Err("MissingTime")),
    ("two RDATE lines, repeated first", "The values of all RDATE lines, the starts of periods included, are resolved in the order written, and the first that fails is reported.", "the first line comes first, and its first value has no fault",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York:20240604T120000,20241103T013000\nRDATE;TZID=America/New_York:20240310T023000", Err("RepeatedTime")),
    ("two RDATE lines, missing first", "The values of all RDATE lines, the starts of periods included, are resolved in the order written, and the first that fails is reported.", "the other order",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York:20240310T023000\nRDATE;TZID=America/New_York:20241103T013000", Err("MissingTime")),
    ("a period repeated, then an RDATE missing", "The values of all RDATE lines, the starts of periods included, are resolved in the order written, and the first that fails is reported.", "the start of the period is written first",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20241103T013000/PT1H\nRDATE;TZID=America/New_York:20240310T023000", Err("RepeatedTime")),
    ("an RDATE missing, then a period repeated", "The values of all RDATE lines, the starts of periods included, are resolved in the order written, and the first that fails is reported.", "the other order",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;TZID=America/New_York:20240310T023000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20241103T013000/PT1H", Err("MissingTime")),
    ("two periods, repeated first", "The values of all RDATE lines, the starts of periods included, are resolved in the order written, and the first that fails is reported.", "within one line",
        "DTSTART;TZID=America/New_York:20240603T120000\nRDATE;VALUE=PERIOD;TZID=America/New_York:20241103T013000/PT1H,20240310T023000/PT1H", Err("RepeatedTime")),
];

/// Name, derivation, UTC fragment, window, and the occurrences or `None` if the
/// fragment has to be refused.
pub type Compared = (
    &'static str,
    &'static str,
    &'static str,
    [&'static str; 2],
    Option<&'static [(&'static str, &'static str)]>,
);

/// Cases for the other implementations. Of these the model is asked only for the
/// refusals. It has no BYWEEKNO, and it would list each of the 771 million starts
/// of the dense rule, so `QUERIES` has the same rule from a day before.
pub const COMPARED: &[Compared] = &[
    (
        "week-number",
        "the example of the profile: May 17, 2024 is a Friday of week 20, and so is May 16, 2025",
        "DTSTART:20240517T090000Z\nDURATION:PT1H\nRRULE:FREQ=YEARLY;BYWEEKNO=20;COUNT=2",
        ["20240501T000000Z", "20250601T000000Z"],
        Some(&[
            ("20240517T090000Z", "20240517T100000Z"),
            ("20250516T090000Z", "20250516T100000Z"),
        ]),
    ),
    (
        "negative-duration",
        "§3.8.2.5: a positive duration",
        "DTSTART:20240701T120000Z\nDURATION:-PT1H",
        ["20240601T000000Z", "20240801T000000Z"],
        None,
    ),
    (
        "dtend-before-dtstart",
        "§3.8.2.2: later than DTSTART",
        "DTSTART:20240701T120000Z\nDTEND:20240701T110000Z",
        ["20240601T000000Z", "20240801T000000Z"],
        None,
    ),
    (
        "dense-rule-in-progress",
        "without COUNT the rule has every second",
        "DTSTART:20000101T000000Z\nDURATION:PT1S\nRRULE:FREQ=SECONDLY",
        ["20240603T000000Z", "20240603T000002Z"],
        Some(&[
            ("20240603T000000Z", "20240603T000001Z"),
            ("20240603T000001Z", "20240603T000002Z"),
        ]),
    ),
];

/// Each implementation by the versions that it reports, with its answer where
/// that is not the hand-derived one. comparisons/ends/README.md explains them.
pub const DIFFERENCES: &[(&str, &[&str])] = &[
    ("libical 4.0.9, tzdb 2026f built in", &[
        "days-before-hours: 20241102T043000Z-20241103T053000Z",
        "start-in-gap: 20240310T073000Z-20240311T063000Z",
        "apia-days: D20111229-D20111230 D20111230-D20111231 D20111231-D20120101",
        "daily-through-an-overlap: 20241102T053000Z-20241102T063000Z 20241103T053000Z-20241103T053000Z 20241104T063000Z-20241104T073000Z",
        "yearly-month-day: 20240115T120000Z-20240115T130000Z",
        "rdate-shares-the-length: 20240310T030000Z-20240310T120000Z 20240601T120000Z-20240601T210000Z",
        "largest-page: ",
        "25-hour-day-of-a-timed-event: ",
        "exact-hours-into-the-overlap: 20241103T043000Z-20241103T053000Z",
        "rdate-across-the-change: 20240301T170000Z-20240302T170000Z 20240309T120000Z-20240310T120000Z",
        "zero 090000 to 100000: ",
        "zero 090000 to 090000: 20240102T090000Z-20240102T090000Z",
        "negative-duration: 20240701T120000Z-20240701T110000Z",
        "dtend-before-dtstart: 20240701T120000Z-20240701T110000Z",
    ]),
    ("ical4j 4.5.2, tzdb 2026e bundled", &[
        "apia-days: D20111229-D20111230 D20111230-D20111231 D20111231-D20120101",
        "daily-from-a-gap: 20240310T073000Z-20240310T083000Z 20240311T073000Z-20240311T083000Z",
        "mixed-across-march: 20240309T170000Z-20240310T190000Z",
        "mixed-across-november: 20241102T160000Z-20241103T180000Z",
        "hour 090000 to 090000: 20240102T090000Z-20240102T100000Z",
        "zero 090000 to 090000: 20240102T090000Z-20240102T090000Z",
        "negative-duration: 20240701T120000Z-20240701T110000Z",
        "dtend-before-dtstart: 20240701T120000Z-20240701T110000Z",
    ]),
    ("ical-rs 0.7.3, tzdb 2026f bundled", &[
        "start-in-gap: 20240310T073000Z-20240311T063000Z",
        "apia-days: D20111229-D20111230 D20111230-D20111231 D20111231-D20120101",
        "daily-from-a-gap: 20240310T073000Z-20240310T083000Z 20240311T063000Z-20240311T073000Z 20240312T063000Z-20240312T073000Z",
        "daily-through-a-gap: 20240309T073000Z-20240309T083000Z 20240311T063000Z-20240311T073000Z 20240312T063000Z-20240312T073000Z",
        "week-number: 20240517T090000Z-20240517T100000Z 20240518T090000Z-20240518T100000Z",
        "negative-duration: 20240701T110000Z-20240701T120000Z",
        "dtend-before-dtstart: 20240701T110000Z-20240701T120000Z",
    ]),
];
