use super::*;
use crate::recurrence::Transition;
use alloc::vec::Vec;

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
enum Class {
    Ok,
    Invalid,
    Unsupported,
}
use Class::*;

fn class(dialect: Dialect, text: &str) -> Class {
    match Cron::parse(dialect, text) {
        core::result::Result::Ok(_) => Ok,
        Err(Error::Invalid(_)) => Invalid,
        Err(Error::Unsupported(_)) => Unsupported,
        Err(e) => panic!("{text:?}: unexpected {e:?}"),
    }
}

fn check(dialect: Dialect, cases: &[(&str, Class)]) {
    for &(text, expected) in cases {
        assert_eq!(class(dialect, text), expected, "{dialect:?} {text:?}");
    }
}

#[test]
fn posix_grammar() {
    check(
        Dialect::Posix2017,
        &[
            ("0 0 * * *", Ok),
            ("  0\t0 * * *  ", Ok),
            ("00 05 1,15 1-6 0-6", Ok),
            ("*/5 * * * *", Invalid),
            ("5-1 * * * *", Unsupported),
            ("5-1 * * * 7", Invalid),
            ("0 0 * * 7", Invalid),
            ("0 0 * * mon", Invalid),
            ("0 0 0 * *", Invalid),
            ("0 0 * *", Invalid),
            ("1,,2 * * * *", Invalid),
            ("1-2-3 * * * *", Invalid),
        ],
    );
}

#[test]
fn vixie_grammar() {
    check(
        Dialect::Vixie,
        &[
            ("*/15 * * * *", Ok),
            ("*,5 * * * *", Ok),
            ("10-12/5 * * * *", Ok),
            ("0 0 1 jan-MAR mon", Ok),
            ("0 0 * * 7", Ok),
            ("@daily", Ok),
            (" @hourly ", Ok),
            ("5/15 * * * *", Invalid),
            ("1-5/0 * * * *", Invalid),
            ("* * 0 * *", Invalid),
            ("0 0 L * *", Invalid),
            ("0 0 1 january *", Invalid),
            ("99;2 * * * *", Invalid),
            ("1-99-2 * * * *", Invalid),
            ("1,, * * * *", Invalid),
            ("1, * * * *", Invalid),
            ("*/ * * * *", Invalid),
            ("*/x * * * *", Invalid),
            ("0 0 * *", Invalid),
            ("@DAILY", Invalid),
            ("@sometimes", Invalid),
            ("5-1 * * * 99", Invalid),
            ("*/60 * * * *", Unsupported),
            ("0-10/20 * * * *", Unsupported),
            ("5-1 * * * *", Unsupported),
            ("1;2 * * * *", Unsupported),
            ("1-2-99 * * * *", Unsupported),
            ("*5 * * * *", Unsupported),
            ("*-5 * * * *", Unsupported),
            ("0 0 $ * *", Unsupported),
            ("0 0 ? * *", Invalid),
            (";a * * * *", Invalid),
            ("*/; * * * *", Invalid),
            ("1-; * * * *", Invalid),
            ("1;x * * * *", Unsupported),
            ("*/5x; * * * *", Invalid),
            ("0 0 1,$ * *", Invalid),
            ("~ * * * *", Unsupported),
            ("00000000000 * * * *", Unsupported),
            ("@reboot", Unsupported),
        ],
    );
}

#[test]
fn quartz_grammar() {
    check(
        Dialect::Quartz,
        &[
            ("0 0 12 * * ?", Ok),
            ("0 0 12 ? * mon", Ok),
            ("0 0 12 L * ?", Ok),
            ("0 0 12 L-3 * ?", Ok),
            ("0 0 12 LW * ?", Ok),
            ("0 0 12 15W * ?", Ok),
            ("0 0 12 ? * 6L", Ok),
            ("0 0 12 ? * FRI#3", Ok),
            ("0 0 12 ? * L", Ok),
            ("0 */0 * ? * *", Ok),
            ("0 5/15 * ? * *", Ok),
            ("0 0 22-2 ? * *", Ok),
            ("0 0 12 ? * 1 2025-2030/2", Ok),
            ("0 0 12 * * *", Invalid),
            ("0 0 12 ? * ?", Invalid),
            ("0 0 12 L-31 * ?", Invalid),
            ("0 0 12 32W * ?", Invalid),
            ("0 0 12 ? * 2#6", Invalid),
            ("0 0 12 ? * 0L", Invalid),
            ("0 0 12 ? * FOO", Invalid),
            ("0 0 12 ? * MON-6", Invalid),
            ("0 0 12 ? 1-MAR *", Invalid),
            ("0 0 12 ? * MON-FRI/2", Unsupported),
            ("0 0 12 ? JAN/2 *", Unsupported),
            ("0 0 12 ? * 1 2025-2020", Invalid),
            ("0 */60 * ? * *", Invalid),
            ("0 0 12 ? *", Invalid),
            ("0 0 12 ?,1 * ?", Invalid),
            ("0 0 12 * * ? $", Invalid),
            ("0 0 12 L-28 * ?", Unsupported),
            ("0 0 12 30W * ?", Unsupported),
            ("0 0 12 ? * 1,6L", Unsupported),
            ("0 0 12 L,5 * ?", Unsupported),
            ("0 0 12 ? * MONDAY", Unsupported),
            ("0 0 12 ? * 1 1969", Unsupported),
            ("0 0 12 ? * 1 2025 x", Unsupported),
            ("0 0 1-5/0 ? * *", Unsupported),
            ("0 0 22-2/2 ? * *", Unsupported),
            ("0 0 12 ? * 1 */0", Unsupported),
            // Invalid dominates an earlier unsupported part.
            ("0 0 12 L-28 * ? 2025-2020", Invalid),
            ("* * 0 ? * --,6L 2030", Invalid),
            ("* * 0 L-1,-- * ? 2030", Invalid),
            ("* * 0 ? * 6#x", Unsupported),
            ("* * 0 ? * 1-2#3", Unsupported),
            ("* * 0 L-x * ?", Invalid),
            // A special form beside an operand does not excuse the operand
            // (docs/cron.md: any Invalid part makes the result Invalid).
            // Hour 99 is outside 0-23.
            ("0 0 99/L ? * 2", Invalid),
            // Hours have no names, so FOO is neither a number nor a name.
            ("0 0 FOO/L ? * 2", Invalid),
            // Day of month 99 is outside 1-31.
            ("0 0 12 99/W * ?", Invalid),
            // Hour 99 is outside 0-23, in a range with too many ends.
            ("0 0 99-5-3L ? * 2", Invalid),
            // Year ranges must be ascending.
            ("0 0 12 ? * 1 2030-2020/L", Invalid),
            // Valid operands leave the special form Unsupported.
            ("0 0 12/L ? * 2", Unsupported),
            ("0 0 1-5/L ? * 2", Unsupported),
            ("0 0 1-5-3L ? * 2", Unsupported),
            ("0 0 */W ? * 2", Unsupported),
        ],
    );
}

