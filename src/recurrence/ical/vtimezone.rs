//! The zones that a calendar object defines for itself, one by each VTIMEZONE.
//!
//! Lines to observances, observances to onsets, and onsets to a table for
//! [`Zone::new`]. A definition is read only when its name is asked for. The
//! numbers of periods and of their days are found by arithmetic, so no rule is
//! expanded before those limits were checked. Seconds are those of the Unix epoch, also for a
//! clock reading, which counts as if it were UTC.
use super::super::{Frequency, Instant, LocalDateTime, RRule, Transition, Until, Zone};
use super::component::{Cut, CONTENT, PROPERTIES, REPEATED, WORDS};
use super::lines::{decoded, key, Lexer, Name, Reads, BEGIN};
use super::uids::{Texts, Uids};
use super::{Error, Fault, Reason};
use alloc::{collections::BTreeMap, format, string::String, vec, vec::Vec};
use core::{cell::Cell, fmt, mem};

const OBSERVANCES: usize = 1_024;
const ONSETS: usize = 65_536;
const PERIODS: i64 = 1_000_000;
const PERIOD_DAYS: i64 = 16_000_000;

/// Units of work, each about 10 nanoseconds, for all that a definition costs
/// beside the search for the days of its rules. That is priced where it is done.
/// The prices were fitted to measured times, and a count that is too low makes a
/// file slow. So many octets that are examined make one unit.
const OCTETS_OF_UNIT: i64 = 4;
const DEFINITION: i64 = 40;
const OBSERVED: i64 = 40;
/// A clock reading, from a rule or an RDATE.
const READING: i64 = 5;
/// It also stands for the 16 octets that the zone keeps for it.
const CHANGE: i64 = 14;

/// 0001-01-01T00:00:00Z and 9999-12-31T23:59:59Z.
const FIRST: i64 = -62_135_596_800;
const LAST: i64 = 253_402_300_799;

const OFFSET: Error = Error::Invalid(Reason::IcalOffset);
const ONSET: Error = Error::Invalid(Reason::IcalOnset);
const OBSERVANCE: Error = Error::Invalid(Reason::IcalObservance);
const CONFLICT: Error = Error::Invalid(Reason::IcalConflict);

const STANDARD: u128 = key("STANDARD");
const DAYLIGHT: u128 = key("DAYLIGHT");
const TZID: u128 = key("TZID");
const DTSTART: u128 = key("DTSTART");
const TZOFFSETFROM: u128 = key("TZOFFSETFROM");
const TZOFFSETTO: u128 = key("TZOFFSETTO");
const RRULE: u128 = key("RRULE");
const RDATE: u128 = key("RDATE");
const EXDATE: u128 = key("EXDATE");
const EXRULE: u128 = key("EXRULE");

/// One VTIMEZONE directly in a calendar object.
#[derive(Debug, Clone)]
pub(super) struct Definition<'a> {
    /// Index into the methods of the stream, as in a row.
    pub object: usize,
    pub line: usize,
    /// From its BEGIN line to its END line, both included.
    pub octets: &'a [u8],
}

/// What reading and building cost.
#[derive(Debug)]
pub(super) struct Work {
    /// The units that definitions may still take. Below 0 once one needed more.
    pub left: i64,
    /// Those examined, as in reading, and those of the values handed to a
    /// constructor.
    pub octets: usize,
    /// The days of the periods of the rules that were expanded.
    #[cfg_attr(not(test), allow(dead_code))]
    pub days: i64,
}

impl Default for Work {
    fn default() -> Self {
        Self::new(i64::MAX)
    }
}

impl Work {
    pub(super) fn new(left: i64) -> Self {
        Self {
            left,
            octets: 0,
            days: 0,
        }
    }
    /// An error if there was too little left, and in every call after that.
    fn spend(&mut self, units: i64) -> Result<(), Error> {
        self.left = self.left.saturating_sub(units);
        if self.left < 0 {
            return Err(Error::InputLimit);
        }
        Ok(())
    }
    fn add(&mut self, octets: usize) {
        self.octets = self.octets.saturating_add(octets);
    }
}

