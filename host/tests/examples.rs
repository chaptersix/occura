//! The examples of README.md and `Schedule::compile_in` through the host API
//! and through the API of the format. The calendar example of the README has
//! no schedule, and is the only one that the host API cannot express.
use occura::recurrence::{
    IanaZone, Instant, Limits, Next, Policy, RRule, Schedule, LITERAL_CLOCK, PRE_TRANSITION,
};
use occura_host::{open, Format, Handle, NamedPolicy, Stop};

const EFFORT: u32 = 100_000;
const NEW_YORK: &str = "America/New_York";

fn at(text: &str) -> i64 {
    text.parse::<Instant>().unwrap().unix_seconds()
}

#[test]
fn readme_last_friday_of_the_month() {
    let jan = Instant::utc(2025, 1, 31, 9, 0, 0).unwrap();
    let feb = Instant::utc(2025, 2, 28, 9, 0, 0).unwrap();
    let rule = "FREQ=MONTHLY;BYDAY=-1FR;COUNT=3";
    let schedule = Schedule::from_rule(jan, RRule::parse(rule).unwrap()).unwrap();
    let plan = schedule.compile().unwrap();
    assert_eq!(plan.next(jan, Limits::default().work), Ok(Next::At(feb)));
    assert_eq!(plan.matches(feb, Limits::default().work), Ok(true));
    assert_eq!(
        plan.between(jan..feb, Limits::default()).unwrap().items,
        [jan]
    );

    let value = open(
        Format::RruleValue,
        rule,
        Some("20250131T090000Z"),
        None,
        None,
        None,
    );
    let text = format!("DTSTART:20250131T090000Z\nRRULE:{rule}");
    let fragment = open(Format::RruleFragment, &text, None, None, None, None);
    for handle in [value.unwrap(), fragment.unwrap()] {
        let (jan, feb) = (jan.unix_seconds(), feb.unix_seconds());
        assert_eq!(handle.next(jan, EFFORT), Ok(feb));
        assert_eq!(handle.matches(feb, EFFORT), Ok(true));
        assert_eq!(handle.matches(feb + 1, EFFORT), Ok(false));
        assert_eq!(handle.between(jan, feb, 100, EFFORT).unwrap().items, [jan]);
    }
}

/// Compare the first occurrences of a rule in New York in both APIs and
/// with the instants that the documentation states.
fn new_york(start: &str, rule: &str, name: Option<NamedPolicy>, policy: Policy, want: &[&str]) {
    let text = format!("DTSTART;TZID={NEW_YORK}:{start}\nRRULE:{rule}");
    let schedule = Schedule::parse(&text).unwrap();
    let zone = IanaZone::load(NEW_YORK).unwrap();
    let plan = schedule.compile_in(zone.as_zone(), policy).unwrap();
    let range =
        Instant::utc(2024, 1, 1, 0, 0, 0).unwrap()..Instant::utc(2025, 1, 1, 0, 0, 0).unwrap();
    let limits = Limits {
        work: EFFORT as usize,
        items: want.len(),
    };
    let core = plan.between(range.clone(), limits).unwrap();
    let core_items: Vec<i64> = core.items.iter().map(|t| t.unix_seconds()).collect();
    let want: Vec<i64> = want.iter().map(|t| at(t)).collect();
    assert_eq!(core_items, want, "{text}");

    let (lo, hi) = (range.start.unix_seconds(), range.end.unix_seconds());
    let fragment = open(
        Format::RruleFragment,
        &text,
        None,
        Some(NEW_YORK),
        name,
        None,
    );
    let value = open(
        Format::RruleValue,
        rule,
        Some(start),
        Some(NEW_YORK),
        name,
        None,
    );
    for handle in [fragment.unwrap(), value.unwrap()] {
        let page = handle.between(lo, hi, want.len() as u32, EFFORT).unwrap();
        assert_eq!(page.items, want, "{text}");
        assert_eq!(page.more, core.more.map(Instant::unix_seconds), "{text}");
        // The same instants one at a time, and as pages of one.
        let mut cursor = lo;
        for &t in &want {
            assert_eq!(handle.next(cursor, EFFORT), Ok(t), "{text}");
            assert_eq!(handle.matches(t, EFFORT), Ok(true), "{text}");
            cursor = t;
        }
        let mut page = handle.between(lo, hi, 1, EFFORT).unwrap();
        for &t in &want[1..] {
            page = handle
                .resume(lo, hi, page.more.unwrap(), 1, EFFORT)
                .unwrap();
            assert_eq!(page.items, [t], "{text}");
        }
    }
}

#[test]
fn half_hours_across_the_spring_change() {
    let run = |name, policy, want: &[&str]| {
        let rule = "FREQ=MINUTELY;INTERVAL=30;COUNT=6";
        new_york("20240310T010000", rule, name, policy, want);
    };
    let merged = [
        "20240310T060000Z",
        "20240310T063000Z",
        "20240310T070000Z",
        "20240310T073000Z",
    ];
    let every = [
        "20240310T060000Z",
        "20240310T063000Z",
        "20240310T070000Z",
        "20240310T073000Z",
        "20240310T080000Z",
        "20240310T083000Z",
    ];
    run(None, PRE_TRANSITION, &merged);
    run(Some(NamedPolicy::PreTransition), PRE_TRANSITION, &merged);
    run(Some(NamedPolicy::LiteralClock), LITERAL_CLOCK, &every);
    let elapsed = Some(NamedPolicy::PreTransitionElapsed);
    run(elapsed, PRE_TRANSITION.elapsed(), &every);
    let elapsed = Some(NamedPolicy::LiteralClockElapsed);
    run(elapsed, LITERAL_CLOCK.elapsed(), &every);
}

#[test]
fn hours_across_the_autumn_change() {
    let run = |rule, name, policy, want: &[&str]| {
        new_york("20241102T230000", rule, name, policy, want);
    };
    let omitted = [
        "20241103T030000Z",
        "20241103T040000Z",
        "20241103T050000Z",
        "20241103T070000Z",
    ];
    let every = [
        "20241103T030000Z",
        "20241103T040000Z",
        "20241103T050000Z",
        "20241103T060000Z",
        "20241103T070000Z",
        "20241103T080000Z",
    ];
    let elapsed = Some(NamedPolicy::PreTransitionElapsed);
    let literal = Some(NamedPolicy::LiteralClock);
    run("FREQ=HOURLY", None, PRE_TRANSITION, &omitted);
    run(
        "FREQ=HOURLY",
        elapsed,
        PRE_TRANSITION.elapsed(),
        &every[..5],
    );
    run("FREQ=HOURLY", literal, LITERAL_CLOCK, &every);
    // COUNT=5 returns six: the repeated 01:00 spends one and yields two.
    run("FREQ=HOURLY;COUNT=5", literal, LITERAL_CLOCK, &every);
}

#[test]
fn a_handle_outlives_its_inputs_and_crosses_threads() {
    fn shared<T: Send + Sync + 'static>(_: &T) {}
    fn local() -> Result<Handle, Stop> {
        let text = String::from("FREQ=DAILY");
        let start = String::from("20250101T090000");
        let zone = String::from(NEW_YORK);
        let handle = open(
            Format::RruleValue,
            &text,
            Some(&start),
            Some(&zone),
            None,
            None,
        );
        drop((text, start, zone));
        handle
    }
    let handle = local().unwrap();
    shared(&handle);
    let next = std::thread::spawn(move || handle.next(at("20250101T140000Z"), EFFORT));
    assert_eq!(next.join().unwrap(), Ok(at("20250102T140000Z")));
}
