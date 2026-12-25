#![cfg(feature = "recurrence")]
//! Accessors, builders and equality of the parsed values.
use occura::recurrence::cron::{Cron, DayRule, Dialect};
use occura::recurrence::Weekday::*;
use occura::recurrence::*;
use std::collections::hash_map::DefaultHasher;
use std::collections::HashSet;
use std::hash::{Hash, Hasher};

fn rule(text: &str) -> RRule {
    RRule::parse(text).unwrap()
}
fn schedule(text: &str) -> Schedule {
    Schedule::parse(text).unwrap()
}
fn local(text: &str) -> LocalDateTime {
    text.parse().unwrap()
}
fn hash(value: &impl Hash) -> u64 {
    let mut state = DefaultHasher::new();
    value.hash(&mut state);
    state.finish()
}
fn same<T: Eq + Hash + std::fmt::Debug>(a: T, b: T) {
    assert_eq!(a, b);
    assert_eq!(hash(&a), hash(&b), "{a:?} {b:?}");
}
fn distinct<T: Eq + Hash + std::fmt::Debug>(values: Vec<T>) {
    for (i, a) in values.iter().enumerate() {
        for b in &values[i + 1..] {
            assert_ne!(a, b);
        }
    }
    let n = values.len();
    assert_eq!(values.into_iter().collect::<HashSet<_>>().len(), n);
}

/// A builder that holds every part that `r` reports.
fn rebuild(r: &RRule) -> RRuleBuilder {
    let mut b = RRule::builder(r.frequency())
        .interval(r.interval())
        .by_month(r.by_month())
        .by_week_no(r.by_week_no())
        .by_year_day(r.by_year_day())
        .by_month_day(r.by_month_day())
        .by_day(r.by_day())
        .by_hour(r.by_hour())
        .by_minute(r.by_minute())
        .by_second(r.by_second())
        .by_set_pos(r.by_set_pos())
        .week_start(r.week_start());
    if let Some(n) = r.count() {
        b = b.count(n);
    }
    if let Some(u) = r.until() {
        b = b.until(u);
    }
    b
}

fn rebuild_schedule(s: &Schedule) -> ScheduleBuilder {
    let mut b = Schedule::builder(s.basis().clone(), s.start().unwrap())
        .additions(s.additions())
        .exceptions(s.exceptions());
    if let Some(r) = s.rule() {
        b = b.rule(r.clone());
    }
    b
}

#[test]
fn rule_fields() {
    let r = rule(
        "freq=yearly;interval=2;count=10;bymonth=3,1,3;byweekno=20,-1;byyearday=100,-1;\
         bymonthday=15,-2;byday=su,mo;byhour=17,9;byminute=30,00;bysecond=5;\
         bysetpos=+2,-1;wkst=su",
    );
    assert_eq!(r.frequency(), Frequency::Yearly);
    assert_eq!(r.interval(), 2);
    assert_eq!(r.count(), Some(10));
    assert_eq!(r.until(), None);
    assert_eq!(r.by_month(), [1, 3]);
    assert_eq!(r.by_week_no(), [-1, 20]);
    assert_eq!(r.by_year_day(), [-1, 100]);
    assert_eq!(r.by_month_day(), [-2, 15]);
    assert_eq!(
        r.by_day().collect::<Vec<_>>(),
        [ByDay::every(Monday), ByDay::every(Sunday)]
    );
    assert_eq!(r.by_hour(), [9, 17]);
    assert_eq!(r.by_minute(), [0, 30]);
    assert_eq!(r.by_second(), [5]);
    assert_eq!(r.by_set_pos(), [-1, 2]);
    assert_eq!(r.week_start(), Sunday);

    let r = rule("FREQ=MONTHLY;BYDAY=1MO,-1FR,TU");
    assert_eq!(r.interval(), 1);
    assert_eq!(r.count(), None);
    assert_eq!(r.week_start(), Monday);
    assert_eq!(
        r.by_day().collect::<Vec<_>>(),
        [
            ByDay::nth(-1, Friday),
            ByDay::every(Tuesday),
            ByDay::nth(1, Monday)
        ]
    );
    assert!(r.by_month().is_empty() && r.by_set_pos().is_empty());

    for (text, until) in [
        (
            "20250105T120000Z",
            Until::Utc("20250105T120000Z".parse().unwrap()),
        ),
        ("20250105T120000", Until::Floating(local("20250105T120000"))),
        (
            "20250105",
            Until::Date {
                year: 2025,
                month: 1,
                day: 5,
            },
        ),
    ] {
        assert_eq!(
            rule(&format!("FREQ=DAILY;UNTIL={text}")).until(),
            Some(until)
        );
    }
}

