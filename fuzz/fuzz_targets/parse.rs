#![no_main]
use libfuzzer_sys::fuzz_target;
use occura::recurrence::*;

fuzz_target!(|bytes: &[u8]| {
    let Ok(s) = core::str::from_utf8(bytes) else {
        return;
    };
    if let Ok(t) = s.parse::<Instant>() {
        assert_eq!(t.to_string().parse::<Instant>(), Ok(t));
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
        if let Ok(plan) = schedule.compile() {
            let a = Instant::from_unix(0).unwrap();
            if let Ok(Next::At(hit)) = plan.next(a, 128) {
                assert!(hit > a);
                assert_eq!(plan.matches(hit, 128), Ok(true));
            }
        }
    }
});
