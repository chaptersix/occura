use super::*;
use crate::recurrence::cron::{Cron, Dialect};
use crate::recurrence::{Gap, Occurrences, RecurrenceSet, Schedule, Transition, PRE_TRANSITION};
use alloc::string::ToString;
use alloc::vec;

const WORK: usize = 100_000;
const FIELDS: [(Field, i32, i32); 7] = [
    (Field::Second, 0, 59),
    (Field::Minute, 0, 59),
    (Field::Hour, 0, 23),
    (Field::DayOfMonth, 1, 31),
    (Field::Month, 1, 12),
    (Field::Year, 2000, 2100),
    (Field::DayOfWeek, 0, 6),
];

fn at(s: &str) -> Instant {
    s.parse().unwrap()
}
fn unix(s: i64) -> Instant {
    Instant::from_unix(s).unwrap()
}
fn hit(s: &str) -> Result<Next, Error> {
    Ok(Next::At(at(s)))
}
fn one(v: i32) -> [Range; 1] {
    [Range::value(v)]
}
/// Every day at a wall-clock time.
fn clock(h: i32, m: i32) -> Calendar {
    let c = Calendar::daily().with(Field::Hour, &one(h)).unwrap();
    c.with(Field::Minute, &one(m)).unwrap()
}
/// Every day at each full hour.
fn hourly() -> Calendar {
    Calendar::daily()
        .with(Field::Hour, &[Range::span(0, 23)])
        .unwrap()
}
fn only(c: Calendar) -> Spec {
    Spec::new().calendar(c).unwrap()
}
fn every(period: u64, phase: u64) -> Spec {
    Spec::new()
        .interval(Interval::new(period, phase).unwrap())
        .unwrap()
}
fn items(plan: &SpecPlan, from: &str, to: &str) -> Vec<String> {
    let page = plan.between(at(from)..at(to), Limits::default()).unwrap();
    assert_eq!(page.more, None);
    page.items.iter().map(ToString::to_string).collect()
}
fn fixed(offset: i32) -> Zone {
    Zone::new("fixed", "1", offset, &[]).unwrap()
}
/// The values that one range selects in a field, observed through labels.
fn hours_of(range: Range) -> Vec<u8> {
    let c = Calendar::daily().with(Field::Hour, &[range]).unwrap();
    (0..24)
        .filter(|&h| c.matches_local(LocalDateTime::new(2025, 1, 1, h, 0, 0).unwrap()))
        .collect()
}

#[test]
fn ranges_normalize_end_and_step() {
    assert_eq!(hours_of(Range::value(9)), [9]);
    assert_eq!(hours_of(Range::new(9, 0, 5)), [9]);
    assert_eq!(hours_of(Range::span(9, 12)), [9, 10, 11, 12]);
    assert_eq!(hours_of(Range::new(1, 11, 4)), [1, 5, 9]);
    assert_eq!(hours_of(Range::new(1, 9, 4)), [1, 5, 9]);
    assert_eq!(hours_of(Range::new(0, 23, 23)), [0, 23]);
    assert_eq!(hours_of(Range::new(3, 23, i32::MAX)), [3]);
    // Ranges of one field are united.
    let c = Calendar::daily()
        .with(Field::Hour, &[Range::span(1, 2), Range::span(2, 3)])
        .unwrap();
    assert_eq!(
        items(
            &only(c).compile().unwrap(),
            "20250101T000000Z",
            "20250102T000000Z"
        ),
        ["20250101T010000Z", "20250101T020000Z", "20250101T030000Z"]
    );
}

#[test]
fn ranges_are_validated_per_field() {
    for (field, min, max) in FIELDS {
        let ok = |r| assert!(Calendar::new().with(field, &[r]).is_ok(), "{field:?} {r:?}");
        let bad = |r| {
            assert!(
                matches!(Calendar::new().with(field, &[r]), Err(Error::Invalid(_))),
                "{field:?} {r:?}"
            )
        };
        ok(Range::value(min));
        ok(Range::value(max));
        ok(Range::span(min, max));
        ok(Range::new(min, max, i32::MAX));
        bad(Range::value(min - 1));
        bad(Range::value(max + 1));
        bad(Range::span(min, max + 1));
        bad(Range::span(max, max - 1));
        bad(Range::span(max, -1));
        bad(Range::new(min, max, -1));
        bad(Range::new(i32::MIN, i32::MAX, i32::MIN));
        // One bad range rejects the list.
        assert!(Calendar::new()
            .with(field, &[Range::value(min), Range::value(max + 1)])
            .is_err());
    }
}

#[test]
fn input_limits() {
    let range = Range::value(1);
    assert!(Calendar::new().with(Field::Hour, &[range; 1024]).is_ok());
    assert_eq!(
        Calendar::new().with(Field::Hour, &[range; 1025]),
        Err(Error::InputLimit)
    );
    // The limit is in bytes. Each character here takes two.
    assert!(Calendar::new().with_comment(&"é".repeat(100)).is_ok());
    assert!(matches!(
        Calendar::new().with_comment(&"é".repeat(101)),
        Err(Error::Invalid(_))
    ));
    let (c, i) = (Calendar::daily(), Interval::new(60, 0).unwrap());
    let mut spec = Spec::new();
    for _ in 0..1024 {
        spec = spec.calendar(c.clone()).unwrap();
        spec = spec.interval(i).unwrap();
        spec = spec.exclude(c.clone()).unwrap();
    }
    assert_eq!(spec.clone().calendar(c.clone()), Err(Error::InputLimit));
    assert_eq!(spec.clone().interval(i), Err(Error::InputLimit));
    assert_eq!(spec.exclude(c), Err(Error::InputLimit));
}

#[test]
fn values_keep_what_was_supplied() {
    let ranges = [Range::new(5, 0, 0), Range::new(5, 5, 1)];
    let c = Calendar::new().with(Field::Hour, &ranges).unwrap();
    assert_eq!(c.ranges(Field::Hour), ranges);
    assert!(c.ranges(Field::Minute).is_empty());
    let c = c.with(Field::Hour, &one(6)).unwrap();
    assert_eq!(c.ranges(Field::Hour), one(6));
    // The same labels from different ranges are different values.
    let same = Calendar::new()
        .with(Field::Hour, &[Range::span(6, 6)])
        .unwrap();
    assert_ne!(c, same);
    let noted = c.clone().with_comment("why").unwrap();
    assert_eq!(noted.comment(), "why");
    assert_ne!(c, noted);
    assert_eq!(Calendar::default(), Calendar::new());

    let i = Interval::new(60, 7).unwrap();
    let spec = only(c.clone())
        .interval(i)
        .unwrap()
        .exclude(noted.clone())
        .unwrap();
    assert_eq!((spec.start(), spec.end()), (None, None));
    let spec = spec.starting(unix(1)).ending(unix(2));
    assert_eq!(spec.calendars(), [c]);
    assert_eq!(spec.intervals(), [i]);
    assert_eq!(spec.exclusions(), [noted]);
    assert_eq!((spec.start(), spec.end()), (Some(unix(1)), Some(unix(2))));
    assert_eq!((i.every(), i.phase()), (60, 7));
    let r = Range::new(1, 2, 3);
    assert_eq!((r.start(), r.end(), r.step()), (1, 2, 3));
}

#[test]
fn empty_fields() {
    let midnight = LocalDateTime::new(2025, 1, 1, 0, 0, 0).unwrap();
    assert!(Calendar::daily().matches_local(midnight));
    assert!(!Calendar::new().matches_local(midnight));
    for (field, _, _) in FIELDS {
        let c = Calendar::daily().with(field, &[]).unwrap();
        let year = field == Field::Year;
        assert_eq!(c.matches_local(midnight), year, "{field:?}");
        let spec = only(c);
        let plan = spec.compile().unwrap();
        assert_eq!(plan.matches(at("20250101T000000Z"), WORK), Ok(year));
        let next = plan.next(at("20250101T000000Z"), WORK);
        if year {
            assert_eq!(next, hit("20250102T000000Z"));
        } else {
            assert_eq!(next, Ok(Next::Exhausted), "{field:?}");
        }
    }
    // A year list can be emptied again, which selects every year.
    let c = Calendar::daily()
        .with(Field::Year, &one(2030))
        .unwrap()
        .with(Field::Year, &[])
        .unwrap();
    for y in [1, 1969, 1999, 2101, 9999] {
        assert!(c.matches_local(LocalDateTime::new(y, 6, 1, 0, 0, 0).unwrap()));
    }
}

