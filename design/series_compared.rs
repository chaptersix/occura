//! The hand-derived cases for a series against the independent model.
//!
//! The cases, `series_cases.rs`, and the model, `series_reference.rs`, have
//! different authors, and this comparison a third. Nothing here uses Occura.
//! A case that differs is reported and decided by the profile. Never change an
//! expected value, the model or a pinned count only to make this pass.
//!
//! What the comparison cannot see:
//!
//! * The model counts no work. For a case that expects `BudgetExceeded` only the
//!   building is compared. For any other question with a budget the answer is
//!   compared, and not that the budget suffices.
//! * The model has one `Invalid` for every reason but `Cursor` and
//!   `RangeOrPageSize`, so it cannot confirm `Invalid(Reason::Parameter)`. Those
//!   cases are compared as `Invalid`.
//! * The SEQUENCE of a master is no input of the model.
#[allow(dead_code)]
mod series_cases;
#[allow(dead_code)]
mod series_reference;

use series_cases::{Ask, Case, Expect, Fault, Gap, Item, Overlap, Overrides, ALL};
use series_reference::{self as model, Asked, Length, Series, Side, Window, Zone};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};

// ---------------------------------------------------------------- notation

const FORM: &str = "%Y%m%dT%H%M%SZ";

fn instant(text: &str) -> i64 {
    let time = chrono::NaiveDateTime::parse_from_str(text, FORM);
    time.expect(text).and_utc().timestamp()
}

fn shown(instant: i64) -> String {
    let time = chrono::DateTime::from_timestamp(instant, 0).unwrap();
    time.format(FORM).to_string()
}

fn window(from: &str, to: &str) -> Window {
    Window::whole(instant(from), instant(to))
}

/// Zones are decoded once in each thread.
fn zone(name: &str) -> Zone {
    thread_local!(static LOADED: RefCell<BTreeMap<String, Zone>> = RefCell::default());
    LOADED.with_borrow_mut(|loaded| {
        let zone = loaded.entry(name.into());
        zone.or_insert_with(|| Zone::load(name)).clone()
    })
}

fn policy(of: series_cases::Policy) -> model::Policy {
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

/// The name of a fault in the model.
fn fault(of: Fault) -> String {
    use Fault as Of;
    let name = match of {
        Of::Invalid | Of::InvalidParameter => "Invalid",
        Of::ExpectedUtc => "ExpectedUtc",
        Of::Cursor => "Cursor",
        Of::RangeOrPageSize => "RangeOrPageSize",
        Of::UnsupportedProperty => "Property",
        Of::UnsupportedParameter => "Parameter",
        Of::MixedTimeBases => "MixedTimeBases",
        Of::MissingZone => "MissingZone",
        Of::Unsynchronized => "Master(Unsynchronized)",
        Of::InputLimit => "InputLimit",
        Of::MissingTime => "MissingTime",
        Of::RepeatedTime => "RepeatedTime",
        Of::OutOfRange => "OutOfRange",
        Of::BudgetExceeded => unreachable!("the model has no budget"),
    };
    name.into()
}

// ---------------------------------------------------------------- answers

/// Key, start and end.
type Row = [String; 3];

/// A whole outcome, of a case or of the model.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Outcome {
    /// The items and `more`, its start first.
    Page(Vec<Row>, Option<[String; 2]>),
    Starts(Vec<String>, Option<String>),
    Found(String),
    Exhausted,
    KnownEmpty,
    Is(bool),
    Keys(Vec<String>),
    /// The series is built, and nothing else was asked.
    Built,
    BuildFails(String),
    /// Every fault that the query may report. A case names one, and no case here
    /// leaves a choice.
    Fails(Vec<String>),
}

/// The outcome of a case, whose fault is not `BudgetExceeded`.
fn expected(expect: &Expect) -> Outcome {
    let rows = |items: &[Item]| {
        let row = |&(key, start, end): &Item| [key, start, end].map(String::from);
        items.iter().map(row).collect()
    };
    let owned = |texts: &[&str]| texts.iter().map(|text| text.to_string()).collect();
    match *expect {
        Expect::Are(items) => Outcome::Page(rows(items), None),
        Expect::Page(items, more) => Outcome::Page(
            rows(items),
            more.map(|(start, key)| [start, key].map(String::from)),
        ),
        Expect::StartsAre(starts, more) => Outcome::Starts(owned(starts), more.map(String::from)),
        Expect::Found(start) => Outcome::Found(start.into()),
        Expect::Exhausted => Outcome::Exhausted,
        Expect::KnownEmpty => Outcome::KnownEmpty,
        Expect::Is(is) => Outcome::Is(is),
        Expect::Keys(keys) => Outcome::Keys(owned(keys)),
        Expect::BuildFails(of) => Outcome::BuildFails(fault(of)),
        Expect::Fails(of) => Outcome::Fails(vec![fault(of)]),
    }
}

