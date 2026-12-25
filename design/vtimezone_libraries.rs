//! How ical-rs, ical4j, ical.js and libical turn a VTIMEZONE into offsets, for the
//! comparison in `vtimezone_recorded.rs`.
//!
//! The base is the definition of `docs/icalendar.md`. A [`Habit`] is one thing that a
//! library does in another way, found in the source of the recorded version and named
//! beside it. [`Definition::answer`] gives the offsets that a library with some of its
//! habits has, as its recorder writes them. So a difference between a recorded line and
//! the zone of the definition has a reason only if the answer with the habits is the
//! recorded one to the second. With no habit the answer is the zone of the model, which
//! the test checks.
//!
//! The labels of a rule come from the model. This file never calls Occura.
use crate::sides::instant;
use crate::sides::vtimezone_reference::ical_reference::enumeration::Frequency;
use crate::sides::vtimezone_reference::{ical_reference as ical, Pattern};

/// The offset at the start of each range, and every later change in it.
pub type Offsets = Vec<InRange>;
/// The offset at the start of a range, and the changes after it.
type InRange = (i64, Vec<(i64, i64)>);

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Library {
    IcalRs,
    Ical4j,
    IcalJs,
    Libical,
}

/// What a library does in another way than `docs/icalendar.md`. The choice that a habit
/// departs from is named by its number under "Choices".
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Habit {
    /// The DTSTART of an observance with an RRULE is an onset although the rule doesn't
    /// generate it (52). ical-rs `IcalRecurSet::walk`, ical4j `buildWallOffsetTransitions`,
    /// libical `icaltimezone_expand_vtimezone`.
    StartCounts,
    /// An UNTIL in UTC is compared with the labels as though it were one of them. ical-rs
    /// `rule_of`, which converts it to a floating time.
    UntilAsReading,
    /// The onsets of the zone data under the same name count before the first DTSTART
    /// and, if the definition ends and the offsets then agree, after its end. ical-rs
    /// `tzdb::completed`.
    DatabaseAround,
    /// Onsets are in the order of their labels and not of their instants. ical-rs
    /// `IcalTz::transitions`.
    ReadingOrder,
    /// An RDATE before the DTSTART is no onset. ical4j `buildWallOffsetTransitions`.
    EarlyDatesDropped,
    /// Nothing written after the recording date is an onset, unless its observance starts
    /// later. From the last onset on, the yearly rules in force on that date go on
    /// without an end, whatever their COUNT or UNTIL is. ical4j `ZoneRulesBuilder.build`.
    YearlyFromNow,
    /// An instant is looked up with its reading in UTC as though it were a reading of the
    /// zone, in a gap or an overlap mostly with the later offset. ical.js
    /// `Timezone.convert_time` and `utcOffset`.
    InstantAsReading,
    /// The offset before the first onset is 0 (51). ical.js `utcOffset`.
    ZeroBefore,
    /// The DTSTART of an observance with an RDATE and no RRULE is no onset. ical.js
    /// `_expandComponent`.
    StartDropped,
    /// Only the first value of an RDATE line counts. ical.js `_expandComponent`.
    FirstDateOnly,
    /// An offset loses its seconds. ical.js `UtcOffset.fromString`.
    SecondsLost,
    /// An offset below −12:00 or above +14:00 moves by 27 hours. ical.js
    /// `UtcOffset._normalize`.
    OffsetsWrapped,
    /// A yearly rule with a day that its month doesn't have gives a day of the next month.
    /// ical.js `RecurIterator.expand_year_days`.
    MissingDayRolled,
    /// A BYSETPOS of a rule by the week or anything shorter doesn't count. ical.js
    /// `RecurIterator`, which reads it by the month and by the year.
    PositionUnread,
    /// A yearly rule with more than 28 times on a day gives nothing. ical.js
    /// `RecurIterator.next`, which stops after 28 steps inside a day.
    TimesGivenUp,
    /// The search for the first label from the start ends after 100,000 labels before it
    /// and returns the one it has reached. libical `icalrecur_iterator_next`.
    SearchGivenUp,
    /// A date and time with a small `t` or `z` is an error, and its property doesn't
    /// count. libical `icaltime_from_string`.
    LowercaseUnread,
    /// Of two definitions of a name the last counts. libical `icalcomponent_get_timezone`.
    LastDefinition,
    /// Of two onsets at one instant the first in the file counts. libical `qsort_gen`,
    /// which keeps no order of equal elements.
    FirstOfATie,
}
use Habit::*;

