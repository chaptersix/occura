#![cfg(feature = "recurrence")]
//! Compiled plans and sets own their data and outlive what they were compiled from.
use occura::recurrence::{
    cron::{Cron, CronPlan, Dialect},
    temporal::{Calendar, Field, Range, Spec, SpecPlan},
    *,
};
use std::{collections::HashMap, sync::Arc, thread};

// Fails to compile if a plan borrows, or cannot move to or be shared with
// another thread.
const fn owned<T: Send + Sync + 'static>() {}
const _: () = {
    owned::<Plan>();
    owned::<CronPlan>();
    owned::<SpecPlan>();
    owned::<RecurrenceSet>();
    owned::<Zone>();
    owned::<Context>();
    owned::<Preview>();
};

fn at(text: &str) -> Instant {
    text.parse().unwrap()
}

/// One hour back on 2 November 2025 at 06:00 UTC, from a table that ends
/// with this call.
fn new_york() -> Zone {
    let name = String::from("America/New_York");
    let version = String::from("local-1");
    let changes = vec![
        Transition {
            at: at("20250309T070000Z"),
            offset: -4 * 3600,
        },
        Transition {
            at: at("20251102T060000Z"),
            offset: -5 * 3600,
        },
    ];
    Zone::new(&name, &version, -5 * 3600, &changes).unwrap()
}

fn utc_rule(text: &str) -> Result<Plan, Error> {
    let text = text.to_owned();
    Schedule::parse(&text)?.compile()
}

fn zoned_rule(text: &str) -> Result<Plan, Error> {
    let text = text.to_owned();
    Schedule::parse(&text)?.compile_in(new_york(), PRE_TRANSITION)
}

fn cron(text: &str) -> Result<CronPlan, Error> {
    let text = text.to_owned();
    Cron::parse(Dialect::Kubernetes, &text)?.compile_in(new_york(), None)
}

fn spec(hour: i32) -> Result<SpecPlan, Error> {
    let nine = Calendar::daily().with(Field::Hour, &[Range::value(hour)])?;
    // The fall-back day is Sunday 2 November.
    let saturday = nine
        .clone()
        .with(Field::DayOfWeek, &[Range::value(6)])?
        .with_comment("not on Saturdays")?;
    Spec::new()
        .calendar(nine)?
        .exclude(saturday)?
        .compile_in(new_york(), None)
}

/// 09:00 every day from 31 October 2025, except the second of a month and
/// Saturdays at 13:00 UTC, which is 09:00 until the clocks change.
fn set() -> Result<RecurrenceSet, Error> {
    let daily = zoned_rule("DTSTART;TZID=America/New_York:20251031T090000\nRRULE:FREQ=DAILY")?;
    let weekend = Schedule::parse("DTSTART:20251101T130000Z\nRRULE:FREQ=WEEKLY")?;
    Ok(RecurrenceSet::new()
        .include(daily)
        .exclude(cron("0 9 2 * *")?)
        .exclude(weekend.compile()?))
}