#[test]
fn eventbridge_grammar() {
    check(
        Dialect::EventBridge,
        &[
            ("cron(0 12 * * ? *)", Ok),
            ("  cron(0 12 * * ? *)\t", Ok),
            ("cron(0 12 0W * ? *)", Invalid),
            ("cron(0 12 32W * ? *)", Unsupported),
            ("cron(0 10 ? * MONDAY *)", Unsupported),
            ("cron(0 10 1 JANUARY ? *)", Unsupported),
            ("0 12 * * ? *", Ok),
            ("cron(0 12 ? * MON-FRI *)", Ok),
            ("cron(15 10 ? * 6L 2019-2022)", Ok),
            ("cron(0 22-2 * * ? *)", Ok),
            ("cron(0/10 * ? * 3#2 *)", Ok),
            ("cron(0 12 * * ? *", Invalid),
            ("cron (0 12 * * ? *)", Invalid),
            ("cron(0 12 * * * *)", Invalid),
            ("cron(0 12 * * ? 2200)", Invalid),
            ("cron(0 12 ? * 1/2 *)", Invalid),
            ("cron(0 12 * * ? * *)", Invalid),
            ("cron(0 12 ? * mon *)", Unsupported),
            ("cron(0 12 ? * ? *)", Unsupported),
            ("cron(0 12 L-2 * ? *)", Unsupported),
            ("cron(0 12 LW * ? *)", Unsupported),
            ("cron(0 0 25-5 * ? *)", Unsupported),
            ("cron(*/60 * * * ? *)", Unsupported),
            ("cron(0 22-2/2 * * ? *)", Unsupported),
            ("cron(0 12 ? * mon 2200)", Invalid),
            // Hour 99 is outside 0-23.
            ("0 99/L ? * 2 *", Invalid),
            // EventBridge years outside 1970-2199 are Invalid.
            ("0 0 ? * 2 1969/L", Invalid),
            ("0 12/L ? * 2 *", Unsupported),
        ],
    );
}

#[test]
fn kubernetes_grammar() {
    check(
        Dialect::Kubernetes,
        &[
            ("*/5 * * * *", Ok),
            ("1,,2 * * * *", Ok),
            ("+5 * * * *", Ok),
            ("5/15 * * * *", Ok),
            ("? ? ? ? ?", Ok),
            ("0 0 * * MON", Ok),
            ("0 0 * jan-Mar sun", Ok),
            ("@daily", Ok),
            ("0 0 * * 7", Invalid),
            ("5-1 * * * *", Invalid),
            ("1-2-3 * * * *", Invalid),
            ("1/2/3 * * * *", Invalid),
            ("*/0 * * * *", Invalid),
            ("9223372036854775808 * * * *", Invalid),
            ("TZ=UTC 0 0 * * *", Invalid),
            ("CRON_TZ=UTC 0 0 * * *", Invalid),
            (" @daily", Invalid),
            ("@daily ", Invalid),
            ("", Invalid),
            (", * * * *", Unsupported),
            ("*-5 * * * *", Unsupported),
            ("@every 1h", Unsupported),
            ("@every", Invalid),
        ],
    );
}

#[test]
fn input_limit_and_source() {
    let long = "0 ".repeat(600);
    assert_eq!(
        Cron::parse(Dialect::Vixie, &long).unwrap_err(),
        Error::InputLimit
    );
    let text = "  0 0 * * MON ";
    let cron = Cron::parse(Dialect::Vixie, text).unwrap();
    assert_eq!(cron.source(), text);
    assert_eq!(cron.dialect(), Dialect::Vixie);
}

