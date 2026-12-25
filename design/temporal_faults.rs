//! Specs under a policy that rejects a label: the evaluator against the model, near a
//! change of offset. A child of `props` in `temporal.rs`.
//!
//! Calendars, exclusions, bounds and questions lie on quarters of an hour around the
//! change, so that a rejected label often meets a start, an exclusion or a bound.
use super::*;
use occura::recurrence::{IanaZone, Length, Limits, RecurrenceSet};
use production::production_policy;
use std::collections::BTreeMap;
use std::sync::Mutex;

const QUARTER: i64 = 900;
const HOUR: i64 = 3_600;

#[derive(Clone, Debug)]
struct Faulty {
    zone: &'static str,
    /// The change.
    near: i64,
    spec: RefSpec,
    policy: (RefGap, RefOverlap),
    length: i64,
    /// Offsets from the change of `matches` and `next`.
    instants: Vec<i64>,
    /// Two bounds, a cursor and a page size.
    windows: Vec<(i64, i64, Option<i64>, usize)>,
}

/// A quarter of an hour near the change, or a second beside it.
fn moment() -> impl Strategy<Value = i64> {
    let beside = prop_oneof![4 => Just(0), 1 => Just(-1), 2 => Just(1)];
    (-12..=12i64, beside).prop_map(|(quarters, beside)| quarters * QUARTER + beside)
}

/// One label a day, or the same minute of some hours. The label is that of an instant
/// near the change, by the clock before or after it.
fn labels(near: i64, offsets: [i64; 2]) -> impl Strategy<Value = RefCalendar> {
    let hours = prop_oneof![3 => Just(0), 1 => 1..=3i32];
    (-8..=8i64, 0..2usize, hours).prop_map(move |(quarters, side, more)| {
        let label = Near::new(near + quarters * QUARTER + offsets[side]);
        let minute = (near + quarters * QUARTER + offsets[side]).rem_euclid(HOUR) / 60;
        let mut c = daily_at(label.hour, minute as i32);
        c.hour = vec![rg(label.hour, (label.hour + more).min(23), 1)];
        c
    })
}

fn faulty() -> impl Strategy<Value = Faulty> {
    let zones = ZONES
        .into_iter()
        .flatten()
        .filter(|name| *name != "Asia/Kolkata");
    let zones = prop::sample::select(zones.collect::<Vec<_>>());
    (zones, 0..4_096usize).prop_flat_map(|(zone, pick)| {
        let (near, before) = anchor(Some(zone), Place::Change(pick));
        let offsets = [before, kit::offset(zone, near)];
        let calendars = || labels(near, offsets);
        let interval = (1..=8i64, 0..8i64).prop_map(|(every, phase)| {
            let every = every * QUARTER;
            (every, phase * QUARTER % every)
        });
        let bound = || moment().prop_map(move |t| near + t);
        let spec = (
            prop::collection::vec(calendars(), 1..4),
            prop::collection::vec(calendars(), 0..4),
            prop::option::weighted(0.2, interval),
            prop::option::weighted(0.3, bound()),
            // Exclusions can remove every start, and `next` would go on to 2101.
            prop_oneof![2 => Just(near + 3 * DAY), 1 => bound()],
        );
        let spec = spec.prop_map(|(calendars, excludes, interval, start, end)| RefSpec {
            calendars,
            excludes,
            intervals: interval.into_iter().collect(),
            start,
            end: Some(end),
            ..RefSpec::default()
        });
        use {RefGap as G, RefOverlap as O};
        let policy = prop_oneof![
            3 => Just((G::Error, O::Error)),
            1 => Just((G::Error, O::Both)),
            1 => Just((G::Skip, O::Error)),
        ];
        let window = (moment(), moment(), prop::option::of(moment()), 1..=4usize);
        (
            spec,
            policy,
            prop::sample::select(vec![0, 1, HOUR, 5 * HOUR]),
            prop::collection::vec(moment(), 8),
            prop::collection::vec(window, 4),
        )
            .prop_map(move |(spec, policy, length, instants, windows)| Faulty {
                zone,
                near,
                spec,
                policy,
                length,
                instants,
                windows,
            })
    })
}

fn fault(error: Error) -> RefFault {
    match error {
        Error::MissingTime => RefFault::MissingTime,
        Error::RepeatedTime => RefFault::RepeatedTime,
        Error::OutOfRange => RefFault::OutOfRange,
        other => panic!("occura: {other:?}"),
    }
}

