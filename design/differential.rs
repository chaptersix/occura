//! Optional differential oracle. Python is used only to run python-dateutil.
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