/// The zone that the definitions of one calendar object give to a name.
pub(super) fn zone(definitions: &[Definition<'_>], name: &str) -> Result<Option<Zone>, Fault> {
    let work = &mut Work::default();
    let named: Vec<_> = definitions
        .iter()
        .filter(|definition| definition.name(work).as_deref() == Some(name))
        .collect();
    build(&named, name, work)
}

/// The zone of all definitions of one name.
fn build(named: &[&Definition<'_>], name: &str, work: &mut Work) -> Result<Option<Zone>, Fault> {
    let Some((first, others)) = named.split_first() else {
        return Ok(None);
    };
    let here = |error| Fault::new(error, first.line);
    // Nothing is read then.
    if work.left <= 0 {
        return Err(here(Error::InputLimit));
    }
    let before = work.octets;
    let observances = first.read(work).and_then(|observances| {
        for other in others {
            if other.read(work)? != observances {
                return Err(Fault::new(CONFLICT, other.line));
            }
        }
        Ok(observances)
    });
    let read = size(work.octets.saturating_sub(before));
    let spent = work.spend(read.div_euclid(OCTETS_OF_UNIT).saturating_add(DEFINITION));
    let observances = observances?;
    spent.map_err(here)?;
    let zone = table(name, &observances, work);
    zone.map(Some).map_err(here)
}

// ---- the zones of an object ----

/// The definitions of one calendar object by their names, and the zone or the
/// fault of each name that was asked for.
#[derive(Debug)]
pub(super) struct Defined<'a> {
    names: Uids,
    named: Vec<Named<'a>>,
}

/// The zones of the definitions that are the only ones of their name in their
/// object, by their octets, which hold the name.
pub(super) type Built<'a> = BTreeMap<&'a [u8], Zone>;

#[derive(Debug)]
struct Named<'a> {
    name: String,
    definitions: Vec<&'a Definition<'a>>,
    zone: Option<Result<Option<Zone>, Fault>>,
}

impl Texts for [Named<'_>] {
    fn text(&self, place: usize) -> Option<&str> {
        self.get(place).map(|named| named.name.as_str())
    }
}

impl<'a> Defined<'a> {
    /// Reads the names, and nothing else of a definition.
    pub(super) fn new(definitions: &'a [Definition<'a>], work: &mut Work) -> Self {
        let mut names = Uids::default();
        let mut all: Vec<Named<'a>> = Vec::new();
        for definition in definitions {
            let Some(name) = definition.name(work) else {
                continue;
            };
            let probe = names.probe_decoded(all.as_slice(), &name);
            work.add(probe.examined);
            if let Some(named) = names.row(&probe).and_then(|place| all.get_mut(place)) {
                named.definitions.push(definition);
                continue;
            }
            names.add(all.as_slice(), &probe, all.len());
            all.push(Named {
                name,
                definitions: vec![definition],
                zone: None,
            });
        }
        Self { names, named: all }
    }
    /// Builds the zone of a name when it is first asked for, or takes that of a
    /// definition with the same octets, which another object can have. A fault is
    /// not taken over, since it names a line.
    pub(super) fn zone(
        &mut self,
        name: &str,
        built: &mut Built<'a>,
        work: &mut Work,
    ) -> Result<Option<Zone>, Fault> {
        let probe = self.names.probe_decoded(self.named.as_slice(), name);
        work.add(probe.examined);
        let place = self.names.row(&probe);
        let Some(named) = place.and_then(|place| self.named.get_mut(place)) else {
            return Ok(None);
        };
        let zone = named.zone.get_or_insert_with(|| {
            let &[only] = named.definitions.as_slice() else {
                return build(&named.definitions, name, work);
            };
            if let Some(zone) = built.get(only.octets) {
                return Ok(Some(zone.clone()));
            }
            let zone = build(&[only], name, work)?;
            built.extend(zone.clone().map(|zone| (only.octets, zone)));
            Ok(zone)
        });
        zone.clone()
    }
}

