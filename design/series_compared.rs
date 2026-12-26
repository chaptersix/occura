//! The hand-derived cases for a series against the independent model, and the model
//! against the evaluator on generated series.
//!
//! The cases, `series_cases.rs`, the model, `series_reference.rs`, and the evaluator
//! have different authors, and this comparison others. A difference is reported and
//! decided by the profile. Never change an expected value, a side, the generator or a
//! pinned count only to make this pass.
//!
//! [`generated`] holds the comparison on generated series.
//!
//! What the comparison with the cases cannot see:
//!
//! * The model counts no work. For a case that expects `BudgetExceeded` only the
//!   building is compared. For any other question with a budget the answer is
//!   compared, and not that the budget suffices.
//! * The model has one `Invalid` for every reason but `Cursor` and
//!   `RangeOrPageSize`, so it cannot confirm `Invalid(Reason::Parameter)`. Those
//!   cases are compared as `Invalid`.
//! * The SEQUENCE of a master is no input of the model.
#[allow(dead_code)]
mod kit;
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
    assert_eq!(agree, 359);
    assert_eq!(cases().count(), 363);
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

// ---------------------------------------------------------------- generated series

/// The model against the evaluator, on series and queries that proptest draws.
///
/// A series lies around a change of its zone, or at an end of the supported years. One in
/// five reaches from one change of a year to the next and has ranges that bring both to one
/// place, so that a query can fail in two ways. The queries begin and end beside the items
/// of the series, their keys and the changes, and one cursor in four is in the last second
/// of its window.
mod generated {
    use super::{instant, model, shown, zone};
    use crate::kit;
    use model::{Bounded, Fault, Length, Side, Window, DAY, FIRST, LAST};
    use occura::recurrence::{self as engine, Occurrences as _};
    use proptest::prelude::*;
    use proptest::sample::{select, Index};
    use proptest::strategy::ValueTree as _;
    use proptest::test_runner::{Config, TestRunner};
    use std::cell::RefCell;
    use std::collections::{BTreeMap, BTreeSet};
    use std::fmt::Debug;
    use std::ops::Range;
    use std::sync::Mutex;

    const SEED: u64 = 0x200_2026_1226;
    const HALF: i64 = 1_800;
    /// More than any query here needs.
    const WORK: usize = 10_000_000;

    // ------------------------------------------------------------ drawing

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Basis {
        Zoned,
        Utc,
        Floating,
        Date,
    }

