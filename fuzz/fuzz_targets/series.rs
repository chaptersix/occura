//! A series: a master with overrides, ranges included.
//!
//! The first byte picks the input. Three in four are a series made from bytes
//! near the changes of a made-up zone. The others are hand-derived cases of
//! `design/series_cases.rs`, by their index, with the question of the case and
//! one made from bytes. Every answer, faults included, is compared with the
//! independent model of a series. Pages are joined and compared with one call.
//! Each property quotes its sentence of docs/engine.md.
#![no_main]
#[allow(dead_code)]
#[path = "../../design/series_cases.rs"]
mod series_cases;
#[allow(dead_code)]
#[path = "../../design/series_reference.rs"]
mod series_reference;
#[path = "../../design/series_waits.rs"]
mod series_waits;

use libfuzzer_sys::fuzz_target;
use occura::recurrence::*;
use series_cases::{Ask as Question, Case, Overrides, ALL};
use series_reference::{self as model, Fault, Side};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::fmt::Debug;

/// More than a query here needs, but for a few cases. An answer for want of
/// work is not compared.
const WORK: usize = 200_000;
/// The unit of a set is a query on a member.
const SET_WORK: usize = 2_000;
const DAY: i64 = 86_400;
const FIRST: i64 = model::FIRST;
const LAST: i64 = model::LAST;
/// The most pages of one walk.
const PAGES: usize = 12;
/// A page for all items of a window of a made-up question.
const WHOLE: usize = 1_024;

/// Reads zero once the input is used up.
struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn next(&mut self) -> u8 {
        let Some((&first, rest)) = self.0.split_first() else {
            return 0;
        };
        self.0 = rest;
        first
    }
    fn below(&mut self, n: u8) -> u8 {
        self.next() % n
    }
    /// One time in `n`, and not once the input is used up.
    fn rarely(&mut self, n: u8) -> bool {
        self.below(n) == n - 1
    }
    fn word(&mut self) -> u16 {
        u16::from_le_bytes([self.next(), self.next()])
    }
    fn signed(&mut self) -> i64 {
        i64::from(self.word() as i16)
    }
    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[usize::from(self.next()) % from.len()]
    }
}

fn at(unix: i64) -> Instant {
    Instant::from_unix(unix.clamp(FIRST, LAST)).unwrap()
}
fn unix(text: &str) -> i64 {
    text.parse::<Instant>().expect(text).unix_seconds()
}

// ---------------------------------------------------------------- both sides

/// The same series in the engine and in the model.
struct Both {
    engine: Series,
    model: model::Series,
    text: String,
}

struct Given<'a> {
    master: Option<&'a str>,
    attached: Option<(i64, i64)>,
    cancelled: bool,
    overrides: &'a [String],
    /// None for a series in UTC.
    zone: Option<&'a (Zone, model::Zone)>,
    policy: Policy,
}

fn policy(of: Policy) -> model::Policy {
    model::Policy {
        gap: match of.gap {
            Gap::ShiftForward => model::Gap::Forward,
            Gap::ShiftBackward => model::Gap::Backward,
            Gap::Transition => model::Gap::Boundary,
            Gap::Skip => model::Gap::Skip,
            Gap::Error => model::Gap::Reject,
        },
        fold: match of.overlap {
            Overlap::Earlier => model::Fold::Earlier,
            Overlap::Later => model::Fold::Later,
            Overlap::Both => model::Fold::Both,
            Overlap::Skip => model::Fold::Skip,
            Overlap::Error => model::Fold::Reject,
        },
    }
}

