//! Tests of the model of a set, each from a sentence of "When a member of a set
//! fails", "Civil range errors at a transition" or "Search and work" in
//! docs/engine.md. No test here asks the evaluator or reads the table of cases.
use super::{instant, strict, zone, STRICT};
use crate::duration_reference::*;

const NEW_YORK: &str = "America/New_York";
const MISSING: Answer = Answer::Fails(Fault::MissingTime);
const REPEATED: Answer = Answer::Fails(Fault::RepeatedTime);
const BEYOND: Answer = Answer::Fails(Fault::OutOfRange);
use Side::{Exclude, Include};

/// Rejects every label in a gap or an overlap.
fn new_york(rest: &str) -> Source {
    let text = format!("DTSTART;TZID={NEW_YORK}:{rest}");
    strict(&text, &zone(NEW_YORK))
}

/// Starts in UTC, without a length.
fn at(starts: &[&str]) -> Source {
    let starts = starts.iter().map(|text| instant(text));
    Plan::from_starts(starts, &Zone::utc(), PRE_TRANSITION).into()
}

fn window(from: &str, to: &str) -> Window {
    Window::whole(instant(from), instant(to))
}

fn page(items: &[&str], more: Option<&str>) -> Answer {
    let items = items.iter().map(|text| (instant(text), instant(text)));
    Answer::Page(Page {
        items: items.collect(),
        more: more.map(instant),
    })
}

/// Every order of the members of a set. `make` gives them anew each time.
fn orders<const N: usize>(make: impl Fn() -> [(Side, Source); N]) -> Vec<Source> {
    let mut places: Vec<Vec<usize>> = vec![vec![]];
    for _ in 0..N {
        let longer = |order: &Vec<usize>| {
            let left = (0..N).filter(|at| !order.contains(at));
            left.map(|at| [&order[..], &[at]].concat())
                .collect::<Vec<_>>()
        };
        places = places.iter().flat_map(longer).collect();
    }
    let set = |order: &Vec<usize>| {
        let mut members = make().map(Some);
        Source::Set(
            order
                .iter()
                .map(|&at| members[at].take().unwrap())
                .collect(),
        )
    };
    places.iter().map(set).collect()
}

/// `end_of`, as an answer about the start alone.
fn has(source: &Source, t: &str) -> Result<bool, Answer> {
    source.end_of(instant(t)).map(|end| end.is_some())
}

const SEVEN: &str = "20240310T070000Z";
/// Daily at 02:30. The label of March 10 is missing, from 06:30Z to 07:30Z.
const G: &str = "20240308T023000\nRRULE:FREQ=DAILY";
/// The one label left is November 3, 2024 01:30, repeated at 05:30Z and 06:30Z.
const FOLD: &str = "20241006T013000\nRRULE:FREQ=WEEKLY;INTERVAL=4;UNTIL=20241110T000000Z\n\
                    EXDATE;TZID=America/New_York:20241006T013000";
/// The one label left is March 9, 2025 02:30, missing from 06:30Z to 07:30Z.
const GAP: &str = "20250209T023000\nRRULE:FREQ=WEEKLY;INTERVAL=4;UNTIL=20250320T000000Z\n\
                   EXDATE;TZID=America/New_York:20250209T023000";

/// "Examples of a failing member": the table, row by row, in every order.
#[test]
fn the_examples_of_a_failing_member() {
    let g = || new_york(G);
    let s = || at(&[SEVEN]);
    let both = || Source::Set(vec![(Include, g()), (Include, s())]);
    let whole = window("20240310T000000Z", "20240310T080000Z");
    let check = |sets: Vec<Source>, matches: Result<bool, Answer>, between: Answer| {
        for set in sets {
            assert_eq!(has(&set, SEVEN), matches, "{set:?}");
            assert_eq!(set.query(whole, None, 9), between, "{set:?}");
        }
    };
    check(
        orders(|| [(Include, g()), (Include, s())]),
        Err(MISSING),
        MISSING,
    );
    check(
        orders(|| [(Include, s()), (Exclude, g())]),
        Err(MISSING),
        MISSING,
    );
    let sets = orders(|| [(Include, s()), (Exclude, g()), (Exclude, s())]);
    check(sets, Ok(false), page(&[], None));
    let sets = orders(|| [(Include, g()), (Include, s()), (Exclude, s())]);
    check(sets, Err(MISSING), MISSING);
    let sets = orders(|| [(Include, s()), (Exclude, both())]);
    check(sets, Err(MISSING), MISSING);
}