#[test]
fn year_ranges() {
    let c = Calendar::daily()
        .with(Field::DayOfMonth, &one(1))
        .unwrap()
        .with(Field::Month, &one(1))
        .unwrap()
        .with(Field::Year, &[Range::new(2000, 2100, 50)])
        .unwrap();
    let spec = only(c);
    let plan = spec.compile().unwrap();
    assert_eq!(
        items(&plan, "19000101T000000Z", "22000101T000000Z"),
        ["20000101T000000Z", "20500101T000000Z", "21000101T000000Z"]
    );
}

#[test]
fn day_of_month_and_day_of_week_are_conjoined() {
    let c = Calendar::daily()
        .with(Field::DayOfMonth, &one(13))
        .unwrap()
        .with(Field::DayOfWeek, &one(5))
        .unwrap();
    let spec = only(c);
    let plan = spec.compile().unwrap();
    // The Fridays on a 13th in 2026.
    assert_eq!(
        items(&plan, "20260101T000000Z", "20270101T000000Z"),
        ["20260213T000000Z", "20260313T000000Z", "20261113T000000Z"]
    );
    // 5 January 2025 is a Sunday, day 0.
    let c = Calendar::daily().with(Field::DayOfWeek, &one(0)).unwrap();
    assert_eq!(
        only(c)
            .compile()
            .unwrap()
            .next(at("20250101T000000Z"), WORK),
        hit("20250105T000000Z")
    );
}

#[test]
fn days_beyond_the_month_do_not_match() {
    let c = Calendar::daily().with(Field::DayOfMonth, &one(31)).unwrap();
    let spec = only(c);
    assert_eq!(
        items(
            &spec.compile().unwrap(),
            "20250101T000000Z",
            "20250901T000000Z"
        ),
        [
            "20250131T000000Z",
            "20250331T000000Z",
            "20250531T000000Z",
            "20250731T000000Z",
            "20250831T000000Z"
        ]
    );
    let leap = Calendar::daily()
        .with(Field::DayOfMonth, &one(29))
        .unwrap()
        .with(Field::Month, &one(2))
        .unwrap();
    let spec = only(leap.clone());
    let plan = spec.compile().unwrap();
    assert_eq!(
        items(&plan, "20240101T000000Z", "20330101T000000Z"),
        ["20240229T000000Z", "20280229T000000Z", "20320229T000000Z"]
    );
    // 2100 is not a leap year.
    assert_eq!(plan.next(at("20960229T000000Z"), WORK), Ok(Next::Exhausted));
    let never = leap.with(Field::DayOfMonth, &one(30)).unwrap();
    assert_eq!(
        only(never).compile().unwrap().next(unix(0), WORK),
        Ok(Next::Exhausted)
    );
}

#[test]
fn interval_validation() {
    assert!(matches!(Interval::new(0, 0), Err(Error::Invalid(_))));
    assert!(matches!(Interval::new(60, 60), Err(Error::Invalid(_))));
    assert!(matches!(Interval::new(1, u64::MAX), Err(Error::Invalid(_))));
    assert!(Interval::new(60, 59).is_ok());
    assert!(Interval::new(END as u64, END as u64 - 1).is_ok());
    assert_eq!(Interval::new(END as u64 + 1, 0), Err(Error::OutOfRange));
    assert_eq!(Interval::new(u64::MAX, 0), Err(Error::OutOfRange));
}

#[test]
fn intervals_step_from_the_unix_epoch() {
    let spec = every(3600, 0);
    let plan = spec.compile().unwrap();
    assert_eq!(
        items(&plan, "20250101T003000Z", "20250101T030000Z"),
        ["20250101T010000Z", "20250101T020000Z"]
    );
    let spec = every(100, 30);
    let plan = spec.compile().unwrap();
    assert_eq!(plan.next(unix(0), 1), Ok(Next::At(unix(30))));
    assert_eq!(plan.next(unix(29), 1), Ok(Next::At(unix(30))));
    assert_eq!(plan.next(unix(30), 1), Ok(Next::At(unix(130))));
    assert_eq!(plan.matches(unix(130), 1), Ok(true));
    assert_eq!(plan.matches(unix(100), 1), Ok(false));
    // The zone does not matter.
    let plan = spec.compile_in(fixed(1234), None).unwrap();
    assert_eq!(plan.next(unix(30), 1), Ok(Next::At(unix(130))));
}

#[test]
fn intervals_extend_before_the_epoch() {
    let spec = every(10, 3).starting(unix(-20));
    let plan = spec.compile().unwrap();
    let page = plan
        .between(unix(-100)..unix(10), Limits::default())
        .unwrap();
    assert_eq!(page.items, [unix(-17), unix(-7), unix(3)]);
    assert_eq!(plan.matches(unix(-7), 1), Ok(true));
    assert_eq!(plan.matches(unix(-3), 1), Ok(false));
    // Outside the start, though on the interval.
    assert_eq!(plan.matches(unix(-27), 1), Ok(false));
}

#[test]
fn extreme_instants_and_periods() {
    let first = at("00010101T000000Z");
    let last = at("99991231T235959Z");
    let long = END as u64;
    for (period, phase) in [(1, 0), (7, 6), (long, 0), (long, long - 1)] {
        let spec = every(period, phase)
            .calendar(hourly())
            .unwrap()
            .exclude(clock(0, 0))
            .unwrap()
            .starting(first)
            .ending(last);
        for zone in [None, Some(fixed(86399)), Some(fixed(-86399))] {
            let plan = match zone {
                None => spec.compile().unwrap(),
                Some(z) => spec.compile_in(z, None).unwrap(),
            };
            assert!(matches!(plan.next(first, WORK), Ok(Next::At(_))));
            assert_eq!(plan.next(last, WORK), Ok(Next::Exhausted));
            assert!(plan.matches(first, WORK).is_ok());
            assert_eq!(plan.matches(last, WORK), Ok(false));
            let one = Limits {
                items: 1,
                work: WORK,
            };
            assert_eq!(plan.between(first..last, one).unwrap().items.len(), 1);
        }
    }
}

#[test]
fn default_lower_bound_is_the_epoch() {
    for spec in [only(hourly()), every(3600, 0)] {
        let plan = spec.compile().unwrap();
        assert_eq!(
            plan.next(at("00010101T000000Z"), WORK),
            Ok(Next::At(unix(0)))
        );
        assert_eq!(plan.matches(unix(0), WORK), Ok(true));
        assert_eq!(plan.matches(unix(-3600), WORK), Ok(false));
        let spec = spec.clone().starting(unix(-7200));
        let plan = spec.compile().unwrap();
        assert_eq!(plan.next(unix(-9000), WORK), Ok(Next::At(unix(-7200))));
    }
}