#[test]
fn equal_rules() {
    let a = rule("FREQ=WEEKLY;COUNT=4;BYDAY=MO,WE;BYHOUR=9");
    for text in [
        "byhour=09;byday=we,mo,we;count=4;freq=weekly",
        "FREQ=WEEKLY;INTERVAL=1;WKST=MO;COUNT=04;BYDAY=MO,WE;BYHOUR=9",
    ] {
        let b = rule(text);
        assert_ne!(a.source(), b.source());
        same(a.clone(), b);
    }
    same(
        rule("FREQ=YEARLY;BYMONTHDAY=+1"),
        rule("FREQ=YEARLY;BYMONTHDAY=1"),
    );
}

#[test]
fn unequal_rules() {
    distinct(
        [
            "FREQ=YEARLY",
            "FREQ=MONTHLY",
            "FREQ=YEARLY;INTERVAL=2",
            "FREQ=YEARLY;COUNT=1",
            "FREQ=YEARLY;COUNT=2",
            "FREQ=YEARLY;UNTIL=20250101",
            "FREQ=YEARLY;UNTIL=20250101T000000",
            "FREQ=YEARLY;UNTIL=20250101T000000Z",
            "FREQ=YEARLY;BYMONTH=1",
            "FREQ=YEARLY;BYWEEKNO=1",
            "FREQ=YEARLY;BYYEARDAY=1",
            "FREQ=YEARLY;BYMONTHDAY=1",
            "FREQ=YEARLY;BYDAY=MO",
            "FREQ=YEARLY;BYDAY=1MO",
            "FREQ=YEARLY;BYHOUR=1",
            "FREQ=YEARLY;BYMINUTE=1",
            "FREQ=YEARLY;BYSECOND=1",
            "FREQ=YEARLY;BYMONTH=1;BYSETPOS=1",
            "FREQ=YEARLY;WKST=TU",
        ]
        .map(rule)
        .to_vec(),
    );
}

/// Every accepted combination of one or two values of each part.
#[test]
fn rules_round_trip() {
    let parts: [&[&str]; 13] = [
        &["", ";INTERVAL=3"],
        &[
            "",
            ";COUNT=2",
            ";UNTIL=20300101",
            ";UNTIL=20300101T010203",
            ";UNTIL=20300101T010203Z",
        ],
        &["", ";BYMONTH=12,2"],
        &["", ";BYWEEKNO=-53,1"],
        &["", ";BYYEARDAY=-366,366"],
        &["", ";BYMONTHDAY=31,-31"],
        &["", ";BYDAY=SA,TH", ";BYDAY=-53SU,2WE,FR"],
        &["", ";BYHOUR=0,23"],
        &["", ";BYMINUTE=59"],
        &["", ";BYSECOND=59,0"],
        &["", ";BYSETPOS=-366,1"],
        &["", ";WKST=SU"],
        &["", ";WKST=MO"],
    ];
    let mut accepted = 0;
    for freq in [
        "SECONDLY", "MINUTELY", "HOURLY", "DAILY", "WEEKLY", "MONTHLY", "YEARLY",
    ] {
        let total: usize = parts.iter().map(|p| p.len()).product();
        for mut n in 0..total {
            let mut text = format!("FREQ={freq}");
            for part in parts {
                text.push_str(part[n % part.len()]);
                n /= part.len();
            }
            // Two WKST parts are a duplicate, which parsing refuses.
            let Ok(parsed) = RRule::parse(&text) else {
                continue;
            };
            accepted += 1;
            let built = rebuild(&parsed).build().unwrap();
            same(parsed, built.clone());
            same(RRule::parse(built.source()).unwrap(), built);
        }
    }
    assert!(accepted > 1000, "{accepted}");
}