/// "`matches` at t: A test of the included members at t. If none of them has a start at
/// t the answer is false, and no excluded member is asked."
#[test]
fn an_excluded_member_is_asked_only_at_a_start() {
    for set in orders(|| [(Include, at(&["20240310T080000Z"])), (Exclude, new_york(G))]) {
        assert_eq!(has(&set, SEVEN), Ok(false));
        // The label is over at 07:30Z, so nothing fails at the start either.
        let whole = window("20240310T000000Z", "20240310T090000Z");
        let one = page(&["20240310T080000Z"], None);
        assert_eq!(set.query(whole, None, 9), one);
    }
}

/// "If several members fail in one step, the fault reported is the first of
/// `BudgetExceeded`, `MissingTime`, `RepeatedTime`, `OutOfRange`. [...] The instants of
/// the faults do not matter." The first search meets both labels, the repeated one four
/// months before the missing one.
#[test]
fn the_kind_of_a_fault_decides_within_one_step() {
    let whole = window("20241101T000000Z", "20250501T000000Z");
    for text in [FOLD, GAP] {
        let want = if text == FOLD { REPEATED } else { MISSING };
        assert_eq!(new_york(text).query(whole, None, 9), want);
    }
    for set in orders(|| [(Include, new_york(FOLD)), (Include, new_york(GAP))]) {
        assert_eq!(set.query(whole, None, 9), MISSING);
    }
}

/// "The earliest failing step gives the fault. The query ends there, whatever a later
/// step would report." The start of November is tested before the search that meets the
/// missing time of March, although `MissingTime` comes first in the order.
#[test]
fn the_earliest_step_decides_before_the_kind() {
    let start = "20241103T060000Z";
    // Starts on February 9, and fails for March 9 only when it is asked again.
    let later = "20250209T023000\nRRULE:FREQ=WEEKLY;INTERVAL=4;UNTIL=20250320T000000Z";
    let whole = window("20241101T000000Z", "20250501T000000Z");
    let sets = orders(|| {
        [
            (Include, at(&[start])),
            (Include, new_york(later)),
            (Exclude, new_york(FOLD)),
        ]
    });
    for set in sets {
        assert_eq!(set.query(whole, None, 9), REPEATED);
        // From the second after that start only the other label is left.
        assert_eq!(set.query(whole, Some(instant(start)), 9), MISSING);
    }
    // A lookahead before it: "The query ends at the lookahead".
    let sets = orders(|| {
        [
            (Include, at(&["20241102T000000Z", "20241102T010000Z"])),
            (Include, new_york(later)),
        ]
    });
    for set in sets {
        let one = page(&["20241102T000000Z"], Some("20241102T000000Z"));
        assert_eq!(set.query(whole, None, 1), one);
        assert_eq!(set.query(whole, None, 9), MISSING);
    }
}

/// "A set in a set is one member. It follows these rules for its own members and
/// reports one fault, which the outer set ranks."
#[test]
fn a_set_in_a_set_reports_one_fault() {
    let whole = window("20241101T000000Z", "20250501T000000Z");
    // The start of November fails the inner set in its first test, before March.
    let inner = || {
        Source::Set(vec![
            (Include, at(&["20241103T060000Z"])),
            (Exclude, new_york(FOLD)),
        ])
    };
    assert_eq!(inner().query(whole, None, 9), REPEATED);
    let sets = orders(|| [(Include, inner()), (Include, new_york(GAP))]);
    for set in sets {
        assert_eq!(set.query(whole, None, 9), MISSING);
    }
    let sets = orders(|| [(Include, inner()), (Include, at(&["20241101T000000Z"]))]);
    for set in sets {
        assert_eq!(set.query(whole, None, 9), REPEATED);
        let one = page(&["20241101T000000Z"], None);
        let short = window("20241101T000000Z", "20241103T060000Z");
        assert_eq!(set.query(short, None, 9), one);
    }
    // "Where one of two members fails and the other has the start, the set that
    // includes both fails", and excluding both one by one does not.
    let start = || at(&[SEVEN]);
    let pair = || Source::Set(vec![(Include, start()), (Include, new_york(G))]);
    for set in orders(|| [(Include, start()), (Exclude, pair()), (Exclude, start())]) {
        assert_eq!(has(&set, SEVEN), Ok(false));
    }
    // An inner set that has excluded its start, whatever fails there, has none.
    let gone = || {
        Source::Set(vec![
            (Include, start()),
            (Exclude, new_york(G)),
            (Exclude, start()),
        ])
    };
    for set in orders(|| [(Include, start()), (Exclude, gone())]) {
        assert_eq!(has(&set, SEVEN), Ok(true));
    }
}

