//! Runs the hand-derived cases of `set_cases.rs` through the models of plans and
//! series. It never calls Occura. The file that includes this one names the model in
//! `plans` and says how a fragment and a series become a member of a set. The set itself
//! is that of `duration_reference.rs` for both.
#[allow(dead_code)]
#[path = "set_cases.rs"]
mod set_cases;

use super::plans::{
    self, Answer, Faults, Fold, Gap, Given, Page, Side, Source, Window, Zone, PRE_TRANSITION,
};
pub use set_cases::Input;
use set_cases::{Ask, Case, Expect, Own, Policy, ALL, AMPLE, MADE_UP};
use std::collections::BTreeMap;

/// Why a model cannot run a case.
pub const NO_WORK: &str = "It is about what a query spends, and no model counts work.";
pub const NO_SPEC: &str = "A member is a Temporal plan, which temporal.rs runs.";

type Made = Result<Source, &'static str>;
type Make<'a> = &'a dyn Fn(Input, &Zone, plans::Policy) -> Made;

fn instant(text: &str) -> i64 {
    let time = chrono::NaiveDateTime::parse_from_str(text, "%Y%m%dT%H%M%SZ");
    time.unwrap().and_utc().timestamp()
}

fn zone(name: &str) -> Zone {
    match MADE_UP.iter().find(|zone| zone.0 == name) {
        Some((name, first, changes)) => {
            let changes: Vec<_> = changes.iter().map(|&(at, to)| (instant(at), to)).collect();
            Zone::table(name, *first, &changes)
        }
        None if name == "UTC" => Zone::utc(),
        None => Zone::load(name),
    }
}

fn policy(policy: Policy) -> plans::Policy {
    match policy {
        Policy::Default => PRE_TRANSITION,
        Policy::Both => plans::Policy {
            fold: Fold::Both,
            ..PRE_TRANSITION
        },
        Policy::Strict => plans::Policy {
            gap: Gap::Reject,
            fold: Fold::Reject,
        },
    }
}

/// The status is that of the table "Status codes" in docs/host.md, and the reason is
/// looked up in the table "Reason codes".
fn fault(fault: set_cases::Fault) -> plans::Fault {
    use plans::Fault as Of;
    let coded = |status, reason: &str| {
        let name = format!("| `{reason}` |");
        let mut rows = include_str!("../docs/host.md").lines();
        let row = rows.find(|row| row.contains(&name)).expect(reason);
        Of::Coded(
            status,
            row.split('|').nth(1).unwrap().trim().parse().unwrap(),
        )
    };
    match fault {
        set_cases::Fault::BudgetExceeded => Of::BudgetExceeded,
        set_cases::Fault::MissingTime => Of::MissingTime,
        set_cases::Fault::RepeatedTime => Of::RepeatedTime,
        set_cases::Fault::OutOfRange => Of::OutOfRange,
        set_cases::Fault::InputLimit => Of::InputLimit,
        set_cases::Fault::Unsynchronized => Of::Unsynchronized,
        set_cases::Fault::MissingZone => Of::Coded(5, 0),
        set_cases::Fault::Invalid(reason) => coded(3, reason),
        set_cases::Fault::Unsupported(reason) => coded(4, reason),
    }
}

/// A type of the caller that needs more than any budget here.
#[derive(Debug)]
struct Endless;

impl plans::Member for Endless {
    fn matches(&self, _: i64) -> Result<bool, Faults> {
        Err([plans::Fault::BudgetExceeded].into())
    }

    fn first(&self, _: plans::Ask) -> Result<Option<(i64, i64)>, Faults> {
        Err([plans::Fault::BudgetExceeded].into())
    }

    fn occurrences(&self, _: i64) -> BTreeMap<i64, i64> {
        BTreeMap::new()
    }
}

fn own(own: Own) -> Source {
    if own.needs > AMPLE {
        return Source::Own(Box::new(Endless));
    }
    let fails = own.faults.iter();
    Source::Own(Box::new(Given {
        starts: own.starts.iter().map(|text| instant(text)).collect(),
        fails: fails.map(|&(at, of)| (instant(at), fault(of))).collect(),
    }))
}

fn set(members: &[set_cases::Member], make: Make) -> Made {
    let member = |member: &set_cases::Member| {
        let side = match member.included {
            true => Side::Include,
            false => Side::Exclude,
        };
        let source = match member.input {
            Input::Text(_, name, rule) | Input::Series(_, name, rule, _) => {
                make(member.input, &zone(name), policy(rule))
            }
            Input::Set(members) => set(members, make),
            Input::Own(given) => Ok(own(given)),
            Input::Spec(..) => Err(NO_SPEC),
        };
        source.map(|source| (side, source))
    };
    let members: Result<Vec<_>, _> = members.iter().map(member).collect();
    members.map(Source::Set)
}

