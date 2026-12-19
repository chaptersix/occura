#![no_main]
use libfuzzer_sys::fuzz_target;
use occura::recurrence::cron::{Cron, Dialect};
use occura::recurrence::*;

const DIALECTS: [Dialect; 5] = [
    Dialect::Posix2017,
    Dialect::Vixie,
    Dialect::Quartz,
    Dialect::EventBridge,
    Dialect::Kubernetes,
];

fuzz_target!(|bytes: &[u8]| {
    let Some((&first, rest)) = bytes.split_first() else {
        return;
    };
    let Ok(text) = core::str::from_utf8(rest) else {
        return;
    };
    let dialect = DIALECTS[usize::from(first) % DIALECTS.len()];
    let Ok(cron) = Cron::parse(dialect, text) else {
        return;
    };
    assert_eq!(cron.source(), text);
    assert_eq!(cron.dialect(), dialect);
    let start = LocalDateTime::new(2025, 3, 9, 1, 0, 0).unwrap();
    if let Ok(Some(label)) = cron.next_local(start, 512) {
        assert!(label > start);
        assert!(cron.matches_local(label));
    }
    let a = Instant::from_unix(1_741_482_000).unwrap();
    let plan = cron.compile().unwrap();
    if let Ok(Next::At(hit)) = plan.next(a, 512) {
        assert!(hit > a);
        assert_eq!(plan.matches(hit, 512), Ok(true));
    }
    // One hour forward and, two days later, one hour back.
    let changes = [
        Transition {
            at: Instant::from_unix(1_741_485_600).unwrap(),
            offset: 3600,
        },
        Transition {
            at: Instant::from_unix(1_741_665_600).unwrap(),
            offset: 0,
        },
    ];
    let zone = Zone::new("Fuzz/Zone", "1", 0, &changes).unwrap();
    let policy = (first / 5 % 2 == 1).then_some(LITERAL_CLOCK);
    if let Ok(plan) = cron.compile_in(zone, policy) {
        if let Ok(Next::At(hit)) = plan.next(a, 512) {
            assert!(hit > a);
            assert_eq!(plan.matches(hit, 512), Ok(true));
        }
    }
});