    /// Where a series lies: its zone, the change that it is near, and another change.
    type Place = (&'static str, &'static str, &'static str);

    const CHANGES: [Place; 11] = [
        ("America/New_York", "20240310T070000Z", "20241103T060000Z"),
        ("America/New_York", "20241103T060000Z", "20250309T070000Z"),
        ("Europe/Berlin", "20240331T010000Z", "20241027T010000Z"),
        ("Europe/Berlin", "20241027T010000Z", "20250330T010000Z"),
        // Half an hour.
        (
            "Australia/Lord_Howe",
            "20240406T150000Z",
            "20241005T153000Z",
        ),
        (
            "Australia/Lord_Howe",
            "20241005T153000Z",
            "20250405T150000Z",
        ),
        // At midnight.
        ("America/Havana", "20240310T050000Z", "20241103T050000Z"),
        ("America/Havana", "20241103T050000Z", "20250309T050000Z"),
        ("Asia/Beirut", "20240330T220000Z", "20241026T210000Z"),
        // A whole date is missing.
        ("Pacific/Apia", "20111230T100000Z", "20120331T140000Z"),
        // From the least offset that the zone ever had to the greatest, so an item here is
        // at an edge of what the engine searches.
        ("Pacific/Kwajalein", "19930821T120000Z", "19930821T120000Z"),
    ];
    /// The ends of the supported years. The second place of each has no part.
    const ENDS: [Place; 4] = [
        // A label that a policy rejects, and lengths of weeks that end after it.
        ("America/New_York", "99991107T060000Z", "99991107T060000Z"),
        ("America/New_York", "99991230T170000Z", "99991230T170000Z"),
        ("Asia/Tokyo", "99991230T030000Z", "99991230T030000Z"),
        ("Asia/Tokyo", "00010107T000000Z", "00010107T000000Z"),
    ];

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Rule {
        Days(i64),
        Weeks,
        Hours(i64),
        HalfHours,
        /// By day or by week, in the hour of the start and in the next one.
        TwoHours(bool),
    }

    #[derive(Clone, Copy, Debug)]
    enum Bound {
        Count(i64),
        /// So many steps of the rule after the start.
        Until(i64),
        Endless,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Lasts {
        Unwritten,
        /// DTEND, so many half hours later on the clock, or days for a DATE.
        Until(i64),
        /// DURATION, in half hours.
        Exact(i64),
        /// DURATION, in days and half hours.
        Days(i64, i64),
    }

    #[derive(Clone, Debug)]
    struct Master {
        /// Half hours after midnight, four days before the change.
        start: i64,
        rule: Rule,
        bound: Bound,
        lasts: Lasts,
        /// The length is attached to the plan and not written.
        attached: bool,
        /// Dates by the step of the rule and half hours beside it, and whether each is an
        /// RDATE.
        dates: Vec<(bool, i64, i64)>,
        cancelled: bool,
    }

    /// The new start of an override, as a move of the clock reading of its key.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Moved {
        /// No DTSTART.
        Unwritten,
        By(i64),
        /// To so many half hours from the reading at the change.
        ToChange(i64),
        /// By the time from one change to the other, and so many half hours.
        Across(i64),
    }

    #[derive(Clone, Copy, Debug)]
    struct Override {
        range: bool,
        cancelled: bool,
        /// The step of the rule, and half hours beside it.
        key: (i64, i64),
        /// Whether RECURRENCE-ID, and DTSTART with DTEND, are in UTC on a zoned master.
        utc: (bool, bool),
        start: Moved,
        lasts: Lasts,
        sequence: Option<u8>,
        stamp: Option<u8>,
    }

    #[derive(Clone, Debug)]
    struct Drawn {
        place: Place,
        /// The rule reaches from one change to the other.
        far: bool,
        basis: Basis,
        policy: model::Policy,
        master: Option<Master>,
        overrides: Vec<Override>,
    }

    /// Where a bound, a cursor or an instant is: at a place among the interesting instants
    /// of the series, and seconds beside it.
    type Spot = (Index, i64);

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Kind {
        Items,
        Starts,
        Next,
        AtOrAfter,
        Matches,
    }

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Cursor {
        /// Every page from the first.
        Walk,
        /// An item, or any two instants.
        Item,
        Any,
        /// In the last second before the end of the window.
        Last,
        /// At the end of the window.
        Past,
    }

    #[derive(Clone, Debug)]
    struct Ask {
        kind: Kind,
        from: Spot,
        to: Spot,
        /// The window has this length and not the second bound.
        short: Option<i64>,
        nanos: (u32, u32),
        size: usize,
        cursor: Cursor,
        at: (Spot, Spot),
        /// A budget that need not suffice.
        work: usize,
    }

    fn lasts() -> impl Strategy<Value = Lasts> {
        prop_oneof![
            3 => Just(Lasts::Unwritten),
            3 => prop_oneof![9 => 1..60i64, 1 => -2..1i64].prop_map(Lasts::Until),
            2 => (1..60i64).prop_map(Lasts::Exact),
            3 => (1..4i64, 0..4i64).prop_map(|(days, half)| Lasts::Days(days, half)),
        ]
    }

    fn master(far: bool) -> impl Strategy<Value = Master> {
        let near = prop_oneof![
            4 => Just(Rule::Days(1)),
            1 => Just(Rule::Days(2)),
            1 => Just(Rule::Weeks),
            2 => select(vec![5i64, 12, 36]).prop_map(Rule::Hours),
            1 => Just(Rule::HalfHours),
            3 => Just(Rule::TwoHours(false)),
        ];
        let rule = match far {
            true => prop_oneof![1 => Just(Rule::Weeks), 4 => Just(Rule::TwoHours(true))].boxed(),
            false => near.boxed(),
        };
        let bound = prop_oneof![
            3 => (1..16i64).prop_map(Bound::Count),
            2 => (0..16i64).prop_map(Bound::Until),
            2 => Just(Bound::Endless),
        ];
        // Most starts are in the hours that a change skips or repeats.
        let start = match far {
            // With the next hour these are in the hours of both changes.
            true => prop_oneof![4 => 2..4i64, 1 => 0..7i64].boxed(),
            false => prop_oneof![3 => 0..7i64, 1 => 7..48i64].boxed(),
        };
        let dates = (
            any::<bool>(),
            0..12i64,
            prop_oneof![3 => Just(0i64), 1 => -5..5i64],
        );
        let dates = prop::collection::vec(dates, 0..4);
        let some = prop::bool::weighted(0.1);
        (start, rule, bound, lasts(), some, dates, some).prop_map(
            |(start, rule, bound, lasts, attached, dates, cancelled)| Master {
                start,
                rule,
                bound,
                lasts,
                attached,
                dates,
                cancelled,
            },
        )
    }

    fn overrides(far: bool) -> impl Strategy<Value = Vec<Override>> {
        // By weeks if the rule reaches from one change to the other.
        let near = prop_oneof![5 => 0..12i64, 1 => 12..20i64];
        let steps = match far {
            true => prop_oneof![2 => 0..3i64, 2 => 18..36i64, 1 => 0..40i64].boxed(),
            false => near.boxed(),
        };
        let beside = prop_oneof![4 => Just(0i64), 1 => Just(2i64), 1 => -5..5i64];
        let small = prop_oneof![2 => Just(0i64), 3 => -6..7i64, 2 => -100..100i64];
        let moves = prop_oneof![
            2 => Just(Moved::Unwritten),
            6 => small.prop_map(Moved::By),
            2 => (-3..4i64).prop_map(Moved::ToChange),
            if far { 6 } else { 1 } => (-5..6i64).prop_map(Moved::Across),
        ];
        let least = |top: u8| prop::option::weighted(0.3, 0..top);
        let kind = (
            prop::bool::weighted(if far { 0.8 } else { 0.4 }),
            prop::bool::weighted(0.15),
        );
        let utc = (prop::bool::weighted(0.2), prop::bool::weighted(0.2));
        let one = (
            kind,
            (steps, beside),
            utc,
            moves,
            lasts(),
            least(3),
            least(3),
        );
        let one = one.prop_map(
            |((range, cancelled), key, utc, start, lasts, sequence, stamp)| Override {
                range,
                cancelled,
                key,
                utc,
                start,
                lasts,
                sequence,
                stamp,
            },
        );
        prop::collection::vec(one, 0..7)
    }

    /// Two ranges that bring two changes to one place: the first has a key in the two weeks
    /// before the first change and moves its instances to the second one, and the later one
    /// covers the second change and moves little. Then up to two more.
    fn reaching() -> impl Strategy<Value = Vec<Override>> {
        let plain = |steps, start, lasts| Override {
            range: true,
            cancelled: false,
            key: (steps, 0),
            utc: (false, false),
            start,
            lasts,
            sequence: None,
            stamp: None,
        };
        let first = (0..2i64, -3..4i64, lasts());
        let first = first.prop_map(move |(at, by, lasts)| plain(at, Moved::Across(by), lasts));
        let second = (12..36i64, -3..4i64, lasts());
        let second = second.prop_map(move |(at, by, lasts)| plain(at, Moved::By(by), lasts));
        let more = overrides(true).prop_map(|mut more| {
            more.truncate(2);
            more
        });
        (first, second, more).prop_map(|(first, second, more)| {
            let mut all = vec![first, second];
            all.extend(more);
            all
        })
    }

    fn policy() -> impl Strategy<Value = model::Policy> {
        use model::{Fold, Gap};
        let gaps = [
            Gap::Forward,
            Gap::Backward,
            Gap::Boundary,
            Gap::Skip,
            Gap::Reject,
        ];
        let folds = [
            Fold::Earlier,
            Fold::Later,
            Fold::Both,
            Fold::Skip,
            Fold::Reject,
        ];
        // Error twice as often as the others.
        let gaps = [&gaps[..], &gaps[4..]].concat();
        let folds = [&folds[..], &folds[4..]].concat();
        (select(gaps), select(folds)).prop_map(|(gap, fold)| model::Policy { gap, fold })
    }

    fn series(far: bool) -> impl Strategy<Value = Drawn> {
        let strict = Just(model::Policy {
            gap: model::Gap::Reject,
            fold: model::Fold::Reject,
        });
        let (place, basis, policy) = match far {
            // Two faults need two labels that the policy rejects.
            true => (
                select(CHANGES[..10].to_vec()).boxed(),
                prop_oneof![4 => Just(Basis::Zoned), 1 => Just(Basis::Floating)].boxed(),
                prop_oneof![3 => strict, 1 => policy()].boxed(),
            ),
            false => (
                prop_oneof![9 => select(CHANGES.to_vec()), 2 => select(ENDS.to_vec())].boxed(),
                prop_oneof![
                    6 => Just(Basis::Zoned),
                    1 => Just(Basis::Utc),
                    1 => Just(Basis::Floating),
                    2 => Just(Basis::Date),
                ]
                .boxed(),
                policy().boxed(),
            ),
        };
        let master = prop::option::weighted(0.94, master(far));
        let overrides = match far {
            true => reaching().boxed(),
            false => overrides(false).boxed(),
        };
        (place, basis, policy, master, overrides).prop_map(
            move |(place, basis, policy, master, overrides)| Drawn {
                place,
                far,
                basis,
                policy,
                master,
                overrides,
            },
        )
    }

    fn drawn() -> impl Strategy<Value = Drawn> {
        prop_oneof![4 => series(false), 1 => series(true), 1 => plain()]
    }

    /// An endless or counted rule and nothing but single overrides: a meeting of which some
    /// instances are moved or cancelled. `next` has a way of its own for these.
    fn plain() -> impl Strategy<Value = Drawn> {
        series(false).prop_map(|mut drawn| {
            if let Some(master) = &mut drawn.master {
                master.cancelled = false;
                master.dates.clear();
                if let Bound::Until(_) = master.bound {
                    master.bound = Bound::Endless;
                }
                if let Rule::TwoHours(_) = master.rule {
                    master.rule = Rule::Days(1);
                }
            }
            drawn.overrides.iter_mut().for_each(|o| o.range = false);
            drawn
        })
    }

    fn ask() -> impl Strategy<Value = Ask> {
        let kind = select(vec![
            Kind::Items,
            Kind::Items,
            Kind::Items,
            Kind::Starts,
            Kind::Starts,
            Kind::Next,
            Kind::AtOrAfter,
            Kind::Matches,
        ]);
        let spot = || (any::<Index>(), prop_oneof![3 => Just(0i64), 4 => -1..2i64]);
        let short = prop_oneof![
            2 => Just(None),
            2 => (0..3i64).prop_map(Some),
            2 => select(vec![HALF, 7_200, DAY]).prop_map(Some),
        ];
        let nanos =
            || prop_oneof![3 => Just(0u32), 1 => select(vec![1u32, 500_000_000, 999_999_999])];
        let size = prop_oneof![
            20 => 1..4usize,
            10 => Just(50usize),
            1 => select(vec![0usize, 65_536, 65_537]),
        ];
        let cursor = prop_oneof![
            4 => Just(Cursor::Walk),
            2 => Just(Cursor::Item),
            1 => Just(Cursor::Any),
            3 => Just(Cursor::Last),
            1 => Just(Cursor::Past),
        ];
        let work = prop_oneof![1 => 0..12usize, 1 => 12..200usize];
        (
            kind,
            (spot(), spot(), short),
            (nanos(), nanos()),
            size,
            cursor,
            (spot(), spot()),
            work,
        )
            .prop_map(
                |(kind, (from, to, short), nanos, size, cursor, at, work)| Ask {
                    kind,
                    from,
                    to,
                    short,
                    nanos,
                    size,
                    cursor,
                    at,
                    work,
                },
            )
    }

    // ------------------------------------------------------------ writing

    impl Drawn {
        fn zone(&self) -> &'static str {
            match self.basis {
                Basis::Utc => "UTC",
                _ => self.place.0,
            }
        }
        /// The reading at a change, by the offset before it.
        fn reading(&self, change: &str) -> i64 {
            let at = instant(change);
            at + zone(self.zone()).offset(at - 1)
        }
        /// The reading at which the rule starts, or would without a master.
        fn first(&self) -> i64 {
            let day = self.reading(self.place.1).div_euclid(DAY) * DAY;
            // The changes are on Sundays of their zones, and a week holds two of a rule.
            let day = day - if self.far { 14 } else { 4 } * DAY;
            let start = self.master.as_ref().map_or(3, |master| master.start);
            match self.basis {
                Basis::Date => day,
                _ => day + start * HALF,
            }
        }
        fn step(&self) -> i64 {
            match self.master.as_ref().map(|master| master.rule) {
                None => DAY,
                Some(Rule::Days(n)) => n * DAY,
                Some(Rule::Weeks | Rule::TwoHours(true)) => 7 * DAY,
                Some(Rule::TwoHours(false)) => DAY,
                Some(_) if self.basis == Basis::Date => DAY,
                Some(Rule::Hours(n)) => n * 3_600,
                Some(Rule::HalfHours) => HALF,
            }
        }
        /// The reading at a step of the rule, and half hours beside it. For a DATE the half
        /// hours are days.
        fn label(&self, (steps, beside): (i64, i64)) -> i64 {
            let unit = if self.basis == Basis::Date { DAY } else { HALF };
            self.first() + steps * self.step() + beside * unit
        }
        /// The keys of single overrides on steps of the rule, if there is no range.
        fn overridden(&self) -> BTreeSet<i64> {
            if self.master.is_none() || self.overrides.iter().any(|o| o.range) {
                return BTreeSet::new();
            }
            let keys = self.overrides.iter().filter(|o| o.key.1 == 0);
            let zone = zone(self.zone());
            let keys = keys.map(|o| self.label(o.key).clamp(FIRST, LAST));
            let keys = keys.map(|label| zone.one(label, self.policy));
            keys.filter(|key| (FIRST + 1..=LAST).contains(key))
                .collect()
        }
        /// A property with a date.
        fn line(&self, name: &str, label: i64, utc: bool) -> String {
            let clock = |t: i64| {
                shown(t.clamp(FIRST, LAST))
                    .trim_end_matches('Z')
                    .to_string()
            };
            match self.basis {
                Basis::Date => format!("{name};VALUE=DATE:{}", &clock(label)[..8]),
                Basis::Utc => format!("{name}:{}Z", clock(label)),
                Basis::Zoned if utc => {
                    let t = zone(self.zone()).one(label.clamp(FIRST, LAST), self.policy);
                    format!("{name}:{}Z", clock(t))
                }
                Basis::Zoned => format!("{name};TZID={}:{}", self.zone(), clock(label)),
                Basis::Floating => format!("{name}:{}", clock(label)),
            }
        }
        /// In November 9999 a length in days reaches past the last year.
        fn long(&self, lasts: Lasts) -> Lasts {
            match lasts {
                Lasts::Days(days, half) if days < 20 && self.place.1.starts_with("999911") => {
                    Lasts::Days(20 * days, half)
                }
                lasts => lasts,
            }
        }
        /// DTEND or DURATION.
        fn length(&self, lasts: Lasts, start: i64, utc: bool) -> Option<String> {
            let date = self.basis == Basis::Date;
            Some(match self.long(lasts) {
                Lasts::Unwritten => return None,
                Lasts::Until(n) if date && n > 0 => {
                    self.line("DTEND", start + (n % 3 + 1) * DAY, utc)
                }
                Lasts::Until(n) => self.line("DTEND", start + n * HALF, utc),
                Lasts::Exact(n) if date => format!("DURATION:P{}D", n % 4 + 1),
                Lasts::Exact(n) => format!("DURATION:PT{}M", 30 * n),
                Lasts::Days(days, 0) => format!("DURATION:P{days}D"),
                Lasts::Days(days, _) if date => format!("DURATION:P{days}D"),
                Lasts::Days(days, half) => format!("DURATION:P{days}DT{}M", 30 * half),
            })
        }
        /// The fragment, and the length to attach.
        fn master(&self, of: &Master) -> (String, Option<(i64, i64)>) {
            let start = self.first();
            let mut lines = vec![self.line("DTSTART", start, false)];
            let attached = match self.long(of.lasts) {
                Lasts::Exact(n) if of.attached => Some((0, n * HALF)),
                Lasts::Days(days, half) if of.attached => Some((days, half * HALF)),
                _ => {
                    lines.extend(self.length(of.lasts, start, false));
                    None
                }
            };
            let hour = start.rem_euclid(DAY) / 3_600;
            let mut hours = [hour, (hour + 1) % 24];
            hours.sort_unstable();
            let by = if self.basis == Basis::Date {
                String::new()
            } else {
                format!(";BYHOUR={},{}", hours[0], hours[1])
            };
            let rule = match of.rule {
                Rule::Days(1) => "DAILY".into(),
                Rule::Days(n) => format!("DAILY;INTERVAL={n}"),
                Rule::Weeks => "WEEKLY".into(),
                Rule::TwoHours(true) => format!("WEEKLY{by}"),
                Rule::TwoHours(false) => format!("DAILY{by}"),
                _ if self.basis == Basis::Date => "DAILY".into(),
                Rule::Hours(n) => format!("HOURLY;INTERVAL={n}"),
                Rule::HalfHours => "MINUTELY;INTERVAL=30".into(),
            };
            // The model reads a rule without an end up to the year 9999 if nothing is found.
            let endless = !self.overrides.iter().any(|o| o.range && o.cancelled);
            let until = |steps: i64| {
                let until = self.line("UNTIL", start + steps * self.step(), true);
                format!(";UNTIL={}", until.rsplit(':').next().unwrap())
            };
            let bound = match of.bound {
                _ if self.far => until(40),
                Bound::Count(n) => format!(";COUNT={n}"),
                Bound::Until(n) => until(n),
                Bound::Endless if endless || self.at_the_end() => String::new(),
                Bound::Endless => until(12),
            };
            lines.push(format!("RRULE:FREQ={rule}{bound}"));
            for &(included, steps, beside) in &of.dates {
                let name = if included { "RDATE" } else { "EXDATE" };
                lines.push(self.line(name, self.label((steps, beside)), false));
            }
            (lines.join("\n"), attached)
        }
        fn at_the_end(&self) -> bool {
            self.place.1.starts_with("9999")
        }
        /// How far an override moves the reading of its key.
        fn moves(&self, o: &Override) -> i64 {
            let key = self.label(o.key);
            let by = match o.start {
                Moved::Unwritten => 0,
                Moved::By(half) => half * HALF,
                Moved::ToChange(half) => self.reading(self.place.1) + half * HALF - key,
                Moved::Across(half) => {
                    let across = self.reading(self.place.2) - self.reading(self.place.1);
                    across.div_euclid(DAY) * DAY + half * HALF
                }
            };
            match self.basis {
                Basis::Date => by.div_euclid(DAY) * DAY,
                _ => by,
            }
        }
        fn line_of(&self, o: &Override) -> String {
            let key = self.label(o.key);
            let start = key + self.moves(o);
            let name = match o.range {
                true => "RECURRENCE-ID;RANGE=THISANDFUTURE",
                false => "RECURRENCE-ID",
            };
            let mut lines = vec![self.line(name, key, o.utc.0)];
            if o.start != Moved::Unwritten {
                lines.push(self.line("DTSTART", start, o.utc.1));
            }
            lines.extend(self.length(o.lasts, start, o.utc.1));
            lines.extend(o.sequence.map(|n| format!("SEQUENCE:{n}")));
            lines.extend(o.stamp.map(|n| format!("DTSTAMP:2024010{}T000000Z", n + 1)));
            if o.cancelled {
                lines.push("STATUS:CANCELLED".into());
            }
            lines.join("\n")
        }
        fn overrides(&self) -> Vec<String> {
            self.overrides.iter().map(|o| self.line_of(o)).collect()
        }
        fn text(&self) -> Text {
            let master = self.master.as_ref();
            Text {
                master: master.map(|own| {
                    let (fragment, attached) = self.master(own);
                    (fragment, attached, own.cancelled)
                }),
                overrides: self.overrides(),
                zone: self.zone(),
                policy: self.policy,
            }
        }
    }

