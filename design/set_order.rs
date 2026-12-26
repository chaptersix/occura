//! The order of the members of a set, and of the lists of a Temporal spec, changes
//! nothing. See "When a member of a set fails" and "The budget of a step" in
//! docs/engine.md, and "Queries and work" in docs/temporal.md.
//!
//! No model is needed. Each query is asked in every order, and all orders must give
//! one answer or one fault, and need one least budget. An evaluator that is wrong in
//! the same way in every order passes here. The hand-derived cases of `set_cases.rs`,
//! which `set_evaluator.rs` runs, and the models in the targets `durations` and
//! `temporal` find that.
#[allow(dead_code)]
mod kit;
mod set_evaluator;

use occura::recurrence::cron::{Cron, Dialect};
use occura::recurrence::temporal::{
    Calendar, CronString, Field, Interval, Range as Values, Spec, SpecPlan,
};
use occura::recurrence::{
    Error, Gap, IanaZone, Instant, Length, Limits, Next, Occurrences, Overlap, Page, Policy,
    Reason, RecurrenceSet, Schedule, Spans, Transition, Zone, LITERAL_CLOCK, PRE_TRANSITION,
};
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::TestRunner;
use std::ops::Range;

const DAY: i64 = 86_400;
const QUARTER: i64 = 900;
/// The last supported second.
const LAST: i64 = 253_402_300_799;
/// Enough for every answer of a set whose exclusions leave something. Where they
/// leave nothing, `BudgetExceeded` is the outcome that all orders must have.
const AMPLE: usize = 1 << 10;

fn at(text: &str) -> i64 {
    text.parse::<Instant>().unwrap().unix_seconds()
}

fn inst(t: i64) -> Instant {
    kit::instant(t.min(LAST))
}

// ---------------------------------------------------------------- places and zones

/// An instant, and zones that change near it. Members of one case share the place, so
/// that one fails where another has a start.
struct Place {
    near: &'static str,
    zones: &'static [&'static str],
}

const PLACES: [Place; 5] = [
    Place {
        near: "20240310T070000Z",
        zones: &["America/New_York", "Test/Fold", "Test/ThreeBack", "UTC"],
    },
    Place {
        near: "20241103T060000Z",
        zones: &["America/New_York", "UTC"],
    },
    // A missing and a repeated label can both have this instant in their spans.
    Place {
        near: "20240311T070000Z",
        zones: &["Test/GapFold", "Test/FoldGap", "UTC"],
    },
    Place {
        near: "99991231T230000Z",
        zones: &["Test/LastGap", "Test/LastFold", "UTC"],
    },
    // Temporal specs end with the year 2100.
    Place {
        near: "20250309T070000Z",
        zones: &["America/New_York", "UTC"],
    },
];