/// The overrides as property lines.
fn texts(overrides: Overrides) -> Vec<String> {
    match overrides {
        Overrides::Listed(texts) => texts.iter().map(|text| text.to_string()).collect(),
        Overrides::Generated {
            count,
            first,
            step,
            rest,
            last,
        } => {
            let first = instant(first);
            let one = |i: usize| match last {
                last if !last.is_empty() && i + 1 == count => last.to_string(),
                _ => {
                    let key = shown(first + i as i64 * step);
                    format!("RECURRENCE-ID:{key}\n{rest}")
                }
            };
            (0..count).map(one).collect()
        }
    }
}

fn build(of: &series_cases::Series) -> Result<Series, model::Fault> {
    let master = of.master.map(|master| model::Master {
        fragment: master.text.into(),
        attached: master.attached.map(|(days, secs)| Length::new(days, secs)),
        cancelled: master.cancelled,
    });
    let overrides = texts(of.overrides);
    let overrides = overrides.iter().map(|text| model::Override::read(text));
    let overrides = overrides.collect::<Result<Vec<_>, _>>()?;
    Series::build(master, &overrides, &zone(of.zone), policy(of.policy))
}

/// Another member of a set, with the default policy. It is in UTC.
fn member(text: &str) -> Series {
    let master = model::Master {
        fragment: text.into(),
        attached: None,
        cancelled: false,
    };
    let series = Series::build(Some(master), &[], &Zone::utc(), model::PRE_TRANSITION);
    series.expect("the other members of a set are valid")
}

fn query(series: Series, ask: &Ask) -> Asked<Outcome> {
    let pair = |(start, key): (&str, &str)| (instant(start), instant(key));
    let more = |more: Option<(i64, i64)>| more.map(|(start, key)| [start, key].map(shown));
    let items = |from, to, page, cursor: Option<_>| {
        let page = series.overlapping(window(from, to), cursor.map(pair), page)?;
        let row = |item: model::Item| [item.key, item.start, item.end].map(shown);
        let rows = page.items.into_iter().map(row).collect();
        Ok(Outcome::Page(rows, more(page.more)))
    };
    match *ask {
        Ask::Build => Ok(Outcome::Built),
        Ask::Items => items("00010101T000000Z", "99991231T235959Z", 65_536, None),
        Ask::Overlap(from, to, page, cursor) => items(from, to, page, cursor),
        Ask::Starts(from, to, page, cursor) => {
            let page = series.between(window(from, to), cursor.map(instant), page)?;
            let starts = page.items.into_iter().map(shown).collect();
            Ok(Outcome::Starts(starts, page.more.map(shown)))
        }
        Ask::Next(after) => Ok(match series.next(instant(after))? {
            model::Next::At(start) => Outcome::Found(shown(start)),
            model::Next::Exhausted => Outcome::Exhausted,
            model::Next::KnownEmpty => Outcome::KnownEmpty,
        }),
        Ask::Matches(at) => Ok(Outcome::Is(series.matches(instant(at))?)),
        Ask::Unmatched => {
            let keys = series.unmatched().map_err(|fault| vec![fault])?;
            Ok(Outcome::Keys(keys.into_iter().map(shown).collect()))
        }
        Ask::InSet {
            included,
            others,
            from,
            to,
            page,
            cursor,
        } => {
            let side = |included| match included {
                true => Side::Include,
                false => Side::Exclude,
            };
            let others = others.iter().map(|m| (side(m.included), member(m.text)));
            let set = model::Set::of(
                [(side(included), series)]
                    .into_iter()
                    .chain(others)
                    .collect(),
            );
            let page = set.overlapping(window(from, to), cursor.map(pair), page)?;
            // "In a set the key is the start."
            let row = |(start, end)| [start, start, end].map(shown);
            let rows = page.items.into_iter().map(row).collect();
            Ok(Outcome::Page(rows, more(page.more)))
        }
        Ask::Within(_, ask) => query(series, ask),
    }
}

fn answer(case: &Case) -> Outcome {
    match build(&case.series) {
        Err(fault) => Outcome::BuildFails(format!("{fault:?}")),
        Ok(series) => query(series, &case.ask).unwrap_or_else(|faults| {
            Outcome::Fails(faults.iter().map(|fault| format!("{fault:?}")).collect())
        }),
    }
}

// ---------------------------------------------------------------- comparison