    // ------------------------------------------------------------ both sides

    /// The fragment of a master, the length to attach, and whether it is cancelled.
    type Written = (String, Option<(i64, i64)>, bool);

    /// What both sides are given: the fragment, its attached length and whether it is
    /// cancelled, then the overrides.
    #[derive(Clone, Debug)]
    struct Text {
        master: Option<Written>,
        overrides: Vec<String>,
        zone: &'static str,
        policy: model::Policy,
    }

    fn engine_policy(of: model::Policy) -> engine::Policy {
        use engine::{Gap, Overlap};
        engine::Policy {
            gap: match of.gap {
                model::Gap::Forward => Gap::ShiftForward,
                model::Gap::Backward => Gap::ShiftBackward,
                model::Gap::Boundary => Gap::Transition,
                model::Gap::Skip => Gap::Skip,
                model::Gap::Reject => Gap::Error,
            },
            overlap: match of.fold {
                model::Fold::Earlier => Overlap::Earlier,
                model::Fold::Later => Overlap::Later,
                model::Fold::Both => Overlap::Both,
                model::Fold::Skip => Overlap::Skip,
                model::Fold::Reject => Overlap::Error,
            },
            ..engine::PRE_TRANSITION
        }
    }

    fn engine_zone(name: &str) -> engine::Zone {
        thread_local!(static LOADED: RefCell<BTreeMap<String, engine::Zone>> = RefCell::default());
        let load = || engine::IanaZone::load(name).unwrap().as_zone();
        LOADED.with_borrow_mut(|loaded| loaded.entry(name.into()).or_insert_with(load).clone())
    }

    /// An error by the names of the model, which has no reason for most of `Invalid`.
    fn fault(error: engine::Error) -> Fault {
        use engine::{Error as Of, Reason};
        match error {
            Of::Invalid(Reason::Cursor) => Fault::Cursor,
            Of::Invalid(Reason::RangeOrPageSize) => Fault::RangeOrPageSize,
            Of::Invalid(_) => Fault::Invalid,
            Of::Unsupported(Reason::Property) => Fault::Property,
            Of::Unsupported(Reason::Parameter) => Fault::Parameter,
            Of::Unsupported(Reason::MixedTimeBases) => Fault::MixedTimeBases,
            Of::Unsupported(Reason::ValueType) => Fault::ValueType,
            Of::Unsupported(Reason::ExpectedUtc) => Fault::ExpectedUtc,
            Of::Unsupported(Reason::LeapSecond) => Fault::LeapSecond,
            Of::Unsynchronized => Fault::Master(model::PlanFault::Unsynchronized),
            Of::MissingZone => Fault::MissingZone,
            Of::MissingTime => Fault::MissingTime,
            Of::RepeatedTime => Fault::RepeatedTime,
            Of::OutOfRange => Fault::OutOfRange,
            Of::InputLimit => Fault::InputLimit,
            // Compared before this is called.
            other => panic!("the model has no {other:?}"),
        }
    }

    impl Text {
        fn model(&self) -> Result<model::Series, Fault> {
            let master = self.master.as_ref().map(|(text, attached, cancelled)| {
                let attached = attached.map(|(days, seconds)| Length::new(days, seconds));
                model::Master {
                    fragment: text.clone(),
                    attached,
                    cancelled: *cancelled,
                }
            });
            let read = |text: &String| model::Override::read(text);
            let overrides: Result<Vec<_>, _> = self.overrides.iter().map(read).collect();
            model::Series::build(master, &overrides?, &zone(self.zone), self.policy)
        }

        fn plan(&self) -> Result<Option<engine::Plan>, engine::Error> {
            let Some((text, attached, _)) = &self.master else {
                return Ok(None);
            };
            let schedule = engine::Schedule::parse(text)?;
            let plan = match schedule.compile() {
                // Zoned, floating and DATE.
                Err(engine::Error::MissingZone) => {
                    schedule.compile_in(engine_zone(self.zone), engine_policy(self.policy))?
                }
                utc => utc?,
            };
            Ok(Some(match attached {
                Some((days, seconds)) => {
                    plan.lasting(engine::Length::nominal(*days as u64, *seconds as u64))?
                }
                None => plan,
            }))
        }