#[test]
fn rule_builder_text_and_errors() {
    use Frequency::*;
    let built = RRule::builder(Monthly)
        .week_start(Sunday)
        .by_set_pos(&[-1])
        .by_day([ByDay::every(Monday), ByDay::nth(2, Friday)])
        .by_month(&[2, 1])
        .interval(1)
        .build()
        .unwrap();
    assert_eq!(
        built.source(),
        "FREQ=MONTHLY;INTERVAL=1;BYMONTH=2,1;BYDAY=MO,2FR;BYSETPOS=-1;WKST=SU"
    );
    // A later call replaces the part, and an empty list omits it.
    let built = RRule::builder(Daily)
        .by_hour(&[1])
        .by_hour(&[])
        .count(9)
        .count(2)
        .build()
        .unwrap();
    assert_eq!(built.source(), "FREQ=DAILY;COUNT=2");

    use Error::{InputLimit, Invalid, Unsupported};
    let daily = || RRule::builder(Daily);
    let date = |month, day| Until::Date {
        year: 2025,
        month,
        day,
    };
    for (builder, text, error) in [
        (
            daily().interval(0),
            "FREQ=DAILY;INTERVAL=0",
            Invalid(Reason::PositiveInteger),
        ),
        (
            daily().interval(u32::MAX),
            "FREQ=DAILY;INTERVAL=4294967295",
            Invalid(Reason::PositiveInteger),
        ),
        (
            daily().count(0),
            "FREQ=DAILY;COUNT=0",
            Invalid(Reason::PositiveInteger),
        ),
        (
            daily().by_month(&[13]),
            "FREQ=DAILY;BYMONTH=13",
            Invalid(Reason::SelectorRange),
        ),
        (
            daily().by_month(&[-1]),
            "FREQ=DAILY;BYMONTH=-1",
            Invalid(Reason::SelectorSyntax),
        ),
        (
            RRule::builder(Monthly).by_day([ByDay::nth(0, Monday)]),
            "FREQ=MONTHLY;BYDAY=0MO",
            Invalid(Reason::SelectorRange),
        ),
        (
            daily().by_hour(&[24]),
            "FREQ=DAILY;BYHOUR=24",
            Invalid(Reason::ClockRange),
        ),
        (
            daily().by_second(&[60]),
            "FREQ=DAILY;BYSECOND=60",
            Unsupported(Reason::LeapSecond),
        ),
        (
            RRule::builder(Yearly).by_year_day(&[367]),
            "FREQ=YEARLY;BYYEARDAY=367",
            Invalid(Reason::OrdinalRange),
        ),
        (
            daily().until(date(2, 30)),
            "FREQ=DAILY;UNTIL=20250230",
            Invalid(Reason::DateOrTime),
        ),
        (
            daily().count(1).until(date(2, 1)),
            "FREQ=DAILY;COUNT=1;UNTIL=20250201",
            Invalid(Reason::CountWithUntil),
        ),
        (
            RRule::builder(Weekly).by_month_day(&[1]),
            "FREQ=WEEKLY;BYMONTHDAY=1",
            Invalid(Reason::WeeklyMonthDay),
        ),
        (
            daily().by_set_pos(&[1]),
            "FREQ=DAILY;BYSETPOS=1",
            Invalid(Reason::PositionAlone),
        ),
    ] {
        assert_eq!(builder.build().unwrap_err(), error, "{text}");
        assert_eq!(RRule::parse(text).unwrap_err(), error, "{text}");
    }
    // "1," is two bytes, so 32,768 values pass the 65,536 byte limit.
    assert_eq!(
        daily().by_month(&[1; 32_768]).build().unwrap_err(),
        InputLimit
    );
}

