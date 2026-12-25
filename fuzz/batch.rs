//! Batch calls of the host API against the single-schedule API. The model
//! follows docs/host.md: it opens and queries one row at a time and knows
//! nothing of chunks or of sharing. A table has up to 255 rows, which
//! `Rows` opens in up to five chunks. Tests in host/src/batch cover the
//! greatest chunks. host/tests/batch_seeds.rs runs the seeds.
use occura_host::{
    open, After, Answers, Batch, Detail, Due, Earliest, Effort, Entries, Format, Groups, Handle,
    NamedPolicy, Pairs, Rows, Status, Stop, NO_ROW,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    ops::Range,
};

/// The most effort for a query that runs. A greater one is used only with a
/// call limit that attempts no row.
const WORK: u32 = 2_000;
/// Calls for one table.
const CALLS: usize = 6;
/// What outputs hold before a call. No call writes these values.
const UNSET: u32 = 777;

const TEXTS: [&str; 24] = [
    "0 0 * * *",
    "30 1 * * *",
    "30 2 * * *",
    "*/20 1-3 * * *",
    "0 30 2 ? * SUN",
    "0 30 1 * * ?",
    "30 1 ? * 1 *",
    "TZ=America/New_York 0 9 * * *",
    "@reboot",
    "99 * * * *",
    "",
    "FREQ=DAILY",
    "FREQ=HOURLY;INTERVAL=5",
    "FREQ=DAILY;COUNT=3",
    "FREQ=MONTHLY;BYDAY=2SU",
    "FREQ=MINUTELY",
    "FREQ=OFTEN",
    "DTSTART;TZID=America/New_York:20250307T023000\nRRULE:FREQ=DAILY",
    "DTSTART:20250307T023000Z\nRRULE:FREQ=WEEKLY;COUNT=400",
    "DTSTART;TZID=America/New_York:20250309T023000",
    "DTSTART;VALUE=DATE:20250308\nRRULE:FREQ=DAILY;BYDAY=SU,MO",
    "DTSTART:20250307T023000Z\nRDATE:20250308T000000Z,20250309T070000Z",
    "DTSTART:20250307T023000Z\nRRULE:FREQ=MONTHLY",
    "RRULE:FREQ=DAILY",
];
const STARTS: [Option<&str>; 6] = [
    None,
    Some("20250305T013000Z"),
    Some("20250305T013000"),
    Some("20250309T023000"),
    Some("20250305"),
    Some(""),
];
const ZONES: [Option<&str>; 7] = [
    None,
    Some("America/New_York"),
    Some("Europe/London"),
    Some("UTC"),
    Some("america/new_york"),
    Some("Mars/Olympus"),
    Some(""),
];

const LENGTHS: [Option<&str>; 9] = [
    None,
    Some("PT90M"),
    Some("P1D"),
    Some("P1DT2H"),
    Some("P2W"),
    Some("PT315537897599S"),
    Some("PT315537897600S"),
    Some("P0D"),
    Some(""),
];

/// 2025-03-08T00:00:00Z, the day before New York springs forward.
const BASE: i64 = 1_741_392_000;
const DAY: i64 = 86_400;
const TIMES: [i64; 14] = [
    BASE,
    BASE + DAY,
    BASE + DAY + 7 * 3_600,
    BASE + 4 * DAY,
    BASE + 30 * DAY,
    // The day of the backward change in New York.
    1_762_041_600,
    0,
    -1,
    // The ends of the years 1 through 9999, and one past each.
    -62_135_596_800,
    -62_135_596_801,
    253_402_300_799,
    253_402_300_800,
    i64::MIN,
    i64::MAX,
];

