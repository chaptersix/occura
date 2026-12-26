//! The reader of calendar files over whole corpora: every file is read and its
//! events are compiled, and the class of each result is pinned. No result is
//! compared with an instant, so a class says only whether an event gives a
//! series and, if not, with which error.
//!
//! The vendored files run in the sweeps task. `mise run corpora` fetches the
//! LGPL and MPL corpora and runs the same steps on them. See "Calendar files"
//! in docs/performance.md.
//!
//! The classes come from the public reader. Its byte bound is counted by a
//! second copy of its sources, as in `ical_outside.rs`, since the counter is
//! private. The copy brings the reader's own tests of that count with it.
extern crate alloc;

#[allow(unused_imports)]
use occura::recurrence::*;

// This is another copy than the one in `occura::recurrence`, which it hides.
#[allow(dead_code)]
#[path = "../src/recurrence/ical/mod.rs"]
mod ical;

use occura::recurrence::ical::Stream;
use occura::recurrence::{IanaZones, Zone, Zones, PRE_TRANSITION};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};

/// The profile's bound: octets examined for each octet of the input.
const BOUND: usize = 4;

/// The class of each row of a file, in the order of the file: `series`, or the
/// error. A fault of the stream and a file without rows have one class each.
/// TZIDs are those of the bundled data, floating times and dates are read in
/// UTC, and no VTIMEZONE is used.
fn classes(octets: &[u8], utc: &Zone) -> Vec<String> {
    let stream = match Stream::read(octets) {
        Ok(stream) => stream,
        Err(fault) => return vec![format!("stream {:?}", fault.error())],
    };
    let zones: &dyn Zones = &IanaZones;
    let rows: Vec<String> = stream
        .events()
        .map(
            |event| match event.compile(zones, Some(utc), PRE_TRANSITION) {
                Ok(_) => "series".to_string(),
                Err(fault) => format!("{:?}", fault.error()),
            },
        )
        .collect();
    match rows.is_empty() {
        true => vec!["no rows".to_string()],
        false => rows,
    }
}

fn tally<'a>(classes: impl IntoIterator<Item = &'a String>) -> BTreeMap<&'a str, usize> {
    let mut counts = BTreeMap::new();
    for class in classes {
        *counts.entry(class.as_str()).or_insert(0) += 1;
    }
    counts
}

/// Such as `Invalid(Property) 1, series 2`.
fn summary(counts: &BTreeMap<&str, usize>) -> String {
    let parts: Vec<String> = counts.iter().map(|(c, n)| format!("{c} {n}")).collect();
    parts.join(", ")
}

fn within_bound(octets: &[u8]) -> bool {
    let (_, examined) = ical::read_counted(octets);
    examined <= BOUND * octets.len()
}

