#![cfg(feature = "recurrence")]
use occura::recurrence::*;
fn t(s: &str) -> Instant {
    s.parse().unwrap()
}

#[test]
fn parsing() {
    let original = "rrule:count=2;freq=month\r\n ly;byday=-1fr\r\nDTSTART:20250131T000000Z\r\n";
    let s = Schedule::parse(original).unwrap();
    assert_eq!(s.source(), original);
    assert_eq!(
        s.rule().unwrap().source(),
        "count=2;freq=monthly;byday=-1fr"
    );
    for bad in [
        "FREQ=MONTHLY;BYDAY=0MO",
        "FREQ=WEEKLY;BYMONTHDAY=1",
        "FREQ=YEARLY;BYMONTH=0",
        "FREQ=DAILY;count=1;COUNT=3",
        "FREQ=DAILY;COUNT=1;UNTIL=20240201T000000Z",
        "FREQ=DAILY;INTERVAL=0",
        "COUNT=4",
        "FREQ=DAILY;BYDAY=Ä",
        "FREQ=YEARLY;BYMONTHDAY=32",
    ] {
        assert!(matches!(RRule::parse(bad), Err(Error::Invalid(_))), "{bad}");
    }
    assert!(matches!(
        RRule::parse("FREQ=DAILY;BYHOUR=9"),
        Err(Error::Unsupported(_))
    ));
    assert!(Schedule::parse("DTSTART:20250101T090000Z\nRRULE:FREQ=WEEKLY;BYDAY=MO").is_err());
    assert!(Schedule::parse("RRULE:FREQ=MONTHLY").is_err());
    assert!(Schedule::parse(&"x".repeat(65537)).is_err());
}
#[test]
fn instants() {
    for s in [
        "00010101T000000Z",
        "19691231T235959Z",
        "20000229T100000Z",
        "99991231T235959Z",
    ] {
        let i = t(s);
        assert_eq!(i.to_string(), s);
        assert_eq!(Instant::from_unix(i.unix_seconds()), Ok(i));
    }
    assert_eq!(t("19700101T000000Z").unix_seconds(), 0);
    assert!(Instant::from_unix(i64::MAX).is_err());
    for s in [
        "20250229T010101Z",
        "20010202T240000Z",
        "00000101T000000Z",
        "20240101T000060Z",
    ] {
        assert!(s.parse::<Instant>().is_err());
    }
}