/// Name, first offset in hours, and each change with the offset from it on.
type MadeUp = (&'static str, i32, &'static [(&'static str, i32)]);
const MADE_UP: [MadeUp; 6] = [
    ("Test/Fold", -4, &[("20240310T070000Z", -5)]),
    ("Test/ThreeBack", -4, &[("20240310T070000Z", -7)]),
    (
        "Test/GapFold",
        -23,
        &[("20240310T070000Z", 23), ("20240312T070000Z", -23)],
    ),
    (
        "Test/FoldGap",
        23,
        &[("20240310T070000Z", -23), ("20240312T070000Z", 23)],
    ),
    ("Test/LastGap", -5, &[("99991231T230000Z", -4)]),
    ("Test/LastFold", -4, &[("99991231T233000Z", -5)]),
];

fn zone(name: &str) -> Zone {
    let Some((_, first, changes)) = MADE_UP.iter().find(|zone| zone.0 == name) else {
        return IanaZone::load(name).unwrap().as_zone();
    };
    let changes: Vec<_> = changes
        .iter()
        .map(|&(t, hours)| Transition {
            at: t.parse().unwrap(),
            offset: hours * 3_600,
        })
        .collect();
    Zone::new(name, "1", first * 3_600, &changes).unwrap()
}

/// The offsets that a zone has near the place, without a repeat.
fn offsets(name: &str, near: i64) -> Vec<i64> {
    match MADE_UP.iter().find(|zone| zone.0 == name) {
        Some((_, first, changes)) => {
            let all = changes.iter().map(|change| change.1);
            let mut all: Vec<_> = [*first].into_iter().chain(all).collect();
            all.dedup();
            all.into_iter().map(|h| i64::from(h) * 3_600).collect()
        }
        None if name == "UTC" => vec![0],
        None => vec![kit::offset(name, near - 1), kit::offset(name, near)],
    }
}

#[derive(Clone, Copy, Debug)]
enum Choice {
    Strict,
    /// Only a missing label fails.
    GapError,
    Shift,
    Literal,
}

fn policy(of: Choice) -> Policy {
    match of {
        Choice::Strict => Policy {
            gap: Gap::Error,
            overlap: Overlap::Error,
            ..PRE_TRANSITION
        },
        Choice::GapError => Policy {
            gap: Gap::Error,
            ..LITERAL_CLOCK
        },
        Choice::Shift => PRE_TRANSITION,
        Choice::Literal => LITERAL_CLOCK,
    }
}

// ---------------------------------------------------------------- members

/// A local time of day near the place: the quarter of an hour, counted from it, and
/// which of the offsets of the zone reads it.
type Clock = (i64, usize);

#[derive(Clone, Debug)]
enum Member {
    Rule {
        zone: usize,
        policy: Choice,
        clock: Clock,
        days_before: i64,
        rule: &'static str,
        length: Option<&'static str>,
    },
    Cron {
        zone: usize,
        /// `None` is the default of the dialect, Vixie cron.
        policy: Option<Choice>,
        clock: Clock,
        hourly: bool,
        lasting: Option<i64>,
    },
    Spec(SpecCase),
    /// A type of the caller, which fails at some instants and needs some budget.
    Own(Own),
    Set(Vec<(bool, Member)>),
}

#[derive(Clone, Debug, Default)]
struct SpecCase {
    zone: usize,
    policy: Option<Choice>,
    calendars: Vec<Clock>,
    crons: Vec<Clock>,
    /// Quarters of an hour, and a phase of so many.
    intervals: Vec<(u64, u64)>,
    exclusions: Vec<Clock>,
    /// Seconds after the place.
    start: Option<i64>,
    end: Option<i64>,
    lasting: Option<i64>,
}

/// It goes through the instants of a question in ascending order, and stops at the first
/// that is a start or a fault. An instant that is both is a fault.
#[derive(Clone, Debug)]
struct Own {
    /// In seconds after the place.
    starts: Vec<i64>,
    faults: Vec<(i64, usize)>,
    needs: usize,
    near: i64,
}

const FAULTS: [Error; 10] = [
    Error::MissingTime,
    Error::RepeatedTime,
    Error::OutOfRange,
    Error::Invalid(Reason::Cursor),
    Error::Invalid(Reason::RangeOrPageSize),
    Error::Unsupported(Reason::CronBackwardChange),
    Error::Unsupported(Reason::NonAsciiRule),
    Error::Unsupported(Reason::ExistingLength),
    Error::MissingZone,
    Error::Unsynchronized,
];

impl Own {
    fn first(&self, from: i64, to: i64, work: usize) -> Result<Option<Instant>, Error> {
        if work < self.needs {
            return Err(Error::BudgetExceeded);
        }
        let inside = |t: &i64| (from..to).contains(t) && *t <= LAST;
        let start = self.starts.iter().map(|t| t + self.near).filter(inside);
        let fault = self.faults.iter().map(|f| (f.0 + self.near, f.1));
        let fault = fault.filter(|f| inside(&f.0)).min();
        let start = start.min();
        match fault {
            Some((t, which)) if start.is_none_or(|start| t <= start) => Err(FAULTS[which].clone()),
            _ => Ok(start.map(inst)),
        }
    }
}

impl Occurrences for Own {
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        let first = self.first(after.unix_seconds() + 1, LAST + 1, work)?;
        Ok(first.map_or(Next::Exhausted, Next::At))
    }
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        let t = t.unix_seconds();
        Ok(self.first(t, t + 1, work)?.is_some())
    }
    fn first_in(&self, window: Range<Instant>, work: usize) -> Result<Option<Instant>, Error> {
        self.first(window.start.unix_seconds(), window.end.unix_seconds(), work)
    }
}

fn civil(label: i64) -> chrono::NaiveDateTime {
    let time = chrono::DateTime::from_timestamp(label, 0).unwrap();
    time.naive_utc()
}

fn seconds(length: i64) -> Length {
    Length::exact(length as u64)
}

impl Place {
    fn at(&self) -> i64 {
        at(self.near)
    }
    fn zone(&self, pick: usize) -> &'static str {
        self.zones[pick % self.zones.len()]
    }
    /// The reading of a zone at a clock near the place, in a supported year.
    fn label(&self, zone: usize, (quarters, offset): Clock) -> i64 {
        let offsets = offsets(self.zone(zone), self.at());
        let label = self.at() + quarters * QUARTER + offsets[offset % offsets.len()];
        if label > LAST {
            label - DAY
        } else {
            label
        }
    }

    fn spec(&self, of: &SpecCase) -> SpecPlan {
        let clock = |clock: &Clock| civil(self.label(of.zone, *clock));
        let calendar = |c: &Clock| {
            let part = |pattern: &str| {
                let text = clock(c).format(pattern).to_string();
                [Values::value(text.parse().unwrap())]
            };
            let daily = Calendar::daily().with(Field::Hour, &part("%H")).unwrap();
            daily.with(Field::Minute, &part("%M")).unwrap()
        };
        let mut spec = Spec::new();
        for c in &of.calendars {
            spec = spec.calendar(calendar(c)).unwrap();
        }
        for c in &of.crons {
            let text = clock(c).format("%M %H * * *").to_string();
            spec = spec.cron_string(CronString::parse(&text).unwrap()).unwrap();
        }
        for &(every, phase) in &of.intervals {
            let [every, phase] = [every, phase % every].map(|n| n * QUARTER as u64);
            spec = spec.interval(Interval::new(every, phase).unwrap()).unwrap();
        }
        for c in &of.exclusions {
            spec = spec.exclude(calendar(c)).unwrap();
        }
        if let Some(t) = of.start {
            spec = spec.starting(inst(self.at() + t));
        }
        if let Some(t) = of.end {
            spec = spec.ending(inst(self.at() + t));
        }
        let plan = spec.compile_in(zone(self.zone(of.zone)), of.policy.map(policy));
        let plan = plan.unwrap();
        match of.lasting {
            Some(length) => plan.lasting(seconds(length)).unwrap(),
            None => plan,
        }
    }

    fn add(&self, set: RecurrenceSet, included: bool, member: &Member) -> RecurrenceSet {
        macro_rules! add {
            ($plan:expr) => {
                if included {
                    set.include($plan)
                } else {
                    set.exclude($plan)
                }
            };
        }
        match member {
            Member::Rule {
                zone: name,
                policy: of,
                clock,
                days_before,
                rule,
                length,
            } => {
                let start = civil(self.label(*name, *clock) - days_before * DAY);
                let name = self.zone(*name);
                let length = length.map_or(String::new(), |l| format!("\nDURATION:{l}"));
                let start = start.format("%Y%m%dT%H%M%S");
                let text = format!("DTSTART;TZID={name}:{start}{length}{rule}");
                let schedule = Schedule::parse(&text).unwrap();
                match schedule.compile_in(zone(name), policy(*of)) {
                    Ok(plan) => add!(plan),
                    // The start itself is rejected.
                    Err(Error::MissingTime | Error::RepeatedTime | Error::OutOfRange) => set,
                    Err(e) => panic!("{text}: {e:?}"),
                }
            }
            Member::Cron {
                zone: name,
                policy: of,
                clock,
                hourly,
                lasting,
            } => {
                let label = civil(self.label(*name, *clock));
                let form = if *hourly { "%M * * * *" } else { "%M %H * * *" };
                let text = label.format(form).to_string();
                let cron = Cron::parse(Dialect::Vixie, &text).unwrap();
                let plan = cron.compile_in(zone(self.zone(*name)), of.map(policy));
                let plan = plan.unwrap();
                match lasting {
                    Some(length) => add!(plan.lasting(seconds(*length)).unwrap()),
                    None => add!(plan),
                }
            }
            Member::Spec(spec) => add!(self.spec(spec)),
            Member::Own(own) => add!(Own {
                near: self.at(),
                ..own.clone()
            }),
            Member::Set(members) => add!(self.set(members)),
        }
    }

    fn set(&self, members: &[(bool, Member)]) -> RecurrenceSet {
        let members = members.iter();
        members.fold(RecurrenceSet::new(), |set, (included, member)| {
            self.add(set, *included, member)
        })
    }
}