// ---- lines ----

/// What a line of a definition is.
#[derive(Clone, Copy)]
enum Part {
    /// A property directly in the VTIMEZONE.
    Property,
    /// The BEGIN line of an observance, a property directly in it and its END.
    Begin,
    Observed,
    End,
}

impl Definition<'_> {
    /// Visit the lines that are not skipped. The components nest, which reading
    /// the stream has checked.
    fn visit<E>(
        &self,
        work: &mut Work,
        mut visit: impl FnMut(Part, &mut Cut<'_, '_>) -> Result<(), E>,
    ) -> Result<(), E> {
        let mut lexer = Lexer::new(self.octets, self.line);
        // How many components are open, and whether the second is an observance.
        let mut open = 0usize;
        let mut observance = false;
        let mut result = Ok(());
        while let Some(head) = lexer.advance() {
            let line = lexer.line();
            work.add(line.len());
            let mut cut = Cut::new(head, line, core::str::from_utf8(line).ok());
            let part = match cut.structure() {
                Some(BEGIN) => {
                    open = open.saturating_add(1);
                    if open == 2 {
                        let mut name = Name::default();
                        work.add(cut.scan.rest().len());
                        cut.scan.rest().iter().all(|&octet| name.push(octet));
                        observance = matches!(name.key, STANDARD | DAYLIGHT);
                    }
                    (open == 2 && observance).then_some(Part::Begin)
                }
                Some(_) => {
                    open = open.saturating_sub(1);
                    (open == 1 && observance).then_some(Part::End)
                }
                None if open == 1 => Some(Part::Property),
                None => (open == 2 && observance).then_some(Part::Observed),
            };
            if let Some(part) = part {
                result = visit(part, &mut cut);
            }
            work.add(cut.scan.examined());
            if result.is_err() {
                break;
            }
        }
        work.add(lexer.examined());
        result
    }
    /// The decoded name. `None` for a definition that is never examined.
    fn name(&self, work: &mut Work) -> Option<String> {
        let mut name = None;
        // An error ends the search without a name.
        self.visit(work, |part, cut| match part {
            Part::Property if cut.name.key == TZID && cut.text.is_some() => {
                if cut.head.control || name.is_some() {
                    return Err(());
                }
                let value = cut.value(&WORDS).map_err(|_| ())?;
                cut.scan.reread(value.len());
                name = Some(decoded(value).collect::<String>());
                Ok(())
            }
            _ => Ok(()),
        })
        .ok()?;
        name.filter(|name| !name.is_empty())
    }
    fn read(&self, work: &mut Work) -> Result<Vec<Observance>, Fault> {
        let mut observances = Vec::new();
        let mut properties = 0;
        let mut draft = Draft::default();
        self.visit(work, |part, cut| {
            let line = cut.head.number;
            let here = |error| Fault::new(error, line);
            match part {
                Part::Property => counted(&mut properties, cut).map_err(here),
                Part::Begin if observances.len() >= OBSERVANCES => Err(here(Error::InputLimit)),
                Part::Begin => {
                    draft.line = line;
                    Ok(())
                }
                Part::Observed => draft.property(cut).map_err(here),
                Part::End => {
                    observances.push(mem::take(&mut draft).finish()?);
                    Ok(())
                }
            }
        })?;
        if observances.is_empty() {
            return Err(Fault::new(OBSERVANCE, self.line));
        }
        Ok(observances)
    }
}

/// The first two faults of one line, but for the control character.
fn counted(properties: &mut usize, cut: &Cut<'_, '_>) -> Result<(), Error> {
    *properties = properties.saturating_add(1);
    if *properties > PROPERTIES {
        return Err(Error::InputLimit);
    }
    cut.text.map(|_| ()).ok_or(CONTENT)
}

/// An observance whose END line was not read yet.
#[derive(Default)]
struct Draft {
    line: usize,
    properties: usize,
    start: Option<i64>,
    from: Option<i32>,
    to: Option<i32>,
    rule: Option<RRule>,
    dates: Vec<i64>,
}