#[derive(Debug, PartialEq, Eq)]
enum Verdict {
    Agrees,
    NotComparable(&'static str),
    Differs(String),
}

const NO_WORK: &str = "the model counts no work";
const OUTSIDE: &str = "the model does not cover it or the profile leaves it open";
const DTSTAMP: &str = "a reader of files skips a parameter of DTSTAMP before the model sees it";

fn compare(case: &Case) -> Verdict {
    // The model takes a parameter of DTSTAMP for a fault of a typed value. No case
    // has one. If one is added, its reader has to come first.
    let texts = texts(case.series.overrides);
    let mut lines = texts.iter().flat_map(|text| text.lines());
    if lines.any(|line| line.starts_with("DTSTAMP;")) {
        return Verdict::NotComparable(DTSTAMP);
    }
    let differs = |by_hand: &dyn std::fmt::Debug, model: &dyn std::fmt::Debug| {
        let (name, why) = (case.name, case.why);
        Verdict::Differs(format!(
            "{name}: {why}\n  by hand {by_hand:?}\n  model   {model:?}"
        ))
    };
    // A panic of the model must not hide the name of the case.
    let Ok(got) = catch_unwind(AssertUnwindSafe(|| answer(case))) else {
        return differs(&case.expect, &"a panic");
    };
    let outside = |fault: &String| fault == "NotModelled" || fault.starts_with("Open(");
    match &got {
        Outcome::BuildFails(fault) if outside(fault) => return Verdict::NotComparable(OUTSIDE),
        Outcome::Fails(faults) if faults.iter().any(outside) => {
            return Verdict::NotComparable(OUTSIDE)
        }
        _ => {}
    }
    if let Expect::Fails(Fault::BudgetExceeded) = case.expect {
        // The series is built all the same.
        return match got {
            Outcome::BuildFails(_) => differs(&case.expect, &got),
            _ => Verdict::NotComparable(NO_WORK),
        };
    }
    let by_hand = expected(&case.expect);
    match by_hand == got {
        true => Verdict::Agrees,
        false => differs(&by_hand, &got),
    }
}

fn cases() -> impl Iterator<Item = &'static Case> {
    ALL.iter().flat_map(|part| part.iter())
}

/// Every case of the table, with its whole outcome.
#[test]
fn the_model_answers_every_case_as_derived_by_hand() {
    let (mut agree, mut wrong) = (0, Vec::new());
    let mut not_comparable = Vec::new();
    for case in cases() {
        match compare(case) {
            Verdict::Agrees => agree += 1,
            Verdict::NotComparable(why) => not_comparable.push((case.name, why)),
            Verdict::Differs(how) => wrong.push(how),
        }
    }
    let count = wrong.len();
    assert!(wrong.is_empty(), "{count} differ\n{}", wrong.join("\n"));
    let without_work = [
        ("too-little-work-for-the-overrides", NO_WORK),
        ("every-range-is-examined", NO_WORK),
        ("work-of-the-master-and-a-range", NO_WORK),
        ("unmatched-needs-work", NO_WORK),
    ];
    assert_eq!(not_comparable, without_work);
    assert_eq!(agree, 357);
    assert_eq!(cases().count(), 361);
    // Compared without their reason.
    let reason = Expect::BuildFails(Fault::InvalidParameter);
    let same = |case: &&Case| format!("{:?}", case.expect) == format!("{reason:?}");
    assert_eq!(cases().filter(same).count(), 4);
}

/// A wrong expected value of each kind is found and named.
#[test]
fn a_wrong_expected_value_is_found() {
    const FIRST: Item = ("20240812T070000Z", "20240814T070000Z", "20240814T090000Z");
    const LATER: Item = (FIRST.0, FIRST.1, "20240814T090001Z");
    let more = Some((FIRST.1, FIRST.0));
    let wrong = [
        // The end, `more`, and an item too few.
        ("page-1-of-3", Expect::Page(&[LATER], more)),
        ("page-1-of-3", Expect::Page(&[FIRST], None)),
        ("page-1-of-3", Expect::Page(&[], None)),
        ("page-1-of-3", Expect::Fails(Fault::Cursor)),
        ("count-is-not-refilled", Expect::KnownEmpty),
        ("count-is-not-refilled", Expect::Found(FIRST.1)),
        ("no-master-no-overrides-unmatched", Expect::Keys(&[FIRST.0])),
        // The right fault of another step, and another fault.
        ("repeated-start", Expect::Fails(Fault::Invalid)),
        ("repeated-start", Expect::BuildFails(Fault::MixedTimeBases)),
        // A series that is not built has no answer for want of work either.
        ("repeated-start", Expect::Fails(Fault::BudgetExceeded)),
    ];
    for (name, expect) in wrong {
        let case = *cases().find(|case| case.name == name).expect(name);
        assert_eq!(compare(&case), Verdict::Agrees);
        let verdict = compare(&Case { expect, ..case });
        let named = matches!(&verdict, Verdict::Differs(how) if how.starts_with(name));
        assert!(named, "{name}, {expect:?}: {verdict:?}");
    }
}
