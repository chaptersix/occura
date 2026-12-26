//! The `calendars` of host/conformance.json.
#![cfg_attr(not(feature = "ical"), allow(dead_code))]
use super::batch::Call;
use serde::Deserialize;

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Case {
    pub name: String,
    pub source: String,
    pub why: String,
    open: Open,
    expect: Expect,
    /// Made in order over the rows. `best` passes from each to the next.
    calls: Vec<Call>,
}

#[derive(Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Open {
    /// Its UTF-8 is the file.
    text: Option<String>,
    /// In place of `text`, for a file that is not UTF-8: two hexadecimal
    /// digits for each octet.
    octets: Option<String>,
    zone: Option<String>,
    policy: Option<String>,
    /// Absent for the default, `bundled`.
    #[serde(default)]
    zones: Option<String>,
}

/// What `open_calendar` returns.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Expect {
    status: u32,
    /// Absent if the documents do not fix it.
    reason: Option<u32>,
    /// The line of the fault, if the file has it. Absent for status 0.
    line: Option<usize>,
    /// Present for status 0 alone.
    rows: Option<Vec<Row>>,
}

/// Whether a row opened, and which component it is.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Row {
    status: u32,
    reason: Option<u32>,
    #[serde(rename = "type")]
    kind: String,
    #[serde(deserialize_with = "present")]
    uid: Option<String>,
    #[serde(deserialize_with = "present")]
    method: Option<String>,
    line: usize,
    #[serde(deserialize_with = "present")]
    fault_line: Option<usize>,
}

/// Without this, serde reads a missing member as `null`.
fn present<'de, D, T>(d: D) -> Result<Option<T>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::deserialize(d)
}

#[cfg(feature = "ical")]
mod run {
    use super::super::batch::{altered, differs, readable_calls, Query, Source};
    use super::super::load;
    use super::*;
    use occura_host::Status;
    use occura_host::{open_calendar, versions, Calendar, CalendarStop, NamedPolicy, ZoneSource};
    use std::collections::BTreeSet;

    fn file(open: &Open) -> Vec<u8> {
        match (&open.text, &open.octets) {
            (Some(text), None) => text.as_bytes().into(),
            (None, Some(digits)) => {
                let digit = |c: &u8| char::from(*c).to_digit(16).expect("a digit") as u8;
                let digits: Vec<_> = digits.as_bytes().iter().map(digit).collect();
                let (octets, rest) = digits.as_chunks::<2>();
                assert!(rest.is_empty(), "an odd number of digits");
                octets.iter().map(|[high, low]| high << 4 | low).collect()
            }
            _ => panic!("either `text` or `octets`"),
        }
    }

    fn open(open: &Open) -> Result<Calendar, CalendarStop> {
        let policy = open.policy.as_deref().map(NamedPolicy::from_name);
        let zones = open.zones.as_deref().map(ZoneSource::from_name);
        let (policy, zones) = (policy.transpose()?, zones.transpose()?);
        open_calendar(&file(open), open.zone.as_deref(), policy, zones)
    }

    fn rows(calendar: &Calendar) -> Vec<Row> {
        let row = |i| {
            let stop = calendar.batch().get(i).unwrap().err();
            Row {
                status: stop.map_or(0, |stop| stop.status.code()),
                reason: Some(stop.map_or(0, |stop| stop.detail.code())),
                kind: calendar.kind(i).unwrap().into(),
                uid: calendar.uid(i).map(String::from),
                method: calendar.method(i).map(String::from),
                line: calendar.line(i).unwrap(),
                fault_line: calendar.fault_line(i),
            }
        };
        (0..calendar.batch().len()).map(row).collect()
    }

    fn mismatch(case: &Case, written_for: &str, running: &str) -> Option<String> {
        let opened = open(&case.open);
        let mut got = Expect {
            status: opened.as_ref().err().map_or(0, |e| e.stop.status.code()),
            reason: Some(opened.as_ref().err().map_or(0, |e| e.stop.detail.code())),
            line: opened.as_ref().err().and_then(|e| e.line),
            rows: opened.as_ref().ok().map(rows),
        };
        // A reason is compared only where the file states one.
        got.reason = got.reason.filter(|_| case.expect.reason.is_some());
        let wanted = case.expect.rows.iter().flatten();
        for (got, want) in got.rows.iter_mut().flatten().zip(wanted) {
            got.reason = got.reason.filter(|_| want.reason.is_some());
        }
        let found = if got != case.expect {
            format!("expected {:?}, got {got:?}", case.expect)
        } else {
            let calendar = opened.ok()?;
            differs(&Source::Kept(calendar.batch()), &case.calls)?
        };
        Some(format!(
            "{} ({}), {found}. The file is for tzdb {written_for} and this build has tzdb \
             {running}",
            case.name, case.source,
        ))
    }

    #[test]
    fn every_calendar() {
        let file = load();
        let running = versions().tzdb;
        let cases = file.calendars.iter();
        let found: Vec<_> = cases
            .filter_map(|case| mismatch(case, &file.tzdb, &running))
            .collect();
        assert!(found.is_empty(), "\n{}", found.join("\n"));
    }