// ---------------------------------------------------------------- orders

fn permutations<T: Clone>(list: &[T]) -> Vec<Vec<T>> {
    let mut out = vec![vec![]];
    for item in list {
        let longer = |order: &Vec<T>| {
            let order = order.clone();
            let item = item.clone();
            (0..=order.len())
                .map(move |i| [&order[..i], std::slice::from_ref(&item), &order[i..]].concat())
        };
        out = out.iter().flat_map(longer).collect();
    }
    out
}

fn turned<T: Clone>(list: &[T]) -> Vec<T> {
    list.iter().rev().cloned().collect()
}

impl SpecCase {
    fn turned(&self) -> Self {
        Self {
            calendars: turned(&self.calendars),
            crons: turned(&self.crons),
            intervals: turned(&self.intervals),
            exclusions: turned(&self.exclusions),
            ..self.clone()
        }
    }
    /// Every order of the calendars and, apart from them, of the exclusions. Cron strings
    /// and intervals turn with each of them.
    fn orders(&self) -> Vec<Self> {
        let calendars = permutations(&self.calendars).into_iter();
        let calendars = calendars.enumerate().map(|(i, calendars)| Self {
            calendars,
            ..if i % 2 == 0 {
                self.clone()
            } else {
                self.turned()
            }
        });
        let exclusions = permutations(&self.exclusions).into_iter();
        let exclusions = exclusions.map(|exclusions| Self {
            exclusions,
            ..self.clone()
        });
        calendars.chain(exclusions).collect()
    }
}