#[test]
fn bounds_are_inclusive() {
    let (start, end) = (at("20250101T010000Z"), at("20250101T030000Z"));
    for spec in [only(hourly()), every(3600, 0)] {
        let spec = spec.starting(start).ending(end);
        let plan = spec.compile().unwrap();
        assert_eq!(
            items(&plan, "20240101T000000Z", "20260101T000000Z"),
            ["20250101T010000Z", "20250101T020000Z", "20250101T030000Z"]
        );
        assert_eq!(plan.matches(start, WORK), Ok(true));
        assert_eq!(plan.matches(end, WORK), Ok(true));
        assert_eq!(plan.matches(at("20250101T000000Z"), WORK), Ok(false));
        assert_eq!(plan.matches(at("20250101T040000Z"), WORK), Ok(false));
        assert_eq!(plan.next(end, WORK), Ok(Next::Exhausted));
    }
    // One second inside either bound.
    let spec = every(3600, 0)
        .starting(at("20250101T010001Z"))
        .ending(at("20250101T025959Z"));
    let plan = spec.compile().unwrap();
    assert_eq!(
        items(&plan, "20240101T000000Z", "20260101T000000Z"),
        ["20250101T020000Z"]
    );
    // An end before the start leaves nothing.
    let spec = every(1, 0).starting(end).ending(start);
    let plan = spec.compile().unwrap();
    assert_eq!(plan.next(unix(0), 0), Ok(Next::Exhausted));
    assert_eq!(plan.matches(start, 0), Ok(false));
}

#[test]
fn nothing_after_2100() {
    let top = at("21001231T235959Z");
    for spec in [every(1, 0), every(1, 0).ending(at("30000101T000000Z"))] {
        let plan = spec.compile().unwrap();
        assert_eq!(plan.matches(top, WORK), Ok(true));
        assert_eq!(plan.next(top, WORK), Ok(Next::Exhausted));
        assert_eq!(plan.matches(at("21010101T000000Z"), WORK), Ok(false));
    }
}

#[test]
fn inclusions_stop_at_local_year_2100() {
    let (from, to) = ("21001231T170000Z", "21020101T000000Z");
    // East of UTC the last label, 23:00 on 31 December 2100, is 18:00Z.
    let spec = only(hourly()).ending(at("30000101T000000Z"));
    let plan = spec.compile_in(fixed(5 * 3600), None).unwrap();
    assert_eq!(
        items(&plan, from, to),
        ["21001231T170000Z", "21001231T180000Z"]
    );
    assert_eq!(plan.next(at("21001231T180000Z"), WORK), Ok(Next::Exhausted));
    assert_eq!(plan.matches(at("21001231T180000Z"), WORK), Ok(true));
    assert_eq!(plan.matches(at("21001231T190000Z"), WORK), Ok(false));
    // West of UTC the end of the domain in UTC comes first.
    let plan = spec.compile_in(fixed(-5 * 3600), None).unwrap();
    assert_eq!(
        plan.next(at("21001231T223000Z"), WORK),
        hit("21001231T230000Z")
    );
    assert_eq!(plan.next(at("21001231T230000Z"), WORK), Ok(Next::Exhausted));
    assert_eq!(plan.matches(at("21010101T000000Z"), WORK), Ok(false));
}

#[test]
fn exclusions_reach_past_local_year_2100() {
    let spec = every(1800, 0).exclude(hourly()).unwrap();
    let plan = spec.compile_in(fixed(5 * 3600), None).unwrap();
    // 21:00Z is 02:00 on 1 January 2101 locally.
    assert_eq!(
        items(&plan, "21001231T210000Z", "21001231T223000Z"),
        ["21001231T213000Z"]
    );
    assert_eq!(plan.matches(at("21001231T210000Z"), WORK), Ok(false));
}

#[test]
fn union_collapses_duplicates() {
    let spec = only(clock(6, 0))
        .calendar(clock(6, 0))
        .unwrap()
        .calendar(clock(7, 15))
        .unwrap()
        .interval(Interval::new(6 * 3600, 0).unwrap())
        .unwrap()
        .interval(Interval::new(24 * 3600, 3600).unwrap())
        .unwrap();
    let plan = spec.compile().unwrap();
    let day = [
        "20250101T000000Z",
        "20250101T010000Z",
        "20250101T060000Z",
        "20250101T071500Z",
        "20250101T120000Z",
        "20250101T180000Z",
    ];
    assert_eq!(items(&plan, "20250101T000000Z", "20250102T000000Z"), day);
    for t in day {
        assert_eq!(plan.matches(at(t), WORK), Ok(true));
    }
    assert_eq!(
        plan.next(at("20250101T060000Z"), WORK),
        hit("20250101T071500Z")
    );
}

#[test]
fn exclusions_remove_calendar_and_interval_hits() {
    let spec = only(clock(6, 0))
        .interval(Interval::new(3600, 0).unwrap())
        .unwrap()
        .exclude(clock(6, 0))
        .unwrap()
        .exclude(clock(7, 0))
        .unwrap();
    let plan = spec.compile().unwrap();
    assert_eq!(
        items(&plan, "20250101T050000Z", "20250101T090000Z"),
        ["20250101T050000Z", "20250101T080000Z"]
    );
    assert_eq!(
        plan.next(at("20250101T050000Z"), WORK),
        hit("20250101T080000Z")
    );
    assert_eq!(plan.matches(at("20250101T060000Z"), WORK), Ok(false));
    assert_eq!(plan.matches(at("20250101T080000Z"), WORK), Ok(true));
    // An exclusion that never matches removes nothing.
    let spec = every(3600, 0).exclude(Calendar::new()).unwrap();
    let plan = spec.compile().unwrap();
    assert_eq!(plan.next(unix(0), WORK), Ok(Next::At(unix(3600))));
}

#[test]
fn paging() {
    let spec = every(3600, 0).exclude(clock(2, 0)).unwrap();
    let plan = spec.compile().unwrap();
    let window = at("20250101T000000Z")..at("20250101T050000Z");
    let two = Limits { items: 2, work: 99 };
    let page = plan.between(window.clone(), two).unwrap();
    assert_eq!(page.items, [at("20250101T000000Z"), at("20250101T010000Z")]);
    assert_eq!(page.more, Some(at("20250101T010000Z")));
    let page = plan
        .resume(window.clone(), page.more.unwrap(), two)
        .unwrap();
    assert_eq!(page.items, [at("20250101T030000Z"), at("20250101T040000Z")]);
    // The window is half-open, so a full page can be the last.
    assert_eq!(page.more, None);
    let page = plan
        .resume(window.clone(), at("20250101T045959Z"), two)
        .unwrap();
    assert_eq!((page.items, page.more), (vec![], None));

    let bad = Err(Error::Invalid(Reason::RangeOrPageSize));
    assert_eq!(plan.between(window.end..window.start, two), bad);
    let limits = |items| Limits { items, work: 99 };
    assert_eq!(plan.between(window.clone(), limits(0)), bad);
    assert_eq!(
        plan.between(window.clone(), limits(65_537)),
        Err(Error::InputLimit)
    );
    assert!(plan.between(window.clone(), limits(65_536)).is_ok());
    for cursor in [window.end, unix(0)] {
        assert_eq!(
            plan.resume(window.clone(), cursor, two),
            Err(Error::Invalid(Reason::Cursor))
        );
    }
    let empty = window.start..window.start;
    let none = Limits { items: 1, work: 0 };
    assert!(plan.between(empty, none).unwrap().items.is_empty());
}

#[test]
fn work_is_charged_per_member_query() {
    let t = unix(60);
    // One unit for each interval, matching or not.
    let spec = every(60, 0)
        .interval(Interval::new(60, 1).unwrap())
        .unwrap();
    let plan = spec.compile().unwrap();
    assert_eq!(plan.next(t, 1), Err(Error::BudgetExceeded));
    assert_eq!(plan.next(t, 2), Ok(Next::At(unix(61))));
    assert_eq!(plan.matches(t, 0), Err(Error::BudgetExceeded));
    assert_eq!(plan.matches(t, 1), Ok(true));
    assert_eq!(plan.matches(unix(61), 1), Err(Error::BudgetExceeded));
    // A calendar takes one unit, and passes on the rest: here one unit for
    // the day and one for its clock.
    let spec = only(clock(1, 0));
    let plan = spec.compile().unwrap();
    assert_eq!(plan.next(t, 2), Err(Error::BudgetExceeded));
    assert_eq!(plan.next(t, 3), Ok(Next::At(unix(3600))));
}