/// Specs whose bounds or windows end at the first projection of a label that the change
/// drops or repeats, or a second beside it. One calendar has that label and the one that is
/// a start there, and mostly an exclusion has the start.
fn in_the_last_second() -> impl Strategy<Value = Faulty> {
    let place = (
        faulty(),
        0..96i64,
        0..4u8,
        prop::collection::vec(0..6usize, 4),
    );
    place.prop_map(|(mut c, quarter, exclude, picks)| {
        let [before, after] = [c.near - 1, c.near].map(|t| kit::offset(c.zone, t));
        let change = (after - before).abs();
        // The label is off the clock, or on it twice, for as long as the change.
        let first = c.near - change + quarter * QUARTER % change;
        let label = |offset: i64| {
            let label = Near::new(first + offset);
            (label.hour, (first + offset).rem_euclid(HOUR) as i32 / 60)
        };
        let [start, rejected] = [before, after].map(label);
        let mut both = daily_at(0, 0);
        both.hour = [start.0, rejected.0].map(|h| rg(h, h, 1)).to_vec();
        both.minute = [start.1, rejected.1].map(|m| rg(m, m, 1)).to_vec();
        c.spec.calendars[0] = both;
        if exclude > 0 {
            c.spec.excludes.push(daily_at(start.0, start.1));
        }
        let beside = [0, 0, 0, 0, 1, -1];
        c.spec.start = None;
        c.spec.end = Some(first + beside[picks[0]]);
        let first = first - c.near;
        c.instants = [1, QUARTER, HOUR, DAY].map(|back| first - back).to_vec();
        c.windows.truncate(3);
        for (window, pick) in c.windows.iter_mut().zip(&picks[1..]) {
            (window.0, window.1) = (first - window.0.abs(), first + beside[*pick]);
        }
        c
    })
}

type Tally = Mutex<BTreeMap<String, usize>>;

/// The questions on which the evaluator differs until #215 changes it.
const WAITS: &str = "next, after an excluded start in the last second,";

fn check(c: &Faulty, tally: &Tally) {
    let count = |what: &str, failed: bool| {
        let outcome = if failed { "fails" } else { "answers" };
        let what = format!("{what} {outcome}");
        *tally.lock().unwrap().entry(what).or_default() += 1;
    };
    r::validate(&c.spec).unwrap();
    let zone = IanaZone::load(c.zone).unwrap().as_zone();
    let plan = production_spec(&c.spec).unwrap();
    let plan = plan
        .compile_in(zone, production_policy(Some(c.policy)))
        .unwrap();
    // Length zero is that of a plan without one.
    let lasting = match c.length {
        0 => plan.clone(),
        length => plan.clone().lasting(Length::exact(length as u64)).unwrap(),
    };
    let range = c.near - 3 * DAY..c.near + 3 * DAY;
    let model = r::Queries::new(&c.spec, Some(c.zone), Some(c.policy), range);
    let last = c.spec.end.unwrap();
    // The last second of the bounds has a start, which every calendar with a rejected label
    // there has too, and it is excluded.
    let excluded_last = || {
        let candidates = RefSpec {
            excludes: vec![],
            ..c.spec.clone()
        };
        let found = || r::next(&candidates, Some(c.zone), Some(c.policy), last - 1);
        model.matches(last) == Ok(false) && found() == Ok(Some(last))
    };
    for t in c.instants.iter().map(|t| c.near + t) {
        let got = plan.matches(inst(t), WORK).map_err(fault);
        assert_eq!(
            got,
            model.matches(t),
            "matches at {t}: occura, then the model"
        );
        count("matches", got.is_err());
        let got = plan
            .next(inst(t), WORK)
            .map_err(fault)
            .map(|next| match next {
                Next::At(t) => Some(t.unix_seconds()),
                _ => None,
            });
        let want = r::next(&c.spec, Some(c.zone), Some(c.policy), t);
        // "If `next` returns no start, its cutoff is the end of the bounds, also after an
        // excluded start in their last second." The evaluator searches nothing after that
        // start until #215 changes it. Nothing else may decide the fault: the bounds
        // without their last second have no start and no fault after `t`.
        let nothing_before = || model.between(t + 1..last, None, 1) == Ok((vec![], None));
        let missing = want == Err(RefFault::MissingTime);
        if t < last && missing && nothing_before() && excluded_last() {
            assert_eq!(got, Ok(None), "next after {t} waits for #215 no longer");
            count(WAITS, false);
        } else {
            assert_eq!(got, want, "next after {t}: occura, then the model");
            count("next", got.is_err());
        }
    }
    for &(a, b, after, items) in &c.windows {
        let w = c.near + a.min(b)..c.near + a.max(b) + 1;
        let after = after.map(|t| c.near + t).filter(|t| w.contains(t));
        let bounds = inst(w.start)..inst(w.end);
        let limits = Limits { work: WORK, items };
        let page = match after {
            None => plan.between(bounds.clone(), limits),
            Some(last) => plan.resume(bounds.clone(), inst(last), limits),
        };
        let got = page.map_err(fault).map(|page| {
            let starts = page.items.iter().map(|t| t.unix_seconds());
            (starts.collect(), page.more.map(|t| t.unix_seconds()))
        });
        let want = model.between(w.clone(), after, items);
        // "`next`, `between` and `resume` can read a calendar beyond the start that they
        // return or their lookahead, and fail for a label there." The evaluator gives the
        // fault of that label, and the model the page.
        let beyond = |model: &r::Queries, to| model.between(w.start..to, after, 65_536).err();
        let only_occura = want.is_ok() && got.is_err();
        if only_occura && got.clone().err() == beyond(&model, w.end) {
            count("between, beyond the lookahead,", true);
        } else {
            let what = format!("{items} starts of {w:?} after {after:?}");
            assert_eq!(got, want, "{what}: occura, then the model");
            count("between", got.is_err());
        }
        let page = match after {
            None => lasting.overlapping(bounds, limits),
            Some(last) => lasting.resume_overlapping(bounds, (inst(last), inst(last)), limits),
        };
        let got = page.map_err(fault).map(|page| {
            let starts = page.items().iter().map(|item| item.start().unix_seconds());
            (
                starts.collect(),
                page.more().map(|more| more.0.unix_seconds()),
            )
        });
        let want = model.overlapping(w.clone(), c.length, after, items);
        assert_eq!(
            got, want,
            "{items} items of {w:?} after {after:?}: occura, then the model"
        );
        count("overlapping", got.is_err());
    }
}

