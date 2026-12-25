//! Runs the hand-derived cases of `set_cases.rs` through the evaluator, in every order.
//! It uses no model.
#[allow(dead_code)]
#[path = "set_cases.rs"]
mod set_cases;

use super::Queries;
use occura::recurrence::temporal::{Calendar, Field, Range as Values, Spec};
use occura::recurrence::{
    Error, Gap, IanaZone, Instant, Next, Occurrences, Overlap, Reason, RecurrenceSet, Schedule,
    Transition, Zone, PRE_TRANSITION,
};
use set_cases::{Ask, Case, Daily, Expect, Fault, Input, Member, Own, Policy, ALL, MADE_UP};
use std::ops::Range;

/// The evaluator has no series before package O4 of design/calendar.md, issue 152. That
/// package removes this list.
const SERIES: &[&str] = &[
    "included-series-fails",
    "excluded-series-fails-at-its-own-override",
    "excluded-series-fails-beside-a-start",
    "excluded-series-has-the-start",
    "included-series-beside-a-failure",
    "series-and-plan-fail",
    "next-with-a-failing-series",
    "overlap-with-a-failing-series",
    "last-second-with-a-series",
    "one-second-more-with-a-series",
];

fn at(text: &str) -> Instant {
    text.parse().unwrap()
}

fn zone(name: &str) -> Zone {
    let Some((_, first, changes)) = MADE_UP.iter().find(|zone| zone.0 == name) else {
        return IanaZone::load(name).unwrap().as_zone();
    };
    let changes = changes.iter().map(|&(t, offset)| Transition {
        at: at(t),
        offset: offset as i32,
    });
    let changes: Vec<_> = changes.collect();
    Zone::new(name, "1", *first as i32, &changes).unwrap()
}

fn policy(of: Policy) -> occura::recurrence::Policy {
    match of {
        Policy::Default => PRE_TRANSITION,
        Policy::Both => occura::recurrence::Policy {
            overlap: Overlap::Both,
            ..PRE_TRANSITION
        },
        Policy::Strict => occura::recurrence::Policy {
            gap: Gap::Error,
            overlap: Overlap::Error,
            ..PRE_TRANSITION
        },
    }
}

fn fault(of: Fault) -> Error {
    let reason = |name| match name {
        "Cursor" => Reason::Cursor,
        "RangeOrPageSize" => Reason::RangeOrPageSize,
        "CronBackwardChange" => Reason::CronBackwardChange,
        "Property" => Reason::Property,
        other => panic!("the reason {other} is new here"),
    };
    match of {
        Fault::BudgetExceeded => Error::BudgetExceeded,
        Fault::MissingTime => Error::MissingTime,
        Fault::RepeatedTime => Error::RepeatedTime,
        Fault::OutOfRange => Error::OutOfRange,
        Fault::Invalid(name) => Error::Invalid(reason(name)),
        Fault::Unsupported(name) => Error::Unsupported(reason(name)),
        Fault::MissingZone => Error::MissingZone,
        Fault::InputLimit => Error::InputLimit,
        Fault::Unsynchronized => Error::Unsynchronized,
    }
}

struct Caller(Own);

impl Caller {
    /// "It goes through them in ascending order. At a start it stops with that start,
    /// and at a fault it fails."
    fn first(
        &self,
        inside: impl Fn(Instant) -> bool,
        work: usize,
    ) -> Result<Option<Instant>, Error> {
        if work < self.0.needs {
            return Err(Error::BudgetExceeded);
        }
        let starts = self.0.starts.iter().map(|t| (at(t), None));
        let faults = self.0.faults.iter().map(|&(t, of)| (at(t), Some(of)));
        let all = starts.chain(faults).filter(|found| inside(found.0));
        match all.min_by_key(|found| found.0) {
            Some((_, Some(of))) => Err(fault(of)),
            found => Ok(found.map(|found| found.0)),
        }
    }
}

impl Occurrences for Caller {
    fn next(&self, after: Instant, work: usize) -> Result<Next, Error> {
        let first = self.first(|t| t > after, work)?;
        Ok(first.map_or(Next::Exhausted, Next::At))
    }
    fn matches(&self, t: Instant, work: usize) -> Result<bool, Error> {
        Ok(self.first(|one| one == t, work)?.is_some())
    }
    fn first_in(&self, window: Range<Instant>, work: usize) -> Result<Option<Instant>, Error> {
        self.first(|t| window.contains(&t), work)
    }
}