/// A made-up zone whose clock goes from -01:00 to -02:00 at 99991231T233000Z, and the
/// daily 22:15 there. That of December 31 is repeated, at 23:15Z and at 00:15Z in the
/// year 10000, as in "Civil range errors at a transition".
fn at_the_end(fold: Fold, rest: &str) -> Source {
    let zone = Zone::table("Late", -3_600, &[(instant("99991231T233000Z"), -7_200)]);
    let text = format!("DTSTART;TZID=Late:99991229T221500\nRRULE:FREQ=DAILY{rest}");
    let policy = Policy { fold, ..STRICT };
    read(&text).unwrap().compile(&zone, policy).unwrap().into()
}

/// "A query for the earlier instant returns OutOfRange under Both. Earlier selects only
/// the representable instant and can succeed. If the requested interval ends at or
/// before 23:15, the whole pair is hidden and cannot cause a range error."
#[test]
fn a_civil_range_error_of_a_plan() {
    let last = "99991231T231500Z";
    let before = ["99991229T231500Z", "99991230T231500Z"];
    let from = |to| window("99991229T000000Z", to);
    for fold in [Fold::Both, Fold::Later] {
        let plan = at_the_end(fold, "");
        assert_eq!(has(&plan, last), Err(BEYOND));
        assert_eq!(plan.query(from("99991231T231501Z"), None, 9), BEYOND);
        let hidden = plan.query(from(last), None, 9);
        assert_eq!(hidden, page(&before, None));
        // The lookahead of a page of one is December 30.
        let one = plan.query(from("99991231T235959Z"), None, 1);
        assert_eq!(one, page(&before[..1], Some(before[0])));
        // It counts as no start, and it uses the count.
        assert!(!plan.occurrences(LAST + 1).contains_key(&instant(last)));
        let counted = at_the_end(fold, ";COUNT=2");
        assert_eq!(has(&counted, last), Ok(false));
    }
    let earlier = at_the_end(Fold::Earlier, "");
    assert_eq!(has(&earlier, last), Ok(true));
    let rejected = at_the_end(Fold::Reject, "");
    assert_eq!(has(&rejected, last), Err(REPEATED));
}

/// The first four rules with a member that is `OutOfRange` at a start of another.
#[test]
fn a_civil_range_error_of_a_member() {
    let last = "99991231T231500Z";
    let own = || at(&[last]);
    let beyond = || at_the_end(Fold::Both, "");
    let day = window("99991231T000000Z", "99991231T235959Z");
    let sets = [
        (orders(|| [(Include, own()), (Include, beyond())]), false),
        (orders(|| [(Include, own()), (Exclude, beyond())]), false),
        (
            orders(|| [(Include, own()), (Exclude, beyond()), (Exclude, own())]),
            true,
        ),
    ];
    for (sets, answers) in sets {
        for set in sets {
            let (one, all) = (has(&set, last), set.query(day, None, 9));
            match answers {
                true => assert_eq!((one, all), (Ok(false), page(&[], None))),
                false => assert_eq!((one, all), (Err(BEYOND), BEYOND)),
            }
        }
    }
    let both = || [(Include, beyond()), (Include, at_the_end(Fold::Reject, ""))];
    for set in orders(both) {
        assert_eq!(has(&set, last), Err(REPEATED));
        assert_eq!(set.query(day, None, 9), REPEATED);
    }
}