/// Reads zero once the input is used up.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn next(&mut self) -> usize {
        let Some((&first, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        first.into()
    }
    fn wide(&mut self) -> u64 {
        (0..8).fold(0, |n, _| n << 8 | self.next() as u64)
    }
    /// An entry of a table, or, for 255, up to the next NUL byte.
    fn text(&mut self, of: &[&str]) -> String {
        match self.next() {
            255 => {
                let end = self.0.iter().position(|&b| b == 0);
                let (text, rest) = self.0.split_at(end.unwrap_or(self.0.len()));
                self.0 = rest.get(1..).unwrap_or_default();
                String::from_utf8_lossy(text).into_owned()
            }
            // At and next to the length limits of names and of text.
            n @ 249..=254 => {
                let length = [255, 256, 257, 65_535, 65_536, 65_537][n - 249];
                let mut text = of[self.next() % of.len()].to_string();
                text.extend((text.len()..length).map(|_| ' '));
                text
            }
            n => of[n % of.len()].to_string(),
        }
    }
    fn name(&mut self, of: &[Option<&str>]) -> Option<String> {
        if self.0.first().is_some_and(|&b| b >= 249) {
            return Some(self.text(&["x"]));
        }
        of[self.next() % of.len()].map(str::to_string)
    }
    fn time(&mut self) -> i64 {
        match self.next() {
            255 => self.wide() as i64,
            n @ 128..=254 => BASE + (n as i64 - 128) * 1_800,
            n => TIMES[n % TIMES.len()],
        }
    }
    /// Usually `fit`. Otherwise near it, or any small number.
    fn length(&mut self, fit: usize) -> usize {
        match self.next() {
            0..=239 => fit,
            n @ 240..=243 => fit + (n - 239),
            n @ 244..=247 => fit.saturating_sub(n - 243),
            _ => self.next(),
        }
    }
}

#[derive(Debug, Clone, Default)]
struct Row {
    format: String,
    text: String,
    start: Option<String>,
    zone: Option<String>,
    policy: Option<String>,
    length: Option<String>,
}

impl Row {
    /// Read the columns in `mask` and keep the others, so that many rows
    /// differ in one column.
    fn read(mut self, bytes: &mut Bytes<'_>, mask: usize) -> Self {
        if mask & 1 == 0 {
            self.text = bytes.text(&TEXTS);
        }
        if mask & 2 == 0 {
            let names: Vec<_> = Format::ALL.iter().map(|f| f.name()).collect();
            self.format = bytes.text(&[&names[..], &["", "cron-martian"]].concat());
        }
        if mask & 4 == 0 {
            self.start = bytes.name(&STARTS);
        }
        if mask & 8 == 0 {
            self.zone = bytes.name(&ZONES);
        }
        if mask & 16 == 0 {
            let names = NamedPolicy::ALL.iter().map(|p| Some(p.name()));
            let all: Vec<_> = [None, Some(""), Some("sometimes")]
                .into_iter()
                .chain(names)
                .collect();
            self.policy = bytes.name(&all);
        }
        if mask & 32 == 0 {
            self.length = bytes.name(&LENGTHS);
        }
        self
    }
    fn open(&self) -> Result<Handle, Stop> {
        let format = Format::from_name(&self.format)?;
        let policy = self.policy.as_deref().map(NamedPolicy::from_name);
        let (start, zone) = (self.start.as_deref(), self.zone.as_deref());
        let length = self.length.as_deref();
        open(format, &self.text, start, zone, policy.transpose()?, length)
    }
}

/// The codes of a result, with 0 as the reason of a value.
fn codes<T>(result: &Result<T, Stop>) -> (u32, u32) {
    match result {
        Ok(_) => (Status::Ok.code(), 0),
        Err(stop) => (stop.status.code(), stop.detail.code()),
    }
}

const SKIPPED: (u32, u32) = (Status::NotAttempted as u32, 0);

type Next = ((u32, u32), i64);
/// The key, start and end of each item. `due` has a start alone.
type Page = ((u32, u32), Vec<[i64; 3]>, bool);

