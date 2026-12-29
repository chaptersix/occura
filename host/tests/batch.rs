//! Batch calls against the single-schedule API, row by row, and against
//! results derived by hand from docs/host.md and docs/cron.md.
use occura::recurrence::Instant;
use occura_host::{
    open, After, Answers, Batch, Detail, Due, Earliest, Effort, Entries, Format, Groups, Handle,
    NamedPolicy, Pairs, Rows, Status, Stop, ZoneCache, NO_ROW,
};
use std::{collections::BTreeSet, ops::Range, sync::atomic::AtomicBool};

const DAY: i64 = 86_400;
const NEW_YORK: Option<&str> = Some("America/New_York");
const SHAPE: (Status, Detail) = (Status::Invalid, Detail::BatchShape);

fn at(text: &str) -> i64 {
    text.parse::<Instant>().unwrap().unix_seconds()
}

fn all(row: u32) -> Effort {
    Effort {
        row,
        call: u64::MAX,
    }
}

// ------------------------------------------------------------------- inputs

type Row = (
    &'static str,
    &'static str,
    Option<&'static str>,
    Option<&'static str>,
    Option<&'static str>,
);

#[derive(Default)]
struct Table {
    format: Vec<&'static str>,
    text: Vec<&'static str>,
    start: Vec<Option<&'static str>>,
    zone: Vec<Option<&'static str>>,
    policy: Vec<Option<&'static str>>,
    length: Vec<Option<&'static str>>,
}

impl Table {
    fn new(rows: impl IntoIterator<Item = Row>) -> Self {
        let mut t = Self::default();
        for (format, text, start, zone, policy) in rows {
            t.format.push(format);
            t.text.push(text);
            t.start.push(start);
            t.zone.push(zone);
            t.policy.push(policy);
            t.length.push(None);
        }
        t
    }
    fn rows(&self) -> Rows<'_> {
        Rows::new(
            &self.format,
            &self.text,
            &self.start,
            &self.zone,
            &self.policy,
            &self.length,
        )
        .unwrap()
    }
    /// The row through the single-schedule API.
    fn open(&self, i: usize) -> Result<Handle, Stop> {
        let format = Format::from_name(self.format[i])?;
        let policy = self.policy[i].map(NamedPolicy::from_name).transpose()?;
        let (start, zone) = (self.start[i], self.zone[i]);
        open(format, self.text[i], start, zone, policy, self.length[i])
    }
}

/// Both ways to run a call.
enum Mode<'a> {
    Keep(Batch),
    Read(Rows<'a>),
}

macro_rules! either {
    ($mode:expr, $source:ident => $call:expr) => {
        match $mode {
            Mode::Keep($source) => $call,
            Mode::Read($source) => $call,
        }
    };
}

fn modes(table: &Table) -> [Mode<'_>; 2] {
    [Mode::Keep(table.rows().open()), Mode::Read(table.rows())]
}

/// Output columns, filled with values that no call writes.
#[derive(Debug, Clone, PartialEq)]
struct Columns {
    status: Vec<u32>,
    reason: Vec<u32>,
    unix: Vec<i64>,
    more: Vec<bool>,
}

impl Columns {
    fn new(n: usize) -> Self {
        Self {
            status: vec![777; n],
            reason: vec![777; n],
            unix: vec![777; n],
            more: vec![true; n],
        }
    }
    fn answers(&mut self, r: Range<usize>) -> Answers<'_> {
        Answers {
            status: &mut self.status[r.clone()],
            reason: &mut self.reason[r.clone()],
            unix: &mut self.unix[r],
        }
    }
    fn due(&mut self, r: Range<usize>) -> Due<'_> {
        Due {
            status: &mut self.status[r.clone()],
            reason: &mut self.reason[r.clone()],
            more: &mut self.more[r],
        }
    }
}

// ---------------------------------------------------------------- generator

struct Random(u64);

impl Random {
    /// SplitMix64.
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) % n as u64) as usize
    }
    fn pick<T: Copy>(&mut self, of: &[T]) -> T {
        of[self.below(of.len())]
    }
}

fn row(r: &mut Random) -> Row {
    let cron = [
        "30 1 * * *",
        "*/20 1-3 * * *",
        "0 0 */2 * 1",
        "0 30 2 ? * SUN",
        "30 1 ? * 1 *",
        "TZ=America/New_York 0 9 * * *",
        "@reboot",
        "99 * * * *",
        "",
    ];
    let value = [
        "FREQ=DAILY",
        "FREQ=HOURLY;INTERVAL=5",
        "FREQ=DAILY;COUNT=3",
        "FREQ=MONTHLY;BYDAY=2SU",
        "FREQ=OFTEN",
    ];
    let fragment = [
        "DTSTART;TZID=America/New_York:20250307T023000\nRRULE:FREQ=DAILY",
        "DTSTART:20250307T023000Z\nRRULE:FREQ=WEEKLY;COUNT=400",
        "DTSTART;TZID=America/New_York:20250309T023000",
        "DTSTART;TZID=America/New_York:20251102T013000",
        "DTSTART;VALUE=DATE:20250308\nRRULE:FREQ=DAILY;BYDAY=SU,MO",
        "",
        "RRULE:FREQ=DAILY",
    ];
    let starts = [
        Some("20250305T013000Z"),
        Some("20250305T013000"),
        Some("20250305"),
        None,
    ];
    // Most rows should open.
    let zones = [
        None,
        NEW_YORK,
        NEW_YORK,
        NEW_YORK,
        NEW_YORK,
        NEW_YORK,
        Some("Europe/London"),
        Some("Mars/Olympus"),
    ];
    let policies = [
        None,
        None,
        None,
        None,
        None,
        Some("literal-clock"),
        Some("skip-later"),
        Some("reject"),
        Some("pre-transition-elapsed"),
        Some("sometimes"),
    ];
    let format = r.pick(&[
        "rrule-fragment",
        "rrule-value",
        "rrule-value",
        "cron-posix-2017",
        "cron-vixie",
        "cron-quartz",
        "cron-eventbridge",
        "cron-kubernetes",
        "cron-temporal",
        "cron-martian",
    ]);
    let (text, start) = match format {
        "rrule-fragment" => (r.pick(&fragment), None),
        "rrule-value" => (r.pick(&value), r.pick(&starts)),
        _ => (r.pick(&cron), None),
    };
    // Rarely a start where none belongs.
    let start = if r.below(20) == 0 { starts[0] } else { start };
    (format, text, start, r.pick(&zones), r.pick(&policies))
}

