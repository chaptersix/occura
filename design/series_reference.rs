//! Independent reference model of a series: a master and its overrides.
//!
//! Written from the profile alone: "Overrides" in `docs/rfc5545.md` and "A
//! series and its overrides" in `docs/engine.md`, with the sections that those
//! two refer to. It is simple rather than fast and never calls Occura. The
//! master is read and expanded by `duration_reference.rs`, which gives its
//! starts and ends. The items of a series are then the table under "The items of
//! a series", row by row, and a query filters them.
//!
//! An instant is a count of Unix seconds. A label is one too: the seconds from
//! 1970-01-01T00:00:00 on a wall clock.
//!
//! `Override::read` takes unfolded lines, as a convenience for tests. The syntax
//! of calendar files is not part of the profile, so a malformed date or a line
//! that the model does not know is `NotModelled`.
//!
//! A failed query lists every fault that may be reported, because the profile
//! leaves the choice open when several intervals fail.
//!
//! Work is not counted: there is no budget, and no `BudgetExceeded`. The other
//! limits are those of `duration_reference.rs`. In a zone, a label of the master
//! whose instant falls outside the supported years is dropped here and not
//! reported as `OutOfRange` ("Civil range errors at a transition").

#[allow(dead_code)]
#[path = "duration_reference.rs"]
mod duration_reference;

use duration_reference::{Answer, Source};
pub use duration_reference::{
    Bounded, Fold, Gap, Length, Policy, Side, Window, Zone, DAY, FIRST, LAST, LONGEST, MOST_ITEMS,
    PRE_TRANSITION,
};
use std::collections::{BTreeMap, BTreeSet};

/// "More than 65,536 overrides are `InputLimit`."
pub const MOST_OVERRIDES: usize = 65_536;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fault {
    Invalid,
    /// `Unsupported` for RANGE=THISANDPRIOR or a property of an override.
    Unsupported,
    /// `Unsupported(Reason::MixedTimeBases)`.
    MixedTimeBases,
    MissingTime,
    RepeatedTime,
    OutOfRange,
    InputLimit,
    /// `Invalid(Reason::Cursor)`.
    Cursor,
    /// `Invalid(Reason::RangeOrPageSize)`.
    RangeOrPageSize,
    /// A fault of the master that no rule here depends on.
    Master(duration_reference::Fault),
    /// The input is outside this model, whatever its meaning.
    NotModelled,
}

impl From<duration_reference::Fault> for Fault {
    fn from(fault: duration_reference::Fault) -> Fault {
        use duration_reference::Fault as Of;
        match fault {
            Of::Invalid => Fault::Invalid,
            Of::MixedTimeBases => Fault::MixedTimeBases,
            Of::MissingTime => Fault::MissingTime,
            Of::RepeatedTime => Fault::RepeatedTime,
            Of::OutOfRange => Fault::OutOfRange,
            Of::InputLimit => Fault::InputLimit,
            Of::NotModelled => Fault::NotModelled,
            other => Fault::Master(other),
        }
    }
}

/// The result of a query, or every fault that it may report.
pub type Asked<T> = Result<T, Vec<Fault>>;

// ---------------------------------------------------------------- input

#[derive(Clone, Debug, PartialEq, Eq)]
enum Basis {
    Utc,
    Zoned(String),
    Floating,
    Date,
}

/// The value of a date property, with the parameters TZID and VALUE.
#[derive(Clone, Debug)]
pub struct Written {
    parameters: Vec<String>,
    value: String,
}

impl Written {
    /// The basis and the label.
    fn read(&self) -> Result<(Basis, i64), Fault> {
        let (mut zone, mut date) = (None, false);
        for parameter in &self.parameters {
            match parameter.split_once('=') {
                Some(("TZID", name)) => zone = Some(name.to_string()),
                Some(("VALUE", "DATE")) => date = true,
                Some(("VALUE", "DATE-TIME")) => {}
                _ => return Err(Fault::NotModelled),
            }
        }
        let (body, utc) = match self.value.strip_suffix('Z') {
            Some(body) => (body, true),
            None => (&self.value[..], false),
        };
        let basis = match (zone, date, utc) {
            (None, true, false) => Basis::Date,
            (None, false, true) => Basis::Utc,
            (None, false, false) => Basis::Floating,
            (Some(name), false, false) => Basis::Zoned(name),
            _ => return Err(Fault::NotModelled),
        };
        let midnight = if date { "T000000" } else { "" };
        let form = "%Y%m%dT%H%M%S";
        let label = chrono::NaiveDateTime::parse_from_str(&format!("{body}{midnight}"), form);
        let label = label.map_err(|_| Fault::NotModelled)?;
        Ok((basis, label.and_utc().timestamp()))
    }
}