/// The `.ics` files below a folder, in the order of their paths. Links are not
/// followed.
fn calendars(root: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut folders = vec![root.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).expect("a folder of the corpus") {
            let entry = entry.expect("an entry of the corpus");
            let kind = entry.file_type().expect("the type of an entry");
            let path = entry.path();
            if kind.is_dir() {
                folders.push(path);
            } else if kind.is_file() && path.extension().is_some_and(|end| end == "ics") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

fn utc() -> Zone {
    IanaZones.zone("UTC").expect("UTC is bundled")
}

// ---------------------------------------------------------------- vendored

/// The vendored files whose class is not `series 1`, by their path below
/// `corpus/vendored` without `.ics`. Every other file has exactly that class.
///
/// Some of these depend on work of other issues. `Unsupported(Parameter)` of
/// `caldavtester/recurrenceput-8` is its RANGE=THISANDFUTURE, which issue 198
/// implements. `MissingZone` of `icalendar/calendars-america_new_york` and of
/// `icalendar/calendars-issue_722_timezone_transition_ambiguity` is a TZID that
/// only the file's own VTIMEZONE defines. It moves only if issue 208 changes
/// the reading that this test asks for. Of the fetched files, ten rows have the
/// first reason and two have the second.
#[rustfmt::skip]
const VENDORED: &[(&str, &str)] = &[
    ("caldavtester/alarm-dismissal-5", "Invalid(DurationSyntax) 1"),
    ("caldavtester/availability-2", "no rows 1"),
    ("caldavtester/bulk-simple-4", "series 2"),
    ("caldavtester/errors-2", "stream Invalid(IcalStructure) 1"),
    ("caldavtester/errors-33", "Invalid(Weekday) 1"),
    ("caldavtester/errors-35", "no rows 1"),
    ("caldavtester/errors-45", "Invalid(DurationSyntax) 1"),
    ("caldavtester/errors-47", "Invalid(DurationSyntax) 1"),
    ("caldavtester/errors-48", "Invalid(DurationSyntax) 1"),
    ("caldavtester/errors-49", "MissingZone 1"),
    ("caldavtester/extended-freebusy-14", "no rows 1"),
    ("caldavtester/floating-7", "Invalid(UntilType) 1"),
    ("caldavtester/implicit-automodes-data-1", "Invalid(DurationSyntax) 1"),
    ("caldavtester/polls-simple-1", "no rows 1"),
    ("caldavtester/put-12", "Invalid(DurationSyntax) 1"),
    ("caldavtester/recurrenceput-8", "Unsupported(Parameter) 1"),
    ("caldavtester/rscale-bad-1", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-bad-2", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-chinese-monthday-2", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-chinese-monthday-3", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-chinese-monthday-4", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-chinese-monthday-5", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-chinese-monthly-2", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-chinese-monthly-3", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-chinese-monthly-4", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-chinese-monthly-5", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-ethiopic-2", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-gregorian-monthly-2", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-gregorian-monthly-3", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-gregorian-monthly-4", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-gregorian-monthly-5", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-gregorian-yearly-2", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-gregorian-yearly-3", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-gregorian-yearly-4", "Invalid(DurationSyntax) 1"),
    ("caldavtester/rscale-gregorian-yearly-5", "Invalid(DurationSyntax) 1"),
    ("caldavtester/schedulemaskuid-10", "no rows 1"),
    ("caldavtester/sharing-webcal-rolled-1", "no rows 1"),
    ("caldavtester/timezoneservice-GB", "no rows 1"),
    ("caldavtester/timezoneservice-London", "no rows 1"),
    ("caldavtester/timezoneservice-New_York", "no rows 1"),
    ("calendarserver/test_icalendar-11", "MissingZone 1"),
    ("calendarserver/test_icalendar-233", "Invalid(UntilType) 1"),
    ("calendarserver/test_icalendar-8", "Invalid(UntilType) 1"),
    ("icalendar/calendars-america_new_york", "MissingZone 1"),
    ("icalendar/calendars-bom_calendar", "no rows 1"),
    ("icalendar/calendars-broken_dtstart", "Invalid(DateTimeSyntax) 1"),
    ("icalendar/calendars-broken_ical", "Invalid(Parameter) 1"),
    ("icalendar/calendars-empty_RDATE", "no rows 1"),
    ("icalendar/calendars-fuzz_testcase_0_char_in_component_name", "stream Invalid(IcalStructure) 1"),
    ("icalendar/calendars-fuzz_testcase_invalid_month", "stream Invalid(IcalStructure) 1"),
    ("icalendar/calendars-fuzz_testcase_vtimezone_lone_cr", "stream Invalid(IcalStructure) 1"),
    ("icalendar/calendars-invalid_duration", "OutOfRange 1"),
    ("icalendar/calendars-issue_1081_empty_rdate", "Invalid(DateTimeSyntax) 1"),
    ("icalendar/calendars-issue_1081_freebusy_comma_separated", "no rows 1"),
    ("icalendar/calendars-issue_1081_invalid_rrule_freq", "Invalid(Frequency) 1"),
    ("icalendar/calendars-issue_1081_invalid_start_valid_end", "Invalid(DateTimeSyntax) 1"),
    ("icalendar/calendars-issue_1633_freebusy_with_dates", "no rows 1"),
    ("icalendar/calendars-issue_1633_rdate_with_dates", "Invalid(DateTimeSyntax) 1"),
    ("icalendar/calendars-issue_1633_rdate_with_dates_and_tzid", "Invalid(DateTimeSyntax) 1"),
    ("icalendar/calendars-issue_313_globally_unique_tzid", "MissingZone 3"),
    ("icalendar/calendars-issue_722_missing_VTIMEZONE_custom", "Invalid(IcalUid) 1"),
    ("icalendar/calendars-issue_722_timezone_transition_ambiguity", "MissingZone 4"),
    ("icalendar/calendars-pacific_fiji", "Invalid(DuplicateStart) 1"),
    ("icalendar/calendars-parsing_error_in_UTC_offset", "no rows 1"),
    ("icalendar/calendars-small_bad_calendar", "stream Invalid(IcalStructure) 1"),
    ("icalendar/calendars-timezone_rdate", "Invalid(ContentLine) 1"),
    ("icalendar/events-event_with_recurrence", "stream Invalid(IcalStructure) 1"),
    ("icalendar/events-issue_156_RDATE_with_PERIOD_list", "stream Invalid(IcalStructure) 1"),
    ("icalendar/events-issue_184_broken_representation_of_period", "stream Invalid(IcalStructure) 1"),
    ("icalendar/events-issue_464_invalid_rdate", "stream Invalid(IcalStructure) 1"),
    ("icalendar/timezones-issue_237_brazilia_standard", "stream Invalid(IcalStructure) 1"),
    ("icalendar/timezones-issue_55_parse_error_on_utc_offset_with_seconds", "stream Invalid(IcalStructure) 1"),
    ("libical/Africa-Casablanca", "no rows 1"),
    ("libical/Africa-Juba", "no rows 1"),
    ("libical/Africa-Monrovia", "no rows 1"),
    ("libical/America-Asuncion", "no rows 1"),
    ("libical/America-Caracas", "no rows 1"),
    ("libical/America-Godthab", "no rows 1"),
    ("libical/America-Havana", "no rows 1"),
    ("libical/America-Indiana-Indianapolis", "no rows 1"),
    ("libical/America-New_York", "no rows 1"),
    ("libical/America-Santiago", "no rows 1"),
    ("libical/America-Sao_Paulo", "no rows 1"),
    ("libical/America-St_Johns", "no rows 1"),
    ("libical/Antarctica-Troll", "no rows 1"),
    ("libical/Asia-Amman", "no rows 1"),
    ("libical/Asia-Beirut", "no rows 1"),
    ("libical/Asia-Gaza", "no rows 1"),
    ("libical/Asia-Jerusalem", "no rows 1"),
    ("libical/Asia-Kathmandu", "no rows 1"),
    ("libical/Asia-Kolkata", "no rows 1"),
    ("libical/Asia-Manila", "no rows 1"),
    ("libical/Asia-Pyongyang", "no rows 1"),
    ("libical/Asia-Tehran", "no rows 1"),
    ("libical/Atlantic-Azores", "no rows 1"),
    ("libical/Australia-Lord_Howe", "no rows 1"),
    ("libical/Australia-Sydney", "no rows 1"),
    ("libical/Europe-Amsterdam", "no rows 1"),
    ("libical/Europe-Berlin", "no rows 1"),
    ("libical/Europe-Dublin", "no rows 1"),
    ("libical/Europe-London", "no rows 1"),
    ("libical/Europe-Moscow", "no rows 1"),
    ("libical/Pacific-Apia", "no rows 1"),
    ("libical/Pacific-Chatham", "no rows 1"),
    ("libical/Pacific-Kiritimati", "no rows 1"),
    ("libical/Pacific-Kwajalein", "no rows 1"),
    ("vobject/Component-VCalendarTest-12", "series 3"),
    ("vobject/Component-VCalendarTest-13", "series 3"),
    ("vobject/Component-VCalendarTest-16", "Invalid(IcalUid) 1"),
    ("vobject/Component-VCalendarTest-33", "series 2"),
    ("vobject/FreeBusyGeneratorTest-27", "no rows 1"),
    ("vobject/FreeBusyGeneratorTest-29", "no rows 1"),
    ("vobject/ITip-BrokerProcessReplyTest-6", "Invalid(DateParameters) 1"),
    ("vobject/Recur-EventIterator-ExpandFloatingTimesTest-1", "Invalid(UntilType) 1"),
    ("vobject/Recur-EventIterator-OverrideDurationTest-1", "series 2"),
    ("vobject/Recur-EventIterator-SameDateForRecurringEventsTest-1", "series 4"),
    ("vobject/TimeZoneUtilTest-2", "no rows 1"),
];

#[test]
#[ignore = "sweep: run by `mise run sweeps`"]
fn vendored_files_keep_their_classes() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("corpus/vendored");
    let hashes = include_str!("corpus/vendored.sha256");
    let pinned: BTreeMap<&str, &str> = VENDORED.iter().copied().collect();
    assert_eq!(pinned.len(), VENDORED.len(), "a file is listed twice");
    let utc = utc();
    let (mut names, mut wrong) = (Vec::new(), Vec::new());
    for path in calendars(&root) {
        let below = path.strip_prefix(&root).expect("below the root");
        let name = below
            .with_extension("")
            .to_str()
            .expect("UTF-8")
            .to_string();
        let octets = std::fs::read(&path).expect("a vendored file");
        assert!(within_bound(&octets), "{name}: over the byte bound");
        let found = summary(&tally(&classes(&octets, &utc)));
        let want = pinned.get(name.as_str()).copied().unwrap_or("series 1");
        if found != want {
            wrong.push(format!("    (\"{name}\", \"{found}\"),"));
        }
        names.push(name);
    }
    // Every file of the corpus was there, and every line above names one.
    assert_eq!(names.len(), hashes.lines().count());
    for (name, _) in VENDORED {
        assert!(names.iter().any(|n| n == name), "{name} is not vendored");
    }
    assert!(
        wrong.is_empty(),
        "classes differ from the pins:\n{}",
        wrong.join("\n")
    );
}

// ---------------------------------------------------------------- fetched

/// For each fetched corpus: its folder, the number of its files, and how often
/// each class occurs. Nothing else of these files is written down or printed:
/// no name of a file and nothing of its contents.
#[rustfmt::skip]
const FETCHED: &[(&str, usize, &str)] = &[
    ("icaljs", 49, "Invalid(DateTimeSyntax) 1, Invalid(IcalUid) 3, Invalid(UntilType) 1, \
        Unsupported(MixedTimeBases) 1, Unsupported(MultipleRules) 1, no rows 29, series 14, \
        stream Invalid(ContentLine) 1"),
    ("libical", 1825, "Invalid(DateTimeSyntax) 5, Invalid(EndNotLater) 4, \
        Invalid(EndWithDuration) 1, Invalid(IcalUid) 2, Invalid(MissingStart) 1, MissingZone 2, \
        Unsupported(Parameter) 1, Unsupported(Property) 1, Unsynchronized 2, no rows 1793, \
        series 67, stream Invalid(ContentLine) 4, stream Invalid(IcalStructure) 12, \
        stream Unsupported(IcalVersion) 2"),
    ("recurring", 106, "Invalid(ContentLine) 1, Invalid(DateTimeSyntax) 36, \
        Invalid(EndNotLater) 4, Invalid(IcalMaster) 6, Invalid(IcalUid) 19, \
        Invalid(MissingStart) 1, Invalid(UntilType) 5, Invalid(ZeroLength) 1, \
        Unsupported(MixedTimeBases) 2, Unsupported(MultipleRules) 2, Unsupported(Parameter) 9, \
        Unsupported(Property) 4, Unsupported(RulePart) 1, no rows 1, series 888, \
        stream Invalid(IcalStructure) 1"),
];

/// Reads the corpora that `mise run corpora` puts in `OCCURA_CORPORA`. Without
/// that variable there is nothing to read: CI fetches nothing.
#[test]
#[ignore = "sweep: `mise run corpora` fetches the files"]
fn fetched_corpora_keep_their_classes() {
    let Some(root) = std::env::var_os("OCCURA_CORPORA") else {
        println!("OCCURA_CORPORA is not set: no fetched corpus was read");
        return;
    };
    let root = PathBuf::from(root);
    let utc = utc();
    let mut found = Vec::new();
    let mut over = 0;
    // A panic message could quote a file, so none is printed here.
    let hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(|_| {}));
    for &(folder, ..) in FETCHED {
        let folder_path = root.join(folder);
        if !folder_path.is_dir() {
            found.push((folder, 0, "not fetched".to_string()));
            continue;
        }
        let mut rows = Vec::new();
        let files = calendars(&folder_path);
        for path in &files {
            let Ok(octets) = std::fs::read(path) else {
                rows.push("not readable".to_string());
                continue;
            };
            let result = catch_unwind(AssertUnwindSafe(|| {
                (within_bound(&octets), classes(&octets, &utc))
            }));
            match result {
                Ok((within, found)) => {
                    over += usize::from(!within);
                    rows.extend(found);
                }
                Err(_) => rows.push("panic".to_string()),
            }
        }
        found.push((folder, files.len(), summary(&tally(&rows))));
    }
    std::panic::set_hook(hook);
    for (folder, files, classes) in &found {
        println!("{folder}: {files} files. {classes}");
    }
    assert_eq!(over, 0, "files over the byte bound");
    let found: Vec<_> = found.iter().map(|(a, b, c)| (*a, *b, c.as_str())).collect();
    assert_eq!(found, FETCHED);
}
