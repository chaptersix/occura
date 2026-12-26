//! `open_calendar` of the host API against the reader of `occura`. The model follows
//! docs/host.md: it compiles one event at a time and queries its series, and knows
//! nothing of batches, of kept zones or of shared text. host/tests/calendar_seeds.rs
//! runs the seeds.
use occura::recurrence::ical::{FileZones, Kind, Mode, Stream};
use occura::recurrence::{
    Error, Gap, IanaZone, IanaZones, Instant, Limits, Next, Overlap, Policy, Series, Spans,
    SubDaily, Zone, LITERAL_CLOCK, PRE_TRANSITION,
};
use occura_host::{
    open_calendar, After, Answers, Batch, Calendar, CalendarStop, Detail, Due, Effort, Entries,
    Handle, NamedPolicy, Occurrence, Status, Stop, ZoneSource,
};
use std::collections::BTreeSet;

const WORK: u32 = 2_000;

const METHODS: [&str; 4] = ["", "METHOD:REQUEST", "METHOD:CANCEL", "VERSION:2.0"];
const KINDS: [&str; 5] = ["VEVENT", "VEVENT", "VTODO", "VJOURNAL", "VFREEBUSY"];
const UIDS: [&str; 5] = ["UID:a", "UID:b", "UID:a\\,b", "UID:", ""];
const IDS: [&str; 6] = [
    "",
    "",
    "RECURRENCE-ID:20240604T160000Z",
    "RECURRENCE-ID;TZID=America/New_York:20240604T120000",
    "RECURRENCE-ID;VALUE=DATE:20240604",
    "RECURRENCE-ID;RANGE=THISANDFUTURE:20240605T160000Z",
];
const STARTS: [&str; 10] = [
    "DTSTART:20240603T160000Z",
    "DTSTART;TZID=America/New_York:20240603T120000",
    "DTSTART;TZID=America/New_York:20240310T023000",
    "DTSTART;TZID=America/New_York:20241103T013000",
    "DTSTART;VALUE=DATE:20240603",
    "DTSTART:20240603T120000",
    "DTSTART;TZID=Depot:20240603T120000",
    "DTSTART:99991230T230000Z",
    "DTSTART:20240605T170000Z",
    "",
];
const ENDS: [&str; 7] = [
    "",
    "DURATION:PT1H",
    "DURATION:P2D",
    "DTEND:20240603T170000Z",
    "DTEND;TZID=America/New_York:20240603T130000",
    "DUE:20240603T170000Z",
    "DURATION:PT0S",
];
const RULES: [&str; 8] = [
    "",
    "RRULE:FREQ=DAILY;COUNT=5",
    "RRULE:FREQ=DAILY",
    "RRULE:FREQ=OFTEN",
    "RRULE:FREQ=HOURLY;INTERVAL=5",
    "RRULE:FREQ=DAILY;BYMONTHDAY=3;BYDAY=MO;COUNT=900",
    "RDATE:20240604T160000Z,20240605T160000Z",
    "EXDATE:20240603T160000Z",
];
const EXTRAS: [&str; 7] = [
    "",
    "STATUS:CANCELLED",
    "SEQUENCE:2",
    "SEQUENCE:x",
    "UID:c",
    "SUMMARY:one\r\n  two",
    "BEGIN:VALARM\r\nEND:VALARM",
];
/// For a VTIMEZONE: a name and the lines in it. Two differ from another one of the
/// name, one has a fault, and one has a name that the bundled data knows.
const DEFINITIONS: [(&str, &str); 6] = [
    ("Depot", STANDARD),
    ("America/New_York", STANDARD),
    ("Depot", "BEGIN:DAYLIGHT\r\nDTSTART:20070311T020000\r\nRRULE:FREQ=YEARLY;BYMONTH=3;BYDAY=2SU\r\nTZOFFSETFROM:-0500\r\nTZOFFSETTO:-0400\r\nEND:DAYLIGHT\r\nBEGIN:STANDARD\r\nDTSTART:20071104T020000\r\nRRULE:FREQ=YEARLY;BYMONTH=11;BYDAY=1SU\r\nTZOFFSETFROM:-0400\r\nTZOFFSETTO:-0500\r\nEND:STANDARD"),
    ("Depot", "BEGIN:STANDARD\r\nDTSTART:20240101T000000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+01\r\nEND:STANDARD"),
    ("Depot", "BEGIN:STANDARD\r\nDTSTART:20240101T000000\r\nTZOFFSETFROM:-0300\r\nTZOFFSETTO:-0300\r\nEND:STANDARD"),
    ("Annex", STANDARD),
];
const STANDARD: &str = "BEGIN:STANDARD\r\nDTSTART:20240101T000000\r\nTZOFFSETFROM:+0100\r\nTZOFFSETTO:+0100\r\nEND:STANDARD";
const ZONES: [Option<&str>; 5] = [
    None,
    Some("America/New_York"),
    Some("Asia/Tokyo"),
    Some("Mars/Olympus"),
    Some(""),
];
/// June 1, March 9 and November 1, 2024, and December 30, 9999, at 00:00Z.
const TIMES: [i64; 5] = [
    1_717_200_000,
    1_709_942_400,
    1_730_419_200,
    253_402_128_000,
    i64::MAX,
];

