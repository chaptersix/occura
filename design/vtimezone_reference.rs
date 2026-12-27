//! Independent reference model of the zones that a calendar file defines.
//!
//! Written from "Zones from a VTIMEZONE" in `docs/icalendar.md` and the sections of
//! `docs/rfc5545.md` that it names. It is simple rather than fast and never calls
//! Occura. Content lines, nesting, parameters, the reading of a rule and the rows of a
//! file come from `ical_reference.rs`.
//!
//! `File::read` gives the rows of a stream, `File::definition` the zone of a name in an
//! object, and `File::compile` a series in one of the three modes. A definition is read
//! line by line into a list of faults with their places, of which the first counts. Its
//! onsets are a plain list.
//!
//! The labels of a rule are found period by period from "Development branch
//! interpretations", in the numbers of the table of periods. They are not those of
//! `enumeration.rs`: that enumeration builds a whole period at once, which here can have
//! 31 million labels. The tests compare the two.

#[allow(dead_code)]
#[path = "ical_reference.rs"]
pub mod ical_reference;

use ical_reference::enumeration::Frequency::{self, *};
use ical_reference::*;
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};

/// "Limits of a definition".
pub const MOST_OBSERVANCES: usize = 1_024;
pub const MOST_PERIODS: i128 = 1_000_000;
pub const MOST_PERIOD_DAYS: i128 = 16_000_000;
pub const MOST_ONSETS: usize = 65_536;
/// "172,800 seconds, 48 hours".
pub const LEAST_SPACING: i64 = 172_800;

const OFFSET: Fault = Fault::Invalid(Some("IcalOffset"));
const ONSET: Fault = Fault::Invalid(Some("IcalOnset"));
const OBSERVANCE: Fault = Fault::Invalid(Some("IcalObservance"));
const CONFLICT: Fault = Fault::Invalid(Some("IcalConflict"));
const NAMED_TWICE: Fault = Fault::Invalid(Some("Tzid"));
const SPACING: Fault = Fault::Unsupported(Some("TransitionSpacing"));

/// "When a definition is used".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    ResolverOnly,
    UnknownNames,
    Always,
}

// ---------------------------------------------------------------- the file

pub struct File {
    lines: Vec<Line>,
    nodes: Vec<Node>,
    pub rows: Vec<Row>,
}

impl File {
    pub fn read(stream: &[u8]) -> Result<File, Error> {
        let rows = read_stream(stream)?;
        let lines = unfold(stream);
        let (nodes, _) = nest(&lines);
        Ok(File { lines, nodes, rows })
    }

    fn number(&self, node: usize) -> usize {
        self.lines[self.nodes[node].begin].number
    }

    /// The components of these names directly in a component, in their order.
    fn inside(&self, parent: usize, names: &[&str]) -> Vec<usize> {
        let wanted = |&id: &usize| {
            let node = &self.nodes[id];
            node.parent == Some(parent) && names.contains(&node.name.as_str())
        };
        (0..self.nodes.len()).filter(wanted).collect()
    }

    /// The object that holds the component with this BEGIN line.
    fn object(&self, line: usize) -> usize {
        let mut nodes = (0..self.nodes.len()).filter(|&id| self.number(id) == line);
        let node = nodes.next().expect("a component begins there");
        self.nodes[node].parent.expect("a component of an object")
    }

    fn properties(&self, node: usize) -> Vec<(usize, Property)> {
        let direct = &self.nodes[node].direct;
        let properties = properties(&self.lines, direct);
        direct.iter().copied().zip(properties).collect()
    }

    /// "The name of a definition".
    fn name(&self, node: usize) -> Option<String> {
        let mut named = self.properties(node);
        named.retain(|(_, p)| p.line.well_formed() && p.name == "TZID");
        let [(_, only)] = &named[..] else {
            return None;
        };
        only.controlled().ok()?;
        let value = cut_as(&only.line, &["TEXT"]).ok()?.value;
        (!value.is_empty()).then(|| unescape_text(&value))
    }