    /// Every way to change one value of an expectation of `open_calendar`.
    fn changed(expect: &Expect) -> Vec<Expect> {
        let mut all = vec![];
        let mut change = |f: &dyn Fn(&mut Expect)| {
            let mut changed = expect.clone();
            f(&mut changed);
            all.push(changed);
        };
        change(&|e| e.status += 1);
        change(&|e| e.line = Some(e.line.map_or(1, |line| line + 1)));
        if expect.reason.is_some() {
            change(&|e| e.reason = e.reason.map(|r| r + 1));
        }
        let Some(rows) = &expect.rows else {
            change(&|e| e.rows = Some(vec![]));
            return all;
        };
        change(&|e| e.rows = None);
        for (i, row) in rows.iter().enumerate() {
            let mut change = |f: &dyn Fn(&mut Row)| {
                change(&|e| f(&mut e.rows.as_mut().unwrap()[i]));
            };
            change(&|r| r.status += 1);
            if row.reason.is_some() {
                change(&|r| r.reason = r.reason.map(|r| r + 1));
            }
            change(&|r| r.kind.push('X'));
            change(&|r| r.uid = r.uid.is_none().then(String::new));
            change(&|r| r.uid = Some("other".into()));
            change(&|r| r.method = r.method.is_none().then(String::new));
            change(&|r| r.method = Some("OTHER".into()));
            change(&|r| r.line += 1);
            change(&|r| r.fault_line = Some(r.fault_line.map_or(1, |line| line + 1)));
        }
        all
    }

    /// As for the single calls.
    #[test]
    fn every_changed_calendar_expectation_is_reported() {
        let reported = |case: &Case| {
            let report = mismatch(case, "2007a", "2026f").unwrap_or_default();
            for part in [&case.name, "2007a", "2026f"] {
                assert!(report.contains(part), "{}: {:?}", case.name, case.expect);
            }
        };
        for case in load().calendars {
            for expect in changed(&case.expect) {
                reported(&Case {
                    expect,
                    ..case.clone()
                });
            }
            for (i, call) in case.calls.iter().enumerate() {
                for expect in altered(&call.expect) {
                    let mut case = case.clone();
                    case.calls[i].expect = expect;
                    reported(&case);
                }
            }
        }
    }

    #[test]
    fn readable_calendar_instants_equal_the_numbers() {
        for case in load().calendars {
            readable_calls(&case.name, &case.calls);
        }
    }

    /// The parts that docs/testing.md says the calendars cover.
    #[test]
    fn calendar_coverage() {
        let cases = load().calendars;
        // As the status of a stream, of a row, or of a row in a call.
        let streams = cases.iter().map(|c| c.expect.status);
        let streams: BTreeSet<_> = streams.collect();
        let rows = cases.iter().flat_map(|c| c.expect.rows.iter().flatten());
        let rows: BTreeSet<_> = rows.map(|row| row.status).collect();
        let calls = cases.iter().flat_map(|c| &c.calls);
        let answers = calls.clone().flat_map(|call| &call.expect.rows);
        let answers: BTreeSet<_> = answers.map(|row| row.status).collect();
        let codes = |all: &[Status]| all.iter().map(|s| s.code()).collect::<BTreeSet<_>>();
        use Status::*;
        let refused = [Ok, Invalid, Unsupported, MissingZone, InputLimit];
        assert_eq!(streams, codes(&refused));
        let opening = [OutOfRange, Unsynchronized, MissingTime, RepeatedTime];
        assert_eq!(rows, codes(&[&refused[..], &opening].concat()));
        assert_eq!(answers, codes(Status::ALL));
        // A file that is not UTF-8, refused and with rows.
        let octets = cases.iter().filter(|c| c.open.octets.is_some());
        let octets = octets.inspect(|c| {
            let file = file(&c.open);
            assert!(std::str::from_utf8(&file).is_err(), "{}", c.name);
        });
        let octets: BTreeSet<_> = octets.map(|c| c.expect.rows.is_some()).collect();
        assert_eq!(octets.len(), 2);
        // The three choices, and none.
        let zones = cases.iter().filter(|c| c.expect.status == 0);
        let zones: BTreeSet<_> = zones.map(|c| c.open.zones.as_deref()).collect();
        let names = ZoneSource::ALL.iter().map(|zones| Some(zones.name()));
        assert_eq!(zones, names.chain([None]).collect());
        let kinds = calls.map(|call| match call.query {
            Query::Next { .. } => 0,
            Query::Due { .. } => 1,
            Query::Spans { .. } => 2,
            Query::Earliest { .. } => 3,
            Query::Least { .. } => 4,
        });
        assert_eq!(kinds.collect::<BTreeSet<_>>().len(), 5);
        for case in &cases {
            let opened = case.expect.status == 0;
            assert_eq!(case.expect.rows.is_some(), opened, "{}", case.name);
            assert!(opened || case.calls.is_empty(), "{}", case.name);
        }
    }
}