impl Library {
    pub fn habits(self) -> &'static [Habit] {
        match self {
            Library::IcalRs => &[StartCounts, DatabaseAround, UntilAsReading, ReadingOrder],
            Library::Ical4j => &[StartCounts, YearlyFromNow, EarlyDatesDropped],
            Library::IcalJs => &[
                InstantAsReading,
                ZeroBefore,
                StartDropped,
                SecondsLost,
                FirstDateOnly,
                OffsetsWrapped,
                MissingDayRolled,
                PositionUnread,
                TimesGivenUp,
            ],
            Library::Libical => &[
                StartCounts,
                LowercaseUnread,
                LastDefinition,
                FirstOfATie,
                SearchGivenUp,
            ],
        }
    }
}

// ---------------------------------------------------------------- the definition

struct Observance {
    daylight: bool,
    start: i64,
    from: i64,
    to: i64,
    /// The rule, and its text in capitals.
    rule: Option<(Pattern, String)>,
    /// The labels of the rule through the end, and through one day after its UNTIL.
    labels: Vec<i64>,
    /// The values of each RDATE line.
    dates: Vec<Vec<i64>>,
    /// Whether the DTSTART, the RRULE and each date have a small `t` or `z`.
    small: (bool, bool, Vec<Vec<bool>>),
}

/// One onset: its label and the offsets around it.
#[derive(Clone, Copy, Debug)]
struct Step {
    label: i64,
    from: i64,
    to: i64,
    daylight: bool,
}

impl Step {
    fn at(&self) -> i64 {
        self.label - self.from
    }
}

pub struct Definition {
    name: String,
    /// Those of the first definition.
    observances: Vec<Observance>,
    /// Those of the last one.
    last: Vec<Observance>,
}

fn label(text: &str) -> i64 {
    ical::when(text, None, false)
        .expect("a date and time")
        .label
}

fn offset(text: &str) -> i64 {
    let part = |at: usize| text.get(at..at + 2).map_or(0, |part| part.parse().unwrap());
    let size: i64 = part(1) * 3_600 + part(3) * 60 + part(5);
    if text.starts_with('-') {
        -size
    } else {
        size
    }
}

impl Definition {
    /// The first definition of a name in an object that both sides accept, with the
    /// onsets through an instant.
    pub fn read(octets: &[u8], object: usize, name: &str, end: i64) -> Definition {
        let lines = ical::unfold(octets);
        let (nodes, _) = ical::nest(&lines);
        let value = |line: usize| {
            let types = ["TEXT", "DATE-TIME", "UTC-OFFSET", "RECUR"];
            ical::cut_as(&lines[line], &types).expect("a value").value
        };
        let mut objects = (0..nodes.len()).filter(|&n| nodes[n].parent.is_none());
        let object = objects.nth(object);
        let named =
            |line: usize| lines[line].name() == "TZID" && ical::unescape_text(&value(line)) == name;
        let zones = (0..nodes.len()).filter(|&n| {
            let node = &nodes[n];
            node.name == "VTIMEZONE"
                && node.parent == object
                && node.direct.iter().any(|&l| named(l))
        });
        let zones: Vec<usize> = zones.collect();
        let observance = |node: &ical::Node| {
            let mut found = Observance {
                daylight: node.name == "DAYLIGHT",
                start: 0,
                from: 0,
                to: 0,
                rule: None,
                labels: vec![],
                dates: vec![],
                small: (false, false, vec![]),
            };
            let small = |text: &str| text.contains(['t', 'z']);
            for &line in &node.direct {
                match lines[line].name().as_str() {
                    "DTSTART" => {
                        found.start = label(&value(line));
                        found.small.0 = small(&value(line));
                    }
                    "TZOFFSETFROM" => found.from = offset(&value(line)),
                    "TZOFFSETTO" => found.to = offset(&value(line)),
                    "RRULE" => {
                        let text = value(line).to_string();
                        let rule = Pattern::new(ical::rule(&text, false).expect("a rule"));
                        let until = text.to_uppercase().find("UNTIL=").map(|at| &text[at + 6..]);
                        let until = until.map(|rest| rest.split(';').next().expect("a value"));
                        found.small.1 = until.is_some_and(small);
                        found.rule = Some((rule, text.to_uppercase()));
                    }
                    "RDATE" => {
                        let value = value(line);
                        found.dates.push(value.split(',').map(label).collect());
                        found.small.2.push(value.split(',').map(small).collect());
                    }
                    _ => {}
                }
            }
            if let Some((rule, _)) = &found.rule {
                let last = rule.until.map_or(end, |until| end.min(until + 2 * DAY));
                found.labels = rule.labels(found.start, last.min(ical::LAST), usize::MAX);
            }
            found
        };
        let inside = |zone: usize| {
            let inside = nodes.iter().filter(|node| node.parent == Some(zone));
            let names = ["STANDARD", "DAYLIGHT"];
            let inside = inside.filter(|node| names.contains(&node.name.as_str()));
            inside.map(observance).collect()
        };
        let last = &zones[1..];
        Definition {
            name: name.into(),
            observances: inside(zones[0]),
            last: last.last().map_or(vec![], |&zone| inside(zone)),
        }
    }

