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
//! leaves the choice open when several intervals of one series fail (issue 152).
//!
//! A set is that of `duration_reference.rs`, and a series answers there for itself:
//! one step after the other, as "When a member of a set fails" says, so the fault of a
//! set never depends on the order of its members.
//!
//! Work is not counted: there is no budget, and "The budget of a step" is not modelled.
//! The other limits are those of `duration_reference.rs`.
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
pub mod duration_reference;

use duration_reference::{split, unquoted, Answer, Faults};
#[allow(unused_imports)]
pub use duration_reference::{
    Bounded, Fault as PlanFault, Fold, Gap, Given, Length, Policy, Side, Source, Window, Zone, DAY,
    FIRST, LAST, LONGEST, MOST_ITEMS, PRE_TRANSITION,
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
            duration_reference::MISSING_ZONE => Fault::MissingZone,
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
    /// Whether it can have a RANGE: only RECURRENCE-ID.
    ranged: bool,
}

impl Written {
    /// The TZID of a date and whether it is a DATE. The parameters "are read from left to
    /// right, and all of them before the value. Each has its own fault where it is read".
    fn kind(&self) -> Result<(Option<String>, bool), Fault> {
        let (mut zone, mut value, mut range) = (None, None, None);
        for parameter in &self.parameters {
            // "One without `=` is `Invalid(Parameter)`."
            let (name, text) = parameter.split_once('=').ok_or(Fault::Invalid)?;
            // "A parameter with an empty value, quoted or not, is
            // `Invalid(EmptyParameter)` before its name is looked at."
            if ["", "\"\""].contains(&text) {
                return Err(Fault::Invalid);
            }
            // "The name of a parameter and the value of VALUE compare without regard to
            // case."
            let name = name.to_ascii_uppercase();
            let slot = match &name[..] {
                "TZID" => &mut zone,
                "VALUE" => &mut value,
                "RANGE" if self.ranged => &mut range,
                _ => return Err(Fault::Parameter),
            };
            // "A name written a second time is `Invalid(DuplicateParameter)`, whatever its
            // value."
            if slot.replace(text).is_some() {
                return Err(Fault::Invalid);
            }
            // "A TZID with a quote other than the two around it is
            // `Invalid(ParameterQuotes)`."
            if name == "TZID" && unquoted(text).contains('"') {
                return Err(Fault::Invalid);
            }
            let kinds = ["DATE", "DATE-TIME"];
            if name == "VALUE" && !kinds.contains(&&text.to_ascii_uppercase()[..]) {
                return Err(Fault::ValueType);
            }
        }
        let date = value.is_some_and(|value| value.eq_ignore_ascii_case("DATE"));
        // "The quotes are not part of the zone name."
        let zone = zone.map(|name| unquoted(name).to_string());
        Ok((zone, date))
    }