impl Draft {
    fn property(&mut self, cut: &mut Cut<'_, '_>) -> Result<(), Error> {
        counted(&mut self.properties, cut)?;
        let repeated = match cut.name.key {
            EXDATE | EXRULE => return Err(Error::Invalid(Reason::Property)),
            DTSTART => self.start.is_some(),
            TZOFFSETFROM => self.from.is_some(),
            TZOFFSETTO => self.to.is_some(),
            RRULE => self.rule.is_some(),
            RDATE => false,
            _ => return Ok(()),
        };
        if cut.head.control {
            return Err(CONTENT);
        }
        match cut.name.key {
            RRULE if repeated => return Err(Error::Unsupported(Reason::MultipleRules)),
            _ if repeated => return Err(REPEATED),
            DTSTART => self.start = Some(reading(local(cut)?)?),
            RDATE => {
                for item in local(cut)?.split(',') {
                    self.dates.push(reading(item)?);
                }
            }
            RRULE => self.rule = Some(rule(cut)?),
            TZOFFSETFROM => self.from = Some(offset(cut)?),
            _ => self.to = Some(offset(cut)?),
        }
        Ok(())
    }
    fn finish(mut self) -> Result<Observance, Fault> {
        let missing = |error| Fault::new(error, self.line);
        let start = self.start;
        let start = start.ok_or_else(|| missing(Error::Invalid(Reason::MissingStart)))?;
        let from = self.from.ok_or_else(|| missing(OFFSET))?;
        let to = self.to.ok_or_else(|| missing(OFFSET))?;
        self.dates.sort_unstable();
        self.dates.dedup();
        Ok(Observance {
            start,
            from,
            to,
            rule: self.rule,
            dates: self.dates,
        })
    }
}

/// The value of a DTSTART or RDATE line without a TZID.
fn local<'l>(cut: &mut Cut<'l, '_>) -> Result<&'l str, Error> {
    const TIMES: Reads = Reads {
        tzid: true,
        types: &["DATE-TIME"],
        ..Reads::NONE
    };
    let (found, value) = cut.parameters(&TIMES)?;
    cut.scan.reread(value.len());
    match found.tzid {
        Some(_) => Err(ONSET),
        None => Ok(value),
    }
}
fn reading(value: &str) -> Result<i64, Error> {
    if value.ends_with(['Z', 'z']) {
        return Err(ONSET);
    }
    seconds(value.parse()?)
}
fn offset(cut: &mut Cut<'_, '_>) -> Result<i32, Error> {
    let value = cut.value(&Reads {
        types: &["UTC-OFFSET"],
        ..Reads::NONE
    })?;
    cut.scan.reread(value.len());
    let (negative, digits) = match value.as_bytes() {
        [b'+', digits @ ..] => (false, digits),
        [b'-', digits @ ..] => (true, digits),
        _ => return Err(OFFSET),
    };
    if !matches!(digits.len(), 4 | 6) {
        return Err(OFFSET);
    }
    let mut total = 0i32;
    for (pair, (most, unit)) in digits.chunks(2).zip([(23, 3600), (59, 60), (59, 1)]) {
        let mut number = 0i32;
        for digit in pair {
            if !digit.is_ascii_digit() {
                return Err(OFFSET);
            }
            let digit = i32::from(digit.saturating_sub(b'0'));
            number = number.saturating_mul(10).saturating_add(digit);
        }
        if number > most {
            return Err(OFFSET);
        }
        total = total.saturating_add(number.saturating_mul(unit));
    }
    match negative {
        true if total == 0 => Err(OFFSET),
        true => Ok(total.saturating_neg()),
        false => Ok(total),
    }
}
fn rule(cut: &mut Cut<'_, '_>) -> Result<RRule, Error> {
    let value = cut.value(&Reads {
        types: &["RECUR"],
        ..Reads::NONE
    })?;
    cut.scan.reread(value.len());
    let rule = RRule::parse(value)?;
    match rule.until() {
        None | Some(Until::Utc(_)) => Ok(rule),
        Some(_) => Err(Error::Invalid(Reason::UntilType)),
    }
}

