#![cfg(feature = "recurrence")]
//! Compiled plans own their data and outlive what they were compiled from.
use occura::recurrence::{
    cron::{Cron, CronPlan, Dialect},
    temporal::{Calendar, Field, Range, Spec, SpecPlan},
    *,
};
use std::{collections::HashMap, thread};

// Fails to compile if a plan borrows, or cannot move to or be shared with
// another thread.
const fn owned<T: Send + Sync + 'static>() {}
const _: () = {
    owned::<Plan>();
    owned::<CronPlan>();
    owned::<SpecPlan>();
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
}

#[test]
fn plans_live_in_a_cache_and_move_to_a_thread() {
    let mut cache: HashMap<&str, Box<dyn Occurrences + Send + Sync>> = HashMap::new();
    let rule = "DTSTART;TZID=America/New_York:20251031T090000\nRRULE:FREQ=DAILY";
    cache.insert("rule", Box::new(zoned_rule(rule).unwrap()));
    cache.insert("cron", Box::new(cron("0 9 * * *").unwrap()));
    cache.insert("spec", Box::new(spec(9).unwrap()));
    let found = thread::spawn(move || {
        let after = at("20251102T050000Z");
        cache
            .values()
            .all(|plan| plan.next(after, 100) == Ok(Next::At(at("20251102T140000Z"))))
    });
    assert!(found.join().unwrap());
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