fn at(s: &str) -> Instant {
    s.parse().unwrap()
}

fn next(dialect: Dialect, text: &str, after: &str) -> Next {
    let cron = Cron::parse(dialect, text).unwrap();
    cron.compile().unwrap().next(at(after), 100_000).unwrap()
}

fn next_at(dialect: Dialect, text: &str, after: &str) -> String {
    match next(dialect, text, after) {
        Next::At(t) => t.to_string(),
        other => panic!("{text:?}: {other:?}"),
    }
}

#[test]
fn day_rules_differ_by_dialect() {
    // 2025-01-01 is a Wednesday.
    let after = "20250101T000000Z";
    // Vixie: neither day field starred, so either matches.
    assert_eq!(
        next_at(Dialect::Vixie, "0 0 13 * fri", after),
        "20250103T000000Z"
    );
    // Vixie: `*/2` is starred, so both must match (odd day and Saturday).
    assert_eq!(
        next_at(Dialect::Vixie, "0 0 */2 * 6", after),
        "20250111T000000Z"
    );
    // robfig: a step above one is not starred, so either matches.
    assert_eq!(
        next_at(Dialect::Kubernetes, "0 0 */2 * 6", after),
        "20250103T000000Z"
    );
    // POSIX: (month ∧ day of month) ∨ day of week. Monday 2025-01-06.
    assert_eq!(
        next_at(Dialect::Posix2017, "0 0 1 2 1", after),
        "20250106T000000Z"
    );
    // Vixie: month ∧ (day of month ∨ day of week). Saturday 2025-02-01.
    assert_eq!(
        next_at(Dialect::Vixie, "0 0 1 2 1", after),
        "20250201T000000Z"
    );
    // POSIX with only the day of week restricted.
    assert_eq!(
        next_at(Dialect::Posix2017, "0 0 * * 0", after),
        "20250105T000000Z"
    );
}

#[test]
fn quartz_day_forms() {
    let q = Dialect::Quartz;
    assert_eq!(
        next_at(q, "0 0 12 ? * 6#3", "20250101T000000Z"),
        "20250117T120000Z"
    );
    // 2025-02-15 is a Saturday.
    assert_eq!(
        next_at(q, "0 0 12 15W * ?", "20250201T000000Z"),
        "20250214T120000Z"
    );
    // 2025-03-01 is a Saturday; day 1 moves forward to Monday the 3rd.
    assert_eq!(
        next_at(q, "0 0 12 1W * ?", "20250220T000000Z"),
        "20250303T120000Z"
    );
    // 2025-08-31 is a Sunday.
    assert_eq!(
        next_at(q, "0 0 12 LW * ?", "20250801T000000Z"),
        "20250829T120000Z"
    );
    // 2027-02-28 is a Sunday and the last day; it moves back to Friday.
    assert_eq!(
        next_at(q, "0 0 12 28W * ?", "20270201T000000Z"),
        "20270226T120000Z"
    );
}

#[test]
fn quartz_last_forms() {
    let q = Dialect::Quartz;
    assert_eq!(
        next_at(q, "0 0 12 L-3 * ?", "20250201T000000Z"),
        "20250225T120000Z"
    );
    assert_eq!(
        next_at(q, "0 0 12 L * ?", "20240201T000000Z"),
        "20240229T120000Z"
    );
    assert_eq!(
        next_at(q, "0 0 12 ? * 2L", "20250101T000000Z"),
        "20250127T120000Z"
    );
    assert_eq!(
        next_at(q, "0 0 12 ? * L", "20250101T000000Z"),
        "20250104T120000Z"
    );
    // Day 28 nearest weekday: 2025-06-28 is a Saturday.
    assert_eq!(
        next_at(q, "0 0 12 28W * ?", "20250601T000000Z"),
        "20250627T120000Z"
    );
}

#[test]
fn quartz_wrapping_and_steps() {
    let q = Dialect::Quartz;
    let cron = Cron::parse(q, "0 0 22-2 ? * *").unwrap();
    let page = cron
        .compile()
        .unwrap()
        .between(
            at("20250101T000000Z")..at("20250102T000000Z"),
            Limits::default(),
        )
        .unwrap();
    let hours: Vec<String> = page.items.iter().map(|t| t.to_string()).collect();
    assert_eq!(
        hours,
        [
            "20250101T000000Z",
            "20250101T010000Z",
            "20250101T020000Z",
            "20250101T220000Z",
            "20250101T230000Z"
        ]
    );
    // `a/n` is `a-max/n`; `7/6` in months is July only.
    assert_eq!(
        next_at(q, "0 0 0 1 7/6 ?", "20250801T000000Z"),
        "20260701T000000Z"
    );
    assert_eq!(
        next_at(q, "0 5/15 * ? * *", "20250101T000550Z"),
        "20250101T002000Z"
    );
    // Wrapping days of the week: FRI-MON.
    assert_eq!(
        next_at(q, "0 0 0 ? * FRI-MON", "20250101T000000Z"),
        "20250103T000000Z"
    );
}