struct Case {
    table: Table,
    group: Vec<u32>,
    each: Option<Vec<i64>>,
    after: i64,
    window: Range<i64>,
    items: u32,
    effort: u32,
}

const GROUPS: usize = 5;

impl Case {
    fn new(seed: u64) -> Self {
        let r = &mut Random(seed);
        // Few distinct rows, so that some repeat.
        let pool: Vec<Row> = (0..1 + r.below(30)).map(|_| row(r)).collect();
        let rows: Vec<Row> = (0..r.below(40)).map(|_| r.pick(&pool)).collect();
        // Around the spring change of New York.
        let base = at("20250308T000000Z");
        let cursors = [base, base + DAY, base + 30 * DAY, 0, i64::MIN];
        let starts = [base, base, base, base + DAY, base + 4 * DAY, i64::MAX];
        let mut table = Table::new(rows);
        // Lengths have a stream of their own, so that the other draws do not
        // depend on them. Few are refused, so that most rows have items.
        let l = &mut Random(seed ^ 0x6c65_6e67_7468);
        table.length.fill_with(|| match l.below(40) {
            0 => Some("x"),
            1..=4 => Some("PT90M"),
            5..=8 => Some("P1D"),
            9..=12 => Some("P2W"),
            _ => None,
        });
        let rows = &table.text;
        Self {
            group: rows.iter().map(|_| r.below(GROUPS - 1) as u32).collect(),
            each: (r.below(2) == 0).then(|| rows.iter().map(|_| r.pick(&cursors)).collect()),
            after: r.pick(&cursors),
            window: r.pick(&starts)..base + 3 * DAY,
            items: r.pick(&[1, 2, 3, 8, 0]),
            effort: r.pick(&[0, 3, 50, 10_000, 10_000, 10_000]),
            table,
        }
    }
    fn len(&self) -> usize {
        self.table.text.len()
    }
    fn after(&self, r: Range<usize>) -> After<'_> {
        match &self.each {
            Some(each) => After::Each(&each[r]),
            None => After::All(self.after),
        }
    }
    /// `next` of every row through the single-schedule API.
    fn next(&self) -> Columns {
        let mut out = Columns::new(self.len());
        for i in 0..self.len() {
            let after = self.each.as_ref().map_or(self.after, |e| e[i]);
            let one = self.table.open(i).and_then(|h| h.next(after, self.effort));
            out.status[i] = Status::of(&one).code();
            out.reason[i] = one.as_ref().map_or_else(|s| s.detail.code(), |_| 0);
            out.unix[i] = one.unwrap_or(0);
        }
        out
    }
    /// `between` of every row through the single-schedule API.
    fn due(&self) -> (Columns, Vec<(u64, i64)>) {
        let (mut out, mut pairs) = (Columns::new(self.len()), vec![]);
        for i in 0..self.len() {
            let Range { start, end } = self.window;
            let one = self.table.open(i);
            let one = one.and_then(|h| h.between(start, end, self.items, self.effort));
            out.status[i] = Status::of(&one).code();
            out.reason[i] = one.as_ref().map_or_else(|s| s.detail.code(), |_| 0);
            out.more[i] = one.as_ref().is_ok_and(|p| p.more.is_some());
            pairs.extend(one.iter().flat_map(|p| &p.items).map(|&t| (i as u64, t)));
        }
        (out, pairs)
    }
    /// `overlapping` of every row through the single-schedule API.
    fn spans(&self) -> (Columns, Vec<Entry>) {
        let (mut out, mut entries) = (Columns::new(self.len()), vec![]);
        for i in 0..self.len() {
            let Range { start, end } = self.window;
            let one = self.table.open(i);
            let one = one.and_then(|h| h.overlapping(start, end, self.items, self.effort));
            out.status[i] = Status::of(&one).code();
            out.reason[i] = one.as_ref().map_or_else(|s| s.detail.code(), |_| 0);
            out.more[i] = one.as_ref().is_ok_and(|p| p.more.is_some());
            let items = one.iter().flat_map(|p| &p.items);
            entries.extend(items.map(|o| (i as u64, o.key, o.start, o.end)));
        }
        (out, entries)
    }
}

/// A row, a key, a start and an end.
type Entry = (u64, i64, i64, i64);

/// Room for the output of a `spans` call.
struct Spanned {
    row: Vec<u64>,
    key: Vec<i64>,
    start: Vec<i64>,
    end: Vec<i64>,
}

impl Spanned {
    fn new(room: usize) -> Self {
        Self {
            row: vec![777; room],
            key: vec![777; room],
            start: vec![777; room],
            end: vec![777; room],
        }
    }
    fn entries(&mut self) -> Entries<'_> {
        Entries {
            row: &mut self.row,
            key: &mut self.key,
            start: &mut self.start,
            end: &mut self.end,
        }
    }
    fn first(&self, n: usize) -> impl Iterator<Item = Entry> + '_ {
        (0..n).map(|i| (self.row[i], self.key[i], self.start[i], self.end[i]))
    }
}

/// The rows with an answer, by instant and then by row.
fn sorted(next: &Columns) -> Vec<(i64, u64)> {
    let rows = next.status.iter().zip(&next.unix).enumerate();
    let mut found: Vec<_> = rows
        .filter(|(_, (&s, _))| s == 0)
        .map(|(i, (_, &t))| (t, i as u64))
        .collect();
    found.sort_unstable();
    found
}

/// The least entry of each group.
fn by_group(sorted: &[(i64, u64)], group: &[u32]) -> Vec<(u64, i64)> {
    let least = |g| sorted.iter().find(|e| group[e.1 as usize] as usize == g);
    (0..GROUPS)
        .map(|g| least(g).map_or((NO_ROW, 0), |&(t, row)| (row, t)))
        .collect()
}

// --------------------------------------------------------------- properties

const CASES: u64 = 400;