/// The bytes of an input, and zeros after its end.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn next(&mut self) -> usize {
        let (first, rest) = self.0.split_first().unwrap_or((&0, &[]));
        self.0 = rest;
        usize::from(*first)
    }
    fn of<T: Copy>(&mut self, all: &[T]) -> T {
        all[self.next() % all.len()]
    }
    /// Up to 128 hours from one of the times.
    fn time(&mut self) -> i64 {
        let time = self.of(&TIMES);
        time.saturating_add((self.next() as i64 - 128) * 3_600)
    }
}

/// Up to three calendar objects of up to ten components.
fn file(bytes: &mut Bytes<'_>) -> Vec<u8> {
    let mut lines = vec![];
    for _ in 0..1 + bytes.next() % 3 {
        lines.extend(["BEGIN:VCALENDAR".into(), "VERSION:2.0".into()]);
        lines.push(bytes.of(&METHODS).to_string());
        for _ in 0..bytes.next() % 11 {
            let choice = bytes.next();
            let kind = KINDS[choice % KINDS.len()];
            // Often a definition before the component, from the rest of the octet.
            if let Some((name, inside)) = DEFINITIONS.get((choice / KINDS.len()).wrapping_sub(1)) {
                lines.push(format!("BEGIN:VTIMEZONE\r\nTZID:{name}\r\n{inside}"));
                lines.push("END:VTIMEZONE".into());
            }
            lines.push(format!("BEGIN:{kind}"));
            for all in [&UIDS[..], &IDS, &STARTS, &ENDS, &RULES, &EXTRAS] {
                lines.push(bytes.of(all).to_string());
            }
            lines.push(format!("END:{kind}"));
        }
        lines.push("END:VCALENDAR".into());
    }
    lines.retain(|line| !line.is_empty());
    let change = bytes.next();
    let place = bytes.next() * 256 + bytes.next();
    match change {
        1 => lines.truncate(place % lines.len()),
        2 => drop(lines.remove(place % lines.len())),
        _ => {}
    }
    let end = if change == 3 { "\n" } else { "\r\n" };
    let mut text: Vec<u8> = lines
        .iter()
        .flat_map(|l| [l, end])
        .flat_map(str::bytes)
        .collect();
    if change > 3 {
        // What is left of the input, in the place of as many octets.
        let from = place % text.len();
        let to = text.len().min(from + bytes.0.len().min(change % 32));
        text[from..to].copy_from_slice(&bytes.0[..to - from]);
        bytes.0 = &bytes.0[to - from..];
    }
    text
}

/// What a seed reached.
#[derive(Debug, Default)]
pub struct Reached {
    /// The status of the call.
    pub file: u32,
    /// Those of the rows and of the queries on them.
    pub rows: Vec<u32>,
    pub queries: BTreeSet<u32>,
    pub kinds: BTreeSet<&'static str>,
    pub methods: BTreeSet<String>,
    /// Whether an item had a start that is not its key.
    pub moved: bool,
    /// Whether a page was continued.
    pub resumed: bool,
}

