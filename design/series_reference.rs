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
//! of calendar files is not part of the profile. It leaves out properties that the
//! profile does not use, and keeps the others as text until a step of the building
//! reads them.
//!
//! A failed query lists every fault that may be reported, because the profile
//! leaves the choice open when several intervals fail.
//!
//! Work is not counted: there is no budget, and no `BudgetExceeded`. The other
//! limits are those of `duration_reference.rs`.
//!
//! A query that reads a label of the master for which the policy selects an instant
//! outside the supported years is `OutOfRange` ("Civil range errors at a
//! transition"). `items` and `occurrences` cannot fail and leave such a label out. A
//! label away from a change whose only instant is outside the years is dropped: no
//! query reaches it.
//!
//! A master with an RDATE of periods, or with an RDATE or EXDATE in UTC on a zoned
//! start, is valid by the profile and `Fault::NotModelled` here, although
//! `duration_reference.rs` reads one. "Periods in a series" is thus not modelled.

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

/// The largest INTEGER of RFC 5545, and so the largest SEQUENCE.
const MOST_SEQUENCE: i64 = 2_147_483_647;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fault {
    Invalid,
    /// `Unsupported(Reason::Property)`.
    Property,
    /// `Unsupported(Reason::Parameter)`.
    Parameter,
    MissingZone,
    /// `Unsupported(Reason::MixedTimeBases)`.
    MixedTimeBases,
    /// `Unsupported(Reason::ValueType)`.
    ValueType,
    /// `Unsupported(Reason::ExpectedUtc)`.
    ExpectedUtc,
    /// `Unsupported(Reason::LeapSecond)`.
    LeapSecond,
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
            Of::Parameter => Fault::Parameter,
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

/// One occurrence of a property.
#[derive(Clone, Debug)]
pub struct Written {
    parameters: Vec<String>,
    value: String,
}

impl Written {
    /// The TZID of a date and whether it is a DATE: "a parameter that it may not
    /// carry".
    fn kind(&self) -> Result<(Option<String>, bool), Fault> {
        let (mut zone, mut date) = (None, false);
        for parameter in &self.parameters {
            match parameter.split_once('=') {
                Some(("TZID", name)) => zone = Some(name.to_string()),
                Some(("VALUE", "DATE")) => date = true,
                Some(("VALUE", "DATE-TIME")) => {}
                Some(("VALUE", _)) => return Err(Fault::ValueType),
                None => return Err(Fault::NotModelled),
                _ => return Err(Fault::Parameter),
            }
        }
        Ok((zone, date))
    }

    /// The basis and the label of a date: its parameters, then "a value that breaks
    /// its grammar": two of a TZID, VALUE=DATE and a final Z, then its form, then second
    /// 60, then no such date.
    fn date(&self) -> Result<(Basis, i64), Fault> {
        let (zone, date) = self.kind()?;
        let value = self.value.to_ascii_uppercase();
        let (body, utc) = match value.strip_suffix('Z') {
            Some(body) => (body, true),
            None => (&value[..], false),
        };
        if [zone.is_some(), date, utc]
            .iter()
            .filter(|&&own| own)
            .count()
            > 1
        {
            return Err(Fault::Invalid);
        }
        let digits =
            |text: &str, n: usize| text.len() == n && text.bytes().all(|b| b.is_ascii_digit());
        let well_formed = match body.split_once('T') {
            Some((day, time)) => !date && digits(day, 8) && digits(time, 6),
            None => date && digits(body, 8),
        };
        if !well_formed {
            return Err(Fault::Invalid);
        }
        // "Second 60 yields Unsupported even if another field is out of range."
        if !date && body.ends_with("60") {
            return Err(Fault::LeapSecond);
        }
        let midnight = if date { "T000000" } else { "" };
        let form = "%Y%m%dT%H%M%S";
        let label = chrono::NaiveDateTime::parse_from_str(&format!("{body}{midnight}"), form);
        let label = label.map_err(|_| Fault::Invalid)?.and_utc().timestamp();
        if !supported(label) {
            return Err(Fault::Invalid);
        }
        let basis = match zone {
            Some(name) => Basis::Zoned(name),
            None if date => Basis::Date,
            None if utc => Basis::Utc,
            None => Basis::Floating,
        };
        Ok((basis, label))
    }

    /// The value of a property without parameters.
    fn plain(&self) -> Result<&str, Fault> {
        match self.parameters.is_empty() {
            true => Ok(&self.value),
            false => Err(Fault::Parameter),
        }
    }
}

/// "Faults of one value" of a date, up to its second occurrence.
fn date(written: &[Written], bases: &mut Bases) -> Result<Option<(Basis, i64)>, Fault> {
    let Some(first) = written.first() else {
        return Ok(None);
    };
    let date = first.date()?;
    bases.admit(&date.0)?;
    once(written)?;
    Ok(Some(date))
}

fn once(written: &[Written]) -> Result<(), Fault> {
    match written.len() {
        0 | 1 => Ok(()),
        _ => Err(Fault::Invalid),
    }
}

/// A component with a RECURRENCE-ID. Each property holds every occurrence of it as
/// text, because those of a dropped or cancelled override are not all read.
#[derive(Clone, Debug)]
pub struct Override {
    /// RECURRENCE-ID, without its RANGE. Never empty.
    pub key: Vec<Written>,
    pub range: Option<String>,
    pub start: Vec<Written>,
    pub end: Vec<Written>,
    pub duration: Vec<Written>,
    pub sequence: Vec<Written>,
    pub stamp: Vec<Written>,
    pub cancelled: bool,
    /// Whether it has RRULE, RDATE, EXDATE or EXRULE.
    pub recurs: bool,
}

impl Override {
    pub fn read(text: &str) -> Result<Override, Fault> {
        let mut lines: BTreeMap<String, Vec<Written>> = BTreeMap::new();
        for line in text.lines() {
            let (head, value) = line.split_once(':').ok_or(Fault::NotModelled)?;
            let mut head = head.split(';').map(String::from);
            let name = head.next().unwrap();
            lines.entry(name).or_default().push(Written {
                parameters: head.collect(),
                value: value.into(),
            });
        }
        let mut take = |name: &str| lines.remove(name).unwrap_or_default();
        let mut key = take("RECURRENCE-ID");
        let first = key.first_mut().ok_or(Fault::NotModelled)?;
        let ranges = |p: &String| p.starts_with("RANGE=");
        let range = first.parameters.iter().position(ranges);
        let range = range.map(|at| first.parameters.remove(at)["RANGE=".len()..].to_string());
        let status = take("STATUS");
        let recurs = ["RRULE", "RDATE", "EXDATE", "EXRULE"].map(|name| !take(name).is_empty());
        Ok(Override {
            key,
            range,
            start: take("DTSTART"),
            end: take("DTEND"),
            duration: take("DURATION"),
            sequence: take("SEQUENCE"),
            stamp: take("DTSTAMP"),
            cancelled: status.iter().any(|status| status.value == "CANCELLED"),
            recurs: recurs.contains(&true),
        })
    }

    /// What "Two overrides with one key" compares: SEQUENCE, 0 if missing, then
    /// DTSTAMP, of which a missing one is the least.
    fn revision(&self) -> Result<(i64, Option<i64>), Fault> {
        let sequence = match self.sequence.first() {
            None => 0,
            Some(first) => {
                let value: i64 = first.plain()?.parse().map_err(|_| Fault::Invalid)?;
                if !(0..=MOST_SEQUENCE).contains(&value) {
                    return Err(Fault::Invalid);
                }
                value
            }
        };
        once(&self.sequence)?;
        let stamp = match self.stamp.first() {
            None => None,
            Some(first) => {
                first.kind()?;
                // A reader of UTC looks for the final Z before the form.
                if !first.value.ends_with(['Z', 'z']) {
                    return Err(Fault::ExpectedUtc);
                }
                Some(first.date()?.1)
            }
        };
        once(&self.stamp)?;
        Ok((sequence, stamp))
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
    /// A query that reads one of these is `OutOfRange`, so they count as no start,
    /// like a rejected label.
    beyond: Vec<Beyond>,
    counted: bool,
    length: Length,
    cancelled: bool,
    /// No RRULE and no date left.
    known_empty: bool,
}

impl Compiled {
    /// Whether the start `m` is one of a label with an instant outside the years.
    fn hides(&self, m: i64) -> bool {
        self.beyond.iter().any(|label| label.instants.contains(&m))
    }

    /// The starts before `until`.
    fn instances(&self, until: i64) -> BTreeSet<i64> {
        let starts = self.bare.occurrences(until).into_keys();
        starts.filter(|m| !self.hides(*m)).collect()
    }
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
    /// The name of the given zone.
    zone: String,
}

impl Bases {
    fn admit(&mut self, own: &Basis) -> Result<(), Fault> {
        let fits = match (&self.known, own) {
            (None, _) | (Some(Basis::Zoned(_)), Basis::Utc) => true,
            (Some(Basis::Utc), Basis::Zoned(_)) => !self.of_master,
            (Some(known), own) => known == own,
        };
        // "The first value with a TZID stands in the master's place."
        if let (false, Basis::Zoned(name)) = (self.of_master, own) {
            let first = !matches!(self.known, Some(Basis::Zoned(_)));
            // After a floating or DATE key it does not fit, whatever its zone.
            if fits && first && *name != self.zone {
                return Err(Fault::MissingZone);
            }
        }
        if !fits {
            return Err(Fault::MixedTimeBases);
        }
        if self.known.is_none() || matches!(own, Basis::Zoned(_)) {
            self.known = Some(own.clone());
        }
        Ok(())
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

/// Whether a line has periods, or a TZID or VALUE in lowercase, which the checks here
/// do not see.
fn has_periods(fragment: &str) -> bool {
    let mut heads = fragment.lines().filter_map(|line| line.split_once(':'));
    heads.any(|(head, _)| {
        head.split(';').skip(1).any(|part| {
            let (name, value) = part.split_once('=').unwrap_or((part, ""));
            let upper = name.to_ascii_uppercase();
            let kind = value.to_ascii_uppercase();
            let known = upper == "TZID" || upper == "VALUE";
            let lower = known && name != upper || upper == "VALUE" && value != kind;
            lower || upper == "VALUE" && kind == "PERIOD"
        })
    })
}

/// Whether the start is zoned and an RDATE or EXDATE is in UTC. The profile accepts
/// that.
fn has_utc_dates_on_a_zoned_start(fragment: &str) -> bool {
    let lines = || fragment.lines().filter_map(|line| line.split_once(':'));
    let zoned = |head: &str| head.contains(";TZID=");
    let start = lines().any(|(head, _)| head.starts_with("DTSTART") && zoned(head));
    let utc = lines().any(|(head, value)| {
        (head.starts_with("RDATE") || head.starts_with("EXDATE"))
            && !zoned(head)
            && value.split(',').any(|date| date.ends_with(['Z', 'z']))
    });
    start && utc
}

/// A label of the master for which the policy selects an instant outside the
/// supported years, at a change of the offset near their ends. "The engine checks
/// every instant selected by the policy against years 1 through 9999."
#[derive(Clone, Debug)]
struct Beyond {
    /// Its two projections.
    early: i64,
    late: i64,
    /// What the policy selects, through a UTC UNTIL.
    instants: Vec<i64>,
}

/// Where a rule ends.
enum Bound {
    Count(usize),
    /// A UTC UNTIL is compared with instants.
    Instant(i64),
    /// A local or DATE UNTIL is compared with labels.
    Label(i64),
    None,
}

/// DTSTART and the rule without its bound, and the bound.
fn split_bound(fragment: &str) -> Result<(String, Bound), Fault> {
    let mut bound = Bound::None;
    let mut kept = Vec::new();
    for line in fragment.lines() {
        if line.starts_with("DTSTART") {
            kept.push(line.to_string());
        }
        let Some(rule) = line.strip_prefix("RRULE:") else {
            continue;
        };
        let mut parts = Vec::new();
        for part in rule.split(';') {
            if let Some(count) = part.strip_prefix("COUNT=") {
                bound = Bound::Count(count.parse().map_err(|_| Fault::Invalid)?);
            } else if let Some(until) = part.strip_prefix("UNTIL=") {
                let date = !until.contains(['T', 't']);
                let until = Written {
                    parameters: date.then(|| "VALUE=DATE".into()).into_iter().collect(),
                    value: until.into(),
                };
                bound = match until.date()? {
                    (Basis::Utc, instant) => Bound::Instant(instant),
                    (_, label) => Bound::Label(label),
                };
            } else {
                parts.push(part);
            }
        }
        kept.push(format!("RRULE:{}", parts.join(";")));
    }
    Ok((kept.join("\n"), bound))
}

/// `fragment` has no length. Written dates are checked when it is compiled, so
/// every label here is one of the rule.
fn beyond(
    fragment: &str,
    basis: &Basis,
    zone: &Zone,
    policy: Policy,
) -> Result<Vec<Beyond>, Fault> {
    let mut out = Vec::new();
    if *basis == Basis::Utc || !fragment.contains("RRULE:") {
        return Ok(out);
    }
    for (at, before, after) in zone.changes() {
        // The projections of a label at a change are this far apart, and the change
        // is between them.
        let apart = (before - after).abs();
        if supported(at - apart) && supported(at + apart - 1) {
            continue;
        }
        let (unbounded, bound) = split_bound(fragment)?;
        // A clock without an offset shows the labels themselves.
        let clock = Zone::table(&zone.name, 0, &[]);
        let labels = duration_reference::read(&unbounded)?.compile(&clock, policy)?;
        let twice = at + before.min(after)..at + before.max(after);
        let mut used = 0;
        for label in Source::from(labels).occurrences(twice.end).into_keys() {
            let early = label - before.max(after);
            let (reached, last) = match bound {
                Bound::Count(count) => (used < count, i64::MAX),
                // "Its first projection is not after UNTIL, and its span then ends
                // at UNTIL."
                Bound::Instant(until) => (early <= until, until),
                Bound::Label(until) => (label <= until, i64::MAX),
                Bound::None => (true, i64::MAX),
            };
            let resolved = zone.resolve(label, policy);
            // "A skipped time consumes zero." A rejected one uses the count.
            used += usize::from(resolved != Ok(vec![]));
            let mut instants = resolved.unwrap_or_default();
            let outside = instants.iter().any(|&t| !supported(t));
            if reached && outside && twice.contains(&label) {
                instants.retain(|&t| t <= last);
                out.push(Beyond {
                    early,
                    late: (label - before.min(after)).min(last),
                    instants,
                });
            }
        }
    }
    Ok(out)
}

fn compile(master: Master, zone: &Zone, policy: Policy) -> Result<(Compiled, Basis), Fault> {
    if has_periods(&master.fragment) || has_utc_dates_on_a_zoned_start(&master.fragment) {
        return Err(Fault::NotModelled);
    }
    let plan = duration_reference::read(&master.fragment)?.compile(zone, policy)?;
    let plan = match master.attached {
        Some(length) => plan.attach(length)?,
        None => plan,
    };
    let length = plan.length();
    let timed = without_length(&master.fragment);
    let bare = duration_reference::read(&timed)?;
    let bare = Source::from(bare.compile(zone, policy)?);
    // The empty schedule has none, and no section gives such a master a basis.
    let start = master.fragment.lines().find(|l| l.starts_with("DTSTART"));
    let (head, value) = start.ok_or(Fault::NotModelled)?.split_once(':').unwrap();
    let start = Written {
        parameters: head.split(';').skip(1).map(String::from).collect(),
        value: value.into(),
    };
    let basis = start.date()?.0;
    let beyond = beyond(&timed, &basis, zone, policy)?;
    let ruled = master.fragment.lines().any(|l| l.starts_with("RRULE"));
    let compiled = Compiled {
        plan: plan.into(),
        known_empty: !ruled && bare.occurrences(LAST + 1).is_empty(),
        bare,
        beyond,
        counted: timed.contains("COUNT="),
        length,
        cancelled: master.cancelled,
    };
    Ok((compiled, basis))
}

/// A label as one instant, or the error of an Error policy.
fn instant(label: i64, basis: &Basis, zone: &Zone, policy: Policy) -> Result<i64, Fault> {
    if *basis == Basis::Utc {
        return Ok(label);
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
            zone: zone.name.clone(),
        };
        // 2. The limit.
        if overrides.len() > MOST_OVERRIDES {
            return Err(Fault::InputLimit);
        }
        // 3. RANGE, the properties and the key of each.
        let (mut keys, mut revisions) = (Vec::new(), Vec::new());
        for o in overrides {
            // "A reader of text first reports a fault in the parameters of the key's
            // line, since RANGE is one of them."
            o.key.first().expect("an override has a key").kind()?;
            match o.range.as_deref() {
                None | Some("THISANDFUTURE") => {}
                Some("THISANDPRIOR") => return Err(Fault::Parameter),
                Some(_) => return Err(Fault::Invalid),
            }
            if o.recurs {
                return Err(Fault::Property);
            }
            let (basis, label) = date(&o.key, &mut bases)?.expect("an override has a key");
            keys.push((instant(label, &basis, zone, policy)?, label));
            revisions.push(o.revision()?);
        }
        // 4. One of each key.
        let mut counts: BTreeMap<i64, usize> = BTreeMap::new();
        for (at, (key, _)) in keys.iter().enumerate() {
            let holder = counts.entry(*key).or_insert(at);
            // Of two equal ones the last that was given.
            if revisions[at] >= revisions[*holder] {
                *holder = at;
            }
        }
        // 5. The dates of each that is left, in the order given.
        let inherited = master.as_ref().map(|master| master.length);
        let mut read = Vec::new();
        for (at, &(key, label)) in keys.iter().enumerate() {
            if counts[&key] != at {
                continue;
            }
            let o = &overrides[at];
            let dates = match o.cancelled {
                true => None,
                false => Some(dates(o, (key, label), &mut bases, inherited, zone, policy)?),
            };
            read.push((key, o.range.is_some(), dates));
        }
        let basis = bases.known.unwrap_or(Basis::Utc);
        // Values in UTC alone make a series in UTC, whatever zone is given.
        let zone = match basis {
            Basis::Utc => Zone::utc(),
            _ => zone.clone(),
        };
        let mut series = Series {
            master,
            basis,
            zone,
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

/// Step 5 for one override: S(o) and "The length of an override". `key` is K(o)
/// and the label that was written for it.
fn dates(
    o: &Override,
    key: (i64, i64),
    bases: &mut Bases,
    inherited: Option<Length>,
    zone: &Zone,
    policy: Policy,
) -> Result<(i64, Length), Fault> {
    let start = date(&o.start, bases)?;
    // "Both in UTC or both in the zone" is part of the basis of DTEND.
    if let (Some((own, _)), Some(end)) = (&start, o.end.first()) {
        let (basis, _) = end.date()?;
        // Before any zone is asked for.
        if basis != *own {
            return Err(Fault::MixedTimeBases);
        }
        bases.admit(&basis)?;
    }
    let end = date(&o.end, bases)?;
    let duration = match o.duration.first() {
        Some(first) => Some(duration_reference::duration(first.plain()?)?),
        None => None,
    };
    once(&o.duration)?;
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
        None => key.0,
    };
    let standard = Length::new(i64::from(date), 0);
    let length = match (&end, duration) {
        // "For a DATE the difference of the dates." No label is resolved.
        (Some((_, until)), _) if date => {
            let first = match &start {
                Some((_, label)) => *label,
                None => key.1,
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
                if self.overrides.contains_key(&m) || master.hides(m) {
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
        let master = self.master.as_ref().filter(|_| from < to)?;
        let from = if master.counted { FIRST } else { from };
        let read = |label: &Beyond| label.early < to && label.late >= from;
        // At the last change a rejected label comes earlier. If a zone changes in the
        // first hours of year 1, one that comes later would still be reported here.
        let beyond = master.beyond.iter().any(read).then_some(Fault::OutOfRange);
        self.rejected(master, from, to).or(beyond)
    }

    /// The fault of a label that an Error policy rejects.
    fn rejected(&self, master: &Compiled, from: i64, to: i64) -> Option<Fault> {
        if !matches!(self.policy.gap, Gap::Reject) && !matches!(self.policy.fold, Fold::Reject) {
            return None;
        }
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
                // Up to but not including s, or s - D(g) + W, and never past the
                // key of the next range.
                let end = item.start - stretch.shift + self.wide(&stretch);
                if end <= from && from < to {
                    faults.extend(self.fails_before(from));
                }
                to = to.min(end);
            }
            faults.extend(self.between_fails(from, to));
        }
        match faults.is_empty() {
            true => Ok(()),
            false => Err(faults.into_iter().collect()),
        }
    }

    /// "An interval that is cut at s is not empty, also when it begins at s": the
    /// fault of a rejected label whose first projection is before `s` and whose last
    /// one is at or after it, or that a count reaches. Such a label concerns both
    /// seconds beside `s`. Two labels cannot do so in its place, one that ends at
    /// s - 1 and one that begins at s: at one change every first projection is
    /// before every last one.
    fn fails_before(&self, s: i64) -> Option<Fault> {
        self.between_fails(s, s + 1)
            .and(self.between_fails(s - 1, s))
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
            for m in master.instances(to.min(LAST + 1)) {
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
        let found = self.found(t + 1);
        // "If t is the start of an item, T is t."
        let starts = found.iter().any(|(item, _)| item.start == t);
        let ask = Ask {
            window,
            after: After::Nothing,
            lengths: false,
        };
        let cutoff = if starts { t } else { t + 1 };
        self.fails(&ask, cutoff, &found)?;
        Ok(starts)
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
            let instance = |master: &Compiled| master.instances(key + 1).contains(&key);
            if self.master.as_ref().is_some_and(instance) {
                // T is the key, so the interval begins where it is cut.
                match self.fails_before(key) {
                    Some(fault) => return Err(fault),
                    None => continue,
                }
            }
            if let Some(fault) = self.between_fails(key, key + 1) {
                return Err(fault);
            }
            out.push(key);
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