/// A component with a RECURRENCE-ID. DTSTART, DTEND and DURATION stay as they
/// were written, because those of a dropped or cancelled one are never read.
#[derive(Clone, Debug)]
pub struct Override {
    pub key: Written,
    /// The value of RANGE.
    pub range: Option<String>,
    pub start: Option<Written>,
    pub end: Option<Written>,
    pub duration: Option<String>,
    pub sequence: u64,
    /// DTSTAMP as an instant.
    pub stamp: Option<i64>,
    pub cancelled: bool,
    /// Whether it has RRULE, RDATE or EXDATE.
    pub recurs: bool,
}

impl Override {
    pub fn read(text: &str) -> Result<Override, Fault> {
        let mut lines = BTreeMap::new();
        for line in text.lines() {
            let (head, value) = line.split_once(':').ok_or(Fault::NotModelled)?;
            let mut head = head.split(';').map(String::from);
            let name = head.next().unwrap();
            let written = Written {
                parameters: head.collect(),
                value: value.into(),
            };
            if lines.insert(name, written).is_some() {
                return Err(Fault::NotModelled);
            }
        }
        let mut key = lines.remove("RECURRENCE-ID").ok_or(Fault::NotModelled)?;
        let ranges = |p: &String| p.starts_with("RANGE=");
        let range = key.parameters.iter().position(ranges);
        let range = range.map(|at| key.parameters.remove(at)["RANGE=".len()..].to_string());
        let mut plain = |name: &str| match lines.remove(name) {
            Some(line) if !line.parameters.is_empty() => Err(Fault::NotModelled),
            line => Ok(line.map(|line| line.value)),
        };
        let duration = plain("DURATION")?;
        let sequence = match plain("SEQUENCE")? {
            Some(value) => value.parse().map_err(|_| Fault::NotModelled)?,
            None => 0,
        };
        let cancelled = plain("STATUS")?.is_some_and(|status| status == "CANCELLED");
        let stamp = match lines.remove("DTSTAMP").map(|line| line.read()) {
            Some(Ok((Basis::Utc, stamp))) => Some(stamp),
            Some(_) => return Err(Fault::NotModelled),
            None => None,
        };
        let recurs = ["RRULE", "RDATE", "EXDATE"].map(|name| lines.remove(name).is_some());
        let (start, end) = (lines.remove("DTSTART"), lines.remove("DTEND"));
        if !lines.is_empty() {
            return Err(Fault::NotModelled);
        }
        Ok(Override {
            key,
            range,
            start,
            end,
            duration,
            sequence,
            stamp,
            cancelled,
            recurs: recurs.contains(&true),
        })
    }

    /// Whether this one counts and not `other`, which has the same key and was
    /// given earlier. "Two overrides with one key".
    fn outranks(&self, other: &Override) -> bool {
        (self.sequence, self.stamp) >= (other.sequence, other.stamp)
    }
}

/// A plan compiled from a fragment.
#[derive(Clone, Debug)]
pub struct Master {
    pub fragment: String,
    /// A length attached to the compiled plan.
    pub attached: Option<Length>,
    pub cancelled: bool,
}

// ---------------------------------------------------------------- building

#[derive(Debug)]
struct Compiled {
    plan: Source,
    /// The same starts without a length, for queries about starts alone.
    bare: Source,
    length: Length,
    cancelled: bool,
    /// No RRULE and no date left.
    known_empty: bool,
}

/// An override after "Building a series".
#[derive(Clone, Copy, Debug)]
struct Kept {
    range: bool,
    /// The start, the end and the length. None if it is cancelled.
    stands: Option<(i64, i64, Length)>,
    /// D(o), in seconds.
    shift: i64,
}

#[derive(Debug)]
pub struct Series {
    master: Option<Compiled>,
    basis: Basis,
    zone: Zone,
    policy: Policy,
    /// O, by K(o).
    overrides: BTreeMap<i64, Kept>,
}

/// "Time bases": the basis of the series as far as it is known.
struct Bases {
    of_master: bool,
    known: Option<Basis>,
}

impl Bases {
    fn admit(&mut self, own: &Basis) -> Result<(), Fault> {
        let known = self.known.get_or_insert_with(|| own.clone());
        match (&*known, own) {
            (a, b) if a == b => Ok(()),
            (Basis::Zoned(_), Basis::Utc) => Ok(()),
            (Basis::Utc, Basis::Zoned(_)) if !self.of_master => {
                *known = own.clone();
                Ok(())
            }
            _ => Err(Fault::MixedTimeBases),
        }
    }
}