/// The name of an error in the model.
fn fault(error: &Error) -> Fault {
    match error {
        Error::Invalid(Reason::Cursor) => Fault::Cursor,
        Error::Invalid(Reason::RangeOrPageSize) => Fault::RangeOrPageSize,
        Error::Invalid(_) => Fault::Invalid,
        Error::Unsupported(Reason::Property) => Fault::Property,
        Error::Unsupported(Reason::Parameter) => Fault::Parameter,
        Error::Unsupported(Reason::MixedTimeBases) => Fault::MixedTimeBases,
        Error::Unsupported(Reason::ValueType) => Fault::ValueType,
        Error::Unsupported(Reason::ExpectedUtc) => Fault::ExpectedUtc,
        Error::Unsupported(Reason::LeapSecond) => Fault::LeapSecond,
        Error::MissingZone => Fault::MissingZone,
        Error::MissingTime => Fault::MissingTime,
        Error::RepeatedTime => Fault::RepeatedTime,
        Error::OutOfRange => Fault::OutOfRange,
        Error::InputLimit => Fault::InputLimit,
        other => panic!("{other:?} is no fault of a series"),
    }
}

fn plain(of: Fault) -> Fault {
    match of {
        Fault::Master(model::PlanFault::Cursor) => Fault::Cursor,
        Fault::Master(model::PlanFault::RangeOrPageSize) => Fault::RangeOrPageSize,
        other => other,
    }
}

/// The plan of the master.
fn master(of: &Given, text: &str) -> Result<Plan, Error> {
    let schedule = Schedule::parse(text)?;
    let plan = match (schedule.compile(), of.zone) {
        (Err(Error::MissingZone), Some((zone, _))) => {
            schedule.compile_in(zone.clone(), of.policy)?
        }
        (plan, _) => plan?,
    };
    match of.attached {
        Some((days, seconds)) => plan.lasting(Length::nominal(days as u64, seconds as u64)),
        None => Ok(plan),
    }
}

impl Both {
    /// None if building fails, with the same fault on both sides, if the model does
    /// not cover the input, or if the series waits for step 2 of #241.
    fn build(of: &Given) -> Option<Both> {
        let text = format!(
            "{:?}, cancelled {}, lasting {:?}, {:?}, {:?}\n{}",
            of.master,
            of.cancelled,
            of.attached,
            of.zone.map(|zones| zones.1.changes().len()),
            of.policy,
            of.overrides.join("\n--\n")
        );
        let wanted = || {
            let master = of.master.map(|fragment| model::Master {
                fragment: fragment.into(),
                attached: of.attached.map(|(d, s)| model::Length::new(d, s)),
                cancelled: of.cancelled,
            });
            let read = |text: &String| model::Override::read(text);
            let overrides = of
                .overrides
                .iter()
                .map(read)
                .collect::<Result<Vec<_>, _>>()?;
            let zone = of
                .zone
                .map_or_else(model::Zone::utc, |zones| zones.1.clone());
            model::Series::build(master, &overrides, &zone, policy(of.policy))
        };
        let want = wanted();
        if matches!(want, Err(Fault::NotModelled)) {
            return None;
        }
        let waits = |error: &Error| {
            let master = of.master.map(String::from);
            let texts = master.iter().chain(of.overrides);
            series_waits::waits(texts, &format!("{:?}", fault(error)))
        };
        let builder = match of.master.map(|text| master(of, text)) {
            Some(Err(error)) if want.is_ok() && waits(&error) => return None,
            Some(Err(error)) => {
                assert!(want.is_err(), "the master fails with {error:?}\n{text}");
                return None;
            }
            Some(Ok(plan)) if of.cancelled => Series::builder(plan).cancelled(),
            Some(Ok(plan)) => Series::builder(plan),
            None => Series::without_master(of.zone.map(|zones| zones.0.clone()), of.policy),
        };
        let add = |builder: SeriesBuilder, text: &String| builder.with_override(text);
        let got = of.overrides.iter().fold(builder, add).build();
        match (got, want) {
            (Ok(engine), Ok(model)) => Some(Both {
                engine,
                model,
                text,
            }),
            (Err(got), want) if want.as_ref().err() != Some(&fault(&got)) && waits(&got) => None,
            (Err(got), Err(want)) => {
                assert_eq!(fault(&got), want, "building\n{text}");
                None
            }
            (got, want) => panic!("{:?}, not {:?}\n{text}", got.err(), want.err()),
        }
    }
}