        fn engine(&self) -> Result<engine::Series, engine::Error> {
            let builder = match self.plan()? {
                Some(plan) => engine::Series::builder(plan),
                None => {
                    let zone = (self.zone != "UTC").then(|| engine_zone(self.zone));
                    engine::Series::without_master(zone, engine_policy(self.policy))
                }
            };
            let cancelled = self.master.as_ref().is_some_and(|master| master.2);
            let builder = if cancelled {
                builder.cancelled()
            } else {
                builder
            };
            let add = |builder: engine::SeriesBuilder, text: &String| builder.with_override(text);
            self.overrides.iter().fold(builder, add).build()
        }
    }

    // ------------------------------------------------------------ queries

    /// The bounds of a window, in seconds and nanoseconds.
    #[derive(Clone, Copy, Debug)]
    struct Bounds {
        from: (i64, u32),
        to: (i64, u32),
    }

    impl Bounds {
        fn model(self) -> Window {
            let [from, to] = [self.from, self.to].map(|(s, nanos)| Bounded::at(s, nanos));
            Window { from, to }
        }
        fn engine(self) -> Range<engine::QueryTime> {
            let [from, to] = [self.from, self.to]
                .map(|(s, nanos)| engine::QueryTime::from_unix(s, nanos).unwrap());
            from..to
        }
    }

    /// One call.
    #[derive(Clone, Copy, Debug)]
    enum Call {
        Items(Bounds, Option<(i64, i64)>, usize),
        Starts(Bounds, Option<i64>, usize),
        Next(i64),
        AtOrAfter(i64, u32),
        Matches(i64, u32),
        Unmatched,
    }

    /// The answer to a call. A set has no key but the start.
    #[derive(Clone, Debug, PartialEq, Eq)]
    enum Answer {
        Items(Vec<[i64; 3]>, Option<(i64, i64)>),
        Starts(Vec<i64>, Option<i64>),
        Next(Option<i64>),
        KnownEmpty,
        Is(bool),
        Keys(Vec<i64>),
    }

    /// A single series or a set, on the side of the model.
    enum Reference<'a> {
        Series(&'a model::Series),
        Set(&'a model::Set),
    }

    impl Reference<'_> {
        /// The answer, or every fault of an interval that fails.
        fn ask(&self, call: Call) -> model::Asked<Answer> {
            let starts = |page: model::Page<i64, i64>| Answer::Starts(page.items, page.more);
            Ok(match (self, call) {
                (Self::Series(series), Call::Items(bounds, last, size)) => {
                    let page = series.overlapping(bounds.model(), last, size)?;
                    let items = page.items.iter().map(|i| [i.key, i.start, i.end]);
                    Answer::Items(items.collect(), page.more)
                }
                (Self::Set(set), Call::Items(bounds, last, size)) => {
                    let page = set.overlapping(bounds.model(), last, size)?;
                    let items = page.items.iter().map(|&(start, end)| [start, start, end]);
                    Answer::Items(items.collect(), page.more)
                }
                (Self::Series(series), Call::Starts(bounds, last, size)) => {
                    starts(series.between(bounds.model(), last, size)?)
                }
                (Self::Set(set), Call::Starts(bounds, last, size)) => {
                    starts(set.between(bounds.model(), last, size)?)
                }
                (Self::Series(series), Call::Next(t)) => match series.next(t)? {
                    model::Next::At(t) => Answer::Next(Some(t)),
                    model::Next::Exhausted => Answer::Next(None),
                    model::Next::KnownEmpty => Answer::KnownEmpty,
                },
                (Self::Set(set), Call::Next(t)) => Answer::Next(set.next(t)?),
                (_, Call::AtOrAfter(t, nanos)) => {
                    return self.ask(Call::Next(Bounded::at(t, nanos).ceil() - 1))
                }
                (_, Call::Matches(_, 1..)) => Answer::Is(false),
                (Self::Series(series), Call::Matches(t, _)) => Answer::Is(series.matches(t)?),
                (Self::Set(set), Call::Matches(t, _)) => Answer::Is(set.matches(t)?),
                (Self::Series(series), Call::Unmatched) => {
                    Answer::Keys(series.unmatched().map_err(|fault| vec![fault])?)
                }
                (Self::Set(_), Call::Unmatched) => unreachable!("a set has no keys"),
            })
        }
    }

    enum Evaluator<'a> {
        Series(&'a engine::Series),
        Set(&'a engine::RecurrenceSet),
    }

    impl Evaluator<'_> {
        fn ask(&self, call: Call, work: usize) -> Result<Answer, engine::Error> {
            let at = kit::instant;
            let time = |t, nanos| engine::QueryTime::from_unix(t, nanos).unwrap();
            let limits = |items| engine::Limits { items, work };
            let second = |t: engine::Instant| t.unix_seconds();
            let items = |page: engine::Spans| {
                let item = |i: &engine::Occurrence| [i.key(), i.start(), i.end()].map(second);
                let more = page.more().map(|(start, key)| (second(start), second(key)));
                Answer::Items(page.items().iter().map(item).collect(), more)
            };
            let starts = |page: engine::Page| {
                let items = page.items.into_iter().map(second).collect();
                Answer::Starts(items, page.more.map(second))
            };
            let next = |next| match next {
                engine::Next::At(t) => Answer::Next(Some(second(t))),
                engine::Next::Exhausted => Answer::Next(None),
                engine::Next::KnownEmpty => Answer::KnownEmpty,
            };
            let last = |(start, key): (i64, i64)| (at(start), at(key));
            // A set takes whole seconds in its queries for starts.
            let whole = |bounds: Bounds| at(bounds.from.0)..at(bounds.to.0);
            Ok(match (self, call) {
                (Self::Series(series), call) => match call {
                    Call::Items(bounds, None, size) => {
                        items(series.overlapping(bounds.engine(), limits(size))?)
                    }
                    Call::Items(bounds, Some(cursor), size) => items(series.resume_overlapping(
                        bounds.engine(),
                        last(cursor),
                        limits(size),
                    )?),
                    Call::Starts(bounds, None, size) => {
                        starts(series.between(bounds.engine(), limits(size))?)
                    }
                    Call::Starts(bounds, Some(cursor), size) => {
                        starts(series.resume(bounds.engine(), at(cursor), limits(size))?)
                    }
                    Call::Next(t) => next(series.next(at(t), work)?),
                    Call::AtOrAfter(t, nanos) => {
                        next(series.next_at_or_after(time(t, nanos), work)?)
                    }
                    Call::Matches(t, nanos) => Answer::Is(series.matches(time(t, nanos), work)?),
                    Call::Unmatched => {
                        Answer::Keys(series.unmatched(work)?.into_iter().map(second).collect())
                    }
                },
                (Self::Set(set), call) => match call {
                    Call::Items(bounds, None, size) => {
                        items(set.overlapping(bounds.engine(), limits(size))?)
                    }
                    Call::Items(bounds, Some(cursor), size) => items(set.resume_overlapping(
                        bounds.engine(),
                        last(cursor),
                        limits(size),
                    )?),
                    Call::Starts(bounds, None, size) => {
                        starts(set.between(whole(bounds), limits(size))?)
                    }
                    Call::Starts(bounds, Some(cursor), size) => {
                        starts(set.resume(whole(bounds), at(cursor), limits(size))?)
                    }
                    // The model does not tell `KnownEmpty` of a set from `Exhausted`.
                    Call::Next(t) => match next(set.next(at(t), work)?) {
                        Answer::KnownEmpty => Answer::Next(None),
                        next => next,
                    },
                    Call::Matches(t, _) => Answer::Is(set.matches(at(t), work)?),
                    Call::AtOrAfter(..) | Call::Unmatched => unreachable!("not asked of a set"),
                },
            })
        }
    }

    // ------------------------------------------------------------ planted faults

    /// A fault of the evaluator, made from the outside: it gets another series or another
    /// call than the model, or its answer is changed. Most are the alternative of a Choice.
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Planted {
        Nothing,
        /// RANGE moves the instance of its key alone.
        RangeOfOne,
        /// A cancelled range removes the instance of its key alone.
        CancelledRangeOfOne,
        /// A cancelled override counts as any other.
        CancelledStands,
        /// A cancelled master leaves the overrides.
        CancelledMasterStands,
        /// Of two overrides with one key the last given counts.
        LastGiven,
        /// Without an end of its own, an override with a DTSTART has the master's length.
        LengthOfTheMaster,
        /// A length in days is so many times 24 hours.
        DaysOfHours,
        /// The policy Both is Earlier.
        EarlierForBoth,
        /// Of two faults the last in the fixed order is reported.
        LastFault,
        /// With a cursor in the last second of the window, one second more is searched.
        SecondAfterTheWindow,
        /// A cursor continues after every item with its start.
        KeyOfTheCursor,
        /// A page that ends with the window has `more`.
        MoreAtTheEnd,
        /// The fraction of a bound is dropped.
        Fraction,
        /// `unmatched` leaves out the last key.
        LastKey,
        /// `matches` finds each start one second later too.
        SecondAfterAStart,
    }

    const PLANTED: [Planted; 15] = [
        Planted::RangeOfOne,
        Planted::CancelledRangeOfOne,
        Planted::CancelledStands,
        Planted::CancelledMasterStands,
        Planted::LastGiven,
        Planted::LengthOfTheMaster,
        Planted::DaysOfHours,
        Planted::EarlierForBoth,
        Planted::LastFault,
        Planted::SecondAfterTheWindow,
        Planted::KeyOfTheCursor,
        Planted::MoreAtTheEnd,
        Planted::Fraction,
        Planted::LastKey,
        Planted::SecondAfterAStart,
    ];