#[test]
fn schedule_fields() {
    let s = schedule(
        "RDATE;TZID=Europe/Paris:20250301T100000,20250201T100000\n\
         EXDATE;TZID=Europe/Paris:20250106T090000\n\
         RRULE:FREQ=WEEKLY\n\
         DTSTART;TZID=\"Europe/Paris\":20250106T090000\n",
    );
    assert_eq!(s.basis(), &Basis::Zoned("Europe/Paris".into()));
    assert_eq!(s.start(), Some(local("20250106T090000")));
    assert_eq!(s.rule(), Some(&rule("FREQ=WEEKLY")));
    assert_eq!(
        s.additions().collect::<Vec<_>>(),
        [local("20250301T100000"), local("20250201T100000")]
    );
    assert_eq!(
        s.exceptions().collect::<Vec<_>>(),
        [local("20250106T090000")]
    );

    let s = schedule("DTSTART;VALUE=DATE:20250106");
    assert_eq!(s.basis(), &Basis::Date);
    assert_eq!(s.start(), Some(local("20250106T000000")));
    assert_eq!(s.rule(), None);
    assert_eq!(s.additions().len() + s.exceptions().len(), 0);
    assert_eq!(schedule("").start(), None);
}

#[test]
fn equal_schedules() {
    let a = schedule(
        "DTSTART:20250106T090000Z\r\nRRULE:FREQ=DAILY\r\n\
         RDATE:20250201T000000Z,20250301T000000Z\r\n\
         EXDATE:20250107T090000Z,20250108T090000Z\r\n",
    );
    let b = schedule(
        "rdate;value=date-time:20250301T000000Z\n\
         rrule:interval=1;freq=daily\n\
         RDATE:20250201T000000z,20250301T000000Z\n\
         EXDATE:20250108T090000Z,20250107T090000Z,20250108T090000Z\n\
         DTSTART:20250106T090000Z",
    );
    assert_ne!(a.source(), b.source());
    same(a, b);
    // DATE ignores the clock parts of its rule.
    same(
        schedule("DTSTART;VALUE=DATE:20250106\nRRULE:FREQ=DAILY;BYHOUR=9"),
        schedule("DTSTART;VALUE=DATE:20250106\nRRULE:FREQ=DAILY"),
    );
    same(schedule(""), Schedule::default());
}

#[test]
fn unequal_schedules() {
    distinct(
        [
            "",
            "DTSTART:20250106T090000Z",
            "DTSTART:20250106T090001Z",
            "DTSTART:20250106T090000",
            "DTSTART;TZID=Europe/Paris:20250106T090000",
            "DTSTART;TZID=Europe/Rome:20250106T090000",
            "DTSTART;VALUE=DATE:20250106",
            "DTSTART:20250106T090000Z\nRRULE:FREQ=DAILY",
            "DTSTART:20250106T090000Z\nRDATE:20250107T090000Z",
            "DTSTART:20250106T090000Z\nEXDATE:20250107T090000Z",
        ]
        .map(schedule)
        .to_vec(),
    );
}

#[test]
fn schedules_round_trip() {
    for text in [
        "DTSTART:20250106T090000Z",
        "DTSTART:20250106T090000Z\nRRULE:FREQ=DAILY;COUNT=3\nEXDATE:20250107T090000Z",
        "DTSTART:20250106T090000\nRDATE:20250109T000000,20250108T000000",
        "DTSTART;VALUE=DATE:20250106\nRRULE:FREQ=DAILY;BYHOUR=9;UNTIL=20250110",
        "DTSTART;TZID=America/New_York:20250106T090000\nRRULE:FREQ=WEEKLY",
        "DTSTART;TZID=\"odd:zone;name\":20250106T090000",
        "DTSTART;TZID=a,b:20250106T090000",
    ] {
        let parsed = schedule(text);
        let built = rebuild_schedule(&parsed).build().unwrap();
        same(parsed, built.clone());
        same(Schedule::parse(built.source()).unwrap(), built);
    }
}