/// One call over every row.
#[test]
fn a_batch_equals_single_calls() {
    let mut codes = BTreeSet::<u32>::new();
    let mut of_spans = BTreeSet::<u32>::new();
    for seed in 0..CASES {
        let case = Case::new(seed);
        let n = case.len();
        let want = case.next();
        let order = sorted(&want);
        codes.extend(&want.status);
        for mode in modes(&case.table) {
            let mut got = want.clone();
            got.status.fill(777);
            got.unix.fill(777);
            got.reason.fill(777);
            let (after, effort) = (case.after(0..n), all(case.effort));
            let end = either!(&mode, s => s.next(0..n, after, effort, &mut got.answers(0..n)));
            assert_eq!((end, &got), (Ok(None), &want), "{seed}");

            for most in [0, 1, 3, n, n + 2] {
                let (mut row, mut unix) = (vec![0; most], vec![0; most]);
                let mut best = Earliest {
                    row: &mut row,
                    unix: &mut unix,
                    len: 0,
                };
                let out = &mut got.answers(0..n);
                let end = either!(&mode, s => s.earliest(0..n, after, effort, out, &mut best));
                assert_eq!(end, Ok(None));
                let len = best.len;
                let best: Vec<_> = unix.into_iter().zip(row).take(len).collect();
                assert_eq!(best, order[..most.min(order.len())], "{seed}");
                assert_eq!(got, want);
            }

            let (mut row, mut unix) = (vec![NO_ROW; GROUPS], vec![0; GROUPS]);
            let mut best = Groups {
                row: &mut row,
                unix: &mut unix,
            };
            let (out, group) = (&mut got.answers(0..n), &case.group);
            let end = either!(&mode, s => s.least(0..n, group, after, effort, out, &mut best));
            assert_eq!(end, Ok(None));
            let best: Vec<_> = row.into_iter().zip(unix).collect();
            assert_eq!(best, by_group(&order, &case.group), "{seed}");
            assert_eq!(got, want);

            let (mut want, items) = case.due();
            let mut got = Columns::new(n);
            let (mut row, mut unix) = (vec![0; 400], vec![0; 400]);
            let mut pairs = Pairs {
                row: &mut row,
                unix: &mut unix,
            };
            let (window, out) = (case.window.clone(), &mut got.due(0..n));
            let end = either!(&mode, s => s.due(0..n, window, case.items, effort, out, &mut pairs));
            assert_eq!(end, Ok((items.len(), None)), "{seed}");
            want.unix = got.unix.clone();
            assert_eq!(got, want, "{seed}");
            let pairs: Vec<_> = row.into_iter().zip(unix).take(items.len()).collect();
            assert_eq!(pairs, items, "{seed}");

            let (mut want, items) = case.spans();
            let mut got = Columns::new(n);
            let mut room = Spanned::new(400);
            let (window, out) = (case.window.clone(), &mut got.due(0..n));
            let entries = &mut room.entries();
            let end = either!(&mode, s => s.spans(0..n, window, case.items, effort, out, entries));
            assert_eq!(end, Ok((items.len(), None)), "{seed}");
            want.unix = got.unix.clone();
            assert_eq!(got, want, "{seed}");
            assert!(room.first(items.len()).eq(items), "{seed}");
            of_spans.extend(&got.status);
        }
    }
    // The generator reaches every status that a query of these texts can
    // have. The other is input-limit. Known-empty and exhausted are answers
    // of `next` alone.
    assert_eq!(
        codes.into_iter().collect::<Vec<_>>(),
        [0, 1, 2, 3, 4, 5, 6, 8, 9, 10, 11]
    );
    assert_eq!(
        of_spans.into_iter().collect::<Vec<_>>(),
        [0, 3, 4, 5, 6, 8, 9, 10, 11]
    );
}

/// Sub-ranges, a limit for each call and little room for items: the parts
/// together equal one call.
#[test]
fn parts_equal_one_call() {
    let (mut stops, mut full) = (0, 0);
    for seed in 0..CASES {
        let case = Case::new(seed);
        let n = case.len();
        let r = &mut Random(!seed);
        let mut cuts = [0, r.below(n + 1), r.below(n + 1), n];
        cuts.sort_unstable();
        let parts: Vec<_> = cuts.windows(2).map(|w| w[0]..w[1]).collect();
        // From one row to five for each call.
        let call = u64::from(case.effort) * (1 + r.below(5) as u64) + 1;
        let effort = Effort {
            row: case.effort,
            call,
        };
        let want = case.next();
        let (mut want_due, items) = case.due();
        for mode in modes(&case.table) {
            let (mut got, mut same) = (Columns::new(n), Columns::new(n));
            let (mut row, mut unix) = (vec![0; 3], vec![0; 3]);
            let mut first = Earliest {
                row: &mut row,
                unix: &mut unix,
                len: 0,
            };
            let (mut row, mut unix) = (vec![NO_ROW; GROUPS], vec![0; GROUPS]);
            let mut best = Groups {
                row: &mut row,
                unix: &mut unix,
            };
            // The order of the parts does not matter.
            for part in parts.iter().rev() {
                let mut from = Some(part.start);
                while let Some(start) = from {
                    let r = start..part.end;
                    let after = case.after(r.clone());
                    let out = &mut got.answers(r.clone());
                    from =
                        either!(&mode, s => s.earliest(r.clone(), after, effort, out, &mut first))
                            .unwrap();
                    let out = &mut same.answers(r.clone());
                    let group = &case.group[r.clone()];
                    let end = either!(&mode, s => s.least(r.clone(), group, after, effort, out, &mut best));
                    assert_eq!(end, Ok(from));
                    if let Some(next) = from {
                        assert!(next > start);
                        let rest = Status::NotAttempted.code();
                        assert!(got.status[next..part.end].iter().all(|&s| s == rest));
                        assert!(got.unix[next..part.end].iter().all(|&t| t == 0));
                        assert!(got.reason[next..part.end].iter().all(|&c| c == 0));
                        stops += 1;
                    }
                }
            }
            assert_eq!((&got.status, &got.reason), (&want.status, &want.reason));
            assert_eq!(got.unix, want.unix, "{seed}");
            assert_eq!(same, got);
            let order = sorted(&want);
            let first: Vec<_> = (0..first.len)
                .map(|i| (first.unix[i], first.row[i]))
                .collect();
            assert_eq!(first, order[..order.len().min(3)], "{seed}");
            let best: Vec<_> = row.into_iter().zip(unix).collect();
            assert_eq!(best, by_group(&order, &case.group), "{seed}");

            // Let the room for items end every other batch's calls.
            let effort = if seed % 2 == 0 {
                effort
            } else {
                all(case.effort)
            };
            let mut got = Columns::new(n);
            let mut pairs = vec![];
            for part in &parts {
                let mut from = Some(part.start);
                while let Some(start) = from {
                    let room = case.items as usize + r.below(2);
                    let (mut row, mut unix) = (vec![0; room], vec![0; room]);
                    let out = &mut got.due(start..part.end);
                    let mut some = Pairs {
                        row: &mut row,
                        unix: &mut unix,
                    };
                    let (used, end) = either!(&mode, s => s.due(
                        start..part.end, case.window.clone(), case.items, effort, out, &mut some
                    ))
                    .unwrap();
                    pairs.extend(row.into_iter().zip(unix).take(used));
                    from = end;
                    if let Some(next) = end {
                        assert!(next > start, "no progress");
                        let paid = effort.call.checked_div(case.effort.into());
                        full += u32::from(paid != Some((next - start) as u64));
                    }
                }
            }
            want_due.unix = got.unix.clone();
            assert_eq!(got, want_due, "{seed}");
            assert_eq!(pairs, items, "{seed}");

            let (mut want_spans, items) = case.spans();
            let mut got = Columns::new(n);
            let mut entries = vec![];
            for part in &parts {
                let mut from = Some(part.start);
                while let Some(start) = from {
                    let mut some = Spanned::new(case.items as usize + r.below(2));
                    let out = &mut got.due(start..part.end);
                    let (used, end) = either!(&mode, s => s.spans(
                        start..part.end,
                        case.window.clone(),
                        case.items,
                        effort,
                        out,
                        &mut some.entries()
                    ))
                    .unwrap();
                    entries.extend(some.first(used));
                    from = end;
                    if let Some(next) = end {
                        assert!(next > start, "no progress");
                    }
                }
            }
            want_spans.unix = got.unix.clone();
            assert_eq!(got, want_spans, "{seed}");
            assert_eq!(entries, items, "{seed}");
        }
    }
    assert!(stops > 1_000 && full > 100, "{stops} {full}");
}