    /// Whether RECURRENCE-ID has RANGE=THISANDFUTURE, or the fault of another value.
    fn range(&self) -> Result<bool, Fault> {
        let mut written = self.parameters.iter().filter_map(|p| p.split_once('='));
        let range = written.find(|(name, _)| name.eq_ignore_ascii_case("RANGE"));
        // "The value compares without regard to case, as that of VALUE does." A quoted one
        // is another value.
        let value = range.map(|(_, value)| value.to_ascii_uppercase());
        match value.as_deref() {
            None => Ok(false),
            Some("THISANDFUTURE") => Ok(true),
            Some("THISANDPRIOR") => Err(Fault::Parameter),
            Some(_) => Err(Fault::Invalid),
        }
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

/// The value of a property. A second line of it is a fault, but "the faults of a line come
/// before repetition".
fn single<T>(
    written: &[Written],
    mut read: impl FnMut(&Written) -> Result<T, Fault>,
) -> Result<Option<T>, Fault> {
    let mut value = None;
    for line in written {
        if value.replace(read(line)?).is_some() {
            return Err(Fault::Invalid);
        }
    }
    Ok(value)
}

/// A component with a RECURRENCE-ID. Each property holds every occurrence of it as
/// text, because those of a dropped or cancelled override are not all read.
#[derive(Clone, Debug)]
pub struct Override {
    /// Whether a line of it is malformed. The rest then holds what the other lines have.
    pub malformed: bool,
    /// RECURRENCE-ID. Never empty, unless a line is malformed.
    pub key: Vec<Written>,
    pub start: Vec<Written>,
    pub end: Vec<Written>,
    pub duration: Vec<Written>,
    pub sequence: Vec<Written>,
    pub stamp: Vec<Written>,
    pub cancelled: bool,
    /// Whether it has two STATUS values that differ, apart from case.
    pub restated: bool,
    /// Whether it has RRULE, RDATE, EXDATE or EXRULE.
    pub recurs: bool,
}

impl Override {
    /// Groups the lines by property. Every fault is left to the building.
    pub fn read(text: &str) -> Result<Override, Fault> {
        let mut lines: BTreeMap<String, Vec<Written>> = BTreeMap::new();
        let mut malformed = false;
        for line in text.lines() {
            let (mut head, value) = match split(line) {
                Err(duration_reference::Fault::Invalid) => {
                    malformed = true;
                    continue;
                }
                parts => parts?,
            };
            // "The names of properties and the value `CANCELLED` compare without regard to
            // case."
            let name = head.remove(0).to_ascii_uppercase();
            let ranged = name == "RECURRENCE-ID";
            lines.entry(name).or_default().push(Written {
                parameters: head.into_iter().map(String::from).collect(),
                value: value.into(),
                ranged,
            });
        }
        let mut take = |name: &str| lines.remove(name).unwrap_or_default();
        let key = take("RECURRENCE-ID");
        if key.is_empty() && !malformed {
            return Err(Fault::NotModelled);
        }
        let status = take("STATUS");
        let recurs = ["RRULE", "RDATE", "EXDATE", "EXRULE"].map(|name| !take(name).is_empty());
        Ok(Override {
            malformed,
            key,
            start: take("DTSTART"),
            end: take("DTEND"),
            duration: take("DURATION"),
            sequence: take("SEQUENCE"),
            stamp: take("DTSTAMP"),
            cancelled: status
                .iter()
                .any(|status| status.value.eq_ignore_ascii_case("CANCELLED")),
            restated: status
                .iter()
                .any(|line| !line.value.eq_ignore_ascii_case(&status[0].value)),
            recurs: recurs.contains(&true),
        })
    }

    /// What "Two overrides with one key" compares: SEQUENCE, 0 if missing, then
    /// DTSTAMP, of which a missing one is the least.
    fn revision(&self) -> Result<Revision, Fault> {
        let mut sequence = None;
        for line in &self.sequence {
            let value: i64 = line.plain()?.parse().map_err(|_| Fault::Invalid)?;
            if !(0..=MOST_SEQUENCE).contains(&value) {
                return Err(Fault::Invalid);
            }
            // "Several lines with one value are one. With different values the SEQUENCE is
            // not known."
            sequence = match sequence {
                None => Some(Ok(value)),
                Some(Ok(known)) if known != value => Some(Err(Fault::Invalid)),
                known => known,
            };
        }
        let stamp = single(&self.stamp, |line| {
            line.kind()?;
            // "An empty DTSTAMP is not known."
            if line.value.is_empty() {
                return Ok(Err(Fault::ExpectedUtc));
            }
            // A reader of UTC looks for the final Z before the form.
            if !line.value.ends_with(['Z', 'z']) {
                return Err(Fault::ExpectedUtc);
            }
            Ok(Ok(Some(line.date()?.1)))
        })?;
        Ok(Revision {
            sequence: sequence.unwrap_or(Ok(0)),
            stamp: stamp.unwrap_or(Ok(None)),
        })
    }
}

/// SEQUENCE and DTSTAMP. One that is not known is a fault where it has to decide.
#[derive(Clone, Copy, Debug)]
struct Revision {
    sequence: Result<i64, Fault>,
    stamp: Result<Option<i64>, Fault>,
}

/// Step 4: the place of the override that counts for each key.
fn counting(keys: &[(i64, i64)], revisions: &[Revision]) -> Result<BTreeMap<i64, usize>, Fault> {
    let mut highest: BTreeMap<i64, i64> = BTreeMap::new();
    let several: BTreeSet<i64> = {
        let mut once = BTreeSet::new();
        let again = keys.iter().filter(|(key, _)| !once.insert(*key));
        again.map(|(key, _)| *key).collect()
    };
    for ((key, _), revision) in keys.iter().zip(revisions) {
        if several.contains(key) {
            let sequence = revision.sequence?;
            let best = highest.entry(*key).or_insert(sequence);
            *best = sequence.max(*best);
        }
    }
    // Those that DTSTAMP decides between, for each key.
    let mut tied: BTreeMap<i64, Vec<usize>> = BTreeMap::new();
    for (at, ((key, _), revision)) in keys.iter().zip(revisions).enumerate() {
        let best = highest.get(key);
        if best.is_none() || revision.sequence.ok().as_ref() == best {
            tied.entry(*key).or_default().push(at);
        }
    }
    let mut counts = BTreeMap::new();
    for (key, places) in tied {
        let mut best = (None, places[0]);
        for &at in &places {
            if places.len() > 1 {
                // Of two equal ones the last that was given.
                best = best.max((revisions[at].stamp?, at));
            }
        }
        counts.insert(key, best.1);
    }
    Ok(counts)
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
    counted: bool,
    length: Length,
    cancelled: bool,
    /// No RRULE and no date left.
    known_empty: bool,
}

impl Compiled {
    /// The starts before `until`.
    fn instances(&self, until: i64) -> BTreeSet<i64> {
        self.bare.occurrences(until).into_keys().collect()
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
    /// The zones that a DTSTART or DTEND in another zone can name.
    others: Vec<Zone>,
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

    /// The same for DTSTART and DTEND, which can have a zone of their own, except the
    /// DTSTART of a range. That zone, if it is not the one of the series.
    fn admit_date(&mut self, own: &Basis, ranged: bool) -> Result<Option<Zone>, Fault> {
        let apart = match (&self.known, own) {
            (Some(Basis::Zoned(known)), Basis::Zoned(name)) => known != name,
            // Without a master the first TZID names the zone of the series.
            (Some(Basis::Utc), Basis::Zoned(_)) => self.of_master,
            _ => false,
        };
        let (Basis::Zoned(name), true, false) = (own, apart, ranged) else {
            return self.admit(own).map(|()| None);
        };
        let zone = self.others.iter().find(|zone| zone.name == *name);
        zone.cloned().map(Some).ok_or(Fault::MissingZone)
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
                // A local time stands for its date.
                true => format!("{}T000000", part.get(..14).unwrap_or(part)),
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

fn compile(
    master: Master,
    zone: &Zone,
    others: &[Zone],
    policy: Policy,
) -> Result<(Compiled, Basis), Fault> {
    if has_periods(&master.fragment) || has_utc_dates_on_a_zoned_start(&master.fragment) {
        return Err(Fault::NotModelled);
    }
    let plan = duration_reference::read(&master.fragment)?;
    let plan = plan.compile_with(zone, others, policy)?;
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
    let (head, value) = split(start.ok_or(Fault::NotModelled)?)?;
    let start = Written {
        parameters: head.into_iter().skip(1).map(String::from).collect(),
        value: value.into(),
        ranged: false,
    };
    let basis = start.date()?.0;
    let ruled = master.fragment.lines().any(|l| l.starts_with("RRULE"));
    let compiled = Compiled {
        plan: plan.into(),
        known_empty: !ruled && bare.occurrences(LAST + 1).is_empty(),
        bare,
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
        Series::build_with(master, overrides, zone, &[], policy)
    }

    /// The same with the zones that a DTSTART or DTEND in another zone can name. A name
    /// that is not among them is `MissingZone`.
    pub fn build_with(
        master: Option<Master>,
        overrides: &[Override],
        zone: &Zone,
        others: &[Zone],
        policy: Policy,
    ) -> Result<Series, Fault> {
        // 1. The master.
        let (master, known) = match master {
            Some(master) => {
                let (compiled, basis) = compile(master, zone, others, policy)?;
                (Some(compiled), Some(basis))
            }
            None => (None, None),
        };
        let mut bases = Bases {
            of_master: known.is_some(),
            known,
            zone: zone.name.clone(),
            others: others.to_vec(),
        };
        // 2. The limit.
        if overrides.len() > MOST_OVERRIDES {
            return Err(Fault::InputLimit);
        }
        // 3. RANGE, the properties and the key of each.
        let (mut keys, mut ranges, mut revisions) = (Vec::new(), Vec::new(), Vec::new());
        for o in overrides {
            // "A malformed line is `Invalid(Reason::ContentLine)`, whatever its property". It
            // comes first in its override and after "the faults of the overrides before it".
            if o.malformed {
                return Err(Fault::Invalid);
            }
            let key = single(&o.key, |line| {
                // "A reader of text first reports a fault in the parameters of the key's
                // line, since RANGE is one of them."
                line.kind()?;
                let range = line.range()?;
                // This belongs to the first line. The second is read after it.
                if o.recurs {
                    return Err(Fault::Property);
                }
                let (basis, label) = line.date()?;
                bases.admit(&basis)?;
                Ok((basis, label, range))
            })?;
            let (basis, label, range) = key.expect("an override has a key");
            ranges.push(range);
            keys.push((instant(label, &basis, zone, policy)?, label));
            // "Two STATUS lines with different values are `Invalid(Reason::Property)`."
            if o.restated {
                return Err(Fault::Invalid);
            }
            revisions.push(o.revision()?);
        }
        // 4. One of each key.
        let counts = counting(&keys, &revisions)?;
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
                false => Some(dates(
                    o,
                    (key, label, ranges[at]),
                    &mut bases,
                    inherited,
                    zone,
                    policy,
                )?),
            };
            read.push((key, ranges[at], dates));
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
                Some((start, length, own)) => {
                    // "The days of a DURATION count in the zone of DTSTART."
                    let end = match own {
                        Some(own) => end_in(&own, policy, start, length),
                        None => series.end(start, length),
                    };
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

/// "The end of an occurrence" of a timed start.
fn end_in(zone: &Zone, policy: Policy, s: i64, length: Length) -> i64 {
    let shown = s + zone.offset(s);
    let moved = match length.days {
        0 => s,
        days => s.max(zone.one(shown + DAY * days, policy)),
    };
    moved + length.seconds
}

/// Step 5 for one override: S(o), "The length of an override" and the zone of a DTSTART
/// that is not in the zone of the series. `key` is K(o), the label that was written for it
/// and whether it has a RANGE.
fn dates(
    o: &Override,
    key: (i64, i64, bool),
    bases: &mut Bases,
    inherited: Option<Length>,
    zone: &Zone,
    policy: Policy,
) -> Result<(i64, Length, Option<Zone>), Fault> {
    let start = single(&o.start, |line| {
        let date = line.date()?;
        let own = bases.admit_date(&date.0, key.2)?;
        Ok((date, own))
    })?;
    let (start, own) = start.map_or((None, None), |(start, own)| (Some(start), own));
    let end = single(&o.end, |line| {
        let date = line.date()?;
        let own = bases.admit_date(&date.0, false)?;
        Ok((date, own))
    })?;
    let duration = single(&o.duration, |line| {
        Ok(duration_reference::duration(line.plain()?)?)
    })?;
    if end.is_some() && duration.is_some() {
        return Err(Fault::Invalid);
    }
    let date = bases.known == Some(Basis::Date);
    if date && duration.is_some_and(|(_, timed)| timed) {
        return Err(Fault::Invalid);
    }
    let resolve = |(basis, label): &(Basis, i64), own: &Option<Zone>| {
        instant(*label, basis, own.as_ref().unwrap_or(zone), policy)
    };
    let from = match &start {
        Some(start) => resolve(start, &own)?,
        None => key.0,
    };
    let standard = Length::new(i64::from(date), 0);
    let length = match (&end, duration) {
        // "For a DATE the difference of the dates." No label is resolved.
        (Some(((_, until), _)), _) if date => {
            let first = match &start {
                Some((_, label)) => *label,
                None => key.1,
            };
            match (until - first) / DAY {
                // "Lasts one day."
                0 => standard,
                days => Length::new(days, 0),
            }
        }
        (Some((end, of_end)), _) => Length::new(0, resolve(end, of_end)? - from),
        (None, Some((length, _))) if length == Length::default() => standard,
        (None, Some((length, _))) => length,
        (None, None) if start.is_some() => standard,
        (None, None) => inherited.unwrap_or(standard),
    };
    if end.is_some() && length.nominal() < 0 {
        return Err(Fault::Invalid);
    }
    if length.nominal() > LONGEST {
        return Err(Fault::OutOfRange);
    }
    Ok((from, length, own))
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
        let master = self.master.as_ref().filter(|_| from < to)?;
        let from = if master.counted { FIRST } else { from };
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
        let first = self.first(&Ask {
            window: Window::whole(t + 1, LAST + 1),
            after: After::Nothing,
            lengths: false,
        })?;
        Ok(first.map_or(Next::Exhausted, |(start, _)| Next::At(start)))
    }

    /// The first start of an item that `ask` wants, with the latest end of the items
    /// that have it. A query for starts reports no end, so there the start is the end. T
    /// is that start, or the end of the window.
    fn first(&self, ask: &Ask) -> Asked<Option<(i64, i64)>> {
        let end = ask.window.to.ceil();
        let from = match ask.after {
            After::Nothing => FIRST,
            After::Pair(c, _) | After::Start(c) => c,
        };
        let from = from.max(ask.window.from.ceil());
        // Reads further until the answer is known, and the first item from it on
        // of every source that has one.
        let mut span = 64 * DAY;
        loop {
            let until = from.saturating_add(span).min(end);
            let found = self.found(until);
            let wanted = || found.iter().filter(|(item, _)| ask.wants(item));
            let start = wanted().map(|(item, _)| item.start).next();
            let cutoff = start.unwrap_or(end);
            let settled = |s: &Stretch| {
                let mut later = wanted().filter(|(item, _)| item.start >= cutoff);
                s.before + s.shift + SLACK <= until || later.any(|(_, source)| *source == s.from)
            };
            if until == end || (start.is_some() && self.stretches().iter().all(settled)) {
                self.fails(ask, cutoff, &found)?;
                let ends = wanted().filter(|(item, _)| Some(item.start) == start);
                let latest = match ask.lengths {
                    true => ends.map(|(item, _)| item.end).max(),
                    false => start,
                };
                return Ok(start.zip(latest));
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

/// The faults of a query, for a set to rank.
fn ranked<T>(asked: Asked<T>) -> Result<T, Faults> {
    use duration_reference::Fault as Of;
    asked.map_err(|faults| {
        let one = |fault| match fault {
            Fault::MissingTime => Of::MissingTime,
            Fault::RepeatedTime => Of::RepeatedTime,
            Fault::OutOfRange => Of::OutOfRange,
            Fault::Master(fault) => fault,
            other => unreachable!("a member of a set is never asked for {other:?}"),
        };
        faults.into_iter().map(one).collect()
    })
}

fn unranked(answer: Answer) -> Asked<duration_reference::Page> {
    match answer {
        Answer::Page(page) => Ok(page),
        Answer::Fails(fault) => Err(vec![fault.into()]),
        Answer::FailsWithOneOf(faults) => {
            let faults: BTreeSet<Fault> = faults.into_iter().map(Fault::from).collect();
            Err(faults.into_iter().collect())
        }
    }
}

/// "A series is one member too": one occurrence for each start, with the latest end.
impl duration_reference::Member for Series {
    fn matches(&self, t: i64) -> Result<bool, Faults> {
        ranked(Series::matches(self, t))
    }

    fn first(&self, ask: duration_reference::Ask) -> Result<Option<(i64, i64)>, Faults> {
        ranked(Series::first(
            self,
            &Ask {
                window: ask.window,
                after: ask.after.map_or(After::Nothing, After::Start),
                lengths: ask.lengths,
            },
        ))
    }

    fn occurrences(&self, until: i64) -> BTreeMap<i64, i64> {
        Series::occurrences(self, until)
    }
}

impl From<Series> for Source {
    fn from(series: Series) -> Source {
        Source::Own(Box::new(series))
    }
}

/// A `RecurrenceSet` of series and other members. A plan is a series without overrides.
#[derive(Debug)]
pub struct Set(Source);

impl Set {
    pub fn of<Member: Into<Source>>(members: Vec<(Side, Member)>) -> Set {
        let members = members.into_iter().map(|(side, m)| (side, m.into()));
        Set(Source::Set(members.collect()))
    }

    /// The set as a member of another one.
    pub fn member(self) -> Source {
        self.0
    }

    /// The overlap query on the set. An item is a start and an end, and its key
    /// is its start.
    pub fn overlapping(
        &self,
        window: Window,
        after: Option<(i64, i64)>,
        items: usize,
    ) -> Asked<Page<(i64, i64), (i64, i64)>> {
        if after.is_some_and(|(c, k)| c != k) {
            return Err(vec![Fault::Cursor]);
        }
        let page = unranked(self.0.query(window, after.map(|(c, _)| c), items))?;
        Ok(Page {
            items: page.items,
            more: page.more.map(|start| (start, start)),
        })
    }

    pub fn between(
        &self,
        window: Window,
        after: Option<i64>,
        items: usize,
    ) -> Asked<Page<i64, i64>> {
        let page = unranked(self.0.between(window, after, items))?;
        Ok(Page {
            items: page.items.into_iter().map(|(start, _)| start).collect(),
            more: page.more,
        })
    }

    pub fn matches(&self, t: i64) -> Asked<bool> {
        let asked = self.0.matches(t).map_err(Answer::from);
        asked.map_err(|faults| unranked(faults).unwrap_err())
    }

    /// The first start after `t`. None stands for `Exhausted` and `KnownEmpty`.
    pub fn next(&self, t: i64) -> Asked<Option<i64>> {
        let asked = self.0.next(t);
        asked.map_err(|faults| unranked(faults).unwrap_err())
    }
}