/// "A failed query on a series returns every fault that it may report. Accept any
/// of them." None if the budget ran out, which the model does not count.
fn same<T: Debug + PartialEq>(
    got: Result<T, Error>,
    want: Result<T, Vec<Fault>>,
    ask: &dyn Debug,
    text: &str,
) -> Option<Result<T, Error>> {
    match (&got, &want) {
        (Err(Error::BudgetExceeded), _) => return None,
        (Err(e), Err(any)) => {
            assert!(
                any.contains(&fault(e)),
                "{e:?}, not {any:?}, {ask:?}\n{text}"
            );
        }
        (Ok(got), Ok(want)) => assert_eq!(got, want, "{ask:?}\n{text}"),
        _ => panic!("{got:?}, not {want:?}, {ask:?}\n{text}"),
    }
    Some(got)
}

// ---------------------------------------------------------------- questions

type Time = (i64, u32);

#[derive(Clone, Copy, Debug)]
struct Ask {
    from: Time,
    to: Time,
    items: usize,
}

/// Key, start and end of each item, and the cursor: start, then key.
type Page = (Vec<(i64, i64, i64)>, Option<(i64, i64)>);
type Starts = (Vec<i64>, Option<i64>);

impl Ask {
    fn times(&self) -> std::ops::Range<QueryTime> {
        let time = |(s, n)| QueryTime::from_unix(s, n).unwrap();
        time(self.from)..time(self.to)
    }
    fn window(&self) -> model::Window {
        model::Window {
            from: model::Bounded::at(self.from.0, self.from.1),
            to: model::Bounded::at(self.to.0, self.to.1),
        }
    }
    fn limits(&self, work: usize) -> Limits {
        Limits {
            items: self.items,
            work,
        }
    }
}

fn read(page: Spans) -> Page {
    let item = |o: &Occurrence| [o.key(), o.start(), o.end()].map(Instant::unix_seconds);
    let items = page.items().iter().map(item).map(|[k, s, e]| (k, s, e));
    let more = page
        .more()
        .map(|(s, k)| (s.unix_seconds(), k.unix_seconds()));
    (items.collect(), more)
}
fn starts(page: occura::recurrence::Page) -> Starts {
    let items = page.items.iter().map(|t| t.unix_seconds()).collect();
    (items, page.more.map(Instant::unix_seconds))
}
fn pair((start, key): (i64, i64)) -> (Instant, Instant) {
    (at(start), at(key))
}

impl Both {
    fn overlapping(
        &self,
        ask: &Ask,
        after: Option<(i64, i64)>,
        work: usize,
    ) -> Result<Page, Error> {
        match after {
            None => self.engine.overlapping(ask.times(), ask.limits(work)),
            Some(last) => self
                .engine
                .resume_overlapping(ask.times(), pair(last), ask.limits(work)),
        }
        .map(read)
    }

    fn between(&self, ask: &Ask, after: Option<i64>, work: usize) -> Result<Starts, Error> {
        match after {
            None => self.engine.between(ask.times(), ask.limits(work)),
            Some(last) => self.engine.resume(ask.times(), at(last), ask.limits(work)),
        }
        .map(starts)
    }

    fn items(&self, ask: &Ask, after: Option<(i64, i64)>) -> Option<Result<Page, Error>> {
        let want = self.model.overlapping(ask.window(), after, ask.items);
        let want = want.map(|page| {
            let items = page.items.iter().map(|i| (i.key, i.start, i.end));
            (items.collect(), page.more)
        });
        let got = self.overlapping(ask, after, WORK);
        same(got, want, &("items", ask, after), &self.text)
    }

    fn starts(&self, ask: &Ask, after: Option<i64>) -> Option<Result<Starts, Error>> {
        let want = self.model.between(ask.window(), after, ask.items);
        let want = want.map(|page| (page.items, page.more));
        let got = self.between(ask, after, WORK);
        same(got, want, &("starts", ask, after), &self.text)
    }