fn calendar(&(hour, minute): &Daily) -> Calendar {
    let value = |n| [Values::value(n as i32)];
    let daily = Calendar::daily().with(Field::Hour, &value(hour)).unwrap();
    daily.with(Field::Minute, &value(minute)).unwrap()
}

/// `None` if a member is a series.
fn set(members: &[Member]) -> Option<RecurrenceSet> {
    let mut out = RecurrenceSet::new();
    for member in members {
        macro_rules! add {
            ($plan:expr) => {
                match member.included {
                    true => out.include($plan),
                    false => out.exclude($plan),
                }
            };
        }
        out = match member.input {
            Input::Text(text, name, of) => {
                let schedule = Schedule::parse(text).unwrap();
                let plan = match schedule.compile() {
                    Err(Error::MissingZone) => schedule.compile_in(zone(name), policy(of)),
                    utc => utc,
                };
                add!(plan.unwrap())
            }
            Input::Set(members) => add!(set(members)?),
            Input::Series(..) => return None,
            Input::Spec(name, of, calendars, excluded) => {
                let mut spec = Spec::new();
                for of in calendars {
                    spec = spec.calendar(calendar(of)).unwrap();
                }
                for of in excluded {
                    spec = spec.exclude(calendar(of)).unwrap();
                }
                add!(spec.compile_in(zone(name), Some(policy(of))).unwrap())
            }
            Input::Own(own) => add!(Caller(own)),
        };
    }
    Some(out)
}

/// The answer in the form of the table.
fn wrong(case: &Case, set: &RecurrenceSet) -> Option<String> {
    let seconds = |t: &str| at(t).unix_seconds();
    let window = |from, to| seconds(from)..seconds(to);
    let ask = match case.ask {
        Ask::Matches(t) => super::Ask::Matches(seconds(t)),
        Ask::Next(t) => super::Ask::Next(seconds(t)),
        Ask::Between(from, to, size, after) => {
            super::Ask::Between(window(from, to), after.map(seconds), size)
        }
        Ask::Overlapping(from, to, size, after) => {
            super::Ask::Overlapping(window(from, to), after.map(seconds), size)
        }
    };
    let got = set.ask(&ask, case.work);
    let more = |more: Option<&str>| more.map(at);
    let same = match (&got, case.expect) {
        (Ok(super::Answer::Is(got)), Expect::Is(is)) => *got == is,
        (Ok(super::Answer::Next(got)), Expect::Found(t)) => *got == Next::At(at(t)),
        (Ok(super::Answer::Starts(page)), Expect::Starts(starts, last)) => {
            let starts = starts.iter().map(|t| at(t));
            page.items.iter().copied().eq(starts) && page.more == more(last)
        }
        (Ok(super::Answer::Items(page)), Expect::Items(items, last)) => {
            let got = page.items().iter().map(|item| (item.start(), item.end()));
            got.eq(items.iter().map(|item| (at(item.0), at(item.1))))
                && page.more() == more(last).map(|t| (t, t))
        }
        (Err(got), Expect::Fails(of)) => *got == fault(of),
        _ => false,
    };
    let (name, why, expect) = (case.name, case.why, case.expect);
    (!same).then(|| format!("{name}: {why}\n  by hand   {expect:?}\n  evaluator {got:?}"))
}

#[test]
fn hand_cases_in_every_order() {
    let (mut faults, mut left) = (vec![], vec![]);
    for case in ALL.iter().flat_map(|part| part.iter()) {
        for order in set_cases::orders(case.members) {
            match set(&order) {
                Some(set) => {
                    let wrong = wrong(case, &set);
                    faults.extend(wrong.map(|wrong| format!("{wrong}\n  {order:?}")));
                }
                None if left.last() == Some(&case.name) => {}
                None => left.push(case.name),
            }
        }
    }
    assert!(faults.is_empty(), "{}", faults.join("\n"));
    assert_eq!(left, SERIES, "the cases that the evaluator cannot run");
}