/// A call that agreed with the model, and what it reached.
#[derive(Debug)]
#[allow(dead_code)] // Only host/tests/batch_seeds.rs reads the fields.
pub struct Call {
    pub kind: Kind,
    /// Of the range. A misfit range need not lie in the table.
    pub start: usize,
    /// Rows with an answer, or `None` if the arguments do not fit.
    pub attempted: Option<usize>,
    /// Whether the call says where to continue.
    pub cut: bool,
    pub status: Vec<u32>,
}

/// What an input reached.
#[derive(Debug)]
#[allow(dead_code)] // Only host/tests/batch_seeds.rs reads the fields.
pub struct Reached {
    pub rows: usize,
    /// The formats of the rows that opened.
    pub formats: BTreeSet<String>,
    pub calls: Vec<Call>,
}

/// The single-schedule API. `rows` says which schedule each row has.
struct Model<'a> {
    handles: Vec<Result<Handle, Stop>>,
    rows: &'a [usize],
    next: BTreeMap<(usize, i64, u32), Next>,
    calls: Vec<Call>,
}

impl Model<'_> {
    fn next(&mut self, row: usize, after: i64, effort: u32) -> Next {
        let id = self.rows[row];
        let handle = self.handles[id].as_ref();
        *self.next.entry((id, after, effort)).or_insert_with(|| {
            let one = handle.map_err(|s| *s).and_then(|h| h.next(after, effort));
            (codes(&one), one.unwrap_or(0))
        })
    }
    /// The page of `between` for `due`, or of `overlapping` for `spans`.
    fn page(&self, id: usize, q: &Query, items: u32, effort: u32) -> Page {
        let handle = self.handles[id].as_ref().map_err(|s| *s);
        let Range { start, end } = q.window;
        if q.kind == Kind::Spans {
            let one = handle.and_then(|h| h.overlapping(start, end, items, effort));
            let code = codes(&one);
            return one.map_or((code, vec![], false), |p| {
                let items = p.items.iter().map(|o| [o.key, o.start, o.end]);
                (code, items.collect(), p.more.is_some())
            });
        }
        let one = handle.and_then(|h| h.between(start, end, items, effort));
        let code = codes(&one);
        one.map_or((code, vec![], false), |p| {
            let items = p.items.into_iter().map(|t| [0, t, 0]);
            (code, items.collect(), p.more.is_some())
        })
    }
}

/// How many of `n` rows a call attempts.
fn attempts(effort: Effort, n: usize) -> usize {
    if effort.row == 0 {
        return n;
    }
    (effort.call / u64::from(effort.row)).min(n as u64) as usize
}

/// The lengths of the caller's slices, which need not fit.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Lengths {
    status: usize,
    reason: usize,
    /// `unix` or `more`.
    value: usize,
    /// `After::Each` and `group`.
    each: usize,
    group: usize,
    /// The columns of the pairs, the entries or `best`.
    row: usize,
    unix: usize,
    /// The other two columns of the entries.
    key: usize,
    end: usize,
    /// Entries that `Earliest` claims to hold, beyond those it does.
    extra: usize,
}

