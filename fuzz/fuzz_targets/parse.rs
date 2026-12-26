#![no_main]
use libfuzzer_sys::fuzz_target;
use occura::recurrence::*;

/// The occurrence at `start` ends at or after it. A computed end never fails
/// for a label that the policy rejects. One unit pays for it.
fn check_end(plan: &Plan, start: Instant, work: usize) {
    match plan.end_of(start, work + 1) {
        Ok(Some(end)) => assert!(end >= start),
        end => assert_eq!(end, Err(Error::OutOfRange)),
    }
}

/// The zone that a fragment names, with one forward and one backward change.
fn zone(basis: &Basis) -> Option<Zone> {
    let name = match basis {
        Basis::Zoned(name) => name,
        _ => "Fuzz",
    };
    let change = |at: &str, offset| Transition {
        at: at.parse().unwrap(),
        offset,
    };
    let changes = [
        change("20240310T070000Z", -14_400),
        change("20241103T060000Z", -18_000),
    ];
    Zone::new(name, "v", -18_000, &changes).ok()
}

fuzz_target!(|bytes: &[u8]| {
    let Ok(s) = core::str::from_utf8(bytes) else {
        return;
    };
    if let Ok(t) = s.parse::<Instant>() {
        assert_eq!(t.to_string().parse::<Instant>(), Ok(t));
    }
    if let Ok(length) = s.parse::<Length>() {
        let start = "20240101T000000Z";
        let text = format!("DTSTART:{start}\nDURATION:{s}");
        let written = Schedule::parse(&text).and_then(|s| s.compile());
        let plain = Schedule::parse(&format!("DTSTART:{start}")).unwrap();
        let attached = plain.compile().unwrap().lasting(length);
        let start = start.parse().unwrap();
        let end = |plan: Result<Plan, Error>| plan.and_then(|plan| plan.end_of(start, 2));
        if length == Length::exact(0) {
            // A line can write zero, and a caller cannot attach it.
            assert_eq!(end(written), Ok(Some(start)));
            assert_eq!(end(attached), Err(Error::Invalid(Reason::ZeroLength)));
        } else {
            // Attaching a length means the same as a DURATION line.
            assert_eq!(end(written), end(attached));
        }
    }
    if let Ok(rule) = RRule::parse(s) {
        assert_eq!(rule.source(), s);
        let start = "20240101T000000Z".parse().unwrap();
        if let Ok(built) = Schedule::from_rule(start, rule) {
            let again = Schedule::parse(built.source()).unwrap();
            assert_eq!(format!("{again:?}"), format!("{built:?}"));
        }
    }
    if let Ok(schedule) = Schedule::parse(s) {
        assert_eq!(schedule.source(), s);
        let a = Instant::from_unix(0).unwrap();
        if let Ok(plan) = schedule.compile() {
            if let Ok(Next::At(hit)) = plan.next(a, 128) {
                assert!(hit > a);
                assert_eq!(plan.matches(hit, 128), Ok(true));
                check_end(&plan, hit, 128);
            }
        } else if let Some(zone) = zone(schedule.basis()) {
            for policy in [PRE_TRANSITION, LITERAL_CLOCK] {
                let Ok(plan) = schedule.compile_in(zone.clone(), policy) else {
                    continue;
                };
                if let Ok(Next::At(hit)) = plan.next(a, 128) {
                    if plan.matches(hit, 128) == Ok(true) {
                        check_end(&plan, hit, 128);
                    }
                }
            }
        }
    }
});