#[test]
fn year_windows() {
    // Quartz never fires after 2199 even without a year field.
    assert_eq!(
        next(Dialect::Quartz, "0 0 0 1 1 ?", "21990101T000000Z"),
        Next::Exhausted
    );
    assert_eq!(
        next_at(Dialect::Quartz, "0 0 0 1 1 ? 2030/50", "20250101T000000Z"),
        "20300101T000000Z"
    );
    assert_eq!(
        next(Dialect::Quartz, "0 0 0 1 1 ? 2030/50", "20300101T000000Z"),
        Next::At(at("20800101T000000Z"))
    );
    // Five-field profiles run to 9999.
    assert_eq!(
        next_at(Dialect::Vixie, "0 0 1 1 *", "21990101T000000Z"),
        "22000101T000000Z"
    );
    assert_eq!(
        next(Dialect::Vixie, "0 0 1 1 *", "99990101T000000Z"),
        Next::Exhausted
    );
}

#[test]
fn unsatisfiable_and_sparse() {
    assert_eq!(
        next(Dialect::Vixie, "0 0 30 2 *", "20250101T000000Z"),
        Next::Exhausted
    );
    assert_eq!(
        next(Dialect::Vixie, "0 0 31 4,6,9,11 *", "20250101T000000Z"),
        Next::Exhausted
    );
    // February 29 skips 2100; robfig's five-year horizon would miss this.
    assert_eq!(
        next_at(Dialect::Kubernetes, "0 0 29 2 *", "20970101T000000Z"),
        "21040229T000000Z"
    );
    // A fifth Thursday in February needs a Thursday February 29: 2024, 2052.
    assert_eq!(
        next_at(Dialect::Quartz, "0 0 0 29 2 ? *", "20240301T000000Z"),
        "20280229T000000Z"
    );
    assert_eq!(
        next_at(Dialect::Quartz, "0 0 0 ? 2 5#5 *", "20240301T000000Z"),
        "20520229T000000Z"
    );
}

#[test]
fn budget_and_queries() {
    let cron = Cron::parse(Dialect::Vixie, "* * * * *").unwrap();
    let plan = cron.compile().unwrap();
    assert_eq!(
        plan.next(at("20250101T000000Z"), 0),
        Err(Error::BudgetExceeded)
    );
    assert!(plan.matches(at("20250101T000100Z"), 10).unwrap());
    assert!(!plan.matches(at("20250101T000101Z"), 10).unwrap());
    let window = at("20250101T000000Z")..at("20250101T001000Z");
    let limits = Limits {
        work: 1000,
        items: 4,
    };
    let page = plan.between(window.clone(), limits).unwrap();
    assert_eq!(page.items.len(), 4);
    assert_eq!(page.more, Some(at("20250101T000300Z")));
    let rest = plan.resume(window, page.more.unwrap(), limits).unwrap();
    assert_eq!(rest.items.first(), Some(&at("20250101T000400Z")));
    // Unsatisfiable expressions exhaust the budget before the cycle ends.
    let never = Cron::parse(Dialect::Posix2017, "0 0 30 2 *").unwrap();
    assert_eq!(
        never.compile().unwrap().next(at("20250101T000000Z"), 100),
        Err(Error::BudgetExceeded)
    );
}

#[test]
fn local_labels() {
    let cron = Cron::parse(Dialect::Quartz, "30 15 10 ? * 6#2").unwrap();
    let label = LocalDateTime::new(2025, 1, 10, 10, 15, 30).unwrap();
    assert!(cron.matches_local(label));
    assert!(!cron.matches_local(LocalDateTime::new(2025, 1, 3, 10, 15, 30).unwrap()));
    let next = cron.next_local(label, 1000).unwrap().unwrap();
    assert_eq!(next.to_string(), "20250214T101530");
}

/// `next_local` agrees with a minute-by-minute scan.
#[test]
fn search_matches_scan() {
    let cases = [
        (Dialect::Vixie, "*/7 3-5 13 * fri"),
        (Dialect::Vixie, "0 0 */2 * 6"),
        (Dialect::Kubernetes, "15 */5 */3 * 1-2"),
        (Dialect::Posix2017, "0 12 1,31 1,3 0"),
        (Dialect::Quartz, "0 */20 1 LW * ?"),
        (Dialect::Quartz, "0 0 0 L-2 * ?"),
        (Dialect::EventBridge, "cron(10 22-2 1W * ? 2024-2026)"),
    ];
    for (dialect, text) in cases {
        let cron = Cron::parse(dialect, text).unwrap();
        for start in ["20240225T000000", "20241231T230000", "20250529T120000"] {
            let mut t: LocalDateTime = start.parse().unwrap();
            for _ in 0..4 {
                let found = cron.next_local(t, 1_000_000).unwrap().unwrap();
                let mut probe = t.0 + 60 - t.0.rem_euclid(60);
                while !cron.matches_local(LocalDateTime(probe)) {
                    probe += 60;
                    assert!(probe <= found.0, "{text}: scan passed {found}");
                }
                assert_eq!(probe, found.0, "{text} after {t}");
                t = found;
            }
        }
    }
}

fn zone_of(changes: &[Transition]) -> Zone {
    Zone::new("Test/Zone", "1", 0, changes).unwrap()
}