#[test]
fn exclusion_retries_are_bounded_by_work() {
    let all = hourly()
        .with(Field::Minute, &[Range::span(0, 59)])
        .unwrap()
        .with(Field::Second, &[Range::span(0, 59)])
        .unwrap();
    let spec = every(1, 0).exclude(all.clone()).unwrap();
    let plan = spec.compile().unwrap();
    for work in [0, 1, 100, 10_000] {
        assert_eq!(plan.next(unix(0), work), Err(Error::BudgetExceeded));
    }
    let limits = Limits {
        items: 1,
        work: 1000,
    };
    assert_eq!(
        plan.between(unix(0)..unix(1 << 30), limits),
        Err(Error::BudgetExceeded)
    );
    // A bounded search ends when the candidates do.
    let page = plan.between(unix(0)..unix(10), limits).unwrap();
    assert!(page.items.is_empty());

    // Two minutes are excluded. The least sufficient budget is a threshold.
    let two = all.with(Field::Minute, &[Range::span(0, 1)]).unwrap();
    let spec = every(20, 0).exclude(two).unwrap();
    let plan = spec.compile().unwrap();
    let answer = Ok(Next::At(unix(120)));
    let least = (0..1000)
        .find(|&w| plan.next(unix(0), w) == answer)
        .unwrap();
    for w in 0..1000 {
        let expected = if w < least {
            Err(Error::BudgetExceeded)
        } else {
            Ok(Next::At(unix(120)))
        };
        assert_eq!(plan.next(unix(0), w), expected, "work {w}");
    }
}

/// The first `items` instants `n × every + phase` in `[from, to)` over all
/// the intervals, without those that `skip` removes, and whether more follow.
fn union_by_definition(
    members: &[(u64, u64)],
    (from, to): (i64, i64),
    skip: impl Fn(i64) -> bool,
    items: usize,
) -> (Vec<Instant>, bool) {
    let mut all = alloc::collections::BTreeSet::new();
    for &(every, phase) in members {
        let (every, phase) = (every as i64, phase as i64);
        // Whole periods from one below the window to one above it.
        for n in from / every - 2..=to / every + 2 {
            let t = n * every + phase;
            if from <= t && t < to && !skip(t) {
                all.insert(t);
            }
        }
    }
    let more = all.len() > items;
    (all.into_iter().take(items).map(unix).collect(), more)
}

#[test]
fn pages_are_the_union_of_overlapping_intervals() {
    let sets: [Vec<(u64, u64)>; 7] = [
        vec![(1, 0); 40],
        // Repeats, multiples and phases that share some instants.
        vec![(6, 1), (4, 3), (12, 7), (6, 1), (2, 1), (3, 0), (9, 5)],
        (0..60).map(|i| (60, i)).collect(),
        (2..80).map(|e| (e, 0)).collect(),
        (2..80).map(|e| (e, e - 1)).collect(),
        (1..300).map(|i| (7 + i * i % 90, i % 7)).collect(),
        // Most of these have no member in a short window.
        (1..200).map(|i| (i * 997, i * 31)).collect(),
    ];
    // Seconds 0 to 19 of every minute.
    let third = hourly()
        .with(Field::Minute, &[Range::span(0, 59)])
        .unwrap()
        .with(Field::Second, &[Range::span(0, 19)])
        .unwrap();
    for members in &sets {
        let plain = members.iter().fold(Spec::new(), |spec, &(e, p)| {
            spec.interval(Interval::new(e, p).unwrap()).unwrap()
        });
        // A start before 1970 reaches negative Unix seconds.
        let plain = plain.starting(unix(-5_000));
        let less = plain.clone().exclude(third.clone()).unwrap();
        for (spec, excluded) in [(&plain, false), (&less, true)] {
            let plan = spec.compile().unwrap();
            let skip = |t: i64| excluded && t.rem_euclid(60) < 20;
            for (from, to) in [(0, 1), (-1_300, 700), (1_735_689_601, 1_735_692_000)] {
                for items in [1, 2, 59, 5_000] {
                    let limits = Limits {
                        items,
                        work: 1_000_000,
                    };
                    let (expected, more) = union_by_definition(members, (from, to), skip, items);
                    let page = plan.between(unix(from)..unix(to), limits).unwrap();
                    assert_eq!(page.items, expected, "{members:?} {from}..{to} {items}");
                    let cursor = expected.last().copied().filter(|_| more);
                    assert_eq!(page.more, cursor, "{members:?} {from}..{to} {items}");
                }
            }
        }
    }
}

#[test]
fn a_page_charges_each_interval_once_per_round() {
    // 65,536 is the most hits a round takes from one interval, so a full
    // page and the look beyond it take a second round.
    let window = unix(0)..unix(1 << 30);
    let spec = every(1, 0).interval(Interval::new(1, 0).unwrap()).unwrap();
    let plan = spec.compile().unwrap();
    for (items, least) in [(1, 2), (65_535, 2), (65_536, 4)] {
        let page = |work| plan.between(window.clone(), Limits { items, work });
        assert_eq!(page(least - 1), Err(Error::BudgetExceeded));
        assert_eq!(page(least).unwrap().items.len(), items);
    }
    // Here the two intervals fill the page in one round.
    let spec = every(2, 0).interval(Interval::new(2, 1).unwrap()).unwrap();
    let plan = spec.compile().unwrap();
    let limits = Limits {
        items: 65_536,
        work: 2,
    };
    assert_eq!(plan.between(window, limits).unwrap().items.len(), 65_536);
}

#[test]
fn empty_and_exhausted() {
    let spec = Spec::new().exclude(hourly()).unwrap();
    let plan = spec.compile().unwrap();
    assert_eq!(plan.next(unix(0), 0), Ok(Next::KnownEmpty));
    assert_eq!(plan.matches(unix(0), 0), Ok(false));
    let page = plan.between(unix(0)..unix(1 << 30), Limits::default());
    assert_eq!(page.unwrap().items, []);
    let c = Calendar::daily().with(Field::Year, &one(2024)).unwrap();
    let spec = only(c);
    let plan = spec.compile().unwrap();
    assert_eq!(
        plan.next(at("20241230T000000Z"), WORK),
        hit("20241231T000000Z")
    );
    assert_eq!(plan.next(at("20241231T000000Z"), WORK), Ok(Next::Exhausted));
}

#[test]
fn member_of_a_recurrence_set() {
    let spec = only(clock(9, 0));
    let temporal = spec.compile().unwrap();
    let rule = Schedule::parse("DTSTART:20250101T120000Z\nRRULE:FREQ=DAILY;COUNT=2").unwrap();
    let rule = rule.compile().unwrap();
    let cron = Cron::parse(Dialect::Kubernetes, "0 9 2 * *").unwrap();
    let cron = cron.compile().unwrap();
    let window = at("20250101T000000Z")..at("20250104T000000Z");
    let set = RecurrenceSet::new()
        .include(temporal.clone())
        .include(rule)
        .exclude(cron.clone());
    let page = set.between(window.clone(), Limits::default()).unwrap();
    let expected = [
        at("20250101T090000Z"),
        at("20250101T120000Z"),
        at("20250102T120000Z"),
        at("20250103T090000Z"),
    ];
    assert_eq!(page.items, expected);
    assert_eq!(set.next(expected[2], WORK), hit("20250103T090000Z"));
    assert_eq!(set.matches(expected[0], WORK), Ok(true));
    // As an exclusion.
    let set = RecurrenceSet::new().include(cron).exclude(temporal);
    let page = set.between(window, Limits::default()).unwrap();
    assert!(page.items.is_empty());
}

/// The offset drops by 30 minutes at 02:00 local time, then rises by 30
/// minutes at 02:00 ten days later.
const HALF_HOUR: [i32; 2] = [36_000, 37_800];