/// "If that end cannot be reported, the page fails with `OutOfRange` after the test of
/// its start and before the next search." "The outer set can exclude the start or have
/// it as its lookahead, and does not fail for that end."
#[test]
fn an_end_that_cannot_be_reported() {
    let long = "99991231T220000Z";
    let event = || -> Source {
        let plan = Plan::from_starts([instant(long)], &Zone::utc(), PRE_TRANSITION);
        plan.attach(Length::new(0, 10_800)).unwrap().into()
    };
    let inner = || Source::Set(vec![(Include, event())]);
    let day = window("99991231T000000Z", "99991231T235959Z");
    let early = "99991231T010000Z";
    let members: [&dyn Fn() -> Source; 2] = [&event, &inner];
    for member in members {
        for set in orders(|| [(Include, member()), (Exclude, at(&[long]))]) {
            assert_eq!(set.query(day, None, 9), page(&[], None));
        }
        for set in orders(|| [(Include, member()), (Include, at(&[early]))]) {
            assert_eq!(set.query(day, None, 1), page(&[early], Some(early)));
            assert_eq!(set.query(day, None, 2), BEYOND);
        }
    }
    // The label of December 31 would fail the next search.
    let start = "99991230T231500Z";
    let event = || -> Source {
        let plan = Plan::from_starts([instant(start)], &Zone::utc(), PRE_TRANSITION);
        plan.attach(Length::new(0, 2 * DAY)).unwrap().into()
    };
    let two = window("99991230T000000Z", "99991231T235959Z");
    for set in orders(|| [(Include, event()), (Include, at_the_end(Fold::Reject, ""))]) {
        assert_eq!(set.query(two, None, 9), BEYOND);
        assert_eq!(set.query(two, Some(instant(start)), 9), REPEATED);
    }
    // The test of the start comes first.
    let start = "99991231T231500Z";
    let event = || -> Source {
        let plan = Plan::from_starts([instant(start)], &Zone::utc(), PRE_TRANSITION);
        plan.attach(Length::new(0, 10_800)).unwrap().into()
    };
    for set in orders(|| [(Include, event()), (Exclude, at_the_end(Fold::Reject, ""))]) {
        assert_eq!(set.query(day, None, 9), REPEATED);
    }
}

/// "A search that would begin at the end of the window asks nobody and fails on
/// nothing." Hourly at a quarter past in New York, and the missing 02:15 projects first
/// to the start of 01:15, 06:15Z.
#[test]
fn nothing_is_searched_after_the_last_second() {
    let hourly = || new_york("20240308T001500\nRRULE:FREQ=HOURLY");
    let six = "20240310T061500Z";
    let last = window("20240310T060000Z", "20240310T061501Z");
    let more = window("20240310T060000Z", "20240310T061502Z");
    let less = || Source::Set(vec![(Include, hourly()), (Exclude, at(&[six]))]);
    for set in [Source::Set(vec![(Include, hourly())]), less()] {
        assert_eq!(set.query(more, None, 9), MISSING);
    }
    // The start is excluded in the inner set, and nothing is left to search in it.
    assert_eq!(less().query(last, None, 9), page(&[], None));
    for set in orders(|| [(Include, less()), (Include, at(&["20240310T060000Z"]))]) {
        let one = page(&["20240310T060000Z"], None);
        assert_eq!(set.query(last, None, 9), one);
        assert_eq!(set.query(more, None, 9), MISSING);
    }
}

/// A type of the caller: its starts, and the instants at which it fails.
fn given(starts: &[&str], fails: &[(&str, Fault)]) -> Source {
    let fails = fails.iter().map(|&(t, fault)| (instant(t), fault));
    Source::Own(Box::new(Given {
        starts: starts.iter().map(|t| instant(t)).collect(),
        fails: fails.collect(),
    }))
}

/// "The fault reported is the first of `BudgetExceeded`, `MissingTime`, `RepeatedTime`,
/// `OutOfRange`. Any other fault comes after these, by its status code, and two with one
/// status by the reason code." "A type of the caller that implements `Occurrences` can
/// return any error, which is ranked by its value like that of any member."
#[test]
fn faults_have_a_fixed_order() {
    // The status and the reason codes in docs/host.md: `invalid` is 3, `unsupported` 4,
    // `input-limit` 7, and the reason `Cursor` 100.
    let order = [
        Fault::BudgetExceeded,
        Fault::MissingTime,
        Fault::RepeatedTime,
        Fault::OutOfRange,
        Fault::Coded(3, 1),
        Fault::Cursor,
        Fault::Coded(3, 107),
        Fault::Coded(4, 1),
        Fault::MixedTimeBases,
        Fault::Coded(4, 212),
        Fault::InputLimit,
        Fault::Unsynchronized,
    ];
    let day = window("20240310T000000Z", "20240311T000000Z");
    for (at, &first) in order.iter().enumerate() {
        for &second in &order[at + 1..] {
            // The one that comes first in the order is the later one in time.
            let one = || given(&[], &[("20240310T090000Z", first), (SEVEN, first)]);
            let other = || given(&[], &[(SEVEN, second)]);
            for set in orders(|| [(Include, one()), (Include, other())]) {
                assert_eq!(set.matches(instant(SEVEN)), Err([first].into()));
                assert_eq!(set.query(day, None, 9), Answer::Fails(first));
                assert_eq!(set.between(day, None, 9), Answer::Fails(first));
            }
            let sets = orders(|| {
                [
                    (Include, given(&[SEVEN], &[])),
                    (Exclude, one()),
                    (Exclude, other()),
                ]
            });
            for set in sets {
                assert_eq!(set.matches(instant(SEVEN)), Err([first].into()));
                assert_eq!(set.query(day, None, 9), Answer::Fails(first));
            }
        }
    }
}