/// The fragment without its length, and with midnights in the place of dates.
fn without_length(fragment: &str) -> String {
    let kept = fragment.lines().filter(|line| {
        let name = line.split([';', ':']).next().unwrap();
        name != "DTEND" && name != "DURATION"
    });
    let timed = |line: &str| {
        let (head, value) = line.split_once(':').unwrap();
        if head == "RRULE" {
            let part = |part: &str| match part.starts_with("UNTIL=") {
                true => format!("{part}T000000"),
                false => part.to_string(),
            };
            let parts: Vec<String> = value.split(';').map(part).collect();
            return format!("RRULE:{}", parts.join(";"));
        }
        let dates: Vec<String> = value.split(',').map(|d| format!("{d}T000000")).collect();
        format!("{}:{}", head.replace(";VALUE=DATE", ""), dates.join(","))
    };
    let date = fragment.contains(";VALUE=DATE:");
    let lines: Vec<String> = kept
        .map(|line| if date { timed(line) } else { line.to_string() })
        .collect();
    lines.join("\n")
}

fn compile(master: Master, zone: &Zone, policy: Policy) -> Result<(Compiled, Basis), Fault> {
    let plan = duration_reference::read(&master.fragment)?.compile(zone, policy)?;
    let plan = match master.attached {
        Some(length) => plan.attach(length)?,
        None => plan,
    };
    let length = plan.length();
    let bare = duration_reference::read(&without_length(&master.fragment))?;
    let bare = Source::from(bare.compile(zone, policy)?);
    let start = master.fragment.lines().find(|l| l.starts_with("DTSTART"));
    let (head, value) = start.unwrap().split_once(':').unwrap();
    let start = Written {
        parameters: head.split(';').skip(1).map(String::from).collect(),
        value: value.into(),
    };
    let ruled = master.fragment.lines().any(|l| l.starts_with("RRULE"));
    let compiled = Compiled {
        plan: plan.into(),
        known_empty: !ruled && bare.occurrences(LAST + 1).is_empty(),
        bare,
        length,
        cancelled: master.cancelled,
    };
    Ok((compiled, start.read()?.0))
}

/// A label as one instant, or the error of an Error policy.
fn instant(label: i64, basis: &Basis, zone: &Zone, policy: Policy) -> Result<i64, Fault> {
    if *basis == Basis::Utc {
        return Ok(label);
    }
    if let Basis::Zoned(name) = basis {
        if *name != zone.name {
            return Err(Fault::NotModelled);
        }
    }
    zone.resolve(label, policy)?;
    let t = zone.one(label, policy);
    if !supported(t) {
        return Err(Fault::OutOfRange);
    }
    Ok(t)
}

fn supported(t: i64) -> bool {
    (FIRST..=LAST).contains(&t)
}

impl Series {
    /// "Building a series". The zone is UTC for a series in UTC, and the
    /// projection zone for a floating or DATE one.
    pub fn build(
        master: Option<Master>,
        overrides: &[Override],
        zone: &Zone,
        policy: Policy,
    ) -> Result<Series, Fault> {
        // 1. The master.
        let (master, known) = match master {
            Some(master) => {
                let (compiled, basis) = compile(master, zone, policy)?;
                (Some(compiled), Some(basis))
            }
            None => (None, None),
        };
        let mut bases = Bases {
            of_master: known.is_some(),
            known,
        };
        // 2. The limit.
        if overrides.len() > MOST_OVERRIDES {
            return Err(Fault::InputLimit);
        }
        // 3. RANGE, the properties and the key of each.
        let mut keys = Vec::new();
        for o in overrides {
            match o.range.as_deref() {
                None | Some("THISANDFUTURE") => {}
                Some("THISANDPRIOR") => return Err(Fault::Unsupported),
                Some(_) => return Err(Fault::Invalid),
            }
            if o.recurs {
                return Err(Fault::Unsupported);
            }
            let (basis, label) = o.key.read()?;
            bases.admit(&basis)?;
            keys.push(instant(label, &basis, zone, policy)?);
        }
        // 4. One of each key.
        let mut counts: BTreeMap<i64, usize> = BTreeMap::new();
        for (at, key) in keys.iter().enumerate() {
            let holder = counts.entry(*key).or_insert(at);
            if overrides[at].outranks(&overrides[*holder]) {
                *holder = at;
            }
        }
        // 5. The dates of each that is left, in the order given.
        let inherited = master.as_ref().map(|master| master.length);
        let mut read = Vec::new();
        for (at, &key) in keys.iter().enumerate() {
            if counts[&key] != at {
                continue;
            }
            let o = &overrides[at];
            let dates = match o.cancelled {
                true => None,
                false => Some(dates(o, key, &mut bases, inherited, zone, policy)?),
            };
            read.push((key, o.range.is_some(), dates));
        }
        let basis = bases.known.unwrap_or(Basis::Utc);
        if basis == Basis::Utc && zone.name != "UTC" {
            return Err(Fault::NotModelled);
        }
        let mut series = Series {
            master,
            basis,
            zone: zone.clone(),
            policy,
            overrides: BTreeMap::new(),
        };
        for (key, range, dates) in read {
            let (stands, shift) = match dates {
                None => (None, 0),
                Some((start, length)) => {
                    let end = series.end(start, length);
                    let shift = match range {
                        true => series.shift(key, start),
                        false => 0,
                    };
                    (Some((start, end, length)), shift)
                }
            };
            let kept = Kept {
                range,
                stands,
                shift,
            };
            series.overrides.insert(key, kept);
        }
        Ok(series)
    }
}