    /// "Pages joined together equal one larger page", for items and for starts.
    /// Each page is also that of the model.
    fn pages(&self, ask: &Ask) {
        let whole = Ask {
            items: WHOLE,
            ..*ask
        };
        let (mut joined, mut after, mut left) = (vec![], None, PAGES);
        while let Some(Ok((items, more))) = self.items(ask, after) {
            joined.extend(items);
            (after, left) = (more, left - 1);
            if more.is_none() {
                if let Ok((items, None)) = self.overlapping(&whole, None, WORK) {
                    assert_eq!(joined, items, "{ask:?}\n{}", self.text);
                }
            }
            if more.is_none() || left == 0 {
                break;
            }
        }
        let (mut joined, mut after, mut left) = (vec![], None, PAGES);
        while let Some(Ok((items, more))) = self.starts(ask, after) {
            joined.extend(items);
            (after, left) = (more, left - 1);
            if more.is_none() {
                if let Ok((items, None)) = self.between(&whole, None, WORK) {
                    assert_eq!(joined, items, "{ask:?}\n{}", self.text);
                }
            }
            if more.is_none() || left == 0 {
                break;
            }
        }
    }

    fn next(&self, t: i64) {
        let want = self.model.next(t).map(|next| match next {
            model::Next::At(t) => Next::At(at(t)),
            model::Next::Exhausted => Next::Exhausted,
            model::Next::KnownEmpty => Next::KnownEmpty,
        });
        same(
            self.engine.next(at(t), WORK),
            want,
            &("next", t),
            &self.text,
        );
    }

    fn matches(&self, t: i64) {
        let got = self.engine.matches(at(t), WORK);
        same(got, self.model.matches(t), &("matches", t), &self.text);
    }

    fn unmatched(&self) {
        let keys = |keys: Vec<Instant>| keys.into_iter().map(Instant::unix_seconds).collect();
        let got = self.engine.unmatched(WORK).map(keys);
        let want = self.model.unmatched().map_err(|fault| vec![fault]);
        same::<Vec<i64>>(got, want, &"unmatched", &self.text);
    }

    /// "An outcome other than BudgetExceeded under one budget is the outcome under
    /// every larger one."
    fn work(&self, ask: &Ask, some: usize) {
        let full = self.overlapping(ask, None, WORK);
        let short = Err(Error::BudgetExceeded);
        if full == short {
            return;
        }
        let (mut low, mut high) = (0, WORK);
        while low < high {
            let middle = (low + high) / 2;
            match self.overlapping(ask, None, middle) == short {
                true => low = middle + 1,
                false => high = middle,
            }
        }
        for work in [low, low + 1, some] {
            let got = self.overlapping(ask, None, work);
            let want = if work < low { &short } else { &full };
            assert_eq!(&got, want, "work {work} of {low}, {ask:?}\n{}", self.text);
        }
    }