fn half_hour_changes() -> [Transition; 2] {
    [
        // 02:00 at +10:30 becomes 01:30 at +10:00.
        Transition {
            at: at("20250105T153000Z"),
            offset: HALF_HOUR[0],
        },
        // 02:00 at +10:00 becomes 02:30 at +10:30.
        Transition {
            at: at("20250115T160000Z"),
            offset: HALF_HOUR[1],
        },
    ]
}

#[test]
fn labels_match_literally_across_changes() {
    let changes = half_hour_changes();
    let zone = Zone::new("half", "1", HALF_HOUR[1], &changes).unwrap();
    let spec = only(clock(1, 45));
    let plan = spec.compile_in(zone.clone(), None).unwrap();
    // 6 January has two 01:45 readings.
    assert_eq!(
        items(&plan, "20250104T120000Z", "20250107T000000Z"),
        [
            "20250104T151500Z",
            "20250105T151500Z",
            "20250105T154500Z",
            "20250106T154500Z"
        ]
    );
    assert_eq!(
        plan.next(at("20250105T151500Z"), WORK),
        hit("20250105T154500Z")
    );
    // 16 January has no 02:15 reading.
    let spec = only(clock(2, 15));
    let plan = spec.compile_in(zone.clone(), None).unwrap();
    assert_eq!(
        plan.next(at("20250114T161500Z"), WORK),
        hit("20250116T154500Z")
    );
    // A policy moves it by the size of the gap to 02:45.
    let plan = spec.compile_in(zone, Some(PRE_TRANSITION)).unwrap();
    assert_eq!(
        plan.next(at("20250114T161500Z"), WORK),
        hit("20250115T161500Z")
    );
}

#[test]
fn the_policy_applies_to_exclusions() {
    let changes = half_hour_changes();
    let zone = Zone::new("half", "1", HALF_HOUR[1], &changes).unwrap();
    let spec = every(900, 0).exclude(clock(1, 45)).unwrap();
    let window = ("20250105T150000Z", "20250105T160000Z");
    let plan = spec.compile_in(zone.clone(), None).unwrap();
    assert_eq!(
        items(&plan, window.0, window.1),
        ["20250105T150000Z", "20250105T153000Z"]
    );
    // Only the first of the two readings is excluded.
    let plan = spec.compile_in(zone, Some(PRE_TRANSITION)).unwrap();
    assert_eq!(
        items(&plan, window.0, window.1),
        ["20250105T150000Z", "20250105T153000Z", "20250105T154500Z"]
    );
}

/// Successors, pages and membership agree with a scan of every quarter hour
/// that applies the doc's formula. The wall clock comes from the offsets.
#[test]
fn queries_agree_with_the_set_formula() {
    let changes = half_hour_changes();
    let zone = Zone::new("half", "1", HALF_HOUR[1], &changes).unwrap();
    let quarter = Calendar::daily()
        .with(Field::Minute, &[Range::new(15, 45, 30)])
        .unwrap()
        .with(Field::Hour, &[Range::span(1, 2)])
        .unwrap();
    let excluded = clock(2, 45)
        .with(Field::DayOfWeek, &[Range::span(1, 3)])
        .unwrap();
    let (start, end) = (at("20250102T161500Z"), at("20250118T154500Z"));
    let spec = only(quarter)
        .interval(Interval::new(7 * 900, 900).unwrap())
        .unwrap()
        .exclude(excluded)
        .unwrap()
        .starting(start)
        .ending(end);
    let plan = spec.compile_in(zone, None).unwrap();
    let window = at("20250101T000000Z")..at("20250120T000000Z");
    let mut expected = Vec::new();
    let mut t = window.start;
    while t < window.end {
        let first = t < changes[0].at || t >= changes[1].at;
        let offset = i64::from(HALF_HOUR[usize::from(first)]);
        let local = LocalDateTime(t.0 + offset);
        let (h, m, _) = local.time();
        // 6 January 2025 is a Monday.
        let (_, _, day) = local.date();
        let monday_to_wednesday = matches!((i32::from(day) - 6).rem_euclid(7), 0..=2);
        let calendar = matches!(h, 1 | 2) && matches!(m, 15 | 45);
        let interval = (t.unix_seconds() - 900).rem_euclid(7 * 900) == 0;
        let removed = (h, m) == (2, 45) && monday_to_wednesday;
        let member = (calendar || interval) && !removed && start <= t && t <= end;
        assert_eq!(plan.matches(t, WORK), Ok(member), "{t}");
        if member {
            expected.push(t);
        }
        t = Instant(t.0 + 900);
    }
    let limits = Limits {
        items: 7,
        work: WORK,
    };
    let mut page = plan.between(window.clone(), limits).unwrap();
    let mut paged = page.items;
    while let Some(last) = page.more {
        page = plan.resume(window.clone(), last, limits).unwrap();
        paged.extend(page.items);
    }
    assert_eq!(paged, expected);
    let mut chain = Vec::new();
    let mut cursor = window.start;
    while let Next::At(t) = plan.next(cursor, WORK).unwrap() {
        chain.push(t);
        cursor = t;
    }
    assert_eq!(chain, expected);
}

#[cfg(feature = "iana")]
mod iana {
    use super::*;
    use crate::recurrence::IanaZone;

    #[test]
    fn new_york() {
        let zone = IanaZone::load("America/New_York").unwrap();
        let spec = only(clock(2, 30));
        let plan = spec.compile_in(zone.as_zone(), None).unwrap();
        assert_eq!(
            items(&plan, "20250308T000000Z", "20250311T000000Z"),
            ["20250308T073000Z", "20250310T063000Z"]
        );
        let spec = only(clock(1, 30));
        let plan = spec.compile_in(zone.as_zone(), None).unwrap();
        assert_eq!(
            items(&plan, "20251102T000000Z", "20251103T000000Z"),
            ["20251102T053000Z", "20251102T063000Z"]
        );
        assert_eq!(
            plan.next(at("20251102T053000Z"), WORK),
            hit("20251102T063000Z")
        );
    }

    /// The cases reported against the server's search in
    /// temporalio/temporal#13024 and its pull requests.
    #[test]
    fn reported_server_cases() {
        // A repeated time east of Greenwich fires at both instants.
        let zone = IanaZone::load("Europe/Berlin").unwrap();
        let spec = only(clock(2, 30));
        let plan = spec.compile_in(zone.as_zone(), None).unwrap();
        assert_eq!(
            items(&plan, "20251025T120000Z", "20251026T120000Z"),
            ["20251026T003000Z", "20251026T013000Z"]
        );
        assert_eq!(
            plan.next(at("20251026T003000Z"), WORK),
            hit("20251026T013000Z")
        );
        // Sundays at 09:00 on the Sunday whose midnight is skipped.
        let zone = IanaZone::load("America/Santiago").unwrap();
        let sundays = clock(9, 0).with(Field::DayOfWeek, &one(0)).unwrap();
        let spec = only(sundays);
        let plan = spec.compile_in(zone.as_zone(), None).unwrap();
        assert_eq!(
            items(&plan, "20260905T000000Z", "20260907T000000Z"),
            ["20260906T120000Z"]
        );
        // 02:15 falls in a half-hour gap and 02:45 does not.
        let zone = IanaZone::load("Australia/Lord_Howe").unwrap();
        let minutes = [Range::value(15), Range::value(45)];
        let spec = only(clock(2, 0).with(Field::Minute, &minutes).unwrap());
        let plan = spec.compile_in(zone.as_zone(), None).unwrap();
        assert_eq!(
            items(&plan, "20241005T000000Z", "20241006T000000Z"),
            ["20241005T154500Z"]
        );
    }

    #[test]
    fn policy_override() {
        let zone = IanaZone::load("America/New_York").unwrap();
        let spec = only(clock(1, 30)).calendar(clock(2, 30)).unwrap();
        let plan = spec
            .compile_in(zone.as_zone(), Some(PRE_TRANSITION))
            .unwrap();
        assert_eq!(
            items(&plan, "20250309T000000Z", "20250310T000000Z"),
            ["20250309T063000Z", "20250309T073000Z"]
        );
        assert_eq!(
            items(&plan, "20251102T000000Z", "20251103T000000Z"),
            ["20251102T053000Z", "20251102T073000Z"]
        );
    }