/// Step 5 for one override: S(o) and "The length of an override".
fn dates(
    o: &Override,
    key: i64,
    bases: &mut Bases,
    inherited: Option<Length>,
    zone: &Zone,
    policy: Policy,
) -> Result<(i64, Length), Fault> {
    let start = o.start.as_ref().map(Written::read).transpose()?;
    let end = o.end.as_ref().map(Written::read).transpose()?;
    if let Some((basis, _)) = &start {
        bases.admit(basis)?;
    }
    if let Some((basis, _)) = &end {
        bases.admit(basis)?;
        // "Both in UTC or both in the zone."
        if start.as_ref().is_some_and(|start| start.0 != *basis) {
            return Err(Fault::MixedTimeBases);
        }
    }
    // The value of DURATION, before DTEND together with DURATION.
    let duration = o.duration.as_deref().map(duration_reference::duration);
    let duration = duration.transpose()?;
    if end.is_some() && duration.is_some() {
        return Err(Fault::Invalid);
    }
    let date = bases.known == Some(Basis::Date);
    if date && duration.is_some_and(|(_, timed)| timed) {
        return Err(Fault::Invalid);
    }
    let resolve = |(basis, label): &(Basis, i64)| instant(*label, basis, zone, policy);
    let from = match &start {
        Some(start) => resolve(start)?,
        None => key,
    };
    let standard = Length::new(i64::from(date), 0);
    let length = match (&end, duration) {
        // "For a DATE the difference of the dates." No label is resolved.
        (Some((_, until)), _) if date => {
            let first = match &start {
                Some((_, label)) => *label,
                None => o.key.read()?.1,
            };
            Length::new((until - first) / DAY, 0)
        }
        (Some(end), _) => Length::new(0, resolve(end)? - from),
        (None, Some((length, _))) => length,
        (None, None) if start.is_some() => standard,
        (None, None) => inherited.unwrap_or(standard),
    };
    if end.is_some() && length.nominal() <= 0 {
        return Err(Fault::Invalid);
    }
    if length.nominal() > LONGEST {
        return Err(Fault::OutOfRange);
    }
    Ok((from, length))
}

// ---------------------------------------------------------------- items

/// An occurrence of a series. An end after `LAST` cannot be reported.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Item {
    pub key: i64,
    pub start: i64,
    pub end: i64,
}

/// The three sources of "The search before the window".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Origin {
    Override,
    /// The master before the first range.
    Master,
    /// The range with this key.
    Range(i64),
}

/// Instances of the master under one rule: those with `after < m < before`.
#[derive(Clone, Copy, Debug)]
struct Stretch {
    from: Origin,
    after: i64,
    before: i64,
    shift: i64,
    length: Length,
}

/// How much later or earlier than m + D(g) a shifted start can be, generously:
/// two offsets differ by less than 48 hours.
const SLACK: i64 = 3 * DAY;

impl Series {
    /// local(s).
    fn local(&self, s: i64) -> i64 {
        s + self.zone.offset(s)
    }

    /// date(s), as the label of its midnight.
    fn date(&self, s: i64) -> i64 {
        let today = s.div_euclid(DAY);
        let midnights = (today - 3..=today + 3).rev().map(|day| day * DAY);
        let shows = |midnight: &i64| {
            let instants = self.zone.resolve(*midnight, self.policy);
            instants.is_ok_and(|instants| instants.contains(&s))
                || self.zone.one(*midnight, self.policy) == s
        };
        let latest = midnights.into_iter().find(shows);
        latest.expect("a start of a DATE series is a resolved midnight")
    }

