//! One row to a [`Series`]: the master to a plan, and its overrides.
//!
//! The public constructors of a plan and of a series check every value. They
//! name no line, though, and stop at their own first fault. So the overrides are
//! read here in the order of the profile, "Faults of a row". Each is read once,
//! and gives the constructor lines that this module writes.
use super::super::{Basis, Length, LocalDateTime, Plan, Schedule};
use super::component::{
    allowed, cancelled, timed, Cut, CONTENT, DATES, DTEND, DTSTAMP, DTSTART, DUE, DURATION, EXDATE,
    EXRULE, FRAGMENT, RDATE, RECURRENCE_ID, REPEATED, RRULE, SEQUENCE, STATUS,
};
use super::lines::{Lexer, Parameters, Reads, BEGIN};
use super::vtimezone::Definition;
use super::{
    Component, Error, Event, Fault, FileZones, Instant, Kind, Policy, Reason, Row, Series, Zone,
};
use alloc::{borrow::Cow, format, string::String, vec::Vec};
use core::fmt::Write;

/// The most overrides of one row.
const OVERRIDES: usize = 65_536;

const MIXED: Error = Error::Unsupported(Reason::MixedTimeBases);

/// The series of a row, or its first fault, and the work: the number of octets
/// examined, as in reading, and of those handed to another constructor.
pub(super) fn compile<'a>(
    event: &Event<'a>,
    zones: &mut FileZones<'a>,
    projection: Option<&Zone>,
    policy: Policy,
) -> (Result<Series, Fault>, usize) {
    let before = zones.work.octets;
    let mut compiler = Compiler {
        zones,
        definitions: event.definitions,
        projection,
        policy,
        found: None,
        utc: false,
        zone: None,
        work: 0,
    };
    let undated = event.row.undated(event.method.is_some());
    let result = compiler.row(event.row, undated);
    let defined = compiler.zones.work.octets.saturating_sub(before);
    (result, compiler.work.saturating_add(defined))
}

struct Compiler<'z, 'a> {
    zones: &'z mut FileZones<'a>,
    /// Those of the object of the row.
    definitions: &'a [Definition<'a>],
    projection: Option<&'z Zone>,
    policy: Policy,
    /// The basis of the series, as the file writes it. Without a master it is
    /// that of the first date that is not in UTC.
    found: Option<Basis>,
    /// Whether a date in UTC came before the basis was found.
    utc: bool,
    /// That of the basis.
    zone: Option<Zone>,
    work: usize,
}

impl Compiler<'_, '_> {
    fn row(&mut self, row: &Row<'_>, undated: bool) -> Result<Series, Fault> {
        if let Some(fault) = &row.fault {
            return Err(fault.clone());
        }
        let line = row.components.first().map_or(0, |first| first.line);
        let mut plan = None;
        let mut cancelled = false;
        if let Some(master) = row.components.iter().find(|c| !c.overriding) {
            let here = |error| Fault::new(error, master.line);
            let (text, status) = self.fragment(master, None, !undated).map_err(here)?;
            cancelled = status;
            if !undated {
                plan = Some(self.master(master, &text)?);
            }
        }
        let overrides = row.components.iter().filter(|c| c.overriding);
        if let Some(extra) = overrides.clone().nth(OVERRIDES) {
            return Err(Fault::new(Error::InputLimit, extra.line));
        }
        let texts = self.overrides(row.kind, overrides, cancelled && plan.is_none())?;
        let mut series = match plan {
            Some(plan) => Series::builder(plan),
            None => Series::without_master(self.zone.clone(), self.policy),
        };
        if cancelled {
            series = series.cancelled();
        }
        for text in texts {
            self.count(text.len());
            series = series.with_override(&text);
        }
        series.build().map_err(|error| Fault::new(error, line))
    }
    fn count(&mut self, octets: usize) {
        self.work = self.work.saturating_add(octets);
    }

    // ---- the zone ----