fn items(cron: &Cron, zone: &Zone, policy: Option<Policy>, from: &str, to: &str) -> Vec<String> {
    cron.compile_in(zone.clone(), policy)
        .unwrap()
        .between(at(from)..at(to), Limits::default())
        .unwrap()
        .items
        .iter()
        .map(|t| t.to_string())
        .collect()
}

#[test]
fn vixie_changes_below_three_hours() {
    // At 12:00Z the clock jumps from 12:00 to 14:00.
    let changes = [Transition {
        at: at("20250101T120000Z"),
        offset: 7200,
    }];
    let zone = zone_of(&changes);
    let fixed = Cron::parse(Dialect::Vixie, "30 12 * * *").unwrap();
    assert_eq!(
        items(&fixed, &zone, None, "20250101T000000Z", "20250103T000000Z"),
        ["20250101T120000Z", "20250102T103000Z"]
    );
    let wildcard = Cron::parse(Dialect::Vixie, "30 * * * *").unwrap();
    assert_eq!(
        items(
            &wildcard,
            &zone,
            None,
            "20250101T110000Z",
            "20250101T150000Z"
        ),
        [
            "20250101T113000Z",
            "20250101T123000Z",
            "20250101T133000Z",
            "20250101T143000Z"
        ]
    );
    // At 12:00Z the clock goes back from 12:00 to 10:00.
    let changes = [Transition {
        at: at("20250101T120000Z"),
        offset: -7200,
    }];
    let zone = zone_of(&changes);
    let fixed = Cron::parse(Dialect::Vixie, "30 11 * * *").unwrap();
    assert_eq!(
        items(&fixed, &zone, None, "20250101T000000Z", "20250102T000000Z"),
        ["20250101T113000Z"]
    );
    let wildcard = Cron::parse(Dialect::Vixie, "*/30 11 * * *").unwrap();
    assert_eq!(
        items(
            &wildcard,
            &zone,
            None,
            "20250101T000000Z",
            "20250102T000000Z"
        ),
        [
            "20250101T110000Z",
            "20250101T113000Z",
            "20250101T130000Z",
            "20250101T133000Z"
        ]
    );
    // A caller policy replaces the daemon rule.
    assert_eq!(
        items(
            &fixed,
            &zone,
            Some(LITERAL_CLOCK),
            "20250101T000000Z",
            "20250102T000000Z"
        ),
        ["20250101T113000Z", "20250101T133000Z"]
    );
}

#[test]
fn vixie_changes_of_three_hours_or_more() {
    let back = |offset| {
        [Transition {
            at: at("20250101T120000Z"),
            offset,
        }]
    };
    let fixed = Cron::parse(Dialect::Vixie, "30 10 * * *").unwrap();
    let wildcard = Cron::parse(Dialect::Vixie, "30 * * * *").unwrap();
    let changes = back(-10800);
    for cron in [&fixed, &wildcard] {
        let plan = cron.compile_in(zone_of(&changes), None).unwrap();
        assert!(matches!(
            plan.next(at("20250101T083000Z"), 1000),
            Err(Error::Unsupported(_))
        ));
        // Outside the window the change is irrelevant.
        assert!(plan.next(at("20250102T000000Z"), 1000).is_ok());
    }
    let changes = back(-14400);
    assert_eq!(
        items(
            &fixed,
            &zone_of(&changes),
            None,
            "20250101T000000Z",
            "20250102T000000Z"
        ),
        ["20250101T103000Z", "20250101T143000Z"]
    );
    // Exactly three hours forward follows the table below three hours.
    let changes = back(10800);
    let noon = Cron::parse(Dialect::Vixie, "30 13 * * *").unwrap();
    assert_eq!(
        items(
            &noon,
            &zone_of(&changes),
            None,
            "20250101T000000Z",
            "20250102T000000Z"
        ),
        ["20250101T120000Z"]
    );
    // More than three hours forward resets the clock: skip.
    let changes = back(14400);
    assert_eq!(
        items(
            &noon,
            &zone_of(&changes),
            None,
            "20250101T000000Z",
            "20250102T000000Z"
        ),
        Vec::<String>::new()
    );
}

#[test]
fn default_policies() {
    // On 1 January at 12:00Z the clock jumps from 12:00 to 13:00. On
    // 5 January at 18:00Z it goes back from 19:00 to 18:00.
    let changes = [
        Transition {
            at: at("20250101T120000Z"),
            offset: 3600,
        },
        Transition {
            at: at("20250105T180000Z"),
            offset: 0,
        },
    ];
    let zone = zone_of(&changes);
    let run = |dialect, gap: &str, fold: &str| {
        let gap = Cron::parse(dialect, gap).unwrap();
        let fold = Cron::parse(dialect, fold).unwrap();
        (
            items(&gap, &zone, None, "20250101T000000Z", "20250102T000000Z"),
            items(&fold, &zone, None, "20250105T000000Z", "20250106T000000Z"),
        )
    };
    let (gap, fold) = run(Dialect::Posix2017, "30 12 * * *", "30 18 * * *");
    assert_eq!(gap, ["20250101T123000Z"]);
    assert_eq!(fold, ["20250105T173000Z"]);
    let (gap, fold) = run(Dialect::Quartz, "0 30 12 * * ?", "0 30 18 * * ?");
    assert!(gap.is_empty());
    assert_eq!(fold, ["20250105T183000Z"]);
    let (gap, fold) = run(Dialect::Kubernetes, "30 12 * * *", "30 18 * * *");
    assert!(gap.is_empty());
    assert_eq!(fold, ["20250105T173000Z", "20250105T183000Z"]);
    let eb = Cron::parse(Dialect::EventBridge, "cron(30 18 * * ? *)").unwrap();
    assert!(matches!(
        eb.compile_in(zone.clone(), None),
        Err(Error::Unsupported(_))
    ));
    assert_eq!(
        items(
            &eb,
            &zone,
            Some(LITERAL_CLOCK),
            "20250105T000000Z",
            "20250106T000000Z"
        ),
        ["20250105T173000Z", "20250105T183000Z"]
    );
    // UTC needs no policy.
    assert!(eb.compile().is_ok());
}