    /// Questions made from bytes near `near` and near the items there.
    fn ask(self, bytes: &mut Bytes, near: i64) {
        let nanos = [0, 0, 0, 1, 500_000_000, 999_999_999];
        let mut start = near + 11 * bytes.signed();
        let width = match bytes.below(8) {
            0 => i64::from(bytes.word()) * 20,
            1 => 1,
            2 => 3_600,
            3 => 0,
            4 => -1,
            _ => i64::from(bytes.word()) * 5,
        };
        // Half the time begin within a second of the start or the end of an item,
        // where the bounds of the search are exact.
        let listed = self.engine.overlapping(
            at(near - 20 * DAY)..at(near + 20 * DAY),
            Limits {
                items: 64,
                work: WORK,
            },
        );
        let (choice, pick) = (bytes.next(), usize::from(bytes.next()));
        let listed = listed.map(|page| read(page).0).unwrap_or_default();
        let item = (!listed.is_empty()).then(|| listed[pick % listed.len()]);
        if let Some((_, s, e)) = item.filter(|_| choice % 2 == 1) {
            start = [s, e][usize::from(choice / 2 % 2)] + i64::from(choice / 4 % 3) - 1;
        }
        let end = (start + width).clamp(FIRST, LAST);
        let ask = Ask {
            from: (start.clamp(FIRST, LAST), bytes.pick(&nanos)),
            to: (end, bytes.pick(&nanos)),
            items: match bytes.below(16) {
                14 => 65_537,
                15 => 0,
                n => 1 + usize::from(n % 7),
            },
        };
        self.pages(&ask);
        // A cursor that need not be an item: beside one of the window, or anywhere.
        let (choice, key) = (bytes.next(), bytes.signed());
        let whole = Ask {
            items: WHOLE,
            ..ask
        };
        let inside = self.overlapping(&whole, None, WORK);
        let inside = inside.map(|page| page.0).unwrap_or_default();
        let item = inside.get(pick % inside.len().max(1)).copied().or(item);
        let last = match item.filter(|_| choice % 4 > 0) {
            Some((k, s, _)) => (
                s + i64::from(choice / 4 % 3) - 1,
                k + i64::from(choice / 16 % 3) - 1,
            ),
            None => (start + i64::from(choice) * 60, near + 11 * key),
        };
        let last = (last.0.clamp(FIRST, LAST), last.1.clamp(FIRST, LAST));
        self.items(&ask, Some(last));
        self.starts(&ask, Some(last.0));
        for t in [ask.from.0, last.0, end] {
            self.matches(t);
        }
        // The model looks as far as the last year for a start that does not come,
        // so it is asked once.
        self.next(last.0);
        self.unmatched();
        self.work(&ask, usize::from(bytes.word()));
        self.set(bytes, &ask);
    }

    /// The series in a set with a daily plan in UTC. "Two items of a series with
    /// one start are one member of a set, with the later end."
    fn set(self, bytes: &mut Bytes, ask: &Ask) {
        let choice = bytes.below(8);
        if choice < 4 {
            return;
        }
        let time = at(ask.from.0 - 2 * DAY - i64::from(bytes.word()));
        let text = format!("DTSTART:{time}\nDURATION:PT2H\nRRULE:FREQ=HOURLY;COUNT=60");
        let Ok(plan) = Schedule::parse(&text).unwrap().compile() else {
            return;
        };
        let other = model::Master {
            fragment: text.clone(),
            attached: None,
            cancelled: false,
        };
        let utc = model::Zone::utc();
        let build = |master| model::Series::build(Some(master), &[], &utc, model::PRE_TRANSITION);
        let Ok(other) = build(other) else { return };
        let (series, set) = (self.engine.clone(), RecurrenceSet::new());
        let (set, sides) = match choice {
            4 | 5 => (set.include(series).include(plan), [Side::Include; 2]),
            6 => (
                set.include(series).exclude(plan),
                [Side::Include, Side::Exclude],
            ),
            _ => (
                set.exclude(series).include(plan),
                [Side::Exclude, Side::Include],
            ),
        };
        let text = format!("{sides:?} {text}\n{}", self.text);
        let models = model::Set::of(vec![(sides[0], self.model), (sides[1], other)]);
        let want = models.overlapping(ask.window(), None, ask.items);
        let want = want.map(|page| {
            let items = page.items.iter().map(|&(s, e)| (s, s, e));
            (items.collect(), page.more)
        });
        // The model of a set gives two faults by their names in the model of a plan.
        let want = want.map_err(|any| any.into_iter().map(plain).collect());
        let got = set.overlapping(ask.times(), ask.limits(SET_WORK)).map(read);
        same(got, want, &("set", ask), &text);
    }
}

// ---------------------------------------------------------------- made from bytes

/// New York, a half-hour change, a day that is skipped, a day that is repeated
/// and a fixed +14:00. The changes are near 10 March 2024.
fn table(choice: u8) -> (i64, Vec<(i64, i64)>) {
    let change = unix("20240310T070000Z");
    match choice % 5 {
        0 => (
            -18_000,
            vec![(change, -14_400), (change + 3 * DAY, -18_000)],
        ),
        1 => (37_800, vec![(change, 39_600), (change + 4 * DAY, 37_800)]),
        2 => (-36_000, vec![(change, 50_400)]),
        3 => (50_400, vec![(change, -36_000)]),
        _ => (50_400, vec![]),
    }
}