fn stop(error: &Error) -> Stop {
    error.clone().into()
}

/// A status, a reason code and an instant, or 0 without one.
type Answer = (u32, u32, i64);

fn answer(result: Result<i64, Stop>) -> Answer {
    let code = Status::of(&result).code();
    let reason = result.map_or_else(|stop| stop.detail.code(), |_| 0);
    (code, reason, result.unwrap_or(0))
}

fn next(series: &Series, after: i64) -> Answer {
    let next = |after| series.next(after, WORK as usize);
    match Instant::from_unix(after).and_then(next) {
        Ok(Next::At(at)) => answer(Ok(at.unix_seconds())),
        Ok(Next::KnownEmpty) => (Status::KnownEmpty.code(), 0, 0),
        Ok(Next::Exhausted) => (Status::Exhausted.code(), 0, 0),
        Err(error) => answer(Err(stop(&error))),
    }
}

type Entry = (i64, i64, i64);

fn items(spans: &Spans) -> Vec<Entry> {
    let items = spans.items().iter();
    items
        .map(|i| (i.key(), i.start(), i.end()))
        .map(|(k, s, e)| (k.unix_seconds(), s.unix_seconds(), e.unix_seconds()))
        .collect()
}

fn entry(item: &Occurrence) -> Entry {
    (item.key, item.start, item.end)
}

struct Queries {
    after: i64,
    start: i64,
    end: i64,
    items: u32,
}

/// The calls of the handle of a row, against its series.
fn check(series: &Series, handle: &Handle, q: &Queries, seen: &mut Reached) {
    let work = WORK as usize;
    let limits = Limits {
        work,
        items: q.items as usize,
    };
    let want = next(series, q.after);
    assert_eq!(answer(handle.next(q.after, WORK)), want);
    seen.queries.insert(want.0);

    let at = if want.0 == 0 { want.2 } else { q.after };
    let found = Instant::from_unix(at).and_then(|at| series.matches(at, work));
    let found = found.map_err(|error| stop(&error));
    assert_eq!(handle.matches(at, WORK), found);
    let absent = handle.end_of(at, WORK).map(drop).unwrap_err().detail;
    let previous = handle.previous(at, WORK).map(drop).unwrap_err().detail;
    let in_range = Instant::from_unix(at).is_ok();
    let own = |detail| if in_range { detail } else { Detail::None };
    assert_eq!(absent, own(Detail::EndQuery));
    assert_eq!(previous, own(Detail::PreviousQuery));

    let window = || Ok(Instant::from_unix(q.start)?..Instant::from_unix(q.end)?);
    let mut want = window().and_then(|window| series.between(window, limits));
    let mut got = handle.between(q.start, q.end, q.items, WORK);
    for _ in 0..3 {
        let (Ok(a), Ok(b)) = (&want, &got) else { break };
        assert!(b
            .items
            .iter()
            .copied()
            .eq(a.items.iter().map(|i| i.unix_seconds())));
        assert_eq!(b.more, a.more.map(Instant::unix_seconds));
        let Some(more) = a.more else { break };
        got = handle.resume(q.start, q.end, more.unix_seconds(), q.items, WORK);
        want = window().and_then(|window| series.resume(window, more, limits));
    }
    assert_eq!(got.err(), want.err().as_ref().map(stop));

    let mut want = window().and_then(|window| series.overlapping(window, limits));
    let mut got = handle.overlapping(q.start, q.end, q.items, WORK);
    for _ in 0..3 {
        let (Ok(a), Ok(b)) = (&want, &got) else { break };
        assert_eq!(b.items.iter().map(entry).collect::<Vec<_>>(), items(a));
        seen.moved |= b.items.iter().any(|item| item.key != item.start);
        let more = a.more().map(|(s, k)| (s.unix_seconds(), k.unix_seconds()));
        assert_eq!(b.more, more);
        let (Some(last), Some((start, key))) = (a.more(), more) else {
            break;
        };
        seen.resumed = true;
        got = handle.resume_overlapping(q.start, q.end, start, key, q.items, WORK);
        want = window().and_then(|window| series.resume_overlapping(window, last, limits));
    }
    seen.queries.insert(Status::of(&got).code());
    assert_eq!(got.err(), want.err().as_ref().map(stop));
}