    /// The zone of a name in the object of a row, or None if nothing defines it.
    pub fn definition(&self, row: &Row, name: &str) -> Option<Result<Defined, Error>> {
        let mut named = self.inside(self.object(row.line), &["VTIMEZONE"]);
        named.retain(|&node| self.name(node).as_deref() == Some(name));
        let first = *named.first()?;
        let read = || {
            let observances = self.observances(first)?;
            for &later in &named[1..] {
                if self.observances(later)? != observances {
                    return Err(CONFLICT.at(self.number(later)));
                }
            }
            define(name, &observances).map_err(|fault| fault.at(self.number(first)))
        };
        Some(read())
    }

    /// The series of a row, or its first fault. The fault of a definition names a line of
    /// the definition.
    pub fn compile(&self, row: &Row, mode: Mode, context: Context) -> Result<Series, Error> {
        self.compile_and_tell(row, mode, context, &|_| {})
    }

    /// The same. `taken` is told each name whose definition the row asks for.
    pub fn compile_and_tell(
        &self,
        row: &Row,
        mode: Mode,
        context: Context,
        taken: &dyn Fn(&str),
    ) -> Result<Series, Error> {
        let failed = Cell::new(None);
        let defined = |name: &str| {
            let zone = self.definition(row, name)?;
            taken(name);
            Some(zone.map(|defined| (defined.zone, true)).map_err(|error| {
                failed.set(Some(error));
                error.fault
            }))
        };
        // The version of each zone so far, by the zone's own name.
        let versions = RefCell::new(BTreeMap::new());
        let zones = |name: &str| {
            let resolved = || (context.zones)(name).map(|zone| (zone, false));
            let (zone, of_file) = match mode {
                Mode::ResolverOnly => resolved(),
                Mode::UnknownNames => match resolved() {
                    Err(Fault::MissingZone) => defined(name).unwrap_or(Err(Fault::MissingZone)),
                    answer => answer,
                },
                Mode::Always => defined(name).unwrap_or_else(resolved),
            }?;
            // "Two TZIDs of one row whose zones have the same own name but different
            // versions". The version of a definition is never that of a resolver's zone.
            // Two zones of a resolver have one version here if their offsets are equal.
            let version = (of_file, zone.offset(FIRST), zone.changes());
            let mut versions = versions.borrow_mut();
            let first = versions.entry(zone.name.clone());
            match *first.or_insert_with(|| version.clone()) == version {
                true => Ok(zone),
                false => Err(NAMED_TWICE),
            }
        };
        let zones: Zones = &zones;
        let series = row.compile(Context { zones, ..context });
        match failed.get() {
            // The first fault ends the compiling, so it is the one of the row.
            Some(error) => {
                assert!(series.is_err());
                Err(error)
            }
            None => series,
        }
    }
}

// ---------------------------------------------------------------- reading

/// An observance as it is read.
#[derive(Debug, PartialEq)]
pub struct Observance {
    /// Clock readings, in seconds as if they were UTC.
    pub start: i64,
    pub dates: BTreeSet<i64>,
    pub from: i64,
    pub to: i64,
    pub rule: Option<Pattern>,
}

/// An RRULE as it is compared: a list is a set, and a missing one is empty.
#[derive(Debug, PartialEq)]
pub struct Pattern {
    pub freq: Frequency,
    pub interval: i64,
    /// From 0 for Monday.
    pub wkst: i64,
    pub count: Option<usize>,
    pub until: Option<i64>,
    pub months: BTreeSet<i64>,
    pub weeks: BTreeSet<i64>,
    pub year_days: BTreeSet<i64>,
    pub month_days: BTreeSet<i64>,
    /// The number, or 0 for none, and the day.
    pub weekdays: BTreeSet<(i64, i64)>,
    pub hours: BTreeSet<i64>,
    pub minutes: BTreeSet<i64>,
    pub seconds: BTreeSet<i64>,
    pub positions: BTreeSet<i64>,
}