fn engine(name: &str, initial: i64, changes: &[(i64, i64)]) -> Zone {
    let change = |&(t, offset): &(i64, i64)| Transition {
        at: at(t),
        offset: offset as i32,
    };
    let changes: Vec<_> = changes.iter().map(change).collect();
    Zone::new(name, "fuzz", initial as i32, &changes).unwrap()
}

#[derive(Clone, Copy, PartialEq)]
enum Basis {
    Zoned,
    Utc,
    Floating,
    Date,
}

/// A property with a local time, in seconds as if it were UTC.
fn line(name: &str, basis: Basis, label: i64) -> String {
    let text = at(label).to_string();
    let local = text.trim_end_matches('Z');
    match basis {
        Basis::Zoned => format!("{name};TZID=Fuzz:{local}"),
        Basis::Utc => format!("{name}:{text}"),
        Basis::Floating => format!("{name}:{local}"),
        Basis::Date => format!("{name};VALUE=DATE:{}", &local[..8]),
    }
}

/// An end after a start at `label`, as DTEND or as DURATION, or none.
fn end(bytes: &mut Bytes, basis: Basis, label: i64) -> Option<String> {
    let choice = bytes.below(8);
    let length = i64::from(bytes.next());
    match (choice, basis) {
        (0 | 1, _) => None,
        // More than 8,213 years, so past the last one from 2024.
        (2, _) if length >= 240 => Some("DURATION:P3000000D".into()),
        (2, _) => Some(format!("DURATION:P{}D", 1 + length % 4)),
        (3 | 4, Basis::Date) => Some(line("DTEND", basis, label + DAY * (1 + length % 4))),
        (_, Basis::Date) => Some(format!("DURATION:P{}W", 1 + length % 2)),
        (3, _) => Some(format!("DURATION:P1DT{length}M")),
        (4 | 5, _) => Some(format!("DURATION:PT{}M", 15 * length)),
        _ => Some(line("DTEND", basis, label + 900 * length)),
    }
}