    /// 30-minute changes at 02:00 local time on 6 April and 5 October 2025.
    #[test]
    fn lord_howe() {
        let zone = IanaZone::load("Australia/Lord_Howe").unwrap();
        let spec = only(clock(1, 45));
        let plan = spec.compile_in(zone.as_zone(), None).unwrap();
        assert_eq!(
            items(&plan, "20250405T000000Z", "20250407T000000Z"),
            ["20250405T144500Z", "20250405T151500Z", "20250406T151500Z"]
        );
        let spec = only(clock(2, 15));
        let plan = spec.compile_in(zone.as_zone(), None).unwrap();
        assert_eq!(
            items(&plan, "20251003T000000Z", "20251006T000000Z"),
            ["20251003T154500Z", "20251005T151500Z"]
        );
    }

    /// Samoa had no 30 December 2011.
    #[test]
    fn apia_skipped_day() {
        let zone = IanaZone::load("Pacific/Apia").unwrap();
        let spec = only(clock(12, 0));
        let plan = spec.compile_in(zone.as_zone(), None).unwrap();
        assert_eq!(
            items(&plan, "20111229T000000Z", "20111231T000000Z"),
            ["20111229T220000Z", "20111230T220000Z"]
        );
    }

    #[test]
    fn horizon_in_an_iana_zone() {
        let zone = IanaZone::load("Asia/Tokyo").unwrap();
        let spec = only(hourly());
        let plan = spec.compile_in(zone.as_zone(), None).unwrap();
        // 23:00 on 31 December 2100 at +09:00.
        assert_eq!(
            plan.next(at("21001231T133000Z"), WORK),
            hit("21001231T140000Z")
        );
        assert_eq!(plan.next(at("21001231T140000Z"), WORK), Ok(Next::Exhausted));
    }
}

// ------------------------------------------------------------ cron strings

fn cron(text: &str) -> CronString {
    CronString::parse(text).unwrap()
}
fn crons(texts: &[&str]) -> Spec {
    texts.iter().fold(Spec::new(), |spec, text| {
        spec.cron_string(cron(text)).unwrap()
    })
}
/// The period and phase of an `@every` string, or how it is rejected.
fn every_of(text: &str) -> Result<(u64, u64), Error> {
    let c = CronString::parse(text)?;
    let i = c.interval().expect("an interval");
    assert!(c.cron().is_none());
    Ok((i.every(), i.phase()))
}
fn rejected(text: &str) -> &'static str {
    match CronString::parse(text) {
        Err(Error::Invalid(_)) => "invalid",
        Err(Error::Unsupported(_)) => "unsupported",
        other => panic!("{text:?}: {other:?}"),
    }
}

#[test]
fn cron_strings_keep_their_text() {
    for text in [
        "0 9 * * mon-fri",
        "  CRON_TZ=Europe/Berlin  30 2 * * *   # nightly ",
        "@every 90m/15m # drift",
        "@hourly",
        "5 0 0 1 jan * 2030-2040/5",
    ] {
        let c = cron(text);
        assert_eq!(c.source(), text);
        let spec = Spec::new().cron_string(c.clone()).unwrap();
        // The spec holds the string itself, not calendars made from it.
        assert_eq!(spec.cron_strings(), [c]);
        assert_eq!(spec.cron_strings()[0].source(), text);
        assert!(spec.calendars().is_empty());
        assert!(spec.intervals().is_empty());
    }
    let c = cron("  CRON_TZ=Europe/Berlin  30 2 * * *   # nightly ");
    assert_eq!(c.zone_name(), Some("Europe/Berlin"));
    assert_eq!(c.comment(), "nightly");
    assert_eq!(c.interval(), None);
    assert_eq!(c.cron().unwrap().dialect(), Dialect::Temporal);
    let c = cron("@every 90m/15m # drift");
    assert_eq!(c.interval(), Some(Interval::new(5400, 900).unwrap()));
    assert_eq!((c.zone_name(), c.comment()), (None, "drift"));
    // Equality is equality of the text.
    assert_eq!(cron("0 0 * * *"), cron("0 0 * * *"));
    assert_ne!(cron("0 0 * * *"), cron("@daily"));
    assert_eq!(CronString::parse(&" ".repeat(1025)), Err(Error::InputLimit));
}

#[test]
fn every_durations() {
    assert_eq!(every_of("@every 5d"), Ok((432_000, 0)));
    assert_eq!(every_of("@every 5h/45m"), Ok((18_000, 2_700)));
    assert_eq!(every_of("@every 1h30m"), Ok((5_400, 0)));
    assert_eq!(every_of("@every 1h1d"), Ok((90_000, 0)));
    assert_eq!(every_of("@every 1d1d"), Ok((172_800, 0)));
    assert_eq!(every_of("@every +90s/+30s"), Ok((90, 30)));
    assert_eq!(every_of("@every 007m"), Ok((420, 0)));
    assert_eq!(every_of("  @every 1h#c"), Ok((3_600, 0)));
    // An empty phase and a zero phase.
    assert_eq!(every_of("@every 1h/"), Ok((3_600, 0)));
    assert_eq!(every_of("@every 1h/0"), Ok((3_600, 0)));
    assert_eq!(every_of("@every 1h/-0"), Ok((3_600, 0)));
    assert_eq!(every_of("@every 1h/0s"), Ok((3_600, 0)));
    // Parts of a second are compared, then dropped.
    for unit in ["ns", "us", "\u{b5}s", "\u{3bc}s", "ms"] {
        let text = alloc::format!("@every 2s1{unit}/1s999{unit}");
        assert_eq!(every_of(&text), Ok((2, 1)), "{text}");
    }
    assert_eq!(every_of("@every 1500ms"), Ok((1, 0)));
    assert_eq!(every_of("@every 2s/1500ms"), Ok((2, 1)));
    assert_eq!(every_of("@every 1500ms/1200ms"), Ok((1, 0)));
    assert_eq!(every_of("@every 1000000000ns"), Ok((1, 0)));
    assert_eq!(rejected("@every 999999999ns"), "invalid");
    assert_eq!(rejected("@every 1s/1s"), "invalid");
    assert_eq!(rejected("@every 1s/1000ms"), "invalid");
    assert_eq!(rejected("@every 0"), "invalid");
    assert_eq!(rejected("@every 0s"), "invalid");
    assert_eq!(rejected("@every -1h"), "invalid");
    assert_eq!(rejected("@every 1d/-1h"), "invalid");
    // Up to 2^63 - 1 nanoseconds.
    assert_eq!(
        every_of("@every 2562047h47m16s854ms775us807ns"),
        Ok((9_223_372_036, 0))
    );
    assert_eq!(rejected("@every 2562047h47m16s854ms775us808ns"), "invalid");
    assert_eq!(every_of("@every 106751d"), Ok((9_223_286_400, 0)));
    assert_eq!(rejected("@every 106752d"), "invalid");
    assert_eq!(
        rejected("@every 99999999999999999999999999999999999999999d"),
        "invalid"
    );
    // Grammar.
    for text in [
        "@every",
        "@every ",
        "@every\t1h",
        "@every  1h",
        "@every 1h 30m",
        "@every 1",
        "@every h",
        "@every 1x",
        "@every 1hh",
        "@every 1H",
        "@every 1h/30m/10m",
        "@every 1h+30m",
        "@every ++1h",
        "@every 1e3s",
        "@every 1.2.3s",
        "@every .s",
        "@everyday",
        "@everything nothing",
    ] {
        assert_eq!(rejected(text), "invalid", "{text:?}");
    }
    // The server accepts these. Their meaning is not documented.
    for text in [
        "@every 1.5h",
        "@every .5d",
        "@every 1.h",
        "@every 1h/0.5s",
        "@every 0.5s",
        "@every -1.5h",
        "@everything 90m",
        "@every\t1h 2h",
        "CRON_TZ=UTC @every 1h",
        "TZ= @every 1h",
    ] {
        assert_eq!(rejected(text), "unsupported", "{text:?}");
    }
    // An invalid part wins.
    assert_eq!(rejected("@everything 0s"), "invalid");
    assert_eq!(rejected("CRON_TZ=UTC @every 1h/2h"), "invalid");
    assert_eq!(rejected("@every 1.5h/x"), "invalid");
    assert_eq!(rejected("@every 1.5h/99999999999999999999h"), "invalid");
    // Only the field form limits its comment.
    let long = alloc::format!("@every 1h # {}", "x".repeat(300));
    assert_eq!(every_of(&long), Ok((3_600, 0)));
}