#[test]
fn schedule_builder_errors() {
    let start = local("20250106T090000");
    let utc = || Schedule::builder(Basis::Utc, start);
    let zoned = |id: &str| Schedule::builder(Basis::Zoned(id.into()), start).build();
    // 2025-01-06 is a Monday.
    assert_eq!(
        utc()
            .rule(rule("FREQ=WEEKLY;BYDAY=TU"))
            .build()
            .unwrap_err(),
        Error::Unsynchronized
    );
    assert_eq!(
        utc()
            .rule(rule("FREQ=DAILY;UNTIL=20250110"))
            .build()
            .unwrap_err(),
        Error::Invalid(Reason::UntilType)
    );
    assert_eq!(
        Schedule::builder(Basis::Date, start).build().unwrap_err(),
        Error::Invalid(Reason::DateSyntax)
    );
    assert_eq!(
        zoned("").unwrap_err(),
        Error::Invalid(Reason::EmptyParameter)
    );
    for id in ["a\"b", "a\nRRULE:FREQ=DAILY"] {
        assert_eq!(zoned(id).unwrap_err(), Error::Invalid(Reason::Tzid));
    }
}

fn cron(dialect: Dialect, text: &str) -> Cron {
    Cron::parse(dialect, text).unwrap()
}
fn all<T>(values: impl Iterator<Item = T>) -> Vec<T> {
    values.collect()
}

#[test]
fn cron_fields() {
    let c = cron(Dialect::Vixie, "*/15 9-11 1,15 jan mon-fri");
    assert_eq!(c.dialect(), Dialect::Vixie);
    assert_eq!(all(c.seconds()), [0]);
    assert_eq!(all(c.minutes()), [0, 15, 30, 45]);
    assert_eq!(all(c.hours()), [9, 10, 11]);
    assert_eq!(all(c.days_of_month()), [1, 15]);
    assert_eq!(all(c.months()), [1]);
    assert_eq!(
        all(c.days_of_week()),
        [Monday, Tuesday, Wednesday, Thursday, Friday]
    );
    assert!(c.years().is_none());
    assert_eq!(c.day_rule(), DayRule::Either);
    assert!(c.wildcard_time());
    assert_eq!(c.last_day_offset(), None);
    assert!(!c.last_weekday());
    assert_eq!(c.nearest_weekday(), None);
    assert_eq!(c.last_day_of_week(), None);
    assert_eq!(c.nth_day_of_week(), None);

    let c = cron(Dialect::Quartz, "5 30 9 L-3 * ? 2025-2027");
    assert_eq!(all(c.seconds()), [5]);
    assert_eq!(c.last_day_offset(), Some(3));
    assert_eq!(c.days_of_month().count(), 0);
    assert_eq!(all(c.months()), (1..=12).collect::<Vec<_>>());
    assert_eq!(c.days_of_week().count(), 7);
    assert_eq!(c.day_rule(), DayRule::All);
    assert_eq!(all(c.years().unwrap()), [2025, 2026, 2027]);
    assert!(!c.wildcard_time());

    // Quartz counts weekdays from 1 for Sunday, so 6 is Friday.
    let c = cron(Dialect::Quartz, "0 0 0 ? 1 6#3");
    assert_eq!(c.nth_day_of_week(), Some((Friday, 3)));
    assert_eq!(c.days_of_week().count(), 0);
    assert_eq!(c.days_of_month().count(), 31);
    assert_eq!(all(c.years().unwrap()), (1970..=2199).collect::<Vec<u16>>());
    let c = cron(Dialect::Quartz, "0 0 0 ? 1 1L");
    assert_eq!(c.last_day_of_week(), Some(Sunday));
    assert!(cron(Dialect::Quartz, "0 0 0 LW * ?").last_weekday());
    assert_eq!(
        cron(Dialect::Quartz, "0 0 0 15W * ?").nearest_weekday(),
        Some(15)
    );

    let c = cron(Dialect::Posix2017, "0 0 1 * 0");
    assert_eq!(all(c.days_of_week()), [Sunday]);
    assert_eq!(c.day_rule(), DayRule::Posix);
}