    /// The zone of a TZID, asked for at most once for a row. A fault of a
    /// definition has a line of its own.
    fn resolve(&mut self, name: &str, line: usize) -> Result<Zone, Fault> {
        let zone = self.zones.zone(self.definitions, name, line)?;
        // Every TZID is written with the name of the zone.
        let unfit = |c: char| c == '"' || c.is_ascii_control() && c != '\t';
        if zone.name().contains(unfit) {
            return Err(Fault::new(Error::Invalid(Reason::Tzid), line));
        }
        Ok(zone)
    }
    /// The zone of floating and DATE values.
    fn projected(&self) -> Result<Zone, Error> {
        self.projection.cloned().ok_or(Error::MissingZone)
    }
    /// Check a basis against that of the series, or against the dates so far.
    fn agree(&mut self, basis: &Basis, line: usize) -> Result<(), Fault> {
        let here = |error| Fault::new(error, line);
        let agrees = match (&self.found, basis) {
            (Some(Basis::Zoned(_)), Basis::Utc) => true,
            (Some(found), _) => found == basis,
            (None, Basis::Utc) => {
                self.utc = true;
                return Ok(());
            }
            (None, Basis::Zoned(name)) => {
                self.zone = Some(self.resolve(name, line)?);
                true
            }
            (None, _) if self.utc => false,
            (None, _) => {
                self.zone = Some(self.projected().map_err(here)?);
                true
            }
        };
        if !agrees {
            return Err(here(MIXED));
        }
        if self.found.is_none() {
            self.found = Some(basis.clone());
        }
        Ok(())
    }

    // ---- the master ----

    /// The plan of a fragment. Every fault names the BEGIN line.
    fn master(&mut self, master: &Component<'_>, text: &str) -> Result<Plan, Fault> {
        let here = |error| Fault::new(error, master.line);
        self.count(text.len());
        let mut schedule = Schedule::parse(text).map_err(here)?;
        if schedule.start().is_none() {
            return Err(here(Error::Invalid(Reason::MissingStart)));
        }
        let basis = schedule.basis().clone();
        let zone = match &basis {
            Basis::Utc => None,
            Basis::Zoned(name) => {
                let zone = self.resolve(name, master.line)?;
                if zone.name() != name {
                    let text = self.fragment(master, Some(zone.name()), true);
                    let (text, _) = text.map_err(here)?;
                    self.count(text.len());
                    schedule = Schedule::parse(&text).map_err(here)?;
                }
                Some(zone)
            }
            Basis::Floating | Basis::Date => Some(self.projected().map_err(here)?),
        };
        self.found = Some(basis);
        self.zone = zone.clone();
        match zone {
            None => schedule.compile(),
            Some(zone) => schedule.compile_in(zone, self.policy),
        }
        .map_err(here)
    }
    /// The fragment, if it is wanted, and whether the master is cancelled. Each
    /// TZID is written as `zone`, if there is one.
    fn fragment(
        &mut self,
        master: &Component<'_>,
        zone: Option<&str>,
        wanted: bool,
    ) -> Result<(String, bool), Error> {
        let mut text = String::new();
        let mut dead = false;
        self.visit(master, |cut| {
            let key = cut.name.key;
            if key == STATUS {
                dead = cancelled(cut)?;
            } else if key == EXRULE && wanted {
                text.push_str("EXRULE:\n");
            } else if let Some(timed) = timed(key).filter(|_| wanted) {
                let (found, value) = cut.parameters(&timed.reads)?;
                cut.scan.reread(value.len());
                text.push_str(timed.name);
                if timed.reads.tzid {
                    if let Some(kind) = &found.value {
                        text.push_str(";VALUE=");
                        text.push_str(kind);
                    }
                    if let Some(tzid) = &found.tzid {
                        text.push_str(";TZID=\"");
                        text.push_str(zone.unwrap_or(tzid));
                        text.push('"');
                    }
                }
                text.push(':');
                text.push_str(value);
                text.push('\n');
            }
            // Reading has checked it with the names of the file.
            match text.len() > FRAGMENT {
                true => Err(Error::InputLimit),
                false => Ok(()),
            }
        })?;
        Ok((text, dead))
    }
    /// Visit the properties directly in a component. Its row has no fault, so
    /// they are well formed and the components in it nest.
    fn visit<E>(
        &mut self,
        component: &Component<'_>,
        mut visit: impl FnMut(&mut Cut<'_, '_>) -> Result<(), E>,
    ) -> Result<(), E> {
        let mut lexer = Lexer::new(component.octets, component.line);
        let mut open = 0usize;
        let mut read = 0usize;
        let mut result = Ok(());
        while let Some(head) = lexer.advance() {
            let line = lexer.line();
            read = read.saturating_add(line.len());
            let mut cut = Cut::new(head, line, core::str::from_utf8(line).ok());
            match cut.structure() {
                Some(BEGIN) => open = open.saturating_add(1),
                Some(_) => open = open.saturating_sub(1),
                None if open == 1 => result = visit(&mut cut),
                None => {}
            }
            read = read.saturating_add(cut.scan.examined());
            if result.is_err() {
                break;
            }
        }
        self.count(read.saturating_add(lexer.examined()));
        result
    }

    // ---- the overrides ----