// ----------------------------------------------------------------- examples

const DAILY: Row = ("cron-posix-2017", "0 0 * * *", None, None, None);

/// One bad row of each kind between good ones.
#[test]
fn a_bad_row_does_not_affect_the_others() {
    // Midnight UTC, and 02:30 in New York, which is 07:30Z before the change
    // of 2025-03-09 and 06:30Z after it.
    let zoned = |policy| ("cron-posix-2017", "30 2 * * *", None, NEW_YORK, policy);
    let table = Table::new([
        DAILY,
        ("cron-posix-2017", "99 * * * *", None, None, None),
        zoned(None),
        ("cron-vixie", "@reboot", None, None, None),
        DAILY,
        (
            "cron-posix-2017",
            "0 0 * * *",
            None,
            Some("Mars/Olympus"),
            None,
        ),
        zoned(Some("reject")),
        ("cron-martian", "0 0 * * *", None, None, None),
        zoned(Some("sometimes")),
        ("rrule-fragment", "", None, None, None),
        zoned(Some("literal-clock")),
    ]);
    let n = table.text.len();
    let base = at("20250309T000000Z");
    let ok = Status::Ok;
    let want = [
        (ok, 0, base + DAY),
        (Status::Invalid, 171, 0),
        (ok, 0, at("20250309T073000Z")),
        (Status::Unsupported, 163, 0),
        (ok, 0, base + DAY),
        (Status::MissingZone, 0, 0),
        (Status::MissingTime, 0, 0),
        (Status::Unsupported, 2, 0),
        (Status::Unsupported, 3, 0),
        (Status::KnownEmpty, 0, 0),
        (ok, 0, at("20250310T063000Z")),
    ];
    for mode in modes(&table) {
        let mut got = Columns::new(n);
        let out = &mut got.answers(0..n);
        let end = either!(&mode, s => s.next(0..n, After::All(base), all(10_000), out));
        assert_eq!(end, Ok(None));
        for (i, (status, reason, unix)) in want.into_iter().enumerate() {
            let row = (got.status[i], got.reason[i], got.unix[i]);
            assert_eq!(row, (status.code(), reason, unix), "{i}");
        }
        // With effort 0, a query that needs work fails and nothing else changes.
        let out = &mut got.answers(0..n);
        let none = Effort { row: 0, call: 0 };
        let end = either!(&mode, s => s.next(0..n, After::All(base), none, out));
        assert_eq!(end, Ok(None));
        for (i, (status, ..)) in want.into_iter().enumerate() {
            let spent = matches!(status, Status::Ok | Status::MissingTime);
            let status = if spent {
                Status::BudgetExceeded
            } else {
                status
            };
            assert_eq!(got.status[i], status.code(), "{i}");
        }
    }
    let batch = table.rows().open();
    assert_eq!(batch.len(), n);
    assert_eq!(batch.get(0).unwrap().unwrap().next(0, 100), Ok(DAY));
    assert_eq!(batch.get(1).unwrap().unwrap_err().detail.code(), 171);
    assert!(batch.get(n).is_none());
}

#[test]
fn due_pairs_and_cursors() {
    let hourly = ("cron-posix-2017", "0 * * * *", None, None, None);
    let table = Table::new([DAILY, hourly, DAILY]);
    for mode in modes(&table) {
        let mut got = Columns::new(3);
        let (mut row, mut unix) = (vec![9; 5], vec![9; 5]);
        let mut pairs = Pairs {
            row: &mut row,
            unix: &mut unix,
        };
        // Midnight of days 0 and 1. The end is not in the window.
        let window = 0..2 * DAY;
        let out = &mut got.due(0..3);
        let end = either!(&mode, s => s.due(0..3, window.clone(), 2, all(10_000), out, &mut pairs));
        // The last row has two items as well, and room for one.
        assert_eq!(end, Ok((4, Some(2))));
        assert_eq!(pairs.row[..4], [0, 0, 1, 1]);
        assert_eq!(pairs.unix[..4], [0, DAY, 0, 3_600]);
        assert_eq!(got.status, [0, 0, 12]);
        assert_eq!(got.more, [false, true, false]);
        let out = &mut got.due(2..3);
        let end = either!(&mode, s => s.due(2..3, window, 2, all(10_000), out, &mut pairs));
        assert_eq!(end, Ok((2, None)));
        assert_eq!(
            (&pairs.row[..2], &pairs.unix[..2]),
            (&[2, 2][..], &[0, DAY][..])
        );
    }
    // The last item of a row with more is a cursor for its handle.
    let batch = table.rows().open();
    let hourly = batch.get(1).unwrap().unwrap();
    let page = hourly.resume(0, 2 * DAY, 3_600, 1, 10_000).unwrap();
    assert_eq!(page.items, [7_200]);
}