#[test]
fn equal_instants_collapse() {
    // Every label in the gap maps to the change under Transition.
    let changes = [Transition {
        at: at("20250101T120000Z"),
        offset: 3600,
    }];
    let cron = Cron::parse(Dialect::Vixie, "*/10 12 * * *").unwrap();
    let policy = Policy {
        gap: Gap::Transition,
        overlap: Overlap::Earlier,
        ..PRE_TRANSITION
    };
    assert_eq!(
        items(
            &cron,
            &zone_of(&changes),
            Some(policy),
            "20250101T000000Z",
            "20250102T000000Z"
        ),
        ["20250101T120000Z"]
    );
}

/// Regression: a search starting after the last second of a matching minute
/// gave up on the day instead of moving to the next matching hour.
#[test]
fn search_continues_to_next_hour() {
    assert_eq!(
        next_at(Dialect::Vixie, "0 1,2 * * *", "20250101T010000Z"),
        "20250101T020000Z"
    );
}

#[test]
fn rejected_years_cost_one_unit_each_within_the_window() {
    let cron = Cron::parse(Dialect::Quartz, "0 0 0 1 1 ? 2027").unwrap();
    let plan = cron.compile().unwrap();
    let start = at("20250101T000000Z");
    let fire = at("20270101T000000Z");
    // Reject 2025 and 2026, then inspect one day and its clock.
    assert_eq!(plan.next(start, 3), Err(Error::BudgetExceeded));
    assert_eq!(plan.next(start, 4).unwrap(), Next::At(fire));
    assert!(!plan.matches(start, 1).unwrap());
    let limits = Limits { items: 1, work: 1 };
    assert_eq!(
        plan.between(start..fire, limits),
        Err(Error::BudgetExceeded)
    );
}

#[test]
fn temporal_grammar() {
    let long = |n: usize| alloc::format!("0 0 * * * # {}", "x".repeat(n));
    assert_eq!(class(Dialect::Temporal, &long(200)), Ok);
    assert_eq!(class(Dialect::Temporal, &long(201)), Invalid);
    check(
        Dialect::Temporal,
        &[
            // Field counts: five, with a year, with a second and a year.
            ("0 0 * * *", Ok),
            ("0 0 * * * *", Ok),
            ("0 0 * * * 2030", Ok),
            ("30 0 0 * * * 2030", Ok),
            ("0 0 * *", Invalid),
            ("0 0 0 * * * * *", Invalid),
            ("", Invalid),
            ("# only a comment", Invalid),
            // Whitespace is Unicode whitespace.
            ("\u{3000}0\t0 *\u{a0}* *\n", Ok),
            // Items.
            ("*/15 0 1,15 * 1-5", Ok),
            ("5/15 0-23/2 1-31/7 */3 0/2", Ok),
            ("05 +7 * * *", Ok),
            ("*/+5 * * * *", Ok),
            ("5-5 * * * *", Ok),
            ("60 * * * *", Invalid),
            ("* 24 * * *", Invalid),
            ("* * 0 * *", Invalid),
            ("* * 32 * *", Invalid),
            ("* * * 0 *", Invalid),
            ("* * * 13 *", Invalid),
            ("* * * * 8", Invalid),
            ("* * * * * 1999", Invalid),
            ("* * * * * 2101", Invalid),
            ("* * * * * 2000-2100/25", Ok),
            ("5-1 * * * *", Invalid),
            ("1-5-7 * * * *", Invalid),
            ("-5 * * * *", Invalid),
            ("5- * * * *", Invalid),
            ("1,,2 * * * *", Invalid),
            (", * * * *", Invalid),
            ("*5 * * * *", Invalid),
            ("*-5 * * * *", Invalid),
            // Steps.
            ("*/0 * * * *", Invalid),
            ("*/ * * * *", Invalid),
            ("/5 * * * *", Invalid),
            ("*/5/2 * * * *", Invalid),
            ("*/-5 * * * *", Invalid),
            ("*/x * * * *", Invalid),
            ("*/9223372036854775807 * * * *", Ok),
            ("*/9223372036854775808 * * * *", Invalid),
            ("*/99999999999999999999999 * * * *", Invalid),
            // Names are prefixes: three letters of a month, two of a weekday.
            ("0 0 * jan mo", Ok),
            ("0 0 * SEPT Thurs", Ok),
            ("0 0 * december-december sunday-saturday", Ok),
            ("0 0 * mar/3 mon-fri/2", Ok),
            ("0 0 * ja *", Invalid),
            ("0 0 * * s", Invalid),
            ("0 0 * * mondays", Invalid),
            ("0 0 * * fri-mon", Invalid),
            ("0 0 * dec-jan *", Invalid),
            ("0 0 jan * *", Invalid),
            ("0 0 * mon *", Invalid),
            ("0 0 * * jan", Invalid),
            // The server lower-cases U+0130 to `i`.
            ("0 0 * * fr\u{130}", Unsupported),
            ("0 0 * APR\u{130}L *", Unsupported),
            ("0 0 * * fr\u{130}x", Invalid),
            ("0 0 * * fr\u{131}", Invalid),
            ("60 0 * * fr\u{130}", Invalid),
            // Other cron syntax.
            ("0 0 ? * *", Invalid),
            ("0 0 L * *", Invalid),
            ("0 0 15W * *", Invalid),
            ("0 0 * * 5L", Invalid),
            ("0 0 * * 5#3", Ok),
            // Names of schedules, alone and in lower case.
            ("@yearly", Ok),
            ("@annually", Ok),
            ("@monthly", Ok),
            ("@weekly", Ok),
            ("@daily", Ok),
            ("@midnight", Ok),
            ("  @hourly  # on the hour", Ok),
            ("@HOURLY", Invalid),
            ("@hourly x", Invalid),
            ("@reboot", Invalid),
            // Zone prefix.
            ("CRON_TZ=Europe/London 0 0 * * *", Ok),
            ("TZ=UTC   @daily", Ok),
            ("TZ=UTC", Invalid),
            ("TZ=UTC\t0 0 * * *", Invalid),
            ("TZ= 0 0 * * *", Unsupported),
            ("TZ= 0 0 * *", Invalid),
            ("tz=UTC 0 0 * * *", Invalid),
            // `@every` has no fields.
            ("@every 1h", Unsupported),
            ("@every", Invalid),
            ("@every x", Invalid),
        ],
    );
}