#[test]
fn a_function_parses_compiles_and_returns_a_plan() {
    let plan = utc_rule("DTSTART:20250101T090000Z\nRRULE:FREQ=DAILY;COUNT=2").unwrap();
    assert_eq!(plan.snapshot(), None);
    assert_eq!(
        plan.next(at("20250101T090000Z"), 100),
        Ok(Next::At(at("20250102T090000Z")))
    );
    assert_eq!(plan.next(at("20250102T090000Z"), 100), Ok(Next::Exhausted));

    // 09:00 is 13:00 UTC on 1 November and 14:00 UTC from 2 November. The
    // specification excludes the Saturday.
    let after = at("20251101T120000Z");
    let (saturday, sunday) = (at("20251101T130000Z"), at("20251102T140000Z"));
    let plan =
        zoned_rule("DTSTART;TZID=America/New_York:20251031T090000\nRRULE:FREQ=DAILY").unwrap();
    assert_eq!(plan.snapshot(), Some("local-1"));
    assert_eq!(plan.next(after, 100), Ok(Next::At(saturday)));
    assert_eq!(plan.next(saturday, 100), Ok(Next::At(sunday)));
    let plan = cron("0 9 * * *").unwrap();
    assert_eq!(plan.next(after, 100), Ok(Next::At(saturday)));
    assert_eq!(plan.next(saturday, 100), Ok(Next::At(sunday)));
    let plan = spec(9).unwrap();
    assert_eq!(plan.next(after, 100), Ok(Next::At(sunday)));
    // Saturday 1 and Sunday 2 November are both excluded.
    let monday = at("20251103T140000Z");
    let set = set().unwrap();
    assert_eq!(set.next(after, 100), Ok(Next::At(monday)));
    assert_eq!(set.matches(saturday, 100), Ok(false));
    assert_eq!(set.matches(sunday, 100), Ok(false));
}

#[test]
fn plans_live_in_a_cache_and_move_to_a_thread() {
    let mut cache: HashMap<&str, Box<dyn Occurrences + Send + Sync>> = HashMap::new();
    let rule = "DTSTART;TZID=America/New_York:20251031T090000\nRRULE:FREQ=DAILY";
    cache.insert("rule", Box::new(zoned_rule(rule).unwrap()));
    cache.insert("cron", Box::new(cron("0 9 * * *").unwrap()));
    cache.insert("spec", Box::new(spec(9).unwrap()));
    let nested = RecurrenceSet::new().include(spec(9).unwrap());
    cache.insert("set", Box::new(nested));
    let found = thread::spawn(move || {
        let after = at("20251102T050000Z");
        cache
            .values()
            .all(|plan| plan.next(after, 100) == Ok(Next::At(at("20251102T140000Z"))))
    });
    assert!(found.join().unwrap());
}

#[test]
fn members_are_sets_shared_plans_and_boxes() {
    // The second of each month at 09:00, shared by both sets.
    let second = Arc::new(cron("0 9 2 * *").unwrap());
    let boxed: Box<dyn Occurrences + Send + Sync> = Box::new(cron("0 9 * * *").unwrap());
    let inner = RecurrenceSet::new().include(boxed).exclude(second.clone());
    let window = at("20251101T000000Z")..at("20251105T000000Z");
    let page = inner.between(window.clone(), Limits::default()).unwrap();
    let expected = ["20251101T130000Z", "20251103T140000Z", "20251104T140000Z"];
    assert_eq!(page.items, expected.map(at));
    // Adds the second back at 14:00 UTC and takes the third out.
    let outer = RecurrenceSet::new()
        .include(inner)
        .include(second)
        .exclude(cron("0 9 3 * *").unwrap());
    let found = thread::spawn(move || {
        let page = outer.between(window, Limits::default()).unwrap();
        assert_eq!(outer.next(page.items[1], 100), Ok(Next::At(page.items[2])));
        page.items
    });
    let expected = ["20251101T130000Z", "20251102T140000Z", "20251104T140000Z"];
    assert_eq!(found.join().unwrap(), expected.map(at));
}

#[test]
fn two_sets_share_one_rule_plan() {
    let rule = "DTSTART;TZID=America/New_York:20251031T090000\nRRULE:FREQ=DAILY;COUNT=4";
    let plan = Arc::new(zoned_rule(rule).unwrap());
    let with = RecurrenceSet::new().include(plan.clone());
    let without = RecurrenceSet::new()
        .include(cron("0 9 * * *").unwrap())
        .exclude(plan.clone());
    // Both sets and this function hold the one plan.
    assert_eq!(Arc::strong_count(&plan), 3);
    let window = at("20251031T000000Z")..at("20251105T000000Z");
    let page = with.between(window.clone(), Limits::default()).unwrap();
    let four = [
        "20251031T130000Z",
        "20251101T130000Z",
        "20251102T140000Z",
        "20251103T140000Z",
    ];
    assert_eq!(page.items, four.map(at));
    let page = without.between(window, Limits::default()).unwrap();
    assert_eq!(page.items, [at("20251104T140000Z")]);
}