/// Apia had no December 30, 2011. Its missing 03:00 projects to 13:00Z of
/// December 29, the last second of the window. See "Labels that a window
/// needs" in docs/cron.md. The window starts more than four days before the
/// change.
#[test]
fn a_day_left_out() {
    let apia = Some("Pacific/Apia");
    let row = |text, policy| ("cron-posix-2017", text, None, apia, Some(policy));
    let daily = "0 3 * * *";
    let rows = [row(daily, "reject"), row(daily, "literal-clock")];
    let mut table = Table::new(rows);
    let hits = ["26", "27", "28", "29"].map(|day| at(&format!("201112{day}T130000Z")));
    let (lo, hi) = (at("20111226T090000Z"), hits[3] + 1);
    for mode in modes(&table) {
        let mut got = Columns::new(2);
        let (mut row, mut unix) = (vec![9; 9], vec![9; 9]);
        let mut pairs = Pairs {
            row: &mut row,
            unix: &mut unix,
        };
        let out = &mut got.due(0..2);
        let end = either!(&mode, s => s.due(0..2, lo..hi, 9, all(10_000), out, &mut pairs));
        assert_eq!(end, Ok((4, None)));
        assert_eq!(got.status, [Status::MissingTime.code(), 0]);
        assert_eq!((&row[..4], &unix[..4]), (&[1; 4][..], &hits[..]));
    }
    // Two days start the search at 09:30:01Z of December 26, as derived in
    // tests/day_changes.rs.
    table.length = vec![Some("P2D"); 2];
    let (lo, hi) = (at("20111229T110000Z"), at("20111229T180000Z"));
    for mode in modes(&table) {
        let mut got = Columns::new(2);
        let mut room = Spanned::new(9);
        let out = &mut got.due(0..2);
        let entries = &mut room.entries();
        let end = either!(&mode, s => s.spans(0..2, lo..hi, 9, all(10_000), out, entries));
        assert_eq!(end, Ok((3, None)));
        assert_eq!(got.status, [Status::MissingTime.code(), 0]);
        // December 27 ends at 03:00 of December 29. December 28 ends at the
        // missing 03:00, which is read with the offset before the change.
        // December 29 ends at 03:00 of December 31, the same instant.
        let ends = [hits[3], hits[3] + DAY, hits[3] + DAY];
        let want = [0, 1, 2].map(|i| (1, hits[i + 1], hits[i + 1], ends[i]));
        assert!(room.first(3).eq(want));
    }
}

/// Ties go to the lower row, whatever the order of the calls.
#[test]
fn ties() {
    let table = Table::new([DAILY; 4]);
    let batch = table.rows().open();
    let mut got = Columns::new(4);
    let (mut row, mut unix) = (vec![0; 2], vec![0; 2]);
    let mut first = Earliest {
        row: &mut row,
        unix: &mut unix,
        len: 0,
    };
    let (mut row, mut unix) = (vec![NO_ROW; 1], vec![0; 1]);
    let mut best = Groups {
        row: &mut row,
        unix: &mut unix,
    };
    for r in [2..4, 0..2] {
        let after = After::All(0);
        let out = &mut got.answers(r.clone());
        batch
            .earliest(r.clone(), after, all(9), out, &mut first)
            .unwrap();
        batch
            .least(r, &[0, 0], after, all(9), out, &mut best)
            .unwrap();
    }
    assert_eq!(
        (&first.row[..], &first.unix[..]),
        (&[0, 1][..], &[DAY; 2][..])
    );
    assert_eq!((best.row[0], best.unix[0]), (0, DAY));
}

// ------------------------------------------------------------------- limits

/// The limit of the call pays for whole rows only.
#[test]
fn effort_of_a_call() {
    let table = Table::new([DAILY; 3]);
    let max = u64::from(u32::MAX);
    for mode in modes(&table) {
        for (row, call, attempted) in [
            (100, 0, 0),
            (100, 99, 0),
            (100, 100, 1),
            (100, 299, 2),
            (100, 300, 3),
            (100, u64::MAX, 3),
            (u32::MAX, 2 * max, 2),
            (u32::MAX, 2 * max - 1, 1),
            (0, 0, 3),
        ] {
            let effort = Effort { row, call };
            let after = After::All(0);
            let want = (attempted < 3).then_some(attempted);
            let mut got = Columns::new(3);
            let skipped = |got: &Columns| got.status.iter().filter(|&&s| s == 12).count();

            let out = &mut got.answers(0..3);
            let end = either!(&mode, s => s.next(0..3, after, effort, out));
            assert_eq!((end, skipped(&got)), (Ok(want), 3 - attempted));

            let (mut rows, mut unix) = ([NO_ROW; 3], [0; 3]);
            let mut best = Earliest {
                row: &mut rows,
                unix: &mut unix,
                len: 0,
            };
            let out = &mut got.answers(0..3);
            let end = either!(&mode, s => s.earliest(0..3, after, effort, out, &mut best));
            assert_eq!((end, skipped(&got)), (Ok(want), 3 - attempted));
            // The query needs effort, so none answers with 0.
            assert_eq!(best.len, if row == 0 { 0 } else { attempted });

            let mut best = Groups {
                row: &mut rows,
                unix: &mut unix,
            };
            let out = &mut got.answers(0..3);
            let end = either!(&mode, s => s.least(0..3, &[0; 3], after, effort, out, &mut best));
            assert_eq!((end, skipped(&got)), (Ok(want), 3 - attempted));

            let mut pairs = Pairs {
                row: &mut rows,
                unix: &mut unix,
            };
            let out = &mut got.due(0..3);
            let end = either!(&mode, s => s.due(0..3, 0..DAY, 1, effort, out, &mut pairs));
            let used = if row == 0 { 0 } else { attempted };
            assert_eq!((end, skipped(&got)), (Ok((used, want)), 3 - attempted));

            let mut room = Spanned::new(3);
            let out = &mut got.due(0..3);
            let entries = &mut room.entries();
            let end = either!(&mode, s => s.spans(0..3, 0..DAY, 1, effort, out, entries));
            assert_eq!((end, skipped(&got)), (Ok((used, want)), 3 - attempted));
        }
    }
}

