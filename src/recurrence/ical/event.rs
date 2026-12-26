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
use super::uids::Names;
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
        named: Names::default(),
        own: Names::default(),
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
    /// The zones of the row that were asked for, by TZID and by their own names.
    named: Names,
    own: Names,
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
        for zone in self.own.zones() {
            series = series.with_zone(zone.clone());
        }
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
        let (probe, known) = self.named.find(name);
        let known = known.cloned();
        self.count(probe.examined);
        if let Some(zone) = known {
            return Ok(zone);
        }
        let zone = self.zones.zone(self.definitions, name, line)?;
        // Every TZID is written with the name of the zone.
        let unfit = |c: char| c == '"' || c.is_ascii_control() && c != '\t';
        if zone.name().contains(unfit) {
            return Err(Fault::new(Error::Invalid(Reason::Tzid), line));
        }
        self.named.add(probe, zone.clone());
        let (probe, known) = self.own.find(zone.name());
        let version = known.map(|known| known.version() == zone.version());
        self.count(probe.examined);
        match version {
            None => self.own.add(probe, zone.clone()),
            Some(true) => {}
            // The constructors tell zones apart by their names.
            Some(false) => return Err(Fault::new(Error::Invalid(Reason::Tzid), line)),
        }
        Ok(zone)
    }
    /// Check the basis of a DTSTART or a DTEND of an override, and find its zone if
    /// it is not that of the series. The DTSTART of a range cannot have another one.
    fn place(&mut self, basis: &Basis, line: usize, range: bool) -> Result<Option<Zone>, Fault> {
        match (&self.found, basis) {
            (Some(found @ (Basis::Utc | Basis::Zoned(_))), Basis::Zoned(name))
                if found != basis && !range =>
            {
                self.resolve(name, line).map(Some)
            }
            _ => self.agree(basis, line).map(|()| None),
        }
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
        let schedule = Schedule::parse(text).map_err(here)?;
        if schedule.start().is_none() {
            return Err(here(Error::Invalid(Reason::MissingStart)));
        }
        let basis = schedule.basis().clone();
        self.found = Some(basis.clone());
        if matches!(basis, Basis::Floating | Basis::Date) {
            let zone = self.projected().map_err(here)?;
            self.zone = Some(zone.clone());
            return schedule.compile_in(zone, self.policy).map_err(here);
        }
        let start = match &basis {
            Basis::Zoned(name) => Some(name.as_str()),
            _ => None,
        };
        let mut names = Vec::new();
        for name in start.into_iter().chain(schedule.end_zone()) {
            names.push((name, self.resolve(name, master.line)?));
        }
        if start.is_some() {
            self.zone = names.first().map(|(_, zone)| zone.clone());
        }
        let mut renamed = None;
        if names.iter().any(|(name, zone)| *name != zone.name()) {
            let (text, _) = self.fragment(master, Some(&names), true).map_err(here)?;
            self.count(text.len());
            renamed = Some(Schedule::parse(&text).map_err(here)?);
        }
        let zones: Vec<_> = names.into_iter().map(|(_, zone)| zone).collect();
        renamed
            .unwrap_or(schedule)
            .compile_zones(&zones, self.policy)
            .map_err(here)
    }
    /// The fragment, if it is wanted, and whether the master is cancelled. Each
    /// TZID is written as the name of its zone in `zones`, if they are given.
    fn fragment(
        &mut self,
        master: &Component<'_>,
        zones: Option<&[(&str, Zone)]>,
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
                        let own = zones.and_then(|zones| {
                            // One of two names.
                            cut.scan.reread(tzid.len());
                            zones.iter().find(|(name, _)| name == tzid)
                        });
                        text.push_str(own.map_or(tzid, |(_, zone)| zone.name()));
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
        undecided(&order, &given)?;
        let later = order.iter().skip(1).map(|(known, _)| Some(known.key));
        let later = later.chain([None]);
        let kept = order.iter().zip(later);
        let kept = kept.filter(|((known, _), later)| Some(known.key) != *later);
        let mut kept: Vec<_> = kept.map(|((_, place), _)| *place).collect();
        kept.sort_unstable();
        let kept: Vec<_> = kept.iter().filter_map(|&place| given.get(place)).collect();
        let mut texts = Vec::with_capacity(kept.len());
        // The constructor takes the zone of the series from the first key that has
        // one. If all of those were dropped, one is given again before the others,
        // so that it is dropped there too.
        let zoned = |read: &Override| matches!(read.basis(), Some(Basis::Zoned(_)));
        if !kept.iter().any(|(_, _, read)| zoned(read)) {
            if let Some((_, _, read)) = given.iter().find(|(_, _, read)| zoned(read)) {
                texts.push(self.text(read, None));
            }
        }
        for (_, line, read) in kept {
            let here = |error| Fault::new(error, *line);
            let mut own = None;
            if !read.cancelled {
                own = Some(self.lines(*line, read)?);
            }
            // What is left compares the values and limits the text. An override
            // without its master has the same faults there. The zones that the
            // text names are known by now.
            let mut text = self.text(read, own.as_ref());
            let own = own.unwrap_or_default();
            self.alone(&text, read, &own).map_err(here)?;
            if dead && !read.cancelled {
                text = self.text(read, None);
                self.alone(&text, read, &own).map_err(here)?;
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
        let mut revision = (0, Stamp::Missing);
        if let Some(sequence) = &read.sequence {
            revision.0 = *sequence.value()?;
            sequence.once()?;
        }
        if read.differs.is_some() {
            revision.0 = UNKNOWN;
        }
        if let Some(stamp) = &read.stamp {
            revision.1 = *stamp.value()?;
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
        let series = self.alone(&text, read, &Own::default())?;
        let keys = series.unmatched(1)?;
        match keys.first() {
            Some(&key) => Ok(key),
            // Not reached: a series without a plan returns every key.
            None => format!("{}Z", date.reading).parse(),
        }
    }
    /// A series of one override without the master. The first zone that its text
    /// names stands for that of the series.
    fn alone(&mut self, text: &str, read: &Override, own: &Own) -> Result<Series, Error> {
        self.count(text.len());
        let zoned =
            |date: Option<&Date>| date.is_some_and(|date| matches!(date.basis, Basis::Zoned(_)));
        let other = if matches!(read.basis(), Some(Basis::Zoned(_))) {
            None
        } else if zoned(first(&read.start)) {
            own.start.clone()
        } else {
            own.end.clone()
        };
        let zone = other.or_else(|| self.zone.clone());
        let mut series = Series::without_master(zone, self.policy);
        // The text can name that of the series after another one.
        for zone in [&self.zone, &own.start, &own.end].into_iter().flatten() {
            series = series.with_zone(zone.clone());
        }
        series.with_override(text).build()
    }
    /// Step 5 there, for one override that counts: the faults of its lines, and
    /// the zones of its dates.
    fn lines(&mut self, line: usize, read: &Override) -> Result<Own, Fault> {
        let mut own = Own::default();
        if let Some(start) = &read.start {
            let range = first(&read.key).is_some_and(|(range, _)| matches!(range, Range::Future));
            own.start = self.place(&start.value()?.basis, line, range)?;
            start.once()?;
        }
        if let Some(end) = &read.end {
            own.end = self.place(&end.value()?.basis, line, false)?;
            end.once()?;
        }
        if let Some(duration) = &read.duration {
            duration.value()?;
            duration.once()?;
        }
        Ok(own)
    }

    // ---- lines for a constructor ----

    /// With the zones of its dates, or cancelled.
    fn text(&self, read: &Override, live: Option<&Own>) -> String {
        let mut text = String::new();
        self.key(read, &mut text);
        let Some(own) = live else {
            text.push_str("STATUS:CANCELLED\n");
            return text;
        };
        if let Some(start) = first(&read.start) {
            self.date("DTSTART", start, own.start.as_ref(), &mut text);
        }
        if let Some(end) = first(&read.end) {
            self.date("DTEND", end, own.end.as_ref(), &mut text);
        }
        if let Some((length, timed)) = first(&read.duration) {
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
        if let Some((range, Ok(date))) = first(&read.key) {
            let name = match range {
                Range::Future => "RECURRENCE-ID;RANGE=THISANDFUTURE",
                _ => "RECURRENCE-ID",
            };
            self.date(name, date, None, text);
        }
    }
    /// `name` holds the other parameters. `own` is its zone, if that is not the one
    /// of the series.
    fn date(&self, name: &str, date: &Date, own: Option<&Zone>, text: &mut String) {
        text.push_str(name);
        if let (Basis::Zoned(_), Some(zone)) = (&date.basis, own.or(self.zone.as_ref())) {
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
    /// SEQUENCE, 0 if it is missing, and DTSTAMP.
    revision: (u32, Stamp),
}

/// Several SEQUENCE lines that differ: more than any number.
const UNKNOWN: u32 = u32::MAX;

/// A DTSTAMP.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Stamp {
    Missing,
    At(Instant),
    Empty,
}

/// The zones of DTSTART and DTEND of an override, if they are not that of the series.
#[derive(Default)]
struct Own {
    start: Option<Zone>,
    end: Option<Zone>,
}

/// Step 4 there: a SEQUENCE that is not known and has to decide between overrides of
/// one key, and after all of those a DTSTAMP. Of several the first in the stream
/// counts. `order` has the places in `given`, sorted by what is known.
fn undecided(order: &[(Known, usize)], given: &[(Known, usize, Override)]) -> Result<(), Fault> {
    let mut sequence: Option<usize> = None;
    let mut stamp: Option<usize> = None;
    let first = |found: &mut Option<usize>, place: usize| {
        *found = Some(found.map_or(place, |found| found.min(place)));
    };
    for same in order.chunk_by(|(a, _), (b, _)| a.key == b.key) {
        let Some((last, _)) = same.last().filter(|_| same.len() > 1) else {
            continue;
        };
        let highest = |known: &Known| known.revision.0 == last.revision.0;
        let mut several = same.iter().rev().take_while(|(known, _)| highest(known));
        let several = several.nth(1).is_some();
        for (known, place) in same {
            if known.revision.0 == UNKNOWN {
                first(&mut sequence, *place);
            } else if several && highest(known) && known.revision.1 == Stamp::Empty {
                first(&mut stamp, *place);
            }
        }
    }
    let read = |place: Option<usize>| Some(&given.get(place?)?.2);
    if let Some(line) = read(sequence).and_then(|read| read.differs) {
        return Err(Fault::new(REPEATED, line));
    }
    if let Some(stamp) = read(stamp).and_then(|read| read.stamp.as_ref()) {
        let error = Error::Unsupported(Reason::ExpectedUtc);
        return Err(Fault::new(error, stamp.line));
    }
    Ok(())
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
    /// The first SEQUENCE line with another value than the one before.
    differs: Option<usize>,
    stamp: Option<Slot<Stamp>>,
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

/// The first value of a property, if it has no fault.
fn first<T>(slot: &Option<Slot<T>>) -> Option<&T> {
    slot.as_ref()?.first.as_ref().ok()
}

impl Override {
    /// That of the key.
    fn basis(&self) -> Option<&Basis> {
        let (_, date) = first(&self.key)?;
        date.as_ref().ok().map(|date| &date.basis)
    }
    /// One more SEQUENCE line. Several with one value are one.
    fn revise(&mut self, kind: Kind, cut: &mut Cut<'_, '_>) {
        let mut line = None;
        add(&mut line, kind, cut, sequence);
        match (&mut self.sequence, line) {
            (Some(slot), Some(line)) => match (&slot.first, line.first) {
                (_, Err(error)) => {
                    let fault = Fault::new(error, line.line);
                    slot.second.get_or_insert(fault);
                }
                (Ok(before), Ok(number)) if *before != number => {
                    self.differs.get_or_insert(line.line);
                }
                _ => {}
            },
            (slot, line) => *slot = line,
        }
    }
    fn property(&mut self, kind: Kind, cut: &mut Cut<'_, '_>) {
        match cut.name.key {
            RECURRENCE_ID => add(&mut self.key, kind, cut, key),
            DTSTART => add(&mut self.start, kind, cut, date),
            DTEND | DUE => add(&mut self.end, kind, cut, date),
            DURATION => add(&mut self.duration, kind, cut, duration),
            SEQUENCE => self.revise(kind, cut),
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
    // No other part of the grammar has the letter. At the end no time follows it.
    let timed = value.contains(['T', 't']) && !value.ends_with(['T', 't']);
    Ok((value.parse()?, timed))
}
fn stamp(cut: &mut Cut<'_, '_>) -> Result<Stamp, Error> {
    let value = cut.value(&Reads {
        types: &["DATE-TIME"],
        ..Reads::NONE
    })?;
    cut.scan.reread(value.len());
    if value.is_empty() {
        return Ok(Stamp::Empty);
    }
    value.parse().map(Stamp::At)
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