    /// The offsets that the recorder of a library writes for a zone with these habits.
    pub fn answer(&self, library: Library, habits: &[Habit], ranges: &[(i64, i64)]) -> Offsets {
        let has = |habit| habits.contains(&habit);
        let mut steps: Vec<Step> = Vec::new();
        let observances = match has(LastDefinition) && !self.last.is_empty() {
            true => &self.last,
            false => &self.observances,
        };
        for observance in observances {
            steps.extend(observance.steps(habits));
        }
        if library == Library::Ical4j {
            // `getObservances` has every STANDARD before every DAYLIGHT.
            steps.sort_by_key(|step| step.daylight);
        }
        if has(FirstOfATie) {
            steps.reverse();
        }
        if has(DatabaseAround) {
            steps.extend(self.database(&steps));
        }
        if library == Library::IcalRs {
            return listed(steps, has(ReadingOrder), ranges);
        }
        steps.sort_by_key(Step::at);
        let edges = |steps: &[Step]| {
            let near = |step: &Step| [step.at(), step.at() + step.from, step.at() + step.to];
            let mut edges: Vec<i64> = steps.iter().flat_map(near).collect();
            edges.sort_unstable();
            edges
        };
        if has(InstantAsReading) || has(ZeroBefore) {
            let zero = has(ZeroBefore);
            let reading = has(InstantAsReading);
            let answer = |at| read_as_a_reading(&steps, at, reading, zero);
            return sampled(answer, &edges(&steps), ranges);
        }
        if has(YearlyFromNow) {
            return self.yearly(&steps, ranges);
        }
        sampled(|at| in_force(&steps, at), &edges(&steps), ranges)
    }

    /// The onsets that ical-rs takes from its zone data: those before the first DTSTART
    /// and, if no rule is without an end and the offsets agree at the last onset, those
    /// after it.
    fn database(&self, own: &[Step]) -> Vec<Step> {
        let Ok(zone) = ical::iana(windows(&self.name)) else {
            return vec![];
        };
        let first = self.observances.iter().map(|o| o.start).min();
        let endless = |o: &Observance| {
            let rule = o.rule.as_ref();
            rule.is_some_and(|(rule, _)| rule.until.is_none() && rule.count.is_none())
        };
        let last = own.iter().map(Step::at).max();
        let last = last.filter(|&last| {
            let mut sorted = own.to_vec();
            sorted.sort_by_key(Step::at);
            !self.observances.iter().any(endless) && in_force(&sorted, last) == zone.offset(last)
        });
        let steps = zone.changes().into_iter().map(|(at, from, to)| Step {
            label: at + from,
            from,
            to,
            daylight: false,
        });
        let wanted = |step: &Step| {
            first.is_some_and(|first| step.label < first) || last.is_some_and(|l| step.at() > l)
        };
        steps.filter(wanted).collect()
    }
}

const DAY: i64 = 86_400;

