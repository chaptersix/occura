//! Optional external comparisons with python-dateutil and rrule-temporal.
use occura::recurrence::*;
use std::process::Command;

#[test]
#[ignore = "requires python3 with python-dateutil"]
fn compare_dateutil() {
    let oracle = r#"
from datetime import datetime, timezone
from dateutil.rrule import rrulestr
import sys
for case in sys.argv[1:]:
    seed, rule = case.split('|')
    start = datetime.strptime(seed, '%Y%m%dT%H%M%SZ').replace(tzinfo=timezone.utc)
    print(','.join(d.strftime('%Y%m%dT%H%M%SZ') for d in rrulestr(rule, dtstart=start)))
"#;
    let mut cases = Vec::new();
    for (seed, pattern) in [
        ("19970902", "DAILY"),
        ("19970902", "SECONDLY"),
        ("19970902", "MINUTELY;BYSECOND=0,45"),
        ("19970902", "HOURLY;BYMINUTE=0,30"),
        (
            "19970902",
            "DAILY;BYHOUR=9,16;BYMINUTE=0,20,40;BYSETPOS=1,-1",
        ),
        ("19970805", "WEEKLY;WKST=SU;BYDAY=TU,SU"),
        ("19970904", "MONTHLY;BYDAY=TU,WE,TH;BYSETPOS=3"),
        ("19970929", "MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-2"),
        ("20240101", "YEARLY;BYYEARDAY=1,-1"),
        ("20240101", "YEARLY;BYWEEKNO=1;BYDAY=MO"),
        ("19970902", "DAILY;BYDAY=TU,TH"),
        ("19970902", "WEEKLY;BYDAY=MO,TU,SA"),
        ("19970902", "WEEKLY"),
        ("19970902", "MONTHLY;BYDAY=1TU,-1TH"),
        ("20240131", "MONTHLY;BYMONTHDAY=1,-1"),
        ("20240229", "MONTHLY"),
        ("20240229", "YEARLY"),
        ("20240101", "YEARLY;BYDAY=1MO"),
        ("20240101", "YEARLY;BYMONTHDAY=1,31"),
        ("20240101", "YEARLY;BYMONTH=1,3,4;BYDAY=MO;BYMONTHDAY=1,15"),
        ("20240101", "YEARLY;BYMONTH=1,3,4;BYDAY=1MO,-1SU"),
    ] {
        for interval in [1, 2, 3, 7, 13] {
            cases.push(format!(
                "{seed}T090000Z|FREQ={pattern};INTERVAL={interval};COUNT=20"
            ));
        }
    }
    let output = Command::new("python3")
        .args(["-c", oracle])
        .args(&cases)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let expected = String::from_utf8(output.stdout).unwrap();
    assert_eq!(expected.lines().count(), cases.len());
    for (case, line) in cases.iter().zip(expected.lines()) {
        let (seed, r) = case.split_once('|').unwrap();
        let start = seed.parse().unwrap();
        let schedule = Schedule::from_rule(start, RRule::parse(r).unwrap()).unwrap();
        let plan = schedule.compile().unwrap();
        let results = plan
            .between(
                start.."99991231T235959Z".parse().unwrap(),
                Limits {
                    work: 4_000_000,
                    items: 21,
                },
            )
            .unwrap();
        assert_eq!(
            results
                .items
                .iter()
                .map(Instant::to_string)
                .collect::<Vec<_>>()
                .join(","),
            line,
            "{case}"
        );
    }
}

#[test]
#[ignore = "requires Node with rrule-temporal 2.3.2 on NODE_PATH"]
fn compare_zoned_temporal() {
    let oracle = r#"
const {RRuleTemporal} = require('rrule-temporal');
for (const rruleString of process.argv.slice(1)) {
  const rule = new RRuleTemporal({rruleString});
  console.log(JSON.stringify(rule.all().map(d => d.epochMilliseconds / 1000)));
}
"#;
    let mut cases = Vec::new();
    for (zone, gap, fold) in [
        ("America/New_York", "20240309T023000", "20241102T013000"),
        ("Europe/London", "20240330T013000", "20241026T013000"),
        ("Australia/Lord_Howe", "20241005T021500", "20240406T014500"),
    ] {
        for (seed, rule) in [
            (gap, "DAILY"),
            (fold, "DAILY"),
            ("20240517T090000", "YEARLY;BYWEEKNO=20"),
            ("20240517T090000", "YEARLY;BYWEEKNO=20;BYDAY=FR"),
            ("20241227T090000", "YEARLY;BYWEEKNO=-1"),
            ("20240101T090000", "WEEKLY;BYDAY=MO,FR"),
            (
                "20240131T090000",
                "MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-1",
            ),
        ] {
            cases.push((
                zone,
                seed == gap,
                format!("DTSTART;TZID={zone}:{seed}\nRRULE:FREQ={rule};COUNT=12"),
            ));
        }
    }
    let js = Command::new("node")
        .args(["-e", oracle])
        .args(cases.iter().map(|c| &c.2))
        .output()
        .unwrap();
    assert!(
        js.status.success(),
        "{}",
        String::from_utf8_lossy(&js.stderr)
    );
    let output = String::from_utf8(js.stdout).unwrap();
    assert_eq!(output.lines().count(), cases.len());
    for ((name, gap, source), line) in cases.into_iter().zip(output.lines()) {
        let expected: Vec<i64> = serde_json::from_str(line).unwrap();
        assert_eq!(expected.len(), 12, "{source}");
        let schedule = Schedule::parse(&source).unwrap();
        let zone = IanaZone::load(name).unwrap();
        let evaluate = |policy| {
            let plan = schedule.compile_in(zone.as_zone(), policy).unwrap();
            let page = plan
                .between(
                    "20230101T000000Z".parse::<Instant>().unwrap()
                        .."20400101T000000Z".parse().unwrap(),
                    Limits {
                        items: 12,
                        work: 10000,
                    },
                )
                .unwrap();
            assert_eq!(page.more, None, "{source}");
            page.items
                .into_iter()
                .map(|t| t.unix_seconds())
                .collect::<Vec<_>>()
        };
        let skip = Policy {
            gap: Gap::Skip,
            overlap: Overlap::Earlier,
            ..PRE_TRANSITION
        };
        assert_eq!(evaluate(skip), expected, "{source}");
        assert_eq!(evaluate(PRE_TRANSITION) != expected, gap, "{source}");
    }
}