fn due_of_one(mode: &Mode<'_>, items: u32, room: usize) -> Result<(usize, u32), Stop> {
    let mut got = Columns::new(1);
    let (mut row, mut unix) = (vec![0; room], vec![0; room]);
    let mut pairs = Pairs {
        row: &mut row,
        unix: &mut unix,
    };
    let window = 0..90_000 * 60;
    let effort = all(10_000_000);
    let out = &mut got.due(0..1);
    let end = either!(mode, s => s.due(0..1, window, items, effort, out, &mut pairs));
    end.map(|(used, _)| (used, got.status[0]))
}

fn spans_of_one(mode: &Mode<'_>, items: u32, room: usize) -> Result<(usize, u32), Stop> {
    let mut got = Columns::new(1);
    let mut room = Spanned::new(room);
    let window = 0..90_000 * 60;
    let effort = all(10_000_000);
    let out = &mut got.due(0..1);
    let entries = &mut room.entries();
    let end = either!(mode, s => s.spans(0..1, window, items, effort, out, entries));
    end.map(|(used, _)| (used, got.status[0]))
}

#[test]
fn row_spans_at_the_limit() {
    let table = Table::new([("cron-posix-2017", "* * * * *", None, None, None)]);
    for mode in modes(&table) {
        assert_eq!(spans_of_one(&mode, 1, 1), Ok((1, 0)));
        assert_eq!(spans_of_one(&mode, 65_536, 65_536), Ok((65_536, 0)));
    }
}

#[test]
fn row_spans_past_the_limit() {
    let table = Table::new([("cron-posix-2017", "* * * * *", None, None, None)]);
    for mode in modes(&table) {
        assert_eq!(spans_of_one(&mode, 0, 0), Ok((0, Status::Invalid.code())));
        let past = spans_of_one(&mode, 65_537, 65_537);
        assert_eq!(past, Ok((0, Status::InputLimit.code())));
        // Too little room for one row.
        let stop = spans_of_one(&mode, 2, 1).unwrap_err();
        assert_eq!((stop.status, stop.detail), SHAPE);
    }
}

/// `spans` of each row against `overlapping` of its handle, with a row of
/// every status that it can give. conformance.json has no `spans` batch.
#[test]
fn spans_of_every_status_equal_single_calls() {
    let long: &'static str = " ".repeat(65_537).leak();
    let fragment = |text, zone, policy| ("rrule-fragment", text, None, zone, policy);
    let cron = |text, zone| ("cron-posix-2017", text, None, zone, None);
    let reject = Some("reject");
    let table = Table::new([
        DAILY,
        cron("99 * * * *", None),
        ("cron-vixie", "@reboot", None, None, None),
        cron("0 0 * * *", Some("Mars/Olympus")),
        fragment(
            "DTSTART;TZID=America/New_York:99991231T235959",
            NEW_YORK,
            None,
        ),
        cron(long, None),
        fragment(
            "DTSTART:20250101T000000Z\nRRULE:FREQ=WEEKLY;BYDAY=MO",
            None,
            None,
        ),
        // Both fail in the query, at the third start.
        fragment(
            "DTSTART;TZID=America/New_York:20250307T023000\nRRULE:FREQ=DAILY",
            NEW_YORK,
            reject,
        ),
        fragment(
            "DTSTART;TZID=America/New_York:20251031T013000\nRRULE:FREQ=DAILY",
            NEW_YORK,
            reject,
        ),
        DAILY,
    ]);
    let n = table.text.len();
    let window = at("20250301T000000Z")..at("20251201T000000Z");
    let mut seen = BTreeSet::new();
    for mode in modes(&table) {
        // Enough effort, none, and too little of the call for the last rows.
        for effort in [
            all(10_000),
            all(0),
            Effort {
                row: 10_000,
                call: 90_000,
            },
        ] {
            let mut got = Columns::new(n);
            let mut room = Spanned::new(40);
            let (window, out) = (window.clone(), &mut got.due(0..n));
            let entries = &mut room.entries();
            let end = either!(&mode, s => s.spans(0..n, window.clone(), 3, effort, out, entries));
            let attempted = if effort.call == 90_000 { 9 } else { n };
            let (used, resume) = end.unwrap();
            assert_eq!(resume, (attempted < n).then_some(attempted));
            let mut entries = room.first(used);
            for i in 0..n {
                let one = table.open(i);
                let one = one.and_then(|h| h.overlapping(window.start, window.end, 3, effort.row));
                let want = if i < attempted {
                    let detail = one.as_ref().map_or_else(|s| s.detail.code(), |_| 0);
                    let more = one.as_ref().is_ok_and(|p| p.more.is_some());
                    (Status::of(&one).code(), detail, more)
                } else {
                    (Status::NotAttempted.code(), 0, false)
                };
                assert_eq!((got.status[i], got.reason[i], got.more[i]), want, "{i}");
                if i < attempted {
                    for o in one.iter().flat_map(|p| &p.items) {
                        let entry = (i as u64, o.key, o.start, o.end);
                        assert_eq!(entries.next(), Some(entry), "{i}");
                    }
                }
                seen.insert(want.0);
            }
            assert_eq!(entries.next(), None);
        }
    }
    // Known-empty and exhausted are answers of `next` alone.
    let want: Vec<u32> = Status::ALL.iter().map(|s| s.code()).collect();
    let want: Vec<u32> = want.into_iter().filter(|c| ![1, 2].contains(c)).collect();
    assert_eq!(seen.into_iter().collect::<Vec<_>>(), want);
}

