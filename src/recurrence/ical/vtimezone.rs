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
use super::{Error, Fault, Reason};
use alloc::{format, string::String, vec::Vec};
use core::{fmt, mem};

const OBSERVANCES: usize = 1_024;
const ONSETS: usize = 65_536;
const PERIODS: i64 = 1_000_000;
const PERIOD_DAYS: i64 = 16_000_000;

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

/// The zone that the definitions of one calendar object give to a name.
pub(super) fn zone(definitions: &[Definition<'_>], name: &str) -> Result<Option<Zone>, Fault> {
    let named = definitions.iter();
    let mut named = named.filter(|definition| definition.name().as_deref() == Some(name));
    let Some(first) = named.next() else {
        return Ok(None);
    };
    let observances = first.read()?;
    for other in named {
        if other.read()? != observances {
            return Err(Fault::new(CONFLICT, other.line));
        }
    }
    let zone = table(name, &observances);
    zone.map(Some)
        .map_err(|error| Fault::new(error, first.line))
}

// ---- lines ----

/// What a line of a definition is.
enum Part<'l, 'a> {
    /// A property directly in the VTIMEZONE.
    Property(Cut<'l, 'a>),
    /// The BEGIN line of an observance, a property directly in it and its END.
    Begin(usize),
    Observed(Cut<'l, 'a>),
    End,
}

impl Definition<'_> {
    /// Visit the lines that are not skipped. The components nest, which reading
    /// the stream has checked.
    fn visit<E>(&self, mut visit: impl FnMut(Part<'_, '_>) -> Result<(), E>) -> Result<(), E> {
        let mut lexer = Lexer::new(self.octets, self.line);
        // How many components are open, and whether the second is an observance.
        let mut open = 0usize;
        let mut observance = false;
        while let Some(head) = lexer.advance() {
            let number = head.number;
            let line = lexer.line();
            let cut = Cut::new(head, line, core::str::from_utf8(line).ok());
            let part = match cut.structure() {
                Some(BEGIN) => {
                    open = open.saturating_add(1);
                    if open == 2 {
                        let mut name = Name::default();
                        cut.scan.rest().iter().all(|&octet| name.push(octet));
                        observance = matches!(name.key, STANDARD | DAYLIGHT);
                    }
                    (open == 2 && observance).then_some(Part::Begin(number))
                }
                Some(_) => {
                    open = open.saturating_sub(1);
                    (open == 1 && observance).then_some(Part::End)
                }
                None if open == 1 => Some(Part::Property(cut)),
                None => (open == 2 && observance).then_some(Part::Observed(cut)),
            };
            part.map_or(Ok(()), &mut visit)?;
        }
        Ok(())
    }
    /// The decoded name. `None` for a definition that is never examined.
    fn name(&self) -> Option<String> {
        let mut name = None;
        // An error ends the search without a name.
        self.visit(|part| match part {
            Part::Property(mut cut) if cut.name.key == TZID && cut.text.is_some() => {
                if cut.head.control || name.is_some() {
                    return Err(());
                }
                let value = cut.value(&WORDS).map_err(|_| ())?;
                name = Some(decoded(value).collect::<String>());
                Ok(())
            }
            _ => Ok(()),
        })
        .ok()?;
        name.filter(|name| !name.is_empty())
    }
    fn read(&self) -> Result<Vec<Observance>, Fault> {
        let mut observances = Vec::new();
        let mut properties = 0;
        let mut draft = Draft::default();
        self.visit(|part| match part {
            Part::Property(cut) => {
                counted(&mut properties, &cut).map_err(|error| Fault::new(error, cut.head.number))
            }
            Part::Begin(line) if observances.len() >= OBSERVANCES => {
                Err(Fault::new(Error::InputLimit, line))
            }
            Part::Begin(line) => {
                draft.line = line;
                Ok(())
            }
            Part::Observed(mut cut) => {
                let line = cut.head.number;
                let result = draft.property(&mut cut);
                result.map_err(|error| Fault::new(error, line))
            }
            Part::End => {
                observances.push(mem::take(&mut draft).finish()?);
                Ok(())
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
    fn onsets(&self) -> Result<Vec<i64>, Error> {
        let from = i64::from(self.from);
        // No label after this one is an instant of the supported years.
        let last = LAST.saturating_add(from);
        let mut labels = self.dates.clone();
        match &self.rule {
            None => labels.push(self.start),
            Some(rule) => {
                let last = last.min(self.end());
                if self.start <= last {
                    let count = rule.count().and_then(|count| usize::try_from(count).ok());
                    // One past the limit is enough to know.
                    let most = count.unwrap_or(usize::MAX).min(ONSETS.saturating_add(1));
                    for label in rule.readings(clock(self.start)?, clock(last)?).take(most) {
                        labels.push(seconds(label)?);
                    }
                }
            }
        }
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
/// A bound on the labels in one period, if BYSETPOS needs all of them.
fn weight(rule: &RRule) -> i64 {
    if rule.by_set_pos().is_empty() {
        return 1;
    }
    // Lists are short: each value is there once.
    let size = |len: usize| i64::try_from(len).unwrap_or(i64::MAX);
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

fn table(name: &str, observances: &[Observance]) -> Result<Zone, Error> {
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
    // Each with the place of its observance.
    let mut onsets = Vec::new();
    for (place, observance) in observances.iter().enumerate() {
        let found = observance.onsets()?;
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