#[derive(Debug, PartialEq)]
enum Got {
    Is(bool),
    Found(Option<i64>),
    /// A page, or the fault of any query.
    Answer(Answer),
}

fn ask(set: &Source, ask: Ask) -> Got {
    let window = |from, to| Window::whole(instant(from), instant(to));
    match ask {
        Ask::Matches(at) => match set.matches(instant(at)) {
            Ok(is) => Got::Is(is),
            Err(faults) => Got::Answer(faults.into()),
        },
        Ask::Next(after) => match set.next(instant(after)) {
            Ok(found) => Got::Found(found),
            Err(answer) => Got::Answer(answer),
        },
        Ask::Between(from, to, size, cursor) => {
            Got::Answer(set.between(window(from, to), cursor.map(instant), size))
        }
        Ask::Overlapping(from, to, size, cursor) => {
            Got::Answer(set.query(window(from, to), cursor.map(instant), size))
        }
    }
}

fn expected(expect: Expect) -> Got {
    let page = |items: Vec<(&str, &str)>, more: Option<&str>| {
        let items = items.into_iter();
        Got::Answer(Answer::Page(Page {
            items: items.map(|(s, e)| (instant(s), instant(e))).collect(),
            more: more.map(instant),
        }))
    };
    match expect {
        Expect::Is(is) => Got::Is(is),
        Expect::Found(at) => Got::Found(Some(instant(at))),
        // `between` gives each start as its own end.
        Expect::Starts(starts, more) => page(starts.iter().map(|&s| (s, s)).collect(), more),
        Expect::Items(items, more) => page(items.to_vec(), more),
        Expect::Fails(of) => Got::Answer(Answer::Fails(fault(of))),
    }
}

/// Every order of a case. The error is why the model cannot run it, and the value each
/// order in which it differs.
fn run(case: &Case, make: Make) -> Result<Vec<String>, &'static str> {
    if case.work != AMPLE {
        return Err(NO_WORK);
    }
    let want = expected(case.expect);
    let mut wrong = vec![];
    for order in set_cases::orders(case.members) {
        let got = ask(&set(&order, make)?, case.ask);
        if got != want {
            let (name, why) = (case.name, case.why);
            wrong.push(format!(
                "{name}: {why}\n  {order:?}\n  by hand {want:?}\n  model   {got:?}"
            ));
        }
    }
    Ok(wrong)
}

/// Runs every case in every order. `cannot` lists the cases that the model cannot run,
/// with the reason, so that none is left out in silence.
pub fn check(make: Make, cannot: &[(&str, &[&str])]) {
    let (mut wrong, mut left) = (vec![], vec![]);
    for case in ALL.iter().flat_map(|part| part.iter()) {
        match run(case, make) {
            Ok(differs) => wrong.extend(differs),
            Err(reason) => left.push((case.name, reason)),
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let listed = cannot
        .iter()
        .flat_map(|(reason, names)| names.iter().map(move |name| (*name, *reason)));
    let mut listed: Vec<_> = listed.collect();
    left.sort_unstable();
    listed.sort_unstable();
    assert_eq!(left, listed, "the cases that the model cannot run");
}

/// The cases about a budget. No model runs them.
pub const BUDGET: &[&str] = &[
    "two-members-have-the-same-budget",
    "no-member-has-more",
    "the-budget-runs-out-in-one-member",
    "excluded-members-have-the-same-budget",
    "the-budget-runs-out-in-an-excluded-member",
    "the-budget-runs-out-beside-an-excluded-start",
    "fewer-units-than-members",
    "as-many-units-as-members",
    "fewer-units-than-excluded-members",
    "a-settled-step-is-charged-in-full",
    "a-settled-step-is-charged-in-full-one-less",
    "an-inner-set-runs-out",
    "an-inner-set-has-enough",
    "no-charge-for-a-search-at-the-end-of-the-window",
];

/// The cases with a Temporal plan.
pub const TEMPORAL: &[&str] = &[
    "spec-calendar-fails-beside-a-start",
    "spec-label-at-the-start-of-another-calendar",
    "spec-exclusion-label-at-a-start-of-the-spec",
    "spec-exclusion-label-beside-an-excluded-start",
    "spec-exclusion-beside-a-failure",
    "spec-exclusion-fails",
    "spec-page-with-an-excluded-start",
    "spec-page-with-a-failing-calendar",
];