impl Observance {
    fn steps(&self, habits: &[Habit]) -> Vec<Step> {
        let has = |habit| habits.contains(&habit);
        let (mut from, mut to) = (self.from, self.to);
        if has(SecondsLost) {
            (from, to) = (from - from % 60, to - to % 60);
        }
        if has(OffsetsWrapped) {
            (from, to) = (wrapped(from), wrapped(to));
        }
        if has(LowercaseUnread) && self.small.0 {
            return vec![];
        }
        let mut labels: Vec<i64> = Vec::new();
        match &self.rule {
            Some((rule, _)) if !(has(LowercaseUnread) && self.small.1) => {
                let last = match rule.until {
                    Some(until) if has(UntilAsReading) => until,
                    Some(until) => until + from,
                    None => i64::MAX,
                };
                labels.extend(self.labels.iter().filter(|&&label| label <= last));
                if has(PositionUnread) {
                    self.every_position(&mut labels);
                }
                if has(TimesGivenUp) && self.times_a_day() > 28 {
                    labels.clear();
                }
                if has(SearchGivenUp) {
                    self.give_up(&mut labels);
                }
                if has(MissingDayRolled) {
                    labels.extend(self.rolled());
                }
                if has(StartCounts) {
                    labels.push(self.start);
                }
            }
            _ if has(StartDropped) && !self.dates.is_empty() => {}
            _ => labels.push(self.start),
        }
        for (line, small) in self.dates.iter().zip(&self.small.2) {
            let count = if has(FirstDateOnly) { 1 } else { line.len() };
            let dates = line.iter().zip(small).take(count);
            let dates = dates.filter(|(_, small)| !(has(LowercaseUnread) && **small));
            let dates = dates.map(|(date, _)| *date);
            labels.extend(dates.filter(|&date| !has(EarlyDatesDropped) || date >= self.start));
        }
        if has(YearlyFromNow) {
            let now = instant(RECORDED);
            let end = if now < self.start {
                five_years_after(self.start)
            } else {
                now
            };
            labels.retain(|&label| label <= end || label == self.start);
        }
        labels.sort_unstable();
        labels.dedup();
        let step = |label| Step {
            label,
            from,
            to,
            daylight: self.daylight,
        };
        labels.into_iter().map(step).collect()
    }

    /// The rule read again without a part of it.
    fn again(&self, change: impl Fn(&mut Pattern)) -> Pattern {
        let (_, text) = self.rule.as_ref().expect("a rule");
        let mut rule = Pattern::new(ical::rule(text, false).expect("a rule"));
        change(&mut rule);
        rule
    }

    /// The labels of a rule by the week without its BYSETPOS, through the last one.
    fn every_position(&self, labels: &mut Vec<i64>) {
        let (rule, _) = self.rule.as_ref().expect("a rule");
        if rule.positions.is_empty() || rule.freq != Frequency::Weekly {
            return;
        }
        let every = self.again(|rule| rule.positions.clear());
        if let Some(&last) = labels.last() {
            *labels = every.labels(self.start, last, usize::MAX);
        }
    }

    fn times_a_day(&self) -> usize {
        let Some((rule, _)) = &self.rule else {
            return 0;
        };
        let count = |part: &std::collections::BTreeSet<i64>| part.len().max(1);
        let yearly = rule.freq == Frequency::Yearly;
        usize::from(yearly) * count(&rule.hours) * count(&rule.minutes) * count(&rule.seconds)
    }

    /// If the year of the start has more than 100,000 labels before it, the one after
    /// those in place of the first.
    fn give_up(&self, labels: &mut Vec<i64>) {
        const MOST: usize = 100_000;
        let (rule, _) = self.rule.as_ref().expect("a rule");
        if self.times_a_day() < 1_000 || rule.count != Some(1) {
            return;
        }
        let from = days(year_of(self.start), 1) * DAY;
        let every = self.again(|rule| rule.count = None);
        // The first is where the search stands before its first step.
        if let Some(&reached) = every.labels(from, self.start, MOST + 2).get(MOST + 1) {
            *labels = vec![reached];
        }
    }

    /// The days past the end of the month of a yearly rule with one month and one day.
    fn rolled(&self) -> Vec<i64> {
        let (rule, _) = self.rule.as_ref().expect("a rule");
        let (Some(&month), Some(&day)) = (rule.months.first(), rule.month_days.first()) else {
            return vec![];
        };
        let years = year_of(self.start)..=LAST_YEAR;
        let years = years.filter(|&year| {
            rule.freq == Frequency::Yearly && days(year, month) + day > next_month(year, month)
        });
        let days = years.map(|year| days(year, month) + day - 1);
        let labels = days.map(|day| day * DAY + self.start.rem_euclid(DAY));
        labels.filter(|&label| label >= self.start).collect()
    }
}

// ---------------------------------------------------------------- the libraries