    impl Planted {
        /// What the evaluator is given in place of a series.
        fn text(self, drawn: &Drawn) -> Text {
            let mut other = drawn.clone();
            let own = drawn.master.as_ref().map_or(Lasts::Unwritten, |m| m.lasts);
            for o in &mut other.overrides {
                match self {
                    Planted::RangeOfOne if !o.cancelled => o.range = false,
                    Planted::CancelledRangeOfOne if o.cancelled => o.range = false,
                    Planted::CancelledStands => o.cancelled = false,
                    Planted::LastGiven => (o.sequence, o.stamp) = (None, None),
                    Planted::LengthOfTheMaster if o.lasts == Lasts::Unwritten => o.lasts = own,
                    Planted::DaysOfHours if drawn.basis != Basis::Date => {
                        if let Lasts::Days(days, half) = o.lasts {
                            o.lasts = Lasts::Exact(48 * days + half);
                        }
                    }
                    _ => {}
                }
            }
            if self == Planted::EarlierForBoth && matches!(other.policy.fold, model::Fold::Both) {
                other.policy.fold = model::Fold::Earlier;
            }
            let mut text = other.text();
            let cancelled = text.master.as_ref().is_some_and(|master| master.2);
            if self == Planted::CancelledMasterStands && cancelled {
                text.master = None;
            }
            text
        }

        fn call(self, call: Call) -> Call {
            let ends = |bounds: Bounds, start: i64| start + 1 == bounds.model().to.ceil();
            let longer = |bounds: Bounds| Bounds {
                to: ((bounds.model().to.ceil() + 1).min(LAST), 0),
                ..bounds
            };
            let whole = |(s, _): (i64, u32)| (s, 0);
            match (self, call) {
                (Self::SecondAfterTheWindow, Call::Items(b, Some(c), n)) if ends(b, c.0) => {
                    Call::Items(longer(b), Some(c), n)
                }
                (Self::SecondAfterTheWindow, Call::Starts(b, Some(c), n)) if ends(b, c) => {
                    Call::Starts(longer(b), Some(c), n)
                }
                (Self::KeyOfTheCursor, Call::Items(b, Some((start, _)), n)) => {
                    Call::Items(b, Some((start, LAST)), n)
                }
                (Self::Fraction, Call::Items(b, last, n)) => {
                    let (from, to) = (whole(b.from), whole(b.to));
                    Call::Items(Bounds { from, to }, last, n)
                }
                (_, call) => call,
            }
        }

        fn answer(self, call: Call, answer: Result<Answer, Fault>) -> Result<Answer, Fault> {
            match (self, call, answer) {
                (Self::MoreAtTheEnd, _, Ok(Answer::Starts(items, None))) => {
                    let more = items.last().copied();
                    Ok(Answer::Starts(items, more))
                }
                (Self::LastKey, _, Ok(Answer::Keys(mut keys))) => {
                    keys.pop();
                    Ok(Answer::Keys(keys))
                }
                (_, _, answer) => answer,
            }
        }
    }

    // ------------------------------------------------------------ comparing

    #[derive(Default)]
    struct Tally(Mutex<BTreeMap<String, usize>>);

    impl Tally {
        fn add(&self, what: impl Into<String>) {
            *self.0.lock().unwrap().entry(what.into()).or_default() += 1;
        }
        fn when(&self, holds: bool, what: &str) {
            if holds {
                self.add(what);
            }
        }
        /// The counts hold for the fixed seed and number of cases only.
        #[track_caller]
        fn check(self, want: &[(&str, usize)]) {
            let got = self.0.into_inner().unwrap();
            let got: Vec<(&str, usize)> = got.iter().map(|(k, &n)| (k.as_str(), n)).collect();
            let set = |name| std::env::var_os(name).is_some();
            if !set("PROPTEST_CASES") && !set("PROPTEST_RNG_SEED") {
                let lines = got.iter().map(|row| format!("        {row:?},\n"));
                assert_eq!(got, want, "found:\n{}", lines.collect::<String>());
            }
        }
    }

    /// One call on both sides, and on the evaluator again with a budget that need not
    /// suffice. The answer of the model, or the first difference.
    fn compare(
        ours: &Reference,
        theirs: &Evaluator,
        call: Call,
        work: usize,
        planted: Planted,
        tally: &Tally,
    ) -> Result<Result<Answer, Fault>, String> {
        let want = ours.ask(call).map_err(|faults| {
            // A set of the model gives these two by the type of a plan's faults.
            let same = |fault| match fault {
                Fault::Master(model::PlanFault::Cursor) => Fault::Cursor,
                Fault::Master(model::PlanFault::RangeOrPageSize) => Fault::RangeOrPageSize,
                fault => fault,
            };
            faults.into_iter().map(same).collect::<Vec<_>>()
        });
        // "The fault that is reported is the first of theirs in the fixed order of a set".
        // The model has them in the order of its type, which is the same for these three.
        let known = [Fault::MissingTime, Fault::RepeatedTime, Fault::OutOfRange];
        let ranks = |faults: &Vec<Fault>| {
            let place = |fault| {
                known
                    .iter()
                    .position(|own| own == fault)
                    .expect("one of these")
            };
            let places: Vec<usize> = faults.iter().map(place).collect();
            assert!(places.is_sorted(), "{faults:?}");
        };
        if let Err(faults) = &want {
            if faults.len() > 1 {
                ranks(faults);
                tally.add(format!(
                    "{} that fails in {} ways",
                    name(call),
                    faults.len()
                ));
            }
            tally.add(format!("{} with {:?}", name(call), faults[0]));
        }
        tally.add(name(call));
        let last = planted == Planted::LastFault;
        let want = want.map_err(|faults| faults[0]);
        let ask = |work| theirs.ask(planted.call(call), work);
        let found = ask(WORK);
        let mut got = planted.answer(call, found.clone().map_err(fault));
        if last && ours.ask(call).is_err_and(|faults| faults.len() > 1) {
            got = got.map_err(|_| *ours.ask(call).unwrap_err().last().unwrap());
        }
        if let (Planted::SecondAfterAStart, Call::Matches(t, 0)) = (planted, call) {
            if t > FIRST && ask(WORK) == Ok(Answer::Is(false)) {
                got = theirs.ask(Call::Matches(t - 1, 0), WORK).map_err(fault);
            }
        }
        if got != want {
            return Err(format!("{call:?}\nmodel     {want:?}\nevaluator {got:?}"));
        }
        // "An outcome other than BudgetExceeded under one budget is its outcome under
        // every larger one."
        match ask(work) {
            Err(engine::Error::BudgetExceeded) => tally.add("too small a budget"),
            other if other == found => tally.add("a small budget that suffices"),
            other => {
                return Err(format!(
                    "{call:?}\nbudget {work}: {other:?}\nelse {found:?}"
                ))
            }
        }
        Ok(want)
    }