impl Pattern {
    pub fn new(recur: Recur) -> Pattern {
        fn set<T: Copy + Into<i64>>(list: &[T]) -> BTreeSet<i64> {
            list.iter().map(|&item| item.into()).collect()
        }
        let Recur {
            rule, count, until, ..
        } = recur;
        let weekdays = rule.weekdays.iter().map(|&(n, day)| (n.into(), day.into()));
        Pattern {
            freq: rule.freq,
            interval: rule.interval.into(),
            wkst: rule.wkst.into(),
            count,
            until: until.map(|until| until.label),
            months: set(&rule.months),
            weeks: set(&rule.weeks),
            year_days: set(&rule.year_days),
            month_days: set(&rule.month_days),
            weekdays: weekdays.collect(),
            hours: set(&rule.hours),
            minutes: set(&rule.minutes),
            seconds: set(&rule.seconds),
            positions: set(&rule.positions),
        }
    }
}

/// The value of a line of an observance.
enum Value {
    Start(i64),
    From(i64),
    To(i64),
    Rule(Box<Pattern>),
    Dates(Vec<i64>),
    Skipped,
}

/// "An offset is", in seconds.
fn offset(text: &str) -> Result<i64, Fault> {
    let (sign, digits) = match text.as_bytes() {
        [b'+', digits @ ..] => (1, digits),
        [b'-', digits @ ..] => (-1, digits),
        _ => return Err(OFFSET),
    };
    if !matches!(digits.len(), 4 | 6) || !digits.iter().all(u8::is_ascii_digit) {
        return Err(OFFSET);
    }
    let pair = |at: usize| match digits.get(at..at + 2) {
        Some(pair) => i64::from(pair[0] - b'0') * 10 + i64::from(pair[1] - b'0'),
        None => 0,
    };
    let (hours, minutes, seconds) = (pair(0), pair(2), pair(4));
    let size = hours * 3_600 + minutes * 60 + seconds;
    if hours > 23 || minutes > 59 || seconds > 59 || sign < 0 && size == 0 {
        return Err(OFFSET);
    }
    Ok(sign * size)
}

/// "DTSTART and RDATE", one value.
fn reading(text: &str) -> Result<i64, Fault> {
    match text.ends_with(['Z', 'z']) {
        true => Err(ONSET),
        false => when(text, None, false).map(|when| when.label),
    }
}

/// The faults of one line of an observance, in their order, and its value.
fn value(property: &Property) -> Result<Value, Fault> {
    property.unreadable()?;
    let name = property.name.as_str();
    let kind = match name {
        "DTSTART" | "RDATE" => "DATE-TIME",
        "TZOFFSETFROM" | "TZOFFSETTO" => "UTC-OFFSET",
        "RRULE" => "RECUR",
        "EXDATE" | "EXRULE" => return Err(FORBIDDEN),
        _ => return Ok(Value::Skipped),
    };
    property.controlled()?;
    match name {
        "RRULE" if property.again => return Err(Fault::Unsupported(Some("MultipleRules"))),
        "RDATE" | "RRULE" => {}
        _ => property.repeated()?,
    }
    let cut = cut_as(&property.line, &[kind])?;
    if cut.tzid.is_some() {
        return Err(ONSET);
    }
    let text = cut.value.as_str();
    Ok(match name {
        "DTSTART" => Value::Start(reading(text)?),
        "RDATE" => Value::Dates(text.split(',').map(reading).collect::<Result<_, _>>()?),
        "TZOFFSETFROM" => Value::From(offset(text)?),
        "TZOFFSETTO" => Value::To(offset(text)?),
        _ => {
            let recur = rule(text, false)?;
            if recur.until.as_ref().is_some_and(|u| u.basis != Basis::Utc) {
                return Err(Fault::Invalid(Some("UntilType")));
            }
            Value::Rule(Box::new(Pattern::new(recur)))
        }
    })
}