#[test]
fn cron_strings_are_members() {
    // Fields, an interval form and a structured calendar in one spec.
    let spec = crons(&["0 9 13 * fri", "@every 36h"])
        .calendar(clock(12, 0))
        .unwrap();
    let plan = spec.compile().unwrap();
    assert_eq!(
        items(&plan, "20250612T000000Z", "20250615T000000Z"),
        [
            "20250612T120000Z",
            "20250613T090000Z",
            "20250613T120000Z",
            "20250614T000000Z",
            "20250614T120000Z",
        ]
    );
    assert_eq!(
        plan.next(at("20250613T000000Z"), WORK),
        hit("20250613T090000Z")
    );
    assert_eq!(plan.matches(at("20250613T090000Z"), WORK), Ok(true));
    assert_eq!(plan.matches(at("20250620T090000Z"), WORK), Ok(false));
    assert_eq!(plan.matches(at("20250614T000000Z"), WORK), Ok(true));
    // Pages resume across members.
    let window = at("20250612T000000Z")..at("20250615T000000Z");
    let limits = Limits {
        items: 2,
        ..Limits::default()
    };
    let first = plan.between(window.clone(), limits).unwrap();
    assert_eq!(
        first.items,
        [at("20250612T120000Z"), at("20250613T090000Z")]
    );
    let rest = plan.resume(window, first.more.unwrap(), limits).unwrap();
    assert_eq!(rest.items, [at("20250613T120000Z"), at("20250614T000000Z")]);
    // Exclusions remove cron hits of both forms.
    let thirteenth = Calendar::daily()
        .with(Field::Hour, &[Range::span(0, 23)])
        .unwrap()
        .with(Field::DayOfMonth, &one(13))
        .unwrap();
    let spec = crons(&["0 9 13 * fri", "@every 36h"])
        .exclude(thirteenth)
        .unwrap();
    let plan = spec.compile().unwrap();
    assert_eq!(
        items(&plan, "20250612T000000Z", "20250616T000000Z"),
        ["20250612T120000Z", "20250614T000000Z", "20250615T120000Z"]
    );
    // A cron string alone makes a spec non-empty.
    let plan_spec = crons(&["0 0 1 1 * 2030"]);
    let plan = plan_spec.compile().unwrap();
    assert_eq!(
        plan.next(at("20250101T000000Z"), WORK),
        hit("20300101T000000Z")
    );
    assert_eq!(plan.next(at("20300101T000000Z"), WORK), Ok(Next::Exhausted));
    // As a member of a recurrence set.
    let spec = crons(&["@daily"]);
    let plan = spec.compile().unwrap();
    let set = RecurrenceSet::new().include(plan);
    assert_eq!(
        set.next(at("20250101T000000Z"), WORK),
        hit("20250102T000000Z")
    );
}

#[test]
fn cron_strings_follow_the_spec_bounds() {
    // The default lower bound is 1970, and a `*` year reaches before 2000.
    let spec = crons(&["0 0 1 1 *"]);
    let plan = spec.compile().unwrap();
    assert_eq!(
        plan.next(at("19000101T000000Z"), WORK),
        hit("19700101T000000Z")
    );
    assert_eq!(
        plan.next(at("19981231T000000Z"), WORK),
        hit("19990101T000000Z")
    );
    let early = crons(&["0 0 1 1 *"]).starting(at("19000601T000000Z"));
    let plan = early.compile().unwrap();
    assert_eq!(
        plan.next(at("18000101T000000Z"), WORK),
        hit("19010101T000000Z")
    );
    // A year field is confined to 2000 through 2100.
    let spec = crons(&["0 0 1 1 * */1"]).starting(at("19000601T000000Z"));
    let plan = spec.compile().unwrap();
    assert_eq!(
        plan.next(at("18000101T000000Z"), WORK),
        hit("20000101T000000Z")
    );
    // Nothing after 2100, in UTC or in the local year of a zone.
    let spec = crons(&["0 0 1 1 *", "@every 1d"]);
    let plan = spec.compile().unwrap();
    assert_eq!(
        plan.next(at("21000101T000000Z"), WORK),
        hit("21000102T000000Z")
    );
    assert_eq!(plan.next(at("21001231T000000Z"), WORK), Ok(Next::Exhausted));
    let spec = crons(&["0 * * * *"]);
    let plan = spec.compile_in(fixed(-18_000), None).unwrap();
    assert_eq!(
        plan.next(at("21001231T180000Z"), WORK),
        hit("21001231T190000Z")
    );
    assert_eq!(plan.matches(at("21001231T230000Z"), WORK), Ok(true));
    let plan = spec.compile_in(fixed(18_000), None).unwrap();
    assert_eq!(plan.next(at("21001231T180000Z"), WORK), Ok(Next::Exhausted));
    assert_eq!(plan.matches(at("21001231T190000Z"), WORK), Ok(false));
    // The end bound is inclusive.
    let spec = crons(&["@hourly"]).ending(at("20250101T020000Z"));
    let plan = spec.compile().unwrap();
    assert_eq!(
        items(&plan, "20250101T000000Z", "20250102T000000Z"),
        ["20250101T000000Z", "20250101T010000Z", "20250101T020000Z"]
    );
}

#[test]
fn the_zone_prefix_names_the_zone_of_the_spec() {
    let london = "CRON_TZ=Europe/London 0 9 * * *";
    let spec = crons(&[london, "TZ=Europe/London @hourly"]);
    assert_eq!(spec.zone_name(), Some("Europe/London"));
    // The spec needs that zone, by name.
    assert_eq!(spec.compile().err(), Some(Error::MissingZone));
    let zone = Zone::new("Europe/London", "1", 3_600, &[]).unwrap();
    let plan = spec.compile_in(zone.clone(), None).unwrap();
    assert_eq!(
        plan.next(at("20250601T073000Z"), WORK),
        hit("20250601T080000Z")
    );
    let conflict = Some(Error::Invalid(Reason::TemporalZoneConflict));
    let other = Zone::new("Europe/Paris", "1", 3_600, &[]).unwrap();
    assert_eq!(spec.compile_in(other, None).err(), conflict);
    // The zone applies to every member, including structured calendars.
    let spec = crons(&[london]).calendar(clock(12, 0)).unwrap();
    let plan = spec.compile_in(zone.clone(), None).unwrap();
    assert_eq!(
        items(&plan, "20250601T000000Z", "20250602T000000Z"),
        ["20250601T080000Z", "20250601T110000Z"]
    );
    // Every cron string must name the same zone, or none may name one.
    let add = |first: &str, second: &str| {
        crons(&[first])
            .cron_string(cron(second))
            .map(|spec| spec.zone_name().map(ToString::to_string))
            .map_err(Some)
    };
    assert_eq!(
        add(london, "TZ=Europe/Paris 0 0 * * *"),
        Err(conflict.clone())
    );
    assert_eq!(add(london, "0 0 * * *"), Err(conflict.clone()));
    assert_eq!(add("0 0 * * *", london), Err(conflict.clone()));
    // `@every` names none.
    assert_eq!(add(london, "@every 1h"), Err(conflict.clone()));
    assert_eq!(add("@every 1h", london), Err(conflict));
    assert_eq!(add("@every 1h", "0 0 * * *"), Ok(None));
    assert_eq!(add(london, london), Ok(Some("Europe/London".to_string())));
    // Without a prefix any zone will do.
    let spec = crons(&["0 9 * * *"]);
    assert_eq!(spec.zone_name(), None);
    assert!(spec.compile().is_ok());
    assert!(spec.compile_in(zone, None).is_ok());
}