/// The same member with the members inside it in another order.
fn inside(member: &Member) -> Member {
    match member {
        Member::Spec(spec) => Member::Spec(spec.turned()),
        Member::Set(members) => Member::Set(
            members
                .iter()
                .rev()
                .map(|(included, member)| (*included, inside(member)))
                .collect(),
        ),
        other => other.clone(),
    }
}

type Members = Vec<(bool, Member)>;

/// Every order of the members, each with the two orders inside them.
fn orders(members: &Members) -> Vec<Members> {
    let mut out = permutations(members);
    let other = |order: &Members| order.iter().map(|m| (m.0, inside(&m.1))).collect();
    let others: Vec<Members> = out.iter().map(other).collect();
    out.extend(others);
    out
}

// ---------------------------------------------------------------- queries

#[derive(Clone, Debug)]
enum Ask {
    Matches(i64),
    Next(i64),
    /// `between` or, with a cursor, `resume`.
    Between(Range<i64>, Option<i64>, usize),
    Overlapping(Range<i64>, Option<i64>, usize),
}

#[derive(Debug, PartialEq)]
enum Answer {
    Is(bool),
    Next(Next),
    Starts(Page),
    Items(Spans),
}

trait Queries {
    fn ask(&self, ask: &Ask, work: usize) -> Result<Answer, Error>;
}

macro_rules! queries {
    ($($plan:ty),+) => {$(
        impl Queries for $plan {
            fn ask(&self, ask: &Ask, work: usize) -> Result<Answer, Error> {
                let window = |w: &Range<i64>| inst(w.start)..inst(w.end);
                match ask {
                    Ask::Matches(t) => self.matches(inst(*t), work).map(Answer::Is),
                    Ask::Next(t) => self.next(inst(*t), work).map(Answer::Next),
                    Ask::Between(w, after, items) => {
                        let limits = Limits { work, items: *items };
                        let page = match after {
                            Some(t) => self.resume(window(w), inst(*t), limits),
                            None => self.between(window(w), limits),
                        };
                        page.map(Answer::Starts)
                    }
                    Ask::Overlapping(w, after, items) => {
                        let limits = Limits { work, items: *items };
                        let page = match after {
                            Some(t) => {
                                let last = (inst(*t), inst(*t));
                                self.resume_overlapping(window(w), last, limits)
                            }
                            None => self.overlapping(window(w), limits),
                        };
                        page.map(Answer::Items)
                    }
                }
            }
        }
    )+};
}
queries!(RecurrenceSet, SpecPlan);