    fn name(call: Call) -> &'static str {
        match call {
            Call::Items(_, None, _) => "overlapping",
            Call::Items(..) => "resume_overlapping",
            Call::Starts(_, None, _) => "between",
            Call::Starts(..) => "resume",
            Call::Next(_) => "next",
            Call::AtOrAfter(..) => "next_at_or_after",
            Call::Matches(..) => "matches",
            Call::Unmatched => "unmatched",
        }
    }

    /// The instants beside which the queries begin and end: the starts, the ends and the
    /// keys of the items near a change or near where a range brings one, and those places.
    fn spots(drawn: &Drawn, series: &model::Series) -> BTreeSet<i64> {
        let changes = [drawn.place.1, drawn.place.2].map(instant);
        let moves = drawn.overrides.iter().map(|o| drawn.moves(o));
        let moves: Vec<i64> = moves.chain([0]).collect();
        let hot = changes
            .iter()
            .flat_map(|t| moves.iter().map(move |by| t + by));
        let hot: BTreeSet<i64> = hot.map(|t| t.clamp(FIRST, LAST)).collect();
        let near = |t: i64| hot.iter().any(|at| (at - t).abs() <= 4 * DAY);
        let until = hot.last().unwrap() + 4 * DAY;
        let items = series.items(until.min(LAST + 1)).into_iter();
        let items = items.filter(|item| near(item.start));
        let mut spots: BTreeSet<i64> = items.flat_map(|i| [i.start, i.end, i.key]).collect();
        spots.extend(hot);
        spots
    }

    /// The calls of a query, each compared. A walk has the pages that follow.
    fn asked(
        ask: &Ask,
        spots: &[i64],
        of_set: bool,
        compare: &mut dyn FnMut(Call) -> Result<Result<Answer, Fault>, String>,
        tally: &Tally,
    ) -> Result<(), String> {
        let place = |(at, beside): &Spot| (at.get(spots) + beside).clamp(FIRST, LAST);
        let nanos = match of_set {
            // The queries for starts of a set take whole seconds.
            true if ask.kind != Kind::Items => (0, 0),
            _ => ask.nanos,
        };
        let from = place(&ask.from);
        match ask.kind {
            Kind::Next => return compare(Call::Next(from)).map(drop),
            Kind::AtOrAfter if of_set => return compare(Call::Next(from)).map(drop),
            Kind::AtOrAfter => return compare(Call::AtOrAfter(from, nanos.0)).map(drop),
            Kind::Matches => return compare(Call::Matches(from, nanos.0)).map(drop),
            Kind::Items | Kind::Starts => {}
        }
        let to = match ask.short {
            Some(length) => (from + length).min(LAST),
            None => place(&ask.to),
        };
        let mut bounds = [(from, nanos.0), (to, nanos.1)];
        // One window in ten that would end before it starts stays so.
        if ask.work % 10 > 0 {
            bounds.sort_unstable();
        }
        let bounds = Bounds {
            from: bounds[0],
            to: bounds[1],
        };
        let end = bounds.model().to.ceil();
        let (start, key) = (place(&ask.at.0), place(&ask.at.1));
        let (mut last, walk) = match ask.cursor {
            Cursor::Walk => (None, true),
            Cursor::Item => (Some((start.min(end - 1), key)), true),
            Cursor::Any => (Some((start, key)), false),
            Cursor::Last => (Some((end - 1, key)), false),
            Cursor::Past => (Some((end, key)), false),
        };
        // In a set the key is the start, and one other cursor in four is refused.
        if of_set && ask.work % 4 > 0 {
            last = last.map(|(start, _)| (start, start));
        }
        let valid = |t: i64| (FIRST..=LAST).contains(&t);
        last = last.filter(|&(start, _)| valid(start));
        let mut pages = 0;
        loop {
            let call = match ask.kind {
                Kind::Items => Call::Items(bounds, last, ask.size),
                _ => Call::Starts(bounds, last.map(|last| last.0), ask.size),
            };
            let answer = compare(call)?;
            if last.is_some_and(|last| last.0 == end - 1) && bounds.from < bounds.to {
                tally.add("a cursor in the last second of a window");
                let found = matches!(&answer, Ok(Answer::Items(items, _)) if !items.is_empty());
                tally.when(found, "the same with an item behind it");
                let time = [Err(Fault::MissingTime), Err(Fault::RepeatedTime)].contains(&answer);
                tally.when(time, "the same with a rejected label");
            }
            last = match answer {
                Ok(Answer::Items(_, more)) => more,
                Ok(Answer::Starts(_, more)) => more.map(|start| (start, start)),
                _ => None,
            };
            pages += 1;
            if last.is_none() || !walk || pages == 6 {
                tally.when(pages > 1, "queries of several pages");
                return Ok(());
            }
        }
    }

    /// What a series that is built has, for the counts.
    fn describe(drawn: &Drawn, text: &Text, series: &model::Series, tally: &Tally) {
        let live = |o: &&Override| !o.cancelled;
        let ranges = || drawn.overrides.iter().filter(|o| o.range);
        let master = drawn.master.as_ref();
        tally.when(master.is_none(), "series without a master");
        tally.when(master.is_some_and(|m| m.cancelled), "cancelled masters");
        tally.when(drawn.overrides.is_empty(), "series without overrides");
        tally.when(ranges().filter(live).count() > 0, "series with a range");
        tally.when(ranges().count() > 1, "series with several ranges");
        tally.when(
            ranges().any(|o| o.cancelled),
            "series with a cancelled range",
        );
        let first = ranges().map(|o| drawn.label(o.key)).min();
        let single = |o: &Override| !o.range && first.is_some_and(|key| drawn.label(o.key) > key);
        tally.when(
            drawn.overrides.iter().any(single),
            "series with a single override after a range",
        );
        let keys: BTreeSet<i64> = drawn.overrides.iter().map(|o| drawn.label(o.key)).collect();
        tally.when(
            keys.len() < drawn.overrides.len(),
            "series with two overrides of a key",
        );
        if let Ok(unmatched) = series.unmatched() {
            let some = !unmatched.is_empty() && master.is_some();
            tally.when(some, "series with a key that is no instance");
        }
        let exdates = |(text, ..): &(String, _, _)| text.contains("\nEXDATE");
        tally.when(
            text.master.as_ref().is_some_and(exdates),
            "series with EXDATE",
        );
        tally.when(drawn.far, "series from one change to another");
        tally.add(format!("{:?} series", drawn.basis));
    }

    /// Whether a series waits for step 2 of #241: the evaluator refuses a form that the model
    /// accepts, with a fault of before, and an override or the master has the form. The number
    /// of these is pinned, so it fails as soon as the evaluator accepts them. Step 2 removes it.
    fn waits(text: &Text, got: Fault) -> bool {
        let form = |part: &str| {
            let lines: Vec<String> = part.lines().map(str::to_ascii_uppercase).collect();
            let name = |line: &str| line.split([':', ';']).next().unwrap().to_string();
            let named = |of: &'static str| lines.iter().filter(move |line| name(line) == of);
            let zoned = |line: &String| line.contains("TZID=") || line.ends_with('Z');
            let zero = |line: &String| {
                let value = line.rsplit(':').next().unwrap();
                value.ends_with('T') || !value.contains(|c: char| ('1'..='9').contains(&c))
            };
            match got {
                Fault::MixedTimeBases => named("DTSTART").chain(named("DTEND")).any(zoned),
                Fault::Invalid => {
                    // An end at the start, a length of zero, a line that is repeated and an
                    // UNTIL before the start.
                    named("DTEND").next().is_some()
                        || named("DURATION").any(zero)
                        || ["STATUS", "SEQUENCE"]
                            .iter()
                            .any(|&of| named(of).count() > 1)
                        || named("RRULE").any(|line| line.contains("UNTIL="))
                }
                _ => false,
            }
        };
        let master = text.master.iter().map(|master| &master.0);
        master.chain(&text.overrides).any(|part| form(part))
    }

    /// A series on both sides, or none if both refuse it with the same fault or it
    /// [waits](waits).
    fn built(
        text: &Text,
        given: &Text,
        tally: &Tally,
    ) -> Result<Option<(model::Series, engine::Series)>, String> {
        match (text.model(), given.engine().map_err(fault)) {
            (Ok(ours), Ok(theirs)) => Ok(Some((ours, theirs))),
            (Err(want), Err(got)) if want == got => {
                tally.add(format!("refused: {want:?}"));
                Ok(None)
            }
            (_, Err(got)) if waits(given, got) => {
                tally.add("waits for step 2 of #241");
                Ok(None)
            }
            (want, got) => {
                let (want, got) = (want.map(drop), got.map(drop));
                Err(format!("building\nmodel     {want:?}\nevaluator {got:?}"))
            }
        }
    }

    fn check(drawn: &Drawn, asks: &[Ask], planted: Planted, tally: &Tally) -> Result<(), String> {
        let text = drawn.text();
        let differs = |how: String| format!("{how}\n{text:#?}");
        let Some((ours, theirs)) = built(&text, &planted.text(drawn), tally).map_err(differs)?
        else {
            return Ok(());
        };
        describe(drawn, &text, &ours, tally);
        let spots: Vec<i64> = spots(drawn, &ours).into_iter().collect();
        let (ours, theirs) = (Reference::Series(&ours), Evaluator::Series(&theirs));
        let one = |call, work| compare(&ours, &theirs, call, work, planted, tally);
        one(Call::Unmatched, asks[0].work)
            .map(drop)
            .map_err(differs)?;
        // The most ordinary question: what comes after the instance before a changed one?
        for key in drawn.overridden() {
            let last = one(Call::Next(key - 1), WORK).map_err(differs)?;
            let changed = !matches!(last, Ok(Answer::Next(Some(t))) if t == key);
            tally.when(changed, "next at an overridden key");
        }
        for ask in asks {
            let mut one = |call| one(call, ask.work);
            asked(ask, &spots, false, &mut one, tally).map_err(differs)?;
        }
        Ok(())
    }

    /// A member of a set.
    #[derive(Clone, Debug)]
    struct Part {
        drawn: Drawn,
        included: bool,
        /// It has the rule, the basis and the policy of the first member.
        aligned: bool,
        /// It is in a set of its own with the others that are.
        inner: bool,
    }

    fn parts() -> impl Strategy<Value = Vec<Part>> {
        let part = |included| {
            let flags = (
                prop::bool::weighted(included),
                prop::bool::weighted(0.6),
                prop::bool::weighted(0.2),
            );
            (drawn(), flags).prop_map(|(drawn, (included, aligned, inner))| Part {
                drawn,
                included,
                aligned,
                inner,
            })
        };
        let rest = prop::collection::vec(part(0.5), 0..3);
        (part(1.0), rest).prop_map(|(first, rest)| {
            let mut all = vec![first];
            all.extend(rest);
            let first = all[0].drawn.clone();
            for part in &mut all {
                let own = &mut part.drawn;
                (own.place, own.far) = (first.place, first.far);
                if part.aligned {
                    (own.basis, own.policy) = (first.basis, first.policy);
                    if let (Some(own), Some(first)) = (&mut own.master, &first.master) {
                        (own.start, own.rule) = (first.start, first.rule);
                    }
                }
                // A set whose exclusions remove every start is read to the last year.
                if let Some(master) = &mut own.master {
                    if let Bound::Endless = master.bound {
                        master.bound = Bound::Until(14);
                    }
                }
            }
            all
        })
    }

    fn check_set(parts: &[Part], asks: &[Ask], tally: &Tally) -> Result<(), String> {
        let texts: Vec<Text> = parts.iter().map(|part| part.drawn.text()).collect();
        let sides: Vec<_> = parts.iter().map(|p| (p.included, p.inner)).collect();
        let differs = |how: String| format!("{how}\n(included, inner) {sides:?}\n{texts:#?}");
        let (mut ours, mut theirs) = (Vec::new(), engine::RecurrenceSet::new());
        let (mut own, mut inner) = (Vec::new(), engine::RecurrenceSet::new());
        let mut all = BTreeSet::new();
        let mut counts = [0; 4];
        for (part, text) in parts.iter().zip(&texts) {
            let Some((model, series)) = built(text, text, tally).map_err(differs)? else {
                continue;
            };
            all.extend(spots(&part.drawn, &model));
            let side = if part.included {
                Side::Include
            } else {
                Side::Exclude
            };
            let (list, set) = match part.inner {
                true => (&mut own, &mut inner),
                false => (&mut ours, &mut theirs),
            };
            list.push((side, model::duration_reference::Source::from(model)));
            let cancelled = text.master.as_ref().is_some_and(|master| master.2);
            let plan = match text.overrides.is_empty() && !cancelled {
                true => text.plan().expect("it was compiled before"),
                false => None,
            };
            counts[0] += usize::from(!part.included);
            counts[1] += usize::from(part.inner);
            counts[2] += usize::from(plan.is_some());
            counts[3] += 1;
            let old = std::mem::take(set);
            *set = match (plan, part.included) {
                (Some(plan), true) => old.include(plan),
                (Some(plan), false) => old.exclude(plan),
                (None, true) => old.include(series),
                (None, false) => old.exclude(series),
            };
        }
        if counts[3] == 0 {
            return Ok(());
        }
        if !own.is_empty() {
            ours.push((Side::Include, model::Set::of(own).member()));
            theirs = theirs.include(inner);
        }
        tally.add("sets");
        tally.when(counts[3] > 1, "sets of several members");
        tally.when(counts[0] > 0, "sets that exclude a member");
        tally.when(counts[1] > 0, "sets with a set in them");
        tally.when(counts[2] > 0, "sets with a plan");
        let ours = model::Set::of(ours);
        let spots: Vec<i64> = all.into_iter().collect();
        let (ours, theirs) = (Reference::Set(&ours), Evaluator::Set(&theirs));
        for ask in asks {
            let mut one = |call| compare(&ours, &theirs, call, ask.work, Planted::Nothing, tally);
            asked(ask, &spots, true, &mut one, tally).map_err(differs)?;
        }
        Ok(())
    }

    fn asks(count: usize) -> impl Strategy<Value = Vec<Ask>> {
        prop::collection::vec(ask(), count..=count)
    }

    // A saved failure would be replayed on top of the cases and counted. The failure prints
    // the shrunk series: add it to the hand-derived cases.
    fn config(cases: u32) -> Config {
        Config {
            failure_persistence: None,
            ..kit::config(cases, SEED)
        }
    }

    const SERIES: u32 = 3_000;

    #[test]
    fn series_equal_the_model() {
        let tally = Tally::default();
        let strategy = || (drawn(), asks(6));
        kit::on_every_core(config(SERIES), file!(), strategy, |(drawn, asks)| {
            if let Err(how) = check(&drawn, &asks, Planted::Nothing, &tally) {
                panic!("{how}");
            }
        });
        tally.check(&[
            ("Date series", 411),
            ("Floating series", 281),
            ("Utc series", 239),
            ("Zoned series", 1576),
            ("a cursor in the last second of a window", 2969),
            ("a small budget that suffices", 16119),
            ("between", 1351),
            ("between that fails in 2 ways", 9),
            ("between with InputLimit", 18),
            ("between with MissingTime", 33),
            ("between with RangeOrPageSize", 45),
            ("between with RepeatedTime", 18),
            ("cancelled masters", 193),
            ("matches", 1824),
            ("matches that fails in 2 ways", 4),
            ("matches with MissingTime", 37),
            ("matches with RepeatedTime", 11),
            ("next", 2925),
            ("next at an overridden key", 700),
            ("next that fails in 2 ways", 4),
            ("next with MissingTime", 80),
            ("next with RepeatedTime", 21),
            ("next_at_or_after", 1903),
            ("next_at_or_after that fails in 2 ways", 6),
            ("next_at_or_after with MissingTime", 55),
            ("next_at_or_after with RepeatedTime", 18),
            ("overlapping", 2035),
            ("overlapping that fails in 2 ways", 15),
            ("overlapping with InputLimit", 16),
            ("overlapping with MissingTime", 68),
            ("overlapping with OutOfRange", 25),
            ("overlapping with RangeOrPageSize", 66),
            ("overlapping with RepeatedTime", 29),
            ("queries of several pages", 598),
            ("refused: Invalid", 172),
            ("refused: MissingTime", 110),
            ("refused: OutOfRange", 63),
            ("refused: RepeatedTime", 48),
            ("resume", 2819),
            ("resume with Cursor", 1100),
            ("resume with InputLimit", 8),
            ("resume with MissingTime", 31),
            ("resume with RangeOrPageSize", 19),
            ("resume with RepeatedTime", 13),
            ("resume_overlapping", 4967),
            ("resume_overlapping that fails in 2 ways", 8),
            ("resume_overlapping with Cursor", 773),
            ("resume_overlapping with InputLimit", 34),
            ("resume_overlapping with MissingTime", 62),
            ("resume_overlapping with OutOfRange", 15),
            ("resume_overlapping with RangeOrPageSize", 94),
            ("resume_overlapping with RepeatedTime", 44),
            ("series from one change to another", 428),
            ("series with EXDATE", 1016),
            ("series with a cancelled range", 355),
            ("series with a key that is no instance", 1272),
            ("series with a range", 1385),
            ("series with a single override after a range", 762),
            ("series with several ranges", 992),
            ("series with two overrides of a key", 414),
            ("series without a master", 145),
            ("series without overrides", 348),
            ("the same with a rejected label", 84),
            ("the same with an item behind it", 62),
            ("too small a budget", 4212),
            ("unmatched", 2507),
            ("unmatched with MissingTime", 32),
            ("unmatched with RepeatedTime", 8),
            ("waits for step 2 of #241", 100),
        ]);
    }

    const FAILING: u32 = 400;

    /// The first range moves the labels at one change to the other change, and the second range
    /// has labels of its own there. So two sources fail near one instant, in different ways, and
    /// which fault counts depends on the items between them. Random queries rarely meet that.
    #[test]
    fn two_failing_sources_equal_the_model() {
        let tally = Tally::default();
        let strategy = || {
            let at = (2..4i64, 0..2i64, 12..36i64);
            (series(true), at, -3..4i64, -3..4i64)
        };
        let run = |(mut drawn, (start, first, second), across, by): (Drawn, _, _, _)| {
            drawn.basis = Basis::Zoned;
            drawn.policy = model::Policy {
                gap: model::Gap::Reject,
                fold: model::Fold::Reject,
            };
            let Some(master) = &mut drawn.master else {
                return;
            };
            master.start = start;
            master.rule = Rule::TwoHours(true);
            master.dates.clear();
            master.cancelled = false;
            drawn.overrides.truncate(2);
            (drawn.overrides[0].key, drawn.overrides[1].key) = ((first, 0), (second, 0));
            drawn.overrides[0].start = Moved::Across(across);
            drawn.overrides[1].start = Moved::By(by);
            let text = drawn.text();
            let check = || {
                let Some((ours, theirs)) = built(&text, &text, &tally)? else {
                    return Ok(());
                };
                tally.add("built");
                let (ours, theirs) = (Reference::Series(&ours), Evaluator::Series(&theirs));
                let change = instant(drawn.place.2);
                for from in (-4..7).map(|half| change + half * HALF) {
                    let bounds = |to: i64| Bounds {
                        from: (from, 0),
                        to: (to, 0),
                    };
                    for call in [
                        Call::Next(from),
                        Call::Starts(bounds(from + HALF), None, 1),
                        Call::Items(bounds(from + HALF), None, 1),
                        Call::Items(bounds(from + DAY), None, 3),
                    ] {
                        let _ = compare(&ours, &theirs, call, WORK, Planted::Nothing, &tally)?;
                    }
                }
                Ok::<_, String>(())
            };
            if let Err(how) = check() {
                panic!("{how}\n{text:#?}");
            }
        };
        kit::on_every_core(config(FAILING), file!(), strategy, run);
        tally.check(&[
            ("a small budget that suffices", 14740),
            ("between", 3685),
            ("between that fails in 2 ways", 364),
            ("between with MissingTime", 1401),
            ("between with RepeatedTime", 380),
            ("built", 335),
            ("next", 3685),
            ("next that fails in 2 ways", 409),
            ("next with MissingTime", 1433),
            ("next with RepeatedTime", 312),
            ("overlapping", 7370),
            ("overlapping that fails in 2 ways", 1326),
            ("overlapping with MissingTime", 3295),
            ("overlapping with RepeatedTime", 1135),
            ("refused: Invalid", 19),
            ("refused: MissingTime", 3),
            ("refused: RepeatedTime", 2),
            ("waits for step 2 of #241", 13),
        ]);
    }

    const SETS: u32 = 1_000;

    #[test]
    fn sets_with_series_equal_the_model() {
        let tally = Tally::default();
        let strategy = || (parts(), asks(5));
        kit::on_every_core(config(SETS), file!(), strategy, |(parts, asks)| {
            if let Err(how) = check_set(&parts, &asks, &tally) {
                panic!("{how}");
            }
        });
        tally.check(&[
            ("a cursor in the last second of a window", 907),
            ("a small budget that suffices", 3912),
            ("between", 400),
            ("between that fails in 2 ways", 2),
            ("between with InputLimit", 1),
            ("between with MissingTime", 13),
            ("between with RangeOrPageSize", 11),
            ("between with RepeatedTime", 9),
            ("matches", 567),
            ("matches with MissingTime", 15),
            ("matches with RepeatedTime", 5),
            ("next", 1109),
            ("next that fails in 2 ways", 11),
            ("next with MissingTime", 46),
            ("next with RepeatedTime", 15),
            ("overlapping", 637),
            ("overlapping that fails in 2 ways", 1),
            ("overlapping with InputLimit", 7),
            ("overlapping with MissingTime", 16),
            ("overlapping with OutOfRange", 2),
            ("overlapping with RangeOrPageSize", 33),
            ("overlapping with RepeatedTime", 6),
            ("queries of several pages", 184),
            ("refused: Invalid", 113),
            ("refused: MissingTime", 64),
            ("refused: OutOfRange", 43),
            ("refused: RepeatedTime", 36),
            ("resume", 865),
            ("resume with Cursor", 375),
            ("resume with InputLimit", 2),
            ("resume with MissingTime", 4),
            ("resume with RangeOrPageSize", 4),
            ("resume with RepeatedTime", 3),
            ("resume_overlapping", 1530),
            ("resume_overlapping that fails in 2 ways", 3),
            ("resume_overlapping with Cursor", 435),
            ("resume_overlapping with InputLimit", 7),
            ("resume_overlapping with MissingTime", 11),
            ("resume_overlapping with OutOfRange", 8),
            ("resume_overlapping with RangeOrPageSize", 15),
            ("resume_overlapping with RepeatedTime", 7),
            ("sets", 923),
            ("sets of several members", 561),
            ("sets that exclude a member", 379),
            ("sets with a plan", 191),
            ("sets with a set in them", 326),
            ("too small a budget", 1196),
            ("waits for step 2 of #241", 75),
        ]);
    }

    // ------------------------------------------------------------ faults of building

    /// Masters in June 2024: in New York, in UTC, with a DATE and without a zone.
    const MASTERS: [&str; 4] = [
        "DTSTART;TZID=America/New_York:20240603T120000\nRRULE:FREQ=DAILY;COUNT=5",
        "DTSTART:20240603T160000Z\nDURATION:PT1H\nRRULE:FREQ=DAILY;COUNT=5",
        "DTSTART;VALUE=DATE:20240603\nRRULE:FREQ=DAILY;COUNT=5",
        "DTSTART:20240603T120000\nDURATION:P1D\nRRULE:FREQ=DAILY;COUNT=5",
    ];
    /// What follows the name of a RECURRENCE-ID, a DTSTART or a DTEND. The first four fit
    /// the masters, one each.
    const DATES: [&str; 31] = [
        ";TZID=America/New_York:20240604T120000",
        ":20240604T160000Z",
        ";VALUE=DATE:20240604",
        ":20240604T120000",
        ";TZID=America/New_York:20240605T120000",
        ":20240605T160000Z",
        ";VALUE=DATE:20240605",
        ":20240605T120000",
        ";TZID=\"America/New_York\":20240604T150000",
        ";VALUE=DATE-TIME:20240604T190000Z",
        ";tzid=America/New_York;value=date-time:20240604t150000",
        ";TZID=Europe/Berlin:20240604T210000",
        ";TZID=America/New_York:20240310T023000",
        ";TZID=America/New_York:20241103T013000",
        ";TZID=America/New_York:20240604T160000Z",
        ";TZID=America/New_York;VALUE=DATE:20240604",
        ";TZID=:20240604T120000",
        ";TZID=America/New_York;TZID=America/New_York:20240604T120000",
        ";VALUE=TIME:120000",
        ";VALUE=PERIOD:20240604T160000Z/PT1H",
        ";X-A=1:20240604T160000Z",
        ";X-A:20240604T160000Z",
        ";X-A=:20240604T160000Z",
        ";VALUE=DATE:20240604T120000",
        ":20240604",
        ":2024",
        ":20240231T120000Z",
        ":20240604T160060Z",
        ":20240604T250000Z",
        ":",
        ";TZID=America/New_York:99991231T230000",
    ];
    /// Parameters of a RECURRENCE-ID, before those of the date.
    const RANGES: [&str; 7] = [
        ";RANGE=THISANDFUTURE",
        ";range=thisandfuture",
        ";RANGE=THISANDPRIOR",
        ";RANGE=ALL",
        ";RANGE=",
        ";RANGE",
        ";RANGE=THISANDFUTURE;RANGE=THISANDFUTURE",
    ];
    const LINES: [&str; 35] = [
        "DURATION:PT1H",
        "DURATION:P1D",
        "DURATION:P1DT1H",
        "DURATION:PT0S",
        "DURATION:-PT1H",
        "DURATION:P1Y",
        "DURATION:1H",
        "DURATION;X-A=1:PT1H",
        "DURATION:P3652059D",
        "STATUS:CANCELLED",
        "STATUS:CANCELLED",
        "STATUS:CONFIRMED",
        "STATUS;X-A=1:CANCELLED",
        "SEQUENCE:0",
        "SEQUENCE:2",
        "SEQUENCE:-1",
        "SEQUENCE:x",
        "SEQUENCE:",
        "SEQUENCE:2147483647",
        "SEQUENCE:2147483648",
        "SEQUENCE;X-A=1:1",
        "DTSTAMP:20240601T000000Z",
        "DTSTAMP:20240602T000000Z",
        "DTSTAMP:20240601T000000",
        "DTSTAMP;TZID=America/New_York:20240601T000000Z",
        "DTSTAMP;VALUE=DATE:20240601",
        "DTSTAMP:x",
        "DTSTAMP:20240601T000060Z",
        "RRULE:FREQ=DAILY",
        "RDATE:20240604T160000Z",
        "EXDATE:20240604T160000Z",
        "EXRULE:FREQ=DAILY",
        "SUMMARY:moved",
        "SUMMARY:moved",
        "X-B;X-A=1:1",
    ];

    /// The lines of an override in any order, most of them good.
    fn lines(own: usize) -> impl Strategy<Value = String> {
        let date = || prop_oneof![5 => Just(own), 2 => Just(own + 4), 3 => 0..DATES.len()];
        let date = move || date().prop_map(|at| DATES[at]);
        let range = prop_oneof![
            5 => Just(""),
            2 => Just(RANGES[0]),
            1 => select(RANGES.to_vec()),
        ];
        let key = (range, date()).prop_map(|(range, date)| format!("RECURRENCE-ID{range}{date}"));
        let line = prop_oneof![
            4 => date().prop_map(|date| format!("DTSTART{date}")),
            3 => date().prop_map(|date| format!("DTEND{date}")),
            6 => select(LINES.to_vec()).prop_map(String::from),
        ];
        let keys = prop::collection::vec(key, 1..=1).boxed();
        let keys = prop_oneof![12 => keys.clone(), 1 => (keys.clone(), keys).prop_map(|(a, b)| [a, b].concat())];
        (keys, prop::collection::vec(line, 0..5))
            .prop_map(|(keys, lines)| [keys, lines].concat())
            .prop_shuffle()
            .prop_map(|lines| lines.join("\n"))
    }

    fn written() -> impl Strategy<Value = Text> {
        let zones = prop_oneof![5 => Just("America/New_York"), 1 => Just("Europe/Berlin")];
        let master = (0..MASTERS.len(), prop::bool::weighted(0.7), any::<bool>());
        (master, zones, any::<bool>()).prop_flat_map(|((own, with, cancelled), zone, strict)| {
            // A TZID in a master is the name of its zone, and one in UTC has no other.
            let zone = match (with, own) {
                (true, 0) => "America/New_York",
                (true, 1) => "UTC",
                _ => zone,
            };
            let master = with.then(|| (MASTERS[own].to_string(), None, cancelled));
            let policy = match strict {
                true => model::Policy {
                    gap: model::Gap::Reject,
                    fold: model::Fold::Reject,
                },
                false => model::PRE_TRANSITION,
            };
            prop::collection::vec(lines(own), 1..4).prop_map(move |overrides| Text {
                master: master.clone(),
                overrides,
                zone,
                policy,
            })
        })
    }

    const WRITTEN: u32 = 10_000;

    /// Overrides of good and faulty lines in any order: whether the series is built, the
    /// fault if it is not, and else every item and every key without an instance.
    #[test]
    fn faults_of_building_equal_the_model() {
        let tally = Tally::default();
        kit::on_every_core(config(WRITTEN), file!(), written, |text| {
            let check = || {
                let Some((ours, theirs)) = built(&text, &text, &tally)? else {
                    return Ok(());
                };
                tally.add("built");
                let (ours, theirs) = (Reference::Series(&ours), Evaluator::Series(&theirs));
                let all = Bounds {
                    from: (FIRST, 0),
                    to: (LAST, 0),
                };
                for call in [Call::Items(all, None, 100), Call::Unmatched] {
                    let _ = compare(&ours, &theirs, call, WORK, Planted::Nothing, &tally)?;
                }
                Ok::<_, String>(())
            };
            if let Err(how) = check() {
                panic!("{how}\n{text:#?}");
            }
        });
        tally.check(&[
            ("a small budget that suffices", 2122),
            ("built", 1061),
            ("overlapping", 1061),
            ("refused: ExpectedUtc", 466),
            ("refused: Invalid", 4446),
            ("refused: LeapSecond", 327),
            ("refused: MissingTime", 25),
            ("refused: MissingZone", 131),
            ("refused: MixedTimeBases", 1219),
            ("refused: OutOfRange", 59),
            ("refused: Parameter", 611),
            ("refused: Property", 1169),
            ("refused: RepeatedTime", 19),
            ("refused: ValueType", 279),
            ("unmatched", 1061),
            ("waits for step 2 of #241", 188),
        ]);
    }

    // ------------------------------------------------------------ planted

    /// Each planted fault is found in the first series of the fixed seed.
    #[test]
    fn planted_faults_are_found() {
        let config = Config {
            rng_seed: proptest::test_runner::RngSeed::Fixed(SEED),
            ..Config::default()
        };
        let mut left: Vec<Planted> = PLANTED.to_vec();
        let mut runner = TestRunner::new(config);
        let strategy = (drawn(), asks(6));
        let mut found = Vec::new();
        for at in 0..SERIES {
            let (drawn, asks) = strategy.new_tree(&mut runner).unwrap().current();
            left.retain(|&planted| {
                let caught = check(&drawn, &asks, planted, &Tally::default()).is_err();
                if caught {
                    found.push((planted, at));
                }
                !caught
            });
            if left.is_empty() {
                break;
            }
        }
        println!("{found:?}");
        assert!(left.is_empty(), "not found: {left:?}, found: {found:?}");
    }
}