// ---- clock readings ----

fn seconds(reading: LocalDateTime) -> Result<i64, Error> {
    let (year, month, day) = reading.date();
    let (hour, minute, second) = reading.time();
    Instant::utc(year, month, day, hour, minute, second).map(Instant::unix_seconds)
}
/// The reverse, for a reading from [`FIRST`] to [`LAST`].
fn clock(seconds: i64) -> Result<LocalDateTime, Error> {
    let text = format!("{}", Instant::from_unix(seconds)?);
    text.trim_end_matches('Z').parse()
}

// ---- observances ----

/// Equal if they are equal as read. The dates are sorted and each is there once.
#[derive(Debug, PartialEq)]
struct Observance {
    start: i64,
    from: i32,
    to: i32,
    rule: Option<RRule>,
    dates: Vec<i64>,
}

impl Observance {
    /// The last reading that the rule can give, by its UNTIL.
    fn end(&self) -> i64 {
        match self.rule.as_ref().and_then(RRule::until) {
            Some(Until::Utc(t)) => LAST.min(t.unix_seconds().saturating_add(self.from.into())),
            _ => LAST,
        }
    }
    /// The rule and the number of its periods, if it has any.
    fn periods(&self) -> Result<Option<(&RRule, i64)>, Error> {
        let end = self.end();
        let Some(rule) = self.rule.as_ref().filter(|_| end >= self.start) else {
            return Ok(None);
        };
        let between = place(rule, end)?.saturating_sub(place(rule, self.start)?);
        let steps = between.checked_div(rule.interval().into()).unwrap_or(0);
        Ok(Some((rule, steps.saturating_add(1))))
    }
    /// Its onsets, sorted, if they are not too many.
    fn onsets(&self, work: &mut Work) -> Result<Vec<i64>, Error> {
        let from = i64::from(self.from);
        // No label after this one is an instant of the supported years.
        let last = LAST.saturating_add(from);
        work.spend(size(self.dates.len()).saturating_mul(READING))?;
        let mut labels = self.dates.clone();
        match &self.rule {
            None => labels.push(self.start),
            Some(rule) => {
                let last = last.min(self.end());
                if self.start <= last {
                    let count = rule.count().and_then(|count| usize::try_from(count).ok());
                    // One past the limit is enough to know.
                    let most = count.unwrap_or(usize::MAX).min(ONSETS.saturating_add(1));
                    let (start, last) = (clock(self.start)?, clock(last)?);
                    // The search spends while a reading is taken, so both share it.
                    let left = Cell::from_mut(&mut work.left);
                    let spend = |units| {
                        left.set(left.get().saturating_sub(units));
                        left.get() >= 0
                    };
                    for label in rule.readings_counted(start, last, spend).take(most) {
                        if !spend(READING) {
                            break;
                        }
                        labels.push(seconds(label)?);
                    }
                }
            }
        }
        // The search ended early if too little was left.
        work.spend(0)?;
        labels.retain(|&label| label <= last);
        labels.sort_unstable();
        labels.dedup();
        for label in &mut labels {
            *label = label.saturating_sub(from);
        }
        Ok(labels)
    }
}