#[test]
fn a_cloned_table_zone_answers_as_the_original() {
    let zone = new_york();
    let copy = zone.clone();
    let rule = "DTSTART;TZID=America/New_York:20251031T090000\nRRULE:FREQ=DAILY";
    let schedule = Schedule::parse(rule).unwrap();
    let window = at("20251101T000000Z")..at("20251104T000000Z");
    let expected = ["20251101T130000Z", "20251102T140000Z", "20251103T140000Z"].map(at);
    let check = |zone: Zone| {
        assert_eq!(
            (zone.name(), zone.version()),
            ("America/New_York", "local-1")
        );
        let gap = zone.preview("20250309T023000".parse().unwrap()).unwrap();
        assert!(matches!(gap.mapping(), LocalMapping::Gap(_)));
        let plan = schedule.compile_in(zone, PRE_TRANSITION).unwrap();
        let page = plan.between(window.clone(), Limits::default()).unwrap();
        assert_eq!(page.items, expected);
    };
    // The copy outlives the original.
    check(zone);
    check(copy);
}

#[test]
fn a_box_answers_as_its_plan() {
    let plan = cron("0 9 * * *").unwrap();
    let boxed: Box<dyn Occurrences> = Box::new(plan.clone());
    let (t, day) = (at("20251101T130000Z"), at("20251102T000000Z"));
    assert_eq!(Occurrences::matches(&boxed, t, 100), Ok(true));
    assert_eq!(Occurrences::matches(&boxed, day, 100), Ok(false));
    assert_eq!(Occurrences::first_in(&boxed, t..day, 100), Ok(Some(t)));
    assert_eq!(Occurrences::next(&boxed, t, 0), plan.next(t, 0));
    assert_eq!(
        Occurrences::next(&boxed, t, 100),
        Ok(Next::At(at("20251102T140000Z")))
    );
}

#[test]
fn an_arc_answers_as_its_plan() {
    let plan = cron("0 9 * * *").unwrap();
    let shared: Arc<dyn Occurrences> = Arc::new(plan.clone());
    let (t, day) = (at("20251101T130000Z"), at("20251102T000000Z"));
    assert_eq!(Occurrences::matches(&shared, t, 100), Ok(true));
    assert_eq!(Occurrences::matches(&shared, day, 100), Ok(false));
    assert_eq!(Occurrences::first_in(&shared, t..day, 100), Ok(Some(t)));
    assert_eq!(Occurrences::next(&shared, t, 0), plan.next(t, 0));
    assert_eq!(
        Occurrences::next(&shared, t, 100),
        Ok(Next::At(at("20251102T140000Z")))
    );
}

#[test]
fn a_preview_outlives_its_zone() {
    let preview = new_york()
        .preview("20250309T023000".parse().unwrap())
        .unwrap();
    assert!(matches!(preview.mapping(), LocalMapping::Gap(_)));
    assert_eq!(preview.resolve(LITERAL_CLOCK), Ok(Resolution::Skipped));
}

#[cfg(feature = "iana")]
#[test]
fn a_plan_outlives_the_loaded_zone() {
    let plan = {
        let zone = IanaZone::load("America/New_York").unwrap();
        Schedule::parse("DTSTART;TZID=America/New_York:20251101T090000\nRRULE:FREQ=DAILY")
            .unwrap()
            .compile_in(zone.as_zone(), PRE_TRANSITION)
            .unwrap()
    };
    assert_eq!(
        plan.next(at("20251101T130000Z"), 100),
        Ok(Next::At(at("20251102T140000Z")))
    );
}