/// The batch calls against the calls of each row.
fn check_batch(batch: &Batch, q: &Queries) {
    let n = batch.len();
    let effort = Effort {
        row: WORK,
        call: u64::MAX,
    };
    let (mut status, mut reason, mut unix) = (vec![0; n], vec![0; n], vec![0; n]);
    let mut out = Answers {
        status: &mut status,
        reason: &mut reason,
        unix: &mut unix,
    };
    let end = batch.next(0..n, After::All(q.after), effort, &mut out);
    assert_eq!(end, Ok(None));
    for row in 0..n {
        let handle = batch.get(row).unwrap();
        let want = answer(handle.and_then(|handle| handle.next(q.after, WORK)));
        assert_eq!((status[row], reason[row], unix[row]), want);
    }

    let mut more = vec![false; n];
    let mut out = Due {
        status: &mut status,
        reason: &mut reason,
        more: &mut more,
    };
    // A call needs room for one row, even without any.
    let room = (n + 1) * q.items as usize;
    let mut rows = vec![0; room];
    let [mut key, mut start, mut end] = [(); 3].map(|()| vec![0; room]);
    let mut entries = Entries {
        row: &mut rows,
        key: &mut key,
        start: &mut start,
        end: &mut end,
    };
    let window = q.start..q.end;
    let found = batch.spans(0..n, window, q.items, effort, &mut out, &mut entries);
    let (used, None) = found.unwrap() else {
        panic!("stopped with room and effort left")
    };
    let mut got = (0..used).map(|i| (rows[i], (key[i], start[i], end[i])));
    for row in 0..n {
        let handle = batch.get(row).unwrap();
        let want = handle.and_then(|h| h.overlapping(q.start, q.end, q.items, WORK));
        let code = want.as_ref().err().map_or(0, |stop| stop.detail.code());
        let rest = want.as_ref().is_ok_and(|page| page.more.is_some());
        let state = (Status::of(&want).code(), code, rest);
        assert_eq!((status[row], reason[row], more[row]), state);
        for item in want.iter().flat_map(|page| &page.items) {
            assert_eq!(got.next(), Some((row as u64, entry(item))));
        }
    }
    assert_eq!(got.next(), None);
}

/// The table of docs/host.md, by the constants of docs/engine.md.
fn resolution(policy: Option<NamedPolicy>) -> Policy {
    let elapsed = |policy| Policy {
        sub_daily: SubDaily::Elapsed,
        ..policy
    };
    match policy {
        None | Some(NamedPolicy::PreTransition) => PRE_TRANSITION,
        Some(NamedPolicy::LiteralClock) => LITERAL_CLOCK,
        Some(NamedPolicy::SkipLater) => Policy {
            gap: Gap::Skip,
            overlap: Overlap::Later,
            ..PRE_TRANSITION
        },
        Some(NamedPolicy::Reject) => Policy {
            gap: Gap::Error,
            overlap: Overlap::Error,
            ..PRE_TRANSITION
        },
        Some(NamedPolicy::PreTransitionElapsed) => elapsed(PRE_TRANSITION),
        Some(NamedPolicy::LiteralClockElapsed) => elapsed(LITERAL_CLOCK),
        Some(policy) => panic!("{policy:?}: say here what it does"),
    }
}

/// Every series, or the fault of its row with its line.
type Model = Vec<Result<Series, (Stop, usize)>>;

/// The table of docs/host.md, by the modes of docs/icalendar.md.
fn mode(zones: Option<ZoneSource>) -> Mode {
    match zones {
        None | Some(ZoneSource::Bundled) => Mode::ResolverOnly,
        Some(ZoneSource::Unknown) => Mode::UnknownNames,
        Some(ZoneSource::File) => Mode::Always,
        Some(zones) => panic!("{zones:?}: say here what it does"),
    }
}