impl File {
    /// "Reading a definition": its observances in their order, or its first fault.
    fn observances(&self, definition: usize) -> Result<Vec<Observance>, Error> {
        // By the place where each is found.
        let mut faults: BTreeMap<usize, Error> = BTreeMap::new();
        for (place, property) in self.properties(definition) {
            // The TZID has no other fault, or this would not be the definition of a name.
            if let Err(fault) = property.unreadable() {
                faults.insert(place, property.at(fault));
            }
        }
        let nodes = self.inside(definition, &["STANDARD", "DAYLIGHT"]);
        if let Some(&beyond) = nodes.get(MOST_OBSERVANCES) {
            let error = Fault::InputLimit.at(self.number(beyond));
            faults.insert(self.nodes[beyond].begin, error);
        }
        if nodes.is_empty() {
            let error = OBSERVANCE.at(self.number(definition));
            faults.insert(self.nodes[definition].end, error);
        }
        let mut out = Vec::new();
        for node in nodes {
            let (mut start, mut from, mut to, mut rule) = (None, None, None, None);
            let mut dates = BTreeSet::new();
            for (place, property) in self.properties(node) {
                match value(&property) {
                    Ok(Value::Start(label)) => start = Some(label),
                    Ok(Value::From(seconds)) => from = Some(seconds),
                    Ok(Value::To(seconds)) => to = Some(seconds),
                    Ok(Value::Rule(pattern)) => rule = Some(*pattern),
                    Ok(Value::Dates(labels)) => dates.extend(labels),
                    Ok(Value::Skipped) => {}
                    Err(fault) => {
                        faults.insert(place, property.at(fault));
                    }
                }
            }
            // A line that is there and faulty has its fault before the END.
            let missing = match (start, from, to) {
                (None, ..) => Fault::Invalid(Some("MissingStart")),
                (Some(start), Some(from), Some(to)) => {
                    out.push(Observance {
                        start,
                        dates,
                        from,
                        to,
                        rule,
                    });
                    continue;
                }
                _ => OFFSET,
            };
            faults.insert(self.nodes[node].end, missing.at(self.number(node)));
        }
        match faults.into_values().next() {
            Some(first) => Err(first),
            None => Ok(out),
        }
    }
}

// ---------------------------------------------------------------- days

/// A day, "counted from 0001-01-01 as day 0, a Monday".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Day {
    pub number: i64,
    pub year: i64,
    pub month: i64,
    pub day: i64,
}

/// The number of January 1.
fn january(year: i64) -> i64 {
    let before = year - 1;
    let leaps = before.div_euclid(4) - before.div_euclid(100) + before.div_euclid(400);
    365 * before + leaps
}