/// Equal rows share their occurrences, and rows that differ in their length
/// alone do not. The days are those of 1970.
#[test]
fn spans_entries_and_cursors() {
    let mut table = Table::new([DAILY; 4]);
    table.length = vec![Some("PT25H"), None, Some("PT25H"), Some("P1D")];
    for mode in modes(&table) {
        let mut got = Columns::new(4);
        let mut room = Spanned::new(5);
        let out = &mut got.due(0..4);
        let entries = &mut room.entries();
        let end = either!(&mode, s => s.spans(0..4, DAY..DAY + 1, 2, all(10_000), out, entries));
        // Midnight of day 0 is in progress for 25 hours, and that of day 1
        // starts. The third row has the two items of the first. The last has
        // one item, for which there is no room.
        assert_eq!(end, Ok((5, Some(3))));
        assert_eq!(got.status, [0, 0, 0, 12]);
        assert_eq!(got.more, [false; 4]);
        let long = |row, t| (row, t, t, t + 25 * 3_600);
        let want = [
            long(0, 0),
            long(0, DAY),
            (1, DAY, DAY, DAY),
            long(2, 0),
            long(2, DAY),
        ];
        assert!(room.first(5).eq(want));
        let out = &mut got.due(3..4);
        let entries = &mut room.entries();
        let end = either!(&mode, s => s.spans(3..4, DAY..DAY + 1, 2, all(10_000), out, entries));
        assert_eq!(end, Ok((1, None)));
        // A day from midnight of day 0 ends where the window starts.
        assert!(room.first(1).eq([(3, DAY, DAY, 2 * DAY)]));
    }
    // The last item of a row with more is a cursor for its handle.
    let batch = table.rows().open();
    let long = batch.get(0).unwrap().unwrap();
    let page = long
        .resume_overlapping(DAY, DAY + 1, 0, 0, 1, 10_000)
        .unwrap();
    assert_eq!(
        page.items.iter().map(|o| o.start).collect::<Vec<_>>(),
        [DAY]
    );
}

#[test]
fn row_items_at_the_limit() {
    let table = Table::new([("cron-posix-2017", "* * * * *", None, None, None)]);
    for mode in modes(&table) {
        assert_eq!(due_of_one(&mode, 1, 1), Ok((1, 0)));
        assert_eq!(due_of_one(&mode, 65_536, 65_536), Ok((65_536, 0)));
    }
}

#[test]
fn row_items_past_the_limit() {
    let table = Table::new([("cron-posix-2017", "* * * * *", None, None, None)]);
    for mode in modes(&table) {
        assert_eq!(due_of_one(&mode, 0, 0), Ok((0, Status::Invalid.code())));
        let past = due_of_one(&mode, 65_537, 65_537);
        assert_eq!(past, Ok((0, Status::InputLimit.code())));
        // Too little room for one row.
        let stop = due_of_one(&mode, 2, 1).unwrap_err();
        assert_eq!((stop.status, stop.detail), SHAPE);
    }
}

/// Every length and range that does not fit is refused and writes nothing.
#[test]
fn shapes() {
    let one = [""];
    let none = [None];
    let bad = |r: Result<Rows<'_>, Stop>| r.map(|_| ()).unwrap_err().detail == Detail::BatchShape;
    assert!(bad(Rows::new(&[], &one, &none, &none, &none, &none)));
    assert!(bad(Rows::new(&one, &[], &none, &none, &none, &none)));
    assert!(bad(Rows::new(&one, &one, &[], &none, &none, &none)));
    assert!(bad(Rows::new(&one, &one, &none, &[], &none, &none)));
    assert!(bad(Rows::new(&one, &one, &none, &none, &[], &none)));
    assert!(bad(Rows::new(&one, &one, &none, &none, &none, &[])));

    let table = Table::new([DAILY; 4]);
    let refused = |end: Result<Option<usize>, Stop>, got: &Columns| {
        let stop = end.unwrap_err();
        assert_eq!((stop.status, stop.detail), SHAPE);
        assert_eq!(*got, Columns::new(got.status.len()));
    };
    for mode in modes(&table) {
        let effort = all(100);
        let zero = After::All(0);
        let mut got = Columns::new(9);
        // Ranges. The last one is empty and fits.
        #[allow(clippy::reversed_empty_ranges)]
        for (r, n) in [
            (0..5, 5),
            (5..5, 0),
            (3..2, 0),
            (0..usize::MAX, 9),
            (usize::MAX..0, 1),
        ] {
            let end = either!(&mode, s => s.next(r, zero, effort, &mut got.answers(0..n)));
            refused(end, &got);
        }
        let end = either!(&mode, s => s.next(4..4, zero, effort, &mut got.answers(0..0)));
        assert_eq!(end, Ok(None));
        // Columns of a range of two rows.
        for lengths in [[1, 2, 2], [2, 3, 2], [2, 2, 1]] {
            let mut out = Answers {
                status: &mut got.status[..lengths[0]],
                reason: &mut got.reason[..lengths[1]],
                unix: &mut got.unix[..lengths[2]],
            };
            let end = either!(&mode, s => s.next(1..3, zero, effort, &mut out));
            refused(end, &got);
            let mut out = Due {
                status: &mut got.status[..lengths[0]],
                reason: &mut got.reason[..lengths[1]],
                more: &mut got.more[..lengths[2]],
            };
            let (mut row, mut unix) = ([0; 9], [0; 9]);
            let mut pairs = Pairs {
                row: &mut row,
                unix: &mut unix,
            };
            let end = either!(&mode, s => s.due(1..3, 0..DAY, 1, effort, &mut out, &mut pairs));
            refused(end.map(|e| e.1), &got);
            let mut out = Due {
                status: &mut got.status[..lengths[0]],
                reason: &mut got.reason[..lengths[1]],
                more: &mut got.more[..lengths[2]],
            };
            let mut room = Spanned::new(9);
            let entries = &mut room.entries();
            let end = either!(&mode, s => s.spans(1..3, 0..DAY, 1, effort, &mut out, entries));
            refused(end.map(|e| e.1), &got);
        }
        // One column of the entries differs, or each has less than a row needs.
        for short in [Some(0), Some(1), Some(2), Some(3), None] {
            let mut room = Spanned::new(if short.is_some() { 2 } else { 1 });
            if let Some(i) = short {
                match i {
                    0 => drop(room.row.pop()),
                    1 => drop(room.key.pop()),
                    2 => drop(room.start.pop()),
                    _ => drop(room.end.pop()),
                }
            }
            let out = &mut got.due(0..2);
            let entries = &mut room.entries();
            let end = either!(&mode, s => s.spans(1..3, 0..DAY, 2, effort, out, entries));
            refused(end.map(|e| e.1), &got);
        }
        for (rows, times) in [(2, 1), (1, 2)] {
            let (mut row, mut unix) = (vec![7; rows], vec![7; times]);
            let mut pairs = Pairs {
                row: &mut row,
                unix: &mut unix,
            };
            let out = &mut got.due(0..2);
            let end = either!(&mode, s => s.due(1..3, 0..DAY, 1, effort, out, &mut pairs));
            refused(end.map(|e| e.1), &got);
        }
        for cursors in [&[0][..], &[0; 3]] {
            let after = After::Each(cursors);
            let end = either!(&mode, s => s.next(1..3, after, effort, &mut got.answers(0..2)));
            refused(end, &got);
        }
        // Columns of the reductions.
        for (rows, times, len) in [(2, 1, 0), (1, 2, 0), (2, 2, 3)] {
            let (mut row, mut unix) = (vec![7; rows], vec![7; times]);
            let mut best = Earliest {
                row: &mut row,
                unix: &mut unix,
                len,
            };
            let out = &mut got.answers(0..2);
            let end = either!(&mode, s => s.earliest(1..3, zero, effort, out, &mut best));
            refused(end, &got);
        }
        let groups: [(&[u32], usize, usize); 5] = [
            (&[0], 2, 2),
            (&[0; 3], 2, 2),
            (&[0, 1], 2, 1),
            (&[0, 2], 2, 2),
            (&[u32::MAX, 0], 2, 2),
        ];
        for (group, rows, times) in groups {
            let (mut row, mut unix) = (vec![NO_ROW; rows], vec![7; times]);
            let mut best = Groups {
                row: &mut row,
                unix: &mut unix,
            };
            let out = &mut got.answers(0..2);
            let end = either!(&mode, s => s.least(1..3, group, zero, effort, out, &mut best));
            refused(end, &got);
            assert_eq!(row, vec![NO_ROW; rows]);
        }
    }
}

