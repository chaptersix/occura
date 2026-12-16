#![cfg(feature = "recurrence")]
use occura::recurrence::*;
fn t(s: &str) -> Instant {
    s.parse().unwrap()
}
fn check(seed: &str, rule: &str, expected: &[&str]) {
    let s = Schedule::parse(&format!("DTSTART:{seed}\r\nRRULE:{rule}")).unwrap();
    let p = s.compile().unwrap();
    let result = p
        .between(t(seed)..t("99991231T235959Z"), Limits::default())
        .unwrap();
    let values = expected.iter().map(|v| t(v)).collect::<Vec<_>>();
    assert_eq!(result.items, values, "{rule}");
    for pair in values.windows(2) {
        assert_eq!(p.next(pair[0], 100000), Ok(Next::At(pair[1])));
        assert_eq!(p.matches(pair[1], 100000), Ok(true));
    }
}
// RFC 5545 §3.8.5.3 projected into UTC, preserving the example's nominal dates.
#[test]
fn week_start() {
    check(
        "19970805T090000Z",
        "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=MO",
        &[
            "19970805T090000Z",
            "19970810T090000Z",
            "19970819T090000Z",
            "19970824T090000Z",
        ],
    );
    check(
        "19970805T090000Z",
        "FREQ=WEEKLY;INTERVAL=2;COUNT=4;BYDAY=TU,SU;WKST=SU",
        &[
            "19970805T090000Z",
            "19970817T090000Z",
            "19970819T090000Z",
            "19970831T090000Z",
        ],
    );
}
#[test]
fn positions() {
    check(
        "19970904T090000Z",
        "FREQ=MONTHLY;COUNT=3;BYDAY=TU,WE,TH;BYSETPOS=3",
        &["19970904T090000Z", "19971007T090000Z", "19971106T090000Z"],
    );
    check(
        "19970929T090000Z",
        "FREQ=MONTHLY;BYDAY=MO,TU,WE,TH,FR;BYSETPOS=-2;COUNT=4",
        &[
            "19970929T090000Z",
            "19971030T090000Z",
            "19971127T090000Z",
            "19971230T090000Z",
        ],
    );
    let s = Schedule::parse(
        "DTSTART:20250101T090000Z\nRRULE:FREQ=MONTHLY;BYMONTHDAY=1,31;BYSETPOS=1,-1",
    )
    .unwrap();
    let p = s.compile().unwrap();
    assert_eq!(
        p.next(t("20250112T090000Z"), 10),
        Ok(Next::At(t("20250131T090000Z")))
    );
    assert_eq!(
        p.between(
            t("20250201T000000Z")..t("20250301T000000Z"),
            Limits::default()
        )
        .unwrap()
        .items,
        vec![t("20250201T090000Z")]
    );
}
#[test]
fn annual() {
    check(
        "20231231T060000Z",
        "FREQ=YEARLY;BYYEARDAY=-1,366;COUNT=3",
        &["20231231T060000Z", "20241231T060000Z", "20251231T060000Z"],
    );
    check(
        "20191230T090000Z",
        "FREQ=YEARLY;BYWEEKNO=1;BYDAY=MO;COUNT=3",
        &["20191230T090000Z", "20210104T090000Z", "20220103T090000Z"],
    );
    check(
        "20201228T090000Z",
        "FREQ=YEARLY;BYWEEKNO=-1;BYDAY=MO;COUNT=2",
        &["20201228T090000Z", "20211227T090000Z"],
    );
}
#[test]
fn clock() {
    check(
        "19970902T090000Z",
        "FREQ=MINUTELY;INTERVAL=90;COUNT=4",
        &[
            "19970902T090000Z",
            "19970902T103000Z",
            "19970902T120000Z",
            "19970902T133000Z",
        ],
    );
    check(
        "20241231T235959Z",
        "FREQ=SECONDLY;INTERVAL=2;COUNT=2",
        &["20241231T235959Z", "20250101T000001Z"],
    );
    check(
        "20250101T092030Z",
        "FREQ=HOURLY;BYMINUTE=20,40;BYSECOND=30,45;COUNT=5",
        &[
            "20250101T092030Z",
            "20250101T092045Z",
            "20250101T094030Z",
            "20250101T094045Z",
            "20250101T102030Z",
        ],
    );
    check(
        "20250101T092000Z",
        "FREQ=DAILY;BYHOUR=9,16;BYMINUTE=0,20,40;BYSETPOS=2,-1;COUNT=3",
        &["20250101T092000Z", "20250101T164000Z", "20250102T092000Z"],
    );
}
#[test]
fn grammar() {
    for bad in [
        "FREQ=DAILY;BYSETPOS=1",
        "FREQ=YEARLY;BYWEEKNO=1;BYDAY=1MO",
        "FREQ=MONTHLY;BYYEARDAY=3",
        "FREQ=DAILY;BYHOUR=24",
        "FREQ=WEEKLY;BYWEEKNO=1",
        "FREQ=YEARLY;BYWEEKNO=0",
        "FREQ=YEARLY;BYYEARDAY=-367",
        "FREQ=DAILY;BYSECOND=-1",
        "FREQ=HOURLY;BYDAY=1MO",
        "FREQ=WEEKLY;WKST=+1MO",
        "FREQ=YEARLY;BYMONTH=1;BYSETPOS=0",
    ] {
        assert!(matches!(RRule::parse(bad), Err(Error::Invalid(_))), "{bad}");
    }
    assert!(matches!(
        RRule::parse("FREQ=DAILY;BYSECOND=60"),
        Err(Error::Unsupported(_))
    ));
    assert!(Schedule::parse(
        "DTSTART:20250101T090000Z\nRRULE:FREQ=MONTHLY;BYMONTHDAY=1,2;BYSETPOS=2"
    )
    .is_err());
}