fn made(bytes: &mut Bytes) {
    let basis = bytes.pick(&[
        Basis::Zoned,
        Basis::Zoned,
        Basis::Zoned,
        Basis::Zoned,
        Basis::Utc,
        Basis::Floating,
        Basis::Date,
    ]);
    let (initial, changes) = table(bytes.next());
    let zones = (
        engine("Fuzz", initial, &changes),
        model::Zone::table("Fuzz", initial, &changes),
    );
    // Every pair. Both errors together have rules of their own, so they are frequent.
    let choice = usize::from(bytes.next());
    let choice = if choice < 200 { choice } else { 24 };
    let policy = Policy {
        gap: [
            Gap::ShiftForward,
            Gap::ShiftBackward,
            Gap::Transition,
            Gap::Skip,
            Gap::Error,
        ][choice % 5],
        overlap: [
            Overlap::Earlier,
            Overlap::Later,
            Overlap::Both,
            Overlap::Skip,
            Overlap::Error,
        ][choice / 5 % 5],
        ..PRE_TRANSITION
    };
    // The readings around the change, or the ends of the supported years.
    let near = match bytes.below(16) {
        14 => unix("00010105T000000Z"),
        15 => unix("99991225T000000Z"),
        _ => unix("20240308T000000Z"),
    };
    let mut first = near + 900 * i64::from(bytes.next());
    if basis == Basis::Date {
        first = first.div_euclid(DAY) * DAY;
    }
    // The rule, and the readings between two of its instances. The model lists
    // every instance, so an hourly rule without a count mostly has an interval.
    let (freq, count) = (bytes.below(8), bytes.next());
    let hours = match count % 4 {
        0 => 1 + i64::from(count / 4 % 8),
        _ => 1,
    };
    let (freq, step) = match (freq, basis) {
        (5, Basis::Date) => ("MONTHLY".into(), 31 * DAY),
        (5, _) => (format!("HOURLY;INTERVAL={hours}"), 3_600 * hours),
        (6, _) => ("WEEKLY".into(), 7 * DAY),
        (7, Basis::Date) => ("DAILY;INTERVAL=2".into(), 2 * DAY),
        (7, _) => ("MINUTELY;INTERVAL=210".into(), 12_600),
        _ => ("DAILY".into(), DAY),
    };
    let mut text = vec![line("DTSTART", basis, first)];
    text.extend(end(bytes, basis, first));
    text.push(match count % 4 {
        0 => format!("RRULE:FREQ={freq}"),
        _ => format!("RRULE:FREQ={freq};COUNT={count}"),
    });
    let dates = bytes.next();
    if dates % 4 == 1 {
        let label = first + step * i64::from(dates / 16);
        text.push(line("EXDATE", basis, label));
    }
    if dates % 8 >= 6 {
        let label =
            first + step * i64::from(dates / 16) + if basis == Basis::Date { DAY } else { 5_400 };
        text.push(line("RDATE", basis, label));
    }
    let shape = bytes.below(16);
    let text = text.join("\n");
    let count = bytes.below(6);
    let overrides: Vec<_> = (0..count)
        .map(|_| changed(bytes, basis, first, step))
        .collect();
    let given = Given {
        master: (shape != 15).then_some(text.as_str()),
        attached: None,
        cancelled: shape == 14,
        overrides: &overrides,
        zone: (basis != Basis::Utc).then_some(&zones),
        policy,
    };
    if let Some(both) = Both::build(&given) {
        both.ask(bytes, near - initial + 3 * DAY);
    }
}

/// An override, a range one time in two.
fn changed(bytes: &mut Bytes, basis: Basis, first: i64, step: i64) -> String {
    // An hourly rule reaches both changes of a zone, which are days apart.
    let most = if step < DAY { 128 } else { 32 };
    let (index, shape) = (i64::from(bytes.below(most)), bytes.next());
    let key = first + step * index + if shape % 16 == 15 { DAY } else { 0 };
    let name = match shape / 16 % 2 {
        0 => "RECURRENCE-ID",
        _ => "RECURRENCE-ID;RANGE=THISANDFUTURE",
    };
    let mut lines = vec![line(name, basis, key)];
    // Cancelled, one with the start and length of the master, or moved.
    let moved = match (shape / 32, basis) {
        (0, _) => {
            lines.push("STATUS:CANCELLED".into());
            None
        }
        (1, _) => None,
        (_, Basis::Date) => Some(key + DAY * (bytes.signed() % 12)),
        (2 | 3, _) => Some(key + 60 * bytes.signed()),
        (4 | 5, _) => Some(key + 900 * (bytes.signed() % 24)),
        _ => Some(key + 1_800 * i64::from(bytes.next() as i8)),
    };
    if let Some(start) = moved {
        lines.push(line("DTSTART", basis, start));
        lines.extend(end(bytes, basis, start));
    }
    if bytes.rarely(4) {
        lines.push(format!("SEQUENCE:{}", bytes.below(3)));
    }
    if bytes.rarely(64) {
        lines.push("RDATE:20240310T000000Z".into());
    }
    lines.join("\n")
}

// ---------------------------------------------------------------- the hand-derived cases

type Zones = (Zone, model::Zone);

/// The zone of a case, from the data of the model. None for `UTC`.
fn loaded(name: &str) -> Option<Zones> {
    thread_local!(static LOADED: RefCell<BTreeMap<String, Zones>> = RefCell::default());
    let load = || {
        let zone = model::Zone::load(name);
        let changes = zone.changes();
        let initial = changes.first().map_or(zone.offset(FIRST), |c| c.1);
        let changes: Vec<_> = changes.iter().map(|&(t, _, after)| (t, after)).collect();
        (engine(name, initial, &changes), zone)
    };
    LOADED.with_borrow_mut(|loaded| {
        (name != "UTC").then(|| loaded.entry(name.into()).or_insert_with(load).clone())
    })
}