#[test]
fn cron_strings_resolve_labels_like_calendars() {
    // 02:30 is missing after the first change and occurs twice before it.
    let changes = half_hour_changes();
    let zone = Zone::new("half", "1", HALF_HOUR[1], &changes).unwrap();
    let text = "45 1 * * *";
    let spec = crons(&[text]);
    let calendar = only(clock(1, 45));
    let window = (changes[0].at.0 - 3 * DAY, changes[1].at.0 + 3 * DAY);
    for policy in [None, Some(PRE_TRANSITION)] {
        let from_text = spec.compile_in(zone.clone(), policy).unwrap();
        let from_ranges = calendar.compile_in(zone.clone(), policy).unwrap();
        let page = |plan: &SpecPlan| {
            plan.between(Instant(window.0)..Instant(window.1), Limits::default())
                .unwrap()
                .items
        };
        assert_eq!(page(&from_text), page(&from_ranges));
        assert!(!page(&from_text).is_empty());
    }
}

#[test]
fn work_is_charged_per_cron_string() {
    let t = unix(60);
    // `@every` costs one unit, like an interval.
    let spec = crons(&["@every 1m", "@every 1m/1s"]);
    let plan = spec.compile().unwrap();
    assert_eq!(plan.next(t, 1), Err(Error::BudgetExceeded));
    assert_eq!(plan.next(t, 2), Ok(Next::At(unix(61))));
    assert_eq!(plan.matches(t, 0), Err(Error::BudgetExceeded));
    assert_eq!(plan.matches(t, 1), Ok(true));
    // The field form costs what the same calendar costs.
    let spec = crons(&["0 1 * * *"]);
    let plan = spec.compile().unwrap();
    assert_eq!(plan.next(t, 2), Err(Error::BudgetExceeded));
    assert_eq!(plan.next(t, 3), Ok(Next::At(unix(3600))));
    // More than 1,024 cron strings.
    let mut spec = Spec::new();
    for _ in 0..1024 {
        spec = spec.cron_string(cron("@daily")).unwrap();
    }
    assert_eq!(
        spec.cron_string(cron("@daily")).err(),
        Some(Error::InputLimit)
    );
}

/// Cases reported upstream as temporalio/temporal#13024, written as the
/// cron strings of the report.
#[test]
fn reported_cron_strings() {
    // Sundays at 09:00 in a zone whose spring change covers midnight.
    let changes = [Transition {
        at: at("20250907T040000Z"),
        offset: -10_800,
    }];
    let zone = Zone::new("America/Santiago", "1", -14_400, &changes).unwrap();
    let spec = crons(&["CRON_TZ=America/Santiago 0 9 * * 0"]);
    let plan = spec.compile_in(zone, None).unwrap();
    assert_eq!(
        plan.next(at("20250901T000000Z"), WORK),
        hit("20250907T120000Z")
    );
    assert_eq!(
        plan.next(at("20250907T120000Z"), WORK),
        hit("20250914T120000Z")
    );
    // Lord Howe: 02:15 and 02:45 where the clock repeats 01:30 to 02:00.
    let changes = [Transition {
        at: at("20250405T150000Z"),
        offset: 37_800,
    }];
    let zone = Zone::new("Australia/Lord_Howe", "1", 39_600, &changes).unwrap();
    let spec = crons(&["15,45 2 * * *"]);
    let plan = spec.compile_in(zone, None).unwrap();
    assert_eq!(
        items(&plan, "20250405T120000Z", "20250406T120000Z"),
        ["20250405T154500Z", "20250405T161500Z"]
    );
}

/// A query passes its budget on to each test of an exclusion, so a small one
/// shows that a test does not go through all the labels between the offsets on
/// the two sides of a change. Apia left out December 30 of 2011.
#[test]
fn excluding_every_second_near_a_change_is_cheap() {
    let changes = [Transition {
        at: at("20111230T100000Z"),
        offset: 50_400,
    }];
    let table = Zone::new("Pacific/Apia", "1", -36_000, &changes).unwrap();
    let seconds = hourly()
        .with(Field::Minute, &[Range::span(0, 59)])
        .and_then(|c| c.with(Field::Second, &[Range::span(0, 59)]))
        .unwrap();
    let december = seconds.clone().with(Field::Month, &one(12)).unwrap();
    let spec = only(seconds).exclude(december).unwrap();
    let zones = [
        table,
        #[cfg(feature = "iana")]
        crate::recurrence::IanaZone::load("Pacific/Apia")
            .unwrap()
            .as_zone(),
    ];
    for zone in zones {
        let plan = spec.compile_in(zone, None).unwrap();
        for hours in (-120..48).step_by(5) {
            let t = Instant(changes[0].at.0 + hours * 3_600 + 7);
            // Local December ends at 10:00Z of the 31st.
            let excluded = t < at("20111231T100000Z");
            assert_eq!(plan.matches(t, 12), Ok(!excluded), "{t}");
            // Each of the 100 seconds costs its own unit.
            let window = t..Instant(t.0 + 100);
            let page = plan.between(
                window,
                Limits {
                    items: 16,
                    work: 320,
                },
            );
            let count = if excluded { 0 } else { 16 };
            assert_eq!(page.unwrap().items.len(), count, "{t}");
            let limits = Limits {
                items: 16,
                work: 400,
            };
            for gap in [Gap::Skip, Gap::ShiftForward, Gap::ShiftBackward] {
                let policy = Some(Policy {
                    gap,
                    ..LITERAL_CLOCK
                });
                let plan = spec.compile_in(plan.zone.clone().unwrap(), policy).unwrap();
                let page = plan.overlapping(t..Instant(t.0 + 100), limits);
                let ample = plan.overlapping(
                    t..Instant(t.0 + 100),
                    Limits {
                        items: 16,
                        work: 1_000_000,
                    },
                );
                assert_eq!(page, ample, "{t} {gap:?}");
            }
        }
    }
}

/// After an excluded start in the last second, `next` asks each calendar once more under an
/// error policy, for one unit and what the calendar spends. Under another policy it asks nothing.
#[test]
fn work_after_an_excluded_start_in_the_last_second() {
    let zone = fixed(0);
    let strict = Policy {
        gap: Gap::Error,
        ..LITERAL_CLOCK
    };
    let least = |calendars: usize, end: i64, policy| {
        let mut spec = Spec::new().ending(unix(end));
        for _ in 0..calendars {
            spec = spec.calendar(clock(1, 0)).unwrap();
        }
        let spec = spec.exclude(clock(1, 0)).unwrap();
        let plan = spec.compile_in(zone.clone(), Some(policy)).unwrap();
        let answers = |&work: &usize| plan.next(unix(3_599), work) == Ok(Next::Exhausted);
        let least = (0..1_000).find(answers).unwrap();
        assert!((least..1_000).all(|work| answers(&work)));
        least
    };
    // One unit for each calendar and one for the exclusion. Each of them then needs two, for
    // the day and its clock.
    for calendars in 1..=3 {
        assert_eq!(least(calendars, 3_600, LITERAL_CLOCK), calendars + 3);
        assert_eq!(least(calendars, 3_600, strict), 2 * calendars + 3);
        // As much as the search that bounds of one second more need.
        assert_eq!(least(calendars, 3_601, LITERAL_CLOCK), 2 * calendars + 3);
        assert_eq!(least(calendars, 3_601, strict), 2 * calendars + 3);
    }
}