    /// "The end of an occurrence".
    fn end(&self, s: i64, length: Length) -> i64 {
        let days = DAY * length.days;
        if self.basis == Basis::Date {
            return s.max(self.zone.one(self.date(s) + days, self.policy));
        }
        if days == 0 {
            return s + length.seconds;
        }
        let moved = self.zone.one(self.local(s) + days, self.policy);
        s.max(moved) + length.seconds
    }

    /// D(o).
    fn shift(&self, key: i64, start: i64) -> i64 {
        if start == key {
            return 0;
        }
        match self.basis {
            Basis::Utc => start - key,
            Basis::Date => self.date(start) - self.date(key),
            Basis::Zoned(_) | Basis::Floating => self.local(start) - self.local(key),
        }
    }

    /// start(m, g), in the supported years or not.
    fn moved(&self, m: i64, shift: i64) -> i64 {
        if shift == 0 {
            return m;
        }
        match self.basis {
            Basis::Utc => m + shift,
            Basis::Date => self.zone.one(self.date(m) + shift, self.policy),
            Basis::Zoned(_) | Basis::Floating => self.zone.one(self.local(m) + shift, self.policy),
        }
    }

    fn cancelled(&self) -> bool {
        self.master.as_ref().is_some_and(|master| master.cancelled)
    }

    /// The instances that are searched. Those under a cancelled range are not.
    fn stretches(&self) -> Vec<Stretch> {
        let Some(master) = &self.master else {
            return vec![];
        };
        let ranges = || self.overrides.iter().filter(|(_, kept)| kept.range);
        let mut out = vec![Stretch {
            from: Origin::Master,
            after: FIRST - 1,
            before: ranges().next().map_or(LAST + 1, |(&key, _)| key),
            shift: 0,
            length: master.length,
        }];
        for (&key, range) in ranges() {
            let next = ranges().find(|(&next, _)| next > key);
            if let Some((_, _, length)) = range.stands {
                out.push(Stretch {
                    from: Origin::Range(key),
                    after: key,
                    before: next.map_or(LAST + 1, |(&next, _)| next),
                    shift: range.shift,
                    length,
                });
            }
        }
        out
    }

    /// "The items of a series", those with a start before `until`, in order.
    fn found(&self, until: i64) -> Vec<(Item, Origin)> {
        if self.cancelled() {
            return vec![];
        }
        let mut out = Vec::new();
        for (&key, kept) in &self.overrides {
            if let Some((start, end, _)) = kept.stands {
                out.push((Item { key, start, end }, Origin::Override));
            }
        }
        if let Some(master) = &self.master {
            let stretches = self.stretches();
            // No instance from here on can start before `until`.
            let enough = |s: &Stretch| match (until - s.shift + SLACK).min(s.before) {
                enough if enough > s.after => enough,
                _ => FIRST,
            };
            let enough = stretches.iter().map(enough).max().unwrap();
            for (m, end_of_m) in master.plan.occurrences(enough.min(LAST + 1)) {
                if self.overrides.contains_key(&m) {
                    continue;
                }
                let holds = |s: &&Stretch| s.after < m && m < s.before;
                // None under a cancelled range.
                let Some(own) = stretches.iter().find(holds) else {
                    continue;
                };
                let (start, end) = match own.from {
                    Origin::Master => (m, end_of_m),
                    _ => {
                        let start = self.moved(m, own.shift);
                        // "An instance whose shifted start is before year 1 or
                        // after year 9999 does not occur."
                        if !supported(start) {
                            continue;
                        }
                        (start, self.end(start, own.length))
                    }
                };
                out.push((Item { key: m, start, end }, own.from));
            }
        }
        out.retain(|(item, _)| item.start < until);
        out.sort_by_key(|(item, _)| (item.start, item.key));
        out
    }

    /// Every item with a start before `until`, ordered by start and key.
    pub fn items(&self, until: i64) -> Vec<Item> {
        let found = self.found(until).into_iter();
        found.map(|(item, _)| item).collect()
    }

    /// "As a member of a set": one occurrence for each start, with the latest
    /// end.
    pub fn occurrences(&self, until: i64) -> BTreeMap<i64, i64> {
        let mut out = BTreeMap::new();
        for Item { start, end, .. } in self.items(until) {
            let latest = out.entry(start).or_insert(end);
            *latest = end.max(*latest);
        }
        out
    }
}

// ---------------------------------------------------------------- queries

/// Where a query continues.
#[derive(Clone, Copy, Debug)]
enum After {
    Nothing,
    /// The start and the key of an item.
    Pair(i64, i64),
    /// A start: a query for starts, or a series in a set.
    Start(i64),
}