#[test]
fn equal_crons() {
    use Dialect::*;
    same(cron(Vixie, "0 0 * * sun"), cron(Vixie, " 00  00 * 1-12 7 "));
    same(cron(Vixie, "@daily"), cron(Vixie, "0 0 * * *"));
    // A day field that begins with `*` is starred, with or without a step.
    same(cron(Vixie, "0 9 * * 1"), cron(Vixie, "0 9 */1 * 1"));
    same(cron(Quartz, "0 0 9 ? * MON"), cron(Quartz, "0 0 9 ? * 2"));
    same(
        cron(Temporal, "CRON_TZ=Europe/Paris 0 9 * * mon # a"),
        cron(Temporal, " TZ=Europe/Paris 00 9 * * 1  #a "),
    );
    distinct(vec![
        cron(Vixie, "0 9 * * *"),
        cron(Vixie, "1 9 * * *"),
        cron(Vixie, "0 10 * * *"),
        cron(Vixie, "0 9 1 * *"),
        cron(Vixie, "0 9 * 1 *"),
        cron(Vixie, "0 9 * * 1"),
        cron(Kubernetes, "0 9 * * *"),
        // The same values, but `*` marks a wildcard job.
        cron(Vixie, "* 9 * * *"),
        cron(Vixie, "0-59 9 * * *"),
        // The same values, but a different day rule.
        cron(Vixie, "0 9 1-31 * 1"),
        // The zone name and the comment are parts of a Temporal string.
        cron(Temporal, "0 9 * * *"),
        cron(Temporal, "TZ=Europe/Paris 0 9 * * *"),
        cron(Temporal, "TZ=Europe/Rome 0 9 * * *"),
        cron(Temporal, "0 9 * * * # a"),
    ]);
}

/// Each value is in one of the accessors, and those of the basis stay where
/// they were.
#[test]
fn periods_and_utc_values_have_their_own_accessors() {
    let s = schedule(
        "DTSTART;TZID=Europe/Paris:20250106T090000\n\
         RDATE;TZID=Europe/Paris:20250301T100000,20250201T100000\n\
         RDATE:20250401T080000Z,20250401T080000Z\n\
         RDATE;TZID=Europe/Paris;VALUE=PERIOD:20250302T100000/PT90M,\
         20250303T100000/20250304T100000\n\
         RDATE;VALUE=PERIOD:20250305T090000Z/20250305T100000Z\n\
         EXDATE:20250107T080000Z\n\
         EXDATE;TZID=Europe/Paris:20250106T090000",
    );
    let additions = [local("20250301T100000"), local("20250201T100000")];
    assert_eq!(s.additions().len(), 2);
    assert_eq!(s.additions().collect::<Vec<_>>(), additions);
    let exceptions = [local("20250106T090000")];
    assert_eq!(s.exceptions().collect::<Vec<_>>(), exceptions);
    let t = "20250401T080000Z".parse().unwrap();
    assert_eq!(s.utc_additions().collect::<Vec<_>>(), [t, t]);
    let t = "20250107T080000Z".parse().unwrap();
    assert_eq!(s.utc_exceptions().collect::<Vec<_>>(), [t]);
    let read = |s: &Schedule| -> Vec<_> { s.periods().map(|p| (p.start, p.end, p.utc)).collect() };
    let second = PeriodEnd::At(local("20250304T100000"));
    let third = PeriodEnd::At(local("20250305T100000"));
    assert_eq!(
        read(&s),
        [
            (
                local("20250302T100000"),
                PeriodEnd::After(Length::exact(5400)),
                false
            ),
            (local("20250303T100000"), second, false),
            (local("20250305T090000"), third, true),
        ]
    );
    assert_eq!(s.periods().len(), 3);

    // In a schedule with a UTC start a value in UTC is one of its basis.
    let s = schedule(
        "RDATE:20250401T080000Z\nEXDATE:20250402T080000Z\n\
         RDATE;VALUE=PERIOD:20250305T090000Z/P1D\nDTSTART:20250106T090000Z",
    );
    let (one, two) = (local("20250401T080000"), local("20250402T080000"));
    assert_eq!(s.additions().collect::<Vec<_>>(), [one]);
    assert_eq!(s.exceptions().collect::<Vec<_>>(), [two]);
    assert_eq!(s.utc_additions().chain(s.utc_exceptions()).count(), 0);
    let day = PeriodEnd::After(Length::nominal(1, 0));
    assert_eq!(read(&s), [(local("20250305T090000"), day, true)]);
}