#[test]
fn temporal_source_zone_and_comment() {
    let text = " CRON_TZ=US/Pacific 55 55,57 5 2/2 * wed-thurs *  # explanation ";
    let cron = Cron::parse(Dialect::Temporal, text).unwrap();
    assert_eq!(cron.source(), text);
    assert_eq!(cron.zone_name(), Some("US/Pacific"));
    assert_eq!(cron.comment(), "explanation");
    assert_eq!(cron.compile().err(), Some(Error::MissingZone));
    let pacific = Zone::new("US/Pacific", "1", -28_800, &[]).unwrap();
    assert!(cron.compile_in(pacific, None).is_ok());
    let other = Zone::new("America/Los_Angeles", "1", -28_800, &[]).unwrap();
    assert_eq!(
        cron.compile_in(other, None).err(),
        Some(Error::Invalid(Reason::CronZoneConflict))
    );
    // The name runs from the first `=` to the first space.
    let cron = Cron::parse(Dialect::Temporal, "TZ=a=b#c 0 0 * * *").unwrap();
    assert_eq!(cron.zone_name(), Some("a=b#c"));
    assert_eq!(cron.comment(), "");
    let cron = Cron::parse(Dialect::Temporal, "0 0 * * 5#3").unwrap();
    assert_eq!((cron.zone_name(), cron.comment()), (None, "3"));
    // Other dialects have neither.
    let cron = Cron::parse(Dialect::Vixie, "0 0 * * 5").unwrap();
    assert_eq!((cron.zone_name(), cron.comment()), (None, ""));
}

/// The values of one field that a Temporal string selects, observed
/// through labels of January 2023, which starts on a Sunday.
fn temporal_values(text: &str, field: usize) -> Vec<u32> {
    let cron = Cron::parse(Dialect::Temporal, text).unwrap();
    let label = |v: u32| match field {
        0 => LocalDateTime::new(2023, 1, 1, 0, 0, v as u8),
        1 => LocalDateTime::new(2023, 1, 1, 0, v as u8, 0),
        2 => LocalDateTime::new(2023, 1, 1, v as u8, 0, 0),
        3 => LocalDateTime::new(2023, 1, v as u8, 0, 0, 0),
        4 => LocalDateTime::new(2023, v as u8, 1, 0, 0, 0),
        5 => LocalDateTime::new(2023, 1, 1 + v as u8, 0, 0, 0),
        _ => LocalDateTime::new(v as i32, 1, 1, 0, 0, 0),
    };
    let range = match field {
        0 | 1 => 0..60,
        2 => 0..24,
        3 => 1..32,
        4 => 1..13,
        5 => 0..7,
        _ => 1990..2111,
    };
    range
        .filter(|&v| cron.matches_local(label(v).unwrap()))
        .collect()
}