impl After {
    fn passes(self, item: &Item) -> bool {
        match self {
            After::Nothing => true,
            After::Pair(c, k) => (item.start, item.key) > (c, k),
            After::Start(c) => item.start > c,
        }
    }
}

/// One query: the window, the cursor, and whether lengths count.
#[derive(Clone, Copy, Debug)]
struct Ask {
    window: Window,
    after: After,
    lengths: bool,
}

impl Ask {
    fn wants(&self, item: &Item) -> bool {
        let end = if self.lengths { item.end } else { item.start };
        self.after.passes(item) && self.window.meets(item.start, end)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page<Item, Cursor> {
    pub items: Vec<Item>,
    pub more: Option<Cursor>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    At(i64),
    Exhausted,
    KnownEmpty,
}

/// The checks before any search. An empty window goes on and finds nothing.
fn check(window: Window, cursor_fits: bool, items: usize) -> Asked<()> {
    if !cursor_fits {
        return Err(vec![Fault::Cursor]);
    }
    if window.from > window.to || items == 0 {
        return Err(vec![Fault::RangeOrPageSize]);
    }
    if items > MOST_ITEMS {
        return Err(vec![Fault::InputLimit]);
    }
    Ok(())
}

/// T: the start of the lookahead, or of the first item whose end cannot be
/// reported, or the end of the window. `hits` are starts and ends in order.
fn cutoff(hits: &[(i64, i64)], items: usize, window: Window) -> i64 {
    let mut hits = hits.iter().enumerate();
    let last = hits.find(|&(at, &(_, end))| at == items || end > LAST);
    last.map_or(window.to.ceil(), |(_, &(start, _))| start)
}

impl Series {
    /// The fault of `between` on the master from `from` up to but not including
    /// `to`, "without an item limit".
    fn between_fails(&self, from: i64, to: i64) -> Option<Fault> {
        let (from, to) = (from.max(FIRST), to.min(LAST + 1));
        let rejects =
            matches!(self.policy.gap, Gap::Reject) || matches!(self.policy.fold, Fold::Reject);
        let master = self.master.as_ref().filter(|_| rejects && from < to)?;
        let mut after = None;
        loop {
            match master
                .bare
                .query(Window::whole(from, to), after, MOST_ITEMS)
            {
                Answer::Fails(fault) => return Some(fault.into()),
                Answer::Page(page) if page.more.is_some() => after = page.more,
                Answer::Page(_) => return None,
                other => unreachable!("a plan answers {other:?}"),
            }
        }
    }

    /// The largest minus the smallest offset. V of a length with days, and W of a
    /// range with a shift.
    fn spread(&self) -> i64 {
        match self.basis {
            Basis::Utc => 0,
            _ => self.zone.spread(),
        }
    }

    /// W.
    fn wide(&self, of: &Stretch) -> i64 {
        match of.shift {
            0 => 0,
            _ => self.spread(),
        }
    }

    /// The instances of a stretch that can matter to a query: from the first
    /// number up to but not including the second. "The search before the window".
    fn interval(&self, ask: &Ask, of: &Stretch) -> (i64, i64) {
        let Window { from, to } = ask.window;
        let length = if ask.lengths {
            of.length
        } else {
            Length::default()
        };
        // N and V.
        let reach = length.nominal() + if length.days == 0 { 0 } else { self.spread() };
        let lower = from.ceil().min(from.floor() - reach + 1).max(FIRST);
        if of.from == Origin::Master {
            let lower = match ask.after {
                After::Nothing => lower,
                After::Pair(c, k) => lower.max(if k >= c { c + 1 } else { c }),
                After::Start(c) => lower.max(c + 1),
            };
            return (lower, to.ceil().min(of.before));
        }
        let lower = match ask.after {
            After::Nothing => lower,
            After::Pair(c, _) => lower.max(c),
            After::Start(c) => lower.max(c + 1),
        };
        let wide = self.wide(of);
        let first = (lower - of.shift - wide).max(of.after + 1);
        (first, (to.ceil() - of.shift + wide).min(of.before))
    }

    /// "Errors on a series". `found` holds every item before the end of the
    /// window, or enough of them that a source without one from `cutoff` on has
    /// none.
    fn fails(&self, ask: &Ask, cutoff: i64, found: &[(Item, Origin)]) -> Asked<()> {
        if self.cancelled() || ask.window.from == ask.window.to {
            return Ok(());
        }
        let mut faults = BTreeSet::new();
        for stretch in self.stretches() {
            let (from, mut to) = self.interval(ask, &stretch);
            let own = found.iter().find(|(item, source)| {
                *source == stretch.from && item.start >= cutoff && ask.wants(item)
            });
            if let Some((item, _)) = own {
                // Through s, or through s - D(g) + W, and never past the key of
                // the next range.
                to = to.min(item.start - stretch.shift + self.wide(&stretch) + 1);
            }
            faults.extend(self.between_fails(from, to));
        }
        match faults.is_empty() {
            true => Ok(()),
            false => Err(faults.into_iter().collect()),
        }
    }

    /// The overlap query. `after` is the start and the key of the last item.
    pub fn overlapping(
        &self,
        window: Window,
        after: Option<(i64, i64)>,
        items: usize,
    ) -> Asked<Page<Item, (i64, i64)>> {
        let fits = after.is_none_or(|(c, _)| Bounded::at(c, 0) < window.to);
        check(window, fits, items)?;
        let ask = Ask {
            window,
            after: after.map_or(After::Nothing, |(c, k)| After::Pair(c, k)),
            lengths: true,
        };
        let found = self.found(window.to.ceil());
        let hits = found.iter().map(|found| found.0);
        let mut hits: Vec<Item> = hits.filter(|item| ask.wants(item)).collect();
        let spans: Vec<(i64, i64)> = hits.iter().map(|item| (item.start, item.end)).collect();
        self.fails(&ask, cutoff(&spans, items, window), &found)?;
        let further = hits.len() > items;
        hits.truncate(items);
        if hits.iter().any(|item| item.end > LAST) {
            return Err(vec![Fault::OutOfRange]);
        }
        let last = hits.last().filter(|_| further);
        Ok(Page {
            more: last.map(|item| (item.start, item.key)),
            items: hits,
        })
    }

    /// The same items without a limit, found as "The search before the window"
    /// describes: only the instances in the interval of each source are read.
    pub fn searched(&self, window: Window, after: Option<(i64, i64)>) -> Vec<Item> {
        let ask = Ask {
            window,
            after: after.map_or(After::Nothing, |(c, k)| After::Pair(c, k)),
            lengths: true,
        };
        let mut out = Vec::new();
        if self.cancelled() || window.from >= window.to {
            return out;
        }
        for (&key, kept) in &self.overrides {
            out.extend(kept.stands.map(|(start, end, _)| Item { key, start, end }));
        }
        for stretch in self.stretches() {
            let (from, to) = self.interval(&ask, &stretch);
            let master = self.master.as_ref().unwrap();
            if from >= to {
                continue;
            }
            for &m in master.bare.occurrences(to.min(LAST + 1)).keys() {
                if m < from || self.overrides.contains_key(&m) {
                    continue;
                }
                let start = self.moved(m, stretch.shift);
                if supported(start) {
                    let end = self.end(start, stretch.length);
                    out.push(Item { key: m, start, end });
                }
            }
        }
        out.retain(|item| ask.wants(item));
        out.sort_by_key(|item| (item.start, item.key));
        out
    }

    /// `between`, and `resume` with the last start of the page before.
    pub fn between(
        &self,
        window: Window,
        after: Option<i64>,
        items: usize,
    ) -> Asked<Page<i64, i64>> {
        let fits = after.is_none_or(|c| {
            let c = Bounded::at(c, 0);
            window.from <= c && c < window.to
        });
        check(window, fits, items)?;
        let ask = Ask {
            window,
            after: after.map_or(After::Nothing, After::Start),
            lengths: false,
        };
        let found = self.found(window.to.ceil());
        let hits = found.iter().filter(|(item, _)| ask.wants(item));
        let starts: BTreeSet<i64> = hits.map(|(item, _)| item.start).collect();
        let spans: Vec<(i64, i64)> = starts.iter().map(|&start| (start, start)).collect();
        self.fails(&ask, cutoff(&spans, items, window), &found)?;
        let further = starts.len() > items;
        let starts: Vec<i64> = starts.into_iter().take(items).collect();
        Ok(Page {
            more: starts.last().copied().filter(|_| further),
            items: starts,
        })
    }

    /// Whether an item starts at `t`.
    pub fn matches(&self, t: i64) -> Asked<bool> {
        let window = Window::whole(t, t + 1);
        let ask = Ask {
            window,
            after: After::Nothing,
            lengths: false,
        };
        let found = self.found(t + 1);
        self.fails(&ask, t + 1, &found)?;
        Ok(found.iter().any(|(item, _)| item.start == t))
    }

    /// The first start after `t`.
    pub fn next(&self, t: i64) -> Asked<Next> {
        let stands = self.overrides.values().any(|kept| kept.stands.is_some());
        let empty = self.master.as_ref().is_none_or(|master| master.known_empty);
        if self.cancelled() || (!stands && empty) {
            return Ok(Next::KnownEmpty);
        }
        let ask = Ask {
            window: Window::whole(t + 1, LAST + 1),
            after: After::Nothing,
            lengths: false,
        };
        // Reads further until the answer is known, and the first item from it on
        // of every source that has one.
        let mut span = 64 * DAY;
        loop {
            let until = (t + 1).saturating_add(span).min(LAST + 1);
            let found = self.found(until);
            let first = found.iter().find(|(item, _)| item.start > t);
            let first = first.map(|(item, _)| item.start);
            let from = first.unwrap_or(LAST + 1);
            let settled = |s: &Stretch| {
                let has = |(item, source): &(Item, Origin)| *source == s.from && item.start >= from;
                s.before + s.shift + SLACK <= until || found.iter().any(has)
            };
            if until > LAST || (first.is_some() && self.stretches().iter().all(settled)) {
                self.fails(&ask, from, &found)?;
                return Ok(first.map_or(Next::Exhausted, Next::At));
            }
            span *= 4;
        }
    }

    /// "Keys that name no instance". The fault is that of the least key at which
    /// `matches` on the master fails.
    pub fn unmatched(&self) -> Result<Vec<i64>, Fault> {
        let mut out = Vec::new();
        for &key in self.overrides.keys() {
            if let Some(fault) = self.between_fails(key, key + 1) {
                return Err(fault);
            }
            let instance = |master: &Compiled| {
                let instances = master.bare.occurrences(key + 1);
                instances.contains_key(&key)
            };
            if !self.master.as_ref().is_some_and(instance) {
                out.push(key);
            }
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------- sets

/// A `RecurrenceSet` of series. A plan is a series without overrides.
#[derive(Debug)]
pub struct Set(pub Vec<(Side, Series)>);

impl Set {
    fn side(&self, side: Side) -> impl Iterator<Item = &Series> {
        self.0.iter().filter(move |m| m.0 == side).map(|m| &m.1)
    }

    /// Each start before `until` with the latest end of the members that have it.
    pub fn occurrences(&self, until: i64) -> BTreeMap<i64, i64> {
        let mut merged = BTreeMap::new();
        for member in self.side(Side::Include) {
            for (start, end) in member.occurrences(until) {
                let latest = merged.entry(start).or_insert(end);
                *latest = end.max(*latest);
            }
        }
        for member in self.side(Side::Exclude) {
            for start in member.occurrences(until).keys() {
                merged.remove(start);
            }
        }
        merged
    }

    /// The overlap query on the set. An item is a start and an end, and its key
    /// is its start.
    pub fn overlapping(
        &self,
        window: Window,
        after: Option<(i64, i64)>,
        items: usize,
    ) -> Asked<Page<(i64, i64), (i64, i64)>> {
        let fits = after.is_none_or(|(c, k)| c == k && Bounded::at(c, 0) < window.to);
        check(window, fits, items)?;
        let ask = Ask {
            window,
            after: after.map_or(After::Nothing, |(c, _)| After::Start(c)),
            lengths: true,
        };
        let meets = |&(start, end): &(i64, i64)| {
            let key = start;
            ask.wants(&Item { key, start, end })
        };
        let until = window.to.ceil();
        let hits = self.occurrences(until).into_iter();
        let mut hits: Vec<(i64, i64)> = hits.filter(meets).collect();
        let cutoff = cutoff(&hits, items, window);
        let mut faults = BTreeSet::new();
        let mut tested = BTreeSet::new();
        for member in self.side(Side::Include) {
            let found = member.found(until);
            faults.extend(member.fails(&ask, cutoff, &found).err().unwrap_or_default());
            let own = found.iter().filter(|(item, _)| ask.wants(item));
            tested.extend(own.map(|(item, _)| item.start).filter(|&s| s <= cutoff));
        }
        // "An excluded member fails when `matches` fails at a start that the
        // merge tests."
        for member in self.side(Side::Exclude) {
            let asked = tested
                .iter()
                .filter_map(|&start| member.matches(start).err());
            faults.extend(asked.flatten());
        }
        if !faults.is_empty() {
            return Err(faults.into_iter().collect());
        }
        let further = hits.len() > items;
        hits.truncate(items);
        if hits.iter().any(|&(_, end)| end > LAST) {
            return Err(vec![Fault::OutOfRange]);
        }
        let last = hits.last().filter(|_| further);
        Ok(Page {
            more: last.map(|&(start, _)| (start, start)),
            items: hits,
        })
    }
}