/// The number of the period that holds a reading, from any fixed one.
fn place(rule: &RRule, reading: i64) -> Result<i64, Error> {
    let (year, month, _) = clock(reading)?.date();
    let time = reading.saturating_sub(FIRST);
    let day = time / 86_400;
    Ok(match rule.frequency() {
        Frequency::Yearly => year.into(),
        Frequency::Monthly => i64::from(year)
            .saturating_mul(12)
            .saturating_add(month.into()),
        // January 1 of year 1 is a Monday, as is the first weekday.
        Frequency::Weekly => day.saturating_sub(rule.week_start() as i64).div_euclid(7),
        Frequency::Daily => day,
        Frequency::Hourly => time / 3_600,
        Frequency::Minutely => time / 60,
        Frequency::Secondly => time,
    })
}
/// The days that are searched in one period, with or without a label.
fn length(rule: &RRule) -> i64 {
    match rule.frequency() {
        Frequency::Yearly => 366,
        Frequency::Monthly => 31,
        Frequency::Weekly => 7,
        _ => 1,
    }
}
fn size(len: usize) -> i64 {
    i64::try_from(len).unwrap_or(i64::MAX)
}
/// A bound on the labels in one period, if BYSETPOS needs all of them.
fn weight(rule: &RRule) -> i64 {
    if rule.by_set_pos().is_empty() {
        return 1;
    }
    // Lists are short: each value is there once.
    let days = match (rule.frequency(), size(rule.by_month().len())) {
        (Frequency::Yearly, 0) => 366,
        (Frequency::Yearly, months) => months.saturating_mul(31),
        (Frequency::Monthly, _) => 31,
        (Frequency::Weekly, _) => 7,
        _ => 1,
    };
    let clocks = [rule.by_hour(), rule.by_minute(), rule.by_second()];
    let sizes = clocks.iter().map(|values| size(values.len()).max(1));
    sizes.fold(days, i64::saturating_mul)
}

// ---- the table ----

fn table(name: &str, observances: &[Observance], work: &mut Work) -> Result<Zone, Error> {
    // A sum that saturates is over its limit. Within the first limit there are
    // at most 1,000,000 periods, so at most 366,000,000 days.
    let (mut weighted, mut days) = (0i64, 0i64);
    for observance in observances {
        if let Some((rule, periods)) = observance.periods()? {
            weighted = weighted.saturating_add(periods.saturating_mul(weight(rule)));
            days = days.saturating_add(periods.saturating_mul(length(rule)));
        }
    }
    // The two have one error and one line, so their order does not show.
    if weighted > PERIODS || days > PERIOD_DAYS {
        return Err(Error::InputLimit);
    }
    work.days = work.days.saturating_add(days);
    // Each with the place of its observance.
    let mut onsets = Vec::new();
    for (place, observance) in observances.iter().enumerate() {
        work.spend(OBSERVED)?;
        let found = observance.onsets(work)?;
        if onsets.len().saturating_add(found.len()) > ONSETS {
            return Err(Error::InputLimit);
        }
        onsets.extend(found.into_iter().map(|at| (at, place, observance)));
    }
    onsets.sort_unstable_by_key(|&(at, place, _)| (at, place));
    let &(_, _, earliest) = onsets.first().ok_or(OBSERVANCE)?;
    let pairs = onsets.iter().zip(onsets.iter().skip(1));
    for ((at, _, one), (next, _, other)) in pairs {
        if at == next && one.to != other.to {
            return Err(CONFLICT);
        }
    }
    let mut initial = earliest.from;
    let mut offset = initial;
    let mut changes = Vec::new();
    for (at, _, observance) in onsets {
        if at > FIRST && observance.to != offset {
            changes.push(Transition {
                at: Instant::from_unix(at)?,
                offset: observance.to,
            });
        }
        offset = observance.to;
        if at <= FIRST {
            initial = offset;
        }
    }
    work.spend(size(changes.len()).saturating_mul(CHANGE))?;
    Zone::new(name, &version(initial, &changes), initial, &changes)
}

/// The same for all zones with the same offsets.
fn version(initial: i32, changes: &[Transition]) -> String {
    use fmt::Write;
    let mut hash = Fnv(0xcbf2_9ce4_8422_2325);
    // Writing to it cannot fail.
    let _ = write!(hash, "{initial}");
    for Transition { at, offset } in changes {
        let _ = write!(hash, ";{},{offset}", at.unix_seconds());
    }
    format!("vtimezone-{:016x}", hash.0)
}

/// The 64-bit FNV-1a hash of the text written to it.
struct Fnv(u64);

impl fmt::Write for Fnv {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for &octet in text.as_bytes() {
            self.0 = (self.0 ^ u64::from(octet)).wrapping_mul(0x100_0000_01b3);
        }
        Ok(())
    }
}
