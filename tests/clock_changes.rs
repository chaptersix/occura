//! Cron and Temporal plans in IANA zones take the offsets near the start of a
//! query from a shortcut. These queries go past the days that it covers, with
//! another clock change on the way. New York changed to UTC-4 on 2026-03-08
//! at 07:00Z and to UTC-5 on 2026-11-01 at 06:00Z.
#![cfg(feature = "iana")]

use occura::recurrence::*;

const WORK: usize = 100_000;

fn at(text: &str) -> Instant {
    text.parse().unwrap()
}
fn new_york() -> Zone {
    IanaZone::load("America/New_York").unwrap().as_zone()
}
fn cron(text: &str) -> cron::CronPlan {
    let cron = cron::Cron::parse(cron::Dialect::Posix2017, text).unwrap();
    cron.compile_in(new_york(), None).unwrap()
}
fn temporal(text: &str) -> temporal::SpecPlan {
    let text = temporal::CronString::parse(text).unwrap();
    let spec = temporal::Spec::new().cron_string(text).unwrap();
    spec.compile_in(new_york(), None).unwrap()
}

/// The query starts a day before the change to UTC-5. Noon on 1 July is after
/// the next change back to UTC-4, so it is 16:00Z.
#[test]
fn next_after_the_second_change() {
    let text = "0 12 1 7 *";
    let from = at("20261031T000000Z");
    let want = Ok(Next::At(at("20270701T160000Z")));
    assert_eq!(cron(text).next(from, WORK), want);
    assert_eq!(temporal(text).next(from, WORK), want);
}

/// 03:30 is 08:30Z at UTC-5 on 4 to 7 March and 07:30Z at UTC-4 on 8 March.
/// The window ends at 08:00Z that day, so it has all five.
#[test]
fn window_that_ends_just_after_a_change() {
    let text = "30 3 * * *";
    let window = || at("20260304T000000Z")..at("20260308T080000Z");
    let want = [
        "20260304T083000Z",
        "20260305T083000Z",
        "20260306T083000Z",
        "20260307T083000Z",
        "20260308T073000Z",
    ];
    let want = want.map(at).to_vec();
    let limits = Limits {
        items: 10,
        work: WORK,
    };
    let page = cron(text).between(window(), limits).unwrap();
    assert_eq!(page.items, want);
    let page = temporal(text).between(window(), limits).unwrap();
    assert_eq!(page.items, want);
}