fn length_of_month(year: i64, month: i64) -> i64 {
    match month {
        2 => 28 + january(year + 1) - january(year) - 365,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

impl Day {
    pub fn new(number: i64) -> Day {
        // 146,097 days have 400 years, so this is the year or one beside it.
        let mut year = (number * 400).div_euclid(146_097) - 1;
        while january(year + 1) <= number {
            year += 1;
        }
        let (mut month, mut day) = (1, number - january(year) + 1);
        while day > length_of_month(year, month) {
            day -= length_of_month(year, month);
            month += 1;
        }
        Day {
            number,
            year,
            month,
            day,
        }
    }

    fn month(year: i64, month: i64) -> impl Iterator<Item = Day> {
        let before: i64 = (1..month).map(|m| length_of_month(year, m)).sum();
        let first = january(year) + before;
        (1..=length_of_month(year, month)).map(move |day| Day {
            number: first + day - 1,
            year,
            month,
            day,
        })
    }
}

/// The places of one of `size` things from the front and from the back.
fn ranks(place: i64, size: i64) -> [i64; 2] {
    [place, place - size - 1]
}

fn admits(selector: &BTreeSet<i64>, places: [i64; 2]) -> bool {
    selector.is_empty() || places.iter().any(|place| selector.contains(place))
}

// ---------------------------------------------------------------- the labels of a rule

/// A clock reading as a day and the seconds after it began.
fn split(label: i64) -> (i64, i64) {
    let since = label - FIRST;
    (since.div_euclid(DAY), since.rem_euclid(DAY))
}

impl Pattern {
    /// p of the table of periods.
    pub fn period(&self, label: i64) -> i64 {
        let (d, s) = split(label);
        let day = Day::new(d);
        match self.freq {
            Yearly => day.year,
            Monthly => 12 * day.year + day.month,
            Weekly => (d - self.wkst).div_euclid(7),
            Daily => d,
            Hourly => (DAY * d + s).div_euclid(3_600),
            Minutely => (DAY * d + s).div_euclid(60),
            Secondly => DAY * d + s,
        }
    }

    /// The days of a period, in their order. Months that BYMONTH leaves out are not
    /// visited, and neither are days before `from`.
    fn days(&self, period: i64, from: i64) -> Vec<Day> {
        let numbers = |first: i64, size: i64| (first..first + size).map(Day::new).collect();
        let month = |year: i64, month: i64| Day::month(year, month);
        let mut days: Vec<Day> = match self.freq {
            Yearly => {
                let months = (1..=12).filter(|&m| admits(&self.months, [m, m]));
                months.flat_map(|m| month(period, m)).collect()
            }
            Monthly => {
                month((period - 1).div_euclid(12), (period - 1).rem_euclid(12) + 1).collect()
            }
            Weekly => numbers(7 * period + self.wkst, 7),
            Daily => numbers(period, 1),
            Hourly => numbers(period.div_euclid(24), 1),
            Minutely => numbers(period.div_euclid(1_440), 1),
            Secondly => numbers(period.div_euclid(DAY), 1),
        };
        days.retain(|day| day.number >= from);
        days
    }

    /// Whether the parts for days, and what the start gives in their place, admit a day.
    fn admits(&self, start: Day, day: Day) -> bool {
        let Day {
            number,
            year,
            month,
            day: of_month,
        } = day;
        let weekday = number.rem_euclid(7);
        let in_month = ranks(of_month, length_of_month(year, month));
        let year_length = january(year + 1) - january(year);
        let in_year = ranks(number - january(year) + 1, year_length);
        if !admits(&self.months, [month, month])
            || !admits(&self.month_days, in_month)
            || !admits(&self.year_days, in_year)
        {
            return false;
        }
        if !self.weeks.is_empty() {
            // "Week one contains January 4", so a week has the year of its fourth day.
            let fourth = number - (number - self.wkst).rem_euclid(7) + 3;
            let year = Day::new(fourth).year;
            let forward = (fourth - january(year)) / 7 + 1;
            let back = -((january(year + 1) - 1 - fourth) / 7 + 1);
            if !admits(&self.weeks, [forward, back]) {
                return false;
            }
        }
        if !self.weekdays.is_empty() {
            // "With BYMONTH use the ordinal within each selected month. Otherwise use the
            // year."
            let [front, back] = match self.freq {
                Yearly if self.months.is_empty() => in_year,
                _ => in_month,
            };
            let number = [0, (front - 1) / 7 + 1, (back + 1) / 7 - 1];
            return number
                .iter()
                .any(|&n| self.weekdays.contains(&(n, weekday)));
        }
        // "Defaults are applied only when a more specific selector has not already selected
        // the corresponding date."
        let chosen = !self.month_days.is_empty() || !self.year_days.is_empty();
        let same_weekday = weekday == start.number.rem_euclid(7);
        match self.freq {
            Weekly => same_weekday,
            Yearly if !self.weeks.is_empty() => chosen || same_weekday,
            Yearly if self.months.is_empty() => {
                chosen || (month, of_month) == (start.month, start.day)
            }
            Yearly | Monthly => chosen || of_month == start.day,
            _ => true,
        }
    }

    /// The hours, minutes and seconds of the labels of a period.
    fn clocks(&self, period: i64, start: i64) -> [Vec<i64>; 3] {
        // For each field its BY part, its value in the start, and its value in the period
        // if the period is not longer than the field.
        let (_, s) = split(start);
        let (hour, minute, second) = match self.freq {
            Hourly => (Some(period.rem_euclid(24)), None, None),
            Minutely => {
                let minute = period.rem_euclid(1_440);
                (Some(minute / 60), Some(minute % 60), None)
            }
            Secondly => {
                let s = period.rem_euclid(DAY);
                (Some(s / 3_600), Some(s / 60 % 60), Some(s % 60))
            }
            _ => (None, None, None),
        };
        let field = |part: &BTreeSet<i64>, given: i64, own: Option<i64>| match own {
            Some(own) if admits(part, [own, own]) => vec![own],
            Some(_) => vec![],
            None if part.is_empty() => vec![given],
            None => part.iter().copied().collect(),
        };
        [
            field(&self.hours, s / 3_600, hour),
            field(&self.minutes, s / 60 % 60, minute),
            field(&self.seconds, s % 60, second),
        ]
    }

    /// The labels of one period in their order, up to the first that `take` refuses.
    /// Without BYSETPOS no day before the start is visited.
    fn visit(&self, period: i64, start: i64, take: &mut dyn FnMut(i64) -> bool) -> bool {
        let first = Day::new(split(start).0);
        let from = match self.positions.is_empty() {
            true => first.number,
            false => i64::MIN,
        };
        let [hours, minutes, seconds] = self.clocks(period, start);
        for day in self.days(period, from) {
            if !self.admits(first, day) {
                continue;
            }
            for h in &hours {
                for m in &minutes {
                    for s in &seconds {
                        let label = FIRST + day.number * DAY + h * 3_600 + m * 60 + s;
                        if !take(label) {
                            return false;
                        }
                    }
                }
            }
        }
        true
    }

    /// *rule(o)* through `last`, or its first `most` labels.
    pub fn labels(&self, start: i64, last: i64, most: usize) -> Vec<i64> {
        let mut out = Vec::new();
        let most = self.count.unwrap_or(usize::MAX).min(most);
        let mut period = self.period(start);
        // Not before the start, not after the last one, and no more than wanted.
        let mut add = |label: i64| {
            if (start..=last).contains(&label) {
                out.push(label);
            }
            label <= last && out.len() < most
        };
        while start <= last && period <= self.period(last) {
            let more = match self.positions.is_empty() {
                true => self.visit(period, start, &mut add),
                false => {
                    let mut all = Vec::new();
                    self.visit(period, start, &mut |label| {
                        // "Days outside years 1 to 9999 take no position in a BYSETPOS".
                        if (FIRST..=LAST).contains(&label) {
                            all.push(label);
                        }
                        true
                    });
                    let size = all.len() as i64;
                    let chosen = |place: i64| admits(&self.positions, ranks(place, size));
                    let all = (1..).zip(all).filter(|(place, _)| chosen(*place));
                    all.map(|(_, label)| label).all(&mut add)
                }
            };
            if !more {
                break;
            }
            period += self.interval;
        }
        out
    }

    // ------------------------------------------------------------ periods

    /// *weight(o)*.
    pub fn weight(&self) -> i64 {
        let n = |part: &BTreeSet<i64>| part.len().max(1) as i64;
        if self.positions.is_empty() {
            return 1;
        }
        let days = match self.freq {
            Yearly if self.months.is_empty() => 366,
            Yearly => 31 * n(&self.months),
            Monthly => 31,
            Weekly => 7,
            _ => 1,
        };
        days * n(&self.hours) * n(&self.minutes) * n(&self.seconds)
    }
}

impl Observance {
    /// *end(o)*.
    fn end(&self) -> i64 {
        let until = self.rule.as_ref().and_then(|rule| rule.until);
        until.map_or(LAST, |until| LAST.min(until + self.from))
    }

    /// *periods(o)*, and 0 without an RRULE.
    pub fn periods(&self) -> i64 {
        match &self.rule {
            Some(rule) if self.end() >= self.start => {
                (rule.period(self.end()) - rule.period(self.start)) / rule.interval + 1
            }
            _ => 0,
        }
    }

    /// Its part of the weighted periods of a definition.
    pub fn weighted(&self) -> i128 {
        i128::from(self.periods()) * i128::from(self.rule.as_ref().map_or(0, Pattern::weight))
    }

    /// *searched(o)*, its part of the days of the periods of a definition.
    pub fn searched(&self) -> i128 {
        let days = self.rule.as_ref().map_or(0, |rule| match rule.freq {
            Yearly => 366,
            Monthly => 31,
            Weekly => 7,
            _ => 1,
        });
        i128::from(self.periods()) * days
    }

    /// *onsets(o)*, or more than `MOST_ONSETS` of them if there are more.
    pub fn onsets(&self) -> BTreeSet<i64> {
        let labels = match &self.rule {
            None => vec![self.start],
            // "l − from(o) ≤ UNTIL" and "l − from(o) ≤ last".
            Some(rule) => {
                let last = self.end().min(LAST + self.from);
                rule.labels(self.start, last, MOST_ONSETS + 1)
            }
        };
        let labels = labels.iter().chain(&self.dates);
        let onsets = labels.map(|label| label - self.from);
        onsets.filter(|&onset| onset <= LAST).collect()
    }
}

// ---------------------------------------------------------------- the zone

/// "The zone is a table".
#[derive(Clone, Debug)]
pub struct Defined {
    pub zone: Zone,
    /// The offset at *first*.
    pub initial: i64,
    /// Each change after *first*, with the offset from it on.
    pub changes: Vec<(i64, i64)>,
    pub version: String,
}

/// "The faults of the zone", in their order, and the zone.
fn define(name: &str, observances: &[Observance]) -> Result<Defined, Fault> {
    if observances.iter().map(Observance::weighted).sum::<i128>() > MOST_PERIODS {
        return Err(Fault::InputLimit);
    }
    if observances.iter().map(Observance::searched).sum::<i128>() > MOST_PERIOD_DAYS {
        return Err(Fault::InputLimit);
    }
    let onsets: Vec<BTreeSet<i64>> = observances.iter().map(Observance::onsets).collect();
    if onsets.iter().map(BTreeSet::len).sum::<usize>() > MOST_ONSETS {
        return Err(Fault::InputLimit);
    }
    // Every onset with its observance. Of those at one instant the first in the file is
    // the first here.
    let mut all: Vec<(i64, &Observance)> = Vec::new();
    for (observance, onsets) in observances.iter().zip(onsets) {
        all.extend(onsets.into_iter().map(|onset| (onset, observance)));
    }
    all.sort_by_key(|(onset, _)| *onset);
    let (_, earliest) = all.first().ok_or(OBSERVANCE)?;
    let apart = |pair: &[(i64, &Observance)]| pair[0].0 != pair[1].0;
    if !all.windows(2).all(|p| apart(p) || p[0].1.to == p[1].1.to) {
        return Err(CONFLICT);
    }

    let mut initial = earliest.from;
    let mut changes: Vec<(i64, i64)> = Vec::new();
    for (onset, observance) in &all {
        if *onset <= FIRST {
            initial = observance.to;
        } else if changes.last().map_or(initial, |change| change.1) != observance.to {
            changes.push((*onset, observance.to));
        }
    }
    if changes.windows(2).any(|p| p[1].0 - p[0].0 < LEAST_SPACING) {
        return Err(SPACING);
    }
    Ok(Defined {
        zone: Zone::table(name, initial, &changes),
        version: version(initial, &changes),
        initial,
        changes,
    })
}

/// The version of a zone with these offsets.
pub fn version(initial: i64, changes: &[(i64, i64)]) -> String {
    let mut text = initial.to_string();
    for (at, offset) in changes {
        text += &format!(";{at},{offset}");
    }
    let hash = text.bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, octet| {
        (hash ^ u64::from(octet)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("vtimezone-{hash:016x}")
}