#[test]
fn rejected_labels_agree() {
    let tally = Tally::default();
    slow(20_000, faulty, |c| check(&c, &tally));
    let tally = tally.into_inner().unwrap();
    println!("{tally:?}");
    let own = ["PROPTEST_CASES", "PROPTEST_RNG_SEED"];
    if model_only() || own.iter().any(|name| std::env::var_os(name).is_some()) {
        return;
    }
    let pinned = [
        ("between answers", 62_955),
        ("between fails", 16_957),
        ("between, beyond the lookahead, fails", 88),
        ("matches answers", 146_293),
        ("matches fails", 13_707),
        ("next answers", 130_003),
        ("next fails", 29_997),
        ("overlapping answers", 62_226),
        ("overlapping fails", 17_774),
    ];
    let pinned = pinned.map(|(what, count)| (what.to_string(), count));
    assert_eq!(tally, BTreeMap::from(pinned));
}

/// The questions that wait for #215 are counted here. `rejected_labels_agree` has none.
#[test]
fn exclusions_in_the_last_second_agree() {
    let tally = Tally::default();
    slow(3_000, in_the_last_second, |c| check(&c, &tally));
    let tally = tally.into_inner().unwrap();
    println!("{tally:?}");
    let own = ["PROPTEST_CASES", "PROPTEST_RNG_SEED"];
    if model_only() || own.iter().any(|name| std::env::var_os(name).is_some()) {
        return;
    }
    let pinned = [
        ("between answers", 3_837),
        ("between fails", 4_905),
        ("between, beyond the lookahead, fails", 258),
        ("matches answers", 11_367),
        ("matches fails", 633),
        ("next answers", 6_590),
        ("next fails", 3_958),
        (
            "next, after an excluded start in the last second, answers",
            1_452,
        ),
        ("overlapping answers", 4_385),
        ("overlapping fails", 4_615),
    ];
    let pinned = pinned.map(|(what, count)| (what.to_string(), count));
    assert_eq!(tally, BTreeMap::from(pinned));
}

/// The smallest page with a label after the lookahead. In New York a calendar has 00:45,
/// 01:45 and the missing 02:45 of April 1, 2001, which projects first to 06:45Z. A page of
/// one has 05:45Z and the lookahead 06:45Z. The model gives that page. The evaluator asks
/// the calendar for two starts and fails with the label after the second.
#[test]
fn a_page_with_a_label_after_the_lookahead() {
    let mut calendar = daily_at(0, 45);
    calendar.hour = vec![rg(0, 2, 1)];
    let spec = cal(calendar);
    let errors = Some((RefGap::Error, RefOverlap::Error));
    let [first, end] = ["2001-04-01T05:45:00Z", "2001-04-01T07:00:01Z"].map(at);
    let model = r::Queries::new(&spec, NY, errors, first - DAY..end + DAY);
    assert_eq!(
        model.between(first..end, None, 1),
        Ok((vec![first], Some(first)))
    );
    assert_eq!(
        model.between(first..end, None, 9),
        Err(RefFault::MissingTime)
    );
    if !model_only() {
        with_plan(&spec, NY, errors, |plan| {
            let limits = Limits {
                work: WORK,
                items: 1,
            };
            let page = plan.between(inst(first)..inst(end), limits);
            assert_eq!(page.map_err(fault), Err(RefFault::MissingTime));
        });
    }
}