impl Lengths {
    fn fit(n: usize, room: usize) -> Self {
        Self {
            status: n,
            reason: n,
            value: n,
            each: n,
            group: n,
            row: room,
            unix: room,
            key: room,
            end: room,
            extra: 0,
        }
    }
    fn read(bytes: &mut Bytes<'_>, kind: Kind, n: usize, room: usize) -> Self {
        let mut l = Self::fit(n, room);
        for length in [
            &mut l.status,
            &mut l.reason,
            &mut l.value,
            &mut l.each,
            &mut l.group,
            &mut l.row,
            &mut l.unix,
            &mut l.extra,
        ] {
            *length = bytes.length(*length);
        }
        if kind == Kind::Spans {
            (l.key, l.end) = (bytes.length(l.key), bytes.length(l.end));
        }
        l
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Next,
    Due,
    Earliest,
    Least,
    Spans,
}

impl Kind {
    /// Whether the call writes a page for each row.
    fn pages(self) -> bool {
        matches!(self, Self::Due | Self::Spans)
    }
}

/// The arguments that do not depend on the range of a call.
#[derive(Debug)]
struct Query {
    kind: Kind,
    /// A cursor for every row of the table.
    each: Option<Vec<i64>>,
    after: i64,
    /// A group for every row of the table.
    group: Vec<u32>,
    window: Range<i64>,
    items: u32,
}

/// The outputs of a call. `row` and `time` are the pairs, the rows and starts
/// of the entries, or `best`, which is an input too.
#[derive(Debug, Clone, PartialEq)]
struct Outputs {
    status: Vec<u32>,
    reason: Vec<u32>,
    unix: Vec<i64>,
    more: Vec<bool>,
    row: Vec<u64>,
    time: Vec<i64>,
    key: Vec<i64>,
    end: Vec<i64>,
    len: usize,
}

impl Outputs {
    fn new(kind: Kind, l: &Lengths) -> Self {
        let row = if kind == Kind::Least {
            NO_ROW
        } else {
            UNSET.into()
        };
        Self {
            status: vec![UNSET; l.status],
            reason: vec![UNSET; l.reason],
            unix: vec![UNSET.into(); l.value],
            more: vec![true; l.value],
            row: vec![row; l.row],
            time: vec![UNSET.into(); l.unix],
            key: vec![UNSET.into(); l.key],
            end: vec![UNSET.into(); l.end],
            len: l.extra,
        }
    }
    /// Clear what the contract leaves open after a call that succeeds.
    fn settle(&mut self, kind: Kind, used: usize) {
        match kind {
            Kind::Next => {}
            Kind::Due | Kind::Earliest | Kind::Spans => {
                let used = if kind.pages() { used } else { self.len };
                if kind == Kind::Spans {
                    self.key[used..].fill(0);
                    self.end[used..].fill(0);
                }
                self.row[used..].fill(0);
                self.time[used..].fill(0);
            }
            Kind::Least => {
                for (time, &row) in self.time.iter_mut().zip(&self.row) {
                    *time = if row == NO_ROW { 0 } else { *time };
                }
            }
        }
    }
}

/// The pairs that `due` or the entries that `spans` wrote, 0 for the others, and where to continue.
type End = Result<(usize, Option<usize>), Stop>;

/// `n` values of a column that has one for every row, from `start`.
fn part<T: Copy + Default>(all: &[T], start: usize, n: usize) -> Vec<T> {
    let at = |i| start.checked_add(i).and_then(|i| all.get(i));
    (0..n).map(|i| at(i).copied().unwrap_or_default()).collect()
}

trait Source {
    fn call(&self, q: &Query, r: Range<usize>, e: Effort, l: &Lengths, o: &mut Outputs) -> End;
}

macro_rules! source {
    ($($type:ty),*) => {$(
        impl Source for $type {
            fn call(
                &self,
                q: &Query,
                r: Range<usize>,
                e: Effort,
                l: &Lengths,
                o: &mut Outputs,
            ) -> End {
                let cursors = q.each.as_ref().map(|all| part(all, r.start, l.each));
                let after = cursors.as_ref().map_or(After::All(q.after), |c| After::Each(c));
                let (row, unix) = (&mut o.row[..], &mut o.time[..]);
                if q.kind == Kind::Spans {
                    let mut out = Due {
                        status: &mut o.status,
                        reason: &mut o.reason,
                        more: &mut o.more,
                    };
                    let mut entries = Entries {
                        row,
                        key: &mut o.key,
                        start: unix,
                        end: &mut o.end,
                    };
                    return self.spans(r, q.window.clone(), q.items, e, &mut out, &mut entries);
                }
                if q.kind == Kind::Due {
                    let mut out = Due {
                        status: &mut o.status,
                        reason: &mut o.reason,
                        more: &mut o.more,
                    };
                    let mut pairs = Pairs { row, unix };
                    return self.due(r, q.window.clone(), q.items, e, &mut out, &mut pairs);
                }
                let mut out = Answers {
                    status: &mut o.status,
                    reason: &mut o.reason,
                    unix: &mut o.unix,
                };
                let end = match q.kind {
                    Kind::Next => self.next(r, after, e, &mut out),
                    Kind::Earliest => {
                        let mut best = Earliest { row, unix, len: o.len };
                        let end = self.earliest(r, after, e, &mut out, &mut best);
                        o.len = best.len;
                        end
                    }
                    _ => {
                        let group = part(&q.group, r.start, l.group);
                        self.least(r, &group, after, e, &mut out, &mut Groups { row, unix })
                    }
                };
                end.map(|resume| (0, resume))
            }
        }
    )*};
}
source!(Rows<'_>, Batch);

impl Model<'_> {
    fn fits(&self, q: &Query, r: &Range<usize>, l: &Lengths, len: usize) -> bool {
        if r.start > r.end || r.end > self.rows.len() {
            return false;
        }
        let n = r.end - r.start;
        let cursors = q.kind.pages() || q.each.is_none() || l.each == n;
        let rest = match q.kind {
            Kind::Next => true,
            Kind::Due => l.row == l.unix && q.items as usize <= l.row,
            Kind::Spans => [l.unix, l.key, l.end] == [l.row; 3] && q.items as usize <= l.row,
            Kind::Earliest => l.row == l.unix && len <= l.row,
            Kind::Least => {
                let group = &q.group[r.clone()];
                l.row == l.unix && l.group == n && group.iter().all(|&g| (g as usize) < l.row)
            }
        };
        [l.status, l.reason, l.value] == [n; 3] && cursors && rest
    }

    /// What a call does to outputs of the lengths `l`.
    fn call(
        &mut self,
        q: &Query,
        r: Range<usize>,
        e: Effort,
        l: &Lengths,
        o: &mut Outputs,
    ) -> Result<(usize, Option<usize>), (Status, Detail)> {
        if !self.fits(q, &r, l, o.len) {
            return Err((Status::Invalid, Detail::BatchShape));
        }
        let n = r.end - r.start;
        let attempts = attempts(e, n);
        let (mut done, mut used) = (0, 0);
        let mut found = vec![];
        let mut pages = BTreeMap::new();
        while done < attempts {
            let row = r.start + done;
            if q.kind.pages() {
                let id = self.rows[row];
                let (code, items, more) = pages
                    .entry(id)
                    .or_insert_with(|| self.page(id, q, q.items, e.row));
                let to = used + items.len();
                if to > l.row {
                    break;
                }
                o.row[used..to].fill(row as u64);
                for (at, &[key, start, end]) in (used..).zip(items.iter()) {
                    o.time[at] = start;
                    if q.kind == Kind::Spans {
                        (o.key[at], o.end[at]) = (key, end);
                    }
                }
                used = to;
                (o.status[done], o.reason[done]) = *code;
                o.more[done] = *more;
            } else {
                let after = q.each.as_ref().map_or(q.after, |all| all[row]);
                let (code, unix) = self.next(row, after, e.row);
                (o.status[done], o.reason[done]) = code;
                o.unix[done] = unix;
                if code.0 == Status::Ok.code() {
                    found.push((unix, row as u64));
                }
            }
            done += 1;
        }
        for i in done..n {
            (o.status[i], o.reason[i]) = SKIPPED;
            if q.kind.pages() {
                o.more[i] = false;
            } else {
                o.unix[i] = 0;
            }
        }
        if q.kind == Kind::Earliest {
            found.extend((0..o.len).map(|i| (o.time[i], o.row[i])));
            found.sort_unstable();
            found.truncate(l.row);
            o.len = found.len();
            for (i, (unix, row)) in found.into_iter().enumerate() {
                (o.time[i], o.row[i]) = (unix, row);
            }
        } else if q.kind == Kind::Least {
            for (unix, row) in found {
                let g = q.group[row as usize] as usize;
                if o.row[g] == NO_ROW || (unix, row) < (o.time[g], o.row[g]) {
                    (o.time[g], o.row[g]) = (unix, row);
                }
            }
        }
        Ok((used, (done < n).then_some(r.start + done)))
    }

    /// Make one call and compare everything it writes.
    fn check(
        &mut self,
        source: &impl Source,
        q: &Query,
        r: Range<usize>,
        e: Effort,
        l: &Lengths,
        o: &mut Outputs,
    ) -> End {
        let mut want = o.clone();
        let end = source.call(q, r.clone(), e, l, o);
        assert_eq!(
            end.map_err(|stop| (stop.status, stop.detail)),
            self.call(q, r.clone(), e, l, &mut want),
            "{r:?} {e:?} {l:?} {q:?}"
        );
        if let Ok((used, _)) = end {
            o.settle(q.kind, used);
            want.settle(q.kind, used);
        }
        assert_eq!(*o, want, "{r:?} {e:?} {l:?} {q:?}");
        let skipped = |&&s: &&u32| s == Status::NotAttempted.code();
        self.calls.push(Call {
            kind: q.kind,
            start: r.start,
            attempted: end
                .is_ok()
                .then(|| l.status - o.status.iter().filter(skipped).count()),
            cut: end.is_ok_and(|(_, next)| next.is_some()),
            status: o.status.clone(),
        });
        end
    }
}

fn effort(bytes: &mut Bytes<'_>) -> Effort {
    let row = match bytes.next() {
        255 => bytes.wide() as u32,
        n => [WORK, WORK, 100, 10, 1, 0][n % 6],
    };
    let call = match bytes.next() {
        255 => bytes.wide(),
        n @ 200..=254 => u64::from(row) * (n as u64 - 200) + bytes.next() as u64,
        _ => u64::MAX,
    };
    // Bound the time of an input, not what the call has to compute.
    let call = if row > WORK {
        call % u64::from(row)
    } else {
        call
    };
    Effort { row, call }
}

fn range(bytes: &mut Bytes<'_>, n: usize) -> Range<usize> {
    let mut end = |usual: usize| match bytes.next() {
        0 => usual,
        255 => bytes.wide() as usize,
        250..=254 => n + bytes.next(),
        i => (i * 37) % (n + 1),
    };
    let (a, b) = (end(0), end(n));
    // Seldom reversed.
    if a > b && a <= n && bytes.next() < 240 {
        b..a
    } else {
        a..b
    }
}

/// Divide the table into ranges, cut each short by limits and continue. The
/// outputs together equal those of one call.
fn resume(bytes: &mut Bytes<'_>, model: &mut Model<'_>, rows: &Rows<'_>, batch: &Batch, q: &Query) {
    let n = model.rows.len();
    let work = [WORK, 100, 10, 0][bytes.next() % 4];
    let most = Effort {
        row: work,
        call: u64::MAX,
    };
    // Enough for every item, so that one call needs no other.
    let all = if q.kind.pages() {
        let mut sizes = BTreeMap::new();
        let mut size = |&id| {
            let page = || model.page(id, q, q.items, work).1.len();
            *sizes.entry(id).or_insert_with(page)
        };
        model.rows.iter().map(&mut size).sum()
    } else {
        0
    };
    let width = match q.kind {
        Kind::Next => 0,
        Kind::Due | Kind::Spans => all.max(q.items as usize),
        Kind::Earliest => bytes.next() % 8,
        Kind::Least => q.group.iter().max().map_or(0, |&g| g as usize + 1),
    };
    let fit = Lengths::fit(n, width);
    let mut whole = Outputs::new(q.kind, &fit);
    let end = model.check(batch, q, 0..n, most, &fit, &mut whole);
    assert_eq!(end, Ok((all, None)));

    let mut cuts = [
        0,
        bytes.next() * 37 % (n + 1),
        bytes.next() * 37 % (n + 1),
        n,
    ];
    cuts.sort_unstable();
    let mut parts: Vec<_> = cuts.windows(2).map(|w| w[0]..w[1]).collect();
    // `due` and `spans` append in the order of the rows. A reduction needs
    // no order.
    if !q.kind.pages() && bytes.next() % 2 == 1 {
        parts.reverse();
    }
    let mut total = Outputs::new(q.kind, &fit);
    let (mut used, mut steps) = (0, 0);
    for part in parts {
        let mut from = Some(part.start);
        while let Some(start) = from {
            let r = start..part.end;
            let choice = bytes.next();
            let short = steps < 12;
            steps += 1;
            let effort = if short && choice & 1 == 1 {
                let paid = u64::from(work) * (1 + bytes.next() as u64 % 40);
                let call = paid + bytes.next() as u64 % u64::from(work.max(1));
                Effort { row: work, call }
            } else {
                most
            };
            let room = if q.kind.pages() && short {
                q.items as usize + bytes.next() % 16
            } else {
                width
            };
            let l = Lengths::fit(r.len(), room);
            let mut o = Outputs::new(q.kind, &l);
            if !q.kind.pages() {
                // `best` is passed on.
                (o.row, o.time) = (total.row.clone(), total.time.clone());
                o.len = total.len;
            }
            let end = if choice & 2 == 0 {
                model.check(rows, q, r.clone(), effort, &l, &mut o)
            } else {
                model.check(batch, q, r.clone(), effort, &l, &mut o)
            };
            let (wrote, next) = end.expect("the arguments fit");
            let done = next.map_or(r.len(), |next| next - start);
            assert!(done > 0 || r.is_empty(), "no progress");
            let to = start..start + done;
            total.status[to.clone()].copy_from_slice(&o.status[..done]);
            total.reason[to.clone()].copy_from_slice(&o.reason[..done]);
            total.unix[to.clone()].copy_from_slice(&o.unix[..done]);
            total.more[to].copy_from_slice(&o.more[..done]);
            if q.kind.pages() {
                total.row[used..used + wrote].copy_from_slice(&o.row[..wrote]);
                total.time[used..used + wrote].copy_from_slice(&o.time[..wrote]);
                if q.kind == Kind::Spans {
                    total.key[used..used + wrote].copy_from_slice(&o.key[..wrote]);
                    total.end[used..used + wrote].copy_from_slice(&o.end[..wrote]);
                }
                used += wrote;
            } else {
                (total.row, total.time, total.len) = (o.row, o.time, o.len);
            }
            from = next;
        }
    }
    total.settle(q.kind, used);
    assert_eq!((used, total), (all, whole), "{q:?}");
}

/// Decode an input, make its calls and compare them with the model.
pub fn run(data: &[u8]) -> Reached {
    let mut bytes = Bytes(data);
    let mut pool: Vec<Row> = vec![];
    for i in 0..1 + bytes.next() % 8 {
        let mask = if i == 0 { 0 } else { bytes.next() };
        let last = pool.last().cloned().unwrap_or_default();
        pool.push(last.read(&mut bytes, mask));
    }
    // Rows, cursors and groups each repeat a short pattern of their own.
    let n = bytes.next();
    let mut pattern = |of: usize| -> Vec<usize> {
        let period: Vec<usize> = (0..1 + bytes.next() % 24)
            .map(|_| bytes.next() % of)
            .collect();
        (0..n).map(|i| period[i % period.len()]).collect()
    };
    let ids = pattern(pool.len());
    let cursor = pattern(4);
    let group: Vec<u32> = pattern(5).into_iter().map(|g| g as u32).collect();

    let format: Vec<&str> = ids.iter().map(|&i| &*pool[i].format).collect();
    let text: Vec<&str> = ids.iter().map(|&i| &*pool[i].text).collect();
    let column = |of: fn(&Row) -> &Option<String>| -> Vec<Option<&str>> {
        ids.iter().map(|&i| of(&pool[i]).as_deref()).collect()
    };
    let start = column(|r| &r.start);
    let zone = column(|r| &r.zone);
    let policy = column(|r| &r.policy);
    let length = column(|r| &r.length);

    // Columns of any length.
    let l = [(); 5].map(|()| bytes.length(n).min(n));
    // The lengths are as many as the texts, so this draws no byte.
    let some = Rows::new(
        &format[..l[0]],
        &text[..l[1]],
        &start[..l[2]],
        &zone[..l[3]],
        &policy[..l[4]],
        &length[..l[1]],
    );
    let fits = l.iter().all(|&length| length == l[0]);
    assert_eq!(some.is_ok(), fits, "{l:?}");
    if let Err(stop) = some {
        assert_eq!(
            (stop.status, stop.detail),
            (Status::Invalid, Detail::BatchShape)
        );
    }

    let rows = Rows::new(&format, &text, &start, &zone, &policy, &length);
    let rows = rows.expect("the columns fit");
    let batch = rows.open();
    let mut model = Model {
        handles: pool.iter().map(Row::open).collect(),
        rows: &ids,
        next: BTreeMap::new(),
        calls: vec![],
    };
    assert_eq!((rows.len(), batch.len()), (n, n));
    assert_eq!((rows.is_empty(), batch.is_empty()), (n == 0, n == 0));
    assert!(batch.get(n).is_none());
    for row in 0..n {
        let kept = batch.get(row).expect("a row of the batch");
        let one = kept.and_then(|h| h.next(BASE, WORK));
        let got = (codes(&one), one.unwrap_or(0));
        assert_eq!(got, model.next(row, BASE, WORK), "{:?}", pool[ids[row]]);
    }

    for _ in 0..CALLS {
        let choice = bytes.next();
        let times = [(); 4].map(|()| bytes.time());
        let q = Query {
            // A `due` call with this bit is one of `spans`.
            kind: match [Kind::Next, Kind::Due, Kind::Earliest, Kind::Least][choice % 4] {
                Kind::Due if choice & 16 != 0 => Kind::Spans,
                kind => kind,
            },
            each: (choice & 4 != 0).then(|| cursor.iter().map(|&i| times[i]).collect()),
            after: times[0],
            group: group.clone(),
            window: times[1]..times[2],
            items: match bytes.next() {
                255 => bytes.wide() as u32,
                n @ 250..=254 => [65_535, 65_536, 65_537, 65_538, u32::MAX][n - 250],
                n => (n % 12) as u32,
            },
        };
        if choice & 8 == 0 {
            // One call with arguments that may not fit, both ways.
            let r = range(&mut bytes, n);
            let e = effort(&mut bytes);
            let usual = match q.kind {
                Kind::Due | Kind::Spans => (q.items as usize).min(65_538) + bytes.next(),
                _ => 5,
            };
            let n = r.end.saturating_sub(r.start).min(n);
            let l = Lengths::read(&mut bytes, q.kind, n, usual);
            let mut read = Outputs::new(q.kind, &l);
            let mut kept = read.clone();
            let end = model.check(&rows, &q, r.clone(), e, &l, &mut read);
            assert_eq!(model.check(&batch, &q, r, e, &l, &mut kept), end);
            assert_eq!(read, kept);
        } else {
            let items = q.items.min(65_537);
            resume(&mut bytes, &mut model, &rows, &batch, &Query { items, ..q });
        }
        if bytes.0.is_empty() {
            break;
        }
    }
    let opened = ids.iter().filter(|&&id| model.handles[id].is_ok());
    Reached {
        rows: n,
        formats: opened.map(|&id| pool[id].format.clone()).collect(),
        calls: model.calls,
    }
}