/// The least budget that gives another outcome than `BudgetExceeded`, if `AMPLE` does.
/// It relies on the second promise of "What work promises".
fn least(plan: &dyn Queries, ask: &Ask) -> Option<usize> {
    let short = |work| plan.ask(ask, work) == Err(Error::BudgetExceeded);
    if short(AMPLE) {
        return None;
    }
    let (mut low, mut high) = (0, AMPLE);
    while low < high {
        let middle = (low + high) / 2;
        if short(middle) {
            low = middle + 1;
        } else {
            high = middle;
        }
    }
    Some(low)
}

/// One outcome and one least budget for each question.
fn agree(plans: &[impl Queries], asks: &[Ask]) -> Result<(), String> {
    let first = &plans[0];
    for ask in asks {
        let outcome = first.ask(ask, AMPLE);
        let least = least(first, ask);
        for (i, plan) in plans.iter().enumerate() {
            let other = plan.ask(ask, AMPLE);
            if other != outcome {
                return Err(format!("{ask:?}: {outcome:?}, and in order {i} {other:?}"));
            }
            let Some(least) = least else { continue };
            let at_least = plan.ask(ask, least);
            if at_least != outcome {
                return Err(format!(
                    "{ask:?}: {least} units give {outcome:?}, and in order {i} {at_least:?}"
                ));
            }
            if least > 0 {
                let less = plan.ask(ask, least - 1);
                if less != Err(Error::BudgetExceeded) {
                    return Err(format!(
                        "{ask:?}: the least budget is {least}, and in order {i} it is less"
                    ));
                }
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------- generators

fn clock() -> impl Strategy<Value = Clock> {
    (-8..=8i64, 0..3usize)
}

fn choice() -> impl Strategy<Value = Choice> {
    prop_oneof![
        5 => Just(Choice::Strict),
        1 => Just(Choice::GapError),
        1 => Just(Choice::Shift),
        1 => Just(Choice::Literal),
    ]
}

/// Seconds from the place: a quarter of an hour, or a second beside it.
fn moment() -> impl Strategy<Value = i64> {
    (
        -8..=8i64,
        prop_oneof![4 => Just(0), 1 => Just(-1), 2 => Just(1)],
    )
        .prop_map(|(quarters, beside)| quarters * QUARTER + beside)
}

fn rule() -> impl Strategy<Value = Member> {
    // Every rule ends, so that no exclusion makes a query walk to the year 9999.
    let rule = prop_oneof![
        Just(""),
        Just("\nRRULE:FREQ=DAILY;COUNT=6"),
        Just("\nRRULE:FREQ=HOURLY;COUNT=60"),
        Just("\nRRULE:FREQ=MINUTELY;INTERVAL=15;COUNT=240"),
    ];
    let length = prop_oneof![
        2 => Just(None),
        1 => Just(Some("PT1H")),
        1 => Just(Some("PT3H")),
        1 => Just(Some("P1D")),
    ];
    (0..4usize, choice(), clock(), 0..=2i64, rule, length).prop_map(
        |(zone, policy, clock, days_before, rule, length)| Member::Rule {
            zone,
            policy,
            clock,
            days_before,
            rule,
            length,
        },
    )
}

fn lasting() -> impl Strategy<Value = Option<i64>> {
    prop::option::of(prop_oneof![Just(1), Just(3_600), Just(3 * 3_600)])
}

fn cron() -> impl Strategy<Value = Member> {
    let policy = prop::option::of(choice());
    (0..4usize, policy, clock(), any::<bool>(), lasting()).prop_map(
        |(zone, policy, clock, hourly, lasting)| Member::Cron {
            zone,
            policy,
            clock,
            hourly,
            lasting,
        },
    )
}

fn spec() -> impl Strategy<Value = SpecCase> {
    use prop::collection::vec;
    let end = prop_oneof![
        3 => Just(3 * DAY),
        1 => moment(),
    ];
    (
        (0..4usize, prop::option::weighted(0.8, choice())),
        (vec(clock(), 0..4), vec(clock(), 0..2)),
        vec((1..=12u64, 0..12u64), 0..2),
        vec(clock(), 0..4),
        (prop::option::weighted(0.2, moment()), end, lasting()),
    )
        .prop_map(
            |((zone, policy), (calendars, crons), intervals, exclusions, (start, end, lasting))| {
                SpecCase {
                    zone,
                    policy,
                    calendars,
                    crons,
                    intervals,
                    exclusions,
                    start,
                    end: Some(end),
                    lasting,
                }
            },
        )
}

fn own() -> impl Strategy<Value = Member> {
    use prop::collection::vec;
    let needs = prop_oneof![
        4 => Just(0),
        4 => 1..=12usize,
        1 => Just(usize::MAX),
    ];
    let faults = vec((moment(), 0..FAULTS.len()), 0..3);
    (vec(moment(), 0..4), faults, needs).prop_map(|(starts, faults, needs)| {
        Member::Own(Own {
            starts,
            faults,
            needs,
            near: 0,
        })
    })
}

fn member() -> impl Strategy<Value = Member> {
    let leaf = prop_oneof![
        3 => rule(),
        2 => cron(),
        2 => spec().prop_map(Member::Spec),
        2 => own(),
    ];
    leaf.prop_recursive(2, 6, 3, |inner| {
        prop::collection::vec((prop::bool::weighted(0.7), inner), 1..4).prop_map(Member::Set)
    })
}

fn members() -> impl Strategy<Value = Members> {
    let more = prop::collection::vec((prop::bool::weighted(0.5), member()), 1..4);
    (member(), more).prop_map(|(first, more)| [vec![(true, first)], more].concat())
}

/// Questions in seconds after the place.
fn asks() -> impl Strategy<Value = Vec<Ask>> {
    let window = (moment(), moment(), 0..4u8).prop_map(|(a, b, wide)| {
        let (from, to) = (a.min(b), a.max(b));
        match wide {
            // The end of the window is the last second after a start.
            0 | 1 => from..to + 1,
            2 => from - DAY..to + 1,
            _ => from..to + 2 * DAY,
        }
    });
    let page = (window, prop::option::of(moment()), 1..=3usize);
    let page = page.prop_map(|(window, after, items)| {
        let after = after.filter(|t| window.contains(t));
        (window, after, items)
    });
    let page = page.boxed();
    let one = prop_oneof![
        3 => moment().prop_map(Ask::Matches),
        2 => moment().prop_map(Ask::Next),
        2 => page.clone().prop_map(|(w, after, items)| Ask::Between(w, after, items)),
        2 => page.prop_map(|(w, after, items)| Ask::Overlapping(w, after, items)),
    ];
    prop::collection::vec(one, 12)
}

fn moved(ask: &Ask, near: i64) -> Ask {
    let window = |w: &Range<i64>| (w.start + near).min(LAST)..(w.end + near).min(LAST);
    let cursor = |after: &Option<i64>, w: &Range<i64>| {
        after.map(|t| t + near).filter(|t| window(w).contains(t))
    };
    match ask {
        Ask::Matches(t) => Ask::Matches((t + near).min(LAST)),
        Ask::Next(t) => Ask::Next((t + near).min(LAST)),
        Ask::Between(w, after, items) => Ask::Between(window(w), cursor(after, w), *items),
        Ask::Overlapping(w, after, items) => Ask::Overlapping(window(w), cursor(after, w), *items),
    }
}

// ---------------------------------------------------------------- the properties

fn check_set(place: &Place, members: &Members, asks: &[Ask]) -> Result<(), String> {
    let orders = orders(members);
    let sets: Vec<_> = orders.iter().map(|order| place.set(order)).collect();
    let asks: Vec<_> = asks.iter().map(|ask| moved(ask, place.at())).collect();
    agree(&sets, &asks)
}

fn check_spec(place: &Place, spec: &SpecCase, asks: &[Ask]) -> Result<(), String> {
    let orders = spec.orders();
    let plans: Vec<_> = orders.iter().map(|order| place.spec(order)).collect();
    let asks: Vec<_> = asks.iter().map(|ask| moved(ask, place.at())).collect();
    agree(&plans, &asks)
}

const CASES: u32 = 600;
const SEED: u64 = 0x156_2026_1225;

proptest! {
    #![proptest_config(kit::config(CASES, SEED))]

    #[test]
    fn a_set_does_not_depend_on_the_order_of_its_members(
        place in 0..PLACES.len(),
        members in members(),
        asks in asks(),
    ) {
        let agreed = check_set(&PLACES[place], &members, &asks);
        prop_assert!(agreed.is_ok(), "{}", agreed.unwrap_err());
    }

    #[test]
    fn a_spec_does_not_depend_on_the_order_of_its_lists(
        place in 0..PLACES.len(),
        spec in spec(),
        asks in asks(),
    ) {
        let agreed = check_spec(&PLACES[place], &spec, &asks);
        prop_assert!(agreed.is_ok(), "{}", agreed.unwrap_err());
    }
}

/// The generator has to reach the steps in which an order could matter: at one instant a
/// member fails, and another of the same kind has the start or fails with another fault.
#[test]
fn generated_members_fail_beside_a_start() {
    let mut runner = TestRunner::new(kit::config(CASES, SEED));
    let [mut included, mut excluded, mut faults] = [0; 3];
    for _ in 0..CASES {
        let case = (0..PLACES.len(), members(), asks());
        let (place, members, asks) = case.new_tree(&mut runner).unwrap().current();
        let place = &PLACES[place];
        let instants = asks.iter().filter_map(|ask| match moved(ask, place.at()) {
            Ask::Matches(t) => Some(inst(t)),
            _ => None,
        });
        for t in instants {
            for side in [true, false] {
                let of_side = members.iter().filter(|m| m.0 == side);
                let answers: Vec<_> = of_side
                    .map(|m| place.set(&[(true, m.1.clone())]).matches(t, AMPLE))
                    .collect();
                let has = answers.contains(&Ok(true));
                let mut failed: Vec<_> = answers.into_iter().filter_map(Result::err).collect();
                failed.dedup();
                let beside = has && !failed.is_empty();
                *(if side { &mut included } else { &mut excluded }) += usize::from(beside);
                faults += usize::from(failed.len() > 1);
            }
        }
    }
    println!("{included} included, {excluded} excluded, {faults} with two faults");
    // Another seed or another number of cases has other counts.
    let own = ["PROPTEST_CASES", "PROPTEST_RNG_SEED"];
    if own.iter().any(|name| std::env::var_os(name).is_some()) {
        return;
    }
    assert!(included >= 40 && excluded >= 10 && faults >= 40);
}

// ---------------------------------------------------------------- counterexamples

/// New York, where 02:00 to 03:00 are missing on March 10, 2024 from 07:00Z on.
const SPRING: &Place = &PLACES[0];
const NEW_YORK: usize = 0;
const UTC: usize = 3;
/// March 10 at 06:15Z, counted from 07:00Z.
const SIX_FIFTEEN: i64 = -3 * QUARTER;
/// Local times of that day.
const AT_0115: Clock = (-3, 0);
const AT_0215: Clock = (1, 0);
const AT_0230: Clock = (2, 0);
const AT_0300: Clock = (0, 1);

fn strict(calendars: &[Clock], exclusions: &[Clock]) -> SpecCase {
    SpecCase {
        zone: NEW_YORK,
        policy: Some(Choice::Strict),
        calendars: calendars.to_vec(),
        exclusions: exclusions.to_vec(),
        ..SpecCase::default()
    }
}

/// The exclusion 02:15 fails at 06:15Z, and the exclusion 01:15 has it.
#[test]
fn a_spec_with_an_exclusion_that_fails_beside_one_with_the_start() {
    let spec = strict(&[AT_0115], &[AT_0215, AT_0115]);
    check_spec(SPRING, &spec, &[Ask::Matches(SIX_FIFTEEN)]).unwrap();
}

/// 03:00 is 07:00Z, inside the span of the missing 02:30.
#[test]
fn a_spec_with_a_calendar_that_fails_beside_one_with_the_start() {
    let spec = strict(&[AT_0230, AT_0300], &[]);
    check_spec(SPRING, &spec, &[Ask::Matches(0)]).unwrap();
}

/// The search of 03:00 for a page of one ends at 07:00Z. That of 01:15 has a start before
/// it, which spared the calendar after it some work.
#[test]
fn the_budget_of_a_spec_for_the_overlap_query() {
    let every_day = SpecCase {
        policy: None,
        ..strict(&[AT_0115, AT_0300], &[])
    };
    let day = -DAY..2 * DAY;
    check_spec(SPRING, &every_day, &[Ask::Overlapping(day, None, 1)]).unwrap();
}

fn daily(zone: usize, clock: Clock) -> Member {
    Member::Rule {
        zone,
        policy: Choice::Strict,
        clock,
        days_before: 1,
        rule: "\nRRULE:FREQ=DAILY;COUNT=6",
        length: None,
    }
}

/// 02:30 of New York fails at 07:00Z, and 07:00 of UTC has it.
#[test]
fn a_set_with_a_member_that_fails_beside_one_with_the_start() {
    let [gap, seven] = [daily(NEW_YORK, AT_0230), daily(UTC, (0, 0))];
    for included in [true, false] {
        let members = vec![
            (true, seven.clone()),
            (included, gap.clone()),
            (included, seven.clone()),
        ];
        let asks = [
            Ask::Matches(0),
            Ask::Next(-1),
            Ask::Between(0..1, None, 1),
            Ask::Overlapping(0..1, None, 1),
        ];
        check_set(SPRING, &members, &asks).unwrap();
    }
}

/// One of two members needs a budget that the first to be asked had and the second had not.
#[test]
fn the_budget_of_a_set() {
    let own = |needs| {
        let own = Own {
            starts: vec![0],
            faults: vec![],
            needs,
            near: 0,
        };
        (true, Member::Own(own))
    };
    let asks = [Ask::Matches(0), Ask::Next(-1), Ask::Between(0..1, None, 1)];
    check_set(SPRING, &vec![own(8), own(0)], &asks).unwrap();
}

/// "A reason without a code follows every coded one, in the order in which `Reason` declares
/// them." None is without one. Those of the feature `ical` have the last codes.
#[test]
fn reasons_of_a_calendar_file_come_last() {
    struct Fails(Error);
    impl Occurrences for Fails {
        fn next(&self, _: Instant, _: usize) -> Result<Next, Error> {
            Err(self.0.clone())
        }
        fn matches(&self, _: Instant, _: usize) -> Result<bool, Error> {
            Err(self.0.clone())
        }
        fn first_in(&self, _: Range<Instant>, _: usize) -> Result<Option<Instant>, Error> {
            Err(self.0.clone())
        }
    }
    // Every variant in the order of its declaration, and its code if it has one.
    let declared = include_str!("../src/recurrence/reason.rs");
    let (_, declared) = declared.split_once("\nreasons! {\n").unwrap();
    let names = declared.lines().filter(|line| !line.contains("#["));
    let names = names.filter_map(|line| line.split_once(" = \""));
    let names: Vec<_> = names.map(|(name, _)| name.trim()).collect();
    let host = include_str!("../docs/host.md");
    let code = |name: &&str| -> Option<u32> {
        let cell = format!("| `{name}` |");
        let row = host.lines().find(|line| line.contains(&cell))?;
        row.split('|').nth(1)?.trim().parse().ok()
    };
    let codes: Vec<_> = names.iter().map(code).collect();
    let coded = codes.iter().take_while(|code| code.is_some()).count();
    assert!(codes[..coded].is_sorted());
    assert!(codes[coded..].iter().all(Option::is_none));
    assert!(names[coded..].iter().all(|name| name.starts_with("Ical")));

    // The last reason of the other features, and three of `ical`.
    let order = [
        Reason::ExistingLength,
        Reason::IcalStructure,
        Reason::IcalVersion,
        Reason::IcalMaster,
    ];
    let place = |reason: &Reason| {
        let name = format!("{reason:?}");
        names.iter().position(|one| *one == name).unwrap()
    };
    assert_eq!(coded, names.len());
    assert!(names[place(&order[0]) + 1..]
        .iter()
        .all(|name| name.starts_with("Ical")));
    assert!(order.iter().map(place).is_sorted());
    for (i, first) in order.iter().enumerate() {
        for second in &order[i + 1..] {
            for of in [Error::Invalid, Error::Unsupported] {
                let pair = [of(*first), of(*second)];
                for [a, b] in [[0, 1], [1, 0]] {
                    let set = RecurrenceSet::new();
                    let set = set.include(Fails(pair[a].clone()));
                    let set = set.include(Fails(pair[b].clone()));
                    assert_eq!(set.matches(inst(0), 9), Err(pair[0].clone()));
                }
            }
        }
    }
}