/// The days of [`Habit::MissingDayRolled`] are found through this year. The lines that have
/// them end earlier.
const LAST_YEAR: i64 = 2_060;
/// The day on which the lines were recorded.
const RECORDED: &str = "20261225T000000Z";

/// `IcalUtcOffset` of ical.js: "the hour after UTC+14:00 is UTC-12:00".
fn wrapped(mut offset: i64) -> i64 {
    while offset < -43_200 {
        offset += 97_200;
    }
    while offset > 50_400 {
        offset -= 97_200;
    }
    offset
}

/// The IANA name that ical-rs has for a Windows name of the files.
fn windows(name: &str) -> &str {
    match name {
        "Eastern Standard Time" => "America/New_York",
        "Tokyo Standard Time" => "Asia/Tokyo",
        "W. Europe Standard Time" => "Europe/Berlin",
        name => name,
    }
}

/// The offset by steps in the order of their instants.
fn in_force(steps: &[Step], at: i64) -> i64 {
    match steps.partition_point(|step| step.at() <= at) {
        0 => steps.first().map_or(0, |step| step.from),
        next => steps[next - 1].to,
    }
}

/// `Timezone.utcOffset` of ical.js, asked with the reading in UTC.
fn read_as_a_reading(steps: &[Step], asked: i64, reading: bool, zero: bool) -> i64 {
    let before = if zero {
        0
    } else {
        steps.first().map_or(0, |step| step.from)
    };
    if !reading {
        return match steps.first() {
            Some(first) if first.at() <= asked => in_force(steps, asked),
            _ => before,
        };
    }
    if steps.is_empty() {
        return 0;
    }
    let near = steps.partition_point(|step| step.at() < asked);
    let mut place = near.min(steps.len() - 1);
    let mut used = None;
    let mut back = false;
    loop {
        let step = &steps[place];
        match asked >= step.at() + step.from.min(step.to) {
            true => used = Some(place),
            false => back = true,
        }
        if back && used.is_some() {
            break;
        }
        match (back, place) {
            (true, 0) => return before,
            (true, _) => place -= 1,
            (false, _) => place += 1,
        }
        if place == steps.len() {
            break;
        }
    }
    let used = used.expect("a step");
    let step = &steps[used];
    let early = step.to < step.from && asked < step.at() + step.from;
    if early && used > 0 && step.daylight && !steps[used - 1].daylight {
        return steps[used - 1].to;
    }
    step.to
}

/// The offsets of ical-rs: its transitions in the order of their labels or instants.
fn listed(mut steps: Vec<Step>, by_label: bool, ranges: &[(i64, i64)]) -> Offsets {
    match by_label {
        true => steps.sort_by_key(|step| step.label),
        false => steps.sort_by_key(Step::at),
    }
    let range = |&(from, to): &(i64, i64)| {
        let first = in_force(&steps, from);
        let mut offset = first;
        let mut changes = Vec::new();
        for (place, step) in steps.iter().enumerate() {
            let replaced = steps
                .get(place + 1)
                .is_some_and(|next| next.at() == step.at());
            if step.at() > from && step.at() < to && !replaced && step.to != offset {
                offset = step.to;
                changes.push((step.at(), offset));
            }
        }
        (first, changes)
    };
    ranges.iter().map(range).collect()
}

/// What a recorder that samples every six hours writes. `edges` are the instants, in
/// their order, at which the answer can change.
fn sampled(answer: impl Fn(i64) -> i64, edges: &[i64], ranges: &[(i64, i64)]) -> Offsets {
    const STEP: i64 = 6 * 3_600;
    let range = |&(from, to): &(i64, i64)| {
        let mut at = from;
        let first = answer(at);
        let mut offset = first;
        let mut changes = Vec::new();
        while at < to - 1 {
            // No sample before the next edge differs.
            let edge = edges[edges.partition_point(|&edge| edge <= at)..].first();
            let edge = edge.map_or(to - 1, |&edge| edge.min(to - 1));
            at += (edge - 1 - at).max(0) / STEP * STEP;
            let next = (at + STEP).min(to - 1);
            if answer(next) == offset {
                at = next;
                continue;
            }
            let (mut low, mut high) = (at, next);
            while high - low > 1 {
                let middle = low + (high - low) / 2;
                match answer(middle) == offset {
                    true => low = middle,
                    false => high = middle,
                }
            }
            at = high;
            offset = answer(at);
            changes.push((at, offset));
        }
        (first, changes)
    };
    ranges.iter().map(range).collect()
}