    /// The lines for each override that counts, in the order of the stream.
    /// `dead`: the master has no times and is cancelled, so all of them are.
    fn overrides<'a>(
        &mut self,
        kind: Kind,
        overrides: impl Iterator<Item = &'a Component<'a>>,
        dead: bool,
    ) -> Result<Vec<String>, Fault> {
        let mut given = Vec::new();
        for component in overrides {
            let mut read = Override::default();
            // Every fault is kept with its property.
            let Ok(()) = self.visit(component, |cut| {
                read.property(kind, cut);
                Ok::<(), core::convert::Infallible>(())
            });
            let known = self.identify(component.line, &read)?;
            given.push((known, component.line, read));
        }
        // The last one of each key counts.
        let known = given.iter().map(|(known, ..)| *known).enumerate();
        let mut order: Vec<_> = known.map(|(place, known)| (known, place)).collect();
        order.sort_unstable();
        let later = order.iter().skip(1).map(|(known, _)| Some(known.key));
        let later = later.chain([None]);
        let kept = order.iter().zip(later);
        let kept = kept.filter(|((known, _), later)| Some(known.key) != *later);
        let mut kept: Vec<_> = kept.map(|((_, place), _)| *place).collect();
        kept.sort_unstable();
        let kept: Vec<_> = kept.iter().filter_map(|&place| given.get(place)).collect();
        let mut texts = Vec::with_capacity(kept.len());
        for (_, line, read) in kept {
            let here = |error| Fault::new(error, *line);
            if !read.cancelled {
                self.lines(*line, read)?;
            }
            // What is left compares the values and limits the text. An override
            // without its master has the same faults there. The zone that the
            // text names is known by now.
            let mut text = self.text(read, !read.cancelled);
            self.alone(&text).map_err(here)?;
            if dead && !read.cancelled {
                text = self.text(read, false);
                self.alone(&text).map_err(here)?;
            }
            texts.push(text);
        }
        Ok(texts)
    }
    /// Step 3 of "Building a series" in docs/rfc5545.md.
    fn identify(&mut self, line: usize, read: &Override) -> Result<Known, Fault> {
        let here = |error| Fault::new(error, line);
        let Some(key) = &read.key else {
            return Err(here(Error::Invalid(Reason::Property)));
        };
        let (range, date) = key.value()?;
        if let Range::Bad(error) = range {
            return Err(here(error.clone()));
        }
        if read.rule {
            return Err(here(Error::Unsupported(Reason::Property)));
        }
        let date = date.as_ref();
        let date = date.map_err(|error| Fault::new(error.clone(), key.line))?;
        self.agree(&date.basis, line)?;
        key.once()?;
        let at = match self.label(read, date) {
            // The name of the zone is too long. The faults of the lines come first.
            Err(Error::InputLimit) => None,
            at => Some(at.map_err(here)?),
        };
        let mut revision = (0, None);
        if let Some(sequence) = &read.sequence {
            revision.0 = *sequence.value()?;
            sequence.once()?;
        }
        if let Some(stamp) = &read.stamp {
            revision.1 = Some(*stamp.value()?);
            stamp.once()?;
        }
        let Some(key) = at else {
            if !read.cancelled {
                self.lines(line, read)?;
            }
            return Err(here(Error::InputLimit));
        };
        Ok(Known { key, revision })
    }
    /// The instant of a key.
    fn label(&mut self, read: &Override, date: &Date) -> Result<Instant, Error> {
        let mut text = String::new();
        self.key(read, &mut text);
        // The key alone is a series of one item, and that names no instance.
        let series = self.alone(&text)?;
        let keys = series.unmatched(1)?;
        match keys.first() {
            Some(&key) => Ok(key),
            // Not reached: a series without a plan returns every key.
            None => format!("{}Z", date.reading).parse(),
        }
    }
    /// A series of one override without the master.
    fn alone(&mut self, text: &str) -> Result<Series, Error> {
        self.count(text.len());
        let series = Series::without_master(self.zone.clone(), self.policy);
        series.with_override(text).build()
    }
    /// Step 5 there, for one override that counts: the faults of its lines.
    fn lines(&mut self, line: usize, read: &Override) -> Result<(), Fault> {
        let mut utc = None;
        if let Some(start) = &read.start {
            let date = start.value()?;
            self.agree(&date.basis, line)?;
            utc = Some(date.basis == Basis::Utc);
            start.once()?;
        }
        if let Some(end) = &read.end {
            let date = end.value()?;
            // Both in UTC or neither, whatever the zone.
            if utc.is_some_and(|utc| utc != (date.basis == Basis::Utc)) {
                return Err(Fault::new(MIXED, line));
            }
            self.agree(&date.basis, line)?;
            end.once()?;
        }
        if let Some(duration) = &read.duration {
            duration.value()?;
            duration.once()?;
        }
        Ok(())
    }

    // ---- lines for a constructor ----

    fn text(&self, read: &Override, live: bool) -> String {
        let mut text = String::new();
        self.key(read, &mut text);
        if !live {
            text.push_str("STATUS:CANCELLED\n");
            return text;
        }
        if let Some(Ok(start)) = read.start.as_ref().map(|start| &start.first) {
            self.date("DTSTART", start, &mut text);
        }
        if let Some(Ok(end)) = read.end.as_ref().map(|end| &end.first) {
            self.date("DTEND", end, &mut text);
        }
        if let Some(Ok((length, timed))) = read.duration.as_ref().map(|slot| &slot.first) {
            let (days, seconds) = (length.days(), length.seconds());
            // Writing to a string cannot fail.
            let _ = match timed {
                true => writeln!(text, "DURATION:P{days}DT{seconds}S"),
                false => writeln!(text, "DURATION:P{days}D"),
            };
        }
        text
    }
    fn key(&self, read: &Override, text: &mut String) {
        if let Some(Ok((range, Ok(date)))) = read.key.as_ref().map(|key| &key.first) {
            let name = match range {
                Range::Future => "RECURRENCE-ID;RANGE=THISANDFUTURE",
                _ => "RECURRENCE-ID",
            };
            self.date(name, date, text);
        }
    }
    /// `name` holds the other parameters.
    fn date(&self, name: &str, date: &Date, text: &mut String) {
        text.push_str(name);
        if let (Basis::Zoned(_), Some(zone)) = (&date.basis, &self.zone) {
            text.push_str(";TZID=\"");
            text.push_str(zone.name());
            text.push('"');
        }
        let reading = date.reading;
        // Writing to a string cannot fail.
        let _ = match date.basis {
            Basis::Utc => writeln!(text, ":{reading}Z"),
            Basis::Date => {
                let (year, month, day) = reading.date();
                writeln!(text, ";VALUE=DATE:{year:04}{month:02}{day:02}")
            }
            Basis::Zoned(_) | Basis::Floating => writeln!(text, ":{reading}"),
        };
    }
}