fn model(
    stream: &Stream<'_>,
    zone: Option<&str>,
    policy: Policy,
    mode: Mode,
) -> Result<Model, Stop> {
    let zone = zone.map(IanaZone::load).transpose();
    let zone = zone.map_err(|error| stop(&error))?;
    let zone: Option<Zone> = zone.map(|zone| zone.as_zone());
    let series = stream.events().map(|event| {
        // One for each event, so that nothing is kept from another.
        let mut zones = FileZones::new(mode, &IanaZones);
        let series = event.compile_with(&mut zones, zone.as_ref(), policy);
        series.map_err(|fault| (stop(fault.error()), fault.line()))
    });
    Ok(series.collect())
}

/// Which component each row is.
fn check_rows(stream: &Stream<'_>, calendar: &Calendar, seen: &mut Reached) {
    let n = stream.events().len();
    assert_eq!(calendar.batch().len(), n);
    for (row, event) in stream.events().enumerate() {
        let kind = match event.kind() {
            Kind::Event => "VEVENT",
            Kind::Todo => "VTODO",
            Kind::Journal => "VJOURNAL",
            kind => panic!("{kind:?}: say here what it is"),
        };
        assert_eq!(calendar.kind(row), Some(kind));
        assert_eq!(calendar.uid(row), event.uid());
        assert_eq!(calendar.method(row), event.method());
        assert_eq!(calendar.line(row), Some(event.line()));
        seen.kinds.insert(kind);
        seen.methods.extend(event.method().map(String::from));
    }
    assert!(calendar.batch().get(n).is_none());
    assert_eq!((calendar.kind(n), calendar.uid(n)), (None, None));
    assert_eq!((calendar.method(n), calendar.line(n)), (None, None));
}

/// Check one input.
pub fn run(data: &[u8]) -> Reached {
    let mut bytes = Bytes(data);
    let zone = bytes.of(&ZONES);
    let octet = bytes.next();
    let policies = NamedPolicy::ALL.len() + 1;
    let policy = NamedPolicy::ALL.get((octet % policies).wrapping_sub(1));
    let zones = ZoneSource::ALL.get((octet / policies % 4).wrapping_sub(1));
    let (policy, zones) = (policy.copied(), zones.copied());
    let after = bytes.time();
    let start = bytes.time();
    let queries = Queries {
        after,
        start,
        end: start.saturating_add(bytes.next() as i64 * 7_200 - 7_200),
        items: 1 + bytes.next() as u32 % 8,
    };
    let text = file(&mut bytes);

    let mut seen = Reached::default();
    let opened = open_calendar(&text, zone, policy, zones);
    seen.file = opened.as_ref().err().map_or(0, |e| e.stop.status.code());
    let refused = |opened: Result<Calendar, CalendarStop>| opened.err().map(|e| (e.stop, e.line));
    let stream = match Stream::read(&text) {
        Ok(stream) => stream,
        Err(fault) => {
            let want = (stop(fault.error()), Some(fault.line()));
            assert_eq!(refused(opened), Some(want));
            return seen;
        }
    };
    let rows = match model(&stream, zone, resolution(policy), mode(zones)) {
        Ok(rows) => rows,
        Err(stop) => {
            assert_eq!(refused(opened), Some((stop, None)));
            return seen;
        }
    };
    let calendar = opened.unwrap();
    check_rows(&stream, &calendar, &mut seen);
    for (row, want) in rows.iter().enumerate() {
        let got = calendar.batch().get(row).unwrap();
        let fault = got.err().zip(calendar.fault_line(row));
        assert_eq!(fault, want.as_ref().err().copied());
        assert_eq!(got.is_ok(), calendar.fault_line(row).is_none());
        seen.rows.push(Status::of(&got).code());
        if let (Ok(series), Ok(handle)) = (want, got) {
            check(series, handle, &queries, &mut seen);
        }
    }
    check_batch(calendar.batch(), &queries);
    seen
}