#[test]
fn a_batch_can_be_shared_between_threads() {
    fn check<T: Send + Sync + 'static>() {}
    check::<Batch>();
    check::<Handle>();
}

// ------------------------------------------------------------- cancellation

/// The calls of one kind of batch with a flag, as (resume, results).
macro_rules! every_call {
    ($calls:expr, $n:expr) => {{
        let calls = $calls;
        let n = $n;
        let (mut status, mut reason, mut unix) = (vec![99; n], vec![99; n], vec![99; n]);
        let (mut due_status, mut due_reason, mut more) = (vec![99; n], vec![99; n], vec![true; n]);
        let (mut row, mut pair) = (vec![0; 2 * n], vec![0; 2 * n]);
        let (mut key, mut start, mut end) = (vec![0; 2 * n], vec![0; 2 * n], vec![0; 2 * n]);
        let (mut best_row, mut best_unix) = (vec![0; n], vec![0; n]);
        let (mut least_row, mut least_unix) = (vec![NO_ROW; n], vec![0; n]);
        let group: Vec<u32> = (0..n as u32).collect();
        let mut resumes = Vec::new();
        let mut out = Answers {
            status: &mut status,
            reason: &mut reason,
            unix: &mut unix,
        };
        let after = After::All(0);
        resumes.push(calls.next(0..n, after, all(1_000), &mut out).unwrap());
        let mut best = Earliest {
            row: &mut best_row,
            unix: &mut best_unix,
            len: 0,
        };
        let resume = calls.earliest(0..n, after, all(1_000), &mut out, &mut best);
        resumes.push(resume.unwrap());
        let found = best.len;
        let mut best = Groups {
            row: &mut least_row,
            unix: &mut least_unix,
        };
        let resume = calls.least(0..n, &group, after, all(1_000), &mut out, &mut best);
        resumes.push(resume.unwrap());
        let mut state = Due {
            status: &mut due_status,
            reason: &mut due_reason,
            more: &mut more,
        };
        let mut pairs = Pairs {
            row: &mut row,
            unix: &mut pair,
        };
        let window = 0..3 * DAY;
        let (pairs, resume) = calls
            .due(0..n, window.clone(), 2, all(1_000), &mut state, &mut pairs)
            .unwrap();
        resumes.push(resume);
        let mut entries = Entries {
            row: &mut row,
            key: &mut key,
            start: &mut start,
            end: &mut end,
        };
        let (entries, resume) = calls
            .spans(0..n, window, 2, all(1_000), &mut state, &mut entries)
            .unwrap();
        resumes.push(resume);
        (
            resumes,
            status,
            due_status,
            [found, pairs, entries],
            least_row,
        )
    }};
}

#[test]
fn every_call_can_be_cancelled() {
    let row = ("cron-vixie", "0 0 * * *", None, None, None);
    let table = Table::new([row; 3]);
    let rows = table.rows();
    let batch = rows.open();
    let mut caches = [ZoneCache::new(), ZoneCache::new()];
    let [a, b] = &mut caches;

    let set = AtomicBool::new(true);
    let left = Status::NotAttempted.code();
    let nothing = (
        vec![Some(0); 5],
        vec![left; 3],
        vec![left; 3],
        [0; 3],
        vec![NO_ROW; 3],
    );
    assert_eq!(every_call!(rows.until(&set), 3), nothing);
    assert_eq!(every_call!(rows.until(&set).with_cache(a), 3), nothing);
    assert_eq!(every_call!(batch.until(&set), 3), nothing);

    let clear = AtomicBool::new(false);
    let want = every_call!(&rows, 3);
    assert_eq!(want.0, [None; 5]);
    assert_eq!(every_call!(rows.until(&clear), 3), want);
    assert_eq!(every_call!(rows.until(&clear).with_cache(b), 3), want);
    assert_eq!(every_call!(batch.until(&clear), 3), want);
}

/// A call without rows has none to continue from.
#[test]
fn an_empty_range_is_complete_even_if_cancelled() {
    let table = Table::new([]);
    let set = AtomicBool::new(true);
    let mut out = Answers {
        status: &mut [],
        reason: &mut [],
        unix: &mut [],
    };
    let rows = table.rows().until(&set);
    assert_eq!(rows.next(0..0, After::All(0), all(1), &mut out), Ok(None));
}