// ---------------------------------------------------------------- ical4j

/// `ZoneOffsetTransitionRule`: the month, the day or its count from the end, a weekday on
/// or after it (before it if counted from the end), the time and the offsets.
struct Yearly {
    month: i64,
    day: i64,
    weekday: Option<i64>,
    time: i64,
    from: i64,
    to: i64,
}

impl Yearly {
    fn at(&self, year: i64) -> i64 {
        let first = days(year, self.month);
        let mut day = match self.day > 0 {
            true => first + self.day - 1,
            false => next_month(year, self.month) + self.day,
        };
        if let Some(weekday) = self.weekday {
            // January 1, 1970 was a Thursday, 3 days after Monday.
            let ahead = (weekday - (day + 3)).rem_euclid(7);
            day += if self.day > 0 {
                ahead
            } else {
                ahead - if ahead > 0 { 7 } else { 0 }
            };
        }
        day * DAY + self.time - self.from
    }
}

/// The number of the first day of a month.
fn days(year: i64, month: i64) -> i64 {
    let text = format!("{year:04}{month:02}01T000000Z");
    instant(&text).div_euclid(DAY)
}

fn next_month(year: i64, month: i64) -> i64 {
    days(year + month / 12, month % 12 + 1)
}

fn year_of(at: i64) -> i64 {
    use chrono::Datelike;
    let time = chrono::DateTime::from_timestamp(at, 0).expect("a time");
    time.year().into()
}

impl Definition {
    /// `ZoneRulesBuilder.build`: the onsets through the recording date, or through five
    /// years after a later DTSTART, and after the last of them, every year, the rules in
    /// force on that date.
    fn yearly(&self, steps: &[Step], ranges: &[(i64, i64)]) -> Offsets {
        let standard = self.applicable(|observance| !observance.daylight);
        let daylight = self.applicable(|observance| observance.daylight);
        let earliest = || {
            self.observances
                .iter()
                .min_by_key(|observance| observance.start)
        };
        let standard = standard
            .or(daylight)
            .or_else(earliest)
            .expect("an observance");
        let mut latest = vec![standard];
        latest.extend(daylight);
        let rules = self.rules(&latest);
        let mut edges: Vec<i64> = steps.iter().map(Step::at).collect();
        for &(from, to) in ranges {
            let years = year_of(from)..=year_of(to);
            edges.extend(years.flat_map(|year| rules.iter().map(move |rule| rule.at(year))));
        }
        edges.sort_unstable();
        let answer = |at: i64| {
            let Some(last) = steps.last() else {
                return standard.to;
            };
            let Some(rule) = rules.last().filter(|_| at > last.at()) else {
                return in_force(steps, at);
            };
            let year = year_of(at + last.to);
            let next = rules.iter().find(|rule| at < rule.at(year));
            next.map_or(rule.to, |rule| rule.from)
        };
        sampled(answer, &edges, ranges)
    }

    /// The observance with the latest onset on the recording date.
    fn applicable(&self, wanted: impl Fn(&Observance) -> bool) -> Option<&Observance> {
        let now = instant(RECORDED);
        let mut latest: Option<(i64, &Observance)> = None;
        for observance in self.observances.iter().filter(|&o| wanted(o)) {
            let last = now + observance.from;
            if observance.start > last {
                continue;
            }
            let labels = observance.labels.iter();
            let labels = labels.chain(observance.dates.iter().flatten());
            let until = observance.rule.as_ref().and_then(|(rule, _)| rule.until);
            let bound = until.map_or(last, |until| last.min(until + observance.from));
            let onset = labels.filter(|&&label| label <= bound).max();
            let onset = onset.map_or(observance.start, |&l| l.max(observance.start));
            let onset = onset - observance.from;
            if latest.is_none_or(|(at, _)| onset > at) {
                latest = Some((onset, observance));
            }
        }
        latest.map(|(_, observance)| observance)
    }