/// "A member that fails at t does not count as having a start at t", and "an excluded one
/// can be outvoted only by the answer of another".
#[test]
fn a_member_that_fails_has_given_no_answer() {
    let failing = || given(&[SEVEN], &[(SEVEN, Fault::BudgetExceeded)]);
    let start = || given(&[SEVEN], &[]);
    let t = instant(SEVEN);
    let budget = Err([Fault::BudgetExceeded].into());
    let set = Source::Set(vec![(Include, start()), (Exclude, failing())]);
    assert_eq!(set.matches(t), budget);
    for set in orders(|| [(Include, failing()), (Include, start())]) {
        assert_eq!(set.matches(t), budget);
    }
    for set in orders(|| [(Include, start()), (Exclude, failing()), (Exclude, start())]) {
        assert_eq!(set.matches(t), Ok(false));
        assert_eq!(set.next(t - 1), Ok(None));
    }
}

/// "`next` after t: A search from the instant after t, then a test of the excluded
/// members at the start it finds. If that start is excluded, both again from the instant
/// after it." It has no lookahead, and `between` has one.
#[test]
fn queries_for_starts() {
    let [six, eight, nine] = ["20240310T060000Z", "20240310T080000Z", "20240310T090000Z"];
    let sets = orders(|| {
        [
            (Include, at(&[six, SEVEN])),
            (Include, at(&[six, eight])),
            (Exclude, given(&[eight], &[(SEVEN, Fault::MissingTime)])),
        ]
    });
    let day = window(six, "20240311T000000Z");
    for set in &sets {
        assert_eq!(set.next(instant(six) - 1), Ok(Some(instant(six))));
        assert_eq!(set.next(instant(six)), Err(MISSING));
        assert_eq!(set.next(instant(SEVEN)), Ok(None));
        assert_eq!(set.matches(instant(six)), Ok(true));
        assert_eq!(
            set.matches(instant(SEVEN)),
            Err([Fault::MissingTime].into())
        );
        assert_eq!(set.matches(instant(eight)), Ok(false));
        assert_eq!(set.matches(instant(nine)), Ok(false));
        // The lookahead is tested, also if a page of one could end before it.
        assert_eq!(set.between(day, None, 1), MISSING);
        assert_eq!(set.between(window(six, SEVEN), None, 1), page(&[six], None));
        assert_eq!(set.between(day, Some(instant(SEVEN)), 1), page(&[], None));
        // `resume` refuses a cursor before the window.
        let early = Some(instant(six) - 1);
        assert_eq!(set.between(day, early, 1), Answer::Fails(Fault::Cursor));
        assert_eq!(set.query(day, early, 1), MISSING);
    }
}

/// `next` reads each member through its own next start, and an event that is in progress
/// at the start of a window is no start in it.
#[test]
fn starts_of_plans() {
    let strict = || Source::Set(vec![(Include, new_york(G))]);
    let ninth = "20240309T073000Z";
    assert_eq!(
        strict().next(instant("20240308T073000Z")),
        Ok(Some(instant(ninth)))
    );
    assert_eq!(strict().next(instant(ninth)), Err(MISSING));
    assert_eq!(new_york(G).next(instant(ninth)), Err(MISSING));
    // Before the label of March 10 is over it can still be the next start.
    let over = instant("20240310T073000Z");
    assert_eq!(strict().next(over - 1), Err(MISSING));
    assert_eq!(strict().next(over), Ok(Some(instant("20240311T063000Z"))));
    // Another member has an earlier start, and the rule still fails.
    for set in orders(|| [(Include, new_york(G)), (Include, at(&["20240309T080000Z"]))]) {
        assert_eq!(set.next(instant(ninth)), Err(MISSING));
    }
    let day = Source::from(
        Plan::from_starts([instant(SEVEN)], &Zone::utc(), PRE_TRANSITION)
            .attach(Length::new(0, 7_200))
            .unwrap(),
    );
    let after = window("20240310T080000Z", "20240310T090000Z");
    assert_eq!(day.between(after, None, 9), page(&[], None));
    assert_ne!(day.query(after, None, 9), page(&[], None));
}