#[test]
fn temporal_field_positions_and_items() {
    // Five fields: minute first. Six: the last is the year, not a second.
    assert_eq!(temporal_values("7 * * * *", 1), [7]);
    assert_eq!(temporal_values("* * * * *", 0), [0]);
    assert_eq!(temporal_values("7 * * * * 2023", 1), [7]);
    assert_eq!(temporal_values("* * * * * 2023", 0), [0]);
    assert_eq!(temporal_values("0 0 1 1 * 2023", 6), [2023]);
    assert_eq!(
        temporal_values("0 0 1 1 * 2020-2023", 6),
        [2020, 2021, 2022, 2023]
    );
    // Seven fields: the first is the second.
    assert_eq!(temporal_values("7 0 * * * * *", 0), [7]);
    assert_eq!(temporal_values("* 7 * * * * *", 1), [7]);
    // A year of `*` is every year. A stepped star is the years 2000-2100.
    assert_eq!(temporal_values("0 0 1 1 * *", 6).len(), 121);
    assert_eq!(temporal_values("0 0 1 1 *", 6).len(), 121);
    assert_eq!(temporal_values("0 0 1 1 * */50", 6), [2000, 2050, 2100]);
    assert_eq!(temporal_values("0 0 1 1 * *,2000", 6).len(), 101);
    // Items.
    assert_eq!(temporal_values("0 */6 * * *", 2), [0, 6, 12, 18]);
    assert_eq!(temporal_values("0 5/6 * * *", 2), [5, 11, 17, 23]);
    assert_eq!(temporal_values("0 5-17/6 * * *", 2), [5, 11, 17]);
    assert_eq!(temporal_values("0 5 * * *", 2), [5]);
    assert_eq!(
        temporal_values("0 1-5/2,8-16/3,2 * * *", 2),
        [1, 2, 3, 5, 8, 11, 14]
    );
    assert_eq!(temporal_values("0 0 */10 * *", 3), [1, 11, 21, 31]);
    assert_eq!(temporal_values("0 0 1 */5 *", 4), [1, 6, 11]);
    assert_eq!(temporal_values("0 0 1 feb-apr *", 4), [2, 3, 4]);
    assert_eq!(temporal_values("0 0 1 oct/1 *", 4), [10, 11, 12]);
    // A step above the range keeps the first value. The server keeps only
    // the low 32 bits of a step, so it reads the first of these as `*`.
    assert_eq!(temporal_values("*/4294967296 0 * * *", 1), [0]);
    assert_eq!(temporal_values("5/4294967297 0 * * *", 1), [5]);
    assert_eq!(temporal_values("*/2147483648 0 * * *", 1), [0]);
    assert_eq!(temporal_values("*/9223372036854775807 0 * * *", 1), [0]);
}

#[test]
fn temporal_weekday_seven_is_sunday() {
    let days = |item: &str| temporal_values(&alloc::format!("0 0 * * {item}"), 5);
    assert_eq!(days("7"), [0]);
    assert_eq!(days("0"), [0]);
    assert_eq!(days("sun"), [0]);
    assert_eq!(days("5-7"), [0, 5, 6]);
    assert_eq!(days("0-7"), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(days("*"), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(days("7/2"), [0]);
    assert_eq!(days("5-7/2"), [0, 5]);
    assert_eq!(days("6-7/2"), [6]);
    assert_eq!(days("2-7/5"), [0, 2]);
    assert_eq!(days("1-7/2"), [0, 1, 3, 5]);
    assert_eq!(days("*/7"), [0]);
    assert_eq!(days("3/2"), [0, 3, 5]);
    assert_eq!(days("sa-7"), [0, 6]);
    // Server v1.33.0 drops Sunday from these four, which all run from 1
    // through 7 in steps of one.
    assert_eq!(days("1-7"), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(days("1/1"), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(days("1-7/1"), [0, 1, 2, 3, 4, 5, 6]);
    assert_eq!(days("mon-7"), [0, 1, 2, 3, 4, 5, 6]);
}

#[test]
fn temporal_conjoins_the_day_fields_where_vixie_does_not() {
    // Friday the 13th under Temporal. The 13th and every Friday under Vixie.
    let text = "0 0 13 * fri";
    let after = "20250601T000000Z";
    assert_eq!(next_at(Dialect::Temporal, text, after), "20250613T000000Z");
    assert_eq!(next_at(Dialect::Vixie, text, after), "20250606T000000Z");
    assert_eq!(
        next_at(Dialect::Temporal, text, "20250613T000000Z"),
        "20260213T000000Z"
    );
    // Names of schedules.
    let after = "20250115T103000Z";
    for (text, want) in [
        ("@yearly", "20260101T000000Z"),
        ("@annually", "20260101T000000Z"),
        ("@monthly", "20250201T000000Z"),
        ("@weekly", "20250119T000000Z"),
        ("@daily", "20250116T000000Z"),
        ("@midnight", "20250116T000000Z"),
        ("@hourly", "20250115T110000Z"),
    ] {
        assert_eq!(next_at(Dialect::Temporal, text, after), want, "{text}");
    }
    // The default policy in a zone is the literal clock.
    let changes = [
        Transition {
            at: at("20250309T070000Z"),
            offset: -14_400,
        },
        Transition {
            at: at("20251102T060000Z"),
            offset: -18_000,
        },
    ];
    let zone = Zone::new("America/New_York", "1", -18_000, &changes).unwrap();
    let cron = Cron::parse(Dialect::Temporal, "30 1,2 * * *").unwrap();
    assert_eq!(
        items(&cron, &zone, None, "20250309T000000Z", "20250310T000000Z"),
        ["20250309T063000Z"]
    );
    assert_eq!(
        items(&cron, &zone, None, "20251102T000000Z", "20251103T000000Z"),
        ["20251102T053000Z", "20251102T063000Z", "20251102T073000Z"]
    );
}