/// "`between` and `resume` fail, as the overlap query does, for a rejected label that
/// projects first to a start in the last second that they search and that the page
/// returns", at the end of the window or at the inclusive `upper`. The examples of
/// docs/temporal.md, through the evaluator. A set of the spec searches no further where
/// the window ends.
#[test]
fn a_label_at_a_start_in_the_last_second() {
    if model_only() {
        return;
    }
    let errors = Some((RefGap::Error, RefOverlap::Error));
    let start = at("2011-12-30T09:00:00Z");
    let limits = Limits {
        work: WORK,
        items: 9,
    };
    let missing = Err(Error::MissingTime);
    let spec = cal(daily_at(23, 0));
    let bounded = RefSpec {
        end: Some(start),
        ..spec.clone()
    };
    for (spec, end) in [(&spec, start + 1), (&bounded, at("2011-12-30T12:00:00Z"))] {
        with_plan(spec, APIA, errors, |plan| {
            let window = || inst(start)..inst(end);
            assert_eq!(plan.between(window(), limits).map(|_| ()), missing);
            let earlier = inst(start - 1)..inst(end);
            let resumed = plan.resume(earlier, inst(start - 1), limits);
            assert_eq!(resumed.map(|_| ()), missing);
            assert_eq!(plan.overlapping(window(), limits).map(|_| ()), missing);
            assert_eq!(plan.matches(inst(start), WORK), Ok(true));
        });
    }
    with_plan(&spec, APIA, errors, |plan| {
        let set = RecurrenceSet::new().include(plan.clone());
        let page = set.between(inst(start)..inst(start + 1), limits).unwrap();
        assert_eq!(page.items, [inst(start)]);
    });
}

/// The smallest question that waits for #215, the example of docs/temporal.md. With bounds
/// that end one second later the evaluator fails as the model does.
#[test]
fn next_after_an_excluded_start_in_the_last_second() {
    let errors = Some((RefGap::Error, RefOverlap::Error));
    let start = at("2011-12-30T09:00:00Z");
    let mut excluded = daily_at(23, 0);
    (excluded.month, excluded.day_of_month) = (one(12), one(29));
    let missing = Err(RefFault::MissingTime);
    for (end, evaluator) in [(start, Ok(Next::Exhausted)), (start + 1, missing)] {
        let spec = RefSpec {
            excludes: vec![excluded.clone()],
            end: Some(end),
            ..cal(daily_at(23, 0))
        };
        assert_eq!(
            r::next(&spec, APIA, errors, start - 1),
            Err(RefFault::MissingTime)
        );
        if !model_only() {
            with_plan(&spec, APIA, errors, |plan| {
                let got = plan.next(inst(start - 1), WORK).map_err(fault);
                assert_eq!(got, evaluator, "bounds to {end}");
            });
        }
    }
}

/// "A rejected label counts if its span meets the bounds." The missing 02:30 of March 9,
/// 2025 has the span 06:30Z to 07:30Z, which can also hold both bounds.
#[test]
fn a_span_and_the_bounds() {
    let near = at("2025-03-09T07:00:00Z");
    let day = near - DAY..near + DAY;
    let errors = Some((RefGap::Error, RefOverlap::Error));
    let limits = Limits {
        work: WORK,
        items: 9,
    };
    for (start, end, counts) in [
        (-900, 900, true),
        (0, 0, true),
        (1_800, 9_000, true),
        (1_801, 9_000, false),
        (-9_000, -1_800, true),
        (-9_000, -1_801, false),
    ] {
        let spec = RefSpec {
            start: Some(near + start),
            end: Some(near + end),
            ..cal(daily_at(2, 30))
        };
        let what = format!("{start} to {end}");
        let (is, page) = match counts {
            true => (Err(RefFault::MissingTime), Err(RefFault::MissingTime)),
            false => (Ok(false), Ok((vec![], None))),
        };
        // The bounds that lie in the span, or both.
        let inside = move |t: &i64| !counts || t.abs() <= 1_800;
        let instants = [start, end].into_iter().filter(inside).map(|t| near + t);
        let model = r::Queries::new(&spec, NY, errors, day.clone());
        for t in instants.clone() {
            assert_eq!(model.matches(t), is, "{what}: model");
        }
        assert_eq!(model.between(day.clone(), None, 9), page, "{what}: model");
        if model_only() {
            continue;
        }
        with_plan(&spec, NY, errors, |plan| {
            for t in instants.clone() {
                let got = plan.matches(inst(t), WORK).map_err(fault);
                assert_eq!(got, is, "{what}: occura");
            }
            let got = plan.between(inst(day.start)..inst(day.end), limits);
            let got = got.map(|page| page.items.len()).map_err(fault);
            assert_eq!(got, page.map(|page| page.0.len()), "{what}: occura");
        });
    }
}