/// What tells an override from others, in the order in which they count: of
/// those with one key the last.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
struct Known {
    key: Instant,
    /// SEQUENCE and DTSTAMP, which a missing one precedes.
    revision: (u32, Option<Instant>),
}

/// The properties of one override, each with its faults, which wait for their
/// place in the order.
#[derive(Default)]
struct Override {
    /// The parameters of its first line are read before the RANGE is judged, and
    /// its value after that.
    key: Option<Slot<(Range, Result<Date, Error>)>>,
    start: Option<Slot<Date>>,
    /// DTEND and DUE are one property here.
    end: Option<Slot<Date>>,
    /// Whether it has a time part.
    duration: Option<Slot<(Length, bool)>>,
    sequence: Option<Slot<u32>>,
    stamp: Option<Slot<Instant>>,
    /// It has an RRULE, RDATE, EXDATE or EXRULE.
    rule: bool,
    cancelled: bool,
}

/// A property that may occur once.
struct Slot<T> {
    line: usize,
    first: Result<T, Error>,
    /// The fault of its second line.
    second: Option<Fault>,
}

enum Range {
    Single,
    Future,
    Bad(Error),
}

/// A date as the file writes it.
struct Date {
    basis: Basis,
    /// That of UTC, or midnight of a DATE.
    reading: LocalDateTime,
}

impl<T> Slot<T> {
    fn value(&self) -> Result<&T, Fault> {
        let first = self.first.as_ref();
        first.map_err(|error| Fault::new(error.clone(), self.line))
    }
    /// The fault of a second line.
    fn once(&self) -> Result<(), Fault> {
        self.second.clone().map_or(Ok(()), Err)
    }
}

/// One more line of a property, with its faults in their order.
fn add<T>(
    slot: &mut Option<Slot<T>>,
    kind: Kind,
    cut: &mut Cut<'_, '_>,
    read: impl FnOnce(&mut Cut<'_, '_>) -> Result<T, Error>,
) {
    let line = cut.head.number;
    let fault = if cut.head.control {
        Some(CONTENT)
    } else if !allowed(kind, cut.name.key) {
        Some(Error::Invalid(Reason::Property))
    } else {
        None
    };
    match (slot, fault) {
        (Some(slot), fault) => {
            let fault = Fault::new(fault.unwrap_or(REPEATED), line);
            slot.second.get_or_insert(fault);
        }
        (slot, fault) => {
            let first = fault.map_or_else(|| read(cut), Err);
            *slot = Some(Slot {
                line,
                first,
                second: None,
            });
        }
    }
}