    /// `buildTransitionRules`.
    fn rules(&self, latest: &[&Observance]) -> Vec<Yearly> {
        let now = instant(RECORDED);
        let gives = |observance: &Observance| {
            let rule = observance.rule.as_ref();
            rule.is_some_and(|(rule, _)| !rule.months.is_empty())
                && observance.from != observance.to
        };
        let until = |observance: &Observance| observance.rule.as_ref().and_then(|r| r.0.until);
        let expired = |observance: &Observance| until(observance).is_some_and(|until| now > until);
        if latest.iter().filter(|o| gives(o)).all(|o| expired(o)) {
            return vec![];
        }
        let gave = latest.iter().filter(|o| gives(o));
        let mut rules: Vec<Yearly> = gave.filter_map(|o| Yearly::new(o)).collect();
        rules.sort_by_key(|rule| rule.month);
        let turns = rules.len() > 1 && {
            let previous = rules.iter().cycle().skip(rules.len() - 1);
            rules
                .iter()
                .zip(previous)
                .all(|(rule, previous)| rule.from == previous.to)
        };
        let counterpart = rules.len() == 1
            && self.observances.iter().any(|observance| {
                observance.rule.is_some()
                    && !gives(observance)
                    && !expired(observance)
                    && observance.to == rules[0].from
            });
        if turns || counterpart {
            rules
        } else {
            vec![]
        }
    }
}

impl Yearly {
    /// The first BYMONTH, and the first BYDAY and BYMONTHDAY or the day of the start.
    fn new(observance: &Observance) -> Option<Yearly> {
        let (_, text) = observance.rule.as_ref()?;
        let first = |part: &str| {
            let mut parts = text.split(';').filter_map(|text| text.split_once('='));
            let list = parts.find(|(name, _)| *name == part)?.1;
            list.split(',').next()
        };
        let number = |text: &str| text.parse::<i64>().expect("a number");
        let month = number(first("BYMONTH")?);
        let least = [31, 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month as usize - 1];
        let most = if month == 2 { 29 } else { least };
        let own = chrono::DateTime::from_timestamp(observance.start, 0).expect("a time");
        let own: i64 = chrono::Datelike::day(&own).into();
        let month_day = first("BYMONTHDAY").map(number);
        let mut day = month_day.unwrap_or(own);
        let mut weekday = None;
        if let Some(text) = first("BYDAY") {
            let (ordinal, name) = text.split_at(text.len() - 2);
            let names = ["MO", "TU", "WE", "TH", "FR", "SA", "SU"];
            weekday = Some(names.iter().position(|&day| day == name)? as i64);
            if !ordinal.is_empty() {
                let ordinal = number(ordinal);
                let count = match ordinal > 0 {
                    true => (ordinal - 1) * 7 + 1,
                    false => (ordinal + 1) * 7 - 1,
                };
                day = count.clamp(-28, 28);
            }
            if day > least {
                day = (day - most - 1).clamp(-28, -1);
            } else if day < -28 {
                day = (least + 1 + day).max(1);
            }
        } else if day.abs() > least {
            return None;
        } else if day < -28 {
            day += most + 1;
        }
        Some(Yearly {
            month,
            day,
            weekday,
            time: observance.start.rem_euclid(DAY),
            from: observance.from,
            to: observance.to,
        })
    }
}

/// The reading five years later.
fn five_years_after(label: i64) -> i64 {
    use chrono::{DateTime, Months};
    let time = DateTime::from_timestamp(label, 0).expect("a time");
    time.checked_add_months(Months::new(60))
        .expect("a time")
        .timestamp()
}

/// What ical.js would write for a zone that the others give as `answer`: each range by
/// itself, looked up by a reading, with 0 before the first change if `zero`.
pub fn as_readings(answer: &Offsets, ranges: &[(i64, i64)], zero: bool) -> Offsets {
    let range = |(range, answer): (&(i64, i64), &InRange)| {
        let (first, changes) = answer;
        let mut from = *first;
        let mut steps = Vec::new();
        for &(at, to) in changes {
            steps.push(Step {
                label: at + from,
                from,
                to,
                daylight: false,
            });
            from = to;
        }
        if steps.is_empty() {
            return (if zero { 0 } else { *first }, vec![]);
        }
        let near = |step: &Step| [step.at(), step.at() + step.from, step.at() + step.to];
        let mut edges: Vec<i64> = steps.iter().flat_map(near).collect();
        edges.sort_unstable();
        let answer = |at| read_as_a_reading(&steps, at, true, zero);
        sampled(answer, &edges, &[*range]).remove(0)
    };
    ranges.iter().zip(answer).map(range).collect()
}