/// None for overrides made by a rule. Those are the tests of the limit.
fn texts(overrides: Overrides) -> Option<Vec<String>> {
    match overrides {
        Overrides::Listed(texts) => Some(texts.iter().map(|text| text.to_string()).collect()),
        Overrides::Generated { .. } => None,
    }
}

/// The question of a case, and with bytes a made-up one.
fn case(case: &Case, bytes: Option<&mut Bytes>) {
    let of = &case.series;
    let Some(overrides) = texts(of.overrides) else {
        return;
    };
    let zones = loaded(of.zone);
    let policy = Policy {
        gap: match of.policy.gap {
            series_cases::Gap::ShiftForward => Gap::ShiftForward,
            series_cases::Gap::ShiftBackward => Gap::ShiftBackward,
            series_cases::Gap::Transition => Gap::Transition,
            series_cases::Gap::Skip => Gap::Skip,
            series_cases::Gap::Error => Gap::Error,
        },
        overlap: match of.policy.overlap {
            series_cases::Overlap::Earlier => Overlap::Earlier,
            series_cases::Overlap::Later => Overlap::Later,
            series_cases::Overlap::Both => Overlap::Both,
            series_cases::Overlap::Skip => Overlap::Skip,
            series_cases::Overlap::Error => Overlap::Error,
        },
        ..PRE_TRANSITION
    };
    let given = Given {
        master: of.master.map(|master| master.text),
        attached: of.master.and_then(|master| master.attached),
        cancelled: of.master.is_some_and(|master| master.cancelled),
        overrides: &overrides,
        zone: zones.as_ref(),
        policy,
    };
    let Some(both) = Both::build(&given) else {
        return;
    };
    let near = both.question(&case.ask);
    if let Some(bytes) = bytes {
        both.ask(bytes, near);
    }
}

impl Both {
    /// The question of a case. Returns a time of it. A set is left to `ask`.
    fn question(&self, question: &Question) -> i64 {
        let ask = |from: &str, to: &str, items| Ask {
            from: (unix(from), 0),
            to: (unix(to), 0),
            items,
        };
        match *question {
            Question::Within(_, question) => return self.question(question),
            Question::Overlap(from, to, items, last) => {
                let last = last.map(|(start, key)| (unix(start), unix(key)));
                self.items(&ask(from, to, items), last);
                return unix(from);
            }
            Question::Starts(from, to, items, last) => {
                self.starts(&ask(from, to, items), last.map(unix));
                return unix(from);
            }
            Question::Next(t) => {
                self.next(unix(t));
                return unix(t);
            }
            Question::Matches(t) => {
                self.matches(unix(t));
                return unix(t);
            }
            Question::InSet { from, .. } => return unix(from),
            Question::Unmatched | Question::Build => self.unmatched(),
            Question::Items => {
                let all = ask("00010101T000000Z", "99991231T235959Z", 65_536);
                self.items(&all, None);
            }
        }
        // The first start, if there is one.
        match self.engine.next(at(FIRST), WORK) {
            Ok(Next::At(t)) => t.unix_seconds(),
            _ => unix("20240310T070000Z"),
        }
    }
}

fuzz_target!(|data: &[u8]| {
    let mut bytes = Bytes(data);
    if bytes.below(4) < 3 {
        return made(&mut bytes);
    }
    let (first, more) = (usize::from(bytes.word()), usize::from(bytes.below(16)));
    let all = ALL.iter().flat_map(|part| part.iter()).cycle();
    let mut all = all.skip(first % 1_024);
    // An input that ends here, as the seeds do, asks up to sixteen cases in a row.
    // So a few seeds hold the whole table, and longer inputs stay fast.
    if bytes.0.is_empty() {
        all.by_ref().take(more).for_each(|one| case(one, None));
    }
    case(all.next().unwrap(), Some(&mut bytes));
});