impl Override {
    fn property(&mut self, kind: Kind, cut: &mut Cut<'_, '_>) {
        match cut.name.key {
            RECURRENCE_ID => add(&mut self.key, kind, cut, key),
            DTSTART => add(&mut self.start, kind, cut, date),
            DTEND | DUE => add(&mut self.end, kind, cut, date),
            DURATION => add(&mut self.duration, kind, cut, duration),
            SEQUENCE => add(&mut self.sequence, kind, cut, sequence),
            DTSTAMP => add(&mut self.stamp, kind, cut, stamp),
            RRULE | RDATE | EXDATE | EXRULE => self.rule = true,
            // Reading has checked the line.
            STATUS => self.cancelled = cancelled(cut).unwrap_or(false),
            _ => {}
        }
    }
}

// ---- values ----

fn key(cut: &mut Cut<'_, '_>) -> Result<(Range, Result<Date, Error>), Error> {
    const KEY: Reads = Reads {
        range: true,
        ..DATES
    };
    let (found, value) = cut.parameters(&KEY)?;
    let range = found.range.as_deref();
    let is = |name: &str| range.is_some_and(|range| range.eq_ignore_ascii_case(name));
    let range = if range.is_none() {
        Range::Single
    } else if is("THISANDFUTURE") {
        Range::Future
    } else if is("THISANDPRIOR") {
        Range::Bad(Error::Unsupported(Reason::Parameter))
    } else {
        Range::Bad(Error::Invalid(Reason::Parameter))
    };
    cut.scan.reread(value.len());
    Ok((range, dated(found, value)))
}
fn date(cut: &mut Cut<'_, '_>) -> Result<Date, Error> {
    let (found, value) = cut.parameters(&DATES)?;
    cut.scan.reread(value.len());
    dated(found, value)
}
fn dated(found: Parameters<'_>, value: &str) -> Result<Date, Error> {
    let kind = found.value.as_deref();
    let day = kind.is_some_and(|kind| kind.eq_ignore_ascii_case("DATE"));
    let utc = value.strip_suffix(['Z', 'z']);
    let basis = match (found.tzid, day, utc) {
        (None, false, None) => Basis::Floating,
        (None, false, Some(_)) => Basis::Utc,
        (None, true, None) => Basis::Date,
        (Some(name), false, None) => Basis::Zoned(name.into_owned()),
        _ => return Err(Error::Invalid(Reason::DateParameters)),
    };
    let mut reading = Cow::Borrowed(utc.unwrap_or(value));
    if day {
        if value.len() != 8 || !value.bytes().all(|octet| octet.is_ascii_digit()) {
            return Err(Error::Invalid(Reason::DateSyntax));
        }
        reading = Cow::Owned(format!("{value}T000000"));
    }
    let reading = reading.parse()?;
    Ok(Date { basis, reading })
}
fn duration(cut: &mut Cut<'_, '_>) -> Result<(Length, bool), Error> {
    let value = cut.value(&Reads {
        types: &["DURATION"],
        ..Reads::NONE
    })?;
    cut.scan.reread(value.len());
    // No other part of the grammar has the letter.
    Ok((value.parse()?, value.contains(['T', 't'])))
}
fn stamp(cut: &mut Cut<'_, '_>) -> Result<Instant, Error> {
    let value = cut.value(&Reads {
        types: &["DATE-TIME"],
        ..Reads::NONE
    })?;
    cut.scan.reread(value.len());
    value.parse()
}
/// An integer of RFC 5545 section 3.3.8 in its range.
fn sequence(cut: &mut Cut<'_, '_>) -> Result<u32, Error> {
    let value = cut.value(&Reads {
        types: &["INTEGER"],
        ..Reads::NONE
    })?;
    cut.scan.reread(value.len());
    let digits = value.strip_prefix(['+', '-']).unwrap_or(value);
    let number = digits.bytes().try_fold(0u32, |number, octet| {
        let digit = char::from(octet).to_digit(10)?;
        number.checked_mul(10)?.checked_add(digit)
    });
    let most = i32::MAX.unsigned_abs();
    number
        .filter(|&number| number <= most && !digits.is_empty())
        .filter(|&number| number == 0 || !value.starts_with('-'))
        .ok_or(Error::Invalid(Reason::IcalSequence))
}
